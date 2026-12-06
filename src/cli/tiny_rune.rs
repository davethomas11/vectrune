//! Build-host frontend for Tiny Rune. The emitted plan contains no parser code.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
};

use crate::{object_syntax::CompiledExpression, rune_ast::Value, rune_parser};
use anyhow::{bail, Context, Result};
use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};
use serde_json::{json, Value as Json};

pub fn command() -> Command {
    Command::new("tiny")
        .about("Work with the Tiny Rune compiler profile")
        .subcommand_required(true)
        .subcommand(target_args(
            Command::new("check")
                .about("Check a Rune file for Tiny Rune compatibility")
                .after_help("Requires Python 3.10 or newer. The compatibility check creates no build artifacts."),
        ))
        .subcommand(target_args(
            Command::new("build")
                .about("Build a Linux Docker context, macOS or Windows executable, or bare-metal ARM64 kernel")
                .arg(Arg::new("output").short('o').long("output").value_name("DIR")
                    .value_parser(value_parser!(PathBuf))
                    .help("Output directory. Defaults to target/tiny-rune/<source>-<target>-<arch>"))
                .arg(Arg::new("clang").long("clang").value_name("PATH").value_parser(value_parser!(PathBuf)).help("Clang compiler to use"))
                .arg(Arg::new("lld").long("lld").value_name("PATH").value_parser(value_parser!(PathBuf)).help("LLD linker to use"))
                .arg(Arg::new("zig").long("zig").value_name("PATH").value_parser(value_parser!(PathBuf)).help("Zig compiler for Windows builds"))
                .arg(Arg::new("link-map").long("link-map").action(ArgAction::SetTrue).help("Write a map of linked code")),
        ))
}

fn target_args(command: Command) -> Command {
    command
        .arg(Arg::new("source").value_name("SOURCE").required(true).value_parser(value_parser!(PathBuf)))
        .arg(Arg::new("target").long("target").value_parser(["linux", "macos", "windows", "kernel"]).default_value("linux"))
        .arg(Arg::new("arch").long("arch").value_parser(["arm64", "amd64", "native"])
            .help("Target CPU architecture. Defaults to amd64 for Windows and arm64 elsewhere. Use native for this Vectrune binary's CPU architecture"))
}

pub fn run_command(matches: &ArgMatches) -> Result<i32> {
    let (command, args) = matches.subcommand().expect("tiny requires a subcommand");
    let source = args
        .get_one::<PathBuf>("source")
        .expect("source is required");
    let target = args.get_one::<String>("target").unwrap();
    let arch = match args.get_one::<String>("arch").map(String::as_str)
        .unwrap_or(if target == "windows" { "amd64" } else { "arm64" }) {
        "native" => match env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "amd64",
            arch => bail!("Tiny Rune has no target for native architecture {arch}; choose --arch arm64 or amd64"),
        },
        arch => arch,
    };
    match command {
        "check" => check(source, target, arch),
        "build" => build(source, target, arch, args),
        _ => unreachable!("clap validates tiny subcommands"),
    }
}

const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
const PYTHON_VERSION_GUARD: &str = "import sys\nif sys.version_info < (3, 10):\n    sys.exit('Tiny Rune requires Python 3.10 or newer')\n";

fn python(code: &str) -> Process {
    let mut process = Process::new(PYTHON);
    process.args(["-I", "-S", "-X", "utf8", "-c", code]);
    process
}

fn python_required() -> String {
    format!("Tiny Rune requires Python 3.10 or newer ({PYTHON} on PATH)")
}

