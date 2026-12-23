use assert_cmd::Command;
use rune_runtime::native::artifact::ArtifactPin;
use rune_runtime::packages::inspect_native_artifact;
use rune_runtime::rune_parser::load_rune_document_from_path;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::process::Command as Git;
use tempfile::TempDir;

fn git(path: &Path, args: &[&str]) {
    let output = Git::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn fixture() -> (TempDir, TempDir, String) {
    let repository = TempDir::with_prefix("dependency-").unwrap();
    let project = TempDir::new().unwrap();
    git(repository.path(), &["init", "-q"]);
    git(
        repository.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    git(repository.path(), &["config", "user.name", "Test"]);
    fs::write(
        repository.path().join("shared.rune"),
        "@Config/shared\nvalue = original\n",
    )
    .unwrap();
    git(repository.path(), &["add", "shared.rune"]);
    git(repository.path(), &["commit", "-qm", "initial"]);
    git(repository.path(), &["tag", "v1"]);
    let path = repository.path().to_string_lossy().replace('\\', "/");
    let mut encoded = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:._-~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    let url = if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    };
    (repository, project, url)
}

#[test]
fn chooses_declared_name_and_installs_under_the_project_root() {
    let (repo, project, url) = fixture();
    fs::write(
        repo.path().join("vectrune.toml"),
        "[package]\nname = \"shared\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    git(repo.path(), &["add", "vectrune.toml"]);
    git(repo.path(), &["commit", "-qm", "package metadata"]);
    git(repo.path(), &["tag", "v2"]);
    let repo_name = repo
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    let added = cli(project.path())
        .args(["deps", "add", &url, "--tag", "v1"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(&added.get_output().stdout).contains(&format!("`{repo_name}`")));
    let nested = project.path().join("src");
    fs::create_dir(&nested).unwrap();
    let added = cli(&nested)
        .args(["deps", "add", &url, "--tag", "v2"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(&added.get_output().stdout).contains("`shared`"));
    cli(&nested).args(["deps", "install"]).assert().success();
    assert!(project.path().join(".vectrune/packages").is_dir());
    assert!(!nested.join(".vectrune").exists());
    cli(&nested)
        .args(["deps", "info", "shared"])
        .assert()
        .success();
}

#[test]
fn lists_catalog_versions_and_marks_the_default_without_installing() {
    let project = TempDir::new().unwrap();
    let index = project.path().join("index.json");
    let catalog = serde_json::json!({
        "schema_version": 1,
        "packages": [{
            "id": "sample",
            "git": "https://example.invalid/never-cloned.git",
            "default_version": "0.2.0",
            "releases": [
                {"version": "0.2.0", "commit": "1".repeat(40)},
                {"version": "0.10.0-beta.1", "commit": "2".repeat(40)},
                {"version": "0.10.0", "commit": "3".repeat(40)}
            ]
        }]
    });
    fs::write(&index, catalog.to_string()).unwrap();
    let repository = reqwest::Url::from_file_path(index).unwrap();
    let listed = cli(project.path())
        .args([
            "deps",
            "list",
            "sample",
            "--repository",
            repository.as_str(),
        ])
        .assert()
        .success();
    let lines = String::from_utf8_lossy(&listed.get_output().stdout);
    assert_eq!(
        lines.lines().collect::<Vec<_>>(),
        ["0.10.0", "0.10.0-beta.1", "0.2.0 (default)"]
    );
    let missing = cli(project.path())
        .args([
            "deps",
            "list",
            "missing",
            "--repository",
            repository.as_str(),
        ])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&missing.get_output().stderr)
        .contains("Catalog does not list package `missing`"));
    for path in ["vectrune.toml", "vectrune.lock", ".vectrune"] {
        assert!(!project.path().join(path).exists());
    }
}

#[test]
fn catalog_install_pins_versions_without_re_resolving_existing_tags() {
    let (repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "legacy", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let info = |name: &str| -> serde_json::Value {
        let result = cli(project.path())
            .args(["deps", "info", name])
            .assert()
            .success();
        serde_json::from_slice(&result.get_output().stdout).unwrap()
    };
    let first = info("legacy")["commit"].as_str().unwrap().to_owned();
    fs::write(
        repo.path().join("shared.rune"),
        "@Config/shared\nvalue = next\n",
    )
    .unwrap();
    git(repo.path(), &["add", "shared.rune"]);
    git(repo.path(), &["commit", "-qm", "next"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    let second = Git::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let second = std::str::from_utf8(&second.stdout).unwrap().trim();
    let index_url = format!("{url}/catalog.json");
    let index = repo.path().join("catalog.json");
    let mut catalog = serde_json::json!({
        "schema_version": 1,
        "packages": [{
            "id": "sample",
            "git": url,
            "default_version": "1.0.0",
            "releases": [
                {"version": "1.0.0", "commit": first},
                {"version": "2.0.0", "commit": second}
            ]
        }]
    });
    fs::write(&index, catalog.to_string()).unwrap();
    cli(project.path())
        .args([
            "deps",
            "add",
            "sample",
            "--repository",
            &index_url,
            "--version",
            "2.0.0",
        ])
        .assert()
        .success();
    assert_eq!(info("legacy")["commit"], first);
    assert_eq!(info("sample")["commit"], second);
    assert!(project.path().join(".vectrune/packages").is_dir());
    let lock = fs::read(project.path().join("vectrune.lock")).unwrap();
    let manifest = fs::read(project.path().join("vectrune.toml")).unwrap();
    catalog["packages"][0]["releases"][0]["commit"] = serde_json::json!("a".repeat(40));
    fs::write(&index, catalog.to_string()).unwrap();
    cli(project.path())
        .args([
            "deps",
            "add",
            "sample",
            "--repository",
            &index_url,
            "--name",
            "broken",
        ])
        .assert()
        .failure();
    assert_eq!(
        fs::read(project.path().join("vectrune.toml")).unwrap(),
        manifest
    );
    assert_eq!(
        fs::read(project.path().join("vectrune.lock")).unwrap(),
        lock
    );
    fs::remove_file(index).unwrap();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
}

#[test]
fn init_creates_an_importable_rune_library_without_overwriting_files() {
    let (repo, project, url) = fixture();
    cli(repo.path())
        .args(["deps", "init", "status"])
        .assert()
        .success();
    let library = repo.path().join("status");
    let source = fs::read(library.join("status.rune")).unwrap();
    cli(repo.path())
        .args(["deps", "init", "status"])
        .assert()
        .failure();
    assert_eq!(fs::read(library.join("status.rune")).unwrap(), source);
    assert!(library.join("README.md").is_file());
    assert!(library.join(".gitignore").is_file());
    assert!(!library.join("LICENSE").exists());
    cli(&library)
        .args(["test", "tests/smoke.test.rune"])
        .assert()
        .success();
    let guide = cli(&library)
        .args(["docs/usage.rune", "-o", "html"])
        .assert()
        .success();
    let guide = String::from_utf8_lossy(&guide.get_output().stdout);
    assert!(guide.contains("<h1>status usage guide</h1>"));
    assert!(guide.contains("pkg:status/status.rune"));
    let pages = fs::read_to_string(library.join(".github/workflows/pages.yml")).unwrap();
    assert!(pages.contains("workflow_dispatch:"));
    assert!(pages.contains("docs/usage.rune -o html"));
    let workflow =
        fs::read_to_string(library.join(".github/workflows/catalog-release.yml")).unwrap();
    assert!(workflow.contains("vars.VECTRUNE_CATALOG_PACKAGE_ID || 'status'"));
    assert!(workflow.contains("secrets.VECTRUNE_CATALOG_TOKEN"));
    assert!(!workflow.contains("catalog-submission.yml@main"));
    for file in ["vectrune.toml", "README.md", "status.rune"] {
        fs::copy(library.join(file), repo.path().join(file)).unwrap();
    }
    git(
        repo.path(),
        &["add", "vectrune.toml", "README.md", "status.rune"],
    );
    git(repo.path(), &["commit", "-qm", "scaffold"]);
    git(repo.path(), &["tag", "v0.1.0"]);
    cli(project.path())
        .args(["deps", "add", &url, "--tag", "v0.1.0"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let app = project.path().join("app.rune");
    fs::write(
        &app,
        "import \"pkg:status/status.rune\"\n@App\ntype = REST\n",
    )
    .unwrap();
    cli(project.path())
        .args(["check", "app.rune"])
        .assert()
        .success();
}

#[test]
fn init_adds_the_mit_license_when_requested() {
    let workspace = TempDir::new().unwrap();
    cli(workspace.path())
        .args([
            "deps",
            "init",
            "licensed",
            "--mit-license",
            "Example Author",
        ])
        .assert()
        .success();
    let library = workspace.path().join("licensed");
    let license = fs::read_to_string(library.join("LICENSE")).unwrap();
    assert_eq!(license.lines().next(), Some("MIT License"));
    assert!(license
        .lines()
        .any(|line| line.starts_with("Copyright (c) ") && line.ends_with(" Example Author")));
    let manifest = fs::read_to_string(library.join("vectrune.toml")).unwrap();
    assert!(manifest.contains("license = \"MIT\""));
    cli(workspace.path())
        .args(["deps", "init", "invalid", "--mit-license", " "])
        .assert()
        .failure();
    assert!(!workspace.path().join("invalid").exists());
}

#[test]
fn rejects_embedded_credentials_and_invalid_names() {
    let project = TempDir::new().unwrap();
    cli(project.path())
        .args([
            "deps",
            "add",
            "https://user:password@example.invalid/repo.git",
            "--name",
            "shared",
            "--tag",
            "v1",
        ])
        .assert()
        .failure();
    cli(project.path())
        .args([
            "deps",
            "add",
            "https://example.invalid/repo.git",
            "--name",
            "../shared",
            "--tag",
            "v1",
        ])
        .assert()
        .failure();
    assert!(!project.path().join("vectrune.toml").exists());
}

#[cfg(unix)]
#[test]
fn rejects_archive_symlinks() {
    let (repo, project, url) = fixture();
    std::os::unix::fs::symlink("/etc/passwd", repo.path().join("link")).unwrap();
    git(repo.path(), &["add", "link"]);
    git(repo.path(), &["commit", "-qm", "link"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    let output = cli(project.path())
        .args(["deps", "install"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&output.get_output().stderr).contains("symlinks"));
    assert!(!project.path().join("vectrune.lock").exists());
}

fn cli(project: &Path) -> Command {
    let mut command = assert_cmd::cargo::cargo_bin_cmd!("vectrune");
    command.current_dir(project);
    command
}

fn artifact_pin(bytes: &[u8]) -> ArtifactPin {
    ArtifactPin {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        sha256: format!("{:x}", Sha256::digest(bytes)),
        max_bytes: bytes.len(),
    }
}

#[test]
fn native_artifact_inspection_is_inert_and_checks_the_package_and_pin() {
    let (repo, project, url) = fixture();
    let marker = project.path().join("executed");
    let artifact = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
    fs::create_dir(repo.path().join("native")).unwrap();
    fs::write(repo.path().join("native/artifact"), artifact.as_bytes()).unwrap();
    git(repo.path(), &["add", "native/artifact"]);
    git(repo.path(), &["commit", "-qm", "artifact"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();

    let pin = artifact_pin(artifact.as_bytes());
    let snapshot =
        inspect_native_artifact(project.path(), "shared", "native/artifact", &pin).unwrap();
    assert_eq!(snapshot.bytes(), artifact.as_bytes());
    assert!(!marker.exists());
    for path in [
        "",
        "../artifact",
        "/native/artifact",
        "native//artifact",
        "native/./artifact",
        "native\\artifact",
        "native",
        "missing",
    ] {
        assert!(
            inspect_native_artifact(project.path(), "shared", path, &pin).is_err(),
            "{path:?}"
        );
    }
    for alias in ["", "../shared", "shared/", "missing"] {
        assert!(
            inspect_native_artifact(project.path(), alias, "native/artifact", &pin).is_err(),
            "{alias:?}"
        );
    }
    let mut wrong_pin = artifact_pin(b"different");
    assert!(
        inspect_native_artifact(project.path(), "shared", "native/artifact", &wrong_pin).is_err()
    );
    wrong_pin = artifact_pin(artifact.as_bytes());
    wrong_pin.arch.push('x');
    assert!(
        inspect_native_artifact(project.path(), "shared", "native/artifact", &wrong_pin).is_err()
    );
    wrong_pin = artifact_pin(artifact.as_bytes());
    wrong_pin.max_bytes -= 1;
    assert!(
        inspect_native_artifact(project.path(), "shared", "native/artifact", &wrong_pin).is_err()
    );

    let cache = project.path().join(".vectrune/packages");
    let package = fs::read_dir(cache).unwrap().next().unwrap().unwrap().path();
    let cached_artifact = package.join("native/artifact");
    fs::write(&cached_artifact, b"tampered").unwrap();
    assert!(inspect_native_artifact(project.path(), "shared", "native/artifact", &pin).is_err());
    fs::write(&cached_artifact, artifact.as_bytes()).unwrap();

    // Inspection checks matching declarations, not the authenticity of signer claims.
    let signer = toml::Value::String("0".repeat(40));
    for (filename, key) in [
        ("vectrune.toml", "dependencies"),
        ("vectrune.lock", "packages"),
    ] {
        let file = project.path().join(filename);
        let mut data: toml::Value = toml::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        data[key]["shared"]
            .as_table_mut()
            .unwrap()
            .insert("signer".into(), signer.clone());
        fs::write(file, toml::to_string(&data).unwrap()).unwrap();
    }
    assert!(inspect_native_artifact(project.path(), "shared", "native/artifact", &pin).is_ok());
    #[cfg(unix)]
    {
        let link = package.join("native/link");
        std::os::unix::fs::symlink(&cached_artifact, &link).unwrap();
        assert!(inspect_native_artifact(project.path(), "shared", "native/link", &pin).is_err());
        fs::remove_file(link).unwrap();
        let fifo = package.join("native/fifo");
        assert!(Git::new("mkfifo").arg(&fifo).status().unwrap().success());
        assert!(inspect_native_artifact(project.path(), "shared", "native/fifo", &pin).is_err());
    }
    assert!(!marker.exists());
}

const PACKAGE_METADATA: &str = r#"version = 1
[package]
name = "shared-package"
version = "1.2.3"
description = "Shared configuration"
authors = ["Example author"]
license = "MIT"
repository = "https://example.invalid/shared"
readme = "README.md"
keywords = ["example"]
[compatibility]
vectrune = ">=0.3.13"
hosts = ["native"]
app_types = ["REST"]
[exports]
shared = "shared.rune"
"#;

#[test]
fn metadata_installs_and_is_inspectable_without_enforcing_compatibility() {
    let (repo, project, url) = fixture();
    fs::write(
        repo.path().join("vectrune.toml"),
        PACKAGE_METADATA.replace(">=0.3.13", ">=999.0.0"),
    )
    .unwrap();
    fs::write(repo.path().join("README.md"), "# Shared\n").unwrap();
    git(repo.path(), &["add", "vectrune.toml", "README.md"]);
    git(repo.path(), &["commit", "-qm", "metadata"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let output = cli(project.path())
        .args(["deps", "info", "shared"])
        .assert()
        .success();
    let info: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(info["alias"], "shared");
    assert_eq!(info["manifest"]["package"]["name"], "shared-package");
    assert_eq!(info["manifest"]["package"]["version"], "1.2.3");
    assert_eq!(info["manifest"]["compatibility"]["vectrune"], ">=999.0.0");
    assert_eq!(info["manifest"]["exports"]["shared"], "shared.rune");
    assert_eq!(info["commit"].as_str().unwrap().len(), 40);
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n",
    )
    .unwrap();
    assert!(load_rune_document_from_path(&project.path().join("app.rune")).is_ok());
}

#[test]
fn dependency_add_preserves_project_metadata_and_locked_dependencies() {
    let (_repo, project, url) = fixture();
    fs::write(project.path().join("vectrune.toml"), PACKAGE_METADATA).unwrap();
    fs::write(project.path().join("README.md"), "# Project").unwrap();
    fs::write(
        project.path().join("shared.rune"),
        "@Config/shared\nvalue = 1\n",
    )
    .unwrap();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    let manifest: toml::Value =
        toml::from_str(&fs::read_to_string(project.path().join("vectrune.toml")).unwrap()).unwrap();
    assert_eq!(
        manifest["package"]["authors"][0].as_str(),
        Some("Example author")
    );
    assert_eq!(
        manifest["compatibility"]["hosts"][0].as_str(),
        Some("native")
    );
    assert_eq!(manifest["exports"]["shared"].as_str(), Some("shared.rune"));
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
}

#[test]
fn metadata_validation_rejects_bad_versions_and_export_paths() {
    for (metadata, expected) in [
        (
            PACKAGE_METADATA.replace("1.2.3", "next"),
            "Invalid package version",
        ),
        (
            PACKAGE_METADATA.replace(">=0.3.13", "not a requirement"),
            "Invalid Vectrune compatibility",
        ),
        (
            PACKAGE_METADATA.replace("shared.rune", "../shared.rune"),
            "Metadata path",
        ),
        (
            PACKAGE_METADATA.replace("shared.rune", "missing.rune"),
            "does not exist",
        ),
        (
            PACKAGE_METADATA.replace("shared.rune", "README.md"),
            "must be a .rune file",
        ),
    ] {
        let project = TempDir::new().unwrap();
        fs::write(project.path().join("vectrune.toml"), metadata).unwrap();
        fs::write(project.path().join("README.md"), "Readme").unwrap();
        fs::write(project.path().join("shared.rune"), "@Config/shared\n").unwrap();
        let result = cli(project.path())
            .args(["deps", "install"])
            .assert()
            .failure();
        let error = String::from_utf8_lossy(&result.get_output().stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!project.path().join("vectrune.lock").exists());
    }
}

#[test]
fn info_accepts_existing_packages_without_metadata() {
    let (_repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let result = cli(project.path())
        .args(["deps", "info", "shared"])
        .assert()
        .success();
    let info: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert!(info["manifest"].is_null());
    assert!(
        cli(project.path())
            .args(["deps", "info", "missing"])
            .assert()
            .failure()
            .get_output()
            .stderr
            .len()
            > 0
    );
}

#[test]
fn require_signed_rejects_unsigned_even_if_already_cached() {
    let (_repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    for args in [
        vec!["deps", "install", "--require-signed"],
        vec!["deps", "update", "--require-signed"],
    ] {
        let output = cli(project.path()).args(args).assert().failure();
        assert!(String::from_utf8_lossy(&output.get_output().stderr)
            .contains("Dependency `shared` must declare a signer"));
        assert!(!project.path().join("vectrune.lock").exists());
    }
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let lock = fs::read(project.path().join("vectrune.lock")).unwrap();
    for args in [
        vec!["deps", "install", "--locked", "--require-signed"],
        vec!["deps", "update", "--require-signed"],
    ] {
        cli(project.path()).args(args).assert().failure();
        assert_eq!(
            fs::read(project.path().join("vectrune.lock")).unwrap(),
            lock
        );
    }
    let allowed = "0123456789ABCDEF0123456789ABCDEF01234567";
    let output = cli(project.path())
        .args(["deps", "install", "--locked", "--trusted-signer", allowed])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&output.get_output().stderr)
        .contains("Dependency `shared` must declare a signer"));
    let output = cli(project.path())
        .args(["deps", "update", "--trusted-signer", "bad"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&output.get_output().stderr).contains("Invalid trusted signer"));
    assert_eq!(
        fs::read(project.path().join("vectrune.lock")).unwrap(),
        lock
    );
}

#[test]
fn invalid_dependency_metadata_fails_without_writing_lock() {
    let (repo, project, url) = fixture();
    fs::write(
        repo.path().join("vectrune.toml"),
        PACKAGE_METADATA.replace("shared.rune", "../shared.rune"),
    )
    .unwrap();
    fs::write(repo.path().join("README.md"), "# Shared\n").unwrap();
    git(repo.path(), &["add", "vectrune.toml", "README.md"]);
    git(repo.path(), &["commit", "-qm", "invalid metadata"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    let result = cli(project.path())
        .args(["deps", "install"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("Metadata path"));
    assert!(!project.path().join("vectrune.lock").exists());
}

#[test]
fn git_package_is_locked_imported_and_verified() {
    let (repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .failure();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let original_lock = fs::read(project.path().join("vectrune.lock")).unwrap();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n@App\nname = Example\n",
    )
    .unwrap();
    let doc = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        doc.get_section("shared").unwrap().kv["value"].as_str(),
        Some("original")
    );
    let output = cli(project.path())
        .args(["app.rune", "-o", "json"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(&output.get_output().stdout).contains("original"));
    fs::rename(repo.path().join(".git"), repo.path().join("git-disabled")).unwrap();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    fs::rename(repo.path().join("git-disabled"), repo.path().join(".git")).unwrap();

    fs::write(
        repo.path().join("shared.rune"),
        "@Config/shared\nvalue = changed\n",
    )
    .unwrap();
    git(repo.path(), &["add", "shared.rune"]);
    git(repo.path(), &["commit", "-qm", "change"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    assert_eq!(
        fs::read(project.path().join("vectrune.lock")).unwrap(),
        original_lock
    );
    let paths = rune_runtime::rune_parser::load_rune_source_paths(&project.path().join("app.rune"))
        .unwrap();
    let package_file = paths.iter().find(|p| p.ends_with("shared.rune")).unwrap();
    let display = rune_runtime::packages::source_display_path(package_file).unwrap();
    assert!(
        display.starts_with("packages/")
            && !display.contains(&project.path().display().to_string())
    );
    fs::remove_dir_all(package_file.parent().unwrap()).unwrap();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    let doc = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        doc.get_section("shared").unwrap().kv["value"].as_str(),
        Some("original")
    );
    cli(project.path())
        .args(["deps", "update"])
        .assert()
        .success();
    let doc = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        doc.get_section("shared").unwrap().kv["value"].as_str(),
        Some("changed")
    );
    let paths = rune_runtime::rune_parser::load_rune_source_paths(&project.path().join("app.rune"))
        .unwrap();
    let package_file = paths.iter().find(|p| p.ends_with("shared.rune")).unwrap();
    fs::write(package_file, "tampered").unwrap();
    assert!(
        load_rune_document_from_path(&project.path().join("app.rune"))
            .unwrap_err()
            .to_string()
            .contains("integrity")
    );
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .failure();
}

#[test]
fn package_imports_are_confined_and_formatter_does_not_change_cache() {
    let (repo, project, url) = fixture();
    fs::write(
        repo.path().join("shared.rune"),
        "import \"../../../app.rune\"\n@Config/shared\nvalue = original\n",
    )
    .unwrap();
    fs::write(repo.path().join("vectrune.toml"), "").unwrap();
    git(repo.path(), &["add", "shared.rune", "vectrune.toml"]);
    git(repo.path(), &["commit", "-qm", "escape"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n@App\nname = Example\n",
    )
    .unwrap();
    let error = load_rune_document_from_path(&project.path().join("app.rune"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("escapes its package"), "{error}");
}

#[test]
fn formatting_does_not_modify_installed_package_sources() {
    let (repo, project, url) = fixture();
    let source = "@Config/shared\nvalue = {\"a\":1,\"b\":2,\"c\":3,\"d\":4,\"e\":5,\"f\":6,\"g\":7,\"h\":8,\"i\":9,\"j\":10,\"k\":11}\n";
    fs::write(repo.path().join("shared.rune"), source).unwrap();
    git(repo.path(), &["add", "shared.rune"]);
    git(repo.path(), &["commit", "-qm", "unformatted"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.autocrlf")
        .env("GIT_CONFIG_VALUE_0", "true")
        .args(["deps", "install"])
        .assert()
        .success();
    let app = project.path().join("app.rune");
    fs::write(
        &app,
        "import \"pkg:shared/shared.rune\"\n@App\nname = Example\n",
    )
    .unwrap();
    let paths = rune_runtime::rune_parser::load_rune_source_paths(&app).unwrap();
    let package_file = paths.iter().find(|p| p.ends_with("shared.rune")).unwrap();
    cli(project.path())
        .args(["fmt", "app.rune"])
        .assert()
        .success();
    assert_eq!(fs::read_to_string(package_file).unwrap(), source);
    load_rune_document_from_path(&app).unwrap();
}

#[test]
fn rejects_stale_lock_and_unsafe_imports() {
    let (_repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/../app.rune\"\n",
    )
    .unwrap();
    assert!(load_rune_document_from_path(&project.path().join("app.rune")).is_err());
    cli(project.path())
        .args(["deps", "add", &url, "--name", "another", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .failure();
}

#[test]
fn rejects_dependency_cycles() {
    let (repo, project, url) = fixture();
    fs::write(
        repo.path().join("vectrune.toml"),
        format!("[dependencies.other]\ngit = \"{url}\"\ntag = \"v1\"\n"),
    )
    .unwrap();
    git(repo.path(), &["add", "vectrune.toml"]);
    git(repo.path(), &["commit", "-qm", "transitive"]);
    git(repo.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    let output = cli(project.path())
        .args(["deps", "install"])
        .assert()
        .failure();
    let error = String::from_utf8_lossy(&output.get_output().stderr);
    assert!(
        error.contains("Dependency cycle") && error.contains("shared/other"),
        "{error}"
    );
    assert!(!project.path().join("vectrune.lock").exists());
}

#[test]
fn transitive_dependencies_are_locked_and_imported_in_package_scope() {
    let (parent, project, parent_url) = fixture();
    let (child, _unused, child_url) = fixture();
    fs::write(
        child.path().join("shared.rune"),
        "@Config/child\nvalue = child\n",
    )
    .unwrap();
    git(child.path(), &["add", "shared.rune"]);
    git(child.path(), &["commit", "-qm", "child"]);
    git(child.path(), &["tag", "-f", "v1"]);
    fs::write(
        parent.path().join("shared.rune"),
        "import \"pkg:inner/shared.rune\"\n@Config/parent\nvalue = parent\n",
    )
    .unwrap();
    fs::write(
        parent.path().join("vectrune.toml"),
        format!("[dependencies.inner]\ngit = \"{child_url}\"\ntag = \"v1\"\n"),
    )
    .unwrap();
    git(parent.path(), &["add", "shared.rune", "vectrune.toml"]);
    git(parent.path(), &["commit", "-qm", "parent"]);
    git(parent.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &parent_url, "--name", "outer", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let lock_path = project.path().join("vectrune.lock");
    let original = fs::read(&lock_path).unwrap();
    let lock: toml::Value = toml::from_str(std::str::from_utf8(&original).unwrap()).unwrap();
    assert_eq!(lock["version"].as_integer(), Some(2));
    assert!(lock["packages"]["outer/inner"]["commit"].as_str().is_some());
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:outer/shared.rune\"\n@App\nname = Example\n",
    )
    .unwrap();
    let doc = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        doc.get_section("child").unwrap().kv["value"].as_str(),
        Some("child")
    );
    assert_eq!(
        doc.get_section("parent").unwrap().kv["value"].as_str(),
        Some("parent")
    );
    fs::write(
        child.path().join("shared.rune"),
        "@Config/child\nvalue = changed\n",
    )
    .unwrap();
    git(child.path(), &["add", "shared.rune"]);
    git(child.path(), &["commit", "-qm", "change"]);
    git(child.path(), &["tag", "-f", "v1"]);
    let paths = rune_runtime::rune_parser::load_rune_source_paths(&project.path().join("app.rune"))
        .unwrap();
    let child_file = paths
        .iter()
        .find(|p| fs::read_to_string(p).unwrap().contains("@Config/child"))
        .unwrap();
    let parent_file = paths
        .iter()
        .find(|p| fs::read_to_string(p).unwrap().contains("@Config/parent"))
        .unwrap();
    let child_content = fs::read(child_file).unwrap();
    let child_pin = artifact_pin(&child_content);
    assert_eq!(
        inspect_native_artifact(project.path(), "outer/inner", "shared.rune", &child_pin)
            .unwrap()
            .bytes(),
        child_content
    );
    let info = cli(project.path())
        .args(["deps", "info", "outer/inner"])
        .assert()
        .success();
    let info: serde_json::Value = serde_json::from_slice(&info.get_output().stdout).unwrap();
    assert_eq!(info["alias"], "outer/inner");
    assert_eq!(
        info["commit"],
        lock["packages"]["outer/inner"]["commit"].as_str().unwrap()
    );
    assert!(info["signer"].is_null());
    assert!(info["manifest"].is_null());
    for bad in ["outer//inner", "outer/../inner", "/outer", "outer/inner/"] {
        cli(project.path())
            .args(["deps", "info", bad])
            .assert()
            .failure();
    }

    let mut invalid_lock = lock.clone();
    invalid_lock["packages"]["outer/inner"]["tag"] = toml::Value::String("v2".into());
    fs::write(&lock_path, toml::to_string(&invalid_lock).unwrap()).unwrap();
    assert!(
        inspect_native_artifact(project.path(), "outer/inner", "shared.rune", &child_pin).is_err()
    );
    let output = cli(project.path())
        .args(["deps", "info", "outer/inner"])
        .assert()
        .failure();
    assert!(
        String::from_utf8_lossy(&output.get_output().stderr).contains("differs from its manifest")
    );
    fs::write(&lock_path, &original).unwrap();

    let content = fs::read(parent_file).unwrap();
    fs::write(parent_file, b"tampered").unwrap();
    assert!(
        inspect_native_artifact(project.path(), "outer/inner", "shared.rune", &child_pin).is_err()
    );
    assert!(cli(project.path())
        .args(["deps", "info", "outer/inner"])
        .assert()
        .failure()
        .get_output()
        .stderr
        .windows(b"integrity".len())
        .any(|part| part == b"integrity"));
    fs::write(parent_file, content).unwrap();
    let content = fs::read(child_file).unwrap();
    fs::write(child_file, b"tampered").unwrap();
    assert!(
        inspect_native_artifact(project.path(), "outer/inner", "shared.rune", &child_pin).is_err()
    );
    assert!(cli(project.path())
        .args(["deps", "info", "outer/inner"])
        .assert()
        .failure()
        .get_output()
        .stderr
        .windows(b"integrity".len())
        .any(|part| part == b"integrity"));
    fs::write(child_file, content).unwrap();

    let mut orphan = lock.clone();
    let child_entry = orphan["packages"]["outer/inner"].clone();
    orphan["packages"]
        .as_table_mut()
        .unwrap()
        .insert("outer/ghost".into(), child_entry);
    fs::write(&lock_path, toml::to_string(&orphan).unwrap()).unwrap();
    let output = cli(project.path())
        .args(["deps", "info", "outer/ghost"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&output.get_output().stderr).contains("not declared"));
    fs::write(&lock_path, &original).unwrap();
    fs::remove_dir_all(child_file.parent().unwrap()).unwrap();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    assert_eq!(fs::read(&lock_path).unwrap(), original);
    assert_eq!(
        load_rune_document_from_path(&project.path().join("app.rune"))
            .unwrap()
            .get_section("child")
            .unwrap()
            .kv["value"]
            .as_str(),
        Some("child")
    );
    cli(project.path())
        .args(["deps", "update"])
        .assert()
        .success();
    assert_eq!(
        load_rune_document_from_path(&project.path().join("app.rune"))
            .unwrap()
            .get_section("child")
            .unwrap()
            .kv["value"]
            .as_str(),
        Some("changed")
    );
}

#[test]
fn package_section_collisions_fail_instead_of_silent_overrides() {
    let (_first, project, first_url) = fixture();
    let (_second, _unused, second_url) = fixture();
    cli(project.path())
        .args(["deps", "add", &first_url, "--name", "first", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args([
            "deps",
            "add",
            &second_url,
            "--name",
            "second",
            "--tag",
            "v1",
        ])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:first/shared.rune\"\nimport \"pkg:second/shared.rune\"\n",
    )
    .unwrap();
    let error = load_rune_document_from_path(&project.path().join("app.rune"))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Package section collision") && error.contains("Config/shared"),
        "{error}"
    );
}

#[test]
fn legacy_lockfiles_remain_usable_and_update_migrates_them() {
    let (_repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let lock_path = project.path().join("vectrune.lock");
    let mut lock: toml::Value = toml::from_str(&fs::read_to_string(&lock_path).unwrap()).unwrap();
    lock["version"] = toml::Value::Integer(1);
    let digest = lock["packages"]["shared"]["sha256"].as_str().unwrap();
    let cache = project.path().join(".vectrune/packages");
    let existing = fs::read_dir(&cache)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::rename(existing, cache.join(format!("shared-{digest}"))).unwrap();
    fs::write(&lock_path, toml::to_string_pretty(&lock).unwrap()).unwrap();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n",
    )
    .unwrap();
    cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    cli(project.path())
        .args(["deps", "update"])
        .assert()
        .success();
    let updated: toml::Value = toml::from_str(&fs::read_to_string(&lock_path).unwrap()).unwrap();
    assert_eq!(updated["version"].as_integer(), Some(2));
    load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
}

#[test]
fn lockfile_rejects_missing_or_unreferenced_transitive_entries() {
    let (parent, project, parent_url) = fixture();
    let (_child, _unused, child_url) = fixture();
    fs::write(
        parent.path().join("vectrune.toml"),
        format!("[dependencies.inner]\ngit = \"{child_url}\"\ntag = \"v1\"\n"),
    )
    .unwrap();
    git(parent.path(), &["add", "vectrune.toml"]);
    git(parent.path(), &["commit", "-qm", "dependencies"]);
    git(parent.path(), &["tag", "-f", "v1"]);
    cli(project.path())
        .args(["deps", "add", &parent_url, "--name", "outer", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    let lock_path = project.path().join("vectrune.lock");
    let mut lock: toml::Value = toml::from_str(&fs::read_to_string(&lock_path).unwrap()).unwrap();
    let packages = lock["packages"].as_table_mut().unwrap();
    let inner = packages.remove("outer/inner").unwrap();
    fs::write(&lock_path, toml::to_string_pretty(&lock).unwrap()).unwrap();
    let missing = cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&missing.get_output().stderr).contains("not locked"));
    let packages = lock["packages"].as_table_mut().unwrap();
    packages.insert("outer/inner".into(), inner.clone());
    packages.insert("outer/unreferenced".into(), inner);
    fs::write(&lock_path, toml::to_string_pretty(&lock).unwrap()).unwrap();
    let extra = cli(project.path())
        .args(["deps", "install", "--locked"])
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&extra.get_output().stderr).contains("graph differs"));
}

#[test]
fn dependency_aliases_are_local_and_can_select_different_revisions() {
    let (parent_a, project, url_a) = fixture();
    let (parent_b, _unused, url_b) = fixture();
    let (child, _unused, child_url) = fixture();
    fs::write(
        child.path().join("shared.rune"),
        "@Config/first_version\nvalue = one\n",
    )
    .unwrap();
    git(child.path(), &["add", "shared.rune"]);
    git(child.path(), &["commit", "-qm", "first version"]);
    git(child.path(), &["tag", "-f", "v1"]);
    fs::write(
        child.path().join("shared.rune"),
        "@Config/second_version\nvalue = two\n",
    )
    .unwrap();
    git(child.path(), &["add", "shared.rune"]);
    git(child.path(), &["commit", "-qm", "second version"]);
    git(child.path(), &["tag", "v2"]);
    for (parent, tag) in [(&parent_a, "v1"), (&parent_b, "v2")] {
        fs::write(
            parent.path().join("shared.rune"),
            "import \"pkg:common/shared.rune\"\n",
        )
        .unwrap();
        fs::write(
            parent.path().join("vectrune.toml"),
            format!("[dependencies.common]\ngit = \"{child_url}\"\ntag = \"{tag}\"\n"),
        )
        .unwrap();
        git(parent.path(), &["add", "shared.rune", "vectrune.toml"]);
        git(parent.path(), &["commit", "-qm", "parent dependency"]);
        git(parent.path(), &["tag", "-f", "v1"]);
    }
    cli(project.path())
        .args(["deps", "add", &url_a, "--name", "a", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "add", &url_b, "--name", "b", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:a/shared.rune\"\nimport \"pkg:b/shared.rune\"\n",
    )
    .unwrap();
    let document = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        document.get_section("first_version").unwrap().kv["value"].as_str(),
        Some("one")
    );
    assert_eq!(
        document.get_section("second_version").unwrap().kv["value"].as_str(),
        Some("two")
    );
    let lock: toml::Value =
        toml::from_str(&fs::read_to_string(project.path().join("vectrune.lock")).unwrap()).unwrap();
    assert_ne!(
        lock["packages"]["a/common"]["commit"],
        lock["packages"]["b/common"]["commit"]
    );
}

#[test]
fn project_sections_can_still_override_imported_package_sections() {
    let (_repo, project, url) = fixture();
    cli(project.path())
        .args(["deps", "add", &url, "--name", "shared", "--tag", "v1"])
        .assert()
        .success();
    cli(project.path())
        .args(["deps", "install"])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n@Config/shared\nvalue = local\n",
    )
    .unwrap();
    let doc = load_rune_document_from_path(&project.path().join("app.rune")).unwrap();
    assert_eq!(
        doc.get_section("shared").unwrap().kv["value"].as_str(),
        Some("local")
    );
}

#[test]
fn local_rune_install_is_live_and_machine_local() {
    let home = TempDir::new().unwrap();
    let workspace = TempDir::new().unwrap();
    let checkout = workspace.path().join("add on with spaces");
    let project = workspace.path().join("app");
    fs::create_dir(&checkout).unwrap();
    fs::create_dir(&project).unwrap();
    fs::write(
        checkout.join("vectrune.toml"),
        "[package]\nname = \"local-addon\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(checkout.join("main.rune"), "import \"details.rune\"\n").unwrap();
    let details = checkout.join("details.rune");
    fs::write(&details, "@Config/shared\nvalue = first\n").unwrap();
    fs::write(
        project.join("app.rune"),
        "import \"pkg:local-addon/main.rune\"\n@App\nname = Fixture\n",
    )
    .unwrap();
    let run = || {
        let mut command = cli(&project);
        command
            .env("HOME", home.path())
            .env("USERPROFILE", home.path());
        command
    };
    run()
        .args(["deps", "install"])
        .arg(&checkout)
        .assert()
        .success();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["app.rune", "-o", "json"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("first"));
    fs::write(&details, "@Config/shared\nvalue = edited\n").unwrap();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["app.rune", "-o", "json"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("edited"));
    assert!(String::from_utf8_lossy(
        &run()
            .args(["deps", "info", "local-addon"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("\"source\": \"local\""));
    assert!(String::from_utf8_lossy(
        &run()
            .args(["deps", "install", "--locked"])
            .assert()
            .failure()
            .get_output()
            .stderr
    )
    .contains("Remove local dependency records"));
    assert!(!project.join("vectrune.toml").exists());
    assert!(!project.join("vectrune.lock").exists());

    fs::write(project.join("outside.rune"), "@Config/outside\n").unwrap();
    fs::write(
        checkout.join("main.rune"),
        "import \"../app/outside.rune\"\n",
    )
    .unwrap();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["app.rune", "-o", "json"])
            .assert()
            .failure()
            .get_output()
            .stderr
    )
    .contains("escapes its package"));

    run()
        .args(["deps", "remove", "local-addon"])
        .assert()
        .success();
    run().args(["app.rune", "-o", "json"]).assert().failure();
    assert!(details.is_file());
    run()
        .args(["deps", "install"])
        .arg(&checkout)
        .arg("--global")
        .assert()
        .success();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["deps", "global", "list"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("local-addon"));
    run().args(["app.rune", "-o", "json"]).assert().failure();
    run()
        .args(["deps", "global", "remove", "local-addon"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["deps", "global", "list"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("No global dependencies"));
    assert!(checkout.join("vectrune.toml").is_file());
}

#[test]
fn local_override_preserves_the_pinned_dependency_files_and_restores_the_pin_on_removal() {
    let (_repo, project, url) = fixture();
    let home = TempDir::new().unwrap();
    let checkout = TempDir::new().unwrap();
    fs::write(
        checkout.path().join("vectrune.toml"),
        "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        checkout.path().join("shared.rune"),
        "@Config/shared\nvalue = checkout\n",
    )
    .unwrap();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:shared/shared.rune\"\n@App\nname = Fixture\n",
    )
    .unwrap();
    let run = || {
        let mut command = cli(project.path());
        command
            .env("HOME", home.path())
            .env("USERPROFILE", home.path());
        command
    };
    run()
        .args(["deps", "add", &url, "--tag", "v1", "--name", "shared"])
        .assert()
        .success();
    run().args(["deps", "install"]).assert().success();
    let manifest_path = project.path().join("vectrune.toml");
    let lock_path = project.path().join("vectrune.lock");
    let manifest = fs::read(&manifest_path).unwrap();
    let lock = fs::read(&lock_path).unwrap();

    assert!(String::from_utf8_lossy(
        &run()
            .args(["deps", "install"])
            .arg(checkout.path())
            .assert()
            .failure()
            .get_output()
            .stderr
    )
    .contains("--override"));
    run()
        .args(["deps", "install"])
        .arg(checkout.path())
        .arg("--override")
        .assert()
        .success();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["app.rune", "-o", "json"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("checkout"));
    run().args(["deps", "remove", "shared"]).assert().success();
    assert!(String::from_utf8_lossy(
        &run()
            .args(["app.rune", "-o", "json"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("original"));
    assert_eq!(fs::read(manifest_path).unwrap(), manifest);
    assert_eq!(fs::read(lock_path).unwrap(), lock);
    run().args(["deps", "remove", "shared"]).assert().success();
    run()
        .args(["deps", "install", "--locked"])
        .assert()
        .success();
    run().args(["app.rune", "-o", "json"]).assert().failure();
}

#[test]
fn local_checkout_resolves_its_own_locked_dependencies() {
    let (_repo, checkout, url) = fixture();
    let project = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let run = |root: &Path| {
        let mut command = cli(root);
        command
            .env("HOME", home.path())
            .env("USERPROFILE", home.path());
        command
    };
    fs::write(
        checkout.path().join("vectrune.toml"),
        "[package]\nname = \"outer\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        checkout.path().join("module.rune"),
        "import \"pkg:inner/shared.rune\"\n",
    )
    .unwrap();
    run(checkout.path())
        .args(["deps", "add", &url, "--tag", "v1", "--name", "inner"])
        .assert()
        .success();
    run(checkout.path())
        .args(["deps", "install"])
        .assert()
        .success();

    run(project.path())
        .args(["deps", "install"])
        .arg(checkout.path())
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:outer/module.rune\"\n@App\nname = Fixture\n",
    )
    .unwrap();
    let result = run(project.path())
        .args(["app.rune", "-o", "json"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("original"));
    assert!(!project.path().join("vectrune.lock").exists());
}
