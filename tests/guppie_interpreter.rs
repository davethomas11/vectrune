use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_logic},
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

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
"##,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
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
action tick(input):
    local amount = 2
    let label = "BASE"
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
    game.a_tick(&std::collections::BTreeMap::from([(String::from("alt"), true)]));
    assert_eq!(game.f_total, 8.0);
    assert_eq!(game.f_result, "ALT!");
    assert_eq!(game.f_panel.as_ref().unwrap().f_count, 8.0);
    assert_eq!(game.f_optional_total, Some(8.0));
}}
"#,
        metadata.source
    );
    preview.tick(&BTreeMap::new()).unwrap();
    assert_eq!(preview.state()["total"], 5.0);
    assert_eq!(preview.state()["result"], "BASE!");
    assert_eq!(preview.state()["panel"]["title"], "BASE");
    assert_eq!(preview.state()["optional_total"], 5.0);
    preview
        .tick(&BTreeMap::from([(String::from("alt"), true)]))
        .unwrap();
    assert_eq!(preview.state()["total"], 8.0);
    assert_eq!(preview.state()["result"], "ALT!");
    assert_eq!(preview.state()["panel"]["count"], 8.0);
    assert_eq!(preview.state()["optional_total"], 8.0);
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
