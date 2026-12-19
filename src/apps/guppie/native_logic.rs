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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Type {
    Number,
    Bool,
    OptionalBool,
    OptionalNumber,
    OptionalString,
    OptionalRecord,
    Null,
    String,
}

impl Type {
    fn optional(self) -> Option<Self> {
        match self {
            Self::Bool | Self::OptionalBool => Some(Self::OptionalBool),
            Self::Number | Self::OptionalNumber => Some(Self::OptionalNumber),
            Self::String | Self::OptionalString => Some(Self::OptionalString),
            Self::Null | Self::OptionalRecord => None,
        }
    }

    pub(super) fn rust_type(self) -> &'static str {
        match self {
            Self::Number => "f64",
            Self::Bool => "bool",
            Self::String => "String",
            Self::OptionalBool => "Option<bool>",
            Self::OptionalNumber => "Option<f64>",
            Self::OptionalString => "Option<String>",
            Self::Null => "()",
            Self::OptionalRecord => unreachable!("record types are schema-specific"),
        }
    }

    pub(super) fn accepts(self, value: &serde_json::Value) -> bool {
        match self {
            Self::Number => value.as_f64().is_some_and(f64::is_finite),
            Self::Bool => value.is_boolean(),
            Self::String => value.is_string(),
            Self::OptionalBool => value.is_null() || value.is_boolean(),
            Self::OptionalNumber => value.is_null() || value.as_f64().is_some_and(f64::is_finite),
            Self::OptionalString => value.is_null() || value.is_string(),
            Self::Null => value.is_null(),
            Self::OptionalRecord => value.is_null() || value.is_object(),
        }
    }
}

fn convert_expression(expected: Type, actual: Type, expression: String) -> Result<String> {
    if expected == actual {
        return Ok(expression);
    }
    if expected.optional() == Some(expected) {
        if actual == Type::Null {
            return Ok("None".to_owned());
        }
        if actual.optional() == Some(expected) {
            return Ok(format!("Some({expression})"));
        }
    }
    bail!("expression type {actual:?} does not match {expected:?}")
}

fn boolean_expression(ty: Type, expression: &str) -> Result<String> {
    match ty {
        Type::Bool => Ok(expression.to_owned()),
        Type::OptionalBool => Ok(format!("({expression}).unwrap_or(false)")),
        Type::OptionalRecord => Ok(format!("({expression}).is_some()")),
        _ => bail!("expected a boolean expression"),
    }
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
            "input" | "true" | "false" | "null" | "not" | "and" | "or" | "abs" | "clamp"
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
    if let Some((root, member)) = path.split_once('.') {
        if state.contains_key(&format!("@localrecord:{root}")) {
            if state.contains_key(&format!("@sharedrecord:{root}")) {
                let borrow = if mutable { "borrow_mut" } else { "borrow" };
                if !mutable {
                    if let Some(bit) = model_optional_bit(member).filter(|_| state.get(path).is_some_and(|ty| ty.optional() == Some(*ty))) {
                        return format!("{{ let item = local_{root}.borrow(); if item.f_presence & {bit} != 0 {{ Some(item.f_{member}) }} else {{ None }} }}");
                    }
                }
                return format!("local_{root}.{borrow}().f_{member}");
            }
            return format!("local_{root}.f_{member}");
        }
    }
    if let Some((root, member)) = optional_record_parent(path, state) {
        if mutable {
            return format!(
                "{}.as_mut().ok_or_else(|| String::from({:?}))?{}",
                field(root),
                format!("cannot assign {path}: nullable record {root} is null"),
                field(member).trim_start_matches("self"),
            );
        }
        let access = format!("value{}", field(member).trim_start_matches("self"));
        let access = if state.get(path) == Some(&Type::String) {
            format!("{access}.clone()")
        } else {
            access
        };
        return format!("{}.as_ref().map(|value| {access})", field(root));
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

fn model_optional_bit(member: &str) -> Option<u8> {
    match member {
        "z" => Some(1),
        "angle" => Some(2),
        "pitch" => Some(4),
        "scale" => Some(8),
        "visible" => Some(16),
        _ => None,
    }
}

fn collection_access(root: &str, state: &BTreeMap<String, Type>) -> String {
    if state.contains_key(&format!("@localcollection:{root}")) {
        if state.contains_key(&format!("@sharedarray:{root}")) {
            if state.contains_key(&format!("@optionalarray:{root}")) {
                format!("local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow()", format!("cannot access null model array {root}"))
            } else {
                format!("local_{root}.borrow()")
            }
        } else {
            format!("local_{root}")
        }
    } else {
        format!("self.f_{root}")
    }
}

fn collection_access_mut(root: &str, state: &BTreeMap<String, Type>) -> String {
    if state.contains_key(&format!("@sharedarray:{root}")) {
        if state.contains_key(&format!("@optionalarray:{root}")) {
            format!("local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow_mut()", format!("cannot access null model array {root}"))
        } else {
            format!("local_{root}.borrow_mut()")
        }
    } else {
        collection_access(root, state)
    }
}

fn shared_collection_type<'a>(root: &str, state: &'a BTreeMap<String, Type>) -> Option<&'a str> {
    state.keys().find_map(|key| key.strip_prefix(&format!("@shared:{root}:")))
}

fn collection_element(source: &str) -> Option<(&str, &str)> {
    let (root, rest) = source.split_once('[')?;
    let index = rest.strip_suffix(']')?;
    (identifier(root) && !index.is_empty()).then_some((root, index))
}

fn optional_record_parent<'a>(
    path: &'a str,
    state: &BTreeMap<String, Type>,
) -> Option<(&'a str, &'a str)> {
    path.match_indices('.').find_map(|(index, _)| {
        let root = &path[..index];
        (state.get(root) == Some(&Type::OptionalRecord)).then_some((root, &path[index + 1..]))
    })
}

