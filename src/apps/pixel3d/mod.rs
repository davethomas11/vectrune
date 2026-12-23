//! Platform-independent pixel-3d compilation and assets.
#[cfg(feature = "pixel-desktop")]
pub mod desktop;
pub mod enhanced_lighting;
pub mod hud;
pub mod lighting;
pub mod model;
pub mod overlay;
pub mod raster;
mod scenes;
pub mod tv;
pub mod voxel;
pub mod voxel_scene;

use crate::rune_ast::{RuneDocument, Value};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Map, Value as Json};
use std::collections::HashMap;

fn text<'a>(section: &'a crate::rune_ast::Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str)
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

fn integers(value: Option<&Value>, count: usize, label: &str) -> Result<Vec<i64>> {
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
                .context(format!("{label} must contain integers"))?;
            ensure!(
                n.is_finite() && n.fract() == 0.0 && n.abs() <= 16384.0,
                "Invalid {label} value"
            );
            Ok(n as i64)
        })
        .collect()
}

fn color(value: &str) -> Result<Option<u32>> {
    if value == "transparent" {
        return Ok(None);
    }
    ensure!(
        value.len() == 7 && value.starts_with('#'),
        "Expected #RRGGBB or transparent, got {value}"
    );
    Ok(Some(
        u32::from_str_radix(&value[1..], 16).context("Invalid palette color")?,
    ))
}

fn pack_color(rgb: u32) -> u32 {
    0xff000000 | ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)
}

fn texture_runs(source: &str, width: usize, label: &str) -> Result<Vec<u8>> {
    let mut row = Vec::with_capacity(width);
    for token in source.split_whitespace() {
        let (symbol, count) = if let Some((symbol, count)) = token.split_once('*') {
            let count = count
                .parse::<usize>()
                .context(format!("{label}: invalid run count"))?;
            (symbol, count)
        } else {
            (token, 1)
        };
        ensure!(
            symbol.len() == 1 && symbol.is_ascii(),
            "{label}: runs need single ASCII palette symbols"
        );
        ensure!(
            count > 0 && count <= width - row.len(),
            "{label}: run exceeds row width or has zero count"
        );
        row.extend(std::iter::repeat_n(symbol.as_bytes()[0], count));
    }
    ensure!(
        row.len() == width,
        "{label}: expanded row must have {width} pixels, got {}",
        row.len()
    );
    Ok(row)
}

fn texture_rows(
    section: &crate::rune_ast::Section,
    width: usize,
    height: usize,
    label: &str,
) -> Result<Vec<Vec<u8>>> {
    let patterns = section
        .kv
        .get("patterns")
        .map(json_value)
        .unwrap_or(json!({}));
    let patterns = patterns
        .as_object()
        .context(format!("{label}: patterns must be an object"))?;
    let patterns: HashMap<String, Vec<u8>> = patterns
        .iter()
        .map(|(name, value)| {
            ensure!(!name.is_empty(), "{label}: pattern names cannot be empty");
            let value = value
                .as_str()
                .context(format!("{label}: pattern {name} must be a run string"))?;
            Ok((
                name.clone(),
                texture_runs(value, width, &format!("{label} pattern {name}"))?,
            ))
        })
        .collect::<Result<_>>()?;
    let entries = section
        .series
        .get("pixels")
        .context(format!("{label}: missing pixels:"))?;
    let mut rows = Vec::with_capacity(height);
    for (index, entry) in entries.iter().enumerate() {
        let entry = json_value(entry);
        let (row, repeat) = if let Some(row) = entry.as_str() {
            (row.as_bytes().to_vec(), 1)
        } else {
            let obj = entry.as_object().context(format!(
                "{label}: row {} must be a string or row object",
                index + 1
            ))?;
            ensure!(
                obj.keys()
                    .all(|k| ["row", "runs", "pattern", "repeat"].contains(&k.as_str())),
                "{label}: unknown compressed row property"
            );
            ensure!(
                ["row", "runs", "pattern"]
                    .iter()
                    .filter(|k| obj.contains_key(**k))
                    .count()
                    == 1,
                "{label}: row object needs exactly one of row, runs or pattern"
            );
            let repeat = obj
                .get("repeat")
                .map(|n| {
                    n.as_f64()
                        .context(format!("{label}: repeat must be numeric"))
                })
                .transpose()?
                .unwrap_or(1.0);
            ensure!(
                repeat.is_finite()
                    && repeat.fract() == 0.0
                    && repeat >= 1.0
                    && repeat <= height as f64,
                "{label}: repeat must be an integer from 1 to {height}"
            );
            let row = if let Some(value) = obj.get("row") {
                value
                    .as_str()
                    .context(format!("{label}: row must be a string"))?
                    .as_bytes()
                    .to_vec()
            } else if let Some(value) = obj.get("runs") {
                texture_runs(
                    value
                        .as_str()
                        .context(format!("{label}: runs must be a string"))?,
                    width,
                    label,
                )?
            } else {
                let name = obj["pattern"]
                    .as_str()
                    .context(format!("{label}: pattern must be a name"))?;
                patterns
                    .get(name)
                    .context(format!("{label}: unknown row pattern {name}"))?
                    .clone()
            };
            (row, repeat as usize)
        };
        ensure!(
            row.is_ascii() && row.len() == width,
            "{label}: row {} must have {width} ASCII pixels",
            index + 1
        );
        ensure!(
            rows.len() + repeat <= height,
            "{label}: expanded rows exceed texture height {height}"
        );
        rows.extend(std::iter::repeat_n(row, repeat));
    }
    ensure!(
        rows.len() == height,
        "{label}: expected {height} expanded rows, got {}",
        rows.len()
    );
    Ok(rows)
}

