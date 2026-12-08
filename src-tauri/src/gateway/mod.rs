pub mod agents;
pub mod catalog;
pub mod commands;
pub mod config;
pub mod credentials;
pub mod http;
mod protocol;
pub mod providers;
mod responses;
mod routing;
mod sse;
#[cfg(test)]
mod tests;
pub mod usage;

use crate::gateway::config::{GatewayConfig, ModelRoute, Provider, ProviderKind, ProviderModel};
use crate::gateway::credentials::CredentialStore;
use crate::gateway::providers::chatgpt::{
    self, Account, ChatgptAccountStatus, ChatgptEndpoints, ChatgptModel, ChatgptService,
    SignOutResult, Tokens,
};
use crate::gateway::providers::chatgpt_oauth as oauth;
use crate::gateway::usage::{Metrics, RequestSummary, UsageSummary};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub const LOCAL_TOKEN_REF: &str = "gateway/local-token";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GatewayState {
    #[default]
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayStatus {
    pub state: GatewayState,
    pub port: u16,
    pub error: Option<String>,
    pub request_count: u64,
    pub last_request: Option<RequestSummary>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCredential {
    pub provider_id: String,
    pub saved: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayView {
    pub status: GatewayStatus,
    pub config: GatewayConfig,
    pub config_error: Option<String>,
    pub credentials: Vec<ProviderCredential>,
    pub credential_error: Option<String>,
    pub token_saved: bool,
    pub chatgpt: ChatgptAccountStatus,
    pub usage: UsageSummary,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayActivity {
    status: GatewayStatus,
    usage: UsageSummary,
    login: String,
    login_error: Option<String>,
    chatgpt_revision: u64,
}

struct RuntimeStatus {
    state: GatewayState,
    port: u16,
    error: Option<String>,
}

#[derive(Clone, Default)]
struct LoginFlow {
    login: String,
    error: Option<String>,
    cancel: Option<CancellationToken>,
}

struct Server {
    shutdown: CancellationToken,
    handle: JoinHandle<()>,
}

struct ControllerState {
    config: GatewayConfig,
    config_error: Option<String>,
    runtime: RuntimeStatus,
    shared: Option<Arc<http::GatewayShared>>,
}

type BrowserOpener = dyn Fn(&str) -> Result<(), String> + Send + Sync;

struct GatewayInner {
    config_path: PathBuf,
    host_id_path: PathBuf,
    credentials: Arc<dyn CredentialStore>,
    metrics: Arc<Metrics>,
    chatgpt: Arc<ChatgptService>,
    client: reqwest::Client,
    opener: Arc<BrowserOpener>,
    state: RwLock<ControllerState>,
    lifecycle: tokio::sync::Mutex<()>,
    server: Mutex<Option<Server>>,
    login: Mutex<LoginFlow>,
    login_start: tokio::sync::Mutex<()>,
}

pub struct GatewayController {
    inner: Arc<GatewayInner>,
}

fn provider_origins(provider: &Provider) -> BTreeSet<String> {
    [
        provider.base_url.as_str(),
        provider.endpoints.responses.as_str(),
        provider.endpoints.chat_completions.as_str(),
        provider.endpoints.messages.as_str(),
    ]
    .into_iter()
    .filter_map(|value| url::Url::parse(value.trim()).ok())
    .map(|url| url.origin().ascii_serialization())
    .collect()
}

fn gateway_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .resolve("localhost", (Ipv4Addr::LOCALHOST, 0).into())
        .read_timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .expect("fixed gateway HTTP client configuration")
}

impl GatewayController {
    pub fn new(config_path: PathBuf, credentials: Arc<dyn CredentialStore>) -> Self {
        Self::with_options(
            config_path,
            credentials,
            ChatgptEndpoints::default(),
            Arc::new(oauth::open_browser),
        )
    }

    pub(crate) fn with_options(
        config_path: PathBuf,
        credentials: Arc<dyn CredentialStore>,
        endpoints: ChatgptEndpoints,
        opener: Arc<BrowserOpener>,
    ) -> Self {
        let (config, config_error) = match config::load(&config_path) {
            Ok(config) => (config, None),
            Err(error) => (GatewayConfig::default(), Some(error)),
        };
        let port = config.listen_port;
        let client = gateway_client();
        let host_id_path = config_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("chatgpt-host");
        let chatgpt = Arc::new(ChatgptService::new(
            credentials.clone(),
            endpoints,
            client.clone(),
        ));
        Self {
            inner: Arc::new(GatewayInner {
                config_path,
                host_id_path,
                credentials,
                metrics: Arc::new(Metrics::default()),
                chatgpt,
                client,
                opener,
                state: RwLock::new(ControllerState {
                    config,
                    config_error,
                    runtime: RuntimeStatus {
                        state: GatewayState::Stopped,
                        port,
                        error: None,
                    },
                    shared: None,
                }),
                lifecycle: tokio::sync::Mutex::new(()),
                server: Mutex::new(None),
                login: Mutex::new(LoginFlow {
                    login: "idle".into(),
                    error: None,
                    cancel: None,
                }),
                login_start: tokio::sync::Mutex::new(()),
            }),
        }
    }

    pub fn view(&self) -> GatewayView {
        let state = self
            .inner
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let config = state.config.clone();
        let config_error = state.config_error.clone();
        drop(state);
        let mut credential_error = None;
        let credentials: Vec<ProviderCredential> = config
            .providers
            .iter()
            .map(|provider| {
                let saved = match self.inner.credentials.get(&provider.credential_ref) {
                    Ok(value) => value.is_some_and(|value| !value.is_empty()),
                    Err(error) => {
                        credential_error = Some(error);
                        false
                    }
                };
                ProviderCredential {
                    provider_id: provider.id.clone(),
                    saved,
                }
            })
            .collect();
        let token_saved = match self.inner.credentials.get(LOCAL_TOKEN_REF) {
            Ok(value) => value.is_some_and(|value| !value.is_empty()),
            Err(error) => {
                if credential_error.is_none() {
                    credential_error = Some(error);
                }
                false
            }
        };
        GatewayView {
            status: self.status(),
            config,
            config_error,
            credentials,
            credential_error,
            token_saved,
            chatgpt: self.chatgpt_status(),
            usage: self.inner.metrics.usage(),
        }
    }

    fn status(&self) -> GatewayStatus {
        let usage = self.inner.metrics.usage();
        let state = self
            .inner
            .state
            .read()
            .unwrap_or_else(|error| error.into_inner());
        GatewayStatus {
            state: state.runtime.state,
            port: if state.runtime.state == GatewayState::Running {
                state.runtime.port
            } else {
                state.config.listen_port
            },
            error: state.runtime.error.clone(),
            request_count: usage.requests,
            last_request: usage.recent.front().cloned(),
        }
    }

    fn activity(&self) -> GatewayActivity {
        let login = self
            .inner
            .login
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        GatewayActivity {
            status: self.status(),
            usage: self.inner.metrics.usage(),
            login: login.login,
            login_error: login.error,
            chatgpt_revision: self.inner.chatgpt.revision(),
        }
    }

    fn editable_config(&self) -> Result<GatewayConfig, String> {
        let state = self
            .inner
            .state
            .read()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(error) = &state.config_error {
            return Err(error.clone());
        }
        Ok(state.config.clone())
    }

    async fn reload_after_error(&self) {
        let _guard = self.inner.lifecycle.lock().await;
        if self.editable_config().is_err()
            && let Ok(config) = config::load(&self.inner.config_path)
        {
            self.replace_config(config);
        }
    }

    #[cfg(test)]
    pub fn config(&self) -> GatewayConfig {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .config
            .clone()
    }

    pub async fn start(&self) -> Result<GatewayView, String> {
        let _guard = self.inner.lifecycle.lock().await;
        if self.runtime_state() == GatewayState::Running {
            return Ok(self.view());
        }
        self.set_runtime(GatewayState::Starting, None);
        let startup = self.editable_config().and_then(|config| {
            config.validate()?;
            self.reveal_token().map(|token| (config, token))
        });
        let (config, token) = match startup {
            Ok(startup) => startup,
            Err(error) => {
                self.set_runtime(GatewayState::Error, Some(error.clone()));
                return Err(error);
            }
        };
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, config.listen_port)) {
            Ok(listener) => listener,
            Err(error) => {
                let message = if error.kind() == std::io::ErrorKind::AddrInUse {
                    format!("端口 {} 已被占用，请更换端口后重试。", config.listen_port)
                } else {
                    format!("无法监听端口 {}：{error}", config.listen_port)
                };
                self.set_runtime(GatewayState::Error, Some(message.clone()));
                return Err(message);
            }
        };
        if let Err(error) = listener.set_nonblocking(true) {
            let message = format!("无法启动网关监听：{error}");
            self.set_runtime(GatewayState::Error, Some(message.clone()));
            return Err(message);
        }
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                let message = format!("无法启动网关监听：{error}");
                self.set_runtime(GatewayState::Error, Some(message.clone()));
                return Err(message);
            }
        };
        let shutdown = CancellationToken::new();
        let shared = Arc::new(http::GatewayShared::new(
            Arc::new(config.clone()),
            token,
            self.inner.credentials.clone(),
            self.inner.metrics.clone(),
            self.inner.chatgpt.clone(),
            self.inner.client.clone(),
            shutdown.clone(),
        ));
        let router = http::router(shared.clone());
        let signal = shutdown.clone();
        let service = tokio::spawn(async move {
            let result = axum::serve(listener, router)
                .with_graceful_shutdown(signal.cancelled_owned())
                .await;
            if let Err(error) = result {
                eprintln!("网关服务停止：{error}");
            }
        });
        *self
            .inner
            .server
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Server {
            shutdown,
            handle: service,
        });
        {
            let mut state = self
                .inner
                .state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.shared = Some(shared);
            state.runtime = RuntimeStatus {
                state: GatewayState::Running,
                port: config.listen_port,
                error: None,
            };
        }
        Ok(self.view())
    }

    pub async fn stop(&self) -> Result<GatewayView, String> {
        let _guard = self.inner.lifecycle.lock().await;
        if self.runtime_state() == GatewayState::Stopped {
            return Ok(self.view());
        }
        self.set_runtime(GatewayState::Stopping, None);
        let server = self
            .inner
            .server
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(server) = server {
            server.shutdown.cancel();
            let mut handle = server.handle;
            if tokio::time::timeout(Duration::from_millis(400), &mut handle)
                .await
                .is_err()
            {
                // An in-flight SSE stream must not keep the listener alive.
                handle.abort();
                let _ = handle.await;
            }
        }
        {
            let mut state = self
                .inner
                .state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.shared = None;
            let port = state.config.listen_port;
            state.runtime = RuntimeStatus {
                state: GatewayState::Stopped,
                port,
                error: None,
            };
        }
        Ok(self.view())
    }

    /// Releases the listener synchronously when the application exits.
    pub fn abort_now(&self) {
        self.inner.cancel_login();
        let server = self
            .inner
            .server
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(server) = server {
            server.shutdown.cancel();
            server.handle.abort();
        }
        let mut state = self
            .inner
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.shared = None;
        let port = state.config.listen_port;
        state.runtime = RuntimeStatus {
            state: GatewayState::Stopped,
            port,
            error: None,
        };
    }

    pub fn save_config(&self, mut config: GatewayConfig) -> Result<GatewayView, String> {
        config.normalize();
        config.validate()?;
        let running = self.runtime_state() == GatewayState::Running;
        if running && config.listen_port != self.runtime_port() {
            return Err("请先停止网关再修改监听端口。".into());
        }
        config::save(&self.inner.config_path, &config)
            .map_err(|error| format!("无法保存网关配置：{error}"))?;
        {
            let mut state = self
                .inner
                .state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.config.listen_port != config.listen_port
                && state.runtime.state == GatewayState::Error
            {
                state.runtime.state = GatewayState::Stopped;
                state.runtime.error = None;
            }
            state.config = config.clone();
            state.config_error = None;
            if let Some(shared) = &state.shared {
                shared.replace_config(Arc::new(config.clone()));
            }
        }
        Ok(self.view())
    }

    pub fn save_provider(
        &self,
        mut provider: Provider,
        api_key: Option<String>,
    ) -> Result<GatewayView, String> {
        provider.id = provider.id.trim().into();
        provider.name = provider.name.trim().into();
        provider.base_url = provider.base_url.trim().trim_end_matches('/').into();
        provider.endpoints.normalize();
        let mut candidate = self.editable_config()?;
        let existing = candidate
            .providers
            .iter()
            .position(|current| current.id == provider.id);
        let previous = existing.map(|index| candidate.providers[index].clone());
        let source_changed = previous.as_ref().is_some_and(|previous| {
            previous.protocol != provider.protocol
                || previous.endpoints != provider.endpoints
                || previous.base_url.trim_end_matches('/')
                    != provider.base_url.trim().trim_end_matches('/')
        });
        if !source_changed && let Some(previous) = &previous {
            provider.models = previous.models.clone();
        }
        let key = api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty());
        if key
            .is_some_and(|key| key.len() > 4096 || key.bytes().any(|byte| !byte.is_ascii_graphic()))
        {
            return Err("API Key 含有不支持的字符或过长。".into());
        }
        provider.credential_ref = match (&previous, key) {
            (_, Some(_)) => format!("provider/{}/{}", provider.id, oauth::random_url_safe(16)),
            (Some(previous), None) => {
                let previous_origins = provider_origins(previous);
                let next_origins = provider_origins(&provider);
                if next_origins.difference(&previous_origins).next().is_some()
                    && self
                        .inner
                        .credentials
                        .get(&previous.credential_ref)?
                        .is_some()
                {
                    return Err("协议地址指向新的来源时，请重新输入该供应商的 API Key。".into());
                }
                previous.credential_ref.clone()
            }
            (None, None) => format!("provider/{}", provider.id),
        };
        if let Some(index) = existing {
            candidate.providers[index] = provider.clone();
        } else {
            candidate.providers.push(provider.clone());
        }
        candidate.normalize();
        candidate.validate()?;
        if let Some(key) = key {
            self.inner.credentials.put(&provider.credential_ref, key)?;
        }
        if config::save(&self.inner.config_path, &candidate).is_err() {
            if key.is_some() {
                self.inner.credentials.delete(&provider.credential_ref)?;
            }
            return Err("无法保存供应商，请检查网关配置文件权限。".into());
        }
        self.replace_config(candidate);
        if let Some(previous) = previous
            && previous.credential_ref != provider.credential_ref
        {
            self.inner
                .credentials
                .delete(&previous.credential_ref)
                .map_err(|_| "供应商已保存，但旧密钥未能从系统凭据库删除。".to_string())?;
        }
        Ok(self.view())
    }

    pub fn delete_provider(&self, provider_id: &str) -> Result<GatewayView, String> {
        let mut candidate = self.editable_config()?;
        if candidate
            .routes
            .iter()
            .any(|route| route.provider_id == provider_id)
        {
            return Err("请先删除引用此供应商的模型。".into());
        }
        let Some(index) = candidate
            .providers
            .iter()
            .position(|provider| provider.id == provider_id)
        else {
            return Err("未找到该供应商。".into());
        };
        if candidate.providers[index].kind != ProviderKind::ApiKey {
            return Err("请在 ChatGPT 套餐区域管理授权账号。".into());
        }
        let removed = candidate.providers.remove(index);
        candidate.validate()?;
        config::save(&self.inner.config_path, &candidate)
            .map_err(|error| format!("无法删除供应商：{error}"))?;
        self.replace_config(candidate);
        self.inner
            .credentials
            .delete(&removed.credential_ref)
            .map_err(|_| "供应商已移除，但密钥未能从系统凭据库删除。".to_string())?;
        Ok(self.view())
    }

    pub fn model_source(&self, provider_id: &str) -> Result<(Provider, String), String> {
        let config = self.editable_config()?;
        let provider = config
            .providers
            .iter()
            .find(|provider| provider.id == provider_id)
            .cloned()
            .ok_or_else(|| "未找到该供应商。".to_string())?;
        if provider.kind != ProviderKind::ApiKey {
            return Err("ChatGPT 套餐模型由授权账号同步，请在套餐区域刷新。".into());
        }
        let key = self
            .inner
            .credentials
            .get(&provider.credential_ref)?
            .filter(|key| !key.trim().is_empty())
            .ok_or_else(|| "请先保存供应商 API Key。".to_string())?;
        Ok((provider, key))
    }

    pub fn save_provider_models(
        &self,
        source: &Provider,
        models: Vec<ProviderModel>,
    ) -> Result<GatewayView, String> {
        let mut config = self.editable_config()?;
        let provider = config
            .providers
            .iter_mut()
            .find(|provider| provider.id == source.id)
            .ok_or_else(|| "供应商已移除，请重新拉取模型。".to_string())?;
        if provider.protocol != source.protocol
            || provider.base_url.trim_end_matches('/') != source.base_url.trim_end_matches('/')
            || provider.endpoints != source.endpoints
            || provider.auth != source.auth
            || provider.credential_ref != source.credential_ref
        {
            return Err("供应商配置已变更，请重新拉取模型。".into());
        }
        provider.models = models;
        config.normalize();
        config.validate()?;
        config::save(&self.inner.config_path, &config)
            .map_err(|error| format!("无法保存模型目录：{error}"))?;
        self.replace_config(config);
        Ok(self.view())
    }

    pub fn local_token(&self) -> Result<Option<String>, String> {
        self.inner.credentials.get(LOCAL_TOKEN_REF)
    }

    pub fn reveal_token(&self) -> Result<String, String> {
        self.local_token()?
            .filter(|token| !token.trim().is_empty())
            .ok_or_else(|| "网关尚未生成本机令牌，请先创建令牌。".to_string())
    }

    pub fn rotate_token(&self) -> Result<String, String> {
        let token = oauth::random_url_safe(32);
        self.inner.credentials.put(LOCAL_TOKEN_REF, &token)?;
        let state = self
            .inner
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(shared) = &state.shared {
            shared.set_token(token.clone());
        }
        Ok(token)
    }

    pub fn chatgpt_status(&self) -> ChatgptAccountStatus {
        let flow = self
            .inner
            .login
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let mut snapshot = match self.inner.chatgpt.view() {
            Ok(snapshot) => snapshot,
            Err(error) => ChatgptAccountStatus {
                revision: self.inner.chatgpt.revision(),
                login_error: Some(error),
                ..ChatgptAccountStatus::default()
            },
        };
        snapshot.login = flow.login;
        snapshot.login_error = flow.error.or(snapshot.login_error);
        snapshot
    }

    pub async fn begin_chatgpt_login(&self, account_id: Option<String>) -> Result<(), String> {
        let _guard = self.inner.login_start.lock().await;
        if self
            .inner
            .login
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .cancel
            .is_some()
        {
            return Err("已有 ChatGPT 授权正在等待完成。".into());
        }
        let existing = account_id
            .as_deref()
            .map(|id| self.inner.chatgpt.account(id))
            .transpose()?;
        let host_id = oauth::host_id(&self.inner.host_id_path)?;
        let listener = oauth::callback_listener().map_err(|_| "无法启动授权回调。".to_string())?;
        let port = listener
            .local_addr()
            .map_err(|_| "无法启动授权回调。".to_string())?
            .port();
        let parameters = oauth::LoginParameters::new(port);
        let url =
            parameters.authorize_url(&self.inner.chatgpt.endpoints, &host_id, existing.as_ref())?;
        (self.inner.opener)(url.as_str())?;
        let cancel = CancellationToken::new();
        *self
            .inner
            .login
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = LoginFlow {
            login: "authorizing".into(),
            error: None,
            cancel: Some(cancel.clone()),
        };
        let inner = self.inner.clone();
        tokio::spawn(async move {
            let outcome = tokio::select! {
                () = cancel.cancelled() => return,
                outcome = complete_login(&inner.chatgpt, listener, parameters, existing.as_ref()) => outcome,
            };
            let _guard = inner.login_start.lock().await;
            if cancel.is_cancelled() {
                return;
            }
            let (login, error) = match outcome {
                Ok(Some((account, tokens))) => match inner.install_login(account, tokens).await {
                    Ok(message) => ("done", message),
                    Err(error) => ("failed", Some(error)),
                },
                Ok(None) => ("cancelled", None),
                Err(error) => ("failed", Some(error)),
            };
            *inner
                .login
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = LoginFlow {
                login: login.into(),
                error,
                cancel: None,
            };
        });
        Ok(())
    }

    pub async fn cancel_chatgpt_login(&self) {
        let _guard = self.inner.login_start.lock().await;
        self.inner.cancel_login();
    }

    pub async fn select_chatgpt_account(&self, id: &str) -> Result<(), String> {
        let _guard = self.inner.login_start.lock().await;
        self.inner.chatgpt.select(id)?;
        let snapshot = self.inner.chatgpt.view()?;
        self.inner.configure_chatgpt_routes(&snapshot.models).await
    }

    pub async fn sync_chatgpt_models(&self) -> Result<(), String> {
        let _guard = self.inner.login_start.lock().await;
        let account = self
            .inner
            .chatgpt
            .selected()?
            .ok_or_else(|| "请先选择已授权的 ChatGPT 账号。".to_string())?;
        let models = self.inner.chatgpt.reload_models(&account.id).await?;
        self.inner.configure_chatgpt_routes(&models).await
    }

    pub async fn sign_out_chatgpt(&self, id: &str) -> Result<SignOutResult, String> {
        let _guard = self.inner.login_start.lock().await;
        self.inner.cancel_login();
        self.inner.chatgpt.sign_out(id).await
    }

    fn replace_config(&self, config: GatewayConfig) {
        let mut state = self
            .inner
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.config = config.clone();
        state.config_error = None;
        if let Some(shared) = &state.shared {
            shared.replace_config(Arc::new(config));
        }
    }

    fn runtime_state(&self) -> GatewayState {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .runtime
            .state
    }

    fn runtime_port(&self) -> u16 {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .runtime
            .port
    }

    fn set_runtime(&self, state: GatewayState, error: Option<String>) {
        let mut inner = self
            .inner
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.runtime.state = state;
        inner.runtime.error = error;
    }
}

