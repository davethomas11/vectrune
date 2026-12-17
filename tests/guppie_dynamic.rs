use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_3d, native_logic, native_scene, native_ui},
    cli::vectormetal::graphics,
    rune_parser::parse_rune,
};
use std::{fs, path::Path, process::Command};

const SOURCE: &str = r##"
@Palette/colors
colors = {"r":"#ff0000","g":"#00ff00"}
@Model/red
palette = colors
blocks:
    {"from":[-4,-4,0],"size":[8,8,8],"color":"r"}
@Model/green
palette = colors
blocks:
    {"from":[-4,-4,0],"size":[8,8,8],"color":"g"}
@Scene/demo
logic = demo
controls = demo
camera = player
things = ["objects"]
@Controls/demo
keys:
    KeyA -> left
commands:
    KeyB -> invalid
    KeyC -> add
    KeyD -> makebad
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0}
    objects = []
    count = 0
    index = 1
action initialize():
    objects = []
action tick(input):
    stop when objects.length == 0
    objects[index].x += 1
action add():
    objects.push({"x":2 + count,"y":0,"model":"red","visible":true})
    array.push(objects, {"x":4,"y":0,"model":"green"})
    count = objects.length
action remove():
    delete objects[0]
action hide():
    objects[0].visible = false
    objects = objects.filter(item => item.visible == true)
action clear():
    objects = []
action invalid():
    objects[0].x = 2
action move_selected():
    objects[index].y = objects[0].x + 2
action makebad():
    index = -1
action unknown():
    objects.push({"x":1,"y":0,"model":"missing"})
"##;

#[test]
fn interpreter_dynamic_collections_match_native_operations() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, section, &logic, [128., 128.])
        .unwrap()
        .plan;
    game.invoke("initialize", &[]).unwrap();
    let empty = plan.encode(game.state()).unwrap();
    assert_eq!(empty.len(), 1);
    game.invoke("add", &[]).unwrap();
    assert_eq!(game.state()["objects"].as_array().unwrap().len(), 2);
    assert_eq!(game.state()["count"], 2);
    assert_eq!(game.state()["objects"][0]["scale"], 1);
    game.invoke("move_selected", &[]).unwrap();
    assert_eq!(game.state()["objects"][1]["y"], 4);
    game.invoke("remove", &[]).unwrap();
    assert_eq!(game.state()["objects"][0]["model"], "green");
    game.invoke("hide", &[]).unwrap();
    assert_eq!(plan.encode(game.state()).unwrap(), empty);
    game.invoke("add", &[]).unwrap();
    game.invoke("clear", &[]).unwrap();
    assert!(game.invoke("invalid", &[]).is_err());
    assert!(game
        .invoke("add", &[])
        .unwrap_err()
        .to_string()
        .contains("faulted"));
    let (mut unknown, _) = Interpreter::new(&doc, "demo").unwrap();
    unknown.invoke("unknown", &[]).unwrap();
    assert!(plan
        .encode(unknown.state())
        .unwrap_err()
        .to_string()
        .contains("unknown model"));
}

#[test]
fn interpreter_dynamic_rejects_invalid_indices_and_capacity() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut game, _) = Interpreter::new(&doc, "demo").unwrap();
    game.invoke("add", &[]).unwrap();
    game.invoke("makebad", &[]).unwrap();
    assert!(game.invoke("move_selected", &[]).is_err());
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    for _ in 0..512 {
        full.invoke("add", &[]).unwrap();
    }
    assert_eq!(full.state()["objects"].as_array().unwrap().len(), 1024);
    assert!(full
        .invoke("add", &[])
        .unwrap_err()
        .to_string()
        .contains("capacity 1024"));
}

