//! Offline deterministic audio rendering CLI (`vectrune audio`).
//!
//! Renders `@Music` and `@Sound` definitions from `.rune` files to WAV or raw PCM
//! using the shared Rune-Web synthesizer and native Rust PCM mixer.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use anyhow::{anyhow, bail, ensure, Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use rquickjs::{CaughtError, Context as JsContext, Runtime};

use crate::{
    apps::{
        pixel::native_audio::{Bridge, Mixer},
        rune_web::{
            ast::{MusicCue, MusicDefinition},
            parser::parse_audio_definitions,
        },
    },
    rune_parser::load_rune_document_from_path,
};

const NATIVE_AUDIO_JS: &str = include_str!("../../runtime/rune-web/dist/rune-native-audio.js");
const GUPPIE_AUDIO_JS: &str = include_str!("../../runtime/rune-web/dist/rune-guppie-audio.js");

pub fn command() -> Command {
    Command::new("audio")
        .about("Offline deterministic audio rendering for @Music and @Sound definitions")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("list")
                .about("List @Music and @Sound definitions in a .rune file")
                .arg(
                    Arg::new("input")
                        .required(true)
                        .value_name("FILE")
                        .help("Path to the .rune file"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Output audio metadata as JSON"),
                ),
        )
        .subcommand(
            Command::new("render")
                .about("Render a @Music track or @Sound effect offline to WAV or raw PCM")
                .arg(
                    Arg::new("input")
                        .required(true)
                        .value_name("FILE")
                        .help("Path to the .rune file"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("PATH")
                        .required(true)
                        .help("Output file path (or '-' for stdout)"),
                )
                .arg(
                    Arg::new("track")
                        .short('t')
                        .long("track")
                        .value_name("NAME")
                        .conflicts_with("sound")
                        .help("@Music/<name> track to render (defaults to the only track if unambiguous)"),
                )
                .arg(
                    Arg::new("sound")
                        .short('s')
                        .long("sound")
                        .value_name("NAME")
                        .conflicts_with("track")
                        .help("@Sound/<name> sound effect to render"),
                )
                .arg(
                    Arg::new("sample-rate")
                        .long("sample-rate")
                        .value_name("HZ")
                        .default_value("48000")
                        .value_parser(clap::value_parser!(u32).range(8000..=192_000))
                        .help("Sample rate in Hz (default: 48000)"),
                )
                .arg(
                    Arg::new("channels")
                        .long("channels")
                        .value_name("COUNT")
                        .default_value("2")
                        .value_parser(clap::value_parser!(u16).range(1..=2))
                        .help("Channel count: 1 (mono) or 2 (stereo, default)"),
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .default_value("wav")
                        .value_parser(["wav", "wav32", "s16le", "f32le"])
                        .help("Output encoding: wav (16-bit PCM), wav32 (32-bit float), s16le, or f32le"),
                )
                .arg(
                    Arg::new("duration")
                        .long("duration")
                        .value_name("SECONDS")
                        .value_parser(clap::value_parser!(f64))
                        .conflicts_with("frames")
                        .help("Exact render duration in seconds"),
                )
                .arg(
                    Arg::new("frames")
                        .long("frames")
                        .value_name("COUNT")
                        .value_parser(clap::value_parser!(u64).range(1..))
                        .conflicts_with("duration")
                        .help("Exact video frame count to lock audio length to (use with --fps)"),
                )
                .arg(
                    Arg::new("fps")
                        .long("fps")
                        .value_name("FPS")
                        .default_value("60")
                        .value_parser(clap::value_parser!(f64))
                        .help("Video frame rate used with --frames (default: 60)"),
                )
                .arg(
                    Arg::new("loops")
                        .long("loops")
                        .value_name("COUNT")
                        .default_value("1")
                        .value_parser(clap::value_parser!(u32).range(1..=100))
                        .help("Number of full track loops when --duration/--frames are omitted"),
                )
                .arg(
                    Arg::new("tail")
                        .long("tail")
                        .value_name("SECONDS")
                        .value_parser(clap::value_parser!(f64))
                        .help("Extra release tail in seconds (default: 0.5 for natural renders, 0.0 for exact --duration/--frames)"),
                )
                .arg(
                    Arg::new("tempo")
                        .long("tempo")
                        .value_name("BPM")
                        .value_parser(clap::value_parser!(f64))
                        .help("Override track tempo in BPM"),
                )
                .arg(
                    Arg::new("start-beat")
                        .long("start-beat")
                        .value_name("BEAT")
                        .default_value("0")
                        .value_parser(clap::value_parser!(f64))
                        .help("Start playback at this beat offset (default: 0)"),
                )
                .arg(
                    Arg::new("gain")
                        .long("gain")
                        .value_name("FACTOR")
                        .default_value("1.0")
                        .value_parser(clap::value_parser!(f64))
                        .help("Linear gain multiplier applied before output (default: 1.0)"),
                )
                .arg(
                    Arg::new("normalize")
                        .long("normalize")
                        .action(ArgAction::SetTrue)
                        .help("Peak-normalize rendered audio to -3.5 dBFS (~0.668) for clean AAC headroom"),
                )
                .arg(
                    Arg::new("stems")
                        .long("stems")
                        .value_name("DIR")
                        .help("Also render each music track stem as <stem>.wav in DIR"),
                ),
        )
}

pub fn run(args: &ArgMatches) -> Result<()> {
    match args.subcommand() {
        Some(("list", sub)) => run_list(sub),
        Some(("render", sub)) => run_render(sub),
        _ => bail!("Unknown audio subcommand"),
    }
}

fn run_list(args: &ArgMatches) -> Result<()> {
    let input = Path::new(args.get_one::<String>("input").context("Missing input")?);
    let document = load_rune_document_from_path(input)?;
    let (sounds, music) = parse_audio_definitions(&document).map_err(|e| anyhow!("{}", e.0))?;

    if args.get_flag("json") {
        let mut music_entries = serde_json::Map::new();
        let mut music_names: Vec<_> = music.keys().cloned().collect();
        music_names.sort();
        for name in music_names {
            let def = &music[&name];
            let stems = stem_names(def);
            music_entries.insert(
                name,
                serde_json::json!({
                    "tempo": def.tempo,
                    "time_signature": def.time_signature.clone().unwrap_or_else(|| "4/4".to_string()),
                    "bars": music_total_bars(def),
                    "duration_sec": music_cycle_duration_sec(def, None),
                    "loop": def.loop_track,
                    "volume": def.volume,
                    "stems": stems,
                }),
            );
        }
        let mut sound_names: Vec<_> = sounds.keys().cloned().collect();
        sound_names.sort();
        let out = serde_json::json!({
            "music": music_entries,
            "sounds": sound_names,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    let mut music_names: Vec<_> = music.keys().cloned().collect();
    music_names.sort();
    let mut sound_names: Vec<_> = sounds.keys().cloned().collect();
    sound_names.sort();

    if music_names.is_empty() && sound_names.is_empty() {
        println!("No @Music or @Sound definitions found in {}", input.display());
        return Ok(());
    }

    if !music_names.is_empty() {
        println!("Music tracks:");
        for name in &music_names {
            let def = &music[name];
            let dur = music_cycle_duration_sec(def, None);
            let stems = stem_names(def);
            println!(
                "  {name}  ({} BPM, {} bars, {:.2}s, stems: {})",
                def.tempo,
                music_total_bars(def),
                dur,
                if stems.is_empty() {
                    "none".to_string()
                } else {
                    stems.join(", ")
                }
            );
        }
    }
    if !sound_names.is_empty() {
        println!("Sound effects:");
        for name in &sound_names {
            let def = &sounds[name];
            println!("  {name}  (duration: {:.2}s)", def.duration);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Wav16,
    Wav32,
    RawS16Le,
    RawF32Le,
}

impl OutputFormat {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "wav" => Ok(Self::Wav16),
            "wav32" => Ok(Self::Wav32),
            "s16le" => Ok(Self::RawS16Le),
            "f32le" => Ok(Self::RawF32Le),
            other => bail!("Unsupported audio format: {other}"),
        }
    }
}

fn run_render(args: &ArgMatches) -> Result<()> {
    let input = Path::new(args.get_one::<String>("input").context("Missing input")?);
    let output_arg = args.get_one::<String>("output").context("Missing output")?;
    let sample_rate = *args.get_one::<u32>("sample-rate").unwrap_or(&48_000);
    let channels = *args.get_one::<u16>("channels").unwrap_or(&2);
    let format = OutputFormat::parse(args.get_one::<String>("format").map(String::as_str).unwrap_or("wav"))?;
    let duration_arg = args.get_one::<f64>("duration").copied();
    let frames_arg = args.get_one::<u64>("frames").copied();
    let fps = *args.get_one::<f64>("fps").unwrap_or(&60.0);
    let loops = *args.get_one::<u32>("loops").unwrap_or(&1);
    let tail_arg = args.get_one::<f64>("tail").copied();
    let tempo_override = args.get_one::<f64>("tempo").copied();
    let start_beat = *args.get_one::<f64>("start-beat").unwrap_or(&0.0);
    let gain = *args.get_one::<f64>("gain").unwrap_or(&1.0);
    let normalize = args.get_flag("normalize");
    let stems_dir = args.get_one::<String>("stems").map(PathBuf::from);

    ensure!(fps.is_finite() && fps > 0.0, "--fps must be a positive number");
    ensure!(gain.is_finite() && gain >= 0.0, "--gain must be a non-negative number");
    ensure!(start_beat.is_finite() && start_beat >= 0.0, "--start-beat must be non-negative");
    if let Some(d) = duration_arg {
        ensure!(d.is_finite() && d > 0.0, "--duration must be positive");
    }
    if let Some(t) = tempo_override {
        ensure!(t.is_finite() && t > 0.0, "--tempo must be positive");
    }
    if let Some(tail) = tail_arg {
        ensure!(tail.is_finite() && tail >= 0.0, "--tail must be non-negative");
    }

    let document = load_rune_document_from_path(input)?;
    let (sounds, music) = parse_audio_definitions(&document).map_err(|e| anyhow!("{}", e.0))?;

    if let Some(sound_name) = args.get_one::<String>("sound") {
        ensure!(stems_dir.is_none(), "--stems is only supported for @Music tracks");
        let key = sound_name.to_lowercase();
        let def = sounds.get(&key).with_context(|| {
            let available: Vec<_> = sounds.keys().cloned().collect();
            format!(
                "Sound '{sound_name}' not found in {}. Available sounds: {}",
                input.display(),
                if available.is_empty() {
                    "(none)".to_string()
                } else {
                    available.join(", ")
                }
            )
        })?;
        let exact_samples = compute_exact_samples(
            duration_arg,
            frames_arg,
            fps,
            sample_rate,
            def.duration.max(0.25),
            tail_arg.unwrap_or(0.25),
        );
        let assets = serde_json::json!({ "sounds": sounds, "music": {} });
        let mut pcm = render_sound_samples(&assets, &key, sample_rate, exact_samples)?;
        let scale = apply_gain_and_normalize(&mut pcm, gain, normalize);
        write_audio_output(output_arg, &pcm, sample_rate, channels, format)?;
        if output_arg != "-" {
            eprintln!(
                "Rendered sound '{}' -> {} ({} samples, {:.3}s, {} Hz, {}ch, scale {:.3}x)",
                key,
                output_arg,
                pcm.len(),
                pcm.len() as f64 / sample_rate as f64,
                sample_rate,
                channels,
                scale
            );
        }
        return Ok(());
    }

    let track_key = resolve_music_track(input, &music, args.get_one::<String>("track").map(String::as_str))?;
    let mut track_def = music[&track_key].clone();
    if let Some(t) = tempo_override {
        track_def.tempo = t;
    }

    let explicit_length = duration_arg.is_some() || frames_arg.is_some();
    let cycle_sec = music_cycle_duration_sec(&track_def, tempo_override);
    let natural_sec = cycle_sec * f64::from(loops);
    let tail_sec = tail_arg.unwrap_or(if explicit_length { 0.0 } else { 0.5 });

    let total_samples = compute_exact_samples(
        duration_arg,
        frames_arg,
        fps,
        sample_rate,
        natural_sec,
        tail_sec,
    );

    // If rendering an exact number of natural loops without an explicit duration/frame lock,
    // stop scheduling new notes after `natural_sec` so the final release tail rings out cleanly.
    let stop_at_samples = if !explicit_length && tail_sec > 0.0 {
        if loops == 1 {
            track_def.loop_track = false;
            None
        } else {
            track_def.loop_track = true;
            Some((natural_sec * f64::from(sample_rate)).round() as usize)
        }
    } else {
        track_def.loop_track = true;
        None
    };

    let mut mix_music = std::collections::HashMap::new();
    mix_music.insert(track_key.clone(), track_def.clone());
    let mix_assets = serde_json::json!({ "sounds": sounds, "music": mix_music });

    let mut pcm = render_music_samples(
        &mix_assets,
        &track_key,
        sample_rate,
        total_samples,
        start_beat,
        tempo_override,
        stop_at_samples,
    )?;

    let scale = apply_gain_and_normalize(&mut pcm, gain, normalize);
    write_audio_output(output_arg, &pcm, sample_rate, channels, format)?;

    if output_arg != "-" {
        eprintln!(
            "Rendered track '{}' -> {} ({} samples, {:.3}s, {} Hz, {}ch, scale {:.3}x)",
            track_key,
            output_arg,
            pcm.len(),
            pcm.len() as f64 / sample_rate as f64,
            sample_rate,
            channels,
            scale
        );
    }

    if let Some(dir) = stems_dir {
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create stems directory {}", dir.display()))?;
        let stems = stem_names(&track_def);
        ensure!(
            !stems.is_empty(),
            "Track '{}' has no separable stems to export",
            track_key
        );
        for stem in stems {
            let stem_def = isolate_stem(&track_def, &stem);
            let mut stem_music = std::collections::HashMap::new();
            stem_music.insert(track_key.clone(), stem_def);
            let stem_assets = serde_json::json!({ "sounds": sounds, "music": stem_music });
            let mut stem_pcm = render_music_samples(
                &stem_assets,
                &track_key,
                sample_rate,
                total_samples,
                start_beat,
                tempo_override,
                stop_at_samples,
            )?;
            // Apply the exact same scale factor as the master mix so stems sum cleanly to the mix.
            for sample in &mut stem_pcm {
                *sample = (*sample * scale as f32).clamp(-1.0, 1.0);
            }
            let stem_path = dir.join(format!("{stem}.wav"));
            write_audio_output(
                &stem_path.to_string_lossy(),
                &stem_pcm,
                sample_rate,
                channels,
                OutputFormat::Wav16,
            )?;
            if output_arg != "-" {
                eprintln!("  stem '{}' -> {}", stem, stem_path.display());
            }
        }
    }

    Ok(())
}

fn resolve_music_track(
    input: &Path,
    music: &std::collections::HashMap<String, MusicDefinition>,
    requested: Option<&str>,
) -> Result<String> {
    if let Some(name) = requested {
        let key = name.to_lowercase();
        if music.contains_key(&key) {
            return Ok(key);
        }
        let mut available: Vec<_> = music.keys().cloned().collect();
        available.sort();
        bail!(
            "Music track '{name}' not found in {}. Available tracks: {}",
            input.display(),
            if available.is_empty() {
                "(none)".to_string()
            } else {
                available.join(", ")
            }
        );
    }

    let mut available: Vec<_> = music.keys().cloned().collect();
    available.sort();
    match available.len() {
        0 => bail!("No @Music definitions found in {}", input.display()),
        1 => Ok(available.remove(0)),
        _ => bail!(
            "Multiple @Music tracks found in {} ({}). Pass --track <NAME> to select one.",
            input.display(),
            available.join(", ")
        ),
    }
}

fn beats_per_bar(time_signature: Option<&str>) -> f64 {
    let Some(sig) = time_signature else {
        return 4.0;
    };
    let Some((num, den)) = sig.trim().split_once('/') else {
        return 4.0;
    };
    let Ok(n) = num.trim().parse::<f64>() else {
        return 4.0;
    };
    let Ok(d) = den.trim().parse::<f64>() else {
        return 4.0;
    };
    if n > 0.0 && d > 0.0 {
        n * (4.0 / d)
    } else {
        4.0
    }
}

fn music_total_bars(def: &MusicDefinition) -> f64 {
    if !def.arrangement.is_empty() && !def.sections.is_empty() {
        let sum: f64 = def
            .arrangement
            .iter()
            .map(|cue| match cue {
                MusicCue::Section(name) => def.sections.get(name).map_or(0.0, |s| s.bars),
                MusicCue::Repeat { section, repeat } => {
                    def.sections.get(section).map_or(0.0, |s| s.bars) * repeat.max(0.0)
                }
            })
            .sum();
        if sum > 0.0 {
            return sum;
        }
    }
    def.bars.map_or(4.0, |b| b as f64)
}

fn music_cycle_duration_sec(def: &MusicDefinition, tempo_override: Option<f64>) -> f64 {
    let tempo = tempo_override.unwrap_or(def.tempo).max(1.0);
    let bars = music_total_bars(def);
    let bpb = beats_per_bar(def.time_signature.as_deref());
    bars * bpb * (60.0 / tempo)
}

fn compute_exact_samples(
    duration_arg: Option<f64>,
    frames_arg: Option<u64>,
    fps: f64,
    sample_rate: u32,
    natural_sec: f64,
    tail_sec: f64,
) -> usize {
    let seconds = if let Some(frames) = frames_arg {
        frames as f64 / fps
    } else if let Some(dur) = duration_arg {
        dur
    } else {
        natural_sec + tail_sec
    };
    (seconds * f64::from(sample_rate)).round().max(1.0) as usize
}

fn stem_names(def: &MusicDefinition) -> Vec<String> {
    let mut names = BTreeSet::new();
    if def.lead.is_some() {
        names.insert("lead".to_string());
    }
    if def.bass.is_some() {
        names.insert("bass".to_string());
    }
    if def.drums.is_some() {
        names.insert("drums".to_string());
    }
    for key in def.tracks.keys() {
        names.insert(key.clone());
    }
    for section in def.sections.values() {
        for key in section.tracks.keys() {
            names.insert(key.clone());
        }
    }
    names.into_iter().collect()
}

fn isolate_stem(def: &MusicDefinition, stem: &str) -> MusicDefinition {
    let mut isolated = def.clone();
    if stem != "lead" {
        isolated.lead = None;
    }
    if stem != "bass" {
        isolated.bass = None;
    }
    if stem != "drums" {
        isolated.drums = None;
    }
    isolated.tracks.retain(|k, _| k == stem);
    for section in isolated.sections.values_mut() {
        section.tracks.retain(|k, _| k == stem);
    }
    isolated
}

fn install_offline_audio(
    context: &JsContext,
    bridge: &Bridge,
    assets: &serde_json::Value,
) -> Result<()> {
    bridge.install(context, NATIVE_AUDIO_JS)?;
    context.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(GUPPIE_AUDIO_JS)
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        let config = serde_json::to_string(assets)?;
        ctx.eval::<(), _>(format!("__RuneGuppieAudio.install({config})"))
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        Ok(())
    })
}

fn advance_samples(
    context: &JsContext,
    mixer: &mut Mixer,
    total_samples: usize,
    stop_at_samples: Option<usize>,
) -> Result<Vec<f32>> {
    let mut samples = Vec::with_capacity(total_samples);
    let mut stopped = false;
    while samples.len() < total_samples {
        if let Some(stop_at) = stop_at_samples {
            if !stopped && samples.len() >= stop_at {
                context.with(|ctx| -> Result<()> {
                    ctx.eval::<(), _>("__RuneGuppieAudio.stopMusic()")
                        .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))
                })?;
                stopped = true;
            }
        }
        context.with(|ctx| -> Result<()> {
            ctx.eval::<(), _>("__RuneNativeAudio.pump()")
                .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))
        })?;
        mixer.commands();
        let remaining = total_samples - samples.len();
        let step_cap = stop_at_samples
            .filter(|_| !stopped)
            .map(|stop_at| stop_at.saturating_sub(samples.len()).max(1))
            .unwrap_or(remaining);
        let frames = remaining.min(step_cap).min(256);
        samples.extend((0..frames).map(|_| mixer.sample()));
        mixer.publish_clock();
    }
    Ok(samples)
}

