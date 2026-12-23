use rune_runtime::apps::guppie::voxel::{VoxelMovement, VoxelPlayer, VoxelWorld};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

const LOGIC: &str = r#"
@Logic/game
state:
    world = null
    saved = null
    count = 0
action initialize():
    world = voxel_world(8, 8, 8, ["stone", "wall"])
    saved = world
    world = voxel_fill(world, [1, 2, 3], [2, 1, 1], 2)
    count = voxel_get(saved, 2, 2, 3)
action update():
    local alias = saved
    world = null
    saved = voxel_fill(alias, [2, 2, 3], [1, 1, 1], 0)
    if world == null && saved.depth == 8:
        count = voxel_get(saved, 1, 2, 3)
        count += voxel_get(saved, 2, 2, 3)
action bad_index():
    count = voxel_get(saved, 8, 0, 0)
action bad_fill():
    saved = voxel_fill(saved, [7, 0, 0], [2, 1, 1], 1)
action missing():
    count = voxel_get(world, 0, 0, 0)
"#;

const MOVEMENT_LOGIC: &str = r#"
@Logic/game
state:
    world = null
    player = {"x":3.5,"y":3.5,"z":2,"angle":45,"pitch":5,"vz":0}
    gravity = 0.042
    jump_speed = 0.54
    floor_block = 0
    negative_floor = 0
action initialize():
    world = voxel_world(8, 8, 8, ["stone"])
    world = voxel_fill(world, [0, 0, 0], [8, 8, 2], 1)
    world = voxel_fill(world, [5, 2, 2], [1, 3, 1], 1)
    floor_block = voxel_get(world, floor(player.x), floor(player.y), floor(player.z - 0.05))
    negative_floor = floor(-0.2)
action walk():
    player = voxel_move(world, player, 0.25, 0)
action leap():
    player = voxel_move(world, player, 0.25, 0, true, {"gravity": gravity, "jumpSpeed": jump_speed, "autoStep": false})
action fall():
    player = voxel_move(world, player, 0.25, 0, false)
action bad_delta():
    player = voxel_move(world, player, 1, 1)
action bad_options():
    player = voxel_move(world, player, 0, 0, false, {"gravity": 0})
"#;

#[test]
fn voxel_render_buffer_packs_sparse_chunks_and_texture_ids() {
    let mut world = VoxelWorld::new(5.0, 4.0, 3.0, vec!["stone".into(), "wall".into()]).unwrap();
    world.fill([4.0, 1.0, 1.0], [1.0, 1.0, 1.0], 2.0).unwrap();
    let ids = BTreeMap::from([("stone".to_owned(), 4), ("wall".to_owned(), 9)]);
    let packed = world.render_buffer(&ids).unwrap();
    assert_eq!(packed[0], [5, 4, 3, 1]);
    assert_eq!(packed[1], [2, 0, 0, 0]);
    assert_eq!(packed[2], [1, 0, 0, 0]);
    let cell = ((1 % 4) * 4 + 1 % 4) * 4 + 4 % 4;
    let group = cell / 8;
    let lane = (cell % 8) / 2;
    let shift = (cell % 2) * 16;
    assert_eq!((packed[3 + group][lane] >> shift) & 0xffff, 2);
    assert_eq!(packed.last().unwrap(), &[9, 0, 0, 0]);
    assert!(world.render_buffer(&BTreeMap::new()).is_err());
}

