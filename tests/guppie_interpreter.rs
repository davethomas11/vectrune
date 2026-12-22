use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_logic},
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[test]
fn neon_circuit_preview_starts_and_advances_to_gameplay() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/neon_circuit/neon_circuit.rune",
    )).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "neon_circuit").unwrap();
    assert_eq!(preview.state()["alive"], false);
    let scene = doc.sections.iter().find(|section| section.path == ["Scene", "neon_circuit_guppie"]).unwrap();
    let plan = rune_runtime::apps::guppie::native_3d::compile(&doc, scene, &logic, [960., 540.]).unwrap().plan;
    preview.invoke("initialize", &[]).expect("initialize title");
    assert_eq!(preview.state()["status"], "title");
    plan.encode(preview.state()).expect("title snapshot");
    preview.invoke("advance", &[]).expect("stage select");
    assert_eq!(preview.state()["status"], "select");
    plan.encode(preview.state()).expect("selection snapshot");
    preview.invoke("advance", &[]).expect("start stage");
    assert_eq!(preview.state()["status"], "playing");
    for frame in 0..5 {
        preview.tick(&BTreeMap::new()).unwrap_or_else(|error| panic!("frame {frame}: {error:#}"));
        plan.encode(preview.state()).unwrap_or_else(|error| panic!("snapshot {frame}: {error:#}"));
    }
}

#[test]
fn inferred_scalar_defaults_match_native_until_assigned() {
    let doc = parse_rune(r#"
@Logic/game
state:
    observed = false
    amount = 0
    text = ""
action assign():
    flag = true
    score_value = 5
    title = "READY"
action inspect():
    observed = flag
    amount = score_value
    text = title
"#).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(logic.implicit_scalar_defaults["flag"], false);
    assert_eq!(logic.implicit_scalar_defaults["score_value"], 0);
    assert_eq!(logic.implicit_scalar_defaults["title"], "");
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["observed"], false);
    assert_eq!(preview.state()["amount"], 0);
    assert_eq!(preview.state()["text"], "");
    preview.invoke("assign", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["observed"], true);
    assert_eq!(preview.state()["amount"], 5);
    assert_eq!(preview.state()["text"], "READY");
    let source = format!(r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_inspect();
    assert!(!game.f_observed);
    assert_eq!(game.f_amount, 0.0);
    assert_eq!(game.f_text, "");
    game.a_assign();
    game.a_inspect();
    assert!(game.f_observed);
    assert_eq!(game.f_amount, 5.0);
    assert_eq!(game.f_text, "READY");
}}
"#, logic.source);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("implicit-defaults.rs");
    let binary = dir.path().join("implicit-defaults");
    fs::write(&file, source).unwrap();
    let output = Command::new("rustc").args(["--edition=2021", "-Awarnings"])
        .arg(&file).arg("-o").arg(&binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn initially_empty_nested_record_arrays_preserve_shapes_and_lengths() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"title":"ready","rows":[]}
    count = 0
    health = 8
action show():
    hud = {"title":"active","rows":[{"label":"HP","value":health,"cap":limit,"icon":"full"},{"label":"energy","value":2,"cap":10}]}
action single():
    hud.rows = [{"label":"one","value":1,"cap":3}]
action select():
    hud.rows = health > 0 ? [{"label":"selected","value":2,"cap":4}] : []
action clear():
    hud = {"title":"ready","rows":[]}
action inspect():
    count = hud.rows.length
action fail():
    hud = {"title":"bad","rows":[{"label":["bad"][9],"value":1,"cap":1}]}
action seed():
    limit = 10
action advance():
    limit = limit + 1
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(
        compiled.structured["hud"],
        serde_json::json!({"title":"ready","rows":[]})
    );
    preview.invoke("show", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["rows"][0]["icon"], "full");
    assert!(preview.state()["hud"]["rows"][0].get("cap").is_none());
    assert!(preview.state()["hud"]["rows"][1].get("icon").is_none());
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("seed", &[]).unwrap();
    preview.invoke("show", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["rows"][0]["cap"], 10);
    preview.invoke("single", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    preview.invoke("select", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["rows"][0]["label"], "selected");
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "active");
    assert_eq!(preview.state()["hud"]["rows"].as_array().unwrap().len(), 1);
    let (mut cleared, _) = Interpreter::new(&doc, "game").unwrap();
    cleared.invoke("show", &[]).unwrap();
    cleared.invoke("clear", &[]).unwrap();
    assert_eq!(cleared.state()["hud"]["rows"], serde_json::json!([]));
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_show();
    assert_eq!(game.f_hud.f_rows.len(), 2);
    assert_eq!(game.f_hud.f_rows[0].f_cap, None);
    assert_eq!(game.f_hud.f_rows[0].f_icon.as_deref(), Some("full"));
    assert!(game.f_hud.f_rows[1].f_icon.is_none());
    game.a_inspect(); assert_eq!(game.f_count, 2.0);
    game.a_seed(); game.a_show(); assert_eq!(game.f_hud.f_rows[0].f_cap, Some(10.0));
    game.a_single(); game.a_inspect(); assert_eq!(game.f_count, 1.0);
    game.a_select(); assert_eq!(game.f_hud.f_rows[0].f_label, "selected");
    game.a_fail(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_title, "active"); assert_eq!(game.f_hud.f_rows.len(), 1);
    game.f_collection_error = None; game.a_clear(); assert!(game.f_hud.f_rows.is_empty());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("initial_empty_record_array.rs");
    let binary = dir.path().join("initial_empty_record_array");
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
fn initially_empty_nested_record_arrays_reject_unsafe_operations() {
    for action in [
        r#"hud.rows = [{"label":1}]"#,
        r#"hud.rows = [{"label":"x","icon":null}]"#,
        r#"hud.rows = [{"label":"x","inner":{"x":1}}]"#,
        r#"hud.rows.push({"label":"x"})"#,
        r#"result = hud.rows[0].label"#,
        r#"local alias = hud.rows"#,
        r#"hud.rows[0].label = "x""#,
        "local items = [{\"label\":\"x\"}]\n    hud.rows = items",
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"rows":[]}}
    result = ""
action show():
    hud = {{"rows":[{{"label":"one","icon":"full"}},{{"label":"two"}}]}}
action invalid():
    {action}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn initially_empty_nested_record_array_capacity_is_bounded() {
    let make_doc = |count: usize| {
        let items = std::iter::repeat(r#"{"label":"x"}"#)
            .take(count)
            .collect::<Vec<_>>()
            .join(",");
        parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"rows":[]}}
action show():
    hud = {{"rows":[{items}]}}
"#
        ))
        .unwrap()
    };
    assert!(native_logic::compile_metadata(&make_doc(1024), "game").is_ok());
    let error = native_logic::compile_metadata(&make_doc(1025), "game")
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("capacity 1024"), "{error:#}");
}

#[test]
fn newly_added_scalar_fields_preserve_presence_and_replacement() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
    enabled = true
    absent = false
    result = ""
action show():
    hud = {"title":"active","crosshair":enabled,"label":"aim","level":4}
action inspect():
    absent = hud.crosshair == null
    if hud.label == "aim":
        result = "shown"
action update():
    hud.crosshair = false
    hud.label = "changed"
    hud.level = 8
action clear():
    hud = {"title":"ready"}
action fail():
    hud = {"title":"bad","crosshair":true,"label":["x"][9],"level":5}
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(
        compiled.structured["hud"],
        serde_json::json!({"title":"ready"})
    );
    assert!(preview.state()["hud"].get("crosshair").is_none());
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("show", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["result"], "shown");
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["crosshair"], false);
    assert_eq!(preview.state()["hud"]["label"], "changed");
    assert_eq!(preview.state()["hud"]["level"], 8);
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "active");
    let (mut cleared, _) = Interpreter::new(&doc, "game").unwrap();
    cleared.invoke("show", &[]).unwrap();
    cleared.invoke("clear", &[]).unwrap();
    assert!(cleared.state()["hud"].get("crosshair").is_none());
    cleared.invoke("update", &[]).unwrap();
    assert_eq!(cleared.state()["hud"]["crosshair"], false);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_hud.f_crosshair.is_none());
    game.a_inspect(); assert!(game.f_absent);
    game.a_show(); game.a_inspect(); assert!(!game.f_absent); assert_eq!(game.f_result, "shown");
    game.a_update();
    assert_eq!(game.f_hud.f_crosshair, Some(false));
    assert_eq!(game.f_hud.f_label.as_deref(), Some("changed"));
    assert_eq!(game.f_hud.f_level, Some(8.0));
    game.a_fail(); assert!(game.f_collection_error.is_some()); assert_eq!(game.f_hud.f_title, "active");
    game.f_collection_error = None; game.a_clear(); assert!(game.f_hud.f_crosshair.is_none());
    game.a_update(); assert_eq!(game.f_hud.f_crosshair, Some(false));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("added_scalars.rs");
    let binary = dir.path().join("added_scalars");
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
fn newly_added_scalars_infer_from_branch_and_loop_locals() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
    limit = 60
    absent = false
action show():
    if limit > 0:
        local remaining = max(0, limit - 30)
        hud = {"title":"active","countdown":remaining / 30}
action show_loop():
    for i in range(1, 2):
        local amount = i + 2
        hud = {"title":"loop","countdown":amount}
action clear():
    hud = {"title":"ready"}
