//! Row values and their deterministic JSON form. Floats are written as the shortest decimal that
//! round-trips the stored width (`f32` or `f64`); object keys keep the order they were added in.

use std::cmp::Ordering;
use std::fmt::Write as _;

/// One decoded value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// No value (a null object reference).
    Null,
    /// Boolean as stored.
    Bool(bool),
    /// Signed integer.
    Int(i64),
    /// Unsigned integer.
    UInt(u64),
    /// 32-bit float.
    F32(f32),
    /// 64-bit float.
    F64(f64),
    /// Text.
    Str(String),
    /// Array.
    Array(Vec<Value>),
    /// Object with ordered keys.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Writes compact JSON. Non-finite floats cannot occur: the decoder rejects them.
    pub fn write_json(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Value::UInt(u) => {
                let _ = write!(out, "{u}");
            }
            // Rust's Display for floats is the shortest round-trip decimal without an exponent.
            Value::F32(f) => {
                let _ = write!(out, "{f}");
            }
            Value::F64(f) => {
                let _ = write!(out, "{f}");
            }
            Value::Str(s) => write_str(out, s),
            Value::Array(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write_json(out);
                }
                out.push(']');
            }
            Value::Object(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_str(out, k);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }

    /// The JSON text of this value.
    pub fn to_json(&self) -> String {
        let mut s = String::new();
        self.write_json(&mut s);
        s
    }

    /// A total order used to sort rows by key: numbers numerically, strings by code point, null first.
    pub fn sort_cmp(&self, other: &Value) -> Ordering {
        fn rank(v: &Value) -> u8 {
            match v {
                Value::Null => 0,
                Value::Bool(_) => 1,
                Value::Int(_) | Value::UInt(_) | Value::F32(_) | Value::F64(_) => 2,
                Value::Str(_) => 3,
                Value::Array(_) => 4,
                Value::Object(_) => 5,
            }
        }
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a.cmp(b),
            (Value::UInt(a), Value::UInt(b)) => a.cmp(b),
            (Value::Int(a), Value::UInt(b)) => i128::from(*a).cmp(&i128::from(*b)),
            (Value::UInt(a), Value::Int(b)) => i128::from(*a).cmp(&i128::from(*b)),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Str(a), Value::Str(b)) => a.cmp(b),
            (a, b) if rank(a) == 2 && rank(b) == 2 => a.as_f64().total_cmp(&b.as_f64()),
            (a, b) if rank(a) == rank(b) => a.to_json().cmp(&b.to_json()),
            (a, b) => rank(a).cmp(&rank(b)),
        }
    }

    fn as_f64(&self) -> f64 {
        match self {
            Value::F32(f) => f64::from(*f),
            Value::F64(f) => *f,
            // Only used for ordering mixed numeric kinds; table keys are integers in practice.
            #[allow(clippy::cast_precision_loss, reason = "ordering only")]
            Value::Int(i) => *i as f64,
            #[allow(clippy::cast_precision_loss, reason = "ordering only")]
            Value::UInt(u) => *u as f64,
            _ => 0.0,
        }
    }
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_use_the_shortest_round_trip_decimal_of_their_width() {
        assert_eq!(Value::F32(0.1).to_json(), "0.1");
        assert_eq!(Value::F32(5736.9683).to_json(), "5736.9683");
        assert_eq!(Value::F32(1.0).to_json(), "1");
        assert_eq!(Value::F64(0.1).to_json(), "0.1");
        let x = f32::from_bits(0x3DCC_CCCD);
        assert_eq!(
            Value::F32(x).to_json().parse::<f32>().unwrap().to_bits(),
            x.to_bits()
        );
    }

    #[test]
    fn objects_keep_insertion_order_and_strings_are_escaped() {
        let v = Value::Object(vec![
            ("b".into(), Value::Int(-1)),
            ("a".into(), Value::Str("x\"\n\u{1}".into())),
        ]);
        assert_eq!(v.to_json(), r#"{"b":-1,"a":"x\"\n\u0001"}"#);
    }

    #[test]
    fn rows_sort_numerically_by_key() {
        let mut v = vec![Value::Int(10), Value::Int(-2), Value::UInt(3)];
        v.sort_by(Value::sort_cmp);
        assert_eq!(v, vec![Value::Int(-2), Value::UInt(3), Value::Int(10)]);
    }
}
