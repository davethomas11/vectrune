use crate::apps::rest::{add_token_endpoints, apply_route_layers, auth};
use crate::builtins::Context;
use crate::core::{execute_steps_outcome, AppState, StepOutcome};
use crate::rune_ast::{RuneDocument, Section, Value as RuneValue};
use crate::util::{log, LogLevel};
use anyhow::{anyhow, Context as _, Result};
use axum::{
    extract::Extension,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde_json::{json, Map, Value as JsonValue};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tower_http::cors::{Any, CorsLayer};

const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone)]
pub struct McpParam {
    pub name: String,
    pub param_type: String,
    pub required: bool,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct McpTool {
    pub name: String,
    pub title: Option<String>,
    pub description: String,
    pub input_schema: JsonValue,
    pub required_params: Vec<String>,
    pub annotations: Option<JsonValue>,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
    pub steps: Vec<RuneValue>,
}

#[derive(Debug, Clone)]
pub struct McpResource {
    pub name: String,
    pub uri: String,
    pub is_template: bool,
    pub description: Option<String>,
    pub mime_type: String,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
    pub steps: Vec<RuneValue>,
}

#[derive(Debug, Clone)]
pub struct McpPrompt {
    pub name: String,
    pub description: Option<String>,
    pub arguments: Vec<McpParam>,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
    pub steps: Vec<RuneValue>,
}

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub name: String,
    pub version: String,
    pub instructions: Option<String>,
    #[allow(dead_code)]
    pub transport: McpTransport,
    pub endpoint: String,
    pub tools: Vec<McpTool>,
    pub resources: Vec<McpResource>,
    pub prompts: Vec<McpPrompt>,
}

#[derive(Clone)]
struct McpRuntime {
    state: AppState,
    config: Arc<McpServerConfig>,
}

/// Resolves the effective transport for an `@App type = MCP` document.
/// Precedence: CLI `--transport` > `@App transport` > HTTP if port/host/endpoint set > stdio.
pub fn resolve_transport(
    doc: &RuneDocument,
    cli_transport: Option<&str>,
    cli_host_or_port: bool,
) -> Result<McpTransport> {
    if let Some(raw) = cli_transport {
        return parse_transport(raw);
    }
    if let Some(app) = doc.get_section("App") {
        if let Some(val) = app.kv.get("transport") {
            let s = val
                .as_str()
                .ok_or_else(|| anyhow!("@App transport must be \"stdio\" or \"http\""))?;
            return parse_transport(s);
        }
        if cli_host_or_port
            || app.kv.contains_key("port")
            || app.kv.contains_key("host")
            || app.kv.contains_key("endpoint")
        {
            return Ok(McpTransport::Http);
        }
    } else if cli_host_or_port {
        return Ok(McpTransport::Http);
    }
    Ok(McpTransport::Stdio)
}

fn parse_transport(raw: &str) -> Result<McpTransport> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "stdio" => Ok(McpTransport::Stdio),
        "http" | "streamable-http" => Ok(McpTransport::Http),
        other => Err(anyhow!(
            "Unsupported MCP transport '{}'. Expected 'stdio' or 'http'.",
            other
        )),
    }
}

/// Compiles and validates an `@App type = MCP` document.
pub fn compile(doc: &RuneDocument) -> Result<McpServerConfig> {
    let app = doc.get_section("App").context("MCP app requires @App")?;
    let name = app
        .kv
        .get("name")
        .and_then(RuneValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("vectrune-mcp-server")
        .to_string();
    let version = app
        .kv
        .get("version")
        .map(rune_value_to_display)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1.0.0".to_string());
    let instructions = match app.kv.get("instructions") {
        Some(v) => Some(
            v.as_str()
                .ok_or_else(|| anyhow!("@App instructions must be a string"))?
                .to_string(),
        ),
        None => None,
    };
    let transport = resolve_transport(doc, None, false)?;
    let endpoint = match app.kv.get("endpoint") {
        Some(v) => {
            let s = v
                .as_str()
                .ok_or_else(|| anyhow!("@App endpoint must be a string"))?
                .trim();
            if s.is_empty() {
                return Err(anyhow!("@App endpoint cannot be empty"));
            }
            if s.starts_with('/') {
                s.to_string()
            } else {
                format!("/{s}")
            }
        }
        None => "/mcp".to_string(),
    };

    let schemas = crate::core::extract_schemas(doc);
    let mut tools = Vec::new();
    let mut tool_names = HashSet::new();
    let mut resources = Vec::new();
    let mut resource_uris = HashSet::new();
    let mut prompts = Vec::new();
    let mut prompt_names = HashSet::new();

    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("MCP") {
            continue;
        }
        let kind = section
            .path
            .get(1)
            .map(String::as_str)
            .ok_or_else(|| anyhow!("@MCP section requires a kind: @MCP/Tool/<name>, @MCP/Resource/<name>, or @MCP/Prompt/<name>"))?;

        match kind.to_ascii_lowercase().as_str() {
            "tool" => {
                let tool = compile_tool(section, &schemas)?;
                if !tool_names.insert(tool.name.clone()) {
                    return Err(anyhow!("Duplicate @MCP/Tool name '{}'", tool.name));
                }
                tools.push(tool);
            }
            "resource" => {
                let resource = compile_resource(section)?;
                if !resource_uris.insert(resource.uri.clone()) {
                    return Err(anyhow!("Duplicate @MCP/Resource uri '{}'", resource.uri));
                }
                resources.push(resource);
            }
            "prompt" => {
                let prompt = compile_prompt(section)?;
                if !prompt_names.insert(prompt.name.clone()) {
                    return Err(anyhow!("Duplicate @MCP/Prompt name '{}'", prompt.name));
                }
                prompts.push(prompt);
            }
            other => {
                return Err(anyhow!(
                    "Unknown @MCP section kind '{}'. Expected Tool, Resource, or Prompt.",
                    other
                ));
            }
        }
    }

    Ok(McpServerConfig {
        name,
        version,
        instructions,
        transport,
        endpoint,
        tools,
        resources,
        prompts,
    })
}

