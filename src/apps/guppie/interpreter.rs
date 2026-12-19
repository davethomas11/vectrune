//! In-process execution of the validated native Guppie logic profile.

use super::{
    native_bindings::state_value,
    native_logic::{self, CompiledLogic, Type},
    native_sidemaps,
};
use crate::{
    apps::rune_web::{
        ast::{ActionStep, ViewNode},
        jscodegen::JsCodegen,
        parser::{attach_action_sections, parse_logic_section},
    },
    rune_ast::RuneDocument,
};
use anyhow::{anyhow, ensure, Context, Result};
use rquickjs::{CaughtError, Context as JsContext, Runtime};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const EXECUTION_BUDGET: Duration = Duration::from_millis(250);

fn normalize_collection_calls(steps: &mut [ActionStep], collections: &BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some(args) = statement
                    .trim()
                    .strip_prefix("array.push(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    if let Some((name, value)) = args.split_once(',') {
                        if collections.contains(name.trim()) {
                            *statement = format!("{}.push({})", name.trim(), value.trim());
                        }
                    }
                }
                if let Some((target, op, value)) = native_logic::assignment(statement) {
                    if let Some((root, _)) = target.split_once('[') {
                        if collections.contains(root) && op != "=" {
                            let operator = &op[..1];
                            *statement = format!("{target} = {target} {operator} ({value})");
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
                normalize_collection_calls(steps, collections);
                for branch in else_branches {
                    normalize_collection_calls(&mut branch.steps, collections);
                }
                normalize_collection_calls(else_steps, collections);
            }
            ActionStep::ForLoop { steps, .. } => normalize_collection_calls(steps, collections),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    normalize_collection_calls(&mut case.steps, collections);
                }
            }
        }
    }
}

/// Build the interpreted action program used by Guppie hosts.
pub fn logic_script(doc: &RuneDocument, name: &str, metadata: &CompiledLogic) -> Result<String> {
    logic_script_with_runtime(
        doc,
        name,
        metadata,
        include_str!("../../../runtime/rune-web/dist/rune-logic-test.js"),
    )
}

pub(crate) fn logic_script_with_runtime(
    doc: &RuneDocument,
    name: &str,
    metadata: &CompiledLogic,
    runtime: &str,
) -> Result<String> {
    let mut definitions = HashMap::new();
    for section in doc.sections.iter().filter(|section| {
        section.path.len() == 2 && section.path.first().is_some_and(|kind| kind == "Logic")
    }) {
        definitions.insert(
            section.path[1].clone(),
            parse_logic_section(section).map_err(|error| anyhow!("{error}"))?,
        );
    }
    attach_action_sections(doc, &mut definitions).map_err(|error| anyhow!("{error}"))?;
    let mut logic = definitions
        .remove(name)
        .with_context(|| format!("missing @Logic/{name}"))?;
    logic.aot_disabled = true;
    let guarded_arrays = metadata
        .dynamic_collections
        .union(&metadata.checked_arrays)
        .cloned()
        .collect();
    for action in logic.actions.values_mut() {
        normalize_collection_calls(&mut action.steps, &guarded_arrays);
    }
    let page = ViewNode::Element {
        tag: "div".into(),
        classes: Vec::new(),
        id: None,
        attrs: HashMap::new(),
        events: HashMap::new(),
        text: None,
        for_each: None,
        children: Vec::new(),
    };
    Ok(JsCodegen::new(
        page,
        logic,
        "{}".into(),
        None,
        HashMap::new(),
        None,
        None,
        None,
        HashMap::new(),
        HashMap::new(),
    )
    .generate_with_runtime(runtime))
}

/// A separate QuickJS context executes Rune-Web's action interpreter, not AOT
/// JavaScript or generated native code. GPU and audio remain host concerns.
pub struct Interpreter {
    context: JsContext,
    _runtime: Runtime,
    deadline: Arc<Mutex<Instant>>,
    state: Value,
    audio: Vec<String>,
    schema: BTreeMap<String, Type>,
    map_types: BTreeMap<String, Type>,
    fixed_arrays: BTreeMap<String, usize>,
    nullable_records: BTreeMap<String, BTreeMap<String, Type>>,
    record_fields: BTreeMap<String, BTreeSet<String>>,
    record_model_arrays: BTreeSet<String>,
    inputs: Vec<String>,
    collections: BTreeSet<String>,
    generic_collections: BTreeMap<String, BTreeMap<String, Type>>,
    fault: Option<String>,
}

