pub mod crud;
pub mod schema;
pub mod single_route;

use crate::apps::rest::auth::{parse_rate_limit, resolve_route_auth_names};
use crate::rune_ast::{RuneDocument, Section, Value};
use serde_json::{json, Map, Value as JsonValue};

fn build_security_schemes(doc: &RuneDocument) -> Map<String, JsonValue> {
    let mut schemes = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Authentication") {
            continue;
        }
        let Some(name) = section.path.get(1) else {
            continue;
        };
        let auth_type = section
            .kv
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("jwt")
            .trim()
            .to_ascii_lowercase();
        let entry = match auth_type.as_str() {
            "basic" => json!({
                "type": "http",
                "scheme": "basic",
                "description": format!("HTTP Basic Auth ({})", section.kv.get("realm").and_then(Value::as_str).unwrap_or("Vectrune API"))
            }),
            "bearer" => json!({
                "type": "http",
                "scheme": "bearer",
                "description": "Opaque Bearer token authentication"
            }),
            "api_key" | "apikey" => {
                let loc = section
                    .kv
                    .get("in")
                    .and_then(Value::as_str)
                    .unwrap_or("header");
                let param = section
                    .kv
                    .get("header")
                    .or_else(|| section.kv.get("query"))
                    .or_else(|| section.kv.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(if loc == "query" {
                        "api_key"
                    } else {
                        "X-API-Key"
                    });
                json!({
                    "type": "apiKey",
                    "in": loc,
                    "name": param
                })
            }
            "cookie" => {
                let cookie_name = section
                    .kv
                    .get("name")
                    .or_else(|| section.kv.get("cookie"))
                    .and_then(Value::as_str)
                    .unwrap_or("session");
                json!({
                    "type": "apiKey",
                    "in": "cookie",
                    "name": cookie_name,
                    "description": "Signed session cookie authentication"
                })
            }
            "hmac" => {
                let hdr = section
                    .kv
                    .get("header")
                    .and_then(Value::as_str)
                    .unwrap_or("X-Signature-256");
                json!({
                    "type": "apiKey",
                    "in": "header",
                    "name": hdr,
                    "description": "HMAC-SHA256 signature of the raw request body"
                })
            }
            "oauth2" => {
                let auth_url = section
                    .kv
                    .get("authorization_url")
                    .and_then(Value::as_str)
                    .unwrap_or("https://auth.example.com/oauth/authorize");
                let token_url = section
                    .kv
                    .get("token_url")
                    .and_then(Value::as_str)
                    .unwrap_or("https://auth.example.com/oauth/token");
                let mut scopes_map = Map::new();
                if let Some(val) = section.kv.get("scopes") {
                    let j = match val {
                        Value::String(s) => serde_json::from_str(s).unwrap_or(JsonValue::Null),
                        _ => val.to_json(),
                    };
                    if let Some(arr) = j.as_array() {
                        for item in arr {
                            if let Some(sc) = item.as_str() {
                                scopes_map
                                    .insert(sc.to_string(), json!(format!("Access scope {sc}")));
                            }
                        }
                    } else if let Some(obj) = j.as_object() {
                        for (k, v) in obj {
                            scopes_map.insert(k.clone(), v.clone());
                        }
                    }
                }
                json!({
                    "type": "oauth2",
                    "flows": {
                        "authorizationCode": {
                            "authorizationUrl": auth_url,
                            "tokenUrl": token_url,
                            "scopes": scopes_map
                        }
                    }
                })
            }
            _ => json!({
                "type": "http",
                "scheme": "bearer",
                "bearerFormat": "JWT"
            }),
        };
        schemes.insert(name.clone(), entry);
    }
    schemes
}

