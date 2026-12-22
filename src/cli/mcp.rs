use anyhow::{anyhow, Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use reqwest::header::{CACHE_CONTROL, ETAG, IF_NONE_MATCH, USER_AGENT};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const DEFAULT_INDEX_URL: &str = "https://vectrune.com/docs-index.json";
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const DEFAULT_CACHE_MAX_AGE_SECS: u64 = 3600;

pub fn command() -> Command {
    Command::new("mcp")
        .about("Run a local read-only Model Context Protocol (MCP) server over stdio for Vectrune docs")
        .arg(
            Arg::new("index")
                .long("index")
                .value_name("PATH")
                .env("VECTRUNE_DOCS_INDEX")
                .help("Load docs-index.json from a local file instead of fetching remotely"),
        )
        .arg(
            Arg::new("url")
                .long("url")
                .value_name("URL")
                .env("VECTRUNE_DOCS_INDEX_URL")
                .default_value(DEFAULT_INDEX_URL)
                .help("Remote docs-index.json URL to fetch and cache"),
        )
        .arg(
            Arg::new("cache-dir")
                .long("cache-dir")
                .value_name("DIR")
                .help("Directory used to cache downloaded docs-index.json and HTTP metadata"),
        )
        .arg(
            Arg::new("offline")
                .long("offline")
                .action(ArgAction::SetTrue)
                .help("Use only the local file or cached docs-index.json without network requests"),
        )
        .arg(
            Arg::new("refresh")
                .long("refresh")
                .action(ArgAction::SetTrue)
                .help("Revalidate the remote docs-index.json even when the local cache is still fresh"),
        )
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsIndex {
    pub schema_version: u32,
    pub site_url: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub docs_url: String,
    pub counts: DocsCounts,
    #[serde(default)]
    pub coverage: HashMap<String, String>,
    pub chapters: Vec<DocsChapter>,
    pub entries: Vec<DocsEntry>,
    pub guides: Vec<DocsGuide>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsCounts {
    pub primary_entries: usize,
    pub field_entries: usize,
    pub total_entries: usize,
    pub chapters: usize,
    pub guides: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsChapter {
    pub id: String,
    pub title: String,
    pub description: String,
    pub url: String,
    pub entry_count: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsParameter {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsField {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub default: String,
    pub description: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub category: String,
    pub category_title: String,
    pub runtime: String,
    pub signature: String,
    pub summary: String,
    #[serde(default)]
    pub parameters: Vec<DocsParameter>,
    #[serde(default)]
    pub returns: String,
    #[serde(default)]
    pub errors: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub fields: Vec<DocsField>,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub help: Option<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsGuideLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsGuideSection {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub paragraphs: Vec<String>,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub source_code: Option<String>,
    #[serde(default)]
    pub links: Vec<DocsGuideLink>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DocsGuide {
    pub route: String,
    pub label: String,
    pub title: String,
    pub description: String,
    pub url: String,
    #[serde(default)]
    pub sections: Vec<DocsGuideSection>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct CacheMeta {
    url: String,
    etag: Option<String>,
    fetched_at_unix: u64,
    max_age_secs: u64,
}

pub async fn run(args: &ArgMatches) -> Result<()> {
    let index = load_docs_index(
        args.get_one::<String>("index").map(PathBuf::from),
        args.get_one::<String>("url")
            .map(String::as_str)
            .unwrap_or(DEFAULT_INDEX_URL),
        args.get_one::<String>("cache-dir").map(PathBuf::from),
        args.get_flag("offline"),
        args.get_flag("refresh"),
    )
    .await?;

    serve_stdio(&index).await
}

fn default_cache_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CACHE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("vectrune");
        }
    }
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data).join("vectrune").join("cache");
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".cache").join("vectrune");
        }
    }
    env::temp_dir().join("vectrune-cache")
}

fn cache_paths(cache_dir: &Path, url: &str) -> (PathBuf, PathBuf) {
    if url == DEFAULT_INDEX_URL {
        (
            cache_dir.join("docs-index.json"),
            cache_dir.join("docs-index.meta.json"),
        )
    } else {
        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let digest = format!("{:x}", hasher.finalize());
        let stem = format!("docs-index-{}", &digest[..12]);
        (
            cache_dir.join(format!("{stem}.json")),
            cache_dir.join(format!("{stem}.meta.json")),
        )
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_max_age(cache_control: Option<&str>) -> u64 {
    let Some(header) = cache_control else {
        return DEFAULT_CACHE_MAX_AGE_SECS;
    };
    for part in header.split(',') {
        let trimmed = part.trim().to_ascii_lowercase();
        if trimmed == "no-store" || trimmed == "no-cache" {
            return 0;
        }
        if let Some(rest) = trimmed.strip_prefix("max-age=") {
            if let Ok(secs) = rest.trim().parse::<u64>() {
                return secs;
            }
        }
    }
    DEFAULT_CACHE_MAX_AGE_SECS
}

fn read_cached(data_path: &Path, meta_path: &Path) -> Option<(DocsIndex, Option<CacheMeta>)> {
    let raw = fs::read_to_string(data_path).ok()?;
    let index: DocsIndex = serde_json::from_str(&raw).ok()?;
    let meta = fs::read_to_string(meta_path)
        .ok()
        .and_then(|m| serde_json::from_str::<CacheMeta>(&m).ok());
    Some((index, meta))
}

async fn load_docs_index(
    local_path: Option<PathBuf>,
    url: &str,
    cache_dir_override: Option<PathBuf>,
    offline: bool,
    refresh: bool,
) -> Result<DocsIndex> {
    if let Some(path) = local_path {
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read local docs index at {}", path.display()))?;
        let index: DocsIndex = serde_json::from_str(&raw)
            .with_context(|| format!("Failed to parse docs index JSON at {}", path.display()))?;
        return Ok(index);
    }

    let cache_dir = cache_dir_override.unwrap_or_else(default_cache_dir);
    let (data_path, meta_path) = cache_paths(&cache_dir, url);
    let cached = read_cached(&data_path, &meta_path);

    if let Some((ref index, ref meta)) = cached {
        if offline {
            return Ok(index.clone());
        }
        if !refresh {
            if let Some(m) = meta {
                let age = now_unix().saturating_sub(m.fetched_at_unix);
                if age < m.max_age_secs {
                    return Ok(index.clone());
                }
            }
        }
    } else if offline {
        return Err(anyhow!(
            "No cached docs index found at {}. Run online once or pass --index <path/to/docs-index.json>.",
            data_path.display()
        ));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .context("Failed to construct HTTP client")?;

    let mut req = client.get(url).header(
        USER_AGENT,
        format!("vectrune-mcp/{}", env!("CARGO_PKG_VERSION")),
    );

    if let Some((_, Some(ref meta))) = cached {
        if let Some(ref etag) = meta.etag {
            req = req.header(IF_NONE_MATCH, etag);
        }
    }

    match req.send().await {
        Ok(resp) if resp.status() == StatusCode::NOT_MODIFIED => {
            if let Some((index, prev_meta)) = cached {
                let max_age = parse_max_age(
                    resp.headers()
                        .get(CACHE_CONTROL)
                        .and_then(|v| v.to_str().ok()),
                );
                let etag = resp
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(String::from)
                    .or_else(|| prev_meta.and_then(|m| m.etag));
                let meta = CacheMeta {
                    url: url.to_string(),
                    etag,
                    fetched_at_unix: now_unix(),
                    max_age_secs: max_age,
                };
                let _ = fs::create_dir_all(&cache_dir);
                let _ = fs::write(&meta_path, serde_json::to_string_pretty(&meta)?);
                return Ok(index);
            }
            Err(anyhow!("Received 304 Not Modified without a local cache"))
        }
        Ok(resp) if resp.status().is_success() => {
            let etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let max_age = parse_max_age(
                resp.headers()
                    .get(CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok()),
            );
            let body = resp
                .text()
                .await
                .with_context(|| format!("Failed to read response body from {url}"))?;
            let index: DocsIndex = serde_json::from_str(&body)
                .with_context(|| format!("Failed to parse docs-index.json from {url}"))?;
            if let Err(err) = fs::create_dir_all(&cache_dir)
                .and_then(|_| fs::write(&data_path, &body))
                .and_then(|_| {
                    let meta = CacheMeta {
                        url: url.to_string(),
                        etag,
                        fetched_at_unix: now_unix(),
                        max_age_secs: max_age,
                    };
                    fs::write(
                        &meta_path,
                        serde_json::to_string_pretty(&meta).unwrap_or_default(),
                    )
                })
            {
                eprintln!("vectrune mcp: warning: failed to update cache: {err}");
            }
            Ok(index)
        }
        Ok(resp) => {
            if let Some((index, _)) = cached {
                eprintln!(
                    "vectrune mcp: warning: {url} returned HTTP {}; using cached docs index",
                    resp.status()
                );
                Ok(index)
            } else {
                Err(anyhow!(
                    "Failed to fetch {url}: HTTP {}. Pass --index <path/to/docs-index.json> to use a local build.",
                    resp.status()
                ))
            }
        }
        Err(err) => {
            if let Some((index, _)) = cached {
                eprintln!(
                    "vectrune mcp: warning: failed to reach {url} ({err}); using cached docs index"
                );
                Ok(index)
            } else {
                Err(anyhow!(
                    "Failed to fetch {url}: {err}. Pass --index <path/to/docs-index.json> to use a local build."
                ))
            }
        }
    }
}

async fn serve_stdio(index: &DocsIndex) -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut reader = BufReader::new(stdin);
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line).await?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle_jsonrpc_line(index, trimmed) {
            let mut out = serde_json::to_string(&response)?;
            out.push('\n');
            stdout.write_all(out.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

pub fn handle_jsonrpc_line(index: &DocsIndex, line: &str) -> Option<Value> {
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {
                    "code": -32700,
                    "message": format!("Parse error: {err}")
                }
            }));
        }
    };
    handle_jsonrpc_value(index, &request)
}

pub fn handle_jsonrpc_value(index: &DocsIndex, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = match request.get("method").and_then(Value::as_str) {
        Some(m) => m,
        None => {
            return id.map(|req_id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32600, "message": "Invalid Request: missing method" }
                })
            });
        }
    };

    // JSON-RPC notifications have no id and must not receive a response.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let req_id = id.unwrap();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => {
            let client_version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            let negotiated = match client_version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => client_version,
                _ => DEFAULT_PROTOCOL_VERSION,
            };
            Ok(json!({
                "protocolVersion": negotiated,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "vectrune-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => handle_tool_call(index, &params),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    match result {
        Ok(payload) => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": payload
        })),
        Err((code, message)) => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": code, "message": message }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "search_vectrune_docs",
            "description": "Search the Vectrune reference manual (functions, declarations, fields, aliases, Rune-Web commands, and CLI options). Filter optionally by runtime or chapter.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search query (function name, declaration, field, alias, or keywords)."
                    },
                    "runtime": {
                        "type": "string",
                        "description": "Optional runtime filter substring (e.g. 'Native', 'Rune-Web', 'CLI', 'Pixel')."
                    },
                    "chapter": {
                        "type": "string",
                        "description": "Optional chapter ID or title (e.g. 'native', 'web', 'declarations', 'cli', 'language')."
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of results to return (default 10, max 50).",
                        "minimum": 1,
                        "maximum": 50
                    }
                },
                "required": ["query"]
            },
            "annotations": {
                "readOnlyHint": true,
                "idempotentHint": true,
                "openWorldHint": false
            }
        },
        {
            "name": "get_vectrune_entry",
            "description": "Fetch the full reference entry for a Vectrune symbol, alias, ID, or declaration field (e.g. 'memory.set', '@BackgroundJob', '@BackgroundJob.mode', 'increment', '++').",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Exact entry name, alias, ID, or '<Entry>.<field>' name."
                    }
                },
                "required": ["name"]
            },
            "annotations": {
                "readOnlyHint": true,
                "idempotentHint": true,
                "openWorldHint": false
            }
        },
        {
            "name": "list_vectrune_guides",
            "description": "List all Vectrune conceptual and walkthrough guides with their route, summary, section titles, and canonical URL.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": {
                "readOnlyHint": true,
                "idempotentHint": true,
                "openWorldHint": false
            }
        },
        {
            "name": "get_vectrune_guide",
            "description": "Fetch the full content of a Vectrune guide (including runnable Rune examples and CLI commands) by route or label.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "route": {
                        "type": "string",
                        "description": "Guide route or label (e.g. 'docs/getting-started', 'rest', 'Quickstart', 'storage')."
                    }
                },
                "required": ["route"]
            },
            "annotations": {
                "readOnlyHint": true,
                "idempotentHint": true,
                "openWorldHint": false
            }
        }
    ])
}

