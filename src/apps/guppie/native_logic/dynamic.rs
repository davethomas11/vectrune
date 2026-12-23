//! AOT backend for dynamic 3D records. Only explicitly opted-in games enter
//! this module. Typed games continue to use the scalar and model fast paths.
mod expr;
use super::{
    assignment, expression_list, identifier, push_arguments, ActionStep, CompiledLogic,
    LogicDefinition, RuneDocument,
};
use crate::rune_ast::Section;
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;
type Names = BTreeSet<String>;

fn variable(name: &str, locals: &Names, roots: &mut Names) -> Result<String> {
    ensure!(identifier(name), "invalid variable {name}");
    if locals.contains(name) {
        Ok(format!("v_{name}"))
    } else {
        roots.insert(name.into());
        Ok(format!("self.v_{name}"))
    }
}

struct Emitter<'a> {
    logic: &'a LogicDefinition,
    roots: Names,
    written: Names,
}

impl Emitter<'_> {
    fn expr(&mut self, source: &str, locals: &Names) -> Result<String> {
        expr::compile(source, locals, &mut self.roots)
            .with_context(|| format!("expression {source}"))
    }
    fn statement(&mut self, raw: &str, locals: &mut Names) -> Result<String> {
        if raw.starts_with('#') || raw.is_empty() {
            return Ok(String::new());
        }
        if let Some(condition) = raw.strip_prefix("stop when ") {
            return Ok(format!(
                "if ({}).truth() {{return Ok(());}}",
                self.expr(condition, locals)?
            ));
        }
        if let Some(call) = raw.strip_prefix("call ") {
            let (name, params) = call.split_once(' ').unwrap_or((call, ""));
            let action = self
                .logic
                .actions
                .get(name)
                .with_context(|| format!("unknown action {name}"))?;
            let mut args = expression_list(params)?
                .into_iter()
                .map(|arg| self.expr(arg, locals))
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                args.len() <= action.params.len(),
                "too many arguments to {name}"
            );
            args.resize(action.params.len(), "V::Nil".into());
            return Ok(format!("self.run_{name}(depth+1,{})?;", args.join(",")));
        }
        if matches!(raw, "music.stop" | "music.pause" | "music.resume") {
            return Ok(format!(
                "self.f_audio_events.push({:?}.into());",
                format!("{raw}\0")
            ));
        }
        for op in ["sound.play", "music.play"] {
            if let Some(key) = raw.strip_prefix(op).and_then(|s| s.strip_prefix(' ')) {
                let asset = self.expr(key, locals)?;
                return Ok(format!(
                    "self.f_audio_events.push(format!(\"{op}\\0{{}}\",({asset}).string()));"
                ));
            }
        }
        if let Some((target, arg)) = push_arguments(raw)? {
            return Ok(format!(
                "({}).push({})?;",
                self.expr(target, locals)?,
                self.expr(arg, locals)?
            ));
        }
        let declaration = raw
            .strip_prefix("local ")
            .or_else(|| raw.strip_prefix("let "));
        let (target, op, rhs) =
            assignment(declaration.unwrap_or(raw)).context("expected assignment")?;
        let mut value = if let Some((list, filter)) =
            rhs.strip_suffix(')').and_then(|s| s.split_once(".filter("))
        {
            let (name, pred) = filter.split_once("=>").context("invalid filter")?;
            let name = name.trim();
            ensure!(identifier(name), "invalid filter argument");
            let mut inner = locals.clone();
            inner.insert(name.into());
            let pred = self.expr(pred, &inner)?;
            let list = self.expr(list, locals)?;
            format!("{{let mut kept=Vec::new();for v_{name} in ({list}).items()? {{if ({pred}).truth(){{kept.push(v_{name});}}}}V::array(kept)}}")
        } else {
            self.expr(rhs, locals)?
        };
        if declaration.is_some() {
            ensure!(
                identifier(target) && op == "=" && locals.insert(target.into()),
                "invalid local {target}"
            );
            return Ok(format!("let mut v_{target}={value};"));
        }
        if op != "=" {
            value = expr::binary(&self.expr(target, locals)?, &op[..1], &value)?
        }
        if let Some((base, index)) = target.strip_suffix(']').and_then(|v| v.split_once('[')) {
            return Ok(format!(
                "({}).set(&({}).string(),{value})?;",
                self.expr(base, locals)?,
                self.expr(index, locals)?
            ));
        }
        if let Some((base, key)) = target.rsplit_once('.') {
            ensure!(identifier(key), "invalid property");
            return Ok(format!(
                "({}).set({key:?},{value})?;",
                self.expr(base, locals)?
            ));
        }
        if !locals.contains(target) {
            self.written.insert(target.into());
        }
        Ok(format!(
            "{}={value};",
            variable(target, locals, &mut self.roots)?
        ))
    }
    fn block(&mut self, steps: &[ActionStep], mut locals: Names) -> Result<String> {
        let mut out = String::new();
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    out += &self
                        .statement(raw.trim(), &mut locals)
                        .with_context(|| format!("statement {raw}"))?
                }
                ActionStep::Conditional {
                    condition,
                    steps,
                    else_branches,
                    else_steps,
                } => {
                    out += &format!(
                        "if ({}).truth(){{{}}}",
                        self.expr(condition, &locals)?,
                        self.block(steps, locals.clone())?
                    );
                    for branch in else_branches {
                        out += &format!(
                            "else if ({}).truth(){{{}}}",
                            self.expr(&branch.condition, &locals)?,
                            self.block(&branch.steps, locals.clone())?
                        );
                    }
                    if !else_steps.is_empty() {
                        out += &format!("else{{{}}}", self.block(else_steps, locals.clone())?)
                    }
                }
                ActionStep::ForLoop {
                    item_name,
                    index_name,
                    collection,
                    steps,
                } => {
                    ensure!(
                        identifier(item_name) && index_name.is_none(),
                        "expected a single loop variable"
                    );
                    let mut inner = locals.clone();
                    inner.insert(item_name.clone());
                    out += &format!(
                        "for mut v_{item_name} in ({}).items()?{{{}}}",
                        self.expr(collection, &locals)?,
                        self.block(steps, inner)?
                    );
                }
                ActionStep::Match { .. } => bail!("match is unsupported in dynamic native actions"),
            }
            out.push('\n');
        }
        Ok(out)
    }
    fn functions(&mut self) -> Result<String> {
        let mut source = String::new();
        for name in self.logic.actions.keys().collect::<BTreeSet<_>>() {
            let a = &self.logic.actions[name];
            ensure!(
                identifier(name) && a.params.iter().all(|p| identifier(p)),
                "invalid action name or parameter"
            );
            let params = a
                .params
                .iter()
                .map(|p| format!(",mut v_{p}:V"))
                .collect::<String>();
            let body = self
                .block(&a.steps, a.params.iter().cloned().collect())
                .with_context(|| format!("action {name}"))?;
            source += &format!(
                r#"
fn run_{name}(&mut self, depth:u16{params}) -> Result<(),String> {{
    if depth > 64 {{return Err("action call depth exceeded".into())}}
    {body}
    Ok(())
}}
"#
            );
        }
        for name in &self.roots {
            ensure!(
                self.written.contains(name) || self.logic.state.contains_key(name),
                "undeclared variable {name}"
            );
        }
        Ok(source)
    }
}