action inspect():
    absent = hud.countdown == null
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.state()["hud"].get("countdown").is_none());
    preview.invoke("show", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["countdown"], 1.0);
    preview.invoke("show_loop", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["countdown"], 3.0);
    preview.invoke("clear", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert_eq!(game.f_hud.f_countdown, None);
    game.a_show();
    assert_eq!(game.f_hud.f_countdown, Some(1.0));
    game.a_show_loop();
    assert_eq!(game.f_hud.f_countdown, Some(3.0));
    game.a_clear(); game.a_inspect();
    assert!(game.f_absent);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("scoped_added_scalar.rs");
    let binary = dir.path().join("scoped_added_scalar");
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
fn newly_added_scalars_reject_conflicting_or_out_of_scope_locals() {
    for invalid in [
        "local value = \"wrong\"\n    hud = {\"title\":\"bad\",\"countdown\":value}",
        "if true:\n        local value = 2\n    hud = {\"title\":\"bad\",\"countdown\":value}",
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"title":"ready"}}
action show():
    local value = 1
    hud = {{"title":"active","countdown":value}}
action invalid():
    {invalid}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn newly_added_scalars_reject_null_incompatible_and_ambiguous_values() {
    for action in [
        r#"hud.crosshair = null"#,
        r#"hud = {"title":"x","crosshair":null}"#,
        r#"hud = {"title":"x","crosshair":1}"#,
        r#"hud.crosshair = hud.crosshair"#,
        r#"local value = hud.level + 1"#,
        r#"local value = hud.level > 0"#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"title":"ready"}}
action show():
    hud = {{"title":"x","crosshair":true,"level":1}}
action invalid():
    {action}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn newly_added_flat_record_fields_match_native_and_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready"}
    absent = false
    result = ""
action show():
    hud = {"title":"active","overlay":{"text":"paused","opacity":2,"visible":true}}
action clear():
    hud = {"title":"ready"}
action inspect():
    absent = hud.overlay == null
    if hud.overlay != null:
        if hud.overlay.text == "paused":
            result = "shown"
action mutate():
    hud.overlay.text = "changed"
action fail():
    hud = {"title":"new","overlay":{"text":["bad"][9],"opacity":2,"visible":true}}
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.state()["hud"].get("overlay").is_none());
    assert_eq!(
        compiled.structured["hud"],
        serde_json::json!({"title":"ready"})
    );
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("show", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["result"], "shown");
    preview.invoke("mutate", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["overlay"]["text"], "changed");
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "active");
    let (mut cleared, _) = Interpreter::new(&doc, "game").unwrap();
    cleared.invoke("show", &[]).unwrap();
    cleared.invoke("clear", &[]).unwrap();
    assert!(cleared.state()["hud"].get("overlay").is_none());
    assert!(cleared.invoke("mutate", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_inspect(); assert!(game.f_absent);
    game.a_show(); game.a_inspect(); assert_eq!(game.f_result, "shown");
    game.a_mutate(); assert_eq!(game.f_hud.f_overlay.as_ref().unwrap().f_text, "changed");
    game.a_fail(); assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 9"));
    assert_eq!(game.f_hud.f_title, "active");
    game.f_collection_error = None;
    game.a_clear(); assert!(game.f_hud.f_overlay.is_none());
    game.a_mutate(); assert!(game.f_collection_error.as_ref().unwrap().contains("hud.overlay is null"));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("optional_flat_record.rs");
    let binary = dir.path().join("optional_flat_record");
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
fn directly_added_record_preserves_absence_and_atomic_replacement() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    camera = {"x":2,"y":3}
    a_values = [1,2]
    index = 9
    absent = false
action create():
    camera.backdrop = {"x":camera.x,"y":camera.y}
action move():
    camera.backdrop.x = camera.backdrop.x + 1
action inspect():
    absent = camera.backdrop == null
action clear():
    camera = {"x":4,"y":5}
action fail():
    camera.backdrop = {"x":a_values[index],"y":1}
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("create", &[]).unwrap();
    preview.invoke("move", &[]).unwrap();
    assert_eq!(preview.state()["camera"]["backdrop"]["x"], 3);
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["camera"]["backdrop"]["x"], 3);
    let (mut cleared, _) = Interpreter::new(&doc, "game").unwrap();
    cleared.invoke("create", &[]).unwrap();
    cleared.invoke("clear", &[]).unwrap();
    assert!(cleared.state()["camera"].get("backdrop").is_none());
    assert!(cleared.invoke("move", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_inspect(); assert!(game.f_absent);
    game.a_create(); game.a_move();
    assert_eq!(game.f_camera.f_backdrop.as_ref().unwrap().f_x, 3.0);
    game.a_fail(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_camera.f_backdrop.as_ref().unwrap().f_x, 3.0);
    game.f_collection_error = None; game.a_clear();
    assert!(game.f_camera.f_backdrop.is_none());
    game.a_move(); assert!(game.f_collection_error.is_some());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("direct_added_record.rs");
    let binary = dir.path().join("direct_added_record");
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
fn added_record_fields_reject_null_and_inconsistent_shapes() {
    for action in [
        r#"hud.overlay = null"#,
        r#"hud = {"title":"x","overlay":null}"#,
        r#"hud = {"title":"x","overlay":{"text":"a","extra":{"nested":true}}}"#,
        r#"hud = {"title":"x","overlay":{"text":1}}"#,
        "local alias = hud.overlay",
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"title":"ready"}}
action show():
    hud = {{"title":"x","overlay":{{"text":"a"}}}}
action invalid():
    {action}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn added_records_merge_optional_scalars_and_variable_string_arrays() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"title":"ready"}
    absent = false
    count = 0
    label = ""
action short():
    hud = {"title":"short","overlay":{"lines":[],"offset":1}}
action long():
    hud = {"title":"long","overlay":{"lines":["first","second"],"offset":2,"scale":3,"label":"credits","visible":true}}
action inspect():
    absent = hud.overlay.scale == null
    count = len(hud.overlay.lines)
    if hud.overlay.label == "credits":
        label = "credits"
action update():
    hud.overlay.scale = 5
    hud.overlay.label = "updated"
    hud.overlay.visible = true
action replace_lines():
    hud.overlay.lines = ["new"]
action clear():
    hud = {"title":"ready"}
action fail():
    hud = {"title":"bad","overlay":{"lines":[["bad"][9]],"offset":2,"scale":2}}
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.state()["hud"].get("overlay").is_none());
    preview.invoke("short", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert_eq!(preview.state()["count"], 0);
    assert!(preview.state()["hud"]["overlay"].get("scale").is_none());
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["overlay"]["scale"], 5);
    assert_eq!(preview.state()["hud"]["overlay"]["visible"], true);
    preview.invoke("replace_lines", &[]).unwrap();
    assert_eq!(
        preview.state()["hud"]["overlay"]["lines"],
        serde_json::json!(["new"])
    );
    preview.invoke("long", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["label"], "credits");
    assert!(!preview.state()["absent"].as_bool().unwrap());
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "long");
    let (mut cleared, _) = Interpreter::new(&doc, "game").unwrap();
    cleared.invoke("long", &[]).unwrap();
    cleared.invoke("clear", &[]).unwrap();
    assert!(cleared.state()["hud"].get("overlay").is_none());
    assert!(cleared.invoke("update", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_short(); game.a_inspect();
    assert!(game.f_absent); assert_eq!(game.f_count, 0.0);
    game.a_update();
    assert_eq!(game.f_hud.f_overlay.as_ref().unwrap().f_scale, Some(5.0));
    game.a_replace_lines(); assert_eq!(game.f_hud.f_overlay.as_ref().unwrap().f_lines, vec!["new"]);
    game.a_long(); game.a_inspect();
    assert!(!game.f_absent); assert_eq!(game.f_count, 2.0); assert_eq!(game.f_label, "credits");
    game.a_fail(); assert!(game.f_collection_error.is_some()); assert_eq!(game.f_hud.f_title, "long");
    game.f_collection_error = None; game.a_clear(); assert!(game.f_hud.f_overlay.is_none());
    game.a_update(); assert!(game.f_collection_error.is_some());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("merged_optional_record.rs");
    let binary = dir.path().join("merged_optional_record");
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
fn added_record_variants_reject_unsafe_fields_and_array_access() {
    for action in [
        r#"hud.overlay.scale = null"#,
        r#"hud.overlay.scale = hud.overlay.scale"#,
        r#"hud = {"overlay":{"lines":[],"scale":null}}"#,
        r#"hud = {"overlay":{"lines":[1],"scale":1}}"#,
        r#"hud = {"overlay":{"scale":1}}"#,
        r#"result = hud.overlay.lines[0]"#,
        r#"hud.overlay.lines.push("x")"#,
        r#"local copy = hud.overlay.lines"#,
        r#"local value = hud.overlay.scale + 1"#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"title":"ready"}}
    result = ""
action short():
    hud = {{"overlay":{{"lines":[]}}}}
action long():
    hud = {{"overlay":{{"lines":["x"],"scale":1}}}}
action invalid():
    {action}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn omitted_record_scalar_fields_preserve_absence_and_replacement() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"heading":"ready","active":true,"count":3}
    absent = false
    result = ""
action omit():
    hud = {"active":false,"count":4}
    absent = hud.heading == null
action restore():
    hud = {"heading":"restored","active":true,"count":5}
    if hud.heading != null:
        result = "present"
action update():
    hud.heading = "updated"
action omit_all():
    hud = {}
action check_all():
    absent = hud.active == null && hud.count == null
action restore_all():
    hud.active = true
    hud.count = 8
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("omit", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.state()["hud"].get("heading").is_none());
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["heading"], "updated");
    preview.invoke("restore", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["heading"], "restored");
    assert_eq!(preview.state()["result"], "present");
    preview.invoke("omit_all", &[]).unwrap();
    preview.invoke("check_all", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("restore_all", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["count"], 8);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert_eq!(game.f_hud.f_heading.as_deref(), Some("ready"));
    game.a_omit(); assert!(game.f_absent); assert_eq!(game.f_hud.f_heading, None);
    game.a_update(); assert_eq!(game.f_hud.f_heading.as_deref(), Some("updated"));
    game.a_restore(); assert_eq!(game.f_hud.f_heading.as_deref(), Some("restored"));
    assert_eq!(game.f_result, "present");
    game.a_omit_all(); game.a_check_all(); assert!(game.f_absent);
    game.a_restore_all(); assert_eq!(game.f_hud.f_count, Some(8.0));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("omitted_record_scalar.rs");
    let binary = dir.path().join("omitted_record_scalar");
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
fn omitted_record_numbers_reject_ambiguous_arithmetic() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = {"value":1, "other":2}
    result = 0
action omit():
    record = {"other":2}
action calculate():
    result = record.value + 1
"#,
    )
    .unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(format!("{error:#}").contains("nullable"), "{error:#}");
}

#[test]
fn structured_record_replacement_evaluates_fields_in_source_order() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = {"a":"old", "z":"old"}
    nested = {"first":{"a":"old", "z":"old"}, "last":"old"}
    optional = null
action initialize():
    optional = {"a":"old", "z":"old"}
action replace():
    record = {"z":["bad"][9], "a":["bad"][8]}
action replace_optional():
    optional = {"z":["bad"][7], "a":["bad"][6]}
action replace_nested():
    record = {"a":"new", "z":["bad"][5]}
action replace_deep():
    nested = {"first":{"z":["bad"][4], "a":["bad"][3]}, "last":["bad"][2]}
"#,
    )
    .unwrap();
    for action in [
        "replace",
        "replace_optional",
        "replace_nested",
        "replace_deep",
    ] {
        let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
        preview.invoke("initialize", &[]).unwrap();
        assert!(preview.invoke(action, &[]).is_err());
        assert_eq!(preview.state()["record"]["a"], "old");
        assert_eq!(preview.state()["optional"]["a"], "old");
        assert_eq!(preview.state()["nested"]["first"]["a"], "old");
    }
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_replace();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 9"));
    assert_eq!(game.f_record.f_a, "old");
    game.f_collection_error = None;
    game.a_replace_optional();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 7"));
    assert_eq!(game.f_optional.as_ref().unwrap().f_a, "old");
    game.f_collection_error = None;
    game.a_replace_nested();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 5"));
    assert_eq!(game.f_record.f_a, "old");
    game.f_collection_error = None;
    game.a_replace_deep();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 4"));
    assert_eq!(game.f_nested.f_first.f_a, "old");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("record_field_order.rs");
    let binary = dir.path().join("record_field_order");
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
fn conditional_local_record_arrays_match_preview() {
    let doc = parse_rune(r#"
@Logic/game
state:
    ready = false
    clear = false
    result = ""
    count = 0
    chosen = 0
action run():
    local options = ready ? [{"action":"start", "priority":1}, {"action":"open", "priority":2}] : clear ? [] : [{"action":"open", "priority":2}]
    count = options.length
    if count > 0:
        result = options[0].action
        chosen = options[0].priority
action lazy():
    local options = ready ? [{"action":"safe"}] : [{"action":["bad"][9]}]
    result = options[0].action
action enable():
    ready = true
action empty():
    ready = false
    clear = true
action inner(flag):
    local options = flag ? [{"action":"inner"}] : [{"action":"unused"}]
    result = options[0].action
action scope():
    local options = ready ? [{"action":"outer"}] : [{"action":"fallback"}]
    call inner true
    result = result + ":" + options[0].action
action field_order():
    local options = ready ? [{"z":["bad"][9], "a":["bad"][8]}] : [{"z":"ok", "a":"ok"}]
    result = options[0].z
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["result"], "open");
    assert_eq!(preview.state()["chosen"], 2);
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["result"], "start");
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("lazy", &[]).unwrap();
    assert_eq!(preview.state()["result"], "safe");
    preview.invoke("scope", &[]).unwrap();
    assert_eq!(preview.state()["result"], "inner:outer");
    preview.invoke("empty", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    assert!(preview.invoke("lazy", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run(); assert_eq!(game.f_result, "open"); assert_eq!(game.f_chosen, 2.0);
    game.a_enable(); game.a_run(); assert_eq!(game.f_result, "start"); assert_eq!(game.f_count, 2.0);
    game.a_lazy(); assert_eq!(game.f_result, "safe"); assert!(game.f_collection_error.is_none());
    game.a_scope(); assert_eq!(game.f_result, "inner:outer");
    game.a_field_order(); assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 9"));
    game.f_collection_error = None;
    game.a_empty(); game.a_run(); assert_eq!(game.f_count, 0.0);
    game.a_lazy(); assert!(game.f_collection_error.is_some()); assert_eq!(game.f_result, "inner:outer");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("conditional_records.rs");
    let binary = dir.path().join("conditional_records");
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
fn conditional_local_record_array_branch_capacity_is_bounded() {
    let make_doc = |count: usize| {
        let items = std::iter::repeat(r#"{"action":"go"}"#)
            .take(count)
            .collect::<Vec<_>>()
            .join(",");
        parse_rune(&format!(
            r#"
@Logic/game
state:
    count = 0
action run():
    local items = true ? [{items}] : []
    count = items.length
"#
        ))
        .unwrap()
    };
    assert!(native_logic::compile_metadata(&make_doc(1024), "game").is_ok());
    let error = native_logic::compile_metadata(&make_doc(1025), "game")
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("capacity 1024"));
}

#[test]
fn conditional_local_record_arrays_reject_invalid_shapes_and_mutation() {
    for (expression, after) in [
        (r#"true ? [{"action":"go"}] : [{"other":"stop"}]"#, ""),
        (r#"true ? [{"action":"go"}] : [{"action":1}]"#, ""),
        (r#"true ? [{"action":"go"}] : ["stop"]"#, ""),
        (r#"true ? [{"action":"go"}] : [{"action":null}]"#, ""),
        (r#"true ? [{"action":"go"}] : [{"action":{"x":1}}]"#, ""),
        (r#"1 ? [{"action":"go"}] : []"#, ""),
        (
            r#"true ? [{"action":"go"}] : []"#,
            r#"items.push({"action":"other"})"#,
        ),
        (
            r#"true ? [{"action":"go"}] : []"#,
            r#"items[0].action = "other""#,
        ),
        (r#"true ? [{"action":"go"}] : []"#, r#"items = []"#),
        (
            r#"true ? [{"action":"go"}] : []"#,
            r#"local alias = items[0]"#,
        ),
        (
            r#"true ? [{"action":"go"}] : []"#,
            "for item in items:\n        item.action = \"other\"",
        ),
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    result = 0
action run():
    local items = {expression}
    {after}
    result = items.length
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}; {after}"
        );
    }
}

#[test]
fn local_string_array_indexing_matches_native_and_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    index = 1
    result = ""
    flag = false
action literal():
    local names = ["zero","one","two"]
    result = names[index] + ":" + names[0]
action conditional():
    local names = flag ? ["long","branch"] : ["short"]
    result = names[0]
action pushed():
    local names = []
    names.push("first")
    names.push("second")
    result = names[index]
action set_zero():
    index = 0
action set_last():
    index = 2
action set_large():
    index = 3
action set_negative():
    index = -1
action set_fraction():
    index = 0.5
action invalid():
    local names = ["zero","one","two"]
    result = names[index]
action empty():
    local names = flag ? ["one"] : []
    result = names[0]
action missing():
    local names = ["one"]
    result = names[unset_index]
action seed():
    unset_index = 0
action advance():
    unset_index = unset_index + 1
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("literal", &[]).unwrap();
    assert_eq!(preview.state()["result"], "one:zero");
    preview.invoke("conditional", &[]).unwrap();
    assert_eq!(preview.state()["result"], "short");
    preview.invoke("pushed", &[]).unwrap();
    assert_eq!(preview.state()["result"], "second");
    preview.invoke("set_last", &[]).unwrap();
    preview.invoke("invalid", &[]).unwrap();
    assert_eq!(preview.state()["result"], "two");
    for action in ["set_large", "set_negative", "set_fraction"] {
        let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
        invalid.invoke("literal", &[]).unwrap();
        invalid.invoke(action, &[]).unwrap();
        assert!(invalid.invoke("invalid", &[]).is_err(), "{action}");
        assert_eq!(invalid.state()["result"], "one:zero");
    }
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(invalid.invoke("empty", &[]).is_err());
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(invalid.invoke("missing", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_literal(); assert_eq!(game.f_result, "one:zero");
    game.a_conditional(); assert_eq!(game.f_result, "short");
    game.a_pushed(); assert_eq!(game.f_result, "second");
    game.a_set_last(); game.a_invalid(); assert_eq!(game.f_result, "two");
    for set in [State::a_set_large, State::a_set_negative, State::a_set_fraction] {{
        let mut game = State::default();
        game.a_literal(); set(&mut game); game.a_invalid();
        assert!(game.f_collection_error.is_some()); assert_eq!(game.f_result, "one:zero");
    }}
    let mut game = State::default(); game.a_empty(); assert!(game.f_collection_error.is_some());
    let mut game = State::default(); game.a_missing(); assert!(game.f_collection_error.is_some());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local_string_index.rs");
    let binary = dir.path().join("local_string_index");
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
fn local_string_array_index_rejects_non_numeric_and_mutation() {
    for statement in [
        r#"result = items["0"]"#,
        r#"items[0] = "changed""#,
        r#"local copy = items"#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    result = ""
action run():
    local items = ["one"]
    {statement}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn conditional_local_string_arrays_select_lazily_and_match_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    enabled = false
    alternate = false
    result = ""
    count = 0
action run():
    local choices = enabled ? ["enter", "select"] : alternate ? [] : ["select"]
    result = choices.join(" / ")
    count = choices.length
action lazy():
    local choices = enabled ? ["safe"] : [["unsafe"][9]]
    result = choices.join()
action turn_on():
    enabled = true
action turn_off():
    enabled = false
    alternate = true
action inner(value):
    local choices = value ? ["inner"] : ["other"]
    result = choices.join()
action scopes():
    local choices = enabled ? ["outer"] : ["fallback"]
    call inner true
    result = result + ":" + choices.join()
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["result"], "select");
    assert_eq!(preview.state()["count"], 1);
    preview.invoke("turn_on", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["result"], "enter / select");
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("lazy", &[]).unwrap();
    assert_eq!(preview.state()["result"], "safe");
    preview.invoke("scopes", &[]).unwrap();
    assert_eq!(preview.state()["result"], "inner:outer");
    preview.invoke("turn_off", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["result"], "");
    assert_eq!(preview.state()["count"], 0);
    assert!(preview.invoke("lazy", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run(); assert_eq!(game.f_result, "select"); assert_eq!(game.f_count, 1.0);
    game.a_turn_on(); game.a_run(); assert_eq!(game.f_result, "enter / select"); assert_eq!(game.f_count, 2.0);
    game.a_lazy(); assert_eq!(game.f_result, "safe"); assert!(game.f_collection_error.is_none());
    game.a_scopes(); assert_eq!(game.f_result, "inner:outer");
    game.a_turn_off(); game.a_run(); assert_eq!(game.f_result, ""); assert_eq!(game.f_count, 0.0);
    game.a_lazy(); assert!(game.f_collection_error.is_some()); assert_eq!(game.f_result, "");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("conditional_strings.rs");
    let binary = dir.path().join("conditional_strings");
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
fn conditional_local_string_arrays_reject_invalid_branches_and_mutation() {
    for (expression, after) in [
        (r#"true ? ["ok"] : [1]"#, ""),
        (r#"true ? ["ok"] : [{"a":1}]"#, ""),
        (r#"1 ? ["ok"] : []"#, ""),
        (r#"true ? ["ok"] : "wrong""#, ""),
        (r#"true ? ["ok"] : []"#, r#"items.push("bad")"#),
        (r#"true ? ["ok"] : []"#, r#"items = []"#),
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    result = ""
action run():
    local items = {expression}
    {after}
    result = items.join()
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}; {after}"
        );
    }
}

#[test]
fn local_string_collections_match_preview_for_push_slice_and_join() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    first = ""
    second = ""
    third = ""
    empty = ""
    count = 0
    separator = " / "
action run():
    local items = []
    for i in range(0, 3):
        if i == 0:
            items.push("one")
        else:
            items.push(i == 1 ? "two" : "three")
    first = items.slice(0, 2).join(separator)
    second = items.slice(-2.8).join()
    third = items.slice(0 / 0, 1 / 0).join("|")
    empty = items.slice(2, 1).join(",")
    count = items.length
action skipped():
    local items = []
    if false:
        items.push("ignored")
    first = items.join("/")
action local_scope(value):
    local items = []
    items.push(value)
    first = items.join()
action call_scope():
    local items = []
    items.push("outer")
    call local_scope "inner"
    second = items.join()
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    for (field, expected) in [
        ("first", "one / two"),
        ("second", "two,three"),
        ("third", "one|two|three"),
        ("empty", ""),
    ] {
        assert_eq!(preview.state()[field], expected, "{field}");
    }
    assert_eq!(preview.state()["count"], 3);
    preview.invoke("skipped", &[]).unwrap();
    assert_eq!(preview.state()["first"], "");
    preview.invoke("call_scope", &[]).unwrap();
    assert_eq!(preview.state()["first"], "inner");
    assert_eq!(preview.state()["second"], "outer");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_first, "one / two");
    assert_eq!(game.f_second, "two,three");
    assert_eq!(game.f_third, "one|two|three");
    assert_eq!(game.f_empty, "");
    assert_eq!(game.f_count, 3.0);
    game.a_skipped();
    assert_eq!(game.f_first, "");
    game.a_call_scope();
    assert_eq!(game.f_first, "inner");
    assert_eq!(game.f_second, "outer");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local_strings.rs");
    let binary = dir.path().join("local_strings");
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
fn local_string_collections_reject_unsupported_values_and_operations() {
    for statement in [
        "items.push(42)",
        r#"items.push("valid")\n    items.push(true)"#,
        r#"items.push("valid")\n    result = items.slice(0).join(1)"#,
        r#"items.push("valid")\n    result = items.slice("wrong").join(",")"#,
        r#"items.push("valid")\n    result = items.pop()"#,
    ] {
        let statement = statement.replace("\\n", "\n");
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    result = ""
action run():
    local items = []
    {statement}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn computed_sound_names_match_preview_and_native() {
    let doc = parse_rune(
        r#"
@Sound/beep
wave = sine
freq = 440
duration = 45ms
@Sound/boop
wave = square
freq = 330
duration = 45ms
@Logic/game
state:
    cue = "boop"
    count = 0
action run():
    local sound_name = "BEEP"
    sound.play sound_name
    sound.play(cue)
    sound.play (count == 0 ? "beep" : "boop")
    call play_cue "boop"
    sound.play "beep"
    count = 1
action play_cue(name):
    sound.play name
action bad():
    count = 2
    local sound_name = "missing"
    sound.play sound_name
    count = 3
action bad_call():
    count = 4
    call play_cue "missing"
    count = 5
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    let expected = [
        "sound.play\0beep",
        "sound.play\0boop",
        "sound.play\0beep",
        "sound.play\0boop",
        "sound.play\0beep",
    ];
    assert_eq!(preview.take_audio(), expected);
    assert_eq!(preview.state()["count"], 1);
    let error = preview.invoke("bad", &[]).unwrap_err();
    assert!(
        format!("{error:#}").contains("unknown sound asset missing"),
        "{error:#}"
    );
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(
        format!("{:#}", preview.invoke("bad_call", &[]).unwrap_err())
            .contains("unknown sound asset missing")
    );
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert_eq!(game.f_audio_events, {:?});
    assert_eq!(game.f_count, 1.0);
    game.a_bad();
    assert_eq!(game.f_collection_error.as_deref(), Some("unknown sound asset missing"));
    assert_eq!(game.f_count, 2.0);
    assert_eq!(game.f_audio_events.len(), 5);
    game.f_collection_error = None;
    game.a_bad_call();
    assert_eq!(game.f_collection_error.as_deref(), Some("unknown sound asset missing"));
    assert_eq!(game.f_count, 4.0);
}}
"#,
        compiled.source, expected
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sound.rs");
    let binary = dir.path().join("sound");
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
fn computed_sound_names_reject_invalid_types_and_arity() {
    for statement in [
        "sound.play 1",
        "sound.play null",
        r#"sound.play("beep", 1)"#,
        r#"sound.play()"#,
        r#"sound.play "missing""#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Sound/beep
wave = sine
freq = 440
duration = 45ms
@Logic/game
state:
    value = 0
action run():
    {statement}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn music_options_and_tempo_match_preview() {
    let doc = parse_rune(
        r#"
@Music/theme
tempo = 120
lead = "C4:4"
@Logic/game
state:
    track = "theme"
    fade = 0.45
    beat = 4
action run():
    music.play("theme")
    music.play("theme", beat)
    music.play(track, beat + 1, fade)
    music.tempo = 150
    music.play("theme", 1 / 0, 0 / 0)
    music.tempo = 1 / 0
    call cue 6, fade
    if false:
        music.play("theme", 3, fade)
        music.tempo = 200
action cue(start, amount):
    music.play("theme", start, amount)
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    let expected = [
        "music.play\0theme",
        "music.play\0theme\04\00",
        "music.play\0theme\05\00.45",
        "music.tempo\0150",
        "music.play\0theme\00\00",
        "music.play\0theme\06\00.45",
    ];
    assert_eq!(preview.take_audio(), expected);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert_eq!(game.f_audio_events, {:?});
}}
"#,
        compiled.source, expected
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("music.rs");
    let binary = dir.path().join("music");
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
fn music_options_reject_wrong_types_and_arity() {
    for statement in [
        r#"music.play("theme", "four")"#,
        r#"music.play("theme", 1, false)"#,
        r#"music.play("theme", 1, 2, 3)"#,
        r#"music.tempo = "fast""#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Music/theme
tempo = 120
lead = "C4:4"
@Logic/game
state:
    value = 0
action run():
    {statement}
"#
        ))
        .unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{statement}");
    }
}

#[test]
fn distance_matches_preview_for_records_and_numeric_coordinates() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["objects"]
@Logic/game
state:
    player = {"x":1,"y":2,"z":500}
    enemy = {"x":4,"y":6,"z":-500}
    objects = []
    first = 0
    numeric = 0
    collection = 0
    indexed = 0
    index = 0
    result = 0
    other = 0
action run():
    first = distance(player, enemy)
    numeric = distance(1 + 1, 2, 5, 6)
    objects.push({"x":4,"y":6,"model":"enemy"})
    for enemy in objects:
        collection = distance(enemy, player)
    indexed = distance(objects[index], player)
    local marker = {"x":4,"y":6}
    result = floor(distance(player, marker))
    other = distance(0, null, 0, 0)
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    for field in ["first", "numeric", "collection", "indexed", "result"] {
        assert_eq!(preview.state()[field], 5, "{field}");
    }
    assert_eq!(preview.state()["other"], 0);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_first, 5.0);
    assert_eq!(game.f_numeric, 5.0);
    assert_eq!(game.f_collection, 5.0);
    assert_eq!(game.f_indexed, 5.0);
    assert_eq!(game.f_result, 5.0);
    assert_eq!(game.f_other, 0.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("distance.rs");
    let binary = dir.path().join("distance");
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
fn distance_returns_zero_for_absent_implicit_model_points() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["objects"]
@Logic/game
state:
    player = {"x":1,"y":2}
    objects = []
    result = -1
action create():
    target = {"x":4,"y":6,"model":"enemy"}
    objects.push(target)
action read():
    result = distance(player, target)
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["result"], 0);
    preview.invoke("create", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["result"], 5);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_read();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_result, 0.0);
    game.a_create();
    game.a_read();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_result, 5.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("distance_model.rs");
    let binary = dir.path().join("distance_model");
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

    let indexed = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["objects"]
@Logic/game
state:
    objects = []
    result = 0
action create():
    target = {"x":4,"y":6,"model":"enemy"}
    objects.push(target)
action populate():
    objects.push({"x":4,"y":6,"model":"enemy"})
action read():
    result = distance(target, objects[0])
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&indexed, "game").unwrap();
    preview.invoke("populate", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["result"], 0);
    preview.invoke("create", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["result"], 0);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_populate();
    game.a_read();
    assert_eq!(game.f_result, 0.0);
    game.a_create();
    game.a_read();
    assert_eq!(game.f_result, 0.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("distance_indexed_model.rs");
    let binary = dir.path().join("distance_indexed_model");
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
fn distance_numeric_absence_and_index_errors_match_guppie_preview() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["objects"]
@Logic/game
state:
    player = {"x":0,"y":0}
    objects = []
    result = 5
    after = 0
action initialize():
    missing = 3
    objects.push({"x":3,"y":4,"model":"enemy"})
action update():
    missing = min(5, missing + 1)
action read():
    result = distance(missing, 0, 0, 0)
action invalid():
    result = distance(objects[3], player)
    after = 1
action skipped():
    if false:
        result = distance(objects[3], player)
    after = 2
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    let error = preview.invoke("read", &[]).unwrap_err();
    assert!(
        format!("{error:#}").contains("invalid interpreter state result"),
        "{error:#}"
    );
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["result"], 3);
    preview.invoke("skipped", &[]).unwrap();
    assert_eq!(preview.state()["after"], 2);
    let error = preview.invoke("invalid", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("index"), "{error:#}");

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_read();
    assert!(game.f_result.is_nan());
    game.a_initialize();
    game.a_read();
    assert_eq!(game.f_result, 3.0);
    game.a_skipped();
    assert_eq!(game.f_after, 2.0);
    game.a_invalid();
    assert!(game.f_collection_error.as_ref().unwrap().contains("index"));
    assert_eq!(game.f_result, 3.0);
    assert_eq!(game.f_after, 2.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("distance_faults.rs");
    let binary = dir.path().join("distance_faults");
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
fn distance_rejects_unsupported_points_and_invalid_arguments() {
    for expression in [
        "distance(player)",
        "distance(player, enemy, 1)",
        "distance(player, missing)",
        "distance(player, incomplete)",
        "distance(player, nullable)",
        "distance(player, 1)",
        "distance(player, enemy, 2, 3)",
        "distance(1, \"2\", 3, 4)",
        "distance(objects[1 + 0], player)",
    ] {
        let doc = parse_rune(&format!(
            r#"
@Scene/demo
logic = game
things = ["objects"]
@Logic/game
state:
    player = {{"x":1,"y":2}}
    enemy = {{"x":4,"y":6}}
    incomplete = {{"x":1}}
    nullable = null
    objects = []
    result = 0
action initialize():
    nullable = {{"x":1,"y":2}}
    objects.push({{"x":4,"y":6,"model":"enemy"}})
action run():
    result = {expression}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}"
        );
    }
}

#[test]
fn implicit_number_assignment_to_fixed_state_checks_absence_before_write() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    camera = {"angle": 270}
    result = 5
    after = 0
action reset():
    heading = 90
action change():
    heading = min(360, heading + 1)
action apply(walking):
    camera.angle = heading
    result = heading
    after = 1
action run():
    call apply true
action via_local():
    local snapshot = heading
    camera.angle = snapshot
    after = 2
action skipped():
    if false:
        camera.angle = heading
    after = 3
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(compiled.implicit_numbers.contains("heading"));
    assert!(compiled.checked);
    preview.invoke("reset", &[]).unwrap();
    preview.invoke("change", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["camera"]["angle"], 91);
    assert_eq!(preview.state()["result"], 91);
    assert_eq!(preview.state()["after"], 1);
    preview.invoke("via_local", &[]).unwrap();
    assert_eq!(preview.state()["after"], 2);
    for action in ["run", "via_local"] {
        let (mut absent, _) = Interpreter::new(&doc, "game").unwrap();
        let error = absent.invoke(action, &[]).unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot assign missing"),
            "{action}: {error:#}"
        );
    }
    let (mut skipped, _) = Interpreter::new(&doc, "game").unwrap();
    skipped.invoke("skipped", &[]).unwrap();
    assert_eq!(skipped.state()["camera"]["angle"], 270);
    assert_eq!(skipped.state()["after"], 3);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_reset(); game.a_change(); game.a_run();
    assert_eq!(game.f_camera.f_angle, 91.0);
    assert_eq!(game.f_result, 91.0);
    assert_eq!(game.f_after, 1.0);
    game.a_via_local();
    assert_eq!(game.f_after, 2.0);
    assert!(game.f_collection_error.is_none());
    for action in [State::a_run, State::a_via_local] {{
        let mut game = State::default();
        action(&mut game);
        assert!(game.f_collection_error.as_ref().unwrap().contains("cannot assign missing"));
        assert_eq!(game.f_camera.f_angle, 270.0);
        assert_eq!(game.f_result, 5.0);
        assert_eq!(game.f_after, 0.0);
    }}
    let mut skipped = State::default();
    skipped.a_skipped();
    assert!(skipped.f_collection_error.is_none());
    assert_eq!(skipped.f_camera.f_angle, 270.0);
    assert_eq!(skipped.f_after, 3.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("implicit_assignment.rs");
    let binary = dir.path().join("implicit_assignment");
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
fn implicit_numeric_copies_follow_dependencies_and_preserve_values() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    seed = 8
    missing = false
    result = 0
    seeded_result = 0
action inspect():
    missing = aaa_copy == null
action copy_absent():
    aaa_copy = mid_copy
action setup():
    z_counter = 14
    mid_copy = z_counter
    aaa_copy = mid_copy
    seed_copy = seed
action damage():
    z_counter = max(0, z_counter - 3)
action read():
    result = aaa_copy + 0
    seeded_result = seed_copy + 0
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    for name in ["z_counter", "mid_copy", "aaa_copy", "seed_copy"] {
        assert!(compiled.implicit_numbers.contains(name), "{name}");
    }
    preview.invoke("copy_absent", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["missing"], true);
    preview.invoke("setup", &[]).unwrap();
    preview.invoke("damage", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["z_counter"], 11);
    assert_eq!(preview.state()["result"], 14);
    assert_eq!(preview.state()["seeded_result"], 8);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_copy_absent();
    game.a_inspect();
    assert!(game.f_missing);
    game.a_setup();
    game.a_damage();
    game.a_read();
    assert_eq!(game.f_z_counter, Some(11.0));
    assert_eq!(game.f_result, 14.0);
    assert_eq!(game.f_seeded_result, 8.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("numeric_copy.rs");
    let binary = dir.path().join("numeric_copy");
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
fn implicit_self_updated_numeric_state_preserves_absence_and_clamps() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    missing = false
    positive = true
    local_missing = false
    observed = 0
    color = ""
action inspect():
    missing = counter == null
    positive = counter + 1 > 0
    local copy = counter
    local_missing = copy == null
action setup():
    counter = 0
action step():
    counter = min(30, counter + 1)
action update():
    call step
    observed = counter / 30
action reset():
    counter = 0
action select():
    local index = counter
    color = ["red", "blue"][index]
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert!(logic.implicit_numbers.contains("counter"));
    assert!(preview.state().get("counter").is_none());
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["missing"], true);
    assert_eq!(preview.state()["positive"], false);
    assert_eq!(preview.state()["local_missing"], true);
    preview.invoke("setup", &[]).unwrap();
    for _ in 0..35 {
        preview.invoke("update", &[]).unwrap();
    }
    assert_eq!(preview.state()["counter"], 30);
    assert_eq!(preview.state()["observed"], 1);
    preview.invoke("reset", &[]).unwrap();
    assert_eq!(preview.state()["counter"], 0);
    preview.invoke("select", &[]).unwrap();
    assert_eq!(preview.state()["color"], "red");
    let (mut absent, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(absent.invoke("select", &[]).is_err());

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_counter.is_none());
    game.a_inspect();
    assert!(game.f_missing);
    assert!(!game.f_positive);
    assert!(game.f_local_missing);
    game.a_setup();
    for _ in 0..35 {{ game.a_update(); }}
    assert_eq!(game.f_counter, Some(30.0));
    assert_eq!(game.f_observed, 1.0);
    game.a_reset();
    assert_eq!(game.f_counter, Some(0.0));
    game.a_select();
    assert_eq!(game.f_color, "red");
    let mut absent = State::default();
    absent.a_select();
    assert!(absent.f_collection_error.is_some());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("implicit_counter.rs");
    let binary = dir.path().join("implicit_counter");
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
fn implicit_self_updated_numbers_reject_null_and_inconsistent_types() {
    for value in ["null", "\"wrong\"", "true", "nullable"] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    seen = 0\n    nullable = null\naction setup():\n    counter = 0\n    nullable = 1\naction step():\n    counter = min(30, counter + 1)\naction invalid():\n    counter = {value}\naction read():\n    seen = counter + 0\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{value}"
        );
    }
}

#[test]
fn implicit_counter_is_inferred_when_each_reading_action_also_writes_it() {
    let doc = parse_rune(
        "@Logic/game\nstate:\n    seen = 0\naction setup():\n    counter = 0\naction step():\n    counter = min(30, counter + 1)\n    seen = counter / 30\n",
    ).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert!(logic.implicit_numbers.contains("counter"));
    preview.invoke("setup", &[]).unwrap();
    preview.invoke("step", &[]).unwrap();
    assert_eq!(preview.state()["counter"], 1);
    let source = format!(
        "{}\nfn main() {{ let mut game = State::default(); game.a_setup(); game.a_step(); assert_eq!(game.f_counter, Some(1.0)); }}",
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("unchecked_counter.rs");
    let binary = dir.path().join("unchecked_counter");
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
fn implicit_numbers_cannot_bind_directly_to_native_ui() {
    let doc = parse_rune(
        "@Logic/game\nstate:\n    seen = 0\naction setup():\n    counter = 0\naction step():\n    counter = min(30, counter + 1)\n    seen = counter / 30\n@UI/test\nlayout = top\nbindings:\n    value = counter\nstyles:\n    value = [0, 0, 1, 1, 1, 1, 1]\n",
    ).unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "test"])
        .unwrap();
    let error = rune_runtime::apps::guppie::native_ui::compile(ui, &logic).unwrap_err();
    assert!(format!("{error:#}").contains("implicit numeric state"));
}

#[test]
fn indexed_string_literals_match_preview_and_native() {
    let doc = parse_rune(
        r##"
@Logic/game
state:
    index = 1
    color = ""
    prefix = "light"
    flag = false
action select():
    local choice = ["dark", prefix][index]
    color = choice
    if ["yes", "no"][index] == "no":
        flag = true
action nested():
    color = ["zero", ["first", "second"][index]][1]
action negative():
    index = -1
    color = ["red", "blue"][index]
action fractional():
    index = 0.5
    color = ["red", "blue"][index]
action too_large():
    index = 2
    color = ["red", "blue"][index]
action nan():
    index = 0 / 0
    color = ["red", "blue"][index]
action infinite():
    index = 1 / 0
    color = ["red", "blue"][index]
action eager():
    color = ["safe", ["one"][2]][0]
action short_circuit():
    if false && ["one"][5] == "one":
        flag = true
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("select", &[]).unwrap();
    assert_eq!(preview.state()["color"], "light");
    assert_eq!(preview.state()["flag"], true);
    preview.invoke("nested", &[]).unwrap();
    assert_eq!(preview.state()["color"], "second");
    preview.invoke("short_circuit", &[]).unwrap();
    for action in [
        "negative",
        "fractional",
        "too_large",
        "nan",
        "infinite",
        "eager",
    ] {
        let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
        assert!(invalid.invoke(action, &[]).is_err(), "{action}");
    }

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_select();
    assert_eq!(game.f_color, "light");
    assert!(game.f_flag);
    game.a_nested();
    assert_eq!(game.f_color, "second");
    game.a_short_circuit();
    assert!(game.f_collection_error.is_none());
    for action in [State::a_negative, State::a_fractional, State::a_too_large, State::a_nan, State::a_infinite, State::a_eager] {{
        let mut game = State::default();
        action(&mut game);
        assert!(game.f_collection_error.as_ref().unwrap().contains("array literal"));
        assert_eq!(game.f_color, "");
    }}
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("literal.rs");
    let binary = dir.path().join("literal");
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
fn indexed_literal_in_condition_emits_checked_action_without_other_arrays() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    index = 2
    result = false
action run():
    if ["a", "b"][index] == "a":
        result = true
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.invoke("run", &[]).is_err());
    let source = format!(
        "{}\nfn main() {{ let mut game = State::default(); game.a_run(); assert!(game.f_collection_error.unwrap().contains(\"array literal\")); }}",
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("condition.rs");
    let binary = dir.path().join("condition");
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
fn indexed_string_literals_reject_unsupported_shapes() {
    for expression in [
        "[][0]",
        "[1, 2][0]",
        "[\"one\", 2][0]",
        "[\"one\"][true]",
        "[\"one\"]",
        "[\"one\"][0][0]",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    color = \"\"\naction run():\n    color = {expression}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}"
        );
    }
}

#[test]
fn side_level_loads_named_maps_in_interpreted_and_compiled_profiles() {
    let doc = parse_rune(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {"P":{"spawn":true},"D":{"barrier":"door"}}
grid:
    "PD"
@Logic/game
state:
    width = 0
    spawn_x = 0
    door_count = 0
    barrier_x = 0
    world = null
    barriers = []
    barrier_count = 0
action tick(input):
    local built = side_level("fg", "", {"margin_z":2})
    width = built.width
    spawn_x = built.spawn.x
    door_count = built.boss_doors.length
    barrier_x = built.barriers[0].x
    world = built.world
    barriers = built.barriers
    barrier_count = barriers.length
"##,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert!(compiled.source.contains("fn guppie_side_level("));
    assert!(compiled.source.contains("guppie_sidemap::side_level_named"));
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["width"], 2);
    assert_eq!(preview.state()["spawn_x"], 0.5);
    assert_eq!(preview.state()["door_count"], 0);
    assert_eq!(preview.state()["barrier_x"], 1);
    assert_eq!(preview.state()["world"]["width"], 2);
    assert_eq!(preview.state()["barrier_count"], 1);
    assert_eq!(preview.state()["barriers"][0]["kind"], "door");
    assert_eq!(preview.state()["barriers"][0]["y_span"], 4.0);
}

#[test]
fn nested_host_record_and_fixed_array_arguments_work_together() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"P":{"spawn":true}}
grid:
    "P"
@Logic/game
state:
    palettes = []
    result = 0
    color = ""
    index = 0
action setup():
    palettes = [{"colors":["cyan","pink"]},{"colors":["red","blue"]}]
action configure(origin, colors, offset):
    index = 1
    result = origin.x + offset
    for i in range(0, min(2, 1 + 1)):
        result += origin.z
    color = colors[offset - 1]
    stop
    result = 99
action select_color(colors):
    color = colors[0]
action run():
    local level = side_level("host_map")
    local palette = palettes[index]
    call configure level.spawn, palette.colors, 2
action run_array_only():
    local palette = palettes[0]
    call select_color palette.colors
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("setup", &[]).unwrap();
    preview.invoke("run", &[]).unwrap();
    let expected = preview.state()["result"].as_f64().unwrap();
    assert_eq!(preview.state()["color"], "pink");
    assert_eq!(preview.state()["index"], 1);
    preview.invoke("run_array_only", &[]).unwrap();
    assert_eq!(preview.state()["color"], "cyan");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_setup();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_result, {expected:?});
    assert_eq!(game.f_color, "pink");
    assert_eq!(game.f_index, 1.0);
    game.a_run_array_only();
    assert_eq!(game.f_color, "cyan");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-host-arguments-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn side_level_scenery_filter_matches_preview_and_compiled_execution() {
    let doc = parse_rune(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {"T":{"model":"tree","y":2},"H":{"model":"high","y":6}}
grid:
    "THT"
@Scene/demo
logic = game
things = ["scenery"]
@Logic/game
state:
    world = null
    scenery = []
    selected = 0
action run():
    local built = side_level("fg")
    world = built.world
    scenery = []
    local guppie_scenery_item_1 = {"limit":4}
    for item in built.scenery:
        if item.y < guppie_scenery_item_1.limit:
            scenery.push(item)
    selected = scenery.length
    scenery[0].y = 3
action select_none():
    local built = side_level("fg")
    scenery = []
    for item in built.scenery:
        if item.y < 0:
            scenery.push(item)
    selected = scenery.length
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["selected"], 2);
    assert_eq!(preview.state()["scenery"][0]["y"], 3);
    assert_eq!(preview.state()["scenery"][1]["x"], 2.5);
    assert_eq!(preview.state()["scenery"][1]["model"], "tree");
    preview.invoke("select_none", &[]).unwrap();
    assert_eq!(preview.state()["selected"], 0);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_selected, 2.0);
    assert_eq!(game.f_scenery[0].f_y, 3.0);
    assert_eq!(game.f_scenery[1].f_x, 2.5);
    assert_eq!(game.f_scenery[1].f_model, "tree");
    game.a_select_none();
    assert_eq!(game.f_selected, 0.0);
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_selected, 2.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-scenery-filter-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn side_level_scenery_filter_retains_model_identity_after_transfer() {
    let doc = parse_rune(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {"T":{"model":"tree","y":2}}
grid:
    "T"
@Scene/demo
logic = game
things = ["scenery","mirrors"]
@Logic/game
state:
    scenery = []
    mirrors = []
action run():
    local built = side_level("fg")
    for item in built.scenery:
        if item.y < 4:
            scenery.push(item)
    mirrors.push(scenery[0])
    mirrors[0].y = 9
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["scenery"][0]["y"], 9);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_scenery[0].borrow().f_y, 9.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_scenery[0], &game.f_mirrors[0]));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-scenery-identity-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn side_level_scenery_filter_enforces_model_collection_capacity() {
    let source = format!(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {{"T":{{"model":"tree","y":2}}}}
grid:
    "{}"
@Scene/demo
logic = game
things = ["scenery"]
@Logic/game
state:
    scenery = []
action run():
    local built = side_level("fg")
    for item in built.scenery:
        if item.y < 4:
            scenery.push(item)
"##,
        "T".repeat(1025)
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    let error = preview.invoke("run", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("1024"), "{error:#}");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.as_ref().unwrap().contains("1024"));
    assert_eq!(game.f_scenery.len(), 1024);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-scenery-capacity-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn side_level_scenery_filter_rejects_observable_aliases_and_unsupported_bodies() {
    for (before, body, after, expected) in [
        (
            "local leaked = built.scenery",
            "if item.y < 4:\n            scenery.push(item)",
            "",
            "exclusive access",
        ),
        (
            "",
            "if item.y < 4:\n            scenery.push(item)",
            "count = built.scenery.length",
            "exclusive access",
        ),
        (
            "",
            "if item.y < 4:\n            scenery.push(item)\n            scenery.push(item)",
            "",
            "requires one model push",
        ),
        ("", "item.y = 3", "", "require one conditional model push"),
        (
            "",
            "if item.y < 4:\n            scenery.push(item)",
            "built = side_level(\"fg\")",
            "exclusive access",
        ),
    ] {
        let source = format!(
            r##"
@SideMap/fg
materials = ["stone"]
legend = {{"T":{{"model":"tree","y":2}}}}
grid:
    "T"
@Scene/demo
logic = game
things = ["scenery"]
@Logic/game
state:
    scenery = []
    count = 0
action run():
    local built = side_level("fg")
    {before}
    for item in built.scenery:
        {body}
    {after}
"##
        );
        let doc = parse_rune(&source).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(
            format!("{error:#}").contains(expected),
            "{source}\n{error:#}"
        );
    }

    let nested = r##"
@SideMap/fg
materials = ["stone"]
legend = {"T":{"model":"tree","y":2}}
grid:
    "T"
@Scene/demo
logic = game
things = ["scenery"]
@Logic/game
state:
    scenery = []
action run():
    local built = side_level("fg")
    if true:
        for item in built.scenery:
            if item.y < 4:
                scenery.push(item)
    local later = built.scenery.length
"##;
    let doc = parse_rune(nested).unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(
        format!("{error:#}").contains("declaration scope"),
        "{error:#}"
    );

    let shadowed = nested
        .replace("    if true:\n        for item in built.scenery:\n            if item.y < 4:\n                scenery.push(item)\n    local later = built.scenery.length",
                 "    for scenery in built.scenery:\n        if scenery.y < 4:\n            scenery.push(scenery)");
    let doc = parse_rune(&shadowed).unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(
        format!("{error:#}").contains("target cannot be a loop binding"),
        "{error:#}"
    );
}

#[test]
fn side_level_scenery_transfers_to_native_model_collections() {
    let doc = parse_rune(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {
    "T":{"model":"tree"},
    "C":{"checkpoint":true,"model":"checkpoint"},
    "P":{"pickup":"energy","model":"pickup"}
}
grid:
    "TCP"
@Scene/demo
logic = game
things = ["scenery","checkpoints","pickups"]
@Logic/game
state:
    scenery = []
    checkpoints = []
    pickups = []
action tick(input):
    local built = side_level("fg", "")
    scenery = built.scenery
    checkpoints = built.checkpoints
    pickups = built.pickups
"##,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert!(compiled.source.contains("fn guppie_model_from_json("));
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&Default::default()).unwrap();
    for collection in ["scenery", "checkpoints", "pickups"] {
        assert_eq!(preview.state()[collection][0]["dissolve"], 0);
    }
}

#[test]
fn side_level_entities_transfer_with_mutable_gameplay_fields() {
    let doc = parse_rune(
        r##"
@SideMap/fg
materials = ["stone"]
legend = {
    "D":{"entity":"drone","model":"drone","hp":3},
    "B":{"entity":"boss","role":"boss","model":"boss","hp":9}
}
grid:
    "DB"
@Scene/demo
logic = game
things = ["enemies"]
@Logic/game
state:
    enemies = []
    boss_x = 0
    boss_kind = ""
action tick(input):
    local built = side_level("fg", "")
    enemies = built.entities
    for enemy in enemies:
        enemy.hp -= 1
        enemy.cd += 2
        enemy.shield = enemy.max_hp
    if built.boss != null:
        boss_x = built.boss.x
        boss_kind = built.boss.kind
action capture():
    saved_enemies = []
    for enemy in enemies:
        saved_enemies.push({"x":enemy.x,"hp":enemy.hp})
action read_capture():
    boss_x = saved_enemies[0].x + saved_enemies[0].hp
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&Default::default()).unwrap();
    preview.invoke("capture", &[]).unwrap();
    preview.invoke("read_capture", &[]).unwrap();
    assert_eq!(preview.state()["boss_x"], 2.5);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_enemies.len(), 1);
    let enemy = &game.f_enemies[0];
    assert_eq!(enemy.f_model, "drone");
    assert_eq!(enemy.f_extra["hp"], serde_json::json!(2.0));
    assert_eq!(enemy.f_extra["cd"], serde_json::json!(22.0));
    assert_eq!(enemy.f_extra["shield"], serde_json::json!(3.0));
    assert_eq!(game.f_boss_x, 1.5);
    assert_eq!(game.f_boss_kind, "boss");
    game.a_capture();
    game.a_read_capture();
    assert_eq!(game.f_boss_x, 2.5);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-sidelevel-entities-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn scene_models_infer_and_update_custom_scalar_fields() {
    let doc = parse_rune(
        r##"
@Scene/demo
logic = game
things = ["models","mirrors"]
@Logic/game
state:
    models = []
    mirrors = []
    total = 0
    title = ""
    flag = false
action add():
    models.push({"x":1,"y":2,"model":"cube","speed":3,"tag":"blue","enabled":true})
    mirrors.push(models[0])
action spawn(value):
    models.push({"x":1,"y":2,"model":"cube","speed":value * 2,"tag":"blue","enabled":true})
action spawn_from_call():
    call spawn 4
action update():
    for item in mirrors:
        item.speed += 2
        item.tag = "green"
        item.enabled = false
        total = item.speed
        title = item.tag
        flag = item.enabled
action add_incomplete():
    models.push({"x":1,"y":2,"model":"cube"})
action read_missing():
    total = models[0].speed
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["total"], 5);
    assert_eq!(preview.state()["title"], "green");
    assert_eq!(preview.state()["flag"], false);
    assert_eq!(preview.state()["models"][0]["speed"], 5);
    preview.invoke("spawn_from_call", &[]).unwrap();
    assert_eq!(preview.state()["models"][1]["speed"], 8);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_update();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_total, 5.0);
    assert_eq!(game.f_title, "green");
    assert!(!game.f_flag);
    assert!(std::rc::Rc::ptr_eq(&game.f_models[0], &game.f_mirrors[0]));
    assert_eq!(game.f_models[0].borrow().f_extra["speed"], serde_json::json!(5.0));
    game.a_spawn_from_call();
    assert_eq!(game.f_models[1].borrow().f_extra["speed"], serde_json::json!(8.0));
    let mut missing = State::default();
    missing.a_add_incomplete();
    missing.a_read_missing();
    assert_eq!(missing.f_collection_error.as_deref(), Some("missing or invalid model field speed"));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-model-extra-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn scene_models_reject_conflicting_custom_field_types() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["models","mirrors"]
@Logic/game
state:
    models = []
    mirrors = []
action add():
    models.push({"x":1,"y":2,"model":"cube","speed":3})
    mirrors.push({"x":1,"y":2,"model":"cube","speed":"fast"})
    mirrors.push(models[0])
"#,
    )
    .unwrap();
    let error = match native_logic::compile_metadata(&doc, "game") {
        Ok(_) => panic!("incompatible model fields must be rejected"),
        Err(error) => format!("{error:#}"),
    };
    assert!(
        error.contains("incompatible shared model field")
            || error.contains("type mismatch assigning model property speed"),
        "{error}"
    );
}

#[test]
fn flat_state_records_share_identity_and_rebind_independently() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    first = {"value":1,"label":"one","active":true}
    second = {"value":2,"label":"two","active":false}
    third = {"value":3,"label":"three","active":false}
    observed = 0
action share():
    second = first
    third = second
    second.value += 4
    third.label = "shared"
    third.active = false
    observed = first.value
action double(item):
    item.value += item.value
action through_alias():
    local record = third
    call double record
action replace():
    first = {"value":10,"label":"new","active":true}
    second.value += 3
    observed = third.value + first.value
action tick(input):
    call share
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("share", &[]).unwrap();
    assert_eq!(preview.state()["first"]["value"], 5);
    assert_eq!(preview.state()["first"]["label"], "shared");
    assert_eq!(preview.state()["first"]["active"], false);
    preview.invoke("through_alias", &[]).unwrap();
    assert_eq!(preview.state()["first"]["value"], 10);
    preview.invoke("replace", &[]).unwrap();
    assert_eq!(preview.state()["first"]["value"], 10);
    assert_eq!(preview.state()["second"]["value"], 13);
    assert_eq!(preview.state()["third"]["value"], 13);
    assert_eq!(preview.state()["observed"], 23);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_share();
    assert!(std::rc::Rc::ptr_eq(&game.f_first, &game.f_second));
    assert!(std::rc::Rc::ptr_eq(&game.f_second, &game.f_third));
    assert_eq!(game.f_first.borrow().f_value, 5.0);
    assert_eq!(game.f_first.borrow().f_label, "shared");
    assert!(!game.f_first.borrow().f_active);
    game.a_through_alias();
    assert_eq!(game.f_first.borrow().f_value, 10.0);
    game.a_replace();
    assert!(!std::rc::Rc::ptr_eq(&game.f_first, &game.f_second));
    assert!(std::rc::Rc::ptr_eq(&game.f_second, &game.f_third));
    assert_eq!(game.f_first.borrow().f_value, 10.0);
    assert_eq!(game.f_second.borrow().f_value, 13.0);
    assert_eq!(game.f_observed, 23.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared_records.rs");
    let binary = dir.path().join("shared_records");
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
fn flat_state_record_sharing_rejects_mismatched_shapes() {
    for other in [r#"{"value":"wrong"}"#, r#"{"other":2}"#] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    first = {{\"value\":1}}\n    second = {other}\naction tick(input):\n    first = second\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{other}"
        );
    }
}

#[test]
fn side_level_boss_aliases_preserve_mutations_and_null_behavior() {
    let doc = parse_rune(
        r##"
@SideMap/boss_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@SideMap/empty_map
materials = ["stone"]
legend = {}
grid:
    "."
@Logic/game
state:
    hp = 0
    boss_kind = ""
    alive = false
    absent = false
action tick(input):
    local built = side_level("boss_map")
    local boss = built.boss
    local alias = boss
    if boss != null:
        alias.hp -= 2
        built.boss.hp += 1
        boss.kind = "changed"
        alias.alive = false
        hp = built.boss.hp
        boss_kind = alias.kind
        alive = boss.alive
    local empty = side_level("empty_map")
    local missing = empty.boss
    absent = missing == null
action bad():
    local empty = side_level("empty_map")
    empty.boss.hp = 1
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["hp"], 8);
    assert_eq!(preview.state()["boss_kind"], "changed");
    assert_eq!(preview.state()["alive"], false);
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.invoke("bad", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_hp, 8.0);
    assert_eq!(game.f_boss_kind, "changed");
    assert!(!game.f_alive);
    assert!(game.f_absent);
    game.a_bad();
    assert_eq!(game.f_collection_error.as_deref(), Some("cannot assign a null SideLevel boss"));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-sidelevel-boss-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn nullable_host_numeric_action_arguments_use_checked_arithmetic() {
    let doc = parse_rune(
        r##"
@SideMap/present_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@SideMap/missing_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@Logic/game
state:
    selected = {"hp":0}
    result = 0
action add_one(value):
    result = value + 1
action present():
    local built = side_level("present_map")
    selected = built.boss
    selected.vz = 9
    call add_one selected.vz
action missing():
    local built = side_level("missing_map")
    selected = built.boss
    call add_one selected.vz
"##,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_present();
    assert_eq!(game.f_result, 10.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    game.a_missing();
    assert_eq!(
        game.f_collection_error.as_deref(),
        Some("cannot use a missing or null SideLevel numeric action argument in arithmetic")
    );
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-host-number-action-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn nullable_host_records_share_across_actions_and_rebind() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@SideMap/empty_host_map
materials = ["stone"]
legend = {}
grid:
    "."
@Logic/game
state:
    first = null
    second = null
    was_missing = false
    shared = false
    player = {"z":42}
    after = 0
action create():
    local built = side_level("host_map")
    first = built.boss
    second = first
    was_missing = first.extra == null
    second.extra = 3
    first.hp -= 2
    built.boss.hp += 1
    second.note = "ready"
    first.enabled = true
    shared = second.hp == 8 && first.extra == 3 && first.note == "ready" && second.enabled
action detach():
    first = null
    call increment second
    second.extra += 2
    second.note = null
    second.enabled = null
    second.hp = null
action increment(record):
    record.extra += 1
action clear():
    local built = side_level("empty_host_map")
    second = built.boss
action bad():
    second.extra = 9
action bad_number():
    second.extra = 1 / 0
action bad_missing():
    second.missing += 1
action copy_position():
    player.z = second.z
    after = 1
action skip_position():
    if false:
        player.z = second.z
    after = 2
action remove_position():
    second.z = null
action restore_position():
    second.z = 7
action no_position():
    second = {"visible":false}
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("create", &[]).unwrap();
    assert_eq!(preview.state()["was_missing"], true);
    assert_eq!(preview.state()["shared"], true);
    assert_eq!(preview.state()["first"]["extra"], 3);
    preview.invoke("copy_position", &[]).unwrap();
    assert_eq!(preview.state()["player"]["z"], 0);
    preview.invoke("restore_position", &[]).unwrap();
    preview.invoke("copy_position", &[]).unwrap();
    assert_eq!(preview.state()["player"]["z"], 7);
    preview.invoke("detach", &[]).unwrap();
    assert_eq!(preview.state()["first"], serde_json::Value::Null);
    assert_eq!(preview.state()["second"]["extra"], 6);
    assert!(preview.state()["second"]["note"].is_null());
    preview.invoke("clear", &[]).unwrap();
    assert_eq!(preview.state()["second"], serde_json::Value::Null);
    assert!(preview.invoke("bad", &[]).is_err());
    for setup in ["remove_position", "no_position", "clear"] {
        let (mut absent, _) = Interpreter::new(&doc, "game").unwrap();
        absent.invoke("create", &[]).unwrap();
        absent.invoke(setup, &[]).unwrap();
        absent.invoke("skip_position", &[]).unwrap();
        assert_eq!(absent.state()["player"]["z"], 42);
        assert_eq!(absent.state()["after"], 2);
        let error = absent.invoke("copy_position", &[]).unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot assign missing"),
            "{setup}: {error:#}"
        );
    }
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_create();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert!(game.f_was_missing && game.f_shared);
    assert_eq!(game.f_first.as_ref().unwrap().get("extra"), Some(serde_json::json!(3.0)));
    game.a_copy_position();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_player.f_z, 0.0);
    game.a_remove_position();
    game.f_after = 0.0;
    game.a_copy_position();
    assert!(game.f_collection_error.as_ref().unwrap().contains("cannot assign missing"));
    assert_eq!(game.f_player.f_z, 0.0);
    assert_eq!(game.f_after, 0.0);
    game.f_collection_error = None;
    game.a_restore_position();
    game.a_copy_position();
    assert_eq!(game.f_player.f_z, 7.0);
    game.a_no_position();
    game.f_after = 0.0;
    game.a_copy_position();
    assert!(game.f_collection_error.as_ref().unwrap().contains("cannot assign missing"));
    assert_eq!(game.f_player.f_z, 7.0);
    assert_eq!(game.f_after, 0.0);
    game.f_collection_error = None;
    game.a_create();
    game.a_detach();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert!(game.f_first.is_none());
    assert_eq!(game.f_second.as_ref().unwrap().get("extra"), Some(serde_json::json!(6.0)));
    assert_eq!(game.f_second.as_ref().unwrap().get("note"), Some(serde_json::Value::Null));
    assert_eq!(game.f_second.as_ref().unwrap().get("enabled"), Some(serde_json::Value::Null));
    assert_eq!(game.f_second.as_ref().unwrap().get("hp"), Some(serde_json::Value::Null));
    game.a_bad_number();
    assert_eq!(game.f_collection_error.as_deref(), Some("non-finite host record field second.extra"));
    assert_eq!(game.f_second.as_ref().unwrap().get("extra"), Some(serde_json::json!(6.0)));
    game.f_collection_error = None;
    game.a_bad_missing();
    assert_eq!(game.f_collection_error.as_deref(), Some("missing host record field second.missing"));
    game.f_collection_error = None;
    game.a_clear();
    assert!(game.f_second.is_none());
    game.a_bad();
    assert_eq!(game.f_collection_error.as_deref(), Some("cannot assign a null host record second"));
    game.f_collection_error = None;
    game.a_skip_position();
    assert!(game.f_collection_error.is_none());
    assert_eq!(game.f_player.f_z, 7.0);
    game.f_after = 0.0;
    game.a_copy_position();
    assert!(game.f_collection_error.as_ref().unwrap().contains("cannot assign missing"));
    assert_eq!(game.f_player.f_z, 7.0);
    assert_eq!(game.f_after, 0.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-host-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn nullable_host_records_reject_unsupported_assignments() {
    for statement in [
        r#"selected.hp = "wrong""#,
        r#"selected = {"hp":"wrong"}"#,
        r#"selected.extra = {"nested":1}"#,
        r#"selected.hp = selected.hp"#,
        r#"selected = {"hp":selected.hp}"#,
    ] {
        let source = format!(
            r##"
@SideMap/host_map
materials = ["stone"]
legend = {{"B":{{"entity":"boss","model":"boss"}}}}
grid:
    "B"
@Logic/game
state:
    selected = null
action tick(input):
    local built = side_level("host_map")
    selected = built.boss
    {statement}
"##
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn initialized_host_records_preserve_identity_and_variable_shapes() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@Logic/game
state:
    selected = {"hp":2,"visible":false}
    saved = {"hp":77}
    observed = false
action load():
    saved = selected
    local built = side_level("host_map")
    selected = built.boss
    built.boss.hp -= 1
    observed = selected.hp == 8 && saved.hp == 2 && saved.kind == null
action retain():
    saved = selected
    selected = {"hp":4,"visible":false,"extra":12}
    selected.hp += 1
    saved.hp += 2
action replace():
    selected = {"visible":true}
action clear():
    selected = null
action bad_literal():
    selected = {"hp":1 / 0}
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(preview.state()["selected"]["hp"], 2);
    preview.invoke("load", &[]).unwrap();
    assert_eq!(preview.state()["observed"], true);
    preview.invoke("retain", &[]).unwrap();
    assert_eq!(preview.state()["selected"]["hp"], 5);
    assert_eq!(preview.state()["saved"]["hp"], 10);
    preview.invoke("replace", &[]).unwrap();
    assert!(preview.state()["selected"].get("hp").is_none());
    preview.invoke("clear", &[]).unwrap();
    assert!(preview.state()["selected"].is_null());
    assert_eq!(preview.state()["saved"]["hp"], 10);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), Some(serde_json::json!(2)));
    game.a_load();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert!(game.f_observed);
    game.a_retain();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), Some(serde_json::json!(5.0)));
    assert_eq!(game.f_saved.as_ref().unwrap().get("hp"), Some(serde_json::json!(10.0)));
    game.a_bad_literal();
    assert_eq!(game.f_collection_error.as_deref(), Some("non-finite host record field selected.hp"));
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), Some(serde_json::json!(5.0)));
    game.f_collection_error = None;
    game.a_replace();
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), None);
    game.a_clear();
    assert!(game.f_selected.is_none());
    assert_eq!(game.f_saved.as_ref().unwrap().get("hp"), Some(serde_json::json!(10.0)));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-initial-host-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn initialized_host_records_reject_incompatible_initial_shapes() {
    for initial in [
        r#"{"hp":"wrong"}"#,
        r#"{"nested":{"value":1}}"#,
        r#"{"hp":[1]}"#,
    ] {
        let source = format!(
            r##"
@SideMap/host_map
materials = ["stone"]
legend = {{"B":{{"entity":"boss","model":"boss"}}}}
grid:
    "B"
@Logic/game
state:
    selected = {initial}
action tick(input):
    local built = side_level("host_map")
    selected = built.boss
"##
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{initial}"
        );
    }
}

#[test]
fn nullable_numeric_arithmetic_matches_preview_and_compiled() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@Logic/game
state:
    selected = {"hp":null}
    optional = null
    score = 0
    absent_comparison = true
    null_comparison = false
    chosen = 0
action run():
    local built = side_level("host_map")
    optional = 4
    score = selected.hp + 2
    score += 12 - selected.hp
    score += selected.hp * optional
    score += optional / 2
    score += optional % 3
    score += -selected.hp
    score += abs(selected.hp)
    score += max(selected.hp, 3)
    absent_comparison = selected.extra + 1 > 0
    null_comparison = selected.hp + 1 == 1
    chosen = (selected.hp == null ? selected.hp : selected.extra) + 1
    selected.hp = selected.hp + 3
    selected.extra = 4
    score += selected.hp + selected.extra
action use_host():
    local built = side_level("host_map")
    selected = built.boss
    score = selected.hp - 2
action missing_parent():
    selected = null
    absent_comparison = selected.hp + 1 > 0
    null_comparison = min(selected.hp, 5) > 0
action scalar_null():
    optional = null
    score = optional + 2
    chosen = 4 - optional
action bad():
    selected = {"hp":1}
    selected.hp = selected.extra + 1
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["score"], 27);
    assert_eq!(preview.state()["absent_comparison"], false);
    assert_eq!(preview.state()["null_comparison"], true);
    assert_eq!(preview.state()["chosen"], 1);
    assert_eq!(preview.state()["selected"]["hp"], 3);
    preview.invoke("use_host", &[]).unwrap();
    assert_eq!(preview.state()["score"], 7);
    preview.invoke("missing_parent", &[]).unwrap();
    assert_eq!(preview.state()["absent_comparison"], false);
    assert_eq!(preview.state()["null_comparison"], false);
    preview.invoke("scalar_null", &[]).unwrap();
    assert_eq!(preview.state()["score"], 2);
    assert_eq!(preview.state()["chosen"], 4);
    preview.invoke("bad", &[]).unwrap();
    assert!(preview.state()["selected"]["hp"].is_null());

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_score, 27.0);
    assert!(!game.f_absent_comparison);
    assert!(game.f_null_comparison);
    assert_eq!(game.f_chosen, 1.0);
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), Some(serde_json::json!(3.0)));
    game.a_use_host();
    assert_eq!(game.f_score, 7.0);
    game.a_missing_parent();
    assert!(!game.f_absent_comparison);
    assert!(!game.f_null_comparison);
    game.a_scalar_null();
    assert_eq!(game.f_score, 2.0);
    assert_eq!(game.f_chosen, 4.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    game.a_bad();
    assert_eq!(game.f_collection_error.as_deref(), Some("non-finite host record field selected.hp"));
    assert_eq!(game.f_selected.as_ref().unwrap().get("hp"), Some(serde_json::json!(1.0)));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-nullable-arithmetic-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn host_numeric_action_parameters_reject_ambiguous_arithmetic() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss"}}
grid:
    "B"
@Logic/game
state:
    selected = null
    result = 0
action load():
    local built = side_level("host_map")
    selected = built.boss
    call calculate selected.x
action calculate(value):
    result = value + 1
"##,
    )
    .unwrap();
    let error = native_logic::compile_metadata(&doc, "game")
        .err()
        .expect("arithmetic must be rejected");
    assert!(
        format!("{error:#}").contains("host numeric action parameters"),
        "{error:#}"
    );
}

#[test]
fn nullable_host_fields_are_checked_when_constructing_models() {
    let doc = parse_rune(
        r##"
@SideMap/host_map
materials = ["stone"]
legend = {"B":{"entity":"boss","model":"boss","hp":9}}
grid:
    "B"
@Scene/demo
logic = game
things = ["models"]
@Logic/game
state:
    selected = {"x":null,"model":null,"visible":null}
    models = []
    lights = []
    player = {"x":4}
    seen = false
action a_seed_lights():
    lights = [{"x":0,"tag":"seed","active":true}]
action load():
    local built = side_level("host_map")
    selected = built.boss
    models = [{"x":selected.x,"y":0,"model":selected.model,"visible":selected.visible}]
action add():
    models.push({"x":selected.x,"y":0,"model":selected.model,"visible":selected.visible})
action add_position(x, extra):
    models.push({"x":x,"y":extra,"model":"boss"})
action forward_position(value):
    call add_position value, 2
action add_through_call():
    call forward_position selected.x
action skipped_call():
    if false:
        call forward_position selected.x
action invalid_call():
    selected = {"x":null,"model":"boss","visible":true}
    call add_through_call
action missing_call():
    selected = {"model":"boss","visible":true}
    call add_through_call
action inspect_position(value):
    if value == null:
        seen = true
action inspect_missing():
    selected = {"model":"boss","visible":true}
    call inspect_position selected.x
action inspect_null():
    selected = {"x":null,"model":"boss","visible":true}
    call inspect_position selected.x
action store_position(value):
    player.x = value
action copy_position():
    call store_position selected.x
action copy_missing():
    selected = {"model":"boss","visible":true}
    call copy_position
action missing_number():
    selected = {"model":"boss","visible":true}
    call add
action null_number():
    selected = {"x":null,"model":"boss","visible":true}
    call add
action null_string():
    selected = {"x":1,"model":null,"visible":true}
    call add
action null_bool():
    selected = {"x":1,"model":"boss","visible":null}
    call add
action replace_invalid():
    selected = {"x":null,"model":"boss","visible":true}
    models = [{"x":2,"y":0,"model":"boss"},{"x":selected.x,"y":0,"model":"boss"}]
action repair_after_insert():
    selected = {"x":null,"model":"boss","visible":true}
    models.push({"x":selected.x,"y":0,"model":"boss"})
    models[0].x = 2
action z_add_light():
    lights.push({"x":selected.x,"tag":selected.model,"active":selected.visible})
"##,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("load", &[]).unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("z_add_light", &[]).unwrap();
    preview.invoke("add_through_call", &[]).unwrap();
    preview.invoke("copy_position", &[]).unwrap();
    assert_eq!(preview.state()["player"]["x"], 0.5);
    assert_eq!(preview.state()["models"].as_array().unwrap().len(), 3);
    assert_eq!(preview.state()["models"][2]["x"], 0.5);
    assert_eq!(preview.state()["models"][2]["y"], 2);
    assert_eq!(preview.state()["models"][0]["x"], 0.5);
    assert_eq!(preview.state()["models"][0]["model"], "boss");
    assert_eq!(preview.state()["models"][0]["visible"], true);
    assert_eq!(preview.state()["lights"][0]["x"], 0.5);
    assert_eq!(preview.state()["lights"][0]["tag"], "boss");
    assert_eq!(preview.state()["lights"][0]["active"], true);
    for action in [
        "missing_number",
        "null_number",
        "null_string",
        "null_bool",
        "invalid_call",
        "missing_call",
        "copy_missing",
    ] {
        let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
        assert!(invalid.invoke(action, &[]).is_err(), "{action}");
    }
    let (mut missing, _) = Interpreter::new(&doc, "game").unwrap();
    missing.invoke("inspect_missing", &[]).unwrap();
    assert_eq!(missing.state()["seen"], true);
    let (mut null, _) = Interpreter::new(&doc, "game").unwrap();
    null.invoke("skipped_call", &[]).unwrap();
    null.invoke("inspect_null", &[]).unwrap();
    assert_eq!(null.state()["seen"], true);
    let (mut repaired, _) = Interpreter::new(&doc, "game").unwrap();
    repaired.invoke("repair_after_insert", &[]).unwrap();
    assert_eq!(repaired.state()["models"][0]["x"], 2);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_load();
    game.a_add();
    game.a_z_add_light();
    game.a_add_through_call();
    game.a_copy_position();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_player.f_x, 0.5);
    assert_eq!(game.f_models.len(), 3);
    assert_eq!(game.f_models[2].f_x, 0.5);
    assert_eq!(game.f_models[2].f_y, 2.0);
    assert_eq!(game.f_models[0].f_x, 0.5);
    assert_eq!(game.f_models[0].f_model, "boss");
    assert!(game.f_models[0].f_visible);
    assert_eq!(game.f_lights[0].f_x, 0.5);
    assert_eq!(game.f_lights[0].f_tag, "boss");
    assert!(game.f_lights[0].f_active);
    for (action, field) in [
        (State::a_missing_number as fn(&mut State), "x"),
        (State::a_null_number as fn(&mut State), "x"),
        (State::a_null_string as fn(&mut State), "model"),
        (State::a_null_bool as fn(&mut State), "visible"),
        (State::a_invalid_call as fn(&mut State), "x"),
        (State::a_missing_call as fn(&mut State), "x"),
    ] {{
        let mut game = State::default();
        action(&mut game);
        assert_eq!(game.f_collection_error.as_deref(), Some(format!("null or missing models model field {{field}}").as_str()));
        assert!(game.f_models.is_empty());
        let mut game = State::default();
        game.a_z_add_light();
        assert_eq!(game.f_collection_error.as_deref(), Some("null or missing lights field active"));
        assert!(game.f_lights.is_empty());
    }}
    let mut skipped = State::default();
    skipped.a_skipped_call();
    assert!(skipped.f_collection_error.is_none());
    assert!(skipped.f_models.is_empty());
    skipped.a_inspect_missing();
    assert!(skipped.f_collection_error.is_none());
    assert!(skipped.f_seen);
    skipped.f_seen = false;
    skipped.a_inspect_null();
    assert!(skipped.f_collection_error.is_none());
    assert!(skipped.f_seen);
    skipped.a_copy_missing();
    assert!(skipped.f_collection_error.as_ref().unwrap().contains("cannot assign missing"));
    assert_eq!(skipped.f_player.f_x, 4.0);
    let mut game = State::default();
    game.a_load();
    game.a_replace_invalid();
    assert_eq!(game.f_collection_error.as_deref(), Some("null or missing models model field x"));
    assert_eq!(game.f_models.len(), 1);
    assert_eq!(game.f_models[0].f_x, 0.5);
    let mut game = State::default();
    game.a_repair_after_insert();
    assert_eq!(game.f_collection_error.as_deref(), Some("null or missing models model field x"));
    assert!(game.f_models.is_empty());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-checked-model-fields-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn nullable_fixed_record_arithmetic_distinguishes_null_parent() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = null
    result = 0
    present = false
action missing():
    present = record.value + 1 > 0
action create():
    record = {"value":7}
    result = record.value * 2
action clear():
    record = null
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("missing", &[]).unwrap();
    assert_eq!(preview.state()["present"], false);
    preview.invoke("create", &[]).unwrap();
    assert_eq!(preview.state()["result"], 14);
    preview.invoke("clear", &[]).unwrap();
    preview.invoke("missing", &[]).unwrap();
    assert_eq!(preview.state()["present"], false);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_missing();
    assert!(!game.f_present);
    game.a_create();
    assert_eq!(game.f_result, 14.0);
    game.a_clear();
    game.a_missing();
    assert!(!game.f_present);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable_math.rs");
    let binary = dir.path().join("nullable_math");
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
fn side_level_boss_aliases_reject_unsafe_rebinding_and_types() {
    for statement in [
        "boss = null",
        "built = side_level(\"map\")",
        "boss.hp = \"bad\"",
        "boss.alive += 1",
        "boss.missing = 1",
    ] {
        let source = format!(
            r##"
@SideMap/map
materials = ["stone"]
legend = {{"B":{{"entity":"boss","model":"boss"}}}}
grid:
    "B"
@Logic/game
state:
    result = 0
action tick(input):
    local built = side_level("map")
    local boss = built.boss
    {statement}
    if boss != null:
        result = boss.hp
"##
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "must reject {statement}"
        );
    }
}

#[test]
fn scalar_literal_loops_match_preview_and_compiled() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    sum = 0
    visits = 0
    text = ""
action note():
    visits += 1
action tick(input):
    for offset, index in [-9, 0, 9]:
        call note
        sum += offset + index
        offset = 100
        index = 100
    for flag in [true, false]:
        if flag:
            text = "yes"
        else:
            text = "no"
    for word in ["a", "b"]:
        text = word
    for value in [1, 2, 3]:
        stop when value == 2
        sum += value
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["sum"], 4);
    assert_eq!(preview.state()["visits"], 3);
    assert_eq!(preview.state()["text"], "b");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_sum, 4.0);
    assert_eq!(game.f_visits, 3.0);
    assert_eq!(game.f_text, "b");
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("literal_loop.rs");
    let binary = dir.path().join("literal_loop");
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
fn local_record_arguments_share_mutations_without_escaping() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    result = 0
    label = ""
action change(item):
    item.x += 3
    item.name = "updated"
    stop
    item.x = 100
action change_same(record):
    record.x += 1
action tick(input):
    local record = {"x":2,"name":"start"}
    local alias = record
    call change alias
    call change_same record
    result = record.x
    label = alias.name
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["result"], 6);
    assert_eq!(preview.state()["label"], "updated");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_result, 6.0);
    assert_eq!(game.f_label, "updated");
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_record_arg.rs");
    let binary = dir.path().join("local_record_arg");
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
fn record_arguments_share_state_and_return_to_caller() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    player = {"x":1,"active":true}
    optional = null
    result = 0
    calls = 0
action initialize():
    optional = {"x":3,"active":true}
action bump(item):
    call set_item item
    call note
    if item.active:
        stop
    item.x = 100
action set_item(target):
    target.x = 2
action note():
    calls += 1
action tick(input):
    local hero = player
    call bump hero
    result = hero.x
    call bump optional
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["result"], 2);
    assert_eq!(preview.state()["player"]["x"], 2);
    assert_eq!(preview.state()["optional"]["x"], 2);
    assert_eq!(preview.state()["calls"], 2);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_result, 2.0);
    assert_eq!(game.f_player.f_x, 2.0);
    assert_eq!(game.f_optional.as_ref().unwrap().f_x, 2.0);
    assert_eq!(game.f_calls, 2.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record_arguments.rs");
    let binary = dir.path().join("record_arguments");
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
fn nested_record_calls_propagate_checked_errors() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = null
    result = 0
action initialize():
    record = {"x":1}
action inner(target):
    target.x = 2
action outer(item):
    call inner item
    result = 1
action tick(input):
    call outer record
    result = 2
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.tick(&BTreeMap::new()).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert!(game.f_collection_error.as_ref().unwrap().contains("nullable record record is null"));
    assert_eq!(game.f_result, 0.0);
    let mut initialized = State::default();
    initialized.a_initialize();
    initialized.a_tick(&std::collections::BTreeMap::new());
    assert!(initialized.f_collection_error.is_none());
    assert_eq!(initialized.f_result, 2.0);
    assert_eq!(initialized.f_record.as_ref().unwrap().f_x, 2.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_record_errors.rs");
    let binary = dir.path().join("nested_record_errors");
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
fn record_arguments_work_without_checked_state() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    player = {"x":1}
    count = 0
action bump(item):
    call prepare
    call set_item item
    item.x += 1
action prepare():
    count += 10
action set_item(target):
    target.x += 2
    stop
    target.x = 100
action tick(input):
    for i in range(0, 2):
        call bump player
        count += 1
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["count"], 22);
    assert_eq!(preview.state()["player"]["x"], 7);
    let source = format!(
        r#"
use std::alloc::{{GlobalAlloc, Layout, System}};
use std::sync::atomic::{{AtomicUsize, Ordering}};
struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {{
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {{
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        System.alloc(layout)
    }}
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {{ System.dealloc(ptr, layout) }}
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {{
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        System.realloc(ptr, layout, size)
    }}
}}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
{}
fn main() {{
    let mut game = State::default();
    let input = std::collections::BTreeMap::new();
    ALLOCS.store(0, Ordering::Relaxed);
    game.a_tick(&input);
    assert_eq!(ALLOCS.load(Ordering::Relaxed), 0);
    assert_eq!(game.f_count, 22.0);
    assert_eq!(game.f_player.f_x, 7.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record_args_unchecked.rs");
    let binary = dir.path().join("record_args_unchecked");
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
fn local_record_aliases_share_mutations_with_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
    result = ""
    called = 0
action tick(input):
    local record = {"x":2,"name":"start","enabled":false}
    local first = record
    let second = first
    first.x += 3
    second.name = "updated"
    record.enabled = input.alt
    if second.enabled:
        second.x += 4
    for i in range(0, 2):
        second.x += 1
    call update_count
    call first
    count = record.x
    result = first.name
action update_count():
    count = 99
action first():
    called = 1
action record():
    called = 2
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["count"], 7);
    assert_eq!(preview.state()["result"], "updated");
    assert_eq!(preview.state()["called"], 1);
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(preview.state()["count"], 11);
    assert_eq!(preview.state()["result"], "updated");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_count, 7.0);
    assert_eq!(game.f_result, "updated");
    assert_eq!(game.f_called, 1.0);
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_count, 11.0);
    assert_eq!(game.f_result, "updated");
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_record_alias.rs");
    let binary = dir.path().join("local_record_alias");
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
fn record_aliases_share_mutations_with_state_in_native_and_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    player = {"health":3,"name":"AXEL"}
    challenge = null
    result = false
    absent = false
action initialize():
    challenge = {"age":0,"shield":true}
action tick(input):
    local hero = player
    local other = hero
    hero.health += 2
    other.health += 1
    call update_player
    player.name = "READY"
    if input.alt:
        local active = challenge
        if active != null:
            active.age = 7
            call age_challenge
            active.shield = false
            result = active.age == 9 && challenge.shield == false && hero.name == "READY"
    else:
        result = hero.health == player.health
action clear():
    challenge = null
action update_player():
    call increase_health
action increase_health():
    player.health += 4
action age_challenge():
    challenge.age = 9
action check_absent():
    local active = challenge
    absent = active == null
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["player"]["health"], 10);
    assert_eq!(preview.state()["result"], true);
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(preview.state()["player"]["health"], 17);
    assert_eq!(preview.state()["challenge"]["age"], 9);
    assert_eq!(preview.state()["challenge"]["shield"], false);
    assert_eq!(preview.state()["result"], true);
    preview.invoke("clear", &[]).unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_player.f_health, 10.0);
    assert!(game.f_result);
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_player.f_health, 17.0);
    assert_eq!(game.f_challenge.as_ref().unwrap().f_age, 9.0);
    assert!(!game.f_challenge.as_ref().unwrap().f_shield);
    assert!(game.f_result);
    game.a_clear();
    game.a_check_absent();
    assert!(game.f_absent);
    assert!(game.f_collection_error.is_none());
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record_alias.rs");
    let binary = dir.path().join("record_alias");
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
fn top_level_scalar_locals_match_native() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    total = 0
    result = ""
    panel = null
    optional_total = null
    bearing = 41
    local_bearing = 0
    observed_bearing = 0
action tick(input):
    local amount = 2
    let label = "BASE"
    local bearing = 7
    local enabled = input.alt
    if enabled:
        amount += 3
        label = "ALT"
    for i in range(0, 3):
        amount += i
    total = amount
    result = label + "!"
    panel = {"title":label,"count":amount}
    optional_total = amount
    local_bearing = bearing
action observe_bearing:
    observed_bearing = bearing
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_total, 5.0);
    assert_eq!(game.f_result, "BASE!");
    assert_eq!(game.f_panel.as_ref().unwrap().f_title, "BASE");
    assert_eq!(game.f_optional_total, Some(5.0));
    assert_eq!(game.f_bearing, 41.0);
    assert_eq!(game.f_local_bearing, 7.0);
    game.a_observe_bearing();
    assert_eq!(game.f_observed_bearing, 41.0);
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_total, 8.0);
    assert_eq!(game.f_result, "ALT!");
    assert_eq!(game.f_panel.as_ref().unwrap().f_count, 8.0);
    assert_eq!(game.f_optional_total, Some(8.0));
    assert_eq!(game.f_bearing, 41.0);
}}
"#,
        metadata.source
    );
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["total"], 5.0);
    assert_eq!(preview.state()["result"], "BASE!");
    assert_eq!(preview.state()["panel"]["title"], "BASE");
    assert_eq!(preview.state()["optional_total"], 5.0);
    assert_eq!(preview.state()["bearing"], 41.0);
    assert_eq!(preview.state()["local_bearing"], 7.0);
    preview.invoke("observe_bearing", &[]).unwrap();
    assert_eq!(preview.state()["observed_bearing"], 41.0);
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(preview.state()["total"], 8.0);
    assert_eq!(preview.state()["result"], "ALT!");
    assert_eq!(preview.state()["panel"]["count"], 8.0);
    assert_eq!(preview.state()["optional_total"], 8.0);
    assert_eq!(preview.state()["bearing"], 41.0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("locals.rs");
    let binary = dir.path().join("locals");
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
fn dynamic_model_loop_keeps_snapshot_when_callee_resizes_collection() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["shots","next"]
@Logic/game
state:
    shots = []
    next = []
action initialize():
    shots.push({"x":2,"y":0,"model":"red"})
    shots.push({"x":3,"y":0,"model":"red"})
action clear_shots:
    shots = []
action tick():
    local next_shots = []
    for shot in shots:
        shot.x += 1
        call clear_shots
        next_shots.push(shot)
    shots = next_shots
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["shots"].as_array().unwrap().len(), 2);
    assert_eq!(preview.state()["shots"][0]["x"], 3);
    assert_eq!(preview.state()["shots"][1]["x"], 4);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick();
    assert_eq!(game.f_shots.len(), 2);
    assert_eq!(game.f_shots[0].borrow().f_x, 3.0);
    assert_eq!(game.f_shots[1].borrow().f_x, 4.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("collection_snapshot.rs");
    let binary = dir.path().join("collection_snapshot");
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
    let output = Command::new(binary).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_scalar_locals_match_native() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    items = [2,3,4]
    objects = []
    total = 0
    result = ""
action initialize():
    objects.push({"value":5})
    objects.push({"value":7})
action tick(input):
    total = 0
    local outer = 1
    local move = {"target":outer,"label":"GO","active":input.alt}
    move.target += 2
    if move.active:
        move.label = "YES"
    if input.alt:
        local factor = 2
        factor += outer
        total += factor
        if factor > 1:
            let label = "ALT"
            result = label + "!"
    else:
        local factor = 9
        total += factor
        result = "BASE"
    for i in range(0, 3):
        local doubled = i * 2
        doubled += outer
        total += doubled
        local temporary = {"value":i}
        temporary.value += 1
        total += temporary.value
    for item in items:
        local value = item + outer
        total += value
    for object in objects:
        local value = object.value + outer
        match value:
            6:
                total += value
            else:
                total += value
    total += move.target
    if move.active:
        result = move.label
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["total"], 53);
    assert_eq!(preview.state()["result"], "BASE");
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(preview.state()["total"], 47);
    assert_eq!(preview.state()["result"], "YES");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_total, 53.0);
    assert_eq!(game.f_result, "BASE");
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_total, 47.0);
    assert_eq!(game.f_result, "YES");
    assert!(game.f_collection_error.is_none());
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_locals.rs");
    let binary = dir.path().join("nested_locals");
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
fn scalar_match_and_nested_locals_match_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    stage = 2
    result = ""
    count = 0
    numbers = [1,2,3]
