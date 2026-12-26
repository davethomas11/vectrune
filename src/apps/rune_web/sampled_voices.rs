//! Bounded, portable sampler & physical-modeling PCM voices (`@SampledVoice`).
//!
//! Supports both compressed MP3 / WAV audio samples (single-sample or multi-zone
//! keymaps) and built-in physical-modeling PCM buffer models (`plucked_string`,
//! `wind_reed`, `bagpipe`, `bowed_string`, `horn`) shared across browser Web Audio
//! and native PCM playback.

use super::{
    ast::MusicDefinition,
    audio_effects::AudioEffects,
    parser::ParseError,
    voices::{
        bounded, envelope_valid, filter_valid, json, voice_effects, VoiceEffects, VoiceEnvelope,
        VoiceFilter, VoiceVibrato,
    },
};
use crate::rune_ast::{RuneDocument, Value};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

const MAX_SAMPLE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SAMPLED_VOICES: usize = 64;
const MAX_ZONES_PER_VOICE: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PcmStep {
    Harmonics {
        weights: Vec<f64>,
        ratio: f64,
        level: f64,
        attack: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cutoff: Option<f64>,
    },
    Pluck {
        brightness: f64,
        damping: f64,
        pick: f64,
        level: f64,
    },
    Chiff {
        freq: f64,
        q: f64,
        decay: f64,
        level: f64,
    },
    Air {
        freq: f64,
        q: f64,
        level: f64,
        attack: f64,
    },
    Formant {
        kind: String,
        freq: f64,
        q: f64,
        gain: f64,
    },
    Body {
        freq: f64,
        q: f64,
        mix: f64,
    },
    Filter {
        kind: String,
        cutoff: f64,
        q: f64,
    },
    Normalize {
        peak: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PcmDefinition {
    pub root_hz: f64,
    pub duration: f64,
    pub steps: Vec<PcmStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleSource {
    /// Embedded compressed MP3 or WAV bytes (decoded via Web Audio `decodeAudioData`
    /// in browsers or Rust `decode_encoded_sample` on native).
    Encoded {
        format: String,
        data_base64: String,
    },
    /// Built-in physical-modeling PCM preset synthesized at load time.
    Procedural {
        model: String,
        duration: f64,
        brightness: f64,
        damping: f64,
        breath: f64,
        body: f64,
        drone: f64,
    },
    /// Declarative `@PCM/<name>` synthesis recipe authored in Rune.
    Pcm {
        duration: f64,
        steps: Vec<PcmStep>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SampledZone {
    pub root_hz: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_end: Option<f64>,
    pub gain: f64,
    pub tuning: f64,
    pub source: SampleSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SampledVoiceDefinition {
    pub volume: f64,
    pub envelope: VoiceEnvelope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<VoiceFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VoiceVibrato>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<VoiceEffects>,
    pub zones: Vec<SampledZone>,
}

fn error(message: impl Into<String>) -> ParseError {
    ParseError(message.into())
}

/// Convert a note name (e.g. `D4`, `F#3`, `Bb5`) or numeric Hz string to Hz.
pub fn parse_pitch_hz(raw: &str, label: &str) -> Result<f64, ParseError> {
    let text = raw.trim().trim_matches('"');
    if let Ok(hz) = text.parse::<f64>() {
        bounded(hz, 16.0, 16000.0, label)?;
        return Ok(hz);
    }
    let bytes = text.as_bytes();
    if bytes.len() < 2 || bytes.len() > 4 {
        return Err(error(format!("Invalid {label} note: {text}")));
    }
    let base_semi = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return Err(error(format!("Invalid {label} note: {text}"))),
    };
    let (accidental, oct_idx) = match bytes.get(1) {
        Some(b'#') => (1, 2),
        Some(b'b') | Some(b'B') if bytes.len() >= 3 => (-1, 2),
        _ => (0, 1),
    };
    let octave: i32 = text[oct_idx..]
        .parse()
        .map_err(|_| error(format!("Invalid {label} octave in note: {text}")))?;
    if !(-1..=9).contains(&octave) {
        return Err(error(format!("Note {text} octave out of range (-1..=9)")));
    }
    let midi = (octave + 1) * 12 + base_semi + accidental;
    let hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
    bounded(hz, 16.0, 16000.0, label)?;
    Ok(hz)
}

fn pitch_from_value(value: &Value, label: &str) -> Result<f64, ParseError> {
    match value {
        Value::Number(n) => {
            bounded(*n, 16.0, 16000.0, label)?;
            Ok(*n)
        }
        Value::String(s) => parse_pitch_hz(s, label),
        _ => Err(error(format!("Invalid {label}: expected note name or Hz"))),
    }
}

/// Decode a WAV byte buffer (8/16/24-bit PCM or 32-bit float) into mono f32 samples and sample rate.
pub fn decode_wav_to_mono_f32(bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Invalid WAV header".into());
    }
    let mut offset = 12usize;
    let mut audio_format: u16 = 0;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes(
            bytes[offset + 4..offset + 8]
                .try_into()
                .map_err(|_| "Truncated WAV chunk size")?,
        ) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];
        if chunk_id == b"fmt " && payload.len() >= 16 {
            audio_format = u16::from_le_bytes([payload[0], payload[1]]);
            channels = u16::from_le_bytes([payload[2], payload[3]]);
            sample_rate = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            bits_per_sample = u16::from_le_bytes([payload[14], payload[15]]);
        } else if chunk_id == b"data" {
            data_slice = Some(payload);
        }
        offset = payload_start + chunk_size + (chunk_size & 1);
    }

    let data = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    if channels == 0 || sample_rate < 8000 || sample_rate > 192_000 {
        return Err("Unsupported WAV channel count or sample rate".into());
    }
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    if bytes_per_sample == 0 {
        return Err("Invalid WAV bits per sample".into());
    }
    let frame_bytes = bytes_per_sample * channels as usize;
    let frame_count = data.len() / frame_bytes;
    let mut out = Vec::with_capacity(frame_count);
    let ch = channels as usize;

    for frame in 0..frame_count {
        let mut sum = 0.0_f32;
        for c in 0..ch {
            let i = frame * frame_bytes + c * bytes_per_sample;
            let sample = match (audio_format, bits_per_sample) {
                (1, 8) => (data[i] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([data[i], data[i + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let raw = (data[i] as i32)
                        | ((data[i + 1] as i32) << 8)
                        | ((data[i + 2] as i8 as i32) << 16);
                    raw as f32 / 8_388_608.0
                }
                (3, 32) => f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]),
                _ => {
                    return Err(format!(
                        "Unsupported WAV format={audio_format} bits={bits_per_sample}"
                    ))
                }
            };
            sum += sample;
        }
        out.push((sum / ch as f32).clamp(-1.0, 1.0));
    }
    if out.is_empty() {
        return Err("WAV file contains no audio frames".into());
    }
    Ok((sample_rate, out))
}

/// Decode an MP3 byte buffer into mono f32 PCM samples and sample rate via Symphonia.
#[cfg(not(target_arch = "wasm32"))]
pub fn decode_mp3_to_mono_f32(bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
    use std::io::Cursor;
    use symphonia::core::{
        audio::SampleBuffer,
        codecs::{DecoderOptions, CODEC_TYPE_NULL},
        errors::Error as SymphoniaError,
        formats::FormatOptions,
        io::MediaSourceStream,
        meta::MetadataOptions,
        probe::Hint,
    };

    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Failed to probe MP3: {e}"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "MP3 contains no audio track".to_string())?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to initialize MP3 decoder: {e}"))?;

    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let mut out = Vec::new();
    let max_samples = 48_000 * 30; // 30s safety cap

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(SymphoniaError::ResetRequired) => continue,
            Err(e) => return Err(format!("MP3 read error: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("MP3 decode error: {e}")),
        };
        let spec = *decoded.spec();
        sample_rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();
        for frame in samples.chunks_exact(channels) {
            let mono: f32 = frame.iter().copied().sum::<f32>() / channels as f32;
            out.push(mono.clamp(-1.0, 1.0));
            if out.len() >= max_samples {
                break;
            }
        }
        if out.len() >= max_samples {
            break;
        }
    }
    if out.is_empty() {
        return Err("MP3 decoded zero audio frames".into());
    }
    Ok((sample_rate, out))
}

/// Decode an embedded MP3 or WAV sample (base64-encoded) into mono f32 PCM.
#[cfg(not(target_arch = "wasm32"))]
pub fn decode_encoded_sample(format: &str, data_base64: &str) -> Result<(u32, Vec<f32>), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64)
        .map_err(|e| format!("Invalid sample base64: {e}"))?;
    match format {
        "mp3" => decode_mp3_to_mono_f32(&bytes),
        "wav" => decode_wav_to_mono_f32(&bytes),
        other => Err(format!("Unsupported encoded sample format: {other}")),
    }
}

