use super::agents::{self, Change, Preview};
use super::config::{
    ModelRoute, Protocol, Provider, ProviderAuth, ProviderEndpoints, ProviderKind,
};
use super::providers::{chatgpt::SignOutResult, chatgpt_oauth};
use super::{GatewayActivity, GatewayController, GatewayView};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State, WebviewWindow};

#[derive(Serialize)]
pub struct CommandError {
    message: String,
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

type Result<T> = std::result::Result<T, CommandError>;

fn main_window(window: &WebviewWindow) -> Result<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("请在续流完整窗口中进行此操作。".to_string().into())
    }
}

#[tauri::command]
pub async fn get_gateway_state(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    gateway.reload_after_error().await;
    Ok(gateway.view())
}

#[tauri::command]
pub fn get_gateway_activity(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayActivity> {
    main_window(&window)?;
    Ok(gateway.activity())
}

#[tauri::command]
pub async fn start_gateway(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    Ok(gateway.start().await?)
}

#[tauri::command]
pub async fn stop_gateway(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    Ok(gateway.stop().await?)
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConfigEdit {
    Port {
        listen_port: u16,
    },
    SaveRoute {
        original_alias: Option<String>,
        route: ModelRoute,
    },
    DeleteRoute {
        alias: String,
    },
}

#[tauri::command]
pub async fn save_gateway_config(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    edit: ConfigEdit,
) -> Result<GatewayView> {
    main_window(&window)?;
    let _guard = gateway.inner.lifecycle.lock().await;
    let mut config = gateway.editable_config()?;
    match edit {
        ConfigEdit::Port { listen_port } => config.listen_port = listen_port,
        ConfigEdit::SaveRoute {
            original_alias,
            route,
        } => {
            if let Some(alias) = original_alias {
                let existing = config
                    .routes
                    .iter_mut()
                    .find(|existing| existing.alias == alias)
                    .ok_or_else(|| "模型已变更，请刷新后重试。".to_string())?;
                let next_alias = route.alias.trim().to_owned();
                *existing = route;
                if alias != next_alias {
                    for member in config
                        .routes
                        .iter_mut()
                        .flat_map(|route| &mut route.members)
                    {
                        if *member == alias {
                            *member = next_alias.clone();
                        }
                    }
                }
            } else {
                config.routes.push(route);
            }
        }
        ConfigEdit::DeleteRoute { alias } => config.routes.retain(|route| route.alias != alias),
    }
    Ok(gateway.save_config(config)?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDraft {
    id: String,
    name: String,
    base_url: String,
    protocol: Protocol,
    #[serde(default)]
    auth: ProviderAuth,
    #[serde(default)]
    endpoints: ProviderEndpoints,
}

#[tauri::command]
pub async fn save_gateway_provider(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    draft: ProviderDraft,
    api_key: Option<String>,
) -> Result<GatewayView> {
    main_window(&window)?;
    let _guard = gateway.inner.lifecycle.lock().await;
    Ok(gateway.save_provider(
        Provider {
            id: draft.id,
            name: draft.name,
            kind: ProviderKind::ApiKey,
            protocol: draft.protocol,
            base_url: draft.base_url,
            credential_ref: String::new(),
            auth: draft.auth,
            endpoints: draft.endpoints,
            models: Vec::new(),
        },
        api_key,
    )?)
}

#[tauri::command]
pub async fn delete_gateway_provider(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    provider_id: String,
) -> Result<GatewayView> {
    main_window(&window)?;
    let _guard = gateway.inner.lifecycle.lock().await;
    Ok(gateway.delete_provider(&provider_id)?)
}

#[tauri::command]
pub async fn fetch_gateway_models(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    provider_id: String,
) -> Result<GatewayView> {
    main_window(&window)?;
    let (provider, key) = gateway.model_source(&provider_id)?;
    let models = super::catalog::fetch(&gateway.inner.client, &provider, &key).await?;
    let _guard = gateway.inner.lifecycle.lock().await;
    Ok(gateway.save_provider_models(&provider, models)?)
}

#[tauri::command]
pub async fn reveal_gateway_token(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<String> {
    main_window(&window)?;
    Ok(gateway.reveal_token()?)
}

#[tauri::command]
pub async fn rotate_gateway_token(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    let _guard = gateway.inner.lifecycle.lock().await;
    gateway.rotate_token()?;
    Ok(gateway.view())
}

#[tauri::command]
pub async fn begin_chatgpt_login(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    account_id: Option<String>,
) -> Result<GatewayView> {
    main_window(&window)?;
    gateway.begin_chatgpt_login(account_id).await?;
    Ok(gateway.view())
}

#[tauri::command]
pub async fn cancel_chatgpt_login(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    gateway.cancel_chatgpt_login().await;
    Ok(gateway.view())
}

#[tauri::command]
pub async fn select_chatgpt_account(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    account_id: String,
) -> Result<GatewayView> {
    main_window(&window)?;
    gateway.select_chatgpt_account(&account_id).await?;
    Ok(gateway.view())
}

#[tauri::command]
pub async fn refresh_chatgpt_models(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
) -> Result<GatewayView> {
    main_window(&window)?;
    gateway.sync_chatgpt_models().await?;
    Ok(gateway.view())
}

#[tauri::command]
pub async fn sign_out_chatgpt(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    account_id: String,
) -> Result<SignOutResult> {
    main_window(&window)?;
    Ok(gateway.sign_out_chatgpt(&account_id).await?)
}

#[tauri::command]
pub async fn open_chatgpt_usage(window: WebviewWindow) -> Result<()> {
    main_window(&window)?;
    Ok(chatgpt_oauth::open_browser(
        "https://chatgpt.com/settings/usage",
    )?)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    CodexCli,
    CodexDesktop,
    ClaudeCode,
    OpenCode,
}

impl Agent {
    fn protocol(self) -> Protocol {
        match self {
            Self::CodexCli | Self::CodexDesktop => Protocol::Responses,
            Self::ClaudeCode => Protocol::Messages,
            Self::OpenCode => Protocol::ChatCompletions,
        }
    }
}

#[derive(Default)]
pub struct AgentPreview(Mutex<Option<(String, Change)>>);

#[derive(Serialize)]
pub struct PreviewTicket {
    id: String,
    #[serde(flatten)]
    preview: Preview,
}

#[tauri::command]
pub async fn preview_gateway_agent(
    window: WebviewWindow,
    gateway: State<'_, GatewayController>,
    pending: State<'_, AgentPreview>,
    agent: Agent,
    model: Option<String>,
    remove: bool,
) -> Result<PreviewTicket> {
    main_window(&window)?;
    let home = window
        .path()
        .home_dir()
        .map_err(|_| "无法定位用户目录。".to_string())?;
    let codex_home = std::env::var_os("CODEX_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    if matches!(agent, Agent::CodexDesktop) && !cfg!(target_os = "macos") {
        return Err("Codex 桌面接入目前仅提供 macOS 钥匙串配置。"
            .to_string()
            .into());
    }
    if matches!(agent, Agent::ClaudeCode | Agent::OpenCode) && !cfg!(unix) {
        return Err("此客户端的接入脚本需要 POSIX shell。".to_string().into());
    }
    let config = gateway.editable_config()?;
    let origin = format!("http://127.0.0.1:{}", config.listen_port);
    let url = format!("{origin}/v1");
    let models = config
        .model_aliases()
        .into_iter()
        .filter(|alias| {
            config.resolve_targets(alias).is_ok_and(|targets| {
                targets.iter().any(|target| {
                    target
                        .provider
                        .upstream_protocol(agent.protocol())
                        .is_some_and(|upstream| {
                            super::protocol::supports(agent.protocol(), upstream)
                        })
                })
            })
        })
        .collect::<Vec<_>>();
    let alias = if remove {
        ""
    } else {
        model
            .as_deref()
            .filter(|model| models.iter().any(|alias| alias == model))
            .ok_or_else(|| "请先选择与客户端协议兼容的已启用模型。".to_string())?
    };
    let clients = window
        .path()
        .app_config_dir()
        .map_err(|_| "无法定位续流的配置目录。".to_string())?
        .join("gateway-clients");
    let change = match (agent, remove) {
        (Agent::CodexCli, true) => agents::codex::preview_profile_removal(&codex_home)?,
        (Agent::CodexCli, false) => agents::codex::preview_profile(&codex_home, &url, alias)?,
        (Agent::CodexDesktop, true) => agents::codex::preview_desktop_removal(&codex_home)?,
        (Agent::CodexDesktop, false) => agents::codex::preview_desktop(&codex_home, &url, alias)?,
        (Agent::ClaudeCode, _) => agents::claude_code::preview(&clients, &origin, alias, remove)?,
        (Agent::OpenCode, _) => agents::open_code::preview(&clients, &url, &models, alias, remove)?,
    };
    let ticket = PreviewTicket {
        id: chatgpt_oauth::random_url_safe(16),
        preview: change.preview.clone(),
    };
    *pending
        .0
        .lock()
        .map_err(|_| "无法保存配置预览。".to_string())? = Some((ticket.id.clone(), change));
    Ok(ticket)
}

#[tauri::command]
pub async fn apply_gateway_agent(
    window: WebviewWindow,
    pending: State<'_, AgentPreview>,
    id: String,
) -> Result<()> {
    main_window(&window)?;
    let mut pending = pending
        .0
        .lock()
        .map_err(|_| "无法读取配置预览。".to_string())?;
    if pending.as_ref().is_none_or(|(current, _)| *current != id) {
        return Err("配置预览已失效，请重新预览。".to_string().into());
    }
    let (_, change) = pending
        .take()
        .ok_or_else(|| "配置预览已失效。".to_string())?;
    Ok(change.apply()?)
}
