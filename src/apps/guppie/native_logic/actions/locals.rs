//! Local declarations and aliases in native Guppie actions.

use super::super::{
    boolean_expression, compile_shape_expression, compile_string_array, field,
    optional_record_parent, ordered_object_fields, record_conditional, substitute_loop_names,
    tokenize, Token,
};
use super::{
    array_length, assignment, collection_access, compile_expression, compile_model_item,
    expression_list, find_collection_items, find_local_array_aliases, find_local_collection_writes,
    identifier, loop_local_written, may_replace_record, model_optional_bit, mutates_name,
    object_fields, range_loop_names, references_name, shape_type, shared_collection_type,
    state_identifier, validate_dynamic_alias_scope, validate_record_array_lifetimes,
    validate_side_level_scenery_loop, ActionDefinition, ActionStep, BTreeMap, BTreeSet, HashMap,
    Result, StateGuard, Type,
};
use anyhow::{ensure, Context};

fn local_transfer_target(
    remaining: &[ActionStep],
    name: &str,
    state: &BTreeMap<String, Type>,
) -> Result<Option<String>> {
    for (index, step) in remaining.iter().enumerate() {
        let ActionStep::Statement(raw) = step else {
            continue;
        };
        let Some((target, "=", expression)) = assignment(raw.trim()) else {
            continue;
        };
        for (path, ty) in state {
            if *ty != Type::OptionalRecord
                || state.contains_key(&format!("@omittedrecord:{path}"))
                || state.contains_key(&format!("@sharedimplicitrecord:{path}"))
            {
                continue;
            }
            let captured = if path == target {
                expression.trim() == name
            } else if let Some(suffix) = path.strip_prefix(target).and_then(|s| s.strip_prefix('.'))
            {
                let mut value = expression.to_owned();
                let mut found = true;
                for member in suffix.split('.') {
                    if let Ok(fields) = object_fields(&value) {
                        if let Some(next) = fields.get(member) {
                            value = next.clone();
                            continue;
                        }
                    }
                    found = false;
                    break;
                }
                found && value.trim() == name
            } else {
                false
            };
            if !captured {
                continue;
            }
            ensure!(
                tokenize(expression)?
                    .iter()
                    .filter(|token| matches!(token, Token::Name(word) if word == name))
                    .count()
                    == 1,
                "local record {name} transfer cannot share the same expression"
            );
            ensure!(
                !references_name(&remaining[index + 1..], name)
                    && transfer_prior_steps_safe(&remaining[..index], name),
                "local record {name} transfer requires exclusive ownership and no later use"
            );
            return Ok(Some(path.clone()));
        }
    }
    Ok(None)
}

fn transfer_prior_steps_safe(steps: &[ActionStep], name: &str) -> bool {
    let bindings = BTreeMap::from([(name.to_owned(), "__guppie_transfer__".to_owned())]);
    steps.iter().all(|step| {
        if !references_name(std::slice::from_ref(step), name) {
            return true;
        }
        match step {
            ActionStep::Statement(raw) => {
                assignment(raw.trim()).is_some_and(|(target, op, value)| {
                    target == name && op == "=" && substitute_loop_names(value, &bindings) == value
                })
            }
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                substitute_loop_names(condition, &bindings) == *condition
                    && transfer_prior_steps_safe(steps, name)
                    && else_branches.iter().all(|branch| {
                        substitute_loop_names(&branch.condition, &bindings) == branch.condition
                            && transfer_prior_steps_safe(&branch.steps, name)
                    })
                    && transfer_prior_steps_safe(else_steps, name)
            }
            _ => false,
        }
    })
}

fn conditional_record_array_candidate(expression: &str, depth: usize) -> Result<bool> {
    ensure!(depth <= 128, "conditional record array nesting exceeds 128");
    if let Some((_, yes, no)) = record_conditional(expression)? {
        return Ok(conditional_record_array_candidate(yes, depth + 1)?
            || conditional_record_array_candidate(no, depth + 1)?);
    }
    Ok(expression
        .trim()
        .strip_prefix('[')
        .is_some_and(|inner| inner.trim_start().starts_with('{')))
}

fn conditional_record_items<'a>(
    expression: &'a str,
    items: &mut Vec<&'a str>,
    depth: usize,
) -> Result<()> {
    ensure!(depth <= 128, "conditional record array nesting exceeds 128");
    if let Some((_, yes, no)) = record_conditional(expression)? {
        conditional_record_items(yes, items, depth + 1)?;
        conditional_record_items(no, items, depth + 1)?;
    } else {
        let inner = expression
            .trim()
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .context("conditional record array branches require array literals")?;
        let values = expression_list(inner)?;
        ensure!(
            values.len() <= 1024,
            "conditional record array exceeds capacity 1024"
        );
        items.extend(values);
        ensure!(
            items.len() <= 4096,
            "conditional record array exceeds 4096 items across branches"
        );
    }
    Ok(())
}

