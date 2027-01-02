//! Pictures: battle backdrops and cut-scene art.
//!
//! A game paints each `@Picture/<id>` once, as a list of steps on a stage 160 wide and 80 high.
//! [`Painter`] draws the steps at a console's own resolution, and [`fit`] then reduces the result
//! to what that console can really show: its colors, its palettes, and its number of tiles. The web
//! preview and the ROMs use the same fitted picture.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::NES_MASTER_PALETTE;
use crate::apps::retro::rpg::{RetroRpgData, RpgCutscene};
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, HashMap};

pub const STAGE_W: f32 = 160.0;
pub const STAGE_H: f32 = 80.0;

/// What a console can show behind a battle or in a cut scene.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Background palettes a picture may use, and the colors in each besides the shared one.
    pub palettes: usize,
    pub colors: usize,
    /// Every palette starts with this color, as on the NES. Elsewhere each color is free.
    pub shared_black: bool,
    /// Tiles per side of the square that shares one palette.
    pub block: usize,
    /// Different 8x8 tiles in one picture.
    pub tiles: usize,
    /// The console can mirror a tile.
    pub flips: bool,
    /// In-between shades painted into a fade: 1 dithers the named colors only.
    pub shades: usize,
}

/// Limits of each console that has an RPG, with room left for the font, text, and sprites.
pub fn limits(chipset: Chipset) -> Limits {
    let l = |palettes, colors, shared_black, block, tiles, flips, shades| Limits {
        palettes, colors, shared_black, block, tiles, flips, shades,
    };
    match chipset {
        Chipset::Gb => l(1, 4, false, 32, 160, false, 1),
        Chipset::Gbc => l(6, 4, false, 1, 160, true, 2),
        Chipset::Nes => l(3, 3, true, 2, 160, false, 1),
        Chipset::Sms => l(1, 12, false, 32, 160, true, 2),
        Chipset::Gg => l(1, 12, false, 32, 160, true, 2),
        Chipset::Pce => l(6, 15, false, 1, 256, false, 3),
        Chipset::Genesis => l(2, 15, false, 1, 320, true, 3),
        Chipset::Snes => l(6, 15, false, 1, 320, true, 5),
        Chipset::Gba => l(8, 15, false, 1, 320, true, 5),
        _ => l(4, 15, false, 1, 320, true, 4),
    }
}

/// The nearest color the console can make.
pub fn hardware_color(chipset: Chipset, rgb: u32) -> u32 {
    let level = |v: u32, max: u32| (v * max + 127) / 255 * 255 / max;
    let each = |max: u32| level(rgb >> 16 & 255, max) << 16 | level(rgb >> 8 & 255, max) << 8 | level(rgb & 255, max);
    match chipset {
        Chipset::Nes => closest_hue(rgb, NES_COLORS.iter().map(|&i| NES_MASTER_PALETTE[i as usize])),
        Chipset::Gb => GB_SHADES[(luma(rgb) as usize * 4 / 256).min(3)],
        Chipset::Sms => closest_hue(rgb, (0..64).map(|n| (n >> 4) * 0x55_0000 | (n >> 2 & 3) * 0x5500 | (n & 3) * 0x55)),
        Chipset::Gg => each(15),
        Chipset::Genesis | Chipset::Pce => each(7),
        _ => each(31),
    }
}

/// The NES colors worth using: one black, and none of the repeated ones.
const NES_COLORS: [u8; 53] = [
    0x0F, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x10, 0x11, 0x12, 0x13, 0x14,
    0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A,
    0x2B, 0x2C, 0x2D, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C,
];

/// The palette byte of a color that [`hardware_color`] returned for the NES.
pub fn nes_color_byte(rgb: u32) -> u8 {
    NES_COLORS.iter().copied().find(|&i| NES_MASTER_PALETTE[i as usize] == rgb).unwrap_or(0x0F)
}

