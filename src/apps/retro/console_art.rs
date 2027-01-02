//! Tiles and sprites as each console can show them.
//!
//! A game may draw a tile or sprite twice: plainly, in 3 colors, and richly, as `<name>/16bit`.
//! Every console but the NES starts from the rich drawing and keeps as many of its colors as the
//! hardware allows. The ROMs and the web preview use the same result.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{NesCompiledGame, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER};
use crate::apps::retro::picture::{hardware_color, luma, nearest, share_palettes};
use crate::apps::retro::RetroProject;
use crate::rune_ast::{RuneDocument, Value};
use serde_json::{json, Map, Value as Json};
use std::collections::{BTreeMap, HashMap};

/// 128 tiles in the order of the compiled game's tile or sprite numbers.
#[derive(Debug, Clone)]
pub struct ConsoleArt {
    /// 64 color numbers a tile: 0 is see-through, and 1 is the first color of the palette.
    pub tiles: Vec<[u8; 64]>,
    /// The palette each tile uses.
    pub palette_of: Vec<u8>,
    pub palettes: Vec<Vec<u32>>,
}

/// Palettes, and colors in each, that a console's backend keeps for the room and for sprites.
#[derive(Debug, Clone, Copy)]
pub struct ArtLimits {
    pub tiles: (usize, usize),
    pub sprites: (usize, usize),
}

pub fn limits(chipset: Chipset) -> ArtLimits {
    let l = |tiles, sprites| ArtLimits { tiles, sprites };
    match chipset {
        Chipset::Nes => l((4, 3), (4, 3)),
        Chipset::Gb => l((1, 4), (1, 3)),
        Chipset::Gbc => l((7, 4), (8, 3)),
        // The font keeps four background colors.
        Chipset::Sms | Chipset::Gg => l((1, 12), (1, 15)),
        // Text and sprites share a palette.
        Chipset::Genesis => l((2, 15), (2, 14)),
        _ => l((6, 15), (8, 15)),
    }
}

/// A drawing in real colors: `None` is see-through.
type Drawing = (usize, Vec<Option<u32>>);

struct Drawings<'a> {
    doc: &'a RuneDocument,
    palettes: HashMap<String, HashMap<u8, u32>>,
    chipset: Chipset,
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

impl<'a> Drawings<'a> {
    fn new(doc: &'a RuneDocument, chipset: Chipset) -> Self {
        let mut palettes = HashMap::new();
        for s in doc.sections.iter().filter(|s| s.path.first().is_some_and(|p| p == "Palette")) {
            let Some(colors) = s.kv.get("colors").map(json_value) else { continue };
            let colors = colors.as_object().into_iter().flatten().filter_map(|(k, v)| {
                let rgb = u32::from_str_radix(v.as_str()?.strip_prefix('#')?, 16).ok()?;
                Some((k.bytes().next()?, rgb))
            });
            palettes.insert(s.path[1..].join("/").to_ascii_lowercase(), colors.collect());
        }
        Self { doc, palettes, chipset }
    }

    fn read(&self, kind: &str, name: &str, version: &str) -> Option<Drawing> {
        let full = if version.is_empty() { name.to_string() } else { format!("{name}/{version}") };
        let section = self.doc.sections.iter().find(|s| {
            s.path.first().is_some_and(|p| p == kind) && s.path[1..].join("/").eq_ignore_ascii_case(&full)
        })?;
        let palette = section.kv.get("palette").and_then(Value::as_str)?.to_ascii_lowercase();
        let in_version = |v: &str| self.palettes.get(&format!("{palette}/{v}"));
        let colors = if version.is_empty() {
            None
        } else {
            in_version(version).or_else(|| in_version("snes")).or_else(|| in_version("genesis"))
        };
        let colors = colors.or_else(|| self.palettes.get(&palette))?;
        let rows: Vec<String> =
            section.series.get("pixels")?.iter().filter_map(|r| json_value(r).as_str().map(str::to_string)).collect();
        let pixels = rows.iter().flat_map(|r| r.bytes().map(|b| colors.get(&b).copied())).collect();
        Some((rows.first()?.len(), pixels))
    }

    /// The console's own version, then the rich one. `None` if there is only the plain drawing.
    fn rich(&self, kind: &str, name: &str) -> Option<Drawing> {
        self.read(kind, name, self.chipset.id()).or_else(|| self.read(kind, name, "16bit"))
    }

