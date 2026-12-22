//! The one definition of `===`. Every native path that supports strict equality calls it.
use serde_json::{Number, Value};

/// Same type and same value, with no conversion. Numbers compare by value, so `3 === 3.0`.
/// Lists and objects compare by content; key order does not matter.
pub fn strict_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => same_number(a, b),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| strict_eq(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| strict_eq(a, b)))
        }
        _ => a == b,
    }
}

fn integer(number: &Number) -> Option<i128> {
    number
        .as_i64()
        .map(i128::from)
        .or_else(|| number.as_u64().map(i128::from))
}

/// Integers never go through f64, so values above 2^53 stay distinct.
fn same_number(a: &Number, b: &Number) -> bool {
    match (integer(a), integer(b)) {
        (Some(a), Some(b)) => a == b,
        (Some(int), None) => float_is(b, int),
        (None, Some(int)) => float_is(a, int),
        (None, None) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => a == b,
            _ => a == b,
        },
    }
}

fn float_is(number: &Number, int: i128) -> bool {
    // The cast is exact for a whole float in this range.
    number.as_f64().is_some_and(|float| {
        float.fract() == 0.0 && float.abs() < 2f64.powi(64) && float as i128 == int
    })
}

#[cfg(test)]
mod tests {
    use super::strict_eq;
    use serde_json::json;

    #[test]
    fn numbers_compare_by_value_without_losing_precision() {
        let big = 9_007_199_254_740_993_i64; // 2^53 + 1
        assert!(strict_eq(&json!(3), &json!(3.0)));
        assert!(strict_eq(&json!(0), &json!(-0.0)));
        assert!(strict_eq(&json!(big), &json!(big)));
        assert!(!strict_eq(&json!(big), &json!(big - 1)));
        assert!(!strict_eq(&json!(big), &json!(9_007_199_254_740_992.0)));
        assert!(!strict_eq(&json!(-1), &json!(u64::MAX)));
        assert!(!strict_eq(
            &json!(u64::MAX),
            &json!(18_446_744_073_709_551_616.0)
        ));
        assert!(!strict_eq(&json!(3), &json!(3.5)));
        assert!(!strict_eq(&json!(1), &json!(1e300)));
    }

    #[test]
    fn types_never_convert_and_content_is_compared_deeply() {
        for (a, b) in [
            (json!("3"), json!(3)),
            (json!(1), json!(true)),
            (json!("null"), json!(null)),
            (json!(""), json!(null)),
            (json!([]), json!({})),
        ] {
            assert!(!strict_eq(&a, &b) && !strict_eq(&b, &a), "{a} and {b}");
        }
        assert!(strict_eq(
            &json!({"a": [1, {"b": 2.0}], "c": null}),
            &json!({"c": null, "a": [1.0, {"b": 2}]})
        ));
        assert!(!strict_eq(&json!({"a": null}), &json!({"b": null})));
        assert!(!strict_eq(&json!([1, 2]), &json!([1])));
    }
}
