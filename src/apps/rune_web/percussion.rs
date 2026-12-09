use super::{
    ast::MusicDefinition,
    audio_effects::music_json,
    parser::{music_track, ParseError},
    voices::VoiceDefinition,
};
use crate::rune_ast::{RuneDocument, Section, Value};
use serde::Deserialize;
use std::collections::HashMap;

const CHANNEL_PREFIX: &str = "percussion/";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pad {
    voice: String,
    #[serde(default = "default_note")]
    note: String,
}

fn default_note() -> String {
    "C4".into()
}

struct Lane {
    channel: String,
    voice: String,
    notes: String,
}

struct Pattern {
    bars: usize,
    meter: String,
    lanes: Vec<Lane>,
}

#[derive(Default)]
pub(super) struct PercussionPatterns(HashMap<String, Pattern>);

fn declaration_name(section: &Section, kind: &str) -> Result<String, ParseError> {
    if section.path.len() < 2 {
        return Err(ParseError(format!("Expected @{kind}/<name>")));
    }
    Ok(section.path[1..].join("/").to_lowercase())
}

fn is_kind(section: &Section, kind: &str) -> bool {
    section
        .path
        .first()
        .is_some_and(|name| name.eq_ignore_ascii_case(kind))
}

fn note_is_valid(note: &str) -> bool {
    matches!(
        note.as_bytes(),
        [b'A'..=b'G', b'0'..=b'8'] | [b'A'..=b'G', b'#' | b'B', b'0'..=b'8']
    )
}

fn parse_kit(
    section: &Section,
    name: &str,
    voices: &HashMap<String, VoiceDefinition>,
) -> Result<HashMap<String, Pad>, ParseError> {
    if section.kv.is_empty() || !section.series.is_empty() || !section.records.is_empty() {
        return Err(ParseError(format!(
            "Kit {name} expects named pad properties"
        )));
    }
    let mut pads = HashMap::new();
    for (key, value) in &section.kv {
        let key = key.to_ascii_lowercase();
        if key.is_empty()
            || matches!(key.as_str(), "kit" | "meter" | "subdivision")
            || !key
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_' || ch == b'-')
        {
            return Err(ParseError(format!("Invalid pad name in Kit {name}: {key}")));
        }
        let mut pad: Pad = serde_json::from_value(music_json(value))
            .map_err(|error| ParseError(format!("Invalid Kit {name}/{key}: {error}")))?;
        pad.voice = pad.voice.trim().to_lowercase();
        if let Some(voice) = pad.voice.strip_prefix("voice:") {
            pad.voice = voice.into();
        }
        if !voices.contains_key(&pad.voice) {
            return Err(ParseError(format!(
                "Unknown Voice in Kit {name}/{key}: {}",
                pad.voice
            )));
        }
        pad.note = pad.note.trim().to_ascii_uppercase();
        if !note_is_valid(&pad.note) {
            return Err(ParseError(format!(
                "Invalid note for Kit {name}/{key}: {}",
                pad.note
            )));
        }
        if pads.insert(key.clone(), pad).is_some() {
            return Err(ParseError(format!("Duplicate pad in Kit {name}: {key}")));
        }
    }
    Ok(pads)
}