    /// The drawing that fills `size` tiles a side.
    fn best(&self, kind: &str, name: &str, size: usize) -> Option<Drawing> {
        let plain = self.read(kind, name, "");
        let rich = self.rich(kind, name).filter(|(w, px)| *w == size * 8 && px.len() == w * w);
        let (w, px) = rich.or(plain)?;
        let h = px.len() / w.max(1);
        let side = size * 8;
        // Bigger drawings shrink to the tiles they have.
        let at = |x: usize, y: usize| px[y * h / side.min(h.max(1)) * w + x * w / side];
        if w >= side && h >= side {
            let shrunk = (0..side * side).map(|i| at(i % side, i / side)).collect();
            return Some((side, if w == side && h == side { px } else { shrunk }));
        }
        None
    }
}

/// Whether a room tile number is a drawing: 0 is blank and the font is in the middle.
pub fn is_art(n: usize) -> bool {
    n < 128 && n != 0 && !(0x20..0x60).contains(&n)
}

/// How bright each Game Boy shade starts.
fn game_boy_shade(rgb: u32) -> u8 {
    match luma(rgb) {
        0..=44 => 0,
        45..=124 => 1,
        125..=167 => 2,
        _ => 3,
    }
}

/// Room tiles by tile number. Nothing in them is see-through on the Game Boys, whose
/// background has no spare color.
pub fn room_tiles(doc: &RuneDocument, project: &RetroProject, chipset: Chipset) -> ConsoleArt {
    let drawings = Drawings::new(doc, chipset);
    let numbers = crate::apps::retro::assets::tile_numbers(&project.assets.tiles);
    let mut parts = BTreeMap::new();
    for (name, &number) in &numbers {
        if let Some((_, px)) = drawings.best("Tile", name, 1).filter(|_| number < 128) {
            parts.insert(number as usize, px);
        }
    }
    // An RPG's windows are filled with the backdrop's color, which must not show through a room.
    let solid = match chipset {
        Chipset::Gb | Chipset::Gbc => true,
        Chipset::Nes => false,
        _ => project.rpg.is_some(),
    };
    fit(&parts, chipset, limits(chipset).tiles, solid)
}

/// Sprite tiles by sprite tile number.
pub fn sprites(doc: &RuneDocument, game: &NesCompiledGame, chipset: Chipset) -> ConsoleArt {
    let drawings = Drawings::new(doc, chipset);
    let mut parts = BTreeMap::new();
    for (name, &(number, _)) in &game.sprite_tile_map {
        let size = if game.sprite_16x16_map.contains(name) { 2 } else { 1 };
        if number == 0 {
            continue;
        }
        let Some((w, px)) = drawings.best("Sprite", name, size) else { continue };
        for quarter in 0..size * size {
            let (left, top) = (quarter % size * 8, quarter / size * 8);
            let part = (0..64).map(|i| px[(top + i / 8) * w + left + i % 8]).collect();
            parts.insert(number as usize + quarter, part);
        }
    }
    parts.retain(|&n, _| n < 128);
    fit(&parts, chipset, limits(chipset).sprites, false)
}

