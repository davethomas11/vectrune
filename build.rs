use flate2::{write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn run_npm(dir: &Path, args: &[&str], minify: &str) -> std::io::Result<std::process::ExitStatus> {
    if cfg!(target_os = "windows") {
        Command::new("cmd")
            .arg("/C")
            .arg("npm")
            .args(args)
            .env("RUNE_MINIFY", minify)
            .current_dir(dir)
            .status()
    } else {
        Command::new("npm")
            .args(args)
            .env("RUNE_MINIFY", minify)
            .current_dir(dir)
            .status()
    }
}

fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let runtime_dir = Path::new(&manifest_dir).join("runtime").join("rune-web");
    let minify_flag = std::env::var("RUNE_MINIFY").unwrap_or_else(|_| {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            "1".to_string()
        } else {
            "0".to_string()
        }
    });

    println!("cargo:rerun-if-env-changed=RUNE_MINIFY");
    println!("cargo:rerun-if-changed=runtime/rune-web/src");
    println!("cargo:rerun-if-changed=runtime/shared");
    println!("cargo:rerun-if-changed=runtime/rune-web/vendor/staticmesh");
    println!("cargo:rerun-if-changed=runtime/rune-web/package.json");
    println!("cargo:rerun-if-changed=runtime/rune-web/build.mjs");

    // Only try to build if npm exists and the directory exists
    if runtime_dir.exists() {
        // Run npm install if node_modules is missing
        if !runtime_dir.join("node_modules").exists() {
            let status = run_npm(&runtime_dir, &["install"], &minify_flag);
            if let Ok(status) = status {
                if !status.success() {
                    println!("cargo:warning=Failed to run npm install in rune-web runtime");
                }
            }
        }

        // Run npm run build
        let status = run_npm(&runtime_dir, &["run", "build"], &minify_flag);
        match status {
            Ok(status) => {
                if !status.success() {
                    println!("cargo:warning=Failed to build rune-web runtime. TS compilation might have failed.");
                }
            }
            Err(e) => {
                println!(
                    "cargo:warning=Failed to invoke npm for rune-web runtime: {}",
                    e
                );
            }
        }
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bin=vectrune=/STACK:8388608"),
            Ok("gnu") => println!("cargo:rustc-link-arg-bin=vectrune=-Wl,--stack,8388608"),
            _ => {}
        }
    }

    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        let out_dir = Path::new(&std::env::var("OUT_DIR").unwrap()).to_path_buf();
        for file in [
            "rune-runtime.js",
            "rune-pixel-3d.js",
            "rune-sprite2d.js",
            "rune-pixel.js",
            "rune-logic-test.js",
            "rune-guppie-audio.js",
            "rune-retro-rpg.js",
            "rune-retro-gamepad.js",
            "rune-retro-preview.js",
            "rune-retro-cabinet.css",
        ] {
            let src = runtime_dir.join("dist").join(file);
            println!("cargo:rerun-if-changed={}", src.display());
            let raw = std::fs::read(&src)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", src.display()));
            let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
            encoder.write_all(&raw).unwrap();
            let compressed = encoder.finish().unwrap();
            let dst = out_dir.join(format!("{file}.gz"));
            if std::fs::read(&dst).ok().as_deref() != Some(compressed.as_slice()) {
                std::fs::write(&dst, compressed).unwrap();
            }
        }
    }

    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        for (name, file) in [
            ("RUNE_WEB_HASH", "rune-runtime.js"),
            ("RUNE_PIXEL_HASH", "rune-pixel.js"),
            ("RUNE_SPRITE2D_HASH", "rune-sprite2d.js"),
            ("RUNE_PIXEL3D_HASH", "rune-pixel-3d.js"),
            ("RUNE_ASCII_HASH", "rune-ascii-browser.js"),
        ] {
            let bytes = std::fs::read(runtime_dir.join("dist").join(file)).unwrap();
            println!("cargo:rustc-env={name}={:x}", Sha256::digest(bytes));
        }
    }
}
