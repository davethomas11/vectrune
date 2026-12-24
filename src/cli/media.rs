//! Manifest-driven batch media & montage pipeline (`vectrune media build`).
//!
//! Reads a declarative `.toml` or `.json` manifest, renders the clock-locked
//! soundtrack via `vectrune audio render`, records each clip via `vectrune record`,
//! generates styled ASS lower-third captions, and emits (and optionally runs)
//! an FFmpeg assembly script.

use std::{
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::{Command as Process, Stdio},
};

use anyhow::{bail, ensure, Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use serde::Deserialize;

pub fn command() -> Command {
    Command::new("media")
        .about("Manifest-driven batch audio, video clip, and FFmpeg montage pipeline")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("build")
                .about("Build audio, game/shader clips, captions, and an FFmpeg assembly plan from a manifest")
                .arg(
                    Arg::new("manifest")
                        .required(true)
                        .value_name("FILE")
                        .help("Path to a .toml or .json media manifest"),
                )
                .arg(
                    Arg::new("out-dir")
                        .long("out-dir")
                        .value_name("DIR")
                        .default_value("build/media")
                        .help("Output directory for clips, audio, captions, and master video"),
                )
                .arg(
                    Arg::new("emit-ffmpeg-script")
                        .long("emit-ffmpeg-script")
                        .value_name("PATH")
                        .help("Write a standalone FFmpeg assembly script (.sh or .ps1) to PATH"),
                )
                .arg(
                    Arg::new("assemble")
                        .long("assemble")
                        .action(ArgAction::SetTrue)
                        .help("Run FFmpeg after rendering clips to produce <out-dir>/master.mp4"),
                )
                .arg(
                    Arg::new("reuse-clips")
                        .long("reuse-clips")
                        .action(ArgAction::SetTrue)
                        .help("Reuse existing clip MP4s in <out-dir>/clips when present for fast audio/caption iteration"),
                )
                .arg(
                    Arg::new("ffmpeg")
                        .long("ffmpeg")
                        .value_name("BIN")
                        .default_value("ffmpeg")
                        .help("Path to the ffmpeg executable (default: ffmpeg)"),
                ),
        )
}

#[derive(Debug, Deserialize)]
struct Manifest {
    #[serde(default)]
    meta: Meta,
    #[serde(default)]
    audio: Option<AudioSpec>,
    #[serde(default)]
    clips: Vec<ClipSpec>,
}

#[derive(Debug, Deserialize)]
struct Meta {
    #[serde(default = "default_title")]
    title: String,
    #[serde(default = "default_fps")]
    fps: f64,
    #[serde(default = "default_width")]
    width: u32,
    #[serde(default = "default_height")]
    height: u32,
    #[serde(default = "default_sample_rate")]
    sample_rate: u32,
    #[serde(default = "default_crf")]
    crf: u8,
    #[serde(default)]
    fade_in_sec: f64,
    #[serde(default)]
    fade_out_sec: f64,
}

impl Default for Meta {
    fn default() -> Self {
        Self {
            title: default_title(),
            fps: default_fps(),
            width: default_width(),
            height: default_height(),
            sample_rate: default_sample_rate(),
            crf: default_crf(),
            fade_in_sec: 0.0,
            fade_out_sec: 0.0,
        }
    }
}

fn default_title() -> String {
    "Vectrune Montage".to_string()
}
fn default_fps() -> f64 {
    60.0
}
fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    720
}
fn default_sample_rate() -> u32 {
    48_000
}
fn default_crf() -> u8 {
    18
}