fn compile_conditional_record_array(
    expression: &str,
    name: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(depth <= 128, "conditional record array nesting exceeds 128");
    if let Some((condition, yes, no)) = record_conditional(expression)? {
        let (ty, condition) = compile_expression(condition, state, input, input_names)?;
        let condition = boolean_expression(ty, &condition)
            .context("record array condition requires a boolean")?;
        let yes =
            compile_conditional_record_array(yes, name, state, input, input_names, depth + 1)?;
        let no = compile_conditional_record_array(no, name, state, input, input_names, depth + 1)?;
        return Ok(format!("(if {condition} {{ {yes} }} else {{ {no} }})"));
    }
    let inner = expression
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .context("conditional record array branches require array literals")?;
    let mut values = Vec::new();
    for item in expression_list(inner)? {
        let mut declarations = String::new();
        let mut members = Vec::new();
        for (key, expression) in ordered_object_fields(item)? {
            let (ty, value) = compile_expression(&expression, state, input, input_names)?;
            ensure!(
                state.get(&format!("{name}[0].{key}")) == Some(&ty),
                "inconsistent record field {key}"
            );
            declarations.push_str(&format!("let value_{key} = {value}; "));
            members.push(format!("f_{key}: value_{key}"));
        }
        values.push(format!(
            "{{ {declarations} GuppieDynamic_{name} {{ {} }} }}",
            members.join(", ")
        ));
    }
    Ok(format!("vec![{}]", values.join(", ")))
}

fn conditional_string_array_candidate(expression: &str, depth: usize) -> Result<bool> {
    ensure!(depth <= 128, "conditional string array nesting exceeds 128");
    if let Some((_, yes, no)) = record_conditional(expression)? {
        return Ok(conditional_string_array_candidate(yes, depth + 1)?
            || conditional_string_array_candidate(no, depth + 1)?);
    }
    let Some(inner) = expression
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
    else {
        return Ok(false);
    };
    Ok(!inner.trim_start().starts_with('{'))
}

fn compile_conditional_string_array(
    expression: &str,
    state: &BTreeMap<String, Type>,
    input: bool,
    input_names: &mut BTreeSet<String>,
    depth: usize,
) -> Result<String> {
    ensure!(depth <= 128, "conditional string array nesting exceeds 128");
    if let Some((condition, yes, no)) = record_conditional(expression)? {
        let (ty, condition) = compile_expression(condition, state, input, input_names)?;
        let condition = boolean_expression(ty, &condition)
            .context("string array condition requires a boolean")?;
        let yes = compile_conditional_string_array(yes, state, input, input_names, depth + 1)?;
        let no = compile_conditional_string_array(no, state, input, input_names, depth + 1)?;
        Ok(format!("(if {condition} {{ {yes} }} else {{ {no} }})"))
    } else {
        let inner = expression
            .trim()
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .context("conditional string array branches require array literals")?;
        ensure!(
            expression_list(inner)?.len() <= 1024,
            "conditional string array exceeds capacity 1024"
        );
        compile_string_array(expression, false, state, input, input_names)
    }
}

