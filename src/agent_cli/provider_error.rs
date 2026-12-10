//! A provider's error as the screen shows it: where an HTTP answer's body is a provider's
//! standard error shape (`{"error":{"message":…,"type":…}}`, Anthropic's, OpenAI's and those
//! following them), its message and type in place of the JSON, and what else it held still as
//! JSON; a body of any other shape stays as it came. Copies and Ctrl+O keep the original.

use serde_json::{Map, Value};
use std::borrow::Cow;

/// `text` with each standard error body after an `HTTP <status> …: ` lifted out.
pub(super) fn readable(text: &str) -> Cow<'_, str> {
    let mut shown = String::new();
    let mut rest = text;
    let mut changed = false;
    while let Some(at) = rest.find(": {") {
        let (before, body) = rest.split_at(at + 2);
        shown.push_str(before);
        let mut values = serde_json::Deserializer::from_str(body).into_iter::<Value>();
        let said = match (status(&shown), values.next()) {
            (Some(status), Some(Ok(value))) => lifted(value, status),
            _ => None,
        };
        match said {
            Some(said) => {
                shown.push_str(&said);
                rest = &body[values.byte_offset()..];
                changed = true;
            }
            None => {
                shown.push('{');
                rest = &body[1..];
            }
        }
    }
    match changed {
        true => Cow::Owned(shown + rest),
        false => Cow::Borrowed(text),
    }
}

/// The status of the last `HTTP <status>` in `text`.
fn status(text: &str) -> Option<u64> {
    let after = &text[text.rfind("HTTP ")? + 5..];
    let digits = after.get(..3).filter(|digits| {
        digits.bytes().all(|byte| byte.is_ascii_digit())
            && !after[3..].starts_with(|c: char| c.is_ascii_digit())
    })?;
    digits.parse().ok()
}

/// The message of a standard error body, its type (and code or status) after it, and what
/// else the body held as JSON; `None` for a body of another shape.
fn lifted(value: Value, status: u64) -> Option<String> {
    let Value::Object(mut body) = value else {
        return None;
    };
    let Some(Value::Object(mut error)) = body.remove("error") else {
        return None;
    };
    let message = match error.remove("message") {
        Some(Value::String(message)) if !message.trim().is_empty() => message,
        _ => return None,
    };
    // Anthropic's body says its own type, which is always this.
    if body.get("type").and_then(Value::as_str) == Some("error") {
        body.remove("type");
    }
    let mut kinds: Vec<String> = Vec::new();
    for key in ["type", "code", "status"] {
        match error.get(key) {
            Some(Value::String(kind)) if !kind.trim().is_empty() => {
                if !kinds.contains(kind) {
                    kinds.push(kind.clone());
                }
                error.remove(key);
            }
            // Google's repeats the HTTP status.
            Some(Value::Number(code)) if code.as_u64() == Some(status) => {
                error.remove(key);
            }
            _ => {}
        }
    }
    let unset = |map: &mut Map<String, Value>| map.retain(|_, value| !value.is_null());
    unset(&mut error);
    if !error.is_empty() {
        body.insert("error".into(), Value::Object(error));
    }
    unset(&mut body);
    let mut said = message.trim().to_owned();
    if !kinds.is_empty() {
        said += &format!(" ({})", kinds.join(", "));
    }
    if !body.is_empty() {
        said += &format!(" {}", Value::Object(body));
    }
    Some(said)
}

#[cfg(test)]
mod tests;