impl GatewayInner {
    fn cancel_login(&self) {
        let mut flow = self.login.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(cancel) = flow.cancel.take() {
            cancel.cancel();
            flow.login = "cancelled".into();
            flow.error = None;
        }
    }

    async fn install_login(
        &self,
        account: Account,
        mut tokens: Tokens,
    ) -> Result<Option<String>, String> {
        if !tokens.grants_plan() {
            self.chatgpt.install(account, None).await?;
            return Ok(Some("该 ChatGPT 账号缺少套餐权限。".into()));
        }
        let mut warning = None;
        match self.chatgpt.fetch_models(&tokens.access).await {
            Ok(models) => tokens.models = models,
            Err(error) => warning = Some(error),
        }
        let models = tokens.models.clone();
        self.chatgpt.install(account, Some(tokens)).await?;
        if let Err(error) = self.configure_chatgpt_routes(&models).await {
            warning = Some(error);
        }
        Ok(warning)
    }

    async fn configure_chatgpt_routes(&self, models: &[ChatgptModel]) -> Result<(), String> {
        if models.is_empty() {
            return Ok(());
        }
        let _guard = self.lifecycle.lock().await;
        let mut config = {
            let state = self.state.read().unwrap_or_else(|error| error.into_inner());
            if let Some(error) = &state.config_error {
                return Err(error.clone());
            }
            state.config.clone()
        };
        let provider = Provider {
            id: chatgpt::ID.into(),
            name: chatgpt::NAME.into(),
            kind: ProviderKind::ChatgptPlan,
            protocol: crate::gateway::config::Protocol::Responses,
            base_url: String::new(),
            credential_ref: chatgpt::CHATGPT_CREDENTIAL_REF.into(),
            auth: crate::gateway::config::ProviderAuth::Auto,
            endpoints: crate::gateway::config::ProviderEndpoints::default(),
            models: Vec::new(),
        };
        match config
            .providers
            .iter_mut()
            .find(|current| current.id == chatgpt::ID)
        {
            Some(existing) => {
                if existing.kind != ProviderKind::ChatgptPlan {
                    return Err("供应商 ID chatgpt 已被占用，无法接入套餐模型。".into());
                }
                *existing = provider;
            }
            None => config.providers.push(provider),
        }
        for model in models {
            let alias = format!("{}/{}", chatgpt::ID, model.slug);
            if !alias.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '/' | '-')
            }) {
                return Err(format!("模型 {} 无法映射为本地别名。", model.slug));
            }
            if config.routes.iter().any(|route| {
                route.alias == alias
                    || (route.provider_id == chatgpt::ID && route.upstream_model == model.slug)
            }) {
                continue;
            }
            config.routes.push(ModelRoute {
                alias,
                provider_id: chatgpt::ID.into(),
                upstream_model: model.slug.clone(),
                enabled: true,
                members: Vec::new(),
            });
        }
        config.normalize();
        config.validate()?;
        config::save(&self.config_path, &config)
            .map_err(|error| format!("无法保存套餐模型：{error}"))?;
        let mut state = self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.config = config.clone();
        state.config_error = None;
        if let Some(shared) = &state.shared {
            shared.replace_config(Arc::new(config));
        }
        Ok(())
    }
}