/// Compile textures (@Texture), sprites (@Sprite), palettes, and map (@Map)
pub fn compile_assets(doc: &RuneDocument) -> Result<Json> {
    let mut palettes = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Palette/<name>");
        let colors = section
            .kv
            .get("colors")
            .context("Palette needs colors = { ... }")?;
        let colors = json_value(colors);
        let colors = colors
            .as_object()
            .context("Palette colors must be an object")?;
        ensure!(
            !colors.is_empty() && colors.len() <= 256,
            "Palette needs 1–256 colors"
        );
        let mut palette = HashMap::new();
        for (symbol, value) in colors {
            ensure!(
                symbol.chars().count() == 1 && symbol.is_ascii(),
                "Palette symbols must be single ASCII characters"
            );
            palette.insert(
                symbol.as_bytes()[0],
                color(value.as_str().context("Palette colors must be strings")?)?,
            );
        }
        palettes.insert(section.path[1].clone(), palette);
    }

    // 1. Compile Sprites (billboards / items / enemies / weapons)
    let mut sprites = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Sprite") {
            continue;
        }
        let label = section.path.join("/");
        ensure!(section.path.len() >= 2, "Expected @Sprite/<name>[/frame]");
        let size = integers(section.kv.get("size"), 2, &format!("{label} size"))?;
        let palette_name = text(section, "palette").context(format!("{label}: missing palette"))?;
        let palette = palettes
            .get(palette_name)
            .context(format!("{label}: unknown palette {palette_name}"))?;
        let rows = section
            .series
            .get("pixels")
            .context(format!("{label}: missing pixels:"))?;
        ensure!(
            rows.len() == size[1] as usize,
            "{label}: expected {} rows, got {}",
            size[1],
            rows.len()
        );
        let mut colors = vec![Json::Null];
        let mut indices = HashMap::new();
        let mut pixels = Vec::new();
        for (row_number, row) in rows.iter().enumerate() {
            let row = json_value(row);
            let row = row
                .as_str()
                .context(format!("{label}: pixels must be quoted rows"))?;
            ensure!(
                row.is_ascii() && row.len() == size[0] as usize,
                "{label}: row {} must have {} pixels",
                row_number + 1,
                size[0]
            );
            for symbol in row.bytes() {
                let value = palette.get(&symbol).context(format!(
                    "{label}: unknown palette character {} in row {}",
                    symbol as char,
                    row_number + 1
                ))?;
                let index = match value {
                    None => 0,
                    Some(rgb) => *indices.entry(*rgb).or_insert_with(|| {
                        colors.push(json!(rgb));
                        colors.len() - 1
                    }),
                };
                pixels.push(index);
            }
        }
        let origin = if section.kv.contains_key("origin") {
            integers(section.kv.get("origin"), 2, &format!("{label} origin"))?
        } else {
            vec![size[0] / 2, size[1]]
        };
        sprites.insert(
            section.path[1..].join("/"),
            json!({"width":size[0],"height":size[1],"origin":origin,"colors":colors,"pixels":pixels}),
        );
    }

    // 2. Compile Textures (walls, floors, ceilings)
    let mut textures = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Texture") {
            continue;
        }
        let label = section.path.join("/");
        ensure!(section.path.len() >= 2, "Expected @Texture/<name>");
        let size = integers(section.kv.get("size"), 2, &format!("{label} size"))?;
        ensure!(
            size[0] == size[1] && [8, 16, 32, 64, 128, 256].contains(&size[0]),
            "{label}: texture size must be power-of-two square (8, 16, 32, 64, 128, 256)"
        );
        let palette_name = text(section, "palette").context(format!("{label}: missing palette"))?;
        let palette = palettes
            .get(palette_name)
            .context(format!("{label}: unknown palette {palette_name}"))?;
        let rows = texture_rows(section, size[0] as usize, size[1] as usize, &label)?;
        let mut pixels = Vec::with_capacity((size[0] * size[1]) as usize);
        for (row_number, row) in rows.iter().enumerate() {
            for symbol in row {
                let value = palette.get(symbol).context(format!(
                    "{label}: unknown palette character {} in row {}",
                    *symbol as char,
                    row_number + 1
                ))?;
                let rgb = value.unwrap_or(0x000000);
                // Packed 0xAABBGGRR
                let packed =
                    0xff000000 | ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff);
                pixels.push(packed);
            }
        }
        textures.insert(
            section.path[1..].join("/"),
            json!({"width":size[0],"height":size[1],"pixels":pixels}),
        );
    }

    let mut models = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Model") {
            continue;
        }
        let label = section.path.join("/");
        ensure!(section.path.len() >= 2, "Expected @Model/<name>");
        let palette_name = text(section, "palette").context(format!("{label}: missing palette"))?;
        let palette = palettes
            .get(palette_name)
            .context(format!("{label}: unknown palette {palette_name}"))?;
        let unit = section
            .kv
            .get("unit")
            .map(json_value)
            .unwrap_or(json!(0.125));
        let unit = unit
            .as_f64()
            .context(format!("{label}: unit must be numeric"))?;
        ensure!(
            unit.is_finite() && unit > 0.0 && unit <= 1.0,
            "{label}: unit must be greater than 0 and at most 1 world tile"
        );
        let emissive = section.kv.get("emissive").map(json_value);
        let emissive = emissive
            .as_ref()
            .map(|value| {
                let symbols = value
                    .as_str()
                    .context(format!("{label}: emissive needs palette symbols"))?;
                ensure!(
                    symbols
                        .bytes()
                        .all(|c| palette.get(&c).is_some_and(Option::is_some)),
                    "{label}: emissive symbols must be opaque palette colors"
                );
                Ok::<_, anyhow::Error>(symbols)
            })
            .transpose()?
            .unwrap_or("");
        let empty = Vec::new();
        let blocks = section.series.get("blocks").unwrap_or(&empty);
        let shapes = section.series.get("shapes").unwrap_or(&empty);
        ensure!(
            !(blocks.is_empty() && shapes.is_empty()) && blocks.len() + shapes.len() <= 256,
            "{label}: needs 1-256 blocks or shapes"
        );
        let parse_order = |object: &Map<String, Json>, kind_name: &str| -> Result<i64> {
            let Some(val) = object.get("order") else {
                return Ok(0);
            };
            let n = val
                .as_f64()
                .context(format!("{label}: {kind_name} order must be an integer"))?;
            ensure!(
                n.is_finite() && n.fract() == 0.0 && n.abs() <= 1000.0,
                "{label}: {kind_name} order must be an integer within [-1000, 1000]"
            );
            Ok(n as i64)
        };
        let mut compiled_with_order: Vec<(i64, usize, Json)> = Vec::new();
        for block in blocks {
            let block = json_value(block);
            let object = block
                .as_object()
                .context(format!("{label}: each block must be an object"))?;
            ensure!(
                object
                    .keys()
                    .all(|k| ["from", "size", "color", "order"].contains(&k.as_str())),
                "{label}: unknown block property"
            );
            let order = parse_order(object, "block")?;
            let triple = |key: &str, positive: bool| -> Result<Vec<f64>> {
                let list = block[key]
                    .as_array()
                    .context(format!("{label}: block {key} needs three integers"))?;
                ensure!(list.len() == 3, "{label}: block {key} needs three integers");
                list.iter()
                    .map(|v| {
                        let n = v
                            .as_f64()
                            .context(format!("{label}: block {key} must contain integers"))?;
                        ensure!(
                            n.is_finite()
                                && n.fract() == 0.0
                                && n.abs() <= 32.0
                                && (!positive || n > 0.0),
                            "{label}: block {key} must contain {}integers within 32 units",
                            if positive { "positive " } else { "" }
                        );
                        Ok(n * unit)
                    })
                    .collect()
            };
            let from = triple("from", false)?;
            let size = triple("size", true)?;
            let symbol = block["color"]
                .as_str()
                .context(format!("{label}: block color needs a palette symbol"))?;
            ensure!(
                symbol.len() == 1 && symbol.is_ascii(),
                "{label}: block color needs one ASCII palette symbol"
            );
            let rgb = palette
                .get(&symbol.as_bytes()[0])
                .context(format!("{label}: unknown palette symbol {symbol}"))?
                .context(format!("{label}: blocks cannot be transparent"))?;
            let mut surface = json!({"from":from,"size":size,"color":pack_color(rgb)});
            if emissive.contains(symbol) {
                surface["emissive"] = json!(true);
            }
            if order != 0 {
                surface["order"] = json!(order);
            }
            let load_idx = compiled_with_order.len();
            compiled_with_order.push((order, load_idx, surface));
        }
        for shape in shapes {
            let shape = json_value(shape);
            let object = shape
                .as_object()
                .context(format!("{label}: each shape must be an object"))?;
            let kind = shape["type"]
                .as_str()
                .context(format!("{label}: shape needs a type"))?;
            let keys: &[&str] = match kind {
                "sphere" => &["type", "center", "radius", "color", "order"],
                "cylinder" => &["type", "center", "radius", "height", "color", "order"],
                "ramp" => &["type", "from", "size", "color", "order"],
                _ => anyhow::bail!("{label}: unknown shape type {kind}"),
            };
            ensure!(
                object.keys().all(|k| keys.contains(&k.as_str())),
                "{label}: unknown {kind} property"
            );
            let order = parse_order(object, kind)?;
            let number = |v: &Json, positive: bool| -> Result<f64> {
                let n = v
                    .as_f64()
                    .context(format!("{label}: shape dimensions must be numeric"))?;
                ensure!(
                    n.is_finite() && n.abs() <= 32.0 && (!positive || n > 0.0),
                    "{label}: shape dimensions must be finite, within 32 units, and sizes positive"
                );
                Ok(n * unit)
            };
            let triple = |key: &str, positive: bool| -> Result<Vec<f64>> {
                let list = shape[key]
                    .as_array()
                    .context(format!("{label}: {kind} {key} needs three numbers"))?;
                ensure!(list.len() == 3, "{label}: {kind} {key} needs three numbers");
                list.iter().map(|v| number(v, positive)).collect()
            };
            let (from, size) = if kind == "ramp" {
                (triple("from", false)?, triple("size", true)?)
            } else {
                let center = triple("center", false)?;
                let radius = number(&shape["radius"], true)?;
                let height = if kind == "sphere" {
                    radius * 2.0
                } else {
                    number(&shape["height"], true)?
                };
                (
                    vec![
                        center[0] - radius,
                        center[1] - radius,
                        center[2] - height / 2.0,
                    ],
                    vec![radius * 2.0, radius * 2.0, height],
                )
            };
            let symbol = shape["color"]
                .as_str()
                .context(format!("{label}: shape color needs a palette symbol"))?;
            ensure!(
                symbol.len() == 1 && symbol.is_ascii(),
                "{label}: shape color needs one ASCII palette symbol"
            );
            let rgb = palette
                .get(&symbol.as_bytes()[0])
                .context(format!("{label}: unknown palette symbol {symbol}"))?
                .context(format!("{label}: shapes cannot be transparent"))?;
            let mut surface =
                json!({"from":from, "size":size, "color":pack_color(rgb), "shape":kind});
            if emissive.contains(symbol) {
                surface["emissive"] = json!(true);
            }
            if order != 0 {
                surface["order"] = json!(order);
            }
            let load_idx = compiled_with_order.len();
            compiled_with_order.push((order, load_idx, surface));
        }
        compiled_with_order.sort_by_key(|(order, load_idx, _)| (*order, *load_idx));
        let compiled: Vec<Json> = compiled_with_order.into_iter().map(|(_, _, s)| s).collect();
        let mut model = json!({"blocks":compiled});
        if let Some(value) = section.kv.get("glass").map(json_value) {
            let axes = value
                .as_array()
                .context(format!("{label}: glass needs two dimensions"))?;
            ensure!(axes.len() == 2, "{label}: glass needs two dimensions");
            let size: Vec<f64> = axes
                .iter()
                .map(|axis| {
                    axis.as_f64()
                        .filter(|n| *n > 0.0 && *n <= 64.0)
                        .map(|n| n * unit)
                        .context(format!("{label}: glass dimensions must be in (0, 64]"))
                })
                .collect::<Result<_>>()?;
            model["glass"] = json!(size);
        }
        if let Some(value) = section.kv.get("contact_shadow").map(json_value) {
            let radius = value
                .as_f64()
                .filter(|n| *n > 0.0 && *n <= 4.0)
                .context(format!(
                    "{label}: contact_shadow radius must be in (0, 4] world tiles"
                ))?;
            model["contactShadow"] = json!(radius);
        }
        models.insert(section.path[1..].join("/"), model);
    }

    // 4. Compile Animations (@Animation/<name> or @Animation/<model>/<clip>)
    let mut animations = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Animation") {
            continue;
        }
        let label = section.path.join("/");
        ensure!(section.path.len() >= 2, "Expected @Animation/<name>");
        let anim_name = section.path[1..].join("/");
        ensure!(
            !models.contains_key(&anim_name) && !sprites.contains_key(&anim_name),
            "{label}: animation name conflicts with an existing @Model or @Sprite"
        );
        let fps = section.kv.get("fps").map(json_value).unwrap_or(json!(8.0));
        let fps = fps
            .as_f64()
            .context(format!("{label}: fps must be numeric"))?;
        ensure!(
            fps.is_finite() && fps > 0.0 && fps <= 60.0,
            "{label}: fps must be greater than 0 and at most 60"
        );
        let mode = section
            .kv
            .get("mode")
            .map(json_value)
            .unwrap_or(json!("loop"));
        let mode = mode
            .as_str()
            .context(format!("{label}: mode must be a string"))?;
        ensure!(
            ["loop", "pingpong", "once"].contains(&mode),
            "{label}: mode must be loop, pingpong, or once"
        );
        let interpolate = section
            .kv
            .get("interpolate")
            .map(json_value)
            .unwrap_or(json!(false));
        let interpolate = interpolate
            .as_bool()
            .context(format!("{label}: interpolate must be boolean"))?;

        let kv_frames = section.kv.get("frames");
        let series_frames = section.series.get("frames");
        ensure!(
            !(kv_frames.is_some() && series_frames.is_some()),
            "{label}: specify either frames = [...] or frames: series, not both"
        );
        let raw_frames: Vec<Json> = if let Some(value) = kv_frames {
            let parsed = json_value(value);
            parsed
                .as_array()
                .context(format!("{label}: frames must be a list"))?
                .clone()
        } else if let Some(entries) = series_frames {
            entries.iter().map(json_value).collect()
        } else {
            anyhow::bail!("{label}: missing frames");
        };
        ensure!(
            !raw_frames.is_empty() && raw_frames.len() <= 128,
            "{label}: needs 1-128 frames"
        );

        let mut compiled_frames = Vec::with_capacity(raw_frames.len());
        let mut frame_kind: Option<&str> = None;
        for (index, entry) in raw_frames.iter().enumerate() {
            let mut out = Map::new();
            if let Some(target) = entry.as_str() {
                if models.contains_key(target) {
                    ensure!(
                        frame_kind.is_none_or(|k| k == "model"),
                        "{label}: cannot mix @Model and @Sprite frames in one @Animation"
                    );
                    frame_kind = Some("model");
                    out.insert("model".into(), json!(target));
                } else if sprites.contains_key(target) {
                    ensure!(
                        frame_kind.is_none_or(|k| k == "sprite"),
                        "{label}: cannot mix @Model and @Sprite frames in one @Animation"
                    );
                    frame_kind = Some("sprite");
                    out.insert("sprite".into(), json!(target));
                } else {
                    anyhow::bail!(
                        "{label}: frame {} references unknown @Model or @Sprite {target}",
                        index + 1
                    );
                }
            } else if let Some(obj) = entry.as_object() {
                let allowed = [
                    "model", "sprite", "label", "x", "y", "z", "angle", "pitch", "scale",
                    "dissolve",
                ];
                ensure!(
                    obj.keys().all(|k| allowed.contains(&k.as_str())),
                    "{label}: frame {} has unknown animation keyframe property",
                    index + 1
                );
                let has_model = obj.contains_key("model");
                let has_sprite = obj.contains_key("sprite");
                ensure!(
                    has_model ^ has_sprite,
                    "{label}: frame {} needs exactly one of model or sprite",
                    index + 1
                );
                if has_model {
                    let target = obj["model"].as_str().context(format!(
                        "{label}: frame {} model must be a string",
                        index + 1
                    ))?;
                    ensure!(
                        models.contains_key(target),
                        "{label}: frame {} references unknown @Model {target}",
                        index + 1
                    );
                    ensure!(
                        frame_kind.is_none_or(|k| k == "model"),
                        "{label}: cannot mix @Model and @Sprite frames in one @Animation"
                    );
                    frame_kind = Some("model");
                    out.insert("model".into(), json!(target));
                } else {
                    let target = obj["sprite"].as_str().context(format!(
                        "{label}: frame {} sprite must be a string",
                        index + 1
                    ))?;
                    ensure!(
                        sprites.contains_key(target),
                        "{label}: frame {} references unknown @Sprite {target}",
                        index + 1
                    );
                    ensure!(
                        frame_kind.is_none_or(|k| k == "sprite"),
                        "{label}: cannot mix @Model and @Sprite frames in one @Animation"
                    );
                    frame_kind = Some("sprite");
                    out.insert("sprite".into(), json!(target));
                }
                if let Some(frame_label) = obj.get("label") {
                    ensure!(
                        frame_label.is_string(),
                        "{label}: frame {} label must be a string",
                        index + 1
                    );
                }
                for axis in ["x", "y", "z"] {
                    if let Some(v) = obj.get(axis) {
                        let n = v.as_f64().context(format!(
                            "{label}: frame {} {axis} must be numeric",
                            index + 1
                        ))?;
                        ensure!(
                            n.is_finite() && n.abs() <= 64.0,
                            "{label}: frame {} {axis} must be within [-64, 64]",
                            index + 1
                        );
                        out.insert(axis.into(), json!(n));
                    }
                }
                if let Some(v) = obj.get("angle") {
                    let n = v.as_f64().context(format!(
                        "{label}: frame {} angle must be numeric",
                        index + 1
                    ))?;
                    ensure!(
                        n.is_finite() && n.abs() <= 720.0,
                        "{label}: frame {} angle must be within [-720, 720]",
                        index + 1
                    );
                    out.insert("angle".into(), json!(n));
                }
                if let Some(v) = obj.get("pitch") {
                    let n = v.as_f64().context(format!(
                        "{label}: frame {} pitch must be numeric",
                        index + 1
                    ))?;
                    ensure!(
                        n.is_finite() && n.abs() <= 180.0,
                        "{label}: frame {} pitch must be within [-180, 180]",
                        index + 1
                    );
                    out.insert("pitch".into(), json!(n));
                }
                if let Some(v) = obj.get("scale") {
                    let n = v.as_f64().context(format!(
                        "{label}: frame {} scale must be numeric",
                        index + 1
                    ))?;
                    ensure!(
                        n.is_finite() && n > 0.0 && n <= 16.0,
                        "{label}: frame {} scale must be in (0, 16]",
                        index + 1
                    );
                    out.insert("scale".into(), json!(n));
                }
                if let Some(v) = obj.get("dissolve") {
                    let n = v.as_f64().context(format!(
                        "{label}: frame {} dissolve must be numeric",
                        index + 1
                    ))?;
                    ensure!(
                        n.is_finite() && (0.0..=1.0).contains(&n),
                        "{label}: frame {} dissolve must be in [0, 1]",
                        index + 1
                    );
                    out.insert("dissolve".into(), json!(n));
                }
            } else {
                anyhow::bail!(
                    "{label}: frame {} must be a model/sprite name string or keyframe object",
                    index + 1
                );
            }
            compiled_frames.push(Json::Object(out));
        }

        animations.insert(
            anim_name,
            json!({
                "fps": fps,
                "mode": mode,
                "interpolate": interpolate,
                "frames": compiled_frames,
            }),
        );
    }

    Ok(json!({
        "sprites": sprites,
        "textures": textures,
        "models": models,
        "animations": animations,
    }))
}

