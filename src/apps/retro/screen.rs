//! Layouts: where the windows of a compiled game go, as `@Screen/<name>`.
//!
//! Places have names instead of coordinates, since a layout has to fit nine screens from 20 to 40
//! columns. `@Screen/<name>/<console or family>` changes single settings, as with `@Look`.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::look::{Font, Look};
use crate::apps::retro::targets::TargetFamily;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Context, Result};
use std::collections::HashMap;

/// Each screen, its settings, and what they may say. The first choice is the default.
const SCREENS: &[(&str, &[(&str, &[&str])])] = &[
    ("talk", &[("window", &["auto", "bottom", "top"]), ("lines", &["auto", "1", "2", "3", "4", "5", "6"])]),
    ("battle", &[("commands", &["left", "right"])]),
    ("room", &[("status", &["top", "none"])]),
];

#[derive(Debug, Clone)]
struct Change {
    screen: String,
    console: Option<String>,
    settings: HashMap<String, Value>,
}

/// Every `@Screen` of a game.
#[derive(Debug, Clone, Default)]
pub struct Screens {
    changes: Vec<Change>,
}

fn said(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().trim_matches('"').to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_json().to_string(),
    }
}

impl Screens {
    pub fn read(doc: &RuneDocument) -> Result<Screens> {
        let mut out = Screens::default();
        for s in doc.sections.iter().filter(|s| s.path.first().map(String::as_str) == Some("Screen")) {
            let label = s.path.join("/");
            ensure!((2..=3).contains(&s.path.len()), "Expected @Screen/<name> or @Screen/<name>/<console>, got @{label}");
            let names = || SCREENS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ");
            let (screen, settings) = SCREENS
                .iter()
                .find(|(n, _)| *n == s.path[1])
                .with_context(|| format!("@{label}: unknown screen '{}'. Screens are: {}", s.path[1], names()))?;
            for (key, value) in &s.kv {
                let list = || settings.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ");
                let (_, options) = settings
                    .iter()
                    .find(|(k, _)| k == key)
                    .with_context(|| format!("@{label}: unknown setting '{key}'. Settings are: {}", list()))?;
                let got = said(value);
                ensure!(options.contains(&got.as_str()), "@{label}: {key} must be {}, got '{got}'", options.join(" or "));
            }
            let console = s.path.get(2).cloned();
            if let Some(c) = &console {
                if c.eq_ignore_ascii_case("web") {
                    bail!("@{label}: the web preview lays out its own windows, so there is nothing to change there");
                }
                if TargetFamily::parse(c).is_none() {
                    Chipset::parse(c).with_context(|| format!("@{label}"))?;
                }
            }
            out.changes.push(Change { screen: screen.to_string(), console, settings: s.kv.clone() });
        }
        Ok(out)
    }

    /// A setting on one console: what the console says, else its family, else the screen itself.
    fn get(&self, screen: &str, key: &str, chipset: Chipset) -> String {
        let rank = |c: &Change| match &c.console {
            None => Some(0),
            Some(name) => match TargetFamily::parse(name) {
                Some(family) => family.matches(chipset).then_some(1),
                None => Chipset::parse(name).is_ok_and(|n| n == chipset).then_some(2),
            },
        };
        let named = self
            .changes
            .iter()
            .filter(|c| c.screen == screen && c.settings.contains_key(key))
            .filter_map(|c| Some((rank(c)?, said(&c.settings[key]))))
            .max_by_key(|(r, _)| *r);
        named.map(|(_, v)| v).unwrap_or_else(|| {
            let (_, settings) = SCREENS.iter().find(|(n, _)| *n == screen).expect("a known screen");
            settings.iter().find(|(k, _)| *k == key).expect("a known setting").1[0].to_string()
        })
    }

    /// The sizes the engine draws with on one console.
    pub fn on(&self, chipset: Chipset, look: &Look) -> Layout {
        let (cols, rows) = text_grid(chipset);
        let tall = look.font == Font::Tall;
        let most = if tall { 3 } else { 6 };
        let lines = match self.get("talk", "lines", chipset).parse::<usize>() {
            Ok(n) => n.min(most),
            Err(_) if tall => 3,
            Err(_) => 5,
        };
        let mut box_rows = lines * if tall { 2 } else { 1 } + 2;
        if chipset == Chipset::Nes {
            // Colors come in blocks of two rows, and a window should not share one with the room.
            box_rows += box_rows % 2;
        }
        Layout {
            cols,
            rows,
            tall,
            box_rows,
            talk: match self.get("talk", "window", chipset).as_str() {
                "bottom" => 1,
                "top" => 2,
                _ => 0,
            },
            commands_right: self.get("battle", "commands", chipset) == "right",
            status: self.get("room", "status", chipset) != "none",
            portrait: look.portrait && tall,
        }
    }
}

