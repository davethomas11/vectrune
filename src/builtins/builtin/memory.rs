use crate::builtins::{BuiltinResult, Context, LAST_EXEC_RESULT};
use crate::core::resolve_path;
use crate::memory::{init_memory_backend, MemoryBackendRef};
use crate::util::{log, LogLevel};
use serde_json::Value;
use std::borrow::Cow;
use std::time::Duration;
use tokio::sync::OnceCell;

static MEMORY_BACKEND: OnceCell<MemoryBackendRef> = OnceCell::const_new();
const KEY_FROM_CONTEXT: &str = "--key-from-context";
const TTL_FLAG: &str = "--ttl";

#[derive(Default)]
struct MemoryFlags {
    from_context: bool,
    ttl: Option<Duration>,
}

fn parse_ttl_seconds(token: &str, ctx: &Context) -> Result<Duration, String> {
    let seconds = if let Some(Value::Number(num)) = resolve_path(ctx, token, None) {
        num.as_f64()
    } else {
        token.parse::<f64>().ok()
    };
    let Some(seconds) = seconds else {
        return Err(format!(
            "--ttl value '{token}' must be a positive number of seconds"
        ));
    };
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(format!("--ttl value '{token}' must be greater than zero"));
    }
    Duration::try_from_secs_f64(seconds)
        .map_err(|_| format!("--ttl value '{token}' is out of range"))
}

fn parse_memory_flags(
    command: &str,
    flags: &[String],
    allow_ttl: bool,
    ctx: &Context,
) -> Result<MemoryFlags, String> {
    let mut parsed = MemoryFlags::default();
    let mut i = 0;
    while i < flags.len() {
        match flags[i].as_str() {
            KEY_FROM_CONTEXT => {
                if parsed.from_context {
                    return Err(format!("{command}: duplicate {KEY_FROM_CONTEXT} flag"));
                }
                parsed.from_context = true;
                i += 1;
            }
            TTL_FLAG => {
                if !allow_ttl {
                    return Err(format!("{command}: {TTL_FLAG} is not supported"));
                }
                if parsed.ttl.is_some() {
                    return Err(format!("{command}: duplicate {TTL_FLAG} flag"));
                }
                let Some(value) = flags.get(i + 1) else {
                    return Err(format!(
                        "{command}: {TTL_FLAG} requires a duration in seconds"
                    ));
                };
                parsed.ttl = Some(parse_ttl_seconds(value, ctx)?);
                i += 2;
            }
            other => {
                return Err(format!("{command}: unexpected argument '{other}'"));
            }
        }
    }
    Ok(parsed)
}

fn resolve_key<'a>(
    key: &'a str,
    from_context: bool,
    ctx: &Context,
) -> Result<Cow<'a, str>, String> {
    if !from_context {
        return Ok(Cow::Borrowed(key));
    }
    match resolve_path(ctx, key, None) {
        Some(Value::String(value)) if !value.is_empty() => Ok(Cow::Owned(value)),
        _ => Err(format!(
            "Memory key path '{key}' must resolve to a nonempty string"
        )),
    }
}

fn resolve_value(token: &str, ctx: &Context) -> Value {
    match ctx.get(token) {
        Some(v) => v.clone(),
        None => Value::String(token.into()),
    }
}

fn resolve_cas_expected(token: &str, ctx: &Context) -> Value {
    match ctx.get(token) {
        Some(v) => v.clone(),
        None if token == "null" => Value::Null,
        None => Value::String(token.into()),
    }
}

async fn get_backend() -> &'static MemoryBackendRef {
    MEMORY_BACKEND
        .get_or_init(|| async { init_memory_backend().await })
        .await
}

pub async fn builtin_clear_memory(
    args: &[String],
    _ctx: &mut crate::builtins::Context,
) -> BuiltinResult {
    if let Some(extra) = args.first() {
        return BuiltinResult::Error(format!("memory.clear: unexpected argument '{extra}'"));
    }
    let backend = get_backend().await;
    backend.clear().await;
    BuiltinResult::Ok
}

pub async fn builtin_del_memory(
    args: &[String],
    ctx: &mut crate::builtins::Context,
) -> BuiltinResult {
    if args.is_empty() {
        log(LogLevel::Error, "del-memory: missing key argument");
        return BuiltinResult::Error("missing key argument".to_string());
    }
    let flags = match parse_memory_flags("memory.del", &args[1..], false, ctx) {
        Ok(flags) => flags,
        Err(error) => return BuiltinResult::Error(error),
    };
    let key = match resolve_key(&args[0], flags.from_context, ctx) {
        Ok(key) => key,
        Err(error) => return BuiltinResult::Error(error),
    };
    let backend = get_backend().await;
    backend.delete(&key).await;
    BuiltinResult::Ok
}

