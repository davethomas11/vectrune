//! Compile simple text UI bindings to direct native state reads.

use super::native_logic::{CompiledLogic, Type};
use crate::rune_ast::Section;
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;

fn meter_binding(expression: &str, logic: &CompiledLogic) -> Result<Option<String>> {
    let Some(inner) = expression.strip_prefix("meter(").and_then(|value| value.strip_suffix(')')) else {
        return Ok(None);
    };
    let (path, index) = inner.split_once(',').context("meter requires an array and index")?;
    let path = path.trim();
    let index = index.trim().parse::<usize>().context("meter index must be an unsigned integer")?;
    ensure!(index < 1024, "meter index must be less than 1024");
    let (root, member) = path.split_once('.').context("meter requires a top-level record array")?;
    ensure!(valid_name(root) && valid_name(member) && !logic.nullable_records.contains_key(root)
        && !logic.shared_records.contains(root), "meter requires an unshared top-level record");
    let local = logic.nested_record_arrays.get(path).context("meter requires an inferred record array")?;
    let source = logic.nested_record_sources.get(path).context("meter requires a captured record array")?;
    let enum_name = logic.nested_record_enums.get(path).context("meter requires a captured record array")?;
    let item_text = |fields: &std::collections::BTreeMap<String, Type>| -> Result<String> {
        let label = match fields.get("label") {
            Some(Type::String) => "item.f_label.as_str()",
            _ => bail!("meter label must be a string"),
        };
        let number = |name: &str| -> Result<String> {
            match fields.get(name) {
                Some(Type::Number) => Ok(format!("Some(item.f_{name})")),
                Some(Type::OptionalNumber) => Ok(format!("item.f_{name}")),
                _ => bail!("meter {name} must be numeric"),
            }
        };
        Ok(format!("guppie_ui_meter::meter_text({label}, {}, {})", number("value")?, number("max")?))
    };
    let source_prefix = format!("{source}[0].");
    let shared = logic.state.iter().filter_map(|(path, ty)| {
        path.strip_prefix(&source_prefix).map(|name| (name.to_owned(), *ty))
    }).collect();
    let local_text = if local.is_empty() {
        "String::from(\"[INVALID METER]\")".to_owned()
    } else {
        item_text(local).context("local meter record")?
    };
    let shared_text = item_text(&shared).context("shared meter record")?;
    let access = logic.state_field(path);
    Ok(Some(format!(r#"match &{access} {{
        {enum_name}::Local(items) => items.get({index}).map(|item| {local_text}).unwrap_or_default(),
        {enum_name}::Shared(items) => items.borrow().get({index}).map(|item| {shared_text}).unwrap_or_default(),
    }}"#)))
}

fn optional_binding(expression: &str, logic: &CompiledLogic) -> Result<Option<String>> {
    if let Some(inner) = expression
        .strip_prefix("paragraphs(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let path = inner.trim().split('[').next().unwrap_or("");
        ensure!(
            matches!(
                logic.state.get(path),
                Some(Type::String | Type::OptionalString | Type::StringList)
            ),
            "paragraphs requires a string field"
        );
        let value = optional_binding(&format!("optional({inner})"), logic)?
            .context("paragraphs requires an optional UI field")?;
        return Ok(Some(format!("({value}).replace('|', \"\\n\")")));
    }
    let (path, selected) = if let Some(inner) = expression
        .strip_prefix("optional(")
        .and_then(|value| value.strip_suffix(')'))
    {
        (inner.trim(), None)
    } else if let Some(inner) = expression
        .strip_prefix("selected(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let (path, index) = inner
            .split_once(',')
            .context("selected requires a numeric field and an index")?;
        let index = index
            .trim()
            .parse::<usize>()
            .context("selected index must be an unsigned integer")?;
        ensure!(index < 1024, "selected index must be less than 1024");
        (path.trim(), Some(index))
    } else {
        return Ok(None);
    };
    let (array_path, index) = if let Some((base, suffix)) = path.rsplit_once('[') {
        let index = suffix
            .strip_suffix(']')
            .context("optional UI array index requires ]")?
            .parse::<usize>()
            .context("optional UI array index must be an unsigned integer")?;
        ensure!(
            index < 1024,
            "optional UI array index must be less than 1024"
        );
        (base, Some(index))
    } else {
        (path, None)
    };
    let (record, member) = array_path
        .rsplit_once('.')
        .context("optional UI binding requires a field in a nullable record")?;
    if index.is_none()
        && selected.is_none()
        && logic.omitted_scalar_fields.contains(array_path)
        && !logic.nullable_records.contains_key(record)
        && !logic.shared_records.contains(record)
        && !logic.host_records.contains(record)
        && !record.contains('.')
    {
        let value = logic.state_field(array_path);
        ensure!(
            matches!(logic.state.get(array_path), Some(Type::OptionalString | Type::OptionalNumber | Type::OptionalBool)),
            "optional UI binding requires a scalar field"
        );
        return Ok(Some(format!(
            "{value}.as_ref().map(|item| item.to_string()).unwrap_or_default()"
        )));
    }
    ensure!(
        logic.nullable_records.contains_key(record)
            && !logic.host_records.contains(record)
            && !logic.implicit_flat_records.contains(record)
            && !logic.captured_record_fields.contains(record)
            && !logic
                .nullable_records
                .keys()
                .any(|parent| record.starts_with(&format!("{parent}."))),
        "optional UI binding requires one non-shared nullable record"
    );
    ensure!(valid_name(member), "invalid optional UI field");
    let ty = logic
        .state
        .get(array_path)
        .with_context(|| format!("unknown UI state {array_path}"))?;
    let access = logic.state_field(record);
    let field = format!("value.f_{member}");
    let value = if let Some(selected_index) = selected {
        ensure!(
            index.is_none() && ty == &Type::Number,
            "selected requires a numeric field"
        );
        format!("if {access}.as_ref().is_some_and(|value| {field} == {selected_index}.0) {{ String::from(\">\") }} else {{ String::new() }}")
    } else if let Some(index) = index {
        ensure!(
            ty == &Type::StringList && logic.nested_string_arrays.contains(array_path),
            "optional indexed UI binding requires a variable string array"
        );
        format!("{access}.as_ref().and_then(|value| {field}.get({index})).cloned().unwrap_or_default()")
    } else {
        let converted = match ty {
            Type::String => format!("{field}.clone()"),
            Type::Number | Type::Bool => format!("{field}.to_string()"),
            Type::OptionalString | Type::OptionalNumber | Type::OptionalBool => {
                format!("{field}.as_ref().map(|item| item.to_string()).unwrap_or_default()")
            }
            _ => bail!("optional UI binding requires a scalar field"),
        };
        format!("{access}.as_ref().map(|value| {converted}).unwrap_or_default()")
    };
    Ok(Some(value))
}

pub fn effects(section: &Section, names: &BTreeSet<String>) -> Result<[String; 3]> {
    let mut result = Default::default();
    let [story, progress, fade]: &mut [String; 3] = &mut result;
    let mut used = BTreeSet::new();
    for (key, slot) in [
        ("crawl", story),
        ("crawl_progress", progress),
        ("fade", fade),
    ] {
        if let Some(value) = section.kv.get(key) {
            let label = value
                .as_str()
                .context("UI effect requires a binding name")?;
            ensure!(
                names.contains(label) && used.insert(label),
                "UI {key} requires a distinct existing binding"
            );
            *slot = label.to_owned();
        }
    }
    ensure!(
        result[0].is_empty() == result[1].is_empty(),
        "UI crawl and crawl_progress must be set together"
    );
    Ok(result)
}

pub fn compile(section: &Section, logic: &CompiledLogic) -> Result<String> {
    ensure!(
        section.kv.keys().all(|key| matches!(key.as_str(), "layout" | "crawl" | "crawl_progress" | "fade"))
            && section.series.keys().all(|key| key == "bindings"
                || key == "styles"
                || key == "panels"
                || key == "cards")
            && section.records.is_empty(),
        "native UI supports only layout, crawl, crawl_progress, fade, bindings, styles, panels and cards"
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
    let mut uses_meters = false;
    for row in rows {
        let row = row.as_str().context("UI binding must be text")?;
        let (label, state) = row
            .split_once('=')
            .context("UI binding requires name = state")?;
        let (label, state) = (label.trim(), state.trim());
        ensure!(valid_name(label), "invalid UI binding name {label}");
        ensure!(
            names.insert(label.to_owned()),
            "duplicate UI binding {label}"
        );
        if let Some(value) = meter_binding(state, logic)? {
            uses_meters = true;
            output.push_str(&format!("({label:?}.to_owned(), {value}),\n"));
            continue;
        }
        if let Some(value) = optional_binding(state, logic)? {
            output.push_str(&format!("({label:?}.to_owned(), {value}),\n"));
            continue;
        }
        ensure!(
            !logic.implicit_numbers.contains(state),
            "native UI cannot bind implicit numeric state"
        );
        ensure!(
            !logic.omitted_scalar_fields.contains(state),
            "native UI cannot bind potentially absent record fields"
        );
        ensure!(
            !state
                .strip_suffix(".length")
                .is_some_and(|root| logic.omitted_empty_arrays.contains(root)),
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
    let effects = effects(section, &names)?;
    let panels = parse_panels(section, &names)?;
    let panel_source = panels
        .iter()
        .map(|(name, rect, color)| format!("({name:?}, {rect:?}, {color:?}),\n"))
        .collect::<String>();
    Ok(format!(
        "{meter_module}\nimpl host::Display for State {{ fn display(&self) -> Vec<(String, String)> {{ vec![\n{output}] }} }}\n\
         impl State {{ pub fn ui_effects() -> [String;3] {{ {effects:?}.map(String::from) }} pub fn ui_styles() -> Vec<(&'static str, [f32; 2], f32, [f32; 4])> {{ vec![\n{styles}] }} \
         pub fn ui_panels() -> Vec<(&'static str, [f32; 4], [f32; 4])> {{ vec![\n{panel_source}] }} }}\n"
        , meter_module = if uses_meters { format!("mod guppie_ui_meter {{ {} }}", include_str!("../../../runtime/guppie/meter_text.rs")) } else { String::new() }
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