/// With few colors to choose from, keeping the hue matters more than the exact brightness: a
/// brown should turn orange or dark red before it turns gray.
fn closest_hue(rgb: u32, colors: impl Iterator<Item = u32>) -> u32 {
    let split = |c: u32| {
        let (r, g, b) = ((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32);
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        (y, r - y, b - y)
    };
    let (y, r, b) = split(rgb);
    let strength = (r * r + b * b).sqrt();
    colors
        .map(|c| {
            let (cy, cr, cb) = split(c);
            let other = (cr * cr + cb * cb).sqrt();
            // Turning the hue, or losing it, counts on top of the plain difference.
            let turn = if strength > 12.0 { 1.0 - (r * cr + b * cb) / (strength * other.max(1.0)) } else { 0.0 };
            let gap = (y - cy).powi(2) + 0.8 * ((r - cr).powi(2) + (b - cb).powi(2));
            (gap + turn * strength.min(60.0) * 45.0, c)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(0, |(_, c)| c)
}

/// Game Boy screen colors, dark to light.
pub const GB_SHADES: [u32; 4] = [0x0F380F, 0x306230, 0x8BAC0F, 0x9BBC0F];

pub fn luma(rgb: u32) -> u32 {
    ((rgb >> 16 & 255) * 299 + (rgb >> 8 & 255) * 587 + (rgb & 255) * 114) / 1000
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) as f32 + ((b >> s & 255) as f32 - (a >> s & 255) as f32) * t).round() as u32;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

/// Squared distance, weighted for how well eyes tell each channel apart.
fn distance(a: u32, b: u32) -> u32 {
    let d = |s: u32| (a >> s & 255) as i32 - (b >> s & 255) as i32;
    (3 * d(16) * d(16) + 5 * d(8) * d(8) + 2 * d(0) * d(0)) as u32
}

// ---------------------------------------------------------------------------------------------
// Reading

#[derive(Debug, Clone)]
enum Ink {
    Named(String),
    Rgb(u32),
}

#[derive(Debug, Clone, Default)]
struct Step {
    verb: String,
    name: String,
    inks: Vec<Ink>,
    points: Vec<(f32, f32)>,
    /// One for each point, or one for all of them.
    sizes: Vec<(f32, f32)>,
    numbers: Vec<f32>,
    every: Option<f32>,
    mirror: bool,
    /// Painted only on the tick (0) or the tock (1), which take turns on screen.
    beat: Option<usize>,
    /// How many of the pixels are painted, out of 16.
    cover: u32,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub id: String,
    pub banner: Option<String>,
    colors: BTreeMap<String, u32>,
    steps: Vec<Step>,
}

#[derive(Debug, Clone)]
struct Art {
    w: usize,
    h: usize,
    pixels: Vec<Option<u32>>,
}

/// Every `@Picture` of a game, and the sprites they show.
#[derive(Debug, Clone, Default)]
pub struct Pictures {
    pub all: BTreeMap<String, Picture>,
    sprites: HashMap<String, Art>,
}

fn words(value: &Value) -> String {
    match value {
        Value::String(s) => serde_json::from_str::<String>(s).unwrap_or_else(|_| s.trim().trim_matches('"').to_string()),
        other => other.to_json().to_string(),
    }
}

fn hex(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

fn pair(s: &str, by: char) -> Option<(f32, f32)> {
    let (a, b) = s.split_once(by)?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

const VERBS: &[&str] =
    &["fill", "fade", "box", "oval", "shape", "line", "glow", "dots", "peaks", "hills", "sprite", "draw"];

fn parse_step(text: &str) -> Result<Step> {
    let mut it = text.split_whitespace();
    let verb = it.next().context("empty step")?.to_string();
    ensure!(VERBS.contains(&verb.as_str()), "unknown step '{verb}'; use one of {}", VERBS.join(", "));
    let mut step = Step { cover: 16, ..Step::default() };
    if verb == "sprite" || verb == "draw" {
        step.name = it.next().with_context(|| format!("{verb} needs a name"))?.to_string();
    }
    step.verb = verb;
    while let Some(w) = it.next() {
        match w {
            "every" => {
                let n: f32 = it.next().and_then(|n| n.parse().ok()).context("every needs a distance, such as every 24")?;
                ensure!(n >= 1.0, "every needs a distance of 1 or more");
                step.every = Some(n);
            }
            "mirror" => step.mirror = true,
            "tick" => step.beat = Some(0),
            "tock" => step.beat = Some(1),
            "half" => step.cover = 8,
            "faint" => step.cover = 4,
            "thick" => step.cover = 12,
            _ => {
                if let Some(c) = hex(w) {
                    step.inks.push(Ink::Rgb(c));
                } else if let Some(p) = pair(w, ',') {
                    step.points.push(p);
                } else if let Some(s) = pair(w, 'x') {
                    step.sizes.push(s);
                } else if let Ok(n) = w.parse() {
                    step.numbers.push(n);
                } else {
                    ensure!(w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'), "cannot read '{w}'");
                    step.inks.push(Ink::Named(w.to_string()));
                }
            }
        }
    }
    let need = |ok: bool, what: &str| -> Result<()> {
        ensure!(ok, "{} needs {what}", step.verb);
        Ok(())
    };
    match step.verb.as_str() {
        "fill" => need(!step.inks.is_empty(), "a color")?,
        "fade" => need(step.numbers.len() == 2 && step.inks.len() >= 2, "a top, a bottom, and two or more colors")?,
        "box" | "oval" | "glow" => {
            need(!step.points.is_empty() && !step.sizes.is_empty() && !step.inks.is_empty(), "a place, a size, and a color")?
        }
        "dots" => need(
            step.points.len() == 1 && !step.sizes.is_empty() && !step.numbers.is_empty() && !step.inks.is_empty(),
            "a count, a place, a size, and a color",
        )?,
        "shape" => need(step.points.len() >= 3 && !step.inks.is_empty(), "a color and three or more points")?,
        "line" => need(step.points.len() >= 2 && !step.inks.is_empty(), "a color and two or more points")?,
        "peaks" | "hills" => need(step.numbers.len() == 3 && !step.inks.is_empty(), "a base, a height, a width, and a color")?,
        "sprite" => need(step.points.len() == 1 && step.numbers.len() == 1, "a place and a height")?,
        _ => {}
    }
    Ok(step)
}

impl Pictures {
    pub fn read(doc: &RuneDocument) -> Result<Pictures> {
        let mut out = Pictures::default();
        for section in doc.sections.iter().filter(|s| s.path.first().map(String::as_str) == Some("Picture")) {
            ensure!(section.path.len() == 2, "Expected @Picture/<id>");
            let id = section.path[1].clone();
            let mut pic = Picture { id: id.clone(), banner: None, colors: BTreeMap::new(), steps: Vec::new() };
            for (key, value) in &section.kv {
                let value = words(value);
                if key == "banner" {
                    pic.banner = Some(value);
                } else {
                    let rgb = hex(&value)
                        .with_context(|| format!("@Picture/{id}: {key} must be a color such as \"#ffcc00\", got {value}"))?;
                    pic.colors.insert(key.clone(), rgb);
                }
            }
            let paint = section.series.get("paint").with_context(|| format!("@Picture/{id}: missing paint:"))?;
            for (n, step) in paint.iter().enumerate() {
                let text = words(step);
                pic.steps.push(parse_step(&text).with_context(|| format!("@Picture/{id}: step {} \"{text}\"", n + 1))?);
            }
            ensure!(out.all.insert(id.clone(), pic).is_none(), "@Picture/{id} is declared twice");
        }
        if out.all.is_empty() {
            return Ok(out);
        }
        out.read_sprites(doc);
        for pic in out.all.values() {
            out.check(pic, &pic.colors, 0).with_context(|| format!("@Picture/{}", pic.id))?;
        }
        Ok(out)
    }

    /// Find unknown names before anything is drawn.
    fn check(&self, pic: &Picture, colors: &BTreeMap<String, u32>, depth: usize) -> Result<()> {
        ensure!(depth < 8, "draws itself");
        for step in &pic.steps {
            for ink in &step.inks {
                if let Ink::Named(n) = ink {
                    ensure!(colors.contains_key(n), "unknown color '{n}' in {}", step.verb);
                }
            }
            match step.verb.as_str() {
                "sprite" => ensure!(self.sprite(&step.name).is_some(), "unknown @Sprite/{}", step.name),
                "draw" => {
                    let part = self.all.get(&step.name).with_context(|| format!("unknown @Picture/{}", step.name))?;
                    self.check(part, &with_colors(part, colors), depth + 1)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn read_sprites(&mut self, doc: &RuneDocument) {
        let mut palettes: HashMap<String, HashMap<u8, u32>> = HashMap::new();
        for s in doc.sections.iter().filter(|s| s.path.first().map(String::as_str) == Some("Palette")) {
            let Some(colors) = s.kv.get("colors").map(words) else { continue };
            let Ok(colors) = serde_json::from_str::<HashMap<String, String>>(&colors) else { continue };
            palettes.insert(
                s.path[1..].join("/"),
                colors.iter().filter_map(|(k, v)| Some((*k.as_bytes().first()?, hex(v)?))).collect(),
            );
        }
        for s in doc.sections.iter().filter(|s| s.path.first().map(String::as_str) == Some("Sprite")) {
            let (Some(rows), Some(pal)) = (s.series.get("pixels"), s.kv.get("palette").map(words)) else { continue };
            let rich = s.path.last().is_some_and(|l| l == "16bit" || l == "battle16");
            let Some(pal) = (if rich { palettes.get(&format!("{pal}/snes")) } else { None }).or_else(|| palettes.get(&pal))
            else {
                continue;
            };
            let rows: Vec<String> = rows.iter().map(words).collect();
            let w = rows.iter().map(String::len).max().unwrap_or(0);
            let pixels = rows
                .iter()
                .flat_map(|r| (0..w).map(|x| r.as_bytes().get(x).and_then(|b| pal.get(b)).copied()))
                .collect();
            self.sprites.insert(s.path[1..].join("/"), Art { w, h: rows.len(), pixels });
        }
    }

    /// The most detailed drawing of a sprite.
    fn sprite(&self, name: &str) -> Option<&Art> {
        ["/battle16", "/16bit", ""].iter().find_map(|end| self.sprites.get(&format!("{name}{end}")))
    }
}

/// A part's own colors, with the ones that the picture drawing it also names taken from there.
fn with_colors(part: &Picture, outer: &BTreeMap<String, u32>) -> BTreeMap<String, u32> {
    let mut colors = outer.clone();
    for (k, v) in &part.colors {
        colors.entry(k.clone()).or_insert(*v);
    }
    colors
}

// ---------------------------------------------------------------------------------------------
// Painting

#[derive(Debug, Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<u32>,
}

/// 4x4 ordered dither, 0..16.
fn bayer(x: usize, y: usize) -> u32 {
    const B: [u32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    B[(y & 3) * 4 + (x & 3)]
}

/// A repeatable number 0..1.
fn chance(seed: u32, n: u32) -> f32 {
    let mut v = seed.wrapping_mul(0x9E37_79B9) ^ n.wrapping_mul(0x85EB_CA6B);
    v = (v ^ v >> 15).wrapping_mul(0x2C1B_3C6D);
    v = (v ^ v >> 12).wrapping_mul(0x297A_2D39);
    ((v ^ v >> 15) & 0xFFFF) as f32 / 65536.0
}

/// Where a stage point lands: scaled, then moved.
#[derive(Clone, Copy)]
struct Place {
    scale: f32,
    /// Height of a stage step next to its width; a short, wide screen squeezes the stage a little.
    squeeze: f32,
    x: f32,
    y: f32,
}

pub struct Painter<'a> {
    pictures: &'a Pictures,
    shades: usize,
    canvas: Canvas,
    seed: u32,
    beat: usize,
}

/// The part of the stage to keep when a screen is taller or wider than it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Middle,
    Ground,
}

impl<'a> Painter<'a> {
    /// Paint one beat of a picture `w` by `h` pixels, covering all of it.
    pub fn paint(pictures: &'a Pictures, id: &str, (w, h): (usize, usize), shades: usize, keep: Keep, beat: usize) -> Option<Canvas> {
        let pic = pictures.all.get(id)?;
        let scale = (w as f32 / STAGE_W).max(h as f32 / STAGE_H);
        let squeeze = (h as f32 / STAGE_H / scale).max(0.8);
        let spare = h as f32 - STAGE_H * scale * squeeze;
        let at = Place { scale, squeeze, x: (w as f32 - STAGE_W * scale) / 2.0, y: if keep == Keep::Ground { spare } else { spare / 2.0 } };
        let canvas = Canvas { w, h, pixels: vec![0; w * h] };
        let mut painter = Painter { pictures, shades: shades.max(1), canvas, seed: 1, beat };
        painter.steps(pic, &pic.colors, at);
        Some(painter.canvas)
    }

    fn steps(&mut self, pic: &Picture, colors: &BTreeMap<String, u32>, at: Place) {
        for step in &pic.steps {
            self.seed = self.seed.wrapping_add(1);
            if step.beat.is_some_and(|b| b != self.beat) {
                continue;
            }
            let inks: Vec<u32> = step
                .inks
                .iter()
                .map(|ink| match ink {
                    Ink::Rgb(c) => *c,
                    Ink::Named(n) => colors.get(n).copied().unwrap_or(0),
                })
                .collect();
            let (count, gap) = step.every.map_or((1, 0.0), |n| ((STAGE_W * 1.5 / n) as usize + 1, n));
            for i in 0..count {
                let dx = i as f32 * gap;
                self.step(step, &inks, colors, at, dx, false);
                if step.mirror {
                    self.step(step, &inks, colors, at, dx, true);
                }
            }
        }
    }

    fn step(&mut self, s: &Step, inks: &[u32], colors: &BTreeMap<String, u32>, at: Place, dx: f32, flip: bool) {
        let to = |(x, y): (f32, f32)| {
            let x = if flip { STAGE_W - x - dx } else { x + dx };
            (x * at.scale + at.x, y * at.scale * at.squeeze + at.y)
        };
        let ink = inks.first().copied().unwrap_or(0);
        let cover = s.cover;
        let size = |n: usize| {
            let (w, h) = s.sizes.get(n).or(s.sizes.last()).copied().unwrap_or((0.0, 0.0));
            (w * at.scale, h * at.scale * at.squeeze)
        };
        match s.verb.as_str() {
            "fill" => self.area((0.0, 0.0), (self.canvas.w as f32, self.canvas.h as f32), cover, |_, _| Some(ink)),
            "fade" => {
                let (top, bottom) = (to((0.0, s.numbers[0])).1, to((0.0, s.numbers[1])).1);
                let (shades, width) = (self.shades, self.canvas.w as f32);
                // The first and last colors carry on to the edge of the screen on a taller console.
                let from = if s.numbers[0] <= 0.0 { 0.0 } else { top };
                self.area((0.0, from), (width, bottom), cover, |x, y| {
                    let t = ((y as f32 + 0.5 - top) / (bottom - top)).clamp(0.0, 1.0);
                    let steps = (inks.len() - 1) * shades;
                    let v = t * steps as f32;
                    let low = (v as usize).min(steps - 1);
                    let up = (v - low as f32) * 16.0 > bayer(x, y) as f32 + 0.5;
                    let n = low + up as usize;
                    let (i, part) = (n / shades, n % shades);
                    Some(if part == 0 { inks[i] } else { mix(inks[i], inks[i + 1], part as f32 / shades as f32) })
                });
            }
            "box" => {
                for (n, &p) in s.points.iter().enumerate() {
                    let ((x, y), (w, h)) = (to(p), size(n));
                    let x = if flip { x - w } else { x };
                    self.area((x, y), (x + w, y + h), cover, |_, _| Some(ink));
                }
            }
            "oval" | "glow" => {
                for (n, &p) in s.points.iter().enumerate() {
                    let ((cx, cy), (w, h)) = (to(p), size(n));
                    let (rx, ry) = ((w / 2.0).max(0.5), (h / 2.0).max(0.5));
                    let glow = s.verb == "glow";
                    let inside = |x: usize, y: usize| {
                        let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                        dx * dx + dy * dy
                    };
                    let (from, to) = ((cx - rx, cy - ry), (cx + rx, cy + ry));
                    if glow {
                        let steps = self.shades as f32;
                        let under = self.canvas.clone();
                        self.area(from, to, 16, |x, y| {
                            let bright = ((1.0 - inside(x, y).sqrt()) * cover as f32 / 16.0 * 1.5).clamp(0.0, 1.0) * steps;
                            let up = bright.fract() * 16.0 > bayer(x, y) as f32 + 0.5;
                            let n = bright.floor() + up as u32 as f32;
                            (n > 0.0).then(|| mix(under.pixels[y * under.w + x], ink, n / steps))
                        });
                    } else {
                        self.area(from, to, cover, |x, y| (inside(x, y) <= 1.0).then_some(ink));
                    }
                }
            }
            "shape" => self.polygon(&s.points.iter().map(|&p| to(p)).collect::<Vec<_>>(), ink, cover),
            "line" => {
                let t = (s.numbers.first().copied().unwrap_or(1.0) * at.scale).max(1.0) / 2.0;
                for pair in s.points.windows(2) {
                    let ((x0, y0), (x1, y1)) = (to(pair[0]), to(pair[1]));
                    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(0.01);
                    let (ex, ey) = ((x1 - x0) / len * t, (y1 - y0) / len * t);
                    let (px, py) = (-ey, ex);
                    self.polygon(
                        &[
                            (x0 - ex * 0.5 + px, y0 - ey * 0.5 + py),
                            (x1 + ex * 0.5 + px, y1 + ey * 0.5 + py),
                            (x1 + ex * 0.5 - px, y1 + ey * 0.5 - py),
                            (x0 - ex * 0.5 - px, y0 - ey * 0.5 - py),
                        ],
                        ink,
                        cover,
                    );
                }
            }
            "dots" => {
                let (x, y) = s.points[0];
                let (sw, sh) = s.sizes[0];
                let big = s.numbers.get(1).copied().unwrap_or(1.0) * at.scale;
                for n in 0..s.numbers[0] as u32 {
                    let p = to((x + chance(self.seed, n * 2) * sw, y + chance(self.seed, n * 2 + 1) * sh));
                    let c = inks[n as usize % inks.len()];
                    let (px, py, size) = (p.0.round(), p.1.round(), big.round().max(1.0));
                    self.area((px, py), (px + size, py + size), cover, |_, _| Some(c));
                }
            }
            "peaks" | "hills" => {
                let (base, height, width) = (s.numbers[0], s.numbers[1], s.numbers[2].max(2.0));
                let (seed, sharp) = (self.seed, s.verb == "peaks");
                let shade = inks.get(1).copied();
                let bottom = to((0.0, base)).1;
                for px in 0..self.canvas.w {
                    let sx = (px as f32 + 0.5 - at.x) / at.scale;
                    // Each peak has its own height; the ground line is the highest one at this spot.
                    let mut best = (0.0f32, 1.0f32);
                    let here = (sx / width).floor() as i32;
                    for k in here - 1..=here + 1 {
                        let n = (k + 64) as u32;
                        let mid = (k as f32 + 0.3 + 0.4 * chance(seed, n * 2)) * width;
                        let tall = height * (0.55 + 0.45 * chance(seed, n * 2 + 1));
                        let d = (sx - mid) / (width * 0.75);
                        let v = if sharp { 1.0 - d.abs() } else { 1.0 - d * d };
                        if v * tall > best.0 {
                            best = (v * tall, d);
                        }
                    }
                    let top = bottom - best.0 * at.scale * at.squeeze;
                    let lit = shade.filter(|_| best.1 < 0.0);
                    self.area((px as f32, top), (px as f32 + 1.0, bottom), cover, |_, y| {
                        // The lit side thins out toward the foot of the hill.
                        let deep = (y as f32 - top) / (bottom - top).max(1.0);
                        Some(match lit {
                            Some(c) if (1.0 - deep) * 18.0 > bayer(px, y) as f32 => c,
                            _ => ink,
                        })
                    });
                }
            }
            "sprite" => {
                let Some(art) = self.pictures.sprite(&s.name) else { return };
                let (cx, bottom) = to(s.points[0]);
                let tall = s.numbers[0] * at.scale * at.squeeze;
                // Whole pixels look right; only a very small size needs the exact height.
                let size = if tall >= art.h as f32 { (tall / art.h as f32).round() } else { tall / art.h as f32 };
                let (left, top) = ((cx - art.w as f32 * size / 2.0).round(), (bottom - art.h as f32 * size).round());
                let to = (left + art.w as f32 * size, top + art.h as f32 * size);
                self.area((left, top), to, cover, |x, y| {
                    let col = ((x as f32 + 0.5 - left) / size) as usize;
                    let row = ((y as f32 + 0.5 - top) / size) as usize;
                    let col = if flip { art.w - 1 - col.min(art.w - 1) } else { col };
                    let c = art.pixels.get(row * art.w + col).copied().flatten();
                    // With a color, only the outline shape is painted, for shadows and rims.
                    c.map(|c| inks.first().copied().unwrap_or(c))
                });
            }
            "draw" => {
                let Some(part) = self.pictures.all.get(&s.name) else { return };
                let colors = with_colors(part, colors);
                let grow = s.numbers.first().copied().unwrap_or(1.0);
                // The middle of the part's own stage goes to this place.
                let (x, y) = s.points.first().copied().unwrap_or((STAGE_W / 2.0, STAGE_H / 2.0));
                let (x, y) = (x + dx - STAGE_W / 2.0 * grow, y - STAGE_H / 2.0 * grow);
                let at = Place { scale: at.scale * grow, squeeze: at.squeeze, x: at.x + x * at.scale, y: at.y + y * at.scale * at.squeeze };
                self.steps(part, &colors, at);
            }
            _ => {}
        }
    }

    fn area(&mut self, from: (f32, f32), to: (f32, f32), cover: u32, ink: impl Fn(usize, usize) -> Option<u32>) {
        let side = |v: f32, max: usize| (v.round().max(0.0) as usize).min(max);
        let (w, h) = (self.canvas.w, self.canvas.h);
        let (x0, y0, mut x1, mut y1) = (side(from.0, w), side(from.1, h), side(to.0, w), side(to.1, h));
        // Nothing disappears for being thinner than one pixel.
        if x1 == x0 && to.0 > from.0 && from.0 >= 0.0 {
            x1 = (x0 + 1).min(w);
        }
        if y1 == y0 && to.1 > from.1 && from.1 >= 0.0 {
            y1 = (y0 + 1).min(h);
        }
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(c) = ink(x, y) {
                    self.dab(y * w + x, bayer(x, y), c, cover);
                }
            }
        }
    }

    /// See-through paint covers every other pixel, or blends on a console with colors to spare.
    fn dab(&mut self, at: usize, dither: u32, ink: u32, cover: u32) {
        let px = &mut self.canvas.pixels[at];
        if cover < 16 && self.shades >= 5 {
            *px = mix(*px, ink, cover as f32 / 16.0);
        } else if dither < cover {
            *px = ink;
        }
    }

    fn polygon(&mut self, points: &[(f32, f32)], ink: u32, cover: u32) {
        let low = points.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let high = (points.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(self.canvas.h);
        for y in low..high {
            let cy = y as f32 + 0.5;
            let mut cuts: Vec<f32> = Vec::new();
            for (i, &(x0, y0)) in points.iter().enumerate() {
                let (x1, y1) = points[(i + 1) % points.len()];
                if (y0 <= cy) != (y1 <= cy) {
                    cuts.push(x0 + (cy - y0) / (y1 - y0) * (x1 - x0));
                }
            }
            cuts.sort_by(f32::total_cmp);
            for span in cuts.chunks_exact(2) {
                let from = (span[0] - 0.5).ceil().max(0.0) as usize;
                let to = ((span[1] - 0.5).ceil().max(0.0) as usize).min(self.canvas.w);
                for x in from..to {
                    self.dab(y * self.canvas.w + x, bayer(x, y), ink, cover);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fitting

/// A picture a console can show as it is.
#[derive(Debug, Clone)]
pub struct Fitted {
    /// Size in tiles.
    pub cols: usize,
    pub rows: usize,
    /// Colors the console can make. With `shared_black`, color 0 is black in every palette.
    pub palettes: Vec<Vec<u32>>,
    /// 64 color numbers a tile.
    pub tiles: Vec<[u8; 64]>,
    pub cells: Vec<Cell>,
    /// Cells that look different on the tock, by place. Their palettes stay the same.
    pub tock: Vec<(usize, Cell)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cell {
    pub tile: u16,
    pub palette: u8,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// The place of the closest color, and how far off it is.
pub fn nearest(palette: &[u32], c: u32) -> (usize, u32) {
    palette.iter().enumerate().map(|(i, &p)| (i, distance(p, c))).min_by_key(|&(_, d)| d).unwrap_or((0, 0))
}

/// Up to `n` colors that stand for `counts` best, keeping black first if it is shared.
fn pick_colors(counts: &BTreeMap<u32, u32>, n: usize, shared_black: bool) -> Vec<u32> {
    let mut colors: Vec<u32> = if shared_black { vec![0] } else { Vec::new() };
    let n = n + colors.len();
    // Add whichever color the palette so far serves worst, then move each to the best real color.
    while colors.len() < n {
        let worst = counts
            .iter()
            .map(|(&c, &k)| (if colors.is_empty() { k as u64 } else { nearest(&colors, c).1 as u64 * (k as f32).powf(0.7) as u64 }, c))
            .max();
        match worst {
            Some((d, c)) if d > 0 => colors.push(c),
            _ => break,
        }
    }
    for _ in 0..4 {
        let mut groups: Vec<Vec<(u32, u32)>> = vec![Vec::new(); colors.len()];
        for (&c, &k) in counts {
            groups[nearest(&colors, c).0].push((c, k));
        }
        for (i, group) in groups.iter().enumerate().skip(shared_black as usize) {
            // The real color nearest the average of the group
            let all: u64 = group.iter().map(|&(_, k)| k as u64).sum();
            let mean = |s: u32| (group.iter().map(|&(c, k)| (c >> s & 255) as u64 * k as u64).sum::<u64>() / all.max(1)) as u32;
            let middle = mean(16) << 16 | mean(8) << 8 | mean(0);
            if let Some(&(c, _)) = group.iter().min_by_key(|&&(c, _)| distance(c, middle)) {
                colors[i] = c;
            }
        }
    }
    colors
}

/// Group blocks of pixels, given as color counts, into at most `count` palettes of `colors`.
/// Returns the palettes and the palette of each block.
pub fn share_palettes(
    blocks: &[BTreeMap<u32, u32>],
    count: usize,
    colors: usize,
    shared_black: bool,
) -> (Vec<Vec<u32>>, Vec<usize>) {
    let cost = |block: &BTreeMap<u32, u32>, pal: &[u32]| -> u64 {
        block.iter().map(|(&c, &k)| nearest(pal, c).1 as u64 * k as u64).sum()
    };
    let mut total: BTreeMap<u32, u32> = BTreeMap::new();
    for block in blocks {
        for (&c, &k) in block {
            *total.entry(c).or_insert(0) += k;
        }
    }
    let pick = |counts: &BTreeMap<u32, u32>| pick_colors(counts, colors, shared_black);
    let mut palettes = vec![pick(&total)];
    while palettes.len() < count {
        let worst = blocks.iter().max_by_key(|bl| palettes.iter().map(|p| cost(bl, p)).min().unwrap_or(0)).cloned();
        match worst {
            Some(bl) if palettes.iter().all(|p| cost(&bl, p) > 0) => palettes.push(pick(&bl)),
            _ => break,
        }
        regroup(blocks, &mut palettes, &cost, &pick, 2);
    }
    regroup(blocks, &mut palettes, &cost, &pick, 6);
    let of_block: Vec<usize> = blocks
        .iter()
        .map(|bl| (0..palettes.len()).min_by_key(|&p| cost(bl, &palettes[p])).unwrap_or(0))
        .collect();
    (palettes, of_block)
}

/// Reduce a painting to the console's own colors, palettes, and tiles.
/// Both beats share palettes and tiles.
pub fn fit(beats: &[Canvas], chipset: Chipset, limits: Limits, keep: Keep) -> Fitted {
    let (cols, rows) = (beats[0].w / 8, beats[0].h / 8);
    let canvas = &Canvas {
        w: beats[0].w,
        h: beats[0].h * beats.len(),
        pixels: beats.iter().flat_map(|b| b.pixels.iter().copied()).collect(),
    };
    let mut known: HashMap<u32, u32> = HashMap::new();
    let pixels: Vec<u32> = if chipset == Chipset::Gb {
        game_boy_shades(&canvas.pixels, keep)
    } else {
        canvas.pixels.iter().map(|&c| *known.entry(c).or_insert_with(|| hardware_color(chipset, c))).collect()
    };

    // 1. Palettes: group the blocks by color, then give every group its best colors, a few times.
    let b = limits.block;
    let (bw, bh) = (cols.div_ceil(b), rows.div_ceil(b));
    let mut blocks: Vec<BTreeMap<u32, u32>> = vec![BTreeMap::new(); bw * bh];
    for (i, &c) in pixels.iter().enumerate() {
        let (x, y) = (i % canvas.w / 8 / b, i / canvas.w / 8 % rows / b);
        *blocks[y * bw + x].entry(c).or_insert(0) += 1;
    }
    let (palettes, of_block) = share_palettes(&blocks, limits.palettes, limits.colors, limits.shared_black);

    // 2. Tiles: every different one, counting mirrored ones as the same where the console can.
    let mut tiles: Vec<[u8; 64]> = Vec::new();
    let mut found: HashMap<[u8; 64], (u16, bool, bool)> = HashMap::new();
    let mut cells = Vec::with_capacity(cols * rows);
    for cy in 0..rows * beats.len() {
        for cx in 0..cols {
            let palette = of_block[cy % rows / b * bw + cx / b];
            let mut t = [0u8; 64];
            for (i, px) in t.iter_mut().enumerate() {
                let c = pixels[(cy * 8 + i / 8) * canvas.w + cx * 8 + i % 8];
                *px = nearest(&palettes[palette], c).0 as u8;
            }
            let (tile, flip_x, flip_y) = *found.get(&t).unwrap_or(&(u16::MAX, false, false));
            let (tile, flip_x, flip_y) = if tile != u16::MAX {
                (tile, flip_x, flip_y)
            } else {
                let n = tiles.len() as u16;
                tiles.push(t);
                for (fx, fy) in [(false, false), (true, false), (false, true), (true, true)] {
                    if limits.flips || !(fx || fy) {
                        found.entry(flipped(&t, fx, fy)).or_insert((n, fx, fy));
                    }
                }
                (n, false, false)
            };
            cells.push(Cell { tile, palette: palette as u8, flip_x, flip_y });
        }
    }
    let mut out = Fitted { cols, rows, palettes, tiles, cells, tock: Vec::new() };
    out.merge_tiles(limits.tiles);
    let tock = out.cells.split_off(cols * rows);
    out.tock = tock.into_iter().enumerate().filter(|&(i, c)| c != out.cells[i]).collect();
    out
}

/// Spread a painting over the four shades, so dark scenes keep their shapes. Backdrops leave the
/// lightest shade to the fighters in front.
fn game_boy_shades(pixels: &[u32], keep: Keep) -> Vec<u32> {
    let mut lumas: Vec<u32> = pixels.iter().map(|&c| luma(c)).collect();
    let all = lumas.clone();
    lumas.sort_unstable();
    let at = |part: f32| lumas[((lumas.len() - 1) as f32 * part) as usize];
    let (low, high) = (at(0.03), at(0.985).max(at(0.03) + 24));
    all.iter()
        .map(|&l| {
            let v = (l.clamp(low, high) - low) as f32 / (high - low) as f32;
            GB_SHADES[if keep == Keep::Ground { (v > 0.45) as usize + (v > 0.97) as usize } else { (v.powf(0.8) * 3.999) as usize }]
        })
        .collect()
}

fn regroup(
    blocks: &[BTreeMap<u32, u32>],
    palettes: &mut [Vec<u32>],
    cost: &impl Fn(&BTreeMap<u32, u32>, &[u32]) -> u64,
    pick: &impl Fn(&BTreeMap<u32, u32>) -> Vec<u32>,
    times: usize,
) {
    for _ in 0..times {
        let mut groups: Vec<BTreeMap<u32, u32>> = vec![BTreeMap::new(); palettes.len()];
        for block in blocks {
            let best = (0..palettes.len()).min_by_key(|&p| cost(block, &palettes[p])).unwrap_or(0);
            for (&c, &k) in block {
                *groups[best].entry(c).or_insert(0) += k;
            }
        }
        for (pal, group) in palettes.iter_mut().zip(&groups) {
            if !group.is_empty() {
                *pal = pick(group);
            }
        }
    }
}

fn flipped(t: &[u8; 64], fx: bool, fy: bool) -> [u8; 64] {
    std::array::from_fn(|i| {
        let (x, y) = (i % 8, i / 8);
        t[(if fy { 7 - y } else { y }) * 8 + if fx { 7 - x } else { x }]
    })
}

impl Fitted {
    /// Sixteen words a palette for the 16-bit consoles, where color 0 of each is see-through.
    pub fn palette_words(&self, slots: usize, color: impl Fn(u32) -> u16) -> Vec<u16> {
        let mut out = vec![0; slots * 16];
        for (slot, palette) in self.palettes.iter().enumerate() {
            for (i, &c) in palette.iter().enumerate() {
                out[slot * 16 + i + 1] = color(c);
            }
        }
        out
    }

    /// The tile map in a console's own words, and the cells that move: place, tick, and tock
    /// three by three, with 0xFFFF at the end.
    pub fn map_words(&self, word: impl Fn(&Cell) -> u16) -> (Vec<u16>, Vec<u16>) {
        let map = self.cells.iter().map(&word).collect();
        let mut moves: Vec<u16> = self.tock.iter().flat_map(|(at, c)| [*at as u16, word(&self.cells[*at]), word(c)]).collect();
        moves.push(0xFFFF);
        (map, moves)
    }

    /// Replace the tiles that are missed least until no more than `max` are left.
    fn merge_tiles(&mut self, max: usize) {
        let n = self.tiles.len();
        if n <= max {
            return;
        }
        let mut uses = vec![0u64; n];
        let mut pal = vec![0usize; n];
        for c in &self.cells {
            uses[c.tile as usize] += 1;
            pal[c.tile as usize] = c.palette as usize;
        }
        // Compare blurred quarters as well as pixels, so dithered areas count as the color they look like.
        let looks: Vec<Vec<[i32; 3]>> = self
            .tiles
            .iter()
            .zip(&pal)
            .map(|(t, &p)| {
                let px = |i: usize| self.palettes[p].get(t[i] as usize).copied().unwrap_or(0);
                let rgb = |c: u32| [(c >> 16 & 255) as i32, (c >> 8 & 255) as i32, (c & 255) as i32];
                let mut v: Vec<[i32; 3]> = (0..64).map(|i| rgb(px(i))).collect();
                for q in 0..16 {
                    let mut sum = [0; 3];
                    for d in 0..4 {
                        let c = rgb(px((q / 4 * 2 + d / 2) * 8 + q % 4 * 2 + d % 2));
                        (0..3).for_each(|k| sum[k] += c[k]);
                    }
                    v.push(sum.map(|s| s / 2));
                }
                v
            })
            .collect();
        // A tile can only stand in for one drawn with the same palette.
        let gap = |a: usize, b: usize| -> u64 {
            if pal[a] != pal[b] {
                return u64::MAX / 4096;
            }
            let d = |x: &[i32; 3], y: &[i32; 3]| {
                let e = [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
                (3 * e[0] * e[0] + 5 * e[1] * e[1] + 2 * e[2] * e[2]) as u64
            };
            looks[a].iter().zip(&looks[b]).map(|(x, y)| d(x, y)).sum()
        };
        let mut gaps = vec![0u64; n * n];
        for a in 0..n {
            for b in 0..a {
                let g = gap(a, b);
                gaps[a * n + b] = g;
                gaps[b * n + a] = g;
            }
        }
        let mut alive: Vec<usize> = (0..n).collect();
        let mut into: Vec<usize> = (0..n).collect();
        let closest = |a: usize, alive: &[usize]| {
            alive.iter().copied().filter(|&b| b != a).min_by_key(|&b| gaps[a * n + b]).unwrap_or(a)
        };
        let mut next: Vec<usize> = (0..n).map(|a| closest(a, &alive)).collect();
        while alive.len() > max {
            let Some(a) = alive.iter().copied().min_by_key(|&a| gaps[a * n + next[a]].saturating_mul(uses[a])) else { break };
            let b = next[a];
            uses[b] += uses[a];
            into.iter_mut().filter(|i| **i == a).for_each(|i| *i = b);
            alive.retain(|&t| t != a);
            for &t in &alive {
                if next[t] == a {
                    next[t] = closest(t, &alive);
                }
            }
        }
        let place: HashMap<usize, u16> = alive.iter().enumerate().map(|(i, &t)| (t, i as u16)).collect();
        for c in &mut self.cells {
            c.tile = place[&into[c.tile as usize]];
        }
        self.tiles = alive.iter().map(|&t| self.tiles[t]).collect();
    }

    /// The picture as it looks on screen, on the tick or the tock.
    pub fn pixels(&self, tock: bool) -> Canvas {
        let (w, h) = (self.cols * 8, self.rows * 8);
        let mut cells = self.cells.clone();
        for &(at, cell) in self.tock.iter().filter(|_| tock) {
            cells[at] = cell;
        }
        let mut pixels = vec![0; w * h];
        for (i, px) in pixels.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let cell = cells[y / 8 * self.cols + x / 8];
            let t = (if cell.flip_y { 7 - y % 8 } else { y % 8 }) * 8 + if cell.flip_x { 7 - x % 8 } else { x % 8 };
            *px = self.palettes[cell.palette as usize][self.tiles[cell.tile as usize][t] as usize];
        }
        Canvas { w, h, pixels }
    }
}

/// A picture tile as the SNES and the PC Engine store it, with color 0 left see-through.
pub fn planar_4bpp(tile: &[u8; 64]) -> [u8; 32] {
    let mut out = [0; 32];
    for (i, &c) in tile.iter().enumerate() {
        let (row, bit) = (i / 8, 7 - i % 8);
        for plane in 0..4 {
            out[row * 2 + plane % 2 + plane / 2 * 16] |= (c.wrapping_add(1) >> plane & 1) << bit;
        }
    }
    out
}

/// The same for a tile with 0 as color 0.
pub fn planar_4bpp_plain(tile: &[u8; 64]) -> [u8; 32] {
    planar_4bpp(&tile.map(|c| c.wrapping_sub(1)))
}

/// A picture tile as eight words of four bits a pixel, with the left pixel in the high bits.
pub fn packed_4bpp(tile: &[u8; 64]) -> [u32; 8] {
    std::array::from_fn(|row| tile[row * 8..row * 8 + 8].iter().fold(0, |word, &c| word << 4 | c.wrapping_add(1) as u32))
}

/// Words as the inside of a C array.
pub fn c_words(words: impl IntoIterator<Item = u32>) -> String {
    let mut out = String::new();
    for (i, w) in words.into_iter().enumerate() {
        if i % 16 == 0 {
            out.push('\n');
        }
        out.push_str(&format!("0x{w:X},"));
    }
    out
}

/// Pictures that rooms name as their `battle_bg`.
pub fn backdrop_ids(doc: &RuneDocument) -> std::collections::BTreeSet<String> {
    doc.sections.iter().filter_map(|s| s.kv.get("battle_bg")).map(words).collect()
}

/// Where a picture goes, in tiles. Backdrops reach from below the battle messages to the command
/// box; cut scenes leave room for text below.
pub fn screen(chipset: Chipset, backdrop: bool) -> (usize, usize) {
    match chipset {
        Chipset::Gb | Chipset::Gbc | Chipset::Gg => (20, if backdrop { 8 } else { 10 }),
        Chipset::Nes => (32, 16),
        Chipset::Sms => (32, if backdrop { 14 } else { 13 }),
        Chipset::Genesis => (40, 17),
        Chipset::Gba => (30, if backdrop { 10 } else { 11 }),
        _ => (32, 17),
    }
}

/// `@Cutscene/opening`, or the first declared `@Cutscene`.
pub fn opening(rpg: &RetroRpgData) -> Option<&RpgCutscene> {
    rpg.cutscenes.get("opening").or_else(|| rpg.cutscenes.values().next())
}

/// The cut scenes a console tells: the opening first, then those a `@Dialog` plays,
/// and the one for a lost battle.
pub fn told(rpg: &RetroRpgData) -> Vec<&RpgCutscene> {
    let mut list: Vec<&RpgCutscene> = opening(rpg).into_iter().collect();
    let played = rpg.dialogs.values().filter_map(|d| d.play_cutscene.as_ref());
    for c in played.chain(&rpg.lost_scene).filter_map(|id| rpg.cutscenes.get(id)) {
        if !list.iter().any(|t| t.id == c.id) {
            list.push(c);
        }
    }
    list
}

/// The pictures a ROM needs, by number: battle backdrops (true), then cut scenes.
pub fn rom_list(rpg: &RetroRpgData) -> Vec<(String, bool)> {
    let mut list: Vec<(String, bool)> = Vec::new();
    let backdrops = rpg.room_meta.values().filter_map(|m| m.battle_bg.as_deref()).map(|id| (id, true));
    let told = told(rpg);
    let panels = told.iter().flat_map(|c| &c.panels).map(|p| p.art.as_str());
    let scenes = panels.chain(rpg.dialogs.values().filter_map(|d| d.art.as_deref())).map(|id| (id, false));
    for (id, backdrop) in backdrops.chain(scenes) {
        if rpg.pictures.all.contains_key(id) && !list.iter().any(|(p, b)| p == id && *b == backdrop) {
            list.push((id.to_string(), backdrop));
        }
    }
    list
}

/// [`rom_list`] as the console shows it.
pub fn rom_pictures(rpg: &RetroRpgData, chipset: Chipset) -> Vec<Fitted> {
    let list = rom_list(rpg);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![None; list.len()]);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(8) {
            s.spawn(|| loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((id, backdrop)) = list.get(n) else { break };
                let (cols, rows) = screen(chipset, *backdrop);
                let keep = if *backdrop { Keep::Ground } else { Keep::Middle };
                let fitted = make(&rpg.pictures, id, chipset, cols, rows, keep);
                done.lock().unwrap()[n] = fitted;
            });
        }
    });
    done.into_inner().unwrap().into_iter().flatten().collect()
}

/// Paint a picture and fit it to a console, `cols` by `rows` tiles.
pub fn make(pictures: &Pictures, id: &str, chipset: Chipset, cols: usize, rows: usize, keep: Keep) -> Option<Fitted> {
    let mut limits = limits(chipset);
    // The web preview shows a larger area than some consoles; it gets tiles in proportion.
    let (c, r) = screen(chipset, keep == Keep::Ground);
    limits.tiles = (limits.tiles * (cols * rows)).div_ceil(c * r).max(limits.tiles);
    let beats: Option<Vec<Canvas>> =
        (0..2).map(|beat| Painter::paint(pictures, id, (cols * 8, rows * 8), limits.shades, keep, beat)).collect();
    Some(fit(&beats?, chipset, limits, keep))
}

// ---------------------------------------------------------------------------------------------
// PNG

/// The picture as a PNG, with a palette if it has 256 colors or fewer.
pub fn png(canvas: &Canvas) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut colors: Vec<u32> = Vec::new();
    let mut index: HashMap<u32, usize> = HashMap::new();
    for &c in &canvas.pixels {
        index.entry(c).or_insert_with(|| {
            colors.push(c);
            colors.len() - 1
        });
    }
    let indexed = colors.len() <= 256;
    let mut raw = Vec::with_capacity(canvas.pixels.len() * 3 + canvas.h);
    for row in canvas.pixels.chunks(canvas.w) {
        raw.push(0);
        for c in row {
            if indexed {
                raw.push(index[c] as u8);
            } else {
                raw.extend_from_slice(&c.to_be_bytes()[1..]);
            }
        }
    }
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    zip.write_all(&raw)?;
    let data = zip.finish()?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend_from_slice(&(canvas.w as u32).to_be_bytes());
    head.extend_from_slice(&(canvas.h as u32).to_be_bytes());
    head.extend_from_slice(&[8, if indexed { 3 } else { 2 }, 0, 0, 0]);
    chunk(b"IHDR", &head);
    if indexed {
        chunk(b"PLTE", &colors.iter().flat_map(|c| c.to_be_bytes()[1..].to_vec()).collect::<Vec<u8>>());
    }
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    Ok(out)
}

/// Every picture on every given console as one PNG: a row for each picture, a column for each console.
pub fn sheet(pictures: &Pictures, ids: &[String], chipsets: &[Chipset], tock: bool, shape: impl Fn(Chipset, &str) -> (usize, usize, Keep) + Sync) -> Result<Vec<u8>> {
    if ids.is_empty() {
        bail!("no pictures to draw");
    }
    let columns: Vec<Vec<Canvas>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = chipsets
            .iter()
            .map(|&c| {
                let shape = &shape;
                scope.spawn(move || {
                    ids.iter()
                        .filter_map(|id| {
                            let (cols, rows, keep) = shape(c, id);
                            Some(make(pictures, id, c, cols, rows, keep)?.pixels(tock))
                        })
                        .collect()
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    let widths: Vec<usize> = columns.iter().map(|c| c.iter().map(|p| p.w).max().unwrap_or(0) + 4).collect();
    let heights: Vec<usize> =
        (0..ids.len()).map(|r| columns.iter().filter_map(|c| c.get(r)).map(|p| p.h).max().unwrap_or(0) + 4).collect();
    let (w, h) = (widths.iter().sum(), heights.iter().sum());
    let mut out = Canvas { w, h, pixels: vec![0x404040; w * h] };
    let mut left = 0;
    for (column, width) in columns.iter().zip(&widths) {
        let mut top = 0;
        for (p, height) in column.iter().zip(&heights) {
            for (y, row) in p.pixels.chunks(p.w).enumerate() {
                out.pixels[(top + y) * w + left..][..p.w].copy_from_slice(row);
            }
            top += height;
        }
        left += width;
    }
    png(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(paint: &str) -> Result<Pictures> {
        let text = format!("#!RUNE\n@Picture/test\nink = \"#ff8800\"\npaint:\n{paint}\n");
        Pictures::read(&crate::rune_parser::parse_rune(&text).map_err(|e| anyhow::anyhow!("{e:?}"))?)
    }

    #[test]
    fn pictures_stay_within_every_console() {
        let pictures = read(
            "    \"fade 0 80 #2040c0 #ff80c0 #ffffff #208040\"\n    \"peaks 50 30 20 #6c86b4 ink\"\n    \"dots 60 0,0 160x80 3 ink #00ffff #ff00ff tick\"\n    \"glow 80,40 90x60 #ffe066\"",
        )
        .unwrap();
        for chipset in [Chipset::Gb, Chipset::Gbc, Chipset::Nes, Chipset::Sms, Chipset::Gg, Chipset::Pce, Chipset::Genesis, Chipset::Snes, Chipset::Gba] {
            let l = limits(chipset);
            let (cols, rows) = screen(chipset, true);
            let fitted = make(&pictures, "test", chipset, cols, rows, Keep::Ground).unwrap();
            assert!(fitted.tiles.len() <= l.tiles && fitted.palettes.len() <= l.palettes, "{chipset:?}");
            for p in &fitted.palettes {
                assert!(p.len() <= l.colors + l.shared_black as usize, "{chipset:?}");
                assert!(p.iter().all(|&c| hardware_color(chipset, c) == c || chipset == Chipset::Gb), "{chipset:?}");
            }
            assert!(!fitted.tock.is_empty(), "{chipset:?}");
            assert!(fitted.tock.iter().all(|&(at, c)| c.palette == fitted.cells[at].palette), "{chipset:?}");
            assert!(l.flips || fitted.cells.iter().all(|c| !c.flip_x && !c.flip_y), "{chipset:?}");
            if l.block == 2 {
                assert!((0..rows * cols).all(|i| fitted.cells[i].palette == fitted.cells[i / cols / 2 * 2 * cols + i % cols / 2 * 2].palette));
            }
        }
    }

    #[test]
    fn mistakes_name_the_step() {
        let error = |paint: &str| format!("{:#}", read(paint).unwrap_err());
        assert!(error("    \"fill ink\"\n    \"boxx 0,0 4x4 ink\"").contains("step 2"));
        assert!(error("    \"box 0,0 ink\"").contains("box needs a place, a size, and a color"));
        assert!(error("    \"fill inc\"").contains("unknown color 'inc'"));
        assert!(error("    \"draw test\"").contains("draws itself"));
        assert!(error("    \"sprite nobody 80,70 40\"").contains("unknown @Sprite/nobody"));
    }
}
