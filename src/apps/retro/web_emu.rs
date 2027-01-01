//! Phase 2 Web Preview (`retro-web-emu`):
//! Runs real compiled console ROMs (`.nes`, `.gb`, `.gbc`, `.bin`, `.sfc`, `.gba`, ...)
//! in a browser via WebAssembly (WASM) libretro cores (EmulatorJS).
//!
//! Supports two modes:
//! 1. Local cached WASM bundle (`~/.vectrune/web-emus/emulatorjs/`, installed via
//!    `vectrune retro emulators install-web` with GitHub inspection, SHA-256, and Yes/No gates)
//!    served over Vectrune's built-in Axum HTTP server with COOP/COEP headers.
//! 2. Opt-in `--cdn` mode (loads EmulatorJS data from `https://cdn.emulatorjs.org/stable/data/`)
//!    for zero-setup single-file HTML export with the ROM base64-embedded.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::toolchain::{compute_sha256_hex, vectrune_toolchains_dir};
use anyhow::{bail, ensure, Context, Result};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const EMULATORJS_REPO_URL: &str = "https://github.com/EmulatorJS/EmulatorJS";
pub const EMULATORJS_RELEASES_API: &str =
    "https://api.github.com/repos/EmulatorJS/EmulatorJS/releases/latest";
pub const EMULATORJS_CDN_DATA: &str = "https://cdn.emulatorjs.org/stable/data/";

pub fn web_emu_dir() -> PathBuf {
    vectrune_toolchains_dir()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("web-emus")
        .join("emulatorjs")
}

/// Find the `data/` directory containing `loader.js` inside `~/.vectrune/web-emus/emulatorjs/`.
pub fn local_data_dir() -> Option<PathBuf> {
    let root = web_emu_dir();
    let direct = root.join("data");
    if direct.join("loader.js").is_file() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("data");
            if candidate.join("loader.js").is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Map every Vectrune Retro chipset to its EmulatorJS / libretro WASM core name.
pub fn emulatorjs_core(chipset: Chipset) -> &'static str {
    match chipset {
        Chipset::Nes => "nes",
        Chipset::Genesis => "segaMD",
        Chipset::Snes => "snes",
        Chipset::Atari2600 => "atari2600",
        Chipset::C64 => "vice_x64sc",
        Chipset::ZxSpectrum => "zxspectrum",
        Chipset::Pce => "pce",
        Chipset::Atari7800 => "atari7800",
        Chipset::Atari800 => "atari800",
        Chipset::Gb | Chipset::Gbc => "gb",
        Chipset::Sms => "segaMS",
        Chipset::Gg => "segaGG",
        Chipset::Gba => "gba",
        Chipset::Neogeo => "fbneo",
        Chipset::Amiga => "puae",
    }
}

const CONTROLS_JS: &str = include_str!("../../../runtime/retro/web_emu/controls.js");
const SAVES_JS: &str = include_str!("../../../runtime/retro/web_emu/saves.js");
const CONTROLS_CSS: &str = include_str!("../../../runtime/retro/web_emu/controls.css");

