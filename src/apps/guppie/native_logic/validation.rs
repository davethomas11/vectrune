//! Action lifetime, collection, and call validation for native Guppie logic.

use super::{
    assignment, constant_loop_number, expression_list, find_local_array_aliases, push_arguments,
    shared_collection_type, substitute_loop_names, ActionDefinition, ActionStep, BTreeMap,
    BTreeSet, HashMap, Result, Type,
};
use anyhow::{ensure, Context};

pub(super) fn validate_dynamic_loop(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
) -> Result<()> {
    analyze_dynamic_loop_transfer(steps, state, actions, None, true).map(|_| ())
}

pub(super) fn validate_dynamic_alias_scope(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    collection: &str,
) -> Result<()> {
    validate_dynamic_loop_transfer(steps, state, actions, Some(collection))
}

fn dynamic_loop_source(collection: &str, state: &BTreeMap<String, Type>) -> Option<String> {
    if state.contains_key(&format!("@dynamic:{collection}"))
        || state.contains_key(&format!("@sidelevelgeneric:{collection}"))
        || state.contains_key(&format!("@recordarray:{collection}"))
    {
        return Some(collection.to_owned());
    }
    let args = collection
        .strip_prefix("range(")
        .and_then(|text| text.strip_suffix(')'))?;
    expression_list(args).ok()?.into_iter().find_map(|bound| {
        let bound = bound.trim();
        let root = bound.strip_suffix(".length").or_else(|| {
            bound
                .strip_prefix("len(")
                .and_then(|value| value.strip_suffix(')'))
        })?;
        (state.contains_key(&format!("@dynamic:{root}"))
            || state.contains_key(&format!("@sidelevelgeneric:{root}"))
            || state.contains_key(&format!("@recordarray:{root}")))
        .then(|| root.to_owned())
    })
}

pub(super) fn validate_dynamic_loop_transfer(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    transfer: Option<&str>,
) -> Result<()> {
    analyze_dynamic_loop_transfer(steps, state, actions, transfer, false).map(|_| ())
}

pub(super) fn validate_dynamic_loop_transfer_for_snapshot(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    transfer: &str,
) -> Result<bool> {
    analyze_dynamic_loop_transfer(steps, state, actions, Some(transfer), true)
}

