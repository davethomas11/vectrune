//! Ahead-of-time Rust generation for a deliberately restricted game-logic profile.
//!
//! Unsupported syntax is rejected at compile time; this compiler never falls
//! back to a JavaScript engine or interprets expressions at runtime.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{bail, ensure, Context, Result};

use crate::apps::rune_web::{
    ast::{ActionDefinition, ActionStep, LogicDefinition},
    parser::{attach_action_sections, parse_logic_section},
};
use crate::rune_ast::RuneDocument;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Type {
    Number,
    Bool,
    String,
}

fn identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(value, "__proto__" | "constructor" | "prototype")
}

fn state_identifier(value: &str) -> bool {
    identifier(value)
        && !matches!(
            value,
            "input" | "true" | "false" | "not" | "and" | "or" | "abs" | "clamp"
        )
}

pub(super) fn field(name: &str) -> String {
    let mut result = String::from("self.f_");
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '.' => result.push_str(".f_"),
            '[' => {
                result.push('.');
                for digit in chars.by_ref() {
                    if digit == ']' {
                        break;
                    }
                    result.push(digit);
                }
            }
            _ => result.push(c),
        }
    }
    result
}

fn state_access(path: &str, state: &BTreeMap<String, Type>, mutable: bool) -> String {
    if state.contains_key(&format!("@local:{path}")) {
        return format!("local_{path}");
    }
    if let Some((root, suffix)) = path.split_once('[') {
        if state.contains_key(&format!("@dynamic:{root}")) {
            if let Some((index, member)) = suffix.split_once("].") {
                let method = if mutable { "get_mut" } else { "get" };
                return format!(
                    "self.f_{root}.{method}({index}).ok_or_else(|| format!({:?}))?.f_{member}",
                    format!("index {index} out of bounds for {root}")
                );
            }
        }
    }
    field(path)
}

fn array_length(root: &str, state: &BTreeMap<String, Type>) -> Option<String> {
    if state.contains_key(&format!("@dynamic:{root}")) {
        return Some(format!("(self.f_{root}.len() as f64)"));
    }
    let prefix = format!("{root}[");
    let indices: BTreeSet<_> = state
        .keys()
        .filter_map(|path| {
            let suffix = path.strip_prefix(&prefix)?;
            let (index, _) = suffix.split_once(']')?;
            index.parse::<usize>().ok()
        })
        .collect();
    if indices.is_empty() {
        None
    } else {
        Some(format!("{:?}_f64", indices.len() as f64))
    }
}

fn fixed_array_paths(
    root: &str,
    suffix: &str,
    state: &BTreeMap<String, Type>,
) -> Result<(Type, Vec<String>)> {
    let length = array_length(root, state).context("expected fixed state array")?;
    let count = length.trim_end_matches("_f64").parse::<f64>()? as usize;
    let paths = (0..count)
        .map(|index| format!("{root}[{index}]{suffix}"))
        .collect::<Vec<_>>();
    let ty = *state
        .get(&paths[0])
        .with_context(|| format!("unknown array field {root}[0]{suffix}"))?;
    ensure!(
        paths.iter().all(|path| state.get(path) == Some(&ty)),
        "computed array access requires the same field type in every element"
    );
    Ok((ty, paths))
}

#[derive(Debug, PartialEq)]
enum Token {
    Name(String),
    Number(String),
    String(String),
    Symbol(String),
}

fn tokenize(source: &str) -> Result<Vec<Token>> {
    let mut chars = source.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let mut word = c.to_string();
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                word.push(chars.next().unwrap());
            }
            tokens.push(Token::Name(word));
        } else if c.is_ascii_digit() || c == '.' && chars.peek().is_some_and(char::is_ascii_digit) {
            let mut number = c.to_string();
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                number.push(chars.next().unwrap());
            }
            if chars.peek().is_some_and(|c| *c == 'e' || *c == 'E') {
                number.push(chars.next().unwrap());
                if chars.peek().is_some_and(|c| *c == '+' || *c == '-') {
                    number.push(chars.next().unwrap());
                }
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    number.push(chars.next().unwrap());
                }
            }
            let value: f64 = number.parse().context("invalid numeric literal")?;
            ensure!(value.is_finite(), "numeric literal must be finite");
            tokens.push(Token::Number(format!("{value:?}_f64")));
        } else if c == '"' {
            let mut quoted = String::from("\"");
            let mut escaped = false;
            let mut closed = false;
            for ch in chars.by_ref() {
                quoted.push(ch);
                if !escaped && ch == '"' {
                    closed = true;
                    break;
                }
                if !escaped && ch == '\\' {
                    escaped = true;
                } else {
                    escaped = false;
                }
            }
            ensure!(closed, "unclosed string literal");
            let value: String = serde_json::from_str(&quoted).context("invalid string literal")?;
            tokens.push(Token::String(value));
        } else {
            let mut symbol = c.to_string();
            if matches!(c, '=' | '!' | '<' | '>') && chars.peek() == Some(&'=') {
                symbol.push(chars.next().unwrap());
            }
            ensure!(
                [
                    "+", "-", "*", "/", "%", "(", ")", ".", ",", "?", ":", "!", "==", "!=", "<",
                    ">", "<=", ">=", "[", "]"
                ]
                .contains(&symbol.as_str()),
                "unsupported expression token {symbol:?}"
            );
            tokens.push(Token::Symbol(symbol));
        }
    }
    ensure!(tokens.len() <= 512, "expression exceeds 512 tokens");
    Ok(tokens)
}

struct Expression<'a> {
    tokens: Vec<Token>,
    position: usize,
    state: &'a BTreeMap<String, Type>,
    input: bool,
    depth: usize,
}

