use crate::rune_ast::{json_to_ast_value, Record, RuneDocument, Section, Value};
use crate::util::unescape_string;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
use crate::packages::LocalSource;
#[cfg(target_arch = "wasm32")]
type LocalSource = ();

#[derive(Debug)]
pub enum ParseError {
    NoSection(String),
    General(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::NoSection(line) => write!(f, "No current section for line: {line}"),
            ParseError::General(msg) => write!(f, "General parse error: {msg}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug)]
pub enum LoadError {
    Io {
        path: String,
        source: std::io::Error,
    },
    Parse {
        path: String,
        source: ParseError,
    },
    InvalidImport { path: String, message: String },
    ImportCycle { path: String },
    TestImport { path: String },
    PackageImport { path: String, message: String },
    PackageCollision {
        section: String,
        first: String,
        second: String,
    },
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Io { path, source } => {
                write!(f, "Failed to read Rune path {path}: {source}")
            }
            LoadError::Parse { path, source } => {
                write!(f, "Failed to parse Rune content from {path}: {source}")
            }
            LoadError::InvalidImport { path, message } => {
                write!(f, "Invalid import declaration in {path}: {message}")
            }
            LoadError::ImportCycle { path } => {
                write!(f, "Import cycle detected while loading {path}")
            }
            LoadError::TestImport { path } => write!(
                f,
                "Test file {path} is excluded from application loading; use `vectrune test` to load .test.rune files"
            ),
            LoadError::PackageImport { path, message } => {
                write!(f, "Failed to resolve package import {path}: {message}")
            }
            LoadError::PackageCollision {
                section,
                first,
                second,
            } => write!(
                f,
                "Package section collision at @{section}: {first} and {second}"
            ),
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadError::Io { source, .. } => Some(source),
            LoadError::Parse { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Default)]
struct SourceTracking {
    visiting: HashSet<PathBuf>,
    loaded: HashSet<PathBuf>,
    local_owners: HashMap<PathBuf, PathBuf>,
}

pub fn load_rune_document_from_path(path: &Path) -> Result<RuneDocument, LoadError> {
    load_rune_document_from_path_inner(path, &mut SourceTracking::default(), false, None)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_rune_package_tool(
    import: &crate::packages::NativeImport,
    entry: &Path,
) -> Result<RuneDocument, LoadError> {
    load_rune_document_from_path_inner(
        entry,
        &mut SourceTracking::default(),
        false,
        import.local.as_ref(),
    )
}

/// Return the exact files visited by the normal import loader, including
/// recursive directory imports and empty files. Cycles and failures use the
/// same diagnostics as compilation.
pub fn load_rune_source_paths(path: &Path) -> Result<Vec<PathBuf>, LoadError> {
    let mut sources = SourceTracking::default();
    load_rune_document_from_path_inner(path, &mut sources, false, None)?;
    let entry = canonicalize_for_tracking(path)?;
    let mut paths: Vec<_> = sources.loaded.into_iter().filter(|p| p.is_file()).collect();
    paths.sort_by(|a, b| (a != &entry, a).cmp(&(b != &entry, b)));
    Ok(paths)
}

pub fn load_rune_document_from_str_with_base(
    content: &str,
    base_dir: &Path,
    source_name: &str,
) -> Result<RuneDocument, LoadError> {
    if is_test_source(Path::new(source_name))
        || base_dir
            .join(source_name)
            .canonicalize()
            .is_ok_and(|path| is_test_source(&path))
    {
        return Err(LoadError::TestImport {
            path: source_name.to_string(),
        });
    }
    load_rune_document_from_content_inner(
        content,
        base_dir,
        source_name,
        &mut SourceTracking::default(),
        false,
        None,
    )
}

/// Naming boundary shared by loaders, tooling, and deployment packaging.
pub fn is_test_source(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".test.rune")
    })
}

/// Developer tools deliberately opt into test entry points. Application modules
/// still cannot import test modules, even when reached from a test entry point.
pub fn load_rune_test_document_from_path(path: &Path) -> Result<RuneDocument, LoadError> {
    load_rune_document_from_path_inner(path, &mut SourceTracking::default(), true, None)
}

pub fn load_rune_test_document_from_str_with_base(
    content: &str,
    base_dir: &Path,
    source_name: &str,
) -> Result<RuneDocument, LoadError> {
    load_rune_document_from_content_inner(
        content,
        base_dir,
        source_name,
        &mut SourceTracking::default(),
        true,
        None,
    )
}

#[allow(dead_code)] // Public library API; the CLI asks for editable sources.
pub fn load_rune_test_source_paths(path: &Path) -> Result<Vec<PathBuf>, LoadError> {
    load_rune_test_source_paths_inner(path, false)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_editable_rune_source_paths(path: &Path) -> Result<Vec<PathBuf>, LoadError> {
    load_rune_test_source_paths_inner(path, true)
}

fn load_rune_test_source_paths_inner(
    path: &Path,
    editable: bool,
) -> Result<Vec<PathBuf>, LoadError> {
    let mut sources = SourceTracking::default();
    load_rune_document_from_path_inner(path, &mut sources, true, None)?;
    let entry = canonicalize_for_tracking(path)?;
    let mut paths = sources
        .loaded
        .into_iter()
        .filter(|path| path.is_file() && (!editable || !sources.local_owners.contains_key(path)))
        .collect::<Vec<_>>();
    paths.sort_by(|a, b| (a != &entry, a).cmp(&(b != &entry, b)));
    Ok(paths)
}

fn load_rune_document_from_path_inner(
    path: &Path,
    sources: &mut SourceTracking,
    allow_tests: bool,
    local: Option<&LocalSource>,
) -> Result<RuneDocument, LoadError> {
    let canonical = canonicalize_for_tracking(path)?;
    if !allow_tests && (is_test_source(path) || is_test_source(&canonical)) {
        return Err(LoadError::TestImport {
            path: path.display().to_string(),
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(local) = local {
        if !canonical.starts_with(local.root()) {
            return Err(LoadError::PackageImport {
                path: path.display().to_string(),
                message: "Package import escapes its package".into(),
            });
        }
        if crate::packages::package_owner(&canonical).is_none() {
            sources
                .local_owners
                .insert(canonical.clone(), local.root().to_path_buf());
        }
    }

    if sources.loaded.contains(&canonical) {
        return Ok(RuneDocument::new(Vec::new()));
    }
    if !sources.visiting.insert(canonical.clone()) {
        return Err(LoadError::ImportCycle {
            path: canonical.display().to_string(),
        });
    }

    let result = if canonical.is_dir() {
        let mut entries = fs::read_dir(&canonical)
            .map_err(|source| LoadError::Io {
                path: canonical.display().to_string(),
                source,
            })?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|entry| {
                let ext = entry.extension().and_then(|ext| ext.to_str());
                (entry.is_dir() && entry.file_name().is_none_or(|name| name != ".vectrune"))
                    || ((ext == Some("rune") || ext == Some("pixelz"))
                        && !is_test_source(entry)
                        && !entry.canonicalize().is_ok_and(|path| is_test_source(&path)))
            })
            .collect::<Vec<_>>();
        entries.sort();

        let mut doc = RuneDocument::new(Vec::new());
        for entry in entries {
            let imported = load_rune_document_from_path_inner(&entry, sources, false, local)?;
            merge_loaded(&mut doc, imported, sources)?;
        }
        Ok(doc)
    } else if canonical
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pixelz"))
    {
        let bytes = fs::read(&canonical).map_err(|source| LoadError::Io {
            path: canonical.display().to_string(),
            source,
        })?;
        crate::pixelz::load_pixelz_bytes(&bytes, &canonical.display().to_string()).map_err(|msg| {
            LoadError::Parse {
                path: canonical.display().to_string(),
                source: ParseError::General(msg),
            }
        })
    } else {
        let content = fs::read_to_string(&canonical).map_err(|source| LoadError::Io {
            path: canonical.display().to_string(),
            source,
        })?;
        let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));
        load_rune_document_from_content_inner(
            &content,
            base_dir,
            &canonical.display().to_string(),
            sources,
            allow_tests && is_test_source(&canonical),
            local,
        )
    };

    sources.visiting.remove(&canonical);
    if result.is_ok() {
        sources.loaded.insert(canonical);
    }
    result
}

fn load_rune_document_from_content_inner(
    content: &str,
    base_dir: &Path,
    source_name: &str,
    sources: &mut SourceTracking,
    allow_tests: bool,
    local: Option<&LocalSource>,
) -> Result<RuneDocument, LoadError> {
    let (imports, stripped_content) = extract_imports(content, source_name)?;

    let mut doc = RuneDocument::new(Vec::new());
    for import_path in imports {
        let (resolved, local) = if let Some(package) = import_path.strip_prefix("pkg:") {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let package_error = |error: anyhow::Error| LoadError::PackageImport {
                    path: import_path.clone(),
                    message: format!("{error:#}"),
                };
                if !package.contains('/') {
                    let import =
                        crate::packages::resolve_native_import_from(base_dir, package, local)
                            .map_err(package_error)?;
                    if !doc.native_imports.contains(&import) {
                        doc.native_imports.push(import);
                    }
                    continue;
                }
                crate::packages::resolve_import_from(base_dir, package, local)
                    .map_err(package_error)?
            }
            #[cfg(target_arch = "wasm32")]
            {
                return Err(LoadError::PackageImport {
                    path: import_path.clone(),
                    message: "Package imports are not supported on this host".into(),
                });
            }
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let resolved =
                    crate::packages::resolve_relative_from(base_dir, &import_path, local).map_err(
                        |error| LoadError::PackageImport {
                            path: import_path.clone(),
                            message: format!("{error:#}"),
                        },
                    )?;
                (resolved, local.cloned())
            }
            #[cfg(target_arch = "wasm32")]
            {
                (base_dir.join(&import_path), local.cloned())
            }
        };
        let imported =
            load_rune_document_from_path_inner(&resolved, sources, allow_tests, local.as_ref())?;
        merge_loaded(&mut doc, imported, sources)?;
    }

