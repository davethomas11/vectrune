//! Asset compiler for `type = sprite2d` apps.
//!
//! Supports compact Rune vector sprites (`type = svg`, the default) with `defs:` and `shapes:`,
//! as well as external raster sprites/atlases (`type = png`, PNG/WebP/GIF/JPEG via `image`).

use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};
#[cfg(not(target_arch = "wasm32"))]
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::{json, Map, Value as Json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn text<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str)
}

pub(crate) fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

pub(crate) fn numbers(value: Option<&Value>, count: usize, label: &str) -> Result<Vec<f64>> {
    let values = value.map(json_value).context(format!("Missing {label}"))?;
    let values = values
        .as_array()
        .context(format!("{label} must be a list"))?;
    ensure!(values.len() == count, "{label} needs {count} values");
    values
        .iter()
        .map(|v| {
            let n = v
                .as_f64()
                .context(format!("{label} must contain numbers"))?;
            ensure!(n.is_finite(), "Invalid {label} value");
            Ok(n)
        })
        .collect()
}

pub(crate) fn integers(value: Option<&Value>, count: usize, label: &str) -> Result<Vec<i64>> {
    let nums = numbers(value, count, label)?;
    nums.into_iter()
        .map(|n| {
            ensure!(
                n.fract() == 0.0 && n.abs() <= 16384.0,
                "Invalid integer in {label}"
            );
            Ok(n as i64)
        })
        .collect()
}

/// Normalize `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `transparent`, or `none`.
pub(crate) fn normalize_color(raw: &str) -> Result<String> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("transparent") || s.eq_ignore_ascii_case("none") {
        return Ok("none".into());
    }
    if let Some(hex) = s.strip_prefix('#') {
        ensure!(
            matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid hex color '{s}' (expected #RGB, #RGBA, #RRGGBB, or #RRGGBBAA)"
        );
        return Ok(s.to_lowercase());
    }
    bail!("Invalid color '{s}' (expected #RRGGBB, #RRGGBBAA, or none)")
}

fn validate_paint(raw: &str, defs: &Map<String, Json>, label: &str) -> Result<String> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("transparent") || s.eq_ignore_ascii_case("none") {
        return Ok("none".into());
    }
    if s.starts_with('#') {
        return normalize_color(s);
    }
    ensure!(
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "{label}: invalid paint '{s}' (expected #RRGGBB, none, or a def name)"
    );
    ensure!(
        defs.contains_key(s),
        "{label}: unknown gradient/def '{s}' (hex colors must start with '#')"
    );
    Ok(s.to_string())
}

fn parse_f64(token: &str, label: &str) -> Result<f64> {
    let n: f64 = token
        .parse()
        .with_context(|| format!("{label}: expected number, got '{token}'"))?;
    ensure!(n.is_finite(), "{label}: non-finite number '{token}'");
    Ok(n)
}

fn parse_point(token: &str, label: &str) -> Result<[f64; 2]> {
    let (x, y) = token
        .split_once(',')
        .with_context(|| format!("{label}: expected x,y pair, got '{token}'"))?;
    Ok([parse_f64(x, label)?, parse_f64(y, label)?])
}

/// Tokenize a single line, preserving quoted segments both standalone (`path "M 0 0"`)
/// and attached to `key="quoted value"` attributes.
pub(crate) fn tokenize_line(line: &str) -> Result<Vec<String>> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let mut buf = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() {
                break;
            }
            if ch == '"' || ch == '\'' {
                let quote = chars.next().unwrap();
                let mut closed = false;
                while let Some(inner) = chars.next() {
                    if inner == '\\' {
                        if let Some(next) = chars.next() {
                            buf.push(next);
                        }
                    } else if inner == quote {
                        closed = true;
                        break;
                    } else {
                        buf.push(inner);
                    }
                }
                ensure!(closed, "Unterminated quoted string in line: {line}");
            } else {
                buf.push(ch);
                chars.next();
            }
        }
        tokens.push(buf);
    }
    Ok(tokens)
}

