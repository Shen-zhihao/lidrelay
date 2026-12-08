use super::config::{DEFAULT_PORT, GatewayConfig, ModelRoute, Protocol, Provider, ProviderKind};
use super::credentials::MemoryCredentialStore;
use super::{GatewayController, GatewayState, LOCAL_TOKEN_REF};
use axum::body::{Body, Bytes};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::post};
use futures_util::stream::{self, StreamExt};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

const TEST_TOKEN: &str = "gateway-test-token";
const TEST_ALIAS: &str = "work/test";

struct Fixture {
    gateway: GatewayController,
    client: reqwest::Client,
    upstream: tokio::task::JoinHandle<()>,
    _directory: tempfile::TempDir,
}

impl Fixture {
    async fn new(upstream: Router) -> Self {
        Self::with_protocol(upstream, Protocol::Responses).await
    }

    async fn with_protocol(upstream: Router, protocol: Protocol) -> Self {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let upstream_address = listener.local_addr().unwrap();
        let upstream = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("gateway.json");
        let gateway = GatewayController::new(
            path,
            Arc::new(MemoryCredentialStore::new([
                (LOCAL_TOKEN_REF.into(), TEST_TOKEN.into()),
                ("provider/test".into(), "test-upstream-key".into()),
            ])),
        );
        let port = open_port();
        gateway
            .save_config(GatewayConfig {
                listen_port: port,
                providers: vec![Provider {
                    id: "test".into(),
                    name: "Test upstream".into(),
                    kind: ProviderKind::ApiKey,
                    protocol,
                    base_url: format!("http://{upstream_address}/prefix/v1"),
                    credential_ref: "provider/test".into(),
                    auth: super::config::ProviderAuth::Auto,
                    endpoints: super::config::ProviderEndpoints::default(),
                    models: Vec::new(),
                }],
                routes: vec![ModelRoute {
                    alias: TEST_ALIAS.into(),
                    provider_id: "test".into(),
                    upstream_model: "actual-model".into(),
                    ..ModelRoute::default()
                }],
                ..GatewayConfig::default()
            })
            .unwrap();
        assert_eq!(
            gateway.start().await.unwrap().status.state,
            GatewayState::Running
        );
        Self {
            gateway,
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            upstream,
            _directory: directory,
        }
    }

    fn url(&self, path: &str) -> String {
        format!(
            "http://127.0.0.1:{}{path}",
            self.gateway.config().listen_port
        )
    }

    fn responses(&self) -> reqwest::RequestBuilder {
        self.client
            .post(self.url("/v1/responses"))
            .bearer_auth(TEST_TOKEN)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.gateway.abort_now();
        self.upstream.abort();
    }
}

fn open_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[tokio::test]
async fn start_reports_port_conflict_and_never_claims_running() {
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = occupied.local_addr().unwrap().port();
    let directory = tempfile::tempdir().unwrap();
    let gateway = GatewayController::new(
        directory.path().join("gateway.json"),
        Arc::new(MemoryCredentialStore::new([(
            LOCAL_TOKEN_REF.into(),
            TEST_TOKEN.into(),
        )])),
    );
    assert_eq!(gateway.config().listen_port, DEFAULT_PORT);
    gateway
        .save_config(GatewayConfig {
            listen_port: port,
            ..GatewayConfig::default()
        })
        .unwrap();
    assert!(gateway.start().await.is_err());
    assert_eq!(gateway.view().status.state, GatewayState::Error);
    assert!(gateway.view().status.error.unwrap().contains("已被占用"));
    drop(occupied);
    let (first, second) = tokio::join!(gateway.start(), gateway.start());
    assert_eq!(first.unwrap().status.state, GatewayState::Running);
    assert_eq!(second.unwrap().status.state, GatewayState::Running);
    assert_eq!(
        gateway.stop().await.unwrap().status.state,
        GatewayState::Stopped
    );
    assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
}