    let current = parse_rune_with_source(&stripped_content, Some(source_name.to_string()))
        .map_err(|source| LoadError::Parse {
            path: source_name.to_string(),
            source,
        })?;
    merge_loaded(&mut doc, current, sources)?;
    Ok(doc)
}

fn merge_loaded(
    doc: &mut RuneDocument,
    other: RuneDocument,
    _sources: &SourceTracking,
) -> Result<(), LoadError> {
    #[cfg(not(target_arch = "wasm32"))]
    for section in &other.sections {
        if let (Some(source), Some(existing)) = (
            section.source_file.as_ref(),
            doc.sections
                .iter()
                .find(|existing| existing.path == section.path),
        ) {
            if let Some(first) = &existing.source_file {
                let owner = |path: &str| {
                    let path = Path::new(path);
                    _sources
                        .local_owners
                        .get(path)
                        .cloned()
                        .or_else(|| crate::packages::package_owner(path))
                };
                let owner_a = owner(first);
                let owner_b = owner(source);
                if owner_a.is_some() && owner_b.is_some() && owner_a != owner_b {
                    return Err(LoadError::PackageCollision {
                        section: section.path.join("/"),
                        first: first.clone(),
                        second: source.clone(),
                    });
                }
            }
        }
    }
    doc.merge(other);
    Ok(())
}

pub(crate) fn extract_imports(
    content: &str,
    source_name: &str,
) -> Result<(Vec<String>, String), LoadError> {
    let mut imports = Vec::new();
    let mut stripped_lines = Vec::new();
    let mut imports_allowed = true;

    for line in content.lines() {
        let trimmed = line.trim();
        let is_top_level = !line.starts_with(' ') && !line.starts_with('\t');

        if is_top_level && trimmed.starts_with("import ") {
            if !imports_allowed {
                return Err(LoadError::InvalidImport {
                    path: source_name.to_string(),
                    message: "import declarations must appear before sections and other top-level content".to_string(),
                });
            }
            imports.push(parse_import_path(trimmed, source_name)?);
            stripped_lines.push(String::new());
            continue;
        }

        stripped_lines.push(line.to_string());

        if is_top_level && !trimmed.is_empty() && !trimmed.starts_with('#') {
            imports_allowed = false;
        }
    }

    Ok((imports, stripped_lines.join("\n")))
}

