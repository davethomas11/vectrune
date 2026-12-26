//! Compile a scene's control profile and keyboard projection for native input.

use super::native_logic::{CompiledLogic, ExternalActionParameter, Type};
use crate::{
    apps::game_controls,
    rune_ast::{RuneDocument, Section},
};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;

pub struct Scene {
    pub source: String,
    pub keys: BTreeMap<String, String>,
    pub commands: BTreeMap<String, String>,
    pub browser_controls: serde_json::Value,
    pub tick_action: String,
}

pub fn supported_key(code: &str) -> bool {
    matches!(
        code,
        "ArrowUp"
            | "ArrowDown"
            | "ArrowLeft"
            | "ArrowRight"
            | "Space"
            | "Enter"
            | "Escape"
            | "Tab"
            | "Backspace"
            | "ShiftLeft"
            | "ShiftRight"
            | "MouseLeft"
            | "MouseRight"
            | "MouseMiddle"
    ) || code
        .strip_prefix("Key")
        .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase())
        || code
            .strip_prefix("Digit")
            .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
}

pub fn validate_controls_profile(profile: &serde_json::Value, logic: &CompiledLogic) -> Result<()> {
    let check_input = |name: &str| -> Result<()> {
        ensure!(logic.inputs.contains(name), "unknown Guppie input {name}");
        Ok(())
    };
    let check_action = |name: &str| -> Result<()> {
        if name.starts_with("host.") {
            if name == "host.advance" {
                ensure!(
                    logic.actions.contains_key("advance"),
                    "host.advance needs a game action named advance"
                );
            }
            return Ok(());
        }
        ensure!(
            logic.actions.get(name).is_some_and(Vec::is_empty),
            "native command {name} must name an action with no parameters"
        );
        Ok(())
    };
    let check_command = |name: &str| -> Result<()> {
        if !logic.actions.contains_key(name) && logic.inputs.contains(name) {
            return Ok(());
        }
        check_action(name)
    };
    let check_visible = |value: &serde_json::Value| -> Result<()> {
        if let Some(path) = value.get("visible").and_then(|v| v.as_str()) {
            ensure!(
                logic.state.get(path) == Some(&super::native_logic::Type::Bool),
                "Guppie touch visibility must name a boolean state path: {path}"
            );
        }
        Ok(())
    };
    for device in ["keys", "mouse", "gamepad"] {
        for binding in profile[device]
            .as_object()
            .context(format!("missing {device} mappings"))?
            .values()
        {
            if binding.is_null() {
                continue;
            }
            if let Some(name) = binding
                .as_str()
                .or_else(|| binding.get("input").and_then(|v| v.as_str()))
            {
                check_input(name)?;
            }
        }
    }
    for target in profile["commands"]
        .as_object()
        .context("missing command mappings")?
        .values()
    {
        if let Some(name) = target.as_str() {
            check_command(name)?;
        }
    }
    for device in ["keys", "mouse", "gamepad"] {
        for binding in profile[device]
            .as_object()
            .context(format!("missing {device} mappings"))?
            .values()
        {
            if let Some(name) = binding.get("command").and_then(|v| v.as_str()) {
                check_action(name)?;
            }
        }
    }
    if let Some(touch) = profile.get("touch").filter(|v| !v.is_null()) {
        check_visible(touch)?;
        if let Some(stick) = touch.get("joystick") {
            check_visible(stick)?;
            for direction in ["x", "y", "up", "down", "left", "right"] {
                if let Some(name) = stick.get(direction).and_then(|v| v.as_str()) {
                    check_input(name)?;
                }
            }
        }
        if let Some(look) = touch.get("look") {
            for axis in ["x", "y"] {
                if let Some(name) = look.get(axis).and_then(|v| v.as_str()) {
                    check_input(name)?;
                }
            }
        }
        if let Some(tap) = touch.get("tap") {
            if let Some(name) = tap.get("input").and_then(|v| v.as_str()) {
                check_input(name)?;
            }
            if let Some(name) = tap.get("command").and_then(|v| v.as_str()) {
                check_action(name)?;
            }
        }
        for button in touch["buttons"].as_array().into_iter().flatten() {
            check_visible(button)?;
            if let Some(name) = button.get("input").and_then(|v| v.as_str()) {
                check_input(name)?;
            }
            if let Some(name) = button.get("drag_x").and_then(|v| v.as_str()) {
                check_input(name)?;
            }
            if let Some(name) = button.get("command").and_then(|v| v.as_str()) {
                check_action(name)?;
            }
        }
    }
    Ok(())
}