fn handle_tool_call(
    index: &DocsIndex,
    params: &Value,
) -> std::result::Result<Value, (i32, String)> {
    let tool_name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "Missing tool name".to_string()))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match tool_name {
        "search_vectrune_docs" => {
            let query = arguments
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let runtime = arguments
                .get("runtime")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let chapter = arguments
                .get("chapter")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let limit = arguments
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(10)
                .clamp(1, 50) as usize;
            let text = tool_search_docs(index, query, runtime, chapter, limit);
            Ok(json!({
                "content": [{ "type": "text", "text": text }],
                "isError": false
            }))
        }
        "get_vectrune_entry" => {
            let name = arguments
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if name.is_empty() {
                return Ok(json!({
                    "content": [{ "type": "text", "text": "Parameter 'name' is required." }],
                    "isError": true
                }));
            }
            match tool_get_entry(index, name) {
                Some(text) => Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": false
                })),
                None => Ok(json!({
                    "content": [{ "type": "text", "text": format!("No Vectrune reference entry found for '{name}'. Try search_vectrune_docs to find matching symbols.") }],
                    "isError": true
                })),
            }
        }
        "list_vectrune_guides" => {
            let text = tool_list_guides(index);
            Ok(json!({
                "content": [{ "type": "text", "text": text }],
                "isError": false
            }))
        }
        "get_vectrune_guide" => {
            let route = arguments
                .get("route")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if route.is_empty() {
                return Ok(json!({
                    "content": [{ "type": "text", "text": "Parameter 'route' is required." }],
                    "isError": true
                }));
            }
            match tool_get_guide(index, route) {
                Some(text) => Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": false
                })),
                None => Ok(json!({
                    "content": [{ "type": "text", "text": format!("No Vectrune guide found for '{route}'. Call list_vectrune_guides to see available guides.") }],
                    "isError": true
                })),
            }
        }
        _ => Err((-32602, format!("Unknown tool: {tool_name}"))),
    }
}

