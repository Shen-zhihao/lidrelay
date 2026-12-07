use super::{Fixture, TEST_ALIAS, TEST_TOKEN, sse};
use crate::gateway::{agents, config::Protocol};
use axum::Router;
use axum::body::Body;
use axum::extract::Json;
use axum::http::{HeaderMap, header};
use axum::routing::post;
use futures_util::stream;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::oneshot;

struct ClientHome {
    root: tempfile::TempDir,
    workdir: PathBuf,
    bin: PathBuf,
    home: PathBuf,
}

impl ClientHome {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let workdir = root.path().join("workdir");
        let bin = root.path().join("bin");
        let home = root.path().join("home");
        for folder in [&workdir, &bin, &home] {
            std::fs::create_dir(folder).unwrap();
        }
        Self {
            root,
            workdir,
            bin,
            home,
        }
    }

    fn command(&self, executable: impl AsRef<Path>) -> Command {
        let mut command = Command::new(executable.as_ref());
        command
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .current_dir(&self.workdir)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env("CODEX_HOME", self.root.path().join("codex"))
            .env("CLAUDE_CONFIG_DIR", self.root.path().join("claude"))
            .env("XDG_CONFIG_HOME", self.root.path().join("config"))
            .env("XDG_DATA_HOME", self.root.path().join("data"))
            .env("XDG_CACHE_HOME", self.root.path().join("cache"))
            .env("XDG_STATE_HOME", self.root.path().join("state"))
            .env("OPENCODE_DISABLE_MODELS_FETCH", "true")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "true")
            .env("RELAYNEST_GATEWAY_TOKEN", TEST_TOKEN)
            .env("NO_COLOR", "1");
        command
    }

    fn link_cli(&self, name: &str, variable: &str) -> PathBuf {
        let source = std::env::var_os(variable)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| {
                panic!("Provide the absolute path to the official CLI in {variable}")
            });
        let path = self.bin.join(name);
        std::os::unix::fs::symlink(source, &path).unwrap();
        path
    }
}

async fn run(mut command: Command) -> String {
    let output = tokio::time::timeout(Duration::from_secs(45), command.output())
        .await
        .expect("CLI timeout")
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn response_events(id: &str, item: Value, delta: Option<&str>) -> String {
    let mut events = vec![
        json!({"type":"response.created","response":{"id":id}}),
        json!({"type":"response.output_item.added","output_index":0,"item":item}),
    ];
    if let Some(delta) = delta {
        events.push(json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"item_id":item["id"],"delta":delta}));
    }
    events.push(json!({"type":"response.output_item.done","output_index":0,"item":item}));
    events.push(json!({"type":"response.completed","response":{"id":id,"status":"completed","output":[item],"usage":{"input_tokens":11,"output_tokens":2,"total_tokens":13}}}));
    events
        .iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect()
}

