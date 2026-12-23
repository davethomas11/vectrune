//! Ahead-of-time Rust generation for a deliberately restricted game-logic profile.
//!
//! Unsupported syntax is rejected at compile time; this compiler never falls
//! back to a JavaScript engine or interprets expressions at runtime.
//! Expression compilation, action compilation, schema analysis, and lifetime
//! validation live in child modules; this module coordinates metadata and code
//! generation and provides their shared helpers.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{bail, ensure, Context, Result};

use crate::apps::guppie::native_sidemaps;
use crate::apps::rune_web::{
    ast::{ActionDefinition, ActionStep, LogicDefinition},
    parser::{attach_action_sections, parse_logic_section},
};
use crate::rune_ast::RuneDocument;

mod actions;
pub(crate) mod dynamic;
mod analysis;
mod engine_3d_specifics;
mod expression;
mod validation;

use actions::compile_steps;
use analysis::{
    collect_action_names, compatible_variable_array, compile_structured,
    expand_scene_record_schema, find_collection_items, find_collection_loop_aliases,
    find_local_array_aliases, find_local_collection_writes, find_local_model_record_fields,
    find_local_model_record_links, find_record_field_assignments, find_scoped_collection_items,
    find_shared_collection_links, find_side_level_collection_assignments, find_side_level_locals,
    find_state_assignments, find_state_model_pushes, has_model_record_literal, host_record_roots,
    infer_added_record_fields, infer_implicit_scalar_state, infer_initial_empty_record_arrays,
    infer_local_variable_array_fields, infer_structured_expression, local_model_collection_links,
    mark_omitted_scalar_fields, promote_nullable_array_fields, shared_state_record_groups,
    side_level_collection_schema,
};
use engine_3d_specifics::{
    append_model_transfer_definitions, compile_model_item, compile_side_level_scenery_loop,
    compile_voxel_movement, engine_modules, infer_model_collection_fields, model_builtin_field,
    model_instance_definition, model_optional_bit, validate_side_level_scenery_loop,
};
use expression::{compile_expression, tokenize, Token};
use validation::{
    call_parts, contains_action_call, has_indexed_literal, has_local_collections, has_music_play,
    has_runtime_range, has_sound_play, loop_local_written, may_replace_record, mutates_name,
    range_loop_names, references_name, validate_copied_array_argument,
    validate_dynamic_alias_scope, validate_dynamic_loop, validate_dynamic_loop_transfer,
    validate_dynamic_loop_transfer_for_snapshot, validate_record_array_lifetimes,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Type {
    Number,
    Bool,
    OptionalBool,
    OptionalNumber,
    OptionalString,
    OptionalRecord,
    StringArray2,
    StringList,
    NumberList,
    SideLevel,
    SideLevelCollection,
    OptionalVoxelWorld,
    Null,
    String,
}

impl Type {
    fn optional(self) -> Option<Self> {
        match self {
            Self::Bool | Self::OptionalBool => Some(Self::OptionalBool),
            Self::Number | Self::OptionalNumber => Some(Self::OptionalNumber),
            Self::String | Self::OptionalString => Some(Self::OptionalString),
            Self::StringArray2 | Self::StringList | Self::NumberList => None,
            Self::OptionalVoxelWorld => Some(Self::OptionalVoxelWorld),
            Self::Null | Self::OptionalRecord | Self::SideLevel | Self::SideLevelCollection => None,
        }
    }

    pub(super) fn rust_type(self) -> &'static str {
        match self {
            Self::Number => "f64",
            Self::Bool => "bool",
            Self::String => "String",
            Self::StringArray2 => "GuppieStringArray2",
            Self::StringList => "Vec<String>",
            Self::NumberList => "Vec<f64>",
            Self::OptionalBool => "Option<bool>",
            Self::OptionalNumber => "Option<f64>",
            Self::OptionalString => "Option<String>",
            Self::Null => "()",
            Self::OptionalRecord => unreachable!("record types are schema-specific"),
            Self::OptionalVoxelWorld => {
                "Option<std::rc::Rc<std::cell::RefCell<guppie_voxel::VoxelWorld>>>"
            }
            Self::SideLevel => "guppie_sidemap::SideLevel",
            Self::SideLevelCollection => "Vec<serde_json::Value>",
        }
    }

    pub(super) fn accepts(self, value: &serde_json::Value) -> bool {
        match self {
            Self::Number => value.as_f64().is_some_and(f64::is_finite),
            Self::Bool => value.is_boolean(),
            Self::String => value.is_string(),
            Self::StringArray2 => value.as_array().is_some_and(|items| {
                items.len() == 2 && items.iter().all(serde_json::Value::is_string)
            }),
            Self::StringList => value
                .as_array()
                .is_some_and(|items| items.iter().all(serde_json::Value::is_string)),
            Self::NumberList => value.as_array().is_some_and(|items| {
                items.len() <= 1024
                    && items
                        .iter()
                        .all(|item| item.as_f64().is_some_and(f64::is_finite))
            }),
            Self::OptionalBool => value.is_null() || value.is_boolean(),
            Self::OptionalNumber => value.is_null() || value.as_f64().is_some_and(f64::is_finite),
            Self::OptionalString => value.is_null() || value.is_string(),
            Self::Null => value.is_null(),
            Self::OptionalRecord => value.is_null() || value.is_object(),
            Self::OptionalVoxelWorld => value.is_null() || value.is_object(),
            Self::SideLevel => false,
            Self::SideLevelCollection => false,
        }
    }
}

fn convert_expression(expected: Type, actual: Type, expression: String) -> Result<String> {
    if expected == actual {
        return Ok(expression);
    }
    if expected.optional() == Some(expected) {
        if actual == Type::Null {
            return Ok("None".to_owned());
        }
        if actual.optional() == Some(expected) {
            return Ok(format!("Some({expression})"));
        }
    }
    if expected.optional() == Some(actual)
        && matches!(expected, Type::Bool | Type::Number | Type::String)
    {
        return Ok(format!(
            "({expression}).ok_or_else(|| String::from(\"cannot assign a missing or null value\"))?"
        ));
    }
    bail!("expression type {actual:?} does not match {expected:?}")
}

fn boolean_expression(ty: Type, expression: &str) -> Result<String> {
    match ty {
        Type::Bool => Ok(expression.to_owned()),
        Type::OptionalBool => Ok(format!("({expression}).unwrap_or(false)")),
        Type::Number => Ok(format!(
            "{{ let value = {expression}; value != 0.0 && !value.is_nan() }}"
        )),
        Type::OptionalNumber => Ok(format!(
            "({expression}).is_some_and(|value| value != 0.0 && !value.is_nan())"
        )),
        Type::String => Ok(format!("!({expression}).is_empty()")),
        Type::OptionalString => Ok(format!(
            "({expression}).as_ref().is_some_and(|value| !value.is_empty())"
        )),
        Type::OptionalRecord | Type::OptionalVoxelWorld => Ok(format!("({expression}).is_some()")),
        Type::StringArray2
        | Type::StringList
        | Type::NumberList
        | Type::SideLevel
        | Type::SideLevelCollection => Ok(format!("{{ let _ = {expression}; true }}")),
        Type::Null => Ok(format!("{{ let _ = {expression}; false }}")),
    }
}

fn identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(value, "__proto__" | "constructor" | "prototype")
}

fn state_identifier(value: &str) -> bool {
    identifier(value)
        && !matches!(
            value,
            "input"
                | "true"
                | "false"
                | "null"
                | "not"
                | "and"
                | "or"
                | "abs"
                | "atan2"
                | "clamp"
                | "min"
                | "max"
                | "sqrt"
        )
}

pub(super) fn field(name: &str) -> String {
    let mut result = String::from("self.f_");
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '.' => result.push_str(".f_"),
            '[' => {
                result.push('.');
                for digit in chars.by_ref() {
                    if digit == ']' {
                        break;
                    }
                    result.push(digit);
                }
            }
            _ => result.push(c),
        }
    }
    result
}

pub(super) struct StateGuard<'a> {
    map: &'a mut BTreeMap<String, Type>,
    undo: Vec<(String, Option<Type>)>,
}

impl<'a> StateGuard<'a> {
    pub(super) fn new(map: &'a mut BTreeMap<String, Type>) -> Self {
        Self {
            map,
            undo: Vec::new(),
        }
    }

    pub(super) fn scoped(&mut self) -> StateGuard<'_> {
        StateGuard::new(self.map)
    }

    pub(super) fn inner_mut(&mut self) -> &mut BTreeMap<String, Type> {
        self.map
    }

    pub(super) fn insert(&mut self, key: String, value: Type) -> Option<Type> {
        let prev = self.map.insert(key.clone(), value);
        self.undo.push((key, prev));
        prev
    }

    pub(super) fn remove(&mut self, key: &str) -> Option<Type> {
        let prev = self.map.remove(key);
        if prev.is_some() {
            self.undo.push((key.to_owned(), prev));
        }
        prev
    }

    pub(super) fn remove_prefix(&mut self, prefix: &str) {
        let keys: Vec<String> = self
            .map
            .range(prefix.to_owned()..)
            .map_while(|(k, _)| k.starts_with(prefix).then(|| k.clone()))
            .collect();
        for key in keys {
            self.remove(&key);
        }
    }

    pub(super) fn extend(&mut self, iter: impl IntoIterator<Item = (String, Type)>) {
        for (key, value) in iter {
            self.insert(key, value);
        }
    }
}

impl std::ops::Deref for StateGuard<'_> {
    type Target = BTreeMap<String, Type>;

    fn deref(&self) -> &Self::Target {
        self.map
    }
}

impl Drop for StateGuard<'_> {
    fn drop(&mut self) {
        while let Some((key, prev)) = self.undo.pop() {
            match prev {
                Some(value) => {
                    self.map.insert(key, value);
                }
                None => {
                    self.map.remove(&key);
                }
            }
        }
    }
}

fn find_prefix_suffix<'a>(state: &'a BTreeMap<String, Type>, prefix: &str) -> Option<&'a str> {
    let (key, _) = state.range(prefix.to_owned()..).next()?;
    key.strip_prefix(prefix)
}

fn state_access(path: &str, state: &BTreeMap<String, Type>, mutable: bool) -> String {
    if state.contains_key(&format!("@local:{path}")) {
        return format!("local_{path}");
    }
    if let Some((local, index)) = path.split_once('[') {
        if state.get(local) == Some(&Type::StringArray2)
            && state.contains_key(&format!("@local:{local}"))
        {
            if let Some(index) = index.strip_suffix(']') {
                return format!("local_{local}.f_{index}");
            }
        }
    }
    if let Some((local, _)) = path.split_once(['[', '.']) {
        if state.contains_key(&format!("@local:{local}")) {
            let full = field(path);
            let prefix = format!("self.f_{local}");
            if let Some(suffix) = full.strip_prefix(&prefix) {
                return format!("local_{local}{suffix}");
            }
        }
    }
    if let Some((root, member)) = path.split_once('.') {
        if state.contains_key(&format!("@modelstate:{root}")) {
            let access = format!(
                "self.f_{root}.as_ref().ok_or_else(|| String::from({:?}))?",
                format!("uninitialized model state {root}")
            );
            if mutable {
                return format!("{access}.borrow_mut().f_{member}");
            }
            let presence = model_optional_bit(member).map_or(String::new(), |bit| {
                format!(
                    "if item.f_presence & {bit} == 0 {{ return Err(String::from({:?})); }}",
                    format!("missing model state field {path}")
                )
            });
            let clone = if state.get(path) == Some(&Type::String) {
                ".clone()"
            } else {
                ""
            };
            return format!(
                "{{ let item = {access}.borrow(); {presence} item.f_{member}{clone} }}"
            );
        }
        if state.contains_key(&format!("@hostrecord:{root}")) && !mutable {
            let getter = match state.get(path) {
                Some(Type::OptionalNumber) => "number",
                Some(Type::OptionalBool) => "bool",
                Some(Type::OptionalString) => "string",
                _ => unreachable!("host record fields are nullable scalars"),
            };
            return format!("guppie_record_{getter}(&self.f_{root}, {member:?})?");
        }
        if state.contains_key(&format!("@sharedstate:{root}")) {
            let borrow = if mutable { "borrow_mut" } else { "borrow" };
            return format!("self.f_{root}.{borrow}().f_{member}");
        }
        if state.contains_key(&format!("@localrecord:{root}")) {
            if state.contains_key(&format!("@sharedrecord:{root}")) {
                if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                    let getter = match state.get(path) {
                        Some(Type::Number) => "number",
                        Some(Type::Bool) => "bool",
                        Some(Type::String) => "string",
                        Some(Type::OptionalNumber) => "optional_number",
                        Some(Type::OptionalBool) => "optional_bool",
                        Some(Type::OptionalString) => "optional_string",
                        _ => unreachable!("model extras are scalar"),
                    };
                    return format!(
                        "{{ let item = local_{root}.borrow(); guppie_model_extra_{getter}(&item, {member:?})? }}"
                    );
                }
                let borrow = if mutable { "borrow_mut" } else { "borrow" };
                if !mutable {
                    if let Some(bit) = model_optional_bit(member)
                        .filter(|_| state.get(path).is_some_and(|ty| ty.optional() == Some(*ty)))
                    {
                        return format!("{{ let item = local_{root}.borrow(); if item.f_presence & {bit} != 0 {{ Some(item.f_{member}) }} else {{ None }} }}");
                    }
                }
                return format!("local_{root}.{borrow}().f_{member}");
            }
            return format!("local_{root}.f_{member}");
        }
    }
    if let Some((root, member)) = optional_record_parent(path, state) {
        let shared = state.contains_key(&format!("@sharedimplicitrecord:{root}"));
        if mutable {
            if shared {
                return format!(
                    "{}.as_ref().ok_or_else(|| String::from({:?}))?.borrow_mut(){}",
                    field(root),
                    format!("cannot assign {path}: nullable record {root} is null"),
                    field(member).trim_start_matches("self"),
                );
            }
            return format!(
                "{}.as_mut().ok_or_else(|| String::from({:?}))?{}",
                field(root),
                format!("cannot assign {path}: nullable record {root} is null"),
                field(member).trim_start_matches("self"),
            );
        }
        let access = format!(
            "value{}{}",
            if shared { ".borrow()" } else { "" },
            field(member).trim_start_matches("self")
        );
        let access = if matches!(state.get(path), Some(Type::String | Type::OptionalString)) {
            format!("{access}.clone()")
        } else {
            access
        };
        let method = if state.contains_key(&format!("@omittedscalar:{path}")) {
            "and_then"
        } else {
            "map"
        };
        return format!("{}.as_ref().{method}(|value| {access})", field(root));
    }
    if let Some((root, suffix)) = path.split_once('[') {
        if state.contains_key(&format!("@dynamic:{root}")) {
            if let Some((index, member)) = suffix.split_once("].") {
                if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                    let getter = match state.get(path) {
                        Some(Type::Number) => "number",
                        Some(Type::Bool) => "bool",
                        Some(Type::String) => "string",
                        Some(Type::OptionalNumber) => "optional_number",
                        Some(Type::OptionalBool) => "optional_bool",
                        Some(Type::OptionalString) => "optional_string",
                        _ => unreachable!("model extras are scalar"),
                    };
                    let collection = collection_access(root, state);
                    let item = if state.contains_key(&format!("@sharedarray:{root}")) {
                        format!(
                            "let object = {collection}[index].clone(); let item = object.borrow();"
                        )
                    } else if shared_collection_type(root, state).is_some() {
                        format!("let item = {collection}[index].borrow();")
                    } else {
                        format!("let item = &{collection}[index];")
                    };
                    return format!(
                        "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; {item} guppie_model_extra_{getter}(&item, {member:?})? }}"
                    );
                }
                let method = if mutable { "get_mut" } else { "get" };
                return format!(
                    "self.f_{root}.{method}({index}).ok_or_else(|| format!({:?}))?.f_{member}",
                    format!("index {index} out of bounds for {root}")
                );
            }
        }
    }
    field(path)
}

fn collection_access(root: &str, state: &BTreeMap<String, Type>) -> String {
    if state.contains_key(&format!("@implicitcollection:{root}")) {
        let access = format!(
            "self.f_{root}.as_ref().ok_or_else(|| String::from({:?}))?",
            format!("uninitialized collection {root}")
        );
        if state.contains_key(&format!("@implicitsharedarray:{root}")) {
            format!("{access}.borrow()")
        } else {
            access
        }
    } else if state.contains_key(&format!("@recordarray:{root}")) {
        let (parent, member) = optional_record_parent(root, state).expect("record array path");
        format!(
            "{}.as_ref().ok_or_else(|| String::from({:?}))?{}.borrow()",
            field(parent),
            format!("cannot access null model array {root}"),
            field(member).trim_start_matches("self")
        )
    } else if state.contains_key(&format!("@localcollection:{root}")) {
        if state.contains_key(&format!("@sharedarray:{root}")) {
            if state.contains_key(&format!("@optionalarray:{root}")) {
                format!(
                    "local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow()",
                    format!("cannot access null model array {root}")
                )
            } else {
                format!("local_{root}.borrow()")
            }
        } else {
            format!("local_{root}")
        }
    } else {
        format!("self.f_{root}")
    }
}

