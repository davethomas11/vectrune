use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;
use std::{fs, path::Path};

fn write(path: &Path, name: &str, content: &str) {
    fs::write(path.join(name), content).unwrap();
}

fn setup(path: &Path) {
    write(
        path,
        "profiles.rune",
        r#"@Environment
dev = dev.env
prod = prod.env
default = dev

@Environment/dev
PROFILE_SWITCH = false
PROFILE_FROM_FILE = section
"#,
    );
    write(
        path,
        "app.rune",
        r#"import "profiles.rune"
@Values
choice = $PROFILE_CHOICE$
setting = $PROFILE_SWITCH$
override = $PROFILE_FROM_FILE$
"#,
    );
    write(
        path,
        "dev.env",
        "PROFILE_CHOICE=development\nPROFILE_FROM_FILE=file\n",
    );
    write(path, "prod.env", "PROFILE_CHOICE=production\n");
    write(path, "override.env", "PROFILE_CHOICE='explicit value'\n");
}

fn output(path: &Path, args: &[&str]) -> Value {
    let result = cargo_bin_cmd!("vectrune")
        .current_dir(path)
        .env("PROFILE_CHOICE", "inherited")
        .args(args)
        .arg("app.rune")
        .args(["-o", "json"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn profile_selection_and_precedence() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    let value = output(dir.path(), &[]);
    assert_eq!(value["Values"]["choice"], "development");
    assert_eq!(value["Values"]["setting"], "false");
    assert_eq!(value["Values"]["override"], "file");
    let value = output(dir.path(), &["--env", "prod"]);
    assert_eq!(value["Values"]["choice"], "production");
    let value = output(dir.path(), &["--env", "dev", "--env-file", "override.env"]);
    assert_eq!(value["Values"]["choice"], "explicit value");
    assert_eq!(value["Values"]["setting"], "");
}

#[test]
fn failures_are_explicit_and_do_not_disclose_values() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    write(dir.path(), "broken.env", "SECRET='private-secret\n");
    for (args, expected) in [
        (vec!["--env", "missing", "app.rune"], "Unknown or invalid"),
        (
            vec!["--env-file", "missing.env", "app.rune"],
            "Cannot open environment file",
        ),
        (
            vec!["--env-file", "broken.env", "app.rune"],
            "Invalid environment file",
        ),
    ] {
        let output = cargo_bin_cmd!("vectrune")
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!stderr.contains("private-secret"), "{stderr}");
    }
}

#[test]
fn file_flag_works_for_test_subcommand() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "test.env", "TEST_ENV_VALUE=loaded\n");
    write(
        dir.path(),
        "app.test.rune",
        r#"@Values
setting = $TEST_ENV_VALUE$

@Test/Value
run:
    assert setting == "loaded"
"#,
    );
    cargo_bin_cmd!("vectrune")
        .current_dir(dir.path())
        .args(["test", "app.test.rune", "--env-file", "test.env"])
        .assert()
        .success();
}

#[test]
fn profile_selection_works_with_imported_test_app() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    write(
        dir.path(),
        "app.test.rune",
        r#"import "app.rune"

@Test/Profile
run:
    assert choice == "production"
"#,
    );
    cargo_bin_cmd!("vectrune")
        .current_dir(dir.path())
        .args(["test", "app.test.rune", "--env", "prod"])
        .assert()
        .success();
}

#[test]
fn explicit_file_is_literal_data_not_shell_code() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    write(
        dir.path(),
        "override.env",
        "PROFILE_CHOICE='$(touch unwanted) $HOME'\n",
    );
    let value = output(dir.path(), &["--env-file", "override.env"]);
    assert_eq!(value["Values"]["choice"], "$(touch unwanted) $HOME");
    assert!(!dir.path().join("unwanted").exists());
}

#[test]
fn dotenv_can_override_invalid_inherited_cli_environment() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    write(dir.path(), "override.env", "VECTRUNE_PORT=3019\n");
    cargo_bin_cmd!("vectrune")
        .current_dir(dir.path())
        .env("VECTRUNE_PORT", "not-a-port")
        .args(["--env-file", "override.env", "app.rune", "-o", "json"])
        .assert()
        .success();
}

#[test]
fn profile_file_is_relative_to_imported_declaration() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("config")).unwrap();
    write(
        &dir.path().join("config"),
        "profiles.rune",
        "@Environment\ndev = dev.env\ndefault = dev\n",
    );
    write(
        &dir.path().join("config"),
        "dev.env",
        "PROFILE_CHOICE=from-import\n",
    );
    write(
        dir.path(),
        "app.rune",
        "import \"config/profiles.rune\"\n@Values\nchoice = $PROFILE_CHOICE$\n",
    );
    let value = output(dir.path(), &[]);
    assert_eq!(value["Values"]["choice"], "from-import");
}

#[test]
fn explicit_cli_argument_overrides_dotenv_value() {
    let dir = tempfile::tempdir().unwrap();
    setup(dir.path());
    write(dir.path(), "override.env", "VECTRUNE_PORT=not-a-port\n");
    cargo_bin_cmd!("vectrune")
        .current_dir(dir.path())
        .args([
            "--env-file",
            "override.env",
            "--port",
            "3019",
            "app.rune",
            "-o",
            "json",
        ])
        .assert()
        .success();
}
