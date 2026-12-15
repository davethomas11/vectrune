//! Pure, explicitly scoped backend object mapping.
use crate::builtins::Context;
use crate::core::{resolve_path, AppState};
use crate::rune_ast::{Section, Value};
use serde_json::{Map, Value as Json};
use std::collections::HashSet;

const MAX_DEPTH: usize = 64;
const MAX_ITEMS: usize = 100_000;

fn identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn path(s: &str) -> bool {
    !s.is_empty() && s.split('.').all(identifier)
}

fn lookup(root: &Json, parts: &[&str]) -> Option<Json> {
    let mut value = root;
    for part in parts {
        value = value.as_object()?.get(*part)?;
    }
    Some(value.clone())
}

// Find operators outside strings and containers.
fn split_operator<'a>(s: &'a str, operator: &str) -> Option<(&'a str, &'a str)> {
    let mut quote = None;
    let mut escape = false;
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' {
            quote = Some(ch);
            continue;
        }
        match ch {
            '[' | '{' | '(' => depth += 1,
            ']' | '}' | ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let exponent_sign = operator == "+"
            && i > 1
            && matches!(s.as_bytes()[i - 1], b'e' | b'E')
            && s.as_bytes()[i - 2].is_ascii_digit()
            && s.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit);
        if depth == 0 && !exponent_sign && s[i..].starts_with(operator) {
            return Some((s[..i].trim(), s[i + operator.len()..].trim()));
        }
    }
    None
}

fn expression(expr: &str, source: &Json, context: Option<&Json>) -> Result<Json, String> {
    let expr = expr.trim();
    if let Ok(value) = serde_json::from_str::<Json>(expr) {
        return Ok(value);
    }
    if let Some((left, right)) = split_operator(expr, "??") {
        let value = expression(left, source, context);
        return match value {
            Ok(v) if !v.is_null() && v.as_str() != Some("") => Ok(v),
            Ok(_) => expression(right, source, context),
            Err(error) if error == "missing path" => expression(right, source, context),
            Err(error) => Err(error),
        };
    }
    if let Some((left, right)) = split_operator(expr, "+") {
        let left = expression(left, source, context)?;
        let right = expression(right, source, context)?;
        return match (left, right) {
            (Json::String(left), Json::String(right)) => Ok(Json::String(left + &right)),
            _ => Err("concatenation requires strings".into()),
        };
    }
    if let Some(inner) = expr.strip_prefix("to-string ") {
        return expression(inner, source, context)
            .map(|value| Json::String(super::coercion::stringify(value)));
    }
    if let Some(inner) = expr.strip_prefix("optional ") {
        return match expression(inner, source, context) {
            Err(error) if error == "missing path" => Ok(Json::Null),
            result => result,
        };
    }
    if !path(expr) {
        return Err("invalid expression".into());
    }
    let parts: Vec<_> = expr.split('.').collect();
    match parts[0] {
        "source" | "src" => lookup(source, &parts[1..]),
        "context" | "ctx" => context.and_then(|v| lookup(v, &parts[1..])),
        _ => return Err("expressions may only access source (or src) and context (or ctx)".into()),
    }
    .ok_or_else(|| "missing path".into())
}

fn check_expression(expr: &str) -> Result<(), String> {
    check_expression_depth(expr, 0)
}

fn check_expression_depth(expr: &str, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("expression nesting limit exceeded".into());
    }
    let expr = expr.trim();
    if serde_json::from_str::<Json>(expr).is_ok() {
        return Ok(());
    }
    if let Some((left, right)) = split_operator(expr, "??") {
        return check_expression_depth(left, depth + 1)
            .and_then(|_| check_expression_depth(right, depth + 1));
    }
    if let Some((left, right)) = split_operator(expr, "+") {
        return check_expression_depth(left, depth + 1)
            .and_then(|_| check_expression_depth(right, depth + 1));
    }
    if let Some(inner) = expr
        .strip_prefix("to-string ")
        .or_else(|| expr.strip_prefix("optional "))
    {
        return check_expression_depth(inner, depth + 1);
    }
    if path(expr) && matches!(expr.split('.').next(), Some("source" | "src" | "context" | "ctx")) {
        Ok(())
    } else {
        Err("invalid or unscoped expression".into())
    }
}

fn check_condition(expr: &str) -> Result<(), String> {
    for operator in [" in ", " == ", " != "] {
        if let Some((left, right)) = split_operator(expr, operator) {
            return check_expression(left).and_then(|_| check_expression(right));
        }
    }
    check_expression(expr)
}