fn array_length(root: &str, state: &BTreeMap<String, Type>) -> Option<String> {
    if state.contains_key(&format!("@dynamic:{root}")) {
        return Some(format!("({}.len() as f64)", collection_access(root, state)));
    }
    if let Some(length) = state.keys().find_map(|key| {
        key.strip_prefix(&format!("@fixed:{root}:"))
            .and_then(|length| length.parse::<usize>().ok())
    }) {
        return Some(format!("{length:?}_f64"));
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
    ensure!(count > 0, "cannot index empty fixed state array {root}");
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
            } else if matches!(c, '&' | '|') && chars.peek() == Some(&c) {
                symbol.push(chars.next().unwrap());
            }
            ensure!(
                [
                    "+", "-", "*", "/", "%", "(", ")", ".", ",", "?", ":", "!", "==", "!=", "<",
                    ">", "<=", ">=", "[", "]", "&&", "||"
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
    fn borrowed_string_operand(&self, start: usize, end: usize) -> Option<String> {
        match &self.tokens[start..end] {
            [Token::String(value)] => Some(format!("{value:?}")),
            [Token::Name(name)] if self.state.get(name) == Some(&Type::String) => {
                Some(format!("&{}", state_access(name, self.state, false)))
            }
            _ => None,
        }
    }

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
            Token::Name(name) if name == "null" => (Type::Null, "()".to_owned()),
            Token::Name(name) if name == "not" => {
                let (ty, expr) = self.expression(7)?;
                let expr = boolean_expression(ty, &expr).context("not requires a boolean")?;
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
                let mut root = root.clone();
                self.position += 1;
                while self.symbol(".") || self.symbol("[") {
                    if self.symbol(".") {
                        self.position += 1;
                        let Some(Token::Name(part)) = self.tokens.get(self.position) else {
                            bail!("len requires a state array path");
                        };
                        root.push('.');
                        root.push_str(part);
                        self.position += 1;
                    } else {
                        self.position += 1;
                        let Some(Token::Number(index)) = self.tokens.get(self.position) else {
                            bail!("len array path requires literal indices");
                        };
                        let index: f64 = index.trim_end_matches("_f64").parse()?;
                        ensure!(
                            index >= 0.0 && index.fract() == 0.0 && index <= 1023.0,
                            "len array path index must be an integer in 0..1024"
                        );
                        root.push_str(&format!("[{}]", index as usize));
                        self.position += 1;
                        self.consume("]")?;
                    }
                }
                self.consume(")")?;
                ensure!(
                    optional_record_parent(&root, self.state).is_none(),
                    "len of arrays inside nullable records is not supported"
                );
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
                    let mut member = member.clone();
                    self.position += 1;
                    if self.symbol(".") {
                        self.consume(".")?;
                        let Some(Token::Name(child)) = self.tokens.get(self.position) else {
                            bail!("expected nested model property");
                        };
                        member.push('.');
                        member.push_str(child);
                        self.position += 1;
                    }
                    let ty = *self
                        .state
                        .get(&format!("{root}[0].{member}"))
                        .with_context(|| format!("unknown model instance property {member}"))?;
                    let collection = collection_access(&root, self.state);
                    let element = format!("{collection}[guppie_index({index}, {collection}.len(), {root:?})?]");
                    let access = if let Some((reference, field)) = member.split_once('.') {
                        ensure!(self.state.contains_key(&format!("@modelref:{root}:{reference}")),
                            "unsupported nested model reference {reference}");
                        let read = if let Some(bit) = model_optional_bit(field) {
                            format!("{{ let item = child.borrow(); if item.f_presence & {bit} != 0 {{ Some(item.f_{field}) }} else {{ None }} }}")
                        } else {
                            format!("child.borrow().f_{field}{}", if ty == Type::String { ".clone()" } else { "" })
                        };
                        let parent = if self.state.contains_key(&format!("@sharedarray:{root}")) {
                            format!("let object = {element}.clone(); let parent = object.borrow();")
                        } else {
                            format!("let parent = {element}.borrow();")
                        };
                        format!("{{ {parent} let child = parent.f_references.get({reference:?}).cloned().ok_or_else(|| format!(\"missing nested model reference {reference}\"))?; drop(parent); let value = {read}; value }}")
                    } else if let Some(bit) = model_optional_bit(&member).filter(|_|
                        self.state.contains_key(&format!("@localmodel:{root}"))
                            && ty.optional() == Some(ty))
                    {
                        let borrow = if self.state.contains_key(&format!("@sharedarray:{root}")) {
                            format!("let object = {element}.clone(); let item = object.borrow();")
                        } else {
                            format!("let item = {element}.borrow();")
                        };
                        format!("{{ {borrow} if item.f_presence & {bit} != 0 {{ Some(item.f_{member}) }} else {{ None }} }}")
                    } else if shared_collection_type(&root, self.state).is_some() {
                        format!("{element}.borrow().f_{member}")
                    } else {
                        format!("{element}.f_{member}")
                    };
                    let value = if !member.contains('.') && matches!(ty, Type::String | Type::OptionalString) {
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
                            let value = if matches!(ty, Type::String | Type::OptionalString) {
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
                        if let Some(value_type) = self.state.get(&format!("@map:{path}")) {
                            let (key_type, key) = self.expression(0)?;
                            ensure!(key_type == Type::String, "native map keys must be strings");
                            self.consume("]")?;
                            let access = state_access(&path, self.state, false);
                            let (result_type, value) = match value_type {
                                Type::Bool => (
                                    Type::OptionalBool,
                                    format!("{{ let key = {key}; {access}.get(&key).copied() }}"),
                                ),
                                Type::Number => (
                                    Type::Number,
                                    format!(
                                        "{{ let key = {key}; match {access}.get(&key) {{ Some(value) => *value, None => return Err(format!(\"missing key {{:?}} in native map {path}\", key)) }} }}"
                                    ),
                                ),
                                Type::String => (
                                    Type::String,
                                    format!(
                                        "{{ let key = {key}; match {access}.get(&key) {{ Some(value) => value.clone(), None => return Err(format!(\"missing key {{:?}} in native map {path}\", key)) }} }}"
                                    ),
                                ),
                                _ => unreachable!("maps contain non-null scalar values"),
                            };
                            let result = self.expression_tail((result_type, value), min);
                            self.depth -= 1;
                            return result;
                        }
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
                    .and_then(|root| {
                        if optional_record_parent(root, self.state).is_some() {
                            None
                        } else {
                            array_length(root, self.state)
                        }
                    });
                let optional_array = path.strip_suffix(".length")
                    .filter(|root| self.state.contains_key(&format!("@optionalarray:{root}")));
                let mut ty = if length.is_some() {
                    if optional_array.is_some() { Type::OptionalNumber } else { Type::Number }
                } else {
                    *self
                        .state
                        .get(&path)
                        .with_context(|| format!("unknown name {path}"))?
                };
                if optional_record_parent(&path, self.state).is_some() {
                    ty = ty.optional().context("nullable record fields must be scalar")?;
                }
                let access = if let Some(root) = optional_array {
                    format!("local_{root}.as_ref().map(|array| array.borrow().len() as f64)")
                } else {
                    length.unwrap_or_else(|| state_access(&path, self.state, false))
                };
                (
                    ty,
                    if ty == Type::OptionalRecord {
                        format!("(&{access})")
                    } else if matches!(ty, Type::String | Type::OptionalString) {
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
                if op == "!" {
                    let expr =
                        boolean_expression(ty, &expr).context("invalid unary operand")?;
                    (Type::Bool, format!("(!{expr})"))
                } else {
                    ensure!(ty == Type::Number, "invalid unary operand");
                    (Type::Number, format!("({}{expr})", if op == "+" { "" } else { &op }))
                }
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
                let condition = boolean_expression(left.0, &left.1)
                    .context("conditional expression requires a boolean")?;
                let yes = self.expression(0)?;
                self.consume(":")?;
                let no = self.expression(0)?;
                ensure!(
                    yes.0 != Type::OptionalRecord && no.0 != Type::OptionalRecord,
                    "nullable record ternaries require literal record branches in an assignment"
                );
                let ty = if yes.0 == no.0 {
                    yes.0
                } else if yes.0 == Type::Null {
                    no.0
                        .optional()
                        .context("conditional requires scalar branches")?
                } else if no.0 == Type::Null || yes.0.optional() == no.0.optional() {
                    yes.0
                        .optional()
                        .context("conditional requires scalar branches")?
                } else {
                    bail!("conditional branches have different types");
                };
                let yes = convert_expression(ty, yes.0, yes.1)?;
                let no = convert_expression(ty, no.0, no.1)?;
                left = (ty, format!("(if {condition} {{ {yes} }} else {{ {no} }})"));
                continue;
            }
            let op = match self.tokens.get(self.position) {
                Some(Token::Symbol(op)) | Some(Token::Name(op)) => op.as_str(),
                _ => break,
            };
            let (precedence, rust_op) = match op {
                "or" | "||" => (1, "||"),
                "and" | "&&" => (2, "&&"),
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
            let right_start = self.position;
            let right = self.expression(precedence + 1)?;
            let borrowed_right = if rust_op == "+" && right.0 == Type::String {
                self.borrowed_string_operand(right_start, self.position)
            } else {
                None
            };
            let (result, expression) = match rust_op {
                "&&" | "||" => {
                    let left = boolean_expression(left.0, &left.1)
                        .context("logical operators require booleans")?;
                    let right = boolean_expression(right.0, &right.1)
                        .context("logical operators require booleans")?;
                    (Type::Bool, format!("({left} {rust_op} {right})"))
                }
                "==" | "!=" => {
                    ensure!(
                        !matches!(left.0, Type::OptionalRecord) || right.0 == Type::Null,
                        "nullable records can only be compared with null"
                    );
                    ensure!(
                        !matches!(right.0, Type::OptionalRecord) || left.0 == Type::Null,
                        "nullable records can only be compared with null"
                    );
                    let equality = if left.0 == right.0 {
                        format!("({} == {})", left.1, right.1)
                    } else if left.0 == Type::Null || right.0 == Type::Null {
                        let value = if left.0 == Type::Null { &right } else { &left };
                        if value.0.optional() == Some(value.0) || value.0 == Type::OptionalRecord {
                            format!("({}).is_none()", value.1)
                        } else {
                            format!("{{ let _ = {}; false }}", value.1)
                        }
                    } else {
                        let ty = left.0.optional().context("equality requires scalar operands")?;
                        ensure!(
                            right.0.optional() == Some(ty),
                            "equality operands have different types"
                        );
                        let left = convert_expression(ty, left.0, left.1)?;
                        let right = convert_expression(ty, right.0, right.1)?;
                        format!("({left} == {right})")
                    };
                    let equality = if rust_op == "!=" {
                        format!("(!({equality}))")
                    } else {
                        equality
                    };
                    (Type::Bool, equality)
                }
                "<" | "<=" | ">" | ">=" => {
                    ensure!(
                        left.0 == Type::Number && right.0 == Type::Number,
                        "comparison requires numbers"
                    );
                    (Type::Bool, format!("({} {rust_op} {})", left.1, right.1))
                }
                "+" if left.0 == Type::String && right.0 == Type::String => (
                    Type::String,
                    format!(
                        "{{ let mut value = {}; value.push_str({}); value }}",
                        left.1, borrowed_right.unwrap_or_else(|| format!("&({})", right.1))
                    ),
                ),
                "+" if left.0 == Type::String && right.0 == Type::Bool => (
                    Type::String,
                    format!(
                        "{{ let mut value = {}; value.push_str(if {} {{ \"true\" }} else {{ \"false\" }}); value }}",
                        left.1, right.1
                    ),
                ),
                "+" if left.0 == Type::Bool && right.0 == Type::String => (
                    Type::String,
                    format!(
                        "{{ let left = {}; let right = {}; let mut value = String::from(if left {{ \"true\" }} else {{ \"false\" }}); value.push_str(right); value }}",
                        left.1, borrowed_right.unwrap_or_else(|| format!("&({})", right.1))
                    ),
                ),
                "+" if left.0 == Type::String && right.0 == Type::Number => (
                    Type::String,
                    format!(
                        "{{ let mut value = {}; let number = {}; value.push_str(ryu_js::Buffer::new().format(number)); value }}",
                        left.1, right.1
                    ),
                ),
                "+" if left.0 == Type::Number && right.0 == Type::String => (
                    Type::String,
                    format!(
                        "{{ let number = {}; let right = {}; let mut value = String::from(ryu_js::Buffer::new().format(number)); value.push_str(right); value }}",
                        left.1, borrowed_right.unwrap_or_else(|| format!("&({})", right.1))
                    ),
                ),
                "+" if left.0 == Type::String || right.0 == Type::String => {
                    bail!("native string concatenation supports only strings, booleans, and numbers")
                }
                _ => {
                    ensure!(
                        left.0 == Type::Number && right.0 == Type::Number,
                        "arithmetic requires numbers"
                    );
                    (Type::Number, format!("({} {rust_op} {})", left.1, right.1))
                }
            };
            left = (result, expression);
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

fn expression_list(inner: &str) -> Result<Vec<&str>> {
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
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
    Ok(parts)
}

fn object_fields(source: &str) -> Result<BTreeMap<String, String>> {
    let inner = source
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .context("model instance must be an object literal")?;
    let mut fields = BTreeMap::new();
    for part in expression_list(inner)? {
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

fn shape_type<'a>(path: &str, state: &'a BTreeMap<String, Type>) -> Option<&'a str> {
    state.keys().find_map(|key| key.strip_prefix(&format!("@shape:{path}:")))
}

fn shape_members(path: &str, state: &BTreeMap<String, Type>) -> BTreeSet<String> {
    state.keys().filter_map(|key|
        key.strip_prefix(&format!("@member:{path}:")).map(str::to_owned)
    ).collect()
}

fn compile_shape_expression(
    source: &str,
    path: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(depth <= 128, "structured replacement expression nesting exceeds 128");
    let source = source.trim();
    if state.contains_key(&format!("@recordarray:{path}")) {
        ensure!(state.contains_key(&format!("@sharedarray:{source}"))
            && state.contains_key(&format!("@localmodel:{source}")),
            "record model array {path} requires a shared local model array");
        let group = state.keys().find_map(|key|
            key.strip_prefix(&format!("@recordarraygroup:{path}:"))
        ).context("missing record model array type")?;
        ensure!(shared_collection_type(source, state) == Some(group),
            "record model array {path} requires a compatible model array");
        ensure!(!state.keys().any(|key| key.starts_with(&format!("@modelref:{source}:"))),
            "record model arrays with nested references are not supported");
        return Ok(if state.contains_key(&format!("@optionalarray:{source}")) {
            format!("local_{source}.as_ref().ok_or_else(|| String::from({:?}))?.clone()", format!("cannot store null model array {source}"))
        } else {
            format!("local_{source}.clone()")
        });
    }
    if state.get(path) == Some(&Type::OptionalRecord) {
        return compile_record_expression(source, path, state, input, inputs, depth + 1);
    }
    let record_type = shape_type(path, state);
    let array = state.keys().find_map(|key|
        key.strip_prefix(&format!("@fixed:{path}:"))
            .and_then(|length| length.parse::<usize>().ok())
    );
    if record_type.is_some() || array.is_some() {
        if let Some((condition, yes, no)) = record_conditional(source)? {
            let (ty, condition) = compile_expression(condition, state, input, inputs)?;
            let condition = boolean_expression(ty, &condition)?;
            let yes = compile_shape_expression(yes, path, state, input, inputs, depth + 1)?;
            let no = compile_shape_expression(no, path, state, input, inputs, depth + 1)?;
            return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
        }
    }
    if let Some(record_type) = record_type {
        let fields = object_fields(source)?;
        let members = shape_members(path, state);
        ensure!(
            fields.keys().cloned().collect::<BTreeSet<_>>() == members,
            "record {path} requires exactly its initial fields"
        );
        let mut values = String::new();
        for (member, expression) in fields {
            let expression = compile_shape_expression(
                &expression, &format!("{path}.{member}"), state, input, inputs, depth + 1,
            )?;
            values.push_str(&format!("f_{member}: {expression},"));
        }
        return Ok(format!("{record_type} {{ {values} }}"));
    }
    if let Some(length) = array {
        let inner = source.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
            .with_context(|| format!("fixed array {path} replacement requires an array literal"))?;
        let items = expression_list(inner)?;
        ensure!(items.len() == length, "fixed array {path} requires {length} elements");
        let mut values = String::new();
        for (index, item) in items.iter().enumerate() {
            let value = compile_shape_expression(
                item, &format!("{path}[{index}]"), state, input, inputs, depth + 1,
            )?;
            values.push_str(&format!("{value},"));
        }
        return Ok(format!("({values})"));
    }
    let expected = state.get(path).with_context(|| format!(
        "unsupported replacement field {path}; map replacement is not supported"
    ))?;
    let (ty, expression) = compile_expression(source, state, input, inputs)?;
    convert_expression(*expected, ty, expression)
        .with_context(|| format!("type mismatch replacing {path}"))
}

fn record_conditional(source: &str) -> Result<Option<(&str, &str, &str)>> {
    let (mut depth, mut quoted, mut escaped, mut question, mut nested) =
        (0_i32, false, false, None, 0_usize);
    for (index, ch) in source.char_indices() {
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
        match ch {
            '"' => quoted = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '?' if depth == 0 => {
                if question.is_some() {
                    nested += 1;
                } else {
                    question = Some(index);
                }
            }
            ':' if depth == 0 && question.is_some() => {
                if nested > 0 {
                    nested -= 1;
                } else {
                    let question = question.context("missing conditional question")?;
                    return Ok(Some((
                        source[..question].trim(),
                        source[question + 1..index].trim(),
                        source[index + 1..].trim(),
                    )));
                }
            }
            _ => {}
        }
        ensure!(depth >= 0, "invalid nullable record expression");
    }
    ensure!(!quoted && depth == 0 && question.is_none(), "invalid nullable record expression");
    Ok(None)
}

fn record_literals(
    source: &str,
    result: &mut Vec<BTreeMap<String, String>>,
    depth: usize,
) -> Result<()> {
    ensure!(depth <= 128, "nullable record expression nesting exceeds 128");
    if let Some((_, yes, no)) = record_conditional(source)? {
        record_literals(yes, result, depth + 1)?;
        record_literals(no, result, depth + 1)?;
    } else if source.trim_start().starts_with('{') {
        result.push(object_fields(source)?);
    }
    Ok(())
}

fn compile_record_expression(
    source: &str,
    root: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(depth <= 128, "nullable record expression nesting exceeds 128");
    let source = source.trim();
    if source == "null" {
        return Ok("None".to_owned());
    }
    if let Some((condition, yes, no)) = record_conditional(source)? {
        let (ty, condition) = compile_expression(condition, state, input, inputs)?;
        let condition = boolean_expression(ty, &condition)?;
        let yes = compile_record_expression(yes, root, state, input, inputs, depth + 1)?;
        let no = compile_record_expression(no, root, state, input, inputs, depth + 1)?;
        return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
    }
    let fields = object_fields(source)?;
    let members = shape_members(root, state);
    ensure!(
        fields.keys().cloned().collect::<BTreeSet<_>>() == members,
        "nullable record {root} requires exactly its declared fields"
    );
    let mut values = String::new();
    for (member, expression) in fields {
        let expression = compile_shape_expression(
            &expression, &format!("{root}.{member}"), state, input, inputs, depth + 1,
        )?;
        values.push_str(&format!("f_{member}: {expression},"));
    }
    let type_name = state.keys().find_map(|key|
        key.strip_prefix(&format!("@record:{root}:"))
    ).context("missing nullable record schema")?;
    Ok(format!("Some({type_name} {{ {values} }})"))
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

fn compile_generic_item(
    root: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut fields = object_fields(argument)?;
    let prefix = format!("{root}[0].");
    let mut values = Vec::new();
    for (name, ty) in state.iter().filter_map(|(path, ty)| path.strip_prefix(&prefix).map(|name| (name, ty))) {
        let expr = if let Some(value) = fields.remove(name) {
            let (actual, expr) = compile_expression(&value, state, input, input_names)?;
            if state.contains_key(&format!("@localcollection:{root}")) {
                convert_expression(*ty, actual, expr)
                    .with_context(|| format!("invalid type for {root} field {name}"))?
            } else {
                ensure!(actual == *ty, "invalid type for {root}.push {name}");
                expr
            }
        } else {
            ensure!(state.contains_key(&format!("@localcollection:{root}"))
                && ty.optional() == Some(*ty), "{root}.push requires {name}");
            "None".to_owned()
        };
        values.push(format!("f_{name}: {expr}"));
    }
    ensure!(fields.is_empty(), "unsupported {root}.push property");
    let type_root = shared_collection_type(root, state).unwrap_or(root);
    let item = format!("GuppieDynamic_{type_root} {{ {} }}", values.join(", "));
    if shared_collection_type(root, state).is_some() {
        Ok(format!("std::rc::Rc::new(std::cell::RefCell::new({item}))"))
    } else {
        Ok(item)
    }
}

fn compile_model_item(
    root: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut fields = object_fields(argument)?;
    let mut values = Vec::new();
    let mut presence = 0_u8;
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
        let value = fields.remove(name);
        if value.is_some() {
            presence |= model_optional_bit(name).unwrap_or(0);
        }
        let value = value
            .or_else(|| default.map(str::to_owned))
            .with_context(|| format!("{root} model object requires {name}"))?;
        let (actual, expr) = compile_expression(&value, state, input, input_names)?;
        ensure!(actual == ty, "invalid type for {root} model field {name}");
        values.push(format!("f_{name}: {expr}"));
    }
    let mut references = Vec::new();
    for (name, value) in fields {
        ensure!(state.contains_key(&format!("@modelref:{root}:{name}")),
            "unsupported model instance property {name}");
        let value = value.trim();
        let source_type = state.keys().find_map(|key|
            key.strip_prefix(&format!("@sharedrecordtype:{value}:"))
        ).context("nested model references require a shared local model record")?;
        ensure!(shared_collection_type(root, state) == Some(source_type),
            "nested model references require a compatible shared model record");
        references.push(format!("(String::from({name:?}), local_{value}.clone())"));
    }
    values.push(format!("f_references: std::collections::BTreeMap::from([{}])", references.join(", ")));
    values.push(format!("f_presence: {presence}"));
    let instance = format!("GuppieModelInstance {{ {} }}", values.join(", "));
    if shared_collection_type(root, state).is_some() {
        Ok(format!("std::rc::Rc::new(std::cell::RefCell::new({instance}))"))
    } else {
        Ok(instance)
    }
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
        if state.contains_key(&format!("@optionalarray:{root}"))
            && !state.contains_key("@optional-push-guard")
        {
            let mut guarded = state.clone();
            guarded.insert("@optional-push-guard".to_owned(), Type::Bool);
            let body = dynamic_statement(statement, &guarded, input, input_names)?
                .context("missing guarded model array push")?;
            return Ok(Some(format!("if local_{root}.is_some() {{\n{body}}}\n")));
        }
        if state.contains_key(&format!("@sharedrecord:{argument}")) {
            let source_type = state.keys().find_map(|key|
                key.strip_prefix(&format!("@sharedrecordtype:{argument}:"))
            ).context("missing shared local record type")?;
            ensure!(shared_collection_type(root, state) == Some(source_type),
                "sharing local records requires a compatible model collection");
            let collection = collection_access(root, state);
            return Ok(Some(format!(
                "let item = local_{argument}.clone();\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\nitem.borrow_mut().f_presence = 31;\n{collection}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        if let Some((source, index)) = collection_element(argument) {
            let target_type = shared_collection_type(root, state)
                .context("sharing elements requires compatible shared collections")?;
            ensure!(shared_collection_type(source, state) == Some(target_type),
                "sharing elements requires compatible shared collections");
            let (ty, index) = compile_expression(index, state, input, input_names)?;
            ensure!(ty == Type::Number, "collection index must be numeric");
            let source_access = collection_access(source, state);
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@localmodel:{source}"))
                && !state.contains_key(&format!("@localcollection:{root}"))
            {
                "item.borrow_mut().f_presence = 31;\n"
            } else {
                ""
            };
            return Ok(Some(format!(
                "let item = {source_access}[guppie_index({index}, {source_access}.len(), {source:?})?].clone();\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{defaults}{destination}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        if state.contains_key(&format!("@generic:{root}")) {
            let collection = collection_access(root, state);
            let item = compile_generic_item(root, argument, state, input, input_names)?;
            return Ok(Some(format!(
                "let item = {item};\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{collection}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        let instance = compile_model_item(root, argument, state, input, input_names)
            .with_context(|| format!("compiling {root}.push({argument})"))?;
        let collection = collection_access(root, state);
        let destination = collection_access_mut(root, state);
        return Ok(Some(format!(
            "let item = {instance};\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{destination}.push(item);\n",
            format!("{root} exceeds capacity 1024")
        )));
    }
    if let Some(target) = statement.strip_prefix("delete ") {
        if let Some((root, rest)) = target.trim().split_once('[') {
            if state.contains_key(&format!("@dynamic:{root}")) {
                let collection = collection_access(root, state);
                let destination = collection_access_mut(root, state);
                let index = rest.strip_suffix(']').context("invalid delete index")?;
                let (ty, expr) = compile_expression(index, state, input, input_names)?;
                ensure!(ty == Type::Number, "delete index must be numeric");
                return Ok(Some(format!(
                    "let index = guppie_index({expr}, {collection}.len(), {root:?})?;\n{destination}.remove(index);\n"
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

fn validate_dynamic_loop(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
) -> Result<()> {
    validate_dynamic_loop_transfer(steps, state, actions, None)
}

fn validate_dynamic_loop_transfer(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    transfer: Option<(&str, &str)>,
) -> Result<()> {
    fn validate(
        steps: &[ActionStep],
        state: &BTreeMap<String, Type>,
        actions: &HashMap<String, ActionDefinition>,
        active: &mut BTreeSet<String>,
        safe: &mut BTreeSet<String>,
        allow_loops: bool,
        transfer: Option<(&str, &str)>,
    ) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                if let Some(call) = statement.strip_prefix("call ") {
                    let (name, args) = call_parts(call);
                    let action = actions.get(name).with_context(|| format!("unknown action {name}"))?;
                    ensure!((args.is_empty() && action.params.is_empty())
                        || (action.params.len() == 1 && action.params[0] != "input"
                            && expression_list(args)?.len() == 1),
                        "dynamic collection calls require no arguments or one record argument");
                    if !safe.contains(name) {
                        ensure!(active.len() < 128, "dynamic collection call analysis exceeds 128 actions");
                        ensure!(active.insert(name.to_owned()), "recursive native action call involving {name} is not supported");
                        validate(&action.steps, state, actions, active, safe, true, None)
                            .with_context(|| format!("action {name} while a dynamic collection is in use"))?;
                        active.remove(name);
                        safe.insert(name.to_owned());
                    }
                }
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
                    let allowed_push = transfer.is_some_and(|(source, item)| {
                        source != root
                            && !state.contains_key(&format!("@localcollection:{root}"))
                            && shared_collection_type(source, state).is_some()
                            && shared_collection_type(source, state) == shared_collection_type(root, state)
                            && push_arguments(statement).ok().flatten() == Some((root, item))
                    });
                    ensure!(
                        !assignment_to_root
                            && (pushed_root != Some(root) || allowed_push)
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
                validate(steps, state, actions, active, safe, allow_loops, transfer)?;
                for branch in else_branches {
                    validate(&branch.steps, state, actions, active, safe, allow_loops, transfer)?;
                }
                validate(else_steps, state, actions, active, safe, allow_loops, transfer)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    validate(&case.steps, state, actions, active, safe, allow_loops, transfer)?;
                }
            }
            ActionStep::ForLoop { steps, .. } => {
                ensure!(allow_loops, "nested loops inside dynamic collection loops are not supported");
                validate(steps, state, actions, active, safe, true, None)?;
            }
        }
    }
    Ok(())
    }
    let mut scoped_state = state.clone();
    for root in state.keys().filter_map(|key| key.strip_prefix("@sharedarray:")) {
        let mut aliases = BTreeSet::from([root.to_owned()]);
        find_local_array_aliases(steps, &mut aliases);
        for alias in aliases {
            scoped_state.insert(format!("@dynamic:{alias}"), Type::Bool);
        }
    }
    validate(steps, &scoped_state, actions, &mut BTreeSet::new(), &mut BTreeSet::new(), false, transfer)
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

fn call_parts(source: &str) -> (&str, &str) {
    let source = source.trim();
    source.split_once(char::is_whitespace)
        .map_or((source, ""), |(name, args)| (name, args.trim()))
}

fn range_loop_names(steps: &[ActionStep], state: &mut BTreeMap<String, Type>) {
    for step in steps {
        match step {
            ActionStep::ForLoop { item_name, index_name, collection, steps } => {
                if collection.trim().starts_with("range(") {
                    for name in std::iter::once(item_name).chain(index_name.iter()) {
                        if !state.contains_key(name) {
                            state.insert(name.clone(), Type::Number);
                            state.insert(format!("@local:{name}"), Type::Number);
                        }
                    }
                }
                range_loop_names(steps, state);
            }
            ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                range_loop_names(steps, state);
                for branch in else_branches {
                    range_loop_names(&branch.steps, state);
                }
                range_loop_names(else_steps, state);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    range_loop_names(&case.steps, state);
                }
            }
            ActionStep::Statement(_) => {}
        }
    }
}

fn has_local_collections(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw.trim().strip_prefix("local ")
            .or_else(|| raw.trim().strip_prefix("let "))
            .and_then(assignment)
            .is_some_and(|(_, op, expression)| op == "=" && expression == "[]"),
        ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
            has_local_collections(steps) || else_branches.iter().any(|branch| has_local_collections(&branch.steps))
                || has_local_collections(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => has_local_collections(steps),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| has_local_collections(&case.steps)),
    })
}

fn contains_action_call(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw.trim().starts_with("call "),
        ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
            contains_action_call(steps)
                || else_branches.iter().any(|branch| contains_action_call(&branch.steps))
                || contains_action_call(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => contains_action_call(steps),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| contains_action_call(&case.steps)),
    })
}

fn references_name(steps: &[ActionStep], name: &str) -> bool {
    let bindings = BTreeMap::from([(name.to_owned(), "__guppie_caller_local__".to_owned())]);
    fn contains(source: &str, bindings: &BTreeMap<String, String>) -> bool {
        substitute_loop_names(source, bindings) != source
    }
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => contains(raw, &bindings),
        ActionStep::Conditional { condition, steps, else_branches, else_steps } => {
            contains(condition, &bindings)
                || references_name(steps, name)
                || else_branches.iter().any(|branch| {
                    contains(&branch.condition, &bindings) || references_name(&branch.steps, name)
                })
                || references_name(else_steps, name)
        }
        ActionStep::ForLoop { item_name, index_name, collection, steps } => {
            item_name == name || index_name.as_deref() == Some(name)
                || contains(collection, &bindings) || references_name(steps, name)
        }
        ActionStep::Match { expression, cases } => {
            contains(expression, &bindings) || cases.iter().any(|case| {
                contains(&case.pattern, &bindings) || references_name(&case.steps, name)
            })
        }
    })
}

fn may_replace_record(
    steps: &[ActionStep],
    root: &str,
    actions: &HashMap<String, ActionDefinition>,
    active: &mut BTreeSet<String>,
    cached: &mut BTreeMap<String, bool>,
) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            let statement = raw.trim();
            if assignment(statement).is_some_and(|(target, _, _)| target == root) {
                return true;
            }
            if let Some(name) = statement.strip_prefix("call ") {
                let (name, _) = call_parts(name);
                if let Some(replacement) = cached.get(name) {
                    return *replacement;
                }
                if !active.insert(name.to_owned()) {
                    return true;
                }
                let replacement = actions.get(name).is_none_or(|action| {
                    may_replace_record(&action.steps, root, actions, active, cached)
                });
                active.remove(name);
                cached.insert(name.to_owned(), replacement);
                replacement
            } else {
                false
            }
        }
        ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
            may_replace_record(steps, root, actions, active, cached)
                || else_branches.iter().any(|branch| {
                    may_replace_record(&branch.steps, root, actions, active, cached)
                })
                || may_replace_record(else_steps, root, actions, active, cached)
        }
        ActionStep::ForLoop { steps, .. } => may_replace_record(steps, root, actions, active, cached),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| {
            may_replace_record(&case.steps, root, actions, active, cached)
        }),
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
    let mut scoped_state = state.clone();
    let state = &mut scoped_state;
    let mut scoped_bindings = bindings.clone();
    let bindings = &mut scoped_bindings;
    let dynamic = state.contains_key("@checked");
    for (step_index, step) in steps.iter().enumerate() {
        match step {
            ActionStep::Statement(raw) => {
                let substituted = if raw.trim().starts_with("call ") {
                    raw.clone()
                } else {
                    substitute_loop_names(raw, bindings)
                };
                let statement = substituted.trim();
                if let Some(declaration) = statement.strip_prefix("local ").or_else(|| statement.strip_prefix("let ")) {
                    let (name, op, expression) = assignment(declaration)
                        .context("native local declaration requires an assignment")?;
                    ensure!(op == "=" && state_identifier(name), "invalid native local declaration");
                    ensure!(
                        !state.contains_key(name)
                            && !bindings.contains_key(name)
                            && shape_type(name, state).is_none()
                            && array_length(name, state).is_none()
                            && !state.contains_key(&format!("@dynamic:{name}"))
                            && !state.contains_key(&format!("@map:{name}"))
                            && !state.keys().any(|key| key.starts_with(&format!("{name}.")) || key.starts_with(&format!("{name}["))),
                        "native local {name} cannot shadow state or another local"
                    );
                    if expression == "[]" {
                        let remaining = &steps[step_index + 1..];
                        if let Some(group) = state.keys().find_map(|key|
                            key.strip_prefix(&format!("@localmodel:{name}:")).map(str::to_owned)
                        ) {
                            let mut aliases = BTreeSet::from([name.to_owned()]);
                            find_local_array_aliases(remaining, &mut aliases);
                            let shared_array = aliases.len() > 1
                                || aliases.iter().any(|alias| state.contains_key(&format!("@escapedarray:{alias}")));
                            let mut literals = Vec::new();
                            for alias in &aliases {
                                find_collection_items(remaining, alias, true, &mut literals)?;
                            }
                            let references = literals.iter().flat_map(|fields| fields.iter())
                                .filter_map(|(field, value)| {
                                    state.keys().any(|key| key.starts_with(&format!("@localmodelrecord:{}:", value.trim())))
                                        .then_some(field.clone())
                                }).collect::<BTreeSet<_>>();
                            for reference in references {
                                ensure!(literals.iter().all(|fields| fields.contains_key(&reference)),
                                    "nested model reference {name}.{reference} must be present in every local object");
                                state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
                                for (field, ty) in [
                                    ("x", Type::Number), ("y", Type::Number), ("z", Type::Number),
                                    ("model", Type::String), ("angle", Type::Number), ("pitch", Type::Number),
                                    ("scale", Type::Number), ("visible", Type::Bool),
                                ] {
                                    let ty = if model_optional_bit(field).is_some() {
                                        ty.optional().expect("model field is scalar")
                                    } else { ty };
                                    state.insert(format!("{name}[0].{reference}.{field}"), ty);
                                }
                            }
                            for (field, ty) in [
                                ("x", Type::Number), ("y", Type::Number), ("z", Type::Number),
                                ("model", Type::String), ("angle", Type::Number),
                                ("pitch", Type::Number), ("scale", Type::Number), ("visible", Type::Bool),
                            ] {
                                let ty = if model_optional_bit(field).is_some()
                                    && literals.iter().any(|fields| !fields.contains_key(field))
                                {
                                    ty.optional().expect("model field is scalar")
                                } else { ty };
                                state.insert(format!("{name}[0].{field}"), ty);
                            }
                            state.insert(format!("@dynamic:{name}"), Type::Bool);
                            state.insert(format!("@localcollection:{name}"), Type::Bool);
                            state.insert(format!("@localmodel:{name}"), Type::Bool);
                            state.insert(format!("@shared:{name}:{group}"), Type::Bool);
                            state.insert(format!("{name}.length"), Type::Number);
                            if shared_array {
                                state.insert(format!("@sharedarray:{name}"), Type::Bool);
                                result.push_str(&format!(
                                    "let mut local_{name}: std::rc::Rc<std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>>> = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));\n"
                                ));
                            } else {
                                result.push_str(&format!(
                                    "let mut local_{name}: Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>> = Vec::new();\n"
                                ));
                            }
                            continue;
                        }
                        let mut pushes = Vec::new();
                        find_collection_items(remaining, name, true, &mut pushes)?;
                        let mut inference_state = state.clone();
                        range_loop_names(remaining, &mut inference_state);
                        ensure!(!pushes.is_empty(), "local collection {name} requires an inferable flat scalar object");
                        let mut writes = BTreeMap::new();
                        find_local_collection_writes(remaining, name, &BTreeSet::new(), &mut writes);
                        let members = pushes.iter().flat_map(|fields| fields.keys().cloned())
                            .chain(writes.keys().cloned()).collect::<BTreeSet<_>>();
                        ensure!(!members.is_empty() && pushes.iter().all(|fields| !fields.is_empty()),
                            "local collection objects must not be empty");
                        let mut fields = String::new();
                        for field in members {
                            let ty = pushes.iter().filter_map(|fields| fields.get(&field))
                                .chain(writes.get(&field).into_iter().flatten()).find_map(|expression| {
                                compile_expression(expression, &inference_state, input, &mut BTreeSet::new())
                                    .ok().and_then(|(ty, _)| matches!(ty, Type::Bool | Type::Number | Type::String).then_some(ty))
                            }).with_context(|| format!("cannot infer scalar field {name}.{field}"))?;
                            let ty = if pushes.iter().any(|fields| !fields.contains_key(&field)) {
                                ty.optional().expect("scalar types have optional variants")
                            } else {
                                ty
                            };
                            state.insert(format!("{name}[0].{field}"), ty);
                            fields.push_str(&format!("f_{field}: {},", ty.rust_type()));
                        }
                        state.insert(format!("@dynamic:{name}"), Type::Bool);
                        state.insert(format!("@generic:{name}"), Type::Bool);
                        state.insert(format!("@localcollection:{name}"), Type::Bool);
                        state.insert(format!("{name}.length"), Type::Number);
                        result.push_str(&format!(
                            "#[allow(non_camel_case_types)] struct GuppieDynamic_{name} {{ {fields} }}\nlet mut local_{name}: Vec<GuppieDynamic_{name}> = Vec::new();\n"
                        ));
                        continue;
                    }
                    if state.contains_key(&format!("@recordarray:{expression}")) {
                        let (parent, member) = expression.split_once('.')
                            .context("record model array requires a top-level nullable record")?;
                        ensure!(state.get(parent) == Some(&Type::OptionalRecord) && identifier(member),
                            "record model array requires a top-level nullable record");
                        let group = state.keys().find_map(|key|
                            key.strip_prefix(&format!("@recordarraygroup:{expression}:"))
                        ).context("missing record model array type")?.to_owned();
                        for (field, ty) in [
                            ("x", Type::Number), ("y", Type::Number), ("model", Type::String),
                            ("z", Type::OptionalNumber), ("angle", Type::OptionalNumber),
                            ("pitch", Type::OptionalNumber), ("scale", Type::OptionalNumber),
                            ("visible", Type::OptionalBool),
                        ] {
                            state.insert(format!("{name}[0].{field}"), ty);
                        }
                        for marker in ["@dynamic", "@localcollection", "@localmodel", "@sharedarray", "@optionalarray"] {
                            state.insert(format!("{marker}:{name}"), Type::Bool);
                        }
                        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
                        state.insert(format!("{name}.length"), Type::Number);
                        result.push_str(&format!(
                            "let mut local_{name} = self.f_{parent}.as_ref().map(|record| record.f_{member}.clone());\n"
                        ));
                        continue;
                    }
                    if identifier(expression) && state.contains_key(&format!("@sharedarray:{expression}")) {
                        let prefix = format!("{expression}[0].");
                        let fields = state.iter().filter_map(|(key, ty)| {
                            key.strip_prefix(&prefix).map(|field| (format!("{name}[0].{field}"), *ty))
                        }).collect::<Vec<_>>();
                        state.extend(fields);
                        let references = state.keys().filter_map(|key|
                            key.strip_prefix(&format!("@modelref:{expression}:")).map(str::to_owned)
                        ).collect::<Vec<_>>();
                        for reference in references {
                            state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
                        }
                        let group = shared_collection_type(expression, state)
                            .context("missing shared model collection type")?.to_owned();
                        for marker in ["@dynamic", "@localcollection", "@localmodel", "@sharedarray"] {
                            state.insert(format!("{marker}:{name}"), Type::Bool);
                        }
                        if state.contains_key(&format!("@optionalarray:{expression}")) {
                            state.insert(format!("@optionalarray:{name}"), Type::Bool);
                        }
                        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
                        state.insert(format!("{name}.length"), Type::Number);
                        result.push_str(&format!("let mut local_{name} = local_{expression}.clone();\n"));
                        continue;
                    }
                    if identifier(expression)
                        && (shape_type(expression, state).is_some()
                            || state.get(expression) == Some(&Type::OptionalRecord)
                            || state.contains_key(&format!("@localrecord:{expression}")))
                    {
                        let remaining = &steps[step_index + 1..];
                        ensure!(!loop_local_written(remaining, name), "native record alias {name} cannot be reassigned");
                        ensure!(!loop_local_written(remaining, expression), "record {expression} cannot be replaced while alias {name} is in scope");
                        if !state.contains_key(&format!("@localrecord:{expression}")) {
                            ensure!(
                                !may_replace_record(remaining, expression, actions, &mut BTreeSet::new(), &mut BTreeMap::new()),
                                "an action call may replace record {expression} while alias {name} is in scope"
                            );
                        }
                        bindings.insert(name.to_owned(), expression.to_owned());
                        continue;
                    }
                    if let Some((root, index)) = expression.split_once('[') {
                        if let Some(index) = index.strip_suffix(']') {
                            if identifier(root) && state.contains_key(&format!("@dynamic:{root}")) {
                                let remaining = &steps[step_index + 1..];
                                ensure!(!loop_local_written(remaining, name), "native collection alias {name} cannot be reassigned");
                                validate_dynamic_loop(remaining, state, actions)
                                    .with_context(|| format!("while collection alias {name} is in scope"))?;
                                state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                                let (ty, index) = compile_expression(index, state, input, input_names)?;
                                ensure!(ty == Type::Number, "collection index must be numeric");
                                *budget = budget.checked_add(1).context("alias expansion overflow")?;
                                ensure!(*budget <= 4096, "native loop expansion exceeds 4096 iterations");
                                let mut local = format!("guppie_alias_index_{}", *budget);
                                while state.contains_key(&local) || bindings.contains_key(&local) {
                                    local.push('_');
                                }
                                state.insert(local.clone(), Type::Number);
                                state.insert(format!("@local:{local}"), Type::Number);
                                let collection = collection_access(root, state);
                                result.push_str(&format!(
                                    "let local_{local} = guppie_index({index}, {collection}.len(), {root:?})? as f64;\n"
                                ));
                                bindings.insert(name.to_owned(), format!("{root}[{local}]"));
                                continue;
                            }
                        }
                    }
                    if expression.starts_with('{') {
                        if let Some(group) = state.keys().find_map(|key|
                            key.strip_prefix(&format!("@localmodelrecord:{name}:")).map(str::to_owned)
                        ) {
                            let fields = object_fields(expression)?;
                            state.insert(format!("@sharedrecord:{name}"), Type::Bool);
                            state.insert(format!("@sharedrecordtype:{name}:{group}"), Type::Bool);
                            let instance = compile_model_item(name, expression, state, input, input_names)?;
                            for (field, ty) in [
                                ("x", Type::Number), ("y", Type::Number), ("z", Type::Number),
                                ("model", Type::String), ("angle", Type::Number),
                                ("pitch", Type::Number), ("scale", Type::Number), ("visible", Type::Bool),
                            ] {
                                let ty = if model_optional_bit(field).is_some() && !fields.contains_key(field) {
                                    ty.optional().expect("model field is scalar")
                                } else {
                                    ty
                                };
                                state.insert(format!("{name}.{field}"), ty);
                            }
                            state.insert(format!("@localrecord:{name}"), Type::Bool);
                            result.push_str(&format!(
                                "let local_{name} = std::rc::Rc::new(std::cell::RefCell::new({instance}));\n"
                            ));
                            continue;
                        }
                        let fields = object_fields(expression)?;
                        ensure!(!fields.is_empty(), "native local records must not be empty");
                        let mut types = String::new();
                        let mut values = String::new();
                        let mut local_fields = Vec::new();
                        let inner = expression.trim().strip_prefix('{').and_then(|v| v.strip_suffix('}'))
                            .context("local record requires an object literal")?;
                        for item in expression_list(inner)? {
                            let (key, _) = item.split_once(':').context("local record property needs a value")?;
                            let key = key.trim();
                            let key = if key.starts_with('"') {
                                serde_json::from_str::<String>(key)?
                            } else {
                                key.to_owned()
                            };
                            let (ty, value) = compile_expression(&fields[&key], state, input, input_names)?;
                            ensure!(matches!(ty, Type::Bool | Type::Number | Type::String), "native local record fields require non-null scalar values");
                            types.push_str(&format!("f_{key}: {},", ty.rust_type()));
                            values.push_str(&format!("f_{key}: {value},"));
                            local_fields.push((format!("{name}.{key}"), ty));
                        }
                        state.extend(local_fields);
                        state.insert(format!("@localrecord:{name}"), Type::Bool);
                        result.push_str(&format!(
                            "#[allow(non_camel_case_types)] struct GuppieLocal_{name} {{ {types} }}\n#[allow(unused_mut)] let mut local_{name} = GuppieLocal_{name} {{ {values} }};\n"
                        ));
                        continue;
                    }
                    let (ty, expression) = compile_expression(expression, state, input, input_names)?;
                    ensure!(matches!(ty, Type::Bool | Type::Number | Type::String), "native locals require non-null scalar values");
                    state.insert(name.to_owned(), ty);
                    state.insert(format!("@local:{name}"), ty);
                    let mutable = if loop_local_written(&steps[step_index + 1..], name) { "mut " } else { "" };
                    result.push_str(&format!("let {mutable}local_{name} = {expression};\n"));
                } else if statement == "stop" {
                    result.push_str(if in_loop {
                        "break;\n"
                    } else if dynamic {
                        "return Ok(());\n"
                    } else {
                        "return;\n"
                    });
                } else if let Some(condition) = statement.strip_prefix("stop when ") {
                    let (ty, expr) = compile_expression(condition, state, input, input_names)?;
                    let expr =
                        boolean_expression(ty, &expr).context("stop when requires a boolean")?;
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
                } else if let Some(call) = statement.strip_prefix("call ") {
                    if state.contains_key("@dynamic-call-guard") {
                        ensure!(!bindings.keys().any(|name| state.contains_key(name)
                            || shape_type(name, state).is_some()
                            || array_length(name, state).is_some()
                            || state.contains_key(&format!("@dynamic:{name}"))
                            || state.contains_key(&format!("@map:{name}"))),
                            "calls cannot use a loop variable that shadows state");
                    }
                    let (name, arguments) = call_parts(call);
                    ensure!(
                        identifier(name),
                        "native call requires an action name"
                    );
                    let action = actions
                        .get(name)
                        .with_context(|| format!("unknown action {name}"))?;
                    calls.insert(name.to_owned());
                    if action.params.is_empty() {
                        ensure!(arguments.is_empty(), "native call {name} takes no arguments");
                        result.push_str(&format!("self.a_{name}();\n"));
                        if dynamic {
                            result.push_str("if let Some(error) = &self.f_collection_error { return Err(error.clone()); }\n");
                        }
                    } else {
                        ensure!(action.params.len() == 1 && action.params[0] != "input",
                            "native calls support one record parameter");
                        let args = expression_list(arguments)?;
                        ensure!(args.len() == 1, "native call {name} requires one record argument");
                        let mut root = substitute_loop_names(args[0].trim(), bindings);
                        let element = root.split_once('[').and_then(|(collection, suffix)| {
                            suffix.strip_suffix(']').map(|index| (collection.to_owned(), index.to_owned()))
                        }).filter(|(collection, _)| identifier(collection)
                            && state.contains_key(&format!("@dynamic:{collection}")));
                        ensure!(!element.as_ref().is_some_and(|(collection, _)| state.contains_key(&format!("@localcollection:{collection}"))),
                            "passing local collection elements to actions is not supported");
                        let local_record = state.contains_key(&format!("@localrecord:{root}"));
                        ensure!(element.is_some() || (identifier(&root)
                            && (local_record || shape_type(&root, state).is_some() || state.get(&root) == Some(&Type::OptionalRecord))),
                            "native record arguments require a local, state, or dynamic collection record");
                        let param = &action.params[0];
                        ensure!(!loop_local_written(&action.steps, param)
                            && !loop_local_written(&action.steps, &root),
                            "native record argument cannot be reassigned or replaced");
                        if element.is_some() {
                            validate_dynamic_loop(&action.steps, state, actions)
                                .with_context(|| format!("while passing collection element to {name}"))?;
                        } else if local_record {
                            ensure!(!contains_action_call(&action.steps),
                                "calls inside actions receiving a local record are not supported");
                            ensure!(param == &root || !references_name(&action.steps, &root),
                                "called action cannot access caller local {root} by name");
                        } else {
                            ensure!(
                                !may_replace_record(&action.steps, &root, actions, &mut BTreeSet::new(), &mut BTreeMap::new()),
                                "an action call may replace record {root} while it is passed by reference"
                            );
                        }
                        ensure!(!state.contains_key(&format!("@action:{name}")),
                            "recursive native action call involving {name} is not supported");
                        ensure!(state.keys().filter(|key| key.starts_with("@action:")).count() < 128,
                            "native record-parameter action nesting exceeds 128");
                        *budget = budget.checked_add(1).context("action expansion overflow")?;
                        ensure!(*budget <= 4096, "native action expansion exceeds 4096");
                        let mut callee_state = state.clone();
                        callee_state.retain(|key, _| !key.starts_with("@localmodel:")
                            && !key.starts_with("@localmodelrecord:") && !key.starts_with("@escapedarray:"));
                        let locals = state.keys().filter_map(|key| {
                            key.strip_prefix("@local:")
                                .or_else(|| key.strip_prefix("@localrecord:"))
                                .or_else(|| key.strip_prefix("@localcollection:"))
                        }).filter(|name| !local_record || *name != root).collect::<Vec<_>>();
                        callee_state.retain(|key, _| !locals.iter().any(|local| {
                            key == *local || key.starts_with(&format!("{local}."))
                                || key.starts_with(&format!("{local}["))
                                || key == &format!("@local:{local}")
                                || key == &format!("@localrecord:{local}")
                                || key == &format!("@sharedrecord:{local}")
                                || key.starts_with(&format!("@sharedrecordtype:{local}:"))
                                || key == &format!("@localcollection:{local}")
                                || key == &format!("@sharedarray:{local}")
                                || key == &format!("@optionalarray:{local}")
                                || key == &format!("@dynamic:{local}")
                                || key == &format!("@generic:{local}")
                        }));
                        if let Some((collection, index)) = element {
                            let (ty, index) = compile_expression(&index, state, input, input_names)?;
                            ensure!(ty == Type::Number, "collection index must be numeric");
                            let mut local = format!("guppie_argument_index_{}", *budget);
                            while callee_state.contains_key(&local) || bindings.contains_key(&local) {
                                local.push('_');
                            }
                            result.push_str(&format!(
                                "let local_{local} = guppie_index({index}, self.f_{collection}.len(), {collection:?})? as f64;\n"
                            ));
                            callee_state.insert(local.clone(), Type::Number);
                            callee_state.insert(format!("@local:{local}"), Type::Number);
                            callee_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                            root = format!("{collection}[{local}]");
                        }
                        callee_state.insert(format!("@action:{name}"), Type::Bool);
                        let callee_bindings = BTreeMap::from([(param.clone(), root)]);
                        let body = compile_steps(
                            &action.steps, &callee_state, actions, sounds, music, false,
                            calls, input_names, &callee_bindings, false, budget,
                        ).with_context(|| format!("record-parameter action {name}"))?;
                        if dynamic {
                            result.push_str(&format!("(|| -> Result<(), String> {{\n{body} Ok(())\n}})()?;\n"));
                        } else {
                            result.push_str(&format!("(|| {{\n{body} }})();\n"));
                        }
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
                    if push_arguments(statement)?.is_some_and(|(root, _)| state.contains_key(&format!("@localcollection:{root}"))) {
                        ensure!(!statement.starts_with("array.push("),
                            "local collections require method-style push");
                        *budget = budget.checked_add(1).context("local collection expansion overflow")?;
                        ensure!(*budget <= 1024, "local collection construction exceeds 1024 expanded steps");
                    }
                    result.push_str(&compiled);
                } else if let Some((target, op, expression)) = assignment(statement) {
                    if state.get(target) == Some(&Type::OptionalRecord) {
                        ensure!(op == "=", "nullable records require simple assignment");
                        let expression = compile_record_expression(
                            expression, target, state, input, input_names, 0,
                        )?;
                        result.push_str(&format!("{} = {expression};\n", field(target)));
                        continue;
                    }
                    if shape_type(target, state).is_some()
                        || state.keys().any(|key| key.starts_with(&format!("@fixed:{target}:")))
                    {
                        ensure!(op == "=", "structured replacement requires simple assignment");
                        let expression = compile_shape_expression(
                            expression, target, state, input, input_names, 0,
                        )?;
                        let access = state_access(target, state, true);
                        result.push_str(&format!("{{ let value = {expression}; {access} = value; }}\n"));
                        continue;
                    }
                    if let Some(root) = target.strip_suffix(".length") {
                        ensure!(
                            !state.contains_key(&format!("@dynamic:{root}")),
                            "dynamic collection length is read-only"
                        );
                        ensure!(
                            array_length(root, state).is_none(),
                            "state array length is read-only"
                        );
                    }
                    if state.contains_key(&format!("@dynamic:{target}")) {
                        let collection = collection_access(target, state);
                        let shared_array = state.contains_key(&format!("@sharedarray:{target}"));
                        let optional_array = state.contains_key(&format!("@optionalarray:{target}"));
                        ensure!(op == "=", "invalid collection assignment");
                        if expression == "[]" {
                            if shared_array {
                                let value = "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))";
                                let value = if optional_array { format!("Some({value})") } else { value.to_owned() };
                                result.push_str(&format!("local_{target} = {value};\n"));
                            } else {
                                result.push_str(&format!("{collection}.clear();\n"));
                            }
                            continue;
                        }
                        if state.contains_key(&format!("@localcollection:{target}")) {
                            if let Some(inner) = expression.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                                let items = expression_list(inner)?;
                                ensure!(items.len() <= 1024, "local collection {target} exceeds capacity 1024");
                                *budget = budget.checked_add(items.len()).context("local collection expansion overflow")?;
                                ensure!(*budget <= 1024, "local collection construction exceeds 1024 expanded steps");
                                let items = items.iter().map(|item| {
                                    if state.contains_key(&format!("@generic:{target}")) {
                                        compile_generic_item(target, item, state, input, input_names)
                                    } else {
                                        compile_model_item(target, item, state, input, input_names)
                                    }
                                }).collect::<Result<Vec<_>>>()?;
                                if shared_array {
                                    let value = format!("std::rc::Rc::new(std::cell::RefCell::new(vec![{}]))", items.join(", "));
                                    let value = if optional_array { format!("Some({value})") } else { value };
                                    result.push_str(&format!("local_{target} = {value};\n"));
                                } else {
                                    result.push_str(&format!("{collection} = vec![{}];\n", items.join(", ")));
                                }
                                continue;
                            }
                        }
                        if shared_array && state.contains_key(&format!("@sharedarray:{expression}")) {
                            let fields = |root: &str| state.iter().filter_map(|(key, ty)| {
                                key.strip_prefix(&format!("{root}[0].")).map(|field| (field.to_owned(), *ty))
                            }).collect::<BTreeMap<_, _>>();
                            let references = |root: &str| state.keys().filter_map(|key| {
                                key.strip_prefix(&format!("@modelref:{root}:")).map(str::to_owned)
                            }).collect::<BTreeSet<_>>();
                            ensure!(shared_collection_type(target, state) == shared_collection_type(expression, state)
                                && fields(target) == fields(expression)
                                && references(target) == references(expression),
                                "model array aliases require compatible collection types");
                            let source_optional = state.contains_key(&format!("@optionalarray:{expression}"));
                            ensure!(optional_array || !source_optional,
                                "assigning a nullable model array to a non-null local is not supported");
                            let value = match (optional_array, source_optional) {
                                (true, false) => format!("Some(local_{expression}.clone())"),
                                _ => format!("local_{expression}.clone()"),
                            };
                            result.push_str(&format!("local_{target} = {value};\n"));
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
                            if shared_array {
                                let new_array = "std::rc::Rc::new(std::cell::RefCell::new(items))";
                                let new_array = if optional_array { format!("Some({new_array})") } else { new_array.to_owned() };
                                let items = if optional_array {
                                    format!("local_{target}.as_ref().map(|array| array.borrow().clone()).unwrap_or_default()")
                                } else {
                                    format!("{collection}.clone()")
                                };
                                result.push_str(&format!(
                                    "{{ let index: f64 = {index}; let mut items = {items}; let index = index.trunc(); if index >= 0.0 && index < items.len() as f64 {{ items.remove(index as usize); }} local_{target} = {new_array}; }}\n"
                                ));
                            } else {
                                result.push_str(&format!(
                                    "{{ let index: f64 = {index}; let index = index.trunc(); if index >= 0.0 && index < {collection}.len() as f64 {{ {collection}.remove(index as usize); }} }}\n"
                                ));
                            }
                            continue;
                        }
                        ensure!(
                            !state.contains_key(&format!("@generic:{target}")),
                            "generic dynamic collections support only [], remove_at, and push"
                        );
                        ensure!(!state.contains_key(&format!("@localcollection:{target}")),
                            "local model collections do not support filter assignment");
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
                        let visible = if shared_collection_type(target, state).is_some() {
                            "item.borrow().f_visible"
                        } else {
                            "item.f_visible"
                        };
                        result.push_str(&format!("self.f_{target}.retain(|item| {visible});\n"));
                        continue;
                    }
                    if let Some((root, suffix)) = target.split_once('[') {
                        if let Some(expected) = state.get(&format!("@map:{root}")) {
                            let key = suffix
                                .strip_suffix(']')
                                .context("native map assignment requires a closing bracket")?;
                            let (key_type, key) =
                                compile_expression(key, state, input, input_names)?;
                            let (ty, expr) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(key_type == Type::String, "native map keys must be strings");
                            ensure!(ty == *expected, "type mismatch assigning {target}");
                            ensure!(op == "=", "native map assignment does not support compound operators");
                            let access = state_access(root, state, true);
                            result.push_str(&format!(
                                "let key = {key};\nlet value = {expr};\n{access}.insert(key, value);\n"
                            ));
                            continue;
                        }
                        if state.contains_key(&format!("@dynamic:{root}")) {
                            let collection = collection_access(root, state);
                            let (index, member) = suffix
                                .split_once("].")
                                .context("invalid collection assignment target")?;
                            if let Some((reference, field)) = member.split_once('.') {
                                ensure!(identifier(reference) && identifier(field)
                                    && state.contains_key(&format!("@modelref:{root}:{reference}")),
                                    "unsupported nested model reference {reference}");
                                let expected = *state.get(&format!("{root}[0].{member}"))
                                    .with_context(|| format!("unknown nested model property {member}"))?;
                                let (index_type, index) = compile_expression(index, state, input, input_names)?;
                                ensure!(index_type == Type::Number, "collection index must be numeric");
                                let (ty, expr) = compile_expression(expression, state, input, input_names)?;
                                let presence = if let Some(bit) = model_optional_bit(field) {
                                    ensure!(op == "=" && ty != Type::Null && ty != expected && ty.optional() == Some(expected),
                                        "optional model fields require a non-null scalar assignment");
                                    format!("item.f_presence |= {bit};")
                                } else {
                                    ensure!(op == "=" || expected == Type::Number, "compound assignment requires a number");
                                    String::new()
                                };
                                let expr = if presence.is_empty() {
                                    convert_expression(expected, ty, expr)
                                        .with_context(|| format!("type mismatch assigning {target}"))?
                                } else { expr };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; let child = {collection}[index].borrow().f_references.get({reference:?}).cloned().ok_or_else(|| format!(\"missing nested model reference {reference}\"))?; let value = {expr}; let mut item = child.borrow_mut(); item.f_{field} {op} value; {presence} }}\n"
                                ));
                                continue;
                            }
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
                            if state.contains_key(&format!("@localmodel:{root}"))
                                && expected.optional() == Some(expected)
                            {
                                let bit = model_optional_bit(member).context("invalid optional model field")?;
                                ensure!(op == "=" && ty != Type::Null && ty != expected && ty.optional() == Some(expected),
                                    "optional model fields require a non-null scalar assignment");
                                let borrow = if state.contains_key(&format!("@sharedarray:{root}")) {
                                    format!("let object = {collection}[index].clone(); let mut item = object.borrow_mut();")
                                } else {
                                    format!("let mut item = {collection}[index].borrow_mut();")
                                };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; let value = {expr}; {borrow} item.f_{member} = value; item.f_presence |= {bit}; }}\n"
                                ));
                                continue;
                            }
                            let expr = convert_expression(expected, ty, expr)
                                .with_context(|| format!("type mismatch assigning {target}"))?;
                            ensure!(
                                op == "=" || expected == Type::Number,
                                "compound assignment requires a number"
                            );
                            let access = if shared_collection_type(root, state).is_some() {
                                format!("{collection}[index].borrow_mut().f_{member}")
                            } else {
                                format!("{collection}[index].f_{member}")
                            };
                            result.push_str(&format!(
                                "let index = guppie_index({index}, {collection}.len(), {root:?})?;\nlet value = {expr};\n{access} {op} value;\n"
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
                                let expr = convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?;
                                ensure!(
                                    op == "=" || expected == Type::Number,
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
                    if let Some((root, member)) = target.split_once('.') {
                        if state.contains_key(&format!("@sharedrecord:{root}")) {
                            if let Some(bit) = model_optional_bit(member).filter(|_| expected.optional() == Some(expected)) {
                                ensure!(op == "=", "compound assignment requires a number");
                                ensure!(ty != Type::Null && ty.optional() == Some(expected) && ty != expected,
                                    "optional model fields require a non-null scalar assignment");
                                result.push_str(&format!(
                                    "{{ let value = {expr}; let mut item = local_{root}.borrow_mut(); item.f_{member} = value; item.f_presence |= {bit}; }}\n"
                                ));
                                continue;
                            }
                        }
                    }
                    let expr = convert_expression(expected, ty, expr)
                        .with_context(|| format!("type mismatch assigning {target}"))?;
                    ensure!(
                        op == "=" || expected == Type::Number,
                        "compound assignment requires a number"
                    );
                    let access = state_access(target, state, true);
                    if access.contains(".get_mut(") || access.contains(".as_mut(") || access.contains(".borrow_mut(") {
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
                let expr = boolean_expression(ty, &expr).context("if requires a boolean")?;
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
                    let expr = boolean_expression(ty, &expr).context("else if requires a boolean")?;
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
                if let Some(inner) = collection.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                    let items = expression_list(inner)?;
                    ensure!(!items.is_empty(), "native literal loops require at least one item");
                    ensure!(items.len() <= 1024, "native literal loops support at most 1024 items");
                    *budget = budget.checked_add(items.len()).context("loop expansion overflow")?;
                    ensure!(*budget <= 4096, "native loop expansion exceeds 4096 iterations");
                    if contains_action_call(steps) {
                        for name in std::iter::once(item_name).chain(index_name.iter()) {
                            ensure!(!state.contains_key(name)
                                && shape_type(name, state).is_none()
                                && array_length(name, state).is_none()
                                && !state.contains_key(&format!("@dynamic:{name}"))
                                && !state.contains_key(&format!("@map:{name}")),
                                "calls cannot use a loop variable that shadows state");
                        }
                    }
                    result.push_str("loop {\n");
                    for (index, item) in items.iter().enumerate() {
                        let value: serde_json::Value = serde_json::from_str(item.trim())
                            .context("native literal loops require scalar JSON literals")?;
                        ensure!(value.is_boolean() || value.is_number() || value.is_string(),
                            "native literal loops require non-null scalar literals");
                        let (ty, value) = compile_expression(item.trim(), state, input, input_names)?;
                        let mut inner_bindings = bindings.clone();
                        let mut loop_state = state.clone();
                        let mut local = format!("guppie_literal_item_{}", *budget);
                        while loop_state.contains_key(&local) || bindings.contains_key(&local) {
                            local.push('_');
                        }
                        inner_bindings.insert(item_name.clone(), local.clone());
                        loop_state.insert(local.clone(), ty);
                        loop_state.insert(format!("@local:{local}"), ty);
                        result.push_str(&format!("{{ let mut local_{local} = {value};\n"));
                        if let Some(name) = index_name {
                            let mut local = format!("guppie_literal_index_{}", *budget);
                            while loop_state.contains_key(&local) || bindings.contains_key(&local) {
                                local.push('_');
                            }
                            inner_bindings.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            result.push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
                        }
                        result.push_str(&compile_steps(
                            steps, &loop_state, actions, sounds, music, input, calls,
                            input_names, &inner_bindings, true, budget,
                        )?);
                        result.push_str("}\n");
                    }
                    result.push_str("break;\n}\n");
                    continue;
                }
                if let Some(args) = collection
                    .strip_prefix("range(")
                    .and_then(|text| text.strip_suffix(')'))
                {
                    let parts = args.split(',').map(str::trim).collect::<Vec<_>>();
                    ensure!(
                        (1..=3).contains(&parts.len()),
                        "range requires 1 to 3 arguments"
                    );
                    let dynamic_end = if parts.len() == 1 {
                        Some(parts[0])
                    } else if parts[0] == "0" && (parts.len() == 2 || parts[2] == "1") {
                        Some(parts[1])
                    } else {
                        None
                    };
                    let dynamic_root = dynamic_end.and_then(|end| {
                        end.strip_suffix(".length")
                            .or_else(|| end.strip_prefix("len(").and_then(|v| v.strip_suffix(')')))
                    }).filter(|root| state.contains_key(&format!("@dynamic:{root}")));
                    if let Some(root) = dynamic_root {
                        ensure!(!in_loop, "dynamic collection loops cannot be nested");
                        validate_dynamic_loop(steps, state, actions)?;
                        *budget = budget.checked_add(1).context("loop expansion overflow")?;
                        ensure!(*budget <= 4096, "native loop expansion exceeds 4096 iterations");
                        let mut position = format!("guppie_range_position_{}", *budget);
                        while state.contains_key(&position) {
                            position.push('_');
                        }
                        let mut item_local = format!("{position}_item");
                        while state.contains_key(&item_local) {
                            item_local.push('_');
                        }
                        let mut inner = bindings.clone();
                        let mut loop_state = state.clone();
                        loop_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                        inner.insert(item_name.clone(), item_local.clone());
                        loop_state.insert(item_local.clone(), Type::Number);
                        loop_state.insert(format!("@local:{item_local}"), Type::Number);
                        let index_local = if let Some(name) = index_name {
                            let mut local = format!("{position}_index");
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            Some(local)
                        } else {
                            None
                        };
                        let body = compile_steps(
                            steps, &loop_state, actions, sounds, music, input, calls,
                            input_names, &inner, true, budget,
                        )?;
                        let item_mut = if loop_local_written(steps, item_name) { "mut " } else { "" };
                        let collection = collection_access(root, state);
                        result.push_str(&format!(
                            "{{ let guppie_range_end = {collection}.len(); let mut {position} = 0_usize; while {position} < guppie_range_end {{\nlet {item_mut}local_{item_local} = {position} as f64;\n"
                        ));
                        if let Some(index) = index_local {
                            let index_mut = if index_name.as_ref().is_some_and(|name| loop_local_written(steps, name)) { "mut " } else { "" };
                            result.push_str(&format!("let {index_mut}local_{index} = {position} as f64;\n"));
                        }
                        result.push_str(&body);
                        result.push_str(&format!("{position} += 1;\n}} }}\n"));
                        continue;
                    }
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
                    validate_dynamic_loop_transfer(steps, state, actions, Some((&collection, item_name)))?;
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
                    loop_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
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
                    let access = collection_access(&collection, state);
                    let length = if state.contains_key(&format!("@optionalarray:{collection}")) {
                        format!("local_{collection}.as_ref().map(|array| array.borrow().len()).unwrap_or(0)")
                    } else {
                        format!("{access}.len()")
                    };
                    result.push_str(&format!(
                        "{{ let mut local_{position} = 0.0_f64; while local_{position} < {length} as f64 {{\n"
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
                        let initializer = if matches!(ty, Type::String | Type::OptionalString) {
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
            ActionStep::Match { expression, cases } => {
                let expression = substitute_loop_names(expression, bindings);
                let (ty, value) = compile_expression(&expression, state, input, input_names)?;
                ensure!(
                    matches!(ty, Type::Bool | Type::Number | Type::String),
                    "native match requires a non-null scalar value"
                );
                ensure!(!cases.is_empty(), "native match requires at least one case");
                result.push_str(&format!("{{ let guppie_match_value = {value};\n"));
                for (index, case) in cases.iter().enumerate() {
                    let pattern = case.pattern.trim();
                    let condition = if matches!(pattern, "else" | "_" | "default" | "*") {
                        "true".to_owned()
                    } else {
                        let alternatives = expression_list(pattern)?;
                        ensure!(!alternatives.is_empty(), "native match case requires a pattern");
                        alternatives.iter().map(|pattern| {
                            let pattern = substitute_loop_names(pattern, bindings);
                            let (pattern_ty, pattern) = compile_expression(&pattern, state, input, input_names)?;
                            ensure!(pattern_ty == ty, "native match case types must match the subject");
                            if ty == Type::Number {
                                Ok(format!("{{ let pattern = {pattern}; guppie_match_value == pattern || (guppie_match_value.is_nan() && pattern.is_nan()) }}"))
                            } else {
                                Ok(format!("guppie_match_value == ({pattern})"))
                            }
                        }).collect::<Result<Vec<_>>>()?.join(" || ")
                    };
                    result.push_str(if index == 0 { "if " } else { "else if " });
                    result.push_str(&format!("{condition} {{\n"));
                    result.push_str(&compile_steps(
                        &case.steps, state, actions, sounds, music, input, calls,
                        input_names, bindings, in_loop, budget,
                    )?);
                    result.push_str("}\n");
                }
                result.push_str("}\n");
            }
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
    pub map_types: BTreeMap<String, Type>,
    pub fixed_arrays: BTreeMap<String, usize>,
    pub nullable_records: BTreeMap<String, BTreeMap<String, Type>>,
    pub record_fields: BTreeMap<String, BTreeSet<String>>,
    pub record_model_arrays: BTreeSet<String>,
    /// Literal structured initial state, keyed by its top-level state name.
    pub structured: BTreeMap<String, serde_json::Value>,
    pub dynamic_collections: BTreeSet<String>,
    pub generic_collections: BTreeMap<String, BTreeMap<String, Type>>,
    pub shared_collections: BTreeSet<String>,
    pub checked_arrays: BTreeSet<String>,
    pub actions: BTreeMap<String, Vec<String>>,
    pub inputs: BTreeSet<String>,
}

fn find_collection_items(
    steps: &[ActionStep],
    root: &str,
    include_assignments: bool,
    result: &mut Vec<BTreeMap<String, String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((name, value)) = push_arguments(statement.trim())? {
                    if name == root {
                        if include_assignments || value.starts_with('{') {
                            result.push(object_fields(value)?);
                        }
                    }
                }
                if include_assignments {
                    if let Some((target, "=", expression)) = assignment(statement.trim()) {
                        if target == root {
                            if let Some(inner) = expression.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                                for item in expression_list(inner)? {
                                    result.push(object_fields(&item)?);
                                }
                            }
                        }
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_collection_items(steps, root, include_assignments, result)?;
                for branch in else_branches {
                    find_collection_items(&branch.steps, root, include_assignments, result)?;
                }
                find_collection_items(else_steps, root, include_assignments, result)?;
            }
            ActionStep::ForLoop { steps, .. } => find_collection_items(steps, root, include_assignments, result)?,
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_items(&case.steps, root, include_assignments, result)?;
                }
            }
        }
    }
    Ok(())
}

fn find_shared_collection_links(
    steps: &[ActionStep],
    candidates: &BTreeSet<String>,
    links: &mut BTreeSet<(String, String)>,
    loop_element: Option<(&str, &str)>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some((target, argument)) = push_arguments(raw.trim())? {
                    let source = collection_element(argument).map(|(source, _)| source)
                        .or_else(|| loop_element.and_then(|(name, source)| (argument == name).then_some(source)));
                    if let Some(source) = source {
                        if candidates.contains(target) && candidates.contains(source) {
                            links.insert((target.to_owned(), source.to_owned()));
                        }
                    }
                }
            }
            ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                find_shared_collection_links(steps, candidates, links, loop_element)?;
                for branch in else_branches {
                    find_shared_collection_links(&branch.steps, candidates, links, loop_element)?;
                }
                find_shared_collection_links(else_steps, candidates, links, loop_element)?;
            }
            ActionStep::ForLoop { item_name, collection, steps, .. } => {
                let source = collection.trim();
                let element = candidates.contains(source).then_some((item_name.as_str(), source));
                find_shared_collection_links(steps, candidates, links, element)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_shared_collection_links(&case.steps, candidates, links, loop_element)?;
                }
            }
        }
    }
    Ok(())
}

fn find_local_collection_names(steps: &[ActionStep], names: &mut BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some(declaration) = raw.trim().strip_prefix("local ").or_else(|| raw.trim().strip_prefix("let ")) {
                    if let Some((name, "=", "[]")) = assignment(declaration) {
                        names.insert(name.to_owned());
                    }
                }
            }
            ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                find_local_collection_names(steps, names);
                for branch in else_branches { find_local_collection_names(&branch.steps, names); }
                find_local_collection_names(else_steps, names);
            }
            ActionStep::ForLoop { steps, .. } => find_local_collection_names(steps, names),
            ActionStep::Match { cases, .. } => {
                for case in cases { find_local_collection_names(&case.steps, names); }
            }
        }
    }
}

fn find_local_array_aliases(steps: &[ActionStep], names: &mut BTreeSet<String>) {
    loop {
        let before = names.len();
        fn visit(steps: &[ActionStep], names: &mut BTreeSet<String>) {
            for step in steps {
                match step {
                    ActionStep::Statement(raw) => {
                        if let Some(declaration) = raw.trim().strip_prefix("local ").or_else(|| raw.trim().strip_prefix("let ")) {
                            if let Some((name, "=", source)) = assignment(declaration) {
                                if state_identifier(name) && names.contains(source) {
                                    names.insert(name.to_owned());
                                }
                            }
                        }
                    }
                    ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                        visit(steps, names);
                        for branch in else_branches { visit(&branch.steps, names); }
                        visit(else_steps, names);
                    }
                    ActionStep::ForLoop { steps, .. } => visit(steps, names),
                    ActionStep::Match { cases, .. } => {
                        for case in cases { visit(&case.steps, names); }
                    }
                }
            }
        }
        visit(steps, names);
        if names.len() == before { break; }
    }
}

fn local_model_collection_links(
    steps: &[ActionStep],
    candidates: &BTreeSet<String>,
    models: &BTreeSet<String>,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut local_names = BTreeSet::new();
    find_local_collection_names(steps, &mut local_names);
    let mut origins = BTreeMap::new();
    let mut extended = candidates.clone();
    for name in &local_names {
        let mut aliases = BTreeSet::from([name.clone()]);
        find_local_array_aliases(steps, &mut aliases);
        extended.extend(aliases.iter().cloned());
        origins.insert(name, aliases);
    }
    let mut links = BTreeSet::new();
    find_shared_collection_links(steps, &extended, &mut links, None)?;
    let mut result: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (target, source) in links {
        if models.contains(&target) {
            for (origin, aliases) in &origins {
                if aliases.contains(&source) {
                    result.entry((*origin).clone()).or_default().insert(target.clone());
                }
            }
        }
    }
    Ok(result)
}

fn find_local_model_record_links(
    steps: &[ActionStep],
    models: &BTreeSet<String>,
    locals: &BTreeSet<String>,
    links: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<()> {
    let mut locals = locals.clone();
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                if let Some(declaration) = statement.strip_prefix("local ").or_else(|| statement.strip_prefix("let ")) {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        locals.remove(name);
                        if expression.starts_with('{') {
                            locals.insert(name.to_owned());
                        }
                    }
                } else if let Some((target, argument)) = push_arguments(statement)? {
                    if models.contains(target) && locals.contains(argument) {
                        links.entry(argument.to_owned()).or_default().insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                find_local_model_record_links(steps, models, &locals, links)?;
                for branch in else_branches {
                    find_local_model_record_links(&branch.steps, models, &locals, links)?;
                }
                find_local_model_record_links(else_steps, models, &locals, links)?;
            }
            ActionStep::ForLoop { item_name, index_name, steps, .. } => {
                let mut scoped = locals.clone();
                scoped.remove(item_name);
                if let Some(index) = index_name { scoped.remove(index); }
                find_local_model_record_links(steps, models, &scoped, links)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_model_record_links(&case.steps, models, &locals, links)?;
                }
            }
        }
    }
    Ok(())
}

fn find_local_collection_writes(
    steps: &[ActionStep],
    root: &str,
    aliases: &BTreeSet<String>,
    writes: &mut BTreeMap<String, Vec<String>>,
) {
    let mut aliases = aliases.clone();
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                if let Some(declaration) = statement.strip_prefix("local ").or_else(|| statement.strip_prefix("let ")) {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        aliases.remove(name);
                        if let Some(index) = expression.strip_prefix(root).and_then(|s| s.strip_prefix('[')).and_then(|s| s.strip_suffix(']')) {
                            if !index.is_empty() {
                                aliases.insert(name.to_owned());
                            }
                        }
                    }
                    continue;
                }
                if let Some((target, "=", expression)) = assignment(statement) {
                    let member = target.strip_prefix(root).and_then(|s| s.strip_prefix('['))
                        .and_then(|s| s.split_once("].").map(|(_, member)| member))
                        .or_else(|| target.split_once('.').and_then(|(alias, member)|
                            aliases.contains(alias).then_some(member)));
                    if let Some(member) = member.filter(|member| identifier(member)) {
                        writes.entry(member.to_owned()).or_default().push(expression.to_owned());
                    }
                }
            }
            ActionStep::Conditional { steps, else_branches, else_steps, .. } => {
                find_local_collection_writes(steps, root, &aliases, writes);
                for branch in else_branches {
                    find_local_collection_writes(&branch.steps, root, &aliases, writes);
                }
                find_local_collection_writes(else_steps, root, &aliases, writes);
            }
            ActionStep::ForLoop { item_name, index_name, collection, steps } => {
                let mut loop_aliases = aliases.clone();
                loop_aliases.remove(item_name);
                if let Some(index_name) = index_name {
                    loop_aliases.remove(index_name);
                }
                if collection.trim() == root {
                    loop_aliases.insert(item_name.clone());
                }
                find_local_collection_writes(steps, root, &loop_aliases, writes);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_collection_writes(&case.steps, root, &aliases, writes);
                }
            }
        }
    }
}

