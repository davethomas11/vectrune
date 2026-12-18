use assert_cmd::Command;
use std::{fs, path::Path};

fn fixture(dir: &Path) -> std::path::PathBuf {
    let base = Path::new("examples/games/guppie/pong");
    for file in [
        "pong.rune",
        "pong-state.rune",
        "pong-ui.rune",
        "pong-logic.rune",
        "pong-music.rune",
        "pong-sounds.rune",
        "pong-metal.rune",
        "pong-canvas2d.rune",
        "pong-ascii.rune",
        "pong-pixel.rune",
        "pong-pixel3d.rune",
        "pong-gpu3d.rune",
        "pong-gpu3d-shader.rune",
    ] {
        fs::copy(base.join(file), dir.join(file)).unwrap();
    }
    dir.join("pong.rune")
}

#[test]
fn guppie_html_export_and_unsupported_3d() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let result = Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html"]).assert().success();
    let html = String::from_utf8_lossy(&result.get_output().stdout);
    assert!(html.contains("data-guppie-canvas"));
    assert!(html.contains("data-guppie-error"));
    assert!(!html.contains("<button data-guppie-switch"));
    assert!(!html.contains("<button data-guppie-alternate"));
    let result = Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-web-fallback"]).assert().success();
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("<button data-guppie-switch"));
    let result = Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-alternate-renders"]).assert().success();
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("<button data-guppie-alternate=\"0\""));
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--filter", "foo"]).assert().failure();
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "web", "--watch"]).assert().failure();
    let result = Command::cargo_bin("vectrune").unwrap()
        .arg("examples/games/guppie/model_gallery/gallery.rune")
        .args(["-o", "html"]).assert().failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("2D scenes only"));
}

#[test]
fn browser_controls_reject_invalid_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let original = fs::read_to_string(&source).unwrap();
    for (from, to, expected) in [
        ("Axis1- -> up", "Axis1- -> missing_input", "unknown Guppie input"),
        ("Axis1- -> up", "Axis1 -> up", "mixes boolean and numeric"),
        (r#"Button0 -> {"command":"start"}"#, r#"Button0 -> {"command":"missing_action"}"#, "must name an action"),
        (r#""id":"up","input":"up""#, r#""id":"up","input":"missing_input""#, "unknown Guppie input"),
        (r#""style":"compact""#, r#""visible":"status","style":"compact""#, "visibility must name a boolean"),
    ] {
        fs::write(&source, original.replace(from, to)).unwrap();
        let output = Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html"]).assert().failure();
        assert!(String::from_utf8_lossy(&output.get_output().stderr).contains(expected),
            "expected {expected:?} for {to:?}: {}", String::from_utf8_lossy(&output.get_output().stderr));
    }
}

#[test]
fn canvas2d_fallback_rejects_missing_and_invalid_declarations() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let fallback = dir.path().join("pong-canvas2d.rune");
    let valid = fs::read_to_string(&fallback).unwrap();
    for (contents, expected) in [
        (valid.replace("\"left_y\"", "\"unknown\""), "numeric state path"),
        (valid.replace("\"type\":\"rect\"", "\"type\":\"unknown\""), "invalid Canvas 2D"),
        (valid.replace("#48dfff", "red"), "color must be"),
        (valid.replace("\"item.x\"", "\"item.nope\""), "numeric state path"),
        (valid.replace("[1000, 562.5]", "[1000, 500]"), "aspect ratio"),
        (valid.replacen("\"width\":1000", "\"width\":-1", 1), "dimensions cannot be negative"),
    ] {
        fs::write(&fallback, contents).unwrap();
        let output = Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html", "--show-web-fallback"]).assert().failure();
        assert!(String::from_utf8_lossy(&output.get_output().stderr).contains(expected));
    }
    fs::remove_file(fallback).unwrap();
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-web-fallback"]).assert().failure();
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html"]).assert().success();
    let content = fs::read_to_string(&source).unwrap().replace("web_fallback = \"./pong-canvas2d.rune\"\n", "");
    fs::write(&source, content).unwrap();
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-web-fallback"]).assert().failure();
}

#[test]
fn alternate_renders_are_named_validated_and_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let original = fs::read_to_string(&source).unwrap();
    let declaration = r#"alternate_render = {"ascii": "./pong-ascii.rune", "gpu3d": "./pong-gpu3d.rune", "pixel": "./pong-pixel.rune", "pixel3d": "./pong-pixel3d.rune"}"#;
    let named = original.replace(
        declaration,
        r#"alternate_render = {"zeta": "./pong-ascii.rune", "alpha": "./pong-ascii.rune"}"#,
    );
    fs::write(&source, &named).unwrap();
    let result = Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-alternate-renders"]).assert().success();
    let html = String::from_utf8_lossy(&result.get_output().stdout);
    assert!(html.contains("Use alpha</button>") && html.contains("Use zeta</button>"));
    assert!(html.find("Use alpha</button>").unwrap() < html.find("Use zeta</button>").unwrap());
    for replacement in [
        r#"alternate_render = "./pong-ascii.rune""#,
        r#"alternate_render = {"bad name": "./pong-ascii.rune"}"#,
        r#"alternate_render = {"ascii": "./missing.rune"}"#,
        r#"alternate_render = {"ascii": 42}"#,
    ] {
        fs::write(&source, original.replace(declaration, replacement)).unwrap();
        Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html", "--show-alternate-renders"]).assert().failure();
        Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html"]).assert().success();
    }
}