impl Expression<'_> {
    fn symbol(&self, value: &str) -> bool {
        matches!(self.tokens.get(self.position), Some(Token::Symbol(s)) if s == value)
    }

    fn consume(&mut self, value: &str) -> Result<()> {
        ensure!(self.symbol(value), "expected {value}");
        self.position += 1;
        Ok(())
    }

    fn expression(&mut self, min: u8) -> Result<(Type, String)> {
        self.depth += 1;
        ensure!(self.depth <= 128, "expression nesting exceeds 128");
        let token = self
            .tokens
            .get(self.position)
            .context("expected expression")?;
        self.position += 1;
        let left = match token {
            Token::Number(value) => (Type::Number, value.clone()),
            Token::String(value) => (Type::String, format!("String::from({value:?})")),
            Token::Name(name) if name == "true" || name == "false" => (Type::Bool, name.clone()),
            Token::Name(name) if name == "not" => {
                let (ty, expr) = self.expression(7)?;
                ensure!(ty == Type::Bool, "not requires a boolean");
                (Type::Bool, format!("(!{expr})"))
            }
            Token::Name(name) if name == "input" && self.input => {
                self.consume(".")?;
                let Some(Token::Name(name)) = self.tokens.get(self.position) else {
                    bail!("expected input name");
                };
                ensure!(identifier(name), "invalid input name");
                self.position += 1;
                (
                    Type::Bool,
                    format!("input.get({name:?}).copied().unwrap_or(false)"),
                )
            }
            Token::Name(name) if name == "len" && self.symbol("(") => {
                self.consume("(")?;
                let Some(Token::Name(root)) = self.tokens.get(self.position) else {
                    bail!("len requires a state array");
                };
                let root = root.clone();
                self.position += 1;
                self.consume(")")?;
                let length = array_length(&root, self.state)
                    .with_context(|| format!("len requires a state array, found {root}"))?;
                (Type::Number, length)
            }
            Token::Name(name) if name == "abs" || name == "clamp" => {
                let name = name.clone();
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                ensure!(ty == Type::Number, "{name} requires numbers");
                if name == "abs" {
                    self.consume(")")?;
                    (Type::Number, format!("({value}).abs()"))
                } else {
                    self.consume(",")?;
                    let (lo_ty, lo) = self.expression(0)?;
                    self.consume(",")?;
                    let (hi_ty, hi) = self.expression(0)?;
                    self.consume(")")?;
                    ensure!(
                        lo_ty == Type::Number && hi_ty == Type::Number,
                        "clamp requires numbers"
                    );
                    (Type::Number, format!("guppie_clamp({value}, {lo}, {hi})"))
                }
            }
            Token::Name(name) => {
                if self.state.contains_key(&format!("@dynamic:{name}")) && self.symbol("[") {
                    let root = name.clone();
                    self.consume("[")?;
                    let (index_type, index) = self.expression(0)?;
                    ensure!(
                        index_type == Type::Number,
                        "collection index must be numeric"
                    );
                    self.consume("]")?;
                    self.consume(".")?;
                    let Some(Token::Name(member)) = self.tokens.get(self.position) else {
                        bail!("expected model instance property");
                    };
                    let member = member.clone();
                    self.position += 1;
                    let ty = *self
                        .state
                        .get(&format!("{root}[0].{member}"))
                        .with_context(|| format!("unknown model instance property {member}"))?;
                    let access = format!("self.f_{root}[guppie_index({index}, self.f_{root}.len(), {root:?})?].f_{member}");
                    let value = if ty == Type::String {
                        format!("{access}.clone()")
                    } else {
                        access
                    };
                    // Continue parsing operators and conditional expressions normally.
                    let result = self.expression_tail((ty, value), min);
                    self.depth -= 1;
                    return result;
                }
                if self.symbol("[")
                    && array_length(name, self.state).is_some()
                    && !matches!(
                        (self.tokens.get(self.position + 1), self.tokens.get(self.position + 2)),
                        (Some(Token::Number(_)), Some(Token::Symbol(end))) if end == "]"
                    )
                {
                    let root = name.clone();
                    self.consume("[")?;
                    let (index_type, index) = self.expression(0)?;
                    ensure!(index_type == Type::Number, "array index must be numeric");
                    self.consume("]")?;
                    let mut suffix = String::new();
                    while self.symbol(".") {
                        self.consume(".")?;
                        let Some(Token::Name(member)) = self.tokens.get(self.position) else {
                            bail!("expected array element property");
                        };
                        suffix.push('.');
                        suffix.push_str(member);
                        self.position += 1;
                    }
                    let (ty, paths) = fixed_array_paths(&root, &suffix, self.state)?;
                    let arms = paths
                        .iter()
                        .enumerate()
                        .map(|(i, path)| {
                            let value = state_access(path, self.state, false);
                            let value = if ty == Type::String {
                                format!("{value}.clone()")
                            } else {
                                value
                            };
                            format!("{i} => {value},")
                        })
                        .collect::<String>();
                    let result = format!("match guppie_index({index}, {}, {root:?})? {{ {arms} _ => unreachable!() }}", paths.len());
                    let result = self.expression_tail((ty, result), min);
                    self.depth -= 1;
                    return result;
                }
                let mut path = name.clone();
                while self.symbol(".") || self.symbol("[") {
                    if self.symbol(".") {
                        self.position += 1;
                        let Some(Token::Name(part)) = self.tokens.get(self.position) else {
                            bail!("expected state property");
                        };
                        path.push('.');
                        path.push_str(part);
                        self.position += 1;
                    } else {
                        self.position += 1;
                        let Some(Token::Number(index)) = self.tokens.get(self.position) else {
                            bail!("native state array indices must be integer literals");
                        };
                        let index: f64 = index.trim_end_matches("_f64").parse()?;
                        ensure!(
                            index >= 0.0 && index.fract() == 0.0 && index <= 1023.0,
                            "native state array index must be an integer in 0..1024"
                        );
                        path.push_str(&format!("[{}]", index as usize));
                        self.position += 1;
                        self.consume("]")?;
                    }
                }
                let length = path
                    .strip_suffix(".length")
                    .and_then(|root| array_length(root, self.state));
                let ty = if length.is_some() {
                    Type::Number
                } else {
                    *self
                        .state
                        .get(&path)
                        .with_context(|| format!("unknown name {path}"))?
                };
                let access = length.unwrap_or_else(|| state_access(&path, self.state, false));
                (
                    ty,
                    if ty == Type::String {
                        format!("{access}.clone()")
                    } else {
                        access
                    },
                )
            }
            Token::Symbol(symbol) if symbol == "(" => {
                let expr = self.expression(0)?;
                self.consume(")")?;
                expr
            }
            Token::Symbol(symbol) if symbol == "-" || symbol == "+" || symbol == "!" => {
                let op = symbol.clone();
                let (ty, expr) = self.expression(7)?;
                ensure!(
                    ty == if op == "!" { Type::Bool } else { Type::Number },
                    "invalid unary operand"
                );
                (ty, format!("({}{expr})", if op == "+" { "" } else { &op }))
            }
            _ => bail!("expected expression"),
        };
        let result = self.expression_tail(left, min);
        self.depth -= 1;
        result
    }

    fn expression_tail(&mut self, mut left: (Type, String), min: u8) -> Result<(Type, String)> {
        loop {
            if min == 0 && self.symbol("?") {
                self.position += 1;
                ensure!(
                    left.0 == Type::Bool,
                    "conditional expression requires a boolean"
                );
                let yes = self.expression(0)?;
                self.consume(":")?;
                let no = self.expression(0)?;
                ensure!(yes.0 == no.0, "conditional branches have different types");
                left = (
                    yes.0,
                    format!("(if {} {{ {} }} else {{ {} }})", left.1, yes.1, no.1),
                );
                continue;
            }
            let op = match self.tokens.get(self.position) {
                Some(Token::Symbol(op)) | Some(Token::Name(op)) => op.as_str(),
                _ => break,
            };
            let (precedence, rust_op) = match op {
                "or" => (1, "||"),
                "and" => (2, "&&"),
                "==" => (3, "=="),
                "!=" => (3, "!="),
                "<" => (4, "<"),
                "<=" => (4, "<="),
                ">" => (4, ">"),
                ">=" => (4, ">="),
                "+" => (5, "+"),
                "-" => (5, "-"),
                "*" => (6, "*"),
                "/" => (6, "/"),
                "%" => (6, "%"),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.position += 1;
            let right = self.expression(precedence + 1)?;
            let result = match rust_op {
                "&&" | "||" => {
                    ensure!(
                        left.0 == Type::Bool && right.0 == Type::Bool,
                        "logical operators require booleans"
                    );
                    Type::Bool
                }
                "==" | "!=" => {
                    ensure!(left.0 == right.0, "equality operands have different types");
                    Type::Bool
                }
                "<" | "<=" | ">" | ">=" => {
                    ensure!(
                        left.0 == Type::Number && right.0 == Type::Number,
                        "comparison requires numbers"
                    );
                    Type::Bool
                }
                _ => {
                    ensure!(
                        left.0 == Type::Number && right.0 == Type::Number,
                        "arithmetic requires numbers"
                    );
                    Type::Number
                }
            };
            left = (result, format!("({} {rust_op} {})", left.1, right.1));
        }
        Ok(left)
    }
}

