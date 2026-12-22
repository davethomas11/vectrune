//! Read-only project diagnostics and entry points for developer commands.
use crate::rune_ast::RuneDocument;
use crate::rune_parser::{
    load_rune_test_document_from_path, load_rune_test_document_from_str_with_base,
};
use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub fn commands() -> Vec<Command> {
    ["doctor", "check", "test", "fmt"].into_iter().map(|name| {
        let command = Command::new(name).about(match name {
            "doctor" => "Diagnose executable, project, and local port configuration",
            "check" => "Check Rune imports, routes, references, and frontend without running the app",
            "fmt" => "Format Rune documents while preserving views, styles, and embedded source",
            _ => "Run native and Rune-Web logic @Test sections without opening a port",
        }).arg(Arg::new("project").value_name("PATH").help(if name == "test" { "Rune entry file or project directory (default: current directory)" } else { "Rune entry file or project directory (default: app.rune, then current directory)" }))
          .arg(Arg::new("json").long("json").action(ArgAction::SetTrue).help("Emit a JSON report"));
        if name == "fmt" {
            command.arg(Arg::new("check").long("check").action(ArgAction::SetTrue).help("Fail if formatting changes are needed; do not write files"))
                .arg(Arg::new("line-width").long("line-width").default_value("100").value_parser(clap::value_parser!(u64).range(20..)).help("Target line width for JSON collections and supported logic expressions (minimum 20); opaque code and indivisible values are preserved"))
        } else if name == "check" {
            command.arg(Arg::new("deny-warnings").long("deny-warnings").action(ArgAction::SetTrue).help("Treat linter warnings as failures"))
        } else if name == "test" {
            command.arg(Arg::new("watch").long("watch").action(ArgAction::SetTrue).conflicts_with("list").help("Rerun tests after source and fixture changes; Ctrl-C exits"))
                .arg(Arg::new("app").long("app").value_name("PATH").value_parser(clap::value_parser!(PathBuf)).action(ArgAction::Append).conflicts_with("project").help("Run a separate suite for this Rune entry file or app directory; repeat for multiple apps"))
                .arg(Arg::new("type").long("type").default_value("all").value_parser(["native", "logic", "all"]).help("Select native HTTP tests, JavaScript logic tests, or both"))
                .arg(Arg::new("filter").long("filter").value_name("NAME").help("Only run test names containing NAME"))
                .arg(Arg::new("list").long("list").action(ArgAction::SetTrue).help("List matching tests without running startup or test code"))
                .arg(Arg::new("timeout").long("timeout").default_value("10").value_parser(clap::value_parser!(u64).range(1..)).help("Timeout in seconds per test, including application startup"))
        } else { command }
    }).collect()
}

pub fn project_path(args: &ArgMatches) -> PathBuf {
    args.get_one::<String>("project")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if Path::new("app.rune").is_file() {
                "app.rune".into()
            } else {
                ".".into()
            }
        })
}

/// A directory is one Rune project, with the same import de-duplication as an entry file.
/// Exclude generated/dependency trees, and never follow directory symlinks.
pub fn load_project(path: &Path) -> Result<RuneDocument> {
    if !path.is_dir() {
        return Ok(load_rune_test_document_from_path(path)?);
    }
    let base = path.canonicalize()?;
    let files = discover_files(path)?;
    let imports = files
        .iter()
        .map(|file| format!("import \"{}\"\n", file.display()))
        .collect::<String>();
    Ok(load_rune_test_document_from_str_with_base(
        &imports,
        &base,
        "<project discovery>",
    )?)
}

pub fn discover_files(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(vec![if !path.exists() && path.extension().is_none() {
            path.with_extension("rune")
        } else {
            path.to_path_buf()
        }]);
    }
    let base = path.canonicalize()?;
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(&base)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry.file_type().is_dir()
                || !matches!(
                    entry.file_name().to_str(),
                    Some(
                        "target"
                            | "node_modules"
                            | ".git"
                            | ".venv"
                            | ".vectrune"
                            | "_site"
                            | "dist"
                            | "build"
                    )
                )
        })
    {
        let entry = entry?;
        if entry.file_type().is_file()
            && entry.path().extension().and_then(|v| v.to_str()) == Some("rune")
        {
            files.push(entry.into_path());
        }
    }
    files.sort();
    anyhow::ensure!(
        !files.is_empty(),
        "No .rune files found in {}",
        path.display()
    );
    Ok(files)
}