struct SearchHit {
    score: i32,
    name: String,
    kind: &'static str,
    category_title: String,
    runtime: String,
    signature: String,
    summary: String,
    url: String,
}

fn tool_search_docs(
    index: &DocsIndex,
    query: &str,
    runtime_filter: Option<&str>,
    chapter_filter: Option<&str>,
    limit: usize,
) -> String {
    let q_lower = query.to_lowercase();
    let terms: Vec<&str> = q_lower.split_whitespace().collect();
    let runtime_lower = runtime_filter.map(str::to_lowercase);
    let chapter_lower = chapter_filter.map(str::to_lowercase);

    let mut hits: Vec<SearchHit> = Vec::new();

    for entry in &index.entries {
        if let Some(ref ch) = chapter_lower {
            if entry.category.to_lowercase() != *ch
                && !entry.category_title.to_lowercase().contains(ch.as_str())
            {
                continue;
            }
        }
        if let Some(ref rt) = runtime_lower {
            if !entry.runtime.to_lowercase().contains(rt.as_str()) {
                continue;
            }
        }

        let name_lower = entry.name.to_lowercase();
        let searchable = format!(
            "{} {} {} {} {} {} {} {} {}",
            entry.name,
            entry.id,
            entry.aliases.join(" "),
            entry.signature,
            entry.summary,
            entry.returns,
            entry.errors,
            entry.notes.join(" "),
            entry.runtime
        )
        .to_lowercase();

        if terms.iter().all(|term| searchable.contains(term)) {
            let mut score = 0;
            if !q_lower.is_empty() {
                if name_lower == q_lower || entry.id.to_lowercase() == q_lower {
                    score += 1000;
                } else if entry.aliases.iter().any(|a| a.to_lowercase() == q_lower) {
                    score += 500;
                } else if name_lower.starts_with(&q_lower) {
                    score += 200;
                }
                for term in &terms {
                    if name_lower.contains(term) {
                        score += 40;
                    }
                    if entry.summary.to_lowercase().contains(term) {
                        score += 10;
                    }
                }
            }
            hits.push(SearchHit {
                score,
                name: entry.name.clone(),
                kind: "entry",
                category_title: entry.category_title.clone(),
                runtime: entry.runtime.clone(),
                signature: entry.signature.clone(),
                summary: entry.summary.clone(),
                url: entry.url.clone(),
            });
        }

        for field in &entry.fields {
            let full_name = format!("{}.{}", entry.name, field.name);
            let full_lower = full_name.to_lowercase();
            let field_searchable = format!(
                "{} {} {} {} {} {}",
                full_name,
                field.name,
                field.field_type,
                field.default,
                field.description,
                entry.runtime
            )
            .to_lowercase();
            if terms.iter().all(|term| field_searchable.contains(term)) {
                let mut score = 0;
                if !q_lower.is_empty() {
                    if full_lower == q_lower {
                        score += 950;
                    } else if field.name.to_lowercase() == q_lower {
                        score += 400;
                    } else if full_lower.starts_with(&q_lower) {
                        score += 150;
                    }
                    for term in &terms {
                        if full_lower.contains(term) {
                            score += 30;
                        }
                    }
                }
                hits.push(SearchHit {
                    score,
                    name: full_name,
                    kind: "field",
                    category_title: entry.category_title.clone(),
                    runtime: entry.runtime.clone(),
                    signature: format!(
                        "{} = {} (default: {})",
                        field.name, field.field_type, field.default
                    ),
                    summary: field.description.clone(),
                    url: field.url.clone(),
                });
            }
        }
    }

    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    let total = hits.len();
    hits.truncate(limit);

    if hits.is_empty() {
        return format!(
            "No matching Vectrune reference entries found for query '{}'.",
            query
        );
    }

    let mut out = format!(
        "Found {total} matching entries (showing {}):\n\n",
        hits.len()
    );
    for (idx, hit) in hits.iter().enumerate() {
        out.push_str(&format!(
            "{}. **{}** ({}) — {} · {}\n   Signature: `{}`\n   {}\n   URL: {}\n\n",
            idx + 1,
            hit.name,
            hit.kind,
            hit.category_title,
            hit.runtime,
            hit.signature,
            hit.summary,
            hit.url
        ));
    }
    out.trim_end().to_string()
}

