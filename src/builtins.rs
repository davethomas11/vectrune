// src/builtins.rs

use crate::rune_parser::load_rune_document_from_path;
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::string::ToString;

pub mod builtin {
    pub mod coercion;
    pub mod commands;
    pub mod context_ops;
    pub mod csv;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod data_source;
    pub mod function;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod http_fetch;
    pub mod json;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod json_store;
    pub mod logger;
    pub mod mapper;
    pub mod memory;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod mysql;
    pub mod parse_json;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod postgres;
    pub mod respond;
    pub mod str_list;
    pub mod summarize;
    pub mod validate;
    pub mod verify;
    #[cfg(not(target_arch = "wasm32"))]
    pub mod ws;
}
pub mod path_utils;

use crate::builtins::builtin::coercion::{
    builtin_now, builtin_to_bool, builtin_to_number, builtin_to_string, builtin_uuid_v4,
};
use crate::builtins::builtin::commands::builtin_append;
use crate::builtins::builtin::context_ops::{builtin_delete, builtin_is_set};
use crate::builtins::builtin::function::{builtin_func, invoke_func};
use crate::builtins::builtin::memory::{
    builtin_cas_memory, builtin_clear_memory, builtin_del_memory, builtin_get_memory,
    builtin_push_memory, builtin_set_memory,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::builtins::builtin::ws::{builtin_ws_broadcast, builtin_ws_id, builtin_ws_send};
use crate::core::AppState;
use crate::util::{json_to_xml, log, LogLevel};
use builtin::csv::{builtin_csv_append, builtin_csv_read, builtin_csv_write};
#[cfg(not(target_arch = "wasm32"))]
use builtin::data_source::builtin_data_source;
use builtin::json::builtin_json_read;
use builtin::logger::builtin_log;
use builtin::parse_json::builtin_parse_json;
use builtin::respond::builtin_respond;
use builtin::validate::builtin_validate;

pub const LAST_EXEC_RESULT: &str = "___last_exec_result___";

pub type Context = HashMap<String, JsonValue>;

/// Check if a name is a known builtin function.
pub fn is_builtin(name: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    let ws_builtins = ["ws.id", "ws.send", "ws.broadcast", "broadcast-websocket"];
    #[cfg(target_arch = "wasm32")]
    let ws_builtins: [&str; 0] = [];

    #[cfg(not(target_arch = "wasm32"))]
    let db_builtins = ["datasource", "db", "events", "json.store"];
    #[cfg(target_arch = "wasm32")]
    let db_builtins: [&str; 0] = [];

    let core_builtins = [
        "func",
        "log",
        "respond",
        "parse-json",
        "validate",
        "verify",
        "map",
        "csv.read",
        "csv.write",
        "csv.append",
        "json.read",
        "load-rune",
        "rune.parse",
        "rune.format",
        "set-memory",
        "memory.set",
        "get-memory",
        "memory.get",
        "clear-memory",
        "memory.clear",
        "del-memory",
        "memory.del",
        "memory.push",
        "memory.cas",
        "append",
        "memory.append",
        "delete",
        "is-set",
        "return",
        "#",
        "to-number",
        "to-string",
        "to-bool",
        "to-json",
        "uuid.v4",
        "uuid",
        "now",
        "summarize",
        "fetch",
        "fetch-json",
        "str.lower",
        "str.trim",
        "str.contains",
        "str.split",
        "str.join",
        "list.sort-by",
        "list.slice",
        "list.map",
    ];

    core_builtins.contains(&name) || ws_builtins.contains(&name) || db_builtins.contains(&name)
}

#[derive(Debug)]
pub enum BuiltinResult {
    Ok,
    Respond(u16, String),
    Error(String),
}

pub fn builtin_rune_parse(
    args: &[String],
    ctx: &mut Context,
    assign_to: Option<&str>,
) -> BuiltinResult {
    if args.is_empty() {
        return BuiltinResult::Error("rune.parse: missing source".to_string());
    }
    let source = match ctx.get(args[0].as_str()) {
        Some(JsonValue::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => args[0].clone(),
    };
    match crate::rune_parser::parse_rune(&source) {
        Ok(doc) => {
            let sections: Vec<JsonValue> = doc
                .sections
                .iter()
                .map(|sec| {
                    let kind = sec.path.first().cloned().unwrap_or_default();
                    let name = if sec.path.len() > 1 {
                        sec.path[1..].join("/")
                    } else {
                        String::new()
                    };
                    let mut kv = serde_json::Map::new();
                    for (k, v) in &sec.kv {
                        kv.insert(k.clone(), v.to_json());
                    }
                    let mut series = serde_json::Map::new();
                    for (k, items) in &sec.series {
                        series.insert(
                            k.clone(),
                            JsonValue::Array(items.iter().map(|v| v.to_json()).collect()),
                        );
                    }
                    serde_json::json!({
                        "kind": kind,
                        "name": name,
                        "path": sec.path,
                        "kv": kv,
                        "series": series,
                    })
                })
                .collect();
            let result = serde_json::json!({ "sections": sections });
            if let Some(var_name) = assign_to {
                ctx.insert(var_name.to_string(), result.clone());
            }
            ctx.insert(LAST_EXEC_RESULT.to_string(), result);
            BuiltinResult::Ok
        }
        Err(e) => BuiltinResult::Error(format!("rune.parse error: {}", e)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_rune_format(
    args: &[String],
    ctx: &mut Context,
    assign_to: Option<&str>,
) -> BuiltinResult {
    if args.is_empty() {
        return BuiltinResult::Error("rune.format: missing source".to_string());
    }
    let source = match ctx.get(args[0].as_str()) {
        Some(JsonValue::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => args[0].clone(),
    };
    let width = args
        .get(1)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(100)
        .max(20);
    match crate::cli::formatting::format_source(&source, width) {
        Ok(formatted) => {
            let result = JsonValue::String(formatted);
            if let Some(var_name) = assign_to {
                ctx.insert(var_name.to_string(), result.clone());
            }
            ctx.insert(LAST_EXEC_RESULT.to_string(), result);
            BuiltinResult::Ok
        }
        Err(e) => BuiltinResult::Error(format!("rune.format error: {}", e)),
    }
}

// --- Builtin function declarations ---
pub fn builtin_load_rune(
    args: &[String],
    ctx: &mut Context,
    assign_to: Option<&str>,
    app_state: &AppState,
) -> BuiltinResult {
    if args.is_empty() {
        eprintln!("[ERROR] load-rune: missing filename");
        return BuiltinResult::Error("missing filename".to_string());
    }
    let filename = app_state.path.join(&args[0]);
    match load_rune_document_from_path(&filename) {
        Ok(rune_doc) => {
            if let Some(var_name) = assign_to {
                if args.len() >= 3 && &args[1] == "as" {
                    let output_type = &args[2];
                    if output_type == "xml" {
                        let xml_output = json_to_xml(&rune_doc.to_json(), "root");
                        ctx.insert(var_name.to_string(), JsonValue::String(xml_output));
                    } else {
                        return BuiltinResult::Respond(
                            400,
                            format!("load-rune: unsupported output type {}", output_type),
                        );
                    }
                } else {
                    ctx.insert(var_name.to_string(), rune_doc.to_json());
                }
            }
            BuiltinResult::Ok
        }
        Err(e) => {
            eprintln!("[ERROR] load-rune: {}", e);
            BuiltinResult::Error(format!("load-rune error: {}", e))
        }
    }
}

// --- Main dispatcher ---
pub async fn call_builtin(
    name: &str,
    args: &[String],
    ctx: &mut Context,
    app_state: &AppState,
    assign_to: Option<&str>,
) -> BuiltinResult {
    if name == "map" {
        return BuiltinResult::Error("map: requires an assignment target".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(name, "db" | "events") {
        let result: anyhow::Result<JsonValue> = async {
            anyhow::ensure!(
                args.len() == 2,
                "{name} requires a datasource name and a packet variable"
            );
            let packet = crate::core::resolve_path(ctx, &args[1], None)
                .ok_or_else(|| anyhow::anyhow!("unknown storage packet: {}", args[1]))?;
            let request = serde_json::from_value(packet)?;
            let provider = crate::storage::provider::Provider::from_state(app_state, &args[0])?;
            anyhow::ensure!(
                provider.events_only == (name == "events"),
                "use db with rune-db and events with vect-event"
            );
            provider.request(request).await
        }
        .await;
        return match result {
            Ok(value) => {
                ctx.insert(
                    assign_to.unwrap_or(LAST_EXEC_RESULT).to_string(),
                    value.clone(),
                );
                ctx.insert(LAST_EXEC_RESULT.into(), value);
                BuiltinResult::Ok
            }
            Err(error) => BuiltinResult::Error(error.to_string()),
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(name, "assert" | "test-request") {
        return crate::cli::testing::call(name, args, ctx, assign_to).await;
    }
    if name == "respond" {
        if let Some(response) = builtin::respond::structured_response(args, ctx) {
            return response;
        }
    }
    // Preprocess args: combine quoted strings and remove surrounding quotes
    let mut processed_args = Vec::new();
    let mut in_quotes = false;
    let mut current = String::new();
    let mut in_inline_object = false;

    for arg in args {
        if arg == "{" || arg == "[" {
            in_inline_object = true;
        } else if arg == "}" || arg == "]" {
            in_inline_object = false;
        }
        if in_quotes && !in_inline_object {
            current.push(' ');
            current.push_str(arg);
            if arg.ends_with('"') && !arg.ends_with("\\\"") {
                in_quotes = false;
                // Remove surrounding quotes
                let trimmed = current.trim();
                if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
                    processed_args.push(trimmed[1..trimmed.len() - 1].to_string());
                } else {
                    processed_args.push(current.clone());
                }
                current.clear();
            }
        } else if arg.starts_with('"') && !arg.ends_with('"') && !in_inline_object {
            in_quotes = true;
            current = arg.clone();
        } else if arg.starts_with('"') && arg.ends_with('"') && arg.len() >= 2 && !in_inline_object
        {
            // Remove surrounding quotes
            processed_args.push(arg[1..arg.len() - 1].to_string());
        } else {
            processed_args.push(arg.clone());
        }
    }
    if in_quotes && !current.is_empty() {
        // Unclosed quote, push as is
        processed_args.push(current);
    }
    let raw_args = args;
    let args = &processed_args;

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(result) =
        crate::native::dispatch::dispatch(name, args, ctx, app_state, assign_to).await
    {
        return result;
    }

    // Handle method-style calls like "users.find", "users.find-index", "users.remove"
    if let Some(dot_pos) = (!is_builtin(name)).then(|| name.find('.')).flatten() {
        let target = &name[..dot_pos];
        let method = &name[dot_pos + 1..];

        fn parse_comparison(
            raw_parts: &[String],
            processed_parts: &[String],
        ) -> Option<(String, String, String)> {
            fn split(expression: &str) -> Option<(String, String, String)> {
                let mut rest = expression;
                for token in crate::rune_parser::expression_tokens(expression) {
                    rest = rest.trim_start();
                    let offset = expression.len() - rest.len();
                    rest = &rest[token.len()..];
                    if matches!(token, "==" | "!=" | "===" | "!==") {
                        return Some((
                            expression[..offset].trim().to_string(),
                            token.to_string(),
                            rest.trim().to_string(),
                        ));
                    }
                }
                None
            }

            // Keep quotes around operands. A whole quoted condition is also accepted.
            split(&raw_parts.join(" ")).or_else(|| match processed_parts {
                [condition] => split(condition),
                _ => None,
            })
        }

        fn parse_literal_or_number(s: &str) -> Option<JsonValue> {
            if s == "null" {
                return Some(JsonValue::Null);
            }
            if s == "true" {
                return Some(JsonValue::Bool(true));
            }
            if s == "false" {
                return Some(JsonValue::Bool(false));
            }
            if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
                return Some(JsonValue::String(crate::util::unescape_string(
                    &s[1..s.len() - 1],
                )));
            }
            if let Ok(n) = s.parse::<f64>() {
                return Some(JsonValue::from(n));
            }
            None
        }

        fn resolve_path(ctx: &Context, it: Option<&JsonValue>, ident: &str) -> Option<JsonValue> {
            // Quoted/number/bool/null literal
            if let Some(lit) = parse_literal_or_number(ident) {
                return Some(lit);
            }
            // Dot path starting from `it`
            let mut parts = ident.split('.');
            let first = parts.next().unwrap_or("");
            let mut current: Option<JsonValue> = None;
            if first == "it" {
                current = it.cloned();
            } else if let Some(val) = ctx.get(first) {
                current = Some(val.clone());
            } else if let Some(JsonValue::Object(map)) = ctx.get("path.params") {
                if let Some(v) = map.get(first) {
                    current = Some(v.clone());
                }
            }
            for key in parts {
                match current.take() {
                    Some(JsonValue::Object(m)) => current = m.get(key).cloned(),
                    Some(_) | None => return None,
                }
            }
            current
        }

        fn eval_cmp(
            ctx: &Context,
            it: Option<&JsonValue>,
            left: &str,
            op: &str,
            right: &str,
        ) -> bool {
            let lv = resolve_path(ctx, it, left).unwrap_or(JsonValue::Null);
            let rv = resolve_path(ctx, it, right).unwrap_or(JsonValue::Null);

            let equal = match (&lv, &rv) {
                (JsonValue::String(left), JsonValue::String(right)) => left == right,
                _ => crate::core::loose_cmp(&lv, &rv) == Some(std::cmp::Ordering::Equal),
            };
            match op {
                "==" => equal,
                "!=" => !equal,
                "===" => crate::equality::strict_eq(&lv, &rv),
                "!==" => !crate::equality::strict_eq(&lv, &rv),
                _ => false,
            }
        }

        match method {
            "find" => {
                let arr = match ctx.get(target) {
                    Some(JsonValue::Array(a)) => a.clone(),
                    _ => Vec::new(),
                };
                let cmp = parse_comparison(raw_args, args);
                if let Some((l, op, r)) = cmp {
                    let mut found: Option<JsonValue> = None;
                    for item in arr.iter() {
                        if eval_cmp(ctx, Some(item), &l, &op, &r) {
                            found = Some(item.clone());
                            break;
                        }
                    }
                    if let Some(var) = assign_to {
                        ctx.insert(var.to_string(), found.unwrap_or(JsonValue::Null));
                    }
                }
                return BuiltinResult::Ok;
            }
            "find-index" => {
                let arr = match ctx.get(target) {
                    Some(JsonValue::Array(a)) => a.clone(),
                    _ => Vec::new(),
                };
                let cmp = parse_comparison(raw_args, args);
                let mut idx: i64 = -1;
                if let Some((l, op, r)) = cmp {
                    for (i, item) in arr.iter().enumerate() {
                        if eval_cmp(ctx, Some(item), &l, &op, &r) {
                            idx = i as i64;
                            break;
                        }
                    }
                }
                if let Some(var) = assign_to {
                    ctx.insert(var.to_string(), JsonValue::from(idx));
                }
                return BuiltinResult::Ok;
            }
            "max" => {
                let arr = match ctx.get(target) {
                    Some(JsonValue::Array(a)) => a.clone(),
                    _ => Vec::new(),
                };
                let mut max_val: f64 = f64::NEG_INFINITY;
                // Support both ["it", "id"] and ["it.id"]
                let field = if !args.is_empty() {
                    if args[0] == "it" {
                        args.get(1).map(|s| s.trim_start_matches('.'))
                    } else if args[0].starts_with("it.") {
                        Some(args[0].trim_start_matches("it."))
                    } else {
                        None
                    }
                } else {
                    None
                };

                for item in arr {
                    let val = if let Some(f) = field {
                        item.get(f).and_then(|v| v.as_f64()).unwrap_or(0.0)
                    } else {
                        item.as_f64().unwrap_or(0.0)
                    };
                    if val > max_val {
                        max_val = val;
                    }
                }
                let result = if max_val == f64::NEG_INFINITY {
                    0.0
                } else {
                    max_val
                };
                if let Some(var) = assign_to {
                    ctx.insert(var.to_string(), JsonValue::from(result));
                }
                return BuiltinResult::Ok;
            }
            "push" => {
                if args.is_empty() {
                    return BuiltinResult::Error("push: missing value".to_string());
                }
                let raw_val = &args[0];
                let pushed = ctx
                    .get(raw_val.as_str())
                    .cloned()
                    .or_else(|| serde_json::from_str::<JsonValue>(raw_val).ok())
                    .unwrap_or_else(|| JsonValue::String(raw_val.clone()));
                if let Some(arr) = ctx.get_mut(target).and_then(|v| v.as_array_mut()) {
                    arr.push(pushed);
                    let new_len = arr.len();
                    if let Some(var) = assign_to {
                        ctx.insert(var.to_string(), JsonValue::from(new_len));
                    }
                    return BuiltinResult::Ok;
                }
                return BuiltinResult::Error(format!("push: '{}' is not an array", target));
            }
            "remove" => {
                if args.is_empty() {
                    return BuiltinResult::Error("remove: missing index".to_string());
                }
                let index_val = args[0].as_str();
                // Resolve index from context or parse number
                let idx = if let Some(JsonValue::Number(n)) = ctx.get(index_val) {
                    n.as_i64().unwrap_or(-1)
                } else if let Ok(n) = index_val.parse::<i64>() {
                    n
                } else {
                    -1
                };
                if let Some(JsonValue::Array(_)) = ctx.get(target) {
                    if let Some(arr) = ctx.get_mut(target).and_then(|v| v.as_array_mut()) {
                        if idx >= 0 {
                            let i = idx as usize;
                            if i < arr.len() {
                                arr.remove(i);
                            }
                        }
                    }
                }
                return BuiltinResult::Ok;
            }
            _ => {}
        }
    }

    // User-defined function invocation
    if let Some(serde_json::Value::Array(_)) = ctx.get(&format!("func:{}", name)) {
        return invoke_func(app_state, name, ctx, args, assign_to).await;
    }

    match name {
        "func" => builtin_func(args, ctx).await,
        "log" => builtin_log(args, ctx),
        "respond" => builtin_respond(args, ctx),
        "parse-json" => builtin_parse_json(args, ctx, assign_to),
        "validate" => builtin_validate(args, ctx, &app_state.schemas),
        "verify" => {
            if assign_to.is_some() {
                BuiltinResult::Error("verify: use `verify source as Schema into target`".into())
            } else {
                builtin::verify::builtin_verify(args, ctx, app_state)
            }
        }
        "csv.read" => builtin_csv_read(args, ctx, assign_to, app_state),
        "csv.write" => builtin_csv_write(args, ctx, app_state),
        "csv.append" => builtin_csv_append(args, ctx, app_state),
        "json.read" => builtin_json_read(args, ctx, assign_to, app_state),
        #[cfg(not(target_arch = "wasm32"))]
        "json.store" => builtin::json_store::run(args, ctx, app_state, assign_to).await,
        #[cfg(not(target_arch = "wasm32"))]
        "datasource" => builtin_data_source(args, ctx, &app_state, assign_to).await,
        "load-rune" => builtin_load_rune(args, ctx, assign_to, app_state),
        "rune.parse" => builtin_rune_parse(args, ctx, assign_to),
        #[cfg(not(target_arch = "wasm32"))]
        "rune.format" => builtin_rune_format(args, ctx, assign_to),
        "set-memory" | "memory.set" => builtin_set_memory(args, ctx).await,
        "get-memory" | "memory.get" => builtin_get_memory(args, assign_to, ctx).await,
        "clear-memory" | "memory.clear" => builtin_clear_memory(args, ctx).await,
        "del-memory" | "memory.del" => builtin_del_memory(args, ctx).await,
        "memory.push" => builtin_push_memory(args, assign_to, ctx).await,
        "memory.cas" => builtin_cas_memory(args, assign_to, ctx).await,
        "append" | "memory.append" => builtin_append(args, assign_to, ctx).await,
        "delete"
            if args
                .first()
                .is_some_and(|n| crate::core::is_value_name(&app_state.doc, n)) =>
        {
            BuiltinResult::Error(format!(
                "cannot delete '{}': names declared in @Values are read-only",
                args[0]
            ))
        }
        "delete" => builtin_delete(args, ctx),
        #[cfg(not(target_arch = "wasm32"))]
        "fetch" | "fetch-json" => {
            builtin::http_fetch::builtin_fetch_like(name, args, ctx, app_state, assign_to).await
        }
        #[cfg(target_arch = "wasm32")]
        "fetch" | "fetch-json" => {
            BuiltinResult::Error(format!("{name}: not supported in WebAssembly builds"))
        }
        "is-set" => builtin_is_set(args, ctx, assign_to),
        "to-number" => builtin_to_number(args, assign_to, ctx),
        "to-string" => builtin_to_string(args, assign_to, ctx),
        "to-bool" => builtin_to_bool(args, assign_to, ctx),
        "to-json" => builtin::str_list::builtin_to_json(args, assign_to, ctx),
        "str.lower" => builtin::str_list::builtin_str_lower(args, assign_to, ctx),
        "str.trim" => builtin::str_list::builtin_str_trim(args, assign_to, ctx),
        "str.contains" => builtin::str_list::builtin_str_contains(args, assign_to, ctx),
        "str.split" => builtin::str_list::builtin_str_split(args, assign_to, ctx),
        "str.join" => builtin::str_list::builtin_str_join(args, assign_to, ctx),
        "list.sort-by" => builtin::str_list::builtin_list_sort_by(args, assign_to, ctx),
        "list.slice" => builtin::str_list::builtin_list_slice(args, assign_to, ctx),
        "list.map" => builtin::str_list::builtin_list_map(args, assign_to, ctx),
        "uuid.v4" | "uuid" => builtin_uuid_v4(args, assign_to, ctx),
        "now" => builtin_now(args, assign_to, ctx),
        "summarize" => builtin::summarize::builtin_summarize(args, ctx, assign_to),
        #[cfg(not(target_arch = "wasm32"))]
        "ws.id" => builtin_ws_id(ctx, assign_to).await,
        #[cfg(not(target_arch = "wasm32"))]
        "ws.send" => builtin_ws_send(args, ctx).await,
        #[cfg(not(target_arch = "wasm32"))]
        "ws.broadcast" | "broadcast-websocket" => builtin_ws_broadcast(args, ctx).await,
        "return" => {
            if args.is_empty() {
                log(LogLevel::Error, "return: missing return value");
                BuiltinResult::Error("missing value".to_string())
            } else {
                if args.len() >= 3 && &args[1] == "as" {
                    let output_type = &args[2];
                    if output_type == "xml" {
                        let val = ctx
                            .get(args[0].as_str())
                            .map_or("".to_string(), |v| json_to_xml(v, "root"));
                        return BuiltinResult::Respond(200, val);
                    } else {
                        return BuiltinResult::Respond(
                            400,
                            format!("return: unsupported output type {}", output_type),
                        );
                    }
                }

                let val = ctx.get(args[0].as_str());
                match val {
                    Some(v) => {
                        if v.is_object() || v.is_array() {
                            BuiltinResult::Respond(
                                200,
                                serde_json::to_string(v).unwrap_or_default(),
                            )
                        } else {
                            BuiltinResult::Respond(200, v.to_string())
                        }
                    }
                    None => BuiltinResult::Respond(200, "".to_string()),
                }
            }
        }
        "#" => {
            // Comment, do nothing
            log(LogLevel::Debug, &format!("[COMMENT] {}", args.join(" ")));
            BuiltinResult::Ok
        }
        _ => {
            if ctx.get(name).is_none() {
                log(LogLevel::Error, &format!("unknown builtin: {}", name));
                #[cfg(not(target_arch = "wasm32"))]
                if crate::cli::testing::strict_commands()
                    || crate::native::dispatch::strict_commands()
                    || (name.contains('.') && !args.is_empty())
                {
                    return BuiltinResult::Error(format!("Unknown builtin: {name}"));
                }
            }
            BuiltinResult::Ok
        }
    }
}
