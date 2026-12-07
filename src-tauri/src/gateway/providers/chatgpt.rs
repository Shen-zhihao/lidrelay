use super::chatgpt_oauth::{self, verify_id_token};
use crate::gateway::config::{CHATGPT_BASE_URL, validate_alias};
use crate::gateway::credentials::CredentialStore;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

pub const CHATGPT_CREDENTIAL_REF: &str = "chatgpt/account";
pub const ID: &str = "chatgpt";
pub const NAME: &str = "ChatGPT 套餐";
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
const REFRESH_MARGIN: u64 = 180;
const AUTH_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
pub struct ChatgptEndpoints {
    pub issuer: String,
    pub authorize_url: String,
    pub token_url: String,
    pub api: String,
}

impl Default for ChatgptEndpoints {
    fn default() -> Self {
        Self {
            issuer: "https://auth.openai.com".into(),
            authorize_url: "https://auth.openai.com/api/accounts/authorize".into(),
            token_url: "https://auth.openai.com/api/accounts/oauth/token".into(),
            api: CHATGPT_BASE_URL.into(),
        }
    }
}

impl ChatgptEndpoints {
    pub fn responses_url(&self) -> String {
        format!("{}/responses", self.api.trim_end_matches('/'))
    }

    pub fn discovery_url(&self) -> String {
        format!(
            "{}/.well-known/openid-configuration",
            self.issuer.trim_end_matches('/')
        )
    }