fn text_response(id: &str, text: &str) -> String {
    response_events(
        id,
        json!({"type":"message","id":format!("msg_{id}"),"role":"assistant","content":[{"type":"output_text","text":text,"annotations":[]}]}),
        Some(text),
    )
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires official codex-cli via RELAYNEST_TEST_CODEX"]
async fn real_codex_profile_keeps_the_original_provider_and_completes_a_tool_turn() {
    let original_hits = Arc::new(AtomicUsize::new(0));
    let hits = original_hits.clone();
    let original = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let original_url = format!("http://{}/v1", original.local_addr().unwrap());
    let original_task = tokio::spawn(async move {
        let router = Router::new().route(
            "/v1/responses",
            post(
                move |headers: HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(
                        headers[header::AUTHORIZATION],
                        "Bearer original-fixture-key"
                    );
                    assert_eq!(body["model"], "original-model");
                    hits.fetch_add(1, Ordering::SeqCst);
                    sse(Body::from(text_response("resp_a", "Original endpoint A")))
                },
            ),
        );
        axum::serve(original, router).await.unwrap();
    });
    let (delivered, sent) = oneshot::channel();
    let notification = Arc::new(Mutex::new(Some(delivered)));
    let upstream_hits = Arc::new(AtomicUsize::new(0));
    let hits = upstream_hits.clone();
    let fixture = Fixture::new(Router::new().route("/prefix/v1/responses", post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
        assert_eq!(headers[header::AUTHORIZATION], "Bearer test-upstream-key");
        assert_eq!(body["model"], "actual-model");
        let index = hits.fetch_add(1, Ordering::SeqCst);
        match index {
            0 => {
                assert!(body["tools"].as_array().unwrap().iter().any(|tool| tool["name"] == "exec_command"));
                let call = json!({"type":"function_call","id":"fc_fixture","call_id":"call_fixture","name":"exec_command","arguments":"{\"cmd\":\"cat fixture.txt\"}"});
                sse(Body::from(response_events("resp_tool", call, None)))
            }
            1 => {
                assert!(body["input"].as_array().unwrap().iter().any(|item| item["type"] == "function_call_output" && item["call_id"] == "call_fixture" && item["output"].to_string().contains("relaynest-fixture-content")));
                sse(Body::from(text_response("resp_b", "Tool result verified by endpoint B")))
            }
            2 => {
                assert!(body["input"].to_string().contains("Tool result verified by endpoint B"));
                sse(Body::from(text_response("resp_followup", "Same session follow-up from endpoint B")))
            }
            _ => {
                let notify = notification.lock().unwrap().take().unwrap();
                let stream = stream::once(async move {
                    let _ = notify.send(());
                    Ok::<_, std::io::Error>("data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_cancel\"}}\n\n")
                });
                use futures_util::StreamExt;
                sse(Body::from_stream(stream.chain(stream::pending())))
            }
        }
    }))).await;
    let home = ClientHome::new();
    let binary = home.link_cli("codex", "RELAYNEST_TEST_CODEX");
    eprintln!(
        "{}",
        run({
            let mut cmd = home.command(&binary);
            cmd.arg("--version");
            cmd
        })
        .await
        .trim()
    );
    let codex_home = home.root.path().join("codex");
    std::fs::create_dir(&codex_home).unwrap();
    let original_config = format!(
        "model = 'original-model'\nmodel_provider = 'original'\n[model_providers.original]\nname = 'Original'\nbase_url = '{original_url}'\nenv_key = 'ORIGINAL_FIXTURE_TOKEN'\nrequest_max_retries = 0\nstream_max_retries = 0\n"
    );
    std::fs::write(codex_home.join("config.toml"), &original_config).unwrap();
    std::fs::write(codex_home.join("auth.json"), b"{}\n").unwrap();
    std::fs::write(
        home.workdir.join("fixture.txt"),
        "relaynest-fixture-content\n",
    )
    .unwrap();
    agents::codex::preview_profile(&codex_home, &fixture.url("/v1"), TEST_ALIAS)
        .unwrap()
        .apply()
        .unwrap();
    let command = |profile: bool| {
        let mut command = home.command(&binary);
        command
            .env("ORIGINAL_FIXTURE_TOKEN", "original-fixture-key")
            .args([
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "check_for_update_on_startup=false",
                "-s",
                "read-only",
                "exec",
                "--skip-git-repo-check",
                "--json",
            ]);
        if profile {
            command.args(["--profile", "relaynest"]);
        }
        command
    };
    let mut direct = command(false);
    direct.args(["--ephemeral", "Say which endpoint you received"]);
    assert!(run(direct).await.contains("Original endpoint A"));
    let mut through = command(true);
    through.arg("Read fixture.txt and report the result");
    let transcript = run(through).await;
    assert!(transcript.contains("Tool result verified by endpoint B"));
    let thread = transcript
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|event| event["thread_id"].as_str().map(str::to_owned))
        .unwrap();
    let mut resume = command(true);
    resume.args(["resume", &thread, "What did the tool find?"]);
    assert!(
        run(resume)
            .await
            .contains("Same session follow-up from endpoint B")
    );
    let mut cancel = command(true);
    cancel
        .args(["--ephemeral", "Wait on the unfinished response"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = cancel.spawn().unwrap();
    tokio::time::timeout(Duration::from_secs(20), sent)
        .await
        .unwrap()
        .unwrap();
    child.kill().await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while fixture
            .gateway
            .view()
            .status
            .last_request
            .unwrap()
            .termination
            != "cancelled"
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    agents::codex::preview_profile_removal(&codex_home)
        .unwrap()
        .apply()
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(codex_home.join("config.toml")).unwrap(),
        original_config
    );
    assert_eq!(
        std::fs::read(codex_home.join("auth.json")).unwrap(),
        b"{}\n"
    );
    assert_eq!(original_hits.load(Ordering::SeqCst), 1);
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 4);
    original_task.abort();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires official Claude Code and OpenCode via RELAYNEST_TEST_CLAUDE and RELAYNEST_TEST_OPENCODE"]