fn fit(parts: &BTreeMap<usize, Vec<Option<u32>>>, chipset: Chipset, (count, colors): (usize, usize), solid: bool) -> ConsoleArt {
    let mut art = ConsoleArt { tiles: vec![[0; 64]; 128], palette_of: vec![0; 128], palettes: Vec::new() };
    if chipset == Chipset::Gb {
        // Sprites have three shades: black for outlines, one in the middle, and white.
        art.palettes = vec![if solid { vec![0, 0x555555, 0xAAAAAA, 0xFFFFFF] } else { vec![0, 0x555555, 0xFFFFFF] }];
        for (&n, px) in parts {
            for (i, c) in px.iter().enumerate() {
                let shade = c.map(game_boy_shade);
                art.tiles[n][i] = if solid { shade.unwrap_or(0) + 1 } else { shade.map_or(0, |s| [1, 2, 2, 3][s as usize]) };
            }
        }
        return art;
    }
    let mut known: HashMap<u32, u32> = HashMap::new();
    let mut real = |c: u32| *known.entry(c).or_insert_with(|| hardware_color(chipset, c));
    let parts: Vec<(usize, Vec<Option<u32>>)> = parts
        .iter()
        .map(|(&n, px)| (n, px.iter().map(|c| c.or(solid.then_some(0)).map(&mut real)).collect()))
        .collect();
    let counts: Vec<BTreeMap<u32, u32>> = parts
        .iter()
        .map(|(_, px)| {
            let mut count = BTreeMap::new();
            for &c in px.iter().flatten() {
                *count.entry(c).or_insert(0) += 1;
            }
            count
        })
        .collect();
    if counts.is_empty() {
        art.palettes = vec![vec![0]];
        return art;
    }
    let (palettes, palette_of) = share_palettes(&counts, count, colors, false);
    for ((n, px), palette) in parts.iter().zip(palette_of) {
        art.palette_of[*n] = palette as u8;
        for (i, c) in px.iter().enumerate() {
            art.tiles[*n][i] = c.map_or(0, |c| nearest(&palettes[palette], c).0 as u8 + 1);
        }
    }
    art.palettes = palettes;
    art
}

impl ConsoleArt {
    /// Tile `n` as `picture::planar_4bpp` and `picture::packed_4bpp` take it: one below the
    /// color number.
    pub fn tile(&self, n: usize) -> [u8; 64] {
        self.tiles[n].map(|c| c.wrapping_sub(1))
    }

    /// A word for each of the 128 tiles, from its number and palette. Blank tiles and the font
    /// keep `plain`.
    pub fn cells(&self, plain: impl Fn(usize) -> u32, cell: impl Fn(usize, u32) -> u32) -> Vec<u32> {
        (0..128).map(|n| if is_art(n) { cell(n, self.palette_of[n] as u32) } else { plain(n) }).collect()
    }

    /// Every palette as `slots` hardware words, colors from `first` on and the rest as black.
    pub fn palette_words(&self, count: usize, slots: usize, first: usize, color: impl Fn(u32) -> u16) -> Vec<u16> {
        let at = |p: usize, i: usize| self.palettes.get(p).and_then(|p| p.get(i.checked_sub(first)?)).copied().unwrap_or(0);
        (0..count * slots).map(|i| color(at(i / slots, i % slots))).collect()
    }

    /// The colors of one tile.
    pub fn pixels(&self, number: usize) -> [Option<u32>; 64] {
        let part = self.part(number, 1);
        std::array::from_fn(|i| part[i])
    }

    fn part(&self, number: usize, size: usize) -> Vec<Option<u32>> {
        let side = size * 8;
        (0..side * side)
            .map(|i| {
                let (x, y) = (i % side, i / side);
                let n = number + y / 8 * size + x / 8;
                let color = *self.tiles.get(n)?.get(y % 8 * 8 + x % 8)?;
                self.palettes[self.palette_of[n] as usize].get(color.checked_sub(1)? as usize).copied()
            })
            .collect()
    }
}

/// C for the walk of the players: each one's number and four steps, and `walk_tile`.
pub fn walk_c(game: &NesCompiledGame, tile_count: usize) -> String {
    let player = |b: u8| b == BEHAV_PLATFORMER_PLAYER || b == BEHAV_TOPDOWN_PLAYER;
    let mut out = String::from("/* Each player's number and the sprite tiles of the walk, standing first */\nstatic const unsigned char RETRO_WALK[][5] = {\n");
    for (n, a) in game.actors.iter().enumerate().filter(|(_, a)| player(a.behavior)) {
        let frames = &a.anim_tiles[..(a.anim_len as usize).clamp(1, 4)];
        let last = if a.is_16x16 { 3 } else { 0 };
        let usable = a.anim_len > 1 && frames.iter().all(|&t| t as usize + last < tile_count);
        let frame = |i: usize| if usable { frames[i % frames.len()] } else { a.sprite_tile };
        out.push_str(&format!("    {{ {n}, {}, {}, {}, {} }},\n", frame(0), frame(1), frame(2), frame(3)));
    }
    out.push_str(
        "    { 255, 1, 1, 1, 1 }\n};\nstatic unsigned char walk_tick = 0;\n\
         static unsigned char walk_tile(unsigned char def, unsigned char moving) {\n    \
         const unsigned char *w = RETRO_WALK[0];\n    \
         while (w[0] != def && w[0] != 255) w += 5;\n    \
         if (!moving) return w[1];\n    ++walk_tick;\n    \
         return w[1 + ((walk_tick >> 3) & 3)];\n}\n\n",
    );
    out
}