#[tokio::test]
async fn rejected_requests_never_reach_the_upstream() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hit_counter = hits.clone();
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(move || async move {
            hit_counter.fetch_add(1, Ordering::Relaxed);
            StatusCode::OK
        }),
    ))
    .await;
    assert_eq!(
        fixture
            .client
            .get(fixture.url("/v1/models"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        fixture
            .client
            .get(fixture.url("/v1/models"))
            .header("x-api-key", TEST_TOKEN)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let body = json!({ "model": TEST_ALIAS, "input": "hello" });
    for (field, value, status) in [
        (header::HOST, "invalid.example", StatusCode::FORBIDDEN),
        (
            header::ORIGIN,
            "http://browser.example",
            StatusCode::FORBIDDEN,
        ),
    ] {
        assert_eq!(
            fixture
                .responses()
                .header(field, value)
                .json(&body)
                .send()
                .await
                .unwrap()
                .status(),
            status
        );
    }
    assert_eq!(
        fixture.responses().body("{").send().await.unwrap().status(),
        400
    );
    assert_eq!(
        fixture
            .responses()
            .json(&json!({"model":"unknown"}))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        fixture
            .responses()
            .body(vec![b' '; 32 * 1024 * 1024 + 1])
            .send()
            .await
            .unwrap()
            .status(),
        413
    );
    assert_eq!(hits.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn native_responses_keep_the_prefix_and_only_replace_the_model() {
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(
            |headers: axum::http::HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers[header::AUTHORIZATION], "Bearer test-upstream-key");
                Json(body)
            },
        ),
    ))
    .await;
    let list: Value = fixture
        .client
        .get(fixture.url("/v1/models"))
        .bearer_auth(TEST_TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["data"][0]["id"], TEST_ALIAS);
    let request = json!({"model":TEST_ALIAS,"input":[{"type":"function_call_output","call_id":"tool-42","output":"ok"}]});
    let response: Value = fixture
        .responses()
        .json(&request)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(response["model"], "actual-model");
    assert_eq!(response["input"], request["input"]);
    assert_eq!(fixture.gateway.view().status.request_count, 1);
}

#[tokio::test]
async fn a_whole_responses_reply_is_streamed_when_the_client_asks() {
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(|| async {
            Json(json!({
                "id": "resp_whole",
                "object": "response",
                "status": "completed",
                "model": "actual-model",
                "output": [{
                    "type": "message",
                    "id": "msg_whole",
                    "role": "assistant",
                    "content": [{"type": "output_text", "text": "whole response"}],
                }],
            }))
        }),
    ))
    .await;
    let response = fixture
        .responses()
        .json(&json!({"model": TEST_ALIAS, "stream": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let body = response.text().await.unwrap();
    assert!(body.contains("response.created"));
    assert!(body.contains("response.output_text.delta"));
    assert!(body.contains("whole response"));
    assert!(body.contains("response.completed"));
    assert_eq!(
        fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination,
        "completed"
    );
}

#[tokio::test]
async fn a_whole_chat_reply_is_streamed_when_the_client_asks() {
    let fixture = Fixture::with_protocol(
        Router::new().route(
            "/prefix/v1/chat/completions",
            post(|| async {
                Json(json!({
                    "id": "chatcmpl_whole",
                    "object": "chat.completion",
                    "created": 1,
                    "model": "actual-model",
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": "whole chat"},
                        "finish_reason": "stop",
                    }],
                    "usage": {"prompt_tokens": 3, "completion_tokens": 2},
                }))
            }),
        ),
        Protocol::ChatCompletions,
    )
    .await;
    let response = fixture
        .client
        .post(fixture.url("/v1/chat/completions"))
        .bearer_auth(TEST_TOKEN)
        .json(&json!({
            "model": TEST_ALIAS,
            "stream": true,
            "stream_options": {"include_usage": true},
            "messages": [{"role": "user", "content": "hello"}],
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let body = response.text().await.unwrap();
    assert!(body.contains("chat.completion.chunk"));
    assert!(body.contains("whole chat"));
    assert!(body.contains("\"usage\""));
    assert!(body.contains("[DONE]"));
}

#[tokio::test]
async fn deltas_arrive_before_completion_and_preserve_split_utf8() {
    const DELTA: &str = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"续流\"}\n\n";
    const TERMINAL: &str = "data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":4,\"output_tokens\":2}}}\n\n";
    let (finish, wait) = oneshot::channel();
    let wait = Arc::new(std::sync::Mutex::new(Some(wait)));
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(move || async move {
            let wait = wait.lock().unwrap().take().unwrap();
            let middle = DELTA.find('续').unwrap() + 1;
            let chunks = stream::iter([&DELTA.as_bytes()[..middle], &DELTA.as_bytes()[middle..]])
                .chain(stream::once(async move {
                    wait.await.unwrap();
                    TERMINAL.as_bytes()
                }))
                .map(|bytes| Ok::<_, Infallible>(Bytes::from_static(bytes)));
            sse(Body::from_stream(chunks))
        }),
    ))
    .await;
    let mut response = fixture
        .responses()
        .json(&json!({"model":TEST_ALIAS,"stream":true,"input":"hello"}))
        .send()
        .await
        .unwrap();
    let mut delta = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), async {
        while delta.len() < DELTA.len() {
            delta.extend_from_slice(&response.chunk().await.unwrap().unwrap());
        }
    })
    .await
    .unwrap();
    assert_eq!(delta, DELTA.as_bytes());
    assert_eq!(
        fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination,
        "pending"
    );
    finish.send(()).unwrap();
    assert_eq!(response.bytes().await.unwrap(), TERMINAL);
    let summary = fixture.gateway.view().status.last_request.unwrap();
    assert_eq!(summary.termination, "completed");
    assert_eq!(summary.input_tokens, Some(4));
}

