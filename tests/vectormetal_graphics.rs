use assert_cmd::Command;
use std::{fs, path::Path};

#[test]
fn web_export_validates_and_preserves_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("starfield.js");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "web",
            "examples/vectormetal/graphics/starfield.rune",
            "-o",
        ])
        .arg(&output)
        .assert()
        .success();
    let javascript = fs::read_to_string(&output).unwrap();
    assert!(javascript.contains("export async function mount"));
    assert!(javascript.contains("const config = "));
    assert!(javascript.contains("dispatchWorkgroups"));
    assert!(javascript.contains("scroll_velocity: f32"));
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "web",
            "examples/vectormetal/graphics/starfield.rune",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(&output).unwrap(), javascript);
    let result = Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "web", "examples/vectormetal/sum.rune", "-o"])
        .arg(dir.path().join("console.js"))
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr)
        .contains("requires a VectorMetal graphics program"));
    let invalid = dir.path().join("invalid.rune");
    let text = fs::read_to_string("examples/vectormetal/graphics/starfield.rune").unwrap();
    fs::write(
        &invalid,
        text.replace("dispatch Update 375", "dispatch Stars 375"),
    )
    .unwrap();
    let rejected = dir.path().join("invalid.js");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "web"])
        .arg(&invalid)
        .arg("-o")
        .arg(&rejected)
        .assert()
        .failure();
    assert!(!rejected.exists());
    let loader = dir.path().join("loader.js");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "web-loader", "-o"])
        .arg(&loader)
        .assert()
        .success();
    assert!(fs::read_to_string(&loader)
        .unwrap()
        .contains("data-vectormetal-module"));
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "web-loader", "-o"])
        .arg(&loader)
        .assert()
        .failure();
}

#[test]
fn checks_graphics_examples_without_a_gpu() {
    for name in ["triangle", "starfield", "header-starfield", "depth"] {
        Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "check"])
            .arg(format!("examples/vectormetal/graphics/{name}.rune"))
            .assert()
            .success()
            .stderr("");
    }
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("invalid.rune");
    let text = fs::read_to_string("examples/vectormetal/graphics/starfield.rune").unwrap();
    fs::write(
        &source,
        text.replace("dispatch Update 375", "dispatch Stars 375"),
    )
    .unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "check"])
        .arg(source)
        .assert()
        .failure();
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
#[cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn native_depth_testing_occludes_later_fragments_and_clears_each_frame() {
    let dir = tempfile::tempdir().unwrap();
    let source = fs::read_to_string("examples/vectormetal/graphics/depth.rune").unwrap();
    let target = if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    for (name, text, expected) in [
        ("depth", source.clone(), [255, 0, 0]),
        (
            "no-depth",
            source.replace("depth = less", "depth = none"),
            [0, 255, 0],
        ),
    ] {
        let file = dir.path().join(format!("{name}.rune"));
        let binary = dir.path().join(name);
        fs::write(&file, text).unwrap();
        Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "build"])
            .arg(&file)
            .args(["--target", target, "--arch", arch, "-o"])
            .arg(&binary)
            .assert()
            .success();
        for frames in ["1", "2"] {
            let image = dir.path().join(format!("{name}-{frames}.ppm"));
            let output = std::process::Command::new(&binary)
                .arg("--capture")
                .arg(&image)
                .args(["--frames", frames])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let data = fs::read(image).unwrap();
            let header = b"P6\n128 128\n255\n";
            assert!(data.starts_with(header));
            let center = header.len() + (64 * 128 + 64) * 3;
            assert_eq!(&data[center..center + 3], &expected);
        }
    }
}

#[test]
#[cfg(unix)]
fn graphics_build_reports_progress_and_preserves_compiler_errors() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let cargo = dir.path().join("cargo");
    fs::write(
        &cargo,
        "#!/bin/sh\nprintf 'compiler diagnostic\\n' >&2\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let output = dir.path().join("program");
    let result = Command::cargo_bin("vectrune")
        .unwrap()
        .env("PATH", dir.path())
        .args([
            "vectormetal",
            "build",
            "examples/vectormetal/graphics/triangle.rune",
            "--arch",
            "arm64",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure()
        .stdout("");
    let stderr = String::from_utf8_lossy(&result.get_output().stderr);
    for stage in [
        "Validating graphics declarations and WGSL shaders",
        "Preparing graphics runtime",
        "Waiting for graphics build cache",
        "Compiling and linking GPU executable",
        "compiler diagnostic",
        "graphics build failed",
    ] {
        assert!(stderr.contains(stage), "{stderr}");
    }
    assert!(!stderr.contains("Publishing"));
    assert!(!stderr.contains('\u{1b}'));
    assert!(!output.exists());

    fs::write(&output, b"old executable").unwrap();
    let result = Command::cargo_bin("vectrune")
        .unwrap()
        .env("PATH", dir.path())
        .args([
            "vectormetal",
            "build",
            "examples/vectormetal/graphics/triangle.rune",
            "--arch",
            "arm64",
            "--force",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("compiler diagnostic"));
    assert_eq!(fs::read(&output).unwrap(), b"old executable");
}

#[test]
#[cfg(all(
    unix,
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn generic_build_routes_graphics_to_cargo() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let cargo = dir.path().join("cargo");
    fs::write(
        &cargo,
        "#!/bin/sh\nprintf 'graphics cargo invoked\\n' >&2\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let output = dir.path().join("program");
    let result = Command::cargo_bin("vectrune")
        .unwrap()
        .env("PATH", dir.path())
        .args(["build", "examples/vectormetal/graphics/triangle.rune", "-o"])
        .arg(&output)
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&result.get_output().stderr);
    assert!(stderr.contains("graphics cargo invoked"), "{stderr}");
    assert!(!output.exists());
}

#[test]
fn graphics_build_rejects_console_compiler_and_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("program");
    fs::write(&output, "existing").unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/vectormetal/graphics/triangle.rune",
            "--target",
            "macos",
            "--arch",
            "arm64",
            "-o",
        ])
        .arg(&output)
        .assert()
        .failure();
    assert_eq!(fs::read_to_string(output).unwrap(), "existing");
    Command::cargo_bin("vectrune")
        .unwrap()
        .args([
            "vectormetal",
            "build",
            "examples/vectormetal/graphics/triangle.rune",
            "--arch",
            "arm64",
            "--cc",
            "cc",
            "-o",
        ])
        .arg(dir.path().join("new"))
        .assert()
        .failure();
}