/// Parse a gradient definition such as:
///   `hull = linear(0 12 -> 0 52, #f4f9ff 0, #9bc4e8 0.55, #3a608a 1)`
///   `canopy = radial(58 29 14, #e0ffff 0, #42d9e6 0.5, #104e6e 1)`
fn parse_def_line(line: &str, label: &str) -> Result<Option<(String, Json)>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    let (name, expr) = trimmed.split_once('=').with_context(|| {
        format!("{label}: def must be 'name = linear(...)' or 'name = radial(...)'")
    })?;
    let name = name.trim();
    ensure!(
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "{label}: invalid def name '{name}'"
    );
    let expr = expr.trim();
    let (kind, inner) = if let Some(rest) = expr
        .strip_prefix("linear(")
        .and_then(|s| s.strip_suffix(')'))
    {
        ("linear", rest)
    } else if let Some(rest) = expr
        .strip_prefix("radial(")
        .and_then(|s| s.strip_suffix(')'))
    {
        ("radial", rest)
    } else {
        bail!("{label}: def '{name}' must be linear(...) or radial(...)");
    };

    let parts: Vec<&str> = inner
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    ensure!(
        parts.len() >= 3,
        "{label}: gradient '{name}' needs coordinates and at least 2 color stops"
    );

    let mut stops = Vec::with_capacity(parts.len() - 1);
    for stop in &parts[1..] {
        let mut ws = stop.split_whitespace();
        let col = ws
            .next()
            .with_context(|| format!("{label}: missing color in gradient stop '{stop}'"))?;
        let offset_str = ws
            .next()
            .with_context(|| format!("{label}: missing offset (0..1) in gradient stop '{stop}'"))?;
        ensure!(
            ws.next().is_none(),
            "{label}: unexpected extra tokens in gradient stop '{stop}'"
        );
        let offset = parse_f64(offset_str, label)?;
        ensure!(
            (0.0..=1.0).contains(&offset),
            "{label}: gradient stop offset must be between 0 and 1, got {offset}"
        );
        stops.push(json!([offset, normalize_color(col)?]));
    }

    if kind == "linear" {
        let (p0, p1) = parts[0]
            .split_once("->")
            .with_context(|| format!("{label}: linear gradient '{name}' needs 'x1 y1 -> x2 y2'"))?;
        let a: Vec<&str> = p0.split_whitespace().collect();
        let b: Vec<&str> = p1.split_whitespace().collect();
        ensure!(
            a.len() == 2 && b.len() == 2,
            "{label}: linear gradient '{name}' needs 'x1 y1 -> x2 y2'"
        );
        Ok(Some((
            name.to_string(),
            json!({
                "kind": "linear",
                "x1": parse_f64(a[0], label)?,
                "y1": parse_f64(a[1], label)?,
                "x2": parse_f64(b[0], label)?,
                "y2": parse_f64(b[1], label)?,
                "stops": stops,
            }),
        )))
    } else {
        let coords: Vec<&str> = parts[0].split_whitespace().collect();
        ensure!(
            coords.len() == 3 || coords.len() == 4,
            "{label}: radial gradient '{name}' needs 'cx cy r' (or 'cx cy r0 r1')"
        );
        let cx = parse_f64(coords[0], label)?;
        let cy = parse_f64(coords[1], label)?;
        let (r0, r1) = if coords.len() == 3 {
            (0.0, parse_f64(coords[2], label)?)
        } else {
            (parse_f64(coords[2], label)?, parse_f64(coords[3], label)?)
        };
        ensure!(
            r0 >= 0.0 && r1 > 0.0,
            "{label}: radial gradient '{name}' radius must be positive"
        );
        Ok(Some((
            name.to_string(),
            json!({
                "kind": "radial",
                "cx": cx,
                "cy": cy,
                "r0": r0,
                "r1": r1,
                "stops": stops,
            }),
        )))
    }
}