fn analyze_dynamic_loop_transfer(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    transfer: Option<&str>,
    allow_resize: bool,
) -> Result<bool> {
    fn validate(
        steps: &[ActionStep],
        state: &BTreeMap<String, Type>,
        actions: &HashMap<String, ActionDefinition>,
        active: &mut BTreeSet<String>,
        safe: &mut BTreeSet<String>,
        loop_collections: &mut Vec<String>,
        resized: &mut bool,
        allow_resize: bool,
    ) -> Result<()> {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let statement = raw.trim();
                    if let Some(call) = statement.strip_prefix("call ") {
                        let (name, args) = call_parts(call);
                        let action = actions
                            .get(name)
                            .with_context(|| format!("unknown action {name}"))?;
                        let matching_arguments = expression_list(args)
                            .is_ok_and(|arguments| arguments.len() == action.params.len());
                        let input_argument =
                            action.params == ["input"] && matches!(args.trim(), "input" | "{}");
                        ensure!(
                            (args.is_empty() && action.params.is_empty())
                                || (matching_arguments
                                    && action.params.iter().all(|param| param != "input"))
                                || input_argument,
                            "dynamic collection calls must match supported action parameters"
                        );
                        if !safe.contains(name) {
                            ensure!(
                                active.len() < 128,
                                "dynamic collection call analysis exceeds 128 actions"
                            );
                            ensure!(
                                active.insert(name.to_owned()),
                                "recursive native action call involving {name} is not supported"
                            );
                            validate(
                                &action.steps,
                                state,
                                actions,
                                active,
                                safe,
                                loop_collections,
                                resized,
                                allow_resize,
                            )
                            .with_context(|| {
                                format!("action {name} while a dynamic collection is in use")
                            })?;
                            active.remove(name);
                            safe.insert(name.to_owned());
                        }
                    }
                    for root in state.keys().filter_map(|key| key.strip_prefix("@dynamic:")) {
                        let assignment_to_root =
                            assignment(statement).is_some_and(|(target, _, _)| target == root);
                        let pushed_root = statement
                            .strip_prefix("array.push(")
                            .and_then(|args| args.split_once(',').map(|(name, _)| name.trim()))
                            .or_else(|| {
                                statement.split_once(".push(").map(|(name, _)| name.trim())
                            });
                        let deleted_root = statement.strip_prefix("delete ").and_then(|target| {
                            target.trim().split_once('[').map(|(name, _)| name.trim())
                        });
                        let resizes_root = assignment_to_root
                            || pushed_root == Some(root)
                            || deleted_root == Some(root);
                        if resizes_root {
                            if loop_collections.iter().any(|collection| collection == root) {
                                if allow_resize {
                                    *resized = true;
                                } else {
                                    ensure!(
                                        false,
                                        "cannot resize dynamic collection {root} while iterating {}",
                                        loop_collections.join(", ")
                                    );
                                }
                            }
                        }
                    }
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    validate(
                        steps,
                        state,
                        actions,
                        active,
                        safe,
                        loop_collections,
                        resized,
                        allow_resize,
                    )?;
                    for branch in else_branches {
                        validate(
                            &branch.steps,
                            state,
                            actions,
                            active,
                            safe,
                            loop_collections,
                            resized,
                            allow_resize,
                        )?;
                    }
                    validate(
                        else_steps,
                        state,
                        actions,
                        active,
                        safe,
                        loop_collections,
                        resized,
                        allow_resize,
                    )?;
                }
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        validate(
                            &case.steps,
                            state,
                            actions,
                            active,
                            safe,
                            loop_collections,
                            resized,
                            allow_resize,
                        )?;
                    }
                }
                ActionStep::ForLoop {
                    collection, steps, ..
                } => {
                    let source = dynamic_loop_source(collection, state);
                    if let Some(source) = &source {
                        ensure!(
                            loop_collections.len() < 8,
                            "dynamic collection loops cannot exceed 8 nested levels"
                        );
                        loop_collections.push(source.clone());
                    }
                    let result = validate(
                        steps,
                        state,
                        actions,
                        active,
                        safe,
                        loop_collections,
                        resized,
                        allow_resize,
                    );
                    if source.is_some() {
                        loop_collections.pop();
                    }
                    result?;
                }
            }
        }
        Ok(())
    }
    let mut scoped_state = state.clone();
    let mut scoped_aliases = state
        .keys()
        .filter_map(|key| key.strip_prefix("@sharedarray:"))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    find_local_array_aliases(steps, &mut scoped_aliases);
    for alias in scoped_aliases {
        scoped_state.insert(format!("@dynamic:{alias}"), Type::Bool);
    }
    let mut loop_collections = transfer
        .map(|source| vec![source.to_owned()])
        .unwrap_or_default();
    loop {
        let aliases = scoped_state
            .keys()
            .filter_map(|key| key.strip_prefix("@arrayalias:"))
            .filter_map(|alias| alias.split_once(':'))
            .filter(|(_, source)| loop_collections.iter().any(|root| root == source))
            .map(|(alias, _)| alias.to_owned())
            .filter(|alias| !loop_collections.contains(alias))
            .collect::<Vec<_>>();
        if aliases.is_empty() {
            break;
        }
        loop_collections.extend(aliases);
    }
    let mut local_aliases = loop_collections.iter().cloned().collect::<BTreeSet<_>>();
    find_local_array_aliases(steps, &mut local_aliases);
    for alias in local_aliases {
        if !loop_collections.contains(&alias) {
            loop_collections.push(alias);
        }
    }
    let mut resized = false;
    validate(
        steps,
        &scoped_state,
        actions,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
        &mut loop_collections,
        &mut resized,
        allow_resize,
    )?;
    Ok(resized)
}

pub(super) fn loop_local_written(steps: &[ActionStep], name: &str) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            assignment(raw.trim()).is_some_and(|(target, _, _)| target == name)
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            loop_local_written(steps, name)
                || else_branches
                    .iter()
                    .any(|branch| loop_local_written(&branch.steps, name))
                || loop_local_written(else_steps, name)
        }
        ActionStep::ForLoop {
            item_name,
            index_name,
            steps,
            ..
        } => {
            item_name != name
                && index_name.as_deref() != Some(name)
                && loop_local_written(steps, name)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| loop_local_written(&case.steps, name)),
    })
}