fn condition(expr: &str, source: &Json, context: Option<&Json>) -> Result<bool, String> {
    for operator in [" in ", " == ", " != "] {
        if let Some((left, right)) = split_operator(expr, operator) {
            let left = expression(left, source, context)?;
            let right = expression(right, source, context)?;
            return match operator {
                " in " => right
                    .as_array()
                    .map(|values| values.contains(&left))
                    .ok_or_else(|| "membership requires an array".into()),
                " == " => Ok(left == right),
                _ => Ok(left != right),
            };
        }
    }
    expression(expr, source, context)?
        .as_bool()
        .ok_or_else(|| "condition must be boolean".into())
}

fn branch(item: &Value) -> Result<(String, String), String> {
    match item {
        Value::String(line) => {
            let (test, value) = split_operator(line, ":").ok_or("invalid conditional branch")?;
            if value.is_empty() {
                return Err("empty conditional branch".into());
            }
            Ok((test.to_string(), value.to_string()))
        }
        Value::Map(map) if map.len() == 1 => {
            let (test, value) = map.iter().next().unwrap();
            match value {
                Value::List(items) if items.len() == 1 => match &items[0] {
                    Value::String(value) => Ok((test.clone(), value.clone())),
                    _ => Err("invalid conditional branch".into()),
                },
                _ => Err("invalid conditional branch".into()),
            }
        }
        _ => Err("invalid conditional branch".into()),
    }
}

fn assign(out: &mut Map<String, Json>, field: &str, value: Json) -> Result<(), String> {
    let parts: Vec<_> = field.split('.').collect();
    if !path(field)
        || parts
            .iter()
            .any(|p| ["__proto__", "prototype", "constructor"].contains(p))
    {
        return Err("invalid output path".into());
    }
    let mut current = out;
    for part in &parts[..parts.len() - 1] {
        let entry = current
            .entry((*part).to_owned())
            .or_insert_with(|| Json::Object(Map::new()));
        current = entry.as_object_mut().ok_or("conflicting output paths")?;
    }
    if current
        .insert(parts[parts.len() - 1].to_owned(), value)
        .is_some()
    {
        return Err("conflicting output paths".into());
    }
    Ok(())
}

struct Runner<'a> {
    state: &'a AppState,
    stack: Vec<String>,
    remaining: usize,
}

