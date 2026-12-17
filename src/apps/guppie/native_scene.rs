//! Compile a scene's lifecycle and keyboard mappings to a native game adapter.

use super::native_logic::CompiledLogic;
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
}

pub fn compile(doc: &RuneDocument, scene: &Section, logic: &CompiledLogic) -> Result<Scene> {
    for (name, params) in [
        ("initialize", Vec::<String>::new()),
        ("tick", vec!["input".to_owned()]),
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
    let profile =
        game_controls::compile(doc, scene)?.context("native scene requires a controls profile")?;
    for device in ["mouse", "gamepad"] {
        ensure!(
            profile[device]
                .as_object()
                .is_some_and(|map| map.is_empty()),
            "native Guppie currently supports keyboard controls only"
        );
    }
    ensure!(
        profile.get("touch").is_none_or(serde_json::Value::is_null),
        "native Guppie does not support touch controls yet"
    );
    let mut keys = BTreeMap::new();
    let mut commands = BTreeMap::new();
    for (code, value) in profile["keys"]
        .as_object()
        .context("missing key mappings")?
    {
        let target = value
            .as_str()
            .context("native Guppie keys must map directly to boolean input names")?;
        keys.insert(code.clone(), target.to_owned());
    }
    for (code, value) in profile["commands"]
        .as_object()
        .context("missing command mappings")?
    {
        let action = value
            .as_str()
            .context("native Guppie commands must name actions")?;
        ensure!(
            logic.actions.get(action).is_some_and(Vec::is_empty),
            "command {action} must name an action with no parameters"
        );
        ensure!(
            !keys.contains_key(code),
            "key {code} cannot be both an input and a command"
        );
        commands.insert(code.clone(), action.to_owned());
    }
    for code in keys.keys().chain(commands.keys()) {
        ensure!(
            code != "Escape",
            "Escape is reserved for the presentation host"
        );
        // winit's physical KeyCode Debug names follow the web codes for these keys.
        let valid = matches!(
            code.as_str(),
            "ArrowUp"
                | "ArrowDown"
                | "ArrowLeft"
                | "ArrowRight"
                | "Space"
                | "Enter"
                | "Tab"
                | "Backspace"
        ) || code
            .strip_prefix("Key")
            .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase())
            || code
                .strip_prefix("Digit")
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit());
        if !valid {
            bail!("unsupported native physical key {code}");
        }
    }
    for input in &logic.inputs {
        ensure!(
            keys.values().any(|target| target == input),
            "native input {input} has no keyboard binding"
        );
    }
    let mut dispatch = String::new();
    let check = if logic.dynamic_collections.is_empty() && logic.checked_arrays.is_empty() {
        "Ok(())"
    } else {
        "self.f_collection_error.clone().map_or(Ok(()), Err)"
    };
    let unique: std::collections::BTreeSet<_> = commands.values().collect();
    for name in unique {
        dispatch.push_str(&format!("{name:?} => {{ self.a_{name}(); {check} }},\n"));
    }
    let source = format!(
        r#"
impl lifecycle::Game for State {{
    type Error = String;
    fn initialize(&mut self) -> Result<(), Self::Error> {{ self.a_initialize(); {check} }}
    fn tick(&mut self, input: &std::collections::BTreeMap<String, bool>) -> Result<(), Self::Error> {{ self.a_tick(input); {check} }}
    fn command(&mut self, name: &str) -> Result<(), Self::Error> {{
        match name {{
            {dispatch}
            _ => Err(format!("unknown game command {{name}}")),
        }}
    }}
    fn drain_audio_events(&mut self) -> Vec<String> {{
        std::mem::take(&mut self.f_audio_events)
    }}
}}
"#
    );
    Ok(Scene {
        source,
        keys,
        commands,
    })
}
