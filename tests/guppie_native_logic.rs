use rune_runtime::{
    apps::guppie::native_logic,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path, process::Command};

#[test]
fn implicit_structured_state_is_not_treated_as_scalar_or_local() {
    for (value, use_value) in [
        (r#"{"x":1,"model":"cube"}"#, "result = item.x"),
        (r#"{"x":1,"model":"cube"}"#, "item.x = 2"),
        ("[]", "result = item.length"),
    ] {
        let doc = parse_rune(&format!(
            r#"@Logic/game
state:
    result = 0
action create():
    item = {value}
action read():
    {use_value}
"#
        ))
        .unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(
            format!("{error:#}")
                .contains("implicit structured state item shared across actions is not supported"),
            "{error:#}"
        );
    }

    let doc = parse_rune(
        r#"@Logic/game
state:
    result = 0
action run():
    local item = {"x":1,"model":"cube"}
    result = item.x
"#,
    )
    .unwrap();
    native_logic::compile_metadata(&doc, "game").unwrap();
}

#[test]
fn implicit_flat_records_reject_unsafe_shapes_and_aliases() {
    for (create, use_value) in [
        (r#"{"x":1}"#, r#"snapshot = {"x":"wrong"}"#),
        (r#"{"x":1}"#, r#"snapshot = {"x":1,"y":2}"#),
        (r#"{"x":1}"#, "snapshot = null"),
        (
            r#"{"x":1}"#,
            "local old = snapshot\n    snapshot = {\"x\":2}\n    result = old.x",
        ),
        (r#"{"x":1}"#, "other = snapshot\n    result = other.x"),
        (r#"{"x":{"y":1}}"#, "result = snapshot.x.y"),
        (r#"{"x":[1]}"#, "result = snapshot.x[0]"),
    ] {
        let doc = parse_rune(&format!(
            r#"@Logic/game
state:
    result = 0
action create():
    snapshot = {create}
action update():
    {use_value}
"#
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{create}: {use_value}"
        );
    }
}

#[test]
fn literal_loops_reject_unsupported_values_and_shadowed_calls() {
    for body in [
        "for item in []:\n        count += 1",
        "for item in [null]:\n        count += 1",
        "for item in [{\"x\":1}]:\n        count += 1",
        "for item in [count]:\n        count += 1",
        "for count in [1]:\n        call update",
        "for item, count in [1]:\n        call update",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    count = 0\naction update():\n    count += 1\naction tick(input):\n    {body}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{body}"
        );
    }
}

#[test]
fn local_record_arguments_reject_escaping_and_implicit_caller_access() {
    for (body, expected) in [
        ("item = {\"x\":2}", "cannot be reassigned"),
        ("record.x = 2", "cannot access caller local"),
        (
            "if record.x > 0:\n        item.x = 2",
            "cannot access caller local",
        ),
        ("call noop", "calls inside actions receiving a local record"),
        ("item.x = missing", "unknown name"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    count = 0\naction noop():\n    count = 1\naction change(item):\n    {body}\naction tick(input):\n    local record = {{\"x\":1}}\n    local missing = 2\n    call change record\n"
        )).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{body}: {error:#}");
    }
}

#[test]
fn nested_host_record_arguments_reject_unsafe_mutations_and_calls() {
    for (body, expected) in [
        (
            "origin.x = 2",
            "nested host record parameter origin is read-only",
        ),
        (
            "if true:\n        origin = 2",
            "nested host record parameter origin is read-only",
        ),
        ("colors[0] = \"red\"", "array argument colors is read-only"),
        (
            "result = palettes.length",
            "array argument source palettes cannot be accessed",
        ),
        ("result = level.spawn.x", "cannot access caller local level"),
        ("call noop", "cannot call other actions"),
    ] {
        let doc = parse_rune(&format!(
            r##"
@SideMap/map
materials = ["stone"]
legend = {{"P":{{"spawn":true}}}}
grid:
    "P"
@Logic/game
state:
    palettes = []
    result = 0
action setup():
    palettes = [{{"colors":["cyan","pink"]}}]
action noop():
    result = 1
action apply(origin, colors):
    {body}
action run():
    local level = side_level("map")
    local palette = palettes[0]
    call apply level.spawn, palette.colors
"##
        ))
        .unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{body}: {error:#}");
    }
}

#[test]
fn record_argument_calls_reject_unsafe_forms() {
    for (body, call) in [
        ("item = {\"x\":2}", "call update player"),
        ("player = {\"x\":2}", "call update player"),
        ("item.x = 2", "call update"),
        ("item.x = 2", "call update player, player"),
        ("item.x = 2", "call update 3"),
        ("item.x = missing", "call update player"),
        ("item.x = 2", "call update missing"),
        ("if true:\n        item = {\"x\":2}", "call update player"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    player = {{\"x\":1}}\naction noop():\n    player.x = 2\naction update(item):\n    {body}\naction tick(input):\n    local missing = 1\n    {call}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{body}: {call}"
        );
    }
    let doc = parse_rune(
        "@Logic/game\nstate:\n    player = {\"x\":1}\naction update(item):\n    item.x = 2\naction tick(input):\n    player.x = 0\n",
    ).unwrap();
    assert!(native_logic::compile_metadata(&doc, "game").is_err());
}

#[test]
fn nested_record_calls_reject_invalid_reference_lifetimes_and_recursion() {
    for (actions, expected) in [
        ("action inner():\n    player = {\"x\":0}\naction update(item):\n    call inner", "may replace"),
        ("action inner(target):\n    target = {\"x\":0}\naction update(item):\n    call inner item", "cannot be reassigned"),
        ("action inner(target):\n    call update target\naction update(item):\n    call inner item", "may replace"),
        ("action inner():\n    call update player\naction update(item):\n    call inner", "may replace"),
        ("action inner(target):\n    target.x = item.x\naction update(item):\n    call inner item", "unknown name"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    player = {{\"x\":1}}\n{actions}\naction tick(input):\n    call update player\n"
        )).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{actions}: {error:#}");
    }
    let doc = parse_rune(
        "@Logic/game\nstate:\n    player = {\"x\":1}\n    enemy = {\"x\":2}\naction read():\n    player.x = 3\naction update(player):\n    call read\naction tick(input):\n    call update enemy\n",
    ).unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(
        format!("{error:#}").contains("cannot shadow state"),
        "{error:#}"
    );
}

#[test]
fn record_aliases_reject_rebinding_replacement_and_calls() {
    for (body, expected) in [
        ("alias = {\"x\":2}", "cannot be reassigned"),
        ("player = {\"x\":2}", "cannot be replaced"),
        (
            "if input.alt:\n        player = {\"x\":2}",
            "cannot be replaced",
        ),
        (
            "if input.alt:\n        alias = {\"x\":2}",
            "cannot be reassigned",
        ),
        ("call reset", "action call may replace record"),
        (
            "if input.alt:\n        call reset",
            "action call may replace record",
        ),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    player = {{\"x\":1}}\naction reset():\n    player = {{\"x\":0}}\naction tick(input):\n    local alias = player\n    {body}\n"
        )).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{body}: {error:#}");
    }
}

#[test]
fn record_alias_rejects_transitive_or_conditional_replacement() {
    for (replacement, call) in [
        ("player = {\"x\":0}", "call indirect"),
        ("if true:\n        player = {\"x\":0}", "call indirect"),
        (
            "match count:\n        0:\n            player = {\"x\":0}",
            "call indirect",
        ),
        (
            "for i in range(0, 1):\n        player = {\"x\":0}",
            "call indirect",
        ),
        ("player = {\"x\":0}", "if true:\n        call indirect"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    player = {{\"x\":1}}\n    count = 0\naction reset():\n    {replacement}\naction indirect():\n    call reset\naction tick(input):\n    local alias = player\n    {call}\n    count = alias.x\n"
        )).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(
            format!("{error:#}").contains("action call may replace record"),
            "{replacement}: {error:#}"
        );
    }
    let doc = parse_rune(
        "@Logic/game\nstate:\n    challenge = null\naction initialize():\n    challenge = {\"x\":1}\naction clear():\n    challenge = null\naction tick(input):\n    local alias = challenge\n    call clear\n",
    ).unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(
        format!("{error:#}").contains("action call may replace record"),
        "{error:#}"
    );
}

#[test]
fn native_scalar_locals_reject_unsupported_scope_and_types() {
    for statement in [
        "local count = 2\n    local count = 3",
        "local items = 2",
        "local box = 2",
        "local values = []",
        "local values = {\"nested\":{\"x\":1}}",
        "local values = {\"x\":1}\n    values.missing = 2",
        "local values = {\"x\":1}\n    values = {\"x\":2}",
        "local missing = null",
        "local label = \"ok\"\n    label = 1",
        "if true:\n        local count2 = 2\n    count = count2",
        "for i in range(0, 1):\n        local count2 = 2\n    count = count2",
        "local count2 = 2\n    if true:\n        local count2 = 3",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    count = 1\n    items = [1]\n    box = {{\"items\":[]}}\naction tick(input):\n    {statement}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn local_record_alias_rejects_rebinding_and_implicit_call_scope() {
    for (body, expected) in [
        ("alias = {\"x\":2}", "cannot be reassigned"),
        ("record = {\"x\":2}", "cannot be replaced"),
        (
            "if input.alt:\n        record = {\"x\":2}",
            "cannot be replaced",
        ),
        (
            "if input.alt:\n        alias = {\"x\":2}",
            "cannot be reassigned",
        ),
        (
            "for i in range(0, 1):\n        record = {\"x\":2}",
            "cannot be replaced",
        ),
        (
            "local second = alias\n    second = {\"x\":2}",
            "cannot be reassigned",
        ),
        (
            "local second = alias\n    alias = {\"x\":2}",
            "cannot be reassigned",
        ),
        (
            "local second = alias\n    record = {\"x\":2}",
            "cannot be replaced",
        ),
        ("local alias = {\"x\":2}", "cannot shadow"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    count = 0\naction noop():\n    count = 1\naction tick(input):\n    local record = {{\"x\":1}}\n    local alias = record\n    {body}\n"
        )).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{body}: {error:#}");
    }
    let doc = parse_rune(
        "@Logic/game\nstate:\n    count = 0\naction read():\n    count = alias.x\naction tick(input):\n    local record = {\"x\":1}\n    local alias = record\n    call read\n",
    ).unwrap();
    assert!(native_logic::compile_metadata(&doc, "game").is_err());
}

#[test]
fn numeric_local_record_aliases_do_not_allocate() {
    let doc = parse_rune(
        "@Logic/game\nstate:\n    count = 0\naction increment(item):\n    item.x += 3\naction tick(input):\n    local record = {\"x\":1}\n    local first = record\n    local second = first\n    first.x += 2\n    call increment second\n    count = record.x\n",
    ).unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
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
    assert_eq!(game.f_count, 6.0);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local_alias_alloc.rs");
    let binary = dir.path().join("local_alias_alloc");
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
fn native_match_rejects_mixed_and_nullable_cases() {
    for statement in [
        "match count:\n        \"1\":\n            count = 2",
        "match null:\n        null:\n            count = 2",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    count = 1\naction tick(input):\n    {statement}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn string_concatenation_borrows_literals_and_scalar_state() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    title = "VOLT"
    result = ""
action tick(input):
    result = "A deliberately long fixed prefix for a HUD panel: " + title + " / " + title + " / END"
action repeat():
    result = result + "!"
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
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
    let allocations = ALLOCS.load(Ordering::Relaxed);
    assert_eq!(game.f_result, "A deliberately long fixed prefix for a HUD panel: VOLT / VOLT / END");
    assert!(allocations <= 2, "HUD string used {{allocations}} allocations");
    ALLOCS.store(0, Ordering::Relaxed);
    let mut previous = String::from("A deliberately long fixed prefix for a HUD panel: ");
    previous.push_str(&(game.f_title.clone()));
    previous.push_str(&(String::from(" / ")));
    previous.push_str(&(game.f_title.clone()));
    previous.push_str(&(String::from(" / END")));
    let previous_allocations = ALLOCS.load(Ordering::Relaxed);
    assert_eq!(previous, game.f_result);
    assert!(previous_allocations >= allocations + 4, "old: {{previous_allocations}}, new: {{allocations}}");
    game.a_repeat();
    assert_eq!(game.f_result, "A deliberately long fixed prefix for a HUD panel: VOLT / VOLT / END!");
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("string_allocations.rs");
    let binary = dir.path().join("string_allocations");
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
fn split_logic_sections_merge_unique_state_and_actions() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    count = 0
@Logic/game
action initialize():
    count = 1
@Logic/game
action tick(input):
    count += 1
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert!(compiled.actions.contains_key("initialize"));
    assert!(compiled.actions.contains_key("tick"));
    assert!(compiled.source.contains("f_count"));
}

#[test]
fn split_logic_sections_reject_duplicate_declarations() {
    for source in [
        r#"
@Logic/game
state:
    count = 0
@Logic/game
state:
    count = 1
"#,
        r#"
@Logic/game
state:
    count = 0
action tick(input):
    count += 1
@Logic/game
action tick(input):
    count += 2
"#,
    ] {
        let doc = parse_rune(source).unwrap();
        assert!(native_logic::compile_metadata(&doc, "game").is_err());
    }
}

#[test]
fn nested_nullable_inference_identifies_unsupported_field() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    hud = {"panel":null}
action tick(input):
    hud = {"panel":{"body":"COUNT " + null}}
"#,
    )
    .unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    let message = format!("{error:#}");
    assert!(message.contains("hud.panel.body"), "{message}");
    assert!(
        message
            .contains("native string concatenation supports only strings, booleans, and numbers"),
        "{message}"
    );
}

#[test]
fn nullable_state_inference_identifies_unsupported_field() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    panel = null
action tick(input):
    panel = {"body":"COUNT " + null}
"#,
    )
    .unwrap();
    let message = format!(
        "{:#}",
        native_logic::compile_metadata(&doc, "game").err().unwrap()
    );
    assert!(message.contains("field panel.body"), "{message}");
    assert!(
        message
            .contains("native string concatenation supports only strings, booleans, and numbers"),
        "{message}"
    );
}

#[test]
fn nullable_structured_records_reject_shape_changes() {
    for replacement in [
        r#"{"choices":["one","two"],"actions":[{"action":"resume"},{"wrong":"quit"}]}"#,
        r#"{"choices":["one",2],"actions":[{"action":"resume"},{"action":"quit"}]}"#,
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    panel = null\naction initialize():\n    panel = {{\"choices\":[\"one\",\"two\"],\"actions\":[{{\"action\":\"resume\"}},{{\"action\":\"quit\"}}]}}\naction tick(input):\n    panel = {replacement}\n"
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{replacement}"
        );
    }
}

#[test]
fn nested_nullable_records_reject_incompatible_shapes() {
    for statement in [
        r#"hud.panel = {"title":"wrong","count":"bad"}"#,
        r#"hud.panel = {"title":"wrong"}"#,
        r#"hud = {"panel":{"title":"wrong","count":1,"extra":false}}"#,
        r#"hud.panel = {"title":"wrong","count":1,"list":[]}"#,
    ] {
        let doc = parse_rune(&format!(
            r#"
@Logic/game
state:
    hud = {{"panel":null}}
action initialize():
    hud.panel = {{"title":"ready","count":1}}
action tick(input):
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
fn record_replacements_reject_invalid_fields_types_and_array_shapes() {
    for statement in [
        r#"hud = {"title":"new"}"#,
        r#"hud = {"title":"new","rows":[{"x":1}],"extra":[true]}"#,
        r#"hud = {"title":2,"rows":[{"x":1}]}"#,
        r#"hud = {"title":"new","rows":[]}"#,
        r#"hud = {"title":"new","rows":[{"x":1},{"x":2}]}"#,
        r#"hud = {"title":"new","rows":[{"y":1}]}"#,
        r#"hud = {"title":"new","rows":[{"x":"bad"}]}"#,
        "hud = hud",
        "hud = null",
        r#"hud += {"title":"new","rows":[{"x":1}]}"#,
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    hud = {{\"title\":\"old\",\"rows\":[{{\"x\":1}}]}}\naction tick(input):\n    {statement}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn nullable_records_reject_inconsistent_fields_and_unsupported_operations() {
    for statement in [
        r#"weapon = {"x":"wrong","sprite":"buster"}"#,
        r#"weapon = {"x":2}"#,
        r#"weapon = {"x":2,"sprite":"buster","extra":true}"#,
        r#"weapon = {"x":[],"sprite":"buster"}"#,
        r#"weapon += {"x":2,"sprite":"buster"}"#,
        "weapon = 1",
        "weapon = weapon",
        "total = weapon == weapon",
        "weapon.missing = 1",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    weapon = null\n    total = 0\naction initialize():\n    weapon = {{\"x\":1,\"sprite\":\"buster\"}}\naction tick(input):\n    {statement}\n",
        )).unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn nested_fixed_arrays_reject_invalid_indices_shapes_and_lengths() {
    for statement in [
        "total = hud.meters[0]",
        "total = items[index]",
        "hud.meters = [1]",
        "hud.meters += []",
        "hud.meters.length = 1",
        "hud.values.length = 1",
        "total = len(hud.values[2])",
        "total = len(hud.values[-1])",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    hud = {{\"meters\":[],\"values\":[1,2]}}\n    items = [[],[]]\n    index = 0\n    total = 0\naction tick(input):\n    {statement}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile_metadata(&doc, "game").is_err(),
            "{statement}"
        );
    }
}

#[test]
fn nullable_scalar_state_compiles_to_native_options() {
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
@UI/hud
layout = top
bindings:
    flag = flag
    score = score
    label = label
styles:
    flag = [0, 0, 1, 1, 1, 1, 1]
    score = [0, 20, 1, 1, 1, 1, 1]
    label = [0, 40, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    let ui = rune_runtime::apps::guppie::native_ui::compile(
        doc.sections
            .iter()
            .find(|section| section.path == ["UI", "hud"])
            .unwrap(),
        &compiled,
    )
    .unwrap();
    let harness = format!(
        r#"
{}
mod host {{ pub trait Display {{ fn display(&self) -> Vec<(String, String)>; }} }}
{}
fn main() {{
    let mut game = State::default();
    assert_eq!(game.f_flag, None);
    assert!(host::Display::display(&game).iter().all(|(_, value)| value == "null"));
    game.a_initialize();
    assert_eq!(game.f_checks, 2.0);
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_checks, 4.0);
    assert_eq!(game.f_flag, Some(true));
    assert_eq!(game.f_score, Some(24.0));
    assert_eq!(game.f_label.as_deref(), Some("done"));
    assert_eq!(host::Display::display(&game), vec![
        (String::from("flag"), String::from("true")),
        (String::from("score"), String::from("24")),
        (String::from("label"), String::from("done")),
    ]);
    game.a_tick(&std::collections::BTreeMap::from([(String::from("reset"), true)]));
    assert_eq!(game.f_flag, None);
    assert_eq!(game.f_score, None);
    assert_eq!(game.f_label, None);
    game.a_initialize();
    game.a_reset();
    assert_eq!(game.f_flag, None);
    assert_eq!(game.f_score, None);
    assert_eq!(game.f_label, None);
}}
"#,
        compiled.source, ui
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("nullable.rs");
    let binary = dir.path().join("nullable");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(source)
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
fn native_host_dispatches_flat_optional_record_actions_with_checked_fields() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
@Logic/game
state:
    accepted = false
action initialize():
action tick(input):
action redeem_super_code(fields):
    if fields.code == null || fields.code.split(" ").join("").toUpperCase() != "SUPERCODE":
        accepted = false
        stop when true
    accepted = true
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert_eq!(
        compiled.external_action_parameters["redeem_super_code"],
        [native_logic::ExternalActionParameter::FlatRecord(
            [("code".to_owned(), native_logic::Type::OptionalString)]
                .into_iter()
                .collect()
        )]
    );
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let adapter =
        rune_runtime::apps::guppie::native_scene::compile(&doc, scene, &compiled).unwrap();
    assert!(adapter
        .source
        .contains("argument 0.code must be a string or null"));
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {lifecycle:?}]
mod lifecycle;
{}
{}
use lifecycle::{{ActionArgument, ActionValue, Game}};
use std::collections::BTreeMap;
fn record(code: Option<ActionValue>) -> ActionArgument {{
    ActionArgument::Record(code.into_iter().map(|value| ("code".to_owned(), value)).collect())
}}
fn main() {{
    let mut game = State::default();
    game.command_with_args("redeem_super_code", &[record(Some(ActionValue::String("Super Code".to_owned())))]).unwrap();
    assert!(game.f_accepted);
    game.command_with_args("redeem_super_code", &[record(None)]).unwrap();
    assert!(!game.f_accepted);
    game.command_with_args("redeem_super_code", &[record(Some(ActionValue::Null))]).unwrap();
    assert!(!game.f_accepted);
    game.command_with_args("redeem_super_code", &[record(Some(ActionValue::String("wrong".to_owned())))]).unwrap();
    assert!(!game.f_accepted);
    assert!(game.command_with_args("redeem_super_code", &[record(Some(ActionValue::Bool(true)))]).is_err());
    let mut unknown = BTreeMap::new();
    unknown.insert("extra".to_owned(), ActionValue::Null);
    assert!(game.command_with_args("redeem_super_code", &[ActionArgument::Record(unknown)]).is_err());
}}
"#,
        compiled.source, adapter.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("record.rs");
    let binary = dir.path().join("record");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(source)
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
fn nested_actions_can_resize_model_collections_during_snapshot_iteration() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
things = ["things"]
@Controls/demo
@Logic/game
state:
    things = []
    visits = 0
action initialize():
    things = [{"x": 0, "y": 0, "model": "cube"}]
action tick(input):
    for thing in things:
        call clear_things
        visits += 1
action clear_things():
    things = []
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {lifecycle:?}]
mod lifecycle;
{}
use std::collections::BTreeMap;
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&BTreeMap::new());
    assert_eq!(game.f_things.len(), 0);
    assert_eq!(game.f_visits, 1.0);
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("snapshot.rs");
    let binary = dir.path().join("snapshot");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(source)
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
fn nullable_state_rejects_mixed_types_and_untyped_host_objects() {
    for actions in [
        "action tick(input):\n    value = 1\n    value = \"mixed\"\n",
        "action tick(input):\n    value = null\n",
        "action tick(input):\n    value = {\"x\":unknown}\n",
    ] {
        let doc = parse_rune(&format!("@Logic/game\nstate:\n    value = null\n{actions}")).unwrap();
        let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
        assert!(
            error.to_string().contains("nullable state value"),
            "{error:#}"
        );
    }
}

#[test]
fn nullable_numbers_reject_compound_assignment() {
    let doc = parse_rune(
        "@Logic/game\nstate:\n    value = null\naction tick(input):\n    value = 1\n    value += 2\n",
    )
    .unwrap();
    let error = native_logic::compile_metadata(&doc, "game").err().unwrap();
    assert!(format!("{error:#}").contains("compound assignment requires a number"));
}

#[test]
fn string_keyed_maps_support_dynamic_lookup_and_assignment() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    campaign = {"defeated":{"01":false,"02":false,"12":false}}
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
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    assert_eq!(game.f_campaign.f_defeated.get("01"), Some(&false));
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_campaign.f_defeated.get("02"), Some(&true));
    assert_eq!(game.f_campaign.f_defeated.get("12"), Some(&false));
    assert_eq!(game.f_matches_false, 1.0);
    game.a_set_missing();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_matches_false, 1.0);
    assert_eq!(game.f_campaign.f_defeated.get("99"), Some(&true));
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("string_maps.rs");
    let binary = dir.path().join("string_maps");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn structured_state_supports_fixed_instance_and_camera_updates() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    camera = {"x":0,"y":1,"height":0.5,"angle":0,"pitch":0}
    things = [{"x":2,"y":0,"model":"stairs","visible":true},{"x":4,"y":1,"model":"stairs"}]
action initialize():
    camera.angle = 90
    camera.height = len(things)
action tick(input):
    things[0].x += 0.25
    things[1].y = things[0].x + camera.height
    camera.pitch = camera.pitch - 1
    camera.angle = things.length
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert_eq!(compiled.structured["things"].as_array().unwrap().len(), 2);
    let harness = format!(
        r#"
{}
fn main() {{
    let mut game = State::default();
    game.a_initialize();
    game.a_tick(&std::collections::BTreeMap::new());
    assert_eq!(game.f_camera.f_angle, 2.0);
    assert_eq!(game.f_camera.f_pitch, -1.0);
    assert_eq!(game.f_things.0.f_x, 2.25);
    assert_eq!(game.f_things.1.f_y, 4.25);
    assert_eq!(game.f_things.0.f_model, "stairs");
}}
"#,
        compiled.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("structured.rs");
    let binary = dir.path().join("structured");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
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
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn structured_state_rejects_invalid_access_and_values() {
    for (state, statement) in [
        (r#"[{"x":1}]"#, "items[1].x = 2"),
        (r#"[{"x":1}]"#, "items[0].missing = 2"),
        (r#"[{"x":1}]"#, "items[index].x = 2"),
        (r#"[{"x":null}]"#, "items[0].x = 2"),
        ("[]", "items[0].x = 2"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    items = {state}\naction tick(input):\n    {statement}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile(&doc, "game").is_err(),
            "{state}: {statement}"
        );
    }
}

#[test]
fn len_rejects_non_array_state() {
    let doc = parse_rune("@Logic/game\nstate:\n    x = 1\naction tick(input):\n    x = len(x)\n")
        .unwrap();
    let error = native_logic::compile(&doc, "game").unwrap_err();
    assert!(format!("{error:#}").contains("len requires a state array"));
}

#[test]
fn computed_fixed_array_access_requires_consistent_types() {
    for (state, statement) in [
        (r#"[{"x":1},{"x":"a"}]"#, "total = items[index].x"),
        (r#"[{"x":1},{"y":2}]"#, "items[index].x = 2"),
        ("[1,2]", "items[index] = true"),
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    items = {state}\n    index = 0\n    total = 0\naction tick(input):\n    {statement}\n"
        ))
        .unwrap();
        assert!(native_logic::compile(&doc, "game").is_err(), "{statement}");
    }
}

#[test]
fn fixed_loops_reject_unsupported_or_excessive_work() {
    for loop_source in [
        "for item in items:\n        total += item.missing",
        "for i in range(0, 5000):\n        total += i",
        "for i in range(0, 1, 0):\n        total += i",
        "for i in range(0, 0):\n        missing = 1",
    ] {
        let doc = parse_rune(&format!(
            "@Logic/game\nstate:\n    items = [1,2]\n    total = 0\naction tick(input):\n    {loop_source}\n"
        ))
        .unwrap();
        assert!(
            native_logic::compile(&doc, "game").is_err(),
            "{loop_source}"
        );
    }
}

#[test]
fn runtime_range_bounds_are_checked_and_evaluated_once() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
@Logic/game
state:
    start = 0
    end = 4
    step = 1
    total = 0
    visits = 0
action initialize():
    total = 0
action tick(input):
    for value, index in range(start, end, step):
        total += value + index
        visits += 1
        end = 0
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert!(compiled.checked);
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let adapter =
        rune_runtime::apps::guppie::native_scene::compile(&doc, scene, &compiled).unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{adapter}
fn main() {{
    let input = std::collections::BTreeMap::new();
    let mut game = State::default();
    game.a_tick(&input);
    assert_eq!(game.f_total, 12.0);
    assert_eq!(game.f_visits, 4.0);
    assert!(game.f_collection_error.is_none());

    let mut descending = State::default();
    descending.f_start = 3.0;
    descending.f_end = 0.0;
    descending.f_step = -1.0;
    descending.a_tick(&input);
    assert_eq!(descending.f_total, 9.0);
    assert_eq!(descending.f_visits, 3.0);
    assert!(descending.f_collection_error.is_none());

    let mut fractional = State::default();
    fractional.f_end = 1.0;
    fractional.f_step = 0.1;
    fractional.a_tick(&input);
    assert_eq!(fractional.f_visits, 10.0);
    assert!((fractional.f_total - 49.5).abs() < 0.0000001);
    assert!(fractional.f_collection_error.is_none());

    for step in [0.0, f64::NAN, f64::INFINITY] {{
        let mut invalid = State::default();
        invalid.f_step = step;
        invalid.a_tick(&input);
        assert_eq!(invalid.f_visits, 0.0);
        assert_eq!(invalid.f_collection_error.as_deref(), Some("invalid or excessive dynamic range"));
    }}
    for (end, error, visits) in [(4096.0, false, 4096.0), (4097.0, true, 0.0)] {{
        let mut bounded = State::default();
        bounded.f_end = end;
        bounded.a_tick(&input);
        assert_eq!(bounded.f_visits, visits);
        assert_eq!(bounded.f_collection_error.is_some(), error);
    }}
    let mut host = State::default();
    host.f_step = 0.0;
    assert_eq!(
        lifecycle::Game::tick(&mut host, &input).unwrap_err(),
        "invalid or excessive dynamic range"
    );
}}
"#,
        logic = compiled.source,
        adapter = adapter.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("range.rs");
    let binary = dir.path().join("range");
    fs::write(&source, harness).unwrap();
    let output = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(source)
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
fn native_host_exposes_inferable_scalar_actions_with_checked_arguments() {
    let doc = parse_rune(
        r#"
@Scene/demo
logic = game
controls = demo
@Controls/demo
@Logic/game
state:
    selected = 0
    enabled = false
    title = ""
action initialize():
action tick(input):
action select_stage(index):
    selected = index
action set_enabled(value):
    enabled = value
action set_title(label):
    title = label
"#,
    )
    .unwrap();
    let compiled = native_logic::compile_metadata(&doc, "game").unwrap();
    assert_eq!(
        compiled.external_action_parameters["select_stage"],
        [native_logic::ExternalActionParameter::Scalar(
            native_logic::Type::Number
        )]
    );
    assert_eq!(
        compiled.external_action_parameters["set_enabled"],
        [native_logic::ExternalActionParameter::Scalar(
            native_logic::Type::Bool
        )]
    );
    assert_eq!(
        compiled.external_action_parameters["set_title"],
        [native_logic::ExternalActionParameter::Scalar(
            native_logic::Type::String
        )]
    );
    assert!(compiled
        .source
        .contains("pub fn a_select_stage(&mut self, arg_0: f64)"));
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let adapter =
        rune_runtime::apps::guppie::native_scene::compile(&doc, scene, &compiled).unwrap();
    assert!(adapter.source.contains("fn command_with_args"));
    assert!(adapter.source.contains("\"select_stage\""));
    assert!(adapter
        .source
        .contains("argument 0 must be a finite number"));
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {lifecycle:?}]
mod lifecycle;
{}
{}
use lifecycle::{{ActionArgument, Game}};
fn main() {{
    let mut game = State::default();
    game.command_with_args("select_stage", &[ActionArgument::Number(4.0)]).unwrap();
    assert_eq!(game.f_selected, 4.0);
    game.command_with_args("set_enabled", &[ActionArgument::Bool(true)]).unwrap();
    assert!(game.f_enabled);
    game.command_with_args("set_title", &[ActionArgument::String("Ready".to_owned())]).unwrap();
    assert_eq!(game.f_title, "Ready");
    assert!(game.command_with_args("select_stage", &[ActionArgument::String("bad".to_owned())]).is_err());
    assert!(game.command_with_args("select_stage", &[]).is_err());
}}
"#,
        compiled.source, adapter.source
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parameterized_action.rs");
    let binary = dir.path().join("parameterized_action");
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
fn pong_logic_compiles_to_executable_machine_code() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let generated = native_logic::compile(&doc, "match").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let harness = format!(
        r#"
#[path = {lifecycle:?}]
mod lifecycle;
{generated}
use std::collections::BTreeMap;
use std::time::Duration;
use lifecycle::Game;
impl Game for State {{
    type Error = std::convert::Infallible;
    fn initialize(&mut self) -> Result<(), Self::Error> {{ self.a_initialize(); Ok(()) }}
    fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<(), Self::Error> {{ self.a_tick(input); Ok(()) }}
    fn command(&mut self, name: &str) -> Result<(), Self::Error> {{
        match name {{
            "start" => self.a_start(),
            "pause" => self.a_pause(),
            "reset" => self.a_reset(),
            _ => panic!("unexpected command"),
        }}
        Ok(())
    }}
}}
fn main() {{
    assert!(guppie_clamp(f64::NAN, 0.0, 1.0).is_nan());
    assert!(guppie_clamp(0.0, -0.0, -0.0).is_sign_negative());
    assert!(guppie_clamp(-0.0, 0.0, 0.0).is_sign_positive());
    assert_eq!(guppie_clamp(1.0, 5.0, 2.0), 5.0);
    let mut game = State::default();
    let keys = [("KeyS".into(), "down".into())].into_iter().collect();
    let commands = [("Enter".into(), "start".into()), ("Space".into(), "pause".into())].into_iter().collect();
    let mut engine = lifecycle::Lifecycle::start(60, keys, commands, &mut game).unwrap();
    assert_eq!(game.f_status, "ready");
    assert_eq!(game.f_audio_events, ["music.stop\0"]);
    game.f_audio_events.clear();
    game.a_tick(&BTreeMap::new());
    assert_eq!(game.f_audio_events, ["music.play\0pong_title"]);
    game.f_audio_events.clear();
    assert_eq!(game.f_serve_ticks, 60.0);
    engine.key_down("Enter", false, &mut game).unwrap();
    assert_eq!(game.f_audio_events, ["music.stop\0", "music.play\0pong_theme"]);
    game.f_audio_events.clear();
    engine.key_down("KeyS", false, &mut game).unwrap();
    engine.advance(Duration::ZERO, &mut game).unwrap();
    engine.advance(Duration::from_millis(17), &mut game).unwrap();
    assert_eq!(game.f_status, "playing");
    assert_eq!(game.f_left_y, 289.25);
    assert_eq!(game.f_serve_ticks, 59.0);
    engine.key_down("Space", false, &mut game).unwrap();
    engine.advance(Duration::from_millis(34), &mut game).unwrap();
    assert_eq!(game.f_status, "paused");
    assert_eq!(game.f_left_y, 289.25);
    engine.key_up::<std::convert::Infallible>("Space").unwrap();
    engine.key_down("Space", false, &mut game).unwrap();
    assert_eq!(game.f_status, "playing");
    game.f_audio_events.clear();
    engine.suspend::<std::convert::Infallible>().unwrap();
    engine.advance(Duration::from_secs(10), &mut game).unwrap();
    engine.advance(Duration::from_millis(10017), &mut game).unwrap();
    assert_eq!(game.f_left_y, 289.25);
    game.f_serve_ticks = 0.0;
    game.f_ball_x = 64.0;
    game.f_ball_y = game.f_left_y;
    game.f_ball_vx = -6.0;
    game.f_ball_vy = 0.0;
    game.a_tick(&BTreeMap::new());
    assert_eq!(game.f_ball_x, 63.0);
    assert_eq!(game.f_ball_vx, 6.5);
    assert_eq!(game.f_audio_events, ["sound.play\0pong_paddle"]);
    game.f_audio_events.clear();
    game.f_ball_x = -9.0;
    game.f_ball_vx = -1.0;
    game.f_right_score = 6.0;
    game.a_tick(&BTreeMap::new());
    assert_eq!(game.f_right_score, 7.0);
    assert_eq!(game.f_status, "finished");
    assert_eq!(game.f_audio_events, ["sound.play\0pong_point", "music.stop\0", "sound.play\0pong_lose"]);
    game.a_reset();
    assert_eq!(game.f_status, "ready");
    assert_eq!(game.f_left_y, 281.25);
    fn scores(difficulty: u8, y: f64, vy: f64) -> bool {{
        let mut game = State::default();
        game.a_initialize();
        match difficulty {{
            1 => game.a_easy(),
            2 => game.a_normal(),
            3 => game.a_hard(),
            _ => panic!("unknown difficulty"),
        }}
        game.a_start();
        game.f_serve_ticks = 0.0;
        game.f_serve_return = 0.0;
        game.f_pickup_timer = 1000.0;
        game.f_ball_x = 500.0;
        game.f_ball_y = y;
        game.f_ball_vx = 6.5;
        game.f_ball_vy = vy;
        for _ in 0..100 {{
            game.a_tick(&BTreeMap::new());
            if game.f_left_score > 0.0 {{ return true; }}
            if game.f_ball_vx < 0.0 {{ return false; }}
        }}
        panic!("shot did not reach a result");
    }}
    assert!(scores(1, 100.0, 4.0), "easy should miss an angled shot");
    assert!(!scores(2, 100.0, 4.0), "normal should reach this shot");
    assert!(scores(2, 200.0, 4.0), "normal should miss a stronger angle");
    assert!(!scores(3, 200.0, 4.0), "hard should reach this shot");
    assert!(scores(3, 150.0, 5.0), "hard must still be beatable");
    let mut hazards = State::default();
    hazards.a_initialize();
    hazards.a_start();
    hazards.f_serve_ticks = 0.0;
    hazards.f_last_hit = 1.0;
    hazards.f_pickup_kind = 5.0;
    hazards.a_collect_power();
    assert_eq!(hazards.f_right_burn, 2.0);
    for remaining in [1.0, -1.0] {{
        hazards.f_ball_x = 934.0;
        hazards.f_ball_y = hazards.f_right_y;
        hazards.f_ball_vx = 6.5;
        hazards.f_ball_vy = 0.0;
        hazards.a_tick(&BTreeMap::new());
        assert_eq!(hazards.f_right_burn, remaining);
        assert!(hazards.f_ball_vx < 0.0);
    }}
    hazards.f_ball_x = 934.0;
    hazards.f_ball_y = hazards.f_right_y;
    hazards.f_ball_vx = 6.5;
    hazards.a_tick(&BTreeMap::new());
    assert!(hazards.f_ball_vx > 0.0);
    hazards.f_ball_x = 1007.0;
    hazards.a_tick(&BTreeMap::new());
    assert_eq!(hazards.f_left_score, 1.0);
    assert_eq!(hazards.f_right_burn, 0.0);
    hazards.f_pickup_kind = 6.0;
    hazards.f_last_hit = 2.0;
    hazards.a_collect_power();
    assert_eq!(hazards.f_left_vines, 300.0);
    hazards.a_tick(&[("down".to_owned(), true)].into_iter().collect());
    assert_eq!(hazards.f_left_y, 285.25);
    assert_eq!(hazards.f_left_vines, 299.0);
    let mut seen = [false; 7];
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (1000.0_f64, 0.0_f64, 1000.0_f64, 0.0_f64);
    for seed in 1..=1000 {{
        let mut game = State::default();
        game.a_initialize();
        game.a_start();
        game.f_pickup_random = seed as f64;
        game.f_pickup_timer = 1.0;
        game.a_tick(&BTreeMap::new());
        assert_eq!(game.f_pickup_count, 1.0);
        let pickup = &game.f_pickups.0;
        assert!((1.0..=7.0).contains(&pickup.f_kind));
        seen[pickup.f_kind as usize - 1] = true;
        min_x = min_x.min(pickup.f_x);
        max_x = max_x.max(pickup.f_x);
        min_y = min_y.min(pickup.f_y);
        max_y = max_y.max(pickup.f_y);
    }}
    assert!(seen.into_iter().all(|value| value), "every power must be selectable");
    assert!(min_x >= 150.0 && max_x <= 850.0 && max_x - min_x > 650.0);
    assert!(min_y >= 80.0 && max_y <= 482.0 && max_y - min_y > 350.0);
    let mut concurrent = State::default();
    concurrent.a_initialize();
    concurrent.a_start();
    concurrent.f_serve_ticks = 10000.0;
    for _ in 0..400 {{
        concurrent.a_tick(&BTreeMap::new());
        assert!(concurrent.f_pickup_count <= 3.0);
        if concurrent.f_pickup_count == 3.0 {{ break; }}
    }}
    assert_eq!(concurrent.f_pickup_count, 3.0, "successive spawns must fill all three slots");
    let positions = [
        (concurrent.f_pickups.0.f_x, concurrent.f_pickups.0.f_y),
        (concurrent.f_pickups.1.f_x, concurrent.f_pickups.1.f_y),
        (concurrent.f_pickups.2.f_x, concurrent.f_pickups.2.f_y),
    ];
    for i in 0..3 {{
        for j in i + 1..3 {{
            assert!((positions[i].0 - positions[j].0).abs() >= 100.0 || (positions[i].1 - positions[j].1).abs() >= 100.0);
        }}
    }}
    concurrent.a_pause();
    let before_pause = concurrent.f_pickups.0.f_lifetime;
    concurrent.a_tick(&BTreeMap::new());
    assert_eq!(concurrent.f_pickups.0.f_lifetime, before_pause);
    concurrent.a_pause();
    concurrent.f_pickups.1.f_lifetime = 1.0;
    concurrent.a_tick(&BTreeMap::new());
    assert_eq!(concurrent.f_pickup_count, 2.0);
    assert_eq!(concurrent.f_pickups.1.f_kind, 0.0);
    concurrent.a_serve();
    assert_eq!(concurrent.f_pickup_count, 0.0);
    assert_eq!((concurrent.f_pickups.0.f_kind, concurrent.f_pickups.1.f_kind, concurrent.f_pickups.2.f_kind), (0.0, 0.0, 0.0));
    for speed in [1, 2, 3] {{
        for start_y in [91.0, 281.25, 471.5] {{
            let mut game = State::default();
            game.a_initialize();
            match speed {{
                1 => game.a_easy(),
                2 => game.a_normal(),
                _ => game.a_hard(),
            }}
            game.a_start();
            game.f_right_y = start_y;
            for _ in 0..180 {{
                game.a_tick(&BTreeMap::new());
                if game.f_ball_vx < 0.0 {{ break; }}
                assert_eq!(game.f_left_score, 0.0, "serve scored at difficulty {{speed}} from {{start_y}}");
            }}
            assert!(game.f_ball_vx < 0.0, "CPU failed to return serve at difficulty {{speed}} from {{start_y}}");
            assert_eq!(game.f_serve_return, 0.0);
        }}
    }}
}}
"#
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("pong_native.rs");
    let binary = dir.path().join("pong_native");
    fs::write(&source, harness).unwrap();
    let result = Command::new("rustc")
        .args(["--edition=2021", "-O"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("rustc must be installed for native compilation");
    assert!(
        result.status.success(),
        "generated source failed to compile:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = Command::new(&binary).output().unwrap();
    assert!(
        result.status.success(),
        "native logic failed:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn native_compiler_rejects_unsupported_and_invalid_logic() {
    for (body, expected) in [
        (
            "state:\n    x = 0\naction tick(input):\n    x = unknown + 1\n",
            "unknown name",
        ),
        (
            "state:\n    x = 0\naction tick(input):\n    y = 1\n",
            "declare state",
        ),
        (
            "state:\n    x = 0\naction tick(input):\n    x = \"text\"\n",
            "type mismatch",
        ),
        (
            "state:\n    x = 0\naction tick():\n    sound.play \"missing\"\n",
            "unknown sound",
        ),
        (
            "state:\n    x = 0\naction tick():\n    music.play \"missing\"\n",
            "unknown music",
        ),
        (
            "state:\n    x = 0\naction tick(input):\n    fetch \"/\"\n",
            "unsupported",
        ),
        (
            "state:\n    x = 0\naction tick(input):\n    call missing\n",
            "unknown action",
        ),
        (
            "state:\n    x = 0\naction tick():\n    call tick\n",
            "recursive",
        ),
        ("state:\n    x = 0\ncomputed:\n    y = x\n", "unsupported"),
        (
            "state:\n    x = 0\naction tick(another):\n    x = 1\n",
            "must be called with supported arguments",
        ),
        (
            "state:\n    abs = 0\naction tick(input):\n    abs = 1\n",
            "invalid native state",
        ),
        ("state:\n    x = 0\n    invalid\n", "state entries"),
        ("state:\n    x = 0\n    x = 1\n", "duplicate native state"),
    ] {
        let doc = parse_rune(&format!("@Logic/game\n{body}")).unwrap();
        let error = native_logic::compile(&doc, "game").unwrap_err();
        let diagnostic = format!("{error:#}");
        assert!(
            diagnostic.contains(expected),
            "expected {expected:?}, got {diagnostic:?} for {body}"
        );
    }
}

#[test]
fn stop_conditions_may_contain_assignment_characters_in_strings() {
    let doc = parse_rune("@Logic/game\nstate:\n    status = \"a=b\"\naction tick(input):\n    stop when status == \"a=b\"\n").unwrap();
    assert!(native_logic::compile(&doc, "game").is_ok());
}

#[test]
fn empty_maps_require_unambiguous_indexed_writes() {
    let compile = |body: &str| {
        let source = format!("@Logic/game\nstate:\n    flags = {{}}\n    key = \"dock\"\naction tick(input):\n    {body}\n");
        native_logic::compile_metadata(&parse_rune(&source).unwrap(), "game")
    };
    let logic = compile("if input.fire:\n        flags[key] = true").unwrap();
    assert_eq!(logic.map_types["flags"], native_logic::Type::Bool);
    assert!(compile("flags[key] = true\n    flags[key] = 12").is_err());
    assert!(compile("key = \"vault\"").is_err());
}