fn load_sample_file(source: &str, source_file: Option<&str>) -> Result<SampleSource, ParseError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (source, source_file);
        return Err(error(
            "File-based @SampledVoice source is not supported in browser-compiler wasm mode",
        ));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let raw_path = Path::new(source);
        let resolved = if raw_path.is_absolute() {
            raw_path.to_path_buf()
        } else if let Some(base) = source_file.and_then(|s| Path::new(s).parent()) {
            base.join(raw_path)
        } else {
            raw_path.to_path_buf()
        };
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let format = match ext.as_str() {
            "mp3" => "mp3",
            "wav" => "wav",
            _ => {
                return Err(error(format!(
                    "Unsupported @SampledVoice audio format for {source} (expected .mp3 or .wav)"
                )))
            }
        };
        let bytes = std::fs::read(&resolved).map_err(|e| {
            error(format!(
                "Failed to read @SampledVoice sample {}: {e}",
                resolved.display()
            ))
        })?;
        if bytes.is_empty() || bytes.len() > MAX_SAMPLE_BYTES {
            return Err(error(format!(
                "@SampledVoice sample {source} must be 1..={MAX_SAMPLE_BYTES} bytes"
            )));
        }
        // Validate decode at compile time so broken assets fail fast.
        match format {
            "mp3" => decode_mp3_to_mono_f32(&bytes)
                .map_err(|e| error(format!("Invalid MP3 sample {source}: {e}")))?,
            "wav" => decode_wav_to_mono_f32(&bytes)
                .map_err(|e| error(format!("Invalid WAV sample {source}: {e}")))?,
            _ => unreachable!(),
        };
        let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(SampleSource::Encoded {
            format: format.to_string(),
            data_base64,
        })
    }
}

