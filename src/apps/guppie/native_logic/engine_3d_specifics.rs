//! Reusable 3D engine integration for native logic generation.

use super::{
    assignment, boolean_expression, collection_access, collection_access_mut, compile_expression,
    convert_expression, expression_list, find_collection_loop_aliases,
    find_local_collection_writes, find_local_model_record_fields, find_scoped_collection_items,
    find_side_level_collection_assignments, find_state_assignments, identifier, object_fields,
    push_arguments, references_name, shape_members, shape_type, shared_collection_type,
    side_level_collection_schema, state_access, substitute_loop_names, ActionStep, BTreeMap,
    BTreeSet, LogicDefinition, Result, Type,
};
use anyhow::{bail, ensure, Context};

pub(super) fn model_optional_bit(member: &str) -> Option<u8> {
    match member {
        "z" => Some(1),
        "angle" => Some(2),
        "pitch" => Some(4),
        "scale" => Some(8),
        "visible" => Some(16),
        "dissolve" => Some(32),
        _ => None,
    }
}

pub(super) fn validate_side_level_scenery_loop(steps: &[ActionStep], root: &str) -> Result<bool> {
    let collection = format!("{root}.scenery");
    let count = steps
        .iter()
        .filter(|step| {
            matches!(step, ActionStep::ForLoop { collection: source, .. } if source.trim() == collection)
        })
        .count();
    if count == 0 {
        return Ok(false);
    }
    ensure!(count == 1, "SideLevel scenery can only be iterated once");
    for step in steps {
        let allowed = match step {
            ActionStep::ForLoop {
                collection: source,
                steps,
                ..
            } if source.trim() == collection => !references_name(steps, root),
            ActionStep::Statement(raw) => assignment(raw.trim())
                .is_some_and(|(_, op, value)| op == "=" && value.trim() == format!("{root}.world")),
            _ => false,
        };
        ensure!(
            allowed || !references_name(std::slice::from_ref(step), root),
            "a filtered SideLevel scenery loop requires exclusive access to {root}; only its world may also be used"
        );
    }
    Ok(true)
}

