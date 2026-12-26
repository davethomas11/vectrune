//! Validate the model subset and compile it through Pixel 3D's asset compiler.

use super::game_models::{compile_game_model, GameModelMesh};
use crate::{
    apps::pixel3d::{self, model::BlockModel, raster::Sky},
    rune_ast::RuneDocument,
};
use anyhow::{ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

pub struct CompiledModels {
    pub models: BTreeMap<String, BlockModel>,
    pub meshes: BTreeMap<String, Vec<MeshTriangle>>,
    pub game_models: BTreeMap<String, GameModelMesh>,
    pub contact_shadows: BTreeMap<String, f64>,
    pub glass: BTreeMap<String, [f64; 2]>,
    pub skies: BTreeMap<String, Option<Sky>>,
}

#[derive(Clone)]
pub struct MeshTriangle {
    pub vertices: [[f64; 3]; 3],
    pub color: [u8; 3],
    pub emissive: bool,
}

fn mesh_json(value: &crate::rune_ast::Value) -> serde_json::Value {
    match value {
        crate::rune_ast::Value::String(text) => {
            serde_json::from_str(text).unwrap_or_else(|_| value.to_json())
        }
        _ => value.to_json(),
    }
}

fn compile_mesh(section: &crate::rune_ast::Section) -> Result<Vec<MeshTriangle>> {
    let label = section.path.join("/");
    ensure!(
        section.path.len() >= 2
            && section.kv.is_empty()
            && section
                .series
                .keys()
                .all(|key| key == "vertices" || key == "triangles")
            && section.records.is_empty()
            && section.mapper_config.is_none(),
        "unsupported property in @{label}"
    );
    let vertices = section
        .series
        .get("vertices")
        .context("mesh needs vertices:")?;
    let triangles = section
        .series
        .get("triangles")
        .context("mesh needs triangles:")?;
    ensure!(
        (3..=1024).contains(&vertices.len()),
        "@{label} needs 3..=1024 vertices"
    );
    ensure!(
        (1..=256).contains(&triangles.len()),
        "@{label} needs 1..=256 triangles"
    );
    let vertices = vertices
        .iter()
        .map(|value| {
            let value = mesh_json(value);
            let values = value
                .as_array()
                .filter(|v| v.len() == 3)
                .with_context(|| format!("@{label} vertex needs three numbers"))?;
            let mut point = [0.0; 3];
            for (index, value) in values.iter().enumerate() {
                let number = value
                    .as_f64()
                    .filter(|n| n.is_finite() && n.abs() <= 32.0)
                    .with_context(|| {
                        format!(
                            "@{label} vertex coordinates must be finite and within 32 world units"
                        )
                    })?;
                point[index] = (number as f32) as f64;
            }
            Ok(point)
        })
        .collect::<Result<Vec<_>>>()?;
    triangles
        .iter()
        .map(|value| {
            let value = mesh_json(value);
            let fields = value
                .as_object()
                .context("mesh triangle must be an object")?;
            ensure!(
                fields
                    .keys()
                    .all(|k| ["vertices", "color", "emissive"].contains(&k.as_str())),
                "@{label} triangle has unknown property"
            );
            let indices = fields
                .get("vertices")
                .and_then(|v| v.as_array())
                .filter(|v| v.len() == 3)
                .context("mesh triangle needs three vertex indices")?;
            let mut points = [[0.0; 3]; 3];
            for (slot, index) in indices.iter().enumerate() {
                let index = index
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&n| n < vertices.len())
                    .context("mesh triangle index out of range")?;
                points[slot] = vertices[index];
            }
            let a = std::array::from_fn::<_, 3, _>(|i| points[1][i] as f32 - points[0][i] as f32);
            let b = std::array::from_fn::<_, 3, _>(|i| points[2][i] as f32 - points[0][i] as f32);
            let cross = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            ensure!(
                cross.iter().map(|n| (*n as f64).powi(2)).sum::<f64>() > 1e-16,
                "@{label} has a degenerate triangle"
            );
            let color = fields
                .get("color")
                .and_then(|v| v.as_str())
                .filter(|s| {
                    s.len() == 7
                        && s.starts_with('#')
                        && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
                })
                .context("mesh triangle color must be #rrggbb")?;
            let rgb = u32::from_str_radix(&color[1..], 16)?;
            let emissive = match fields.get("emissive") {
                None => false,
                Some(serde_json::Value::Bool(value)) => *value,
                _ => anyhow::bail!("mesh triangle emissive must be boolean"),
            };
            Ok(MeshTriangle {
                vertices: points,
                color: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
                emissive,
            })
        })
        .collect()
}

