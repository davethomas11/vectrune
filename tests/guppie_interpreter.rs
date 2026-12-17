use rune_runtime::{
    apps::guppie::interpreter::Interpreter, rune_parser::load_rune_document_from_path,
};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[test]
fn pong_interpreter_runs_actions_and_queues_audio() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (mut game, _) = Interpreter::new(&doc, "match").unwrap();
    game.invoke("initialize", &[]).unwrap();
    assert_eq!(game.state()["status"], "ready");
    assert_eq!(
        game.take_audio(),
        ["music.stop\0", "music.play\0pong_theme"]
    );
    game.invoke("start", &[]).unwrap();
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

#[test]
fn unsupported_dynamic_collections_fail_explicitly() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/dynamic_gallery/gallery.rune",
    ))
    .unwrap();
    let error = match Interpreter::new(&doc, "gallery") {
        Ok(_) => panic!("dynamic collections must not silently change semantics"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("dynamic model collections"));
}

#[cfg(feature = "guppie-preview")]
#[test]
fn cli_rejects_unsupported_preview_modes() {
    let exe = assert_cmd::cargo::cargo_bin!("vectrune");
    let output = Command::new(exe)
        .arg("examples/games/guppie/dynamic_gallery/gallery.rune")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("dynamic model collections"));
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
