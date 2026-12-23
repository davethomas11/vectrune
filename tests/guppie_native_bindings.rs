use rune_runtime::{
    apps::guppie::{native_bindings, native_logic, native_scene, native_ui},
    cli::vectormetal::graphics,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path};

fn pong() -> (
    native_logic::CompiledLogic,
    Vec<native_bindings::Buffer>,
    Vec<String>,
) {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let logic = native_logic::compile_metadata(&doc, "match").unwrap();
    let shader = fs::read_to_string("examples/games/guppie/pong/pong-metal.rune").unwrap();
    let graphics = graphics::compile(&shader).unwrap();
    let buffers = graphics
        .buffers
        .into_iter()
        .map(|buffer| native_bindings::Buffer {
            name: buffer.name,
            count: buffer.count,
            stride: buffer.stride,
            fields: buffer.fields,
        })
        .collect();
    let render = doc
        .sections
        .iter()
        .find(|section| section.path == ["Render", "neon_court"])
        .unwrap();
    let bindings = render.series["bindings"]
        .iter()
        .map(|value| value.as_str().unwrap().to_owned())
        .collect();
    (logic, buffers, bindings)
}

#[test]
fn pong_binding_is_generated_from_shader_layout_and_numeric_state() {
    let (logic, buffers, bindings) = pong();
    let source = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    assert!(source.contains("upload(\"court\", 0,"));
    for field in ["left_y", "right_y", "ball_x", "ball_y"] {
        assert!(source.contains(&format!("self.f_{field} as f32")));
    }
}

#[test]
fn shared_state_records_update_gpu_and_ui_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    source = {"x":1,"y":2,"label":"start"}
    view = {"x":0,"y":0,"label":"empty"}
action update():
    view = source
    source.x = 7
    source.label = "shared"
@UI/hud
layout = top
bindings:
    name = view.label
    position = view.x
