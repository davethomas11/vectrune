//! In-process execution of the validated native Guppie logic profile.

use super::{
    native_bindings::state_value,
    native_logic::{self, CompiledLogic, Type},
    native_persistence,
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
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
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
    logic.aot_disabled =
        !metadata.model_reference_arrays.is_empty() || !metadata.implicit_numbers.is_empty();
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
    origin: Instant,
    deadline_ns: Arc<AtomicU64>,
    state: Value,
    revision: u64,
    audio: Vec<String>,
    schema: Vec<(String, Type)>,
    map_types: BTreeMap<String, Type>,
    fixed_arrays: BTreeMap<String, usize>,
    nested_string_arrays: BTreeSet<String>,
    nested_record_arrays: BTreeMap<String, Vec<(String, Type, bool)>>,
    nested_record_sources: BTreeMap<String, String>,
    nullable_records: BTreeMap<String, BTreeMap<String, Type>>,
    host_records: BTreeSet<String>,
    actions: BTreeSet<String>,
    implicit_model_states: BTreeSet<String>,
    implicit_collections: BTreeSet<String>,
    implicit_flat_records: BTreeSet<String>,
    implicit_numbers: BTreeSet<String>,
    record_fields: Vec<(String, BTreeSet<String>, Vec<String>)>,
    omitted_scalar_fields: BTreeSet<String>,
    omitted_record_fields: BTreeSet<String>,
    omitted_empty_arrays: BTreeSet<String>,
    open_model_records: BTreeSet<String>,
    record_model_arrays: BTreeSet<String>,
    inputs: Vec<String>,
    collections: BTreeSet<String>,
    generic_collections: BTreeMap<String, BTreeMap<String, Type>>,
    fault: Option<String>,
    persistence: Option<(String, Value, BTreeMap<String, Type>)>,
}

impl Interpreter {
    pub fn new(doc: &RuneDocument, name: &str) -> Result<(Self, CompiledLogic)> {
        let metadata = native_logic::compile_metadata(doc, name)?;
        let interpreter = Self::with_metadata(doc, name, &metadata)?;
        Ok((interpreter, metadata))
    }

