use rune_runtime::{
    apps::guppie::{
        interpreter::Interpreter, native_3d, native_bindings, native_logic, native_scene, native_ui,
    },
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
action range_loop():
    count = 0
    for i, index in range(0, objects.length):
        local value = objects[i].x
        objects[i].y = value + index
        count += value
        i = 99
        index = 99
action range_stop():
    count = 0
    for i in range(len(objects)):
        stop when i == 1
        count += objects[i].x
action alias_selected():
    local selected = objects[index]
    local alias_peer = selected
    index = 0
    alias_peer.x += 3
    selected.y = objects[0].x
    objects[1].angle = 45
    count = selected.x
action alias_loop():
    for i in range(objects.length):
        local selected = objects[i]
        selected.x += 1
        selected.visible = false
action alias_invalid():
    local selected = objects[index]
    count = selected.x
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
fn implicit_model_state_shares_identity_with_scene() {
    let doc = parse_rune(
        r##"
@Palette/colors
colors = {"r":"#ff0000"}
@Model/cube
palette = colors
blocks:
    {"from":[-4,-4,0],"size":[8,8,8],"color":"r"}
@Scene/demo
logic = game
camera = camera
things = ["models","mirrors"]
@Logic/game
state:
    models = []
    mirrors = []
    result = 0
    camera = {"x":0,"y":0,"height":1,"angle":0}
action create():
    item = {"x":1,"y":2,"model":"cube"}
    models.push(item)
    mirrors.push(item)
action update():
    item.x += 3
    result = models[0].x
action update_scene():
    models[0].x += 2
    result = item.x
action replace():
    item = {"x":9,"y":2,"model":"cube"}
    item.x += 1
action absent():
    result = item.x
action read_missing():
    result = item.z
action set_height():
    item.z = 8
    result = item.z
"##,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("create", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["result"], 4);
    preview.invoke("update_scene", &[]).unwrap();
    assert_eq!(preview.state()["result"], 6);
    preview.invoke("replace", &[]).unwrap();
    assert_eq!(preview.state()["item"]["x"], 10);
    assert_eq!(preview.state()["models"][0]["x"], 6);
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128.0, 128.0]).unwrap();
    let writes = scene.plan.encode(preview.state()).unwrap();
    let model = writes
        .iter()
        .find(|(name, offset, _)| name == "objects" && *offset == 0)
        .unwrap();
    assert_eq!(f32::from_ne_bytes(model.2[0..4].try_into().unwrap()), 6.0);
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut missing = State::default();
    missing.a_absent();
    assert_eq!(missing.f_collection_error.as_deref(), Some("uninitialized model state item"));
    let mut game = State::default();
    game.a_create();
    assert!(std::rc::Rc::ptr_eq(game.f_item.as_ref().unwrap(), &game.f_models[0]));
    assert!(std::rc::Rc::ptr_eq(&game.f_mirrors[0], &game.f_models[0]));
    game.a_update();
    assert_eq!(game.f_result, 4.0);
    game.a_update_scene();
    assert_eq!(game.f_result, 6.0);
    game.a_replace();
    assert!(!std::rc::Rc::ptr_eq(game.f_item.as_ref().unwrap(), &game.f_models[0]));
    assert_eq!(game.f_models[0].borrow().f_x, 6.0);
    assert_eq!(game.f_item.as_ref().unwrap().borrow().f_x, 10.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    let mut rendered = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ rendered = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(rendered.unwrap(), {:?});
    game.a_read_missing();
    assert_eq!(game.f_collection_error.as_deref(), Some("missing model state field item.z"));
    let mut height = State::default();
    height.a_create();
    height.a_replace();
    height.a_set_height();
    assert_eq!(height.f_result, 8.0);
    assert!(height.f_collection_error.is_none(), "{{:?}}", height.f_collection_error);
}}
"#,
        logic.source, scene.bindings, model.2
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model_state.rs");
    let binary = dir.path().join("model_state");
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
fn implicit_model_state_rejects_unsupported_shapes_and_rebinding() {
    for replacement in [
        r#"{"x":1,"model":"cube"}"#,
        r#"{"x":1,"y":2,"model":"cube","speed":3}"#,
        r#"{"x":1,"y":2,"model":"cube","visible":3}"#,
        "null",
    ] {
        let source = format!(
            r#"
@Scene/demo
logic = game
things = ["models"]
@Logic/game
state:
    models = []
    result = 0
action create():
    item = {replacement}
    models.push(item)
action read():
    result = item.x
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{replacement}"
        );
    }
}

#[test]
fn shared_state_collection_elements_preserve_identity_across_actions() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    primary = []
    secondary = []
    third = []
    result = 0
    label = ""
action initialize():
    primary.push({"x":1,"name":"initial"})
    secondary.push(primary[0])
    third.push(secondary[0])
    primary.push(primary[0])
action change(item):
    item.x += 3
    item.name = "changed"
action mutate():
    call change secondary[0]
    primary[1].x += third[0].x
    result = primary[0].x
    label = third[0].name
action trim():
    primary = primary.slice(1)
action remove_original():
    primary = []
    secondary = []
    third[0].x += 2
    result = third[0].x
action invalid():
    secondary.push(third[9])
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("mutate", &[]).unwrap();
    assert_eq!(preview.state()["result"], 8);
    assert_eq!(preview.state()["label"], "changed");
    preview.invoke("trim", &[]).unwrap();
    assert_eq!(preview.state()["primary"].as_array().unwrap().len(), 1);
    preview.invoke("remove_original", &[]).unwrap();
    assert_eq!(preview.state()["result"], 10);
    assert!(preview.invoke("invalid", &[]).is_err());
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    assert!(std::rc::Rc::ptr_eq(&game.f_primary[0], &game.f_secondary[0]));
    assert!(std::rc::Rc::ptr_eq(&game.f_primary[0], &game.f_third[0]));
    game.a_mutate();
    assert_eq!(game.f_result, 8.0);
    assert_eq!(game.f_label, "changed");
    game.a_trim();
    assert_eq!(game.f_primary.len(), 1);
    assert!(std::rc::Rc::ptr_eq(&game.f_primary[0], &game.f_secondary[0]));
    game.a_remove_original();
    assert_eq!(game.f_result, 10.0);
    game.a_invalid();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared_collections.rs");
    let binary = dir.path().join("shared_collections");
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
fn shared_collection_shapes_must_match() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    first = []
    second = []
action tick(input):
    first.push({"x":1})
    second.push({"y":2})
    second.push(first[0])
"#,
    )
    .unwrap();
    assert!(native_logic::compile(&doc, "game").is_err());
}

#[test]
fn shared_collection_loop_transfers_keep_identity() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    source = []
    target = []
    total = 0
action initialize():
    source.push({"x":1})
    source.push({"x":2})
    for item in source:
        target.push(item)
action update():
    target[0].x += 5
    source[1].x += 10
    total = source[0].x + target[1].x
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("update", &[]).unwrap();
    assert_eq!(preview.state()["total"], 18);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    assert!(std::rc::Rc::ptr_eq(&game.f_source[0], &game.f_target[0]));
    assert!(std::rc::Rc::ptr_eq(&game.f_source[1], &game.f_target[1]));
    game.a_update();
    assert_eq!(game.f_total, 18.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared_loop.rs");
    let binary = dir.path().join("shared_loop");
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
fn shared_collection_loops_reject_unsafe_resizing() {
    for statement in ["source.push(item)", "source = []", "delete source[0]"] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    source = []
    target = []
action tick(input):
    source.push({{"x":1}})
    target.push(source[0])
    for item in source:
        {statement}
"#
        ))
        .unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{statement}");
    }

    let doc = parse_rune(
        r#"
@Logic/game
state:
    source = []
    target = []
action tick():
    source.push({"x":1})
    for item in source:
        target.push({"x":3})
"#,
    )
    .unwrap();
    assert!(native_logic::compile(&doc, "game").is_ok());
}

#[test]
fn shared_collection_transfer_does_not_allocate_per_reference() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    source = []
    target = []
action initialize():
    source.push({"x":1})
    target.push({"x":0})
    target = []
action transfer():
    target.push(source[0])
    target[0].x += 1
"#,
    )
    .unwrap();
    let logic = native_logic::compile(&doc, "game").unwrap();
    let harness = format!(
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
{logic}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    ALLOCS.store(0, Ordering::Relaxed);
    game.a_transfer();
    let allocations = ALLOCS.load(Ordering::Relaxed);
    assert_eq!(allocations, 0);
    assert_eq!(game.f_source[0].borrow().f_x, 2.0);
    assert!(game.f_collection_error.is_none());
}}
"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared_allocations.rs");
    let binary = dir.path().join("shared_allocations");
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
fn local_collections_preserve_missing_scalar_fields() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    missing = false
    was_false = false
    count = 0
    result = ""
action tick(input):
    local pieces = []
    pieces.push({"x":1,"real":true,"label":"core","score":0})
    pieces.push({"x":2})
    pieces.push({"x":3,"real":false,"label":"echo","score":2})
    for piece in pieces:
        if !piece.real:
            count += 1
    missing = pieces[1].real == null && pieces[1].label == null && pieces[1].score == null
    was_false = pieces[2].real == false && pieces[0].score == 0
    pieces[1].real = false
    pieces[1].label = "set"
    pieces[1].score = 0
    local selected = pieces[1]
    if selected.real == false && selected.label == "set" && selected.score == 0:
        result = "updated"
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["missing"], true);
    assert_eq!(preview.state()["was_false"], true);
    assert_eq!(preview.state()["result"], "updated");
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_count, 2.0);
    assert!(game.f_missing);
    assert!(game.f_was_false);
    assert_eq!(game.f_result, "updated");
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_optional_fields.rs");
    let binary = dir.path().join("local_optional_fields");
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
fn nullable_generic_collection_arithmetic_matches_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    missing_is_positive = false
    null_is_one = false
action tick(input):
    local pieces = []
    pieces.push({"score":1,"id":1})
    pieces.push({"id":2})
    missing_is_positive = pieces[1].score + 1 > 0
    null_is_one = (input.alt ? pieces[1].score : null) + 1 == 1
"#,
    )
    .unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["missing_is_positive"], false);
    assert_eq!(preview.state()["null_is_one"], true);

    let logic = native_logic::compile(&doc, "game").unwrap();
    let harness = format!(
        r#"
{logic}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert!(!game.f_missing_is_positive);
    assert!(game.f_null_is_one);
    assert!(game.f_collection_error.is_none());
}}
"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable_collection_arithmetic.rs");
    let binary = dir.path().join("nullable_collection_arithmetic");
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
fn local_collection_literal_replacement_matches_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
    result = ""
action tick(input):
    local pieces = []
    pieces.push({"x":8,"label":"old"})
    match input.alt:
        true:
            pieces = [{"x":2,"label":"first"}, {"x":3}]
        false:
            pieces = [{"x":pieces[0].x}, {"x":5,"label":"second"}]
    if pieces[0].label == null:
        pieces[0].label = pieces[1].label
    count = pieces.length
    if pieces[0].x == 8:
        count += 1
    if pieces[0].label == "second":
        result = "second"
    if pieces[0].label == "first":
        result = "first"
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["count"], 3);
    assert_eq!(preview.state()["result"], "second");
    preview
        .tick(&std::collections::BTreeMap::from([(
            String::from("alt"),
            true,
        )]))
        .unwrap();
    assert_eq!(preview.state()["result"], "first");
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_count, 3.0);
    assert_eq!(game.f_result, "second");
    assert!(game.f_collection_error.is_none());
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_result, "first");
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_literal_replacement.rs");
    let binary = dir.path().join("local_literal_replacement");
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
fn local_collection_fields_added_after_construction_match_preview() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    missing = false
    result = 0
    note = ""
action tick(input):
    local pieces = []
    pieces.push({"x":1})
    pieces.push({"x":2})
    missing = pieces[0].visible == null && pieces[1].angle == null && pieces[0].label == null
    for piece in pieces:
        piece.visible = false
        piece.angle = 90
    local first = pieces[0]
    first.label = "ready"
    pieces[1].label = "other"
    if first.visible == false && first.angle == 90 && first.label == "ready":
        result = 1
    if pieces[1].visible == false && pieces[1].angle == 90 && pieces[1].label == "other":
        result += 2
    if pieces[0].label == "ready":
        note = "shared alias"
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["missing"], true);
    assert_eq!(preview.state()["result"], 3);
    assert_eq!(preview.state()["note"], "shared alias");
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert!(game.f_missing);
    assert_eq!(game.f_result, 3.0);
    assert_eq!(game.f_note, "shared alias");
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_late_fields.rs");
    let binary = dir.path().join("local_late_fields");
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
fn local_collection_late_scalar_fields_use_inline_storage() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    result = 0
action tick(input):
    local pieces = []
    pieces.push({"x":1})
    pieces.push({"x":2})
    for piece in pieces:
        piece.visible = true
        piece.angle = 90
    if pieces[1].visible && pieces[1].angle == 90:
        result = 1
"#,
    )
    .unwrap();
    let logic = native_logic::compile(&doc, "game").unwrap();
    let harness = format!(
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
    let allocations = ALLOCS.load(Ordering::Relaxed);
    assert_eq!(game.f_result, 1.0);
    assert!(game.f_collection_error.is_none());
    assert!(allocations <= 2, "unexpected allocations: {{allocations}}");
}}
"#,
        logic
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_late_fields_allocations.rs");
    let binary = dir.path().join("local_late_fields_allocations");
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
fn local_object_collections_build_and_iterate_without_escaping() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
    result = 0
action tick(input):
    local deck = 2
    local pieces = []
    match input.alt:
        true:
            pieces.push({"x": deck, "visible": true})
        false:
            for i in range(0, 3):
                pieces.push({"x": deck + i, "visible": true})
    for piece in pieces:
        piece.x += 1
    pieces[1].visible = false
    local selected = pieces[1]
    selected.x += 2
    count = pieces.length
    result = selected.x
action remove_and_clear():
    local pieces = []
    pieces.push({"x":1})
    pieces.push({"x":2})
    pieces.push({"x":3})
    pieces = remove_at(pieces, 1)
    delete pieces[0]
    for i in range(pieces.length):
        result = pieces[i].x
    pieces = []
    count = len(pieces)
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.tick(&std::collections::BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["count"], 3);
    assert_eq!(preview.state()["result"], 6);
    preview.invoke("remove_and_clear", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    assert_eq!(preview.state()["result"], 3);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_count, 3.0);
    assert_eq!(game.f_result, 6.0);
    assert!(game.f_collection_error.is_none());
    game.a_remove_and_clear();
    assert_eq!(game.f_count, 0.0);
    assert_eq!(game.f_result, 3.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_collection.rs");
    let binary = dir.path().join("local_collection");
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
fn local_object_collection_indices_fault_and_work_is_bounded() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
action bad():
    local pieces = []
    pieces.push({"x":1})
    count = pieces[4].x
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    assert!(preview.invoke("bad", &[]).is_err());
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_bad();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_collection_fault.rs");
    let binary = dir.path().join("local_collection_fault");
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

    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
action tick(input):
    local pieces = []
    for i in range(0, 513):
        pieces.push({"x":i})
"#,
    )
    .unwrap();
    let error = native_logic::compile(&doc, "game").unwrap_err();
    assert!(
        format!("{error:#}").contains("local collection construction exceeds 1024"),
        "{error:#}"
    );

    let items = vec!["{\"x\":1}"; 1025].join(",");
    let doc = parse_rune(&format!(
        "@Logic/game\nstate:\n    count = 0\naction tick(input):\n    local pieces = []\n    pieces = [{items}]\n"
    )).unwrap();
    let error = native_logic::compile(&doc, "game").unwrap_err();
    assert!(
        format!("{error:#}").contains("exceeds capacity 1024"),
        "{error:#}"
    );
}

#[test]
fn local_object_collections_reject_escaping_and_unsafe_shapes() {
    for body in [
        "pieces.push({\"x\":1})\n    pieces.push({\"x\":\"bad\"})",
        "pieces.push({\"x\":null})",
        "pieces.push({\"x\":1})\n    pieces = [{\"x\":\"bad\"}]",
        "pieces.push({\"x\":1})\n    pieces = [{\"x\":2,\"nested\":{\"a\":1}}]",
        "pieces.push({\"x\":1})\n    pieces.push({})",
        "pieces.push({\"x\":1})\n    pieces.push({\"x\":2,\"extra\":3})\n    pieces[0].extra += 1",
        "pieces.push({\"x\":1})\n    pieces[0].added = 1\n    pieces[0].added = \"bad\"",
        "pieces.push({\"x\":1})\n    pieces[0].added = null",
        "pieces.push({\"x\":1})\n    pieces[0].added = 1\n    pieces[0].added += 1",
        "pieces.push({\"x\":1})\n    local alias = pieces",
        "pieces.push({\"x\":1})\n    items.push(pieces[0])",
        "pieces.push({\"x\":1})\n    for piece in pieces:\n        pieces.push({\"x\":2})",
        "pieces.push({\"x\":1})\n    local chosen = pieces[0]\n    pieces = []",
        "pieces.push({\"x\":1})\n    local chosen = pieces[0]\n    pieces = [{\"x\":2}]",
        "pieces.push({\"x\":1})\n    call change pieces[0]",
        "pieces.push({\"x\":1})\n    call bad_scope items[0]",
    ] {
        let bad_scope = if body.contains("call bad_scope") {
            "action bad_scope(item):\n    item.x = pieces.length\n"
        } else {
            ""
        };
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    items = []\naction add():\n    items.push({{\"x\":1}})\naction change(item):\n    item.x = 2\n{bad_scope}action tick(input):\n    local pieces = []\n    {body}\n    call change items[0]\n"
        )).unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{body}");
    }
}

#[test]
fn state_collections_still_require_the_same_fields() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    pieces = []
action tick(input):
    pieces.push({"x":1,"visible":true})
    pieces.push({"x":2})
"#,
    )
    .unwrap();
    assert!(native_logic::compile(&doc, "game").is_err());
}