action tick(input):
    match stage:
        1, 2:
            local label = "TWO"
            stage = 3
            result = label
        3:
            result = "THREE"
        _:
            result = "OTHER"
    match result:
        "TWO", "THREE":
            result = result + "!"
        else:
            result = "?"
    match 0 / 0:
        0 / 0:
            count += 1
        else:
            count = 99
    for i in range(0, 3):
        match i:
            1:
                stop
            else:
                local add = 2
                count += add
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["result"], "TWO!");
    assert_eq!(preview.state()["count"], 3);
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["result"], "THREE!");
    assert_eq!(preview.state()["count"], 6);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_result, "TWO!");
    assert_eq!(game.f_count, 3.0);
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_result, "THREE!");
    assert_eq!(game.f_count, 6.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("match.rs");
    let binary = dir.path().join("match");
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
fn numeric_string_concatenation_matches_preview() {
    let cases = [
        ("0", "0"),
        ("-0", "0"),
        ("1.25", "1.25"),
        ("0.000001", "0.000001"),
        ("0.0000001", "1e-7"),
        ("100000000000000000000", "100000000000000000000"),
        ("1e21", "1e+21"),
        ("1.2345678901234567", "1.2345678901234567"),
        ("1000000000000000100", "1000000000000000100"),
        ("1e-300", "1e-300"),
        ("1e300", "1e+300"),
        ("(1 / 0)", "Infinity"),
        ("(-1 / 0)", "-Infinity"),
        ("(0 / 0)", "NaN"),
    ];
    let mut rune = String::from("@Logic/game\nstate:\n");
    for i in 0..cases.len() {
        rune.push_str(&format!("    result{i} = \"\"\n"));
    }
    rune.push_str("action tick(input):\n");
    for (i, (number, _)) in cases.iter().enumerate() {
        rune.push_str(&format!(
            "    result{i} = \"[\" + ({number}) + \"]\" + (({number}) + \"!\")\n"
        ));
    }
    let doc = parse_rune(&rune).unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();

    let mut native = format!(
        "{}\nfn main() {{ let mut game = State::default(); game.a_tick(&std::collections::BTreeMap::new());\n",
        metadata.source
    );
    for (i, (_, expected)) in cases.iter().enumerate() {
        let expected = format!("[{expected}]{expected}!");
        assert_eq!(preview.state()[format!("result{i}")], expected);
        native.push_str(&format!("assert_eq!(game.f_result{i}, {expected:?});\n"));
    }
    native.push_str("}\n");

    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-number-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\n",
    )
    .unwrap();
    fs::write(dir.path().join("src/main.rs"), native).unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn string_concatenation_in_nullable_hud_matches_native() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"panel":null}
    title = "VOLT"
    result = ""