#[test]
fn interpreter_checks_all_dynamic_accesses() {
    for index in ["-1", "0.5", "2", "1 / 0", "0 / 0"] {
        for statement in [
            format!("objects[{index}].x = 4"),
            format!("count = objects[{index}].x"),
            format!("delete objects[{index}]"),
            format!("objects.push({{\"x\":objects[{index}].x,\"y\":0,\"model\":\"red\"}})"),
        ] {
            let source = SOURCE.replace(
                "action makebad():\n    index = -1",
                &format!("action makebad():\n    {statement}"),
            );
            let doc = parse_rune(&source).unwrap();
            let (mut game, _) = Interpreter::new(&doc, "demo").unwrap();
            game.invoke("add", &[]).unwrap();
            assert!(game.invoke("makebad", &[]).is_err(), "{statement}");
        }
    }
}

#[test]
fn interpreter_supports_computed_index_compound_assignment() {
    let source = SOURCE.replace(
        "    objects[index].y = objects[0].x + 2",
        "    objects[index - 1].y += objects[0].x + 2",
    );
    let doc = parse_rune(&source).unwrap();
    let (mut game, _) = Interpreter::new(&doc, "demo").unwrap();
    game.invoke("add", &[]).unwrap();
    game.invoke("move_selected", &[]).unwrap();
    assert_eq!(game.state()["objects"][0]["y"], 4, "{:?}", game.state());
}

#[test]
fn interpreter_dynamic_gpu_writes_match_compiled() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    for step in 0..5 {{
        match step {{ 0 => game.a_initialize(), 1 => game.a_add(), 2 => game.a_move_selected(),
            3 => game.a_remove(), _ => game.a_hide() }}
        let mut writes = Vec::new();
        game.upload(|name, offset, bytes| {{ writes.push((name.to_owned(), offset, bytes.to_vec())); Ok::<(), ()>(()) }}).unwrap();
        for (name, offset, bytes) in writes {{ println!("{{name}} {{offset}} {{bytes:?}}"); }}
    }}
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parity.rs");
    let binary = dir.path().join("parity");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(binary).output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let mut lines = text.lines();
    for action in ["initialize", "add", "move_selected", "remove", "hide"] {
        game.invoke(action, &[]).unwrap();
        for (name, offset, bytes) in scene.plan.encode(game.state()).unwrap() {
            assert_eq!(
                lines.next().unwrap(),
                format!("{name} {offset} {bytes:?}"),
                "{action}"
            );
        }
    }
    assert!(lines.next().is_none());
}

#[test]
fn live_scene_limits_apply_across_collections() {
    let source = SOURCE
        .replace("things = [\"objects\"]", "things = [\"objects\", \"other\"]")
        .replace("    objects = []\n    count", "    objects = []\n    other = []\n    count")
        .replace("action unknown():", "action add_other():\n    other.push({\"x\":1,\"y\":0,\"model\":\"red\"})\naction unknown():");
    let doc = parse_rune(&source).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, section, &logic, [128., 128.])
        .unwrap()
        .plan;
    for _ in 0..512 {
        game.invoke("add", &[]).unwrap();
    }
    assert_eq!(plan.encode(game.state()).unwrap().len(), 1025);
    game.invoke("add_other", &[]).unwrap();
    assert!(plan
        .encode(game.state())
        .unwrap_err()
        .to_string()
        .contains("1024 instances"));
}

#[test]
fn live_part_budget_counts_actual_model_instances() {
    let block = "    {\"from\":[-4,-4,0],\"size\":[8,8,8],\"color\":\"r\"}\n";
    let source = SOURCE.replacen(block, &block.repeat(18), 1);
    let doc = parse_rune(&source).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, section, &logic, [128., 128.])
        .unwrap()
        .plan;
    for _ in 0..431 {
        game.invoke("add", &[]).unwrap();
    }
    assert!(plan.encode(game.state()).is_ok());
    game.invoke("add", &[]).unwrap();
    assert!(plan.encode(game.state()).is_err());
}