fn render_music_samples(
    assets: &serde_json::Value,
    track_key: &str,
    sample_rate: u32,
    total_samples: usize,
    start_beat: f64,
    tempo_override: Option<f64>,
    stop_at_samples: Option<usize>,
) -> Result<Vec<f32>> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(64 * 1024 * 1024);
    runtime.set_max_stack_size(1024 * 1024);
    let context = JsContext::full(&runtime)?;
    let (mut mixer, bridge) = Mixer::new(sample_rate);
    install_offline_audio(&context, &bridge, assets)?;

    let name_json = serde_json::to_string(track_key)?;
    context.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(format!("__RuneGuppieAudio.playMusic({name_json}, {start_beat:?}, 0)"))
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        if let Some(tempo) = tempo_override {
            ctx.eval::<(), _>(format!("__RuneGuppieAudio.setMusicTempo({tempo:?})"))
                .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        }
        Ok(())
    })?;

    let samples = advance_samples(&context, &mut mixer, total_samples, stop_at_samples)?;
    let dropped = bridge.stats.dropped.load(std::sync::atomic::Ordering::Relaxed);
    if dropped > 0 {
        eprintln!("Warning: {dropped} audio voice(s) dropped during render");
    }
    Ok(samples)
}

fn render_sound_samples(
    assets: &serde_json::Value,
    sound_key: &str,
    sample_rate: u32,
    total_samples: usize,
) -> Result<Vec<f32>> {
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(64 * 1024 * 1024);
    runtime.set_max_stack_size(1024 * 1024);
    let context = JsContext::full(&runtime)?;
    let (mut mixer, bridge) = Mixer::new(sample_rate);
    install_offline_audio(&context, &bridge, assets)?;

    let name_json = serde_json::to_string(sound_key)?;
    context.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(format!("__RuneGuppieAudio.playSound({name_json})"))
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))
    })?;

    advance_samples(&context, &mut mixer, total_samples, None)
}