#[tokio::test]
async fn model_text_that_mentions_completion_never_counts_as_a_terminal_event() {
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(|| async { sse(Body::from("data: {\"type\":\"response.output_text.delta\",\"delta\":\"response.completed\"}\n\n")) }),
    )).await;
    fixture
        .responses()
        .json(&json!({"model":TEST_ALIAS,"stream":true}))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(
        fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination,
        "streamEnded"
    );
}

#[tokio::test]
async fn client_disconnect_and_stop_each_release_an_active_stream() {
    for stop in [false, true] {
        let (released, dropped) = oneshot::channel();
        let released = Arc::new(std::sync::Mutex::new(Some(released)));
        let fixture = Fixture::new(Router::new().route(
            "/prefix/v1/responses",
            post(move || async move {
                let guard = StreamDrop(released.lock().unwrap().take());
                let chunks = stream::iter([Ok::<_, Infallible>(Bytes::from_static(
                    b"data: {}\n\n",
                ))])
                .chain(stream::once(async move {
                    let _guard = guard;
                    std::future::pending().await
                }));
                sse(Body::from_stream(chunks))
            }),
        ))
        .await;
        let mut response = fixture
            .responses()
            .json(&json!({"model":TEST_ALIAS,"stream":true}))
            .send()
            .await
            .unwrap();
        assert!(response.chunk().await.unwrap().is_some());
        let port = fixture.gateway.config().listen_port;
        if stop {
            fixture.gateway.stop().await.unwrap();
            assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
        }
        drop(response);
        tokio::time::timeout(Duration::from_secs(2), dropped)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            fixture
                .gateway
                .view()
                .status
                .last_request
                .unwrap()
                .termination,
            "cancelled"
        );
    }
}

#[tokio::test]
async fn a_translated_stream_reports_an_upstream_break_as_an_error_event() {
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(|| async {
            let chunks = stream::once(async {
                Ok::<_, std::io::Error>(Bytes::from_static(
                    b"data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_break\"}}\n\n",
                ))
            })
            .chain(stream::once(async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                Err(std::io::Error::other("upstream reset"))
            }));
            sse(Body::from_stream(chunks))
        }),
    ))
    .await;
    let response = fixture
        .client
        .post(fixture.url("/v1/chat/completions"))
        .bearer_auth(TEST_TOKEN)
        .json(&json!({
            "model": TEST_ALIAS,
            "stream": true,
            "messages": [{"role": "user", "content": "hello"}],
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = response.text().await.unwrap();
    assert!(body.contains("\"error\""));
    assert!(body.contains("上游响应流中断"));
    assert_eq!(
        fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination,
        "upstreamError"
    );
}

struct StreamDrop(Option<oneshot::Sender<()>>);

impl Drop for StreamDrop {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

fn sse(body: Body) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(body)
        .unwrap()
}

async fn configure_group(fixture: &Fixture, second: Router) -> tokio::task::JoinHandle<()> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, second).await.unwrap() });
    fixture
        .gateway
        .save_provider(
            Provider {
                id: "backup".into(),
                name: "Backup".into(),
                kind: ProviderKind::ApiKey,
                protocol: super::config::Protocol::Responses,
                base_url: format!("http://{address}/v1"),
                credential_ref: String::new(),
                auth: super::config::ProviderAuth::Auto,
                endpoints: super::config::ProviderEndpoints::default(),
                models: Vec::new(),
            },
            Some("fixture-backup-key".into()),
        )
        .unwrap();
    let mut config = fixture.gateway.config();
    config.routes.extend([
        ModelRoute {
            alias: "work/backup".into(),
            provider_id: "backup".into(),
            upstream_model: "backup-model".into(),
            ..ModelRoute::default()
        },
        ModelRoute {
            alias: "group/fast".into(),
            members: vec![TEST_ALIAS.into(), "work/backup".into()],
            ..ModelRoute::default()
        },
    ]);
    fixture.gateway.save_config(config).unwrap();
    task
}

