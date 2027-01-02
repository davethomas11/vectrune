//! Looks: how a game's windows, text, and cursor are drawn on each console.
//!
//! A game describes its look once as `@Look/<name>`. Each console then gets the nearest version
//! it can show, and `@Look/<name>/<console or family>` changes single settings where that is not
//! good enough. The web preview draws its own windows, so a look never changes it.
//!
//! Everything here is made of 8x8 tiles whose pixels are [`Ink`]s, not colors. A console with
//! four colors to a palette and one with sixteen can then number the same tiles differently.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::picture::{hardware_color, luma};
use crate::apps::retro::targets::TargetFamily;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Context, Result};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use serde_json::Value as Json;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// 8x8 letters.
    Small,
    /// 8x16 letters, two tiles high.
    Tall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    None,
    Line,
    Double,
    Rounded,
}

/// What a pixel of a window is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// Outside the window: whatever is behind it.
    Clear,
    Fill,
    /// The frame's outer line, then its inner one.
    Border,
    Inner,
    Text,
    Shadow,
    Bar,
}

pub type Tile = [Ink; 64];

/// A look as one console shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub font: Font,
    pub frame: Frame,
    pub text: u32,
    pub highlight: u32,
    /// Only where a console has colors to spare.
    pub shadow: Option<u32>,
    /// The outer line of the frame, then the inner one.
    pub border: [u32; 2],
    /// Top and bottom. They are equal on a console that shows one flat color.
    pub fill: [u32; 2],
    pub bar: u32,
    /// An 8x8 sprite of the game, or none for the built-in arrow.
    pub cursor: Option<String>,
    /// Show who is talking beside what they say.
    pub portrait: bool,
}

const KEYS: &[&str] =
    &["font", "frame", "text", "highlight", "shadow", "border", "fill", "bar", "cursor", "portrait"];

type Settings = HashMap<String, Value>;

/// The `@Look` of a game: at most one, with its changes for single consoles.
#[derive(Debug, Clone, Default)]
pub struct Looks {
    pub name: Option<String>,
    base: Settings,
    families: Vec<(TargetFamily, Settings)>,
    consoles: BTreeMap<Chipset, Settings>,
}

impl Looks {
    pub fn read(doc: &RuneDocument) -> Result<Looks> {
        let mut out = Looks::default();
        let mut changes = Vec::new();
        for s in doc.sections.iter().filter(|s| s.path.first().map(String::as_str) == Some("Look")) {
            let label = s.path.join("/");
            ensure!((2..=3).contains(&s.path.len()), "Expected @Look/<name> or @Look/<name>/<console>, got @{label}");
            for key in s.kv.keys().chain(s.series.keys()) {
                ensure!(KEYS.contains(&key.as_str()), "@{label}: unknown setting '{key}'. Settings are: {}", KEYS.join(", "));
            }
            let Some(console) = s.path.get(2) else {
                if let Some(first) = &out.name {
                    bail!("A game has one look, and this one has @Look/{first} and @{label}");
                }
                out.name = Some(s.path[1].clone());
                out.base = s.kv.clone();
                continue;
            };
            changes.push((s.path[1].clone(), label.clone()));
            if console.eq_ignore_ascii_case("web") {
                bail!("@{label}: the web preview draws its own windows, so a look has nothing to change there");
            } else if let Some(family) = TargetFamily::parse(console) {
                out.families.push((family, s.kv.clone()));
            } else {
                let chipset = Chipset::parse(console).with_context(|| format!("@{label}"))?;
                ensure!(out.consoles.insert(chipset, s.kv.clone()).is_none(), "@{label} is declared twice");
            }
        }
        for (name, label) in changes {
            ensure!(out.name.as_ref() == Some(&name), "@{label} changes @Look/{name}, which does not exist");
        }
        Ok(out)
    }

    /// The look on one console, or `None` for a game without one.
    pub fn on(&self, chipset: Chipset) -> Result<Option<Look>> {
        let Some(name) = &self.name else { return Ok(None) };
        let mut kv = self.base.clone();
        for (_, more) in self.families.iter().filter(|(f, _)| f.matches(chipset)) {
            kv.extend(more.clone());
        }
        kv.extend(self.consoles.get(&chipset).cloned().unwrap_or_default());
        fit(&kv, chipset).with_context(|| format!("@Look/{name} on {}", chipset.id())).map(Some)
    }