async fn real_claude_code_and_opencode_use_the_generated_launchers() {
    let fixture = Fixture::new(Router::new()
        .route("/prefix/v1/messages", post(|headers: HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers["x-api-key"], "test-upstream-key");
            assert!(headers.contains_key("anthropic-version"));
            assert_eq!(body["model"], "actual-model");
            let events = [
                json!({"type":"message_start","message":{"id":"msg_fixture","type":"message","role":"assistant","model":"actual-model","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":2,"output_tokens":0}}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"RelayNest Messages verified"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":4}}),
                json!({"type":"message_stop"}),
            ];
            sse(Body::from(events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect::<String>()))
        }))
        .route("/prefix/v1/chat/completions", post(|headers: HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers[header::AUTHORIZATION], "Bearer test-upstream-key");
            assert_eq!(body["model"], "actual-model");
            let text = "data: {\"id\":\"chatcmpl_1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"actual-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"RelayNest Chat Completions verified\"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"chatcmpl_1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"actual-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
            sse(Body::from(text))
        }))).await;
    let home = ClientHome::new();
    let claude = home.link_cli("claude", "RELAYNEST_TEST_CLAUDE");
    let opencode = home.link_cli("opencode", "RELAYNEST_TEST_OPENCODE");
    for binary in [claude, opencode] {
        let mut command = home.command(binary);
        command.arg("--version");
        eprintln!("{}", run(command).await.trim());
    }
    let directory = home.root.path().join("launchers");
    let mut config = fixture.gateway.config();
    config.providers[0].protocol = Protocol::Messages;
    fixture.gateway.save_config(config).unwrap();
    let alias = "work/claude-fixture";
    let mut config = fixture.gateway.config();
    config.routes[0].alias = alias.into();
    fixture.gateway.save_config(config).unwrap();
    let launch = agents::claude_code::preview(&directory, &fixture.url(""), alias, false).unwrap();
    let path = launch.preview.path.clone();
    launch.apply().unwrap();
    let mut command = home.command("/bin/sh");
    command
        .arg(path)
        .args(["-p", "Reply with the fixture marker"]);
    assert!(run(command).await.contains("RelayNest Messages verified"));
    agents::claude_code::preview(&directory, "", "", true)
        .unwrap()
        .apply()
        .unwrap();
    let mut config = fixture.gateway.config();
    config.providers[0].protocol = Protocol::ChatCompletions;
    config.routes[0].alias = TEST_ALIAS.into();
    fixture.gateway.save_config(config).unwrap();
    let launch = agents::open_code::preview(
        &directory,
        &fixture.url("/v1"),
        &[TEST_ALIAS.into()],
        TEST_ALIAS,
        false,
    )
    .unwrap();
    let path = launch.preview.path.clone();
    launch.apply().unwrap();
    let mut command = home.command("/bin/sh");
    command
        .arg(path)
        .args(["run", "Reply with the fixture marker"]);
    assert!(
        run(command)
            .await
            .contains("RelayNest Chat Completions verified")
    );
    agents::open_code::preview(&directory, "", &[], "", true)
        .unwrap()
        .apply()
        .unwrap();
    assert!(std::fs::read_dir(directory).unwrap().next().is_none());
}
