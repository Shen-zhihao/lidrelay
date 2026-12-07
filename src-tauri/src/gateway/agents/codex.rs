use super::{Change, Preview, read_optional};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::path::Path;
use toml_edit::{DocumentMut, value};

const PROFILE: &str = "relaynest.config.toml";
const OWNER: &str = "# RelayNest managed profile. SHA-256 ";
const ENV_KEY: &str = "RELAYNEST_GATEWAY_TOKEN";

pub fn preview_profile(home: &Path, base_url: &str, model: &str) -> Result<Change, String> {
    if let Some(bytes) = read_optional(&home.join("config.toml"))? {
        let config = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .ok_or_else(|| "Codex 配置格式无效，请先修正 config.toml。".to_string())?;
        if config
            .get("profiles")
            .and_then(|profiles| profiles.get("relaynest"))
            .is_some()
            || config.get("profile").and_then(toml_edit::Item::as_str) == Some("relaynest")
        {
            return Err("Codex 主配置中仍有旧版配置档。请先迁移到独立配置档。".into());
        }
    }
    let path = home.join(PROFILE);
    let expected = read_owned(&path)?;
    let mut document = DocumentMut::new();
    document["model"] = value(model);
    document["model_provider"] = value("relaynest");
    let provider = &mut document["model_providers"]["relaynest"];
    provider["name"] = value("RelayNest");
    provider["base_url"] = value(base_url);
    provider["wire_api"] = value("responses");
    provider["supports_websockets"] = value(false);
    provider["requires_openai_auth"] = value(false);
    provider["env_key"] = value(ENV_KEY);
    provider["request_max_retries"] = value(0);
    provider["stream_max_retries"] = value(0);
    provider["capabilities"]["remote_compaction"] = value("unsupported");
    let contents = document.to_string();
    let replacement = format!("{OWNER}{}\n{contents}", fingerprint(&contents));
    Ok(Change {
        preview: Preview {
            path,
            fields: vec![
                format!("model = {model}"),
                "model_provider = relaynest".into(),
                format!("model_providers.relaynest · {base_url}"),
                format!("env_key = {ENV_KEY}"),
            ],
            remove: false,
        },
        expected,
        replacement: Some(replacement.into_bytes()),
    })
}

pub fn preview_profile_removal(home: &Path) -> Result<Change, String> {
    let path = home.join(PROFILE);
    let expected = read_owned(&path)?;
    if expected.is_none() {
        return Err("当前没有续流安装的 Codex CLI 配置档。".into());
    }
    Ok(Change {
        preview: Preview {
            path,
            fields: vec!["移除续流生成的 relaynest 配置档".into()],
            remove: true,
        },
        expected,
        replacement: None,
    })
}

fn read_owned(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let bytes = read_optional(path)?;
    if let Some(bytes) = &bytes {
        let original = std::str::from_utf8(bytes).ok().and_then(|text| {
            let (marker, contents) = text.split_once('\n')?;
            Some((marker.strip_prefix(OWNER)?, contents))
        });
        if original.is_none_or(|(hash, body)| hash != fingerprint(body)) {
            return Err("该 Codex 配置档已存在或已被修改。请先备份并移动原文件。".into());
        }
    }
    Ok(bytes)
}

fn fingerprint(contents: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(contents.as_bytes()))
}

const DESKTOP_RECEIPT: &str = "# RelayNest desktop settings ";

#[derive(serde::Deserialize, serde::Serialize)]
struct DesktopReceipt {
    previous_model: Option<String>,
    previous_provider: Option<String>,
    written_model: String,
    base_url: String,
    created_root: bool,
    created_providers: bool,
}

pub fn preview_desktop(home: &Path, base_url: &str, model: &str) -> Result<Change, String> {
    let path = home.join("config.toml");
    let expected = read_optional(&path)?;
    let mut document = parse_desktop(expected.as_deref())?;
    let (previous, trailing) = desktop_receipt(&document)?;
    let mut receipt = if let Some(receipt) = previous {
        if desktop_conflicts(&document, &receipt)
            .into_iter()
            .any(|changed| changed)
        {
            return Err("Codex 共享配置已变化，请先预览撤销续流的配置。".into());
        }
        receipt
    } else {
        if document
            .get("model_providers")
            .and_then(|item| item.get("relaynest"))
            .is_some()
        {
            return Err("Codex 已存在同名供应商。请移动原配置后重试。".into());
        }
        DesktopReceipt {
            previous_model: scalar(&document, "model")?,
            previous_provider: scalar(&document, "model_provider")?,
            written_model: String::new(),
            base_url: String::new(),
            created_root: expected.is_none(),
            created_providers: !document.contains_key("model_providers"),
        }
    };
    receipt.written_model = model.into();
    receipt.base_url = base_url.into();
    set_scalar(&mut document, "model", model);
    set_scalar(&mut document, "model_provider", "relaynest");
    let providers = document
        .entry("model_providers")
        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
    providers
        .as_table_like_mut()
        .ok_or_else(|| "Codex 共享配置格式无效。".to_string())?
        .insert("relaynest", desktop_provider(base_url));
    let record =
        serde_json::to_vec(&receipt).map_err(|_| "无法记录 Codex 共享配置。".to_string())?;
    document.set_trailing(format!(
        "{trailing}\n{DESKTOP_RECEIPT}{}\n",
        URL_SAFE_NO_PAD.encode(record)
    ));
    Ok(Change {
        preview: Preview {
            path,
            fields: vec![
                format!("model = {model}"),
                "model_provider = relaynest".into(),
                format!("model_providers.relaynest · {base_url}"),
                "通过 macOS 钥匙串读取本机令牌".into(),
            ],
            remove: false,
        },
        expected,
        replacement: Some(document.to_string().into_bytes()),
    })
}

