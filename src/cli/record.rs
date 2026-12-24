//! Headless deterministic video & frame capture CLI (`vectrune record`).
//!
//! Captures fixed-timestep RGBA8 frames from Guppie games (with optional live
//! renderer hot-swapping across `vectormetal`, `gpu3d`, and `ascii`) or standalone
//! VectorMetal graphics scenes, and either pipes raw RGBA frames to stdout or
//! encodes directly through FFmpeg.

#[cfg(feature = "guppie-preview")]
use std::{
    collections::BTreeSet,
    fs,
    io::{self, BufWriter},
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
};

#[cfg(feature = "guppie-preview")]
use anyhow::{ensure, Context};
use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};
#[cfg(feature = "guppie-preview")]
use serde::Deserialize;

#[cfg(feature = "guppie-preview")]
use crate::{
    apps::guppie::preview::record::{ScriptAction, ScriptEvent},
    core::get_app_type,
    rune_parser::load_rune_document_from_path,
};

pub fn command() -> Command {
    Command::new("record")
        .about("Record deterministic headless video or raw RGBA frames from a Guppie game or VectorMetal scene")
        .arg(
            Arg::new("input")
                .required(true)
                .value_name("FILE")
                .help("Path to a .rune Guppie game or VectorMetal graphics file"),
        )
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .value_name("PATH")
                .required_unless_present("raw-pipe")
                .help("Output video path (.mp4, .webm, .mov, .mkv) or '-' for raw RGBA on stdout"),
        )
        .arg(
            Arg::new("raw-pipe")
                .long("raw-pipe")
                .action(ArgAction::SetTrue)
                .help("Write raw RGBA8 frames directly to stdout (or --output) without invoking FFmpeg"),
        )
        .arg(
            Arg::new("renderer")
                .long("renderer")
                .value_name("NAME")
                .default_value("vectormetal")
                .help("Initial renderer: vectormetal (default), gpu3d, ascii, or a declared alternate_render"),
        )
        .arg(
            Arg::new("switch-at")
                .long("switch-at")
                .value_name("SPEC")
                .help("Comma-separated renderer switches as FRAME:RENDERER (e.g. 180:vectormetal,360:gpu3d)"),
        )
        .arg(
            Arg::new("allow-fallback")
                .long("allow-fallback")
                .action(ArgAction::SetTrue)
                .help("Fall back to vectormetal if a requested renderer is unavailable headlessly"),
        )
        .arg(
            Arg::new("width")
                .long("width")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(64..=7680))
                .help("Output frame width in pixels (defaults to game/window width)"),
        )
        .arg(
            Arg::new("height")
                .long("height")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(64..=4320))
                .help("Output frame height in pixels (defaults to game/window height)"),
        )
        .arg(
            Arg::new("fps")
                .long("fps")
                .value_name("FPS")
                .default_value("60")
                .value_parser(clap::value_parser!(f64))
                .help("Fixed capture frame rate (default: 60)"),
        )
        .arg(
            Arg::new("frames")
                .long("frames")
                .value_name("COUNT")
                .value_parser(clap::value_parser!(u32).range(1..))
                .conflicts_with("duration")
                .help("Total frames to capture (default: 300)"),
        )
        .arg(
            Arg::new("duration")
                .long("duration")
                .value_name("SECONDS")
                .value_parser(clap::value_parser!(f64))
                .conflicts_with("frames")
                .help("Total duration in seconds to capture"),
        )
        .arg(
            Arg::new("command")
                .long("command")
                .value_name("FRAME:NAME")
                .action(ArgAction::Append)
                .help("Trigger a game command at a specific frame (repeatable, e.g. --command 10:start)"),
        )
        .arg(
            Arg::new("script")
                .long("script")
                .value_name("JSON")
                .help("Path to a JSON timeline of frame events ([{\"frame\":10,\"command\":\"start\"}, ...])"),
        )
        .arg(
            Arg::new("audio")
                .long("audio")
                .value_name("PATH")
                .conflicts_with("with-audio")
                .help("Mux an external audio file (e.g. from `vectrune audio render`) into the encoded video"),
        )
        .arg(
            Arg::new("with-audio")
                .long("with-audio")
                .action(ArgAction::SetTrue)
                .conflicts_with("audio")
                .help("Capture the game's live native audio in lockstep and mux it into the encoded video"),
        )
        .arg(
            Arg::new("crf")
                .long("crf")
                .value_name("QUALITY")
                .default_value("18")
                .value_parser(clap::value_parser!(u8).range(0..=51))
                .help("FFmpeg H.264/VP9 CRF quality factor (lower is higher quality, default: 18)"),
        )
        .arg(
            Arg::new("ffmpeg")
                .long("ffmpeg")
                .value_name("BIN")
                .default_value("ffmpeg")
                .help("Path to the ffmpeg executable (default: ffmpeg)"),
        )
}

