use assert_cmd::Command;
use std::fs;

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn generic_build_detects_vectormetal_and_defaults_to_native_output() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sum.rune");
    fs::copy("examples/vectormetal/sum.rune", &source).unwrap();
    let binary = dir.path().join("sum");
    Command::cargo_bin("vectrune")
        .unwrap()
        .arg("build")
        .arg(&source)
        .assert()
        .success();
    let result = std::process::Command::new(&binary).output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"55\n");
    Command::cargo_bin("vectrune")
        .unwrap()
        .arg("build")
        .arg(&source)
        .assert()
        .failure();
    assert_eq!(
        std::process::Command::new(&binary).output().unwrap().stdout,
        b"55\n"
    );
}

#[test]
fn generic_build_rejects_unimplemented_app_types() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["REST"] {
        let source = dir.path().join(format!("{kind}.rune"));
        let output = dir.path().join(kind);
        fs::write(&source, format!("@App\ntype = {kind}\n")).unwrap();
        let result = Command::cargo_bin("vectrune")
            .unwrap()
            .arg("build")
            .arg(&source)
            .assert()
            .failure();
        assert!(String::from_utf8_lossy(&result.get_output().stderr)
            .contains("native build is not implemented"));
        assert!(!output.exists());
    }
}

#[test]
fn check_example_and_invalid_program() {
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "check", "examples/beginner/vectormetal.rune"])
        .assert()
        .success()
        .stderr("");
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("bad.rune");
    fs::write(
        &source,
        "@App\ntype = vectormetal\n@Program\nrun:\n  jump missing\n",
    )
    .unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "check"])
        .arg(&source)
        .assert()
        .failure();
    Command::cargo_bin("vectrune")
        .unwrap()
        .arg("examples/beginner/vectormetal.rune")
        .assert()
        .failure();
}

#[test]
fn all_vectormetal_examples_validate() {
    for source in ["sum", "gcd", "flags"] {
        Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "check"])
            .arg(format!("examples/vectormetal/{source}.rune"))
            .assert()
            .success();
    }
}

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn vectormetal_examples_build_and_run() {
    let dir = tempfile::tempdir().unwrap();
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let target = if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let compiler = if cfg!(target_os = "macos") {
        "clang"
    } else {
        "cc"
    };
    for (name, expected) in [
        ("sum", "55\n"),
        ("gcd", "21\n"),
        ("flags", "8\n18446744073709551610\n"),
    ] {
        let output = dir.path().join(name);
        let result = Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "build"])
            .arg(format!("examples/vectormetal/{name}.rune"))
            .args(["--target", target, "--arch", arch, "--cc", compiler, "-o"])
            .arg(&output)
            .assert()
            .success();
        assert!(result.get_output().stdout.starts_with(b"Built "));
        let stderr = String::from_utf8_lossy(&result.get_output().stderr);
        for stage in [
            "VectorMetal: Reading",
            "Validating instructions and generating C",
            "Compiling and linking",
            "Validating executable architecture",
            "Publishing",
        ] {
            assert!(stderr.contains(stage), "{stderr}");
        }
        assert!(!stderr.contains('\u{1b}'));
        let result = std::process::Command::new(output).output().unwrap();
        assert!(result.status.success());
        assert_eq!(String::from_utf8(result.stdout).unwrap(), expected);
    }
}

