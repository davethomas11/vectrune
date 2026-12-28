//! Ahead-of-Time (AOT) compiler from Rune `@Logic` actions to native JavaScript functions.
//!
//! Compiles standard game & app action steps (`=`, `if`/`else`, `for`, `stop`, `call`,
//! `push`/`pop`/`unshift`/`filter`, `sound.play`, `music.play`/`stop`, arithmetic & logic)
//! into direct JS functions `(S, L, R) => { ... }` that bypass `buildScope()`, `assignPath()`,
//! and the `ActionStep` AST interpreter.
//!
//! Any action using unsupported/dynamic features (e.g. `fetch`, `a[].(...)` lookups, `match`,
//! custom helpers, module scopes) automatically falls back to `executeSteps()` with zero risk.
//! Authors can also opt out per `@Logic` section via `aot = disabled`.

use super::ast::{ActionDefinition, ActionStep, LogicDefinition};
use std::collections::HashSet;

const JS_RESERVED: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "await",
    "S",
    "L",
    "R",
];

const CORE_FUNCS: &[&str] = &[
    "abs",
    "floor",
    "ceil",
    "round",
    "min",
    "max",
    "sqrt",
    "pow",
    "sin",
    "cos",
    "atan2",
    "clamp",
    "range",
    "len",
    "keys",
    "values",
    "to_number",
    "round_to",
    "now",
    "hex",
];

const SAFE_METHODS: &[&str] = &[
    "push",
    "pop",
    "unshift",
    "shift",
    "slice",
    "concat",
    "join",
    "includes",
    "indexOf",
    "split",
    "trim",
    "startsWith",
    "endsWith",
    "replace",
    "toLowerCase",
    "toUpperCase",
    "padStart",
];

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn is_safe_js_local(s: &str) -> bool {
    is_valid_ident(s) && !JS_RESERVED.contains(&s) && !s.starts_with("_c") && !s.starts_with("_i")
}

/// Compile all eligible actions in `logic` into a JS object literal:
/// `{ "tick": function(S, L, R) { ... }, ... }`.
/// Returns `"{}"` when `logic.aot_disabled` is true.
pub fn compile_actions_js(logic: &LogicDefinition) -> String {
    if logic.aot_disabled {
        return "{}".to_string();
    }
    // Skip AOT if logic declares custom helpers or watchers that could depend on implicit caller locals.
    if !logic.helpers.is_empty() || !logic.watchers.is_empty() {
        return "{}".to_string();
    }

    let state_keys: HashSet<String> = logic.state.keys().cloned().collect();
    let mut derived_keys: HashSet<String> = logic.derived.keys().cloned().collect();
    for comp in &logic.computed {
        derived_keys.insert(comp.name.clone());
    }
    let action_names: HashSet<String> = logic.actions.keys().cloned().collect();

    let mut action_list: Vec<(&String, &ActionDefinition)> = logic.actions.iter().collect();
    action_list.sort_by_key(|(name, _)| *name);

    let mut entries = Vec::new();
    for (name, def) in action_list {
        if def.scope.is_some() {
            continue;
        }
        if let Some(js_fn) = compile_action(def, &state_keys, &derived_keys, &action_names) {
            let key = serde_json::to_string(name).unwrap_or_else(|_| format!("\"{name}\""));
            entries.push(format!("{key}:{js_fn}"));
        }
    }

    if entries.is_empty() {
        "{}".to_string()
    } else {
        format!("{{{}}}", entries.join(",\n"))
    }
}

struct ActionCompiler<'a> {
    state_keys: &'a HashSet<String>,
    derived_keys: &'a HashSet<String>,
    action_names: &'a HashSet<String>,
    locals: HashSet<String>,
    implicit_state: HashSet<String>,
    loop_vars: Vec<HashSet<String>>,
    loop_counter: usize,
}

impl<'a> ActionCompiler<'a> {
    fn is_bound_local(&self, name: &str) -> bool {
        self.loop_vars.iter().any(|s| s.contains(name)) || self.locals.contains(name)
    }