impl Interpreter {
    pub fn new(doc: &RuneDocument, name: &str) -> Result<(Self, CompiledLogic)> {
        let metadata = native_logic::compile_metadata(doc, name)?;
        let script = logic_script(doc, name, &metadata)?;
        let side_maps = serde_json::to_string(&native_sidemaps::compile_values(doc)?)?;
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(64 * 1024 * 1024);
        runtime.set_max_stack_size(512 * 1024);
        let deadline = Arc::new(Mutex::new(Instant::now() + EXECUTION_BUDGET));
        let interrupt = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            Instant::now() >= *interrupt.lock().expect("interpreter deadline poisoned")
        })));
        let context = JsContext::full(&runtime)?;
        context.with(|ctx| {
            ctx.eval::<(), _>(format!("globalThis.__RuneSideMaps = {side_maps}"))
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))?;
            ctx.eval::<(), _>(script)
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
        })?;
        if !metadata.dynamic_collections.is_empty() {
            let names = serde_json::to_string(&metadata.dynamic_collections)?;
            let generic_names =
                serde_json::to_string(&metadata.generic_collections.keys().collect::<Vec<_>>())?;
            let shared_names = serde_json::to_string(&metadata.shared_collections)?;
            context.with(|ctx| {
                ctx.eval::<(), _>(format!(
                    "__RuneWeb.guppieCollections({names}, {generic_names}, {shared_names})"
                ))
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
            })?;
        }
        if !metadata.checked_arrays.is_empty() {
            let names = serde_json::to_string(&metadata.checked_arrays)?;
            context.with(|ctx| {
                ctx.eval::<(), _>(format!("__RuneWeb.guppieFixedArrays({names})"))
                    .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
            })?;
        }
        let mut interpreter = Self {
            context,
            _runtime: runtime,
            deadline,
            state: Value::Null,
            audio: Vec::new(),
            schema: metadata.state.clone(),
            map_types: metadata.map_types.clone(),
            fixed_arrays: metadata.fixed_arrays.clone(),
            nullable_records: metadata.nullable_records.clone(),
            record_fields: metadata.record_fields.clone(),
            record_model_arrays: metadata.record_model_arrays.clone(),
            inputs: metadata.inputs.iter().cloned().collect(),
            collections: metadata.dynamic_collections.clone(),
            generic_collections: metadata.generic_collections.clone(),
            fault: None,
        };
        interpreter.refresh()?;
        Ok((interpreter, metadata))
    }

    fn eval_string(&self, script: &str) -> Result<String> {
        *self.deadline.lock().expect("interpreter deadline poisoned") =
            Instant::now() + EXECUTION_BUDGET;
        self.context.with(|ctx| {
            ctx.eval::<String, _>(script)
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
        })
    }

    fn refresh(&mut self) -> Result<()> {
        let snapshot: Value = serde_json::from_str(&self.eval_string("__RuneWeb.snapshot()")?)?;
        let state = snapshot
            .get("state")
            .context("interpreter snapshot has no state")?;
        let absent_parent = |path: &str| -> Result<bool> {
            for root in self.nullable_records.keys() {
                if (path.starts_with(&format!("{root}.")) || path.starts_with(&format!("{root}[")))
                    && state_value(state, root)?.is_null()
                {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        for (path, fields) in &self.record_fields {
            if absent_parent(path)? {
                continue;
            }
            let value = state_value(state, path)?;
            if self.nullable_records.contains_key(path) && value.is_null() {
                continue;
            }
            let object = value
                .as_object()
                .with_context(|| format!("invalid state record {path}"))?;
            ensure!(
                object.len() == fields.len()
                    && fields.iter().all(|field| object.contains_key(field)),
                "record {path} requires exactly its initial fields"
            );
        }
        for (path, length) in &self.fixed_arrays {
            if absent_parent(path)? {
                continue;
            }
            let items = state_value(state, path)?
                .as_array()
                .with_context(|| format!("invalid fixed state array {path}"))?;
            ensure!(
                items.len() == *length,
                "fixed state array {path} requires {length} elements"
            );
        }
        for path in &self.record_model_arrays {
            if absent_parent(path)? {
                continue;
            }
            let items = state_value(state, path)?
                .as_array()
                .with_context(|| format!("invalid model array {path}"))?;
            ensure!(items.len() <= 1024, "{path} exceeds capacity 1024");
            for item in items {
                let object = item
                    .as_object()
                    .with_context(|| format!("invalid model in {path}"))?;
                for (field, ty) in [
                    ("x", Type::Number),
                    ("y", Type::Number),
                    ("model", Type::String),
                ] {
                    ensure!(
                        object.get(field).is_some_and(|value| ty.accepts(value)),
                        "invalid model field {path}.{field}"
                    );
                }
                for (field, ty) in [
                    ("z", Type::Number),
                    ("angle", Type::Number),
                    ("pitch", Type::Number),
                    ("scale", Type::Number),
                    ("visible", Type::Bool),
                ] {
                    ensure!(
                        object.get(field).is_none_or(|value| ty.accepts(value)),
                        "invalid model field {path}.{field}"
                    );
                }
            }
        }
        for (path, ty) in &self.schema {
            if absent_parent(path)? {
                continue;
            }
            if self.collections.iter().any(|name| {
                path == &format!("@dynamic:{name}")
                    || path == &format!("{name}.length")
                    || path.starts_with(&format!("{name}["))
            }) {
                continue;
            }
            let value = state_value(state, path)?;
            ensure!(ty.accepts(value), "invalid interpreter state {path}");
        }
        for (path, ty) in &self.map_types {
            let values = state_value(state, path)?
                .as_object()
                .with_context(|| format!("invalid native map {path}"))?;
            ensure!(
                values.values().all(|value| ty.accepts(value)),
                "invalid value in native map {path}: {values:?}"
            );
        }
        for name in &self.collections {
            let items = state
                .get(name)
                .and_then(Value::as_array)
                .with_context(|| format!("invalid collection {name}"))?;
            ensure!(items.len() <= 1024, "{name} exceeds capacity 1024");
            let model_schema = [
                ("x", Type::Number),
                ("y", Type::Number),
                ("z", Type::Number),
                ("angle", Type::Number),
                ("pitch", Type::Number),
                ("scale", Type::Number),
                ("visible", Type::Bool),
                ("model", Type::String),
            ];
            let schema = self.generic_collections.get(name);
            for item in items {
                let fields: Vec<(&str, Type)> = match schema {
                    Some(schema) => {
                        let object = item
                            .as_object()
                            .with_context(|| format!("invalid {name} item"))?;
                        ensure!(
                            object.len() == schema.len(),
                            "invalid properties in {name} item"
                        );
                        schema
                            .iter()
                            .map(|(field, ty)| (field.as_str(), *ty))
                            .collect()
                    }
                    None => model_schema.to_vec(),
                };
                for (field, ty) in fields {
                    let value = item
                        .get(field)
                        .with_context(|| format!("missing {name}.{field}"))?;
                    ensure!(
                        ty.accepts(value),
                        "invalid interpreter state {name}.{field}"
                    );
                }
            }
        }
        self.state = state.clone();
        let events: Vec<Value> = serde_json::from_str(&self.eval_string("__RuneWeb.takeAudio()")?)?;
        for event in events {
            let operation = event["operation"]
                .as_str()
                .context("invalid interpreter audio event")?;
            let name = match operation {
                "sound.play" | "music.play" => event["args"][0]
                    .as_str()
                    .context("audio event requires an asset name")?,
                "music.stop" | "music.pause" | "music.resume" => "",
                _ => anyhow::bail!("unsupported interpreter audio event {operation}"),
            };
            self.audio.push(format!("{operation}\0{name}"));
        }
        Ok(())
    }

    pub fn invoke(&mut self, action: &str, args: &[Value]) -> Result<()> {
        if let Some(error) = &self.fault {
            anyhow::bail!("interpreter faulted: {error}");
        }
        let action = serde_json::to_string(action)?;
        let args = serde_json::to_string(args)?;
        let result = self
            .eval_string(&format!("(__RuneWeb.invoke({action}, {args}), 'ok')"))
            .and_then(|_| self.refresh());
        if let Err(error) = &result {
            self.fault = Some(format!("{error:#}"));
        }
        result
    }

    pub fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<()> {
        let mut complete = self
            .inputs
            .iter()
            .map(|name| (name.clone(), false))
            .collect::<BTreeMap<_, _>>();
        complete.extend(input.iter().map(|(name, pressed)| (name.clone(), *pressed)));
        self.invoke("tick", &[serde_json::to_value(complete)?])
    }

    pub fn state(&self) -> &Value {
        &self.state
    }

    pub fn take_audio(&mut self) -> Vec<String> {
        std::mem::take(&mut self.audio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    #[test]
    fn interpreter_installs_named_sidemaps_from_the_document() {
        let doc = parse_rune(
            r###"
@SideMap/maps/first
materials = ["stone"]
legend = {"#":{"voxel":1}}
grid:
    "##"
@Logic/game
state:
    count = 0
action tick(input):
    count += 1
"###,
        )
        .unwrap();
        let (interpreter, _) = Interpreter::new(&doc, "game").unwrap();

        assert_eq!(
            interpreter
                .eval_string("globalThis.__RuneSideMaps['maps/first'].rows[0]")
                .unwrap(),
            "##"
        );
        assert_eq!(
            interpreter
                .eval_string("globalThis.__RuneSideMaps['maps/first'].materials[0]")
                .unwrap(),
            "stone"
        );
    }
}
