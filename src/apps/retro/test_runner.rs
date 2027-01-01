//! Declarative integration test runner for Vectrune Retro (`.retro.test.rune`).
//!
//! Compiles target ROMs (or web previews), hosts them via `retro-web-emu` (EmulatorJS WASM),
//! and drives Playwright to verify visual rendering, button input, audio output, and screenshots.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::{
    gbdk_codegen, genesis_codegen, nes_codegen, parse_and_validate, pce_codegen, snes_codegen,
    tier1_codegen,
    tier3_codegen, toolchain, web_emu, web_preview,
};
use crate::rune_ast::{RuneDocument, Value};
use crate::rune_parser::load_rune_test_document_from_path;
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct RetroTestStep {
    pub name: String,
    /// Switch the console off and on first, keeping only what the cartridge battery holds.
    pub power_cycle: bool,
    pub wait_frames: u32,
    pub press: Vec<String>,
    pub hold: Option<(String, u32)>,
    pub expect_screen: Option<String>,
    pub expect_min_colors: Option<u32>,
    pub expect_screen_changed: bool,
    pub min_diff: Option<f64>,
    pub max_diff: Option<f64>,
    /// Percent rectangle `[left, top, right, bottom]` of the screen that diffs are limited to.
    pub region: Option<[f64; 4]>,
    pub expect_audio: Option<String>,
    pub expect_min_fps: Option<u32>,
    pub screenshot: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetroTestSuite {
    pub name: String,
    pub game_path: PathBuf,
    pub targets: Vec<String>,
    pub timeout_secs: u64,
    pub steps: Vec<RetroTestStep>,
}

#[derive(Debug, Clone, Serialize)]
struct TargetPlan {
    target: String,
    kind: String, // "rom" or "web"
    html_file: String,
    rom_size_bytes: u64,
}

/// A requested target that never reached an emulator, so the report cannot mistake it for a pass.
#[derive(Debug, Clone, Serialize)]
struct UnbuiltTarget {
    target: String,
    status: String, // "skipped" or "build_failed"
    reason: String,
}

#[derive(Debug, Clone, Serialize)]
struct RunnerManifest {
    suite_name: String,
    timeout_secs: u64,
    artifacts_dir: String,
    strict: bool,
    targets: Vec<TargetPlan>,
    unbuilt: Vec<UnbuiltTarget>,
    steps: Vec<RetroTestStep>,
}

fn val_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) if n.is_finite() && *n >= 0.0 => Some(*n),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn val_str(v: &Value) -> Option<String> {
    v.as_str()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
}