fn has_scalar_push(steps: &[ActionStep], name: &str) -> Result<bool> {
    for step in steps {
        let found = match step {
            ActionStep::Statement(raw) => {
                super::push_arguments(raw.trim())?.is_some_and(|(target, value)| {
                    target == name && !value.trim_start().starts_with('{')
                })
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                if has_scalar_push(steps, name)? || has_scalar_push(else_steps, name)? {
                    true
                } else {
                    let mut found = false;
                    for branch in else_branches {
                        found |= has_scalar_push(&branch.steps, name)?;
                    }
                    found
                }
            }
            ActionStep::ForLoop { steps, .. } => has_scalar_push(steps, name)?,
            ActionStep::Match { cases, .. } => {
                let mut found = false;
                for case in cases {
                    found |= has_scalar_push(&case.steps, name)?;
                }
                found
            }
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn compile_local(
    declaration: &str,
    remaining: &[ActionStep],
    state: &mut StateGuard<'_>,
    actions: &HashMap<String, ActionDefinition>,
    input: bool,
    input_names: &mut BTreeSet<String>,
    bindings: &mut BTreeMap<String, String>,
    budget: &mut usize,
    result: &mut String,
) -> Result<()> {
    let (name, op, expression) =
        assignment(declaration).context("native local declaration requires an assignment")?;
    ensure!(
        op == "=" && state_identifier(name),
        "invalid native local declaration"
    );
    ensure!(
        (!state.contains_key(name)
            || matches!(
                state.get(name),
                Some(
                    Type::Bool
                        | Type::Number
                        | Type::String
                        | Type::OptionalBool
                        | Type::OptionalNumber
                        | Type::OptionalString
                )
            ))
            && !state.contains_key(&format!("@local:{name}"))
            && !state.contains_key(&format!("@localstrings:{name}"))
            && !state.contains_key(&format!("@localstringlist:{name}"))
            && !bindings.contains_key(name)
            && shape_type(name, state).is_none()
            && array_length(name, state).is_none()
            && !state.contains_key(&format!("@dynamic:{name}"))
            && !state.contains_key(&format!("@map:{name}"))
            && !state
                .keys()
                .any(|key| key.starts_with(&format!("{name}."))
                    || key.starts_with(&format!("{name}["))),
        "native local {name} cannot shadow state or another local"
    );
    if let Some((root, "boss")) = expression.split_once('.') {
        if state.contains_key(&format!("@localsidelevel:{root}")) {
            let remaining = remaining;
            ensure!(
                !loop_local_written(remaining, name),
                "SideLevel boss alias {name} cannot be reassigned"
            );
            ensure!(
                !loop_local_written(remaining, root),
                "SideLevel result {root} cannot be replaced while alias {name} is in scope"
            );
            bindings.insert(name.to_owned(), expression.to_owned());
            return Ok(());
        }
    }
    if let Some((condition, yes, no)) = record_conditional(expression)? {
        let is_model_array = |root: &str| {
            identifier(root)
                && state.contains_key(&format!("@dynamic:{root}"))
                && !state.contains_key(&format!("@sharedarray:{root}"))
                && !state.contains_key(&format!("@optionalarray:{root}"))
                && !state.contains_key(&format!("@recordarray:{root}"))
                && shared_collection_type(root, state)
                    .is_some_and(|group| group.starts_with("@model:"))
        };
        if is_model_array(yes) && is_model_array(no) {
            ensure!(
                !mutates_name(remaining, name),
                "conditional model array aliases cannot be resized or rebound"
            );
            let group = shared_collection_type(yes, state)
                .expect("validated model collection")
                .to_owned();
            ensure!(
                shared_collection_type(no, state) == Some(group.as_str()),
                "conditional model arrays require a compatible collection type"
            );
            let schema = |root: &str| {
                state
                    .iter()
                    .filter_map(|(key, ty)| {
                        key.strip_prefix(&format!("{root}[0]."))
                            .map(|field| (field.to_owned(), *ty))
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            ensure!(
                schema(yes) == schema(no),
                "conditional model arrays require matching model fields"
            );
            let references = |root: &str| {
                state
                    .keys()
                    .filter_map(|key| {
                        key.strip_prefix(&format!("@modelref:{root}:"))
                            .map(str::to_owned)
                    })
                    .collect::<BTreeSet<_>>()
            };
            ensure!(
                references(yes) == references(no),
                "conditional model arrays require matching nested references"
            );
            let model_schema = schema(yes);
            let model_references = references(yes);
            let extras = state
                .keys()
                .filter_map(|key| {
                    key.strip_prefix(&format!("@modelextra:{yes}:"))
                        .or_else(|| key.strip_prefix(&format!("@modelextra:{no}:")))
                        .map(str::to_owned)
                })
                .collect::<BTreeSet<_>>();
            let (ty, condition) = compile_expression(condition, state, input, input_names)?;
            let condition = super::super::boolean_expression(ty, &condition)
                .context("conditional model array requires a boolean condition")?;
            let collection_value = |root: &str| {
                format!("{}.clone()", collection_access(root, state))
            };
            let value = format!(
                "if {condition} {{ {} }} else {{ {} }}",
                collection_value(yes),
                collection_value(no)
            );
            state.insert(format!("@dynamic:{name}"), Type::Bool);
            state.insert(format!("@localcollection:{name}"), Type::Bool);
            state.insert(format!("@localmodel:{name}"), Type::Bool);
            state.insert(format!("@shared:{name}:{group}"), Type::Bool);
            state.insert(format!("{name}.length"), Type::Number);
            for (field, ty) in model_schema {
                state.insert(format!("{name}[0].{field}"), ty);
            }
            for reference in model_references {
                state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
            }
            for extra in extras {
                state.insert(format!("@modelextra:{name}:{extra}"), Type::Bool);
            }
            result.push_str(&format!(
                "let mut local_{name}: Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>> = {value};\n"
            ));
            return Ok(());
        }
    }
    if record_conditional(expression)?.is_some()
        && conditional_record_array_candidate(expression, 0)?
    {
        ensure!(
            !mutates_name(remaining, name),
            "local record array {name} is read-only"
        );
        let mut items = Vec::new();
        conditional_record_items(expression, &mut items, 0)?;
        ensure!(
            !items.is_empty(),
            "local record array {name} requires an inferable object"
        );
        let mut schema = BTreeMap::new();
        for item in items {
            let fields = object_fields(item)?;
            ensure!(
                !fields.is_empty(),
                "local record array objects must not be empty"
            );
            let mut types = BTreeMap::new();
            for (field, value) in fields {
                let (ty, _) = compile_expression(&value, state, input, input_names)?;
                ensure!(
                    matches!(ty, Type::Bool | Type::Number | Type::String),
                    "local record array fields require non-null scalar values"
                );
                types.insert(field, ty);
            }
            if schema.is_empty() {
                schema = types;
            } else {
                ensure!(
                    schema == types,
                    "local record array objects require matching scalar fields"
                );
            }
        }
        let fields = schema
            .iter()
            .map(|(field, ty)| format!("f_{field}: {},", ty.rust_type()))
            .collect::<String>();
        state.insert(format!("@dynamic:{name}"), Type::Bool);
        state.insert(format!("@generic:{name}"), Type::Bool);
        state.insert(format!("@localcollection:{name}"), Type::Bool);
        state.insert(format!("@readonlycollection:{name}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        for (field, ty) in schema {
            state.insert(format!("{name}[0].{field}"), ty);
        }
        let value =
            compile_conditional_record_array(expression, name, state, input, input_names, 0)?;
        result.push_str(&format!("#[allow(non_camel_case_types)] struct GuppieDynamic_{name} {{ {fields} }}\nlet local_{name}: Vec<GuppieDynamic_{name}> = {value};\n"));
        return Ok(());
    }
    if record_conditional(expression)?.is_some()
        && conditional_string_array_candidate(expression, 0)?
    {
        ensure!(
            !mutates_name(remaining, name),
            "local string array {name} is read-only"
        );
        let value = compile_conditional_string_array(expression, state, input, input_names, 0)
            .with_context(|| {
                format!("local conditional array {name} requires string array branches")
            })?;
        state.insert(format!("@localstrings:{name}"), Type::Bool);
        state.insert(format!("@localstringlist:{name}"), Type::Bool);
        result.push_str(&format!("let local_{name}: Vec<String> = {value};\n"));
        return Ok(());
    }
    let tokens = if expression.starts_with('[') {
        tokenize(expression)?
    } else {
        Vec::new()
    };
    let mut depth = 0usize;
    let mut closing = None;
    if matches!(tokens.first(), Some(Token::Symbol(symbol)) if symbol == "[") {
        for (index, token) in tokens.iter().enumerate() {
            match token {
                Token::Symbol(symbol) if symbol == "[" => depth += 1,
                Token::Symbol(symbol) if symbol == "]" => {
                    depth -= 1;
                    if depth == 0 {
                        closing = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if closing.is_some() && closing == tokens.len().checked_sub(1) && tokens.len() > 2 {
        let value = compile_string_array(expression, false, state, input, input_names)
            .with_context(|| format!("local array {name} requires string values"))?;
        let mutable_list = has_scalar_push(remaining, name)?;
        ensure!(
            !mutates_name(remaining, name) || mutable_list,
            "local string array {name} is read-only"
        );
        state.insert(format!("@localstrings:{name}"), Type::Bool);
        if mutable_list {
            state.insert(format!("@localstringlist:{name}"), Type::Bool);
        }
        result.push_str(&format!(
            "let {}local_{name} = {value};\n",
            if mutable_list { "mut " } else { "" }
        ));
        return Ok(());
    }
    if expression == "[]" {
        let remaining = remaining;
        if let Some(group) = state.keys().find_map(|key| {
            key.strip_prefix(&format!("@localmodel:{name}:"))
                .map(str::to_owned)
        }) {
            let mut aliases = BTreeSet::from([name.to_owned()]);
            find_local_array_aliases(remaining, &mut aliases);
            let shared_array = aliases.len() > 1
                || aliases
                    .iter()
                    .any(|alias| state.contains_key(&format!("@escapedarray:{alias}")));
            let mut literals = Vec::new();
            for alias in &aliases {
                find_collection_items(remaining, alias, true, &mut literals)?;
            }
            let extras = state
                .iter()
                .filter_map(|(key, ty)| {
                    key.strip_prefix(&format!("@localmodelextra:{name}:"))
                        .map(|field| (field.to_owned(), *ty))
                })
                .collect::<Vec<_>>();
            for (field, ty) in extras {
                state.insert(format!("@modelextra:{name}:{field}"), Type::Bool);
                state.insert(
                    format!("{name}[0].{field}"),
                    ty.optional().expect("scalar type"),
                );
            }
            let references = literals
                .iter()
                .flat_map(|fields| fields.iter())
                .filter_map(|(field, value)| {
                    state
                        .keys()
                        .any(|key| key.starts_with(&format!("@localmodelrecord:{}:", value.trim())))
                        .then_some(field.clone())
                })
                .collect::<BTreeSet<_>>();
            for reference in references {
                state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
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
                    let ty = if model_optional_bit(field).is_some() {
                        ty.optional().expect("model field is scalar")
                    } else {
                        ty
                    };
                    state.insert(format!("{name}[0].{reference}.{field}"), ty);
                }
            }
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
                let ty = if model_optional_bit(field).is_some()
                    && literals.iter().any(|fields| !fields.contains_key(field))
                {
                    ty.optional().expect("model field is scalar")
                } else {
                    ty
                };
                state.insert(format!("{name}[0].{field}"), ty);
            }
            state.insert(format!("@dynamic:{name}"), Type::Bool);
            state.insert(format!("@localcollection:{name}"), Type::Bool);
            state.insert(format!("@localmodel:{name}"), Type::Bool);
            state.insert(format!("@shared:{name}:{group}"), Type::Bool);
            state.insert(format!("{name}.length"), Type::Number);
            if shared_array {
                state.insert(format!("@sharedarray:{name}"), Type::Bool);
                result.push_str(&format!(
                    "let mut local_{name}: std::rc::Rc<std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>>> = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));\n"
                ));
            } else {
                result.push_str(&format!(
                    "let mut local_{name}: Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>> = Vec::new();\n"
                ));
            }
            return Ok(());
        }
        let mut pushes = Vec::new();
        find_collection_items(remaining, name, true, &mut pushes)?;
        if pushes.is_empty() && has_scalar_push(remaining, name)? {
            state.insert(format!("@localstringlist:{name}"), Type::Bool);
            result.push_str(&format!(
                "let mut local_{name}: Vec<String> = Vec::new();\n"
            ));
            return Ok(());
        }
        let mut fields = String::new();
        let inferred_fields = {
            let mut inference_state = state.scoped();
            range_loop_names(remaining, inference_state.inner_mut());
            ensure!(
                !pushes.is_empty(),
                "local collection {name} requires an inferable flat scalar object"
            );
            let mut writes = BTreeMap::new();
            find_local_collection_writes(remaining, name, &BTreeSet::new(), &mut writes);
            let members = pushes
                .iter()
                .flat_map(|fields| fields.keys().cloned())
                .chain(writes.keys().cloned())
                .collect::<BTreeSet<_>>();
            ensure!(
                !members.is_empty() && pushes.iter().all(|fields| !fields.is_empty()),
                "local collection objects must not be empty"
            );
            let mut inferred = Vec::new();
            for field in members {
                let ty = pushes
                    .iter()
                    .filter_map(|fields| fields.get(&field))
                    .chain(writes.get(&field).into_iter().flatten())
                    .find_map(|expression| {
                        compile_expression(expression, &inference_state, input, &mut BTreeSet::new())
                            .ok()
                            .and_then(|(ty, _)| {
                                matches!(ty, Type::Bool | Type::Number | Type::String).then_some(ty)
                            })
                    })
                    .with_context(|| format!("cannot infer scalar field {name}.{field}"))?;
                let ty = if pushes.iter().any(|fields| !fields.contains_key(&field)) {
                    ty.optional().expect("scalar types have optional variants")
                } else {
                    ty
                };
                inferred.push((field, ty));
            }
            inferred
        };
        for (field, ty) in inferred_fields {
            state.insert(format!("{name}[0].{field}"), ty);
            fields.push_str(&format!("f_{field}: {},", ty.rust_type()));
        }
        state.insert(format!("@dynamic:{name}"), Type::Bool);
        state.insert(format!("@generic:{name}"), Type::Bool);
        state.insert(format!("@localcollection:{name}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        result.push_str(&format!(
            "#[allow(non_camel_case_types)] struct GuppieDynamic_{name} {{ {fields} }}\nlet mut local_{name}: Vec<GuppieDynamic_{name}> = Vec::new();\n"
        ));
        return Ok(());
    }
    if state.contains_key(&format!("@recordarray:{expression}")) {
        let (parent, member) = optional_record_parent(expression, state)
            .context("record model array requires a nullable record")?;
        let group = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@recordarraygroup:{expression}:")))
            .context("missing record model array type")?
            .to_owned();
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
            state.insert(format!("{name}[0].{field}"), ty);
        }
        let fields = state
            .iter()
            .filter_map(|(key, ty)| {
                key.strip_prefix(&format!("{expression}[0]."))
                    .map(|field| (format!("{name}[0].{field}"), *ty))
            })
            .collect::<Vec<_>>();
        state.extend(fields);
        let references = state
            .keys()
            .filter_map(|key| {
                key.strip_prefix(&format!("@modelref:{expression}:"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        for reference in references {
            state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
        }
        let extras = state
            .keys()
            .filter_map(|key| {
                key.strip_prefix(&format!("@modelextra:{expression}:"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        for extra in extras {
            state.insert(format!("@modelextra:{name}:{extra}"), Type::Bool);
        }
        for marker in [
            "@dynamic",
            "@localcollection",
            "@localmodel",
            "@sharedarray",
            "@optionalarray",
        ] {
            state.insert(format!("{marker}:{name}"), Type::Bool);
        }
        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        result.push_str(&format!(
            "let mut local_{name} = {}.as_ref().map(|record| record{}.clone());\n",
            field(parent),
            field(member).trim_start_matches("self")
        ));
        return Ok(());
    }
    if identifier(expression) && state.contains_key(&format!("@sharedarray:{expression}")) {
        let prefix = format!("{expression}[0].");
        let fields = state
            .iter()
            .filter_map(|(key, ty)| {
                key.strip_prefix(&prefix)
                    .map(|field| (format!("{name}[0].{field}"), *ty))
            })
            .collect::<Vec<_>>();
        state.extend(fields);
        let references = state
            .keys()
            .filter_map(|key| {
                key.strip_prefix(&format!("@modelref:{expression}:"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        for reference in references {
            state.insert(format!("@modelref:{name}:{reference}"), Type::Bool);
        }
        let extras = state
            .keys()
            .filter_map(|key| {
                key.strip_prefix(&format!("@modelextra:{expression}:"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        for extra in extras {
            state.insert(format!("@modelextra:{name}:{extra}"), Type::Bool);
        }
        let group = shared_collection_type(expression, state)
            .context("missing shared model collection type")?
            .to_owned();
        for marker in [
            "@dynamic",
            "@localcollection",
            "@localmodel",
            "@sharedarray",
        ] {
            state.insert(format!("{marker}:{name}"), Type::Bool);
        }
        if state.contains_key(&format!("@optionalarray:{expression}")) {
            state.insert(format!("@optionalarray:{name}"), Type::Bool);
        }
        state.insert(format!("@shared:{name}:{group}"), Type::Bool);
        state.insert(format!("@arrayalias:{name}:{expression}"), Type::Bool);
        state.insert(format!("{name}.length"), Type::Number);
        result.push_str(&format!(
            "let mut local_{name} = local_{expression}.clone();\n"
        ));
        return Ok(());
    }
    if identifier(expression)
        && (shape_type(expression, state).is_some()
            || state.get(expression) == Some(&Type::OptionalRecord)
            || state.contains_key(&format!("@localrecord:{expression}")))
    {
        let remaining = remaining;
        ensure!(
            !loop_local_written(remaining, name),
            "native record alias {name} cannot be reassigned"
        );
        ensure!(
            !loop_local_written(remaining, expression),
            "record {expression} cannot be replaced while alias {name} is in scope"
        );
        if !state.contains_key(&format!("@localrecord:{expression}")) {
            ensure!(
                !may_replace_record(
                    remaining,
                    expression,
                    actions,
                    &mut BTreeSet::new(),
                    &mut BTreeMap::new()
                ),
                "an action call may replace record {expression} while alias {name} is in scope"
            );
        }
        bindings.insert(name.to_owned(), expression.to_owned());
        return Ok(());
    }
    if let Some((root, index)) = expression.split_once('[') {
        if let Some(index) = index.strip_suffix(']') {
            if state.contains_key(&format!("@dynamic:{root}")) {
                ensure!(
                    !state.contains_key(&format!("@readonlycollection:{root}")),
                    "read-only local record arrays cannot be aliased"
                );
                let remaining = remaining;
                ensure!(
                    !loop_local_written(remaining, name),
                    "native collection alias {name} cannot be reassigned"
                );
                if state.contains_key(&format!("@recordarray:{root}")) {
                    let (parent, _) =
                        optional_record_parent(root, state).expect("record array path");
                    ensure!(
                        !may_replace_record(
                            remaining,
                            parent,
                            actions,
                            &mut BTreeSet::new(),
                            &mut BTreeMap::new()
                        ),
                        "cannot replace record {parent} while collection alias {name} is in scope"
                    );
                }
                if state.contains_key(&format!("@recordarray:{root}"))
                    || state.contains_key(&format!("@optionalarray:{root}"))
                {
                    validate_record_array_lifetimes(remaining, state, actions, bindings)
                        .with_context(|| format!("while collection alias {name} is in scope"))?;
                }
                validate_dynamic_alias_scope(remaining, state, actions, root)
                    .with_context(|| format!("while collection alias {name} is in scope"))?;
                state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                let (ty, index) = compile_expression(index, state, input, input_names)?;
                ensure!(ty == Type::Number, "collection index must be numeric");
                *budget = budget.checked_add(1).context("alias expansion overflow")?;
                ensure!(
                    *budget <= 4096,
                    "native loop expansion exceeds 4096 iterations"
                );
                let mut local = format!("guppie_alias_index_{}", *budget);
                while state.contains_key(&local) || bindings.contains_key(&local) {
                    local.push('_');
                }
                state.insert(local.clone(), Type::Number);
                state.insert(format!("@local:{local}"), Type::Number);
                let collection = collection_access(root, state);
                result.push_str(&format!(
                    "let local_{local} = guppie_index({index}, {collection}.len(), {root:?})? as f64;\n"
                ));
                bindings.insert(name.to_owned(), format!("{root}[{local}]"));
                return Ok(());
            }
        }
    }
    if expression.starts_with('{') {
        if let Some(group) = state.keys().find_map(|key| {
            key.strip_prefix(&format!("@localmodelrecord:{name}:"))
                .map(str::to_owned)
        }) {
            let fields = object_fields(expression)?;
            state.insert(format!("@sharedrecord:{name}"), Type::Bool);
            state.insert(format!("@sharedrecordtype:{name}:{group}"), Type::Bool);
            let mut extras = BTreeMap::new();
            for key in state.keys() {
                let Some((source, field)) = key
                    .strip_prefix("@modelextra:")
                    .and_then(|value| value.split_once(':'))
                else {
                    continue;
                };
                if shared_collection_type(source, state) == Some(group.as_str()) {
                    extras.insert(field.to_owned(), state[&format!("{source}[0].{field}")]);
                }
            }
            for (field, ty) in extras {
                state.insert(format!("{name}[0].{field}"), ty);
                state.insert(format!("{name}.{field}"), ty);
                state.insert(format!("@modelextra:{name}:{field}"), Type::Bool);
            }
            let instance = compile_model_item(name, expression, state, input, input_names)?;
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
                let ty = if model_optional_bit(field).is_some() && !fields.contains_key(field) {
                    ty.optional().expect("model field is scalar")
                } else {
                    ty
                };
                state.insert(format!("{name}.{field}"), ty);
            }
            state.insert(format!("@localrecord:{name}"), Type::Bool);
            result.push_str(&format!(
                "let local_{name} = std::rc::Rc::new(std::cell::RefCell::new({instance}));\n"
            ));
            return Ok(());
        }
        let fields = object_fields(expression)?;
        ensure!(!fields.is_empty(), "native local records must not be empty");
        if let Some(target) = local_transfer_target(remaining, name, state)? {
            let record_type = shape_type(&target, state)
                .context("local record transfer requires an inferred destination shape")?
                .to_owned();
            let prefix = format!("{target}.");
            ensure!(
                !state.keys().any(|key| {
                    [
                        "@omittedscalar:",
                        "@omittedrecord:",
                        "@nestedrecordsource:",
                        "@capturerecord:",
                        "@recordgeneric:",
                        "@recordarray:",
                    ]
                    .iter()
                    .any(|marker| key.starts_with(&format!("{marker}{prefix}")))
                }),
                "local record transfer requires a non-nullable fixed field schema"
            );
            let mut mapped = Vec::new();
            for (key, ty) in state.iter() {
                if key.starts_with(&prefix) || key.starts_with(&format!("{target}[")) {
                    ensure!(
                        !matches!(
                            ty,
                            Type::OptionalBool
                                | Type::OptionalNumber
                                | Type::OptionalString
                                | Type::OptionalRecord
                        ),
                        "local record transfer requires non-null scalar fields"
                    );
                    mapped.push((format!("{name}{}", &key[target.len()..]), *ty));
                }
                for marker in [
                    "@shape:",
                    "@member:",
                    "@nestedrecords:",
                    "@nestedstrings:",
                    "@fixed:",
                ] {
                    if let Some(path) = key.strip_prefix(marker) {
                        if let Some(suffix) = path.strip_prefix(&target) {
                            if suffix.starts_with(['.', '[', ':']) || suffix.is_empty() {
                                mapped.push((format!("{marker}{name}{suffix}"), *ty));
                            }
                        }
                    }
                }
            }
            state.extend(mapped);
            state.insert(format!("@shape:{name}:{record_type}"), Type::Bool);
            state.insert(format!("@localrecord:{name}"), Type::Bool);
            state.insert(format!("@local:{name}"), Type::Bool);
            state.insert(format!("@localtransfer:{name}:{target}"), Type::Bool);
            let value = compile_shape_expression(expression, name, state, input, input_names, 0)?;
            result.push_str(&format!(
                "#[allow(unused_mut)] let mut local_{name} = {value};\n"
            ));
            return Ok(());
        }
        if fields
            .values()
            .any(|value| value.trim_start().starts_with('['))
        {
            let record_type = format!("GuppieLocal_{name}");
            let mut definitions = String::new();
            let mut types = String::new();
            state.insert(format!("@shape:{name}:{record_type}"), Type::Bool);
            state.insert(format!("@localrecord:{name}"), Type::Bool);
            state.insert(format!("@local:{name}"), Type::Bool);
            for (key, value) in &fields {
                let path = format!("{name}.{key}");
                state.insert(format!("@member:{name}:{key}"), Type::Bool);
                let value = value.trim();
                if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                    let items = expression_list(inner)?;
                    ensure!(
                        !items.is_empty(),
                        "local record array {path} requires a nonempty initializer"
                    );
                    ensure!(
                        items.len() <= 1024,
                        "local record array {path} exceeds capacity 1024"
                    );
                    if items[0].trim_start().starts_with('{') {
                        *budget = budget
                            .checked_add(1)
                            .context("local record expansion overflow")?;
                        ensure!(*budget <= 4096, "local record expansion exceeds 4096 steps");
                        let element_type = format!("GuppieNestedLocal_{}_{}", name, *budget);
                        let first = object_fields(items[0])?;
                        ensure!(
                            !first.is_empty(),
                            "local record array elements must not be empty"
                        );
                        let element_path = format!("{path}[0]");
                        state.insert(format!("@shape:{element_path}:{element_type}"), Type::Bool);
                        state.insert(format!("@nestedrecords:{path}:{element_type}"), Type::Bool);
                        let mut element_fields = String::new();
                        for (member, source) in first {
                            let (ty, _) = compile_expression(&source, state, input, input_names)?;
                            ensure!(
                                matches!(ty, Type::Bool | Type::Number | Type::String),
                                "local record array fields require non-null scalar values"
                            );
                            state.insert(format!("@member:{element_path}:{member}"), Type::Bool);
                            state.insert(format!("{element_path}.{member}"), ty);
                            element_fields.push_str(&format!("f_{member}: {},", ty.rust_type()));
                        }
                        definitions.push_str(&format!(
                            "#[allow(non_camel_case_types)] struct {element_type} {{ {element_fields} }}\n"
                        ));
                        types.push_str(&format!("f_{key}: Vec<{element_type}>,"));
                    } else {
                        state.insert(format!("@nestedstrings:{path}"), Type::Bool);
                        state.insert(path, Type::StringList);
                        types.push_str(&format!("f_{key}: Vec<String>,"));
                    }
                } else {
                    let (ty, _) = compile_expression(value, state, input, input_names)?;
                    ensure!(matches!(ty, Type::Bool | Type::Number | Type::String),
                        "native local record fields require non-null scalar values or literal arrays");
                    state.insert(path, ty);
                    types.push_str(&format!("f_{key}: {},", ty.rust_type()));
                }
            }
            definitions.push_str(&format!(
                "#[allow(non_camel_case_types)] struct {record_type} {{ {types} }}\n"
            ));
            let value = compile_shape_expression(expression, name, state, input, input_names, 0)?;
            result.push_str(&format!(
                "{definitions}#[allow(unused_mut)] let mut local_{name} = {value};\n"
            ));
            return Ok(());
        }
        let mut types = String::new();
        let mut values = String::new();
        let mut local_fields = Vec::new();
        let inner = expression
            .trim()
            .strip_prefix('{')
            .and_then(|v| v.strip_suffix('}'))
            .context("local record requires an object literal")?;
        for item in expression_list(inner)? {
            let (key, _) = item
                .split_once(':')
                .context("local record property needs a value")?;
            let key = key.trim();
            let key = if key.starts_with('"') {
                serde_json::from_str::<String>(key)?
            } else {
                key.to_owned()
            };
            let (ty, value) = compile_expression(&fields[&key], state, input, input_names)?;
            ensure!(
                matches!(ty, Type::Bool | Type::Number | Type::String),
                "native local record fields require non-null scalar values"
            );
            types.push_str(&format!("f_{key}: {},", ty.rust_type()));
            values.push_str(&format!("f_{key}: {value},"));
            local_fields.push((format!("{name}.{key}"), ty));
        }
        state.extend(local_fields);
        state.insert(format!("@localrecord:{name}"), Type::Bool);
        result.push_str(&format!(
            "#[allow(non_camel_case_types)] struct GuppieLocal_{name} {{ {types} }}\n#[allow(unused_mut)] let mut local_{name} = GuppieLocal_{name} {{ {values} }};\n"
        ));
        return Ok(());
    }
    let implicit_number =
        identifier(expression) && state.contains_key(&format!("@implicitnumber:{expression}"));
    let (ty, expression) = compile_expression(expression, state, input, input_names)?;
    ensure!(
        matches!(
            ty,
            Type::Bool | Type::Number | Type::String | Type::OptionalVoxelWorld | Type::SideLevel
                | Type::OptionalNumber
        ) || implicit_number && ty == Type::OptionalNumber,
        "native local {name} requires non-null scalar values, voxel worlds, or side_level results (got {ty:?})"
    );
    if implicit_number {
        state.insert(format!("@implicitnumber:{name}"), Type::Bool);
    }
    if ty == Type::SideLevel {
        if validate_side_level_scenery_loop(remaining, name)? {
            state.insert(format!("@sidelevelsceneryloop:{name}"), Type::Bool);
        }
        state.insert(format!("@localsidelevel:{name}"), Type::Bool);
    }
    state.insert(name.to_owned(), ty);
    state.insert(format!("@local:{name}"), ty);
    let mutable = if ty == Type::SideLevel || loop_local_written(remaining, name) {
        "mut "
    } else {
        ""
    };
    result.push_str(&format!("let {mutable}local_{name} = {expression};\n"));
    Ok(())
}
