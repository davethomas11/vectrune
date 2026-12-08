use super::parser::ParseError;
use crate::rune_ast::{RuneDocument, Section, Value};
use serde::Deserialize;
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

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct FilterLfo {
    rate: Option<f64>,
    division: Option<String>,
    depth: Option<f64>,
    #[serde(rename = "wave")]
    _wave: Option<LfoWave>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum LfoWave {
    Sine,
    Triangle,
    Square,
    Sawtooth,
}

fn validate(effects: &Map<String, Json>) -> Result<(), ParseError> {
    for key in effects.keys() {
        // Preserve the keys accepted by inline scores, including reserved effects.
        if !EFFECTS.contains(&key.as_str())
            && !matches!(key.as_str(), "tracks" | "flanger" | "equalizer")
        {
            return Err(ParseError(format!("Unknown music effect: {key}")));
        }
    }
    if let Some(lfo) = effects.get("filter").and_then(|filter| filter.get("lfo")) {
        let lfo: FilterLfo = serde_json::from_value(lfo.clone())
            .map_err(|error| ParseError(format!("Invalid filter LFO: {error}")))?;
        if let Some(division) = &lfo.division {
            if lfo.rate.is_some() {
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
        if lfo.rate.is_some_and(|rate| !(0.05..=20.0).contains(&rate)) {
            return Err(ParseError("Filter LFO rate must be 0.05–20 Hz".into()));
        }
        if lfo.depth.is_some_and(|depth| !(0.0..=4.0).contains(&depth)) {
            return Err(ParseError("Filter LFO depth must be 0–4 octaves".into()));
        }
    }
    Ok(())
}

pub(super) fn parse_audio_effects(doc: &RuneDocument) -> Result<AudioEffects, ParseError> {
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

pub(super) fn music_effects(
    section: &Section,
    racks: &AudioEffects,
) -> Result<Option<Json>, ParseError> {
    let source = section.kv.get("effects");
    let reference = source.and_then(Value::as_str);
    let (mut effects, named) = match (source.map(music_json), reference) {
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