    fn resolve_ident(&self, name: &str) -> Option<String> {
        if self.is_bound_local(name) {
            return Some(name.to_string());
        }
        if self.derived_keys.contains(name) {
            return Some(format!("R.D.{name}"));
        }
        if self.state_keys.contains(name) {
            return Some(format!("S.{name}"));
        }
        if self.implicit_state.contains(name) {
            // Interpreted callers may pass a local binding of the same name.
            return Some(format!(
                "(Object.prototype.hasOwnProperty.call(L,\"{name}\")?L:S).{name}"
            ));
        }
        None
    }

    fn collect_implicit_state(&mut self, steps: &[ActionStep]) -> Option<()> {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let s = raw.trim();
                    if let Some(rest) = s.strip_prefix("local ").or_else(|| s.strip_prefix("let ")) {
                        if let Some((lhs, "=", _)) = split_assignment(rest) {
                            let lhs = lhs.trim();
                            if !is_safe_js_local(lhs) || lhs == "__proto__" {
                                return None;
                            }
                            self.locals.insert(lhs.to_string());
                        }
                    } else if let Some((lhs, _, _)) = split_assignment(s) {
                        let lhs = lhs.trim();
                        if is_valid_ident(lhs)
                            && !self.is_bound_local(lhs)
                            && !self.state_keys.contains(lhs)
                            && !self.derived_keys.contains(lhs)
                        {
                            if !is_safe_js_local(lhs) || lhs == "__proto__" {
                                return None;
                            }
                            // Like assignPath, a bare assignment without a local
                            // binding creates or updates shared action state.
                            self.implicit_state.insert(lhs.to_string());
                        }
                    }
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    self.collect_implicit_state(steps)?;
                    for br in else_branches {
                        self.collect_implicit_state(&br.steps)?;
                    }
                    self.collect_implicit_state(else_steps)?;
                }
                ActionStep::ForLoop {
                    item_name,
                    index_name,
                    steps,
                    ..
                } => {
                    if !is_safe_js_local(item_name) {
                        return None;
                    }
                    if let Some(idx) = index_name {
                        if !is_safe_js_local(idx) {
                            return None;
                        }
                    }
                    let mut scope = HashSet::new();
                    scope.insert(item_name.clone());
                    if let Some(idx) = index_name {
                        scope.insert(idx.clone());
                    }
                    self.loop_vars.push(scope);
                    self.collect_implicit_state(steps)?;
                    self.loop_vars.pop();
                }
                ActionStep::Match { .. } => return None,
            }
        }
        Some(())
    }

    fn compile_steps(&mut self, steps: &[ActionStep]) -> Option<String> {
        let mut out = String::new();
        for step in steps {
            out.push_str(&self.compile_step(step)?);
            out.push('\n');
        }
        Some(out)
    }

    fn compile_step(&mut self, step: &ActionStep) -> Option<String> {
        match step {
            ActionStep::Statement(raw) => self.compile_statement(raw.trim()),
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                let cond_js = self.compile_expr(condition)?;
                let body_js = self.compile_steps(steps)?;
                let mut out = format!("if({cond_js}){{{body_js}}}");
                for br in else_branches {
                    let c = self.compile_expr(&br.condition)?;
                    let b = self.compile_steps(&br.steps)?;
                    out.push_str(&format!("else if({c}){{{b}}}"));
                }
                if !else_steps.is_empty() {
                    let b = self.compile_steps(else_steps)?;
                    out.push_str(&format!("else{{{b}}}"));
                }
                Some(out)
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                let col_js = self.compile_expr(collection)?;
                let id = self.loop_counter;
                self.loop_counter += 1;
                let mut scope = HashSet::new();
                scope.insert(item_name.clone());
                if let Some(idx) = index_name {
                    scope.insert(idx.clone());
                }
                self.loop_vars.push(scope);
                let body_js = self.compile_steps(steps);
                self.loop_vars.pop();
                let body_js = body_js?;
                let idx_decl = match index_name {
                    Some(idx) => format!("let {idx}=_i{id};"),
                    None => String::new(),
                };
                Some(format!(
                    "{{const _c{id}=({col_js})||[];for(let _i{id}=0;_i{id}<_c{id}.length;_i{id}++){{let {item_name}=_c{id}[_i{id}];{idx_decl}{body_js}}}}}"
                ))
            }
            ActionStep::Match { .. } => None,
        }
    }

    fn compile_statement(&self, s: &str) -> Option<String> {
        if s.is_empty() || s.starts_with('#') {
            return Some(String::new());
        }
        if s == "stop" {
            return Some("return;".into());
        }
        if let Some(cond) = s.strip_prefix("stop when ") {
            let c = self.compile_expr(cond.trim())?;
            return Some(format!("if({c})return;"));
        }
        if s == "music.stop" || s == "music.stop()" {
            return Some("R.mStop();".into());
        }
        if let Some(rest) = s
            .strip_prefix("music.play(")
            .and_then(|r| r.strip_suffix(')'))
        {
            let parts = split_top_level_commas(rest)?;
            if parts.len() == 1 {
                let arg = self.compile_expr(parts[0].trim())?;
                return Some(format!("R.mPlay({arg});"));
            }
            return None;
        }
        if let Some(rest) = s.strip_prefix("music.play ") {
            let arg = self.compile_expr(rest.trim())?;
            return Some(format!("R.mPlay({arg});"));
        }
        if let Some(rest) = s
            .strip_prefix("sound.play(")
            .and_then(|r| r.strip_suffix(')'))
        {
            let arg = self.compile_expr(rest.trim())?;
            return Some(format!("R.sPlay({arg});"));
        }
        if let Some(rest) = s.strip_prefix("sound.play ") {
            let arg = self.compile_expr(rest.trim())?;
            return Some(format!("R.sPlay({arg});"));
        }
        if let Some(rest) = s.strip_prefix("call ") {
            let rest = rest.trim();
            let (name, args_str) = match rest.split_once(char::is_whitespace) {
                Some((n, a)) => (n.trim(), a.trim()),
                None => (rest, ""),
            };
            if !self.action_names.contains(name) && !is_valid_ident(name) {
                return None;
            }
            let args_js = if args_str.is_empty() {
                "[]".to_string()
            } else {
                let parts = split_top_level_commas(args_str)?;
                let mut compiled = Vec::with_capacity(parts.len());
                for p in parts {
                    compiled.push(self.compile_expr(p.trim())?);
                }
                format!("[{}]", compiled.join(","))
            };
            return Some(format!("R.call(\"{name}\",{args_js});"));
        }

        // Local declaration: local/let name = rhs
        if let Some(rest) = s.strip_prefix("local ").or_else(|| s.strip_prefix("let ")) {
            if let Some((lhs, "=", rhs)) = split_assignment(rest) {
                let name = lhs.trim();
                if is_safe_js_local(name) {
                    let rhs_js = self.compile_expr(rhs.trim())?;
                    return Some(format!("var {name}={rhs_js};"));
                }
            }
            return None;
        }

        // Assignment: lhs = rhs (or +=, -=, *=, /=)
        if let Some((lhs, op, rhs)) = split_assignment(s) {
            let target_js = self.compile_assign_target(lhs.trim())?;
            let rhs_js = self.compile_expr(rhs.trim())?;
            return Some(format!("{target_js}{op}{rhs_js};"));
        }

        // Direct action call: action_name(args...)
        if let Some((name, rest)) = s.split_once('(') {
            let name = name.trim();
            if self.action_names.contains(name) && rest.ends_with(')') {
                let args_str = rest[..rest.len() - 1].trim();
                let args_js = if args_str.is_empty() {
                    "[]".to_string()
                } else {
                    let parts = split_top_level_commas(args_str)?;
                    let mut compiled = Vec::with_capacity(parts.len());
                    for p in parts {
                        compiled.push(self.compile_expr(p.trim())?);
                    }
                    format!("[{}]", compiled.join(","))
                };
                return Some(format!("R.call(\"{name}\",{args_js});"));
            }
        }

        // Expression statement (e.g. `enemies.push({...})`, `trail.pop()`)
        let expr_js = self.compile_expr(s)?;
        if expr_js.contains('(') {
            return Some(format!("{expr_js};"));
        }
        None
    }

    fn compile_assign_target(&self, lhs: &str) -> Option<String> {
        if lhs.contains("[].(") || lhs.contains("[]") {
            return None;
        }
        if is_valid_ident(lhs) {
            return self.resolve_ident(lhs);
        }
        // Parse dotted/bracketed target like `player.x` or `options[oi].x`
        let tokens = tokenize_expr(lhs)?;
        let mut parser = ExprParser {
            tokens: &tokens,
            pos: 0,
            compiler: self,
        };
        let js = parser.parse_postfix(true)?;
        if parser.pos != tokens.len() {
            return None;
        }
        Some(js)
    }

    fn compile_expr(&self, expr: &str) -> Option<String> {
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return None;
        }
        // Inline Rune filter lambda: `beams.filter it.dead != true`
        if let Some((recv, body)) = split_inline_filter(trimmed) {
            let recv_js = self.compile_expr(recv)?;
            let mut lambda_scope = HashSet::new();
            lambda_scope.insert("it".to_string());
            let sub = ActionCompiler {
                state_keys: self.state_keys,
                derived_keys: self.derived_keys,
                action_names: self.action_names,
                locals: self.locals.clone(),
                implicit_state: self.implicit_state.clone(),
                loop_vars: {
                    let mut v = self.loop_vars.clone();
                    v.push(lambda_scope);
                    v
                },
                loop_counter: self.loop_counter,
            };
            let body_js = sub.compile_expr(body)?;
            return Some(format!("({recv_js}).filter((it)=>({body_js}))"));
        }

        let tokens = tokenize_expr(trimmed)?;
        let mut parser = ExprParser {
            tokens: &tokens,
            pos: 0,
            compiler: self,
        };
        let js = parser.parse_ternary()?;
        if parser.pos != tokens.len() {
            return None;
        }
        Some(js)
    }
}

