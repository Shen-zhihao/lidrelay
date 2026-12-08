mod chat;
mod messages;
mod stream;
#[cfg(test)]
mod tests;
mod whole;

use super::config::Protocol;
use serde_json::{Map, Value, json};
pub use stream::Bridge;
pub use whole::whole_stream;

const INVALID: &str = "请求中的消息或工具格式无效。";
const UNSUPPORTED: &str = "此协议对暂不支持请求中的字段或内容类型，请使用原生协议。";
const INVALID_RESPONSE: &str = "上游响应无法转换为客户端协议。";

pub fn supports(client: Protocol, upstream: Protocol) -> bool {
    client == upstream || upstream == Protocol::Responses
}

pub fn outbound(
    client: Protocol,
    upstream: Protocol,
    body: &Map<String, Value>,
) -> Result<Map<String, Value>, &'static str> {
    match (client, upstream) {
        (client, upstream) if client == upstream => Ok(body.clone()),
        (Protocol::ChatCompletions, Protocol::Responses) => chat::request(body),
        (Protocol::Messages, Protocol::Responses) => messages::request(body),
        _ => Err("所选上游不支持此客户端协议。"),
    }
}

fn copy_fields(
    body: &Map<String, Value>,
    copy: &[&str],
    mapped: &[&str],
) -> Result<Map<String, Value>, &'static str> {
    if body.iter().any(|(field, value)| {
        !copy.contains(&field.as_str()) && !mapped.contains(&field.as_str()) && !value.is_null()
    }) {
        return Err(UNSUPPORTED);
    }
    Ok(body
        .iter()
        .filter(|(key, value)| copy.contains(&key.as_str()) && !value.is_null())
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect())
}

fn string(value: &Value) -> Result<&str, &'static str> {
    value.as_str().ok_or(INVALID)
}

fn text(content: &Value) -> Result<String, &'static str> {
    if let Some(text) = content.as_str() {
        return Ok(text.into());
    }
    let parts = content
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .map(|part| {
            if part["type"] != "text" {
                return Err(UNSUPPORTED);
            }
            string(&part["text"])
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(parts.join("\n"))
}

fn text_item(role: &str, text: &str) -> Value {
    json!({"type":"message","role":role,"content":[{"type":if role == "assistant" {"output_text"} else {"input_text"},"text":text}]})
}

fn tool_call(id: &str, name: &str, arguments: &str) -> Value {
    json!({"type":"function_call","call_id":id,"name":name,"arguments":arguments})
}

fn tool_definition(tool: &Value, schema_field: &str) -> Result<Value, &'static str> {
    let mut definition = json!({"type":"function","name":string(&tool["name"])?});
    if let Some(description) = tool["description"].as_str() {
        definition["description"] = json!(description);
    }
    if let Some(schema) = tool[schema_field].as_object() {
        definition["parameters"] = json!(schema);
    }
    if let Some(strict) = tool["strict"].as_bool() {
        definition["strict"] = json!(strict);
    }
    Ok(definition)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TokenUsage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    pub reasoning: Option<u64>,
}

impl TokenUsage {
    /// Later events in a stream may repeat totals or add a field the first
    /// event did not carry. Known values win; unknown values never erase
    /// what was already reported.
    pub fn merge(self, next: Self) -> Self {
        Self {
            input: next.input.or(self.input),
            output: next.output.or(self.output),
            cache_read: next.cache_read.or(self.cache_read),
            cache_write: next.cache_write.or(self.cache_write),
            reasoning: next.reasoning.or(self.reasoning),
        }
    }
}

pub fn tokens(protocol: Protocol, usage: &Value) -> TokenUsage {
    let (input, output) = if protocol == Protocol::ChatCompletions {
        ("prompt_tokens", "completion_tokens")
    } else {
        ("input_tokens", "output_tokens")
    };
    let cache_read = match protocol {
        Protocol::ChatCompletions => usage
            .pointer("/prompt_tokens_details/cached_tokens")
            .or_else(|| usage.get("cached_tokens"))
            .or_else(|| usage.get("cache_read_input_tokens")),
        Protocol::Messages => usage.get("cache_read_input_tokens"),
        Protocol::Responses => usage
            .pointer("/input_tokens_details/cached_tokens")
            .or_else(|| usage.get("cached_tokens"))
            .or_else(|| usage.get("cache_read_input_tokens")),
    }
    .and_then(Value::as_u64);
    let cache_write = match protocol {
        Protocol::ChatCompletions => usage
            .pointer("/prompt_tokens_details/cache_write_tokens")
            .or_else(|| usage.get("cache_write_input_tokens"))
            .or_else(|| usage.get("cache_creation_input_tokens")),
        Protocol::Messages => usage.get("cache_creation_input_tokens"),
        Protocol::Responses => usage
            .pointer("/input_tokens_details/cache_write_tokens")
            .or_else(|| usage.get("cache_write_input_tokens"))
            .or_else(|| usage.get("cache_creation_input_tokens")),
    }
    .and_then(Value::as_u64);
    let reasoning = match protocol {
        Protocol::ChatCompletions => usage
            .pointer("/completion_tokens_details/reasoning_tokens")
            .or_else(|| usage.get("reasoning_tokens"))
            .or_else(|| usage.pointer("/output_tokens_details/reasoning_tokens")),
        Protocol::Messages => usage.pointer("/output_tokens_details/thinking_tokens"),
        Protocol::Responses => usage
            .pointer("/output_tokens_details/reasoning_tokens")
            .or_else(|| usage.get("reasoning_tokens")),
    }
    .and_then(Value::as_u64);
    TokenUsage {
        input: usage[input].as_u64(),
        output: usage[output].as_u64(),
        cache_read,
        cache_write,
        reasoning,
    }
}