// Existing rendering, display, save and audio adapters use typed Rust fields.
// Only materialize the data they consume. Worlds remain shared across swaps.
#[derive(Default)]
struct Projection {
    types: String,
    fields: String,
    initial: String,
    sync: String,
    restore: String,
}
impl Projection {
    fn record(
        &mut self,
        value: &serde_json::Value,
        path: &str,
        src: &str,
        dst: &str,
        persist: bool,
    ) -> Result<String> {
        let mut fields = String::new();
        for (key, item) in value.as_object().context("expected record")? {
            ensure!(identifier(key), "invalid field {key}");
            let field = format!("{dst}.f_{key}");
            let get = format!("{src}.get({key:?})");
            let kind = if item.is_object() {
                self.record(item, &format!("{path}.{key}"), &get, &field, persist)?
            } else {
                let (kind, read, write) = match item {
                    serde_json::Value::Bool(_) => ("bool", "truth", format!("V::B({field})")),
                    serde_json::Value::Number(_) => ("f64", "num", format!("V::N({field})")),
                    serde_json::Value::String(_) => {
                        ("String", "string", format!("V::text(&{field})"))
                    }
                    _ => bail!("unsupported field {path}.{key}"),
                };
                self.sync += &format!("{field}={get}.{read}();\n");
                if persist {
                    self.restore += &format!("{src}.set({key:?},{write})?;\n");
                }
                kind.to_string()
            };
            fields += &format!("f_{key}:{kind},");
        }
        let ty = format!("Record{}", self.types.len());
        self.types += &format!("#[derive(Default)]struct {ty}{{{fields}}}\n");
        Ok(ty)
    }
    fn field(&mut self, key: &str, ty: &str, assign: &str) {
        self.fields += &format!("f_{key}:{ty},\n");
        self.sync += assign;
        self.sync.push('\n');
    }
}
pub(crate) fn generate(
    doc: &RuneDocument,
    scene: &Section,
    name: &str,
    metadata: &CompiledLogic,
) -> Result<String> {
    let logic = super::parse_game_logic(doc, name)?;
    let mut compiler = Emitter {
        logic: &logic,
        roots: logic.state.keys().cloned().collect(),
        written: Names::new(),
    };
    let functions = compiler.functions()?;
    let mut p = Projection::default();
    let camera = scene.kv["camera"].as_str().context("missing camera")?;
    let persistence = scene
        .kv
        .get("persistence")
        .map(|v| v.to_json())
        .unwrap_or_default();
    let saved = persistence["state"].as_str();
    ensure!(
        !scene.kv.contains_key("lights"),
        "dynamic native scenes do not support light collections"
    );
    // Only copy scalars referenced by the renderer. All other state stays
    // in the compiled actions' slots, including scratch strings and timers.
    let mut displayed = Names::from(["level_map".to_owned()]);
    if let Some(ui) = scene.kv.get("ui").and_then(|v| v.as_str()) {
        let ui = doc
            .sections
            .iter()
            .find(|s| s.path == ["UI", ui])
            .context("missing scene UI")?;
        for row in ui.series.get("bindings").into_iter().flatten() {
            let (_, path) = row
                .as_str()
                .and_then(|s| s.split_once('='))
                .context("invalid UI binding")?;
            displayed.insert(path.trim().to_owned());
        }
    }
    for key in &compiler.roots {
        ensure!(identifier(key), "invalid state key");
        p.fields += &format!("v_{key}:V,\n");
        let Some(value) = metadata.structured.get(key) else {
            continue;
        };
        let src = format!("self.v_{key}");
        let dst = format!("self.f_{key}");
        let json = serde_json::to_string(value)?;
        p.initial +=
            &format!("state.v_{key}=V::from_json(serde_json::from_str({json:?}).unwrap());\n");
        if metadata.voxel_worlds.contains(key) {
            p.field(
                key,
                "Option<compiled_values::World>",
                &format!("{dst}=if matches!({src},V::Nil){{None}}else{{Some({src}.world()?)}};"),
            );
        } else if metadata.dynamic_collections.contains(key) {
            p.field(
                key,
                "Vec<compiled_values::Instance>",
                &format!("{src}.project(&mut {dst})?;"),
            );
        } else if metadata.host_records.contains(key) {
            p.field(
                key,
                "Option<shared_record::SharedRecord>",
                &format!("{dst}={src}.model()?;"),
            );
        } else if key == camera || Some(key.as_str()) == saved {
            let ty = p.record(value, key, &src, &dst, Some(key.as_str()) == saved)?;
            p.field(key, &ty, "");
        } else if displayed.contains(key) && metadata.state.contains_key(key) {
            let (ty, method) = if value.is_boolean() {
                ("bool", "truth")
            } else if value.is_string() {
                ("String", "string")
            } else {
                ("f64", "num")
            };
            let assign = if value.is_string() {
                format!("{src}.copy_text(&mut {dst})?;")
            } else {
                format!("{dst}={src}.{method}();")
            };
            p.field(key, ty, &assign);
        }
    }
    let mut wrappers = String::new();
    for (action, params) in &metadata.actions {
        let (arg, pass) = if params.is_empty() {
            ("", "")
        } else if params == &["input"] {
            (
                ",input:&std::collections::BTreeMap<String,bool>",
                ",V::input(input)",
            )
        } else {
            continue;
        };
        let before = if action == "initialize" {
            &p.restore
        } else {
            ""
        };
        wrappers += &format!(
            r#"
fn a_{action}(&mut self{arg}) {{
    self.f_collection_error = (|| -> Result<(),String> {{
        {before}
        self.run_{action}(0{pass})?;
        self.project()
    }})().err();
}}
"#
        );
    }
    let maps = serde_json::to_string(&super::native_sidemaps::compile_values(doc)?)?;
    let (voxel, side) = super::engine_3d_specifics::engine_modules(true, true, Some(maps));
    let runtime = include_str!("../../../../runtime/guppie/compiled_values.rs");
    let Projection {
        types,
        fields,
        initial,
        sync,
        ..
    } = p;
    Ok(format!(
        r#"
{voxel}
{side}
mod compiled_values {{ {runtime} }}
use compiled_values::V;
{types}
#[derive(Default)]
struct DynamicState {{
    f_audio_events: Vec<String>, f_collection_error: Option<String>,
    {fields}
}}
struct State {{ inner: DynamicState }}
impl std::ops::Deref for State {{type Target=DynamicState; fn deref(&self)->&DynamicState{{&self.inner}}}}
impl std::ops::DerefMut for State {{fn deref_mut(&mut self)->&mut DynamicState{{&mut self.inner}}}}
impl Default for State {{
    fn default()->Self {{
        let mut state=State{{inner:DynamicState::default()}};
        {initial}
        state.project().expect("validated initial scene");
        state
    }}
}}
#[allow(unused_mut, unused_variables, unreachable_code)]
impl DynamicState {{
    fn project(&mut self)->Result<(),String>{{{sync}Ok(())}}
    {functions}
    {wrappers}
}}
"#
    ))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::apps::guppie::{dynamic_scene, native_3d, native_scene};
    use crate::rune_parser::load_rune_document_from_path;
    use std::{fs, path::Path, process::Command};

    fn cases(doc: &RuneDocument, metadata: &CompiledLogic) -> Result<String> {
        let mut functions = String::new();
        let mut calls = String::new();
        let mut count = 0;
        let mut checks = 0;
        for case in doc.sections.iter().filter(|s| s.path[0] == "Test") {
            let label = case.path.join("/");
            let mut body = String::new();
            for block in ["setup", "run"] {
                for step in case.series.get(block).into_iter().flatten() {
                    let raw = step.as_str().context("expected test step")?.trim();
                    if let Some(call) = raw.strip_prefix("invoke ") {
                        let (name, raw_args) = call.split_once(' ').unwrap_or((call, ""));
                        let args = if raw_args.is_empty() {
                            ""
                        } else {
                            raw_args
                                .strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                                .unwrap_or(raw_args)
                        };
                        let mut args = expression_list(args)?
                            .iter()
                            .map(|s| expr::compile(s, &Names::new(), &mut Names::new()))
                            .collect::<Result<Vec<_>>>()?;
                        let params = metadata
                            .actions
                            .get(name)
                            .context("missing fixture action")?;
                        ensure!(
                            args.len() <= params.len(),
                            "extra test arguments for {name}"
                        );
                        args.resize(params.len(), "V::Nil".into());
                        body += &format!("self.run_{name}(0,{})?;\n", args.join(","));
                    } else if let Some(assertion) = raw.strip_prefix("assert ") {
                        checks += 1;
                        let check = expr::compile(
                            &assertion.replace("state.", ""),
                            &Names::new(),
                            &mut Names::new(),
                        )?;
                        body += &format!(
                            "assert!(({check}).truth(), \"{{}}\", {:?});\n",
                            format!("{label}: {raw}")
                        );
                    } else if !raw.is_empty() && !raw.starts_with('#') {
                        bail!("unexpected step {raw}")
                    }
                }
            }
            ensure!(!body.is_empty(), "missing steps: {label}");
            functions +=
                &format!("fn case_{count}(&mut self)->Result<(),String>{{{body}Ok(())}}\n");
            calls += &format!("State::default().case_{count}()?;\n");
            count += 1;
        }
        ensure!(
            count >= 49 && checks >= 469,
            "missing campaign cases or assertions"
        );
        Ok(format!("impl DynamicState{{{functions}}} fn campaign_cases()->Result<(),String>{{{calls}Ok(())}}"))
    }

    #[test]
    fn compiled_campaign_plays_and_restores_world() -> Result<()> {
        let mut doc = load_rune_document_from_path(Path::new(
            "examples/games/guppie/starfall/campaign.rune",
        ))?;
        // Reuse the campaign's existing logic fixtures, without importing
        // the Pixel 3D host or changing the game sources.
        for entry in fs::read_dir("examples/games/pixel-3d/starfall")? {
            let path = entry?.path();
            if path.to_string_lossy().ends_with(".test.rune") {
                let text = fs::read_to_string(path)?;
                let start = text.find("@Test/").context("missing test declaration")?;
                let tests = crate::rune_parser::parse_rune(&text[start..])?;
                doc.sections.extend(tests.sections);
            }
        }
        let scene = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "starfall"])
            .unwrap();
        let mut metadata = dynamic_scene::compile(&doc, scene, "starfall")?;
        metadata.checked = true;
        let cases = cases(&doc, &metadata)?;
        let source = generate(&doc, scene, "starfall", &metadata)?;
        let adapter = native_scene::compile(&doc, scene, &metadata)?.source;
        let bindings = native_3d::compile(&doc, scene, &metadata, [864., 540.])?.bindings;
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join("Cargo.toml"),
            r#"[package]
name="native_campaign"
version="0.1.0"
edition="2021"
[[bin]]
name="game"
path="main.rs"
[dependencies]
serde={version="1",features=["derive"]}
serde_json="1"
ryu-js="1"
"#,
        )?;
        fs::write(
            dir.path().join("main.rs"),
            format!(
                r#"
#![allow(dead_code,unused_parens)]
mod lifecycle {{ {} }}
mod host {{ {} }}
{source}
{adapter}
{bindings}
{cases}
{}"#,
                include_str!("../../../../runtime/guppie/native.rs"),
                include_str!("../../../../runtime/guppie/host.rs"),
                include_str!("../../../../tests/fixtures/guppie_campaign.rs")
            ),
        )?;
        let result = Command::new("cargo")
            .args(["run", "--offline", "--quiet"])
            .current_dir(dir.path())
            .output()?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    }
}