fn validate_procedural_model(model: &str) -> Result<String, ParseError> {
    let lower = model.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "plucked_string" | "wind_reed" | "bagpipe" | "bowed_string" | "horn"
    ) {
        Ok(lower)
    } else {
        Err(error(format!(
            "Unknown @SampledVoice model: {model} (expected plucked_string, wind_reed, bagpipe, bowed_string, or horn)"
        )))
    }
}

fn validate_loop(loop_start: Option<f64>, loop_end: Option<f64>) -> Result<(), ParseError> {
    match (loop_start, loop_end) {
        (None, None) => Ok(()),
        (Some(start), Some(end)) => {
            bounded(start, 0.0, 29.0, "loop_start")?;
            bounded(end, 0.01, 30.0, "loop_end")?;
            if end <= start + 0.01 {
                return Err(error("SampledVoice loop_end must be greater than loop_start + 0.01s"));
            }
            Ok(())
        }
        _ => Err(error(
            "SampledVoice requires both loop_start and loop_end when looping is enabled",
        )),
    }
}

fn parse_pcm_step(line: &str) -> Result<PcmStep, ParseError> {
    let trimmed = line.trim();
    // Extract optional bracketed array for `harmonics [0.75, 0.92, ...]` before splitting whitespace
    let (op, rest) = trimmed
        .split_once(char::is_whitespace)
        .map(|(a, b)| (a.to_ascii_lowercase(), b.trim()))
        .unwrap_or_else(|| (trimmed.to_ascii_lowercase(), ""));

    let mut weights: Vec<f64> = Vec::new();
    let mut kv_part = rest;
    if op == "harmonics" && rest.starts_with('[') {
        let close = rest
            .find(']')
            .ok_or_else(|| error("PCM harmonics missing closing ']'"))?;
        let arr_str = &rest[1..close];
        for item in arr_str.split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let w: f64 = item
                .parse()
                .map_err(|_| error(format!("Invalid PCM harmonic weight: {item}")))?;
            bounded(w, -2.0, 2.0, "harmonic weight")?;
            weights.push(w);
        }
        if weights.is_empty() || weights.len() > 16 {
            return Err(error("PCM harmonics needs 1..=16 weights"));
        }
        kv_part = rest[close + 1..].trim();
    }

    let mut tokens = kv_part.split_whitespace().peekable();
    let mut positional: Option<String> = None;
    if matches!(op.as_str(), "formant" | "filter") {
        if let Some(&first) = tokens.peek() {
            if !first.contains('=') {
                positional = Some(tokens.next().unwrap().to_ascii_lowercase());
            }
        }
    }

    let mut attrs: HashMap<String, f64> = HashMap::new();
    let mut str_attrs: HashMap<String, String> = HashMap::new();
    for tok in tokens {
        if tok.starts_with('#') {
            break;
        }
        let (k, raw_v) = tok
            .split_once('=')
            .ok_or_else(|| error(format!("Invalid PCM step attribute: {tok}")))?;
        let k_low = k.to_ascii_lowercase();
        let v = raw_v.trim_matches('"');
        if k_low == "type" || k_low == "kind" {
            str_attrs.insert(k_low, v.to_ascii_lowercase());
        } else {
            let n: f64 = v
                .parse()
                .map_err(|_| error(format!("Invalid numeric PCM attribute {k}={v}")))?;
            attrs.insert(k_low, n);
        }
    }

    let get = |key: &str, default: f64| attrs.get(key).copied().unwrap_or(default);

    match op.as_str() {
        "harmonics" => {
            if weights.is_empty() {
                return Err(error("PCM harmonics requires a [w1, w2, ...] weight list"));
            }
            let ratio = get("ratio", 1.0);
            let level = get("level", 0.5);
            let attack = get("attack", 0.02);
            let cutoff = attrs.get("cutoff").copied();
            bounded(ratio, 0.125, 16.0, "harmonics ratio")?;
            bounded(level, 0.0, 2.0, "harmonics level")?;
            bounded(attack, 0.0, 5.0, "harmonics attack")?;
            if let Some(c) = cutoff {
                bounded(c, 40.0, 20000.0, "harmonics cutoff")?;
            }
            Ok(PcmStep::Harmonics {
                weights,
                ratio,
                level,
                attack,
                cutoff,
            })
        }
        "pluck" => {
            let brightness = get("brightness", 0.68);
            let damping = get("damping", 0.24);
            let pick = get("pick", 0.22);
            let level = get("level", 1.0);
            bounded(brightness, 0.0, 1.0, "pluck brightness")?;
            bounded(damping, 0.0, 1.0, "pluck damping")?;
            bounded(pick, 0.05, 0.95, "pluck pick")?;
            bounded(level, 0.0, 2.0, "pluck level")?;
            Ok(PcmStep::Pluck {
                brightness,
                damping,
                pick,
                level,
            })
        }
        "chiff" => {
            let freq = get("freq", 650.0);
            let q = get("q", 2.5);
            let decay = get("decay", 36.0);
            let level = get("level", 0.3);
            bounded(freq, 40.0, 16000.0, "chiff freq")?;
            bounded(q, 0.25, 12.0, "chiff q")?;
            bounded(decay, 1.0, 200.0, "chiff decay")?;
            bounded(level, 0.0, 2.0, "chiff level")?;
            Ok(PcmStep::Chiff {
                freq,
                q,
                decay,
                level,
            })
        }
        "air" => {
            let freq = get("freq", 1400.0);
            let q = get("q", 1.8);
            let level = get("level", 0.04);
            let attack = get("attack", 0.04);
            bounded(freq, 40.0, 16000.0, "air freq")?;
            bounded(q, 0.25, 12.0, "air q")?;
            bounded(level, 0.0, 1.0, "air level")?;
            bounded(attack, 0.0, 5.0, "air attack")?;
            Ok(PcmStep::Air {
                freq,
                q,
                level,
                attack,
            })
        }
        "formant" => {
            let kind = positional
                .or_else(|| str_attrs.get("type").cloned())
                .or_else(|| str_attrs.get("kind").cloned())
                .unwrap_or_else(|| "peaking".to_string());
            if !matches!(kind.as_str(), "peaking" | "bandpass") {
                return Err(error(format!(
                    "PCM formant type must be peaking or bandpass, got {kind}"
                )));
            }
            let freq = get("freq", 1000.0);
            let q = get("q", 2.0);
            let gain = get("gain", 4.0);
            bounded(freq, 40.0, 16000.0, "formant freq")?;
            bounded(q, 0.25, 12.0, "formant q")?;
            bounded(gain, -18.0, 18.0, "formant gain")?;
            Ok(PcmStep::Formant {
                kind,
                freq,
                q,
                gain,
            })
        }
        "body" => {
            let freq = get("freq", 220.0);
            let q = get("q", 2.2);
            let mix = get("mix", 0.35);
            bounded(freq, 40.0, 8000.0, "body freq")?;
            bounded(q, 0.25, 12.0, "body q")?;
            bounded(mix, 0.0, 1.0, "body mix")?;
            Ok(PcmStep::Body { freq, q, mix })
        }
        "filter" => {
            let kind = positional
                .or_else(|| str_attrs.get("type").cloned())
                .or_else(|| str_attrs.get("kind").cloned())
                .unwrap_or_else(|| "lowpass".to_string());
            if !matches!(kind.as_str(), "lowpass" | "bandpass") {
                return Err(error(format!(
                    "PCM filter type must be lowpass or bandpass, got {kind}"
                )));
            }
            let cutoff = get("cutoff", get("freq", 3200.0));
            let q = get("q", 0.7);
            bounded(cutoff, 40.0, 20000.0, "filter cutoff")?;
            bounded(q, 0.25, 12.0, "filter q")?;
            Ok(PcmStep::Filter { kind, cutoff, q })
        }
        "normalize" => {
            let peak = get("peak", 0.85);
            bounded(peak, 0.05, 0.98, "normalize peak")?;
            Ok(PcmStep::Normalize { peak })
        }
        _ => Err(error(format!("Unknown @PCM step: {op}"))),
    }
}