fn collection_access_mut(root: &str, state: &BTreeMap<String, Type>) -> String {
    if state.contains_key(&format!("@implicitcollection:{root}")) {
        let access = format!(
            "self.f_{root}.as_mut().ok_or_else(|| String::from({:?}))?",
            format!("uninitialized collection {root}")
        );
        if state.contains_key(&format!("@implicitsharedarray:{root}")) {
            format!("{access}.borrow_mut()")
        } else {
            access
        }
    } else if state.contains_key(&format!("@recordarray:{root}")) {
        let (parent, member) = optional_record_parent(root, state).expect("record array path");
        format!(
            "{}.as_ref().ok_or_else(|| String::from({:?}))?{}.borrow_mut()",
            field(parent),
            format!("cannot access null model array {root}"),
            field(member).trim_start_matches("self")
        )
    } else if state.contains_key(&format!("@sharedarray:{root}")) {
        if state.contains_key(&format!("@optionalarray:{root}")) {
            format!(
                "local_{root}.as_ref().ok_or_else(|| String::from({:?}))?.borrow_mut()",
                format!("cannot access null model array {root}")
            )
        } else {
            format!("local_{root}.borrow_mut()")
        }
    } else {
        collection_access(root, state)
    }
}

fn shared_collection_type<'a>(root: &str, state: &'a BTreeMap<String, Type>) -> Option<&'a str> {
    find_prefix_suffix(state, &format!("@shared:{root}:"))
}

fn collection_element(source: &str) -> Option<(&str, &str)> {
    let (root, rest) = source.split_once('[')?;
    let index = rest.strip_suffix(']')?;
    (root.split('.').all(identifier) && !index.is_empty()).then_some((root, index))
}

fn optional_record_parent<'a>(
    path: &'a str,
    state: &BTreeMap<String, Type>,
) -> Option<(&'a str, &'a str)> {
    path.match_indices('.').find_map(|(index, _)| {
        let root = &path[..index];
        (state.get(root) == Some(&Type::OptionalRecord)
            && !state.contains_key(&format!("@modelstate:{root}")))
        .then_some((root, &path[index + 1..]))
    })
}

fn array_length(root: &str, state: &BTreeMap<String, Type>) -> Option<String> {
    if state.contains_key(&format!("@nestedstrings:{root}"))
        || find_prefix_suffix(state, &format!("@nestedrecords:{root}:")).is_some()
    {
        return Some(
            if let Some((parent, member)) = optional_record_parent(root, state) {
                format!(
                    "{}.as_ref().ok_or_else(|| String::from({:?}))?{}.len() as f64",
                    field(parent),
                    format!("cannot get length of array {root}: nullable record {parent} is null"),
                    field(member).trim_start_matches("self"),
                )
            } else {
                format!("{}.len() as f64", state_access(root, state, false))
            },
        );
    }
    if state.contains_key(&format!("@implicitcollection:{root}")) {
        if state.contains_key(&format!("@implicitsharedarray:{root}")) {
            return Some(format!(
                "self.f_{root}.as_ref().map_or(f64::NAN, |items| items.borrow().len() as f64)"
            ));
        }
        return Some(format!(
            "self.f_{root}.as_ref().map_or(f64::NAN, |items| items.len() as f64)"
        ));
    }
    if find_prefix_suffix(state, &format!("@recordgeneric:{root}:")).is_some() {
        let (parent, member) = optional_record_parent(root, state)?;
        let borrow = if state.contains_key(&format!("@sharedimplicitrecord:{parent}")) {
            ".borrow()"
        } else {
            ""
        };
        return Some(format!(
            "{}.as_ref().map(|record| record{borrow}{}.borrow().len() as f64).unwrap_or(f64::NAN)",
            field(parent),
            field(member).trim_start_matches("self")
        ));
    }
    if state.contains_key(&format!("@dynamic:{root}")) {
        return Some(format!("({}.len() as f64)", collection_access(root, state)));
    }
    if let Some(length) = find_prefix_suffix(state, &format!("@fixed:{root}:"))
        .and_then(|length| length.parse::<usize>().ok())
    {
        return Some(format!("{length:?}_f64"));
    }
    let prefix = format!("{root}[");
    let indices: BTreeSet<_> = state
        .range(prefix.clone()..)
        .map_while(|(path, _)| path.strip_prefix(&prefix))
        .filter_map(|suffix| {
            let (index, _) = suffix.split_once(']')?;
            index.parse::<usize>().ok()
        })
        .collect();
    if indices.is_empty() {
        None
    } else {
        Some(format!("{:?}_f64", indices.len() as f64))
    }
}

fn fixed_array_paths(
    root: &str,
    suffix: &str,
    state: &BTreeMap<String, Type>,
) -> Result<(Type, Vec<String>)> {
    let length = array_length(root, state).context("expected fixed state array")?;
    let count = length.trim_end_matches("_f64").parse::<f64>()? as usize;
    ensure!(count > 0, "cannot index empty fixed state array {root}");
    let paths = (0..count)
        .map(|index| format!("{root}[{index}]{suffix}"))
        .collect::<Vec<_>>();
    let ty = *state
        .get(&paths[0])
        .with_context(|| format!("unknown array field {root}[0]{suffix}"))?;
    ensure!(
        paths.iter().all(|path| state.get(path) == Some(&ty)),
        "computed array access requires the same field type in every element"
    );
    Ok((ty, paths))
}

pub(super) fn assignment(statement: &str) -> Option<(&str, &str, &str)> {
    for (index, ch) in statement.char_indices() {
        if ch != '=' {
            continue;
        }
        let before = &statement[..index];
        if before.ends_with(['=', '!', '<', '>']) || statement[index + 1..].starts_with('=') {
            continue;
        }
        let (target, op) = match before.chars().last() {
            Some(c @ ('+' | '-' | '*' | '/')) => (&before[..before.len() - 1], c),
            _ => (before, '='),
        };
        return Some((
            target.trim(),
            if op == '=' {
                "="
            } else if op == '+' {
                "+="
            } else if op == '-' {
                "-="
            } else if op == '*' {
                "*="
            } else {
                "/="
            },
            statement[index + 1..].trim(),
        ));
    }
    None
}

fn audio_asset_argument<'a>(statement: &'a str, builtin: &str) -> Result<Option<&'a str>> {
    let Some(rest) = statement.strip_prefix(builtin) else {
        return Ok(None);
    };
    let argument = if let Some(argument) = rest.trim().strip_prefix('(') {
        argument
            .strip_suffix(')')
            .context("audio call requires one asset name")?
            .trim()
    } else {
        rest.trim()
    };
    ensure!(!argument.is_empty(), "audio call requires one asset name");
    Ok(Some(argument))
}

fn expression_list(inner: &str) -> Result<Vec<&str>> {
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    let (mut depth, mut quoted, mut escaped, mut start) = (0_i32, false, false, 0);
    for (index, ch) in inner.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
        } else {
            match ch {
                '"' => quoted = true,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&inner[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
            ensure!(depth >= 0, "invalid model instance expression");
        }
    }
    ensure!(!quoted && depth == 0, "invalid model instance expression");
    parts.push(&inner[start..]);
    Ok(parts)
}

fn ordered_object_fields(source: &str) -> Result<Vec<(String, String)>> {
    let inner = source
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .with_context(|| {
            format!(
                "model instance must be an object literal, found {:?}",
                source.trim().chars().take(80).collect::<String>()
            )
        })?;
    let mut fields = Vec::new();
    let mut names = BTreeSet::new();
    for part in expression_list(inner)? {
        let (key, value) = part
            .split_once(':')
            .context("model instance property needs a value")?;
        let key = key.trim();
        let key = if key.starts_with('"') {
            serde_json::from_str::<String>(key)?
        } else {
            key.to_owned()
        };
        ensure!(
            identifier(&key) && !value.trim().is_empty(),
            "invalid model instance property"
        );
        ensure!(
            names.insert(key.clone()),
            "duplicate model instance property {key}"
        );
        fields.push((key, value.trim().to_owned()));
    }
    Ok(fields)
}

fn object_fields(source: &str) -> Result<BTreeMap<String, String>> {
    Ok(ordered_object_fields(source)?.into_iter().collect())
}

fn shape_type<'a>(path: &str, state: &'a BTreeMap<String, Type>) -> Option<&'a str> {
    find_prefix_suffix(state, &format!("@shape:{path}:"))
}