#[test]
fn pixel_alternates_validate_snapshot_contract() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    for file in ["pong-pixel.rune", "pong-pixel3d.rune"] {
        let path = dir.path().join(file);
        let original = fs::read_to_string(&path).unwrap();
        for (contents, expected) in [
            (original.replace("action paint(game):", "action paint(game, other):"), "paint must take one state argument"),
            (original.replace("action paint(game):", "action draw(game):"), "requires action paint"),
            (original.replace("logic = artwork\n", "logic = artwork\npersistence = {\"key\":\"demo\",\"state\":\"pieces\"}\n"), "does not support Scene persistence"),
        ] {
            fs::write(&path, contents).unwrap();
            let result = Command::cargo_bin("vectrune").unwrap().arg(&source)
                .args(["-o", "html", "--show-alternate-renders"]).assert().failure();
            assert!(String::from_utf8_lossy(&result.get_output().stderr).contains(expected));
        }
        fs::write(&path, original).unwrap();
    }
}

#[test]
fn renderer_controls_validate_state_profiles_and_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let file = dir.path().join("pong-pixel3d.rune");
    let original = fs::read_to_string(&file).unwrap();
    for (from, to, expected) in [
        (r#""state":"status""#, r#""state":"left_y""#, "string game state path"),
        (r#""playing":"pong_3d""#, r#""playing":"missing""#, "Controls"),
        ("ArrowLeft -> up", "ArrowLeft -> nonexistent", "unknown alternate input"),
        ("ArrowLeft -> up", "Escape -> up", "Escape"),
        ("ArrowLeft -> up", "F1 -> up", "unsupported alternate physical key"),
        ("Axis0- -> up", "Axis0- -> nonexistent", "unknown Guppie input"),
        (r#""playing":"MOVE: LEFT / RIGHT OR W / S""#, r#""other":"NOPE""#, "hints must be ASCII"),
    ] {
        fs::write(&file, original.replace(from, to)).unwrap();
        let output = Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html", "--show-alternate-renders"]).assert().failure();
        assert!(String::from_utf8_lossy(&output.get_output().stderr).contains(expected));
    }
}

#[test]
fn ascii_alternates_accept_renderer_controls() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let ascii = dir.path().join("pong-ascii.rune");
    let original = fs::read_to_string(&ascii).unwrap();
    fs::write(&ascii, original.replace(
        "fps = 30\nlogic = artwork",
        "fps = 30\nlogic = artwork",
    ) + "\n@Render/pong\ncontrols = {\"state\":\"status\",\"cases\":{\"playing\":\"arrows\"}}\n@Controls/arrows\nkeys:\n    ArrowLeft -> up\n").unwrap();
    Command::cargo_bin("vectrune").unwrap().arg(&source)
        .args(["-o", "html", "--show-alternate-renders"]).assert().success();
}

#[test]
fn gpu_alternate_validates_shader_paths_and_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let renderer = dir.path().join("pong-gpu3d.rune");
    let original = fs::read_to_string(&renderer).unwrap();
    for (from, to, expected) in [
        ("./pong-gpu3d-shader.rune", "./missing.rune", "reading"),
        ("[left_y, right_y, ball_x, ball_y]", "[unknown, right_y, ball_x, ball_y]", "unknown"),
        ("court[0].positions", "missing[0].positions", "buffer"),
    ] {
        fs::write(&renderer, original.replace(from, to)).unwrap();
        let output = Command::cargo_bin("vectrune").unwrap().arg(&source)
            .args(["-o", "html", "--show-alternate-renders"]).assert().failure();
        assert!(String::from_utf8_lossy(&output.get_output().stderr).to_lowercase().contains(expected));
        Command::cargo_bin("vectrune").unwrap().arg(&source).args(["-o", "html"]).assert().success();
    }
}