fn parse_import_path(line: &str, source_name: &str) -> Result<String, LoadError> {
    let rest = line["import ".len()..].trim();
    if rest.len() >= 2 && rest.starts_with('"') && rest.ends_with('"') {
        return Ok(rest[1..rest.len() - 1].to_string());
    }

    Err(LoadError::InvalidImport {
        path: source_name.to_string(),
        message: format!("expected import \"path\" but found `{}`", line),
    })
}

fn canonicalize_for_tracking(path: &Path) -> Result<PathBuf, LoadError> {
    if !path.exists() && path.extension().is_none() {
        let with_rune = path.with_extension("rune");
        if with_rune.exists() {
            return with_rune.canonicalize().map_err(|source| LoadError::Io {
                path: with_rune.display().to_string(),
                source,
            });
        }
    }
    path.canonicalize().map_err(|source| LoadError::Io {
        path: path.display().to_string(),
        source,
    })
}

fn parse_map_block<I: Iterator<Item = String>>(lines: &mut I) -> HashMap<String, Value> {
    let mut map = HashMap::new();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed == "}" {
            break;
        }
        if trimmed.contains('=') {
            let mut parts = trimmed.splitn(2, '=');
            let key = parts.next().unwrap().trim().to_string();
            let value_raw = parts.next().unwrap().trim();
            let value =
                if value_raw.starts_with('$') && value_raw.ends_with('$') && value_raw.len() > 2 {
                    let var_name = &value_raw[1..value_raw.len() - 1];
                    match std::env::var(var_name) {
                        Ok(val) => Value::String(val),
                        Err(_) => Value::String(String::new()),
                    }
                } else {
                    Value::String(unescape_string(value_raw.trim_matches('"')))
                };
            map.insert(key, value);
        }
    }
    map
}

fn resolve_series_path_mut<'a>(
    series: &'a mut HashMap<String, Vec<Value>>,
    path: &[String],
    auto_create: bool,
) -> Option<&'a mut Vec<Value>> {
    if path.is_empty() {
        return None;
    }
    let mut current_list = series.get_mut(&path[0])?;
    for nested_key in path.iter().skip(1) {
        if auto_create {
            let needs_map = match current_list.last() {
                Some(Value::Map(m)) => !m.contains_key(nested_key),
                _ => true,
            };
            if needs_map {
                if let Some(Value::Map(m)) = current_list.last_mut() {
                    m.insert(nested_key.clone(), Value::List(Vec::new()));
                } else {
                    let mut new_map = HashMap::new();
                    new_map.insert(nested_key.clone(), Value::List(Vec::new()));
                    current_list.push(Value::Map(new_map));
                }
            }
        }

        match current_list.last_mut() {
            Some(Value::Map(m)) => match m.get_mut(nested_key) {
                Some(Value::List(inner)) => {
                    current_list = inner;
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    Some(current_list)
}

pub(crate) fn brace_tree_depth(source: &str) -> i32 {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut line_start = true;
    let mut comment = false;
    for ch in source.chars() {
        if ch == '\n' {
            line_start = true;
            comment = false;
            continue;
        }
        if comment {
            continue;
        }
        if quote.is_none() && line_start && ch == '#' {
            comment = true;
            continue;
        }
        if !ch.is_whitespace() {
            line_start = false;
        }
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
        } else if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
        }
    }
    depth
}

fn closing_brace(source: &str, opening: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut line_start = false;
    let mut comment = false;
    for (offset, ch) in source[opening..].char_indices() {
        if ch == '\n' {
            line_start = true;
            comment = false;
            continue;
        }
        if comment {
            continue;
        }
        if quote.is_none() && line_start && ch == '#' {
            comment = true;
            continue;
        }
        if !ch.is_whitespace() {
            line_start = false;
        }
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
        } else if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(opening + offset);
            }
        }
    }
    None
}

fn standalone_source_text(line: &str) -> bool {
    let mut parts = line.trim().splitn(2, char::is_whitespace);
    let name = parts.next().unwrap_or("");
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '#' | '.'))
    {
        return false;
    }
    match parts.next().map(str::trim) {
        None | Some("") => true,
        Some(rest) => {
            (rest.starts_with('"') && rest.ends_with('"') && rest.len() >= 2)
                || rest.starts_with('.')
                || rest.starts_with('#')
        }
    }
}

pub fn parse_rune(input: &str) -> Result<RuneDocument, ParseError> {
    parse_rune_with_source(input, None)
}

