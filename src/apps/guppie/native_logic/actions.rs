//! Action compilation for native Guppie logic.

use super::{
    array_length, assignment, audio_asset_argument, call_parts,
    collect_action_names, collection_access, collection_access_mut, compile_expression,
    compile_generic_item, compile_model_item, compile_record_expression, compile_shape_expression,
    compile_side_level_scenery_loop, constant_loop_number, contains_action_call,
    convert_expression, dynamic_statement, expression_list, field, find_collection_items,
    find_local_array_aliases, find_local_collection_writes, fixed_array_paths, identifier,
    loop_local_written, may_replace_record, model_builtin_field, model_optional_bit, mutates_name,
    object_fields, optional_record_parent, push_arguments, range_loop_names, references_name,
    shape_type, shared_collection_type, side_level_collection_schema, state_access,
    state_identifier, substitute_loop_names, validate_copied_array_argument,
    validate_dynamic_alias_scope, validate_dynamic_loop, validate_dynamic_loop_transfer,
    validate_dynamic_loop_transfer_for_snapshot, validate_record_array_lifetimes,
    validate_side_level_scenery_loop, ActionDefinition, ActionStep, BTreeMap, BTreeSet, HashMap,
    Result, StateGuard, Type,
};
use super::expression::compile_condition;
use anyhow::{bail, ensure, Context};

mod calls;
mod locals;

use calls::compile_call;
use locals::compile_local;

pub(super) fn clear_continue_label(state: &mut StateGuard<'_>) {
    state.remove_prefix("@continue_label:");
}

fn clear_break_label(state: &mut StateGuard<'_>) {
    state.remove_prefix("@break_label:");
}

fn set_continue_label(state: &mut StateGuard<'_>, label: &str) {
    clear_continue_label(state);
    state.insert(format!("@continue_label:{label}"), Type::Bool);
}

fn set_break_label(state: &mut StateGuard<'_>, label: &str) {
    clear_break_label(state);
    state.insert(format!("@break_label:{label}"), Type::Bool);
}