action tick(input):
    hud = {"panel":{"title":"PAUSED // " + title,"choices":["RESUME","QUIT"]}}
    if hud.panel != null:
        result = "PAUSED // " + title + "!" + (input.alt ? " YES " : " NO ") + input.alt + " / " + (input.alt + title) + " / " + (1 + title)
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(
        preview.state()["result"],
        "PAUSED // VOLT! NO false / falseVOLT / 1VOLT"
    );
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(
        preview.state()["result"],
        "PAUSED // VOLT! YES true / trueVOLT / 1VOLT"
    );
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_result, "PAUSED // VOLT! NO false / falseVOLT / 1VOLT");
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_result, "PAUSED // VOLT! YES true / trueVOLT / 1VOLT");
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-string-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nryu-js = \"1\"\n",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["run", "--quiet", "--offline"])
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
fn nullable_record_infers_matching_conditional_structures() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"panel":null}
    enabled = false
    alternate = false
action update():
    hud.panel = {"choices":enabled ? ["first", "second"] : alternate ? ["other", "last"] : ["only", "default"], "detail":enabled ? {"label":"yes"} : {"label":"no"}}
action enable():
    enabled = true
action alternate():
    alternate = true
action lazy():
    hud.panel = {"choices":enabled ? ["safe", "ok"] : [["bad"][9], "fail"], "detail":{"label":"safe"}}
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(
        preview.state()["hud"]["panel"]["choices"],
        serde_json::json!(["only", "default"])
    );
    preview.invoke("alternate", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["choices"][0], "other");
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["detail"]["label"], "yes");
    preview.invoke("lazy", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["choices"][0], "safe");
    let (mut failing_preview, _) = Interpreter::new(&doc, "game").unwrap();
    failing_preview.invoke("update", &[]).unwrap();
    assert!(failing_preview.invoke("lazy", &[]).is_err());
    assert_eq!(
        failing_preview.state()["hud"]["panel"]["choices"][0],
        "only"
    );
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_update();
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_choices.0, "only");
    game.a_alternate(); game.a_update();
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_choices.0, "other");
    game.a_enable(); game.a_update();
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_detail.f_label, "yes");
    game.a_lazy();
    assert!(game.f_collection_error.is_none());
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_choices.0, "safe");
    let mut failing = State::default();
    failing.a_update(); failing.a_lazy();
    assert!(failing.f_collection_error.as_ref().unwrap().contains("invalid index 9"));
    assert_eq!(failing.f_hud.f_panel.as_ref().unwrap().f_choices.0, "only");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("conditional_structured_schema.rs");
    let binary = dir.path().join("conditional_structured_schema");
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
fn nullable_record_conditional_structures_reject_incompatible_shapes() {
    for expression in [
        r#"true ? ["one"] : [1]"#,
        r#"true ? {"value":1} : {"other":1}"#,
        r#"true ? ["one"] : "one""#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    panel = null
action update():
    panel = {{"value":{expression}}}
"#
        ))
        .unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(
            format!("{error:#}").contains("matching fixed shapes"),
            "{error:#}"
        );
    }
}