pub fn parse_map_full(
    map_section: &crate::rune_ast::Section,
    textures: &serde_json::Map<String, Json>,
) -> Result<Json> {
    let grid_rows = map_section.series.get("grid").context("Map needs grid:")?;
    ensure!(!grid_rows.is_empty(), "Map grid cannot be empty");
    let map_height = grid_rows.len();
    let first_row = json_value(&grid_rows[0]);
    let map_width = first_row
        .as_str()
        .context("Map grid rows must be strings")?
        .len();

    let legend = map_section
        .kv
        .get("legend")
        .map(json_value)
        .context("Map needs legend = { ... }")?;
    let legend = legend.as_object().context("Map legend must be an object")?;

    let mut grid_flat = Vec::with_capacity(map_width * map_height);
    for (row_idx, row) in grid_rows.iter().enumerate() {
        let row_val = json_value(row);
        let row_str = row_val
            .as_str()
            .context(format!("Grid row {} must be string", row_idx + 1))?;
        ensure!(
            row_str.len() == map_width,
            "Grid row {} length mismatch with row 1",
            row_idx + 1
        );
        for ch in row_str.chars() {
            let key = ch.to_string();
            let def = legend.get(&key).unwrap_or(&Json::Null);
            if def.is_null() || def.as_object().is_some_and(|o| o.is_empty()) {
                grid_flat.push(0);
            } else if let Some(wall) = def.get("wall").and_then(Json::as_str) {
                let idx = textures
                    .keys()
                    .position(|k| k == wall)
                    .map(|i| i + 1)
                    .unwrap_or(1);
                grid_flat.push(idx);
            } else {
                grid_flat.push(1);
            }
        }
    }

    let surface = |key: &str, default: u32| -> Result<Json> {
        let Some(value) = map_section.kv.get(key) else {
            return Ok(json!(pack_color(default)));
        };
        let value = json_value(value);
        let name = value
            .as_str()
            .context(format!("Map {key} must be #RRGGBB or a texture name"))?;
        if name.starts_with('#') {
            Ok(json!(pack_color(
                color(name)?.context("Map surfaces must be opaque")?
            )))
        } else {
            textures
                .get(name)
                .cloned()
                .context(format!("Map {key}: unknown texture {name}"))
        }
    };
    let floor = surface("floor", 0x222222)?;
    let ceiling = surface("ceiling", 0x111111)?;
    let ceiling_height = map_section
        .kv
        .get("ceiling_height")
        .map(|value| {
            json_value(value)
                .as_f64()
                .context("Map ceiling_height must be numeric")
        })
        .transpose()?
        .unwrap_or(1.0);
    ensure!(
        ceiling_height.is_finite() && ceiling_height > 0.5 && ceiling_height <= 16.0,
        "Map ceiling_height must be greater than 0.5 and at most 16 tiles"
    );
    let sky = if let Some(value) = map_section.kv.get("sky") {
        ensure!(
            !map_section.kv.contains_key("ceiling"),
            "Map sky and ceiling are mutually exclusive"
        );
        let value = json_value(value);
        let obj = value.as_object().context("Map sky must be an object")?;
        ensure!(
            obj.keys().all(|k| [
                "seed",
                "zenith",
                "horizon",
                "cloud",
                "speed",
                "below",
                "cloud_wave",
                "cloud_glow"
            ]
            .contains(&k.as_str())),
            "Unknown Map sky property"
        );
        let seed = obj
            .get("seed")
            .and_then(Json::as_f64)
            .context("Map sky needs an unsigned integer seed")?;
        ensure!(
            seed.is_finite() && seed.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&seed),
            "Map sky seed must be an unsigned 32-bit integer"
        );
        let seed = seed as u32;
        let sky_color = |key: &str| -> Result<u32> {
            let s = obj
                .get(key)
                .and_then(Json::as_str)
                .context(format!("Map sky needs {key} = #RRGGBB"))?;
            Ok(pack_color(color(s)?.context("Sky colors must be opaque")?))
        };
        let speed = obj
            .get("speed")
            .map(|v| v.as_f64().context("Sky speed must be numeric"))
            .transpose()?
            .unwrap_or(0.25);
        ensure!(
            speed.is_finite() && (0.0..=10.0).contains(&speed),
            "Sky speed must be between 0 and 10"
        );
        let mut sky = json!({"seed":seed,"zenith":sky_color("zenith")?,"horizon":sky_color("horizon")?,"cloud":sky_color("cloud")?,"speed":speed});
        for key in ["cloud_wave", "cloud_glow"] {
            if let Some(value) = obj.get(key) {
                let amount = value
                    .as_f64()
                    .context(format!("Sky {key} must be numeric"))?;
                ensure!(
                    amount.is_finite() && (0.0..=1.0).contains(&amount),
                    "Sky {key} must be between 0 and 1"
                );
                sky[key] = json!(amount);
            }
        }
        if obj.contains_key("below") {
            ensure!(
                !map_section.kv.contains_key("floor"),
                "Map sky below replaces the floor"
            );
            sky["below"] = json!(sky_color("below")?);
        }
        sky
    } else {
        Json::Null
    };

    let spawn = parse_spawn(map_section, &grid_flat, map_width, map_height)?;
    Ok(json!({
        "spawn": spawn,
        "width": map_width,
        "height": map_height,
        "grid": grid_flat,
        "floor": floor,
        "ceiling": ceiling,
        "ceilingHeight": ceiling_height,
        "sky": sky,
    }))
}