#[tokio::test]
async fn only_an_explicit_group_switches_after_an_upstream_429() {
    let first_hits = Arc::new(AtomicUsize::new(0));
    let hitter = first_hits.clone();
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(move || async move {
            hitter.fetch_add(1, Ordering::SeqCst);
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, "1")],
                "not json",
            )
        }),
    ))
    .await;
    let second_hits = Arc::new(AtomicUsize::new(0));
    let second_hit = second_hits.clone();
    let second = configure_group(
        &fixture,
        Router::new().route(
            "/v1/responses",
            post(
                move |headers: axum::http::HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-backup-key");
                    assert_eq!(body["model"], "backup-model");
                    second_hit.fetch_add(1, Ordering::SeqCst);
                    Json(json!({"status":"completed"}))
                },
            ),
        ),
    )
    .await;
    let direct = fixture
        .responses()
        .json(&json!({"model":TEST_ALIAS}))
        .send()
        .await
        .unwrap();
    assert_eq!(direct.status(), 429);
    assert_eq!(direct.headers()[header::RETRY_AFTER], "1");
    assert!(direct.json::<Value>().await.unwrap()["error"].is_object());
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let routed = fixture
        .responses()
        .json(&json!({"model":"group/fast"}))
        .send()
        .await
        .unwrap();
    assert_eq!(routed.status(), 200);
    assert_eq!(routed.headers()["x-relaynest-provider"], "backup");
    assert_eq!(routed.headers()["x-relaynest-model"], "backup-model");
    let _ = routed.bytes().await.unwrap();
    let again = fixture
        .responses()
        .json(&json!({"model":"group/fast"}))
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 200);
    assert_eq!(again.headers()["x-relaynest-provider"], "backup");
    let _ = again.bytes().await.unwrap();
    let usage = fixture.gateway.view().usage;
    // The first candidate rests for the Retry-After it sent, so the second
    // group request goes straight to the backup.
    assert_eq!(first_hits.load(Ordering::SeqCst), 2);
    assert_eq!(second_hits.load(Ordering::SeqCst), 2);
    assert_eq!(usage.requests, 4);
    assert_eq!(usage.completed, 2);
    assert_eq!(usage.output_tokens, None);
    second.abort();
}

#[tokio::test]
async fn a_partial_stream_or_5xx_never_sends_the_group_request_twice() {
    let fixture = Fixture::new(Router::new().route("/prefix/v1/responses", post(|Json(body): Json<Value>| async move {
        if body["input"] == "unavailable" {
            return (StatusCode::SERVICE_UNAVAILABLE, Body::from("retry later")).into_response();
        }
        sse(Body::from("data: {\"type\":\"response.output_text.delta\",\"delta\":\"first\"}\n\ndata: {\"type\":\"response.failed\"}\n\n"))
    }))).await;
    let second_hits = Arc::new(AtomicUsize::new(0));
    let hit = second_hits.clone();
    let second = configure_group(
        &fixture,
        Router::new().route(
            "/v1/responses",
            post(move || async move {
                hit.fetch_add(1, Ordering::SeqCst);
                StatusCode::OK
            }),
        ),
    )
    .await;
    let error = fixture
        .responses()
        .json(&json!({"model":"group/fast","input":"unavailable"}))
        .send()
        .await
        .unwrap();
    assert_eq!(error.status(), 503);
    let data = fixture
        .responses()
        .json(&json!({"model":"group/fast","stream":true}))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(data.contains("first") && data.contains("response.failed"));
    assert_eq!(
        fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination,
        "invalidResponse"
    );
    assert_eq!(second_hits.load(Ordering::SeqCst), 0);
    second.abort();
}

