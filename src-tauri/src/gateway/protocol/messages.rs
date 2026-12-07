use super::{
    INVALID, UNSUPPORTED, copy_fields, string, text, text_item, tool_call, tool_definition,
};
use serde_json::{Map, Value, json};

pub fn request(body: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
    let mut result = copy_fields(
        body,
        &["model", "stream", "temperature", "top_p"],
        &[
            "messages",
            "max_tokens",
            "system",
            "tools",
            "tool_choice",
            "metadata",
            "cache_control",
            "thinking",
            "output_config",
        ],
    )?;
    if body
        .get("thinking")
        .is_some_and(|value| !value.is_null() && value["type"] != "disabled")
        || body.get("output_config").is_some_and(|value| {
            !value.is_null() && value.as_object().is_none_or(|config| !config.is_empty())
        })
    {
        return Err("跨协议转换不支持保留思考或结构化输出，请选择原生 Messages 上游。");
    }
    if let Some(system) = body.get("system").filter(|system| !system.is_null()) {
        result.insert("instructions".into(), Value::String(text(system)?));
    }
    let mut input = Vec::new();
    for message in body
        .get("messages")
        .and_then(Value::as_array)
        .ok_or(INVALID)?
    {
        let role = string(&message["role"])?;
        if !matches!(role, "user" | "assistant" | "system") {
            return Err(UNSUPPORTED);
        }
        let role = if role == "system" { "developer" } else { role };
        if let Some(content) = message["content"].as_str() {
            input.push(text_item(role, content));
            continue;
        }
        let mut pending_text = Vec::new();
        let content = message["content"].as_array().ok_or(INVALID)?;
        for block in content {
            if block["type"] == "text" {
                pending_text.push(string(&block["text"])?);
                continue;
            }
            if !pending_text.is_empty() {
                input.push(text_item(role, &pending_text.join("\n")));
                pending_text.clear();
            }
            match block["type"].as_str() {
                Some("tool_use") if role == "assistant" && block["input"].is_object() => input
                    .push(tool_call(
                        string(&block["id"])?,
                        string(&block["name"])?,
                        &block["input"].to_string(),
                    )),
                Some("tool_result") if role == "user" => {
                    let output = if block["content"].is_null() {
                        String::new()
                    } else {
                        text(&block["content"])?
                    };
                    let output = if block["is_error"] == true {
                        json!({"is_error":true,"content":output}).to_string()
                    } else {
                        output
                    };
                    input.push(json!({"type":"function_call_output","call_id":string(&block["tool_use_id"])?,"output":output}));
                }
                _ => return Err(UNSUPPORTED),
            }
        }
        if !pending_text.is_empty() {
            input.push(text_item(role, &pending_text.join("\n")));
        }
    }
    result.insert("input".into(), json!(input));
    if let Some(limit) = body.get("max_tokens") {
        result.insert("max_output_tokens".into(), limit.clone());
    }
    if let Some(tools) = body.get("tools").filter(|tools| !tools.is_null()) {
        let tools = tools
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .map(|tool| {
                if tool.get("type").is_some_and(|kind| kind != "custom")
                    || tool.get("allowed_callers").is_some()
                {
                    return Err(UNSUPPORTED);
                }
                tool_definition(tool, "input_schema")
            })
            .collect::<Result<Vec<_>, _>>()?;
        result.insert("tools".into(), json!(tools));
    }
    if let Some(choice) = body.get("tool_choice").filter(|value| !value.is_null()) {
        let converted = match choice["type"].as_str() {
            Some("auto" | "none") => choice["type"].clone(),
            Some("any") => json!("required"),
            Some("tool") => json!({"type":"function","name":string(&choice["name"])?}),
            _ => return Err(UNSUPPORTED),
        };
        result.insert("tool_choice".into(), converted);
        if let Some(disabled) = choice["disable_parallel_tool_use"].as_bool() {
            result.insert("parallel_tool_calls".into(), json!(!disabled));
        }
    }
    Ok(result)
}

pub fn usage(input: Option<u64>, output: Option<u64>) -> Value {
    let mut usage = Map::new();
    if let Some(tokens) = input {
        usage.insert("input_tokens".into(), json!(tokens));
    }
    if let Some(tokens) = output {
        usage.insert("output_tokens".into(), json!(tokens));
    }
    Value::Object(usage)
}
