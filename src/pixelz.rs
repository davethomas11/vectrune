//! Shareable `.pixelz` hybrid pixel-art asset format (Text RLE `PIXELZ 1` + Binary `PXZ1`).
//!
//! Usable by every Vectrune app & game type (`pixel`, `pixel-3d`, `sprite2d`, `retro`,
//! `rune-web`) via standard `import "art.pixelz"` in any `.rune` file.
//!
//! - **Text `.pixelz` (`PIXELZ 1`)**: human-readable, git-diffable, declares bit-depth
//!   metadata (`bits = 8, 16`) and encodes pixel rows with compact RLE (`8g`, `2.2y`, `*`).
//! - **Binary `.pixelz` (`PXZ1`)**: ultra-compact bit/RLE-packed binary container using the
//!   same `.pixelz` extension, auto-detected by its 4-byte magic header `PXZ1`.

use crate::rune_ast::{RuneDocument, Section, Value};
use serde_json::{json, Map as JsonMap, Value as Json};
use std::collections::HashMap;

pub const PIXELZ_BINARY_MAGIC: &[u8; 4] = b"PXZ1";

pub const TILE_FLAG_SOLID: u8 = 0x01;
pub const TILE_FLAG_ONE_WAY: u8 = 0x02;
pub const TILE_FLAG_HAZARD: u8 = 0x04;
pub const TILE_FLAG_LADDER: u8 = 0x08;
pub const TILE_FLAG_WATER: u8 = 0x10;
pub const TILE_FLAG_BREAKABLE: u8 = 0x20;
pub const TILE_FLAG_ENCOUNTER: u8 = 0x40;
/// Binary files only: the names of the top and bottom edge tiles follow the flags.
const TILE_FLAG_EDGES: u8 = 0x80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelzPalette {
    pub name: String,
    /// `(symbol, hex_or_transparent)` — `.` is implicitly transparent if omitted.
    pub colors: Vec<(char, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelzTile {
    pub name: String,
    pub palette: String,
    pub width: u8,
    pub height: u8,
    pub flags: u8,
    /// Tile shown instead where a different tile is above (`top=shore`) or below (`bottom=porch`).
    pub top: Option<String>,
    pub bottom: Option<String>,
    pub rows: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelzSprite {
    pub name: String,
    pub palette: String,
    pub width: u8,
    pub height: u8,
    pub rows: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelzAnimation {
    pub name: String,
    pub fps: u8,
    pub frames: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelzFile {
    pub version: u8,
    /// Bit-depth targets declared in the header (e.g. `[8]`, `[16]`, `[8, 16]`).
    pub bits: Vec<u8>,
    pub default_tile_w: u8,
    pub default_tile_h: u8,
    pub palettes: Vec<PixelzPalette>,
    pub tiles: Vec<PixelzTile>,
    pub sprites: Vec<PixelzSprite>,
    pub animations: Vec<PixelzAnimation>,
}

impl Default for PixelzFile {
    fn default() -> Self {
        Self {
            version: 1,
            bits: vec![8, 16],
            default_tile_w: 8,
            default_tile_h: 8,
            palettes: Vec::new(),
            tiles: Vec::new(),
            sprites: Vec::new(),
            animations: Vec::new(),
        }
    }
}

/// Decode a single RLE row string (e.g. `"2.2y8.2y2."` -> `"..yy........yy.."`).
pub fn decode_rle_row(encoded: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut count_buf = String::new();
    for ch in encoded.chars() {
        if ch.is_ascii_digit() {
            count_buf.push(ch);
        } else if ch.is_whitespace() {
            continue;
        } else {
            let count = if count_buf.is_empty() {
                1usize
            } else {
                let n = count_buf
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid RLE repeat count '{count_buf}'"))?;
                count_buf.clear();
                n
            };
            for _ in 0..count {
                out.push(ch);
            }
        }
    }
    if !count_buf.is_empty() {
        return Err(format!("Dangling RLE count '{count_buf}' without symbol"));
    }
    Ok(out)
}

/// Encode a pixel row with compact RLE (e.g. `"..yy........yy.."` -> `"2.2y8.2y2."`).
pub fn encode_rle_row(row: &str) -> String {
    let mut out = String::new();
    let mut chars = row.chars().peekable();
    while let Some(ch) = chars.next() {
        let mut count = 1usize;
        while chars.peek() == Some(&ch) {
            chars.next();
            count += 1;
        }
        if count > 1 {
            out.push_str(&count.to_string());
        }
        out.push(ch);
    }
    out
}

/// Decode a `/`-delimited RLE grid with `*` / `<n>*` row-repeat tokens.
pub fn decode_rle_grid(spec: &str, expected_w: usize, expected_h: usize) -> Result<Vec<String>, String> {
    let mut rows: Vec<String> = Vec::new();
    for raw_tok in spec.split('/') {
        let tok = raw_tok.trim();
        if tok.is_empty() {
            continue;
        }
        if tok == "*" {
            let prev = rows
                .last()
                .cloned()
                .ok_or_else(|| "Row repeat '*' cannot appear on the first row".to_string())?;
            rows.push(prev);
            continue;
        }
        if let Some(num_str) = tok.strip_suffix('*') {
            if !num_str.is_empty() && num_str.chars().all(|c| c.is_ascii_digit()) {
                let n: usize = num_str
                    .parse()
                    .map_err(|_| format!("Invalid row repeat '{tok}'"))?;
                let prev = rows
                    .last()
                    .cloned()
                    .ok_or_else(|| format!("Row repeat '{tok}' cannot appear on the first row"))?;
                for _ in 0..n {
                    rows.push(prev.clone());
                }
                continue;
            }
        }
        let decoded = decode_rle_row(tok)?;
        if expected_w > 0 && decoded.len() != expected_w {
            return Err(format!(
                "Row {} decoded to width {}, expected {expected_w} (token: '{tok}')",
                rows.len() + 1,
                decoded.len()
            ));
        }
        rows.push(decoded);
    }
    if expected_h > 0 && rows.len() != expected_h {
        return Err(format!(
            "Grid decoded to {} rows, expected {expected_h}",
            rows.len()
        ));
    }
    Ok(rows)
}

/// Encode pixel rows into compact `/`-delimited RLE with `*` row repeats.
pub fn encode_rle_grid(rows: &[String]) -> String {
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let cur = &rows[i];
        tokens.push(encode_rle_row(cur));
        let mut reps = 0usize;
        while i + 1 + reps < rows.len() && &rows[i + 1 + reps] == cur {
            reps += 1;
        }
        if reps == 1 {
            tokens.push("*".to_string());
        } else if reps > 1 {
            tokens.push(format!("{reps}*"));
        }
        i += 1 + reps;
    }
    tokens.join(" / ")
}

fn parse_dim(s: &str) -> Option<(u8, u8)> {
    let (w, h) = s.split_once('x').or_else(|| s.split_once('X'))?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn flags_to_tokens(flags: u8) -> Vec<&'static str> {
    let mut out = Vec::new();
    if flags & TILE_FLAG_SOLID != 0 {
        out.push("solid");
    }
    if flags & TILE_FLAG_ONE_WAY != 0 {
        out.push("one_way");
    }
    if flags & TILE_FLAG_HAZARD != 0 {
        out.push("hazard");
    }
    if flags & TILE_FLAG_LADDER != 0 {
        out.push("ladder");
    }
    if flags & TILE_FLAG_WATER != 0 {
        out.push("water");
    }
    if flags & TILE_FLAG_BREAKABLE != 0 {
        out.push("breakable");
    }
    if flags & TILE_FLAG_ENCOUNTER != 0 {
        out.push("encounter");
    }
    out
}

fn parse_flag_token(tok: &str) -> Option<u8> {
    match tok {
        "solid" => Some(TILE_FLAG_SOLID),
        "one_way" => Some(TILE_FLAG_ONE_WAY),
        "hazard" => Some(TILE_FLAG_HAZARD),
        "ladder" => Some(TILE_FLAG_LADDER),
        "water" => Some(TILE_FLAG_WATER),
        "breakable" => Some(TILE_FLAG_BREAKABLE),
        "encounter" => Some(TILE_FLAG_ENCOUNTER),
        _ => None,
    }
}

impl PixelzFile {
    /// Parse either Binary (`PXZ1`) or Text (`PIXELZ 1`) `.pixelz` bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(PIXELZ_BINARY_MAGIC) {
            Self::from_binary(bytes)
        } else {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 in text .pixelz file: {e}"))?;
            Self::from_text(text)
        }
    }

    /// Parse compact human-readable Text `.pixelz` (`PIXELZ 1`).
    pub fn from_text(input: &str) -> Result<Self, String> {
        let mut file = PixelzFile::default();
        let mut saw_header = false;
        let mut logical_lines: Vec<String> = Vec::new();
        for raw in input.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if raw.starts_with(' ') || raw.starts_with('\t') {
                if let Some(last) = logical_lines.last_mut() {
                    if !last.ends_with(':') && !last.ends_with('/') {
                        last.push_str(" / ");
                    } else {
                        last.push(' ');
                    }
                    last.push_str(trimmed);
                    continue;
                }
            }
            logical_lines.push(trimmed.to_string());
        }

        for (idx, line) in logical_lines.iter().enumerate() {
            if idx == 0 && line.starts_with("PIXELZ") {
                saw_header = true;
                if let Some(ver) = line.split_whitespace().nth(1) {
                    file.version = ver
                        .parse::<u8>()
                        .map_err(|_| format!("Invalid PIXELZ version '{ver}'"))?;
                }
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if key == "bits" {
                    let parsed: Vec<u8> = val
                        .split(',')
                        .filter_map(|p| p.trim().parse::<u8>().ok())
                        .collect();
                    if !parsed.is_empty() {
                        file.bits = parsed;
                    }
                    continue;
                } else if key == "tile_size" {
                    if let Some((w, h)) = parse_dim(val) {
                        file.default_tile_w = w;
                        file.default_tile_h = h;
                    }
                    continue;
                }
            }

            let Some((head, body)) = line.split_once(':') else {
                return Err(format!("Expected ':' in .pixelz line: '{line}'"));
            };
            let tokens: Vec<&str> = head.split_whitespace().collect();
            if tokens.len() < 2 {
                return Err(format!("Invalid .pixelz entry header: '{head}'"));
            }
            let kind = tokens[0];
            let name = tokens[1].to_string();
            let body = body.trim();

            match kind {
                "pal" | "palette" => {
                    let mut colors = vec![('.', "transparent".to_string())];
                    for pair in body.split_whitespace() {
                        if let Some((sym, hex)) = pair.split_once('=') {
                            let ch = sym
                                .chars()
                                .next()
                                .ok_or_else(|| format!("Empty palette symbol in '{pair}'"))?;
                            if ch == '.' {
                                colors[0].1 = hex.to_string();
                            } else {
                                colors.push((ch, hex.to_string()));
                            }
                        }
                    }
                    file.palettes.push(PixelzPalette { name, colors });
                }
                "tile" => {
                    let mut palette = String::new();
                    let mut w = file.default_tile_w;
                    let mut h = file.default_tile_h;
                    let mut flags = 0u8;
                    let (mut top, mut bottom) = (None, None);
                    for &tok in &tokens[2..] {
                        if let Some(f) = parse_flag_token(tok) {
                            flags |= f;
                        } else if let Some(edge) = tok.strip_prefix("top=") {
                            top = Some(edge.to_string());
                        } else if let Some(edge) = tok.strip_prefix("bottom=") {
                            bottom = Some(edge.to_string());
                        } else if let Some((dw, dh)) = parse_dim(tok) {
                            w = dw;
                            h = dh;
                        } else if tok == "8bit" || tok == "16bit" {
                            // Optional bit-depth annotation on entry
                        } else if palette.is_empty() {
                            palette = tok.to_string();
                        }
                    }
                    let rows = decode_rle_grid(body, w as usize, h as usize)
                        .map_err(|e| format!("tile '{name}': {e}"))?;
                    file.tiles.push(PixelzTile {
                        name,
                        palette,
                        width: w,
                        height: h,
                        flags,
                        top,
                        bottom,
                        rows,
                    });
                }
                "sprite" | "spr" => {
                    let mut palette = String::new();
                    let mut w = 8u8;
                    let mut h = 8u8;
                    for &tok in &tokens[2..] {
                        if let Some((dw, dh)) = parse_dim(tok) {
                            w = dw;
                            h = dh;
                        } else if tok == "8bit" || tok == "16bit" {
                            // Optional bit-depth annotation on entry
                        } else if palette.is_empty() {
                            palette = tok.to_string();
                        }
                    }
                    let rows = decode_rle_grid(body, w as usize, h as usize)
                        .map_err(|e| format!("sprite '{name}': {e}"))?;
                    file.sprites.push(PixelzSprite {
                        name,
                        palette,
                        width: w,
                        height: h,
                        rows,
                    });
                }
                "anim" | "animation" => {
                    let fps = tokens
                        .get(2)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(6);
                    let frames: Vec<String> = body
                        .split(',')
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    file.animations.push(PixelzAnimation { name, fps, frames });
                }
                _ => {
                    return Err(format!("Unknown .pixelz entry kind '{kind}'"));
                }
            }
        }
        if !saw_header && file.palettes.is_empty() && file.tiles.is_empty() && file.sprites.is_empty() {
            return Err("Empty or unrecognized .pixelz file (expected 'PIXELZ 1' header)".into());
        }
        Ok(file)
    }

    /// Serialize to compact human-readable Text `.pixelz` (`PIXELZ 1`).
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("PIXELZ {}\n", self.version));
        let bits_str: Vec<String> = self.bits.iter().map(|b| b.to_string()).collect();
        out.push_str(&format!("bits = {}\n", bits_str.join(", ")));
        out.push_str(&format!(
            "tile_size = {}x{}\n\n",
            self.default_tile_w, self.default_tile_h
        ));

        for p in &self.palettes {
            let pairs: Vec<String> = p
                .colors
                .iter()
                .filter(|(c, v)| !(*c == '.' && v == "transparent"))
                .map(|(c, v)| format!("{c}={v}"))
                .collect();
            out.push_str(&format!("pal {} : {}\n", p.name, pairs.join(" ")));
        }
        if !self.palettes.is_empty() {
            out.push('\n');
        }
        for t in &self.tiles {
            let mut head = format!("tile {} {}", t.name, t.palette);
            if t.width != self.default_tile_w || t.height != self.default_tile_h {
                head.push_str(&format!(" {}x{}", t.width, t.height));
            }
            for fl in flags_to_tokens(t.flags) {
                head.push(' ');
                head.push_str(fl);
            }
            for (side, edge) in [("top", &t.top), ("bottom", &t.bottom)] {
                if let Some(edge) = edge {
                    head.push_str(&format!(" {side}={edge}"));
                }
            }
            out.push_str(&format!("{head} : {}\n", encode_rle_grid(&t.rows)));
        }
        if !self.tiles.is_empty() {
            out.push('\n');
        }
        for s in &self.sprites {
            out.push_str(&format!(
                "sprite {} {}x{} {} : {}\n",
                s.name,
                s.width,
                s.height,
                s.palette,
                encode_rle_grid(&s.rows)
            ));
        }
        if !self.sprites.is_empty() {
            out.push('\n');
        }
        for a in &self.animations {
            out.push_str(&format!(
                "anim {} {} : {}\n",
                a.name,
                a.fps,
                a.frames.join(", ")
            ));
        }
        out
    }

    /// Serialize to compact binary `.pixelz` (`PXZ1` container).
    pub fn to_binary(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(PIXELZ_BINARY_MAGIC);
        buf.push(self.version);
        let mut bits_mask = 0u8;
        if self.bits.contains(&8) {
            bits_mask |= 0x01;
        }
        if self.bits.contains(&16) {
            bits_mask |= 0x02;
        }
        if bits_mask == 0 {
            bits_mask = 0x03;
        }
        buf.push(bits_mask);
        buf.push(self.default_tile_w);
        buf.push(self.default_tile_h);

        let write_str = |b: &mut Vec<u8>, s: &str| {
            let bytes = s.as_bytes();
            b.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
            b.extend_from_slice(bytes);
        };
        let write_rle_rows = |b: &mut Vec<u8>, rows: &[String]| {
            let flat: Vec<u8> = rows.iter().flat_map(|r| r.bytes()).collect();
            let mut runs: Vec<(u8, u8)> = Vec::new();
            let mut i = 0;
            while i < flat.len() {
                let sym = flat[i];
                let mut cnt = 1u8;
                while i + (cnt as usize) < flat.len() && flat[i + (cnt as usize)] == sym && cnt < 255 {
                    cnt += 1;
                }
                runs.push((cnt, sym));
                i += cnt as usize;
            }
            b.extend_from_slice(&(runs.len() as u16).to_le_bytes());
            for (cnt, sym) in runs {
                b.push(cnt);
                b.push(sym);
            }
        };

        // Palettes
        buf.extend_from_slice(&(self.palettes.len() as u16).to_le_bytes());
        for p in &self.palettes {
            write_str(&mut buf, &p.name);
            buf.push(p.colors.len() as u8);
            for (sym, val) in &p.colors {
                buf.push(*sym as u8);
                write_str(&mut buf, val);
            }
        }
        // Tiles
        buf.extend_from_slice(&(self.tiles.len() as u16).to_le_bytes());
        for t in &self.tiles {
            write_str(&mut buf, &t.name);
            write_str(&mut buf, &t.palette);
            buf.push(t.width);
            buf.push(t.height);
            let edges = t.top.is_some() || t.bottom.is_some();
            buf.push(t.flags | if edges { TILE_FLAG_EDGES } else { 0 });
            if edges {
                write_str(&mut buf, t.top.as_deref().unwrap_or(""));
                write_str(&mut buf, t.bottom.as_deref().unwrap_or(""));
            }
            write_rle_rows(&mut buf, &t.rows);
        }
        // Sprites
        buf.extend_from_slice(&(self.sprites.len() as u16).to_le_bytes());
        for s in &self.sprites {
            write_str(&mut buf, &s.name);
            write_str(&mut buf, &s.palette);
            buf.push(s.width);
            buf.push(s.height);
            write_rle_rows(&mut buf, &s.rows);
        }
        // Animations
        buf.extend_from_slice(&(self.animations.len() as u16).to_le_bytes());
        for a in &self.animations {
            write_str(&mut buf, &a.name);
            buf.push(a.fps);
            buf.push(a.frames.len() as u8);
            for fr in &a.frames {
                write_str(&mut buf, fr);
            }
        }
        buf
    }

    /// Decode compact binary `.pixelz` (`PXZ1` container).
    pub fn from_binary(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 8 || &bytes[0..4] != PIXELZ_BINARY_MAGIC {
            return Err("Invalid PXZ1 binary .pixelz header".into());
        }
        let mut pos = 4usize;
        let read_u8 = |p: &mut usize| -> Result<u8, String> {
            let b = *bytes.get(*p).ok_or_else(|| "Unexpected EOF in PXZ1".to_string())?;
            *p += 1;
            Ok(b)
        };
        let read_u16 = |p: &mut usize| -> Result<u16, String> {
            let slice = bytes.get(*p..*p + 2).ok_or_else(|| "Unexpected EOF in PXZ1".to_string())?;
            *p += 2;
            Ok(u16::from_le_bytes([slice[0], slice[1]]))
        };
        let read_str = |p: &mut usize| -> Result<String, String> {
            let len = read_u16(p)? as usize;
            let slice = bytes.get(*p..*p + len).ok_or_else(|| "Unexpected EOF in PXZ1 string".to_string())?;
            *p += len;
            String::from_utf8(slice.to_vec()).map_err(|e| format!("Invalid UTF-8 in PXZ1: {e}"))
        };
        let read_rle_rows = |p: &mut usize, w: u8, h: u8| -> Result<Vec<String>, String> {
            let run_count = read_u16(p)? as usize;
            let mut flat = Vec::with_capacity((w as usize) * (h as usize));
            for _ in 0..run_count {
                let cnt = read_u8(p)?;
                let sym = read_u8(p)?;
                for _ in 0..cnt {
                    flat.push(sym);
                }
            }
            if flat.len() != (w as usize) * (h as usize) {
                return Err(format!("PXZ1 pixel count mismatch: got {}, expected {}x{}", flat.len(), w, h));
            }
            let mut rows = Vec::with_capacity(h as usize);
            for y in 0..(h as usize) {
                let slice = &flat[y * (w as usize)..(y + 1) * (w as usize)];
                rows.push(String::from_utf8(slice.to_vec()).map_err(|_| "Non-ASCII pixel byte in PXZ1".to_string())?);
            }
            Ok(rows)
        };

        let version = read_u8(&mut pos)?;
        let bits_mask = read_u8(&mut pos)?;
        let mut bits = Vec::new();
        if bits_mask & 0x01 != 0 {
            bits.push(8);
        }
        if bits_mask & 0x02 != 0 {
            bits.push(16);
        }
        if bits.is_empty() {
            bits.push(8);
        }
        let default_tile_w = read_u8(&mut pos)?;
        let default_tile_h = read_u8(&mut pos)?;

        let pal_count = read_u16(&mut pos)? as usize;
        let mut palettes = Vec::with_capacity(pal_count);
        for _ in 0..pal_count {
            let name = read_str(&mut pos)?;
            let ccount = read_u8(&mut pos)? as usize;
            let mut colors = Vec::with_capacity(ccount);
            for _ in 0..ccount {
                let sym = read_u8(&mut pos)? as char;
                let val = read_str(&mut pos)?;
                colors.push((sym, val));
            }
            palettes.push(PixelzPalette { name, colors });
        }

        let tile_count = read_u16(&mut pos)? as usize;
        let mut tiles = Vec::with_capacity(tile_count);
        for _ in 0..tile_count {
            let name = read_str(&mut pos)?;
            let palette = read_str(&mut pos)?;
            let width = read_u8(&mut pos)?;
            let height = read_u8(&mut pos)?;
            let flags = read_u8(&mut pos)?;
            let (mut top, mut bottom) = (None, None);
            if flags & TILE_FLAG_EDGES != 0 {
                top = Some(read_str(&mut pos)?).filter(|e| !e.is_empty());
                bottom = Some(read_str(&mut pos)?).filter(|e| !e.is_empty());
            }
            let flags = flags & !TILE_FLAG_EDGES;
            let rows = read_rle_rows(&mut pos, width, height)?;
            tiles.push(PixelzTile {
                name,
                palette,
                width,
                height,
                flags,
                top,
                bottom,
                rows,
            });
        }

        let spr_count = read_u16(&mut pos)? as usize;
        let mut sprites = Vec::with_capacity(spr_count);
        for _ in 0..spr_count {
            let name = read_str(&mut pos)?;
            let palette = read_str(&mut pos)?;
            let width = read_u8(&mut pos)?;
            let height = read_u8(&mut pos)?;
            let rows = read_rle_rows(&mut pos, width, height)?;
            sprites.push(PixelzSprite {
                name,
                palette,
                width,
                height,
                rows,
            });
        }

        let anim_count = read_u16(&mut pos)? as usize;
        let mut animations = Vec::with_capacity(anim_count);
        for _ in 0..anim_count {
            let name = read_str(&mut pos)?;
            let fps = read_u8(&mut pos)?;
            let fcount = read_u8(&mut pos)? as usize;
            let mut frames = Vec::with_capacity(fcount);
            for _ in 0..fcount {
                frames.push(read_str(&mut pos)?);
            }
            animations.push(PixelzAnimation { name, fps, frames });
        }

        Ok(PixelzFile {
            version,
            bits,
            default_tile_w,
            default_tile_h,
            palettes,
            tiles,
            sprites,
            animations,
        })
    }

    /// Extract all `@Palette`, `@Tile`, `@Sprite`, and `@Animation` sections from a `RuneDocument`.
    pub fn from_rune_document(doc: &RuneDocument) -> Self {
        let mut file = PixelzFile::default();
        let json_val = |v: &Value| -> Json {
            match v {
                Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
                _ => v.to_json(),
            }
        };
        let bool_kv = |s: &Section, k: &str| -> bool {
            match s.kv.get(k) {
                Some(Value::Bool(b)) => *b,
                Some(Value::String(st)) => st.eq_ignore_ascii_case("true"),
                _ => false,
            }
        };

        for sec in &doc.sections {
            let head = sec.path.first().map(String::as_str);
            match head {
                Some("Palette") if sec.path.len() >= 2 => {
                    let name = sec.path[1..].join("/");
                    let mut colors = Vec::new();
                    if let Some(obj) = sec.kv.get("colors").map(json_val).and_then(|v| v.as_object().cloned()) {
                        for (k, v) in obj {
                            if let (Some(ch), Some(hex)) = (k.chars().next(), v.as_str()) {
                                colors.push((ch, hex.to_string()));
                            }
                        }
                    }
                    file.palettes.push(PixelzPalette { name, colors });
                }
                Some("Tile") if sec.path.len() >= 2 => {
                    let name = sec.path[1..].join("/");
                    let palette = sec.kv.get("palette").and_then(Value::as_str).unwrap_or("").to_string();
                    let rows: Vec<String> = sec
                        .series
                        .get("pixels")
                        .map(|v| v.iter().filter_map(|x| json_val(x).as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    let height = rows.len() as u8;
                    let width = rows.first().map(|r| r.len() as u8).unwrap_or(8);
                    let mut flags = 0u8;
                    if bool_kv(sec, "solid") { flags |= TILE_FLAG_SOLID; }
                    if bool_kv(sec, "one_way") { flags |= TILE_FLAG_ONE_WAY; }
                    if bool_kv(sec, "hazard") { flags |= TILE_FLAG_HAZARD; }
                    if bool_kv(sec, "ladder") { flags |= TILE_FLAG_LADDER; }
                    if bool_kv(sec, "water") { flags |= TILE_FLAG_WATER; }
                    if bool_kv(sec, "breakable") { flags |= TILE_FLAG_BREAKABLE; }
                    if bool_kv(sec, "encounter") { flags |= TILE_FLAG_ENCOUNTER; }
                    let edge = |side: &str| sec.kv.get(side).and_then(Value::as_str).map(str::to_string);
                    let (top, bottom) = (edge("top"), edge("bottom"));
                    file.tiles.push(PixelzTile {
                        name,
                        palette,
                        width,
                        height,
                        flags,
                        top,
                        bottom,
                        rows,
                    });
                }
                Some("Sprite") if sec.path.len() >= 2 => {
                    let name = sec.path[1..].join("/");
                    let palette = sec.kv.get("palette").and_then(Value::as_str).unwrap_or("").to_string();
                    let rows: Vec<String> = sec
                        .series
                        .get("pixels")
                        .map(|v| v.iter().filter_map(|x| json_val(x).as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    let height = rows.len() as u8;
                    let width = rows.first().map(|r| r.len() as u8).unwrap_or(8);
                    file.sprites.push(PixelzSprite {
                        name,
                        palette,
                        width,
                        height,
                        rows,
                    });
                }
                Some("Animation") if sec.path.len() >= 2 => {
                    let name = sec.path[1..].join("/");
                    let fps = sec
                        .kv
                        .get("fps")
                        .and_then(|v| match v {
                            Value::Number(n) => Some(*n as u8),
                            Value::String(s) => s.trim().parse().ok(),
                            _ => None,
                        })
                        .unwrap_or(6);
                    let frames: Vec<String> = sec
                        .kv
                        .get("frames")
                        .map(json_val)
                        .and_then(|v| v.as_array().cloned())
                        .map(|arr| arr.iter().filter_map(Json::as_str).map(str::to_string).collect())
                        .unwrap_or_default();
                    file.animations.push(PixelzAnimation { name, fps, frames });
                }
                _ => {}
            }
        }
        file
    }

    /// Lower a `PixelzFile` into standard `RuneDocument` `@Palette`, `@Tile`, `@Sprite`,
    /// and `@Animation` sections usable by every Vectrune game/app runtime.
    pub fn to_rune_document(&self, source_file: Option<String>) -> RuneDocument {
        let mut sections = Vec::new();

        for p in &self.palettes {
            let mut path = vec!["Palette".to_string()];
            path.extend(p.name.split('/').map(str::to_string));
            let mut obj = JsonMap::new();
            for (sym, hex) in &p.colors {
                obj.insert(sym.to_string(), json!(hex));
            }
            let mut kv = HashMap::new();
            kv.insert(
                "colors".to_string(),
                Value::String(Json::Object(obj).to_string()),
            );
            sections.push(Section {
                path,
                kv,
                series: HashMap::new(),
                records: Vec::new(),
                mapper_config: None,
                source_file: source_file.clone(),
            });
        }

        for t in &self.tiles {
            let mut path = vec!["Tile".to_string()];
            path.extend(t.name.split('/').map(str::to_string));
            let mut kv = HashMap::new();
            kv.insert("palette".to_string(), Value::String(t.palette.clone()));
            for fl in flags_to_tokens(t.flags) {
                kv.insert(fl.to_string(), Value::Bool(true));
            }
            for (side, edge) in [("top", &t.top), ("bottom", &t.bottom)] {
                if let Some(edge) = edge {
                    kv.insert(side.to_string(), Value::String(edge.clone()));
                }
            }
            let mut series = HashMap::new();
            series.insert(
                "pixels".to_string(),
                t.rows.iter().map(|r| Value::String(r.clone())).collect(),
            );
            sections.push(Section {
                path,
                kv,
                series,
                records: Vec::new(),
                mapper_config: None,
                source_file: source_file.clone(),
            });
        }

        for s in &self.sprites {
            let mut path = vec!["Sprite".to_string()];
            path.extend(s.name.split('/').map(str::to_string));
            let mut kv = HashMap::new();
            kv.insert("palette".to_string(), Value::String(s.palette.clone()));
            kv.insert(
                "size".to_string(),
                Value::List(vec![
                    Value::Number(s.width as f64),
                    Value::Number(s.height as f64),
                ]),
            );
            let mut series = HashMap::new();
            series.insert(
                "pixels".to_string(),
                s.rows.iter().map(|r| Value::String(r.clone())).collect(),
            );
            sections.push(Section {
                path,
                kv,
                series,
                records: Vec::new(),
                mapper_config: None,
                source_file: source_file.clone(),
            });
        }

        for a in &self.animations {
            let mut path = vec!["Animation".to_string()];
            path.extend(a.name.split('/').map(str::to_string));
            let mut kv = HashMap::new();
            kv.insert("fps".to_string(), Value::Number(a.fps as f64));
            kv.insert(
                "frames".to_string(),
                Value::List(a.frames.iter().map(|f| Value::String(f.clone())).collect()),
            );
            sections.push(Section {
                path,
                kv,
                series: HashMap::new(),
                records: Vec::new(),
                mapper_config: None,
                source_file: source_file.clone(),
            });
        }

        RuneDocument::new(sections)
    }
}

/// Convenience loader called by `rune_parser` when importing any `.pixelz` file.
pub fn load_pixelz_bytes(bytes: &[u8], source_name: &str) -> Result<RuneDocument, String> {
    let pf = PixelzFile::from_bytes(bytes)?;
    Ok(pf.to_rune_document(Some(source_name.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixelz_hybrid_text_and_binary_roundtrip_exact_pixels() {
        let sample = r#"
PIXELZ 1
bits = 8, 16
tile_size = 8x8

pal demo : k=#101020 r=#e04060 y=#ffd060
tile brick demo solid : 8r / r2k2r2kr / 5* / 8k
sprite hero 8x8 demo : 2.4y2. / .y4ry. / 2* / .2r2.2r. / .2k2.2k. / 8. / *
anim hero_idle 6 : hero
"#;
        let parsed = PixelzFile::from_text(sample).unwrap();
        assert_eq!(parsed.bits, vec![8, 16]);
        assert_eq!(parsed.tiles.len(), 1);
        assert_eq!(parsed.tiles[0].rows[0], "rrrrrrrr");
        assert_eq!(parsed.tiles[0].rows[1], "rkkrrkkr");
        assert_eq!(parsed.tiles[0].rows[2], "rkkrrkkr");
        assert_eq!(parsed.tiles[0].flags & TILE_FLAG_SOLID, TILE_FLAG_SOLID);
        assert_eq!(parsed.sprites[0].rows[0], "..yyyy..");

        // Round-trip through PXZ1 binary container
        let bin = parsed.to_binary();
        assert!(bin.starts_with(b"PXZ1"));
        let decoded_bin = PixelzFile::from_bytes(&bin).unwrap();
        assert_eq!(decoded_bin, parsed);

        // Round-trip through RuneDocument -> pixel::assets (shared across all Vectrune game types!)
        let doc = decoded_bin.to_rune_document(Some("demo.pixelz".into()));
        let pixel_assets = crate::apps::pixel::assets(&doc).unwrap();
        assert!(pixel_assets["sprites"]["hero"]["width"] == 8);
        assert_eq!(
            pixel_assets["animations"]["hero_idle"]["fps"].as_f64(),
            Some(6.0)
        );
    }

    #[test]
    fn tile_edges_survive_every_format() {
        let text = "PIXELZ 1\nbits = 8\ntile_size = 8x8\npal p : k=#101020 r=#e04060\ntile shore p : 8* / 8*\ntile pond p solid top=shore : 8r / 7*\n";
        let text = text.replace("8* / 8*", "8k / 7*");
        let file = PixelzFile::from_text(&text).unwrap();
        assert_eq!(file.tiles[1].top.as_deref(), Some("shore"));
        assert_eq!(file.tiles[1].bottom, None);
        assert_eq!(file.tiles[1].flags, TILE_FLAG_SOLID);
        assert_eq!(PixelzFile::from_bytes(&file.to_binary()).unwrap(), file);
        assert_eq!(PixelzFile::from_text(&file.to_text()).unwrap(), file);
    }

    #[test]
    fn yak_boy_art_pixelz_loads_and_roundtrips_binary_pxz1() {
        let bytes = std::fs::read("examples/games/retro/yak_boy/art/art.pixelz").unwrap();
        let pf = PixelzFile::from_bytes(&bytes).unwrap();
        assert_eq!(pf.bits, vec![8, 16]);
        assert!(pf.tiles.len() >= 26);
        assert!(pf.sprites.len() >= 24);
        let bin = pf.to_binary();
        assert!(bin.starts_with(PIXELZ_BINARY_MAGIC));
        assert!(bin.len() < bytes.len(), "PXZ1 binary should be smaller than text .pixelz");
        let back = PixelzFile::from_bytes(&bin).unwrap();
        assert_eq!(back, pf);
    }
}