pub fn parse_rune_with_source(
    input: &str,
    source_file: Option<String>,
) -> Result<RuneDocument, ParseError> {
    let mut sections: Vec<Section> = Vec::new();
    let mut current_section: Option<Section> = None;
    // Stack to manage nested series based on indentation.
    // Each entry tracks the indent level of the `key:` line and a path to the list location.
    // The path is represented as a vector of keys from the top-level series key to nested keys.
    let mut series_stack: Vec<(usize, Vec<String>)> = Vec::new();
    let mut current_records: Vec<Record> = Vec::new();
    let mut multiline_key: Option<String> = None;
    let mut multiline_buf: Vec<String> = Vec::new();
    let declarations =
        crate::source_syntax::sections(input, source_file.clone()).map_err(ParseError::General)?;
    for section in &declarations {
        crate::source_syntax::validate_arrows(&section.statements).map_err(|error| {
            ParseError::General(format!("@{}: {error}", section.path.join("/")))
        })?;
    }

    let lines_seen = std::cell::Cell::new(0usize);
    let mut lines = input
        .lines()
        .map(|l| l.to_string())
        .inspect(|_| lines_seen.set(lines_seen.get() + 1))
        .peekable();

    while let Some(mut raw) = lines.next() {
        let line_number = lines_seen.get();
        if multiline_key.is_none()
            && current_section.as_ref().is_some_and(|section| {
                section
                    .path
                    .first()
                    .is_some_and(|p| p == "Logic" || p == "Action")
            })
            && series_stack
                .iter()
                .any(|(indent, _)| raw.chars().take_while(|c| c.is_whitespace()).count() > *indent)
        {
            raw = collect_logic_continuation(raw, &mut lines).map_err(|error| match error {
                ParseError::General(message) => {
                    ParseError::General(format!("line {line_number}: {message}"))
                }
                other => other,
            })?;
        }
        let line = raw.trim_end();

        if line.is_empty() {
            if let Some(key) = multiline_key.take() {
                if let Some(sec) = current_section.as_mut() {
                    sec.kv.insert(key, Value::String(multiline_buf.join("\n")));
                }
                multiline_buf.clear();
            }
            continue;
        }

        if line.starts_with("#") {
            continue;
        }

        if line.starts_with("@") {
            if let Some(mut sec) = current_section.take() {
                if !current_records.is_empty() {
                    sec.records = current_records.clone();
                    current_records.clear();
                }
                sections.push(sec);
            }

            let path_str = &line[1..];
            let path: Vec<String> = path_str.split('/').map(|s| s.trim().to_string()).collect();

            current_section = Some(Section {
                path,
                kv: HashMap::new(),
                series: HashMap::new(),
                records: Vec::new(),
                mapper_config: None,
                source_file: source_file.clone(),
            });
            series_stack.clear();
            multiline_key = None;
            multiline_buf.clear();
            continue;
        }

        if let Some(key) = multiline_key.as_ref() {
            if line.trim().is_empty() {
                let key = key.clone();
                if let Some(sec) = current_section.as_mut() {
                    sec.kv.insert(key, Value::String(multiline_buf.join("\n")));
                }
                multiline_key = None;
                multiline_buf.clear();
            } else {
                multiline_buf.push(line.trim_start().to_string());
            }
            continue;
        }

        if let Some(sec) = current_section.as_mut() {
            // Determine indentation early to use in multiple checks
            let line_indent = raw.chars().take_while(|c| c.is_whitespace()).count();
            let is_indented_in_series = series_stack
                .iter()
                .any(|(series_indent, _)| line_indent > *series_indent);

            // Map block parsing: allowed anywhere, but only if NOT indented in a series
            // and only when the line opens a standalone block (`Key {`), not inline `{ ... }`
            if !is_indented_in_series && line.contains('{') {
                let brace_idx = crate::source_syntax::block_opening(line).or_else(|| {
                    let (index, _) = line.match_indices('{').next()?;
                    let key = line[..index].trim();
                    (is_valid_map_block_key(key) && !key.contains('=') && !key.contains(':'))
                        .then_some(index)
                });
                let is_map_block = brace_idx.is_some();

                if is_map_block {
                    let key = line[..brace_idx.unwrap()].trim().to_string();
                    if sec.path.first().is_some_and(|name| name == "Mapper") && key == "config" {
                        if sec.mapper_config.is_some() {
                            return Err(ParseError::General(
                                "duplicate mapper config block".into(),
                            ));
                        }
                        if !line[brace_idx.unwrap() + 1..].trim().is_empty() {
                            return Err(ParseError::General(
                                "mapper config must be a multiline block".into(),
                            ));
                        }
                        let mut config = HashMap::new();
                        let mut closed = false;
                        while let Some(config_line) = lines.next() {
                            let trimmed = config_line.trim();
                            if trimmed == "}" {
                                closed = true;
                                break;
                            }
                            if trimmed.is_empty() || trimmed.starts_with('#') {
                                continue;
                            }
                            let (name, value) = trimmed.split_once('=').ok_or_else(|| {
                                ParseError::General("invalid mapper config entry".into())
                            })?;
                            let name = name.trim();
                            let value = value.trim();
                            if name.is_empty() || value.is_empty() || config.contains_key(name) {
                                return Err(ParseError::General(format!(
                                    "invalid or duplicate mapper config entry `{name}`"
                                )));
                            }
                            config.insert(
                                name.to_string(),
                                Value::String(value.trim_matches('"').to_string()),
                            );
                        }
                        if !closed {
                            return Err(ParseError::General(
                                "unterminated mapper config block".into(),
                            ));
                        }
                        sec.mapper_config = Some(config);
                        continue;
                    }
                    // Collect map block lines
                    let mut block = line.to_string();
                    let mut depth = brace_tree_depth(&block[brace_idx.unwrap()..]);
                    while depth > 0 {
                        let map_line = lines.next().ok_or_else(|| {
                            ParseError::General(format!("line {line_number}: unclosed block"))
                        })?;
                        if map_line.starts_with('@') {
                            return Err(ParseError::General(format!(
                                "line {line_number}: unclosed block before {map_line}"
                            )));
                        }
                        block.push('\n');
                        block.push_str(&map_line);
                        depth = brace_tree_depth(&block[brace_idx.unwrap()..]);
                    }
                    if depth != 0 {
                        return Err(ParseError::General(format!(
                            "line {line_number}: unexpected closing brace"
                        )));
                    }
                    let opening = brace_idx.unwrap();
                    let closing = closing_brace(&block, opening).ok_or_else(|| {
                        ParseError::General(format!("line {line_number}: unclosed block"))
                    })?;
                    let map_lines: Vec<String> = block[opening + 1..closing]
                        .lines()
                        .map(str::to_string)
                        .collect();
                    let mut map_iter = map_lines.into_iter();
                    let map = parse_map_block(&mut map_iter);
                    if is_valid_map_block_key(&key) {
                        sec.kv.insert(key, Value::Map(map));
                    }
                    continue;
                }
            }

            // Multiline key: must be at end of line or followed only by whitespace
            // to avoid matching comparison operators like "if x > 1"
            if let Some(idx) = line.find('>') {
                let after_brace = &line[idx + 1..];
                if after_brace.trim().is_empty() {
                    let key = line[..idx].trim().to_string();
                    multiline_key = Some(key);
                    multiline_buf.clear();
                    continue;
                }
            }

            // Determine if this line starts a new nested block (ends with : or starts with if/else)
            let trimmed_line = line.trim_start();
            let starts_block = trimmed_line.ends_with(':')
                || (trimmed_line.starts_with("if ") && !trimmed_line.contains('='));
            let indent = raw.chars().take_while(|c| c.is_whitespace()).count();

            // A block start is a NEW series only if it's not indented within an active series
            // If there's an active series and this line is more indented, it's an ITEM in that series
            let is_series_declaration = if starts_block && !series_stack.is_empty() {
                // Check if this indentation is deeper than the current series level
                let current_series_indent = series_stack.last().map(|(ind, _)| *ind).unwrap_or(0);
                indent <= current_series_indent
            } else if starts_block {
                true
            } else {
                false
            };

            if is_series_declaration {
                // Start or continue a (possibly nested) series list
                let key = if trimmed_line.ends_with(':') {
                    trimmed_line[..trimmed_line.len() - 1].trim().to_string()
                } else {
                    trimmed_line.trim().to_string()
                };

                // Pop stack until we find a parent with smaller indent
                while let Some((parent_indent, _)) = series_stack.last() {
                    if indent <= *parent_indent {
                        series_stack.pop();
                    } else {
                        break;
                    }
                }

                if series_stack.is_empty() {
                    // Top-level series
                    if sec.path.first().is_some_and(|name| name == "Mapper")
                        && (sec.series.contains_key(&key) || sec.kv.contains_key(&key))
                    {
                        return Err(ParseError::General(format!(
                            "duplicate mapper field `{key}`"
                        )));
                    }
                    sec.series.entry(key.clone()).or_insert_with(Vec::new);
                    series_stack.push((indent, vec![key]));
                } else {
                    // Nested series under the current list's last element as a map
                    let path = series_stack.last().unwrap().1.clone();
                    let maybe_list = resolve_series_path_mut(&mut sec.series, &path, true);

                    if let Some(parent_list) = maybe_list {
                        // Push a new map with the nested key -> empty list
                        let mut nested = HashMap::new();
                        nested.insert(key.clone(), Value::List(Vec::new()));
                        parent_list.push(Value::Map(nested));

                        // Extend path with this new key and push to stack
                        let mut new_path = path.clone();
                        new_path.push(key);
                        series_stack.push((indent, new_path));
                    } else {
                        // If we cannot find parent list, fall back to creating a top-level series
                        sec.series.entry(key.clone()).or_insert_with(Vec::new);
                        series_stack.push((indent, vec![key]));
                    }
                }
                // Handle object assignment in series right after series start
                if is_object_assignment_line(line) {
                    if let Some((_, path)) = series_stack.last().cloned() {
                        if let Some(list) = resolve_series_path_mut(&mut sec.series, &path, false) {
                            let mut assignment = line.trim().to_string();
                            let mut depth: i32 = assignment
                                .chars()
                                .map(|c| match c {
                                    '{' => 1,
                                    '}' => -1,
                                    _ => 0,
                                })
                                .sum();
                            while depth > 0 {
                                if let Some(next_line) = lines.next() {
                                    depth += next_line
                                        .chars()
                                        .map(|c| match c {
                                            '{' => 1,
                                            '}' => -1,
                                            _ => 0,
                                        })
                                        .sum::<i32>();
                                    assignment.push_str("\n");
                                    assignment.push_str(next_line.trim_end());
                                } else {
                                    break;
                                }
                            }
                            list.push(Value::String(assignment));
                        }
                    }
                }
                // Series declaration line processed; skip indented content check
                continue;
            }

            // Handle list items for the current (potentially nested) series
            if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-') {
                // Determine the indentation of this item line (based on raw to preserve spaces/tabs)
                let item_indent = raw.chars().take_while(|c| c.is_whitespace()).count();

                // Check if this indented line is itself a block starter (e.g., "if" statement)
                let trimmed_indented = line.trim_start();
                let is_indented_block_start = trimmed_indented.ends_with(':')
                    || (trimmed_indented.starts_with("if ") && !trimmed_indented.contains('='));

                if is_indented_block_start {
                    // This is a nested block starter within the current series
                    // Pop stack until we find a parent with smaller indent
                    while let Some((parent_indent, _)) = series_stack.last() {
                        if item_indent <= *parent_indent {
                            series_stack.pop();
                        } else {
                            break;
                        }
                    }

                    if let Some((_, path)) = series_stack.last().cloned() {
                        let key = if trimmed_indented.ends_with(':') {
                            trimmed_indented[..trimmed_indented.len() - 1]
                                .trim()
                                .to_string()
                        } else {
                            trimmed_indented.trim().to_string()
                        };

                        // Find the parent list safely
                        let maybe_list = resolve_series_path_mut(&mut sec.series, &path, true);

                        if let Some(parent_list) = maybe_list {
                            // Push a new map with the nested key -> empty list
                            let mut nested = HashMap::new();
                            nested.insert(key.clone(), Value::List(Vec::new()));
                            parent_list.push(Value::Map(nested));

                            // Extend path and push to stack
                            let mut new_path = path.clone();
                            new_path.push(key);
                            series_stack.push((item_indent, new_path));
                        }
                    }
                    continue;
                }

                // If indentation decreased or returned to a parent level, move up the stack
                while let Some((parent_indent, _)) = series_stack.last() {
                    if item_indent <= *parent_indent {
                        series_stack.pop();
                    } else {
                        break;
                    }
                }

                if let Some((_, path)) = series_stack.last().cloned() {
                    // Compute the target list safely
                    let logic_expression = sec.path.first().is_some_and(|part| part == "Logic");
                    let executable_expression = logic_expression
                        || sec.path.first().is_some_and(|part| part == "Mapper")
                        || path.first().is_some_and(|part| {
                            matches!(part.as_str(), "run" | "setup" | "teardown")
                        });
                    let style_expression = sec.path.first().is_some_and(|part| part == "Style");
                    let maybe_list = resolve_series_path_mut(&mut sec.series, &path, false);

                    if let Some(list) = maybe_list {
                        // Logic expressions may span lines inside balanced containers/calls.
                        // Keep them as one statement, including arrays and method calls.
                        if executable_expression && expression_depth(line) > 0 {
                            let mut statement = line.trim().to_string();
                            while expression_depth(&statement) > 0 {
                                if lines.peek().is_none_or(|next| next.starts_with('@')) {
                                    break;
                                }
                                statement.push('\n');
                                statement.push_str(lines.next().unwrap().trim_end());
                            }
                            list.push(Value::String(statement));
                            continue;
                        }
                        // Robust handling: object assignment at any point in series
                        if !logic_expression && is_object_assignment_line(line) {
                            let mut assignment = line.trim().to_string();
                            let mut depth: i32 = assignment
                                .chars()
                                .map(|c| match c {
                                    '{' => 1,
                                    '}' => -1,
                                    _ => 0,
                                })
                                .sum();
                            while depth > 0 {
                                if let Some(next_line) = lines.next() {
                                    depth += next_line
                                        .chars()
                                        .map(|c| match c {
                                            '{' => 1,
                                            '}' => -1,
                                            _ => 0,
                                        })
                                        .sum::<i32>();
                                    assignment.push_str("\n");
                                    assignment.push_str(next_line.trim_end());
                                } else {
                                    break;
                                }
                            }
                            list.push(Value::String(assignment));
                            continue;
                        }
                        // CSS vendor/custom properties start with a hyphen, not a list marker.
                        let trimmed = line.trim_start();
                        let item_text = if trimmed.starts_with('-')
                            && (!style_expression
                                || trimmed.chars().nth(1).is_some_and(char::is_whitespace))
                        {
                            line.trim_start()[1..].trim().to_string()
                        } else {
                            line.trim().to_string()
                        };
                        list.push(Value::String(item_text));
                        continue;
                    }
                }
            } else {
                // Any other content ends the current series nesting
                series_stack.clear();
            }

            if line.starts_with('+') {
                let rec = Record { kv: HashMap::new() };
                current_records.push(rec);
            }

            // Handle `url bound to <var>` or `bound to <var>` syntax (e.g. in @Navigator)
            let trimmed_nav = line.trim();
            if let Some(target) = trimmed_nav
                .strip_prefix("url bound to ")
                .or_else(|| trimmed_nav.strip_prefix("bound to "))
            {
                let target = target.trim().to_string();
                if let Some(last) = current_records.last_mut() {
                    last.kv
                        .insert("bind".to_string(), Value::String(target.clone()));
                    last.kv.insert("url".to_string(), Value::String(target));
                } else {
                    sec.kv
                        .insert("bind".to_string(), Value::String(target.clone()));
                    sec.kv.insert("url".to_string(), Value::String(target));
                }
                continue;
            }

            if line.contains('=') && !is_indented_in_series {
                // Remove '+' from start if present
                let pline = if line.starts_with('+') {
                    line[1..].trim_start()
                } else {
                    line
                };
                let mut parts = pline.splitn(2, '=');
                let key = parts.next().unwrap().trim().to_string();
                let mut value_raw = parts.next().unwrap().trim().to_string();
                if sec.path.first().is_some_and(|name| name == "Mapper")
                    && (sec.kv.contains_key(&key) || sec.series.contains_key(&key))
                {
                    return Err(ParseError::General(format!(
                        "duplicate mapper field `{key}`"
                    )));
                }
                let values_array = matches!(sec.path.as_slice(), [name] | [name, _] if name == "Values")
                    && current_records.is_empty()
                    && value_raw.starts_with('[');

                // Handle multiline or inline object literal { ... }
                if looks_like_object_literal_start(&value_raw) {
                    let mut assignment = value_raw;
                    let mut depth: i32 = assignment
                        .chars()
                        .map(|c| match c {
                            '{' => 1,
                            '}' => -1,
                            _ => 0,
                        })
                        .sum();
                    while depth > 0 {
                        if let Some(next_line) = lines.next() {
                            depth += next_line
                                .chars()
                                .map(|c| match c {
                                    '{' => 1,
                                    '}' => -1,
                                    _ => 0,
                                })
                                .sum::<i32>();
                            assignment.push_str("\n");
                            assignment.push_str(next_line.trim_end());
                        } else {
                            break;
                        }
                    }
                    value_raw = assignment;
                }

                // Handle multiline array literal [ ... ]
                if value_raw.trim_start().starts_with('[') && expression_depth(&value_raw) > 0 {
                    let mut assignment = value_raw;
                    while expression_depth(&assignment) > 0 {
                        if let Some(next_line) = lines.next() {
                            assignment.push_str("\n");
                            assignment.push_str(next_line.trim_end());
                        } else {
                            break;
                        }
                    }
                    value_raw = assignment;
                }

                let value = if sec.path.first().is_some_and(|name| name == "Mapper") {
                    Value::String(value_raw)
                } else if value_raw.starts_with('(') && value_raw.ends_with(')') {
                    let inner = &value_raw[1..value_raw.len() - 1];
                    let items: Vec<Value> = inner
                        .split_whitespace()
                        .map(|s| {
                            if s.starts_with('$') && s.ends_with('$') && s.len() > 2 {
                                let var_name = &s[1..s.len() - 1];
                                match std::env::var(var_name) {
                                    Ok(val) => Value::String(val),
                                    Err(_) => Value::String(String::new()),
                                }
                            } else {
                                Value::String(s.to_string())
                            }
                        })
                        .collect();
                    Value::List(items)
                } else if (looks_like_object_literal_start(&value_raw)
                    && value_raw.trim_end().ends_with('}'))
                    || (values_array && value_raw.ends_with(']'))
                {
                    match serde_json::from_str::<serde_json::Value>(&value_raw) {
                        Ok(v) => json_to_ast_value(&v),
                        Err(_) if values_array && sec.path.len() == 1 => {
                            Value::String(unescape_string(&value_raw))
                        }
                        Err(_) if values_array => {
                            return Err(ParseError::General(format!(
                                "invalid array in @Values field `{key}`"
                            )))
                        }
                        Err(_) => Value::String(value_raw),
                    }
                } else if value_raw == "true" {
                    Value::Bool(true)
                } else if value_raw == "false" {
                    Value::Bool(false)
                } else if let Ok(n) = value_raw.parse::<f64>() {
                    Value::Number(n)
                } else {
                    // Check for $VAR$ syntax for env var substitution
                    if value_raw.starts_with('$') && value_raw.ends_with('$') && value_raw.len() > 2
                    {
                        let var_name = &value_raw[1..value_raw.len() - 1];
                        match std::env::var(var_name) {
                            Ok(val) => Value::String(val),
                            Err(_) => Value::String(String::new()),
                        }
                    } else {
                        Value::String(unescape_string(value_raw.trim_matches('"')))
                    }
                };

                if let Some(last) = current_records.last_mut() {
                    last.kv.insert(key, value);
                } else {
                    sec.kv.insert(key, value);
                }
                continue;
            }

            if line.contains('=') && line.contains('{') {
                // Handle object assignment as a single statement
                let mut assignment = line.to_string();
                while !assignment.trim_end().ends_with('}') {
                    if let Some(next_line) = lines.next() {
                        assignment.push_str("\n");
                        assignment.push_str(next_line.trim_end());
                    } else {
                        break;
                    }
                }
                // Add the full assignment as a string
                if let Some(last) = current_records.last_mut() {
                    last.kv
                        .insert("statement".to_string(), Value::String(assignment));
                } else {
                    sec.kv
                        .insert("statement".to_string(), Value::String(assignment));
                }
                continue;
            }

            // Handle bracket-list syntax: `key: [item1, item2, ...]`
            // Used for inline list declarations such as component props.
            if let Some(colon_idx) = line.find(':') {
                let key_part = line[..colon_idx].trim();
                let rest = line[colon_idx + 1..].trim();
                if !key_part.is_empty()
                    && !key_part.contains(' ')
                    && rest.starts_with('[')
                    && rest.ends_with(']')
                {
                    let inner = &rest[1..rest.len() - 1];
                    let items: Vec<Value> = inner
                        .split(',')
                        .map(|s| Value::String(s.trim().to_string()))
                        .filter(|v| matches!(v, Value::String(s) if !s.is_empty()))
                        .collect();
                    if let Some(last) = current_records.last_mut() {
                        last.kv.insert(key_part.to_string(), Value::List(items));
                    } else {
                        sec.kv.insert(key_part.to_string(), Value::List(items));
                    }
                    continue;
                }
            }

            // These declarations are retained in the ordered source tree.
            if crate::source_syntax::is_arrow_declaration(line) || standalone_source_text(line) {
                continue;
            }

            return Err(ParseError::General(format!("Unrecognized line: {}", line)));
        } else {
            return Err(ParseError::NoSection(line.to_string()));
        }
    }

    if let Some(mut sec) = current_section.take() {
        if !current_records.is_empty() {
            sec.records = current_records;
        }
        sections.push(sec);
    }

    for section in &mut sections {
        if matches!(section.path.as_slice(), [kind, mode] if kind == "Frontend" && mode == "rune-web")
        {
            if section
                .kv
                .get("type")
                .is_some_and(|value| value.as_str() != Some("rune-web"))
            {
                return Err(ParseError::General(
                    "@Frontend/rune-web requires type = rune-web when type is also specified"
                        .into(),
                ));
            }
            section.path.truncate(1);
            section
                .kv
                .insert("type".into(), Value::String("rune-web".into()));
        }
    }

    let mut document = RuneDocument::new(sections);
    document.declarations = declarations;
    Ok(document)
}

