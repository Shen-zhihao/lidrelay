use super::config::{GatewayConfig, Protocol, ProviderKind, ResolvedTarget, inference_url};
use super::http::GatewayShared;
use super::protocol::{self, Bridge, TokenUsage};
use super::providers::chatgpt::{self, Account, AccountState};
use super::routing;
use super::sse::Decoder;
use super::usage::{Delivery, upstream_request_id};
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt, stream};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const MAX_ERROR_BYTES: usize = 1024 * 1024;
const NO_TOKENS: TokenUsage = TokenUsage {
    input: None,
    output: None,
    cache_read: None,
    cache_write: None,
    reasoning: None,
};

pub fn error_json(protocol: Protocol, status: StatusCode, message: &str, code: &str) -> Response {
    let kind = match status.as_u16() {
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        500..=599 => "api_error",
        _ => "invalid_request_error",
    };
    let body = if protocol == Protocol::Messages {
        json!({"type":"error","error":{"type":kind,"message":message}})
    } else {
        json!({"error":{"type":kind,"message":message,"param":null,"code":code}})
    };
    json_response(status, &body)
}

pub fn json_response(status: StatusCode, value: &Value) -> Response {
    response(
        status,
        Body::from(value.to_string()),
        Some(HeaderValue::from_static("application/json")),
    )
}

fn response(status: StatusCode, body: Body, content_type: Option<HeaderValue>) -> Response {
    let mut response = (status, body).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(content_type) = content_type {
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, content_type);
    }
    response
}

pub struct Inference {
    pub protocol: Protocol,
    pub alias: String,
    pub body: Map<String, Value>,
    pub headers: HeaderMap,
}

