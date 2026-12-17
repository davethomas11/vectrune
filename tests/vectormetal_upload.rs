#[path = "../runtime/vectormetal-graphics/config.rs"]
#[allow(dead_code)]
mod config;
#[path = "../runtime/vectormetal-graphics/upload.rs"]
mod upload;

#[test]
fn upload_ranges_are_validated_before_gpu_submission() {
    let buffers = vec![config::Buffer {
        name: "values".into(),
        count: 2,
        stride: 16,
        fields: vec![("value".into(), "vec4f".into())],
    }];
    assert_eq!(upload::validate(&buffers, "values", 0, 32).unwrap(), 0);
    assert_eq!(upload::validate(&buffers, "values", 28, 4).unwrap(), 0);
    for (name, offset, size) in [
        ("missing", 0, 4),
        ("values", 0, 0),
        ("values", 1, 4),
        ("values", 0, 3),
        ("values", 28, 8),
        ("values", u64::MAX - 3, 8),
    ] {
        assert!(upload::validate(&buffers, name, offset, size).is_err());
    }
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn upload_round_trips_through_the_native_gpu() {
    use std::{fs, path::PathBuf, process::Command};

    let workspace = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Cargo.toml",
            include_str!("../runtime/vectormetal-graphics/Cargo.toml"),
        ),
        (
            "Cargo.lock",
            include_str!("../runtime/vectormetal-graphics/Cargo.lock"),
        ),
        (
            "main.rs",
            include_str!("../runtime/vectormetal-graphics/main.rs"),
        ),
        (
            "config.rs",
            include_str!("../runtime/vectormetal-graphics/config.rs"),
        ),
        (
            "upload.rs",
            include_str!("../runtime/vectormetal-graphics/upload.rs"),
        ),
        ("app.json", "{}"),
    ] {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/vectormetal-graphics");
    fs::create_dir_all(&cache).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))
        .unwrap();
    lock.lock().unwrap();
    let version = Command::new("rustc")
        .arg("-vV")
        .output()
        .expect("rustc is required");
    assert!(version.status.success());
    let version = String::from_utf8(version.stdout).unwrap();
    let triple = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .expect("rustc host triple");
    let status = Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--target",
            triple,
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("storage_upload_reaches_gpu")
        .env("CARGO_TARGET_DIR", cache)
        .status()
        .expect("Cargo is required for native GPU tests");
    assert!(status.success());
}
