//! Lower expressions directly into Rust. Precedence follows the scalar compiler.
//! Record and array operations keep references, including across action calls.
use super::super::expression::{tokenize, Token};
use super::{variable, Names};
use anyhow::{bail, ensure, Context, Result};

pub(super) fn compile(source: &str, locals: &Names, roots: &mut Names) -> Result<String> {
    let tokens = tokenize(source.trim())?;
    let mut p = Parser {
        tokens: &tokens,
        locals,
        roots,
        depth: 0,
    };
    let value = p.expr(0)?;
    ensure!(
        p.tokens.is_empty(),
        "unexpected token {:?}",
        p.tokens.first()
    );
    Ok(value)
}

struct Parser<'a> {
    tokens: &'a [Token],
    locals: &'a Names,
    roots: &'a mut Names,
    depth: usize,
}
impl Parser<'_> {
    fn next(&mut self) -> Result<Token> {
        let (token, rest) = self.tokens.split_first().context("missing operand")?;
        self.tokens = rest;
        Ok(token.clone())
    }
    fn eat(&mut self, s: &str) -> bool {
        if matches!(self.tokens.first(),Some(Token::Symbol(x)) if x==s) {
            self.tokens = &self.tokens[1..];
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        ensure!(self.eat(s), "expected {s}");
        Ok(())
    }
    fn list(&mut self, end: &str) -> Result<Vec<String>> {
        let mut args = vec![];
        while !self.eat(end) {
            args.push(self.expr(0)?);
            if !self.eat(",") {
                self.expect(end)?;
                break;
            }
        }
        Ok(args)
    }
    fn expr(&mut self, min: u8) -> Result<String> {
        self.depth += 1;
        ensure!(self.depth <= 64, "expression nesting exceeds 64");
        let mut a = match self.next()? {
            Token::Number(n) => format!("V::N({n})"),
            Token::String(s) => format!("V::text({s:?})"),
            Token::Name(n) if n == "true" || n == "false" => format!("V::B({n})"),
            Token::Name(n) if n == "null" => "V::Nil".into(),
            Token::Name(n) if self.eat("(") => builtin(&n, &self.list(")")?)?,
            Token::Name(n) => format!("{}.clone()", variable(&n, self.locals, self.roots)?),
            Token::Symbol(op) if op == "(" => {
                let v = self.expr(0)?;
                self.expect(")")?;
                v
            }
            Token::Symbol(op) if op == "!" => format!("V::B(!({}).truth())", self.expr(8)?),
            Token::Symbol(op) if op == "-" => format!("V::N(-({}).num())", self.expr(8)?),
            Token::Symbol(op) if op == "[" => {
                format!("V::array(vec![{}])", self.list("]")?.join(","))
            }
            Token::Symbol(op) if op == "{" => {
                let mut fields = vec![];
                while !self.eat("}") {
                    let (Token::String(key) | Token::Name(key)) = self.next()? else {
                        bail!("expected record field")
                    };
                    self.expect(":")?;
                    fields.push(format!("({key:?},{})", self.expr(0)?));
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                format!("V::object([{}])", fields.join(","))
            }
            token => bail!("unexpected operand {token:?}"),
        };
        loop {
            if self.eat(".") {
                let Token::Name(name) = self.next()? else {
                    bail!("expected field")
                };
                if self.eat("(") {
                    ensure!(name == "slice", "unsupported method {name}");
                    let start = self.expr(0)?;
                    self.expect(")")?;
                    a = format!("({a}).slice({start})?");
                } else {
                    a = format!("({a}).get({name:?})")
                }
                continue;
            }
            if self.eat("[") {
                let i = self.expr(0)?;
                self.expect("]")?;
                a = format!("({a}).at({i})");
                continue;
            }
            if min == 0 && self.eat("?") {
                let yes = self.expr(0)?;
                self.expect(":")?;
                let no = self.expr(0)?;
                a = format!("(if ({a}).truth() {{{yes}}} else {{{no}}})");
                break;
            }
            let Some(Token::Symbol(op)) = self.tokens.first() else {
                break;
            };
            let priority = match op.as_str() {
                "||" => 1,
                "&&" => 2,
                "==" | "!=" => 3,
                "<" | ">" | "<=" | ">=" => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                _ => break,
            };
            if priority < min {
                break;
            }
            let op = op.clone();
            self.next()?;
            let b = self.expr(priority + 1)?;
            a = binary(&a, &op, &b)?;
        }
        self.depth -= 1;
        Ok(a)
    }
}
pub(super) fn binary(a: &str, op: &str, b: &str) -> Result<String> {
    Ok(match op {
        "+" => format!("({a}).plus({b})"),
        "-" | "*" | "/" | "%" => format!("V::N(({a}).num() {op} ({b}).num())"),
        "&&" | "||" => format!("V::B(({a}).truth() {op} ({b}).truth())"),
        "==" => format!("V::B(({a}).same(&({b})))"),
        "!=" => format!("V::B(!({a}).same(&({b})))"),
        "<" | ">" | "<=" | ">=" => format!("V::B(({a}).num() {op} ({b}).num())"),
        _ => bail!("unsupported operator {op}"),
    })
}
fn builtin(name: &str, args: &[String]) -> Result<String> {
    Ok(match (name, args) {
        ("abs" | "floor" | "ceil", [v]) => format!("V::N(({v}).num().{name}())"),
        ("sin" | "cos", [v]) => format!("V::N(({v}).num().to_radians().{name}())"),
        ("min" | "max", [a, b]) => format!("V::N(({a}).num().{name}(({b}).num()))"),
        ("clamp", [v, lo, hi]) => format!("V::N(({v}).num().max(({lo}).num()).min(({hi}).num()))"),
        ("range", [end]) => format!("V::range(V::N(0.),{end},V::N(1.))?"),
        ("range", [a, b]) => format!("V::range({a},{b},V::N(1.))?"),
        ("range", [a, b, c]) => format!("V::range({a},{b},{c})?"),
        ("entity_group", []) => "V::array(vec![])".into(),
        ("entity_group", [v]) => v.clone(),
        ("nearby", [a, p, r]) => format!("({a}).nearby({p},{r})?"),
        ("side_level", [a, b, opt]) => format!("V::level({a},{b},{opt})?"),
        ("voxel_world", [x, y, z, m, ..]) if args.len() <= 5 => {
            format!("V::make_world({x},{y},{z},{m})?")
        }
        ("voxel_get", [w, x, y, z]) => format!(
            "V::N(({w}).world()?.borrow().get(({x}).num(),({y}).num(),({z}).num())? as f64)"
        ),
        ("voxel_fill", [w, a, b, c]) => format!("({w}).fill({a},{b},{c})?"),
        ("voxel_move", [w, p, x, y, j, opt]) => format!("({w}).movement({p},{x},{y},{j},{opt})?"),
        _ => bail!(
            "unsupported function or argument count: {name}/{}",
            args.len()
        ),
    })
}