pub(super) fn mutates_name(steps: &[ActionStep], name: &str) -> bool {
    let is_target = |target: &str| {
        target == name
            || target
                .strip_prefix(name)
                .is_some_and(|suffix| suffix.starts_with('.') || suffix.starts_with('['))
    };
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            let statement = raw.trim();
            assignment(statement).is_some_and(|(target, _, _)| is_target(target))
                || push_arguments(statement)
                    .ok()
                    .flatten()
                    .is_some_and(|(target, _)| is_target(target))
                || statement
                    .strip_prefix("delete ")
                    .is_some_and(|target| is_target(target.trim()))
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            mutates_name(steps, name)
                || else_branches
                    .iter()
                    .any(|branch| mutates_name(&branch.steps, name))
                || mutates_name(else_steps, name)
        }
        ActionStep::ForLoop { steps, .. } => mutates_name(steps, name),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| mutates_name(&case.steps, name)),
    })
}

pub(super) fn call_parts(source: &str) -> (&str, &str) {
    let source = source.trim();
    source
        .split_once(char::is_whitespace)
        .map_or((source, ""), |(name, args)| (name, args.trim()))
}

pub(super) fn range_loop_names(steps: &[ActionStep], state: &mut BTreeMap<String, Type>) {
    for step in steps {
        match step {
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                if collection.trim().starts_with("range(") {
                    for name in std::iter::once(item_name).chain(index_name.iter()) {
                        if !state.contains_key(name) {
                            state.insert(name.clone(), Type::Number);
                            state.insert(format!("@local:{name}"), Type::Number);
                        }
                    }
                }
                range_loop_names(steps, state);
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                range_loop_names(steps, state);
                for branch in else_branches {
                    range_loop_names(&branch.steps, state);
                }
                range_loop_names(else_steps, state);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    range_loop_names(&case.steps, state);
                }
            }
            ActionStep::Statement(_) => {}
        }
    }
}

pub(super) fn has_local_collections(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw
            .trim()
            .strip_prefix("local ")
            .or_else(|| raw.trim().strip_prefix("let "))
            .and_then(assignment)
            .is_some_and(|(_, op, expression)| {
                op == "="
                    && (expression == "[]" || expression.contains('?') && expression.contains('['))
            }),
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_local_collections(steps)
                || else_branches
                    .iter()
                    .any(|branch| has_local_collections(&branch.steps))
                || has_local_collections(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => has_local_collections(steps),
        ActionStep::Match { cases, .. } => {
            cases.iter().any(|case| has_local_collections(&case.steps))
        }
    })
}

pub(super) fn has_music_play(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            raw.trim().starts_with("music.play(") || raw.trim().starts_with("music.play ")
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_music_play(steps)
                || else_branches
                    .iter()
                    .any(|branch| has_music_play(&branch.steps))
                || has_music_play(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => has_music_play(steps),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| has_music_play(&case.steps)),
    })
}

pub(super) fn has_sound_play(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            raw.trim().starts_with("sound.play(") || raw.trim().starts_with("sound.play ")
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_sound_play(steps)
                || else_branches
                    .iter()
                    .any(|branch| has_sound_play(&branch.steps))
                || has_sound_play(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => has_sound_play(steps),
        ActionStep::Match { cases, .. } => cases.iter().any(|case| has_sound_play(&case.steps)),
    })
}

pub(super) fn has_indexed_literal(steps: &[ActionStep]) -> bool {
    fn contains(source: &str) -> bool {
        let mut quoted = false;
        let mut escaped = false;
        let mut after_close = false;
        for ch in source.chars() {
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
            if ch == '"' {
                quoted = true;
                after_close = false;
            } else if ch == '[' && after_close {
                return true;
            } else if !ch.is_whitespace() {
                after_close = ch == ']';
            }
        }
        false
    }
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => contains(raw),
        ActionStep::Conditional {
            condition,
            steps,
            else_branches,
            else_steps,
        } => {
            contains(condition)
                || has_indexed_literal(steps)
                || else_branches
                    .iter()
                    .any(|branch| contains(&branch.condition) || has_indexed_literal(&branch.steps))
                || has_indexed_literal(else_steps)
        }
        ActionStep::ForLoop {
            collection, steps, ..
        } => contains(collection) || has_indexed_literal(steps),
        ActionStep::Match { expression, cases } => {
            contains(expression)
                || cases
                    .iter()
                    .any(|case| contains(&case.pattern) || has_indexed_literal(&case.steps))
        }
    })
}