fn compile_action(
    def: &ActionDefinition,
    state_keys: &HashSet<String>,
    derived_keys: &HashSet<String>,
    action_names: &HashSet<String>,
) -> Option<String> {
    let mut compiler = ActionCompiler {
        state_keys,
        derived_keys,
        action_names,
        locals: HashSet::new(),
        implicit_state: HashSet::new(),
        loop_vars: Vec::new(),
        loop_counter: 0,
    };
    for param in &def.params {
        if !is_safe_js_local(param) {
            return None;
        }
        compiler.locals.insert(param.clone());
    }
    compiler.collect_implicit_state(&def.steps)?;

    let mut prologue = String::new();
    for param in &def.params {
        prologue.push_str(&format!("let {param}=L[\"{param}\"];"));
    }
    let body = compiler.compile_steps(&def.steps)?;
    Some(format!("function(S,L,R){{{prologue}{body}R.v();}}"))
}

fn split_assignment(s: &str) -> Option<(&str, &str, &str)> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => in_str = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let prev = if i > 0 { bytes[i - 1] } else { 0 };
                let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
                if matches!(prev, b'+' | b'-' | b'*' | b'/') && next != b'=' {
                    return Some((&s[..i - 1], &s[i - 1..=i], &s[i + 1..]));
                }
                if !matches!(prev, b'=' | b'!' | b'<' | b'>') && next != b'=' {
                    return Some((&s[..i], "=", &s[i + 1..]));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_inline_filter(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(".filter ")?;
    let recv = s[..idx].trim();
    let body = s[idx + 8..].trim();
    if is_valid_ident(recv) && !body.starts_with('(') {
        Some((recv, body))
    } else {
        None
    }
}

fn split_top_level_commas(s: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str: Option<u8> = None;
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => in_str = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if depth != 0 || in_str.is_some() {
        return None;
    }
    parts.push(&s[start..]);
    Some(parts)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(String),
    Str(String),
    Ident(String),
    Op(String),
    Punct(char),
}

fn tokenize_expr(src: &str) -> Option<Vec<Tok>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            let q = c;
            let mut buf = String::new();
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    match chars[i + 1] {
                        'n' => { buf.push('\n'); i += 2; }
                        'r' => { buf.push('\r'); i += 2; }
                        't' => { buf.push('\t'); i += 2; }
                        '0' => { buf.push('\0'); i += 2; }
                        '\\' => { buf.push('\\'); i += 2; }
                        '"' => { buf.push('"'); i += 2; }
                        '\'' => { buf.push('\''); i += 2; }
                        '/' => { buf.push('/'); i += 2; }
                        'u' if i + 5 < chars.len() => {
                            let hex: String = chars[i + 2..i + 6].iter().collect();
                            let code = u32::from_str_radix(&hex, 16).ok()?;
                            let ch = char::from_u32(code)?;
                            buf.push(ch);
                            i += 6;
                        }
                        'x' if i + 3 < chars.len() => {
                            let hex: String = chars[i + 2..i + 4].iter().collect();
                            let code = u32::from_str_radix(&hex, 16).ok()?;
                            let ch = char::from_u32(code)?;
                            buf.push(ch);
                            i += 4;
                        }
                        _ => return None,
                    }
                } else if chars[i] == q {
                    closed = true;
                    i += 1;
                    break;
                } else {
                    buf.push(chars[i]);
                    i += 1;
                }
            }
            if !closed {
                return None;
            }
            tokens.push(Tok::Str(buf));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num: String = chars[start..i].iter().collect();
            if num.parse::<f64>().is_err() {
                return None;
            }
            tokens.push(Tok::Num(num));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            let id: String = chars[start..i].iter().collect();
            match id.as_str() {
                "and" => tokens.push(Tok::Op("&&".into())),
                "or" => tokens.push(Tok::Op("||".into())),
                "not" => tokens.push(Tok::Op("!".into())),
                _ => tokens.push(Tok::Ident(id)),
            }
            continue;
        }
        // Multi-char operators
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        let three: String = chars[i..(i + 3).min(chars.len())].iter().collect();
        if three == "===" || three == "!==" {
            tokens.push(Tok::Op(three));
            i += 3;
            continue;
        }
        if matches!(two.as_str(), "==" | "!=" | "<=" | ">=" | "&&" | "||" | "??") {
            tokens.push(Tok::Op(two));
            i += 2;
            continue;
        }
        if matches!(c, '+' | '-' | '*' | '/' | '%' | '<' | '>' | '!') {
            tokens.push(Tok::Op(c.to_string()));
            i += 1;
            continue;
        }
        if matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' | '?' | '.') {
            tokens.push(Tok::Punct(c));
            i += 1;
            continue;
        }
        return None;
    }
    Some(tokens)
}