async fn complete_login(
    chatgpt: &ChatgptService,
    listener: TcpListener,
    parameters: oauth::LoginParameters,
    existing: Option<&Account>,
) -> Result<Option<(Account, Tokens)>, String> {
    let Some(callback) =
        oauth::wait_for_callback(listener, &parameters.state, oauth::LOGIN_TIMEOUT).await?
    else {
        return Ok(None);
    };
    let client_id = callback.issued_client(existing)?;
    let reply = chatgpt
        .post_token(&[
            ("grant_type", "authorization_code"),
            ("client_id", &client_id),
            ("code", &callback.code),
            ("code_verifier", &parameters.verifier),
            ("redirect_uri", &parameters.redirect),
            ("resource", oauth::RESOURCE),
        ])
        .await
        .map_err(|_| "ChatGPT 授权未完成，请重新登录。".to_string())?;
    let identity = oauth::verify_id_token(
        &chatgpt.client,
        &chatgpt.endpoints,
        &reply.id_token,
        &client_id,
        Some(&parameters.nonce),
    )
    .await?;
    let account = Account::new(
        &chatgpt.endpoints.issuer,
        &identity.subject,
        &client_id,
        &identity.email,
        &identity.plan,
    );
    if existing.is_some_and(|previous| previous.id != account.id) {
        return Err("授权结果与所选 ChatGPT 账号不匹配。".into());
    }
    Ok(Some((account, Tokens::initial(reply)?)))
}