fn apply_style_attr(
    obj: &mut Map<String, Json>,
    token: &str,
    defs: &Map<String, Json>,
    label: &str,
) -> Result<()> {
    let (key, val) = token
        .split_once('=')
        .with_context(|| format!("{label}: expected key=value attribute, got '{token}'"))?;
    match key {
        "fill" => {
            obj.insert("fill".into(), json!(validate_paint(val, defs, label)?));
        }
        "stroke" => {
            if let Some((paint, width)) = val.split_once('/') {
                obj.insert("stroke".into(), json!(validate_paint(paint, defs, label)?));
                let w = parse_f64(width, label)?;
                ensure!(w > 0.0, "{label}: stroke width must be positive");
                obj.insert("strokeWidth".into(), json!(w));
            } else {
                obj.insert("stroke".into(), json!(validate_paint(val, defs, label)?));
            }
        }
        "width" | "stroke_width" => {
            let w = parse_f64(val, label)?;
            ensure!(w > 0.0, "{label}: stroke width must be positive");
            obj.insert("strokeWidth".into(), json!(w));
        }
        "opacity" => {
            let a = parse_f64(val, label)?;
            ensure!((0.0..=1.0).contains(&a), "{label}: opacity must be 0..1");
            obj.insert("opacity".into(), json!(a));
        }
        "r" | "rx" => {
            let r = parse_f64(val, label)?;
            ensure!(r >= 0.0, "{label}: corner radius must be non-negative");
            obj.insert("r".into(), json!(r));
        }
        "cap" => {
            ensure!(
                matches!(val, "butt" | "round" | "square"),
                "{label}: invalid line cap '{val}'"
            );
            obj.insert("cap".into(), json!(val));
        }
        "join" => {
            ensure!(
                matches!(val, "miter" | "round" | "bevel"),
                "{label}: invalid line join '{val}'"
            );
            obj.insert("join".into(), json!(val));
        }
        "blend" => {
            ensure!(
                matches!(val, "normal" | "add" | "screen" | "multiply"),
                "{label}: invalid blend mode '{val}'"
            );
            obj.insert("blend".into(), json!(val));
        }
        "rot" => {
            obj.insert("rot".into(), json!(parse_f64(val, label)?));
        }
        "scale" => {
            let s = parse_f64(val, label)?;
            obj.insert("sx".into(), json!(s));
            obj.insert("sy".into(), json!(s));
        }
        "sx" => {
            obj.insert("sx".into(), json!(parse_f64(val, label)?));
        }
        "sy" => {
            obj.insert("sy".into(), json!(parse_f64(val, label)?));
        }
        "flip" => {
            ensure!(
                matches!(val, "x" | "y" | "xy"),
                "{label}: flip must be x, y, or xy"
            );
            if val.contains('x') {
                obj.insert("flipX".into(), json!(true));
            }
            if val.contains('y') {
                obj.insert("flipY".into(), json!(true));
            }
        }
        other => bail!("{label}: unknown shape attribute '{other}'"),
    }
    Ok(())
}

fn parse_shape_line(line: &str, defs: &Map<String, Json>, label: &str) -> Result<Option<Json>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    let tokens = tokenize_line(trimmed)?;
    if tokens.is_empty() {
        return Ok(None);
    }
    let kind = tokens[0].as_str();
    let mut obj = Map::new();
    obj.insert("kind".into(), json!(kind));

    let attr_start = match kind {
        "rect" => {
            ensure!(tokens.len() >= 5, "{label}: rect needs 'x y w h'");
            obj.insert("x".into(), json!(parse_f64(&tokens[1], label)?));
            obj.insert("y".into(), json!(parse_f64(&tokens[2], label)?));
            obj.insert("w".into(), json!(parse_f64(&tokens[3], label)?));
            obj.insert("h".into(), json!(parse_f64(&tokens[4], label)?));
            5
        }
        "circle" => {
            ensure!(tokens.len() >= 4, "{label}: circle needs 'cx cy r'");
            obj.insert("cx".into(), json!(parse_f64(&tokens[1], label)?));
            obj.insert("cy".into(), json!(parse_f64(&tokens[2], label)?));
            let r = parse_f64(&tokens[3], label)?;
            ensure!(r >= 0.0, "{label}: circle radius must be non-negative");
            obj.insert("r".into(), json!(r));
            4
        }
        "ellipse" => {
            ensure!(tokens.len() >= 5, "{label}: ellipse needs 'cx cy rx ry'");
            obj.insert("cx".into(), json!(parse_f64(&tokens[1], label)?));
            obj.insert("cy".into(), json!(parse_f64(&tokens[2], label)?));
            let rx = parse_f64(&tokens[3], label)?;
            let ry = parse_f64(&tokens[4], label)?;
            ensure!(rx >= 0.0 && ry >= 0.0, "{label}: ellipse radii must be non-negative");
            obj.insert("rx".into(), json!(rx));
            obj.insert("ry".into(), json!(ry));
            5
        }
        "line" => {
            ensure!(tokens.len() >= 5, "{label}: line needs 'x1 y1 x2 y2'");
            obj.insert("x1".into(), json!(parse_f64(&tokens[1], label)?));
            obj.insert("y1".into(), json!(parse_f64(&tokens[2], label)?));
            obj.insert("x2".into(), json!(parse_f64(&tokens[3], label)?));
            obj.insert("y2".into(), json!(parse_f64(&tokens[4], label)?));
            5
        }
        "poly" | "polyline" => {
            let mut pts = Vec::new();
            let mut idx = 1;
            while idx < tokens.len() && !tokens[idx].contains('=') {
                pts.push(parse_point(&tokens[idx], label)?);
                idx += 1;
            }
            ensure!(
                pts.len() >= 2,
                "{label}: {kind} needs at least 2 x,y points"
            );
            obj.insert("points".into(), json!(pts));
            idx
        }
        "path" => {
            ensure!(tokens.len() >= 2, "{label}: path needs a quoted SVG path string");
            obj.insert("d".into(), json!(tokens[1]));
            2
        }
        other => bail!("{label}: unknown shape '{other}' (expected rect, circle, ellipse, line, poly, polyline, path, or group)"),
    };

    for attr in &tokens[attr_start..] {
        apply_style_attr(&mut obj, attr, defs, label)?;
    }

    Ok(Some(Json::Object(obj)))
}