pub(super) fn has_runtime_range(steps: &[ActionStep], state: &BTreeMap<String, Type>) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::ForLoop {
            collection, steps, ..
        } => {
            collection
                .trim()
                .strip_prefix("range(")
                .and_then(|args| args.strip_suffix(')'))
                .is_some_and(|args| {
                    expression_list(args).map_or(true, |args| {
                        args.iter()
                            .any(|arg| constant_loop_number(arg, state).is_err())
                    })
                })
                || has_runtime_range(steps, state)
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            has_runtime_range(steps, state)
                || else_branches
                    .iter()
                    .any(|branch| has_runtime_range(&branch.steps, state))
                || has_runtime_range(else_steps, state)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| has_runtime_range(&case.steps, state)),
        ActionStep::Statement(_) => false,
    })
}

pub(super) fn contains_action_call(steps: &[ActionStep]) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw.trim().starts_with("call "),
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            contains_action_call(steps)
                || else_branches
                    .iter()
                    .any(|branch| contains_action_call(&branch.steps))
                || contains_action_call(else_steps)
        }
        ActionStep::ForLoop { steps, .. } => contains_action_call(steps),
        ActionStep::Match { cases, .. } => {
            cases.iter().any(|case| contains_action_call(&case.steps))
        }
    })
}

pub(super) fn references_name(steps: &[ActionStep], name: &str) -> bool {
    let bindings = BTreeMap::from([(name.to_owned(), "__guppie_caller_local__".to_owned())]);
    fn contains(source: &str, bindings: &BTreeMap<String, String>) -> bool {
        substitute_loop_names(source, bindings) != source
    }
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => contains(raw, &bindings),
        ActionStep::Conditional {
            condition,
            steps,
            else_branches,
            else_steps,
        } => {
            contains(condition, &bindings)
                || references_name(steps, name)
                || else_branches.iter().any(|branch| {
                    contains(&branch.condition, &bindings) || references_name(&branch.steps, name)
                })
                || references_name(else_steps, name)
        }
        ActionStep::ForLoop {
            item_name,
            index_name,
            collection,
            steps,
        } => {
            item_name == name
                || index_name.as_deref() == Some(name)
                || contains(collection, &bindings)
                || references_name(steps, name)
        }
        ActionStep::Match { expression, cases } => {
            contains(expression, &bindings)
                || cases.iter().any(|case| {
                    contains(&case.pattern, &bindings) || references_name(&case.steps, name)
                })
        }
    })
}

pub(super) fn validate_copied_array_argument(
    steps: &[ActionStep],
    param: &str,
    argument: &str,
    state: &BTreeMap<String, Type>,
) -> Result<()> {
    ensure!(
        !contains_action_call(steps),
        "actions receiving a fixed string array cannot call other actions"
    );
    ensure!(
        !mutates_name(steps, param),
        "array argument {param} is read-only"
    );
    let source = argument
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    ensure!(
        source.is_empty() || !references_name(steps, source),
        "array argument source {source} cannot be accessed directly during the call"
    );
    if let Some(group) = shared_collection_type(source, state) {
        for alias in state.keys().filter_map(|key| {
            let (root, candidate) = key.strip_prefix("@shared:")?.split_once(':')?;
            (candidate == group).then_some(root)
        }) {
            ensure!(
                !references_name(steps, alias),
                "shared array argument source {alias} cannot be accessed directly during the call"
            );
        }
    }
    Ok(())
}

pub(super) fn may_replace_record(
    steps: &[ActionStep],
    root: &str,
    actions: &HashMap<String, ActionDefinition>,
    active: &mut BTreeSet<String>,
    cached: &mut BTreeMap<String, bool>,
) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => {
            let statement = raw.trim();
            if assignment(statement).is_some_and(|(target, _, _)| target == root) {
                return true;
            }
            if let Some(name) = statement.strip_prefix("call ") {
                let (name, _) = call_parts(name);
                if let Some(replacement) = cached.get(name) {
                    return *replacement;
                }
                if !active.insert(name.to_owned()) {
                    return true;
                }
                let replacement = actions.get(name).is_none_or(|action| {
                    may_replace_record(&action.steps, root, actions, active, cached)
                });
                active.remove(name);
                cached.insert(name.to_owned(), replacement);
                replacement
            } else {
                false
            }
        }
        ActionStep::Conditional {
            steps,
            else_branches,
            else_steps,
            ..
        } => {
            may_replace_record(steps, root, actions, active, cached)
                || else_branches
                    .iter()
                    .any(|branch| may_replace_record(&branch.steps, root, actions, active, cached))
                || may_replace_record(else_steps, root, actions, active, cached)
        }
        ActionStep::ForLoop { steps, .. } => {
            may_replace_record(steps, root, actions, active, cached)
        }
        ActionStep::Match { cases, .. } => cases
            .iter()
            .any(|case| may_replace_record(&case.steps, root, actions, active, cached)),
    })
}

