//! Pure, explicitly scoped backend object mapping.
use crate::builtins::Context;
use crate::core::{resolve_path, AppState};
use crate::rune_ast::{RuneDocument, Section, Value};
use serde_json::{Map, Value as Json};
use std::collections::{HashMap, HashSet};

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

fn resolve_values(doc: &RuneDocument, parts: &[&str]) -> Result<Json, String> {
    let Some(name) = parts.first() else {
        return Err("values requires a value name".into());
    };
    if doc
        .sections
        .iter()
        .any(|section| section.path == ["Values", "root"])
    {
        return Err("values: namespace `root` is reserved for unnamed @Values".into());
    }
    let mut candidates = Vec::new();
    if parts.len() > 1 {
        let mut namespace_exists = *name == "root";
        for section in &doc.sections {
            let qualified = if *name == "root" {
                section.path == ["Values"]
            } else {
                section.path == ["Values", *name]
            };
            if qualified {
                namespace_exists = true;
                if let Some(value) = section.kv.get(parts[1]) {
                    candidates.push((value, &parts[2..]));
                }
            }
        }
        if namespace_exists {
            return match candidates.as_slice() {
                [] => Err("missing path".into()),
                [(value, rest)] => {
                    lookup(&value.to_json(), rest).ok_or_else(|| "missing path".into())
                }
                _ => Err(format!("ambiguous values namespace `{name}`")),
            };
        }
    }
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Values") || section.path.len() > 2 {
            continue;
        }
        if let Some(value) = section.kv.get(*name) {
            candidates.push((value, &parts[1..]));
        }
    }
    match candidates.as_slice() {
        [] => Err("missing path".into()),
        [(value, rest)] => lookup(&value.to_json(), rest).ok_or_else(|| "missing path".into()),
        _ => Err(format!(
            "ambiguous values path `values.{name}`; qualify the value with its namespace"
        )),
    }
}