fn shape_members(path: &str, state: &BTreeMap<String, Type>) -> BTreeSet<String> {
    let prefix = format!("@member:{path}:");
    state
        .range(prefix.clone()..)
        .map_while(|(key, _)| key.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

fn compile_shape_expression(
    source: &str,
    path: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(
        depth <= 128,
        "structured replacement expression nesting exceeds 128"
    );
    let source = source.trim();
    if state.contains_key(&format!("@omittedemptyarray:{path}")) {
        let inner = source
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .with_context(|| format!("optional empty array {path} requires an empty literal"))?;
        ensure!(
            inner.trim().is_empty(),
            "optional empty array {path} requires an empty literal"
        );
        return Ok("Some(())".to_owned());
    }
    if let Some(expected) = state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@capturerecord:{path}:")))
    {
        ensure!(
            source == expected
                && !state.contains_key(&format!("@local:{source}"))
                && !state.contains_key(&format!("@localrecord:{source}")),
            "captured record {path} requires its original implicit record {expected}"
        );
        return Ok(format!("self.f_{source}.clone()"));
    }
    if let Some(record_type) = state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@nestedrecords:{path}:")))
    {
        let shared_source = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@nestedrecordsource:{path}:")));
        let array_type = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@nestedrecordenum:{path}:")));
        if let Some(expected) = shared_source {
            if source == expected {
                ensure!(
                    !state.contains_key(&format!("@local:{source}"))
                        && !state.contains_key(&format!("@localrecord:{source}")),
                    "record array {path} cannot capture a shadowed collection"
                );
                let array_type = array_type.context("missing shared nested array type")?;
                return Ok(format!(
                    "{array_type}::Shared(self.f_{source}.as_ref().ok_or_else(|| String::from({:?}))?.clone())",
                    format!("cannot store uninitialized array {source}")
                ));
            }
        }
        if state.contains_key(&format!("@readonlycollection:{source}"))
            && state.contains_key(&format!("@generic:{source}"))
        {
            ensure!(
                shared_source.is_none(),
                "shared record array {path} does not accept local arrays"
            );
            let members = shape_members(&format!("{path}[0]"), state);
            let local_members = state
                .iter()
                .filter_map(|(key, ty)| {
                    key.strip_prefix(&format!("{source}[0]."))
                        .map(|member| (member.to_owned(), *ty))
                })
                .collect::<BTreeMap<_, _>>();
            ensure!(
                members.len() == local_members.len()
                    && members.iter().all(|member| local_members.get(member)
                        == state.get(&format!("{path}[0].{member}"))),
                "variable record array {path} requires matching scalar fields"
            );
            let fields = members
                .iter()
                .map(|member| format!("f_{member}: item.f_{member}.clone(),"))
                .collect::<String>();
            return Ok(format!(
                "{{ if local_{source}.len() > 1024 {{ return Err(String::from({:?})); }} local_{source}.iter().map(|item| {record_type} {{ {fields} }}).collect::<Vec<_>>() }}",
                format!("variable record array {path} exceeds capacity 1024")
            ));
        }
        if let Some((condition, yes, no)) = record_conditional(source)? {
            let (ty, condition) = compile_expression(condition, state, input, inputs)?;
            let condition = boolean_expression(ty, &condition)?;
            let yes = compile_shape_expression(yes, path, state, input, inputs, depth + 1)?;
            let no = compile_shape_expression(no, path, state, input, inputs, depth + 1)?;
            return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
        }
        let items = source
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .with_context(|| format!("variable record array {path} requires an array literal"))?;
        let items = expression_list(items)?;
        ensure!(
            items.len() <= 1024,
            "variable record array {path} exceeds capacity 1024"
        );
        ensure!(
            record_type != "()" || items.is_empty(),
            "variable record array {path} has no inferable literal record shape"
        );
        let values = items
            .iter()
            .map(|item| {
                compile_shape_expression(
                    item,
                    &format!("{path}[0]"),
                    state,
                    input,
                    inputs,
                    depth + 1,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let values = format!("vec![{}]", values.join(", "));
        return Ok(match array_type {
            Some(array_type) => format!("{array_type}::Local({values})"),
            None => values,
        });
    }
    if state.contains_key(&format!("@nestedstrings:{path}")) {
        if state.contains_key(&format!("@localstrings:{source}")) {
            return Ok(format!(
                "{{ if local_{source}.len() > 1024 {{ return Err(String::from({:?})); }} local_{source}.clone() }}",
                format!("variable string array {path} exceeds capacity 1024")
            ));
        }
        if let Some((condition, yes, no)) = record_conditional(source)? {
            let (ty, condition) = compile_expression(condition, state, input, inputs)?;
            let condition = boolean_expression(ty, &condition)?;
            let yes = compile_shape_expression(yes, path, state, input, inputs, depth + 1)?;
            let no = compile_shape_expression(no, path, state, input, inputs, depth + 1)?;
            return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
        }
        let items = source
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .with_context(|| format!("variable string array {path} requires an array literal"))?;
        ensure!(
            expression_list(items)?.len() <= 1024,
            "variable string array {path} exceeds capacity 1024"
        );
        return compile_string_array(source, false, state, input, inputs);
    }
    if let Some(expected) = state.get(&format!("@map:{path}")) {
        let inner = source
            .strip_prefix('{')
            .and_then(|value| value.strip_suffix('}'))
            .with_context(|| format!("map {path} replacement requires an object literal"))?;
        let mut keys = BTreeSet::new();
        let mut entries = String::new();
        for part in expression_list(inner)? {
            let mut quoted = false;
            let mut escaped = false;
            let mut separator = None;
            for (index, ch) in part.char_indices() {
                if quoted {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        quoted = false;
                    }
                } else if ch == '"' {
                    quoted = true;
                } else if ch == ':' {
                    separator = Some(index);
                    break;
                }
            }
            let separator = separator.context("map entry requires a value")?;
            let key = part[..separator].trim();
            let key = if key.starts_with('"') {
                serde_json::from_str::<String>(key).context("invalid map key")?
            } else {
                ensure!(
                    identifier(key),
                    "map keys must be quoted strings or identifiers"
                );
                key.to_owned()
            };
            ensure!(keys.insert(key.clone()), "duplicate map key {key}");
            let (ty, value) =
                compile_expression(part[separator + 1..].trim(), state, input, inputs)?;
            ensure!(
                ty == *expected,
                "type mismatch assigning map {path}[{key:?}]"
            );
            entries.push_str(&format!("map.insert(String::from({key:?}), {value});\n"));
        }
        return Ok(format!(
            "{{ let mut map = std::collections::BTreeMap::new(); {entries} map }}"
        ));
    }
    if let Some(expected) = find_prefix_suffix(state, &format!("@recordgeneric:{path}:")) {
        ensure!(
            source == expected
                && !state.contains_key(&format!("@local:{source}"))
                && !state.contains_key(&format!("@localrecord:{source}")),
            "record array {path} requires its original implicit array {expected}"
        );
        return Ok(format!(
            "self.f_{source}.as_ref().ok_or_else(|| String::from({:?}))?.clone()",
            format!("cannot store uninitialized array {source}")
        ));
    }
    if state.contains_key(&format!("@recordarray:{path}")) {
        ensure!(
            state.contains_key(&format!("@sharedarray:{source}"))
                && state.contains_key(&format!("@localmodel:{source}")),
            "record model array {path} requires a shared local model array"
        );
        let group = find_prefix_suffix(state, &format!("@recordarraygroup:{path}:"))
            .context("missing record model array type")?;
        ensure!(
            shared_collection_type(source, state) == Some(group),
            "record model array {path} requires a compatible model array"
        );
        for key in state
            .keys()
            .filter_map(|key| key.strip_prefix(&format!("@modelref:{source}:")))
        {
            ensure!(
                state.contains_key(&format!("@modelref:{path}:{key}")),
                "record model array {path} does not support nested reference {key}"
            );
        }
        return Ok(if state.contains_key(&format!("@optionalarray:{source}")) {
            format!(
                "local_{source}.as_ref().ok_or_else(|| String::from({:?}))?.clone()",
                format!("cannot store null model array {source}")
            )
        } else {
            format!("local_{source}.clone()")
        });
    }
    if state.get(path) == Some(&Type::OptionalRecord) {
        return compile_record_expression(source, path, state, input, inputs, depth + 1);
    }
    let record_type = shape_type(path, state);
    let array = find_prefix_suffix(state, &format!("@fixed:{path}:"))
        .and_then(|length| length.parse::<usize>().ok());
    if record_type.is_some() || array.is_some() {
        if let Some((condition, yes, no)) = record_conditional(source)? {
            let (ty, condition) = compile_expression(condition, state, input, inputs)?;
            let condition = boolean_expression(ty, &condition)?;
            let yes = compile_shape_expression(yes, path, state, input, inputs, depth + 1)?;
            let no = compile_shape_expression(no, path, state, input, inputs, depth + 1)?;
            return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
        }
    }
    if let Some(record_type) = record_type {
        if let Some(movement) = compile_voxel_movement(source, path, state, input, inputs)? {
            return Ok(movement);
        }
        let fields = ordered_object_fields(source)?;
        let members = shape_members(path, state);
        let open_record = state.contains_key(&format!("@openrecord:{path}"));
        let present = fields
            .iter()
            .map(|(member, _)| member.clone())
            .collect::<BTreeSet<_>>();
        let omitted = members
            .difference(&present)
            .cloned()
            .collect::<BTreeSet<_>>();
        let extra = present
            .difference(&members)
            .cloned()
            .collect::<BTreeSet<_>>();
        let required = omitted
            .iter()
            .filter(|member| {
                !state.contains_key(&format!("@omittedscalar:{path}.{member}"))
                    && !state.contains_key(&format!("@omittedrecord:{path}.{member}"))
                    && !state.contains_key(&format!("@omittedemptyarray:{path}.{member}"))
            })
            .cloned()
            .collect::<BTreeSet<_>>();
        ensure!(
            if open_record {
                present.is_subset(&members)
            } else {
                extra.is_empty() && required.is_empty()
            },
            "record {path} has unsupported fields: missing {required:?}, extra {extra:?}"
        );
        let mut values = String::new();
        for (member, expression) in fields {
            let expression = compile_shape_expression(
                &expression,
                &format!("{path}.{member}"),
                state,
                input,
                inputs,
                depth + 1,
            )?;
            values.push_str(&format!("f_{member}: {expression},"));
        }
        for member in members.difference(&present) {
            let expression = if state.contains_key(&format!("@omittedscalar:{path}.{member}"))
                || state.contains_key(&format!("@omittedrecord:{path}.{member}"))
                || state.contains_key(&format!("@omittedemptyarray:{path}.{member}"))
            {
                "None".to_owned()
            } else if open_record && state.contains_key(&format!("@scene_model:{path}"))
                && matches!(member.as_str(), "x" | "y" | "scale" | "visible")
            {
                match member.as_str() {
                    "x" | "y" => "f64::NAN".to_owned(),
                    "scale" => "1.0_f64".to_owned(),
                    "visible" => "true".to_owned(),
                    _ => unreachable!(),
                }
            } else {
                match state.get(&format!("{path}.{member}")) {
                    Some(Type::Bool) => "false".to_owned(),
                    Some(Type::Number) => "0.0_f64".to_owned(),
                    Some(Type::String) => "String::new()".to_owned(),
                    Some(Type::OptionalBool | Type::OptionalNumber | Type::OptionalString) => {
                        "None".to_owned()
                    }
                    _ => bail!("cannot default missing field {path}.{member}"),
                }
            };
            values.push_str(&format!("f_{member}: {expression},"));
        }
        return Ok(format!("{record_type} {{ {values} }}"));
    }
    if let Some(length) = array {
        let inner = source
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .with_context(|| format!("fixed array {path} replacement requires an array literal"))?;
        let items = expression_list(inner)?;
        ensure!(
            items.len() == length,
            "fixed array {path} requires {length} elements"
        );
        let mut values = String::new();
        for (index, item) in items.iter().enumerate() {
            let value = compile_shape_expression(
                item,
                &format!("{path}[{index}]"),
                state,
                input,
                inputs,
                depth + 1,
            )?;
            values.push_str(&format!("{value},"));
        }
        return Ok(format!("({values})"));
    }
    let expected = state.get(path).with_context(|| {
        format!("unsupported replacement field {path}; map replacement is not supported")
    })?;
    let (ty, expression) = compile_expression(source, state, input, inputs)?;
    if state.contains_key(&format!("@addedrecordscalar:{path}"))
        || state.contains_key(&format!("@addedscalar:{path}"))
    {
        let implicit_number = ty == Type::OptionalNumber
            && state.contains_key(&format!("@implicitnumber:{source}"))
            && state.contains_key(&format!("@nestedimplicitnumber:{path}"));
        ensure!(
            ty != Type::Null && (ty.optional() != Some(ty) || implicit_number),
            "optional record field {path} requires a non-null scalar value"
        );
    }
    convert_expression(*expected, ty, expression)
        .with_context(|| format!("type mismatch replacing {path}"))
}

fn record_conditional(source: &str) -> Result<Option<(&str, &str, &str)>> {
    let (mut depth, mut quoted, mut escaped, mut question, mut nested) =
        (0_i32, false, false, None, 0_usize);
    for (index, ch) in source.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '?' if depth == 0 => {
                if question.is_some() {
                    nested += 1;
                } else {
                    question = Some(index);
                }
            }
            ':' if depth == 0 && question.is_some() => {
                if nested > 0 {
                    nested -= 1;
                } else {
                    let question = question.context("missing conditional question")?;
                    return Ok(Some((
                        source[..question].trim(),
                        source[question + 1..index].trim(),
                        source[index + 1..].trim(),
                    )));
                }
            }
            _ => {}
        }
        ensure!(depth >= 0, "invalid nullable record expression");
    }
    ensure!(
        !quoted && depth == 0 && question.is_none(),
        "invalid nullable record expression"
    );
    Ok(None)
}

fn record_literals(
    source: &str,
    result: &mut Vec<BTreeMap<String, String>>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth <= 128,
        "nullable record expression nesting exceeds 128"
    );
    if let Some((_, yes, no)) = record_conditional(source)? {
        record_literals(yes, result, depth + 1)?;
        record_literals(no, result, depth + 1)?;
    } else if source.trim_start().starts_with('{') {
        result.push(object_fields(source)?);
    }
    Ok(())
}

fn compile_record_expression(
    source: &str,
    root: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(
        depth <= 128,
        "nullable record expression nesting exceeds 128"
    );
    let source = source.trim();
    if source == "null" {
        ensure!(
            !state.contains_key(&format!("@omittedrecord:{root}")),
            "new optional record {root} cannot be assigned null"
        );
        return Ok("None".to_owned());
    }
    if let Some((condition, yes, no)) = record_conditional(source)? {
        let (ty, condition) = compile_expression(condition, state, input, inputs)?;
        let condition = boolean_expression(ty, &condition)?;
        let yes = compile_record_expression(yes, root, state, input, inputs, depth + 1)?;
        let no = compile_record_expression(no, root, state, input, inputs, depth + 1)?;
        return Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"));
    }
    if identifier(source) && state.contains_key(&format!("@localrecord:{source}")) {
        if state.contains_key(&format!("@localtransfer:{source}:{root}")) {
            return Ok(format!("Some(local_{source})"));
        }
        bail!("nullable record {root} cannot capture local record {source} by reference");
    }
    let fields = ordered_object_fields(source)?;
    let members = shape_members(root, state);
    let present = fields
        .iter()
        .map(|(member, _)| member.clone())
        .collect::<BTreeSet<_>>();
    ensure!(
        present.is_subset(&members)
            && members
                .difference(&present)
                .all(|member| state.contains_key(&format!("@addedrecordscalar:{root}.{member}"))),
        "nullable record {root} requires exactly its declared fields"
    );
    let mut values = String::new();
    for (member, expression) in fields {
        let expression = compile_shape_expression(
            &expression,
            &format!("{root}.{member}"),
            state,
            input,
            inputs,
            depth + 1,
        )?;
        values.push_str(&format!("f_{member}: {expression},"));
    }
    for member in members.difference(&present) {
        values.push_str(&format!("f_{member}: None,"));
    }
    let type_name = state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@record:{root}:")))
        .context("missing nullable record schema")?;
    Ok(format!("Some({type_name} {{ {values} }})"))
}

fn push_arguments(statement: &str) -> Result<Option<(&str, &str)>> {
    let push = if let Some(args) = statement
        .strip_prefix("array.push(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (root, argument) = args
            .split_once(',')
            .context("array.push requires an array and an element")?;
        Some((root.trim(), argument.trim()))
    } else if let Some((root, argument)) = statement.split_once(".push(") {
        Some((
            root.trim(),
            argument
                .strip_suffix(')')
                .context("invalid push call")?
                .trim(),
        ))
    } else {
        None
    };
    Ok(push)
}

fn compile_string_array(
    expression: &str,
    fixed_two: bool,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let items = expression
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .context("string array fields require an array literal")?;
    let items = expression_list(items)?;
    if fixed_two {
        ensure!(items.len() == 2, "fixed string arrays require two items");
    }
    let values = items
        .iter()
        .map(|item| {
            let (ty, value) = compile_expression(item, state, input, input_names)?;
            ensure!(ty == Type::String, "string arrays can only contain strings");
            Ok(value)
        })
        .collect::<Result<Vec<_>>>()?;
    if fixed_two {
        Ok(format!(
            "GuppieStringArray2 {{ f_0: {}, f_1: {} }}",
            values[0], values[1]
        ))
    } else {
        Ok(format!("vec![{}]", values.join(", ")))
    }
}

fn infer_collection_field_type(
    expressions: &[String],
    state: &BTreeMap<String, Type>,
) -> Result<Type> {
    let scalar_types = expressions
        .iter()
        .map(|expression| {
            compile_expression(expression, state, false, &mut BTreeSet::new()).map(|(ty, _)| ty)
        })
        .collect::<Result<Vec<_>>>();
    if let Ok(types) = scalar_types {
        if let Some(first) = types.first() {
            ensure!(
                types.iter().all(|ty| ty == first),
                "dynamic collection field has inconsistent scalar types"
            );
            return Ok(*first);
        }
    }

    let mut lengths = Vec::new();
    for expression in expressions {
        let inner = expression
            .trim()
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .context("dynamic collection fields must use a consistent scalar or array type")?;
        let items = expression_list(inner)?;
        for item in &items {
            let (ty, _) = compile_expression(item, state, false, &mut BTreeSet::new())?;
            ensure!(
                ty == Type::String,
                "dynamic collection array fields must contain strings"
            );
        }
        lengths.push(items.len());
    }
    Ok(if lengths.iter().all(|length| *length == 2) {
        Type::StringArray2
    } else {
        Type::StringList
    })
}

fn compile_number_array(
    expression: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let items = expression
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .context("numeric array fields require an array literal")?;
    let items = expression_list(items)?;
    ensure!(
        items.len() <= 1024,
        "numeric array field exceeds capacity 1024"
    );
    let values = items
        .iter()
        .map(|item| {
            let (ty, value) = compile_expression(item, state, input, input_names)?;
            ensure!(ty == Type::Number, "numeric arrays can only contain numbers");
            Ok(format!(
                "{{ let value: f64 = {value}; if !value.is_finite() {{ return Err(String::from(\"numeric array field requires finite values\")); }} value }}"
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(format!("vec![{}]", values.join(", ")))
}

fn compile_generic_item(
    root: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut fields = object_fields(argument)
        .with_context(|| format!("while compiling {root} collection object {argument}"))?;
    let prefix = format!("{root}[0].");
    let mut values = Vec::new();
    for (name, ty) in state.iter().filter_map(|(path, ty)| {
        path.strip_prefix(&prefix)
            .filter(|name| !name.contains('.') && !name.contains('['))
            .map(|name| (name, ty))
    }) {
        let expr = if let Some(value) = fields.remove(name) {
            match ty {
                Type::StringArray2 => {
                    compile_string_array(&value, true, state, input, input_names)?
                }
                Type::StringList => compile_string_array(&value, false, state, input, input_names)?,
                Type::NumberList => compile_number_array(&value, state, input, input_names)?,
                _ => {
                    let (actual, expr) = compile_expression(&value, state, input, input_names)?;
                    if state.contains_key(&format!("@implicitoptional:{root}:{name}")) {
                        ensure!(
                            actual != Type::Null && actual.optional() != Some(actual),
                            "optional implicit collection field {root}.{name} requires a non-null scalar"
                        );
                        convert_expression(*ty, actual, expr)
                            .with_context(|| format!("invalid type for {root} field {name}"))?
                    } else if state.contains_key(&format!("@localcollection:{root}")) {
                        convert_expression(*ty, actual, expr)
                            .with_context(|| format!("invalid type for {root} field {name}"))?
                    } else if ty.optional() == Some(actual) && actual != *ty {
                        format!(
                            "({expr}).ok_or_else(|| String::from({:?}))?",
                            format!("null or missing {root} field {name}")
                        )
                    } else {
                        ensure!(actual == *ty, "invalid type for {root}.push {name}");
                        expr
                    }
                }
            }
        } else {
            ensure!(
                (state.contains_key(&format!("@localcollection:{root}"))
                    || state.contains_key(&format!("@implicitoptional:{root}:{name}")))
                    && ty.optional() == Some(*ty),
                "{root}.push requires {name}"
            );
            "None".to_owned()
        };
        values.push(format!("f_{name}: {expr}"));
    }
    ensure!(fields.is_empty(), "unsupported {root}.push property");
    let type_root = shared_collection_type(root, state).unwrap_or(root);
    let item = format!("GuppieDynamic_{type_root} {{ {} }}", values.join(", "));
    if shared_collection_type(root, state).is_some() {
        Ok(format!("std::rc::Rc::new(std::cell::RefCell::new({item}))"))
    } else {
        Ok(item)
    }
}

fn dynamic_statement(
    statement: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let push = push_arguments(statement)?;
    if let Some((root, argument)) = push {
        if !state.contains_key(&format!("@dynamic:{root}")) {
            return Ok(None);
        }
        if state.contains_key(&format!("@implicitcollection:{root}"))
            && !state.contains_key("@implicit-push-guard")
        {
            let mut guarded = state.clone();
            guarded.insert("@implicit-push-guard".to_owned(), Type::Bool);
            let body = dynamic_statement(statement, &guarded, input, input_names)?
                .context("missing guarded implicit model array push")?;
            return Ok(Some(format!("if self.f_{root}.is_some() {{\n{body}}}\n")));
        }
        if state.contains_key(&format!("@recordarray:{root}"))
            && !state.contains_key("@record-array-push-guard")
        {
            let (parent, _) = optional_record_parent(root, state).expect("record array path");
            let mut guarded = state.clone();
            guarded.insert("@record-array-push-guard".to_owned(), Type::Bool);
            let body = dynamic_statement(statement, &guarded, input, input_names)?
                .context("missing guarded record model array push")?;
            return Ok(Some(format!(
                "if {}.is_some() {{\n{body}}}\n",
                field(parent)
            )));
        }
        if state.contains_key(&format!("@optionalarray:{root}"))
            && !state.contains_key("@optional-push-guard")
        {
            let mut guarded = state.clone();
            guarded.insert("@optional-push-guard".to_owned(), Type::Bool);
            let body = dynamic_statement(statement, &guarded, input, input_names)?
                .context("missing guarded model array push")?;
            return Ok(Some(format!("if local_{root}.is_some() {{\n{body}}}\n")));
        }
        if state.contains_key(&format!("@sharedrecord:{argument}")) {
            let source_type = state
                .keys()
                .find_map(|key| key.strip_prefix(&format!("@sharedrecordtype:{argument}:")))
                .context("missing shared local record type")?;
            ensure!(
                shared_collection_type(root, state) == Some(source_type),
                "sharing local records requires a compatible model collection"
            );
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@localcollection:{root}"))
                || state.contains_key(&format!("@recordarray:{root}"))
                || state.contains_key(&format!("@implicitcollection:{root}"))
            {
                ""
            } else {
                "item.borrow_mut().f_presence = 63;\n"
            };
            return Ok(Some(format!(
                "let item = local_{argument}.clone();\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{defaults}{destination}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        if state.contains_key(&format!("@modelstate:{argument}")) {
            ensure!(
                shared_collection_type(root, state) == shared_collection_type(argument, state),
                "model state requires a compatible scene collection"
            );
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@implicitcollection:{root}")) {
                ""
            } else {
                "item.borrow_mut().f_presence = 63;\n"
            };
            return Ok(Some(format!(
                "let item = self.f_{argument}.as_ref().ok_or_else(|| String::from({:?}))?.clone();\n\
                 if {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n\
                 {defaults}{destination}.push(item);\n",
                format!("uninitialized model state {argument}"),
                format!("{root} exceeds capacity 1024")
            )));
        }
        if let Some((source, index)) = collection_element(argument) {
            let target_type = shared_collection_type(root, state)
                .context("sharing elements requires compatible shared collections")?;
            ensure!(
                shared_collection_type(source, state) == Some(target_type),
                "sharing elements requires compatible shared collections"
            );
            let (ty, index) = compile_expression(index, state, input, input_names)?;
            ensure!(ty == Type::Number, "collection index must be numeric");
            let source_access = collection_access(source, state);
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let defaults = if state.contains_key(&format!("@localmodel:{source}"))
                && !state.contains_key(&format!("@localcollection:{root}"))
                && !state.contains_key(&format!("@recordarray:{root}"))
                && !state.contains_key(&format!("@implicitcollection:{root}"))
            {
                "item.borrow_mut().f_presence = 63;\n"
            } else {
                ""
            };
            return Ok(Some(format!(
                "let item = {source_access}[guppie_index({index}, {source_access}.len(), {source:?})?].clone();\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{defaults}{destination}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        if state.contains_key(&format!("@generic:{root}")) {
            let collection = collection_access(root, state);
            let destination = collection_access_mut(root, state);
            let item = compile_generic_item(root, argument, state, input, input_names)?;
            return Ok(Some(format!(
                "let item = {item};\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{destination}.push(item);\n",
                format!("{root} exceeds capacity 1024")
            )));
        }
        let instance = compile_model_item(root, argument, state, input, input_names)
            .with_context(|| format!("compiling {root}.push({argument})"))?;
        let collection = collection_access(root, state);
        let destination = collection_access_mut(root, state);
        return Ok(Some(format!(
            "let item = {instance};\nif {collection}.len() >= 1024 {{ return Err({:?}.into()); }}\n{destination}.push(item);\n",
            format!("{root} exceeds capacity 1024")
        )));
    }
    if let Some(target) = statement.strip_prefix("delete ") {
        if let Some((root, rest)) = target.trim().split_once('[') {
            if state.contains_key(&format!("@dynamic:{root}")) {
                ensure!(
                    !state.contains_key(&format!("@implicitcollection:{root}")),
                    "delete from implicit model arrays is not supported"
                );
                ensure!(
                    !state.contains_key(&format!("@recordarray:{root}")),
                    "mutating a record model array requires a local array alias"
                );
                let collection = collection_access(root, state);
                let destination = collection_access_mut(root, state);
                let index = rest.strip_suffix(']').context("invalid delete index")?;
                let (ty, expr) = compile_expression(index, state, input, input_names)?;
                ensure!(ty == Type::Number, "delete index must be numeric");
                return Ok(Some(format!(
                    "let index = guppie_index({expr}, {collection}.len(), {root:?})?;\n{destination}.remove(index);\n"
                )));
            }
        }
    }
    Ok(None)
}

fn substitute_loop_names(source: &str, bindings: &BTreeMap<String, String>) -> String {
    let mut result = String::new();
    let mut chars = source.chars().peekable();
    let mut quoted = false;
    let mut escaped = false;
    let mut previous = None;
    while let Some(ch) = chars.next() {
        if quoted {
            result.push(ch);
            if ch == '"' && !escaped {
                quoted = false;
            }
            if ch == '\\' && !escaped {
                escaped = true;
            } else {
                escaped = false;
            }
        } else if ch == '"' {
            quoted = true;
            result.push(ch);
        } else if ch.is_ascii_digit() || ch == '.' && chars.peek().is_some_and(char::is_ascii_digit)
        {
            result.push(ch);
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                result.push(chars.next().unwrap());
            }
            if chars.peek().is_some_and(|c| *c == 'e' || *c == 'E') {
                result.push(chars.next().unwrap());
                if chars.peek().is_some_and(|c| *c == '+' || *c == '-') {
                    result.push(chars.next().unwrap());
                }
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    result.push(chars.next().unwrap());
                }
            }
            previous = Some('0');
            continue;
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let mut word = ch.to_string();
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                word.push(chars.next().unwrap());
            }
            if previous != Some('.') {
                result.push_str(bindings.get(&word).unwrap_or(&word));
            } else {
                result.push_str(&word);
            }
            previous = Some('a');
            continue;
        } else {
            result.push(ch);
        }
        if !ch.is_whitespace() {
            previous = Some(ch);
        }
    }
    result
}

fn constant_loop_number(source: &str, state: &BTreeMap<String, Type>) -> Result<f64> {
    let value = source.trim();
    let length = value
        .strip_suffix(".length")
        .or_else(|| value.strip_prefix("len(").and_then(|v| v.strip_suffix(')')))
        .and_then(|root| {
            if state.contains_key(&format!("@dynamic:{root}"))
                || state.contains_key(&format!("@omittedemptyarray:{root}"))
            {
                None
            } else {
                array_length(root, state)
            }
        });
    let number: f64 = length
        .as_deref()
        .unwrap_or(value)
        .trim_end_matches("_f64")
        .parse()
        .context("native range bounds must be numeric literals or fixed array lengths")?;
    ensure!(number.is_finite(), "range bounds must be finite");
    Ok(number)
}

/// Compile one logic section and imported standalone actions to self-contained Rust.
/// The returned source declares `State` and one `a_<action>` method per action.
pub fn compile(doc: &RuneDocument, name: &str) -> Result<String> {
    Ok(compile_metadata(doc, name)?.source)
}

#[derive(Default)]
pub struct CompiledLogic {
    pub source: String,
    pub checked: bool,
    pub external_action_parameters: BTreeMap<String, Vec<ExternalActionParameter>>,
    pub shared_records: BTreeSet<String>,
    pub state: BTreeMap<String, Type>,
    pub map_types: BTreeMap<String, Type>,
    pub fixed_arrays: BTreeMap<String, usize>,
    pub nested_string_arrays: BTreeSet<String>,
    pub nested_record_arrays: BTreeMap<String, BTreeMap<String, Type>>,
    pub nested_record_sources: BTreeMap<String, String>,
    pub nested_record_enums: BTreeMap<String, String>,
    pub nullable_records: BTreeMap<String, BTreeMap<String, Type>>,
    pub captured_record_fields: BTreeSet<String>,
    pub host_records: BTreeSet<String>,
    pub implicit_model_states: BTreeSet<String>,
    pub implicit_model_collections: BTreeSet<String>,
    pub implicit_flat_records: BTreeSet<String>,
    pub implicit_numbers: BTreeSet<String>,
    pub implicit_scalar_defaults: BTreeMap<String, serde_json::Value>,
    pub implicit_generic_collections: BTreeSet<String>,
    pub record_fields: BTreeMap<String, BTreeSet<String>>,
    pub open_model_records: BTreeSet<String>,
    pub omitted_scalar_fields: BTreeSet<String>,
    pub omitted_record_fields: BTreeSet<String>,
    pub omitted_empty_arrays: BTreeSet<String>,
    pub record_model_arrays: BTreeSet<String>,
    pub model_reference_arrays: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    pub voxel_worlds: BTreeSet<String>,
    pub uses_side_levels: bool,
    pub sound_names: BTreeSet<String>,
    /// Literal structured initial state, keyed by its top-level state name.
    pub structured: BTreeMap<String, serde_json::Value>,
    pub dynamic_collections: BTreeSet<String>,
    pub generic_collections: BTreeMap<String, BTreeMap<String, Type>>,
    pub shared_collections: BTreeSet<String>,
    pub checked_arrays: BTreeSet<String>,
    pub actions: BTreeMap<String, Vec<String>>,
    pub inputs: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalActionParameter {
    Scalar(Type),
    FlatRecord(BTreeMap<String, Type>),
}

impl CompiledLogic {
    pub(super) fn state_field(&self, path: &str) -> String {
        if let Some((root, member)) = path.split_once('.') {
            if self.shared_records.contains(root) {
                return format!(
                    "self.f_{root}.borrow(){}",
                    field(member).trim_start_matches("self")
                );
            }
        }
        field(path)
    }
}

fn compile_external_scalar_action(
    name: &str,
    action: &ActionDefinition,
    state: &mut BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    sounds: &BTreeSet<String>,
    music: &BTreeSet<String>,
) -> Result<Option<(Vec<Type>, String, BTreeSet<String>, BTreeSet<String>)>> {
    let parameter_names = &action.params;
    ensure!(
        !parameter_names.is_empty(),
        "external scalar actions require parameters"
    );
    ensure!(
        parameter_names.len() <= 6,
        "external scalar actions support at most six parameters"
    );
    ensure!(
        !parameter_names.iter().any(|param| {
            !state_identifier(param)
                || state.contains_key(param)
                || state.keys().any(|key| {
                    key.starts_with(&format!("{param}.")) || key.starts_with(&format!("{param}["))
                })
        }),
        "external action parameters cannot shadow state"
    );

    fn has_record_member_access(steps: &[ActionStep], param: &str) -> bool {
        let scan_expr = |expr: &str| {
            tokenize(expr).is_ok_and(|tokens| {
                tokens.windows(3).any(|window| {
                    matches!(
                        window,
                        [Token::Name(base), Token::Symbol(dot), Token::Name(member)]
                            if base == param && dot == "." && member != "length"
                    )
                })
            })
        };
        steps.iter().any(|step| match step {
            ActionStep::Statement(raw) => scan_expr(raw),
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                scan_expr(condition)
                    || has_record_member_access(steps, param)
                    || else_branches.iter().any(|branch| {
                        scan_expr(&branch.condition)
                            || has_record_member_access(&branch.steps, param)
                    })
                    || has_record_member_access(else_steps, param)
            }
            ActionStep::ForLoop {
                collection, steps, ..
            } => scan_expr(collection) || has_record_member_access(steps, param),
            ActionStep::Match { expression, cases } => {
                scan_expr(expression)
                    || cases.iter().any(|case| {
                        scan_expr(&case.pattern) || has_record_member_access(&case.steps, param)
                    })
            }
        })
    }
    if parameter_names
        .iter()
        .any(|param| has_record_member_access(&action.steps, param))
    {
        bail!("external scalar action parameter is accessed as a record");
    }

    let candidates = [Type::Bool, Type::Number, Type::String];
    let combinations = 3_usize
        .checked_pow(parameter_names.len() as u32)
        .context("external action parameter inference overflow")?;
    let mut match_result = None;
    let mut diagnostics = Vec::new();
    for mut combination in 0..combinations {
        let parameter_types = parameter_names
            .iter()
            .map(|_| {
                let ty = candidates[combination % candidates.len()];
                combination /= candidates.len();
                ty
            })
            .collect::<Vec<_>>();
        let mut action_state = StateGuard::new(state);
        for (param, ty) in parameter_names.iter().zip(&parameter_types) {
            action_state.insert(param.clone(), *ty);
            action_state.insert(format!("@local:{param}"), *ty);
        }
        action_state.insert(format!("@action:{name}"), Type::Bool);
        let mut calls = BTreeSet::new();
        let mut input_names = BTreeSet::new();
        let mut budget = 0;
        let body = match compile_steps(
            &action.steps,
            action_state.inner_mut(),
            actions,
            sounds,
            music,
            false,
            &mut calls,
            &mut input_names,
            &BTreeMap::new(),
            false,
            &mut budget,
        ) {
            Ok(body) => body,
            Err(error) => {
                if diagnostics.len() < 9 {
                    diagnostics.push(format!("{parameter_types:?}: {error:#}"));
                }
                continue;
            }
        };
        if match_result.is_some() {
            bail!("external action parameter types are ambiguous");
        }
        match_result = Some((parameter_types, body, calls, input_names));
    }
    if match_result.is_none() {
        bail!(
            "no scalar parameter types matched ({})",
            diagnostics.join("; ")
        );
    }
    Ok(match_result)
}

fn compile_external_record_action(
    name: &str,
    action: &ActionDefinition,
    state: &mut BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    sounds: &BTreeSet<String>,
    music: &BTreeSet<String>,
) -> Result<Option<(BTreeMap<String, Type>, String, BTreeSet<String>)>> {
    ensure!(
        action.params.len() == 1,
        "external record actions require one parameter"
    );
    let param = &action.params[0];
    ensure!(
        state_identifier(param)
            && !state.contains_key(param)
            && !state.keys().any(|key| {
                key.starts_with(&format!("{param}.")) || key.starts_with(&format!("{param}["))
            }),
        "external action record parameter cannot shadow state"
    );
    ensure!(
        !mutates_name(&action.steps, param),
        "external record action parameters are read-only"
    );

    fn scan(source: &str, param: &str, fields: &mut BTreeSet<String>) -> Result<()> {
        let expression = assignment(source)
            .map(|(_, _, expression)| expression)
            .unwrap_or(source);
        let tokens = tokenize(expression)?;
        for window in tokens.windows(3) {
            if let [Token::Name(root), Token::Symbol(dot), Token::Name(field)] = window {
                if root == param && dot == "." {
                    fields.insert(field.clone());
                }
            }
        }
        Ok(())
    }

    fn collect(steps: &[ActionStep], param: &str, fields: &mut BTreeSet<String>) -> Result<()> {
        for step in steps {
            match step {
                ActionStep::Statement(source) => scan(source, param, fields)?,
                ActionStep::Conditional {
                    condition,
                    steps,
                    else_branches,
                    else_steps,
                } => {
                    scan(condition, param, fields)?;
                    collect(steps, param, fields)?;
                    for branch in else_branches {
                        scan(&branch.condition, param, fields)?;
                        collect(&branch.steps, param, fields)?;
                    }
                    collect(else_steps, param, fields)?;
                }
                ActionStep::ForLoop {
                    collection, steps, ..
                } => {
                    scan(collection, param, fields)?;
                    collect(steps, param, fields)?;
                }
                ActionStep::Match { expression, cases } => {
                    scan(expression, param, fields)?;
                    for case in cases {
                        scan(&case.pattern, param, fields)?;
                        collect(&case.steps, param, fields)?;
                    }
                }
            }
        }
        Ok(())
    }

    let mut fields = BTreeSet::new();
    collect(&action.steps, param, &mut fields)?;
    ensure!(
        !fields.is_empty(),
        "external record action must read at least one flat scalar field"
    );
    ensure!(
        fields.len() <= 6,
        "external flat-record actions support at most six fields"
    );

    let candidates = [
        Type::OptionalBool,
        Type::OptionalNumber,
        Type::OptionalString,
    ];
    let combinations = 3_usize
        .checked_pow(fields.len() as u32)
        .context("external record field inference overflow")?;
    let field_names = fields.into_iter().collect::<Vec<_>>();
    let mut match_result = None;
    let mut diagnostics = Vec::new();
    for mut combination in 0..combinations {
        let mut field_types = BTreeMap::new();
        for field in &field_names {
            field_types.insert(field.clone(), candidates[combination % candidates.len()]);
            combination /= candidates.len();
        }
        let mut action_state = StateGuard::new(state);
        action_state.insert(param.clone(), Type::OptionalRecord);
        action_state.insert(format!("@local:{param}"), Type::OptionalRecord);
        action_state.insert(format!("@localrecord:{param}"), Type::Bool);
        for (field, ty) in &field_types {
            action_state.insert(format!("{param}.{field}"), *ty);
        }
        action_state.insert(format!("@action:{name}"), Type::Bool);
        let mut calls = BTreeSet::new();
        let mut input_names = BTreeSet::new();
        let mut budget = 0;
        let body = match compile_steps(
            &action.steps,
            action_state.inner_mut(),
            actions,
            sounds,
            music,
            false,
            &mut calls,
            &mut input_names,
            &BTreeMap::new(),
            false,
            &mut budget,
        ) {
            Ok(body) => body,
            Err(error) => {
                if diagnostics.len() < 9 {
                    diagnostics.push(format!("{field_types:?}: {error:#}"));
                }
                continue;
            }
        };
        if match_result.is_some() {
            bail!("external record field types are ambiguous");
        }
        match_result = Some((field_types, body, calls));
    }
    if match_result.is_none() {
        bail!(
            "no flat scalar record field types matched ({})",
            diagnostics.join("; ")
        );
    }
    Ok(match_result)
}

pub fn compile_metadata(doc: &RuneDocument, name: &str) -> Result<CompiledLogic> {
    compile_metadata_with_source(doc, name, true)
}

pub fn compile_metadata_only(doc: &RuneDocument, name: &str) -> Result<CompiledLogic> {
    compile_metadata_with_source(doc, name, false)
}

pub(super) fn parse_game_logic(doc: &RuneDocument, name: &str) -> Result<LogicDefinition> {
    ensure!(identifier(name), "invalid logic name");
    let mut logics: HashMap<String, LogicDefinition> = HashMap::new();
    for section in doc
        .sections
        .iter()
        .filter(|s| s.path.first().is_some_and(|p| p == "Logic"))
    {
        ensure!(
            section.path.len() == 2 && identifier(&section.path[1]),
            "invalid @Logic name"
        );
        ensure!(
            section.kv.is_empty() && section.records.is_empty(),
            "native @Logic supports only state and action blocks"
        );
        for key in section.series.keys() {
            ensure!(
                key == "state" || key.starts_with("action "),
                "unsupported native @Logic block {key}"
            );
        }
        let mut state_names = BTreeSet::new();
        if let Some(items) = section.series.get("state") {
            for item in items {
                let line = item
                    .as_str()
                    .context("native state entries must be assignments")?
                    .trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let (name, value) = line
                    .split_once('=')
                    .context("native state entries must be single-line assignments")?;
                let name = name.trim();
                ensure!(
                    state_identifier(name) && !value.trim().is_empty(),
                    "invalid native state declaration {line}"
                );
                ensure!(
                    state_names.insert(name.to_owned()),
                    "duplicate native state {name}"
                );
            }
        }
        let logic = parse_logic_section(section).map_err(|e| anyhow::anyhow!("{e}"))?;
        ensure!(
            state_names.len() == logic.state.len()
                && state_names
                    .iter()
                    .all(|name| logic.state.contains_key(name)),
            "invalid native state block"
        );
        let inline_actions = section
            .series
            .keys()
            .filter(|key| key.starts_with("action "))
            .count();
        ensure!(
            logic.actions.len() == inline_actions,
            "invalid or duplicate inline action declaration"
        );
        if let Some(existing) = logics.get_mut(&section.path[1]) {
            for (name, value) in logic.state {
                ensure!(
                    existing.state.insert(name.clone(), value).is_none(),
                    "duplicate native state {name}"
                );
            }
            for (name, action) in logic.actions {
                ensure!(
                    existing.actions.insert(name.clone(), action).is_none(),
                    "duplicate native action {name}"
                );
            }
        } else {
            logics.insert(section.path[1].clone(), logic);
        }
    }
    attach_action_sections(doc, &mut logics).map_err(|e| anyhow::anyhow!("{e}"))?;
    let logic: LogicDefinition = logics
        .remove(name)
        .with_context(|| format!("missing @Logic/{name}"))?;
    ensure!(
        logic.locals.is_empty()
            && logic.derived.is_empty()
            && logic.computed.is_empty()
            && logic.watchers.is_empty()
            && logic.helpers.is_empty()
            && logic.keys.is_empty()
            && logic.timer.is_none(),
        "native Guppie logic only supports state and actions"
    );
    Ok(logic)
}

fn compile_metadata_with_source(
    doc: &RuneDocument,
    name: &str,
    emit_source: bool,
) -> Result<CompiledLogic> {
    ensure!(identifier(name), "invalid logic name");
    let (sound_definitions, music_definitions) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
    let sounds = sound_definitions.keys().cloned().collect::<BTreeSet<_>>();
    let music = music_definitions.keys().cloned().collect::<BTreeSet<_>>();
    let logic = parse_game_logic(doc, name)?;
    let mut side_level_locals = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        let mut locals = BTreeSet::new();
        find_side_level_locals(&action.steps, &mut locals);
        if !locals.is_empty() {
            side_level_locals.insert(action_name.clone(), locals);
        }
    }
    let host_records = host_record_roots(&logic, &side_level_locals);
    let shared_record_groups = shared_state_record_groups(&logic, &host_records)?;
    let shared_records = shared_record_groups
        .keys()
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut state = BTreeMap::new();
    for (name, group) in &shared_record_groups {
        state.insert(format!("@sharedstate:{name}"), Type::Bool);
        state.insert(format!("@sharedgroup:{name}:{group}"), Type::Bool);
    }
    let mut initial = BTreeMap::new();
    let mut root_types = BTreeMap::new();
    let mut structured = BTreeMap::new();
    let mut definitions = String::new();
    let mut next_type = 0;
    let mut scene_paths = BTreeSet::new();
    for section in doc.sections.iter().filter(|section| {
        section.path.first().is_some_and(|kind| kind == "Scene")
            && section.kv.get("logic").and_then(|v| v.as_str()) == Some(name)
    }) {
        if let Some(value) = section.kv.get("things") {
            match value {
                crate::rune_ast::Value::List(items) => {
                    for item in items {
                        if let Some(path) = item.as_str() {
                            scene_paths.insert(path.to_owned());
                        }
                    }
                }
                crate::rune_ast::Value::String(raw) => {
                    if let Ok(paths) = serde_json::from_str::<Vec<String>>(raw) {
                        scene_paths.extend(paths);
                    }
                }
                _ => {}
            }
        }
    }
    let mut dynamic_collections = BTreeSet::new();
    let mut generic_collections = BTreeMap::new();
    let mut pending_collections = Vec::new();
    let mut pending_nullable = Vec::new();
    let mut implicit_model_candidates = BTreeSet::new();
    let mut references = BTreeMap::new();
    let mut assigned = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        let mut names = BTreeSet::new();
        let mut writes = BTreeMap::new();
        let mut locals = action.params.iter().cloned().collect();
        collect_action_names(&action.steps, &mut locals, &mut names, &mut writes)?;
        for (root, values) in &writes {
            if !logic.state.contains_key(root)
                && values
                    .iter()
                    .any(|value| value.trim_start().starts_with('{'))
            {
                implicit_model_candidates.insert(root.clone());
            }
        }
        references.insert(action_name.clone(), names);
        assigned.insert(action_name.clone(), writes);
    }
    implicit_model_candidates.retain(|root| {
        references
            .iter()
            .any(|(action, names)| names.contains(root) && !assigned[action].contains_key(root))
    });
    let scene_model_collections: BTreeSet<String> = scene_paths
        .iter()
        .filter(|root| {
            logic
                .state
                .get(*root)
                .is_some_and(|value| value.trim() == "[]")
        })
        .cloned()
        .collect();
    let parameters = logic
        .actions
        .values()
        .flat_map(|action| action.params.iter().cloned())
        .collect::<BTreeSet<_>>();
    let implicit_array_candidates = assigned
        .values()
        .flat_map(BTreeMap::iter)
        .filter(|(root, values)| {
            !logic.state.contains_key(*root)
                && !parameters.contains(*root)
                && values.iter().any(|value| {
                    value
                        .trim()
                        .strip_prefix('[')
                        .and_then(|inner| inner.strip_suffix(']'))
                        .and_then(|inner| expression_list(inner).ok())
                        .is_some_and(|items| {
                            items.is_empty() || items[0].trim_start().starts_with('{')
                        })
                })
                && references.values().any(|names| names.contains(*root))
        })
        .map(|(root, _)| root.clone())
        .collect::<BTreeSet<_>>();
    let array_candidates = scene_model_collections
        .union(&implicit_array_candidates)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut array_links = BTreeSet::new();
    for action in logic.actions.values() {
        find_shared_collection_links(&action.steps, &array_candidates, &mut array_links, None)?;
        let mut records = BTreeMap::new();
        find_local_model_record_links(
            &action.steps,
            &array_candidates,
            &BTreeSet::new(),
            &mut records,
        )?;
        for targets in records.values() {
            if let Some(first) = targets.first() {
                for target in targets {
                    array_links.insert((first.clone(), target.clone()));
                }
            }
        }
    }
    let mut connected = scene_model_collections.clone();
    loop {
        let before = connected.len();
        for (left, right) in &array_links {
            if connected.contains(left) || connected.contains(right) {
                connected.insert(left.clone());
                connected.insert(right.clone());
            }
        }
        if connected.len() == before {
            break;
        }
    }
    let implicit_model_collections = implicit_array_candidates
        .intersection(&connected)
        .cloned()
        .collect::<BTreeSet<_>>();
    array_links.retain(|(left, right)| connected.contains(left) && connected.contains(right));
    let mut implicit_generic_collections = BTreeSet::new();
    for root in implicit_array_candidates.difference(&implicit_model_collections) {
        let mut items = Vec::new();
        for action in logic.actions.values() {
            find_collection_items(&action.steps, root, true, &mut items)?;
        }
        if !items.is_empty() {
            state.insert(format!("@implicitcollection:{root}"), Type::Bool);
            pending_collections.push(root.clone());
            implicit_generic_collections.insert(root.clone());
        }
    }
    for root in &implicit_model_collections {
        state.insert(format!("@implicitcollection:{root}"), Type::Bool);
        state.insert(format!("@dynamic:{root}"), Type::Bool);
        state.insert(format!("@localmodel:{root}"), Type::Bool);
        state.insert(format!("{root}.length"), Type::Number);
        for (field, ty) in [
            ("x", Type::Number),
            ("y", Type::Number),
            ("model", Type::String),
            ("z", Type::OptionalNumber),
            ("angle", Type::OptionalNumber),
            ("pitch", Type::OptionalNumber),
            ("scale", Type::OptionalNumber),
            ("visible", Type::OptionalBool),
            ("dissolve", Type::OptionalNumber),
        ] {
            state.insert(format!("{root}[0].{field}"), ty);
        }
        root_types.insert(
            root.clone(),
            "Option<Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>>".to_owned(),
        );
        initial.insert(root.clone(), "None".to_owned());
        dynamic_collections.insert(root.clone());
    }
    let mut implicit_model_links = BTreeMap::new();
    for action in logic.actions.values() {
        find_state_model_pushes(
            &action.steps,
            &scene_model_collections,
            &implicit_model_candidates,
            &mut implicit_model_links,
        )?;
    }
    for root in implicit_model_links.keys() {
        state.insert(root.clone(), Type::OptionalRecord);
        state.insert(format!("@modelstate:{root}"), Type::Bool);
        for (field, ty) in [
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
            ("model", Type::String),
            ("angle", Type::Number),
            ("pitch", Type::Number),
            ("scale", Type::Number),
            ("visible", Type::Bool),
            ("dissolve", Type::Number),
        ] {
            state.insert(format!("{root}.{field}"), ty);
        }
        root_types.insert(
            root.clone(),
            "Option<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>".to_owned(),
        );
        initial.insert(root.clone(), "None".to_owned());
    }
    let implicit_flat_records = implicit_model_candidates
        .iter()
        .filter(|root| !implicit_model_links.contains_key(*root) && !parameters.contains(*root))
        .filter(|root| {
            let values = assigned
                .values()
                .filter_map(|writes| writes.get(*root))
                .flatten();
            values.into_iter().all(|value| {
                object_fields(value).is_ok_and(|fields| {
                    !fields.is_empty()
                        && !fields.contains_key("model")
                        && fields.values().all(|value| {
                            !value.trim_start().starts_with(['{', '[']) && value.trim() != "null"
                        })
                })
            })
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    for (root, values) in assigned.values().flat_map(BTreeMap::iter) {
        if !implicit_flat_records.contains(root)
            && !logic
                .state
                .get(root)
                .is_some_and(|value| value.trim() == "null")
        {
            continue;
        }
        for value in values {
            let Ok(fields) = object_fields(value) else {
                continue;
            };
            for (member, expression) in fields {
                let source = expression.trim();
                if implicit_generic_collections.contains(source) {
                    let path = format!("{root}.{member}");
                    let prefix = format!("@recordgeneric:{path}:");
                    ensure!(
                        !state.keys().any(|key| {
                            key.starts_with(&prefix) && key != &format!("{prefix}{source}")
                        }),
                        "record array {path} requires one implicit array source"
                    );
                    state.insert(format!("{prefix}{source}"), Type::Bool);
                    state.insert(format!("@implicitsharedarray:{source}"), Type::Bool);
                }
            }
        }
    }
    for (root, value) in &logic.state {
        if shared_records.contains(root) {
            continue;
        }
        let Ok(serde_json::Value::Object(fields)) =
            serde_json::from_str::<serde_json::Value>(value)
        else {
            continue;
        };
        for (member, initial_value) in fields {
            if !initial_value.as_array().is_some_and(Vec::is_empty) {
                continue;
            }
            let path = format!("{root}.{member}");
            for action in logic.actions.values() {
                let mut expressions = Vec::new();
                find_state_assignments(&action.steps, &path, &mut expressions);
                let mut replacements = Vec::new();
                find_state_assignments(&action.steps, root, &mut replacements);
                for replacement in replacements {
                    let mut records = Vec::new();
                    record_literals(&replacement, &mut records, 0)?;
                    expressions.extend(
                        records
                            .into_iter()
                            .filter_map(|mut record| record.remove(&member)),
                    );
                }
                for expression in expressions {
                    let source = expression.trim();
                    if implicit_generic_collections.contains(source) {
                        let prefix = format!("@nestedrecordsource:{path}:");
                        ensure!(
                            !state.keys().any(|key| key.starts_with(&prefix)
                                && key != &format!("{prefix}{source}")),
                            "record array {path} requires one implicit array source"
                        );
                        state.insert(format!("{prefix}{source}"), Type::Bool);
                        state.insert(format!("@implicitsharedarray:{source}"), Type::Bool);
                    }
                }
            }
        }
    }
    for root in &implicit_flat_records {
        state.insert(format!("@implicitrecord:{root}"), Type::Bool);
        pending_nullable.push(root.clone());
    }
    let early_model_collections = scene_model_collections
        .union(&implicit_model_collections)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut early_model_links = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        early_model_links.insert(
            action_name.clone(),
            local_model_collection_links(
                &action.steps,
                &early_model_collections,
                &early_model_collections,
            )?,
        );
    }
    let mut record_array_origins: BTreeMap<String, BTreeSet<(String, String, String)>> =
        BTreeMap::new();
    let mut state_entries = logic.state.iter().collect::<Vec<_>>();
    state_entries.sort_by_key(|(name, value)| (value.trim_start().starts_with(['{', '[']), *name));
    let mut voxel_worlds = BTreeSet::new();
    for (root, values) in assigned.values().flat_map(BTreeMap::iter) {
        if !logic.state.contains_key(root)
            && values
                .iter()
                .any(|value| value.trim().starts_with("voxel_world("))
        {
            voxel_worlds.insert(root.clone());
            state.insert(root.clone(), Type::OptionalVoxelWorld);
            root_types.insert(
                root.clone(),
                Type::OptionalVoxelWorld.rust_type().to_owned(),
            );
            initial.insert(root.clone(), "None".to_owned());
            structured.insert(root.clone(), serde_json::Value::Null);
        }
    }
    for (name, value) in &state_entries {
        if value.trim() != "null" {
            continue;
        }
        let mut assignments = Vec::new();
        for action in logic.actions.values() {
            find_state_assignments(&action.steps, name, &mut assignments);
        }
        if assignments
            .iter()
            .any(|value| value.trim().starts_with("voxel_world("))
        {
            voxel_worlds.insert((*name).clone());
        }
    }
    let mut implicit_state_inferred = false;
    for (name, value) in state_entries {
        ensure!(state_identifier(name), "invalid state name {name}");
        if !implicit_state_inferred && value.trim_start().starts_with(['{', '[']) {
            infer_implicit_scalar_state(&logic, &mut state, &mut root_types, &mut initial)?;
            implicit_state_inferred = true;
        }
        if host_records.contains(name) {
            let parsed: serde_json::Value = serde_json::from_str(value)
                .with_context(|| format!("initial host record {name} must be a JSON literal"))?;
            if !parsed.is_null() {
                let fields = parsed
                    .as_object()
                    .context("initial host record must be an object")?;
                ensure!(
                    fields.iter().all(|(key, value)| {
                        identifier(key)
                            && (value.is_null()
                                || value.is_boolean()
                                || value.is_number()
                                || value.is_string())
                    }),
                    "initial host record {name} requires flat scalar fields"
                );
            }
            structured.insert(name.clone(), parsed);
            continue;
        }
        if value.trim() == "null" {
            if voxel_worlds.contains(name) {
                state.insert(name.clone(), Type::OptionalVoxelWorld);
                root_types.insert(
                    name.clone(),
                    Type::OptionalVoxelWorld.rust_type().to_owned(),
                );
                initial.insert(name.clone(), "None".to_owned());
                structured.insert(name.clone(), serde_json::Value::Null);
                continue;
            }
            pending_nullable.push(name.clone());
            continue;
        }
        if value.trim_start().starts_with(['{', '[']) {
            let mut parsed: serde_json::Value = serde_json::from_str(value)
                .with_context(|| format!("initial state {name} must be a JSON literal"))?;
            let original = parsed.clone();
            let mut synthetic_schema = false;
            if parsed.is_object() && has_model_record_literal(name, &parsed, &logic.actions)? {
                ensure!(
                    !shared_records.contains(name),
                    "shared state records with model fields are not yet supported"
                );
                parsed = expand_scene_record_schema(name, parsed, &logic.actions, &mut state)?;
                state.insert(format!("@openrecord:{name}"), Type::Bool);
                if scene_paths.contains(name) {
                    state.insert(format!("@scene_model:{name}"), Type::Bool);
                }
                synthetic_schema = parsed != original;
            } else if parsed.is_object() && !shared_records.contains(name) {
                mark_omitted_scalar_fields(name, &parsed, &logic.actions, &mut state)?;
                infer_added_record_fields(
                    name,
                    &mut parsed,
                    &logic.actions,
                    &mut state,
                    &early_model_links,
                    &mut record_array_origins,
                )?;
                infer_initial_empty_record_arrays(name, &mut parsed, &logic.actions, &mut state)?;
                synthetic_schema = parsed != original;
            }
            if parsed.as_array().is_some_and(Vec::is_empty) && scene_paths.contains(name) {
                dynamic_collections.insert(name.clone());
                state.insert(format!("@dynamic:{name}"), Type::Bool);
                state.insert(format!("{name}.length"), Type::Number);
                for index in 0..1 {
                    for (field, ty) in [
                        ("x", Type::Number),
                        ("y", Type::Number),
                        ("z", Type::Number),
                        ("angle", Type::Number),
                        ("pitch", Type::Number),
                        ("scale", Type::Number),
                        ("visible", Type::Bool),
                        ("dissolve", Type::Number),
                        ("model", Type::String),
                        ("base", Type::Number),
                        ("kind", Type::String),
                        ("active", Type::Bool),
                    ] {
                        state.insert(format!("{name}[{index}].{field}"), ty);
                    }
                }
                root_types.insert(name.clone(), "Vec<GuppieModelInstance>".to_owned());
                initial.insert(name.clone(), "Vec::new()".to_owned());
                structured.insert(name.clone(), parsed);
                continue;
            }
            if parsed.as_array().is_some_and(Vec::is_empty) {
                pending_collections.push(name.clone());
                structured.insert(name.clone(), parsed);
                continue;
            }
            let (rust_type, mut expr) = compile_structured(
                &parsed,
                name,
                0,
                &mut state,
                &mut definitions,
                &mut next_type,
                &logic.actions,
            )
            .with_context(|| format!("initial state {name}"))?;
            if synthetic_schema && state.contains_key(&format!("@scene_model:{name}")) {
                expr = compile_shape_expression(
                    &original.to_string(),
                    name,
                    &state,
                    false,
                    &mut BTreeSet::new(),
                    0,
                )
                .with_context(|| format!("initial model state {name}"))?;
            }
            if shared_records.contains(name) {
                root_types.insert(
                    name.clone(),
                    format!("std::rc::Rc<std::cell::RefCell<{rust_type}>>"),
                );
                initial.insert(
                    name.clone(),
                    format!("std::rc::Rc::new(std::cell::RefCell::new({expr}))"),
                );
            } else {
                root_types.insert(name.clone(), rust_type);
                initial.insert(name.clone(), expr);
            }
            structured.insert(
                name.clone(),
                if synthetic_schema { original } else { parsed },
            );
            continue;
        }
        let (ty, expr) = compile_expression(value, &BTreeMap::new(), false, &mut BTreeSet::new())
            .with_context(|| format!("initial state {name}"))?;
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(name.clone(), ty);
        root_types.insert(name.clone(), ty.rust_type().to_owned());
        initial.insert(name.clone(), expr);
    }
    if !implicit_state_inferred {
        infer_implicit_scalar_state(&logic, &mut state, &mut root_types, &mut initial)?;
    }
    let candidates_for_inference = pending_collections
        .iter()
        .cloned()
        .chain(dynamic_collections.iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut inference_links = BTreeMap::new();
    for (action_name, action) in &logic.actions {
        inference_links.insert(
            action_name.clone(),
            local_model_collection_links(
                &action.steps,
                &candidates_for_inference,
                &dynamic_collections,
            )?,
        );
    }
    let has_side_levels = !side_level_locals.is_empty();
    let side_maps_json = if has_side_levels {
        native_sidemaps::compile(doc)?;
        Some(serde_json::to_string(&native_sidemaps::compile_values(
            doc,
        )?)?)
    } else {
        None
    };
    if has_side_levels {
        state.insert("@sidelevel".to_owned(), Type::Bool);
    }
    if !host_records.is_empty() {
        let mut schema = side_level_collection_schema("entities")
            .expect("SideLevel entity schema")
            .into_iter()
            .map(|(name, ty)| (name, ty.optional().expect("scalar field")))
            .collect::<BTreeMap<_, _>>();
        for name in &host_records {
            if let Some(fields) = structured[name].as_object() {
                for (member, value) in fields {
                    let ty = if value.is_boolean() {
                        Some(Type::OptionalBool)
                    } else if value.is_number() {
                        Some(Type::OptionalNumber)
                    } else if value.is_string() {
                        Some(Type::OptionalString)
                    } else {
                        None
                    };
                    if let Some(ty) = ty {
                        if let Some(previous) = schema.insert(member.clone(), ty) {
                            ensure!(
                                previous == ty,
                                "incompatible host record field {name}.{member}"
                            );
                        }
                    }
                }
            }
        }
        let mut writes = Vec::new();
        for action in logic.actions.values() {
            find_record_field_assignments(&action.steps, &host_records, &mut writes);
            for name in &host_records {
                let mut assignments = Vec::new();
                find_state_assignments(&action.steps, name, &mut assignments);
                for expression in assignments {
                    let mut literals = Vec::new();
                    record_literals(&expression, &mut literals, 0)?;
                    for literal in literals {
                        writes.extend(literal);
                    }
                }
            }
        }
        for (member, expression) in writes {
            if schema.contains_key(&member) {
                continue;
            }
            if let Ok((ty, _)) =
                compile_expression(&expression, &state, false, &mut BTreeSet::new())
            {
                if let Some(ty) = ty.optional() {
                    schema.insert(member, ty);
                }
            }
        }
        for name in &host_records {
            state.insert(format!("@hostrecord:{name}"), Type::Bool);
            state.insert(name.clone(), Type::OptionalRecord);
            root_types.insert(
                name.clone(),
                "Option<shared_record::SharedRecord>".to_owned(),
            );
            let initial_value = &structured[name];
            let expression = if initial_value.is_null() {
                "None".to_owned()
            } else {
                let json = serde_json::to_string(initial_value)?;
                format!(
                    "Some(shared_record::SharedRecord::from_json(serde_json::from_str({json:?}).expect(\"validated initial host record\")).expect(\"validated initial host record\"))"
                )
            };
            initial.insert(name.clone(), expression);
            for (member, ty) in &schema {
                state.insert(format!("{name}.{member}"), *ty);
            }
        }
    }
    loop {
        let mut changed = false;
        for name in &pending_nullable {
            let mut assignments = Vec::new();
            for (action_name, action) in &logic.actions {
                let mut action_assignments = Vec::new();
                find_state_assignments(&action.steps, name, &mut action_assignments);
                if let Some(locals) = side_level_locals.get(action_name) {
                    if action_assignments.iter().any(|value| {
                        value.trim().split_once('.').is_some_and(|(root, member)| {
                            locals.contains(root) && member == "world"
                        })
                    }) {
                        if voxel_worlds.insert(name.clone()) {
                            changed = true;
                        }
                    }
                }
                assignments.extend(action_assignments);
            }
            if assignments.iter().any(|value| {
                let value = value.trim();
                value.starts_with("voxel_world(") || voxel_worlds.contains(value)
            }) && voxel_worlds.insert(name.clone())
            {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for name in pending_nullable {
        if voxel_worlds.contains(&name) {
            state.insert(name.clone(), Type::OptionalVoxelWorld);
            root_types.insert(
                name.clone(),
                Type::OptionalVoxelWorld.rust_type().to_owned(),
            );
            initial.insert(name.clone(), "None".to_owned());
            structured.insert(name, serde_json::Value::Null);
            continue;
        }
        let mut assignments = Vec::new();
        let mut action_names = logic.actions.keys().cloned().collect::<Vec<_>>();
        action_names.sort();
        for action_name in &action_names {
            let action = &logic.actions[action_name];
            let mut scope = state.clone();
            for step in &action.steps {
                if let ActionStep::Statement(statement) = step {
                    if let Some(declaration) = statement
                        .trim()
                        .strip_prefix("local ")
                        .or_else(|| statement.trim().strip_prefix("let "))
                    {
                        if let Some((local, "=", expression)) = assignment(declaration) {
                            if state_identifier(local) && !scope.contains_key(local) {
                                if expression == "[]" {
                                    if let Some(target) = inference_links[action_name]
                                        .get(local)
                                        .and_then(|targets| targets.first())
                                    {
                                        scope.insert(
                                            format!("@inferarray:{local}:{target}"),
                                            Type::Bool,
                                        );
                                    }
                                } else {
                                    let target = scope.keys().find_map(|key| {
                                        key.strip_prefix(&format!("@inferarray:{expression}:"))
                                            .map(str::to_owned)
                                    });
                                    if let Some(target) = target {
                                        scope.insert(
                                            format!("@inferarray:{local}:{target}"),
                                            Type::Bool,
                                        );
                                    }
                                }
                                if let Ok((ty @ (Type::Bool | Type::Number | Type::String), _)) =
                                    compile_expression(
                                        expression,
                                        &scope,
                                        !action.params.is_empty(),
                                        &mut BTreeSet::new(),
                                    )
                                {
                                    scope.insert(local.to_owned(), ty);
                                    scope.insert(format!("@local:{local}"), ty);
                                }
                            }
                        }
                        continue;
                    }
                }
                let mut expressions = Vec::new();
                find_state_assignments(std::slice::from_ref(step), &name, &mut expressions);
                assignments.extend(
                    expressions
                        .into_iter()
                        .map(|expression| (expression, scope.clone(), action_name.clone())),
                );
            }
        }
        let mut literals = Vec::new();
        for (expression, scope, action_name) in &assignments {
            let mut records = Vec::new();
            record_literals(expression, &mut records, 0)?;
            literals.extend(
                records
                    .into_iter()
                    .map(|record| (record, scope, action_name)),
            );
        }
        if !literals.is_empty() {
            let mut schema = None;
            let mut first_error = None;
            for (literal, scope, _) in &literals {
                let inferred = literal
                    .iter()
                    .map(|(member, expression)| {
                        let record_path = format!("{name}.{member}");
                        if state.contains_key(&format!(
                            "@recordgeneric:{record_path}:{}",
                            expression.trim()
                        )) {
                            Ok((member.clone(), serde_json::Value::Array(Vec::new())))
                        } else if scope.keys().any(|key| {
                            key.starts_with(&format!("@inferarray:{}:", expression.trim()))
                        }) {
                            Ok((member.clone(), serde_json::Value::Array(Vec::new())))
                        } else {
                            Ok((
                                member.clone(),
                                infer_structured_expression(expression, scope, 0)
                                    .with_context(|| format!("field {name}.{member}"))?,
                            ))
                        }
                    })
                    .collect::<Result<serde_json::Map<_, _>>>();
                match inferred {
                    Ok(inferred) => {
                        for (member, expression) in literal {
                            if scope.keys().any(|key| {
                                key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                                    .is_some()
                            }) {
                                let path = format!("{name}.{member}");
                                state.insert(format!("@recordarray:{path}"), Type::Bool);
                            }
                        }
                        schema = Some(inferred);
                        break;
                    }
                    Err(error) if first_error.is_none() => first_error = Some(error),
                    Err(_) => {}
                }
            }
            if schema.is_none() {
                if let Some(error) = first_error {
                    return Err(error.context(format!("cannot infer nullable state {name}")));
                }
            }
            let mut schema = schema.with_context(|| format!(
                "cannot infer nullable state {name}; record fields must have an inferable fixed shape"
            ))?;
            let mut variable_fields = BTreeMap::new();
            for action in logic.actions.values() {
                infer_local_variable_array_fields(
                    &name,
                    &action.steps,
                    &mut BTreeMap::new(),
                    &state,
                    &mut variable_fields,
                )?;
            }
            for (member, variable_schema) in variable_fields {
                if schema
                    .get(&member)
                    .is_some_and(|value| compatible_variable_array(value, &variable_schema))
                {
                    schema.insert(member, variable_schema);
                }
            }
            promote_nullable_array_fields(
                &mut schema,
                literals.iter().map(|(record, scope, _)| (record, *scope)),
            );
            if implicit_flat_records.contains(&name) {
                ensure!(
                    schema.iter().all(|(member, value)| {
                        value.is_boolean()
                            || value.is_number()
                            || value.is_string()
                            || state.keys().any(|key| {
                                key.starts_with(&format!("@recordgeneric:{name}.{member}:"))
                            })
                    }),
                    "implicit record {name} requires scalar fields or supported shared arrays"
                );
            }
            for (literal, scope, action_name) in &literals {
                for (member, expression) in literal {
                    let path = format!("{name}.{member}");
                    if state.contains_key(&format!("@recordarray:{path}")) {
                        if let Some(target) = scope.keys().find_map(|key| {
                            key.strip_prefix(&format!("@inferarray:{}:", expression.trim()))
                        }) {
                            record_array_origins.entry(path).or_default().insert((
                                (*action_name).clone(),
                                expression.trim().to_owned(),
                                target.to_owned(),
                            ));
                        }
                    }
                }
            }
            ensure!(
                !schema.is_empty(),
                "nullable record {name} must not be empty"
            );
            let (type_name, _) = compile_structured(
                &serde_json::Value::Object(schema),
                &name,
                0,
                &mut state,
                &mut definitions,
                &mut next_type,
                &logic.actions,
            )?;
            state.insert(name.clone(), Type::OptionalRecord);
            state.insert(format!("@record:{name}:{type_name}"), Type::Bool);
            if state.contains_key(&format!("@sharedimplicitrecord:{name}")) {
                definitions.push_str(&format!(
                    "pub type GuppieSharedImplicit_{name} = {type_name};\n"
                ));
                root_types.insert(
                    name.clone(),
                    format!("Option<std::rc::Rc<std::cell::RefCell<{type_name}>>>"),
                );
            } else {
                root_types.insert(name.clone(), format!("Option<{type_name}>"));
            }
            initial.insert(name.clone(), "None".to_owned());
            if !implicit_flat_records.contains(&name) {
                structured.insert(name, serde_json::Value::Null);
            }
            continue;
        }
        let inferred = assignments
            .iter()
            .filter_map(|(expression, scope, _)| {
                compile_expression(expression, scope, false, &mut BTreeSet::new())
                    .ok()
                    .and_then(|(ty, _)| ty.optional())
            })
            .collect::<BTreeSet<_>>();
        ensure!(
            inferred.len() == 1,
            "nullable state {name} requires assignments of one scalar type; nullable records and host objects are not supported yet"
        );
        let ty = *inferred.first().expect("one inferred nullable type");
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(name.clone(), ty);
        root_types.insert(name.clone(), ty.rust_type().to_owned());
        initial.insert(name, "None".to_owned());
    }
    let generic_candidates = pending_collections.iter().cloned().collect::<BTreeSet<_>>();
    let candidates = generic_candidates
        .union(&dynamic_collections)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut links = array_links;
    for targets in implicit_model_links.values() {
        if let Some(first) = targets.first() {
            for target in targets {
                links.insert((first.clone(), target.clone()));
            }
        }
    }
    let mut local_model_links: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    let mut local_model_records: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    for (action_name, action) in &logic.actions {
        find_shared_collection_links(&action.steps, &candidates, &mut links, None)?;
        let mut records = BTreeMap::new();
        find_local_model_record_links(
            &action.steps,
            &dynamic_collections,
            &BTreeSet::new(),
            &mut records,
        )?;
        if !records.is_empty() {
            local_model_records.insert(action_name.clone(), records);
        }
        let locals =
            local_model_collection_links(&action.steps, &candidates, &dynamic_collections)?;
        if !locals.is_empty() {
            local_model_links.insert(action_name.clone(), locals);
        }
    }
    for locals in local_model_links
        .values()
        .chain(local_model_records.values())
    {
        for targets in locals.values() {
            if let Some(first) = targets.first() {
                for target in targets {
                    links.insert((first.clone(), target.clone()));
                }
            }
            for origins in record_array_origins.values() {
                if let Some((_, _, first)) = origins.first() {
                    for (_, _, target) in origins {
                        links.insert((first.clone(), target.clone()));
                    }
                }
            }
        }
    }
    let mut model_reference_arrays = BTreeMap::new();
    for (action_name, locals) in &local_model_links {
        let Some(records) = local_model_records.get(action_name) else {
            continue;
        };
        let action = &logic.actions[action_name];
        for local in locals.keys() {
            let mut aliases = BTreeSet::from([local.clone()]);
            find_local_array_aliases(&action.steps, &mut aliases);
            let mut literals = Vec::new();
            for alias in &aliases {
                find_collection_items(&action.steps, alias, true, &mut literals)?;
            }
            let mut fields = BTreeSet::new();
            for (field, value) in literals.iter().flat_map(|literal| literal.iter()) {
                if records.contains_key(value.trim()) {
                    fields.insert(field.clone());
                }
            }
            if !fields.is_empty() {
                let arrays: &mut BTreeMap<String, BTreeSet<String>> = model_reference_arrays
                    .entry(action_name.clone())
                    .or_default();
                for alias in aliases {
                    arrays
                        .entry(alias)
                        .or_default()
                        .extend(fields.iter().cloned());
                }
            }
        }
    }
    let mut groups = BTreeMap::new();
    for (left, right) in &links {
        ensure!(
            generic_candidates.contains(left) == generic_candidates.contains(right),
            "sharing between generic and 3D model collections is not supported"
        );
        groups.insert(left.clone(), left.clone());
        groups.insert(right.clone(), right.clone());
    }
    loop {
        let mut changed = false;
        for (left, right) in &links {
            let first = std::cmp::min(&groups[left], &groups[right]).clone();
            for name in [left, right] {
                if groups[name] != first {
                    groups.insert(name.clone(), first.clone());
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let shared_collections = groups.keys().cloned().collect::<BTreeSet<_>>();
    let mut record_model_extras: BTreeMap<String, BTreeMap<String, Type>> = BTreeMap::new();
    for (path, origins) in &record_array_origins {
        let (_, _, target) = origins
            .first()
            .context("record model array requires an origin")?;
        let group = groups
            .get(target)
            .context("record model array requires a shared scene collection")?;
        ensure!(
            origins
                .iter()
                .all(|(_, _, target)| groups.get(target) == Some(group)),
            "record model array {path} requires compatible scene collections"
        );
        state.insert(
            format!("@recordarraygroup:{path}:@model:{group}"),
            Type::Bool,
        );
        state.insert(format!("@shared:{path}:@model:{group}"), Type::Bool);
        state.insert(format!("@dynamic:{path}"), Type::Bool);
        state.insert(format!("@localmodel:{path}"), Type::Bool);
        state.insert(format!("@sharedarray:{path}"), Type::Bool);
        state.insert(format!("{path}.length"), Type::Number);
        for (field, ty) in [
            ("x", Type::Number),
            ("y", Type::Number),
            ("model", Type::String),
            ("z", Type::OptionalNumber),
            ("angle", Type::OptionalNumber),
            ("pitch", Type::OptionalNumber),
            ("scale", Type::OptionalNumber),
            ("visible", Type::OptionalBool),
            ("dissolve", Type::OptionalNumber),
        ] {
            state.insert(format!("{path}[0].{field}"), ty);
        }
        let mut references = BTreeSet::new();
        for (action_name, local, _) in origins {
            let action = &logic.actions[action_name];
            let mut aliases = BTreeSet::from([local.clone()]);
            find_local_array_aliases(&action.steps, &mut aliases);
            let mut literals = Vec::new();
            for alias in aliases {
                find_collection_items(&action.steps, &alias, true, &mut literals)?;
            }
            for (field, expression) in literals.iter().flat_map(|literal| literal.iter()) {
                if model_builtin_field(field)
                    || local_model_records
                        .get(action_name)
                        .is_some_and(|records| records.contains_key(expression.trim()))
                {
                    continue;
                }
                if let Ok((ty @ (Type::Bool | Type::Number | Type::String), _)) =
                    compile_expression(expression, &state, false, &mut BTreeSet::new())
                {
                    let extras = record_model_extras.entry(path.clone()).or_default();
                    if let Some(previous) = extras.insert(field.clone(), ty) {
                        ensure!(previous == ty, "incompatible model field {path}.{field}");
                    }
                }
            }
            if let Some(records) = local_model_records.get(action_name) {
                for (field, value) in literals.iter().flat_map(|literal| literal.iter()) {
                    if records.contains_key(value.trim()) {
                        references.insert(field.clone());
                    }
                }
            }
        }
        for reference in references {
            state.insert(format!("@modelref:{path}:{reference}"), Type::Bool);
            for (field, ty) in [
                ("x", Type::Number),
                ("y", Type::Number),
                ("model", Type::String),
                ("z", Type::OptionalNumber),
                ("angle", Type::OptionalNumber),
                ("pitch", Type::OptionalNumber),
                ("scale", Type::OptionalNumber),
                ("visible", Type::OptionalBool),
                ("dissolve", Type::OptionalNumber),
            ] {
                state.insert(format!("{path}[0].{reference}.{field}"), ty);
            }
        }
        if let Some(extras) = record_model_extras.get(path) {
            for (field, ty) in extras {
                state.insert(format!("@modelextra:{path}:{field}"), Type::Bool);
                state.insert(
                    format!("{path}[0].{field}"),
                    ty.optional().expect("scalar type"),
                );
            }
        }
    }
    for (name, group) in &groups {
        let group = if dynamic_collections.contains(name) {
            if !implicit_model_collections.contains(name) {
                root_types.insert(
                    name.clone(),
                    "Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>".to_owned(),
                );
            }
            format!("@model:{group}")
        } else {
            group.clone()
        };
        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
    }
    for (root, targets) in &implicit_model_links {
        let target = targets.first().context("missing model state destination")?;
        state.insert(
            format!("@shared:{root}:@model:{}", groups[target]),
            Type::Bool,
        );
    }
    if !implicit_generic_collections.is_empty() {
        infer_model_collection_fields(
            &logic,
            &side_level_locals,
            &dynamic_collections,
            &local_model_records,
            &groups,
            &mut state,
        )?;
    }
    let mut pending_collections = pending_collections;
    pending_collections.sort_by_key(|name| {
        let is_side_level_result = logic.actions.iter().any(|(action_name, action)| {
            side_level_locals.get(action_name).is_some_and(|locals| {
                let mut properties = Vec::new();
                find_side_level_collection_assignments(
                    &action.steps,
                    locals,
                    name,
                    &mut properties,
                );
                !properties.is_empty()
            })
        });
        (!is_side_level_result, name.clone())
    });
    let mut side_level_generic_collections = BTreeSet::new();
    let mut deferred_collections = std::collections::VecDeque::from(pending_collections);
    let mut consecutive_deferred = 0;
    while let Some(name) = deferred_collections.pop_front() {
        let mut pushes = Vec::new();
        let mut action_names = logic.actions.keys().cloned().collect::<Vec<_>>();
        action_names.sort();
        for action_name in &action_names {
            for source in &generic_candidates {
                if source == &name
                    || groups
                        .get(&name)
                        .is_some_and(|group| groups.get(source) == Some(group))
                {
                    find_collection_items(
                        &logic.actions[action_name].steps,
                        source,
                        true,
                        &mut pushes,
                    )?;
                }
            }
        }
        let mut schema = if pushes.is_empty() {
            let mut found_properties = Vec::new();
            for (action_name, action) in &logic.actions {
                if let Some(locals) = side_level_locals.get(action_name) {
                    find_side_level_collection_assignments(
                        &action.steps,
                        locals,
                        &name,
                        &mut found_properties,
                    );
                }
            }
            let properties: BTreeSet<_> = found_properties.into_iter().collect();
            ensure!(
                properties.len() == 1,
                "dynamic collection {name} requires an object push or one supported side_level collection assignment"
            );
            let property = properties.first().expect("one SideLevel collection");
            side_level_generic_collections.insert(name.clone());
            state.insert(format!("@sidelevelgeneric:{name}"), Type::Bool);
            side_level_collection_schema(property).with_context(|| {
                format!("native side_level does not provide typed records for collection {name}")
            })?
        } else {
            let mut schema = None;
            for fields in &pushes {
                let inferred = fields
                    .iter()
                    .map(|(field, expression)| {
                        compile_expression(expression, &state, false, &mut BTreeSet::new())
                            .map(|(ty, _)| (field.clone(), ty))
                    })
                    .collect::<Result<BTreeMap<_, _>>>();
                if let Ok(inferred) = inferred {
                    schema = Some(inferred);
                    break;
                }
            }
            if schema.is_none() && !pushes.is_empty() {
                let expected_fields = pushes[0].keys().cloned().collect::<BTreeSet<_>>();
                if pushes.iter().all(|fields| {
                    fields.keys().cloned().collect::<BTreeSet<_>>() == expected_fields
                }) {
                    let mut field_values = BTreeMap::<String, Vec<String>>::new();
                    for fields in &pushes {
                        for (field, expression) in fields {
                            field_values
                                .entry(field.clone())
                                .or_default()
                                .push(expression.clone());
                        }
                    }
                    let inferred = field_values
                        .iter()
                        .map(|(field, expressions)| {
                            infer_collection_field_type(expressions, &state).map(|ty| {
                                let ty = if implicit_generic_collections.contains(&name)
                                    && ty == Type::StringArray2
                                {
                                    Type::StringList
                                } else {
                                    ty
                                };
                                (field.clone(), ty)
                            })
                        })
                        .collect::<Result<BTreeMap<_, _>>>();
                    if let Ok(inferred) = inferred {
                        schema = Some(inferred);
                    }
                }
            }
            let mut scoped_error = None;
            if schema.is_none() {
                let mut scoped_pushes = Vec::new();
                for action_name in &action_names {
                    for source in &generic_candidates {
                        if source == &name
                            || groups
                                .get(&name)
                                .is_some_and(|group| groups.get(source) == Some(group))
                        {
                            find_scoped_collection_items(
                                &logic.actions[action_name].steps,
                                source,
                                &state,
                                &BTreeMap::new(),
                                &mut scoped_pushes,
                            )?;
                        }
                    }
                }
                for (fields, scope) in &scoped_pushes {
                    let inferred = fields
                        .iter()
                        .map(|(field, expression)| {
                            let infer = || -> Result<Type> {
                                if implicit_generic_collections.contains(&name) {
                                    if let Some(inner) = expression
                                        .trim()
                                        .strip_prefix('[')
                                        .and_then(|value| value.strip_suffix(']'))
                                    {
                                        let items = expression_list(inner)?;
                                        let types = items
                                            .iter()
                                            .map(|item| {
                                                compile_expression(
                                                    item,
                                                    scope,
                                                    false,
                                                    &mut BTreeSet::new(),
                                                )
                                                .map(|(ty, _)| ty)
                                            })
                                            .collect::<Result<Vec<_>>>()?;
                                        if !types.is_empty()
                                            && types.iter().all(|ty| *ty == Type::Number)
                                        {
                                            return Ok(Type::NumberList);
                                        }
                                        if types.iter().all(|ty| *ty == Type::String) {
                                            return Ok(Type::StringList);
                                        }
                                        bail!("implicit collection arrays require homogeneous strings or numbers");
                                    }
                                }
                                compile_expression(expression, scope, false, &mut BTreeSet::new())
                                    .map(|(ty, _)| ty)
                            };
                            infer()
                                .map(|ty| (field.clone(), ty))
                                .with_context(|| format!("collection field {name}.{field}"))
                        })
                        .collect::<Result<BTreeMap<_, _>>>();
                    match inferred {
                        Ok(inferred) => {
                            schema = Some(inferred);
                            break;
                        }
                        Err(error) if scoped_error.is_none() => scoped_error = Some(error),
                        Err(_) => {}
                    }
                }
                if implicit_generic_collections.contains(&name) {
                    if let Some(inferred) = schema.as_mut() {
                        for (field, ty) in inferred.iter_mut() {
                            if *ty != Type::StringList {
                                continue;
                            }
                            let mut empty_only = true;
                            let mut array_type = None;
                            for (fields, scope) in &scoped_pushes {
                                let Some(expression) = fields.get(field) else {
                                    continue;
                                };
                                let Some(inner) = expression
                                    .trim()
                                    .strip_prefix('[')
                                    .and_then(|value| value.strip_suffix(']'))
                                else {
                                    continue;
                                };
                                for item in expression_list(inner)? {
                                    empty_only = false;
                                    let Ok((actual, _)) = compile_expression(
                                        item,
                                        scope,
                                        false,
                                        &mut BTreeSet::new(),
                                    ) else {
                                        continue;
                                    };
                                    ensure!(
                                        matches!(actual, Type::String | Type::Number),
                                        "implicit collection array field {name}.{field} requires strings or numbers"
                                    );
                                    ensure!(
                                        array_type.is_none_or(|previous| previous == actual),
                                        "implicit collection array field {name}.{field} requires one item type"
                                    );
                                    array_type = Some(actual);
                                }
                            }
                            if !empty_only && array_type == Some(Type::Number) {
                                *ty = Type::NumberList;
                            }
                        }
                    }
                }
            }
            if schema.is_none() && consecutive_deferred < deferred_collections.len() {
                consecutive_deferred += 1;
                deferred_collections.push_back(name);
                continue;
            }
            if schema.is_none() {
                if let Some(error) = scoped_error {
                    return Err(error.context(format!("cannot infer fields for {name}")));
                }
            }
            schema.with_context(|| {
                format!(
                    "cannot infer fields for {name}; use a push with scalar state or literal values"
                )
            })?
        };
        if implicit_generic_collections.contains(&name) && !pushes.is_empty() {
            let mut scoped = Vec::new();
            for action_name in &action_names {
                for source in &generic_candidates {
                    if source == &name
                        || groups
                            .get(&name)
                            .is_some_and(|group| groups.get(source) == Some(group))
                    {
                        find_scoped_collection_items(
                            &logic.actions[action_name].steps,
                            source,
                            &state,
                            &BTreeMap::new(),
                            &mut scoped,
                        )?;
                    }
                }
            }
            let fields = pushes
                .iter()
                .flat_map(|item| item.keys().cloned())
                .collect::<BTreeSet<_>>();
            for field in fields {
                if !schema.contains_key(&field) {
                    let inferred = scoped
                        .iter()
                        .filter_map(|(item, scope)| {
                            let expression = item.get(&field)?;
                            compile_expression(expression, scope, false, &mut BTreeSet::new())
                                .ok()
                                .map(|(ty, _)| ty)
                        })
                        .find(|ty| matches!(ty, Type::Bool | Type::Number | Type::String));
                    if let Some(ty) = inferred {
                        schema.insert(field.clone(), ty);
                    }
                }
                if pushes.iter().any(|item| !item.contains_key(&field)) {
                    let ty = schema
                        .get_mut(&field)
                        .with_context(|| format!("cannot infer optional field {name}.{field}"))?;
                    *ty = ty.optional().with_context(|| {
                        format!("implicit collection {name} cannot omit non-scalar field {field}")
                    })?;
                    state.insert(format!("@implicitoptional:{name}:{field}"), Type::Bool);
                }
            }
        }
        ensure!(
            !schema.is_empty(),
            "dynamic collection objects must not be empty"
        );
        if implicit_generic_collections.contains(&name) {
            ensure!(
                schema
                    .iter()
                    .all(|(field, ty)| matches!(ty, Type::Bool | Type::Number | Type::String | Type::StringList | Type::NumberList)
                        || (matches!(ty, Type::OptionalBool | Type::OptionalNumber | Type::OptionalString)
                            && state.contains_key(&format!("@implicitoptional:{name}:{field}")))),
                "implicit collection {name} requires non-null scalar or literal scalar-array fields"
            );
        }
        if schema.values().any(|ty| *ty == Type::StringArray2)
            && !definitions.contains("struct GuppieStringArray2")
        {
            definitions.push_str(
                "#[derive(Clone)]\npub struct GuppieStringArray2 { pub f_0: String, pub f_1: String }\n",
            );
        }
        let type_name = format!("GuppieDynamic_{name}");
        let mut type_fields = String::new();
        for (field, ty) in &schema {
            ensure!(
                state.len() < 4096,
                "native state exceeds 4096 scalar values"
            );
            state.insert(format!("{name}[0].{field}"), *ty);
            if *ty == Type::StringArray2 {
                let path = format!("{name}[0].{field}");
                state.insert(format!("@fixed:{path}:2"), Type::Bool);
                state.insert(format!("{path}[0]"), Type::String);
                state.insert(format!("{path}[1]"), Type::String);
            }
            let rust_type = ty.rust_type();
            if side_level_generic_collections.contains(&name) {
                type_fields.push_str(&format!("#[serde(rename = {field:?})]\n"));
            }
            type_fields.push_str(&format!("pub f_{field}: {rust_type},\n"));
        }
        let derive = if side_level_generic_collections.contains(&name) {
            "#[derive(serde::Deserialize)]\n"
        } else {
            ""
        };
        definitions.push_str(&format!(
            "#[allow(non_camel_case_types)]\n{derive}pub struct {type_name} {{\n{type_fields}}}\n"
        ));
        state.insert(format!("@dynamic:{name}"), Type::Bool);
        state.insert(format!("@generic:{name}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        let element_type = if let Some(group) = groups.get(&name) {
            format!("std::rc::Rc<std::cell::RefCell<GuppieDynamic_{group}>>")
        } else {
            type_name
        };
        if implicit_generic_collections.contains(&name) {
            ensure!(
                !groups.contains_key(&name),
                "sharing implicit generic collection objects is not supported"
            );
            let collection_type = if state.contains_key(&format!("@implicitsharedarray:{name}")) {
                format!("std::rc::Rc<std::cell::RefCell<Vec<{element_type}>>>")
            } else {
                format!("Vec<{element_type}>")
            };
            root_types.insert(name.clone(), format!("Option<{collection_type}>"));
            initial.insert(name.clone(), "None".to_owned());
        } else {
            root_types.insert(name.clone(), format!("Vec<{element_type}>"));
            initial.insert(name.clone(), "Vec::new()".to_owned());
        }
        dynamic_collections.insert(name.clone());
        generic_collections.insert(name, schema);
        consecutive_deferred = 0;
    }
    infer_model_collection_fields(
        &logic,
        &side_level_locals,
        &dynamic_collections,
        &local_model_records,
        &groups,
        &mut state,
    )?;
    let mut names: Vec<_> = logic.actions.keys().collect();
    let checked_arrays: BTreeSet<String> = structured
        .iter()
        .filter_map(|(name, value)| {
            (value.as_array().is_some_and(|items| !items.is_empty())).then(|| name.clone())
        })
        .collect();
    let checked = !checked_arrays.is_empty()
        || !dynamic_collections.is_empty()
        || !voxel_worlds.is_empty()
        || has_side_levels
        || state
            .keys()
            .any(|path| path.starts_with("@implicitnumber:"))
        || state
            .keys()
            .any(|path| path.starts_with("@omittedemptyarray:"))
        || state
            .keys()
            .any(|path| path.starts_with("@map:") || path.starts_with("@record:"))
        || logic
            .actions
            .values()
            .any(|action| !action.params.is_empty() && action.params != ["input"])
        || logic.actions.values().any(|action| {
            has_local_collections(&action.steps)
                || has_music_play(&action.steps)
                || has_sound_play(&action.steps)
                || has_runtime_range(&action.steps, &state)
                || has_indexed_literal(&action.steps)
        });
    if checked {
        state.insert("@checked".to_owned(), Type::Bool);
    }
    if !voxel_worlds.is_empty() {
        state.insert("@voxel".to_owned(), Type::Bool);
    }
    names.sort();
    for name in &names {
        ensure!(identifier(name), "invalid action name {name}");
        let action = &logic.actions[*name];
        ensure!(
            action.scope.is_none() && !action.private,
            "scoped or private actions are not supported"
        );
        ensure!(
            action.params.is_empty()
                || action.params == ["input"]
                || (action.params.iter().all(|param| state_identifier(param))
                    && action.params.iter().collect::<BTreeSet<_>>().len() == action.params.len()),
            "native action parameters must be unique identifiers, or a single input parameter"
        );
    }
    let mut methods = String::new();
    let mut graph = BTreeMap::new();
    let mut inputs = BTreeSet::new();
    let mut external_action_parameters = BTreeMap::new();
    let mut external_action_diagnostics = BTreeMap::new();
    for name in names {
        let action = &logic.actions[name];
        if action.params == ["input"] || action.params.is_empty() {
            // These actions are compiled with their existing host signatures below.
        } else {
            let mut action_state = StateGuard::new(&mut state);
            for origins in record_array_origins.values() {
                for (action_name, local, _) in origins {
                    if action_name == name {
                        action_state.insert(format!("@escapedarray:{local}"), Type::Bool);
                    }
                }
            }
            for (path, origins) in &record_array_origins {
                if let Some(extras) = record_model_extras.get(path) {
                    for (action_name, local, _) in origins {
                        if action_name == name {
                            let mut aliases = BTreeSet::from([local.clone()]);
                            find_local_array_aliases(&action.steps, &mut aliases);
                            for alias in aliases {
                                for (field, ty) in extras {
                                    action_state
                                        .insert(format!("@localmodelextra:{alias}:{field}"), *ty);
                                }
                            }
                        }
                    }
                }
            }
            if let Some(locals) = local_model_links.get(name) {
                for (local, targets) in locals {
                    if let Some(target) = targets.first() {
                        action_state.insert(
                            format!("@localmodel:{local}:@model:{}", groups[target]),
                            Type::Bool,
                        );
                    }
                }
            }
            if let Some(locals) = local_model_records.get(name) {
                for (local, targets) in locals {
                    if let Some(target) = targets.first() {
                        action_state.insert(
                            format!("@localmodelrecord:{local}:@model:{}", groups[target]),
                            Type::Bool,
                        );
                    }
                }
            }

            match compile_external_scalar_action(
                name,
                action,
                action_state.inner_mut(),
                &logic.actions,
                &sounds,
                &music,
            ) {
                Ok(Some((parameter_types, body, calls, _input_names))) => {
                    let arguments = parameter_types
                        .iter()
                        .enumerate()
                        .map(|(index, ty)| format!("arg_{index}: {}", ty.rust_type()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let locals = action
                        .params
                        .iter()
                        .zip(&parameter_types)
                        .enumerate()
                        .map(|(index, (param, ty))| {
                            let mutable = if mutates_name(&action.steps, param) {
                                "mut "
                            } else {
                                ""
                            };
                            format!(
                                "let {mutable}local_{param}: {} = arg_{index};\n",
                                ty.rust_type()
                            )
                        })
                        .collect::<String>();
                    graph.insert(name.clone(), calls);
                    external_action_parameters.insert(
                        name.clone(),
                        parameter_types
                            .iter()
                            .copied()
                            .map(ExternalActionParameter::Scalar)
                            .collect(),
                    );
                    if !checked {
                        methods.push_str(&format!(
                            "pub fn a_{name}(&mut self, {arguments}) {{\n{locals}{body}}}\n"
                        ));
                    } else {
                        methods.push_str(&format!(
                        "pub fn a_{name}(&mut self, {arguments}) {{\nif self.f_collection_error.is_some() {{ return; }}\nlet result: Result<(), String> = (|| {{\n{locals}{body} Ok(()) }})();\nif let Err(error) = result {{ self.f_collection_error = Some(error); }}\n}}\n"
                    ));
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    let scalar_error = format!("{error:#}");
                    match compile_external_record_action(
                        name,
                        action,
                        action_state.inner_mut(),
                        &logic.actions,
                        &sounds,
                        &music,
                    ) {
                        Ok(Some((field_types, body, calls))) => {
                            let param = &action.params[0];
                            let record_type = format!("GuppieExternalAction_{name}_{param}");
                            let fields = field_types
                                .iter()
                                .map(|(field, ty)| format!("pub f_{field}: {},\n", ty.rust_type()))
                                .collect::<String>();
                            definitions.push_str(&format!(
                                "#[allow(non_camel_case_types)]\n#[derive(Clone)]\npub struct {record_type} {{\n{fields}}}\n"
                            ));
                            graph.insert(name.clone(), calls);
                            external_action_parameters.insert(
                                name.clone(),
                                vec![ExternalActionParameter::FlatRecord(field_types)],
                            );
                            let arguments = format!("arg_0: {record_type}");
                            let locals = format!("let local_{param} = arg_0;\n");
                            if !checked {
                                methods.push_str(&format!(
                                    "pub fn a_{name}(&mut self, {arguments}) {{\n{locals}{body}}}\n"
                                ));
                            } else {
                                methods.push_str(&format!(
                                    "pub fn a_{name}(&mut self, {arguments}) {{\nif self.f_collection_error.is_some() {{ return; }}\nlet result: Result<(), String> = (|| {{\n{locals}{body} Ok(()) }})();\nif let Err(error) = result {{ self.f_collection_error = Some(error); }}\n}}\n"
                                ));
                            }
                        }
                        Ok(None) => {
                            external_action_diagnostics.insert(name.clone(), scalar_error);
                        }
                        Err(record_error) => {
                            external_action_diagnostics
                                .insert(name.clone(), format!("{scalar_error}; {record_error:#}"));
                        }
                    }
                }
            }
            continue;
        }
        let mut calls = BTreeSet::new();
        let mut budget = 0;
        let mut action_state = StateGuard::new(&mut state);
        for origins in record_array_origins.values() {
            for (action_name, local, _) in origins {
                if action_name == name {
                    action_state.insert(format!("@escapedarray:{local}"), Type::Bool);
                }
            }
        }
        for (path, origins) in &record_array_origins {
            if let Some(extras) = record_model_extras.get(path) {
                for (action_name, local, _) in origins {
                    if action_name == name {
                        let mut aliases = BTreeSet::from([local.clone()]);
                        find_local_array_aliases(&action.steps, &mut aliases);
                        for alias in aliases {
                            for (field, ty) in extras {
                                action_state
                                    .insert(format!("@localmodelextra:{alias}:{field}"), *ty);
                            }
                        }
                    }
                }
            }
        }
        if let Some(locals) = local_model_links.get(name) {
            for (local, targets) in locals {
                if let Some(target) = targets.first() {
                    action_state.insert(
                        format!("@localmodel:{local}:@model:{}", groups[target]),
                        Type::Bool,
                    );
                }
            }
        }
        if let Some(locals) = local_model_records.get(name) {
            for (local, targets) in locals {
                if let Some(target) = targets.first() {
                    action_state.insert(
                        format!("@localmodelrecord:{local}:@model:{}", groups[target]),
                        Type::Bool,
                    );
                }
            }
        }
        let body = compile_steps(
            &action.steps,
            action_state.inner_mut(),
            &logic.actions,
            &sounds,
            &music,
            !action.params.is_empty(),
            &mut calls,
            &mut inputs,
            &BTreeMap::new(),
            false,
            &mut budget,
        )
        .with_context(|| format!("action {name}"))?;
        graph.insert(name.clone(), calls);
        let argument = if action.params.is_empty() {
            ""
        } else {
            ", input: &std::collections::BTreeMap<String, bool>"
        };
        if !checked {
            methods.push_str(&format!(
                "pub fn a_{name}(&mut self{argument}) {{\n{body}}}\n"
            ));
        } else {
            methods.push_str(&format!(
                "pub fn a_{name}(&mut self{argument}) {{\nif self.f_collection_error.is_some() {{ return; }}\nlet result: Result<(), String> = (|| {{\n{body} Ok(()) }})();\nif let Err(error) = result {{ self.f_collection_error = Some(error); }}\n}}\n"
            ));
        }
    }
    for (name, action) in &logic.actions {
        if !action.params.is_empty() && action.params != ["input"] {
            if !external_action_parameters.contains_key(name)
                && !graph
                    .values()
                    .any(|calls: &BTreeSet<String>| calls.contains(name))
            {
                let diagnostic = external_action_diagnostics
                    .get(name)
                    .map_or_else(String::new, |error| format!(": {error}"));
                bail!(
                    "native parameter action {name} must be called with supported arguments or have uniquely inferable scalar parameters{diagnostic}"
                );
            }
        }
    }
    state.remove("@checked");
    state.remove("@voxel");
    state.remove("@sidelevel");
    for name in generic_collections.keys() {
        state.remove(&format!("@generic:{name}"));
    }
    for name in &side_level_generic_collections {
        state.remove(&format!("@sidelevelgeneric:{name}"));
    }
    fn visit(
        name: &str,
        graph: &BTreeMap<String, BTreeSet<String>>,
        active: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) -> Result<()> {
        if done.contains(name) {
            return Ok(());
        }
        ensure!(
            active.insert(name.to_owned()),
            "recursive native action call involving {name} is not supported"
        );
        if let Some(calls) = graph.get(name) {
            for call in calls {
                visit(call, graph, active, done)?;
            }
        }
        active.remove(name);
        done.insert(name.to_owned());
        Ok(())
    }
    let mut done = BTreeSet::new();
    for name in graph.keys() {
        visit(name, &graph, &mut BTreeSet::new(), &mut done)?;
    }
    let actions = logic
        .actions
        .iter()
        .map(|(name, action)| (name.clone(), action.params.clone()))
        .collect();
    let source = if emit_source {
        let mut fields = String::new();
        let mut values = String::new();
        for (name, rust_type) in &root_types {
            fields.push_str(&format!("pub f_{name}: {rust_type},\n"));
            values.push_str(&format!(
                "f_{name}: {},\n",
                initial.get(name).expect("all state has an initializer")
            ));
        }
        fields.push_str("pub f_audio_events: Vec<String>,\n");
        values.push_str("f_audio_events: Vec::new(),\n");
        if checked {
            fields.push_str("pub f_collection_error: Option<String>,\n");
            values.push_str("f_collection_error: None,\n");
            if root_types
                .values()
                .any(|ty| ty.contains("GuppieModelInstance"))
                || definitions.contains("GuppieModelInstance")
                || methods.contains("GuppieModelInstance")
            {
                model_instance_definition(&mut definitions, has_side_levels, &methods);
            }
            definitions.push_str(
                r#"
fn guppie_index(index: f64, len: usize, name: &str) -> Result<usize, String> {
    if !index.is_finite() || index < 0.0 || index.fract() != 0.0 || index >= len as f64 {
        return Err(format!("invalid index {index} for {name} (length {len})"));
    }
    Ok(index as usize)
}
"#,
            );
        }
        if methods.contains("guppie_string_slice_index(") {
            definitions.push_str(
                r#"
fn guppie_string_slice_index(value: f64, len: usize) -> usize {
    let value = if value.is_nan() { 0.0 } else { value.trunc() };
    if value < 0.0 {
        (len as f64 + value).max(0.0) as usize
    } else {
        value.min(len as f64) as usize
    }
}
"#,
            );
        }
        append_model_transfer_definitions(
            &mut definitions,
            &logic,
            &side_level_locals,
            &dynamic_collections,
            &methods,
        );
        if !host_records.is_empty() {
            definitions.push_str(
                r#"
fn guppie_record_number(record: &Option<shared_record::SharedRecord>, name: &str) -> Result<Option<f64>, String> {
    match record.as_ref().and_then(|record| record.get(name)) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value.as_f64().filter(|value| value.is_finite()).map(Some)
            .ok_or_else(|| format!("invalid numeric host record field {name}")),
    }
}
fn guppie_record_number_operand(record: &Option<shared_record::SharedRecord>, name: &str) -> Result<f64, String> {
    match record.as_ref().and_then(|record| record.get(name)) {
        None => Ok(f64::NAN),
        Some(serde_json::Value::Null) => Ok(0.0),
        Some(value) => value.as_f64().filter(|value| value.is_finite())
            .ok_or_else(|| format!("invalid numeric host record field {name}")),
    }
}
fn guppie_record_bool(record: &Option<shared_record::SharedRecord>, name: &str) -> Result<Option<bool>, String> {
    match record.as_ref().and_then(|record| record.get(name)) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value.as_bool().map(Some)
            .ok_or_else(|| format!("invalid boolean host record field {name}")),
    }
}
fn guppie_record_string(record: &Option<shared_record::SharedRecord>, name: &str) -> Result<Option<String>, String> {
    match record.as_ref().and_then(|record| record.get(name)) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value.as_str().map(|value| Some(value.to_owned()))
            .ok_or_else(|| format!("invalid string host record field {name}")),
    }
}
"#,
            );
        }
        let (voxel_module, side_level_module) =
            engine_modules(!voxel_worlds.is_empty(), has_side_levels, side_maps_json);
        format!(
            r#"
{voxel_module}
{side_level_module}
{definitions}
fn guppie_clamp(value: f64, lo: f64, hi: f64) -> f64 {{
    if value.is_nan() || lo.is_nan() || hi.is_nan() {{
        return f64::NAN;
    }}
    let min = if value == 0.0 && hi == 0.0 {{
        if value.is_sign_negative() || hi.is_sign_negative() {{ -0.0 }} else {{ 0.0 }}
    }} else {{ value.min(hi) }};
    if min == 0.0 && lo == 0.0 {{
        if min.is_sign_positive() || lo.is_sign_positive() {{ 0.0 }} else {{ -0.0 }}
    }} else {{ min.max(lo) }}
}}
pub struct State {{
{fields}}}
impl Default for State {{ fn default() -> Self {{ Self {{
{values}}} }} }}
impl State {{
{methods}}}
"#
        )
    } else {
        String::new()
    };
    let map_types = state
        .iter()
        .filter_map(|(path, ty)| {
            path.strip_prefix("@map:")
                .map(|path| (path.to_owned(), *ty))
        })
        .collect();
    let fixed_arrays = state
        .keys()
        .filter_map(|key| {
            let (path, length) = key.strip_prefix("@fixed:")?.rsplit_once(':')?;
            if dynamic_collections
                .iter()
                .any(|collection| path.starts_with(&format!("{collection}[")))
            {
                return None;
            }
            Some((
                path.to_owned(),
                length.parse::<usize>().expect("fixed array length"),
            ))
        })
        .collect();
    let nested_string_arrays = state
        .keys()
        .filter_map(|key| key.strip_prefix("@nestedstrings:").map(str::to_owned))
        .collect();
    let mut nested_record_arrays: BTreeMap<String, BTreeMap<String, Type>> = state
        .keys()
        .filter_map(|key| {
            let (path, _) = key.strip_prefix("@nestedrecords:")?.rsplit_once(':')?;
            let prefix = format!("{path}[0].");
            let fields = state
                .iter()
                .filter_map(|(key, ty)| {
                    key.strip_prefix(&prefix)
                        .map(|field| (field.to_owned(), *ty))
                })
                .collect();
            Some((path.to_owned(), fields))
        })
        .collect();
    let mut nested_record_sources: BTreeMap<String, String> = state
        .keys()
        .filter_map(|key| {
            let (path, source) = key.strip_prefix("@nestedrecordsource:")?.rsplit_once(':')?;
            Some((path.to_owned(), source.to_owned()))
        })
        .collect();
    let nested_record_enums = state.keys().filter_map(|key| {
        let (path, name) = key.strip_prefix("@nestedrecordenum:")?.rsplit_once(':')?;
        Some((path.to_owned(), name.to_owned()))
    }).collect();
    for key in state.keys() {
        if let Some((path, source)) = key
            .strip_prefix("@recordgeneric:")
            .and_then(|value| value.rsplit_once(':'))
        {
            nested_record_arrays.entry(path.to_owned()).or_default();
            nested_record_sources.insert(path.to_owned(), source.to_owned());
        }
    }
    let nullable_records = state
        .iter()
        .filter_map(|(root, ty)| {
            if *ty != Type::OptionalRecord {
                return None;
            }
            let prefix = format!("{root}.");
            Some((
                root.clone(),
                state
                    .iter()
                    .filter_map(|(path, ty)| {
                        path.strip_prefix(&prefix)
                            .filter(|_| {
                                !record_array_origins.keys().any(|array| {
                                    path.starts_with(&format!("{array}["))
                                        || path == &format!("{array}.length")
                                }) && !nested_record_arrays
                                    .keys()
                                    .any(|array| path.starts_with(&format!("{array}[")))
                            })
                            .map(|member| (member.to_owned(), *ty))
                    })
                    .collect(),
            ))
        })
        .collect();
    let record_fields = state
        .keys()
        .filter_map(|key| {
            let (path, _) = key.strip_prefix("@shape:")?.rsplit_once(':')?;
            if nested_record_arrays
                .keys()
                .any(|array| path.starts_with(&format!("{array}[")))
            {
                return None;
            }
            Some((path.to_owned(), shape_members(path, &state)))
        })
        .collect();
    let open_model_records = state
        .keys()
        .filter_map(|key| key.strip_prefix("@openrecord:").map(str::to_owned))
        .collect();
    let omitted_scalar_fields = state
        .keys()
        .filter_map(|key| key.strip_prefix("@omittedscalar:").map(str::to_owned))
        .collect();
    let omitted_record_fields = state
        .keys()
        .filter_map(|key| key.strip_prefix("@omittedrecord:").map(str::to_owned))
        .collect();
    let omitted_empty_arrays = state
        .keys()
        .filter_map(|key| key.strip_prefix("@omittedemptyarray:").map(str::to_owned))
        .collect();
    let record_model_arrays = state
        .keys()
        .filter_map(|key| key.strip_prefix("@recordarray:").map(str::to_owned))
        .collect();
    let implicit_numbers = state
        .keys()
        .filter_map(|path| path.strip_prefix("@implicitnumber:").map(str::to_owned))
        .collect();
    let mut implicit_scalar_defaults: BTreeMap<String, serde_json::Value> = state.keys().filter_map(|path| {
        let name = path.strip_prefix("@implicitscalar:")?;
        let value = match state.get(name)? {
            Type::Bool => serde_json::json!(false),
            Type::Number => serde_json::json!(0),
            Type::String => serde_json::json!(""),
            Type::OptionalNumber => return None,
            _ => return None,
        };
        Some((name.to_owned(), value))
    }).collect();
    for name in &voxel_worlds {
        if !logic.state.contains_key(name) {
            implicit_scalar_defaults.insert(name.clone(), serde_json::Value::Null);
        }
    }
    let captured_record_fields = state
        .keys()
        .filter_map(|key| key.strip_prefix("@capturerecord:")?.rsplit_once(':'))
        .map(|(path, _)| path.to_owned())
        .collect();
    state.retain(|path, _| {
        !nested_record_arrays
            .keys()
            .any(|array| path.starts_with(&format!("{array}[")))
    });
    state.retain(|path, _| {
        !record_array_origins.keys().any(|array| {
            path == &format!("@dynamic:{array}")
                || path == &format!("@localmodel:{array}")
                || path == &format!("@sharedarray:{array}")
                || path == &format!("{array}.length")
                || path.starts_with(&format!("{array}["))
        })
    });
    state.retain(|path, _| {
        ![
            "@map:",
            "@fixed:",
            "@nestedstrings:",
            "@nestedrecords:",
            "@nestedrecordsource:",
            "@nestedrecordenum:",
            "@omittedscalar:",
            "@addedscalar:",
            "@modeladdedscalar:",
            "@openrecord:",
            "@scene_model:",
            "@capturerecord:",
            "@sharedimplicitrecord:",
            "@addedrecordscalar:",
            "@nestedimplicitnumber:",
            "@omittedrecord:",
            "@omittedemptyarray:",
            "@record:",
            "@recordarray:",
            "@recordarraygroup:",
            "@modelref:",
            "@shape:",
            "@member:",
            "@shared:",
            "@sharedstate:",
            "@sharedgroup:",
            "@sharedgrouptype:",
            "@hostrecord:",
            "@modelextra:",
            "@modelstate:",
            "@implicitcollection:",
            "@implicitsharedarray:",
            "@implicitoptional:",
            "@recordgeneric:",
            "@implicitrecord:",
            "@implicitnumber:",
            "@implicitscalar:",
            "@nestedoptionalrecord:",
            "@localmodel:",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
    });
    Ok(CompiledLogic {
        source,
        checked,
        external_action_parameters,
        shared_records,
        state,
        map_types,
        fixed_arrays,
        nested_string_arrays,
        nested_record_arrays,
        nested_record_sources,
        nested_record_enums,
        nullable_records,
        captured_record_fields,
        host_records,
        implicit_model_states: implicit_model_links.keys().cloned().collect(),
        implicit_model_collections,
        implicit_flat_records,
        implicit_numbers,
        implicit_scalar_defaults,
        implicit_generic_collections,
        record_fields,
        open_model_records,
        omitted_scalar_fields,
        omitted_record_fields,
        omitted_empty_arrays,
        record_model_arrays,
        model_reference_arrays,
        voxel_worlds,
        uses_side_levels: has_side_levels,
        sound_names: sounds,
        structured,
        dynamic_collections,
        generic_collections,
        shared_collections,
        checked_arrays,
        actions,
        inputs,
    })
}
