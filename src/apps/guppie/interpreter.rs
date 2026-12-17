//! In-process execution of the validated native Guppie logic profile.

use super::{
    native_bindings::state_value,
    native_logic::{self, CompiledLogic, Type},
};
use crate::{
    apps::rune_web::{
        ast::ViewNode,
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

/// A separate QuickJS context executes Rune-Web's action interpreter, not AOT
/// JavaScript or generated native code. GPU and audio remain host concerns.
pub struct Interpreter {
    context: JsContext,
    _runtime: Runtime,
    deadline: Arc<Mutex<Instant>>,
    state: Value,
    audio: Vec<String>,
    schema: BTreeMap<String, Type>,
    inputs: Vec<String>,
    collections: BTreeSet<String>,
}

impl Interpreter {
    pub fn new(doc: &RuneDocument, name: &str) -> Result<(Self, CompiledLogic)> {
        let metadata = native_logic::compile_metadata(doc, name)?;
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
        let script = JsCodegen::new(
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
        .generate_logic_test();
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
            ctx.eval::<(), _>(script)
                .map_err(|error| anyhow!("{}", CaughtError::from_error(&ctx, error)))
        })?;
        if !metadata.dynamic_collections.is_empty() {
            let names = serde_json::to_string(&metadata.dynamic_collections)?;
            context.with(|ctx| {
                ctx.eval::<(), _>(format!("__RuneWeb.guppieCollections({names})"))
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
            inputs: metadata.inputs.iter().cloned().collect(),
            collections: metadata.dynamic_collections.clone(),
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
        for (path, ty) in &self.schema {
            if self.collections.iter().any(|name| {
                path == &format!("@dynamic:{name}")
                    || path == &format!("{name}.length")
                    || path.starts_with(&format!("{name}["))
            }) {
                continue;
            }
            let value = state_value(state, path)?;
            ensure!(
                match ty {
                    Type::Number => value.as_f64().is_some_and(f64::is_finite),
                    Type::Bool => value.is_boolean(),
                    Type::String => value.is_string(),
                },
                "invalid interpreter state {path}"
            );
        }
        for name in &self.collections {
            let items = state
                .get(name)
                .and_then(Value::as_array)
                .with_context(|| format!("invalid collection {name}"))?;
            ensure!(items.len() <= 32, "{name} exceeds capacity 32");
            for item in items {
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
                    let value = item
                        .get(field)
                        .with_context(|| format!("missing {name}.{field}"))?;
                    ensure!(
                        match ty {
                            Type::Number => value.as_f64().is_some_and(f64::is_finite),
                            Type::Bool => value.is_boolean(),
                            Type::String => value.is_string(),
                        },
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
        let action = serde_json::to_string(action)?;
        let args = serde_json::to_string(args)?;
        self.eval_string(&format!("(__RuneWeb.invoke({action}, {args}), 'ok')"))?;
        self.refresh()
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