#[derive(Debug, Deserialize)]
struct AudioSpec {
    source: String,
    #[serde(default)]
    track: Option<String>,
    #[serde(default)]
    sound: Option<String>,
    #[serde(default = "default_true")]
    normalize: bool,
    #[serde(default = "default_true")]
    lock_to_frames: bool,
    #[serde(default)]
    tempo: Option<f64>,
    #[serde(default)]
    stems: bool,
    #[serde(default)]
    fade_in_sec: f64,
    #[serde(default)]
    fade_out_sec: f64,
    #[serde(default)]
    highpass_hz: Option<f64>,
    #[serde(default)]
    lowpass_hz: Option<f64>,
    #[serde(default)]
    gain_db: Option<f64>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct SwitchSpec {
    at_sec: f64,
    renderer: String,
}

#[derive(Debug, Deserialize)]
struct CommandSpec {
    at_sec: f64,
    command: String,
}

#[derive(Debug, Deserialize)]
struct KeySpec {
    at_sec: f64,
    key: String,
    #[serde(default = "default_key_down")]
    state: String,
}

fn default_key_down() -> String {
    "down".to_string()
}

#[derive(Debug, Clone, Deserialize)]
struct TitleCardSpec {
    title: String,
    #[serde(default)]
    subtitle: Option<String>,
    #[serde(default)]
    byline: Option<String>,
    #[serde(default = "default_fade_in_ms")]
    fade_in_ms: u32,
    #[serde(default = "default_fade_out_ms")]
    fade_out_ms: u32,
}

fn default_fade_in_ms() -> u32 {
    600
}
fn default_fade_out_ms() -> u32 {
    1500
}

#[derive(Debug, Deserialize)]
struct ClipSpec {
    id: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    source: String,
    duration_sec: f64,
    #[serde(default)]
    header: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    cps: Option<f64>,
    #[serde(default)]
    renderer: Option<String>,
    #[serde(default)]
    allow_fallback: bool,
    #[serde(default)]
    switches: Vec<SwitchSpec>,
    #[serde(default)]
    commands: Vec<CommandSpec>,
    #[serde(default)]
    keys: Vec<KeySpec>,
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    release_tag: Option<String>,
    #[serde(default)]
    caption: Option<String>,
    #[serde(default)]
    title_card: Option<TitleCardSpec>,
}

pub fn run(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("build", sub)) => run_build(sub),
        _ => bail!("Unknown media subcommand"),
    }
}