#[test]
fn voxel_movement_matches_interpreted_logic_and_propagates_faults() {
    use rune_runtime::{apps::guppie::interpreter::Interpreter, rune_parser::parse_rune};
    use std::{fs, process::Command};

    let doc = parse_rune(MOVEMENT_LOGIC).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    assert_eq!(preview.state()["floor_block"], 1);
    assert_eq!(preview.state()["negative_floor"], -1);
    let mut snapshots = Vec::new();
    for action in ["walk", "leap", "fall", "fall", "fall"] {
        preview.invoke(action, &[]).unwrap();
        snapshots.push(preview.state()["player"].clone());
    }
    let before = preview.state()["player"].clone();
    assert!(preview.invoke("bad_delta", &[]).is_err());
    assert_eq!(preview.state()["player"], before);
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    invalid.invoke("initialize", &[]).unwrap();
    assert!(invalid.invoke("bad_options", &[]).is_err());
    let source = format!(
        r#"
{}
fn print_player(game: &State) {{
    let p = &game.f_player;
    println!("[{{:.17}},{{:.17}},{{:.17}},{{:.17}},{{:.17}},{{:.17}}]", p.f_x, p.f_y, p.f_z, p.f_angle, p.f_pitch, p.f_vz);
}}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    assert_eq!(game.f_floor_block, 1.0);
    assert_eq!(game.f_negative_floor, -1.0);
    game.a_walk(); print_player(&game);
    game.a_leap(); print_player(&game);
    for _ in 0..3 {{ game.a_fall(); print_player(&game); }}
    let old = (game.f_player.f_x, game.f_player.f_y, game.f_player.f_z, game.f_player.f_vz);
    game.a_bad_delta();
    assert!(game.f_collection_error.as_ref().unwrap().contains("deltas"));
    assert_eq!(old, (game.f_player.f_x, game.f_player.f_y, game.f_player.f_z, game.f_player.f_vz));
    let mut invalid = State::default();
    invalid.a_initialize(); invalid.a_bad_options();
    assert!(invalid.f_collection_error.unwrap().contains("jumpSpeed"));
    let mut missing = State::default();
    missing.a_walk();
    assert!(missing.f_collection_error.unwrap().contains("Voxel world must be an object"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("movement.rs");
    let binary = dir.path().join("movement");
    fs::write(&file, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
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
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), snapshots.len());
    for (line, expected) in stdout.lines().zip(snapshots) {
        let actual: Vec<f64> = serde_json::from_str(line).unwrap();
        for (index, key) in ["x", "y", "z", "angle", "pitch", "vz"].iter().enumerate() {
            assert!(
                (actual[index] - expected[key].as_f64().unwrap()).abs() < 1e-12,
                "{key}: {actual:?} != {expected}"
            );
        }
    }
}

#[test]
fn voxel_movement_rejects_unsupported_forms() {
    use rune_runtime::{apps::guppie::native_logic, rune_parser::parse_rune};
    for expression in [
        "voxel_move(world, player, 0)",
        "voxel_move(world, player, 0, 0, 1)",
        "voxel_move(world, player, 0, 0, false, {\"gravity\": true})",
        "voxel_move(world, player, 0, 0, false, {\"unknown\": 1})",
        "voxel_move(world, player, 0, 0, false, [])",
        "voxel_move(world, other, 0, 0)",
        "voxel_move(1, player, 0, 0)",
        "voxel_move(world, player, floor(true), 0)",
    ] {
        let source = format!("{MOVEMENT_LOGIC}\naction invalid():\n    player = {expression}\n");
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}"
        );
    }
    let invalid = MOVEMENT_LOGIC.replace("\"pitch\":5,", "\"extra\":0,\"pitch\":5,");
    assert!(native_logic::compile_metadata(&parse_rune(&invalid).unwrap(), "game").is_err());
}

