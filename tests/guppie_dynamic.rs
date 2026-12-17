use rune_runtime::{
    apps::guppie::{native_3d, native_logic, native_scene, native_ui},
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
    assert_eq!(config.buffers[1].count, 32);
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
    assert_eq!(writes.len(), 33);
    assert_eq!(f32::from_ne_bytes(writes[1].2[0..4].try_into().unwrap()), 3.0);
    assert_eq!(f32::from_ne_bytes(writes[1].2[24..28].try_into().unwrap()), 1.0);
    assert_eq!(f32::from_ne_bytes(writes[3].2[24..28].try_into().unwrap()), 0.0);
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
    for _ in 0..16 {{ full.a_add(); }}
    assert_eq!(full.f_objects.len(), 32);
    full.a_add();
    assert!(full.f_collection_error.unwrap().contains("capacity 32"));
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
        34
    );
    assert!(scene.bindings.contains("let offset = (1 + index)"));
    assert!(scene.bindings.contains("write(\"objects\", 1056,"));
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