struct ExprParser<'a, 'b> {
    tokens: &'a [Tok],
    pos: usize,
    compiler: &'a ActionCompiler<'b>,
}

impl<'a, 'b> ExprParser<'a, 'b> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn eat_punct(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Punct(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Op(s)) if s == op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_ternary(&mut self) -> Option<String> {
        let cond = self.parse_nullish()?;
        if self.eat_punct('?') {
            let then_e = self.parse_ternary()?;
            if !self.eat_punct(':') {
                return None;
            }
            let else_e = self.parse_ternary()?;
            return Some(format!("(({cond})?({then_e}):({else_e}))"));
        }
        Some(cond)
    }

    fn parse_nullish(&mut self) -> Option<String> {
        let mut lhs = self.parse_or()?;
        while self.eat_op("??") {
            let rhs = self.parse_or()?;
            lhs = format!("(({lhs})??({rhs}))");
        }
        Some(lhs)
    }

    fn parse_or(&mut self) -> Option<String> {
        let mut lhs = self.parse_and()?;
        while self.eat_op("||") {
            let rhs = self.parse_and()?;
            lhs = format!("(({lhs})||({rhs}))");
        }
        Some(lhs)
    }

    fn parse_and(&mut self) -> Option<String> {
        let mut lhs = self.parse_equality()?;
        while self.eat_op("&&") {
            let rhs = self.parse_equality()?;
            lhs = format!("(({lhs})&&({rhs}))");
        }
        Some(lhs)
    }

    fn parse_equality(&mut self) -> Option<String> {
        let mut lhs = self.parse_compare()?;
        loop {
            if self.eat_op("==") {
                let rhs = self.parse_compare()?;
                lhs = format!("R.eq({lhs},{rhs})");
            } else if self.eat_op("!=") {
                let rhs = self.parse_compare()?;
                lhs = format!("(!R.eq({lhs},{rhs}))");
            } else if self.eat_op("===") {
                let rhs = self.parse_compare()?;
                lhs = format!("R.seq({lhs},{rhs})");
            } else if self.eat_op("!==") {
                let rhs = self.parse_compare()?;
                lhs = format!("(!R.seq({lhs},{rhs}))");
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_compare(&mut self) -> Option<String> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(s)) if matches!(s.as_str(), "<" | ">" | "<=" | ">=") => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_add()?;
            lhs = format!("(({lhs}){op}({rhs}))");
        }
        Some(lhs)
    }

    fn parse_add(&mut self) -> Option<String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(s)) if s == "+" || s == "-" => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = format!("(({lhs}){op}({rhs}))");
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(s)) if matches!(s.as_str(), "*" | "/" | "%") => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = format!("(({lhs}){op}({rhs}))");
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<String> {
        if self.eat_op("!") {
            let e = self.parse_unary()?;
            return Some(format!("(!({e}))"));
        }
        if self.eat_op("-") {
            let e = self.parse_unary()?;
            return Some(format!("(-({e}))"));
        }
        self.parse_postfix(false)
    }

    fn parse_postfix(&mut self, lvalue_only: bool) -> Option<String> {
        let mut base = self.parse_primary()?;
        loop {
            if self.eat_punct('.') {
                let prop = match self.peek()? {
                    Tok::Ident(id) => id.clone(),
                    _ => return None,
                };
                if matches!(prop.as_str(), "__proto__" | "constructor" | "prototype") {
                    return None;
                }
                self.pos += 1;
                if !lvalue_only && self.eat_punct('(') {
                    if !SAFE_METHODS.contains(&prop.as_str()) {
                        return None;
                    }
                    let args = self.parse_arg_list()?;
                    base = format!("({base}).{prop}({args})");
                } else if lvalue_only {
                    base = format!("{base}.{prop}");
                } else {
                    base = format!("{base}?.{prop}");
                }
            } else if self.eat_punct('[') {
                let idx = self.parse_ternary()?;
                if !self.eat_punct(']') {
                    return None;
                }
                base = format!("{base}[{idx}]");
            } else {
                break;
            }
        }
        Some(base)
    }

    fn parse_arg_list(&mut self) -> Option<String> {
        let mut args = Vec::new();
        if self.eat_punct(')') {
            return Some(String::new());
        }
        loop {
            args.push(self.parse_ternary()?);
            if self.eat_punct(',') {
                continue;
            }
            if self.eat_punct(')') {
                break;
            }
            return None;
        }
        Some(args.join(","))
    }

    fn parse_primary(&mut self) -> Option<String> {
        let tok = self.peek()?.clone();
        match tok {
            Tok::Num(n) => {
                self.pos += 1;
                Some(n)
            }
            Tok::Str(s) => {
                self.pos += 1;
                Some(serde_json::to_string(&s).ok()?)
            }
            Tok::Ident(id) => {
                self.pos += 1;
                match id.as_str() {
                    "true" | "false" | "null" => Some(id),
                    "partition" | "partial" if matches!(self.peek(), Some(Tok::Punct('.'))) => {
                        self.pos += 1;
                        let method = match self.peek().cloned() {
                            Some(Tok::Ident(m)) => {
                                self.pos += 1;
                                m
                            }
                            _ => return None,
                        };
                        if !matches!(
                            method.as_str(),
                            "loaded"
                                | "loading"
                                | "status"
                                | "error"
                                | "label"
                                | "list"
                                | "active"
                                | "data"
                        ) || !self.eat_punct('(')
                        {
                            return None;
                        }
                        let args = self.parse_arg_list()?;
                        Some(format!("R.p.{method}({args})"))
                    }
                    _ => {
                        if self.eat_punct('(') {
                            let args = self.parse_arg_list()?;
                            if CORE_FUNCS.contains(&id.as_str()) {
                                return Some(format!("R.f.{id}({args})"));
                            }
                            return None;
                        }
                        self.compiler.resolve_ident(&id)
                    }
                }
            }
            Tok::Punct('(') => {
                self.pos += 1;
                let e = self.parse_ternary()?;
                if !self.eat_punct(')') {
                    return None;
                }
                Some(format!("({e})"))
            }
            Tok::Punct('[') => {
                self.pos += 1;
                let mut items = Vec::new();
                if !self.eat_punct(']') {
                    loop {
                        items.push(self.parse_ternary()?);
                        if self.eat_punct(',') {
                            if self.eat_punct(']') {
                                break;
                            }
                            continue;
                        }
                        if self.eat_punct(']') {
                            break;
                        }
                        return None;
                    }
                }
                Some(format!("[{}]", items.join(",")))
            }
            Tok::Punct('{') => {
                self.pos += 1;
                let mut pairs = Vec::new();
                if !self.eat_punct('}') {
                    loop {
                        let key = match self.peek()? {
                            Tok::Str(s) => {
                                let k = serde_json::to_string(s).ok()?;
                                self.pos += 1;
                                k
                            }
                            Tok::Ident(id) => {
                                let k = serde_json::to_string(id).ok()?;
                                self.pos += 1;
                                k
                            }
                            _ => return None,
                        };
                        if !self.eat_punct(':') {
                            return None;
                        }
                        let val = self.parse_ternary()?;
                        pairs.push(format!("{key}:{val}"));
                        if self.eat_punct(',') {
                            if self.eat_punct('}') {
                                break;
                            }
                            continue;
                        }
                        if self.eat_punct('}') {
                            break;
                        }
                        return None;
                    }
                }
                Some(format!("{{{}}}", pairs.join(",")))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::rune_web::parser::parse_rune_web_frontend;
    use crate::rune_parser::parse_rune;

    #[test]
    fn bare_assignments_in_compiled_actions_write_shared_state() {
        let doc = parse_rune(
            r#"
@Page/game
logic = main
view:
    div ""

@Logic/main
state:
    shown = false
action build(active):
    slots = [1, 2]
    wheel = {"items": slots, "active": active}
action show:
    call build true
    shown = wheel.active
"#,
        )
        .unwrap();
        let frontend = parse_rune_web_frontend(&doc, "game").unwrap();
        let compiled = compile_actions_js(&frontend.logic_definitions["main"]);
        assert!(compiled.contains("let active=L[\"active\"];"), "{compiled}");
        let slots = "(Object.prototype.hasOwnProperty.call(L,\"slots\")?L:S).slots";
        let wheel = "(Object.prototype.hasOwnProperty.call(L,\"wheel\")?L:S).wheel";
        assert!(compiled.contains(&format!("{slots}=[1,2];")), "{compiled}");
        assert!(
            compiled.contains(&format!("{wheel}={{\"items\":{slots},\"active\":active}};")),
            "{compiled}"
        );
        // Actions that only read dynamically introduced state still use the interpreter.
        assert!(!compiled.contains("\"show\":function"), "{compiled}");
    }

    #[test]
    fn compiles_standard_game_actions_and_respects_aot_disabled() {
        let src = r#"#!RUNE
@Page/game
logic = main
view:
    div ""

@Logic/main
state:
    x = 10
    items = []
action step(input):
    x = x + 1
    if input.right:
        items.push({ "x": x })
    items = items.filter it.x > 5
"#;
        let doc = parse_rune(src).unwrap();
        let fe = parse_rune_web_frontend(&doc, "game").unwrap();
        let logic = &fe.logic_definitions["main"];
        let compiled = compile_actions_js(logic);
        assert!(compiled.contains("\"step\":function(S,L,R)"), "{compiled}");
        assert!(compiled.contains("S.x=((S.x)+(1));"), "{compiled}");
        assert!(
            compiled.contains("(S.items).filter((it)=>(((it?.x)>(5))))"),
            "{compiled}"
        );

        let disabled_src = src.replace("@Logic/main", "@Logic/main\naot = disabled");
        let doc2 = parse_rune(&disabled_src).unwrap();
        let fe2 = parse_rune_web_frontend(&doc2, "game").unwrap();
        assert_eq!(compile_actions_js(&fe2.logic_definitions["main"]), "{}");
    }
}