pub async fn builtin_set_memory(args: &[String], ctx: &mut Context) -> BuiltinResult {
    if args.is_empty() {
        log(LogLevel::Error, "set-memory: missing key argument");
        return BuiltinResult::Error("missing key argument".to_string());
    }
    let (value_str, flag_slice, explicit_value) = if args.len() == 1 {
        (&args[0], &args[1..], false)
    } else if args[1] == KEY_FROM_CONTEXT || args[1] == TTL_FLAG {
        (&args[0], &args[1..], false)
    } else {
        (&args[1], &args[2..], true)
    };
    let flags = match parse_memory_flags("memory.set", flag_slice, true, ctx) {
        Ok(flags) => flags,
        Err(error) => return BuiltinResult::Error(error),
    };
    if flags.from_context && !explicit_value {
        return BuiltinResult::Error(
            "memory.set: --key-from-context requires an explicit value".to_string(),
        );
    }
    let key = match resolve_key(&args[0], flags.from_context, ctx) {
        Ok(key) => key,
        Err(error) => return BuiltinResult::Error(error),
    };
    let value = resolve_value(value_str, ctx);
    let backend = get_backend().await;

    // Get old value for signal
    let old_value = backend.get(&key).await;

    // Set new value
    backend.set_with_ttl(&key, value.clone(), flags.ttl).await;

    // NEW: Emit signal to hooks (if hook registry is available in context)
    // Note: Hook registry integration requires passing it through context or app state
    // For now, this is a placeholder that can be extended once HookRegistry
    // is integrated into the request context
    log(
        LogLevel::Debug,
        &format!(
            "set-memory: key='{}' old={:?} new={:?}",
            key,
            old_value
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".to_string()),
            value.to_string()
        ),
    );

    ctx.insert(LAST_EXEC_RESULT.to_string(), value);
    BuiltinResult::Ok
}

pub async fn builtin_get_memory(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    if args.is_empty() {
        log(LogLevel::Error, "get-memory: missing key argument");
        return BuiltinResult::Error("missing key argument".to_string());
    }
    let flags = match parse_memory_flags("memory.get", &args[1..], false, ctx) {
        Ok(flags) => flags,
        Err(error) => return BuiltinResult::Error(error),
    };
    let key = match resolve_key(&args[0], flags.from_context, ctx) {
        Ok(key) => key,
        Err(error) => return BuiltinResult::Error(error),
    };
    let backend = get_backend().await;
    match backend.get(&key).await {
        Some(value) => {
            if let Some(var_name) = assign_to {
                ctx.insert(var_name.to_string(), value.clone());
            }
            ctx.insert(LAST_EXEC_RESULT.to_string(), value);
            BuiltinResult::Ok
        }
        None => {
            log(LogLevel::Warn, "get-memory: key not found");
            BuiltinResult::Ok
        }
    }
}

pub async fn builtin_push_memory(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    if args.len() < 2 {
        return BuiltinResult::Error("memory.push: missing key or value argument".to_string());
    }
    let flags = match parse_memory_flags("memory.push", &args[2..], true, ctx) {
        Ok(flags) => flags,
        Err(error) => return BuiltinResult::Error(error),
    };
    let key = match resolve_key(&args[0], flags.from_context, ctx) {
        Ok(key) => key,
        Err(error) => return BuiltinResult::Error(error),
    };
    let value = resolve_value(&args[1], ctx);
    let backend = get_backend().await;
    match backend.push(&key, value, flags.ttl).await {
        Ok(updated) => {
            if let Some(var_name) = assign_to {
                ctx.insert(var_name.to_string(), updated.clone());
            }
            ctx.insert(LAST_EXEC_RESULT.to_string(), updated);
            BuiltinResult::Ok
        }
        Err(error) => BuiltinResult::Error(error),
    }
}

pub async fn builtin_cas_memory(
    args: &[String],
    assign_to: Option<&str>,
    ctx: &mut Context,
) -> BuiltinResult {
    if args.len() < 3 {
        return BuiltinResult::Error("memory.cas: requires <key> <expected> <new>".to_string());
    }
    let flags = match parse_memory_flags("memory.cas", &args[3..], true, ctx) {
        Ok(flags) => flags,
        Err(error) => return BuiltinResult::Error(error),
    };
    let key = match resolve_key(&args[0], flags.from_context, ctx) {
        Ok(key) => key,
        Err(error) => return BuiltinResult::Error(error),
    };
    let expected = resolve_cas_expected(&args[1], ctx);
    let new_value = resolve_value(&args[2], ctx);
    let backend = get_backend().await;
    let swapped = Value::Bool(
        backend
            .compare_and_set(&key, &expected, new_value, flags.ttl)
            .await,
    );
    if let Some(var_name) = assign_to {
        ctx.insert(var_name.to_string(), swapped.clone());
    }
    ctx.insert(LAST_EXEC_RESULT.to_string(), swapped);
    BuiltinResult::Ok
}

pub async fn set_memory(key: &str, value: Value) {
    let backend = get_backend().await;
    backend.set(key, value).await;
}

pub async fn get_memory_value(key: &str) -> Option<Value> {
    let backend = get_backend().await;
    backend.get(key).await
}