fn parse_spawn(
    section: &crate::rune_ast::Section,
    grid: &[usize],
    width: usize,
    height: usize,
) -> Result<Option<Json>> {
    let Some(value) = section.kv.get("spawn") else {
        return Ok(None);
    };
    let value = json_value(value);
    let x = value
        .get("x")
        .and_then(Json::as_f64)
        .context("Map spawn needs numeric x")?;
    let y = value
        .get("y")
        .and_then(Json::as_f64)
        .context("Map spawn needs numeric y")?;
    let angle = value
        .get("angle")
        .map(|v| v.as_f64().context("Map spawn angle must be numeric"))
        .transpose()?
        .unwrap_or(0.0);
    ensure!(
        x.is_finite() && y.is_finite() && angle.is_finite(),
        "Map spawn must be finite"
    );
    ensure!(
        x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64,
        "Map spawn is outside the grid"
    );
    ensure!(
        grid[y.floor() as usize * width + x.floor() as usize] == 0,
        "Map spawn must be on walkable floor"
    );
    Ok(Some(json!({"x":x,"y":y,"angle":angle})))
}

pub fn parse_map_simple(map_section: &crate::rune_ast::Section) -> Result<Json> {
    let grid_rows = map_section.series.get("grid").context("Map needs grid:")?;
    ensure!(!grid_rows.is_empty(), "Map grid cannot be empty");
    let map_height = grid_rows.len();
    let first_row = json_value(&grid_rows[0]);
    let map_width = first_row
        .as_str()
        .context("Map grid rows must be strings")?
        .len();

    let legend = map_section
        .kv
        .get("legend")
        .map(json_value)
        .context("Map needs legend = { ... }")?;
    let legend = legend.as_object().context("Map legend must be an object")?;

    let mut grid_flat = Vec::with_capacity(map_width * map_height);
    for (row_idx, row) in grid_rows.iter().enumerate() {
        let row_val = json_value(row);
        let row_str = row_val
            .as_str()
            .context(format!("Grid row {} must be string", row_idx + 1))?;
        ensure!(
            row_str.len() == map_width,
            "Grid row {} length mismatch with row 1",
            row_idx + 1
        );
        for ch in row_str.chars() {
            let key = ch.to_string();
            let def = legend.get(&key).unwrap_or(&Json::Null);
            if def.is_null() || def.as_object().is_some_and(|o| o.is_empty()) {
                grid_flat.push(0);
            } else {
                grid_flat.push(1);
            }
        }
    }

    let spawn = parse_spawn(map_section, &grid_flat, map_width, map_height)?;
    Ok(json!({
        "spawn": spawn,
        "width": map_width,
        "height": map_height,
        "grid": grid_flat,
    }))
}