#[test]
fn build_errors_do_not_overwrite_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("program");
    fs::write(&output, "existing").unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/beginner/vectormetal.rune",
            "--arch",
            "x86_64",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(output).unwrap(), "existing");
}

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn force_build_replaces_output_only_after_success_and_never_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sum.rune");
    fs::copy("examples/vectormetal/sum.rune", &source).unwrap();
    let original_source = fs::read(&source).unwrap();
    let output = dir.path().join("program");
    let target = if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
    for (explicit, flag) in [(false, "-f"), (true, "--force")] {
        fs::write(&output, b"old executable").unwrap();
        let mut command = Command::cargo_bin("vectrune").unwrap();
        if explicit {
            command.args(["vectormetal", "build"]).arg(&source).args(["--target", target, "--arch", arch]);
        } else {
            command.arg("build").arg(&source);
        }
        command.args(["-o"]).arg(&output).arg(flag).assert().success();
        assert_eq!(std::process::Command::new(&output).output().unwrap().stdout, b"55\n");

        let previous = fs::read(&output).unwrap();
        let mut failure = Command::cargo_bin("vectrune").unwrap();
        if explicit {
            failure.args(["vectormetal", "build"]).arg(&source).args(["--target", target, "--arch", arch]);
        } else {
            failure.arg("build").arg(&source);
        }
        failure.args(["-o"]).arg(&output).args([flag, "--cc", "/nonexistent/vectrune-compiler"]).assert().failure();
        assert_eq!(fs::read(&output).unwrap(), previous);

        let mut same_source = Command::cargo_bin("vectrune").unwrap();
        if explicit {
            same_source.args(["vectormetal", "build"]).arg(&source).args(["--target", target, "--arch", arch]);
        } else {
            same_source.arg("build").arg(&source);
        }
        same_source.arg("-o").arg(&source).arg(flag).assert().failure();
        assert_eq!(fs::read(&source).unwrap(), original_source);
    }
}

#[test]
#[cfg(all(
    target_os = "linux",
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn builds_and_runs_native_linux_executable_and_rejects_wrong_architecture() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("program");
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let wrong = if arch == "arm64" { "x86_64" } else { "arm64" };
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/beginner/vectormetal.rune",
            "--arch",
            arch,
            "--cc",
            "cc",
            "-o",
        ])
        .arg(&output)
        .assert()
        .success();
    let result = std::process::Command::new(&output).output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"55\n");

    let wrong_output = dir.path().join("wrong");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/beginner/vectormetal.rune",
            "--arch",
            wrong,
            "--cc",
            "cc",
            "-o",
        ])
        .arg(&wrong_output)
        .assert()
        .failure();
    assert!(!wrong_output.exists());
}

#[test]
#[cfg(target_os = "macos")]
fn builds_both_macos_architectures_and_runs_native_program() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("semantics.rune");
    fs::write(&source, "@App\ntype = vectormetal\n@Program\nrun:\n  let x = 18446744073709551615\n  add x 1\n  print x\n  subtract x 1\n  print x\n  set x = 6\n  multiply x 2\n  divide x 5\n  modulo x 2\n  when x == 0 jump done\n  exit 1\n  label done\n  print x\n  exit 258\n").unwrap();
    let native = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    for (arch, cpu) in [("arm64", 0x0100000c_u32), ("x86_64", 0x01000007_u32)] {
        let output = dir.path().join(arch);
        Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "build"])
            .arg(&source)
            .args(["--target", "macos", "--arch", arch, "-o"])
            .arg(&output)
            .assert()
            .success();
        let bytes = fs::read(&output).unwrap();
        assert_eq!(&bytes[..4], &[0xcf, 0xfa, 0xed, 0xfe]);
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), cpu);
        if arch == native {
            let result = std::process::Command::new(&output).output().unwrap();
            assert_eq!(result.status.code(), Some(2));
            assert_eq!(result.stdout, b"0\n18446744073709551615\n0\n");
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn macos_build_does_not_overwrite_output_and_reports_compiler_failure() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("program");
    fs::write(&output, "existing").unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/beginner/vectormetal.rune",
            "--target",
            "macos",
            "--arch",
            "arm64",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(&output).unwrap(), "existing");
    let missing = dir.path().join("missing-output");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/beginner/vectormetal.rune",
            "--target",
            "macos",
            "--arch",
            "arm64",
            "--cc",
            "/usr/bin/false",
            "-o",
        ])
        .arg(&missing)
        .assert()
        .failure();
    assert!(!missing.exists());
}
