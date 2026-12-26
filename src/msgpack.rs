//! Minimal msgpack helpers for decrypted game packet inspection.

use rmpv::Value;
use serde_json::Value as J;

/// Fast byte-slice substring check (used before decoding large packets).
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Convert an `rmpv::Value` tree into a `serde_json::Value`.
pub fn to_json(val: &Value) -> J {
    match val {
        Value::Nil => J::Null,
        Value::Boolean(b) => J::Bool(*b),
        Value::Integer(i) => {
            if let Some(u) = i.as_u64() {
                J::Number(u.into())
            } else if let Some(n) = i.as_i64() {
                J::Number(n.into())
            } else {
                J::Null
            }
        }
        Value::F32(f) => serde_json::Number::from_f64(*f as f64)
            .map(J::Number)
            .unwrap_or(J::Null),
        Value::F64(f) => serde_json::Number::from_f64(*f)
            .map(J::Number)
            .unwrap_or(J::Null),
        Value::String(s) => J::String(s.as_str().unwrap_or("").to_string()),
        Value::Binary(b) => J::Array(b.iter().map(|&x| J::from(x)).collect()),
        Value::Array(arr) => J::Array(arr.iter().map(to_json).collect()),
        Value::Map(entries) => {
            let mut map = serde_json::Map::with_capacity(entries.len());
            for (k, v) in entries {
                let key = match k {
                    Value::String(s) => s.as_str().unwrap_or("").to_string(),
                    Value::Integer(i) => i.to_string(),
                    Value::Boolean(b) => b.to_string(),
                    _ => format!("{k}"),
                };
                map.insert(key, to_json(v));
            }
            J::Object(map)
        }
        Value::Ext(_, b) => J::Array(b.iter().map(|&x| J::from(x)).collect()),
    }
}