pub fn parse_side_map(section: &crate::rune_ast::Section) -> Result<Json> {
    let grid_rows = section.series.get("grid").context("SideMap needs grid:")?;
    ensure!(!grid_rows.is_empty(), "SideMap grid cannot be empty");
    let map_height = grid_rows.len();
    let first_row = json_value(&grid_rows[0]);
    let map_width = first_row
        .as_str()
        .context("SideMap grid rows must be strings")?
        .len();
    ensure!(
        map_width > 0 && map_width <= 4096 && map_height <= 256,
        "SideMap grid dimensions out of range"
    );

    let legend = section
        .kv
        .get("legend")
        .map(json_value)
        .context("SideMap needs legend = { ... }")?;
    ensure!(legend.is_object(), "SideMap legend must be an object");

    let mut rows = Vec::with_capacity(map_height);
    for (idx, row) in grid_rows.iter().enumerate() {
        let row_val = json_value(row);
        let row_str = row_val
            .as_str()
            .context(format!("SideMap row {} must be a string", idx + 1))?;
        ensure!(
            row_str.len() == map_width,
            "SideMap row {} length mismatch (expected {}, got {})",
            idx + 1,
            map_width,
            row_str.len()
        );
        rows.push(Json::String(row_str.to_string()));
    }

    let mut out = json!({
        "width": map_width,
        "height": map_height,
        "legend": legend,
        "rows": rows,
    });
    if let Some(materials) = section.kv.get("materials") {
        let mats = json_value(materials);
        ensure!(
            mats.as_array()
                .is_some_and(|a| !a.is_empty() && a.iter().all(Json::is_string)),
            "SideMap materials must be a non-empty array of texture names"
        );
        out["materials"] = mats;
    }
    if let Some(plane_y) = section.kv.get("plane_y") {
        let v = json_value(plane_y)
            .as_f64()
            .context("SideMap plane_y must be numeric")?;
        ensure!(
            v.is_finite() && v >= 0.0 && v <= 256.0,
            "SideMap plane_y out of range"
        );
        out["planeY"] = json!(v);
    }
    if let Some(depth_y) = section.kv.get("depth_y") {
        let v = json_value(depth_y)
            .as_f64()
            .context("SideMap depth_y must be numeric")?;
        ensure!(
            v.is_finite() && v.fract() == 0.0 && v >= 1.0 && v <= 256.0,
            "SideMap depth_y must be an integer 1..=256"
        );
        out["depthY"] = json!(v as i64);
    }
    Ok(out)
}