impl Inference {
    fn error(&self, status: StatusCode, message: &str, code: &str) -> Response {
        error_json(self.protocol, status, message, code)
    }
    fn stream(&self) -> bool {
        self.body
            .get("stream")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

pub async fn proxy(
    shared: Arc<GatewayShared>,
    config: Arc<GatewayConfig>,
    inference: Inference,
) -> Response {
    let Ok(targets) = config.resolve_targets(&inference.alias) else {
        return inference.error(
            StatusCode::NOT_FOUND,
            "模型未配置或已停用。",
            "model_not_found",
        );
    };
    let account = if targets
        .iter()
        .any(|target| target.provider.kind == ProviderKind::ChatgptPlan)
    {
        match shared.chatgpt.selected() {
            Ok(account) => account,
            Err(error) => {
                return inference.error(StatusCode::NOT_FOUND, &error, "model_unavailable");
            }
        }
    } else {
        None
    };
    let mut candidates: Vec<_> = targets
        .into_iter()
        .map(|target| {
            let access = if target.provider.kind == ProviderKind::ApiKey {
                shared.credentials.get(&target.provider.credential_ref)
            } else {
                Ok(None)
            };
            (target, access)
        })
        .collect();
    // Keep every candidate: one resting after a 429 moves behind the ready
    // ones, but is still tried if they cannot take the request.
    candidates.sort_by_key(|(target, _)| shared.provider_resting(&target.provider.id));
    let mut candidates = candidates.into_iter().peekable();
    while let Some((target, access)) = candidates.next() {
        let (response, may_switch) =
            forward(&shared, &inference, &target, access, account.as_ref()).await;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            shared.rest_provider(
                &target.provider.id,
                routing::retry_after(response.headers()).unwrap_or(Duration::from_secs(60)),
            );
        } else if response.status().is_success() {
            shared.clear_rest(&target.provider.id);
        }
        if !may_switch || candidates.peek().is_none() {
            return response;
        }
        tokio::task::yield_now().await;
    }
    inference.error(
        StatusCode::NOT_FOUND,
        "没有可用的上游模型。",
        "model_unavailable",
    )
}

async fn forward(
    shared: &GatewayShared,
    request: &Inference,
    target: &ResolvedTarget,
    access: Result<Option<String>, String>,
    account: Option<&Account>,
) -> (Response, bool) {
    let Some(upstream) = target.provider.upstream_protocol(request.protocol) else {
        return (
            request.error(
                StatusCode::BAD_REQUEST,
                "所选上游不支持此客户端协议。",
                "unsupported_protocol",
            ),
            true,
        );
    };
    if !protocol::supports(request.protocol, upstream) {
        return (
            request.error(
                StatusCode::BAD_REQUEST,
                "所选上游不支持此客户端协议。",
                "unsupported_protocol",
            ),
            true,
        );
    }
    let mut outbound = match protocol::outbound(request.protocol, upstream, &request.body) {
        Ok(body) => body,
        Err(error) => {
            return (
                request.error(StatusCode::BAD_REQUEST, error, "unsupported_request"),
                false,
            );
        }
    };
    outbound.insert("model".into(), Value::String(target.upstream_model.clone()));
    let (url, key) = match target.provider.kind {
        ProviderKind::ApiKey => match (inference_url(&target.provider, upstream), access) {
            (Ok(url), Ok(Some(key))) if !key.is_empty() => (url.to_string(), key),
            (_, Err(error)) | (Err(error), _) => {
                return (
                    request.error(StatusCode::NOT_FOUND, &error, "model_unavailable"),
                    true,
                );
            }
            _ => {
                return (
                    request.error(
                        StatusCode::NOT_FOUND,
                        "供应商缺少 API Key。",
                        "model_unavailable",
                    ),
                    true,
                );
            }
        },
        ProviderKind::ChatgptPlan => {
            let Some(account) = account else {
                return (
                    request.error(
                        StatusCode::NOT_FOUND,
                        "请先授权并选择 ChatGPT 账号。",
                        "model_unavailable",
                    ),
                    true,
                );
            };
            if !account.offers(&target.upstream_model) {
                let message = match account.status() {
                    AccountState::Expired => "ChatGPT 授权已过期，请重新登录。",
                    AccountState::MissingScope => "该 ChatGPT 账号缺少套餐权限。",
                    _ => "所选 ChatGPT 账号无法使用此模型。",
                };
                return (
                    request.error(StatusCode::NOT_FOUND, message, "model_unavailable"),
                    true,
                );
            }
            if let Err(message) = chatgpt::prepare_request(&mut outbound) {
                return (
                    request.error(StatusCode::BAD_REQUEST, &message, "unsupported_request"),
                    false,
                );
            }
            let tokens = match shared.chatgpt.ensure_access(&account.id).await {
                Ok(tokens) => tokens,
                Err(error) => {
                    return (
                        request.error(StatusCode::NOT_FOUND, &error, "chatgpt_auth_unavailable"),
                        false,
                    );
                }
            };
            (shared.chatgpt.endpoints.responses_url(), tokens.access)
        }
    };
    let mut builder = shared
        .client
        .post(url)
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::ACCEPT_ENCODING, "identity")
        .json(&outbound);
    if upstream == Protocol::Messages {
        let version = request
            .headers
            .get("anthropic-version")
            .cloned()
            .unwrap_or_else(|| HeaderValue::from_static("2023-06-01"));
        builder = builder.header("anthropic-version", version);
        for beta in request.headers.get_all("anthropic-beta") {
            builder = builder.header("anthropic-beta", beta);
        }
    }
    if target.provider.auth.uses_x_api_key(upstream) {
        builder = builder.header("x-api-key", key.as_str());
    }
    if target.provider.auth.uses_bearer(upstream) {
        builder = builder.bearer_auth(&key);
    }
    let mut delivery =
        shared
            .metrics
            .begin(&request.alias, target, account.map(Account::display_name));
    let raw = match tokio::time::timeout(shared.upstream_timeout, builder.send()).await {
        Ok(Ok(response)) => response,
        result => {
            let (status, reason, may_switch) = match result {
                Ok(Err(error)) if !error.is_timeout() => (
                    StatusCode::BAD_GATEWAY,
                    "无法连接上游服务。",
                    routing::can_switch_after_transport(&error),
                ),
                _ => (StatusCode::GATEWAY_TIMEOUT, "上游服务响应超时。", false),
            };
            delivery.finish("upstreamError", NO_TOKENS, Some(reason));
            return (
                request.error(status, reason, "upstream_unreachable"),
                may_switch,
            );
        }
    };
    let status = raw.status();
    let headers = raw.headers().clone();
    let request_id = upstream_request_id(&headers);
    delivery.headers(status.as_u16(), request_id.clone());
    let mut result = if !status.is_success() {
        let body = read_bytes(raw, MAX_ERROR_BYTES, shared.upstream_timeout)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or(Value::Null);
        let reason = failure_reason(delivery.is_plan(), status.as_u16(), &body);
        delivery.finish("upstreamError", NO_TOKENS, Some(reason));
        request.error(status, reason, "upstream_error")
    } else {
        success(shared, request, upstream, raw, delivery).await
    };
    if let Some(value) = headers.get(header::RETRY_AFTER) {
        result
            .headers_mut()
            .insert(header::RETRY_AFTER, value.clone());
    }
    for (name, value) in [
        ("x-relaynest-alias", Some(request.alias.as_str())),
        ("x-relaynest-provider", Some(target.provider.id.as_str())),
        ("x-relaynest-model", Some(target.upstream_model.as_str())),
        ("x-relaynest-upstream-request-id", request_id.as_deref()),
        (
            "x-relaynest-account",
            account.map(|account| account.id.as_str()),
        ),
    ] {
        if let Some(value) = value.and_then(|value| HeaderValue::from_str(value).ok()) {
            result.headers_mut().insert(name, value);
        }
    }
    (result, routing::can_switch_after_status(status))
}

