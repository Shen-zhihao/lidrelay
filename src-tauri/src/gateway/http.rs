use super::config::{GatewayConfig, Protocol, ProviderKind};
use super::credentials::CredentialStore;
use super::providers::chatgpt::ChatgptService;
use super::responses::{Inference, error_json, json_response, proxy};
use super::usage::Metrics;
use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio_util::sync::CancellationToken;

const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

pub struct GatewayShared {
    config: RwLock<Arc<GatewayConfig>>,
    host: String,
    token: RwLock<String>,
    pub credentials: Arc<dyn CredentialStore>,
    pub metrics: Arc<Metrics>,
    pub chatgpt: Arc<ChatgptService>,
    pub client: reqwest::Client,
    pub shutdown: CancellationToken,
    pub upstream_timeout: Duration,
    rest: RwLock<HashMap<String, Instant>>,
}

impl GatewayShared {
    pub fn new(
        config: Arc<GatewayConfig>,
        token: String,
        credentials: Arc<dyn CredentialStore>,
        metrics: Arc<Metrics>,
        chatgpt: Arc<ChatgptService>,
        client: reqwest::Client,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            host: format!("127.0.0.1:{}", config.listen_port),
            config: RwLock::new(config),
            token: RwLock::new(token),
            credentials,
            metrics,
            chatgpt,
            client,
            shutdown,
            upstream_timeout: Duration::from_secs(120),
            rest: RwLock::new(HashMap::new()),
        }
    }

    pub fn config(&self) -> Arc<GatewayConfig> {
        self.config
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn replace_config(&self, config: Arc<GatewayConfig>) {
        *self
            .config
            .write()
            .unwrap_or_else(|error| error.into_inner()) = config;
    }

    pub fn set_token(&self, token: String) {
        *self
            .token
            .write()
            .unwrap_or_else(|error| error.into_inner()) = token;
    }

    pub fn provider_resting(&self, provider_id: &str) -> bool {
        let now = Instant::now();
        let mut rest = self.rest.write().unwrap_or_else(|error| error.into_inner());
        rest.retain(|_, until| *until > now);
        rest.get(provider_id).is_some_and(|until| *until > now)
    }

    pub fn rest_provider(&self, provider_id: &str, duration: Duration) {
        self.rest
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(provider_id.into(), Instant::now() + duration);
    }

    pub fn clear_rest(&self, provider_id: &str) {
        self.rest
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .remove(provider_id);
    }

    fn authorized(&self, request: &Request, protocol: Protocol) -> Result<(), Response> {
        let headers = request.headers();
        if single_header(headers, header::HOST) != Some(&self.host)
            || request
                .uri()
                .authority()
                .is_some_and(|authority| authority.as_str() != self.host)
            || headers.contains_key(header::ORIGIN)
        {
            return Err(error_json(
                protocol,
                StatusCode::FORBIDDEN,
                "The gateway accepts only local CLI requests.",
                "invalid_origin",
            ));
        }
        let token = self.token.read().unwrap_or_else(|error| error.into_inner());
        let received = single_header(headers, header::AUTHORIZATION)
            .and_then(|header| header.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token)
            .or_else(|| single_header(headers, header::HeaderName::from_static("x-api-key")));
        if received.is_some_and(|value| token.as_bytes().ct_eq(value.as_bytes()).into()) {
            Ok(())
        } else {
            Err(error_json(
                protocol,
                StatusCode::UNAUTHORIZED,
                "A valid local gateway token is required.",
                "invalid_token",
            ))
        }
    }
}

fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

pub fn router(shared: Arc<GatewayShared>) -> Router {
    Router::new()
        .route("/v1/models", get(models))
        .route("/v1/responses", post(responses))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/messages", post(messages))
        .with_state(shared)
}

async fn models(State(shared): State<Arc<GatewayShared>>, request: Request) -> Response {
    if let Err(response) = shared.authorized(&request, Protocol::Responses) {
        return response;
    }
    let config = shared.config();
    let account = config
        .providers
        .iter()
        .any(|provider| provider.kind == ProviderKind::ChatgptPlan)
        .then(|| shared.chatgpt.selected().ok().flatten())
        .flatten();
    let list: Vec<Value> = config
        .model_aliases()
        .into_iter()
        .filter_map(|alias| {
            let targets = config.resolve_targets(&alias).ok()?;
            let available = targets.iter().any(|target| match target.provider.kind {
                ProviderKind::ApiKey => shared
                    .credentials
                    .get(&target.provider.credential_ref)
                    .is_ok_and(|key| key.is_some_and(|key| !key.is_empty())),
                ProviderKind::ChatgptPlan => account
                    .as_ref()
                    .is_some_and(|account| account.offers(&target.upstream_model)),
            });
            available
                .then(|| json!({"id":alias,"object":"model","created":0,"owned_by":"relaynest"}))
        })
        .collect();
    json_response(StatusCode::OK, &json!({"object":"list","data":list}))
}

async fn responses(State(shared): State<Arc<GatewayShared>>, request: Request) -> Response {
    inference(shared, request, Protocol::Responses).await
}

async fn chat_completions(State(shared): State<Arc<GatewayShared>>, request: Request) -> Response {
    inference(shared, request, Protocol::ChatCompletions).await
}

async fn messages(State(shared): State<Arc<GatewayShared>>, request: Request) -> Response {
    inference(shared, request, Protocol::Messages).await
}

async fn inference(shared: Arc<GatewayShared>, request: Request, protocol: Protocol) -> Response {
    if let Err(response) = shared.authorized(&request, protocol) {
        return response;
    }
    let shutdown = shared.shutdown.clone();
    tokio::select! {
        biased;
        () = shutdown.cancelled() => error_json(protocol, StatusCode::SERVICE_UNAVAILABLE, "网关正在停止。", "gateway_stopping"),
        response = async move {
            let headers = request.headers().clone();
            let body = match parse_request(request, protocol).await {
                Ok(body) => body,
                Err(response) => return response,
            };
            let alias = body["model"].as_str().unwrap_or_default().to_owned();
            let config = shared.config();
            proxy(shared, config, Inference { protocol, alias, body, headers }).await
        } => response,
    }
}

async fn parse_request(
    request: Request,
    protocol: Protocol,
) -> Result<Map<String, Value>, Response> {
    let bytes = to_bytes(request.into_body(), MAX_REQUEST_BYTES)
        .await
        .map_err(|error| {
            if error
                .source()
                .is_some_and(|cause| cause.is::<http_body_util::LengthLimitError>())
            {
                error_json(
                    protocol,
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "The request exceeds 32 MiB.",
                    "request_too_large",
                )
            } else {
                error_json(
                    protocol,
                    StatusCode::BAD_REQUEST,
                    "The request body could not be read.",
                    "invalid_request",
                )
            }
        })?;
    let body: Map<String, Value> = serde_json::from_slice(&bytes).map_err(|_| {
        error_json(
            protocol,
            StatusCode::BAD_REQUEST,
            "Expected a JSON object.",
            "invalid_json",
        )
    })?;
    if body
        .get("model")
        .and_then(Value::as_str)
        .is_none_or(|model| model.trim().is_empty())
        || body
            .get("stream")
            .is_some_and(|stream| !stream.is_boolean() && !stream.is_null())
    {
        return Err(error_json(
            protocol,
            StatusCode::BAD_REQUEST,
            "Expected a model name and optional stream flag.",
            "invalid_request",
        ));
    }
    Ok(body)
}