pub(crate) fn parse_pcm_sections(
    doc: &RuneDocument,
) -> Result<HashMap<String, PcmDefinition>, ParseError> {
    let mut pcms = HashMap::new();
    for section in &doc.sections {
        if !section
            .path
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("PCM"))
        {
            continue;
        }
        if section.path.len() < 2 {
            return Err(error("Expected @PCM/<name>"));
        }
        let name = section.path[1..].join("/").to_lowercase();
        for key in section.kv.keys() {
            if !matches!(key.as_str(), "root" | "duration") {
                return Err(error(format!("Unknown PCM {name} property: {key}")));
            }
        }
        if section.series.keys().any(|k| k != "steps") {
            return Err(error(format!("PCM {name} only supports a steps: block")));
        }
        let root_hz = section
            .kv
            .get("root")
            .map(|v| pitch_from_value(v, "root"))
            .transpose()?
            .unwrap_or(293.6648);
        let duration: f64 = section
            .kv
            .get("duration")
            .map(|v| json(v, "duration"))
            .transpose()?
            .unwrap_or(1.5);
        bounded(duration, 0.15, 8.0, "duration")?;
        let mut steps = Vec::new();
        for value in section.series.get("steps").into_iter().flatten() {
            let line = value
                .as_str()
                .ok_or_else(|| error("PCM steps must be text instructions"))?
                .trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            steps.push(parse_pcm_step(line)?);
        }
        if steps.is_empty() || steps.len() > 24 {
            return Err(error(format!("PCM {name} needs 1..=24 steps")));
        }
        if pcms
            .insert(
                name.clone(),
                PcmDefinition {
                    root_hz,
                    duration,
                    steps,
                },
            )
            .is_some()
        {
            return Err(error(format!("Duplicate PCM: {name}")));
        }
        if pcms.len() > 64 {
            return Err(error("At most 64 @PCM declarations are supported"));
        }
    }
    Ok(pcms)
}