fn format_entry(entry: &DocsEntry) -> String {
    let mut out = format!("# {}\n\n", entry.name);
    out.push_str(&format!(
        "- **Chapter:** {} (`{}`)\n",
        entry.category_title, entry.category
    ));
    out.push_str(&format!("- **Runtime:** {}\n", entry.runtime));
    out.push_str(&format!("- **URL:** {}\n", entry.url));
    if !entry.aliases.is_empty() {
        let aliases = entry
            .aliases
            .iter()
            .map(|a| format!("`{a}`"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("- **Aliases:** {aliases}\n"));
    }
    out.push_str(&format!(
        "\n```rune\n{}\n```\n\n{}\n",
        entry.signature, entry.summary
    ));

    if !entry.parameters.is_empty() {
        out.push_str("\n## Parameters\n");
        for p in &entry.parameters {
            out.push_str(&format!("- `{}`: {}\n", p.name, p.description));
        }
    }
    if !entry.returns.is_empty() {
        out.push_str(&format!("\n## Returns / Effects\n{}\n", entry.returns));
    }
    if !entry.errors.is_empty() {
        out.push_str(&format!("\n## Errors / Edge Cases\n{}\n", entry.errors));
    }
    if !entry.fields.is_empty() {
        out.push_str("\n## Fields\n");
        for f in &entry.fields {
            out.push_str(&format!(
                "- `{}` (`{}`, default: `{}`): {} — {}\n",
                f.name, f.field_type, f.default, f.description, f.url
            ));
        }
    }
    if !entry.notes.is_empty() {
        out.push_str("\n## Notes & Limits\n");
        for note in &entry.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }
    if !entry.example.is_empty() {
        out.push_str(&format!(
            "\n## Example\n```rune\n{}\n```\n",
            entry.example.trim_end()
        ));
    }
    if let Some(ref help) = entry.help {
        out.push_str(&format!(
            "\n## Command Help\n```text\n{}\n```\n",
            help.trim_end()
        ));
    }
    if !entry.sources.is_empty() {
        out.push_str(&format!(
            "\n## Implementation Sources\n{}\n",
            entry
                .sources
                .iter()
                .map(|s| format!("`{s}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.trim_end().to_string()
}

fn tool_get_entry(index: &DocsIndex, name: &str) -> Option<String> {
    let needle = name.to_lowercase();

    // 1. Exact primary entry name or ID
    if let Some(entry) = index
        .entries
        .iter()
        .find(|e| e.name.to_lowercase() == needle || e.id.to_lowercase() == needle)
    {
        return Some(format_entry(entry));
    }

    // 2. Exact alias match
    if let Some(entry) = index
        .entries
        .iter()
        .find(|e| e.aliases.iter().any(|a| a.to_lowercase() == needle))
    {
        return Some(format_entry(entry));
    }

    // 3. Exact `<Entry>.<field>` match
    for entry in &index.entries {
        for field in &entry.fields {
            let full = format!("{}.{}", entry.name, field.name).to_lowercase();
            if full == needle {
                return Some(format!(
                    "# {}.{}\n\n- **Parent:** {} ({})\n- **Chapter:** {}\n- **Runtime:** {}\n- **Type:** `{}`\n- **Default:** `{}`\n- **URL:** {}\n\n{}\n",
                    entry.name,
                    field.name,
                    entry.name,
                    entry.url,
                    entry.category_title,
                    entry.runtime,
                    field.field_type,
                    field.default,
                    field.url,
                    field.description
                ));
            }
        }
    }

    None
}

fn tool_list_guides(index: &DocsIndex) -> String {
    let mut out = format!("Vectrune Guides ({} total):\n\n", index.guides.len());
    for guide in &index.guides {
        out.push_str(&format!(
            "- **{}** (`{}`) — {}\n  {}\n  URL: {}\n",
            guide.label, guide.route, guide.title, guide.description, guide.url
        ));
        if !guide.sections.is_empty() {
            let titles = guide
                .sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            out.push_str(&format!("  Sections: {titles}\n"));
        }
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn tool_get_guide(index: &DocsIndex, route: &str) -> Option<String> {
    let needle = route.trim_matches('/').to_lowercase();
    let guide = index.guides.iter().find(|g| {
        let r = g.route.to_lowercase();
        r == needle
            || r.strip_prefix("docs/")
                .map(|s| s == needle)
                .unwrap_or(false)
            || g.label.to_lowercase() == needle
            || g.title.to_lowercase() == needle
    })?;

    let mut out = format!("# {}\n\n", guide.title);
    out.push_str(&format!("- **Label:** {}\n", guide.label));
    out.push_str(&format!("- **Route:** `{}`\n", guide.route));
    out.push_str(&format!("- **URL:** {}\n\n", guide.url));
    out.push_str(&format!("{}\n", guide.description));

    for section in &guide.sections {
        out.push_str(&format!("\n## {}\n\n", section.title));
        for p in &section.paragraphs {
            out.push_str(p);
            out.push_str("\n\n");
        }
        for item in &section.items {
            out.push_str(&format!("- {item}\n"));
        }
        if !section.items.is_empty() {
            out.push('\n');
        }
        if let Some(ref code) = section.source_code {
            if let Some(ref path) = section.source_path {
                out.push_str(&format!("Source (`{path}`):\n"));
            }
            out.push_str(&format!("```rune\n{}\n```\n\n", code.trim_end()));
        }
        if let Some(ref cmd) = section.command {
            out.push_str(&format!("```sh\n{}\n```\n\n", cmd.trim_end()));
        }
        for link in &section.links {
            out.push_str(&format!("- [{}]({})\n", link.label, link.url));
        }
    }
    Some(out.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_index() -> DocsIndex {
        DocsIndex {
            schema_version: 1,
            site_url: "https://vectrune.com".to_string(),
            base: "/".to_string(),
            docs_url: "https://vectrune.com/docs/".to_string(),
            counts: DocsCounts {
                primary_entries: 2,
                field_entries: 1,
                total_entries: 3,
                chapters: 2,
                guides: 1,
            },
            coverage: HashMap::new(),
            chapters: vec![
                DocsChapter {
                    id: "native".to_string(),
                    title: "Native functions".to_string(),
                    description: "Builtins dispatched by the Rust server.".to_string(),
                    url: "https://vectrune.com/docs/library/native/".to_string(),
                    entry_count: 1,
                },
                DocsChapter {
                    id: "declarations".to_string(),
                    title: "Application declarations".to_string(),
                    description: "Named sections.".to_string(),
                    url: "https://vectrune.com/docs/library/declarations/".to_string(),
                    entry_count: 1,
                },
            ],
            entries: vec![
                DocsEntry {
                    id: "memory-set".to_string(),
                    name: "memory.set".to_string(),
                    aliases: vec!["set-memory".to_string()],
                    category: "native".to_string(),
                    category_title: "Native functions".to_string(),
                    runtime: "Native / server".to_string(),
                    signature: "memory.set <key> <value>".to_string(),
                    summary: "Write a value into shared native memory.".to_string(),
                    parameters: vec![DocsParameter {
                        name: "key".to_string(),
                        description: "Memory path.".to_string(),
                    }],
                    returns: "Updates shared memory.".to_string(),
                    errors: "None.".to_string(),
                    notes: vec!["Server only.".to_string()],
                    fields: vec![],
                    example: "memory.set count 1".to_string(),
                    help: None,
                    sources: vec!["src/builtins.rs".to_string()],
                    url: "https://vectrune.com/docs/library/native/#memory-set".to_string(),
                },
                DocsEntry {
                    id: "background-job".to_string(),
                    name: "@BackgroundJob".to_string(),
                    aliases: vec![],
                    category: "declarations".to_string(),
                    category_title: "Application declarations".to_string(),
                    runtime: "Experimental native REST and GraphQL CLI servers".to_string(),
                    signature: "@BackgroundJob/name".to_string(),
                    summary: "Run a supervised background job.".to_string(),
                    parameters: vec![],
                    returns: String::new(),
                    errors: String::new(),
                    notes: vec![],
                    fields: vec![DocsField {
                        name: "mode".to_string(),
                        field_type: "once | interval".to_string(),
                        default: "required".to_string(),
                        description: "Explicit scheduling mode.".to_string(),
                        url: "https://vectrune.com/docs/library/declarations/#background-job--mode"
                            .to_string(),
                    }],
                    example: String::new(),
                    help: None,
                    sources: vec!["src/background_jobs/mod.rs".to_string()],
                    url: "https://vectrune.com/docs/library/declarations/#background-job"
                        .to_string(),
                },
            ],
            guides: vec![DocsGuide {
                route: "docs/getting-started".to_string(),
                label: "Quickstart".to_string(),
                title: "Build a REST API in Vectrune".to_string(),
                description: "Create a declarative REST API.".to_string(),
                url: "https://vectrune.com/docs/getting-started/".to_string(),
                sections: vec![DocsGuideSection {
                    id: "install".to_string(),
                    title: "1. Install".to_string(),
                    paragraphs: vec!["Install via Homebrew.".to_string()],
                    items: vec![],
                    command: Some("vectrune --version".to_string()),
                    source_path: None,
                    source_code: None,
                    links: vec![],
                }],
            }],
        }
    }

    #[test]
    fn jsonrpc_initialize_and_tools_list() {
        let index = sample_index();
        let init = handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        )
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "vectrune-mcp");

        // Notifications return None
        assert!(handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .is_none());

        let tools =
            handle_jsonrpc_line(&index, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
                .unwrap();
        let list = tools["result"]["tools"].as_array().unwrap();
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn search_and_get_entry_and_guide() {
        let index = sample_index();
        let search = handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_vectrune_docs","arguments":{"query":"memory","runtime":"Native"}}}"#,
        )
        .unwrap();
        let text = search["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("memory.set"));
        assert!(text.contains("https://vectrune.com/docs/library/native/#memory-set"));

        let by_alias = handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_vectrune_entry","arguments":{"name":"set-memory"}}}"#,
        )
        .unwrap();
        assert!(by_alias["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# memory.set"));

        let by_field = handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_vectrune_entry","arguments":{"name":"@BackgroundJob.mode"}}}"#,
        )
        .unwrap();
        assert!(by_field["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("once | interval"));

        let guide = handle_jsonrpc_line(
            &index,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_vectrune_guide","arguments":{"route":"getting-started"}}}"#,
        )
        .unwrap();
        assert!(guide["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Build a REST API in Vectrune"));
    }

    #[test]
    fn parse_cache_control_max_age() {
        assert_eq!(parse_max_age(Some("public, max-age=600")), 600);
        assert_eq!(parse_max_age(Some("no-cache")), 0);
        assert_eq!(parse_max_age(None), DEFAULT_CACHE_MAX_AGE_SECS);
    }
}