#[test]
fn voxel_movement_probe_updates_3d_snapshot() {
    use rune_runtime::{
        apps::guppie::{interpreter::Interpreter, native_3d, native_scene},
        rune_parser::load_rune_document_from_path,
    };
    use std::{fs, path::Path, process::Command};

    let doc = load_rune_document_from_path(Path::new("examples/guppie/voxel-movement-probe.rune"))
        .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "voxel_movement_probe").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "voxel_movement_probe"])
        .unwrap();
    let render = native_3d::compile(&doc, scene, &logic, [960., 540.]).unwrap();
    let adapter = native_scene::compile(&doc, scene, &logic).unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("jump", &[]).unwrap();
    preview
        .invoke("tick", &[serde_json::json!({"right": true})])
        .unwrap();
    assert!(preview.state()["player"]["x"].as_f64().unwrap() > 3.5);
    assert!(preview.state()["player"]["z"].as_f64().unwrap() > 2.0);
    let expected = render
        .plan
        .encode(preview.state())
        .unwrap()
        .into_iter()
        .find(|(name, offset, _)| name == "objects" && *offset == 0)
        .unwrap()
        .2;
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
{}
fn main() {{
    use host::Snapshot;
    use lifecycle::Game;
    let mut game = State::default();
    game.initialize().unwrap();
    game.command("jump").unwrap();
    game.tick(&[("right".to_owned(), true)].into_iter().collect()).unwrap();
    let mut object = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ object = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(object.unwrap(), {expected:?});
}}
"#,
        logic.source, adapter.source, render.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("probe.rs");
    let executable = dir.path().join("probe");
    fs::write(&file, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(executable).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn voxel_expressions_match_preview_and_compiled_execution() {
    use rune_runtime::{apps::guppie::interpreter::Interpreter, rune_parser::parse_rune};
    use std::{fs, process::Command};

    let doc = parse_rune(LOGIC).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(
        logic
            .voxel_worlds
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["saved", "world"]
    );
    preview.invoke("initialize", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert!(preview.state()["world"].is_null());
    assert!(preview.invoke("bad_index", &[]).is_err());
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    invalid.invoke("initialize", &[]).unwrap();
    assert!(invalid.invoke("bad_fill", &[]).is_err());
    let (mut absent, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(absent.invoke("missing", &[]).is_err());

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_count, 2.0);
    assert!(std::rc::Rc::ptr_eq(game.f_world.as_ref().unwrap(), game.f_saved.as_ref().unwrap()));
    game.a_update();
    assert_eq!(game.f_count, 2.0);
    assert!(game.f_world.is_none());
    game.a_bad_index();
    assert!(game.f_collection_error.unwrap().contains("Voxel x"));
    let mut invalid = State::default();
    invalid.a_initialize();
    invalid.a_bad_fill();
    assert!(invalid.f_collection_error.unwrap().contains("Voxel fill size"));
    assert_eq!(invalid.f_saved.unwrap().borrow().get(1., 2., 3.).unwrap(), 2);
    let mut absent = State::default();
    absent.a_missing();
    assert!(absent.f_collection_error.unwrap().contains("Voxel world must be an object"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("logic.rs");
    let binary = dir.path().join("logic");
    fs::write(&file, source).unwrap();
    let result = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn voxel_local_materials_match_preview_and_validate_names() {
    use rune_runtime::{apps::guppie::interpreter::Interpreter, rune_parser::parse_rune};
    use std::{fs, process::Command};

    let doc = parse_rune(
        r#"
@Logic/game
state:
    world = null
    material = "wall"
    count = 0
action initialize():
    local materials = ["stone", material]
    world = voxel_world(2, 2, 2, materials)
    material = "changed"
    world = voxel_fill(world, [0, 0, 0], [1, 1, 1], 2)
    count = voxel_get(world, 0, 0, 0)
action empty_name():
    local materials = [""]
    world = voxel_world(2, 2, 2, materials)
action empty_array():
    world = voxel_world(2, 2, 2, [])
action conditional():
    local materials = material == "wall" ? ["stone", material] : ["other"]
    world = voxel_world(2, 2, 2, materials)
action conditional_empty():
    local materials = material == "wall" ? ["stone"] : []
    world = voxel_world(2, 2, 2, materials)
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(
        preview.state()["world"]["materials"],
        serde_json::json!(["stone", "wall"])
    );
    preview.invoke("conditional", &[]).unwrap();
    assert_eq!(
        preview.state()["world"]["materials"],
        serde_json::json!(["other"])
    );
    let (mut empty, _) = Interpreter::new(&doc, "game").unwrap();
    empty.invoke("initialize", &[]).unwrap();
    assert!(empty.invoke("conditional_empty", &[]).is_err());
    assert!(preview.invoke("empty_name", &[]).is_err());
    assert!(preview.invoke("empty_array", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_count, 2.0);
    assert_eq!(game.f_world.as_ref().unwrap().borrow().materials(), &["stone", "wall"]);
    game.a_conditional();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_world.as_ref().unwrap().borrow().materials(), &["other"]);
    game.a_conditional_empty();
    assert!(game.f_collection_error.is_some());
    game.f_collection_error = None;
    game.a_empty_name();
    assert!(game.f_collection_error.is_some());
    let mut empty = State::default();
    empty.a_empty_array();
    assert!(empty.f_collection_error.is_some());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("materials.rs");
    let binary = dir.path().join("materials");
    fs::write(&file, source).unwrap();
    let result = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn voxel_local_materials_reject_mutation_and_escaping() {
    use rune_runtime::{apps::guppie::native_logic, rune_parser::parse_rune};
    for statement in [
        "materials = [\"other\"]",
        "materials[0] = \"other\"",
        "materials.push(\"other\")",
        "array.push(materials, \"other\")",
        "local alias = materials",
        "call use_materials(materials)",
        "local item = materials[0]",
        "local materials = [\"other\"]",
        "if true:\n        materials[0] = \"other\"",
    ] {
        let source = format!(
            "@Logic/game\nstate:\n    world = null\naction run():\n    local materials = [\"stone\"]\n    world = voxel_world(2, 2, 2, materials)\n    {statement}\naction use_materials(value):\n    stop\n"
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
    for array in ["[]", "[ ]", "[1]", "[\"stone\", 1]"] {
        let source = format!(
            "@Logic/game\nstate:\n    world = null\naction run():\n    local materials = {array}\n    world = voxel_world(2, 2, 2, materials)\n"
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{array}"
        );
    }
}

#[test]
fn voxel_expressions_reject_unsupported_shapes_and_types() {
    use rune_runtime::{apps::guppie::native_logic, rune_parser::parse_rune};
    for action in [
        "world = voxel_world(8, 8, 8, [\"stone\"], {})",
        "world = voxel_world(8, 8, 8, [1])",
        "world = voxel_fill(world, [0, 0], [1, 1, 1], 1)",
        "world = voxel_fill(world, [0, 0, 0], [1, 1, 1], true)",
        "world = voxel_fill(3, [0, 0, 0], [1, 1, 1], 1)",
        "world = 3",
        "world.depth = 2",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    world = null\naction init():\n    world = voxel_world(8, 8, 8, [\"stone\"])\naction invalid():\n    {action}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
    let doc = parse_rune("@Logic/game\nstate:\n    values = [1]\n    count = 0\naction run():\n    count = voxel_get(voxel_world(2, 2, 2, [\"stone\"]), 0, 0, 0)\n").unwrap();
    assert!(native_logic::compile_metadata(&doc, "game").is_err());
}

#[test]
fn voxel_example_runs_through_preview_and_scene_snapshot() {
    use rune_runtime::{
        apps::guppie::{interpreter::Interpreter, native_3d, native_scene},
        rune_parser::load_rune_document_from_path,
    };
    use std::{fs, path::Path, process::Command};

    let doc = load_rune_document_from_path(Path::new("examples/guppie/voxel-probe.rune")).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "voxel_probe").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "voxel_probe"])
        .unwrap();
    let adapter = native_scene::compile(&doc, scene, &logic).unwrap();
    let render = native_3d::compile(&doc, scene, &logic, [960., 540.]).unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("carve", &[]).unwrap();
    preview.invoke("tick", &[serde_json::json!({})]).unwrap();
    assert_eq!(preview.state()["objects"][0]["visible"], false);
    let invisible = render.plan.encode(preview.state()).unwrap();
    preview.invoke("reset", &[]).unwrap();
    preview.invoke("tick", &[serde_json::json!({})]).unwrap();
    assert_eq!(preview.state()["objects"][0]["visible"], true);
    let visible = render.plan.encode(preview.state()).unwrap();
    assert_ne!(invisible, visible);
    let bytes = |writes: Vec<(String, u64, Vec<u8>)>| {
        writes
            .into_iter()
            .find(|(name, _, _)| name == "objects")
            .unwrap()
            .2
    };
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let source = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{}
{}
{}
fn main() {{
    use host::Snapshot;
    use lifecycle::Game;
    let mut game = State::default();
    game.initialize().unwrap();
    game.command("carve").unwrap();
    game.tick(&Default::default()).unwrap();
    let mut object = None;
    game.upload(|name, _, bytes| {{ if name == "objects" {{ object = Some(bytes.to_vec()); }} Ok::<(), ()>(()) }}).unwrap();
    assert_eq!(object.unwrap(), {:?});
    game.command("reset").unwrap();
    game.tick(&Default::default()).unwrap();
    let mut object = None;
    game.upload(|name, _, bytes| {{ if name == "objects" {{ object = Some(bytes.to_vec()); }} Ok::<(), ()>(()) }}).unwrap();
    assert_eq!(object.unwrap(), {:?});
}}
"#,
        logic.source,
        adapter.source,
        render.bindings,
        bytes(invisible),
        bytes(visible)
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("example.rs");
    let binary = dir.path().join("example");
    fs::write(&file, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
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
fn voxel_faults_reach_scene_adapter_without_collections() {
    use rune_runtime::{
        apps::guppie::{native_logic, native_scene},
        rune_parser::parse_rune,
    };
    use std::{fs, process::Command};
    let doc = parse_rune(
        r#"
@Scene/demo
controls = demo
@Controls/demo
commands:
    Space -> bad
@Logic/demo
state:
    world = null
    count = 0
action initialize():
    world = voxel_world(2, 2, 2, ["stone"])
action tick(input):
    count = 0
action bad():
    count = voxel_get(world, 2, 0, 0)
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let adapter = native_scene::compile(&doc, scene, &logic).unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use lifecycle::Game;
    let mut game = State::default();
    game.initialize().unwrap();
    assert!(game.command("bad").unwrap_err().contains("Voxel x"));
}}
"#,
        logic.source, adapter.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("scene.rs");
    let binary = dir.path().join("scene");
    fs::write(&file, source).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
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

fn world(width: f64, height: f64, depth: f64) -> VoxelWorld {
    VoxelWorld::new(width, height, depth, vec!["stone".into(), "wall".into()]).unwrap()
}

fn player(x: f64, y: f64, z: f64) -> VoxelPlayer {
    VoxelPlayer {
        x,
        y,
        z,
        ..VoxelPlayer::default()
    }
}

#[test]
fn sparse_fills_share_identity_release_chunks_and_preflight() {
    let world = Rc::new(RefCell::new(world(4096.0, 2048.0, 64.0)));
    let alias = world.clone();
    assert_eq!(world.borrow().resident_chunks(), 0);
    world
        .borrow_mut()
        .fill([3500., 1000., 3.], [8., 4., 1.], 2.)
        .unwrap();
    assert_eq!(alias.borrow().resident_chunks(), 2);
    assert_eq!(alias.borrow().get(3501., 1000., 3.).unwrap(), 2);
    assert_eq!(alias.borrow().get(3501., 1000., 4.).unwrap(), 0);
    assert!(world
        .borrow_mut()
        .fill([3500., 1000., 3.], [8., 4., 62.], 0.)
        .is_err());
    assert!(world
        .borrow_mut()
        .fill([0., 0., 0.], [1024., 1024., 1.], 1.)
        .is_err());
    assert_eq!(alias.borrow().resident_chunks(), 2);
    assert_eq!(alias.borrow().get(3501., 1000., 3.).unwrap(), 2);
    world
        .borrow_mut()
        .fill([0., 0., 0.], [4096., 2048., 64.], 0.)
        .unwrap();
    assert_eq!(alias.borrow().resident_chunks(), 0);
}

#[test]
fn fill_checks_bounds_blocks_and_resident_capacity_atomically() {
    let mut world = world(1028., 1024., 4.);
    world
        .fill([0., 0., 0.], [1024., 1024., 1.], 1.)
        .unwrap_err();
    world.fill([0., 0., 0.], [1024., 256., 1.], 1.).unwrap();
    assert_eq!(world.resident_chunks(), 16_384);
    for (from, size, block) in [
        ([1020., 0., 0.], [8., 1., 1.], 2.),
        ([0., 0., 0.], [1., 1., 1.], 3.),
        ([1027., 0., 0.], [2., 1., 1.], 0.),
        ([0.5, 0., 0.], [1., 1., 1.], 0.),
    ] {
        assert!(world.fill(from, size, block).is_err());
    }
    assert_eq!(world.resident_chunks(), 16_384);
    assert_eq!(world.get(1020., 0., 0.).unwrap(), 1);
    assert_eq!(world.get(1024., 0., 0.).unwrap(), 0);
    world.fill([0., 0., 0.], [4., 4., 1.], 0.).unwrap();
    assert_eq!(world.resident_chunks(), 16_383);
    world.fill([1024., 0., 0.], [1., 1., 1.], 2.).unwrap();
    assert_eq!(world.resident_chunks(), 16_384);
}

#[test]
fn chunk_layout_roundtrips_and_rejects_invalid_imports() {
    let mut world = world(5., 5., 5.);
    world.fill([3., 3., 3.], [2., 2., 2.], 2.).unwrap();
    let chunks: BTreeMap<_, _> = world.chunks().map(|(id, cells)| (id, *cells)).collect();
    let nonzero: Vec<_> = chunks
        .iter()
        .map(|(&id, cells)| (id, cells.iter().position(|&block| block != 0).unwrap()))
        .collect();
    assert_eq!(
        nonzero,
        vec![
            (0, 63),
            (1, 60),
            (2, 51),
            (3, 48),
            (4, 15),
            (5, 12),
            (6, 3),
            (7, 0)
        ]
    );
    let mut restored = VoxelWorld::from_chunks(
        5.,
        5.,
        5.,
        vec!["stone".into(), "wall".into()],
        chunks.clone(),
    )
    .unwrap();
    restored.fill([3., 3., 3.], [1., 1., 1.], 0.).unwrap();
    assert_eq!(restored.get(3., 3., 3.).unwrap(), 0);
    assert_eq!(world.get(3., 3., 3.).unwrap(), 2);
    let materials = || vec!["stone".into(), "wall".into()];
    let mut edge = [0; 64];
    edge[63] = 1;
    assert!(VoxelWorld::from_chunks(5., 5., 5., materials(), BTreeMap::from([(7, edge)])).is_err());
    edge[63] = 0;
    edge[0] = 3;
    assert!(VoxelWorld::from_chunks(5., 5., 5., materials(), BTreeMap::from([(7, edge)])).is_err());
    assert!(
        VoxelWorld::from_chunks(5., 5., 5., materials(), BTreeMap::from([(8, [0; 64])])).is_err()
    );
    let empty =
        VoxelWorld::from_chunks(5., 5., 5., materials(), BTreeMap::from([(0, [0; 64])])).unwrap();
    assert_eq!(empty.resident_chunks(), 0);
}

#[test]
fn rejects_invalid_dimensions_materials_indices_and_movement() {
    for dimensions in [
        [0., 1., 1.],
        [4097., 1., 1.],
        [1., 1., 257.],
        [4096., 4096., 256.],
        [1.5, 1., 1.],
    ] {
        assert!(VoxelWorld::new(
            dimensions[0],
            dimensions[1],
            dimensions[2],
            vec!["stone".into()]
        )
        .is_err());
    }
    assert!(VoxelWorld::new(1., 1., 1., vec![]).is_err());
    assert!(VoxelWorld::new(1., 1., 1., vec!["".into()]).is_err());
    let world = world(8., 8., 8.);
    for point in [[-0.1, 0., 0.], [8., 0., 0.], [0., f64::NAN, 0.]] {
        assert!(world.get(point[0], point[1], point[2]).is_err());
    }
    let p = player(2., 2., 2.);
    assert!(world
        .move_player(p, 1., 1., false, VoxelMovement::default())
        .is_err());
    assert!(world
        .move_player(p, f64::NAN, 0., false, VoxelMovement::default())
        .is_err());
    assert!(world
        .move_player(
            p,
            0.,
            0.,
            false,
            VoxelMovement {
                gravity: 0.,
                ..VoxelMovement::default()
            }
        )
        .is_err());
    assert!(world
        .move_player(player(0., 2., 2.), 0., 0., false, VoxelMovement::default())
        .is_err());
}

fn assert_player(actual: VoxelPlayer, expected: &serde_json::Value) {
    for (name, value) in [
        ("x", actual.x),
        ("y", actual.y),
        ("z", actual.z),
        ("angle", actual.angle),
        ("pitch", actual.pitch),
        ("vz", actual.vz),
    ] {
        let expected = expected[name].as_f64().unwrap();
        assert!(
            (value - expected).abs() < 1e-12,
            "{name}: {value} != {expected}"
        );
    }
}

#[test]
fn platformer_movement_matches_rune_web_fixture() {
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/guppie_voxel_movement.json")).unwrap();
    let mut world = world(20., 20., 10.);
    world.fill([2., 4., 2.], [5., 4., 1.], 1.).unwrap();
    world.fill([9., 4., 3.], [5., 4., 1.], 1.).unwrap();
    let tuning = VoxelMovement {
        jump_speed: 0.44,
        gravity: 0.035,
        auto_step: false,
    };
    let mut p = player(6.3, 5.5, 3.);
    for tick in 0..30 {
        p = world
            .move_player(p, if tick < 25 { 0.18 } else { 0. }, 0., tick == 0, tuning)
            .unwrap();
    }
    assert_player(p, &expected["jump"]);
    world.fill([10., 4., 4.], [1., 4., 1.], 2.).unwrap();
    let p = player(9.5, 5.5, 4.);
    assert_player(
        world
            .move_player(p, 0.5, 0., false, VoxelMovement::default())
            .unwrap(),
        &expected["step"],
    );
    assert_player(
        world.move_player(p, 0.5, 0., false, tuning).unwrap(),
        &expected["blocked"],
    );
}