fn rune_value_to_display(v: &RuneValue) -> String {
    match v {
        RuneValue::String(s) => s.trim().to_string(),
        RuneValue::Number(n) => {
            if n.fract() == 0.0 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            }
        }
        RuneValue::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn compile_tool(section: &Section, schemas: &HashMap<String, Section>) -> Result<McpTool> {
    let default_name = if section.path.len() >= 3 {
        Some(section.path[2..].join("/"))
    } else {
        None
    };
    let name = section
        .kv
        .get("name")
        .and_then(RuneValue::as_str)
        .map(|s| s.trim().to_string())
        .or(default_name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("@MCP/Tool requires a name (e.g. @MCP/Tool/my_tool)"))?;

    let steps = section.series.get("run").cloned().unwrap_or_default();
    if steps.is_empty() {
        return Err(anyhow!("@MCP/Tool/{} requires a run: block", name));
    }

    let description = section
        .kv
        .get("description")
        .and_then(RuneValue::as_str)
        .unwrap_or("")
        .to_string();
    let title = section
        .kv
        .get("title")
        .and_then(RuneValue::as_str)
        .map(str::to_string);

    let (input_schema, required_params) = build_tool_input_schema(section, &name, schemas)?;

    let mut ann = Map::new();
    if let Some(ref t) = title {
        ann.insert("title".into(), json!(t));
    }
    if let Some(RuneValue::Bool(v)) = section.kv.get("read_only") {
        ann.insert("readOnlyHint".into(), json!(*v));
    }
    if let Some(RuneValue::Bool(v)) = section.kv.get("destructive") {
        ann.insert("destructiveHint".into(), json!(*v));
    }
    if let Some(RuneValue::Bool(v)) = section.kv.get("idempotent") {
        ann.insert("idempotentHint".into(), json!(*v));
    }
    if let Some(RuneValue::Bool(v)) = section.kv.get("open_world") {
        ann.insert("openWorldHint".into(), json!(*v));
    }
    let annotations = if ann.is_empty() {
        None
    } else {
        Some(JsonValue::Object(ann))
    };

    Ok(McpTool {
        name,
        title,
        description,
        input_schema,
        required_params,
        annotations,
        roles: auth::string_list(section.kv.get("roles")),
        scopes: auth::string_list(section.kv.get("scopes")),
        steps,
    })
}

fn build_tool_input_schema(
    section: &Section,
    tool_name: &str,
    schemas: &HashMap<String, Section>,
) -> Result<(JsonValue, Vec<String>)> {
    // Allow explicit full JSON Schema via `input_schema = {...}`
    if let Some(raw_schema) = section.kv.get("input_schema") {
        let json_val = raw_schema.to_json();
        if !json_val.is_object() {
            return Err(anyhow!(
                "@MCP/Tool/{} input_schema must be a JSON object",
                tool_name
            ));
        }
        let required = json_val
            .get("required")
            .and_then(JsonValue::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(JsonValue::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        return Ok((json_val, required));
    }

    let mut properties = Map::new();
    let mut required = Vec::new();

    // Optional @Schema reference via `input = SchemaName`
    if let Some(schema_ref) = section.kv.get("input").and_then(RuneValue::as_str) {
        let schema_name = schema_ref.trim().trim_start_matches('#');
        let schema_sec = schemas.get(schema_name).ok_or_else(|| {
            anyhow!(
                "@MCP/Tool/{} references unknown @Schema/{}",
                tool_name,
                schema_name
            )
        })?;
        let mut field_names: Vec<&String> = schema_sec.kv.keys().collect();
        field_names.sort();
        for field_name in field_names {
            let field_val = &schema_sec.kv[field_name];
            let type_str = field_val.as_str().unwrap_or("string").trim();
            let (clean_type, is_opt) = match type_str.strip_suffix('?') {
                Some(t) => (t.trim(), true),
                None => (type_str, false),
            };
            properties.insert(
                field_name.clone(),
                json_schema_for_type(clean_type, schemas),
            );
            if !is_opt {
                required.push(field_name.clone());
            }
        }
    }

    // Inline `params:` series entries
    if let Some(param_lines) = section.series.get("params") {
        for line_val in param_lines {
            let Some(raw) = line_val.as_str() else {
                continue;
            };
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let param = parse_param_line(trimmed).with_context(|| {
                format!(
                    "Invalid parameter in @MCP/Tool/{}: '{}'",
                    tool_name, trimmed
                )
            })?;
            let mut prop = json_schema_for_type(&param.param_type, schemas);
            if let (Some(desc), Some(obj)) = (&param.description, prop.as_object_mut()) {
                obj.insert("description".into(), json!(desc));
            }
            if param.required && !required.contains(&param.name) {
                required.push(param.name.clone());
            } else if !param.required {
                required.retain(|r| r != &param.name);
            }
            properties.insert(param.name, prop);
        }
    }

    let mut schema = Map::new();
    schema.insert("type".into(), json!("object"));
    schema.insert("properties".into(), JsonValue::Object(properties));
    if !required.is_empty() {
        schema.insert("required".into(), json!(required));
    }

    Ok((JsonValue::Object(schema), required))
}

fn json_schema_for_type(type_name: &str, schemas: &HashMap<String, Section>) -> JsonValue {
    match type_name.trim().to_ascii_lowercase().as_str() {
        "string" | "str" | "text" => json!({ "type": "string" }),
        "integer" | "int" => json!({ "type": "integer" }),
        "number" | "float" | "num" => json!({ "type": "number" }),
        "bool" | "boolean" => json!({ "type": "boolean" }),
        "array" | "list" => json!({ "type": "array" }),
        "object" | "map" | "json" => json!({ "type": "object" }),
        other => {
            if let Some(schema_sec) = schemas.get(type_name.trim()) {
                let mut props = Map::new();
                let mut req = Vec::new();
                let mut keys: Vec<&String> = schema_sec.kv.keys().collect();
                keys.sort();
                for k in keys {
                    let t = schema_sec.kv[k].as_str().unwrap_or("string").trim();
                    let (clean, opt) = match t.strip_suffix('?') {
                        Some(c) => (c.trim(), true),
                        None => (t, false),
                    };
                    props.insert(k.clone(), json_schema_for_type(clean, schemas));
                    if !opt {
                        req.push(k.clone());
                    }
                }
                let mut obj = Map::new();
                obj.insert("type".into(), json!("object"));
                obj.insert("properties".into(), JsonValue::Object(props));
                if !req.is_empty() {
                    obj.insert("required".into(), json!(req));
                }
                JsonValue::Object(obj)
            } else if other.starts_with("array<") && other.ends_with('>') {
                let inner = &type_name.trim()[6..type_name.trim().len() - 1];
                json!({
                    "type": "array",
                    "items": json_schema_for_type(inner, schemas)
                })
            } else {
                json!({ "type": "string" })
            }
        }
    }
}

/// Parses a parameter declaration line:
/// - `query: string "Search term"`
/// - `limit?: integer "Max results"`
/// - `title: string (required) "Note title"`
/// - `tags: array (optional) "Tags"`
/// - `name = string`
pub fn parse_param_line(line: &str) -> Result<McpParam> {
    // Split off optional trailing quoted description
    let (head, description) = extract_trailing_quoted(line)?;
    let head = head.trim();

    let (raw_name, raw_rest) = if let Some(idx) = head.find(':') {
        (&head[..idx], &head[idx + 1..])
    } else if let Some(idx) = head.find('=') {
        (&head[..idx], &head[idx + 1..])
    } else {
        // Bare name defaults to string
        (head, "string")
    };

    let raw_name = raw_name.trim();
    let (name, mut required) = match raw_name.strip_suffix('?') {
        Some(n) => (n.trim().to_string(), false),
        None => (raw_name.to_string(), true),
    };
    if name.is_empty() {
        return Err(anyhow!("Parameter name cannot be empty"));
    }

    let mut rest = raw_rest.trim().to_string();
    if let Some(stripped) = rest.strip_suffix("(optional)") {
        required = false;
        rest = stripped.trim().to_string();
    } else if let Some(stripped) = rest.strip_suffix("(required)") {
        required = true;
        rest = stripped.trim().to_string();
    }
    if let Some(stripped) = rest.strip_suffix('?') {
        required = false;
        rest = stripped.trim().to_string();
    }

    let param_type = if rest.is_empty() {
        "string".to_string()
    } else {
        rest
    };

    Ok(McpParam {
        name,
        param_type,
        required,
        description,
    })
}

fn extract_trailing_quoted(input: &str) -> Result<(&str, Option<String>)> {
    let trimmed = input.trim();
    let Some(quote) = trimmed.chars().last().filter(|&c| c == '"' || c == '\'') else {
        return Ok((trimmed, None));
    };
    let bytes = trimmed.as_bytes();
    let mut i = bytes.len().saturating_sub(2);
    loop {
        if bytes[i] as char == quote {
            let mut backslashes = 0;
            let mut j = i;
            while j > 0 && bytes[j - 1] == b'\\' {
                backslashes += 1;
                j -= 1;
            }
            if backslashes % 2 == 0 {
                let inner = &trimmed[i + 1..trimmed.len() - 1];
                let unescaped = inner
                    .replace("\\\"", "\"")
                    .replace("\\'", "'")
                    .replace("\\\\", "\\");
                return Ok((trimmed[..i].trim_end(), Some(unescaped)));
            }
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    Err(anyhow!("Unterminated description string in '{}'", input))
}

fn compile_resource(section: &Section) -> Result<McpResource> {
    let default_name = if section.path.len() >= 3 {
        Some(section.path[2..].join("/"))
    } else {
        None
    };
    let name = section
        .kv
        .get("name")
        .and_then(RuneValue::as_str)
        .map(|s| s.trim().to_string())
        .or(default_name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("@MCP/Resource requires a name (e.g. @MCP/Resource/notes)"))?;

    let uri = section
        .kv
        .get("uri")
        .and_then(RuneValue::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("@MCP/Resource/{} requires a uri = \"...\" field", name))?;

    let steps = section.series.get("run").cloned().unwrap_or_default();
    if steps.is_empty() {
        return Err(anyhow!("@MCP/Resource/{} requires a run: block", name));
    }

    let description = section
        .kv
        .get("description")
        .and_then(RuneValue::as_str)
        .map(str::to_string);
    let mime_type = section
        .kv
        .get("mime_type")
        .or_else(|| section.kv.get("mimeType"))
        .and_then(RuneValue::as_str)
        .unwrap_or("text/plain")
        .to_string();
    let is_template = uri.contains('{') && uri.contains('}');

    Ok(McpResource {
        name,
        uri,
        is_template,
        description,
        mime_type,
        roles: auth::string_list(section.kv.get("roles")),
        scopes: auth::string_list(section.kv.get("scopes")),
        steps,
    })
}

fn compile_prompt(section: &Section) -> Result<McpPrompt> {
    let default_name = if section.path.len() >= 3 {
        Some(section.path[2..].join("/"))
    } else {
        None
    };
    let name = section
        .kv
        .get("name")
        .and_then(RuneValue::as_str)
        .map(|s| s.trim().to_string())
        .or(default_name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("@MCP/Prompt requires a name (e.g. @MCP/Prompt/summarize)"))?;

    let steps = section.series.get("run").cloned().unwrap_or_default();
    if steps.is_empty() {
        return Err(anyhow!("@MCP/Prompt/{} requires a run: block", name));
    }

    let description = section
        .kv
        .get("description")
        .and_then(RuneValue::as_str)
        .map(str::to_string);

    let mut arguments = Vec::new();
    if let Some(param_lines) = section.series.get("params") {
        for line_val in param_lines {
            let Some(raw) = line_val.as_str() else {
                continue;
            };
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let param = parse_param_line(trimmed).with_context(|| {
                format!("Invalid parameter in @MCP/Prompt/{}: '{}'", name, trimmed)
            })?;
            arguments.push(param);
        }
    }

    Ok(McpPrompt {
        name,
        description,
        arguments,
        roles: auth::string_list(section.kv.get("roles")),
        scopes: auth::string_list(section.kv.get("scopes")),
        steps,
    })
}

async fn initialize_app_state(state: &AppState) -> Result<()> {
    crate::core::initialize_memory_from_doc(&state.doc, &state.path).await;
    if let Some(app_sec) = state.doc.get_section("App") {
        if let Some(run_steps) = app_sec.series.get("run") {
            let mut ctx = Context::new();
            match execute_steps_outcome(state.clone(), run_steps, &mut ctx).await {
                StepOutcome::Completed | StepOutcome::Responded(200..=299, _) => {}
                StepOutcome::Responded(code, msg) => {
                    return Err(anyhow!("@App run failed with status {code}: {msg}"));
                }
                StepOutcome::Failed(msg) => {
                    return Err(anyhow!("@App run failed: {msg}"));
                }
            }
        }
    }
    Ok(())
}

/// Runs an `@App type = MCP` application over stdio (line-delimited JSON-RPC 2.0).
pub async fn run_stdio(state: AppState) -> Result<()> {
    crate::util::set_log_stderr();
    let config = Arc::new(compile(&state.doc)?);
    initialize_app_state(&state).await?;

    let runtime = McpRuntime { state, config };
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut reader = BufReader::new(stdin);
    let mut line = String::new();

    log(
        LogLevel::Info,
        &format!(
            "Vectrune MCP server '{}' v{} listening on stdio ({} tools, {} resources, {} prompts)",
            runtime.config.name,
            runtime.config.version,
            runtime.config.tools.len(),
            runtime.config.resources.len(),
            runtime.config.prompts.len(),
        ),
    );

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
        let response = handle_jsonrpc_text(&runtime, trimmed, None).await;
        if let Some(resp_val) = response {
            let mut out = serde_json::to_string(&resp_val)?;
            out.push('\n');
            stdout.write_all(out.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

/// Builds an Axum Streamable HTTP router for an `@App type = MCP` application.
pub async fn build_mcp_router(state: AppState) -> Router {
    let config = match compile(&state.doc) {
        Ok(cfg) => Arc::new(cfg),
        Err(err) => {
            let message = format!("MCP configuration error: {err}");
            return Router::new().fallback(move || {
                let msg = message.clone();
                async move { (StatusCode::INTERNAL_SERVER_ERROR, msg) }
            });
        }
    };

    if let Err(err) = initialize_app_state(&state).await {
        let message = format!("MCP initialization error: {err}");
        return Router::new().fallback(move || {
            let msg = message.clone();
            async move { (StatusCode::INTERNAL_SERVER_ERROR, msg) }
        });
    }

    let endpoint = config.endpoint.clone();
    let runtime = McpRuntime {
        state: state.clone(),
        config: config.clone(),
    };

    let post_runtime = runtime.clone();
    let post_handler =
        move |auth_ext: Option<Extension<auth::AuthContext>>, headers: HeaderMap, body: String| {
            let runtime = post_runtime.clone();
            async move {
                let auth_ctx = auth_ext.map(|Extension(c)| c);
                handle_http_post(&runtime, headers, body, auth_ctx).await
            }
        };

    let info_config = config.clone();
    let get_handler = move || {
        let cfg = info_config.clone();
        async move {
            let body = json!({
                "name": cfg.name,
                "version": cfg.version,
                "protocol": "mcp",
                "protocolVersion": DEFAULT_PROTOCOL_VERSION,
                "transport": "streamable-http",
                "endpoint": cfg.endpoint,
                "tools": cfg.tools.len(),
                "resources": cfg.resources.len(),
                "prompts": cfg.prompts.len(),
            });
            (
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                )],
                serde_json::to_string_pretty(&body).unwrap_or_default(),
            )
        }
    };

    let delete_handler = || async { StatusCode::NO_CONTENT };

    let auth_schemes = auth::extract_auth_schemes(&state.doc);
    let app_section = state.doc.get_section("App");

    let default_auth_names = app_section
        .and_then(|s| s.kv.get("default_auth"))
        .map(|v| auth::string_list(Some(v)))
        .unwrap_or_default();

    let mcp_auth_policy = if !default_auth_names.is_empty()
        && !(default_auth_names.len() == 1 && default_auth_names[0].eq_ignore_ascii_case("none"))
    {
        let schemes: Vec<auth::AuthScheme> = default_auth_names
            .iter()
            .filter_map(|n| auth_schemes.get(n).cloned())
            .collect();
        if schemes.is_empty() {
            None
        } else {
            Some(auth::RouteAuthPolicy {
                schemes,
                required_roles: Vec::new(),
                required_scopes: Vec::new(),
            })
        }
    } else {
        None
    };

    let app_limiter = auth::parse_rate_limit(app_section.and_then(|s| s.kv.get("rate_limit")))
        .map(auth::RateLimiter::new);

    let mcp_route = apply_route_layers(
        Router::new().route(
            &endpoint,
            get(get_handler).post(post_handler).delete(delete_handler),
        ),
        mcp_auth_policy,
        app_limiter.clone(),
    );

    let mut router = add_token_endpoints(mcp_route, &auth_schemes, app_limiter);

    if let Some(cors_val) = app_section.and_then(|s| s.kv.get("cors")) {
        let cors = match cors_val {
            RuneValue::Bool(true) => Some(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any),
            ),
            RuneValue::Bool(false) => None,
            other => {
                let origins: Vec<HeaderValue> = auth::string_list(Some(other))
                    .into_iter()
                    .filter_map(|o| HeaderValue::from_str(&o).ok())
                    .collect();
                if origins.is_empty() {
                    None
                } else {
                    Some(
                        CorsLayer::new()
                            .allow_origin(origins)
                            .allow_methods(Any)
                            .allow_headers(Any),
                    )
                }
            }
        };
        if let Some(layer) = cors {
            router = router.layer(layer);
        }
    }

    router
}

async fn handle_http_post(
    runtime: &McpRuntime,
    headers: HeaderMap,
    body: String,
    auth_ctx: Option<auth::AuthContext>,
) -> Response {
    let protocol_header = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .filter(|v| SUPPORTED_PROTOCOL_VERSIONS.contains(v))
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);

    let response = handle_jsonrpc_text(runtime, body.trim(), auth_ctx.as_ref()).await;

    match response {
        Some(payload) => {
            let mut resp = (
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                )],
                serde_json::to_string(&payload).unwrap_or_default(),
            )
                .into_response();
            if let Ok(val) = HeaderValue::from_str(protocol_header) {
                resp.headers_mut().insert("mcp-protocol-version", val);
            }
            resp
        }
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn handle_jsonrpc_text(
    runtime: &McpRuntime,
    raw: &str,
    auth_ctx: Option<&auth::AuthContext>,
) -> Option<JsonValue> {
    let parsed: JsonValue = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": JsonValue::Null,
                "error": {
                    "code": -32700,
                    "message": format!("Parse error: {err}")
                }
            }));
        }
    };

    // Support JSON-RPC 2.0 batch requests
    if let Some(batch) = parsed.as_array() {
        if batch.is_empty() {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": JsonValue::Null,
                "error": {
                    "code": -32600,
                    "message": "Invalid Request: empty batch"
                }
            }));
        }
        let mut responses = Vec::new();
        for item in batch {
            if let Some(resp) = handle_jsonrpc_value(runtime, item, auth_ctx).await {
                responses.push(resp);
            }
        }
        if responses.is_empty() {
            None
        } else {
            Some(JsonValue::Array(responses))
        }
    } else {
        handle_jsonrpc_value(runtime, &parsed, auth_ctx).await
    }
}

