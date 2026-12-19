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
    let mut writes = Vec::new();
    game.upload(|name, offset, bytes| {{
        if name == "objects" {{ writes.push((offset, bytes.to_vec())); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(writes.len(), 4);
    assert_eq!(writes[0].1, writes[2].1);
    assert_eq!(writes[1].1, writes[3].1);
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
    if pieces[0].visible == null && pieces[0].z == null:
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
    if pieces[0].visible == true && pieces[1].visible == false && pieces[1].angle == 0:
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
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("build_local_models", &[]).unwrap();
    assert_eq!(preview.state()["count"], 127);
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
fn record_model_arrays_reject_nested_references() {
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
    challenge = {{"pieces":pieces}}
    objects.push(pieces[0])
"#
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile(&doc, "demo").unwrap_err();
    assert!(
        format!("{error:#}")
            .contains("record model arrays with nested references are not supported"),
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
fn shared_local_model_record_rejects_missing_or_extra_fields() {
    for fields in [
        r#"{"x":1,"model":"red"}"#,
        r#"{"x":1,"y":2,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true,"extra":1}"#,
    ] {
        let source = format!(
            r#"{SOURCE}
action build_local_record():
    local base = {fields}
    objects.push(base)
"#
        );
        let doc = parse_rune(&source).unwrap();
        assert!(native_logic::compile(&doc, "demo").is_err(), "{fields}");
    }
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
fn missing_nested_model_reference_is_rejected() {
    let source = format!(
        r#"{SOURCE}
action build_nested_models():
    local pieces = []
    local base = {{"x":1,"y":2,"model":"red"}}
    objects.push(base)
    pieces.push({{"x":0,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true}})
    pieces.push({{"x":1,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true,"base":base}})
    for piece in pieces:
        objects.push(piece)
    pieces[0].base.model = "green"
"#
    );
    let doc = parse_rune(&source).unwrap();
    let error = native_logic::compile(&doc, "demo").unwrap_err();
    assert!(
        format!("{error:#}").contains("must be present in every local object"),
        "{error:#}"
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
            count += object.x + i
"#
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, _) = Interpreter::new(&doc, "demo").unwrap();
    preview.invoke("add", &[]).unwrap();
    preview.invoke("nested_fixed_range", &[]).unwrap();
    assert_eq!(preview.state()["count"], 24);

    let compiled = native_logic::compile(&doc, "demo").unwrap();
    let harness = format!(
        r#"
{compiled}
fn main() {{
    let mut game = State::default();
    game.a_add();
    game.a_nested_fixed_range();
    assert_eq!(game.f_count, 24.0);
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
