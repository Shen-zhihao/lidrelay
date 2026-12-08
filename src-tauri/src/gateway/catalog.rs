use super::config::{MAX_PROVIDER_MODELS, Protocol, Provider, ProviderModel, models_url};
use axum::http::header;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

pub async fn fetch(
    client: &reqwest::Client,
    provider: &Provider,
    key: &str,
) -> Result<Vec<ProviderModel>, String> {
    let protocol = provider.preferred_protocol();
    let url = models_url(provider, protocol)?;
    let mut request = client
        .get(url)
        .timeout(FETCH_TIMEOUT)
        .header(header::ACCEPT, "application/json");
    if provider.auth.uses_x_api_key(protocol) {
        request = request.header("x-api-key", key);
    }
    if provider.auth.uses_bearer(protocol) {
        request = request.bearer_auth(key);
    }
    if protocol == Protocol::Messages {
        request = request.header("anthropic-version", "2023-06-01");
    }
    let response = request
        .send()
        .await
        .map_err(|_| "无法连接供应商模型目录。".to_string())?;
    let status = response.status();
    let bytes = read_limited(response, MAX_CATALOG_BYTES).await?;
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 => "供应商拒绝模型目录访问，请检查 API Key。",
            404 => "供应商未提供模型目录接口。",
            429 => "供应商模型目录请求受限，请稍后重试。",
            _ => "供应商模型目录读取失败。",
        }
        .into());
    }
    parse_models(&bytes)
}

async fn read_limited(mut response: reqwest::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "供应商模型目录连接中断。".to_string())?
    {
        if bytes.len() + chunk.len() > limit {
            return Err("供应商模型目录过大。".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn parse_models(bytes: &[u8]) -> Result<Vec<ProviderModel>, String> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| "供应商模型目录格式无效。".to_string())?;
    let entries = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.as_array())
        .ok_or_else(|| "供应商模型目录格式无效。".to_string())?;
    let mut seen = HashSet::new();
    let mut models = Vec::new();
    for entry in entries {
        let Some(id) = ["id", "slug", "model", "name"]
            .iter()
            .find_map(|field| entry.get(*field).and_then(Value::as_str))
        else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() || id.len() > 200 || !seen.insert(id.to_string()) {
            continue;
        }
        let name = ["display_name", "displayName", "name"]
            .iter()
            .find_map(|field| entry.get(*field).and_then(Value::as_str))
            .map(str::trim)
            .filter(|name| !name.is_empty() && name.len() <= 200)
            .unwrap_or(id);
        models.push(ProviderModel {
            id: id.into(),
            name: name.into(),
        });
    }
    models.sort_by(|left, right| left.id.cmp(&right.id));
    models.truncate(MAX_PROVIDER_MODELS);
    if models.is_empty() {
        return Err("供应商没有返回可用模型。".into());
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::config::ProviderKind;
    use axum::http::HeaderMap;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::json;
    use std::net::Ipv4Addr;

    fn provider(base_url: String, protocol: Protocol) -> Provider {
        Provider {
            id: "fixture".into(),
            name: "Fixture".into(),
            kind: ProviderKind::ApiKey,
            protocol,
            base_url,
            credential_ref: "provider/fixture".into(),
            auth: crate::gateway::config::ProviderAuth::Auto,
            endpoints: crate::gateway::config::ProviderEndpoints::default(),
            models: Vec::new(),
        }
    }

    #[test]
    fn openai_and_anthropic_catalogs_are_parsed_and_deduplicated() {
        let models = parse_models(
            br#"{"data":[{"id":"gpt-b","display_name":"GPT B"},{"id":"gpt-a"},{"id":"gpt-a"}]}"#,
        )
        .unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-a");
        assert_eq!(models[1].name, "GPT B");

        let models = parse_models(
            br#"{"data":[{"id":"claude-a","display_name":"Claude A"},{"slug":"claude-b"}]}"#,
        )
        .unwrap();
        assert_eq!(models[1].id, "claude-b");
    }

    #[tokio::test]
    async fn fetch_uses_the_protocol_auth_header() {
        async fn openai(headers: HeaderMap) -> Json<Value> {
            assert_eq!(headers[header::AUTHORIZATION], "Bearer test-key");
            Json(json!({"data":[{"id":"m1"}]}))
        }
        async fn anthropic(headers: HeaderMap) -> Json<Value> {
            assert_eq!(headers["x-api-key"], "test-key");
            assert_eq!(headers["anthropic-version"], "2023-06-01");
            Json(json!({"data":[{"id":"m1","display_name":"M1"}]}))
        }
        let openai_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let openai_address = openai_listener.local_addr().unwrap();
        let openai_task = tokio::spawn(async move {
            axum::serve(
                openai_listener,
                Router::new().route("/v1/models", get(openai)),
            )
            .await
            .unwrap();
        });
        let anthropic_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let anthropic_address = anthropic_listener.local_addr().unwrap();
        let anthropic_task = tokio::spawn(async move {
            axum::serve(
                anthropic_listener,
                Router::new().route("/v1/models", get(anthropic)),
            )
            .await
            .unwrap();
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(
            fetch(
                &client,
                &provider(format!("http://{openai_address}/v1"), Protocol::Responses),
                "test-key",
            )
            .await
            .unwrap()[0]
                .id,
            "m1"
        );
        assert_eq!(
            fetch(
                &client,
                &provider(format!("http://{anthropic_address}/v1"), Protocol::Messages),
                "test-key",
            )
            .await
            .unwrap()[0]
                .name,
            "M1"
        );
        openai_task.abort();
        anthropic_task.abort();
    }
}
