//! In-process native presentation for interpreted Guppie scenes.
use super::{
    interpreter::Interpreter,
    native_3d,
    native_bindings::{state_value, Binding},
};
use crate::apps::pixel::native_audio;
use serde_json::Value;
use std::{cell::RefCell, collections::BTreeMap};

#[path = "../../../runtime/guppie/audio.rs"]
mod audio;
#[path = "../../../runtime/guppie/gpu_ui.rs"]
mod gpu_ui;
#[path = "../../../runtime/vectormetal-graphics/main.rs"]
#[allow(unused_imports)]
mod graphics;
#[path = "../../../runtime/guppie/host.rs"]
mod host;
#[path = "../../../runtime/guppie/native.rs"]
mod lifecycle;
#[path = "../../../runtime/guppie/meter_text.rs"]
mod meter_text;
#[path = "../../../runtime/guppie/persistence.rs"]
mod persistence;
#[path = "../../../runtime/guppie/window.rs"]
mod window;
#[path = "record.rs"]
pub mod record;

const NATIVE_AUDIO_RUNTIME: &str =
    include_str!("../../../runtime/rune-web/dist/rune-native-audio.js");
pub(crate) fn guppie_audio_runtime() -> &'static str {
    crate::util::runtime_assets::rune_guppie_audio()
}

