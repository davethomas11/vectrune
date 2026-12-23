//! Tokenization and expression compilation for native Guppie logic.

use super::{
    array_length, boolean_expression, collection_access, convert_expression, field,
    fixed_array_paths, identifier, model_optional_bit, optional_record_parent,
    shared_collection_type, side_level_collection_schema, state_access, BTreeMap, BTreeSet, Result,
    Type,
};
use anyhow::{bail, ensure, Context};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token {
    Name(String),
    Number(String),
    String(String),
    Symbol(String),
}

pub(super) fn tokenize(source: &str) -> Result<Vec<Token>> {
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
    // Option collapses null and missing for equality; arithmetic must distinguish them.
    numeric_operands: BTreeMap<String, String>,
    ambiguous_numeric_operands: BTreeSet<String>,
}

impl Expression<'_> {
    fn map_lookup(&self, path: &str, value_type: Type, key: &str) -> (Type, String) {
        let access = state_access(path, self.state, false);
        match value_type {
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
        }
    }

    fn distance_point(&self, tokens: &[Token]) -> Result<(String, String, Option<String>)> {
        let [Token::Name(root), rest @ ..] = tokens else {
            bail!("distance points must be record paths");
        };
        let model_state = self.state.contains_key(&format!("@modelstate:{root}"));
        let structured_optional = self.state.get(root) == Some(&Type::OptionalRecord)
            && self
                .state
                .keys()
                .any(|key| key.starts_with(&format!("{root}.")));
        ensure!(
            self.state.get(root) != Some(&Type::OptionalRecord)
                || model_state && rest.is_empty()
                || structured_optional,
            "distance point records must be non-null"
        );
        let mut position = 0;
        while position < rest.len() {
            match &rest[position..] {
                [Token::Symbol(dot), Token::Name(_), ..] if dot == "." => position += 2,
                [Token::Symbol(open), Token::Name(_) | Token::Number(_), Token::Symbol(close), ..]
                    if open == "[" && close == "]" =>
                {
                    position += 3;
                }
                _ => bail!("distance points require record paths with simple indices"),
            }
        }
        let field = |name: &str| -> Result<String> {
            let mut field_tokens = tokens.to_vec();
            field_tokens.push(Token::Symbol(".".to_owned()));
            field_tokens.push(Token::Name(name.to_owned()));
            let mut parser = Expression {
                tokens: field_tokens,
                position: 0,
                state: self.state,
                input: self.input,
                depth: self.depth,
                numeric_operands: BTreeMap::new(),
                ambiguous_numeric_operands: BTreeSet::new(),
            };
            let (ty, value) = parser.expression(0)?;
            ensure!(
                parser.position == parser.tokens.len() && ty == Type::Number,
                "distance point coordinates must be present numbers"
            );
            Ok(value)
        };
        Ok((
            field("x")?,
            field("y")?,
            (model_state || structured_optional)
                .then(|| format!("({}).is_some()", state_access(root, self.state, false))),
        ))
    }

    fn distance(&mut self) -> Result<(Type, String)> {
        self.consume("(")?;
        let start = self.position;
        let mut depth = 0_usize;
        let mut boundaries = Vec::new();
        let mut end = None;
        for index in start..self.tokens.len() {
            match &self.tokens[index] {
                Token::Symbol(symbol) if symbol == "(" || symbol == "[" || symbol == "{" => {
                    depth += 1;
                }
                Token::Symbol(symbol) if symbol == ")" && depth == 0 => {
                    boundaries.push((start, index));
                    end = Some(index);
                    break;
                }
                Token::Symbol(symbol) if matches!(symbol.as_str(), ")" | "]" | "}") => {
                    depth = depth.checked_sub(1).context("invalid distance arguments")?;
                }
                Token::Symbol(symbol) if symbol == "," && depth == 0 => {
                    boundaries.push((start, index));
                }
                _ => {}
            }
        }
        let end = end.context("expected )")?;
        if boundaries.len() == 2 {
            let first = &self.tokens[boundaries[0].0..boundaries[0].1];
            let second = &self.tokens[boundaries[0].1 + 1..boundaries[1].1];
            let (ax, ay, a_present) = self.distance_point(first).context("first distance point")?;
            let (bx, by, b_present) = self
                .distance_point(second)
                .context("second distance point")?;
            self.position = end + 1;
            let calculation = format!(
                "{{ let ax = {ax}; let ay = {ay}; let bx = {bx}; let by = {by}; let dx = ax - bx; let dy = ay - by; (dx * dx + dy * dy).sqrt() }}"
            );
            let guards = a_present.into_iter().chain(b_present).collect::<Vec<_>>();
            let value = if guards.is_empty() {
                calculation
            } else {
                format!(
                    "if {} {{ {calculation} }} else {{ 0.0_f64 }}",
                    guards.join(" && ")
                )
            };
            Ok((Type::Number, value))
        } else {
            ensure!(
                boundaries.len() == 4,
                "distance requires two points or four numbers"
            );
            let mut args = Vec::new();
            for index in 0..4 {
                if index > 0 {
                    self.consume(",")?;
                }
                let (ty, value) = self.expression(0)?;
                args.push(
                    self.numeric_operand(ty, &value)
                        .context("distance requires numbers")?,
                );
            }
            self.consume(")")?;
            let [ax, ay, bx, by] = &args[..] else {
                unreachable!()
            };
            Ok((Type::Number, format!(
                "{{ let ax = {ax}; let bx = {bx}; let dx = ax - bx; let ay = {ay}; let by = {by}; let dy = ay - by; (dx * dx + dy * dy).sqrt() }}"
            )))
        }
    }

    fn numeric_operand(&self, ty: Type, expression: &str) -> Result<String> {
        match ty {
            Type::Number => Ok(expression.to_owned()),
            Type::Null => Ok(format!("{{ let _ = {expression}; 0.0_f64 }}")),
            Type::OptionalNumber => {
                if self.ambiguous_numeric_operands.contains(expression) {
                    bail!(
                        "numeric arithmetic on nullable generic collection fields or omitted scalar fields is not supported: {expression}"
                    );
                }
                Ok(self
                    .numeric_operands
                    .get(expression)
                    .cloned()
                    .unwrap_or_else(|| format!("({expression}).unwrap_or(0.0_f64)")))
            }
            _ => bail!("expected a number or nullable number"),
        }
    }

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
            Token::Symbol(symbol) if symbol == "[" => {
                let mut values = Vec::new();
                if !self.symbol("]") {
                    loop {
                        let (ty, value) = self.expression(0)?;
                        ensure!(
                            ty == Type::String,
                            "indexed array literals require string elements"
                        );
                        values.push(value);
                        if !self.symbol(",") {
                            break;
                        }
                        self.consume(",")?;
                    }
                }
                self.consume("]")?;
                ensure!(
                    !values.is_empty(),
                    "indexed string array literals cannot be empty"
                );
                self.consume("[")?;
                let index_start = self.position;
                let (ty, index) = self.expression(0)?;
                ensure!(
                    ty == Type::Number
                        || (ty == Type::OptionalNumber
                            && matches!(
                                &self.tokens[index_start..self.position],
                                [Token::Name(name)] if self.state.contains_key(&format!("@implicitnumber:{name}"))
                            )),
                    "array index must be numeric"
                );
                let index = self
                    .numeric_operand(ty, &index)
                    .context("array index must be numeric")?;
                self.consume("]")?;
                (
                    Type::String,
                    format!(
                        "{{ let guppie_values = vec![{}]; let guppie_position = guppie_index({index}, guppie_values.len(), \"array literal\")?; guppie_values[guppie_position].clone() }}",
                        values.join(", ")
                    ),
                )
            }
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
                    Type::OptionalNumber,
                    format!(
                        "input.get({name:?}).map(|value| if *value {{ 1.0_f64 }} else {{ 0.0_f64 }})"
                    ),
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
                let materials = if self.symbol("[") {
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
                    format!("vec![{}]", materials.join(", "))
                } else {
                    let Some(Token::Name(name)) = self.tokens.get(self.position) else {
                        bail!("voxel materials require a literal, read-only local string array, or voxel world's materials");
                    };
                    let name = name.clone();
                    self.position += 1;
                    if self.symbol(".") {
                        self.consume(".")?;
                        let Some(Token::Name(member)) = self.tokens.get(self.position) else {
                            bail!("voxel materials property requires a field name");
                        };
                        ensure!(
                            member == "materials"
                                && (self.state.get(&name) == Some(&Type::OptionalVoxelWorld)
                                    || self.state.get(&format!("@local:{name}"))
                                        == Some(&Type::OptionalVoxelWorld)),
                            "voxel materials property requires a voxel world"
                        );
                        self.position += 1;
                        let world = if self.state.contains_key(&format!("@local:{name}")) {
                            format!("local_{name}")
                        } else {
                            format!("self.f_{name}")
                        };
                        format!(
                            "{{ {world}.as_ref().ok_or_else(|| String::from(\"Voxel world must be an object\"))?.borrow().materials().to_vec() }}"
                        )
                    } else {
                        ensure!(
                            self.state.contains_key(&format!("@localstrings:{name}")),
                            "voxel materials require a literal or read-only local string array"
                        );
                        format!("local_{name}.clone()")
                    }
                };
                self.consume(")")?;
                (Type::OptionalVoxelWorld, format!(
                    "Some(std::rc::Rc::new(std::cell::RefCell::new(guppie_voxel::VoxelWorld::new({width}, {height}, {depth}, {materials})?)))",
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
                let length = array_length(&root, self.state)
                    .with_context(|| format!("len requires a state array, found {root}"))?;
                let fixed = self
                    .state
                    .keys()
                    .any(|key| key.starts_with(&format!("@fixed:{root}:")));
                let length = if self
                    .state
                    .contains_key(&format!("@omittedemptyarray:{root}"))
                {
                    format!(
                        "{{ {}.as_ref().ok_or_else(|| String::from({:?}))?; {length} }}",
                        state_access(&root, self.state, false),
                        format!("cannot get length of absent array {root}"),
                    )
                } else {
                    length
                };
                ensure!(
                    optional_record_parent(&root, self.state).is_none()
                        || fixed
                        || self.state.contains_key(&format!("@nestedstrings:{root}"))
                        || self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@nestedrecords:{root}:")))
                        || self.state.contains_key(&format!("@recordarray:{root}"))
                        || self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@recordgeneric:{root}:"))),
                    "len of this array inside a nullable record is not supported"
                );
                let checked_parent = fixed
                    || self
                        .state
                        .keys()
                        .any(|key| key.starts_with(&format!("@recordgeneric:{root}:")));
                let length = if let Some((parent, _)) =
                    optional_record_parent(&root, self.state).filter(|_| checked_parent)
                {
                    format!(
                        "{{ {}.as_ref().ok_or_else(|| String::from({:?}))?; {length} }}",
                        field(parent),
                        format!(
                            "cannot get length of array {root}: nullable record {parent} is null"
                        ),
                    )
                } else {
                    length
                };
                (Type::Number, length)
            }
            Token::Name(name) if (name == "sin" || name == "cos") && self.symbol("(") => {
                let name = name.clone();
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                let value = self
                    .numeric_operand(ty, &value)
                    .with_context(|| format!("{name} requires a number"))?;
                self.consume(")")?;
                (
                    Type::Number,
                    format!("(({value}) * std::f64::consts::PI / 180.0).{name}()"),
                )
            }
            Token::Name(name) if name == "floor" && self.symbol("(") => {
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                let value = self
                    .numeric_operand(ty, &value)
                    .context("floor requires a number")?;
                self.consume(")")?;
                (Type::Number, format!("({value}).floor()"))
            }
            Token::Name(name) if name == "sqrt" && self.symbol("(") => {
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                let value = self
                    .numeric_operand(ty, &value)
                    .context("sqrt requires a number")?;
                self.consume(")")?;
                (Type::Number, format!("({value}).sqrt()"))
            }
            Token::Name(name) if name == "atan2" && self.symbol("(") => {
                self.consume("(")?;
                let (y_ty, y) = self.expression(0)?;
                let y = self
                    .numeric_operand(y_ty, &y)
                    .context("atan2 requires numbers")?;
                self.consume(",")?;
                let (x_ty, x) = self.expression(0)?;
                let x = self
                    .numeric_operand(x_ty, &x)
                    .context("atan2 requires numbers")?;
                self.consume(")")?;
                (Type::Number, format!("({y}).atan2({x}).to_degrees()"))
            }
            Token::Name(name) if name == "distance" && self.symbol("(") => self.distance()?,
            Token::Name(name) if matches!(name.as_str(), "abs" | "clamp" | "min" | "max") => {
                let name = name.clone();
                self.consume("(")?;
                let (ty, value) = self.expression(0)?;
                let value = self
                    .numeric_operand(ty, &value)
                    .with_context(|| format!("{name} requires numbers"))?;
                if name == "abs" {
                    self.consume(")")?;
                    (Type::Number, format!("({value}).abs()"))
                } else if name == "min" || name == "max" {
                    self.consume(",")?;
                    let (other_ty, other) = self.expression(0)?;
                    let other = self
                        .numeric_operand(other_ty, &other)
                        .with_context(|| format!("{name} requires numbers"))?;
                    self.consume(")")?;
                    (Type::Number, format!("{{ let left = {value}; let right = {other}; if left.is_nan() || right.is_nan() {{ f64::NAN }} else {{ left.{name}(right) }} }}"))
                } else {
                    self.consume(",")?;
                    let (lo_ty, lo) = self.expression(0)?;
                    self.consume(",")?;
                    let (hi_ty, hi) = self.expression(0)?;
                    self.consume(")")?;
                    let lo = self
                        .numeric_operand(lo_ty, &lo)
                        .context("clamp requires numbers")?;
                    let hi = self
                        .numeric_operand(hi_ty, &hi)
                        .context("clamp requires numbers")?;
                    (Type::Number, format!("guppie_clamp({value}, {lo}, {hi})"))
                }
            }
            Token::Name(name) => {
                if (self.state.contains_key(&format!("@localstrings:{name}"))
                    || self.state.contains_key(&format!("@localstringlist:{name}")))
                    && self.symbol("[")
                {
                    let name = name.clone();
                    self.consume("[")?;
                    let index_start = self.position;
                    let (ty, index) = self.expression(0)?;
                    ensure!(
                        ty == Type::Number
                            || (ty == Type::OptionalNumber
                                && matches!(
                                    &self.tokens[index_start..self.position],
                                    [Token::Name(name)] if self.state.contains_key(&format!("@implicitnumber:{name}"))
                                )),
                        "array index must be numeric"
                    );
                    let index = self
                        .numeric_operand(ty, &index)
                        .context("array index must be numeric")?;
                    self.consume("]")?;
                    let value = format!(
                        "{{ let index = guppie_index({index}, local_{name}.len(), {name:?})?; local_{name}[index].clone() }}"
                    );
                    let result = self.expression_tail((Type::String, value), min);
                    self.depth -= 1;
                    return result;
                }
                if self.state.contains_key(&format!("@localstringlist:{name}")) {
                    let name = name.clone();
                    self.consume(".")?;
                    let Some(Token::Name(method)) = self.tokens.get(self.position).cloned() else {
                        bail!("expected local string array operation");
                    };
                    self.position += 1;
                    if method == "length" {
                        let result = self.expression_tail(
                            (Type::Number, format!("local_{name}.len() as f64")),
                            min,
                        );
                        self.depth -= 1;
                        return result;
                    }
                    let (start, end) = if method == "slice" {
                        self.consume("(")?;
                        let start = if self.symbol(")") {
                            "0.0_f64".to_owned()
                        } else {
                            let (ty, value) = self.expression(0)?;
                            ensure!(ty == Type::Number, "slice bounds must be numbers");
                            value
                        };
                        let end = if self.symbol(",") {
                            self.consume(",")?;
                            let (ty, value) = self.expression(0)?;
                            ensure!(ty == Type::Number, "slice bounds must be numbers");
                            Some(value)
                        } else {
                            None
                        };
                        self.consume(")")?;
                        self.consume(".")?;
                        ensure!(
                            matches!(self.tokens.get(self.position), Some(Token::Name(method)) if method == "join"),
                            "local string array slices require join"
                        );
                        self.position += 1;
                        (start, end)
                    } else {
                        ensure!(
                            method == "join",
                            "unsupported local string array operation {method}"
                        );
                        ("0.0_f64".to_owned(), None)
                    };
                    self.consume("(")?;
                    let separator = if self.symbol(")") {
                        "String::from(\",\")".to_owned()
                    } else {
                        let (ty, value) = self.expression(0)?;
                        ensure!(ty == Type::String, "join separator must be a string");
                        value
                    };
                    self.consume(")")?;
                    let end = end
                        .map(|value| format!("guppie_string_slice_index({value}, len)"))
                        .unwrap_or_else(|| "len".to_owned());
                    let value = format!("{{ let len = local_{name}.len(); let start = guppie_string_slice_index({start}, len); let end = {end}; let separator = {separator}; local_{name}[start..end.max(start)].join(&separator) }}");
                    let result = self.expression_tail((Type::String, value), min);
                    self.depth -= 1;
                    return result;
                }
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
                    if self.symbol(".")
                        && !(self
                            .state
                            .contains_key(&format!("@implicitcollection:{root}"))
                            && matches!(
                                self.state.get(&format!("{root}[0].{member}")),
                                Some(Type::StringList | Type::NumberList)
                            ))
                    {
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
                    if matches!(ty, Type::StringList | Type::NumberList)
                        && self
                            .state
                            .contains_key(&format!("@implicitcollection:{root}"))
                    {
                        ensure!(
                            self.symbol(".")
                                && matches!(self.tokens.get(self.position + 1), Some(Token::Name(name)) if name == "length"),
                            "implicit collection array fields only support length reads"
                        );
                        self.consume(".")?;
                        self.position += 1;
                        let value = format!("{element}.f_{member}.len() as f64");
                        let result = self.expression_tail((Type::Number, value), min);
                        self.depth -= 1;
                        return result;
                    }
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
                            Type::OptionalNumber => "optional_number",
                            Type::OptionalBool => "optional_bool",
                            Type::OptionalString => "optional_string",
                            _ => unreachable!("model extras are scalar"),
                        };
                        let item = if self.state.contains_key(&format!("@sharedarray:{root}")) {
                            format!("let object = {element}.clone(); let item = object.borrow();")
                        } else if shared_collection_type(&root, self.state).is_some() {
                            format!("let item = {element}.borrow();")
                        } else {
                            format!("let item = &{element};")
                        };
                        format!("{{ {item} guppie_model_extra_{getter}(&item, {member:?})? }}")
                    } else if let Some(bit) = model_optional_bit(&member).filter(|_| {
                        (self.state.contains_key(&format!("@localmodel:{root}"))
                            || (shared_collection_type(&root, self.state).is_some()
                                && !self.state.contains_key(&format!("@generic:{root}"))))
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
                        && matches!(
                            ty,
                            Type::String
                                | Type::OptionalString
                                | Type::StringArray2
                                | Type::StringList
                                | Type::NumberList
                        ) {
                        format!("{access}.clone()")
                    } else {
                        access
                    };
                    if ty == Type::OptionalNumber {
                        if self.state.contains_key(&format!("@localmodel:{root}"))
                            || self.state.contains_key(&format!("@conditionmodel:{root}:{member}"))
                        {
                            self.numeric_operands
                                .insert(value.clone(), format!("({value}).unwrap_or(f64::NAN)"));
                        } else if self.state.contains_key(&format!("@generic:{root}"))
                            || shared_collection_type(&root, self.state).is_some()
                            || self
                                .state
                                .contains_key(&format!("@omittedscalar:{root}.{member}"))
                        {
                            self.numeric_operands
                                .insert(value.clone(), format!("({value}).unwrap_or(f64::NAN)"));
                        } else {
                            self.ambiguous_numeric_operands.insert(value.clone());
                        }
                    }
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
                        if matches!(
                            (
                                self.tokens.get(self.position + 1),
                                self.tokens.get(self.position + 2)
                            ),
                            (
                                Some(Token::Name(method)),
                                Some(Token::Symbol(open))
                            ) if matches!(method.as_str(), "split" | "join" | "toUpperCase")
                                && open == "("
                        ) {
                            break;
                        }
                        self.position += 1;
                        let Some(Token::Name(part)) = self.tokens.get(self.position) else {
                            bail!("expected state property");
                        };
                        path.push('.');
                        path.push_str(part);
                        self.position += 1;
                    } else {
                        self.position += 1;
                        ensure!(
                            !self.state.contains_key(&format!("@nestedstrings:{path}"))
                                && !self
                                    .state
                                    .keys()
                                    .any(|key| key.starts_with(&format!("@nestedrecords:{path}:"))),
                            "indexed access to variable arrays inside records is not supported"
                        );
                        if let Some(value_type) = self.state.get(&format!("@map:{path}")) {
                            let (key_type, key) = self.expression(0)?;
                            ensure!(key_type == Type::String, "native map keys must be strings");
                            self.consume("]")?;
                            let (result_type, value) = self.map_lookup(&path, *value_type, &key);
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
                if let Some((root, member)) = path.rsplit_once('.') {
                    if let Some(value_type) = self.state.get(&format!("@map:{root}")) {
                        let key = format!("String::from({member:?})");
                        let result = self.map_lookup(root, *value_type, &key);
                        let result = self.expression_tail(result, min);
                        self.depth -= 1;
                        return result;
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
                                Type::Number => "and_then(|value| value.as_f64())".to_owned(),
                                Type::Bool => "and_then(|value| value.as_bool())".to_owned(),
                                Type::String => {
                                    "and_then(|value| value.as_str().map(str::to_owned))".to_owned()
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
                        let value = format!("{access}.as_ref().map(|world| world.borrow().dimensions()[{index}] as f64)");
                        self.numeric_operands
                            .insert(value.clone(), format!("({value}).unwrap_or(f64::NAN)"));
                        let result = self.expression_tail((Type::OptionalNumber, value), min);
                        self.depth -= 1;
                        return result;
                    }
                }
                let length = path.strip_suffix(".length").and_then(|root| {
                    if optional_record_parent(root, self.state).is_some()
                        && !self.state.contains_key(&format!("@recordarray:{root}"))
                        && !self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@recordgeneric:{root}:")))
                        && !self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@fixed:{root}:")))
                        && !self.state.contains_key(&format!("@nestedstrings:{root}"))
                        && !self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@nestedrecords:{root}:")))
                    {
                        None
                    } else {
                        array_length(root, self.state)
                    }
                });
                let optional_array = path
                    .strip_suffix(".length")
                    .filter(|root| self.state.contains_key(&format!("@optionalarray:{root}")));
                let omitted_empty_array = path.strip_suffix(".length").filter(|root| {
                    self.state
                        .contains_key(&format!("@omittedemptyarray:{root}"))
                });
                let record_array = path.strip_suffix(".length").filter(|root| {
                    self.state.contains_key(&format!("@recordarray:{root}"))
                        || self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@recordgeneric:{root}:")))
                });
                let mut ty = if length.is_some() {
                    if optional_array.is_some() || omitted_empty_array.is_some() {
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
                let access = if let Some(root) = omitted_empty_array {
                    format!(
                        "{}.as_ref().map(|_| 0.0_f64)",
                        state_access(root, self.state, false)
                    )
                } else if let Some(root) = record_array {
                    let (parent, member) = optional_record_parent(root, self.state)
                        .context("record array requires a nullable record parent")?;
                    let borrow = if self
                        .state
                        .contains_key(&format!("@sharedimplicitrecord:{parent}"))
                    {
                        ".borrow()"
                    } else {
                        ""
                    };
                    format!(
                        "{}.as_ref().map(|record| record{borrow}{}.borrow().len() as f64)",
                        field(parent),
                        field(member).trim_start_matches("self")
                    )
                } else if let Some(root) = optional_array {
                    format!("local_{root}.as_ref().map(|array| array.borrow().len() as f64)")
                } else if let Some((parent, member)) = path
                    .strip_suffix(".length")
                    .and_then(|root| optional_record_parent(root, self.state))
                    .filter(|_| length.is_some())
                {
                    let root = path.strip_suffix(".length").expect("array length path");
                    if self.state.contains_key(&format!("@nestedstrings:{root}"))
                        || self
                            .state
                            .keys()
                            .any(|key| key.starts_with(&format!("@nestedrecords:{root}:")))
                    {
                        format!(
                            "{}.as_ref().map(|value| value{}.len() as f64)",
                            field(parent),
                            field(member).trim_start_matches("self")
                        )
                    } else {
                        format!(
                            "{}.as_ref().map(|_| {})",
                            field(parent),
                            length.as_ref().unwrap()
                        )
                    }
                } else {
                    length.unwrap_or_else(|| state_access(&path, self.state, false))
                };
                if ty == Type::OptionalNumber {
                    if self.state.contains_key(&format!("@conditionmodel:{path}"))
                        || self
                        .state
                        .contains_key(&format!("@modeladdedscalar:{path}"))
                    {
                        self.numeric_operands
                            .insert(access.clone(), format!("({access}).unwrap_or(f64::NAN)"));
                    } else if self.state.contains_key(&format!("@hostnumericarg:{path}")) {
                        self.numeric_operands.insert(
                            access.clone(),
                            format!(
                                "({access}).ok_or_else(|| String::from(\"cannot use a missing or null SideLevel numeric action argument in arithmetic\"))?"
                            ),
                        );
                    } else if self.state.contains_key(&format!("@omittedscalar:{path}")) {
                        self.numeric_operands
                            .insert(access.clone(), format!("({access}).unwrap_or(f64::NAN)"));
                    } else if let Some((root, member)) = path
                        .split_once('.')
                        .filter(|(root, _)| self.state.contains_key(&format!("@hostrecord:{root}")))
                    {
                        self.numeric_operands.insert(
                            access.clone(),
                            format!("guppie_record_number_operand(&self.f_{root}, {member:?})?"),
                        );
                    } else if self.state.contains_key(&format!("@implicitnumber:{path}"))
                        || optional_record_parent(&path, self.state).is_some()
                        || optional_array.is_some()
                        || path.split_once('.').is_some_and(|(root, _)| {
                            self.state.contains_key(&format!("@localrecord:{root}"))
                        })
                        || path.contains('[')
                    {
                        self.numeric_operands
                            .insert(access.clone(), format!("({access}).unwrap_or(f64::NAN)"));
                    }
                }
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
                            | Type::NumberList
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
                    let expr = self
                        .numeric_operand(ty, &expr)
                        .context("invalid unary operand")?;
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
            if self.symbol(".") {
                let Some(Token::Name(method)) = self.tokens.get(self.position + 1).cloned() else {
                    break;
                };
                if !matches!(
                    self.tokens.get(self.position + 2),
                    Some(Token::Symbol(open)) if open == "("
                ) {
                    break;
                }
                ensure!(
                    matches!(method.as_str(), "split" | "join" | "toUpperCase"),
                    "unsupported native string method {method}"
                );
                self.position += 3;
                match method.as_str() {
                    "split" => {
                        ensure!(
                            matches!(left.0, Type::String | Type::OptionalString),
                            "split requires a string"
                        );
                        let (separator_type, separator) = self.expression(0)?;
                        ensure!(
                            separator_type == Type::String,
                            "split separator must be a string"
                        );
                        self.consume(")")?;
                        let value = if left.0 == Type::OptionalString {
                            format!(
                                "({}).as_deref().ok_or_else(|| String::from(\"cannot split a missing or null string\"))?",
                                left.1
                            )
                        } else {
                            left.1
                        };
                        left = (
                            Type::StringList,
                            format!(
                                "({value}).split(&{separator}).map(str::to_owned).collect::<Vec<String>>()"
                            ),
                        );
                    }
                    "join" => {
                        ensure!(left.0 == Type::StringList, "join requires a string array");
                        let separator = if self.symbol(")") {
                            "String::from(\",\")".to_owned()
                        } else {
                            let (separator_type, separator) = self.expression(0)?;
                            ensure!(
                                separator_type == Type::String,
                                "join separator must be a string"
                            );
                            separator
                        };
                        self.consume(")")?;
                        left = (Type::String, format!("({}).join(&{separator})", left.1));
                    }
                    "toUpperCase" => {
                        ensure!(
                            matches!(left.0, Type::String | Type::OptionalString),
                            "toUpperCase requires a string"
                        );
                        self.consume(")")?;
                        let value = if left.0 == Type::OptionalString {
                            format!(
                                "({}).as_deref().ok_or_else(|| String::from(\"cannot uppercase a missing or null string\"))?",
                                left.1
                            )
                        } else {
                            left.1
                        };
                        left = (Type::String, format!("({value}).to_uppercase()"));
                    }
                    _ => unreachable!("string method names were validated"),
                }
                continue;
            }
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
                let ambiguous_numeric = self.ambiguous_numeric_operands.contains(&yes.1)
                    || self.ambiguous_numeric_operands.contains(&no.1);
                let numeric = if ty == Type::OptionalNumber && !ambiguous_numeric {
                    Some((
                        self.numeric_operand(yes.0, &yes.1)?,
                        self.numeric_operand(no.0, &no.1)?,
                    ))
                } else {
                    None
                };
                let yes = convert_expression(ty, yes.0, yes.1)?;
                let no = convert_expression(ty, no.0, no.1)?;
                let expression = format!("(if {condition} {{ {yes} }} else {{ {no} }})");
                if let Some((yes, no)) = numeric {
                    self.numeric_operands.insert(
                        expression.clone(),
                        format!("(if {condition} {{ {yes} }} else {{ {no} }})"),
                    );
                }
                if ty == Type::OptionalNumber && ambiguous_numeric {
                    self.ambiguous_numeric_operands.insert(expression.clone());
                }
                left = (ty, expression);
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
            let rhs_start = self.position;
            let right = self.expression(precedence + 1)?;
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
                        !matches!(left.0, Type::OptionalRecord | Type::OptionalVoxelWorld)
                            || right.0 == Type::Null,
                        "nullable records and voxel worlds can only be compared with null"
                    );
                    ensure!(
                        !matches!(right.0, Type::OptionalRecord | Type::OptionalVoxelWorld)
                            || left.0 == Type::Null,
                        "nullable records and voxel worlds can only be compared with null"
                    );
                    let equality = if left.0 == Type::OptionalNumber && right.0 == Type::Bool {
                        format!(
                            "{{ let left = {}; let right = {}; left.is_some_and(|value| (value != 0.0) == right) }}",
                            left.1, right.1
                        )
                    } else if left.0 == Type::Bool && right.0 == Type::OptionalNumber {
                        format!(
                            "{{ let left = {}; let right = {}; right.is_some_and(|value| left == (value != 0.0)) }}",
                            left.1, right.1
                        )
                    } else if left.0 == right.0 {
                        format!("({} == {})", left.1, right.1)
                    } else if left.0 == Type::Null || right.0 == Type::Null {
                        let value = if left.0 == Type::Null { &right } else { &left };
                        if value.0.optional() == Some(value.0) || value.0 == Type::OptionalRecord {
                            format!("({}).is_none()", value.1)
                        } else {
                            format!("{{ let _ = {}; false }}", value.1)
                        }
                    } else {
                        let ty = left
                            .0
                            .optional()
                            .context("equality requires scalar operands")?;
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
                    let left = self
                        .numeric_operand(left.0, &left.1)
                        .context("comparison requires numbers")?;
                    let right = self
                        .numeric_operand(right.0, &right.1)
                        .context("comparison requires numbers")?;
                    (Type::Bool, format!("({left} {rust_op} {right})"))
                }
                "+" if left.0 == Type::String || right.0 == Type::String => {
                    let left = native_string_coercion(left.0, left.1)?;
                    // push_str only needs a borrow. Keep the accumulator owned,
                    // including when assigning back to one of the operands.
                    let suffix = match &self.tokens[rhs_start..self.position] {
                        [Token::String(literal)] => format!("{literal:?}"),
                        [Token::Name(_)] if right.0 == Type::String && right.1.ends_with(".clone()") => {
                            format!("&({})", right.1.strip_suffix(".clone()").unwrap())
                        }
                        _ => format!("&({})", native_string_coercion(right.0, right.1)?),
                    };
                    (
                        Type::String,
                        format!("{{ let mut value = {left}; value.push_str({suffix}); value }}"),
                    )
                }
                _ => {
                    let left = self
                        .numeric_operand(left.0, &left.1)
                        .context("arithmetic requires numbers")?;
                    let right = self
                        .numeric_operand(right.0, &right.1)
                        .context("arithmetic requires numbers")?;
                    (Type::Number, format!("({left} {rust_op} {right})"))
                }
            };
            left = (result, expression);
        }
        Ok(left)
    }
}

fn native_string_coercion(ty: Type, expression: String) -> Result<String> {
    let value = match ty {
        Type::String => expression,
        Type::Bool => format!(
            "String::from(if {expression} {{ \"true\" }} else {{ \"false\" }})"
        ),
        Type::Number => format!(
            "ryu_js::Buffer::new().format({expression}).to_owned()"
        ),
        Type::OptionalString => format!(
            "({expression}).unwrap_or_else(|| String::from(\"null\"))"
        ),
        Type::OptionalBool => format!(
            "({expression}).map(|value| String::from(if value {{ \"true\" }} else {{ \"false\" }})).unwrap_or_else(|| String::from(\"null\"))"
        ),
        Type::OptionalNumber => format!(
            "({expression}).map(|value| ryu_js::Buffer::new().format(value).to_owned()).unwrap_or_else(|| String::from(\"null\"))"
        ),
        _ => bail!("native string concatenation supports only strings, booleans, and numbers"),
    };
    Ok(value)
}

pub(super) fn compile_condition(
    source: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut scoped_state = state.clone();
    let tokens = tokenize(source)?;
    for (start, token) in tokens.iter().enumerate() {
        let Token::Name(root) = token else { continue };
        let mut next = start + 1;
        let indexed = matches!(tokens.get(next), Some(Token::Symbol(s)) if s == "[");
        if indexed {
            let mut depth = 1usize;
            next += 1;
            while next < tokens.len() && depth > 0 {
                match &tokens[next] {
                    Token::Symbol(s) if s == "[" => depth += 1,
                    Token::Symbol(s) if s == "]" => depth -= 1,
                    _ => {}
                }
                next += 1;
            }
        }
        let (Some(Token::Symbol(dot)), Some(Token::Name(member))) = (tokens.get(next), tokens.get(next + 1)) else { continue };
        if dot != "." || !state.contains_key(&format!("@modelextra:{root}:{member}")) {
            continue;
        }
        let direct = match tokens.get(next + 2) {
            None => true,
            Some(Token::Symbol(s)) if ["==", "!=", "&&", "||"].contains(&s.as_str()) => true,
            Some(Token::Symbol(s)) if s == ")" => {
                match start.checked_sub(1).and_then(|i| tokens.get(i)) {
                    Some(Token::Symbol(s)) if ["!", "&&", "||"].contains(&s.as_str()) => true,
                    Some(Token::Symbol(s)) if s == "(" => !matches!(
                        start.checked_sub(2).and_then(|i| tokens.get(i)), Some(Token::Name(_))
                    ),
                    _ => false,
                }
            }
            _ => false,
        };
        if direct {
            let path = if indexed { format!("{root}[0].{member}") } else { format!("{root}.{member}") };
            if let Some(ty) = state.get(&path).and_then(|ty| ty.optional()) {
                scoped_state.insert(path, ty);
                scoped_state.insert(format!("@conditionmodel:{root}:{member}"), Type::Bool);
                scoped_state.insert(format!("@conditionmodel:{root}.{member}"), Type::Bool);
            }
        }
    }
    let (ty, expression) = compile_expression(source, &scoped_state, input, input_names)?;
    boolean_expression(ty, &expression)
}

pub(super) fn compile_expression(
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
        numeric_operands: BTreeMap::new(),
        ambiguous_numeric_operands: BTreeSet::new(),
    };
    let result = parser
        .expression(0)
        .with_context(|| format!("expression {source:?}"))?;
    ensure!(
        parser.position == parser.tokens.len(),
        "unexpected trailing expression"
    );
    Ok(result)
}
