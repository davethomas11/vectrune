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
    count = len(objects)
action remove():
    delete objects[0]
action remove_at_index():
    objects = remove_at(objects, index)
action remove_at_literal():
    objects = remove_at(objects, 0)
action fraction_index():
    index = 1.8
action far_index():
    index = 99
action negative_fraction_index():
    index = -0.5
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
action iterate():
    count = 0
    for item, i in objects:
        item.y = item.x + i
        count += item.y
        i = 99
        item.x += 1
action stop_loop():
    count = 0
    for item, i in objects:
        stop when i == 1
        count += item.x
"##;

const GENERIC_SOURCE: &str = r#"
@Logic/game
state:
    balls = []
    speed = 3
    total = 0
    selected = 0
action add():
    balls.push({"x":speed,"name":"one","live":true})
    array.push(balls, {"x":speed + 1,"name":"two","live":false})
    if balls.length < 3:
        selected = 1
action move():
    for ball, i in balls:
        ball.x += i
        total += ball.x
        i = 99
action selected_move():
    selected = 0
    balls[selected].x += 2
action remove():
    balls = remove_at(balls, selected)
action delete_first():
    delete balls[0]
action clear():
    balls = []
action invalid():
    selected = 99
    total = balls[selected].x
action overflow():
    for i in range(0, 513):
        balls.push({"x":1,"name":"extra","live":true})
        balls.push({"x":2,"name":"extra","live":false})
"#;

#[test]
fn generic_dynamic_object_arrays_match_preview_and_compiled() {
    let doc = parse_rune(GENERIC_SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("move", &[]).unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("move", &[]).unwrap();
    preview.invoke("selected_move", &[]).unwrap();
    assert_eq!(preview.state()["total"], 8);
    assert_eq!(preview.state()["balls"], serde_json::json!([
        {"x":5,"name":"one","live":true},
        {"x":5,"name":"two","live":false}
    ]));
    preview.invoke("remove", &[]).unwrap();
    assert_eq!(preview.state()["balls"][0]["name"], "two");
    preview.invoke("delete_first", &[]).unwrap();
    assert_eq!(preview.state()["balls"].as_array().unwrap().len(), 0);
    preview.invoke("add", &[]).unwrap();
    preview.invoke("clear", &[]).unwrap();
    assert_eq!(preview.state()["balls"].as_array().unwrap().len(), 0);
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(invalid.invoke("invalid", &[]).is_err());
    let (mut overflow, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(format!("{:#}", overflow.invoke("overflow", &[]).unwrap_err()).contains("capacity 1024"));
    let harness = format!(r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_move();
    game.a_add();
    game.a_move();
    game.a_selected_move();
    assert_eq!(game.f_total, 8.0);
    assert_eq!(game.f_balls[0].f_x, 5.0);
    assert_eq!(game.f_balls[1].f_x, 5.0);
    game.a_remove();
    assert_eq!(game.f_balls[0].f_name, "two");
    game.a_delete_first();
    assert!(game.f_balls.is_empty());
    game.a_add();
    game.a_clear();
    assert!(game.f_balls.is_empty());
    game.a_invalid();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
    let mut full = State::default();
    full.a_overflow();
    assert_eq!(full.f_balls.len(), 1024);
    assert!(full.f_collection_error.as_ref().unwrap().contains("capacity 1024"));
}}
"#, logic.source);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generic.rs");
    let binary = dir.path().join("generic");
    fs::write(&path, harness).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&path).arg("-o").arg(&binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn generic_dynamic_object_arrays_reject_invalid_shapes() {
    for replacement in [
        r#"{"x":"wrong","name":"two","live":false}"#,
        r#"{"x":4,"name":"two"}"#,
        r#"{"x":4,"name":"two","live":false,"extra":1}"#,
    ] {
        let doc = parse_rune(&GENERIC_SOURCE.replace(
            r#"{"x":speed + 1,"name":"two","live":false}"#,
            replacement,
        )).unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{replacement}");
    }
    let doc = parse_rune("@Logic/game\nstate:\n    balls = []\n").unwrap();
    assert!(native_logic::compile(&doc, "game").is_err());
    for body in [
        r#"balls.push({"x":1,"name":"one","live":true})"#,
        "call add",
        "balls = []",
    ] {
        let source = GENERIC_SOURCE.replace("        ball.x += i", &format!("        {body}"));
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{body}");
    }
}

#[test]
fn dynamic_ball_example_runs_in_guppie_preview() {
    let source = fs::read_to_string("examples/games/guppie/pong/dynamic-balls.logic.test.rune")
        .unwrap();
    let doc = parse_rune(&source).unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "dynamic_balls").unwrap();
    preview.invoke("spawn", &[]).unwrap();
    preview.invoke("advance", &[]).unwrap();
    assert_eq!(preview.state()["total"], 10);
    preview.invoke("remove_first", &[]).unwrap();
    assert_eq!(preview.state()["balls"], serde_json::json!([{"x":7,"vx":-3}]));
}