pub fn compile(doc: &RuneDocument, scene: &Section, logic: &CompiledLogic) -> Result<Scene> {
    let tick_action = match scene.kv.get("tick") {
        Some(value) => value.as_str().context("scene tick must name an action")?,
        None => "tick",
    };
    for (name, params) in [
        ("initialize", Vec::<String>::new()),
        (tick_action, vec!["input".to_owned()]),
    ] {
        ensure!(
            logic.actions.get(name) == Some(&params),
            "native scene requires action {name}({})",
            params.join(", ")
        );
    }
    let controls_name = scene
        .kv
        .get("controls")
        .and_then(|v| v.as_str())
        .context("native scene requires a controls profile")?;
    let controls = doc
        .sections
        .iter()
        .find(|s| s.path == ["Controls", controls_name])
        .context("missing native controls profile")?;
    for block in ["keys", "commands"] {
        let mut codes = std::collections::BTreeSet::new();
        if let Some(rows) = controls.series.get(block) {
            for row in rows {
                let text = row.as_str().context("control mapping must be text")?;
                let (code, _) = text
                    .split_once("->")
                    .context("control mapping requires ->")?;
                ensure!(
                    codes.insert(code.trim()),
                    "duplicate {block} control {}",
                    code.trim()
                );
            }
        }
    }
    let profile = game_controls::compile_with_escape_binding(doc, scene)?
        .context("native scene requires a controls profile")?;
    validate_controls_profile(&profile, logic)?;
    let mut keys = BTreeMap::new();
    let mut commands = BTreeMap::new();
    for (code, value) in profile["keys"]
        .as_object()
        .context("missing key mappings")?
    {
        if value.is_null() {
            continue;
        }
        let target = value
            .as_str()
            .context("native Guppie keys must map directly to boolean input names")?;
        keys.insert(code.clone(), target.to_owned());
    }
    for (code, value) in profile["commands"]
        .as_object()
        .context("missing command mappings")?
    {
        if value.is_null() {
            continue;
        }
        let target = value
            .as_str()
            .context("native Guppie commands must name actions")?;
        if target.starts_with("host.") {
            // Host commands remain in the full profile; native dispatch handles game actions only.
            continue;
        }
        if logic.inputs.contains(target) {
            ensure!(
                !logic.actions.contains_key(target),
                "native command target {target} is ambiguous between an input and an action"
            );
            ensure!(
                !keys.contains_key(code),
                "key {code} cannot be both an input and a command"
            );
            keys.insert(code.clone(), target.to_owned());
            continue;
        }
        ensure!(
            logic.actions.get(target).is_some_and(Vec::is_empty),
            "command {target} must name an action with no parameters"
        );
        ensure!(
            !keys.contains_key(code),
            "key {code} cannot be both an input and a command"
        );
        commands.insert(code.clone(), target.to_owned());
    }
    for code in keys.keys().chain(commands.keys()) {
        // winit's physical KeyCode Debug names follow the web codes for these keys.
        if !supported_key(code) {
            bail!("unsupported native physical key {code}");
        }
    }
    let mut dispatch = String::new();
    let check = if logic.checked {
        "self.f_collection_error.clone().map_or(Ok(()), Err)"
    } else {
        "Ok(())"
    };
    let unique: std::collections::BTreeSet<_> = commands.values().collect();
    for name in unique {
        dispatch.push_str(&format!("{name:?} => {{ self.a_{name}(); {check} }},\n"));
    }
    let mut argument_dispatch = String::new();
    for (name, parameters) in &logic.external_action_parameters {
        let mut conversions = String::new();
        let mut arguments = Vec::new();
        for (index, parameter) in parameters.iter().enumerate() {
            match parameter {
                ExternalActionParameter::Scalar(ty) => {
                    let conversion = match ty {
                        Type::Number => format!(
                            "let arg_{index} = match &args[{index}] {{ lifecycle::ActionArgument::Number(value) if value.is_finite() => *value, _ => return Err(format!(\"action {{name}} argument {index} must be a finite number\")), }};\n"
                        ),
                        Type::Bool => format!(
                            "let arg_{index} = match &args[{index}] {{ lifecycle::ActionArgument::Bool(value) => *value, _ => return Err(format!(\"action {{name}} argument {index} must be a boolean\")), }};\n"
                        ),
                        Type::String => format!(
                            "let arg_{index} = match &args[{index}] {{ lifecycle::ActionArgument::String(value) => value.clone(), _ => return Err(format!(\"action {{name}} argument {index} must be a string\")), }};\n"
                        ),
                        _ => unreachable!("external scalar actions only expose bool, number, and string"),
                    };
                    conversions.push_str(&conversion);
                }
                ExternalActionParameter::FlatRecord(fields) => {
                    let param = &logic.actions[name][index];
                    let record_type = format!("GuppieExternalAction_{name}_{param}");
                    let allowed_fields = fields
                        .keys()
                        .map(|field| format!("{field:?}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    conversions.push_str(&format!(
                        "let values_{index} = match &args[{index}] {{ lifecycle::ActionArgument::Record(values) => values, _ => return Err(format!(\"action {{name}} argument {index} must be a flat record\")), }};\n"
                    ));
                    conversions.push_str(&format!(
                        "if values_{index}.keys().any(|key| ![{allowed_fields}].contains(&key.as_str())) {{ return Err(format!(\"action {{name}} argument {index} has an unknown field\")); }}\n"
                    ));
                    let field_initializers = fields
                        .iter()
                        .map(|(field, ty)| {
                            let conversion = match ty {
                                Type::OptionalBool => format!(
                                    "match values_{index}.get({field:?}) {{ None | Some(lifecycle::ActionValue::Null) => None, Some(lifecycle::ActionValue::Bool(value)) => Some(*value), _ => return Err(format!(\"action {{name}} argument {index}.{field} must be boolean or null\")), }}"
                                ),
                                Type::OptionalNumber => format!(
                                    "match values_{index}.get({field:?}) {{ None | Some(lifecycle::ActionValue::Null) => None, Some(lifecycle::ActionValue::Number(value)) if value.is_finite() => Some(*value), _ => return Err(format!(\"action {{name}} argument {index}.{field} must be a finite number or null\")), }}"
                                ),
                                Type::OptionalString => format!(
                                    "match values_{index}.get({field:?}) {{ None | Some(lifecycle::ActionValue::Null) => None, Some(lifecycle::ActionValue::String(value)) => Some(value.clone()), _ => return Err(format!(\"action {{name}} argument {index}.{field} must be a string or null\")), }}"
                                ),
                                _ => unreachable!("external record fields are nullable scalars"),
                            };
                            format!("f_{field}: {conversion},\n")
                        })
                        .collect::<String>();
                    conversions.push_str(&format!(
                        "let arg_{index} = {record_type} {{\n{field_initializers}}};\n"
                    ));
                }
            }
            arguments.push(format!("arg_{index}"));
        }
        argument_dispatch.push_str(&format!(
            "{name:?} => {{ if args.len() != {} {{ return Err(format!(\"action {{name}} expects {} arguments, got {{}}\", args.len())); }} {conversions} self.a_{name}({}); {check} }},\n",
            parameters.len(),
            parameters.len(),
            arguments.join(", ")
        ));
    }
    let persistence = super::native_persistence::compile(doc, scene, logic)?;
    let persistence_hooks = if persistence.is_some() {
        r#"
    fn persistence_snapshot(&self) -> Result<String, Self::Error> { State::persistence_snapshot(self) }
    fn persistence_restore(&mut self, data: &str) -> Result<(), Self::Error> { State::persistence_restore(self, data) }
"#
    } else {
        ""
    };
    let persistence_methods = persistence.map_or_else(String::new, |p| format!("impl State {{ {} }}", p.methods));
    let has_action_match = logic
        .actions
        .keys()
        .map(|name| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(" | ");
    let has_action_fn = if has_action_match.is_empty() {
        String::new()
    } else {
        format!(
            "    fn has_action(&self, name: &str) -> bool {{ matches!(name, {has_action_match}) }}\n"
        )
    };
    let source = format!(
        r#"
impl lifecycle::Game for State {{
    type Error = String;
    fn initialize(&mut self) -> Result<(), Self::Error> {{ self.a_initialize(); {check} }}
    fn tick(&mut self, input: &std::collections::BTreeMap<String, bool>) -> Result<(), Self::Error> {{ self.a_{tick_action}(input); {check} }}
{has_action_fn}    fn command(&mut self, name: &str) -> Result<(), Self::Error> {{
        match name {{
            {dispatch}
            _ => Err(format!("unknown game command {{name}}")),
        }}
    }}
    fn command_with_args(&mut self, name: &str, args: &[lifecycle::ActionArgument]) -> Result<(), Self::Error> {{
        match name {{
            {argument_dispatch}
            _ if args.is_empty() => self.command(name),
            _ => Err(format!("unknown parameterized game command {{name}}")),
        }}
    }}
    fn drain_audio_events(&mut self) -> Vec<String> {{
        std::mem::take(&mut self.f_audio_events)
    }}
    {persistence_hooks}
}}
{persistence_methods}
"#
    );
    Ok(Scene {
        source,
        keys,
        commands,
        browser_controls: profile,
        tick_action: tick_action.to_owned(),
    })
}