    pub fn verified_issuer_endpoint(&self, candidate: &str) -> Result<Url, String> {
        let issuer = Url::parse(&self.issuer).map_err(|_| "授权服务地址无效。".to_string())?;
        let url = Url::parse(candidate).map_err(|_| "授权服务地址无效。".to_string())?;
        if url.origin() != issuer.origin() || !url.username().is_empty() || url.password().is_some()
        {
            return Err("授权服务返回的地址无效。".into());
        }
        Ok(url)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ChatgptModel {
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    pub id_token: String,
    pub expires_at: u64,
    pub scopes: Vec<String>,
    pub models: Vec<ChatgptModel>,
    pub expired: bool,
}

impl Tokens {
    pub fn grants_plan(&self) -> bool {
        self.scopes.iter().any(|scope| scope == PLAN_SCOPE)
    }

    fn update(&mut self, reply: TokenReply) -> Result<(), String> {
        if reply.access_token.is_empty()
            || reply.expires_in == 0
            || !reply
                .access_token
                .bytes()
                .all(|byte| byte.is_ascii_graphic())
        {
            return Err("授权服务返回的凭据不完整。".into());
        }
        if let Some(scope) = reply.scope {
            self.scopes = scope.split_whitespace().map(str::to_owned).collect();
        }
        self.access = reply.access_token;
        if !reply.refresh_token.is_empty() {
            self.refresh = reply.refresh_token;
        }
        if !reply.id_token.is_empty() {
            self.id_token = reply.id_token;
        }
        self.expires_at = now().saturating_add(reply.expires_in);
        self.expired = false;
        Ok(())
    }

    pub fn initial(reply: TokenReply) -> Result<Self, String> {
        if reply.refresh_token.is_empty() || reply.id_token.is_empty() {
            return Err("授权服务返回的凭据不完整。".into());
        }
        let mut tokens = Self {
            access: String::new(),
            refresh: String::new(),
            id_token: String::new(),
            expires_at: 0,
            scopes: Vec::new(),
            models: Vec::new(),
            expired: false,
        };
        tokens.update(reply)?;
        Ok(tokens)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Account {
    pub id: String,
    pub issuer: String,
    pub subject: String,
    pub client_id: String,
    pub email: String,
    pub plan: String,
    missing_scope: bool,
    pub tokens: Option<Tokens>,
}

impl Account {
    pub fn new(issuer: &str, subject: &str, client_id: &str, email: &str, plan: &str) -> Self {
        Self {
            id: chatgpt_oauth::pkce_challenge(&json!([issuer, subject, client_id]).to_string()),
            issuer: issuer.into(),
            subject: subject.into(),
            client_id: client_id.into(),
            email: email.into(),
            plan: plan.into(),
            missing_scope: false,
            tokens: None,
        }
    }

    pub fn display_name(&self) -> String {
        let name = if self.email.is_empty() {
            "ChatGPT 账号"
        } else {
            &self.email
        };
        // A short registration identifier distinguishes workspaces sharing an email.
        format!("{name} ({})", self.id.get(..6).unwrap_or(&self.id))
    }

    pub fn status(&self) -> AccountState {
        match &self.tokens {
            Some(tokens) if tokens.expired => AccountState::Expired,
            Some(tokens) if tokens.grants_plan() => AccountState::Authorized,
            Some(_) => AccountState::MissingScope,
            None if self.missing_scope => AccountState::MissingScope,
            None => AccountState::SignedOut,
        }
    }

    fn info(&self) -> ChatgptAccountInfo {
        ChatgptAccountInfo {
            id: self.id.clone(),
            display_name: self.display_name(),
            plan: self.plan.clone(),
            state: self.status(),
            expires_at: self.tokens.as_ref().map_or(0, |tokens| tokens.expires_at),
        }
    }

    pub fn offers(&self, model: &str) -> bool {
        self.status() == AccountState::Authorized
            && self
                .tokens
                .as_ref()
                .is_some_and(|tokens| tokens.models.iter().any(|entry| entry.slug == model))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountState {
    SignedOut,
    Authorized,
    MissingScope,
    Expired,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatgptAccountInfo {
    pub id: String,
    pub display_name: String,
    pub plan: String,
    pub state: AccountState,
    pub expires_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatgptAccountStatus {
    pub revision: u64,
    pub account: Option<ChatgptAccountInfo>,
    pub accounts: Vec<ChatgptAccountInfo>,
    pub models: Vec<ChatgptModel>,
    pub login: String,
    pub login_error: Option<String>,
}

impl Default for ChatgptAccountStatus {
    fn default() -> Self {
        Self {
            revision: 0,
            account: None,
            accounts: Vec::new(),
            models: Vec::new(),
            login: "idle".into(),
            login_error: None,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignOutResult {
    pub revoked: bool,
    pub message: String,
}

#[derive(Default, Deserialize, Serialize)]
struct AccountBook {
    selected: Option<String>,
    accounts: Vec<Account>,
}

pub struct ChatgptService {
    credentials: Arc<dyn CredentialStore>,
    pub endpoints: ChatgptEndpoints,
    pub client: reqwest::Client,
    transactions: Mutex<()>,
    revision: AtomicU64,
    sessions: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl ChatgptService {
    pub fn new(
        credentials: Arc<dyn CredentialStore>,
        endpoints: ChatgptEndpoints,
        client: reqwest::Client,
    ) -> Self {
        Self {
            credentials,
            endpoints,
            client,
            transactions: Mutex::new(()),
            revision: AtomicU64::new(0),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn read_book(&self) -> Result<AccountBook, String> {
        let Some(value) = self.credentials.get(CHATGPT_CREDENTIAL_REF)? else {
            return Ok(AccountBook::default());
        };
        serde_json::from_str(&value).map_err(|_| "ChatGPT 授权记录损坏，请检查系统凭据库。".into())
    }

    fn update_book<T>(
        &self,
        operation: impl FnOnce(&mut AccountBook) -> Result<T, String>,
    ) -> Result<T, String> {
        let _guard = self
            .transactions
            .lock()
            .map_err(|_| "无法保存 ChatGPT 授权。".to_string())?;
        let mut book = self.read_book()?;
        let result = operation(&mut book)?;
        let value =
            serde_json::to_string(&book).map_err(|_| "无法保存 ChatGPT 授权。".to_string())?;
        self.credentials.put(CHATGPT_CREDENTIAL_REF, &value)?;
        self.revision.fetch_add(1, Ordering::Release);
        Ok(result)
    }

    fn session(&self, id: &str) -> Result<Arc<tokio::sync::Mutex<()>>, String> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| "无法读取 ChatGPT 会话。".to_string())?;
        Ok(sessions.entry(id.into()).or_default().clone())
    }

    pub fn account(&self, id: &str) -> Result<Account, String> {
        self.read_book()?
            .accounts
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| "请先选择已保存的 ChatGPT 账号。".to_string())
    }

    pub fn selected(&self) -> Result<Option<Account>, String> {
        let book = self.read_book()?;
        Ok(book
            .accounts
            .into_iter()
            .find(|account| Some(&account.id) == book.selected.as_ref()))
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn view(&self) -> Result<ChatgptAccountStatus, String> {
        let revision = self.revision();
        let book = self.read_book()?;
        let selected = book
            .accounts
            .iter()
            .find(|account| Some(&account.id) == book.selected.as_ref());
        Ok(ChatgptAccountStatus {
            revision,
            account: selected.map(Account::info),
            accounts: book.accounts.iter().map(Account::info).collect(),
            models: selected
                .filter(|account| account.status() == AccountState::Authorized)
                .and_then(|account| account.tokens.as_ref())
                .map_or_else(Vec::new, |tokens| tokens.models.clone()),
            ..ChatgptAccountStatus::default()
        })
    }

    pub fn select(&self, id: &str) -> Result<(), String> {
        self.update_book(|book| {
            if !book
                .accounts
                .iter()
                .any(|account| account.id == id && account.status() == AccountState::Authorized)
            {
                return Err("此账号需要重新授权套餐权限。".into());
            }
            book.selected = Some(id.into());
            Ok(())
        })
    }

    pub async fn install(
        &self,
        mut account: Account,
        tokens: Option<Tokens>,
    ) -> Result<(), String> {
        let session = self.session(&account.id)?;
        let _guard = session.lock().await;
        self.update_book(|book| {
            account.missing_scope = tokens.is_none();
            account.tokens = tokens;
            let existing = book
                .accounts
                .iter()
                .position(|entry| entry.id == account.id);
            if account.tokens.is_some() {
                book.selected = Some(account.id.clone());
            } else if existing
                .is_some_and(|index| book.accounts[index].status() == AccountState::Authorized)
            {
                return Ok(());
            }
            if let Some(index) = existing {
                book.accounts[index] = account;
            } else {
                book.accounts.push(account);
            }
            Ok(())
        })
    }

    pub async fn ensure_access(self: &Arc<Self>, id: &str) -> Result<Tokens, String> {
        let _guard = self.session(id)?.lock_owned().await;
        let account = self.account(id)?;
        let tokens = account
            .tokens
            .clone()
            .ok_or_else(|| "请先完成 ChatGPT 套餐授权。".to_string())?;
        if tokens.expired {
            return Err("ChatGPT 授权已过期，请重新登录。".into());
        }
        if !tokens.grants_plan() {
            return Err("此 ChatGPT 账号缺少套餐权限。".into());
        }
        if tokens.expires_at > now().saturating_add(REFRESH_MARGIN) {
            return Ok(tokens);
        }
        // A request can disconnect after the issuer rotates its refresh token.
        // Keep the lock and finish saving that rotation independently of the caller.
        let service = self.clone();
        tokio::spawn(async move {
            let _guard = _guard;
            service.refresh(account, tokens).await
        })
        .await
        .map_err(|_| "无法刷新 ChatGPT 授权。".to_string())?
    }

    async fn refresh(&self, account: Account, mut tokens: Tokens) -> Result<Tokens, String> {
        let result = self
            .post_token(&[
                ("grant_type", "refresh_token"),
                ("client_id", &account.client_id),
                ("refresh_token", &tokens.refresh),
                ("resource", CHATGPT_BASE_URL),
            ])
            .await;
        match result {
            Ok(reply) => {
                if !reply.id_token.is_empty() {
                    let claims = verify_id_token(
                        &self.client,
                        &self.endpoints,
                        &reply.id_token,
                        &account.client_id,
                        None,
                    )
                    .await?;
                    if claims.subject != account.subject {
                        return Err("刷新结果与当前 ChatGPT 账号不匹配。".into());
                    }
                }
                tokens.update(reply)?;
            }
            Err(error) if error.terminal() => tokens.expired = true,
            Err(_) => return Err("暂时无法刷新 ChatGPT 授权，请稍后重试。".into()),
        }
        self.update_book(|book| {
            let saved = book
                .accounts
                .iter_mut()
                .find(|entry| entry.id == account.id)
                .ok_or_else(|| "ChatGPT 账号已移除。".to_string())?;
            saved.tokens = Some(tokens.clone());
            Ok(())
        })?;
        if tokens.expired {
            return Err("ChatGPT 授权已过期，请重新登录。".into());
        }
        if !tokens.grants_plan() {
            return Err("此 ChatGPT 账号缺少套餐权限。".into());
        }
        Ok(tokens)
    }

    pub async fn reload_models(self: &Arc<Self>, id: &str) -> Result<Vec<ChatgptModel>, String> {
        let tokens = self.ensure_access(id).await?;
        let models = self.fetch_models(&tokens.access).await?;
        let session = self.session(id)?;
        let _guard = session.lock().await;
        self.update_book(|book| {
            let current = book
                .accounts
                .iter_mut()
                .find(|entry| entry.id == id)
                .and_then(|entry| entry.tokens.as_mut())
                .filter(|current| current.access == tokens.access)
                .ok_or_else(|| "授权已变更，请重新读取模型目录。".to_string())?;
            current.models = models.clone();
            Ok(())
        })?;
        Ok(models)
    }

    pub async fn sign_out(&self, id: &str) -> Result<SignOutResult, String> {
        let session = self.session(id)?;
        let _guard = session.lock().await;
        let account = self.account(id)?;
        let tokens = self.update_book(|book| {
            let saved = book
                .accounts
                .iter_mut()
                .find(|entry| entry.id == id)
                .ok_or_else(|| "ChatGPT 账号已移除。".to_string())?;
            if book.selected.as_deref() == Some(id) {
                book.selected = None;
            }
            saved.missing_scope = false;
            Ok(saved.tokens.take())
        })?;
        let revoked = match tokens {
            Some(tokens) => self
                .revoke(&account.client_id, &tokens.refresh)
                .await
                .is_ok(),
            None => {
                return Ok(SignOutResult {
                    revoked: false,
                    message: "此账号没有可退出的授权。".into(),
                });
            }
        };
        let message = if revoked {
            "已退出 ChatGPT 授权。"
        } else {
            "已在本机退出。服务端撤销尚未确认，可在 ChatGPT 设置中断开续流。"
        };
        Ok(SignOutResult {
            revoked,
            message: message.into(),
        })
    }

    pub(crate) async fn post_token(&self, form: &[(&str, &str)]) -> Result<TokenReply, TokenError> {
        let response = self
            .client
            .post(&self.endpoints.token_url)
            .timeout(AUTH_TIMEOUT)
            .form(form)
            .send()
            .await
            .map_err(|_| TokenError(None))?;
        let status = response.status();
        let bytes = read_small(response, 1024 * 1024)
            .await
            .map_err(|_| TokenError(None))?;
        if status.is_success() {
            serde_json::from_slice(&bytes).map_err(|_| TokenError(None))
        } else {
            let code = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|body| {
                    body.get("error")
                        .and_then(|error| {
                            error
                                .as_str()
                                .or_else(|| error.get("code").and_then(Value::as_str))
                        })
                        .map(str::to_owned)
                });
            Err(TokenError(code))
        }
    }

    pub async fn fetch_models(&self, access: &str) -> Result<Vec<ChatgptModel>, String> {
        let url = format!("{}/models", self.endpoints.api.trim_end_matches('/'));
        let response = self
            .client
            .get(url)
            .timeout(AUTH_TIMEOUT)
            .bearer_auth(access)
            .send()
            .await
            .map_err(|_| "暂时无法读取 ChatGPT 模型目录。".to_string())?;
        let status = response.status();
        let body = read_small(response, MAX_CATALOG_BYTES).await?;
        if status.is_success() {
            return parse_models(&body);
        }
        let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        Err(plan_error(&parsed, status.as_u16())
            .unwrap_or("无法读取 ChatGPT 模型目录。")
            .into())
    }

    async fn revoke(&self, client_id: &str, refresh: &str) -> Result<(), String> {
        let discovery: Value = get_json(&self.client, &self.endpoints.discovery_url()).await?;
        let endpoint = discovery["revocation_endpoint"]
            .as_str()
            .ok_or_else(|| "授权服务未提供撤销地址。".to_string())?;
        let url = self.endpoints.verified_issuer_endpoint(endpoint)?;
        let response = self
            .client
            .post(url)
            .timeout(AUTH_TIMEOUT)
            .form(&[
                ("token", refresh),
                ("token_type_hint", "refresh_token"),
                ("client_id", client_id),
            ])
            .send()
            .await
            .map_err(|_| "授权服务未确认撤销。".to_string())?;
        if response.status() != reqwest::StatusCode::OK {
            return Err("授权服务未确认撤销。".into());
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct TokenReply {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub id_token: String,
    #[serde(default)]
    pub expires_in: u64,
    pub scope: Option<String>,
}

pub struct TokenError(Option<String>);

impl TokenError {
    fn terminal(&self) -> bool {
        matches!(
            self.0.as_deref(),
            Some(
                "invalid_grant"
                    | "invalid_refresh_token"
                    | "token_expired"
                    | "refresh_token_expired"
                    | "refresh_token_invalidated"
                    | "refresh_token_reused"
                    | "invalid_client"
            )
        )
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

async fn read_small(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "授权服务连接中断。".to_string())?
    {
        if bytes.len() + chunk.len() > limit {
            return Err("授权服务返回的响应过大。".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(super) async fn get_json<T: DeserializeOwned>(
    client: &reqwest::Client,
    url: impl reqwest::IntoUrl,
) -> Result<T, String> {
    let response = client
        .get(url)
        .timeout(AUTH_TIMEOUT)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| "无法读取授权服务信息。".to_string())?;
    serde_json::from_slice(&read_small(response, 1024 * 1024).await?)
        .map_err(|_| "授权服务响应无效。".into())
}

fn parse_models(bytes: &[u8]) -> Result<Vec<ChatgptModel>, String> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| "ChatGPT 模型目录格式无效。".to_string())?;
    let list = value["models"]
        .as_array()
        .ok_or_else(|| "ChatGPT 模型目录格式无效。".to_string())?;
    let mut seen = std::collections::HashSet::new();
    Ok(list
        .iter()
        .filter_map(|entry| {
            let slug = entry["slug"].as_str()?;
            if entry["visibility"].as_str() != Some("list")
                || validate_alias(&format!("{ID}/{slug}")).is_err()
                || !seen.insert(slug)
            {
                return None;
            }
            let name = entry["display_name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .unwrap_or(slug);
            Some(ChatgptModel {
                slug: slug.into(),
                name: name.into(),
            })
        })
        .collect())
}

pub fn plan_error(body: &Value, status: u16) -> Option<&'static str> {
    let error = body
        .get("error")
        .or_else(|| body.get("detail"))
        .or_else(|| body.pointer("/response/error"));
    match error
        .and_then(|error| error.get("code").or_else(|| error.get("type")))
        .and_then(Value::as_str)
    {
        Some("subscription_sharing_usage_limit_exceeded") => {
            Some("ChatGPT 套餐额度已用完，可在套餐用量页查看。")
        }
        Some("subscription_sharing_user_not_eligible" | "chatpass_v2_scope_not_authorized") => {
            Some("此 ChatGPT 账号缺少套餐权限。")
        }
        Some("subscription_sharing_invalid_user" | "chatpass_v2_invalid_authorization_context") => {
            Some("ChatGPT 授权已失效，请重新登录。")
        }
        Some("subscription_sharing_unsupported_capability" | "model_not_found") => {
            Some("此 ChatGPT 模型或请求能力不可用。")
        }
        _ => match status {
            401 => Some("ChatGPT 授权已失效，请重新登录。"),
            404 => Some("此 ChatGPT 模型不可用。"),
            429 => Some("ChatGPT 套餐暂时受限，可在套餐用量页查看。"),
            _ => None,
        },
    }
}

const UNSUPPORTED_TOOLS: &[&str] = &[
    "image_generation",
    "file_search",
    "code_interpreter",
    "computer_use",
    "computer_use_preview",
    "computer",
    "mcp",
    "tool_search",
];

fn check_tools(tools: &[Value]) -> Result<(), String> {
    for tool in tools {
        if tool["type"]
            .as_str()
            .is_some_and(|kind| UNSUPPORTED_TOOLS.contains(&kind))
            || tool.get("programmatic_tool_calling").is_some()
        {
            return Err("ChatGPT 套餐不支持请求中的服务端工具。".into());
        }
        if let Some(nested) = tool["tools"].as_array() {
            check_tools(nested)?;
        }
    }
    Ok(())
}

pub fn prepare_request(body: &mut Map<String, Value>) -> Result<(), String> {
    if body
        .get("previous_response_id")
        .is_some_and(|value| !value.is_null())
    {
        return Err("ChatGPT 套餐需要完整对话历史，请移除 previous_response_id。".into());
    }
    if body
        .get("conversation")
        .is_some_and(|value| !value.is_null())
    {
        return Err("ChatGPT 套餐需要完整对话历史，请将对话内容放入 input。".into());
    }
    if let Some(tools) = body.get("tools").and_then(Value::as_array) {
        check_tools(tools)?;
    }
    let input = body
        .get_mut("input")
        .ok_or_else(|| "ChatGPT 套餐需要完整 input。".to_string())?;
    if let Some(text) = input.as_str().filter(|text| !text.is_empty()) {
        *input =
            json!([{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}]);
    }
    let items = input
        .as_array_mut()
        .filter(|items| !items.is_empty())
        .ok_or_else(|| "ChatGPT 套餐需要完整 input。".to_string())?;
    for item in items {
        if let Some(item) = item.as_object_mut() {
            if item.get("role").and_then(Value::as_str) == Some("system") {
                item.insert("role".into(), Value::String("developer".into()));
            }
            if let Some(tools) = item.get("tools").and_then(Value::as_array) {
                check_tools(tools)?;
            }
        }
    }
    for field in [
        "background",
        "conversation",
        "max_output_tokens",
        "max_tool_calls",
        "metadata",
        "moderation",
        "multi_agent",
        "prompt",
        "prompt_cache_retention",
        "safety_identifier",
        "temperature",
        "top_logprobs",
        "top_p",
        "truncation",
        "user",
        "previous_response_id",
    ] {
        body.remove(field);
    }
    body.insert("store".into(), Value::Bool(false));
    body.insert("stream".into(), Value::Bool(true));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_catalog_only_accepts_listed_slugs() {
        let models = parse_models(br#"{"models":[{"slug":"gpt-fixture","visibility":"list","display_name":"Fixture"},{"slug":"hidden","visibility":"hidden"},{"slug":"unlisted"}]}"#).unwrap();
        assert_eq!(
            models,
            [ChatgptModel {
                slug: "gpt-fixture".into(),
                name: "Fixture".into()
            }]
        );
    }

    #[test]
    fn complete_input_is_required_and_system_role_is_adapted() {
        let mut incremental = Map::from_iter([
            ("previous_response_id".into(), json!("resp_previous")),
            ("input".into(), json!("follow-up")),
        ]);
        assert!(prepare_request(&mut incremental).is_err());
        let request = json!({"input": [{"role":"system","content":"rules"},{"type":"function_call_output","call_id":"call_1","output":"done"}],"store": true, "stream": false});
        let mut request = request.as_object().unwrap().clone();
        prepare_request(&mut request).unwrap();
        assert_eq!(request["stream"], true);
        assert_eq!(request["store"], false);
        assert_eq!(request["input"][0]["role"], "developer");
        assert_eq!(request["input"][1]["call_id"], "call_1");
    }
}