#[test]
fn dynamic_record_arguments_capture_index_and_share_mutations() {
    let source = format!(
        r#"{GENERIC_SOURCE}
action affect(item):
    selected = 0
    item.x += 2
    call forward item
action forward(target):
    target.x += 3
    target.live = false
action test_selected():
    call affect balls[selected]
action test_loop():
    for ball in balls:
        call affect ball
action test_alias():
    selected = 1
    local chosen = balls[selected]
    call affect chosen
action test_range():
    for i in range(balls.length):
        call affect balls[i]
action invalid_argument():
    call affect balls[99]
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("add", &[]).unwrap();
    for action in ["test_selected", "test_loop", "test_alias", "test_range"] {
        preview.invoke(action, &[]).unwrap();
    }
    assert_eq!(preview.state()["balls"][0]["x"], 13);
    assert_eq!(preview.state()["balls"][1]["x"], 24);
    assert_eq!(preview.state()["balls"][0]["live"], false);
    assert_eq!(preview.state()["selected"], 0);
    assert!(preview.invoke("invalid_argument", &[]).is_err());
    let harness = format!(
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
    game.a_add();
    ALLOCS.store(0, Ordering::Relaxed);
    game.a_test_selected();
    game.a_test_loop();
    game.a_test_alias();
    game.a_test_range();
    assert_eq!(ALLOCS.load(Ordering::Relaxed), 0);
    assert_eq!(game.f_balls[0].f_x, 13.0);
    assert_eq!(game.f_balls[1].f_x, 24.0);
    assert!(!game.f_balls[0].f_live);
    assert_eq!(game.f_selected, 0.0);
    assert!(game.f_collection_error.is_none());
    game.a_invalid_argument();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dynamic_record_arguments.rs");
    let binary = dir.path().join("dynamic_record_arguments");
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
fn dynamic_record_arguments_reject_reference_invalidation() {
    for body in [
        "item = {\"x\":0,\"name\":\"new\",\"live\":true}",
        "balls = []",
        "delete balls[0]",
        "call clear",
        "call indirect item",
    ] {
        let indirect = if body == "call indirect item" {
            "action indirect(target):\n    balls = []\n"
        } else {
            ""
        };
        let source = format!(
            r#"{GENERIC_SOURCE}
{indirect}
action touch(item):
    {body}
action test():
    call touch balls[selected]
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{body}");
    }
}

#[test]
fn dynamic_iteration_and_aliases_allow_safe_calls() {
    let source = format!(
        r#"{GENERIC_SOURCE}
action note():
    total += 1
    balls[0].x += 1
action nested():
    call note
action visit():
    for ball, i in balls:
        call nested
        ball.x += 2
action visit_range():
    for i in range(balls.length):
        call nested
        balls[i].x += 1
action visit_alias():
    local chosen = balls[selected]
    call nested
    chosen.x += 3
action fault():
    balls[99].x = 0
action visit_fault():
    for ball in balls:
        call fault
        ball.x = 100
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("add", &[]).unwrap();
    for action in ["visit", "visit_range", "visit_alias"] {
        preview.invoke(action, &[]).unwrap();
    }
    assert_eq!(preview.state()["balls"][0]["x"], 11);
    assert_eq!(preview.state()["balls"][1]["x"], 10);
    assert_eq!(preview.state()["total"], 5);
    assert!(preview.invoke("visit_fault", &[]).is_err());
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_visit();
    game.a_visit_range();
    game.a_visit_alias();
    assert_eq!(game.f_balls[0].f_x, 11.0);
    assert_eq!(game.f_balls[1].f_x, 10.0);
    assert_eq!(game.f_total, 5.0);
    assert!(game.f_collection_error.is_none());
    game.a_visit_fault();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
    assert_eq!(game.f_balls[0].f_x, 11.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dynamic_calls.rs");
    let binary = dir.path().join("dynamic_calls");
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
fn dynamic_calls_reject_transitive_resizing_and_shadowing() {
    for body in [
        "balls = []",
        "balls = remove_at(balls, 0)",
        "delete balls[0]",
        "balls.push({\"x\":1,\"name\":\"new\",\"live\":true})",
        "if true:\n        balls = []",
        "for i in range(0, 1):\n        balls = []",
    ] {
        let source = format!(
            r#"{GENERIC_SOURCE}
action unsafe_change():
    {body}
action indirect():
    call unsafe_change
action test():
    for ball in balls:
        call indirect
"#
        );
        let doc = parse_rune(&source).unwrap();
        let error = native_logic::compile(&doc, "game").unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot resize"),
            "{body}: {error:#}"
        );
    }
    for (loop_header, call) in [
        ("for total in balls:", "call helper"),
        ("for i, total in balls:", "call helper"),
        ("for total in range(balls.length):", "call helper"),
    ] {
        let source = format!(
            r#"{GENERIC_SOURCE}
action helper():
    total = 4
action test():
    {loop_header}
        {call}
"#
        );
        let doc = parse_rune(&source).unwrap();
        let error = native_logic::compile(&doc, "game").unwrap_err();
        assert!(
            format!("{error:#}").contains("shadows state"),
            "{loop_header}: {error:#}"
        );
    }
}

#[test]
fn dynamic_model_loop_calls_update_rendered_instances() {
    let source = format!(
        r#"{SOURCE}
action adjust_model():
    objects[0].angle = 45
action move_model(instance):
    instance.x += 1
action visit_models():
    for model in objects:
        call adjust_model
        call move_model model
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("visit_models", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["angle"], 45);
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    assert_eq!(preview.state()["objects"][1]["x"], 5);
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, scene, &logic, [128., 128.])
        .unwrap()
        .plan;
    assert!(plan.encode(preview.state()).is_ok());
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_visit_models();
    assert_eq!(game.f_objects[0].f_angle, 45.0);
    assert_eq!(game.f_objects[0].f_x, 3.0);
    assert_eq!(game.f_objects[1].f_x, 5.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model_calls.rs");
    let binary = dir.path().join("model_calls");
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
fn shared_3d_models_preserve_identity_in_preview_and_native_snapshots() {
    let source = SOURCE
        .replace(
            "things = [\"objects\"]",
            "things = [\"objects\", \"mirrors\"]",
        )
        .replace(
            "    objects = []\n    count = 0",
            "    objects = []\n    mirrors = []\n    count = 0",
        );
    let source = format!(
        r#"{source}
action share_models():
    for model in objects:
        mirrors.push(model)
action move_shared(model):
    model.x += 7
action update_shared():
    call move_shared mirrors[0]
    objects[1].angle = 45
    mirrors[0].dissolve = 0.5
action remove_shared_source():
    objects = []
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("share_models", &[]).unwrap();
    preview.invoke("update_shared", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 9);
    assert_eq!(preview.state()["mirrors"][1]["angle"], 45);
    assert_eq!(preview.state()["objects"][0]["dissolve"], 0.5);
    let scene_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, scene_section, &logic, [128., 128.]).unwrap();
    let writes = scene.plan.encode(preview.state()).unwrap();
    let objects = writes
        .iter()
        .filter(|(name, _, _)| name == "objects")
        .collect::<Vec<_>>();
    assert_eq!(objects.len(), 4);
    assert_eq!(objects[0].2, objects[2].2);
    assert_eq!(objects[1].2, objects[3].2);
    assert_eq!(
        f32::from_ne_bytes(objects[0].2[32..36].try_into().unwrap()),
        0.5
    );
    preview.invoke("hide", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 1);
    assert_eq!(preview.state()["mirrors"][0]["visible"], false);
    preview.invoke("remove_shared_source", &[]).unwrap();
    assert_eq!(preview.state()["mirrors"][0]["x"], 9);
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_add();
    game.a_share_models();
    assert!(std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_mirrors[0]));
    game.a_update_shared();
    assert_eq!(game.f_objects[0].borrow().f_x, 9.0);
    assert_eq!(game.f_mirrors[1].borrow().f_angle, 45.0);
    assert_eq!(game.f_objects[0].borrow().f_dissolve, 0.5);
    let mut writes = Vec::new();
    game.upload(|name, offset, bytes| {{
        if name == "objects" {{ writes.push((offset, bytes.to_vec())); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(writes.len(), 4);
    assert_eq!(writes[0].1, writes[2].1);
    assert_eq!(writes[1].1, writes[3].1);
    assert_eq!(f32::from_ne_bytes(writes[0].1[32..36].try_into().unwrap()), 0.5);
    game.f_mirrors[0].borrow_mut().f_dissolve = f64::NAN;
    assert!(game.validate().unwrap_err().contains("dissolve"));
    game.f_mirrors[0].borrow_mut().f_dissolve = 1.01;
    assert!(game.validate().unwrap_err().contains("dissolve"));
    game.f_mirrors[0].borrow_mut().f_dissolve = 0.5;
    game.a_hide();
    assert_eq!(game.f_objects.len(), 1);
    assert!(!game.f_mirrors[0].borrow().f_visible);
    game.a_remove_shared_source();
    assert_eq!(game.f_mirrors[0].borrow().f_x, 9.0);
    assert!(game.f_collection_error.is_none());
    game.f_mirrors[0].borrow_mut().f_model = "missing".to_owned();
    assert!(game.validate().unwrap_err().contains("unknown model"));
}}
"#,
        logic.source, scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared_models.rs");
    let binary = dir.path().join("shared_models");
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
fn shared_3d_models_reject_incompatible_collection_transfers() {
    let source = SOURCE.replace(
        "    objects = []\n    count = 0",
        "    objects = []\n    generic = []\n    count = 0",
    );
    let source = format!(
        r#"{source}
action share_bad():
    generic.push({{"x":1}})
    generic.push(objects[0])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile(&doc, "demo").unwrap_err();
    assert!(
        format!("{error:#}").contains("sharing between generic and 3D model collections"),
        "{error:#}"
    );
}

#[test]
fn local_models_share_identity_with_scene_collections() {
    let source = format!(
        r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}})
    pieces = [{{"x":3,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}}, {{"x":4,"y":2,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}}]
    for piece in pieces:
        objects.push(piece)
    pieces[0].x += 5
    objects[1].angle = 45
    count = pieces[1].angle
    pieces = []
action update_local_models():
    objects[0].x += 1
action invalid_local_model():
    local parts = []
    parts.push({{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}})
    objects.push(parts[9])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_models", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 8);
    assert_eq!(preview.state()["count"], 45);
    preview.invoke("update_local_models", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 9);
    assert!(preview.invoke("invalid_local_model", &[]).is_err());
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let preview_first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_local_models();
    assert_eq!(game.f_objects[0].borrow().f_x, 8.0);
    assert_eq!(game.f_count, 45.0);
    game.a_update_local_models();
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
    game.a_invalid_local_model();
    assert!(game.f_collection_error.as_ref().unwrap().contains("invalid index"));
}}
"#,
        logic.source, scene.bindings, preview_first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_shared_models.rs");
    let binary = dir.path().join("local_shared_models");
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
fn local_shared_models_reject_invalid_fields() {
    for object in [
        r#"{"x":1,"model":"red"}"#,
        r#"{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true,"extra":1}"#,
        r#"{"x":1,"y":2,"model":"red","visible":0}"#,
    ] {
        let source = format!(
            r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({object})
    objects.push(pieces[0])
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{object}");
    }
}

#[test]
fn local_shared_model_defaults_preserve_missing_values_until_transfer() {
    let source = format!(
        r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    pieces.push({{"x":2,"y":2,"model":"green","visible":false,"z":0}})
    if pieces[0].visible == null && pieces[0].z == null && pieces[0].dissolve == null:
        count += 1
    if pieces[1].visible == false && pieces[1].z == 0:
        count += 2
    if true:
        local first = pieces[0]
        first.z = pieces[1].x
    if pieces[0].z == 2:
        count += 4
    for piece in pieces:
        objects.push(piece)
    if pieces[0].visible == true && pieces[1].visible == false && pieces[1].angle == 0 && pieces[0].dissolve == 0:
        count += 8
    objects[0].z = 4
    if pieces[0].z == 4:
        count += 16
    pieces = [{{"x":5,"y":2,"model":"red","visible":false}}]
    if pieces[0].z == null && pieces[0].visible == false:
        count += 32
    objects.push(pieces[0])
    if pieces[0].z == 0 && pieces[0].visible == false:
        count += 64
action add_filler():
    objects.push({{"x":0,"y":0,"model":"red"}})
action rejected_transfer():
    local parts = []
    parts.push({{"x":1,"y":2,"model":"red"}})
    objects.push(parts[0])
action copy_optional_model_field():
    local parts = []
    parts.push({{"x":1,"y":2,"model":"red"}})
    parts[0].z = 4
    objects.push({{"x":parts[0].z,"y":0,"model":"red"}})
    objects.push(parts[0])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_models", &[]).unwrap();
    assert_eq!(preview.state()["count"], 127);
    let (mut copied, _) = Interpreter::new(&doc, "demo").unwrap();
    copied.invoke("copy_optional_model_field", &[]).unwrap();
    assert_eq!(copied.state()["objects"][0]["x"], 4);
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    for _ in 0..1024 {
        full.invoke("add_filler", &[]).unwrap();
    }
    assert!(
        format!("{:#}", full.invoke("rejected_transfer", &[]).unwrap_err())
            .contains("capacity 1024")
    );
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_local_models();
    assert_eq!(game.f_count, 127.0);
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
    let mut copied = State::default();
    copied.a_copy_optional_model_field();
    assert!(copied.f_collection_error.is_none(), "{{:?}}", copied.f_collection_error);
    assert_eq!(copied.f_objects[0].borrow().f_x, 4.0);
    let mut full = State::default();
    for _ in 0..1024 {{ full.a_add_filler(); }}
    full.a_rejected_transfer();
    assert_eq!(full.f_objects.len(), 1024);
    assert!(full.f_collection_error.unwrap().contains("capacity 1024"));
}}
"#,
        logic.source, scene.bindings, first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial_local_models.rs");
    let binary = dir.path().join("partial_local_models");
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
fn optional_local_shared_model_fields_reject_unsafe_writes() {
    for statement in [
        "pieces[0].z += 1",
        "pieces[0].z = null",
        "pieces[0].z = \"bad\"",
    ] {
        let source = format!(
            r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    {statement}
    objects.push(pieces[0])
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn local_model_array_aliases_preserve_identity_and_rebinding() {
    let source = format!(
        r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    local alias = pieces
    alias.push({{"x":2,"y":2,"model":"green","visible":false}})
    if pieces.length == 2:
        count += 1
    alias[0].x = pieces[1].x
    for piece in alias:
        objects.push(piece)
    alias = remove_at(alias, 0)
    if pieces.length == 2 && alias.length == 1:
        count += 2
    alias[0].x = 5
    if pieces[1].x == 5 && objects[1].x == 5:
        count += 4
    delete pieces[0]
    if pieces.length == 1 && alias.length == 1:
        count += 8
    pieces = [{{"x":9,"y":2,"model":"red"}}]
    if pieces[0].x == 9 && alias[0].x == 5:
        count += 128
    pieces = []
    if pieces.length == 0 && alias.length == 1:
        count += 16
    pieces = [{{"x":9,"y":2,"model":"red"}}]
    if alias[0].x == 5 && pieces[0].x == 9:
        count += 32
    alias = pieces
    alias[0].x = 10
    if pieces[0].x == 10:
        count += 64
action build_indexed():
    local pieces = []
    pieces.push({{"x":3,"y":2,"model":"red"}})
    local saved = pieces
    objects.push(saved[0])
    pieces = []
    saved[0].visible = false
    if objects[0].visible == false && saved[0].angle == 0 && saved[0].model == "red":
        count = 99
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_models", &[]).unwrap();
    assert_eq!(preview.state()["count"], 255);
    let (mut indexed, _) = Interpreter::new(&doc, "demo").unwrap();
    indexed.invoke("build_indexed", &[]).unwrap();
    assert_eq!(indexed.state()["count"], 99);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_build_local_models();
    assert_eq!(game.f_count, 255.0);
    assert_eq!(game.f_objects[0].borrow().f_x, 2.0);
    assert_eq!(game.f_objects[1].borrow().f_x, 5.0);
    assert!(game.f_collection_error.is_none());
    let mut indexed = State::default();
    indexed.a_build_indexed();
    assert_eq!(indexed.f_count, 99.0);
    assert!(!indexed.f_objects[0].borrow().f_visible);
    assert!(indexed.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model_array_alias.rs");
    let binary = dir.path().join("model_array_alias");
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
fn local_model_array_aliases_reject_resizing_during_iteration() {
    let source = format!(
        r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    local alias = pieces
    objects.push(pieces[0])
    for piece in pieces:
        alias.push(piece)
"#
    );
    let doc = parse_rune(&source).unwrap();
    assert!(native_logic::compile(&doc, "demo").is_err());

    let source = format!(
        r#"{SOURCE}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    pieces.push({{"x":2,"y":2,"model":"red"}})
    objects.push(pieces[0])
    local chosen = pieces[0]
    local alias = pieces
    delete alias[0]
    count = chosen.x
"#
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile(&doc, "demo").unwrap_err();
    assert!(format!("{error:#}").contains("cannot resize"), "{error:#}");
}

#[test]
fn local_model_array_can_capture_scene_objects_by_reference() {
    let source = format!(
        r#"{SOURCE}
action collect():
    local selected = []
    for item in objects:
        if item.x < 4:
            selected.push(item)
    if selected.length == 1:
        selected[0].y = 7
        count = selected[0].x
action collect_indexed():
    local selected = []
    selected.push(objects[0])
    selected[0].x = 3
action rebind_source():
    local selected = []
    selected.push(objects[0])
    objects = []
    count = selected[0].x
    selected[0].y = 9
action share_back():
    local selected = []
    selected.push(objects[0])
    local saved = selected
    selected = []
    saved[0].y = 11
    count = saved.length
action overflow_selection():
    local selected = []
    for item in objects:
        selected.push(item)
        selected.push(item)
    count = 99
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("collect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["objects"][0]["y"], 7);
    preview.invoke("collect_indexed", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    preview.invoke("share_back", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    assert_eq!(preview.state()["objects"][0]["y"], 11);
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    for _ in 0..256 {
        full.invoke("add", &[]).unwrap();
    }
    full.invoke("overflow_selection", &[]).unwrap();
    assert_eq!(full.state()["count"], 99);
    full.invoke("add", &[]).unwrap();
    let error = full.invoke("overflow_selection", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("capacity 1024"), "{error:#}");
    assert_eq!(full.state()["count"], 514);
    preview.invoke("rebind_source", &[]).unwrap();
    assert_eq!(preview.state()["objects"].as_array().unwrap().len(), 0);
    assert_eq!(preview.state()["count"], 3);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_add(); game.a_collect();
    assert_eq!(game.f_count, 2.0);
    assert_eq!(game.f_objects[0].borrow().f_y, 7.0);
    game.a_collect_indexed();
    assert_eq!(game.f_objects[0].borrow().f_x, 3.0);
    game.a_share_back(); assert_eq!(game.f_count, 1.0);
    assert_eq!(game.f_objects[0].borrow().f_y, 11.0);
    let mut full = State::default();
    for _ in 0..256 {{ full.a_add(); }}
    full.a_overflow_selection(); assert_eq!(full.f_count, 99.0);
    full.a_add();
    full.a_overflow_selection(); assert!(full.f_collection_error.as_deref().unwrap().contains("capacity 1024"));
    assert_eq!(full.f_count, 514.0);
    game.a_rebind_source();
    assert!(game.f_objects.is_empty()); assert_eq!(game.f_count, 3.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-filter-model-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn added_nested_record_captures_scene_model_array() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    a_values = [1,2]\n    camera = {\"x\":1,\"y\":2}\n    count = 0\n    index = 1",
    );
    let source = format!(
        r#"{source}
action make_backdrop():
    local selected = []
    for item in objects:
        if item.x < 4:
            selected.push(item)
    camera.backdrop = {{"x":camera.x,"things":selected}}
    selected[0].y = 7
    selected = []
action shift_backdrop():
    camera.backdrop.x = camera.backdrop.x + 2
    camera.backdrop.things[0].x += 3
action inspect_backdrop():
    local saved = camera.backdrop.things
    count = len(saved)
    for item in camera.backdrop.things:
        item.y += 1
    for i in range(0, camera.backdrop.things.length):
        camera.backdrop.things[i].y += 1
action extend_backdrop():
    camera.backdrop.things.push(objects[1])
action replace_backdrop():
    local old = camera.backdrop.things
    local selected = []
    selected.push(objects[1])
    camera.backdrop = {{"x":8,"things":selected}}
    old[0].y = 12
action whole_camera():
    local selected = []
    selected.push(objects[0])
    camera = {{"x":3,"y":4,"backdrop":{{"x":5,"things":selected}}}}
action rebind_models():
    objects = []
    count = camera.backdrop.things[0].x
action reset_camera():
    camera = {{"x":3,"y":4}}
action bad_replacement():
    local selected = []
    selected.push(objects[0])
    camera.backdrop = {{"x":a_values[index],"things":selected}}
action read_missing():
    count = camera.backdrop.things[0].x
action use_missing():
    for item in camera.backdrop.things:
        count += 1
    camera.backdrop.things.push(objects[1])
    if camera.backdrop.things.length == null:
        count = 17
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("make_backdrop", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["y"], 7);
    preview.invoke("shift_backdrop", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 5);
    preview.invoke("inspect_backdrop", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    assert_eq!(preview.state()["objects"][0]["y"], 9);
    preview.invoke("extend_backdrop", &[]).unwrap();
    assert_eq!(
        preview.state()["camera"]["backdrop"]["things"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    preview.invoke("rebind_models", &[]).unwrap();
    assert_eq!(preview.state()["count"], 5);
    preview.invoke("reset_camera", &[]).unwrap();
    assert!(preview.state()["camera"].get("backdrop").is_none());
    preview.invoke("use_missing", &[]).unwrap();
    assert_eq!(preview.state()["count"], 17);
    assert!(preview.invoke("read_missing", &[]).is_err());
    let (mut failed, _) = Interpreter::new(&doc, "demo").unwrap();
    failed.invoke("add", &[]).unwrap();
    failed.invoke("make_backdrop", &[]).unwrap();
    failed.invoke("far_index", &[]).unwrap();
    assert!(failed.invoke("bad_replacement", &[]).is_err());
    assert_eq!(failed.state()["camera"]["backdrop"]["x"], 1);
    assert_eq!(failed.state()["camera"]["backdrop"]["things"][0]["y"], 7);
    let (mut replaced, _) = Interpreter::new(&doc, "demo").unwrap();
    replaced.invoke("add", &[]).unwrap();
    replaced.invoke("make_backdrop", &[]).unwrap();
    replaced.invoke("replace_backdrop", &[]).unwrap();
    assert_eq!(replaced.state()["objects"][0]["y"], 12);
    assert_eq!(replaced.state()["camera"]["backdrop"]["things"][0]["x"], 4);
    replaced.invoke("whole_camera", &[]).unwrap();
    assert_eq!(replaced.state()["camera"]["backdrop"]["things"][0]["y"], 12);
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    full.invoke("add", &[]).unwrap();
    full.invoke("make_backdrop", &[]).unwrap();
    for _ in 0..1023 {
        full.invoke("extend_backdrop", &[]).unwrap();
    }
    assert_eq!(
        full.state()["camera"]["backdrop"]["things"]
            .as_array()
            .unwrap()
            .len(),
        1024
    );
    assert!(full.invoke("extend_backdrop", &[]).is_err());
    assert_eq!(
        full.state()["camera"]["backdrop"]["things"]
            .as_array()
            .unwrap()
            .len(),
        1024
    );
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_add(); game.a_make_backdrop();
    assert_eq!(game.f_objects[0].borrow().f_y, 7.0);
    game.a_shift_backdrop();
    assert_eq!(game.f_objects[0].borrow().f_x, 5.0);
    game.a_inspect_backdrop();
    assert_eq!(game.f_count, 1.0); assert_eq!(game.f_objects[0].borrow().f_y, 9.0);
    game.a_extend_backdrop();
    assert_eq!(game.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow().len(), 2);
    game.a_rebind_models(); assert_eq!(game.f_count, 5.0);
    game.a_reset_camera(); assert!(game.f_camera.f_backdrop.is_none());
    game.a_use_missing(); assert_eq!(game.f_count, 17.0);
    game.a_read_missing(); assert!(game.f_collection_error.is_some());
    let mut failed = State::default();
    failed.a_add(); failed.a_make_backdrop(); failed.a_far_index(); failed.a_bad_replacement();
    assert!(failed.f_collection_error.is_some());
    assert_eq!(failed.f_camera.f_backdrop.as_ref().unwrap().f_x, 1.0);
    assert_eq!(failed.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow()[0].borrow().f_y, 7.0);
    let mut replaced = State::default();
    replaced.a_add(); replaced.a_make_backdrop(); replaced.a_replace_backdrop();
    assert_eq!(replaced.f_objects[0].borrow().f_y, 12.0);
    assert_eq!(replaced.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow()[0].borrow().f_x, 4.0);
    replaced.a_whole_camera();
    assert_eq!(replaced.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow()[0].borrow().f_y, 12.0);
    let mut full = State::default();
    full.a_add(); full.a_make_backdrop();
    for _ in 0..1023 {{ full.a_extend_backdrop(); }}
    assert_eq!(full.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow().len(), 1024);
    full.a_extend_backdrop(); assert!(full.f_collection_error.is_some());
    assert_eq!(full.f_camera.f_backdrop.as_ref().unwrap().f_things.borrow().len(), 1024);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-added-model-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn added_nested_model_array_rejects_unsafe_operations() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    camera = {\"x\":1}\n    count = 0\n    index = 1",
    );
    for action in [
        "camera.backdrop = null",
        "camera.backdrop.things = []",
        "camera.backdrop = {\"x\":2,\"things\":[]}",
        "camera.backdrop = {\"x\":2,\"things\":objects}",
        "camera.backdrop = {\"x\":\"wrong\",\"things\":objects}",
        "camera.backdrop = {\"x\":2}",
        "for item in camera.backdrop.things:\n        camera = {\"x\":2}",
        "for item in camera.backdrop.things:\n        camera.backdrop = {\"x\":2,\"things\":[]}",
        "for item in camera.backdrop.things:\n        camera.backdrop.things.push(item)",
    ] {
        let doc = parse_rune(&format!(
            r#"{source}
action create():
    local selected = []
    selected.push(objects[0])
    camera.backdrop = {{"x":camera.x,"things":selected}}
action invalid():
    {action}
"#
        ))
        .unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{action}");
    }
}

#[test]
fn nullable_record_holds_shared_model_array_across_actions() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    count = 0\n    challenge = null\n    index = 1",
    );
    let source = format!(
        r#"{source}
action build_challenge():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    challenge = {{"pieces":pieces,"age":0}}
    if pieces[0].visible == null:
        count = 5
    pieces.push({{"x":2,"y":2,"model":"green"}})
    for piece in pieces:
        objects.push(piece)
    pieces = []
action build_other():
    local parts = []
    parts.push({{"x":6,"y":2,"model":"red"}})
    challenge = {{"pieces":parts,"age":1}}
    objects.push(parts[0])
action update_challenge():
    local record = challenge
    local pieces = record.pieces
    for piece in pieces:
        piece.x += 3
    count = len(pieces)
action change_challenge(record):
    local pieces = record.pieces
    pieces[0].visible = false
    pieces.push({{"x":9,"y":2,"model":"red"}})
action call_challenge():
    call change_challenge challenge
action detach_challenge():
    local pieces = challenge.pieces
    local kept = pieces
    pieces = remove_at(pieces, 0)
    if pieces.length == 2 && kept.length == 3:
        count = 10
    challenge = null
    kept[0].x = 12
    count += pieces[0].x
action invalid_challenge():
    local pieces = challenge.pieces
    count = pieces[99].x
action missing_challenge():
    local pieces = challenge.pieces
    count = len(pieces)
action missing_unused():
    local pieces = challenge.pieces
    count = 42
action reset_missing():
    local pieces = challenge.pieces
    pieces = remove_at(pieces, 0)
    count = len(pieces)
action loop_missing():
    local pieces = challenge.pieces
    if pieces.length == null:
        count += 1
    for piece in pieces:
        count += piece.x
    count += 1
action push_missing():
    local pieces = challenge.pieces
    pieces.push({{"x":3,"y":2,"model":"red"}})
    count = 7
action assign_missing():
    local pieces = challenge.pieces
    pieces[0].x = 8
    count = 8
action add_challenge_piece():
    local pieces = challenge.pieces
    pieces.push({{"x":0,"y":0,"model":"red"}})
action update_direct():
    local challenge_alias = challenge
    for piece in challenge_alias.pieces:
        piece.x += 2
    for i in range(0, challenge_alias.pieces.length):
        local piece = challenge_alias.pieces[i]
        piece.y += i
    challenge_alias.pieces[0].visible = false
    if challenge_alias.pieces.length == 2 && challenge_alias.pieces[0].x == 3:
        count = 11
action direct_argument(record):
    record.pieces[1].x = 14
    record.pieces[1].model = "red"
    if record.pieces[1].model == "red":
        count += 1
action call_direct():
    call direct_argument challenge
action direct_missing_loop():
    for piece in challenge.pieces:
        count += piece.x
    for i in range(0, challenge.pieces.length):
        count += i
    if challenge.pieces.length == null:
        count += 1
action direct_transfer():
    objects.push(challenge.pieces[0])
    for piece in challenge.pieces:
        objects.push(piece)
    challenge.pieces[0].x = 21
action direct_add():
    challenge.pieces.push({{"x":8,"y":2,"model":"red"}})
    if challenge.pieces.length == 3 && challenge.pieces[2].visible == null:
        count = 20
    objects.push(challenge.pieces[2])
    if challenge.pieces[2].visible == true:
        count += 1
action direct_add_missing():
    challenge.pieces.push({{"x":8,"y":2,"model":"red"}})
    count = 22
action direct_bad_index():
    count = challenge.pieces[99].x
action direct_bad_write():
    challenge.pieces[99].x = 3
action direct_length():
    count = len(challenge.pieces)
action direct_missing_index():
    count = challenge.pieces[0].x
action direct_optional_fields():
    if challenge.pieces[0].visible == null && challenge.pieces[0].z == null:
        count = 30
    challenge.pieces[0].visible = false
    challenge.pieces[0].z = 1.5
    if challenge.pieces[0].visible == false && challenge.pieces[0].z == 1.5:
        count += 1
action direct_optional_setup():
    local parts = []
    parts.push({{"x":1,"y":2,"model":"red"}})
    challenge = {{"pieces":parts,"age":0}}
    call direct_optional_fields
    objects.push(parts[0])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(logic.record_model_arrays.contains("challenge.pieces"));
    let (mut direct, _) = Interpreter::new(&doc, "demo").unwrap();
    direct.invoke("direct_missing_loop", &[]).unwrap();
    assert_eq!(direct.state()["count"], 1);
    direct.invoke("build_challenge", &[]).unwrap();
    direct.invoke("update_direct", &[]).unwrap();
    direct.invoke("call_direct", &[]).unwrap();
    assert_eq!(direct.state()["count"], 12);
    assert_eq!(direct.state()["objects"][1]["x"], 14);
    assert_eq!(direct.state()["objects"][1]["model"], "red");
    assert_eq!(direct.state()["objects"][1]["y"], 3);
    assert_eq!(direct.state()["objects"][0]["visible"], false);
    direct.invoke("direct_transfer", &[]).unwrap();
    assert_eq!(direct.state()["objects"][2]["x"], 21);
    assert_eq!(direct.state()["objects"][3]["x"], 21);
    direct.invoke("direct_add", &[]).unwrap();
    assert_eq!(direct.state()["count"], 21);
    direct.invoke("direct_length", &[]).unwrap();
    assert_eq!(direct.state()["count"], 3);
    let (mut optional, _) = Interpreter::new(&doc, "demo").unwrap();
    optional.invoke("direct_optional_setup", &[]).unwrap();
    assert_eq!(optional.state()["count"], 31);
    let (mut absent, _) = Interpreter::new(&doc, "demo").unwrap();
    absent.invoke("direct_add_missing", &[]).unwrap();
    assert_eq!(absent.state()["count"], 22);
    assert!(absent.invoke("direct_length", &[]).is_err());
    let (mut absent, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(absent.invoke("direct_missing_index", &[]).is_err());
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    invalid.invoke("build_challenge", &[]).unwrap();
    assert!(invalid.invoke("direct_bad_index", &[]).is_err());
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    invalid.invoke("build_challenge", &[]).unwrap();
    assert!(invalid.invoke("direct_bad_write", &[]).is_err());
    preview.invoke("build_challenge", &[]).unwrap();
    assert_eq!(preview.state()["count"], 5);
    preview.invoke("update_challenge", &[]).unwrap();
    preview.invoke("call_challenge", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(
        preview.state()["challenge"]["pieces"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(preview.state()["objects"][0]["x"], 4);
    assert_eq!(preview.state()["objects"][0]["visible"], false);
    preview.invoke("detach_challenge", &[]).unwrap();
    assert!(preview.state()["challenge"].is_null());
    assert_eq!(preview.state()["count"], 15);
    assert_eq!(preview.state()["objects"][0]["x"], 12);
    let (mut other, _) = Interpreter::new(&doc, "demo").unwrap();
    other.invoke("build_other", &[]).unwrap();
    other.invoke("update_challenge", &[]).unwrap();
    assert_eq!(other.state()["objects"][0]["x"], 9);
    assert!(other.invoke("invalid_challenge", &[]).is_err());
    let (mut empty, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(empty.invoke("missing_challenge", &[]).is_err());
    let (mut empty, _) = Interpreter::new(&doc, "demo").unwrap();
    empty.invoke("missing_unused", &[]).unwrap();
    assert_eq!(empty.state()["count"], 42);
    empty.invoke("reset_missing", &[]).unwrap();
    assert_eq!(empty.state()["count"], 0);
    empty.invoke("loop_missing", &[]).unwrap();
    assert_eq!(empty.state()["count"], 2);
    empty.invoke("push_missing", &[]).unwrap();
    assert_eq!(empty.state()["count"], 7);
    assert!(empty.invoke("assign_missing", &[]).is_err());
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    full.invoke("build_other", &[]).unwrap();
    for _ in 0..1023 {
        full.invoke("add_challenge_piece", &[]).unwrap();
    }
    assert_eq!(
        full.state()["challenge"]["pieces"]
            .as_array()
            .unwrap()
            .len(),
        1024
    );
    let error = full.invoke("add_challenge_piece", &[]).unwrap_err();
    assert!(format!("{error:#}").contains("capacity 1024"), "{error:#}");
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut direct = State::default();
    direct.a_direct_missing_loop();
    assert_eq!(direct.f_count, 1.0);
    direct.a_build_challenge();
    direct.a_update_direct();
    direct.a_call_direct();
    assert_eq!(direct.f_count, 12.0);
    assert_eq!(direct.f_objects[1].borrow().f_x, 14.0);
    assert_eq!(direct.f_objects[1].borrow().f_model, "red");
    assert_eq!(direct.f_objects[1].borrow().f_y, 3.0);
    assert!(!direct.f_objects[0].borrow().f_visible);
    direct.a_direct_transfer();
    assert_eq!(direct.f_objects[2].borrow().f_x, 21.0);
    assert!(std::rc::Rc::ptr_eq(&direct.f_objects[2], &direct.f_objects[3]));
    direct.a_direct_add();
    assert_eq!(direct.f_count, 21.0);
    direct.a_direct_length();
    assert_eq!(direct.f_count, 3.0);
    assert!(direct.f_collection_error.is_none());
    let mut optional = State::default();
    optional.a_direct_optional_setup();
    assert_eq!(optional.f_count, 31.0);
    assert!(optional.f_collection_error.is_none(), "{{:?}}", optional.f_collection_error);
    let mut absent = State::default();
    absent.a_direct_add_missing();
    assert_eq!(absent.f_count, 22.0);
    assert!(absent.f_collection_error.is_none());
    absent.a_direct_length();
    assert!(absent.f_collection_error.unwrap().contains("null model array challenge.pieces"));
    let mut absent = State::default();
    absent.a_direct_missing_index();
    assert!(absent.f_collection_error.unwrap().contains("null model array challenge.pieces"));
    let mut invalid = State::default();
    invalid.a_build_challenge();
    invalid.a_direct_bad_index();
    assert!(invalid.f_collection_error.unwrap().contains("invalid index"));
    let mut invalid = State::default();
    invalid.a_build_challenge();
    invalid.a_direct_bad_write();
    assert!(invalid.f_collection_error.unwrap().contains("invalid index"));
    let mut game = State::default();
    game.a_build_challenge();
    assert_eq!(game.f_count, 5.0);
    game.a_update_challenge();
    game.a_call_challenge();
    assert_eq!(game.f_count, 2.0);
    assert_eq!(game.f_challenge.as_ref().unwrap().f_pieces.borrow().len(), 3);
    assert_eq!(game.f_objects[0].borrow().f_x, 4.0);
    assert!(!game.f_objects[0].borrow().f_visible);
    game.a_detach_challenge();
    assert!(game.f_challenge.is_none());
    assert_eq!(game.f_count, 15.0);
    assert_eq!(game.f_objects[0].borrow().f_x, 12.0);
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
    let mut other = State::default();
    other.a_build_other();
    other.a_update_challenge();
    assert_eq!(other.f_objects[0].borrow().f_x, 9.0);
    other.a_invalid_challenge();
    assert!(other.f_collection_error.unwrap().contains("invalid index"));
    let mut empty = State::default();
    empty.a_missing_challenge();
    assert!(empty.f_collection_error.unwrap().contains("null model array pieces"));
    let mut empty = State::default();
    empty.a_missing_unused();
    assert_eq!(empty.f_count, 42.0);
    empty.a_reset_missing();
    assert_eq!(empty.f_count, 0.0);
    empty.a_loop_missing();
    assert_eq!(empty.f_count, 2.0);
    empty.a_push_missing();
    assert_eq!(empty.f_count, 7.0);
    assert!(empty.f_collection_error.is_none());
    empty.a_assign_missing();
    assert!(empty.f_collection_error.unwrap().contains("null model array pieces"));
    let mut full = State::default();
    full.a_build_other();
    for _ in 0..1023 {{ full.a_add_challenge_piece(); }}
    full.a_add_challenge_piece();
    assert!(full.f_collection_error.unwrap().contains("capacity 1024"));
}}
"#,
        logic.source, scene.bindings, first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record_model_array.rs");
    let binary = dir.path().join("record_model_array");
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
fn record_model_arrays_reject_null_nested_references() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    count = 0\n    challenge = null\n    index = 1",
    );
    let source = format!(
        r#"{source}
action build_challenge():
    local pieces = []
    local base = {{"x":1,"y":2,"model":"red"}}
    objects.push(base)
    pieces.push({{"x":2,"y":2,"model":"red","base":base}})
    pieces.push({{"x":2,"y":2,"model":"red","base":null}})
    local saved = pieces
    challenge = {{"pieces":saved}}
    objects.push(pieces[0])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile(&doc, "demo").unwrap_err();
    assert!(
        format!("{error:#}")
            .contains("nested model references require a shared local model record"),
        "{error:#}"
    );
}

#[test]
fn direct_record_array_access_rejects_reference_invalidation() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    count = 0\n    challenge = null\n    index = 1",
    );
    for body in [
        "for piece in c.pieces:\n        c.pieces.push({\"x\":0,\"y\":0,\"model\":\"red\"})",
        "for piece in c.pieces:\n        local other = c.pieces\n        delete other[0]",
        "for piece in c.pieces:\n        local alias = c\n        alias.pieces.push({\"x\":0,\"y\":0,\"model\":\"red\"})",
        "for piece in c.pieces:\n        call resize c",
        "local piece = c.pieces[0]\n    call resize c\n    count = piece.x",
        "local piece = c.pieces[0]\n    call reset\n    count = piece.x",
    ] {
        let doc = parse_rune(&format!(r#"{source}
action build_challenge():
    local pieces = []
    pieces.push({{"x":1,"y":2,"model":"red"}})
    challenge = {{"pieces":pieces}}
    objects.push(pieces[0])
action resize(record):
    local saved = record.pieces
    saved.push({{"x":0,"y":0,"model":"red"}})
action reset():
    challenge = null
action run():
    local c = challenge
    {body}
"#)).unwrap();
        let error = native_logic::compile(&doc, "demo").unwrap_err();
        assert!(format!("{error:#}").contains("cannot resize")
            || format!("{error:#}").contains("cannot replace")
            || format!("{error:#}").contains("may replace"), "{body}: {error:#}");
    }
}

#[test]
fn local_models_link_multiple_scene_collections_by_index() {
    let source = SOURCE
        .replace(
            "things = [\"objects\"]",
            "things = [\"objects\", \"mirrors\"]",
        )
        .replace(
            "    objects = []\n    count = 0",
            "    objects = []\n    mirrors = []\n    count = 0",
        );
    let source = format!(
        r#"{source}
action build_local_models():
    local pieces = []
    pieces.push({{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}})
    objects.push(pieces[0])
    mirrors.push(pieces[0])
    mirrors[0].x = 7
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_models", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 7);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_build_local_models();
    assert!(std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_mirrors[0]));
    assert_eq!(game.f_objects[0].borrow().f_x, 7.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_model_links.rs");
    let binary = dir.path().join("local_model_links");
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
fn local_model_records_share_identity_with_scene() {
    let source = SOURCE
        .replace(
            "things = [\"objects\"]",
            "things = [\"objects\", \"mirrors\"]",
        )
        .replace(
            "    objects = []\n    count = 0",
            "    objects = []\n    mirrors = []\n    count = 0",
        );
    let source = format!(
        r#"{source}
action change_local(item):
    item.x += 1
action build_local_record():
    local base = {{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}}
    base.x = base.x + 1
    objects.push(base)
    mirrors.push(base)
    base.x += objects[0].x
    call change_local base
    local alias = base
    alias.y = 6
    count = mirrors[0].x + objects[0].y
action update_local_record():
    objects[0].x += 2
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_record", &[]).unwrap();
    assert_eq!(preview.state()["count"], 11);
    preview.invoke("update_local_record", &[]).unwrap();
    assert_eq!(preview.state()["mirrors"][0]["x"], 7);
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let preview_first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_local_record();
    assert_eq!(game.f_count, 11.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_mirrors[0]));
    game.a_update_local_record();
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source, scene.bindings, preview_first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_shared_record.rs");
    let binary = dir.path().join("local_shared_record");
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
fn conditional_model_collections_capture_shared_objects_without_moving_state() {
    let source = r##"
@Palette/colors
colors = {"r":"#ff0000"}
@Model/red
palette = colors
blocks:
    {"from":[0,0,0],"size":[1,1,1],"color":"r"}
@Scene/demo
logic = demo
camera = player
things = ["objects","other"]
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0}
    objects = []
    other = []
    which = true
    count = 0
action initialize():
    local item = {"x":2,"y":0,"model":"red"}
    objects.push(item)
    other.push(item)
action select():
    local incoming = which ? objects : other
    count = incoming[0].x
action toggle():
    which = false
    objects[0].x = 7
"##;
    let doc = parse_rune(source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("select", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("toggle", &[]).unwrap();
    preview.invoke("select", &[]).unwrap();
    assert_eq!(preview.state()["count"], 7);
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"guppie-conditional-model-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), format!(r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_select();
    assert_eq!(game.f_count, 2.0);
    game.a_toggle();
    game.a_select();
    assert_eq!(game.f_count, 7.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_other[0]));
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#, logic.source)).unwrap();
    let output = Command::new("cargo").args(["run", "--quiet", "--offline"])
        .current_dir(dir.path()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn implicit_model_arrays_share_objects_and_rebind() {
    let source = format!(
        r#"{SOURCE}
action before_setup():
    pending.push({{"x":0,"y":0,"model":"red"}})
    for item in pending:
        count += 1
action invalid_pending_index():
    count = pending[0].x
action build_pending():
    pending = []
    for lane in range(2):
        local item = {{"x":lane,"y":0,"model":"red","lane":lane}}
        pending.push(item)
        if pending[lane].visible == null:
            count += 1
        objects.push(item)
action update_pending():
    local lane = 0
    for item in pending:
        item.model = item.lane == lane ? "green" : "red"
        item.lane += 2
        item.x = item.lane
    for i in range(0, pending.length):
        pending[i].y = i
    local selected = pending[1]
    selected.lane += 1
    objects[0].lane += 4
    count = pending[0].lane
    call shift_pending pending[0]
action shift_pending(item):
    item.x += 1
action rebind_pending():
    pending = []
    local item = {{"x":9,"y":0,"model":"green","lane":8}}
    pending.push(item)
    objects.push(item)
action replace_from_pending():
    objects = pending
action prepare_optional_pending():
    pending = []
    local item = {{"x":1,"y":0,"model":"red","lane":1}}
    pending.push(item)
action update_optional_pending():
    if pending[0].visible == null && pending[0].dissolve == null:
        count = 10
    pending[0].visible = false
    pending[0].dissolve = 0.5
    if pending[0].visible == false && pending[0].dissolve == 0.5:
        count += 1
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("pending").is_none());
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(invalid.invoke("invalid_pending_index", &[]).is_err());
    preview.invoke("before_setup", &[]).unwrap();
    assert!(preview.state().get("pending").is_none());
    preview.invoke("build_pending", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("update_pending", &[]).unwrap();
    assert_eq!(preview.state()["count"], 6);
    assert_eq!(preview.state()["pending"][0]["lane"], 6);
    assert_eq!(preview.state()["objects"][1]["lane"], 4);
    assert_eq!(preview.state()["objects"][0]["model"], "green");
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    preview.invoke("rebind_pending", &[]).unwrap();
    assert_eq!(preview.state()["pending"].as_array().unwrap().len(), 1);
    assert_eq!(preview.state()["objects"][0]["lane"], 6);
    let (mut copied, _) = Interpreter::new(&doc, "demo").unwrap();
    copied.invoke("prepare_optional_pending", &[]).unwrap();
    copied.invoke("update_optional_pending", &[]).unwrap();
    assert_eq!(copied.state()["count"], 11);
    copied.invoke("replace_from_pending", &[]).unwrap();
    assert_eq!(copied.state()["objects"].as_array().unwrap().len(), 1);
    assert_eq!(copied.state()["objects"][0]["dissolve"], 0.5);
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_bytes = scene
        .plan
        .encode(preview.state())
        .unwrap()
        .into_iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2;
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    let mut copied = State::default();
    copied.a_prepare_optional_pending();
    copied.a_update_optional_pending();
    assert_eq!(copied.f_count, 11.0);
    copied.a_replace_from_pending();
    assert_eq!(copied.f_objects.len(), 1);
    assert!(std::rc::Rc::ptr_eq(&copied.f_objects[0], &copied.f_pending.as_ref().unwrap()[0]));
    assert_eq!(copied.f_objects[0].borrow().f_dissolve, 0.5);
    assert!(copied.f_collection_error.is_none(), "{{:?}}", copied.f_collection_error);
    assert!(game.f_pending.is_none());
    let mut invalid = State::default();
    invalid.a_invalid_pending_index();
    assert!(invalid.f_collection_error.as_deref().unwrap().contains("pending"));
    game.a_before_setup();
    assert!(game.f_pending.is_none());
    game.a_build_pending();
    assert_eq!(game.f_count, 2.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_pending.as_ref().unwrap()[0], &game.f_objects[0]));
    game.a_update_pending();
    assert_eq!(game.f_count, 6.0);
    assert_eq!(game.f_objects[1].borrow().f_extra["lane"], 4.0);
    assert_eq!(game.f_objects[0].borrow().f_model, "green");
    assert_eq!(game.f_objects[0].borrow().f_x, 3.0);
    game.a_rebind_pending();
    assert_eq!(game.f_pending.as_ref().unwrap().len(), 1);
    assert_eq!(game.f_objects[0].borrow().f_extra["lane"], 6.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_pending.as_ref().unwrap()[0], &game.f_objects[2]));
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    let mut bytes = None;
    game.upload(|name, offset, data| {{
        if name == "objects" && offset == 0 {{ bytes = Some(data.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(bytes.unwrap(), {:?});
}}
"#,
        logic.source, scene.bindings, preview_bytes
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"guppie-implicit-model-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), harness).unwrap();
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
fn implicit_generic_array_merges_omitted_fields_across_actions() {
    let source = format!(
        r#"{SOURCE}
action a_create():
    saved = [{{"id":1}}]
    if saved[0].flag == null:
        count = 1
action b_add():
    local suffix = "extra"
    saved.push({{"id":2,"flag":false,"label":"","score":0,"note":suffix}})
action c_update():
    saved[0].flag = false
    saved[0].label = "set"
    saved[0].score = 0
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("a_create", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    assert!(preview.state()["saved"][0].get("flag").is_none());
    preview.invoke("b_add", &[]).unwrap();
    assert_eq!(preview.state()["saved"][1]["flag"], false);
    assert_eq!(preview.state()["saved"][1]["label"], "");
    assert_eq!(preview.state()["saved"][1]["score"], 0);
    assert_eq!(preview.state()["saved"][1]["note"], "extra");
    preview.invoke("c_update", &[]).unwrap();
    assert_eq!(preview.state()["saved"][0]["label"], "set");
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_a_create();
    assert_eq!(game.f_count, 1.0);
    assert!(game.f_saved.as_ref().unwrap()[0].f_flag.is_none());
    game.a_b_add();
    assert_eq!(game.f_saved.as_ref().unwrap()[1].f_flag, Some(false));
    assert_eq!(game.f_saved.as_ref().unwrap()[1].f_label.as_deref(), Some(""));
    assert_eq!(game.f_saved.as_ref().unwrap()[1].f_score, Some(0.0));
    assert_eq!(game.f_saved.as_ref().unwrap()[1].f_note.as_deref(), Some("extra"));
    game.a_c_update();
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_label.as_deref(), Some("set"));
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-optional-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_generic_array_optional_shape_is_independent_of_first_record() {
    for (first, second) in [
        (r#"{"id":1}"#, r#"{"id":2,"flag":false}"#),
        (r#"{"id":2,"flag":false}"#, r#"{"id":1}"#),
    ] {
        let source = format!(
            r#"{SOURCE}
action create():
    saved = [{first}, {second}]
    count = saved.length
"#
        );
        let doc = parse_rune(&source).unwrap();
        let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
        preview.invoke("create", &[]).unwrap();
        assert_eq!(preview.state()["saved"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn implicit_generic_array_optional_fields_reject_null_and_incompatible_types() {
    for statement in [
        r#"saved.push({"id":3,"flag":null})"#,
        r#"saved.push({"id":3,"flag":"wrong"})"#,
        r#"saved.push({"id":3,"flag":saved[1].flag})"#,
        r#"saved.push({"id":3,"flag":true,"extra":["x"]})"#,
        "saved[0].flag = null",
        "saved[0].flag = saved[1].flag",
        "for item in saved:\n        item.flag = null",
        "local item = saved[0]\n    item.flag = null",
        "call set_null saved[0]",
    ] {
        let helper = if statement.starts_with("call ") {
            "action set_null(item):\n    item.flag = null\n"
        } else {
            ""
        };
        let source = format!(
            r#"{SOURCE}
action a_create():
    saved = [{{"id":1}}, {{"id":2,"flag":false}}]
action b_bad():
    {statement}
{helper}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "demo").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn implicit_generic_array_snapshots_match_native() {
    let source = format!(
        r#"{SOURCE}
action build_saved():
    saved = []
    for item in objects:
        saved.push({{"x":item.x,"live":item.alive}})
action mark_alive():
    for item in objects:
        item.alive = true
action before_saved():
    saved.push({{"x":player.x,"live":objects[0].alive}})
    for pose in saved:
        count += 1
action bad_saved():
    count = saved[0].x
action overflow_saved():
    saved = []
    count = 1025
    for i in range(0, count):
        saved.push({{"x":player.x,"live":true}})
action update_saved():
    for index in range(saved.length):
        local pose = saved[index]
        pose.x += 1
        if pose.live:
            count += pose.x
    call adjust_saved saved[0]
action adjust_saved(pose):
    pose.x += 2
action clear_saved():
    saved = []
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("saved").is_none());
    preview.invoke("before_saved", &[]).unwrap();
    assert!(preview.state().get("saved").is_none());
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(invalid.invoke("bad_saved", &[]).is_err());
    let (mut overflow, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(overflow
        .invoke("overflow_saved", &[])
        .unwrap_err()
        .to_string()
        .contains("capacity 1024"));
    preview.invoke("add", &[]).unwrap();
    preview.invoke("mark_alive", &[]).unwrap();
    preview.invoke("build_saved", &[]).unwrap();
    preview.invoke("update_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 10);
    assert_eq!(preview.state()["saved"][0]["x"], 5);
    preview.invoke("clear_saved", &[]).unwrap();
    assert_eq!(preview.state()["saved"].as_array().unwrap().len(), 0);
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_saved.is_none());
    game.a_before_saved();
    assert!(game.f_saved.is_none());
    let mut invalid = State::default();
    invalid.a_bad_saved();
    assert!(invalid.f_collection_error.as_deref().unwrap().contains("saved"));
    let mut overflow = State::default();
    overflow.a_overflow_saved();
    assert!(overflow.f_collection_error.as_deref().unwrap().contains("capacity 1024"));
    game.a_add();
    game.a_mark_alive();
    game.a_build_saved();
    game.a_update_saved();
    assert_eq!(game.f_count, 10.0);
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_x, 5.0);
    game.a_clear_saved();
    assert!(game.f_saved.as_ref().unwrap().is_empty());
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-generic-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_generic_array_used_in_its_creating_action_is_state() {
    let source = format!(
        r#"{SOURCE}
action make_saved():
    saved = [{{"x":2,"live":true}}, {{"x":4,"live":false}}]
    saved[0].x += 3
    count = saved[0].x
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("saved").is_none());
    preview.invoke("make_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 5);
    assert_eq!(preview.state()["saved"][0]["x"], 5);
    preview.invoke("make_saved", &[]).unwrap();
    assert_eq!(preview.state()["saved"][0]["x"], 5);
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_saved.is_none());
    game.a_make_saved();
    assert_eq!(game.f_count, 5.0);
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_x, 5.0);
    game.a_make_saved();
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_x, 5.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-local-use-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_generic_array_record_shares_array_across_rebinding() {
    let source = format!(
        r#"{}
action make_panel():
    entries = [{{"label":"one","args":["alpha"]}}]
    panel = {{"title":"menu","items":entries}}
action append_entry():
    entries.push({{"label":"two","args":["beta"]}})
    entries[0].label = "updated"
    for item in entries:
        item.label = "shared"
action replace_entries():
    entries = [{{"label":"new","args":["gamma"]}}]
action replace_panel():
    panel = {{"title":"new menu","items":entries}}
action clear_entries():
    entries = []
action read_panel():
    count = panel.items.length + 0
"#,
        SOURCE.replacen("    count = 0\n", "    panel = null\n    count = 0\n", 1)
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("make_panel", &[]).unwrap();
    preview.invoke("append_entry", &[]).unwrap();
    assert_eq!(preview.state()["panel"]["items"][0]["label"], "shared");
    preview.invoke("read_panel", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("replace_entries", &[]).unwrap();
    preview.invoke("read_panel", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("replace_panel", &[]).unwrap();
    preview.invoke("read_panel", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    preview.invoke("clear_entries", &[]).unwrap();
    preview.invoke("read_panel", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_make_panel();
    game.a_append_entry();
    assert_eq!(game.f_panel.as_ref().unwrap().f_items.borrow()[0].f_label, "shared");
    game.a_read_panel();
    assert_eq!(game.f_count, 2.0);
    game.a_replace_entries();
    game.a_read_panel();
    assert_eq!(game.f_count, 2.0);
    game.a_replace_panel();
    game.a_read_panel();
    assert_eq!(game.f_count, 1.0);
    game.a_clear_entries();
    game.a_read_panel();
    assert_eq!(game.f_count, 1.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-shared-generic-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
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
fn model_record_infers_directly_assigned_renderer_fields() {
    let source = r#"
@Logic/game
state:
    actor = {"x":1,"y":2,"model":"red"}
    absent = false
    positive = true
    result = 0
action inspect():
    absent = actor.pitch == null
    positive = actor.pitch > 0
action update():
    actor.pitch = 30
    actor.visible = false
    actor.dissolve = 0
action read():
    result = sin(actor.pitch)
action replace():
    actor = {"x":3,"y":4,"model":"red"}
action replace_with_pitch():
    actor = {"x":5,"y":6,"model":"red","pitch":45}
"#;
    let doc = parse_rune(source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert_eq!(preview.state()["positive"], false);
    assert!(preview.state()["actor"].get("pitch").is_none());
    preview.invoke("update", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], false);
    assert_eq!(preview.state()["positive"], true);
    assert_eq!(preview.state()["actor"]["pitch"], 30);
    assert_eq!(preview.state()["actor"]["visible"], false);
    preview.invoke("read", &[]).unwrap();
    assert!((preview.state()["result"].as_f64().unwrap() - 0.5).abs() < 1e-10);
    preview.invoke("replace", &[]).unwrap();
    assert!(preview.state()["actor"].get("pitch").is_none());
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert_eq!(preview.state()["positive"], false);
    preview.invoke("replace_with_pitch", &[]).unwrap();
    assert_eq!(preview.state()["actor"]["pitch"], 45);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_inspect(); assert!(game.f_absent); assert!(!game.f_positive);
    assert!(game.f_actor.f_pitch.is_none());
    game.a_update(); game.a_inspect(); assert!(!game.f_absent); assert!(game.f_positive);
    assert_eq!(game.f_actor.f_pitch, Some(30.0));
    assert_eq!(game.f_actor.f_visible, Some(false));
    game.a_read(); assert!((game.f_result - 0.5).abs() < 1e-10);
    game.a_replace(); game.a_inspect(); assert!(game.f_absent); assert!(!game.f_positive);
    game.a_replace_with_pitch(); assert_eq!(game.f_actor.f_pitch, Some(45.0));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-model-direct-fields-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n").unwrap();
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
fn model_record_direct_renderer_fields_reject_unsafe_assignments() {
    for action in [
        r#"actor.pitch = null"#,
        r#"actor.pitch = "bad""#,
        r#"actor.pitch += 1"#,
        r#"actor.visible = 1"#,
        r#"actor.custom = 1"#,
        "actor.pitch = 30\n    actor = {\"x\":1,\"y\":2,\"model\":\"red\",\"pitch\":null}",
        "actor.pitch = 30\n    actor = {\"x\":1,\"y\":2,\"model\":\"red\",\"pitch\":\"bad\"}",
    ] {
        let source = format!(
            r#"
@Logic/game
state:
    actor = {{"x":1,"y":2,"model":"red"}}
action bad():
    {action}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn added_empty_array_field_preserves_absence_and_checked_length() {
    let source = r#"
@Logic/game
state:
    hud = {"title":"ready"}
    count = 7
    absent = false
action inspect():
    absent = hud.slots.length == null
action length():
    count = len(hud.slots)
action range_length():
    for i in range(0, len(hud.slots)):
        count += 1
action show():
    hud = {"title":"open","slots":[]}
action hide():
    hud = {"title":"ready"}
action replace():
    hud.slots = []
action fail():
    hud = {"slots":[],"title":["bad"][9]}
"#;
    let doc = parse_rune(source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.invoke("length", &[]).is_err());
    let (mut absent_range, _) = Interpreter::new(&doc, "game").unwrap();
    assert!(absent_range.invoke("range_length", &[]).is_err());
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("show", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], false);
    preview.invoke("length", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("range_length", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["slots"], serde_json::json!([]));
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "open");
    let (mut preview, _) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("replace", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["slots"], serde_json::json!([]));
    preview.invoke("hide", &[]).unwrap();
    assert!(preview.state()["hud"].get("slots").is_none());
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_inspect(); assert!(game.f_absent);
    game.a_length(); assert!(game.f_collection_error.is_some());
    game.f_collection_error = None; game.a_range_length();
    assert!(game.f_collection_error.is_some());
    game.f_collection_error = None;
    game.a_show(); game.a_inspect(); assert!(!game.f_absent);
    game.a_length(); assert_eq!(game.f_count, 0.0);
    game.a_range_length(); assert_eq!(game.f_count, 0.0);
    game.a_fail(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_title, "open");
    game.f_collection_error = None; game.a_hide();
    assert!(game.f_hud.f_slots.is_none());
    game.a_replace(); assert!(game.f_hud.f_slots.is_some());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-added-empty-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n").unwrap();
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
fn added_empty_array_rejects_nonempty_null_and_aliases() {
    for action in [
        r#"hud = {"title":"x","slots":[1]}"#,
        r#"hud = {"title":"x","slots":null}"#,
        r#"hud.slots.push("x")"#,
        r#"local alias = hud.slots"#,
        r#"count = hud.slots[0]"#,
        r#"hud.slots = ["x"]"#,
        r#"hud.slots = [{"value":1}]"#,
        "for item in hud.slots:\n        count += 1",
    ] {
        let source = format!(
            r#"
@Logic/game
state:
    hud = {{"title":"ready"}}
    count = 0
action show():
    hud = {{"title":"open","slots":[]}}
action bad():
    {action}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{action}"
        );
    }
}

#[test]
fn added_record_with_implicit_array_preserves_identity_and_absence() {
    let source = format!(
        r#"{prefix}
action build():
    entries = [{{"label":"one","args":[1]}}]
action build_empty():
    entries = []
action fill():
    for i in range(0, 1024):
        entries.push({{"label":"filler","args":[i]}})
action show():
    hud = {{"title":"show","grid":{{"title":"menu","items":entries,"columns":2}}}}
action append():
    entries.push({{"label":"two","args":[2]}})
action rebind():
    entries = [{{"label":"new","args":[3]}}]
action inspect():
    absent = hud.grid == null
    if hud.grid != null:
        count = len(hud.grid.items)
action inspect_absent():
    count = len(hud.grid.items)
action clear_hud():
    hud = {{"title":"empty"}}
action fail():
    hud = {{"grid":{{"title":"new","items":entries,"columns":2}},"title":["bad"][9]}}
"#,
        prefix = SOURCE.replacen(
            "    count = 0\n",
            "    hud = {\"title\":\"empty\"}\n    absent = false\n    count = 0\n",
            1,
        )
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    assert!(preview.invoke("inspect_absent", &[]).is_err());
    assert!(preview.invoke("show", &[]).is_err());
    let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build", &[]).unwrap();
    preview.invoke("show", &[]).unwrap();
    preview.invoke("append", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["hud"]["grid"]["items"][1]["label"], "two");
    preview.invoke("rebind", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert!(preview.invoke("fail", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "show");
    let (mut cleared, _) = Interpreter::new(&doc, "demo").unwrap();
    cleared.invoke("build", &[]).unwrap();
    cleared.invoke("show", &[]).unwrap();
    cleared.invoke("clear_hud", &[]).unwrap();
    assert!(cleared.state()["hud"].get("grid").is_none());
    let (mut full, _) = Interpreter::new(&doc, "demo").unwrap();
    full.invoke("build_empty", &[]).unwrap();
    full.invoke("show", &[]).unwrap();
    full.invoke("inspect", &[]).unwrap();
    assert_eq!(full.state()["count"], 0);
    full.invoke("fill", &[]).unwrap();
    full.invoke("inspect", &[]).unwrap();
    assert_eq!(full.state()["count"], 1024);
    assert!(full.invoke("append", &[]).is_err());
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_inspect(); assert!(game.f_absent);
    game.a_inspect_absent(); assert!(game.f_collection_error.is_some());
    game.f_collection_error = None;
    game.a_show(); assert!(game.f_collection_error.as_deref().unwrap().contains("uninitialized"));
    game.f_collection_error = None;
    game.a_build(); game.a_show();
    assert!(std::rc::Rc::ptr_eq(game.f_entries.as_ref().unwrap(),
        &game.f_hud.f_grid.as_ref().unwrap().f_items));
    game.a_append(); game.a_inspect(); assert_eq!(game.f_count, 2.0);
    game.a_rebind(); game.a_inspect(); assert_eq!(game.f_count, 2.0);
    assert!(!std::rc::Rc::ptr_eq(game.f_entries.as_ref().unwrap(),
        &game.f_hud.f_grid.as_ref().unwrap().f_items));
    game.a_fail(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_title, "show");
    game.f_collection_error = None; game.a_clear_hud();
    assert!(game.f_hud.f_grid.is_none());
    let mut full = State::default();
    full.a_build_empty(); full.a_show(); full.a_inspect();
    assert_eq!(full.f_count, 0.0);
    full.a_fill(); full.a_inspect(); assert_eq!(full.f_count, 1024.0);
    full.a_append(); assert!(full.f_collection_error.is_some());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-added-record-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn added_record_implicit_array_rejects_unsupported_operations() {
    for action in [
        r#"hud = {"title":"x","grid":{"title":"menu","items":[]}}"#,
        r#"hud = {"title":"x","grid":{"title":"menu"}}"#,
        r#"hud = {"title":"x","grid":{"title":"menu","items":null}}"#,
        r#"hud = {"title":"x","grid":null}"#,
        r#"other = [{"label":"other"}]
    hud = {"title":"x","grid":{"title":"menu","items":other}}"#,
        r#"hud.grid.items = entries"#,
        r#"hud.grid.items.push({"label":"x"})"#,
        r#"local alias = hud.grid.items"#,
        r#"count = hud.grid.items[0].label"#,
        "local entries = [{\"label\":\"shadow\"}]\n    hud = {\"title\":\"x\",\"grid\":{\"title\":\"menu\",\"items\":entries}}",
    ] {
        let source = format!(r#"{prefix}
action build():
    entries = [{{"label":"one"}}]
action show():
    hud = {{"title":"show","grid":{{"title":"menu","items":entries}}}}
action bad():
    {action}
"#, prefix = SOURCE.replacen("    count = 0\n", "    hud = {\"title\":\"empty\"}\n    count = 0\n", 1));
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile_metadata(&doc, "demo").is_err(), "{action}");
    }
}

#[test]
fn added_record_field_retains_implicit_record_and_array_identity() {
    let source = format!(
        r#"{prefix}
action build():
    entries = [{{"label":"one","args":["alpha"]}}]
    panel = {{"title":"first","items":entries,"active":true}}
action capture():
    hud = {{"title":"captured","panel":panel}}
action inspect():
    absent = hud.panel == null
    if panel.title == "updated":
        count = 10
action mutate():
    panel.title = "updated"
    panel.active = false
    entries.push({{"label":"two","args":["beta"]}})
action rebind():
    entries = [{{"label":"new","args":["gamma"]}}]
    panel = {{"title":"second","items":entries,"active":false}}
action read():
    count = panel.items.length + 0
action bad_capture():
    hud = {{"panel":panel,"title":["bad"][9]}}
action clear_hud():
    hud = {{"title":"empty"}}
"#,
        prefix = SOURCE.replacen(
            "    count = 0\n",
            "    hud = {\"title\":\"empty\"}\n    absent = false\n    count = 0\n",
            1,
        )
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(logic.captured_record_fields.contains("hud.panel"));
    let ui = parse_rune("@UI/hud\nlayout = top\nbindings:\n    title = optional(hud.panel.title)\nstyles:\n    title = [0,0,1,1,1,1,1]\n").unwrap();
    assert!(native_ui::compile(&ui.sections[0], &logic).is_err());
    preview.invoke("capture", &[]).unwrap();
    assert!(preview.state()["hud"].get("panel").is_none());
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], true);
    preview.invoke("build", &[]).unwrap();
    preview.invoke("capture", &[]).unwrap();
    preview.invoke("mutate", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["panel"]["title"], "updated");
    assert_eq!(preview.state()["hud"]["panel"]["active"], false);
    assert_eq!(
        preview.state()["hud"]["panel"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["absent"], false);
    assert_eq!(preview.state()["count"], 10);
    preview.invoke("rebind", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    assert_eq!(preview.state()["hud"]["panel"]["title"], "updated");
    assert_eq!(
        preview.state()["hud"]["panel"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let (mut cleared, _) = Interpreter::new(&doc, "demo").unwrap();
    cleared.invoke("build", &[]).unwrap();
    cleared.invoke("capture", &[]).unwrap();
    cleared.invoke("clear_hud", &[]).unwrap();
    assert!(cleared.state()["hud"].get("panel").is_none());
    assert!(preview.invoke("bad_capture", &[]).is_err());
    assert_eq!(preview.state()["hud"]["panel"]["title"], "updated");
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_capture(); assert!(game.f_hud.f_panel.is_none());
    game.a_inspect(); assert!(game.f_absent);
    game.a_build(); game.a_capture();
    assert!(std::rc::Rc::ptr_eq(game.f_panel.as_ref().unwrap(), game.f_hud.f_panel.as_ref().unwrap()));
    game.a_mutate();
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().borrow().f_title, "updated");
    assert!(!game.f_hud.f_panel.as_ref().unwrap().borrow().f_active);
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().borrow().f_items.borrow().len(), 2);
    game.a_inspect(); assert!(!game.f_absent); assert_eq!(game.f_count, 10.0);
    game.a_rebind(); game.a_read(); assert_eq!(game.f_count, 1.0);
    assert!(!std::rc::Rc::ptr_eq(game.f_panel.as_ref().unwrap(), game.f_hud.f_panel.as_ref().unwrap()));
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().borrow().f_items.borrow().len(), 2);
    game.a_bad_capture(); assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_panel.as_ref().unwrap().borrow().f_title, "updated");
    game.f_collection_error = None;
    game.a_clear_hud(); assert!(game.f_hud.f_panel.is_none());
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-captured-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn captured_implicit_record_rejects_unsupported_sources_and_aliases() {
    for statement in [
        r#"hud = {"title":"x","panel":null}"#,
        r#"hud = {"title":"x","panel":{"title":"other"}}"#,
        r#"local copy = hud.panel"#,
        r#"hud.panel = panel"#,
        r#"count = hud.panel.items.length"#,
        "local panel = {\"title\":\"shadow\"}\n    hud = {\"title\":\"x\",\"panel\":panel}",
    ] {
        let source = format!(
            r#"{prefix}
action build():
    entries = [{{"label":"one"}}]
    panel = {{"title":"first","items":entries}}
action capture():
    hud = {{"title":"captured","panel":panel}}
action invalid():
    {statement}
"#,
            prefix = SOURCE.replacen(
                "    count = 0\n",
                "    hud = {\"title\":\"empty\"}\n    count = 0\n",
                1,
            )
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn initially_empty_record_array_captures_implicit_array_by_reference() {
    let source = format!(
        r#"{SOURCE}
action build():
    entries = [{{"name":"one","active":true}}]
    hud = {{"title":"shared","rows":entries}}
action append():
    entries.push({{"name":"two"}})
action rebind():
    entries = [{{"name":"new"}}]
action literal():
    hud = {{"title":"literal","rows":[{{"value":2,"icon":"full"}},{{"value":3}}]}}
action clear_hud():
    hud.rows = []
action inspect():
    count = hud.rows.length
action inspect_entries():
    count = entries.length
action bad():
    hud = {{"title":"bad","rows":[{{"value":1,"icon":["bad"][9]}}]}}
"#,
        SOURCE = SOURCE.replacen(
            "    count = 0\n",
            "    hud = {\"title\":\"empty\",\"rows\":[]}\n    count = 0\n",
            1,
        )
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build", &[]).unwrap();
    preview.invoke("append", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("rebind", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    preview.invoke("literal", &[]).unwrap();
    assert_eq!(preview.state()["hud"]["rows"][0]["icon"], "full");
    assert!(preview.state()["hud"]["rows"][1].get("icon").is_none());
    assert!(preview.invoke("bad", &[]).is_err());
    assert_eq!(preview.state()["hud"]["title"], "literal");
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build(); game.a_append(); game.a_inspect();
    assert_eq!(game.f_count, 2.0);
    game.a_rebind(); game.a_inspect();
    assert_eq!(game.f_count, 2.0);
    game.a_literal(); game.a_inspect();
    assert_eq!(game.f_count, 2.0);
    game.a_bad();
    assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_hud.f_title, "literal");
    game.f_collection_error = None;
    game.a_clear_hud(); game.a_inspect();
    assert_eq!(game.f_count, 0.0);
    assert_eq!(game.f_entries.as_ref().unwrap().borrow().len(), 1);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-shared-nested-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn initially_empty_record_array_rejects_unsafe_shared_array_operations() {
    for action in [
        "hud.rows.push({\"name\":\"x\"})",
        "count = hud.rows[0].name",
        "local old = hud.rows",
        "hud.rows = null",
        "hud.rows = other",
    ] {
        let source = format!(
            r#"{SOURCE}
action build():
    entries = [{{"name":"one"}}]
    other = [{{"name":"two"}}]
    hud = {{"rows":entries}}
action bad():
    {action}
action inspect_entries():
    count = entries.length
"#,
            SOURCE = SOURCE.replacen(
                "    count = 0\n",
                "    hud = {\"rows\":[]}\n    count = 0\n",
                1
            )
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "demo").is_err(),
            "{action}"
        );
    }
}

#[test]
fn initially_empty_record_array_direct_capture_faults_if_uninitialized() {
    let source = format!(
        r#"{SOURCE}
action build():
    entries = [{{"name":"one"}}]
action capture():
    hud.rows = entries
action inspect_entries():
    count = entries.length
action inspect():
    count = hud.rows.length
"#,
        SOURCE = SOURCE.replacen(
            "    count = 0\n",
            "    hud = {\"rows\":[]}\n    count = 0\n",
            1
        )
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, compiled) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.invoke("capture", &[]).is_err());
    let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build", &[]).unwrap();
    preview.invoke("capture", &[]).unwrap();
    preview.invoke("inspect", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    let native = format!(
        r#"{}
fn main() {{
    let mut invalid = State::default();
    invalid.a_capture();
    assert!(invalid.f_collection_error.as_deref().unwrap().contains("uninitialized"));
    let mut game = State::default();
    game.a_build(); game.a_capture(); game.a_inspect();
    assert_eq!(game.f_count, 1.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-direct-nested-array-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn initially_empty_record_array_rejects_multiple_implicit_sources() {
    let source = format!(
        r#"{SOURCE}
action build():
    first = [{{"name":"one"}}]
    second = [{{"name":"two"}}]
    hud = {{"rows":first}}
action switch():
    hud = {{"rows":second}}
action inspect():
    count = first.length + second.length
"#,
        SOURCE = SOURCE.replacen(
            "    count = 0\n",
            "    hud = {\"rows\":[]}\n    count = 0\n",
            1
        )
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile_metadata(&doc, "demo").err().unwrap();
    assert!(
        format!("{error:#}").contains("requires one implicit array source"),
        "{error:#}"
    );
}

#[test]
fn implicit_record_captures_implicit_array() {
    let source = format!(
        r#"{SOURCE}
action build():
    entries = [{{"label":"one","args":["alpha"]}}]
    panel = {{"title":"menu","items":entries,"active":true}}
action append():
    entries.push({{"label":"two","args":["beta"]}})
action read():
    count = panel.items.length + 0
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("panel").is_none());
    preview.invoke("build", &[]).unwrap();
    preview.invoke("append", &[]).unwrap();
    preview.invoke("read", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_panel.is_none());
    game.a_build();
    game.a_append();
    game.a_read();
    assert_eq!(game.f_count, 2.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-array-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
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
fn implicit_record_array_rejects_unsupported_aliases_and_sources() {
    for statement in [
        "panel.items = entries",
        "panel.items.push({\"label\":\"x\"})",
        "local old = panel.items",
        "count = panel.items[0].label",
        "panel = {\"title\":\"menu\",\"items\":[]}",
        "panel = {\"title\":\"menu\",\"items\":null}",
    ] {
        let source = format!(
            r#"{SOURCE}
action build():
    entries = [{{"label":"one"}}]
    panel = {{"title":"menu","items":entries}}
action update():
    {statement}
action read():
    count = panel.items.length + 0
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn capturing_uninitialized_implicit_array_faults() {
    let source = format!(
        r#"{SOURCE}
action build():
    entries = [{{"label":"one"}}]
action capture():
    panel = {{"title":"menu","items":entries}}
action read():
    count = panel.items.length + 0
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.invoke("capture", &[]).is_err());
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_capture();
    assert!(game.f_collection_error.as_deref().unwrap().contains("uninitialized array entries"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-uninitialized-array-capture-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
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
fn implicit_generic_array_literals_match_native() {
    let source = format!(
        r#"{SOURCE}
action make_saved():
    saved = [{{"x":player.x,"live":true}}, {{"x":4,"live":false}}]
action replace_saved():
    saved = [{{"x":saved[0].x + 2,"live":true}}]
action sum_saved():
    for pose in saved:
        if pose.live:
            count += pose.x
action clear_saved():
    saved = []
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("saved").is_none());
    preview.invoke("make_saved", &[]).unwrap();
    assert_eq!(preview.state()["saved"].as_array().unwrap().len(), 2);
    preview.invoke("replace_saved", &[]).unwrap();
    preview.invoke("sum_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["saved"][0]["x"], 2);
    preview.invoke("clear_saved", &[]).unwrap();
    assert_eq!(preview.state()["saved"].as_array().unwrap().len(), 0);

    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_saved.is_none());
    game.a_make_saved();
    assert_eq!(game.f_saved.as_ref().unwrap().len(), 2);
    game.a_replace_saved();
    game.a_sum_saved();
    assert_eq!(game.f_count, 2.0);
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_x, 2.0);
    game.a_clear_saved();
    assert!(game.f_saved.as_ref().unwrap().is_empty());
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-literal-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_generic_arrays_reject_unsupported_operations() {
    for statement in [
        "saved = null",
        "saved = saved.slice(1)",
        "delete saved[0]",
        "local old = saved\n    saved = []",
        "for item in saved:\n        saved.push({\"x\":2,\"live\":true})",
        "saved.push({\"x\":\"wrong\",\"live\":true})",
        "saved = [{\"x\":\"wrong\",\"live\":true}]",
        "saved = [saved[0]]",
    ] {
        let source = format!(
            r#"{SOURCE}
action build_saved():
    saved = []
    saved.push({{"x":1,"live":true}})
action update_saved():
    {statement}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn implicit_generic_array_literal_string_fields_match_native() {
    let source = format!(
        r#"{SOURCE}
action build_saved():
    saved = [{{"label":"one","args":["alpha"]}},{{"label":"two","args":["beta","gamma"]}},{{"label":"none","args":[]}}]
action inspect_saved():
    count = 0
    for item in saved:
        count += item.args.length
action update_saved():
    saved.push({{"label":"three","args":["delta"]}})
action replace_saved():
    saved = [{{"label":"fresh","args":[]}}]
action two_saved():
    saved = [{{"label":"pair","args":["left","right"]}}]
    count = saved[0].args.length
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert!(preview.state().get("saved").is_none());
    preview.invoke("build_saved", &[]).unwrap();
    preview.invoke("inspect_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 3);
    assert_eq!(
        preview.state()["saved"][0]["args"],
        serde_json::json!(["alpha"])
    );
    assert_eq!(
        preview.state()["saved"][1]["args"],
        serde_json::json!(["beta", "gamma"])
    );
    preview.invoke("update_saved", &[]).unwrap();
    assert_eq!(
        preview.state()["saved"][3]["args"],
        serde_json::json!(["delta"])
    );
    preview.invoke("replace_saved", &[]).unwrap();
    assert_eq!(preview.state()["saved"][0]["args"], serde_json::json!([]));
    preview.invoke("two_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    assert!(game.f_saved.is_none());
    game.a_build_saved();
    game.a_inspect_saved();
    assert_eq!(game.f_count, 3.0);
    assert_eq!(game.f_saved.as_ref().unwrap()[0].f_args, ["alpha"]);
    assert_eq!(game.f_saved.as_ref().unwrap()[1].f_args, ["beta", "gamma"]);
    game.a_update_saved();
    assert_eq!(game.f_saved.as_ref().unwrap()[3].f_args, ["delta"]);
    game.a_replace_saved();
    assert!(game.f_saved.as_ref().unwrap()[0].f_args.is_empty());
    game.a_two_saved();
    assert_eq!(game.f_count, 2.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-implicit-string-fields-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_generic_array_two_string_fields_are_variable_length() {
    let source = format!(
        r#"{SOURCE}
action build_saved():
    saved = [{{"args":["left","right"]}}]
    count = saved[0].args.length
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_saved", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(
        logic.generic_collections["saved"]["args"],
        native_logic::Type::StringList
    );
}

#[test]
fn implicit_generic_array_string_fields_reject_unsafe_uses() {
    for statement in [
        "local copy = saved[0].args",
        "local item = saved[0]\n    local copy = item.args",
        "saved[0].args[0] = \"changed\"",
        "local item = saved[0]\n    item.args[0] = \"changed\"",
        "saved[0].args = saved[1].args",
        "saved[0].args.push(\"changed\")",
        "count = saved[0].args[0]",
        "saved.push({\"label\":\"bad\",\"args\":[1]})",
        "saved.push({\"label\":\"bad\",\"args\":[\"ok\",false]})",
        "saved = [{\"label\":\"bad\",\"args\":{\"nested\":true}}]",
    ] {
        let source = format!(
            r#"{SOURCE}
action build_saved():
    saved = [{{"label":"one","args":["alpha"]}},{{"label":"two","args":["beta"]}}]
action update_saved():
    {statement}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn scoped_collection_inference_handles_record_alias_and_numeric_arrays() {
    let source = format!(
        r#"{}
action build_catalog():
    catalog = [{{"name":"FIRST","tier":1}},{{"name":"SECOND","tier":2}}]
action build_cards():
    cards = []
    cards.push({{"label":"EMPTY","badge":"NONE","args":[],"selected":false}})
    for i in range(0, catalog.length):
        record = catalog[i]
        selected = record.tier == 2
        badge = selected ? "TWO" : "ONE"
        cards.push({{"label":record.name,"badge":badge,"args":[i],"selected":selected}})
action check_cards():
    count = cards[0].args.length + cards[1].args.length + cards[2].args.length
action bad_cards():
    cards = []
    cards.push({{"label":"BAD","badge":"BAD","args":[0 / count],"selected":false}})
"#,
        SOURCE.replacen("    count = 0\n", "    catalog = []\n    count = 0\n", 1)
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert_eq!(
        logic.generic_collections["cards"]["args"],
        native_logic::Type::NumberList
    );
    preview.invoke("build_catalog", &[]).unwrap();
    preview.invoke("build_cards", &[]).unwrap();
    preview.invoke("check_cards", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    assert_eq!(preview.state()["cards"][2]["args"], serde_json::json!([1]));
    assert_eq!(preview.state()["cards"][2]["badge"], "TWO");
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(invalid.invoke("bad_cards", &[]).is_err());
    let source = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build_catalog();
    game.a_build_cards();
    game.a_check_cards();
    assert_eq!(game.f_count, 2.0);
    let cards = game.f_cards.as_ref().unwrap();
    assert_eq!(cards[0].f_args, vec![]);
    assert_eq!(cards[1].f_args, vec![0.0]);
    assert_eq!(cards[2].f_args, vec![1.0]);
    assert_eq!(cards[2].f_badge, "TWO");
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    let mut invalid = State::default();
    invalid.a_bad_cards();
    assert!(invalid.f_collection_error.as_deref().unwrap().contains("finite"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-scoped-inference-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n",
    ).unwrap();
    fs::write(dir.path().join("src/main.rs"), source).unwrap();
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
fn implicit_numeric_array_fields_reject_unsafe_uses() {
    for statement in [
        "local old = cards[0].args",
        "cards[0].args[0] = 2",
        "cards[0].args.push(2)",
        "cards.push({\"args\":[\"wrong\"]})",
        "cards.push({\"args\":[1,true]})",
    ] {
        let source = format!(
            r#"{SOURCE}
action build():
    cards = []
    for i in range(0, count):
        cards.push({{"args":[i]}})
action update():
    {statement}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn implicit_numeric_array_fields_infer_from_assignment() {
    let source = format!(
        r#"{SOURCE}
action build():
    cards = [{{"args":[]}},{{"args":[count, 2]}}]
    count = cards[1].args.length
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    assert_eq!(
        logic.generic_collections["cards"]["args"],
        native_logic::Type::NumberList
    );
    preview.invoke("build", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
}

#[test]
fn implicit_numeric_array_fields_enforce_capacity() {
    for (count, accepted) in [(1023, true), (1024, false)] {
        let items = vec!["1"; count].join(",");
        let source = format!(
            r#"{SOURCE}
action build():
    cards = []
    for i in range(0, 1):
        cards.push({{"args":[i, {items}]}})
action read():
    count = cards.length
"#
        );
        let doc = parse_rune(&source).unwrap();
        let result = native_logic::compile(&doc, "demo");
        if accepted {
            assert!(result.is_ok(), "{:?}", result.err());
        } else {
            assert!(format!("{:#}", result.err().unwrap()).contains("capacity 1024"));
        }
    }
}

#[test]
fn implicit_generic_array_literals_enforce_capacity() {
    for (count, accepted) in [(1024, true), (1025, false)] {
        let items = vec![r#"{"x":1}"#; count].join(",");
        let source = format!(
            r#"{SOURCE}
action build_saved():
    saved = [{items}]
action read_saved():
    count = saved.length
"#
        );
        let doc = parse_rune(&source).unwrap();
        let result = native_logic::compile(&doc, "demo");
        if accepted {
            assert!(result.is_ok(), "{:?}", result.err());
        } else {
            assert!(format!("{:#}", result.err().unwrap()).contains("capacity 1024"));
        }
    }
}

#[test]
fn implicit_model_arrays_link_through_element_transfers() {
    let source = format!(
        r#"{SOURCE}
action build_pending():
    pending = []
    secondary = []
    pending.push({{"x":1,"y":0,"model":"red"}})
    secondary.push(pending[0])
    objects.push(secondary[0])
action update_pending():
    pending[0].x += 2
    secondary[0].y = 5
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_pending", &[]).unwrap();
    preview.invoke("update_pending", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    assert_eq!(preview.state()["objects"][0]["y"], 5);
    let harness = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build_pending();
    game.a_update_pending();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert!(std::rc::Rc::ptr_eq(&game.f_pending.as_ref().unwrap()[0], &game.f_objects[0]));
    assert!(std::rc::Rc::ptr_eq(&game.f_secondary.as_ref().unwrap()[0], &game.f_objects[0]));
    assert_eq!(game.f_objects[0].borrow().f_x, 3.0);
    assert_eq!(game.f_objects[0].borrow().f_y, 5.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transfer.rs");
    let binary = dir.path().join("transfer");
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
fn implicit_model_arrays_reject_gpu_and_ui_bindings() {
    let source = format!(
        r#"{SOURCE}
action build_pending():
    pending = []
    local marker = {{"x":0,"y":0,"model":"red"}}
    pending.push(marker)
    objects.push(marker)
action update_pending():
    count = pending.length
@UI/hud
layout = top
bindings:
    count = pending.length
styles:
    count = [0, 0, 1, 1, 1, 1, 1]
"#
    );
    let doc = parse_rune(&source).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    assert!(native_ui::compile(ui, &logic)
        .err()
        .unwrap()
        .to_string()
        .contains("implicit collections"));
    let buffers = [native_bindings::Buffer {
        name: "items".into(),
        count: 4,
        stride: 4,
        fields: vec![("value".into(), "f32".into())],
    }];
    for binding in [
        "items[0].value = [pending.length]",
        "items[].value = [pending[].x]",
    ] {
        assert!(
            native_bindings::compile(&logic, &buffers, &[binding.into()])
                .err()
                .unwrap()
                .to_string()
                .contains("implicit collections")
        );
    }
}

#[test]
fn implicit_model_arrays_reject_unsupported_operations() {
    for statement in [
        "pending = null",
        r#"pending = [{"x":0,"y":0,"model":"red"}]"#,
        "local alias = pending\n    alias = []",
        "delete pending[0]",
        "for item in pending:\n        pending = []",
    ] {
        let source = format!(
            r#"{SOURCE}
action build_pending():
    pending = []
    local item = {{"x":0,"y":0,"model":"red"}}
    pending.push(item)
    objects.push(item)
action update_pending():
    {statement}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn shared_local_model_record_rejects_missing_required_fields() {
    let source = format!(
        r#"{SOURCE}
action build_local_record():
    local base = {{"x":1,"model":"red"}}
    objects.push(base)
"#
    );
    let doc = parse_rune(&source).unwrap();
    assert!(native_logic::compile(&doc, "demo").is_err());
}

#[test]
fn shared_local_model_custom_fields_match_preview_and_native() {
    let source = SOURCE
        .replace(
            "things = [\"objects\"]",
            "things = [\"objects\", \"mirrors\"]",
        )
        .replace(
            "    objects = []\n    count = 0",
            "    objects = []\n    mirrors = []\n    count = 0",
        );
    let source = format!(
        r#"{source}
action change_custom(item):
    item.lane += 2
action build_custom():
    for lane in range(2):
        local marker = {{"x":lane,"y":0,"model":"red","lane":lane,"label":"ready","active_flag":true}}
        if marker.label == "ready" && marker.active_flag:
            count += 1
        local alias = marker
        alias.lane += 1
        marker.label = "changed"
        marker.active_flag = false
        objects.push(marker)
        mirrors.push(marker)
        call change_custom marker
        count += marker.lane
action update_custom():
    mirrors[0].lane += 4
    objects[1].label = "later"
action missing_custom():
    local marker = {{"x":0,"y":0,"model":"red"}}
    count = marker.lane
    objects.push(marker)
action missing_custom_compound():
    local marker = {{"x":0,"y":0,"model":"red"}}
    objects.push(marker)
    marker.lane += 1
action assign_custom():
    local marker = {{"x":0,"y":0,"model":"red"}}
    marker.lane = 9
    objects.push(marker)
    count = objects[0].lane
action check_custom_truth():
    objects = [
        {{"x":0,"y":0,"model":"red","lane":2}},
        {{"x":0,"y":0,"model":"red"}},
        {{"x":0,"y":0,"model":"red","lane":0}}
    ]
    count = 0
    for item in objects:
        if item.lane:
            count += 1
        if !item.lane:
            count += 10
    if objects[0].lane:
        count += 100
    if !objects[1].lane:
        count += 1000
    if objects[0].lane && objects[1].active_flag != true:
        count += 10000
    if objects[1].active_flag == true:
        count += 100000
    if objects[0].lane == 2 && (!objects[1].lane || objects[2].lane):
        count += 1000000
    if objects[1].active_flag == false:
        count += 10000000
    if objects[1].active_flag == true && objects[99].active_flag:
        count += 100000000
    if objects[1].active_flag != true || objects[99].active_flag:
        count += 1000000000
action bad_custom_condition():
    if objects[0].active_flag == true:
        count += 1
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_custom", &[]).unwrap();
    preview.invoke("update_custom", &[]).unwrap();
    assert_eq!(preview.state()["count"], 9);
    assert_eq!(preview.state()["objects"][0]["lane"], 7);
    assert_eq!(preview.state()["mirrors"][1]["label"], "later");
    assert_eq!(preview.state()["objects"][0]["active_flag"], false);
    let (mut truth_preview, _) = Interpreter::new(&doc, "demo").unwrap();
    truth_preview.invoke("check_custom_truth", &[]).unwrap();
    assert_eq!(truth_preview.state()["count"], 1001011121);
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_bytes = scene
        .plan
        .encode(preview.state())
        .unwrap()
        .into_iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2;
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_custom();
    game.a_update_custom();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_count, 9.0);
    assert!(std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_mirrors[0]));
    assert_eq!(game.f_objects[0].borrow().f_extra["lane"], 7.0);
    assert_eq!(game.f_mirrors[1].borrow().f_extra["label"], "later");
    assert_eq!(game.f_objects[0].borrow().f_extra["active_flag"], false);
    let mut bytes = None;
    game.upload(|name, offset, data| {{
        if name == "objects" && offset == 0 {{ bytes = Some(data.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(bytes.unwrap(), {:?});
    let mut missing = State::default();
    missing.a_missing_custom();
    assert!(missing.f_collection_error.as_deref().unwrap().contains("lane"));
    let mut missing = State::default();
    missing.a_missing_custom_compound();
    assert!(missing.f_collection_error.as_deref().unwrap().contains("lane"));
    let mut assigned = State::default();
    assigned.a_assign_custom();
    assert!(assigned.f_collection_error.is_none());
    assert_eq!(assigned.f_count, 9.0);
    let mut truth = State::default();
    truth.a_check_custom_truth();
    assert!(truth.f_collection_error.is_none(), "{{:?}}", truth.f_collection_error);
    assert_eq!(truth.f_count, 1001011121.0);
    truth.f_objects[0].borrow_mut().f_extra.insert("active_flag".into(), serde_json::json!("wrong"));
    truth.a_bad_custom_condition();
    assert!(truth.f_collection_error.as_deref().unwrap().contains("active_flag"));
}}
"#,
        logic.source, scene.bindings, preview_bytes
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"guppie-local-model-fields-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), harness).unwrap();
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
fn shared_local_model_custom_fields_reject_invalid_types() {
    for (field, update) in [
        ("null", ""),
        ("1", "marker.lane = \"wrong\""),
        ("1", "marker.lane = null"),
    ] {
        let source = format!(
            r#"{SOURCE}
action build_custom():
    local marker = {{"x":0,"y":0,"model":"red","lane":{field}}}
    objects.push(marker)
    {update}
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(
            native_logic::compile(&doc, "demo").is_err(),
            "{field}: {update}"
        );
    }
    let source = format!(
        r#"{SOURCE}
action first_custom():
    local marker = {{"x":0,"y":0,"model":"red","lane":1}}
    objects.push(marker)
action second_custom():
    local marker = {{"x":0,"y":0,"model":"red","lane":"wrong"}}
    objects.push(marker)
"#
    );
    let doc = parse_rune(&source).unwrap();
    assert!(native_logic::compile(&doc, "demo").is_err());
}

#[test]
fn shared_local_model_record_preserves_missing_fields_until_inserted() {
    let source = format!(
        r#"{SOURCE}
action prepare_base(item):
    item.pitch = 12
action build_local_record():
    local base = {{"x":1,"y":2,"model":"red"}}
    if base.z == null && base.angle == null && base.visible == null:
        count = 1
    local alias = base
    alias.visible = false
    if base.visible == false:
        count += 2
    call prepare_base base
    objects.push(base)
    if base.z == 0 && base.angle == 0 && base.visible == false && base.pitch == 12:
        count += 4
    alias.z = 3
    if objects[0].z == 3:
        count += 8
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_record", &[]).unwrap();
    assert_eq!(preview.state()["count"], 15);
    assert_eq!(preview.state()["objects"][0]["z"], 3);
    assert_eq!(preview.state()["objects"][0]["visible"], false);
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let preview_first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_local_record();
    assert_eq!(game.f_count, 15.0);
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source, scene.bindings, preview_first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial_shared_record.rs");
    let binary = dir.path().join("partial_shared_record");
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
fn optional_shared_local_model_fields_reject_unsafe_writes() {
    for statement in ["base.z += 1", "base.z = null", "base.z = \"bad\""] {
        let source = format!(
            r#"{SOURCE}
action build_local_record():
    local base = {{"x":1,"y":2,"model":"red"}}
    {statement}
    objects.push(base)
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{statement}");
    }
}

#[test]
fn shared_local_model_records_work_in_construction_loops() {
    let source = format!(
        r#"{SOURCE}
action build_local_record():
    for i in range(0, 2):
        local base = {{"x":i,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}}
        objects.push(base)
        base.x += 3
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_record", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    assert_eq!(preview.state()["objects"][1]["x"], 4);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_build_local_record();
    assert_eq!(game.f_objects[0].borrow().f_x, 3.0);
    assert_eq!(game.f_objects[1].borrow().f_x, 4.0);
    assert!(!std::rc::Rc::ptr_eq(&game.f_objects[0], &game.f_objects[1]));
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_shared_record_loop.rs");
    let binary = dir.path().join("local_shared_record_loop");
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
fn nested_local_model_references_share_scene_identity() {
    let source = format!(
        r#"{SOURCE}
action build_nested_models():
    local pieces = []
    local saved = pieces
    for i in range(0, 2):
        local base = {{"x":i,"y":2,"z":0,"model":"red"}}
        pieces.push({{"x":i,"y":2,"z":3,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true,"base":base}})
        if saved[i].base.visible == null:
            count += 1
        objects.push(base)
        if saved[i].base.visible == true:
            count += 1
    for piece in saved:
        objects.push(piece)
        piece.base.x += 5
        piece.base.model = "green"
    count += saved[1].base.x
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_nested_models", &[]).unwrap();
    assert_eq!(preview.state()["count"], 10);
    assert_eq!(preview.state()["objects"][0]["x"], 5);
    assert_eq!(preview.state()["objects"][1]["model"], "green");
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let preview_writes = scene.plan.encode(preview.state()).unwrap();
    let first = preview_writes
        .iter()
        .find(|(name, _, _)| name == "objects")
        .unwrap()
        .2
        .clone();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_build_nested_models();
    assert_eq!(game.f_count, 10.0);
    assert_eq!(game.f_objects[0].borrow().f_x, 5.0);
    assert_eq!(game.f_objects[1].borrow().f_model, "green");
    let mut first = None;
    game.upload(|name, offset, bytes| {{
        if name == "objects" && offset == 0 {{ first = Some(bytes.to_vec()); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(first.unwrap(), {:?});
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source, scene.bindings, first
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_model_reference.rs");
    let binary = dir.path().join("nested_model_reference");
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
fn optional_nested_model_reference_survives_record_capture() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    challenge = null\n    count = 0\n    index = 1",
    );
    let source = format!(
        r#"{source}
action build_nested_models():
    local pieces = []
    local base = {{"x":1,"y":2,"model":"red"}}
    objects.push(base)
    pieces.push({{"x":0,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}})
    pieces.push({{"x":1,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true,"base":base,"real":true}})
    challenge = {{"pieces":pieces,"age":0}}
    for piece in pieces:
        objects.push(piece)
action update_nested():
    local pieces = challenge.pieces
    pieces[1].base.model = "green"
    pieces[1].base.x += 3
    count = pieces[1].base.x
action missing_nested():
    challenge.pieces[0].base.model = "green"
action missing_nested_read():
    count = challenge.pieces[0].base.x
action update_direct():
    challenge.pieces[1].base.model = "red"
    if challenge.pieces[1].real and !challenge.pieces[0].real:
        count = 42
action update_called(record):
    for i in range(0, record.pieces.length):
        if i == 1:
            local item = record.pieces[i]
            item.base.x += 1
action call_update():
    call update_called challenge
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_nested_models", &[]).unwrap();
    preview.invoke("update_nested", &[]).unwrap();
    assert_eq!(preview.state()["count"], 4);
    assert_eq!(preview.state()["objects"][0]["model"], "green");
    assert!(preview.invoke("missing_nested", &[]).is_err());
    assert!(preview.state()["challenge"]["pieces"][0]
        .get("base")
        .is_none());
    let (mut absent, _) = Interpreter::new(&doc, "demo").unwrap();
    absent.invoke("build_nested_models", &[]).unwrap();
    assert!(absent.invoke("missing_nested_read", &[]).is_err());
    let (mut direct, _) = Interpreter::new(&doc, "demo").unwrap();
    direct.invoke("build_nested_models", &[]).unwrap();
    direct.invoke("update_direct", &[]).unwrap();
    assert_eq!(direct.state()["objects"][0]["model"], "red");
    assert_eq!(direct.state()["count"], 42);
    direct.invoke("call_update", &[]).unwrap();
    assert_eq!(direct.state()["objects"][0]["x"], 2);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build_nested_models(); game.a_update_nested();
    assert_eq!(game.f_count, 4.0);
    assert_eq!(game.f_objects[0].borrow().f_model, "green");
    game.a_missing_nested();
    assert!(game.f_collection_error.as_deref().unwrap().contains("missing nested model reference base"));
    let mut absent = State::default();
    absent.a_build_nested_models(); absent.a_missing_nested_read();
    assert!(absent.f_collection_error.as_deref().unwrap().contains("missing nested model reference base"));
    let mut direct = State::default();
    direct.a_build_nested_models(); direct.a_update_direct();
    assert_eq!(direct.f_objects[0].borrow().f_model, "red");
    assert_eq!(direct.f_count, 42.0);
    direct.a_call_update(); assert_eq!(direct.f_objects[0].borrow().f_x, 2.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-optional-reference-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn added_optional_nested_record_supports_voxel_and_fixed_arrays() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    camera = {\"x\":1,\"y\":2}\n    world = null\n    world2 = null\n    count = 0\n    index = 1",
    );
    let source = format!(
        r#"{source}
action make_pose():
    world = voxel_world(2, 2, 2, ["stone"])
    world2 = voxel_world(2, 2, 2, world.materials)
    camera.terrainPose = {{"world":world2,"pivot":[1,0],"position":[2,0],"angle":0}}
action turn_pose():
    camera.terrainPose.angle = -90
    camera.terrainPose.position = [9, -90]
    if camera.terrainPose.angle == -90:
        count = -90
action reset_camera():
    camera = {{"x":3,"y":4}}
action read_missing_pose():
    if camera.terrainPose.angle == null:
        count = 1
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("make_pose", &[]).unwrap();
    assert_eq!(preview.state()["camera"]["terrainPose"]["angle"], 0);
    preview.invoke("turn_pose", &[]).unwrap();
    assert_eq!(preview.state()["count"], -90);
    assert_eq!(
        preview.state()["camera"]["terrainPose"]["position"],
        serde_json::json!([9, -90])
    );
    preview.invoke("reset_camera", &[]).unwrap();
    assert!(preview.state()["camera"].get("terrainPose").is_none());
    preview.invoke("read_missing_pose", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_make_pose(); game.a_turn_pose();
    assert_eq!(game.f_count, -90.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    game.a_reset_camera();
    game.a_read_missing_pose();
    assert_eq!(game.f_count, 1.0);
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-optional-nested-record-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn optional_model_scalars_survive_record_capture() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    challenge = null\n    count = 0\n    index = 1",
    );
    let source = format!(
        r#"{source}
action build_models():
    local pieces = []
    pieces = [{{"x":0,"y":0,"model":"red","real":true,"weight":3,"label":"core"}}, {{"x":1,"y":0,"model":"red","real":false}}, {{"x":2,"y":0,"model":"red"}}]
    challenge = {{"pieces":pieces}}
    for piece in pieces:
        objects.push(piece)
action count_real():
    count = 0
    local captured = challenge.pieces
    for piece in captured:
        if piece.real:
            count += 1
        if !piece.real:
            count += 10
    if captured[2].real == null:
        count += 100
    if captured[2].weight == null and captured[2].label == null:
        count += 1000
action change_real():
    challenge.pieces[2].real = true
action count_called(record):
    if record.pieces[0].real:
        count += 1
action call_count():
    call count_called challenge
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_models", &[]).unwrap();
    preview.invoke("count_real", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1121);
    assert!(preview.state()["challenge"]["pieces"][2]
        .get("real")
        .is_none());
    preview.invoke("change_real", &[]).unwrap();
    assert_eq!(preview.state()["objects"][2]["real"], true);
    preview.invoke("call_count", &[]).unwrap();
    assert_eq!(preview.state()["count"], 1122);
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build_models(); game.a_count_real();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_count, 1121.0);
    assert!(!game.f_objects[2].borrow().f_extra.contains_key("real"));
    game.a_change_real();
    assert_eq!(game.f_objects[2].borrow().f_extra["real"], serde_json::json!(true));
    game.a_call_count();
    assert_eq!(game.f_count, 1122.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-optional-scalar-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
    for invalid in [
        source.replace(r#""real":false"#, r#""real":"bad""#),
        source.replace(r#""real":false"#, r#""real":null"#),
        source.replace(
            "challenge.pieces[2].real = true",
            "challenge.pieces[2].real = null",
        ),
    ] {
        let invalid = parse_rune(&invalid).unwrap();
        assert!(Interpreter::new(&invalid, "demo").is_err());
    }
}

#[test]
fn added_record_captures_optional_nested_model_references() {
    let source = SOURCE.replace(
        "    count = 0\n    index = 1",
        "    camera = {\"x\":1}\n    count = 0\n    index = 1",
    );
    let source = format!(
        r#"{source}
action build_nested():
    local pieces = []
    local base = {{"x":1,"y":2,"model":"red"}}
    objects.push(base)
    pieces.push({{"x":0,"y":0,"model":"red"}})
    pieces.push({{"x":1,"y":0,"model":"red","base":base,"real":true}})
    camera.backdrop = {{"pieces":pieces,"x":camera.x}}
    for piece in pieces:
        objects.push(piece)
action update_nested():
    camera.backdrop.pieces[1].base.x += 3
    count = camera.backdrop.pieces[1].base.x
    if camera.backdrop.pieces[1].real and !camera.backdrop.pieces[0].real:
        count += 10
action missing_nested():
    camera.backdrop.pieces[0].base.x = 2
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_nested", &[]).unwrap();
    preview.invoke("update_nested", &[]).unwrap();
    assert_eq!(preview.state()["count"], 14);
    assert_eq!(preview.state()["objects"][0]["x"], 4);
    assert!(preview.invoke("missing_nested", &[]).is_err());
    let native = format!(
        r#"{}
fn main() {{
    let mut game = State::default();
    game.a_build_nested(); game.a_update_nested();
    assert_eq!(game.f_count, 14.0); assert_eq!(game.f_objects[0].borrow().f_x, 4.0);
    game.a_missing_nested();
    assert!(game.f_collection_error.as_deref().unwrap().contains("missing nested model reference base"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"),
        "[package]\nname = \"guppie-added-optional-reference-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde_json = \"1\"\n").unwrap();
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
fn dynamic_element_aliases_share_mutations_and_capture_index() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("alias_selected", &[]).unwrap();
    assert_eq!(preview.state()["count"], 7);
    assert_eq!(preview.state()["objects"][1]["y"], 2);
    assert_eq!(preview.state()["objects"][1]["angle"], 45);
    preview.invoke("alias_loop", &[]).unwrap();
    assert_eq!(preview.state()["objects"][0]["x"], 3);
    assert_eq!(preview.state()["objects"][1]["x"], 8);
    assert_eq!(preview.state()["objects"][1]["visible"], false);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_alias_selected();
    assert_eq!(game.f_count, 7.0);
    assert_eq!(game.f_objects[1].f_y, 2.0);
    assert_eq!(game.f_objects[1].f_angle, 45.0);
    game.a_alias_loop();
    assert_eq!(game.f_objects[0].f_x, 3.0);
    assert_eq!(game.f_objects[1].f_x, 8.0);
    assert!(!game.f_objects[1].f_visible);
    assert!(game.f_collection_error.is_none());
    let mut empty = State::default();
    empty.a_alias_invalid();
    assert!(empty.f_collection_error.as_ref().unwrap().contains("invalid index"));
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("collection_alias.rs");
    let binary = dir.path().join("collection_alias");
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
    let (mut invalid, _) = Interpreter::new(&doc, "demo").unwrap();
    assert!(invalid.invoke("alias_invalid", &[]).is_err());
}

#[test]
fn dynamic_element_aliases_reject_invalidation() {
    for body in [
        "objects = []",
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\"})",
        "delete objects[0]",
        "call add",
        "selected = objects[0]",
        "if true:\n        objects = []",
    ] {
        let source = SOURCE.replace(
            "    local selected = objects[index]\n    local alias_peer = selected",
            &format!(
                "    local selected = objects[index]\n    {body}\n    local alias_peer = selected"
            ),
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{body}");
    }
}

#[test]
fn generic_dynamic_element_alias_matches_preview() {
    let source = format!(
        r#"{GENERIC_SOURCE}
action alias():
    local item = balls[selected]
    selected = 0
    item.x += 4
    item.name = "changed"
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("alias", &[]).unwrap();
    assert_eq!(preview.state()["balls"][1]["x"], 8);
    assert_eq!(preview.state()["balls"][1]["name"], "changed");
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_alias();
    assert_eq!(game.f_balls[1].f_x, 8.0);
    assert_eq!(game.f_balls[1].f_name, "changed");
    assert_eq!(game.f_balls[0].f_x, 3.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generic_alias.rs");
    let binary = dir.path().join("generic_alias");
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
fn dynamic_range_matches_preview_and_compiled() {
    let doc = parse_rune(SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("range_loop", &[]).unwrap();
    assert_eq!(preview.state()["count"], 0);
    preview.invoke("add", &[]).unwrap();
    preview.invoke("range_loop", &[]).unwrap();
    assert_eq!(preview.state()["count"], 6);
    assert_eq!(preview.state()["objects"][0]["y"], 2);
    assert_eq!(preview.state()["objects"][1]["y"], 5);
    preview.invoke("range_stop", &[]).unwrap();
    assert_eq!(preview.state()["count"], 2);
    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_range_loop();
    assert_eq!(game.f_count, 0.0);
    game.a_add();
    game.a_range_loop();
    assert_eq!(game.f_count, 6.0);
    assert_eq!(game.f_objects[0].f_y, 2.0);
    assert_eq!(game.f_objects[1].f_y, 5.0);
    game.a_range_stop();
    assert_eq!(game.f_count, 2.0);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dynamic_range.rs");
    let binary = dir.path().join("dynamic_range");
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
fn generic_dynamic_object_arrays_match_preview_and_compiled() {
    let doc = parse_rune(GENERIC_SOURCE).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    preview.invoke("move", &[]).unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("move", &[]).unwrap();
    preview.invoke("selected_move", &[]).unwrap();
    assert_eq!(preview.state()["total"], 8);
    assert_eq!(
        preview.state()["balls"],
        serde_json::json!([
            {"x":5,"name":"one","live":true},
            {"x":5,"name":"two","live":false}
        ])
    );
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
    assert!(
        format!("{:#}", overflow.invoke("overflow", &[]).unwrap_err()).contains("capacity 1024")
    );
    let harness = format!(
        r#"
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
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generic.rs");
    let binary = dir.path().join("generic");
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
fn generic_dynamic_object_arrays_reject_invalid_shapes() {
    for replacement in [
        r#"{"x":"wrong","name":"two","live":false}"#,
        r#"{"x":4,"name":"two"}"#,
        r#"{"x":4,"name":"two","live":false,"extra":1}"#,
    ] {
        let doc = parse_rune(
            &GENERIC_SOURCE.replace(r#"{"x":speed + 1,"name":"two","live":false}"#, replacement),
        )
        .unwrap();
        assert!(
            native_logic::compile(&doc, "game").is_err(),
            "{replacement}"
        );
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
    let source =
        fs::read_to_string("examples/games/guppie/pong/dynamic-balls.logic.test.rune").unwrap();
    let doc = parse_rune(&source).unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "dynamic_balls").unwrap();
    preview.invoke("spawn", &[]).unwrap();
    preview.invoke("advance", &[]).unwrap();
    assert_eq!(preview.state()["total"], 10);
    preview.invoke("remove_first", &[]).unwrap();
    assert_eq!(
        preview.state()["balls"],
        serde_json::json!([{"x":7,"vx":-3}])
    );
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
fn dynamic_slice_matches_preview_and_preserves_shared_models() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
things = ["models","mirrors"]
@Logic/game
state:
    models = []
    mirrors = []
    records = []
    start = 0
    end = 0
    observed = 0
action seed():
    models = []
    mirrors = []
    records = []
    models.push({"x":1,"y":0,"model":"red"})
    models.push({"x":2,"y":0,"model":"red"})
    models.push({"x":3,"y":0,"model":"red"})
    mirrors.push(models[1])
    records.push({"value":1})
    records.push({"value":2})
    records.push({"value":3})
action slice_range():
    models = models.slice(start, end)
    records = records.slice(start, end)
action set_bounds(first, last):
    start = first
    end = last
action bounds_a():
    call set_bounds 1.9, 3
action bounds_b():
    call set_bounds -2, -0.5
action bounds_c():
    call set_bounds -2, 9
action bounds_d():
    call set_bounds -0.5, 2
action bounds_e():
    call set_bounds 2, 1
action slice_tail():
    models = models.slice(max(0, models.length - 2))
action slice_all():
    models = models.slice()
action invalid_bound():
    models = models.slice(records[99].value)
action change_mirror():
    mirrors[0].x = 20
action local_slice():
    local parts = []
    parts.push({"x":4,"y":0,"model":"red"})
    parts.push({"x":5,"y":0,"model":"red"})
    local saved = parts
    models.push(saved[0])
    parts = parts.slice(1)
    parts[0].x = 9
    observed = saved.length + saved[1].x
"#,
    )
    .unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "game").unwrap();
    for (action, expected) in [
        ("bounds_a", vec![2, 3]),
        ("bounds_b", vec![]),
        ("bounds_c", vec![2, 3]),
        ("bounds_d", vec![1, 2]),
        ("bounds_e", vec![]),
    ] {
        preview.invoke("seed", &[]).unwrap();
        preview.invoke(action, &[]).unwrap();
        preview.invoke("slice_range", &[]).unwrap();
        let models = preview.state()["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["x"].as_i64().unwrap())
            .collect::<Vec<_>>();
        let records = preview.state()["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["value"].as_i64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(models, expected);
        assert_eq!(records, expected);
    }
    preview.invoke("seed", &[]).unwrap();
    preview.invoke("slice_tail", &[]).unwrap();
    preview.invoke("change_mirror", &[]).unwrap();
    assert_eq!(preview.state()["models"][0]["x"], 20);
    preview.invoke("slice_all", &[]).unwrap();
    preview.invoke("local_slice", &[]).unwrap();
    assert_eq!(preview.state()["observed"], 11);

    let source = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    for (start, end, expected) in [
        (1.9, 3.0, vec![2.0, 3.0]),
        (-2.0, -0.5, vec![]),
        (-2.0, 9.0, vec![2.0, 3.0]),
        (-0.5, 2.0, vec![1.0, 2.0]),
        (2.0, 1.0, vec![]),
        (f64::NAN, f64::INFINITY, vec![1.0, 2.0, 3.0]),
        (f64::NEG_INFINITY, 1.0, vec![1.0]),
    ] {{
        game.a_seed();
        game.f_start = start;
        game.f_end = end;
        game.a_slice_range();
        assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
        assert_eq!(game.f_models.iter().map(|m| m.borrow().f_x).collect::<Vec<_>>(), expected);
        assert_eq!(game.f_records.iter().map(|r| r.f_value).collect::<Vec<_>>(), expected);
    }}
    game.a_seed();
    game.a_slice_tail();
    assert!(std::rc::Rc::ptr_eq(&game.f_models[0], &game.f_mirrors[0]));
    game.a_change_mirror();
    game.a_slice_all();
    assert_eq!(game.f_models[0].borrow().f_x, 20.0);
    game.a_local_slice();
    assert!(game.f_collection_error.is_none(), "{{:?}}", game.f_collection_error);
    assert_eq!(game.f_observed, 11.0);
    game.a_seed();
    game.a_invalid_bound();
    assert!(game.f_collection_error.is_some());
    assert_eq!(game.f_models.len(), 3);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slice.rs");
    let binary = dir.path().join("slice");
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
fn dynamic_iteration_rejects_resizing_the_iterated_collection() {
    for body in [
        "array.push( objects, {\"x\":0,\"y\":0,\"model\":\"red\"})",
        "objects .push({\"x\":0,\"y\":0,\"model\":\"red\"})",
        "delete objects[0]",
        "objects = remove_at(objects, i)",
        "objects = objects.slice(1)",
        "objects = []",
        "call add",
        "match i:\n            0:\n                objects = []",
        "match i:\n            0:\n                call add",
        "for x in objects:\n            objects.push({\"x\":0,\"y\":0,\"model\":\"red\"})",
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
fn nested_dynamic_iteration_can_build_a_separate_collection() {
    let doc = parse_rune(
        r#"
@Logic/demo
state:
    rows = []
    results = []
    count = 0
action initialize():
    rows.push({"value":1})
    rows.push({"value":2})
    rows.push({"value":3})
action nested():
    results = []
    count = 0
    for row in rows:
        for other in rows:
            if other.value > row.value:
                results.push({"value":1})
                count += 1
"#,
    )
    .unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    preview.invoke("nested", &[]).unwrap();
    assert_eq!(preview.state()["count"], 3);
    assert_eq!(preview.state()["results"].as_array().unwrap().len(), 3);

    let logic = native_logic::compile(&doc, "demo").unwrap();
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_nested();
    assert_eq!(game.f_count, 3.0);
    assert_eq!(game.f_results.len(), 3);
    assert!(game.f_collection_error.is_none());
}}
"#,
        logic
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested.rs");
    let binary = dir.path().join("nested");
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
fn fixed_range_loops_inside_dynamic_collection_loops_compile() {
    let source = format!(
        r#"{SOURCE}
action nested_fixed_range():
    count = 0
    for object in objects:
        for i in range(0, 3):
            if i == 1:
                continue
            count += object.x + i
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("nested_fixed_range", &[]).unwrap();
    assert_eq!(preview.state()["count"], 16);

    let compiled = native_logic::compile(&doc, "demo").unwrap();
    let harness = format!(
        r#"
{compiled}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_nested_fixed_range();
    assert_eq!(game.f_count, 16.0);
    assert!(game.f_collection_error.is_none());
}}
"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_fixed_range.rs");
    let binary = dir.path().join("nested_fixed_range");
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
fn dynamic_range_rejects_unsafe_loop_bodies() {
    for body in ["objects = []", "call add"] {
        let source = SOURCE.replace(
            "    for i, index in range(0, objects.length):\n        local value = objects[i].x",
            &format!("    for i, index in range(0, objects.length):\n        {body}\n        local value = objects[i].x"),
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
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\",\"dissolve\":\"invalid\"})",
        "objects.push({\"x\":0,\"y\":0,\"model\":\"red\",\"visible\":4})",
        "objects = objects.filter(item => item.x > 0)",
        "objects = objects.slice(0, 1, 2)",
        "objects = objects.slice(\"bad\")",
        "objects = other.slice(0)",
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
        [0, 48, 96, 144]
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
