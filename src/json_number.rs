//! Numeric normalization used by Rune object responses.
use serde_json::{json, Value};

pub(super) fn numeric(n: f64) -> Value {
    if n >= i64::MIN as f64 && n < i64::MAX as f64 {
        let integer = n as i64;
        if integer as f64 == n {
            return json!(integer);
        }
    }
    json!(n)
}
