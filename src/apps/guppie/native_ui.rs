//! Compile simple text UI bindings to direct native state reads.

use super::native_logic::{CompiledLogic, Type};
use crate::rune_ast::Section;
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;

pub fn compile(section: &Section, logic: &CompiledLogic) -> Result<String> {
    ensure!(
        section.kv.keys().all(|key| key == "layout")
            && section.series.keys().all(|key| key == "bindings"
                || key == "styles"
                || key == "panels"
                || key == "cards")
            && section.records.is_empty(),
        "native UI supports only layout, bindings, styles, panels and cards"
    );
    ensure!(
        section.kv.get("layout").and_then(|value| value.as_str()) == Some("top"),
        "native UI requires layout = top"
    );
    let rows = section
        .series
        .get("bindings")
        .context("native UI requires bindings")?;
    let mut names = BTreeSet::new();
    let mut output = String::new();
    for row in rows {
        let row = row.as_str().context("UI binding must be text")?;
        let (label, state) = row
            .split_once('=')
            .context("UI binding requires name = state")?;
        let (label, state) = (label.trim(), state.trim());
        ensure!(
            !logic.implicit_numbers.contains(state),
            "native UI cannot bind implicit numeric state"
        );
        ensure!(
            !logic.omitted_scalar_fields.contains(state),
            "native UI cannot bind potentially absent record fields"
        );
        ensure!(
            !state.strip_suffix(".length").is_some_and(|root| logic.omitted_empty_arrays.contains(root)),
            "native UI cannot bind potentially absent array fields"
        );
        ensure!(
            !logic
                .implicit_model_collections
                .iter()
                .chain(&logic.implicit_generic_collections)
                .any(|root| {
                    state == format!("{root}.length") || state.starts_with(&format!("{root}["))
                }),
            "native UI cannot bind implicit collections"
        );
        ensure!(valid_name(label), "invalid UI binding name {label}");
        ensure!(
            names.insert(label.to_owned()),
            "duplicate UI binding {label}"
        );
        let ty = logic
            .state
            .get(state)
            .with_context(|| format!("unknown UI state {state}"))?;
        ensure!(
            !logic
                .nullable_records
                .keys()
                .any(|root| state == root || state.starts_with(&format!("{root}."))),
            "native UI cannot bind nullable records or their fields"
        );
        ensure!(
            ty != &Type::OptionalVoxelWorld,
            "native UI cannot bind voxel worlds"
        );
        let access = if let Some(root) = state.strip_suffix(".length") {
            if logic.dynamic_collections.contains(root) {
                format!("self.f_{root}.len()")
            } else {
                logic.state_field(state)
            }
        } else {
            ensure!(
                !logic
                    .dynamic_collections
                    .iter()
                    .any(|name| state.starts_with(&format!("{name}["))),
                "native UI cannot bind individual dynamic collection elements"
            );
            logic.state_field(state)
        };
        let value = match ty {
            Type::String => format!("{access}.clone()"),
            Type::OptionalBool | Type::OptionalNumber | Type::OptionalString => {
                format!("{access}.as_ref().map(|value| value.to_string()).unwrap_or_else(|| String::from(\"null\"))")
            }
            Type::Null => "String::from(\"null\")".to_owned(),
            Type::OptionalRecord => unreachable!("nullable record UI bindings rejected"),
            Type::OptionalVoxelWorld => unreachable!("voxel world UI bindings rejected"),
            Type::SideLevel => unreachable!("local SideLevel values cannot be UI bindings"),
            Type::SideLevelCollection => {
                unreachable!("local SideLevel collections cannot be UI bindings")
            }
            Type::StringArray2 | Type::StringList | Type::NumberList => {
                bail!("native UI cannot bind array-valued fields")
            }
            Type::Number | Type::Bool => format!("{access}.to_string()"),
        };
        output.push_str(&format!("({label:?}.to_owned(), {value}),\n"));
    }
    ensure!(!rows.is_empty(), "native UI requires at least one binding");
    let mut styles = String::new();
    let mut styled = BTreeSet::new();
    let style_rows = section
        .series
        .get("styles")
        .context("native UI requires styles")?;
    for row in style_rows {
        let row = row.as_str().context("UI style must be text")?;
        let (name, value) = row
            .split_once('=')
            .context("UI style requires name = [x, y, scale, r, g, b, a]")?;
        let name = name.trim();
        ensure!(
            names.contains(name),
            "UI style names unknown binding {name}"
        );
        ensure!(styled.insert(name.to_owned()), "duplicate UI style {name}");
        let value = value
            .trim()
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .context("UI style requires [x, y, scale, r, g, b, a]")?;
        let values = value
            .split(',')
            .map(|v| v.trim().parse::<f32>())
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("UI style values must be numbers")?;
        ensure!(
            values.len() == 7 && values.iter().all(|v| v.is_finite()),
            "UI style requires seven finite numbers"
        );
        ensure!(
            values[2] > 0.0 && values[2] <= 128.0,
            "UI style scale must be greater than zero and at most 128"
        );
        ensure!(
            values[3..].iter().all(|v| (0.0..=1.0).contains(v)),
            "UI style color components must be in 0..=1"
        );
        styles.push_str(&format!("({name:?}, [{:?}_f32, {:?}_f32], {:?}_f32, [{:?}_f32, {:?}_f32, {:?}_f32, {:?}_f32]),\n",
                values[0], values[1], values[2], values[3], values[4], values[5], values[6]));
    }
    ensure!(styled == names, "every UI binding requires a style");
    let panels = parse_panels(section, &names)?;
    let panel_source = panels
        .iter()
        .map(|(name, rect, color)| format!("({name:?}, {rect:?}, {color:?}),\n"))
        .collect::<String>();
    Ok(format!(
        "impl host::Display for State {{ fn display(&self) -> Vec<(String, String)> {{ vec![\n{output}] }} }}\n\
         impl State {{ pub fn ui_styles() -> Vec<(&'static str, [f32; 2], f32, [f32; 4])> {{ vec![\n{styles}] }} \
         pub fn ui_panels() -> Vec<(&'static str, [f32; 4], [f32; 4])> {{ vec![\n{panel_source}] }} }}\n"
    ))
}