fn failure_reason(plan: bool, status: u16, body: &Value) -> &'static str {
    if plan && let Some(reason) = chatgpt::plan_error(body, status) {
        return reason;
    }
    match status {
        400 | 422 => "上游拒绝了请求参数。",
        401 | 403 => "上游拒绝鉴权，请检查供应商凭据和权限。",
        404 => "上游模型不可用。",
        429 => "上游请求受限，请稍后再试。",
        504 => "上游服务响应超时。",
        _ => "上游服务返回错误。",
    }
}

async fn success(
    shared: &GatewayShared,
    request: &Inference,
    upstream: Protocol,
    raw: reqwest::Response,
    mut delivery: Delivery,
) -> Response {
    let status = raw.status();
    let content_type = raw.headers().get(header::CONTENT_TYPE).cloned();
    let sse = content_type
        .as_ref()
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| {
            kind.split(';')
                .next()
                .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/event-stream"))
        });
    let translated = request.protocol != upstream;
    let include_usage = request
        .body
        .get("stream_options")
        .and_then(|options| options["include_usage"].as_bool())
        .unwrap_or(false);
    if raw
        .headers()
        .get(header::CONTENT_ENCODING)
        .is_some_and(|encoding| encoding != "identity")
    {
        delivery.finish(
            "invalidResponse",
            NO_TOKENS,
            Some("上游返回了未协商的编码。"),
        );
        return request.error(
            StatusCode::BAD_GATEWAY,
            "上游返回了未协商的编码。",
            "unsupported_encoding",
        );
    }
    if sse && (request.stream() || upstream != Protocol::Responses) {
        let bridge =
            translated.then(|| Bridge::new(request.protocol, request.alias.clone(), include_usage));
        let shutdown = shared.shutdown.clone();
        let online = raw
            .bytes_stream()
            .take_until(shutdown.clone().cancelled_owned())
            .boxed();
        let state = Streaming {
            decoder: Decoder::default(),
            upstream,
            counts: NO_TOKENS,
            finish_reason: None,
            terminal: false,
            delivery,
            bridge,
        };
        let bytes = stream::unfold(Some((online, state)), move |state| {
            let shutdown = shutdown.clone();
            async move {
                let (mut online, mut stream) = state?;
                loop {
                    match online.next().await {
                        Some(Ok(bytes)) => {
                            let (converted, stop) = stream.observe(&bytes);
                            let chunk = if stream.bridge.is_some() {
                                Bytes::from(converted)
                            } else {
                                bytes
                            };
                            if stop {
                                return Some((Ok(chunk), None));
                            }
                            if !chunk.is_empty() {
                                return Some((Ok(chunk), Some((online, stream))));
                            }
                        }
                        Some(Err(_)) => {
                            let reason = "上游响应流中断。";
                            stream.settle("upstreamError", Some(reason));
                            return Some(match stream.bridge.as_mut() {
                                Some(bridge) => (Ok(Bytes::from(bridge.error(reason))), None),
                                None => (Err(std::io::Error::other(reason)), None),
                            });
                        }
                        None if shutdown.is_cancelled() => {
                            stream.settle("cancelled", None);
                            return None;
                        }
                        None => {
                            if stream.terminal {
                                return None;
                            }
                            let termination = if stream.upstream == Protocol::ChatCompletions {
                                stream.finish_reason.unwrap_or("streamEnded")
                            } else {
                                "streamEnded"
                            };
                            stream.settle(termination, None);
                            return stream.bridge.as_mut().map(|bridge| {
                                (
                                    Ok(Bytes::from(bridge.error("上游流未返回完成事件。"))),
                                    None,
                                )
                            });
                        }
                    }
                }
            }
        });
        return response(status, Body::from_stream(bytes), content_type);
    }
    let result = if sse {
        collect_sse(raw, shared.upstream_timeout)
            .await
            .map(|value| (value, None))
    } else {
        read_bytes(raw, MAX_RESPONSE_BYTES, shared.upstream_timeout)
            .await
            .map(|bytes| {
                (
                    serde_json::from_slice(&bytes).unwrap_or(Value::Null),
                    Some(bytes),
                )
            })
    };
    let (value, bytes) = match result {
        Ok(result) => result,
        Err(status) => {
            let reason = if status == StatusCode::GATEWAY_TIMEOUT {
                "上游服务响应超时。"
            } else {
                "上游连接中断或响应无效。"
            };
            delivery.finish("upstreamError", NO_TOKENS, Some(reason));
            return request.error(status, reason, "upstream_read_error");
        }
    };
    let completed = match upstream {
        Protocol::Responses => value["status"] == "completed",
        Protocol::ChatCompletions => value["choices"][0]["finish_reason"]
            .as_str()
            .is_some_and(complete_chat),
        Protocol::Messages => value["stop_reason"].as_str().is_some_and(complete_message),
    };
    let counts = protocol::tokens(upstream, &value["usage"]);
    let reason = chatgpt::plan_error(&value, 200).filter(|_| delivery.is_plan());
    if sse && matches!(value["type"].as_str(), Some("response.failed" | "error")) {
        delivery.finish("invalidResponse", counts, reason);
        return request.error(
            StatusCode::BAD_GATEWAY,
            reason.unwrap_or("上游模型未完成请求。"),
            "upstream_incomplete",
        );
    }
    if request.stream() && !sse {
        let whole = if translated {
            match protocol::response_json(request.protocol, &request.alias, &value) {
                Ok(value) => value,
                Err(error) => {
                    delivery.finish("invalidResponse", counts, Some(error));
                    return request.error(StatusCode::BAD_GATEWAY, error, "upstream_incomplete");
                }
            }
        } else {
            value.clone()
        };
        let Some(frames) =
            protocol::whole_stream(request.protocol, &request.alias, &whole, include_usage)
        else {
            delivery.finish("invalidResponse", counts, Some("上游响应无法转换为流。"));
            return request.error(
                StatusCode::BAD_GATEWAY,
                "上游响应无法转换为流。",
                "upstream_incomplete",
            );
        };
        delivery.finish(
            if completed {
                "completed"
            } else {
                "invalidResponse"
            },
            counts,
            reason,
        );
        return response(
            status,
            Body::from(frames),
            Some(HeaderValue::from_static("text/event-stream")),
        );
    }
    let result = if translated {
        match protocol::response_json(request.protocol, &request.alias, &value) {
            Ok(value) => json_response(status, &value),
            Err(error) => {
                delivery.finish("invalidResponse", counts, Some(error));
                return request.error(StatusCode::BAD_GATEWAY, error, "upstream_incomplete");
            }
        }
    } else if let Some(bytes) = bytes {
        response(status, Body::from(bytes), content_type)
    } else {
        json_response(status, &value)
    };
    delivery.finish(
        if completed {
            "completed"
        } else {
            "invalidResponse"
        },
        counts,
        reason,
    );
    result
}

