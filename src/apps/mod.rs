pub mod ascii_animator;
#[cfg(not(target_arch = "wasm32"))]
pub mod dynamic_ai_web;
pub mod game_controls;
#[cfg(not(target_arch = "wasm32"))]
pub mod graphql;
#[allow(dead_code)]
pub mod guppie;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
#[cfg(feature = "pixel-desktop")]
pub mod native_controls;
pub mod pixel;
pub mod pixel3d;
#[cfg(not(target_arch = "wasm32"))]
pub mod rest;
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub mod retro;
pub mod rune_web;
pub mod sprite2d;

#[cfg(not(target_arch = "wasm32"))]
use self::graphql::build_graphql_router;
#[cfg(not(target_arch = "wasm32"))]
use self::rest::build_rest_router;
#[cfg(not(target_arch = "wasm32"))]
use crate::core::{get_app_type, AppState};
#[cfg(not(target_arch = "wasm32"))]
use crate::rune_ast::RuneDocument;
#[cfg(not(target_arch = "wasm32"))]
use axum::Router;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use axum::routing::get_service;
#[cfg(not(target_arch = "wasm32"))]
use tower_http::services::ServeDir;

#[cfg(not(target_arch = "wasm32"))]
pub async fn build_app_router(state: AppState) -> Router {
    let app_type = get_app_type(&state.doc).unwrap_or_else(|| "REST".to_string());

    match app_type.to_uppercase().as_str() {
        "GRAPHQL" => build_graphql_router(state).await,
        "MCP" => mcp::build_mcp_router(state).await,
        "PIXEL" => pixel::router(&state.doc).await,
        "PIXEL-3D" => pixel3d::router(&state.doc).await,
        "SPRITE2D" => sprite2d::router(&state.doc).await,
        "REST" => build_rest_router(state).await,
        "STATIC" => build_static_router(state).await,
        "DYNAMIC-AI-WEB" => dynamic_ai_web::build_dynamic_ai_web_router(state).await,
        "RUNE-DB" | "VECT-EVENT" => match crate::storage::server::router(state.clone()) {
            Ok(router) => {
                if state
                    .doc
                    .get_section("Frontend")
                    .and_then(|s| s.kv.get("type"))
                    .and_then(|v| v.as_str())
                    == Some("rune-web")
                {
                    router.merge(rune_web::build_rune_web_router(state).await)
                } else {
                    router
                }
            }
            Err(error) => {
                let error = error.to_string();
                Router::new().fallback(move || {
                    let message = error.clone();
                    async move { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, message) }
                })
            }
        },
        other => {
            use axum::routing::any;
            let other_owned = other.to_string();
            Router::new().route(
                "/{*path}",
                any(move || {
                    let other = other_owned.clone();
                    async move {
                        (
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            format!(
                                "Unsupported App type: {}. Supported types: REST, GRAPHQL, MCP, STATIC, DYNAMIC-AI-WEB, PIXEL, PIXEL-3D, SPRITE2D, RUNE-DB, VECT-EVENT.",
                                other
                            ),
                        )
                    }
                }),
            )
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn build_static_router(state: AppState) -> Router {
    // Determine static root from App section or default to current dir
    let root = state
        .doc
        .get_section("App")
        .and_then(|sec| sec.kv.get("root"))
        .and_then(|v| v.as_str())
        .map(|s| PathBuf::from(s))
        .unwrap_or_else(|| state.path.clone());
    Router::new().fallback_service(get_service(
        ServeDir::new(root).append_index_html_on_directories(true),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn build_vectrune_router(
    doc: Arc<RuneDocument>,
    schemas: Arc<std::collections::HashMap<String, crate::rune_ast::Section>>,
    data_sources: Arc<std::collections::HashMap<String, crate::rune_ast::Section>>,
    path: PathBuf,
) -> Router {
    let state = AppState {
        doc,
        schemas,
        data_sources,
        path,
    };
    build_app_router(state).await
}

/// Returns true if the app type is supported for server launch
#[cfg(not(target_arch = "wasm32"))]
pub fn app_type_supported(app_type: &str) -> bool {
    matches!(
        app_type.to_uppercase().as_str(),
        "REST"
            | "GRAPHQL"
            | "MCP"
            | "STATIC"
            | "DYNAMIC-AI-WEB"
            | "PIXEL"
            | "PIXEL-3D"
            | "SPRITE2D"
            | "RUNE-DB"
            | "VECT-EVENT"
    )
}