fn parse_zone_line(
    line: &str,
    source_file: Option<&str>,
    pcms: &HashMap<String, PcmDefinition>,
) -> Result<SampledZone, ParseError> {
    let mut parts = line.split_whitespace();
    let head = parts
        .next()
        .ok_or_else(|| error("SampledVoice zone cannot be empty"))?;
    if !head.eq_ignore_ascii_case("zone") {
        return Err(error(format!("Expected 'zone ...', got '{head}'")));
    }
    let mut source_path: Option<String> = None;
    let mut model_name: Option<String> = None;
    let mut pcm_name: Option<String> = None;
    let mut root_hz: Option<f64> = None;
    let mut low_hz: Option<f64> = None;
    let mut high_hz: Option<f64> = None;
    let mut loop_start: Option<f64> = None;
    let mut loop_end: Option<f64> = None;
    let mut gain: f64 = 1.0;
    let mut tuning: f64 = 0.0;
    let mut duration: f64 = 2.0;
    let mut brightness: f64 = 0.65;
    let mut damping: f64 = 0.3;
    let mut breath: f64 = 0.14;
    let mut body: f64 = 0.5;
    let mut drone: f64 = 0.35;

    for token in parts {
        let (key, raw_val) = token
            .split_once('=')
            .ok_or_else(|| error(format!("Invalid zone attribute: {token}")))?;
        let val = raw_val.trim_matches('"');
        let parse_f64 = |label: &str| {
            val.parse::<f64>()
                .map_err(|_| error(format!("Invalid zone {label}: {val}")))
        };
        match key {
            "source" => source_path = Some(val.to_string()),
            "model" => model_name = Some(validate_procedural_model(val)?),
            "pcm" => pcm_name = Some(val.to_ascii_lowercase()),
            "root" => root_hz = Some(parse_pitch_hz(val, "zone root")?),
            "low" => low_hz = Some(parse_pitch_hz(val, "zone low")?),
            "high" => high_hz = Some(parse_pitch_hz(val, "zone high")?),
            "loop_start" => loop_start = Some(parse_f64("loop_start")?),
            "loop_end" => loop_end = Some(parse_f64("loop_end")?),
            "gain" => gain = parse_f64("gain")?,
            "tuning" => tuning = parse_f64("tuning")?,
            "duration" => duration = parse_f64("duration")?,
            "brightness" => brightness = parse_f64("brightness")?,
            "damping" => damping = parse_f64("damping")?,
            "breath" => breath = parse_f64("breath")?,
            "body" => body = parse_f64("body")?,
            "drone" => drone = parse_f64("drone")?,
            _ => return Err(error(format!("Unknown zone attribute: {key}"))),
        }
    }
    bounded(gain, 0.0, 2.0, "zone gain")?;
    bounded(tuning, -1200.0, 1200.0, "zone tuning")?;
    validate_loop(loop_start, loop_end)?;
    if let (Some(low), Some(high)) = (low_hz, high_hz) {
        if low > high {
            return Err(error("SampledVoice zone low pitch must be <= high pitch"));
        }
    }
    let (source, default_root) = match (source_path, model_name, pcm_name) {
        (Some(path), None, None) => (load_sample_file(&path, source_file)?, 293.6648),
        (None, Some(model), None) => {
            bounded(duration, 0.15, 8.0, "duration")?;
            bounded(brightness, 0.0, 1.0, "brightness")?;
            bounded(damping, 0.0, 1.0, "damping")?;
            bounded(breath, 0.0, 1.0, "breath")?;
            bounded(body, 0.0, 1.0, "body")?;
            bounded(drone, 0.0, 1.0, "drone")?;
            (
                SampleSource::Procedural {
                    model,
                    duration,
                    brightness,
                    damping,
                    breath,
                    body,
                    drone,
                },
                293.6648,
            )
        }
        (None, None, Some(pname)) => {
            let def = pcms
                .get(&pname)
                .ok_or_else(|| error(format!("Unknown @PCM: {pname}")))?;
            (
                SampleSource::Pcm {
                    duration: def.duration,
                    steps: def.steps.clone(),
                },
                def.root_hz,
            )
        }
        (None, None, None) => {
            return Err(error("SampledVoice zone needs source=, model=, or pcm="))
        }
        _ => {
            return Err(error(
                "SampledVoice zone may specify only one of source=, model=, or pcm=",
            ))
        }
    };
    Ok(SampledZone {
        root_hz: root_hz.unwrap_or(default_root),
        low_hz,
        high_hz,
        loop_start,
        loop_end,
        gain,
        tuning,
        source,
    })
}