fn find_state_assignments(steps: &[ActionStep], root: &str, result: &mut Vec<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((target, _, expression)) = assignment(statement.trim()) {
                    if target == root {
                        result.push(expression.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_state_assignments(steps, root, result);
                for branch in else_branches {
                    find_state_assignments(&branch.steps, root, result);
                }
                find_state_assignments(else_steps, root, result);
            }
            ActionStep::ForLoop { steps, .. } => find_state_assignments(steps, root, result),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_state_assignments(&case.steps, root, result);
                }
            }
        }
    }
}

fn nullable_record_schema(
    path: &str,
    actions: &HashMap<String, ActionDefinition>,
    state: &BTreeMap<String, Type>,
) -> Result<serde_json::Value> {
    let mut candidates = Vec::new();
    let mut current = path;
    loop {
        let mut assignments = Vec::new();
        let mut names = actions.keys().collect::<Vec<_>>();
        names.sort();
        for name in names {
            find_state_assignments(&actions[name].steps, current, &mut assignments);
        }
        let suffix = path.strip_prefix(current).unwrap_or_default().trim_start_matches('.');
        for expression in assignments {
            let mut values = vec![expression];
            if !suffix.is_empty() {
                for member in suffix.split('.') {
                    let mut next = Vec::new();
                    for value in values {
                        let mut records = Vec::new();
                        record_literals(&value, &mut records, 0)?;
                        for mut record in records {
                            if let Some(value) = record.remove(member) {
                                next.push(value);
                            }
                        }
                    }
                    values = next;
                }
            }
            for value in values {
                record_literals(&value, &mut candidates, 0)?;
            }
        }
        if let Some((parent, _)) = current.rsplit_once('.') {
            current = parent;
        } else {
            break;
        }
    }
    let mut first_error = None;
    for fields in candidates {
        let schema = fields.iter().map(|(member, expression)| {
            Ok((member.clone(), infer_structured_expression(expression, state, 0)
                .with_context(|| format!("field {path}.{member}"))?))
        }).collect::<Result<serde_json::Map<_, _>>>();
        match schema {
            Ok(schema) => {
                ensure!(!schema.is_empty(), "nullable record {path} must not be empty");
                return Ok(serde_json::Value::Object(schema));
            }
            Err(error) if first_error.is_none() => first_error = Some(error),
            Err(_) => {}
        }
    }
    if let Some(error) = first_error {
        return Err(error.context(format!("cannot infer nullable record {path}")));
    }
    bail!("cannot infer nullable record {path}: assign a fixed-shape record with inferable fields")
}

