//! Shared-synth voice bridge and bounded native PCM mixer.
//! QuickJS runs on the window thread. The audio callback only consumes voice data.
#![cfg_attr(not(feature = "native-audio"), allow(dead_code))]
use anyhow::Context as _;
use anyhow::Result;
use crossbeam_queue::ArrayQueue;
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};

use super::tone::{Tone, Wave};

mod output;
pub use output::Output;

const MAX_VOICES: usize = 128;

fn decode_base64_inline(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("Invalid base64 character".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn decode_encoded_inline(format: &str, data_base64: &str) -> Result<(u32, Vec<f32>), String> {
    let bytes = decode_base64_inline(data_base64)?;
    if format != "wav" {
        return Err(format!(
            "Standalone native audio currently supports inline WAV and @PCM samples (got {format})"
        ));
    }
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Invalid WAV header".into());
    }
    let mut offset = 12usize;
    let (mut fmt, mut ch, mut rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut data: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let start = offset + 8;
        let end = start.saturating_add(size).min(bytes.len());
        let payload = &bytes[start..end];
        if id == b"fmt " && payload.len() >= 16 {
            fmt = u16::from_le_bytes([payload[0], payload[1]]);
            ch = u16::from_le_bytes([payload[2], payload[3]]);
            rate = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            bits = u16::from_le_bytes([payload[14], payload[15]]);
        } else if id == b"data" {
            data = Some(payload);
        }
        offset = start + size + (size & 1);
    }
    let data = data.ok_or_else(|| "WAV missing data chunk".to_string())?;
    if ch == 0 || rate < 8000 || bits == 0 {
        return Err("Unsupported WAV format".into());
    }
    let bps = (bits / 8) as usize;
    let frame_bytes = bps * ch as usize;
    let frames = data.len() / frame_bytes;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut sum = 0.0_f32;
        for c in 0..ch as usize {
            let i = f * frame_bytes + c * bps;
            sum += match (fmt, bits) {
                (1, 8) => (data[i] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([data[i], data[i + 1]]) as f32 / 32768.0,
                (3, 32) => f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]),
                _ => return Err(format!("Unsupported WAV fmt={fmt} bits={bits}")),
            };
        }
        out.push((sum / ch as f32).clamp(-1.0, 1.0));
    }
    Ok((rate, out))
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Ramp {
    Set,
    Linear,
    Exponential,
}
#[derive(Clone, Debug, Deserialize)]
struct Event {
    time: f64,
    value: f64,
    ramp: Ramp,
}
#[derive(Clone, Debug, Deserialize)]
struct Envelope {
    initial: f64,
    events: Vec<Event>,
}
impl Envelope {
    fn at(&self, time: f64) -> f64 {
        let (mut at, mut value) = (0.0, self.initial);
        for event in &self.events {
            if time < event.time {
                let fraction = ((time - at) / (event.time - at).max(1e-9)).clamp(0.0, 1.0);
                return match event.ramp {
                    Ramp::Set => value,
                    Ramp::Linear => value + (event.value - value) * fraction,
                    Ramp::Exponential if value > 0.0 && event.value > 0.0 => {
                        value * (event.value / value).powf(fraction)
                    }
                    Ramp::Exponential => value,
                };
            }
            at = event.time;
            value = event.value;
        }
        value
    }
    fn valid(&self) -> bool {
        self.initial.is_finite()
            && self.events.len() <= 64
            && self
                .events
                .iter()
                .all(|e| e.time.is_finite() && e.time >= 0.0 && e.value.is_finite())
            && self.events.windows(2).all(|e| e[0].time <= e[1].time)
    }
}
#[derive(Debug, Deserialize)]
struct Gain {
    id: u64,
    connected: bool,
    envelope: Envelope,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum FilterKind {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
}
#[derive(Debug, Deserialize)]
struct Filter {
    kind: FilterKind,
    frequency: Envelope,
    q: f64,
    #[serde(default)]
    lfo: Option<FilterLfo>,
}
#[derive(Debug, Deserialize)]
struct FilterLfo {
    start: f64,
    #[serde(default)]
    phase: f64,
    rate: f64,
    wave: Wave,
    depth: f64,
    #[serde(default)]
    changes: Vec<FilterLfoRate>,
}
#[derive(Debug, Deserialize)]
struct FilterLfoRate {
    time: f64,
    rate: f64,
}
impl FilterLfo {
    fn valid(&self) -> bool {
        self.start.is_finite()
            && self.start >= 0.0
            && (0.0..1.0).contains(&self.phase)
            && (0.05..=54.0).contains(&self.rate)
            && (0.0..=4800.0).contains(&self.depth)
            && !matches!(self.wave, Wave::Noise)
            && self.changes.len() <= 8
            && self.changes.iter().all(|mark| {
                mark.time.is_finite()
                    && mark.time >= self.start
                    && (0.05..=54.0).contains(&mark.rate)
            })
            && self
                .changes
                .windows(2)
                .all(|pair| pair[0].time <= pair[1].time)
    }
    fn frequency_scale(&self, time: f64) -> f64 {
        if time < self.start {
            return 1.0;
        }
        let mut start = self.start;
        let mut phase = self.phase;
        let mut rate = self.rate;
        for mark in self.changes.iter().take_while(|mark| mark.time <= time) {
            phase += (mark.time - start) * rate;
            start = mark.time;
            rate = mark.rate;
        }
        let phase = (phase + (time - start) * rate).fract();
        let sample = match self.wave {
            Wave::Sine => (phase * std::f64::consts::TAU).sin(),
            Wave::Triangle => triangle(phase),
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Sawtooth => 2.0 * ((phase + 0.5) % 1.0) - 1.0,
            Wave::Noise => 0.0,
        };
        2.0_f64.powf(sample * self.depth / 1200.0)
    }
}
#[derive(Debug, Deserialize)]
struct PitchModulation {
    start: f64,
    rate: f64,
    depth: Envelope,
}
#[derive(Debug, Clone, Deserialize)]
struct SamplePlayback {
    buffer_id: u64,
    #[serde(default = "default_playback_rate")]
    playback_rate: f64,
    #[serde(default)]
    loop_enabled: bool,
    #[serde(default)]
    loop_start: f64,
    #[serde(default)]
    loop_end: f64,
}
fn default_playback_rate() -> f64 {
    1.0
}
#[derive(Debug, Deserialize)]
struct VoiceSpec {
    wave: Wave,
    start: f64,
    end: f64,
    frequency: Envelope,
    #[serde(default)]
    modulations: Vec<PitchModulation>,
    #[serde(default)]
    fm: Option<PitchModulation>,
    #[serde(default)]
    routes: Vec<u64>,
    gains: Vec<Gain>,
    filters: Vec<Filter>,
    seed: u32,
    #[serde(default)]
    sample: Option<SamplePlayback>,
}
#[derive(Debug, Clone, Default, Deserialize)]
struct ReverbSpec {
    #[serde(default = "default_reverb_decay")]
    decay: f64,
    #[serde(default = "default_reverb_wet")]
    wet: f64,
    #[serde(default)]
    pre_delay: f64,
}
fn default_reverb_decay() -> f64 {
    1.5
}
fn default_reverb_wet() -> f64 {
    0.2
}

#[derive(Debug, Clone, Default, Deserialize)]
struct DelaySpec {
    #[serde(default = "default_delay_time")]
    time: f64,
    #[serde(default = "default_delay_feedback")]
    feedback: f64,
    #[serde(default = "default_delay_wet")]
    wet: f64,
    #[serde(default = "default_delay_damping")]
    damping: f64,
}
fn default_delay_time() -> f64 {
    0.25
}
fn default_delay_feedback() -> f64 {
    0.35
}
fn default_delay_wet() -> f64 {
    0.25
}
fn default_delay_damping() -> f64 {
    3500.0
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ChorusSpec {
    #[serde(default = "default_chorus_rate")]
    rate: f64,
    #[serde(default = "default_chorus_depth")]
    depth: f64,
    #[serde(default = "default_chorus_delay")]
    delay: f64,
    #[serde(default = "default_chorus_wet")]
    wet: f64,
}
fn default_chorus_rate() -> f64 {
    1.2
}
fn default_chorus_depth() -> f64 {
    0.003
}
fn default_chorus_delay() -> f64 {
    0.018
}
fn default_chorus_wet() -> f64 {
    0.25
}

#[derive(Debug, Clone, Default, Deserialize)]
struct CrushSpec {
    #[serde(default = "default_crush_bits")]
    bits: f64,
    #[serde(default)]
    drive: f64,
}
fn default_crush_bits() -> f64 {
    16.0
}

#[derive(Debug, Clone, Default, Deserialize)]
struct EffectsSpec {
    #[serde(default)]
    reverb: Option<ReverbSpec>,
    #[serde(default)]
    delay: Option<DelaySpec>,
    #[serde(default)]
    chorus: Option<ChorusSpec>,
    #[serde(default)]
    crush: Option<CrushSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Command {
    Voice(VoiceSpec),
    Gain {
        gain: Gain,
    },
    #[serde(skip)]
    Buffer {
        id: u64,
        sample_rate: f64,
        samples: Arc<Vec<f32>>,
    },
    #[serde(skip)]
    Effects(EffectsSpec),
}
impl Command {
    fn valid(&self) -> bool {
        match self {
            Self::Effects(_) => true,
            Self::Buffer {
                sample_rate,
                samples,
                ..
            } => sample_rate.is_finite() && *sample_rate >= 8000.0 && !samples.is_empty(),
            Self::Gain { gain } => gain.envelope.valid(),
            Self::Voice(v) => {
                v.start.is_finite()
                    && v.end.is_finite()
                    && v.start >= 0.0
                    && v.end > v.start
                    && v.end - v.start <= 60.0
                    && v.frequency.valid()
                    && v.sample.as_ref().is_none_or(|s| {
                        s.playback_rate.is_finite()
                            && (0.05..=16.0).contains(&s.playback_rate)
                            && s.loop_start.is_finite()
                            && s.loop_start >= 0.0
                            && s.loop_end.is_finite()
                            && s.loop_end >= 0.0
                    })
                    && v.gains.len() <= 10
                    && v.routes.len() <= 10
                    && v.filters.len() <= 6
                    && v.modulations.len() <= 4
                    && v.modulations.iter().all(|m| {
                        m.start.is_finite()
                            && m.start >= 0.0
                            && m.rate.is_finite()
                            && (0.1..=20.0).contains(&m.rate)
                            && m.depth.valid()
                            && m.depth.initial.abs() <= 1000.0
                            && m.depth.events.iter().all(|e| e.value.abs() <= 1000.0)
                    })
                    && v.fm.as_ref().is_none_or(|m| {
                        m.start.is_finite()
                            && m.start >= 0.0
                            && m.rate.is_finite()
                            && m.rate > 0.0
                            && m.depth.valid()
                            && m.depth.initial.abs() <= 100_000.0
                            && m.depth.events.iter().all(|e| e.value.abs() <= 100_000.0)
                    })
                    && v.gains.iter().all(|g| g.envelope.valid())
                    && v.filters.iter().all(|f| {
                        f.frequency.valid()
                            && f.q.is_finite()
                            && f.q > 0.0
                            && f.lfo.as_ref().is_none_or(FilterLfo::valid)
                    })
            }
        }
    }
}
#[derive(Default)]
pub struct Stats {
    pub frames: AtomicU64,
    pub nonzero: AtomicU64,
    pub peak: AtomicU32,
    pub dropped: AtomicU64,
}
#[derive(Clone)]
pub struct Bridge {
    sender: Option<Arc<ArrayQueue<Command>>>,
    clock: Arc<AtomicU64>,
    pub rate: u32,
    pub stats: Arc<Stats>,
    silent_since: Option<Instant>,
}
impl Bridge {
    pub fn silent() -> Self {
        Self {
            sender: None,
            clock: Arc::new(AtomicU64::new(0)),
            rate: 48000,
            stats: Arc::new(Stats::default()),
            silent_since: Some(Instant::now()),
        }
    }
    pub fn now(&self) -> f64 {
        self.silent_since
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or_else(|| self.clock.load(Ordering::Relaxed) as f64 / self.rate as f64)
    }
    pub fn tone(&self, tone: &Tone) -> Result<()> {
        tone.validate()?;
        let Some(sender) = &self.sender else {
            return Ok(());
        };
        let start = self.now();
        let end = start + tone.duration;
        // Each cue gets its own envelope route, so overlapping cues never share gains.
        static NEXT_GAIN: AtomicU64 = AtomicU64::new(1 << 63);
        let route = NEXT_GAIN.fetch_add(1, Ordering::Relaxed);
        let edge = (tone.duration / 4.0).min(0.005);
        let command = Command::Voice(VoiceSpec {
            wave: tone.wave,
            start,
            end,
            frequency: Envelope {
                initial: tone.frequency,
                events: vec![
                    Event {
                        time: start,
                        value: tone.frequency,
                        ramp: Ramp::Set,
                    },
                    Event {
                        time: end,
                        value: tone.end_frequency.unwrap_or(tone.frequency),
                        ramp: Ramp::Linear,
                    },
                ],
            },
            routes: vec![route],
            gains: vec![Gain {
                id: route,
                connected: true,
                envelope: Envelope {
                    initial: 0.0,
                    events: vec![
                        Event {
                            time: start,
                            value: 0.0,
                            ramp: Ramp::Set,
                        },
                        Event {
                            time: start + edge,
                            value: tone.volume,
                            ramp: Ramp::Linear,
                        },
                        Event {
                            time: end - edge,
                            value: tone.volume,
                            ramp: Ramp::Set,
                        },
                        Event {
                            time: end,
                            value: 0.0,
                            ramp: Ramp::Linear,
                        },
                    ],
                },
            }],
            filters: vec![],
            modulations: vec![],
            fm: None,
            seed: route as u32,
            sample: None,
        });
        if sender.push(command).is_err() {
            self.stats.dropped.fetch_add(1, Ordering::Relaxed);
            anyhow::bail!("Native tone queue is full");
        }
        Ok(())
    }
    pub fn install(&self, context: &rquickjs::Context, runtime: &str) -> Result<()> {
        context
            .with(|ctx| -> Result<()> {
                let clock = self.clone();
                ctx.globals().set(
                    "__runeAudioNow",
                    rquickjs::Function::new(ctx.clone(), move || clock.now())?,
                )?;
                ctx.globals().set("__runeAudioRate", self.rate)?;
                let bridge = self.clone();
                ctx.globals().set(
                    "__runeAudioSend",
                    rquickjs::Function::new(
                        ctx.clone(),
                        move |message: String| -> rquickjs::Result<()> {
                            let Some(sender) = &bridge.sender else {
                                return Ok(());
                            };
                            if message.len() > 65536 {
                                return Err(rquickjs::Error::new_from_js_message(
                                    "JSON",
                                    "native audio",
                                    "Audio command too large",
                                ));
                            }
                            let command: Command = serde_json::from_str(&message).map_err(|e| {
                                rquickjs::Error::new_from_js_message(
                                    "JSON",
                                    "native audio",
                                    e.to_string(),
                                )
                            })?;
                            if !command.valid() {
                                return Err(rquickjs::Error::new_from_js_message(
                                    "JSON",
                                    "native audio",
                                    "Invalid audio automation",
                                ));
                            }
                            if sender.push(command).is_err() {
                                bridge.stats.dropped.fetch_add(1, Ordering::Relaxed);
                                return Err(rquickjs::Error::new_from_js_message(
                                    "audio command",
                                    "native audio",
                                    "Native audio queue is full",
                                ));
                            }
                            Ok(())
                        },
                    )?,
                )?;
                let bridge_upload = self.clone();
                ctx.globals().set(
                    "__runeAudioUploadBuffer",
                    rquickjs::Function::new(
                        ctx.clone(),
                        move |id: u64, sample_rate: f64, pcm_f32_le_b64: String| -> rquickjs::Result<()> {
                            let Some(sender) = &bridge_upload.sender else {
                                return Ok(());
                            };
                            let bytes = decode_base64_inline(&pcm_f32_le_b64).map_err(|e| {
                                rquickjs::Error::new_from_js_message("PCM", "native audio", e)
                            })?;
                            if bytes.len() % 4 != 0 || bytes.is_empty() || bytes.len() > 16 * 1024 * 1024 {
                                return Err(rquickjs::Error::new_from_js_message(
                                    "PCM",
                                    "native audio",
                                    "Invalid PCM buffer byte length",
                                ));
                            }
                            let samples: Vec<f32> = bytes
                                .chunks_exact(4)
                                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                                .collect();
                            let cmd = Command::Buffer {
                                id,
                                sample_rate,
                                samples: Arc::new(samples),
                            };
                            if !cmd.valid() || sender.push(cmd).is_err() {
                                bridge_upload.stats.dropped.fetch_add(1, Ordering::Relaxed);
                            }
                            Ok(())
                        },
                    )?,
                )?;
                let bridge_decode = self.clone();
                ctx.globals().set(
                    "__runeAudioDecodeSample",
                    rquickjs::Function::new(
                        ctx.clone(),
                        move |id: u64, format: String, data_base64: String| -> rquickjs::Result<f64> {
                            let (sample_rate, samples) =
                                decode_encoded_inline(&format, &data_base64).map_err(|e| {
                                    rquickjs::Error::new_from_js_message(
                                        "Sample",
                                        "native audio",
                                        e,
                                    )
                                })?;
                            let duration = samples.len() as f64 / sample_rate as f64;
                            if let Some(sender) = &bridge_decode.sender {
                                let cmd = Command::Buffer {
                                    id,
                                    sample_rate: sample_rate as f64,
                                    samples: Arc::new(samples),
                                };
                                if sender.push(cmd).is_err() {
                                    bridge_decode.stats.dropped.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            Ok(duration)
                        },
                    )?,
                )?;
                let bridge_fx = self.clone();
                ctx.globals().set(
                    "__runeAudioEffects",
                    rquickjs::Function::new(
                        ctx.clone(),
                        move |json_str: String| -> rquickjs::Result<()> {
                            let Some(sender) = &bridge_fx.sender else {
                                return Ok(());
                            };
                            let spec: EffectsSpec =
                                serde_json::from_str(&json_str).unwrap_or_default();
                            let _ = sender.push(Command::Effects(spec));
                            Ok(())
                        },
                    )?,
                )?;
                ctx.eval::<(), _>(runtime).map_err(|e| {
                    anyhow::anyhow!(rquickjs::CaughtError::from_error(&ctx, e).to_string())
                })?;
                ctx.eval::<(), _>("__RuneNativeAudio.install()")?;
                Ok(())
            })
            .context("Install native audio adapter")
    }
}
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}
impl Biquad {
    fn tune(&mut self, kind: &FilterKind, frequency: f64, q: f64, rate: f64) {
        let omega = std::f64::consts::TAU * frequency.clamp(10.0, rate * 0.45) / rate;
        let (s, c) = omega.sin_cos();
        let alpha = s / (2.0 * q.clamp(0.1, 20.0));
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = match kind {
            FilterKind::Lowpass => ((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5),
            FilterKind::Highpass => ((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5),
            FilterKind::Bandpass => (alpha, 0.0, -alpha),
            FilterKind::Notch => (1.0, -2.0 * c, 1.0),
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = -2.0 * c / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
    fn sample(&mut self, input: f64) -> f64 {
        let out = input * self.b0 + self.z1;
        self.z1 = input * self.b1 - self.a1 * out + self.z2;
        self.z2 = input * self.b2 - self.a2 * out;
        out
    }
}
struct Voice {
    spec: VoiceSpec,
    phase: f64,
    noise: u32,
    filters: [Biquad; 6],
    filter_tick: u8,
    pitch_scale: f64,
}
fn blep(phase: f64, delta: f64) -> f64 {
    if phase < delta {
        let t = phase / delta;
        t + t - t * t - 1.0
    } else if phase > 1.0 - delta {
        let t = (phase - 1.0) / delta;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}
fn triangle(phase: f64) -> f64 {
    if phase < 0.25 {
        4.0 * phase
    } else if phase < 0.75 {
        2.0 - 4.0 * phase
    } else {
        4.0 * phase - 4.0
    }
}
impl Voice {
    fn sample(
        &mut self,
        time: f64,
        rate: f64,
        buffers: &HashMap<u64, (f64, Arc<Vec<f32>>)>,
    ) -> f64 {
        if !self.spec.modulations.is_empty() && self.filter_tick % 8 == 0 {
            let cents: f64 = self
                .spec
                .modulations
                .iter()
                .map(|m| {
                    if time < m.start {
                        0.0
                    } else {
                        ((time - m.start) * m.rate * std::f64::consts::TAU).sin() * m.depth.at(time)
                    }
                })
                .sum();
            self.pitch_scale = 2.0_f64.powf(cents / 1200.0);
        }
        let mut value = if let Some(sample) = &self.spec.sample {
            if let Some((buf_rate, data)) = buffers.get(&sample.buffer_id) {
                let len = data.len();
                let mut pos = self.phase;
                let step = sample.playback_rate * self.pitch_scale * (*buf_rate / rate);
                let interp = |p: f64| -> f64 {
                    if p < 0.0 || p >= len as f64 {
                        return 0.0;
                    }
                    let i0 = p.floor() as usize;
                    let frac = p - i0 as f64;
                    let i1 = (i0 + 1).min(len - 1);
                    let s0 = data[i0] as f64;
                    let s1 = data[i1] as f64;
                    s0 + (s1 - s0) * frac
                };
                let out = if len == 0 {
                    0.0
                } else if sample.loop_enabled && sample.loop_end > sample.loop_start {
                    let ls = (sample.loop_start * *buf_rate).clamp(0.0, (len - 1) as f64);
                    let le = (sample.loop_end * *buf_rate).clamp(ls + 1.0, len as f64);
                    let span = (le - ls).max(1.0);
                    if pos >= le {
                        pos = ls + (pos - ls) % span;
                    }
                    let xfade = (span * 0.12).min(256.0).min(ls);
                    let primary = interp(pos);
                    if xfade > 2.0 && pos >= le - xfade {
                        let t = ((pos - (le - xfade)) / xfade).clamp(0.0, 1.0);
                        let wrap_pos = ls - xfade + (pos - (le - xfade));
                        primary * (1.0 - t) + interp(wrap_pos) * t
                    } else {
                        primary
                    }
                } else {
                    interp(pos)
                };
                self.phase = pos + step;
                out
            } else {
                0.0
            }
        } else {
            let mut frequency = self.spec.frequency.at(time);
            if let Some(fm) = &self.spec.fm {
                let phase = (time - fm.start).max(0.0) * fm.rate * std::f64::consts::TAU;
                frequency += phase.sin() * fm.depth.at(time);
            }
            let min_delta = if self.spec.fm.is_some() {
                -0.49
            } else {
                0.000001
            };
            let delta = (frequency * self.pitch_scale / rate).clamp(min_delta, 0.49);
            let p = self.phase;
            let raw = match self.spec.wave {
                Wave::Sine => (p * std::f64::consts::TAU).sin(),
                Wave::Triangle => triangle(p),
                Wave::Sawtooth => 2.0 * p - 1.0 - blep(p, delta.abs()),
                Wave::Square => {
                    (if p < 0.5 { 1.0 } else { -1.0 }) + blep(p, delta.abs())
                        - blep((p + 0.5) % 1.0, delta.abs())
                }
                Wave::Noise => {
                    self.noise ^= self.noise << 13;
                    self.noise ^= self.noise >> 17;
                    self.noise ^= self.noise << 5;
                    self.noise as f64 / u32::MAX as f64 * 2.0 - 1.0
                }
            };
            let next = p + delta;
            self.phase = if next < 0.0 { next + 1.0 } else { next % 1.0 };
            raw
        };
        for (index, filter) in self.spec.filters.iter().enumerate() {
            if self.filter_tick == 0 {
                let cutoff = filter.frequency.at(time)
                    * filter
                        .lfo
                        .as_ref()
                        .map_or(1.0, |lfo| lfo.frequency_scale(time));
                self.filters[index].tune(&filter.kind, cutoff, filter.q, rate);
            }
            value = self.filters[index].sample(value);
        }
        self.filter_tick = (self.filter_tick + 1) % 32;
        value
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
}
impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            lp: 0.0,
        }
    }
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.lp = out * (1.0 - damp) + self.lp * damp;
        self.buf[self.idx] = input + self.lp * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.lp = 0.0;
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}
impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buf[self.idx];
        let out = -input + delayed;
        self.buf[self.idx] = input + delayed * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
    fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

struct MasterEffects {
    rate: f64,
    spec: EffectsSpec,
    // Schroeder/Freeverb hall reverb
    combs: [CombFilter; 4],
    allpasses: [AllpassFilter; 2],
    // Feedback delay line
    delay_buf: Vec<f32>,
    delay_idx: usize,
    delay_lp: f32,
    // Chorus modulated delay line
    chorus_buf: Vec<f32>,
    chorus_idx: usize,
    chorus_phase: f64,
    // One-pole DC blocker on master bus
    dc_x1: f64,
    dc_y1: f64,
}
impl MasterEffects {
    fn new(rate: u32) -> Self {
        let scale = rate as f64 / 44100.0;
        let len = |n: usize| ((n as f64 * scale).round() as usize).max(16);
        Self {
            rate: rate as f64,
            spec: EffectsSpec::default(),
            combs: [
                CombFilter::new(len(1557)),
                CombFilter::new(len(1617)),
                CombFilter::new(len(1491)),
                CombFilter::new(len(1422)),
            ],
            allpasses: [AllpassFilter::new(len(225)), AllpassFilter::new(len(556))],
            delay_buf: vec![0.0; (rate as usize * 4).max(4096)],
            delay_idx: 0,
            delay_lp: 0.0,
            chorus_buf: vec![0.0; 4096],
            chorus_idx: 0,
            chorus_phase: 0.0,
            dc_x1: 0.0,
            dc_y1: 0.0,
        }
    }
    fn set(&mut self, spec: EffectsSpec) {
        let empty = spec.reverb.is_none()
            && spec.delay.is_none()
            && spec.chorus.is_none()
            && spec.crush.is_none();
        if empty {
            for c in &mut self.combs {
                c.clear();
            }
            for a in &mut self.allpasses {
                a.clear();
            }
            self.delay_buf.fill(0.0);
            self.delay_lp = 0.0;
            self.chorus_buf.fill(0.0);
            self.dc_x1 = 0.0;
            self.dc_y1 = 0.0;
        }
        self.spec = spec;
    }
    fn process(&mut self, mut x: f64) -> f64 {
        if self.spec.reverb.is_none()
            && self.spec.delay.is_none()
            && self.spec.chorus.is_none()
            && self.spec.crush.is_none()
        {
            return x;
        }
        // 1. Optional bitcrush / soft drive insert
        if let Some(crush) = &self.spec.crush {
            let drive = crush.drive.clamp(0.0, 4.0);
            if drive > 0.001 {
                x = (x * (1.0 + drive * 5.0)).tanh() / (1.0 + drive * 1.5).tanh();
            }
            let bits = crush.bits.clamp(2.0, 16.0);
            if bits < 15.5 {
                let steps = 2.0_f64.powf(bits - 1.0);
                x = (x * steps).round() / steps;
            }
        }
        let dry = x;
        let mut wet_sum = 0.0;

        // 2. Optional chorus send
        if let Some(chorus) = &self.spec.chorus {
            let wet = chorus.wet.clamp(0.0, 1.0);
            if wet > 0.001 {
                let len = self.chorus_buf.len();
                self.chorus_buf[self.chorus_idx] = dry as f32;
                let base_d = chorus.delay.clamp(0.003, 0.05) * self.rate;
                let depth = chorus.depth.clamp(0.0, 0.015) * self.rate;
                let rate = chorus.rate.clamp(0.05, 8.0);
                self.chorus_phase = (self.chorus_phase + rate / self.rate) % 1.0;
                let mod_d = (base_d + (self.chorus_phase * std::f64::consts::TAU).sin() * depth)
                    .clamp(1.0, (len - 2) as f64);
                let read_pos = (self.chorus_idx as f64 + len as f64 - mod_d) % len as f64;
                let i0 = read_pos.floor() as usize % len;
                let i1 = (i0 + 1) % len;
                let frac = read_pos - read_pos.floor();
                let s = self.chorus_buf[i0] as f64 * (1.0 - frac) + self.chorus_buf[i1] as f64 * frac;
                self.chorus_idx = (self.chorus_idx + 1) % len;
                wet_sum += s * wet;
            }
        }

        // 3. Optional feedback delay send
        if let Some(delay) = &self.spec.delay {
            let wet = delay.wet.clamp(0.0, 1.0);
            if wet > 0.001 {
                let len = self.delay_buf.len();
                let d_samples = ((delay.time.clamp(0.01, 3.9) * self.rate).round() as usize)
                    .clamp(1, len - 1);
                let read_idx = (self.delay_idx + len - d_samples) % len;
                let delayed = self.delay_buf[read_idx];
                let damp = (1.0 - (delay.damping.clamp(300.0, 16000.0) / self.rate * 3.0).clamp(0.05, 0.95)) as f32;
                self.delay_lp = delayed * (1.0 - damp) + self.delay_lp * damp;
                let fb = delay.feedback.clamp(0.0, 0.88) as f32;
                self.delay_buf[self.delay_idx] = (dry as f32) + self.delay_lp * fb;
                self.delay_idx = (self.delay_idx + 1) % len;
                wet_sum += delayed as f64 * wet;
            }
        }

        // 4. Optional Schroeder/Freeverb hall reverb send
        if let Some(reverb) = &self.spec.reverb {
            let wet = reverb.wet.clamp(0.0, 1.0);
            if wet > 0.001 {
                let decay = reverb.decay.clamp(0.15, 8.0);
                let fb = (0.001_f64.powf(0.036 / decay)).clamp(0.45, 0.84) as f32;
                let inp = dry as f32 * 0.18;
                let mut acc = 0.0_f32;
                for comb in &mut self.combs {
                    acc += comb.process(inp, fb, 0.42);
                }
                for ap in &mut self.allpasses {
                    acc = ap.process(acc);
                }
                wet_sum += acc as f64 * wet;
            }
        }

        let combined = dry + wet_sum;
        // One-pole DC blocker prevents low-frequency offset buildup across sustained drones
        let dc_out = combined - self.dc_x1 + 0.996 * self.dc_y1;
        self.dc_x1 = combined;
        self.dc_y1 = if dc_out.abs() > 1e-12 { dc_out } else { 0.0 };
        self.dc_y1
    }
}

pub struct Mixer {
    rate: u32,
    frame: u64,
    receiver: Arc<ArrayQueue<Command>>,
    voices: Vec<Voice>,
    gains: HashMap<u64, Gain>,
    buffers: HashMap<u64, (f64, Arc<Vec<f32>>)>,
    effects: MasterEffects,
    bridge: Bridge,
}
impl Mixer {
    pub fn new(rate: u32) -> (Self, Bridge) {
        let receiver = Arc::new(ArrayQueue::new(512));
        let sender = receiver.clone();
        let bridge = Bridge {
            sender: Some(sender),
            clock: Arc::new(AtomicU64::new(0)),
            rate,
            stats: Arc::new(Stats::default()),
            silent_since: None,
        };
        (
            Self {
                rate,
                frame: 0,
                receiver,
                voices: Vec::with_capacity(MAX_VOICES),
                gains: HashMap::with_capacity(2048),
                buffers: HashMap::new(),
                effects: MasterEffects::new(rate),
                bridge: bridge.clone(),
            },
            bridge,
        )
    }
    pub fn commands(&mut self) {
        let time = self.frame as f64 / self.rate as f64;
        self.voices.retain(|v| v.spec.end > time);
        for _ in 0..512 {
            let Some(command) = self.receiver.pop() else {
                break;
            };
            match command {
                Command::Effects(spec) => {
                    self.effects.set(spec);
                }
                Command::Buffer {
                    id,
                    sample_rate,
                    samples,
                } => {
                    if self.buffers.len() < 256 || self.buffers.contains_key(&id) {
                        self.buffers.insert(id, (sample_rate, samples));
                    }
                }
                Command::Gain { gain } => {
                    self.gains.insert(gain.id, gain);
                }
                Command::Voice(mut spec) => {
                    if self.voices.len() >= MAX_VOICES {
                        self.bridge.stats.dropped.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    for gain in spec.gains.drain(..) {
                        self.gains.insert(gain.id, gain);
                    }
                    self.voices.push(Voice {
                        noise: spec.seed.max(1),
                        spec,
                        phase: 0.0,
                        filters: [Biquad::default(); 6],
                        filter_tick: 0,
                        pitch_scale: 1.0,
                    });
                }
            }
        }
        let time = self.frame as f64 / self.rate as f64;
        self.voices.retain(|v| v.spec.end > time);
        self.gains
            .retain(|id, _| self.voices.iter().any(|v| v.spec.routes.contains(id)));
    }
    pub fn sample(&mut self) -> f32 {
        let time = self.frame as f64 / self.rate as f64;
        let mut mixed = 0.0;
        for voice in &mut self.voices {
            if time < voice.spec.start || time >= voice.spec.end {
                continue;
            }
            let gain = voice
                .spec
                .routes
                .iter()
                .map(|id| {
                    self.gains
                        .get(id)
                        .filter(|g| g.connected)
                        .map(|g| g.envelope.at(time))
                        .unwrap_or(0.0)
                })
                .product::<f64>();
            let fade_in = ((time - voice.spec.start) / 0.002).clamp(0.0, 1.0);
            let fade_out = ((voice.spec.end - time) / 0.004).clamp(0.0, 1.0);
            mixed += voice.sample(time, self.rate as f64, &self.buffers) * gain * fade_in * fade_out;
        }
        self.frame += 1;
        let processed = self.effects.process(mixed);
        let sample = if processed.is_finite() {
            // Soft-knee master limiter: linear up to 0.72, smooth tanh compression above
            let abs = processed.abs();
            let limited = if abs <= 0.72 {
                processed
            } else {
                let over = (abs - 0.72) / 0.26;
                processed.signum() * (0.72 + 0.26 * over.tanh())
            };
            limited.clamp(-0.98, 0.98) as f32
        } else {
            0.0
        };
        if sample.abs() > 1e-7 {
            self.bridge.stats.nonzero.fetch_add(1, Ordering::Relaxed);
        }
        self.bridge
            .stats
            .peak
            .fetch_max(sample.abs().to_bits(), Ordering::Relaxed);
        sample
    }
    pub fn publish_clock(&self) {
        self.bridge.clock.store(self.frame, Ordering::Relaxed);
        self.bridge
            .stats
            .frames
            .store(self.frame, Ordering::Relaxed);
    }
    #[cfg(test)]
    fn render(&mut self, frames: usize) -> Vec<f32> {
        self.commands();
        let data = (0..frames).map(|_| self.sample()).collect();
        self.publish_clock();
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::load_rune_document_from_path;
    use std::path::Path;

    #[test]
    fn short_tones_share_the_mixer_and_release_their_voices() {
        for wave in ["sine", "square", "triangle", "sawtooth", "noise"] {
            let tone: Tone = serde_json::from_value(serde_json::json!({
                "frequency": 880, "end_frequency": 110,
                "duration": 0.08, "volume": 0.15, "wave": wave
            }))
            .unwrap();
            let (mut mixer, bridge) = Mixer::new(48000);
            mixer.render(48000);
            bridge.tone(&tone).unwrap();
            mixer.commands();
            let sweep = &mixer.voices[0].spec.frequency;
            assert_eq!(sweep.at(1.0), 880.0);
            assert!((sweep.at(1.04) - 495.0).abs() < 1e-6);
            assert!((sweep.at(1.08) - 110.0).abs() < 1e-6);
            let data = mixer.render(4800);
            assert!(data.iter().all(|s| s.is_finite() && s.abs() <= 0.15));
            assert!(rms(&data[..3840]) > 0.02, "{wave} must produce audible PCM");
            assert_eq!(data[0], 0.0, "Attack must begin at zero");
            assert!(data[3840..].iter().all(|s| *s == 0.0));
            mixer.commands();
            assert!(mixer.voices.is_empty());
            assert!(mixer.gains.is_empty());
            assert_eq!(bridge.stats.dropped.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn overlapping_tones_have_independent_envelopes_and_queue_overflow_is_explicit() {
        let tone: Tone = serde_json::from_value(serde_json::json!({"frequency": 440})).unwrap();
        let (mut mixer, bridge) = Mixer::new(48000);
        bridge.tone(&tone).unwrap();
        bridge.tone(&tone).unwrap();
        mixer.commands();
        assert_ne!(mixer.voices[0].spec.routes, mixer.voices[1].spec.routes);
        assert_eq!(mixer.gains.len(), 2);
        let (_, bridge) = Mixer::new(48000);
        for _ in 0..512 {
            bridge.tone(&tone).unwrap();
        }
        assert!(bridge
            .tone(&tone)
            .unwrap_err()
            .to_string()
            .contains("queue is full"));
    }

    fn game(context: &rquickjs::Context, bridge: &Bridge) {
        bridge
            .install(
                context,
                include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
            )
            .unwrap();
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/pixel/monster_city/monster_city.rune",
        ))
        .unwrap();
        let game = crate::apps::pixel::compile(&doc).unwrap();
        context.with(|ctx| {
            ctx.eval::<(), _>(game.script.as_str()).unwrap();
            ctx.eval::<(), _>("__RunePixel.start()").unwrap();
        });
    }
    fn advance(context: &rquickjs::Context, mixer: &mut Mixer, seconds: f64) -> Vec<f32> {
        let frames = (seconds * mixer.rate as f64) as usize;
        let mut samples = Vec::with_capacity(frames);
        while samples.len() < frames {
            context
                .with(|ctx| ctx.eval::<(), _>("__RuneNativeAudio.pump()"))
                .unwrap();
            let block = mixer.render((frames - samples.len()).min(256));
            samples.extend(block);
        }
        samples
    }
    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn automation_matches_linear_exponential_and_step_envelopes() {
        let envelope:Envelope=serde_json::from_value(serde_json::json!({"initial":0.0,"events":[{"time":1.0,"value":2.0,"ramp":"linear"},{"time":2.0,"value":8.0,"ramp":"exponential"},{"time":3.0,"value":0.0,"ramp":"set"}]})).unwrap();
        assert_eq!(envelope.at(0.5), 1.0);
        assert_eq!(envelope.at(1.5), 4.0);
        assert_eq!(envelope.at(2.5), 8.0);
        assert_eq!(envelope.at(3.0), 0.0);
    }
    #[test]
    fn pitch_modulation_is_delayed_audible_bounded_and_releases() {
        let render = |modulated| {
            let (mut mixer, bridge) = Mixer::new(48000);
            let mut spec: VoiceSpec = serde_json::from_value(serde_json::json!({
                "wave":"sine","start":0,"end":0.5,"frequency":{"initial":440,"events":[]},
                "gains":[],"filters":[],"seed":1
            }))
            .unwrap();
            if modulated {
                spec.modulations.push(
                    serde_json::from_value(serde_json::json!({
                        "start":0,"rate":5,"depth":{"initial":0,"events":[
                            {"time":0.1,"value":0,"ramp":"set"},
                            {"time":0.2,"value":50,"ramp":"linear"}
                        ]}
                    }))
                    .unwrap(),
                );
            }
            let command = Command::Voice(spec);
            assert!(command.valid());
            bridge.sender.as_ref().unwrap().push(command).unwrap();
            let data = mixer.render(28800);
            assert!(data.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(data[24000..].iter().all(|s| *s == 0.0));
            mixer.commands();
            assert!(mixer.voices.is_empty());
            data
        };
        let plain = render(false);
        let vibrato = render(true);
        assert_eq!(&plain[..4800], &vibrato[..4800]);
        let difference: Vec<f32> = plain[9600..24000]
            .iter()
            .zip(&vibrato[9600..24000])
            .map(|(a, b)| a - b)
            .collect();
        assert!(rms(&difference) > 0.05);
    }
    #[test]
    fn title_shop_and_page_changes_keep_one_audible_native_music_scheduler() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        let (mut mixer, bridge) = Mixer::new(48000);
        bridge
            .install(
                &context,
                include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
            )
            .unwrap();
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/pixel/monster_city/monster_city.rune",
        ))
        .unwrap();
        let compiled = crate::apps::pixel::compile(&doc).unwrap();
        context
            .with(|ctx| ctx.eval::<(), _>(compiled.script.as_str()))
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.3)) > 0.001);
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<String, _>("__RunePixel.audioState.track")
                    .unwrap(),
                "monster_title"
            );
            ctx.eval::<(), _>("__RunePixel.invoke('openStore')")
                .unwrap();
        });
        assert!(rms(&advance(&context, &mut mixer, 0.3)) > 0.001);
        let beat = context
            .with(|ctx| ctx.eval::<f64, _>("__RunePixel.audioState.currentBeat"))
            .unwrap();
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.key('PageDown')"))
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.1)) > 0.001);
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<String, _>("__RunePixel.audioState.track")
                    .unwrap(),
                "monster_shop"
            );
            assert!(
                ctx.eval::<f64, _>("__RunePixel.audioState.currentBeat")
                    .unwrap()
                    > beat
            );
            assert_eq!(
                ctx.eval::<u32, _>("__RuneNativeAudio.pending().timers")
                    .unwrap(),
                1
            );
            ctx.eval::<(), _>("__RunePixel.paused=true").unwrap();
        });
        assert_eq!(rms(&advance(&context, &mut mixer, 0.2)), 0.0);
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.invoke('openTitle')"))
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.2)) > 0.001);
        assert_eq!(bridge.stats.dropped.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn rune_music_and_effects_render_native_pcm_and_obey_mute_pause_restart() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        let (mut mixer, bridge) = Mixer::new(48000);
        game(&context, &bridge);
        let samples = advance(&context, &mut mixer, 0.3);
        assert!(
            rms(&samples) > 0.005,
            "Native synth must produce audible PCM"
        );
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.muted=true"))
            .unwrap();
        assert_eq!(rms(&advance(&context, &mut mixer, 0.1)), 0.0);
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.muted=false"))
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.2)) > 0.001);
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.paused=true"))
            .unwrap();
        assert_eq!(rms(&advance(&context, &mut mixer, 0.2)), 0.0);
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<u32, _>("__RuneNativeAudio.pending().timers")
                    .unwrap(),
                0
            )
        });
        context
            .with(|ctx| {
                ctx.eval::<(), _>(
                    "__RunePixel.paused=false; __RunePixel.start(); __RunePixel.start()",
                )
            })
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.3)) > 0.005);
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<u32, _>("__RuneNativeAudio.pending().timers")
                    .unwrap(),
                1
            )
        });
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.muted=true;__RunePixel.start()"))
            .unwrap();
        assert_eq!(rms(&advance(&context, &mut mixer, 0.2)), 0.0);
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.muted=false"))
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.2)) > 0.001);
        assert_eq!(bridge.stats.dropped.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn victory_stops_the_native_sequencer_and_the_jingle_finishes() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        let (mut mixer, bridge) = Mixer::new(48000);
        game(&context, &bridge);
        advance(&context, &mut mixer, 0.2);
        context
            .with(|ctx| {
                ctx.eval::<(), _>(
                    r#"
            const state=__RunePixel.app.state;
            state.destroyed=4;state.monster.x=300;
            for(let i=0;i<4;i++)state.buildings[i].hp=0;
            state.buildings[4].hp=1;
            __RunePixel.step({smash:true});
        "#,
                )
            })
            .unwrap();
        assert!(rms(&advance(&context, &mut mixer, 0.35)) > 0.001);
        advance(&context, &mut mixer, 0.5);
        assert_eq!(rms(&advance(&context, &mut mixer, 0.1)), 0.0);
        assert!(mixer.voices.is_empty());
        assert!(mixer.gains.is_empty());
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<String, _>("__RunePixel.app.state.status")
                    .unwrap(),
                "won"
            );
            assert_eq!(
                ctx.eval::<u32, _>("__RuneNativeAudio.pending().timers")
                    .unwrap(),
                0
            );
            assert_eq!(
                ctx.eval::<u32, _>("__RuneNativeAudio.pending().frames")
                    .unwrap(),
                0
            );
        });
    }
    #[test]
    fn bounds_voice_counts_and_cleans_finished_gain_graphs() {
        let (mut mixer, bridge) = Mixer::new(48000);
        for seed in 1..=150 {
            let cmd:Command=serde_json::from_value(serde_json::json!({"kind":"voice","wave":"sine","start":0.0,"end":0.01,"frequency":{"initial":440.0,"events":[]},"routes":[seed],"gains":[{"id":seed,"connected":true,"envelope":{"initial":0.01,"events":[]}}],"filters":[],"seed":seed})).unwrap();
            bridge.sender.as_ref().unwrap().push(cmd).unwrap();
        }
        mixer.commands();
        assert_eq!(mixer.voices.len(), MAX_VOICES);
        assert_eq!(bridge.stats.dropped.load(Ordering::Relaxed), 22);
        mixer.render(1024);
        mixer.commands();
        assert!(mixer.voices.is_empty());
        assert!(mixer.gains.is_empty());
    }
    #[test]
    fn missing_device_fallback_keeps_game_logic_and_clock_running() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        let bridge = Bridge::silent();
        game(&context, &bridge);
        context.with(|ctx|ctx.eval::<(),_>("__RunePixel.step({right:true});__RunePixel.paused=true;__RunePixel.paused=false")).unwrap();
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<u32, _>("__RunePixel.app.state.monster.x")
                    .unwrap(),
                10
            )
        });
        assert!(bridge.now() >= 0.0);
    }
    #[cfg(feature = "pixel-desktop")]
    #[test]
    #[ignore = "requires a real sound output device; plays a short Monster City sample"]
    fn real_output_device_plays_shared_rune_synth() {
        let output = Output::open().expect("Open actual native output device");
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        game(&context, &output.bridge);
        let started = Instant::now();
        while started.elapsed() < std::time::Duration::from_millis(1100) {
            context
                .with(|ctx| ctx.eval::<(), _>("__RuneNativeAudio.pump()"))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        context
            .with(|ctx| ctx.eval::<(), _>("__RunePixel.paused=true"))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let nonzero = output.bridge.stats.nonzero.load(Ordering::Relaxed);
        let peak = f32::from_bits(output.bridge.stats.peak.load(Ordering::Relaxed));
        assert!(nonzero > 100, "Output callback only emitted silence");
        assert!(
            peak > 0.01 && peak <= 1.0,
            "Unexpected native output peak {peak}"
        );
        assert_eq!(output.bridge.stats.dropped.load(Ordering::Relaxed), 0);
        println!("Native device emitted {nonzero} nonzero PCM frames; peak {peak:.3}");
    }

    #[test]
    fn highland_hunt_sampled_voices_render_native_pcm_without_drops() {
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/guppie/highland_hunt/highland_hunt.rune",
        ))
        .unwrap();
        let (sounds, music) =
            crate::apps::rune_web::parser::parse_audio_definitions(&doc).unwrap();
        let assets = serde_json::json!({ "sounds": sounds, "music": music }).to_string();
        let runtime = rquickjs::Runtime::new().unwrap();
        runtime.set_memory_limit(64 * 1024 * 1024);
        let context = rquickjs::Context::full(&runtime).unwrap();
        let (mut mixer, bridge) = Mixer::new(48000);
        bridge
            .install(
                &context,
                include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
            )
            .unwrap();
        context.with(|ctx| {
            ctx.eval::<(), _>(include_str!(
                "../../../runtime/rune-web/dist/rune-guppie-audio.js"
            ))
            .unwrap();
            ctx.eval::<(), _>(format!("__RuneGuppieAudio.install({assets})"))
                .unwrap();
            ctx.eval::<(), _>("__RuneGuppieAudio.unlockAudio()")
                .unwrap();
            ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('highland_theme')")
                .unwrap();
        });
        let samples = advance(&context, &mut mixer, 0.8);
        let r = rms(&samples);
        let peak = samples.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        let dropped = bridge.stats.dropped.load(Ordering::Relaxed);
        eprintln!(
            "HIGHLAND AUDIO: buffers={} voices={} rms={r:.4} peak={peak:.4} dropped={dropped}",
            mixer.buffers.len(),
            mixer.voices.len()
        );
        for v in &mixer.voices {
            eprintln!(
                "  voice wave={:?} sample={:?} freq0={:.1} start={:.3} end={:.3}",
                v.spec.wave,
                v.spec
                    .sample
                    .as_ref()
                    .map(|s| (s.buffer_id, s.playback_rate, s.loop_enabled)),
                v.spec.frequency.initial,
                v.spec.start,
                v.spec.end
            );
        }
        assert!(
            mixer.buffers.len() >= 2,
            "expected uploaded sampled voice buffers, got {}",
            mixer.buffers.len()
        );
        assert_eq!(dropped, 0, "expected zero dropped audio commands");
        assert!(r > 0.005, "expected audible PCM, got rms={r}");
    }
}