fn compile_expression(
    source: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<(Type, String)> {
    let tokens = tokenize(source)?;
    for window in tokens.windows(3) {
        if let [Token::Name(root), Token::Symbol(dot), Token::Name(name)] = window {
            if root == "input" && dot == "." {
                input_names.insert(name.clone());
            }
        }
    }
    let mut parser = Expression {
        tokens,
        position: 0,
        state,
        input,
        depth: 0,
    };
    let result = parser.expression(0)?;
    ensure!(
        parser.position == parser.tokens.len(),
        "unexpected trailing expression"
    );
    Ok(result)
}

pub(super) fn assignment(statement: &str) -> Option<(&str, &str, &str)> {
    for (index, ch) in statement.char_indices() {
        if ch != '=' {
            continue;
        }
        let before = &statement[..index];
        if before.ends_with(['=', '!', '<', '>']) || statement[index + 1..].starts_with('=') {
            continue;
        }
        let (target, op) = match before.chars().last() {
            Some(c @ ('+' | '-' | '*' | '/')) => (&before[..before.len() - 1], c),
            _ => (before, '='),
        };
        return Some((
            target.trim(),
            if op == '=' {
                "="
            } else if op == '+' {
                "+="
            } else if op == '-' {
                "-="
            } else if op == '*' {
                "*="
            } else {
                "/="
            },
            statement[index + 1..].trim(),
        ));
    }
    None
}

fn audio_asset_name(statement: &str, builtin: &str) -> Result<Option<String>> {
    let Some(rest) = statement.strip_prefix(builtin) else {
        return Ok(None);
    };
    let argument = if let Some(argument) = rest.trim().strip_prefix('(') {
        argument
            .strip_suffix(')')
            .context("audio call requires one quoted asset name")?
            .trim()
    } else {
        rest.trim()
    };
    let name: String =
        serde_json::from_str(argument).context("audio call requires one quoted asset name")?;
    ensure!(!name.trim().is_empty(), "audio asset name cannot be empty");
    Ok(Some(name.to_lowercase()))
}

fn object_fields(source: &str) -> Result<BTreeMap<String, String>> {
    let inner = source
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .context("model instance must be an object literal")?;
    let mut parts = Vec::new();
    let (mut depth, mut quoted, mut escaped, mut start) = (0_i32, false, false, 0);
    for (index, ch) in inner.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
        } else {
            match ch {
                '"' => quoted = true,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&inner[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
            ensure!(depth >= 0, "invalid model instance expression");
        }
    }
    ensure!(!quoted && depth == 0, "invalid model instance expression");
    parts.push(&inner[start..]);
    let mut fields = BTreeMap::new();
    for part in parts {
        let (key, value) = part
            .split_once(':')
            .context("model instance property needs a value")?;
        let key = key.trim();
        let key = if key.starts_with('"') {
            serde_json::from_str::<String>(key)?
        } else {
            key.to_owned()
        };
        ensure!(
            identifier(&key) && !value.trim().is_empty(),
            "invalid model instance property"
        );
        ensure!(
            fields
                .insert(key.clone(), value.trim().to_owned())
                .is_none(),
            "duplicate model instance property {key}"
        );
    }
    Ok(fields)
}

fn push_arguments(statement: &str) -> Result<Option<(&str, &str)>> {
    let push = if let Some(args) = statement
        .strip_prefix("array.push(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (root, argument) = args
            .split_once(',')
            .context("array.push requires an array and an element")?;
        Some((root.trim(), argument.trim()))
    } else if let Some((root, argument)) = statement.split_once(".push(") {
        Some((
            root.trim(),
            argument
                .strip_suffix(')')
                .context("invalid push call")?
                .trim(),
        ))
    } else {
        None
    };
    Ok(push)
}

fn dynamic_statement(
    statement: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let push = push_arguments(statement)?;
    if let Some((root, argument)) = push {
        if !state.contains_key(&format!("@dynamic:{root}")) {
            return Ok(None);
        }
        let mut fields = object_fields(argument)?;
        let mut values = Vec::new();
        if state.contains_key(&format!("@generic:{root}")) {
            let prefix = format!("{root}[0].");
            let schema = state
                .iter()
                .filter_map(|(path, ty)| path.strip_prefix(&prefix).map(|name| (name, ty)))
                .collect::<Vec<_>>();
            for (name, ty) in schema {
                let value = fields
                    .remove(name)
                    .with_context(|| format!("{root}.push requires {name}"))?;
                let (actual, expr) = compile_expression(&value, state, input, input_names)?;
                ensure!(actual == *ty, "invalid type for {root}.push {name}");
                values.push(format!("f_{name}: {expr}"));
            }
            ensure!(fields.is_empty(), "unsupported {root}.push property");
            return Ok(Some(format!(
                "if self.f_{root}.len() >= 1024 {{ return Err({:?}.into()); }}\nlet item = GuppieDynamic_{root} {{ {} }};\nself.f_{root}.push(item);\n",
                format!("{root} exceeds capacity 1024"), values.join(", ")
            )));
        }
        for (name, ty, default) in [
            ("x", Type::Number, None),
            ("y", Type::Number, None),
            ("model", Type::String, None),
            ("z", Type::Number, Some("0")),
            ("angle", Type::Number, Some("0")),
            ("pitch", Type::Number, Some("0")),
            ("scale", Type::Number, Some("1")),
            ("visible", Type::Bool, Some("true")),
        ] {
            let value = fields
                .remove(name)
                .or_else(|| default.map(str::to_owned))
                .with_context(|| format!("{root}.push requires {name}"))?;
            let (actual, expr) = compile_expression(&value, state, input, input_names)?;
            ensure!(actual == ty, "invalid type for {root}.push {name}");
            values.push(format!("f_{name}: {expr}"));
        }
        ensure!(fields.is_empty(), "unsupported model instance property");
        return Ok(Some(format!(
            "if self.f_{root}.len() >= 1024 {{ return Err({:?}.into()); }}\nlet item = GuppieModelInstance {{ {} }};\nself.f_{root}.push(item);\n",
            format!("{root} exceeds capacity 1024"), values.join(", ")
        )));
    }
    if let Some(target) = statement.strip_prefix("delete ") {
        if let Some((root, rest)) = target.trim().split_once('[') {
            if state.contains_key(&format!("@dynamic:{root}")) {
                let index = rest.strip_suffix(']').context("invalid delete index")?;
                let (ty, expr) = compile_expression(index, state, input, input_names)?;
                ensure!(ty == Type::Number, "delete index must be numeric");
                return Ok(Some(format!(
                    "let index = guppie_index({expr}, self.f_{root}.len(), {root:?})?;\nself.f_{root}.remove(index);\n"
                )));
            }
        }
    }
    Ok(None)
}

fn substitute_loop_names(source: &str, bindings: &BTreeMap<String, String>) -> String {
    let mut result = String::new();
    let mut chars = source.chars().peekable();
    let mut quoted = false;
    let mut escaped = false;
    let mut previous = None;
    while let Some(ch) = chars.next() {
        if quoted {
            result.push(ch);
            if ch == '"' && !escaped {
                quoted = false;
            }
            if ch == '\\' && !escaped {
                escaped = true;
            } else {
                escaped = false;
            }
        } else if ch == '"' {
            quoted = true;
            result.push(ch);
        } else if ch.is_ascii_digit() || ch == '.' && chars.peek().is_some_and(char::is_ascii_digit)
        {
            result.push(ch);
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                result.push(chars.next().unwrap());
            }
            if chars.peek().is_some_and(|c| *c == 'e' || *c == 'E') {
                result.push(chars.next().unwrap());
                if chars.peek().is_some_and(|c| *c == '+' || *c == '-') {
                    result.push(chars.next().unwrap());
                }
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    result.push(chars.next().unwrap());
                }
            }
            previous = Some('0');
            continue;
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let mut word = ch.to_string();
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                word.push(chars.next().unwrap());
            }
            if previous != Some('.') {
                result.push_str(bindings.get(&word).unwrap_or(&word));
            } else {
                result.push_str(&word);
            }
            previous = Some('a');
            continue;
        } else {
            result.push(ch);
        }
        if !ch.is_whitespace() {
            previous = Some(ch);
        }
    }
    result
}