#[tokio::test]
async fn downstream_cancel_before_headers_does_not_attempt_the_next_member() {
    let (started, dispatch) = oneshot::channel();
    let started = Arc::new(std::sync::Mutex::new(Some(started)));
    let fixture = Fixture::new(Router::new().route(
        "/prefix/v1/responses",
        post(move || async move {
            started.lock().unwrap().take().unwrap().send(()).unwrap();
            std::future::pending::<StatusCode>().await
        }),
    ))
    .await;
    let second_hits = Arc::new(AtomicUsize::new(0));
    let hit = second_hits.clone();
    let second = configure_group(
        &fixture,
        Router::new().route(
            "/v1/responses",
            post(move || async move {
                hit.fetch_add(1, Ordering::SeqCst);
                StatusCode::OK
            }),
        ),
    )
    .await;
    let request = fixture.responses().json(&json!({"model":"group/fast"}));
    let client = tokio::spawn(async move { request.send().await });
    tokio::time::timeout(Duration::from_secs(2), dispatch)
        .await
        .unwrap()
        .unwrap();
    client.abort();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if fixture
                .gateway
                .view()
                .status
                .last_request
                .unwrap()
                .termination
                == "cancelled"
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(second_hits.load(Ordering::SeqCst), 0);
    second.abort();
}

#[cfg(target_os = "macos")]
#[path = "acceptance.rs"]
mod acceptance;

#[tokio::test]
async fn client_protocols_can_stream_tool_calls_from_the_responses_route() {
    let fixture = Fixture::new(Router::new().route("/prefix/v1/responses", post(|Json(body): Json<Value>| async move {
        assert_eq!(body["model"], "actual-model");
        if let Some(result) = body["input"].as_array().unwrap().iter().find(|item| item["type"] == "function_call_output") {
            assert_eq!(result["call_id"], "call_fixture");
            assert_eq!(result["output"], "found");
            return Json(json!({"id":"resp_second","status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"second turn"}]}]})).into_response();
        }
        let item = json!({"type":"function_call","call_id":"call_fixture","name":"lookup","arguments":"{\"item\":42}"});
        let events = [json!({"type":"response.created","response":{"id":"resp_first"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":item}),
            json!({"type":"response.output_item.done","output_index":0,"item":item}),
            json!({"type":"response.completed","response":{"id":"resp_first","output":[item],"status":"completed"}})];
        sse(Body::from(events.iter().map(|event| format!("data: {event}\n\n")).collect::<String>()))
    }))).await;
    for path in ["/v1/messages", "/v1/chat/completions"] {
        let response = fixture.client.post(fixture.url(path)).bearer_auth(TEST_TOKEN)
            .json(&json!({"model":TEST_ALIAS,"stream":true,"messages":[{"role":"user","content":"look up item"}]}))
            .send().await.unwrap();
        assert_eq!(response.status(), 200);
        let stream = response.text().await.unwrap();
        assert!(stream.contains("call_fixture"));
        assert!(stream.contains(if path == "/v1/messages" {
            "message_stop"
        } else {
            "[DONE]"
        }));
        let tool_result = if path == "/v1/messages" {
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"call_fixture","content":"found"}]})
        } else {
            json!({"role":"tool","tool_call_id":"call_fixture","content":"found"})
        };
        let response = fixture.client.post(fixture.url(path)).bearer_auth(TEST_TOKEN)
            .json(&json!({"model":TEST_ALIAS,"messages":[{"role":"user","content":"look up item"},tool_result]})).send().await.unwrap();
        assert_eq!(response.status(), 200);
        assert!(response.text().await.unwrap().contains("second turn"));
    }
    assert_eq!(fixture.gateway.view().usage.completed, 4);
}
