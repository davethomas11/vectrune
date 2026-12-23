//! Parse SideMap declarations for native Guppie hosts.

use super::sidemap::SideMap;
use crate::{apps::pixel3d::parse_side_map, rune_ast::RuneDocument};
use anyhow::{ensure, Context, Result};
use std::collections::BTreeMap;

pub fn compile_values(doc: &RuneDocument) -> Result<BTreeMap<String, serde_json::Value>> {
    let mut maps = BTreeMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|section| section.path.first().is_some_and(|kind| kind == "SideMap"))
    {
        ensure!(section.path.len() >= 2, "SideMap requires a name");
        let name = section.path[1..].join("/");
        let value = parse_side_map(section).with_context(|| format!("invalid @SideMap/{name}"))?;
        ensure!(
            maps.insert(name.clone(), value).is_none(),
            "duplicate @SideMap/{name}"
        );
    }
    Ok(maps)
}

pub fn compile(doc: &RuneDocument) -> Result<BTreeMap<String, SideMap>> {
    compile_values(doc)?
        .into_iter()
        .map(|(name, value)| {
            let map = serde_json::from_value(value)
                .with_context(|| format!("unsupported native @SideMap/{name} legend"))?;
            Ok((name, map))
        })
        .collect()
}
