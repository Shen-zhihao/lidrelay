use super::{
    INVALID, UNSUPPORTED, copy_fields, string, text, text_item, tool_call, tool_definition,
};
use serde_json::{Map, Value, json};

pub fn request(body: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
    let mut result = copy_fields(
        body,
        &[
            "model",
            "stream",
            "temperature",
            "top_p",
            "parallel_tool_calls",
            "store",
        ],
        &[
            "messages",
            "max_tokens",
            "max_completion_tokens",
            "tools",
            "tool_choice",
            "stream_options",
            "n",
            "reasoning_effort",
        ],
    )?;
    if body
        .get("n")
        .is_some_and(|count| !count.is_null() && count.as_u64() != Some(1))
    {
        return Err(UNSUPPORTED);
    }
    let mut input = Vec::new();
    for message in body
        .get("messages")
        .and_then(Value::as_array)
        .ok_or(INVALID)?
    {
        let role = string(&message["role"])?;
        match role {
            "system" | "developer" | "user" | "assistant" => {
                if !message["content"].is_null() {
                    input.push(text_item(if role == "system" { "developer" } else { role }, &text(&message["content"])?));
                }
                if let Some(calls) = message.get("tool_calls").filter(|value| !value.is_null()) {
                    if role != "assistant" { return Err(INVALID); }
                    for call in calls.as_array().ok_or(INVALID)? {
                        if call["type"] != "function" { return Err(UNSUPPORTED); }
                        input.push(tool_call(string(&call["id"])?, string(&call["function"]["name"])?, string(&call["function"]["arguments"])?));
                    }
                }
            }
            "tool" => input.push(json!({"type":"function_call_output","call_id":string(&message["tool_call_id"])?,"output":text(&message["content"])?})),
            _ => return Err(UNSUPPORTED),
        }
    }
    result.insert("input".into(), json!(input));
    if let Some(limit) = body
        .get("max_completion_tokens")
        .or_else(|| body.get("max_tokens"))
        .filter(|value| !value.is_null())
    {
        result.insert("max_output_tokens".into(), limit.clone());
    }
    if let Some(effort) = body
        .get("reasoning_effort")
        .filter(|value| !value.is_null())
    {
        result.insert("reasoning".into(), json!({"effort":string(effort)?}));
    }
    if let Some(tools) = body.get("tools").filter(|value| !value.is_null()) {
        let tools = tools
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .map(|tool| {
                if tool["type"] != "function" {
                    return Err(UNSUPPORTED);
                }
                tool_definition(&tool["function"], "parameters")
            })
            .collect::<Result<Vec<_>, _>>()?;
        result.insert("tools".into(), json!(tools));
    }
    if let Some(choice) = body.get("tool_choice").filter(|value| !value.is_null()) {
        let converted = match choice.as_str() {
            Some("auto" | "none" | "required") => choice.clone(),
            _ if choice["type"] == "function" => {
                json!({"type":"function","name":string(&choice["function"]["name"])?})
            }
            _ => return Err(UNSUPPORTED),
        };
        result.insert("tool_choice".into(), converted);
    }
    Ok(result)
}

pub fn usage(input: Option<u64>, output: Option<u64>) -> Value {
    match (input, output) {
        (Some(input), Some(output)) => {
            json!({"prompt_tokens": input, "completion_tokens": output, "total_tokens": input.saturating_add(output)})
        }
        _ => Value::Null,
    }
}