#[test]
fn compiled_scene_enforces_live_scene_budgets() {
    let block = "    {\"from\":[-4,-4,0],\"size\":[8,8,8],\"color\":\"r\"}\n";
    let source = SOURCE
        .replacen(block, &block.repeat(18), 1)
        .replace("things = [\"objects\"]", "things = [\"objects\", \"other\"]")
        .replace(
            "    objects = []\n    count",
            "    objects = []\n    other = []\n    count",
        )
        .replace(
            "action unknown():",
            "action add_other():\n    other.push({\"x\":1,\"y\":0,\"model\":\"green\"})\naction unknown():",
        );
    let doc = parse_rune(&source).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut parts = State::default();
    for _ in 0..431 {{ parts.a_add(); }}
    assert!(parts.validate().is_ok());
    parts.a_add();
    assert!(parts.validate().unwrap_err().contains("8192"));
    let mut count = State::default();
    for _ in 0..1024 {{ count.a_add_other(); }}
    assert!(count.validate().is_ok());
    count.a_add();
    assert!(count.validate().unwrap_err().contains("1024 instances"));
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("limits.rs");
    let binary = dir.path().join("limits");
    fs::write(&source, program).unwrap();
    let compiled = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn dynamic_collections_execute_and_validate() {
    let doc = parse_rune(SOURCE).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    assert!(logic.dynamic_collections.contains("objects"));
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let adapter = native_scene::compile(&doc, section, &logic).unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128.0, 128.0]).unwrap();
    let config = graphics::compile(&scene.shader).unwrap();
    assert_eq!(config.buffers[1].count, 1);
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let source = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{logic}
{adapter}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    game.validate().unwrap();
    game.a_add();
    assert_eq!(game.f_objects.len(), 2);
    assert_eq!(game.f_count, 2.0);
    game.f_index = 0.0;
    game.a_tick(&Default::default());
    assert_eq!(game.f_objects[0].f_x, 3.0);
    game.f_index = 1.0;
    game.a_move_selected();
    assert_eq!(game.f_objects[1].f_y, 5.0);
    let mut writes = Vec::new();
    game.upload(|name, offset, bytes| {{ writes.push((name.to_owned(), offset, bytes.to_vec())); Ok::<(), ()>(()) }}).unwrap();
    assert_eq!(writes.len(), 3);
    assert_eq!(f32::from_ne_bytes(writes[1].2[0..4].try_into().unwrap()), 3.0);
    assert_eq!(f32::from_ne_bytes(writes[1].2[24..28].try_into().unwrap()), 1.0);
    assert_eq!(game.draw_counts(), [("Models", 72, 1)]);
    game.a_remove();
    assert_eq!(game.f_objects[0].f_model, "green");
    game.a_hide();
    assert!(game.f_objects.is_empty());
    game.a_add();
    game.a_clear();
    game.a_invalid();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
    for index in [-1.0, 0.5, 2.0, f64::NAN, f64::INFINITY] {{
        let mut invalid_index = State::default();
        invalid_index.a_add();
        invalid_index.f_index = index;
        invalid_index.a_move_selected();
        assert!(invalid_index.f_collection_error.unwrap().contains("invalid index"));
    }}
    let mut unknown = State::default();
    unknown.a_unknown();
    assert!(unknown.validate().unwrap_err().contains("unknown model"));
    assert!(matches!(unknown.upload(|_, _, _| Ok::<(), String>(())), Err(host::SnapshotError::Invalid(_))));
    let mut full = State::default();
    for _ in 0..512 {{ full.a_add(); }}
    assert_eq!(full.f_objects.len(), 1024);
    full.a_add();
    assert!(full.f_collection_error.unwrap().contains("capacity 1024"));
    let mut engine = host::Host::start(State::default(), 60, Default::default(), Default::default()).unwrap();
    engine.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())).unwrap();
    let commands = [("KeyB".to_owned(), "invalid".to_owned()), ("KeyC".to_owned(), "add".to_owned()), ("KeyD".to_owned(), "makebad".to_owned())].into_iter().collect();
    let mut command_engine = host::Host::start(State::default(), 60, Default::default(), commands).unwrap();
    assert!(matches!(command_engine.key_down::<String>("KeyB", false), Err(host::Error::Lifecycle(lifecycle::Error::Game(_)))));
    assert!(matches!(command_engine.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())), Err(host::Error::Lifecycle(lifecycle::Error::Faulted))));
    let commands = [("KeyC".to_owned(), "add".to_owned()), ("KeyD".to_owned(), "makebad".to_owned())].into_iter().collect();
    let mut tick_engine = host::Host::start(State::default(), 60, Default::default(), commands).unwrap();
    tick_engine.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())).unwrap();
    tick_engine.key_down::<String>("KeyC", false).unwrap();
    tick_engine.key_down::<String>("KeyD", false).unwrap();
    let mut uploaded = false;
    assert!(tick_engine.frame(std::time::Duration::from_millis(17), |_, _, _| {{ uploaded = true; Ok::<(), String>(()) }}).is_err());
    assert!(!uploaded);
}}
"#,
        logic = logic.source,
        adapter = adapter.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dynamic.rs");
    let binary = dir.path().join("dynamic");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(binary).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn dynamic_collections_reject_unsupported_operations() {
    for statement in [
        "objects.length = 5",
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\",\"dissolve\":0.5})",
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\",\"visible\":4})",
        "objects = objects.filter(item => item.x > 0)",
        "objects.pop()",
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\",\"x\":1})",
    ] {
        let source = SOURCE.replace(
            "    objects = []\naction tick",
            &format!("    {statement}\naction tick"),
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "demo").is_err(),
            "must reject {statement}"
        );
    }
}