pub fn preview_desktop_removal(home: &Path) -> Result<Change, String> {
    let path = home.join("config.toml");
    let expected = read_optional(&path)?;
    let mut document = parse_desktop(expected.as_deref())?;
    let (record, trailing) = desktop_receipt(&document)?;
    let receipt = record.ok_or_else(|| "续流尚未写入 Codex 共享配置。".to_string())?;
    let [model_changed, provider_changed, table_changed] = desktop_conflicts(&document, &receipt);
    let mut fields = Vec::new();
    for (field, changed, previous) in [
        ("model", model_changed, receipt.previous_model),
        (
            "model_provider",
            provider_changed,
            receipt.previous_provider,
        ),
    ] {
        if changed {
            fields.push(format!("保留外部修改的 {field}"));
        } else {
            if let Some(previous) = previous {
                set_scalar(&mut document, field, &previous);
            } else {
                document.remove(field);
            }
            fields.push(format!("恢复 {field} 的原值"));
        }
    }
    if table_changed {
        fields.push("保留外部修改的 model_providers.relaynest".into());
    } else if let Some(providers) = document
        .get_mut("model_providers")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        providers.remove("relaynest");
        if providers.is_empty() && receipt.created_providers {
            document.remove("model_providers");
        }
        fields.push("移除 model_providers.relaynest".into());
    }
    document.set_trailing(trailing);
    let contents = document.to_string();
    let replacement = if receipt.created_root && contents.trim().is_empty() {
        None
    } else {
        Some(contents.into_bytes())
    };
    Ok(Change {
        preview: Preview {
            path,
            fields,
            remove: true,
        },
        expected,
        replacement,
    })
}

fn parse_desktop(contents: Option<&[u8]>) -> Result<DocumentMut, String> {
    std::str::from_utf8(contents.unwrap_or_default())
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|document: &DocumentMut| {
            document
                .get("model_providers")
                .is_none_or(|item| item.is_table_like())
        })
        .ok_or_else(|| "Codex 共享配置格式无效，请检查 config.toml。".into())
}

fn set_scalar(document: &mut DocumentMut, key: &str, next: &str) {
    let mut replacement = toml_edit::Value::from(next);
    if let Some(original) = document.get(key).and_then(toml_edit::Item::as_value) {
        *replacement.decor_mut() = original.decor().clone();
    }
    document[key] = toml_edit::Item::Value(replacement);
}

fn scalar(document: &DocumentMut, key: &str) -> Result<Option<String>, String> {
    document
        .get(key)
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "Codex 共享配置字段格式无效。".to_string())
        })
        .transpose()
}

fn desktop_receipt(document: &DocumentMut) -> Result<(Option<DesktopReceipt>, String), String> {
    let mut receipt = None;
    let mut rest = String::new();
    for line in document
        .trailing()
        .as_str()
        .unwrap_or_default()
        .split_inclusive('\n')
    {
        if let Some(encoded) = line.trim_end().strip_prefix(DESKTOP_RECEIPT) {
            if receipt.is_some() {
                return Err("Codex 共享配置的恢复记录重复。".into());
            }
            let value = URL_SAFE_NO_PAD
                .decode(encoded)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or_else(|| "Codex 共享配置的恢复记录无效。".to_string())?;
            receipt = Some(value);
        } else {
            rest.push_str(line);
        }
    }
    Ok((receipt, rest))
}

fn desktop_conflicts(document: &DocumentMut, receipt: &DesktopReceipt) -> [bool; 3] {
    let provider = document
        .get("model_providers")
        .and_then(|item| item.get("relaynest"));
    let expected = desktop_provider(&receipt.base_url);
    [
        document.get("model").and_then(toml_edit::Item::as_str)
            != Some(receipt.written_model.as_str()),
        document
            .get("model_provider")
            .and_then(toml_edit::Item::as_str)
            != Some("relaynest"),
        provider.map(provider_fields) != Some(provider_fields(&expected)),
    ]
}

fn provider_fields(item: &toml_edit::Item) -> Vec<(String, String)> {
    let Some(table) = item.as_table_like() else {
        return Vec::new();
    };
    let mut fields = table
        .iter()
        .flat_map(|(key, value)| {
            if value.is_table_like() {
                provider_fields(value)
                    .into_iter()
                    .map(|(child, value)| (format!("{key}.{child}"), value))
                    .collect::<Vec<_>>()
            } else {
                vec![(key.into(), value.to_string().trim().into())]
            }
        })
        .collect::<Vec<_>>();
    fields.sort();
    fields
}

fn desktop_provider(base_url: &str) -> toml_edit::Item {
    let mut provider = toml_edit::Item::Table(toml_edit::Table::new());
    provider["name"] = value("RelayNest");
    provider["base_url"] = value(base_url);
    provider["wire_api"] = value("responses");
    provider["supports_websockets"] = value(false);
    provider["request_max_retries"] = value(0);
    provider["stream_max_retries"] = value(0);
    provider["capabilities"]["remote_compaction"] = value("unsupported");
    provider["auth"]["command"] = value("/usr/bin/security");
    let args: toml_edit::Array = [
        "find-generic-password",
        "-s",
        crate::gateway::credentials::KEYRING_SERVICE,
        "-a",
        crate::gateway::LOCAL_TOKEN_REF,
        "-w",
    ]
    .into_iter()
    .collect();
    provider["auth"]["args"] = value(args);
    provider
}
