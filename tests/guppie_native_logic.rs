use rune_runtime::{
    apps::guppie::native_logic,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path, process::Command};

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
        "for i in range(0, total):\n        total += i",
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
            "optional input",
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