async fn read_bytes(
    mut upstream: reqwest::Response,
    limit: usize,
    time_limit: Duration,
) -> Result<Vec<u8>, StatusCode> {
    tokio::time::timeout(time_limit, async {
        let mut bytes = Vec::new();
        while let Some(chunk) = upstream.chunk().await.map_err(transport_status)? {
            if bytes.len() + chunk.len() > limit {
                return Err(StatusCode::BAD_GATEWAY);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
}

fn transport_status(error: reqwest::Error) -> StatusCode {
    if error.is_timeout() {
        StatusCode::GATEWAY_TIMEOUT
    } else {
        StatusCode::BAD_GATEWAY
    }
}

async fn collect_sse(
    mut response: reqwest::Response,
    timeout: Duration,
) -> Result<Value, StatusCode> {
    tokio::time::timeout(timeout, async {
        let mut decoder = Decoder::default();
        while let Some(chunk) = response.chunk().await.map_err(transport_status)? {
            for data in decoder.feed(&chunk) {
                let Ok(mut event) = serde_json::from_slice::<Value>(&data) else {
                    continue;
                };
                match event["type"].as_str() {
                    Some("response.completed" | "response.incomplete")
                        if event["response"].is_object() =>
                    {
                        event["response"]["status"] = if event["type"] == "response.completed" {
                            json!("completed")
                        } else {
                            json!("incomplete")
                        };
                        return Ok(event["response"].take());
                    }
                    Some("response.failed" | "error") => return Ok(event),
                    _ => {}
                }
            }
        }
        Err(StatusCode::BAD_GATEWAY)
    })
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
}

fn complete_chat(reason: &str) -> bool {
    matches!(reason, "stop" | "tool_calls" | "function_call")
}
fn complete_message(reason: &str) -> bool {
    matches!(
        reason,
        "end_turn" | "tool_use" | "stop_sequence" | "pause_turn"
    )
}

struct Streaming {
    decoder: Decoder,
    upstream: Protocol,
    counts: TokenUsage,
    finish_reason: Option<&'static str>,
    terminal: bool,
    delivery: Delivery,
    bridge: Option<Bridge>,
}

impl Streaming {
    fn observe(&mut self, chunk: &[u8]) -> (String, bool) {
        let mut output = String::new();
        for data in self.decoder.feed(chunk) {
            if self.terminal {
                break;
            }
            if self.upstream == Protocol::ChatCompletions && data.as_ref() == b"[DONE]" {
                self.settle(self.finish_reason.unwrap_or("streamEnded"), None);
                continue;
            }
            let Ok(event) = serde_json::from_slice::<Value>(&data) else {
                continue;
            };
            let usage = event
                .get("usage")
                .or_else(|| event.pointer("/response/usage"))
                .or_else(|| event.pointer("/message/usage"))
                .unwrap_or(&Value::Null);
            self.counts = self.counts.merge(protocol::tokens(self.upstream, usage));
            let reason = chatgpt::plan_error(&event, 200).filter(|_| self.delivery.is_plan());
            if let Some(bridge) = &mut self.bridge {
                match bridge.event(&event) {
                    Ok(frames) => output.push_str(&frames),
                    Err(error) => {
                        let reason = reason.unwrap_or(error);
                        output.push_str(&bridge.error(reason));
                        self.settle("invalidResponse", Some(reason));
                        return (output, true);
                    }
                }
            }
            match (self.upstream, event["type"].as_str()) {
                (Protocol::Responses, Some("response.completed"))
                    if event["response"].is_object() =>
                {
                    self.settle("completed", None)
                }
                (_, Some("response.failed" | "response.incomplete" | "error")) => {
                    self.settle("invalidResponse", reason)
                }
                (Protocol::Messages, Some("message_delta")) => {
                    if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                        self.finish_reason = Some(if complete_message(reason) {
                            "completed"
                        } else {
                            "invalidResponse"
                        });
                    }
                }
                (Protocol::Messages, Some("message_stop")) => {
                    self.settle(self.finish_reason.unwrap_or("invalidResponse"), None)
                }
                (Protocol::ChatCompletions, _) => {
                    if event.get("error").is_some_and(|error| !error.is_null()) {
                        self.settle("invalidResponse", None);
                    }
                    if let Some(reason) = event["choices"][0]["finish_reason"].as_str() {
                        self.finish_reason = Some(if complete_chat(reason) {
                            "completed"
                        } else {
                            "invalidResponse"
                        });
                    }
                }
                _ => {}
            }
        }
        let done = self.terminal && self.bridge.is_some();
        (output, done)
    }

    fn settle(&mut self, termination: &'static str, reason: Option<&'static str>) {
        self.terminal = true;
        self.delivery.finish(termination, self.counts, reason);
    }
}
