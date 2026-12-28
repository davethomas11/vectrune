use crate::builtins::{call_builtin, BuiltinResult, Context, LAST_EXEC_RESULT};
use crate::rune_ast::{RuneDocument, Section, Value};
use crate::rune_parser::ParsedLine;
use crate::util::{log, LogLevel};
pub use http::StatusCode;

use crate::arithmetic::eval_arithmetic;
#[cfg(not(target_arch = "wasm32"))]
use axum::{http::Request, middleware::Next, response::Response};
#[cfg(not(target_arch = "wasm32"))]
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

const MAX_LOOP_ITERATIONS: usize = 100_000;

#[cfg(not(target_arch = "wasm32"))]
pub mod strict_steps;

#[derive(Clone)]
pub struct AppState {
    pub doc: Arc<RuneDocument>,
    pub schemas: Arc<HashMap<String, Section>>, // For @Schema
    pub data_sources: Arc<HashMap<String, Section>>, // For @Datasource
    pub path: PathBuf,                          // Path to the rune document
}

#[derive(Default, Debug)]
pub struct ExecutionContext {
    pub vars: HashMap<String, serde_json::Value>,
    pub memory: HashMap<String, serde_json::Value>,
}

pub fn get_app_type(doc: &RuneDocument) -> Option<String> {
    for section in &doc.sections {
        if section.path.first().map(|s| s.as_str()) == Some("App") {
            if let Some(Value::String(app_type)) = section.kv.get("type") {
                return Some(app_type.clone());
            }
        }
    }
    None
}

pub fn extract_schemas(doc: &RuneDocument) -> HashMap<String, Section> {
    let mut schemas = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(|s| s.as_str()) == Some("Schema") {
            if let Some(name) = section.path.get(1) {
                schemas.insert(name.clone(), section.clone());
            }
        }
    }
    schemas
}

pub fn extract_data_sources(doc: &RuneDocument) -> HashMap<String, Section> {
    let mut data_sources = HashMap::new();
    for section in &doc.sections {
        if section
            .path
            .first()
            .is_some_and(|s| matches!(s.as_str(), "DataSource" | "Datasource"))
        {
            if let Some(name) = section.path.get(1) {
                data_sources.insert(name.clone(), section.clone());
            }
        }
    }
    data_sources
}

fn values_sections(doc: &RuneDocument) -> impl Iterator<Item = &Section> {
    doc.sections
        .iter()
        .filter(|section| section.path.len() == 1 && section.path[0] == "Values")
}

/// Copies `@Values` into the context. Called on every step run so request data
/// (body, path params) can never shadow a declared value.
pub fn seed_values(doc: &RuneDocument, ctx: &mut Context) {
    for section in values_sections(doc) {
        for (name, value) in &section.kv {
            ctx.insert(name.clone(), value.to_json());
        }
    }
}

pub(crate) fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn is_value_name(doc: &RuneDocument, ident: &str) -> bool {
    let root = ident
        .split(|c| c == '.' || c == '[')
        .next()
        .unwrap_or("")
        .trim();
    values_sections(doc).any(|section| section.kv.contains_key(root))
}

#[allow(dead_code)]
pub fn extract_auth_configs(doc: &RuneDocument) -> HashMap<String, Section> {
    let mut auths = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(|s| s.as_str()) == Some("Authentication") {
            if let Some(name) = section.path.get(1) {
                auths.insert(name.clone(), section.clone());
            }
        }
    }
    auths
}

// Helper to resolve simple literals and dotted paths in context
pub fn split_path_parts(ident: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current_part = String::new();
    let mut in_bracket = false;

    for c in ident.chars() {
        if c == '[' {
            if !current_part.is_empty() {
                parts.push(current_part.clone());
                current_part.clear();
            }
            in_bracket = true;
        } else if c == ']' {
            parts.push(format!("[{}]", current_part.trim()));
            current_part.clear();
            in_bracket = false;
        } else if c == '.' && !in_bracket {
            if !current_part.is_empty() {
                parts.push(current_part.clone());
                current_part.clear();
            }
        } else {
            current_part.push(c);
        }
    }

    if !current_part.is_empty() {
        parts.push(current_part);
    }

    parts
}

fn json_value_to_lookup_key(value: &serde_json::Value) -> String {
    // Numeric literals resolve as f64; array index 0 must stay "0", not "0.0".
    if let Some(number) = value.as_f64() {
        if number.fract() == 0.0 {
            return format!("{number:.0}");
        }
    }
    value
        .as_str()
        .map(ToString::to_string)
        .unwrap_or_else(|| value.to_string())
}