pub(super) fn compile_side_level_scenery_loop(
    collection: &str,
    item: &str,
    index: Option<&str>,
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
    bindings: &BTreeMap<String, String>,
    in_loop: bool,
    budget: &mut usize,
) -> Result<Option<String>> {
    let Some((root, "scenery")) = collection.split_once('.') else {
        return Ok(None);
    };
    if !state.contains_key(&format!("@localsidelevel:{root}")) {
        return Ok(None);
    }
    ensure!(
        state.contains_key(&format!("@sidelevelsceneryloop:{root}")),
        "SideLevel scenery loops require exclusive access in their declaration scope"
    );
    ensure!(
        !in_loop && index.is_none(),
        "SideLevel scenery loops do not support nesting or an index"
    );
    let [ActionStep::Conditional {
        condition,
        steps: body,
        else_branches,
        else_steps,
    }] = steps
    else {
        bail!("SideLevel scenery loops require one conditional model push");
    };
    ensure!(
        else_branches.is_empty() && else_steps.is_empty(),
        "SideLevel scenery filter does not support else branches"
    );
    let [ActionStep::Statement(push)] = body.as_slice() else {
        bail!("SideLevel scenery filter requires one model push");
    };
    let (target, value) =
        push_arguments(push.trim())?.context("SideLevel scenery filter requires one model push")?;
    ensure!(
        value == item,
        "SideLevel scenery filter must push its loop item"
    );
    ensure!(
        target != item && !bindings.contains_key(target),
        "SideLevel scenery filter target cannot be a loop binding"
    );
    ensure!(
        state.contains_key(&format!("@dynamic:{target}"))
            && !state.contains_key(&format!("@generic:{target}"))
            && !state.contains_key(&format!("@implicitcollection:{target}"))
            && !state.contains_key(&format!("@localcollection:{target}"))
            && !state.contains_key(&format!("@recordarray:{target}")),
        "SideLevel scenery filter requires a declared model collection"
    );
    *budget = budget.checked_add(1).context("loop expansion overflow")?;
    ensure!(
        *budget <= 4096,
        "native loop expansion exceeds 4096 iterations"
    );
    let mut local = format!("guppie_scenery_item_{}", *budget);
    while state.contains_key(&local)
        || state.contains_key(&format!("@localrecord:{local}"))
        || state
            .keys()
            .any(|key| key.starts_with(&format!("{local}.")))
        || bindings.contains_key(&local)
        || bindings.values().any(|binding| binding == &local)
    {
        local.push('_');
    }
    let mut loop_state = state.clone();
    loop_state.insert(format!("@local:{local}"), Type::Bool);
    loop_state.insert(format!("@localrecord:{local}"), Type::Bool);
    for (field, ty) in [
        ("x", Type::Number),
        ("y", Type::Number),
        ("z", Type::Number),
        ("angle", Type::Number),
        ("scale", Type::Number),
        ("model", Type::String),
    ] {
        loop_state.insert(format!("{local}.{field}"), ty);
    }
    let mut inner = bindings.clone();
    inner.insert(item.to_owned(), local.clone());
    let condition = substitute_loop_names(condition, &inner);
    let (ty, condition) = compile_expression(&condition, &loop_state, input, input_names)?;
    let condition = boolean_expression(ty, &condition)
        .context("SideLevel scenery filter requires a boolean")?;
    let access = collection_access(target, state);
    let destination = collection_access_mut(target, state);
    let value = if shared_collection_type(target, state).is_some() {
        format!("std::rc::Rc::new(std::cell::RefCell::new(local_{local}))")
    } else {
        format!("local_{local}")
    };
    Ok(Some(format!(
        "{{ for guppie_scenery_value in &local_{root}.scenery {{\n\
         let mut local_{local} = guppie_model_from_json(guppie_scenery_value.clone())?;\n\
         if {condition} {{ if {access}.len() >= 1024 {{ return Err({:?}.into()); }}\n\
         local_{local}.f_presence = 63; {destination}.push({value}); }} }} }}\n",
        format!("{target} exceeds capacity 1024")
    )))
}

pub(super) fn model_builtin_field(member: &str) -> bool {
    matches!(
        member,
        "x" | "y"
            | "z"
            | "model"
            | "angle"
            | "pitch"
            | "scale"
            | "visible"
            | "dissolve"
            | "base"
            | "kind"
            | "active"
    )
}

fn infer_local_scalar_types(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    locals: &mut BTreeMap<String, Type>,
) {
    let mut scope = state.clone();
    scope.extend(locals.iter().map(|(name, ty)| (name.clone(), *ty)));
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let Some(declaration) = raw
                    .trim()
                    .strip_prefix("local ")
                    .or_else(|| raw.trim().strip_prefix("let "))
                else {
                    continue;
                };
                let Some((name, "=", expression)) = assignment(declaration) else {
                    continue;
                };
                let Ok((ty, _)) =
                    compile_expression(expression, &scope, false, &mut BTreeSet::new())
                else {
                    continue;
                };
                if matches!(ty, Type::Bool | Type::Number | Type::String) {
                    locals.insert(name.to_owned(), ty);
                    scope.insert(name.to_owned(), ty);
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                infer_local_scalar_types(steps, &scope, locals);
                for branch in else_branches {
                    infer_local_scalar_types(&branch.steps, &scope, locals);
                }
                infer_local_scalar_types(else_steps, &scope, locals);
                scope.extend(locals.iter().map(|(name, ty)| (name.clone(), *ty)));
            }
            ActionStep::ForLoop {
                index_name, steps, ..
            } => {
                let mut loop_scope = scope.clone();
                if let Some(index_name) = index_name {
                    loop_scope.insert(index_name.clone(), Type::Number);
                }
                infer_local_scalar_types(steps, &loop_scope, locals);
                scope.extend(locals.iter().map(|(name, ty)| (name.clone(), *ty)));
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    infer_local_scalar_types(&case.steps, &scope, locals);
                }
                scope.extend(locals.iter().map(|(name, ty)| (name.clone(), *ty)));
            }
        }
    }
}