#[cfg(feature = "guppie-preview")]
#[derive(Deserialize)]
struct JsonScriptEvent {
    frame: u32,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    key_down: Option<String>,
    #[serde(default)]
    key_up: Option<String>,
    #[serde(default)]
    renderer: Option<String>,
}

#[cfg(not(feature = "guppie-preview"))]
pub fn run(_args: &ArgMatches) -> Result<()> {
    anyhow::bail!("`vectrune record` requires the `guppie-preview` feature (enabled by default)")
}

#[cfg(feature = "guppie-preview")]
pub fn run(args: &ArgMatches) -> Result<()> {
    let input_path = Path::new(args.get_one::<String>("input").context("Missing input")?);
    let raw_pipe = args.get_flag("raw-pipe");
    let output_arg = args
        .get_one::<String>("output")
        .map(String::as_str)
        .unwrap_or("-");
    let is_raw = raw_pipe || output_arg == "-";

    let fps = *args.get_one::<f64>("fps").unwrap_or(&60.0);
    ensure!(fps.is_finite() && fps > 0.0, "--fps must be positive");
    let frames = if let Some(count) = args.get_one::<u32>("frames").copied() {
        count
    } else if let Some(dur) = args.get_one::<f64>("duration").copied() {
        ensure!(dur.is_finite() && dur > 0.0, "--duration must be positive");
        (dur * fps).round().max(1.0) as u32
    } else {
        300
    };

    let width_override = args.get_one::<u32>("width").copied();
    let height_override = args.get_one::<u32>("height").copied();
    let initial_renderer = args
        .get_one::<String>("renderer")
        .map(String::as_str)
        .unwrap_or("vectormetal");
    let allow_fallback = args.get_flag("allow-fallback");
    let external_audio = args.get_one::<String>("audio").map(PathBuf::from);
    let with_audio = args.get_flag("with-audio");
    let crf = *args.get_one::<u8>("crf").unwrap_or(&18);
    let ffmpeg_bin = args
        .get_one::<String>("ffmpeg")
        .map(String::as_str)
        .unwrap_or("ffmpeg");

    let mut events = Vec::new();
    let mut requested_renderers = BTreeSet::new();
    requested_renderers.insert(initial_renderer.to_string());

    if let Some(switches) = args.get_one::<String>("switch-at") {
        for entry in switches.split(',').filter(|s| !s.trim().is_empty()) {
            let (frame_str, renderer) = entry
                .trim()
                .split_once(':')
                .with_context(|| format!("Invalid --switch-at entry '{entry}', expected FRAME:RENDERER"))?;
            let frame: u32 = frame_str
                .trim()
                .parse()
                .with_context(|| format!("Invalid frame number in --switch-at '{entry}'"))?;
            let renderer = renderer.trim().to_string();
            requested_renderers.insert(renderer.clone());
            events.push(ScriptEvent {
                frame,
                action: ScriptAction::SwitchRenderer(renderer),
            });
        }
    }

    if let Some(cmds) = args.get_many::<String>("command") {
        for entry in cmds {
            let (frame_str, cmd) = entry
                .trim()
                .split_once(':')
                .with_context(|| format!("Invalid --command entry '{entry}', expected FRAME:NAME"))?;
            let frame: u32 = frame_str
                .trim()
                .parse()
                .with_context(|| format!("Invalid frame number in --command '{entry}'"))?;
            events.push(ScriptEvent {
                frame,
                action: ScriptAction::Command(cmd.trim().to_string()),
            });
        }
    }

    if let Some(script_path) = args.get_one::<String>("script") {
        let raw = fs::read_to_string(script_path)
            .with_context(|| format!("Reading script file {script_path}"))?;
        let parsed: Vec<JsonScriptEvent> = serde_json::from_str(&raw)
            .with_context(|| format!("Parsing script JSON {script_path}"))?;
        for ev in parsed {
            if let Some(cmd) = ev.command {
                events.push(ScriptEvent {
                    frame: ev.frame,
                    action: ScriptAction::Command(cmd),
                });
            }
            if let Some(key) = ev.key_down {
                events.push(ScriptEvent {
                    frame: ev.frame,
                    action: ScriptAction::KeyDown(key),
                });
            }
            if let Some(key) = ev.key_up {
                events.push(ScriptEvent {
                    frame: ev.frame,
                    action: ScriptAction::KeyUp(key),
                });
            }
            if let Some(r) = ev.renderer {
                requested_renderers.insert(r.clone());
                events.push(ScriptEvent {
                    frame: ev.frame,
                    action: ScriptAction::SwitchRenderer(r),
                });
            }
        }
    }

    // Detect VectorMetal standalone graphics vs Guppie game.
    let source_text = fs::read_to_string(input_path)
        .with_context(|| format!("Reading {}", input_path.display()))?;
    if super::vectormetal::graphics::is_graphics(&source_text) {
        let config = super::vectormetal::graphics::compile(&source_text)?;
        let width = width_override.unwrap_or(config.window.width);
        let height = height_override.unwrap_or(config.window.height);
        let config_json = serde_json::to_string(&config)?;
        return run_encoded_or_raw(
            is_raw,
            output_arg,
            width,
            height,
            fps,
            frames,
            crf,
            ffmpeg_bin,
            external_audio.as_deref(),
            false,
            |writer| {
                crate::apps::guppie::preview::record::record_vectormetal(
                    &config_json,
                    width,
                    height,
                    fps,
                    frames,
                    writer,
                )?;
                Ok(None)
            },
        );
    }

    let doc = load_rune_document_from_path(input_path)?;
    let app_type = get_app_type(&doc).unwrap_or_default();
    ensure!(
        app_type.eq_ignore_ascii_case("guppie"),
        "Unsupported app type '{app_type}' for `vectrune record` (currently supports Guppie games and VectorMetal graphics)"
    );

    // Resolve default width/height before spawning FFmpeg so the pipe dimensions match.
    let (default_w, default_h) = super::guppie::game_size(&doc)?;
    let width = width_override.unwrap_or(default_w);
    let height = height_override.unwrap_or(default_h);

    run_encoded_or_raw(
        is_raw,
        output_arg,
        width,
        height,
        fps,
        frames,
        crf,
        ffmpeg_bin,
        external_audio.as_deref(),
        with_audio,
        |writer| {
            let (_, _, captured_audio) = super::guppie::record_headless(
                &doc,
                input_path,
                initial_renderer,
                &requested_renderers,
                allow_fallback,
                Some(width),
                Some(height),
                fps,
                frames,
                events.clone(),
                with_audio && !is_raw,
                48_000,
                writer,
            )?;
            Ok(captured_audio)
        },
    )
}

