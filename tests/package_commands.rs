#![cfg(any(target_os = "macos", target_os = "linux"))]

use assert_cmd::Command;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Instant};
use tempfile::TempDir;

fn cli(project: &Path, home: &Path) -> Command {
    let mut command = assert_cmd::cargo::cargo_bin_cmd!("vectrune");
    command.current_dir(project).env("HOME", home);
    command
}

fn digest(executable: &str) -> String {
    format!("{:x}", Sha256::digest(fs::read(executable).unwrap()))
}

fn approve(project: &Path, home: &Path, alias: &str, executable: &str, global: bool) {
    let mut command = cli(project, home);
    command.args([
        "command",
        "approve",
        alias,
        executable,
        "--sha256",
        &digest(executable),
    ]);
    if global {
        command.arg("--global");
    }
    command.assert().success();
}

#[test]
fn a_command_requires_approval_and_preserves_argument_boundaries() {
    let home = TempDir::new().unwrap();
    let project = TempDir::new().unwrap();
    let addon = TempDir::new().unwrap();
    let spec = include_str!("../examples/packages/print-message/vectrune.toml");
    let manifest = addon.path().join("vectrune.toml");
    fs::write(&manifest, spec).unwrap();
    fs::write(
        addon.path().join("helpers.rune"),
        "@Config/fixture\nname = Linked\n",
    )
    .unwrap();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:print-message/helpers.rune\"\n@App\nname = Fixture\n",
    )
    .unwrap();
    let run = || cli(project.path(), home.path());
    run()
        .args(["deps", "install"])
        .arg(addon.path())
        .assert()
        .success();
    run().args(["check", "app.rune"]).assert().success();
    run().args(["print-message", "--help"]).assert().success();
    run()
        .args(["print-message", "--message", "hello"])
        .assert()
        .failure();
    approve(
        project.path(),
        home.path(),
        "print-message",
        "/usr/bin/printf",
        false,
    );
    run()
        .args(["command", "status", "print-message"])
        .assert()
        .success();

    let message = "spaces; $(printf substituted) %s";
    run()
        .args(["print-message", "--message", message])
        .assert()
        .success()
        .stdout(format!("{message}\n"));
    run()
        .args(["print-message", "--message=-invalid"])
        .assert()
        .failure();
    fs::write(&manifest, spec.replace("2000", "3000")).unwrap();
    let denied = run()
        .args(["print-message", "--message", "hello"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&denied.get_output().stderr).contains("approve it again"));
    run()
        .args(["command", "revoke", "print-message"])
        .assert()
        .success();
    assert!(!project.path().join("vectrune.toml").exists());
}

#[test]
fn global_scopes_enforce_time_output_and_executable_identity() {
    use std::os::unix::fs::PermissionsExt;

    let home = TempDir::new().unwrap();
    let project = TempDir::new().unwrap();
    let addon = TempDir::new().unwrap();
    let manifest = addon.path().join("vectrune.toml");
    let script = addon.path().join("fixture-cli");
    let spec = r#"[package]
name = "fixture-cli"
version = "0.1.0"
[command]
program = "fixture-cli"
description = "Exercise the bounded runner"
args = []
timeout_ms = 150
max_output_bytes = 8
"#;
    fs::write(&manifest, spec).unwrap();
    fs::write(&script, "#!/bin/sh\nprintf 12345\nprintf 6789 >&2\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    cli(project.path(), home.path())
        .args(["deps", "install", "--global"])
        .arg(addon.path())
        .assert()
        .success();
    let executable = script.to_str().unwrap();
    approve(project.path(), home.path(), "fixture-cli", executable, true);
    let run = || cli(project.path(), home.path());
    let output_error = run().arg("fixture-cli").assert().failure().stdout("");
    assert!(String::from_utf8_lossy(&output_error.get_output().stderr)
        .contains("combined output limit"));

    fs::write(&script, "#!/bin/sh\nsleep 10 &\nwait\n").unwrap();
    let changed = run().arg("fixture-cli").assert().failure();
    assert!(String::from_utf8_lossy(&changed.get_output().stderr).contains("executable changed"));
    approve(project.path(), home.path(), "fixture-cli", executable, true);
    let started = Instant::now();
    let timed_out = run().arg("fixture-cli").assert().failure();
    assert!(String::from_utf8_lossy(&timed_out.get_output().stderr).contains("timed out"));
    assert!(started.elapsed().as_secs() < 5);

    fs::write(&script, "#!/bin/sh\nprintf ok\nprintf err >&2\nexit 17\n").unwrap();
    approve(project.path(), home.path(), "fixture-cli", executable, true);
    run()
        .arg("fixture-cli")
        .assert()
        .code(17)
        .stdout("ok")
        .stderr("err");
    run()
        .args(["command", "revoke", "fixture-cli", "--global"])
        .assert()
        .success();
    run().arg("fixture-cli").assert().failure();
}
