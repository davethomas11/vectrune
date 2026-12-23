//! Compile opt-in native Guppie persistence for fixed scalar records.

use super::native_logic::{CompiledLogic, Type};
use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};

pub struct Persistence {
    pub folder: String,
    pub key: String,
    pub state: String,
    pub methods: String,
}

pub fn validate_state(
    defaults: &serde_json::Value,
    saved: &serde_json::Value,
    path: &str,
    maps: &std::collections::BTreeMap<String, Type>,
) -> Result<serde_json::Value> {
    if let Some(ty) = maps.get(path) {
        let object = saved
            .as_object()
            .with_context(|| format!("invalid {path}"))?;
        ensure!(
            object.values().all(|value| ty.accepts(value)),
            "invalid {path}"
        );
        return Ok(saved.clone());
    }
    if let Some(fields) = defaults.as_object() {
        let object = saved
            .as_object()
            .with_context(|| format!("invalid {path}"))?;
        let mut result = serde_json::Map::new();
        for (name, default) in fields {
            let child = format!("{path}.{name}");
            let value = object
                .get(name)
                .with_context(|| format!("missing {child}"))?;
            result.insert(name.clone(), validate_state(default, value, &child, maps)?);
        }
        return Ok(serde_json::Value::Object(result));
    }
    ensure!(
        (defaults.is_boolean() && saved.is_boolean())
            || (defaults.is_string() && saved.is_string())
            || (defaults.is_number() && saved.as_f64().is_some_and(f64::is_finite)),
        "invalid {path}"
    );
    Ok(saved.clone())
}

pub fn compile(
    doc: &RuneDocument,
    scene: &Section,
    logic: &CompiledLogic,
) -> Result<Option<Persistence>> {
    let system = doc
        .sections
        .iter()
        .filter(|section| section.path == ["System"])
        .collect::<Vec<_>>();
    ensure!(system.len() <= 1, "only one @System is supported");
    let binding = scene.kv.get("persistence");
    if system.is_empty() && binding.is_none() {
        return Ok(None);
    }
    let system = *system
        .first()
        .context("scene persistence requires @System")?;
    ensure!(
        system.series.is_empty()
            && system.records.is_empty()
            && system.mapper_config.is_none()
            && system
                .kv
                .keys()
                .all(|key| ["storage", "file_type", "folder"].contains(&key.as_str())),
        "@System supports only storage, file_type and folder"
    );
    ensure!(
        system.kv.get("storage").and_then(Value::as_str) == Some("disk"),
        "@System storage must be disk"
    );
    ensure!(
        system.kv.get("file_type").and_then(Value::as_str) == Some("json"),
        "@System file_type must be json"
    );
    let folder = system
        .kv
        .get("folder")
        .and_then(Value::as_str)
        .context("@System requires folder")?;
    let suffix = folder
        .strip_prefix("%user_folder%/")
        .context("@System folder must start with %user_folder%/")?;
    ensure!(
        !suffix.is_empty()
            && suffix.split('/').all(|part| !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))),
        "invalid @System folder"
    );
    let binding = binding.context("@System requires scene persistence")?;
    let json = binding.to_json();
    let object = json
        .as_object()
        .context("scene persistence requires a map")?;
    ensure!(
        object.len() == 2 && object.contains_key("key") && object.contains_key("state"),
        "scene persistence supports only key and state"
    );
    let key = json["key"]
        .as_str()
        .context("scene persistence requires key")?;
    ensure!(
        !key.is_empty()
            && key.len() <= 64
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "invalid persistence key"
    );
    let state = json["state"]
        .as_str()
        .context("scene persistence requires state")?;
    ensure!(
        !state.contains('.')
            && !logic.shared_records.contains(state)
            && !logic.host_records.contains(state),
        "persistence requires an unshared top-level state record"
    );
    let initial = logic
        .structured
        .get(state)
        .context("persistence requires a declared record state")?;
    ensure!(
        initial.is_object(),
        "persistence requires a declared record state"
    );
    let mut assignments = String::new();
    let mut updates = String::new();
    let mut checks = String::new();
    let snapshot = record(
        initial,
        state,
        "&value",
        logic,
        &mut assignments,
        &mut updates,
        &mut checks,
    )?;
    let methods = format!(
        r#"
fn persistence_snapshot(&self) -> Result<String, String> {{
    {checks}
    serde_json::to_string(&{snapshot}).map_err(|error| error.to_string())
}}
fn persistence_restore(&mut self, data: &str) -> Result<(), String> {{
    let value: serde_json::Value = serde_json::from_str(data).map_err(|error| format!("invalid persistence JSON: {{error}}"))?;
    {assignments}
    {updates}
    Ok(())
}}
"#
    );
    Ok(Some(Persistence {
        folder: folder.to_owned(),
        key: key.to_owned(),
        state: state.to_owned(),
        methods,
    }))
}