pub fn resolve_path(
    ctx: &Context,
    ident: &str,
    it: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    if ident.contains("[]") {
        return crate::object_syntax::evaluate(ident, &|name| resolve_path(ctx, name, it)).ok();
    }
    // literals
    if ident == "null" {
        return Some(serde_json::Value::Null);
    }
    if ident == "true" {
        return Some(serde_json::Value::Bool(true));
    }
    if ident == "false" {
        return Some(serde_json::Value::Bool(false));
    }
    if ident.starts_with('"') && ident.ends_with('"') && ident.len() >= 2 {
        return Some(serde_json::Value::String(
            ident[1..ident.len() - 1].to_string(),
        ));
    }
    if let Ok(n) = ident.parse::<f64>() {
        return Some(serde_json::Value::from(n));
    }

    let parts = split_path_parts(ident);
    if parts.is_empty() {
        return None;
    }

    let mut current: Option<serde_json::Value> = None;
    let mut start_index = 0usize;

    for prefix_len in (1..=parts.len()).rev() {
        let prefix = parts[..prefix_len].join(".");
        if prefix == "it" {
            current = it.cloned();
            start_index = prefix_len;
            break;
        }
        if let Some(val) = ctx.get(&prefix) {
            current = Some(val.clone());
            start_index = prefix_len;
            break;
        }
    }

    if current.is_none() {
        let first = &parts[0];
        if first == "it" {
            current = it.cloned();
            start_index = 1;
        } else if let Some(serde_json::Value::Object(map)) = ctx.get("path.params") {
            if let Some(v) = map.get(first) {
                current = Some(v.clone());
                start_index = 1;
            }
        }
    }

    if start_index >= parts.len() {
        return current;
    }

    for key in parts.iter().skip(start_index) {
        if key.starts_with('[') && key.ends_with(']') {
            let inner_expr = &key[1..key.len() - 1];
            // Resolve the inner expression (could be a variable or a literal)
            let resolved_key = resolve_path(ctx, inner_expr, it)?;
            let key_str = json_value_to_lookup_key(&resolved_key);

            match current.take() {
                Some(serde_json::Value::Object(m)) => current = m.get(&key_str).cloned(),
                Some(serde_json::Value::Array(a)) => {
                    if let Ok(idx) = key_str.parse::<usize>() {
                        current = a.get(idx).cloned();
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        } else {
            match current.take() {
                Some(serde_json::Value::Object(m)) => current = m.get(key).cloned(),
                Some(serde_json::Value::Array(a)) if key == "length" => {
                    current = Some(serde_json::Value::from(a.len()));
                }
                _ => return None,
            }
        }
    }
    current
}

// support ==, !=, >, <, >=, <= with loose numeric equality
pub(crate) fn loose_cmp(
    a: &serde_json::Value,
    b: &serde_json::Value,
) -> Option<std::cmp::Ordering> {
    use serde_json::Value::*;
    match (a, b) {
        (Number(na), Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(na), Some(nb)) => na.partial_cmp(&nb),
            _ => None,
        },
        (String(sa), String(sb)) => {
            if let (Ok(na), Ok(nb)) = (sa.parse::<f64>(), sb.parse::<f64>()) {
                na.partial_cmp(&nb)
            } else {
                sa.partial_cmp(sb)
            }
        }
        (Number(na), String(sb)) => {
            if let Ok(nb) = sb.parse::<f64>() {
                na.as_f64().and_then(|na| na.partial_cmp(&nb))
            } else {
                None
            }
        }
        (String(sa), Number(nb)) => {
            if let Ok(na) = sa.parse::<f64>() {
                nb.as_f64().and_then(|nb| na.partial_cmp(&nb))
            } else {
                None
            }
        }
        (Bool(ba), Bool(bb)) => ba.partial_cmp(bb),
        (Null, Null) => Some(std::cmp::Ordering::Equal),
        _ => {
            if a == b {
                Some(std::cmp::Ordering::Equal)
            } else {
                None
            }
        }
    }
}

fn strip_outer_parens(mut expr: &str) -> &str {
    loop {
        let trimmed = expr.trim();
        if !(trimmed.starts_with('(') && trimmed.ends_with(')')) {
            return trimmed;
        }
        let tokens = crate::rune_parser::expression_tokens(trimmed);
        if tokens.len() < 2 || tokens[0] != "(" || *tokens.last().unwrap() != ")" {
            return trimmed;
        }
        let mut depth = 0usize;
        let mut wraps_all = true;
        for (index, token) in tokens.iter().enumerate() {
            match *token {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 && index + 1 < tokens.len() {
                wraps_all = false;
                break;
            }
        }
        if wraps_all && depth == 0 {
            expr = &trimmed[1..trimmed.len() - 1];
        } else {
            return trimmed;
        }
    }
}

fn split_top_level_operator<'a>(
    expr: &'a str,
    operators: &[&str],
) -> Option<(&'a str, &'a str, &'a str)> {
    let mut rest = expr;
    let mut depth = 0usize;
    let mut previous = "";
    for token in crate::rune_parser::expression_tokens(expr) {
        rest = rest.trim_start();
        let offset = expr.len() - rest.len();
        rest = &rest[token.len()..];
        // A name after a dot is a field, so `a.or == 1` is not split.
        let field = std::mem::replace(&mut previous, token) == ".";
        match token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ if depth == 0 && !field && operators.contains(&token) => {
                let left = expr[..offset].trim_end();
                let right = rest.trim_start();
                if !left.is_empty() && !right.is_empty() {
                    return Some((left, token, right));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_comparison(expr: &str) -> Option<(&str, &str, &str)> {
    split_top_level_operator(expr, &["===", "!==", "==", "!=", ">=", "<=", ">", "<"])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn tiny_numeric_condition(expr: &str) -> Option<(&str, &str, &str, f64)> {
    let (lhs, operator, rhs) = split_comparison(strip_outer_parens(expr))?;
    let (local, field) = lhs.split_once('.')?;
    let identifier = |text: &str| {
        let mut bytes = text.bytes();
        bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    };
    let threshold = rhs.parse::<f64>().ok()?;
    (identifier(local)
        && identifier(field)
        && threshold.is_finite()
        && !matches!(operator, "===" | "!=="))
    .then_some((local, field, operator, threshold))
}

fn comparison_operand(ctx: &Context, source: &str, it: Option<&JsonValue>) -> Option<JsonValue> {
    if let Some(value) = resolve_path(ctx, source, it) {
        return Some(value);
    }
    match crate::object_syntax::CompiledExpression::compile(source) {
        Ok(expression) if expression.is_arithmetic() => expression
            .evaluate(&|name| resolve_path(ctx, name, it))
            .ok()
            .filter(JsonValue::is_number),
        // A plain unresolved path can still be compared with null.
        _ => Some(JsonValue::Null),
    }
}

pub fn eval_condition(ctx: &Context, expr: &str, it: Option<&JsonValue>) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};

    let trimmed = strip_outer_parens(expr);
    if trimmed.is_empty() {
        return false;
    }
    if let Some((left, _, right)) = split_top_level_operator(trimmed, &["or", "||"]) {
        return eval_condition(ctx, left, it) || eval_condition(ctx, right, it);
    }
    if let Some((left, _, right)) = split_top_level_operator(trimmed, &["and", "&&"]) {
        return eval_condition(ctx, left, it) && eval_condition(ctx, right, it);
    }
    if trimmed.starts_with('!') && !trimmed.starts_with("!=") {
        return !eval_condition(ctx, trimmed[1..].trim(), it);
    }
    if let Some(rest) = trimmed.strip_prefix("not") {
        if rest.starts_with(|c: char| c.is_whitespace() || c == '(') {
            return !eval_condition(ctx, rest.trim(), it);
        }
    }
    if let Some((left, operator, right)) = split_comparison(trimmed) {
        let Some(left) = comparison_operand(ctx, left, it) else {
            return false;
        };
        let Some(right) = comparison_operand(ctx, right, it) else {
            return false;
        };
        let ordering = loose_cmp(&left, &right);
        return match operator {
            "===" => crate::equality::strict_eq(&left, &right),
            "!==" => !crate::equality::strict_eq(&left, &right),
            "==" => ordering == Some(Equal),
            "!=" => ordering != Some(Equal),
            ">=" => matches!(ordering, Some(Greater | Equal)),
            "<=" => matches!(ordering, Some(Less | Equal)),
            ">" => ordering == Some(Greater),
            "<" => ordering == Some(Less),
            _ => unreachable!("comparison splitter returns only comparison operators"),
        };
    }
    // `<lhs> contains <rhs>` — string substring test
    if let Some((lhs, _, rhs)) = split_top_level_operator(trimmed, &["contains"]) {
        let lv = resolve_path(ctx, lhs, it).unwrap_or(serde_json::Value::Null);
        let rv = resolve_path(ctx, rhs, it).unwrap_or(serde_json::Value::Null);
        let lstr = match &lv {
            serde_json::Value::String(s) => s.to_lowercase(),
            other => serde_json::to_string(other)
                .unwrap_or_default()
                .to_lowercase(),
        };
        let rstr = match &rv {
            serde_json::Value::String(s) => s.to_lowercase(),
            other => serde_json::to_string(other)
                .unwrap_or_default()
                .to_lowercase(),
        };
        return lstr.contains(&rstr);
    }
    match resolve_path(ctx, trimmed, it) {
        Some(JsonValue::Bool(value)) => value,
        Some(JsonValue::Number(value)) => value.as_f64().unwrap_or(0.0) != 0.0,
        Some(JsonValue::String(value)) => !value.is_empty(),
        Some(JsonValue::Array(value)) => !value.is_empty(),
        Some(JsonValue::Object(value)) => !value.is_empty(),
        Some(JsonValue::Null) | None => false,
    }
}

/// A step sequence's explicit control flow before HTTP response conversion.
#[derive(Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Completed,
    Responded(u16, String),
    Failed(String),
}

impl StepOutcome {
    fn into_response(self) -> Option<(u16, String)> {
        match self {
            Self::Completed => None,
            Self::Responded(code, message) => Some((code, message)),
            Self::Failed(message) => Some((500, message)),
        }
    }
}

/// Executes steps without treating the final value as an HTTP response.
///
/// This is an experimental control-flow primitive, not a reliable background
/// job or message acknowledgement contract: some existing builtins and
/// expression helpers still conceal errors. See `execute_steps_inner` for the
/// existing HTTP-oriented behavior.
pub async fn execute_steps_outcome(
    state: AppState,
    steps: &[Value],
    ctx: &mut Context,
) -> StepOutcome {
    let mut loop_budget = MAX_LOOP_ITERATIONS;
    execute_steps_outcome_inner(state, steps, ctx, &mut loop_budget)
        .await
        .unwrap_or(StepOutcome::Completed)
}

pub async fn execute_steps_inner(
    state: AppState,
    steps: &[Value],
    ctx: &mut Context,
) -> Option<(u16, String)> {
    match execute_steps_outcome(state, steps, ctx).await {
        StepOutcome::Completed => resolve_last_response(steps, ctx),
        outcome => outcome.into_response(),
    }
}

fn execute_steps_outcome_inner<'a>(
    state: AppState,
    steps: &'a [Value],
    ctx: &'a mut Context,
    loop_budget: &'a mut usize,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<StepOutcome>> + Send + 'a>> {
    Box::pin(async move {
    seed_values(&state.doc, ctx);
    let mut last_if_matched: Option<bool> = None;
    for step in steps {
        match step {
            Value::String(s) => {
                last_if_matched = None;
                let step_str = s.trim();
                #[cfg(not(target_arch = "wasm32"))]
                crate::cli::testing::trace_step(step_str);
                log(
                    LogLevel::Debug,
                    &format!("execute_steps_inner: processing step='{}'", step_str),
                );
                if let Some((var, op, rhs)) = find_compound_assignment(step_str) {
                    if var.contains("[]")
                        && matches!(
                            crate::object_syntax::assignment_path(var, &|name| resolve_path(
                                ctx, name, None
                            )),
                            Ok(None)
                        )
                    {
                        continue;
                    }
                    let existing = resolve_path(ctx, var, None);
                    if op == '+' && existing.as_ref().is_some_and(|v| v.is_string()) {
                        let rhs_val = resolve_path(ctx, rhs, None).unwrap_or_else(|| {
                            serde_json::Value::String(rhs.trim_matches('"').to_string())
                        });
                        let mut combined = existing.unwrap().as_str().unwrap_or("").to_string();
                        if let Some(rs) = rhs_val.as_str() {
                            combined.push_str(rs);
                        } else {
                            combined.push_str(&rhs_val.to_string());
                        }
                        if is_value_name(&state.doc, var.split(['.', '[']).next().unwrap_or(var)) {
                            return Some(StepOutcome::Failed(format!(
                                "cannot assign to '{}': names declared in @Values are read-only",
                                var
                            )));
                        }
                        mutate_path(ctx, var, serde_json::Value::String(combined));
                    } else {
                        let expanded = format!("{} {} ({})", var, op, rhs);
                        if let Some(resp) = handle_assignment(&state, ctx, var, &expanded).await {
                            return Some(resp);
                        }
                    }
                } else if let Some(eq_pos) = find_assignment_equals(step_str) {
                    let (var, cmd) = step_str.split_at(eq_pos);
                    let var = var.trim();
                    let cmd = cmd[1..].trim();
                    log(
                        LogLevel::Debug,
                        &format!("Handling assignment - var: '{}', cmd: '{}'", var, cmd),
                    );
                    if let Some(resp) = handle_assignment(&state, ctx, var, cmd).await {
                        return Some(resp);
                    }
                } else {
                    log(
                        LogLevel::Debug,
                        &format!("Handling plain cmd - step: '{}'", step_str),
                    );
                    if let Some(resp) = handle_plain_command(&state, ctx, step_str).await {
                        return Some(resp);
                    }
                }
            }
            Value::Map(m) => {
                log(
                    LogLevel::Debug,
                    &format!("Handling conditional block - block: {:#?}", m),
                );
                if let Some(resp) =
                    handle_conditional_block(&state, m, ctx, &mut last_if_matched, loop_budget)
                        .await
                {
                    return Some(resp);
                }
            }
            _ => {
                last_if_matched = None;
            }
        }
    }

    None
    })
}

pub fn mutate_path(ctx: &mut Context, ident: &str, new_val: serde_json::Value) -> bool {
    let raw_parts = if ident.contains("[]") {
        match crate::object_syntax::assignment_path(ident, &|name| resolve_path(ctx, name, None)) {
            Ok(Some(parts)) => parts,
            _ => return false,
        }
    } else {
        split_path_parts(ident)
    };
    let mut parts = Vec::with_capacity(raw_parts.len());

    for part in raw_parts {
        if part.starts_with('[') && part.ends_with(']') {
            let inner_expr = &part[1..part.len() - 1];
            let resolved_key = resolve_path(ctx, inner_expr, None)
                .map(|v| json_value_to_lookup_key(&v))
                .unwrap_or_else(|| inner_expr.trim_matches('"').to_string());
            parts.push(resolved_key);
        } else {
            parts.push(part);
        }
    }

    if parts.is_empty() {
        return false;
    }

    let first = parts[0].clone();
    if parts.len() == 1 {
        ctx.insert(first, new_val);
        return true;
    }

    // Traverse to the parent of the last part
    let mut current = if let Some(val) = ctx.get_mut(&first) {
        val
    } else {
        return false;
    };

    for j in 1..parts.len() - 1 {
        let key = &parts[j];
        match current {
            serde_json::Value::Object(m) => {
                if !m.contains_key(key) {
                    return false;
                }
                current = m.get_mut(key).unwrap();
            }
            serde_json::Value::Array(a) => {
                if let Ok(idx) = key.parse::<usize>() {
                    if idx >= a.len() {
                        return false;
                    }
                    current = &mut a[idx];
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }

    // Apply the final part
    let last_key = &parts[parts.len() - 1];
    match current {
        serde_json::Value::Object(m) => {
            m.insert(last_key.clone(), new_val);
            true
        }
        serde_json::Value::Array(a) => {
            if let Ok(idx) = last_key.parse::<usize>() {
                if idx < a.len() {
                    a[idx] = new_val;
                    true
                } else if idx == a.len() {
                    a.push(new_val);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        _ => false,
    }
}

fn is_purely_arithmetic_expression(expr: &str) -> bool {
    !expr.is_empty()
        && expr
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c.is_whitespace() || "+-*/()".contains(c))
}

fn pure_arithmetic_value(expr: &str) -> Option<serde_json::Value> {
    let result = eval_arithmetic(expr).ok()?;
    Some(if can_cast_to_i64(result) {
        serde_json::Value::from(result as i64)
    } else {
        serde_json::Value::from(result)
    })
}

fn resolve_simple_assignment(ctx: &Context, source: &str) -> Option<serde_json::Value> {
    if is_purely_arithmetic_expression(source) {
        if let Some(value) = pure_arithmetic_value(source) {
            return Some(value);
        }
    }
    resolve_path(ctx, source, None)
}

fn json_value_as_f64(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.parse::<f64>().ok(),
        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn is_bare_identifier_operand(operand: &str) -> bool {
    !operand.is_empty()
        && !operand.chars().any(char::is_whitespace)
        && operand
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
}

fn find_top_level_arithmetic_operator(expr: &str, require_spacing: bool) -> Option<(usize, char)> {
    let mut depth = 0usize;
    let mut prev_non_ws: Option<char> = None;
    let mut quoted = false;
    let mut escaped = false;

    for (idx, ch) in expr.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        if ch == '"' {
            quoted = true;
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '+' | '-' | '*' | '/' if depth == 0 => {
                let before = expr[..idx].chars().next_back();
                let after = expr[idx + ch.len_utf8()..].chars().next();
                let spaced = before.is_some_and(char::is_whitespace)
                    && after.is_some_and(char::is_whitespace);
                let is_unary_sign = matches!(ch, '+' | '-')
                    && prev_non_ws.map(|c| "+-*/(".contains(c)).unwrap_or(true);
                let is_hyphenated_identifier = ch == '-'
                    && before.is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && after.is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
                if (!require_spacing || spaced) && !is_unary_sign && !is_hyphenated_identifier {
                    return Some((idx, ch));
                }
            }
            _ => {}
        }

        if !ch.is_whitespace() {
            prev_non_ws = Some(ch);
        }
    }

    None
}

async fn resolve_numeric_operand(
    state: &AppState,
    ctx: &mut Context,
    operand: &str,
    temp_label: &str,
) -> Result<Option<f64>, StepOutcome> {
    let operand = operand.trim();
    if operand.is_empty() {
        return Ok(None);
    }

    if let Ok(n) = operand.parse::<f64>() {
        return Ok(Some(n));
    }

    if let Some(value) = resolve_path(ctx, operand, None) {
        if let Some(n) = json_value_as_f64(&value) {
            return Ok(Some(n));
        }
    }

    if is_purely_arithmetic_expression(operand) {
        return Ok(eval_arithmetic(operand).ok());
    }

    if is_bare_identifier_operand(operand) {
        return Ok(None);
    }

    let parts: Vec<String> = operand.split_whitespace().map(|s| s.to_string()).collect();
    if parts.is_empty() {
        return Ok(None);
    }

    if !is_known_command_name(ctx, &parts[0]) {
        return Ok(None);
    }
    let mut index = ctx.len();
    let temp_var = loop {
        let candidate = format!("___arith_operand_{}_{}___", temp_label, index);
        if !ctx.contains_key(&candidate) {
            break candidate;
        }
        index += 1;
    };
    let res = call_builtin(&parts[0], &parts[1..], ctx, state, Some(temp_var.as_str())).await;
    match res {
        BuiltinResult::Ok => {
            let numeric = ctx.get(&temp_var).and_then(json_value_as_f64);
            ctx.remove(&temp_var);
            match numeric {
                Some(value) => Ok(Some(value)),
                None => Err(StepOutcome::Failed(format!(
                    "Arithmetic operand `{}` did not produce a number",
                    parts[0]
                ))),
            }
        }
        outcome => {
            ctx.remove(&temp_var);
            Err(handle_builtin_result(outcome).expect("non-success builtin result"))
        }
    }
}

/// Dispatches different types of assignments (Object, Arithmetic, Array, or Builtin)
async fn handle_assignment(
    state: &AppState,
    ctx: &mut Context,
    var: &str,
    cmd: &str,
) -> Option<StepOutcome> {
    let var = var
        .strip_prefix("local ")
        .or_else(|| var.strip_prefix("let "))
        .unwrap_or(var)
        .trim();
    let compound = var.chars().last().filter(|c| "+-*/".contains(*c));
    let var = if compound.is_some() {
        var[..var.len() - 1].trim_end()
    } else {
        var
    };
    if is_value_name(&state.doc, var) {
        return Some(StepOutcome::Failed(format!(
            "cannot assign to '{}': names declared in @Values are read-only",
            var
        )));
    }

    if let Some(spec) = cmd.strip_prefix("map ") {
        if compound.is_some() {
            return Some(StepOutcome::Failed(
                "map: compound assignment is not supported".into(),
            ));
        }
        return match crate::builtins::builtin::mapper::execute(spec, ctx, state) {
            Ok(value) => {
                if !mutate_path(ctx, var, value) {
                    return Some(StepOutcome::Failed(format!(
                        "map: cannot assign to `{var}`"
                    )));
                }
                None
            }
            Err(error) => Some(StepOutcome::Failed(error)),
        };
    }

    if let Some(op) = compound {
        if var.contains("[]")
            && matches!(
                crate::object_syntax::assignment_path(var, &|name| resolve_path(ctx, name, None)),
                Ok(None)
            )
        {
            return None;
        }
        return match crate::object_syntax::evaluate(&format!("({var}) {op} ({cmd})"), &|name| {
            resolve_path(ctx, name, None)
        }) {
            Ok(value) => {
                mutate_path(ctx, var, value);
                None
            }
            Err(error) => Some(StepOutcome::Failed(format!(
                "Invalid assignment expression: {error}"
            ))),
        };
    }

    // Portable construction syntax is shared with Rune-Web state and Vect.
    if crate::object_syntax::is_structured(cmd) {
        return match crate::object_syntax::evaluate(cmd, &|name| resolve_path(ctx, name, None)) {
            Ok(value) => {
                mutate_path(ctx, var, value);
                None
            }
            Err(error) => Some(StepOutcome::Failed(format!(
                "Invalid object expression: {error}"
            ))),
        };
    }

    // 2. Arithmetic: var = x + y
    match try_execute_arithmetic(state, ctx, var, cmd).await {
        Ok(Some(result)) => {
            mutate_path(ctx, var, result);
            return None;
        }
        Err(outcome) => return Some(outcome),
        Ok(None) => {}
    }

    if let Some(value) = resolve_path(ctx, cmd, None) {
        mutate_path(ctx, var, value);
        return None;
    }

    // Default: Builtin Function Assignment
    let parts: Vec<String> = cmd.split_whitespace().map(|s| s.to_string()).collect();
    if parts.is_empty() {
        return None;
    }

    let res = call_builtin(&parts[0], &parts[1..], ctx, state, Some(&var.to_string())).await;
    handle_builtin_result(res)
}

/// Handles commands without assignments (e.g., "log hello")
async fn handle_plain_command(
    state: &AppState,
    ctx: &mut Context,
    step: &str,
) -> Option<StepOutcome> {
    let parts: Vec<String> = step.split_whitespace().map(|s| s.to_string()).collect();
    if parts.is_empty() {
        return None;
    }

    if !is_known_command_name(ctx, &parts[0]) {
        match try_execute_arithmetic(state, ctx, LAST_EXEC_RESULT, step).await {
            Ok(Some(_)) => return None,
            Err(outcome) => return Some(outcome),
            Ok(None) => {}
        }
    }

    let res = call_builtin(&parts[0], &parts[1..], ctx, state, None).await;
    handle_builtin_result(res)
}

/// Like execute_steps_inner but does NOT call resolve_last_response at the end.
/// Used for conditional blocks so the outer loop continues after the if-body.
pub(crate) async fn execute_steps_inner_no_fallthrough(
    state: AppState,
    steps: &[Value],
    ctx: &mut Context,
) -> Option<(u16, String)> {
    let mut loop_budget = MAX_LOOP_ITERATIONS;
    execute_steps_outcome_inner(state, steps, ctx, &mut loop_budget)
        .await
        .and_then(StepOutcome::into_response)
}

/// Handles the logic for "if" blocks in the steps
async fn handle_conditional_block(
    state: &AppState,
    map: &HashMap<String, Value>,
    ctx: &mut Context,
    last_if_matched: &mut Option<bool>,
    loop_budget: &mut usize,
) -> Option<StepOutcome> {
    if map.len() == 1 {
        let (k, v) = map.iter().next()?;
        let trimmed_k = k.trim();
        if let Some(header) = trimmed_k.strip_prefix("for ") {
            *last_if_matched = None;
            let Some((bindings, collection)) = header.split_once(" in ") else {
                return Some(StepOutcome::Failed(
                    "invalid for loop: expected `for item in collection`".into(),
                ));
            };
            let names: Vec<_> = bindings.split(',').map(str::trim).collect();
            if names.is_empty()
                || names.len() > 2
                || names.iter().any(|name| !is_identifier(name))
                || names.len() == 2 && names[0] == names[1]
                || names.iter().any(|name| is_value_name(&state.doc, name))
            {
                return Some(StepOutcome::Failed("invalid for loop bindings".into()));
            }
            let Value::List(nested) = v else {
                return Some(StepOutcome::Failed("invalid for loop body".into()));
            };
            let collection = collection.trim();
            let resolved = resolve_path(ctx, collection, None).or_else(|| {
                crate::object_syntax::evaluate(collection, &|name| resolve_path(ctx, name, None))
                    .ok()
            });
            let Some(JsonValue::Array(items)) = resolved else {
                return Some(StepOutcome::Failed("for loop requires an array".into()));
            };
            for (index, item) in items.into_iter().enumerate() {
                if *loop_budget == 0 {
                    return Some(StepOutcome::Failed(
                        "for loop iteration limit exceeded".into(),
                    ));
                }
                *loop_budget -= 1;
                let mut child = ctx.clone();
                child.insert(names[0].to_owned(), item);
                if let Some(index_name) = names.get(1) {
                    child.insert((*index_name).to_owned(), JsonValue::from(index));
                }
                let outcome =
                    execute_steps_outcome_inner(state.clone(), nested, &mut child, loop_budget)
                        .await;
                for (name, value) in ctx.iter_mut() {
                    if !names.contains(&name.as_str()) {
                        if let Some(updated) = child.remove(name) {
                            *value = updated;
                        }
                    }
                }
                if outcome.is_some() {
                    return outcome;
                }
            }
        } else if let Some(cond) = trimmed_k.strip_prefix("if ") {
            if let Value::List(nested) = v {
                let matched = eval_condition(ctx, cond, None);
                *last_if_matched = Some(matched);
                if matched {
                    // Execute nested steps; only propagate if it was an explicit respond/error,
                    // not the implicit end-of-block fallthrough from resolve_last_response.
                    if let Some(resp) =
                        execute_steps_outcome_inner(state.clone(), nested, ctx, loop_budget).await
                    {
                        return Some(resp);
                    }
                }
            }
        } else if let Some(cond) = trimmed_k
            .strip_prefix("else if ")
            .or_else(|| trimmed_k.strip_prefix("elif "))
        {
            if let Value::List(nested) = v {
                if *last_if_matched == Some(false) {
                    let matched = eval_condition(ctx, cond, None);
                    if matched {
                        *last_if_matched = Some(true);
                        if let Some(resp) =
                            execute_steps_outcome_inner(state.clone(), nested, ctx, loop_budget)
                                .await
                        {
                            return Some(resp);
                        }
                    }
                }
            }
        } else if trimmed_k == "else" {
            if let Value::List(nested) = v {
                if *last_if_matched == Some(false) {
                    *last_if_matched = Some(true);
                    if let Some(resp) =
                        execute_steps_outcome_inner(state.clone(), nested, ctx, loop_budget).await
                    {
                        return Some(resp);
                    }
                }
            }
        } else if trimmed_k.starts_with("match ") || trimmed_k.starts_with("switch ") {
            *last_if_matched = None;
            let expr = if let Some(e) = trimmed_k.strip_prefix("match ") {
                e.trim()
            } else {
                trimmed_k
                    .strip_prefix("switch ")
                    .unwrap_or(trimmed_k)
                    .trim()
            };
            let target_val = resolve_path(ctx, expr, None).unwrap_or(serde_json::Value::Null);

            let mut cases: Vec<(String, &[Value])> = Vec::new();
            match v {
                Value::List(list) => {
                    for item in list {
                        if let Value::Map(m) = item {
                            for (pat, steps_val) in m {
                                if let Value::List(steps) = steps_val {
                                    cases.push((pat.trim().to_string(), steps.as_slice()));
                                }
                            }
                        }
                    }
                }
                Value::Map(m) => {
                    for (pat, steps_val) in m {
                        if let Value::List(steps) = steps_val {
                            cases.push((pat.trim().to_string(), steps.as_slice()));
                        }
                    }
                }
                _ => {}
            }

            for (pattern, steps) in cases {
                let pat = pattern.trim();
                let matched = if pat == "else" || pat == "_" || pat == "default" || pat == "*" {
                    true
                } else {
                    let parts: Vec<&str> = pat.split(',').map(str::trim).collect();
                    parts.iter().any(|p| {
                        let case_val = resolve_path(ctx, p, None).unwrap_or_else(|| {
                            if (p.starts_with('"') && p.ends_with('"'))
                                || (p.starts_with('\'') && p.ends_with('\''))
                            {
                                serde_json::Value::String(p[1..p.len() - 1].to_string())
                            } else {
                                serde_json::Value::String(p.to_string())
                            }
                        });
                        loose_cmp(&target_val, &case_val) == Some(std::cmp::Ordering::Equal)
                            || target_val.to_string() == case_val.to_string()
                            || (target_val.is_string() && target_val.as_str() == Some(p))
                    })
                };

                if matched {
                    if let Some(resp) =
                        execute_steps_outcome_inner(state.clone(), steps, ctx, loop_budget).await
                    {
                        return Some(resp);
                    }
                    break;
                }
            }
        }
    }
    None
}

/// Helper to convert BuiltinResult to the standard return tuple
fn handle_builtin_result(res: BuiltinResult) -> Option<StepOutcome> {
    match res {
        BuiltinResult::Ok => None,
        BuiltinResult::Respond(code, msg) => {
            #[cfg(not(target_arch = "wasm32"))]
            if code >= 400 {
                crate::cli::testing::record_error(&msg);
            }
            Some(StepOutcome::Responded(code, msg))
        }
        BuiltinResult::Error(err) => {
            #[cfg(not(target_arch = "wasm32"))]
            crate::cli::testing::record_error(&err);
            Some(StepOutcome::Failed(err))
        }
    }
}

fn find_compound_assignment(s: &str) -> Option<(&str, char, &str)> {
    let mut in_quotes = false;
    let mut escaped = false;
    let bytes = s.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        let c = bytes[i] as char;
        if escaped {
            escaped = false;
            continue;
        }
        if in_quotes && c == '\\' {
            escaped = true;
            continue;
        }
        if c == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes && matches!(c, '+' | '-' | '*' | '/' | '%') && bytes[i + 1] == b'=' {
            let next_after = if i + 2 < bytes.len() {
                bytes[i + 2] as char
            } else {
                '\0'
            };
            if next_after == '=' {
                continue;
            }
            let lhs = s[..i].trim();
            let rhs = s[i + 2..].trim();
            if !lhs.is_empty() && !rhs.is_empty() && !lhs.contains(' ') {
                return Some((lhs, c, rhs));
            }
        }
    }
    None
}

pub(crate) use crate::util::find_assignment_equals;

async fn try_execute_arithmetic(
    state: &AppState,
    ctx: &mut Context,
    var: &str,
    cmd: &str,
) -> Result<Option<serde_json::Value>, StepOutcome> {
    let starts_with_command = cmd
        .split_whitespace()
        .next()
        .is_some_and(|name| is_known_command_name(ctx, name));
    // Find operators in the source. Resolving an argument such as body.response
    // to a negative number must not introduce a subtraction operator.
    let operator = find_top_level_arithmetic_operator(cmd, starts_with_command);
    if starts_with_command && operator.is_none() {
        return Ok(None);
    }
    let mut resolved_cmd = String::new();
    for token in cmd.split_whitespace() {
        // If the token is a math operator or a literal number, keep it
        if ["+", "-", "*", "/", "(", ")"].contains(&token)
            || token.parse::<f64>().is_ok()
            || token.chars().all(|c| c == '(' || c == ')')
        {
            resolved_cmd.push_str(token);
        } else {
            // Try to resolve from context
            if let Some(val) = resolve_path(ctx, token, None) {
                if let Some(n) = val.as_f64() {
                    resolved_cmd.push_str(&n.to_string());
                } else if let Some(n) = val.as_i64() {
                    resolved_cmd.push_str(&n.to_string());
                } else {
                    resolved_cmd.push_str(token);
                }
            } else {
                resolved_cmd.push_str(token);
            }
        }
        resolved_cmd.push(' ');
    }
    let resolved_cmd = resolved_cmd.trim();
    log(
        LogLevel::Debug,
        &format!(
            "try_execute_arithmetic: var={}, resolved_cmd='{}'",
            var, resolved_cmd
        ),
    );

    if !starts_with_command && is_purely_arithmetic_expression(resolved_cmd) {
        log(
            LogLevel::Debug,
            "try_execute_arithmetic: evaluating purely arithmetic expression via eval_arithmetic",
        );
        return if let Some(val) = pure_arithmetic_value(resolved_cmd) {
            ctx.insert(var.to_string(), val.clone());
            Ok(Some(val))
        } else {
            log(
                LogLevel::Debug,
                "try_execute_arithmetic: eval_arithmetic failed",
            );
            Ok(None)
        };
    }

    let Some((op_pos, op)) = operator else {
        return Ok(None);
    };
    let (left_str, right_str) = cmd.split_at(op_pos);
    // Whitespace-delimited operators distinguish command operands from paths,
    // URLs, and hyphenated arguments. Numeric-only expressions use the parser
    // above and retain their existing whitespace-free syntax.
    if (left_str.trim().contains(char::is_whitespace)
        || right_str[op.len_utf8()..]
            .trim()
            .contains(char::is_whitespace))
        && !(left_str.chars().last().is_some_and(char::is_whitespace)
            && right_str[op.len_utf8()..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace))
    {
        return Ok(None);
    }
    let left_str = left_str.trim();
    let right_str = right_str[op.len_utf8()..].trim();

    let Some(left_val) = resolve_numeric_operand(state, ctx, left_str, "left").await? else {
        return Ok(None);
    };
    let Some(right_val) = resolve_numeric_operand(state, ctx, right_str, "right").await? else {
        return Ok(None);
    };

    log(
        LogLevel::Debug,
        &format!(
            "try_execute_arithmetic: left_val={:?}, right_val={:?}",
            left_val, right_val
        ),
    );

    let result = match op {
        '+' => left_val + right_val,
        '-' => left_val - right_val,
        '*' => left_val * right_val,
        '/' => left_val / right_val,
        _ => unreachable!("operator scanner only returns arithmetic operators"),
    };

    let val = if can_cast_to_i64(result) {
        serde_json::Value::from(result as i64)
    } else {
        serde_json::Value::from(result)
    };
    ctx.insert(var.to_string(), val.clone());
    Ok(Some(val))
}

fn can_cast_to_i64(n: f64) -> bool {
    n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64
}

fn is_known_command_name(ctx: &Context, name: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if crate::native::dispatch::is_bound_command(name) || name == "json.store" {
        return true;
    }
    if ctx.contains_key(&format!("func:{}", name)) {
        return true;
    }

    if matches!(
        name,
        "func"
            | "assert"
            | "test-request"
            | "log"
            | "respond"
            | "parse-json"
            | "validate"
            | "verify"
            | "csv.read"
            | "csv.write"
            | "csv.append"
            | "json.read"
            | "datasource"
            | "db"
            | "events"
            | "load-rune"
            | "set-memory"
            | "memory.set"
            | "get-memory"
            | "memory.get"
            | "clear-memory"
            | "memory.clear"
            | "del-memory"
            | "memory.del"
            | "memory.push"
            | "memory.cas"
            | "delete"
            | "is-set"
            | "append"
            | "memory.append"
            | "ws.id"
            | "ws.send"
            | "ws.broadcast"
            | "broadcast-websocket"
            | "return"
            | "#"
            | "to-number"
            | "to-string"
            | "to-bool"
            | "uuid.v4"
            | "uuid"
            | "now"
            | "summarize"
            | "fetch"
            | "fetch-json"
    ) {
        return true;
    }

    if let Some(dot_pos) = name.find('.') {
        let target = &name[..dot_pos];
        let method = &name[dot_pos + 1..];
        return matches!(method, "find" | "find-index" | "max" | "remove")
            && ctx.contains_key(target);
    }

    false
}

/// Check last step for a response
pub fn resolve_last_response(steps: &[Value], ctx: &mut Context) -> Option<(u16, String)> {
    let step = match steps.last() {
        Some(Value::String(step)) => step.trim(),
        _ => return None,
    };

    // Case 1: Assignment
    if let Some(eq_pos) = step.find('=') {
        let lhs = step[..eq_pos].trim();
        if let Some(val) = ctx.get(lhs) {
            Some((200, format!("{}", val)))
        } else {
            None
        }
    } else {
        // Case 2: Builtin result
        if let Some(result) = get_last_builtin_result(ctx) {
            Some((200, format!("{}", result)))
        } else {
            // Case 3: Variable
            let var = step.trim();
            if let Some(val) = ctx.get(var) {
                Some((200, format!("{}", val)))
            } else {
                None
            }
        }
    }
}

// Helper to get last builtin result from context
fn get_last_builtin_result(ctx: &Context) -> Option<String> {
    ctx.get(LAST_EXEC_RESULT)
        .and_then(|v| v.into())
        .map(|s| s.to_string())
}

pub async fn execute_steps(
    state: AppState,
    steps: Vec<Value>,
    body: Option<String>,
    path_params: Option<HashMap<String, String>>,
) -> (StatusCode, String) {
    execute_steps_with_auth(state, steps, body, path_params, None).await
}

pub async fn execute_steps_with_auth(
    state: AppState,
    steps: Vec<Value>,
    body: Option<String>,
    path_params: Option<HashMap<String, String>>,
    auth_json: Option<JsonValue>,
) -> (StatusCode, String) {
    let mut ctx: Context = Context::new();

    if let Some(auth_val) = auth_json {
        ctx.insert("auth".to_string(), auth_val);
    } else {
        ctx.insert(
            "auth".to_string(),
            serde_json::json!({
                "authenticated": false,
                "scheme": "",
                "type": "",
                "sub": "",
                "roles": [],
                "scopes": [],
                "claims": {}
            }),
        );
    }

    // Store path params in context
    if let Some(params) = path_params {
        // FLAT version for direct access e.g. "id" instead of "path.params.id"
        for (k, v) in &params {
            ctx.insert(k.clone(), JsonValue::String(v.clone()));
        }
        ctx.insert(
            "path.params".to_string(),
            JsonValue::Object(
                params
                    .into_iter()
                    .map(|(k, v)| (k, JsonValue::String(v)))
                    .collect(),
            ),
        );
    }
    // Store body in context
    if let Some(body_str) = &body {
        ctx.insert("body".to_string(), body_str.clone().into());
    }

    let last_response = execute_steps_inner(state.clone(), &steps, &mut ctx).await;

    if let Some((code, msg)) = last_response {
        (StatusCode::from_u16(code).unwrap_or(StatusCode::OK), msg)
    } else {
        (StatusCode::OK, "OK".to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub async fn jwt_auth(
    req: Request<axum::body::Body>,
    next: Next,
    secret: String,
) -> Result<Response, StatusCode> {
    let headers = req.headers();
    if let Some(auth_header) = headers.get("Authorization") {
        if let Ok(auth_str) = auth_header.to_str() {
            if let Some(token) = auth_str.strip_prefix("Bearer ") {
                let validation = Validation::new(Algorithm::HS256);
                let key = DecodingKey::from_secret(secret.as_bytes())
                    .map_err(|_| StatusCode::UNAUTHORIZED)?;
                if decode::<serde_json::Value>(token, &key, &validation).is_ok() {
                    return Ok(next.run(req).await);
                }
            }
        }
    }
    Err(StatusCode::UNAUTHORIZED)
}

pub async fn initialize_memory_from_doc(doc: &RuneDocument, path: &PathBuf) {
    for section in &doc.sections {
        if section.path.len() >= 1 && section.path[0] == "Memory" {
            // Check for source param
            if let Some(Value::String(source_path)) = section.kv.get("source") {
                if source_path.ends_with(".json") {
                    // Try current directory first
                    let mut file_path = std::path::PathBuf::from(source_path);
                    if !file_path.exists() {
                        // If not found, try using the provided path argument
                        file_path = path.join(source_path);
                    }
                    match std::fs::read_to_string(&file_path) {
                        Ok(data) => match serde_json::from_str::<serde_json::Value>(&data) {
                            Ok(json) => {
                                if let Some(obj) = json.as_object() {
                                    log(
                                        LogLevel::Info,
                                        &format!("Loaded memory from {}", file_path.display()),
                                    );
                                    for (k, v) in obj.iter() {
                                        crate::builtins::builtin::memory::set_memory(k, v.clone())
                                            .await;
                                    }
                                    continue;
                                } else {
                                    log(
                                        LogLevel::Error,
                                        &format!(
                                            "Memory source {} must be a JSON object",
                                            file_path.display()
                                        ),
                                    );
                                    continue;
                                }
                            }
                            Err(e) => {
                                log(
                                    LogLevel::Error,
                                    &format!(
                                        "Failed to parse JSON from {}: {}",
                                        file_path.display(),
                                        e
                                    ),
                                );
                                continue;
                            }
                        },
                        Err(e) => {
                            log(
                                LogLevel::Error,
                                &format!(
                                    "Failed to read memory source {}: {}",
                                    file_path.display(),
                                    e
                                ),
                            );
                            continue;
                        }
                    }
                }
            }

            // Fallback to existing logic
            // Only process if there's a key specified (path[1])
            if section.path.len() < 2 {
                log(LogLevel::Debug, "Memory section without specific key - processing initial_state or kv properties");
                // No specific key - process initial_state or kv properties
                if let Some(Value::Map(state)) = section.kv.get("initial_state") {
                    for (k, v) in state {
                        if let Ok(json_val) = serde_json::to_value(v) {
                            log(
                                LogLevel::Debug,
                                &format!("Setting memory key '{}' to value: {}", k, json_val),
                            );
                            crate::builtins::builtin::memory::set_memory(k, json_val).await;
                        }
                    }
                } else if !section.kv.is_empty() {
                    // Set all kv pairs as memory
                    for (k, v) in &section.kv {
                        if let Ok(json_val) = serde_json::to_value(v) {
                            log(
                                LogLevel::Debug,
                                &format!("Setting memory key '{}' to value: {}", k, json_val),
                            );
                            crate::builtins::builtin::memory::set_memory(k, json_val).await;
                        }
                    }
                }
                continue;
            }

            let key = &section.path[1];
            let memory_data = if !section.records.is_empty() {
                serde_json::to_value(&section.records.iter().map(|r| &r.kv).collect::<Vec<_>>())
                    .unwrap_or(serde_json::Value::Null)
            } else if !section.kv.is_empty() {
                serde_json::to_value(&section.kv).unwrap_or(serde_json::Value::Null)
            } else if let Some(first_series) = section.series.values().next() {
                serde_json::to_value(first_series).unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Null
            };
            crate::builtins::builtin::memory::set_memory(key, memory_data).await;
        }
    }
}

pub async fn execute_line(
    ctx: &mut ExecutionContext,
    parsed: &ParsedLine,
) -> anyhow::Result<serde_json::Value> {
    // Convert ParsedLine back to a string representation
    let line_str = match parsed {
        ParsedLine::Assignment { var, expr } => format!("{} = {}", var, expr),
        ParsedLine::Builtin { name, args } => {
            let args_str = args.join(" ");
            format!("{} {}", name, args_str)
        }
        ParsedLine::Object { var, fields } => {
            let fields_str = fields
                .iter()
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} = {{ {} }}", var, fields_str)
        }
        ParsedLine::Comment => String::from("#"),
        ParsedLine::Raw(line) => line.clone(),
    };

    // Convert ExecutionContext to Context
    let steps = [Value::String(line_str.clone())];
    // Create a Context and copy vars/memory
    let mut core_ctx = crate::builtins::Context::new();
    for (k, v) in ctx.vars.iter() {
        core_ctx.insert(k.clone(), v.clone());
    }
    for (k, v) in ctx.memory.iter() {
        core_ctx.insert(k.clone(), v.clone());
    }

    // Dummy AppState (not used in REPL)
    let app_state = AppState {
        doc: Arc::new(RuneDocument::new(vec![])),
        schemas: Arc::new(HashMap::new()),
        data_sources: Arc::new(HashMap::new()),
        path: PathBuf::new(),
    };

    // Call execute_steps_inner directly (since execute_steps expects HTTP context)
    let result = execute_steps_inner(app_state, &steps, &mut core_ctx).await;

    // Update ExecutionContext from core_ctx
    ctx.vars.clear();
    ctx.memory.clear();
    for (k, v) in core_ctx.iter() {
        if k == LAST_EXEC_RESULT {
            continue;
        }
        // Heuristic: keys that start with "memory." go to memory, else to vars
        if k.starts_with("memory.") {
            ctx.memory.insert(k.clone(), v.clone());
        } else {
            ctx.vars.insert(k.clone(), v.clone());
        }
    }

    // Return the last response or Null
    if let Some((_code, msg)) = result {
        Ok(serde_json::Value::String(msg))
    } else {
        Ok(serde_json::Value::Null)
    }
}
