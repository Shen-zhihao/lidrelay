use super::{Bridge, outbound, response_json, tokens, whole_stream};
use crate::gateway::config::Protocol;
use serde_json::{Value, json};

#[test]
fn chat_tool_messages_keep_ids_through_a_follow_up() {
    let request = json!({"model":"local/test","messages":[
        {"role":"user","content":"What is in the fixture?"},
        {"role":"assistant","content":null,"tool_calls":[{"id":"tool_1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"fixture.txt\"}"}}]},
        {"role":"tool","tool_call_id":"tool_1","content":"fixture contents"}
    ]});
    let response = outbound(
        Protocol::ChatCompletions,
        Protocol::Responses,
        request.as_object().unwrap(),
    )
    .unwrap();
    assert_eq!(response["input"][1]["call_id"], "tool_1");
    assert_eq!(response["input"][1]["name"], "read_file");
    assert_eq!(response["input"][2]["call_id"], "tool_1");
    assert_eq!(response["input"][2]["output"], "fixture contents");
}

#[test]
fn messages_results_follow_the_original_tool_call_and_keep_text() {
    let request = json!({"model":"local/test","max_tokens":256,"system":[{"type":"text","text":"work carefully"}],"messages":[
        {"role":"user","content":"Read the fixture"},
        {"role":"assistant","content":[{"type":"tool_use","name":"read_file","id":"toolu_123","input":{"file":"fixture.txt"}}]},
        {"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_123","content":[{"type":"text","text":"contents"}]},{"type":"text","text":"Summarize"}]}
    ]});
    let response = outbound(
        Protocol::Messages,
        Protocol::Responses,
        request.as_object().unwrap(),
    )
    .unwrap();
    assert_eq!(response["instructions"], "work carefully");
    assert_eq!(response["max_output_tokens"], 256);
    assert_eq!(response["input"][1]["call_id"], "toolu_123");
    assert_eq!(response["input"][2]["call_id"], "toolu_123");
    assert_eq!(response["input"][3]["content"][0]["text"], "Summarize");
}

#[test]
fn non_streaming_completion_preserves_tool_arguments_and_distinct_finish_reasons() {
    let response = json!({"id":"resp_1","status":"completed","output":[{"type":"function_call","call_id":"call_a","name":"lookup","arguments":"{\"value\":42}"}],"usage":{"input_tokens":2,"output_tokens":3}});
    let chat = response_json(Protocol::ChatCompletions, "local/test", &response).unwrap();
    assert_eq!(
        chat["choices"][0]["message"]["tool_calls"][0]["id"],
        "call_a"
    );
    assert_eq!(chat["choices"][0]["finish_reason"], "tool_calls");
    let messages = response_json(Protocol::Messages, "local/test", &response).unwrap();
    assert_eq!(messages["content"][0]["input"]["value"], 42);
    assert_eq!(messages["stop_reason"], "tool_use");
    let incomplete = json!({"id":"resp_2","status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":[]});
    assert_eq!(
        response_json(Protocol::Messages, "local/test", &incomplete).unwrap()["stop_reason"],
        "max_tokens"
    );
    assert!(
        response_json(
            Protocol::Messages,
            "local/test",
            &json!({"id":"resp","status":"failed","output":[]})
        )
        .is_err()
    );
}

#[test]
fn stream_translates_text_and_tool_deltas_before_the_terminal_event() {
    for protocol in [Protocol::ChatCompletions, Protocol::Messages] {
        let mut bridge = Bridge::new(protocol, "local/test".into(), true);
        let created = json!({"type":"response.created","response":{"id":"resp_fixture"}});
        bridge.event(&created).unwrap();
        let text = bridge.event(&json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"先读文件"})).unwrap();
        assert!(text.contains("先读文件"));
        let tool = bridge.event(&json!({"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"call_a","name":"lookup","arguments":""}})).unwrap();
        assert!(tool.contains("call_a") && tool.contains("lookup"));
        let delta = bridge.event(&json!({"type":"response.function_call_arguments.delta","output_index":1,"delta":"{\"value\":"})).unwrap();
        assert!(delta.contains("value"));
        let complete = bridge.event(&json!({"type":"response.completed","response":{"id":"resp_fixture","status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"先读文件"}]},{"type":"function_call","call_id":"call_a","name":"lookup","arguments":"{\"value\":42}"}],"usage":{"input_tokens":11,"output_tokens":2}}})).unwrap();
        assert!(complete.contains(if protocol == Protocol::Messages {
            "message_stop"
        } else {
            "[DONE]"
        }));
        assert!(complete.contains(if protocol == Protocol::Messages {
            "tool_use"
        } else {
            "tool_calls"
        }));
    }
}

#[test]
fn an_unsupported_content_shape_is_rejected_before_dispatch() {
    let unsupported: Value = json!({"model":"local/test","max_tokens":200,"messages":[{"role":"user","content":[{"type":"image","source":{"type":"url","url":"https://example.test/image"}}]}]});
    assert!(
        outbound(
            Protocol::Messages,
            Protocol::Responses,
            unsupported.as_object().unwrap()
        )
        .is_err()
    );
}

#[test]
fn a_whole_messages_reply_becomes_text_and_tool_events() {
    let value = json!({
        "id": "msg_whole",
        "type": "message",
        "role": "assistant",
        "model": "actual-model",
        "content": [
            {"type": "text", "text": "reading"},
            {"type": "tool_use", "id": "tool_1", "name": "read_file", "input": {"path": "a"}}
        ],
        "stop_reason": "tool_use",
        "usage": {"input_tokens": 4, "output_tokens": 2},
    });
    let stream = whole_stream(Protocol::Messages, "local/test", &value, false).unwrap();
    assert!(stream.contains("message_start"));
    assert!(stream.contains("reading"));
    assert!(stream.contains("tool_use"));
    assert!(stream.contains("input_json_delta"));
    assert!(stream.contains("message_stop"));
}

#[test]
fn token_usage_keeps_cache_and_reasoning_fields_separate() {
    let chat = tokens(
        Protocol::ChatCompletions,
        &json!({
            "prompt_tokens": 100,
            "completion_tokens": 20,
            "prompt_tokens_details": {"cached_tokens": 80, "cache_write_tokens": 5},
            "completion_tokens_details": {"reasoning_tokens": 7},
        }),
    );
    assert_eq!(chat.input, Some(100));
    assert_eq!(chat.output, Some(20));
    assert_eq!(chat.cache_read, Some(80));
    assert_eq!(chat.cache_write, Some(5));
    assert_eq!(chat.reasoning, Some(7));

    let messages = tokens(
        Protocol::Messages,
        &json!({
            "input_tokens": 10,
            "output_tokens": 4,
            "cache_read_input_tokens": 3,
            "cache_creation_input_tokens": 2,
            "output_tokens_details": {"thinking_tokens": 1},
        }),
    );
    assert_eq!(messages.cache_read, Some(3));
    assert_eq!(messages.cache_write, Some(2));
    assert_eq!(messages.reasoning, Some(1));

    let responses = tokens(
        Protocol::Responses,
        &json!({
            "input_tokens": 10,
            "output_tokens": 4,
            "input_tokens_details": {"cached_tokens": 3},
            "output_tokens_details": {"reasoning_tokens": 2},
        }),
    );
    assert_eq!(responses.cache_read, Some(3));
    assert_eq!(responses.reasoning, Some(2));
}
