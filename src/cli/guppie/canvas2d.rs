use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    apps::guppie::native_logic::{CompiledLogic, Type},
    rune_ast::Section,
    rune_parser::load_rune_document_from_path,
};

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Number {
    Literal(f64),
    State(String),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    #[serde(rename = "type")]
    kind: String,
    x: Number,
    y: Number,
    z: Option<Number>,
    #[serde(default)]
    z_offset: f64,
    width: Option<Number>,
    height: Option<Number>,
    radius: Option<Number>,
    x2: Option<Number>,
    y2: Option<Number>,
    text: Option<String>,
    #[serde(default = "font_size")]
    font_size: f64,
    color: String,
    #[serde(default)]
    stroke: bool,
    #[serde(default = "one")]
    line_width: f64,
    #[serde(default)]
    glow: f64,
    #[serde(default)]
    rotation: f64,
    #[serde(default = "one")]
    height_scale: f64,
    for_each: Option<String>,
    when: Option<String>,
    equals: Option<f64>,
    not_equals: Option<f64>,
}

fn one() -> f64 {
    1.0
}
fn font_size() -> f64 {
    16.0
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Terrain {
    base_height: f64,
    waves: Vec<[f64; 4]>,
    #[serde(default = "default_terrain_step")]
    step: f64,
    #[serde(default = "default_low_color")]
    low_color: String,
    #[serde(default = "default_mid_color")]
    mid_color: String,
    #[serde(default = "default_high_color")]
    high_color: String,
    #[serde(default = "default_grid_color")]
    grid_color: String,
}

fn default_terrain_step() -> f64 {
    4.5
}
fn default_low_color() -> String {
    "#285a25".into()
}
fn default_mid_color() -> String {
    "#468535".into()
}
fn default_high_color() -> String {
    "#86a642".into()
}
fn default_grid_color() -> String {
    "#8ff27844".into()
}

#[derive(Serialize)]
pub(super) struct Canvas {
    width: f64,
    height: f64,
    origin_x: f64,
    origin_y: f64,
    camera: Option<String>,
    fov: f64,
    terrain: Option<Terrain>,
    shapes: Vec<Shape>,
}

fn check_path(path: &str, collection: Option<&str>, logic: &CompiledLogic) -> Result<()> {
    let ty = if let Some(field) = path.strip_prefix("item.") {
        let root = collection.context("item path requires for_each")?;
        logic
            .generic_collections
            .get(root)
            .and_then(|schema| schema.get(field))
            .or_else(|| logic.state.get(&format!("{root}[0].{field}")))
    } else {
        logic.state.get(path)
    };
    ensure!(
        ty == Some(&Type::Number),
        "Canvas 2D requires a numeric state path: {path}"
    );
    Ok(())
}

pub(super) fn compile(
    render: &Section,
    source: &Path,
    logic: &CompiledLogic,
    game_size: [u32; 2],
) -> Result<Canvas> {
    let declaring = render
        .source_file
        .as_deref()
        .map(Path::new)
        .unwrap_or(source);
    let path = declaring
        .parent()
        .unwrap_or(Path::new("."))
        .join(super::text(render, "web_fallback")?);
    let doc = load_rune_document_from_path(&path)
        .with_context(|| format!("loading Canvas 2D fallback {}", path.display()))?;
    ensure!(
        doc.sections.len() == 1 && doc.sections[0].path == ["Canvas2D"],
        "Canvas 2D fallback requires exactly one @Canvas2D section"
    );
    let section = &doc.sections[0];
    super::fields(
        section,
        &["size", "origin", "camera", "fov", "terrain"],
        &["draw"],
    )?;
    let [width, height] = super::pair(section, "size")?;
    let camera = if section.kv.contains_key("camera") {
        Some(super::text(section, "camera")?.to_string())
    } else {
        None
    };
    let terrain = if let Some(val) = section.kv.get("terrain") {
        let raw = match val {
            crate::rune_ast::Value::String(s) => s.clone(),
            other => serde_json::to_string(other)?,
        };
        let t: Terrain = serde_json::from_str(&raw)
            .with_context(|| format!("invalid Canvas 2D terrain: {raw}"))?;
        ensure!(
            t.base_height.is_finite() && t.step.is_finite() && t.step >= 1.0 && t.step <= 20.0,
            "Canvas 2D terrain requires finite base_height and step in [1, 20]"
        );
        ensure!(
            t.waves.len() <= 8
                && t.waves
                    .iter()
                    .all(|w| w.iter().all(|n| n.is_finite())),
            "Canvas 2D terrain waves must be at most 8 finite 4-tuples"
        );
        Some(t)
    } else {
        None
    };
    let fov = if let Some(val) = section.kv.get("fov") {
        let crate::rune_ast::Value::Number(n) = val else {
            anyhow::bail!("Canvas 2D fov must be a number");
        };
        ensure!(n.is_finite() && *n >= 20.0 && *n <= 120.0, "Canvas 2D fov must be in [20, 120]");
        *n
    } else {
        68.0
    };
    let [origin_x, origin_y] = if let Some(val) = section.kv.get("origin") {
        let list = match val {
            crate::rune_ast::Value::List(list) => list.clone(),
            crate::rune_ast::Value::String(raw) => serde_json::from_str::<serde_json::Value>(raw)
                .context("invalid origin array")?
                .as_array()
                .context("origin must be an array")?
                .iter()
                .map(crate::rune_ast::json_to_ast_value)
                .collect(),
            _ => anyhow::bail!("origin must be an array"),
        };
        ensure!(list.len() == 2, "origin requires two numbers");
        let mut out = [0.0; 2];
        for (slot, item) in out.iter_mut().zip(&list) {
            let crate::rune_ast::Value::Number(n) = item else {
                anyhow::bail!("origin requires numbers");
            };
            ensure!(n.is_finite(), "origin coordinates must be finite");
            *slot = *n;
        }
        out
    } else {
        [0.0, 0.0]
    };
    ensure!(
        (width / height - f64::from(game_size[0]) / f64::from(game_size[1])).abs() < 1e-6,
        "Canvas 2D and game must have the same aspect ratio"
    );
    let rows = section
        .series
        .get("draw")
        .context("Canvas 2D requires draw")?;
    ensure!(
        !rows.is_empty() && rows.len() <= 512,
        "Canvas 2D requires 1..=512 shapes"
    );
    let mut shapes = Vec::new();
    for row in rows {
        let raw = row.as_str().context("Canvas 2D draw entry must be JSON")?;
        let shape: Shape =
            serde_json::from_str(raw).with_context(|| format!("invalid Canvas 2D shape: {raw}"))?;
        let required = match shape.kind.as_str() {
            "rect" => {
                shape.width.is_some()
                    && shape.height.is_some()
                    && shape.radius.is_none()
                    && shape.x2.is_none()
                    && shape.y2.is_none()
            }
            "circle" | "diamond" | "triangle" => {
                shape.radius.is_some()
                    && shape.width.is_none()
                    && shape.height.is_none()
                    && shape.x2.is_none()
                    && shape.y2.is_none()
            }
            "line" => {
                shape.x2.is_some()
                    && shape.y2.is_some()
                    && shape.radius.is_none()
                    && shape.width.is_none()
                    && shape.height.is_none()
            }
            "text" => {
                shape.text.as_ref().is_some_and(|s| {
                    !s.is_empty() && s.len() <= 128 && s.bytes().all(|c| (32..=126).contains(&c))
                }) && shape.width.is_none()
                    && shape.height.is_none()
                    && shape.radius.is_none()
                    && shape.x2.is_none()
                    && shape.y2.is_none()
            }
            "fps" => {
                shape.text.is_none()
                    && shape.width.is_none()
                    && shape.height.is_none()
                    && shape.radius.is_none()
                    && shape.x2.is_none()
                    && shape.y2.is_none()
            }
            _ => false,
        };
        ensure!(required, "invalid Canvas 2D {} geometry", shape.kind);
        ensure!(
            shape.kind == "text" || shape.text.is_none(),
            "Canvas 2D text is only valid for text shapes"
        );
        ensure!(
            shape.color.starts_with('#')
                && matches!(shape.color.len(), 7 | 9)
                && shape.color[1..].bytes().all(|c| c.is_ascii_hexdigit()),
            "Canvas 2D color must be #RRGGBB or #RRGGBBAA"
        );
        ensure!(
            shape.line_width.is_finite()
                && shape.line_width > 0.0
                && shape.line_width <= 128.0
                && shape.glow.is_finite()
                && (0.0..=128.0).contains(&shape.glow)
                && shape.rotation.is_finite()
                && shape.height_scale.is_finite()
                && shape.height_scale > 0.0
                && shape.font_size.is_finite()
                && shape.font_size > 0.0
                && shape.font_size <= 256.0,
            "invalid Canvas 2D stroke, glow, rotation, or height scale"
        );
        if let Some(root) = shape.for_each.as_deref() {
            ensure!(
                logic.dynamic_collections.contains(root)
                    || logic.structured.get(root).is_some_and(|v| v.is_array()),
                "unknown Canvas 2D collection {root}"
            );
        }
        for value in [
            Some(&shape.x),
            Some(&shape.y),
            shape.z.as_ref(),
            shape.width.as_ref(),
            shape.height.as_ref(),
            shape.radius.as_ref(),
            shape.x2.as_ref(),
            shape.y2.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            match value {
                Number::Literal(n) => ensure!(n.is_finite(), "Canvas 2D numbers must be finite"),
                Number::State(path) => check_path(path, shape.for_each.as_deref(), logic)?,
            }
        }
        for value in [
            shape.width.as_ref(),
            shape.height.as_ref(),
            shape.radius.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Number::Literal(n) = value {
                ensure!(*n >= 0.0, "Canvas 2D dimensions cannot be negative");
            }
        }
        if let Some(path) = &shape.when {
            check_path(path, shape.for_each.as_deref(), logic)?;
        } else {
            ensure!(
                shape.equals.is_none() && shape.not_equals.is_none(),
                "Canvas 2D comparisons require when"
            );
        }
        ensure!(
            shape.equals.is_none() || shape.not_equals.is_none(),
            "Canvas 2D cannot combine equals and not_equals"
        );
        if let Some(n) = shape.equals {
            ensure!(n.is_finite(), "Canvas 2D equals must be finite");
        }
        if let Some(n) = shape.not_equals {
            ensure!(n.is_finite(), "Canvas 2D not_equals must be finite");
        }
        shapes.push(shape);
    }
    Ok(Canvas {
        width,
        height,
        origin_x,
        origin_y,
        camera,
        fov,
        terrain,
        shapes,
    })
}