fn infer_structured_expression(
    source: &str,
    state: &BTreeMap<String, Type>,
    depth: usize,
) -> Result<serde_json::Value> {
    ensure!(depth <= 16, "native structured state nesting exceeds 16");
    let source = source.trim();
    if source.starts_with('{') && source.ends_with('}') {
        let mut object = serde_json::Map::new();
        for (key, value) in object_fields(source)? {
            object.insert(key, infer_structured_expression(&value, state, depth + 1)?);
        }
        ensure!(!object.is_empty(), "native state objects must not be empty");
        return Ok(serde_json::Value::Object(object));
    }
    if let Some(inner) = source.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let items = expression_list(inner)?;
        ensure!(items.len() <= 1024, "native state arrays support at most 1024 elements");
        return Ok(serde_json::Value::Array(items.iter().map(|item|
            infer_structured_expression(item, state, depth + 1)
        ).collect::<Result<_>>()?));
    }
    let (ty, _) = compile_expression(source, state, false, &mut BTreeSet::new())?;
    match ty {
        Type::Bool => Ok(serde_json::json!(false)),
        Type::Number => Ok(serde_json::json!(0)),
        Type::String => Ok(serde_json::json!("")),
        _ => bail!("record fields require inferable non-null scalar or structured values"),
    }
}