fn constant_loop_number(source: &str, state: &BTreeMap<String, Type>) -> Result<f64> {
    let value = source.trim();
    let length = value
        .strip_suffix(".length")
        .or_else(|| value.strip_prefix("len(").and_then(|v| v.strip_suffix(')')))
        .and_then(|root| {
            if state.contains_key(&format!("@dynamic:{root}")) {
                None
            } else {
                array_length(root, state)
            }
        });
    let number: f64 = length
        .as_deref()
        .unwrap_or(value)
        .trim_end_matches("_f64")
        .parse()
        .context("native range bounds must be numeric literals or fixed array lengths")?;
    ensure!(number.is_finite(), "range bounds must be finite");
    Ok(number)
}

fn validate_dynamic_loop(steps: &[ActionStep], state: &BTreeMap<String, Type>) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                ensure!(
                    !statement.starts_with("call "),
                    "calls inside dynamic collection loops are not supported"
                );
                for root in state.keys().filter_map(|key| key.strip_prefix("@dynamic:")) {
                    let assignment_to_root =
                        assignment(statement).is_some_and(|(target, _, _)| target == root);
                    let pushed_root = statement
                        .strip_prefix("array.push(")
                        .and_then(|args| args.split_once(',').map(|(name, _)| name.trim()))
                        .or_else(|| statement.split_once(".push(").map(|(name, _)| name.trim()));
                    let deleted_root = statement.strip_prefix("delete ").and_then(|target| {
                        target.trim().split_once('[').map(|(name, _)| name.trim())
                    });
                    ensure!(
                        !assignment_to_root
                            && pushed_root != Some(root)
                            && deleted_root != Some(root),
                        "cannot resize a dynamic collection inside a loop"
                    );
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                validate_dynamic_loop(steps, state)?;
                for branch in else_branches {
                    validate_dynamic_loop(&branch.steps, state)?;
                }
                validate_dynamic_loop(else_steps, state)?;
            }
            _ => bail!("nested loops and match inside dynamic collection loops are not supported"),
        }
    }
    Ok(())
}

fn loop_local_written(steps: &[ActionStep], name: &str) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => assignment(raw.trim())
            .is_some_and(|(target, _, _)| target == name),
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            loop_local_written(steps, name)
                || else_branches
                    .iter()
                    .any(|branch| loop_local_written(&branch.steps, name))
                || loop_local_written(else_steps, name)
        }
        ActionStep::ForLoop {
            item_name,
            index_name,
            steps,
            ..
        } => {
            item_name != name
                && index_name.as_deref() != Some(name)
                && loop_local_written(steps, name)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| loop_local_written(&case.steps, name)),
    })
}

