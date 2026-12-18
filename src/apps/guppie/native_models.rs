//! Validate the model subset and compile it through Pixel 3D's asset compiler.

use crate::{
    apps::pixel3d::{self, model::BlockModel},
    rune_ast::RuneDocument,
};
use anyhow::{ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Compile opaque Pixel 3D models without changing their geometry.
/// Features not represented by this subset fail rather than being dropped.
pub fn compile(doc: &RuneDocument) -> Result<BTreeMap<String, BlockModel>> {
    let mut names = BTreeSet::new();
    for declaration in &doc.declarations {
        if matches!(
            declaration.path.first().map(String::as_str),
            Some("Model" | "Palette")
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
        if !matches!(kind, "Palette" | "Model") {
            continue;
        }
        let label = section.path.join("/");
        let (values, blocks): (&[&str], &[&str]) = if kind == "Palette" {
            (&["colors"], &[])
        } else {
            (&["palette", "unit"], &["blocks", "shapes"])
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
    let assets = pixel3d::compile_assets(&RuneDocument::new(sections))?;
    let models = assets["models"]
        .as_object()
        .context("missing compiled models")?;
    models
        .iter()
        .map(|(name, value)| {
            let model = serde_json::from_value(value.clone())
                .with_context(|| format!("invalid compiled model {name}"))?;
            Ok((name.clone(), model))
        })
        .collect()
}