fn run_build(args: &ArgMatches) -> Result<()> {
    let manifest_path = Path::new(args.get_one::<String>("manifest").context("Missing manifest")?);
    let out_dir = PathBuf::from(args.get_one::<String>("out-dir").context("Missing out-dir")?);
    let emit_script = args.get_one::<String>("emit-ffmpeg-script").map(PathBuf::from);
    let assemble = args.get_flag("assemble");
    let reuse_clips = args.get_flag("reuse-clips");
    let ffmpeg_bin = args
        .get_one::<String>("ffmpeg")
        .map(String::as_str)
        .unwrap_or("ffmpeg");

    let raw = fs::read_to_string(manifest_path)
        .with_context(|| format!("Reading manifest {}", manifest_path.display()))?;
    let manifest: Manifest = if manifest_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        serde_json::from_str(&raw).context("Parsing JSON manifest")?
    } else {
        toml::from_str(&raw).context("Parsing TOML manifest")?
    };

    ensure!(!manifest.clips.is_empty(), "Manifest must define at least one [[clips]] entry");
    ensure!(
        manifest.meta.fps.is_finite() && manifest.meta.fps > 0.0,
        "meta.fps must be positive"
    );

    let clips_dir = out_dir.join("clips");
    fs::create_dir_all(&clips_dir)?;

    let exe = std::env::current_exe().context("Resolving current vectrune executable")?;
    let manifest_base = manifest_path.parent().unwrap_or(Path::new("."));

    // 1. Compute exact frame counts so audio and video are sample-locked.
    let mut clip_frames = Vec::with_capacity(manifest.clips.len());
    let mut total_frames: u64 = 0;
    for clip in &manifest.clips {
        ensure!(
            clip.duration_sec.is_finite() && clip.duration_sec > 0.0,
            "Clip '{}' duration_sec must be positive",
            clip.id
        );
        let frames = (clip.duration_sec * manifest.meta.fps).round().max(1.0) as u32;
        clip_frames.push(frames);
        total_frames += u64::from(frames);
    }

    // 2. Render master soundtrack if configured.
    let mut audio_wav: Option<PathBuf> = None;
    if let Some(audio) = &manifest.audio {
        let wav_path = out_dir.join("soundtrack.wav");
        let audio_src = resolve_path(manifest_base, &audio.source);
        let mut cmd = Process::new(&exe);
        cmd.args(["audio", "render"])
            .arg(&audio_src)
            .arg("-o")
            .arg(&wav_path)
            .args(["--sample-rate", &manifest.meta.sample_rate.to_string()])
            .args(["--channels", "2"]);
        if let Some(track) = &audio.track {
            cmd.args(["--track", track]);
        }
        if let Some(sound) = &audio.sound {
            cmd.args(["--sound", sound]);
        }
        if audio.normalize {
            cmd.arg("--normalize");
        }
        if let Some(tempo) = audio.tempo {
            cmd.args(["--tempo", &tempo.to_string()]);
        }
        if audio.lock_to_frames {
            cmd.args(["--frames", &total_frames.to_string()])
                .args(["--fps", &manifest.meta.fps.to_string()]);
        }
        if audio.stems {
            cmd.arg("--stems").arg(out_dir.join("stems"));
        }
        eprintln!("[media] Rendering soundtrack -> {}", wav_path.display());
        let status = cmd.status().context("Running `vectrune audio render`")?;
        ensure!(status.success(), "`vectrune audio render` failed with {status}");
        audio_wav = Some(wav_path);
    }

    // 3. Record each clip deterministically.
    let mut concat_lines = Vec::with_capacity(manifest.clips.len());
    let mut caption_events: Vec<(f64, f64, Option<String>, Option<String>, Option<TitleCardSpec>)> =
        Vec::new();
    let mut cursor_sec = 0.0;

    for (clip, &frames) in manifest.clips.iter().zip(&clip_frames) {
        let clip_path = clips_dir.join(format!("{}.mp4", clip.id));
        let kind = clip.kind.as_deref().unwrap_or("record");

        if reuse_clips && clip_path.exists() {
            eprintln!("[media] Reusing existing clip '{}' -> {}", clip.id, clip_path.display());
        } else if kind.eq_ignore_ascii_case("typewriter") {
            let code = clip
                .code
                .as_deref()
                .with_context(|| format!("Typewriter clip '{}' requires `code`", clip.id))?;
            let header = clip.header.as_deref().unwrap_or("api.rune");
            let cps = clip.cps.unwrap_or(48.0).max(1.0);
            eprintln!(
                "[media] Rendering typewriter clip '{}' ({} frames @ {} fps) -> {}",
                clip.id,
                frames,
                manifest.meta.fps,
                clip_path.display()
            );
            render_typewriter_clip(
                &clip_path,
                header,
                code,
                cps,
                manifest.meta.width,
                manifest.meta.height,
                manifest.meta.fps,
                frames,
                manifest.meta.crf,
                ffmpeg_bin,
            )?;
        } else if kind.eq_ignore_ascii_case("backdrop") || kind.eq_ignore_ascii_case("title_card") {
            eprintln!(
                "[media] Rendering backdrop clip '{}' ({} frames @ {} fps) -> {}",
                clip.id,
                frames,
                manifest.meta.fps,
                clip_path.display()
            );
            render_backdrop_clip(
                &clip_path,
                manifest.meta.width,
                manifest.meta.height,
                manifest.meta.fps,
                frames,
                manifest.meta.crf,
                ffmpeg_bin,
            )?;
        } else {
            ensure!(
                !clip.source.trim().is_empty(),
                "Clip '{}' requires `source`",
                clip.id
            );
            let clip_src = resolve_path(manifest_base, &clip.source);

            let initial_renderer = clip
                .renderer
                .clone()
                .or_else(|| {
                    clip.switches
                        .iter()
                        .find(|s| s.at_sec <= 0.0)
                        .map(|s| s.renderer.clone())
                })
                .unwrap_or_else(|| "vectormetal".to_string());

            let switches: Vec<String> = clip
                .switches
                .iter()
                .filter(|s| s.at_sec > 0.0)
                .map(|s| {
                    let frame = (s.at_sec * manifest.meta.fps).round().max(0.0) as u32;
                    format!("{frame}:{}", s.renderer)
                })
                .collect();

            let mut cmd = Process::new(&exe);
            cmd.arg("record")
                .arg(&clip_src)
                .arg("-o")
                .arg(&clip_path)
                .args(["--renderer", &initial_renderer])
                .args(["--width", &manifest.meta.width.to_string()])
                .args(["--height", &manifest.meta.height.to_string()])
                .args(["--fps", &manifest.meta.fps.to_string()])
                .args(["--frames", &frames.to_string()])
                .args(["--crf", &manifest.meta.crf.to_string()])
                .args(["--ffmpeg", ffmpeg_bin]);

            if clip.allow_fallback {
                cmd.arg("--allow-fallback");
            }
            if !switches.is_empty() {
                cmd.args(["--switch-at", &switches.join(",")]);
            }
            for c in &clip.commands {
                let frame = (c.at_sec * manifest.meta.fps).round().max(0.0) as u32;
                cmd.args(["--command", &format!("{frame}:{}", c.command)]);
            }
            let generated_script_path = if !clip.keys.is_empty() {
                let mut script_events = Vec::new();
                for k in &clip.keys {
                    let frame = (k.at_sec * manifest.meta.fps).round().max(0.0) as u32;
                    if k.state.eq_ignore_ascii_case("up") {
                        script_events.push(serde_json::json!({ "frame": frame, "key_up": k.key }));
                    } else {
                        script_events.push(serde_json::json!({ "frame": frame, "key_down": k.key }));
                    }
                }
                let p = clips_dir.join(format!("{}.script.json", clip.id));
                fs::write(&p, serde_json::to_string_pretty(&script_events)?)?;
                Some(p)
            } else {
                None
            };
            if let Some(script) = &clip.script {
                cmd.arg("--script").arg(resolve_path(manifest_base, script));
            } else if let Some(p) = &generated_script_path {
                cmd.arg("--script").arg(p);
            }

            eprintln!(
                "[media] Recording clip '{}' ({} frames @ {} fps) -> {}",
                clip.id,
                frames,
                manifest.meta.fps,
                clip_path.display()
            );
            let status = cmd.status().with_context(|| format!("Recording clip '{}'", clip.id))?;
            ensure!(status.success(), "`vectrune record` failed for clip '{}'", clip.id);
        }

        let rel_clip = format!("clips/{}.mp4", clip.id);
        concat_lines.push(format!("file '{rel_clip}'"));

        let clip_dur = f64::from(frames) / manifest.meta.fps;
        if clip.caption.is_some() || clip.release_tag.is_some() || clip.title_card.is_some() {
            caption_events.push((
                cursor_sec,
                cursor_sec + clip_dur,
                clip.release_tag.clone(),
                clip.caption.clone(),
                clip.title_card.clone(),
            ));
        }
        cursor_sec += clip_dur;
    }

    // 4. Write FFmpeg concat list and ASS lower-third / title-card subtitles.
    let concat_path = out_dir.join("clips.txt");
    fs::write(&concat_path, format!("{}\n", concat_lines.join("\n")))?;

    let has_captions = !caption_events.is_empty();
    let ass_path = out_dir.join("captions.ass");
    if has_captions {
        let ass = build_ass_subtitles(
            &manifest.meta.title,
            manifest.meta.width,
            manifest.meta.height,
            &caption_events,
        );
        fs::write(&ass_path, ass)?;
    }

    let video_filter = build_video_filter(
        has_captions,
        manifest.meta.fade_in_sec,
        manifest.meta.fade_out_sec,
        cursor_sec,
    );
    let audio_filter = manifest.audio.as_ref().and_then(|a| {
        build_audio_filter(
            a.highpass_hz,
            a.lowpass_hz,
            a.gain_db,
            a.fade_in_sec,
            a.fade_out_sec,
            cursor_sec,
        )
    });

    // 5. Emit reproducible FFmpeg assembly script.
    let script_path = emit_script.unwrap_or_else(|| {
        if cfg!(windows) {
            out_dir.join("assemble.ps1")
        } else {
            out_dir.join("assemble.sh")
        }
    });
    if let Some(parent) = script_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let script_body = build_assembly_script(
        &script_path,
        &out_dir,
        ffmpeg_bin,
        audio_wav.is_some(),
        video_filter.as_deref(),
        audio_filter.as_deref(),
        manifest.meta.crf,
    );
    fs::write(&script_path, script_body)?;
    eprintln!("[media] Wrote assembly script -> {}", script_path.display());

    // 6. Optionally execute FFmpeg assembly immediately.
    if assemble {
        let master_path = out_dir.join("master.mp4");
        let mut cmd = Process::new(ffmpeg_bin);
        cmd.current_dir(&out_dir)
            .args(["-y", "-hide_banner", "-loglevel", "error"])
            .args(["-f", "concat", "-safe", "0", "-i", "clips.txt"]);
        if audio_wav.is_some() {
            cmd.args(["-i", "soundtrack.wav"]);
        }
        if let Some(vf) = &video_filter {
            cmd.args(["-vf", vf])
                .args([
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    &manifest.meta.crf.to_string(),
                    "-pix_fmt",
                    "yuv420p",
                ]);
        } else {
            cmd.args(["-c:v", "copy"]);
        }
        if audio_wav.is_some() {
            if let Some(af) = &audio_filter {
                cmd.args(["-af", af]);
            }
            cmd.args(["-c:a", "aac", "-b:a", "256k", "-shortest"]);
        }
        cmd.args(["-movflags", "+faststart", "master.mp4"]);

        eprintln!("[media] Assembling master video -> {}", master_path.display());
        let status = cmd.status().context("Running FFmpeg master assembly")?;
        ensure!(status.success(), "FFmpeg master assembly failed with {status}");
        eprintln!(
            "[media] Built master video '{}' ({:.2}s, {} frames) -> {}",
            manifest.meta.title,
            cursor_sec,
            total_frames,
            master_path.display()
        );
    }

    Ok(())
}