pub(super) fn compile_voxel_movement(
    source: &str,
    target: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    inputs: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let Some(rest) = source.strip_prefix("voxel_move") else {
        return Ok(None);
    };
    let Some(inner) = rest
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    else {
        bail!("invalid voxel_move expression");
    };
    ensure!(
        state.contains_key("@voxel"),
        "voxel_move requires nullable voxel world state"
    );
    ensure!(
        identifier(target),
        "voxel_move requires a top-level player state record"
    );
    let record_type =
        shape_type(target, state).context("voxel_move requires a fixed player record")?;
    let fields = ["x", "y", "z", "angle", "pitch", "vz"];
    ensure!(
        shape_members(target, state) == fields.iter().map(|name| (*name).to_owned()).collect(),
        "voxel_move player must have exactly x, y, z, angle, pitch and vz"
    );
    for name in fields {
        ensure!(
            state.get(&format!("{target}.{name}")) == Some(&Type::Number),
            "voxel_move player {name} must be a number"
        );
    }
    let args = expression_list(inner)?;
    ensure!(
        (4..=6).contains(&args.len()),
        "voxel_move requires four to six arguments"
    );
    ensure!(
        args[1].trim() == target,
        "voxel_move must assign back to its player state record"
    );
    let (world_type, world) = compile_expression(args[0].trim(), state, input, inputs)?;
    ensure!(
        world_type == Type::OptionalVoxelWorld,
        "voxel_move requires a voxel world"
    );
    let mut numeric = Vec::new();
    for arg in &args[2..4] {
        let (ty, value) = compile_expression(arg.trim(), state, input, inputs)?;
        ensure!(ty == Type::Number, "voxel_move deltas must be numbers");
        numeric.push(value);
    }
    let jump = if let Some(arg) = args.get(4) {
        let (ty, value) = compile_expression(arg.trim(), state, input, inputs)?;
        ensure!(ty == Type::Bool, "voxel_move jump must be boolean");
        value
    } else {
        "false".to_owned()
    };
    let mut options = String::new();
    if let Some(option_literal) = args.get(5) {
        let fields = object_fields(option_literal)?;
        ensure!(
            fields
                .keys()
                .all(|key| ["jumpSpeed", "gravity", "autoStep"].contains(&key.as_str())),
            "voxel_move options accept jumpSpeed, gravity and autoStep"
        );
        let inner = option_literal
            .trim()
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .context("voxel_move options must be an object literal")?;
        for entry in expression_list(inner)? {
            let (key, expression) = entry.split_once(':').context("invalid voxel_move option")?;
            let key = key.trim();
            let key = if key.starts_with('"') {
                serde_json::from_str::<String>(key)?
            } else {
                key.to_owned()
            };
            let (ty, expression) = compile_expression(expression.trim(), state, input, inputs)?;
            let (member, required) = match key.as_str() {
                "jumpSpeed" => ("jump_speed", Type::Number),
                "gravity" => ("gravity", Type::Number),
                "autoStep" => ("auto_step", Type::Bool),
                _ => bail!("invalid voxel_move option"),
            };
            ensure!(ty == required, "voxel_move option {key} has invalid type");
            options.push_str(&format!("options.{member} = {expression};\n"));
        }
    }
    let access = state_access(target, state, false);
    let [dx, dy] = &numeric[..] else {
        unreachable!()
    };
    Ok(Some(format!(
        r#"{{
        let world = {world};
        let player = guppie_voxel::VoxelPlayer {{
            x: {access}.f_x, y: {access}.f_y, z: {access}.f_z,
            angle: {access}.f_angle, pitch: {access}.f_pitch, vz: {access}.f_vz,
        }};
        let dx = {dx};
        let dy = {dy};
        let jump = {jump};
        let mut options = guppie_voxel::VoxelMovement::default();
        {options}
        let moved = world.as_ref().ok_or_else(|| String::from("Voxel world must be an object"))?
            .borrow().move_player(player, dx, dy, jump, options)?;
        {record_type} {{ f_x: moved.x, f_y: moved.y, f_z: moved.z,
            f_angle: moved.angle, f_pitch: moved.pitch, f_vz: moved.vz }}
    }}"#
    )))
}