    pub fn with_metadata(doc: &RuneDocument, name: &str, metadata: &CompiledLogic) -> Result<Self> {
        let script = logic_script(doc, name, &metadata)?;
        let side_maps = serde_json::to_string(&native_sidemaps::compile_values(doc)?)?;
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(64 * 1024 * 1024);
        runtime.set_max_stack_size(512 * 1024);
        let origin = Instant::now();
        let deadline_ns = Arc::new(AtomicU64::new(EXECUTION_BUDGET.as_nanos() as u64));
        let interrupt = deadline_ns.clone();
        let mut polls: u32 = 0;
        runtime.set_interrupt_handler(Some(Box::new(move || {
            polls = polls.wrapping_add(1);
            if polls & 15 != 0 {
                return false;
            }
            (origin.elapsed().as_nanos() as u64) >= interrupt.load(Ordering::Relaxed)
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
            let implicit_names = serde_json::to_string(
                &metadata
                    .implicit_model_collections
                    .union(&metadata.implicit_generic_collections)
                    .cloned()
                    .collect::<BTreeSet<_>>(),
            )?;
            context.with(|ctx| {
                ctx.eval::<(), _>(format!(
                    "__RuneWeb.guppieCollections({names}, {generic_names}, {shared_names}, {implicit_names})"
                ))
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
            })?;
        }
        let names = serde_json::to_string(&metadata.checked_arrays)?;
        let implicit_numbers = serde_json::to_string(&metadata.implicit_numbers)?;
        let implicit_scalars = serde_json::to_string(&metadata.implicit_scalar_defaults)?;
        let sound_names = serde_json::to_string(&metadata.sound_names)?;
        let model_reference_arrays = serde_json::to_string(&metadata.model_reference_arrays)?;
        let numeric_state = serde_json::to_string(
            &metadata
                .state
                .iter()
                .filter_map(|(path, ty)| (*ty == Type::Number).then_some(path))
                .collect::<Vec<_>>(),
        )?;
        context.with(|ctx| {
            ctx.eval::<(), _>(format!("__RuneWeb.guppieFixedArrays({names})"))
                .and_then(|_| {
                    ctx.eval::<(), _>(format!("__RuneWeb.guppieSoundAssets({sound_names})"))
                })
                .and_then(|_| {
                    ctx.eval::<(), _>(format!(
                        "__RuneWeb.guppieModelReferenceArrays({model_reference_arrays})"
                    ))
                })
                .and_then(|_| {
                    ctx.eval::<(), _>(format!(
                        "__RuneWeb.guppieImplicitNumbers({implicit_numbers}, {numeric_state})"
                    ))
                })
                .and_then(|_| ctx.eval::<(), _>(format!("__RuneWeb.guppieImplicitScalars({implicit_scalars})")))
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
        })?;
        let schema = metadata
            .state
            .iter()
            .filter(|(path, _)| {
                !metadata.dynamic_collections.iter().any(|name| {
                    path.strip_prefix("@dynamic:").is_some_and(|rest| rest == name)
                        || path
                            .strip_prefix(name.as_str())
                            .is_some_and(|rest| rest == ".length" || rest.starts_with('['))
                })
            })
            .map(|(path, ty)| (path.clone(), *ty))
            .collect();
        let record_fields = metadata
            .record_fields
            .iter()
            .map(|(path, fields)| {
                let required = if metadata.open_model_records.contains(path) {
                    Vec::new()
                } else {
                    fields
                        .iter()
                        .filter(|field| {
                            let full = format!("{path}.{field}");
                            !metadata.omitted_scalar_fields.contains(&full)
                                && !metadata.omitted_record_fields.contains(&full)
                                && !metadata.omitted_empty_arrays.contains(&full)
                        })
                        .cloned()
                        .collect()
                };
                (path.clone(), fields.clone(), required)
            })
            .collect();
        let nested_record_arrays = metadata
            .nested_record_arrays
            .iter()
            .map(|(path, fields)| {
                let compiled = fields
                    .iter()
                    .map(|(field, ty)| {
                        let optional = metadata
                            .omitted_scalar_fields
                            .contains(&format!("{path}[0].{field}"));
                        (field.clone(), *ty, optional)
                    })
                    .collect();
                (path.clone(), compiled)
            })
            .collect();
        let mut interpreter = Self {
            context,
            _runtime: runtime,
            origin,
            deadline_ns,
            state: Value::Null,
            revision: 0,
            audio: Vec::new(),
            schema,
            map_types: metadata.map_types.clone(),
            fixed_arrays: metadata.fixed_arrays.clone(),
            nested_string_arrays: metadata.nested_string_arrays.clone(),
            nested_record_arrays,
            nested_record_sources: metadata.nested_record_sources.clone(),
            nullable_records: metadata.nullable_records.clone(),
            host_records: metadata.host_records.clone(),
            actions: doc
                .sections
                .iter()
                .filter(|s| s.path.len() == 3 && s.path[0] == "Action" && s.path[1] == name)
                .map(|s| s.path[2].clone())
                .collect(),
            implicit_model_states: metadata.implicit_model_states.clone(),
            implicit_collections: metadata
                .implicit_model_collections
                .union(&metadata.implicit_generic_collections)
                .cloned()
                .collect(),
            implicit_flat_records: metadata.implicit_flat_records.clone(),
            implicit_numbers: metadata.implicit_numbers.clone(),
            record_fields,
            open_model_records: metadata.open_model_records.clone(),
            omitted_scalar_fields: metadata.omitted_scalar_fields.clone(),
            omitted_record_fields: metadata.omitted_record_fields.clone(),
            omitted_empty_arrays: metadata.omitted_empty_arrays.clone(),
            record_model_arrays: metadata.record_model_arrays.clone(),
            inputs: metadata.inputs.iter().cloned().collect(),
            collections: metadata.dynamic_collections.clone(),
            generic_collections: metadata.generic_collections.clone(),
            fault: None,
            persistence: None,
        };
        interpreter.refresh()?;
        Ok(interpreter)
    }

    fn eval_string(&self, script: &str) -> Result<String> {
        let limit = (self.origin.elapsed() + EXECUTION_BUDGET).as_nanos() as u64;
        self.deadline_ns.store(limit, Ordering::Relaxed);
        self.context.with(|ctx| {
            ctx.eval::<String, _>(script)
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
        })
    }

    fn refresh(&mut self) -> Result<()> {
        let raw = self.eval_string("__RuneWeb.guppieStateSnapshot()")?;
        self.apply_snapshot(&raw)
    }

    fn apply_snapshot(&mut self, raw: &str) -> Result<()> {
        let (snapshot_raw, audio_raw) = raw
            .split_once('\n')
            .context("invalid interpreter snapshot payload")?;
        let state_owned: Value = serde_json::from_str(snapshot_raw)?;
        let state = &state_owned;
        let omitted_record = |path: &str| -> Result<bool> {
            if !self.omitted_record_fields.contains(path) {
                return Ok(false);
            }
            let (parent, member) = path
                .rsplit_once('.')
                .context("invalid optional record path")?;
            let object = state_value(state, parent)?
                .as_object()
                .with_context(|| format!("invalid state record {parent}"))?;
            Ok(!object.contains_key(member))
        };
        let absent_parent = |path: &str| -> Result<bool> {
            for root in self.nullable_records.keys() {
                if path
                    .strip_prefix(root.as_str())
                    .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['))
                    && (omitted_record(root)?
                        || self.implicit_flat_records.contains(root) && state.get(root).is_none()
                        || state_value(state, root)?.is_null())
                {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        for (path, fields, required) in &self.record_fields {
            if omitted_record(path)? {
                continue;
            }
            if self.implicit_flat_records.contains(path) && state.get(path).is_none() {
                continue;
            }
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
                object.keys().all(|field| fields.contains(field))
                    && required.iter().all(|field| object.contains_key(field)),
                "record {path} requires exactly its initial fields"
            );
        }
        for (path, length) in &self.fixed_arrays {
            if absent_parent(path)? {
                continue;
            }
            if self.omitted_empty_arrays.contains(path) {
                let (parent, member) = path
                    .rsplit_once('.')
                    .context("invalid optional array path")?;
                if !state_value(state, parent)?
                    .as_object()
                    .with_context(|| format!("invalid state record {parent}"))?
                    .contains_key(member)
                {
                    continue;
                }
            }
            let items = state_value(state, path)?
                .as_array()
                .with_context(|| format!("invalid fixed state array {path}"))?;
            ensure!(
                items.len() == *length,
                "fixed state array {path} requires {length} elements"
            );
        }
        for path in &self.nested_string_arrays {
            if absent_parent(path)? {
                continue;
            }
            let items = state_value(state, path)?
                .as_array()
                .with_context(|| format!("invalid variable string array {path}"))?;
            ensure!(
                items.len() <= 1024,
                "variable string array {path} exceeds capacity 1024"
            );
            ensure!(
                items.iter().all(Value::is_string),
                "invalid string in variable array {path}"
            );
        }
        for (path, fields) in &self.nested_record_arrays {
            if absent_parent(path)? {
                continue;
            }
            let items = state_value(state, path)?
                .as_array()
                .with_context(|| format!("invalid variable record array {path}"))?;
            ensure!(
                items.len() <= 1024,
                "variable record array {path} exceeds capacity 1024"
            );
            let shared_fields = self
                .nested_record_sources
                .get(path)
                .and_then(|source| self.generic_collections.get(source));
            for item in items {
                let object = item
                    .as_object()
                    .with_context(|| format!("invalid record in {path}"))?;
                let matches_literal = !fields.is_empty()
                    && object.keys().all(|field| fields.iter().any(|(name, _, _)| name == field))
                    && fields.iter().all(|(field, ty, optional)| match object.get(field) {
                        None => *optional,
                        Some(value) => (!optional || !value.is_null()) && ty.accepts(value),
                    });
                let matches_shared = shared_fields.is_some_and(|schema| {
                    object.keys().all(|field| schema.contains_key(field))
                        && schema.iter().all(|(field, ty)| {
                            let optional = matches!(
                                ty,
                                Type::OptionalBool | Type::OptionalNumber | Type::OptionalString
                            );
                            match object.get(field) {
                                None => optional,
                                Some(value) => (!optional || !value.is_null()) && ty.accepts(value),
                            }
                        })
                });
                ensure!(
                    matches_literal || matches_shared,
                    "invalid record fields in variable array {path}"
                );
            }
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
                    ("dissolve", Type::Number),
                ] {
                    ensure!(
                        object.get(field).is_none_or(|value| ty.accepts(value)),
                        "invalid model field {path}.{field}"
                    );
                }
            }
        }
        for (path, ty) in &self.schema {
            if self.implicit_numbers.contains(path) && state.get(path).is_none() {
                continue;
            }
            let root = path.split('.').next().unwrap_or(path);
            if self.implicit_flat_records.contains(root) && state.get(root).is_none() {
                continue;
            }
            if self.implicit_model_states.contains(root)
                && (state.get(root).is_none()
                    || (path != root
                        && state
                            .get(root)
                            .and_then(|value| value.get(&path[root.len() + 1..]))
                            .is_none()))
            {
                continue;
            }
            if absent_parent(path)? {
                continue;
            }
            if let Some((root, member)) = path.split_once('.') {
                if self.open_model_records.contains(root)
                    && state.get(root).and_then(|value| value.get(member)).is_none()
                {
                    continue;
                }
            }
            if self.omitted_scalar_fields.contains(path)
                || self.omitted_record_fields.contains(path)
            {
                if let Some((parent, member)) = path.rsplit_once('.') {
                    if state_value(state, parent)?
                        .as_object()
                        .is_some_and(|object| !object.contains_key(member))
                    {
                        continue;
                    }
                }
            }
            if let Some((root, member)) = path.split_once('.') {
                if self.host_records.contains(root)
                    && state
                        .get(root)
                        .and_then(|value| value.get(member))
                        .is_none()
                {
                    continue;
                }
            }
            let value = state_value(state, path)?;
            ensure!(ty.accepts(value), "invalid interpreter state {path}: {value}");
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
        const MODEL_SCHEMA: [(&str, Type); 9] = [
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
            ("angle", Type::Number),
            ("pitch", Type::Number),
            ("scale", Type::Number),
            ("visible", Type::Bool),
            ("dissolve", Type::Number),
            ("model", Type::String),
        ];
        for name in &self.collections {
            let is_implicit = self.implicit_collections.contains(name);
            if is_implicit && state.get(name).is_none() {
                continue;
            }
            let items = state
                .get(name)
                .and_then(Value::as_array)
                .with_context(|| format!("invalid collection {name}"))?;
            ensure!(items.len() <= 1024, "{name} exceeds capacity 1024");
            if let Some(schema) = self.generic_collections.get(name) {
                for item in items {
                    let object = item
                        .as_object()
                        .with_context(|| format!("invalid {name} item"))?;
                    ensure!(
                        object.keys().all(|field| schema.contains_key(field)),
                        "invalid properties in {name} item"
                    );
                    for (field, &ty) in schema {
                        if is_implicit
                            && matches!(
                                ty,
                                Type::OptionalBool | Type::OptionalNumber | Type::OptionalString
                            )
                        {
                            if let Some(value) = object.get(field) {
                                ensure!(
                                    !value.is_null() && ty.accepts(value),
                                    "invalid interpreter state {name}.{field}"
                                );
                            }
                            continue;
                        }
                        let value = object
                            .get(field)
                            .with_context(|| format!("missing {name}.{field}"))?;
                        ensure!(
                            ty.accepts(value),
                            "invalid interpreter state {name}.{field}"
                        );
                    }
                }
            } else {
                for item in items {
                    for &(field, ty) in &MODEL_SCHEMA {
                        if is_implicit
                            && !matches!(field, "x" | "y" | "model")
                            && item.get(field).is_none()
                        {
                            continue;
                        }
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
        }
        self.state = state_owned;
        self.revision = self.revision.wrapping_add(1);
        let events: Vec<Value> = serde_json::from_str(audio_raw)?;
        for event in events {
            let operation = event["operation"]
                .as_str()
                .context("invalid interpreter audio event")?;
            let args = event["args"]
                .as_array()
                .context("invalid interpreter audio arguments")?;
            match operation {
                "sound.play" | "music.play" => {
                    let name = args
                        .first()
                        .and_then(Value::as_str)
                        .context("audio event requires an asset name")?;
                    if operation == "music.play" && args.len() > 1 {
                        let number = |index: usize| -> Result<f64> {
                            match args.get(index) {
                                None | Some(Value::Null) => Ok(0.0),
                                Some(value) => {
                                    value.as_f64().context("invalid interpreter music option")
                                }
                            }
                        };
                        self.audio.push(format!(
                            "{operation}\0{name}\0{}\0{}",
                            number(1)?,
                            number(2)?
                        ));
                    } else {
                        self.audio.push(format!("{operation}\0{name}"));
                    }
                }
                "music.tempo" => {
                    if let Some(tempo) = args.first().and_then(Value::as_f64) {
                        self.audio.push(format!("{operation}\0{tempo}"));
                    }
                }
                "music.stop" | "music.pause" | "music.resume" => {
                    self.audio.push(format!("{operation}\0"));
                }
                _ => anyhow::bail!("unsupported interpreter audio event {operation}"),
            }
        }
        Ok(())
    }

    pub fn has_action(&self, action: &str) -> bool {
        self.actions.contains(action)
    }

    pub fn invoke(&mut self, action: &str, args: &[Value]) -> Result<()> {
        if let Some(error) = &self.fault {
            anyhow::bail!("interpreter faulted: {error}");
        }
        let action = serde_json::to_string(action)?;
        let args = serde_json::to_string(args)?;
        let result = self
            .eval_string(&format!("__RuneWeb.guppieInvoke({action}, {args})"))
            .and_then(|raw| self.apply_snapshot(&raw));
        if let Err(error) = &result {
            self.fault = Some(format!("{error:#}"));
        }
        result
    }

    pub fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<()> {
        self.tick_action("tick", input)
    }

    pub fn tick_action(&mut self, action: &str, input: &BTreeMap<String, bool>) -> Result<()> {
        let mut complete = self
            .inputs
            .iter()
            .map(|name| (name.clone(), false))
            .collect::<BTreeMap<_, _>>();
        complete.extend(input.iter().map(|(name, pressed)| (name.clone(), *pressed)));
        self.invoke(action, &[serde_json::to_value(complete)?])
    }

    pub fn state(&self) -> &Value {
        &self.state
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn configure_persistence(
        &mut self,
        config: &native_persistence::Persistence,
        logic: &CompiledLogic,
    ) -> Result<()> {
        let defaults = logic.structured.get(&config.state).context("missing persistence state")?;
        self.persistence = Some((config.state.clone(), defaults.clone(), logic.map_types.clone()));
        Ok(())
    }

    pub(crate) fn persistence_snapshot(&self) -> Result<String> {
        let (name, defaults, maps) = self.persistence.as_ref().context("persistence is not configured")?;
        let value = self.state.get(name).context("missing persistence state")?;
        Ok(serde_json::to_string(&native_persistence::validate_state(defaults, value, name, maps)?)?)
    }

    pub(crate) fn persistence_restore(&mut self, data: &str) -> Result<()> {
        let (name, defaults, maps) = self.persistence.as_ref().context("persistence is not configured")?;
        let value: Value = serde_json::from_str(data).context("invalid persistence JSON")?;
        let value = native_persistence::validate_state(defaults, &value, name, maps)?;
        let script = format!(
            "(__RuneWeb.restoreGuppieState({}, {}), 'ok')",
            serde_json::to_string(name)?,
            serde_json::to_string(&value)?,
        );
        self.eval_string(&script)?;
        self.refresh()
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
