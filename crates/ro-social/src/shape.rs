//! Log helpers for client-controlled input: payloads are logged by shape (key names, types and
//! lengths, never a value, R-SEC-1) and every rendering is bounded so a client cannot flood the log.
//! Client-controlled names (event names, payload keys) have their control characters and Unicode
//! line breaks escaped, so a name cannot forge a log line or send terminal escapes.

use serde_json::Value;

/// Longest event name or shape text written to the log; longer ones are cut. Ours, not protocol.
const MAX_LOGGED_CHARS: usize = 200;

/// How deep the shape of nested objects and arrays is described. Ours, not protocol.
const MAX_SHAPE_DEPTH: u8 = 3;

/// The event name for a log line: control characters and line breaks escaped, cut to
/// [`MAX_LOGGED_CHARS`] characters.
pub(crate) fn event_name(name: &str) -> String {
    let mut out = String::new();
    push_escaped(name, &mut out);
    bounded(out)
}

/// Appends `text` with every control character (newline, escape, NEL, ...) and every other line
/// break (U+2028 LINE SEPARATOR, U+2029 PARAGRAPH SEPARATOR) written as `\u{..}`.
fn push_escaped(text: &str, out: &mut String) {
    for c in text.chars() {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
}

/// The shape of a payload: `{key:type,...}`, arrays as `array(len)`, strings as `string(len)`.
pub(crate) fn shape(value: &Value) -> String {
    let mut out = String::new();
    describe(value, MAX_SHAPE_DEPTH, &mut out);
    bounded(out)
}

fn bounded(mut text: String) -> String {
    if let Some((cut, _)) = text.char_indices().nth(MAX_LOGGED_CHARS) {
        text.truncate(cut);
        text.push_str("...");
    }
    text
}

fn describe(value: &Value, depth: u8, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(_) => out.push_str("bool"),
        Value::Number(_) => out.push_str("number"),
        Value::String(s) => out.push_str(&format!("string({})", s.chars().count())),
        Value::Array(items) => {
            out.push_str(&format!("array({})", items.len()));
            if depth > 0
                && let Some(first) = items.first()
            {
                out.push('[');
                describe(first, depth - 1, out);
                out.push(']');
            }
        }
        Value::Object(map) => {
            if depth == 0 {
                out.push_str(&format!("object({})", map.len()));
                return;
            }
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_escaped(key, out);
                out.push(':');
                describe(item, depth - 1, out);
                if out.len() > MAX_LOGGED_CHARS {
                    break;
                }
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shape_names_keys_and_types_but_no_value() {
        let shape = shape(&json!({"session_key": "SECRETSECRET", "n": 5, "l": ["a", "b"]}));
        // Key order depends on serde_json's map features, so the parts are checked one by one.
        for part in [
            "l:array(2)[string(1)]",
            "n:number",
            "session_key:string(12)",
        ] {
            assert!(shape.contains(part), "{part} missing in {shape}");
        }
        assert!(!shape.contains("SECRET"));
    }

    #[test]
    fn control_characters_in_names_are_escaped() {
        let forged = "x\n[2026-12-09 00:00:00.000] [error] forged\u{1b}[31m";
        for text in [event_name(forged), shape(&json!({ forged: 1 }))] {
            assert!(
                !text.chars().any(char::is_control),
                "control character in {text:?}"
            );
            assert!(
                text.contains("\\u{a}") && text.contains("\\u{1b}"),
                "{text}"
            );
        }
    }

    #[test]
    fn unicode_line_and_paragraph_separators_in_names_are_escaped() {
        // U+2028 and U+2029 are not control characters, yet editors, log viewers and JSON-in-JS
        // readers break the line at them (G-Q-41); NEL (U+0085) is a control character.
        let name = "a\u{2028}b\u{2029}c\u{85}d";
        assert_eq!(event_name(name), "a\\u{2028}b\\u{2029}c\\u{85}d");
        assert_eq!(
            shape(&json!({ name: 1 })),
            "{a\\u{2028}b\\u{2029}c\\u{85}d:number}"
        );
    }

    #[test]
    fn long_names_are_cut() {
        let name = "x".repeat(MAX_LOGGED_CHARS * 2);
        assert_eq!(event_name(&name).chars().count(), MAX_LOGGED_CHARS + 3);
    }
}
