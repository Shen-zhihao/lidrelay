use super::{Change, managed_script, quote_shell};
use serde_json::json;
use std::path::Path;

pub fn preview(
    directory: &Path,
    base_url: &str,
    models: &[String],
    selected: &str,
    remove: bool,
) -> Result<Change, String> {
    let path = directory.join("relaynest-opencode.sh");
    // OpenCode 1.x reads OPENCODE_CONFIG_CONTENT after its file layers.
    let settings = json!({
        "provider":{"relaynest":{
            "npm":"@ai-sdk/openai-compatible","name":"RelayNest",
            "options":{"baseURL":base_url,"apiKey":"{env:RELAYNEST_GATEWAY_TOKEN}"},
            "models": models.iter().map(|alias| (alias.clone(), json!({"name":alias}))).collect::<serde_json::Map<_,_>>(),
        }},
        "model":format!("relaynest/{selected}"),
        "small_model":format!("relaynest/{selected}"),
        "share":"disabled",
        "autoupdate":false,
    });
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            ": \"${{RELAYNEST_GATEWAY_TOKEN:?Set RELAYNEST_GATEWAY_TOKEN first}}\"\n",
            "export OPENCODE_CONFIG_CONTENT={}\n",
            "exec opencode \"$@\"\n",
        ),
        quote_shell(&settings.to_string())
    );
    managed_script(
        path,
        &script,
        vec![
            format!("provider.relaynest · {base_url}"),
            format!("model = relaynest/{selected}"),
            format!("写入 {} 个模型别名", models.len()),
            "从终端读取本机令牌".into(),
        ],
        remove,
    )
}
