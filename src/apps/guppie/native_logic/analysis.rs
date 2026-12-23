//! State, collection, and record analysis for native Guppie logic.

use super::{
    assignment, collection_element, compile_expression, expression_list, identifier, object_fields,
    push_arguments, record_conditional, record_literals, state_identifier, substitute_loop_names,
    tokenize, ActionDefinition, ActionStep, BTreeMap, BTreeSet, HashMap, LogicDefinition, Result,
    Token, Type,
};
use anyhow::{bail, ensure, Context};

pub(super) fn find_collection_items(
    steps: &[ActionStep],
    root: &str,
    include_assignments: bool,
    result: &mut Vec<BTreeMap<String, String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((name, value)) = push_arguments(statement.trim())? {
                    if name == root {
                        if value.starts_with('{') {
                            result.push(object_fields(value)?);
                        }
                    }
                }
                if include_assignments {
                    if let Some((target, "=", expression)) = assignment(statement.trim()) {
                        if target == root {
                            if let Some(inner) = expression
                                .strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                            {
                                for item in expression_list(inner)? {
                                    result.push(object_fields(&item)?);
                                }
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
                find_collection_items(steps, root, include_assignments, result)?;
                for branch in else_branches {
                    find_collection_items(&branch.steps, root, include_assignments, result)?;
                }
                find_collection_items(else_steps, root, include_assignments, result)?;
            }
            ActionStep::ForLoop { steps, .. } => {
                find_collection_items(steps, root, include_assignments, result)?
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_items(&case.steps, root, include_assignments, result)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_scoped_collection_items(
    steps: &[ActionStep],
    root: &str,
    state: &BTreeMap<String, Type>,
    scope: &BTreeMap<String, Type>,
    result: &mut Vec<(BTreeMap<String, String>, BTreeMap<String, Type>)>,
) -> Result<()> {
    find_scoped_constructions(steps, root, state, scope, result, false)
}

fn steps_mention_name(steps: &[ActionStep], name: &str) -> bool {
    steps.iter().any(|step| match step {
        ActionStep::Statement(raw) => raw.contains(name),
        ActionStep::Conditional {
            condition,
            steps,
            else_branches,
            else_steps,
        } => {
            condition.contains(name)
                || steps_mention_name(steps, name)
                || else_branches
                    .iter()
                    .any(|branch| branch.condition.contains(name) || steps_mention_name(&branch.steps, name))
                || steps_mention_name(else_steps, name)
        }
        ActionStep::ForLoop {
            collection, steps, ..
        } => collection.contains(name) || steps_mention_name(steps, name),
        ActionStep::Match { expression, cases } => {
            expression.contains(name)
                || cases
                    .iter()
                    .any(|case| case.pattern.contains(name) || steps_mention_name(&case.steps, name))
        }
    })
}

fn find_scoped_constructions(
    steps: &[ActionStep],
    root: &str,
    state: &BTreeMap<String, Type>,
    scope: &BTreeMap<String, Type>,
    result: &mut Vec<(BTreeMap<String, String>, BTreeMap<String, Type>)>,
    records: bool,
) -> Result<()> {
    if !steps_mention_name(steps, root) {
        return Ok(());
    }
    let mut local_scope = state.clone();
    local_scope.extend(scope.iter().map(|(key, ty)| (key.clone(), *ty)));
    let mut scope = local_scope;
    let mut bindings = BTreeMap::<String, String>::new();
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = substitute_loop_names(raw, &bindings);
                let statement = statement.trim();
                if !records {
                    if let Some((name, value)) = push_arguments(statement)? {
                        if name == root && value.starts_with('{') {
                            result.push((object_fields(value)?, scope.clone()));
                        }
                    }
                }
                if let Some((target, "=", expression)) = assignment(statement) {
                    if target == root {
                        if records {
                            let mut literals = Vec::new();
                            record_literals(expression, &mut literals, 0)?;
                            result.extend(literals.into_iter().map(|item| (item, scope.clone())));
                        } else if let Some(inner) = expression
                            .strip_prefix('[')
                            .and_then(|value| value.strip_suffix(']'))
                        {
                            for item in expression_list(inner)? {
                                result.push((object_fields(item)?, scope.clone()));
                            }
                        }
                    }
                }
                let declaration = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                    .unwrap_or(statement);
                if let Some((name, "=", expression)) = assignment(declaration) {
                    if state_identifier(name)
                        && (!state.contains_key(name)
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
                        && !scope.contains_key(&format!("@local:{name}"))
                        && !state.contains_key(&format!("@dynamic:{name}"))
                    {
                        if let Some((source, _)) = collection_element(expression) {
                            if state.contains_key(&format!("@dynamic:{source}")) {
                                bindings.insert(name.to_owned(), format!("{source}[0]"));
                                continue;
                            }
                        }
                        if let Ok((
                            ty @ (Type::Bool
                            | Type::Number
                            | Type::String
                            | Type::OptionalVoxelWorld),
                            _,
                        )) = compile_expression(expression, &scope, false, &mut BTreeSet::new())
                        {
                            scope.insert(name.to_owned(), ty);
                            scope.insert(format!("@local:{name}"), ty);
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
                find_scoped_constructions(steps, root, state, &scope, result, records)?;
                for branch in else_branches {
                    find_scoped_constructions(&branch.steps, root, state, &scope, result, records)?;
                }
                find_scoped_constructions(else_steps, root, state, &scope, result, records)?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
                ..
            } => {
                let mut loop_scope = scope.clone();
                if collection.trim().starts_with("range(") {
                    for name in std::iter::once(item_name).chain(index_name.iter()) {
                        loop_scope.insert(name.clone(), Type::Number);
                        loop_scope.insert(format!("@local:{name}"), Type::Number);
                    }
                }
                if state.contains_key(&format!("@dynamic:{collection}")) {
                    loop_scope.insert(format!("@localrecord:{item_name}"), Type::Bool);
                    for (key, ty) in state {
                        if let Some(field) = key.strip_prefix(&format!("{collection}[0].")) {
                            loop_scope.insert(format!("{item_name}.{field}"), *ty);
                        }
                    }
                }
                find_scoped_constructions(steps, root, state, &loop_scope, result, records)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_scoped_constructions(&case.steps, root, state, &scope, result, records)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_shared_collection_links(
    steps: &[ActionStep],
    candidates: &BTreeSet<String>,
    links: &mut BTreeSet<(String, String)>,
    loop_element: Option<(&str, &str)>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some((target, argument)) = push_arguments(raw.trim())? {
                    let source = collection_element(argument)
                        .map(|(source, _)| source)
                        .or_else(|| {
                            loop_element
                                .and_then(|(name, source)| (argument == name).then_some(source))
                        });
                    if let Some(source) = source {
                        if candidates.contains(target) && candidates.contains(source) {
                            links.insert((target.to_owned(), source.to_owned()));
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
                find_shared_collection_links(steps, candidates, links, loop_element)?;
                for branch in else_branches {
                    find_shared_collection_links(&branch.steps, candidates, links, loop_element)?;
                }
                find_shared_collection_links(else_steps, candidates, links, loop_element)?;
            }
            ActionStep::ForLoop {
                item_name,
                collection,
                steps,
                ..
            } => {
                let source = collection.trim();
                let element = candidates
                    .contains(source)
                    .then_some((item_name.as_str(), source));
                find_shared_collection_links(steps, candidates, links, element)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_shared_collection_links(&case.steps, candidates, links, loop_element)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_state_model_pushes(
    steps: &[ActionStep],
    models: &BTreeSet<String>,
    records: &BTreeSet<String>,
    links: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some((target, argument)) = push_arguments(raw.trim())? {
                    if models.contains(target) && records.contains(argument) {
                        links
                            .entry(argument.to_owned())
                            .or_default()
                            .insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_state_model_pushes(steps, models, records, links)?;
                for branch in else_branches {
                    find_state_model_pushes(&branch.steps, models, records, links)?;
                }
                find_state_model_pushes(else_steps, models, records, links)?;
            }
            ActionStep::ForLoop { steps, .. } => {
                find_state_model_pushes(steps, models, records, links)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_state_model_pushes(&case.steps, models, records, links)?;
                }
            }
        }
    }
    Ok(())
}

fn find_local_collection_names(steps: &[ActionStep], names: &mut BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some(declaration) = raw
                    .trim()
                    .strip_prefix("local ")
                    .or_else(|| raw.trim().strip_prefix("let "))
                {
                    if let Some((name, "=", "[]")) = assignment(declaration) {
                        names.insert(name.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_collection_names(steps, names);
                for branch in else_branches {
                    find_local_collection_names(&branch.steps, names);
                }
                find_local_collection_names(else_steps, names);
            }
            ActionStep::ForLoop { steps, .. } => find_local_collection_names(steps, names),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_collection_names(&case.steps, names);
                }
            }
        }
    }
}

fn conditional_model_array_sources(
    expression: &str,
    candidates: &BTreeSet<String>,
    sources: &mut BTreeSet<String>,
    depth: usize,
) -> Result<bool> {
    ensure!(depth <= 128, "conditional model array nesting exceeds 128");
    if let Some((_, yes, no)) = record_conditional(expression)? {
        return Ok(
            conditional_model_array_sources(yes, candidates, sources, depth + 1)?
                && conditional_model_array_sources(no, candidates, sources, depth + 1)?,
        );
    }
    let source = expression.trim();
    if identifier(source) && candidates.contains(source) {
        sources.insert(source.to_owned());
        return Ok(true);
    }
    Ok(false)
}

fn find_conditional_model_array_locals(
    steps: &[ActionStep],
    candidates: &BTreeSet<String>,
    locals: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                if let Some(declaration) = raw
                    .trim()
                    .strip_prefix("local ")
                    .or_else(|| raw.trim().strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        let mut sources = BTreeSet::new();
                        if conditional_model_array_sources(expression, candidates, &mut sources, 0)?
                            && !sources.is_empty()
                        {
                            locals.insert(name.to_owned(), sources);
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
                find_conditional_model_array_locals(steps, candidates, locals)?;
                for branch in else_branches {
                    find_conditional_model_array_locals(&branch.steps, candidates, locals)?;
                }
                find_conditional_model_array_locals(else_steps, candidates, locals)?;
            }
            ActionStep::ForLoop { steps, .. } => {
                find_conditional_model_array_locals(steps, candidates, locals)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_conditional_model_array_locals(&case.steps, candidates, locals)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_local_array_aliases(steps: &[ActionStep], names: &mut BTreeSet<String>) {
    fn collect_aliases(
        steps: &[ActionStep],
        aliases_by_source: &mut BTreeMap<String, Vec<String>>,
    ) {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    if let Some(declaration) = raw
                        .trim()
                        .strip_prefix("local ")
                        .or_else(|| raw.trim().strip_prefix("let "))
                    {
                        if let Some((name, "=", source)) = assignment(declaration) {
                            if state_identifier(name) {
                                aliases_by_source
                                    .entry(source.to_owned())
                                    .or_default()
                                    .push(name.to_owned());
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
                    collect_aliases(steps, aliases_by_source);
                    for branch in else_branches {
                        collect_aliases(&branch.steps, aliases_by_source);
                    }
                    collect_aliases(else_steps, aliases_by_source);
                }
                ActionStep::ForLoop { steps, .. } => collect_aliases(steps, aliases_by_source),
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        collect_aliases(&case.steps, aliases_by_source);
                    }
                }
            }
        }
    }

    let mut aliases_by_source = BTreeMap::new();
    collect_aliases(steps, &mut aliases_by_source);
    let mut pending = names.iter().cloned().collect::<Vec<_>>();
    while let Some(source) = pending.pop() {
        if let Some(aliases) = aliases_by_source.get(&source) {
            for alias in aliases {
                if names.insert(alias.clone()) {
                    pending.push(alias.clone());
                }
            }
        }
    }
}

pub(super) fn local_model_collection_links(
    steps: &[ActionStep],
    candidates: &BTreeSet<String>,
    models: &BTreeSet<String>,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut local_names = BTreeSet::new();
    find_local_collection_names(steps, &mut local_names);
    let mut conditional_locals = BTreeMap::new();
    find_conditional_model_array_locals(steps, candidates, &mut conditional_locals)?;
    local_names.extend(conditional_locals.keys().cloned());
    let mut origins = BTreeMap::new();
    let mut extended = candidates.clone();
    for name in &local_names {
        let mut aliases = BTreeSet::from([name.clone()]);
        find_local_array_aliases(steps, &mut aliases);
        extended.extend(aliases.iter().cloned());
        origins.insert(name, aliases);
    }
    let mut links = BTreeSet::new();
    find_shared_collection_links(steps, &extended, &mut links, None)?;
    let mut result: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (local, sources) in conditional_locals {
        if sources.iter().all(|source| models.contains(source)) {
            result.entry(local).or_default().extend(sources);
        }
    }
    for (target, source) in &links {
        if models.contains(target) {
            for (origin, aliases) in &origins {
                if aliases.contains(source) {
                    result
                        .entry((*origin).clone())
                        .or_default()
                        .insert(target.clone());
                }
            }
        }
        if models.contains(source) {
            for (origin, aliases) in &origins {
                if aliases.contains(target) {
                    result
                        .entry((*origin).clone())
                        .or_default()
                        .insert(source.clone());
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for (target, source) in &links {
            if origins.contains_key(target) {
                if let Some(sources) = result.get(source).cloned() {
                    let before = result.entry(target.clone()).or_default().len();
                    result.entry(target.clone()).or_default().extend(sources);
                    changed |= result[target].len() != before;
                }
            }
            if origins.contains_key(source) {
                if let Some(sources) = result.get(target).cloned() {
                    let before = result.entry(source.clone()).or_default().len();
                    result.entry(source.clone()).or_default().extend(sources);
                    changed |= result[source].len() != before;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(result)
}

pub(super) fn find_local_model_record_links(
    steps: &[ActionStep],
    models: &BTreeSet<String>,
    locals: &BTreeSet<String>,
    links: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<()> {
    let mut locals = locals.clone();
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        locals.remove(name);
                        if expression.starts_with('{') {
                            locals.insert(name.to_owned());
                        }
                    }
                } else if let Some((target, argument)) = push_arguments(statement)? {
                    if models.contains(target) && locals.contains(argument) {
                        links
                            .entry(argument.to_owned())
                            .or_default()
                            .insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_model_record_links(steps, models, &locals, links)?;
                for branch in else_branches {
                    find_local_model_record_links(&branch.steps, models, &locals, links)?;
                }
                find_local_model_record_links(else_steps, models, &locals, links)?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                steps,
                ..
            } => {
                let mut scoped = locals.clone();
                scoped.remove(item_name);
                if let Some(index) = index_name {
                    scoped.remove(index);
                }
                find_local_model_record_links(steps, models, &scoped, links)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_model_record_links(&case.steps, models, &locals, links)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_local_model_record_fields(
    steps: &[ActionStep],
    records: &BTreeMap<String, BTreeSet<String>>,
    scope: &BTreeMap<String, Type>,
    result: &mut Vec<(BTreeSet<String>, String, Type)>,
) -> Result<()> {
    let mut scope = scope.clone();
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
                if let Some(targets) = records.get(name).filter(|_| expression.starts_with('{')) {
                    for (field, expression) in object_fields(expression)? {
                        if let Ok((ty, _)) =
                            compile_expression(&expression, &scope, false, &mut BTreeSet::new())
                        {
                            if matches!(ty, Type::Number | Type::Bool | Type::String) {
                                result.push((targets.clone(), field, ty));
                            }
                        }
                    }
                } else if let Ok((ty, _)) =
                    compile_expression(expression, &scope, false, &mut BTreeSet::new())
                {
                    scope.insert(name.to_owned(), ty);
                    scope.insert(format!("@local:{name}"), ty);
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_model_record_fields(steps, records, &scope, result)?;
                for branch in else_branches {
                    find_local_model_record_fields(&branch.steps, records, &scope, result)?;
                }
                find_local_model_record_fields(else_steps, records, &scope, result)?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                let mut inner = scope.clone();
                if collection.trim().starts_with("range(") {
                    inner.insert(item_name.clone(), Type::Number);
                    inner.insert(format!("@local:{item_name}"), Type::Number);
                }
                if let Some(index) = index_name {
                    inner.insert(index.clone(), Type::Number);
                    inner.insert(format!("@local:{index}"), Type::Number);
                }
                find_local_model_record_fields(steps, records, &inner, result)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_model_record_fields(&case.steps, records, &scope, result)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn find_local_collection_writes(
    steps: &[ActionStep],
    root: &str,
    aliases: &BTreeSet<String>,
    writes: &mut BTreeMap<String, Vec<String>>,
) {
    let mut aliases = aliases.clone();
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                if let Some(declaration) = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        aliases.remove(name);
                        if let Some(index) = expression
                            .strip_prefix(root)
                            .and_then(|s| s.strip_prefix('['))
                            .and_then(|s| s.strip_suffix(']'))
                        {
                            if !index.is_empty() {
                                aliases.insert(name.to_owned());
                            }
                        }
                    }
                    continue;
                }
                if let Some((target, "=", expression)) = assignment(statement) {
                    let member = target
                        .strip_prefix(root)
                        .and_then(|s| s.strip_prefix('['))
                        .and_then(|s| s.split_once("].").map(|(_, member)| member))
                        .or_else(|| {
                            target.split_once('.').and_then(|(alias, member)| {
                                aliases.contains(alias).then_some(member)
                            })
                        });
                    if let Some(member) = member.filter(|member| identifier(member)) {
                        writes
                            .entry(member.to_owned())
                            .or_default()
                            .push(expression.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_local_collection_writes(steps, root, &aliases, writes);
                for branch in else_branches {
                    find_local_collection_writes(&branch.steps, root, &aliases, writes);
                }
                find_local_collection_writes(else_steps, root, &aliases, writes);
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                let mut loop_aliases = aliases.clone();
                loop_aliases.remove(item_name);
                if let Some(index_name) = index_name {
                    loop_aliases.remove(index_name);
                }
                if collection.trim() == root {
                    loop_aliases.insert(item_name.clone());
                }
                find_local_collection_writes(steps, root, &loop_aliases, writes);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_local_collection_writes(&case.steps, root, &aliases, writes);
                }
            }
        }
    }
}

pub(super) fn find_collection_loop_aliases(
    steps: &[ActionStep],
    root: &str,
    aliases: &mut BTreeSet<String>,
) {
    for step in steps {
        match step {
            ActionStep::ForLoop {
                item_name,
                collection,
                steps,
                ..
            } => {
                if collection.trim() == root {
                    aliases.insert(item_name.clone());
                }
                find_collection_loop_aliases(steps, root, aliases);
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_collection_loop_aliases(steps, root, aliases);
                for branch in else_branches {
                    find_collection_loop_aliases(&branch.steps, root, aliases);
                }
                find_collection_loop_aliases(else_steps, root, aliases);
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_collection_loop_aliases(&case.steps, root, aliases);
                }
            }
            ActionStep::Statement(_) => {}
        }
    }
}

pub(super) fn find_state_assignments(steps: &[ActionStep], root: &str, result: &mut Vec<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((target, _, expression)) = assignment(statement.trim()) {
                    if target == root {
                        result.push(expression.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_state_assignments(steps, root, result);
                for branch in else_branches {
                    find_state_assignments(&branch.steps, root, result);
                }
                find_state_assignments(else_steps, root, result);
            }
            ActionStep::ForLoop { steps, .. } => find_state_assignments(steps, root, result),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_state_assignments(&case.steps, root, result);
                }
            }
        }
    }
}

pub(super) fn find_record_field_assignments(
    steps: &[ActionStep],
    roots: &BTreeSet<String>,
    result: &mut Vec<(String, String)>,
) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((target, _, expression)) = assignment(statement.trim()) {
                    if let Some((root, member)) = target.split_once('.') {
                        if roots.contains(root) && identifier(member) {
                            result.push((member.to_owned(), expression.to_owned()));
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
                find_record_field_assignments(steps, roots, result);
                for branch in else_branches {
                    find_record_field_assignments(&branch.steps, roots, result);
                }
                find_record_field_assignments(else_steps, roots, result);
            }
            ActionStep::ForLoop { steps, .. } => {
                find_record_field_assignments(steps, roots, result)
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_record_field_assignments(&case.steps, roots, result);
                }
            }
        }
    }
}

pub(super) fn shared_state_record_groups(
    logic: &LogicDefinition,
    host_records: &BTreeSet<String>,
) -> Result<BTreeMap<String, String>> {
    let records = logic
        .state
        .iter()
        .filter_map(|(name, value)| {
            if host_records.contains(name) {
                return None;
            }
            let value = serde_json::from_str::<serde_json::Value>(value).ok()?;
            let fields = value.as_object()?;
            if fields.is_empty()
                || fields.iter().any(|(name, value)| {
                    !identifier(name)
                        || !(value.is_boolean() || value.is_number() || value.is_string())
                })
            {
                return None;
            }
            let types = fields
                .iter()
                .map(|(name, value)| {
                    let ty = if value.is_boolean() {
                        Type::Bool
                    } else if value.is_number() {
                        Type::Number
                    } else {
                        Type::String
                    };
                    (name.clone(), ty)
                })
                .collect::<BTreeMap<_, _>>();
            Some((name.clone(), types))
        })
        .collect::<BTreeMap<_, _>>();
    let mut groups = BTreeMap::<String, BTreeSet<String>>::new();
    for (target, schema) in &records {
        for action in logic.actions.values() {
            let mut assignments = Vec::new();
            find_state_assignments(&action.steps, target, &mut assignments);
            for source in assignments {
                let source = source.trim();
                if source == target || !records.contains_key(source) {
                    continue;
                }
                ensure!(
                    records.get(source) == Some(schema),
                    "shared state records {target} and {source} require identical scalar fields"
                );
                groups
                    .entry(target.clone())
                    .or_default()
                    .insert(source.to_owned());
                groups
                    .entry(source.to_owned())
                    .or_default()
                    .insert(target.clone());
            }
        }
    }
    let mut result = BTreeMap::new();
    for name in groups.keys() {
        if result.contains_key(name) {
            continue;
        }
        let mut pending = vec![name.clone()];
        while let Some(current) = pending.pop() {
            if result.insert(current.clone(), name.clone()).is_some() {
                continue;
            }
            pending.extend(
                groups[&current]
                    .iter()
                    .filter(|next| !result.contains_key(*next))
                    .cloned(),
            );
        }
    }
    Ok(result)
}

pub(super) fn host_record_roots(
    logic: &LogicDefinition,
    side_level_locals: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeSet<String> {
    let candidates = logic
        .state
        .iter()
        .filter_map(|(name, value)| {
            (value.trim() == "null"
                || serde_json::from_str::<serde_json::Value>(value)
                    .is_ok_and(|value| value.is_object()))
            .then_some(name.clone())
        })
        .collect::<BTreeSet<_>>();
    let mut roots = BTreeSet::new();
    let mut links = Vec::new();
    for (action_name, action) in &logic.actions {
        for target in &candidates {
            let mut assignments = Vec::new();
            find_state_assignments(&action.steps, target, &mut assignments);
            for value in assignments {
                let source = value.trim();
                if candidates.contains(source) {
                    links.push((target.clone(), source.to_owned()));
                } else if source.split_once('.').is_some_and(|(root, member)| {
                    member == "boss"
                        && side_level_locals
                            .get(action_name)
                            .is_some_and(|locals| locals.contains(root))
                }) {
                    roots.insert(target.clone());
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for (target, source) in &links {
            if roots.contains(target) || roots.contains(source) {
                changed |= roots.insert(target.clone());
                changed |= roots.insert(source.clone());
            }
        }
        if !changed {
            break;
        }
    }
    roots
}

fn collect_names(
    source: &str,
    locals: &BTreeSet<String>,
    references: &mut BTreeSet<String>,
) -> Result<()> {
    let characters = source.chars().collect::<Vec<_>>();
    let mut index = 0;
    let mut quoted = false;
    let mut escaped = false;
    while index < characters.len() {
        let character = characters[index];
        if !escaped && character == '"' {
            quoted = !quoted;
        } else if !quoted && character == '#' {
            break;
        } else if !quoted && (character.is_ascii_alphabetic() || character == '_') {
            let start = index;
            index += 1;
            while index < characters.len()
                && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
            {
                index += 1;
            }
            let name = characters[start..index].iter().collect::<String>();
            if !locals.contains(&name) {
                references.insert(name);
            }
            continue;
        }
        if !escaped && character == '\\' {
            escaped = true;
        } else {
            escaped = false;
        }
        index += 1;
    }
    Ok(())
}

pub(super) fn collect_action_names(
    steps: &[ActionStep],
    locals: &mut BTreeSet<String>,
    references: &mut BTreeSet<String>,
    assignments: &mut BTreeMap<String, Vec<String>>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let statement = raw.trim();
                let declaration = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "));
                if let Some(declaration) = declaration {
                    if let Some((name, _, expression)) = assignment(declaration) {
                        collect_names(expression, locals, references)?;
                        locals.insert(name.to_owned());
                    }
                } else if let Some((name, _, expression)) = assignment(statement) {
                    collect_names(expression, locals, references)?;
                    if identifier(name) && !locals.contains(name) {
                        assignments
                            .entry(name.to_owned())
                            .or_default()
                            .push(expression.to_owned());
                    } else if let Some((root, _)) = name.split_once(['.', '[']) {
                        if identifier(root) && !locals.contains(root) {
                            references.insert(root.to_owned());
                        }
                    }
                } else {
                    collect_names(statement, locals, references)?;
                }
            }
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                collect_names(condition, locals, references)?;
                let mut branch_locals = locals.clone();
                collect_action_names(steps, &mut branch_locals, references, assignments)?;
                for branch in else_branches {
                    collect_names(&branch.condition, locals, references)?;
                    let mut branch_locals = locals.clone();
                    collect_action_names(
                        &branch.steps,
                        &mut branch_locals,
                        references,
                        assignments,
                    )?;
                }
                let mut branch_locals = locals.clone();
                collect_action_names(else_steps, &mut branch_locals, references, assignments)?;
            }
            ActionStep::ForLoop {
                item_name,
                index_name,
                collection,
                steps,
            } => {
                collect_names(collection, locals, references)?;
                let mut loop_locals = locals.clone();
                loop_locals.insert(item_name.clone());
                if let Some(index_name) = index_name {
                    loop_locals.insert(index_name.clone());
                }
                collect_action_names(steps, &mut loop_locals, references, assignments)?;
            }
            ActionStep::Match { expression, cases } => {
                collect_names(expression, locals, references)?;
                for case in cases {
                    let mut case_locals = locals.clone();
                    collect_action_names(&case.steps, &mut case_locals, references, assignments)?;
                }
            }
        }
    }
    Ok(())
}

fn infer_scalar_expression_type(source: &str) -> Option<Type> {
    if source.trim_start().starts_with(['{', '[']) {
        return None;
    }
    if let Ok(Some((_, yes, no))) = record_conditional(source) {
        let yes = infer_scalar_expression_type(yes)?;
        let no = infer_scalar_expression_type(no)?;
        return (yes == no).then_some(yes);
    }
    let tokens = tokenize(source).ok()?;
    if tokens.iter().any(|token| matches!(token, Token::String(_))) {
        return Some(Type::String);
    }
    if tokens.iter().any(|token| {
        matches!(
            token,
            Token::Symbol(symbol)
                if matches!(symbol.as_str(), "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "!")
        )
    }) {
        return Some(Type::Bool);
    }
    if matches!(tokens.as_slice(), [Token::Name(name)] if name == "true" || name == "false") {
        return Some(Type::Bool);
    }
    if tokens.iter().any(|token| {
        matches!(token, Token::Number(_))
            || matches!(token, Token::Symbol(symbol) if matches!(symbol.as_str(), "+" | "-" | "*" | "/" | "%"))
    }) {
        return Some(Type::Number);
    }
    None
}

pub(super) fn infer_implicit_scalar_state(
    logic: &LogicDefinition,
    state: &mut BTreeMap<String, Type>,
    root_types: &mut BTreeMap<String, String>,
    initial: &mut BTreeMap<String, String>,
) -> Result<()> {
    let action_names = logic.actions.keys().cloned().collect::<BTreeSet<_>>();
    let parameter_names = logic
        .actions
        .values()
        .flat_map(|action| action.params.iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut assignments = BTreeMap::<String, Vec<String>>::new();
    let mut assignments_by_action = BTreeMap::<String, BTreeSet<String>>::new();
    let mut references_by_action = BTreeMap::<String, BTreeSet<String>>::new();
    for (action_name, action) in &logic.actions {
        let mut references = BTreeSet::new();
        let mut action_assignments = BTreeMap::new();
        let mut locals = action.params.iter().cloned().collect::<BTreeSet<_>>();
        collect_action_names(
            &action.steps,
            &mut locals,
            &mut references,
            &mut action_assignments,
        )?;
        references.retain(|name| !action_names.contains(name));
        references_by_action.insert(action_name.clone(), references);
        assignments_by_action.insert(
            action_name.clone(),
            action_assignments.keys().cloned().collect(),
        );
        for (name, expressions) in action_assignments {
            assignments.entry(name).or_default().extend(expressions);
        }
    }
    let candidates = assignments
        .keys()
        .filter(|name| {
            !state.contains_key(*name)
                && !state.contains_key(&format!("@implicitcollection:{name}"))
                && !state.contains_key(&format!("@implicitrecord:{name}"))
                && !logic.state.contains_key(*name)
                && !parameter_names.contains(*name)
                && (references_by_action.iter().any(|(action, references)| {
                    references.contains(*name)
                        && !assignments_by_action
                            .get(action)
                            .is_some_and(|assigned| assigned.contains(*name))
                }) || (assignments_by_action
                    .values()
                    .filter(|assigned| assigned.contains(*name))
                    .count()
                    > 1
                    && references_by_action
                        .values()
                        .any(|references| references.contains(*name))))
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    for name in &candidates {
        if assignments[name]
            .iter()
            .any(|expression| expression.trim_start().starts_with(['{', '[']))
        {
            bail!("implicit structured state {name} shared across actions is not supported");
        }
    }
    loop {
        let mut changed = false;
        for name in &candidates {
            if state.contains_key(name) {
                continue;
            }
            let Some(expressions) = assignments.get(name) else {
                continue;
            };
            let types = expressions
                .iter()
                .filter_map(|expression| {
                    compile_expression(expression, state, false, &mut BTreeSet::new())
                        .ok()
                        .map(|(ty, _)| {
                            if ty == Type::OptionalNumber
                                && state
                                    .contains_key(&format!("@implicitnumber:{}", expression.trim()))
                            {
                                Type::Number
                            } else {
                                ty
                            }
                        })
                        .or_else(|| infer_scalar_expression_type(expression))
                })
                .filter(|ty| matches!(ty, Type::Bool | Type::Number | Type::String))
                .collect::<BTreeSet<_>>();
            if types.len() != 1 {
                continue;
            }
            let ty = *types.first().expect("one inferred implicit state type");
            let has_reader_only = references_by_action.iter().any(|(action, references)| {
                references.contains(name) && !assignments_by_action[action].contains(name)
            });
            let self_updated = assignments_by_action
                .values()
                .filter(|assigned| assigned.contains(name))
                .count()
                > 1
                && references_by_action.iter().any(|(action, references)| {
                    references.contains(name) && assignments_by_action[action].contains(name)
                });
            let copies_number = expressions.iter().any(|expression| {
                let source = expression.trim();
                identifier(source)
                    && (state.get(source) == Some(&Type::Number)
                        || state.contains_key(&format!("@implicitnumber:{source}")))
            });
            if !has_reader_only && ty != Type::Number {
                continue;
            }
            let ty = if (self_updated || copies_number) && ty == Type::Number {
                state.insert(format!("@implicitnumber:{name}"), Type::Bool);
                Type::OptionalNumber
            } else {
                ty
            };
            state.insert(format!("@implicitscalar:{name}"), Type::Bool);
            ensure!(
                state.len() < 4096,
                "native state exceeds 4096 scalar values"
            );
            state.insert(name.clone(), ty);
            root_types.insert(name.clone(), ty.rust_type().to_owned());
            initial.insert(
                name.clone(),
                match ty {
                    Type::Bool => "false",
                    Type::Number => "0.0_f64",
                    Type::String => "String::new()",
                    Type::OptionalNumber => "None",
                    _ => unreachable!("only scalar state types are inferred"),
                }
                .to_owned(),
            );
            changed = true;
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

pub(super) fn find_side_level_locals(steps: &[ActionStep], result: &mut BTreeSet<String>) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                let statement = statement.trim();
                let statement = statement
                    .strip_prefix("local ")
                    .or_else(|| statement.strip_prefix("let "))
                    .unwrap_or(statement);
                if let Some((target, "=", expression)) = assignment(statement) {
                    if state_identifier(target)
                        && expression.trim_start().starts_with("side_level(")
                    {
                        result.insert(target.to_owned());
                    }
                }
            }
            ActionStep::Conditional {
                steps,
                else_branches,
                else_steps,
                ..
            } => {
                find_side_level_locals(steps, result);
                for branch in else_branches {
                    find_side_level_locals(&branch.steps, result);
                }
                find_side_level_locals(else_steps, result);
            }
            ActionStep::ForLoop { steps, .. } => find_side_level_locals(steps, result),
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_side_level_locals(&case.steps, result);
                }
            }
        }
    }
}

pub(super) fn find_side_level_collection_assignments(
    steps: &[ActionStep],
    locals: &BTreeSet<String>,
    target: &str,
    result: &mut Vec<String>,
) {
    for step in steps {
        match step {
            ActionStep::Statement(statement) => {
                if let Some((assigned, "=", expression)) = assignment(statement.trim()) {
                    if assigned == target {
                        if let Some((root, member)) = expression.trim().split_once('.') {
                            if locals.contains(root)
                                && matches!(
                                    member,
                                    "scenery"
                                        | "entities"
                                        | "barriers"
                                        | "hazards"
                                        | "ladders"
                                        | "boss_doors"
                                        | "checkpoints"
                                        | "pickups"
                                )
                            {
                                result.push(member.to_owned());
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
                find_side_level_collection_assignments(steps, locals, target, result);
                for branch in else_branches {
                    find_side_level_collection_assignments(&branch.steps, locals, target, result);
                }
                find_side_level_collection_assignments(else_steps, locals, target, result);
            }
            ActionStep::ForLoop { steps, .. } => {
                find_side_level_collection_assignments(steps, locals, target, result)
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    find_side_level_collection_assignments(&case.steps, locals, target, result);
                }
            }
        }
    }
}

pub(super) fn side_level_collection_schema(property: &str) -> Option<BTreeMap<String, Type>> {
    let fields: &[(&str, Type)] = match property {
        "barriers" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("y_start", Type::Number),
            ("y_span", Type::Number),
            ("kind", Type::String),
            ("voxel", Type::Number),
            ("open", Type::Bool),
            ("model", Type::String),
            ("tag", Type::String),
        ],
        "hazards" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("kind", Type::String),
            ("frozen", Type::Bool),
            ("model", Type::String),
        ],
        "ladders" => &[
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
        ],
        "boss_doors" => &[
            ("x", Type::Number),
            ("z", Type::Number),
            ("y_start", Type::Number),
            ("y_span", Type::Number),
            ("voxel", Type::Number),
        ],
        "entities" => &[
            ("x", Type::Number),
            ("y", Type::Number),
            ("z", Type::Number),
            ("home_x", Type::Number),
            ("home_z", Type::Number),
            ("kind", Type::String),
            ("model", Type::String),
            ("hp", Type::Number),
            ("max_hp", Type::Number),
            ("dir", Type::Number),
            ("cd", Type::Number),
            ("alive", Type::Bool),
            ("visible", Type::Bool),
        ],
        _ => return None,
    };
    Some(
        fields
            .iter()
            .map(|(name, ty)| ((*name).to_owned(), *ty))
            .collect(),
    )
}

pub(super) fn infer_local_variable_array_fields(
    path: &str,
    steps: &[ActionStep],
    locals: &mut BTreeMap<String, String>,
    state: &BTreeMap<String, Type>,
    result: &mut BTreeMap<String, serde_json::Value>,
) -> Result<()> {
    for step in steps {
        match step {
            ActionStep::Statement(raw) => {
                let raw = raw.trim();
                if let Some(declaration) = raw
                    .strip_prefix("local ")
                    .or_else(|| raw.strip_prefix("let "))
                {
                    if let Some((name, "=", expression)) = assignment(declaration) {
                        locals.insert(name.to_owned(), expression.to_owned());
                    }
                    continue;
                }
                let Some((target, "=", expression)) = assignment(raw) else {
                    continue;
                };
                let mut values = vec![expression.to_owned()];
                let suffix = if target == path {
                    ""
                } else if let Some(suffix) =
                    path.strip_prefix(target).and_then(|s| s.strip_prefix('.'))
                {
                    suffix
                } else {
                    continue;
                };
                for member in suffix.split('.').filter(|member| !member.is_empty()) {
                    let mut next = Vec::new();
                    for value in values {
                        let mut records = Vec::new();
                        record_literals(&value, &mut records, 0)?;
                        for mut record in records {
                            if let Some(value) = record.remove(member) {
                                next.push(value);
                            }
                        }
                    }
                    values = next;
                }
                for value in values {
                    let mut records = Vec::new();
                    record_literals(&value, &mut records, 0)?;
                    for record in records {
                        for (member, value) in record {
                            if let Some(initializer) = locals.get(value.trim()) {
                                if record_conditional(initializer)?.is_some() {
                                    if let Ok(schema) =
                                        infer_structured_expression(initializer, state, 0)
                                    {
                                        if is_variable_array_schema(&schema) {
                                            if let Some(previous) =
                                                result.insert(member.clone(), schema.clone())
                                            {
                                                ensure!(previous == schema, "inconsistent variable array schema for {path}.{member}");
                                            }
                                        }
                                    }
                                }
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
                infer_local_variable_array_fields(path, steps, &mut locals.clone(), state, result)?;
                for branch in else_branches {
                    infer_local_variable_array_fields(
                        path,
                        &branch.steps,
                        &mut locals.clone(),
                        state,
                        result,
                    )?;
                }
                infer_local_variable_array_fields(
                    path,
                    else_steps,
                    &mut locals.clone(),
                    state,
                    result,
                )?;
            }
            ActionStep::ForLoop { steps, .. } => {
                infer_local_variable_array_fields(path, steps, &mut locals.clone(), state, result)?;
            }
            ActionStep::Match { cases, .. } => {
                for case in cases {
                    infer_local_variable_array_fields(
                        path,
                        &case.steps,
                        &mut locals.clone(),
                        state,
                        result,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn nullable_record_schema(
    path: &str,
    actions: &HashMap<String, ActionDefinition>,
    state: &mut BTreeMap<String, Type>,
) -> Result<serde_json::Value> {
    let mut candidates = Vec::new();
    let mut current = path;
    loop {
        let mut assignments = Vec::new();
        let mut names = actions.keys().collect::<Vec<_>>();
        names.sort();
        for name in names {
            find_state_assignments(&actions[name].steps, current, &mut assignments);
        }
        let suffix = path
            .strip_prefix(current)
            .unwrap_or_default()
            .trim_start_matches('.');
        for expression in assignments {
            let mut values = vec![expression];
            if !suffix.is_empty() {
                for member in suffix.split('.') {
                    let mut next = Vec::new();
                    for value in values {
                        let mut records = Vec::new();
                        record_literals(&value, &mut records, 0)?;
                        for mut record in records {
                            if let Some(value) = record.remove(member) {
                                next.push(value);
                            }
                        }
                    }
                    values = next;
                }
            }
            for value in values {
                record_literals(&value, &mut candidates, 0)?;
            }
        }
        if let Some((parent, _)) = current.rsplit_once('.') {
            current = parent;
        } else {
            break;
        }
    }
    if state.contains_key(&format!("@omittedrecord:{path}")) {
        let (schema, optional) = merge_added_record_schemas(path, &candidates, state)
            .with_context(|| format!("cannot infer optional record {path}"))?;
        for member in optional {
            state.insert(format!("@omittedscalar:{path}.{member}"), Type::Bool);
            state.insert(format!("@addedrecordscalar:{path}.{member}"), Type::Bool);
        }
        return Ok(schema);
    }
    let mut first_error = None;
    for fields in &candidates {
        let schema = fields
            .iter()
            .map(|(member, expression)| {
                Ok((
                    member.clone(),
                    infer_structured_expression(expression, state, 0)
                        .with_context(|| format!("field {path}.{member}"))?,
                ))
            })
            .collect::<Result<serde_json::Map<_, _>>>();
        match schema {
            Ok(mut schema) => {
                ensure!(
                    !schema.is_empty(),
                    "nullable record {path} must not be empty"
                );
                let mut variable_fields = BTreeMap::new();
                for action in actions.values() {
                    infer_local_variable_array_fields(
                        path,
                        &action.steps,
                        &mut BTreeMap::new(),
                        state,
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
                    candidates.iter().map(|candidate| (candidate, &*state)),
                );
                return Ok(serde_json::Value::Object(schema));
            }
            Err(error) if first_error.is_none() => first_error = Some(error),
            Err(_) => {}
        }
    }
    if let Some(error) = first_error {
        return Err(error.context(format!("cannot infer nullable record {path}")));
    }
    bail!("cannot infer nullable record {path}: assign a fixed-shape record with inferable fields")
}

fn is_variable_array_schema(value: &serde_json::Value) -> bool {
    value.get("@guppie_variable_strings") == Some(&serde_json::Value::Bool(true))
        || value.get("@guppie_variable_records").is_some()
}

pub(super) fn compatible_variable_array(
    value: &serde_json::Value,
    variable: &serde_json::Value,
) -> bool {
    value.as_array().is_some_and(|items| {
        if variable.get("@guppie_variable_strings").is_some() {
            items.iter().all(serde_json::Value::is_string)
        } else if let Some(record) = variable.get("@guppie_variable_records") {
            items.iter().all(|item| item == record)
        } else {
            false
        }
    })
}

fn variable_array_schema(
    left: &serde_json::Value,
    right: &serde_json::Value,
) -> Option<serde_json::Value> {
    let marker = |value: &serde_json::Value| {
        if is_variable_array_schema(value) {
            return Some(value.clone());
        }
        let items = value.as_array()?;
        if items.is_empty() {
            return None;
        }
        if items.iter().all(serde_json::Value::is_string) {
            return Some(serde_json::json!({"@guppie_variable_strings": true}));
        }
        let first = items.first()?.as_object()?;
        if first.is_empty()
            || !first
                .values()
                .all(|value| value.is_boolean() || value.is_number() || value.is_string())
        {
            return None;
        }
        let item = serde_json::Value::Object(first.clone());
        items
            .iter()
            .all(|value| value == &item)
            .then(|| serde_json::json!({"@guppie_variable_records": item}))
    };
    let inferred = marker(left).or_else(|| marker(right))?;
    let matches = |value: &serde_json::Value| {
        value == &inferred || compatible_variable_array(value, &inferred)
    };
    (matches(left) && matches(right)).then_some(inferred)
}

pub(super) fn promote_nullable_array_fields<'a>(
    schema: &mut serde_json::Map<String, serde_json::Value>,
    candidates: impl Iterator<Item = (&'a BTreeMap<String, String>, &'a BTreeMap<String, Type>)> + Clone,
) {
    for (member, initial) in schema {
        if !initial.is_array() && !is_variable_array_schema(initial) {
            continue;
        }
        let mut merged = initial.clone();
        let mut changed = false;
        for (candidate, scope) in candidates.clone() {
            let Some(expression) = candidate.get(member) else {
                continue;
            };
            let Ok(next) = infer_structured_expression(expression, scope, 0) else {
                continue;
            };
            if merged == next {
                continue;
            }
            if let Some(variable) = variable_array_schema(&merged, &next) {
                merged = variable;
                changed = true;
            } else {
                changed = false;
                break;
            }
        }
        if changed {
            *initial = merged;
        }
    }
}

fn merge_added_record_schemas(
    path: &str,
    records: &[BTreeMap<String, String>],
    state: &BTreeMap<String, Type>,
) -> Result<(serde_json::Value, BTreeSet<String>)> {
    ensure!(
        !records.is_empty(),
        "optional record requires a literal assignment"
    );
    let nested_record = state.contains_key(&format!("@nestedoptionalrecord:{path}"));
    fn supported_nested_value(value: &serde_json::Value) -> bool {
        if value.get("@guppie_voxel_world") == Some(&serde_json::Value::Bool(true)) {
            return true;
        }
        match value {
            serde_json::Value::Bool(_)
            | serde_json::Value::Number(_)
            | serde_json::Value::String(_) => true,
            serde_json::Value::Array(items) => items.iter().all(supported_nested_value),
            serde_json::Value::Object(fields) => {
                !fields.is_empty()
                    && fields
                        .iter()
                        .all(|(name, value)| identifier(name) && supported_nested_value(value))
            }
            serde_json::Value::Null => false,
        }
    }
    let mut schema = serde_json::Map::new();
    let mut counts = BTreeMap::<String, usize>::new();
    for fields in records {
        ensure!(!fields.is_empty(), "optional records must not be empty");
        for (member, expression) in fields {
            let shared = state.contains_key(&format!(
                "@recordgeneric:{path}.{member}:{}",
                expression.trim()
            )) || state.contains_key(&format!("@recordarray:{path}.{member}"));
            let inferred = if shared {
                serde_json::Value::Array(Vec::new())
            } else {
                infer_structured_expression(expression, state, 0)?
            };
            ensure!(
                if nested_record {
                    supported_nested_value(&inferred)
                } else {
                    inferred.is_boolean()
                        || inferred.is_number()
                        || inferred.is_string()
                        || inferred.is_array()
                        || is_variable_array_schema(&inferred)
                },
                "optional records require scalar or restricted array fields"
            );
            if let Some(previous) = schema.get_mut(member) {
                if *previous != inferred {
                    *previous = variable_array_schema(previous, &inferred)
                        .context("incompatible optional record field shapes")?;
                }
            } else {
                schema.insert(member.clone(), inferred);
            }
            *counts.entry(member.clone()).or_default() += 1;
        }
    }
    let mut optional = BTreeSet::new();
    for (member, value) in &schema {
        if counts[member] != records.len() {
            ensure!(
                value.is_boolean() || value.is_number() || value.is_string(),
                "optional record array fields must be present in every replacement"
            );
            optional.insert(member.clone());
        }
        if value.is_array() && !nested_record {
            ensure!(
                value
                    .as_array()
                    .is_some_and(|items| items.iter().all(serde_json::Value::is_string)),
                "optional record arrays require string elements"
            );
        }
        ensure!(
            value.get("@guppie_variable_records").is_none(),
            "optional record arrays require string elements"
        );
    }
    Ok((serde_json::Value::Object(schema), optional))
}

pub(super) fn infer_structured_expression(
    source: &str,
    state: &BTreeMap<String, Type>,
    depth: usize,
) -> Result<serde_json::Value> {
    ensure!(depth <= 16, "native structured state nesting exceeds 16");
    let source = source.trim();
    if let Some((_, yes, no)) = record_conditional(source)? {
        if [yes, no]
            .iter()
            .any(|branch| branch.starts_with(['[', '{']))
        {
            let yes = infer_structured_expression(yes, state, depth + 1)?;
            let no = infer_structured_expression(no, state, depth + 1)?;
            if yes != no {
                if let Some(schema) = variable_array_schema(&yes, &no) {
                    return Ok(schema);
                }
            }
            ensure!(
                yes == no,
                "conditional structured values require matching fixed shapes"
            );
            return Ok(yes);
        }
    }
    if source.starts_with('{') && source.ends_with('}') {
        let mut object = serde_json::Map::new();
        for (key, value) in object_fields(source)? {
            object.insert(key, infer_structured_expression(&value, state, depth + 1)?);
        }
        ensure!(!object.is_empty(), "native state objects must not be empty");
        return Ok(serde_json::Value::Object(object));
    }
    let array_literal = if source.starts_with('[') && source.ends_with(']') {
        let (mut depth, mut quoted, mut escaped, mut close) = (0_i32, false, false, None);
        for (index, ch) in source.char_indices() {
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
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        close == Some(source.len() - 1)
    } else {
        false
    };
    if array_literal {
        let inner = &source[1..source.len() - 1];
        let items = expression_list(inner)?;
        ensure!(
            items.len() <= 1024,
            "native state arrays support at most 1024 elements"
        );
        return Ok(serde_json::Value::Array(
            items
                .iter()
                .map(|item| {
                    infer_structured_expression(item, state, depth + 1)
                        .with_context(|| format!("array item {item}"))
                })
                .collect::<Result<_>>()?,
        ));
    }
    let (ty, _) = compile_expression(source, state, false, &mut BTreeSet::new())?;
    match ty {
        Type::Bool => Ok(serde_json::json!(false)),
        Type::Number => Ok(serde_json::json!(0)),
        Type::String => Ok(serde_json::json!("")),
        Type::OptionalVoxelWorld => Ok(serde_json::json!({"@guppie_voxel_world": true})),
        _ => bail!("record fields require inferable non-null scalar or structured values"),
    }
}

pub(super) fn expand_scene_record_schema(
    path: &str,
    initial: serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
    state: &mut BTreeMap<String, Type>,
) -> Result<serde_json::Value> {
    let mut fields = initial
        .as_object()
        .cloned()
        .context("scene record initial value must be an object")?;
    let initial_fields = fields.keys().cloned().collect::<BTreeSet<_>>();
    for action in actions.values() {
        let mut assignments = Vec::new();
        find_state_assignments(&action.steps, path, &mut assignments);
        for expression in assignments {
            let mut records = Vec::new();
            record_literals(&expression, &mut records, 0)?;
            for record in records {
                for (member, value) in record {
                    if !fields.contains_key(&member) {
                        let inferred = infer_structured_expression(&value, state, 0)
                            .with_context(|| format!("cannot infer scene field {path}.{member}"))?;
                        fields.insert(member, inferred);
                    }
                }
            }
        }
    }
    let mut assignments = Vec::new();
    for action in actions.values() {
        find_record_field_assignments(
            &action.steps,
            &BTreeSet::from([path.to_owned()]),
            &mut assignments,
        );
    }
    for (member, _) in assignments {
        if initial_fields.contains(&member) {
            continue;
        }
        let value = match member.as_str() {
            "x" | "y" | "z" | "angle" | "pitch" | "scale" | "dissolve" => serde_json::json!(0),
            "visible" => serde_json::json!(false),
            "model" => serde_json::json!(""),
            _ => continue,
        };
        if let Some(existing) = fields.get(&member) {
            ensure!(
                (existing.is_number() && value.is_number())
                    || (existing.is_boolean() && value.is_boolean())
                    || (existing.is_string() && value.is_string()),
                "incompatible renderer field {path}.{member}"
            );
        } else {
            fields.insert(member.clone(), value);
        }
        state.insert(format!("@omittedscalar:{path}.{member}"), Type::Bool);
        state.insert(format!("@addedscalar:{path}.{member}"), Type::Bool);
        state.insert(format!("@modeladdedscalar:{path}.{member}"), Type::Bool);
    }
    Ok(serde_json::Value::Object(fields))
}

pub(super) fn mark_omitted_scalar_fields(
    path: &str,
    initial: &serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
    state: &mut BTreeMap<String, Type>,
) -> Result<()> {
    let Some(fields) = initial.as_object() else {
        return Ok(());
    };
    let mut records = Vec::new();
    for action in actions.values() {
        let mut assignments = Vec::new();
        find_state_assignments(&action.steps, path, &mut assignments);
        for expression in assignments {
            record_literals(&expression, &mut records, 0)?;
        }
    }
    for (member, value) in fields {
        if (value.is_boolean() || value.is_number() || value.is_string())
            && records.iter().any(|record| !record.contains_key(member))
        {
            state.insert(format!("@omittedscalar:{path}.{member}"), Type::Bool);
        }
    }
    Ok(())
}

pub(super) fn infer_added_record_fields(
    path: &str,
    initial: &mut serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
    state: &mut BTreeMap<String, Type>,
    model_links: &BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    record_array_origins: &mut BTreeMap<String, BTreeSet<(String, String, String)>>,
) -> Result<()> {
    let Some(fields) = initial.as_object_mut() else {
        return Ok(());
    };
    fn direct_record_members(steps: &[ActionStep], path: &str, members: &mut BTreeSet<String>) {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    if let Some((target, "=", value)) = assignment(raw.trim()) {
                        if let Some(member) = target.strip_prefix(&format!("{path}.")) {
                            if identifier(member) && value.trim_start().starts_with('{') {
                                members.insert(member.to_owned());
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
                    direct_record_members(steps, path, members);
                    for branch in else_branches {
                        direct_record_members(&branch.steps, path, members);
                    }
                    direct_record_members(else_steps, path, members);
                }
                ActionStep::ForLoop { steps, .. } => direct_record_members(steps, path, members),
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        direct_record_members(&case.steps, path, members);
                    }
                }
            }
        }
    }

    let mut inference_state = state.clone();
    for (member, value) in fields.iter() {
        let ty = if value.is_boolean() {
            Some(Type::Bool)
        } else if value.is_number() {
            Some(Type::Number)
        } else if value.is_string() {
            Some(Type::String)
        } else {
            None
        };
        if let Some(ty) = ty {
            inference_state.insert(format!("{path}.{member}"), ty);
        }
    }
    let mut candidates: BTreeMap<String, Vec<(String, BTreeMap<String, Type>, String)>> =
        BTreeMap::new();
    for (action_name, action) in actions {
        let mut action_state = inference_state.clone();
        if let Some(links) = model_links.get(action_name) {
            for (local, targets) in links {
                let mut aliases = BTreeSet::from([local.clone()]);
                find_local_array_aliases(&action.steps, &mut aliases);
                for alias in aliases {
                    for target in targets {
                        action_state.insert(format!("@inferarray:{alias}:{target}"), Type::Bool);
                    }
                }
            }
        }
        let mut records = Vec::new();
        find_scoped_constructions(
            &action.steps,
            path,
            &action_state,
            &BTreeMap::new(),
            &mut records,
            true,
        )?;
        for (record, scope) in records {
            for (member, value) in record {
                if !fields.contains_key(&member) {
                    candidates.entry(member).or_default().push((
                        value,
                        scope.clone(),
                        action_name.clone(),
                    ));
                }
            }
        }
        let mut members = BTreeSet::new();
        direct_record_members(&action.steps, path, &mut members);
        for member in members
            .iter()
            .filter(|member| !fields.contains_key(*member))
        {
            let target = format!("{path}.{member}");
            let mut records = Vec::new();
            find_scoped_constructions(
                &action.steps,
                &target,
                &action_state,
                &BTreeMap::new(),
                &mut records,
                true,
            )?;
            for (record, scope) in records {
                let value = format!(
                    "{{{}}}",
                    record
                        .iter()
                        .map(|(key, value)| format!("{key:?}:{value}"))
                        .collect::<Vec<_>>()
                        .join(",")
                );
                candidates.entry(member.clone()).or_default().push((
                    value,
                    scope,
                    action_name.clone(),
                ));
            }
        }
    }
    for (member, values) in candidates {
        let source = values
            .first()
            .map(|(value, _, _)| value.trim())
            .unwrap_or_default();
        if values.iter().all(|(value, _, _)| {
            value
                .trim()
                .strip_prefix('[')
                .and_then(|inner| inner.strip_suffix(']'))
                .is_some_and(|inner| inner.trim().is_empty())
        }) {
            fields.insert(member.clone(), serde_json::json!([]));
            state.insert(format!("@omittedemptyarray:{path}.{member}"), Type::Bool);
            continue;
        }
        if identifier(source)
            && state.contains_key(&format!("@implicitrecord:{source}"))
            && values.iter().all(|(value, _, _)| value.trim() == source)
        {
            fields.insert(
                member.clone(),
                serde_json::json!({"@guppie_record_reference": source}),
            );
            state.insert(format!("@omittedrecord:{path}.{member}"), Type::Bool);
            state.insert(
                format!("@capturerecord:{path}.{member}:{source}"),
                Type::Bool,
            );
            state.insert(format!("@sharedimplicitrecord:{source}"), Type::Bool);
            continue;
        }
        let mut scalar = None;
        let compatible_scalar = values.iter().all(|(value, scope, _)| {
            let Ok((ty, _)) = compile_expression(value, scope, false, &mut BTreeSet::new()) else {
                return false;
            };
            if !matches!(ty, Type::Bool | Type::Number | Type::String)
                || scalar.is_some_and(|previous| previous != ty)
            {
                return false;
            }
            scalar = Some(ty);
            true
        });
        if compatible_scalar {
            let value = match scalar {
                Some(Type::Bool) => serde_json::json!(false),
                Some(Type::Number) => serde_json::json!(0),
                Some(Type::String) => serde_json::json!(""),
                _ => continue,
            };
            fields.insert(member.clone(), value);
            state.insert(format!("@omittedscalar:{path}.{member}"), Type::Bool);
            state.insert(format!("@addedscalar:{path}.{member}"), Type::Bool);
            continue;
        }
        let records = values
            .iter()
            .map(|(value, _, _)| object_fields(value))
            .collect::<Result<Vec<_>>>();
        if let Ok(records) = &records {
            let record_path = format!("{path}.{member}");
            let mut candidate_state = state.clone();
            for (key, ty) in &inference_state {
                if key.starts_with(&format!("{path}.")) {
                    candidate_state.entry(key.clone()).or_insert(*ty);
                }
            }
            let mut origins = BTreeMap::<String, BTreeSet<(String, String, String)>>::new();
            for (record, (_, scope, action_name)) in records.iter().zip(&values) {
                for (field, expression) in record {
                    let source = expression.trim();
                    let prefix = format!("@inferarray:{source}:");
                    for target in scope.keys().filter_map(|key| key.strip_prefix(&prefix)) {
                        origins
                            .entry(format!("{record_path}.{field}"))
                            .or_default()
                            .insert((action_name.clone(), source.to_owned(), target.to_owned()));
                    }
                }
            }
            for array in origins.keys() {
                candidate_state.insert(format!("@recordarray:{array}"), Type::Bool);
            }
            for record in records {
                for (field, expression) in record {
                    let source = expression.trim();
                    if candidate_state.contains_key(&format!("@implicitcollection:{source}"))
                        && !candidate_state.contains_key(&format!("@localmodel:{source}"))
                    {
                        let prefix = format!("@recordgeneric:{record_path}.{field}:");
                        ensure!(
                            !candidate_state.keys().any(|key| key.starts_with(&prefix)
                                && key != &format!("{prefix}{source}")),
                            "record array {record_path}.{field} requires one implicit array source"
                        );
                        candidate_state.insert(format!("{prefix}{source}"), Type::Bool);
                        candidate_state
                            .insert(format!("@implicitsharedarray:{source}"), Type::Bool);
                    }
                }
            }
            candidate_state.insert(format!("@nestedoptionalrecord:{record_path}"), Type::Bool);
            if merge_added_record_schemas(&record_path, records, &candidate_state).is_ok() {
                candidate_state.retain(|key, _| {
                    !key.starts_with(&format!("{path}.")) || state.contains_key(key)
                });
                *state = candidate_state;
                record_array_origins.extend(origins);
                fields.insert(member.clone(), serde_json::Value::Null);
                state.insert(format!("@omittedrecord:{record_path}"), Type::Bool);
            }
        }
    }
    Ok(())
}

pub(super) fn infer_initial_empty_record_arrays(
    path: &str,
    initial: &mut serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
    state: &mut BTreeMap<String, Type>,
) -> Result<()> {
    let Some(fields) = initial.as_object_mut() else {
        return Ok(());
    };
    for (member, initial_value) in fields.iter_mut() {
        if !initial_value.as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let array_path = format!("{path}.{member}");
        if state.contains_key(&format!("@omittedemptyarray:{array_path}")) {
            continue;
        }
        let mut expressions = Vec::new();
        for action in actions.values() {
            find_state_assignments(&action.steps, &array_path, &mut expressions);
            let mut replacements = Vec::new();
            find_state_assignments(&action.steps, path, &mut replacements);
            for replacement in replacements {
                let mut records = Vec::new();
                record_literals(&replacement, &mut records, 0)?;
                expressions.extend(
                    records
                        .into_iter()
                        .filter_map(|mut record| record.remove(member)),
                );
            }
        }
        let mut variants = Vec::new();
        let mut maybe_absent = BTreeSet::new();
        for expression in expressions {
            let Some(items) = expression
                .trim()
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
            else {
                continue;
            };
            let items = expression_list(items)?;
            if items.is_empty() {
                continue;
            }
            let mut inferred = Vec::new();
            for item in items {
                let Ok(record) = object_fields(item) else {
                    inferred.clear();
                    break;
                };
                let mut schema = serde_json::Map::new();
                let mut absent_fields = BTreeSet::new();
                for (field, expression) in record {
                    let Ok((ty, _)) =
                        compile_expression(&expression, state, false, &mut BTreeSet::new())
                    else {
                        schema.clear();
                        break;
                    };
                    let value = match ty {
                        Type::Bool => serde_json::json!(false),
                        Type::Number => serde_json::json!(0),
                        Type::String => serde_json::json!(""),
                        Type::OptionalNumber
                            if state.contains_key(&format!(
                                "@implicitnumber:{}",
                                expression.trim()
                            )) =>
                        {
                            absent_fields.insert(field.clone());
                            serde_json::json!(0)
                        }
                        _ => {
                            schema.clear();
                            break;
                        }
                    };
                    schema.insert(field, value);
                }
                if schema.is_empty() {
                    inferred.clear();
                    break;
                }
                inferred.push((schema, absent_fields));
            }
            for (schema, absent_fields) in inferred {
                variants.push(schema);
                maybe_absent.extend(absent_fields);
            }
        }
        if variants.is_empty() {
            if state
                .keys()
                .any(|key| key.starts_with(&format!("@nestedrecordsource:{array_path}:")))
            {
                *initial_value = serde_json::json!({"@guppie_shared_empty_records": true});
            }
            continue;
        }
        let mut schema = serde_json::Map::new();
        let mut counts = BTreeMap::<String, usize>::new();
        let mut compatible = true;
        for variant in &variants {
            for (field, value) in variant {
                if schema.get(field).is_some_and(|previous| previous != value) {
                    compatible = false;
                }
                schema.insert(field.clone(), value.clone());
                *counts.entry(field.clone()).or_default() += 1;
            }
        }
        if !compatible {
            continue;
        }
        for (field, count) in counts {
            if count != variants.len() || maybe_absent.contains(&field) {
                state.insert(
                    format!("@omittedscalar:{array_path}[0].{field}"),
                    Type::Bool,
                );
                state.insert(
                    format!("@addedrecordscalar:{array_path}[0].{field}"),
                    Type::Bool,
                );
            }
            if maybe_absent.contains(&field) {
                state.insert(
                    format!("@nestedimplicitnumber:{array_path}[0].{field}"),
                    Type::Bool,
                );
            }
        }
        *initial_value = serde_json::json!({"@guppie_variable_records": schema});
    }
    Ok(())
}

pub(super) fn has_model_record_literal(
    path: &str,
    initial: &serde_json::Value,
    actions: &HashMap<String, ActionDefinition>,
) -> Result<bool> {
    if initial
        .as_object()
        .is_some_and(|fields| fields.contains_key("model"))
    {
        return Ok(true);
    }
    for action in actions.values() {
        let mut assignments = Vec::new();
        find_state_assignments(&action.steps, path, &mut assignments);
        for expression in assignments {
            let mut records = Vec::new();
            record_literals(&expression, &mut records, 0)?;
            if records.iter().any(|fields| fields.contains_key("model")) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// Only empty maps need this pass. Use literal writes as type witnesses,
// leaving non-literal expressions to the usual typed assignment checks.
fn empty_map_type(actions: &HashMap<String, ActionDefinition>, path: &str) -> Result<Type> {
    fn scan(steps: &[ActionStep], path: &str, found: &mut Option<Type>) -> Result<()> {
        for step in steps {
            match step {
                ActionStep::Statement(raw) => {
                    let Some((target, "=", expr)) = assignment(raw.trim()) else {
                        continue;
                    };
                    if !target
                        .strip_prefix(path)
                        .is_some_and(|s| s.starts_with('[') && s.ends_with(']'))
                    {
                        continue;
                    }
                    let ty = match serde_json::from_str(expr) {
                        Ok(serde_json::Value::Bool(_)) => Type::Bool,
                        Ok(serde_json::Value::String(_)) => Type::String,
                        Ok(serde_json::Value::Number(_)) => Type::Number,
                        _ => continue,
                    };
                    ensure!(
                        found.is_none_or(|prev| prev == ty),
                        "conflicting map values for {path}"
                    );
                    *found = Some(ty);
                }
                ActionStep::Conditional {
                    steps,
                    else_branches,
                    else_steps,
                    ..
                } => {
                    scan(steps, path, found)?;
                    for branch in else_branches {
                        scan(&branch.steps, path, found)?;
                    }
                    scan(else_steps, path, found)?;
                }
                ActionStep::ForLoop { steps, .. } => scan(steps, path, found)?,
                ActionStep::Match { cases, .. } => {
                    for case in cases {
                        scan(&case.steps, path, found)?;
                    }
                }
            }
        }
        Ok(())
    }
    let mut found = None;
    for action in actions.values() {
        if !action.params.iter().any(|param| param == path) {
            scan(&action.steps, path, &mut found)?;
        }
    }
    found.context("native state objects must not be empty without a typed indexed write")
}

fn indexed_object_used(actions: &HashMap<String, ActionDefinition>, path: &str) -> bool {
    if path.contains('[') {
        return false;
    }
    let parts = path.split('.').collect::<Vec<_>>();
    fn contains(source: &str, parts: &[&str]) -> bool {
        let bytes = source.as_bytes();
        let mut i = 0;
        let mut quoted = false;
        let mut escaped = false;
        while i < bytes.len() {
            let ch = bytes[i];
            if quoted {
                if escaped {
                    escaped = false;
                } else if ch == b'\\' {
                    escaped = true;
                } else if ch == b'"' {
                    quoted = false;
                }
                i += 1;
                continue;
            }
            if ch == b'"' {
                quoted = true;
                i += 1;
                continue;
            }
            if ch.is_ascii_alphabetic() || ch == b'_' {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                if &source[start..i] != parts[0]
                    || source[..start].chars().rev().find(|c| !c.is_whitespace()) == Some('.')
                {
                    continue;
                }
                let mut cursor = i;
                let mut matches = true;
                for part in &parts[1..] {
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if bytes.get(cursor) != Some(&b'.') {
                        matches = false;
                        break;
                    }
                    cursor += 1;
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    let start = cursor;
                    while cursor < bytes.len()
                        && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
                    {
                        cursor += 1;
                    }
                    if &source[start..cursor] != *part {
                        matches = false;
                        break;
                    }
                }
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if matches && bytes.get(cursor) == Some(&b'[') {
                    return true;
                }
                continue;
            }
            i += 1;
        }
        false
    }
    fn scan(steps: &[ActionStep], parts: &[&str]) -> bool {
        steps.iter().any(|step| match step {
            ActionStep::Statement(source) => contains(source, parts),
            ActionStep::Conditional {
                condition,
                steps,
                else_branches,
                else_steps,
            } => {
                contains(condition, parts)
                    || scan(steps, parts)
                    || else_branches.iter().any(|branch| {
                        contains(&branch.condition, parts) || scan(&branch.steps, parts)
                    })
                    || scan(else_steps, parts)
            }
            ActionStep::ForLoop {
                collection, steps, ..
            } => contains(collection, parts) || scan(steps, parts),
            ActionStep::Match { expression, cases } => {
                contains(expression, parts)
                    || cases
                        .iter()
                        .any(|case| contains(&case.pattern, parts) || scan(&case.steps, parts))
            }
        })
    }
    actions.values().any(|action| scan(&action.steps, &parts))
}

pub(super) fn compile_structured(
    value: &serde_json::Value,
    path: &str,
    depth: usize,
    state: &mut BTreeMap<String, Type>,
    definitions: &mut String,
    next_type: &mut usize,
    actions: &HashMap<String, ActionDefinition>,
) -> Result<(String, String)> {
    ensure!(depth <= 16, "native structured state nesting exceeds 16");
    let scalar = match value {
        serde_json::Value::Bool(v) => Some((Type::Bool, "bool", v.to_string())),
        serde_json::Value::Number(v) => {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite())
                .context("state number must be finite")?;
            Some((Type::Number, "f64", format!("{n:?}_f64")))
        }
        serde_json::Value::String(v) => {
            Some((Type::String, "String", format!("String::from({v:?})")))
        }
        serde_json::Value::Null => {
            let schema = nullable_record_schema(path, actions, state)?;
            let (name, _) =
                compile_structured(&schema, path, depth, state, definitions, next_type, actions)?;
            state.insert(path.to_owned(), Type::OptionalRecord);
            state.insert(format!("@record:{path}:{name}"), Type::Bool);
            return Ok((format!("Option<{name}>"), "None".to_owned()));
        }
        _ => None,
    };
    if let Some((ty, rust_type, initial)) = scalar {
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        let optional = state.contains_key(&format!("@omittedscalar:{path}"));
        let ty = if optional {
            ty.optional().expect("scalar type")
        } else {
            ty
        };
        ensure!(
            state.insert(path.to_owned(), ty).is_none(),
            "duplicate state path {path}"
        );
        return Ok(if optional {
            (
                ty.rust_type().to_owned(),
                if state.contains_key(&format!("@addedscalar:{path}")) {
                    "None".to_owned()
                } else {
                    format!("Some({initial})")
                },
            )
        } else {
            (rust_type.to_owned(), initial)
        });
    }
    if let Some(source) = value
        .get("@guppie_record_reference")
        .and_then(serde_json::Value::as_str)
    {
        ensure!(
            state.contains_key(&format!("@capturerecord:{path}:{source}")),
            "invalid captured record schema {path}"
        );
        state.insert(path.to_owned(), Type::OptionalRecord);
        return Ok((
            format!("Option<std::rc::Rc<std::cell::RefCell<GuppieSharedImplicit_{source}>>>"),
            "None".to_owned(),
        ));
    }
    if value.get("@guppie_voxel_world") == Some(&serde_json::Value::Bool(true)) {
        state.insert(path.to_owned(), Type::OptionalVoxelWorld);
        return Ok((
            Type::OptionalVoxelWorld.rust_type().to_owned(),
            "None".to_owned(),
        ));
    }
    if value == &serde_json::json!({"@guppie_variable_strings": true}) {
        state.insert(format!("@nestedstrings:{path}"), Type::Bool);
        state.insert(path.to_owned(), Type::StringList);
        return Ok(("Vec<String>".to_owned(), "Vec::new()".to_owned()));
    }
    if value.get("@guppie_variable_records").is_some()
        || value.get("@guppie_shared_empty_records") == Some(&serde_json::Value::Bool(true))
    {
        let item_type = if let Some(item) = value.get("@guppie_variable_records") {
            compile_structured(
                item,
                &format!("{path}[0]"),
                depth + 1,
                state,
                definitions,
                next_type,
                actions,
            )?
            .0
        } else {
            "()".to_owned()
        };
        state.insert(format!("@nestedrecords:{path}:{item_type}"), Type::Bool);
        if let Some(source) = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@nestedrecordsource:{path}:")))
            .map(str::to_owned)
        {
            let name = format!("GuppieNestedArray{}", *next_type);
            *next_type += 1;
            definitions.push_str(&format!(
                "pub enum {name} {{ Local(Vec<{item_type}>), Shared(std::rc::Rc<std::cell::RefCell<Vec<GuppieDynamic_{source}>>>) }}\n\
                 impl {name} {{ fn len(&self) -> usize {{ match self {{ Self::Local(items) => items.len(), Self::Shared(items) => items.borrow().len() }} }} }}\n"
            ));
            state.insert(format!("@nestedrecordenum:{path}:{name}"), Type::Bool);
            return Ok((name.clone(), format!("{name}::Local(Vec::new())")));
        }
        return Ok((format!("Vec<{item_type}>"), "Vec::new()".to_owned()));
    }
    if let Some(items) = value.as_array() {
        if state.contains_key(&format!("@omittedemptyarray:{path}")) {
            ensure!(
                items.is_empty(),
                "optional empty array schema must be empty"
            );
            state.insert(format!("@fixed:{path}:0"), Type::Bool);
            return Ok(("Option<()>".to_owned(), "None".to_owned()));
        }
        if let Some(source) = state
            .keys()
            .find_map(|key| key.strip_prefix(&format!("@recordgeneric:{path}:")))
        {
            ensure!(
                items.is_empty(),
                "shared generic array schema must be empty"
            );
            return Ok((
                format!("std::rc::Rc<std::cell::RefCell<Vec<GuppieDynamic_{source}>>>"),
                "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))".to_owned(),
            ));
        }
        if state.contains_key(&format!("@recordarray:{path}")) {
            ensure!(items.is_empty(), "shared model array schema must be empty");
            return Ok((
                "std::rc::Rc<std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<GuppieModelInstance>>>>>".to_owned(),
                "std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))".to_owned(),
            ));
        }
        ensure!(
            items.len() <= 1024,
            "native state arrays support at most 1024 elements"
        );
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(format!("@fixed:{path}:{}", items.len()), Type::Bool);
        let mut types = String::new();
        let mut values = String::new();
        for (index, item) in items.iter().enumerate() {
            let (ty, initial) = compile_structured(
                item,
                &format!("{path}[{index}]"),
                depth + 1,
                state,
                definitions,
                next_type,
                actions,
            )?;
            types.push_str(&format!("{ty},"));
            values.push_str(&format!("{initial},"));
        }
        return Ok((format!("({types})"), format!("({values})")));
    }
    let object = value
        .as_object()
        .context("invalid native structured state")?;
    if object.is_empty() || object.keys().any(|key| !identifier(key)) || indexed_object_used(actions, path) {
        let value_type = match object.values().next() {
            Some(serde_json::Value::Bool(_)) => Type::Bool,
            Some(serde_json::Value::Number(_)) => Type::Number,
            Some(serde_json::Value::String(_)) => Type::String,
            None => empty_map_type(actions, path)?,
            _ => bail!("native maps require homogeneous scalar values"),
        };
        let rust_type = value_type.rust_type();
        let mut entries = Vec::new();
        state.insert(format!("@map:{path}"), value_type);
        for (key, item) in object {
            let actual_type = match item {
                serde_json::Value::Bool(_) => Type::Bool,
                serde_json::Value::Number(_) => Type::Number,
                serde_json::Value::String(_) => Type::String,
                _ => bail!("native maps require homogeneous scalar values"),
            };
            ensure!(
                actual_type == value_type,
                "native map values must have one scalar type"
            );
            entries.push(format!(
                "(String::from({key:?}), {})",
                match item {
                    serde_json::Value::Bool(value) => value.to_string(),
                    serde_json::Value::Number(value) => format!(
                        "{:?}_f64",
                        value.as_f64().context("native map number must be finite")?
                    ),
                    serde_json::Value::String(value) => format!("String::from({value:?})"),
                    _ => unreachable!("map values validated above"),
                }
            ));
        }
        return Ok((
            format!("std::collections::BTreeMap<String, {rust_type}>"),
            format!("std::collections::BTreeMap::from([{}])", entries.join(", ")),
        ));
    }
    let name = format!("GuppieStateRecord{}", *next_type);
    *next_type += 1;
    state.insert(format!("@shape:{path}:{name}"), Type::Bool);
    let mut fields = String::new();
    let mut values = String::new();
    let mut members = object.iter().collect::<Vec<_>>();
    members.sort_by_key(|(key, item)| (item.is_null(), *key));
    for (key, item) in members {
        ensure!(identifier(key), "invalid native state property {key}");
        ensure!(
            state.len() < 4096,
            "native state exceeds 4096 scalar values"
        );
        state.insert(format!("@member:{path}:{key}"), Type::Bool);
        let (ty, initial) = compile_structured(
            item,
            &format!("{path}.{key}"),
            depth + 1,
            state,
            definitions,
            next_type,
            actions,
        )?;
        fields.push_str(&format!("pub f_{key}: {ty},\n"));
        values.push_str(&format!("f_{key}: {initial},\n"));
    }
    let group = state
        .keys()
        .find_map(|key| key.strip_prefix(&format!("@sharedgroup:{path}:")))
        .map(str::to_owned);
    if let Some(group) = group {
        let prefix = format!("@sharedgrouptype:{group}:");
        if let Some(existing) = state.keys().find_map(|key| key.strip_prefix(&prefix)) {
            definitions.push_str(&format!("pub type {name} = {existing};\n"));
        } else {
            definitions.push_str(&format!("pub struct {name} {{\n{fields}}}\n"));
            state.insert(format!("{prefix}{name}"), Type::Bool);
        }
    } else {
        definitions.push_str(&format!("pub struct {name} {{\n{fields}}}\n"));
    }
    Ok((name.clone(), format!("{name} {{\n{values}}}")))
}