#[allow(dead_code)]
pub struct Game3D {
    pub title: String,
    pub width: usize,
    pub height: usize,
    pub script: String,
    pub config: Json,
}

const BROWSER_RUNTIME: crate::apps::rune_web::shared_runtime::RuntimeBundle =
    crate::apps::rune_web::shared_runtime::RuntimeBundle::new(
        "rune-pixel-3d",
        include_str!("../../../runtime/rune-web/dist/rune-pixel-3d.js"),
    );

pub fn compile(doc: &RuneDocument) -> Result<Game3D> {
    compile_with_runtime(doc, BROWSER_RUNTIME.source)
}

pub(crate) fn compile_with_runtime(doc: &RuneDocument, runtime_source: &str) -> Result<Game3D> {
    compile_game(doc, runtime_source, false)
}

fn compile_game(doc: &RuneDocument, runtime_source: &str, separate_assets: bool) -> Result<Game3D> {
    use crate::apps::rune_web::{jscodegen::JsCodegen, parser::parse_rune_web_frontend};

    let app = doc.get_section("App").context("Pixel-3D game needs @App")?;
    let scene_name = text(app, "scene").context("Pixel-3D @App needs scene = <name>")?;
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", scene_name])
        .context(format!("Unknown @Scene/{scene_name}"))?;

    let logic_name = text(scene, "logic").context("Scene needs logic = <name>")?;
    let map_name = text(scene, "map").context("Scene needs map = <name>")?;

    let map_section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Map", map_name])
        .context(format!("Unknown @Map/{map_name}"))?;

    let resolution = integers(app.kv.get("resolution"), 2, "App resolution")?;
    let tick_rate = app.kv.get("tick_rate").map(json_value).unwrap_or(json!(30));

    let frontend =
        parse_rune_web_frontend(doc, scene_name).map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let logic = frontend
        .logic_definitions
        .get(logic_name)
        .context("Unknown scene @Logic")?
        .clone();

    for action in ["start", "tick"] {
        ensure!(
            logic.actions.contains_key(action),
            "Pixel-3D logic needs action {action}"
        );
    }

    let assets_json = compile_assets(doc)?;
    let textures_map = assets_json["textures"]
        .as_object()
        .context("Missing compiled textures")?;

    let mut maps = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Map") && section.path.len() >= 2 {
            let map_id = section.path[1..].join("/");
            let parsed = parse_map_full(section, textures_map)
                .with_context(|| format!("Invalid @Map/{map_id}"))?;
            maps.insert(map_id, parsed);
        }
    }

    let mut side_maps = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("SideMap") && section.path.len() >= 2 {
            let map_id = section.path[1..].join("/");
            let parsed =
                parse_side_map(section).with_context(|| format!("Invalid @SideMap/{map_id}"))?;
            side_maps.insert(map_id, parsed);
        }
    }

    let scene_map = maps
        .get(map_name)
        .cloned()
        .unwrap_or_else(|| parse_map_full(map_section, textures_map).unwrap());

    let mut config = json!({
        "width": resolution[0],
        "height": resolution[1],
        "tickRate": tick_rate,
        "textures": assets_json["textures"],
        "sprites": assets_json["sprites"],
        "models": assets_json["models"],
        "animations": assets_json["animations"],
        "map": scene_map,
        "maps": maps,
        "sideMaps": side_maps,
        "camera": text(scene, "camera").unwrap_or("player"),
        "things": scene.kv.get("things").map(json_value).unwrap_or(json!([])),
        "weapon": scene.kv.get("weapon").map(json_value).unwrap_or(Json::Null),
        "keys": scene.kv.get("keys").map(json_value).unwrap_or(json!({
            "KeyW": "forward",
            "KeyS": "back",
            "KeyA": "strafe_left",
            "KeyD": "strafe_right",
            "ArrowLeft": "turn_left",
            "ArrowRight": "turn_right",
            "Space": "fire",
            "KeyE": "use"
        })),
        "mouseLook": scene.kv.get("mouse_look").map(json_value).unwrap_or(json!(true)),
    });
    if let Some(field) = text(scene, "ui") {
        ensure!(
            logic.state.contains_key(field),
            "Scene ui references unknown state {field}"
        );
        config["ui"] = json!(field);
    }
    if let Some(value) = scene.kv.get("world") {
        let field = value
            .as_str()
            .context("Scene world must name a voxel state field")?;
        ensure!(
            logic.state.contains_key(field),
            "Scene world references unknown state {field}"
        );
        config["world"] = json!(field);
    }
    if let Some(value) = scene.kv.get("lights") {
        let field = value
            .as_str()
            .context("Scene lights must name a state field")?;
        ensure!(
            config.get("world").is_some(),
            "Scene lights requires a voxel world"
        );
        ensure!(
            logic.state.contains_key(field),
            "Scene lights references unknown state {field}"
        );
        config["lights"] = json!(field);
    }
    if let Some(value) = scene.kv.get("render_radius") {
        let value = json_value(value);
        let radius = value
            .as_f64()
            .context("Scene render_radius must be a number")?;
        ensure!(
            radius.is_finite() && radius > 0.0 && radius <= 4096.0,
            "Scene render_radius must be in (0, 4096]"
        );
        config["renderRadius"] = json!(radius);
    }
    if let Some(value) = scene.kv.get("outline") {
        let value = json_value(value);
        ensure!(value.is_boolean(), "Scene outline must be boolean");
        config["outline"] = value;
    }
    if let Some(value) = scene.kv.get("outline_color") {
        let value = json_value(value);
        let hex = value
            .as_str()
            .context("Scene outline_color must be #RRGGBB")?;
        let rgb = color(hex)?.context("Scene outline_color must be opaque")?;
        config["outlineColor"] = json!(rgb);
    }
    if let Some(value) = scene.kv.get("pause_ui") {
        let value = json_value(value);
        let field = value
            .as_str()
            .context("Scene pause_ui must name a state field")?;
        ensure!(
            logic.state.contains_key(field),
            "Scene pause_ui references unknown state {field}"
        );
        config["pauseUi"] = json!(field);
    }
    if let Some(value) = scene.kv.get("restart_action") {
        let value = json_value(value);
        let action = value
            .as_str()
            .context("Scene restart_action must name an action")?;
        ensure!(
            logic.actions.contains_key(action),
            "Scene restart_action references unknown action {action}"
        );
        config["restartAction"] = json!(action);
    }
    if let Some(value) = scene.kv.get("click_to_start") {
        let value = json_value(value);
        ensure!(value.is_boolean(), "Scene click_to_start must be boolean");
        config["clickToStart"] = value;
    }
    if let Some(value) = scene.kv.get("persistence") {
        let save = json_value(value);
        let key = save["key"]
            .as_str()
            .context("Scene persistence needs key")?;
        let state = save["state"]
            .as_str()
            .context("Scene persistence needs state")?;
        ensure!(
            !key.is_empty()
                && key.len() <= 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "Persistence key must contain 1-64 letters, digits, hyphens or underscores"
        );
        ensure!(
            logic.state.contains_key(state),
            "Scene persistence references unknown state {state}"
        );
        crate::apps::pixel::validate_save_schedule(&save, &logic)?;
        config["persistence"] = save;
    }
    if let Some(profile) = tv::compile(doc, scene, &logic)? {
        config["tv"] = profile;
    }
    if let Some(value) = scene.kv.get("presentation") {
        let presentation = json_value(value);
        for key in ["title", "subtitle", "objective", "victory", "defeat"] {
            ensure!(
                presentation[key].is_string(),
                "Scene presentation needs {key}"
            );
        }
        ensure!(
            presentation["instructions"]
                .as_array()
                .is_some_and(|lines| lines.len() <= 5 && lines.iter().all(Json::is_string)),
            "Scene presentation instructions needs up to five strings"
        );
        config["presentation"] = presentation;
    }

    if let Some(profile) = crate::apps::game_controls::compile(doc, scene)? {
        crate::apps::game_controls::validate_actions(&profile, |name| {
            logic.actions.contains_key(name)
        })?;
        config["keys"] = json!(profile["keys"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(code, binding)| {
                binding
                    .as_str()
                    .or_else(|| binding["input"].as_str())
                    .map(|name| (code.clone(), json!(name)))
            })
            .collect::<Map<String, Json>>());
        config["commands"] = json!(profile["commands"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, action)| action.as_str().is_some_and(|s| !s.starts_with("host.")))
            .map(|(key, action)| (key.clone(), action.clone()))
            .collect::<Map<String, Json>>());
        config["controls"] = profile;
    }
    scenes::compile(doc, scene, &mut config)?;
    if let Some(field) = config["titleScene"]["lights"].as_str() {
        ensure!(
            logic.state.contains_key(field),
            "Title Scene lights references unknown state {field}"
        );
    }

    let (runtime, boot) = if separate_assets {
        (String::new(), "__RunePixel3DRuntime[document.currentScript.hasAttribute('data-session') ? 'bootSession' : 'boot']({")
    } else {
        (
            format!("{runtime_source}\n{}", configure_script(&config)),
            "__RunePixel3DRuntime.boot({",
        )
    };

    let script = JsCodegen::new(
        crate::apps::rune_web::ast::ViewNode::Comment("pixel-3d".into()),
        logic,
        "{}".into(),
        None,
        HashMap::new(),
        None,
        None,
        None,
        frontend.sounds,
        frontend.music,
    )
    .generate_with_runtime(&runtime)
    .replacen("__RuneWeb.boot({", boot, 1);

    Ok(Game3D {
        title: text(app, "name").unwrap_or("Rune Pixel 3D").into(),
        width: resolution[0] as usize,
        height: resolution[1] as usize,
        script,
        config,
    })
}

