use super::super::config::Protocol;
use serde_json::{Map, Value, json};

/// Turns a complete response in the client's protocol into that protocol's
/// SSE events. Upstreams occasionally ignore `stream: true` and answer with
/// one JSON body; a client that asked for a stream cannot read that.
pub fn whole_stream(
    protocol: Protocol,
    alias: &str,
    value: &Value,
    include_usage: bool,
) -> Option<String> {
    match protocol {
        Protocol::ChatCompletions => chat_stream(value, alias, include_usage),
        Protocol::Messages => messages_stream(value, alias),
        Protocol::Responses => responses_stream(value),
    }
}

fn chat_stream(value: &Value, alias: &str, include_usage: bool) -> Option<String> {
    let choice = value["choices"].as_array()?.first()?;
    let message = choice["message"].as_object()?;
    let mut delta = message.clone();
    if !delta.contains_key("role") {
        delta.insert("role".into(), json!("assistant"));
    }
    if let Some(calls) = delta.get_mut("tool_calls").and_then(Value::as_array_mut) {
        for (index, call) in calls.iter_mut().enumerate() {
            if call.get("index").is_none() {
                call["index"] = json!(index);
            }
        }
    }
    let id = value["id"].as_str().unwrap_or("chatcmpl-relaynest");
    let created = value["created"].as_u64().unwrap_or_default();
    let model = value["model"].as_str().unwrap_or(alias);
    let first = json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": null}],
    });
    let mut last = json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "delta": {}, "finish_reason": choice["finish_reason"].clone()}],
    });
    if include_usage {
        last["usage"] = value["usage"].clone();
    }
    Some(format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"))
}