async fn handle_jsonrpc_value(
    runtime: &McpRuntime,
    request: &JsonValue,
    auth_ctx: Option<&auth::AuthContext>,
) -> Option<JsonValue> {
    let id = request.get("id").cloned();
    let method = match request.get("method").and_then(JsonValue::as_str) {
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

    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }

    let req_id = id.unwrap();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => Ok(handle_initialize(&runtime.config, &params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(handle_tools_list(&runtime.config)),
        "tools/call" => handle_tool_call(runtime, &params, auth_ctx).await,
        "resources/list" => Ok(handle_resources_list(&runtime.config)),
        "resources/templates/list" => Ok(handle_resource_templates_list(&runtime.config)),
        "resources/read" => handle_resource_read(runtime, &params, auth_ctx).await,
        "prompts/list" => Ok(handle_prompts_list(&runtime.config)),
        "prompts/get" => handle_prompt_get(runtime, &params, auth_ctx).await,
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

fn handle_initialize(config: &McpServerConfig, params: &JsonValue) -> JsonValue {
    let client_version = params
        .get("protocolVersion")
        .and_then(JsonValue::as_str)
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);
    let negotiated = if SUPPORTED_PROTOCOL_VERSIONS.contains(&client_version) {
        client_version
    } else {
        DEFAULT_PROTOCOL_VERSION
    };

    let mut capabilities = Map::new();
    if !config.tools.is_empty() {
        capabilities.insert("tools".into(), json!({}));
    }
    if !config.resources.is_empty() {
        capabilities.insert("resources".into(), json!({}));
    }
    if !config.prompts.is_empty() {
        capabilities.insert("prompts".into(), json!({}));
    }

    let mut result = Map::new();
    result.insert("protocolVersion".into(), json!(negotiated));
    result.insert("capabilities".into(), JsonValue::Object(capabilities));
    result.insert(
        "serverInfo".into(),
        json!({
            "name": config.name,
            "version": config.version,
        }),
    );
    if let Some(ref instructions) = config.instructions {
        result.insert("instructions".into(), json!(instructions));
    }
    JsonValue::Object(result)
}

fn handle_tools_list(config: &McpServerConfig) -> JsonValue {
    let tools: Vec<JsonValue> = config
        .tools
        .iter()
        .map(|tool| {
            let mut obj = Map::new();
            obj.insert("name".into(), json!(tool.name));
            if let Some(ref title) = tool.title {
                obj.insert("title".into(), json!(title));
            }
            obj.insert("description".into(), json!(tool.description));
            obj.insert("inputSchema".into(), tool.input_schema.clone());
            if let Some(ref ann) = tool.annotations {
                obj.insert("annotations".into(), ann.clone());
            }
            JsonValue::Object(obj)
        })
        .collect();
    json!({ "tools": tools })
}

fn handle_resources_list(config: &McpServerConfig) -> JsonValue {
    let resources: Vec<JsonValue> = config
        .resources
        .iter()
        .filter(|r| !r.is_template)
        .map(|r| {
            let mut obj = Map::new();
            obj.insert("uri".into(), json!(r.uri));
            obj.insert("name".into(), json!(r.name));
            if let Some(ref desc) = r.description {
                obj.insert("description".into(), json!(desc));
            }
            obj.insert("mimeType".into(), json!(r.mime_type));
            JsonValue::Object(obj)
        })
        .collect();
    json!({ "resources": resources })
}

fn handle_resource_templates_list(config: &McpServerConfig) -> JsonValue {
    let templates: Vec<JsonValue> = config
        .resources
        .iter()
        .filter(|r| r.is_template)
        .map(|r| {
            let mut obj = Map::new();
            obj.insert("uriTemplate".into(), json!(r.uri));
            obj.insert("name".into(), json!(r.name));
            if let Some(ref desc) = r.description {
                obj.insert("description".into(), json!(desc));
            }
            obj.insert("mimeType".into(), json!(r.mime_type));
            JsonValue::Object(obj)
        })
        .collect();
    json!({ "resourceTemplates": templates })
}

fn handle_prompts_list(config: &McpServerConfig) -> JsonValue {
    let prompts: Vec<JsonValue> = config
        .prompts
        .iter()
        .map(|p| {
            let mut obj = Map::new();
            obj.insert("name".into(), json!(p.name));
            if let Some(ref desc) = p.description {
                obj.insert("description".into(), json!(desc));
            }
            if !p.arguments.is_empty() {
                let args: Vec<JsonValue> = p
                    .arguments
                    .iter()
                    .map(|a| {
                        let mut arg = Map::new();
                        arg.insert("name".into(), json!(a.name));
                        if let Some(ref d) = a.description {
                            arg.insert("description".into(), json!(d));
                        }
                        arg.insert("required".into(), json!(a.required));
                        JsonValue::Object(arg)
                    })
                    .collect();
                obj.insert("arguments".into(), JsonValue::Array(args));
            }
            JsonValue::Object(obj)
        })
        .collect();
    json!({ "prompts": prompts })
}

fn check_mcp_auth(
    auth_ctx: Option<&auth::AuthContext>,
    required_roles: &[String],
    required_scopes: &[String],
) -> Result<(), (i32, String)> {
    if required_roles.is_empty() && required_scopes.is_empty() {
        return Ok(());
    }
    let Some(ctx) = auth_ctx.filter(|c| c.authenticated) else {
        return Err((-32001, "Unauthorized".to_string()));
    };
    if !required_roles.is_empty() && !required_roles.iter().any(|r| ctx.roles.contains(r)) {
        return Err((
            -32003,
            format!(
                "Forbidden: missing required role ({})",
                required_roles.join(" or ")
            ),
        ));
    }
    if !required_scopes.is_empty() {
        let missing: Vec<&String> = required_scopes
            .iter()
            .filter(|s| !ctx.scopes.contains(*s))
            .collect();
        if !missing.is_empty() {
            return Err((
                -32003,
                format!(
                    "Forbidden: missing required scope(s): {}",
                    missing
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
    }
    Ok(())
}

fn build_step_context(
    args: &Map<String, JsonValue>,
    auth_ctx: Option<&auth::AuthContext>,
) -> Context {
    let mut ctx = Context::new();
    if let Some(auth_val) = auth_ctx {
        ctx.insert("auth".to_string(), auth_val.to_json());
    } else {
        ctx.insert(
            "auth".to_string(),
            json!({
                "authenticated": false,
                "scheme": "",
                "type": "",
                "sub": "",
                "roles": [],
                "scopes": [],
                "claims": {}
            }),
        );
    }
    for (k, v) in args {
        ctx.insert(k.clone(), v.clone());
    }
    ctx.insert("args".to_string(), JsonValue::Object(args.clone()));
    ctx
}

async fn handle_tool_call(
    runtime: &McpRuntime,
    params: &JsonValue,
    auth_ctx: Option<&auth::AuthContext>,
) -> Result<JsonValue, (i32, String)> {
    let tool_name = params
        .get("name")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| (-32602, "Invalid params: missing tool 'name'".to_string()))?;

    let tool = runtime
        .config
        .tools
        .iter()
        .find(|t| t.name == tool_name)
        .ok_or_else(|| (-32602, format!("Unknown tool: {tool_name}")))?;

    check_mcp_auth(auth_ctx, &tool.roles, &tool.scopes)?;

    let arguments = match params.get("arguments") {
        Some(JsonValue::Object(map)) => map.clone(),
        Some(JsonValue::Null) | None => Map::new(),
        Some(_) => {
            return Err((
                -32602,
                "Invalid params: 'arguments' must be an object".to_string(),
            ));
        }
    };

    for req in &tool.required_params {
        if !arguments.contains_key(req) || arguments.get(req).is_some_and(JsonValue::is_null) {
            return Ok(json!({
                "content": [{ "type": "text", "text": format!("Missing required argument: {req}") }],
                "isError": true
            }));
        }
    }

    let mut ctx = build_step_context(&arguments, auth_ctx);
    let outcome = execute_steps_outcome(runtime.state.clone(), &tool.steps, &mut ctx).await;

    match outcome {
        StepOutcome::Completed => Ok(json!({
            "content": [{ "type": "text", "text": "OK" }],
            "isError": false
        })),
        StepOutcome::Responded(code, body) if code >= 400 => Ok(json!({
            "content": [{ "type": "text", "text": body }],
            "isError": true
        })),
        StepOutcome::Failed(err) => Ok(json!({
            "content": [{ "type": "text", "text": err }],
            "isError": true
        })),
        StepOutcome::Responded(_, body) => Ok(format_tool_success_result(&body)),
    }
}

fn format_tool_success_result(body: &str) -> JsonValue {
    if let Ok(parsed) = serde_json::from_str::<JsonValue>(body) {
        if let Some(obj) = parsed.as_object() {
            // Pass through if the tool explicitly returned an MCP CallToolResult shape
            if obj.get("content").is_some_and(JsonValue::is_array) {
                let mut out = obj.clone();
                out.entry("isError".to_string()).or_insert(json!(false));
                return JsonValue::Object(out);
            }
            let text = serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| body.to_string());
            return json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": parsed,
                "isError": false
            });
        }
        if let Some(s) = parsed.as_str() {
            return json!({
                "content": [{ "type": "text", "text": s }],
                "isError": false
            });
        }
        let text = serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| body.to_string());
        return json!({
            "content": [{ "type": "text", "text": text }],
            "isError": false
        });
    }

    json!({
        "content": [{ "type": "text", "text": body }],
        "isError": false
    })
}

async fn handle_resource_read(
    runtime: &McpRuntime,
    params: &JsonValue,
    auth_ctx: Option<&auth::AuthContext>,
) -> Result<JsonValue, (i32, String)> {
    let uri = params
        .get("uri")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| (-32602, "Invalid params: missing resource 'uri'".to_string()))?;

    let mut matched: Option<(&McpResource, Map<String, JsonValue>)> = None;
    // Exact static match first
    for res in runtime.config.resources.iter().filter(|r| !r.is_template) {
        if res.uri == uri {
            matched = Some((res, Map::new()));
            break;
        }
    }
    // Template match fallback
    if matched.is_none() {
        for res in runtime.config.resources.iter().filter(|r| r.is_template) {
            if let Some(captured) = match_uri_template(&res.uri, uri) {
                matched = Some((res, captured));
                break;
            }
        }
    }

    let (resource, mut args) =
        matched.ok_or_else(|| (-32002, format!("Resource not found: {uri}")))?;

    check_mcp_auth(auth_ctx, &resource.roles, &resource.scopes)?;

    args.insert("uri".to_string(), json!(uri));
    let mut ctx = build_step_context(&args, auth_ctx);
    let outcome = execute_steps_outcome(runtime.state.clone(), &resource.steps, &mut ctx).await;

    let text = match outcome {
        StepOutcome::Completed => String::new(),
        StepOutcome::Responded(code, body) if code >= 400 => {
            return Err((-32002, body));
        }
        StepOutcome::Failed(err) => {
            return Err((-32603, err));
        }
        StepOutcome::Responded(_, body) => body,
    };

    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": resource.mime_type,
            "text": text
        }]
    }))
}

