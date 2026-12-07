use super::chatgpt::{Account, ChatgptEndpoints, get_json};
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::{Router, routing::get};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use rand::RngCore;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use url::Url;

pub const RESOURCE: &str = "https://api.openai.com/v1";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const DYNAMIC_CLIENT: &str = "dynamic_agent_client";
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

type CallbackResult = Option<Callback>;

pub fn random_url_safe(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buffer);
    URL_SAFE_NO_PAD.encode(buffer)
}

pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn host_id(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(contents) => {
            return contents
                .trim()
                .strip_prefix("urn:uuid:")
                .filter(|uuid| {
                    uuid.len() == 36
                        && uuid
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
                })
                .map(|uuid| format!("urn:uuid:{uuid}"))
                .ok_or_else(|| "已保存的 ChatGPT 授权标识无效。".into());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err("无法读取 ChatGPT 授权标识。".into()),
    }
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let id = format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    );
    let write = || -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        writeln!(temp, "{id}")?;
        temp.persist_noclobber(path)?;
        Ok(())
    };
    write().map_err(|_| "无法保存 ChatGPT 授权标识。".to_string())?;
    Ok(id)
}

pub struct LoginParameters {
    pub redirect: String,
    pub state: String,
    pub nonce: String,
    pub verifier: String,
}

impl LoginParameters {
    pub fn new(port: u16) -> Self {
        Self {
            redirect: format!("http://127.0.0.1:{port}/auth/callback"),
            state: random_url_safe(32),
            nonce: random_url_safe(32),
            verifier: random_url_safe(48),
        }
    }

    pub fn authorize_url(
        &self,
        endpoints: &ChatgptEndpoints,
        host_id: &str,
        again: Option<&Account>,
    ) -> Result<Url, String> {
        let mut url = Url::parse(&endpoints.authorize_url)
            .map_err(|_| "ChatGPT 授权地址无效。".to_string())?;
        let mut query = url.query_pairs_mut();
        query.extend_pairs([
            ("response_type", "code"),
            ("redirect_uri", &self.redirect),
            ("resource", RESOURCE),
            ("scope", SCOPES),
            ("state", &self.state),
            ("nonce", &self.nonce),
            ("code_challenge", &pkce_challenge(&self.verifier)),
            ("code_challenge_method", "S256"),
            ("ext_agent_host_id", host_id),
        ]);
        if let Some(account) = again {
            query.append_pair("client_id", &account.client_id);
            if let Some(tokens) = &account.tokens
                && !tokens.id_token.is_empty()
            {
                query.append_pair("id_token_hint", &tokens.id_token);
            }
            if !account.email.is_empty() {
                query.append_pair("login_hint", &account.email);
            }
        } else {
            query.append_pair("client_id", DYNAMIC_CLIENT);
            query.append_pair("agent_name_hint", "RelayNest");
        }
        drop(query);
        Ok(url)
    }
}

#[derive(Debug)]
pub struct Callback {
    pub code: String,
    pub client_id: Option<String>,
}

impl Callback {
    pub fn issued_client(&self, again: Option<&Account>) -> Result<String, String> {
        if let Some(account) = again {
            if self
                .client_id
                .as_ref()
                .is_some_and(|id| id != &account.client_id)
            {
                return Err("授权结果与所选 ChatGPT 账号不匹配。".into());
            }
            return Ok(account.client_id.clone());
        }
        self.client_id
            .as_ref()
            .filter(|id| {
                id.as_str() != DYNAMIC_CLIENT
                    && id.len() <= 256
                    && !id.is_empty()
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            })
            .cloned()
            .ok_or_else(|| "ChatGPT 注册尚未完成，请重新登录。".into())
    }
}

struct CallbackState {
    host: String,
    expected_state: String,
    response: Mutex<Option<oneshot::Sender<CallbackResult>>>,
}

pub async fn wait_for_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<CallbackResult, String> {
    let address = listener
        .local_addr()
        .map_err(|_| "无法启动授权回调。".to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "无法启动授权回调。".to_string())?;
    let listener = tokio::net::TcpListener::from_std(listener)
        .map_err(|_| "无法启动授权回调。".to_string())?;
    let (send, receive) = oneshot::channel();
    let shared = Arc::new(CallbackState {
        host: address.to_string(),
        expected_state: expected_state.into(),
        response: Mutex::new(Some(send)),
    });
    let router = Router::new()
        .route("/auth/callback", get(callback))
        .with_state(shared);
    let stop = CancellationToken::new();
    let _on_drop = stop.clone().drop_guard();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(stop.cancelled_owned())
            .await;
    });
    tokio::time::timeout(timeout, receive)
        .await
        .map_err(|_| "授权已超时，请重试。".to_string())?
        .map_err(|_| "无法接收授权回调。".to_string())
}