pub(crate) struct CachedScene3d {
    revision: u64,
    writes: Vec<(String, u64, Vec<u8>)>,
    storage: Vec<(&'static str, u32)>,
    draws: Vec<(&'static str, u32, u32)>,
}

pub struct Game {
    pub interpreter: Interpreter,
    pub bindings: Vec<Binding>,
    pub scene_3d: Option<native_3d::Plan>,
    pub ui: Vec<(String, String)>,
    pub tick_action: String,
    pub(crate) scene_3d_cache: RefCell<Option<CachedScene3d>>,
}

impl Game {
    fn ensure_scene_3d_cache(&self, scene: &native_3d::Plan) -> Result<(), String> {
        let revision = self.interpreter.revision();
        if self
            .scene_3d_cache
            .borrow()
            .as_ref()
            .is_some_and(|cached| cached.revision == revision)
        {
            return Ok(());
        }
        let writes = scene
            .encode(self.interpreter.state())
            .map_err(|e| format!("{e:#}"))?;
        let (storage, draws) = scene.requirements_for_writes(&writes);
        *self.scene_3d_cache.borrow_mut() = Some(CachedScene3d {
            revision,
            writes,
            storage,
            draws,
        });
        Ok(())
    }
}

impl lifecycle::Game for Game {
    type Error = String;

    fn initialize(&mut self) -> Result<(), String> {
        self.interpreter
            .invoke("initialize", &[])
            .map_err(|e| format!("{e:#}"))
    }

    fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<(), String> {
        self.interpreter.tick_action(&self.tick_action, input).map_err(|e| format!("{e:#}"))
    }

    fn command(&mut self, name: &str) -> Result<(), String> {
        self.interpreter
            .invoke(name, &[])
            .map_err(|e| format!("{e:#}"))
    }

    fn has_action(&self, name: &str) -> bool {
        self.interpreter.has_action(name)
    }

    fn command_with_args(
        &mut self,
        name: &str,
        args: &[lifecycle::ActionArgument],
    ) -> Result<(), String> {
        let mut json_args = Vec::with_capacity(args.len());
        for arg in args {
            let v = match arg {
                lifecycle::ActionArgument::Bool(b) => Value::Bool(*b),
                lifecycle::ActionArgument::Number(n) => serde_json::json!(n),
                lifecycle::ActionArgument::String(s) => Value::String(s.clone()),
                lifecycle::ActionArgument::Record(map) => {
                    let mut obj = serde_json::Map::new();
                    for (k, val) in map {
                        let jv = match val {
                            lifecycle::ActionValue::Null => Value::Null,
                            lifecycle::ActionValue::Bool(b) => Value::Bool(*b),
                            lifecycle::ActionValue::Number(n) => serde_json::json!(n),
                            lifecycle::ActionValue::String(s) => Value::String(s.clone()),
                        };
                        obj.insert(k.clone(), jv);
                    }
                    Value::Object(obj)
                }
            };
            json_args.push(v);
        }
        self.interpreter
            .invoke(name, &json_args)
            .map_err(|e| format!("{e:#}"))
    }

    fn drain_audio_events(&mut self) -> Vec<String> {
        self.interpreter.take_audio()
    }

    fn persistence_snapshot(&self) -> Result<String, String> {
        self.interpreter.persistence_snapshot().map_err(|error| format!("{error:#}"))
    }

    fn persistence_restore(&mut self, data: &str) -> Result<(), String> {
        self.interpreter.persistence_restore(data).map_err(|error| format!("{error:#}"))
    }
}

impl host::Snapshot for Game {
    fn storage_requirements(&self) -> Vec<(&'static str, u32)> {
        self.scene_3d.as_ref().map_or_else(Vec::new, |scene| {
            self.ensure_scene_3d_cache(scene)
                .expect("validated 3D snapshot");
            self.scene_3d_cache
                .borrow()
                .as_ref()
                .expect("3D cache populated")
                .storage
                .clone()
        })
    }

    fn draw_counts(&self) -> Vec<(&'static str, u32, u32)> {
        self.scene_3d.as_ref().map_or_else(Vec::new, |scene| {
            self.ensure_scene_3d_cache(scene)
                .expect("validated 3D snapshot");
            self.scene_3d_cache
                .borrow()
                .as_ref()
                .expect("3D cache populated")
                .draws
                .clone()
        })
    }
    fn validate(&self) -> Result<(), String> {
        if let Some(scene) = &self.scene_3d {
            self.ensure_scene_3d_cache(scene)?;
        }
        for binding in &self.bindings {
            binding
                .encode_writes(self.interpreter.state())
                .map_err(|e| format!("{e:#}"))?;
        }
        Ok(())
    }

    fn upload<E>(
        &self,
        mut write: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
    ) -> Result<(), host::SnapshotError<E>> {
        if let Some(scene) = &self.scene_3d {
            self.ensure_scene_3d_cache(scene)
                .map_err(host::SnapshotError::Invalid)?;
            let cache = self.scene_3d_cache.borrow();
            let writes = &cache.as_ref().expect("3D cache populated").writes;
            for (name, offset, bytes) in writes {
                write(name, *offset, bytes).map_err(host::SnapshotError::Upload)?;
            }
            return Ok(());
        }
        let encoded = self
            .bindings
            .iter()
            .map(|binding| {
                binding
                    .encode_writes(self.interpreter.state())
                    .map_err(|error| host::SnapshotError::Invalid(format!("{error:#}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (binding, writes) in self.bindings.iter().zip(encoded) {
            for (offset, bytes) in writes {
                write(&binding.buffer, offset, &bytes).map_err(host::SnapshotError::Upload)?;
            }
        }
        Ok(())
    }
}

impl host::Display for Game {
    fn display(&self) -> Vec<(String, String)> {
        self.ui
            .iter()
            .map(|(name, path)| {
                if let Some(inner) = path.strip_prefix("meter(").and_then(|value| value.strip_suffix(')')) {
                    let (field, index) = inner.split_once(',').expect("validated meter binding");
                    let index: usize = index.trim().parse().expect("validated meter index");
                    let value = state_value(self.interpreter.state(), field.trim())
                        .expect("interpreter validates meter array");
                    let text = value.as_array().expect("validated meter array").get(index)
                        .map(|item| meter_text::meter_text(
                            item.get("label").and_then(Value::as_str).expect("validated meter label"),
                            item.get("value").and_then(Value::as_f64),
                            item.get("max").and_then(Value::as_f64),
                        )).unwrap_or_default();
                    return (name.clone(), text);
                }
                let optional = path.strip_prefix("optional(").and_then(|value| value.strip_suffix(')'));
                let paragraphs = path.strip_prefix("paragraphs(").and_then(|value| value.strip_suffix(')'));
                if let Some(inner) = optional.or(paragraphs) {
                    let text = match state_value(self.interpreter.state(), inner.trim()) {
                        Ok(Value::String(value)) => value.clone(),
                        Ok(Value::Number(value)) => value.as_f64().expect("validated numeric UI state").to_string(),
                        Ok(Value::Bool(value)) => value.to_string(),
                        Ok(Value::Null) | Err(_) => String::new(),
                        Ok(_) => unreachable!("validated optional UI scalar"),
                    };
                    return (name.clone(), if paragraphs.is_some() { text.replace('|', "\n") } else { text });
                }
                if let Some(inner) = path.strip_prefix("selected(").and_then(|value| value.strip_suffix(')')) {
                    let (field, index) = inner.split_once(',').expect("validated selection binding");
                    let index: usize = index.trim().parse().expect("validated selection index");
                    let selected = state_value(self.interpreter.state(), field.trim())
                        .ok()
                        .and_then(Value::as_f64)
                        .is_some_and(|value| value == index as f64);
                    return (name.clone(), if selected { ">".into() } else { String::new() });
                }
                if let Some(root) = path.strip_suffix(".length") {
                    if let Ok(value) = state_value(self.interpreter.state(), root) {
                        if let Some(items) = value.as_array() {
                            return (name.clone(), items.len().to_string());
                        }
                    }
                }
                let value = state_value(self.interpreter.state(), path)
                    .expect("interpreter validates UI state before rendering");
                let text = match value {
                    Value::String(value) => value.clone(),
                    Value::Number(value) => value
                        .as_f64()
                        .expect("interpreter validates numeric UI state")
                        .to_string(),
                    other => other.to_string(),
                };
                (name.clone(), text)
            })
            .collect()
    }
}

pub fn run(
    config_json: &str,
    game: Game,
    tick_rate: u32,
    keys: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    styles: &[(&str, [f32; 2], f32, [f32; 4])],
    panels: &[(&str, [f32; 4], [f32; 4])],
    effects: [String; 3],
    glyphs: [[u8; 8]; 128],
    audio: &str,
    persistence_config: Option<(&str, &str)>,
) -> anyhow::Result<()> {
    let config = serde_json::from_str(config_json)?;
    window::run(
        config,
        game,
        tick_rate,
        keys,
        commands,
        styles.to_vec(),
        panels.to_vec(),
        effects,
        glyphs,
        audio,
        persistence_config,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apps::guppie::native_ui, cli::vectormetal::graphics as compiler, rune_parser::parse_rune,
    };
    use host::{Display, Snapshot};

    #[test]
    fn neon_campaign_persists_across_preview_sessions() {
        use crate::apps::guppie::{native_logic, native_persistence};
        use crate::rune_parser::load_rune_document_from_path;
        use std::path::Path;

        let doc = load_rune_document_from_path(Path::new(
            "examples/games/guppie/neon_circuit/neon_circuit.rune",
        )).unwrap();
        let logic = native_logic::compile_metadata(&doc, "neon_circuit").unwrap();
        let scene = doc.sections.iter().find(|s| s.path == ["Scene", "neon_circuit_guppie"]).unwrap();
        let config = native_persistence::compile(&doc, scene, &logic).unwrap().unwrap();
        let home = tempfile::tempdir().unwrap();
        let mut store = persistence::Store::under(home.path(), &config.folder, &config.key).unwrap();
        let mut first = Interpreter::with_metadata(&doc, "neon_circuit", &logic).unwrap();
        first.configure_persistence(&config, &logic).unwrap();
        first.invoke("initialize", &[]).unwrap();
        first.invoke("redeem_super_code", &[serde_json::json!({"code":"SUPERCODE"})]).unwrap();
        assert_eq!(first.state()["campaign"]["weapons"]["volt"], true);
        store.save(&first.persistence_snapshot().unwrap()).unwrap();

        let mut second = Interpreter::with_metadata(&doc, "neon_circuit", &logic).unwrap();
        second.configure_persistence(&config, &logic).unwrap();
        let mut reopened = persistence::Store::under(home.path(), &config.folder, &config.key).unwrap();
        second.persistence_restore(&reopened.load().unwrap().unwrap()).unwrap();
        second.invoke("initialize", &[]).unwrap();
        assert_eq!(second.state()["campaign"]["weapons"]["volt"], true);
        assert_eq!(second.state()["has_progress"], true);
        let before = second.persistence_snapshot().unwrap();
        let mut invalid: Value = serde_json::from_str(&before).unwrap();
        invalid["weapons"] = serde_json::json!("invalid");
        assert!(second.persistence_restore(&invalid.to_string()).is_err());
        assert_eq!(second.persistence_snapshot().unwrap(), before);
        second.invoke("confirm_new_game", &[]).unwrap();
        reopened.save(&second.persistence_snapshot().unwrap()).unwrap();
        let mut third = Interpreter::with_metadata(&doc, "neon_circuit", &logic).unwrap();
        third.configure_persistence(&config, &logic).unwrap();
        third.persistence_restore(&reopened.load().unwrap().unwrap()).unwrap();
        third.invoke("initialize", &[]).unwrap();
        assert_eq!(third.state()["has_progress"], false);
    }

    #[test]
    fn captured_meter_bindings_follow_interpreted_state() {
        let doc = parse_rune(r#"
@Logic/game
state:
    ui = {"meters":[]}
action show():
    meters = [{"label":"PLAYER","value":4,"max":8}]
    ui = {"meters":meters}
action update():
    meters[0].value = 2
action hide():
    ui = {"meters":[]}
@UI/hud
layout = top
bindings:
    first = meter(ui.meters, 0)
    second = meter(ui.meters, 1)
styles:
    first = [0,0,1,1,1,1,1]
    second = [0,20,1,1,1,1,1]
"#).unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let ui = doc.sections.iter().find(|section| section.path == ["UI", "hud"]).unwrap();
        native_ui::compile(ui, &logic).unwrap();
        for invalid in ["meter(ui.meters, 1024)", "meter(ui.meters, -1)", "meter(ui.unknown, 0)", "meter(ui.meters, nope)"] {
            let bad = parse_rune(&format!("@UI/hud\nlayout = top\nbindings:\n    first = {invalid}\nstyles:\n    first = [0,0,1,1,1,1,1]\n")).unwrap();
            assert!(native_ui::compile(&bad.sections[0], &logic).is_err(), "{invalid}");
        }
        let mut game = Game {
            tick_action: "tick".into(),
            interpreter, bindings: Vec::new(), scene_3d: None,
            ui: vec![("first".into(), "meter(ui.meters, 0)".into()),
                ("second".into(), "meter(ui.meters, 1)".into())],
            scene_3d_cache: RefCell::new(None),
        };
        assert!(game.display().iter().all(|(_, value)| value.is_empty()));
        game.interpreter.invoke("show", &[]).unwrap();
        assert_eq!(game.display()[0].1, "PLAYER [########--------] 4/8");
        assert!(game.display()[1].1.is_empty());
        game.interpreter.invoke("update", &[]).unwrap();
        assert_eq!(game.display()[0].1, "PLAYER [####------------] 2/8");
        game.interpreter.invoke("hide", &[]).unwrap();
        assert!(game.display()[0].1.is_empty());
    }

    #[test]
    fn optional_menu_bindings_match_native_visibility() {
        let doc = parse_rune(
            r#"
@Logic/game
state:
    ui = {"panel":null}
action show():
    ui.panel = {"title":"MENU","body":"FIRST|SECOND","choices":["ONE","TWO"],"selected":1}
action show_single():
    ui.panel = {"title":"MENU","body":"READY","choices":["ONE"],"selected":0}
action hide():
    ui.panel = null
@UI/hud
layout = top
bindings:
    title = optional(ui.panel.title)
    body = paragraphs(ui.panel.body)
    first = optional(ui.panel.choices[0])
    second = optional(ui.panel.choices[1])
    selected0 = selected(ui.panel.selected, 0)
    selected1 = selected(ui.panel.selected, 1)
styles:
    title = [0,0,1,1,1,1,1]
    body = [0,0,1,1,1,1,1]
    first = [0,1,1,1,1,1,1]
    second = [0,2,1,1,1,1,1]
    selected0 = [0,3,1,1,1,1,1]
    selected1 = [0,4,1,1,1,1,1]
"#,
        ).unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let ui = doc.sections.iter().find(|section| section.path == ["UI", "hud"]).unwrap();
        native_ui::compile(ui, &logic).unwrap();
        let bindings = ui.series["bindings"].iter().map(|row| {
            let (name, value) = row.as_str().unwrap().split_once('=').unwrap();
            (name.trim().to_owned(), value.trim().to_owned())
        }).collect();
        let mut game = Game { interpreter, bindings: Vec::new(), scene_3d: None, ui: bindings, tick_action: "tick".into(), scene_3d_cache: RefCell::new(None) };
        assert!(game.display().iter().all(|(_, value)| value.is_empty()));
        game.interpreter.invoke("show", &[]).unwrap();
        let values = game.display().into_iter().map(|(_, value)| value).collect::<Vec<_>>();
        assert_eq!(values, ["MENU", "FIRST\nSECOND", "ONE", "TWO", "", ">"]);
        game.interpreter.invoke("show_single", &[]).unwrap();
        let values = game.display().into_iter().map(|(_, value)| value).collect::<Vec<_>>();
        assert_eq!(values, ["MENU", "READY", "ONE", "", ">", ""]);
        game.interpreter.invoke("hide", &[]).unwrap();
        assert!(game.display().iter().all(|(_, value)| value.is_empty()));
    }

    #[test]
    fn terrain_lights_and_glass_do_not_inflate_model_counts() {
        let source = include_str!("../../../examples/guppie/voxel-movement-probe.rune")
            .replace("world = world\n", "world = world\nlights = lights\n")
            .replace("contact_shadow = 0.72", "contact_shadow = 0.72\nglass = [4,8]")
            .replace("    objects = []", "    objects = []\n    lights = []")
            .replace(
                "    world = voxel_world",
                "    lights.push({\"x\":1,\"y\":1,\"z\":1,\"radius\":2,\"intensity\":1,\"color\":\"#ffffff\"})\n    world = voxel_world",
            );
        let doc = parse_rune(&source).unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "voxel_movement_probe").unwrap();
        let section = doc.sections.iter().find(|s| s.path == ["Scene", "voxel_movement_probe"]).unwrap();
        let scene = native_3d::compile(&doc, section, &logic, [960., 540.]).unwrap();
        assert!(scene.shader.contains("let world_hit"));
        assert!(scene.shader.contains("let delta = hit_point - light.position.xyz;"));
        let plan = scene.plan;
        let mut game = Game { interpreter, bindings: Vec::new(), scene_3d: Some(plan), ui: Vec::new(), tick_action: "tick".into(), scene_3d_cache: RefCell::new(None) };
        assert_eq!(game.storage_requirements(), [("objects", 0), ("terrain_data", 2)]);
        assert_eq!(game.draw_counts(), [("Models", 0, 1), ("Terrain", 6, 1), ("Glass", 6, 1)]);
        game.interpreter.invoke("initialize", &[]).unwrap();
        let storage = game.storage_requirements();
        assert_eq!(storage[0], ("objects", 2));
        assert!(storage[1].1 > 2);
        assert_eq!(game.draw_counts(), [("Models", 72, 1), ("Terrain", 6, 1), ("Glass", 6, 1)]);
        let mut writes = Vec::new();
        game.upload(|name, offset, data| {
            writes.push((name.to_owned(), offset, data.to_vec()));
            Ok::<(), ()>(())
        }).unwrap();
        assert_eq!(writes.iter().filter(|(name, _, _)| name == "lights").count(), 8);
        assert_eq!(writes.iter().filter(|(name, _, _)| name == "terrain_data").count(), storage[1].1 as usize);
        assert_eq!(f32::from_ne_bytes(writes[0].2[28..32].try_into().unwrap()), 2.0);
    }

    #[test]
    fn structured_ui_uses_validated_interpreter_state() {
        let doc = parse_rune(
            r#"
@Logic/game
state:
    things = [{"x":2,"name":"crate"}]
action tick(input):
    things[0].x += 0.5
    things[0].name = "moved"
@UI/hud
layout = top
bindings:
    title = things[0].name
    position = things[0].x
styles:
    title = [0, 0, 1, 1, 1, 1, 1]
    position = [0, 1, 1, 1, 1, 1, 1]
"#,
        )
        .unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let section = doc
            .sections
            .iter()
            .find(|section| section.path == ["UI", "hud"])
            .unwrap();
        native_ui::compile(section, &logic).unwrap();
        let mut game = Game {
            tick_action: "tick".into(),
            interpreter,
            bindings: Vec::new(),
            scene_3d: None,
            ui: vec![
                ("title".into(), "things[0].name".into()),
                ("position".into(), "things[0].x".into()),
            ],
            scene_3d_cache: RefCell::new(None),
        };
        assert_eq!(
            game.display(),
            [
                ("title".into(), "crate".into()),
                ("position".into(), "2".into())
            ]
        );
        game.interpreter.tick(&BTreeMap::new()).unwrap();
        assert_eq!(
            game.display(),
            [
                ("title".into(), "moved".into()),
                ("position".into(), "2.5".into())
            ]
        );
    }

    #[test]
    fn dynamic_collection_length_updates_ui() {
        let doc = parse_rune(
            r#"
@Scene/demo
logic = game
things = ["items"]
@Logic/game
state:
    items = []
action add():
    items.push({"x":0,"y":0,"model":"red"})
@UI/hud
layout = top
bindings:
    count = items.length
styles:
    count = [0, 0, 1, 1, 1, 1, 1]
"#,
        )
        .unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let ui = doc
            .sections
            .iter()
            .find(|s| s.path == ["UI", "hud"])
            .unwrap();
        native_ui::compile(ui, &logic).unwrap();
        let mut game = Game {
            tick_action: "tick".into(),
            interpreter,
            bindings: Vec::new(),
            scene_3d: None,
            ui: vec![("count".into(), "items.length".into())],
            scene_3d_cache: RefCell::new(None),
        };
        assert_eq!(game.display(), [("count".into(), "0".into())]);
        game.interpreter.invoke("add", &[]).unwrap();
        assert_eq!(game.display(), [("count".into(), "1".into())]);
    }

    #[test]
    fn dynamic_collection_binding_uploads_and_clears_slots() {
        let doc = parse_rune(
            r#"
@Logic/game
state:
    balls = []
action add():
    balls.push({"x":3,"y":4})
action clear():
    balls = []
"#,
        )
        .unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let buffers = [super::super::native_bindings::Buffer {
            name: "items".into(),
            count: 2,
            stride: 8,
            fields: vec![("position".into(), "vec2f".into())],
        }];
        let bindings = super::super::native_bindings::plan(
            &logic,
            &buffers,
            &["items[].position = [balls[].x, balls[].y]".into()],
        )
        .unwrap();
        let mut game = Game {
            tick_action: "tick".into(),
            interpreter,
            bindings,
            scene_3d: None,
            ui: Vec::new(),
            scene_3d_cache: RefCell::new(None),
        };
        game.interpreter.invoke("add", &[]).unwrap();
        let mut writes = Vec::new();
        game.upload(|name, offset, bytes| {
            writes.push((name.to_owned(), offset, bytes.to_vec()));
            Ok::<(), String>(())
        })
        .unwrap();
        assert_eq!(writes.len(), 2);
        assert_eq!(
            writes[0].2,
            [3.0_f32, 4.0]
                .iter()
                .flat_map(|v| v.to_ne_bytes())
                .collect::<Vec<_>>()
        );
        assert_eq!(writes[1].2, vec![0; 8]);
        game.interpreter.invoke("clear", &[]).unwrap();
        writes.clear();
        game.upload(|name, offset, bytes| {
            writes.push((name.to_owned(), offset, bytes.to_vec()));
            Ok::<(), String>(())
        })
        .unwrap();
        assert_eq!(writes[0].2, vec![0; 8]);
        game.interpreter.invoke("add", &[]).unwrap();
        game.interpreter.invoke("add", &[]).unwrap();
        game.interpreter.invoke("add", &[]).unwrap();
        writes.clear();
        assert!(game
            .upload(|name, offset, bytes| {
                writes.push((name.to_owned(), offset, bytes.to_vec()));
                Ok::<(), String>(())
            })
            .is_err());
        assert!(writes.is_empty());
    }

    #[test]
    #[ignore = "requires a native GPU"]
    fn interpreted_3d_upload_renders_depth_and_movement() -> anyhow::Result<()> {
        let doc = parse_rune(
            r##"
@Palette/colors
colors = {"r":"#ff0000","g":"#00ff00"}
@Model/red
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/green
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g"}
@Scene/demo
logic = demo
camera = player
things = ["objects", "more"]
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}
    objects = [{"x":2,"y":0,"model":"red"},{"x":4,"y":0,"model":"green"}]
    more = []
action tick(input):
    objects[0].y += 2
action add():
    more.push({"x":2,"y":0,"model":"red"})
action remove():
    delete more[0]
action clear():
    more = []
"##,
        )?;
        let (interpreter, logic) = Interpreter::new(&doc, "demo")?;
        let section = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "demo"])
            .unwrap();
        let scene = native_3d::compile(&doc, section, &logic, [128., 128.])?;
        let config = serde_json::from_value(serde_json::to_value(
            compiler::compile_with_growable_buffers(&scene.shader, &["objects"])?,
        )?)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (mut gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
        let mut game = Game {
            tick_action: "tick".into(),
            interpreter,
            bindings: Vec::new(),
            scene_3d: Some(scene.plan),
            ui: Vec::new(),
            scene_3d_cache: RefCell::new(None),
        };
        let mut render = |game: &Game| -> anyhow::Result<Vec<u8>> {
            game.validate().map_err(anyhow::Error::msg)?;
            for (name, count) in game.storage_requirements() {
                gpu.grow_storage(name, count)?;
            }
            game.upload(|name, offset, data| gpu.upload_storage(name, offset, data))?;
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            gpu.render_with_draw_counts(
                &texture.create_view(&Default::default()),
                graphics::Frame {
                    resolution: [128., 128.],
                    time: 0.,
                    delta: 0.,
                    pointer: [0.; 2],
                    pressed: 0,
                    index: 0,
                    scroll: 0.,
                    scroll_velocity: 0.,
                },
                &game.draw_counts(),
            )?;
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 128 * 128 * 4,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(512),
                        rows_per_image: Some(128),
                    },
                },
                wgpu::Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
            );
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    tx.send(result).unwrap();
                });
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            Ok(buffer.slice(..).get_mapped_range().to_vec())
        };
        let before = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(
            before[center] > 150 && before[center + 1] < 5,
            "near red must occlude green"
        );
        game.interpreter.tick(&BTreeMap::new())?;
        let after = render(&game)?;
        assert!(
            after[center + 1] > 150 && after[center] < 5,
            "moving red must reveal green"
        );
        game.interpreter.invoke("add", &[])?;
        let added = render(&game)?;
        assert!(
            added[center] > 150 && added[center + 1] < 5,
            "dynamic red must occlude green"
        );
        game.interpreter.invoke("remove", &[])?;
        let removed = render(&game)?;
        assert_eq!(removed, after, "removed dynamic slots must be cleared");
        for _ in 0..40 {
            game.interpreter.invoke("add", &[])?;
        }
        assert_eq!(game.draw_counts(), [("Models", 42 * 36, 1)]);
        let many = render(&game)?;
        assert!(many[center] > 150 && many[center + 1] < 5);
        game.interpreter.invoke("clear", &[])?;
        assert_eq!(
            render(&game)?,
            after,
            "shrinking draw must hide stale instances"
        );
        Ok(())
    }
}