fn configure_script(config: &Json) -> String {
    format!(
        "__RunePixel3DRuntime.configure({});",
        config.to_string().replace('<', "\\u003c")
    )
}

/// Publish the immutable scene data and the executable game separately so
/// standalone pages and sandboxed sessions can share the exact same files.
#[cfg(not(target_arch = "wasm32"))]
pub async fn export_bundled_html(
    doc: &RuneDocument,
    directory: &std::path::Path,
    prefix: &str,
) -> Result<String> {
    use crate::apps::rune_web::{html_escape, shared_runtime::publish_resource};
    let game = compile_game(doc, "", true)?;
    let engine = html_escape(&BROWSER_RUNTIME.publish(directory, prefix)?);
    let assets = html_escape(&publish_resource(
        directory,
        prefix,
        "pixel3d-assets",
        &configure_script(&game.config),
    )?);
    let logic = html_escape(&publish_resource(
        directory,
        prefix,
        "pixel3d-game",
        &game.script,
    )?);
    let script = format!(
        r#"<script src="{engine}"></script>
<script src="{assets}"></script>
<script data-pixel3d-game src="{logic}"></script>"#
    );
    render_game_html(doc, Some((directory, prefix)), game, script).await
}

pub async fn html(doc: &RuneDocument) -> Result<String> {
    export_html(doc, None).await
}

