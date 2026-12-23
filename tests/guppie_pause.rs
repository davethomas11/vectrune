use rune_runtime::apps::guppie::{interpreter::Interpreter, native_logic, native_scene};
use rune_runtime::rune_parser::{load_rune_document_from_path, parse_rune};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[test]
fn scene_tick_override_runs_in_native_adapter() {
    let doc = parse_rune(r#"
@Scene/demo
logic = game
controls = demo
tick = frame
@Controls/demo
@Logic/game
state:
    count = 0
action initialize:
action tick(input):
    count = count + 100
action frame(input):
    count = count + 1
"#).unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let scene = doc.sections.iter().find(|section| section.path == ["Scene", "demo"]).unwrap();
    let adapter = native_scene::compile(&doc, scene, &logic).unwrap();
    let mut invalid = scene.clone();
    invalid.kv.insert("tick".into(), rune_runtime::rune_ast::Value::String("missing".into()));
    assert!(native_scene::compile(&doc, &invalid, &logic).is_err());
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(r#"
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
use lifecycle::Game;
fn main() {{
    let mut game = State::default();
    game.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(game.f_count, 1.0);
}}
"#, logic.source, adapter.source);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("scene.rs");
    let binary = dir.path().join("scene");
    fs::write(&file, harness).unwrap();
    let result = Command::new("rustc").args(["--edition=2021", "-Awarnings"])
        .arg(&file).arg("-o").arg(&binary).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn neon_pause_freezes_ticks_and_routes_menu_actions() {
    let doc = load_rune_document_from_path(Path::new("examples/games/guppie/neon_circuit/neon_circuit.rune")).unwrap();
    let (mut game, _) = Interpreter::new(&doc, "neon_circuit").unwrap();
    game.invoke("initialize", &[]).unwrap();
    game.invoke("guppie_advance", &[]).unwrap();
    game.invoke("guppie_advance", &[]).unwrap();
    assert_eq!(game.state()["status"], "playing");
    assert_eq!(game.state()["guide"], "");
    let wheel = BTreeMap::from([("weapon_wheel".to_owned(), true)]);
    for _ in 0..2 {
        game.tick_action("guppie_tick", &wheel).unwrap();
    }
    assert_eq!(game.state()["rack"], "PULSE BUSTER");
    assert_eq!(game.state()["equipped"][0], " ");
    assert_eq!(game.state()["locked"][0], "");
    assert_eq!(game.state()["locked"][1], " ");
    game.tick_action("guppie_tick", &BTreeMap::new()).unwrap();
    game.tick_action("guppie_tick", &BTreeMap::new()).unwrap();
    let ticks = game.state()["ticks"].clone();
    game.invoke("guppie_pause", &[]).unwrap();
    assert_eq!(game.state()["guppie_paused"], true);
    assert_eq!(game.state()["guide"], "CONTROLS");
    for _ in 0..3 {
        game.tick_action("guppie_tick", &BTreeMap::new()).unwrap();
    }
    assert_eq!(game.state()["ticks"], ticks);
    let down = BTreeMap::from([("duck".to_owned(), true)]);
    game.tick_action("guppie_tick", &down).unwrap();
    game.tick_action("guppie_tick", &down).unwrap();
    assert_eq!(game.state()["pause_selected"], 1);
    game.tick_action("guppie_tick", &BTreeMap::new()).unwrap();
    game.tick_action("guppie_tick", &down).unwrap();
    assert_eq!(game.state()["pause_selected"], 2);
    game.invoke("guppie_advance", &[]).unwrap();
    assert_eq!(game.state()["status"], "select");
    assert_eq!(game.state()["guppie_paused"], false);
    assert_eq!(game.state()["guppie_pause_title"], "");
    assert!(game.state()["keymap"].is_null());
    game.invoke("guppie_back", &[]).unwrap();
    assert_eq!(game.state()["exit_row"], "EXIT");
    game.tick_action("guppie_tick", &down).unwrap();
    assert_eq!(game.state()["focus"]["menu"], 1);
    game.invoke("guppie_advance", &[]).unwrap();
    assert_eq!(game.state()["session_closed"], true);
    let ticks = game.state()["ticks"].clone();
    game.tick_action("guppie_tick", &down).unwrap();
    game.invoke("guppie_advance", &[]).unwrap();
    assert_eq!(game.state()["ticks"], ticks);
    assert!(game.state()["ui"]["panel"].is_null());
}