#[derive(Debug)]
pub enum ParsedLine {
    Assignment {
        var: String,
        expr: String,
    },
    Builtin {
        name: String,
        args: Vec<String>,
    },
    Object {
        var: String,
        fields: Vec<(String, String)>,
    },
    Comment,
    Raw(String),
}

pub fn parse_rune_line(line: &str) -> Result<ParsedLine, ParseError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(ParseError::General("Empty line".to_string()));
    }
    if line.starts_with('#') {
        return Ok(ParsedLine::Comment);
    }
    // Assignment: var = expr
    if let Some(eq_pos) = line.find('=') {
        // Ignore '==' or '!='
        let is_assignment = !line.contains("==") && !line.contains("!=");
        if is_assignment {
            let var = line[..eq_pos].trim().to_string();
            let expr = line[eq_pos + 1..].trim().to_string();
            // Object construction: var = { ... }
            if expr.starts_with('{') && expr.ends_with('}') {
                // Parse fields
                let fields_str = &expr[1..expr.len() - 1];
                let fields: Vec<(String, String)> = fields_str
                    .split(',')
                    .filter_map(|f| {
                        let parts: Vec<_> = f.split(':').collect();
                        if parts.len() == 2 {
                            Some((parts[0].trim().to_string(), parts[1].trim().to_string()))
                        } else {
                            None
                        }
                    })
                    .collect();
                return Ok(ParsedLine::Object { var, fields });
            }
            return Ok(ParsedLine::Assignment { var, expr });
        }
    }
    // Builtin: memory.get ... or similar
    let parts: Vec<_> = line.split_whitespace().collect();
    if !parts.is_empty() && parts[0].contains('.') {
        let name = parts[0].to_string();
        let args = parts[1..].iter().map(|s| s.to_string()).collect();
        return Ok(ParsedLine::Builtin { name, args });
    }
    // Raw line
    Ok(ParsedLine::Raw(line.to_string()))
}