/// Matches a simple URI template like `notes://item/{id}` against `notes://item/42`.
fn match_uri_template(template: &str, uri: &str) -> Option<Map<String, JsonValue>> {
    let mut parts: Vec<(&str, Option<&str>)> = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let prefix = &rest[..open];
        let after_open = &rest[open + 1..];
        let close = after_open.find('}')?;
        let param_name = after_open[..close].trim();
        parts.push((prefix, Some(param_name)));
        rest = &after_open[close + 1..];
    }
    parts.push((rest, None));

    let mut remaining = uri;
    let mut captured = Map::new();

    for i in 0..parts.len() {
        let (literal, param_opt) = parts[i];
        remaining = remaining.strip_prefix(literal)?;
        if let Some(param_name) = param_opt {
            let next_literal = parts.get(i + 1).map(|(l, _)| *l).unwrap_or("");
            let value_str = if next_literal.is_empty() {
                let v = remaining;
                remaining = "";
                v
            } else {
                let idx = remaining.find(next_literal)?;
                let v = &remaining[..idx];
                remaining = &remaining[idx..];
                v
            };
            if value_str.is_empty() {
                return None;
            }
            let parsed_val = if !value_str.starts_with('0') || value_str == "0" {
                value_str
                    .parse::<i64>()
                    .map(|n| json!(n))
                    .unwrap_or_else(|_| json!(value_str))
            } else {
                json!(value_str)
            };
            captured.insert(param_name.to_string(), parsed_val);
        }
    }

    if remaining.is_empty() {
        Some(captured)
    } else {
        None
    }
}

