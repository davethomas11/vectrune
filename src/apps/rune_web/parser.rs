/// Parsing and normalization of Rune-Web frontend sections.
///
/// This module extracts `@Page`, `@Style`, and `@Logic` sections from a RuneDocument
/// and converts them into the normalized internal AST defined in `ast.rs`.
use crate::rune_ast::{RuneDocument, Value};
use std::collections::HashMap;

use super::ast::*;
use super::audio_effects::{
    master_effects, music_effects, music_json, parse_audio_effects, validate_track_effects,
    AudioEffects,
};

use std::cell::RefCell;

thread_local! {
    static CURRENT_SOURCE_FILE: RefCell<Option<String>> = RefCell::new(None);
    static PREVIEW_STACK: RefCell<Vec<std::path::PathBuf>> = RefCell::new(Vec::new());
    static PREVIEW_URLS: RefCell<Option<super::PreviewUrls>> = const { RefCell::new(None) };
}

/// Compile a local Rune-Web example into an isolated iframe URL at render time.
/// Usage: iframe src="{preview ../examples/beginner/counter.rune}" sandbox=allow-scripts
fn resolve_preview_attribute(value: &str) -> Result<String, ParseError> {
    let Some(relative_path) = value
        .strip_prefix("{preview ")
        .and_then(|s| s.strip_suffix('}'))
    else {
        return Ok(value.to_string());
    };
    let source_file = CURRENT_SOURCE_FILE.with(|source| source.borrow().clone());
    let base = source_file
        .as_deref()
        .and_then(|source| std::path::Path::new(source).parent())
        .unwrap_or_else(|| std::path::Path::new("."));
    let path = base
        .join(relative_path.trim())
        .canonicalize()
        .map_err(|error| {
            ParseError(format!(
                "Cannot load Rune preview '{}': {}",
                relative_path, error
            ))
        })?;
    if let Some(url) = PREVIEW_URLS.with(|urls| urls.borrow().as_ref()?.get(&path).cloned()) {
        return Ok(url);
    }
    if PREVIEW_STACK.with(|stack| stack.borrow().contains(&path)) {
        return Err(ParseError(format!(
            "Circular Rune preview: {}",
            path.display()
        )));
    }
    PREVIEW_STACK.with(|stack| stack.borrow_mut().push(path.clone()));
    let result = (|| {
        let document = crate::rune_parser::load_rune_document_from_path(&path)
            .map_err(|error| ParseError(format!("Cannot parse Rune preview: {}", error)))?;
        let frontend_section = document
            .get_section("Frontend")
            .ok_or_else(|| ParseError("Rune previews require an @Frontend section".into()))?;
        if !matches!(
            frontend_section
                .kv
                .get("type")
                .and_then(|value| value.as_str()),
            Some("rune-web" | "rune-mobile-web")
        ) {
            return Err(ParseError(
                "Rune previews require @Frontend type = rune-web or rune-mobile-web".into(),
            ));
        }
        let page = frontend_section
            .kv
            .get("page")
            .and_then(|value| value.as_str())
            .unwrap_or("index");
        let locale = frontend_section
            .kv
            .get("locale")
            .and_then(|value| value.as_str());
        let mut frontend = parse_rune_web_frontend(&document, page)?;
        frontend.vectormetal_modules = super::prepare_vectormetal_modules(&document, None)
            .map_err(|error| ParseError(format!("Cannot compile Rune preview: {error:#}")))?;
        if !frontend.page_views.contains_key(page) {
            return Err(ParseError(format!(
                "Rune preview page '{}' does not exist",
                page
            )));
        }
        let html = super::render_frontend_shell(
            &frontend,
            page,
            locale,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        Ok(format!(
            "data:text/html;base64,{}",
            crate::util::base64::encode_standard(html)
        ))
    })();
    PREVIEW_STACK.with(|stack| stack.borrow_mut().pop());
    CURRENT_SOURCE_FILE.with(|source| *source.borrow_mut() = source_file);
    result
}

fn source_display_path(_path: &std::path::Path) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::packages::source_display_path(_path);
    #[cfg(target_arch = "wasm32")]
    return None;
}

/// Embed a complete source bundle using the same recursive imports as the compiler.
/// Usage: Example files="{sources ../examples/beginner/app.rune}"
fn resolve_sources_attribute(value: &str) -> Result<String, ParseError> {
    let Some(relative) = value
        .strip_prefix("{sources ")
        .and_then(|s| s.strip_suffix('}'))
    else {
        return Ok(value.to_string());
    };
    let source = CURRENT_SOURCE_FILE.with(|source| source.borrow().clone());
    let base = source
        .as_deref()
        .and_then(|s| std::path::Path::new(s).parent())
        .unwrap_or_else(|| std::path::Path::new("."));
    let entry = base.join(relative.trim()).canonicalize().map_err(|error| {
        ParseError(format!(
            "Cannot load Rune sources '{}': {}",
            relative, error
        ))
    })?;
    let root = if entry.is_dir() {
        entry.as_path()
    } else {
        entry.parent().unwrap()
    };
    let paths = crate::rune_parser::load_rune_source_paths(&entry)
        .map_err(|error| ParseError(format!("Cannot load Rune sources: {}", error)))?;
    let files: Result<Vec<_>, ParseError> = paths
        .iter()
        .map(|path| {
            let code = std::fs::read_to_string(path).map_err(|error| {
                ParseError(format!(
                    "Cannot read Rune source '{}': {}",
                    path.display(),
                    error
                ))
            })?;
            // Keep source braces literal through any nested component interpolation.
            let code = code.replace('{', "\u{E000}").replace('}', "\u{E001}");
            let name = match path.strip_prefix(root) {
                Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
                Err(_) => source_display_path(path)
                    .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/")),
            };
            Ok(serde_json::json!({ "path": name, "code": code }))
        })
        .collect();
    Ok(serde_json::to_string(&files?).unwrap())
}

/// Parse error type for frontend parsing.
#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Scope prebuilt preview URLs to a single synchronous parse.
pub(super) fn parse_with_preview_urls(
    doc: &RuneDocument,
    page_name: &str,
    urls: Option<&super::PreviewUrls>,
) -> Result<RuneWebFrontend, ParseError> {
    PREVIEW_URLS.with(|current| {
        let previous = current.replace(urls.cloned());
        let result = parse_rune_web_frontend(doc, page_name);
        current.replace(previous);
        result
    })
}