fn finish_reason(
    protocol: Protocol,
    response: &Value,
    has_tools: bool,
) -> Result<&'static str, &'static str> {
    let status = response["status"].as_str();
    let mode = match status {
        Some("completed") => {
            if has_tools {
                "tool"
            } else {
                "done"
            }
        }
        Some("incomplete") => match response["incomplete_details"]["reason"].as_str() {
            Some("max_output_tokens") => "length",
            Some("content_filter") => "refusal",
            _ => return Err(INVALID_RESPONSE),
        },
        _ => return Err(INVALID_RESPONSE),
    };
    Ok(match (protocol, mode) {
        (Protocol::ChatCompletions, "tool") => "tool_calls",
        (Protocol::ChatCompletions, "length") => "length",
        (Protocol::ChatCompletions, "refusal") => "content_filter",
        (Protocol::ChatCompletions, _) => "stop",
        (Protocol::Messages, "tool") => "tool_use",
        (Protocol::Messages, "length") => "max_tokens",
        (Protocol::Messages, "refusal") => "refusal",
        _ => "end_turn",
    })
}

pub fn response_json(
    client: Protocol,
    alias: &str,
    response: &Value,
) -> Result<Value, &'static str> {
    let id = response["id"].as_str().ok_or(INVALID_RESPONSE)?;
    let mut message_text = String::new();
    let mut tool_calls = Vec::new();
    let mut blocks = Vec::new();
    let mut refusal = None;
    for item in response["output"].as_array().ok_or(INVALID_RESPONSE)? {
        match item["type"].as_str() {
            Some("message") => {
                for part in item["content"].as_array().ok_or(INVALID_RESPONSE)? {
                    match part["type"].as_str() {
                        Some("output_text") => {
                            let text = part["text"].as_str().ok_or(INVALID_RESPONSE)?;
                            message_text.push_str(text);
                            blocks.push(json!({"type":"text","text":text}));
                        }
                        Some("refusal") => {
                            let text = part["refusal"].as_str().ok_or(INVALID_RESPONSE)?;
                            refusal = Some(text);
                            blocks.push(json!({"type":"text","text":text}));
                        }
                        _ => return Err(INVALID_RESPONSE),
                    }
                }
            }
            Some("function_call") => {
                let id = item["call_id"].as_str().ok_or(INVALID_RESPONSE)?;
                let name = item["name"].as_str().ok_or(INVALID_RESPONSE)?;
                let args = item["arguments"].as_str().ok_or(INVALID_RESPONSE)?;
                tool_calls.push(
                    json!({"id":id,"type":"function","function":{"name":name,"arguments":args}}),
                );
                if client == Protocol::Messages {
                    let args: Map<String, Value> =
                        serde_json::from_str(args).map_err(|_| INVALID_RESPONSE)?;
                    blocks.push(json!({"type":"tool_use","id":id,"name":name,"input":args}));
                }
            }
            Some("reasoning") => {}
            _ => return Err(INVALID_RESPONSE),
        }
    }
    if refusal.is_some() && !tool_calls.is_empty() {
        return Err(INVALID_RESPONSE);
    }
    let mut reason = finish_reason(client, response, !tool_calls.is_empty())?;
    let counts = tokens(Protocol::Responses, &response["usage"]);
    let (input, output) = (counts.input, counts.output);
    Ok(match client {
        Protocol::ChatCompletions => {
            let mut message = json!({"role":"assistant","content":message_text});
            if !tool_calls.is_empty() {
                if message_text.is_empty() {
                    message["content"] = Value::Null;
                }
                message["tool_calls"] = json!(tool_calls);
            }
            if let Some(refusal) = refusal {
                message["refusal"] = json!(refusal);
                reason = "content_filter";
            }
            json!({"id":id,"object":"chat.completion","created":response["created_at"].as_u64().unwrap_or_default(),"model":alias,
                "choices":[{"index":0,"message":message,"finish_reason":reason}],"usage":chat::usage(input,output)})
        }
        Protocol::Messages => {
            if refusal.is_some() {
                reason = "refusal";
            }
            json!({"id":id,"type":"message","role":"assistant","model":alias,"content":blocks,
                "stop_reason":reason,"stop_sequence":null,"usage":messages::usage(input,output)})
        }
        Protocol::Responses => response.clone(),
    })
}