async fn handle_prompt_get(
    runtime: &McpRuntime,
    params: &JsonValue,
    auth_ctx: Option<&auth::AuthContext>,
) -> Result<JsonValue, (i32, String)> {
    let prompt_name = params
        .get("name")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| (-32602, "Invalid params: missing prompt 'name'".to_string()))?;

    let prompt = runtime
        .config
        .prompts
        .iter()
        .find(|p| p.name == prompt_name)
        .ok_or_else(|| (-32602, format!("Unknown prompt: {prompt_name}")))?;

    check_mcp_auth(auth_ctx, &prompt.roles, &prompt.scopes)?;

    let arguments = match params.get("arguments") {
        Some(JsonValue::Object(map)) => map.clone(),
        Some(JsonValue::Null) | None => Map::new(),
        Some(_) => {
            return Err((
                -32602,
                "Invalid params: 'arguments' must be an object".to_string(),
            ));
        }
    };

    for arg in &prompt.arguments {
        if arg.required
            && (!arguments.contains_key(&arg.name)
                || arguments.get(&arg.name).is_some_and(JsonValue::is_null))
        {
            return Err((
                -32602,
                format!("Missing required prompt argument: {}", arg.name),
            ));
        }
    }

    let mut ctx = build_step_context(&arguments, auth_ctx);
    let outcome = execute_steps_outcome(runtime.state.clone(), &prompt.steps, &mut ctx).await;

    let body = match outcome {
        StepOutcome::Completed => String::new(),
        StepOutcome::Responded(code, body) if code >= 400 => {
            return Err((-32602, body));
        }
        StepOutcome::Failed(err) => {
            return Err((-32603, err));
        }
        StepOutcome::Responded(_, body) => body,
    };

    Ok(format_prompt_result(prompt, &body))
}

