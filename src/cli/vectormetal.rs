use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command as Process;

use anyhow::{bail, ensure, Context, Result};
use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};

#[path = "vectormetal_graphics.rs"]
pub mod graphics;

pub(crate) fn compile_web_module(source: &str) -> Result<String> {
    ensure!(
        graphics::is_graphics(source),
        "web target requires a VectorMetal graphics program with @Window"
    );
    graphics::web_module(&graphics::compile(source)?)
}

pub(super) struct BuildProgress {
    spinner: super::spinner::Spinner,
    label: &'static str,
}

impl BuildProgress {
    fn new(source: &Path) -> Result<Self> {
        let progress = Self {
            spinner: super::ai::progress_spinner(String::new())?,
            label: "VectorMetal",
        };
        progress.step(format!("Reading {}", source.display()));
        Ok(progress)
    }

    pub(super) fn guppie(source: &Path) -> Result<Self> {
        let progress = Self {
            spinner: super::ai::progress_spinner(String::new())?,
            label: "Guppie",
        };
        progress.step(format!("Loaded {}", source.display()));
        Ok(progress)
    }

    pub(super) fn step(&self, message: impl AsRef<str>) {
        let message = format!("{}: {}", self.label, message.as_ref());
        self.spinner.set_message(message.clone());
        if self.spinner.is_hidden() {
            eprintln!("{message}");
        }
    }

    pub(super) fn finish(&self) {
        self.spinner.finish_and_clear();
    }

    fn run_compiler(&self, command: &mut Process) -> std::io::Result<std::process::ExitStatus> {
        let mut child = command.stderr(std::process::Stdio::piped()).spawn()?;
        let diagnostics = (|| {
            let mut reader = BufReader::new(child.stderr.take().expect("piped compiler stderr"));
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line)? != 0 {
                self.spinner
                    .suspend(|| std::io::stderr().lock().write_all(&line))?;
                line.clear();
            }
            Ok::<_, std::io::Error>(())
        })();
        let status = child.wait()?;
        diagnostics?;
        Ok(status)
    }
}

impl Drop for BuildProgress {
    fn drop(&mut self) {
        self.finish();
    }
}