fn expression(
    expr: &str,
    source: &Json,
    context: Option<&Json>,
    doc: &RuneDocument,
) -> Result<Json, String> {
    let expr = expr.trim();
    if let Ok(value) = serde_json::from_str::<Json>(expr) {
        return Ok(value);
    }
    if let Some((left, right)) = split_operator(expr, "??") {
        let value = expression(left, source, context, doc);
        return match value {
            Ok(v) if !v.is_null() && v.as_str() != Some("") => Ok(v),
            Ok(_) => expression(right, source, context, doc),
            Err(error) if error == "missing path" => expression(right, source, context, doc),
            Err(error) => Err(error),
        };
    }
    if let Some((left, right)) = split_operator(expr, "+") {
        let left = expression(left, source, context, doc)?;
        let right = expression(right, source, context, doc)?;
        return match (left, right) {
            (Json::String(left), Json::String(right)) => Ok(Json::String(left + &right)),
            _ => Err("concatenation requires strings".into()),
        };
    }
    if let Some(inner) = expr.strip_prefix("to-string ") {
        return expression(inner, source, context, doc)
            .map(|value| Json::String(super::coercion::stringify(value)));
    }
    if let Some(inner) = expr.strip_prefix("optional ") {
        return match expression(inner, source, context, doc) {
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
        "values" => return resolve_values(doc, &parts[1..]),
        _ => return Err("expressions may only access source, context, and values".into()),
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
    if path(expr)
        && matches!(
            expr.split('.').next(),
            Some("source" | "src" | "context" | "ctx" | "values")
        )
    {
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

fn check_value_references(expr: &str, doc: &RuneDocument, optional: bool) -> Result<(), String> {
    let expr = expr.trim();
    if serde_json::from_str::<Json>(expr).is_ok() {
        return Ok(());
    }
    if let Some((left, right)) = split_operator(expr, "??") {
        check_value_references(left, doc, true)?;
        return check_value_references(right, doc, optional);
    }
    if let Some((left, right)) = split_operator(expr, "+") {
        check_value_references(left, doc, optional)?;
        return check_value_references(right, doc, optional);
    }
    if let Some(inner) = expr.strip_prefix("optional ") {
        return check_value_references(inner, doc, true);
    }
    if let Some(inner) = expr.strip_prefix("to-string ") {
        return check_value_references(inner, doc, optional);
    }
    if let Some(reference) = expr.strip_prefix("values.") {
        let parts: Vec<_> = reference.split('.').collect();
        return match resolve_values(doc, &parts) {
            Ok(_) => Ok(()),
            Err(error) if optional && error == "missing path" => Ok(()),
            Err(error) if error == "missing path" => {
                Err(format!("unknown values path `values.{reference}`"))
            }
            Err(error) => Err(error),
        };
    }
    if expr == "values" {
        return Err("values requires a value name".into());
    }
    Ok(())
}

fn check_condition_values(expr: &str, doc: &RuneDocument) -> Result<(), String> {
    for operator in [" in ", " == ", " != "] {
        if let Some((left, right)) = split_operator(expr, operator) {
            check_value_references(left, doc, false)?;
            return check_value_references(right, doc, false);
        }
    }
    check_value_references(expr, doc, false)
}

fn condition(
    expr: &str,
    source: &Json,
    context: Option<&Json>,
    doc: &RuneDocument,
) -> Result<bool, String> {
    for operator in [" in ", " == ", " != "] {
        if let Some((left, right)) = split_operator(expr, operator) {
            let left = expression(left, source, context, doc)?;
            let right = expression(right, source, context, doc)?;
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
    expression(expr, source, context, doc)?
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
    check_values: bool,
}

struct Definition {
    section: Section,
    origins: HashMap<String, String>,
    inputs: Vec<(String, String)>,
    outputs: Vec<(String, String)>,
}

pub(crate) fn header(section: &Section) -> Result<(&str, Vec<&str>), String> {
    if section.path.len() != 2 || section.path[0] != "Mapper" {
        return Err("invalid mapper section".into());
    }
    let text = section.path[1].trim();
    let (name, parents) = if let Some((name, parents)) = text.split_once('(') {
        let parents = parents.strip_suffix(')').ok_or("invalid mapper header")?;
        (name.trim(), parents.split('&').map(str::trim).collect())
    } else {
        (text, Vec::new())
    };
    if !identifier(name) || parents.iter().any(|name| !identifier(name)) {
        return Err("invalid mapper header".into());
    }
    Ok((name, parents))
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
            .filter(|s| {
                s.path.first().is_some_and(|kind| kind == "Mapper")
                    && header(s).is_ok_and(|(child, _)| child == name)
            })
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

    fn definition(&self, name: &str, stack: &mut Vec<String>) -> Result<Definition, String> {
        if stack.len() >= MAX_DEPTH || stack.iter().any(|item| item == name) {
            return Err(format!(
                "map: inheritance cycle or nesting limit at `{name}`"
            ));
        }
        self.check_mapper(name)?;
        let section = self
            .state
            .doc
            .sections
            .iter()
            .find(|s| {
                s.path.first().is_some_and(|kind| kind == "Mapper")
                    && header(s).is_ok_and(|(child, _)| child == name)
            })
            .unwrap();
        if !section.records.is_empty() {
            return Err(format!("map `{name}`: invalid definition"));
        }
        let (_, short_parents) = header(section)?;
        let config = section.mapper_config.as_ref();
        if let Some(config) = config {
            for key in config.keys() {
                if !matches!(key.as_str(), "extends" | "input" | "output") {
                    return Err(format!("map `{name}`: unknown config `{key}`"));
                }
            }
        }
        let long_parents: Vec<&str> = match config.and_then(|c| c.get("extends")) {
            Some(value) => value
                .as_str()
                .ok_or("invalid extends config")?
                .split('&')
                .map(str::trim)
                .collect(),
            None => Vec::new(),
        };
        if !short_parents.is_empty() && !long_parents.is_empty() {
            return Err(format!("map `{name}`: extends cannot be specified twice"));
        }
        let parents = if short_parents.is_empty() {
            long_parents
        } else {
            short_parents
        };
        if parents.iter().any(|parent| !identifier(parent)) {
            return Err(format!("map `{name}`: invalid parent name"));
        }
        let mut result = Definition {
            section: section.clone(),
            origins: HashMap::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        };
        result.section.kv.clear();
        result.section.series.clear();
        let child_fields: HashSet<_> = section
            .kv
            .keys()
            .chain(section.series.keys())
            .cloned()
            .collect();
        stack.push(name.to_string());
        for parent in parents {
            let base = self.definition(parent, stack)?;
            result.inputs.extend(base.inputs);
            result.outputs.extend(base.outputs);
            for (field, origin) in base.origins {
                if child_fields.contains(&field) {
                    continue;
                }
                if let Some(previous) = result.origins.get(&field) {
                    if previous != &origin {
                        return Err(format!(
                            "map `{name}`: conflicting inherited field `{field}`"
                        ));
                    }
                    continue;
                }
                if let Some(value) = base.section.kv.get(&field) {
                    result.section.kv.insert(field.clone(), value.clone());
                }
                if let Some(value) = base.section.series.get(&field) {
                    result.section.series.insert(field.clone(), value.clone());
                }
                result.origins.insert(field, origin);
            }
        }
        stack.pop();
        for (field, value) in &section.kv {
            result.section.kv.insert(field.clone(), value.clone());
            result.origins.insert(field.clone(), name.to_string());
        }
        for (field, value) in &section.series {
            result.section.series.insert(field.clone(), value.clone());
            result.origins.insert(field.clone(), name.to_string());
        }
        for (key, schemas) in [
            ("input", &mut result.inputs),
            ("output", &mut result.outputs),
        ] {
            if let Some(value) = config.and_then(|c| c.get(key)) {
                let schema = value
                    .as_str()
                    .filter(|name| identifier(name))
                    .ok_or_else(|| format!("map `{name}`: invalid {key} schema"))?;
                super::verify::validate_schema_definition(schema, &self.state.schemas)?;
                schemas.push((name.to_owned(), schema.to_owned()));
            }
        }
        Ok(result)
    }

    fn preflight(&mut self, name: &str, validated: &mut HashSet<String>) -> Result<(), String> {
        self.check_mapper(name)?;
        if validated.contains(name) {
            return Ok(());
        }
        let definition = self.definition(name, &mut Vec::new())?;
        let section = &definition.section;
        let mut fields: Vec<_> = section.kv.keys().chain(section.series.keys()).collect();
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
                            if self.check_values {
                                check_condition_values(condition, &self.state.doc)
                                    .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                            }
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
                    if self.check_values {
                        if let Some(spec) = expr.strip_prefix("map ") {
                            let parts: Vec<_> = spec.split_whitespace().collect();
                            let parts = if parts.first() == Some(&"each") {
                                &parts[1..]
                            } else {
                                &parts[..]
                            };
                            check_value_references(parts[1], &self.state.doc, false)
                                .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                            if parts.len() == 4 {
                                check_value_references(parts[3], &self.state.doc, false)
                                    .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                            }
                        } else {
                            check_value_references(&expr, &self.state.doc, false)
                                .map_err(|e| format!("map `{name}` field `{field}`: {e}"))?;
                        }
                    }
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
        let definition = self.definition(name, &mut Vec::new())?;
        for (owner, schema) in &definition.inputs {
            self.schema(schema, source)
                .map_err(|e| format!("map `{owner}` input: {e}"))?;
        }
        self.stack.push(name.to_string());
        let result = self
            .fields(name, &definition.section, source, context)
            .and_then(|output| {
                for (owner, schema) in &definition.outputs {
                    self.schema(schema, &output)
                        .map_err(|e| format!("map `{owner}` output: {e}"))?;
                }
                Ok(output)
            });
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
            let input = expression(parts[1], source, context, &self.state.doc)?;
            let child_context = if parts.len() == 4 {
                Some(expression(parts[3], source, context, &self.state.doc)?)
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
            expression(expr, source, context, &self.state.doc)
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
        let mut fields: Vec<_> = section.kv.keys().chain(section.series.keys()).collect();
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
                        || condition(&test[5..], source, context, &self.state.doc)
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
        Ok(output)
    }
}

/// Validate a mapper and its transitive composition without evaluating source data.
pub(crate) fn check_definition(name: &str, state: &AppState) -> Result<(), String> {
    Runner {
        state,
        stack: Vec::new(),
        remaining: MAX_ITEMS,
        check_values: true,
    }
    .preflight(name, &mut HashSet::new())
}

/// Check the syntax and named mapper reference of a backend map assignment.
pub(crate) fn check_invocation(spec: &str, doc: &RuneDocument) -> Result<(), String> {
    let parts: Vec<_> = spec.split_whitespace().collect();
    let parts = if parts.first() == Some(&"each") {
        &parts[1..]
    } else {
        &parts[..]
    };
    if !(parts.len() == 2 || (parts.len() == 4 && parts[2] == "with"))
        || !path(parts.get(1).copied().unwrap_or(""))
        || (parts.len() == 4 && !path(parts[3]))
        || !identifier(parts.first().copied().unwrap_or(""))
    {
        return Err("map: expected `map [each] Mapper source [with context]`".into());
    }
    let count = doc
        .sections
        .iter()
        .filter(|section| {
            section.path.first().is_some_and(|kind| kind == "Mapper")
                && header(section).is_ok_and(|(name, _)| name == parts[0])
        })
        .count();
    match count {
        0 => Err(format!("map: unknown mapper `{}`", parts[0])),
        1 => Ok(()),
        _ => Err(format!("map: duplicate mapper `{}`", parts[0])),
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
        check_values: false,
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
