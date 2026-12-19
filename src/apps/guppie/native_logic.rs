//! Ahead-of-time Rust generation for a deliberately restricted game-logic profile.
//!
//! Unsupported syntax is rejected at compile time; this compiler never falls
//! back to a JavaScript engine or interprets expressions at runtime.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{bail, ensure, Context, Result};

use crate::apps::guppie::native_sidemaps;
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
    StringArray2,
    StringList,
    SideLevel,
    SideLevelCollection,
    OptionalVoxelWorld,
    Null,
    String,
}

impl Type {
    fn optional(self) -> Option<Self> {
        match self {
            Self::Bool | Self::OptionalBool => Some(Self::OptionalBool),
            Self::Number | Self::OptionalNumber => Some(Self::OptionalNumber),
            Self::String | Self::OptionalString => Some(Self::OptionalString),
            Self::StringArray2 | Self::StringList => None,
            Self::OptionalVoxelWorld => Some(Self::OptionalVoxelWorld),
            Self::Null
            | Self::OptionalRecord
            | Self::SideLevel
            | Self::SideLevelCollection => None,
        }
    }

    pub(super) fn rust_type(self) -> &'static str {
        match self {
            Self::Number => "f64",
            Self::Bool => "bool",
            Self::String => "String",
            Self::StringArray2 => "GuppieStringArray2",
            Self::StringList => "Vec<String>",
            Self::OptionalBool => "Option<bool>",
            Self::OptionalNumber => "Option<f64>",
            Self::OptionalString => "Option<String>",
            Self::Null => "()",
            Self::OptionalRecord => unreachable!("record types are schema-specific"),
            Self::OptionalVoxelWorld => {
                "Option<std::rc::Rc<std::cell::RefCell<guppie_voxel::VoxelWorld>>>"
            }
            Self::SideLevel => "guppie_sidemap::SideLevel",
            Self::SideLevelCollection => "Vec<serde_json::Value>",
        }
    }

    pub(super) fn accepts(self, value: &serde_json::Value) -> bool {
        match self {
            Self::Number => value.as_f64().is_some_and(f64::is_finite),
            Self::Bool => value.is_boolean(),
            Self::String => value.is_string(),
            Self::StringArray2 => value.as_array().is_some_and(|items| {
                items.len() == 2 && items.iter().all(serde_json::Value::is_string)
            }),
            Self::StringList => value
                .as_array()
                .is_some_and(|items| items.iter().all(serde_json::Value::is_string)),
            Self::OptionalBool => value.is_null() || value.is_boolean(),
            Self::OptionalNumber => value.is_null() || value.as_f64().is_some_and(f64::is_finite),
            Self::OptionalString => value.is_null() || value.is_string(),
            Self::Null => value.is_null(),
            Self::OptionalRecord => value.is_null() || value.is_object(),
            Self::OptionalVoxelWorld => value.is_null() || value.is_object(),
            Self::SideLevel => false,
            Self::SideLevelCollection => false,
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
        Type::OptionalRecord | Type::OptionalVoxelWorld => Ok(format!("({expression}).is_some()")),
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
            "input"
                | "true"
                | "false"
                | "null"
                | "not"
                | "and"
                | "or"
                | "abs"
                | "atan2"
                | "clamp"
                | "min"
                | "max"
                | "sqrt"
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
    if let Some(local) = state.keys().find_map(|key| {
        let local = key.strip_prefix("@local:")?;
        (path.starts_with(&format!("{local}["))
            || path.starts_with(&format!("{local}.")))
        .then_some(local)
    }) {
        let full = field(path);
        let prefix = format!("self.f_{local}");
        if let Some(suffix) = full.strip_prefix(&prefix) {
            return format!("local_{local}{suffix}");
        }
    }
    if let Some((root, member)) = path.split_once('.') {
        if state.contains_key(&format!("@localrecord:{root}")) {
            if state.contains_key(&format!("@sharedrecord:{root}")) {
                let borrow = if mutable { "borrow_mut" } else { "borrow" };
                if !mutable {
                    if let Some(bit) = model_optional_bit(member)
                        .filter(|_| state.get(path).is_some_and(|ty| ty.optional() == Some(*ty)))
                    {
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
                if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                    let getter = match state.get(path) {
                        Some(Type::Number) => "number",
                        Some(Type::Bool) => "bool",
                        Some(Type::String) => "string",
                        _ => unreachable!("model extras are scalar"),
                    };
                    let collection = collection_access(root, state);
                    let item = if shared_collection_type(root, state).is_some() {
                        format!("let item = {collection}[index].borrow();")
                    } else {
                        format!("let item = &{collection}[index];")
                    };
                    return format!(
                        "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; {item} guppie_model_extra_{getter}(&item, {member:?})? }}"
                    );
                }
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

fn model_builtin_field(member: &str) -> bool {
    matches!(
        member,
        "x" | "y"
            | "z"
            | "model"
            | "angle"
            | "pitch"
            | "scale"
            | "visible"
            | "base"
            | "kind"
            | "active"
    )
}

fn collection_access(root: &str, state: &BTreeMap<String, Type>) -> String {
    if state.contains_key(&format!("@recordarray:{root}")) {
        let (parent, member) = root.split_once('.').expect("record array path");
        format!(
            "self.f_{parent}.as_ref().ok_or_else(|| String::from({:?}))?.f_{member}.borrow()",
            format!("cannot access null model array {root}")
        )
    } else if state.contains_key(&format!("@localcollection:{root}")) {
        if state.contains_key(&format!("@sharedarray:{root}")) {
            if state.contains_key(&format!("@optionalarray:{root}")) {
                format!(
                    "local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow()",
                    format!("cannot access null model array {root}")
                )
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
    if state.contains_key(&format!("@recordarray:{root}")) {
        let (parent, member) = root.split_once('.').expect("record array path");
        format!(
            "self.f_{parent}.as_ref().ok_or_else(|| String::from({:?}))?.f_{member}.borrow_mut()",
            format!("cannot access null model array {root}")
        )
    } else if state.contains_key(&format!("@sharedarray:{root}")) {
        if state.contains_key(&format!("@optionalarray:{root}")) {
            format!(
                "local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow_mut()",
                format!("cannot access null model array {root}")
            )
        } else {
            format!("local_{root}.borrow_mut()")
        }
    } else {
        collection_access(root, state)
    }
}

fn shared_collection_type<'a>(root: &str, state: &'a BTreeMap<String, Type>) -> Option<&'a str> {
    state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@shared:{root}:")))
}

fn collection_element(source: &str) -> Option<(&str, &str)> {
    let (root, rest) = source.split_once('[')?;
    let index = rest.strip_suffix(']')?;
    (root.split('.').all(identifier) && !index.is_empty()).then_some((root, index))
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
                    ">", "<=", ">=", "[", "]", "{", "}", "&&", "||"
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
    fn voxel_number(&mut self) -> Result<String> {
        let (ty, value) = self.expression(0)?;
        ensure!(ty == Type::Number, "voxel arguments must be numbers");
        Ok(value)
    }

    fn voxel_vector(&mut self) -> Result<String> {
        self.consume("[")?;
        let x = self.voxel_number()?;
        self.consume(",")?;
        let y = self.voxel_number()?;
        self.consume(",")?;
        let z = self.voxel_number()?;
        self.consume("]")?;
        Ok(format!("[{x}, {y}, {z}]"))
    }

    fn side_level_options(&mut self) -> Result<String> {
        self.consume("{")?;
        let mut fields = BTreeMap::new();
        if !self.symbol("}") {
            loop {
                let Some(Token::String(key)) = self.tokens.get(self.position) else {
                    bail!("side_level options require quoted keys");
                };
                let key = key.clone();
                self.position += 1;
                self.consume(":")?;
                let value = match key.as_str() {
                    "plane_y" | "depth_y" | "margin_z" => {
                        let (ty, value) = self.expression(0)?;
                        ensure!(
                            ty == Type::Number,
                            "side_level option {key} must be numeric"
                        );
                        format!("Some({value})")
                    }
                    "materials" => {
                        self.consume("[")?;
                        let mut materials = Vec::new();
                        if !self.symbol("]") {
                            loop {
                                let (ty, value) = self.expression(0)?;
                                ensure!(ty == Type::String, "side_level materials must be strings");
                                materials.push(value);
                                if !self.symbol(",") {
                                    break;
                                }
                                self.consume(",")?;
                            }
                        }
                        self.consume("]")?;
                        format!("Some(vec![{}])", materials.join(", "))
                    }
                    _ => bail!("unsupported native side_level option {key}"),
                };
                ensure!(
                    fields.insert(key.clone(), value).is_none(),
                    "duplicate side_level option {key}"
                );
                if !self.symbol(",") {
                    break;
                }
                self.consume(",")?;
            }
        }
        self.consume("}")?;
        Ok(format!(
            "guppie_sidemap::SideLevelOptions {{ {} ..Default::default() }}",
            fields
                .into_iter()
                .map(|(name, value)| format!("{name}: {value},"))
                .collect::<String>()
        ))
    }

    fn side_level_call(&mut self) -> Result<String> {
        self.consume("(")?;
        let (fg_type, foreground) = self.expression(0)?;
        ensure!(
            fg_type == Type::String,
            "side_level foreground must be a string"
        );
        let (background, options) = if self.symbol(",") {
            self.consume(",")?;
            if self.symbol("{") {
                (None, Some(self.side_level_options()?))
            } else {
                let (bg_type, background) = self.expression(0)?;
                ensure!(
                    bg_type == Type::String,
                    "side_level background must be a string"
                );
                let options = if self.symbol(",") {
                    self.consume(",")?;
                    Some(self.side_level_options()?)
                } else {
                    None
                };
                (Some(background), options)
            }
        } else {
            (None, None)
        };
        self.consume(")")?;
        let background = background
            .map(|value| format!("Some({value})"))
            .unwrap_or_else(|| "None".to_owned());
        let options =
            options.unwrap_or_else(|| "guppie_sidemap::SideLevelOptions::default()".to_owned());
        Ok(format!(
            "guppie_side_level({foreground}, {background}, {options})?"
        ))
    }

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
            Token::Name(name) if name == "voxel_world" && self.symbol("(") => {
                ensure!(
                    self.state.contains_key("@voxel"),
                    "voxel expressions require nullable voxel world state"
                );
                self.consume("(")?;
                let width = self.voxel_number()?;
                self.consume(",")?;
                let height = self.voxel_number()?;
                self.consume(",")?;
                let depth = self.voxel_number()?;
                self.consume(",")?;
                self.consume("[")?;
                let mut materials = Vec::new();
                if !self.symbol("]") {
                    loop {
                        let (ty, value) = self.expression(0)?;
                        ensure!(ty == Type::String, "voxel materials must be strings");
                        materials.push(value);
                        if !self.symbol(",") {
                            break;
                        }
                        self.consume(",")?;
                    }
                }
                self.consume("]")?;
                self.consume(")")?;
                (Type::OptionalVoxelWorld, format!(
                    "Some(std::rc::Rc::new(std::cell::RefCell::new(guppie_voxel::VoxelWorld::new({width}, {height}, {depth}, vec![{}])?)))",
                    materials.join(", ")
                ))
            }
            Token::Name(name) if name == "side_level" && self.symbol("(") => {
                ensure!(
                    self.state.contains_key("@sidelevel"),
                    "side_level expressions require named @SideMap declarations"
                );
                let expression = self.side_level_call()?;
                (Type::SideLevel, expression)
            }
            Token::Name(name)
                if (name == "voxel_get" || name == "voxel_fill") && self.symbol("(") =>
            {
                ensure!(
                    self.state.contains_key("@voxel"),
                    "voxel expressions require nullable voxel world state"
                );
                let fill = name == "voxel_fill";
                self.consume("(")?;
                let (ty, world) = self.expression(0)?;
                ensure!(
                    ty == Type::OptionalVoxelWorld,
                    "voxel operation requires a voxel world"
                );
                self.consume(",")?;
                if fill {
                    let from = self.voxel_vector()?;
                    self.consume(",")?;
                    let size = self.voxel_vector()?;
                    self.consume(",")?;
                    let block = self.voxel_number()?;
                    self.consume(")")?;
                    (Type::OptionalVoxelWorld, format!(
                        "{{ let world = {world}; let from = {from}; let size = {size}; let block = {block}; world.as_ref().ok_or_else(|| String::from(\"Voxel world must be an object\"))?.borrow_mut().fill(from, size, block)?; world }}"
                    ))
                } else {
                    let x = self.voxel_number()?;
                    self.consume(",")?;
                    let y = self.voxel_number()?;
                    self.consume(",")?;
                    let z = self.voxel_number()?;
                    self.consume(")")?;
                    (Type::Number, format!(
                        "{{ let world = {world}; let x = {x}; let y = {y}; let z = {z}; let value = world.as_ref().ok_or_else(|| String::from(\"Voxel world must be an object\"))?.borrow().get(x, y, z)?; value as f64 }}"
                    ))
                }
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
                    optional_record_parent(&root, self.state).is_none()
                        || self.state.contains_key(&format!("@recordarray:{root}")),
                    "len of arrays inside nullable records is not supported"
                );
                let length = array_length(&root, self.state)
                    .with_context(|| format!("len requires a state array, found {root}"))?;
                (Type::Number, length)
            }
            Token::Name(name) if (name == "sin" || name == "cos") && self.symbol("(") => {
                let name = name.clone();
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                ensure!(ty == Type::Number, "{name} requires a number");
                self.consume(")")?;
                (
                    Type::Number,
                    format!("(({value}) * std::f64::consts::PI / 180.0).{name}()"),
                )
            }
            Token::Name(name) if name == "floor" && self.symbol("(") => {
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                ensure!(ty == Type::Number, "floor requires a number");
                self.consume(")")?;
                (Type::Number, format!("({value}).floor()"))
            }
            Token::Name(name) if name == "sqrt" && self.symbol("(") => {
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                ensure!(ty == Type::Number, "sqrt requires a number");
                self.consume(")")?;
                (Type::Number, format!("({value}).sqrt()"))
            }
            Token::Name(name) if name == "atan2" && self.symbol("(") => {
                self.consume("(")?;
                let (y_ty, y) = self.expression(0)?;
                ensure!(y_ty == Type::Number, "atan2 requires numbers");
                self.consume(",")?;
                let (x_ty, x) = self.expression(0)?;
                ensure!(x_ty == Type::Number, "atan2 requires numbers");
                self.consume(")")?;
                (Type::Number, format!("({y}).atan2({x}).to_degrees()"))
            }
            Token::Name(name) if matches!(name.as_str(), "abs" | "clamp" | "min" | "max") => {
                let name = name.clone();
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                ensure!(ty == Type::Number, "{name} requires numbers");
                if name == "abs" {
                    self.consume(")")?;
                    (Type::Number, format!("({value}).abs()"))
                } else if name == "min" || name == "max" {
                    self.consume(",")?;
                    let (other_ty, other) = self.expression(0)?;
                    ensure!(other_ty == Type::Number, "{name} requires numbers");
                    self.consume(")")?;
                    (Type::Number, format!("({value}).{name}({other})"))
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
                let mut root = name.clone();
                let mut end = self.position;
                while matches!(self.tokens.get(end), Some(Token::Symbol(symbol)) if symbol == ".") {
                    let Some(Token::Name(part)) = self.tokens.get(end + 1) else {
                        break;
                    };
                    root.push('.');
                    root.push_str(part);
                    end += 2;
                    if self.state.contains_key(&format!("@recordarray:{root}")) {
                        break;
                    }
                }
                if self.state.contains_key(&format!("@dynamic:{root}"))
                    && matches!(self.tokens.get(end), Some(Token::Symbol(symbol)) if symbol == "[")
                {
                    self.position = end;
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
                    let element = format!(
                        "{collection}[guppie_index({index}, {collection}.len(), {root:?})?]"
                    );
                    let access = if let Some((reference, field)) = member.split_once('.') {
                        ensure!(
                            self.state
                                .contains_key(&format!("@modelref:{root}:{reference}")),
                            "unsupported nested model reference {reference}"
                        );
                        let read = if let Some(bit) = model_optional_bit(field) {
                            format!("{{ let item = child.borrow(); if item.f_presence & {bit} != 0 {{ Some(item.f_{field}) }} else {{ None }} }}")
                        } else {
                            format!(
                                "child.borrow().f_{field}{}",
                                if ty == Type::String { ".clone()" } else { "" }
                            )
                        };
                        let parent = if self.state.contains_key(&format!("@sharedarray:{root}")) {
                            format!("let object = {element}.clone(); let parent = object.borrow();")
                        } else {
                            format!("let parent = {element}.borrow();")
                        };
                        format!("{{ {parent} let child = parent.f_references.get({reference:?}).cloned().ok_or_else(|| format!(\"missing nested model reference {reference}\"))?; drop(parent); let value = {read}; value }}")
                    } else if self
                        .state
                        .contains_key(&format!("@modelextra:{root}:{member}"))
                    {
                        let getter = match ty {
                            Type::Number => "number",
                            Type::Bool => "bool",
                            Type::String => "string",
                            _ => unreachable!("model extras are scalar"),
                        };
                        let item = if shared_collection_type(&root, self.state).is_some() {
                            format!("let item = {element}.borrow();")
                        } else {
                            format!("let item = &{element};")
                        };
                        format!("{{ {item} guppie_model_extra_{getter}(&item, {member:?})? }}")
                    } else if let Some(bit) = model_optional_bit(&member).filter(|_| {
                        self.state.contains_key(&format!("@localmodel:{root}"))
                            && ty.optional() == Some(ty)
                    }) {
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
                    let value = if !member.contains('.')
                        && matches!(ty, Type::String | Type::OptionalString)
                    {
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
                if let Some((root, member)) = path.split_once('.') {
                    if self.state.contains_key(&format!("@localsidelevel:{root}")) {
                        let (ty, access) = if let Some((collection, item_path)) =
                            member.split_once('[').and_then(|(collection, rest)| {
                                rest.split_once("].")
                                    .map(|(index, field)| (collection, (index, field)))
                            }) {
                            let (index, field) = item_path;
                            let number: f64 = index
                                .trim_end_matches("_f64")
                                .parse()
                                .context("SideLevel collection indices must be integer literals")?;
                            ensure!(
                                number.is_finite()
                                    && number.fract() == 0.0
                                    && (0.0..1024.0).contains(&number),
                                "SideLevel collection indices must be in 0..1024"
                            );
                            let ty = side_level_collection_schema(collection)
                                .and_then(|schema| schema.get(field).copied())
                                .with_context(|| {
                                    format!(
                                        "unsupported side_level result property {collection}[{index}].{field}"
                                    )
                                })?;
                            let conversion = match ty {
                                Type::Number => "as_f64()",
                                Type::Bool => "as_bool()",
                                Type::String => "as_str()",
                                _ => bail!("unsupported SideLevel collection field type"),
                            };
                            let conversion = if ty == Type::String {
                                "map(str::to_owned)".to_owned()
                            } else {
                                conversion.to_owned()
                            };
                            (
                                ty,
                                format!(
                                    "local_{root}.{collection}.get({}).and_then(|item| item.get({field:?})).and_then(|value| value.{conversion}).ok_or_else(|| String::from({:?}))?",
                                    number as usize,
                                    format!("invalid SideLevel collection access {collection}[{index}].{field}")
                                ),
                            )
                        } else if let Some(collection) =
                            member.strip_suffix(".length").filter(|collection| {
                                matches!(
                                    *collection,
                                    "scenery"
                                        | "entities"
                                        | "barriers"
                                        | "hazards"
                                        | "ladders"
                                        | "boss_doors"
                                        | "checkpoints"
                                        | "pickups"
                                )
                            })
                        {
                            (
                                Type::Number,
                                format!("local_{root}.{collection}.len() as f64"),
                            )
                        } else if let Some(field) = member.strip_prefix("boss.") {
                            let ty = side_level_collection_schema("entities")
                                .and_then(|schema| schema.get(field).copied())
                                .with_context(|| {
                                    format!("unsupported side_level boss field {field}")
                                })?;
                            let read = match ty {
                                Type::Number => "and_then(serde_json::Value::as_f64)".to_owned(),
                                Type::Bool => "and_then(serde_json::Value::as_bool)".to_owned(),
                                Type::String => {
                                    "and_then(serde_json::Value::as_str).map(str::to_owned)"
                                        .to_owned()
                                }
                                _ => bail!("unsupported SideLevel boss field type"),
                            };
                            (
                                ty,
                                format!(
                                    "local_{root}.boss.as_ref().and_then(|boss| boss.get({field:?})).{read}.ok_or_else(|| String::from({:?}))?",
                                    format!("missing SideLevel boss field {field}")
                                ),
                            )
                        } else {
                            match member {
                            "boss" => (
                                Type::OptionalRecord,
                                format!("local_{root}.boss.clone()"),
                            ),
                            "width" | "height" | "plane_y" => {
                                (Type::Number, format!("local_{root}.{member} as f64"))
                            }
                            "spawn.x" | "spawn.y" | "spawn.z" | "spawn.angle"
                            | "spawn.pitch" | "spawn.vz" => {
                                let field = member.strip_prefix("spawn.").unwrap();
                                (Type::Number, format!("local_{root}.spawn.{field}"))
                            }
                            "scenery" | "entities" | "barriers" | "hazards" | "ladders"
                            | "boss_doors" | "checkpoints" | "pickups" => (
                                Type::SideLevelCollection,
                                format!("local_{root}.{member}.clone()"),
                            ),
                            "world" => (
                                Type::OptionalVoxelWorld,
                                format!(
                                    "Some(std::rc::Rc::new(std::cell::RefCell::new(local_{root}.world)))"
                                ),
                            ),
                            _ => bail!("unsupported side_level result property {member}"),
                            }
                        };
                        let result = self.expression_tail((ty, access), min);
                        self.depth -= 1;
                        return result;
                    }
                }
                if let Some((world, member)) = path.split_once('.') {
                    if self.state.get(world) == Some(&Type::OptionalVoxelWorld) {
                        let index = match member {
                            "width" => 0,
                            "height" => 1,
                            "depth" => 2,
                            _ => bail!("unsupported voxel world property {member}"),
                        };
                        let access = state_access(world, self.state, false);
                        let result = self.expression_tail((Type::OptionalNumber,
                            format!("{access}.as_ref().map(|world| world.borrow().dimensions()[{index}] as f64)")), min);
                        self.depth -= 1;
                        return result;
                    }
                }
                let length = path.strip_suffix(".length").and_then(|root| {
                    if optional_record_parent(root, self.state).is_some()
                        && !self.state.contains_key(&format!("@recordarray:{root}"))
                    {
                        None
                    } else {
                        array_length(root, self.state)
                    }
                });
                let optional_array = path
                    .strip_suffix(".length")
                    .filter(|root| self.state.contains_key(&format!("@optionalarray:{root}")));
                let record_array = path
                    .strip_suffix(".length")
                    .filter(|root| self.state.contains_key(&format!("@recordarray:{root}")));
                let mut ty = if length.is_some() {
                    if optional_array.is_some() {
                        Type::OptionalNumber
                    } else {
                        Type::Number
                    }
                } else {
                    *self
                        .state
                        .get(&path)
                        .with_context(|| format!("unknown name {path}"))?
                };
                if optional_record_parent(&path, self.state).is_some() {
                    ty = ty
                        .optional()
                        .context("nullable record fields must be scalar")?;
                }
                let access = if let Some(root) = record_array {
                    let (parent, member) = root.split_once('.').expect("record array path");
                    format!("self.f_{parent}.as_ref().map(|record| record.f_{member}.borrow().len() as f64)")
                } else if let Some(root) = optional_array {
                    format!("local_{root}.as_ref().map(|array| array.borrow().len() as f64)")
                } else {
                    length.unwrap_or_else(|| state_access(&path, self.state, false))
                };
                (
                    ty,
                    if ty == Type::OptionalRecord {
                        format!("(&{access})")
                    } else if matches!(
                        ty,
                        Type::String
                            | Type::OptionalString
                            | Type::OptionalVoxelWorld
                            | Type::StringArray2
                            | Type::StringList
                    ) {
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
                    let expr = boolean_expression(ty, &expr).context("invalid unary operand")?;
                    (Type::Bool, format!("(!{expr})"))
                } else {
                    ensure!(ty == Type::Number, "invalid unary operand");
                    (
                        Type::Number,
                        format!("({}{expr})", if op == "+" { "" } else { &op }),
                    )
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
                    no.0.optional()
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
                        !matches!(left.0, Type::OptionalRecord | Type::OptionalVoxelWorld) || right.0 == Type::Null,
                        "nullable records and voxel worlds can only be compared with null"
                    );
                    ensure!(
                        !matches!(right.0, Type::OptionalRecord | Type::OptionalVoxelWorld) || left.0 == Type::Null,
                        "nullable records and voxel worlds can only be compared with null"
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
                    let number = |(ty, expression): (Type, String)| -> Result<String> {
                        match ty {
                            Type::Number => Ok(expression),
                            Type::OptionalNumber => {
                                Ok(format!("({expression}).unwrap_or(0.0)"))
                            }
                            _ => bail!("comparison requires numbers"),
                        }
                    };
                    let left = number(left)?;
                    let right = number(right)?;
                    (Type::Bool, format!("({left} {rust_op} {right})"))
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
    let Some(argument) = audio_asset_argument(statement, builtin)? else {
        return Ok(None);
    };
    let name: String =
        serde_json::from_str(argument).context("audio call requires one quoted asset name")?;
    ensure!(!name.trim().is_empty(), "audio asset name cannot be empty");
    Ok(Some(name.to_lowercase()))
}

fn audio_asset_argument<'a>(statement: &'a str, builtin: &str) -> Result<Option<&'a str>> {
    let Some(rest) = statement.strip_prefix(builtin) else {
        return Ok(None);
    };
    let argument = if let Some(argument) = rest.trim().strip_prefix('(') {
        argument
            .strip_suffix(')')
            .context("audio call requires one asset name")?
            .trim()
    } else {
        rest.trim()
    };
    ensure!(!argument.is_empty(), "audio call requires one asset name");
    Ok(Some(argument))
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
        .with_context(|| {
            format!(
                "model instance must be an object literal, found {:?}",
                source.trim().chars().take(80).collect::<String>()
            )
        })?;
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
    state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@shape:{path}:")))
}

fn shape_members(path: &str, state: &BTreeMap<String, Type>) -> BTreeSet<String> {
    state
        .keys()
        .filter_map(|key| {
            key.strip_prefix(&format!("@member:{path}:"))
                .map(str::to_owned)
        })
        .collect()
}

fn compile_voxel_movement(
    source: &str,
    target: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let Some(rest) = source.strip_prefix("voxel_move") else {
        return Ok(None);
    };
    let Some(inner) = rest
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    else {
        bail!("invalid voxel_move expression");
    };
    ensure!(
        state.contains_key("@voxel"),
        "voxel_move requires nullable voxel world state"
    );
    ensure!(
        identifier(target),
        "voxel_move requires a top-level player state record"
    );
    let record_type =
        shape_type(target, state).context("voxel_move requires a fixed player record")?;
    let fields = ["x", "y", "z", "angle", "pitch", "vz"];
    ensure!(
        shape_members(target, state) == fields.iter().map(|name| (*name).to_owned()).collect(),
        "voxel_move player must have exactly x, y, z, angle, pitch and vz"
    );
    for name in fields {
        ensure!(
            state.get(&format!("{target}.{name}")) == Some(&Type::Number),
            "voxel_move player {name} must be a number"
        );
    }
    let args = expression_list(inner)?;
    ensure!(
        (4..=6).contains(&args.len()),
        "voxel_move requires four to six arguments"
    );
    ensure!(
        args[1].trim() == target,
        "voxel_move must assign back to its player state record"
    );
    let (world_type, world) = compile_expression(args[0].trim(), state, input, inputs)?;
    ensure!(
        world_type == Type::OptionalVoxelWorld,
        "voxel_move requires a voxel world"
    );
    let mut numeric = Vec::new();
    for arg in &args[2..4] {
        let (ty, value) = compile_expression(arg.trim(), state, input, inputs)?;
        ensure!(ty == Type::Number, "voxel_move deltas must be numbers");
        numeric.push(value);
    }
    let jump = if let Some(arg) = args.get(4) {
        let (ty, value) = compile_expression(arg.trim(), state, input, inputs)?;
        ensure!(ty == Type::Bool, "voxel_move jump must be boolean");
        value
    } else {
        "false".to_owned()
    };
    let mut options = String::new();
    if let Some(option_literal) = args.get(5) {
        let fields = object_fields(option_literal)?;
        ensure!(
            fields
                .keys()
                .all(|key| ["jumpSpeed", "gravity", "autoStep"].contains(&key.as_str())),
            "voxel_move options accept jumpSpeed, gravity and autoStep"
        );
        let inner = option_literal
            .trim()
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .context("voxel_move options must be an object literal")?;
        for entry in expression_list(inner)? {
            let (key, expression) = entry.split_once(':').context("invalid voxel_move option")?;
            let key = key.trim();
            let key = if key.starts_with('"') {
                serde_json::from_str::<String>(key)?
            } else {
                key.to_owned()
            };
            let (ty, expression) = compile_expression(expression.trim(), state, input, inputs)?;
            let (member, required) = match key.as_str() {
                "jumpSpeed" => ("jump_speed", Type::Number),
                "gravity" => ("gravity", Type::Number),
                "autoStep" => ("auto_step", Type::Bool),
                _ => bail!("invalid voxel_move option"),
            };
            ensure!(ty == required, "voxel_move option {key} has invalid type");
            options.push_str(&format!("options.{member} = {expression};\n"));
        }
    }
    let access = state_access(target, state, false);
    let [dx, dy] = &numeric[..] else {
        unreachable!()
    };
    Ok(Some(format!(
        r#"{{
        let world = {world};
        let player = guppie_voxel::VoxelPlayer {{
            x: {access}.f_x, y: {access}.f_y, z: {access}.f_z,
            angle: {access}.f_angle, pitch: {access}.f_pitch, vz: {access}.f_vz,
        }};
        let dx = {dx};
        let dy = {dy};
        let jump = {jump};
        let mut options = guppie_voxel::VoxelMovement::default();
        {options}
        let moved = world.as_ref().ok_or_else(|| String::from("Voxel world must be an object"))?
            .borrow().move_player(player, dx, dy, jump, options)?;
        {record_type} {{ f_x: moved.x, f_y: moved.y, f_z: moved.z,
            f_angle: moved.angle, f_pitch: moved.pitch, f_vz: moved.vz }}
    }}"#
    )))
}

fn compile_shape_expression(
    source: &str,
    path: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(
        depth <= 128,
        "structured replacement expression nesting exceeds 128"
    );
    let source = source.trim();
    if state.contains_key(&format!("@recordarray:{path}")) {
        ensure!(
            state.contains_key(&format!("@sharedarray:{source}"))
                && state.contains_key(&format!("@localmodel:{source}")),
            "record model array {path} requires a shared local model array"
        );
        let group = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@recordarraygroup:{path}:")))
            .context("missing record model array type")?;
        ensure!(
            shared_collection_type(source, state) == Some(group),
            "record model array {path} requires a compatible model array"
        );
        ensure!(
            !state
                .keys()
                .any(|key| key.starts_with(&format!("@modelref:{source}:"))),
            "record model arrays with nested references are not supported"
        );
        return Ok(if state.contains_key(&format!("@optionalarray:{source}")) {
            format!(
                "local_{source}.as_ref().ok_or_else(|| String::from({:?}))?.clone()",
                format!("cannot store null model array {source}")
            )
        } else {
            format!("local_{source}.clone()")
        });
    }
    if state.get(path) == Some(&Type::OptionalRecord) {
        return compile_record_expression(source, path, state, input, inputs, depth + 1);
    }
    let record_type = shape_type(path, state);
    let array = state.keys().find_map(|key| {
        key.strip_prefix(&format!("@fixed:{path}:"))
            .and_then(|length| length.parse::<usize>().ok())
    });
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
        if let Some(movement) = compile_voxel_movement(source, path, state, input, inputs)? {
            return Ok(movement);
        }
        let fields = object_fields(source)?;
        let members = shape_members(path, state);
        let open_record = state.contains_key(&format!("@openrecord:{path}"));
        ensure!(
            if open_record {
                fields.keys().all(|member| members.contains(member))
            } else {
                fields.keys().cloned().collect::<BTreeSet<_>>() == members
            },
            "record {path} requires exactly its initial fields"
        );
        let mut values = String::new();
        for member in members {
            let expression = if let Some(expression) = fields.get(&member) {
                compile_shape_expression(
                    expression,
                    &format!("{path}.{member}"),
                    state,
                    input,
                    inputs,
                    depth + 1,
                )?
            } else {
                ensure!(open_record, "record {path} requires {member}");
                match state.get(&format!("{path}.{member}")) {
                    Some(Type::Bool) => "false".to_owned(),
                    Some(Type::Number) => "0.0_f64".to_owned(),
                    Some(Type::String) => "String::new()".to_owned(),
                    Some(Type::OptionalBool | Type::OptionalNumber | Type::OptionalString) => {
                        "None".to_owned()
                    }
                    _ => bail!("cannot default missing field {path}.{member}"),
                }
            };
            values.push_str(&format!("f_{member}: {expression},"));
        }
        return Ok(format!("{record_type} {{ {values} }}"));
    }
    if let Some(length) = array {
        let inner = source
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .with_context(|| format!("fixed array {path} replacement requires an array literal"))?;
        let items = expression_list(inner)?;
        ensure!(
            items.len() == length,
            "fixed array {path} requires {length} elements"
        );
        let mut values = String::new();
        for (index, item) in items.iter().enumerate() {
            let value = compile_shape_expression(
                item,
                &format!("{path}[{index}]"),
                state,
                input,
                inputs,
                depth + 1,
            )?;
            values.push_str(&format!("{value},"));
        }
        return Ok(format!("({values})"));
    }
    let expected = state.get(path).with_context(|| {
        format!("unsupported replacement field {path}; map replacement is not supported")
    })?;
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
    ensure!(
        !quoted && depth == 0 && question.is_none(),
        "invalid nullable record expression"
    );
    Ok(None)
}

fn record_literals(
    source: &str,
    result: &mut Vec<BTreeMap<String, String>>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth <= 128,
        "nullable record expression nesting exceeds 128"
    );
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
    ensure!(
        depth <= 128,
        "nullable record expression nesting exceeds 128"
    );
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
            &expression,
            &format!("{root}.{member}"),
            state,
            input,
            inputs,
            depth + 1,
        )?;
        values.push_str(&format!("f_{member}: {expression},"));
    }
    let type_name = state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@record:{root}:")))
        .context("missing nullable record schema")?;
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

fn compile_string_array(
    expression: &str,
    fixed_two: bool,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let items = expression
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .context("string array fields require an array literal")?;
    let items = expression_list(items)?;
    if fixed_two {
        ensure!(items.len() == 2, "fixed string arrays require two items");
    }
    let values = items
        .iter()
        .map(|item| {
            let (ty, value) = compile_expression(item, state, input, input_names)?;
            ensure!(ty == Type::String, "string arrays can only contain strings");
            Ok(value)
        })
        .collect::<Result<Vec<_>>>()?;
    if fixed_two {
        Ok(format!(
            "GuppieStringArray2 {{ f_0: {}, f_1: {} }}",
            values[0], values[1]
        ))
    } else {
        Ok(format!("vec![{}]", values.join(", ")))
    }
}

fn infer_collection_field_type(
    expressions: &[String],
    state: &BTreeMap<String, Type>,
) -> Result<Type> {
    let scalar_types = expressions
        .iter()
        .map(|expression| {
            compile_expression(expression, state, false, &mut BTreeSet::new())
                .map(|(ty, _)| ty)
        })
        .collect::<Result<Vec<_>>>();
    if let Ok(types) = scalar_types {
        if let Some(first) = types.first() {
            ensure!(
                types.iter().all(|ty| ty == first),
                "dynamic collection field has inconsistent scalar types"
            );
            return Ok(*first);
        }
    }

    let mut lengths = Vec::new();
    for expression in expressions {
        let inner = expression
            .trim()
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .context("dynamic collection fields must use a consistent scalar or array type")?;
        let items = expression_list(inner)?;
        for item in &items {
            let (ty, _) =
                compile_expression(item, state, false, &mut BTreeSet::new())?;
            ensure!(
                ty == Type::String,
                "dynamic collection array fields must contain strings"
            );
        }
        lengths.push(items.len());
    }
    Ok(if lengths.iter().all(|length| *length == 2) {
        Type::StringArray2
    } else {
        Type::StringList
    })
}

fn compile_generic_item(
    root: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut fields = object_fields(argument)
        .with_context(|| format!("while compiling {root} collection object {argument}"))?;
    let prefix = format!("{root}[0].");
    let mut values = Vec::new();
    for (name, ty) in state
        .iter()
        .filter_map(|(path, ty)| path.strip_prefix(&prefix).map(|name| (name, ty)))
    {
        let expr = if let Some(value) = fields.remove(name) {
            match ty {
                Type::StringArray2 => {
                    compile_string_array(&value, true, state, input, input_names)?
                }
                Type::StringList => {
                    compile_string_array(&value, false, state, input, input_names)?
                }
                _ => {
                    let (actual, expr) = compile_expression(&value, state, input, input_names)?;
                    if state.contains_key(&format!("@localcollection:{root}")) {
                        convert_expression(*ty, actual, expr)
                            .with_context(|| format!("invalid type for {root} field {name}"))?
                    } else {
                        ensure!(actual == *ty, "invalid type for {root}.push {name}");
                        expr
                    }
                }
            }
        } else {
            ensure!(
                state.contains_key(&format!("@localcollection:{root}"))
                    && ty.optional() == Some(*ty),
                "{root}.push requires {name}"
            );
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
    let mut fields = if argument.trim_start().starts_with('{') {
        object_fields(argument)
            .with_context(|| format!("while compiling {root} model item {argument}"))?
    } else {
        ensure!(
            shape_type(argument, state).is_some()
                || state.contains_key(&format!("@localrecord:{argument}")),
            "model items must be object literals or fixed state records"
        );
        if shape_type(argument, state).is_some() {
            shape_members(argument, state)
                .into_iter()
                .map(|field| (field.clone(), format!("{argument}.{field}")))
                .collect()
        } else {
            state
                .keys()
                .filter_map(|path| {
                    let member = path.strip_prefix(&format!("{argument}."))?;
                    (!member.contains('.'))
                        .then(|| (member.to_owned(), format!("{argument}.{member}")))
                })
                .collect()
        }
    };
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
    for (name, ty, default) in [
        ("base", Type::Number, "0"),
        ("kind", Type::String, "\"\""),
        ("active", Type::Bool, "false"),
    ] {
        let value = if state.contains_key(&format!("@modelref:{root}:{name}")) {
            None
        } else {
            fields.remove(name)
        };
        let value = value.unwrap_or_else(|| default.to_owned());
        let (actual, expr) = compile_expression(&value, state, input, input_names)?;
        ensure!(actual == ty, "invalid type for {root} model field {name}");
        values.push(format!("f_{name}: {expr}"));
    }
    let mut references = Vec::new();
    let mut extras = Vec::new();
    for (name, value) in fields {
        if state.contains_key(&format!("@modelref:{root}:{name}")) {
            let value = value.trim();
            let source_type = state
                .keys()
                .find_map(|key| key.strip_prefix(&format!("@sharedrecordtype:{value}:")))
                .context("nested model references require a shared local model record")?;
            ensure!(
                shared_collection_type(root, state) == Some(source_type),
                "nested model references require a compatible shared model record"
            );
            references.push(format!("(String::from({name:?}), local_{value}.clone())"));
        } else {
            ensure!(
                !model_builtin_field(&name),
                "unsupported model instance property {name}"
            );
            let expected = *state
                .get(&format!("{root}[0].{name}"))
                .with_context(|| format!("unsupported model instance property {name}"))?;
            let (ty, expression) = compile_expression(&value, state, input, input_names)?;
            let expression = convert_expression(expected, ty, expression)
                .with_context(|| format!("type mismatch assigning model property {name}"))?;
            extras.push(format!(
                "(String::from({name:?}), serde_json::json!({expression}))"
            ));
        }
    }
    values.push(format!(
        "f_extra: std::collections::BTreeMap::from([{}])",
        extras.join(", ")
    ));
    values.push(format!(
        "f_references: std::collections::BTreeMap::from([{}])",
        references.join(", ")
    ));
    values.push(format!("f_presence: {presence}"));
    let instance = format!("GuppieModelInstance {{ {} }}", values.join(", "));
    if shared_collection_type(root, state).is_some() {
        Ok(format!(
            "std::rc::Rc::new(std::cell::RefCell::new({instance}))"
        ))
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
        if state.contains_key(&format!("@recordarray:{root}"))
            && !state.contains_key("@record-array-push-guard")
        {
            let (parent, _) = root.split_once('.').expect("record array path");
            let mut guarded = state.clone();
            guarded.insert("@record-array-push-guard".to_owned(), Type::Bool);
            let body = dynamic_statement(statement, &guarded, input, input_names)?
                .context("missing guarded record model array push")?;
            return Ok(Some(format!("if self.f_{parent}.is_some() {{\n{body}}}\n")));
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
            let source_type = state
                .keys()
                .find_map(|key| key.strip_prefix(&format!("@sharedrecordtype:{argument}:")))
                .context("missing shared local record type")?;
            ensure!(
                shared_collection_type(root, state) == Some(source_type),
                "sharing local records requires a compatible model collection"
            );
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@localcollection:{root}"))
                || state.contains_key(&format!("@recordarray:{root}"))
            {
                ""
            } else {
                "item.borrow_mut().f_presence = 31;\n"
            };
            return Ok(Some(format!(
                "let item = local_{argument}.clone();\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{defaults}{destination}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        if let Some((source, index)) = collection_element(argument) {
            let target_type = shared_collection_type(root, state)
                .context("sharing elements requires compatible shared collections")?;
            ensure!(
                shared_collection_type(source, state) == Some(target_type),
                "sharing elements requires compatible shared collections"
            );
            let (ty, index) = compile_expression(index, state, input, input_names)?;
            ensure!(ty == Type::Number, "collection index must be numeric");
            let source_access = collection_access(source, state);
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@localmodel:{source}"))
                && !state.contains_key(&format!("@localcollection:{root}"))
                && !state.contains_key(&format!("@recordarray:{root}"))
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
                ensure!(
                    !state.contains_key(&format!("@recordarray:{root}")),
                    "mutating a record model array requires a local array alias"
                );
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

fn validate_dynamic_alias_scope(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    collection: &str,
) -> Result<()> {
    validate_dynamic_loop_transfer(steps, state, actions, Some(collection))
}

fn dynamic_loop_source(collection: &str, state: &BTreeMap<String, Type>) -> Option<String> {
    if state.contains_key(&format!("@dynamic:{collection}"))
        || state.contains_key(&format!("@sidelevelgeneric:{collection}"))
        || state.contains_key(&format!("@recordarray:{collection}"))
    {
        return Some(collection.to_owned());
    }
    let args = collection
        .strip_prefix("range(")
        .and_then(|text| text.strip_suffix(')'))?;
    expression_list(args).ok()?.into_iter().find_map(|bound| {
        let bound = bound.trim();
        let root = bound.strip_suffix(".length").or_else(|| {
            bound
                .strip_prefix("len(")
                .and_then(|value| value.strip_suffix(')'))
        })?;
        (state.contains_key(&format!("@dynamic:{root}"))
            || state.contains_key(&format!("@sidelevelgeneric:{root}"))
            || state.contains_key(&format!("@recordarray:{root}")))
        .then(|| root.to_owned())
    })
}

fn validate_dynamic_loop_transfer(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    transfer: Option<&str>,
) -> Result<()> {
    fn validate(
        steps: &[ActionStep],
        state: &BTreeMap<String, Type>,
        actions: &HashMap<String, ActionDefinition>,
        active: &mut BTreeSet<String>,
        safe: &mut BTreeSet<String>,
        loop_collections: &mut Vec<String>,
    ) -> Result<()> {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let statement = raw.trim();
                    if let Some(call) = statement.strip_prefix("call ") {
                        let (name, args) = call_parts(call);
                        let action = actions
                            .get(name)
                            .with_context(|| format!("unknown action {name}"))?;
                        let matching_arguments = expression_list(args)
                            .is_ok_and(|arguments| arguments.len() == action.params.len());
                        ensure!(
                            (args.is_empty() && action.params.is_empty())
                                || (matching_arguments
                                    && action.params.iter().all(|param| param != "input")),
                            "dynamic collection calls must match supported action parameters"
                        );
                        if !safe.contains(name) {
                            ensure!(
                                active.len() < 128,
                                "dynamic collection call analysis exceeds 128 actions"
                            );
                            ensure!(
                                active.insert(name.to_owned()),
                                "recursive native action call involving {name} is not supported"
                            );
                            validate(
                                &action.steps,
                                state,
                                actions,
                                active,
                                safe,
                                loop_collections,
                            )
                            .with_context(|| {
                                format!("action {name} while a dynamic collection is in use")
                            })?;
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
                            .or_else(|| {
                                statement.split_once(".push(").map(|(name, _)| name.trim())
                            });
                        let deleted_root = statement.strip_prefix("delete ").and_then(|target| {
                            target.trim().split_once('[').map(|(name, _)| name.trim())
                        });
                        let resizes_root = assignment_to_root
                            || pushed_root == Some(root)
                            || deleted_root == Some(root);
                        if resizes_root {
                            ensure!(
                                !loop_collections.iter().any(|collection| collection == root),
                                "cannot resize dynamic collection {root} while iterating {}",
                                loop_collections.join(", ")
                            );
                        }
                    }
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    validate(steps, state, actions, active, safe, loop_collections)?;
                    for branch in else_branches {
                        validate(
                            &branch.steps,
                            state,
                            actions,
                            active,
                            safe,
                            loop_collections,
                        )?;
                    }
                    validate(else_steps, state, actions, active, safe, loop_collections)?;
                }
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        validate(&case.steps, state, actions, active, safe, loop_collections)?;
                    }
                }
                ActionStep::ForLoop {
                    collection, steps, ..
                } => {
                    let source = dynamic_loop_source(collection, state);
                    if let Some(source) = &source {
                        ensure!(
                            loop_collections.len() < 8,
                            "dynamic collection loops cannot exceed 8 nested levels"
                        );
                        loop_collections.push(source.clone());
                    }
                    let result = validate(steps, state, actions, active, safe, loop_collections);
                    if source.is_some() {
                        loop_collections.pop();
                    }
                    result?;
                }
            }
        }
        Ok(())
    }
    let mut scoped_state = state.clone();
    let mut scoped_aliases = state
        .keys()
        .filter_map(|key| key.strip_prefix("@sharedarray:"))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    find_local_array_aliases(steps, &mut scoped_aliases);
    for alias in scoped_aliases {
        scoped_state.insert(format!("@dynamic:{alias}"), Type::Bool);
    }
    let mut loop_collections = transfer
        .map(|source| vec![source.to_owned()])
        .unwrap_or_default();
    loop {
        let aliases = scoped_state
            .keys()
            .filter_map(|key| key.strip_prefix("@arrayalias:"))
            .filter_map(|alias| alias.split_once(':'))
            .filter(|(_, source)| loop_collections.iter().any(|root| root == source))
            .map(|(alias, _)| alias.to_owned())
            .filter(|alias| !loop_collections.contains(alias))
            .collect::<Vec<_>>();
        if aliases.is_empty() {
            break;
        }
        loop_collections.extend(aliases);
    }
    let mut local_aliases = loop_collections.iter().cloned().collect::<BTreeSet<_>>();
    find_local_array_aliases(steps, &mut local_aliases);
    for alias in local_aliases {
        if !loop_collections.contains(&alias) {
            loop_collections.push(alias);
        }
    }
    validate(
        steps,
        &scoped_state,
        actions,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
        &mut loop_collections,
    )
}

fn loop_local_written(steps: &[ActionStep], name: &str) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            assignment(raw.trim()).is_some_and(|(target, _, _)| target == name)
        }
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
    source
        .split_once(char::is_whitespace)
        .map_or((source, ""), |(name, args)| (name, args.trim()))
}

fn range_loop_names(steps: &[ActionStep], state: &mut BTreeMap<String, Type>) {
    for step in steps {
        match step {
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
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
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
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
        ActionStep::Statement(raw) => raw
            .trim()
            .strip_prefix("local ")
            .or_else(|| raw.trim().strip_prefix("let "))
            .and_then(assignment)
            .is_some_and(|(_, op, expression)| op == "=" && expression == "[]"),
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_local_collections(steps)
                || else_branches
                    .iter()
                    .any(|branch| has_local_collections(&branch.steps))
                || has_local_collections(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => has_local_collections(steps),
        ActionStep::Match { cases, .. } => {
            cases.iter().any(|case| has_local_collections(&case.steps))
        }
    })
}

fn has_runtime_range(steps: &[ActionStep], state: &BTreeMap<String, Type>) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::ForLoop {
            collection, steps, ..
        } => {
            collection
                .trim()
                .strip_prefix("range(")
                .and_then(|args| args.strip_suffix(')'))
                .is_some_and(|args| {
                    args.split(',')
                        .any(|arg| constant_loop_number(arg, state).is_err())
                })
                || has_runtime_range(steps, state)
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_runtime_range(steps, state)
                || else_branches
                    .iter()
                    .any(|branch| has_runtime_range(&branch.steps, state))
                || has_runtime_range(else_steps, state)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| has_runtime_range(&case.steps, state)),
        ActionStep::Statement(_) => false,
    })
}

fn contains_action_call(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw.trim().starts_with("call "),
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            contains_action_call(steps)
                || else_branches
                    .iter()
                    .any(|branch| contains_action_call(&branch.steps))
                || contains_action_call(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => contains_action_call(steps),
        ActionStep::Match { cases, .. } => {
            cases.iter().any(|case| contains_action_call(&case.steps))
        }
    })
}

fn references_name(steps: &[ActionStep], name: &str) -> bool {
    let bindings = BTreeMap::from([(name.to_owned(), "__guppie_caller_local__".to_owned())]);
    fn contains(source: &str, bindings: &BTreeMap<String, String>) -> bool {
        substitute_loop_names(source, bindings) != source
    }
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => contains(raw, &bindings),
        ActionStep::Conditional {
            condition,
            steps,
            else_branches,
            else_steps,
        } => {
            contains(condition, &bindings)
                || references_name(steps, name)
                || else_branches.iter().any(|branch| {
                    contains(&branch.condition, &bindings) || references_name(&branch.steps, name)
                })
                || references_name(else_steps, name)
        }
        ActionStep::ForLoop {
            item_name,
            index_name,
            collection,
            steps,
        } => {
            item_name == name
                || index_name.as_deref() == Some(name)
                || contains(collection, &bindings)
                || references_name(steps, name)
        }
        ActionStep::Match { expression, cases } => {
            contains(expression, &bindings)
                || cases.iter().any(|case| {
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
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            may_replace_record(steps, root, actions, active, cached)
                || else_branches
                    .iter()
                    .any(|branch| may_replace_record(&branch.steps, root, actions, active, cached))
                || may_replace_record(else_steps, root, actions, active, cached)
        }
        ActionStep::ForLoop { steps, .. } => {
            may_replace_record(steps, root, actions, active, cached)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| may_replace_record(&case.steps, root, actions, active, cached)),
    })
}

fn validate_record_array_lifetimes(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    bindings: &BTreeMap<String, String>,
) -> Result<()> {
    fn visit(
        steps: &[ActionStep],
        state: &BTreeMap<String, Type>,
        actions: &HashMap<String, ActionDefinition>,
        bindings: &BTreeMap<String, String>,
        aliases: &BTreeSet<String>,
        active: &mut BTreeSet<String>,
    ) -> Result<()> {
        let mut aliases = aliases.clone();
        let mut bindings = bindings.clone();
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let statement = substitute_loop_names(raw, &bindings);
                    let statement = statement.trim();
                    if let Some(declaration) = statement
                        .strip_prefix("local ")
                        .or_else(|| statement.strip_prefix("let "))
                    {
                        if let Some((name, "=", value)) = assignment(declaration) {
                            if aliases.contains(value) {
                                aliases.insert(name.to_owned());
                            } else if state.get(value) == Some(&Type::OptionalRecord) {
                                bindings.insert(name.to_owned(), value.to_owned());
                            }
                        }
                        continue;
                    }
                    if let Some((target, _, _)) = assignment(statement) {
                        ensure!(!aliases.contains(target)
                            && !state.keys().filter_map(|key| key.strip_prefix("@recordarray:"))
                                .any(|path| path.split_once('.').is_some_and(|(parent, _)| parent == target)),
                            "cannot replace a record or model array while a collection element is in use");
                    }
                    if let Some((target, _)) = push_arguments(statement)? {
                        ensure!(!aliases.contains(target),
                            "cannot resize a record model array while a collection element is in use");
                    }
                    if let Some(target) = statement
                        .strip_prefix("delete ")
                        .and_then(|value| value.split_once('[').map(|(root, _)| root.trim()))
                    {
                        ensure!(!aliases.contains(target),
                            "cannot resize a record model array while a collection element is in use");
                    }
                    if let Some(call) = statement.strip_prefix("call ") {
                        let (name, args) = call_parts(call);
                        let action = actions
                            .get(name)
                            .with_context(|| format!("unknown action {name}"))?;
                        ensure!(
                            active.insert(name.to_owned()),
                            "recursive native action call involving {name} is not supported"
                        );
                        let mut callee_bindings = BTreeMap::new();
                        if action.params.len() == 1 && action.params[0] != "input" {
                            let arguments = expression_list(args)?;
                            if arguments.len() == 1 {
                                callee_bindings.insert(
                                    action.params[0].clone(),
                                    arguments[0].trim().to_owned(),
                                );
                            }
                        }
                        visit(
                            &action.steps,
                            state,
                            actions,
                            &callee_bindings,
                            &aliases,
                            active,
                        )?;
                        active.remove(name);
                    }
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    visit(steps, state, actions, &bindings, &aliases, active)?;
                    for branch in else_branches {
                        visit(&branch.steps, state, actions, &bindings, &aliases, active)?;
                    }
                    visit(else_steps, state, actions, &bindings, &aliases, active)?;
                }
                ActionStep::ForLoop { steps, .. } => {
                    visit(steps, state, actions, &bindings, &aliases, active)?
                }
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        visit(&case.steps, state, actions, &bindings, &aliases, active)?;
                    }
                }
            }
        }
        Ok(())
    }
    let aliases = state
        .keys()
        .filter_map(|key| {
            key.strip_prefix("@recordarray:")
                .or_else(|| key.strip_prefix("@optionalarray:"))
                .map(str::to_owned)
        })
        .collect();
    visit(
        steps,
        state,
        actions,
        bindings,
        &aliases,
        &mut BTreeSet::new(),
    )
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
                let implicit_local = assignment(statement).and_then(|(name, _, _)| {
                    (identifier(name)
                        && !state.contains_key(name)
                        && !bindings.contains_key(name)
                        && references_name(&steps[step_index + 1..], name)
                        && shape_type(name, state).is_none()
                        && array_length(name, state).is_none()
                        && !state.contains_key(&format!("@dynamic:{name}"))
                        && !state.contains_key(&format!("@map:{name}"))
                        && !state
                            .keys()
                            .any(|key| key.starts_with(&format!("{name}.")) || key.starts_with(&format!("{name}["))))
                    .then_some(statement)
                });
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                    .or(implicit_local)
                {
                    let (name, op, expression) = assignment(declaration)
                        .context("native local declaration requires an assignment")?;
                    ensure!(
                        op == "=" && state_identifier(name),
                        "invalid native local declaration"
                    );
                    ensure!(
                        !state.contains_key(name)
                            && !bindings.contains_key(name)
                            && shape_type(name, state).is_none()
                            && array_length(name, state).is_none()
                            && !state.contains_key(&format!("@dynamic:{name}"))
                            && !state.contains_key(&format!("@map:{name}"))
                            && !state.keys().any(|key| key.starts_with(&format!("{name}."))
                                || key.starts_with(&format!("{name}["))),
                        "native local {name} cannot shadow state or another local"
                    );
                    if expression == "[]" {
                        let remaining = &steps[step_index + 1..];
                        if let Some(group) = state.keys().find_map(|key| {
                            key.strip_prefix(&format!("@localmodel:{name}:"))
                                .map(str::to_owned)
                        }) {
                            let mut aliases = BTreeSet::from([name.to_owned()]);
                            find_local_array_aliases(remaining, &mut aliases);
                            let shared_array = aliases.len() > 1
                                || aliases.iter().any(|alias| {
                                    state.contains_key(&format!("@escapedarray:{alias}"))
                                });
                            let mut literals = Vec::new();
                            for alias in &aliases {
                                find_collection_items(remaining, alias, true, &mut literals)?;
                            }
                            let references = literals
                                .iter()
                                .flat_map(|fields| fields.iter())
                                .filter_map(|(field, value)| {
                                    state
                                        .keys()
                                        .any(|key| {
                                            key.starts_with(&format!(
                                                "@localmodelrecord:{}:",
                                                value.trim()
                                            ))
                                        })
                                        .then_some(field.clone())
                                })
                                .collect::<BTreeSet<_>>();
                            for reference in references {
                                ensure!(literals.iter().all(|fields| fields.contains_key(&reference)),
                                    "nested model reference {name}.{reference} must be present in every local object");
                                state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
                                for (field, ty) in [
                                    ("x", Type::Number),
                                    ("y", Type::Number),
                                    ("z", Type::Number),
                                    ("model", Type::String),
                                    ("angle", Type::Number),
                                    ("pitch", Type::Number),
                                    ("scale", Type::Number),
                                    ("visible", Type::Bool),
                                ] {
                                    let ty = if model_optional_bit(field).is_some() {
                                        ty.optional().expect("model field is scalar")
                                    } else {
                                        ty
                                    };
                                    state.insert(format!("{name}[0].{reference}.{field}"), ty);
                                }
                            }
                            for (field, ty) in [
                                ("x", Type::Number),
                                ("y", Type::Number),
                                ("z", Type::Number),
                                ("model", Type::String),
                                ("angle", Type::Number),
                                ("pitch", Type::Number),
                                ("scale", Type::Number),
                                ("visible", Type::Bool),
                            ] {
                                let ty = if model_optional_bit(field).is_some()
                                    && literals.iter().any(|fields| !fields.contains_key(field))
                                {
                                    ty.optional().expect("model field is scalar")
                                } else {
                                    ty
                                };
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
                        ensure!(
                            !pushes.is_empty(),
                            "local collection {name} requires an inferable flat scalar object"
                        );
                        let mut writes = BTreeMap::new();
                        find_local_collection_writes(
                            remaining,
                            name,
                            &BTreeSet::new(),
                            &mut writes,
                        );
                        let members = pushes
                            .iter()
                            .flat_map(|fields| fields.keys().cloned())
                            .chain(writes.keys().cloned())
                            .collect::<BTreeSet<_>>();
                        ensure!(
                            !members.is_empty() && pushes.iter().all(|fields| !fields.is_empty()),
                            "local collection objects must not be empty"
                        );
                        let mut fields = String::new();
                        for field in members {
                            let ty = pushes
                                .iter()
                                .filter_map(|fields| fields.get(&field))
                                .chain(writes.get(&field).into_iter().flatten())
                                .find_map(|expression| {
                                    compile_expression(
                                        expression,
                                        &inference_state,
                                        input,
                                        &mut BTreeSet::new(),
                                    )
                                    .ok()
                                    .and_then(|(ty, _)| {
                                        matches!(ty, Type::Bool | Type::Number | Type::String)
                                            .then_some(ty)
                                    })
                                })
                                .with_context(|| {
                                    format!("cannot infer scalar field {name}.{field}")
                                })?;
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
                        let (parent, member) = expression
                            .split_once('.')
                            .context("record model array requires a top-level nullable record")?;
                        ensure!(
                            state.get(parent) == Some(&Type::OptionalRecord) && identifier(member),
                            "record model array requires a top-level nullable record"
                        );
                        let group = state
                            .keys()
                            .find_map(|key| {
                                key.strip_prefix(&format!("@recordarraygroup:{expression}:"))
                            })
                            .context("missing record model array type")?
                            .to_owned();
                        for (field, ty) in [
                            ("x", Type::Number),
                            ("y", Type::Number),
                            ("model", Type::String),
                            ("z", Type::OptionalNumber),
                            ("angle", Type::OptionalNumber),
                            ("pitch", Type::OptionalNumber),
                            ("scale", Type::OptionalNumber),
                            ("visible", Type::OptionalBool),
                        ] {
                            state.insert(format!("{name}[0].{field}"), ty);
                        }
                        for marker in [
                            "@dynamic",
                            "@localcollection",
                            "@localmodel",
                            "@sharedarray",
                            "@optionalarray",
                        ] {
                            state.insert(format!("{marker}:{name}"), Type::Bool);
                        }
                        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
                        state.insert(format!("{name}.length"), Type::Number);
                        result.push_str(&format!(
                            "let mut local_{name} = self.f_{parent}.as_ref().map(|record| record.f_{member}.clone());\n"
                        ));
                        continue;
                    }
                    if identifier(expression)
                        && state.contains_key(&format!("@sharedarray:{expression}"))
                    {
                        let prefix = format!("{expression}[0].");
                        let fields = state
                            .iter()
                            .filter_map(|(key, ty)| {
                                key.strip_prefix(&prefix)
                                    .map(|field| (format!("{name}[0].{field}"), *ty))
                            })
                            .collect::<Vec<_>>();
                        state.extend(fields);
                        let references = state
                            .keys()
                            .filter_map(|key| {
                                key.strip_prefix(&format!("@modelref:{expression}:"))
                                    .map(str::to_owned)
                            })
                            .collect::<Vec<_>>();
                        for reference in references {
                            state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
                        }
                        let group = shared_collection_type(expression, state)
                            .context("missing shared model collection type")?
                            .to_owned();
                        for marker in [
                            "@dynamic",
                            "@localcollection",
                            "@localmodel",
                            "@sharedarray",
                        ] {
                            state.insert(format!("{marker}:{name}"), Type::Bool);
                        }
                        if state.contains_key(&format!("@optionalarray:{expression}")) {
                            state.insert(format!("@optionalarray:{name}"), Type::Bool);
                        }
                        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
                        state.insert(format!("@arrayalias:{name}:{expression}"), Type::Bool);
                        state.insert(format!("{name}.length"), Type::Number);
                        result.push_str(&format!(
                            "let mut local_{name} = local_{expression}.clone();\n"
                        ));
                        continue;
                    }
                    if identifier(expression)
                        && (shape_type(expression, state).is_some()
                            || state.get(expression) == Some(&Type::OptionalRecord)
                            || state.contains_key(&format!("@localrecord:{expression}")))
                    {
                        let remaining = &steps[step_index + 1..];
                        ensure!(
                            !loop_local_written(remaining, name),
                            "native record alias {name} cannot be reassigned"
                        );
                        ensure!(
                            !loop_local_written(remaining, expression),
                            "record {expression} cannot be replaced while alias {name} is in scope"
                        );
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
                            if state.contains_key(&format!("@dynamic:{root}")) {
                                let remaining = &steps[step_index + 1..];
                                ensure!(
                                    !loop_local_written(remaining, name),
                                    "native collection alias {name} cannot be reassigned"
                                );
                                if state.contains_key(&format!("@recordarray:{root}")) {
                                    let (parent, _) =
                                        root.split_once('.').expect("record array path");
                                    ensure!(!may_replace_record(remaining, parent, actions, &mut BTreeSet::new(), &mut BTreeMap::new()),
                                        "cannot replace record {parent} while collection alias {name} is in scope");
                                }
                                if state.keys().any(|key| key.starts_with("@recordarray:")) {
                                    validate_record_array_lifetimes(
                                        remaining, state, actions, bindings,
                                    )
                                    .with_context(|| {
                                        format!("while collection alias {name} is in scope")
                                    })?;
                                }
                                validate_dynamic_alias_scope(remaining, state, actions, root)
                                    .with_context(|| {
                                        format!("while collection alias {name} is in scope")
                                    })?;
                                state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                                let (ty, index) =
                                    compile_expression(index, state, input, input_names)?;
                                ensure!(ty == Type::Number, "collection index must be numeric");
                                *budget =
                                    budget.checked_add(1).context("alias expansion overflow")?;
                                ensure!(
                                    *budget <= 4096,
                                    "native loop expansion exceeds 4096 iterations"
                                );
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
                        if let Some(group) = state.keys().find_map(|key| {
                            key.strip_prefix(&format!("@localmodelrecord:{name}:"))
                                .map(str::to_owned)
                        }) {
                            let fields = object_fields(expression)?;
                            state.insert(format!("@sharedrecord:{name}"), Type::Bool);
                            state.insert(format!("@sharedrecordtype:{name}:{group}"), Type::Bool);
                            let instance =
                                compile_model_item(name, expression, state, input, input_names)?;
                            for (field, ty) in [
                                ("x", Type::Number),
                                ("y", Type::Number),
                                ("z", Type::Number),
                                ("model", Type::String),
                                ("angle", Type::Number),
                                ("pitch", Type::Number),
                                ("scale", Type::Number),
                                ("visible", Type::Bool),
                            ] {
                                let ty = if model_optional_bit(field).is_some()
                                    && !fields.contains_key(field)
                                {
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
                        let inner = expression
                            .trim()
                            .strip_prefix('{')
                            .and_then(|v| v.strip_suffix('}'))
                            .context("local record requires an object literal")?;
                        for item in expression_list(inner)? {
                            let (key, _) = item
                                .split_once(':')
                                .context("local record property needs a value")?;
                            let key = key.trim();
                            let key = if key.starts_with('"') {
                                serde_json::from_str::<String>(key)?
                            } else {
                                key.to_owned()
                            };
                            let (ty, value) =
                                compile_expression(&fields[&key], state, input, input_names)?;
                            ensure!(
                                matches!(ty, Type::Bool | Type::Number | Type::String),
                                "native local record fields require non-null scalar values"
                            );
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
                    let (ty, expression) =
                        compile_expression(expression, state, input, input_names)?;
                    ensure!(
                        matches!(
                            ty,
                            Type::Bool
                                | Type::Number
                                | Type::String
                                | Type::OptionalVoxelWorld
                                | Type::SideLevel
                        ),
                        "native locals require scalar values, voxel worlds, or side_level results"
                    );
                    if ty == Type::SideLevel {
                        state.insert(format!("@localsidelevel:{name}"), Type::Bool);
                    }
                    state.insert(name.to_owned(), ty);
                    state.insert(format!("@local:{name}"), ty);
                    let mutable = if loop_local_written(&steps[step_index + 1..], name) {
                        "mut "
                    } else {
                        ""
                    };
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
                        ensure!(
                            !bindings.keys().any(|name| state.contains_key(name)
                                || shape_type(name, state).is_some()
                                || array_length(name, state).is_some()
                                || state.contains_key(&format!("@dynamic:{name}"))
                                || state.contains_key(&format!("@map:{name}"))),
                            "calls cannot use a loop variable that shadows state"
                        );
                    }
                    let (name, arguments) = call_parts(call);
                    ensure!(identifier(name), "native call requires an action name");
                    let action = actions
                        .get(name)
                        .with_context(|| format!("unknown action {name}"))?;
                    calls.insert(name.to_owned());
                    if action.params.is_empty() {
                        ensure!(
                            arguments.is_empty(),
                            "native call {name} takes no arguments"
                        );
                        result.push_str(&format!("self.a_{name}();\n"));
                        if dynamic {
                            result.push_str("if let Some(error) = &self.f_collection_error { return Err(error.clone()); }\n");
                        }
                    } else {
                        let args = expression_list(arguments)?;
                        if args.len() == action.params.len() {
                            let compiled_args = args
                                .iter()
                                .map(|argument| {
                                    let argument = substitute_loop_names(argument.trim(), bindings);
                                    compile_expression(&argument, state, input, input_names)
                                })
                                .collect::<Result<Vec<_>>>();
                            if let Ok(compiled_args) = compiled_args {
                                if compiled_args.iter().all(|(ty, _)| {
                                    matches!(
                                        ty,
                                        Type::Bool
                                            | Type::Number
                                            | Type::String
                                            | Type::StringArray2
                                    )
                                }) {
                                    ensure!(
                                        !state.contains_key(&format!("@action:{name}")),
                                        "recursive native action call involving {name} is not supported"
                                    );
                                    validate_dynamic_loop(&action.steps, state, actions)
                                        .with_context(|| {
                                            format!("while calling scalar action {name}")
                                        })?;
                                    let mut callee_state = state.clone();
                                    let locals = state
                                        .keys()
                                        .filter_map(|key| {
                                            key.strip_prefix("@local:")
                                                .or_else(|| key.strip_prefix("@localrecord:"))
                                                .or_else(|| key.strip_prefix("@localcollection:"))
                                                .or_else(|| key.strip_prefix("@localsidelevel:"))
                                        })
                                        .collect::<Vec<_>>();
                                    callee_state.retain(|key, _| {
                                        !locals.iter().any(|local| {
                                            key == *local
                                                || key.starts_with(&format!("{local}."))
                                                || key.starts_with(&format!("{local}["))
                                                || key == &format!("@local:{local}")
                                                || key == &format!("@localrecord:{local}")
                                                || key == &format!("@localcollection:{local}")
                                                || key == &format!("@localsidelevel:{local}")
                                                || key == &format!("@sharedarray:{local}")
                                                || key == &format!("@optionalarray:{local}")
                                                || key == &format!("@dynamic:{local}")
                                                || key == &format!("@generic:{local}")
                                        })
                                    });
                                    let mut declarations = String::new();
                                    for (param, (ty, value)) in
                                        action.params.iter().zip(compiled_args.iter())
                                    {
                                        ensure!(
                                            state_identifier(param) && !state.contains_key(param),
                                            "native action parameter {param} shadows state"
                                        );
                                        callee_state.insert(param.clone(), *ty);
                                        callee_state.insert(format!("@local:{param}"), *ty);
                                        if *ty == Type::StringArray2 {
                                            callee_state.insert(
                                                format!("@fixed:{param}:2"),
                                                Type::Bool,
                                            );
                                            callee_state
                                                .insert(format!("{param}[0]"), Type::String);
                                            callee_state
                                                .insert(format!("{param}[1]"), Type::String);
                                        }
                                        let mutable = if loop_local_written(&action.steps, param) {
                                            "mut "
                                        } else {
                                            ""
                                        };
                                        declarations.push_str(&format!(
                                            "let {mutable}local_{param} = {value};\n"
                                        ));
                                    }
                                    callee_state.insert(format!("@action:{name}"), Type::Bool);
                                    let body = compile_steps(
                                        &action.steps,
                                        &callee_state,
                                        actions,
                                        sounds,
                                        music,
                                        false,
                                        calls,
                                        input_names,
                                        &BTreeMap::new(),
                                        false,
                                        budget,
                                    )
                                    .with_context(|| format!("scalar-parameter action {name}"))?;
                                    if dynamic {
                                        result.push_str(&format!(
                                            "(|| -> Result<(), String> {{\n{declarations}{body} Ok(())\n}})()?;\n"
                                        ));
                                    } else {
                                        result.push_str(&format!("{{\n{declarations}{body}}}\n"));
                                    }
                                    continue;
                                }
                            }
                        }
                        ensure!(
                            action.params.len() == 1 && action.params[0] != "input",
                            "native calls support one record parameter"
                        );
                        ensure!(
                            args.len() == 1,
                            "native call {name} requires one record argument"
                        );
                        let mut root = substitute_loop_names(args[0].trim(), bindings);
                        let element = root
                            .split_once('[')
                            .and_then(|(collection, suffix)| {
                                suffix
                                    .strip_suffix(']')
                                    .map(|index| (collection.to_owned(), index.to_owned()))
                            })
                            .filter(|(collection, _)| {
                                identifier(collection)
                                    && state.contains_key(&format!("@dynamic:{collection}"))
                            });
                        ensure!(
                            !element.as_ref().is_some_and(|(collection, _)| state
                                .contains_key(&format!("@localcollection:{collection}"))),
                            "passing local collection elements to actions is not supported"
                        );
                        let local_record = state.contains_key(&format!("@localrecord:{root}"));
                        ensure!(element.is_some() || (identifier(&root)
                            && (local_record || shape_type(&root, state).is_some() || state.get(&root) == Some(&Type::OptionalRecord))),
                            "native record arguments require a local, state, or dynamic collection record");
                        let param = &action.params[0];
                        ensure!(
                            !loop_local_written(&action.steps, param)
                                && !loop_local_written(&action.steps, &root),
                            "native record argument cannot be reassigned or replaced"
                        );
                        if element.is_some() {
                            validate_dynamic_alias_scope(
                                &action.steps,
                                state,
                                actions,
                                element
                                    .as_ref()
                                    .expect("checked dynamic element")
                                    .0
                                    .as_str(),
                            )
                            .with_context(|| {
                                format!("while passing collection element to {name}")
                            })?;
                        } else if local_record {
                            ensure!(
                                !contains_action_call(&action.steps),
                                "calls inside actions receiving a local record are not supported"
                            );
                            ensure!(
                                param == &root || !references_name(&action.steps, &root),
                                "called action cannot access caller local {root} by name"
                            );
                        } else {
                            ensure!(
                                !may_replace_record(&action.steps, &root, actions, &mut BTreeSet::new(), &mut BTreeMap::new()),
                                "an action call may replace record {root} while it is passed by reference"
                            );
                        }
                        ensure!(
                            !state.contains_key(&format!("@action:{name}")),
                            "recursive native action call involving {name} is not supported"
                        );
                        ensure!(
                            state
                                .keys()
                                .filter(|key| key.starts_with("@action:"))
                                .count()
                                < 128,
                            "native record-parameter action nesting exceeds 128"
                        );
                        *budget = budget.checked_add(1).context("action expansion overflow")?;
                        ensure!(*budget <= 4096, "native action expansion exceeds 4096");
                        let mut callee_state = state.clone();
                        callee_state.retain(|key, _| {
                            !key.starts_with("@localmodel:")
                                && !key.starts_with("@localmodelrecord:")
                                && !key.starts_with("@escapedarray:")
                        });
                        let locals = state
                            .keys()
                            .filter_map(|key| {
                                key.strip_prefix("@local:")
                                    .or_else(|| key.strip_prefix("@localrecord:"))
                                    .or_else(|| key.strip_prefix("@localcollection:"))
                            })
                            .filter(|name| !local_record || *name != root)
                            .collect::<Vec<_>>();
                        callee_state.retain(|key, _| {
                            !locals.iter().any(|local| {
                                key == *local
                                    || key.starts_with(&format!("{local}."))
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
                            })
                        });
                        if let Some((collection, index)) = element {
                            let (ty, index) =
                                compile_expression(&index, state, input, input_names)?;
                            ensure!(ty == Type::Number, "collection index must be numeric");
                            let mut local = format!("guppie_argument_index_{}", *budget);
                            while callee_state.contains_key(&local) || bindings.contains_key(&local)
                            {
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
                            &action.steps,
                            &callee_state,
                            actions,
                            sounds,
                            music,
                            false,
                            calls,
                            input_names,
                            &callee_bindings,
                            false,
                            budget,
                        )
                        .with_context(|| format!("record-parameter action {name}"))?;
                        if dynamic {
                            result.push_str(&format!(
                                "(|| -> Result<(), String> {{\n{body} Ok(())\n}})()?;\n"
                            ));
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
                    let argument = audio_asset_argument(statement, "music.play")?
                        .context("invalid music.play call")?;
                    if let Ok(name) = serde_json::from_str::<String>(argument) {
                        let name = name.to_lowercase();
                        ensure!(music.contains(&name), "unknown music {name}");
                        result.push_str(&format!(
                            "self.f_audio_events.push({:?}.to_owned());\n",
                            format!("music.play\0{name}")
                        ));
                    } else {
                        let (ty, expression) =
                            compile_expression(argument, state, input, input_names)?;
                        ensure!(
                            ty == Type::String,
                            "music.play requires a string asset name"
                        );
                        let mut names = music.iter().collect::<Vec<_>>();
                        names.sort();
                        let arms = names
                            .into_iter()
                            .map(|name| {
                                format!(
                                    "{name:?} => self.f_audio_events.push({:?}.to_owned()),",
                                    format!("music.play\0{name}")
                                )
                            })
                            .collect::<String>();
                        result.push_str(&format!(
                            "let audio_track = {expression}; match audio_track.as_str() {{ {arms} _ => self.f_collection_error = Some(format!(\"unknown music asset {{}}\", audio_track)), }}\n"
                        ));
                    }
                } else if let Some(compiled) =
                    dynamic_statement(statement, state, input, input_names)?
                {
                    if push_arguments(statement)?.is_some_and(|(root, _)| {
                        state.contains_key(&format!("@localcollection:{root}"))
                    }) {
                        ensure!(
                            !statement.starts_with("array.push("),
                            "local collections require method-style push"
                        );
                        *budget = budget
                            .checked_add(1)
                            .context("local collection expansion overflow")?;
                        ensure!(
                            *budget <= 1024,
                            "local collection construction exceeds 1024 expanded steps"
                        );
                    }
                    result.push_str(&compiled);
                } else if let Some((target, op, expression)) = assignment(statement) {
                    if state.get(target) == Some(&Type::OptionalRecord) {
                        ensure!(op == "=", "nullable records require simple assignment");
                        let expression = compile_record_expression(
                            expression,
                            target,
                            state,
                            input,
                            input_names,
                            0,
                        )?;
                        result.push_str(&format!("{} = {expression};\n", field(target)));
                        continue;
                    }
                    if shape_type(target, state).is_some()
                        || state
                            .keys()
                            .any(|key| key.starts_with(&format!("@fixed:{target}:")))
                    {
                        ensure!(
                            op == "=",
                            "structured replacement requires simple assignment"
                        );
                        let expression = compile_shape_expression(
                            expression,
                            target,
                            state,
                            input,
                            input_names,
                            0,
                        )?;
                        let access = state_access(target, state, true);
                        result.push_str(&format!(
                            "{{ let value = {expression}; {access} = value; }}\n"
                        ));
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
                        ensure!(
                            !state.contains_key(&format!("@recordarray:{target}")),
                            "replacing a record model array is not supported"
                        );
                        let collection = collection_access(target, state);
                        let shared_array = state.contains_key(&format!("@sharedarray:{target}"));
                        let optional_array =
                            state.contains_key(&format!("@optionalarray:{target}"));
                        ensure!(op == "=", "invalid collection assignment");
                        if expression == "[]" {
                            if shared_array {
                                let value = "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))";
                                let value = if optional_array {
                                    format!("Some({value})")
                                } else {
                                    value.to_owned()
                                };
                                result.push_str(&format!("local_{target} = {value};\n"));
                            } else {
                                result.push_str(&format!("{collection}.clear();\n"));
                            }
                            continue;
                        }
                        if expression.trim_start().starts_with('[') {
                            let items = expression_list(
                                expression
                                    .trim()
                                    .strip_prefix('[')
                                    .and_then(|value| value.strip_suffix(']'))
                                    .context("invalid model collection literal")?,
                            )?;
                            ensure!(
                                items.len() <= 1024,
                                "model collection literal exceeds capacity 1024"
                            );
                            let generic = state.contains_key(&format!("@generic:{target}"));
                            let values = items
                                .iter()
                                .map(|item| {
                                    if generic {
                                        compile_generic_item(
                                            target,
                                            item,
                                            state,
                                            input,
                                            input_names,
                                        )
                                    } else {
                                        compile_model_item(target, item, state, input, input_names)
                                    }
                                })
                                .collect::<Result<Vec<_>>>()?;
                            let value = format!("vec![{}]", values.join(", "));
                            if shared_array {
                                let value = format!(
                                    "std::rc::Rc::new(std::cell::RefCell::new({value}))"
                                );
                                let value = if optional_array {
                                    format!("Some({value})")
                                } else {
                                    value
                                };
                                result.push_str(&format!("local_{target} = {value};\n"));
                            } else {
                                result.push_str(&format!("{collection} = {value};\n"));
                            }
                            continue;
                        }
                        let side_level_collection =
                            expression.split_once('.').is_some_and(|(root, _)| {
                                state.contains_key(&format!("@localsidelevel:{root}"))
                            });
                        if side_level_collection {
                            let (ty, values) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(
                                ty == Type::SideLevelCollection,
                                "side_level collection assignment requires a collection result"
                            );
                            let property = expression
                                .split_once('.')
                                .map(|(_, property)| property)
                                .unwrap_or_default();
                            if matches!(
                                property,
                                "scenery" | "entities" | "checkpoints" | "pickups"
                            ) && state.contains_key(&format!("@dynamic:{target}"))
                                && !state.contains_key(&format!("@generic:{target}"))
                            {
                                let shared_model = shared_collection_type(target, state).is_some();
                                let item = if shared_model {
                                    "std::rc::Rc::new(std::cell::RefCell::new(guppie_model_from_json(item)?))"
                                } else {
                                    "guppie_model_from_json(item)?"
                                };
                                let value = format!(
                                    "{{ let items = {values}; if items.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} items.into_iter().map(|item| Ok({item})).collect::<Result<Vec<_>, String>>()? }}"
                                );
                                let collection = collection_access_mut(target, state);
                                result.push_str(&format!("{collection} = {value};\n"));
                                continue;
                            }
                            ensure!(
                                state.contains_key(&format!("@generic:{target}")),
                                "side_level {target} cannot be assigned to a 3D model collection"
                            );
                            ensure!(
                                !shared_array && !optional_array,
                                "side_level collection assignment does not support shared or optional targets"
                            );
                            let item_type = shared_collection_type(target, state).unwrap_or(target);
                            let value = format!(
                                "{{ let items = {values}; if items.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} items.into_iter().map(|item| serde_json::from_value::<GuppieDynamic_{item_type}>(item).map_err(|error| error.to_string())).collect::<Result<Vec<_>, String>>()? }}"
                            );
                            result.push_str(&format!("{collection} = {value};\n"));
                            continue;
                        }
                        if state.contains_key(&format!("@generic:{target}")) {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|value| value.strip_suffix(']'))
                            {
                                let items = expression_list(inner)?;
                                ensure!(
                                    items.len() <= 1024,
                                    "generic collection {target} exceeds capacity 1024"
                                );
                                *budget = budget
                                    .checked_add(items.len())
                                    .context("generic collection expansion overflow")?;
                                ensure!(
                                    *budget <= 1024,
                                    "generic collection construction exceeds 1024 expanded steps"
                                );
                                let items = items
                                    .iter()
                                    .map(|item| {
                                        compile_generic_item(
                                            target,
                                            item,
                                            state,
                                            input,
                                            input_names,
                                        )
                                    })
                                    .collect::<Result<Vec<_>>>()?;
                                result.push_str(&format!(
                                    "{collection} = vec![{}];\n",
                                    items.join(", ")
                                ));
                                continue;
                            }
                        }
                        if state.contains_key(&format!("@localcollection:{target}")) {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                            {
                                let items = expression_list(inner)?;
                                ensure!(
                                    items.len() <= 1024,
                                    "local collection {target} exceeds capacity 1024"
                                );
                                *budget = budget
                                    .checked_add(items.len())
                                    .context("local collection expansion overflow")?;
                                ensure!(
                                    *budget <= 1024,
                                    "local collection construction exceeds 1024 expanded steps"
                                );
                                let items = items
                                    .iter()
                                    .map(|item| {
                                        if state.contains_key(&format!("@generic:{target}")) {
                                            compile_generic_item(
                                                target,
                                                item,
                                                state,
                                                input,
                                                input_names,
                                            )
                                        } else {
                                            compile_model_item(
                                                target,
                                                item,
                                                state,
                                                input,
                                                input_names,
                                            )
                                        }
                                    })
                                    .collect::<Result<Vec<_>>>()?;
                                if shared_array {
                                    let value = format!(
                                        "std::rc::Rc::new(std::cell::RefCell::new(vec![{}]))",
                                        items.join(", ")
                                    );
                                    let value = if optional_array {
                                        format!("Some({value})")
                                    } else {
                                        value
                                    };
                                    result.push_str(&format!("local_{target} = {value};\n"));
                                } else {
                                    result.push_str(&format!(
                                        "{collection} = vec![{}];\n",
                                        items.join(", ")
                                    ));
                                }
                                continue;
                            }
                        }
                        if shared_array && state.contains_key(&format!("@sharedarray:{expression}"))
                        {
                            let fields = |root: &str| {
                                state
                                    .iter()
                                    .filter_map(|(key, ty)| {
                                        key.strip_prefix(&format!("{root}[0]."))
                                            .map(|field| (field.to_owned(), *ty))
                                    })
                                    .collect::<BTreeMap<_, _>>()
                            };
                            let references = |root: &str| {
                                state
                                    .keys()
                                    .filter_map(|key| {
                                        key.strip_prefix(&format!("@modelref:{root}:"))
                                            .map(str::to_owned)
                                    })
                                    .collect::<BTreeSet<_>>()
                            };
                            ensure!(
                                shared_collection_type(target, state)
                                    == shared_collection_type(expression, state)
                                    && fields(target) == fields(expression)
                                    && references(target) == references(expression),
                                "model array aliases require compatible collection types"
                            );
                            let source_optional =
                                state.contains_key(&format!("@optionalarray:{expression}"));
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
                                let new_array = if optional_array {
                                    format!("Some({new_array})")
                                } else {
                                    new_array.to_owned()
                                };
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
                        ensure!(
                            !state.contains_key(&format!("@localcollection:{target}")),
                            "local model collections do not support filter assignment"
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
                            ensure!(
                                op == "=",
                                "native map assignment does not support compound operators"
                            );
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
                                ensure!(
                                    identifier(reference)
                                        && identifier(field)
                                        && state
                                            .contains_key(&format!("@modelref:{root}:{reference}")),
                                    "unsupported nested model reference {reference}"
                                );
                                let expected =
                                    *state.get(&format!("{root}[0].{member}")).with_context(
                                        || format!("unknown nested model property {member}"),
                                    )?;
                                let (index_type, index) =
                                    compile_expression(index, state, input, input_names)?;
                                ensure!(
                                    index_type == Type::Number,
                                    "collection index must be numeric"
                                );
                                let (ty, expr) =
                                    compile_expression(expression, state, input, input_names)?;
                                let presence = if let Some(bit) = model_optional_bit(field) {
                                    ensure!(op == "=" && ty != Type::Null && ty != expected && ty.optional() == Some(expected),
                                        "optional model fields require a non-null scalar assignment");
                                    format!("item.f_presence |= {bit};")
                                } else {
                                    ensure!(
                                        op == "=" || expected == Type::Number,
                                        "compound assignment requires a number"
                                    );
                                    String::new()
                                };
                                let expr = if presence.is_empty() {
                                    convert_expression(expected, ty, expr).with_context(|| {
                                        format!("type mismatch assigning {target}")
                                    })?
                                } else {
                                    expr
                                };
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
                            if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                                let expr = convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?;
                                ensure!(
                                    op == "=" || expected == Type::Number,
                                    "compound assignment requires a number"
                                );
                                let update = if op == "=" {
                                    format!("let updated = {expr};")
                                } else {
                                    let getter = if expected == Type::Number {
                                        "number"
                                    } else {
                                        unreachable!("compound model extras are numeric")
                                    };
                                    let item = if shared_collection_type(root, state).is_some() {
                                        format!("let item = {collection}[index].borrow();")
                                    } else {
                                        format!("let item = &{collection}[index];")
                                    };
                                    let binary_op = op
                                        .strip_suffix('=')
                                        .expect("compound assignment has a trailing equals sign");
                                    format!(
                                        "{item} let value = {expr}; let updated = (guppie_model_extra_{getter}(&item, {member:?})?) {binary_op} value;"
                                    )
                                };
                                let item = if shared_collection_type(root, state).is_some() {
                                    format!("let item = {collection}[index].borrow_mut();")
                                } else {
                                    format!("let item = &mut {collection}[index];")
                                };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; {update} {item} item.f_extra.insert(String::from({member:?}), serde_json::json!(updated)); }}\n"
                                ));
                                continue;
                            }
                            if state.contains_key(&format!("@localmodel:{root}"))
                                && expected.optional() == Some(expected)
                            {
                                let bit = model_optional_bit(member)
                                    .context("invalid optional model field")?;
                                ensure!(
                                    op == "="
                                        && ty != Type::Null
                                        && ty != expected
                                        && ty.optional() == Some(expected),
                                    "optional model fields require a non-null scalar assignment"
                                );
                                let borrow = if state.contains_key(&format!("@sharedarray:{root}"))
                                {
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
                            if let Some(bit) = model_optional_bit(member)
                                .filter(|_| expected.optional() == Some(expected))
                            {
                                ensure!(op == "=", "compound assignment requires a number");
                                ensure!(
                                    ty != Type::Null
                                        && ty.optional() == Some(expected)
                                        && ty != expected,
                                    "optional model fields require a non-null scalar assignment"
                                );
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
                    if access.contains(".get_mut(")
                        || access.contains(".as_mut(")
                        || access.contains(".borrow_mut(")
                    {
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
                    let expr =
                        boolean_expression(ty, &expr).context("else if requires a boolean")?;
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
                if let Some(inner) = collection
                    .strip_prefix('[')
                    .and_then(|v| v.strip_suffix(']'))
                {
                    let items = expression_list(inner)?;
                    ensure!(
                        !items.is_empty(),
                        "native literal loops require at least one item"
                    );
                    ensure!(
                        items.len() <= 1024,
                        "native literal loops support at most 1024 items"
                    );
                    *budget = budget
                        .checked_add(items.len())
                        .context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    if contains_action_call(steps) {
                        for name in std::iter::once(item_name).chain(index_name.iter()) {
                            ensure!(
                                !state.contains_key(name)
                                    && shape_type(name, state).is_none()
                                    && array_length(name, state).is_none()
                                    && !state.contains_key(&format!("@dynamic:{name}"))
                                    && !state.contains_key(&format!("@map:{name}")),
                                "calls cannot use a loop variable that shadows state"
                            );
                        }
                    }
                    result.push_str("loop {\n");
                    for (index, item) in items.iter().enumerate() {
                        let value: serde_json::Value = serde_json::from_str(item.trim())
                            .context("native literal loops require scalar JSON literals")?;
                        ensure!(
                            value.is_boolean() || value.is_number() || value.is_string(),
                            "native literal loops require non-null scalar literals"
                        );
                        let (ty, value) =
                            compile_expression(item.trim(), state, input, input_names)?;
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
                            steps,
                            &loop_state,
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner_bindings,
                            true,
                            budget,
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
                    let dynamic_root = dynamic_end
                        .and_then(|end| {
                            end.strip_suffix(".length").or_else(|| {
                                end.strip_prefix("len(").and_then(|v| v.strip_suffix(')'))
                            })
                        })
                        .filter(|root| state.contains_key(&format!("@dynamic:{root}")));
                    if let Some(root) = dynamic_root {
                        ensure!(!in_loop, "dynamic collection loops cannot be nested");
                        if state.keys().any(|key| key.starts_with("@recordarray:")) {
                            validate_record_array_lifetimes(steps, state, actions, bindings)?;
                        }
                        validate_dynamic_loop_transfer(steps, state, actions, Some(root))?;
                        *budget = budget.checked_add(1).context("loop expansion overflow")?;
                        ensure!(
                            *budget <= 4096,
                            "native loop expansion exceeds 4096 iterations"
                        );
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
                        let item_mut = if loop_local_written(steps, item_name) {
                            "mut "
                        } else {
                            ""
                        };
                        let collection = collection_access(root, state);
                        let end = if parts.len() > 1
                            && dynamic_end.is_some_and(|end| end.ends_with(".length"))
                        {
                            if state.contains_key(&format!("@recordarray:{root}")) {
                                let (parent, member) =
                                    root.split_once('.').expect("record array path");
                                format!("self.f_{parent}.as_ref().map(|record| record.f_{member}.borrow().len()).unwrap_or(0)")
                            } else if state.contains_key(&format!("@optionalarray:{root}")) {
                                format!("local_{root}.as_ref().map(|array| array.borrow().len()).unwrap_or(0)")
                            } else {
                                format!("{collection}.len()")
                            }
                        } else {
                            format!("{collection}.len()")
                        };
                        result.push_str(&format!(
                            "{{ let guppie_range_end = {end}; let mut {position} = 0_usize; while {position} < guppie_range_end {{\nlet {item_mut}local_{item_local} = {position} as f64;\n"
                        ));
                        if let Some(index) = index_local {
                            let index_mut = if index_name
                                .as_ref()
                                .is_some_and(|name| loop_local_written(steps, name))
                            {
                                "mut "
                            } else {
                                ""
                            };
                            result.push_str(&format!(
                                "let {index_mut}local_{index} = {position} as f64;\n"
                            ));
                        }
                        result.push_str(&body);
                        result.push_str(&format!("{position} += 1;\n}} }}\n"));
                        continue;
                    }
                    let constants = parts
                        .iter()
                        .map(|part| constant_loop_number(part, state))
                        .collect::<Result<Vec<_>>>();
                    if constants.is_err() {
                        ensure!(!in_loop, "dynamic range loops cannot be nested");
                        let expressions = parts
                            .iter()
                            .map(|part| {
                                let expression = substitute_loop_names(part, bindings);
                                let (ty, expression) =
                                    compile_expression(&expression, state, input, input_names)?;
                                ensure!(ty == Type::Number, "range bounds must be numbers");
                                Ok(expression)
                            })
                            .collect::<Result<Vec<_>>>()?;
                        let (start, end, step) = match expressions.as_slice() {
                            [end] => ("0.0_f64".to_owned(), end.clone(), "1.0_f64".to_owned()),
                            [start, end] => (start.clone(), end.clone(), "1.0_f64".to_owned()),
                            [start, end, step] => (start.clone(), end.clone(), step.clone()),
                            _ => unreachable!("range arity was validated"),
                        };
                        let mut inner = bindings.clone();
                        let mut loop_state = state.clone();
                        let mut item_local = format!("guppie_dynamic_range_item_{}", *budget);
                        while loop_state.contains_key(&item_local) {
                            item_local.push('_');
                        }
                        inner.insert(item_name.clone(), item_local.clone());
                        loop_state.insert(item_local.clone(), Type::Number);
                        loop_state.insert(format!("@local:{item_local}"), Type::Number);
                        let index_local = if let Some(name) = index_name {
                            let mut local = format!("guppie_dynamic_range_index_{}", *budget);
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
                        let item_mut = if loop_local_written(steps, item_name) {
                            "mut "
                        } else {
                            ""
                        };
                        let index_mut = index_name
                            .as_ref()
                            .is_some_and(|name| loop_local_written(steps, name));
                        result.push_str(&format!(
                            "{{ let start = {start}; let end = {end}; let step = {step}; if !start.is_finite() || !end.is_finite() || !step.is_finite() || step == 0.0 {{ return Err(String::from(\"invalid or excessive dynamic range\")); }} let count = ((end - start) / step).ceil().max(0.0); if count > 4096.0 {{ return Err(String::from(\"invalid or excessive dynamic range\")); }} let mut range_index = 0_usize; while range_index < count as usize {{ let {item_mut}local_{item_local} = start + range_index as f64 * step; \n"
                        ));
                        if let Some(index) = index_local {
                            result.push_str(&format!(
                                "let {}local_{index} = range_index as f64;\n",
                                if index_mut { "mut " } else { "" }
                            ));
                        }
                        result.push_str(&body);
                        result.push_str("range_index += 1; } }\n");
                        continue;
                    }
                    let constants = constants.expect("constant range bounds were validated");
                    let first = constants[0];
                    let start = if parts.len() == 1 { 0.0 } else { first };
                    let end = if parts.len() == 1 {
                        first
                    } else {
                        constants[1]
                    };
                    let step = constants.get(2).copied().unwrap_or(1.0);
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
                            initializers
                                .push_str(&format!("let mut local_{local} = {item_value}_f64;\n"));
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
                                initializers
                                    .push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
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
                ensure!(
                    identifier(&collection)
                        || state.contains_key(&format!("@recordarray:{collection}")),
                    "native for requires a state array"
                );
                if state.contains_key(&format!("@dynamic:{collection}"))
                    || state.contains_key(&format!("@sidelevelgeneric:{collection}"))
                {
                    if state.keys().any(|key| key.starts_with("@recordarray:")) {
                        validate_record_array_lifetimes(steps, state, actions, bindings)?;
                    }
                    if state.contains_key(&format!("@recordarray:{collection}")) {
                        let (parent, _) = collection.split_once('.').expect("record array path");
                        ensure!(
                            !may_replace_record(
                                steps,
                                parent,
                                actions,
                                &mut BTreeSet::new(),
                                &mut BTreeMap::new()
                            ),
                            "cannot replace record {parent} while iterating {collection}"
                        );
                    }
                    validate_dynamic_loop_transfer(steps, state, actions, Some(&collection))?;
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
                    let length = if state.contains_key(&format!("@recordarray:{collection}")) {
                        let (parent, member) =
                            collection.split_once('.').expect("record array path");
                        format!("self.f_{parent}.as_ref().map(|record| record.f_{member}.borrow().len()).unwrap_or(0)")
                    } else if state.contains_key(&format!("@optionalarray:{collection}")) {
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
                            result.push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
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
                        ensure!(
                            !alternatives.is_empty(),
                            "native match case requires a pattern"
                        );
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
                        &case.steps,
                        state,
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        bindings,
                        in_loop,
                        budget,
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
    pub checked: bool,
    pub state: BTreeMap<String, Type>,
    pub map_types: BTreeMap<String, Type>,
    pub fixed_arrays: BTreeMap<String, usize>,
    pub nullable_records: BTreeMap<String, BTreeMap<String, Type>>,
    pub record_fields: BTreeMap<String, BTreeSet<String>>,
    pub record_model_arrays: BTreeSet<String>,
    pub voxel_worlds: BTreeSet<String>,
    pub uses_side_levels: bool,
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
                        if value.starts_with('{') {
                            result.push(object_fields(value)?);
                        }
                    }
                }
                if include_assignments {
                    if let Some((target, "=", expression)) = assignment(statement.trim()) {
                        if target == root {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                            {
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
            ActionStep::ForLoop { steps, .. } => {
                find_collection_items(steps, root, include_assignments, result)?
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_items(&case.steps, root, include_assignments, result)?;
                }
            }
        }
    }
    Ok(())
}

fn find_scoped_collection_items(
    steps: &[ActionStep],
    root: &str,
    state: &BTreeMap<String, Type>,
    scope: &BTreeMap<String, Type>,
    result: &mut Vec<(BTreeMap<String, String>, BTreeMap<String, Type>)>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((name, value)) = push_arguments(statement.trim())? {
                    if name == root && value.starts_with('{') {
                        result.push((object_fields(value)?, scope.clone()));
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_scoped_collection_items(steps, root, state, scope, result)?;
                for branch in else_branches {
                    find_scoped_collection_items(&branch.steps, root, state, scope, result)?;
                }
                find_scoped_collection_items(else_steps, root, state, scope, result)?;
            }
            ActionStep::ForLoop {
                item_name,
                collection,
                steps,
                ..
            } => {
                let mut loop_scope = scope.clone();
                if state.contains_key(&format!("@dynamic:{collection}")) {
                    loop_scope.insert(format!("@localrecord:{item_name}"), Type::Bool);
                    for (key, ty) in state {
                        if let Some(field) = key.strip_prefix(&format!("{collection}[0].")) {
                            loop_scope.insert(format!("{item_name}.{field}"), *ty);
                        }
                    }
                }
                find_scoped_collection_items(steps, root, state, &loop_scope, result)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_scoped_collection_items(&case.steps, root, state, scope, result)?;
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
                    let source = collection_element(argument)
                        .map(|(source, _)| source)
                        .or_else(|| {
                            loop_element
                                .and_then(|(name, source)| (argument == name).then_some(source))
                        });
                    if let Some(source) = source {
                        if candidates.contains(target) && candidates.contains(source) {
                            links.insert((target.to_owned(), source.to_owned()));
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
                find_shared_collection_links(steps, candidates, links, loop_element)?;
                for branch in else_branches {
                    find_shared_collection_links(&branch.steps, candidates, links, loop_element)?;
                }
                find_shared_collection_links(else_steps, candidates, links, loop_element)?;
            }
            ActionStep::ForLoop {
                item_name,
                collection,
                steps,
                ..
            } => {
                let source = collection.trim();
                let element = candidates
                    .contains(source)
                    .then_some((item_name.as_str(), source));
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
                if let Some(declaration) = raw
                    .trim()
                    .strip_prefix("local ")
                    .or_else(|| raw.trim().strip_prefix("let "))
                {
                    if let Some((name, "=", "[]")) = assignment(declaration) {
                        names.insert(name.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_collection_names(steps, names);
                for branch in else_branches {
                    find_local_collection_names(&branch.steps, names);
                }
                find_local_collection_names(else_steps, names);
            }
            ActionStep::ForLoop { steps, .. } => find_local_collection_names(steps, names),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_collection_names(&case.steps, names);
                }
            }
        }
    }
}

fn find_local_array_aliases(steps: &[ActionStep], names: &mut BTreeSet<String>) {
    fn collect_aliases(
        steps: &[ActionStep],
        aliases_by_source: &mut BTreeMap<String, Vec<String>>,
    ) {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    if let Some(declaration) = raw
                        .trim()
                        .strip_prefix("local ")
                        .or_else(|| raw.trim().strip_prefix("let "))
                    {
                        if let Some((name, "=", source)) = assignment(declaration) {
                            if state_identifier(name) {
                                aliases_by_source
                                    .entry(source.to_owned())
                                    .or_default()
                                    .push(name.to_owned());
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
                    collect_aliases(steps, aliases_by_source);
                    for branch in else_branches {
                        collect_aliases(&branch.steps, aliases_by_source);
                    }
                    collect_aliases(else_steps, aliases_by_source);
                }
                ActionStep::ForLoop { steps, .. } => collect_aliases(steps, aliases_by_source),
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        collect_aliases(&case.steps, aliases_by_source);
                    }
                }
            }
        }
    }

    let mut aliases_by_source = BTreeMap::new();
    collect_aliases(steps, &mut aliases_by_source);
    let mut pending = names.iter().cloned().collect::<Vec<_>>();
    while let Some(source) = pending.pop() {
        if let Some(aliases) = aliases_by_source.get(&source) {
            for alias in aliases {
                if names.insert(alias.clone()) {
                    pending.push(alias.clone());
                }
            }
        }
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
                    result
                        .entry((*origin).clone())
                        .or_default()
                        .insert(target.clone());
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
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        locals.remove(name);
                        if expression.starts_with('{') {
                            locals.insert(name.to_owned());
                        }
                    }
                } else if let Some((target, argument)) = push_arguments(statement)? {
                    if models.contains(target) && locals.contains(argument) {
                        links
                            .entry(argument.to_owned())
                            .or_default()
                            .insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_model_record_links(steps, models, &locals, links)?;
                for branch in else_branches {
                    find_local_model_record_links(&branch.steps, models, &locals, links)?;
                }
                find_local_model_record_links(else_steps, models, &locals, links)?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                steps,
                ..
            } => {
                let mut scoped = locals.clone();
                scoped.remove(item_name);
                if let Some(index) = index_name {
                    scoped.remove(index);
                }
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
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        aliases.remove(name);
                        if let Some(index) = expression
                            .strip_prefix(root)
                            .and_then(|s| s.strip_prefix('['))
                            .and_then(|s| s.strip_suffix(']'))
                        {
                            if !index.is_empty() {
                                aliases.insert(name.to_owned());
                            }
                        }
                    }
                    continue;
                }
                if let Some((target, "=", expression)) = assignment(statement) {
                    let member = target
                        .strip_prefix(root)
                        .and_then(|s| s.strip_prefix('['))
                        .and_then(|s| s.split_once("].").map(|(_, member)| member))
                        .or_else(|| {
                            target.split_once('.').and_then(|(alias, member)| {
                                aliases.contains(alias).then_some(member)
                            })
                        });
                    if let Some(member) = member.filter(|member| identifier(member)) {
                        writes
                            .entry(member.to_owned())
                            .or_default()
                            .push(expression.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_collection_writes(steps, root, &aliases, writes);
                for branch in else_branches {
                    find_local_collection_writes(&branch.steps, root, &aliases, writes);
                }
                find_local_collection_writes(else_steps, root, &aliases, writes);
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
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

fn find_collection_loop_aliases(steps: &[ActionStep], root: &str, aliases: &mut BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::ForLoop {
                item_name,
                collection,
                steps,
                ..
            } => {
                if collection.trim() == root {
                    aliases.insert(item_name.clone());
                }
                find_collection_loop_aliases(steps, root, aliases);
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_collection_loop_aliases(steps, root, aliases);
                for branch in else_branches {
                    find_collection_loop_aliases(&branch.steps, root, aliases);
                }
                find_collection_loop_aliases(else_steps, root, aliases);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_loop_aliases(&case.steps, root, aliases);
                }
            }
            ActionStep::Statement(_) => {}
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

fn collect_names(
    source: &str,
    locals: &BTreeSet<String>,
    references: &mut BTreeSet<String>,
) -> Result<()> {
    let characters = source.chars().collect::<Vec<_>>();
    let mut index = 0;
    let mut quoted = false;
    let mut escaped = false;
    while index < characters.len() {
        let character = characters[index];
        if !escaped && character == '"' {
            quoted = !quoted;
        } else if !quoted && character == '#' {
            break;
        } else if !quoted && (character.is_ascii_alphabetic() || character == '_') {
            let start = index;
            index += 1;
            while index < characters.len()
                && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
            {
                index += 1;
            }
            let name = characters[start..index].iter().collect::<String>();
            if !locals.contains(&name) {
                references.insert(name);
            }
            continue;
        }
        if !escaped && character == '\\' {
            escaped = true;
        } else {
            escaped = false;
        }
        index += 1;
    }
    Ok(())
}

fn collect_action_names(
    steps: &[ActionStep],
    locals: &mut BTreeSet<String>,
    references: &mut BTreeSet<String>,
    assignments: &mut BTreeMap<String, Vec<String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                let declaration = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "));
                if let Some(declaration) = declaration {
                    if let Some((name, _, expression)) = assignment(declaration) {
                        collect_names(expression, locals, references)?;
                        locals.insert(name.to_owned());
                    }
                } else if let Some((name, _, expression)) = assignment(statement) {
                    collect_names(expression, locals, references)?;
                    if identifier(name) && !locals.contains(name) {
                        assignments
                            .entry(name.to_owned())
                            .or_default()
                            .push(expression.to_owned());
                    }
                } else {
                    collect_names(statement, locals, references)?;
                }
            }
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                collect_names(condition, locals, references)?;
                let mut branch_locals = locals.clone();
                collect_action_names(steps, &mut branch_locals, references, assignments)?;
                for branch in else_branches {
                    collect_names(&branch.condition, locals, references)?;
                    let mut branch_locals = locals.clone();
                    collect_action_names(
                        &branch.steps,
                        &mut branch_locals,
                        references,
                        assignments,
                    )?;
                }
                let mut branch_locals = locals.clone();
                collect_action_names(
                    else_steps,
                    &mut branch_locals,
                    references,
                    assignments,
                )?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                collect_names(collection, locals, references)?;
                let mut loop_locals = locals.clone();
                loop_locals.insert(item_name.clone());
                if let Some(index_name) = index_name {
                    loop_locals.insert(index_name.clone());
                }
                collect_action_names(steps, &mut loop_locals, references, assignments)?;
            }
            ActionStep::Match { expression, cases } => {
                collect_names(expression, locals, references)?;
                for case in cases {
                    let mut case_locals = locals.clone();
                    collect_action_names(
                        &case.steps,
                        &mut case_locals,
                        references,
                        assignments,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn infer_scalar_expression_type(source: &str) -> Option<Type> {
    if let Ok(Some((_, yes, no))) = record_conditional(source) {
        let yes = infer_scalar_expression_type(yes)?;
        let no = infer_scalar_expression_type(no)?;
        return (yes == no).then_some(yes);
    }
    let tokens = tokenize(source).ok()?;
    if tokens
        .iter()
        .any(|token| matches!(token, Token::String(_)))
    {
        return Some(Type::String);
    }
    if tokens.iter().any(|token| {
        matches!(
            token,
            Token::Symbol(symbol)
                if matches!(symbol.as_str(), "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "!")
        )
    }) {
        return Some(Type::Bool);
    }
    if matches!(tokens.as_slice(), [Token::Name(name)] if name == "true" || name == "false") {
        return Some(Type::Bool);
    }
    if tokens.iter().any(|token| {
        matches!(token, Token::Number(_))
            || matches!(token, Token::Symbol(symbol) if matches!(symbol.as_str(), "+" | "-" | "*" | "/" | "%"))
    }) {
        return Some(Type::Number);
    }
    None
}

fn infer_implicit_scalar_state(
    logic: &LogicDefinition,
    state: &mut BTreeMap<String, Type>,
    root_types: &mut BTreeMap<String, String>,
    initial: &mut BTreeMap<String, String>,
) -> Result<()> {
    let action_names = logic.actions.keys().cloned().collect::<BTreeSet<_>>();
    let parameter_names = logic
        .actions
        .values()
        .flat_map(|action| action.params.iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut assignments = BTreeMap::<String, Vec<String>>::new();
    let mut assignments_by_action = BTreeMap::<String, BTreeSet<String>>::new();
    let mut references_by_action = BTreeMap::<String, BTreeSet<String>>::new();
    for (action_name, action) in &logic.actions {
        let mut references = BTreeSet::new();
        let mut action_assignments = BTreeMap::new();
        let mut locals = action.params.iter().cloned().collect::<BTreeSet<_>>();
        collect_action_names(
            &action.steps,
            &mut locals,
            &mut references,
            &mut action_assignments,
        )?;
        references.retain(|name| !action_names.contains(name));
        references_by_action.insert(action_name.clone(), references);
        assignments_by_action.insert(
            action_name.clone(),
            action_assignments.keys().cloned().collect(),
        );
        for (name, expressions) in action_assignments {
            assignments.entry(name).or_default().extend(expressions);
        }
    }
    let candidates = assignments
        .keys()
        .filter(|name| {
            !state.contains_key(*name)
                && !logic.state.contains_key(*name)
                && !parameter_names.contains(*name)
                && references_by_action.iter().any(|(action, references)| {
                    references.contains(*name)
                        && !assignments_by_action
                            .get(action)
                            .is_some_and(|assigned| assigned.contains(*name))
                })
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    loop {
        let mut changed = false;
        for name in &candidates {
            if state.contains_key(name) {
                continue;
            }
            let Some(expressions) = assignments.get(name) else {
                continue;
            };
            let types = expressions
                .iter()
                .filter_map(|expression| {
                    compile_expression(expression, state, false, &mut BTreeSet::new())
                        .ok()
                        .map(|(ty, _)| ty)
                        .or_else(|| infer_scalar_expression_type(expression))
                })
                .filter(|ty| matches!(ty, Type::Bool | Type::Number | Type::String))
                .collect::<BTreeSet<_>>();
            if types.len() != 1 {
                continue;
            }
            let ty = *types.first().expect("one inferred implicit state type");
            ensure!(
                state.len() < 4096,
                "native state exceeds 4096 scalar values"
            );
            state.insert(name.clone(), ty);
            root_types.insert(name.clone(), ty.rust_type().to_owned());
            initial.insert(
                name.clone(),
                match ty {
                    Type::Bool => "false",
                    Type::Number => "0.0_f64",
                    Type::String => "String::new()",
                    _ => unreachable!("only scalar state types are inferred"),
                }
                .to_owned(),
            );
            changed = true;
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

fn find_side_level_locals(steps: &[ActionStep], result: &mut BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                let statement = statement.trim();
                let statement = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                    .unwrap_or(statement);
                if let Some((target, "=", expression)) = assignment(statement) {
                    if state_identifier(target)
                        && expression.trim_start().starts_with("side_level(")
                    {
                        result.insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_side_level_locals(steps, result);
                for branch in else_branches {
                    find_side_level_locals(&branch.steps, result);
                }
                find_side_level_locals(else_steps, result);
            }
            ActionStep::ForLoop { steps, .. } => find_side_level_locals(steps, result),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_side_level_locals(&case.steps, result);
                }
            }
        }
    }
}

fn find_side_level_collection_assignments(
    steps: &[ActionStep],
    locals: &BTreeSet<String>,
    target: &str,
    result: &mut Vec<String>,
) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((assigned, "=", expression)) = assignment(statement.trim()) {
                    if assigned == target {
                        if let Some((root, member)) = expression.trim().split_once('.') {
                            if locals.contains(root)
                                && matches!(
                                    member,
                                    "scenery"
                                        | "entities"
                                        | "barriers"
                                        | "hazards"
                                        | "ladders"
                                        | "boss_doors"
                                        | "checkpoints"
                                        | "pickups"
                                )
                            {
                                result.push(member.to_owned());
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
                find_side_level_collection_assignments(steps, locals, target, result);
                for branch in else_branches {
                    find_side_level_collection_assignments(&branch.steps, locals, target, result);
                }
                find_side_level_collection_assignments(else_steps, locals, target, result);
            }
            ActionStep::ForLoop { steps, .. } => {
                find_side_level_collection_assignments(steps, locals, target, result)
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_side_level_collection_assignments(&case.steps, locals, target, result);
                }
            }
        }
    }
}

fn side_level_collection_schema(property: &str) -> Option<BTreeMap<String, Type>> {
    let fields: &[(&str, Type)] = match property {
        "barriers" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("y_start", Type::Number),
            ("y_span", Type::Number),
            ("kind", Type::String),
            ("voxel", Type::Number),
            ("open", Type::Bool),
            ("model", Type::String),
            ("tag", Type::String),
        ],
        "hazards" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("kind", Type::String),
            ("frozen", Type::Bool),
            ("model", Type::String),
        ],
        "ladders" => &[
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
        ],
        "boss_doors" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("y_start", Type::Number),
            ("y_span", Type::Number),
            ("voxel", Type::Number),
        ],
        "entities" => &[
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
            ("home_x", Type::Number),
            ("home_z", Type::Number),
            ("kind", Type::String),
            ("model", Type::String),
            ("hp", Type::Number),
            ("max_hp", Type::Number),
            ("dir", Type::Number),
            ("cd", Type::Number),
            ("alive", Type::Bool),
            ("visible", Type::Bool),
        ],
        _ => return None,
    };
    Some(
        fields
            .iter()
            .map(|(name, ty)| ((*name).to_owned(), *ty))
            .collect(),
    )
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
        let suffix = path
            .strip_prefix(current)
            .unwrap_or_default()
            .trim_start_matches('.');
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
        let schema = fields
            .iter()
            .map(|(member, expression)| {
                Ok((
                    member.clone(),
                    infer_structured_expression(expression, state, 0)
                        .with_context(|| format!("field {path}.{member}"))?,
                ))
            })
            .collect::<Result<serde_json::Map<_, _>>>();
        match schema {
            Ok(schema) => {
                ensure!(
                    !schema.is_empty(),
                    "nullable record {path} must not be empty"
                );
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
        ensure!(
            items.len() <= 1024,
            "native state arrays support at most 1024 elements"
        );
        return Ok(serde_json::Value::Array(
            items
                .iter()
                .map(|item| infer_structured_expression(item, state, depth + 1))
                .collect::<Result<_>>()?,
        ));
    }
    let (ty, _) = compile_expression(source, state, false, &mut BTreeSet::new())?;
    match ty {
        Type::Bool => Ok(serde_json::json!(false)),
        Type::Number => Ok(serde_json::json!(0)),
        Type::String => Ok(serde_json::json!("")),
        _ => bail!("record fields require inferable non-null scalar or structured values"),
    }
}

fn expand_scene_record_schema(
    path: &str,
    initial: serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
    state: &BTreeMap<String, Type>,
) -> Result<serde_json::Value> {
    let mut fields = initial
        .as_object()
        .cloned()
        .context("scene record initial value must be an object")?;
    for action in actions.values() {
        let mut assignments = Vec::new();
        find_state_assignments(&action.steps, path, &mut assignments);
        for expression in assignments {
            let mut records = Vec::new();
            record_literals(&expression, &mut records, 0)?;
            for record in records {
                for (member, value) in record {
                    if !fields.contains_key(&member) {
                        let inferred = infer_structured_expression(&value, state, 0)
                            .with_context(|| format!("cannot infer scene field {path}.{member}"))?;
                        fields.insert(member, inferred);
                    }
                }
            }
        }
    }
    Ok(serde_json::Value::Object(fields))
}

fn has_model_record_literal(
    path: &str,
    initial: &serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
) -> Result<bool> {
    if initial
        .as_object()
        .is_some_and(|fields| fields.contains_key("model"))
    {
        return Ok(true);
    }
    for action in actions.values() {
        let mut assignments = Vec::new();
        find_state_assignments(&action.steps, path, &mut assignments);
        for expression in assignments {
            let mut records = Vec::new();
            record_literals(&expression, &mut records, 0)?;
            if records.iter().any(|fields| fields.contains_key("model")) {
                return Ok(true);
            }
        }
    }
    Ok(false)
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
            let (name, _) =
                compile_structured(&schema, path, depth, state, definitions, next_type, actions)?;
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
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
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
        let value_type = match object
            .values()
            .next()
            .context("native maps must not be empty")?
        {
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
            format!("std::collections::BTreeMap::from([{}])", entries.join(", ")),
        ));
    }
    let name = format!("GuppieStateRecord{}", *next_type);
    *next_type += 1;
    state.insert(format!("@shape:{path}:{name}"), Type::Bool);
    let mut fields = String::new();
    let mut values = String::new();
    for (key, item) in object {
        ensure!(identifier(key), "invalid native state property {key}");
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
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
    state_entries.sort_by_key(|(name, value)| (value.trim_start().starts_with(['{', '[']), *name));
    let mut implicit_state_inferred = false;
    for (name, value) in state_entries {
        ensure!(state_identifier(name), "invalid state name {name}");
        if !implicit_state_inferred && value.trim_start().starts_with(['{', '[']) {
            infer_implicit_scalar_state(&logic, &mut state, &mut root_types, &mut initial)?;
            implicit_state_inferred = true;
        }
        if value.trim() == "null" {
            pending_nullable.push(name.clone());
            continue;
        }
        if value.trim_start().starts_with(['{', '[']) {
            let mut parsed: serde_json::Value = serde_json::from_str(value)
                .with_context(|| format!("initial state {name} must be a JSON literal"))?;
            if parsed.is_object()
                && has_model_record_literal(name, &parsed, &logic.actions)?
            {
                parsed = expand_scene_record_schema(name, parsed, &logic.actions, &state)?;
                state.insert(format!("@openrecord:{name}"), Type::Bool);
            }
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
                        ("base", Type::Number),
                        ("kind", Type::String),
                        ("active", Type::Bool),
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
    if !implicit_state_inferred {
        infer_implicit_scalar_state(&logic, &mut state, &mut root_types, &mut initial)?;
    }
    let candidates_for_inference = pending_collections
        .iter()
        .cloned()
        .chain(dynamic_collections.iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut inference_links = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        inference_links.insert(
            action_name.clone(),
            local_model_collection_links(
                &action.steps,
                &candidates_for_inference,
                &dynamic_collections,
            )?,
        );
    }
    let mut record_array_origins: BTreeMap<String, BTreeSet<(String, String, String)>> =
        BTreeMap::new();
    let mut voxel_worlds = BTreeSet::new();
    let mut side_level_locals = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        let mut locals = BTreeSet::new();
        find_side_level_locals(&action.steps, &mut locals);
        if !locals.is_empty() {
            side_level_locals.insert(action_name.clone(), locals);
        }
    }
    let has_side_levels = !side_level_locals.is_empty();
    let side_maps_json = if has_side_levels {
        native_sidemaps::compile(doc)?;
        Some(serde_json::to_string(&native_sidemaps::compile_values(
            doc,
        )?)?)
    } else {
        None
    };
    if has_side_levels {
        state.insert("@sidelevel".to_owned(), Type::Bool);
    }
    loop {
        let mut changed = false;
        for name in &pending_nullable {
            let mut assignments = Vec::new();
            for (action_name, action) in &logic.actions {
                let mut action_assignments = Vec::new();
                find_state_assignments(&action.steps, name, &mut action_assignments);
                if let Some(locals) = side_level_locals.get(action_name) {
                    if action_assignments.iter().any(|value| {
                        value.trim().split_once('.').is_some_and(|(root, member)| {
                            locals.contains(root) && member == "world"
                        })
                    }) {
                        if voxel_worlds.insert(name.clone()) {
                            changed = true;
                        }
                    }
                }
                assignments.extend(action_assignments);
            }
            if assignments.iter().any(|value| {
                let value = value.trim();
                value.starts_with("voxel_world(") || voxel_worlds.contains(value)
            }) && voxel_worlds.insert(name.clone())
            {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for name in pending_nullable {
        if voxel_worlds.contains(&name) {
            state.insert(name.clone(), Type::OptionalVoxelWorld);
            root_types.insert(
                name.clone(),
                Type::OptionalVoxelWorld.rust_type().to_owned(),
            );
            initial.insert(name.clone(), "None".to_owned());
            structured.insert(name, serde_json::Value::Null);
            continue;
        }
        let mut assignments = Vec::new();
        let mut action_names = logic.actions.keys().cloned().collect::<Vec<_>>();
        action_names.sort();
        for action_name in &action_names {
            let action = &logic.actions[action_name];
            let mut scope = state.clone();
            for step in &action.steps {
                if let ActionStep::Statement(statement) = step {
                    if let Some(declaration) = statement
                        .trim()
                        .strip_prefix("local ")
                        .or_else(|| statement.trim().strip_prefix("let "))
                    {
                        if let Some((local, "=", expression)) = assignment(declaration) {
                            if state_identifier(local) && !scope.contains_key(local) {
                                if expression == "[]" {
                                    if let Some(target) = inference_links[action_name]
                                        .get(local)
                                        .and_then(|targets| targets.first())
                                    {
                                        scope.insert(
                                            format!("@inferarray:{local}:{target}"),
                                            Type::Bool,
                                        );
                                    }
                                } else {
                                    let target = scope.keys().find_map(|key| {
                                        key.strip_prefix(&format!("@inferarray:{expression}:"))
                                            .map(str::to_owned)
                                    });
                                    if let Some(target) = target {
                                        scope.insert(
                                            format!("@inferarray:{local}:{target}"),
                                            Type::Bool,
                                        );
                                    }
                                }
                                if let Ok((ty @ (Type::Bool | Type::Number | Type::String), _)) =
                                    compile_expression(
                                        expression,
                                        &scope,
                                        !action.params.is_empty(),
                                        &mut BTreeSet::new(),
                                    )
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
                assignments.extend(
                    expressions
                        .into_iter()
                        .map(|expression| (expression, scope.clone(), action_name.clone())),
                );
            }
        }
        let mut literals = Vec::new();
        for (expression, scope, action_name) in &assignments {
            let mut records = Vec::new();
            record_literals(expression, &mut records, 0)?;
            literals.extend(
                records
                    .into_iter()
                    .map(|record| (record, scope, action_name)),
            );
        }
        if !literals.is_empty() {
            let mut schema = None;
            let mut first_error = None;
            for (literal, scope, _) in &literals {
                let inferred = literal
                    .iter()
                    .map(|(member, expression)| {
                        if scope.keys().any(|key| {
                            key.starts_with(&format!("@inferarray:{}:", expression.trim()))
                        }) {
                            Ok((member.clone(), serde_json::Value::Array(Vec::new())))
                        } else {
                            Ok((
                                member.clone(),
                                infer_structured_expression(expression, scope, 0)
                                    .with_context(|| format!("field {name}.{member}"))?,
                            ))
                        }
                    })
                    .collect::<Result<serde_json::Map<_, _>>>();
                match inferred {
                    Ok(inferred) => {
                        for (member, expression) in literal {
                            if scope.keys().any(|key| {
                                key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                                    .is_some()
                            }) {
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
                        if let Some(target) = scope.keys().find_map(|key| {
                            key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                        }) {
                            record_array_origins.entry(path).or_default().insert((
                                (*action_name).clone(),
                                expression.trim().to_owned(),
                                target.to_owned(),
                            ));
                        }
                    }
                }
            }
            ensure!(
                !schema.is_empty(),
                "nullable record {name} must not be empty"
            );
            let (type_name, _) = compile_structured(
                &serde_json::Value::Object(schema),
                &name,
                0,
                &mut state,
                &mut definitions,
                &mut next_type,
                &logic.actions,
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
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(name.clone(), ty);
        root_types.insert(name.clone(), ty.rust_type().to_owned());
        initial.insert(name, "None".to_owned());
    }
    let generic_candidates = pending_collections.iter().cloned().collect::<BTreeSet<_>>();
    let candidates = generic_candidates
        .union(&dynamic_collections)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut links = BTreeSet::new();
    let mut local_model_links: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    let mut local_model_records: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    for (action_name, action) in &logic.actions {
        find_shared_collection_links(&action.steps, &candidates, &mut links, None)?;
        let mut records = BTreeMap::new();
        find_local_model_record_links(
            &action.steps,
            &dynamic_collections,
            &BTreeSet::new(),
            &mut records,
        )?;
        if !records.is_empty() {
            local_model_records.insert(action_name.clone(), records);
        }
        let locals =
            local_model_collection_links(&action.steps, &candidates, &dynamic_collections)?;
        if !locals.is_empty() {
            local_model_links.insert(action_name.clone(), locals);
        }
    }
    for locals in local_model_links
        .values()
        .chain(local_model_records.values())
    {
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
        ensure!(
            generic_candidates.contains(left) == generic_candidates.contains(right),
            "sharing between generic and 3D model collections is not supported"
        );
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
        if !changed {
            break;
        }
    }
    let shared_collections = groups.keys().cloned().collect::<BTreeSet<_>>();
    for (path, origins) in &record_array_origins {
        let (_, _, target) = origins
            .first()
            .context("record model array requires an origin")?;
        let group = groups
            .get(target)
            .context("record model array requires a shared scene collection")?;
        ensure!(
            origins
                .iter()
                .all(|(_, _, target)| groups.get(target) == Some(group)),
            "record model array {path} requires compatible scene collections"
        );
        state.insert(
            format!("@recordarraygroup:{path}:@model:{group}"),
            Type::Bool,
        );
        state.insert(format!("@shared:{path}:@model:{group}"), Type::Bool);
        state.insert(format!("@dynamic:{path}"), Type::Bool);
        state.insert(format!("@localmodel:{path}"), Type::Bool);
        state.insert(format!("@sharedarray:{path}"), Type::Bool);
        state.insert(format!("{path}.length"), Type::Number);
        for (field, ty) in [
            ("x", Type::Number),
            ("y", Type::Number),
            ("model", Type::String),
            ("z", Type::OptionalNumber),
            ("angle", Type::OptionalNumber),
            ("pitch", Type::OptionalNumber),
            ("scale", Type::OptionalNumber),
            ("visible", Type::OptionalBool),
        ] {
            state.insert(format!("{path}[0].{field}"), ty);
        }
    }
    for (name, group) in &groups {
        let group = if dynamic_collections.contains(name) {
            root_types.insert(
                name.clone(),
                "Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>".to_owned(),
            );
            format!("@model:{group}")
        } else {
            group.clone()
        };
        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
    }
    let mut pending_collections = pending_collections;
    pending_collections.sort_by_key(|name| {
        let is_side_level_result = logic.actions.iter().any(|(action_name, action)| {
            side_level_locals.get(action_name).is_some_and(|locals| {
                let mut properties = Vec::new();
                find_side_level_collection_assignments(
                    &action.steps,
                    locals,
                    name,
                    &mut properties,
                );
                !properties.is_empty()
            })
        });
        (!is_side_level_result, name.clone())
    });
    let mut side_level_generic_collections = BTreeSet::new();
    for name in pending_collections {
        let mut pushes = Vec::new();
        let mut action_names = logic.actions.keys().cloned().collect::<Vec<_>>();
        action_names.sort();
        for action_name in &action_names {
            for source in &generic_candidates {
                if source == &name
                    || groups
                        .get(&name)
                        .is_some_and(|group| groups.get(source) == Some(group))
                {
                    find_collection_items(
                        &logic.actions[action_name].steps,
                        source,
                        true,
                        &mut pushes,
                    )?;
                }
            }
        }
        let schema = if pushes.is_empty() {
            let mut found_properties = Vec::new();
            for (action_name, action) in &logic.actions {
                if let Some(locals) = side_level_locals.get(action_name) {
                    find_side_level_collection_assignments(
                        &action.steps,
                        locals,
                        &name,
                        &mut found_properties,
                    );
                }
            }
            let properties: BTreeSet<_> = found_properties.into_iter().collect();
            ensure!(
                properties.len() == 1,
                "dynamic collection {name} requires an object push or one supported side_level collection assignment"
            );
            let property = properties.first().expect("one SideLevel collection");
            side_level_generic_collections.insert(name.clone());
            state.insert(format!("@sidelevelgeneric:{name}"), Type::Bool);
            side_level_collection_schema(property).with_context(|| {
                format!("native side_level does not provide typed records for collection {name}")
            })?
        } else {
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
            if schema.is_none() && !pushes.is_empty() {
                let expected_fields = pushes[0].keys().cloned().collect::<BTreeSet<_>>();
                if pushes.iter().all(|fields| {
                    fields.keys().cloned().collect::<BTreeSet<_>>() == expected_fields
                }) {
                    let mut field_values = BTreeMap::<String, Vec<String>>::new();
                    for fields in &pushes {
                        for (field, expression) in fields {
                            field_values
                                .entry(field.clone())
                                .or_default()
                                .push(expression.clone());
                        }
                    }
                    let inferred = field_values
                        .iter()
                        .map(|(field, expressions)| {
                            infer_collection_field_type(expressions, &state)
                                .map(|ty| (field.clone(), ty))
                        })
                        .collect::<Result<BTreeMap<_, _>>>();
                    if let Ok(inferred) = inferred {
                        schema = Some(inferred);
                    }
                }
            }
            if schema.is_none() {
                let mut scoped_pushes = Vec::new();
                for action_name in &action_names {
                    for source in &generic_candidates {
                        if source == &name
                            || groups
                                .get(&name)
                                .is_some_and(|group| groups.get(source) == Some(group))
                        {
                            find_scoped_collection_items(
                                &logic.actions[action_name].steps,
                                source,
                                &state,
                                &BTreeMap::new(),
                                &mut scoped_pushes,
                            )?;
                        }
                    }
                }
                for (fields, scope) in &scoped_pushes {
                    let inferred = fields
                        .iter()
                        .map(|(field, expression)| {
                            compile_expression(expression, scope, false, &mut BTreeSet::new())
                                .map(|(ty, _)| (field.clone(), ty))
                        })
                        .collect::<Result<BTreeMap<_, _>>>();
                    if let Ok(inferred) = inferred {
                        schema = Some(inferred);
                        break;
                    }
                }
            }
            schema.with_context(|| {
                format!(
                    "cannot infer fields for {name}; use a push with scalar state or literal values"
                )
            })?
        };
        ensure!(
            !schema.is_empty(),
            "dynamic collection objects must not be empty"
        );
        if schema.values().any(|ty| *ty == Type::StringArray2)
            && !definitions.contains("struct GuppieStringArray2")
        {
            definitions.push_str(
                "#[derive(Clone)]\npub struct GuppieStringArray2 { pub f_0: String, pub f_1: String }\n",
            );
        }
        let type_name = format!("GuppieDynamic_{name}");
        let mut type_fields = String::new();
        for (field, ty) in &schema {
            ensure!(
                state.len() < 4096,
                "native state exceeds 4096 scalar values"
            );
            state.insert(format!("{name}[0].{field}"), *ty);
            if *ty == Type::StringArray2 {
                let path = format!("{name}[0].{field}");
                state.insert(format!("@fixed:{path}:2"), Type::Bool);
                state.insert(format!("{path}[0]"), Type::String);
                state.insert(format!("{path}[1]"), Type::String);
            }
            let rust_type = ty.rust_type();
            type_fields.push_str(&format!("pub f_{field}: {rust_type},\n"));
        }
        let derive = if side_level_generic_collections.contains(&name) {
            "#[derive(serde::Deserialize)]\n"
        } else {
            ""
        };
        definitions.push_str(&format!(
            "#[allow(non_camel_case_types)]\n{derive}pub struct {type_name} {{\n{type_fields}}}\n"
        ));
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
    let entity_collections = dynamic_collections
        .iter()
        .filter(|target| {
            logic.actions.iter().any(|(action_name, action)| {
                side_level_locals.get(action_name).is_some_and(|locals| {
                    let mut properties = Vec::new();
                    find_side_level_collection_assignments(
                        &action.steps,
                        locals,
                        target,
                        &mut properties,
                    );
                    properties.iter().any(|property| property == "entities")
                })
            })
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    for target in &entity_collections {
        for (field, ty) in side_level_collection_schema("entities")
            .expect("entity collections have a fixed SideLevel schema")
        {
            let path = format!("{target}[0].{field}");
            if !model_builtin_field(&field) {
                state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
            }
            if let Some(existing) = state.get(&path) {
                ensure!(
                    *existing == ty,
                    "incompatible SideLevel entity field {path}"
                );
            } else {
                state.insert(path, ty);
            }
        }
    }
    let model_collections = entity_collections
        .iter()
        .filter(|target| !state.contains_key(&format!("@generic:{target}")))
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut model_field_writes = Vec::new();
    for target in &model_collections {
        for action in logic.actions.values() {
            let mut writes = BTreeMap::new();
            find_local_collection_writes(&action.steps, target, &BTreeSet::new(), &mut writes);
            let mut aliases = BTreeSet::new();
            find_collection_loop_aliases(&action.steps, target, &mut aliases);
            let bindings = aliases
                .into_iter()
                .map(|alias| (alias, format!("{target}[0]")))
                .collect::<BTreeMap<_, _>>();
            for (field, expressions) in writes {
                if model_builtin_field(&field)
                    || state.contains_key(&format!("{target}[0].{field}"))
                {
                    continue;
                }
                for expression in expressions {
                    model_field_writes.push((
                        target.clone(),
                        field.clone(),
                        expression,
                        bindings.clone(),
                    ));
                }
            }
            let mut assignments = Vec::new();
            find_state_assignments(&action.steps, target, &mut assignments);
            for assignment in assignments {
                let Some(inner) = assignment
                    .trim()
                    .strip_prefix('[')
                    .and_then(|value| value.strip_suffix(']'))
                else {
                    continue;
                };
                for item in expression_list(inner)? {
                    if let Ok(fields) = object_fields(item) {
                        for (field, expression) in fields {
                            if !model_builtin_field(&field)
                                && !state.contains_key(&format!("{target}[0].{field}"))
                            {
                                model_field_writes.push((
                                    target.clone(),
                                    field,
                                    expression,
                                    BTreeMap::new(),
                                ));
                            }
                        }
                    }
                }
            }
            let mut pushed_items = Vec::new();
            find_collection_items(&action.steps, target, true, &mut pushed_items)?;
            for fields in pushed_items {
                for (field, expression) in fields {
                    if !model_builtin_field(&field)
                        && !state.contains_key(&format!("{target}[0].{field}"))
                    {
                        model_field_writes.push((
                            target.clone(),
                            field,
                            expression,
                            BTreeMap::new(),
                        ));
                    }
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for (target, field, expression, bindings) in &model_field_writes {
            let path = format!("{target}[0].{field}");
            if state.contains_key(&path) {
                continue;
            }
            let expression = substitute_loop_names(expression, bindings);
            let Ok((ty, _)) = compile_expression(&expression, &state, false, &mut BTreeSet::new())
            else {
                continue;
            };
            if matches!(ty, Type::Bool | Type::Number | Type::String) {
                state.insert(path, ty);
                state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
                changed = true;
            }
        }
        if !changed {
            break;
        }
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
        || !voxel_worlds.is_empty()
        || has_side_levels
        || state
            .keys()
            .any(|path| path.starts_with("@map:") || path.starts_with("@record:"))
        || logic
            .actions
            .values()
            .any(|action| {
                has_local_collections(&action.steps) || has_runtime_range(&action.steps, &state)
            });
    if checked {
        state.insert("@checked".to_owned(), Type::Bool);
    }
    if !voxel_worlds.is_empty() {
        state.insert("@voxel".to_owned(), Type::Bool);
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
            action.params.is_empty()
                || action.params == ["input"]
                || (action.params.iter().all(|param| state_identifier(param))
                    && action.params.iter().collect::<BTreeSet<_>>().len() == action.params.len()),
            "native action parameters must be unique identifiers, or a single input parameter"
        );
        if !action.params.is_empty() && action.params != ["input"] {
            let param = &action.params[0];
            ensure!(
                !state.contains_key(param)
                    && shape_type(param, &state).is_none()
                    && array_length(param, &state).is_none()
                    && !state.contains_key(&format!("@dynamic:{param}"))
                    && !state.contains_key(&format!("@map:{param}")),
                "native record parameter {param} cannot shadow state"
            );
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
                    action_state.insert(
                        format!("@localmodel:{local}:@model:{}", groups[target]),
                        Type::Bool,
                    );
                }
            }
        }
        if let Some(locals) = local_model_records.get(name) {
            for (local, targets) in locals {
                if let Some(target) = targets.first() {
                    action_state.insert(
                        format!("@localmodelrecord:{local}:@model:{}", groups[target]),
                        Type::Bool,
                    );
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
    state.remove("@voxel");
    state.remove("@sidelevel");
    for name in generic_collections.keys() {
        state.remove(&format!("@generic:{name}"));
    }
    for name in &side_level_generic_collections {
        state.remove(&format!("@sidelevelgeneric:{name}"));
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
        if root_types
            .values()
            .any(|ty| ty.contains("GuppieModelInstance"))
            || definitions.contains("GuppieModelInstance")
            || methods.contains("GuppieModelInstance")
        {
            let model_extra_type = if has_side_levels || methods.contains("serde_json::") {
                "serde_json::Value"
            } else {
                "()"
            };
            definitions.push_str(
                &r#"
#[derive(Clone, Debug)]
pub struct GuppieModelInstance {
    pub f_x: f64, pub f_y: f64, pub f_z: f64,
    pub f_model: String, pub f_angle: f64, pub f_pitch: f64,
    pub f_scale: f64, pub f_visible: bool, pub f_presence: u8,
    pub f_base: f64, pub f_kind: String, pub f_active: bool,
    pub f_extra: std::collections::BTreeMap<String, GUPPIE_MODEL_EXTRA_TYPE>,
    pub f_references: std::collections::BTreeMap<String, std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>,
}
"#
                .replace("GUPPIE_MODEL_EXTRA_TYPE", model_extra_type),
            );
        }
        definitions.push_str(
            r#"
fn guppie_index(index: f64, len: usize, name: &str) -> Result<usize, String> {
    if !index.is_finite() || index < 0.0 || index.fract() != 0.0 || index >= len as f64 {
        return Err(format!("invalid index {index} for {name} (length {len})"));
    }
    Ok(index as usize)
}
"#,
        );
    }
    let has_side_level_model_transfer = logic.actions.iter().any(|(action_name, action)| {
        side_level_locals.get(action_name).is_some_and(|locals| {
            dynamic_collections.iter().any(|target| {
                let mut properties = Vec::new();
                find_side_level_collection_assignments(
                    &action.steps,
                    locals,
                    target,
                    &mut properties,
                );
                properties.iter().any(|property| {
                    matches!(
                        property.as_str(),
                        "scenery" | "entities" | "checkpoints" | "pickups"
                    )
                })
            })
        })
    });
    if has_side_level_model_transfer {
        definitions.push_str(
            r#"
fn guppie_model_from_json(value: serde_json::Value) -> Result<GuppieModelInstance, String> {
    let fields = value.as_object().ok_or_else(|| String::from("SideLevel model item must be an object"))?;
    let mut extra = std::collections::BTreeMap::new();
    for (key, value) in fields {
        if matches!(key.as_str(), "x" | "y" | "z" | "model" | "angle" | "pitch" | "scale" | "base" | "kind" | "active" | "visible") {
            continue;
        }
        let scalar = value.is_boolean()
            || value.as_str().is_some()
            || value.as_f64().is_some_and(f64::is_finite);
        if !scalar {
            return Err(format!("SideLevel model field {key} must be a scalar"));
        }
        extra.insert(key.clone(), value.clone());
    }
    let number = |name: &str, default: Option<f64>| -> Result<f64, String> {
        match fields.get(name) {
            Some(value) => value.as_f64().filter(|value| value.is_finite())
                .ok_or_else(|| format!("SideLevel model field {name} must be a finite number")),
            None => default.ok_or_else(|| format!("SideLevel model item requires {name}")),
        }
    };
    let model = fields.get("model").and_then(serde_json::Value::as_str)
        .ok_or_else(|| String::from("SideLevel model item requires model"))?;
    let kind = fields.get("kind").map_or(Ok(""), |value| {
        value.as_str().ok_or_else(|| String::from("SideLevel model field kind must be a string"))
    })?;
    let active = fields.get("active").map_or(Ok(false), |value| {
        value.as_bool().ok_or_else(|| String::from("SideLevel model field active must be a boolean"))
    })?;
    let visible = fields.get("visible").map_or(Ok(true), |value| {
        value.as_bool().ok_or_else(|| String::from("SideLevel model field visible must be a boolean"))
    })?;
    let presence = [("z", 1), ("angle", 2), ("scale", 8), ("visible", 16)]
        .iter()
        .fold(0_u8, |bits, (name, bit)| {
            bits | if fields.contains_key(*name) { *bit } else { 0 }
        });
    Ok(GuppieModelInstance {
        f_x: number("x", None)?,
        f_y: number("y", None)?,
        f_z: number("z", Some(0.0))?,
        f_model: model.to_owned(),
        f_angle: number("angle", Some(0.0))?,
        f_pitch: number("pitch", Some(0.0))?,
        f_scale: number("scale", Some(1.0))?,
        f_visible: visible,
        f_base: number("base", Some(0.0))?,
        f_kind: kind.to_owned(),
        f_active: active,
        f_presence: presence,
        f_extra: extra,
        f_references: std::collections::BTreeMap::new(),
    })
}
fn guppie_model_extra_number(item: &GuppieModelInstance, name: &str) -> Result<f64, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
fn guppie_model_extra_bool(item: &GuppieModelInstance, name: &str) -> Result<bool, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_bool)
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
fn guppie_model_extra_string(item: &GuppieModelInstance, name: &str) -> Result<String, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
"#,
        );
    }
    let voxel_module = if voxel_worlds.is_empty() && !has_side_levels {
        String::new()
    } else {
        format!(
            "mod guppie_voxel {{\n{}\n}}\n",
            include_str!("../../../runtime/guppie/voxel.rs")
        )
    };
    let side_level_module = if let Some(maps) = side_maps_json {
        format!(
            r#"
mod guppie_sidemap {{
    {}
}}
use guppie_voxel as voxel;
const GUPPIE_SIDE_MAPS: &str = {maps:?};
fn guppie_side_level(
    foreground: String,
    background: Option<String>,
    options: guppie_sidemap::SideLevelOptions
) -> Result<guppie_sidemap::SideLevel, String> {{
    static MAPS: std::sync::OnceLock<std::collections::BTreeMap<String, guppie_sidemap::SideMap>> =
        std::sync::OnceLock::new();
    let maps = MAPS.get_or_init(|| {{
        serde_json::from_str(GUPPIE_SIDE_MAPS)
            .expect("embedded SideMaps were validated during compilation")
    }});
    guppie_sidemap::side_level_named(maps, &foreground, background.as_deref(), &options)
}}
"#,
            include_str!("../../../runtime/guppie/sidemap.rs")
        )
    } else {
        String::new()
    };
    let source = format!(
        r#"
{voxel_module}
{side_level_module}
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
            Some((
                path.to_owned(),
                length.parse::<usize>().expect("fixed array length"),
            ))
        })
        .collect();
    let nullable_records = state
        .iter()
        .filter_map(|(root, ty)| {
            if *ty != Type::OptionalRecord {
                return None;
            }
            let prefix = format!("{root}.");
            Some((
                root.clone(),
                state
                    .iter()
                    .filter_map(|(path, ty)| {
                        path.strip_prefix(&prefix)
                            .filter(|_| {
                                !record_array_origins.keys().any(|array| {
                                    path.starts_with(&format!("{array}["))
                                        || path == &format!("{array}.length")
                                })
                            })
                            .map(|member| (member.to_owned(), *ty))
                    })
                    .collect(),
            ))
        })
        .collect();
    let record_fields = state
        .keys()
        .filter_map(|key| {
            let (path, _) = key.strip_prefix("@shape:")?.rsplit_once(':')?;
            Some((path.to_owned(), shape_members(path, &state)))
        })
        .collect();
    let record_model_arrays = state
        .keys()
        .filter_map(|key| key.strip_prefix("@recordarray:").map(str::to_owned))
        .collect();
    state.retain(|path, _| {
        !record_array_origins.keys().any(|array| {
            path == &format!("@dynamic:{array}")
                || path == &format!("@localmodel:{array}")
                || path == &format!("@sharedarray:{array}")
                || path == &format!("{array}.length")
                || path.starts_with(&format!("{array}["))
        })
    });
    state.retain(|path, _| {
        ![
            "@map:",
            "@fixed:",
            "@record:",
            "@recordarray:",
            "@recordarraygroup:",
            "@shape:",
            "@member:",
            "@shared:",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
    });
    Ok(CompiledLogic {
        source,
        checked,
        state,
        map_types,
        fixed_arrays,
        nullable_records,
        record_fields,
        record_model_arrays,
        voxel_worlds,
        uses_side_levels: has_side_levels,
        structured,
        dynamic_collections,
        generic_collections,
        shared_collections,
        checked_arrays,
        actions,
        inputs,
    })
}