fn parse_shape_items(items: &[Value], defs: &Map<String, Json>, label: &str) -> Result<Vec<Json>> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::String(line) => {
                if let Some(shape) = parse_shape_line(line, defs, label)? {
                    out.push(shape);
                }
            }
            Value::Map(map) => {
                for (header, children) in map {
                    let tokens = tokenize_line(header)?;
                    ensure!(
                        tokens.first().map(String::as_str) == Some("group"),
                        "{label}: nested shape block must start with 'group', got '{header}'"
                    );
                    let mut obj = Map::new();
                    obj.insert("kind".into(), json!("group"));
                    let mut idx = 1;
                    if idx < tokens.len() && !tokens[idx].contains('=') {
                        let [tx, ty] = parse_point(&tokens[idx], label)?;
                        obj.insert("tx".into(), json!(tx));
                        obj.insert("ty".into(), json!(ty));
                        idx += 1;
                    }
                    for attr in &tokens[idx..] {
                        apply_style_attr(&mut obj, attr, defs, label)?;
                    }
                    let child_items = match children {
                        Value::List(list) => parse_shape_items(list, defs, label)?,
                        _ => bail!("{label}: group children must be a list of shapes"),
                    };
                    obj.insert("children".into(), json!(child_items));
                    out.push(Json::Object(obj));
                }
            }
            _ => bail!("{label}: invalid entry in shapes:"),
        }
    }
    Ok(out)
}

fn resolve_asset_path(section: &Section, rel: &str) -> Result<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Ok(rel_path.to_path_buf());
    }
    if let Some(source_file) = &section.source_file {
        if let Some(parent) = Path::new(source_file).parent() {
            return Ok(parent.join(rel_path));
        }
    }
    Ok(rel_path.to_path_buf())
}

#[cfg(not(target_arch = "wasm32"))]
fn load_raster_data_uri(path: &Path, label: &str) -> Result<(u32, u32, String)> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("{label}: failed to read image '{}'", path.display()))?;
    let format = image::guess_format(&bytes)
        .with_context(|| format!("{label}: unsupported image format '{}'", path.display()))?;
    let decoded = image::load_from_memory_with_format(&bytes, format)
        .with_context(|| format!("{label}: failed to decode image '{}'", path.display()))?;
    let mime = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::WebP => "image/webp",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::Bmp => "image/bmp",
        _ => "application/octet-stream",
    };
    let data_uri = format!("data:{mime};base64,{}", BASE64.encode(&bytes));
    Ok((decoded.width(), decoded.height(), data_uri))
}

#[cfg(target_arch = "wasm32")]
fn load_raster_data_uri(_path: &Path, label: &str) -> Result<(u32, u32, String)> {
    bail!("{label}: external image files require the Vectrune CLI")
}

/// Validate and compile `@Defs`, `@Atlas`, `@Sprite` (default `type = svg`, or `type = png`),
/// and `@Animation` sections into a compact JSON asset bundle.
pub fn compile_assets(doc: &RuneDocument) -> Result<Json> {
    compile_assets_inner(None, doc, false)
}