pub(super) fn compile_model_item(
    root: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
) -> Result<String> {
    let mut fields = if argument.trim_start().starts_with('{') {
        object_fields(argument)
            .with_context(|| format!("while compiling {root} model item {argument}"))?
    } else {
        ensure!(
            shape_type(argument, state).is_some()
                || state.contains_key(&format!("@localrecord:{argument}")),
            "model items must be object literals or fixed state records"
        );
        if shape_type(argument, state).is_some() {
            shape_members(argument, state)
                .into_iter()
                .map(|field| (field.clone(), format!("{argument}.{field}")))
                .collect()
        } else {
            state
                .keys()
                .filter_map(|path| {
                    let member = path.strip_prefix(&format!("{argument}."))?;
                    (!member.contains('.'))
                        .then(|| (member.to_owned(), format!("{argument}.{member}")))
                })
                .collect()
        }
    };
    let mut values = Vec::new();
    let mut presence = 0_u8;
    for (name, ty, default) in [
        ("x", Type::Number, None),
        ("y", Type::Number, None),
        ("model", Type::String, None),
        ("z", Type::Number, Some("0")),
        ("angle", Type::Number, Some("0")),
        ("pitch", Type::Number, Some("0")),
        ("scale", Type::Number, Some("1")),
        ("visible", Type::Bool, Some("true")),
        ("dissolve", Type::Number, Some("0")),
    ] {
        let value = fields.remove(name);
        if value.is_some() {
            presence |= model_optional_bit(name).unwrap_or(0);
        }
        let value = value
            .or_else(|| default.map(str::to_owned))
            .with_context(|| format!("{root} model object requires {name}"))?;
        let (actual, expr) = compile_expression(&value, state, input, input_names)?;
        let expr = if ty.optional() == Some(actual) && actual != ty {
            format!(
                "({expr}).ok_or_else(|| String::from({:?}))?",
                format!("null or missing {root} model field {name}")
            )
        } else {
            ensure!(actual == ty, "invalid type for {root} model field {name}");
            expr
        };
        values.push(format!("f_{name}: {expr}"));
    }
    for (name, ty, default) in [
        ("base", Type::Number, "0"),
        ("kind", Type::String, "\"\""),
        ("active", Type::Bool, "false"),
    ] {
        let value = if state.contains_key(&format!("@modelref:{root}:{name}")) {
            None
        } else {
            fields.remove(name)
        };
        let value = value.unwrap_or_else(|| default.to_owned());
        let (actual, expr) = compile_expression(&value, state, input, input_names)?;
        ensure!(actual == ty, "invalid type for {root} model field {name}");
        values.push(format!("f_{name}: {expr}"));
    }
    let mut references = Vec::new();
    let mut extras = Vec::new();
    for (name, value) in fields {
        if state.contains_key(&format!("@modelref:{root}:{name}")) {
            let value = value.trim();
            let source_type = state
                .keys()
                .find_map(|key| key.strip_prefix(&format!("@sharedrecordtype:{value}:")))
                .context("nested model references require a shared local model record")?;
            ensure!(
                shared_collection_type(root, state) == Some(source_type),
                "nested model references require a compatible shared model record"
            );
            references.push(format!("(String::from({name:?}), local_{value}.clone())"));
        } else {
            ensure!(
                !model_builtin_field(&name),
                "unsupported model instance property {name}"
            );
            let expected = *state
                .get(&format!("{root}[0].{name}"))
                .with_context(|| format!("unsupported model instance property {name}"))?;
            let (ty, expression) = compile_expression(&value, state, input, input_names)?;
            ensure!(
                expected.optional() != Some(expected)
                    || (ty != Type::Null && ty.optional() != Some(ty)),
                "model property {name} requires a non-null scalar"
            );
            let expression = convert_expression(expected, ty, expression)
                .with_context(|| format!("type mismatch assigning model property {name}"))?;
            extras.push(format!(
                "(String::from({name:?}), serde_json::json!({expression}))"
            ));
        }
    }
    values.push(format!(
        "f_extra: std::collections::BTreeMap::from([{}])",
        extras.join(", ")
    ));
    values.push(format!(
        "f_references: std::collections::BTreeMap::from([{}])",
        references.join(", ")
    ));
    values.push(format!("f_presence: {presence}"));
    let instance = format!("GuppieModelInstance {{ {} }}", values.join(", "));
    if shared_collection_type(root, state).is_some() {
        Ok(format!(
            "std::rc::Rc::new(std::cell::RefCell::new({instance}))"
        ))
    } else {
        Ok(instance)
    }
}