#[cfg(feature = "guppie-preview")]
#[allow(clippy::too_many_arguments)]
fn run_encoded_or_raw<F>(
    is_raw: bool,
    output_arg: &str,
    width: u32,
    height: u32,
    fps: f64,
    frames: u32,
    crf: u8,
    ffmpeg_bin: &str,
    external_audio: Option<&Path>,
    with_audio: bool,
    mut produce: F,
) -> Result<()>
where
    F: FnMut(&mut dyn io::Write) -> Result<Option<Vec<f32>>>,
{
    if is_raw {
        if output_arg == "-" {
            let stdout = io::stdout();
            let mut writer = BufWriter::new(stdout.lock());
            produce(&mut writer)?;
        } else {
            let path = Path::new(output_arg);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let file = fs::File::create(path)?;
            let mut writer = BufWriter::new(file);
            produce(&mut writer)?;
        }
        return Ok(());
    }

    let out_path = Path::new(output_arg);
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }

    // If capturing live audio, encode video to a temp file first, then mux with the captured WAV.
    let temp_dir = if with_audio {
        Some(tempfile::tempdir().context("Creating temp directory for audio mux")?)
    } else {
        None
    };
    let video_target: PathBuf = if let Some(dir) = &temp_dir {
        let ext = out_path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        dir.path().join(format!("video.{ext}"))
    } else {
        out_path.to_path_buf()
    };

    let mut cmd = Process::new(ffmpeg_bin);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}")])
        .args(["-r", &format!("{fps}")])
        .args(["-i", "-"]);

    if let Some(audio_path) = external_audio {
        cmd.arg("-i").arg(audio_path);
    }

    let is_webm = out_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
    if is_webm {
        cmd.args(["-c:v", "libvpx-vp9", "-crf", &crf.to_string(), "-b:v", "0", "-pix_fmt", "yuv420p"]);
        if external_audio.is_some() {
            cmd.args(["-c:a", "libopus", "-shortest"]);
        }
    } else {
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            &crf.to_string(),
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
        if external_audio.is_some() {
            cmd.args(["-c:a", "aac", "-b:a", "192k", "-shortest"]);
        }
    }

    cmd.arg(&video_target).stdin(Stdio::piped());

    let mut child = cmd.spawn().with_context(|| {
        format!("Failed to launch '{ffmpeg_bin}'. Install FFmpeg or pass --raw-pipe / --ffmpeg <PATH>")
    })?;
    let mut stdin = BufWriter::new(child.stdin.take().context("Missing ffmpeg stdin")?);
    let captured_audio = produce(&mut stdin)?;
    drop(stdin);

    let status = child.wait().context("Waiting for ffmpeg")?;
    ensure!(status.success(), "ffmpeg exited with status {status}");

    if let (Some(dir), Some(samples)) = (&temp_dir, captured_audio) {
        let wav_path = dir.path().join("captured.wav");
        super::audio::write_wav16(&wav_path, &samples, 48_000, 2)?;
        let mut mux = Process::new(ffmpeg_bin);
        mux.args(["-y", "-hide_banner", "-loglevel", "error"])
            .arg("-i")
            .arg(&video_target)
            .arg("-i")
            .arg(&wav_path)
            .args(["-c:v", "copy"]);
        if is_webm {
            mux.args(["-c:a", "libopus", "-shortest"]);
        } else {
            mux.args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-shortest"]);
        }
        mux.arg(out_path);
        let mux_status = mux.status().context("Muxing captured audio with ffmpeg")?;
        ensure!(mux_status.success(), "ffmpeg audio mux failed with {mux_status}");
    } else if temp_dir.is_some() {
        fs::copy(&video_target, out_path)?;
    }

    eprintln!(
        "Recorded {} frames ({}x{} @ {:.2} fps, {:.2}s) -> {}",
        frames,
        width,
        height,
        fps,
        f64::from(frames) / fps,
        out_path.display()
    );
    Ok(())
}