fn looks_like_object_literal_start(value_raw: &str) -> bool {
    let trimmed = value_raw.trim_start();
    if !trimmed.starts_with('{') {
        return false;
    }

    let rest = trimmed[1..].trim_start();
    rest.is_empty()
        || rest.starts_with('"')
        || rest.starts_with('\'')
        || rest.starts_with('}')
        || rest
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
}

/// Quote-aware tokens for continuation boundaries and formatter equivalence.
/// Whitespace is insignificant between tokens, but never within quoted strings.
pub(crate) fn expression_tokens(source: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        let mut end = start + ch.len_utf8();
        if ch == '"' || ch == '\'' || ch == '`' {
            let mut escaped = false;
            for (index, next) in chars.by_ref() {
                end = index + next.len_utf8();
                if escaped {
                    escaped = false;
                } else if next == '\\' {
                    escaped = true;
                } else if next == ch {
                    break;
                }
            }
        } else if ch.is_ascii_digit()
            || (ch == '.' && chars.peek().is_some_and(|(_, next)| next.is_ascii_digit()))
        {
            let bytes = source.as_bytes();
            if ch == '0'
                && bytes
                    .get(end)
                    .is_some_and(|byte| matches!(byte, b'x' | b'X' | b'b' | b'B' | b'o' | b'O'))
            {
                end += 1;
                while bytes
                    .get(end)
                    .is_some_and(|byte| byte.is_ascii_hexdigit() || *byte == b'_')
                {
                    end += 1;
                }
            } else {
                while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                    end += 1;
                }
                if ch != '.' && bytes.get(end) == Some(&b'.') {
                    end += 1;
                    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                        end += 1;
                    }
                }
                if bytes
                    .get(end)
                    .is_some_and(|byte| matches!(byte, b'e' | b'E'))
                {
                    end += 1;
                    if bytes
                        .get(end)
                        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
                    {
                        end += 1;
                    }
                    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                        end += 1;
                    }
                }
            }
            while chars.peek().is_some_and(|(index, _)| *index < end) {
                chars.next();
            }
        } else if ch.is_alphanumeric() || ch == '_' || ch == '$' {
            while let Some(&(index, next)) = chars.peek() {
                if !next.is_alphanumeric() && next != '_' && next != '$' {
                    break;
                }
                end = index + next.len_utf8();
                chars.next();
            }
        } else if let Some(&(index, next)) = chars.peek() {
            if matches!(
                (ch, next),
                ('=', '=')
                    | ('!', '=')
                    | ('<', '=')
                    | ('>', '=')
                    | ('&', '&')
                    | ('|', '|')
                    | ('+', '=')
                    | ('-', '=')
                    | ('*', '=')
                    | ('/', '=')
                    | ('+', '+')
                    | ('-', '-')
                    | ('=', '>')
                    | ('?', '?')
                    | ('?', '.')
            ) {
                end = index + next.len_utf8();
                chars.next();
                if next == '='
                    && matches!(ch, '=' | '!')
                    && chars.peek().is_some_and(|(_, c)| *c == '=')
                {
                    end += 1;
                    chars.next();
                }
            }
        }
        tokens.push(&source[start..end]);
    }
    tokens
}

