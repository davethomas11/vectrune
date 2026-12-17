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
    ] {
        fs::copy(base.join(file), dir.join(file)).unwrap();
    }
    dir.join("pong.rune")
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