/// Compile Pixel 3D model geometry and supported rendering metadata.
/// Features not represented by this subset fail rather than being dropped.
pub fn compile(doc: &RuneDocument) -> Result<CompiledModels> {
    let mut names = BTreeSet::new();
    for declaration in &doc.declarations {
        if matches!(
            declaration.path.first().map(String::as_str),
            Some("Model" | "Mesh" | "GameModel" | "Palette" | "Sprite" | "Map")
        ) {
            ensure!(
                names.insert(declaration.path.clone()),
                "duplicate asset @{}",
                declaration.path.join("/")
            );
        }
    }
    let mut sections = Vec::new();
    let mut mesh_assets = BTreeMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|s| s.path.first().is_some_and(|s| s == "Mesh"))
    {
        mesh_assets.insert(section.path[1..].join("/"), compile_mesh(section)?);
    }
    let mut game_models = BTreeMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|s| s.path.first().is_some_and(|s| s == "GameModel"))
    {
        let name = section.path[1..].join("/");
        game_models.insert(name, compile_game_model(section)?);
    }
    let mut model_meshes = BTreeMap::new();
    let mut mesh_only = BTreeMap::new();
    for section in &doc.sections {
        let Some(kind) = section.path.first().map(String::as_str) else {
            continue;
        };
        if !matches!(kind, "Palette" | "Model" | "Sprite") {
            continue;
        }
        let label = section.path.join("/");
        let (values, blocks): (&[&str], &[&str]) = match kind {
            "Palette" => (&["colors"], &[]),
            "Sprite" => (&["palette", "size", "origin"], &["pixels"]),
            _ => (
                &[
                    "palette",
                    "unit",
                    "contact_shadow",
                    "emissive",
                    "glass",
                    "mesh",
                ],
                &["blocks", "shapes"],
            ),
        };
        ensure!(
            section.kv.keys().all(|key| values.contains(&key.as_str()))
                && section
                    .series
                    .keys()
                    .all(|key| blocks.contains(&key.as_str()))
                && section.records.is_empty()
                && section.mapper_config.is_none(),
            "unsupported property in @{label}"
        );
        let mut asset = section.clone();
        if kind == "Model" {
            if let Some(value) = asset.kv.remove("mesh") {
                let mesh = value.as_str().context("model mesh must be a mesh name")?;
                let triangles = mesh_assets
                    .get(mesh)
                    .with_context(|| format!("@{label}: unknown mesh {mesh}"))?;
                model_meshes.insert(section.path[1..].join("/"), triangles.clone());
                if asset.series.is_empty() {
                    ensure!(
                        section.path.len() >= 2
                            && asset.kv.keys().all(|key| key == "contact_shadow"),
                        "@{label}: mesh-only models support only mesh and contact_shadow"
                    );
                    let shadow = asset
                        .kv
                        .get("contact_shadow")
                        .map(|value| match value {
                            crate::rune_ast::Value::Number(n)
                                if n.is_finite() && *n > 0.0 && *n <= 4.0 =>
                            {
                                Ok(*n)
                            }
                            _ => anyhow::bail!(
                                "@{label}: contact_shadow radius must be in (0, 4] world tiles"
                            ),
                        })
                        .transpose()?;
                    mesh_only.insert(section.path[1..].join("/"), shadow);
                    continue;
                }
            }
        }
        sections.push(asset);
    }
    let maps = doc
        .sections
        .iter()
        .filter(|section| section.path.first().is_some_and(|kind| kind == "Map"))
        .collect::<Vec<_>>();
    if !maps.is_empty() {
        sections.extend(
            doc.sections
                .iter()
                .filter(|section| section.path.first().is_some_and(|kind| kind == "Texture"))
                .cloned(),
        );
    }
    let assets = pixel3d::compile_assets(&RuneDocument::new(sections))?;
    let textures = assets["textures"]
        .as_object()
        .context("missing compiled textures")?;
    let mut skies = BTreeMap::new();
    for section in maps {
        let label = section.path.join("/");
        ensure!(section.path.len() >= 2, "expected @Map/<name>");
        ensure!(
            section.kv.keys().all(|key| [
                "floor",
                "ceiling",
                "ceiling_height",
                "sky",
                "legend",
                "spawn"
            ]
            .contains(&key.as_str()))
                && section.series.keys().all(|key| key == "grid")
                && section.records.is_empty()
                && section.mapper_config.is_none(),
            "unsupported property in @{label}"
        );
        if let Some(rows) = section.series.get("grid") {
            ensure!(
                rows.iter().all(|row| row
                    .as_str()
                    .is_some_and(|row| !row.is_empty() && row.is_ascii())),
                "@{label} grid rows must be nonempty ASCII strings"
            );
        }
        let map = pixel3d::parse_map_full(section, textures)
            .with_context(|| format!("invalid @{label}"))?;
        let sky = serde_json::from_value(map["sky"].clone())
            .with_context(|| format!("invalid sky in @{label}"))?;
        skies.insert(section.path[1..].join("/"), sky);
    }
    let models = assets["models"]
        .as_object()
        .context("missing compiled models")?;
    let mut compiled_models = BTreeMap::new();
    let mut contact_shadows = BTreeMap::new();
    let mut glass = BTreeMap::new();
    for (name, value) in models {
        if let Some(radius) = value
            .get("contactShadow")
            .and_then(serde_json::Value::as_f64)
        {
            contact_shadows.insert(name.clone(), radius);
        }
        if let Some(size) = value.get("glass") {
            let size: [f64; 2] = serde_json::from_value(size.clone())
                .with_context(|| format!("invalid compiled glass dimensions for {name}"))?;
            ensure!(
                size.iter()
                    .all(|n| (*n as f32).is_finite() && *n as f32 > 0.0),
                "glass dimensions for {name} cannot be represented on the GPU"
            );
            glass.insert(name.clone(), size);
        }
        let model = serde_json::from_value(value.clone())
            .with_context(|| format!("invalid compiled model {name}"))?;
        compiled_models.insert(name.clone(), model);
    }
    for (name, shadow) in mesh_only {
        compiled_models.insert(name.clone(), BlockModel { blocks: Vec::new() });
        if let Some(radius) = shadow {
            contact_shadows.insert(name, radius);
        }
    }
    for (name, gm) in &game_models {
        compiled_models.insert(name.clone(), BlockModel { blocks: Vec::new() });
        if let Some(radius) = gm.contact_shadow {
            contact_shadows.insert(name.clone(), radius);
        }
    }
    Ok(CompiledModels {
        models: compiled_models,
        meshes: model_meshes,
        game_models,
        contact_shadows,
        glass,
        skies,
    })
}