pub(crate) fn parse_sampled_voice_sections(
    doc: &RuneDocument,
    racks: &AudioEffects,
) -> Result<HashMap<String, SampledVoiceDefinition>, ParseError> {
    let pcms = parse_pcm_sections(doc)?;
    let mut voices = HashMap::new();
    for section in &doc.sections {
        if !section
            .path
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("SampledVoice"))
        {
            continue;
        }
        if section.path.len() < 2 {
            return Err(error("Expected @SampledVoice/<name>"));
        }
        let name = section.path[1..].join("/").to_lowercase();
        for key in section.kv.keys() {
            if !matches!(
                key.as_str(),
                "source"
                    | "model"
                    | "pcm"
                    | "root"
                    | "duration"
                    | "brightness"
                    | "damping"
                    | "breath"
                    | "body"
                    | "drone"
                    | "loop_start"
                    | "loop_end"
                    | "tuning"
                    | "volume"
                    | "envelope"
                    | "filter"
                    | "vibrato"
                    | "effects"
            ) {
                return Err(error(format!(
                    "Unknown SampledVoice {name} property: {key}"
                )));
            }
        }
        if section.series.keys().any(|key| key != "zones") {
            return Err(error(format!(
                "SampledVoice {name} only supports a zones: block"
            )));
        }

        let volume: f64 = section
            .kv
            .get("volume")
            .map(|v| json(v, "volume"))
            .transpose()?
            .unwrap_or(0.30);
        let envelope: VoiceEnvelope = section
            .kv
            .get("envelope")
            .map(|v| json(v, "envelope"))
            .transpose()?
            .unwrap_or(VoiceEnvelope {
                attack: 0.008,
                decay: 0.12,
                sustain: 0.85,
                release: 0.18,
            });
        let filter: Option<VoiceFilter> = section
            .kv
            .get("filter")
            .map(|v| json(v, "filter"))
            .transpose()?;
        let vibrato: Option<VoiceVibrato> = section
            .kv
            .get("vibrato")
            .map(|v| json(v, "vibrato"))
            .transpose()?;
        let effects: Option<VoiceEffects> = section
            .kv
            .get("effects")
            .map(|v| voice_effects(v, racks))
            .transpose()?;

        bounded(volume, 0.0, 0.5, "volume")?;
        envelope_valid(&envelope)?;
        if let Some(f) = &filter {
            filter_valid(f)?;
        }
        if let Some(v) = &vibrato {
            bounded(v.rate, 0.1, 12.0, "vibrato rate")?;
            bounded(v.depth, 0.0, 50.0, "vibrato depth")?;
            bounded(v.delay, 0.0, 10.0, "vibrato delay")?;
            bounded(v.attack, 0.0, 5.0, "vibrato attack")?;
        }

        let mut zones = Vec::new();
        if let Some(lines) = section.series.get("zones") {
            if section.kv.contains_key("source")
                || section.kv.contains_key("model")
                || section.kv.contains_key("pcm")
            {
                return Err(error(format!(
                    "SampledVoice {name} cannot mix top-level source/model/pcm with zones:"
                )));
            }
            for value in lines {
                let line = value
                    .as_str()
                    .ok_or_else(|| error("SampledVoice zones must be text lines"))?
                    .trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                zones.push(parse_zone_line(line, section.source_file.as_deref(), &pcms)?);
            }
        } else {
            let explicit_root = section
                .kv
                .get("root")
                .map(|v| pitch_from_value(v, "root"))
                .transpose()?;
            let loop_start: Option<f64> = section
                .kv
                .get("loop_start")
                .map(|v| json(v, "loop_start"))
                .transpose()?;
            let loop_end: Option<f64> = section
                .kv
                .get("loop_end")
                .map(|v| json(v, "loop_end"))
                .transpose()?;
            let tuning: f64 = section
                .kv
                .get("tuning")
                .map(|v| json(v, "tuning"))
                .transpose()?
                .unwrap_or(0.0);
            bounded(tuning, -1200.0, 1200.0, "tuning")?;
            validate_loop(loop_start, loop_end)?;

            let source_path = section
                .kv
                .get("source")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let model_name = section
                .kv
                .get("model")
                .and_then(Value::as_str)
                .map(validate_procedural_model)
                .transpose()?;
            let pcm_name = section
                .kv
                .get("pcm")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase());

            let (source, default_root) = match (source_path, model_name, pcm_name) {
                (Some(path), None, None) => {
                    (load_sample_file(&path, section.source_file.as_deref())?, 293.6648)
                }
                (None, Some(model), None) => {
                    let duration: f64 = section
                        .kv
                        .get("duration")
                        .map(|v| json(v, "duration"))
                        .transpose()?
                        .unwrap_or(2.0);
                    let brightness: f64 = section
                        .kv
                        .get("brightness")
                        .map(|v| json(v, "brightness"))
                        .transpose()?
                        .unwrap_or(0.65);
                    let damping: f64 = section
                        .kv
                        .get("damping")
                        .map(|v| json(v, "damping"))
                        .transpose()?
                        .unwrap_or(0.30);
                    let breath: f64 = section
                        .kv
                        .get("breath")
                        .map(|v| json(v, "breath"))
                        .transpose()?
                        .unwrap_or(0.14);
                    let body: f64 = section
                        .kv
                        .get("body")
                        .map(|v| json(v, "body"))
                        .transpose()?
                        .unwrap_or(0.50);
                    let drone: f64 = section
                        .kv
                        .get("drone")
                        .map(|v| json(v, "drone"))
                        .transpose()?
                        .unwrap_or(0.35);
                    bounded(duration, 0.15, 8.0, "duration")?;
                    bounded(brightness, 0.0, 1.0, "brightness")?;
                    bounded(damping, 0.0, 1.0, "damping")?;
                    bounded(breath, 0.0, 1.0, "breath")?;
                    bounded(body, 0.0, 1.0, "body")?;
                    bounded(drone, 0.0, 1.0, "drone")?;
                    (
                        SampleSource::Procedural {
                            model,
                            duration,
                            brightness,
                            damping,
                            breath,
                            body,
                            drone,
                        },
                        293.6648,
                    )
                }
                (None, None, Some(pname)) => {
                    let def = pcms
                        .get(&pname)
                        .ok_or_else(|| error(format!("SampledVoice {name}: unknown @PCM {pname}")))?;
                    (
                        SampleSource::Pcm {
                            duration: def.duration,
                            steps: def.steps.clone(),
                        },
                        def.root_hz,
                    )
                }
                (None, None, None) => {
                    return Err(error(format!(
                        "SampledVoice {name} needs source, model, pcm, or zones:"
                    )))
                }
                _ => {
                    return Err(error(format!(
                        "SampledVoice {name} may specify only one of source, model, or pcm"
                    )))
                }
            };
            zones.push(SampledZone {
                root_hz: explicit_root.unwrap_or(default_root),
                low_hz: None,
                high_hz: None,
                loop_start,
                loop_end,
                gain: 1.0,
                tuning,
                source,
            });
        }

        if zones.is_empty() || zones.len() > MAX_ZONES_PER_VOICE {
            return Err(error(format!(
                "SampledVoice {name} needs 1..={MAX_ZONES_PER_VOICE} zones"
            )));
        }

        let def = SampledVoiceDefinition {
            volume,
            envelope,
            filter,
            vibrato,
            effects,
            zones,
        };
        if voices.insert(name.clone(), def).is_some() {
            return Err(error(format!("Duplicate SampledVoice: {name}")));
        }
        if voices.len() > MAX_SAMPLED_VOICES {
            return Err(error(format!(
                "At most {MAX_SAMPLED_VOICES} SampledVoices may be declared"
            )));
        }
    }
    Ok(voices)
}