pub(super) fn compile_steps(
    steps: &[ActionStep],
    state: &mut BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    sounds: &BTreeSet<String>,
    music: &BTreeSet<String>,
    input: bool,
    calls: &mut BTreeSet<String>,
    input_names: &mut BTreeSet<String>,
    bindings: &BTreeMap<String, String>,
    in_loop: bool,
    budget: &mut usize,
) -> Result<String> {
    let mut result = String::new();
    let mut scoped_state = StateGuard::new(state);
    let state = &mut scoped_state;
    let mut scoped_bindings = bindings.clone();
    let bindings = &mut scoped_bindings;
    let dynamic = state.contains_key("@checked");
    if !state.contains_key("@implicitlocalsinitialized") {
        state.insert("@implicitlocalsinitialized".to_owned(), Type::Bool);
        let mut locals = BTreeSet::new();
        let mut references = BTreeSet::new();
        let mut assignments = BTreeMap::new();
        collect_action_names(steps, &mut locals, &mut references, &mut assignments)?;
        let mut inferred = BTreeMap::new();
        {
            let mut scope = state.scoped();
            for (name, expressions) in assignments {
                if scope.contains_key(&name) || !references.contains(&name) {
                    continue;
                }
                let types = expressions
                    .iter()
                    .filter_map(|expression| {
                        compile_expression(expression, &scope, input, input_names)
                            .ok()
                            .map(|(ty, _)| match ty {
                                Type::OptionalBool => Type::Bool,
                                Type::OptionalNumber => Type::Number,
                                Type::OptionalString => Type::String,
                                other => other,
                            })
                    })
                    .filter(|ty| matches!(ty, Type::Bool | Type::Number | Type::String))
                    .collect::<BTreeSet<_>>();
                if types.len() == 1 {
                    let ty = *types.first().expect("one implicit local scalar type");
                    inferred.insert(name.clone(), ty);
                    scope.insert(name, ty);
                }
            }
        }
        for (name, ty) in inferred {
            state.insert(name.clone(), ty);
            state.insert(format!("@local:{name}"), ty);
            let initial = match ty {
                Type::Bool => "false",
                Type::Number => "0.0_f64",
                Type::String => "String::new()",
                _ => unreachable!("only scalar locals are inferred"),
            };
            result.push_str(&format!("let mut local_{name} = {initial};\n"));
        }
    }
    for (step_index, step) in steps.iter().enumerate() {
        match step {
            ActionStep::Statement(raw) => {
                let substituted = if raw.trim().starts_with("call ") {
                    raw.clone()
                } else {
                    substitute_loop_names(raw, bindings)
                };
                let statement = substituted.trim();
                if statement.starts_with('#') {
                    continue;
                }
                let implicit_local = assignment(statement).and_then(|(name, _, _)| {
                    (identifier(name)
                        && !state.contains_key(name)
                        && !bindings.contains_key(name)
                        && references_name(&steps[step_index + 1..], name)
                        && shape_type(name, state).is_none()
                        && array_length(name, state).is_none()
                        && !state.contains_key(&format!("@dynamic:{name}"))
                        && !state.contains_key(&format!("@map:{name}"))
                        && !state.keys().any(|key| {
                            key.starts_with(&format!("{name}."))
                                || key.starts_with(&format!("{name}["))
                        }))
                    .then_some(statement)
                });
                if let Some((_, _, source)) = implicit_local.and_then(assignment) {
                    ensure!(
                        !state.contains_key(&format!("@implicitrecord:{source}")),
                        "an alias of implicit record {source} requires an explicit local"
                    );
                }
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                    .or(implicit_local)
                {
                    compile_local(
                        declaration,
                        &steps[step_index + 1..],
                        state,
                        actions,
                        input,
                        input_names,
                        bindings,
                        budget,
                        &mut result,
                    )?;
                } else if statement == "continue" {
                    if let Some(label) = state
                        .keys()
                        .find_map(|key| key.strip_prefix("@continue_label:"))
                    {
                        result.push_str(&format!("break '{label};\n"));
                    } else {
                        ensure!(in_loop, "continue requires a loop");
                        result.push_str("continue;\n");
                    }
                } else if statement == "stop" {
                    if in_loop {
                        if let Some(label) = state
                            .keys()
                            .find_map(|key| key.strip_prefix("@break_label:"))
                        {
                            result.push_str(&format!("break '{label};\n"));
                        } else {
                            result.push_str("break;\n");
                        }
                    } else if dynamic {
                        result.push_str("return Ok(());\n");
                    } else {
                        result.push_str("return;\n");
                    }
                } else if let Some(condition) = statement.strip_prefix("stop when ") {
                    let expr = compile_condition(condition, state, input, input_names)
                        .context("stop when requires a boolean")?;
                    let stop = if in_loop {
                        state
                            .keys()
                            .find_map(|key| key.strip_prefix("@break_label:"))
                            .map_or_else(|| "break;".to_owned(), |label| format!("break '{label};"))
                    } else if dynamic {
                        "return Ok(());".to_owned()
                    } else {
                        "return;".to_owned()
                    };
                    result.push_str(&format!("if {expr} {{ {stop} }}\n"));
                } else if let Some(call) = statement.strip_prefix("call ") {
                    compile_call(
                        call,
                        state,
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        bindings,
                        budget,
                        dynamic,
                        &mut result,
                    )
                    .with_context(|| format!("call {call}"))?;
                } else if statement == "music.stop" || statement == "music.stop()" {
                    result.push_str("self.f_audio_events.push(\"music.stop\\0\".to_owned());\n");
                } else if statement == "music.pause" || statement == "music.pause()" {
                    result.push_str("self.f_audio_events.push(\"music.pause\\0\".to_owned());\n");
                } else if statement == "music.resume" || statement == "music.resume()" {
                    result.push_str("self.f_audio_events.push(\"music.resume\\0\".to_owned());\n");
                } else if let Some((target, op, expression)) =
                    assignment(statement).filter(|(target, _, _)| *target == "music.tempo")
                {
                    ensure!(op == "=", "{target} requires simple assignment");
                    let (ty, value) = compile_expression(expression, state, input, input_names)?;
                    ensure!(ty == Type::Number, "music.tempo requires a number");
                    result.push_str(&format!(
                        "{{ let tempo = {value}; if tempo.is_finite() {{ self.f_audio_events.push(format!(\"music.tempo\\0{{}}\", tempo)); }} }}\n"
                    ));
                } else if statement.starts_with("sound.play ")
                    || statement.starts_with("sound.play(")
                {
                    let argument = audio_asset_argument(statement, "sound.play")?
                        .context("invalid sound.play call")?;
                    let args = expression_list(argument)?;
                    ensure!(
                        args.len() == 1 && !args[0].trim().is_empty(),
                        "sound.play requires one sound name"
                    );
                    if let Ok(name) = serde_json::from_str::<String>(args[0].trim()) {
                        ensure!(!name.trim().is_empty(), "audio asset name cannot be empty");
                        let name = name.to_lowercase();
                        ensure!(sounds.contains(&name), "unknown sound {name}");
                        result.push_str(&format!(
                            "self.f_audio_events.push({:?}.to_owned());\n",
                            format!("sound.play\0{name}")
                        ));
                    } else {
                        let (ty, expression) =
                            compile_expression(args[0], state, input, input_names)?;
                        ensure!(
                            ty == Type::String,
                            "sound.play requires a string asset name"
                        );
                        let arms = sounds
                            .iter()
                            .map(|name| {
                                let event = format!("sound.play\0{name}");
                                format!(
                                    "{name:?} => self.f_audio_events.push({event:?}.to_owned()),"
                                )
                            })
                            .collect::<String>();
                        result.push_str(&format!(
                            "{{ let audio_name = {expression}; let audio_name = audio_name.trim(); let audio_name = if audio_name.len() >= 2 && ((audio_name.starts_with('\"') && audio_name.ends_with('\"')) || (audio_name.starts_with('\\'') && audio_name.ends_with('\\''))) {{ &audio_name[1..audio_name.len()-1] }} else {{ audio_name }}; let audio_name = audio_name.trim().to_lowercase(); match audio_name.as_str() {{ {arms} _ => return Err(format!(\"unknown sound asset {{}}\", audio_name)), }} }}\n"
                        ));
                    }
                } else if statement.starts_with("music.play ")
                    || statement.starts_with("music.play(")
                {
                    let argument = audio_asset_argument(statement, "music.play")?
                        .context("invalid music.play call")?;
                    let args = expression_list(argument)?;
                    ensure!(
                        (1..=3).contains(&args.len())
                            && args.iter().all(|arg| !arg.trim().is_empty()),
                        "music.play requires a track and optional start beat and fade"
                    );
                    let argument = args[0].trim();
                    let mut numeric = Vec::new();
                    for arg in &args[1..] {
                        let (ty, value) = compile_expression(arg, state, input, input_names)?;
                        ensure!(
                            ty == Type::Number,
                            "music.play start beat and fade must be numbers"
                        );
                        numeric.push(value);
                    }
                    let options = if numeric.is_empty() {
                        String::new()
                    } else {
                        let beat = &numeric[0];
                        let fade = numeric.get(1).map_or("0.0_f64", String::as_str);
                        format!("let beat = {beat}; let fade = {fade}; let beat = if beat.is_finite() {{ beat }} else {{ 0.0 }}; let fade = if fade.is_finite() {{ fade }} else {{ 0.0 }}; ")
                    };
                    if let Ok(name) = serde_json::from_str::<String>(argument) {
                        let name = name.to_lowercase();
                        ensure!(music.contains(&name), "unknown music {name}");
                        let event = format!("music.play\0{name}");
                        if numeric.is_empty() {
                            result.push_str(&format!(
                                "self.f_audio_events.push({event:?}.to_owned());\n"
                            ));
                        } else {
                            result.push_str(&format!("{{ {options} self.f_audio_events.push(format!(\"{{}}\\0{{}}\\0{{}}\", {event:?}, beat, fade)); }}\n"));
                        }
                    } else {
                        let (ty, expression) =
                            compile_expression(argument, state, input, input_names)?;
                        ensure!(
                            ty == Type::String,
                            "music.play requires a string asset name"
                        );
                        let mut names = music.iter().collect::<Vec<_>>();
                        names.sort();
                        let arms = names
                            .into_iter()
                            .map(|name| {
                                let event = format!("music.play\0{name}");
                                if numeric.is_empty() {
                                    format!("{name:?} => self.f_audio_events.push({event:?}.to_owned()),")
                                } else {
                                    format!("{name:?} => self.f_audio_events.push(format!(\"{{}}\\0{{}}\\0{{}}\", {event:?}, beat, fade)),")
                                }
                            })
                            .collect::<String>();
                        result.push_str(&format!(
                            "{{ let audio_track = {expression}; {options} match audio_track.as_str() {{ {arms} _ => self.f_collection_error = Some(format!(\"unknown music asset {{}}\", audio_track)), }} }}\n"
                        ));
                    }
                } else if let Some((root, value)) = push_arguments(statement)?
                    .filter(|(root, _)| state.contains_key(&format!("@localstringlist:{root}")))
                {
                    ensure!(
                        !statement.starts_with("array.push("),
                        "local string arrays require method-style push"
                    );
                    let (ty, value) = compile_expression(value, state, input, input_names)?;
                    ensure!(
                        ty == Type::String,
                        "local string array {root} requires string values"
                    );
                    result.push_str(&format!("local_{root}.push({value});\n"));
                } else if let Some(compiled) =
                    dynamic_statement(statement, state, input, input_names)?
                {
                    if push_arguments(statement)?.is_some_and(|(root, _)| {
                        state.contains_key(&format!("@localcollection:{root}"))
                    }) {
                        ensure!(
                            !statement.starts_with("array.push("),
                            "local collections require method-style push"
                        );
                        *budget = budget
                            .checked_add(1)
                            .context("local collection expansion overflow")?;
                        ensure!(
                            *budget <= 1024,
                            "local collection construction exceeds 1024 expanded steps"
                        );
                    }
                    result.push_str(&compiled);
                } else if let Some((target, op, expression)) = assignment(statement) {
                    if let Some((root, member)) = target.rsplit_once('.') {
                        if let Some(expected) = state.get(&format!("@map:{root}")) {
                            ensure!(identifier(member), "invalid native map property");
                            ensure!(
                                op == "=",
                                "native map assignment does not support compound operators"
                            );
                            let (ty, value) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(ty == *expected, "type mismatch assigning {target}");
                            let access = state_access(root, state, true);
                            result.push_str(&format!(
                                "{{ let value = {value}; {access}.insert(String::from({member:?}), value); }}\n"
                            ));
                            continue;
                        }
                    }
                    if let Some((root, field)) = target
                        .split_once(".boss.")
                        .filter(|(root, _)| state.contains_key(&format!("@localsidelevel:{root}")))
                    {
                        let expected = side_level_collection_schema("entities")
                            .and_then(|schema| schema.get(field).copied())
                            .with_context(|| {
                                format!("unsupported side_level boss field {field}")
                            })?;
                        let (ty, value) =
                            compile_expression(expression, state, input, input_names)?;
                        let value = convert_expression(expected, ty, value)
                            .with_context(|| format!("type mismatch assigning {target}"))?;
                        ensure!(
                            op == "=" || expected == Type::Number,
                            "compound assignment requires a number"
                        );
                        let update = if op == "=" {
                            "let updated = value;".to_owned()
                        } else {
                            let operator = op
                                .strip_suffix('=')
                                .context("invalid boss field assignment")?;
                            format!(
                                "let current = boss.get({field:?}).and_then(|value| value.as_f64()).ok_or_else(|| String::from({:?}))?; let updated = current {operator} value;",
                                format!("missing SideLevel boss field {field}")
                            )
                        };
                        let json_value = if expected == Type::Number {
                            format!(
                                "serde_json::Value::Number(serde_json::Number::from_f64(updated).ok_or_else(|| String::from({:?}))?)",
                                format!("non-finite SideLevel boss field {field}")
                            )
                        } else {
                            "serde_json::Value::from(updated)".to_owned()
                        };
                        result.push_str(&format!(
                            "{{ if local_{root}.boss.is_none() {{ return Err(String::from(\"cannot assign a null SideLevel boss\")); }} let value = {value_expr}; let boss = local_{root}.boss.as_ref().ok_or_else(|| String::from(\"invalid SideLevel boss\"))?; {update} boss.set({field:?}, {json_value})?; }}\n",
                            value_expr = value
                        ));
                        continue;
                    }
                    if state.get(target) == Some(&Type::OptionalRecord) {
                        ensure!(op == "=", "nullable records require simple assignment");
                        if state.contains_key(&format!("@implicitrecord:{target}")) {
                            ensure!(
                                expression.trim_start().starts_with('{'),
                                "implicit flat records require literal replacement"
                            );
                        }
                        if state.contains_key(&format!("@modelstate:{target}")) {
                            let instance =
                                compile_model_item(target, expression, state, input, input_names)?;
                            result.push_str(&format!("self.f_{target} = Some({instance});\n"));
                            continue;
                        }
                        if state.contains_key(&format!("@hostrecord:{target}")) {
                            let expression = expression.trim();
                            let value = if expression == "null" {
                                "None".to_owned()
                            } else if state.contains_key(&format!("@hostrecord:{expression}")) {
                                format!("self.f_{expression}.clone()")
                            } else if expression.starts_with('{') {
                                let mut inserts = String::new();
                                for (member, source) in object_fields(expression)? {
                                    let expected = *state
                                        .get(&format!("{target}.{member}"))
                                        .with_context(|| {
                                            format!(
                                                "cannot infer host record field {target}.{member}"
                                            )
                                        })?;
                                    let (ty, value) =
                                        compile_expression(&source, state, input, input_names)?;
                                    ensure!(
                                        ty == Type::Null || ty.optional() != Some(ty),
                                        "nullable field values cannot be copied into host record literals"
                                    );
                                    let value = convert_expression(expected, ty, value)
                                        .with_context(|| {
                                            format!("type mismatch assigning {target}.{member}")
                                        })?;
                                    let finite = if expected == Type::OptionalNumber {
                                        format!(
                                            "if value.is_some_and(|value| !value.is_finite()) {{ return Err(String::from({:?})); }}",
                                            format!("non-finite host record field {target}.{member}")
                                        )
                                    } else {
                                        String::new()
                                    };
                                    inserts.push_str(&format!(
                                        "{{ let value: {} = {value}; {finite} fields.insert(String::from({member:?}), serde_json::to_value(value).map_err(|error| error.to_string())?); }}",
                                        expected.rust_type()
                                    ));
                                }
                                format!("{{ let mut fields = serde_json::Map::new(); {inserts} Some(shared_record::SharedRecord::from_json(serde_json::Value::Object(fields))?) }}")
                            } else if let Some((root, "boss")) = expression.split_once('.') {
                                ensure!(
                                    state.contains_key(&format!("@localsidelevel:{root}")),
                                    "host record assignment requires a compatible host record"
                                );
                                format!("local_{root}.boss.clone()")
                            } else {
                                bail!("host record assignment requires a scalar object literal, compatible host record, or null");
                            };
                            result.push_str(&format!("self.f_{target} = {value};\n"));
                            continue;
                        }
                        let expression = compile_record_expression(
                            expression,
                            target,
                            state,
                            input,
                            input_names,
                            0,
                        )?;
                        let expression = if state
                            .contains_key(&format!("@sharedimplicitrecord:{target}"))
                        {
                            format!("({expression}).map(|value| std::rc::Rc::new(std::cell::RefCell::new(value)))")
                        } else {
                            expression
                        };
                        result.push_str(&format!("{} = {expression};\n", field(target)));
                        continue;
                    }
                    if let Some((root, member)) = target.split_once('.') {
                        if state.contains_key(&format!("@hostrecord:{root}")) {
                            let expected = *state
                                .get(target)
                                .with_context(|| format!("unknown host record field {target}"))?;
                            let (ty, value) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(
                                ty == Type::Null || ty.optional() != Some(ty) || ty == expected,
                                "nullable field values cannot be copied into host records"
                            );
                            ensure!(
                                ty == Type::Null || ty.optional() == Some(expected),
                                "type mismatch assigning {target}"
                            );
                            ensure!(
                                op == "="
                                    || (expected == Type::OptionalNumber && ty == Type::Number),
                                "compound host record assignment requires a number"
                            );
                            let update = if op == "=" {
                                let value = convert_expression(expected, ty, value)?;
                                format!("let updated: {} = {value};", expected.rust_type())
                            } else {
                                let operator =
                                    op.strip_suffix('=').context("invalid assignment")?;
                                format!("let value = {value}; let current = guppie_record_number(&self.f_{root}, {member:?})?.ok_or_else(|| String::from({:?}))?; let updated = Some(current {operator} value);",
                                    format!("missing host record field {target}"))
                            };
                            let finite = if expected == Type::OptionalNumber {
                                format!("if updated.is_some_and(|value| !value.is_finite()) {{ return Err(String::from({:?})); }}",
                                    format!("non-finite host record field {target}"))
                            } else {
                                String::new()
                            };
                            result.push_str(&format!(
                                "{{ {update} {finite} let object = self.f_{root}.as_ref().ok_or_else(|| String::from({:?}))?; object.set({member:?}, serde_json::to_value(updated).map_err(|error| error.to_string())?)?; }}\n",
                                format!("cannot assign a null host record {root}")
                            ));
                            continue;
                        }
                    }
                    if shape_type(target, state).is_some()
                        || state.contains_key(&format!("@map:{target}"))
                        || state.contains_key(&format!("@nestedstrings:{target}"))
                        || state
                            .keys()
                            .any(|key| key.starts_with(&format!("@nestedrecords:{target}:")))
                        || state
                            .keys()
                            .any(|key| key.starts_with(&format!("@fixed:{target}:")))
                    {
                        ensure!(
                            op == "=",
                            "structured replacement requires simple assignment"
                        );
                        if state.contains_key(&format!("@sharedstate:{target}")) {
                            let expression = expression.trim();
                            if state.contains_key(&format!("@sharedstate:{expression}")) {
                                let target_group = state.keys().find_map(|key| {
                                    key.strip_prefix(&format!("@sharedgroup:{target}:"))
                                });
                                let source_group = state.keys().find_map(|key| {
                                    key.strip_prefix(&format!("@sharedgroup:{expression}:"))
                                });
                                ensure!(
                                    target_group == source_group,
                                    "shared record assignment requires compatible state records"
                                );
                                result.push_str(&format!(
                                    "self.f_{target} = self.f_{expression}.clone();\n"
                                ));
                            } else {
                                let value = compile_shape_expression(
                                    expression,
                                    target,
                                    state,
                                    input,
                                    input_names,
                                    0,
                                )?;
                                result.push_str(&format!(
                                    "{{ let value = {value}; self.f_{target} = std::rc::Rc::new(std::cell::RefCell::new(value)); }}\n"
                                ));
                            }
                            continue;
                        }
                        let expression = compile_shape_expression(
                            expression,
                            target,
                            state,
                            input,
                            input_names,
                            0,
                        )?;
                        let access = state_access(target, state, true);
                        result.push_str(&format!(
                            "{{ let value = {expression}; {access} = value; }}\n"
                        ));
                        continue;
                    }
                    if let Some(root) = target.strip_suffix(".length") {
                        ensure!(
                            !state.contains_key(&format!("@dynamic:{root}")),
                            "dynamic collection length is read-only"
                        );
                        ensure!(
                            array_length(root, state).is_none(),
                            "state array length is read-only"
                        );
                    }
                    if state.contains_key(&format!("@dynamic:{target}")) {
                        if state.contains_key(&format!("@implicitcollection:{target}")) {
                            ensure!(op == "=", "invalid implicit collection assignment");
                            if expression.trim() == "[]" {
                                let value = if state
                                    .contains_key(&format!("@implicitsharedarray:{target}"))
                                {
                                    "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))"
                                } else {
                                    "Vec::new()"
                                };
                                result.push_str(&format!("self.f_{target} = Some({value});\n"));
                                continue;
                            }
                            ensure!(
                                state.contains_key(&format!("@generic:{target}")),
                                "implicit model collections only support replacement with []"
                            );
                            let items = expression_list(
                                expression
                                    .trim()
                                    .strip_prefix('[')
                                    .and_then(|value| value.strip_suffix(']'))
                                    .context("implicit collections require an array literal")?,
                            )?;
                            ensure!(
                                items.len() <= 1024,
                                "implicit collection literal exceeds capacity 1024"
                            );
                            let values = items
                                .iter()
                                .map(|item| {
                                    compile_generic_item(target, item, state, input, input_names)
                                })
                                .collect::<Result<Vec<_>>>()?;
                            let value = format!("vec![{}]", values.join(", "));
                            let value =
                                if state.contains_key(&format!("@implicitsharedarray:{target}")) {
                                    format!("std::rc::Rc::new(std::cell::RefCell::new({value}))")
                                } else {
                                    value
                                };
                            result.push_str(&format!("self.f_{target} = Some({value});\n"));
                            continue;
                        }
                        ensure!(
                            !state.contains_key(&format!("@recordarray:{target}")),
                            "replacing a record model array is not supported"
                        );
                        let collection = collection_access(target, state);
                        let shared_array = state.contains_key(&format!("@sharedarray:{target}"));
                        let optional_array =
                            state.contains_key(&format!("@optionalarray:{target}"));
                        ensure!(op == "=", "invalid collection assignment");
                        if expression == "[]" {
                            if shared_array {
                                let value = "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))";
                                let value = if optional_array {
                                    format!("Some({value})")
                                } else {
                                    value.to_owned()
                                };
                                result.push_str(&format!("local_{target} = {value};\n"));
                            } else {
                                result.push_str(&format!("{collection}.clear();\n"));
                            }
                            continue;
                        }
                        if expression.trim_start().starts_with('[') {
                            let items = expression_list(
                                expression
                                    .trim()
                                    .strip_prefix('[')
                                    .and_then(|value| value.strip_suffix(']'))
                                    .context("invalid model collection literal")?,
                            )?;
                            ensure!(
                                items.len() <= 1024,
                                "model collection literal exceeds capacity 1024"
                            );
                            let generic = state.contains_key(&format!("@generic:{target}"));
                            let values = items
                                .iter()
                                .map(|item| {
                                    if generic {
                                        compile_generic_item(
                                            target,
                                            item,
                                            state,
                                            input,
                                            input_names,
                                        )
                                    } else {
                                        compile_model_item(target, item, state, input, input_names)
                                    }
                                })
                                .collect::<Result<Vec<_>>>()?;
                            let value = format!("vec![{}]", values.join(", "));
                            if shared_array {
                                let value =
                                    format!("std::rc::Rc::new(std::cell::RefCell::new({value}))");
                                let value = if optional_array {
                                    format!("Some({value})")
                                } else {
                                    value
                                };
                                result.push_str(&format!("local_{target} = {value};\n"));
                            } else {
                                result.push_str(&format!("{collection} = {value};\n"));
                            }
                            continue;
                        }
                        let side_level_collection =
                            expression.split_once('.').is_some_and(|(root, _)| {
                                state.contains_key(&format!("@localsidelevel:{root}"))
                            });
                        if side_level_collection {
                            let (ty, values) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(
                                ty == Type::SideLevelCollection,
                                "side_level collection assignment requires a collection result"
                            );
                            let property = expression
                                .split_once('.')
                                .map(|(_, property)| property)
                                .unwrap_or_default();
                            if matches!(
                                property,
                                "scenery" | "entities" | "checkpoints" | "pickups"
                            ) && state.contains_key(&format!("@dynamic:{target}"))
                                && !state.contains_key(&format!("@generic:{target}"))
                            {
                                let shared_model = shared_collection_type(target, state).is_some();
                                let item = if shared_model {
                                    "std::rc::Rc::new(std::cell::RefCell::new(guppie_model_from_json(item)?))"
                                } else {
                                    "guppie_model_from_json(item)?"
                                };
                                let value = format!(
                                    "{{ let items = {values}; if items.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} items.into_iter().map(|item| Ok({item})).collect::<Result<Vec<_>, String>>()? }}"
                                );
                                let collection = collection_access_mut(target, state);
                                result.push_str(&format!("{collection} = {value};\n"));
                                continue;
                            }
                            ensure!(
                                state.contains_key(&format!("@generic:{target}")),
                                "side_level {target} cannot be assigned to a 3D model collection"
                            );
                            ensure!(
                                !shared_array && !optional_array,
                                "side_level collection assignment does not support shared or optional targets"
                            );
                            let item_type = shared_collection_type(target, state).unwrap_or(target);
                            let value = format!(
                                "{{ let items = {values}; if items.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} items.into_iter().map(|item| serde_json::from_value::<GuppieDynamic_{item_type}>(item).map_err(|error| error.to_string())).collect::<Result<Vec<_>, String>>()? }}"
                            );
                            result.push_str(&format!("{collection} = {value};\n"));
                            continue;
                        }
                        if state.contains_key(&format!("@generic:{target}")) {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|value| value.strip_suffix(']'))
                            {
                                let items = expression_list(inner)?;
                                ensure!(
                                    items.len() <= 1024,
                                    "generic collection {target} exceeds capacity 1024"
                                );
                                *budget = budget
                                    .checked_add(items.len())
                                    .context("generic collection expansion overflow")?;
                                ensure!(
                                    *budget <= 1024,
                                    "generic collection construction exceeds 1024 expanded steps"
                                );
                                let items = items
                                    .iter()
                                    .map(|item| {
                                        compile_generic_item(
                                            target,
                                            item,
                                            state,
                                            input,
                                            input_names,
                                        )
                                    })
                                    .collect::<Result<Vec<_>>>()?;
                                result.push_str(&format!(
                                    "{collection} = vec![{}];\n",
                                    items.join(", ")
                                ));
                                continue;
                            }
                            if state.contains_key(&format!("@generic:{expression}"))
                                && state.contains_key(&format!("@localcollection:{expression}"))
                            {
                                let schema = |root: &str| {
                                    state
                                        .iter()
                                        .filter_map(|(key, ty)| {
                                            key.strip_prefix(&format!("{root}[0]."))
                                                .map(|field| (field.to_owned(), *ty))
                                        })
                                        .collect::<BTreeMap<_, _>>()
                                };
                                let target_schema = schema(target);
                                let source_schema = schema(expression);
                                ensure!(
                                    !target_schema.is_empty() && target_schema == source_schema,
                                    "local collection assignment requires a compatible flat record shape"
                                );
                                let fields = target_schema
                                    .iter()
                                    .map(|(field, ty)| {
                                        let value =
                                            if matches!(ty, Type::String | Type::OptionalString) {
                                                format!("item.f_{field}.clone()")
                                            } else {
                                                format!("item.f_{field}")
                                            };
                                        format!("f_{field}: {value}")
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                let target_type =
                                    shared_collection_type(target, state).unwrap_or(target);
                                let collection = collection_access_mut(target, state);
                                result.push_str(&format!(
                                    "{{ if local_{expression}.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} let value = local_{expression}.iter().map(|item| GuppieDynamic_{target_type} {{ {fields} }}).collect::<Vec<_>>(); {collection} = value; }}\n"
                                ));
                                continue;
                            }
                        }
                        if state.contains_key(&format!("@localcollection:{target}")) {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                            {
                                let items = expression_list(inner)?;
                                ensure!(
                                    items.len() <= 1024,
                                    "local collection {target} exceeds capacity 1024"
                                );
                                *budget = budget
                                    .checked_add(items.len())
                                    .context("local collection expansion overflow")?;
                                ensure!(
                                    *budget <= 1024,
                                    "local collection construction exceeds 1024 expanded steps"
                                );
                                let items = items
                                    .iter()
                                    .map(|item| {
                                        if state.contains_key(&format!("@generic:{target}")) {
                                            compile_generic_item(
                                                target,
                                                item,
                                                state,
                                                input,
                                                input_names,
                                            )
                                        } else {
                                            compile_model_item(
                                                target,
                                                item,
                                                state,
                                                input,
                                                input_names,
                                            )
                                        }
                                    })
                                    .collect::<Result<Vec<_>>>()?;
                                if shared_array {
                                    let value = format!(
                                        "std::rc::Rc::new(std::cell::RefCell::new(vec![{}]))",
                                        items.join(", ")
                                    );
                                    let value = if optional_array {
                                        format!("Some({value})")
                                    } else {
                                        value
                                    };
                                    result.push_str(&format!("local_{target} = {value};\n"));
                                } else {
                                    result.push_str(&format!(
                                        "{collection} = vec![{}];\n",
                                        items.join(", ")
                                    ));
                                }
                                continue;
                            }
                        }
                        if state.contains_key(&format!("@localmodel:{expression}"))
                            && !(shared_array
                                && state.contains_key(&format!("@sharedarray:{expression}")))
                        {
                            ensure!(
                                shared_collection_type(target, state).is_some()
                                    && shared_collection_type(target, state)
                                        == shared_collection_type(expression, state),
                                "model collection assignment requires a compatible local model array"
                            );
                            ensure!(
                                !state.contains_key(&format!("@sharedarray:{expression}"))
                                    && !state.contains_key(&format!("@optionalarray:{expression}")),
                                "assigning a shared or optional model array to a collection is not supported"
                            );
                            let collection = collection_access_mut(target, state);
                            let source = collection_access(expression, state);
                            result.push_str(&format!(
                                "{{ let items = {source}.clone(); if items.len() > 1024 {{ return Err(format!(\"{{}} exceeds capacity 1024\", {target:?})); }} {collection} = items; }}\n"
                            ));
                            continue;
                        }
                        if shared_array && state.contains_key(&format!("@sharedarray:{expression}"))
                        {
                            let fields = |root: &str| {
                                state
                                    .iter()
                                    .filter_map(|(key, ty)| {
                                        key.strip_prefix(&format!("{root}[0]."))
                                            .map(|field| (field.to_owned(), *ty))
                                    })
                                    .collect::<BTreeMap<_, _>>()
                            };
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
                                shared_collection_type(target, state)
                                    == shared_collection_type(expression, state)
                                    && fields(target) == fields(expression)
                                    && references(target) == references(expression),
                                "model array aliases require compatible collection types"
                            );
                            let source_optional =
                                state.contains_key(&format!("@optionalarray:{expression}"));
                            ensure!(optional_array || !source_optional,
                                "assigning a nullable model array to a non-null local is not supported");
                            let value = match (optional_array, source_optional) {
                                (true, false) => format!("Some(local_{expression}.clone())"),
                                _ => format!("local_{expression}.clone()"),
                            };
                            result.push_str(&format!("local_{target} = {value};\n"));
                            continue;
                        }
                        if let Some(args) = expression
                            .strip_prefix("remove_at(")
                            .and_then(|s| s.strip_suffix(')'))
                        {
                            let (source, index) = args
                                .split_once(',')
                                .context("remove_at requires an array and an index")?;
                            ensure!(
                                source.trim() == target,
                                "dynamic remove_at must use its target collection"
                            );
                            let (ty, index) =
                                compile_expression(index.trim(), state, input, input_names)?;
                            ensure!(ty == Type::Number, "remove_at index must be numeric");
                            if shared_array {
                                let new_array = "std::rc::Rc::new(std::cell::RefCell::new(items))";
                                let new_array = if optional_array {
                                    format!("Some({new_array})")
                                } else {
                                    new_array.to_owned()
                                };
                                let items = if optional_array {
                                    format!("local_{target}.as_ref().map(|array| array.borrow().clone()).unwrap_or_default()")
                                } else {
                                    format!("{collection}.clone()")
                                };
                                result.push_str(&format!(
                                    "{{ let index: f64 = {index}; let mut items = {items}; let index = index.trunc(); if index >= 0.0 && index < items.len() as f64 {{ items.remove(index as usize); }} local_{target} = {new_array}; }}\n"
                                ));
                            } else {
                                result.push_str(&format!(
                                    "{{ let index: f64 = {index}; let index = index.trunc(); if index >= 0.0 && index < {collection}.len() as f64 {{ {collection}.remove(index as usize); }} }}\n"
                                ));
                            }
                            continue;
                        }
                        let prefix = format!("{target}.slice(");
                        if let Some(args) = expression
                            .strip_prefix(&prefix)
                            .and_then(|value| value.strip_suffix(')'))
                        {
                            ensure!(
                                !optional_array,
                                "slice assignment on a nullable model array is not supported"
                            );
                            let args = expression_list(args)?;
                            ensure!(args.len() <= 2, "slice accepts at most two indices");
                            let mut indices = Vec::new();
                            for arg in args {
                                let (ty, value) =
                                    compile_expression(arg, state, input, input_names)?;
                                ensure!(ty == Type::Number, "slice index must be numeric");
                                indices.push(value);
                            }
                            let start = indices.first().map_or("0.0", String::as_str);
                            let end = indices.get(1).map_or("len as f64", String::as_str);
                            let items = if shared_array {
                                format!("let mut items = {collection}.clone();")
                            } else {
                                format!("let mut items = std::mem::take(&mut {collection});")
                            };
                            let assign = if shared_array {
                                format!(
                                    "local_{target} = std::rc::Rc::new(std::cell::RefCell::new(items));"
                                )
                            } else {
                                format!("{collection} = items;")
                            };
                            result.push_str(&format!(
                                "{{ let len = {collection}.len(); let start: f64 = {start}; let end: f64 = {end}; \
                                 let bound = |value: f64| {{ let value = if value.is_nan() {{ 0.0 }} else {{ value.trunc() }}; \
                                 if value < 0.0 {{ (len as f64 + value).max(0.0) as usize }} \
                                 else {{ value.min(len as f64) as usize }} }}; \
                                 let start = bound(start); let end = bound(end).max(start); \
                                 {items} items.drain(..start); items.truncate(end - start); {assign} }}\n"
                            ));
                            continue;
                        }
                        ensure!(
                            !state.contains_key(&format!("@generic:{target}")),
                            "generic dynamic collections support only [], remove_at, their own slice assignment, and push"
                        );
                        ensure!(
                            !state.contains_key(&format!("@localcollection:{target}")),
                            "local model collections do not support filter assignment"
                        );
                        let prefix = format!("{target}.filter(");
                        let predicate = expression.strip_prefix(&prefix).and_then(|s| s.strip_suffix(')'))
                            .context("dynamic collections support only [], remove_at, their own slice, or their own visible filter assignment")?;
                        let (param, condition) = predicate
                            .split_once("=>")
                            .context("collection filter requires an arrow predicate")?;
                        let param = param.trim();
                        ensure!(identifier(param), "invalid collection filter parameter");
                        let condition = condition.trim();
                        ensure!(
                            condition == format!("{param}.visible")
                                || condition == format!("{param}.visible == true"),
                            "dynamic collection filter supports only visible or visible == true"
                        );
                        let visible = if shared_collection_type(target, state).is_some() {
                            "item.borrow().f_visible"
                        } else {
                            "item.f_visible"
                        };
                        result.push_str(&format!("self.f_{target}.retain(|item| {visible});\n"));
                        continue;
                    }
                    if let Some((root, suffix)) = target.split_once('[') {
                        ensure!(
                            !state.contains_key(&format!("@nestedstrings:{root}"))
                                && !state
                                    .keys()
                                    .any(|key| key.starts_with(&format!("@nestedrecords:{root}:"))),
                            "indexed writes to variable arrays inside records are not supported"
                        );
                        if let Some(expected) = state.get(&format!("@map:{root}")) {
                            let key = suffix
                                .strip_suffix(']')
                                .context("native map assignment requires a closing bracket")?;
                            let (key_type, key) =
                                compile_expression(key, state, input, input_names)?;
                            let (ty, expr) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(key_type == Type::String, "native map keys must be strings");
                            ensure!(ty == *expected, "type mismatch assigning {target}");
                            ensure!(
                                op == "=",
                                "native map assignment does not support compound operators"
                            );
                            let access = state_access(root, state, true);
                            result.push_str(&format!(
                                "{{ let value = {expr}; let key = {key}; {access}.insert(key, value); }}\n"
                            ));
                            continue;
                        }
                        if state.contains_key(&format!("@dynamic:{root}")) {
                            let collection = collection_access(root, state);
                            let (index, member) = suffix
                                .split_once("].")
                                .context("invalid collection assignment target")?;
                            if let Some((reference, field)) = member.split_once('.') {
                                ensure!(
                                    identifier(reference)
                                        && identifier(field)
                                        && state
                                            .contains_key(&format!("@modelref:{root}:{reference}")),
                                    "unsupported nested model reference {reference}"
                                );
                                let expected =
                                    *state.get(&format!("{root}[0].{member}")).with_context(
                                        || format!("unknown nested model property {member}"),
                                    )?;
                                let (index_type, index) =
                                    compile_expression(index, state, input, input_names)?;
                                ensure!(
                                    index_type == Type::Number,
                                    "collection index must be numeric"
                                );
                                let (ty, expr) =
                                    compile_expression(expression, state, input, input_names)?;
                                let presence = if let Some(bit) = model_optional_bit(field) {
                                    ensure!(op == "=" && ty != Type::Null && ty != expected && ty.optional() == Some(expected),
                                        "optional model fields require a non-null scalar assignment");
                                    format!("item.f_presence |= {bit};")
                                } else {
                                    ensure!(
                                        op == "=" || expected == Type::Number,
                                        "compound assignment requires a number"
                                    );
                                    String::new()
                                };
                                let expr = if presence.is_empty() {
                                    convert_expression(expected, ty, expr).with_context(|| {
                                        format!("type mismatch assigning {target}")
                                    })?
                                } else {
                                    expr
                                };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; let child = {collection}[index].borrow().f_references.get({reference:?}).cloned().ok_or_else(|| format!(\"missing nested model reference {reference}\"))?; let value = {expr}; let mut item = child.borrow_mut(); item.f_{field} {op} value; {presence} }}\n"
                                ));
                                continue;
                            }
                            ensure!(identifier(member), "invalid model instance property");
                            let expected =
                                *state.get(&format!("{root}[0].{member}")).with_context(|| {
                                    format!("unknown model instance property {member}")
                                })?;
                            let (index_type, index) =
                                compile_expression(index, state, input, input_names)?;
                            let (ty, expr) =
                                compile_expression(expression, state, input, input_names)?;
                            ensure!(
                                index_type == Type::Number,
                                "collection index must be numeric"
                            );
                            if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                                ensure!(
                                    expected.optional() != Some(expected)
                                        || (ty != Type::Null && ty.optional() != Some(ty)),
                                    "model property {member} requires a non-null scalar"
                                );
                                let expr = convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?;
                                ensure!(
                                    op == "=" || expected == Type::Number,
                                    "compound assignment requires a number"
                                );
                                let update = if op == "=" {
                                    format!("let updated = {expr};")
                                } else {
                                    let getter = if expected == Type::Number {
                                        "number"
                                    } else {
                                        unreachable!("compound model extras are numeric")
                                    };
                                    let item = if state
                                        .contains_key(&format!("@sharedarray:{root}"))
                                    {
                                        format!("let object = {collection}[index].clone(); let item = object.borrow();")
                                    } else if shared_collection_type(root, state).is_some() {
                                        format!("let item = {collection}[index].borrow();")
                                    } else {
                                        format!("let item = &{collection}[index];")
                                    };
                                    let binary_op = op
                                        .strip_suffix('=')
                                        .expect("compound assignment has a trailing equals sign");
                                    format!(
                                        "let value = {expr}; let updated = {{ {item} (guppie_model_extra_{getter}(&item, {member:?})?) {binary_op} value }};"
                                    )
                                };
                                let item = if state.contains_key(&format!("@sharedarray:{root}")) {
                                    format!("let object = {collection}[index].clone(); let mut item = object.borrow_mut();")
                                } else if shared_collection_type(root, state).is_some() {
                                    format!("let mut item = {collection}[index].borrow_mut();")
                                } else {
                                    format!("let item = &mut {collection}[index];")
                                };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; {update} {item} item.f_extra.insert(String::from({member:?}), serde_json::json!(updated)); }}\n"
                                ));
                                continue;
                            }
                            if (state.contains_key(&format!("@localmodel:{root}"))
                                || (shared_collection_type(root, state).is_some()
                                    && !state.contains_key(&format!("@generic:{root}"))))
                                && expected.optional() == Some(expected)
                            {
                                let bit = model_optional_bit(member)
                                    .context("invalid optional model field")?;
                                ensure!(
                                    op == "="
                                        && ty != Type::Null
                                        && ty != expected
                                        && ty.optional() == Some(expected),
                                    "optional model fields require a non-null scalar assignment"
                                );
                                let borrow = if state.contains_key(&format!("@sharedarray:{root}"))
                                {
                                    format!("let object = {collection}[index].clone(); let mut item = object.borrow_mut();")
                                } else {
                                    format!("let mut item = {collection}[index].borrow_mut();")
                                };
                                result.push_str(&format!(
                                    "{{ let index = guppie_index({index}, {collection}.len(), {root:?})?; let value = {expr}; {borrow} item.f_{member} = value; item.f_presence |= {bit}; }}\n"
                                ));
                                continue;
                            }
                            if state.contains_key(&format!("@implicitoptional:{root}:{member}")) {
                                ensure!(
                                    ty != Type::Null && ty.optional() != Some(ty),
                                    "optional implicit collection fields require a non-null scalar assignment"
                                );
                            }
                            let expr = if state.contains_key(&format!("@dynamic:{root}"))
                                && !state.contains_key(&format!("@generic:{root}"))
                                && model_builtin_field(member)
                                && expected == Type::Number
                                && ty == Type::OptionalNumber
                            {
                                format!(
                                    "({expr}).ok_or_else(|| String::from({:?}))?",
                                    format!("missing numeric model value assigning {target}")
                                )
                            } else {
                                convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?
                            };
                            ensure!(
                                op == "=" || expected == Type::Number,
                                "compound assignment requires a number"
                            );
                            let access = if shared_collection_type(root, state).is_some() {
                                format!("{collection}[index].borrow_mut().f_{member}")
                            } else {
                                let destination = collection_access_mut(root, state);
                                format!("{destination}[index].f_{member}")
                            };
                            result.push_str(&format!(
                                "let index = guppie_index({index}, {collection}.len(), {root:?})?;\nlet value = {expr};\n{access} {op} value;\n"
                            ));
                            continue;
                        }
                        if let Some((index, suffix)) = suffix.split_once(']') {
                            if index.parse::<usize>().is_err()
                                && array_length(root, state).is_some()
                            {
                                ensure!(
                                    suffix.is_empty() || suffix.starts_with('.'),
                                    "invalid array target"
                                );
                                let (expected, paths) = fixed_array_paths(root, suffix, state)?;
                                let (index_ty, index) =
                                    compile_expression(index, state, input, input_names)?;
                                let (ty, expr) =
                                    compile_expression(expression, state, input, input_names)?;
                                ensure!(index_ty == Type::Number, "array index must be numeric");
                                let expr = convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?;
                                ensure!(
                                    op == "=" || expected == Type::Number,
                                    "compound assignment requires a number"
                                );
                                let arms = paths
                                    .iter()
                                    .enumerate()
                                    .map(|(i, path)| {
                                        format!(
                                            "{i} => {} {op} value,",
                                            state_access(path, state, true)
                                        )
                                    })
                                    .collect::<String>();
                                result.push_str(&format!("{{ let index = guppie_index({index}, {}, {root:?})?; let value = {expr}; match index {{ {arms} _ => unreachable!() }} }}\n", paths.len()));
                                continue;
                            }
                        }
                    }
                    let expected = *state
                        .get(target)
                        .with_context(|| format!("declare state {target} before assigning it"))?;
                    let (mut ty, mut expr) =
                        compile_expression(expression, state, input, input_names)?;
                    if op == "="
                        && expected == Type::Number
                        && ty == Type::OptionalNumber
                        && ((identifier(expression)
                            && (state.contains_key(&format!("@implicitnumber:{expression}"))
                                || state.contains_key(&format!("@hostnumericarg:{expression}"))))
                            || expression.split_once('.').is_some_and(|(root, member)| {
                                identifier(root)
                                    && identifier(member)
                                    && state.contains_key(&format!("@hostrecord:{root}"))
                            }))
                        && !state.contains_key(&format!("@local:{target}"))
                        && !target.contains('[')
                        && !target.split_once('.').is_some_and(|(root, _)| {
                            state.contains_key(&format!("@sharedrecord:{root}"))
                                || state.contains_key(&format!("@modelstate:{root}"))
                                || state.contains_key(&format!("@localrecord:{root}"))
                                || state.contains_key(&format!("@local:{root}"))
                                || state.get(root) == Some(&Type::OptionalRecord)
                        })
                    {
                        expr = format!(
                            "({expr}).ok_or_else(|| String::from({:?}))?",
                            format!("cannot assign missing {expression} to {target}")
                        );
                        ty = Type::Number;
                    }
                    if state.contains_key(&format!("@implicitnumber:{target}")) {
                        ensure!(
                            ty == Type::Number
                                || (ty == Type::OptionalNumber
                                    && identifier(expression)
                                    && state.contains_key(&format!("@implicitnumber:{expression}"))),
                            "implicit numeric state {target} requires a number or another implicit number"
                        );
                    }
                    if let Some((root, member)) = target.split_once('.') {
                        if state.contains_key(&format!("@modelstate:{root}")) {
                            let expr = convert_expression(expected, ty, expr)
                                .with_context(|| format!("type mismatch assigning {target}"))?;
                            ensure!(
                                op == "=" || expected == Type::Number,
                                "compound assignment requires a number"
                            );
                            let current = if op == "=" {
                                String::new()
                            } else if let Some(bit) = model_optional_bit(member) {
                                format!("if item.f_presence & {bit} == 0 {{ return Err(String::from({:?})); }}", format!("missing model state field {target}"))
                            } else {
                                String::new()
                            };
                            let presence = model_optional_bit(member)
                                .map_or(String::new(), |bit| format!("item.f_presence |= {bit};"));
                            result.push_str(&format!(
                                "{{ let value = {expr}; let object = self.f_{root}.as_ref().ok_or_else(|| String::from({:?}))?; let mut item = object.borrow_mut(); {current} item.f_{member} {op} value; {presence} }}\n",
                                format!("uninitialized model state {root}")
                            ));
                            continue;
                        }
                    }
                    if let Some((root, member)) = target.split_once('.') {
                        if state.contains_key(&format!("@sharedrecord:{root}")) {
                            if state.contains_key(&format!("@modelextra:{root}:{member}")) {
                                ensure!(
                                    expected.optional() != Some(expected)
                                        || (ty != Type::Null && ty.optional() != Some(ty)),
                                    "model property {member} requires a non-null scalar"
                                );
                                let expr = convert_expression(expected, ty, expr)
                                    .with_context(|| format!("type mismatch assigning {target}"))?;
                                ensure!(
                                    op == "=" || expected == Type::Number,
                                    "compound assignment requires a number"
                                );
                                let update = if op == "=" {
                                    format!("let updated = {expr};")
                                } else {
                                    let binary_op =
                                        op.strip_suffix('=').expect("compound assignment");
                                    format!("let value = {expr}; let updated = {{ let item = local_{root}.borrow(); guppie_model_extra_number(&item, {member:?})? {binary_op} value }};")
                                };
                                result.push_str(&format!(
                                    "{{ {update} local_{root}.borrow_mut().f_extra.insert(String::from({member:?}), serde_json::json!(updated)); }}\n"
                                ));
                                continue;
                            }
                            if let Some(bit) = model_optional_bit(member)
                                .filter(|_| expected.optional() == Some(expected))
                            {
                                ensure!(op == "=", "compound assignment requires a number");
                                ensure!(
                                    ty != Type::Null
                                        && ty.optional() == Some(expected)
                                        && ty != expected,
                                    "optional model fields require a non-null scalar assignment"
                                );
                                result.push_str(&format!(
                                    "{{ let value = {expr}; let mut item = local_{root}.borrow_mut(); item.f_{member} = value; item.f_presence |= {bit}; }}\n"
                                ));
                                continue;
                            }
                        }
                    }
                    if state.contains_key(&format!("@addedrecordscalar:{target}"))
                        || state.contains_key(&format!("@addedscalar:{target}"))
                    {
                        ensure!(
                            ty != Type::Null && ty.optional() != Some(ty),
                            "optional record field {target} requires a non-null scalar value"
                        );
                    }
                    let expr = convert_expression(expected, ty, expr)
                        .with_context(|| format!("type mismatch assigning {target}"))?;
                    ensure!(
                        op == "=" || expected == Type::Number,
                        "compound assignment requires a number"
                    );
                    let access = state_access(target, state, true);
                    if access.contains(".get_mut(")
                        || access.contains(".as_mut(")
                        || access.contains(".borrow_mut(")
                    {
                        result.push_str(&format!("let value = {expr};\n{access} {op} value;\n"));
                    } else {
                        result.push_str(&format!("{access} {op} {expr};\n"));
                    }
                } else {
                    bail!("unsupported native action statement {statement:?}");
                }
            }
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                let condition = substitute_loop_names(condition, bindings);
                let expr = compile_condition(&condition, state, input, input_names)
                    .context("if requires a boolean")?;
                result.push_str(&format!(
                    "if {expr} {{\n{}",
                    compile_steps(
                        steps,
                        state.inner_mut(),
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        bindings,
                        in_loop,
                        budget
                    )?
                ));
                for branch in else_branches {
                    let condition = substitute_loop_names(&branch.condition, bindings);
                    let expr = compile_condition(&condition, state, input, input_names)
                        .context("else if requires a boolean")?;
                    result.push_str(&format!(
                        "}} else if {expr} {{\n{}",
                        compile_steps(
                            &branch.steps,
                            state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            bindings,
                            in_loop,
                            budget
                        )?
                    ));
                }
                if !else_steps.is_empty() {
                    result.push_str(&format!(
                        "}} else {{\n{}",
                        compile_steps(
                            else_steps,
                            state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            bindings,
                            in_loop,
                            budget
                        )?
                    ));
                }
                result.push_str("}\n");
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                ensure!(identifier(item_name), "invalid loop variable");
                if let Some(index) = index_name {
                    ensure!(
                        identifier(index) && index != item_name,
                        "invalid loop index"
                    );
                }
                let collection = substitute_loop_names(collection, bindings);
                if let Some(code) = compile_side_level_scenery_loop(
                    &collection,
                    item_name,
                    index_name.as_deref(),
                    steps,
                    state,
                    input,
                    input_names,
                    bindings,
                    in_loop,
                    budget,
                )? {
                    result.push_str(&code);
                    continue;
                }
                if let Some(inner) = collection
                    .strip_prefix('[')
                    .and_then(|v| v.strip_suffix(']'))
                {
                    let items = expression_list(inner)?;
                    ensure!(
                        !items.is_empty(),
                        "native literal loops require at least one item"
                    );
                    ensure!(
                        items.len() <= 1024,
                        "native literal loops support at most 1024 items"
                    );
                    *budget = budget
                        .checked_add(items.len())
                        .context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    if index_name.is_none()
                        && items.iter().all(|item| {
                            let root = item.trim();
                            identifier(root)
                                && (state.contains_key(&format!("@dynamic:{root}"))
                                    || state.contains_key(&format!("@implicitcollection:{root}"))
                                    || state.contains_key(&format!("@recordarray:{root}")))
                        })
                    {
                        ensure!(
                            !state.contains_key(item_name)
                                && shape_type(item_name, state).is_none()
                                && array_length(item_name, state).is_none()
                                && !state.contains_key(&format!("@dynamic:{item_name}"))
                                && !state.contains_key(&format!("@map:{item_name}")),
                            "collection-group loop variable cannot shadow state"
                        );
                        for item in items {
                            let mut inner_bindings = bindings.clone();
                            inner_bindings.insert(item_name.clone(), item.trim().to_owned());
                            result.push_str(&compile_steps(
                                steps,
                                state.inner_mut(),
                                actions,
                                sounds,
                                music,
                                input,
                                calls,
                                input_names,
                                &inner_bindings,
                                in_loop,
                                budget,
                            )?);
                        }
                        continue;
                    }
                    if contains_action_call(steps) {
                        for name in std::iter::once(item_name).chain(index_name.iter()) {
                            ensure!(
                                !state.contains_key(name)
                                    && shape_type(name, state).is_none()
                                    && array_length(name, state).is_none()
                                    && !state.contains_key(&format!("@dynamic:{name}"))
                                    && !state.contains_key(&format!("@map:{name}")),
                                "calls cannot use a loop variable that shadows state"
                            );
                        }
                    }
                    let break_label = format!("guppie_loop_{}", *budget);
                    result.push_str(&format!("'{break_label}: loop {{\n"));
                    for (index, item) in items.iter().enumerate() {
                        let value: serde_json::Value = serde_json::from_str(item.trim())
                            .context("native literal loops require scalar JSON literals")?;
                        ensure!(
                            value.is_boolean() || value.is_number() || value.is_string(),
                            "native literal loops require non-null scalar literals"
                        );
                        let (ty, value) =
                            compile_expression(item.trim(), state, input, input_names)?;
                        let mut inner_bindings = bindings.clone();
                        let mut loop_state = state.scoped();
                        let label = format!("guppie_iteration_{}_{}", *budget, index);
                        set_continue_label(&mut loop_state, &label);
                        set_break_label(&mut loop_state, &break_label);
                        let mut local = format!("guppie_literal_item_{}", *budget);
                        while loop_state.contains_key(&local) || bindings.contains_key(&local) {
                            local.push('_');
                        }
                        inner_bindings.insert(item_name.clone(), local.clone());
                        loop_state.insert(local.clone(), ty);
                        loop_state.insert(format!("@local:{local}"), ty);
                        result
                            .push_str(&format!("'{label}: {{ let mut local_{local} = {value};\n"));
                        if let Some(name) = index_name {
                            let mut local = format!("guppie_literal_index_{}", *budget);
                            while loop_state.contains_key(&local) || bindings.contains_key(&local) {
                                local.push('_');
                            }
                            inner_bindings.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            result.push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
                        }
                        result.push_str(&compile_steps(
                            steps,
                            loop_state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner_bindings,
                            true,
                            budget,
                        )?);
                        result.push_str("}\n");
                    }
                    result.push_str("break;\n}\n");
                    continue;
                }
                if let Some(args) = collection
                    .strip_prefix("range(")
                    .and_then(|text| text.strip_suffix(')'))
                {
                    let parts = expression_list(args)?
                        .into_iter()
                        .map(str::trim)
                        .collect::<Vec<_>>();
                    ensure!(
                        (1..=3).contains(&parts.len()),
                        "range requires 1 to 3 arguments"
                    );
                    let dynamic_end = if parts.len() == 1 {
                        Some(parts[0])
                    } else if parts[0] == "0" && (parts.len() == 2 || parts[2] == "1") {
                        Some(parts[1])
                    } else {
                        None
                    };
                    let dynamic_root = dynamic_end
                        .and_then(|end| {
                            end.strip_suffix(".length").or_else(|| {
                                end.strip_prefix("len(").and_then(|v| v.strip_suffix(')'))
                            })
                        })
                        .filter(|root| state.contains_key(&format!("@dynamic:{root}")));
                    if let Some(root) = dynamic_root {
                        ensure!(!in_loop, "dynamic collection loops cannot be nested");
                        if state.contains_key(&format!("@recordarray:{root}"))
                            || state.contains_key(&format!("@optionalarray:{root}"))
                        {
                            validate_record_array_lifetimes(steps, state, actions, bindings)?;
                        }
                        validate_dynamic_loop_transfer(steps, state, actions, Some(root))?;
                        *budget = budget.checked_add(1).context("loop expansion overflow")?;
                        ensure!(
                            *budget <= 4096,
                            "native loop expansion exceeds 4096 iterations"
                        );
                        let mut position = format!("guppie_range_position_{}", *budget);
                        while state.contains_key(&position) {
                            position.push('_');
                        }
                        let mut item_local = format!("{position}_item");
                        while state.contains_key(&item_local) {
                            item_local.push('_');
                        }
                        let mut inner = bindings.clone();
                        let (body, index_local) = {
                            let mut loop_state = state.scoped();
                            loop_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                            inner.insert(item_name.clone(), item_local.clone());
                            loop_state.insert(item_local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{item_local}"), Type::Number);
                            let index_local = if let Some(name) = index_name {
                                let mut local = format!("{position}_index");
                                while loop_state.contains_key(&local) {
                                    local.push('_');
                                }
                                inner.insert(name.clone(), local.clone());
                                loop_state.insert(local.clone(), Type::Number);
                                loop_state.insert(format!("@local:{local}"), Type::Number);
                                Some(local)
                            } else {
                                None
                            };
                            let body = compile_steps(
                                steps,
                                loop_state.inner_mut(),
                                actions,
                                sounds,
                                music,
                                input,
                                calls,
                                input_names,
                                &inner,
                                true,
                                budget,
                            )?;
                            (body, index_local)
                        };
                        let item_mut = if loop_local_written(steps, item_name) {
                            "mut "
                        } else {
                            ""
                        };
                        let collection = collection_access(root, state);
                        let end = if parts.len() > 1
                            && dynamic_end.is_some_and(|end| end.ends_with(".length"))
                        {
                            if state.contains_key(&format!("@recordarray:{root}")) {
                                let (parent, member) =
                                    optional_record_parent(root, state).expect("record array path");
                                format!("{}.as_ref().map(|record| record{}.borrow().len()).unwrap_or(0)",
                                    field(parent), field(member).trim_start_matches("self"))
                            } else if state.contains_key(&format!("@optionalarray:{root}")) {
                                format!("local_{root}.as_ref().map(|array| array.borrow().len()).unwrap_or(0)")
                            } else {
                                format!("{collection}.len()")
                            }
                        } else {
                            format!("{collection}.len()")
                        };
                        result.push_str(&format!(
                            "{{ let guppie_range_end = {end}; let mut {position} = 0_usize; while {position} < guppie_range_end {{\nlet {item_mut}local_{item_local} = {position} as f64;\n"
                        ));
                        if let Some(index) = index_local {
                            let index_mut = if index_name
                                .as_ref()
                                .is_some_and(|name| loop_local_written(steps, name))
                            {
                                "mut "
                            } else {
                                ""
                            };
                            result.push_str(&format!(
                                "let {index_mut}local_{index} = {position} as f64;\n"
                            ));
                        }
                        result.push_str(&body);
                        result.push_str(&format!("{position} += 1;\n}} }}\n"));
                        continue;
                    }
                    let constants = parts
                        .iter()
                        .map(|part| constant_loop_number(part, state))
                        .collect::<Result<Vec<_>>>();
                    if constants.is_err() {
                        let parent_budget = state.keys().find_map(|key| {
                            key.strip_prefix("@nestedrangebudget:").map(str::to_owned)
                        });
                        ensure!(
                            !in_loop || parent_budget.is_some(),
                            "dynamic range loops cannot be nested in this loop"
                        );
                        let creates_budget = parent_budget.is_none();
                        let budget_name = parent_budget
                            .unwrap_or_else(|| format!("guppie_dynamic_range_budget_{}", *budget));
                        let expressions = parts
                            .iter()
                            .map(|part| {
                                let expression = substitute_loop_names(part, bindings);
                                let (ty, expression) =
                                    compile_expression(&expression, state, input, input_names)?;
                                convert_expression(Type::Number, ty, expression)
                                    .context("range bounds must be numbers")
                            })
                            .collect::<Result<Vec<_>>>()?;
                        let (start, end, step) = match expressions.as_slice() {
                            [end] => ("0.0_f64".to_owned(), end.clone(), "1.0_f64".to_owned()),
                            [start, end] => (start.clone(), end.clone(), "1.0_f64".to_owned()),
                            [start, end, step] => (start.clone(), end.clone(), step.clone()),
                            _ => unreachable!("range arity was validated"),
                        };
                        let mut inner = bindings.clone();
                        let mut loop_state = state.scoped();
                        clear_continue_label(&mut loop_state);
                        loop_state.insert(format!("@nestedrangebudget:{budget_name}"), Type::Bool);
                        let mut item_local = format!("guppie_dynamic_range_item_{}", *budget);
                        while loop_state.contains_key(&item_local) {
                            item_local.push('_');
                        }
                        inner.insert(item_name.clone(), item_local.clone());
                        loop_state.insert(item_local.clone(), Type::Number);
                        loop_state.insert(format!("@local:{item_local}"), Type::Number);
                        let index_local = if let Some(name) = index_name {
                            let mut local = format!("guppie_dynamic_range_index_{}", *budget);
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            Some(local)
                        } else {
                            None
                        };
                        let body = compile_steps(
                            steps,
                            loop_state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner,
                            true,
                            budget,
                        )?;
                        let item_mut = if loop_local_written(steps, item_name) {
                            "mut "
                        } else {
                            ""
                        };
                        let index_mut = index_name
                            .as_ref()
                            .is_some_and(|name| loop_local_written(steps, name));
                        result.push_str(&format!(
                            "{{ {}let start = {start}; let end = {end}; let step = {step}; if !start.is_finite() || !end.is_finite() || !step.is_finite() || step == 0.0 {{ return Err(String::from(\"invalid or excessive dynamic range\")); }} let count = ((end - start) / step).ceil().max(0.0); if count > 4096.0 {{ return Err(String::from(\"invalid or excessive dynamic range\")); }} for range_index in 0..count as usize {{ {budget_name} += 1; if {budget_name} > 4096 {{ return Err(String::from(\"nested dynamic ranges exceed 4096 total iterations\")); }} let {item_mut}local_{item_local} = start + range_index as f64 * step; \n",
                            if creates_budget {
                                format!("let mut {budget_name} = 0_usize; ")
                            } else {
                                String::new()
                            }
                        ));
                        if let Some(index) = index_local {
                            result.push_str(&format!(
                                "let {}local_{index} = range_index as f64;\n",
                                if index_mut { "mut " } else { "" }
                            ));
                        }
                        result.push_str(&body);
                        result.push_str("} }\n");
                        continue;
                    }
                    let constants = constants.expect("constant range bounds were validated");
                    let first = constants[0];
                    let start = if parts.len() == 1 { 0.0 } else { first };
                    let end = if parts.len() == 1 {
                        first
                    } else {
                        constants[1]
                    };
                    let step = constants.get(2).copied().unwrap_or(1.0);
                    ensure!(step != 0.0, "range step must not be zero");
                    let count = ((end - start) / step).ceil().max(0.0);
                    ensure!(
                        count <= 4096.0,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    let count = count as usize;
                    *budget = budget
                        .checked_add(count)
                        .context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    let break_label = format!("guppie_loop_{}", *budget);
                    result.push_str(&format!("'{break_label}: loop {{\n"));
                    for index in 0..count.max(1) {
                        let mut inner = bindings.clone();
                        let mut loop_state = state.scoped();
                        let label = format!("guppie_iteration_{}_{}", *budget, index);
                        set_continue_label(&mut loop_state, &label);
                        set_break_label(&mut loop_state, &break_label);
                        let mut initializers = String::new();
                        let item_value = format!("{:?}", start + index as f64 * step);
                        if loop_local_written(steps, item_name) {
                            let mut local = format!("guppie_range_item_{}", *budget);
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(item_name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            initializers
                                .push_str(&format!("let mut local_{local} = {item_value}_f64;\n"));
                        } else {
                            inner.insert(item_name.clone(), item_value);
                        }
                        if let Some(name) = index_name {
                            if loop_local_written(steps, name) {
                                let mut local = format!("guppie_range_index_{}", *budget);
                                while loop_state.contains_key(&local) {
                                    local.push('_');
                                }
                                inner.insert(name.clone(), local.clone());
                                loop_state.insert(local.clone(), Type::Number);
                                loop_state.insert(format!("@local:{local}"), Type::Number);
                                initializers
                                    .push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
                            } else {
                                inner.insert(name.clone(), index.to_string());
                            }
                        }
                        let body = compile_steps(
                            steps,
                            loop_state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner,
                            true,
                            budget,
                        )?;
                        if count != 0 {
                            result.push_str(&format!("'{label}: {{\n"));
                            result.push_str(&initializers);
                            result.push_str(&body);
                            result.push_str("}\n");
                        }
                    }
                    result.push_str("break;\n}\n");
                    continue;
                }
                ensure!(
                    identifier(&collection)
                        || state.contains_key(&format!("@recordarray:{collection}")),
                    "native for requires a state array"
                );
                if state.contains_key(&format!("@dynamic:{collection}"))
                    || state.contains_key(&format!("@sidelevelgeneric:{collection}"))
                {
                    ensure!(
                        !state.contains_key(&format!("@readonlycollection:{collection}")),
                        "read-only local record arrays do not support iteration"
                    );
                    if state.contains_key(&format!("@recordarray:{collection}"))
                        || state.contains_key(&format!("@optionalarray:{collection}"))
                    {
                        validate_record_array_lifetimes(steps, state, actions, bindings)?;
                    }
                    if state.contains_key(&format!("@recordarray:{collection}")) {
                        let (parent, _) =
                            optional_record_parent(&collection, state).expect("record array path");
                        ensure!(
                            !may_replace_record(
                                steps,
                                parent,
                                actions,
                                &mut BTreeSet::new(),
                                &mut BTreeMap::new()
                            ),
                            "cannot replace record {parent} while iterating {collection}"
                        );
                    }
                    let snapshot_collection = validate_dynamic_loop_transfer_for_snapshot(
                        steps,
                        state,
                        actions,
                        &collection,
                    )?;
                    *budget = budget.checked_add(1).context("loop expansion overflow")?;
                    ensure!(
                        *budget <= 4096,
                        "native loop expansion exceeds 4096 iterations"
                    );
                    let mut position = format!("guppie_position_{}", *budget);
                    while state.contains_key(&position) {
                        position.push('_');
                    }
                    let mut index_local = format!("{position}_index");
                    while state.contains_key(&index_local) {
                        index_local.push('_');
                    }
                    let mut inner = bindings.clone();
                    let snapshot_entries = if snapshot_collection {
                        ensure!(
                            state.contains_key(&format!("{collection}[0].x")),
                            "resizing during iteration requires a model collection"
                        );
                        let mut snapshot = format!("guppie_snapshot_{}", *budget);
                        while state.contains_key(&snapshot) {
                            snapshot.push('_');
                        }
                        let mut entries = vec![
                            (format!("@dynamic:{snapshot}"), Type::Bool),
                            (format!("@localcollection:{snapshot}"), Type::Bool),
                            (format!("{snapshot}.length"), Type::Number),
                        ];
                        let field_prefix = format!("{collection}[0].");
                        for (key, ty) in state.range(field_prefix.clone()..) {
                            let Some(field) = key.strip_prefix(&field_prefix) else {
                                break;
                            };
                            entries.push((format!("{snapshot}[0].{field}"), *ty));
                        }
                        for (prefix, replacement) in [
                            (
                                format!("@modelextra:{collection}:"),
                                format!("@modelextra:{snapshot}:"),
                            ),
                            (
                                format!("@modelref:{collection}:"),
                                format!("@modelref:{snapshot}:"),
                            ),
                            (
                                format!("@shared:{collection}:"),
                                format!("@shared:{snapshot}:"),
                            ),
                        ] {
                            for (key, ty) in state.range(prefix.clone()..) {
                                let Some(suffix) = key.strip_prefix(&prefix) else {
                                    break;
                                };
                                entries.push((format!("{replacement}{suffix}"), *ty));
                            }
                        }
                        let source = collection_access(&collection, state);
                        result.push_str(&format!("let mut local_{snapshot} = {source}.clone();\n"));
                        Some((snapshot, entries))
                    } else {
                        None
                    };
                    let (body, access, snapshot_access) = {
                        let mut loop_state = state.scoped();
                        clear_continue_label(&mut loop_state);
                        clear_break_label(&mut loop_state);
                        loop_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                        loop_state.insert(position.clone(), Type::Number);
                        loop_state.insert(format!("@local:{position}"), Type::Number);
                        let iteration_collection = if let Some((snapshot, entries)) = snapshot_entries {
                            loop_state.extend(entries);
                            snapshot
                        } else {
                            collection.clone()
                        };
                        inner.insert(
                            item_name.clone(),
                            format!("{iteration_collection}[{position}]"),
                        );
                        if let Some(name) = index_name {
                            inner.insert(name.clone(), index_local.clone());
                            loop_state.insert(index_local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{index_local}"), Type::Number);
                        }
                        let body = compile_steps(
                            steps,
                            loop_state.inner_mut(),
                            actions,
                            sounds,
                            music,
                            input,
                            calls,
                            input_names,
                            &inner,
                            true,
                            budget,
                        )?;
                        let access = collection_access(&iteration_collection, &loop_state);
                        let snapshot_access = snapshot_collection
                            .then(|| collection_access(&iteration_collection, &loop_state));
                        (body, access, snapshot_access)
                    };
                    let length = if snapshot_collection {
                        format!("{access}.len()")
                    } else if state.contains_key(&format!("@implicitsharedarray:{collection}")) {
                        format!(
                            "self.f_{collection}.as_ref().map_or(0, |array| array.borrow().len())"
                        )
                    } else if state.contains_key(&format!("@implicitcollection:{collection}")) {
                        format!("self.f_{collection}.as_ref().map_or(0, |array| array.len())")
                    } else if state.contains_key(&format!("@recordarray:{collection}")) {
                        let (parent, member) =
                            optional_record_parent(&collection, state).expect("record array path");
                        format!(
                            "{}.as_ref().map(|record| record{}.borrow().len()).unwrap_or(0)",
                            field(parent),
                            field(member).trim_start_matches("self")
                        )
                    } else if state.contains_key(&format!("@optionalarray:{collection}")) {
                        format!("local_{collection}.as_ref().map(|array| array.borrow().len()).unwrap_or(0)")
                    } else {
                        format!("{access}.len()")
                    };
                    let position_index = format!("{position}_index");
                    result.push_str(&format!(
                        "{{ for {position_index} in 0..{length} {{ let local_{position} = {position_index} as f64;\n"
                    ));
                    if index_name.is_some() {
                        result.push_str(&format!(
                            "let mut local_{index_local} = local_{position};\n"
                        ));
                    }
                    result.push_str(&body);
                    result.push_str("} }\n");
                    if let Some(snapshot) = snapshot_access {
                        let source = collection_access(&collection, state);
                        let source_mut = collection_access_mut(&collection, state);
                        result.push_str(&format!(
                            "if {source}.len() == {snapshot}.len() {{ {source_mut}.clone_from_slice(&{snapshot}); }}\n"
                        ));
                    }
                    continue;
                }
                ensure!(
                    !state.contains_key(&format!("@omittedemptyarray:{collection}")),
                    "iteration over a potentially absent array is not supported"
                );
                let length = array_length(&collection, state)
                    .context("native for requires a fixed state array")?;
                let length: usize = length.trim_end_matches("_f64").parse::<f64>()? as usize;
                *budget = budget
                    .checked_add(length)
                    .context("loop expansion overflow")?;
                ensure!(
                    *budget <= 4096,
                    "native loop expansion exceeds 4096 iterations"
                );
                let break_label = format!("guppie_loop_{}", *budget);
                result.push_str(&format!("'{break_label}: loop {{\n"));
                for index in 0..length {
                    let mut inner = bindings.clone();
                    let element = format!("{collection}[{index}]");
                    let element_ty = state.get(&element).copied();
                    let element_access = element_ty.map(|_| state_access(&element, state, false));
                    let element_has_members = if element_ty.is_none() {
                        let prefix = format!("{element}.");
                        state.range(prefix.clone()..).next().is_some_and(|(k, _)| k.starts_with(&prefix))
                    } else {
                        false
                    };
                    let mut loop_state = state.scoped();
                    let label = format!("guppie_iteration_{}_{}", *budget, index);
                    set_continue_label(&mut loop_state, &label);
                    set_break_label(&mut loop_state, &break_label);
                    if let Some(ty) = element_ty {
                        let mut local = format!("guppie_loop_{}", *budget);
                        while loop_state.contains_key(&local) {
                            local.push('_');
                        }
                        inner.insert(item_name.clone(), local.clone());
                        loop_state.insert(local.clone(), ty);
                        loop_state.insert(format!("@local:{local}"), ty);
                        let access = element_access.expect("element access");
                        let initializer = if matches!(ty, Type::String | Type::OptionalString) {
                            format!("{access}.clone()")
                        } else {
                            access
                        };
                        result.push_str(&format!(
                            "'{label}: {{ let mut local_{local} = {initializer};\n"
                        ));
                    } else {
                        ensure!(
                            element_has_members,
                            "native for supports scalar or object elements"
                        );
                        inner.insert(item_name.clone(), element);
                        result.push_str(&format!("'{label}: {{\n"));
                    }
                    if let Some(name) = index_name {
                        if loop_local_written(steps, name) {
                            let mut local = format!("guppie_loop_index_{}", *budget);
                            while loop_state.contains_key(&local) {
                                local.push('_');
                            }
                            inner.insert(name.clone(), local.clone());
                            loop_state.insert(local.clone(), Type::Number);
                            loop_state.insert(format!("@local:{local}"), Type::Number);
                            result.push_str(&format!("let mut local_{local} = {index}.0_f64;\n"));
                        } else {
                            inner.insert(name.clone(), index.to_string());
                        }
                    }
                    result.push_str(&compile_steps(
                        steps,
                        loop_state.inner_mut(),
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        &inner,
                        true,
                        budget,
                    )?);
                    result.push_str("}\n");
                }
                result.push_str("break;\n}\n");
            }
            ActionStep::Match { expression, cases } => {
                let expression = substitute_loop_names(expression, bindings);
                let (ty, value) = compile_expression(&expression, state, input, input_names)?;
                ensure!(
                    matches!(ty, Type::Bool | Type::Number | Type::String),
                    "native match requires a non-null scalar value"
                );
                ensure!(!cases.is_empty(), "native match requires at least one case");
                result.push_str(&format!("{{ let guppie_match_value = {value};\n"));
                for (index, case) in cases.iter().enumerate() {
                    let pattern = case.pattern.trim();
                    let condition = if matches!(pattern, "else" | "_" | "default" | "*") {
                        "true".to_owned()
                    } else {
                        let alternatives = expression_list(pattern)?;
                        ensure!(
                            !alternatives.is_empty(),
                            "native match case requires a pattern"
                        );
                        alternatives.iter().map(|pattern| {
                            let pattern = substitute_loop_names(pattern, bindings);
                            let (pattern_ty, pattern) = compile_expression(&pattern, state, input, input_names)?;
                            ensure!(pattern_ty == ty, "native match case types must match the subject");
                            if ty == Type::Number {
                                Ok(format!("{{ let pattern = {pattern}; guppie_match_value == pattern || (guppie_match_value.is_nan() && pattern.is_nan()) }}"))
                            } else {
                                Ok(format!("guppie_match_value == ({pattern})"))
                            }
                        }).collect::<Result<Vec<_>>>()?.join(" || ")
                    };
                    result.push_str(if index == 0 { "if " } else { "else if " });
                    result.push_str(&format!("{condition} {{\n"));
                    result.push_str(&compile_steps(
                        &case.steps,
                        state.inner_mut(),
                        actions,
                        sounds,
                        music,
                        input,
                        calls,
                        input_names,
                        bindings,
                        in_loop,
                        budget,
                    )?);
                    result.push_str("}\n");
                }
                result.push_str("}\n");
            }
        }
    }
    Ok(result)
}