/// The buttons a console's pad has, for the page's control settings: label, libretro
/// joypad ids, default keys and default gamepad buttons. The main action button (jump, confirm)
/// always gets Space and the gamepad's south button.
fn controls_json(chipset: Chipset) -> String {
    const B: u8 = 0;
    const Y: u8 = 1;
    const SELECT: u8 = 2;
    const START: u8 = 3;
    const A: u8 = 8;
    const X: u8 = 9;
    const L: u8 = 10;
    const R: u8 = 11;
    /// Default keys and default gamepad button (standard layout: 0-3 are the south, east, west
    /// and north face buttons, 4/5 the shoulders, 8 select, 9 start).
    type Inputs = (&'static [&'static str], &'static [&'static str]);
    type Button = (&'static str, u8, Inputs);
    const MAIN: Inputs = (&["Space", "KeyZ"], &["Button0"]);
    const SECOND: Inputs = (&["KeyX"], &["Button1"]);
    const THIRD: Inputs = (&["KeyC"], &["Button2"]);
    const FOURTH: Inputs = (&["KeyV"], &["Button3"]);
    const LEFT: Inputs = (&["KeyQ"], &["Button4"]);
    const RIGHT: Inputs = (&["KeyE"], &["Button5"]);
    const ENTER: Inputs = (&["Enter", "KeyM"], &["Button9"]);
    const PAUSE: Inputs = (&["KeyP", "Tab"], &["Button8"]);
    // Machines with one button, so it answers to both of the usual action keys.
    const ONLY: Inputs = (&["Space", "KeyX"], &["Button0", "Button1"]);
    let buttons: &[Button] = match chipset {
        Chipset::Atari2600 => &[
            ("FIRE BUTTON", B, ONLY),
            ("RESET SWITCH", START, ENTER),
            ("SELECT SWITCH", SELECT, PAUSE),
        ],
        Chipset::C64 | Chipset::ZxSpectrum | Chipset::Atari800 => {
            &[("FIRE BUTTON", B, ONLY), ("START", START, ENTER), ("SELECT", SELECT, PAUSE)]
        }
        Chipset::Amiga => &[("FIRE BUTTON", B, MAIN), ("SECOND BUTTON", A, SECOND), ("START", START, ENTER)],
        Chipset::Atari7800 => {
            &[("BUTTON 1", B, MAIN), ("BUTTON 2", A, SECOND), ("PAUSE", START, ENTER), ("SELECT", SELECT, PAUSE)]
        }
        Chipset::Nes | Chipset::Gb | Chipset::Gbc => {
            &[("A BUTTON", A, MAIN), ("B BUTTON", B, SECOND), ("START", START, ENTER), ("SELECT", SELECT, PAUSE)]
        }
        Chipset::Pce => {
            &[("I BUTTON", A, MAIN), ("II BUTTON", B, SECOND), ("RUN", START, ENTER), ("SELECT", SELECT, PAUSE)]
        }
        Chipset::Sms => &[("BUTTON 1", B, MAIN), ("BUTTON 2", A, SECOND), ("PAUSE", START, ENTER)],
        Chipset::Gg => &[("BUTTON 2", A, MAIN), ("BUTTON 1", B, SECOND), ("START", START, ENTER)],
        Chipset::Genesis => {
            &[("C BUTTON", A, MAIN), ("B BUTTON", B, SECOND), ("A BUTTON", Y, THIRD), ("START", START, ENTER)]
        }
        Chipset::Gba => &[
            ("A BUTTON", A, MAIN),
            ("B BUTTON", B, SECOND),
            ("L BUTTON", L, LEFT),
            ("R BUTTON", R, RIGHT),
            ("START", START, ENTER),
            ("SELECT", SELECT, PAUSE),
        ],
        Chipset::Snes => &[
            ("A BUTTON", A, MAIN),
            ("B BUTTON", B, SECOND),
            ("X BUTTON", X, THIRD),
            ("Y BUTTON", Y, FOURTH),
            ("L BUTTON", L, LEFT),
            ("R BUTTON", R, RIGHT),
            ("START", START, ENTER),
            ("SELECT", SELECT, PAUSE),
        ],
        Chipset::Neogeo => &[
            ("A BUTTON", B, MAIN),
            ("B BUTTON", A, SECOND),
            ("C BUTTON", Y, THIRD),
            ("D BUTTON", X, FOURTH),
            ("START", START, ENTER),
            ("INSERT COIN", SELECT, PAUSE),
        ],
    };
    let dpad: [Button; 4] = [
        ("MOVE UP", 4, (&["ArrowUp", "KeyW"], &["DpadUp", "Axis1-"])),
        ("MOVE DOWN", 5, (&["ArrowDown", "KeyS"], &["DpadDown", "Axis1+"])),
        ("MOVE LEFT", 6, (&["ArrowLeft", "KeyA"], &["DpadLeft", "Axis0-"])),
        ("MOVE RIGHT", 7, (&["ArrowRight", "KeyD"], &["DpadRight", "Axis0+"])),
    ];
    let actions: Vec<_> = dpad
        .iter()
        .chain(buttons)
        .map(|(label, pad, (keys, buttons))| {
            serde_json::json!({ "id": format!("pad{pad}"), "label": label, "pad": [pad], "keys": keys, "buttons": buttons })
        })
        .collect();
    serde_json::json!({ "chipset": chipset.id(), "actions": actions }).to_string()
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Generate a `retro-web-emu` HTML5 page that boots a real ROM in WebAssembly.
/// - When `embedded_rom` is `Some(bytes)`, the ROM is base64-embedded as a Blob URL (self-contained).
/// - When `embedded_rom` is `None`, it loads `rom_url` (e.g. `/rom.nes`) from the local server.
pub fn render_web_emu_html(
    title: &str,
    chipset: Chipset,
    rom_url: &str,
    embedded_rom: Option<&[u8]>,
    data_path: &str,
    is_local_cores: bool,
) -> String {
    let core = emulatorjs_core(chipset);
    let save_name: String =
        title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let safe_title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let source_badge = if is_local_cores {
        "WASM cores: local (~/.vectrune/web-emus)"
    } else {
        "WASM cores: cdn.emulatorjs.org (--cdn)"
    };

    let rom_setup_js = if let Some(bytes) = embedded_rom {
        let b64 = base64_encode(bytes);
        format!(
            r#"const romB64 = "{b64}";
const bin = atob(romB64);
const buf = new Uint8Array(bin.length);
for (let i = 0; i < bin.length; i++) buf[i] = bin.charCodeAt(i);
window.EJS_gameUrl = URL.createObjectURL(new Blob([buf], {{ type: "application/octet-stream" }}));"#
        )
    } else {
        format!(r#"window.EJS_gameUrl = "{rom_url}";"#)
    };

    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{safe_title} — Vectrune Retro Web Emulator ({chipset_id})</title>
<style>
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; min-height: 100vh; background: #0b0e17; color: #edf2ff; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; display: flex; flex-direction: column; align-items: center; padding: 16px; gap: 12px; }}
  header {{ width: 100%; max-width: 820px; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }}
  .title {{ font-size: 17px; font-weight: 700; color: #73eff7; }}
  .badge {{ font-size: 11px; padding: 3px 9px; border-radius: 999px; background: #1a243b; color: #b7d2ff; border: 1px solid #2b3b5c; }}
  #emu-wrap {{ width: min(94vw, 820px); height: min(72vh, 615px); border: 2px solid #2b3b5c; border-radius: 12px; overflow: hidden; background: #000; box-shadow: 0 18px 50px rgba(0,0,0,0.6); }}
  #game {{ width: 100%; height: 100%; }}
  footer {{ font-size: 12px; color: #8ea0c4; text-align: center; }}
{controls_css}</style>
</head>
<body>
<header>
  <div>
    <span class="title">{safe_title}</span>
    <span class="badge">retro-web-emu ({chipset_upper})</span>
  </div>
  <div class="head-right">
    <span class="badge">{source_badge}</span>
    <button type="button" class="era-btn" id="btn-settings">⚙ CONTROLS</button>
  </div>
</header>
<div id="emu-wrap"><div id="game"></div></div>
<div id="kb-list" aria-label="Key bindings"></div>
<footer>Running compiled binary ROM on libretro WASM core <b>{core}</b> ({chipset_name}).</footer>
<div class="settings-backdrop" id="settings-modal" aria-hidden="true">
  <div class="settings-dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title">
    <div class="settings-head">
      <span id="settings-title">⚙ CONTROLS</span>
      <button type="button" class="era-btn" id="btn-settings-close">✕ CLOSE</button>
    </div>
    <p class="settings-hint">Click a box, then press the key or gamepad button you want. Esc cancels.</p>
    <p class="settings-hint" id="pad-status"></p>
    <div class="settings-row"><span></span><b>KEYBOARD</b><b>GAMEPAD</b></div>
    <div id="settings-rows"></div>
    <div class="settings-foot"><button type="button" class="era-btn" id="btn-reset-binds">↺ RESET DEFAULTS</button></div>
  </div>
</div>
<script>
{gamepad_js}</script>
<script>
const EMU_CONTROLS = {controls_json};
{controls_js}</script>
<script>
{saves_js}</script>
<script>
  window.EJS_player = "#game";
  window.EJS_core = "{core}";
  window.EJS_gameName = "{save_name}.{rom_ext}"; // also names the save file
  window.EJS_pathtodata = "{data_path}";
  window.EJS_color = "#73eff7";
  // Wait for a click on "Start Game": Safari blocks sound until then, and the emulator
  // freezes on a black screen while it waits for the sound to play.
  window.EJS_startOnLoaded = false;
  {rom_setup_js}
</script>
<script src="{data_path}loader.js"></script>
</body>
</html>
"##,
        safe_title = safe_title,
        save_name = save_name,
        chipset_id = chipset.id(),
        chipset_upper = chipset.id().to_ascii_uppercase(),
        chipset_name = chipset.display_name(),
        source_badge = source_badge,
        core = core,
        rom_ext = chipset.default_rom_extension(),
        data_path = data_path,
        rom_setup_js = rom_setup_js,
        controls_css = CONTROLS_CSS,
        gamepad_js = crate::util::runtime_assets::rune_retro_gamepad(),
        controls_js = CONTROLS_JS,
        saves_js = SAVES_JS,
        controls_json = controls_json(chipset),
    )
}

fn prompt_yes_no(prompt: &str) -> Result<bool> {
    print!("{prompt} [y/N]: ");
    io::stdout().flush().context("flushing stdout")?;
    let mut input = String::new();
    let bytes = io::stdin().read_line(&mut input)?;
    if bytes == 0 {
        return Ok(false);
    }
    let ans = input.trim().to_ascii_lowercase();
    Ok(ans == "y" || ans == "yes")
}

/// Download and cache the official EmulatorJS WebAssembly bundle into
/// `~/.vectrune/web-emus/emulatorjs/` with GitHub inspection, SHA-256 display,
/// path-traversal checks, and Yes/No confirmation gates.
pub fn install_web_emu(version: Option<&str>, assume_yes: bool) -> Result<()> {
    let dest = web_emu_dir();
    let release_page = match version {
        Some(tag) => format!("{EMULATORJS_REPO_URL}/releases/tag/{tag}"),
        None => format!("{EMULATORJS_REPO_URL}/releases/latest"),
    };
    let archive_url = match version {
        Some(tag) => format!("{EMULATORJS_REPO_URL}/archive/refs/tags/{tag}.tar.gz"),
        None => format!("{EMULATORJS_REPO_URL}/archive/refs/heads/main.tar.gz"),
    };

    println!("Vectrune Retro Web Emulator Installer — EmulatorJS (WASM libretro cores)");
    println!("========================================================================");
    println!("Upstream Git repo : {EMULATORJS_REPO_URL}");
    println!("Inspect release   : {release_page}");
    println!("Archive URL       : {archive_url}");
    println!("Install directory : {}\n", dest.display());
    println!("What this command will do:");
    println!("  1. Download the EmulatorJS WASM loader & data bundle via `curl`.");
    println!("  2. Compute and display its SHA-256 checksum.");
    println!("  3. Verify archive entries against path traversal.");
    println!("  4. Extract into `{}` for offline `vectrune retro run <rom> --web`.\n", dest.display());
    println!("Tip: Click the repository or release link above to inspect the source first.\n");

    if !assume_yes {
        if !prompt_yes_no("Proceed with downloading EmulatorJS WASM bundle from GitHub?")? {
            println!("Cancelled. Nothing was downloaded or installed.");
            return Ok(());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let tmp_dir = tempfile::tempdir().context("creating temporary download directory")?;
        let archive_path = tmp_dir.path().join("emulatorjs.tar.gz");
        let status = Command::new("curl")
            .args(["-fSL", "--progress-bar", &archive_url, "-o"])
            .arg(&archive_path)
            .status()
            .context("downloading EmulatorJS with curl")?;
        if !status.success() {
            bail!(
                "Failed to download {archive_url}.\nInspect releases at: {release_page}"
            );
        }

        let sha = compute_sha256_hex(&archive_path)?;
        println!("\nDownloaded archive SHA-256:\n  {sha}");
        if !assume_yes {
            if !prompt_yes_no(&format!("Extract archive into {}?", dest.display()))? {
                println!("Cancelled before extraction. Temporary download discarded.");
                return Ok(());
            }
        }

        let list_out = Command::new("tar")
            .args(["-tzf"])
            .arg(&archive_path)
            .output()
            .context("inspecting EmulatorJS archive entries")?;
        if !list_out.status.success() {
            bail!("Failed to inspect {}", archive_path.display());
        }
        for raw_line in String::from_utf8_lossy(&list_out.stdout).lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            let p = Path::new(line);
            ensure!(!p.is_absolute(), "Unsafe absolute archive entry '{line}'");
            for c in p.components() {
                if matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
                    bail!("Unsafe path traversal archive entry '{line}'");
                }
            }
        }

        fs::create_dir_all(&dest)?;
        let extract = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive_path)
            .arg("-C")
            .arg(&dest)
            .status()
            .context("extracting EmulatorJS archive")?;
        if !extract.success() {
            bail!("Failed to extract EmulatorJS into {}", dest.display());
        }

        if let Some(data) = local_data_dir() {
            println!("Installed EmulatorJS WASM bundle at {}", data.display());
        } else {
            println!(
                "Extracted into {}. Verify `data/loader.js` exists inside it.",
                dest.display()
            );
        }
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    {
        bail!("Web emulator installation is not supported on wasm32 targets")
    }
}

/// Serve a compiled ROM in a local Axum HTTP server using WebAssembly (EmulatorJS),
/// sending COOP/COEP headers so WASM threads / SharedArrayBuffer work smoothly.
#[cfg(not(target_arch = "wasm32"))]
pub fn serve_web_emu(
    rom_path: &Path,
    chipset: Chipset,
    port: u16,
    use_cdn: bool,
) -> Result<()> {
    ensure!(rom_path.is_file(), "ROM file not found: {}", rom_path.display());
    let rom_bytes = fs::read(rom_path)
        .with_context(|| format!("reading ROM {}", rom_path.display()))?;
    let rom_name = rom_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("game.rom")
        .to_string();

    let local_dir = if use_cdn { None } else { local_data_dir() };
    if !use_cdn && local_dir.is_none() {
        bail!(
            "Local WebAssembly emulator bundle (EmulatorJS) is not installed.\n\n\
             Install locally for offline browser emulation:\n  \
               vectrune retro emulators install-web\n\n\
             Or run right now using the public EmulatorJS CDN:\n  \
               vectrune retro run {} --web --cdn",
            rom_path.display()
        );
    }

    let (data_path, is_local) = match &local_dir {
        Some(_) => ("/data/", true),
        None => (EMULATORJS_CDN_DATA, false),
    };
    let rom_url = format!("/{rom_name}");
    let html = render_web_emu_html(&rom_name, chipset, &rom_url, None, data_path, is_local);

    let server = async move {
        use axum::{
            http::{header, HeaderValue},
            response::{Html, IntoResponse},
            routing::get,
            Router,
        };
        use std::sync::Arc;
        use tower_http::services::ServeDir;

        let html_arc = Arc::new(html);
        let rom_arc = Arc::new(rom_bytes);

        let mut app = Router::new()
            .route(
                "/",
                get({
                    let html_arc = Arc::clone(&html_arc);
                    move || async move {
                        let mut resp = Html((*html_arc).clone()).into_response();
                        if is_local {
                            resp.headers_mut().insert(
                                "Cross-Origin-Opener-Policy",
                                HeaderValue::from_static("same-origin"),
                            );
                            resp.headers_mut().insert(
                                "Cross-Origin-Embedder-Policy",
                                HeaderValue::from_static("require-corp"),
                            );
                        }
                        resp
                    }
                }),
            )
            .route(
                &rom_url,
                get({
                    let rom_arc = Arc::clone(&rom_arc);
                    move || async move {
                        (
                            [(header::CONTENT_TYPE, "application/octet-stream")],
                            (*rom_arc).clone(),
                        )
                    }
                }),
            );

        if let Some(dir) = local_dir {
            app = app.nest_service("/data", ServeDir::new(dir));
        }

        let addr = format!("127.0.0.1:{port}");
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .with_context(|| format!("binding http://{addr}"))?;
        let addr = listener.local_addr().context("reading web-emu server address")?;
        println!(
            "Serving {} ({}) via retro-web-emu at http://{addr}/  (Ctrl-C to stop)",
            rom_path.display(),
            chipset.display_name()
        );
        axum::serve(listener, app).await.context("running web-emu server")
    };
    // The CLI already runs inside a Tokio runtime, and a runtime cannot block inside another,
    // so the server gets a thread of its own.
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                tokio::runtime::Runtime::new()
                    .context("starting web-emu HTTP runtime")?
                    .block_on(server)
            })
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulatorjs_core_covers_all_14_chipsets() {
        for c in Chipset::ALL {
            assert!(!emulatorjs_core(c).is_empty());
        }
        assert_eq!(emulatorjs_core(Chipset::Nes), "nes");
        assert_eq!(emulatorjs_core(Chipset::Gb), "gb");
        assert_eq!(emulatorjs_core(Chipset::Genesis), "segaMD");
        assert_eq!(emulatorjs_core(Chipset::Snes), "snes");
    }

    #[test]
    fn render_web_emu_html_embeds_rom_and_core() {
        let html = render_web_emu_html(
            "Cavern Hop",
            Chipset::Nes,
            "/cavern_hop.nes",
            Some(b"NES\x1Atest"),
            EMULATORJS_CDN_DATA,
            false,
        );
        assert!(html.contains("window.EJS_core = \"nes\";"));
        assert!(html.contains("retro-web-emu (NES)"));
        assert!(html.contains("atob(romB64)"));
        assert!(html.contains("loader.js"));
    }

    #[test]
    fn every_console_page_has_key_settings() {
        for chipset in Chipset::ALL {
            let config: serde_json::Value = serde_json::from_str(&controls_json(chipset)).unwrap();
            let actions = config["actions"].as_array().unwrap();
            let keys: Vec<&str> = actions
                .iter()
                .flat_map(|a| a["keys"].as_array().unwrap())
                .map(|k| k.as_str().unwrap())
                .collect();
            let unique: std::collections::BTreeSet<_> = keys.iter().collect();
            assert_eq!(unique.len(), keys.len(), "{chipset:?} binds a key twice");
            let pad: Vec<&str> = actions
                .iter()
                .flat_map(|a| a["buttons"].as_array().unwrap())
                .map(|b| b.as_str().unwrap())
                .collect();
            let unique: std::collections::BTreeSet<_> = pad.iter().collect();
            assert_eq!(unique.len(), pad.len(), "{chipset:?} binds a gamepad button twice");
            assert!(actions.iter().all(|a| !a["buttons"].as_array().unwrap().is_empty()));
            assert!(pad.contains(&"Button0"), "{chipset:?} has no main gamepad button");
            assert!(keys.contains(&"Space"), "{chipset:?} has no main action key");
            let html = render_web_emu_html("Game", chipset, "/game", None, EMULATORJS_CDN_DATA, false);
            assert!(html.contains("id=\"btn-settings\"") && html.contains("EMU_CONTROLS = {"));
            assert!(html.contains("EJS_startOnLoaded = false"), "Safari freezes without a click to start");
        }
    }
}