    /// Find mistakes on every console the game is for.
    pub fn check(&self, supported: &[Chipset], has_sprite: impl Fn(&str) -> bool) -> Result<()> {
        for &chipset in supported {
            if let Some(Look { cursor: Some(sprite), .. }) = self.on(chipset)? {
                ensure!(has_sprite(&sprite), "@Look on {}: cursor is arrow or a @Sprite, and there is no sprite '{sprite}'", chipset.id());
            }
        }
        Ok(())
    }
}

/// Consoles with at least fifteen colors in a palette and room for a second set of letters.
fn is_rich(chipset: Chipset) -> bool {
    matches!(chipset, Chipset::Snes | Chipset::Genesis | Chipset::Gba)
}

fn word<'a>(kv: &'a Settings, key: &str, default: &'a str) -> Result<String> {
    match kv.get(key) {
        None => Ok(default.to_string()),
        Some(v) => match plain(v) {
            Json::String(s) => Ok(s),
            other => Ok(other.to_string()),
        },
    }
}

fn plain(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| Json::String(s.trim().to_string())),
        other => other.to_json(),
    }
}

/// One color, or two in a list. One color counts for both.
fn colors(kv: &Settings, key: &str, default: [u32; 2]) -> Result<[u32; 2]> {
    let Some(value) = kv.get(key) else { return Ok(default) };
    let one = |v: &Json| {
        v.as_str()
            .and_then(|s| s.strip_prefix('#'))
            .filter(|h| h.len() == 6)
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .with_context(|| format!("{key} must be a color such as \"#ffcc00\", got {v}"))
    };
    match plain(value) {
        Json::Array(list) => {
            ensure!((1..=2).contains(&list.len()), "{key} takes one or two colors, got {}", list.len());
            Ok([one(&list[0])?, one(&list[list.len() - 1])?])
        }
        v => one(&v).map(|c| [c, c]),
    }
}

fn color(kv: &Settings, key: &str, default: u32) -> Result<u32> {
    let [a, b] = colors(kv, key, [default; 2])?;
    ensure!(a == b, "{key} takes one color");
    Ok(a)
}

fn choose<T: Copy>(kv: &Settings, key: &str, options: &[(&str, T)]) -> Result<T> {
    let got = word(kv, key, options[0].0)?;
    options.iter().find(|(name, _)| *name == got).map(|(_, v)| *v).with_context(|| {
        format!("{key} must be {}, got '{got}'", options.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(" or "))
    })
}

/// The least difference in brightness that still reads well on an old screen.
const READABLE: u32 = 70;

fn fit(kv: &Settings, chipset: Chipset) -> Result<Look> {
    let rich = is_rich(chipset);
    let show = |c: u32| hardware_color(chipset, c);
    let apart = |a: u32, b: u32| luma(a).abs_diff(luma(b)) >= READABLE;

    let mut font = choose(kv, "font", &[("small", Font::Small), ("tall", Font::Tall)])?;
    let frame = choose(
        kv,
        "frame",
        &[("line", Frame::Line), ("double", Frame::Double), ("rounded", Frame::Rounded), ("none", Frame::None)],
    )?;
    let text = color(kv, "text", 0xFFFFFF)?;
    let mut fill = colors(kv, "fill", [0x000000; 2])?;
    let border = colors(kv, "border", [text; 2])?;
    let highlight = color(kv, "highlight", text)?;
    let bar = color(kv, "bar", border[1])?;
    let shadow = kv.contains_key("shadow").then(|| color(kv, "shadow", 0)).transpose()?;
    let cursor = Some(word(kv, "cursor", "arrow")?).filter(|c| c != "arrow");
    let portrait = choose(kv, "portrait", &[("none", false), ("left", true)])?;

    if !rich {
        font = Font::Small;
        // One flat color: the end of the fade that is easier to read on.
        let best = if luma(text).abs_diff(luma(fill[0])) > luma(text).abs_diff(luma(fill[1])) { fill[0] } else { fill[1] };
        fill = [best; 2];
    }
    let fill = fill.map(show);
    // A console may not have both colors. Text that would fade into its window turns black or white.
    let legible = |c: u32| {
        let c = show(c);
        if fill.iter().all(|&f| apart(c, f)) {
            return c;
        }
        let (dark, light) = (show(0x000000), show(0xFFFFFF));
        if luma(fill[0]) + luma(fill[1]) < 256 { light } else { dark }
    };
    ensure!(
        fill.iter().all(|&f| apart(legible(text), f)),
        "no text color reads well on a fill from #{:06x} to #{:06x}. Bring the two closer together",
        fill[0],
        fill[1]
    );
    Ok(Look {
        font,
        frame,
        text: legible(text),
        highlight: legible(highlight),
        shadow: shadow.filter(|_| rich).map(show),
        border: [legible(border[0]), show(border[1])],
        fill,
        bar: if apart(show(bar), fill[1]) { show(bar) } else { legible(bar) },
        cursor,
        portrait,
    })
}