fn apply_gain_and_normalize(samples: &mut [f32], gain: f64, normalize: bool) -> f64 {
    let mut scale = gain;
    if normalize {
        let peak = samples
            .iter()
            .fold(0.0_f32, |acc, s| acc.max(s.abs()));
        if peak > 1e-7 {
            // -3.5 dBFS target ceiling leaves safe headroom for AAC encoding and DACs.
            scale *= 0.6683439175686146 / f64::from(peak);
        }
    }
    if (scale - 1.0).abs() > 1e-9 {
        let s32 = scale as f32;
        for sample in samples.iter_mut() {
            *sample = (*sample * s32).clamp(-1.0, 1.0);
        }
    }
    scale
}

pub(crate) fn write_wav16(
    path: &Path,
    mono_samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<()> {
    write_audio_output(
        &path.to_string_lossy(),
        mono_samples,
        sample_rate,
        channels,
        OutputFormat::Wav16,
    )
}

fn write_audio_output(
    output_arg: &str,
    mono_samples: &[f32],
    sample_rate: u32,
    channels: u16,
    format: OutputFormat,
) -> Result<()> {
    if output_arg == "-" {
        let stdout = io::stdout();
        let mut writer = BufWriter::new(stdout.lock());
        return write_encoded(&mut writer, mono_samples, sample_rate, channels, format);
    }
    let path = Path::new(output_arg);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    let file = File::create(path)
        .with_context(|| format!("Failed to create output file {}", path.display()))?;
    let mut writer = BufWriter::new(file);
    write_encoded(&mut writer, mono_samples, sample_rate, channels, format)
}

fn write_encoded<W: Write>(
    writer: &mut W,
    mono_samples: &[f32],
    sample_rate: u32,
    channels: u16,
    format: OutputFormat,
) -> Result<()> {
    match format {
        OutputFormat::Wav16 => {
            let bytes_per_sample: u16 = 2;
            let data_bytes = (mono_samples.len() as u64)
                .checked_mul(u64::from(channels))
                .and_then(|n| n.checked_mul(u64::from(bytes_per_sample)))
                .context("Audio buffer exceeds WAV size limit")?;
            let data_len = u32::try_from(data_bytes).context("WAV data exceeds 4 GiB limit")?;
            write_wav_header(writer, 1, channels, sample_rate, 16, data_len)?;
            for &sample in mono_samples {
                let clamped = sample.clamp(-1.0, 1.0);
                let pcm = (clamped * 32767.0).round() as i16;
                let bytes = pcm.to_le_bytes();
                for _ in 0..channels {
                    writer.write_all(&bytes)?;
                }
            }
        }
        OutputFormat::Wav32 => {
            let bytes_per_sample: u16 = 4;
            let data_bytes = (mono_samples.len() as u64)
                .checked_mul(u64::from(channels))
                .and_then(|n| n.checked_mul(u64::from(bytes_per_sample)))
                .context("Audio buffer exceeds WAV size limit")?;
            let data_len = u32::try_from(data_bytes).context("WAV data exceeds 4 GiB limit")?;
            write_wav_header(writer, 3, channels, sample_rate, 32, data_len)?;
            for &sample in mono_samples {
                let bytes = sample.clamp(-1.0, 1.0).to_le_bytes();
                for _ in 0..channels {
                    writer.write_all(&bytes)?;
                }
            }
        }
        OutputFormat::RawS16Le => {
            for &sample in mono_samples {
                let pcm = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                let bytes = pcm.to_le_bytes();
                for _ in 0..channels {
                    writer.write_all(&bytes)?;
                }
            }
        }
        OutputFormat::RawF32Le => {
            for &sample in mono_samples {
                let bytes = sample.clamp(-1.0, 1.0).to_le_bytes();
                for _ in 0..channels {
                    writer.write_all(&bytes)?;
                }
            }
        }
    }
    writer.flush()?;
    Ok(())
}

fn write_wav_header<W: Write>(
    writer: &mut W,
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data_len: u32,
) -> Result<()> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let riff_size = 36u32
        .checked_add(data_len)
        .context("WAV file exceeds 4 GiB RIFF limit")?;

    writer.write_all(b"RIFF")?;
    writer.write_all(&riff_size.to_le_bytes())?;
    writer.write_all(b"WAVE")?;
    writer.write_all(b"fmt ")?;
    writer.write_all(&16u32.to_le_bytes())?;
    writer.write_all(&audio_format.to_le_bytes())?;
    writer.write_all(&channels.to_le_bytes())?;
    writer.write_all(&sample_rate.to_le_bytes())?;
    writer.write_all(&byte_rate.to_le_bytes())?;
    writer.write_all(&block_align.to_le_bytes())?;
    writer.write_all(&bits_per_sample.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&data_len.to_le_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pong_theme_renders_deterministically_with_exact_frame_lock() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/games/guppie/pong/pong-music.rune");
        let document = load_rune_document_from_path(&path).unwrap();
        let (sounds, music) = parse_audio_definitions(&document).unwrap();
        assert!(music.contains_key("pong_theme"));

        let samples_exact = compute_exact_samples(None, Some(120), 60.0, 48_000, 32.0, 0.0);
        assert_eq!(samples_exact, 96_000);

        let assets = serde_json::json!({ "sounds": sounds, "music": music });
        let run1 = render_music_samples(&assets, "pong_theme", 48_000, 24_000, 0.0, None, None).unwrap();
        let run2 = render_music_samples(&assets, "pong_theme", 48_000, 24_000, 0.0, None, None).unwrap();
        assert_eq!(run1.len(), 24_000);
        assert_eq!(run1, run2, "offline render must be bit-for-bit deterministic");
        let energy: f64 = run1.iter().map(|s| f64::from(*s).powi(2)).sum();
        assert!(energy > 0.1, "expected audible Pong theme energy, got {energy}");
    }

    #[test]
    fn wav_header_and_stems_isolation_work() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/games/guppie/pong/pong-music.rune");
        let document = load_rune_document_from_path(&path).unwrap();
        let (_, music) = parse_audio_definitions(&document).unwrap();
        let theme = &music["pong_theme"];
        assert_eq!(stem_names(theme), vec!["bass", "chords", "lead"]);

        let lead_only = isolate_stem(theme, "lead");
        assert!(lead_only.lead.is_some());
        assert!(lead_only.bass.is_none());
        assert!(lead_only.tracks.is_empty());

        let mut buf = Vec::new();
        write_encoded(&mut buf, &[0.0, 0.5, -0.5], 48_000, 2, OutputFormat::Wav16).unwrap();
        assert_eq!(&buf[0..4], b"RIFF");
        assert_eq!(&buf[8..12], b"WAVE");
        assert_eq!(buf.len(), 44 + 3 * 2 * 2);
    }
}
