pub mod auth;
pub mod swagger;
pub mod ws;

use crate::apps::rest::ws::ws_handler;
use crate::apps::rune_web::build_rune_web_router;
use crate::core::{execute_steps, execute_steps_with_auth, AppState};
use crate::crud_web_fe::create_web_fe_handler;
use crate::rune_ast::Value;
use axum::{
    extract::{Extension, FromRequest, Query, RawQuery},
    http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, patch, post, put},
    Router,
};
use std::collections::HashMap;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct NotFound {
    state: AppState,
    custom: Option<(Vec<Value>, Option<String>)>,
    bindings: Option<Arc<crate::native::dispatch::RouteBindings>>,
    enabled: bool,
    config_error: Option<String>,
    name: String,
    routes: Vec<(String, String)>,
}

impl NotFound {
    fn new(state: AppState, bindings: Option<Arc<crate::native::dispatch::RouteBindings>>) -> Self {
        let app = state.doc.get_section("App");
        let enabled = !matches!(
            app.and_then(|s| s.kv.get("not_found_page")),
            Some(Value::Bool(false))
        );
        let mut config_error = match app.and_then(|s| s.kv.get("not_found_page")) {
            Some(Value::Bool(_)) | None => None,
            Some(_) => Some("@App not_found_page must be a boolean".to_string()),
        };
        let name = app
            .and_then(|s| s.kv.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Vectrune")
            .to_string();
        let custom = state.doc.get_section("NotFound").map(|section| {
            if section
                .kv
                .get("content_type")
                .is_some_and(|v| v.as_str().is_none())
            {
                config_error = Some("@NotFound content_type must be a string".to_string());
            }
            (
                section.series.get("run").cloned().unwrap_or_default(),
                section
                    .kv
                    .get("content_type")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            )
        });
        let mut routes = Vec::new();
        for section in &state.doc.sections {
            if section.path.first().map(String::as_str) != Some("Route") || section.path.len() < 3 {
                continue;
            }
            let method = section.path[1].to_uppercase();
            let path = format!("/{}", section.path[2..].join("/"));
            match method.as_str() {
                "CRUD" => {
                    for method in ["GET", "POST", "PUT", "DELETE"] {
                        routes.push((method.to_string(), path.clone()));
                        routes.push((method.to_string(), format!("{path}/{{id}}")));
                    }
                }
                "GET" | "POST" | "PUT" | "PATCH" | "DELETE" => routes.push((method, path)),
                _ => {}
            }
        }
        routes.sort();
        routes.dedup();
        Self {
            state,
            custom,
            bindings,
            enabled,
            config_error,
            name,
            routes,
        }
    }

    async fn respond(self, request: Request<axum::body::Body>) -> Response {
        if let Some(error) = self.config_error {
            return (StatusCode::INTERNAL_SERVER_ERROR, error).into_response();
        }
        if let Some((steps, content_type)) = self.custom {
            if steps.is_empty() {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "@NotFound requires a run block",
                )
                    .into_response();
            }
            let content_type = match content_type {
                Some(value) => match HeaderValue::from_str(&value) {
                    Ok(value) => Some(value),
                    Err(_) => {
                        return (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "Invalid @NotFound content_type",
                        )
                            .into_response();
                    }
                },
                None => None,
            };
            let is_head = request.method() == Method::HEAD;
            let pretty = has_pretty(request.uri().query());
            let body = match String::from_request(request, &()).await {
                Ok(body) => body,
                Err(rejection) => return rejection.into_response(),
            };
            let execution = execute_steps(self.state, steps, Some(body), None);
            let (status, body) =
                crate::native::dispatch::with_bindings(self.bindings, execution).await;
            let body = if content_type.as_ref().is_none_or(|value| {
                value.to_str().is_ok_and(|value| {
                    let media = value.split(';').next().unwrap_or("").trim();
                    media.eq_ignore_ascii_case("text/plain")
                        || media.eq_ignore_ascii_case("application/json")
                        || media.to_ascii_lowercase().ends_with("+json")
                })
            }) {
                pretty_json(body, pretty)
            } else {
                body
            };
            let mut response = (status, body).into_response();
            if let Some(content_type) = content_type {
                response
                    .headers_mut()
                    .insert(header::CONTENT_TYPE, content_type);
            }
            if is_head {
                *response.body_mut() = axum::body::Body::empty();
            }
            return response;
        }
        if !self.enabled {
            return StatusCode::NOT_FOUND.into_response();
        }
        let wants_html = accepts_html(request.headers());
        let mut response = if wants_html {
            let escape = crate::apps::rune_web::html_escape;
            let route_list = if self.routes.is_empty() {
                "<p>No routes declared.</p>".to_string()
            } else {
                let items = self
                    .routes
                    .iter()
                    .map(|(method, path)| {
                        let label = format!("{} {}", escape(method), escape(path));
                        if method == "GET" && safe_route_link(path) {
                            format!(
                                "<li><a href=\"{}\"><code>{label}</code></a></li>",
                                escape(path)
                            )
                        } else {
                            format!("<li><code>{label}</code></li>")
                        }
                    })
                    .collect::<String>();
                format!("<ul>{items}</ul>")
            };
            let html = format!(
                r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Page not found | {name}</title><style>
*{{box-sizing:border-box}}body{{margin:0;background:#0b1020;color:#e9edf8;font:16px/1.6 system-ui,sans-serif}}
main{{max-width:760px;margin:8vh auto;padding:32px}}.brand{{color:#a5b4fc;font-weight:700;letter-spacing:.12em}}
.card{{background:#151d32;border:1px solid #303c59;border-radius:20px;padding:32px;box-shadow:0 20px 60px #0004}}
h1{{font-size:clamp(2rem,6vw,3rem);line-height:1.15;margin:.3em 0}}p{{color:#bdc9df}}
ul{{list-style:none;padding:0;display:grid;gap:8px}}li{{background:#0b1020;border-radius:8px;padding:10px 14px;overflow-wrap:anywhere}}code{{color:#c7d2fe}}a{{color:#c7d2fe;text-decoration:underline}}a:hover code{{color:#fff}}
</style></head><body><main><div class="brand">VECTRUNE</div><div class="card">
<p>404 &mdash; {name}</p><h1>Page not found</h1><p>No route matched <code>{path}</code>.</p>
<h2>Possible routes</h2>{route_list}</div></main></body></html>"#,
                name = escape(&self.name),
                path = escape(request.uri().path())
            );
            let mut response = (StatusCode::NOT_FOUND, Html(html)).into_response();
            if request.method() == Method::HEAD {
                *response.body_mut() = axum::body::Body::empty();
            }
            response
        } else {
            StatusCode::NOT_FOUND.into_response()
        };
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("Accept"));
        response
    }
}

fn safe_route_link(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/-._~".contains(&c))
        && !path.split('/').any(|segment| matches!(segment, "." | ".."))
}

fn has_pretty(query: Option<&str>) -> bool {
    query.is_some_and(|query| {
        Query::<HashMap<String, String>>::try_from_uri(
            &format!("/?{query}")
                .parse()
                .expect("query came from a valid URI"),
        )
        .is_ok_and(|Query(params)| params.contains_key("pretty"))
    })
}

fn pretty_json(body: String, pretty: bool) -> String {
    if !pretty {
        return body;
    }
    let mut deserializer = serde_json::Deserializer::from_str(&body);
    if serde::Deserialize::deserialize(&mut deserializer)
        .and_then(|_: serde::de::IgnoredAny| deserializer.end())
        .is_err()
    {
        return body;
    }

    let mut result = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    let mut indent = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if in_string {
            result.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                result.push(c);
            }
            '{' | '[' => {
                result.push(c);
                while chars.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                    chars.next();
                }
                if !matches!((c, chars.peek()), ('{', Some('}')) | ('[', Some(']'))) {
                    indent += 1;
                    result.push('\n');
                    result.push_str(&"  ".repeat(indent));
                } else {
                    result.push(chars.next().expect("matching closing delimiter"));
                }
            }
            '}' | ']' => {
                indent -= 1;
                result.push('\n');
                result.push_str(&"  ".repeat(indent));
                result.push(c);
            }
            ',' => {
                result.push_str(",\n");
                result.push_str(&"  ".repeat(indent));
            }
            ':' => result.push_str(": "),
            c if c.is_ascii_whitespace() => {}
            _ => result.push(c),
        }
    }
    result
}

fn accepts_html(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|item| {
            let mut parts = item.trim().split(';');
            if !parts
                .next()
                .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/html"))
            {
                return false;
            }
            let mut quality = 1.0_f32;
            for part in parts {
                if let Some((key, value)) = part.trim().split_once('=') {
                    if key.trim().eq_ignore_ascii_case("q") {
                        quality = value.trim().parse::<f32>().unwrap_or(-1.0);
                    }
                }
            }
            quality > 0.0 && quality <= 1.0
        })
}

#[cfg(test)]
mod formatting_tests {
    use super::{pretty_json, safe_route_link};

    #[test]
    fn pretty_json_preserves_json_tokens_and_rejects_non_json() {
        let body = r#"{"number":123456789012345678901234567890,"escaped":"a \"b\"","empty":[]}"#
            .to_string();
        let formatted = pretty_json(body.clone(), true);
        assert!(formatted.contains("123456789012345678901234567890"));
        assert!(formatted.contains(r#""escaped": "a \"b\"""#));
        assert!(formatted.contains(r#""empty": []"#));
        assert_eq!(pretty_json(body.clone(), false), body);
        assert_eq!(pretty_json("not json".into(), true), "not json");
        assert_eq!(pretty_json("{bad}".into(), true), "{bad}");
        assert_eq!(
            pretty_json("[{}, [1,2], null]".into(), true),
            "[\n  {},\n  [\n    1,\n    2\n  ],\n  null\n]"
        );
    }

    #[test]
    fn route_links_only_allow_safe_concrete_paths() {
        for path in ["/", "/health", "/users/user-1"] {
            assert!(safe_route_link(path), "{path}");
        }
        for path in [
            "//evil.example",
            "/users/{id}",
            "/foo?x=1",
            "/%2f%2fevil",
            "/foo\"bar",
            "/../admin",
            "javascript:alert",
        ] {
            assert!(!safe_route_link(path), "{path}");
        }
    }
}

pub async fn build_rest_router(state: AppState) -> Router {
    build_rest_router_inner(state, false, None)
        .await
        .expect("unchecked REST router construction")
}

pub async fn build_rest_router_for_jobs(state: AppState) -> anyhow::Result<Router> {
    build_rest_router_inner(state, true, None).await
}

/// Build REST routes using bindings supplied and authorized by the Rust host.
/// This does not activate native code or supervise the provided workers.
#[allow(dead_code)]
pub async fn build_rest_router_with_extension_bindings(
    state: AppState,
    bindings: Arc<crate::native::dispatch::RouteBindings>,
) -> anyhow::Result<Router> {
    build_rest_router_inner(state, true, Some(bindings)).await
}

async fn build_rest_router_inner(
    state: AppState,
    check_startup: bool,
    bindings: Option<Arc<crate::native::dispatch::RouteBindings>>,
) -> anyhow::Result<Router> {
    // Initialize Memory from @Memory sections
    crate::core::initialize_memory_from_doc(&state.doc, &state.path).await;

    let doc = state.doc.clone();
    let auth_schemes = Arc::new(auth::extract_auth_schemes(&doc));
    let mut router = Router::with_state(Router::new(), state.clone());
    let not_found = NotFound::new(state.clone(), bindings.clone());
    let mut root_static = false;

    // If @App section has a "run" kv, execute its steps once
    let mut swagger_enabled = false;
    let mut default_auth: Option<Vec<String>> = None;
    let mut app_rate_limiter: Option<auth::RateLimiter> = None;
    let mut cors_layer: Option<CorsLayer> = None;
    if let Some(app_section) = state
        .doc
        .sections
        .iter()
        .find(|s| s.path.first().map(|p| p.as_str()) == Some("App"))
    {
        if let Some(run_steps) = app_section.series.get("run") {
            if check_startup {
                let mut context = crate::builtins::Context::new();
                let execution =
                    crate::core::execute_steps_outcome(state.clone(), run_steps, &mut context);
                match crate::native::dispatch::with_bindings(bindings.clone(), execution).await {
                    crate::core::StepOutcome::Completed => {}
                    crate::core::StepOutcome::Responded(code, _) if code < 400 => {}
                    crate::core::StepOutcome::Responded(code, message) => {
                        anyhow::bail!("@App run failed with response {code}: {message}")
                    }
                    crate::core::StepOutcome::Failed(message) => {
                        anyhow::bail!("@App run failed: {message}")
                    }
                }
            } else {
                let _ = execute_steps(state.clone(), run_steps.clone(), None, None).await;
            }
        }
        if let Some(Value::Bool(true)) = app_section.kv.get("swagger") {
            swagger_enabled = true;
        }
        if let Some(val) = app_section.kv.get("default_auth") {
            let names = match val {
                Value::String(s) => {
                    let t = s.trim();
                    if t.starts_with('[') {
                        serde_json::from_str::<Vec<String>>(t).unwrap_or_default()
                    } else if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
                        vec![t.to_string()]
                    } else {
                        Vec::new()
                    }
                }
                Value::List(items) => items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
                _ => Vec::new(),
            };
            if !names.is_empty() {
                default_auth = Some(names);
            }
        }
        if let Some(rl_cfg) = auth::parse_rate_limit(app_section.kv.get("rate_limit")) {
            app_rate_limiter = Some(auth::RateLimiter::new(rl_cfg));
        }
        if let Some(cors_val) = app_section.kv.get("cors") {
            match cors_val {
                Value::Bool(true) => {
                    cors_layer = Some(CorsLayer::permissive());
                }
                Value::String(s) if s.trim().starts_with('[') => {
                    if let Ok(origins) = serde_json::from_str::<Vec<String>>(s.trim()) {
                        let parsed: Vec<HeaderValue> = origins
                            .iter()
                            .filter_map(|o| HeaderValue::from_str(o).ok())
                            .collect();
                        if !parsed.is_empty() {
                            cors_layer = Some(
                                CorsLayer::new()
                                    .allow_origin(AllowOrigin::list(parsed))
                                    .allow_methods(Any)
                                    .allow_headers(Any),
                            );
                        }
                    }
                }
                Value::List(items) => {
                    let parsed: Vec<HeaderValue> = items
                        .iter()
                        .filter_map(|v| v.as_str().and_then(|o| HeaderValue::from_str(o).ok()))
                        .collect();
                    if !parsed.is_empty() {
                        cors_layer = Some(
                            CorsLayer::new()
                                .allow_origin(AllowOrigin::list(parsed))
                                .allow_methods(Any)
                                .allow_headers(Any),
                        );
                    }
                }
                _ => {}
            }
        }
    }

    if swagger_enabled {
        let openapi_json = Arc::new(swagger::generate_openapi_json(&state.doc));
        let openapi_json_clone = openapi_json.clone();
        router = router.route(
            "/openapi.json",
            get(move |RawQuery(query): RawQuery| {
                let json = openapi_json_clone.clone();
                async move {
                    (
                        axum::http::StatusCode::OK,
                        pretty_json(json.to_string(), has_pretty(query.as_deref())),
                    )
                }
            }),
        );
        router = router.route(
            "/swagger-ui",
            get(move || async {
                axum::response::Html(format!(
                    r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <title>Swagger UI</title>
    <link rel="stylesheet" type="text/css" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css" >
    <style>
        html {{ box-sizing: border-box; overflow: -moz-scrollbars-vertical; overflow-y: scroll; }}
        *, *:before, *:after {{ box-sizing: inherit; }}
        body {{ margin:0; background: #fafafa; }}
    </style>
</head>
<body>
    <div id="swagger-ui"></div>
    <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js" charset="UTF-8"> </script>
    <script>
        window.onload = function() {{
            const ui = SwaggerUIBundle({{
                url: "/openapi.json",
                dom_id: '#swagger-ui',
                deepLinking: true,
                presets: [
                    SwaggerUIBundle.presets.apis,
                ],
            }});
            window.ui = ui;
        }};
    </script>
</body>
</html>"#
                ))
            }),
        );
    }

    // Serve static files
    router = router.nest_service("/assets", ServeDir::new(state.path.clone()));

    for section in &state.doc.sections {
        if section.path.first().map(|s| s.as_str()) == Some("Websocket") {
            let path_raw = section.path.get(1).map(|s| s.as_str()).unwrap_or("/ws");
            let path = if path_raw.starts_with('/') {
                path_raw.to_string()
            } else {
                format!("/{}", path_raw)
            };
            let state_clone = state.clone();
            let p = path.clone();
            router = router.route(&path, get(move |ws| ws_handler(ws, state_clone, p)));
            continue;
        }

        if section.path.first().map(|s| s.as_str()) == Some("Frontend") {
            if let Some(Value::String(frontend_type)) = section.kv.get("type") {
                let fe_path = section
                    .kv
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("/");
                let wpath = if fe_path == "%ROOT%" { "/" } else { fe_path };

                if frontend_type == "web" {
                    let layout = section
                        .kv
                        .get("layout")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if layout == "crud_powered" {
                        let state_clone = state.clone();
                        let name = section
                            .kv
                            .get("name")
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        router = router.route(
                            wpath,
                            get(move || create_web_fe_handler(state_clone.clone(), name)),
                        );
                    }
                } else if frontend_type == "static" {
                    let local_path = section
                        .kv
                        .get("src")
                        .and_then(|v| v.as_str())
                        .unwrap_or(".");
                    let full_local_path = state.path.join(local_path);
                    crate::util::log(
                        crate::util::LogLevel::Info,
                        &format!("Serving static files from: {:?}", full_local_path),
                    );

                    let service =
                        ServeDir::new(full_local_path).append_index_html_on_directories(true);
                    if wpath == "/" {
                        root_static = true;
                        if not_found.enabled
                            || not_found.custom.is_some()
                            || not_found.config_error.is_some()
                        {
                            let handler = not_found.clone();
                            let fallback = Router::new()
                                .fallback(move |request| handler.clone().respond(request));
                            router = router.fallback_service(service.fallback(fallback));
                        } else {
                            router = router.fallback_service(service);
                        }
                    } else {
                        router = router.nest_service(wpath, service);
                    }
                } else if matches!(frontend_type.as_str(), "rune-web" | "rune-mobile-web") {
                    router = router.merge(build_rune_web_router(state.clone()).await);
                }
            }
        }

        if section.path.first().map(|s| s.as_str()) == Some("Route") {
            if section.path.len() < 3 {
                continue;
            }
            let method = section
                .path
                .get(1)
                .map(|s| s.as_str())
                .unwrap_or("GET")
                .to_uppercase();
            let path_template = section
                .path
                .iter()
                .skip(2)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("/");
            let axum_path = format!("/{}", path_template);
            let default_step = vec![Value::String("respond 200 OK".to_string())];

            let state_clone = state.clone();
            let run_steps = section.series.get("run").cloned().unwrap_or(default_step);

            let route_policy =
                auth::resolve_route_policy(section, &auth_schemes, default_auth.as_deref());
            let route_limiter = if section.kv.contains_key("rate_limit") {
                auth::parse_rate_limit(section.kv.get("rate_limit")).map(auth::RateLimiter::new)
            } else {
                app_rate_limiter.clone()
            };

            if method == "CRUD" {
                for m in &["GET", "POST", "PUT", "DELETE"] {
                    for &with_id in &[false, true] {
                        let path = if with_id {
                            format!("{}/{}", axum_path, "{id}")
                        } else {
                            axum_path.clone()
                        };
                        let run_steps =
                            crate::builtins::builtin::data_source::get_data_source_commands(
                                m,
                                section.clone(),
                                &state.schemas,
                                &state.data_sources,
                                with_id,
                            );
                        let handler = create_handler(
                            state_clone.clone(),
                            run_steps.clone(),
                            bindings.clone(),
                        );
                        let route_fn = match *m {
                            "GET" => get(move |params, query, auth_ext| {
                                handler(params, None, query, auth_ext)
                            }),
                            "POST" => post(move |params, query, auth_ext, body| {
                                handler(params, Some(body), query, auth_ext)
                            }),
                            "PUT" => put(move |params, query, auth_ext, body| {
                                handler(params, Some(body), query, auth_ext)
                            }),
                            "DELETE" => delete(move |params, query, auth_ext| {
                                handler(params, None, query, auth_ext)
                            }),
                            _ => unreachable!(),
                        };
                        let route = apply_route_layers(
                            Router::new().route(&path, route_fn),
                            route_policy.clone(),
                            route_limiter.clone(),
                        );
                        router = router.merge(route);
                    }
                }
                continue;
            }

            let handler = create_handler(state_clone.clone(), run_steps.clone(), bindings.clone());
            let route_fn = match method.as_str() {
                "GET" => get(move |params, query, auth_ext| handler(params, None, query, auth_ext)),
                "DELETE" => {
                    delete(move |params, query, auth_ext| handler(params, None, query, auth_ext))
                }
                "POST" => post(move |params, query, auth_ext, body| {
                    handler(params, Some(body), query, auth_ext)
                }),
                "PUT" => put(move |params, query, auth_ext, body| {
                    handler(params, Some(body), query, auth_ext)
                }),
                "PATCH" => patch(move |params, query, auth_ext, body| {
                    handler(params, Some(body), query, auth_ext)
                }),
                _ => continue,
            };

            let route = apply_route_layers(
                Router::new().route(&axum_path, route_fn),
                route_policy,
                route_limiter,
            );
            router = router.merge(route);
        }
    }

    if !root_static
        && (not_found.enabled || not_found.custom.is_some() || not_found.config_error.is_some())
    {
        router = router.fallback(move |request| not_found.clone().respond(request));
    }
    let mut final_router = add_token_endpoints(router, &auth_schemes, app_rate_limiter.clone());
    if let Some(cors) = cors_layer {
        final_router = final_router.layer(cors);
    }
    Ok(final_router)
}

pub(crate) fn apply_route_layers(
    mut route: Router,
    policy: Option<auth::RouteAuthPolicy>,
    limiter: Option<auth::RateLimiter>,
) -> Router {
    let key_is_auth = limiter.as_ref().is_some_and(|l| l.config.key == "auth");
    if key_is_auth {
        if let Some(lim) = limiter {
            route = route.layer(axum::middleware::from_fn(move |req, next| {
                auth::rate_limit_middleware(req, next, lim.clone())
            }));
        }
        if let Some(pol) = policy {
            route = route.layer(axum::middleware::from_fn(move |req, next| {
                auth::auth_middleware(req, next, pol.clone())
            }));
        }
    } else {
        if let Some(pol) = policy {
            route = route.layer(axum::middleware::from_fn(move |req, next| {
                auth::auth_middleware(req, next, pol.clone())
            }));
        }
        if let Some(lim) = limiter {
            route = route.layer(axum::middleware::from_fn(move |req, next| {
                auth::rate_limit_middleware(req, next, lim.clone())
            }));
        }
    }
    route
}

fn create_handler(
    state: AppState,
    steps: Vec<Value>,
    bindings: Option<Arc<crate::native::dispatch::RouteBindings>>,
) -> impl Fn(
    axum::extract::Path<HashMap<String, String>>,
    Option<String>,
    RawQuery,
    Option<Extension<auth::AuthContext>>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = (StatusCode, String)> + Send>>
       + Clone {
    move |axum::extract::Path(params): axum::extract::Path<HashMap<String, String>>,
          body: Option<String>,
          RawQuery(query): RawQuery,
          auth_ext: Option<Extension<auth::AuthContext>>| {
        let state = state.clone();
        let steps = steps.clone();
        let bindings = bindings.clone();
        let auth_json = auth_ext.map(|Extension(ctx)| ctx.to_json());
        Box::pin(async move {
            let execution = execute_steps_with_auth(state, steps, body, Some(params), auth_json);
            let (status, body) = crate::native::dispatch::with_bindings(bindings, execution).await;
            (status, pretty_json(body, has_pretty(query.as_deref())))
        })
    }
}

pub(crate) fn add_token_endpoints(
    mut router: Router,
    auth_schemes: &HashMap<String, auth::AuthScheme>,
    app_limiter: Option<auth::RateLimiter>,
) -> Router {
    for scheme in auth_schemes.values() {
        if let auth::AuthSchemeKind::Jwt {
            token_endpoint: Some(ref endpoint),
            ..
        } = scheme.kind
        {
            let scheme_clone = scheme.clone();
            let mut token_route = Router::new().route(
                endpoint,
                post(move |req: Request<axum::body::Body>| {
                    let s = scheme_clone.clone();
                    async move { auth::jwt_token_handler(req, s).await }
                }),
            );
            if let Some(lim) = app_limiter.clone() {
                if lim.config.key != "auth" {
                    token_route = token_route.layer(axum::middleware::from_fn(move |req, next| {
                        auth::rate_limit_middleware(req, next, lim.clone())
                    }));
                }
            }
            router = router.merge(token_route);
        }
    }
    router
}