fn compile_steps(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    sounds: &BTreeSet<String>,
    music: &BTreeSet<String>,
    input: bool,
    calls: &mut BTreeSet<String>,
    input_names: &mut BTreeSet<String>,
    bindings: &BTreeMap<String, String>,
    in_loop: bool,
    budget: &mut usize,
) -> Result<String> {
    let mut result = String::new();
    let dynamic = state.contains_key("@checked");
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let substituted = substitute_loop_names(raw, bindings);
                let statement = substituted.trim();
                if statement == "stop" {
                    result.push_str(if in_loop {
                        "break;\n"
                    } else if dynamic {
                        "return Ok(());\n"
                    } else {
                        "return;\n"
                    });
                } else if let Some(condition) = statement.strip_prefix("stop when ") {
                    let (ty, expr) = compile_expression(condition, state, input, input_names)?;
                    ensure!(ty == Type::Bool, "stop when requires a boolean");
                    result.push_str(&format!(
                        "if {expr} {{ {} }}\n",
                        if in_loop {
                            "break;"
                        } else if dynamic {
                            "return Ok(());"
                        } else {
                            "return;"
                        }
                    ));
                } else if let Some(name) = statement.strip_prefix("call ") {
                    let name = name.trim();
                    ensure!(
                        identifier(name),
                        "native call requires an action name without arguments"
                    );
                    let action = actions
                        .get(name)
                        .with_context(|| format!("unknown action {name}"))?;
                    ensure!(
                        action.params.is_empty(),
                        "native call with parameters is not supported"
                    );
                    calls.insert(name.to_owned());
                    result.push_str(&format!("self.a_{name}();\n"));
                    if dynamic {
                        result.push_str("if let Some(error) = &self.f_collection_error { return Err(error.clone()); }\n");
                    }
                } else if statement == "music.stop" || statement == "music.stop()" {
                    result.push_str("self.f_audio_events.push(\"music.stop\\0\".to_owned());\n");
                } else if statement == "music.pause" || statement == "music.pause()" {
                    result.push_str("self.f_audio_events.push(\"music.pause\\0\".to_owned());\n");
                } else if statement == "music.resume" || statement == "music.resume()" {
                    result.push_str("self.f_audio_events.push(\"music.resume\\0\".to_owned());\n");
                } else if statement.starts_with("sound.play ")
                    || statement.starts_with("sound.play(")
                {
                    let name = audio_asset_name(statement, "sound.play")?
                        .context("invalid sound.play call")?;
                    ensure!(sounds.contains(&name), "unknown sound {name}");
                    result.push_str(&format!(
                        "self.f_audio_events.push({:?}.to_owned());\n",
                        format!("sound.play\0{name}")
                    ));
                } else if statement.starts_with("music.play ")
                    || statement.starts_with("music.play(")
                {
                    let name = audio_asset_name(statement, "music.play")?
                        .context("invalid music.play call")?;
                    ensure!(music.contains(&name), "unknown music {name}");
                    result.push_str(&format!(
                        "self.f_audio_events.push({:?}.to_owned());\n",
                        format!("music.play\0{name}")
                    ));
                } else if let Some(compiled) =
                    dynamic_statement(statement, state, input, input_names)?
                {
                    result.push_str(&compiled);
                } else if let Some((target, op, expression)) = assignment(statement) {
                    if let Some(root) = target.strip_suffix(".length") {
                        ensure!(
                            !state.contains_key(&format!("@dynamic:{root}")),
                            "dynamic collection length is read-only"
                        );
                    }
                    if state.contains_key(&format!("@dynamic:{target}")) {
                        ensure!(op == "=", "invalid collection assignment");
                        if expression == "[]" {
                            result.push_str(&format!("self.f_{target}.clear();\n"));
                            continue;
                        }
                        if let Some(args) = expression
                            .strip_prefix("remove_at(")
                            .and_then(|s| s.strip_suffix(')'))
                        {
                            let (source, index) = args
                                .split_once(',')
                                .context("remove_at requires an array and an index")?;
                            ensure!(
                                source.trim() == target,
                                "dynamic remove_at must use its target collection"
                            );
                            let (ty, index) =
                                compile_expression(index.trim(), state, input, input_names)?;
                            ensure!(ty == Type::Number, "remove_at index must be numeric");
                            result.push_str(&format!(
                                "{{ let index: f64 = {index}; let index = index.trunc(); if index >= 0.0 && index < self.f_{target}.len() as f64 {{ self.f_{target}.remove(index as usize); }} }}\n"
                            ));
                            continue;
                        }
                        ensure!(
                            !state.contains_key(&format!("@generic:{target}")),
                            "generic dynamic collections support only [], remove_at, and push"
                        );
                        let prefix = format!("{target}.filter(");
                        let predicate = expression.strip_prefix(&prefix).and_then(|s| s.strip_suffix(')'))
                            .context("dynamic collections support only [], remove_at, or their own visible filter assignment")?;
                        let (param, condition) = predicate
                            .split_once("=>")
                            .context("collection filter requires an arrow predicate")?;
                        let param = param.trim();
                        ensure!(identifier(param), "invalid collection filter parameter");
                        let condition = condition.trim();
                        ensure!(
                            condition == format!("{param}.visible")
                                || condition == format!("{param}.visible == true"),
                            "dynamic collection filter supports only visible or visible == true"
                        );
                        result
                            .push_str(&format!("self.f_{target}.retain(|item| item.f_visible);\n"));
                        continue;
                    }
                    if let Some((root, suffix)) = target.split_once('[') {
                        if state.contains_key(&format!("@dynamic:{root}")) {
                            let (index, member) = suffix
                                .split_once("].")
                                .context("invalid collection assignment target")?;
                            ensure!(identifier(member), "invalid model instance property");
                            let expected =
                                *state.get(&format!("{root}[0].{member}")).with_context(|| {
                                    format!("unknown model instance property {member}")
                                })?;
                            let (index_type, index) =
                                compile_expression(index, state, input, input_names)?;
                            let (ty, expr) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(
                                index_type == Type::Number,
                                "collection index must be numeric"
                            );
                            ensure!(ty == expected, "type mismatch assigning {target}");
                            ensure!(
                                op == "=" || ty == Type::Number,
                                "compound assignment requires a number"
                            );
                            result.push_str(&format!(
                                "let index = guppie_index({index}, self.f_{root}.len(), {root:?})?;\nlet value = {expr};\nself.f_{root}[index].f_{member} {op} value;\n"
                            ));
                            continue;
                        }
                        if let Some((index, suffix)) = suffix.split_once(']') {
                            if index.parse::<usize>().is_err()
                                && array_length(root, state).is_some()
                            {
                                ensure!(
                                    suffix.is_empty() || suffix.starts_with('.'),
                                    "invalid array target"
                                );
                                let (expected, paths) = fixed_array_paths(root, suffix, state)?;
                                let (index_ty, index) =
                                    compile_expression(index, state, input, input_names)?;
                                let (ty, expr) =
                                    compile_expression(expression, state, input, input_names)?;
                                ensure!(index_ty == Type::Number, "array index must be numeric");
                                ensure!(ty == expected, "type mismatch assigning {target}");
                                ensure!(
                                    op == "=" || ty == Type::Number,
                                    "compound assignment requires a number"
                                );
                                let arms = paths
                                    .iter()
                                    .enumerate()
                                    .map(|(i, path)| {
                                        format!(
                                            "{i} => {} {op} value,",
                                            state_access(path, state, true)
                                        )
                                    })
                                    .collect::<String>();
                                result.push_str(&format!("{{ let index = guppie_index({index}, {}, {root:?})?; let value = {expr}; match index {{ {arms} _ => unreachable!() }} }}\n", paths.len()));
                                continue;
                            }
                        }
                    }
                    let expected = *state
                        .get(target)
                        .with_context(|| format!("declare state {target} before assigning it"))?;
                    let (ty, expr) = compile_expression(expression, state, input, input_names)?;
                    ensure!(ty == expected, "type mismatch assigning {target}");
                    ensure!(
                        op == "=" || ty == Type::Number,
                        "compound assignment requires a number"
                    );
                    let access = state_access(target, state, true);
                    if access.contains(".get_mut(") {
                        result.push_str(&format!("let value = {expr};\n{access} {op} value;\n"));
                    } else {
                        result.push_str(&format!("{access} {op} {expr};\n"));
                    }
                } else {
                    bail!("unsupported native action statement {statement:?}");
                }
            }
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                let condition = substitute_loop_names(condition, bindings);
                let (ty, expr) = compile_expression(&condition, state, input, input_names)?;
                ensure!(ty == Type::Bool, "if requires a boolean");
                result.push_str(&format!(
                    "if {expr} {{\n{}",
                    compile_steps(
                        steps,
                        state,
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        bindings,
                        in_loop,
                        budget
                    )?
                ));
                for branch in else_branches {
                    let condition = substitute_loop_names(&branch.condition, bindings);
                    let (ty, expr) = compile_expression(&condition, state, input, input_names)?;
                    ensure!(ty == Type::Bool, "else if requires a boolean");
                    result.push_str(&format!(
                        "}} else if {expr} {{\n{}",
                        compile_steps(
                            &branch.steps,
                            state,
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            bindings,
                            in_loop,
                            budget
                        )?
                    ));
                }
                if !else_steps.is_empty() {
                    result.push_str(&format!(
                        "}} else {{\n{}",
                        compile_steps(
                            else_steps,
                            state,
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            bindings,
                            in_loop,
                            budget
                        )?
                    ));
                }
                result.push_str("}\n");
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                ensure!(identifier(item_name), "invalid loop variable");
                if let Some(index) = index_name {
                    ensure!(
                        identifier(index) && index != item_name,
                        "invalid loop index"
                    );
                }
                let collection = substitute_loop_names(collection, bindings);
                if let Some(args) = collection
                    .strip_prefix("range(")
                    .and_then(|text| text.strip_suffix(')'))
                {
                    let parts = args.split(',').map(str::trim).collect::<Vec<_>>();
                    ensure!(
                        (1..=3).contains(&parts.len()),
                        "range requires 1 to 3 arguments"
                    );
                    let first = constant_loop_number(parts[0], state)?;
                    let (start, end) = if parts.len() == 1 {
                        (0.0, first)
                    } else {
                        (first, constant_loop_number(parts[1], state)?)
                    };
                    let step = if parts.len() == 3 {
                        constant_loop_number(parts[2], state)?
                    } else {
                        1.0
                    };
                    ensure!(step != 0.0, "range step must not be zero");
                    let count = ((end - start) / step).ceil().max(0.0);
                    ensure!(
                        count <= 4096.0,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    let count = count as usize;
                    *budget = budget
                        .checked_add(count)
                        .context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    result.push_str("loop {\n");
                    for index in 0..count.max(1) {
                        let mut inner = bindings.clone();
                        let mut loop_state = state.clone();
                        let mut initializers = String::new();
                        let item_value = format!("{:?}", start + index as f64 * step);
                        if loop_local_written(steps, item_name) {
                            let mut local = format!("guppie_range_item_{}", *budget);
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(item_name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            initializers.push_str(&format!(
                                "let mut local_{local} = {item_value}_f64;\n"
                            ));
                        } else {
                            inner.insert(item_name.clone(), item_value);
                        }
                        if let Some(name) = index_name {
                            if loop_local_written(steps, name) {
                                let mut local = format!("guppie_range_index_{}", *budget);
                                while loop_state.contains_key(&local) {
                                    local.push('_');
                                }
                                inner.insert(name.clone(), local.clone());
                                loop_state.insert(local.clone(), Type::Number);
                                loop_state.insert(format!("@local:{local}"), Type::Number);
                                initializers.push_str(&format!(
                                    "let mut local_{local} = {index}.0_f64;\n"
                                ));
                            } else {
                                inner.insert(name.clone(), index.to_string());
                            }
                        }
                        let body = compile_steps(
                            steps,
                            &loop_state,
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner,
                            true,
                            budget,
                        )?;
                        if count != 0 {
                            result.push_str("{\n");
                            result.push_str(&initializers);
                            result.push_str(&body);
                            result.push_str("}\n");
                        }
                    }
                    result.push_str("break;\n}\n");
                    continue;
                }
                ensure!(identifier(&collection), "native for requires a state array");
                if state.contains_key(&format!("@dynamic:{collection}")) {
                    ensure!(!in_loop, "dynamic collection loops cannot be nested");
                    validate_dynamic_loop(steps, state)?;
                    *budget = budget.checked_add(1).context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    let mut position = format!("guppie_position_{}", *budget);
                    while state.contains_key(&position) {
                        position.push('_');
                    }
                    let mut index_local = format!("{position}_index");
                    while state.contains_key(&index_local) {
                        index_local.push('_');
                    }
                    let mut inner = bindings.clone();
                    let mut loop_state = state.clone();
                    loop_state.insert(position.clone(), Type::Number);
                    loop_state.insert(format!("@local:{position}"), Type::Number);
                    inner.insert(item_name.clone(), format!("{collection}[{position}]"));
                    if let Some(name) = index_name {
                        inner.insert(name.clone(), index_local.clone());
                        loop_state.insert(index_local.clone(), Type::Number);
                        loop_state.insert(format!("@local:{index_local}"), Type::Number);
                    }
                    let body = compile_steps(
                        steps,
                        &loop_state,
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        &inner,
                        true,
                        budget,
                    )?;
                    result.push_str(&format!(
                        "{{ let mut local_{position} = 0.0_f64; while local_{position} < self.f_{collection}.len() as f64 {{\n"
                    ));
                    if index_name.is_some() {
                        result.push_str(&format!(
                            "let mut local_{index_local} = local_{position};\n"
                        ));
                    }
                    result.push_str(&body);
                    result.push_str(&format!("local_{position} += 1.0;\n}} }}\n"));
                    continue;
                }
                let length = array_length(&collection, state)
                    .context("native for requires a fixed state array")?;
                let length: usize = length.trim_end_matches("_f64").parse::<f64>()? as usize;
                *budget = budget
                    .checked_add(length)
                    .context("loop expansion overflow")?;
                ensure!(
                    *budget <= 4096,
                    "native loop expansion exceeds 4096 iterations"
                );
                result.push_str("loop {\n");
                for index in 0..length {
                    let mut inner = bindings.clone();
                    let element = format!("{collection}[{index}]");
                    let mut loop_state = state.clone();
                    if let Some(ty) = state.get(&element) {
                        let mut local = format!("guppie_loop_{}", *budget);
                        while loop_state.contains_key(&local) {
                            local.push('_');
                        }
                        inner.insert(item_name.clone(), local.clone());
                        loop_state.insert(local.clone(), *ty);
                        loop_state.insert(format!("@local:{local}"), *ty);
                        let access = state_access(&element, state, false);
                        let initializer = if *ty == Type::String {
                            format!("{access}.clone()")
                        } else {
                            access
                        };
                        result.push_str(&format!("{{ let mut local_{local} = {initializer};\n"));
                    } else {
                        ensure!(
                            state
                                .keys()
                                .any(|key| key.starts_with(&format!("{element}."))),
                            "native for supports scalar or object elements"
                        );
                        inner.insert(item_name.clone(), element);
                        result.push_str("{\n");
                    }
                    if let Some(name) = index_name {
                        if loop_local_written(steps, name) {
                            let mut local = format!("guppie_loop_index_{}", *budget);
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            result.push_str(&format!(
                                "let mut local_{local} = {index}.0_f64;\n"
                            ));
                        } else {
                            inner.insert(name.clone(), index.to_string());
                        }
                    }
                    result.push_str(&compile_steps(
                        steps,
                        &loop_state,
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        &inner,
                        true,
                        budget,
                    )?);
                    result.push_str("}\n");
                }
                result.push_str("break;\n}\n");
            }
            _ => bail!("native Guppie does not support match yet"),
        }
    }
    Ok(result)
}

