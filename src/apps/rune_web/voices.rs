//! Bounded, portable layered instruments shared by browser and native music.
use super::{
    ast::MusicDefinition,
    audio_effects::{music_json, AudioEffects, FilterLfo},
    parser::ParseError,
};
use crate::rune_ast::{RuneDocument, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VoiceEnvelope {
    pub attack: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
}
impl Default for VoiceEnvelope {
    fn default() -> Self {
        Self {
            attack: 0.01,
            decay: 0.08,
            sustain: 0.75,
            release: 0.12,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VoiceFilter {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(alias = "frequency")]
    pub cutoff: f64,
    #[serde(default = "default_q", alias = "resonance")]
    pub q: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default)]
    pub attack: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lfo: Option<FilterLfo>,
}
fn default_q() -> f64 {
    0.7
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VoiceVibrato {
    pub rate: f64,
    /// Pitch depth in cents, not Hz.
    pub depth: f64,
    #[serde(default)]
    pub delay: f64,
    #[serde(default)]
    pub attack: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VoiceFm {
    pub ratio: f64,
    pub depth: f64,
    pub envelope: VoiceEnvelope,
}
impl Default for VoiceFm {
    fn default() -> Self {
        Self {
            ratio: 2.0,
            depth: 2.0,
            envelope: VoiceEnvelope {
                attack: 0.01,
                decay: 0.24,
                sustain: 0.25,
                release: 0.18,
            },
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoiceLayer {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave: Option<String>,
    pub ratio: f64,
    pub detune: f64,
    pub level: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub envelope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<VoiceFilter>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoiceDefinition {
    pub volume: f64,
    pub envelope: VoiceEnvelope,
    pub envelopes: HashMap<String, VoiceEnvelope>,
    pub layers: Vec<VoiceLayer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<VoiceFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VoiceVibrato>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fm: Option<VoiceFm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<VoiceEffects>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VoiceEffects {
    pub filter: VoiceFilter,
}
fn error(message: impl Into<String>) -> ParseError {
    ParseError(message.into())
}
pub(super) fn bounded(value: f64, low: f64, high: f64, label: &str) -> Result<(), ParseError> {
    if value.is_finite() && (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(error(format!(
            "Voice {label} must be between {low} and {high}"
        )))
    }
}
pub(super) fn envelope_valid(env: &VoiceEnvelope) -> Result<(), ParseError> {
    for (name, value) in [
        ("attack", env.attack),
        ("decay", env.decay),
        ("release", env.release),
    ] {
        bounded(value, 0.0, 5.0, name)?;
    }
    bounded(env.sustain, 0.0, 1.0, "sustain")
}
pub(super) fn filter_valid(filter: &VoiceFilter) -> Result<(), ParseError> {
    if !matches!(
        filter.kind.as_str(),
        "lowpass" | "highpass" | "bandpass" | "notch"
    ) {
        return Err(error(
            "Voice filter must be lowpass, highpass, bandpass or notch",
        ));
    }
    bounded(filter.cutoff, 20.0, 20000.0, "filter cutoff")?;
    bounded(filter.q, 0.1, 10.0, "filter q")?;
    bounded(filter.attack, 0.0, 5.0, "filter attack")?;
    if let Some(start) = filter.start {
        bounded(start, 20.0, 20000.0, "filter start")?;
    }
    if let Some(lfo) = &filter.lfo {
        lfo.validate()?;
    }
    Ok(())
}
pub(super) fn json<T: serde::de::DeserializeOwned>(value: &Value, label: &str) -> Result<T, ParseError> {
    let value = value
        .as_str()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| value.to_json());
    serde_json::from_value(value).map_err(|e| error(format!("Invalid Voice {label}: {e}")))
}
fn layer(line: &str) -> Result<VoiceLayer, ParseError> {
    let mut words = line.split_whitespace();
    let kind = words.next().ok_or_else(|| error("Empty Voice layer"))?;
    let wave = match kind {
        "oscillator" => {
            let wave = words
                .next()
                .ok_or_else(|| error("Voice oscillator needs a waveform"))?;
            if !matches!(wave, "sine" | "triangle" | "sawtooth" | "square") {
                return Err(error(format!("Unknown Voice waveform: {wave}")));
            }
            Some(wave.to_string())
        }
        "noise" => None,
        _ => return Err(error(format!("Unknown Voice layer: {kind}"))),
    };
    let mut attributes = HashMap::new();
    for word in words {
        if word.starts_with('#') {
            break;
        }
        let (key, value) = word
            .split_once('=')
            .ok_or_else(|| error(format!("Voice layer needs key=value: {word}")))?;
        if !matches!(
            key,
            "ratio" | "detune" | "level" | "envelope" | "filter" | "cutoff" | "q"
        ) {
            return Err(error(format!("Unknown Voice layer attribute: {key}")));
        }
        if value.is_empty() || attributes.insert(key, value).is_some() {
            return Err(error(format!(
                "Empty or duplicate Voice layer attribute: {key}"
            )));
        }
    }
    let number = |key: &str, default: f64| -> Result<f64, ParseError> {
        attributes
            .get(key)
            .map(|v| {
                v.parse::<f64>()
                    .map_err(|_| error(format!("Voice {key} must be numeric")))
            })
            .unwrap_or(Ok(default))
    };
    if kind == "noise" && (attributes.contains_key("ratio") || attributes.contains_key("detune")) {
        return Err(error("Noise layers do not have ratio or detune"));
    }
    let filter = if let Some(kind) = attributes.get("filter") {
        Some(VoiceFilter {
            kind: kind.to_string(),
            cutoff: number("cutoff", 2000.0)?,
            q: number("q", 0.7)?,
            start: None,
            attack: 0.0,
            lfo: None,
        })
    } else {
        if attributes.contains_key("cutoff") || attributes.contains_key("q") {
            return Err(error("Voice cutoff/q need a layer filter"));
        }
        None
    };
    let result = VoiceLayer {
        kind: kind.to_string(),
        wave,
        ratio: number("ratio", 1.0)?,
        detune: number("detune", 0.0)?,
        level: number("level", 0.5)?,
        envelope: attributes.get("envelope").map(|v| v.to_string()),
        filter,
    };
    bounded(result.ratio, 0.125, 16.0, "ratio")?;
    bounded(result.detune, -100.0, 100.0, "detune")?;
    bounded(result.level, 0.0, 1.0, "layer level")?;
    if let Some(filter) = &result.filter {
        filter_valid(filter)?;
    }
    Ok(result)
}
pub(super) fn voice_effects(value: &Value, racks: &AudioEffects) -> Result<VoiceEffects, ParseError> {
    let effects = match music_json(value) {
        serde_json::Value::Object(effects) => effects,
        serde_json::Value::String(name) => racks
            .get(&name.trim().to_lowercase())
            .cloned()
            .ok_or_else(|| error(format!("Unknown AudioEffects: {name}")))?,
        _ => {
            return Err(error(
                "Voice effects expects an object or AudioEffects name",
            ))
        }
    };
    if effects.keys().any(|key| key != "filter") {
        return Err(error("Voice effects supports only a filter"));
    }
    let mut filter = effects
        .get("filter")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .ok_or_else(|| error("Voice effects needs a filter object"))?;
    filter
        .entry("type")
        .or_insert_with(|| serde_json::json!("lowpass"));
    if !filter.contains_key("frequency") {
        filter
            .entry("cutoff")
            .or_insert_with(|| serde_json::json!(4000));
    }
    let filter: VoiceFilter = serde_json::from_value(serde_json::Value::Object(filter))
        .map_err(|e| error(format!("Invalid Voice effects filter: {e}")))?;
    filter_valid(&filter)?;
    Ok(VoiceEffects { filter })
}

pub(crate) fn parse_voice_sections(
    doc: &RuneDocument,
    racks: &AudioEffects,
) -> Result<HashMap<String, VoiceDefinition>, ParseError> {
    let mut voices = HashMap::new();
    for section in &doc.sections {
        if !section
            .path
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("Voice"))
        {
            continue;
        }
        if section.path.len() < 2 {
            return Err(error("Expected @Voice/<name>"));
        }
        let name = section.path[1..].join("/").to_lowercase();
        for key in section.kv.keys() {
            if !matches!(
                key.as_str(),
                "volume"
                    | "envelope"
                    | "envelopes"
                    | "filter"
                    | "vibrato"
                    | "fm"
                    | "modulator"
                    | "effects"
            ) {
                return Err(error(format!("Unknown Voice {name} property: {key}")));
            }
        }
        if section.series.keys().any(|key| key != "layers") {
            return Err(error(format!("Voice {name} only supports a layers: block")));
        }
        let fm = match section.kv.get("fm") {
            Some(Value::Bool(true)) => Some(
                section
                    .kv
                    .get("modulator")
                    .map(|value| json(value, "modulator"))
                    .transpose()?
                    .unwrap_or_default(),
            ),
            None | Some(Value::Bool(false)) if !section.kv.contains_key("modulator") => None,
            None | Some(Value::Bool(false)) => {
                return Err(error("Voice modulator requires fm = true"))
            }
            _ => return Err(error("Voice fm must be a boolean")),
        };
        let mut voice = VoiceDefinition {
            volume: section
                .kv
                .get("volume")
                .map(|v| json(v, "volume"))
                .transpose()?
                .unwrap_or(0.22),
            envelope: section
                .kv
                .get("envelope")
                .map(|v| json(v, "envelope"))
                .transpose()?
                .unwrap_or_default(),
            envelopes: section
                .kv
                .get("envelopes")
                .map(|v| json(v, "envelopes"))
                .transpose()?
                .unwrap_or_default(),
            filter: section
                .kv
                .get("filter")
                .map(|v| json(v, "filter"))
                .transpose()?,
            vibrato: section
                .kv
                .get("vibrato")
                .map(|v| json(v, "vibrato"))
                .transpose()?,
            fm,
            effects: section
                .kv
                .get("effects")
                .map(|value| voice_effects(value, racks))
                .transpose()?,
            layers: Vec::new(),
        };
        bounded(voice.volume, 0.0, 0.5, "volume")?;
        envelope_valid(&voice.envelope)?;
        if voice.envelopes.len() > 8 {
            return Err(error("Voice supports at most eight named envelopes"));
        }
        for envelope in voice.envelopes.values() {
            envelope_valid(envelope)?;
        }
        if let Some(filter) = &voice.filter {
            filter_valid(filter)?;
        }
        if let Some(vibrato) = &voice.vibrato {
            bounded(vibrato.rate, 0.1, 12.0, "vibrato rate")?;
            bounded(vibrato.depth, 0.0, 50.0, "vibrato depth")?;
            bounded(vibrato.delay, 0.0, 10.0, "vibrato delay")?;
            bounded(vibrato.attack, 0.0, 5.0, "vibrato attack")?;
        }
        if let Some(fm) = &voice.fm {
            bounded(fm.ratio, 0.125, 16.0, "modulator ratio")?;
            bounded(fm.depth, 0.0, 8.0, "modulator depth")?;
            envelope_valid(&fm.envelope)?;
        }
        for value in section.series.get("layers").into_iter().flatten() {
            let line = value
                .as_str()
                .ok_or_else(|| error("Voice layers must be compact text instructions"))?
                .trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let layer = layer(line)?;
            if let Some(envelope) = &layer.envelope {
                if !voice.envelopes.contains_key(envelope) {
                    return Err(error(format!("Unknown Voice envelope: {envelope}")));
                }
            }
            voice.layers.push(layer);
        }
        if voice.layers.is_empty()
            || voice.layers.len() > 8
            || voice.layers.iter().all(|l| l.level == 0.0)
        {
            return Err(error(
                "Voice needs 1-8 layers with at least one positive level",
            ));
        }
        if voice.fm.is_some()
            && !voice
                .layers
                .iter()
                .any(|layer| layer.kind == "oscillator" && layer.level > 0.0)
        {
            return Err(error(
                "Voice FM needs an oscillator layer with a positive level",
            ));
        }
        if voices.insert(name.clone(), voice).is_some() {
            return Err(error(format!("Duplicate Voice: {name}")));
        }
        if voices.len() > 64 {
            return Err(error("At most 64 Voices may be declared"));
        }
    }
    Ok(voices)
}
pub(crate) fn resolve_music_voices(
    music: &mut MusicDefinition,
    voices: &HashMap<String, VoiceDefinition>,
) -> Result<(), ParseError> {
    for instrument in music.instruments.values_mut() {
        if let Some(name) = instrument.strip_prefix("voice:") {
            let name = name.to_lowercase();
            let voice = voices
                .get(&name)
                .ok_or_else(|| error(format!("Unknown music voice: {name}")))?;
            music.voices.insert(name.clone(), voice.clone());
            *instrument = format!("voice:{name}");
        }
    }
    Ok(())
}