/// Compile assets declared in a document partition, allowing empty sprite lists and
/// inheriting `@Defs` from the base document when referenced via `use_defs`.
pub fn compile_partial_assets(base_doc: &RuneDocument, partial_doc: &RuneDocument) -> Result<Json> {
    compile_assets_inner(Some(base_doc), partial_doc, true)
}

fn compile_assets_inner(
    base_doc: Option<&RuneDocument>,
    doc: &RuneDocument,
    allow_empty_sprites: bool,
) -> Result<Json> {
    // When compiling the root document, skip sections controlled by @Partial/<name>
    // so they are never eagerly read or inlined into the initial bundle.
    #[cfg(not(target_arch = "wasm32"))]
    let controlled: HashSet<(String, String)> = if base_doc.is_none() {
        crate::partitions::controlled_section_keys(doc)?
    } else {
        HashSet::new()
    };
    #[cfg(target_arch = "wasm32")]
    let controlled: HashSet<(String, String)> = HashSet::new();

    let mut shared_defs: HashMap<String, Map<String, Json>> = HashMap::new();
    for source_doc in base_doc.into_iter().chain(std::iter::once(doc)) {
        for section in &source_doc.sections {
            if section.path.first().map(String::as_str) != Some("Defs") {
                continue;
            }
            ensure!(section.path.len() == 2, "Expected @Defs/<name>");
            let label = section.path.join("/");
            let mut map = Map::new();
            if let Some(items) = section
                .series
                .get("defs")
                .or_else(|| section.series.get("gradients"))
            {
                for item in items {
                    if let Value::String(line) = item {
                        if let Some((k, v)) = parse_def_line(line, &label)? {
                            map.insert(k, v);
                        }
                    }
                }
            }
            shared_defs.insert(section.path[1].clone(), map);
        }
    }

    let mut atlases = Map::new();
    let mut atlas_meta: HashMap<String, (u32, u32, Option<[i64; 2]>)> = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Atlas") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Atlas/<name>");
        let name = section.path[1].clone();
        if controlled.contains(&("Atlas".into(), name.clone())) {
            continue;
        }
        let label = section.path.join("/");
        let src = text(section, "src").with_context(|| format!("{label}: missing src"))?;
        let full_path = resolve_asset_path(section, src)?;
        let (width, height, data_uri) = load_raster_data_uri(&full_path, &label)?;
        let cell = if section.kv.contains_key("cell") {
            let c = integers(section.kv.get("cell"), 2, &format!("{label} cell"))?;
            ensure!(
                c[0] > 0 && c[1] > 0,
                "{label}: cell dimensions must be positive"
            );
            Some([c[0], c[1]])
        } else {
            None
        };
        atlas_meta.insert(name.clone(), (width, height, cell));
        atlases.insert(
            name,
            json!({
                "width": width,
                "height": height,
                "cell": cell,
                "dataUri": data_uri,
            }),
        );
    }

    let mut sprites = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Sprite") {
            continue;
        }
        ensure!(section.path.len() >= 2, "Expected @Sprite/<name>[/frame]");
        let key = section.path[1..].join("/");
        if controlled.contains(&("Sprite".into(), key.clone())) {
            continue;
        }
        let label = section.path.join("/");

        // Default sprite type is `svg` (compact Rune vector), unless `type = png` or `src`/`atlas` is provided.
        let inferred_type = if section.kv.contains_key("src") || section.kv.contains_key("atlas") {
            "png"
        } else {
            "svg"
        };
        let sprite_type = text(section, "type")
            .unwrap_or(inferred_type)
            .to_ascii_lowercase();

        match sprite_type.as_str() {
            "svg" | "vector" => {
                let parent = if let Some(parent_name) = text(section, "extends") {
                    let p = sprites.get(parent_name).with_context(|| {
                        format!(
                            "{label}: extends unknown sprite '{parent_name}' (define parent first)"
                        )
                    })?;
                    ensure!(
                        p["type"] == "svg",
                        "{label}: extends '{parent_name}' must reference a vector sprite"
                    );
                    Some(p.clone())
                } else {
                    None
                };

                let size = if section.kv.contains_key("size") {
                    numbers(section.kv.get("size"), 2, &format!("{label} size"))?
                } else if let Some(ref p) = parent {
                    vec![
                        p["width"].as_f64().unwrap_or(64.0),
                        p["height"].as_f64().unwrap_or(64.0),
                    ]
                } else {
                    bail!("Missing {label} size");
                };
                ensure!(
                    size[0] >= 1.0 && size[0] <= 2048.0 && size[1] >= 1.0 && size[1] <= 2048.0,
                    "{label}: vector sprite size must be 1–2048 per axis"
                );
                let origin = if section.kv.contains_key("origin") {
                    numbers(section.kv.get("origin"), 2, &format!("{label} origin"))?
                } else if let Some(ref p) = parent {
                    vec![
                        p["origin"][0].as_f64().unwrap_or(size[0] / 2.0),
                        p["origin"][1].as_f64().unwrap_or(size[1] / 2.0),
                    ]
                } else {
                    vec![size[0] / 2.0, size[1] / 2.0]
                };

                let mut defs = Map::new();
                if let Some(ref p) = parent {
                    if let Some(p_defs) = p["defs"].as_object() {
                        for (k, v) in p_defs {
                            defs.insert(k.clone(), v.clone());
                        }
                    }
                }
                if let Some(use_defs) = text(section, "use_defs") {
                    let shared = shared_defs
                        .get(use_defs)
                        .with_context(|| format!("{label}: unknown @Defs/{use_defs}"))?;
                    for (k, v) in shared {
                        defs.insert(k.clone(), v.clone());
                    }
                }
                if let Some(def_lines) = section.series.get("defs") {
                    for item in def_lines {
                        if let Value::String(line) = item {
                            if let Some((k, v)) = parse_def_line(line, &label)? {
                                defs.insert(k, v);
                            }
                        }
                    }
                }

                let mut shapes = parent
                    .as_ref()
                    .and_then(|p| p["shapes"].as_array().cloned())
                    .unwrap_or_default();
                if let Some(raw_shapes) = section.series.get("shapes") {
                    shapes.extend(parse_shape_items(raw_shapes, &defs, &label)?);
                }
                ensure!(!shapes.is_empty(), "{label}: vector sprite needs shapes:");

                sprites.insert(
                    key,
                    json!({
                        "type": "svg",
                        "width": size[0],
                        "height": size[1],
                        "origin": origin,
                        "defs": defs,
                        "shapes": shapes,
                    }),
                );
            }
            "png" | "image" => {
                if let Some(atlas_name) = text(section, "atlas") {
                    let &(aw, ah, cell) = atlas_meta
                        .get(atlas_name)
                        .with_context(|| format!("{label}: unknown @Atlas/{atlas_name}"))?;
                    let region = if section.kv.contains_key("region") {
                        let r = integers(section.kv.get("region"), 4, &format!("{label} region"))?;
                        ensure!(
                            r[0] >= 0
                                && r[1] >= 0
                                && r[2] > 0
                                && r[3] > 0
                                && (r[0] + r[2]) as u32 <= aw
                                && (r[1] + r[3]) as u32 <= ah,
                            "{label}: region out of atlas bounds ({aw}x{ah})"
                        );
                        [r[0], r[1], r[2], r[3]]
                    } else if section.kv.contains_key("frame") {
                        let [cw, ch] = cell.with_context(|| {
                            format!("{label}: frame requires cell = [w, h] on @Atlas/{atlas_name}")
                        })?;
                        let f = integers(section.kv.get("frame"), 2, &format!("{label} frame"))?;
                        let x = f[0] * cw;
                        let y = f[1] * ch;
                        ensure!(
                            x >= 0 && y >= 0 && (x + cw) as u32 <= aw && (y + ch) as u32 <= ah,
                            "{label}: frame [{}, {}] out of atlas bounds",
                            f[0],
                            f[1]
                        );
                        [x, y, cw, ch]
                    } else {
                        [0, 0, aw as i64, ah as i64]
                    };
                    let origin = if section.kv.contains_key("origin") {
                        numbers(section.kv.get("origin"), 2, &format!("{label} origin"))?
                    } else {
                        vec![region[2] as f64 / 2.0, region[3] as f64 / 2.0]
                    };
                    sprites.insert(
                        key,
                        json!({
                            "type": "png",
                            "atlas": atlas_name,
                            "region": region,
                            "width": region[2],
                            "height": region[3],
                            "origin": origin,
                        }),
                    );
                } else if let Some(src) = text(section, "src") {
                    let full_path = resolve_asset_path(section, src)?;
                    let (w, h, data_uri) = load_raster_data_uri(&full_path, &label)?;
                    let region = if section.kv.contains_key("region") {
                        let r = integers(section.kv.get("region"), 4, &format!("{label} region"))?;
                        ensure!(
                            r[0] >= 0
                                && r[1] >= 0
                                && r[2] > 0
                                && r[3] > 0
                                && (r[0] + r[2]) as u32 <= w
                                && (r[1] + r[3]) as u32 <= h,
                            "{label}: region out of image bounds ({w}x{h})"
                        );
                        [r[0], r[1], r[2], r[3]]
                    } else {
                        [0, 0, w as i64, h as i64]
                    };
                    let origin = if section.kv.contains_key("origin") {
                        numbers(section.kv.get("origin"), 2, &format!("{label} origin"))?
                    } else {
                        vec![region[2] as f64 / 2.0, region[3] as f64 / 2.0]
                    };
                    sprites.insert(
                        key,
                        json!({
                            "type": "png",
                            "dataUri": data_uri,
                            "region": region,
                            "width": region[2],
                            "height": region[3],
                            "origin": origin,
                        }),
                    );
                } else {
                    bail!("{label}: type = png sprite needs src = \"...\" or atlas = <name>");
                }
            }
            other => bail!("{label}: unsupported sprite type '{other}' (expected svg or png)"),
        }
    }

    if !allow_empty_sprites {
        ensure!(
            !sprites.is_empty() || controlled.iter().any(|(k, _)| k == "Sprite"),
            "sprite2d game needs at least one @Sprite"
        );
    }

    let mut animations = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Animation") {
            continue;
        }
        ensure!(section.path.len() >= 2, "Expected @Animation/<name>");
        let anim_name = section.path[1..].join("/");
        if controlled.contains(&("Animation".into(), anim_name.clone())) {
            continue;
        }
        let frames = json_value(section.kv.get("frames").context("Animation needs frames")?);
        let frames_list = frames
            .as_array()
            .context("Animation frames must be a list")?;
        ensure!(
            !frames_list.is_empty(),
            "Animation needs at least one frame"
        );
        for frame in frames_list {
            ensure!(
                frame.as_str().is_some_and(|f| {
                    sprites.contains_key(f)
                        || controlled.contains(&("Sprite".into(), f.to_string()))
                }),
                "Unknown animation frame {frame}"
            );
        }
        let fps = section.kv.get("fps").map(json_value).unwrap_or(json!(10));
        ensure!(
            fps.as_f64().is_some_and(|f| f > 0.0 && f <= 120.0),
            "Animation fps must be 1–120"
        );
        let looping = section
            .kv
            .get("loop")
            .map(json_value)
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        animations.insert(
            anim_name,
            json!({ "frames": frames, "fps": fps, "loop": looping }),
        );
    }

    let mut cutscenes = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Cutscene") {
            continue;
        }
        ensure!(section.path.len() >= 2, "Expected @Cutscene/<name>");
        let name = section.path[1..].join("/");
        if controlled.contains(&("Cutscene".into(), name.clone())) {
            continue;
        }
        let label = section.path.join("/");
        let raw_lines = section
            .series
            .get("lines")
            .with_context(|| format!("{label}: cutscene needs lines:"))?;
        let mut lines = Vec::new();
        for item in raw_lines {
            let Value::String(line) = item else {
                bail!("{label}: cutscene lines must be text entries");
            };
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let tokens = tokenize_line(trimmed)?;
            let mut beat = Map::new();
            let mut inferred_side: Option<&str> = None;
            for tok in tokens {
                let (k, v) = tok.split_once('=').with_context(|| {
                    format!("{label}: expected key=value in '{trimmed}', got '{tok}'")
                })?;
                match k {
                    "left" => {
                        if v != "none" {
                            ensure!(
                                sprites.contains_key(v)
                                    || animations.contains_key(v)
                                    || controlled.contains(&("Sprite".into(), v.to_string())),
                                "{label}: unknown portrait sprite '{v}'"
                            );
                        }
                        beat.insert("left".into(), json!(v));
                        inferred_side.get_or_insert("left");
                    }
                    "right" => {
                        if v != "none" {
                            ensure!(
                                sprites.contains_key(v)
                                    || animations.contains_key(v)
                                    || controlled.contains(&("Sprite".into(), v.to_string())),
                                "{label}: unknown portrait sprite '{v}'"
                            );
                        }
                        beat.insert("right".into(), json!(v));
                        inferred_side.get_or_insert("right");
                    }
                    "side" => {
                        ensure!(
                            matches!(v, "left" | "right"),
                            "{label}: side must be left or right"
                        );
                        beat.insert("side".into(), json!(v));
                    }
                    "name" => {
                        beat.insert("name".into(), json!(v));
                    }
                    "color" => {
                        beat.insert("color".into(), json!(normalize_color(v)?));
                    }
                    "text" => {
                        beat.insert("text".into(), json!(v));
                    }
                    "sound" => {
                        beat.insert("sound".into(), json!(v));
                    }
                    other => bail!("{label}: unknown cutscene attribute '{other}'"),
                }
            }
            if !beat.contains_key("side") {
                if let Some(side) = inferred_side {
                    beat.insert("side".into(), json!(side));
                }
            }
            ensure!(
                beat.get("text")
                    .and_then(Json::as_str)
                    .is_some_and(|t| !t.is_empty()),
                "{label}: cutscene line is missing text=\"...\""
            );
            lines.push(Json::Object(beat));
        }
        ensure!(
            !lines.is_empty(),
            "{label}: cutscene needs at least one line"
        );
        let mut obj = Map::new();
        obj.insert("lines".into(), json!(lines));
        if let Some(next_action) = text(section, "next") {
            obj.insert("next".into(), json!(next_action));
        }
        if let Some(music) = text(section, "music") {
            obj.insert("music".into(), json!(music));
        }
        cutscenes.insert(name, Json::Object(obj));
    }

    Ok(json!({
        "atlases": atlases,
        "sprites": sprites,
        "animations": animations,
        "cutscenes": cutscenes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    #[test]
    fn parses_compact_svg_sprite_with_defs_and_groups() {
        let doc = parse_rune(
            r#"#!RUNE
@Sprite/viper/idle
size = [96, 64]
origin = [48, 32]
defs:
    hull = linear(0 12 -> 0 52, #f4f9ff 0, #9bc4e8 0.55, #3a608a 1)
    canopy = radial(58 29 14, #e0ffff 0, #42d9e6 0.5, #104e6e 1)
shapes:
    # engine glow
    circle 16 32 16 fill=#5ce1ff88 blend=add
    poly 88,32 22,14 34,32 22,50 fill=hull stroke=#0b1624/2.5 join=round
    ellipse 56 32 13 6 fill=canopy stroke=#0b2538/1.5
    group 48,32 rot=15 opacity=0.9:
        rect -4 -2 8 4 r=2 fill=#ffffff
        path "M 0 0 L 10 4 Z" fill=#ff5e4d
"#,
        )
        .unwrap();

        let compiled = compile_assets(&doc).unwrap();
        let sprite = &compiled["sprites"]["viper/idle"];
        assert_eq!(sprite["type"], "svg");
        assert_eq!(sprite["width"], 96.0);
        assert_eq!(sprite["height"], 64.0);
        assert_eq!(sprite["defs"]["hull"]["kind"], "linear");
        assert_eq!(sprite["defs"]["canopy"]["kind"], "radial");
        let shapes = sprite["shapes"].as_array().unwrap();
        assert_eq!(shapes.len(), 4);
        assert_eq!(shapes[0]["kind"], "circle");
        assert_eq!(shapes[0]["blend"], "add");
        assert_eq!(shapes[1]["kind"], "poly");
        assert_eq!(shapes[1]["strokeWidth"], 2.5);
        assert_eq!(shapes[3]["kind"], "group");
        assert_eq!(shapes[3]["children"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn rejects_unknown_gradient_reference() {
        let doc = parse_rune(
            r#"#!RUNE
@Sprite/bad
size = [32, 32]
shapes:
    circle 16 16 10 fill=missing
"#,
        )
        .unwrap();
        let err = compile_assets(&doc).unwrap_err().to_string();
        assert!(err.contains("unknown gradient/def 'missing'"), "{err}");
    }
}