pub(crate) fn resolve_music_sampled_voices(
    music: &mut MusicDefinition,
    sampled: &HashMap<String, SampledVoiceDefinition>,
) -> Result<(), ParseError> {
    for instrument in music.instruments.values_mut() {
        if let Some(name) = instrument.strip_prefix("sample:") {
            let name = name.to_lowercase();
            let voice = sampled
                .get(&name)
                .ok_or_else(|| error(format!("Unknown sampled voice: {name}")))?;
            music.sampled_voices.insert(name.clone(), voice.clone());
            *instrument = format!("sample:{name}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pitch_names_and_hz() {
        assert!((parse_pitch_hz("A4", "root").unwrap() - 440.0).abs() < 0.01);
        assert!((parse_pitch_hz("D4", "root").unwrap() - 293.665).abs() < 0.05);
        assert!((parse_pitch_hz("F#3", "root").unwrap() - 185.0).abs() < 0.05);
        assert!((parse_pitch_hz("Bb4", "root").unwrap() - 466.16).abs() < 0.05);
        assert!((parse_pitch_hz("220", "root").unwrap() - 220.0).abs() < 0.01);
    }

    #[test]
    fn decodes_16bit_mono_wav() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + 8u32).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&(44100u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8u32.to_le_bytes());
        for s in [0i16, 16384, -16384, 32767] {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let (rate, pcm) = decode_wav_to_mono_f32(&wav).unwrap();
        assert_eq!(rate, 44100);
        assert_eq!(pcm.len(), 4);
        assert!((pcm[1] - 0.5).abs() < 0.001);
        assert!((pcm[2] + 0.5).abs() < 0.001);
    }

    #[test]
    fn parses_procedural_sampled_voices_and_resolves_music() {
        let src = r#"
@SampledVoice/highland_bagpipes
model = "bagpipe"
root = "D4"
duration = 2.0
brightness = 0.78
drone = 0.42
loop_start = 0.4
loop_end = 1.8
volume = 0.28

@SampledVoice/medieval_lute
model = "plucked_string"
root = "D4"
duration = 2.0
brightness = 0.7
damping = 0.25
body = 0.6
volume = 0.32

@Music/highland
tempo = 112
bars = 2
instruments = {"lead":"sample:highland_bagpipes","chords":"sample:medieval_lute"}
lead:
    D4:4 E4:4 F#4:4 A4:4
chords:
    D3:2 A3:2
"#;
        let doc = crate::rune_parser::parse_rune(src).unwrap();
        let racks = crate::apps::rune_web::audio_effects::parse_audio_effects(&doc).unwrap();
        let sampled = parse_sampled_voice_sections(&doc, &racks).unwrap();
        let music_sec = doc
            .sections
            .iter()
            .find(|s| s.path.first().is_some_and(|p| p == "Music"))
            .unwrap();
        let mut track = crate::apps::rune_web::parser::parse_music_section(music_sec, &racks).unwrap();
        resolve_music_sampled_voices(&mut track, &sampled).unwrap();
        assert_eq!(track.sampled_voices.len(), 2);
        assert!(track.sampled_voices.contains_key("highland_bagpipes"));
        assert!(track.sampled_voices.contains_key("medieval_lute"));
    }
}