fn record(
    value: &serde_json::Value,
    path: &str,
    input: &str,
    logic: &CompiledLogic,
    assignments: &mut String,
    updates: &mut String,
    checks: &mut String,
) -> Result<String> {
    if let Some(ty) = logic.map_types.get(path) {
        let rust_type = match ty {
            Type::Bool => "bool",
            Type::Number => "f64",
            Type::String => "String",
            _ => bail!("unsupported persistence map {path}"),
        };
        let field = logic.state_field(path);
        if *ty == Type::Number {
            checks.push_str(&format!("if !{field}.values().all(|value| value.is_finite()) {{ return Err(String::from({:?})); }}\n", format!("invalid {path}: non-finite number")));
        }
        let local = format!("saved_{}", assignments.len());
        assignments.push_str(&format!(
            "let {local}: std::collections::BTreeMap<String, {rust_type}> = serde_json::from_value(({input}).clone()).map_err(|e| format!(\"invalid {path}: {{e}}\"))?;\n"
        ));
        updates.push_str(&format!("{field} = {local};\n"));
        return Ok(format!("serde_json::json!({field})"));
    }

    let object = value
        .as_object()
        .context("persistence supports only flat scalar records and nested records")?;
    if let Some(fields) = logic.record_fields.get(path) {
        ensure!(
            fields.iter().all(|field| object.contains_key(field))
                && object.keys().all(|field| fields.contains(field)),
            "persistence record {path} cannot have inferred or optional fields"
        );
    }
    let mut entries = Vec::new();
    for (name, field_value) in object {
        let child_path = format!("{path}.{name}");
        let child_input = format!(
            "({input}).get({name:?}).ok_or_else(|| String::from({:?}))?",
            format!("missing {child_path}")
        );
        let output = if field_value.is_object() {
            record(
                field_value,
                &child_path,
                &child_input,
                logic,
                assignments,
                updates,
                checks,
            )?
        } else {
            let ty = logic
                .state
                .get(&child_path)
                .context("unknown persistence field")?;
            let rust_type = match ty {
                Type::Bool => "bool",
                Type::Number => "f64",
                Type::String => "String",
                _ => bail!("unsupported persistence field {child_path}"),
            };
            let field = logic.state_field(&child_path);
            if *ty == Type::Number {
                checks.push_str(&format!(
                    "if !{field}.is_finite() {{ return Err(String::from({:?})); }}\n",
                    format!("invalid {child_path}: non-finite number")
                ));
            }
            let local = format!("saved_{}", assignments.len());
            assignments.push_str(&format!("let {local}: {rust_type} = serde_json::from_value(({child_input}).clone()).map_err(|e| format!(\"invalid {child_path}: {{e}}\"))?;\n"));
            updates.push_str(&format!("{field} = {local};\n"));
            format!("serde_json::json!({field})")
        };
        entries.push(format!("{name:?}: {output}"));
    }
    Ok(format!("serde_json::json!({{{}}})", entries.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::load_rune_document_from_path;
    use std::{fs, path::Path, process::Command};

    #[test]
    fn numeric_snapshots_reject_non_finite_values() {
        let doc = crate::rune_parser::parse_rune(
            r#"
@System
storage = disk
file_type = json
folder = %user_folder%/.example
@Scene/game
persistence = {"key":"game","state":"progress"}
@Logic/game
state:
    progress = {"amount":1,"values":{"one":1}}
action update():
    progress.values["one"] = 2
"#,
        )
        .unwrap();
        let logic = super::super::native_logic::compile_metadata(&doc, "game").unwrap();
        let scene = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "game"])
            .unwrap();
        let code = compile(&doc, scene, &logic).unwrap().unwrap().methods;
        assert!(code.contains("self.f_progress.f_amount.is_finite()"));
        assert!(code.contains("self.f_progress.f_values.values().all"));
        let defaults = &logic.structured["progress"];
        assert!(validate_state(
            defaults,
            &serde_json::json!({"amount": null, "values":{"one":1}}),
            "progress",
            &logic.map_types
        )
        .is_err());
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            r#"
[package]
name = "guppie-persistence-numbers"
version = "0.0.0"
edition = "2021"
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
ryu-js = "1"
"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("src/main.rs"),
            format!(
                r#"
#![allow(dead_code, unused_parens)]
{}
impl State {{ {} }}
fn main() {{
    let mut game = State::default();
    game.f_progress.f_amount = f64::NAN;
    assert!(game.persistence_snapshot().is_err());
    game.f_progress.f_amount = 1.0;
    game.f_progress.f_values.insert("one".into(), f64::INFINITY);
    assert!(game.persistence_snapshot().is_err());
}}
"#,
                logic.source, code
            ),
        )
        .unwrap();
        let output = Command::new("cargo")
            .args(["run", "--quiet", "--offline"])
            .env("RUSTFLAGS", "-Awarnings")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn neon_campaign_persistence_compiles_transactionally() {
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/guppie/neon_circuit/neon_circuit.rune",
        ))
        .unwrap();
        let logic = super::super::native_logic::compile_metadata(&doc, "neon_circuit").unwrap();
        let scene = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "neon_circuit_guppie"])
            .unwrap();
        let persistence = compile(&doc, scene, &logic).unwrap().unwrap();
        let mut invalid = doc.clone();
        invalid
            .sections
            .iter_mut()
            .find(|s| s.path == ["System"])
            .unwrap()
            .kv
            .insert(
                "folder".into(),
                Value::String("%user_folder%/../escape".into()),
            );
        let invalid_scene = invalid
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "neon_circuit_guppie"])
            .unwrap();
        assert!(compile(&invalid, invalid_scene, &logic).is_err());
        let mut invalid_key = doc.clone();
        let invalid_scene = invalid_key
            .sections
            .iter_mut()
            .find(|s| s.path == ["Scene", "neon_circuit_guppie"])
            .unwrap();
        if let Some(Value::Map(binding)) = invalid_scene.kv.get_mut("persistence") {
            binding.insert("key".into(), Value::String("../escape".into()));
        } else {
            panic!("expected persistence map");
        }
        let invalid_scene = invalid_key
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "neon_circuit_guppie"])
            .unwrap();
        assert!(compile(&invalid_key, invalid_scene, &logic).is_err());
        let adapter = super::super::native_scene::compile(&doc, scene, &logic).unwrap();
        let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
        let storage = fs::canonicalize("runtime/guppie/persistence.rs").unwrap();
        assert_eq!(persistence.key, "neon-circuit-save-v1");
        assert_eq!(persistence.folder, "%user_folder%/.neon_circuit");
        let restore = persistence
            .methods
            .split("fn persistence_restore")
            .nth(1)
            .unwrap();
        let last_validation = restore.rfind("map_err").unwrap();
        let first_update = restore.find("self.f_campaign").unwrap();
        assert!(
            last_validation < first_update,
            "restore must validate all fields before modifying state"
        );
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            r#"
[package]
name = "guppie-persistence-test"
version = "0.0.0"
edition = "2021"
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
ryu-js = "1"
tempfile = "3"
anyhow = "1"
"#,
        )
        .unwrap();
        let program = format!(
            r#"
#![allow(dead_code, unused_parens)]
#[path = {lifecycle:?}] mod lifecycle;
#[path = {storage:?}] mod persistence;
{}
{}
fn main() {{
    use lifecycle::Game;
    let mut game = State::default();
    let original = game.persistence_snapshot().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&original).unwrap();
    value["master_clear"] = serde_json::json!(true);
    value["defeated"]["01"] = serde_json::json!(true);
    game.persistence_restore(&value.to_string()).unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&game.persistence_snapshot().unwrap()).unwrap(), value);
    let home = tempfile::tempdir().unwrap();
    let mut store = persistence::Store::under(home.path(), "%user_folder%/.neon_circuit", "neon-circuit-save-v1").unwrap();
    store.save(&game.persistence_snapshot().unwrap()).unwrap();
    let mut reopened = persistence::Store::under(home.path(), "%user_folder%/.neon_circuit", "neon-circuit-save-v1").unwrap();
    let mut game = State::default();
    game.persistence_restore(&reopened.load().unwrap().unwrap()).unwrap();
    lifecycle::Lifecycle::start(30, Default::default(), Default::default(), &mut game).unwrap();
    assert_eq!(game.f_defeated_count, 1.0);
    assert!(game.f_has_progress);
    value["weapons"] = serde_json::json!("invalid");
    let before = game.persistence_snapshot().unwrap();
    assert!(game.persistence_restore(&value.to_string()).is_err());
    assert_eq!(game.persistence_snapshot().unwrap(), before);
    game.a_confirm_new_game();
    store.save(&game.persistence_snapshot().unwrap()).unwrap();
    let mut restarted = State::default();
    restarted.persistence_restore(&reopened.load().unwrap().unwrap()).unwrap();
    lifecycle::Lifecycle::start(30, Default::default(), Default::default(), &mut restarted).unwrap();
    assert!(!restarted.f_has_progress);
}}
"#,
            logic.source, adapter.source
        );
        fs::write(dir.path().join("src/main.rs"), program).unwrap();
        let output = Command::new("cargo")
            .args(["run", "--quiet", "--offline"])
            .env("RUSTFLAGS", "-Awarnings")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
