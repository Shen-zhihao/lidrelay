use super::{Change, managed_script, quote_shell};
use std::path::Path;

pub fn preview(
    directory: &Path,
    root_url: &str,
    model: &str,
    remove: bool,
) -> Result<Change, String> {
    let path = directory.join("relaynest-claude.sh");
    let root_url = quote_shell(root_url);
    let alias = quote_shell(model);
    let script = format!(
        concat!(
            "#!/bin/sh\n",
            ": \"${{RELAYNEST_GATEWAY_TOKEN:?Set RELAYNEST_GATEWAY_TOKEN first}}\"\n",
            "unset ANTHROPIC_API_KEY ANTHROPIC_CUSTOM_HEADERS\n",
            "export ANTHROPIC_BASE_URL={} ANTHROPIC_AUTH_TOKEN=\"$RELAYNEST_GATEWAY_TOKEN\"\n",
            "export ANTHROPIC_MODEL={1} ANTHROPIC_DEFAULT_OPUS_MODEL={1} ANTHROPIC_DEFAULT_SONNET_MODEL={1} ANTHROPIC_DEFAULT_HAIKU_MODEL={1} ANTHROPIC_DEFAULT_FABLE_MODEL={1}\n",
            "export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1\n",
            "exec claude \"$@\"\n",
        ),
        root_url, alias
    );
    managed_script(
        path,
        &script,
        vec![
            format!("ANTHROPIC_BASE_URL = {root_url}"),
            format!("ANTHROPIC_MODEL = {model}"),
            "从终端读取本机令牌".into(),
        ],
        remove,
    )
}