styles:
    name = [0, 0, 1, 1, 1, 1, 1]
    position = [0, 20, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffers = [native_bindings::Buffer {
        name: "items".into(),
        count: 1,
        stride: 8,
        fields: vec![("position".into(), "vec2f".into())],
    }];
    let binding = native_bindings::compile(
        &logic,
        &buffers,
        &["items[0].position = [view.x, view.y]".into()],
    )
    .unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|s| s.path == ["UI", "hud"])
        .unwrap();
    let ui = native_ui::compile(ui, &logic).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{binding}
{ui}
fn main() {{
    use host::{{Display, Snapshot}};
    let mut game = State::default();
    game.a_update();
    assert_eq!(game.display(), vec![
        ("name".to_owned(), "shared".to_owned()),
        ("position".to_owned(), "7".to_owned()),
    ]);
    let mut values = Vec::new();
    game.upload(|_, _, bytes| {{ values.extend_from_slice(bytes); Ok::<(), ()>(()) }}).unwrap();
    assert_eq!(f32::from_ne_bytes(values[0..4].try_into().unwrap()), 7.0);
    assert_eq!(f32::from_ne_bytes(values[4..8].try_into().unwrap()), 2.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("shared_record_bindings.rs");
    let binary = dir.path().join("shared_record_bindings");
    fs::write(&source, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(binary).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn native_ui_nullable_panel_bindings_show_and_hide_choices() {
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
    missing = optional(ui.panel.choices[2])
    selected0 = selected(ui.panel.selected, 0)
    selected1 = selected(ui.panel.selected, 1)
styles:
    title = [0,0,1,1,1,1,1]
    body = [0,0,1,1,1,1,1]
    first = [0,1,1,1,1,1,1]
    second = [0,2,1,1,1,1,1]
    missing = [0,3,1,1,1,1,1]
    selected0 = [0,4,1,1,1,1,1]
    selected1 = [0,5,1,1,1,1,1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc.sections.iter().find(|s| s.path == ["UI", "hud"]).unwrap();
    let source = native_ui::compile(ui, &logic).unwrap();
    for binding in [
        "optional(ui.panel.choices[1024])",
        "optional(ui.panel.title[0])",
        "selected(ui.panel.title, 0)",
        "selected(ui.panel.selected, -1)",
        "paragraphs(ui.panel.selected)",
        "optional(ui.panel.missing)",
    ] {
        let invalid = parse_rune(&format!(
            "@UI/hud\nlayout = top\nbindings:\n    x = {binding}\nstyles:\n    x = [0,0,1,1,1,1,1]\n"
        )).unwrap();
        assert!(native_ui::compile(&invalid.sections[0], &logic).is_err(), "{binding}");
    }
    let program = format!(
        r#"
mod host {{ pub trait Display {{ fn display(&self) -> Vec<(String, String)>; }} }}
{}
{source}
fn main() {{
    use host::Display;
    let mut game = State::default();
    assert!(game.display().iter().all(|(_, value)| value.is_empty()));
    game.a_show();
    let actual = game.display().into_iter().map(|(_, value)| value).collect::<Vec<_>>();
    assert_eq!(actual, ["MENU", "FIRST\nSECOND", "ONE", "TWO", "", "", ">"]);
    game.a_show_single();
    let actual = game.display().into_iter().map(|(_, value)| value).collect::<Vec<_>>();
    assert_eq!(actual, ["MENU", "READY", "ONE", "", "", ">", ""]);
    game.a_hide();
    assert!(game.display().iter().all(|(_, value)| value.is_empty()));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("panel.rs");
    let binary = dir.path().join("panel");
    fs::write(&file, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = std::process::Command::new(binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn native_ui_optional_field_on_unshared_record() {
    let doc = parse_rune(r#"
@Logic/game
state:
    ui = {"heading":"READY","detail":"detail"}
action hide():
    ui = {"detail":"detail"}
action show():
    ui = {"heading":"BACK","detail":"detail"}
@UI/hud
layout = top
bindings:
    heading = optional(ui.heading)
styles:
    heading = [0,0,1,1,1,1,1]
"#).unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc.sections.iter().find(|section| section.path == ["UI", "hud"]).unwrap();
    let ui = native_ui::compile(ui, &logic).unwrap();
    let program = format!(r#"
mod host {{ pub trait Display {{ fn display(&self) -> Vec<(String, String)>; }} }}
{}
{ui}
fn main() {{
    use host::Display;
    let mut game = State::default();
    assert_eq!(game.display()[0].1, "READY");
    game.a_hide(); assert_eq!(game.display()[0].1, "");
    game.a_show(); assert_eq!(game.display()[0].1, "BACK");
}}
"#, logic.source);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("optional-ui.rs");
    let binary = dir.path().join("optional-ui");
    fs::write(&file, program).unwrap();
    let result = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"]).arg(&file).arg("-o").arg(&binary).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let result = std::process::Command::new(binary).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn shared_collection_gpu_binding_observes_mutations_from_other_collection() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    physics = []
    render = []
action initialize():
    physics.push({"x":1,"y":2})
    render.push(physics[0])
action move():
    physics[0].x = 7
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffers = [native_bindings::Buffer {
        name: "items".into(),
        count: 2,
        stride: 8,
        fields: vec![("position".into(), "vec2f".into())],
    }];
    let bindings = ["items[].position = [render[].x, render[].y]".into()];
    let binding = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{binding}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    game.a_move();
    let mut writes = Vec::new();
    game.upload(|name, offset, bytes| {{
        writes.push((name.to_owned(), offset, bytes.to_vec()));
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(writes.len(), 2);
    assert_eq!((&writes[0].0[..], writes[0].1), ("items", 0));
    assert_eq!(f32::from_ne_bytes(writes[0].2[0..4].try_into().unwrap()), 7.0);
    assert_eq!(f32::from_ne_bytes(writes[0].2[4..8].try_into().unwrap()), 2.0);
    assert_eq!(writes[1].2, vec![0; 8]);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("shared_binding.rs");
    let binary = dir.path().join("shared_binding");
    fs::write(&source, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(binary).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn bindings_reject_unknown_invalid_and_out_of_bounds_targets() {
    let (logic, buffers, _) = pong();
    for binding in [
        "bad[0].positions = [left_y, right_y, ball_x, ball_y]",
        "court[1].positions = [left_y, right_y, ball_x, ball_y]",
        "court[0].missing = [left_y, right_y, ball_x, ball_y]",
        "court[0].positions = [left_y, right_y]",
        "court[0].positions = [status, right_y, ball_x, ball_y]",
        "court[0].positions = [missing, right_y, ball_x, ball_y]",
        "court[-1].positions = [left_y, right_y, ball_x, ball_y]",
    ] {
        assert!(
            native_bindings::compile(&logic, &buffers, &[binding.into()]).is_err(),
            "{binding}"
        );
    }
    let binding = "court[0].positions = [left_y, right_y, ball_x, ball_y]".to_string();
    assert!(native_bindings::compile(&logic, &buffers, &[binding.clone(), binding]).is_err());
    assert!(native_bindings::compile(&logic, &buffers, &[]).is_err());
}

#[test]
fn field_offsets_respect_gpu_alignment_and_element_stride() {
    let doc = parse_rune("@Logic/game\nstate:\n    x = 1\n    y = 2\n").unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffer = native_bindings::Buffer {
        name: "items".into(),
        count: 2,
        stride: 32,
        fields: vec![
            ("a".into(), "f32".into()),
            ("b".into(), "vec2f".into()),
            ("c".into(), "vec3f".into()),
        ],
    };
    let source =
        native_bindings::compile(&logic, &[buffer], &["items[1].b = [x, y]".into()]).unwrap();
    assert!(source.contains("upload(\"items\", 40,"));
}

#[test]
fn pong_bindings_produce_runtime_plan_in_declaration_order() {
    let (logic, buffers, bindings) = pong();
    let plan = native_bindings::plan(&logic, &buffers, &bindings).unwrap();
    assert_eq!(plan.len(), 12);
    assert_eq!(plan[0].buffer, "court");
    assert_eq!(plan[0].offset, 0);
    assert_eq!(plan[0].state, ["left_y", "right_y", "ball_x", "ball_y"]);
    assert_eq!(plan[1].offset, 16);
    assert_eq!(plan[2].offset, 32);
    assert_eq!(plan[3].offset, 48);
    assert_eq!(plan[3].state, ["impact_flash"]);
    assert_eq!(plan[4].offset, 64);
    assert_eq!(plan[5].offset, 80);
    assert_eq!(plan[6].offset, 96);
    assert_eq!(plan[7].offset, 112);
    assert_eq!(plan[8].offset, 128);
    assert_eq!(
        plan[8].state,
        ["left_burn", "right_burn", "left_vines", "right_vines"]
    );
    assert_eq!(plan[9].offset, 144);
    assert_eq!(
        plan[9].state,
        ["result_mode", "result_mode", "result_mode", "result_mode"]
    );
    let powerups = plan[10].collection.as_ref().unwrap();
    assert_eq!((powerups.capacity, powerups.fixed_len), (3, 3));
    assert_eq!(powerups.fields, ["x", "y", "kind", "age"]);
    let binding = &plan[11];
    assert_eq!(binding.buffer, "extra_balls");
    let collection = binding.collection.as_ref().unwrap();
    assert_eq!((collection.capacity, collection.fixed_len), (23, 0));
    assert!(collection.dynamic);
    assert_eq!(collection.fields, ["x", "y", "active", "active"]);
    let bytes = plan[0]
        .encode(&serde_json::json!({
            "left_y": 100, "right_y": 200, "ball_x": 300, "ball_y": 400
        }))
        .unwrap();
    assert_eq!(
        bytes
            .chunks_exact(4)
            .map(|part| f32::from_ne_bytes(part.try_into().unwrap()))
            .collect::<Vec<_>>(),
        [100.0, 200.0, 300.0, 400.0]
    );
    assert!(plan[0].encode(&serde_json::json!({"left_y": 1})).is_err());
    assert!(plan[0]
        .encode(&serde_json::json!({"left_y": "bad"}))
        .is_err());
}

#[test]
fn structured_state_can_bind_to_gpu_and_ui() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    things = [{"x":2,"name":"crate"}]
@UI/hud
layout = top
bindings:
    title = things[0].name
styles:
    title = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffer = native_bindings::Buffer {
        name: "items".into(),
        count: 1,
        stride: 4,
        fields: vec![("x".into(), "f32".into())],
    };
    let rows = ["items[0].x = [things[0].x]".into()];
    let plan = native_bindings::plan(&logic, std::slice::from_ref(&buffer), &rows).unwrap();
    let length_plan = native_bindings::plan(
        &logic,
        std::slice::from_ref(&buffer),
        &["items[0].x = [things.length]".into()],
    )
    .unwrap();
    assert_eq!(
        length_plan[0]
            .encode(&serde_json::json!({"things":[{"x":3.5}]}))
            .unwrap(),
        1.0_f32.to_ne_bytes()
    );
    assert!(native_bindings::compile(
        &logic,
        std::slice::from_ref(&buffer),
        &["items[0].x = [things.length]".into()]
    )
    .unwrap()
    .contains("1 as f32"));
    assert_eq!(
        plan[0]
            .encode(&serde_json::json!({"things":[{"x":3.5}]}))
            .unwrap(),
        3.5_f32.to_ne_bytes()
    );
    assert!(plan[0].encode(&serde_json::json!({"things":[]})).is_err());
    let binding = native_bindings::compile(&logic, &[buffer], &rows).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{binding}
{ui}
fn main() {{
    use host::{{Display, Snapshot}};
    let mut game = State::default();
    game.f_things.0.f_x = 3.5;
    game.upload(|name, offset, bytes| {{
        assert_eq!((name, offset), ("items", 0));
        assert_eq!(f32::from_ne_bytes(bytes.try_into().unwrap()), 3.5);
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(game.display(), [("title".to_owned(), "crate".to_owned())]);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("bindings.rs");
    let binary = dir.path().join("bindings");
    fs::write(&source, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(std::process::Command::new(binary)
        .status()
        .unwrap()
        .success());
}

#[test]
fn gpu_bindings_reject_dynamic_collection_state() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    balls = []
action spawn():
    balls.push({"x":1})
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffer = native_bindings::Buffer {
        name: "items".into(),
        count: 1,
        stride: 4,
        fields: vec![("x".into(), "f32".into())],
    };
    for path in ["balls[0].x"] {
        let error = native_bindings::compile(
            &logic,
            std::slice::from_ref(&buffer),
            &[format!("items[0].x = [{path}]")],
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("dynamic collection"),
            "{path}: {error:#}"
        );
    }
    let binding =
        native_bindings::plan(&logic, &[buffer], &["items[0].x = [balls.length]".into()]).unwrap();
    assert_eq!(
        binding[0]
            .encode(&serde_json::json!({"balls":[{}, {}]}))
            .unwrap(),
        2.0_f32.to_ne_bytes()
    );
}

#[test]
fn dynamic_collection_bindings_pack_clear_and_validate_in_both_paths() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    balls = []
action add():
    balls.push({"x":2,"y":3,"active":1})
    balls.push({"x":4,"y":5,"active":1})
action remove():
    balls = remove_at(balls, 0)
action overflow():
    balls.push({"x":6,"y":7,"active":1})
    balls.push({"x":8,"y":9,"active":1})
"#,
    )
    .unwrap();
    let (mut preview, logic) =
        rune_runtime::apps::guppie::interpreter::Interpreter::new(&doc, "game").unwrap();
    let buffers = vec![
        native_bindings::Buffer {
            name: "items".into(),
            count: 3,
            stride: 32,
            fields: vec![
                ("other".into(), "vec4f".into()),
                ("position".into(), "vec4f".into()),
            ],
        },
        native_bindings::Buffer {
            name: "meta".into(),
            count: 1,
            stride: 4,
            fields: vec![("count".into(), "f32".into())],
        },
    ];
    let rows = vec![
        "items[].position = [balls[].x, balls[].y, balls[].active, balls[].active]".into(),
        "meta[0].count = [balls.length]".into(),
    ];
    let plan = native_bindings::plan(&logic, &buffers, &rows).unwrap();
    let floats = |bytes: &[u8]| {
        bytes
            .chunks_exact(4)
            .map(|part| f32::from_ne_bytes(part.try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    preview.invoke("add", &[]).unwrap();
    let writes = plan[0].encode_writes(preview.state()).unwrap();
    assert_eq!(
        writes.iter().map(|(offset, _)| *offset).collect::<Vec<_>>(),
        [16, 48, 80]
    );
    assert_eq!(floats(&writes[0].1), [2.0, 3.0, 1.0, 1.0]);
    assert_eq!(floats(&writes[1].1), [4.0, 5.0, 1.0, 1.0]);
    assert_eq!(floats(&writes[2].1), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(floats(&plan[1].encode(preview.state()).unwrap()), [2.0]);
    preview.invoke("remove", &[]).unwrap();
    let writes = plan[0].encode_writes(preview.state()).unwrap();
    assert_eq!(floats(&writes[0].1), [4.0, 5.0, 1.0, 1.0]);
    assert_eq!(floats(&writes[1].1), [0.0; 4]);
    preview.invoke("overflow", &[]).unwrap();
    preview.invoke("overflow", &[]).unwrap();
    assert!(plan[0]
        .encode_writes(preview.state())
        .unwrap_err()
        .to_string()
        .contains("exceeds GPU buffer"));

    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let bindings = native_bindings::compile(&logic, &buffers, &rows).unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{bindings}
fn capture(game: &State) -> Result<Vec<(String, u64, Vec<u8>)>, host::SnapshotError<()>> {{
    let mut result = Vec::new();
    host::Snapshot::upload(game, |name, offset, bytes| {{ result.push((name.to_owned(), offset, bytes.to_vec())); Ok(()) }})?;
    Ok(result)
}}
fn main() {{
    let mut game = State::default();
    game.a_add();
    let writes = capture(&game).unwrap();
    assert_eq!(writes.len(), 4);
    assert_eq!(writes[0].1, 16);
    assert_eq!(writes[1].1, 48);
    assert_eq!(writes[2].1, 80);
    assert_eq!(writes[0].2, [2.0_f32, 3.0, 1.0, 1.0].iter().flat_map(|v| v.to_ne_bytes()).collect::<Vec<_>>());
    assert_eq!(writes[2].2, vec![0; 16]);
    assert_eq!(writes[3].2, 2.0_f32.to_ne_bytes());
    game.a_remove();
    let writes = capture(&game).unwrap();
    assert_eq!(writes[1].2, vec![0; 16]);
    game.a_overflow();
    game.a_overflow();
    let mut uploads = 0;
    let result = host::Snapshot::upload(&game, |_, _, _| {{ uploads += 1; Ok::<(), ()>(()) }});
    assert!(matches!(result, Err(host::SnapshotError::Invalid(_))));
    assert_eq!(uploads, 0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("collection.rs");
    let binary = dir.path().join("collection");
    fs::write(&path, program).unwrap();
    let output = std::process::Command::new("rustc")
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
    assert!(std::process::Command::new(binary)
        .status()
        .unwrap()
        .success());

    for bad in [
        "items[].position = [balls[].x, balls[].y, balls[].active, balls[].missing]",
        "items[].position = [balls[].x, balls[].y, other[].x, balls[].active]",
        "items[].position = [balls[0].x, balls[].y, balls[].active, balls[].active]",
        "items[].position = [balls[].x]",
    ] {
        assert!(
            native_bindings::plan(&logic, &buffers, &[bad.into()]).is_err(),
            "{bad}"
        );
    }
    let duplicate = [
        rows[0].clone(),
        "items[1].position = [balls.length, balls.length, balls.length, balls.length]".into(),
    ];
    assert!(native_bindings::plan(&logic, &buffers, &duplicate).is_err());
    assert!(native_bindings::plan(
        &logic,
        &buffers,
        &[duplicate[1].clone(), duplicate[0].clone()]
    )
    .is_err());
}

#[test]
fn pong_controls_and_bindings_run_through_compiled_native_scene() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (logic, buffers, bindings) = pong();
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "match"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    let bindings = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "scoreboard"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let key_entries = scene
        .keys
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let command_entries = scene
        .commands
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let program = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{logic}
{adapter}
{bindings}
{ui}
fn main() {{
    let mut engine = host::Host::start(State::default(), 60, [{key_entries}].into_iter().collect(), [{command_entries}].into_iter().collect()).unwrap();
    let ui = engine.display();
    assert_eq!(ui[0], ("left_score".to_owned(), "0".to_owned()));
    assert_eq!(ui[1], ("right_score".to_owned(), "0".to_owned()));
    assert!(ui[2].1.contains("PRESS ENTER"));
    let styles = State::ui_styles();
    assert_eq!(styles.len(), 30);
    assert_eq!(styles[0], ("left_score", [530.0, 34.0], 3.0, [0.05, 0.8, 1.0, 1.0]));
    assert_eq!(ui[11].1, "CPU: NORMAL");
    assert_eq!(ui[12].1, "SELECT CPU DIFFICULTY");
    assert_eq!(ui[17].1, "SELECTED");
    engine.key_down::<String>("ArrowLeft", false).unwrap();
    assert_eq!(engine.display()[16].1, "SELECTED");
    assert_eq!(engine.display()[17].1, "");
    engine.key_down::<String>("ArrowRight", false).unwrap();
    assert_eq!(engine.display()[17].1, "SELECTED");
    engine.key_down::<String>("Digit3", false).unwrap();
    assert_eq!(engine.display()[11].1, "CPU: HARD");
    engine.key_down::<String>("Digit2", false).unwrap();
    assert_eq!(engine.display()[11].1, "CPU: NORMAL");
    engine.key_down::<String>("KeyQ", false).unwrap();
    assert_eq!(engine.display()[27].1, "Q/E  MATCH POINTS: 5");
    engine.key_down::<String>("KeyE", false).unwrap();
    assert_eq!(engine.display()[27].1, "Q/E  MATCH POINTS: 7");
    engine.key_down::<String>("Enter", false).unwrap();
    assert!(engine.display()[2].1.contains("FIRST TO 7"));
    assert_eq!(engine.display()[12].1, "");
    engine.key_down::<String>("Digit1", false).unwrap();
    assert_eq!(engine.display()[11].1, "CPU: NORMAL");
    engine.key_down::<String>("KeyS", false).unwrap();
    engine.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())).unwrap();
    engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| {{
        let values = bytes.chunks_exact(4).map(|part| f32::from_ne_bytes(part.try_into().unwrap())).collect::<Vec<_>>();
        if name == "extra_balls" || name == "powerups" {{
            let capacity = if name == "extra_balls" {{ 23 }} else {{ 3 }};
            assert!(offset < capacity * 16 && offset % 16 == 0);
            assert_eq!(values, [0.0, 0.0, 0.0, 0.0]);
            return Ok::<(), String>(());
        }}
        assert_eq!(name, "court");
        match offset {{
            0 => assert_eq!(values, [289.25, 281.25, 500.0, 281.25]),
            16 => assert_eq!(values, [500.0, 281.25, 500.0, 281.25]),
            32 => assert_eq!(values, [500.0, 281.25, 500.0, 281.25]),
            48 => assert_eq!(values, [0.0]),
            64 => assert_eq!(values, [500.0, 281.25, 0.0, 1.0]),
            80 => assert_eq!(values, [60.0, 60.0, 0.0, 0.0]),
            96 => assert_eq!(values, [0.0, 500.0, 281.25, 0.0]),
            112 => assert_eq!(values, [0.0, 0.0, 0.0, 0.0]),
            128 => assert_eq!(values, [0.0, 0.0, 0.0, 0.0]),
            144 => assert_eq!(values, [0.0, 0.0, 0.0, 0.0]),
            _ => panic!("unexpected binding offset {{offset}}"),
        }}
        Ok::<(), String>(())
    }}).unwrap();
    engine.key_down::<String>("KeyR", false).unwrap();
    assert!(engine.display()[2].1.contains("PRESS ENTER"));
    assert_eq!(engine.display()[11].1, "CPU: NORMAL");
    assert_eq!(engine.display()[27].1, "Q/E  MATCH POINTS: 7");
    engine.key_up::<String>("Enter").unwrap();
    engine.key_down::<String>("Enter", false).unwrap();
    engine.key_down::<String>("Space", false).unwrap();
    assert!(engine.display()[2].1.contains("R: TITLE"));
    engine.key_up::<String>("KeyR").unwrap();
    engine.key_down::<String>("KeyR", false).unwrap();
    assert!(engine.display()[2].1.contains("PRESS ENTER"));
}}
"#,
        logic = logic.source,
        adapter = scene.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scene.rs");
    let binary = dir.path().join("scene");
    fs::write(&source, program).unwrap();
    let result = std::process::Command::new("rustc")
        .args(["--edition=2021", "-O"])
        .arg(source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = std::process::Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn native_ui_rejects_unknown_invalid_or_unsupported_bindings() {
    let (logic, _, _) = pong();
    for source in [
        "@UI/test\nlayout = top\nbindings:\n    score = missing\n",
        "@UI/test\nlayout = bottom\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\n    score = right_score\n",
        "@UI/test\nlayout = top\nbindings:\n    bad-name = left_score\n",
        "@UI/test\nlayout = top\nunexpected = yes\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    score = [0, 0, 0, 1, 1, 1, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    bad = [0, 0, 1, 1, 1, 1, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    score = [0, 0, 1, 1, 1, 2, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    a = left_score\n    b = right_score\nstyles:\n    a = [0, 0, 1, 1, 1, 1, 1]\n",
    ] {
        let doc = parse_rune(source).unwrap();
        assert!(
            native_ui::compile(&doc.sections[0], &logic).is_err(),
            "{source}"
        );
    }
}

#[test]
fn native_ui_validates_reusable_panels() {
    let (logic, _, _) = pong();
    let prefix = "@UI/test\nlayout = top\nbindings:\n    title = title\nstyles:\n    title = [0, 0, 1, 1, 1, 1, 1]\npanels:\n";
    for (row, valid) in [
        ("    title = [10, 20, 200, 80, 0.1, 0.2, 0.3, 0.9]\n", true),
        ("    missing = [10, 20, 200, 80, 0, 0, 0, 1]\n", false),
        ("    title = [10, 20, 0, 80, 0, 0, 0, 1]\n", false),
        ("    title = [10, 20, 200, 80, 0, 0, 0, 2]\n", false),
        ("    title = [10, 20, 200, 80, 0, 0, 0]\n", false),
        ("    title = [10, 20, NaN, 80, 0, 0, 0, 1]\n", false),
    ] {
        let doc = parse_rune(&format!("{prefix}{row}")).unwrap();
        assert_eq!(
            native_ui::compile(&doc.sections[0], &logic).is_ok(),
            valid,
            "{row}"
        );
    }
    let prefix = "@UI/test\nlayout = top\nbindings:\n    title = title\n    selection = help\nstyles:\n    title = [0, 0, 1, 1, 1, 1, 1]\n    selection = [0, 1, 1, 1, 1, 1, 1]\ncards:\n";
    for (row, valid) in [
        (
            "    title = selection, [0, 0, 100, 50, 0, 0, 0, 1, 0.1, 0.5, 0.5, 0.8]\n",
            true,
        ),
        (
            "    title = missing, [0, 0, 100, 50, 0, 0, 0, 1, 0.1, 0.5, 0.5, 0.8]\n",
            false,
        ),
        (
            "    missing = selection, [0, 0, 100, 50, 0, 0, 0, 1, 0.1, 0.5, 0.5, 0.8]\n",
            false,
        ),
        (
            "    title = selection, [0, 0, 100, 0, 0, 0, 0, 1, 0.1, 0.5, 0.5, 0.8]\n",
            false,
        ),
        (
            "    title = selection, [0, 0, 100, 50, 0, 0, 0, 1, 0.1, 0.5, 0.5, 2]\n",
            false,
        ),
        (
            "    title = selection, [0, 0, 100, 50, 0, 0, 0, 1]\n",
            false,
        ),
    ] {
        let doc = parse_rune(&format!("{prefix}{row}")).unwrap();
        assert_eq!(
            native_ui::compile(&doc.sections[0], &logic).is_ok(),
            valid,
            "{row}"
        );
    }
}

#[test]
fn inferred_nested_record_arrays_reject_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"rows":[]}
action show():
    hud = {"rows":[{"value":1},{"value":2,"label":"two"}]}
@UI/hud
layout = top
bindings:
    value = hud.rows.length
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    assert!(native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [hud.rows.length]")],
    )
    .is_err());
}

#[test]
fn shared_nested_record_arrays_reject_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"rows":[]}
    count = 0
action build():
    entries = [{"value":1}]
    hud = {"rows":entries}
action read():
    count = entries.length
@UI/hud
layout = top
bindings:
    value = hud.rows.length
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    assert!(native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [hud.rows.length]")],
    )
    .is_err());
}

#[test]
fn inferred_model_fields_reject_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    actor = {"x":0,"y":0,"model":"red"}
action move():
    actor.pitch = 30
@UI/hud
layout = top
bindings:
    value = actor.pitch
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    assert!(native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [actor.pitch]")],
    )
    .is_err());
}

#[test]
fn added_empty_array_rejects_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
action show():
    hud = {"title":"open","slots":[]}
@UI/hud
layout = top
bindings:
    value = hud.slots.length
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    let error = native_ui::compile(ui, &logic).unwrap_err();
    assert!(error.to_string().contains("potentially absent array"));
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    let error = native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [hud.slots.length]")],
    )
    .unwrap_err();
    assert!(error.to_string().contains("potentially absent array"));
}

#[test]
fn added_record_shared_arrays_reject_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
action build():
    entries = [{"value":1}]
    hud = {"title":"open","grid":{"items":entries}}
@UI/hud
layout = top
bindings:
    value = hud.grid.items.length
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    assert!(native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [hud.grid.items.length]")],
    )
    .is_err());
}

#[test]
fn omitted_record_fields_are_rejected_by_ui_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = {"title":"ready","active":true}
action omit():
    record = {"active":true}
@UI/hud
layout = top
bindings:
    title = record.title
styles:
    title = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic)
        .unwrap_err()
        .to_string()
        .contains("potentially absent record fields"));
}

#[test]
fn newly_added_scalar_fields_are_rejected_by_ui_and_gpu_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = {"title":"ready"}
action show():
    record = {"title":"active","count":1}
@UI/hud
layout = top
bindings:
    value = record.count
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic)
        .unwrap_err()
        .to_string()
        .contains("potentially absent record fields"));
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    assert!(native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [record.count]")],
    )
    .is_err());
}

#[test]
fn nullable_record_fields_are_rejected_by_gpu_and_ui_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    weapon = null
action tick(input):
    weapon = {"x":58}
@UI/hud
layout = top
bindings:
    value = weapon.x
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    let error =
        native_bindings::compile(&logic, &buffers, &[String::from("items[0].x = [weapon.x]")])
            .unwrap_err();
    assert!(
        error.to_string().contains("nullable record state"),
        "{error:#}"
    );
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic)
        .unwrap_err()
        .to_string()
        .contains("nullable records"));
}

#[test]
fn newly_added_record_variant_fields_reject_gpu_and_ui_bindings() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
action short():
    hud = {"title":"ready","overlay":{"lines":[]}}
action long():
    hud = {"title":"ready","overlay":{"lines":["one"],"scale":1}}
@UI/hud
layout = top
bindings:
    value = hud.overlay.scale
styles:
    value = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffers = vec![native_bindings::Buffer {
        name: "items".to_owned(),
        count: 1,
        stride: 4,
        fields: vec![("x".to_owned(), "f32".to_owned())],
    }];
    let error = native_bindings::compile(
        &logic,
        &buffers,
        &[String::from("items[0].x = [hud.overlay.scale]")],
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("nullable record state"),
        "{error:#}"
    );
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic).is_err());
}