#[test]
fn variable_nested_string_array_rejects_over_capacity_local_transfer() {
    let within_limit = std::iter::repeat(r#""item""#)
        .take(1024)
        .collect::<Vec<_>>()
        .join(",");
    let valid = parse_rune(&format!(
        r#"
@Logic/game
state:
    panel = null
    ready = false
action initialize():
    panel = {{"items":ready ? ["a", "b"] : ["a"]}}
action fill():
    local choices = ready ? [] : [{within_limit}]
    panel = {{"items":choices}}
"#
    ))
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&valid, "game").unwrap();
    preview.invoke("fill", &[]).unwrap();
    assert_eq!(
        preview.state()["panel"]["items"].as_array().unwrap().len(),
        1024
    );
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_fill(); assert!(game.f_collection_error.is_none());
    assert_eq!(game.f_panel.as_ref().unwrap().f_items.len(), 1024);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("variable_array_capacity_valid.rs");
    let binary = dir.path().join("variable_array_capacity_valid");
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

    let items = std::iter::repeat(r#""item""#)
        .take(1025)
        .collect::<Vec<_>>()
        .join(",");
    let doc = parse_rune(&format!(
        r#"
@Logic/game
state:
    panel = null
    ready = false
action initialize():
    panel = {{"items":ready ? ["a", "b"] : ["a"]}}
action overflow():
    local choices = ready ? [] : [{items}]
    panel = {{"items":choices}}
"#
    ))
    .unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(format!("{error:#}").contains("capacity 1024"));
}

#[test]
fn top_level_nullable_record_infers_variable_local_arrays() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    panel = null
    ready = false
    count = 0
action a_fixed():
    panel = {"choices":["fixed"], "actions":[{"action":"fixed"}]}
action update():
    local choices = ready ? ["enter", "select"] : ["select"]
    local actions = ready ? [{"action":"enter"}, {"action":"select"}] : [{"action":"select"}]
    panel = {"choices":choices, "actions":actions}
action measure():
    count = len(panel.choices) + len(panel.actions)
action enable():
    ready = true
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_update(); game.a_measure(); assert_eq!(game.f_count, 2.0);
    game.a_enable(); game.a_update(); game.a_measure(); assert_eq!(game.f_count, 4.0);
    assert_eq!(game.f_panel.as_ref().unwrap().f_actions[1].f_action, "select");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("top_level_variable_arrays.rs");
    let binary = dir.path().join("top_level_variable_arrays");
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
fn variable_nested_record_array_preserves_literal_field_order() {
    let doc = parse_rune(r#"
@Logic/game
state:
    panel = null
    ready = false
action update():
    panel = {"items":ready ? [{"z":["bad"][9], "a":["bad"][8]}, {"z":"safe", "a":"safe"}] : [{"z":"safe", "a":"safe"}]}
action enable():
    ready = true
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("enable", &[]).unwrap();
    assert!(preview.invoke("update", &[]).is_err());
    assert_eq!(preview.state()["panel"]["items"][0]["z"], "safe");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_update(); game.a_enable(); game.a_update();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index 9"));
    assert_eq!(game.f_panel.as_ref().unwrap().f_items[0].f_z, "safe");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("variable_array_field_order.rs");
    let binary = dir.path().join("variable_array_field_order");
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
fn conditional_nested_record_arrays_preserve_lengths_and_local_values() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"panel":null}
    ready = false
    clear = false
    count = 0
    label = ""
    absent = false
action a_fixed():
    hud.panel = {"actions":[{"action":"fixed", "priority":0, "active":true}]}
action update():
    local options = ready ? [{"action":"start", "priority":1, "active":true}, {"action":"open", "priority":2, "active":false}] : clear ? [] : [{"action":"open", "priority":2, "active":false}]
    hud.panel = {"actions":options}
    if options.length > 0:
        label = options[0].action
action literal():
    hud.panel.actions = ready ? [{"action":"one", "priority":3, "active":true}, {"action":"two", "priority":4, "active":false}] : []
action measure():
    if hud.panel.actions.length != null:
        count = hud.panel.actions.length + len(hud.panel.actions)
action enable():
    ready = true
action empty():
    ready = false
    clear = true
action reset():
    hud.panel = null
action check_absent():
    absent = hud.panel.actions.length == null
action bad_len():
    count = len(hud.panel.actions)
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["label"], "open");
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    assert_eq!(
        preview.state()["hud"]["panel"]["actions"][1]["action"],
        "open"
    );
    preview.invoke("literal", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["actions"][0]["priority"], 3);
    preview.invoke("empty", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("reset", &[]).unwrap();
    assert!(preview.invoke("bad_len", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_check_absent(); assert!(game.f_absent);
    game.a_update(); game.a_measure();
    assert_eq!(game.f_count, 2.0); assert_eq!(game.f_label, "open");
    game.a_enable(); game.a_update(); game.a_measure();
    assert_eq!(game.f_count, 4.0);
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_actions[1].f_action, "open");
    game.a_literal();
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_actions[0].f_priority, 3.0);
    game.a_empty(); game.a_update(); game.a_measure(); assert_eq!(game.f_count, 0.0);
    game.a_reset(); game.a_bad_len();
    assert!(game.f_collection_error.as_ref().unwrap().contains("hud.panel is null"));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("variable_nested_records.rs");
    let binary = dir.path().join("variable_nested_records");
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
fn variable_nested_arrays_reject_unsupported_aliases_and_indexing() {
    for (field, invalid) in [
        (
            r#"true ? ["a", "b"] : ["a"]"#,
            "local alias = hud.panel.values",
        ),
        (
            r#"true ? ["a", "b"] : ["a"]"#,
            "result = hud.panel.values[0]",
        ),
        (
            r#"true ? ["a", "b"] : ["a"]"#,
            r#"hud.panel.values[0] = "changed""#,
        ),
        (
            r#"true ? [{"action":"a"}, {"action":"b"}] : [{"action":"a"}]"#,
            "result = hud.panel.values[0].action",
        ),
        (
            r#"true ? [{"action":"a"}, {"action":"b"}] : [{"action":"a"}]"#,
            r#"hud.panel.values[0].action = "changed""#,
        ),
        (
            r#"true ? [{"action":"a"}, {"action":"b"}] : [{"action":"a"}]"#,
            r#"hud.panel.values = [{"other":"a"}]"#,
        ),
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"panel":null}}
    result = ""
action initialize():
    hud.panel = {{"values":{field}}}
action invalid():
    {invalid}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn local_records_with_literal_arrays_support_replacement_and_lengths() {
    let doc = parse_rune(r#"
@Logic/game
state:
    count = 0
    ready = false
action update():
    local panel = {"title":"ready","choices":["one"],"actions":[{"action":"first"}]}
    if ready:
        panel = {"title":"open","choices":["one","two"],"actions":[{"action":"first"},{"action":"second"}]}
    count = panel.choices.length + panel.actions.length
action enable():
    ready = true
action clear():
    local panel = {"title":"ready","choices":["one"],"actions":[{"action":"first"}]}
    panel.choices = []
    panel.actions = []
    count = panel.choices.length + len(panel.actions)
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    preview.invoke("clear", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_update(); assert_eq!(game.f_count, 2.0);
    game.a_enable(); game.a_update(); assert_eq!(game.f_count, 4.0);
    game.a_clear(); assert_eq!(game.f_count, 0.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local_record_arrays.rs");
    let binary = dir.path().join("local_record_arrays");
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
fn local_record_literal_arrays_reject_invalid_shapes_and_escapes() {
    for action in [
        r#"panel = {"choices":["two"],"actions":[{"action":3}]}"#,
        r#"panel = {"choices":["two"],"actions":[{"other":"bad"}]}"#,
        r#"panel.choices.push("two")"#,
        r#"local alias = panel.choices"#,
        r#"result = panel.choices[0]"#,
        r#"local alias = panel.actions"#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    result = ""
action update():
    local panel = {{"choices":["one"],"actions":[{{"action":"first"}}]}}
    {action}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn local_record_literal_arrays_enforce_capacity_and_nonempty_initialization() {
    let make_doc = |field: &str| {
        parse_rune(&format!(
            r#"
@Logic/game
state:
    count = 0
action update():
    local panel = {{"choices":{field}}}
    count = panel.choices.length
"#
        ))
        .unwrap()
    };
    assert!(native_logic::compile_metadata(&make_doc("[]"), "game").is_err());
    let items = std::iter::repeat(r#""x""#)
        .take(1024)
        .collect::<Vec<_>>()
        .join(",");
    assert!(native_logic::compile_metadata(&make_doc(&format!("[{items}]")), "game").is_ok());
    assert!(
        native_logic::compile_metadata(&make_doc(&format!("[{items},\"x\"]")), "game").is_err()
    );
}

#[test]
fn nullable_record_arrays_infer_lengths_across_replacements() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"panel":null}
    count = 0
    ready = false
action a_one():
    hud = {"panel":{"title":"one","choices":["one"],"actions":[{"action":"first"}]}}
action b_two():
    hud = {"panel":{"title":"two","choices":["one","two"],"actions":[{"action":"first"},{"action":"second"}]}}
action c_empty():
    hud = {"panel":{"title":"empty","choices":[],"actions":[]}}
action choose():
    if ready:
        hud = {"panel":{"title":"branch","choices":["a","b","c"],"actions":[{"action":"go"}]}}
    else:
        hud = {"panel":{"title":"branch","choices":["a"],"actions":[{"action":"go"},{"action":"back"}]}}
action measure():
    count = len(hud.panel.choices) + len(hud.panel.actions)
action enable():
    ready = true
action fail():
    hud = {"panel":{"title":"bad","choices":[["bad"][9]],"actions":[{"action":"first"}]}}
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    for (action, expected) in [("a_one", 2), ("b_two", 4), ("c_empty", 0), ("choose", 3)] {
        preview.invoke(action, &[]).unwrap();
        preview.invoke("measure", &[]).unwrap();
        assert_eq!(preview.state()["count"], expected);
    }
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("choose", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["panel"]["title"], "branch");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_a_one(); game.a_measure(); assert_eq!(game.f_count, 2.0);
    game.a_b_two(); game.a_measure(); assert_eq!(game.f_count, 4.0);
    game.a_c_empty(); game.a_measure(); assert_eq!(game.f_count, 0.0);
    game.a_choose(); game.a_measure(); assert_eq!(game.f_count, 3.0);
    game.a_enable(); game.a_choose(); game.a_measure(); assert_eq!(game.f_count, 4.0);
    game.a_fail(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_title, "branch");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("merged_nullable_arrays.rs");
    let binary = dir.path().join("merged_nullable_arrays");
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
fn nullable_record_array_replacements_reject_incompatible_shapes() {
    for expression in [
        r#"{"title":"bad","choices":[1,2],"actions":[{"action":"go"}]}"#,
        r#"{"title":"bad","choices":["ok"],"actions":[{"action":1}]}"#,
        r#"{"title":"bad","choices":["ok"],"actions":[{"other":"go"}]}"#,
        r#"{"title":"bad","choices":["ok"],"actions":[{"action":"go","extra":true}]}"#,
    ] {
        let doc = parse_rune(&format!(r#"
@Logic/game
state:
    hud = {{"panel":null}}
action a_one():
    hud = {{"panel":{{"title":"one","choices":["a"],"actions":[{{"action":"go"}}]}}}}
action b_two():
    hud = {{"panel":{{"title":"two","choices":["a","b"],"actions":[{{"action":"go"}},{{"action":"back"}}]}}}}
action invalid():
    hud = {{"panel":{expression}}}
"#)).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{expression}"
        );
    }
}

#[test]
fn nullable_record_array_inference_handles_empty_first_literal_and_capacity() {
    let make_doc = |items: &str| {
        parse_rune(&format!(
            r#"
@Logic/game
state:
    panel = null
    count = 0
action a_empty():
    panel = {{"choices":[]}}
action b_populated():
    panel = {{"choices":[{items}]}}
action measure():
    count = len(panel.choices)
"#
        ))
        .unwrap()
    };
    let one = make_doc(r#""start""#);
    let (mut preview, _) = Interpreter::new(&one, "game").unwrap();
    preview.invoke("a_empty", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("b_populated", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    let items = std::iter::repeat(r#""x""#)
        .take(1024)
        .collect::<Vec<_>>()
        .join(",");
    assert!(native_logic::compile_metadata(&make_doc(&items), "game").is_ok());
    assert!(native_logic::compile_metadata(&make_doc(&format!("{items},\"x\"")), "game").is_err());
}

#[test]
fn nullable_records_accept_exclusive_local_record_transfer() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"panel":null}
    ready = false
    count = 0
action a_template():
    hud = {"panel":{"title":"ready","choices":["one"],"actions":[{"action":"first"}]}}
action b_template():
    hud = {"panel":{"title":"ready","choices":["one","two"],"actions":[{"action":"first"},{"action":"second"}]}}
action show():
    title_panel = {"title":"ready","choices":["one"],"actions":[{"action":"first"}]}
    if ready:
        title_panel = {"title":"open","choices":["one","two"],"actions":[{"action":"first"},{"action":"second"}]}
    hud = {"panel":title_panel}
action direct():
    local direct_panel = {"title":"direct","choices":["one"],"actions":[{"action":"first"}]}
    hud.panel = direct_panel
action measure():
    count = len(hud.panel.choices) + len(hud.panel.actions)
action enable():
    ready = true
action clear():
    hud.panel = null
"#).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("show", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("show", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    assert_eq!(preview.state()["hud"]["panel"]["title"], "open");
    preview.invoke("direct", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["title"], "direct");
    preview.invoke("clear", &[]).unwrap();
    assert!(preview.state()["hud"]["panel"].is_null());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_show(); game.a_measure(); assert_eq!(game.f_count, 2.0);
    game.a_enable(); game.a_show(); game.a_measure(); assert_eq!(game.f_count, 4.0);
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_title, "open");
    game.a_direct(); assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_title, "direct");
    game.a_clear(); assert!(game.f_hud.f_panel.is_none());
    assert!(game.f_collection_error.is_none());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local_record_transfer.rs");
    let binary = dir.path().join("local_record_transfer");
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
fn nullable_record_local_transfer_rejects_aliases_and_later_use() {
    for (before, assignment, after) in [
        ("local alias = panel", "hud = {\"panel\":panel}", ""),
        ("", "hud = {\"panel\":panel}", "count = panel.choices.length"),
        ("", "hud = {\"panel\":panel}", "panel = {\"title\":\"later\",\"choices\":[\"one\"],\"actions\":[{\"action\":\"first\"}]}"),
        ("", "hud = {\"panel\":panel,\"other\":panel}", ""),
        ("call read panel", "hud = {\"panel\":panel}", ""),
    ] {
        let doc = parse_rune(&format!(r#"
@Logic/game
state:
    hud = {{"panel":null}}
    count = 0
action template():
    hud = {{"panel":{{"title":"ready","choices":["one"],"actions":[{{"action":"first"}}]}}}}
action show():
    local panel = {{"title":"ready","choices":["one"],"actions":[{{"action":"first"}}]}}
    {before}
    {assignment}
    {after}
action read(item):
    count = 1
"#)).unwrap();
        assert!(native_logic::compile_metadata(&doc, "game").is_err(), "{before} {assignment} {after}");
    }
}

#[test]
fn nullable_record_local_transfer_preserves_failed_replacement() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"panel":null,"message":"original"}
action template():
    hud = {"panel":{"title":"template","choices":["one"]},"message":"template"}
action fail():
    local panel = {"title":"new","choices":["one"]}
    hud = {"panel":panel,"message":["bad"][9]}
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["message"], "original");
    assert!(preview.state()["hud"]["panel"].is_null());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_fail();
    assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_message, "original");
    assert!(game.f_hud.f_panel.is_none());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("local_transfer_failure.rs");
    let binary = dir.path().join("local_transfer_failure");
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
fn conditional_nested_string_arrays_preserve_lengths() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"panel":null}
    ready = false
    empty = false
    count = 0
    absent = false
action update():
    hud.panel = {"choices":ready ? ["enter", "select"] : empty ? [] : ["select"]}
action a_fixed():
    hud.panel = {"choices":["fixed", "length"]}
action measure():
    if hud.panel.choices.length != null:
        count = hud.panel.choices.length + len(hud.panel.choices)
action enable():
    ready = true
action make_empty():
    ready = false
    empty = true
action clear():
    hud.panel = null
action check_absent():
    absent = hud.panel.choices.length == null
action bad_len():
    count = len(hud.panel.choices)
action replace():
    hud.panel.choices = ready ? ["a", "b", "c"] : []
action lazy():
    hud.panel = {"choices":ready ? ["safe", "ok"] : [["bad"][9]]}
action from_local():
    local choices = ready ? ["local", "two"] : ["local"]
    hud.panel = {"choices":choices}
    hud.panel.choices = []
    count = choices.length
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("enable", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    preview.invoke("replace", &[]).unwrap();
    assert_eq!(
        preview.state()["hud"]["panel"]["choices"],
        serde_json::json!(["a", "b", "c"])
    );
    preview.invoke("lazy", &[]).unwrap();
    preview.invoke("from_local", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(
        preview.state()["hud"]["panel"]["choices"],
        serde_json::json!([])
    );
    preview.invoke("make_empty", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    preview.invoke("measure", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("clear", &[]).unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.invoke("bad_len", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_check_absent(); assert!(game.f_absent);
    game.a_update(); game.a_measure(); assert_eq!(game.f_count, 2.0);
    game.a_enable(); game.a_update(); game.a_measure(); assert_eq!(game.f_count, 4.0);
    game.a_replace(); assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_choices, ["a", "b", "c"]);
    game.a_lazy(); assert!(game.f_collection_error.is_none());
    game.a_from_local(); assert_eq!(game.f_count, 2.0);
    assert!(game.f_hud.f_panel.as_ref().unwrap().f_choices.is_empty());
    game.a_make_empty(); game.a_update(); game.a_measure(); assert_eq!(game.f_count, 0.0);
    game.a_clear(); game.a_check_absent(); assert!(game.f_absent);
    game.a_bad_len(); assert!(game.f_collection_error.as_ref().unwrap().contains("hud.panel is null"));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("variable_nested_strings.rs");
    let binary = dir.path().join("variable_nested_strings");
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
fn nullable_record_fixed_array_lengths_match_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"panel":null}
    absent = false
    result = 0
    empty = 1
action init():
    hud.panel = {"choices":["one","two"], "groups":[{"items":["x"]}], "empty":[]}
action inspect():
    if hud.panel.choices.length != null:
        result = hud.panel.choices.length + len(hud.panel.groups[0].items)
        empty = len(hud.panel.empty)
        if hud.panel.choices.length == 2:
            absent = false
action clear():
    hud.panel = null
action check_absent():
    absent = hud.panel.choices.length == null
action bad_len():
    result = len(hud.panel.choices)
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("init", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["result"], 3);
    assert_eq!(preview.state()["empty"], 0);
    assert_eq!(preview.state()["absent"], false);
    preview.invoke("clear", &[]).unwrap();
    preview.invoke("check_absent", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.invoke("bad_len", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_check_absent(); assert!(game.f_absent);
    game.a_init(); game.a_inspect();
    assert_eq!(game.f_result, 3.0); assert_eq!(game.f_empty, 0.0); assert!(!game.f_absent);
    game.a_clear(); game.a_check_absent(); assert!(game.f_absent);
    game.a_bad_len();
    assert!(game.f_collection_error.as_ref().unwrap().contains("hud.panel is null"));
    assert_eq!(game.f_result, 3.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nullable_array_length.rs");
    let binary = dir.path().join("nullable_array_length");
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
fn nullable_records_support_nested_arrays_and_records() {
    let doc = parse_rune(r#"
@Logic/game
state:
    hud = {"panel":null}
    screen = null
    checks = 0
action tick(input):
    screen = {"items":["one","two"],"settings":{"active":true},"wide":[0,1,2,3,4,5,6,7,8,9,10,11,12]}
    hud = {"panel":input.hide ? null : {"title":"paused","choices":["one","two"],"actions":[{"action":"resume"},{"action":"quit"}]}}
    if hud.panel != null:
        if hud.panel.choices[0] == "one" && hud.panel.actions[1].action == "quit":
            checks += 1
        hud.panel.actions[0].action = "continue"
action clear():
    hud.panel = null
"#).unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["checks"], 1);
    assert_eq!(preview.state()["screen"]["settings"]["active"], true);
    assert_eq!(
        preview.state()["hud"]["panel"]["actions"][0]["action"],
        "continue"
    );
    preview.invoke("clear", &[]).unwrap();
    assert!(preview.state()["hud"]["panel"].is_null());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_checks, 1.0);
    assert_eq!(game.f_screen.as_ref().unwrap().f_items.1, "two");
    assert!(game.f_screen.as_ref().unwrap().f_settings.f_active);
    assert_eq!(game.f_screen.as_ref().unwrap().f_wide.12, 12.0);
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_actions.0.f_action, "continue");
    game.a_clear();
    assert!(game.f_hud.f_panel.is_none());
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable_structured.rs");
    let binary = dir.path().join("nullable_structured");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn nested_nullable_records_match_native_and_parent_replacements() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"ready","panel":null}
    checks = 0
action tick(input):
    if hud.panel == null:
        checks += 1
    hud = {"title":"paused","panel":input.hide ? null : {"title":"menu","selected":1,"active":true}}
    if hud.panel != null:
        hud.panel.selected += 1
        if hud.panel.title == "menu" && hud.panel.active:
            checks += 1
action clear():
    hud.panel = null
action missing():
    hud.panel.selected = 9
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["selected"], 2);
    assert_eq!(preview.state()["checks"], 2);
    preview.invoke("clear", &[]).unwrap();
    assert!(preview.state()["hud"]["panel"].is_null());
    preview
        .tick(&BTreeMap::from([(String::from("hide"), true)]))
        .unwrap();
    assert!(preview.state()["hud"]["panel"].is_null());
    assert_eq!(preview.state()["checks"], 3);
    assert!(preview.invoke("missing", &[]).is_err());
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().f_selected, 2.0);
    assert_eq!(game.f_checks, 2.0);
    game.a_clear();
    assert!(game.f_hud.f_panel.is_none());
    game.a_tick(&std::collections::BTreeMap::from([(String::from("hide"), true)]));
    assert!(game.f_hud.f_panel.is_none());
    assert_eq!(game.f_checks, 3.0);
    game.a_missing();
    assert!(game.f_collection_error.as_ref().unwrap().contains("hud.panel is null"));
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_nullable.rs");
    let binary = dir.path().join("nested_nullable");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn whole_record_replacements_match_native_and_preserve_nested_shapes() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"title":"old","meters":[],"panel":{"selected":0,"choices":["one","two"]}}
    index = 2
    values = [10,20]
action tick(input):
    values = input.alt ? [values[1],values[0]] : [values[0],values[1]]
    hud = {"title":input.alt ? "alternate" : hud.title,"meters":[],"panel":{"selected":hud.panel.selected + 1,"choices":["resume, now","quit: later"]}}
    hud.panel = input.alt ? {"selected":4,"choices":["a","b"]} : {"selected":2,"choices":["c","d"]}
action fail():
    hud = {"title":"changed","meters":[],"panel":{"selected":values[index],"choices":["x","y"]}}
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["hud"]["title"], "old");
    assert_eq!(game.state()["hud"]["panel"]["selected"], 2);
    game.tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(game.state()["hud"]["title"], "alternate");
    assert_eq!(game.state()["hud"]["panel"]["selected"], 4);
    assert_eq!(game.state()["values"], serde_json::json!([20, 10]));
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_hud.f_title, "old");
    assert_eq!(game.f_hud.f_panel.f_selected, 2.0);
    assert_eq!(game.f_hud.f_panel.f_choices.0, "c");
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_hud.f_title, "alternate");
    assert_eq!(game.f_hud.f_panel.f_selected, 4.0);
    assert_eq!(game.f_values, (20.0, 10.0));
    game.a_fail();
    assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_title, "alternate");
    assert_eq!(game.f_hud.f_panel.f_selected, 4.0);
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record_updates.rs");
    let binary = dir.path().join("record_updates");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn implicit_flat_records_match_native_across_actions() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    camera = {"x":10,"y":3,"pitch":5}
    result = 0
    ready = false
action before():
    ready = snapshot == null
    ready = ready && !(snapshot.x + 1 > 0)
action invalid():
    snapshot.x = 2
action capture():
    local offset = 2
    snapshot = {"x":camera.x + offset,"y":camera.y,"pitch":camera.pitch,"label":"start","live":true}
action shift(target):
    target.y += 1
action update():
    local saved = snapshot
    saved.x += 3
    call shift saved
    camera.x = snapshot.x + (20 - snapshot.x) * 0.5
    result = snapshot.x + snapshot.y
    if snapshot.live && snapshot.label == "start":
        result += 1
action recapture():
    snapshot = {"x":camera.x,"y":camera.y,"pitch":camera.pitch,"label":"end","live":false}
"#,
    )
    .unwrap();
    let (mut preview, metadata) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.state().get("snapshot").is_none());
    let (mut invalid, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(invalid.invoke("invalid", &[]).is_err());
    preview.invoke("before", &[]).unwrap();
    assert_eq!(preview.state()["ready"], true);
    preview.invoke("capture", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["snapshot"]["x"], 15);
    assert_eq!(preview.state()["camera"]["x"], 17.5);
    assert_eq!(preview.state()["result"], 20);
    preview.invoke("recapture", &[]).unwrap();
    assert_eq!(preview.state()["snapshot"]["x"], 17.5);
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_snapshot.is_none());
    let mut invalid = State::default();
    invalid.a_invalid();
    assert!(invalid.f_collection_error.as_deref().unwrap().contains("snapshot"));
    game.a_before();
    assert!(game.f_ready);
    game.a_capture();
    game.a_update();
    assert_eq!(game.f_snapshot.as_ref().unwrap().f_x, 15.0);
    assert_eq!(game.f_camera.f_x, 17.5);
    assert_eq!(game.f_result, 20.0);
    game.a_recapture();
    assert_eq!(game.f_snapshot.as_ref().unwrap().f_x, 17.5);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("implicit_record.rs");
    let binary = dir.path().join("implicit_record");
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
fn nullable_records_match_native_values_and_mutations() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    weapon = null
    total = 0
action initialize():
    if weapon == null:
        total += 1
    if weapon.sprite != "buster" && !weapon.visible:
        total += 1
action tick(input):
    weapon = input.hide ? null : {"sprite":"buster","x":58,"visible":true}
    if weapon != null:
        weapon.x += 2
        if weapon.sprite == "buster" && weapon.visible && weapon.x == 60:
            total += 1
        weapon.sprite = "ready"
        weapon.visible = false
action clear():
    weapon = null
action missing():
    weapon.x = 1
@Scene/demo
logic = game
controls = demo
@Controls/demo
keys:
    KeyH -> hide
commands:
    Enter -> clear
    KeyM -> missing
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.invoke("initialize", &[]).unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["weapon"]["x"], 60);
    assert_eq!(game.state()["weapon"]["sprite"], "ready");
    assert_eq!(game.state()["weapon"]["visible"], false);
    assert_eq!(game.state()["total"], 3);
    game.tick(&BTreeMap::from([(String::from("hide"), true)]))
        .unwrap();
    assert!(game.state()["weapon"].is_null());
    let scene = rune_runtime::apps::guppie::native_scene::compile(
        &doc,
        doc.sections
            .iter()
            .find(|section| section.path == ["Scene", "demo"])
            .unwrap(),
        &metadata,
    )
    .unwrap();
    let source = format!(
        r#"
{}
mod lifecycle {{
    pub trait Game {{
        type Error;
        fn initialize(&mut self) -> Result<(), Self::Error>;
        fn tick(&mut self, input: &std::collections::BTreeMap<String, bool>) -> Result<(), Self::Error>;
        fn command(&mut self, name: &str) -> Result<(), Self::Error>;
        fn drain_audio_events(&mut self) -> Vec<String>;
    }}
}}
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_weapon.as_ref().unwrap().f_x, 60.0);
    assert_eq!(game.f_weapon.as_ref().unwrap().f_sprite, "ready");
    assert!(!game.f_weapon.as_ref().unwrap().f_visible);
    assert_eq!(game.f_total, 3.0);
    game.a_tick(&std::collections::BTreeMap::from([(String::from("hide"), true)]));
    assert!(game.f_weapon.is_none());
    game.a_tick(&std::collections::BTreeMap::new());
    game.a_clear();
    assert!(game.f_weapon.is_none());
    game.a_missing();
    assert!(game.f_collection_error.as_ref().unwrap().contains("nullable record weapon is null"));
    assert!(lifecycle::Game::command(&mut State::default(), "missing")
        .unwrap_err().contains("nullable record weapon is null"));
}}
"#,
        metadata.source, scene.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable_records.rs");
    let binary = dir.path().join("nullable_records");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn computed_keys_on_identifier_records_match_native_and_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    campaign = {"weapons":{"volt":false,"cryo":false},"defeated":{"01":false}}
    stages = []
    selected = 0
    ready = false
    label = "campaign.weapons[ is only text"
action setup():
    stages.push({"unlocks":"volt"})
    stages.push({"unlocks":"nova"})
action unlock():
    local stage = stages[selected]
    campaign.weapons[stage.unlocks] = true
    ready = campaign.weapons.volt == true
action choose_next():
    selected = 1
action named():
    campaign.weapons.cryo = true
action reset():
    campaign = {"weapons":{"volt":false,"cryo":false},"defeated":{"01":false}}
action clear_weapons():
    campaign.weapons = {}
action check_missing():
    ready = campaign.weapons.volt == false
action special():
    campaign.weapons = {"volt":false,"other:key":true}
    ready = campaign.weapons["other:key"] == true
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(
        compiled.map_types.get("campaign.weapons"),
        Some(&native_logic::Type::Bool)
    );
    preview.invoke("setup", &[]).unwrap();
    preview.invoke("unlock", &[]).unwrap();
    assert_eq!(preview.state()["campaign"]["weapons"]["volt"], true);
    assert_eq!(preview.state()["ready"], true);
    preview.invoke("choose_next", &[]).unwrap();
    preview.invoke("unlock", &[]).unwrap();
    preview.invoke("named", &[]).unwrap();
    assert_eq!(preview.state()["campaign"]["weapons"]["nova"], true);
    assert_eq!(preview.state()["campaign"]["weapons"]["cryo"], true);
    preview.invoke("reset", &[]).unwrap();
    assert!(preview.state()["campaign"]["weapons"].get("nova").is_none());
    preview.invoke("clear_weapons", &[]).unwrap();
    preview.invoke("check_missing", &[]).unwrap();
    assert_eq!(preview.state()["ready"], false);
    preview.invoke("special", &[]).unwrap();
    assert_eq!(preview.state()["ready"], true);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_setup();
    game.a_unlock();
    assert_eq!(game.f_campaign.f_weapons.get("volt"), Some(&true));
    assert!(game.f_ready);
    game.a_choose_next();
    game.a_unlock();
    game.a_named();
    assert_eq!(game.f_campaign.f_weapons.get("nova"), Some(&true));
    assert_eq!(game.f_campaign.f_weapons.get("cryo"), Some(&true));
    game.a_reset();
    assert_eq!(game.f_campaign.f_weapons.get("nova"), None);
    assert_eq!(game.f_campaign.f_defeated.get("01"), Some(&false));
    game.a_clear_weapons();
    game.a_check_missing();
    assert!(!game.f_ready);
    game.a_special();
    assert!(game.f_ready);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("computed_map.rs");
    let binary = dir.path().join("computed_map");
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
fn computed_map_assignment_checks_value_before_key_and_does_not_mutate_on_error() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    flags = {"volt":false}
    stages = [{"key":"volt"}]
    values = [true]
    bad_key = 3
    bad_value = 4
    after = false
action run():
    flags[stages[bad_key].key] = values[bad_value]
    after = true
action bad_key_only():
    flags[stages[bad_key].key] = true
    after = true
action skip():
    if false:
        flags[stages[bad_key].key] = values[bad_value]
    after = true
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("skip", &[]).unwrap();
    assert_eq!(preview.state()["after"], true);
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    let error = preview.invoke("run", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("values"), "{error:#}");
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    let error = preview.invoke("bad_key_only", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("stages"), "{error:#}");

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_skip();
    assert!(game.f_after);
    assert!(game.f_collection_error.is_none());
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.as_ref().unwrap().contains("values"));
    assert_eq!(game.f_flags.get("volt"), Some(&false));
    assert!(!game.f_after);
    let mut game = State::default();
    game.a_bad_key_only();
    assert!(game.f_collection_error.as_ref().unwrap().contains("stages"));
    assert_eq!(game.f_flags.get("volt"), Some(&false));
    assert!(!game.f_after);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("computed_map_error.rs");
    let binary = dir.path().join("computed_map_error");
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
fn computed_maps_support_numeric_and_string_values() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    scores = {"first":1}
    names = {"first":"one"}
    key = "second"
    total = 0
    title = ""