pub(super) fn infer_model_collection_fields(
    logic: &LogicDefinition,
    side_level_locals: &BTreeMap<String, BTreeSet<String>>,
    dynamic_collections: &BTreeSet<String>,
    local_model_records: &BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    groups: &BTreeMap<String, String>,
    state: &mut BTreeMap<String, Type>,
) -> Result<()> {
    let entity_collections = dynamic_collections
        .iter()
        .filter(|target| {
            logic.actions.iter().any(|(action_name, action)| {
                side_level_locals.get(action_name).is_some_and(|locals| {
                    let mut properties = Vec::new();
                    find_side_level_collection_assignments(
                        &action.steps,
                        locals,
                        target,
                        &mut properties,
                    );
                    properties.iter().any(|property| property == "entities")
                })
            })
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    for target in &entity_collections {
        for (field, ty) in side_level_collection_schema("entities")
            .expect("entity collections have a fixed SideLevel schema")
        {
            let path = format!("{target}[0].{field}");
            if !model_builtin_field(&field) {
                state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
            }
            if let Some(existing) = state.get(&path) {
                ensure!(
                    *existing == ty,
                    "incompatible SideLevel entity field {path}"
                );
            } else {
                state.insert(path, ty);
            }
        }
    }
    let model_collections = dynamic_collections
        .iter()
        .filter(|target| !state.contains_key(&format!("@generic:{target}")))
        .cloned()
        .collect::<BTreeSet<_>>();
    for (action_name, records) in local_model_records {
        let mut fields = Vec::new();
        find_local_model_record_fields(
            &logic.actions[action_name].steps,
            records,
            state,
            &mut fields,
        )?;
        for (targets, field, ty) in fields {
            if model_builtin_field(&field) {
                continue;
            }
            for target in targets {
                let path = format!("{target}[0].{field}");
                if let Some(existing) = state.get(&path) {
                    ensure!(*existing == ty, "incompatible shared model field {path}");
                } else {
                    state.insert(path, ty);
                    state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
                }
            }
        }
    }
    let mut model_field_writes = Vec::new();
    for action in logic.actions.values() {
        let active_targets = model_collections
            .iter()
            .filter(|target| super::references_name(&action.steps, target))
            .collect::<Vec<_>>();
        if active_targets.is_empty() {
            continue;
        }
        let mut inference_scope: Option<BTreeMap<String, Type>> = None;
        for target in active_targets {
            let mut writes = BTreeMap::new();
            find_local_collection_writes(&action.steps, target, &BTreeSet::new(), &mut writes);
            let mut assignments = Vec::new();
            find_state_assignments(&action.steps, target, &mut assignments);
            let has_writes = writes.iter().any(|(field, _)| {
                !model_builtin_field(field) && !state.contains_key(&format!("{target}[0].{field}"))
            });
            let has_array_assignments = assignments.iter().any(|assignment| {
                let trimmed = assignment.trim();
                trimmed.starts_with('[') && trimmed.ends_with(']')
            });
            if has_writes || has_array_assignments {
                let scope = inference_scope.get_or_insert_with(|| {
                    let mut local_types = BTreeMap::new();
                    infer_local_scalar_types(&action.steps, state, &mut local_types);
                    let mut scope = state.clone();
                    scope.extend(local_types);
                    scope
                });
                if has_writes {
                    let mut aliases = BTreeSet::new();
                    find_collection_loop_aliases(&action.steps, target, &mut aliases);
                    let bindings = aliases
                        .into_iter()
                        .map(|alias| (alias, format!("{target}[0]")))
                        .collect::<BTreeMap<_, _>>();
                    for (field, expressions) in writes {
                        if model_builtin_field(&field)
                            || state.contains_key(&format!("{target}[0].{field}"))
                        {
                            continue;
                        }
                        for expression in expressions {
                            model_field_writes.push((
                                target.clone(),
                                field.clone(),
                                expression,
                                bindings.clone(),
                                scope.clone(),
                            ));
                        }
                    }
                }
                if has_array_assignments {
                    for assignment in assignments {
                        let Some(inner) = assignment
                            .trim()
                            .strip_prefix('[')
                            .and_then(|value| value.strip_suffix(']'))
                        else {
                            continue;
                        };
                        for item in expression_list(inner)? {
                            if let Ok(fields) = object_fields(item) {
                                for (field, expression) in fields {
                                    if !model_builtin_field(&field)
                                        && !state.contains_key(&format!("{target}[0].{field}"))
                                    {
                                        model_field_writes.push((
                                            target.clone(),
                                            field,
                                            expression,
                                            BTreeMap::new(),
                                            scope.clone(),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let mut pushed_items = Vec::new();
            find_scoped_collection_items(
                &action.steps,
                target,
                state,
                &BTreeMap::new(),
                &mut pushed_items,
            )?;
            for (fields, scope) in pushed_items {
                for (field, expression) in fields {
                    if !model_builtin_field(&field)
                        && !state.contains_key(&format!("{target}[0].{field}"))
                    {
                        model_field_writes.push((
                            target.clone(),
                            field,
                            expression,
                            BTreeMap::new(),
                            scope.clone(),
                        ));
                    }
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for (target, field, expression, bindings, inference_scope) in &model_field_writes {
            let path = format!("{target}[0].{field}");
            if state.contains_key(&path) {
                continue;
            }
            let expression = substitute_loop_names(expression, bindings);
            let Ok((ty, _)) =
                compile_expression(&expression, inference_scope, false, &mut BTreeSet::new())
            else {
                continue;
            };
            if matches!(ty, Type::Bool | Type::Number | Type::String) {
                state.insert(path, ty);
                state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
                changed = true;
            }
        }
        let extras = model_collections
            .iter()
            .flat_map(|source| {
                state.keys().filter_map(move |key| {
                    key.strip_prefix(&format!("@modelextra:{source}:"))
                        .map(|field| (source.clone(), field.to_owned()))
                })
            })
            .collect::<Vec<_>>();
        for (source, field) in extras {
            let Some(group) = groups.get(&source) else {
                continue;
            };
            let ty = state[&format!("{source}[0].{field}")];
            for target in &model_collections {
                if groups.get(target) != Some(group) {
                    continue;
                }
                let path = format!("{target}[0].{field}");
                if let Some(existing) = state.get(&path) {
                    ensure!(*existing == ty, "incompatible shared model field {path}");
                } else {
                    state.insert(path, ty);
                    state.insert(format!("@modelextra:{target}:{field}"), Type::Bool);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

pub(super) fn model_instance_definition(
    definitions: &mut String,
    has_side_levels: bool,
    methods: &str,
) {
    let model_extra_type = if has_side_levels || methods.contains("serde_json::") {
        "serde_json::Value"
    } else {
        "()"
    };
    definitions.push_str(
                &r#"
#[derive(Clone, Debug)]
pub struct GuppieModelInstance {
    pub f_x: f64, pub f_y: f64, pub f_z: f64,
    pub f_model: String, pub f_angle: f64, pub f_pitch: f64,
    pub f_scale: f64, pub f_visible: bool, pub f_dissolve: f64, pub f_presence: u8,
    pub f_base: f64, pub f_kind: String, pub f_active: bool,
    pub f_extra: std::collections::BTreeMap<String, GUPPIE_MODEL_EXTRA_TYPE>,
    pub f_references: std::collections::BTreeMap<String, std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>,
}
"#
                .replace("GUPPIE_MODEL_EXTRA_TYPE", model_extra_type),
            );
}

pub(super) fn append_model_transfer_definitions(
    definitions: &mut String,
    logic: &LogicDefinition,
    side_level_locals: &BTreeMap<String, BTreeSet<String>>,
    dynamic_collections: &BTreeSet<String>,
    methods: &str,
) {
    let has_side_level_model_transfer = logic.actions.iter().any(|(action_name, action)| {
        side_level_locals.get(action_name).is_some_and(|locals| {
            dynamic_collections.iter().any(|target| {
                let mut properties = Vec::new();
                find_side_level_collection_assignments(
                    &action.steps,
                    locals,
                    target,
                    &mut properties,
                );
                properties.iter().any(|property| {
                    matches!(
                        property.as_str(),
                        "scenery" | "entities" | "checkpoints" | "pickups"
                    )
                })
            })
        })
    });
    let has_side_level_model_transfer =
        has_side_level_model_transfer || methods.contains("guppie_model_from_json(");
    if has_side_level_model_transfer {
        definitions.push_str(
            r#"
fn guppie_model_from_json(value: serde_json::Value) -> Result<GuppieModelInstance, String> {
    let fields = value.as_object().ok_or_else(|| String::from("SideLevel model item must be an object"))?;
    let mut extra = std::collections::BTreeMap::new();
    for (key, value) in fields {
        if matches!(key.as_str(), "x" | "y" | "z" | "model" | "angle" | "pitch" | "scale" | "base" | "kind" | "active" | "visible" | "dissolve") {
            continue;
        }
        let scalar = value.is_boolean()
            || value.as_str().is_some()
            || value.as_f64().is_some_and(f64::is_finite);
        if !scalar {
            return Err(format!("SideLevel model field {key} must be a scalar"));
        }
        extra.insert(key.clone(), value.clone());
    }
    let number = |name: &str, default: Option<f64>| -> Result<f64, String> {
        match fields.get(name) {
            Some(value) => value.as_f64().filter(|value| value.is_finite())
                .ok_or_else(|| format!("SideLevel model field {name} must be a finite number")),
            None => default.ok_or_else(|| format!("SideLevel model item requires {name}")),
        }
    };
    let model = fields.get("model").and_then(serde_json::Value::as_str)
        .ok_or_else(|| String::from("SideLevel model item requires model"))?;
    let kind = fields.get("kind").map_or(Ok(""), |value| {
        value.as_str().ok_or_else(|| String::from("SideLevel model field kind must be a string"))
    })?;
    let active = fields.get("active").map_or(Ok(false), |value| {
        value.as_bool().ok_or_else(|| String::from("SideLevel model field active must be a boolean"))
    })?;
    let visible = fields.get("visible").map_or(Ok(true), |value| {
        value.as_bool().ok_or_else(|| String::from("SideLevel model field visible must be a boolean"))
    })?;
    let presence = [("z", 1), ("angle", 2), ("pitch", 4), ("scale", 8), ("visible", 16), ("dissolve", 32)]
        .iter()
        .fold(0_u8, |bits, (name, bit)| {
            bits | if fields.contains_key(*name) { *bit } else { 0 }
        });
    Ok(GuppieModelInstance {
        f_x: number("x", None)?,
        f_y: number("y", None)?,
        f_z: number("z", Some(0.0))?,
        f_model: model.to_owned(),
        f_angle: number("angle", Some(0.0))?,
        f_pitch: number("pitch", Some(0.0))?,
        f_scale: number("scale", Some(1.0))?,
        f_dissolve: number("dissolve", Some(0.0))?,
        f_visible: visible,
        f_base: number("base", Some(0.0))?,
        f_kind: kind.to_owned(),
        f_active: active,
        f_presence: presence,
        f_extra: extra,
        f_references: std::collections::BTreeMap::new(),
    })
}
"#,
        );
    }
    if has_side_level_model_transfer || methods.contains("guppie_model_extra_") {
        definitions.push_str(
            r#"
fn guppie_model_extra_number(item: &GuppieModelInstance, name: &str) -> Result<f64, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
fn guppie_model_extra_bool(item: &GuppieModelInstance, name: &str) -> Result<bool, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_bool)
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
fn guppie_model_extra_string(item: &GuppieModelInstance, name: &str) -> Result<String, String> {
    item.f_extra.get(name).and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("missing or invalid model field {name}"))
}
fn guppie_model_extra_optional_number(item: &GuppieModelInstance, name: &str) -> Result<Option<f64>, String> {
    item.f_extra.get(name).map(|_| guppie_model_extra_number(item, name)).transpose()
}
fn guppie_model_extra_optional_bool(item: &GuppieModelInstance, name: &str) -> Result<Option<bool>, String> {
    item.f_extra.get(name).map(|_| guppie_model_extra_bool(item, name)).transpose()
}
fn guppie_model_extra_optional_string(item: &GuppieModelInstance, name: &str) -> Result<Option<String>, String> {
    item.f_extra.get(name).map(|_| guppie_model_extra_string(item, name)).transpose()
}
"#,
        );
    }
}

pub(super) fn engine_modules(
    uses_voxels: bool,
    has_side_levels: bool,
    side_maps_json: Option<String>,
) -> (String, String) {
    let voxel_module = if !uses_voxels && !has_side_levels {
        String::new()
    } else {
        format!(
            "mod guppie_voxel {{\n{}\n}}\n",
            include_str!("../../../../runtime/guppie/voxel.rs")
        )
    };
    let side_level_module = if let Some(maps) = side_maps_json {
        format!(
            r#"
mod guppie_sidemap {{
    {}
}}
mod shared_record {{
    {}
}}
use guppie_voxel as voxel;
const GUPPIE_SIDE_MAPS: &str = {maps:?};
fn guppie_side_level(
    foreground: String,
    background: Option<String>,
    options: guppie_sidemap::SideLevelOptions
) -> Result<guppie_sidemap::SideLevel, String> {{
    static MAPS: std::sync::OnceLock<std::collections::BTreeMap<String, guppie_sidemap::SideMap>> =
        std::sync::OnceLock::new();
    let maps = MAPS.get_or_init(|| {{
        serde_json::from_str(GUPPIE_SIDE_MAPS)
            .expect("embedded SideMaps were validated during compilation")
    }});
    guppie_sidemap::side_level_named(maps, &foreground, background.as_deref(), &options)
}}
"#,
            include_str!("../../../../runtime/guppie/sidemap.rs"),
            include_str!("../../../../runtime/guppie/shared_record.rs")
        )
    } else {
        String::new()
    };
    (voxel_module, side_level_module)
}