pub(crate) fn apply_route_security(
    operation: &mut Map<String, JsonValue>,
    section: &Section,
    default_auth: Option<&[String]>,
    app_has_rate_limit: bool,
) {
    let auth_names = resolve_route_auth_names(section, default_auth);
    let scopes: Vec<String> = section
        .kv
        .get("scopes")
        .map(|v| match v {
            Value::String(s) => serde_json::from_str::<Vec<String>>(s).unwrap_or_default(),
            Value::List(items) => items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        })
        .unwrap_or_default();
    let has_roles = section.kv.contains_key("roles");

    if !auth_names.is_empty() {
        let sec: Vec<JsonValue> = auth_names
            .iter()
            .map(|name| json!({ name: scopes }))
            .collect();
        operation.insert("security".to_string(), JsonValue::Array(sec));
        if let Some(JsonValue::Object(responses)) = operation.get_mut("responses") {
            responses.entry("401".to_string()).or_insert_with(
                || json!({"description": "Unauthorized — missing or invalid credentials."}),
            );
            if has_roles || !scopes.is_empty() {
                responses.entry("403".to_string()).or_insert_with(
                    || json!({"description": "Forbidden — missing required role or scope."}),
                );
            }
        }
    }

    let route_has_rl = if section.kv.contains_key("rate_limit") {
        parse_rate_limit(section.kv.get("rate_limit")).is_some()
    } else {
        app_has_rate_limit
    };
    if route_has_rl {
        if let Some(JsonValue::Object(responses)) = operation.get_mut("responses") {
            responses.entry("429".to_string()).or_insert_with(
                || json!({"description": "Too Many Requests — rate limit exceeded."}),
            );
        }
    }
}

pub fn generate_openapi_json(doc: &RuneDocument) -> String {
    let mut paths = Map::new();
    let components_schemas = schema::build_openapi_components(doc);
    let security_schemes = build_security_schemes(doc);

    let app = doc.get_section("App");
    let title = app
        .and_then(|s| s.kv.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Vectrune API");
    let version = app
        .and_then(|s| s.kv.get("version"))
        .map(|v| v.to_string())
        .unwrap_or_else(|| "1.0.0".to_string());
    let default_auth: Option<Vec<String>> =
        app.and_then(|s| s.kv.get("default_auth")).and_then(|val| {
            let names: Vec<String> = match val {
                Value::String(st) => {
                    let t = st.trim();
                    if t.starts_with('[') {
                        serde_json::from_str(t).unwrap_or_default()
                    } else if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
                        vec![t.to_string()]
                    } else {
                        Vec::new()
                    }
                }
                Value::List(items) => items
                    .iter()
                    .filter_map(|i| i.as_str().map(str::to_string))
                    .collect(),
                _ => Vec::new(),
            };
            if names.is_empty() {
                None
            } else {
                Some(names)
            }
        });
    let app_has_rate_limit =
        app.is_some_and(|s| parse_rate_limit(s.kv.get("rate_limit")).is_some());

    for section in &doc.sections {
        if section.path.first().map(|s| s.as_str()) == Some("Route") {
            if section.path.len() < 3 {
                continue;
            }
            let method = section
                .path
                .get(1)
                .map(|s| s.as_str())
                .unwrap_or("GET")
                .to_lowercase();
            let path_template = section
                .path
                .iter()
                .skip(2)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("/");
            let axum_path = format!("/{}", path_template);

            let description = section
                .kv
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if method == "crud" {
                crud::add_crud_routes(
                    &mut paths,
                    &axum_path,
                    description,
                    section,
                    &components_schemas,
                    default_auth.as_deref(),
                    app_has_rate_limit,
                );
                continue;
            }

            single_route::add_single_route(
                &mut paths,
                &method,
                &axum_path,
                description,
                section,
                &components_schemas,
                default_auth.as_deref(),
                app_has_rate_limit,
            );
        }
    }

    let mut components = Map::new();
    components.insert("schemas".to_string(), JsonValue::Object(components_schemas));
    if !security_schemes.is_empty() {
        components.insert(
            "securitySchemes".to_string(),
            JsonValue::Object(security_schemes),
        );
    }

    let openapi = json!({
        "openapi": "3.0.0",
        "info": {
            "title": title,
            "version": version
        },
        "paths": paths,
        "components": components
    });

    serde_json::to_string_pretty(&openapi).unwrap()
}