action run():
    scores[key] = 4
    names[key] = "two"
    scores.first = scores[key] + 1
    names.first = names[key]
    total = scores.first
    title = names.first
"#,
    )
    .unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("run", &[]).unwrap();
    assert_eq!(preview.state()["total"], 5);
    assert_eq!(preview.state()["title"], "two");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_run();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_total, 5.0);
    assert_eq!(game.f_title, "two");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("computed_scalar_maps.rs");
    let binary = dir.path().join("computed_scalar_maps");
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
fn computed_key_map_rejects_mixed_values_and_wrong_key_types() {
    for (object, statement) in [
        (r#"{"volt":false,"count":1}"#, "flags[key] = true"),
        (r#"{"volt":false}"#, "flags[1] = true"),
        (r#"{"volt":false}"#, "flags[key] = 3"),
        (r#"{"volt":false}"#, "flags[key] += 1"),
        (r#"{"volt":false}"#, r#"flags = {"volt":1}"#),
        (r#"{"volt":false}"#, r#"flags = {"volt":true,"volt":false}"#),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    flags = {object}\n    key = \"volt\"\naction infer_map():\n    flags[key] = true\naction run():\n    {statement}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn indexed_paths_inside_string_literals_do_not_change_record_inference() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    record = {"value":1}
    text = ""
action run():
    text = "record[not a lookup]"
    record.value = 2
"#,
    )
    .unwrap();
    let (_, compiled) = Interpreter::new(&doc, "game").unwrap();
    assert!(!compiled.map_types.contains_key("record"));
    assert_eq!(
        compiled.state.get("record.value"),
        Some(&native_logic::Type::Number)
    );
}

#[test]
fn string_keyed_map_lookup_and_assignment_work_in_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    campaign = {"defeated":{"01":false,"02":false}}
    stages = [{"code":"02"}]
    matches_false = 0
action tick(input):
    if campaign.defeated[stages[0].code] == false:
        matches_false += 1
    if campaign.defeated[stages[0].code] != true:
        campaign.defeated[stages[0].code] = true
action set_missing():
    stages[0].code = "99"
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(
        metadata.map_types.get("campaign.defeated"),
        Some(&rune_runtime::apps::guppie::native_logic::Type::Bool)
    );
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["campaign"]["defeated"]["02"], true);
    assert_eq!(game.state()["matches_false"], 1);
    game.invoke("set_missing", &[]).unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["matches_false"], 1);
    assert_eq!(game.state()["campaign"]["defeated"]["99"], true);
}

const COMPUTED_ARRAYS: &str = r#"
@Logic/game
state:
    items = [{"x":2},{"x":4},{"x":6}]
    values = [10,20,30]
    index = 1
    result = 0
action tick(input):
    items[index].x = items[index - 1].x + values[index]
    values[index + 1] = items[index].x
    values[index + 1] += 3
    result = values[index + 1]
action bad():
    result = values[index]
action bad_write():
    items[index].x = 99
action bad_call():
    call bad
    result = 123
action set_negative():
    index = -1
action set_fraction():
    index = 0.5
action set_large():
    index = 3
"#;

#[test]
fn nested_fixed_arrays_and_empty_record_arrays_match_native() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"meters":[],"rows":[{"values":[2,4]},{"values":[6]}]}
    grid = [[1,2],[3,4]]
    total = 0
action tick(input):
    hud.meters = []
    hud.rows[0].values[1] += 3
    grid[1][0] = hud.rows[0].values[1]
    total = len(hud.meters) + hud.rows.length + len(hud.rows[0].values) + len(grid[1]) + grid[1][0]
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    assert_eq!(metadata.fixed_arrays["hud.meters"], 0);
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["total"], 13);
    assert_eq!(game.state()["grid"][1][0], 7);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_hud.f_meters, ());
    assert_eq!(game.f_hud.f_rows.0.f_values.1, 7.0);
    assert_eq!(game.f_grid.1.0, 7.0);
    assert_eq!(game.f_total, 13.0);
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested.rs");
    let binary = dir.path().join("nested");
    fs::write(&path, source).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn computed_fixed_array_indices_match_compiled_execution() {
    let doc = parse_rune(COMPUTED_ARRAYS).unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["items"][1]["x"], 22);
    assert_eq!(game.state()["values"][2], 25);
    assert_eq!(game.state()["result"], 25);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_items.1.f_x, 22.0);
    assert_eq!(game.f_values.2, 25.0);
    assert_eq!(game.f_result, 25.0);
    for bad in [-1.0, 0.5, 3.0, f64::NAN, f64::INFINITY] {{
        let mut game = State::default();
        game.f_index = bad;
        game.a_bad();
        assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
        let mut game = State::default();
        game.f_index = bad;
        game.a_bad_write();
        assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
        let mut game = State::default();
        game.f_index = bad;
        game.a_bad_call();
        assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
        assert_eq!(game.f_result, 0.0);
    }}
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("computed.rs");
    let binary = dir.path().join("computed");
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
fn computed_fixed_array_invalid_indices_fault_preview() {
    let doc = parse_rune(COMPUTED_ARRAYS).unwrap();
    for setter in ["set_negative", "set_fraction", "set_large"] {
        for action in ["bad", "bad_write"] {
            let (mut game, _) = Interpreter::new(&doc, "game").unwrap();
            game.invoke(setter, &[]).unwrap();
            let error = game.invoke(action, &[]).unwrap_err();
            assert!(
                format!("{error:#}").contains("invalid index"),
                "{setter} {action}: {error:#}"
            );
            assert!(game
                .invoke("tick", &[])
                .unwrap_err()
                .to_string()
                .contains("faulted"));
        }
    }
}