/// Compile one logic section and imported standalone actions to self-contained Rust.
/// The returned source declares `State` and one `a_<action>` method per action.
pub fn compile(doc: &RuneDocument, name: &str) -> Result<String> {
    Ok(compile_metadata(doc, name)?.source)
}

pub struct CompiledLogic {
    pub source: String,
    pub state: BTreeMap<String, Type>,
    /// Literal structured initial state, keyed by its top-level state name.
    pub structured: BTreeMap<String, serde_json::Value>,
    pub dynamic_collections: BTreeSet<String>,
    pub generic_collections: BTreeMap<String, BTreeMap<String, Type>>,
    pub checked_arrays: BTreeSet<String>,
    pub actions: BTreeMap<String, Vec<String>>,
    pub inputs: BTreeSet<String>,
}

fn find_collection_pushes(
    steps: &[ActionStep],
    root: &str,
    result: &mut Vec<BTreeMap<String, String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((name, value)) = push_arguments(statement.trim())? {
                    if name == root {
                        result.push(object_fields(value)?);
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_collection_pushes(steps, root, result)?;
                for branch in else_branches {
                    find_collection_pushes(&branch.steps, root, result)?;
                }
                find_collection_pushes(else_steps, root, result)?;
            }
            ActionStep::ForLoop { steps, .. } => find_collection_pushes(steps, root, result)?,
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_pushes(&case.steps, root, result)?;
                }
            }
        }
    }
    Ok(())
}