#[test]
fn dynamic_collections_coexist_with_fixed_instances() {
    let source = SOURCE
            .replace("things = [\"objects\"]", "things = [\"before\", \"objects\", \"after\"]")
            .replace("    objects = []\n    count", "    before = [{\"x\":2,\"y\":0,\"model\":\"red\"}]\n    objects = []\n    after = [{\"x\":6,\"y\":0,\"model\":\"green\"}]\n    count");
    let doc = parse_rune(&source).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128.0, 128.0]).unwrap();
    assert_eq!(
        graphics::compile(&scene.shader).unwrap().buffers[1].count,
        2
    );
    let (mut game, _) = Interpreter::new(&doc, "demo").unwrap();
    game.invoke("add", &[]).unwrap();
    let writes = scene.plan.encode(game.state()).unwrap();
    assert_eq!(writes.len(), 5);
    assert_eq!(
        writes.iter().skip(1).map(|w| w.1).collect::<Vec<_>>(),
        [0, 32, 64, 96]
    );
    assert_eq!(
        f32::from_ne_bytes(writes[4].2[..4].try_into().unwrap()),
        6.0
    );
}

#[test]
fn dynamic_gallery_has_working_native_commands() {
    let doc = rune_runtime::rune_parser::load_rune_document_from_path(Path::new(
        "examples/games/guppie/dynamic_gallery/gallery.rune",
    ))
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "gallery").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "gallery"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    assert_eq!(
        scene.commands.get("Space").map(String::as_str),
        Some("spawn")
    );
    assert_eq!(
        scene.commands.get("Backspace").map(String::as_str),
        Some("remove")
    );
    native_3d::compile(&doc, section, &logic, [960.0, 540.0]).unwrap();
}

#[test]
fn dynamic_length_is_available_to_ui_but_elements_are_not() {
    let doc = parse_rune(&format!(
        "{SOURCE}\n@UI/demo\nlayout = top\nbindings:\n    count = objects.length\nstyles:\n    count = [0,0,1,1,1,1,1]\n"
    )).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|s| s.path == ["UI", "demo"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic)
        .unwrap()
        .contains("self.f_objects.len().to_string()"));
    let doc = parse_rune(&format!(
        "{SOURCE}\n@UI/demo\nlayout = top\nbindings:\n    count = objects[0].x\nstyles:\n    count = [0,0,1,1,1,1,1]\n"
    )).unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|s| s.path == ["UI", "demo"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
}
