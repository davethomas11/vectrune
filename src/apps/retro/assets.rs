//! Retro asset compilation reusing `crate::apps::pixel::assets` for
//! `@Palette`, `@Sprite`, and `@Animation`, plus `@Tile` compilation.

use crate::apps::retro::chipset::{Chipset, HardwareBudget};
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone)]
pub struct RetroTile {
    pub name: String,
    pub palette: String,
    pub width: usize,
    pub height: usize,
    pub solid: bool,
    pub one_way: bool,
    pub hazard: bool,
    pub ladder: bool,
    pub water: bool,
    pub breakable: bool,
    pub encounter: bool,
    /// Tiles shown instead where a different tile is above or below.
    pub top: Option<String>,
    pub bottom: Option<String>,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct RetroSpriteMeta {
    pub name: String,
    pub width: usize,
    pub height: usize,
    /// Number of 8x8 hardware OAM tiles required to render this sprite.
    pub oam_tiles: usize,
    /// Non-transparent colors used by this sprite.
    pub color_count: usize,
}

#[derive(Debug, Clone)]
pub struct RetroAssetSummary {
    pub palettes: BTreeMap<String, usize>,
    pub palette_overrides: BTreeMap<(String, Chipset), usize>,
    pub tiles: BTreeMap<String, RetroTile>,
    pub sprites: BTreeMap<String, RetroSpriteMeta>,
    pub sprite_overrides: BTreeMap<String, usize>,
    pub animations: BTreeMap<String, Vec<String>>,
    pub total_bg_8x8_tiles: usize,
    pub total_sprite_8x8_tiles: usize,
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

fn bool_flag(section: &crate::rune_ast::Section, key: &str) -> bool {
    match section.kv.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

pub fn parse_palettes(
    doc: &RuneDocument,
) -> Result<(
    HashMap<String, HashMap<u8, Option<u32>>>,
    BTreeMap<(String, Chipset), usize>,
)> {
    let mut palettes = HashMap::new();
    let mut overrides = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        ensure!(
            section.path.len() == 2 || section.path.len() == 3,
            "Expected @Palette/<name> or @Palette/<name>/<chipset>, got @{}",
            section.path.join("/")
        );
        let colors = section
            .kv
            .get("colors")
            .context("Palette needs colors = { ... }")?;
        let colors = json_value(colors);
        let colors = colors
            .as_object()
            .context("Palette colors must be an object")?;
        let mut map = HashMap::new();
        for (sym, val) in colors {
            ensure!(
                sym.chars().count() == 1 && sym.is_ascii(),
                "Palette symbols must be single ASCII characters"
            );
            let s = val.as_str().context("Palette colors must be strings")?;
            let parsed = if s == "transparent" {
                None
            } else {
                ensure!(
                    s.len() == 7 && s.starts_with('#'),
                    "Expected #RRGGBB or transparent, got {s}"
                );
                Some(u32::from_str_radix(&s[1..], 16).context("Invalid palette hex color")?)
            };
            map.insert(sym.as_bytes()[0], parsed);
        }
        if section.path.len() == 2 {
            palettes.insert(section.path[1].clone(), map);
        } else {
            let base_name = section.path[1].clone();
            let target_chipset = Chipset::parse(&section.path[2]).with_context(|| {
                format!("@Palette/{base_name}/{}: unknown chipset override", section.path[2])
            })?;
            let non_transparent = map.values().filter(|v| v.is_some()).count();
            let target_limit = target_chipset.budget().max_colors_per_palette;
            ensure!(
                non_transparent <= target_limit,
                "@Palette/{base_name}/{} has {non_transparent} non-transparent colors, exceeding {}'s limit of {target_limit} colors per sub-palette",
                target_chipset.id(),
                target_chipset.display_name()
            );
            overrides.insert((base_name, target_chipset), non_transparent);
        }
    }
    Ok((palettes, overrides))
}

/// A color's number in its palette, 1 up from the darkest, as the consoles with 3 colors store
/// it. Bigger palettes have no fixed numbers.
pub fn color_rank(palette: &HashMap<u8, Option<u32>>, rgb: u32) -> Option<u8> {
    let mut colors: Vec<u32> = palette.values().flatten().copied().collect();
    colors.sort_by_key(|&c| ((c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114, c));
    colors.dedup();
    if colors.len() > 3 {
        return None;
    }
    colors.iter().position(|&c| c == rgb).map(|i| i as u8 + 1)
}

/// The number of each tile: 1 up by name, skipping the font at 0x20 to 0x5F.
pub fn tile_numbers(tiles: &BTreeMap<String, RetroTile>) -> BTreeMap<String, u8> {
    let number = |i: usize| if i < 0x1F { i + 1 } else { i + 0x41 };
    tiles.keys().enumerate().map(|(i, name)| (name.clone(), number(i).min(255) as u8)).collect()
}

/// Put each tile's `top` and `bottom` edge where a different tile, or none of its own, begins.
pub fn lay_edges(tiles: &BTreeMap<String, RetroTile>, map: &mut [u8], width: usize) {
    let numbers = tile_numbers(tiles);
    let of = |name: &Option<String>| name.as_ref().and_then(|n| numbers.get(n)).copied();
    let edges: HashMap<u8, (Option<u8>, Option<u8>)> = tiles
        .iter()
        .filter(|(_, t)| t.top.is_some() || t.bottom.is_some())
        .map(|(name, t)| (numbers[name], (of(&t.top), of(&t.bottom))))
        .collect();
    let was = map.to_vec();
    for (at, cell) in map.iter_mut().enumerate() {
        let Some(&(top, bottom)) = edges.get(&was[at]) else { continue };
        let other = |next: Option<&u8>| next.is_some_and(|&t| t != 0 && t != was[at]);
        if let Some(edge) = bottom.filter(|_| other(was.get(at + width))) {
            *cell = edge;
        } else if let Some(edge) = top.filter(|_| at >= width && other(was.get(at - width))) {
            *cell = edge;
        }
    }
}

fn is_sprite_override(path: &[String]) -> Option<&str> {
    if path.first().map(String::as_str) != Some("Sprite") || path.len() < 3 {
        return None;
    }
    let last = path.last()?.as_str();
    if last.eq_ignore_ascii_case("16bit")
        || last.eq_ignore_ascii_case("battle16")
        || last.eq_ignore_ascii_case("8bit")
        || last.eq_ignore_ascii_case("handheld")
        || Chipset::parse(last).is_ok()
    {
        Some(last)
    } else {
        None
    }
}

/// Compile and validate `@Palette`, `@Sprite`, `@Animation` (via `pixel::assets`)
/// and `@Tile` against the strictest hardware budget (with per-chipset validation
/// for `@Palette/<name>/<chipset>` and `@Sprite/<name>/<chipset|16bit>` overrides).
pub fn compile_and_validate_assets(
    doc: &RuneDocument,
    budget: &HardwareBudget,
) -> Result<RetroAssetSummary> {
    // 1. Reuse the Pixel engine's palette, sprite, and animation compiler directly
    //    on base (non-chipset-suffixed) @Palette and @Sprite sections.
    let base_sections: Vec<_> = doc
        .sections
        .iter()
        .filter(|s| {
            let is_pal_ov = s.path.first().map(String::as_str) == Some("Palette") && s.path.len() == 3;
            let is_spr_ov = is_sprite_override(&s.path).is_some();
            !is_pal_ov && !is_spr_ov
        })
        .cloned()
        .collect();
    let base_doc = RuneDocument::new(base_sections);
    let pixel_assets = crate::apps::pixel::assets(&base_doc)?;

    let (raw_palettes, palette_overrides) = parse_palettes(doc)?;
    let mut sprite_overrides = BTreeMap::new();
    for section in &doc.sections {
        if let Some(target_tag) = is_sprite_override(&section.path) {
            let key = section.path[1..].join("/");
            let max_colors = if target_tag.eq_ignore_ascii_case("16bit")
                || target_tag.eq_ignore_ascii_case("battle16")
            {
                15
            } else if let Ok(c) = Chipset::parse(target_tag) {
                c.budget().max_colors_per_palette
            } else {
                budget.max_colors_per_palette
            };
            let rows = section
                .series
                .get("pixels")
                .with_context(|| format!("@Sprite/{key}: missing pixels:"))?;
            ensure!(!rows.is_empty(), "@Sprite/{key}: pixels: cannot be empty");
            let mut unique_syms = std::collections::BTreeSet::new();
            for row_val in rows {
                let row_json = json_value(row_val);
                let row = row_json.as_str().unwrap_or("");
                for b in row.bytes() {
                    if b != b'.' {
                        unique_syms.insert(b);
                    }
                }
            }
            ensure!(
                unique_syms.len() <= max_colors,
                "@Sprite/{key} uses {} non-transparent symbols, exceeding {target_tag} limit of {max_colors}",
                unique_syms.len()
            );
            sprite_overrides.insert(key, unique_syms.len());
        }
    }
    let mut palettes = BTreeMap::new();
    for (name, entries) in &raw_palettes {
        let non_transparent = entries.values().filter(|v| v.is_some()).count();
        ensure!(
            non_transparent <= budget.max_colors_per_palette,
            "@Palette/{name} has {non_transparent} non-transparent colors, exceeding the strictest supported chipset limit of {} colors per sub-palette",
            budget.max_colors_per_palette
        );
        palettes.insert(name.clone(), non_transparent);
    }
    for (base_name, target_chipset) in palette_overrides.keys() {
        ensure!(
            palettes.contains_key(base_name),
            "@Palette/{base_name}/{} overrides unknown base @Palette/{base_name}",
            target_chipset.id()
        );
    }

    // 2. Inspect sprites compiled by `pixel::assets`.
    let mut sprites = BTreeMap::new();
    let mut total_sprite_8x8_tiles = 0usize;
    if let Some(sprite_map) = pixel_assets.get("sprites").and_then(Json::as_object) {
        for (name, data) in sprite_map {
            let width = data.get("width").and_then(Json::as_u64).unwrap_or(0) as usize;
            let height = data.get("height").and_then(Json::as_u64).unwrap_or(0) as usize;
            ensure!(
                width > 0 && height > 0 && width % 8 == 0 && height % 8 == 0,
                "@Sprite/{name} size [{width}, {height}] must be multiples of 8x8 pixels for retro hardware"
            );
            let colors_len = data
                .get("colors")
                .and_then(Json::as_array)
                .map(|a| a.len().saturating_sub(1))
                .unwrap_or(0);
            ensure!(
                colors_len <= budget.max_colors_per_palette,
                "@Sprite/{name} uses {colors_len} non-transparent colors, exceeding the strictest chipset limit of {}",
                budget.max_colors_per_palette
            );
            let oam_tiles = (width / 8) * (height / 8);
            total_sprite_8x8_tiles += oam_tiles;
            sprites.insert(
                name.clone(),
                RetroSpriteMeta {
                    name: name.clone(),
                    width,
                    height,
                    oam_tiles,
                    color_count: colors_len,
                },
            );
        }
    }
    ensure!(
        total_sprite_8x8_tiles <= budget.max_sprite_tiles_per_bank,
        "Sprites require {total_sprite_8x8_tiles} 8x8 tiles, exceeding single-bank limit of {}",
        budget.max_sprite_tiles_per_bank
    );

    // 3. Collect animations compiled by `pixel::assets`.
    let mut animations = BTreeMap::new();
    if let Some(anim_map) = pixel_assets.get("animations").and_then(Json::as_object) {
        for (name, data) in anim_map {
            let frames = data
                .get("frames")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Json::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            animations.insert(name.clone(), frames);
        }
    }

    // 4. Parse retro-native `@Tile/<name>` sections (scoped `@Tile/<name>/<16bit|chipset>`
    // overrides are compiled directly by the web/16-bit renderers).
    let mut tiles = BTreeMap::new();
    let mut total_bg_8x8_tiles = 0usize;
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Tile") {
            continue;
        }
        if section.path.len() == 3 {
            let last = section.path[2].as_str();
            let is_ov = last.eq_ignore_ascii_case("16bit")
                || last.eq_ignore_ascii_case("8bit")
                || last.eq_ignore_ascii_case("handheld")
                || Chipset::parse(last).is_ok();
            if is_ov {
                continue;
            }
        }
        ensure!(section.path.len() == 2, "Expected @Tile/<name>");
        let name = section.path[1].clone();
        let palette_name = section
            .kv
            .get("palette")
            .and_then(Value::as_str)
            .with_context(|| format!("@Tile/{name}: missing palette"))?
            .to_string();
        let palette = raw_palettes
            .get(&palette_name)
            .with_context(|| format!("@Tile/{name}: unknown palette '{palette_name}'"))?;
        let rows = section
            .series
            .get("pixels")
            .with_context(|| format!("@Tile/{name}: missing pixels:"))?;
        let height = rows.len();
        ensure!(
            height == 8 || height == 16,
            "@Tile/{name}: height must be 8 or 16 pixels, got {height}"
        );
        let mut width = None;
        let mut pixels = Vec::with_capacity(height * height);
        let mut color_indices: HashMap<u32, u8> = HashMap::new();
        for (row_idx, row_val) in rows.iter().enumerate() {
            let row_json = json_value(row_val);
            let row = row_json
                .as_str()
                .with_context(|| format!("@Tile/{name}: pixel row {} must be a string", row_idx + 1))?;
            let w = *width.get_or_insert(row.len());
            ensure!(
                (w == 8 || w == 16) && row.len() == w && row.is_ascii(),
                "@Tile/{name}: row {} must be {} ASCII pixels (8 or 16 wide)",
                row_idx + 1,
                w
            );
            for sym in row.bytes() {
                let color = palette.get(&sym).with_context(|| {
                    format!(
                        "@Tile/{name}: unknown palette character '{}' in row {}",
                        sym as char,
                        row_idx + 1
                    )
                })?;
                let idx = match color {
                    None => 0,
                    Some(rgb) => {
                        let next = color_rank(palette, *rgb).unwrap_or((color_indices.len() + 1) as u8);
                        *color_indices.entry(*rgb).or_insert(next)
                    }
                };
                pixels.push(idx);
            }
        }
        let width = width.unwrap_or(8);
        ensure!(
            color_indices.len() <= budget.max_colors_per_palette,
            "@Tile/{name} uses {} colors, exceeding strictest chipset limit of {}",
            color_indices.len(),
            budget.max_colors_per_palette
        );
        total_bg_8x8_tiles += (width / 8) * (height / 8);
        let edge = |side: &str| section.kv.get(side).and_then(Value::as_str).map(str::to_string);
        tiles.insert(
            name.clone(),
            RetroTile {
                name,
                palette: palette_name,
                width,
                height,
                solid: bool_flag(section, "solid"),
                one_way: bool_flag(section, "one_way"),
                hazard: bool_flag(section, "hazard"),
                ladder: bool_flag(section, "ladder"),
                water: bool_flag(section, "water"),
                breakable: bool_flag(section, "breakable"),
                encounter: bool_flag(section, "encounter"),
                top: edge("top"),
                bottom: edge("bottom"),
                pixels,
            },
        );
    }

    // An edge is as solid, wet, or wild as the tile it ends.
    for tile in tiles.values().cloned().collect::<Vec<_>>() {
        for edge in [&tile.top, &tile.bottom].into_iter().flatten() {
            if let Some(edge) = tiles.get_mut(edge) {
                edge.solid |= tile.solid;
                edge.hazard |= tile.hazard;
                edge.one_way |= tile.one_way;
                edge.water |= tile.water;
                edge.encounter |= tile.encounter;
            }
        }
        for edge in [&tile.top, &tile.bottom].into_iter().flatten() {
            ensure!(tiles.contains_key(edge), "@Tile/{}: unknown edge tile '{edge}'", tile.name);
        }
    }

    ensure!(
        total_bg_8x8_tiles <= budget.max_bg_tiles_per_bank,
        "Background tiles require {total_bg_8x8_tiles} 8x8 tiles, exceeding single-bank limit of {}",
        budget.max_bg_tiles_per_bank
    );

    Ok(RetroAssetSummary {
        palettes,
        palette_overrides,
        tiles,
        sprites,
        sprite_overrides,
        animations,
        total_bg_8x8_tiles,
        total_sprite_8x8_tiles,
    })
}