/// Where a tile sits in a window, in the order of [`Look::frame_tiles`].
pub const TOP_LEFT: usize = 0;
pub const TOP: usize = 1;
pub const TOP_RIGHT: usize = 2;
pub const LEFT: usize = 3;
pub const MIDDLE: usize = 4;
pub const RIGHT: usize = 5;
pub const BOTTOM_LEFT: usize = 6;
pub const BOTTOM: usize = 7;
pub const BOTTOM_RIGHT: usize = 8;

/// How many tiles a bar's piece has: empty to full in steps of two pixels.
pub const BAR_STEPS: usize = 5;

impl Look {
    /// The color of an ink. A faded fill starts with its top color.
    pub fn color(&self, ink: Ink) -> u32 {
        match ink {
            Ink::Clear | Ink::Fill => self.fill[0],
            Ink::Border => self.border[0],
            Ink::Inner => self.border[1],
            Ink::Text => self.text,
            Ink::Shadow => self.shadow.unwrap_or(self.fill[1]),
            Ink::Bar => self.bar,
        }
    }

    /// The nine pieces a window of any size is built from.
    pub fn frame_tiles(&self) -> [Tile; 9] {
        // Draw the smallest window that has every piece, then cut it up.
        const N: usize = 24;
        let round = self.frame == Frame::Rounded;
        let pixel = |x: usize, y: usize| {
            let (dx, dy) = (x.min(N - 1 - x), y.min(N - 1 - y));
            let edge = dx.min(dy);
            // A rounded corner steps in by one pixel.
            let ring = if round && dx == dy && (1..=2).contains(&dx) { dx - 1 } else { edge };
            match (self.frame, ring) {
                (Frame::None, _) => Ink::Fill,
                (_, 0) => Ink::Clear,
                (_, 1) => Ink::Border,
                (Frame::Rounded, 2) => Ink::Inner,
                (Frame::Double, 3) => Ink::Inner,
                _ => Ink::Fill,
            }
        };
        std::array::from_fn(|n| std::array::from_fn(|i| pixel(n % 3 * 8 + i % 8, n / 3 * 8 + i / 8)))
    }

    /// A letter on the window's fill: one tile, or an upper and a lower one in the tall font.
    pub fn letter(&self, ch: char) -> Vec<Tile> {
        let rows = BASIC_FONTS.get(ch).unwrap_or([0; 8]);
        // The tall font repeats the middle of each letter and keeps its ends thin.
        let lines: Vec<u8> = match self.font {
            Font::Small => rows.to_vec(),
            Font::Tall => {
                let stretched = [0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6].map(|r: usize| rows[r]);
                [&[0, 0][..], &stretched, &[rows[7], 0]].concat()
            }
        };
        let on = |x: usize, y: usize| lines[y] >> x & 1 == 1;
        let ink = |x: usize, y: usize| {
            if on(x, y) {
                Ink::Text
            } else if self.shadow.is_some() && x > 0 && y > 0 && on(x - 1, y - 1) {
                Ink::Shadow
            } else {
                Ink::Fill
            }
        };
        (0..lines.len() / 8).map(|t| std::array::from_fn(|i| ink(i % 8, t * 8 + i / 8))).collect()
    }