async fn callback(
    State(shared): State<Arc<CallbackState>>,
    headers: HeaderMap,
    OriginalUri(uri): OriginalUri,
) -> Response {
    if headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        != Some(shared.host.as_str())
    {
        return callback_page(StatusCode::BAD_REQUEST, "授权回调地址无效。");
    }
    let mut params = HashMap::new();
    for (key, value) in url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()) {
        if params.insert(key, value).is_some() {
            return callback_page(StatusCode::BAD_REQUEST, "授权回调格式无效。");
        }
    }
    if !params
        .get("state")
        .is_some_and(|state| bool::from(state.as_bytes().ct_eq(shared.expected_state.as_bytes())))
    {
        return callback_page(
            StatusCode::BAD_REQUEST,
            "授权状态不匹配。请返回原授权页面。",
        );
    }
    let outcome = if params.contains_key("error") {
        None
    } else if let Some(code) = params
        .get("code")
        .filter(|code| !code.is_empty() && code.len() <= 4096)
    {
        Some(Callback {
            code: code.to_string(),
            client_id: params.get("client_id").map(ToString::to_string),
        })
    } else {
        return callback_page(StatusCode::BAD_REQUEST, "授权回调缺少代码。");
    };
    let mut response = shared
        .response
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let Some(response) = response.take() else {
        return callback_page(StatusCode::CONFLICT, "已收到授权回调。");
    };
    let message = if outcome.is_some() {
        "已收到授权回调，请返回续流查看授权结果。"
    } else {
        "授权未完成，请返回续流。"
    };
    let _ = response.send(outcome);
    callback_page(StatusCode::OK, message)
}

fn callback_page(status: StatusCode, message: &str) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store"), (header::REFERRER_POLICY, "no-referrer"), (header::CONTENT_SECURITY_POLICY, "default-src 'none'")],
        Html(format!("<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>续流</title><p>{message}</p>"))).into_response()
}

#[derive(Deserialize)]
struct Discovery {
    jwks_uri: String,
}

pub struct VerifiedClaims {
    pub subject: String,
    pub email: String,
    pub plan: String,
}

pub async fn verify_id_token(
    client: &reqwest::Client,
    endpoints: &ChatgptEndpoints,
    id_token: &str,
    client_id: &str,
    nonce: Option<&str>,
) -> Result<VerifiedClaims, String> {
    let header = decode_header(id_token).map_err(|_| "身份凭据格式无效。".to_string())?;
    let kid = header
        .kid
        .as_deref()
        .filter(|_| header.alg == Algorithm::RS256)
        .ok_or_else(|| "身份凭据签名无法验证。".to_string())?;
    let discovery: Discovery = get_json(client, endpoints.discovery_url()).await?;
    let jwks: JwkSet = get_json(
        client,
        endpoints.verified_issuer_endpoint(&discovery.jwks_uri)?,
    )
    .await?;
    let jwk = jwks
        .find(kid)
        .ok_or_else(|| "身份凭据签名无法验证。".to_string())?;
    let key = DecodingKey::from_jwk(jwk).map_err(|_| "身份凭据签名无法验证。".to_string())?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_required_spec_claims(&["iss", "aud", "exp", "sub"]);
    validation.set_issuer(&[&endpoints.issuer]);
    validation.set_audience(&[client_id]);
    validation.leeway = 0;
    let data = decode::<Value>(id_token, &key, &validation)
        .map_err(|_| "身份凭据验证失败。".to_string())?;
    let claims = data.claims;
    let multiple_audiences = claims["aud"]
        .as_array()
        .is_some_and(|audience| audience.len() > 1);
    if nonce.is_some_and(|nonce| claims["nonce"].as_str() != Some(nonce))
        || ((multiple_audiences || claims.get("azp").is_some())
            && claims["azp"].as_str() != Some(client_id))
    {
        return Err("身份凭据与本次授权不匹配。".into());
    }
    let subject = claims["sub"]
        .as_str()
        .filter(|subject| !subject.is_empty())
        .ok_or_else(|| "身份凭据缺少账号标识。".to_string())?;
    Ok(VerifiedClaims {
        subject: subject.into(),
        email: claims["email"].as_str().unwrap_or("").into(),
        plan: claims["https://api.openai.com/auth"]["chatgpt_plan_type"]
            .as_str()
            .unwrap_or("")
            .into(),
    })
}

pub fn open_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("/usr/bin/open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    let mut child = command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "无法打开系统浏览器。".to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn callback_listener() -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_uses_the_same_loopback_uri_and_pkce_parameters() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let request = LoginParameters::new(49152);
        let url = request
            .authorize_url(&ChatgptEndpoints::default(), "urn:uuid:test", None)
            .unwrap();
        let params: HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(
            params["redirect_uri"],
            "http://127.0.0.1:49152/auth/callback"
        );
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["nonce"], request.nonce);
        assert_eq!(params["client_id"], "dynamic_agent_client");
    }

    #[tokio::test]
    async fn wrong_state_does_not_consume_the_attempt_and_valid_code_is_single_use() {
        let listener = callback_listener().unwrap();
        let base = format!("http://{}/auth/callback", listener.local_addr().unwrap());
        let task = tokio::spawn(wait_for_callback(
            listener,
            "expected",
            Duration::from_secs(2),
        ));
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(
            client
                .get(format!("{base}?state=invalid&error=denied"))
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
        let callback = format!("{base}?state=expected&code=valid&client_id=issued");
        assert_eq!(client.get(&callback).send().await.unwrap().status(), 200);
        assert_eq!(task.await.unwrap().unwrap().unwrap().code, "valid");
        assert!(client.get(&callback).send().await.is_err());
    }

    #[test]
    fn a_registration_requires_an_issued_client_id() {
        let callback = Callback {
            code: "fixture".into(),
            client_id: None,
        };
        assert!(callback.issued_client(None).is_err());
        let account = Account::new("https://auth.openai.com", "subject", "issued", "", "");
        assert_eq!(callback.issued_client(Some(&account)).unwrap(), "issued");
        let other = Callback {
            client_id: Some("other".into()),
            ..callback
        };
        assert!(other.issued_client(Some(&account)).is_err());
    }
}
