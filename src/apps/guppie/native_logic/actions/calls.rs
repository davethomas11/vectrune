//! Action calls and parameter binding for native Guppie logic.

use super::{
    array_length, call_parts, clear_continue_label, collection_access, compile_expression, compile_steps,
    contains_action_call, expression_list, identifier, loop_local_written, may_replace_record,
    mutates_name, references_name, shape_type, state_identifier, substitute_loop_names,
    validate_copied_array_argument, validate_dynamic_alias_scope, validate_dynamic_loop,
    ActionDefinition, BTreeMap, BTreeSet, HashMap, Result, Type,
};
use anyhow::{ensure, Context};

pub(super) fn compile_call(
    call: &str,
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    sounds: &BTreeSet<String>,
    music: &BTreeSet<String>,
    input: bool,
    calls: &mut BTreeSet<String>,
    input_names: &mut BTreeSet<String>,
    bindings: &BTreeMap<String, String>,
    budget: &mut usize,
    dynamic: bool,
    result: &mut String,
) -> Result<()> {
    if state.contains_key("@dynamic-call-guard") {
        ensure!(
            !bindings.keys().any(|name| state.contains_key(name)
                || shape_type(name, state).is_some()
                || array_length(name, state).is_some()
                || state.contains_key(&format!("@dynamic:{name}"))
                || state.contains_key(&format!("@map:{name}"))),
            "calls cannot use a loop variable that shadows state"
        );
    }
    let (name, arguments) = call_parts(call);
    ensure!(identifier(name), "native call requires an action name");
    let action = actions
        .get(name)
        .with_context(|| format!("unknown action {name}"))?;
    calls.insert(name.to_owned());
    if action.params.is_empty() {
        ensure!(
            arguments.is_empty(),
            "native call {name} takes no arguments"
        );
        result.push_str(&format!("self.a_{name}();\n"));
        if dynamic {
            result.push_str(
                "if let Some(error) = &self.f_collection_error { return Err(error.clone()); }\n",
            );
        }
    } else {
        if action.params == ["input"] && arguments.trim() == "input" {
            ensure!(
                !state.contains_key(&format!("@action:{name}")),
                "recursive native action call involving {name} is not supported"
            );
            validate_dynamic_loop(&action.steps, state, actions)
                .with_context(|| format!("while calling input action {name}"))?;
            let mut callee_state = state.clone();
            callee_state.remove("@implicitlocalsinitialized");
            let locals = state
                .keys()
                .filter_map(|key| {
                    key.strip_prefix("@local:")
                        .or_else(|| key.strip_prefix("@localrecord:"))
                        .or_else(|| key.strip_prefix("@localcollection:"))
                        .or_else(|| key.strip_prefix("@localstringlist:"))
                        .or_else(|| key.strip_prefix("@localstrings:"))
                        .or_else(|| key.strip_prefix("@localsidelevel:"))
                })
                .collect::<Vec<_>>();
            callee_state.retain(|key, _| {
                !locals.iter().any(|local| {
                    key == *local
                        || key.starts_with(&format!("{local}."))
                        || key.starts_with(&format!("{local}["))
                        || key == &format!("@local:{local}")
                        || key == &format!("@localrecord:{local}")
                        || key == &format!("@localcollection:{local}")
                        || key == &format!("@localstringlist:{local}")
                        || key == &format!("@localstrings:{local}")
                        || key == &format!("@localsidelevel:{local}")
                })
            });
            clear_continue_label(&mut callee_state);
            callee_state.insert(format!("@action:{name}"), Type::Bool);
            let body = compile_steps(
                &action.steps,
                &callee_state,
                actions,
                sounds,
                music,
                true,
                calls,
                input_names,
                &BTreeMap::new(),
                false,
                budget,
            )
            .with_context(|| format!("input action {name}"))?;
            result.push_str(&body);
            return Ok(());
        }
        if action.params == ["input"] && arguments.trim() == "{}" {
            ensure!(
                !state.contains_key(&format!("@action:{name}")),
                "recursive native action call involving {name} is not supported"
            );
            validate_dynamic_loop(&action.steps, state, actions)
                .with_context(|| format!("while calling empty-input action {name}"))?;
            let mut callee_state = state.clone();
            callee_state.remove("@implicitlocalsinitialized");
            let locals = state
                .keys()
                .filter_map(|key| {
                    key.strip_prefix("@local:")
                        .or_else(|| key.strip_prefix("@localrecord:"))
                        .or_else(|| key.strip_prefix("@localcollection:"))
                        .or_else(|| key.strip_prefix("@localstringlist:"))
                        .or_else(|| key.strip_prefix("@localstrings:"))
                        .or_else(|| key.strip_prefix("@localsidelevel:"))
                })
                .collect::<Vec<_>>();
            callee_state.retain(|key, _| {
                !locals.iter().any(|local| {
                    key == *local
                        || key.starts_with(&format!("{local}."))
                        || key.starts_with(&format!("{local}["))
                        || key == &format!("@local:{local}")
                        || key == &format!("@localrecord:{local}")
                        || key == &format!("@localcollection:{local}")
                        || key == &format!("@localstringlist:{local}")
                        || key == &format!("@localstrings:{local}")
                        || key == &format!("@localsidelevel:{local}")
                })
            });
            clear_continue_label(&mut callee_state);
            callee_state.insert(format!("@action:{name}"), Type::Bool);
            let body = compile_steps(
                &action.steps,
                &callee_state,
                actions,
                sounds,
                music,
                true,
                calls,
                input_names,
                &BTreeMap::new(),
                false,
                budget,
            )
            .with_context(|| format!("empty-input action {name}"))?;
            result.push_str(&format!(
                "{{ let input: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();\n{body}}}\n"
            ));
            return Ok(());
        }
        let args = expression_list(arguments)?;
        let host_records = args
            .iter()
            .map(|arg| {
                let arg = substitute_loop_names(arg.trim(), bindings);
                arg.split_once('.')
                    .filter(|(root, member)| {
                        *member == "spawn" && state.contains_key(&format!("@localsidelevel:{root}"))
                    })
                    .map(|(root, _)| root.to_owned())
            })
            .collect::<Vec<_>>();
        if host_records.iter().any(Option::is_some) {
            ensure!(
                args.len() == action.params.len(),
                "native call {name} has the wrong number of arguments"
            );
            ensure!(
                !state.contains_key(&format!("@action:{name}")),
                "recursive native action call involving {name} is not supported"
            );
            ensure!(
                !contains_action_call(&action.steps),
                "actions receiving a nested host record cannot call other actions"
            );
            validate_dynamic_loop(&action.steps, state, actions)
                .with_context(|| format!("while calling action {name}"))?;
            *budget = budget.checked_add(1).context("action expansion overflow")?;
            ensure!(*budget <= 4096, "native action expansion exceeds 4096");
            let mut callee_state = state.clone();
            callee_state.remove("@implicitlocalsinitialized");
            clear_continue_label(&mut callee_state);
            let locals = state
                .keys()
                .filter_map(|key| {
                    key.strip_prefix("@local:")
                        .or_else(|| key.strip_prefix("@localrecord:"))
                        .or_else(|| key.strip_prefix("@localcollection:"))
                        .or_else(|| key.strip_prefix("@localstringlist:"))
                        .or_else(|| key.strip_prefix("@localstrings:"))
                        .or_else(|| key.strip_prefix("@localsidelevel:"))
                })
                .filter(|local| !host_records.iter().flatten().any(|root| root == *local))
                .collect::<Vec<_>>();
            callee_state.retain(|key, _| {
                !locals.iter().any(|local| {
                    key == *local
                        || key.starts_with(&format!("{local}."))
                        || key.starts_with(&format!("{local}["))
                        || key == &format!("@local:{local}")
                        || key == &format!("@hostnumericarg:{local}")
                        || key == &format!("@localrecord:{local}")
                        || key == &format!("@localcollection:{local}")
                        || key == &format!("@readonlycollection:{local}")
                        || key == &format!("@localstringlist:{local}")
                        || key == &format!("@localstrings:{local}")
                        || key == &format!("@localsidelevel:{local}")
                        || key == &format!("@sharedarray:{local}")
                        || key == &format!("@optionalarray:{local}")
                        || key == &format!("@dynamic:{local}")
                        || key == &format!("@generic:{local}")
                })
            });
            let mut declarations = String::new();
            let mut callee_bindings = BTreeMap::new();
            for ((param, argument), host_root) in action.params.iter().zip(&args).zip(&host_records)
            {
                ensure!(
                    state_identifier(param)
                        && !state.contains_key(param)
                        && !state.contains_key(&format!("@localsidelevel:{param}")),
                    "native action parameter {param} shadows state or a local"
                );
                if let Some(root) = host_root {
                    ensure!(
                        !references_name(&action.steps, root),
                        "called action cannot access caller local {root} by name"
                    );
                    ensure!(
                        !mutates_name(&action.steps, param),
                        "nested host record parameter {param} is read-only"
                    );
                    callee_bindings.insert(param.clone(), format!("{root}.spawn"));
                    continue;
                }
                let argument = substitute_loop_names(argument.trim(), bindings);
                let (ty, value) = compile_expression(&argument, state, input, input_names)?;
                ensure!(
                    matches!(
                        ty,
                        Type::Bool | Type::Number | Type::String | Type::StringArray2
                    ),
                    "nested host record calls require scalar or fixed two-string array arguments"
                );
                if ty == Type::StringArray2 {
                    validate_copied_array_argument(&action.steps, param, &argument, state)?;
                }
                callee_state.insert(param.clone(), ty);
                callee_state.insert(format!("@local:{param}"), ty);
                if ty == Type::StringArray2 {
                    callee_state.insert(format!("@fixed:{param}:2"), Type::Bool);
                    callee_state.insert(format!("{param}[0]"), Type::String);
                    callee_state.insert(format!("{param}[1]"), Type::String);
                }
                let mutable = if loop_local_written(&action.steps, param) {
                    "mut "
                } else {
                    ""
                };
                declarations.push_str(&format!("let {mutable}local_{param} = {value};\n"));
            }
            callee_state.insert(format!("@action:{name}"), Type::Bool);
            let body = compile_steps(
                &action.steps,
                &callee_state,
                actions,
                sounds,
                music,
                false,
                calls,
                input_names,
                &callee_bindings,
                false,
                budget,
            )
            .with_context(|| format!("nested-host-record action {name}"))?;
            if dynamic {
                result.push_str(&format!(
                    "(|| -> Result<(), String> {{\n{declarations}{body} Ok(())\n}})()?;\n"
                ));
            } else {
                result.push_str(&format!("(|| {{\n{declarations}{body} }})();\n"));
            }
            return Ok(());
        }
        if args.len() == action.params.len() {
            let compiled_args = args
                .iter()
                .map(|argument| {
                    let argument = substitute_loop_names(argument.trim(), bindings);
                    compile_expression(&argument, state, input, input_names)
                })
                .collect::<Result<Vec<_>>>();
            if let Ok(compiled_args) = compiled_args {
                if compiled_args.iter().zip(&args).all(|((ty, _), _argument)| {
                    matches!(
                        ty,
                        Type::Bool | Type::Number | Type::String | Type::StringArray2
                    ) || *ty == Type::OptionalNumber
                }) {
                    ensure!(
                        !state.contains_key(&format!("@action:{name}")),
                        "recursive native action call involving {name} is not supported"
                    );
                    validate_dynamic_loop(&action.steps, state, actions)
                        .with_context(|| format!("while calling scalar action {name}"))?;
                    let mut callee_state = state.clone();
                    callee_state.remove("@implicitlocalsinitialized");
                    clear_continue_label(&mut callee_state);
                    let locals = state
                        .keys()
                        .filter_map(|key| {
                            key.strip_prefix("@local:")
                                .or_else(|| key.strip_prefix("@localrecord:"))
                                .or_else(|| key.strip_prefix("@localcollection:"))
                                .or_else(|| key.strip_prefix("@localstringlist:"))
                                .or_else(|| key.strip_prefix("@localstrings:"))
                                .or_else(|| key.strip_prefix("@localsidelevel:"))
                        })
                        .collect::<Vec<_>>();
                    callee_state.retain(|key, _| {
                        !locals.iter().any(|local| {
                            key == *local
                                || key.starts_with(&format!("{local}."))
                                || key.starts_with(&format!("{local}["))
                                || key == &format!("@local:{local}")
                                || key == &format!("@hostnumericarg:{local}")
                                || key == &format!("@localrecord:{local}")
                                || key == &format!("@localcollection:{local}")
                                || key == &format!("@readonlycollection:{local}")
                                || key == &format!("@localstringlist:{local}")
                                || key == &format!("@localstrings:{local}")
                                || key == &format!("@localsidelevel:{local}")
                                || key == &format!("@sharedarray:{local}")
                                || key == &format!("@optionalarray:{local}")
                                || key == &format!("@dynamic:{local}")
                                || key == &format!("@generic:{local}")
                        })
                    });
                    let mut declarations = String::new();
                    for param in &action.params {
                        let member_prefix = format!("{param}.");
                        let index_prefix = format!("{param}[");
                        let metadata_suffix = format!(":{param}");
                        callee_state.retain(|key, _| {
                            key != param
                                && !key.starts_with(&member_prefix)
                                && !key.starts_with(&index_prefix)
                                && !key.ends_with(&metadata_suffix)
                        });
                    }
                    for ((param, (ty, value)), argument) in
                        action.params.iter().zip(compiled_args.iter()).zip(&args)
                    {
                        ensure!(
                            state_identifier(param),
                            "invalid native action parameter {param}"
                        );
                        callee_state.insert(param.clone(), *ty);
                        callee_state.insert(format!("@local:{param}"), *ty);
                        if *ty == Type::OptionalNumber {
                            callee_state.insert(format!("@hostnumericarg:{param}"), Type::Bool);
                        }
                        if *ty == Type::StringArray2 {
                            let argument = substitute_loop_names(argument.trim(), bindings);
                            validate_copied_array_argument(&action.steps, param, &argument, state)?;
                            callee_state.insert(format!("@fixed:{param}:2"), Type::Bool);
                            callee_state.insert(format!("{param}[0]"), Type::String);
                            callee_state.insert(format!("{param}[1]"), Type::String);
                        }
                        let mutable = if loop_local_written(&action.steps, param) {
                            "mut "
                        } else {
                            ""
                        };
                        declarations.push_str(&format!("let {mutable}local_{param} = {value};\n"));
                    }
                    callee_state.insert(format!("@action:{name}"), Type::Bool);
                    let body = compile_steps(
                        &action.steps,
                        &callee_state,
                        actions,
                        sounds,
                        music,
                        false,
                        calls,
                        input_names,
                        &BTreeMap::new(),
                        false,
                        budget,
                    )
                    .with_context(|| format!("scalar-parameter action {name}"))?;
                    if dynamic {
                        result.push_str(&format!(
                            "(|| -> Result<(), String> {{\n{declarations}{body} Ok(())\n}})()?;\n"
                        ));
                    } else {
                        result.push_str(&format!("{{\n{declarations}{body}}}\n"));
                    }
                    return Ok(());
                }
            }
        }
        if args.len() == action.params.len() && args.len() > 1 {
            let record_arguments = args
                .iter()
                .enumerate()
                .filter_map(|(index, argument)| {
                    let argument = substitute_loop_names(argument.trim(), bindings);
                    let element = argument.split_once('[').and_then(|(root, suffix)| {
                        suffix.strip_suffix(']').map(|index| (root, index))
                    });
                    let is_record = identifier(&argument)
                        && (state.contains_key(&format!("@localrecord:{argument}"))
                            || shape_type(&argument, state).is_some()
                            || state.get(&argument) == Some(&Type::OptionalRecord))
                        || element.is_some_and(|(root, _)| {
                            identifier(root) && state.contains_key(&format!("@dynamic:{root}"))
                        });
                    is_record.then_some((index, argument))
                })
                .collect::<Vec<_>>();
            if let [(record_index, record_root)] = record_arguments.as_slice() {
                let mut scalar_args = Vec::new();
                for (index, argument) in args.iter().enumerate() {
                    if index == *record_index {
                        scalar_args.push(None);
                        continue;
                    }
                    let argument = substitute_loop_names(argument.trim(), bindings);
                    let (ty, value) =
                        compile_expression(&argument, state, input, input_names)?;
                    ensure!(
                        matches!(
                            ty,
                            Type::Bool | Type::Number | Type::String | Type::StringArray2
                        ),
                        "mixed record calls require scalar arguments and one record"
                    );
                    if ty == Type::StringArray2 {
                        validate_copied_array_argument(
                            &action.steps,
                            &action.params[index],
                            &argument,
                            state,
                        )?;
                    }
                    scalar_args.push(Some((ty, value)));
                }
                ensure!(
                    !loop_local_written(&action.steps, &action.params[*record_index])
                        && !loop_local_written(&action.steps, record_root),
                    "native record argument cannot be reassigned or replaced"
                );
                ensure!(
                    !state.contains_key(&format!("@action:{name}")),
                    "recursive native action call involving {name} is not supported"
                );
                validate_dynamic_loop(&action.steps, state, actions)
                    .with_context(|| format!("while calling mixed-parameter action {name}"))?;
                *budget = budget.checked_add(1).context("action expansion overflow")?;
                ensure!(*budget <= 4096, "native action expansion exceeds 4096");
                let element = record_root
                    .split_once('[')
                    .and_then(|(collection, suffix)| {
                        suffix
                            .strip_suffix(']')
                            .map(|index| (collection.to_owned(), index.to_owned()))
                    })
                    .filter(|(collection, _)| {
                        state.contains_key(&format!("@dynamic:{collection}"))
                    });
                let local_element_collection = element
                    .as_ref()
                    .map(|(collection, _)| collection)
                    .filter(|collection| {
                        state.contains_key(&format!("@localcollection:{collection}"))
                    });
                if let Some(collection) = local_element_collection {
                    ensure!(
                        action.params[*record_index] == *collection
                            || !references_name(&action.steps, collection),
                        "called action cannot access caller local {collection} by name"
                    );
                }
                let local_record = state.contains_key(&format!("@localrecord:{record_root}"));
                if let Some((collection, _)) = &element {
                    validate_dynamic_alias_scope(&action.steps, state, actions, collection)
                        .with_context(|| format!("while passing collection element to {name}"))?;
                } else {
                    ensure!(
                        shape_type(record_root, state).is_some()
                            || local_record
                            || state.get(record_root) == Some(&Type::OptionalRecord),
                        "native record arguments require a local, state, or dynamic collection record"
                    );
                }
                let mut callee_state = state.clone();
                callee_state.remove("@implicitlocalsinitialized");
                clear_continue_label(&mut callee_state);
                let locals = state
                    .keys()
                    .filter_map(|key| {
                        key.strip_prefix("@local:")
                            .or_else(|| key.strip_prefix("@localrecord:"))
                            .or_else(|| key.strip_prefix("@localcollection:"))
                            .or_else(|| key.strip_prefix("@localstringlist:"))
                            .or_else(|| key.strip_prefix("@localstrings:"))
                    })
                    .filter(|local| !local_record || *local != record_root)
                    .filter(|local| {
                        !local_element_collection
                            .is_some_and(|collection| *local == collection)
                    })
                    .collect::<Vec<_>>();
                callee_state.retain(|key, _| {
                    !locals.iter().any(|local| {
                        key == *local
                            || key.starts_with(&format!("{local}."))
                            || key.starts_with(&format!("{local}["))
                            || key == &format!("@local:{local}")
                            || key == &format!("@localrecord:{local}")
                            || key == &format!("@localcollection:{local}")
                            || key == &format!("@readonlycollection:{local}")
                            || key == &format!("@localstringlist:{local}")
                            || key == &format!("@localstrings:{local}")
                            || key == &format!("@sharedarray:{local}")
                            || key == &format!("@optionalarray:{local}")
                            || key == &format!("@dynamic:{local}")
                            || key == &format!("@generic:{local}")
                    })
                });
                let mut declarations = String::new();
                let mut callee_bindings = BTreeMap::new();
                let mut record_expression = record_root.clone();
                if let Some((collection, index)) = element {
                    let (ty, index) = compile_expression(&index, state, input, input_names)?;
                    ensure!(ty == Type::Number, "collection index must be numeric");
                    let mut local = format!("guppie_mixed_argument_index_{}", *budget);
                    while callee_state.contains_key(&local) || bindings.contains_key(&local) {
                        local.push('_');
                    }
                    let access = collection_access(&collection, state);
                    result.push_str(&format!(
                        "let local_{local} = guppie_index({index}, {access}.len(), {collection:?})? as f64;\n"
                    ));
                    callee_state.insert(local.clone(), Type::Number);
                    callee_state.insert(format!("@local:{local}"), Type::Number);
                    callee_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
                    record_expression = format!("{collection}[{local}]");
                }
                for (index, param) in action.params.iter().enumerate() {
                    if index == *record_index {
                        if record_expression != *param {
                            callee_bindings.insert(param.clone(), record_expression.clone());
                        }
                        continue;
                    }
                    let Some((ty, value)) = scalar_args[index].as_ref() else {
                        unreachable!("scalar argument was compiled")
                    };
                    let member_prefix = format!("{param}.");
                    let index_prefix = format!("{param}[");
                    let metadata_suffix = format!(":{param}");
                    callee_state.retain(|key, _| {
                        key == record_root
                            || (!key.starts_with(&member_prefix)
                                && !key.starts_with(&index_prefix)
                                && !key.ends_with(&metadata_suffix)
                                && key != param)
                    });
                    callee_state.insert(param.clone(), *ty);
                    callee_state.insert(format!("@local:{param}"), *ty);
                    if *ty == Type::StringArray2 {
                        callee_state.insert(format!("@fixed:{param}:2"), Type::Bool);
                        callee_state.insert(format!("{param}[0]"), Type::String);
                        callee_state.insert(format!("{param}[1]"), Type::String);
                    }
                    let mutable = if loop_local_written(&action.steps, param) {
                        "mut "
                    } else {
                        ""
                    };
                    declarations.push_str(&format!("let {mutable}local_{param} = {value};\n"));
                }
                callee_state.insert(format!("@action:{name}"), Type::Bool);
                let body = compile_steps(
                    &action.steps,
                    &callee_state,
                    actions,
                    sounds,
                    music,
                    false,
                    calls,
                    input_names,
                    &callee_bindings,
                    false,
                    budget,
                )
                .with_context(|| format!("mixed-parameter action {name}"))?;
                if dynamic {
                    result.push_str(&format!(
                        "(|| -> Result<(), String> {{\n{declarations}{body} Ok(())\n}})()?;\n"
                    ));
                } else {
                    result.push_str(&format!("{{\n{declarations}{body}}}\n"));
                }
                return Ok(());
            }
        }
        ensure!(
            action.params.len() == 1 && action.params[0] != "input",
            "native calls support one record parameter"
        );
        ensure!(
            args.len() == 1,
            "native call {name} requires one record argument"
        );
        let mut root = substitute_loop_names(args[0].trim(), bindings);
        let element = root
            .split_once('[')
            .and_then(|(collection, suffix)| {
                suffix
                    .strip_suffix(']')
                    .map(|index| (collection.to_owned(), index.to_owned()))
            })
            .filter(|(collection, _)| {
                identifier(collection) && state.contains_key(&format!("@dynamic:{collection}"))
            });
        let local_element_collection = element
            .as_ref()
            .map(|(collection, _)| collection)
            .filter(|collection| {
                state.contains_key(&format!("@localcollection:{collection}"))
            });
        if let Some(collection) = local_element_collection {
            ensure!(
                action.params[0] == *collection
                    || !references_name(&action.steps, collection),
                "called action cannot access caller local {collection} by name"
            );
        }
        let local_record = state.contains_key(&format!("@localrecord:{root}"));
        ensure!(
            element.is_some()
                || (identifier(&root)
                    && (local_record
                        || shape_type(&root, state).is_some()
                        || state.get(&root) == Some(&Type::OptionalRecord))),
            "native record arguments require a local, state, or dynamic collection record"
        );
        let param = &action.params[0];
        ensure!(
            !loop_local_written(&action.steps, param) && !loop_local_written(&action.steps, &root),
            "native record argument cannot be reassigned or replaced"
        );
        if element.is_some() {
            validate_dynamic_alias_scope(
                &action.steps,
                state,
                actions,
                element
                    .as_ref()
                    .expect("checked dynamic element")
                    .0
                    .as_str(),
            )
            .with_context(|| format!("while passing collection element to {name}"))?;
        } else if local_record {
            ensure!(
                !contains_action_call(&action.steps),
                "calls inside actions receiving a local record are not supported"
            );
            ensure!(
                param == &root || !references_name(&action.steps, &root),
                "called action cannot access caller local {root} by name"
            );
        } else {
            ensure!(
                !may_replace_record(
                    &action.steps,
                    &root,
                    actions,
                    &mut BTreeSet::new(),
                    &mut BTreeMap::new()
                ),
                "an action call may replace record {root} while it is passed by reference"
            );
        }
        ensure!(
            !state.contains_key(&format!("@action:{name}")),
            "recursive native action call involving {name} is not supported"
        );
        ensure!(
            state
                .keys()
                .filter(|key| key.starts_with("@action:"))
                .count()
                < 128,
            "native record-parameter action nesting exceeds 128"
        );
        *budget = budget.checked_add(1).context("action expansion overflow")?;
        ensure!(*budget <= 4096, "native action expansion exceeds 4096");
        let mut callee_state = state.clone();
        callee_state.remove("@implicitlocalsinitialized");
        clear_continue_label(&mut callee_state);
        callee_state.retain(|key, _| {
            (!key.starts_with("@localmodel:")
                || local_element_collection.is_some_and(|collection| {
                    key.starts_with(&format!("@localmodel:{collection}"))
                }))
                && !key.starts_with("@localmodelrecord:")
                && !key.starts_with("@escapedarray:")
        });
        let locals = state
            .keys()
            .filter_map(|key| {
                key.strip_prefix("@local:")
                    .or_else(|| key.strip_prefix("@localrecord:"))
                    .or_else(|| key.strip_prefix("@localcollection:"))
                    .or_else(|| key.strip_prefix("@localstringlist:"))
                    .or_else(|| key.strip_prefix("@localstrings:"))
            })
            .filter(|name| !local_record || *name != root)
            .filter(|name| !local_element_collection.is_some_and(|collection| *name == collection))
            .collect::<Vec<_>>();
        callee_state.retain(|key, _| {
            !locals.iter().any(|local| {
                key == *local
                    || key.starts_with(&format!("{local}."))
                    || key.starts_with(&format!("{local}["))
                    || key == &format!("@local:{local}")
                    || key == &format!("@localrecord:{local}")
                    || key == &format!("@sharedrecord:{local}")
                    || key.starts_with(&format!("@sharedrecordtype:{local}:"))
                    || key == &format!("@localcollection:{local}")
                    || key == &format!("@readonlycollection:{local}")
                    || key == &format!("@localstringlist:{local}")
                    || key == &format!("@localstrings:{local}")
                    || key == &format!("@sharedarray:{local}")
                    || key == &format!("@optionalarray:{local}")
                    || key == &format!("@dynamic:{local}")
                    || key == &format!("@generic:{local}")
            })
        });
        if let Some((collection, index)) = element {
            let (ty, index) = compile_expression(&index, state, input, input_names)?;
            ensure!(ty == Type::Number, "collection index must be numeric");
            let mut local = format!("guppie_argument_index_{}", *budget);
            while callee_state.contains_key(&local) || bindings.contains_key(&local) {
                local.push('_');
            }
            let access = collection_access(&collection, state);
            result.push_str(&format!(
                "let local_{local} = guppie_index({index}, {access}.len(), {collection:?})? as f64;\n"
            ));
            callee_state.insert(local.clone(), Type::Number);
            callee_state.insert(format!("@local:{local}"), Type::Number);
            callee_state.insert("@dynamic-call-guard".to_owned(), Type::Bool);
            root = format!("{collection}[{local}]");
        }
        callee_state.insert(format!("@action:{name}"), Type::Bool);
        let callee_bindings = BTreeMap::from([(param.clone(), root)]);
        let body = compile_steps(
            &action.steps,
            &callee_state,
            actions,
            sounds,
            music,
            false,
            calls,
            input_names,
            &callee_bindings,
            false,
            budget,
        )
        .with_context(|| format!("record-parameter action {name}"))?;
        if dynamic {
            result.push_str(&format!(
                "(|| -> Result<(), String> {{\n{body} Ok(())\n}})()?;\n"
            ));
        } else {
            result.push_str(&format!("(|| {{\n{body} }})();\n"));
        }
    }
    Ok(())
}
