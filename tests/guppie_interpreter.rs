use rune_runtime::{
    apps::guppie::interpreter::Interpreter,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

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
    assert_eq!(preview.state()["message"], "FIRST TO 3 // SPACE: PAUSE // R: TITLE");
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