#[test]
fn generic_collection_ui_allows_length_but_not_elements() {
    let doc = parse_rune(GENERIC_SOURCE).unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    for (state, valid) in [("balls.length", true), ("balls[0].name", false)] {
        let ui = parse_rune(&format!(
            "@UI/hud\nlayout = top\nbindings:\n    text = {state}\nstyles:\n    text = [0,0,1,1,1,1,1]\n"
        )).unwrap();
        assert_eq!(native_ui::compile(&ui.sections[0], &logic).is_ok(), valid);
    }
}

#[test]
fn dynamic_remove_at_matches_rune_web_and_compiled_logic() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("remove_at_index", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 0);
    preview.invoke("add", &[]).unwrap();
    preview.invoke("far_index", &[]).unwrap();
    preview.invoke("remove_at_index", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 2);
    preview.invoke("fraction_index", &[]).unwrap();
    preview.invoke("remove_at_index", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 1);
    assert_eq!(preview.state()["objects"][0]["model"], "red");
    preview.invoke("makebad", &[]).unwrap();
    preview.invoke("remove_at_index", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 1);
    preview.invoke("negative_fraction_index", &[]).unwrap();
    preview.invoke("remove_at_index", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 0);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_remove_at_index();
    assert!(game.f_objects.is_empty());
    game.a_add();
    for index in [99.0, -1.0, f64::NAN, f64::INFINITY] {{
        game.f_index = index;
        game.a_remove_at_index();
        assert_eq!(game.f_objects.len(), 2);
        assert!(game.f_collection_error.is_none());
    }}
    game.a_fraction_index();
    game.a_remove_at_index();
    assert_eq!(game.f_objects.len(), 1);
    assert_eq!(game.f_objects[0].f_model, "red");
    game.a_negative_fraction_index();
    game.a_remove_at_index();
    assert!(game.f_objects.is_empty());
    game.a_add();
    game.a_remove_at_literal();
    assert_eq!(game.f_objects.len(), 1);
    assert_eq!(game.f_objects[0].f_model, "green");
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("remove_at.rs");
    let binary = dir.path().join("remove_at");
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn dynamic_iteration_matches_preview_and_compiled_logic() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("iterate", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("add", &[]).unwrap();
    preview.invoke("iterate", &[]).unwrap();
    assert_eq!(preview.state()["count"], 7);
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    assert_eq!(preview.state()["objects"][0]["y"], 2);
    assert_eq!(preview.state()["objects"][1]["x"], 5);
    assert_eq!(preview.state()["objects"][1]["y"], 5);
    preview.invoke("stop_loop", &[]).unwrap();
    assert_eq!(preview.state()["count"], 3);

    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_iterate();
    assert_eq!(game.f_count, 0.0);
    game.a_add();
    game.a_iterate();
    assert_eq!(game.f_count, 7.0);
    assert_eq!((game.f_objects[0].f_x, game.f_objects[0].f_y), (3.0, 2.0));
    assert_eq!((game.f_objects[1].f_x, game.f_objects[1].f_y), (5.0, 5.0));
    game.a_stop_loop();
    assert_eq!(game.f_count, 3.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("iterate.rs");
    let binary = dir.path().join("iterate");
    fs::write(&path, harness).unwrap();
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn dynamic_iteration_rejects_resizing_calls_and_nested_loops() {
    for body in [
        "array.push( objects, {\"x\":0,\"y\":0,\"model\":\"red\"})",
        "objects .push({\"x\":0,\"y\":0,\"model\":\"red\"})",
        "delete objects[0]",
        "objects = remove_at(objects, i)",
        "objects = []",
        "call add",
        "for x in objects:\n            count += x.x",
    ] {
        let source = SOURCE.replace(
            "    for item, i in objects:\n        item.y = item.x + i",
            &format!("    for item, i in objects:\n        {body}\n        item.y = item.x + i"),
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{body}");
    }
}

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
    for step in 0..6 {{
        match step {{ 0 => game.a_initialize(), 1 => game.a_add(), 2 => game.a_iterate(),
            3 => game.a_move_selected(), 4 => game.a_remove(), _ => game.a_hide() }}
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
    for action in [
        "initialize",
        "add",
        "iterate",
        "move_selected",
        "remove",
        "hide",
    ] {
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