fn parse_pattern(
    section: &Section,
    name: &str,
    kits: &HashMap<String, HashMap<String, Pad>>,
) -> Result<Pattern, ParseError> {
    let kit = section
        .kv
        .get("kit")
        .and_then(Value::as_str)
        .ok_or_else(|| ParseError(format!("Percussion {name} needs kit = <name>")))?
        .trim()
        .to_lowercase();
    let pads = kits
        .get(&kit)
        .ok_or_else(|| ParseError(format!("Unknown Kit: {kit}")))?;
    let meter = section
        .kv
        .get("meter")
        .map(|value| value.as_str().unwrap_or(""))
        .unwrap_or("4/4");
    let beats_per_bar = match meter {
        "4/4" => 4,
        "3/4" => 3,
        _ => {
            return Err(ParseError(format!(
                "Percussion {name} meter must be 4/4 or 3/4"
            )))
        }
    };
    let subdivision = section
        .kv
        .get("subdivision")
        .map(|value| value.as_str().unwrap_or(""))
        .unwrap_or("1/16")
        .trim()
        .to_ascii_uppercase();
    let (steps_per_beat, note_divisor) = match subdivision.as_str() {
        "1/4" => (1usize, 4usize),
        "1/8" => (2, 8),
        "1/8T" => (3, 12),
        "1/16" => (4, 16),
        "1/16T" => (6, 24),
        "1/32" => (8, 32),
        _ => {
            return Err(ParseError(format!(
                "Percussion {name} subdivision must be 1/4, 1/8, 1/8T, 1/16, 1/16T, or 1/32"
            )))
        }
    };
    let steps_per_bar = beats_per_bar * steps_per_beat;
    let mut rows = HashMap::new();
    for (key, value) in &section.kv {
        if matches!(key.as_str(), "kit" | "meter" | "subdivision") {
            continue;
        }
        let line = value
            .as_str()
            .ok_or_else(|| ParseError(format!("Percussion {name}/{key} needs step text")))?;
        if rows
            .insert(key.to_ascii_lowercase(), line.to_owned())
            .is_some()
        {
            return Err(ParseError(format!(
                "Duplicate lane in Percussion {name}: {key}"
            )));
        }
    }
    for (key, lines) in &section.series {
        let lines = lines
            .iter()
            .map(|item| {
                item.as_str()
                    .ok_or_else(|| ParseError(format!("Percussion {name}/{key} needs step text")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if rows
            .insert(key.to_ascii_lowercase(), lines.join(" | "))
            .is_some()
        {
            return Err(ParseError(format!(
                "Duplicate lane in Percussion {name}: {key}"
            )));
        }
    }
    if rows.is_empty() || !section.records.is_empty() {
        return Err(ParseError(format!(
            "Percussion {name} needs at least one pad lane"
        )));
    }
    let mut bars = 0;
    let mut lanes = Vec::new();
    for (key, line) in rows {
        let pad = pads
            .get(&key)
            .ok_or_else(|| ParseError(format!("Unknown pad in Percussion {name}: {key}")))?;
        let mut notes = Vec::new();
        for bar in line.trim().split('|') {
            let steps: Vec<_> = bar
                .bytes()
                .filter(|step| !step.is_ascii_whitespace())
                .collect();
            if steps.len() != steps_per_bar
                || steps.iter().any(|step| !matches!(step, b'x' | b'X' | b'.'))
            {
                return Err(ParseError(format!(
                    "Percussion {name}/{key} needs {steps_per_bar} steps (x or .) per bar"
                )));
            }
            notes.push(
                steps
                    .iter()
                    .map(|step| {
                        if *step == b'.' {
                            format!("R:{note_divisor}")
                        } else {
                            format!("{}:{note_divisor}", pad.note)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if notes.len() > 64 || (bars != 0 && bars != notes.len()) {
            return Err(ParseError(format!(
                "Percussion {name} lanes need the same 1–64 bars"
            )));
        }
        bars = notes.len();
        lanes.push(Lane {
            channel: format!("{CHANNEL_PREFIX}{kit}/{key}"),
            voice: format!("voice:{}", pad.voice),
            notes: notes.join(" | "),
        });
    }
    Ok(Pattern {
        bars,
        meter: meter.into(),
        lanes,
    })
}

pub(super) fn parse_percussion(
    doc: &RuneDocument,
    voices: &HashMap<String, VoiceDefinition>,
) -> Result<PercussionPatterns, ParseError> {
    let mut kits = HashMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|section| is_kind(section, "Kit"))
    {
        let name = declaration_name(section, "Kit")?;
        let kit = parse_kit(section, &name, voices)?;
        if kits.insert(name.clone(), kit).is_some() {
            return Err(ParseError(format!("Duplicate Kit: {name}")));
        }
    }
    let mut patterns = HashMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|section| is_kind(section, "Percussion"))
    {
        let name = declaration_name(section, "Percussion")?;
        let pattern = parse_pattern(section, &name, &kits)?;
        if patterns.insert(name.clone(), pattern).is_some() {
            return Err(ParseError(format!("Duplicate Percussion: {name}")));
        }
    }
    Ok(PercussionPatterns(patterns))
}

impl PercussionPatterns {
    fn reference(&self, source: &str) -> Result<Option<&Pattern>, ParseError> {
        let name = source.trim().to_lowercase();
        if let Some(key) = name.strip_prefix("pattern:") {
            self.0
                .get(key)
                .map(Some)
                .ok_or_else(|| ParseError(format!("Unknown Percussion: {key}")))
        } else if matches!(name.as_str(), "kick" | "snare" | "hihat" | "crash" | "tom") {
            // A bare drum hit in a legacy percussion track keeps its original meaning.
            Ok(None)
        } else {
            Ok(self.0.get(&name))
        }
    }

    pub(super) fn apply(
        &self,
        section: &Section,
        music: &mut MusicDefinition,
    ) -> Result<(), ParseError> {
        let meter = music.time_signature.as_deref().unwrap_or("4/4");
        if let Some(source) = music_track(section, "percussion", None) {
            if let Some(pattern) = self.reference(&source)? {
                pattern.add_tracks(meter, music.bars, &mut music.tracks, &mut music.instruments)?;
                music.drums = music_track(section, "drums", None);
            }
        }
        for part in music.sections.values_mut() {
            if let Some(source) = part.tracks.get("percussion") {
                if let Some(pattern) = self.reference(source)? {
                    part.tracks.remove("percussion");
                    pattern.add_tracks(
                        meter,
                        Some(part.bars as usize),
                        &mut part.tracks,
                        &mut music.instruments,
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl Pattern {
    fn add_tracks(
        &self,
        meter: &str,
        bars: Option<usize>,
        tracks: &mut HashMap<String, String>,
        instruments: &mut HashMap<String, String>,
    ) -> Result<(), ParseError> {
        if self.meter != meter {
            return Err(ParseError(format!(
                "Percussion meter {} does not match Music meter {meter}",
                self.meter
            )));
        }
        if bars.is_some_and(|bars| self.bars > bars) {
            return Err(ParseError(
                "Percussion pattern exceeds the declared Music bars".into(),
            ));
        }
        for lane in &self.lanes {
            if tracks.contains_key(&lane.channel)
                || instruments
                    .get(&lane.channel)
                    .is_some_and(|voice| voice != &lane.voice)
            {
                return Err(ParseError(format!(
                    "Percussion channel conflicts with Music: {}",
                    lane.channel
                )));
            }
            tracks.insert(lane.channel.clone(), lane.notes.clone());
            instruments.insert(lane.channel.clone(), lane.voice.clone());
        }
        Ok(())
    }
}