pub(crate) fn expression_depth(source: &str) -> i32 {
    expression_tokens(source)
        .iter()
        .map(|token| match *token {
            "{" | "[" | "(" => 1,
            "}" | "]" | ")" => -1,
            _ => 0,
        })
        .sum()
}

/// Join explicitly continued Logic statements before indentation is interpreted as blocks.
pub(crate) fn collect_logic_continuation<I>(
    mut line: String,
    lines: &mut std::iter::Peekable<I>,
) -> Result<String, ParseError>
where
    I: Iterator<Item = String>,
{
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let trimmed = line.trim();
    if trimmed.starts_with('#') {
        return Ok(line);
    }
    let is_if = trimmed.starts_with("if ");
    let tokens = expression_tokens(trimmed);
    let is_assignment = tokens
        .iter()
        .any(|token| matches!(*token, "=" | "+=" | "-=" | "*=" | "/="));
    if !is_if && !is_assignment {
        return Ok(line);
    }
    let mut continued = false;
    loop {
        let tokens = expression_tokens(&line);
        let last = tokens.last().copied().unwrap_or("");
        let (questions, colons) = top_level_ternary_tokens(&tokens);
        let pending_ternary = questions > colons;
        let header_complete =
            is_if && last == ":" && expression_depth(&line) == 0 && colons > questions;
        if header_complete {
            break;
        }
        let required = matches!(last, "=" | "+=" | "-=" | "*=" | "/=" | "||" | "&&" | "?")
            || (last == ":" && questions > 0 && colons <= questions)
            || (is_if && expression_depth(&line) > 0)
            || (continued && expression_depth(&line) > 0);
        let next = lines.peek();
        let next_text = next.map(|s| s.trim()).unwrap_or("");
        let starts_operator = next_text.starts_with("||")
            || next_text.starts_with("&&")
            || (next_text.starts_with('?') && !next_text.starts_with("??"))
            || (pending_ternary && next_text.starts_with(':'));
        if continued && pending_ternary && !required && !starts_operator {
            return Err(ParseError::General(format!(
                "Expected an indented `:` continuation after `{}`",
                line.trim()
            )));
        }
        if !required && !starts_operator {
            break;
        }
        let valid = next.is_some_and(|next| {
            !next.trim().is_empty()
                && !next.trim_start().starts_with('#')
                && next.chars().take_while(|c| c.is_whitespace()).count() > indent
        });
        if !valid {
            if required || starts_operator {
                return Err(ParseError::General(format!(
                    "Expected an indented continuation after `{}`",
                    line.trim()
                )));
            }
            break;
        }
        line.push(' ');
        line.push_str(lines.next().unwrap().trim());
        continued = true;
    }
    Ok(line)
}

fn top_level_ternary_tokens(tokens: &[&str]) -> (usize, usize) {
    let mut depth = 0i32;
    let mut questions = 0usize;
    let mut colons = 0usize;
    for token in tokens {
        match *token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "?" if depth == 0 => questions += 1,
            ":" if depth == 0 => colons += 1,
            _ => {}
        }
    }
    (questions, colons)
}

fn is_object_assignment_line(line: &str) -> bool {
    line.find('=')
        .map(|eq_idx| looks_like_object_literal_start(&line[eq_idx + 1..]))
        .unwrap_or(false)
}

fn is_valid_map_block_key(key: &str) -> bool {
    !key.is_empty()
        && !matches!(key, "return" | "local" | "let")
        && !key.contains(' ')
        && !key.contains('/')
        && !key.contains('(')
}
