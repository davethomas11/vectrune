// src/builtins/builtin/str_list.rs
// Portable string, list, and JSON serialization builtins (shared with Rune-Web and Rune-Emulator).

use crate::builtins::{BuiltinResult, Context, LAST_EXEC_RESULT};
use crate::core::resolve_path;
use serde_json::Value as JsonValue;
use std::cmp::Ordering;

fn unquote(raw: &str) -> String {
    let t = raw.trim();
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        if t.starts_with('"') {
            if let Ok(parsed) = serde_json::from_str::<String>(t) {
                return parsed;
            }
        }
        return t[1..t.len() - 1].to_string();
    }
    t.to_string()
}

fn resolve_value(arg: &str, ctx: &Context) -> JsonValue {
    let trimmed = arg.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
    {
        return JsonValue::String(unquote(trimmed));
    }
    if matches!(trimmed, "true" | "false" | "null")
        || trimmed.starts_with('{')
        || trimmed.starts_with('[')
        || trimmed.parse::<f64>().is_ok()
    {
        if let Ok(parsed) = serde_json::from_str::<JsonValue>(trimmed) {
            return parsed;
        }
    }
    if let Some(val) = resolve_path(ctx, trimmed, None) {
        if !val.is_null() {
            return val;
        }
    }
    JsonValue::String(trimmed.to_string())
}

