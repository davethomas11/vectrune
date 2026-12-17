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
action tick(input):
    things[0].x += 0.25
    things[1].y = things[0].x + camera.height
    camera.pitch = camera.pitch - 1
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
    assert_eq!(game.f_camera.f_angle, 90.0);
    assert_eq!(game.f_camera.f_pitch, -1.0);
    assert_eq!(game.f_things.0.f_x, 2.25);
    assert_eq!(game.f_things.1.f_y, 2.75);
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
    assert_eq!(game.f_audio_events, ["music.stop\0", "music.play\0pong_theme"]);
    game.f_audio_events.clear();
    assert_eq!(game.f_serve_ticks, 60.0);
    engine.key_down("Enter", false, &mut game).unwrap();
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
    assert_eq!(game.f_audio_events, ["music.stop\0", "sound.play\0pong_lose"]);
    game.a_reset();
    assert_eq!(game.f_status, "ready");
    assert_eq!(game.f_left_y, 281.25);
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