pub(super) fn validate_record_array_lifetimes(
    steps: &[ActionStep],
    state: &BTreeMap<String, Type>,
    actions: &HashMap<String, ActionDefinition>,
    bindings: &BTreeMap<String, String>,
) -> Result<()> {
    fn visit(
        steps: &[ActionStep],
        state: &BTreeMap<String, Type>,
        actions: &HashMap<String, ActionDefinition>,
        bindings: &BTreeMap<String, String>,
        aliases: &BTreeSet<String>,
        active: &mut BTreeSet<String>,
    ) -> Result<()> {
        let mut aliases = aliases.clone();
        let mut bindings = bindings.clone();
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let statement = substitute_loop_names(raw, &bindings);
                    let statement = statement.trim();
                    if let Some(declaration) = statement
                        .strip_prefix("local ")
                        .or_else(|| statement.strip_prefix("let "))
                    {
                        if let Some((name, "=", value)) = assignment(declaration) {
                            if aliases.contains(value) {
                                aliases.insert(name.to_owned());
                            } else if state.get(value) == Some(&Type::OptionalRecord) {
                                bindings.insert(name.to_owned(), value.to_owned());
                            }
                        }
                        continue;
                    }
                    if let Some((target, _, _)) = assignment(statement) {
                        ensure!(!aliases.contains(target)
                            && !state.keys().filter_map(|key| key.strip_prefix("@recordarray:"))
                                .any(|path| path.starts_with(&format!("{target}."))),
                            "cannot replace a record or model array while a collection element is in use");
                    }
                    if let Some((target, _)) = push_arguments(statement)? {
                        ensure!(!aliases.contains(target),
                            "cannot resize a record model array while a collection element is in use");
                    }
                    if let Some(target) = statement
                        .strip_prefix("delete ")
                        .and_then(|value| value.split_once('[').map(|(root, _)| root.trim()))
                    {
                        ensure!(!aliases.contains(target),
                            "cannot resize a record model array while a collection element is in use");
                    }
                    if let Some(call) = statement.strip_prefix("call ") {
                        let (name, args) = call_parts(call);
                        let action = actions
                            .get(name)
                            .with_context(|| format!("unknown action {name}"))?;
                        ensure!(
                            active.insert(name.to_owned()),
                            "recursive native action call involving {name} is not supported"
                        );
                        let mut callee_bindings = BTreeMap::new();
                        if action.params.len() == 1 && action.params[0] != "input" {
                            let arguments = expression_list(args)?;
                            if arguments.len() == 1 {
                                callee_bindings.insert(
                                    action.params[0].clone(),
                                    arguments[0].trim().to_owned(),
                                );
                            }
                        }
                        visit(
                            &action.steps,
                            state,
                            actions,
                            &callee_bindings,
                            &aliases,
                            active,
                        )?;
                        active.remove(name);
                    }
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    visit(steps, state, actions, &bindings, &aliases, active)?;
                    for branch in else_branches {
                        visit(&branch.steps, state, actions, &bindings, &aliases, active)?;
                    }
                    visit(else_steps, state, actions, &bindings, &aliases, active)?;
                }
                ActionStep::ForLoop { steps, .. } => {
                    visit(steps, state, actions, &bindings, &aliases, active)?
                }
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        visit(&case.steps, state, actions, &bindings, &aliases, active)?;
                    }
                }
            }
        }
        Ok(())
    }
    let aliases = state
        .keys()
        .filter_map(|key| {
            key.strip_prefix("@recordarray:")
                .or_else(|| key.strip_prefix("@optionalarray:"))
                .map(str::to_owned)
        })
        .collect();
    visit(
        steps,
        state,
        actions,
        bindings,
        &aliases,
        &mut BTreeSet::new(),
    )
}