fn compile_structured(
    value: &serde_json::Value,
    path: &str,
    depth: usize,
    state: &mut BTreeMap<String, Type>,
    definitions: &mut String,
    next_type: &mut usize,
) -> Result<(String, String)> {
    ensure!(depth <= 16, "native structured state nesting exceeds 16");
    let scalar = match value {
        serde_json::Value::Bool(v) => Some((Type::Bool, "bool", v.to_string())),
        serde_json::Value::Number(v) => {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite())
                .context("state number must be finite")?;
            Some((Type::Number, "f64", format!("{n:?}_f64")))
        }
        serde_json::Value::String(v) => {
            Some((Type::String, "String", format!("String::from({v:?})")))
        }
        serde_json::Value::Null => bail!("native structured state does not support null"),
        _ => None,
    };
    if let Some((ty, rust_type, initial)) = scalar {
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        ensure!(
            state.insert(path.to_owned(), ty).is_none(),
            "duplicate state path {path}"
        );
        return Ok((rust_type.to_owned(), initial));
    }
    if let Some(items) = value.as_array() {
        ensure!(
            !items.is_empty() && items.len() <= 1024,
            "native state arrays require 1..=1024 elements"
        );
        let mut types = String::new();
        let mut values = String::new();
        for (index, item) in items.iter().enumerate() {
            let (ty, initial) = compile_structured(
                item,
                &format!("{path}[{index}]"),
                depth + 1,
                state,
                definitions,
                next_type,
            )?;
            types.push_str(&format!("{ty},"));
            values.push_str(&format!("{initial},"));
        }
        return Ok((format!("({types})"), format!("({values})")));
    }
    let object = value
        .as_object()
        .context("invalid native structured state")?;
    ensure!(!object.is_empty(), "native state objects must not be empty");
    let name = format!("GuppieStateRecord{}", *next_type);
    *next_type += 1;
    let mut fields = String::new();
    let mut values = String::new();
    for (key, item) in object {
        ensure!(identifier(key), "invalid native state property {key}");
        let (ty, initial) = compile_structured(
            item,
            &format!("{path}.{key}"),
            depth + 1,
            state,
            definitions,
            next_type,
        )?;
        fields.push_str(&format!("pub f_{key}: {ty},\n"));
        values.push_str(&format!("f_{key}: {initial},\n"));
    }
    definitions.push_str(&format!("pub struct {name} {{\n{fields}}}\n"));
    Ok((name.clone(), format!("{name} {{\n{values}}}")))
}