/// Parse a Rune-Web frontend from a document and its default page name.
pub fn parse_rune_web_frontend(
    doc: &RuneDocument,
    default_page_name: &str,
) -> Result<RuneWebFrontend, ParseError> {
    let prepared = prepare_frontend_document(doc)?;
    let doc = &prepared;
    let mut page_views = HashMap::new();
    let mut component_definitions = HashMap::new();
    let mut style_definitions: HashMap<String, StyleDefinition> = HashMap::new();
    let mut logic_definitions: HashMap<String, LogicDefinition> = HashMap::new();
    let mut i18n_sections = HashMap::new();
    let static_meshes = parse_static_mesh_sections(doc)?;

    let mut named_views = HashMap::new();
    for section in &doc.sections {
        if section.path.first().is_some_and(|kind| kind == "View") {
            if section.path.len() != 2 || section.path[1].is_empty() {
                return Err(ParseError(
                    "@View requires a single name: @View/<name>".into(),
                ));
            }
            let name = section.path[1].as_str();
            if named_views.insert(name, section).is_some() {
                return Err(ParseError(format!("Duplicate @View/{name}")));
            }
            if section.kv.keys().any(|key| key != "__brace_view")
                || section.series.keys().any(|key| key != "view")
                || !section.records.is_empty()
            {
                return Err(ParseError(format!(
                    "@View/{name} accepts only a view tree; configure state and logic on the page"
                )));
            }
            if !section.series.contains_key("view") && !section.kv.contains_key("__brace_view") {
                return Err(ParseError(format!("@View/{name} is missing a view tree")));
            }
            if section.series.contains_key("view") && section.kv.contains_key("__brace_view") {
                return Err(ParseError(format!(
                    "@View/{name} cannot mix brace and indented views"
                )));
            }
        }
    }

    fn prepare_frontend_document(doc: &RuneDocument) -> Result<RuneDocument, ParseError> {
        let mut result = doc.clone();
        let mut views = HashMap::new();
        let mut html = std::collections::HashSet::new();
        for declaration in &doc.declarations {
            let Some(kind) = declaration.path.first() else {
                continue;
            };
            let is_view = kind == "View";
            let is_html = kind.starts_with("Html<") || kind == "Html#text";
            if is_view {
                let source = declaration.source_file.as_deref().unwrap_or("<unknown>");
                if let Some(first) = views.insert(declaration.path.clone(), source) {
                    return Err(ParseError(format!(
                        "Duplicate @{}: {first} and {source}",
                        declaration.path.join("/")
                    )));
                }
            }
            if is_html {
                let path = declaration.path[1..].join("/");
                let path = path.split("<-").next().unwrap_or("").trim().to_string();
                if !html.insert(path.clone()) {
                    return Err(ParseError(format!("Duplicate @Html path '{path}'")));
                }
            }
            if !is_view && !is_html && kind != "Page" && kind != "Component" {
                continue;
            }
            let Some(section) = result
                .sections
                .iter_mut()
                .find(|section| section.path == declaration.path)
            else {
                continue;
            };
            if is_html {
                let mut properties = Vec::new();
                for line in declaration.body.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    if !trimmed.contains('=') {
                        return Err(ParseError(format!(
                            "@{}: expected a property assignment",
                            declaration.path.join("/")
                        )));
                    }
                    properties.push(Value::String(trimmed.into()));
                }
                section
                    .series
                    .insert("__html_properties".into(), properties);
                continue;
            }
            let brace = declaration.statements.iter().find(|statement| match statement {
                crate::rune_ast::SourceStatement::Block { name, .. } => is_view || name == "view",
                crate::rune_ast::SourceStatement::Arrow { left, .. } => matches!(left.as_ref(), crate::rune_ast::SourceStatement::Block { name, .. } if is_view || name == "view"),
                _ => false,
            });
            if let Some(block) = brace {
                if is_view && declaration.statements.iter().any(|statement| {
                    !std::ptr::eq(statement, block) && !matches!(statement, crate::rune_ast::SourceStatement::Text(text) if text.starts_with('#'))
                }) {
                    return Err(ParseError(format!("@{} requires exactly one brace tree", declaration.path.join("/"))));
                }
                let name = match block {
                    crate::rune_ast::SourceStatement::Block { name, .. } => name.as_str(),
                    crate::rune_ast::SourceStatement::Arrow { left, .. } => match left.as_ref() {
                        crate::rune_ast::SourceStatement::Block { name, .. } => name.as_str(),
                        _ => unreachable!(),
                    },
                    _ => unreachable!(),
                };
                if is_view || name == "view" {
                    section.kv.insert(
                        "__brace_view".into(),
                        Value::String(
                            serde_json::to_string(block)
                                .map_err(|error| ParseError(error.to_string()))?,
                        ),
                    );
                    section.kv.remove(name);
                    continue;
                }
            }
            if is_view {
                let first = declaration
                    .body
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty() && !line.starts_with('#'));
                if first.is_some_and(|line| {
                    line != "view:"
                        && !line.starts_with("props:")
                        && !line.starts_with("state:")
                        && !line.starts_with("bindings:")
                        && !line.contains(" = ")
                }) {
                    if declaration.body.lines().any(|line| line == "view:") {
                        return Err(ParseError(format!(
                            "@{} cannot mix direct and explicit views",
                            declaration.path.join("/")
                        )));
                    }
                    let mut source = String::from("@Temporary\nview:\n");
                    for line in declaration.body.lines() {
                        if line.starts_with('#') {
                            continue;
                        }
                        source.push_str("    ");
                        source.push_str(line);
                        source.push('\n');
                    }
                    let parsed = crate::rune_parser::parse_rune(&source)
                        .map_err(|error| ParseError(error.to_string()))?;
                    section.series = parsed.sections[0].series.clone();
                    section.kv.clear();
                }
            }
        }
        Ok(result)
    }

    // Extract @Page sections
    for section in &doc.sections {
        if section.path.len() == 2 && section.path[0] == "Page" {
            CURRENT_SOURCE_FILE.with(|f| *f.borrow_mut() = section.source_file.clone());
            let page_name = &section.path[1];
            let page_def = parse_page_section(section, &static_meshes, &named_views)?;
            page_views.insert(page_name.clone(), page_def);
        }
    }

    // Extract @Component sections
    for section in &doc.sections {
        if section.path.len() == 2 && section.path[0] == "Component" {
            CURRENT_SOURCE_FILE.with(|f| *f.borrow_mut() = section.source_file.clone());
            let component_name = &section.path[1];
            let component_def = parse_component_section(section)?;
            component_definitions.insert(component_name.clone(), component_def);
        }
    }
    for (name, view_tree) in parse_html_sections(doc)? {
        component_definitions.insert(
            format!("Html/{name}"),
            ComponentDefinition {
                props: None,
                state: HashMap::new(),
                view_tree,
            },
        );
    }

    // Extract @Style sections
    for section in &doc.sections {
        if section.path.len() == 2 && section.path[0] == "Style" {
            let style_name = &section.path[1];
            let style_def = parse_style_section(section)?;
            if let Some(existing) = style_definitions.get_mut(style_name) {
                for (k, v) in style_def.tokens {
                    existing.tokens.insert(k, v);
                }
                for (k, v) in style_def.presets {
                    existing.presets.insert(k, v);
                }
                for (k, v) in style_def.rules {
                    existing.rules.insert(k, v);
                }
                existing.responsive.extend(style_def.responsive);
                for (k, v) in style_def.fullscreen {
                    existing.fullscreen.insert(k, v);
                }
            } else {
                style_definitions.insert(style_name.clone(), style_def);
            }
        }
    }

    apply_style_uses(doc, &mut style_definitions)?;

    // Extract @Logic sections
    for section in &doc.sections {
        if section.path.len() == 2 && section.path[0] == "Logic" {
            let logic_name = &section.path[1];
            let logic_def = parse_logic_section(section)?;
            if let Some(existing) = logic_definitions.get_mut(logic_name) {
                for (k, v) in logic_def.state {
                    existing.state.insert(k, v);
                }
                for (k, v) in logic_def.locals {
                    existing.locals.insert(k, v);
                }
                for (k, v) in logic_def.derived {
                    existing.derived.insert(k, v);
                }
                for comp in logic_def.computed {
                    if let Some(pos) = existing.computed.iter().position(|c| c.name == comp.name) {
                        existing.computed[pos] = comp;
                    } else {
                        existing.computed.push(comp);
                    }
                }
                existing.watchers.extend(logic_def.watchers);
                for (k, v) in logic_def.helpers {
                    existing.helpers.insert(k, v);
                }
                for (k, v) in logic_def.actions {
                    existing.actions.insert(k, v);
                }
                for (k, v) in logic_def.keys {
                    existing.keys.insert(k, v);
                }
                if logic_def.timer.is_some() {
                    existing.timer = logic_def.timer;
                }
                if logic_def.aot_disabled {
                    existing.aot_disabled = true;
                }
            } else {
                logic_definitions.insert(logic_name.clone(), logic_def);
            }
        }
    }
    attach_action_sections(doc, &mut logic_definitions)?;

    // Extract @I18N sections
    for section in &doc.sections {
        if section.path.len() == 2 && section.path[0] == "I18N" {
            let locale = &section.path[1];
            let i18n_def = parse_i18n_section(section);
            i18n_sections.insert(locale.clone(), i18n_def);
        }
    }

    if page_views.is_empty() {
        return Err(ParseError(format!(
            "No @Page sections found; expected at least @Page/{}",
            default_page_name
        )));
    }

    let mut resolved_components = HashMap::new();
    let component_names: Vec<String> = component_definitions.keys().cloned().collect();
    for component_name in component_names {
        let resolved_view = resolve_component_tree(
            &component_name,
            &component_definitions,
            &mut resolved_components,
            &mut Vec::new(),
        )?;
        resolved_components.insert(
            component_name.clone(),
            ComponentDefinition {
                props: component_definitions
                    .get(&component_name)
                    .and_then(|c| c.props.clone()),
                state: component_definitions
                    .get(&component_name)
                    .map(|c| c.state.clone())
                    .unwrap_or_default(),
                view_tree: resolved_view,
            },
        );
    }

    for (page_name, page_def) in page_views.iter_mut() {
        let page_path = format!("@Page/{}", page_name);
        page_def.view_tree = expand_component_refs_in_node(
            &page_def.view_tree,
            &component_definitions,
            &mut resolved_components,
            &mut vec![page_path],
        )?;

        let logic_name = page_def.logic_ref.clone().unwrap_or_else(|| {
            let name = format!("{}_logic", page_name);
            page_def.logic_ref = Some(name.clone());
            name
        });

        let logic = logic_definitions
            .entry(logic_name)
            .or_insert_with(LogicDefinition::default);

        for (k, v) in &page_def.state {
            logic.state.insert(k.clone(), v.clone());
        }

        for comp in resolved_components.values() {
            for (k, v) in &comp.state {
                logic.state.insert(k.clone(), v.clone());
            }
        }
    }

    super::modular::attach(doc, &mut logic_definitions, &style_definitions)?;

    for (page_name, page) in &page_views {
        let logic = page
            .logic_ref
            .as_ref()
            .and_then(|name| logic_definitions.get(name));
        if let Some(action) = &page.on_mount {
            if !logic.is_some_and(|logic| logic.actions.contains_key(action)) {
                return Err(ParseError(format!(
                    "@Page/{page_name}: on_mount action '{action}' is not defined"
                )));
            }
        }
        if let Some(mesh) = &page.static_mesh {
            for (field, action) in [
                ("on_link", &mesh.on_link),
                ("on_connected", &mesh.on_connected),
                ("on_disconnected", &mesh.on_disconnected),
                ("on_reconnecting", &mesh.on_reconnecting),
                ("on_reconnect_failed", &mesh.on_reconnect_failed),
                ("on_message", &mesh.on_message),
                ("on_error", &mesh.on_error),
            ] {
                if let Some(action) = action {
                    if !logic.is_some_and(|logic| logic.actions.contains_key(action)) {
                        return Err(ParseError(format!("@Page/{page_name}: StaticMesh {field} action '{action}' is not defined")));
                    }
                }
            }
        }
    }

    // Extract @Navigator sections
    let mut navigator = None;
    for section in &doc.sections {
        if !section.path.is_empty() && section.path[0] == "Navigator" {
            let bind = section
                .kv
                .get("bind")
                .or_else(|| section.kv.get("url"))
                .or_else(|| section.kv.get("bound"))
                .and_then(|v| v.as_str())
                .unwrap_or("activePage")
                .to_string();
            let mode = section
                .kv
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("auto")
                .to_string();
            let param = section
                .kv
                .get("param")
                .and_then(|v| v.as_str())
                .unwrap_or("page")
                .to_string();
            let fragment = if let Some(value) = section.kv.get("fragment") {
                let name = value.as_str().unwrap_or_default().trim();
                if !matches!(mode.as_str(), "path" | "query") {
                    return Err(ParseError(
                        "@Navigator fragment requires mode = path or mode = query".to_string(),
                    ));
                }
                let valid_name = name.chars().enumerate().all(|(index, ch)| {
                    ch == '_' || ch.is_ascii_alphabetic() || (index > 0 && ch.is_ascii_digit())
                });
                if name.is_empty() || name == bind || !valid_name {
                    return Err(ParseError(
                        "@Navigator fragment must name a separate state property".to_string(),
                    ));
                }
                Some(name.to_string())
            } else {
                None
            };
            navigator = Some(NavigatorDefinition {
                bind,
                mode,
                param,
                fragment,
            });
        }
    }

    // Also check if any component, page, or other section declares a `navigator:` block
    if navigator.is_none() {
        for section in &doc.sections {
            if let Some(items) = section.series.get("navigator") {
                for item in items {
                    if let Value::String(s) = item {
                        let s = s.trim();
                        if let Some(target) = s
                            .strip_prefix("url bound to ")
                            .or_else(|| s.strip_prefix("bound to "))
                        {
                            navigator = Some(NavigatorDefinition {
                                bind: target.trim().to_string(),
                                mode: "auto".to_string(),
                                param: "page".to_string(),
                                fragment: None,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }

    // Extract @SEO and @SEO/<route> sections
    let mut seo: Option<SeoDefinition> = None;
    for section in &doc.sections {
        if !section.path.is_empty() && section.path[0].eq_ignore_ascii_case("SEO") {
            let seo_def = seo.get_or_insert_with(SeoDefinition::default);
            if section.path.len() == 1 {
                // Top-level @SEO
                if let Some(t) = section.kv.get("title").and_then(|v| v.as_str()) {
                    seo_def.title = Some(t.to_string());
                }
                if let Some(d) = section.kv.get("description").and_then(|v| v.as_str()) {
                    seo_def.description = Some(d.to_string());
                }
                if let Some(img) = section.kv.get("image").and_then(|v| v.as_str()) {
                    seo_def.image = Some(img.to_string());
                }

                // Parse nested routes from series: routes:
                if let Some(route_items) = section.series.get("routes") {
                    for item in route_items {
                        if let Value::Map(m) = item {
                            for (r_name, r_val) in m {
                                let route_cfg =
                                    seo_def.routes.entry(r_name.to_lowercase()).or_default();
                                if let Value::List(lines) = r_val {
                                    for line_val in lines {
                                        if let Value::String(s) = line_val {
                                            if let Some((k, v)) = s.split_once('=') {
                                                let k = k.trim();
                                                let v = v
                                                    .trim()
                                                    .trim_matches('"')
                                                    .trim_matches('\'')
                                                    .to_string();
                                                match k {
                                                    "title" => route_cfg.title = Some(v),
                                                    "description" => {
                                                        route_cfg.description = Some(v)
                                                    }
                                                    "image" => route_cfg.image = Some(v),
                                                    _ => {}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                // Route-specific @SEO/<route>
                let route_name = section.path[1..].join("/").to_lowercase();
                let route_cfg = seo_def.routes.entry(route_name).or_default();
                if let Some(t) = section.kv.get("title").and_then(|v| v.as_str()) {
                    route_cfg.title = Some(t.to_string());
                }
                if let Some(d) = section.kv.get("description").and_then(|v| v.as_str()) {
                    route_cfg.description = Some(d.to_string());
                }
                if let Some(img) = section.kv.get("image").and_then(|v| v.as_str()) {
                    route_cfg.image = Some(img.to_string());
                }
            }
        }
    }

    // Auto-populate routes in seo from page_views if page declares title or description
    if let Some(seo_def) = seo.as_mut() {
        for (page_name, page_def) in &page_views {
            let entry = seo_def.routes.entry(page_name.to_lowercase()).or_default();
            if entry.title.is_none() && !page_def.title.is_empty() {
                entry.title = Some(page_def.title.clone());
            }
            if entry.description.is_none() && page_def.description.is_some() {
                entry.description = page_def.description.clone();
            }
        }
    }

    // Extract @Optimizer section
    let mut optimizer = None;
    for section in &doc.sections {
        if !section.path.is_empty() && section.path[0].eq_ignore_ascii_case("Optimizer") {
            let dynamic_xhr = section
                .kv
                .get("dynamic_xhr")
                .or_else(|| section.kv.get("dynamic-xhr"))
                .or_else(|| section.kv.get("xhr"))
                .and_then(|v| v.as_str())
                .unwrap_or("off")
                .to_lowercase();
            let pre_load = section
                .kv
                .get("pre_load")
                .or_else(|| section.kv.get("preload"))
                .or_else(|| section.kv.get("pre-load"))
                .and_then(|v| match v {
                    Value::Bool(b) => Some(*b),
                    Value::String(s) => Some(
                        s.eq_ignore_ascii_case("true")
                            || s.eq_ignore_ascii_case("on")
                            || s.eq_ignore_ascii_case("yes"),
                    ),
                    _ => None,
                })
                .unwrap_or(false);
            let chunk_path = section
                .kv
                .get("chunk_path")
                .or_else(|| section.kv.get("chunk-path"))
                .or_else(|| section.kv.get("routes_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("/assets/routes")
                .to_string();

            optimizer = Some(OptimizerDefinition {
                dynamic_xhr,
                pre_load,
                chunk_path,
            });
            break;
        }
    }

    let (sounds, music) = parse_audio_definitions(doc)?;

    let data_sources = doc
        .sections
        .iter()
        .filter(|s| s.path.len() == 2 && matches!(s.path[0].as_str(), "DataSource" | "Datasource"))
        .filter(|s| {
            s.kv.get("type")
                .and_then(Value::as_str)
                .is_some_and(|v| matches!(v, "rune-db" | "vect-event"))
        })
        .map(|s| {
            let config = ["type", "mode", "database", "endpoint", "store"]
                .into_iter()
                .filter_map(|key| s.kv.get(key).map(|v| (key.to_string(), v.to_json())))
                .collect::<serde_json::Map<_, _>>();
            (s.path[1].clone(), serde_json::Value::Object(config))
        })
        .collect::<serde_json::Map<_, _>>();
    let web_llm = parse_web_llm(doc)?;
    let midi_controller = parse_midi_controller(doc)?;
    #[cfg(not(target_arch = "wasm32"))]
    let partitions =
        crate::partitions::partitions_manifest_json(doc).map_err(|e| ParseError(e.to_string()))?;
    #[cfg(target_arch = "wasm32")]
    let partitions = serde_json::json!({});
    Ok(RuneWebFrontend {
        vectormetal_modules: Default::default(),
        data_sources: serde_json::Value::Object(data_sources),
        web_llm,
        midi_controller,
        partitions,
        page_views,
        component_definitions: resolved_components,
        style_definitions,
        logic_definitions,
        i18n_sections,
        navigator,
        seo,
        optimizer,
        sounds,
        music,
    })
}

/// Parse portable sound and music declarations without requiring a Rune-Web page.
pub fn parse_audio_definitions(
    doc: &RuneDocument,
) -> Result<
    (
        HashMap<String, SoundDefinition>,
        HashMap<String, MusicDefinition>,
    ),
    ParseError,
> {
    // Extract @Sound sections (@Sound/<name> or @Sound with name = ...)
    let mut sounds = HashMap::new();
    for section in &doc.sections {
        if !section.path.is_empty() && section.path[0].eq_ignore_ascii_case("Sound") {
            let sound_name = if section.path.len() > 1 {
                section.path[1..].join("/").to_lowercase()
            } else if let Some(n) = section.kv.get("name").and_then(|v| v.as_str()) {
                n.to_lowercase()
            } else {
                continue;
            };
            sounds.insert(sound_name, parse_sound_section(section));
        }
    }

    // Extract @Music sections (@Music/<name> or @Music with name = ...)
    let mut music = HashMap::new();
    let audio_effects = parse_audio_effects(doc)?;
    let voices = super::voices::parse_voice_sections(doc, &audio_effects)?;
    let sampled_voices = super::sampled_voices::parse_sampled_voice_sections(doc, &audio_effects)?;
    let percussion = super::percussion::parse_percussion(doc, &voices)?;
    for section in &doc.sections {
        if !section.path.is_empty() && section.path[0].eq_ignore_ascii_case("Music") {
            let music_name = if section.path.len() > 1 {
                section.path[1..].join("/").to_lowercase()
            } else if let Some(n) = section.kv.get("name").and_then(|v| v.as_str()) {
                n.to_lowercase()
            } else {
                continue;
            };
            let mut definition = parse_music_section(section, &audio_effects)?;
            percussion.apply(section, &mut definition)?;
            super::voices::resolve_music_voices(&mut definition, &voices)?;
            super::sampled_voices::resolve_music_sampled_voices(&mut definition, &sampled_voices)?;
            music.insert(music_name, definition);
        }
    }
    Ok((sounds, music))
}

/// Parse the optional `@WebLLM` section into browser-safe settings.
fn parse_web_llm(doc: &RuneDocument) -> Result<serde_json::Value, ParseError> {
    let mut sections = doc
        .sections
        .iter()
        .filter(|s| s.path.len() == 1 && s.path[0] == "WebLLM");
    let Some(section) = sections.next() else {
        return Ok(serde_json::Value::Null);
    };
    if sections.next().is_some() {
        return Err(ParseError("Duplicate @WebLLM".into()));
    }
    for key in section.kv.keys() {
        if !matches!(key.as_str(), "model" | "module_url" | "size_mb") {
            return Err(ParseError(format!("Unknown @WebLLM setting: {key}")));
        }
    }
    let mut config = serde_json::Map::new();
    for key in ["model", "module_url"] {
        if let Some(value) = section.kv.get(key) {
            let text = value.to_json();
            let text = text
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| ParseError(format!("@WebLLM {key} must be text")))?;
            if key == "module_url"
                && !(text.starts_with("https://")
                    || text.starts_with("http://localhost")
                    || text.starts_with('/'))
            {
                return Err(ParseError("@WebLLM module_url must use https".into()));
            }
            config.insert(key.into(), serde_json::Value::String(text.into()));
        }
    }
    if let Some(value) = section.kv.get("size_mb") {
        let size = value
            .to_json()
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or_else(|| ParseError("@WebLLM size_mb must be a positive number".into()))?;
        config.insert("size_mb".into(), serde_json::json!(size));
    }
    Ok(serde_json::Value::Object(config))
}

/// Parse the optional `@MidiController` section into browser-safe Web MIDI settings.
fn parse_midi_controller(doc: &RuneDocument) -> Result<serde_json::Value, ParseError> {
    let mut sections = doc
        .sections
        .iter()
        .filter(|s| s.path.len() == 1 && s.path[0] == "MidiController");
    let Some(section) = sections.next() else {
        return Ok(serde_json::Value::Null);
    };
    if sections.next().is_some() {
        return Err(ParseError("Duplicate @MidiController".into()));
    }
    for key in section.kv.keys() {
        if !matches!(key.as_str(), "channel" | "sysex") {
            return Err(ParseError(format!(
                "Unknown @MidiController setting: {key}"
            )));
        }
    }
    let mut config = serde_json::Map::new();
    if let Some(value) = section.kv.get("channel") {
        let json = value.to_json();
        if let Some(text) = json.as_str() {
            let trimmed = text.trim();
            if trimmed.eq_ignore_ascii_case("all") {
                config.insert("channel".into(), serde_json::Value::String("all".into()));
            } else if let Ok(n) = trimmed.parse::<u8>() {
                if (1..=16).contains(&n) {
                    config.insert("channel".into(), serde_json::json!(n));
                } else {
                    return Err(ParseError(
                        "@MidiController channel must be 'all' or 1..16".into(),
                    ));
                }
            } else {
                return Err(ParseError(
                    "@MidiController channel must be 'all' or 1..16".into(),
                ));
            }
        } else if let Some(n) = json.as_f64() {
            if n.fract() == 0.0 && (1.0..=16.0).contains(&n) {
                config.insert("channel".into(), serde_json::json!(n as u8));
            } else {
                return Err(ParseError(
                    "@MidiController channel must be 'all' or 1..16".into(),
                ));
            }
        } else {
            return Err(ParseError(
                "@MidiController channel must be 'all' or 1..16".into(),
            ));
        }
    }
    if let Some(value) = section.kv.get("sysex") {
        let json = value.to_json();
        let enabled = json
            .as_bool()
            .or_else(|| {
                json.as_str().and_then(|s| match s.trim() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                })
            })
            .ok_or_else(|| ParseError("@MidiController sysex must be true or false".into()))?;
        config.insert("sysex".into(), serde_json::Value::Bool(enabled));
    }
    Ok(serde_json::Value::Object(config))
}

fn parse_duration_sec(s: &str) -> f64 {
    let s = s.trim().to_lowercase();
    if let Some(rest) = s.strip_suffix("ms") {
        rest.trim().parse::<f64>().unwrap_or(0.0) / 1000.0
    } else if let Some(rest) = s.strip_suffix("s") {
        rest.trim().parse::<f64>().unwrap_or(0.0)
    } else {
        s.parse::<f64>().unwrap_or(0.0)
    }
}

fn parse_note_or_freq(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(num) = s.parse::<f64>() {
        return Some(num);
    }
    let upper = s.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let letter = bytes[0] as char;
    let semitone_base = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = &upper[1..];
    let (accidental, octave_str) = if rest.starts_with('#') {
        (1, &rest[1..])
    } else if rest.starts_with('B') || rest.starts_with('b') {
        (-1, &rest[1..])
    } else {
        (0, rest)
    };
    let octave: i32 = octave_str.trim().parse().ok()?;
    let midi = (octave + 1) * 12 + semitone_base + accidental;
    Some(440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0))
}

fn parse_sound_section(section: &crate::rune_ast::Section) -> SoundDefinition {
    let wave = section
        .kv
        .get("wave")
        .or_else(|| section.kv.get("waveform"))
        .or_else(|| section.kv.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("square")
        .to_lowercase();

    let mut freq_start = None;
    let mut freq_end = None;

    if let Some(freq_str) = section
        .kv
        .get("freq")
        .or_else(|| section.kv.get("frequency"))
        .and_then(|v| v.as_str())
    {
        if let Some((start_s, end_s)) = freq_str.split_once("->") {
            freq_start = parse_note_or_freq(start_s);
            freq_end = parse_note_or_freq(end_s);
        } else {
            freq_start = parse_note_or_freq(freq_str);
        }
    }

    if let Some(start_val) = section
        .kv
        .get("freq_start")
        .or_else(|| section.kv.get("from"))
        .and_then(|v| v.as_str())
    {
        freq_start = parse_note_or_freq(start_val);
    }

    if let Some(end_val) = section
        .kv
        .get("freq_end")
        .or_else(|| section.kv.get("to"))
        .and_then(|v| v.as_str())
    {
        freq_end = parse_note_or_freq(end_val);
    }

    let duration = section
        .kv
        .get("duration")
        .or_else(|| section.kv.get("decay"))
        .and_then(|v| v.as_str())
        .map(parse_duration_sec)
        .unwrap_or(0.12);
    let attack = section
        .kv
        .get("attack")
        .and_then(|v| match v {
            Value::Number(n) => Some(*n),
            Value::String(s) => Some(parse_duration_sec(s)),
            _ => None,
        })
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0);

    let volume = section
        .kv
        .get("volume")
        .or_else(|| section.kv.get("gain"))
        .and_then(|v| match v {
            Value::Number(n) => Some(*n),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .unwrap_or(0.25);

    let curve = section
        .kv
        .get("curve")
        .and_then(|v| v.as_str())
        .map(|s| {
            if s.eq_ignore_ascii_case("linear") {
                "linear"
            } else {
                "exponential"
            }
        })
        .unwrap_or("exponential")
        .to_string();

    let filter = if let Some(filter_str) = section.kv.get("filter").and_then(|v| v.as_str()) {
        let parts: Vec<&str> = filter_str.split_whitespace().collect();
        let filter_type = parts.first().copied().unwrap_or("lowpass").to_lowercase();
        let remaining = parts[1..].join(" ");
        let (f_start, f_end) = if let Some((s1, s2)) = remaining.split_once("->") {
            (
                parse_note_or_freq(s1).unwrap_or(800.0),
                parse_note_or_freq(s2).unwrap_or(60.0),
            )
        } else if let Some(f) = parse_note_or_freq(&remaining) {
            (f, f)
        } else {
            (800.0, 60.0)
        };
        Some(SoundFilterDefinition {
            filter_type,
            start_freq: f_start,
            end_freq: f_end,
        })
    } else {
        None
    };

    let mut notes = Vec::new();
    if let Some(notes_str) = section.kv.get("notes").and_then(|v| v.as_str()) {
        for n in notes_str.split(',') {
            if let Some(f) = parse_note_or_freq(n) {
                notes.push(f);
            }
        }
    }

    let mut sequence = Vec::new();
    if let Some(seq_str) = section.kv.get("sequence").and_then(|v| v.as_str()) {
        for item in seq_str.split(',') {
            let item = item.trim();
            if let Some((n_str, d_str)) = item.split_once(':') {
                if let Some(f) = parse_note_or_freq(n_str) {
                    let d = parse_duration_sec(d_str);
                    sequence.push((f, d));
                }
            } else if let Some(f) = parse_note_or_freq(item) {
                sequence.push((f, 0.1));
            }
        }
    }

    SoundDefinition {
        wave,
        freq_start,
        freq_end,
        duration,
        attack,
        volume,
        curve,
        filter,
        notes,
        sequence,
    }
}

pub(super) fn music_track(
    section: &crate::rune_ast::Section,
    name: &str,
    alt_name: Option<&str>,
) -> Option<String> {
    let from_kv = section
        .kv
        .get(name)
        .or_else(|| alt_name.and_then(|alt| section.kv.get(alt)))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    if from_kv.is_some() {
        return from_kv;
    }

    let from_series = section
        .series
        .get(name)
        .or_else(|| alt_name.and_then(|alt| section.series.get(alt)))
        .map(|items| {
            items
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => {
                        let trimmed = s.trim();
                        let clean = if trimmed.starts_with('#') {
                            ""
                        } else if let Some(idx) = s.find(" #") {
                            s[..idx].trim()
                        } else if let Some(idx) = s.find("\t#") {
                            s[..idx].trim()
                        } else {
                            trimmed
                        };
                        if clean.is_empty() {
                            None
                        } else {
                            Some(clean)
                        }
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" | ")
        });

    from_series.filter(|s| !s.trim().is_empty())
}

pub(crate) fn parse_music_section(
    section: &crate::rune_ast::Section,
    audio_effects: &AudioEffects,
) -> Result<MusicDefinition, ParseError> {
    let music_type = section
        .kv
        .get("type")
        .or_else(|| section.kv.get("style"))
        .and_then(|v| v.as_str())
        .unwrap_or("8bit")
        .to_lowercase();

    let tempo = section
        .kv
        .get("tempo")
        .or_else(|| section.kv.get("bpm"))
        .and_then(|v| match v {
            Value::Number(n) => Some(*n),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .unwrap_or(128.0);

    let loop_track = section
        .kv
        .get("loop")
        .or_else(|| section.kv.get("loop_track"))
        .and_then(|v| match v {
            Value::Bool(b) => Some(*b),
            Value::String(s) => {
                Some(!s.eq_ignore_ascii_case("false") && !s.eq_ignore_ascii_case("off"))
            }
            _ => None,
        })
        .unwrap_or(true);

    let volume = section
        .kv
        .get("volume")
        .and_then(|v| match v {
            Value::Number(n) => Some(*n),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .unwrap_or(0.2);

    let time_signature = section
        .kv
        .get("time_signature")
        .or_else(|| section.kv.get("meter"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());

    let bars = section
        .kv
        .get("bars")
        .or_else(|| section.kv.get("measures"))
        .and_then(|v| match v {
            Value::Number(n) => Some(*n as usize),
            Value::String(s) => s.parse::<usize>().ok(),
            _ => None,
        });

    let lead = music_track(section, "lead", Some("melody"));
    let bass = music_track(section, "bass", None);
    let drums = music_track(section, "drums", Some("percussion"));

    let mut tracks = HashMap::new();
    for (k, v) in &section.kv {
        let key_str = k.to_lowercase();
        if !matches!(
            key_str.as_str(),
            "type"
                | "style"
                | "tempo"
                | "bpm"
                | "loop"
                | "loop_track"
                | "volume"
                | "time_signature"
                | "meter"
                | "bars"
                | "measures"
                | "lead"
                | "melody"
                | "bass"
                | "drums"
                | "percussion"
                | "sections"
                | "arrangement"
                | "instruments"
                | "effects"
                | "master_effects"
                | "reverb"
                | "delay"
                | "filter"
                | "crush"
                | "drive"
                | "chorus"
                | "track_effects"
        ) {
            if let Some(s) = v.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    tracks.insert(k.clone(), trimmed.to_string());
                }
            }
        }
    }
    for (k, items) in &section.series {
        let key_str = k.to_lowercase();
        if !matches!(
            key_str.as_str(),
            "lead"
                | "melody"
                | "bass"
                | "drums"
                | "percussion"
                | "effects"
                | "master_effects"
                | "reverb"
                | "delay"
                | "filter"
                | "crush"
                | "drive"
                | "chorus"
                | "track_effects"
        ) {
            let joined = items
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => {
                        let trimmed = s.trim();
                        let clean = if trimmed.starts_with('#') {
                            ""
                        } else if let Some(idx) = s.find(" #") {
                            s[..idx].trim()
                        } else if let Some(idx) = s.find("\t#") {
                            s[..idx].trim()
                        } else {
                            trimmed
                        };
                        if clean.is_empty() {
                            None
                        } else {
                            Some(clean)
                        }
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" | ");
            if !joined.trim().is_empty() {
                tracks.insert(k.clone(), joined);
            }
        }
    }

    let sections: HashMap<String, MusicSection> = section
        .kv
        .get("sections")
        .map(|v| serde_json::from_value(music_json(v)))
        .transpose()
        .map_err(|e| {
            ParseError(format!(
                "Music sections need named objects with bars and note tracks: {e}"
            ))
        })?
        .unwrap_or_default();
    let arrangement: Vec<MusicCue> = section
        .kv
        .get("arrangement")
        .map(|v| serde_json::from_value(music_json(v)))
        .transpose()
        .map_err(|e| {
            ParseError(format!(
                "Music arrangement needs section names or {{section, repeat}}: {e}"
            ))
        })?
        .unwrap_or_default();
    let instruments: HashMap<String, String> = section
        .kv
        .get("instruments")
        .map(|v| serde_json::from_value(music_json(v)))
        .transpose()
        .map_err(|e| {
            ParseError(format!(
                "Music instruments need channel-to-instrument names: {e}"
            ))
        })?
        .unwrap_or_default();
    for instrument in instruments.values() {
        if !matches!(
            instrument.as_str(),
            "square"
                | "sine"
                | "triangle"
                | "bass"
                | "sawtooth"
                | "synth"
                | "pluck"
                | "drums"
                | "brass"
                | "strings"
                | "bell"
        ) && !instrument.starts_with("voice:")
            && !instrument.starts_with("sample:")
        {
            return Err(ParseError(format!(
                "Unknown music instrument: {instrument}"
            )));
        }
    }

    let effects = music_effects(section, audio_effects)?;
    let master_effects = master_effects(section, audio_effects)?;
    let track_effects = section.kv.get("track_effects").map(music_json);
    if let Some(sends) = track_effects.as_ref().filter(|value| !value.is_null()) {
        validate_track_effects(sends)?;
    }
    if !sections.is_empty() || !arrangement.is_empty() {
        if sections.is_empty()
            || sections.len() > 32
            || arrangement.is_empty()
            || arrangement.len() > 128
        {
            return Err(ParseError(
                "Music needs 1-32 sections and 1-128 arrangement entries".into(),
            ));
        }
        if lead.is_some()
            || bass.is_some()
            || drums.is_some()
            || !tracks.is_empty()
            || bars.is_some()
        {
            return Err(ParseError(
                "Arranged music declares bars and note tracks inside sections".into(),
            ));
        }
        for (name, part) in &sections {
            if name.is_empty()
                || !part.bars.is_finite()
                || part.bars.fract() != 0.0
                || !(1.0..=64.0).contains(&part.bars)
                || part.tracks.is_empty()
                || part.tracks.len() > 16
            {
                return Err(ParseError(format!(
                    "Music section {name} needs 1-64 integer bars and 1-16 tracks"
                )));
            }
        }
        let mut total_bars = 0.0;
        for cue in &arrangement {
            let (name, repeat) = match cue {
                MusicCue::Section(name) => (name, 1.0),
                MusicCue::Repeat { section, repeat } => (section, *repeat),
            };
            let part = sections
                .get(name)
                .ok_or_else(|| ParseError(format!("Unknown music section: {name}")))?;
            if !repeat.is_finite() || repeat.fract() != 0.0 || !(1.0..=16.0).contains(&repeat) {
                return Err(ParseError(
                    "Music section repeat must be an integer from 1 to 16".into(),
                ));
            }
            total_bars += part.bars * repeat;
        }
        if total_bars > 512.0 {
            return Err(ParseError("Music arrangement exceeds 512 bars".into()));
        }
        if !matches!(time_signature.as_deref().unwrap_or("4/4"), "4/4" | "3/4") {
            return Err(ParseError("Arranged music supports 4/4 or 3/4 time".into()));
        }
    }

    Ok(MusicDefinition {
        music_type,
        tempo,
        time_signature,
        bars,
        loop_track,
        volume,
        lead,
        bass,
        drums,
        tracks,
        sections,
        arrangement,
        instruments,
        voices: HashMap::new(),
        sampled_voices: HashMap::new(),
        effects,
        master_effects,
        track_effects,
    })
}

fn parse_state_block(section: &crate::rune_ast::Section) -> HashMap<String, String> {
    let mut state = HashMap::new();
    if let Some(items) = section.series.get("state") {
        for item in items {
            if let Value::String(s) = item {
                if let Some(idx) = s.find('=') {
                    let key = s[..idx].trim().to_string();
                    let val = s[idx + 1..].trim().to_string();
                    state.insert(key, val);
                }
            }
        }
    }
    state
}

fn parse_bindings(section: &crate::rune_ast::Section) -> HashMap<String, String> {
    let mut bindings = HashMap::new();
    if let Some(items) = section.series.get("bindings") {
        for item in items {
            if let Value::String(s) = item {
                if let Some(idx) = s.find("<->") {
                    let left = s[..idx].trim().to_string();
                    let right = s[idx + 3..].trim();
                    let right_var = right.split_whitespace().next().unwrap_or(right).to_string();
                    bindings.insert(left, right_var);
                }
            }
        }
    }
    bindings
}

/// Parse a `@Page/<name>` section.
fn parse_static_mesh_sections(
    doc: &RuneDocument,
) -> Result<HashMap<String, StaticMeshDefinition>, ParseError> {
    let mut meshes = HashMap::new();
    for section in doc.sections.iter().filter(|section| {
        section
            .path
            .first()
            .is_some_and(|part| part == "StaticMesh")
    }) {
        let [_, name] = section.path.as_slice() else {
            return Err(ParseError(
                "Use @StaticMesh/<name> to declare a connection".to_string(),
            ));
        };
        let mut mesh = StaticMeshDefinition::default();
        for (field, value) in &section.kv {
            let callback = match field.as_str() {
                "on_link" => &mut mesh.on_link,
                "on_connected" => &mut mesh.on_connected,
                "on_disconnected" => &mut mesh.on_disconnected,
                "on_reconnecting" => &mut mesh.on_reconnecting,
                "on_reconnect_failed" => &mut mesh.on_reconnect_failed,
                "on_message" => &mut mesh.on_message,
                "on_error" => &mut mesh.on_error,
                "handshake" => {
                    let Value::Bool(enabled) = value else {
                        return Err(ParseError(format!(
                            "@StaticMesh/{name}: handshake must be true or false"
                        )));
                    };
                    mesh.handshake_path = enabled.then(|| super::STATICMESH_BASE_PATH.to_string());
                    continue;
                }
                "stun_servers" => {
                    let invalid = || {
                        ParseError(format!(
                            "@StaticMesh/{name}: stun_servers must be a list of STUN URLs"
                        ))
                    };
                    let Value::List(urls) = value else {
                        return Err(invalid());
                    };
                    for url in urls {
                        let url = url.as_str().ok_or_else(&invalid)?;
                        let host = url
                            .strip_prefix("stun:")
                            .or_else(|| url.strip_prefix("stuns:"));
                        if !host.is_some_and(|host| !host.is_empty())
                            || url.contains(char::is_whitespace)
                        {
                            return Err(invalid());
                        }
                        mesh.stun_servers.push(url.to_string());
                    }
                    continue;
                }
                _ => {
                    return Err(ParseError(format!(
                        "@StaticMesh/{name}: unknown setting '{field}'"
                    )))
                }
            };
            *callback = Some(
                value
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| {
                        ParseError(format!("@StaticMesh/{name}: {field} must name an action"))
                    })?
                    .to_string(),
            );
        }
        if meshes.insert(name.clone(), mesh).is_some() {
            return Err(ParseError(format!("Duplicate @StaticMesh/{name}")));
        }
    }
    Ok(meshes)
}

fn parse_page_section(
    section: &crate::rune_ast::Section,
    static_meshes: &HashMap<String, StaticMeshDefinition>,
    named_views: &HashMap<&str, &crate::rune_ast::Section>,
) -> Result<PageDefinition, ParseError> {
    let title = section
        .kv
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();

    let description = section
        .kv
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let style_refs = parse_style_refs(section, "style")?;

    let logic_ref = section
        .kv
        .get("logic")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let bindings = parse_bindings(section);
    let vectormetal = match section.kv.get("vectormetal") {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            return Err(ParseError(format!(
                "@Page/{}: vectormetal must be true or false",
                section.path[1]
            )))
        }
    };
    let static_mesh = section
        .kv
        .get("static_mesh")
        .map(|value| {
            let page = &section.path[1];
            let name = value.as_str().ok_or_else(|| {
                ParseError(format!(
                    "@Page/{page}: static_mesh must name an @StaticMesh section"
                ))
            })?;
            static_meshes.get(name).cloned().ok_or_else(|| {
                ParseError(format!("@Page/{page}: @StaticMesh/{name} is not defined"))
            })
        })
        .transpose()?;

    let view_tree = if let Some(source) = section.kv.get("__brace_view").and_then(Value::as_str) {
        if section.series.contains_key("view") || section.kv.contains_key("view") {
            return Err(ParseError(format!(
                "@Page/{} cannot mix view forms",
                section.path[1]
            )));
        }
        parse_brace_view(source, &bindings)?
    } else {
        match (section.series.get("view"), section.kv.get("view")) {
            (Some(_), Some(_)) => {
                return Err(ParseError(format!(
                    "@Page/{} cannot have both 'view:' and 'view = ...'",
                    section.path[1]
                )))
            }
            (Some(items), None) => parse_view_nodes(items, &bindings)?,
            (None, Some(value)) => {
                let name = value
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                    .ok_or_else(|| {
                        ParseError(format!(
                            "@Page/{}: view must name an @View",
                            section.path[1]
                        ))
                    })?;
                let view = named_views.get(name).ok_or_else(|| {
                    ParseError(format!(
                        "@Page/{}: @View/{} is not defined",
                        section.path[1], name
                    ))
                })?;
                let previous_source =
                    CURRENT_SOURCE_FILE.with(|source| source.replace(view.source_file.clone()));
                let parsed =
                    if let Some(source) = view.kv.get("__brace_view").and_then(Value::as_str) {
                        parse_brace_view(source, &bindings)
                    } else {
                        parse_view_nodes(&view.series["view"], &bindings)
                    };
                CURRENT_SOURCE_FILE.with(|source| *source.borrow_mut() = previous_source);
                parsed?
            }
            (None, None) => {
                return Err(ParseError("Page section missing 'view:' block".to_string()))
            }
        }
    };

    Ok(PageDefinition {
        title,
        description,
        style_refs,
        logic_ref,
        on_mount: section
            .kv
            .get("on_mount")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        vectormetal,
        static_mesh,
        state: parse_state_block(section),
        view_tree,
    })
}

/// Parse a `@Component/<name>` section.
fn parse_component_section(
    section: &crate::rune_ast::Section,
) -> Result<ComponentDefinition, ParseError> {
    // Parse optional `props: [name, other?, ...]` declaration.
    let props = if let Some(Value::List(items)) = section.kv.get("props") {
        let declarations: Vec<PropDeclaration> = items
            .iter()
            .filter_map(|v| {
                if let Value::String(s) = v {
                    let s = s.trim();
                    if s.is_empty() {
                        return None;
                    }
                    let (name, required) = if s.ends_with('?') {
                        (s[..s.len() - 1].to_string(), false)
                    } else {
                        (s.to_string(), true)
                    };
                    Some(PropDeclaration { name, required })
                } else {
                    None
                }
            })
            .collect();
        Some(declarations)
    } else {
        None
    };

    let bindings = parse_bindings(section);

    let view_tree = if let Some(source) = section.kv.get("__brace_view").and_then(Value::as_str) {
        if section.series.contains_key("view") {
            return Err(ParseError(
                "Component cannot mix brace and indented views".into(),
            ));
        }
        parse_brace_view(source, &bindings)?
    } else if let Some(view_items) = section.series.get("view") {
        parse_view_nodes(view_items, &bindings)?
    } else {
        return Err(ParseError(
            "Component section missing 'view:' block".to_string(),
        ));
    };

    Ok(ComponentDefinition {
        props,
        state: parse_state_block(section),
        view_tree,
    })
}

fn resolve_component_tree(
    component_name: &str,
    component_definitions: &HashMap<String, ComponentDefinition>,
    resolved_components: &mut HashMap<String, ComponentDefinition>,
    stack: &mut Vec<String>,
) -> Result<ViewNode, ParseError> {
    if let Some(component) = resolved_components.get(component_name) {
        return Ok(component.view_tree.clone());
    }

    if stack.iter().any(|name| name == component_name) {
        let mut cycle = stack.clone();
        cycle.push(component_name.to_string());
        return Err(ParseError(format!(
            "Recursive component reference detected: {}",
            cycle.join(" -> ")
        )));
    }

    let component = component_definitions
        .get(component_name)
        .ok_or_else(|| ParseError(format!("Unknown component reference: {}", component_name)))?;

    stack.push(component_name.to_string());
    let expanded = expand_component_refs_in_node(
        &component.view_tree,
        component_definitions,
        resolved_components,
        stack,
    )?;
    stack.pop();

    Ok(expanded)
}

fn expand_component_refs_in_node(
    node: &ViewNode,
    component_definitions: &HashMap<String, ComponentDefinition>,
    resolved_components: &mut HashMap<String, ComponentDefinition>,
    stack: &mut Vec<String>,
) -> Result<ViewNode, ParseError> {
    match node {
        ViewNode::Element {
            tag,
            classes,
            id,
            attrs,
            events,
            text,
            for_each,
            children,
        } => {
            let explicit_tag = tag.strip_prefix("Tag/");
            let explicit_component = tag.strip_prefix("Component/");
            let html_alias = format!("Html/{tag}");
            let html_exists = component_definitions.contains_key(&html_alias);
            if explicit_tag.is_none()
                && explicit_component.is_none()
                && html_exists
                && (component_definitions.contains_key(tag) || is_html_tag(tag))
            {
                return Err(ParseError(format!(
                    "Ambiguous '{tag}': use Html/{tag}, Component/{tag}, or Tag/{tag}"
                )));
            }
            let resolved_tag = if let Some(name) = explicit_component {
                if !component_definitions.contains_key(name) {
                    return Err(ParseError(format!("Unknown component reference: {name}")));
                }
                name
            } else if explicit_tag.is_none() && html_exists {
                html_alias.as_str()
            } else {
                tag.as_str()
            };
            if tag.starts_with("Html/") && !component_definitions.contains_key(tag) {
                return Err(ParseError(format!("Unknown HTML fragment: {tag}")));
            }
            if explicit_tag.is_none() && component_definitions.contains_key(resolved_tag) {
                let mut component_attrs = attrs.clone();
                if let Some(value) = component_attrs.remove("__rune_brace_text") {
                    if component_attrs.insert("text".into(), value).is_some() {
                        return Err(ParseError(format!(
                            "Duplicate text prop for component '{tag}'"
                        )));
                    }
                }
                if !classes.is_empty()
                    || id.is_some()
                    || !events.is_empty()
                    || text.is_some()
                    || !children.is_empty()
                {
                    return Err(ParseError(format!(
                        "Component invocation '{}' does not yet support classes, ids, events, text, or child content (use props instead)",
                        tag
                    )));
                }

                // Validate required props if the component declares a props list.
                if let Some(declared_props) = component_definitions
                    .get(resolved_tag)
                    .and_then(|c| c.props.as_ref())
                {
                    let mut missing: Vec<&str> = Vec::new();
                    for decl in declared_props {
                        if decl.required && !component_attrs.contains_key(&decl.name) {
                            missing.push(&decl.name);
                        }
                    }
                    if !missing.is_empty() {
                        return Err(ParseError(format!(
                            "Component '{}' is missing required prop(s): {}. Declare optional props with a trailing '?' in the component's `props:` list.",
                            resolved_tag,
                            missing.join(", ")
                        )));
                    }
                }

                let component_tree =
                    resolve_component_tree(tag, component_definitions, resolved_components, stack)?;

                // Wrap with ComponentScope if any props were passed
                let scoped_tree = if component_attrs.is_empty() {
                    component_tree
                } else {
                    ViewNode::ComponentScope {
                        props: component_attrs,
                        body: Box::new(component_tree),
                    }
                };

                if let Some(for_each) = for_each {
                    return Ok(ViewNode::Loop {
                        item_name: for_each.item_name.clone(),
                        index_name: for_each.index_name.clone(),
                        collection: for_each.collection.clone(),
                        body: vec![scoped_tree],
                    });
                }

                return Ok(scoped_tree);
            }

            let mut expanded_children = Vec::new();
            for child in children {
                expanded_children.push(expand_component_refs_in_node(
                    child,
                    component_definitions,
                    resolved_components,
                    stack,
                )?);
            }

            let mut element_attrs = attrs.clone();
            let brace_text = element_attrs.remove("__rune_brace_text");
            Ok(ViewNode::Element {
                tag: explicit_tag.unwrap_or(tag).to_string(),
                classes: classes.clone(),
                id: id.clone(),
                attrs: element_attrs,
                events: events.clone(),
                text: brace_text.or_else(|| text.clone()),
                for_each: for_each.clone(),
                children: expanded_children,
            })
        }
        ViewNode::Loop {
            item_name,
            index_name,
            collection,
            body,
        } => {
            let mut expanded_body = Vec::new();
            for child in body {
                expanded_body.push(expand_component_refs_in_node(
                    child,
                    component_definitions,
                    resolved_components,
                    stack,
                )?);
            }

            Ok(ViewNode::Loop {
                item_name: item_name.clone(),
                index_name: index_name.clone(),
                collection: collection.clone(),
                body: expanded_body,
            })
        }
        ViewNode::Conditional {
            condition,
            body,
            else_branches,
            else_body,
        } => {
            let mut expanded_body = Vec::new();
            for child in body {
                expanded_body.push(expand_component_refs_in_node(
                    child,
                    component_definitions,
                    resolved_components,
                    stack,
                )?);
            }
            let mut expanded_branches = Vec::new();
            for branch in else_branches {
                let mut b_body = Vec::new();
                for child in &branch.body {
                    b_body.push(expand_component_refs_in_node(
                        child,
                        component_definitions,
                        resolved_components,
                        stack,
                    )?);
                }
                expanded_branches.push(ViewConditionalBranch {
                    condition: branch.condition.clone(),
                    body: b_body,
                });
            }
            let mut expanded_else = Vec::new();
            for child in else_body {
                expanded_else.push(expand_component_refs_in_node(
                    child,
                    component_definitions,
                    resolved_components,
                    stack,
                )?);
            }

            Ok(ViewNode::Conditional {
                condition: condition.clone(),
                body: expanded_body,
                else_branches: expanded_branches,
                else_body: expanded_else,
            })
        }
        ViewNode::Match { expression, cases } => {
            let mut expanded_cases = Vec::new();
            for case in cases {
                let mut expanded_body = Vec::new();
                for child in &case.body {
                    expanded_body.push(expand_component_refs_in_node(
                        child,
                        component_definitions,
                        resolved_components,
                        stack,
                    )?);
                }
                expanded_cases.push(MatchCase {
                    matcher: case.matcher.clone(),
                    body: expanded_body,
                });
            }

            Ok(ViewNode::Match {
                expression: expression.clone(),
                cases: expanded_cases,
            })
        }
        ViewNode::Comment(text) => Ok(ViewNode::Comment(text.clone())),
        ViewNode::Text(text) => Ok(ViewNode::Text(text.clone())),
        ViewNode::ComponentScope { props, body } => {
            let expanded_body = expand_component_refs_in_node(
                body,
                component_definitions,
                resolved_components,
                stack,
            )?;
            Ok(ViewNode::ComponentScope {
                props: props.clone(),
                body: Box::new(expanded_body),
            })
        }
        ViewNode::MemoryBinding { var, key, body } => {
            let mut expanded_body = Vec::new();
            for child in body {
                expanded_body.push(expand_component_refs_in_node(
                    child,
                    component_definitions,
                    resolved_components,
                    stack,
                )?);
            }
            Ok(ViewNode::MemoryBinding {
                var: var.clone(),
                key: key.clone(),
                body: expanded_body,
            })
        }
        ViewNode::LazyRoute {
            route,
            chunk_url,
            fallback,
        } => Ok(ViewNode::LazyRoute {
            route: route.clone(),
            chunk_url: chunk_url.clone(),
            fallback: fallback.clone(),
        }),
    }
}

fn is_html_tag(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "address"
            | "area"
            | "article"
            | "aside"
            | "audio"
            | "b"
            | "base"
            | "bdi"
            | "bdo"
            | "blockquote"
            | "body"
            | "br"
            | "button"
            | "canvas"
            | "caption"
            | "cite"
            | "code"
            | "col"
            | "colgroup"
            | "data"
            | "datalist"
            | "dd"
            | "del"
            | "details"
            | "dfn"
            | "dialog"
            | "div"
            | "dl"
            | "dt"
            | "em"
            | "embed"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hgroup"
            | "hr"
            | "html"
            | "i"
            | "iframe"
            | "img"
            | "input"
            | "ins"
            | "kbd"
            | "label"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "map"
            | "mark"
            | "menu"
            | "meta"
            | "meter"
            | "nav"
            | "noscript"
            | "object"
            | "ol"
            | "optgroup"
            | "option"
            | "output"
            | "p"
            | "picture"
            | "pre"
            | "progress"
            | "q"
            | "rp"
            | "rt"
            | "ruby"
            | "s"
            | "samp"
            | "script"
            | "search"
            | "section"
            | "select"
            | "slot"
            | "small"
            | "source"
            | "span"
            | "strong"
            | "style"
            | "sub"
            | "summary"
            | "sup"
            | "table"
            | "tbody"
            | "td"
            | "template"
            | "textarea"
            | "tfoot"
            | "th"
            | "thead"
            | "time"
            | "title"
            | "tr"
            | "track"
            | "u"
            | "ul"
            | "var"
            | "video"
            | "wbr"
    )
}

struct HtmlSection<'a> {
    tag: &'a str,
    path: String,
    section: &'a crate::rune_ast::Section,
    header_loop: Option<String>,
}

fn parse_html_sections(doc: &RuneDocument) -> Result<HashMap<String, ViewNode>, ParseError> {
    let mut sections = Vec::new();
    let mut paths = std::collections::HashSet::new();
    for section in &doc.sections {
        let Some(kind) = section.path.first() else {
            continue;
        };
        let tag = if kind == "Html#text" {
            "#text"
        } else if let Some(tag) = kind.strip_prefix("Html<").and_then(|s| s.strip_suffix('>')) {
            tag
        } else if kind.starts_with("Html<") {
            return Err(ParseError(format!("Invalid @Html declaration '{kind}'")));
        } else {
            continue;
        };
        if tag != "#text"
            && (tag.is_empty()
                || !tag.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        {
            return Err(ParseError(format!("Invalid @Html tag '{tag}'")));
        }
        let rest = section.path[1..].join("/");
        let (path, header_loop) = match rest.split_once("<-") {
            Some((path, clause)) => (path.trim(), Some(clause.trim().to_string())),
            None => (rest.trim(), None),
        };
        if path.is_empty()
            || path.split('/').any(|part| {
                part.is_empty()
                    || !part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
        {
            return Err(ParseError(format!("Invalid @Html path '{path}'")));
        }
        if !paths.insert(path.to_string()) {
            return Err(ParseError(format!("Duplicate @Html path '{path}'")));
        }
        sections.push(HtmlSection {
            tag,
            path: path.into(),
            section,
            header_loop,
        });
    }
    for node in &sections {
        if let Some((parent, _)) = node.path.rsplit_once('/') {
            if !paths.contains(parent) {
                return Err(ParseError(format!(
                    "@Html/{} has missing parent '{parent}'",
                    node.path
                )));
            }
        }
    }
    fn build(path: &str, nodes: &[HtmlSection<'_>]) -> Result<ViewNode, ParseError> {
        let node = nodes
            .iter()
            .find(|node| node.path == path)
            .ok_or_else(|| ParseError(format!("Unknown @Html path '{path}'")))?;
        let mut props = HashMap::new();
        if let Some(lines) = node.section.series.get("__html_properties") {
            for line in lines {
                let raw = line
                    .as_str()
                    .ok_or_else(|| ParseError(format!("Invalid @Html property in {path}")))?;
                let (name, value) = raw
                    .split_once('=')
                    .ok_or_else(|| ParseError(format!("Invalid @Html property in {path}")))?;
                let name = name.trim();
                if props
                    .insert(name.to_string(), value.trim().to_string())
                    .is_some()
                {
                    return Err(ParseError(format!(
                        "Duplicate @Html property '{name}' in {path}"
                    )));
                }
            }
        }
        let mut children = Vec::new();
        let siblings: Vec<_> = nodes
            .iter()
            .filter(|child| {
                child
                    .path
                    .rsplit_once('/')
                    .is_some_and(|(parent, _)| parent == path)
            })
            .collect();
        let mut ordered = Vec::new();
        for (index, child) in siblings.iter().enumerate() {
            let order = child
                .section
                .series
                .get("__html_properties")
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find_map(|line| {
                    line.split_once('=')
                        .filter(|(key, _)| key.trim() == "order")
                        .map(|(_, value)| value.trim())
                });
            let order = match order {
                Some(value) => value.parse::<i64>().map_err(|_| {
                    ParseError(format!("@Html/{} order must be an integer", child.path))
                })?,
                None => (index + 1) as i64,
            };
            ordered.push((order, index, child.path.as_str()));
        }
        ordered.sort_by_key(|(order, index, _)| (*order, *index));
        for (_, _, child) in ordered {
            children.push(build(child, nodes)?);
        }
        let text_source = props.remove("text");
        let mut text = text_source
            .as_deref()
            .map(html_property_value)
            .transpose()?;
        if node.tag != "#text"
            && text_source.as_ref().is_some_and(|s| s.starts_with('"'))
            && text.as_ref().is_some_and(|s| s.contains('<'))
        {
            let markup = parse_html_inline_markup(text.take().unwrap().as_str())?;
            children.splice(0..0, markup);
        }
        let condition = props.remove("if");
        let body_loop = props.remove("each");
        props.remove("order");
        if body_loop.is_some() && node.header_loop.is_some() {
            return Err(ParseError(format!("@Html/{path}: use only one loop")));
        }
        let loop_clause = node.header_loop.as_ref().or(body_loop.as_ref());
        let mut result = if node.tag == "#text" {
            if !children.is_empty() || !props.is_empty() {
                return Err(ParseError(format!(
                    "@Html#text/{path} only accepts text, each, if and order"
                )));
            }
            ViewNode::Text(
                text.ok_or_else(|| ParseError(format!("@Html#text/{path} requires text")))?,
            )
        } else {
            let mut attrs = HashMap::new();
            let mut events = HashMap::new();
            if let Some(map) = props.remove("attrs") {
                for (name, value) in parse_property_map(&map)? {
                    if props.contains_key(&name) {
                        return Err(ParseError(format!(
                            "@Html/{path}: duplicate attribute '{name}'"
                        )));
                    }
                    if name.is_empty()
                        || !name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                        || name.to_ascii_lowercase().starts_with("on")
                        || matches!(name.as_str(), "rune-text" | "memo")
                    {
                        return Err(ParseError(format!(
                            "@Html/{path}: invalid attribute '{name}'"
                        )));
                    }
                    attrs.insert(name, html_property_value(&value)?);
                }
            }
            for (name, value) in props {
                if !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    || name.is_empty()
                {
                    return Err(ParseError(format!(
                        "@Html/{path}: invalid attribute '{name}'"
                    )));
                }
                if name == "click" || name == "change" || name.starts_with("on_") {
                    events.insert(
                        name.strip_prefix("on_").unwrap_or(&name).to_string(),
                        value.trim_matches('"').to_string(),
                    );
                } else {
                    let rendered = if name == "style" && value.starts_with('{') {
                        style_property_map(&value)?
                    } else {
                        html_property_value(&value)?
                    };
                    attrs.insert(name, rendered);
                }
            }
            ViewNode::Element {
                tag: format!("Tag/{}", node.tag),
                classes: vec![],
                id: None,
                attrs,
                events,
                text,
                for_each: None,
                children,
            }
        };
        if let Some(condition) = condition {
            if condition.trim().is_empty() {
                return Err(ParseError(format!("@Html/{path}: empty condition")));
            }
            result = ViewNode::Conditional {
                condition,
                body: vec![result],
                else_branches: vec![],
                else_body: vec![],
            };
        }
        if let Some(clause) = loop_clause {
            let clause = clause.trim();
            if clause.is_empty() {
                return Err(ParseError(format!("@Html/{path}: empty loop")));
            }
            let binding = if clause.contains(" in ") {
                parse_inline_loop_binding(clause)?
            } else {
                ForEachDefinition {
                    item_name: "it".into(),
                    index_name: None,
                    collection: clause.into(),
                }
            };
            result = ViewNode::Loop {
                item_name: binding.item_name,
                index_name: binding.index_name,
                collection: binding.collection,
                body: vec![result],
            };
        }
        Ok(result)
    }
    let mut result = HashMap::new();
    for node in &sections {
        result.insert(node.path.clone(), build(&node.path, &sections)?);
    }
    Ok(result)
}

fn parse_html_inline_markup(source: &str) -> Result<Vec<ViewNode>, ParseError> {
    use quick_xml::events::Event;
    let wrapped = format!("<rune-root>{source}</rune-root>");
    let mut reader = quick_xml::Reader::from_str(&wrapped);
    let mut stack: Vec<(String, HashMap<String, String>, Vec<ViewNode>)> = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|e| ParseError(format!("Invalid inline HTML: {e}")))?
        {
            Event::Start(start) => {
                let tag = String::from_utf8(start.name().as_ref().to_vec())
                    .map_err(|_| ParseError("Invalid inline HTML tag".into()))?;
                if !matches!(
                    tag.as_str(),
                    "rune-root"
                        | "a"
                        | "b"
                        | "em"
                        | "strong"
                        | "i"
                        | "span"
                        | "code"
                        | "small"
                        | "abbr"
                ) {
                    return Err(ParseError(format!(
                        "Unsupported inline HTML tag '{tag}'; use @Html child nodes"
                    )));
                }
                let mut attrs = HashMap::new();
                for attr in start.attributes() {
                    let attr = attr
                        .map_err(|e| ParseError(format!("Invalid inline HTML attribute: {e}")))?;
                    let name = String::from_utf8(attr.key.as_ref().to_vec())
                        .map_err(|_| ParseError("Invalid inline HTML attribute".into()))?;
                    let value = attr
                        .decode_and_unescape_value(reader.decoder())
                        .map_err(|e| ParseError(format!("Invalid inline HTML attribute: {e}")))?
                        .into_owned();
                    if value.contains('{')
                        || value.contains('}')
                        || name.to_ascii_lowercase().starts_with("on")
                    {
                        return Err(ParseError(
                            "Inline HTML does not support interpolation or event attributes".into(),
                        ));
                    }
                    attrs.insert(name, value);
                }
                stack.push((tag, attrs, Vec::new()));
            }
            Event::Text(text) => {
                let text = text
                    .decode()
                    .map_err(|e| ParseError(format!("Invalid inline HTML text: {e}")))?;
                let text = quick_xml::escape::unescape(&text)
                    .map_err(|e| ParseError(format!("Invalid inline HTML text: {e}")))?;
                stack
                    .last_mut()
                    .ok_or_else(|| ParseError("Invalid inline HTML".into()))?
                    .2
                    .push(ViewNode::Text(text.into_owned()));
            }
            Event::End(_) => {
                let (tag, attrs, children) = stack
                    .pop()
                    .ok_or_else(|| ParseError("Invalid inline HTML nesting".into()))?;
                if tag == "rune-root" {
                    return Ok(children);
                }
                let node = ViewNode::Element {
                    tag: format!("Tag/{tag}"),
                    classes: vec![],
                    id: None,
                    attrs,
                    events: HashMap::new(),
                    text: None,
                    for_each: None,
                    children,
                };
                stack
                    .last_mut()
                    .ok_or_else(|| ParseError("Invalid inline HTML nesting".into()))?
                    .2
                    .push(node);
            }
            Event::Eof => return Err(ParseError("Unclosed inline HTML".into())),
            _ => return Err(ParseError("Unsupported inline HTML content".into())),
        }
    }
}

fn html_property_value(value: &str) -> Result<String, ParseError> {
    if value.starts_with('"') {
        serde_json::from_str::<String>(value)
            .map_err(|e| ParseError(format!("Invalid quoted HTML property: {e}")))
    } else if value.trim().is_empty() {
        Err(ParseError("HTML property value cannot be empty".into()))
    } else {
        Ok(format!("{{{value}}}"))
    }
}

fn parse_property_map(source: &str) -> Result<HashMap<String, String>, ParseError> {
    let inner = source
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| ParseError("Expected an inline property map enclosed in braces".into()))?;
    let mut parser = BraceViewParser {
        chars: inner.chars().collect(),
        pos: 0,
    };
    let mut result = HashMap::new();
    loop {
        parser.skip_space();
        if parser.pos == parser.chars.len() {
            break;
        }
        let key = parser.read_until(&[':'])?;
        if parser.chars.get(parser.pos) != Some(&':') {
            return Err(ParseError("Expected ':' in property map".into()));
        }
        parser.pos += 1;
        let value = parser.read_until(&[','])?;
        let key = if key.starts_with('"') {
            serde_json::from_str::<String>(&key)
                .map_err(|e| ParseError(format!("Invalid property map key: {e}")))?
        } else {
            key
        };
        if key.is_empty() || value.is_empty() || result.insert(key.clone(), value).is_some() {
            return Err(ParseError(format!(
                "Invalid or duplicate property map entry '{key}'"
            )));
        }
        if parser.chars.get(parser.pos) == Some(&',') {
            parser.pos += 1;
        }
    }
    Ok(result)
}

fn style_property_map(source: &str) -> Result<String, ParseError> {
    let map = parse_property_map(source)?;
    let mut keys = map.keys().collect::<Vec<_>>();
    keys.sort();
    keys.into_iter()
        .map(|name| Ok(format!("{name}: {}", html_property_value(&map[name])?)))
        .collect::<Result<Vec<_>, ParseError>>()
        .map(|values| values.join("; "))
}

struct BraceViewParser {
    chars: Vec<char>,
    pos: usize,
}

impl BraceViewParser {
    fn skip_space(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn read_until(&mut self, stops: &[char]) -> Result<String, ParseError> {
        let mut result = String::new();
        let mut quote = None;
        let mut escaped = false;
        while let Some(&ch) = self.chars.get(self.pos) {
            if quote.is_none() && stops.contains(&ch) {
                break;
            }
            self.pos += 1;
            result.push(ch);
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && quote.is_some() {
                escaped = true;
                continue;
            }
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            }
        }
        if quote.is_some() {
            return Err(ParseError("Unclosed string in brace view".into()));
        }
        Ok(result.trim().to_string())
    }
}

fn parse_brace_view(
    source: &str,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    use crate::rune_ast::SourceStatement;
    fn convert(
        statement: &SourceStatement,
        bindings: &HashMap<String, String>,
    ) -> Result<ViewNode, ParseError> {
        match statement {
            SourceStatement::Arrow { left, right } => {
                let mut node = convert(left, bindings)?;
                if right.is_empty() {
                    return Err(ParseError("Brace loop is missing its collection".into()));
                }
                let binding = if right.contains(" in ") {
                    parse_inline_loop_binding(right)?
                } else {
                    ForEachDefinition {
                        item_name: "it".into(),
                        index_name: None,
                        collection: right.clone(),
                    }
                };
                if let ViewNode::Element { for_each, .. } = &mut node {
                    *for_each = Some(binding);
                    Ok(node)
                } else {
                    Err(ParseError("Brace loop requires an element".into()))
                }
            }
            SourceStatement::Text(text) => try_parse_element_from_string(text, bindings),
            SourceStatement::Assignment { .. } => Err(ParseError(
                "Brace property requires an enclosing element".into(),
            )),
            SourceStatement::Block { name, body } => {
                let parts = tokenize_element_line(name);
                for part in parts.iter().skip(1) {
                    if !part.starts_with(['.', '#', '{', '"', '\'']) {
                        if let Some((key, value)) = part.split_once('=') {
                            if key.is_empty() || value.is_empty() {
                                return Err(ParseError("Brace header attributes require name=value without spaces around '='".into()));
                            }
                        }
                    }
                }
                let (tag, classes, id, mut attrs, mut events, _) =
                    extract_element_parts(&parts, bindings)?;
                let mut children = Vec::new();
                for item in body {
                    if let SourceStatement::Assignment { name, value } = item {
                        if name.is_empty() || value.is_empty() {
                            return Err(ParseError(
                                "Brace property requires a name and value".into(),
                            ));
                        }
                        let literal = if name == "style" && value.starts_with('{') {
                            style_property_map(value)?
                        } else {
                            html_property_value(value)?
                        };
                        if name == "text" {
                            if attrs.insert("__rune_brace_text".into(), literal).is_some() {
                                return Err(ParseError("Duplicate text property".into()));
                            }
                        } else if name == "click" || name == "change" || name.starts_with("on") {
                            let event = name
                                .strip_prefix("on_")
                                .or_else(|| name.strip_prefix("on"))
                                .unwrap_or(name);
                            if events
                                .insert(event.to_string(), value.trim_matches('"').to_string())
                                .is_some()
                            {
                                return Err(ParseError(format!("Duplicate event '{name}'")));
                            }
                        } else if attrs.insert(name.clone(), literal).is_some() {
                            return Err(ParseError(format!("Duplicate attribute '{name}'")));
                        }
                    } else {
                        children.push(convert(item, bindings)?);
                    }
                }
                Ok(ViewNode::Element {
                    tag,
                    classes,
                    id,
                    attrs,
                    events,
                    text: None,
                    for_each: None,
                    children,
                })
            }
        }
    }
    let statement: SourceStatement = serde_json::from_str(source)
        .map_err(|error| ParseError(format!("Invalid brace tree: {error}")))?;
    let node = convert(&statement, bindings)?;
    if let ViewNode::Element {
        tag,
        children,
        attrs,
        events,
        text,
        for_each,
        classes,
        id,
    } = &node
    {
        if tag == "view" {
            if !attrs.is_empty()
                || !events.is_empty()
                || text.is_some()
                || for_each.is_some()
                || !classes.is_empty()
                || id.is_some()
            {
                return Err(ParseError("view { } cannot have properties".into()));
            }
            return if children.len() == 1 {
                Ok(children[0].clone())
            } else {
                Ok(ViewNode::Element {
                    tag: "div".into(),
                    classes: vec![],
                    id: None,
                    attrs: HashMap::new(),
                    events: HashMap::new(),
                    text: None,
                    for_each: None,
                    children: children.clone(),
                })
            };
        }
    }
    Ok(node)
}

/// Parse view nodes from a series list.
fn parse_view_nodes(
    items: &[Value],
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let children = extract_view_nodes(items, bindings)?;

    // If there's only one top-level child, return it directly
    if children.len() == 1 {
        Ok(children.into_iter().next().unwrap())
    } else {
        // Otherwise wrap in a div
        Ok(ViewNode::Element {
            tag: "div".to_string(),
            classes: vec![],
            id: None,
            attrs: HashMap::new(),
            events: HashMap::new(),
            text: None,
            for_each: None,
            children,
        })
    }
}

/// Extract a list of view nodes from a series.
fn extract_view_nodes(
    items: &[Value],
    bindings: &HashMap<String, String>,
) -> Result<Vec<ViewNode>, ParseError> {
    extract_view_nodes_from(items, 0, bindings)
}

fn extract_view_nodes_from(
    items: &[Value],
    start: usize,
    bindings: &HashMap<String, String>,
) -> Result<Vec<ViewNode>, ParseError> {
    let mut nodes = Vec::new();
    let mut i = start;
    while i < items.len() {
        let item = &items[i];
        match item {
            Value::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    i += 1;
                    continue;
                }

                // Skip comments - they start with #
                if trimmed.starts_with('#') {
                    let comment_text = trimmed[1..].trim().to_string();
                    nodes.push(ViewNode::Comment(comment_text));
                    i += 1;
                    continue;
                }

                // Skip control structure markers - they're handled as map keys
                if trimmed.starts_with("each ")
                    || trimmed.starts_with("for ")
                    || trimmed.starts_with("if ")
                {
                    i += 1;
                    continue;
                }

                // Detect `var = get-memory key` bindings
                if let Some(binding) = try_parse_memory_binding(trimmed) {
                    // Everything after this binding becomes its body
                    let body = extract_view_nodes_from(items, i + 1, bindings)?;
                    nodes.push(ViewNode::MemoryBinding {
                        var: binding.0,
                        key: binding.1,
                        body,
                    });
                    // Memory binding consumes all remaining siblings
                    return Ok(nodes);
                }

                // If the line is a bare quoted string, treat it as a text node directly
                if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
                    let inner = &trimmed[1..trimmed.len() - 1];
                    nodes.push(ViewNode::Text(inner.to_string()));
                // Try to parse as an element
                } else if let Ok(node) = try_parse_element_from_string(trimmed, bindings) {
                    nodes.push(node);
                } else {
                    // Fall back to text node
                    nodes.push(ViewNode::Text(s.clone()));
                }
                i += 1;
            }
            Value::Map(map) => {
                // Process each key-value pair in the map, attaching `else if:`/`elif:`/`else:`
                // directly onto an immediately preceding ViewNode::Conditional.
                for (key, values) in map {
                    let trimmed_k = key.trim();
                    if let Some(cond) = trimmed_k
                        .strip_prefix("else if ")
                        .or_else(|| trimmed_k.strip_prefix("elif "))
                    {
                        if let Some(ViewNode::Conditional { else_branches, .. }) = nodes.last_mut()
                        {
                            let body = extract_view_content(values, bindings)?;
                            else_branches.push(ViewConditionalBranch {
                                condition: cond.trim().to_string(),
                                body,
                            });
                            continue;
                        }
                    }
                    if trimmed_k == "else" {
                        if let Some(ViewNode::Conditional { else_body, .. }) = nodes.last_mut() {
                            let body = extract_view_content(values, bindings)?;
                            else_body.extend(body);
                            continue;
                        }
                    }
                    nodes.push(parse_view_element_or_control(key, values, bindings)?);
                }
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    Ok(nodes)
}

/// If `s` matches `<var> = get-memory <key>`, returns `Some((var, key))`.
fn try_parse_memory_binding(s: &str) -> Option<(String, String)> {
    // Split on " = get-memory " or " = memory.get "
    for sep in &[" = get-memory ", " = memory.get "] {
        if let Some(pos) = s.find(sep) {
            let var = s[..pos].trim().to_string();
            let key = s[pos + sep.len()..].trim().to_string();
            if !var.is_empty() && !key.is_empty() && !var.contains(' ') {
                return Some((var, key));
            }
        }
    }
    None
}

/// Try to parse an element from a string like "h1 "text content"" or "main .screen .active"
fn try_parse_element_from_string(
    s: &str,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let (element_source, for_each) = split_inline_loop_clause(s)?;
    let parts = tokenize_element_line(&element_source);
    if parts.is_empty() {
        return Err(ParseError("Empty element string".to_string()));
    }

    let (tag, classes, id, attrs, events, mut text_content) =
        extract_element_parts(&parts, bindings)?;

    if text_content.is_none() {
        if let Some(for_each) = &for_each {
            if looks_like_literal_collection(&for_each.collection) {
                text_content = Some(format!("{{{}}}", for_each.item_name));
            }
        }
    }

    Ok(ViewNode::Element {
        tag,
        classes,
        id,
        attrs,
        events,
        text: text_content,
        for_each,
        children: Vec::new(),
    })
}

/// Tokenize an element line into parts, handling quoted strings
fn tokenize_element_line(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut brace_depth = 0;
    let mut escape_next = false;

    for ch in s.chars() {
        if escape_next {
            current.push('\\');
            current.push(ch);
            escape_next = false;
        } else if ch == '\\' {
            escape_next = true;
        } else if ch == '"' {
            in_quotes = !in_quotes;
            current.push(ch);
        } else if ch == '{' && !in_quotes {
            brace_depth += 1;
            current.push(ch);
        } else if ch == '}' && !in_quotes {
            brace_depth -= 1;
            current.push(ch);
        } else if ch.is_whitespace() && !in_quotes && brace_depth <= 0 {
            if !current.is_empty() {
                tokens.push(current.clone());
                current.clear();
            }
        } else {
            current.push(ch);
        }
    }
    if escape_next {
        current.push('\\');
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Extract element parts from tokenized parts
fn extract_element_parts(
    parts: &[String],
    bindings: &HashMap<String, String>,
) -> Result<
    (
        String,
        Vec<String>,
        Option<String>,
        HashMap<String, String>,
        HashMap<String, String>,
        Option<String>,
    ),
    ParseError,
> {
    if parts.is_empty() {
        return Err(ParseError("No parts to parse".to_string()));
    }

    let tag = parts[0].clone();
    let mut classes = Vec::new();
    let mut id = None;
    let mut attrs = HashMap::new();
    let mut events = HashMap::new();
    let mut text_content = None;

    for part in &parts[1..] {
        if part.starts_with('"') && part.ends_with('"') {
            // Quoted text content
            text_content = Some(part[1..part.len() - 1].to_string());
        } else if part.starts_with('.') {
            // Class name
            classes.push(part[1..].to_string());
        } else if part.starts_with('{') && part.ends_with('}') && part.contains(" when ") {
            let inner = &part[1..part.len() - 1];
            if let Some(when_idx) = inner.find(" when ") {
                let selector = inner[..when_idx].trim();
                let expr = inner[when_idx + 6..].trim();
                let class_name = if selector.starts_with('.') {
                    &selector[1..]
                } else {
                    selector
                };
                if let Some(state_var) = bindings.get(selector) {
                    classes.push(format!(
                        "{{{} == {} ? '{}' : ''}}",
                        state_var, expr, class_name
                    ));
                    events.insert("click".to_string(), format!("{} = {}", state_var, expr));
                } else {
                    classes.push(format!("{{{} ? '{}' : ''}}", expr, class_name));
                }
            }
        } else if part.starts_with('#') {
            // ID
            id = Some(part[1..].to_string());
        } else if part.contains('=') {
            // Attribute or event
            if let Some(eq_idx) = part.find('=') {
                let name = &part[..eq_idx];
                let value = &part[eq_idx + 1..];

                // Remove quotes from value if present
                let value_unquoted = if (value.starts_with('"') && value.ends_with('"'))
                    || (value.starts_with('\'') && value.ends_with('\''))
                {
                    &value[1..value.len() - 1]
                } else {
                    value
                };

                if name.starts_with("on") || name == "click" || name == "change" {
                    // Strip "on_" or "on" prefix for event names
                    let event_name = if name.starts_with("on_") {
                        name[3..].to_string()
                    } else if name.starts_with("on")
                        && name.len() > 2
                        && !name[2..].starts_with('_')
                    {
                        // Handle onClicke style (camelCase without underscore)
                        name[2..].to_string()
                    } else {
                        name.to_string()
                    };
                    events.insert(event_name, value_unquoted.to_string());
                } else {
                    let mut final_value = value_unquoted.to_string();
                    if final_value.starts_with("{raw ") && final_value.ends_with('}') {
                        let rel_path = final_value[5..final_value.len() - 1].trim();

                        let source_file = CURRENT_SOURCE_FILE.with(|f| f.borrow().clone());
                        let base_dir = source_file
                            .and_then(|sf| {
                                std::path::Path::new(&sf).parent().map(|p| p.to_path_buf())
                            })
                            .unwrap_or_else(|| std::path::Path::new(".").to_path_buf());
                        let resolved_path = {
                            let exact_path = base_dir.join(rel_path);
                            if exact_path.exists() {
                                Some(exact_path)
                            } else {
                                let target_name = std::path::Path::new(rel_path)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(rel_path);
                                find_file_recursive(&base_dir, target_name)
                            }
                        };

                        if let Some(p) = resolved_path {
                            if let Ok(content) = std::fs::read_to_string(&p) {
                                let literal =
                                    content.replace('{', "\u{E000}").replace('}', "\u{E001}");
                                final_value = serde_json::to_string(&literal).unwrap();
                            }
                        }
                    }
                    attrs.insert(
                        name.to_string(),
                        resolve_preview_attribute(&resolve_sources_attribute(&final_value)?)?,
                    );
                }
            }
        }
    }

    Ok((tag, classes, id, attrs, events, text_content))
}

/// Parse a single view element or control structure from a key-value pair.
fn parse_view_element_or_control(
    key: &str,
    values: &Value,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let trimmed = key.trim();

    // Check for control structures first
    if trimmed.starts_with("each ") || trimmed.starts_with("for ") {
        return parse_loop_structure(trimmed, values, bindings);
    }
    if trimmed.starts_with("if ") {
        return parse_conditional_structure(trimmed, values, bindings);
    }
    if trimmed.starts_with("match ") {
        return parse_match_structure(trimmed, values, bindings);
    }

    // Otherwise parse as element
    let (tag, classes, id, mut attrs, mut events, for_each) =
        parse_element_signature(trimmed, bindings)?;

    // Support indented attributes at the beginning of the body
    let (body_attrs, body_events, remaining_values) = extract_indented_attributes(values)?;
    attrs.extend(body_attrs);
    events.extend(body_events);

    let children = extract_view_content(&remaining_values, bindings)?;

    // Only set text if there are no children and value is a simple string
    let mut text = if children.is_empty() {
        extract_first_string_value(&remaining_values)
    } else {
        None
    };

    if text.is_none() {
        if let Some(for_each) = &for_each {
            if looks_like_literal_collection(&for_each.collection) {
                text = Some(format!("{{{}}}", for_each.item_name));
            }
        }
    }

    Ok(ViewNode::Element {
        tag,
        classes,
        id,
        attrs,
        events,
        text,
        for_each,
        children,
    })
}

/// Parse element signature like "main .screen #app data-foo=bar event=handler"
fn parse_element_signature(
    sig: &str,
    bindings: &HashMap<String, String>,
) -> Result<
    (
        String,
        Vec<String>,
        Option<String>,
        HashMap<String, String>,
        HashMap<String, String>,
        Option<ForEachDefinition>,
    ),
    ParseError,
> {
    let (element_source, for_each) = split_inline_loop_clause(sig)?;
    let parts = tokenize_element_line(&element_source);
    let (tag, classes, id, attrs, events, _text) = extract_element_parts(&parts, bindings)?;
    Ok((tag, classes, id, attrs, events, for_each))
}

fn split_inline_loop_clause(s: &str) -> Result<(String, Option<ForEachDefinition>), ParseError> {
    let mut in_quotes = false;
    let chars: Vec<char> = s.chars().collect();

    for i in 0..chars.len().saturating_sub(1) {
        match chars[i] {
            '"' => in_quotes = !in_quotes,
            '<' if !in_quotes && chars[i + 1] == '-' => {
                let left = s[..i].trim().to_string();
                let right = s[i + 2..].trim();
                return Ok((left, Some(parse_inline_loop_binding(right)?)));
            }
            _ => {}
        }
    }

    Ok((s.trim().to_string(), None))
}

fn parse_inline_loop_binding(sig: &str) -> Result<ForEachDefinition, ParseError> {
    let trimmed = sig.trim();
    if let Some(in_pos) = trimmed.find(" in ") {
        let vars_part = trimmed[..in_pos].trim();
        let collection = trimmed[in_pos + 4..].trim().to_string();

        let vars_part = vars_part.trim_start_matches('(').trim_end_matches(')');
        let parts: Vec<String> = vars_part
            .split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();

        if parts.is_empty() {
            return Err(ParseError(
                "Inline loop missing iterator variables".to_string(),
            ));
        }

        return Ok(ForEachDefinition {
            item_name: parts[0].clone(),
            index_name: parts.get(1).cloned(),
            collection,
        });
    }

    Ok(ForEachDefinition {
        item_name: "item".to_string(),
        index_name: Some("index".to_string()),
        collection: trimmed.to_string(),
    })
}

fn looks_like_literal_collection(expr: &str) -> bool {
    let trimmed = expr.trim();
    trimmed.starts_with('[') && trimmed.ends_with(']')
}

/// Extract view nodes from a Value (usually a list of values under a map key).
fn extract_view_content(
    value: &Value,
    bindings: &HashMap<String, String>,
) -> Result<Vec<ViewNode>, ParseError> {
    match value {
        Value::List(items) => extract_view_nodes(items, bindings),
        Value::Map(map) => {
            let mut nodes = Vec::new();
            for (key, val) in map {
                nodes.push(parse_view_element_or_control(key, val, bindings)?);
            }
            Ok(nodes)
        }
        _ => Ok(Vec::new()),
    }
}

/// Extract the first string value from a Value.
fn extract_first_string_value(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::List(items) => {
            for item in items {
                if let Value::String(s) = item {
                    return Some(s.clone());
                }
            }
            None
        }
        _ => None,
    }
}

/// Parse a loop structure: "each item in collection" or "for item, index in collection"
fn parse_loop_structure(
    sig: &str,
    values: &Value,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let rest = if sig.starts_with("each ") {
        &sig[5..]
    } else if sig.starts_with("for ") {
        &sig[4..]
    } else {
        sig
    };

    // Expected format: "each item, index in collection" or "each item in collection"
    if let Some(in_pos) = rest.find(" in ") {
        let vars_part = &rest[..in_pos].trim();
        let collection = rest[in_pos + 4..].trim().to_string();

        // Parse variable names
        let parts: Vec<&str> = vars_part.split(',').map(|p| p.trim()).collect();
        if parts.is_empty() {
            return Err(ParseError("Loop missing variable names".to_string()));
        }
        let item_name = parts[0].to_string();
        let index_name = if parts.len() > 1 {
            Some(parts[1].to_string())
        } else {
            None
        };

        let body = extract_view_content(values, bindings)?;

        Ok(ViewNode::Loop {
            item_name,
            index_name,
            collection,
            body,
        })
    } else {
        Err(ParseError("Invalid loop syntax".to_string()))
    }
}

/// Parse a conditional structure: "if condition"
fn parse_conditional_structure(
    sig: &str,
    values: &Value,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let rest = if sig.starts_with("if ") {
        &sig[3..]
    } else {
        sig
    };

    let condition = rest.trim().to_string();
    let body = extract_view_content(values, bindings)?;

    Ok(ViewNode::Conditional {
        condition,
        body,
        else_branches: Vec::new(),
        else_body: Vec::new(),
    })
}

/// Parse a match structure: "match expression"
fn parse_match_structure(
    sig: &str,
    values: &Value,
    bindings: &HashMap<String, String>,
) -> Result<ViewNode, ParseError> {
    let expression = if sig.starts_with("match ") {
        sig[6..].trim().to_string()
    } else {
        sig.to_string()
    };

    let mut cases = Vec::new();
    match values {
        Value::List(items) => {
            for item in items {
                if let Value::String(s) = item {
                    if let Some(arrow_idx) = s.find("->") {
                        let matcher = s[..arrow_idx].trim().to_string();
                        let body_str = s[arrow_idx + 2..].trim();
                        let body_node = try_parse_element_from_string(body_str, bindings)?;
                        cases.push(MatchCase {
                            matcher,
                            body: vec![body_node],
                        });
                    }
                }
            }
        }
        Value::Map(map) => {
            for (key, val) in map {
                let mut matcher = key.trim().to_string();
                let mut inline_body = None;

                if let Some(arrow_idx) = matcher.find("->") {
                    let body_str = matcher[arrow_idx + 2..].trim().to_string();
                    matcher = matcher[..arrow_idx].trim().to_string();
                    if !body_str.is_empty() {
                        inline_body = Some(try_parse_element_from_string(&body_str, bindings)?);
                    }
                }

                let mut body = extract_view_content(val, bindings)?;
                if let Some(node) = inline_body {
                    body.insert(0, node);
                }

                cases.push(MatchCase { matcher, body });
            }
        }
        _ => {}
    }

    Ok(ViewNode::Match { expression, cases })
}

/// Parse a `style` field that accepts either a single style name (`style = app`)
/// or a list of style names (`style = ["base", "app"]` or `style = [base, app]`).
pub(super) fn parse_style_refs(
    section: &crate::rune_ast::Section,
    key: &str,
) -> Result<Vec<String>, ParseError> {
    let Some(value) = section.kv.get(key) else {
        return Ok(Vec::new());
    };
    let label = section.path.join("/");
    let invalid = || {
        ParseError(format!(
            "@{label} {key} must be a style name or list of style names"
        ))
    };
    let mut out = Vec::new();
    let mut push_unique = |name: &str| -> Result<(), ParseError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(invalid());
        }
        if !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_string());
        }
        Ok(())
    };
    match value {
        Value::List(items) => {
            for item in items {
                let text = item.as_str().ok_or_else(invalid)?;
                push_unique(text)?;
            }
        }
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.starts_with('[') {
                let json: serde_json::Value =
                    serde_json::from_str(trimmed).map_err(|_| invalid())?;
                let items = json.as_array().ok_or_else(invalid)?;
                for item in items {
                    let name = item.as_str().ok_or_else(invalid)?;
                    push_unique(name)?;
                }
            } else {
                push_unique(trimmed)?;
            }
        }
        _ => return Err(invalid()),
    }
    Ok(out)
}

/// Resolve `uses = ["library_style"]` on `@Style/<name>`: the used styles form the base
/// and the using style overrides them per token, preset and property.
fn apply_style_uses(
    doc: &RuneDocument,
    styles: &mut HashMap<String, StyleDefinition>,
) -> Result<(), ParseError> {
    let mut uses: HashMap<String, Vec<String>> = HashMap::new();
    for section in &doc.sections {
        if section.path.len() != 2 || section.path[0] != "Style" {
            continue;
        }
        let Some(value) = section.kv.get("uses") else {
            continue;
        };
        let invalid = || {
            ParseError(format!(
                "@Style/{} uses must be a list of style names",
                section.path[1]
            ))
        };
        let mut json = value.to_json();
        if let Some(text) = json.as_str() {
            json = serde_json::from_str(text).map_err(|_| invalid())?;
        }
        let items = json.as_array().ok_or_else(invalid)?;
        let entry = uses.entry(section.path[1].clone()).or_default();
        for item in items {
            let name = item
                .as_str()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .ok_or_else(invalid)?;
            if !entry.iter().any(|existing| existing == name) {
                entry.push(name.to_string());
            }
        }
    }
    fn resolve(
        name: &str,
        styles: &HashMap<String, StyleDefinition>,
        uses: &HashMap<String, Vec<String>>,
        stack: &mut Vec<String>,
        done: &mut HashMap<String, StyleDefinition>,
    ) -> Result<StyleDefinition, ParseError> {
        if let Some(style) = done.get(name) {
            return Ok(style.clone());
        }
        if stack.iter().any(|entry| entry == name) {
            return Err(ParseError(format!(
                "Style uses cycle: {} -> {name}",
                stack.join(" -> ")
            )));
        }
        let own = styles
            .get(name)
            .ok_or_else(|| ParseError(format!("Unknown style: {name}")))?
            .clone();
        stack.push(name.to_string());
        let mut merged = StyleDefinition::default();
        for used in uses.get(name).into_iter().flatten() {
            let base = resolve(used, styles, uses, stack, done).map_err(|e| {
                if e.0.starts_with("Unknown style:") {
                    ParseError(format!("@Style/{name} uses unknown style: {used}"))
                } else {
                    e
                }
            })?;
            merged.merge_from(&base);
        }
        stack.pop();
        merged.merge_from(&own);
        done.insert(name.to_string(), merged.clone());
        Ok(merged)
    }
    let mut done = HashMap::new();
    let names: Vec<String> = uses.keys().cloned().collect();
    for name in names {
        resolve(&name, styles, &uses, &mut Vec::new(), &mut done)?;
    }
    for (name, style) in done {
        if uses.contains_key(&name) {
            styles.insert(name, style);
        }
    }
    Ok(())
}

pub(crate) fn parse_style_section(
    section: &crate::rune_ast::Section,
) -> Result<StyleDefinition, ParseError> {
    let mut tokens = HashMap::new();
    let mut presets = HashMap::new();
    let mut rules = HashMap::new();

    // Parse tokens from the "tokens:" series
    if let Some(token_items) = section.series.get("tokens") {
        for item in token_items {
            if let Value::String(s) = item {
                if let Some((key, val)) = parse_kv_string(s) {
                    tokens.insert(key, val);
                }
            }
        }
    }

    // Parse presets from the "presets:" series
    if let Some(preset_items) = section.series.get("presets") {
        for item in preset_items {
            if let Value::Map(map) = item {
                for (preset_name, preset_body) in map {
                    let mut preset_props = HashMap::new();
                    if let Value::List(body_items) = preset_body {
                        for body_item in body_items {
                            if let Value::String(s) = body_item {
                                if let Some((k, v)) = parse_kv_string(s) {
                                    preset_props.insert(k, v);
                                }
                            }
                        }
                    }
                    presets.insert(preset_name.clone(), preset_props);
                }
            }
        }
    }

    // Parse rules from the "rules:" series
    if let Some(rule_items) = section.series.get("rules") {
        for item in rule_items {
            if let Value::Map(map) = item {
                for (selector, rule_body) in map {
                    let props = parse_style_properties(rule_body)?;
                    rules.insert(selector.clone(), props);
                }
            }
        }
    }

    let mut responsive = Vec::new();
    if let Some(items) = section.series.get("responsive") {
        for item in items {
            if let Value::Map(conditions) = item {
                for (condition, body) in conditions {
                    let mut responsive_rules = HashMap::new();
                    if let Value::List(selectors) = body {
                        for selector in selectors {
                            if let Value::Map(entries) = selector {
                                for (selector, properties) in entries {
                                    responsive_rules.insert(
                                        selector.clone(),
                                        parse_style_properties(properties)?,
                                    );
                                }
                            }
                        }
                    }
                    responsive.push(ResponsiveStyleRule {
                        condition: condition.clone(),
                        rules: responsive_rules,
                    });
                }
            }
        }
    }

    let mut fullscreen = HashMap::new();
    if let Some(items) = section.series.get("fullscreen") {
        for item in items {
            if let Value::Map(map) = item {
                for (selector, rule_body) in map {
                    let props = parse_style_properties(rule_body)?;
                    fullscreen.insert(selector.clone(), props);
                }
            }
        }
    }

    Ok(StyleDefinition {
        tokens,
        presets,
        rules,
        responsive,
        fullscreen,
    })
}

/// Helper to recursively parse style properties from a Value (String or Map).
fn parse_style_properties(body: &Value) -> Result<HashMap<String, String>, ParseError> {
    let mut props = HashMap::new();
    if let Value::List(items) = body {
        for item in items {
            match item {
                Value::String(s) => {
                    if let Some((k, v)) = parse_kv_string(s) {
                        props.insert(k, v);
                    }
                }
                Value::Map(map) => {
                    for (nested_selector, nested_body) in map {
                        // Store nested rules as special properties for the CSS compiler to flatten
                        // We use a prefix or a structured key if needed, but for now we can
                        // just pass the map as a JSON string or similar, or flatten later.
                        // Actually, let's keep it simple: the AST currently only supports String values.
                        // We'll update the AST to support nested structures.
                        let nested_props = parse_style_properties(nested_body)?;
                        let nested_json = serde_json::to_string(&nested_props)
                            .unwrap_or_else(|_| "{}".to_string());
                        props.insert(format!("nested:{}", nested_selector), nested_json);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(props)
}

fn action_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(name, "__proto__" | "prototype" | "constructor")
}

/// Attach standalone actions to existing logic definitions before host validation.
pub(crate) fn attach_action_sections(
    doc: &RuneDocument,
    logics: &mut HashMap<String, LogicDefinition>,
) -> Result<(), ParseError> {
    for section in doc
        .sections
        .iter()
        .filter(|section| section.path.first().is_some_and(|kind| kind == "Action"))
    {
        let label = format!("@{}", section.path.join("/"));
        let configured = match section.kv.get("logic") {
            None => None,
            Some(Value::String(name)) if action_identifier(name) => Some(name.as_str()),
            Some(_) => return Err(ParseError(format!("{label}: logic must be a name"))),
        };
        let (logic_name, action_name) = match section.path.as_slice() {
            [_, name] => (
                configured.ok_or_else(|| ParseError(format!("{label}: logic is required")))?,
                name.as_str(),
            ),
            [_, logic, name] => {
                if configured.is_some_and(|value| value != logic) {
                    return Err(ParseError(format!(
                        "{label}: logic does not match the qualified name"
                    )));
                }
                (logic.as_str(), name.as_str())
            }
            _ => {
                return Err(ParseError(format!(
                    "{label}: expected @Action/name or @Action/logic/name"
                )))
            }
        };
        if !action_identifier(logic_name) || !action_identifier(action_name) {
            return Err(ParseError(format!(
                "{label}: logic and action names must be identifiers"
            )));
        }
        for key in section.kv.keys() {
            if !matches!(key.as_str(), "logic" | "params") {
                return Err(ParseError(format!("{label}: unknown field {key}")));
            }
        }
        for key in section.series.keys() {
            if key != "run" {
                return Err(ParseError(format!("{label}: unknown block {key}")));
            }
        }
        if !section.records.is_empty() {
            return Err(ParseError(format!("{label}: records are not supported")));
        }
        let params = match section.kv.get("params") {
            None => Vec::new(),
            Some(Value::List(values)) => values
                .iter()
                .map(|value| {
                    value.as_str().map(str::to_string).ok_or_else(|| {
                        ParseError(format!("{label}: params must be a list of names"))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(Value::String(value)) if value.starts_with('[') && value.ends_with(']') => {
                let inner = &value[1..value.len() - 1];
                if inner.trim().is_empty() {
                    Vec::new()
                } else {
                    inner
                        .split(',')
                        .map(|name| {
                            let name = name.trim();
                            name.strip_prefix('"')
                                .and_then(|name| name.strip_suffix('"'))
                                .unwrap_or(name)
                                .to_string()
                        })
                        .collect()
                }
            }
            Some(_) => {
                return Err(ParseError(format!(
                    "{label}: params must be a list of names"
                )))
            }
        };
        let mut unique = std::collections::HashSet::new();
        if params
            .iter()
            .any(|name| !action_identifier(name) || !unique.insert(name))
        {
            return Err(ParseError(format!(
                "{label}: params must be unique identifiers"
            )));
        }
        let items = section
            .series
            .get("run")
            .ok_or_else(|| ParseError(format!("{label}: run: is required")))?;
        let steps = parse_action_steps(items)?;
        let logic = logics
            .get_mut(logic_name)
            .ok_or_else(|| ParseError(format!("{label}: unknown @Logic/{logic_name}")))?;
        if logic.actions.contains_key(action_name) {
            return Err(ParseError(format!(
                "{label}: duplicate action {action_name} in @Logic/{logic_name}"
            )));
        }
        logic.actions.insert(
            action_name.to_string(),
            ActionDefinition {
                params,
                steps,
                ..Default::default()
            },
        );
    }
    Ok(())
}

/// Parse a `@Logic/<name>` section.
pub(crate) fn parse_logic_section(
    section: &crate::rune_ast::Section,
) -> Result<LogicDefinition, ParseError> {
    let mut state = HashMap::new();
    let mut locals = HashMap::new();
    let mut derived = HashMap::new();
    let mut helpers = HashMap::new();
    let mut actions = HashMap::new();

    // Parse state from the "state:" series
    if let Some(state_items) = section.series.get("state") {
        // Group consecutive items by key until we hit the next key=value pair
        let mut i = 0;
        while i < state_items.len() {
            match &state_items[i] {
                Value::String(s) => {
                    let trimmed = s.trim();
                    if trimmed.starts_with('#') {
                        i += 1;
                        continue;
                    }
                    // Check if this line starts a key = value assignment
                    if let Some(eq_idx) = trimmed.find('=') {
                        let raw_key = trimmed[..eq_idx].trim();
                        let is_local = raw_key.starts_with("local ") || raw_key.starts_with("let ");
                        let key = if is_local {
                            if let Some(stripped) = raw_key.strip_prefix("local ") {
                                stripped.trim().to_string()
                            } else if let Some(stripped) = raw_key.strip_prefix("let ") {
                                stripped.trim().to_string()
                            } else {
                                raw_key.to_string()
                            }
                        } else {
                            raw_key.to_string()
                        };
                        let val_start = trimmed[eq_idx + 1..].trim();

                        // Collect all lines until the next key assignment or end
                        let mut value_lines = vec![val_start.to_string()];
                        let mut bracket_depth = crate::rune_parser::expression_depth(val_start);
                        i += 1;

                        while i < state_items.len() {
                            match &state_items[i] {
                                Value::String(next_s) => {
                                    let next_trimmed = next_s.trim();

                                    if next_trimmed.starts_with('#') {
                                        i += 1;
                                        continue;
                                    }

                                    // Stop if we hit another key = value while not inside brackets
                                    if bracket_depth <= 0
                                        && next_trimmed.contains('=')
                                        && !next_trimmed.starts_with('{')
                                        && !next_trimmed.starts_with('[')
                                    {
                                        break;
                                    }
                                    let delta = crate::rune_parser::expression_depth(next_trimmed);
                                    bracket_depth += delta;
                                    value_lines.push(next_s.clone());
                                    i += 1;
                                }
                                _ => {
                                    i += 1;
                                }
                            }
                        }

                        let full_value = value_lines.join("\n");
                        if is_local {
                            locals.insert(key, full_value);
                        } else {
                            state.insert(key, full_value);
                        }
                        continue;
                    }
                    i += 1;
                }
                _ => {
                    i += 1;
                }
            }
        }
    }

    // Parse derived values from the "derive:" series
    if let Some(derive_items) = section.series.get("derive") {
        for item in derive_items {
            match item {
                Value::Map(map) => {
                    for (signature, body) in map {
                        let (name, def) = parse_derived_definition(signature, body)?;
                        derived.insert(name, def);
                    }
                }
                Value::String(s) => {
                    if let Some((key, val)) = parse_kv_string(s) {
                        derived.insert(
                            key,
                            DerivedDefinition {
                                source: String::new(),
                                cases: vec![DerivedCase {
                                    matcher: "_".to_string(),
                                    value: val,
                                }],
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // Parse computed properties from the "computed:" series
    let mut computed = Vec::new();
    if let Some(comp_items) = section.series.get("computed") {
        for item in comp_items {
            if let Value::String(s) = item {
                let trimmed = s.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if let Some((key, expr)) = parse_kv_string(trimmed) {
                    if let Some(pos) = computed
                        .iter()
                        .position(|c: &ComputedDefinition| c.name == key)
                    {
                        computed[pos] = ComputedDefinition {
                            name: key,
                            expression: expr,
                        };
                    } else {
                        computed.push(ComputedDefinition {
                            name: key,
                            expression: expr,
                        });
                    }
                }
            }
        }
    }

    // Parse reactive watchers from "watch <key1>, <key2>" series
    let mut watchers = Vec::new();
    for (series_key, watch_items) in &section.series {
        if let Some(rest) = series_key.strip_prefix("watch ") {
            let targets: Vec<String> = rest
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !targets.is_empty() {
                let steps = parse_action_steps(watch_items)?;
                watchers.push(WatcherDefinition { targets, steps });
            }
        }
    }

    // Parse helper functions from "func <name>(...)" series
    for (series_key, helper_items) in &section.series {
        if series_key.starts_with("func ") {
            if let Some((helper_name, params)) = parse_callable_signature(series_key, "func ") {
                let body = helper_items
                    .iter()
                    .filter_map(|item| match item {
                        Value::String(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect();
                let steps = parse_action_steps(helper_items)?;

                helpers.insert(
                    helper_name,
                    HelperDefinition {
                        params,
                        body,
                        steps,
                        ..Default::default()
                    },
                );
            }
        }
    }

    // Parse actions from "action <name>(...)" series
    for (series_key, action_items) in &section.series {
        if series_key.starts_with("action ") {
            if let Some((action_name, params)) = parse_action_signature(series_key) {
                let steps = parse_action_steps(action_items)?;

                actions.insert(
                    action_name,
                    ActionDefinition {
                        params,
                        steps,
                        ..Default::default()
                    },
                );
            }
        }
    }

    // Parse timer/interval
    let timer = section
        .kv
        .get("timer")
        .or_else(|| section.kv.get("interval"))
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .or_else(|| {
            section
                .series
                .get("timer")
                .or_else(|| section.series.get("interval"))
                .and_then(|items| items.first())
                .and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    _ => None,
                })
        });

    // Parse keys mapping
    let mut keys = HashMap::new();
    if let Some(key_items) = section.series.get("keys") {
        for item in key_items {
            match item {
                Value::String(s) => {
                    let trimmed = s.trim();
                    if let Some((k, v)) = trimmed.split_once("->") {
                        keys.insert(k.trim().to_string(), v.trim().to_string());
                    } else if let Some((k, v)) = trimmed.split_once('=') {
                        keys.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
                Value::Map(map) => {
                    for (k, v) in map {
                        let val_str = match v {
                            Value::String(s) => s.clone(),
                            _ => format!("{:?}", v),
                        };
                        keys.insert(k.trim().to_string(), val_str.trim().to_string());
                    }
                }
                _ => {}
            }
        }
    }

    // Parse optional `aot = enabled | disabled` opt-out
    let aot_disabled = match section.kv.get("aot") {
        None => false,
        Some(Value::Bool(b)) => !*b,
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "disabled" | "false" | "off" | "no" => true,
            "enabled" | "true" | "on" | "yes" => false,
            other => {
                return Err(ParseError(format!(
                    "Invalid @Logic aot value '{other}' (expected enabled or disabled)"
                )));
            }
        },
        Some(_) => {
            return Err(ParseError(
                "Invalid @Logic aot value (expected enabled or disabled)".into(),
            ));
        }
    };

    Ok(LogicDefinition {
        state,
        style_refs: Vec::new(),
        locals,
        derived,
        computed,
        watchers,
        helpers,
        actions,
        timer,
        keys,
        aot_disabled,
    })
}

fn parse_derived_definition(
    signature: &str,
    body: &Value,
) -> Result<(String, DerivedDefinition), ParseError> {
    let trimmed = signature.trim();
    let (name, source) = if let Some(from_pos) = trimmed.find(" from ") {
        (
            trimmed[..from_pos].trim().to_string(),
            trimmed[from_pos + 6..].trim().to_string(),
        )
    } else {
        return Err(ParseError(format!(
            "Invalid derive signature: {}",
            signature
        )));
    };

    let mut cases = Vec::new();
    if let Value::List(items) = body {
        for item in items {
            if let Value::String(line) = item {
                if let Some((matcher, value)) = parse_then_clause(line) {
                    cases.push(DerivedCase { matcher, value });
                }
            }
        }
    }

    Ok((name, DerivedDefinition { source, cases }))
}

fn parse_then_clause(s: &str) -> Option<(String, String)> {
    let parts: Vec<_> = s.splitn(2, " then ").collect();
    if parts.len() != 2 {
        return None;
    }

    Some((parts[0].trim().to_string(), parts[1].trim().to_string()))
}

fn parse_action_steps(items: &[Value]) -> Result<Vec<ActionStep>, ParseError> {
    let mut steps = Vec::new();

    for item in items {
        match item {
            Value::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                steps.push(ActionStep::Statement(
                    s.lines().map(str::trim).collect::<Vec<_>>().join(" "),
                ));
            }
            Value::Map(map) => {
                for (key, value) in map {
                    let trimmed = key.trim();
                    if trimmed.starts_with("if ") {
                        let condition = trimmed.strip_prefix("if ").unwrap_or(trimmed).trim();
                        let nested_steps = match value {
                            Value::List(nested) => parse_action_steps(nested)?,
                            _ => Vec::new(),
                        };
                        steps.push(ActionStep::Conditional {
                            condition: condition.to_string(),
                            steps: nested_steps,
                            else_branches: Vec::new(),
                            else_steps: Vec::new(),
                        });
                    } else if let Some(cond) = trimmed
                        .strip_prefix("else if ")
                        .or_else(|| trimmed.strip_prefix("elif "))
                    {
                        let nested_steps = match value {
                            Value::List(nested) => parse_action_steps(nested)?,
                            _ => Vec::new(),
                        };
                        if let Some(ActionStep::Conditional { else_branches, .. }) =
                            steps.last_mut()
                        {
                            else_branches.push(ActionConditionalBranch {
                                condition: cond.trim().to_string(),
                                steps: nested_steps,
                            });
                        } else {
                            steps.push(ActionStep::Conditional {
                                condition: cond.trim().to_string(),
                                steps: nested_steps,
                                else_branches: Vec::new(),
                                else_steps: Vec::new(),
                            });
                        }
                    } else if trimmed == "else" {
                        let nested_steps = match value {
                            Value::List(nested) => parse_action_steps(nested)?,
                            _ => Vec::new(),
                        };
                        if let Some(ActionStep::Conditional { else_steps, .. }) = steps.last_mut() {
                            else_steps.extend(nested_steps);
                        }
                    } else if trimmed.starts_with("match ") || trimmed.starts_with("switch ") {
                        let expr = if let Some(e) = trimmed.strip_prefix("match ") {
                            e.trim()
                        } else {
                            trimmed.strip_prefix("switch ").unwrap_or(trimmed).trim()
                        };
                        let cases = parse_action_match_cases(value)?;
                        steps.push(ActionStep::Match {
                            expression: expr.to_string(),
                            cases,
                        });
                    } else if trimmed.starts_with("for ") {
                        let loop_sig = trimmed.strip_prefix("for ").unwrap_or(trimmed).trim();
                        if let Some(in_pos) = loop_sig.find(" in ") {
                            let vars_part = &loop_sig[..in_pos].trim();
                            let collection = loop_sig[in_pos + 4..].trim().to_string();

                            let parts: Vec<&str> = vars_part.split(',').map(|p| p.trim()).collect();
                            if parts.is_empty() {
                                return Err(ParseError("Loop missing variable names".to_string()));
                            }
                            let item_name = parts[0].to_string();
                            let index_name = if parts.len() > 1 {
                                Some(parts[1].to_string())
                            } else {
                                None
                            };

                            let nested_steps = match value {
                                Value::List(nested) => parse_action_steps(nested)?,
                                _ => Vec::new(),
                            };

                            steps.push(ActionStep::ForLoop {
                                item_name,
                                index_name,
                                collection,
                                steps: nested_steps,
                            });
                        } else {
                            return Err(ParseError(format!(
                                "Invalid for loop signature in action: {}",
                                key
                            )));
                        }
                    } else {
                        // Default to conditional for helper calls or bare conditions
                        let condition = trimmed.strip_prefix("if ").unwrap_or(trimmed).trim();
                        let nested_steps = match value {
                            Value::List(nested) => parse_action_steps(nested)?,
                            _ => Vec::new(),
                        };
                        steps.push(ActionStep::Conditional {
                            condition: condition.to_string(),
                            steps: nested_steps,
                            else_branches: Vec::new(),
                            else_steps: Vec::new(),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    Ok(steps)
}

fn parse_action_match_cases(val: &Value) -> Result<Vec<ActionMatchCase>, ParseError> {
    let mut cases = Vec::new();
    match val {
        Value::List(list) => {
            for item in list {
                if let Value::Map(m) = item {
                    for (pat, steps_val) in m {
                        let steps = match steps_val {
                            Value::List(l) => parse_action_steps(l)?,
                            _ => Vec::new(),
                        };
                        cases.push(ActionMatchCase {
                            pattern: pat.trim().to_string(),
                            steps,
                        });
                    }
                }
            }
        }
        Value::Map(m) => {
            for (pat, steps_val) in m {
                let steps = match steps_val {
                    Value::List(l) => parse_action_steps(l)?,
                    _ => Vec::new(),
                };
                cases.push(ActionMatchCase {
                    pattern: pat.trim().to_string(),
                    steps,
                });
            }
        }
        _ => {}
    }
    Ok(cases)
}

/// Parse a key-value string like "key = value"
fn parse_kv_string(s: &str) -> Option<(String, String)> {
    let s = s.trim();
    let parts: Vec<_> = s.splitn(2, '=').collect();
    if parts.len() == 2 {
        let key = parts[0].trim().to_string();
        let mut value = parts[1].trim().to_string();

        // Remove surrounding quotes from value if present
        if (value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\''))
        {
            value = value[1..value.len() - 1].to_string();
        }

        Some((key, value))
    } else {
        None
    }
}

/// Parse an action signature like "action play(index)" to extract name and params.
fn parse_action_signature(sig: &str) -> Option<(String, Vec<String>)> {
    if let Some(parsed) = parse_callable_signature(sig, "action ") {
        return Some(parsed);
    }

    if !sig.starts_with("action ") {
        return None;
    }

    let rest = sig[7..].trim();
    if rest.is_empty() {
        None
    } else {
        Some((rest.to_string(), Vec::new()))
    }
}

fn parse_callable_signature(sig: &str, prefix: &str) -> Option<(String, Vec<String>)> {
    if !sig.starts_with(prefix) {
        return None;
    }

    let rest = &sig[prefix.len()..].trim();
    if let Some(paren_idx) = rest.find('(') {
        let name = rest[..paren_idx].trim().to_string();
        let params_str = rest[paren_idx + 1..].trim_end_matches(')').trim();

        let params = params_str
            .split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();

        Some((name, params))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    #[test]
    fn comments_between_if_else_if_and_else_preserve_conditional_chain() {
        let src = r#"
@Page/demo
logic = game
view:
    p "Hello"

@Logic/game
state:
    out = 0
action pick(mode):
    if mode == "a":
        out = 1
    # comment before else if
    else if mode == "b":
        out = 2
    # comment before else
    else:
        out = 3
"#;
        let doc = parse_rune(src).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "demo").unwrap();
        let steps = &frontend.logic_definitions["game"].actions["pick"].steps;
        assert_eq!(steps.len(), 1);
        match &steps[0] {
            ActionStep::Conditional {
                condition,
                else_branches,
                else_steps,
                ..
            } => {
                assert_eq!(condition, "mode == \"a\"");
                assert_eq!(else_branches.len(), 1);
                assert_eq!(else_branches[0].condition, "mode == \"b\"");
                assert_eq!(else_steps.len(), 1);
            }
            other => panic!("expected Conditional, got {other:?}"),
        }
    }

    #[test]
    fn standalone_actions_accept_both_forms_and_reject_conflicts() {
        let base = "@Page/demo\nlogic = game\nview:\n    p \"Hello\"\n@Logic/game\nstate:\n    n = 0\naction reset:\n    n = 0\n";
        let actions = "@Action/add\nlogic = game\nparams = [a,b]\nrun:\n    n += a + b\n@Action/game/pause\nrun:\n    n = 1\n";
        let doc = parse_rune(&format!("{base}{actions}")).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "demo").unwrap();
        let actions = &frontend.logic_definitions["game"].actions;
        assert_eq!(actions["add"].params, ["a", "b"]);
        assert!(actions.contains_key("reset"));
        assert!(actions.contains_key("pause"));
        for invalid in [
            "@Action/reset\nlogic = game\nrun:\n    n = 1\n",
            "@Action/game/reset\nrun:\n    n = 1\n",
            "@Action/game/other\nlogic = missing\nrun:\n    n = 1\n",
            "@Action/other\nlogic = missing\nrun:\n    n = 1\n",
            "@Action/other\nlogic = game\nparams = [a,a]\nrun:\n    n = 1\n",
            "@Action/other\nlogic = game\nparams = [a,,b]\nrun:\n    n = 1\n",
            "@Action/other\nlogic = game\n",
            "@Action/other\nlogic = game\nextra = 1\nrun:\n    n = 1\n",
        ] {
            let doc = parse_rune(&format!("{base}{invalid}")).unwrap();
            assert!(parse_rune_web_frontend(&doc, "demo").is_err(), "{invalid}");
        }
    }

    #[test]
    fn standalone_action_body_matches_inline_nested_and_multiline_logic() {
        let body =
            "    if a > 0 &&\n        b > 0:\n        n += a + b\n    else:\n        n = 0\n";
        let prefix =
            "@Page/demo\nlogic = game\nview:\n    p \"Hello\"\n@Logic/game\nstate:\n    n = 0\n";
        let inline = parse_rune(&format!("{prefix}action add(a,b):\n{body}")).unwrap();
        let standalone = parse_rune(&format!(
            "{prefix}@Action/game/add\nparams = [\"a\", \"b\"]\nrun:\n{body}"
        ))
        .unwrap();
        let inline = parse_rune_web_frontend(&inline, "demo").unwrap();
        let standalone = parse_rune_web_frontend(&standalone, "demo").unwrap();
        assert_eq!(
            serde_json::to_value(&inline.logic_definitions["game"].actions["add"]).unwrap(),
            serde_json::to_value(&standalone.logic_definitions["game"].actions["add"]).unwrap()
        );
    }

    #[test]
    fn brace_view_root_can_have_an_interpolated_class() {
        let source = "@Page/home\nview = home\n@View/home\ndiv .item-{status} {\n p { text = \"Ready\" }\n}\n";
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let data = serde_json::json!({"status": "active"});
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            data.as_object().unwrap(),
            &serde_json::Map::new(),
        );
        assert!(html.contains("class=\"item-active\""), "{html}");
        assert!(html.contains("<p>Ready</p>"), "{html}");
    }

    #[test]
    fn brace_headers_keep_attributes_on_roots_and_nested_elements() {
        let source = r#"
@Page/home
view = home
@View/home
div class="greeting" data-title="Hello: {name}" {
    p data-name={name} { text = "Welcome" }
}
"#;
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let data = serde_json::json!({"name": "Rune"});
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            data.as_object().unwrap(),
            &serde_json::Map::new(),
        );
        assert!(html.contains("class=\"greeting\""), "{html}");
        assert!(html.contains("data-title=\"Hello: Rune\""), "{html}");
        assert!(html.contains("data-name=\"Rune\""), "{html}");
        assert!(html.contains(">Welcome</p>"), "{html}");
        for header in [
            "div class = \"greeting\"",
            "div class= \"greeting\"",
            "div class =\"greeting\"",
        ] {
            let source = format!("@Page/home\nview = home\n@View/home\n{header} {{\n p {{ text = \"Welcome\" }}\n}}\n");
            let doc = parse_rune(&source).unwrap();
            let error = parse_rune_web_frontend(&doc, "home")
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("without spaces around '='"),
                "{header}: {error}"
            );
        }
    }

    #[test]
    fn brace_views_and_html_paths_render_with_loops_and_props() {
        let source = r#"
@Page/home
view = showcase
@View/showcase
main {
    h1 { text = "Cards" }
    Card {
        text = it.text
    } <- cards
    Html/example
}
@Component/Card
props: [text]
view {
    article {
        p { text = text }
    }
}
@Html<section>/example
@Html<h2>/example/heading
text = "Hello {name}"
@Html<p>/example/second
order = 1
text = "Second"
@Html#text/example/heading/tail
text = "!"
"#;
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let data = serde_json::json!({"cards": [{"text": "One"}, {"text": "Two"}], "name": "Rune"});
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            data.as_object().unwrap(),
            &serde_json::Map::new(),
        );
        assert!(
            html.contains("<article><p>One</p></article><article><p>Two</p></article>"),
            "{html}"
        );
        assert!(
            html.contains("<section><h2>Hello Rune!</h2><p>Second</p></section>"),
            "{html}"
        );
    }

    #[test]
    fn html_paths_reject_missing_parents_and_missing_references() {
        for (extra, expected) in [
            (
                "@Html<p>/missing/child\ntext = \"hello\"\n",
                "missing parent",
            ),
            (
                "@Html<p>/example\ntext = \"<a href=\\\"{url}\\\">hello</a>\"\n",
                "interpolation or event attributes",
            ),
        ] {
            let source = format!("@Page/home\nview:\n    p \"hello\"\n{extra}");
            let error = parse_rune_web_frontend(&parse_rune(&source).unwrap(), "home")
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
        }
        let source = "@Page/home\nview:\n    Html/missing\n";
        let error = parse_rune_web_frontend(&parse_rune(source).unwrap(), "home")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Unknown HTML fragment"), "{error}");
    }

    #[test]
    fn html_order_aliases_and_escaping_are_explicit() {
        let source = r#"
@Page/home
view:
    main:
        Html/example
@Html<div>/example
@Html<p>/example/first
order = 3
text = "First"
@Html<p>/example/second
text = "Hello <strong>{name}</strong>"
@Html#text/example/third
text = "Third"
"#;
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let data = serde_json::json!({"name": "<img src=x onerror=alert(1)>"});
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            data.as_object().unwrap(),
            &serde_json::Map::new(),
        );
        assert!(
            html.contains(
                "<p>Hello <strong>&lt;img src=x onerror=alert(1)&gt;</strong></p><p>First</p>Third"
            ),
            "{html}"
        );

        let ambiguous = "@Page/home\nview:\n    div\n@Html<span>/div\ntext = \"fragment\"\n";
        let error = parse_rune_web_frontend(&parse_rune(ambiguous).unwrap(), "home")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Ambiguous 'div'"), "{error}");
        let explicit = "@Page/home\nview:\n    Tag/div:\n        Html/div\n@Html<span>/div\ntext = \"fragment\"\n";
        let frontend = parse_rune_web_frontend(&parse_rune(explicit).unwrap(), "home").unwrap();
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            &serde_json::Map::new(),
            &serde_json::Map::new(),
        );
        assert!(html.contains("<div><span>fragment</span></div>"), "{html}");
    }

    #[test]
    fn brace_and_html_style_maps_and_subtree_references() {
        let source = r#"
@Page/home
view:
    main:
        Html/example/heading
        Html/example
@Html<section>/example
@Html<h2>/example/heading
text = "Hello"
style = {color: "red", font-size: "2rem"}
attrs = {"data-kind": "heading"}
"#;
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            &serde_json::Map::new(),
            &serde_json::Map::new(),
        );
        assert_eq!(html.matches("<h2 ").count(), 2, "{html}");
        assert_eq!(
            html.matches("style=\"color: red; font-size: 2rem\"")
                .count(),
            2,
            "{html}"
        );
        assert_eq!(html.matches("data-kind=\"heading\"").count(), 2, "{html}");
        let brace = "@Page/home\nview {\n    p {\n        text = \"Styled\"\n        style = {color: \"red\", font-size: \"2rem\"}\n    }\n}\n";
        let frontend = parse_rune_web_frontend(&parse_rune(brace).unwrap(), "home").unwrap();
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            &serde_json::Map::new(),
            &serde_json::Map::new(),
        );
        assert!(
            html.contains("style=\"color: red; font-size: 2rem\""),
            "{html}"
        );
    }

    #[test]
    fn direct_named_view_with_interpolated_class_is_not_a_brace_tree() {
        let source = "@Page/home\nview = home\n@View/home\ndiv .{active ? 'selected' : ''}:\n    p \"Hello\"\n";
        let doc = parse_rune(source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let data = serde_json::json!({"active": true});
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            data.as_object().unwrap(),
            &serde_json::Map::new(),
        );
        assert!(html.contains("<p>Hello</p>"), "{html}");
    }

    #[test]
    fn named_view_is_shared_by_pages_and_uses_page_scope() {
        let doc = parse_rune(
            r#"
@Page/first
view = shared
@Page/second
view = shared
@View/shared
view:
    main:
        h1 "{title}"
        for card in cards:
            Card text="{card.text}"
@Component/Card
props: [text]
view:
    p "{text}"
"#,
        )
        .unwrap();
        let frontend = parse_rune_web_frontend(&doc, "first").unwrap();
        for (page, title) in [("first", "First"), ("second", "Second")] {
            let data =
                serde_json::json!({"title": title, "cards": [{"text": "One"}, {"text": "Two"}]});
            let rendered = super::super::render_view_node(
                &frontend.page_views[page].view_tree,
                data.as_object().unwrap(),
                &serde_json::Map::new(),
            );
            assert!(
                rendered.contains(&format!("<h1>{title}</h1>")),
                "{rendered}"
            );
            assert!(rendered.contains("<p>One</p>"), "{rendered}");
            assert!(rendered.contains("<p>Two</p>"), "{rendered}");
        }
    }

    #[test]
    fn named_view_reports_invalid_references_and_declarations() {
        for (source, expected) in [
            ("@Page/home\nview = missing\n", "@View/missing is not defined"),
            ("@Page/home\nview = shared\n@View/shared\n", "missing a view tree"),
            ("@Page/home\nview = shared\nview:\n    p \"inline\"\n@View/shared\nview:\n    p \"named\"\n", "cannot have both"),
            ("@Page/home\nview = shared\n@View/shared\nprops: [name]\nview:\n    p \"hello\"\n", "accepts only a view tree"),
            ("@Page/home\nview = shared\n@View/shared\nview:\n    p \"one\"\n@View/shared\nview:\n    p \"two\"\n", "Duplicate @View/shared"),
            ("@Page/home\nview:\n    p \"hello\"\n@View/a/b\nview:\n    p \"no\"\n", "@View requires a single name"),
        ] {
            let doc = parse_rune(source).unwrap();
            let error = parse_rune_web_frontend(&doc, "home").unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn named_view_direct_tree_matches_explicit_view_block() {
        let direct = r#"@Page/home
view = shared
@View/shared
# Root nodes stay in source order.
h1 "Welcome {name}"
main:
    for card in cards:
        Card text="{card.text}"
@Component/Card
props: [text]
view:
    p "{text}"
"#;
        let explicit = r#"@Page/home
view = shared
@View/shared
view:
    h1 "Welcome {name}"
    main:
        for card in cards:
            Card text="{card.text}"
@Component/Card
props: [text]
view:
    p "{text}"
"#;
        let data = serde_json::json!({"name": "Rune", "cards": [{"text": "One"}, {"text": "Two"}]});
        let render = |source| {
            let doc = parse_rune(source).unwrap();
            let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
            super::super::render_view_node(
                &frontend.page_views["home"].view_tree,
                data.as_object().unwrap(),
                &serde_json::Map::new(),
            )
        };
        let html = render(direct);
        assert_eq!(html, render(explicit));
        assert!(
            html.contains("<h1>Welcome Rune</h1><main><p>One</p><p>Two</p></main>"),
            "{html}"
        );
        let doc = parse_rune("@Page/home\nview = shared\n@View/shared\nmain:\n    p \"hello\"\nview:\n    p \"again\"\n").unwrap();
        let error = parse_rune_web_frontend(&doc, "home")
            .unwrap_err()
            .to_string();
        assert!(error.contains("cannot mix"), "{error}");
        let commented = "@Page/home\nview = shared\n@View/shared\nmain:\n    # between children\n    p \"hello\"\n    # another child comment\n    p \"world\"\n";
        let doc = parse_rune(commented).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        let html = super::super::render_view_node(
            &frontend.page_views["home"].view_tree,
            &serde_json::Map::new(),
            &serde_json::Map::new(),
        );
        assert!(
            html.contains(
                "<!-- between children --><p>hello</p><!-- another child comment --><p>world</p>"
            ),
            "{html}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn named_view_resolves_sources_relative_to_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let parts = dir.path().join("parts");
        std::fs::create_dir(&parts).unwrap();
        std::fs::write(parts.join("snippet.rune"), "@Value\nmessage = hello\n").unwrap();
        let mut doc = parse_rune(
            r#"
@Page/home
view = shared
@View/shared
view:
    Example files="{sources snippet.rune}"
@Component/Example
props: [files]
view:
    pre "{files}"
"#,
        )
        .unwrap();
        doc.sections
            .iter_mut()
            .find(|section| section.path == ["View", "shared"])
            .unwrap()
            .source_file = Some(parts.join("view.rune").to_string_lossy().into_owned());
        let frontend = parse_rune_web_frontend(&doc, "home").unwrap();
        match &frontend.page_views["home"].view_tree {
            ViewNode::ComponentScope { props, .. } => {
                assert!(props["files"].contains("snippet.rune"));
                assert!(props["files"].contains("message = hello"));
            }
            other => panic!("expected component scope, got {other:?}"),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn named_view_duplicates_are_rejected_during_import_loading() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app.rune");
        let shared = dir.path().join("shared.rune");
        std::fs::write(&shared, "@View/shared\nview:\n    p \"one\"\n").unwrap();
        std::fs::write(&app, "import \"shared.rune\"\n@Page/home\nview = shared\n@View/shared\nview:\n    p \"two\"\n").unwrap();
        let doc = crate::rune_parser::load_rune_document_from_path(&app).unwrap();
        let error = parse_rune_web_frontend(&doc, "home")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Duplicate @View/shared"), "{error}");
        assert!(
            error.contains("app.rune") && error.contains("shared.rune"),
            "{error}"
        );

        std::fs::write(&app, "@Page/home\nview = shared\n@View/shared\nview:\n    p \"one\"\n@View/shared\nview:\n    p \"two\"\n").unwrap();
        let doc = crate::rune_parser::load_rune_document_from_path(&app).unwrap();
        let error = parse_rune_web_frontend(&doc, "home")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Duplicate @View/shared"), "{error}");
    }

    #[test]
    fn server_only_serializes_loop_scope_for_event_handlers() {
        let document = parse_rune(
            r#"
@Page/demo
state:
    items = ["Example"]
view:
    for item in items:
        p "{item}"
        button click="select(item)" "Select"
"#,
        )
        .unwrap();
        let frontend = parse_rune_web_frontend(&document, "demo").unwrap();
        let html = super::super::render_frontend_shell(
            &frontend,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        let markup = html.split("<script>").next().unwrap();
        assert!(markup.contains("<p>Example</p>"));
        assert!(markup.contains(r#"<button data-rune-scope="{&quot;item&quot;:&quot;Example&quot;}" data-on-click="select(item)">Select</button>"#));
        assert_eq!(markup.matches("data-rune-scope=").count(), 1);
    }

    #[test]
    fn compiles_real_web_previews_and_rejects_preview_cycles() {
        let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/games/rune-web/tic_tac_toe/tic_tac_toe.rune");
        let url = resolve_preview_attribute(&format!("{{preview {}}}", example.display())).unwrap();
        let html = crate::util::base64::decode_standard(
            url.strip_prefix("data:text/html;base64,").unwrap(),
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains("Tic Tac Toe"));
        assert!(html.contains("actionDefinitions:"));
        assert!(html.contains("\"play\""));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cycle.rune");
        std::fs::write(&path, "@Frontend\ntype = rune-web\npage = cycle\n\n@Page/cycle\nview:\n    iframe .preview:\n        src = {preview cycle.rune}\n").unwrap();
        let result = resolve_preview_attribute(&format!("{{preview {}}}", path.display()));
        assert!(matches!(result, Err(error) if error.0.contains("Circular Rune preview")));
        assert!(PREVIEW_STACK.with(|stack| stack.borrow().is_empty()));
    }

    #[test]
    fn source_bundles_follow_recursive_imports_and_preserve_exact_text() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("parts/nested")).unwrap();
        let code = "@Component/Greeting\nview:\n    h1 \"Hello {name}\\n\"\n";
        std::fs::write(
            root.join("entry.rune"),
            "import \"parts\"\n@Page/demo\nview:\n    Greeting\n",
        )
        .unwrap();
        std::fs::write(root.join("parts/nested/component.rune"), code).unwrap();
        std::fs::write(root.join("parts/empty.rune"), "").unwrap();
        std::fs::write(root.join("parts/ignored.txt"), "ignored").unwrap();
        std::fs::write(root.join("unrelated.rune"), "@App\nname = unrelated").unwrap();
        let host = root.join("host.rune");
        for attribute in [
            "files=\"{sources entry.rune}\"",
            ":\n        files = {sources entry.rune}",
        ] {
            std::fs::write(&host, format!("@Page/demo\nview:\n    Explorer {}\n\n@Component/Explorer\nprops: [files]\nview:\n    for file in files:\n        pre \"{{file.code}}\"\n", attribute)).unwrap();
            let doc = crate::rune_parser::load_rune_document_from_path(&host).unwrap();
            let frontend = parse_rune_web_frontend(&doc, "demo").unwrap();
            let ViewNode::ComponentScope { props, .. } = &frontend.page_views["demo"].view_tree
            else {
                panic!("expected component")
            };
            let files: serde_json::Value = serde_json::from_str(&props["files"]).unwrap();
            assert_eq!(files.as_array().unwrap().len(), 3);
            assert_eq!(files[0]["path"], "entry.rune");
            assert_eq!(files[2]["path"], "parts/nested/component.rune");
            assert_eq!(
                files[2]["code"],
                code.replace('{', "\u{E000}").replace('}', "\u{E001}")
            );
            let html = super::super::render_frontend_shell(
                &frontend,
                "demo",
                None,
                None,
                &serde_json::Map::new(),
                None,
                None,
                None,
            );
            assert!(html.contains(&super::super::html_escape(code)));
        }
        assert!(resolve_sources_attribute("{sources missing.rune}").is_err());
    }

    #[test]
    fn raw_source_props_keep_quotes_newlines_and_placeholders_in_server_rendering() {
        let dir = tempfile::tempdir().unwrap();
        let source = "@Page/demo\n# user's code\\n\nview:\n    h1 \"Count: {count}\"\n";
        std::fs::write(dir.path().join("source.rune"), source).unwrap();
        let host = dir.path().join("host.rune");
        std::fs::write(&host, "@Page/demo\nview:\n    Source code=\"{raw source.rune}\"\n\n@Component/Source\nprops: [code]\nview:\n    pre \"{code}\"\n").unwrap();
        let doc = crate::rune_parser::load_rune_document_from_path(&host).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "demo").unwrap();
        let html = super::super::render_frontend_shell(
            &frontend,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains(&super::super::html_escape(source)));
    }

    #[test]
    fn web_llm_section_is_optional_validated_and_emitted_for_the_browser() {
        let page = "@Page/demo\nview:\n    p \"Hi\"\n";
        let none = parse_rune_web_frontend(&parse_rune(page).unwrap(), "demo").unwrap();
        assert!(none.web_llm.is_null());
        let html = super::super::render_frontend_shell(
            &none,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains("webLlm: null"));

        let source =
            format!("@WebLLM\nmodel = Qwen2.5-1.5B-Instruct-q4f16_1-MLC\nsize_mb = 1000\n\n{page}");
        let frontend = parse_rune_web_frontend(&parse_rune(&source).unwrap(), "demo").unwrap();
        assert_eq!(
            frontend.web_llm["model"],
            "Qwen2.5-1.5B-Instruct-q4f16_1-MLC"
        );
        assert_eq!(frontend.web_llm["size_mb"], 1000.0);
        let html = super::super::render_frontend_shell(
            &frontend,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains(
            "webLlm: {\"model\":\"Qwen2.5-1.5B-Instruct-q4f16_1-MLC\",\"size_mb\":1000.0}"
        ));

        for (bad, message) in [
            (
                "@WebLLM\nmodule_url = http://example.com/x.js\n",
                "must use https",
            ),
            ("@WebLLM\nsize_mb = 0\n", "positive number"),
            ("@WebLLM\nmodle = x\n", "Unknown @WebLLM setting"),
        ] {
            let error =
                parse_rune_web_frontend(&parse_rune(&format!("{bad}\n{page}")).unwrap(), "demo")
                    .unwrap_err();
            assert!(error.to_string().contains(message), "{bad}: {error}");
        }
    }

    #[test]
    fn styles_compose_with_uses_and_the_user_overrides_tokens_and_properties() {
        let source = "@Style/lib\ntokens:\n    accent = red\n    gap = 1px\nrules:\n    .box:\n        color = {accent}\n        padding = {gap}\n\n@Style/app\nuses = [\"lib\"]\ntokens:\n    accent = blue\nrules:\n    .box:\n        padding = 9px\n\n@Page/demo\nstyle = app\nview:\n    p \"Hi\"\n";
        let frontend = parse_rune_web_frontend(&parse_rune(source).unwrap(), "demo").unwrap();
        let app = &frontend.style_definitions["app"];
        assert_eq!(app.tokens["accent"], "blue");
        assert_eq!(app.tokens["gap"], "1px");
        assert_eq!(app.rules[".box"]["color"], "{accent}");
        assert_eq!(app.rules[".box"]["padding"], "9px");
        assert_eq!(frontend.style_definitions["lib"].tokens["accent"], "red");

        for (bad, message) in [
            (
                "@Style/a\nuses = [\"b\"]\n@Style/b\nuses = [\"a\"]\n",
                "cycle",
            ),
            ("@Style/a\nuses = [\"missing\"]\n", "unknown style: missing"),
            ("@Style/a\nuses = nope\n", "list of style names"),
        ] {
            let error = parse_rune_web_frontend(
                &parse_rune(&format!("{bad}@Page/demo\nview:\n    p \"Hi\"\n")).unwrap(),
                "demo",
            )
            .unwrap_err();
            assert!(error.to_string().contains(message), "{bad}: {error}");
        }
    }

    #[test]
    fn page_accepts_multiple_styles_in_cascade_order() {
        let source = r#"@Style/base
tokens:
    accent = red
    gap = 4px
rules:
    .box:
        color = {accent}
        padding = {gap}

@Style/theme
tokens:
    accent = blue
rules:
    .box:
        padding = 12px

@Page/demo
style = ["base", "theme"]
view:
    p .box "Hi"
"#;
        let frontend = parse_rune_web_frontend(&parse_rune(source).unwrap(), "demo").unwrap();
        assert_eq!(
            frontend.page_views["demo"].style_refs,
            vec!["base", "theme"]
        );
        let html = super::super::render_frontend_shell(
            &frontend,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains("--accent: blue;"), "{html}");
        assert!(html.contains("--gap: 4px;"), "{html}");
        assert!(html.contains("padding: 12px;"), "{html}");
        assert!(!html.contains("--accent: red;"), "{html}");

        let invalid = "@Page/demo\nstyle = [123]\nview:\n    p \"Hi\"\n";
        let error = parse_rune_web_frontend(&parse_rune(invalid).unwrap(), "demo").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("style name or list of style names"),
            "{error}"
        );
    }

    #[test]
    fn midi_controller_section_is_optional_validated_and_emitted_for_the_browser() {
        let page = "@Page/demo\nview:\n    p \"Hi\"\n";
        let none = parse_rune_web_frontend(&parse_rune(page).unwrap(), "demo").unwrap();
        assert!(none.midi_controller.is_null());
        let html = super::super::render_frontend_shell(
            &none,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains("midiController: null"));

        let source = format!("@MidiController\nchannel = 2\nsysex = false\n\n{page}");
        let frontend = parse_rune_web_frontend(&parse_rune(&source).unwrap(), "demo").unwrap();
        assert_eq!(frontend.midi_controller["channel"], 2);
        assert_eq!(frontend.midi_controller["sysex"], false);
        let html = super::super::render_frontend_shell(
            &frontend,
            "demo",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(html.contains("midiController: {\"channel\":2,\"sysex\":false}"));

        for (bad, message) in [
            ("@MidiController\nchannel = 17\n", "1..16"),
            ("@MidiController\nsysex = maybe\n", "true or false"),
            (
                "@MidiController\nport = 1\n",
                "Unknown @MidiController setting",
            ),
        ] {
            let error =
                parse_rune_web_frontend(&parse_rune(&format!("{bad}\n{page}")).unwrap(), "demo")
                    .unwrap_err();
            assert!(error.to_string().contains(message), "{bad}: {error}");
        }
    }

    #[test]
    fn validates_page_on_mount_action() {
        let valid = parse_rune("@Page/demo\nlogic = demo\non_mount = ready\nview:\n    p \"Hi\"\n@Logic/demo\naction ready():\n    log \"ready\"\n").unwrap();
        let frontend = parse_rune_web_frontend(&valid, "demo").unwrap();
        assert_eq!(
            frontend.page_views["demo"].on_mount.as_deref(),
            Some("ready")
        );
        let invalid = parse_rune("@Page/demo\non_mount = missing\nview:\n    p \"Hi\"\n").unwrap();
        let error = parse_rune_web_frontend(&invalid, "demo").unwrap_err();
        assert!(error
            .to_string()
            .contains("on_mount action 'missing' is not defined"));
    }

    #[test]
    fn validates_page_vectormetal_flag() {
        let source = "@Page/demo\nvectormetal = true\nview:\n    p \"Hi\"\n";
        let loader = include_str!("../../../runtime/vectormetal-graphics/web-loader.js");
        assert!(!loader.to_ascii_lowercase().contains("</script"));
        for (setting, enabled) in [
            ("vectormetal = true\n", true),
            ("vectormetal = false\n", false),
            ("", false),
        ] {
            let doc = parse_rune(&source.replace("vectormetal = true\n", setting)).unwrap();
            let frontend = parse_rune_web_frontend(&doc, "demo").unwrap();
            assert_eq!(frontend.page_views["demo"].vectormetal, enabled);
            for runtime_url in [None, Some("/runtime.js")] {
                let html = super::super::render_frontend_shell(
                    &frontend,
                    "demo",
                    None,
                    None,
                    &serde_json::Map::new(),
                    None,
                    None,
                    runtime_url,
                );
                assert_eq!(html.contains(loader), enabled);
            }
        }
        for value in ["maybe", "1", "\"true\""] {
            let doc = parse_rune(&source.replace("true", value)).unwrap();
            let error = parse_rune_web_frontend(&doc, "demo").unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("vectormetal must be true or false"),
                "{error}"
            );
        }
    }

    #[test]
    fn resolves_static_mesh_for_the_bound_page_and_validates_callbacks() {
        let example = include_str!("../../../examples/rune-web/staticmesh.rune");
        let source = example
            .replace("import \"parts/staticmesh-style.rune\"\n", "")
            .replace(
                "stun_servers: []",
                "stun_servers: [stun:stun.example.com:3478]",
            );
        let doc = parse_rune(&source).unwrap();
        let frontend = parse_rune_web_frontend(&doc, "exchange").unwrap();
        let mesh = frontend.page_views["exchange"]
            .static_mesh
            .as_ref()
            .unwrap();
        assert_eq!(mesh.stun_servers, ["stun:stun.example.com:3478"]);
        assert_eq!(mesh.on_message.as_deref(), Some("receiveMessage"));

        let unresolved =
            parse_rune(&source.replace("static_mesh = peer", "static_mesh = missing")).unwrap();
        assert!(parse_rune_web_frontend(&unresolved, "exchange")
            .unwrap_err()
            .0
            .contains("@StaticMesh/missing"));

        let invalid =
            parse_rune(&source.replace("on_message = receiveMessage", "on_message = missing"))
                .unwrap();
        assert!(parse_rune_web_frontend(&invalid, "exchange")
            .unwrap_err()
            .0
            .contains("on_message action 'missing'"));
    }

    #[test]
    fn parses_inline_element_loop_binding() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/demo
view:
    div:
        button .cell data-index=index click=play(index) "{cell}" <- (cell, index) in board
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "demo").expect("expected frontend parse");
        let page = frontend.page_views.get("demo").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Element { for_each, text, .. } => {
                    let binding = for_each.as_ref().expect("expected loop binding");
                    assert_eq!(binding.item_name, "cell");
                    assert_eq!(binding.index_name.as_deref(), Some("index"));
                    assert_eq!(binding.collection, "board");
                    assert_eq!(text.as_deref(), Some("{cell}"));
                }
                _ => panic!("expected child element"),
            },
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn parses_derive_blocks_and_nested_action_steps() {
        let doc = parse_rune(
            r#"#!RUNE

@Logic/game
state:
    winner = ""
    turn = X
func win(board, player):
    return board.[0] == player or board.[1] == player
derive:
    status_text from winner:
        "" then "Turn: {turn}"
        X then "Winner: X"
action play(index):
    stop when winner != ""
    win board turn:
        turn = X
"#,
        )
        .expect("expected parse to succeed");

        let section = doc
            .sections
            .iter()
            .find(|section| section.path == vec!["Logic".to_string(), "game".to_string()])
            .expect("logic section should exist");
        let logic = parse_logic_section(section).expect("logic should parse");
        let derived = logic
            .derived
            .get("status_text")
            .expect("derived value should exist");
        let helper = logic.helpers.get("win").expect("helper should exist");

        assert_eq!(derived.source, "winner");
        assert_eq!(derived.cases.len(), 2);
        assert_eq!(helper.params, vec!["board", "player"]);
        assert_eq!(
            helper.body[0],
            "return board.[0] == player or board.[1] == player"
        );

        let action = logic.actions.get("play").expect("action should exist");
        assert!(matches!(action.steps[0], ActionStep::Statement(_)));
        assert!(matches!(action.steps[1], ActionStep::Conditional { .. }));
    }

    #[test]
    fn parses_zero_arg_actions_with_and_without_parentheses() {
        let doc = parse_rune(
            r#"#!RUNE

@Logic/game
action reset:
    winner = ""
action replay():
    winner = X
"#,
        )
        .expect("expected parse to succeed");

        let section = doc
            .sections
            .iter()
            .find(|section| section.path == vec!["Logic".to_string(), "game".to_string()])
            .expect("logic section should exist");
        let logic = parse_logic_section(section).expect("logic should parse");

        let reset = logic
            .actions
            .get("reset")
            .expect("reset action should exist");
        let replay = logic
            .actions
            .get("replay")
            .expect("replay action should exist");

        assert!(reset.params.is_empty());
        assert!(replay.params.is_empty());
        assert_eq!(reset.steps.len(), 1);
        assert_eq!(replay.steps.len(), 1);
    }

    #[test]
    fn preserves_escaped_sequences_in_view_text_tokens() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/demo
view:
    pre:
        code .language-rune "line 1\nline 2 \"quoted\" \{literal\}"
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "demo").expect("expected frontend parse");
        let page = frontend.page_views.get("demo").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { tag, children, .. } => {
                assert_eq!(tag, "pre");
                match &children[0] {
                    ViewNode::Element { tag, text, .. } => {
                        assert_eq!(tag, "code");
                        assert_eq!(
                            text.as_deref(),
                            Some("line 1\\nline 2 \\\"quoted\\\" \\{literal\\}")
                        );
                    }
                    _ => panic!("expected code element"),
                }
            }
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn expands_component_references_inside_pages() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/HeroBanner
view:
    section .hero:
        h1 "Learn Vectrune"

@Page/home
view:
    main:
        HeroBanner
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Element {
                    tag,
                    classes,
                    children,
                    ..
                } => {
                    assert_eq!(tag, "section");
                    assert_eq!(classes, &vec!["hero".to_string()]);
                    assert!(matches!(children[0], ViewNode::Element { .. }));
                }
                _ => panic!("expected expanded component element"),
            },
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn expands_component_references_with_inline_loop_bindings() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/ScoreBadge
view:
    span .score "{cell}"

@Page/home
view:
    div:
        ScoreBadge <- (cell, index) in board
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Loop {
                    item_name,
                    index_name,
                    collection,
                    body,
                } => {
                    assert_eq!(item_name, "cell");
                    assert_eq!(index_name.as_deref(), Some("index"));
                    assert_eq!(collection, "board");
                    match &body[0] {
                        ViewNode::Element { tag, text, .. } => {
                            assert_eq!(tag, "span");
                            assert_eq!(text.as_deref(), Some("{cell}"));
                        }
                        _ => panic!("expected expanded component body"),
                    }
                }
                _ => panic!("expected loop produced from component invocation"),
            },
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn rejects_recursive_component_references() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/A
view:
    B

@Component/B
view:
    A

@Page/home
view:
    A
"#,
        )
        .expect("expected parse to succeed");

        let err =
            parse_rune_web_frontend(&doc, "home").expect_err("expected recursive component error");
        assert!(err
            .to_string()
            .contains("Recursive component reference detected"));
    }

    #[test]
    fn expands_component_with_props_into_component_scope_node() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/HeroBanner
view:
    section .hero:
        h1 "{title}"

@Page/home
view:
    main:
        HeroBanner title="Learn Vectrune"
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        // main > ComponentScope > section.hero > h1
        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::ComponentScope { props, body } => {
                    assert_eq!(
                        props.get("title").map(|s| s.as_str()),
                        Some("Learn Vectrune")
                    );
                    match body.as_ref() {
                        ViewNode::Element { tag, classes, .. } => {
                            assert_eq!(tag, "section");
                            assert_eq!(classes, &vec!["hero".to_string()]);
                        }
                        _ => panic!("expected section element inside ComponentScope"),
                    }
                }
                _ => panic!("expected ComponentScope from component invocation with props"),
            },
            _ => panic!("expected root main element"),
        }
    }

    #[test]
    fn component_without_props_expands_directly_without_scope_wrapper() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/Footer
view:
    footer .site-footer:
        p "bottom"

@Page/home
view:
    main:
        Footer
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Element { tag, .. } => assert_eq!(tag, "footer"),
                _ => panic!("expected footer element — no scope wrapper for zero-prop component"),
            },
            _ => panic!("expected root main element"),
        }
    }

    #[test]
    fn parses_sound_and_music_sections() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/home
view:
    main:
        p "Game"

@Sound/laser
wave = sawtooth
freq = 880 -> 110
duration = 120ms
attack = 60ms
volume = 0.25

@Sound/explosion
wave = noise
filter = lowpass 800 -> 60
duration = 350ms
volume = 0.45

@Music/chiptune
type = 8bit
tempo = 144
loop = true
volume = 0.18
lead = E4:8 D#4:8 E4:8 B3:8
bass = A2:4 E2:4
drums = kick:4 snare:4
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");

        let laser = frontend.sounds.get("laser").expect("laser sound exists");
        assert_eq!(laser.wave, "sawtooth");
        assert_eq!(laser.freq_start, Some(880.0));
        assert_eq!(laser.freq_end, Some(110.0));
        assert_eq!(laser.duration, 0.12);
        assert_eq!(laser.attack, Some(0.06));
        assert_eq!(laser.volume, 0.25);

        let explosion = frontend
            .sounds
            .get("explosion")
            .expect("explosion sound exists");
        assert_eq!(explosion.wave, "noise");
        assert_eq!(explosion.duration, 0.35);
        let filter = explosion.filter.as_ref().expect("filter exists");
        assert_eq!(filter.filter_type, "lowpass");
        assert_eq!(filter.start_freq, 800.0);
        assert_eq!(filter.end_freq, 60.0);

        let music = frontend
            .music
            .get("chiptune")
            .expect("chiptune music exists");
        assert_eq!(music.music_type, "8bit");
        assert_eq!(music.tempo, 144.0);
        assert_eq!(music.loop_track, true);
        assert_eq!(music.volume, 0.18);
        assert_eq!(music.lead.as_deref(), Some("E4:8 D#4:8 E4:8 B3:8"));
        assert_eq!(music.bass.as_deref(), Some("A2:4 E2:4"));
        assert_eq!(music.drums.as_deref(), Some("kick:4 snare:4"));
    }

    #[test]
    fn parses_music_with_multiline_bars_and_comments() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/home
view:
    main:
        p "Score"

@Music/boss
tempo = 150
lead:
    E4:8 D#4:8 E4:8 B3:8 D4:8 C4:8 A3:4   # Bar 1: Intro hook
    E4:8 D#4:8 E4:8 B3:8 D4:8 C4:8 A3:4   # Bar 2: Repeat
bass:
    A2:4 E2:4 A2:4 E2:4                   # Bar 1
    A2:4 E2:4 A2:4 E2:4                   # Bar 2
drums:
    kick:4 snare:4 kick:4 snare:4         # Bar 1
    kick:8 hihat:8 snare:4 kick:4 snare:4 # Bar 2
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let boss = frontend.music.get("boss").expect("boss music exists");
        assert_eq!(boss.tempo, 150.0);
        assert_eq!(
            boss.lead.as_deref(),
            Some("E4:8 D#4:8 E4:8 B3:8 D4:8 C4:8 A3:4 | E4:8 D#4:8 E4:8 B3:8 D4:8 C4:8 A3:4")
        );
        assert_eq!(
            boss.bass.as_deref(),
            Some("A2:4 E2:4 A2:4 E2:4 | A2:4 E2:4 A2:4 E2:4")
        );
    }

    #[test]
    fn parses_music_with_time_signature_and_chords_and_custom_tracks() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/home
view:
    main:
        p "Score"

@Music/cyber_odyssey
tempo = 140
time_signature = 3/4
bars = 4
lead:
    C4:4 [E4,G4]:4 C5:4
chords:
    [C4,E4,G4]:2 [F4,A4,C5]:4
arp:
    C4:16 E4:16 G4:16 C5:16
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let song = frontend
            .music
            .get("cyber_odyssey")
            .expect("cyber_odyssey music exists");
        assert_eq!(song.tempo, 140.0);
        assert_eq!(song.time_signature.as_deref(), Some("3/4"));
        assert_eq!(song.bars, Some(4));
        assert_eq!(song.lead.as_deref(), Some("C4:4 [E4,G4]:4 C5:4"));
        assert_eq!(
            song.tracks.get("chords").map(|s| s.as_str()),
            Some("[C4,E4,G4]:2 [F4,A4,C5]:4")
        );
        assert_eq!(
            song.tracks.get("arp").map(|s| s.as_str()),
            Some("C4:16 E4:16 G4:16 C5:16")
        );
    }

    #[test]
    fn parses_props_declaration_as_required_and_optional() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/Card
props: [title, subtitle?]
view:
    div .card:
        h2 "{title}"
        p "{subtitle}"

@Page/home
view:
    main:
        Card title="Hello"
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");

        // Component definition should carry the declared props
        let card = frontend
            .component_definitions
            .get("Card")
            .expect("Card should exist");
        let props = card
            .props
            .as_ref()
            .expect("Card should have declared props");
        assert_eq!(props.len(), 2);
        let title_prop = props
            .iter()
            .find(|p| p.name == "title")
            .expect("title prop");
        let subtitle_prop = props
            .iter()
            .find(|p| p.name == "subtitle")
            .expect("subtitle prop");
        assert!(title_prop.required, "title should be required");
        assert!(!subtitle_prop.required, "subtitle should be optional");

        // Page should have rendered — optional prop omitted without error
        let page = frontend.page_views.get("home").expect("page should exist");
        match &page.view_tree {
            ViewNode::Element { children, .. } => {
                // ComponentScope wraps the expanded tree because title was passed
                assert!(
                    matches!(children[0], ViewNode::ComponentScope { .. }),
                    "expected ComponentScope node"
                );
            }
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn errors_when_required_prop_is_missing() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/Alert
props: [message, level?]
view:
    div .alert:
        p "{message}"

@Page/home
view:
    main:
        Alert
"#,
        )
        .expect("expected parse to succeed");

        let err = parse_rune_web_frontend(&doc, "home")
            .expect_err("expected missing required prop error");
        let msg = err.to_string();
        assert!(
            msg.contains("missing required prop") && msg.contains("message"),
            "error should mention the missing prop name, got: {}",
            msg
        );
    }

    #[test]
    fn no_props_declaration_skips_prop_validation() {
        // Without a props: declaration, any or no attrs are accepted
        let doc = parse_rune(
            r#"#!RUNE

@Component/Badge
view:
    span .badge "{label}"

@Page/home
view:
    main:
        Badge
"#,
        )
        .expect("expected parse to succeed");

        parse_rune_web_frontend(&doc, "home")
            .expect("no props declaration should allow any invocation");
    }

    #[test]
    fn all_optional_props_declaration_never_errors() {
        let doc = parse_rune(
            r#"#!RUNE

@Component/Tooltip
props: [text?, placement?]
view:
    div .tooltip:
        span "{text}"

@Page/home
view:
    main:
        Tooltip
"#,
        )
        .expect("expected parse to succeed");

        parse_rune_web_frontend(&doc, "home")
            .expect("all-optional props should not error when none are passed");
    }

    #[test]
    fn parses_for_block_with_single_loop_variable() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/home
view:
    div .list:
        for ticket in tickets:
            TicketCard ticket={ticket}
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Loop {
                    item_name,
                    index_name,
                    collection,
                    body,
                } => {
                    assert_eq!(item_name, "ticket");
                    assert_eq!(index_name, &None);
                    assert_eq!(collection, "tickets");
                    assert_eq!(body.len(), 1);
                }
                _ => panic!("expected loop inside div body"),
            },
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn parses_for_block_with_two_loop_variables() {
        let doc = parse_rune(
            r#"#!RUNE

@Page/home
view:
    div .board:
        for ticket, index in board.backlog:
            TicketCard ticket={ticket} data-index={index}
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let page = frontend.page_views.get("home").expect("page should exist");

        match &page.view_tree {
            ViewNode::Element { children, .. } => match &children[0] {
                ViewNode::Loop {
                    item_name,
                    index_name,
                    collection,
                    body,
                } => {
                    assert_eq!(item_name, "ticket");
                    assert_eq!(index_name.as_deref(), Some("index"));
                    assert_eq!(collection, "board.backlog");
                    assert_eq!(body.len(), 1);
                }
                _ => panic!("expected loop inside div body"),
            },
            _ => panic!("expected root element"),
        }
    }

    #[test]
    fn parses_seo_sections_and_renders_meta_tags() {
        let doc = parse_rune(
            r#"#!RUNE

@SEO
title = Vectrune Framework
description = Declarative full-stack language
image = /assets/logo.png

@SEO/games
title = VectRaiders Arcade
description = Defend the vector grid in retro arcade style
image = /assets/games.png

@Page/home
view:
    h1 "Welcome"
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let seo = frontend.seo.as_ref().expect("SEO section must be parsed");
        assert_eq!(seo.title.as_deref(), Some("Vectrune Framework"));
        assert_eq!(
            seo.description.as_deref(),
            Some("Declarative full-stack language")
        );
        assert_eq!(seo.image.as_deref(), Some("/assets/logo.png"));

        let games_route = seo.routes.get("games").expect("games route must exist");
        assert_eq!(games_route.title.as_deref(), Some("VectRaiders Arcade"));
        assert_eq!(
            games_route.description.as_deref(),
            Some("Defend the vector grid in retro arcade style")
        );
        assert_eq!(games_route.image.as_deref(), Some("/assets/games.png"));

        // Render shell with default SEO
        let default_html = super::super::render_frontend_shell(
            &frontend,
            "home",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(default_html.contains("<title>Vectrune Framework</title>"));
        assert!(default_html
            .contains(r#"<meta name="description" content="Declarative full-stack language">"#));
        assert!(default_html.contains(r#"<meta property="og:title" content="Vectrune Framework">"#));
        assert!(default_html
            .contains(r#"<link rel="icon" type="image/svg+xml" href="data:image/svg+xml,"#));
        assert!(!default_html.contains("/assets/favicon.png"));

        // Render shell with route-specific SEO (games)
        let games_html = super::super::render_frontend_shell(
            &frontend,
            "home",
            None,
            None,
            &serde_json::Map::new(),
            Some("games"),
            None,
            None,
        );
        assert!(games_html.contains("<title>VectRaiders Arcade</title>"));
        assert!(games_html.contains(
            r#"<meta name="description" content="Defend the vector grid in retro arcade style">"#
        ));
        assert!(games_html.contains(r#"<meta property="og:title" content="VectRaiders Arcade">"#));
        assert!(games_html.contains(r#"<meta property="og:image" content="/assets/games.png">"#));
    }

    #[test]
    fn parses_optimizer_section_and_extracts_chunks() {
        let doc = parse_rune(
            r#"#!RUNE

@Optimizer
dynamic_xhr = on
pre_load = true
chunk_path = /assets/routes

@Navigator
url bound to activePage
mode = path

@Page/home
state:
    activePage = "home"
view:
    div .shell:
        match activePage:
            "home" -> h1 "Welcome Home"
            "docs" -> p "Documentation Content"
            "games" -> p "Arcade Games"
"#,
        )
        .expect("expected parse to succeed");

        let frontend = parse_rune_web_frontend(&doc, "home").expect("expected frontend parse");
        let optimizer = frontend
            .optimizer
            .as_ref()
            .expect("optimizer must be parsed");
        assert_eq!(optimizer.dynamic_xhr, "on");
        assert!(optimizer.pre_load);
        assert_eq!(optimizer.chunk_path, "/assets/routes");

        let nav = frontend
            .navigator
            .as_ref()
            .expect("navigator must be parsed");
        assert_eq!(nav.mode, "path");
        assert_eq!(nav.bind, "activePage");

        let page = frontend.page_views.get("home").expect("page must exist");
        let opt_res = super::super::optimizer::extract_route_chunks(
            &page.view_tree,
            Some("home"),
            optimizer,
            Some("activePage"),
        );

        // "docs" and "games" extracted to chunks, "home" kept inlined
        assert_eq!(opt_res.chunks.len(), 2);
        assert!(opt_res.chunks.contains_key("docs"));
        assert!(opt_res.chunks.contains_key("games"));

        // Rendered shell with dynamic_xhr enabled should produce lazy route nodes for non-home
        let shell_html = super::super::render_frontend_shell(
            &frontend,
            "home",
            None,
            None,
            &serde_json::Map::new(),
            None,
            None,
            None,
        );
        assert!(shell_html.contains("Welcome Home"));
        assert!(shell_html.contains(r#"/assets/routes/docs.json"#));
        assert!(shell_html.contains(r#"LazyRoute"#));
    }
}

/// Parse an `@I18N/<locale>` section into an [`I18nSection`].
///
/// Each `Value::Map` entry in `section.kv` is treated as a named translation group:
/// ```text
/// @I18N/en_us
/// Nav {
///     home = "Home"
///     about = "About"
/// }
/// ```
fn parse_i18n_section(section: &crate::rune_ast::Section) -> I18nSection {
    let mut groups = HashMap::new();

    for (group_name, value) in &section.kv {
        if let Value::Map(entries) = value {
            let mut translations = HashMap::new();
            for (key, val) in entries {
                if let Some(s) = val.as_str() {
                    translations.insert(key.clone(), s.to_string());
                }
            }
            groups.insert(group_name.clone(), translations);
        }
    }

    I18nSection { groups }
}

fn is_event_attribute(name: &str) -> bool {
    let name = name.trim();
    name.starts_with("on") || name == "click" || name == "change" || name == "input"
}

fn is_valid_attr_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && !name.contains(' ')
        && !name.contains('"')
        && !name.contains('\'')
        && !name.contains('{')
        && !name.contains('}')
}

/// Extract indented attributes from the beginning of a body.
/// Returns (attrs, events, remaining_values).
fn extract_indented_attributes(
    value: &Value,
) -> Result<(HashMap<String, String>, HashMap<String, String>, Value), ParseError> {
    let mut attrs = HashMap::new();
    let mut events = HashMap::new();
    let mut remaining = Vec::new();
    let mut still_parsing_attrs = true;

    if let Value::List(items) = value {
        for item in items {
            if still_parsing_attrs {
                if let Value::String(s) = item {
                    if let Some((k, v)) = parse_kv_string(s) {
                        if is_valid_attr_name(&k) {
                            if is_event_attribute(&k) {
                                events.insert(k, v);
                            } else {
                                let mut final_value = v.clone();
                                if final_value.starts_with("{raw ") && final_value.ends_with('}') {
                                    let rel_path = final_value[5..final_value.len() - 1].trim();

                                    let source_file =
                                        CURRENT_SOURCE_FILE.with(|f| f.borrow().clone());
                                    let base_dir = source_file
                                        .and_then(|sf| {
                                            std::path::Path::new(&sf)
                                                .parent()
                                                .map(|p| p.to_path_buf())
                                        })
                                        .unwrap_or_else(|| std::path::Path::new(".").to_path_buf());
                                    let resolved_path = {
                                        let exact_path = base_dir.join(rel_path);
                                        if exact_path.exists() {
                                            Some(exact_path)
                                        } else {
                                            let target_name = std::path::Path::new(rel_path)
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or(rel_path);
                                            find_file_recursive(&base_dir, target_name)
                                        }
                                    };

                                    if let Some(p) = resolved_path {
                                        if let Ok(content) = std::fs::read_to_string(&p) {
                                            let literal = content
                                                .replace('{', "\u{E000}")
                                                .replace('}', "\u{E001}");
                                            final_value = serde_json::to_string(&literal).unwrap();
                                        }
                                    }
                                }
                                attrs.insert(
                                    k,
                                    resolve_preview_attribute(&resolve_sources_attribute(
                                        &final_value,
                                    )?)?,
                                );
                            }
                            continue;
                        }
                    }
                }
                still_parsing_attrs = false;
            }
            remaining.push(item.clone());
        }
    }

    Ok((attrs, events, Value::List(remaining)))
}

fn find_file_recursive(dir: &std::path::Path, filename: &str) -> Option<std::path::PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                // Ignore target and node_modules
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name == "target" || name == "node_modules" || name == ".git" {
                        continue;
                    }
                }
                if let Some(found) = find_file_recursive(&path, filename) {
                    return Some(found);
                }
            } else if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name == filename || path.ends_with(filename) {
                        return Some(path);
                    }
                }
            }
        }
    }
    None
}
