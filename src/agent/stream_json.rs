//! A conversation's items as Claude Code's `-p --output-format stream-json` prints its
//! messages: one line per content block of a reply, and one per tool result.
use super::{FAILED, PROBE, PRODUCER, message_text};
use serde_json::{Value, json};

/// The line for `item`, newly added to the conversation of session `session_id`; `None` for a
/// prompt, a probe or anything else Claude Code does not print.
pub fn message(item: &Value, session_id: &str) -> Option<Value> {
    let assistant = |block: Value| {
        let mut message = json!({
            "type": "message",
            "role": "assistant",
            "model": item[PRODUCER],
            "content": [block],
        });
        if let Some(id) = item["id"].as_str() {
            message["id"] = id.into();
        }
        json!({
            "type": "assistant",
            "message": message,
            "parent_tool_use_id": null,
            "session_id": session_id,
        })
    };
    if item.get(PROBE).is_some() {
        return None;
    }
    match item["type"].as_str()? {
        "message" if item["role"] != "user" => {
            let text = message_text(item);
            (!text.is_empty()).then(|| assistant(json!({"type": "text", "text": text})))
        }
        "reasoning" => {
            let thinking: String = (item["summary"].as_array().into_iter().flatten())
                .filter_map(|part| part["text"].as_str())
                .collect();
            (!thinking.is_empty())
                .then(|| assistant(json!({"type": "thinking", "thinking": thinking})))
        }
        "function_call" => {
            let arguments = item["arguments"].as_str().unwrap_or_default();
            let input = serde_json::from_str(arguments).unwrap_or_else(|_| json!(arguments));
            Some(assistant(json!({
                "type": "tool_use",
                "id": item["call_id"],
                "name": item["name"],
                "input": input,
            })))
        }
        "function_call_output" => {
            let content = match &item["output"] {
                Value::String(text) => text.clone(),
                parts => (parts.as_array().into_iter().flatten())
                    .filter_map(|part| part["text"].as_str())
                    .collect(),
            };
            Some(json!({
                "type": "user",
                "message": {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": item["call_id"],
                        "content": content,
                        "is_error": item.get(FAILED).is_some(),
                    }],
                },
                "parent_tool_use_id": null,
                "session_id": session_id,
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