fn check(source: &Path, target: &str, arch: &str) -> Result<i32> {
    // Embed just the shared compatibility rules. The builder imports the same module.
    const PROFILE: &str = concat!(
        include_str!("../../runtime/tiny-rune/tiny_profile.py"),
        "\ncheck_from_stdin()\n",
    );
    let request = match fs::read_to_string(source) {
        Ok(source) => match plan(&source) {
            Ok(plan) => plan,
            Err(error) => json!({"error": format!("Error: {error:?}")}),
        },
        Err(error) => json!({"error": error.to_string()}),
    };
    let request = serde_json::to_vec(&request)?;
    let mut child = python(&format!("{PYTHON_VERSION_GUARD}{PROFILE}"))
        .arg(source)
        .arg(target)
        .arg(arch)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(python_required)?;
    let written = child.stdin.take().unwrap().write_all(&request);
    let status = child.wait()?;
    if status.success() {
        written?;
    }
    Ok(status.code().unwrap_or(1))
}

fn build(source: &Path, target: &str, arch: &str, args: &ArgMatches) -> Result<i32> {
    let output = args
        .get_one::<PathBuf>("output")
        .cloned()
        .unwrap_or_else(|| {
            let mut name = source
                .file_stem()
                .unwrap_or_else(|| "app".as_ref())
                .to_os_string();
            name.push(format!("-{target}-{arch}"));
            Path::new("target/tiny-rune").join(name)
        });
    let output = std::path::absolute(output)?;

    // Keep the builder and the support sources versioned with this Vectrune binary.
    // The staged tree preserves the relative paths used by Cargo and the linker.
    let workspace = tempfile::Builder::new()
        .prefix("vectrune-tiny-build-")
        .tempdir()?;
    for (name, contents) in BUILD_FILES {
        let path = workspace.path().join(name);
        fs::create_dir_all(path.parent().expect("embedded file has a parent"))?;
        fs::write(path, contents)?;
    }

    let launcher = format!(
        "{PYTHON_VERSION_GUARD}{}",
        r#"
from pathlib import Path
import runpy
script = sys.argv[1]
sys.argv = sys.argv[1:]
sys.path.insert(0, str(Path(script).parent))
runpy.run_path(script, run_name="__main__")
"#
    );
    let mut process = python(&launcher);
    process
        .arg(workspace.path().join("runtime/tiny-rune/build.py"))
        .args(["--target", target, "--arch", arch])
        .arg("--output")
        .arg(&output)
        .arg("--vectrune")
        .arg(env::current_exe()?);
    for flag in ["clang", "lld", "zig"] {
        if let Some(path) = args.get_one::<PathBuf>(flag) {
            process.arg(format!("--{flag}")).arg(path);
        }
    }
    if args.get_flag("link-map") {
        process.arg("--link-map");
    }
    let status = process
        .arg("--")
        .arg(source)
        .status()
        .with_context(python_required)?;
    if status.success() {
        let binary = match target {
            "kernel" => "vectrune-kernel.elf",
            "macos" => "vectrune-rest",
            "windows" => "vectrune-rest.exe",
            _ => {
                println!("Docker context at {}", output.display());
                "rootfs/vectrune-rest"
            }
        };
        println!("Binary written to {}", output.join(binary).display());
    }
    Ok(status.code().unwrap_or(1))
}

macro_rules! builder_files {
    ($($path:literal),+ $(,)?) => {
        &[$(($path, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $path)))),+]
    };
}

const BUILD_FILES: &[(&str, &str)] = builder_files![
    "LICENSE",
    "runtime/tiny-rune/build.py",
    "runtime/tiny-rune/tiny_profile.py",
    "runtime/tiny-rune/Dockerfile",
    "runtime/tiny-rune/body.c",
    "runtime/tiny-rune/http.c",
    "runtime/tiny-rune/http.h",
    "runtime/tiny-rune/host_port.h",
    "runtime/tiny-rune/kernel.S",
    "runtime/tiny-rune/kernel.c",
    "runtime/tiny-rune/kernel.ld",
    "runtime/tiny-rune/linux.S",
    "runtime/tiny-rune/linux.c",
    "runtime/tiny-rune/linux.ld",
    "runtime/tiny-rune/linux-json.ld",
    "runtime/tiny-rune/macos.c",
    "runtime/tiny-rune/memory.c",
    "runtime/tiny-rune/storage.c",
    "runtime/tiny-rune/storage_windows.c",
    "runtime/tiny-rune/windows.c",
    "runtime/tiny-rune/windows-kernel32.def",
    "runtime/tiny-rune/windows-stack.S",
    "runtime/tiny-rune/windows-ws2_32.def",
    "runtime/tiny-rune/json/Cargo.toml",
    "runtime/tiny-rune/json/Cargo.lock",
    "runtime/tiny-rune/json/RUST-LICENSE-MIT",
    "runtime/tiny-rune/json/src/lib.rs",
    "runtime/tiny-rune/json/src/condition.rs",
    "runtime/tiny-rune/json/src/storage.rs",
    "runtime/tiny-rune/json/src/verify.rs",
    "src/json_file.rs",
    "src/json_number.rs",
    "src/schema_validation.rs",
];