#[test]
fn guppie_rejects_bad_declarations_and_wrong_app_type() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let original = fs::read_to_string(&source).unwrap();
    for (from, to, expected) in [
        (
            "renderer = vectormetal",
            "renderer = magic",
            "supports only renderer",
        ),
        ("tick_rate = 60", "tick_rate = 121", "tick_rate must be"),
        ("fit = contain", "fit = stretch", "supports only contain"),
        (
            "KeyW -> up",
            "KeyW -> up\n    KeyW -> down",
            "duplicate keys control",
        ),
        (
            "KeyS -> down\n    ArrowDown -> down",
            "KeyS -> up\n    ArrowDown -> up",
            "input down has no keyboard binding",
        ),
        (
            "court[0].positions",
            "missing[0].positions",
            "unknown GPU buffer",
        ),
        (
            "@Game/pong",
            "@Unrecognized/ignored\nvalue = 1\n@Game/pong",
            "unsupported or unreferenced",
        ),
    ] {
        fs::write(&source, original.replace(from, to)).unwrap();
        let result = Command::cargo_bin("vectrune")
            .unwrap()
            .arg("build")
            .arg(&source)
            .assert()
            .failure();
        assert!(
            String::from_utf8_lossy(&result.get_output().stderr).contains(expected),
            "{expected}: {}",
            String::from_utf8_lossy(&result.get_output().stderr)
        );
    }
    fs::write(&source, original).unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["guppie", "build", "examples/vectormetal/sum.rune"])
        .assert()
        .failure();
    Command::cargo_bin("vectrune")
        .unwrap()
        .arg("build")
        .arg(&source)
        .args(["--cc", "cc"])
        .assert()
        .failure();
    assert!(!dir.path().join("pong").exists());
}

#[test]
#[ignore = "requires Rust target, Cargo graphics toolchain and platform SDK"]
fn both_build_commands_generate_native_binaries_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    for explicit in [false, true] {
        let output = dir
            .path()
            .join(if explicit { "explicit" } else { "generic" });
        let mut command = Command::cargo_bin("vectrune").unwrap();
        if explicit {
            command.arg("guppie");
        }
        command
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&output)
            .assert()
            .success();
        let help = std::process::Command::new(&output)
            .arg("--help")
            .output()
            .unwrap();
        assert!(help.status.success());
        assert!(String::from_utf8_lossy(&help.stdout).contains("Native Guppie game"));
        let licenses = std::process::Command::new(&output)
            .arg("--licenses")
            .output()
            .unwrap();
        assert!(licenses.status.success());
        assert!(String::from_utf8_lossy(&licenses.stdout)
            .contains("Copyright (c) 2017 Joaquin Rosales"));
        let invalid = std::process::Command::new(&output)
            .arg("--invalid")
            .output()
            .unwrap();
        assert!(!invalid.status.success());
        let previous = fs::read(&output).unwrap();
        let mut command = Command::cargo_bin("vectrune").unwrap();
        if explicit {
            command.arg("guppie");
        }
        command
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&output)
            .assert()
            .failure();
        assert_eq!(previous, fs::read(output).unwrap());
    }
}