fn val_u32(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) if n.is_finite() && *n >= 0.0 => Some(n.round() as u32),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn val_bool(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn val_str_list(v: &Value) -> Vec<String> {
    match v.to_json() {
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                serde_json::Value::String(s) => Some(s.trim().trim_matches('"').to_string()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect(),
        serde_json::Value::String(s) => s
            .trim()
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(|p| p.trim().trim_matches('"').to_string())
            .filter(|p| !p.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Parse a `.retro.test.rune` document into a `RetroTestSuite`.
pub fn parse_retro_test_suite(doc: &RuneDocument, test_file: &Path) -> Result<RetroTestSuite> {
    let base_dir = test_file.parent().unwrap_or_else(|| Path::new("."));
    let suite_sec = doc
        .sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("RetroTest"))
        .context("Missing `@RetroTest/<name>` section in retro test file")?;

    let name = suite_sec
        .path
        .get(1)
        .cloned()
        .unwrap_or_else(|| "retro_suite".to_string());
    let game_rel = suite_sec
        .kv
        .get("game")
        .and_then(val_str)
        .context("`@RetroTest` is missing `game = \"<path.rune>\"`")?;
    let game_path = base_dir.join(&game_rel);

    let targets = suite_sec
        .kv
        .get("targets")
        .map(val_str_list)
        .unwrap_or_else(|| vec!["installed".to_string()]);
    let timeout_secs = suite_sec
        .kv
        .get("timeout")
        .and_then(val_u32)
        .map(u64::from)
        .unwrap_or(45);

    let mut steps = Vec::new();
    for sec in &doc.sections {
        if sec.path.first().map(String::as_str) != Some("Step") {
            continue;
        }
        let step_name = sec
            .path
            .get(1)
            .cloned()
            .unwrap_or_else(|| format!("step_{}", steps.len() + 1));
        let power_cycle = sec.kv.get("power_cycle").map(val_bool).unwrap_or(false);
        let wait_frames = sec.kv.get("wait_frames").and_then(val_u32).unwrap_or(0);
        let press = sec.kv.get("press").map(val_str_list).unwrap_or_default();
        let hold = sec.kv.get("hold").and_then(val_str).and_then(|raw| {
            let (btn, dur) = raw.split_once(':')?;
            let frames = dur.trim().parse::<u32>().ok()?;
            Some((btn.trim().to_ascii_lowercase(), frames))
        });
        let expect_screen = sec
            .kv
            .get("expect_screen")
            .and_then(val_str)
            .map(|s| s.to_ascii_lowercase());
        let expect_min_colors = sec
            .kv
            .get("expect_min_colors")
            .or_else(|| sec.kv.get("expect_colors"))
            .and_then(val_u32);
        let expect_screen_changed = sec
            .kv
            .get("expect_screen_changed")
            .map(val_bool)
            .unwrap_or(false);
        let min_diff = sec.kv.get("min_diff").and_then(val_f64);
        let max_diff = sec.kv.get("max_diff").and_then(val_f64);
        let region = match sec.kv.get("region") {
            None => None,
            Some(v) => {
                let nums: Vec<f64> = val_str_list(v).iter().filter_map(|s| s.parse().ok()).collect();
                let [l, t, r, b] = nums[..] else {
                    bail!("@Step/{step_name}: region must be [left, top, right, bottom] in percent");
                };
                ensure!(
                    0.0 <= l && l < r && r <= 100.0 && 0.0 <= t && t < b && b <= 100.0,
                    "@Step/{step_name}: region must satisfy 0 <= left < right <= 100 and 0 <= top < bottom <= 100"
                );
                Some([l, t, r, b])
            }
        };
        let expect_audio = sec
            .kv
            .get("expect_audio")
            .and_then(val_str)
            .map(|s| s.to_ascii_lowercase());
        let expect_min_fps = sec
            .kv
            .get("expect_min_fps")
            .or_else(|| sec.kv.get("expect_fps"))
            .and_then(val_u32);
        let screenshot = sec.kv.get("screenshot").and_then(val_str);

        steps.push(RetroTestStep {
            name: step_name,
            power_cycle,
            wait_frames,
            press,
            hold,
            expect_screen,
            expect_min_colors,
            expect_screen_changed,
            min_diff,
            max_diff,
            region,
            expect_audio,
            expect_min_fps,
            screenshot,
        });
    }
    ensure!(
        !steps.is_empty(),
        "`{}` has no `@Step/<name>` sections",
        test_file.display()
    );

    Ok(RetroTestSuite {
        name,
        game_path,
        targets,
        timeout_secs,
        steps,
    })
}

fn compile_rom_for_chipset(
    doc: &RuneDocument,
    chipset: Chipset,
    tc: &toolchain::DetectedToolchain,
    out_rom: &Path,
) -> Result<()> {
    match chipset {
        Chipset::Nes => {
            let ir = crate::apps::retro::nes_assets::compile_nes_game(doc)?;
            nes_codegen::build_nes_rom(&ir, tc, out_rom, None)
        }
        Chipset::Gb | Chipset::Gbc | Chipset::Sms | Chipset::Gg => {
            gbdk_codegen::build_gbdk_rom(doc, chipset, tc, out_rom, None)
        }
        Chipset::Snes => snes_codegen::build_snes_rom(doc, tc, out_rom, None),
        Chipset::Genesis => genesis_codegen::build_genesis_rom(doc, tc, out_rom, None),
        Chipset::Pce => pce_codegen::build_pce_rom(doc, tc, out_rom, None),
        Chipset::Atari2600
        | Chipset::C64
        | Chipset::ZxSpectrum
        | Chipset::Atari7800
        | Chipset::Atari800 => {
            tier1_codegen::build_tier1_rom(doc, chipset, tc, out_rom, None)
        }
        Chipset::Gba | Chipset::Neogeo | Chipset::Amiga => {
            tier3_codegen::build_tier3_rom(doc, chipset, tc, out_rom, None)
        }
    }
}

fn find_runner_script(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        ensure!(p.is_file(), "Runner script not found: {}", p.display());
        return Ok(p.to_path_buf());
    }
    let cwd_rel = PathBuf::from("tools").join("retro_test_runner.py");
    if cwd_rel.is_file() {
        return Ok(cwd_rel);
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().skip(1).take(4) {
            let cand = ancestor.join("tools").join("retro_test_runner.py");
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    bail!(
        "Could not locate `tools/retro_test_runner.py`. Run from the Vectrune repo root or pass `--runner <path>`."
    )
}

fn spawn_python_command() -> Command {
    if let Ok(explicit) = std::env::var("VECTRUNE_PYTHON") {
        return Command::new(explicit);
    }
    if cfg!(windows) {
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let dir_lower = dir.to_string_lossy().to_ascii_lowercase();
                if dir_lower.contains("windowsapps") {
                    continue;
                }
                for cand in ["python.exe", "python3.exe", "python.bat", "python3.bat"] {
                    let full = dir.join(cand);
                    if full.is_file() {
                        if cand.ends_with(".bat") {
                            let mut cmd = Command::new("cmd");
                            cmd.arg("/C").arg(full);
                            return cmd;
                        }
                        return Command::new(full);
                    }
                }
            }
        }
        Command::new("python")
    } else {
        Command::new("python3")
    }
}

pub struct RunRetroTestOptions {
    pub target_filter: Option<Vec<String>>,
    pub use_cdn: bool,
    pub strict: bool,
    pub artifacts_dir: Option<PathBuf>,
    pub runner_script: Option<PathBuf>,
}

/// Compile targets and execute a `.retro.test.rune` integration test via Playwright.
pub fn run_retro_test(test_file: &Path, opts: &RunRetroTestOptions) -> Result<()> {
    let test_doc = load_rune_test_document_from_path(test_file)
        .map_err(|e| anyhow::anyhow!("Failed to parse {}: {e}", test_file.display()))?;
    let suite = parse_retro_test_suite(&test_doc, test_file)?;
    ensure!(
        suite.game_path.is_file(),
        "Game file referenced by `{}` not found: {}",
        test_file.display(),
        suite.game_path.display()
    );

    let game_doc = crate::rune_parser::load_rune_document_from_path(&suite.game_path)
        .map_err(|e| anyhow::anyhow!("Failed to parse {}: {e}", suite.game_path.display()))?;
    let project = parse_and_validate(&game_doc)?;

    let raw_targets: Vec<String> = if let Some(ref filter) = opts.target_filter {
        filter.clone()
    } else if suite.targets.iter().any(|t| t.eq_ignore_ascii_case("installed")) {
        let mut list: Vec<String> = project
            .supported
            .iter()
            .filter(|&&c| toolchain::detect(c).is_some())
            .map(|c| c.id().to_string())
            .collect();
        list.push("web".to_string());
        list
    } else {
        suite.targets.clone()
    };

    let artifacts_dir = opts.artifacts_dir.clone().unwrap_or_else(|| {
        PathBuf::from("target")
            .join("retro-tests")
            .join(&suite.name)
    });
    fs::create_dir_all(&artifacts_dir)
        .with_context(|| format!("creating {}", artifacts_dir.display()))?;

    let tmp_dir = tempfile::tempdir().context("creating temporary retro test staging dir")?;
    let local_emu_dir = if !opts.use_cdn {
        web_emu::local_data_dir()
    } else {
        None
    };
    let (data_path, is_local_cores) = if let Some(ref d) = local_emu_dir {
        // Expose local EmulatorJS data via `/emu-data/` in the runner's HTTP server
        let _ = d;
        ("/emu-data/".to_string(), true)
    } else {
        (web_emu::EMULATORJS_CDN_DATA.to_string(), false)
    };

    println!(
        "Vectrune Retro Test Suite: {} ({})",
        suite.name,
        suite.game_path.display()
    );
    println!(
        "  WASM cores : {}",
        if is_local_cores {
            "local (~/.vectrune/web-emus)"
        } else {
            "cdn.emulatorjs.org"
        }
    );
    println!("  Artifacts  : {}\n", artifacts_dir.display());

    let mut target_plans = Vec::new();
    let mut unbuilt: Vec<UnbuiltTarget> = Vec::new();

    for t in &raw_targets {
        let t_lower = t.trim().to_ascii_lowercase();
        if t_lower == "web" {
            let html = web_preview::compile_retro_web_html(&game_doc, None)?;
            let html_name = "web_preview.html".to_string();
            fs::write(tmp_dir.path().join(&html_name), html.as_bytes())?;
            target_plans.push(TargetPlan {
                target: "web".to_string(),
                kind: "web".to_string(),
                html_file: html_name,
                rom_size_bytes: html.len() as u64,
            });
            println!("  [build] web        -> ready ({} KB HTML)", html.len() / 1024);
            continue;
        }

        let chipset = Chipset::parse(&t_lower)
            .with_context(|| format!("Unknown target '{t}' in {}", test_file.display()))?;
        if !project.supported.contains(&chipset) {
            bail!(
                "Target '{}' is not listed in `@App supported` of {}",
                chipset.id(),
                suite.game_path.display()
            );
        }
        let Some(tc) = toolchain::detect(chipset) else {
            if opts.strict {
                bail!(
                    "Toolchain missing for target '{}' (--strict enabled). Run `vectrune retro toolchain install {}`.",
                    chipset.id(),
                    chipset.id()
                );
            }
            println!(
                "  [skip]  {:10} -> toolchain not installed (`vectrune retro toolchain install {}`)",
                chipset.id(),
                chipset.id()
            );
            unbuilt.push(UnbuiltTarget {
                target: chipset.id().to_string(),
                status: "skipped".to_string(),
                reason: "toolchain not installed".to_string(),
            });
            continue;
        };

        let rom_name = format!("{}.{}", suite.name, chipset.default_rom_extension());
        let rom_path = tmp_dir.path().join(&rom_name);
        if let Err(err) = compile_rom_for_chipset(&game_doc, chipset, &tc, &rom_path) {
            let msg = format!("{err:#}");
            let first = msg.lines().next().unwrap_or("build failed").to_string();
            println!("  [FAIL]  {:10} -> build error: {first}", chipset.id());
            unbuilt.push(UnbuiltTarget {
                target: chipset.id().to_string(),
                status: "build_failed".to_string(),
                reason: first,
            });
            continue;
        }
        let rom_bytes = fs::read(&rom_path)
            .with_context(|| format!("reading compiled ROM {}", rom_path.display()))?;
        let html = web_emu::render_web_emu_html(
            &project.name,
            chipset,
            &format!("/{rom_name}"),
            None,
            &data_path,
            is_local_cores,
        );
        let html_name = format!("emu_{}.html", chipset.id());
        fs::write(tmp_dir.path().join(&html_name), html.as_bytes())?;
        println!(
            "  [build] {:10} -> {} ({} KB)",
            chipset.id(),
            rom_name,
            rom_bytes.len() / 1024
        );
        target_plans.push(TargetPlan {
            target: chipset.id().to_string(),
            kind: "rom".to_string(),
            html_file: html_name,
            rom_size_bytes: rom_bytes.len() as u64,
        });
    }

    let build_failures = unbuilt.iter().filter(|u| u.status == "build_failed").count();
    ensure!(
        !target_plans.is_empty(),
        "No runnable targets found ({}). Install a toolchain or include `web`.",
        unbuilt
            .iter()
            .map(|u| format!("{}: {}", u.target, u.reason))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let manifest = RunnerManifest {
        suite_name: suite.name.clone(),
        timeout_secs: suite.timeout_secs,
        artifacts_dir: fs::canonicalize(&artifacts_dir)
            .unwrap_or_else(|_| artifacts_dir.clone())
            .to_string_lossy()
            .into_owned(),
        strict: opts.strict,
        targets: target_plans,
        unbuilt,
        steps: suite.steps.clone(),
    };
    let manifest_path = tmp_dir.path().join("manifest.json");
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;

    let runner = find_runner_script(opts.runner_script.as_deref())?;
    let mut cmd = spawn_python_command();
    cmd.arg(&runner)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--serve-dir")
        .arg(tmp_dir.path());
    if let Some(ref emu_dir) = local_emu_dir {
        cmd.arg("--emu-data-dir").arg(emu_dir);
    }

    println!();
    let status = cmd
        .status()
        .with_context(|| format!("launching Playwright retro test runner ({})", runner.display()))?;
    println!();
    if !status.success() {
        bail!("Retro integration tests failed (exit status {:?})", status.code());
    }
    if build_failures > 0 {
        bail!("{build_failures} target(s) failed to build");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    #[test]
    fn parses_retro_test_rune_suite_and_steps() {
        let src = r#"#!RUNE
@RetroTest/smoke
game = "yak_boy.rune"
targets = [gb, sms, web]
timeout = 40

@Step/title
wait_frames = 90
expect_screen = non_blank
expect_colors = 3
expect_audio = active
screenshot = "title.png"

@Step/idle
wait_frames = 30
max_diff = 0.0001
region = [0, 25, 27, 100]

@Step/move
press = [a]
hold = right:20
expect_screen_changed = true
"#;
        let doc = parse_rune(src).unwrap();
        let suite = parse_retro_test_suite(&doc, Path::new("examples/games/retro/yak_boy/yak_boy.retro.test.rune")).unwrap();
        assert_eq!(suite.name, "smoke");
        assert_eq!(suite.targets, vec!["gb", "sms", "web"]);
        assert_eq!(suite.timeout_secs, 40);
        assert_eq!(suite.steps.len(), 3);
        assert_eq!(suite.steps[0].wait_frames, 90);
        assert_eq!(suite.steps[0].expect_min_colors, Some(3));
        assert_eq!(suite.steps[0].expect_audio.as_deref(), Some("active"));
        assert_eq!(suite.steps[1].max_diff, Some(0.0001));
        assert_eq!(suite.steps[1].region, Some([0.0, 25.0, 27.0, 100.0]));
        assert_eq!(suite.steps[2].hold, Some(("right".to_string(), 20)));
        assert!(suite.steps[2].expect_screen_changed);
        assert_eq!(suite.steps[2].max_diff, None);
    }
}
