use super::parser::ParseError;
use crate::rune_ast::{RuneDocument, Section, Value};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::collections::HashMap;

const EFFECTS: [&str; 6] = ["reverb", "delay", "filter", "crush", "drive", "chorus"];
pub(crate) type AudioEffects = HashMap<String, Map<String, Json>>;

pub(super) fn music_json(value: &Value) -> Json {
    value
        .as_str()
        .and_then(|source| serde_json::from_str(source).ok())
        .unwrap_or_else(|| value.to_json())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct FilterLfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    division: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    depth: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wave: Option<LfoWave>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LfoWave {
    Sine,
    Triangle,
    Square,
    Sawtooth,
}

impl FilterLfo {
    pub(super) fn validate(&self) -> Result<(), ParseError> {
        if let Some(division) = &self.division {
            if self.rate.is_some() {
                return Err(ParseError("Filter LFO uses either rate or division".into()));
            }
            if !matches!(
                division.as_str(),
                "1/1"
                    | "1/2"
                    | "1/4"
                    | "1/8"
                    | "1/16"
                    | "1/32"
                    | "1/4T"
                    | "1/8T"
                    | "1/16T"
                    | "1/4D"
                    | "1/8D"
            ) {
                return Err(ParseError(format!(
                    "Unknown filter LFO division: {division}"
                )));
            }
        }
        if self.rate.is_some_and(|rate| !(0.05..=20.0).contains(&rate)) {
            return Err(ParseError("Filter LFO rate must be 0.05–20 Hz".into()));
        }
        if self
            .depth
            .is_some_and(|depth| !(0.0..=4.0).contains(&depth))
        {
            return Err(ParseError("Filter LFO depth must be 0–4 octaves".into()));
        }
        Ok(())
    }
}

fn validate_channels(value: &Json) -> Result<(), ParseError> {
    if value.as_array().is_some_and(|names| {
        names
            .iter()
            .all(|name| name.as_str().is_some_and(|name| !name.trim().is_empty()))
    }) {
        return Ok(());
    }
    Err(ParseError(
        "Effect channels must be an array of channel names".into(),
    ))
}

pub(super) fn validate_track_effects(value: &Json) -> Result<(), ParseError> {
    let tracks = value
        .as_object()
        .ok_or_else(|| ParseError("track_effects must map channel names to effects".into()))?;
    for (channel, effects) in tracks {
        let effects = effects
            .as_object()
            .ok_or_else(|| ParseError(format!("Expected an effect map for channel {channel}")))?;
        for (effect, value) in effects {
            if !EFFECTS.contains(&effect.as_str()) {
                return Err(ParseError(format!("Unknown track effect: {effect}")));
            }
            if !value
                .as_f64()
                .is_some_and(|amount| (0.0..=1.0).contains(&amount))
            {
                return Err(ParseError(format!(
                    "Track effect {channel}.{effect} must be between 0 and 1"
                )));
            }
        }
    }
    Ok(())
}

fn validate(effects: &Map<String, Json>) -> Result<(), ParseError> {
    for (key, value) in effects {
        match key.as_str() {
            "channels" => validate_channels(value)?,
            "tracks" if !value.is_null() => validate_track_effects(value)?,
            "tracks" | "flanger" | "equalizer" => {}
            effect if EFFECTS.contains(&effect) => {
                for targets in ["channels", "tracks"] {
                    if let Some(channels) = value.get(targets) {
                        validate_channels(channels)?;
                    }
                }
            }
            _ => return Err(ParseError(format!("Unknown music effect: {key}"))),
        }
    }
    if let Some(lfo) = effects.get("filter").and_then(|filter| filter.get("lfo")) {
        let lfo: FilterLfo = serde_json::from_value(lfo.clone())
            .map_err(|error| ParseError(format!("Invalid filter LFO: {error}")))?;
        lfo.validate()?;
    }
    Ok(())
}

pub(crate) fn parse_audio_effects(doc: &RuneDocument) -> Result<AudioEffects, ParseError> {
    let mut racks = AudioEffects::new();
    for section in &doc.sections {
        if !section
            .path
            .first()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("AudioEffects"))
        {
            continue;
        }
        if section.path.len() < 2 {
            return Err(ParseError("Expected @AudioEffects/<name>".into()));
        }
        let name = section.path[1..].join("/").to_lowercase();
        if !section.series.is_empty() {
            return Err(ParseError(format!(
                "AudioEffects {name} expects effect properties"
            )));
        }
        let mut effects: Map<_, _> = section
            .kv
            .iter()
            .filter(|(key, _)| key.as_str() != "track_effects")
            .map(|(key, value)| (key.clone(), music_json(value)))
            .collect();
        if let Some(tracks) = section.kv.get("track_effects") {
            effects.insert("tracks".into(), music_json(tracks));
        }
        validate(&effects)?;
        if racks.insert(name.clone(), effects).is_some() {
            return Err(ParseError(format!("Duplicate AudioEffects: {name}")));
        }
    }
    Ok(racks)
}

fn resolve_rack(
    source: Option<&Value>,
    racks: &AudioEffects,
) -> Result<(Map<String, Json>, bool), ParseError> {
    let reference = source.and_then(Value::as_str);
    let resolved = match (source.map(music_json), reference) {
        (Some(Json::Object(inline)), _) => (inline, false),
        (_, Some(name)) => {
            let key = name.trim().to_lowercase();
            match racks.get(&key) {
                Some(rack) => (rack.clone(), true),
                None if matches!(key.as_str(), "" | "false" | "null" | "off") => {
                    (Map::new(), false)
                }
                None => return Err(ParseError(format!("Unknown AudioEffects: {name}"))),
            }
        }
        _ => (Map::new(), false),
    };

    Ok(resolved)
}

pub(super) fn music_effects(
    section: &Section,
    racks: &AudioEffects,
) -> Result<Option<Json>, ParseError> {
    let (mut effects, named) = resolve_rack(section.kv.get("effects"), racks)?;
    for key in EFFECTS {
        if let Some(value) = section.kv.get(key) {
            if named {
                if key == "crush" || key == "drive" {
                    let alias = if key == "crush" { "drive" } else { "crush" };
                    if !section.kv.contains_key(alias) {
                        effects.remove(alias);
                    }
                }
                effects.insert(key.into(), music_json(value));
            } else {
                // Historically the inline object takes priority over shorthand properties.
                effects.entry(key).or_insert_with(|| music_json(value));
            }
        }
    }
    validate(&effects)?;
    Ok((!effects.is_empty()).then_some(Json::Object(effects)))
}

pub(super) fn master_effects(
    section: &Section,
    racks: &AudioEffects,
) -> Result<Option<Json>, ParseError> {
    let (effects, _) = resolve_rack(section.kv.get("master_effects"), racks)?;
    validate(&effects)?;
    if effects.contains_key("channels")
        || effects.contains_key("tracks")
        || EFFECTS
            .iter()
            .filter_map(|key| effects.get(*key))
            .any(|effect| effect.get("channels").is_some() || effect.get("tracks").is_some())
    {
        return Err(ParseError(
            "master_effects processes the whole mix and takes no channel routing".into(),
        ));
    }
    Ok((!effects.is_empty()).then_some(Json::Object(effects)))
}