fn pixels(path: &Path) -> Vec<u8> {
    let data = fs::read(path).unwrap();
    let header_end = data
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(2)
        .unwrap()
        .0
        + 1;
    assert!(data.starts_with(b"P6\n1280 720\n255\n"));
    assert_eq!(data.len() - header_end, 1280 * 720 * 3);
    data[header_end..].to_vec()
}

#[test]
#[ignore = "Requires a native GPU, Rust graphics toolchain, and platform SDK; builds standalone binaries"]
#[cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
fn native_gpu_starfield_has_visible_animated_compute_particles() {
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
    let original = fs::read_to_string("examples/vectormetal/graphics/starfield.rune").unwrap();
    let background = dir.path().join("background.rune");
    fs::write(
        &background,
        original.replace("    dispatch Update 375\n", ""),
    )
    .unwrap();
    let mut captures = vec![];
    for (name, source) in [
        (
            "starfield",
            Path::new("examples/vectormetal/graphics/starfield.rune"),
        ),
        ("background", background.as_path()),
    ] {
        let binary = dir.path().join(name);
        Command::cargo_bin("vectrune")
            .unwrap()
            .args(["vectormetal", "build"])
            .arg(source)
            .args(["--target", target, "--arch", arch, "-o"])
            .arg(&binary)
            .assert()
            .success();
        let capture = dir.path().join(format!("{name}.ppm"));
        let result = std::process::Command::new(&binary)
            .arg("--capture")
            .arg(&capture)
            .args(["--frames", "60"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        captures.push(pixels(&capture));
        if name == "starfield" {
            let early = dir.path().join("early.ppm");
            assert!(std::process::Command::new(&binary)
                .arg("--capture")
                .arg(&early)
                .args(["--frames", "1"])
                .status()
                .unwrap()
                .success());
            let early = pixels(&early);
            let changed = early
                .chunks_exact(3)
                .zip(captures[0].chunks_exact(3))
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 20))
                .count();
            assert!(
                changed > 10000,
                "GPU animation did not visibly change the image"
            );
            assert!(!std::process::Command::new(&binary)
                .arg("--capture")
                .arg(&capture)
                .status()
                .unwrap()
                .success());
        }
    }
    let bright = |image: &[u8]| {
        image
            .chunks_exact(3)
            .filter(|p| p.iter().any(|v| *v > 180))
            .count()
    };
    assert!(
        bright(&captures[0]) > bright(&captures[1]) + 1000,
        "compute particles are missing"
    );
    let triangle = dir.path().join("triangle");
    let triangle_source = dir.path().join("triangle-scroll.rune");
    let source = fs::read_to_string("examples/vectormetal/graphics/triangle.rune").unwrap();
    fs::write(
        &triangle_source,
        source.replace(
            "return vec4f(vertex.color, 1.0);",
            "return vec4f(frame.scroll, 1.0 - abs(frame.scroll_velocity), 0.0, 1.0);",
        ),
    )
    .unwrap();
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["vectormetal", "build"])
        .arg(&triangle_source)
        .args(["--target", target, "--arch", arch, "-o"])
        .arg(&triangle)
        .assert()
        .success();
    let image = dir.path().join("triangle.ppm");
    assert!(std::process::Command::new(&triangle)
        .arg("--capture")
        .arg(&image)
        .status()
        .unwrap()
        .success());
    let data = fs::read(image).unwrap();
    let header = b"P6\n960 640\n255\n";
    assert!(data.starts_with(header));
    let center = header.len() + (320 * 960 + 480) * 3;
    assert_eq!(&data[center..center + 3], &[0, 255, 0]);
}