    /// One 8-pixel piece of a health or time bar, from empty to full.
    pub fn bar_tiles(&self) -> [Tile; BAR_STEPS] {
        std::array::from_fn(|n| {
            std::array::from_fn(|i| match i / 8 {
                1 | 6 => Ink::Border,
                2..=5 if i % 8 < n * 2 => Ink::Bar,
                2..=5 if self.shadow.is_some() => Ink::Shadow,
                _ => Ink::Fill,
            })
        })
    }

    /// The built-in cursor, for a look that does not name a sprite.
    pub fn arrow_tile(&self) -> Tile {
        std::array::from_fn(|i| {
            let (x, y) = (i % 8, i / 8);
            if x >= 1 && y < 7 && x - 1 <= y.min(6 - y) { Ink::Text } else { Ink::Fill }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    fn looks(text: &str) -> Result<Looks> {
        Looks::read(&parse_rune(&format!("#!RUNE\n{text}")).map_err(|e| anyhow::anyhow!("{e:?}"))?)
    }
    fn on(text: &str, chipset: Chipset) -> Look {
        looks(text).unwrap().on(chipset).unwrap().unwrap()
    }
    fn error(text: &str) -> String {
        match looks(text).and_then(|l| l.check(&RPG_CONSOLES, |s| s == "pick")) {
            Ok(()) => panic!("no error"),
            Err(e) => format!("{e:#}"),
        }
    }
    const RPG_CONSOLES: [Chipset; 9] = [
        Chipset::Nes, Chipset::Sms, Chipset::Pce, Chipset::Genesis, Chipset::Gb, Chipset::Gg, Chipset::Snes,
        Chipset::Gbc, Chipset::Gba,
    ];
    const YAK: &str = r##"
@Look/yak
font = tall
text = "#f5fbff"
shadow = "#101030"
highlight = "#ffe066"
frame = rounded
border = ["#ffffff", "#8cc8ff"]
fill = ["#3c50b8", "#101848"]
bar = "#3484ec"
cursor = pick
portrait = left
"##;

    #[test]
    fn a_game_without_a_look_has_none() {
        assert_eq!(looks("@App\ntype = retro\n").unwrap().on(Chipset::Snes).unwrap(), None);
    }

    #[test]
    fn each_console_gets_what_it_can_show() {
        let snes = on(YAK, Chipset::Snes);
        assert_eq!((snes.font, snes.shadow.is_some(), snes.portrait), (Font::Tall, true, true));
        assert_ne!(snes.fill[0], snes.fill[1]);
        assert_eq!(snes.cursor.as_deref(), Some("pick"));
        for chipset in [Chipset::Nes, Chipset::Gb, Chipset::Sms, Chipset::Pce] {
            let look = on(YAK, chipset);
            assert_eq!((look.font, look.shadow), (Font::Small, None), "{}", chipset.id());
            assert_eq!(look.fill[0], look.fill[1]);
        }
    }

    #[test]
    fn text_reads_well_on_every_console() {
        for chipset in RPG_CONSOLES {
            for text in [YAK, "@Look/gray\ntext = \"#808080\"\nfill = \"#707070\"\n"] {
                let look = on(text, chipset);
                for c in [look.text, look.highlight, look.border[0]] {
                    assert!(look.fill.iter().all(|&f| luma(c).abs_diff(luma(f)) >= READABLE), "{}: {look:x?}", chipset.id());
                }
            }
        }
    }

    #[test]
    fn a_console_beats_its_family_and_both_beat_the_look() {
        let text = format!("{YAK}\n@Look/yak/snes\nframe = double\n@Look/yak/16bit\nframe = line\nfont = small\n");
        let snes = on(&text, Chipset::Snes);
        assert_eq!((snes.frame, snes.font), (Frame::Double, Font::Small));
        assert_eq!(on(&text, Chipset::Genesis).frame, Frame::Line);
        assert_eq!(on(&text, Chipset::Nes).frame, Frame::Rounded);
    }

    #[test]
    fn mistakes_say_what_to_change() {
        assert!(error("@Look/a\nfnt = tall\n").contains("unknown setting 'fnt'. Settings are: font"));
        assert!(error("@Look/a\nframe = wavy\n").contains("frame must be line or double or rounded or none, got 'wavy'"));
        assert!(error("@Look/a\ntext = red\n").contains("text must be a color such as"));
        assert!(error("@Look/a\ncursor = sword\n").contains("no sprite 'sword'"));
        assert!(error("@Look/a\nfont = small\n@Look/b\nfont = tall\n").contains("A game has one look"));
        assert!(error("@Look/a\nfont = small\n@Look/b/nes\nfont = tall\n").contains("which does not exist"));
        assert!(error("@Look/a\nfont = small\n@Look/a/web\nfont = tall\n").contains("draws its own windows"));
        assert!(error("@Look/a\nfill = [\"#000000\", \"#ffffff\"]\n").contains("no text color reads well"));
    }

    #[test]
    fn frames_join_up() {
        for frame in ["line", "double", "rounded", "none"] {
            let t = on(&format!("@Look/a\nframe = {frame}\n"), Chipset::Snes).frame_tiles();
            let column = |n: usize, x: usize| (0..8).map(|y| t[n][y * 8 + x]).collect::<Vec<_>>();
            let row = |n: usize, y: usize| t[n][y * 8..][..8].to_vec();
            assert_eq!(column(TOP_LEFT, 7), column(TOP, 0), "{frame}");
            assert_eq!(column(TOP, 7), column(TOP_RIGHT, 0), "{frame}");
            assert_eq!(row(TOP_LEFT, 7), row(LEFT, 0), "{frame}");
            assert_eq!(row(RIGHT, 7), row(BOTTOM_RIGHT, 0), "{frame}");
            assert!(t[MIDDLE].iter().all(|&i| i == Ink::Fill));
        }
    }

    #[test]
    fn letters_and_bars() {
        let (snes, nes) = (on(YAK, Chipset::Snes), on(YAK, Chipset::Nes));
        assert_eq!((snes.letter('A').len(), nes.letter('A').len()), (2, 1));
        assert!(snes.letter('A')[0].contains(&Ink::Shadow) && !nes.letter('A')[0].contains(&Ink::Shadow));
        assert!(nes.letter(' ')[0].iter().all(|&i| i == Ink::Fill));
        let full = |t: &Tile| t.iter().filter(|&&i| i == Ink::Bar).count();
        assert_eq!(nes.bar_tiles().iter().map(full).collect::<Vec<_>>(), [0, 8, 16, 24, 32]);
    }

    /// `LOOK_SHEET=out.ppm cargo test --lib look_sheet` draws a window on every console.
    #[test]
    fn look_sheet() {
        let Ok(path) = std::env::var("LOOK_SHEET") else { return };
        let (w, h) = (19 * 8, RPG_CONSOLES.len() * 64);
        let mut px = vec![0x404040u32; w * h];
        for (n, chipset) in RPG_CONSOLES.into_iter().enumerate() {
            let look = on(YAK, chipset);
            let mut put = |t: &Tile, col: usize, row: usize| {
                for (i, &ink) in t.iter().enumerate().filter(|(_, &i)| i != Ink::Clear) {
                    let (x, y) = (col * 8 + i % 8, row * 8 + i / 8);
                    let fade = (y.saturating_sub(4)) as u32 * 8 / 48;
                    let mix = |s: u32| {
                        let (a, b) = (look.fill[0] >> s & 255, look.fill[1] >> s & 255);
                        ((a * (8 - fade.min(8)) + b * fade.min(8)) / 8) << s
                    };
                    px[(n * 64 + y) * w + x] = if ink == Ink::Fill { mix(16) | mix(8) | mix(0) } else { look.color(ink) };
                }
            };
            let frame = look.frame_tiles();
            for row in 0..7 {
                for col in 0..19 {
                    let at = |v: usize, last: usize| if v == 0 { 0 } else if v == last { 2 } else { 1 };
                    put(&frame[at(row, 6) * 3 + at(col, 18)], col, row);
                }
            }
            let name = format!("{} FIGHT 58!", chipset.id().to_uppercase());
            for (i, ch) in name.chars().enumerate() {
                for (half, t) in look.letter(ch).iter().enumerate() {
                    put(t, 2 + i, 1 + half);
                }
            }
            put(&look.arrow_tile(), 1, 1);
            for i in 0..8 {
                put(&look.bar_tiles()[if i < 5 { 4 } else if i == 5 { 2 } else { 0 }], 2 + i, 4);
            }
        }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        out.extend(px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::write(path, out).unwrap();
    }
}