#[test]
fn native_scene_propagates_map_lookup_faults() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
commands:
    Enter -> start
@Logic/game
state:
    values = {"01":1}
    result = 0
action initialize():
    result = values["missing"]
action start():
    result = values["missing"]
action tick(input):
    result = values["missing"]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_scene::compile(&doc, scene, &logic).unwrap();
    let source = format!(
        r#"
{}
mod lifecycle {{
    pub enum ActionArgument {{}}
    pub trait Game {{
        type Error;
        fn initialize(&mut self) -> Result<(), Self::Error>;
        fn tick(&mut self, input: &std::collections::BTreeMap<String, bool>) -> Result<(), Self::Error>;
        fn command(&mut self, name: &str) -> Result<(), Self::Error>;
        fn command_with_args(&mut self, name: &str, args: &[ActionArgument]) -> Result<(), Self::Error>;
        fn drain_audio_events(&mut self) -> Vec<String>;
    }}
}}
{}
fn main() {{
    use lifecycle::Game;
    assert!(State::default().initialize().unwrap_err().contains("missing key"));
    assert!(State::default().tick(&std::collections::BTreeMap::new()).unwrap_err().contains("missing key"));
    assert!(State::default().command("start").unwrap_err().contains("missing key"));
}}
"#,
        logic.source, compiled.source,
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map_fault.rs");
    let binary = dir.path().join("map_fault");
    fs::write(&path, source).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(path)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(std::process::Command::new(binary)
        .status()
        .unwrap()
        .success());
}