/// How many characters fit across and down.
fn text_grid(chipset: Chipset) -> (usize, usize) {
    match chipset {
        Chipset::Gb | Chipset::Gbc | Chipset::Gg => (20, 18),
        Chipset::Gba => (30, 20),
        Chipset::Genesis => (40, 28),
        Chipset::Sms => (32, 24),
        _ => (32, 28),
    }
}

/// How many columns a portrait takes from the text beside it.
pub const FACE_COLS: usize = 5;

/// Sizes for one console, in characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub cols: usize,
    pub rows: usize,
    pub tall: bool,
    /// The talk window, with its frame.
    pub box_rows: usize,
    talk: u8,
    commands_right: bool,
    status: bool,
    pub portrait: bool,
}

impl Layout {
    /// How many columns and lines of text the talk window holds.
    pub fn talk_page(&self, face: bool) -> (usize, usize) {
        let lines = (self.box_rows - 2) / if self.tall { 2 } else { 1 };
        (self.cols - 2 - if face && self.portrait { FACE_COLS } else { 0 }, lines)
    }

    /// The same for what a friend calls out in battle.
    pub fn shout_page(&self) -> (usize, usize) {
        (self.cols - 2, if self.cols < 28 { 3 } else { 2 })
    }

    pub fn defines(&self) -> String {
        format!(
            "#define RPG_TALL {}\n#define RPG_BOX_ROWS {}\n#define RPG_TALK_AT {} /* 0 away from the player, 1 bottom, 2 top */\n\
             #define RPG_COMMANDS_RIGHT {}\n#define RPG_STATUS {}\n#define RPG_FACES {}\n#define RPG_FACE_COLS {FACE_COLS}\n",
            self.tall as u8, self.box_rows, self.talk, self.commands_right as u8, self.status as u8, self.portrait as u8
        )
    }
}

/// Who says a line such as `ANNA: HELLO!`, and what: a short name, then a colon and a space.
/// The engine's `rpg_named` has the same rule.
pub fn speaker(line: &str) -> Option<(&str, &str)> {
    let at = line.find(": ").filter(|&at| (1..=14).contains(&at))?;
    Some((&line[..at], line[at + 2..].trim_start()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::retro::look::Looks;
    use crate::rune_parser::parse_rune;

    fn read(text: &str) -> Result<(Screens, Looks)> {
        let doc = parse_rune(&format!("#!RUNE\n{text}")).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok((Screens::read(&doc)?, Looks::read(&doc)?))
    }
    fn on(text: &str, chipset: Chipset) -> Layout {
        let (screens, looks) = read(text).unwrap();
        screens.on(chipset, &looks.or_plain(chipset).unwrap())
    }

    #[test]
    fn defaults_fit_every_console() {
        assert_eq!(on("", Chipset::Gb).talk_page(true), (18, 5));
        assert_eq!(on("", Chipset::Nes).box_rows, 8);
        let tall = "@Look/a\nfont = tall\nportrait = left\n";
        assert_eq!(on(tall, Chipset::Snes).talk_page(true), (25, 3));
        assert_eq!(on(tall, Chipset::Snes).talk_page(false), (30, 3));
        assert_eq!(on(tall, Chipset::Sms).talk_page(true), (30, 5));
    }

    #[test]
    fn the_closest_setting_wins() {
        let text = "@Screen/talk/gb\nwindow = top\n@Screen/talk\nwindow = bottom\nlines = 4\n@Screen/talk/handheld\nlines = 2\n";
        assert_eq!((on(text, Chipset::Gb).talk, on(text, Chipset::Gb).box_rows), (2, 4));
        assert_eq!((on(text, Chipset::Snes).talk, on(text, Chipset::Snes).box_rows), (1, 6));
    }

    #[test]
    fn mistakes_say_what_to_change() {
        let error = |t: &str| format!("{:#}", read(t).unwrap_err());
        assert!(error("@Screen/shop\nwindow = top\n").contains("Screens are: talk, battle, room"));
        assert!(error("@Screen/talk\nside = top\n").contains("Settings are: window, lines"));
        assert!(error("@Screen/talk\nwindow = left\n").contains("must be auto or bottom or top, got 'left'"));
        assert!(error("@Screen/talk/web\nlines = 2\n").contains("lays out its own windows"));
    }

    #[test]
    fn names_are_short() {
        assert_eq!(speaker("ANNA: HELLO!"), Some(("ANNA", "HELLO!")));
        assert_eq!(speaker("FOUND SHARPIE MIXTAPE: 'METAL'"), None);
        assert_eq!(speaker("IT IS 10:30"), None);
    }
}