fn resolve_path(base: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() || p.exists() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn format_ass_time(sec: f64) -> String {
    let cs_total = (sec.max(0.0) * 100.0).round() as u64;
    let cs = cs_total % 100;
    let s_total = cs_total / 100;
    let s = s_total % 60;
    let m_total = s_total / 60;
    let m = m_total % 60;
    let h = m_total / 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn build_video_filter(
    has_captions: bool,
    fade_in_sec: f64,
    fade_out_sec: f64,
    total_sec: f64,
) -> Option<String> {
    let mut filters = Vec::new();
    if has_captions {
        filters.push("ass=captions.ass".to_string());
    }
    if fade_in_sec > 0.0 {
        filters.push(format!("fade=t=in:st=0:d={fade_in_sec:.3}"));
    }
    if fade_out_sec > 0.0 {
        let st = (total_sec - fade_out_sec).max(0.0);
        filters.push(format!("fade=t=out:st={st:.3}:d={fade_out_sec:.3}"));
    }
    if filters.is_empty() {
        None
    } else {
        Some(filters.join(","))
    }
}

fn build_audio_filter(
    highpass_hz: Option<f64>,
    lowpass_hz: Option<f64>,
    gain_db: Option<f64>,
    fade_in_sec: f64,
    fade_out_sec: f64,
    total_sec: f64,
) -> Option<String> {
    let mut filters = Vec::new();
    if let Some(hp) = highpass_hz.filter(|&v| v > 0.0) {
        filters.push(format!("highpass=f={hp:.1}"));
    }
    if let Some(lp) = lowpass_hz.filter(|&v| v > 0.0) {
        filters.push(format!("lowpass=f={lp:.1}"));
    }
    if let Some(db) = gain_db.filter(|&v| v.abs() > 1e-6) {
        filters.push(format!("volume={db:.2}dB"));
    }
    if fade_in_sec > 0.0 {
        filters.push(format!("afade=t=in:st=0:d={fade_in_sec:.3}"));
    }
    if fade_out_sec > 0.0 {
        let st = (total_sec - fade_out_sec).max(0.0);
        filters.push(format!("afade=t=out:st={st:.3}:d={fade_out_sec:.3}"));
    }
    if filters.is_empty() {
        None
    } else {
        Some(filters.join(","))
    }
}

fn build_ass_subtitles(
    title: &str,
    width: u32,
    height: u32,
    events: &[(f64, f64, Option<String>, Option<String>, Option<TitleCardSpec>)],
) -> String {
    let cx = width / 2;
    let cy = height / 2;
    let mut out = format!(
        "[Script Info]\nTitle: {title}\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nScaledBorderAndShadow: yes\n\n\
[V4+ Styles]\n\
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
Style: LowerThird,Segoe UI,34,&H00FFFFFF,&H000000FF,&H00140B07,&H90070B14,-1,0,0,0,100,100,0,0,3,2,0,1,48,48,42,1\n\
Style: ReleaseTag,Segoe UI,24,&H00FFEF38,&H000000FF,&H00140B07,&H90070B14,-1,0,0,0,100,100,1,0,3,2,0,1,48,48,86,1\n\
Style: TitleCard,Segoe UI,76,&H00FFFFFF,&H000000FF,&H00201008,&H80000000,-1,0,0,0,100,100,6,0,1,3,2,5,48,48,48,1\n\
Style: TitleSubtitle,Segoe UI,36,&H00FFEF38,&H000000FF,&H00140B07,&H80000000,-1,0,0,0,100,100,2,0,1,2,1,5,48,48,48,1\n\
Style: TitleByline,Segoe UI,28,&H00E8E2DC,&H000000FF,&H00140B07,&H80000000,0,0,0,0,100,100,1,0,1,2,1,5,48,48,48,1\n\n\
[Events]\n\
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    for (start, end, tag, caption, title_card) in events {
        let start_s = format_ass_time(*start + 0.15);
        let end_s = format_ass_time((*end - 0.15).max(*start + 0.3));
        if let Some(tag) = tag {
            let escaped = tag.replace('\n', "\\N");
            out.push_str(&format!(
                "Dialogue: 1,{start_s},{end_s},ReleaseTag,,0,0,0,,{{\\fad(200,200)}}{escaped}\n"
            ));
        }
        if let Some(caption) = caption {
            let escaped = caption.replace('\n', "\\N");
            out.push_str(&format!(
                "Dialogue: 0,{start_s},{end_s},LowerThird,,0,0,0,,{{\\fad(200,200)}}{escaped}\n"
            ));
        }
        if let Some(card) = title_card {
            let t_start = format_ass_time(*start + 0.25);
            let t_end = format_ass_time((*end - 0.1).max(*start + 0.5));
            let fin = card.fade_in_ms;
            let fout = card.fade_out_ms;
            let title_escaped = card.title.replace('\n', "\\N");
            out.push_str(&format!(
                "Dialogue: 3,{t_start},{t_end},TitleCard,,0,0,0,,{{\\pos({cx},{})\\fad({fin},{fout})}}{title_escaped}\n",
                cy.saturating_sub(42)
            ));
            if let Some(sub) = &card.subtitle {
                let sub_escaped = sub.replace('\n', "\\N");
                out.push_str(&format!(
                    "Dialogue: 2,{t_start},{t_end},TitleSubtitle,,0,0,0,,{{\\pos({cx},{})\\fad({fin},{fout})}}{sub_escaped}\n",
                    cy + 36
                ));
            }
            if let Some(by) = &card.byline {
                let by_escaped = by.replace('\n', "\\N");
                out.push_str(&format!(
                    "Dialogue: 2,{t_start},{t_end},TitleByline,,0,0,0,,{{\\pos({cx},{})\\fad({fin},{fout})}}{by_escaped}\n",
                    cy + 92
                ));
            }
        }
    }
    out
}

fn build_assembly_script(
    script_path: &Path,
    out_dir: &Path,
    ffmpeg_bin: &str,
    has_audio: bool,
    video_filter: Option<&str>,
    audio_filter: Option<&str>,
    crf: u8,
) -> String {
    let is_ps1 = script_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
    let audio_args = if has_audio { "-i soundtrack.wav " } else { "" };
    let video_args = if let Some(vf) = video_filter {
        format!("-vf \"{vf}\" -c:v libx264 -preset fast -crf {crf} -pix_fmt yuv420p ")
    } else {
        "-c:v copy ".to_string()
    };
    let audio_codec = if has_audio {
        let af = audio_filter
            .map(|f| format!("-af \"{f}\" "))
            .unwrap_or_default();
        format!("{af}-c:a aac -b:a 256k -shortest ")
    } else {
        "".to_string()
    };

    if is_ps1 {
        format!(
            "# Generated by `vectrune media build`\n\
Set-Location \"{}\"\n\
{} -y -f concat -safe 0 -i clips.txt {}{}{}-movflags +faststart master.mp4\n",
            out_dir.display(),
            ffmpeg_bin,
            audio_args,
            video_args,
            audio_codec
        )
    } else {
        format!(
            "#!/usr/bin/env bash\nset -euo pipefail\ncd \"{}\"\n\
{} -y -f concat -safe 0 -i clips.txt {}{}{}-movflags +faststart master.mp4\n",
            out_dir.display(),
            ffmpeg_bin,
            audio_args,
            video_args,
            audio_codec
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn render_typewriter_clip(
    output: &Path,
    header: &str,
    code: &str,
    cps: f64,
    width: u32,
    height: u32,
    fps: f64,
    frames: u32,
    crf: u8,
    ffmpeg_bin: &str,
) -> Result<()> {
    let mut cmd = Process::new(ffmpeg_bin);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}")])
        .args(["-r", &format!("{fps}")])
        .args(["-i", "-"])
        .args([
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
        ])
        .arg(output)
        .stdin(Stdio::piped());

    let mut child = cmd.spawn().with_context(|| format!("Launching {ffmpeg_bin}"))?;
    let mut stdin = BufWriter::new(child.stdin.take().context("Missing ffmpeg stdin")?);

    let normalized = code.trim_matches('\n');
    let total_chars = normalized.chars().count();
    let mut frame_buf = vec![0u8; (width * height * 4) as usize];

    let w = width as usize;
    let h = height as usize;
    let margin_x = w / 10;
    let margin_y = h / 10;
    let win_w = w - margin_x * 2;
    let win_h = h - margin_y * 2 - 48;
    let title_bar_h = 44usize;

    // Precompute static window chrome once and copy per frame.
    let mut base_frame = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let t = y as f32 / h as f32;
        let r = (8.0 + 10.0 * t) as u8;
        let g = (12.0 + 14.0 * t) as u8;
        let b = (22.0 + 26.0 * t) as u8;
        for x in 0..w {
            let idx = (y * w + x) * 4;
            base_frame[idx] = r;
            base_frame[idx + 1] = g;
            base_frame[idx + 2] = b;
            base_frame[idx + 3] = 255;
        }
    }
    fill_rect(&mut base_frame, w, h, margin_x, margin_y, win_w, win_h, [15, 22, 36]);
    fill_rect(&mut base_frame, w, h, margin_x, margin_y, win_w, title_bar_h, [24, 34, 54]);
    stroke_rect(&mut base_frame, w, h, margin_x, margin_y, win_w, win_h, 2, [46, 74, 114]);
    // Window control dots
    fill_rect(&mut base_frame, w, h, margin_x + 18, margin_y + 16, 12, 12, [248, 113, 113]);
    fill_rect(&mut base_frame, w, h, margin_x + 38, margin_y + 16, 12, 12, [250, 204, 21]);
    fill_rect(&mut base_frame, w, h, margin_x + 58, margin_y + 16, 12, 12, [74, 222, 128]);
    draw_text(&mut base_frame, w, h, margin_x + 90, margin_y + 14, 2, header, [160, 185, 220]);

    let scale = 2usize;
    let char_w = 8 * scale + 2;
    let line_h = 8 * scale + 10;
    let code_x = margin_x + 36;
    let code_y = margin_y + title_bar_h + 26;

    for frame_idx in 0..frames {
        frame_buf.copy_from_slice(&base_frame);
        let t = f64::from(frame_idx) / fps;
        // Brief 0.25s pause before typing starts
        let visible = ((t - 0.25).max(0.0) * cps).floor() as usize;
        let visible = visible.min(total_chars);

        let slice: String = normalized.chars().take(visible).collect();
        let mut cursor_col = 0usize;
        let mut cursor_row = 0usize;
        for (row_idx, line) in slice.split('\n').enumerate() {
            cursor_row = row_idx;
            cursor_col = line.chars().count();
            let y = code_y + row_idx * line_h;
            if y + line_h >= margin_y + win_h - 12 {
                break;
            }
            // Subtle line number
            let line_num = format!("{:>2}", row_idx + 1);
            draw_text(&mut frame_buf, w, h, margin_x + 14, y, scale, &line_num, [74, 92, 122]);
            draw_rune_highlighted_line(&mut frame_buf, w, h, code_x + 28, y, scale, char_w, line);
        }

        // Blinking neon cyan block cursor
        let blink_on = visible < total_chars || ((frame_idx / 20) % 2 == 0);
        if blink_on {
            let cx = code_x + 28 + cursor_col * char_w;
            let cy = code_y + cursor_row * line_h;
            if cy + 8 * scale < margin_y + win_h - 10 && cx + 8 * scale < margin_x + win_w - 16 {
                fill_rect(&mut frame_buf, w, h, cx, cy, 10, 8 * scale, [56, 238, 255]);
            }
        }

        stdin.write_all(&frame_buf)?;
    }

    drop(stdin);
    let status = child.wait().context("Waiting for ffmpeg typewriter encode")?;
    ensure!(status.success(), "ffmpeg typewriter encode failed with {status}");
    Ok(())
}

fn render_backdrop_clip(
    output: &Path,
    width: u32,
    height: u32,
    fps: f64,
    frames: u32,
    crf: u8,
    ffmpeg_bin: &str,
) -> Result<()> {
    let mut cmd = Process::new(ffmpeg_bin);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}")])
        .args(["-r", &format!("{fps}")])
        .args(["-i", "-"])
        .args([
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
        ])
        .arg(output)
        .stdin(Stdio::piped());

    let mut child = cmd.spawn().with_context(|| format!("Launching {ffmpeg_bin}"))?;
    let mut stdin = BufWriter::new(child.stdin.take().context("Missing ffmpeg stdin")?);

    let w = width as usize;
    let h = height as usize;
    let mut frame_buf = vec![0u8; w * h * 4];
    for y in 0..h {
        let dy = (y as f32 / h as f32) - 0.5;
        for x in 0..w {
            let dx = (x as f32 / w as f32) - 0.5;
            let glow = (1.0 - (dx * dx * 2.2 + dy * dy * 2.8).sqrt()).clamp(0.0, 1.0);
            let idx = (y * w + x) * 4;
            frame_buf[idx] = (8.0 + 18.0 * glow) as u8;
            frame_buf[idx + 1] = (12.0 + 28.0 * glow) as u8;
            frame_buf[idx + 2] = (22.0 + 48.0 * glow) as u8;
            frame_buf[idx + 3] = 255;
        }
    }
    for _ in 0..frames {
        stdin.write_all(&frame_buf)?;
    }
    drop(stdin);
    let status = child.wait().context("Waiting for ffmpeg backdrop encode")?;
    ensure!(status.success(), "ffmpeg backdrop encode failed with {status}");
    Ok(())
}

fn fill_rect(buf: &mut [u8], w: usize, h: usize, x: usize, y: usize, rw: usize, rh: usize, rgb: [u8; 3]) {
    let x_end = (x + rw).min(w);
    let y_end = (y + rh).min(h);
    for py in y..y_end {
        for px in x..x_end {
            let idx = (py * w + px) * 4;
            buf[idx] = rgb[0];
            buf[idx + 1] = rgb[1];
            buf[idx + 2] = rgb[2];
            buf[idx + 3] = 255;
        }
    }
}

fn stroke_rect(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    rw: usize,
    rh: usize,
    thickness: usize,
    rgb: [u8; 3],
) {
    fill_rect(buf, w, h, x, y, rw, thickness, rgb);
    fill_rect(buf, w, h, x, y + rh.saturating_sub(thickness), rw, thickness, rgb);
    fill_rect(buf, w, h, x, y, thickness, rh, rgb);
    fill_rect(buf, w, h, x + rw.saturating_sub(thickness), y, thickness, rh, rgb);
}

fn draw_text(buf: &mut [u8], w: usize, h: usize, x: usize, y: usize, scale: usize, text: &str, rgb: [u8; 3]) {
    let adv = 8 * scale + 2;
    for (i, ch) in text.chars().enumerate() {
        draw_glyph(buf, w, h, x + i * adv, y, scale, ch, rgb);
    }
}

fn draw_glyph(buf: &mut [u8], w: usize, h: usize, x: usize, y: usize, scale: usize, ch: char, rgb: [u8; 3]) {
    let bitmap = BASIC_FONTS.get(ch).unwrap_or([0; 8]);
    for (gy, bits) in bitmap.iter().enumerate() {
        if *bits == 0 {
            continue;
        }
        for gx in 0..8 {
            if (bits >> gx) & 1 == 0 {
                continue;
            }
            for sy in 0..scale {
                let py = y + gy * scale + sy;
                if py >= h {
                    continue;
                }
                for sx in 0..scale {
                    let px = x + gx * scale + sx;
                    if px >= w {
                        continue;
                    }
                    let idx = (py * w + px) * 4;
                    buf[idx] = rgb[0];
                    buf[idx + 1] = rgb[1];
                    buf[idx + 2] = rgb[2];
                    buf[idx + 3] = 255;
                }
            }
        }
    }
}

fn draw_rune_highlighted_line(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    scale: usize,
    char_w: usize,
    line: &str,
) {
    let trimmed = line.trim_start();
    if trimmed.starts_with("#!") {
        draw_text(buf, w, h, x, y, scale, line, [110, 231, 183]);
        return;
    }
    if trimmed.starts_with('#') {
        draw_text(buf, w, h, x, y, scale, line, [110, 130, 160]);
        return;
    }
    if trimmed.starts_with('@') {
        draw_text(buf, w, h, x, y, scale, line, [56, 238, 255]);
        return;
    }
    if trimmed == "run:" {
        draw_text(buf, w, h, x, y, scale, line, [244, 114, 182]);
        return;
    }

    let mut in_string = false;
    let eq_pos = line.find('=');
    for (i, ch) in line.chars().enumerate() {
        if ch == '"' {
            in_string = !in_string;
            draw_glyph(buf, w, h, x + i * char_w, y, scale, ch, [253, 224, 71]);
            continue;
        }
        let color = if in_string {
            [253, 224, 71] // warm gold strings
        } else if eq_pos.is_some_and(|p| i < p) {
            [147, 197, 253] // soft blue keys
        } else if ch == '=' || ch == ':' {
            [244, 114, 182] // pink operators
        } else if ch.is_ascii_digit() {
            [192, 132, 252] // purple numbers
        } else {
            [232, 240, 252] // crisp light text
        };
        draw_glyph(buf, w, h, x + i * char_w, y, scale, ch, color);
    }
}