pub fn compile_metadata(doc: &RuneDocument, name: &str) -> Result<CompiledLogic> {
    ensure!(identifier(name), "invalid logic name");
    let (sound_definitions, music_definitions) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
    let sounds = sound_definitions.keys().cloned().collect::<BTreeSet<_>>();
    let music = music_definitions.keys().cloned().collect::<BTreeSet<_>>();
    let mut logics = HashMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|s| s.path.first().is_some_and(|p| p == "Logic"))
    {
        ensure!(
            section.path.len() == 2 && identifier(&section.path[1]),
            "invalid @Logic name"
        );
        ensure!(
            section.kv.is_empty() && section.records.is_empty(),
            "native @Logic supports only state and action blocks"
        );
        for key in section.series.keys() {
            ensure!(
                key == "state" || key.starts_with("action "),
                "unsupported native @Logic block {key}"
            );
        }
        let mut state_names = BTreeSet::new();
        if let Some(items) = section.series.get("state") {
            for item in items {
                let line = item
                    .as_str()
                    .context("native state entries must be assignments")?
                    .trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let (name, value) = line
                    .split_once('=')
                    .context("native state entries must be single-line assignments")?;
                let name = name.trim();
                ensure!(
                    state_identifier(name) && !value.trim().is_empty(),
                    "invalid native state declaration {line}"
                );
                ensure!(
                    state_names.insert(name.to_owned()),
                    "duplicate native state {name}"
                );
            }
        }
        let logic = parse_logic_section(section).map_err(|e| anyhow::anyhow!("{e}"))?;
        ensure!(
            state_names.len() == logic.state.len()
                && state_names
                    .iter()
                    .all(|name| logic.state.contains_key(name)),
            "invalid native state block"
        );
        let inline_actions = section
            .series
            .keys()
            .filter(|key| key.starts_with("action "))
            .count();
        ensure!(
            logic.actions.len() == inline_actions,
            "invalid or duplicate inline action declaration"
        );
        ensure!(
            logics.insert(section.path[1].clone(), logic).is_none(),
            "duplicate @Logic"
        );
    }
    attach_action_sections(doc, &mut logics).map_err(|e| anyhow::anyhow!("{e}"))?;
    let logic: LogicDefinition = logics
        .remove(name)
        .with_context(|| format!("missing @Logic/{name}"))?;
    ensure!(
        logic.locals.is_empty()
            && logic.derived.is_empty()
            && logic.computed.is_empty()
            && logic.watchers.is_empty()
            && logic.helpers.is_empty()
            && logic.keys.is_empty()
            && logic.timer.is_none(),
        "native Guppie logic only supports state and actions"
    );
    let mut state = BTreeMap::new();
    let mut initial = BTreeMap::new();
    let mut root_types = BTreeMap::new();
    let mut structured = BTreeMap::new();
    let mut definitions = String::new();
    let mut next_type = 0;
    let mut scene_paths = BTreeSet::new();
    for section in doc.sections.iter().filter(|section| {
        section.path.first().is_some_and(|kind| kind == "Scene")
            && section.kv.get("logic").and_then(|v| v.as_str()) == Some(name)
    }) {
        if let Some(value) = section.kv.get("things") {
            match value {
                crate::rune_ast::Value::List(items) => {
                    for item in items {
                        if let Some(path) = item.as_str() {
                            scene_paths.insert(path.to_owned());
                        }
                    }
                }
                crate::rune_ast::Value::String(raw) => {
                    if let Ok(paths) = serde_json::from_str::<Vec<String>>(raw) {
                        scene_paths.extend(paths);
                    }
                }
                _ => {}
            }
        }
    }
    let mut dynamic_collections = BTreeSet::new();
    let mut generic_collections = BTreeMap::new();
    let mut pending_collections = Vec::new();
    for (name, value) in &logic.state {
        ensure!(state_identifier(name), "invalid state name {name}");
        if value.trim_start().starts_with(['{', '[']) {
            let parsed: serde_json::Value = serde_json::from_str(value)
                .with_context(|| format!("initial state {name} must be a JSON literal"))?;
            if parsed.as_array().is_some_and(Vec::is_empty) && scene_paths.contains(name) {
                dynamic_collections.insert(name.clone());
                state.insert(format!("@dynamic:{name}"), Type::Bool);
                state.insert(format!("{name}.length"), Type::Number);
                for index in 0..1 {
                    for (field, ty) in [
                        ("x", Type::Number),
                        ("y", Type::Number),
                        ("z", Type::Number),
                        ("angle", Type::Number),
                        ("pitch", Type::Number),
                        ("scale", Type::Number),
                        ("visible", Type::Bool),
                        ("model", Type::String),
                    ] {
                        state.insert(format!("{name}[{index}].{field}"), ty);
                    }
                }
                root_types.insert(name.clone(), "Vec<GuppieModelInstance>".to_owned());
                initial.insert(name.clone(), "Vec::new()".to_owned());
                structured.insert(name.clone(), parsed);
                continue;
            }
            if parsed.as_array().is_some_and(Vec::is_empty) {
                pending_collections.push(name.clone());
                structured.insert(name.clone(), parsed);
                continue;
            }
            let (rust_type, expr) = compile_structured(
                &parsed,
                name,
                0,
                &mut state,
                &mut definitions,
                &mut next_type,
            )
            .with_context(|| format!("initial state {name}"))?;
            root_types.insert(name.clone(), rust_type);
            initial.insert(name.clone(), expr);
            structured.insert(name.clone(), parsed);
            continue;
        }
        let (ty, expr) = compile_expression(value, &BTreeMap::new(), false, &mut BTreeSet::new())
            .with_context(|| format!("initial state {name}"))?;
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(name.clone(), ty);
        root_types.insert(
            name.clone(),
            match ty {
                Type::Number => "f64",
                Type::Bool => "bool",
                Type::String => "String",
            }
            .to_owned(),
        );
        initial.insert(name.clone(), expr);
    }
    for name in pending_collections {
        let mut pushes = Vec::new();
        let mut action_names = logic.actions.keys().collect::<Vec<_>>();
        action_names.sort();
        for action_name in action_names {
            find_collection_pushes(&logic.actions[action_name].steps, &name, &mut pushes)?;
        }
        ensure!(
            !pushes.is_empty(),
            "dynamic collection {name} requires an object push to infer its fields"
        );
        let mut schema = None;
        for fields in &pushes {
            let inferred = fields
                .iter()
                .map(|(field, expression)| {
                    compile_expression(expression, &state, false, &mut BTreeSet::new())
                        .map(|(ty, _)| (field.clone(), ty))
                })
                .collect::<Result<BTreeMap<_, _>>>();
            if let Ok(inferred) = inferred {
                schema = Some(inferred);
                break;
            }
        }
        let schema = schema.with_context(|| {
            format!("cannot infer fields for {name}; use a push with scalar state or literal values")
        })?;
        ensure!(
            !schema.is_empty(),
            "dynamic collection objects must not be empty"
        );
        let type_name = format!("GuppieDynamic_{name}");
        let mut type_fields = String::new();
        for (field, ty) in &schema {
            ensure!(state.len() < 4096, "native state exceeds 4096 scalar values");
            state.insert(format!("{name}[0].{field}"), *ty);
            let rust_type = match ty {
                Type::Number => "f64",
                Type::Bool => "bool",
                Type::String => "String",
            };
            type_fields.push_str(&format!("pub f_{field}: {rust_type},\n"));
        }
        definitions.push_str(&format!("pub struct {type_name} {{\n{type_fields}}}\n"));
        state.insert(format!("@dynamic:{name}"), Type::Bool);
        state.insert(format!("@generic:{name}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        root_types.insert(name.clone(), format!("Vec<{type_name}>"));
        initial.insert(name.clone(), "Vec::new()".to_owned());
        dynamic_collections.insert(name.clone());
        generic_collections.insert(name, schema);
    }
    let mut names: Vec<_> = logic.actions.keys().collect();
    let checked_arrays: BTreeSet<String> = structured
        .iter()
        .filter_map(|(name, value)| {
            (value.as_array().is_some_and(|items| !items.is_empty())).then(|| name.clone())
        })
        .collect();
    let checked = !checked_arrays.is_empty() || !dynamic_collections.is_empty();
    if checked {
        state.insert("@checked".to_owned(), Type::Bool);
    }
    names.sort();
    for name in &names {
        ensure!(identifier(name), "invalid action name {name}");
        let action = &logic.actions[*name];
        ensure!(
            action.scope.is_none() && !action.private,
            "scoped or private actions are not supported"
        );
        ensure!(
            action.params.is_empty() || action.params == ["input"],
            "native actions accept only an optional input parameter"
        );
    }
    let mut methods = String::new();
    let mut graph = BTreeMap::new();
    let mut inputs = BTreeSet::new();
    for name in names {
        let action = &logic.actions[name];
        let mut calls = BTreeSet::new();
        let mut budget = 0;
        let body = compile_steps(
            &action.steps,
            &state,
            &logic.actions,
            &sounds,
            &music,
            !action.params.is_empty(),
            &mut calls,
            &mut inputs,
            &BTreeMap::new(),
            false,
            &mut budget,
        )
        .with_context(|| format!("action {name}"))?;
        graph.insert(name.clone(), calls);
        let argument = if action.params.is_empty() {
            ""
        } else {
            ", input: &std::collections::BTreeMap<String, bool>"
        };
        if !checked {
            methods.push_str(&format!(
                "pub fn a_{name}(&mut self{argument}) {{\n{body}}}\n"
            ));
        } else {
            methods.push_str(&format!(
                "pub fn a_{name}(&mut self{argument}) {{\nif self.f_collection_error.is_some() {{ return; }}\nlet result: Result<(), String> = (|| {{\n{body} Ok(()) }})();\nif let Err(error) = result {{ self.f_collection_error = Some(error); }}\n}}\n"
            ));
        }
    }
    state.remove("@checked");
    for name in generic_collections.keys() {
        state.remove(&format!("@generic:{name}"));
    }
    fn visit(
        name: &str,
        graph: &BTreeMap<String, BTreeSet<String>>,
        active: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) -> Result<()> {
        if done.contains(name) {
            return Ok(());
        }
        ensure!(
            active.insert(name.to_owned()),
            "recursive native action call involving {name} is not supported"
        );
        if let Some(calls) = graph.get(name) {
            for call in calls {
                visit(call, graph, active, done)?;
            }
        }
        active.remove(name);
        done.insert(name.to_owned());
        Ok(())
    }
    let mut done = BTreeSet::new();
    for name in graph.keys() {
        visit(name, &graph, &mut BTreeSet::new(), &mut done)?;
    }
    let mut fields = String::new();
    let mut values = String::new();
    let actions = logic
        .actions
        .iter()
        .map(|(name, action)| (name.clone(), action.params.clone()))
        .collect();
    for (name, rust_type) in &root_types {
        fields.push_str(&format!("pub f_{name}: {rust_type},\n"));
        values.push_str(&format!(
            "f_{name}: {},\n",
            initial.get(name).expect("all state has an initializer")
        ));
    }
    fields.push_str("pub f_audio_events: Vec<String>,\n");
    values.push_str("f_audio_events: Vec::new(),\n");
    if checked {
        fields.push_str("pub f_collection_error: Option<String>,\n");
        values.push_str("f_collection_error: None,\n");
        definitions.push_str(
            r#"
#[derive(Clone, Debug)]
pub struct GuppieModelInstance {
    pub f_x: f64, pub f_y: f64, pub f_z: f64,
    pub f_model: String, pub f_angle: f64, pub f_pitch: f64,
    pub f_scale: f64, pub f_visible: bool,
}
fn guppie_index(index: f64, len: usize, name: &str) -> Result<usize, String> {
    if !index.is_finite() || index < 0.0 || index.fract() != 0.0 || index >= len as f64 {
        return Err(format!("invalid index {index} for {name} (length {len})"));
    }
    Ok(index as usize)
}
"#,
        );
    }
    let source = format!(
        r#"
{definitions}
fn guppie_clamp(value: f64, lo: f64, hi: f64) -> f64 {{
    if value.is_nan() || lo.is_nan() || hi.is_nan() {{
        return f64::NAN;
    }}
    let min = if value == 0.0 && hi == 0.0 {{
        if value.is_sign_negative() || hi.is_sign_negative() {{ -0.0 }} else {{ 0.0 }}
    }} else {{ value.min(hi) }};
    if min == 0.0 && lo == 0.0 {{
        if min.is_sign_positive() || lo.is_sign_positive() {{ 0.0 }} else {{ -0.0 }}
    }} else {{ min.max(lo) }}
}}
pub struct State {{
{fields}}}
impl Default for State {{ fn default() -> Self {{ Self {{
{values}}} }} }}
impl State {{
{methods}}}
"#
    );
    Ok(CompiledLogic {
        source,
        state,
        structured,
        dynamic_collections,
        generic_collections,
        checked_arrays,
        actions,
        inputs,
    })
}