#[test]
fn fixed_array_lengths_work_in_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    things = [{"x":1},{"x":2},{"x":3}]
    total = 0
    len = 4
action tick(input):
    total = things.length + len(things) + len
"#,
    )
    .unwrap();
    let (mut game, _) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["total"], 10);
}

#[test]
fn scalar_array_loops_match_compiled_execution() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    numbers = [2,4,6]
    names = ["A","B"]
    flags = [true,false]
    total = 0
    result = ""
    count = 0
    number = 99
action tick(input):
    for number, i in numbers:
        total += number + i
        number = 100
        total += number
    for name in names:
        result = name
        name = "changed"
    for flag in flags:
        if flag:
            count += 1
        flag = true
    for n in numbers:
        for n in numbers:
            total += n
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["total"], 351);
    assert_eq!(game.state()["result"], "B");
    assert_eq!(game.state()["count"], 1);
    assert_eq!(game.state()["number"], 99);
    assert_eq!(game.state()["numbers"], serde_json::json!([2, 4, 6]));
    assert_eq!(game.state()["names"], serde_json::json!(["A", "B"]));
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_total, 351.0);
    assert_eq!(game.f_result, "B");
    assert_eq!(game.f_count, 1.0);
    assert_eq!(game.f_number, 99.0);
    assert_eq!(game.f_numbers, (2.0, 4.0, 6.0));
    assert_eq!(game.f_names, ("A".to_owned(), "B".to_owned()));
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scalar_loops.rs");
    let binary = dir.path().join("scalar_loops");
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
fn fixed_array_loops_match_compiled_execution() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    things = [{"x":2},{"x":4},{"x":6}]
    total = 0
    result = ""