pub fn run() -> Result<()> {
    let mut source = String::new();
    io::stdin().read_to_string(&mut source)?;
    println!("{}", plan(&source)?);
    Ok(())
}

fn plan(source: &str) -> Result<Json> {
    let (imports, source) = rune_parser::extract_imports(source, "<tiny-rune>")?;
    if !imports.is_empty() {
        bail!("Tiny Rune requires a single Rune source without imports");
    }
    let document = rune_parser::parse_rune(&source)?;
    let sections = document.sections.iter().map(|section| -> Json {
        let mut series = serde_json::Map::new();
        let mut errors = Vec::new();
        for (key, sequence) in &section.series {
            let steps = if section.path.first().is_some_and(|part| part == "Route") && key == "run" {
                sequence.iter().filter_map(|step| match lower_step(step) {
                    Ok(step) => Some(step),
                    Err(error) => {
                        errors.push(error.to_string());
                        None
                    }
                }).collect::<Vec<_>>()
            } else {
                sequence.iter().map(Value::to_json).collect()
            };
            series.insert(key.clone(), json!(steps));
        }
        let properties: serde_json::Map<_, _> = section.kv.iter()
            .map(|(key, value)| (key.clone(), value.to_json())).collect();
        json!({"path": section.path, "properties": properties, "series": series, "records": !section.records.is_empty(), "errors": errors})
    }).collect::<Vec<_>>();
    Ok(json!({"version": 1, "sections": sections}))
}

fn lower_step(step: &Value) -> Result<Json> {
    match step {
        Value::String(source) => {
            let response = source.strip_prefix("respond").and_then(|args| {
                args.strip_prefix(char::is_whitespace)?
                    .trim_start()
                    .split_once(char::is_whitespace)
            });
            if let Some((status, body)) = response {
                let body = body.trim_start();
                if body.starts_with('{') {
                    let expression =
                        CompiledExpression::compile(body).map_err(anyhow::Error::msg)?;
                    return Ok(
                        json!({"status": status, "shape": expression.tiny_response_shape().map_err(anyhow::Error::msg)?}),
                    );
                }
            }
            Ok(json!(source))
        }
        Value::Map(map) if map.len() == 1 => {
            let (key, value) = map.iter().next().unwrap();
            let Value::List(steps) = value else {
                bail!("Tiny Rune expects a run block");
            };
            let steps = steps.iter().map(lower_step).collect::<Result<Vec<_>>>()?;
            if let Some(source) = key.strip_prefix("if ") {
                let (root, field, op, threshold) = crate::core::tiny_numeric_condition(source)
                    .ok_or_else(|| {
                        anyhow::anyhow!("Tiny Rune expects a numeric field comparison: {source}")
                    })?;
                Ok(
                    json!({"if": {"root": root, "field": field, "op": op, "threshold": threshold}, "steps": steps}),
                )
            } else if key == "else" {
                Ok(json!({"else": steps}))
            } else {
                bail!("unsupported Tiny Rune block: {key}");
            }
        }
        _ => bail!("unsupported Tiny Rune step"),
    }
}
