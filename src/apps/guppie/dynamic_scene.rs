//! Shared renderer-facing schema for variable-shaped 3D game state.
//! Native builds add compiled action bodies after this pass.
use super::native_logic::{parse_game_logic, CompiledLogic, Type};
use crate::{
    apps::game_controls,
    rune_ast::{RuneDocument, Section},
};
use anyhow::{ensure, Context, Result};
use serde_json::Value;

fn fields(out: &mut CompiledLogic, path: String, value: &Value) {
    let ty = match value {
        Value::Bool(_) => Type::Bool,
        Value::String(_) => Type::String,
        Value::Number(_) => Type::Number,
        Value::Object(record) => {
            for (key, field) in record {
                fields(out, format!("{path}.{key}"), field);
            }
            return;
        }
        _ => return,
    };
    out.state.insert(path, ty);
}

pub fn compile(doc: &RuneDocument, scene: &Section, name: &str) -> Result<CompiledLogic> {
    let logic = parse_game_logic(doc, name)?;
    let mut out = CompiledLogic::default();
    let profile =
        game_controls::compile_with_escape_binding(doc, scene)?.context("missing controls")?;
    out.inputs = profile["keys"]
        .as_object()
        .context("missing keys")?
        .values()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    out.actions = logic
        .actions
        .into_iter()
        .map(|(key, action)| (key, action.params))
        .collect();
    out.sound_names = crate::apps::rune_web::parser::parse_audio_definitions(doc)
        .map_err(anyhow::Error::msg)?
        .0
        .into_keys()
        .collect();
    out.uses_side_levels = doc
        .sections
        .iter()
        .any(|s| s.path.first().is_some_and(|p| p == "SideMap"));
    let things: Vec<String> = match scene.kv["things"].to_json() {
        Value::String(raw) => serde_json::from_str(&raw)?,
        value => serde_json::from_value(value)?,
    };
    let camera = scene
        .kv
        .get("camera")
        .and_then(|v| v.as_str())
        .context("missing camera")?;
    let world = scene.kv.get("world").and_then(|v| v.as_str());
    let persistence = scene
        .kv
        .get("persistence")
        .map(|v| v.to_json())
        .unwrap_or_default();
    for (key, source) in logic.state {
        let value: Value =
            serde_json::from_str(&source).with_context(|| format!("initial state {key}"))?;
        if Some(key.as_str()) == world {
            ensure!(value.is_null(), "world must start null");
            out.state.insert(key.clone(), Type::OptionalVoxelWorld);
            out.voxel_worlds.insert(key.clone());
        } else if things.contains(&key) {
            if value.is_array() {
                out.dynamic_collections.insert(key.clone());
            } else {
                ensure!(value.is_object(), "expected model or collection {key}");
                out.host_records.insert(key.clone());
            }
        } else if key == camera || persistence["state"] == key || !value.is_object() {
            fields(&mut out, key.clone(), &value);
        }
        out.structured.insert(key, value);
    }
    Ok(out)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::apps::guppie::{interpreter::Interpreter, native_3d};
    use crate::rune_parser::load_rune_document_from_path;
    use std::path::Path;

    #[test]
    fn campaign_restores_dynamic_state_and_encodes_the_world() -> Result<()> {
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/guppie/starfall/campaign.rune",
        ))?;
        let scene = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "starfall"])
            .unwrap();
        let metadata = compile(&doc, scene, "starfall")?;
        let plan = native_3d::compile(&doc, scene, &metadata, [864.0, 540.0])?.plan;
        let mut game = Interpreter::with_metadata(&doc, "starfall", &metadata)?;
        game.invoke("initialize", &[])?;
        plan.encode(game.state())?;
        game.invoke("board", &[])?;
        game.invoke("board", &[])?;
        let enemies = game.state()["enemies"].clone();
        assert!(!enemies.as_array().unwrap().is_empty());
        game.invoke("enter_upgrade_vault", &[serde_json::json!("jets")])?;
        assert_eq!(game.state()["sector_id"], "jet_vault");
        plan.encode(game.state())?;
        game.invoke("leave_upgrade_vault", &[])?;
        assert_eq!(game.state()["sector_id"], "station");
        assert_eq!(game.state()["enemies"], enemies);
        plan.encode(game.state())?;
        Ok(())
    }
}