/// The art of each console for the web player, for what the game drew richly:
/// `{chipset: {tiles: {name: {w, colors, px}}, sprites: {…}}}`, with a letter a pixel.
pub fn for_web(doc: &RuneDocument, project: &RetroProject, game: &NesCompiledGame, chipsets: &[Chipset]) -> Json {
    let pack = |px: Vec<Option<u32>>, w: usize| {
        let mut colors: Vec<u32> = Vec::new();
        let text: String = px
            .iter()
            .map(|c| match c {
                None => '.',
                Some(c) => {
                    let n = colors.iter().position(|k| k == c).unwrap_or_else(|| {
                        colors.push(*c);
                        colors.len() - 1
                    });
                    (b'0' + n as u8) as char
                }
            })
            .collect();
        json!({ "w": w, "colors": colors.iter().map(|c| format!("#{c:06x}")).collect::<Vec<_>>(), "px": text })
    };
    let mut out = Map::new();
    for &chipset in chipsets {
        let drawings = Drawings::new(doc, chipset);
        let (mut tiles, mut people) = (Map::new(), Map::new());
        if chipset != Chipset::Nes {
            let art = room_tiles(doc, project, chipset);
            for (name, number) in crate::apps::retro::assets::tile_numbers(&project.assets.tiles) {
                if number < 128 && drawings.rich("Tile", &name).is_some() {
                    tiles.insert(name, pack(art.part(number as usize, 1), 8));
                }
            }
            let art = sprites(doc, game, chipset);
            for (name, &(number, _)) in &game.sprite_tile_map {
                let size = if game.sprite_16x16_map.contains(name) { 2 } else { 1 };
                // Portraits are only as small as a tile in the ROMs.
                let same = drawings.rich("Sprite", name).is_some_and(|(w, _)| w == size * 8);
                if number as usize + size * size <= 128 && same {
                    people.insert(name.clone(), pack(art.part(number as usize, size), size * 8));
                }
            }
        }
        out.insert(chipset.id().to_string(), json!({ "tiles": tiles, "sprites": people }));
    }
    Json::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::retro::assets::{lay_edges, tile_numbers};
    use crate::apps::retro::nes_assets::compile_nes_game;
    use crate::apps::retro::parse_and_validate;

    fn yak_boy() -> (RuneDocument, RetroProject) {
        let doc = crate::rune_parser::load_rune_document_from_path(std::path::Path::new("examples/games/retro/yak_boy/yak_boy.rune")).unwrap();
        let project = parse_and_validate(&doc).unwrap();
        (doc, project)
    }

    #[test]
    fn every_console_keeps_its_art_within_its_palettes() {
        let (doc, project) = yak_boy();
        let game = compile_nes_game(&doc).unwrap();
        for &chipset in project.supported.iter().filter(|c| **c != Chipset::Nes) {
            let limits = limits(chipset);
            for (art, (count, colors)) in
                [(room_tiles(&doc, &project, chipset), limits.tiles), (sprites(&doc, &game, chipset), limits.sprites)]
            {
                assert!(art.palettes.len() <= count, "{}", chipset.id());
                assert!(art.palettes.iter().all(|p| p.len() <= colors), "{}", chipset.id());
                for (tile, &palette) in art.tiles.iter().zip(&art.palette_of) {
                    let size = art.palettes[palette as usize].len() as u8;
                    assert!(tile.iter().all(|&c| c <= size), "{}", chipset.id());
                }
            }
        }
    }

    #[test]
    fn edges_go_where_another_tile_begins() {
        let (_, project) = yak_boy();
        let tiles = &project.assets.tiles;
        let n = tile_numbers(tiles);
        let (roof, grass, front) = (n["roof"], n["grass"], n["house_front"]);
        let mut map = vec![roof, roof, roof, grass, grass, 0];
        lay_edges(tiles, &mut map, 2);
        // A roof over more roof stays, and one over grass shows the front of the house.
        assert_eq!(map, [roof, front, front, grass, grass, 0]);
    }
}