#[cfg(test)]
mod controller_tests {
    use super::*;
    use crate::gateway::credentials::MemoryCredentialStore;

    fn controller(directory: &std::path::Path, config: GatewayConfig) -> GatewayController {
        let path = directory.join("gateway.json");
        config::save(&path, &config).unwrap();
        GatewayController::with_options(
            path,
            Arc::new(MemoryCredentialStore::default()),
            ChatgptEndpoints::default(),
            Arc::new(|_: &str| Ok(())),
        )
    }

    fn config_with_chatgpt() -> GatewayConfig {
        GatewayConfig {
            providers: vec![Provider {
                id: "openai".into(),
                name: "OpenAI".into(),
                kind: ProviderKind::ApiKey,
                protocol: crate::gateway::config::Protocol::Responses,
                base_url: "https://api.example.com/v1".into(),
                credential_ref: "provider/openai".into(),
                auth: crate::gateway::config::ProviderAuth::Auto,
                endpoints: crate::gateway::config::ProviderEndpoints::default(),
                models: Vec::new(),
            }],
            routes: vec![ModelRoute {
                alias: "work/openai".into(),
                provider_id: "openai".into(),
                upstream_model: "gpt-test".into(),
                enabled: true,
                members: Vec::new(),
            }],
            ..GatewayConfig::default()
        }
    }