pub fn command() -> Command {
    Command::new("vectormetal")
        .about("Compile experimental VectorMetal programs")
        .subcommand_required(true)
        .subcommand(
            Command::new("check")
                .about("Validate a VectorMetal program")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
        .subcommand(
            Command::new("web-loader")
                .about("Export the optional Rune-Web VectorMetal loader")
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
        .subcommand(
            Command::new("web")
                .about("Compile a VectorMetal graphics program to a standalone JavaScript module")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
        .subcommand(
            Command::new("build")
                .about("Build a Linux, macOS, or Windows executable (C for console, Cargo for GPU graphics)")
                .arg(
                    Arg::new("source")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("target")
                        .long("target")
                        .default_value("linux")
                        .value_parser(["linux", "macos", "windows"])
                        .help("Target operating system (default: linux)"),
                )
                .arg(
                    Arg::new("arch")
                        .long("arch")
                        .required(true)
                        .value_parser(["x86_64", "arm64"]),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .required(true)
                        .value_parser(value_parser!(PathBuf)),
                )
                .arg(
                    Arg::new("force")
                        .short('f')
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Replace existing output after a successful build"),
                )
                .arg(
                    Arg::new("cc")
                        .long("cc")
                        .value_name("COMPILER")
                        .value_parser(value_parser!(PathBuf)),
                ),
        )
}

pub fn run(matches: &ArgMatches) -> Result<()> {
    let (action, args) = matches.subcommand().expect("subcommand required");
    if action == "web-loader" {
        return graphics::build_web_loader(args);
    }
    let source = args.get_one::<PathBuf>("source").expect("source required");
    if action == "build" {
        check_output(
            source,
            args.get_one::<PathBuf>("output").expect("output required"),
            args.get_flag("force"),
        )?;
    }
    let progress = if action == "build" {
        Some(BuildProgress::new(source)?)
    } else {
        None
    };
    let text =
        fs::read_to_string(source).with_context(|| format!("reading {}", source.display()))?;
    if graphics::is_graphics(&text) {
        if let Some(progress) = &progress {
            progress.step("Validating graphics declarations and WGSL shaders");
        }
        let config = graphics::compile(&text)?;
        if action == "check" {
            println!("VectorMetal graphics program is valid");
            return Ok(());
        }
        if action == "web" {
            return graphics::build_web(&config, args);
        }
        ensure!(
            args.get_one::<PathBuf>("cc").is_none(),
            "--cc is only supported for console programs; graphics builds use Cargo"
        );
        return graphics::build(&config, args, progress.as_ref().expect("build progress"));
    }
    ensure!(
        action != "web",
        "web target requires a VectorMetal graphics program with @Window"
    );
    if let Some(progress) = &progress {
        progress.step("Validating instructions and generating C");
    }
    let program = compile(&text)?;
    if action == "check" {
        println!("VectorMetal program is valid");
        return Ok(());
    }
    let progress = progress.as_ref().expect("build progress");
    let arch = args
        .get_one::<String>("arch")
        .expect("architecture required");
    let target = args
        .get_one::<String>("target")
        .expect("target has default");
    ensure!(
        target != "windows",
        "VectorMetal console builds are not supported for --target windows; only GPU graphics and Guppie support Windows"
    );
    let output = args.get_one::<PathBuf>("output").expect("output required");
    let default_cc = if target == "macos" {
        "clang"
    } else if cfg!(target_os = "linux")
        && ((arch == "x86_64" && cfg!(target_arch = "x86_64"))
            || (arch == "arm64" && cfg!(target_arch = "aarch64")))
    {
        "cc"
    } else if arch == "x86_64" {
        "x86_64-linux-gnu-gcc"
    } else {
        "aarch64-linux-gnu-gcc"
    };
    let cc = args
        .get_one::<PathBuf>("cc")
        .map(PathBuf::as_path)
        .unwrap_or_else(|| Path::new(default_cc));
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let workspace = tempfile::Builder::new()
        .prefix(".vectormetal-")
        .tempdir_in(parent)
        .with_context(|| format!("creating temporary build directory in {}", parent.display()))?;
    let c_path = workspace.path().join("program.c");
    let binary = workspace.path().join("program");
    progress.step("Preparing native build");
    fs::write(&c_path, program)?;
    let mut compiler = Process::new(cc);
    compiler.args(["-std=c11", "-O2"]);
    if target == "macos" {
        compiler.arg("-target").arg(format!("{arch}-apple-macos"));
    }
    progress.step(format!(
        "Compiling and linking for {target}/{arch} with {}",
        cc.display()
    ));
    compiler.arg(&c_path).arg("-o").arg(&binary);
    let status = progress
        .run_compiler(&mut compiler)
        .with_context(|| format!("starting compiler {}", cc.display()))?;
    ensure!(status.success(), "C compiler failed with {status}");
    progress.step("Validating executable architecture");
    validate_binary(&binary, target, arch)?;
    progress.step(format!("Publishing {}", output.display()));
    publish_binary(&binary, output, args.get_flag("force"))?;
    progress.finish();
    println!("Built {}", output.display());
    Ok(())
}

pub(super) fn check_output(source: &Path, output: &Path, force: bool) -> Result<()> {
    match fs::symlink_metadata(output) {
        Ok(metadata) => {
            ensure!(
                !metadata.is_dir(),
                "output is a directory: {}",
                output.display()
            );
            ensure!(
                force,
                "output already exists: {} (pass --force to replace it)",
                output.display()
            );
            if let (Ok(source), Ok(output)) = (fs::canonicalize(source), fs::canonicalize(output)) {
                ensure!(source != output, "output must not replace the source file");
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("checking {}", output.display())),
    }
    Ok(())
}

fn publish_binary(binary: &Path, output: &Path, force: bool) -> Result<()> {
    if force {
        fs::rename(binary, output)
    } else {
        fs::hard_link(binary, output)
    }
    .with_context(|| format!("publishing {}", output.display()))
}

fn validate_binary(path: &Path, target: &str, arch: &str) -> Result<()> {
    let mut file = fs::File::open(path).context("compiler did not produce an executable")?;
    if target == "linux" {
        let mut header = [0u8; 20];
        file.read_exact(&mut header)
            .context("compiler output has no complete ELF header")?;
        let machine = if arch == "x86_64" { 62 } else { 183 };
        ensure!(
            &header[..4] == b"\x7fELF"
                && header[4] == 2
                && header[5] == 1
                && header[6] == 1
                && matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
                && u16::from_le_bytes([header[18], header[19]]) == machine,
            "compiler output is not a little-endian 64-bit ELF executable for {arch}"
        );
    } else if target == "windows" {
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos)
            .context("compiler output has no complete DOS header")?;
        ensure!(
            &dos[..2] == b"MZ",
            "compiler output is not a Windows PE executable"
        );
        let pe_offset = u32::from_le_bytes(dos[0x3c..0x40].try_into().unwrap()) as u64;
        ensure!(
            (64..=16 * 1024 * 1024).contains(&pe_offset),
            "invalid Windows PE header offset"
        );
        file.seek(SeekFrom::Start(pe_offset))
            .context("seeking to Windows PE header")?;
        let mut pe = [0u8; 26];
        file.read_exact(&mut pe)
            .context("compiler output has no complete Windows PE header")?;
        let machine = if arch == "x86_64" { 0x8664 } else { 0xaa64 };
        let optional_size = u16::from_le_bytes([pe[20], pe[21]]);
        let characteristics = u16::from_le_bytes([pe[22], pe[23]]);
        let optional_magic = u16::from_le_bytes([pe[24], pe[25]]);
        ensure!(
            &pe[..4] == b"PE\0\0"
                && u16::from_le_bytes([pe[4], pe[5]]) == machine
                && optional_size >= 2
                && (characteristics & 0x0002) != 0
                && (characteristics & 0x2000) == 0
                && optional_magic == 0x020b,
            "compiler output is not a 64-bit Windows PE executable for {arch}"
        );
    } else {
        let mut header = [0u8; 32];
        file.read_exact(&mut header)
            .context("compiler output has no complete Mach-O header")?;
        let word =
            |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
        let cpu = if arch == "x86_64" {
            0x01000007
        } else {
            0x0100000c
        };
        ensure!(
            word(0) == 0xfeedfacf && word(4) == cpu && word(12) == 2,
            "compiler output is not a 64-bit Mach-O executable for {arch}"
        );
        let count = word(16);
        let size = word(20) as usize;
        ensure!(
            size <= 16 * 1024 * 1024 && count as usize <= size / 8,
            "invalid Mach-O load command table"
        );
        let mut commands = vec![0; size];
        file.read_exact(&mut commands)
            .context("incomplete Mach-O load commands")?;
        let mut offset = 0usize;
        let mut macos = false;
        for _ in 0..count {
            ensure!(offset + 8 <= size, "invalid Mach-O load command");
            let cmd = u32::from_le_bytes(commands[offset..offset + 4].try_into().unwrap());
            let len =
                u32::from_le_bytes(commands[offset + 4..offset + 8].try_into().unwrap()) as usize;
            ensure!(
                len >= 8 && len % 8 == 0 && len <= size - offset,
                "invalid Mach-O load command size"
            );
            if cmd == 0x32 {
                ensure!(len >= 24, "invalid Mach-O build version command");
                let platform =
                    u32::from_le_bytes(commands[offset + 8..offset + 12].try_into().unwrap());
                ensure!(
                    platform == 1,
                    "compiler produced a Mach-O for a non-macOS platform"
                );
                macos = true;
            } else if cmd == 0x24 {
                ensure!(len >= 16, "invalid Mach-O minimum version command");
                macos = true;
            }
            offset += len;
        }
        ensure!(
            offset == size && macos,
            "compiler output does not identify a macOS executable"
        );
    }
    Ok(())
}

fn identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn operand(s: &str, vars: &BTreeSet<String>) -> Result<String> {
    if !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit()) {
        let n = s
            .parse::<u64>()
            .context("integer literal exceeds 64 bits")?;
        return Ok(format!("UINT64_C({n})"));
    }
    ensure!(
        vars.contains(s),
        "unknown variable or invalid unsigned integer: {s}"
    );
    Ok(format!("vm_v_{s}"))
}

struct Instruction {
    line: usize,
    indent: usize,
    words: Vec<String>,
}

fn condition(words: &[&str], vars: &BTreeSet<String>) -> Result<String> {
    match words {
        [left, op @ ("==" | "!=" | "<" | "<=" | ">" | ">="), right] => Ok(format!(
            "{} {op} {}",
            operand(left, vars)?,
            operand(right, vars)?
        )),
        _ => bail!("expected LEFT comparison RIGHT"),
    }
}

fn emit_block(
    instructions: &[Instruction],
    pos: &mut usize,
    indent: usize,
    depth: usize,
    vars: &BTreeSet<String>,
    labels: &HashSet<String>,
    out: &mut String,
) -> Result<()> {
    ensure!(
        depth <= 64,
        "structured control flow cannot nest more than 64 levels"
    );
    while let Some(item) = instructions.get(*pos) {
        if item.indent < indent {
            break;
        }
        ensure!(
            item.indent == indent,
            "line {}: unexpected indentation",
            item.line
        );
        let words: Vec<_> = item.words.iter().map(String::as_str).collect();
        if words.first() == Some(&"else:") {
            break;
        }
        if matches!(words.first(), Some(&"if" | &"while")) {
            let header = item.words.join(" ");
            let header = header
                .strip_suffix(':')
                .with_context(|| format!("line {}: expected ':'", item.line))?;
            let parts: Vec<_> = header.split_whitespace().collect();
            let predicate = condition(&parts[1..], vars)
                .with_context(|| format!("line {}: invalid condition", item.line))?;
            out.push_str(&format!("{} ({predicate}) {{\n", parts[0]));
            *pos += 1;
            let next = instructions
                .get(*pos)
                .with_context(|| format!("line {}: empty block", item.line))?;
            ensure!(
                next.indent > indent,
                "line {}: expected an indented block",
                item.line
            );
            emit_block(instructions, pos, next.indent, depth + 1, vars, labels, out)?;
            out.push_str("}\n");
            if parts[0] == "if" {
                if let Some(other) = instructions.get(*pos) {
                    if other.indent == indent && other.words.as_slice() == ["else:"] {
                        *pos += 1;
                        let next = instructions
                            .get(*pos)
                            .with_context(|| format!("line {}: empty else block", other.line))?;
                        ensure!(
                            next.indent > indent,
                            "line {}: expected an indented else block",
                            other.line
                        );
                        out.push_str("else {\n");
                        emit_block(instructions, pos, next.indent, depth + 1, vars, labels, out)?;
                        out.push_str("}\n");
                    }
                }
            }
        } else {
            out.push_str(
                &emit_instruction(&words, vars, labels)
                    .with_context(|| format!("line {}: {}", item.line, item.words.join(" ")))?,
            );
            out.push('\n');
            *pos += 1;
        }
    }
    Ok(())
}

fn emit_instruction(
    w: &[&str],
    vars: &BTreeSet<String>,
    labels: &HashSet<String>,
) -> Result<String> {
    match w {
        ["let" | "set", name, "=", value] => {
            ensure!(vars.contains(*name), "unknown variable {name}");
            Ok(format!("vm_v_{name} = {};", operand(value, vars)?))
        }
        [op @ ("add" | "subtract" | "multiply" | "divide" | "modulo" | "bit-and" | "bit-or"
        | "bit-xor" | "shift-left" | "shift-right"), name, value] => {
            ensure!(vars.contains(*name), "unknown variable {name}");
            let rhs = operand(value, vars)?;
            let symbol = match *op {
                "add" => "+",
                "subtract" => "-",
                "multiply" => "*",
                "divide" => "/",
                "modulo" => "%",
                "bit-and" => "&",
                "bit-or" => "|",
                "bit-xor" => "^",
                "shift-left" => "<<",
                _ => ">>",
            };
            if *op == "divide" || *op == "modulo" {
                Ok(format!("{{ uint64_t vm_rhs = {rhs}; if (!vm_rhs) {{ fputs(\"VectorMetal: division by zero\\n\", stderr); return 1; }} vm_v_{name} {symbol}= vm_rhs; }}"))
            } else if *op == "shift-left" || *op == "shift-right" {
                Ok(format!("vm_v_{name} {symbol}= ({rhs} & UINT64_C(63));"))
            } else {
                Ok(format!("vm_v_{name} {symbol}= {rhs};"))
            }
        }
        ["bit-not", name] => {
            ensure!(vars.contains(*name), "unknown variable {name}");
            Ok(format!("vm_v_{name} = ~vm_v_{name};"))
        }
        [op @ ("increment" | "decrement" | "negate"), name] => {
            ensure!(vars.contains(*name), "unknown variable {name}");
            Ok(match *op {
                "increment" => format!("vm_v_{name} += UINT64_C(1);"),
                "decrement" => format!("vm_v_{name} -= UINT64_C(1);"),
                _ => format!("vm_v_{name} = UINT64_C(0) - vm_v_{name};"),
            })
        }
        ["print", value] => Ok(format!(
            "printf(\"%\" PRIu64 \"\\n\", {});",
            operand(value, vars)?
        )),
        ["exit", value] => Ok(format!(
            "return (int)({} & UINT64_C(255));",
            operand(value, vars)?
        )),
        ["label", name] => Ok(format!("vm_l_{name}: ;")),
        ["jump", name] => {
            ensure!(labels.contains(*name), "unknown label {name}");
            Ok(format!("goto vm_l_{name};"))
        }
        ["when", left, op, right, "jump", name] => {
            ensure!(labels.contains(*name), "unknown label {name}");
            Ok(format!(
                "if ({}) goto vm_l_{name};",
                condition(&[left, op, right], vars)?
            ))
        }
        _ => bail!("unknown or malformed instruction"),
    }
}

fn compile(source: &str) -> Result<String> {
    let mut section = "";
    let mut app_seen = false;
    let mut program_seen = false;
    let mut type_seen = false;
    let mut run_seen = false;
    let mut variables_seen = false;
    let mut instructions = Vec::new();
    let mut vars = BTreeSet::new();
    let mut initial = BTreeMap::new();
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let n = index + 1;
        if line.starts_with('@') {
            ensure!(
                !raw.starts_with(char::is_whitespace),
                "line {n}: section must not be indented"
            );
            section = match line {
                "@App" if !app_seen => {
                    app_seen = true;
                    "app"
                }
                "@Program" if !program_seen => {
                    program_seen = true;
                    "program"
                }
                "@Variables" if !variables_seen => {
                    variables_seen = true;
                    "variables"
                }
                _ => bail!("line {n}: unexpected or duplicate section {line}"),
            };
        } else if section == "app" {
            ensure!(
                !raw.starts_with(char::is_whitespace),
                "line {n}: unexpected indentation"
            );
            let (key, value) = line
                .split_once('=')
                .context(format!("line {n}: expected type = vectormetal"))?;
            ensure!(
                key.trim() == "type"
                    && value.trim().eq_ignore_ascii_case("vectormetal")
                    && !type_seen,
                "line {n}: expected a single type = vectormetal"
            );
            type_seen = true;
        } else if section == "variables" {
            ensure!(
                !raw.starts_with(char::is_whitespace),
                "line {n}: unexpected indentation"
            );
            let (name, value) = line
                .split_once('=')
                .with_context(|| format!("line {n}: expected NAME = unsigned integer"))?;
            let name = name.trim();
            let value = value.trim();
            ensure!(identifier(name), "line {n}: invalid variable name");
            ensure!(
                !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()),
                "line {n}: expected unsigned decimal integer"
            );
            let number: u64 = value
                .parse()
                .with_context(|| format!("line {n}: integer literal exceeds 64 bits"))?;
            ensure!(
                vars.insert(name.to_string()),
                "line {n}: duplicate variable {name}"
            );
            initial.insert(name.to_string(), number);
        } else if section == "program" && !raw.starts_with(char::is_whitespace) {
            ensure!(
                line == "run:" && !run_seen,
                "line {n}: expected a single run: block"
            );
            run_seen = true;
        } else if section == "program" && run_seen {
            let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
            if words.first().is_some_and(|s| s == "let") {
                ensure!(
                    words.len() == 4 && words[2] == "=" && identifier(&words[1]),
                    "line {n}: expected let NAME = VALUE"
                );
                ensure!(
                    vars.insert(words[1].clone()),
                    "line {n}: duplicate variable {}",
                    words[1]
                );
            }
            let indent = raw.chars().take_while(|c| c.is_whitespace()).count();
            instructions.push(Instruction {
                line: n,
                indent,
                words,
            });
        } else {
            bail!("line {n}: unexpected content");
        }
    }
    ensure!(
        app_seen && type_seen && program_seen && run_seen,
        "expected @App type = vectormetal and @Program run:"
    );
    ensure!(!instructions.is_empty(), "run: must contain instructions");
    let mut labels = HashSet::new();
    for Instruction {
        line: n, words: w, ..
    } in &instructions
    {
        if w.first().is_some_and(|s| s == "label") {
            ensure!(
                w.len() == 2 && identifier(&w[1]),
                "line {n}: expected label NAME"
            );
            ensure!(
                labels.insert(w[1].clone()),
                "line {n}: duplicate label {}",
                w[1]
            );
        }
    }
    let mut out = String::from(
        "#include <stdint.h>\n#include <inttypes.h>\n#include <stdio.h>\nint main(void) {\n",
    );
    for v in &vars {
        let value = initial.get(v).copied().unwrap_or(0);
        out.push_str(&format!("uint64_t vm_v_{v} = UINT64_C({value});\n"));
    }
    let structured = instructions.iter().any(|i| {
        matches!(
            i.words.first().map(String::as_str),
            Some("if" | "while" | "else:")
        )
    });
    if structured {
        let mut pos = 0;
        emit_block(
            &instructions,
            &mut pos,
            instructions[0].indent,
            0,
            &vars,
            &labels,
            &mut out,
        )?;
        ensure!(
            pos == instructions.len(),
            "line {}: unexpected indentation or else",
            instructions[pos].line
        );
    } else {
        for item in &instructions {
            let words: Vec<_> = item.words.iter().map(String::as_str).collect();
            out.push_str(
                &emit_instruction(&words, &vars, &labels)
                    .with_context(|| format!("line {}: {}", item.line, item.words.join(" ")))?,
            );
            out.push('\n');
        }
    }
    out.push_str("return 0;\n}\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_macos_mach_o_headers_and_load_commands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("binary");
        let mut bytes = vec![0u8; 56];
        bytes[0..4].copy_from_slice(&0xfeedfacf_u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&0x0100000c_u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&2_u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1_u32.to_le_bytes());
        bytes[20..24].copy_from_slice(&24_u32.to_le_bytes());
        bytes[32..36].copy_from_slice(&0x32_u32.to_le_bytes());
        bytes[36..40].copy_from_slice(&24_u32.to_le_bytes());
        bytes[40..44].copy_from_slice(&1_u32.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(validate_binary(&path, "macos", "arm64").is_ok());
        assert!(validate_binary(&path, "macos", "x86_64").is_err());
        assert!(validate_binary(&path, "linux", "arm64").is_err());
        bytes[40..44].copy_from_slice(&2_u32.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(validate_binary(&path, "macos", "arm64").is_err());
        fs::write(&path, &bytes[..40]).unwrap();
        assert!(validate_binary(&path, "macos", "arm64").is_err());
    }

    #[test]
    fn validates_linux_elf_headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("binary");
        let mut bytes = [0u8; 20];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4..7].copy_from_slice(&[2, 1, 1]);
        bytes[16..18].copy_from_slice(&3_u16.to_le_bytes());
        bytes[18..20].copy_from_slice(&62_u16.to_le_bytes());
        fs::write(&path, bytes).unwrap();
        assert!(validate_binary(&path, "linux", "x86_64").is_ok());
        assert!(validate_binary(&path, "linux", "arm64").is_err());
        assert!(validate_binary(&path, "macos", "x86_64").is_err());
        assert!(validate_binary(&path, "windows", "x86_64").is_err());
    }

    #[test]
    fn validates_windows_pe_headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("binary.exe");
        let mut bytes = vec![0u8; 0x80 + 26];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x8664_u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&240_u16.to_le_bytes());
        bytes[0x96..0x98].copy_from_slice(&0x0022_u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x020b_u16.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(validate_binary(&path, "windows", "x86_64").is_ok());
        assert!(validate_binary(&path, "windows", "arm64").is_err());
        assert!(validate_binary(&path, "linux", "x86_64").is_err());
        // Reject DLLs
        bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(validate_binary(&path, "windows", "x86_64").is_err());
        // Reject 32-bit PE32
        bytes[0x96..0x98].copy_from_slice(&0x0022_u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x010b_u16.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(validate_binary(&path, "windows", "x86_64").is_err());
    }

    #[test]
    fn validates_control_flow_and_rejects_bad_input() {
        let program = "@App\ntype = vectormetal\n@Program\nrun:\n  let x = 1\n  label again\n  add x 1\n  when x < 5 jump again\n  print x\n  exit 0\n";
        assert!(compile(program).unwrap().contains("goto vm_l_again"));
        assert!(compile(&program.replace("jump again", "jump missing")).is_err());
        assert!(compile(&program.replace("add x 1", "add x evil();")).is_err());
        assert!(compile(&program.replace("add x 1", "add x +1")).is_err());
        assert!(compile(&program.replace("add x 1", "add x 18446744073709551616")).is_err());
        assert!(compile(&program.replace("let x = 1", "let x = 1\n  let x = 2")).is_err());
    }

    #[test]
    fn validates_structured_blocks_and_declarations() {
        let valid = "@App\ntype = vectormetal\n@Variables\nx = 0\n@Program\nrun:\n  while x < 3:\n    if x == 1:\n      add x 1\n    else:\n      add x 2\n  print x\n";
        assert!(compile(valid).is_ok());
        for invalid in [
            valid.replace("x = 0", "x = -1"),
            valid.replace("x = 0", "x = 18446744073709551616"),
            valid.replace("x = 0", "x = 0\nx = 1"),
            valid.replace("x = 0", "x = 0\n@Variables\nx = 1"),
            valid.replace("x = 0", "x = 0\n@Unknown"),
            valid.replace("  while x < 3:", "  while x < 3"),
            valid.replace("    if x == 1:", "  if x == 1:"),
            valid.replace("      add x 1", "    add x 1"),
            valid.replace("  while x < 3:", "  else:"),
            valid.replace("    else:", "    else: unexpected"),
            valid.replace("    else:", "    else"),
            valid.replace("      add x 2", "      shift-left missing 1"),
            valid.replace("      add x 2", "      let x = 3"),
        ] {
            assert!(
                compile(&invalid).is_err(),
                "unexpectedly accepted:\n{invalid}"
            );
        }
        let legacy =
            "@App\ntype = vectormetal\n@Program\nrun:\n  let x = 1\n      add x 1\n  print x\n";
        assert!(
            compile(legacy).is_ok(),
            "legacy indentation must remain valid"
        );
        let mut nested = String::from("@App\ntype = vectormetal\n@Program\nrun:\n");
        for depth in 1..=64 {
            nested.push_str(&format!("{}if 1 == 1:\n", " ".repeat(depth)));
        }
        assert!(compile(&(nested.clone() + &format!("{}print 1\n", " ".repeat(65)))).is_ok());
        nested.push_str(&format!("{}if 1 == 1:\n", " ".repeat(65)));
        nested.push_str(&format!("{}print 1\n", " ".repeat(66)));
        assert!(compile(&nested).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn executes_structured_control_and_bitwise_boundaries() {
        let program = "@App
type = vectormetal
@Variables
x = 1
n = 0
@Program
run:
  while n < 3:
    if n == 1:
      bit-or x 8
    else:
      bit-xor x 2
    add n 1
  print x
  shift-left x 64
  print x
  shift-right x 65
  print x
  bit-not x
  print x
  bit-and x 15
  print x
  negate x
  increment x
  decrement x
  print x
  exit 0
";
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("test.c");
        let binary = dir.path().join("test");
        fs::write(&source, compile(program).unwrap()).unwrap();
        assert!(Process::new("cc")
            .args(["-std=c11", "-O2"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success());
        let result = Process::new(&binary).output().unwrap();
        assert!(result.status.success());
        assert_eq!(
            result.stdout,
            b"9\n9\n4\n18446744073709551611\n11\n18446744073709551605\n"
        );
    }

    #[test]
    #[cfg(unix)]
    fn structured_blocks_preserve_jump_and_variable_semantics() {
        let program = "@App
type = vectormetal
@Program
run:
  print initial
  print later
  jump inside
  if 0 == 1:
    let later = 8
    label inside
    add initial 1
  while 0 != 0:
    exit 9
  if initial == 8:
    print initial
  else:
    exit 3
  print later
  exit 0
@Variables
initial = 7
";
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("test.c");
        let binary = dir.path().join("test");
        fs::write(&source, compile(program).unwrap()).unwrap();
        assert!(Process::new("cc")
            .args(["-std=c11", "-O2"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success());
        let result = Process::new(&binary).output().unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"7\n0\n8\n0\n");
    }

    #[test]
    #[cfg(unix)]
    fn generated_c_executes_with_portable_integer_semantics() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("test.c");
        let binary = dir.path().join("test");
        let program = "@App
type = vectormetal
@Program
run:
  let x = 18446744073709551615
  add x 1
  print x
  subtract x 1
  print x
  set x = 2
  multiply x 10
  divide x 3
  modulo x 4
  label loop
  print x
  subtract x 1
  when x > 0 jump loop
  exit 258
";
        fs::write(&source, compile(program).unwrap()).unwrap();
        let status = Process::new("cc")
            .args(["-std=c11", "-O2"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .expect("a C compiler is required for this test");
        assert!(status.success());
        let result = Process::new(&binary).output().unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert_eq!(result.stdout, b"0\n18446744073709551615\n2\n1\n");

        fs::write(
            &source,
            compile("@App\ntype = vectormetal\n@Program\nrun:\n  let x = 1\n  divide x 0\n")
                .unwrap(),
        )
        .unwrap();
        assert!(Process::new("cc")
            .args(["-std=c11", "-O2"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success());
        let result = Process::new(&binary).output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(result.stderr, b"VectorMetal: division by zero\n");
    }
}