fn messages_stream(value: &Value, alias: &str) -> Option<String> {
    let content = value["content"].as_array()?;
    let id = value["id"].as_str()?;
    let model = value["model"].as_str().unwrap_or(alias);
    let usage = &value["usage"];
    let mut frames = message_event(
        "message_start",
        json!({
            "message": {
                "id": id,
                "type": "message",
                "role": "assistant",
                "model": model,
                "content": [],
                "stop_reason": null,
                "stop_sequence": null,
                "usage": {
                    "input_tokens": usage["input_tokens"].clone(),
                    "output_tokens": 0,
                },
            },
        }),
    );
    for (index, block) in content.iter().enumerate() {
        let (start, delta) = match block["type"].as_str() {
            Some("text") => (
                json!({"type": "text", "text": ""}),
                block["text"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(|text| json!({"type": "text_delta", "text": text})),
            ),
            Some("thinking") => (
                json!({"type": "thinking", "thinking": ""}),
                block["thinking"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(|text| json!({"type": "thinking_delta", "thinking": text})),
            ),
            Some("tool_use") => {
                let input = block["input"].as_object().cloned().unwrap_or_default();
                (
                    json!({
                        "type": "tool_use",
                        "id": block["id"].clone(),
                        "name": block["name"].clone(),
                        "input": {},
                    }),
                    Some(json!({
                        "type": "input_json_delta",
                        "partial_json": Value::Object(input).to_string(),
                    })),
                )
            }
            _ => continue,
        };
        frames.push_str(&message_event(
            "content_block_start",
            json!({"index": index, "content_block": start}),
        ));
        if let Some(delta) = delta {
            frames.push_str(&message_event(
                "content_block_delta",
                json!({"index": index, "delta": delta}),
            ));
        }
        frames.push_str(&message_event(
            "content_block_stop",
            json!({"index": index}),
        ));
    }
    frames.push_str(&message_event(
        "message_delta",
        json!({
            "delta": {
                "stop_reason": value["stop_reason"].clone(),
                "stop_sequence": value["stop_sequence"].clone(),
            },
            "usage": {"output_tokens": usage["output_tokens"].clone()},
        }),
    ));
    frames.push_str(&message_event("message_stop", json!({})));
    Some(frames)
}

fn responses_stream(value: &Value) -> Option<String> {
    let output = value["output"].as_array()?;
    let mut frames = String::new();
    let mut sequence = 0_u64;
    let mut created = value.clone();
    let object = created.as_object_mut()?;
    object.insert("status".into(), json!("in_progress"));
    object.insert("output".into(), json!([]));
    for field in ["usage", "incomplete_details", "error", "completed_at"] {
        object.remove(field);
    }
    frames.push_str(&response_event(
        &mut sequence,
        "response.created",
        json!({"response": created.clone()}),
    ));
    frames.push_str(&response_event(
        &mut sequence,
        "response.in_progress",
        json!({"response": created}),
    ));
    for (output_index, item) in output.iter().enumerate() {
        match item["type"].as_str() {
            Some("message") => {
                let mut added = item.clone();
                added["status"] = json!("in_progress");
                added["content"] = json!([]);
                frames.push_str(&response_event(
                    &mut sequence,
                    "response.output_item.added",
                    json!({"output_index": output_index, "item": added}),
                ));
                for (content_index, part) in
                    item["content"].as_array().into_iter().flatten().enumerate()
                {
                    let event = match part["type"].as_str() {
                        Some("output_text") => "output_text",
                        Some("refusal") => "refusal",
                        _ => continue,
                    };
                    let text = part[if event == "output_text" {
                        "text"
                    } else {
                        "refusal"
                    }]
                    .as_str()
                    .unwrap_or_default();
                    let empty_part = if event == "output_text" {
                        json!({"type": "output_text", "text": "", "annotations": []})
                    } else {
                        json!({"type": "refusal", "refusal": ""})
                    };
                    frames.push_str(&response_event(
                        &mut sequence,
                        "response.content_part.added",
                        json!({
                            "item_id": item["id"],
                            "output_index": output_index,
                            "content_index": content_index,
                            "part": empty_part,
                        }),
                    ));
                    frames.push_str(&response_event(
                        &mut sequence,
                        &format!("response.{event}.delta"),
                        json!({
                            "item_id": item["id"],
                            "output_index": output_index,
                            "content_index": content_index,
                            "delta": text,
                        }),
                    ));
                    frames.push_str(&response_event(
                        &mut sequence,
                        &format!("response.{event}.done"),
                        if event == "output_text" {
                            json!({
                                "item_id": item["id"],
                                "output_index": output_index,
                                "content_index": content_index,
                                "text": text,
                            })
                        } else {
                            json!({
                                "item_id": item["id"],
                                "output_index": output_index,
                                "content_index": content_index,
                                "refusal": text,
                            })
                        },
                    ));
                    frames.push_str(&response_event(
                        &mut sequence,
                        "response.content_part.done",
                        json!({
                            "item_id": item["id"],
                            "output_index": output_index,
                            "content_index": content_index,
                            "part": part,
                        }),
                    ));
                }
            }
            Some("function_call") => {
                let mut added = item.clone();
                added["status"] = json!("in_progress");
                added["arguments"] = json!("");
                frames.push_str(&response_event(
                    &mut sequence,
                    "response.output_item.added",
                    json!({"output_index": output_index, "item": added}),
                ));
                let arguments = item["arguments"].as_str().unwrap_or_default();
                if !arguments.is_empty() {
                    frames.push_str(&response_event(
                        &mut sequence,
                        "response.function_call_arguments.delta",
                        json!({
                            "item_id": item["id"],
                            "output_index": output_index,
                            "delta": arguments,
                        }),
                    ));
                }
                frames.push_str(&response_event(
                    &mut sequence,
                    "response.function_call_arguments.done",
                    json!({
                        "item_id": item["id"],
                        "output_index": output_index,
                        "arguments": arguments,
                    }),
                ));
            }
            _ => {
                frames.push_str(&response_event(
                    &mut sequence,
                    "response.output_item.added",
                    json!({"output_index": output_index, "item": item}),
                ));
            }
        }
        frames.push_str(&response_event(
            &mut sequence,
            "response.output_item.done",
            json!({"output_index": output_index, "item": item}),
        ));
    }
    let terminal = match value["status"].as_str() {
        Some("incomplete") => "response.incomplete",
        Some("failed") => "response.failed",
        _ => "response.completed",
    };
    frames.push_str(&response_event(
        &mut sequence,
        terminal,
        json!({"response": value}),
    ));
    Some(frames)
}

fn message_event(event: &str, body: Value) -> String {
    let mut body: Map<String, Value> = body.as_object().cloned().unwrap_or_default();
    body.insert("type".into(), json!(event));
    format!("event: {event}\ndata: {}\n\n", Value::Object(body))
}

fn response_event(sequence: &mut u64, event: &str, body: Value) -> String {
    let mut body: Map<String, Value> = body.as_object().cloned().unwrap_or_default();
    body.insert("type".into(), json!(event));
    body.insert("sequence_number".into(), json!(*sequence));
    *sequence += 1;
    format!("event: {event}\ndata: {}\n\n", Value::Object(body))
}