#[test]
fn native_scene_rejects_unsupported_controls_and_wrong_actions() {
    let (logic, _, _) = pong();
    for (controls, expected) in [
        (
            "keys:\n    KeyF -> up\ncommands:\n    KeyF -> start\n",
            "both an input and a command",
        ),
        ("commands:\n    Enter -> tick\n", "no parameters"),
        ("commands:\n    Enter -> missing\n", "no parameters"),
        ("keys:\n    F1 -> up\n", "unsupported native physical key"),
        (
            "gamepad:\n    Button0 -> missing_input\n",
            "unknown Guppie input",
        ),
    ] {
        let doc = parse_rune(&format!(
            "@Scene/demo\ncontrols = demo\n@Controls/demo\n{controls}"
        ))
        .unwrap();
        let scene = doc
            .sections
            .iter()
            .find(|section| section.path == ["Scene", "demo"])
            .unwrap();
        let error = native_scene::compile(&doc, scene, &logic).err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
}

#[test]
fn native_scene_accepts_shift_keys() {
    let (logic, _, _) = pong();
    let doc = parse_rune(
        "@Scene/demo\ncontrols = demo\n@Controls/demo\nkeys:\n    ShiftLeft -> up\n    ShiftRight -> down\n",
    )
    .unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_scene::compile(&doc, scene, &logic).unwrap();
    assert_eq!(
        compiled.keys.get("ShiftLeft").map(String::as_str),
        Some("up")
    );
    assert_eq!(
        compiled.keys.get("ShiftRight").map(String::as_str),
        Some("down")
    );
}

#[test]
fn native_scene_preserves_non_keyboard_controls_without_binding_them_natively() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
keys:
    KeyW -> aim_up
    KeyS -> duck
gamepad:
    Axis0 -> {"input":"move_x","deadzone":0.18}
mouse:
    Left -> fire
touch = {"joystick":{"up":"aim_up","down":"duck"}}
@Logic/game
action initialize():
action tick(input):
    local vertical = input.aim_up || input.up || input.duck || input.down || input.move_x || input.fire
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_scene::compile(&doc, scene, &logic).unwrap();
    assert_eq!(
        compiled.keys.get("KeyW").map(String::as_str),
        Some("aim_up")
    );
    assert_eq!(compiled.keys.get("KeyS").map(String::as_str), Some("duck"));
    assert_eq!(
        compiled.browser_controls["gamepad"]["Axis0"]["input"],
        "move_x"
    );
    assert_eq!(compiled.browser_controls["mouse"]["Left"], "fire");
    assert_eq!(
        compiled.browser_controls["touch"]["joystick"]["down"],
        "duck"
    );
}