fn format_prompt_result(prompt: &McpPrompt, body: &str) -> JsonValue {
    if let Ok(parsed) = serde_json::from_str::<JsonValue>(body) {
        if let Some(obj) = parsed.as_object() {
            if obj.get("messages").is_some_and(JsonValue::is_array) {
                return parsed;
            }
        }
        if let Some(arr) = parsed.as_array() {
            let messages: Vec<JsonValue> = arr
                .iter()
                .map(|item| {
                    if let Some(obj) = item.as_object() {
                        let role = obj
                            .get("role")
                            .and_then(JsonValue::as_str)
                            .unwrap_or("user");
                        let content = match obj.get("content") {
                            Some(JsonValue::String(s)) => json!({ "type": "text", "text": s }),
                            Some(other) => other.clone(),
                            None => json!({ "type": "text", "text": "" }),
                        };
                        json!({ "role": role, "content": content })
                    } else {
                        let text = item
                            .as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| item.to_string());
                        json!({ "role": "user", "content": { "type": "text", "text": text } })
                    }
                })
                .collect();
            let mut out = Map::new();
            if let Some(ref desc) = prompt.description {
                out.insert("description".into(), json!(desc));
            }
            out.insert("messages".into(), JsonValue::Array(messages));
            return JsonValue::Object(out);
        }
        if let Some(s) = parsed.as_str() {
            let mut out = Map::new();
            if let Some(ref desc) = prompt.description {
                out.insert("description".into(), json!(desc));
            }
            out.insert(
                "messages".into(),
                json!([{ "role": "user", "content": { "type": "text", "text": s } }]),
            );
            return JsonValue::Object(out);
        }
    }

    let mut out = Map::new();
    if let Some(ref desc) = prompt.description {
        out.insert("description".into(), json!(desc));
    }
    out.insert(
        "messages".into(),
        json!([{ "role": "user", "content": { "type": "text", "text": body } }]),
    );
    JsonValue::Object(out)
}