fn compile_structured(
    value: &serde_json::Value,
    path: &str,
    depth: usize,
    state: &mut BTreeMap<String, Type>,
    definitions: &mut String,
    next_type: &mut usize,
    actions: &HashMap<String, ActionDefinition>,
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
        serde_json::Value::Null => {
            let schema = nullable_record_schema(path, actions, state)?;
            let (name, _) = compile_structured(
                &schema, path, depth, state, definitions, next_type, actions,
            )?;
            state.insert(path.to_owned(), Type::OptionalRecord);
            state.insert(format!("@record:{path}:{name}"), Type::Bool);
            return Ok((format!("Option<{name}>"), "None".to_owned()));
        }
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
        if state.contains_key(&format!("@recordarray:{path}")) {
            ensure!(items.is_empty(), "shared model array schema must be empty");
            return Ok((
                "std::rc::Rc<std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>>>".to_owned(),
                "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))".to_owned(),
            ));
        }
        ensure!(
            items.len() <= 1024,
            "native state arrays support at most 1024 elements"
        );
        ensure!(state.len() < 4096, "native state exceeds 4096 scalar values");
        state.insert(format!("@fixed:{path}:{}", items.len()), Type::Bool);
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
                actions,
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
    if object.keys().any(|key| !identifier(key)) {
        let value_type = match object.values().next().context("native maps must not be empty")? {
            serde_json::Value::Bool(_) => Type::Bool,
            serde_json::Value::Number(_) => Type::Number,
            serde_json::Value::String(_) => Type::String,
            _ => bail!("native maps require homogeneous scalar values"),
        };
        let rust_type = value_type.rust_type();
        let mut entries = Vec::new();
        state.insert(format!("@map:{path}"), value_type);
        for (key, item) in object {
            let actual_type = match item {
                serde_json::Value::Bool(_) => Type::Bool,
                serde_json::Value::Number(_) => Type::Number,
                serde_json::Value::String(_) => Type::String,
                _ => bail!("native maps require homogeneous scalar values"),
            };
            ensure!(
                actual_type == value_type,
                "native map values must have one scalar type"
            );
            entries.push(format!(
                "(String::from({key:?}), {})",
                match item {
                    serde_json::Value::Bool(value) => value.to_string(),
                    serde_json::Value::Number(value) => format!(
                        "{:?}_f64",
                        value.as_f64().context("native map number must be finite")?
                    ),
                    serde_json::Value::String(value) => format!("String::from({value:?})"),
                    _ => unreachable!("map values validated above"),
                }
            ));
        }
        return Ok((
            format!("std::collections::BTreeMap<String, {rust_type}>"),
            format!(
                "std::collections::BTreeMap::from([{}])",
                entries.join(", ")
            ),
        ));
    }
    let name = format!("GuppieStateRecord{}", *next_type);
    *next_type += 1;
    state.insert(format!("@shape:{path}:{name}"), Type::Bool);
    let mut fields = String::new();
    let mut values = String::new();
    for (key, item) in object {
        ensure!(identifier(key), "invalid native state property {key}");
        ensure!(state.len() < 4096, "native state exceeds 4096 scalar values");
        state.insert(format!("@member:{path}:{key}"), Type::Bool);
        let (ty, initial) = compile_structured(
            item,
            &format!("{path}.{key}"),
            depth + 1,
            state,
            definitions,
            next_type,
            actions,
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
    let mut logics: HashMap<String, LogicDefinition> = HashMap::new();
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
        if let Some(existing) = logics.get_mut(&section.path[1]) {
            for (name, value) in logic.state {
                ensure!(
                    existing.state.insert(name.clone(), value).is_none(),
                    "duplicate native state {name}"
                );
            }
            for (name, action) in logic.actions {
                ensure!(
                    existing.actions.insert(name.clone(), action).is_none(),
                    "duplicate native action {name}"
                );
            }
        } else {
            logics.insert(section.path[1].clone(), logic);
        }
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
    let mut pending_nullable = Vec::new();
    let mut state_entries = logic.state.iter().collect::<Vec<_>>();
    state_entries.sort_by_key(|(name, value)| {
        (value.trim_start().starts_with(['{', '[']), *name)
    });
    for (name, value) in state_entries {
        ensure!(state_identifier(name), "invalid state name {name}");
        if value.trim() == "null" {
            pending_nullable.push(name.clone());
            continue;
        }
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
                &logic.actions,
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
        root_types.insert(name.clone(), ty.rust_type().to_owned());
        initial.insert(name.clone(), expr);
    }
    let candidates_for_inference = pending_collections.iter().cloned()
        .chain(dynamic_collections.iter().cloned()).collect::<BTreeSet<_>>();
    let mut inference_links = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        inference_links.insert(action_name.clone(), local_model_collection_links(
            &action.steps, &candidates_for_inference, &dynamic_collections,
        )?);
    }
    let mut record_array_origins: BTreeMap<String, BTreeSet<(String, String, String)>> = BTreeMap::new();
    for name in pending_nullable {
        let mut assignments = Vec::new();
        let mut action_names = logic.actions.keys().collect::<Vec<_>>();
        action_names.sort();
        for action_name in action_names {
            let action = &logic.actions[action_name];
            let mut scope = state.clone();
            for step in &action.steps {
                if let ActionStep::Statement(statement) = step {
                    if let Some(declaration) = statement.trim().strip_prefix("local ")
                        .or_else(|| statement.trim().strip_prefix("let "))
                    {
                        if let Some((local, "=", expression)) = assignment(declaration) {
                            if state_identifier(local) && !scope.contains_key(local) {
                                if expression == "[]" {
                                    if let Some(target) = inference_links[action_name].get(local).and_then(|targets| targets.first()) {
                                        scope.insert(format!("@inferarray:{local}:{target}"), Type::Bool);
                                    }
                                } else {
                                    let target = scope.keys().find_map(|key|
                                        key.strip_prefix(&format!("@inferarray:{expression}:")).map(str::to_owned)
                                    );
                                    if let Some(target) = target {
                                        scope.insert(format!("@inferarray:{local}:{target}"), Type::Bool);
                                    }
                                }
                                if let Ok((ty @ (Type::Bool | Type::Number | Type::String), _)) =
                                    compile_expression(expression, &scope, !action.params.is_empty(), &mut BTreeSet::new())
                                {
                                    scope.insert(local.to_owned(), ty);
                                    scope.insert(format!("@local:{local}"), ty);
                                }
                            }
                        }
                        continue;
                    }
                }
                let mut expressions = Vec::new();
                find_state_assignments(std::slice::from_ref(step), &name, &mut expressions);
                assignments.extend(expressions.into_iter().map(|expression| (expression, scope.clone(), action_name.clone())));
            }
        }
        let mut literals = Vec::new();
        for (expression, scope, action_name) in &assignments {
            let mut records = Vec::new();
            record_literals(expression, &mut records, 0)?;
            literals.extend(records.into_iter().map(|record| (record, scope, action_name)));
        }
        if !literals.is_empty() {
            let mut schema = None;
            let mut first_error = None;
            for (literal, scope, _) in &literals {
                let inferred = literal.iter().map(|(member, expression)| {
                    if scope.keys().any(|key| key.starts_with(&format!("@inferarray:{}:", expression.trim()))) {
                        Ok((member.clone(), serde_json::Value::Array(Vec::new())))
                    } else {
                        Ok((member.clone(), infer_structured_expression(expression, scope, 0)
                            .with_context(|| format!("field {name}.{member}"))?))
                    }
                }).collect::<Result<serde_json::Map<_, _>>>();
                match inferred {
                    Ok(inferred) => {
                        for (member, expression) in literal {
                            if scope.keys().any(|key|
                                key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                                    .is_some()
                            ) {
                                let path = format!("{name}.{member}");
                                state.insert(format!("@recordarray:{path}"), Type::Bool);
                            }
                        }
                        schema = Some(inferred);
                        break;
                    }
                    Err(error) if first_error.is_none() => first_error = Some(error),
                    Err(_) => {}
                }
            }
            if schema.is_none() {
                if let Some(error) = first_error {
                    return Err(error.context(format!("cannot infer nullable state {name}")));
                }
            }
            let schema = schema.with_context(|| format!(
                "cannot infer nullable state {name}; record fields must have an inferable fixed shape"
            ))?;
            for (literal, scope, action_name) in &literals {
                for (member, expression) in literal {
                    let path = format!("{name}.{member}");
                    if state.contains_key(&format!("@recordarray:{path}")) {
                        if let Some(target) = scope.keys().find_map(|key|
                            key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                        ) {
                            record_array_origins.entry(path).or_default().insert((
                                (*action_name).clone(), expression.trim().to_owned(), target.to_owned()
                            ));
                        }
                    }
                }
            }
            ensure!(!schema.is_empty(), "nullable record {name} must not be empty");
            let (type_name, _) = compile_structured(
                &serde_json::Value::Object(schema), &name, 0, &mut state,
                &mut definitions, &mut next_type, &logic.actions,
            )?;
            state.insert(name.clone(), Type::OptionalRecord);
            state.insert(format!("@record:{name}:{type_name}"), Type::Bool);
            root_types.insert(name.clone(), format!("Option<{type_name}>"));
            initial.insert(name.clone(), "None".to_owned());
            structured.insert(name, serde_json::Value::Null);
            continue;
        }
        let inferred = assignments
            .iter()
            .filter_map(|(expression, scope, _)| {
                compile_expression(expression, scope, false, &mut BTreeSet::new())
                    .ok()
                    .and_then(|(ty, _)| ty.optional())
            })
            .collect::<BTreeSet<_>>();
        ensure!(
            inferred.len() == 1,
            "nullable state {name} requires assignments of one scalar type; nullable records and host objects are not supported yet"
        );
        let ty = *inferred.first().expect("one inferred nullable type");
        ensure!(state.len() < 4096, "native state exceeds 4096 scalar values");
        state.insert(name.clone(), ty);
        root_types.insert(name.clone(), ty.rust_type().to_owned());
        initial.insert(name, "None".to_owned());
    }
    let generic_candidates = pending_collections.iter().cloned().collect::<BTreeSet<_>>();
    let candidates = generic_candidates.union(&dynamic_collections).cloned().collect::<BTreeSet<_>>();
    let mut links = BTreeSet::new();
    let mut local_model_links: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    let mut local_model_records: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        find_shared_collection_links(&action.steps, &candidates, &mut links, None)?;
        let mut records = BTreeMap::new();
        find_local_model_record_links(&action.steps, &dynamic_collections, &BTreeSet::new(), &mut records)?;
        if !records.is_empty() {
            local_model_records.insert(action_name.clone(), records);
        }
        let locals = local_model_collection_links(&action.steps, &candidates, &dynamic_collections)?;
        if !locals.is_empty() {
            local_model_links.insert(action_name.clone(), locals);
        }
    }
    for locals in local_model_links.values().chain(local_model_records.values()) {
        for targets in locals.values() {
            if let Some(first) = targets.first() {
                for target in targets {
                    links.insert((first.clone(), target.clone()));
                }
            }
            for origins in record_array_origins.values() {
                if let Some((_, _, first)) = origins.first() {
                    for (_, _, target) in origins {
                        links.insert((first.clone(), target.clone()));
                    }
                }
            }
        }
    }
    let mut groups = BTreeMap::new();
    for (left, right) in &links {
        ensure!(generic_candidates.contains(left) == generic_candidates.contains(right),
            "sharing between generic and 3D model collections is not supported");
        groups.insert(left.clone(), left.clone());
        groups.insert(right.clone(), right.clone());
    }
    loop {
        let mut changed = false;
        for (left, right) in &links {
            let first = std::cmp::min(&groups[left], &groups[right]).clone();
            for name in [left, right] {
                if groups[name] != first {
                    groups.insert(name.clone(), first.clone());
                    changed = true;
                }
            }
        }
        if !changed { break; }
    }
    let shared_collections = groups.keys().cloned().collect::<BTreeSet<_>>();
    for (path, origins) in &record_array_origins {
        let (_, _, target) = origins.first().context("record model array requires an origin")?;
        let group = groups.get(target).context("record model array requires a shared scene collection")?;
        ensure!(origins.iter().all(|(_, _, target)| groups.get(target) == Some(group)),
            "record model array {path} requires compatible scene collections");
        state.insert(format!("@recordarraygroup:{path}:@model:{group}"), Type::Bool);
    }
    for (name, group) in &groups {
        let group = if dynamic_collections.contains(name) {
            root_types.insert(name.clone(), "Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>".to_owned());
            format!("@model:{group}")
        } else {
            group.clone()
        };
        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
    }
    for name in pending_collections {
        let mut pushes = Vec::new();
        let mut action_names = logic.actions.keys().collect::<Vec<_>>();
        action_names.sort();
        for action_name in action_names {
            for source in &generic_candidates {
                if source == &name || groups.get(&name).is_some_and(|group| groups.get(source) == Some(group)) {
                    find_collection_items(&logic.actions[action_name].steps, source, false, &mut pushes)?;
                }
            }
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
            let rust_type = ty.rust_type();
            type_fields.push_str(&format!("pub f_{field}: {rust_type},\n"));
        }
        definitions.push_str(&format!("pub struct {type_name} {{\n{type_fields}}}\n"));
        state.insert(format!("@dynamic:{name}"), Type::Bool);
        state.insert(format!("@generic:{name}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        let element_type = if let Some(group) = groups.get(&name) {
            format!("std::rc::Rc<std::cell::RefCell<GuppieDynamic_{group}>>")
        } else {
            type_name
        };
        root_types.insert(name.clone(), format!("Vec<{element_type}>"));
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
    let checked = !checked_arrays.is_empty()
        || !dynamic_collections.is_empty()
        || state.keys().any(|path| path.starts_with("@map:") || path.starts_with("@record:"))
        || logic.actions.values().any(|action| has_local_collections(&action.steps));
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
        ensure!(action.params.is_empty() || action.params == ["input"]
            || (action.params.len() == 1 && state_identifier(&action.params[0])),
            "native actions accept input or one record parameter");
        if !action.params.is_empty() && action.params != ["input"] {
            let param = &action.params[0];
            ensure!(!state.contains_key(param)
                && shape_type(param, &state).is_none()
                && array_length(param, &state).is_none()
                && !state.contains_key(&format!("@dynamic:{param}"))
                && !state.contains_key(&format!("@map:{param}")),
                "native record parameter {param} cannot shadow state");
        }
    }
    let mut methods = String::new();
    let mut graph = BTreeMap::new();
    let mut inputs = BTreeSet::new();
    for name in names {
        let action = &logic.actions[name];
        if !action.params.is_empty() && action.params != ["input"] {
            continue;
        }
        let mut calls = BTreeSet::new();
        let mut budget = 0;
        let mut action_state = state.clone();
        for origins in record_array_origins.values() {
            for (action_name, local, _) in origins {
                if action_name == name {
                    action_state.insert(format!("@escapedarray:{local}"), Type::Bool);
                }
            }
        }
        if let Some(locals) = local_model_links.get(name) {
            for (local, targets) in locals {
                if let Some(target) = targets.first() {
                    action_state.insert(format!("@localmodel:{local}:@model:{}", groups[target]), Type::Bool);
                }
            }
        }
        if let Some(locals) = local_model_records.get(name) {
            for (local, targets) in locals {
                if let Some(target) = targets.first() {
                    action_state.insert(format!("@localmodelrecord:{local}:@model:{}", groups[target]), Type::Bool);
                }
            }
        }
        let body = compile_steps(
            &action.steps,
            &action_state,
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
    for (name, action) in &logic.actions {
        if !action.params.is_empty() && action.params != ["input"] {
            ensure!(graph.values().any(|calls: &BTreeSet<String>| calls.contains(name)),
                "native record-parameter action {name} must be called with a supported record argument");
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
    pub f_scale: f64, pub f_visible: bool, pub f_presence: u8,
    pub f_references: std::collections::BTreeMap<String, std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>,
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
    let map_types = state
        .iter()
        .filter_map(|(path, ty)| {
            path.strip_prefix("@map:")
                .map(|path| (path.to_owned(), *ty))
        })
        .collect();
    let fixed_arrays = state
        .keys()
        .filter_map(|key| {
            let (path, length) = key.strip_prefix("@fixed:")?.rsplit_once(':')?;
            Some((path.to_owned(), length.parse::<usize>().expect("fixed array length")))
        })
        .collect();
    let nullable_records = state.iter().filter_map(|(root, ty)| {
        if *ty != Type::OptionalRecord {
            return None;
        }
        let prefix = format!("{root}.");
        Some((root.clone(), state.iter().filter_map(|(path, ty)|
            path.strip_prefix(&prefix).map(|member| (member.to_owned(), *ty))
        ).collect()))
    }).collect();
    let record_fields = state.keys().filter_map(|key| {
        let (path, _) = key.strip_prefix("@shape:")?.rsplit_once(':')?;
        Some((path.to_owned(), shape_members(path, &state)))
    }).collect();
    let record_model_arrays = state.keys().filter_map(|key|
        key.strip_prefix("@recordarray:").map(str::to_owned)
    ).collect();
    state.retain(|path, _| !["@map:", "@fixed:", "@record:", "@recordarray:", "@recordarraygroup:", "@shape:", "@member:", "@shared:"]
        .iter().any(|prefix| path.starts_with(prefix)));
    Ok(CompiledLogic {
        source,
        state,
        map_types,
        fixed_arrays,
        nullable_records,
        record_fields,
        record_model_arrays,
        structured,
        dynamic_collections,
        generic_collections,
        shared_collections,
        checked_arrays,
        actions,
        inputs,
    })
}