action tick(input):
    for thing, i in things:
        thing.x = thing.x + i
        total += thing.x
        if i == 1:
            result = "thing i"
    for thing, i in things:
        stop when i == 2
        total += things[i].x
    for i in range(0, things.length):
        total += things[i].x
    for n in range(3, 0, -1):
        total += n
    for thing, i in things:
        for thing, j in things:
            if j == i:
                total += thing.x
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["total"], 58);
    assert_eq!(game.state()["result"], "thing i");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_total, 58.0);
    assert_eq!(game.f_result, "thing i");
    assert_eq!(game.f_things.0.f_x, 2.0);
    assert_eq!(game.f_things.1.f_x, 5.0);
    assert_eq!(game.f_things.2.f_x, 8.0);
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loops.rs");
    let binary = dir.path().join("loops");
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
fn fixed_loop_indices_and_range_values_are_mutable_local_copies() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    things = [{"x":2},{"x":4},{"x":6}]
    numbers = [10,20,30]
    total = 0
    i = 42
    n = 43
action tick(input):
    for thing, i in things:
        total += i
        if i == 1:
            i = 10
        else:
            i += 20
        total += i
        for other, j in things:
            stop when j == 1
            i += 1
        total += i
    for n, i in range(3):
        total += n + i
        n += 10
        i = 5
        total += n + i
    for number, i in numbers:
        i = 2 - i
        total += numbers[i]
    for number, i in numbers:
        for value, i in numbers:
            i = 7
        total += i
    for n in range(1, 4):
        for j in range(0, n):
            total += j
    for n in range(0):
        n = 1
"#,
    )
    .unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "game").unwrap();
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["total"], 231);
    assert_eq!(game.state()["i"], 42);
    assert_eq!(game.state()["n"], 43);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_total, 231.0);
    assert_eq!(game.f_i, 42.0);
    assert_eq!(game.f_n, 43.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mutable_loop_locals.rs");
    let binary = dir.path().join("mutable_loop_locals");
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
fn pong_interpreter_runs_actions_and_queues_audio() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (mut game, _) = Interpreter::new(&doc, "match").unwrap();
    game.invoke("initialize", &[]).unwrap();
    assert_eq!(game.state()["status"], "ready");
    assert_eq!(game.take_audio(), ["music.stop\0"]);
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.take_audio(), ["music.play\0pong_title"]);
    game.invoke("start", &[]).unwrap();
    assert_eq!(
        game.take_audio(),
        ["music.stop\0", "music.play\0pong_theme"]
    );
    game.tick(&BTreeMap::from([
        ("down".into(), true),
        ("up".into(), false),
    ]))
    .unwrap();
    assert_eq!(game.state()["left_y"], 289.25);
    assert_eq!(game.state()["serve_ticks"], 59);
    game.invoke("pause", &[]).unwrap();
    assert_eq!(game.state()["status"], "paused");
    assert_eq!(game.take_audio(), ["music.pause\0"]);
    assert!(game.invoke("unknown", &[]).is_err());
}

#[cfg(feature = "guppie-preview")]
#[test]
fn cli_rejects_unsupported_preview_modes() {
    let exe = assert_cmd::cargo::cargo_bin!("vectrune");
    let output = Command::new(exe)
        .args([
            "examples/games/guppie/pong/pong.rune",
            "--target",
            "desktop",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Guppie preview does not support"));
}

#[test]
fn pong_interpreted_and_compiled_match_during_rally() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (mut game, metadata) = Interpreter::new(&doc, "match").unwrap();
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_start();
    for step in 0..400 {{
        let input = [("up".to_owned(), step % 100 < 25), ("down".to_owned(), step % 100 >= 50 && step % 100 < 75)].into_iter().collect();
        game.a_tick(&input);
        println!("{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}", game.f_ball_x, game.f_ball_y, game.f_ball_vx, game.f_ball_vy, game.f_left_y, game.f_right_y, game.f_left_score, game.f_right_score);
    }}
}}
"#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("logic.rs");
    let binary = dir.path().join("logic");
    fs::write(&path, source).unwrap();
    let compile = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let output = Command::new(binary).output().unwrap();
    assert!(output.status.success());
    game.invoke("initialize", &[]).unwrap();
    game.invoke("start", &[]).unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    for (step, line) in output.lines().enumerate() {
        game.tick(&BTreeMap::from([
            ("up".into(), step % 100 < 25),
            ("down".into(), step % 100 >= 50 && step % 100 < 75),
        ]))
        .unwrap();
        let expected = line
            .split(',')
            .map(|value| value.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        for (index, field) in [
            "ball_x",
            "ball_y",
            "ball_vx",
            "ball_vy",
            "left_y",
            "right_y",
            "left_score",
            "right_score",
        ]
        .iter()
        .enumerate()
        {
            let actual = game.state()[field].as_f64().unwrap();
            assert!(
                (actual - expected[index]).abs() < 1e-8,
                "tick {step} {field}: {actual} vs {}",
                expected[index]
            );
        }
    }
}

#[test]
fn pong_match_target_and_result_work_in_preview() {
    let mut doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    doc.sections.extend(
        parse_rune(
            r#"
@Action/match/test_match_point
run:
    serve_ticks = 0
    left_score = match_points - 1
    ball_x = 1007
    ball_vx = 6
    ball_vy = 0
"#,
        )
        .unwrap()
        .sections,
    );
    let (mut preview, _) = Interpreter::new(&doc, "match").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("fewer_match_points", &[]).unwrap();
    preview.invoke("fewer_match_points", &[]).unwrap();
    assert_eq!(preview.state()["match_points"], 3);
    preview.invoke("start", &[]).unwrap();
    assert_eq!(
        preview.state()["message"],
        "FIRST TO 3 // SPACE: PAUSE // R: TITLE"
    );
    preview.invoke("more_match_points", &[]).unwrap();
    assert_eq!(preview.state()["match_points"], 3);
    preview.invoke("test_match_point", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["status"], "finished");
    assert_eq!(preview.state()["left_score"], 3);
    assert_eq!(preview.state()["result_mode"], 1);
    assert_eq!(preview.state()["result_label"], "VICTORY!");
    preview.invoke("start", &[]).unwrap();
    assert_eq!(preview.state()["status"], "ready");
    assert_eq!(preview.state()["result_mode"], 0);
    assert_eq!(preview.state()["match_points"], 3);
}

#[test]
fn pong_multiple_pickups_spawn_and_collect_in_preview() {
    let mut doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    doc.sections.extend(
        parse_rune(
            r#"
@Action/match/test_pickup_setup
run:
    call initialize
    call start
    serve_ticks = 10000
@Action/match/test_hit_second_pickup
run:
    serve_ticks = 0
    ball_x = pickups[1].x - 6
    ball_y = pickups[1].y
    ball_vx = 6
    ball_vy = 0
    pickups[1].age = 20
    pickups[1].kind = 7
"#,
        )
        .unwrap()
        .sections,
    );
    let (mut preview, _) = Interpreter::new(&doc, "match").unwrap();
    preview.invoke("test_pickup_setup", &[]).unwrap();
    for _ in 0..400 {
        preview.tick(&BTreeMap::new()).unwrap();
        if preview.state()["pickup_count"] == 3 {
            break;
        }
    }
    let state = preview.state();
    assert_eq!(state["pickup_count"], 3);
    for pickup in state["pickups"].as_array().unwrap() {
        assert!(pickup["kind"].as_f64().unwrap() > 0.0);
    }
    preview.invoke("test_hit_second_pickup", &[]).unwrap();
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["pickups"][1]["kind"], 0);
    assert_eq!(preview.state()["pickup_count"], 2);
    assert_eq!(preview.state()["spread_active"], 1);
    assert!(preview.state()["pickups"][0]["kind"].as_f64().unwrap() > 0.0);
    assert!(preview.state()["pickups"][2]["kind"].as_f64().unwrap() > 0.0);
    preview.invoke("serve", &[]).unwrap();
    assert_eq!(preview.state()["pickup_count"], 0);
    assert!(preview.state()["pickups"]
        .as_array()
        .unwrap()
        .iter()
        .all(|pickup| pickup["kind"] == 0));
}

#[test]
fn pong_spread_matches_preview_and_compiled_execution() {
    let mut doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    doc.sections.extend(
        parse_rune(
            r#"
@Action/match/test_spread_setup
run:
    call initialize
    call start
    serve_ticks = 0
    pickup_timer = 1000
    pickup_kind = 7
    call collect_power
    ball_x = 66
    ball_y = left_y
    ball_vx = -6
    ball_vy = 0
@Action/match/test_extra_bounce
run:
    balls[0].x = 934
    balls[0].y = right_y
    balls[0].vx = 6.5
    balls[0].vy = 0
    balls[0].owner = 1
@Action/match/test_extra_goals
run:
    balls[0].x = 1007
    balls[0].vx = 6
    balls[1].x = -7
    balls[1].vx = -6
        "#,
        )
        .unwrap()
        .sections,
    );
    let (mut preview, metadata) = Interpreter::new(&doc, "match").unwrap();
    let source = format!(
        r#"
        {}
        fn print_state(game: &State) {{
            println!("{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}",
                game.f_ball_x, game.f_ball_vx, game.f_left_score, game.f_right_score,
                game.f_spread_active, game.f_balls.get(0).map_or(0.0, |b| b.f_x), game.f_balls.get(0).map_or(0.0, |b| b.f_vx),
                game.f_balls.get(0).map_or(0.0, |b| b.f_owner), game.f_balls.get(0).map_or(0.0, |b| b.f_active), game.f_balls.get(1).map_or(0.0, |b| b.f_active),
                game.f_balls.get(2).map_or(0.0, |b| b.f_active), game.f_balls.get(3).map_or(0.0, |b| b.f_active), game.f_serve_ticks);
        }}
        fn main() {{
            let mut game = State::default();
            let input = std::collections::BTreeMap::new();
            game.a_test_spread_setup();
            assert!(game.f_balls.is_empty());
            game.a_tick(&input); print_state(&game);
            assert_eq!(game.f_balls.len(), 2);
            game.a_tick(&input); print_state(&game);
            game.a_test_extra_bounce(); game.a_tick(&input); print_state(&game);
            assert_eq!(game.f_balls.len(), 4);
            game.a_test_extra_goals(); game.a_tick(&input); print_state(&game);
            assert!(game.f_balls.is_empty());
            assert!(game.f_collection_error.is_none());
        }}
        "#,
        metadata.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spread.rs");
    let binary = dir.path().join("spread");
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
    preview.invoke("test_spread_setup", &[]).unwrap();
    for (step, line) in String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .enumerate()
    {
        if step == 2 {
            preview.invoke("test_extra_bounce", &[]).unwrap();
        }
        if step == 3 {
            preview.invoke("test_extra_goals", &[]).unwrap();
        }
        preview.tick(&BTreeMap::new()).unwrap();
        let state = preview.state();
        let values = [
            &state["ball_x"],
            &state["ball_vx"],
            &state["left_score"],
            &state["right_score"],
            &state["spread_active"],
            &state["balls"][0]["x"],
            &state["balls"][0]["vx"],
            &state["balls"][0]["owner"],
            &state["balls"][0]["active"],
            &state["balls"][1]["active"],
            &state["balls"][2]["active"],
            &state["balls"][3]["active"],
            &state["serve_ticks"],
        ];
        let expected = line.split(',').map(|value| value.parse::<f64>().unwrap());
        for (actual, expected) in values.iter().zip(expected) {
            assert!(
                (actual.as_f64().unwrap_or(0.0) - expected).abs() < 1e-8,
                "step {step}"
            );
        }
    }
}
#[test]
fn nullable_scalar_state_matches_native_semantics_in_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    flag = null
    score = null
    label = null
    checks = 0
action initialize():
    if flag == null && score == null && label == null:
        checks += 1
    if flag != false && score != 0 && (label != "" || flag == true):
        checks += 1
    flag = false
    score = 12
    label = "ready"
action tick(input):
    if flag == false && score == 12 && "ready" == label:
        checks += 1
    if !flag:
        checks += 1
    flag = input.reset ? null : true
    score = input.reset ? null : 24
    label = input.reset ? null : "done"
action reset():
    flag = null
    score = null
    label = null
"#,
    )
    .unwrap();
    let (mut game, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(game.state()["flag"].is_null());
    game.invoke("initialize", &[]).unwrap();
    assert_eq!(game.state()["checks"], 2);
    game.tick(&BTreeMap::new()).unwrap();
    assert_eq!(game.state()["checks"], 4);
    assert_eq!(game.state()["flag"], true);
    assert_eq!(game.state()["score"], 24);
    assert_eq!(game.state()["label"], "done");
    game.tick(&BTreeMap::from([(String::from("reset"), true)]))
        .unwrap();
    assert!(game.state()["flag"].is_null());
    assert!(game.state()["score"].is_null());
    assert!(game.state()["label"].is_null());
    game.invoke("initialize", &[]).unwrap();
    game.invoke("reset", &[]).unwrap();
    assert!(game.state()["flag"].is_null());
    assert!(game.state()["score"].is_null());
    assert!(game.state()["label"].is_null());
}