pub type Panel = (String, [f32; 4], [f32; 4]);

pub fn parse_panels(section: &Section, names: &BTreeSet<String>) -> Result<Vec<Panel>> {
    let mut result = Vec::new();
    for row in section.series.get("panels").into_iter().flatten() {
        let row = row.as_str().context("UI panel must be text")?;
        let (name, value) = row
            .split_once('=')
            .context("UI panel requires name = [x, y, width, height, r, g, b, a]")?;
        let name = name.trim();
        ensure!(
            names.contains(name),
            "UI panel names unknown binding {name}"
        );
        let value = value
            .trim()
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .context("UI panel requires [x, y, width, height, r, g, b, a]")?;
        let values = value
            .split(',')
            .map(|v| v.trim().parse::<f32>())
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("UI panel values must be numbers")?;
        ensure!(
            values.len() == 8 && values.iter().all(|v| v.is_finite()),
            "UI panel requires eight finite numbers"
        );
        ensure!(
            values[2] > 0.0 && values[3] > 0.0,
            "UI panel dimensions must be positive"
        );
        ensure!(
            values[4..].iter().all(|v| (0.0..=1.0).contains(v)),
            "UI panel color components must be in 0..=1"
        );
        ensure!(result.len() < 1024, "UI supports at most 1024 panels");
        result.push((
            name.to_owned(),
            [values[0], values[1], values[2], values[3]],
            [values[4], values[5], values[6], values[7]],
        ));
    }
    for row in section.series.get("cards").into_iter().flatten() {
        let row = row.as_str().context("UI card must be text")?;
        let (name, value) = row.split_once('=').context("UI card requires name = selected_binding, [x, y, width, height, base RGBA, accent RGBA]")?;
        let name = name.trim();
        let (selected, value) = value
            .split_once(',')
            .context("UI card requires a selected binding and rectangle")?;
        let selected = selected.trim();
        ensure!(names.contains(name), "UI card names unknown binding {name}");
        ensure!(
            names.contains(selected),
            "UI card names unknown selection binding {selected}"
        );
        let value = value
            .trim()
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .context("UI card requires twelve numbers")?;
        let values = value
            .split(',')
            .map(|v| v.trim().parse::<f32>())
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("UI card values must be numbers")?;
        ensure!(
            values.len() == 12 && values.iter().all(|v| v.is_finite()),
            "UI card requires twelve finite numbers"
        );
        ensure!(
            values[2] > 0.0 && values[3] > 0.0,
            "UI card dimensions must be positive"
        );
        ensure!(
            values[4..].iter().all(|v| (0.0..=1.0).contains(v)),
            "UI card color components must be in 0..=1"
        );
        ensure!(
            result.len() <= 1021,
            "UI supports at most 1024 panels including cards"
        );
        let rect = [values[0], values[1], values[2], values[3]];
        let base = [values[4], values[5], values[6], values[7]];
        let accent = [values[8], values[9], values[10], values[11]];
        result.push((name.to_owned(), rect, base));
        result.push((selected.to_owned(), rect, accent));
        result.push((
            selected.to_owned(),
            [rect[0], rect[1], rect[2], rect[3].min(3.0)],
            [accent[0], accent[1], accent[2], 1.0],
        ));
    }
    Ok(result)
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