pub fn project_files(path: &Path) -> Result<Vec<PathBuf>> {
    let mut files = std::collections::BTreeSet::new();
    for entry in discover_files(path)? {
        files.extend(
            crate::rune_parser::load_editable_rune_source_paths(&entry)?
                .into_iter()
                .filter(|path| !crate::packages::is_installed_source(path)),
        );
    }
    Ok(files.into_iter().collect())
}

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub severity: &'static str,
    pub code: &'static str,
    pub file: Option<String>,
    pub section: String,
    pub message: String,
    pub location: Option<super::diagnostics::SourceLocation>,
    pub suggestion: Option<String>,
}

fn contains_step_command(step: &crate::rune_ast::Value, name: &str) -> bool {
    use crate::rune_ast::Value;
    match step {
        Value::String(line) => line.split_whitespace().next() == Some(name),
        Value::List(items) => items.iter().any(|item| contains_step_command(item, name)),
        Value::Map(map) => map.values().any(|item| contains_step_command(item, name)),
        _ => false,
    }
}

pub fn check(doc: &RuneDocument) -> Vec<Diagnostic> {
    let has_verify = doc
        .sections
        .iter()
        .flat_map(|section| section.series.values())
        .flatten()
        .any(|step| contains_step_command(step, "verify"));
    let has_validate = doc
        .sections
        .iter()
        .flat_map(|section| section.series.values())
        .flatten()
        .any(|step| contains_step_command(step, "validate"));
    let has_mapper = doc
        .sections
        .iter()
        .any(|section| section.path.first().is_some_and(|kind| kind == "Mapper"));
    let mapper_state = has_mapper.then(|| crate::core::AppState {
        doc: std::sync::Arc::new(doc.clone()),
        schemas: std::sync::Arc::new(crate::core::extract_schemas(doc)),
        data_sources: std::sync::Arc::new(crate::core::extract_data_sources(doc)),
        path: PathBuf::new(),
    });
    let mut diagnostics = Vec::new();
    let mut routes = HashSet::new();
    for section in &doc.sections {
        let kind = section.path.first().map(String::as_str).unwrap_or("");
        let mut report = |severity, code, message: String| {
            diagnostics.push(Diagnostic {
                severity,
                code,
                file: section.source_file.clone(),
                section: format!("@{}", section.path.join("/")),
                message,
                location: super::diagnostics::locate(
                    section.source_file.as_deref(),
                    &section.path.join("/"),
                    None,
                ),
                suggestion: None,
            })
        };
        if kind == "App" {
            if let Some(value) = section.kv.get("type").and_then(|v| v.as_str()) {
                if ![
                    "REST",
                    "GRAPHQL",
                    "MCP",
                    "STATIC",
                    "DYNAMIC-AI-WEB",
                    "PIXEL",
                    "PIXEL-3D",
                    "SPRITE2D",
                    "RUNE-DB",
                    "VECT-EVENT",
                    "ASCII-ANIMATOR",
                ]
                .contains(&value.to_uppercase().as_str())
                {
                    report(
                        "error",
                        "app-type",
                        format!("Unsupported application type {value}"),
                    );
                }
            }
            if let Some(default_auth) = section.kv.get("default_auth") {
                for auth in crate::apps::rest::auth::string_list(Some(default_auth)) {
                    if !auth.eq_ignore_ascii_case("none")
                        && !doc
                            .sections
                            .iter()
                            .any(|s| s.path == ["Authentication", auth.as_str()])
                    {
                        report(
                            "error",
                            "auth-reference",
                            format!("Unknown @Authentication/{auth} in default_auth"),
                        );
                    }
                }
            }
        }
        if kind == "Authentication" {
            if let Some(auth_type) = section.kv.get("type").and_then(|v| v.as_str()) {
                let normalized = auth_type.trim().to_ascii_lowercase().replace('-', "_");
                if !matches!(
                    normalized.as_str(),
                    "jwt"
                        | "oauth2"
                        | "oauth"
                        | "oidc"
                        | "api_key"
                        | "apikey"
                        | "basic"
                        | "bearer"
                        | "hmac"
                        | "webhook"
                        | "cookie"
                        | "session"
                ) {
                    report(
                        "error",
                        "auth-type",
                        format!("Unsupported @Authentication type {auth_type}"),
                    );
                }
            }
        }
        if kind == "Route" {
            for (key, target) in [("data_source", "DataSource"), ("schema", "Schema")] {
                if let Some(reference) = section.kv.get(key).and_then(|v| v.as_str()) {
                    let reference = reference.trim_start_matches('#');
                    if !doc.sections.iter().any(|s| {
                        s.path == [target, reference]
                            || (target == "DataSource" && s.path == ["Datasource", reference])
                    }) {
                        report(
                            "error",
                            "route-reference",
                            format!("Unknown @{target}/{reference}"),
                        );
                    }
                }
            }
            if section.path.len() < 3 {
                report("error", "route-path", "Expected @Route/METHOD /path".into());
            } else {
                let method = section.path[1].to_uppercase();
                if !["GET", "POST", "PUT", "PATCH", "DELETE", "CRUD"].contains(&method.as_str()) {
                    report(
                        "error",
                        "route-method",
                        format!("{method} is not supported by the native REST router"),
                    );
                }
                let path = section.path[2..].join("/");
                // Parameter names do not distinguish routes in Axum.
                let shape = path
                    .split('/')
                    .map(|part| if part.starts_with('{') { "{}" } else { part })
                    .collect::<Vec<_>>()
                    .join("/");
                let methods: &[&str] = if method == "CRUD" {
                    &["GET", "POST", "PUT", "DELETE"]
                } else {
                    &[&method]
                };
                for method in methods {
                    let shapes = if section.path[1].eq_ignore_ascii_case("CRUD") {
                        vec![shape.clone(), format!("{shape}/{{}}")]
                    } else {
                        vec![shape.clone()]
                    };
                    for shape in shapes {
                        if !routes.insert((method.to_string(), shape)) {
                            report(
                                "error",
                                "route-conflict",
                                format!("Conflicting {method} /{path} route"),
                            );
                        }
                    }
                }
                if path.contains(':') || path.split('/').any(|part| part.starts_with('*')) {
                    report(
                        "error",
                        "route-syntax",
                        "Use Axum path parameters {id} or {*path}".into(),
                    );
                }
            }
            let auth_names = crate::apps::rest::auth::resolve_route_auth_names(section, None);
            for auth in auth_names {
                if !doc
                    .sections
                    .iter()
                    .any(|s| s.path == ["Authentication", auth.as_str()])
                {
                    report(
                        "error",
                        "auth-reference",
                        format!("Unknown @Authentication/{auth}"),
                    );
                }
            }
        }
        if matches!(kind, "Test" | "TestSuite" | "TestFixture") {
            let engine = super::testing::test_type(section);
            if section.kv.get("type").is_some_and(|v| v.as_str().is_none()) {
                report(
                    "error",
                    "test-type",
                    "Test type must be native or logic".into(),
                );
            } else if !matches!(engine, "native" | "logic") {
                report("error", "test-type", format!("Unsupported test type: {engine}; expected native or logic (browser tests are not implemented yet)"));
            }
        }
        if kind == "Test" && section.series.get("run").is_none_or(Vec::is_empty) {
            report(
                "error",
                "test-empty",
                "Test needs a non-empty run: block".into(),
            );
        }
        if kind == "Test" && (section.path.len() < 2 || section.path[1..].join("/").is_empty()) {
            report("error", "test-name", "Expected @Test/<name>".into());
        }
        if kind == "Test" {
            match super::testing::fixture_names(section) {
                Ok(names) => {
                    for name in names {
                        if !doc
                            .sections
                            .iter()
                            .any(|s| s.path == ["TestFixture", &name])
                        {
                            report(
                                "error",
                                "test-fixture",
                                format!("Unknown @TestFixture/{name}"),
                            );
                        }
                    }
                }
                Err(error) => report("error", "test-fixture", error.to_string()),
            }
        }
        if kind == "Schema" {
            for (field, value) in &section.kv {
                let verify_type = value.as_str().is_some_and(|typ| {
                    let typ = typ.trim();
                    let typ = typ
                        .strip_prefix('[')
                        .and_then(|s| s.strip_suffix(']'))
                        .unwrap_or(typ)
                        .trim();
                    matches!(typ, "string" | "number" | "bool")
                        || doc.sections.iter().any(|s| s.path == ["Schema", typ])
                });
                if !matches!(value.as_str(), Some("string" | "number" | "bool"))
                    && !((has_verify || has_mapper) && !has_validate && verify_type)
                {
                    report("warning", "schema-type", format!("{field}: {value} is not a type supported by native validate (string, number, bool)"));
                }
            }
        }
        if kind == "Mapper" {
            match crate::builtins::builtin::mapper::header(section) {
                Err(_) => report(
                    "error",
                    "mapper-name",
                    "Expected @Mapper/<name> or @Mapper/<name>(<parent> & ...)".into(),
                ),
                Ok((name, _)) => {
                    if let Err(error) = crate::builtins::builtin::mapper::check_definition(
                        name,
                        mapper_state.as_ref().expect("mapper state"),
                    ) {
                        report("error", "mapper-definition", error);
                    }
                }
            }
            if let Some(config) = &section.mapper_config {
                for key in config.keys() {
                    if !matches!(key.as_str(), "extends" | "input" | "output") {
                        report(
                            "error",
                            "mapper-config",
                            format!("Unknown mapper config `{key}`"),
                        );
                    }
                }
            }
            for key in ["input", "output"] {
                if let Some(schema) = section
                    .mapper_config
                    .as_ref()
                    .and_then(|config| config.get(key))
                {
                    if !schema
                        .as_str()
                        .is_some_and(|name| doc.sections.iter().any(|s| s.path == ["Schema", name]))
                    {
                        report(
                            "error",
                            "mapper-schema",
                            format!("Unknown or invalid {key} schema"),
                        );
                    }
                }
            }
        } else {
            for (key, steps) in &section.series {
                let executable = match kind {
                    "App" | "Route" | "MCP" | "Event" => key == "run",
                    "Test" | "TestSuite" | "TestFixture" => {
                        matches!(key.as_str(), "run" | "setup" | "teardown")
                    }
                    "Websocket" => {
                        matches!(key.as_str(), "on_connect" | "on_disconnect" | "on_message")
                    }
                    "GraphQL" => section
                        .path
                        .get(1)
                        .is_some_and(|part| matches!(part.as_str(), "Query" | "Mutation")),
                    _ => false,
                };
                check_steps(steps, doc, executable, &mut report);
            }
        }
    }
    if let Some(frontend) = doc.sections.iter().find(|s| {
        s.path.first().map(String::as_str) == Some("Frontend")
            && s.kv.get("type").and_then(|v| v.as_str()) == Some("rune-web")
    }) {
        let page = frontend
            .kv
            .get("page")
            .and_then(|v| v.as_str())
            .unwrap_or("index");
        if let Err(error) = crate::apps::rune_web::parser::parse_rune_web_frontend(doc, page) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "frontend",
                file: frontend.source_file.clone(),
                section: "@Frontend".into(),
                message: error.to_string(),
                location: super::diagnostics::locate(
                    frontend.source_file.as_deref(),
                    "Frontend",
                    None,
                ),
                suggestion: None,
            });
        }
    }
    if crate::core::get_app_type(doc).is_some_and(|t| t.eq_ignore_ascii_case("ascii-animator")) {
        if let Err(error) = crate::apps::ascii_animator::compile(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "ascii-animator",
                file: None,
                section: "@App".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    if crate::core::get_app_type(doc).is_some_and(|t| t.eq_ignore_ascii_case("pixel")) {
        if let Err(error) = crate::apps::pixel::compile(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "pixel",
                file: None,
                section: "@App".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    if crate::core::get_app_type(doc).is_some_and(|t| t.eq_ignore_ascii_case("pixel-3d")) {
        if let Err(error) = crate::apps::pixel3d::compile(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "pixel-3d",
                file: None,
                section: "@App".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    if crate::core::get_app_type(doc).is_some_and(|t| t.eq_ignore_ascii_case("sprite2d")) {
        if let Err(error) = crate::apps::sprite2d::compile(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "sprite2d",
                file: None,
                section: "@App".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    if crate::core::get_app_type(doc).is_some_and(|t| t.eq_ignore_ascii_case("mcp")) {
        if let Err(error) = crate::apps::mcp::compile(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "mcp",
                file: None,
                section: "@App".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    if !crate::core::get_app_type(doc).is_some_and(|t| {
        t.eq_ignore_ascii_case("pixel")
            || t.eq_ignore_ascii_case("pixel-3d")
            || t.eq_ignore_ascii_case("sprite2d")
    }) && doc
        .sections
        .iter()
        .any(|s| s.path.first().map(String::as_str) == Some("Sprite"))
    {
        if let Err(error) = crate::apps::pixel::assets(doc) {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "pixel",
                file: None,
                section: "@Sprite".into(),
                message: error.to_string(),
                location: None,
                suggestion: None,
            });
        }
    }
    for result in [
        crate::native::runtime::validate_document(doc),
        crate::background_jobs::receivers::compile(doc).map(|_| ()),
    ] {
        if let Err(error) = result {
            diagnostics.push(Diagnostic {
                severity: "error",
                code: "runtime-config",
                file: None,
                section: "@App".into(),
                message: format!("{error:#}"),
                location: None,
                suggestion: None,
            });
        }
    }
    diagnostics.extend(command_diagnostics(doc));
    for diagnostic in &mut diagnostics {
        if diagnostic.suggestion.is_none() {
            diagnostic.suggestion = match diagnostic.code {
                "schema-reference" | "route-reference" | "auth-reference" => Some(
                    "Declare or import the referenced section; names are case-sensitive".into(),
                ),
                "route-method" => {
                    Some("Use GET, POST, PUT, DELETE, or CRUD with the native REST router".into())
                }
                "schema-type" => Some("Use string, number, or bool with native validate".into()),
                _ => None,
            };
        }
    }
    diagnostics.sort_by(|a, b| {
        (&a.file, &a.section, a.code, &a.message).cmp(&(&b.file, &b.section, b.code, &b.message))
    });
    diagnostics
}

fn check_steps(
    steps: &[crate::rune_ast::Value],
    doc: &RuneDocument,
    executable: bool,
    report: &mut impl FnMut(&'static str, &'static str, String),
) {
    use crate::rune_ast::Value;
    for step in steps {
        match step {
            Value::String(line) => {
                let words: Vec<_> = line.split_whitespace().collect();
                if let Some(index) =
                    crate::core::find_assignment_equals(line).filter(|_| executable)
                {
                    let command = line[index + 1..].trim();
                    if command == "map" || command.starts_with("map ") {
                        let spec = command.strip_prefix("map").unwrap().trim_start();
                        if let Err(error) =
                            crate::builtins::builtin::mapper::check_invocation(spec, doc)
                        {
                            report("error", "mapper-reference", error);
                        }
                    }
                }
                // Only schema arguments to validate, never strings containing a hash.
                if words.first() == Some(&"validate") {
                    if let Some(schema) = words.get(2).and_then(|s| s.strip_prefix('#')) {
                        if !doc.sections.iter().any(|s| s.path == ["Schema", schema]) {
                            report(
                                "error",
                                "schema-reference",
                                format!("Unknown @Schema/{schema}"),
                            );
                        }
                    }
                }
                if words.first() == Some(&"verify") && words.get(2) == Some(&"as") {
                    if let Some(schema) = words.get(3) {
                        if !doc.sections.iter().any(|s| s.path == ["Schema", *schema]) {
                            report(
                                "error",
                                "schema-reference",
                                format!("Unknown @Schema/{schema}"),
                            );
                        }
                    }
                }
            }
            Value::Map(map) => {
                for value in map.values() {
                    if let Value::List(nested) = value {
                        check_steps(nested, doc, executable, report);
                    }
                }
            }
            _ => {}
        }
    }
}

pub async fn run(name: &str, args: &ArgMatches) -> Result<bool> {
    match dispatch(name, args).await {
        Ok(success) => Ok(success),
        Err(error) if args.get_flag("json") => {
            super::diagnostics::emit(
                serde_json::json!({"command":name,"success":false,"error":error.to_string()}),
            )?;
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

async fn dispatch(name: &str, args: &ArgMatches) -> Result<bool> {
    let path = if name == "test" {
        if let Some(apps) = args.get_many::<PathBuf>("app") {
            let paths = apps.cloned().collect::<Vec<_>>();
            if args.get_flag("watch") {
                return super::test_watch::run_projects(&paths, args).await;
            }
            return run_tests(&paths, args).await;
        }
        args.get_one::<String>("project")
            .map_or_else(|| PathBuf::from("."), PathBuf::from)
    } else {
        project_path(args)
    };
    if name == "fmt" {
        return super::formatting::run(&path, args);
    }
    if name == "test" && args.get_flag("watch") {
        return super::test_watch::run(&path, args).await;
    }
    run_once(name, args, &path).await
}

pub async fn run_once(name: &str, args: &ArgMatches, path: &Path) -> Result<bool> {
    let json = args.get_flag("json");
    if name == "doctor" {
        return doctor(args, path, json);
    }
    let (doc, diagnostics) = project_diagnostics(path);
    if name == "check" {
        return print_check(
            name,
            path,
            &diagnostics,
            json,
            args.get_flag("deny-warnings"),
        );
    }
    let Some(doc) = doc.filter(|_| !diagnostics.iter().any(|d| d.severity == "error")) else {
        return print_check(name, path, &diagnostics, json, false);
    };
    super::testing::run(path, doc, args).await
}

fn project_diagnostics(path: &Path) -> (Option<RuneDocument>, Vec<Diagnostic>) {
    match load_project(path) {
        Ok(doc) => {
            let diagnostics = check(&doc);
            (Some(doc), diagnostics)
        }
        Err(error) => (
            None,
            vec![Diagnostic {
                severity: "error",
                code: "load",
                file: Some(path.display().to_string()),
                section: String::new(),
                message: error.to_string(),
                location: None,
                suggestion: Some(
                    "Check source syntax and import paths relative to the importing file".into(),
                ),
            }],
        ),
    }
}

pub(super) async fn run_tests(paths: &[PathBuf], args: &ArgMatches) -> Result<bool> {
    let mut projects = Vec::new();
    for path in paths {
        let (doc, diagnostics) = project_diagnostics(path);
        let Some(doc) = doc.filter(|_| !diagnostics.iter().any(|d| d.severity == "error")) else {
            return print_check("test", path, &diagnostics, args.get_flag("json"), false);
        };
        projects.push((path.as_path(), doc));
    }
    let qualify_names = args.try_get_many::<PathBuf>("app").ok().flatten().is_some();
    super::testing::run_projects(projects, args, qualify_names).await
}

fn print_check(
    command: &str,
    path: &Path,
    diagnostics: &[Diagnostic],
    json: bool,
    deny_warnings: bool,
) -> Result<bool> {
    let success = !diagnostics
        .iter()
        .any(|d| d.severity == "error" || deny_warnings && d.severity == "warning");
    if json {
        super::diagnostics::emit(
            serde_json::json!({"command":command, "path":path, "success":success, "diagnostics":diagnostics}),
        )?;
    } else {
        for d in diagnostics {
            if let Some(location) = &d.location {
                println!("{}", super::diagnostics::render(location));
            }
            println!(
                "{}[{}] {} {}: {}",
                d.severity,
                d.code,
                d.file.as_deref().unwrap_or(""),
                d.section,
                d.message
            );
            if let Some(suggestion) = &d.suggestion {
                println!("  help: {suggestion}");
            }
        }
        println!(
            "{} {} ({} diagnostics)",
            if success { "PASS" } else { "FAIL" },
            path.display(),
            diagnostics.len()
        );
    }
    Ok(success)
}

fn doctor(args: &ArgMatches, path: &Path, json: bool) -> Result<bool> {
    let executable = std::env::current_exe().context("locate running executable")?;
    let mut notes = Vec::new();
    let mut success = true;
    let mut project = None;
    // With no project argument, inspect only a conventional entry, not an entire home directory.
    if args.get_one::<String>("project").is_some() || Path::new("app.rune").is_file() {
        project = Some(path.display().to_string());
        match load_project(path) {
            Err(error) => {
                success = false;
                notes.push(format!("ERROR: {error}"));
            }
            Ok(doc) => {
                for d in check(&doc) {
                    success &= d.severity != "error";
                    notes.push(format!(
                        "{}[{}] {}: {}",
                        d.severity, d.code, d.section, d.message
                    ));
                }
                notes.push(format!(
                    "Loaded {} sections; imports resolved",
                    doc.sections.len()
                ));
                if let Some(port) = doc.get_section("App").and_then(|s| s.kv.get("port")) {
                    let value = port
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| port.to_string());
                    match value.parse::<u16>() {
                        Ok(port) => {
                            match std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
                            {
                                Ok(_) => notes.push(format!("Local port {port} is available")),
                                Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                                    notes.push(format!(
                                    "WARNING: Local port {port} is in use; use --port <free-port>"
                                ))
                                }
                                Err(error) => notes.push(format!(
                                    "WARNING: Could not probe local port {port}: {error}"
                                )),
                            }
                        }
                        Err(_) => {
                            success = false;
                            notes.push(format!("ERROR: Invalid @App port {value}"));
                        }
                    }
                }
            }
        }
    } else {
        notes.push(
            "No app.rune in current directory; pass a project path for project checks".into(),
        );
    }
    let path_executables: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .map(|p| {
                    p.join(if cfg!(windows) {
                        "vectrune.exe"
                    } else {
                        "vectrune"
                    })
                })
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    if let Some(first) = path_executables.first() {
        if first.canonicalize().ok() != executable.canonicalize().ok() {
            notes.push(format!("WARNING: PATH selects {}; it differs from this executable. Check vectrune --version before building", first.display()));
        }
    }
    if json {
        super::diagnostics::emit(
            serde_json::json!({"command":"doctor", "version":env!("CARGO_PKG_VERSION"), "executable":executable, "platform":format!("{}-{}", std::env::consts::OS,std::env::consts::ARCH), "project":project,"path_executables":path_executables,"success":success,"notes":notes}),
        )?;
    } else {
        println!(
            "Vectrune {} · {}-{}\nExecutable: {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            executable.display()
        );
        for note in notes {
            println!("{note}");
        }
        println!(
            "{}",
            if success {
                "Doctor checks passed"
            } else {
                "Doctor found project errors"
            }
        );
    }
    Ok(success)
}

fn command_diagnostics(doc: &RuneDocument) -> Vec<Diagnostic> {
    fn strings<'a>(values: &'a [crate::rune_ast::Value], output: &mut Vec<&'a str>) {
        for value in values {
            match value {
                crate::rune_ast::Value::String(line) => output.push(line),
                crate::rune_ast::Value::Map(map) => {
                    for value in map.values() {
                        if let crate::rune_ast::Value::List(values) = value {
                            strings(values, output);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut known = HashSet::new();
    let mut lines = Vec::new();
    for section in &doc.sections {
        if !matches!(
            section.path.first().map(String::as_str),
            Some(
                "App"
                    | "Route"
                    | "Test"
                    | "TestSuite"
                    | "TestFixture"
                    | "GraphQL"
                    | "MCP"
                    | "BackgroundJob"
            )
        ) {
            continue;
        }
        let is_mcp = section.path.first().map(String::as_str) == Some("MCP");
        for (series_key, values) in &section.series {
            if is_mcp && series_key == "params" {
                continue;
            }
            strings(values, &mut lines);
        }
    }
    for line in &lines {
        if let Some(index) = crate::core::find_assignment_equals(line) {
            let name = &line[..index];
            known.insert(name.trim().to_string());
        }
        if let Some(name) = line
            .strip_prefix("func ")
            .and_then(|s| s.split_whitespace().next())
        {
            known.insert(name.to_string());
        }
    }
    let candidates = [
        "respond",
        "parse-json",
        "validate",
        "verify",
        "log",
        "test-request",
        "assert",
        "set-memory",
        "get-memory",
        "clear-memory",
        "del-memory",
        "return",
        "append",
        "to-string",
        "to-number",
        "to-bool",
        "load-rune",
        "now",
        "func",
        "csv.read",
        "csv.write",
        "json.read",
    ];
    let mut diagnostics = Vec::new();
    for section in &doc.sections {
        if !matches!(
            section.path.first().map(String::as_str),
            Some(
                "App"
                    | "Route"
                    | "Test"
                    | "TestSuite"
                    | "TestFixture"
                    | "GraphQL"
                    | "MCP"
                    | "BackgroundJob"
            )
        ) {
            continue;
        }
        if matches!(
            section.path.first().map(String::as_str),
            Some("Test" | "TestSuite" | "TestFixture")
        ) && super::testing::test_type(section) == "logic"
        {
            continue;
        }
        let is_mcp = section.path.first().map(String::as_str) == Some("MCP");
        let mut lines = Vec::new();
        for (series_key, values) in &section.series {
            if is_mcp && series_key == "params" {
                continue;
            }
            strings(values, &mut lines);
        }
        for line in lines {
            let assignment = crate::core::find_assignment_equals(line);
            let command = assignment
                .map(|index| &line[index + 1..])
                .unwrap_or(line)
                .trim();
            let name = command.split_whitespace().next().unwrap_or("");
            if !name
                .chars()
                .next()
                .is_some_and(|ch| ch.is_alphabetic() || ch == '_')
                || name.ends_with(':')
                || name.is_empty()
                || name.starts_with(['#', '"', '{', '[', '$'])
                || name.parse::<f64>().is_ok()
                || matches!(name, "true" | "false" | "null" | "assert" | "test-request")
                || known.contains(name)
                || crate::builtins::is_builtin(name)
                || doc.declares_package_command(name)
            {
                continue;
            }
            // Dynamic collection methods and expressions cannot be classified statically yet.
            if name.contains('.')
                || command.split_whitespace().any(|w| {
                    matches!(
                        w,
                        "+" | "-"
                            | "*"
                            | "/"
                            | "==="
                            | "!=="
                            | "=="
                            | "!="
                            | ">"
                            | "<"
                            | ">="
                            | "<="
                    )
                })
            {
                continue;
            }
            // The runtime parses these assignment values as structured expressions.
            if assignment.is_some()
                && crate::object_syntax::is_structured(command)
                && crate::object_syntax::CompiledExpression::compile(command).is_ok()
            {
                continue;
            }
            let suggestion = candidates
                .iter()
                .map(|candidate| (distance(name, candidate), candidate))
                .min_by_key(|(distance, _)| *distance)
                .filter(|(distance, _)| *distance <= 3)
                .map(|(_, candidate)| format!("Did you mean `{candidate}`?"));
            // Warn only about command-shaped statements, not a single unresolved expression.
            if command.split_whitespace().count() < 2 && suggestion.is_none() {
                continue;
            }
            diagnostics.push(Diagnostic {
                severity: "warning",
                code: "unknown-command",
                file: section.source_file.clone(),
                section: format!("@{}", section.path.join("/")),
                message: format!("Unrecognized command `{name}`"),
                location: super::diagnostics::locate(
                    section.source_file.as_deref(),
                    &section.path.join("/"),
                    Some(line),
                ),
                suggestion,
            });
        }
    }
    diagnostics
}

fn distance(left: &str, right: &str) -> usize {
    let right = right.chars().collect::<Vec<_>>();
    let mut row = (0..=right.len()).collect::<Vec<_>>();
    for (i, a) in left.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(previous + usize::from(a != *b));
            previous = old;
        }
    }
    row[right.len()]
}