    #[test]
    fn gateway_starts_disabled_and_reports_config_errors() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("gateway.json");
        std::fs::write(&path, b"{").unwrap();
        let controller = GatewayController::new(path, Arc::new(MemoryCredentialStore::default()));
        let view = controller.view();
        assert_eq!(view.status.state, GatewayState::Stopped);
        assert!(view.config_error.is_some());
        assert_eq!(view.config.listen_port, config::DEFAULT_PORT);
    }

    #[test]
    fn saving_config_replaces_the_active_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), config_with_chatgpt());
        let mut next = controller.config();
        next.routes[0].upstream_model = "gpt-next".into();
        let view = controller.save_config(next).unwrap();
        assert_eq!(view.config.routes[0].upstream_model, "gpt-next");
        assert!(view.config_error.is_none());
    }

    #[test]
    fn providers_keep_credentials_and_delete_only_unreferenced_ones() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), config_with_chatgpt());
        controller
            .save_provider(
                Provider {
                    id: "openai".into(),
                    name: "OpenAI".into(),
                    kind: ProviderKind::ApiKey,
                    protocol: crate::gateway::config::Protocol::Responses,
                    base_url: "https://api.example.com/v1".into(),
                    credential_ref: "provider/openai".into(),
                    auth: crate::gateway::config::ProviderAuth::Auto,
                    endpoints: crate::gateway::config::ProviderEndpoints::default(),
                    models: Vec::new(),
                },
                Some("key".into()),
            )
            .unwrap();
        let view = controller.view();
        assert!(view.credentials[0].saved);
        assert!(controller.delete_provider("openai").is_err());
        let mut config = controller.config();
        config.routes.clear();
        controller.save_config(config).unwrap();
        controller.delete_provider("openai").unwrap();
        assert!(controller.config().providers.is_empty());
    }

    #[test]
    fn local_token_is_created_or_rotated_only_by_explicit_action() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), config_with_chatgpt());
        assert!(controller.reveal_token().is_err());
        let token = controller.rotate_token().unwrap();
        assert_eq!(controller.reveal_token().unwrap(), token);
        let next = controller.rotate_token().unwrap();
        assert_ne!(token, next);
    }

    #[test]
    fn provider_model_catalog_is_kept_until_the_source_changes() {
        let directory = tempfile::tempdir().unwrap();
        let mut config = config_with_chatgpt();
        config.providers[0].models = vec![ProviderModel {
            id: "gpt-test".into(),
            name: "GPT Test".into(),
        }];
        let controller = controller(directory.path(), config);
        controller
            .save_provider(
                Provider {
                    id: "openai".into(),
                    name: "OpenAI".into(),
                    kind: ProviderKind::ApiKey,
                    protocol: crate::gateway::config::Protocol::Responses,
                    base_url: "https://api.example.com/v1".into(),
                    credential_ref: "provider/openai".into(),
                    auth: crate::gateway::config::ProviderAuth::Auto,
                    endpoints: crate::gateway::config::ProviderEndpoints::default(),
                    models: Vec::new(),
                },
                None,
            )
            .unwrap();
        assert_eq!(controller.config().providers[0].models[0].id, "gpt-test");
        controller
            .save_provider(
                Provider {
                    id: "openai".into(),
                    name: "OpenAI".into(),
                    kind: ProviderKind::ApiKey,
                    protocol: crate::gateway::config::Protocol::Responses,
                    base_url: "https://api.other.example/v1".into(),
                    credential_ref: "provider/openai".into(),
                    auth: crate::gateway::config::ProviderAuth::Auto,
                    endpoints: crate::gateway::config::ProviderEndpoints::default(),
                    models: Vec::new(),
                },
                Some("new-key".into()),
            )
            .unwrap();
        assert!(controller.config().providers[0].models.is_empty());
    }

    fn api_provider() -> Provider {
        Provider {
            id: "openai".into(),
            name: "OpenAI".into(),
            kind: ProviderKind::ApiKey,
            protocol: crate::gateway::config::Protocol::Responses,
            base_url: "https://api.example.com/v1".into(),
            credential_ref: "provider/openai".into(),
            auth: crate::gateway::config::ProviderAuth::Auto,
            endpoints: crate::gateway::config::ProviderEndpoints::default(),
            models: Vec::new(),
        }
    }

    #[test]
    fn endpoint_origin_change_requires_a_new_key() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), config_with_chatgpt());
        controller
            .save_provider(api_provider(), Some("key".into()))
            .unwrap();

        let mut same_origin = api_provider();
        same_origin.endpoints.chat_completions = "https://api.example.com/v2".into();
        controller.save_provider(same_origin, None).unwrap();
        assert!(controller.view().credentials[0].saved);

        let mut new_origin = api_provider();
        new_origin.endpoints.chat_completions = "https://other.example/v1".into();
        let error = match controller.save_provider(new_origin, None) {
            Err(error) => error,
            Ok(_) => panic!("changing the protocol origin must require a new key"),
        };
        assert!(error.contains("重新输入"));

        let mut removed = api_provider();
        removed.endpoints.chat_completions = String::new();
        controller.save_provider(removed, None).unwrap();
    }

    #[test]
    fn catalog_save_rejects_a_changed_endpoint() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), config_with_chatgpt());
        controller
            .save_provider(api_provider(), Some("key".into()))
            .unwrap();
        let (source, _) = controller.model_source("openai").unwrap();
        let mut changed = controller.config();
        changed.providers[0].endpoints.chat_completions = "https://other.example/v1".into();
        controller.save_config(changed).unwrap();
        let result = controller.save_provider_models(
            &source,
            vec![ProviderModel {
                id: "stale".into(),
                name: "Stale".into(),
            }],
        );
        assert!(result.is_err());
    }

    #[test]
    fn endpoint_slashes_do_not_clear_the_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let mut config = config_with_chatgpt();
        config.providers[0].endpoints.chat_completions = "https://api.example.com/v2".into();
        config.providers[0].models = vec![ProviderModel {
            id: "gpt-test".into(),
            name: "GPT Test".into(),
        }];
        let controller = controller(directory.path(), config);
        let mut next = api_provider();
        next.endpoints.chat_completions = "https://api.example.com/v2/".into();
        controller.save_provider(next, None).unwrap();
        assert_eq!(controller.config().providers[0].models[0].id, "gpt-test");
    }

    #[tokio::test]
    async fn chatgpt_models_become_local_routes() {
        let directory = tempfile::tempdir().unwrap();
        let controller = controller(directory.path(), GatewayConfig::default());
        controller
            .inner
            .configure_chatgpt_routes(&[ChatgptModel {
                slug: "gpt-6".into(),
                name: "GPT-6".into(),
            }])
            .await
            .unwrap();
        let config = controller.config();
        assert_eq!(config.providers[0].id, "chatgpt");
        assert_eq!(config.routes[0].alias, "chatgpt/gpt-6");
        assert_eq!(config.routes[0].upstream_model, "gpt-6");
    }
}