pub async fn export_html(
    doc: &RuneDocument,
    runtime: Option<(&std::path::Path, &str)>,
) -> Result<String> {
    let game = if runtime.is_some() {
        compile_with_runtime(doc, "")?
    } else {
        compile(doc)?
    };
    let script = BROWSER_RUNTIME.game_script_tag(runtime, &game.script)?;
    render_game_html(doc, runtime, game, script).await
}

async fn render_game_html(
    doc: &RuneDocument,
    runtime: Option<(&std::path::Path, &str)>,
    game: Game3D,
    script: String,
) -> Result<String> {
    if let Some(shell) = doc.get_section("App").and_then(|s| text(s, "shell")) {
        let frontend = crate::apps::rune_web::parser::parse_rune_web_frontend(doc, shell)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let page = frontend
            .page_views
            .get(shell)
            .context(format!("Unknown shell @Page/{shell}"))?;
        fn count_canvases(node: &Json) -> usize {
            match node {
                Json::Object(map) => {
                    let own = map.get("Element").is_some_and(|el| {
                        el["tag"] == "canvas" && el["attrs"].get("data-rune-pixel-3d").is_some()
                    }) as usize;
                    own + map.values().map(count_canvases).sum::<usize>()
                }
                Json::Array(nodes) => nodes.iter().map(count_canvases).sum(),
                _ => 0,
            }
        }
        ensure!(
            count_canvases(&serde_json::to_value(&page.view_tree)?) == 1,
            "Pixel-3D shell must contain one canvas data-rune-pixel-3d=true"
        );
        let mut shell_doc = doc.clone();
        shell_doc
            .sections
            .retain(|s| s.path.first().map(String::as_str) != Some("Frontend"));
        shell_doc.sections.push(crate::rune_ast::Section {
            path: vec!["Frontend".into()],
            kv: HashMap::from([
                ("type".into(), Value::String("rune-web".into())),
                ("page".into(), Value::String(shell.into())),
                ("path".into(), Value::String("/".into())),
            ]),
            series: HashMap::new(),
            records: vec![],
            mapper_config: None,
            source_file: None,
        });
        let html =
            crate::apps::rune_web::export_static_html(&shell_doc, "/", runtime, None).await?;
        return Ok(html.replace("</body>", &format!("{script}</body>")));
    }

    let title = game
        .title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let shell = include_str!("shell.html").replace("__TITLE__", &title);
    Ok(shell.replace("<script>/*__GAME__*/</script>", &script))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn router(doc: &RuneDocument) -> axum::Router {
    use axum::{response::Html, routing::get};
    match html(doc).await {
        Ok(html) => axum::Router::new().route("/", get(move || async move { Html(html.clone()) })),
        Err(error) => {
            let error = error.to_string();
            axum::Router::new().fallback(move || {
                let error = error.clone();
                async move { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, error) }
            })
        }
    }
}