fn value_to_string(val: &JsonValue) -> String {
    match val {
        JsonValue::Null => String::new(),
        JsonValue::String(s) => s.clone(),
        JsonValue::Bool(b) => b.to_string(),
        JsonValue::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn store(result: JsonValue, assign_to: Option<&str>, ctx: &mut Context) -> BuiltinResult {
    if let Some(target) = assign_to {
        ctx.insert(target.to_string(), result.clone());
    }
    ctx.insert(LAST_EXEC_RESULT.to_string(), result);
    BuiltinResult::Ok
}

pub fn builtin_to_json(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let raw = args.join(" ");
    let val = if raw.trim().is_empty() {
        JsonValue::Null
    } else {
        resolve_value(&raw, ctx)
    };
    let encoded = serde_json::to_string(&val).unwrap_or_else(|_| "null".to_string());
    store(JsonValue::String(encoded), assign_to, ctx)
}

pub fn builtin_str_lower(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let text = args
        .first()
        .map(|a| value_to_string(&resolve_value(a, ctx)))
        .unwrap_or_default();
    store(JsonValue::String(text.to_lowercase()), assign_to, ctx)
}

pub fn builtin_str_trim(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let text = args
        .first()
        .map(|a| value_to_string(&resolve_value(a, ctx)))
        .unwrap_or_default();
    store(JsonValue::String(text.trim().to_string()), assign_to, ctx)
}

pub fn builtin_str_contains(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let haystack = args
        .first()
        .map(|a| value_to_string(&resolve_value(a, ctx)))
        .unwrap_or_default();
    let needle = if args.len() >= 2 {
        value_to_string(&resolve_value(&args[1..].join(" "), ctx))
    } else {
        String::new()
    };
    store(JsonValue::Bool(haystack.contains(&needle)), assign_to, ctx)
}

pub fn builtin_str_split(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let text = args
        .first()
        .map(|a| value_to_string(&resolve_value(a, ctx)))
        .unwrap_or_default();
    let parts: Vec<JsonValue> = if args.len() >= 2 {
        let sep = value_to_string(&resolve_value(&args[1..].join(" "), ctx));
        text.split(&sep)
            .map(|s| JsonValue::String(s.to_string()))
            .collect()
    } else {
        text.split_whitespace()
            .map(|s| JsonValue::String(s.to_string()))
            .collect()
    };
    store(JsonValue::Array(parts), assign_to, ctx)
}

pub fn builtin_str_join(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let list = args
        .first()
        .map(|a| resolve_value(a, ctx))
        .unwrap_or(JsonValue::Array(vec![]));
    let sep = if args.len() >= 2 {
        value_to_string(&resolve_value(&args[1..].join(" "), ctx))
    } else {
        String::new()
    };
    let joined = match list {
        JsonValue::Array(items) => items
            .iter()
            .map(value_to_string)
            .collect::<Vec<_>>()
            .join(&sep),
        _ => String::new(),
    };
    store(JsonValue::String(joined), assign_to, ctx)
}

pub fn builtin_list_sort_by(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let list = args
        .first()
        .map(|a| resolve_value(a, ctx))
        .unwrap_or(JsonValue::Array(vec![]));
    let field = args
        .get(1)
        .map(|a| value_to_string(&resolve_value(a, ctx)))
        .unwrap_or_default();
    let desc = args
        .get(2)
        .map(|a| value_to_string(&resolve_value(a, ctx)).eq_ignore_ascii_case("desc"))
        .unwrap_or(false);

    let mut items = match list {
        JsonValue::Array(arr) => arr,
        _ => vec![],
    };

    items.sort_by(|a, b| {
        let av = a.as_object().and_then(|m| m.get(&field)).unwrap_or(a);
        let bv = b.as_object().and_then(|m| m.get(&field)).unwrap_or(b);
        let ord = match (av.as_f64(), bv.as_f64()) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => value_to_string(av).cmp(&value_to_string(bv)),
        };
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });

    store(JsonValue::Array(items), assign_to, ctx)
}

pub fn builtin_list_slice(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    let list = args
        .first()
        .map(|a| resolve_value(a, ctx))
        .unwrap_or(JsonValue::Array(vec![]));
    let items = match list {
        JsonValue::Array(arr) => arr,
        _ => vec![],
    };
    let len = items.len() as i64;
    let parse_idx = |raw: &str, default: i64| -> usize {
        let val = resolve_value(raw, ctx);
        let idx = val
            .as_i64()
            .or_else(|| val.as_str().and_then(|s| s.parse::<i64>().ok()))
            .unwrap_or(default);
        let clamped = if idx < 0 {
            (len + idx).max(0)
        } else {
            idx.min(len)
        };
        clamped as usize
    };
    let start = args.get(1).map(|a| parse_idx(a, 0)).unwrap_or(0);
    let end = args
        .get(2)
        .map(|a| parse_idx(a, len))
        .unwrap_or(items.len());
    let sliced = if start < end {
        items[start..end].to_vec()
    } else {
        vec![]
    };
    store(JsonValue::Array(sliced), assign_to, ctx)
}

pub fn builtin_list_map(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    if args.len() != 2 {
        return BuiltinResult::Error("list.map requires an array and a dotted field path".into());
    }
    let JsonValue::Array(items) = resolve_value(&args[0], ctx) else {
        return BuiltinResult::Error("list.map requires an array".into());
    };
    let JsonValue::String(path) = resolve_value(&args[1], ctx) else {
        return BuiltinResult::Error("list.map requires a dotted field path".into());
    };
    let segments: Vec<_> = path.split('.').collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || segment.chars().any(char::is_whitespace))
    {
        return BuiltinResult::Error("list.map requires a dotted field path".into());
    }
    let mut result = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let mut current = item;
        for segment in &segments {
            let Some(value) = current.as_object().and_then(|object| object.get(*segment)) else {
                return BuiltinResult::Error(format!("list.map: missing field at index {index}"));
            };
            current = value;
        }
        result.push(current.clone());
    }
    store(JsonValue::Array(result), assign_to, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn str_and_list_builtins_work() {
        let mut ctx = Context::new();
        ctx.insert("raw".into(), json!("  Hello World  "));
        builtin_str_trim(&["raw".into()], Some("trimmed"), &mut ctx);
        assert_eq!(ctx["trimmed"], json!("Hello World"));

        builtin_str_lower(&["trimmed".into()], Some("lowered"), &mut ctx);
        assert_eq!(ctx["lowered"], json!("hello world"));

        builtin_str_contains(
            &["lowered".into(), "\"world\"".into()],
            Some("has"),
            &mut ctx,
        );
        assert_eq!(ctx["has"], json!(true));

        builtin_str_split(&["lowered".into()], Some("words"), &mut ctx);
        assert_eq!(ctx["words"], json!(["hello", "world"]));

        builtin_str_join(&["words".into(), "\"-\"".into()], Some("joined"), &mut ctx);
        assert_eq!(ctx["joined"], json!("hello-world"));

        ctx.insert(
            "items".into(),
            json!([{"name": "b", "score": 10}, {"name": "a", "score": 50}, {"name": "c", "score": 30}]),
        );
        builtin_list_sort_by(
            &["items".into(), "\"score\"".into(), "\"desc\"".into()],
            Some("sorted"),
            &mut ctx,
        );
        assert_eq!(ctx["sorted"][0]["name"], json!("a"));
        assert_eq!(ctx["sorted"][1]["name"], json!("c"));

        builtin_list_slice(
            &["sorted".into(), "0".into(), "2".into()],
            Some("top2"),
            &mut ctx,
        );
        assert_eq!(ctx["top2"].as_array().unwrap().len(), 2);

        builtin_to_json(&["words".into()], Some("encoded"), &mut ctx);
        assert_eq!(ctx["encoded"], json!("[\"hello\",\"world\"]"));
    }

    #[test]
    fn list_map_preserves_order_and_nulls_and_fails_atomically() {
        let mut ctx = Context::from([
            (
                "items".into(),
                json!([{"Item": {"ItemID": "a"}}, {"Item": {"ItemID": null}}]),
            ),
            ("result".into(), json!("unchanged")),
        ]);
        assert!(matches!(
            builtin_list_map(
                &["items".into(), "\"Item.ItemID\"".into()],
                Some("result"),
                &mut ctx
            ),
            BuiltinResult::Ok
        ));
        assert_eq!(ctx["result"], json!(["a", null]));
        assert_eq!(ctx["items"][0]["Item"]["ItemID"], json!("a"));
        ctx.insert("result".into(), json!("unchanged"));
        for args in [
            vec!["items", "\"Item.missing\""],
            vec!["items", "\"Item..ItemID\""],
            vec!["missing", "\"Item.ItemID\""],
            vec!["items"],
            vec!["items", "\"Item.ItemID\"", "extra"],
        ] {
            let args = args.into_iter().map(str::to_string).collect::<Vec<_>>();
            assert!(matches!(
                builtin_list_map(&args, Some("result"), &mut ctx),
                BuiltinResult::Error(_)
            ));
            assert_eq!(ctx["result"], json!("unchanged"));
        }
        ctx.insert("empty".into(), json!([]));
        assert!(matches!(
            builtin_list_map(
                &["empty".into(), "\"Item.ItemID\"".into()],
                Some("result"),
                &mut ctx
            ),
            BuiltinResult::Ok
        ));
        assert_eq!(ctx["result"], json!([]));
    }
}
