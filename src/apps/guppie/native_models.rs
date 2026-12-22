//! Validate the model subset and compile it through Pixel 3D's asset compiler.

use crate::{
    apps::pixel3d::{self, model::BlockModel, raster::Sky},
    rune_ast::RuneDocument,
};
use anyhow::{ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

pub struct CompiledModels {
    pub models: BTreeMap<String, BlockModel>,
    pub contact_shadows: BTreeMap<String, f64>,
    pub glass: BTreeMap<String, [f64; 2]>,
    pub skies: BTreeMap<String, Option<Sky>>,
}

/// Compile Pixel 3D model geometry and supported rendering metadata.
/// Features not represented by this subset fail rather than being dropped.
pub fn compile(doc: &RuneDocument) -> Result<CompiledModels> {
    let mut names = BTreeSet::new();
    for declaration in &doc.declarations {
        if matches!(
            declaration.path.first().map(String::as_str),
            Some("Model" | "Palette" | "Sprite" | "Map")
        ) {
            ensure!(
                names.insert(declaration.path.clone()),
                "duplicate asset @{}",
                declaration.path.join("/")
            );
        }
    }
    let mut sections = Vec::new();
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
                &["palette", "unit", "contact_shadow", "emissive", "glass"],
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
        sections.push(section.clone());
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
                "floor", "ceiling", "ceiling_height", "sky", "legend", "spawn"
            ].contains(&key.as_str()))
                && section.series.keys().all(|key| key == "grid")
                && section.records.is_empty()
                && section.mapper_config.is_none(),
            "unsupported property in @{label}"
        );
        if let Some(rows) = section.series.get("grid") {
            ensure!(
                rows.iter().all(|row| row.as_str().is_some_and(|row| !row.is_empty() && row.is_ascii())),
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
                size.iter().all(|n| (*n as f32).is_finite() && *n as f32 > 0.0),
                "glass dimensions for {name} cannot be represented on the GPU"
            );
            glass.insert(name.clone(), size);
        }
        let model = serde_json::from_value(value.clone())
            .with_context(|| format!("invalid compiled model {name}"))?;
        compiled_models.insert(name.clone(), model);
    }
    Ok(CompiledModels {
        models: compiled_models,
        contact_shadows,
        glass,
        skies,
    })
}