#[test]
fn neon_circuit_native_overlay_and_enter_use_game_state() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/neon_circuit/neon_circuit.rune",
    ))
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "neon_circuit").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "neon_circuit_guppie"])
        .unwrap();
    let scene_3d = rune_runtime::apps::guppie::native_3d::compile(&doc, scene, &logic, [960.0, 540.0]).unwrap();
    let scene = native_scene::compile(&doc, scene, &logic).unwrap();
    assert_eq!(
        scene.commands.get("Enter").map(String::as_str),
        Some("guppie_advance")
    );
    assert!(scene.source.contains("\"guppie_advance\" =>"));
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "neon_circuit_overlay"])
        .unwrap();
    let source = native_ui::compile(ui, &logic).unwrap();
    for member in ["hud_detail", "hud_goal", "banner", "rack"] {
        assert!(source.contains(&format!("f_{member}.clone()")), "{member}");
    }
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let keys = scene.keys.iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let commands = scene.commands.iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let program = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{}
{}
{source}
{bindings}
fn main() {{
    use host::{{Display, Snapshot}};
    let mut game = State::default();
    let mut lifecycle = lifecycle::Lifecycle::start(
        30, [{keys}].into_iter().collect(), [{commands}].into_iter().collect(), &mut game
    ).expect("initializing game");
    let text = |game: &State, key: &str| game.display().into_iter()
        .find(|(name, _)| name == key).unwrap().1;
    assert_eq!(game.f_status, "title");
    assert_eq!(text(&game, "panel_title"), "DISMANTLE 12 ROGUE ROBOTS");
    assert_eq!(text(&game, "heading"), "NEON CIRCUIT");
    assert_eq!(text(&game, "choice0"), "NEW GAME");
    assert_eq!(text(&game, "initial"), ">");
    game.a_sync_overlay();
    assert_eq!(text(&game, "exit"), "EXIT");
    assert_eq!(text(&game, "meter0"), "");
    game.validate().expect("title snapshot");
    let upload = |game: &State, offset: usize| {{
        let mut result = None;
        game.upload(|name, at, bytes| {{
            if name == "objects" && at == offset as u64 * 48 {{
                result = Some(bytes.to_vec());
            }}
            Ok::<(), ()>(())
        }}).expect("uploading snapshot");
        let bytes = result.expect("model slot");
        bytes.chunks_exact(4).map(|part| f32::from_ne_bytes(part.try_into().unwrap())).collect::<Vec<_>>()
    }};
    let title_slot = game.f_scenery.len() + game.f_title_scenery.len();
    let title = upload(&game, title_slot);
    assert_eq!(title[0], 18.0);
    assert_eq!(title[6], 1.0, "title monument is visible");
    lifecycle.key_down("Enter", false, &mut game).expect("entering stage select");
    lifecycle.key_up::<String>("Enter").unwrap();
    assert_eq!(game.f_status, "select");
    assert_eq!(text(&game, "panel_title"), "");
    assert_eq!(text(&game, "heading"), "");
    assert!(text(&game, "detail").contains("VOLT VIPER"));
    assert_eq!(text(&game, "focus0"), ">");
    game.validate().expect("stage select snapshot");
    let title_slot = game.f_scenery.len() + game.f_title_scenery.len();
    assert_eq!(upload(&game, title_slot)[6], 0.0, "title monument hidden on select");
    let avatar_slot = title_slot + 1 + game.f_lamps.len() + game.f_barriers_fx.len()
        + game.f_hazards_fx.len() + game.f_checkpoints.len() + game.f_pickups.len()
        + game.f_enemies.len() + 1 + game.f_boss_satellites.len() + game.f_shots.len() + game.f_enemy_shots.len();
    let avatar = upload(&game, avatar_slot);
    assert_eq!(avatar[0], 12.5);
    assert_eq!(avatar[6], 1.0, "selection player is visible");
    let boss = upload(&game, avatar_slot + 5);
    assert_eq!(boss[0], 21.5);
    assert_eq!(boss[6], 1.0, "selection boss is visible");
    lifecycle.key_down("ArrowRight", false, &mut game).unwrap();
    lifecycle.advance(std::time::Duration::ZERO, &mut game).unwrap();
    lifecycle.advance(std::time::Duration::from_millis(34), &mut game).expect("moving selection");
    lifecycle.key_up::<String>("ArrowRight").unwrap();
    assert_eq!(game.f_selected_stage, 1.0);
    lifecycle.advance(std::time::Duration::from_millis(67), &mut game).unwrap();
    assert_eq!(text(&game, "focus1"), ">");
    assert!(text(&game, "detail").contains("CRYO"));
    lifecycle.key_down("Enter", false, &mut game).expect("launching selected stage");
    lifecycle.key_up::<String>("Enter").unwrap();
    assert_eq!(game.f_status, "playing");
    game.validate().expect("gameplay snapshot");
    game.f_campaign.f_weapons.insert("volt".into(), true);
    game.f_wheel_open = true;
    game.a_cycle_weapon(1.0);
    game.a_sync_overlay();
    assert_eq!(text(&game, "rack"), "VOLT SURGE");
    assert_eq!(text(&game, "active0"), "");
    assert_eq!(text(&game, "active1"), " ");
    assert_eq!(text(&game, "lock1"), "");
    assert_eq!(text(&game, "lock2"), " ");
    game.a_guppie_pause();
    assert_eq!(text(&game, "slot1"), "");
    assert_eq!(text(&game, "paused0"), ">");
    game.a_guppie_pause();
    game.a_cycle_weapon(-1.0);
    game.f_campaign.f_weapons.insert("volt".into(), false);
    game.f_wheel_open = false;
    game.a_refresh_ui();
    game.a_sync_overlay();
    assert_eq!(text(&game, "rack"), "");
    let original_health = game.f_health;
    let original_max_health = game.f_max_health;
    game.f_health = 4.0;
    game.f_max_health = 8.0;
    game.a_refresh_ui();
    game.a_sync_overlay();
    assert_eq!(text(&game, "meter0"), "HEALTH   4 / 8");
    assert_eq!(text(&game, "hp3"), " ");
    assert_eq!(text(&game, "hp4"), "");
    assert!(!text(&game, "meter1").is_empty(), "weapon meter is visible");
    assert_eq!(text(&game, "meter2"), "", "boss meter hidden before battle");
    game.f_boss_active = true;
    let boss = game.f_boss_entity.as_ref().unwrap().clone();
    let original_hp = boss.get("hp").unwrap();
    let original_max_hp = boss.get("max_hp").unwrap();
    let original_alive = boss.get("alive").unwrap();
    boss.set("alive", true.into()).unwrap();
    boss.set("hp", 5.into()).unwrap();
    boss.set("max_hp", 20.into()).unwrap();
    game.a_refresh_ui();
    game.a_sync_overlay();
    assert!(!text(&game, "meter2").is_empty());
    assert_eq!(text(&game, "boss2"), " ");
    assert_eq!(text(&game, "boss3"), "");
    game.f_boss_active = false;
    boss.set("hp", original_hp).unwrap();
    boss.set("max_hp", original_max_hp).unwrap();
    boss.set("alive", original_alive).unwrap();
    game.f_health = original_health;
    game.f_max_health = original_max_health;
    game.a_refresh_ui();
    game.a_sync_overlay();
    assert_eq!(text(&game, "meter2"), "", "boss meter clears after battle");
    game.a_burst(1.0, 1.0, 6.0);
    assert!(game.f_collection_error.is_none(), "burst: {{:?}}", game.f_collection_error);
    for frame in 0..120 {{
        lifecycle.advance(std::time::Duration::from_millis(34 * (frame + 2)), &mut game)
            .unwrap_or_else(|error| panic!("stage frame {{frame}}: {{error:?}}"));
        game.validate().unwrap_or_else(|error| panic!("stage snapshot {{frame}}: {{error}}"));
    }}
    let mut terrain = false;
    game.upload(|name, _, _| {{ terrain |= name == "terrain_data"; Ok::<(), ()>(()) }})
        .expect("uploading gameplay snapshot");
    assert!(terrain, "gameplay uploads its voxel world");
    // Replay the first visit using only starting equipment and ordinary inputs.
    let mut volt = State::default();
    volt.a_initialize();
    volt.a_load_stage(0.0);
    let drive = |game: &mut State, frames, key: &str, jump: bool| {{
        let mut keys = std::collections::BTreeMap::from([("fire".into(), true)]);
        if !key.is_empty() {{ keys.insert(key.to_owned(), true); }}
        for frame in 0..frames {{
            keys.insert("jump".into(), jump && frame < 14);
            game.a_guppie_tick(&keys);
            assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
        }}
    }};
    // Each segment specifies duration, direction, jump and expected landing height.
    let route: Vec<(usize, String, bool, u32)> = serde_json::from_str({volt_route:?}).unwrap();
    for (frames, key, jump, height) in route {{
        drive(&mut volt, frames, &key, jump);
        assert_eq!(volt.f_status, "playing");
        assert_eq!(volt.f_player.f_z, height as f64, "route at x={{}}", volt.f_player.f_x);
    }}
    assert!(volt.f_boss_active && volt.f_boss_door_locked);
    assert_eq!(volt.f_checkpoint.f_x, 153.5);
    // Hold the left side of the arena and shoot along the floor.
    for _ in 0..360 {{
        if volt.f_status != "playing" {{ break; }}
        drive(&mut volt, 1, "", false);
    }}
    assert_eq!(volt.f_status, "boss_dying", "remaining HP {{}}", volt.f_boss_entity.as_ref().unwrap().get("hp").unwrap());
    for _ in 0..120 {{
        if volt.f_escape_active {{ break; }}
        volt.a_guppie_tick(&std::collections::BTreeMap::new());
    }}
    assert!(volt.f_escape_active);
    for _ in 0..900 {{
        if volt.f_status != "playing" {{ break; }}
        drive(&mut volt, 1, "left", false);
    }}
    assert_eq!(volt.f_status, "boss_victory");
    // Reverse on each landing, then turn around and continue toward the gate.
    for (edge, height) in [(130.0, 17.0), (136.0, 12.0), (142.0, 7.0), (148.0, 2.0)] {{
        game.a_load_stage(0.0);
        game.f_player.f_x = edge + 1.5;
        game.f_player.f_z = height;
        game.f_invulnerable = 90.0;
        drive(&mut game, 40, "left", false);
        assert!(game.f_grounded && game.f_player.f_x >= edge);
        assert_eq!(game.f_player.f_z, height);
        drive(&mut game, 16, "right", false);
        assert!(game.f_player.f_x > edge + 2.0);
    }}
    // Walk from the ladder cap to the original deck without a jump or a fall.
    for (stage, x, z, climb, direction, steps) in [
        (0.0, 80.5, 6.0, 20, "right", 14),
        (1.0, 20.5, 2.0, 44, "left", 10),
    ] {{
        game.a_load_stage(stage);
        game.f_player.f_x = x;
        game.f_player.f_z = z;
        game.f_invulnerable = 120.0;
        let up = std::collections::BTreeMap::from([("aim_up".into(), true)]);
        for _ in 0..climb {{
            game.a_guppie_tick(&up);
        }}
        assert!(!game.f_on_ladder && game.f_grounded);
        assert_eq!(game.f_player.f_z, 9.0);
        let walk = std::collections::BTreeMap::from([(direction.into(), true)]);
        for _ in 0..steps {{
            game.a_guppie_tick(&walk);
            assert!(game.f_grounded);
            assert_eq!(game.f_player.f_z, 9.0);
        }}
        assert!(if stage == 0.0 {{ game.f_player.f_x > 83.0 }} else {{ game.f_player.f_x < 19.0 }});
    }}
    for stage in 0..12 {{
        game.a_load_stage(stage as f64);
        assert!(game.f_collection_error.is_none(), "stage {{stage}}: {{:?}}", game.f_collection_error);
        assert_eq!(game.f_status, "playing", "stage {{stage}}");
    }}
    game.a_load_stage(0.0);
    game.f_boss_entity.as_ref().unwrap().set("visible", true.into()).unwrap();
    let boss_slot = game.f_scenery.len() + game.f_title_scenery.len() + 1
        + game.f_lamps.len() + game.f_barriers_fx.len() + game.f_hazards_fx.len()
        + game.f_checkpoints.len() + game.f_pickups.len() + game.f_enemies.len();
    assert_eq!(upload(&game, boss_slot)[6], 1.0, "gameplay boss is visible");
    game.a_on_boss_defeated();
    assert!(game.f_collection_error.is_none(), "boss defeat: {{:?}}", game.f_collection_error);
    assert_eq!(game.f_status, "boss_dying");
    for frame in 0..160 {{
        lifecycle.advance(std::time::Duration::from_millis(34 * (frame + 122)), &mut game)
            .unwrap_or_else(|error| panic!("escape frame {{frame}}: {{error:?}}"));
        game.validate().unwrap_or_else(|error| panic!("escape snapshot {{frame}}: {{error}}"));
    }}
    assert!(game.f_escape_active, "boss defeat reaches the escape");
    assert!(game.f_escape_ticks > 0.0, "escape enemy updates have run");
    assert!(text(&game, "meter0").starts_with("HEALTH   "));
    assert!(text(&game, "meter1").starts_with("CAPSULE   "));
    assert_eq!(text(&game, "meter2"), "");
    let boss_slot = game.f_scenery.len() + game.f_title_scenery.len() + 1
        + game.f_lamps.len() + game.f_barriers_fx.len() + game.f_hazards_fx.len()
        + game.f_checkpoints.len() + game.f_pickups.len() + game.f_enemies.len();
    assert_eq!(upload(&game, boss_slot)[6], 0.0, "defeated boss is hidden");
    game.f_escape_time_limit = 2250.0;
    game.f_escape_ticks = 0.0;
    game.a_sync_overlay();
    assert_eq!(text(&game, "timer3"), "01:15");
    game.f_escape_ticks = 15.0;
    game.a_sync_overlay();
    assert_eq!(text(&game, "timer3"), "");
    assert_eq!(text(&game, "timer0"), "01:15");
    game.f_escape_ticks = 2249.0;
    game.a_sync_overlay();
    assert_eq!(text(&game, "timer3"), "00:01");
    game.a_return_to_title();
    game.f_has_progress = true;
    game.a_refresh_ui();
    game.a_sync_overlay();
    assert_eq!(text(&game, "exit_saved"), "EXIT");
    game.f_title_selected = 1.0;
    game.a_guppie_advance();
    assert!(game.f_title_confirm);
    assert_eq!(text(&game, "exit_saved"), "");
    game.a_guppie_back();
    game.f_title_selected = 2.0;
    game.a_guppie_advance();
    assert!(game.f_session_closed);
    assert_eq!(text(&game, "choice0"), "");
}}
"#,
        logic.source, scene.source, bindings = scene_3d.bindings,
        volt_route = include_str!("fixtures/neon_volt_route.json")
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"neon-ui-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\nryu-js = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), program).unwrap();
    let output = std::process::Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
        .env("RUSTFLAGS", "-Awarnings")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn native_scene_allows_mapped_escape_input() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
