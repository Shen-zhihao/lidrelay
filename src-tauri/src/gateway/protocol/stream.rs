use super::{INVALID_RESPONSE, chat, finish_reason, messages, tokens};
use crate::gateway::config::Protocol;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

struct Block {
    index: usize,
    tool_index: Option<usize>,
    arguments: String,
    stopped: bool,
}

pub struct Bridge {
    protocol: Protocol,
    alias: String,
    include_usage: bool,
    message_id: String,
    created: u64,
    started: bool,
    has_refusal: bool,
    done: bool,
    blocks: BTreeMap<(u64, u64), Block>,
    tools: usize,
}

impl Bridge {
    pub fn new(protocol: Protocol, alias: String, include_usage: bool) -> Self {
        Self {
            protocol,
            alias,
            include_usage,
            message_id: String::new(),
            created: 0,
            started: false,
            has_refusal: false,
            done: false,
            blocks: BTreeMap::new(),
            tools: 0,
        }
    }

    pub fn event(&mut self, event: &Value) -> Result<String, &'static str> {
        if self.done {
            return Ok(String::new());
        }
        let event_type = event["type"].as_str().ok_or(INVALID_RESPONSE)?;
        let mut frames = String::new();
        let output_index = event["output_index"].as_u64().unwrap_or_default();
        let content_index = event["content_index"].as_u64().unwrap_or_default();
        match event_type {
            "response.created" => self.start(&event["response"], &mut frames)?,
            "response.output_text.delta" | "response.refusal.delta" => {
                let refusal = event_type == "response.refusal.delta";
                self.has_refusal |= refusal;
                let delta = event["delta"].as_str().ok_or(INVALID_RESPONSE)?;
                let key = (output_index, content_index);
                if self.protocol == Protocol::Messages {
                    self.require_start()?;
                    if !self.blocks.contains_key(&key) {
                        let index = self.blocks.len();
                        self.blocks.insert(
                            key,
                            Block {
                                index,
                                tool_index: None,
                                arguments: String::new(),
                                stopped: false,
                            },
                        );
                        frames.push_str(&message_frame(
                            "content_block_start",
                            json!({"index":index,"content_block":{"type":"text","text":""}}),
                        ));
                    }
                    let index = self.blocks[&key].index;
                    frames.push_str(&message_frame(
                        "content_block_delta",
                        json!({"index":index,"delta":{"type":"text_delta","text":delta}}),
                    ));
                } else {
                    self.require_start()?;
                    frames.push_str(&self.chat_delta(
                        if refusal {
                            json!({"refusal":delta})
                        } else {
                            json!({"content":delta})
                        },
                        None,
                    ));
                }
            }
            "response.content_part.done" => {
                if self
                    .blocks
                    .get(&(output_index, content_index))
                    .is_some_and(|block| block.tool_index.is_none())
                {
                    self.stop_block((output_index, content_index), &mut frames);
                }
            }
            "response.output_item.added" | "response.output_item.done" => {
                let item = &event["item"];
                match item["type"].as_str() {
                    Some("function_call") => {
                        let key = (output_index, 0);
                        self.start_tool(key, item, &mut frames)?;
                        if let Some(args) =
                            item["arguments"].as_str().filter(|args| !args.is_empty())
                        {
                            self.reconcile_arguments(key, args, &mut frames)?;
                        }
                        if event_type == "response.output_item.done" {
                            self.validate_arguments(key)?;
                            self.stop_block(key, &mut frames);
                        }
                    }
                    Some("message" | "reasoning") => {}
                    _ => return Err(INVALID_RESPONSE),
                }
            }
            "response.function_call_arguments.delta" => {
                let delta = event["delta"].as_str().ok_or(INVALID_RESPONSE)?;
                self.arguments((output_index, 0), delta, &mut frames)?;
            }
            "response.function_call_arguments.done" => {
                let args = event["arguments"].as_str().ok_or(INVALID_RESPONSE)?;
                self.reconcile_arguments((output_index, 0), args, &mut frames)?;
            }
            "response.completed" | "response.incomplete" => {
                let mut response = event["response"].clone();
                self.start(&response, &mut frames)?;
                response["status"] = json!(if event_type == "response.completed" {
                    "completed"
                } else {
                    "incomplete"
                });
                if let Some(items) = response["output"].as_array() {
                    for (index, item) in items.iter().enumerate() {
                        if item["type"] == "function_call" {
                            let key = (index as u64, 0);
                            self.start_tool(key, item, &mut frames)?;
                            if let Some(args) = item["arguments"].as_str() {
                                self.reconcile_arguments(key, args, &mut frames)?;
                            }
                            if event_type == "response.completed" {
                                self.validate_arguments(key)?;
                            }
                        }
                    }
                }
                if self.has_refusal && self.tools > 0 {
                    return Err(INVALID_RESPONSE);
                }
                let reason = if self.has_refusal {
                    if self.protocol == Protocol::Messages {
                        "refusal"
                    } else {
                        "content_filter"
                    }
                } else {
                    finish_reason(self.protocol, &response, self.tools > 0)?
                };
                let counts = tokens(Protocol::Responses, &response["usage"]);
                let (input, output) = (counts.input, counts.output);
                if self.protocol == Protocol::Messages {
                    for block in self.blocks.values_mut().filter(|block| !block.stopped) {
                        frames.push_str(&message_frame(
                            "content_block_stop",
                            json!({"index":block.index}),
                        ));
                        block.stopped = true;
                    }
                    frames.push_str(&message_frame("message_delta", json!({"delta":{"stop_reason":reason,"stop_sequence":null},"usage":messages::usage(input,output)})));
                    frames.push_str(&message_frame("message_stop", json!({})));
                } else {
                    frames.push_str(&self.chat_delta(json!({}), Some(reason)));
                    if self.include_usage {
                        frames.push_str(&self.chat_frame(json!([]), chat::usage(input, output)));
                    }
                    frames.push_str("data: [DONE]\n\n");
                }
                self.done = true;
            }
            "response.failed" | "error" => return Err(INVALID_RESPONSE),
            _ => {}
        }
        Ok(frames)
    }

    pub fn error(&mut self, message: &str) -> String {
        self.done = true;
        if self.protocol == Protocol::Messages {
            message_frame(
                "error",
                json!({"error":{"type":"api_error","message":message}}),
            )
        } else {
            format!(
                "data: {}\n\n",
                json!({"error":{"type":"upstream_error","message":message}})
            )
        }
    }

    fn start(&mut self, response: &Value, frames: &mut String) -> Result<(), &'static str> {
        if self.started {
            return Ok(());
        }
        self.message_id = response["id"].as_str().ok_or(INVALID_RESPONSE)?.into();
        self.created = response["created_at"].as_u64().unwrap_or_default();
        self.started = true;
        if self.protocol == Protocol::Messages {
            let counts = tokens(Protocol::Responses, &response["usage"]);
            let (input, output) = (counts.input, counts.output);
            frames.push_str(&message_frame("message_start", json!({"message":{"id":self.message_id,"type":"message","role":"assistant","model":self.alias,"content":[],"stop_reason":null,"stop_sequence":null,"usage":messages::usage(input,output)}})));
        } else {
            frames.push_str(&self.chat_delta(json!({"role":"assistant","content":""}), None));
        }
        Ok(())
    }

    fn start_tool(
        &mut self,
        key: (u64, u64),
        item: &Value,
        frames: &mut String,
    ) -> Result<(), &'static str> {
        self.require_start()?;
        if let Some(block) = self.blocks.get(&key) {
            return block.tool_index.map_or(Err(INVALID_RESPONSE), |_| Ok(()));
        }
        let id = item["call_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or(INVALID_RESPONSE)?;
        let name = item["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or(INVALID_RESPONSE)?;
        let index = self.blocks.len();
        let tool_index = self.tools;
        self.tools += 1;
        self.blocks.insert(
            key,
            Block {
                index,
                tool_index: Some(tool_index),
                arguments: String::new(),
                stopped: false,
            },
        );
        if self.protocol == Protocol::Messages {
            frames.push_str(&message_frame("content_block_start", json!({"index":index,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}})));
        } else {
            frames.push_str(&self.chat_delta(json!({"tool_calls":[{"index":tool_index,"id":id,"type":"function","function":{"name":name,"arguments":""}}]}), None));
        }
        Ok(())
    }

    fn arguments(
        &mut self,
        key: (u64, u64),
        delta: &str,
        frames: &mut String,
    ) -> Result<(), &'static str> {
        if delta.is_empty() {
            return Ok(());
        }
        let block = self
            .blocks
            .get_mut(&key)
            .filter(|block| !block.stopped)
            .ok_or(INVALID_RESPONSE)?;
        let tool_index = block.tool_index.ok_or(INVALID_RESPONSE)?;
        if block.arguments.len() + delta.len() > 8 * 1024 * 1024 {
            return Err(INVALID_RESPONSE);
        }
        block.arguments.push_str(delta);
        if self.protocol == Protocol::Messages {
            frames.push_str(&message_frame("content_block_delta", json!({"index":block.index,"delta":{"type":"input_json_delta","partial_json":delta}})));
        } else {
            frames.push_str(&self.chat_delta(
                json!({"tool_calls":[{"index":tool_index,"function":{"arguments":delta}}]}),
                None,
            ));
        }
        Ok(())
    }

    fn reconcile_arguments(
        &mut self,
        key: (u64, u64),
        complete: &str,
        frames: &mut String,
    ) -> Result<(), &'static str> {
        let previous = &self.blocks.get(&key).ok_or(INVALID_RESPONSE)?.arguments;
        let delta = complete.strip_prefix(previous).ok_or(INVALID_RESPONSE)?;
        self.arguments(key, delta, frames)
    }

    fn validate_arguments(&self, key: (u64, u64)) -> Result<(), &'static str> {
        serde_json::from_str::<Map<String, Value>>(
            &self.blocks.get(&key).ok_or(INVALID_RESPONSE)?.arguments,
        )
        .map(|_| ())
        .map_err(|_| INVALID_RESPONSE)
    }

    fn stop_block(&mut self, key: (u64, u64), frames: &mut String) {
        if let Some(block) = self.blocks.get_mut(&key)
            && !block.stopped
        {
            block.stopped = true;
            if self.protocol == Protocol::Messages {
                frames.push_str(&message_frame(
                    "content_block_stop",
                    json!({"index":block.index}),
                ));
            }
        }
    }

    fn require_start(&self) -> Result<(), &'static str> {
        self.started.then_some(()).ok_or(INVALID_RESPONSE)
    }

    fn chat_delta(&self, delta: Value, finish: Option<&str>) -> String {
        self.chat_frame(
            json!([{"index":0,"delta":delta,"finish_reason":finish}]),
            Value::Null,
        )
    }

    fn chat_frame(&self, choices: Value, usage: Value) -> String {
        format!(
            "data: {}\n\n",
            json!({"id":self.message_id,"object":"chat.completion.chunk","created":self.created,"model":self.alias,"choices":choices,"usage":usage})
        )
    }
}

fn message_frame(event: &str, mut body: Value) -> String {
    body["type"] = json!(event);
    format!("event: {event}\ndata: {body}\n\n")
}