impl Runner<'_> {
    fn check_mapper(&self, name: &str) -> Result<(), String> {
        if !identifier(name) {
            return Err("map: invalid mapper name".into());
        }
        if self.stack.len() >= MAX_DEPTH || self.stack.iter().any(|n| n == name) {
            return Err(format!(
                "map: mapper `{name}` is recursive or exceeds nesting limit"
            ));
        }
        let count = self
            .state
            .doc
            .sections
            .iter()
            .filter(|s| s.path == ["Mapper", name])
            .count();
        match count {
            0 => Err(format!("map: unknown mapper `{name}`")),
            1 => Ok(()),
            _ => Err(format!("map: duplicate mapper `{name}`")),
        }
    }

    fn schema(&self, name: &str, value: &Json) -> Result<(), String> {
        super::verify::validate_schema_definition(name, &self.state.schemas)?;
        super::verify::validate_value(value, name, &self.state.schemas, 0)
    }

    fn preflight(&mut self, name: &str, validated: &mut HashSet<String>) -> Result<(), String> {
        self.check_mapper(name)?;
        if validated.contains(name) {
            return Ok(());
        }
        let section = self
            .state
            .doc
            .sections
            .iter()
            .find(|s| s.path == ["Mapper", name])
            .unwrap();
        if !section.records.is_empty() {
            return Err(format!("map `{name}`: invalid definition"));
        }
        for key in ["input", "output"] {
            if section.series.contains_key(key) {
                return Err(format!("map `{name}`: invalid {key} schema"));
            }
            if let Some(schema) = section.kv.get(key) {
                let schema = schema
                    .as_str()
                    .filter(|s| identifier(s))
                    .ok_or_else(|| format!("map `{name}`: invalid {key} schema"))?;
                super::verify::validate_schema_definition(schema, &self.state.schemas)
                    .map_err(|e| format!("map `{name}` {key}: {e}"))?;
            }
        }
        let mut fields: Vec<_> = section
            .kv
            .keys()
            .filter(|key| *key != "input" && *key != "output")
            .chain(section.series.keys())
            .collect();
        fields.sort();
        for pair in fields.windows(2) {
            if pair[0] == pair[1]
                || pair[1]
                    .strip_prefix(pair[0].as_str())
                    .is_some_and(|s| s.starts_with('.'))
            {
                return Err(format!("map `{name}`: conflicting output paths"));
            }
        }
        self.stack.push(name.to_string());
        let result = (|| {
            for field in fields {
                if !path(field)
                    || field
                        .split('.')
                        .any(|p| ["__proto__", "prototype", "constructor"].contains(&p))
                {
                    return Err(format!("map `{name}` field `{field}`: invalid output path"));
                }
                let mut expressions = Vec::new();
                if let Some(value) = section.kv.get(field) {
                    expressions.push(
                        value
                            .as_str()
                            .ok_or_else(|| {
                                format!("map `{name}` field `{field}`: invalid field expression")
                            })?
                            .to_owned(),
                    );
                } else {
                    let branches = &section.series[field];
                    let mut has_else = false;
                    for (i, item) in branches.iter().enumerate() {
                        let (test, expr) = branch(item)
                            .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                        if test == "else" {
                            if has_else || i + 1 != branches.len() {
                                return Err(format!(
                                    "map `{name}` field `{field}`: else must be last"
                                ));
                            }
                            has_else = true;
                        } else if let Some(condition) = test.strip_prefix("when ") {
                            check_condition(condition)
                                .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                        } else {
                            return Err(format!(
                                "map `{name}` field `{field}`: invalid conditional branch"
                            ));
                        }
                        expressions.push(expr);
                    }
                    if !has_else {
                        return Err(format!(
                            "map `{name}` field `{field}`: conditional field requires else"
                        ));
                    }
                }
                for expr in expressions {
                    self.check_mapped_expression(&expr)
                        .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                    if let Some(spec) = expr.strip_prefix("map ") {
                        let mut parts = spec.split_whitespace();
                        let mut target = parts.next().unwrap();
                        if target == "each" {
                            target = parts.next().unwrap();
                        }
                        self.preflight(target, validated)?;
                    }
                }
            }
            Ok(())
        })();
        self.stack.pop();
        result?;
        validated.insert(name.to_owned());
        Ok(())
    }

    fn mapper(
        &mut self,
        name: &str,
        source: &Json,
        context: Option<&Json>,
    ) -> Result<Json, String> {
        self.check_mapper(name)?;
        if self.remaining == 0 {
            return Err("map: iteration limit exceeded".into());
        }
        self.remaining -= 1;
        let section = self
            .state
            .doc
            .sections
            .iter()
            .find(|s| s.path == ["Mapper", name])
            .unwrap();
        self.stack.push(name.to_string());
        let result = self.fields(name, section, source, context);
        self.stack.pop();
        result
    }

    fn mapped_expression(
        &mut self,
        expr: &str,
        source: &Json,
        context: Option<&Json>,
    ) -> Result<Json, String> {
        self.check_mapped_expression(expr)?;
        if let Some(spec) = expr.strip_prefix("map ") {
            let parts: Vec<_> = spec.split_whitespace().collect();
            let (each, parts) = if parts.first() == Some(&"each") {
                (true, &parts[1..])
            } else {
                (false, &parts[..])
            };
            if !(parts.len() == 2 || (parts.len() == 4 && parts[2] == "with")) {
                return Err("invalid nested map invocation".into());
            }
            self.check_mapper(parts[0])?;
            let input = expression(parts[1], source, context)?;
            let child_context = if parts.len() == 4 {
                Some(expression(parts[3], source, context)?)
            } else {
                None
            };
            if each {
                let values = input.as_array().ok_or("map each requires an array")?;
                let mut mapped = Vec::with_capacity(values.len().min(self.remaining));
                for value in values {
                    mapped.push(self.mapper(parts[0], value, child_context.as_ref())?);
                }
                Ok(Json::Array(mapped))
            } else {
                self.mapper(parts[0], &input, child_context.as_ref())
            }
        } else {
            expression(expr, source, context)
        }
    }

    fn check_mapped_expression(&self, expr: &str) -> Result<(), String> {
        if let Some(spec) = expr.strip_prefix("map ") {
            let parts: Vec<_> = spec.split_whitespace().collect();
            let parts = if parts.first() == Some(&"each") {
                &parts[1..]
            } else {
                &parts[..]
            };
            if !(parts.len() == 2 || (parts.len() == 4 && parts[2] == "with")) {
                return Err("invalid nested map invocation".into());
            }
            self.check_mapper(parts[0])?;
            check_expression(parts[1])?;
            if parts.len() == 4 {
                check_expression(parts[3])?;
            }
            Ok(())
        } else {
            check_expression(expr)
        }
    }

    fn fields(
        &mut self,
        name: &str,
        section: &Section,
        source: &Json,
        context: Option<&Json>,
    ) -> Result<Json, String> {
        if !section.records.is_empty() {
            return Err(format!("map `{name}`: invalid definition"));
        }
        for key in ["input", "output"] {
            if section.series.contains_key(key) {
                return Err(format!("map `{name}`: invalid {key} schema"));
            }
        }
        if let Some(schema) = section.kv.get("input") {
            let schema = schema
                .as_str()
                .filter(|s| identifier(s))
                .ok_or_else(|| format!("map `{name}`: invalid input schema"))?;
            self.schema(schema, source)
                .map_err(|e| format!("map `{name}` input: {e}"))?;
        }
        let mut fields: Vec<_> = section
            .kv
            .keys()
            .filter(|k| *k != "input" && *k != "output")
            .chain(section.series.keys())
            .collect();
        fields.sort();
        for pair in fields.windows(2) {
            if pair[1]
                .strip_prefix(pair[0].as_str())
                .is_some_and(|s| s.starts_with('.'))
            {
                return Err(format!("map `{name}`: conflicting output paths"));
            }
        }
        let mut seen = HashSet::new();
        let mut out = Map::new();
        for field in fields {
            if !seen.insert(field) {
                return Err(format!("map `{name}` field `{field}`: duplicate field"));
            }
            let result = if let Some(value) = section.kv.get(field) {
                let expr = value.as_str().ok_or("invalid field expression")?;
                self.mapped_expression(expr, source, context)
            } else {
                let branches = &section.series[field];
                let mut parsed = Vec::new();
                let mut has_else = false;
                for (i, item) in branches.iter().enumerate() {
                    let (test, expr) =
                        branch(item).map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                    if test == "else" {
                        if has_else || i + 1 != branches.len() {
                            return Err(format!("map `{name}` field `{field}`: else must be last"));
                        }
                        has_else = true;
                    } else if !test.starts_with("when ") || has_else {
                        return Err(format!("map `{name}` field `{field}`: invalid condition"));
                    } else {
                        check_condition(&test[5..])
                            .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                    }
                    self.check_mapped_expression(&expr)
                        .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                    parsed.push((test, expr));
                }
                if !has_else {
                    return Err(format!("map `{name}` field `{field}`: missing else"));
                }
                let mut selected = None;
                for (test, expr) in parsed {
                    if test == "else"
                        || condition(&test[5..], source, context)
                            .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?
                    {
                        selected = Some(expr);
                        break;
                    }
                }
                self.mapped_expression(selected.as_deref().expect("else required"), source, context)
            };
            let value = result.map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
            assign(&mut out, field, value)
                .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
        }
        let output = Json::Object(out);
        if let Some(schema) = section.kv.get("output") {
            let schema = schema
                .as_str()
                .filter(|s| identifier(s))
                .ok_or_else(|| format!("map `{name}`: invalid output schema"))?;
            self.schema(schema, &output)
                .map_err(|e| format!("map `{name}` output: {e}"))?;
        }
        Ok(output)
    }
}