commands:
    Escape -> start
    KeyQ -> back
@Logic/game
state:
    returned = false
action initialize():
action tick(input):
    if input.back:
        returned = true
action start():
    returned = true
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_scene::compile(&doc, scene, &logic).unwrap();
    assert_eq!(
        scene.commands.get("Escape").map(String::as_str),
        Some("start")
    );
    assert_eq!(scene.keys.get("KeyQ").map(String::as_str), Some("back"));
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn compiled_pong_scene_uploads_to_native_gpu() {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (logic, buffers, bindings) = pong();
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "match"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    let bindings = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "scoreboard"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let glyphs: Vec<_> = (0..128)
        .map(|code| BASIC_FONTS.get(char::from(code as u8)).unwrap_or([0; 8]))
        .collect();
    let shader = fs::read_to_string("examples/games/guppie/pong/pong-metal.rune").unwrap();
    let graphics_config = serde_json::to_string(&graphics::compile(&shader).unwrap()).unwrap();
    let icon_shader = shader
        .replace("let t = frame.time;", "let t = 0.0;")
        .replace("let angle = t * 1.1;", "let angle = frame.time * 1.1;")
        .replace(
            "return color;\n    }\n    fn project_diamond",
            "return vec3f(0.5, 0.5, 0.5);\n    }\n    fn project_diamond",
        );
    assert_ne!(shader, icon_shader);
    let icon_config = serde_json::to_string(&graphics::compile(&icon_shader).unwrap()).unwrap();
    let diamond_shader = shader
        .replace("let t = frame.time;", "let t = 0.0;")
        .replace("let cy = cos(angle);", "let cy = cos(frame.time);")
        .replace("let sy = sin(angle);", "let sy = sin(frame.time);");
    let diamond_config =
        serde_json::to_string(&graphics::compile(&diamond_shader).unwrap()).unwrap();
    let finale_shader = shader
        .replace("let t = frame.time;", "let t = 0.0;")
        .replace("fireworks(p, t)", "fireworks(p, frame.time)")
        .replace("p.y - t * 70.0", "p.y - frame.time * 70.0")
        .replace("+ t * 70.0;", "+ frame.time * 70.0;");
    let finale_config = serde_json::to_string(&graphics::compile(&finale_shader).unwrap()).unwrap();
    let dynamic_doc = parse_rune(
        r#"
@Logic/dynamic
state:
    balls = []
action add():
    balls.push({"x":300,"y":180,"active":1})
action clear():
    balls = []
"#,
    )
    .unwrap();
    let dynamic_logic = native_logic::compile_metadata(&dynamic_doc, "dynamic").unwrap();
    let dynamic_bindings = native_bindings::compile(
        &dynamic_logic,
        &buffers,
        &[
            "extra_balls[].position = [balls[].x, balls[].y, balls[].active, balls[].active]"
                .into(),
        ],
    )
    .unwrap();
    let keys = scene
        .keys
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let commands = scene
        .commands
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let workspace = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Cargo.toml",
            include_str!("../runtime/vectormetal-graphics/Cargo.toml"),
        ),
        (
            "Cargo.lock",
            include_str!("../runtime/vectormetal-graphics/Cargo.lock"),
        ),
        (
            "config.rs",
            include_str!("../runtime/vectormetal-graphics/config.rs"),
        ),
        (
            "upload.rs",
            include_str!("../runtime/vectormetal-graphics/upload.rs"),
        ),
        ("lifecycle.rs", include_str!("../runtime/guppie/native.rs")),
        ("host.rs", include_str!("../runtime/guppie/host.rs")),
        ("gpu_ui.rs", include_str!("../runtime/guppie/gpu_ui.rs")),
        (
            "graphics.rs",
            include_str!("../runtime/vectormetal-graphics/main.rs"),
        ),
        ("app.json", "{}"),
    ] {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let program = format!(
        r#"
    #[cfg(test)]
    #[path = "lifecycle.rs"] mod lifecycle;
    #[cfg(test)]
    #[path = "host.rs"] mod host;
    #[cfg(test)]
    #[path = "gpu_ui.rs"] mod gpu_ui;
    #[cfg(test)]
    #[path = "graphics.rs"] mod graphics;
    #[cfg(test)]
    mod pong_gpu_integration {{
        use super::*;
        {logic}
        {adapter}
        {bindings}
        {ui}
        mod dynamic_binding {{
            use super::*;
            {dynamic_logic}
            {dynamic_bindings}
        }}
        #[test]
        fn compiled_scene_uploads() -> Result<()> {{
            let mut engine = host::Host::start(State::default(), 60, [{keys}].into_iter().collect(), [{commands}].into_iter().collect()).unwrap();
            let title_display = engine.display();
            assert_eq!(title_display[17].1, "SELECTED");
            engine.key_down::<anyhow::Error>("Enter", false).unwrap();
            engine.key_down::<anyhow::Error>("KeyS", false).unwrap();
            let config: Config = serde_json::from_str({graphics_config:?})?;
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let (gpu, format) = pollster::block_on(Gpu::new(&instance, None, config))?;
            let overlay = pollster::block_on(gpu_ui::Renderer::new(&gpu.device, format))?;
            let glyphs: [[u8; 8]; 128] = {glyphs:?};
            let display = engine.display();
            let styles = State::ui_styles();
            let letterboxed = gpu_ui::layout(&display, &styles, [1280, 720], [640, 480])?;
            assert_eq!(letterboxed[0].position, [265.0, 77.0]);
            assert!(gpu_ui::layout(&display, &styles, [0, 720], [640, 480]).is_err());
            assert!(gpu_ui::layout(&display, &styles[..1], [1280, 720], [640, 480]).is_err());
            let enlarged = gpu_ui::layout(&display, &styles, [1, 1], [100, 100])?;
            let invalid_target = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                label: None, size: wgpu::Extent3d {{ width: 1, height: 1, depth_or_array_layers: 1 }},
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
            }});
            let invalid_view = invalid_target.create_view(&Default::default());
            overlay.render(&gpu.device, &gpu.queue, &invalid_view, [1, 1], &enlarged[..1], &glyphs)?;
            for item in [
                gpu_ui::Text {{ value: "non-ASCII: \u{{00e9}}", position: [0.0, 0.0], scale: 1.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [f32::NAN, 0.0], scale: 1.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [0.0, 0.0], scale: 0.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [0.0, 0.0], scale: 1.0, color: [2.0; 4] }},
            ] {{
                assert!(overlay.render(&gpu.device, &gpu.queue, &invalid_view, [1, 1], &[item], &glyphs).is_err());
            }}
            let capture_delta = |gpu: &Gpu, show_ui: u8, time: f32, delta: f32| -> Result<Vec<u8>> {{
                let width = 320;
                let height = 180;
                let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                    label: None, size: wgpu::Extent3d {{ width, height, depth_or_array_layers: 1 }},
                    mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                    format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
                }});
                gpu.render(&texture.create_view(&Default::default()), Frame {{
                    resolution: [width as f32, height as f32], time, delta,
                    pointer: [0.0, 0.0], pressed: 0, index: 0, scroll: 0.0, scroll_velocity: 0.0,
                }});
                if show_ui > 0 {{
                    let shown = if show_ui >= 2 {{ &title_display }} else {{ &display }};
                    let items = gpu_ui::layout(shown, &styles, [1280, 720], [width, height])?;
                    let panels = if show_ui == 3 {{ gpu_ui::layout_panels(shown, &State::ui_panels(), [1280, 720], [width, height])? }} else {{ Vec::new() }};
                    overlay.render_with_panels(&gpu.device, &gpu.queue, &texture.create_view(&Default::default()), [width, height], &panels, &items, &glyphs)?;
                }}
                let pitch = (width * 4 + 255) / 256 * 256;
                let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                    label: None, size: u64::from(pitch * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
                }});
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {{
                    buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {{ offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(height) }},
                }}, wgpu::Extent3d {{ width, height, depth_or_array_layers: 1 }});
                gpu.queue.submit([encoder.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ let _ = tx.send(result); }});
                gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
                rx.recv()??;
                Ok(buffer.slice(..).get_mapped_range().to_vec())
            }};
            let capture = |gpu: &Gpu, show_ui: u8, time: f32| capture_delta(gpu, show_ui, time, 0.0);
            engine.frame(std::time::Duration::ZERO, |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let before = capture(&gpu, 0, 0.0)?;
            let fps_30 = capture_delta(&gpu, 0, 0.0, 1.0 / 30.0)?;
            let fps_60 = capture_delta(&gpu, 0, 0.0, 1.0 / 60.0)?;
            let fps_low = capture_delta(&gpu, 0, 0.0, 0.1)?;
            let fps_region = |image: &[u8]| (11..19).flat_map(|y| (270..300).flat_map(move |x| {{
                let offset = (y * 320 + x) * 4;
                image[offset..offset + 3].iter().copied()
            }})).collect::<Vec<_>>();
            assert_ne!(fps_region(&before), fps_region(&fps_30), "FPS must show a value once timing is available");
            assert_ne!(fps_region(&fps_30), fps_region(&fps_60), "FPS must respond to render time");
            assert_ne!(fps_region(&fps_low), fps_region(&fps_30), "clamped slow frames must have a distinct indicator");
            let with_ui = capture(&gpu, 1, 0.0)?;
            assert!(before.iter().zip(with_ui.iter()).filter(|(a, b)| a != b).count() > 200, "UI overlay did not change the rendered image");
            let title_text = capture(&gpu, 2, 0.0)?;
            let title_with_panels = capture(&gpu, 3, 0.0)?;
            assert!(title_text.iter().zip(title_with_panels.iter()).filter(|(a, b)| a != b).count() > 10000, "menu panels must visibly alter the rendered image");
            let title_items = gpu_ui::layout(&title_display, &styles, [1280, 720], [320, 180])?;
            let panels = gpu_ui::layout_panels(&title_display, &State::ui_panels(), [1280, 720], [320, 180])?;
            assert_eq!(panels.len(), 8);
            assert_eq!(panels[0].rect, [52.5, 23.5, 215.0, 123.75]);
            assert!(gpu_ui::layout_panels(&display, &State::ui_panels(), [1280, 720], [320, 180])?.is_empty());
            assert!(gpu_ui::layout_panels(&title_display, &[("missing", [0.0, 0.0, 1.0, 1.0], [1.0; 4])], [1280, 720], [320, 180]).is_err());
            assert!(gpu_ui::layout_panels(&title_display, &[("title", [0.0, 0.0, 0.0, 1.0], [1.0; 4])], [1280, 720], [320, 180]).is_err());
            let letterbox_panels = gpu_ui::layout_panels(&title_display, &State::ui_panels(), [1280, 720], [640, 480])?;
            assert_eq!(letterbox_panels[0].rect, [105.0, 107.0, 430.0, 247.5]);
            for (index, item) in title_items.iter().enumerate() {{
                if item.value.is_empty() {{ continue; }}
                let lines = item.value.lines().collect::<Vec<_>>();
                let width = lines.iter().map(|line| line.len()).max().unwrap_or(0) as f32 * item.scale * 8.0;
                let height = (lines.len().saturating_sub(1) as f32 * 10.0 + 8.0) * item.scale;
                assert!(item.position[0] + width <= 320.0 && item.position[1] + height <= 180.0, "title item {{index}} outside viewport");
                for (other_index, other) in title_items.iter().enumerate().skip(index + 1) {{
                    if other.value.is_empty() {{ continue; }}
                    let other_lines = other.value.lines().collect::<Vec<_>>();
                    let other_width = other_lines.iter().map(|line| line.len()).max().unwrap_or(0) as f32 * other.scale * 8.0;
                    let other_height = (other_lines.len().saturating_sub(1) as f32 * 10.0 + 8.0) * other.scale;
                    assert!(item.position[0] + width <= other.position[0] || other.position[0] + other_width <= item.position[0] || item.position[1] + height <= other.position[1] || other.position[1] + other_height <= item.position[1], "title text {{index}} overlaps {{other_index}}");
                }}
            }}
            overlay.render_with_panels(&gpu.device, &gpu.queue, &invalid_view, [1, 1], &panels, &title_items, &glyphs)?;
            let animated = capture(&gpu, 0, 4.0)?;
            assert!(before.iter().zip(animated.iter()).filter(|(a, b)| a != b).count() > 200, "background should animate independently of the ball");
            engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let after = capture(&gpu, 0, 0.0)?;
            assert!(before.iter().zip(after.iter()).filter(|(a, b)| a != b).count() > 100, "paddle movement did not change the rendered image");
            let write_floats = |offset, values: &[f32]| -> Result<()> {{
                let bytes = values.iter().flat_map(|value| value.to_ne_bytes()).collect::<Vec<_>>();
                gpu.upload_storage("court", offset, &bytes)
            }};
            let config: Config = serde_json::from_str({finale_config:?})?;
            let (finale_gpu, _) = pollster::block_on(Gpu::new(&instance, None, config))?;
            let mut outcome = State::default();
            outcome.a_initialize();
            outcome.a_start();
            outcome.f_left_score = outcome.f_match_points;
            outcome.a_point();
            assert_eq!(outcome.f_result_mode, 1.0);
            assert_eq!(outcome.f_result_label, "VICTORY!");
            let victory_display = host::Display::display(&outcome);
            assert_eq!(gpu_ui::layout_panels(&victory_display, &State::ui_panels(), [1280, 720], [320, 180])?.len(), 1);
            host::Snapshot::upload(&outcome, |name, offset, bytes| finale_gpu.upload_storage(name, offset, bytes))?;
            let victory = capture(&finale_gpu, 0, 0.0)?;
            let fireworks = capture(&finale_gpu, 0, 0.8)?;
            assert!(victory.iter().zip(fireworks.iter()).filter(|(a, b)| a != b).count() > 200, "victory fireworks must animate independently of the background");
            outcome.a_reset();
            outcome.a_start();
            outcome.f_right_score = outcome.f_match_points;
            outcome.a_point();
            assert_eq!(outcome.f_result_mode, -1.0);
            assert_eq!(outcome.f_result_label, "DEFEAT");
            let defeat_display = host::Display::display(&outcome);
            assert_eq!(gpu_ui::layout_panels(&defeat_display, &State::ui_panels(), [1280, 720], [320, 180])?.len(), 1);
            host::Snapshot::upload(&outcome, |name, offset, bytes| finale_gpu.upload_storage(name, offset, bytes))?;
            let defeat = capture(&finale_gpu, 0, 0.0)?;
            let rain = capture(&finale_gpu, 0, 0.8)?;
            assert!(defeat.iter().zip(rain.iter()).filter(|(a, b)| a != b).count() > 200, "defeat rain must animate independently of the background");
            assert!(victory.iter().zip(defeat.iter()).filter(|(a, b)| a != b).count() > 10000, "win and loss must look distinct");
            outcome.a_reset();
            assert_eq!(outcome.f_result_mode, 0.0);
            write_floats(0, &[289.25, 281.25, 550.0, 280.0])?;
            write_floats(16, &[530.0, 280.0, 510.0, 280.0])?;
            write_floats(32, &[490.0, 280.0, 550.0, 280.0])?;
            write_floats(48, &[0.0])?;
            let streak = capture(&gpu, 0, 0.0)?;
            write_floats(16, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(32, &[550.0, 280.0, 550.0, 280.0])?;
            let no_streak = capture(&gpu, 0, 0.0)?;
            let pixel = ((90 * 320 + 160) * 4) as usize;
            assert!(streak[pixel + 2] > no_streak[pixel + 2] + 8, "recorded trail must brighten pixels behind the ball");
            let mut dynamic = dynamic_binding::State::default();
            dynamic.a_add();
            host::Snapshot::upload(&dynamic, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let multiball = capture(&gpu, 0, 0.0)?;
            assert!(multiball.iter().zip(no_streak.iter()).filter(|(a, b)| a != b).count() > 100, "extra ball must be visible");
            dynamic.a_clear();
            host::Snapshot::upload(&dynamic, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            assert_eq!(capture(&gpu, 0, 0.0)?, no_streak, "cleared ball must disappear");
            let mut pong = State::default();
            pong.a_initialize();
            pong.a_start();
            pong.f_serve_ticks = 0.0;
            pong.f_spread_active = 1.0;
            pong.f_ball_x = 66.0;
            pong.f_ball_y = pong.f_left_y;
            pong.f_ball_vx = -6.5;
            pong.f_ball_vy = 0.0;
            pong.a_tick(&std::collections::BTreeMap::new());
            assert_eq!(pong.f_balls.len(), 2);
            host::Snapshot::upload(&pong, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let pong_multiball = capture(&gpu, 0, 0.0)?;
            pong.a_clear_balls();
            host::Snapshot::upload(&pong, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let pong_cleared = capture(&gpu, 0, 0.0)?;
            assert!(pong_multiball.iter().zip(pong_cleared.iter()).any(|(a, b)| a != b), "Pong-created balls must render and clear");
            write_floats(0, &[289.25, 281.25, 550.0, 280.0])?;
            write_floats(16, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(32, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(48, &[0.7])?;
            let impact = capture(&gpu, 0, 0.0)?;
            assert!(impact.iter().zip(no_streak.iter()).filter(|(a, b)| a != b).count() > 100, "impact must illuminate the arena");
            let write_powerups = |gpu: &Gpu, offset, values: &[f32]| -> Result<()> {{
                let bytes = values.iter().flat_map(|value| value.to_ne_bytes()).collect::<Vec<_>>();
                gpu.upload_storage("powerups", offset, &bytes)
            }};
            write_powerups(&gpu, 0, &[500.0, 190.0, 1.0, 20.0])?;
            write_floats(96, &[0.0, 500.0, 190.0, 0.0])?;
            let pickup = capture(&gpu, 0, 0.0)?;
            assert!(pickup.iter().zip(impact.iter()).filter(|(a, b)| a != b).count() > 100, "pickup must be visible");
            let icon_region = |image: &[u8]| (56..66).flat_map(|y| (155..165).flat_map(move |x| {{
                let offset = (y * 320 + x) * 4;
                image[offset..offset + 3].iter().copied()
            }})).collect::<Vec<_>>();
            let config: Config = serde_json::from_str({icon_config:?})?;
            let (icon_gpu, _) = pollster::block_on(Gpu::new(&instance, None, config))?;
            let mut icons = Vec::new();
            for kind in 1..=7 {{
                write_powerups(&icon_gpu, 0, &[500.0, 190.0, kind as f32, 20.0])?;
                let image = capture(&icon_gpu, 0, 0.0)?;
                let icon = icon_region(&image);
                for previous in &icons {{
                    assert_ne!(&icon, previous, "each pickup must have a distinct symbol, independently of color");
                }}
                let rotated = capture(&icon_gpu, 0, 0.7)?;
                assert_ne!(icon, icon_region(&rotated), "pickup symbol must rotate independently of the background");
                icons.push(icon);
            }}
            write_powerups(&gpu, 16, &[250.0, 300.0, 3.0, 20.0])?;
            write_powerups(&gpu, 32, &[750.0, 300.0, 7.0, 20.0])?;
            let three_pickups = capture(&gpu, 0, 0.0)?;
            write_powerups(&gpu, 16, &[0.0; 4])?;
            let without_second = capture(&gpu, 0, 0.0)?;
            assert!(three_pickups.iter().zip(without_second.iter()).filter(|(a, b)| a != b).count() > 100, "second pickup must render");
            write_powerups(&gpu, 32, &[0.0; 4])?;
            let one_pickup = capture(&gpu, 0, 0.0)?;
            assert!(without_second.iter().zip(one_pickup.iter()).filter(|(a, b)| a != b).count() > 100, "third pickup must render");
            let mut pickup_state = State::default();
            pickup_state.a_initialize();
            pickup_state.a_start();
            pickup_state.f_pickups.0.f_x = 500.0;
            pickup_state.f_pickups.0.f_y = 190.0;
            pickup_state.f_pickups.0.f_kind = 1.0;
            pickup_state.f_pickups.0.f_age = 20.0;
            pickup_state.f_pickups.1.f_x = 250.0;
            pickup_state.f_pickups.1.f_y = 300.0;
            pickup_state.f_pickups.1.f_kind = 3.0;
            pickup_state.f_pickups.1.f_age = 20.0;
            pickup_state.f_pickups.2.f_x = 750.0;
            pickup_state.f_pickups.2.f_y = 300.0;
            pickup_state.f_pickups.2.f_kind = 7.0;
            pickup_state.f_pickups.2.f_age = 20.0;
            host::Snapshot::upload(&pickup_state, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let bound_pickups = capture(&gpu, 0, 0.0)?;
            pickup_state.f_pickups.1.f_kind = 0.0;
            host::Snapshot::upload(&pickup_state, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let bound_without_second = capture(&gpu, 0, 0.0)?;
            assert!(bound_pickups.iter().zip(bound_without_second.iter()).filter(|(a, b)| a != b).count() > 100, "cleared second pickup must disappear through the game binding");
            pickup_state.f_pickups.2.f_kind = 0.0;
            host::Snapshot::upload(&pickup_state, |name, offset, bytes| gpu.upload_storage(name, offset, bytes))?;
            let bound_without_third = capture(&gpu, 0, 0.0)?;
            assert!(bound_without_second.iter().zip(bound_without_third.iter()).filter(|(a, b)| a != b).count() > 100, "cleared third pickup must disappear through the game binding");
            let config: Config = serde_json::from_str({diamond_config:?})?;
            let (diamond_gpu, _) = pollster::block_on(Gpu::new(&instance, None, config))?;
            write_powerups(&diamond_gpu, 0, &[500.0, 190.0, 1.0, 20.0])?;
            let diamond_before = capture(&diamond_gpu, 0, 0.0)?;
            let diamond_after = capture(&diamond_gpu, 0, 0.7)?;
            assert_ne!(diamond_before, diamond_after, "diamond must rotate independently of icon and background");
            write_powerups(&gpu, 0, &[0.0; 4])?;
            write_floats(0, &[289.25, 281.25, 550.0, 280.0])?;
            write_floats(16, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(32, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(48, &[0.7])?;
            write_floats(64, &[500.0, 190.0, 0.0, 3.0])?;
            write_floats(96, &[20.0, 500.0, 190.0, 0.7])?;
            let burst = capture(&gpu, 0, 0.0)?;
            assert!(burst.iter().zip(impact.iter()).filter(|(a, b)| a != b).count() > 100, "collection burst must be visible after pickup disappears");
            write_floats(112, &[1.0, 90.0, 90.0, 0.8])?;
            let frozen = capture(&gpu, 0, 0.0)?;
            assert!(frozen.iter().zip(burst.iter()).filter(|(a, b)| a != b).count() > 100, "freeze and goal effects must change the arena");
            write_floats(112, &[0.0, 0.0, 0.0, 0.0])?;
            let normal = capture(&gpu, 0, 0.0)?;
            write_floats(128, &[2.0, 2.0, 0.0, 0.0])?;
            let burning = capture(&gpu, 0, 0.0)?;
            assert!(burning.iter().zip(normal.iter()).filter(|(a, b)| a != b).count() > 100, "burn must visibly affect both paddles");
            write_floats(128, &[0.0, 0.0, 300.0, 300.0])?;
            let vines = capture(&gpu, 0, 0.0)?;
            assert!(vines.iter().zip(normal.iter()).filter(|(a, b)| a != b).count() > 100, "vines must visibly affect both paddles");
            write_floats(128, &[-1.0, -1.0, 0.0, 0.0])?;
            let broken = capture(&gpu, 0, 0.0)?;
            assert!(broken.iter().zip(normal.iter()).filter(|(a, b)| a != b).count() > 100, "broken paddles must disappear");
            write_floats(80, &[100.0, 60.0, 480.0, 1.0])?;
            let powered = capture(&gpu, 0, 0.0)?;
            assert!(powered.iter().zip(pickup.iter()).filter(|(a, b)| a != b).count() > 100, "title and powered effects must change the arena");
            engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                label: None, size: 16, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            }});
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&gpu.storage[0], 0, &readback, 0, 16);
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ let _ = tx.send(result); }});
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            let mapped = readback.slice(..).get_mapped_range();
            let values = mapped.chunks_exact(4).map(|part| f32::from_ne_bytes(part.try_into().unwrap())).collect::<Vec<_>>();
            assert_eq!(values, [289.25, 281.25, 500.0, 281.25]);
            Ok(())
        }}
    }}
    "#,
        logic = logic.source,
        adapter = scene.source,
        dynamic_logic = dynamic_logic.source
    );
    fs::write(
        workspace.path().join("main.rs"),
        format!(
            "{}\n{program}",
            include_str!("../runtime/vectormetal-graphics/main.rs")
        ),
    )
    .unwrap();
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/vectormetal-graphics");
    fs::create_dir_all(&cache).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))
        .unwrap();
    lock.lock().unwrap();
    let rustc = std::process::Command::new("rustc")
        .arg("-vV")
        .output()
        .unwrap();
    assert!(rustc.status.success());
    let version = String::from_utf8(rustc.stdout).unwrap();
    let triple = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap();
    let output = std::process::Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--target",
            triple,
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("compiled_scene_uploads")
        .env("CARGO_TARGET_DIR", cache)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
