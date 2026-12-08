use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use url::Url;

pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_PORT: u16 = 48445;
pub const CHATGPT_BASE_URL: &str = "https://api.openai.com/v1";
pub const MAX_PROVIDER_MODELS: usize = 500;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    ApiKey,
    ChatgptPlan,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Protocol {
    #[default]
    Responses,
    ChatCompletions,
    Messages,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderAuth {
    #[default]
    Auto,
    Bearer,
    XApiKey,
    Both,
}

impl ProviderAuth {
    pub fn uses_x_api_key(self, protocol: Protocol) -> bool {
        match self {
            Self::Auto => protocol == Protocol::Messages,
            Self::XApiKey | Self::Both => true,
            Self::Bearer => false,
        }
    }

    pub fn uses_bearer(self, protocol: Protocol) -> bool {
        match self {
            Self::Auto => protocol != Protocol::Messages,
            Self::Bearer | Self::Both => true,
            Self::XApiKey => false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProviderModel {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProviderEndpoints {
    pub responses: String,
    pub chat_completions: String,
    pub messages: String,
}

impl ProviderEndpoints {
    pub fn for_protocol(&self, protocol: Protocol) -> &str {
        match protocol {
            Protocol::Responses => &self.responses,
            Protocol::ChatCompletions => &self.chat_completions,
            Protocol::Messages => &self.messages,
        }
    }

    pub fn normalize(&mut self) {
        for endpoint in [
            &mut self.responses,
            &mut self.chat_completions,
            &mut self.messages,
        ] {
            *endpoint = endpoint.trim().trim_end_matches('/').to_string();
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    #[serde(default)]
    pub protocol: Protocol,
    #[serde(default)]
    pub base_url: String,
    pub credential_ref: String,
    #[serde(default)]
    pub auth: ProviderAuth,
    #[serde(default)]
    pub endpoints: ProviderEndpoints,
    #[serde(default)]
    pub models: Vec<ProviderModel>,
}

impl Provider {
    pub fn endpoint(&self, protocol: Protocol) -> Option<&str> {
        if self.kind == ProviderKind::ChatgptPlan {
            return (protocol == Protocol::Responses).then_some(CHATGPT_BASE_URL);
        }
        let explicit = self.endpoints.for_protocol(protocol).trim();
        if !explicit.is_empty() {
            return Some(explicit);
        }
        (self.protocol == protocol && !self.base_url.trim().is_empty())
            .then_some(self.base_url.trim())
    }

    pub fn serves(&self, protocol: Protocol) -> bool {
        self.endpoint(protocol).is_some()
    }

    pub fn preferred_protocol(&self) -> Protocol {
        if self.kind == ProviderKind::ChatgptPlan {
            return Protocol::Responses;
        }
        if self.serves(self.protocol) {
            return self.protocol;
        }
        [
            Protocol::Responses,
            Protocol::ChatCompletions,
            Protocol::Messages,
        ]
        .into_iter()
        .find(|protocol| self.serves(*protocol))
        .unwrap_or(self.protocol)
    }

    pub fn upstream_protocol(&self, client: Protocol) -> Option<Protocol> {
        if self.serves(client) {
            return Some(client);
        }
        self.serves(Protocol::Responses)
            .then_some(Protocol::Responses)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModelRoute {
    pub alias: String,
    pub provider_id: String,
    pub upstream_model: String,
    pub enabled: bool,
    /// Ordered candidates when this route is a `group/<id>` route.
    pub members: Vec<String>,
}

impl Default for ModelRoute {
    fn default() -> Self {
        Self {
            alias: String::new(),
            provider_id: String::new(),
            upstream_model: String::new(),
            enabled: true,
            members: Vec::new(),
        }
    }
}

impl ModelRoute {
    pub fn is_group(&self) -> bool {
        !self.members.is_empty()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GatewayConfig {
    pub schema_version: u32,
    pub listen_port: u16,
    pub providers: Vec<Provider>,
    pub routes: Vec<ModelRoute>,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            listen_port: DEFAULT_PORT,
            providers: Vec::new(),
            routes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTarget {
    pub provider: Provider,
    pub upstream_model: String,
}

#[derive(Debug)]
pub enum ResolveFailure {
    UnknownModel,
    NoUsableTarget,
}

impl GatewayConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err("网关配置版本不受支持，请更新续流。".into());
        }
        if self.listen_port == 0 {
            return Err("监听端口须在 1 到 65535 之间。".into());
        }

        let mut provider_ids = HashSet::new();
        let mut credential_refs = HashSet::new();
        for provider in &self.providers {
            validate_provider(provider)?;
            if !provider_ids.insert(provider.id.as_str()) {
                return Err(format!("供应商 ID「{}」重复。", provider.id));
            }
            if !credential_refs.insert(provider.credential_ref.as_str()) {
                return Err(format!("凭据引用「{}」重复。", provider.credential_ref));
            }
        }

        let mut aliases = HashSet::new();
        for route in &self.routes {
            validate_alias(&route.alias)?;
            if !aliases.insert(route.alias.as_str()) {
                return Err(format!("模型别名「{}」重复。", route.alias));
            }
            if route.is_group() {
                if !route.alias.starts_with("group/") {
                    return Err(format!("路由组别名「{}」须以 group/ 开头。", route.alias));
                }
                let mut members = HashSet::new();
                let mut billing = None;
                for member in &route.members {
                    if member == &route.alias {
                        return Err(format!("路由组「{}」不能引用自身。", route.alias));
                    }
                    if !members.insert(member.as_str()) {
                        return Err(format!("路由组「{}」的成员重复。", route.alias));
                    }
                    let target = self
                        .routes
                        .iter()
                        .find(|candidate| &candidate.alias == member)
                        .ok_or_else(|| {
                            format!("路由组「{}」引用了未配置的模型「{member}」。", route.alias)
                        })?;
                    if target.is_group() {
                        return Err("路由组不能嵌套其它路由组。".into());
                    }
                    let target_kind = self
                        .provider(&target.provider_id)
                        .map(|provider| provider.kind);
                    if billing.is_some() && billing != target_kind {
                        return Err("路由组成员须使用同一种计费方式。".into());
                    }
                    billing = target_kind;
                    if !target.enabled {
                        return Err(format!(
                            "路由组「{}」的成员「{member}」未启用。",
                            route.alias
                        ));
                    }
                }
            } else {
                if route.alias.starts_with("group/") {
                    return Err(format!("路由组「{}」缺少成员。", route.alias));
                }
                if route.provider_id.is_empty() {
                    return Err(format!("模型「{}」缺少供应商。", route.alias));
                }
                if route.upstream_model.trim().is_empty() {
                    return Err(format!("模型「{}」缺少上游模型名。", route.alias));
                }
                if !provider_ids.contains(route.provider_id.as_str()) {
                    return Err(format!(
                        "模型「{}」引用了未配置的供应商「{}」。",
                        route.alias, route.provider_id
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    pub fn enabled_route(&self, alias: &str) -> Option<&ModelRoute> {
        self.routes
            .iter()
            .find(|route| route.alias == alias && route.enabled)
    }

    /// Resolves a plain model alias to its upstream and model name.
    pub fn resolve_model(&self, alias: &str) -> Option<ResolvedTarget> {
        let route = self.enabled_route(alias)?;
        if route.is_group() {
            return None;
        }
        let provider = self.provider(&route.provider_id)?.clone();
        Some(ResolvedTarget {
            provider,
            upstream_model: route.upstream_model.clone(),
        })
    }

    /// Resolves an alias to every ordered candidate it may be served by.
    pub fn resolve_targets(&self, alias: &str) -> Result<Vec<ResolvedTarget>, ResolveFailure> {
        let route = self
            .enabled_route(alias)
            .ok_or(ResolveFailure::UnknownModel)?;
        if !route.is_group() {
            return self
                .resolve_model(alias)
                .map(|target| vec![target])
                .ok_or(ResolveFailure::NoUsableTarget);
        }
        let targets: Vec<ResolvedTarget> = route
            .members
            .iter()
            .filter_map(|member| self.resolve_model(member))
            .collect();
        if targets.is_empty() {
            Err(ResolveFailure::NoUsableTarget)
        } else {
            Ok(targets)
        }
    }

    /// Aliases the gateway can serve: enabled models and non-empty groups.
    pub fn model_aliases(&self) -> Vec<String> {
        self.routes
            .iter()
            .filter(|route| route.enabled)
            .filter(|route| {
                if route.is_group() {
                    route.members.iter().any(|member| {
                        self.routes
                            .iter()
                            .any(|candidate| &candidate.alias == member && candidate.enabled)
                    })
                } else {
                    true
                }
            })
            .map(|route| route.alias.clone())
            .collect()
    }

    pub fn normalize(&mut self) {
        for provider in &mut self.providers {
            provider.id = provider.id.trim().to_string();
            provider.name = provider.name.trim().to_string();
            provider.base_url = provider.base_url.trim().trim_end_matches('/').to_string();
            provider.endpoints.normalize();
            provider.credential_ref = provider.credential_ref.trim().to_string();
            if provider.credential_ref.is_empty() {
                provider.credential_ref = format!("provider/{}", provider.id);
            }
            let mut seen = HashSet::new();
            provider.models = provider
                .models
                .drain(..)
                .filter_map(|model| {
                    let id = model.id.trim();
                    if id.is_empty() || id.len() > 200 || !seen.insert(id.to_string()) {
                        return None;
                    }
                    let name = model.name.trim();
                    Some(ProviderModel {
                        id: id.to_string(),
                        name: if name.is_empty() || name.len() > 200 {
                            id.to_string()
                        } else {
                            name.to_string()
                        },
                    })
                })
                .take(MAX_PROVIDER_MODELS)
                .collect();
        }
        for route in &mut self.routes {
            route.alias = route.alias.trim().to_string();
            route.provider_id = route.provider_id.trim().to_string();
            route.upstream_model = route.upstream_model.trim().to_string();
            for member in &mut route.members {
                *member = member.trim().to_string();
            }
        }
    }
}

fn validate_provider(provider: &Provider) -> Result<(), String> {
    if provider.id.trim().is_empty() {
        return Err("供应商 ID 不能为空。".into());
    }
    if provider.id.len() > 64
        || !provider
            .id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err(format!(
            "供应商 ID「{}」只能包含字母、数字、- 和 _。",
            provider.id
        ));
    }
    if provider.name.trim().is_empty() {
        return Err(format!("供应商「{}」缺少名称。", provider.id));
    }
    if provider.credential_ref.trim().is_empty() {
        return Err(format!("供应商「{}」缺少凭据引用。", provider.id));
    }
    if provider.models.len() > MAX_PROVIDER_MODELS
        || provider
            .models
            .iter()
            .any(|model| model.id.trim().is_empty() || model.id.len() > 200)
    {
        return Err(format!("供应商「{}」的模型目录无效。", provider.id));
    }
    match provider.kind {
        ProviderKind::ApiKey => {
            let reference = format!("provider/{}", provider.id);
            if provider.id == "chatgpt"
                || !(provider.credential_ref == reference
                    || provider
                        .credential_ref
                        .strip_prefix(&format!("{reference}/"))
                        .is_some_and(|suffix| {
                            suffix.len() == 22
                                && suffix.bytes().all(|byte| {
                                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
                                })
                        }))
            {
                return Err("供应商 ID 或凭据引用不可用。".into());
            }
            validate_api_url(provider, "API 地址", &provider.base_url)?;
            for protocol in [
                Protocol::Responses,
                Protocol::ChatCompletions,
                Protocol::Messages,
            ] {
                let endpoint = provider.endpoints.for_protocol(protocol);
                if !endpoint.trim().is_empty() {
                    validate_api_url(provider, "协议地址", endpoint)?;
                }
            }
        }
        ProviderKind::ChatgptPlan => {
            if provider.id != "chatgpt"
                || provider.credential_ref != "chatgpt/account"
                || provider.protocol != Protocol::Responses
                || !provider.base_url.trim().is_empty()
                || !provider.endpoints.responses.trim().is_empty()
                || !provider.endpoints.chat_completions.trim().is_empty()
                || !provider.endpoints.messages.trim().is_empty()
            {
                return Err("ChatGPT 套餐的推理地址由官方协议固定。".into());
            }
        }
    }
    Ok(())
}

fn validate_api_url(provider: &Provider, label: &str, value: &str) -> Result<(), String> {
    let url = Url::parse(value.trim())
        .map_err(|_| format!("供应商「{}」的{label}无效。", provider.id))?;
    let loopback_http = url.scheme() == "http"
        && url
            .host_str()
            .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1"));
    if url.host().is_none() || (url.scheme() != "https" && !loopback_http) {
        return Err(format!(
            "供应商「{}」的{label}须使用 HTTPS，只有本机回环地址可以使用 HTTP。",
            provider.id
        ));
    }
    if url.username() != "" || url.password().is_some() {
        return Err(format!(
            "供应商「{}」的{label}不能包含用户名或密码。",
            provider.id
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(format!(
            "供应商「{}」的{label}不能包含查询串或片段。",
            provider.id
        ));
    }
    let path = url.path().trim_end_matches('/');
    if path.ends_with("/responses")
        || path.ends_with("/chat/completions")
        || path.ends_with("/messages")
        || path.ends_with("/models")
    {
        return Err(format!(
            "供应商「{}」请填写 API 基地址，不要包含具体接口路径。",
            provider.id
        ));
    }
    Ok(())
}

pub(super) fn validate_alias(alias: &str) -> Result<(), String> {
    if alias.trim().is_empty() {
        return Err("模型别名不能为空。".into());
    }
    if !alias.contains('/')
        || alias
            .split('/')
            .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return Err("模型别名须使用供应商/模型格式。".into());
    }
    if alias.len() > 120 {
        return Err("模型别名过长。".into());
    }
    if !alias.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '/' | '-')
    }) {
        return Err(format!(
            "模型别名「{alias}」只能包含字母、数字、. _ / 和 -。"
        ));
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<GatewayConfig, String> {
    match fs::read(path) {
        Ok(contents) => {
            let mut config: GatewayConfig = serde_json::from_slice(&contents)
                .map_err(|_| "网关配置格式无效，请检查 gateway.json。".to_string())?;
            config.normalize();
            config.validate()?;
            Ok(config)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(GatewayConfig::default()),
        Err(_) => Err("无法读取网关配置，请检查 gateway.json 的访问权限。".into()),
    }
}

pub fn save(path: &Path, config: &GatewayConfig) -> io::Result<()> {
    crate::settings::save_json(path, config)
}

pub fn inference_url(provider: &Provider, protocol: Protocol) -> Result<Url, String> {
    let base = provider
        .endpoint(protocol)
        .ok_or_else(|| "供应商未配置此协议的地址。".to_string())?;
    let mut url = Url::parse(base).map_err(|_| "供应商 API 地址无效。".to_string())?;
    url.path_segments_mut()
        .map_err(|_| "供应商 API 地址无效。".to_string())?
        .pop_if_empty()
        .extend(match protocol {
            Protocol::Responses => &["responses"][..],
            Protocol::ChatCompletions => &["chat", "completions"][..],
            Protocol::Messages => &["messages"][..],
        });
    Ok(url)
}

pub fn models_url(provider: &Provider, protocol: Protocol) -> Result<Url, String> {
    let base = provider
        .endpoint(protocol)
        .ok_or_else(|| "供应商未配置此协议的地址。".to_string())?;
    let mut url = Url::parse(base).map_err(|_| "供应商 API 地址无效。".to_string())?;
    url.path_segments_mut()
        .map_err(|_| "供应商 API 地址无效。".to_string())?
        .pop_if_empty()
        .extend(["models"]);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api_provider(id: &str) -> Provider {
        Provider {
            id: id.into(),
            name: id.into(),
            kind: ProviderKind::ApiKey,
            protocol: Protocol::Responses,
            base_url: "https://api.example.com/v1".into(),
            credential_ref: format!("provider/{id}"),
            auth: ProviderAuth::Auto,
            endpoints: ProviderEndpoints::default(),
            models: Vec::new(),
        }
    }

    fn model(alias: &str, provider: &str) -> ModelRoute {
        ModelRoute {
            alias: alias.into(),
            provider_id: provider.into(),
            upstream_model: "gpt-test".into(),
            ..ModelRoute::default()
        }
    }

    fn valid_config() -> GatewayConfig {
        GatewayConfig {
            providers: vec![api_provider("openai")],
            routes: vec![model("work/openai", "openai")],
            ..GatewayConfig::default()
        }
    }

    #[test]
    fn missing_config_is_disabled_and_valid_config_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("gateway.json");
        assert_eq!(load(&path).unwrap(), GatewayConfig::default());
        let config = valid_config();
        save(&path, &config).unwrap();
        assert_eq!(load(&path).unwrap(), config);
    }

    #[test]
    fn duplicate_aliases_are_rejected() {
        let mut config = valid_config();
        config.routes.push(model("work/openai", "openai"));
        assert!(config.validate().unwrap_err().contains("重复"));
    }

    #[test]
    fn invalid_addresses_are_rejected() {
        let mut config = valid_config();
        config.providers[0].base_url = "http://api.example.com/v1".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "ftp://api.example.com/v1".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "https://user:pass@api.example.com/v1".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "https://api.example.com/v1?key=1".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "https://api.example.com/responses".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "http://127.0.0.1:9000/v1".into();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn unknown_and_unsupported_versions_are_rejected() {
        let mut config = valid_config();
        config.schema_version = 2;
        assert!(config.validate().is_err());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("gateway.json");
        fs::write(&path, br#"{"schemaVersion":1,"listenPort":0}"#).unwrap();
        assert!(load(&path).is_err());
        fs::write(&path, b"{").unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn model_references_and_groups_are_validated() {
        let mut config = valid_config();
        config.routes.push(model("other/model", "missing"));
        assert!(config.validate().is_err());

        let mut config = valid_config();
        config.routes.push(ModelRoute {
            alias: "group/fast".into(),
            members: vec!["missing".into()],
            ..ModelRoute::default()
        });
        assert!(config.validate().is_err());

        let mut config = valid_config();
        config.routes.push(ModelRoute {
            alias: "group/fast".into(),
            members: vec!["work/openai".into()],
            ..ModelRoute::default()
        });
        assert!(config.validate().is_ok());
        assert_eq!(config.resolve_targets("group/fast").unwrap().len(), 1);
    }

    #[test]
    fn groups_cannot_nest_or_repeat_members() {
        let mut config = valid_config();
        config.routes.push(ModelRoute {
            alias: "group/first".into(),
            members: vec!["work/openai".into()],
            ..ModelRoute::default()
        });
        let mut nested = config.clone();
        nested.routes.push(ModelRoute {
            alias: "group/second".into(),
            members: vec!["group/first".into()],
            ..ModelRoute::default()
        });
        assert!(nested.validate().unwrap_err().contains("嵌套"));

        let mut repeated = config;
        repeated.routes.push(ModelRoute {
            alias: "group/second".into(),
            members: vec!["work/openai".into(), "work/openai".into()],
            ..ModelRoute::default()
        });
        assert!(repeated.validate().unwrap_err().contains("重复"));
    }

    #[test]
    fn resolve_model_replaces_only_enabled_models() {
        let mut config = valid_config();
        let target = config.resolve_model("work/openai").unwrap();
        assert_eq!(target.upstream_model, "gpt-test");
        assert_eq!(target.provider.id, "openai");
        assert!(config.resolve_model("missing").is_none());
        config.routes[0].enabled = false;
        assert!(config.resolve_model("work/openai").is_none());
        assert!(config.model_aliases().is_empty());
    }

    #[test]
    fn responses_url_keeps_the_configured_prefix() {
        let provider = api_provider("openai");
        assert_eq!(
            inference_url(&provider, Protocol::Responses)
                .unwrap()
                .as_str(),
            "https://api.example.com/v1/responses"
        );
        assert_eq!(
            models_url(&provider, Protocol::Responses).unwrap().as_str(),
            "https://api.example.com/v1/models"
        );
        let provider = Provider {
            kind: ProviderKind::ChatgptPlan,
            base_url: String::new(),
            ..api_provider("chatgpt")
        };
        assert_eq!(
            inference_url(&provider, Protocol::Responses)
                .unwrap()
                .as_str(),
            "https://api.openai.com/v1/responses"
        );
        assert_eq!(
            models_url(&provider, Protocol::Responses).unwrap().as_str(),
            "https://api.openai.com/v1/models"
        );
    }

    #[test]
    fn multi_protocol_endpoints_prefer_a_native_protocol() {
        let mut provider = api_provider("multi");
        provider.endpoints.chat_completions = "https://chat.example.com/v1".into();
        provider.endpoints.messages = "https://messages.example.com/v1".into();
        assert_eq!(
            provider.upstream_protocol(Protocol::ChatCompletions),
            Some(Protocol::ChatCompletions)
        );
        assert_eq!(
            provider.upstream_protocol(Protocol::Messages),
            Some(Protocol::Messages)
        );
        assert_eq!(
            provider.upstream_protocol(Protocol::Responses),
            Some(Protocol::Responses)
        );
        assert_eq!(
            inference_url(&provider, Protocol::ChatCompletions)
                .unwrap()
                .as_str(),
            "https://chat.example.com/v1/chat/completions"
        );
        assert_eq!(
            inference_url(&provider, Protocol::Messages)
                .unwrap()
                .as_str(),
            "https://messages.example.com/v1/messages"
        );
        assert_eq!(provider.preferred_protocol(), Protocol::Responses);
    }

    #[test]
    fn base_urls_and_alternate_endpoints_reject_concrete_interface_paths() {
        let mut config = valid_config();
        config.providers[0].base_url = "https://api.example.com/v1/models".into();
        assert!(config.validate().is_err());
        config.providers[0].base_url = "https://api.example.com/v1".into();
        config.providers[0].endpoints.messages = "https://api.example.com/v1/models".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn an_invalid_alternate_endpoint_is_rejected() {
        let mut config = valid_config();
        config.providers[0].endpoints.messages = "http://api.example.com/v1".into();
        assert!(config.validate().is_err());
        config.providers[0].endpoints.messages = "https://messages.example.com/v1".into();
        assert!(config.validate().is_ok());
    }
}