pub fn execute(spec: &str, ctx: &Context, state: &AppState) -> Result<Json, String> {
    let parts: Vec<_> = spec.split_whitespace().collect();
    let (each, parts) = if parts.first() == Some(&"each") {
        (true, &parts[1..])
    } else {
        (false, &parts[..])
    };
    if !(parts.len() == 2 || (parts.len() == 4 && parts[2] == "with"))
        || !path(parts.get(1).copied().unwrap_or(""))
        || (parts.len() == 4 && !path(parts[3]))
    {
        return Err("map: expected `map [each] Mapper source [with context]`".into());
    }
    let input = resolve_path(ctx, parts[1], None).ok_or("map: missing source")?;
    let context = if parts.len() == 4 {
        Some(resolve_path(ctx, parts[3], None).ok_or("map: missing context")?)
    } else {
        None
    };
    let mut runner = Runner {
        state,
        stack: Vec::new(),
        remaining: MAX_ITEMS,
    };
    runner.preflight(parts[0], &mut HashSet::new())?;
    if each {
        let values = input.as_array().ok_or("map: each requires an array")?;
        let mut mapped = Vec::with_capacity(values.len().min(MAX_ITEMS));
        for value in values {
            mapped.push(runner.mapper(parts[0], value, context.as_ref())?);
        }
        Ok(Json::Array(mapped))
    } else {
        runner.mapper(parts[0], &input, context.as_ref())
    }
}
