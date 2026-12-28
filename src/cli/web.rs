use std::{collections::HashMap, sync::mpsc};

use anyhow::Result;
use axum::{
    extract::Query,
    http::{header, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use crate::util::base64 as b64;

use crate::{
    rune_ast::RuneDocument,
    util::{json_to_xml, log, LogLevel},
};

pub async fn serve(
    doc: RuneDocument,
    module: Option<String>,
    html_override: Option<String>,
    host: Option<&str>,
    port: Option<u16>,
    watcher: Option<&mpsc::Receiver<()>>,
) -> Result<bool> {
    let data = doc.to_json();
    let json = serde_json::to_string_pretty(&data)?;
    let xml = json_to_xml(&data, "root");
    let yaml = crate::util::yaml::to_string(&data).map_err(anyhow::Error::msg)?;
    let html = html_override.unwrap_or_else(|| match module {
        Some(module) => graphics_html(&module),
        None => document_html(&json),
    });
    let app =
        Router::new().route(
            "/",
            get(move |Query(query): Query<HashMap<String, String>>| {
                let response = match query.get("format").map(String::as_str) {
                    None => (StatusCode::OK, "text/html; charset=utf-8", html.clone()),
                    Some("json") => (
                        StatusCode::OK,
                        "application/json; charset=utf-8",
                        json.clone(),
                    ),
                    Some("xml") => (
                        StatusCode::OK,
                        "application/xml; charset=utf-8",
                        xml.clone(),
                    ),
                    Some("yaml") => (
                        StatusCode::OK,
                        "application/yaml; charset=utf-8",
                        yaml.clone(),
                    ),
                    Some(_) => (
                        StatusCode::BAD_REQUEST,
                        "text/plain; charset=utf-8",
                        "Unsupported format; choose json, xml, or yaml".into(),
                    ),
                };
                async move {
                    (response.0, [(header::CONTENT_TYPE, response.1)], response.2).into_response()
                }
            }),
        );
    let address = format!("{}:{}", host.unwrap_or("127.0.0.1"), port.unwrap_or(3000));
    let listener = tokio::net::TcpListener::bind(&address).await?;
    log(
        LogLevel::Info,
        &format!("Web preview listening on http://{}", listener.local_addr()?),
    );
    log(LogLevel::Info, "Press Ctrl+C to stop the server.");
    if let Some(watcher) = watcher {
        tokio::select! {
            result = axum::serve(listener, app) => { result?; Ok(false) }
            _ = async {
                loop {
                    if watcher.try_recv().is_ok() { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
            } => Ok(true),
        }
    } else {
        axum::serve(listener, app).await?;
        Ok(false)
    }
}

fn document_html(json: &str) -> String {
    let escaped = crate::apps::rune_web::html_escape(json);
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Vectrune document</title>
<style>body{{font:16px system-ui;max-width:70rem;margin:2rem auto;padding:0 1rem;color:#e6f4f2;background:#071316}}a{{color:#64d2c5;margin-right:1rem}}pre{{overflow:auto;white-space:pre-wrap;background:#102527;padding:1rem;border-radius:.5rem}}</style>
</head><body><h1>Vectrune document</h1><nav><a href="?format=json">JSON</a><a href="?format=xml">XML</a><a href="?format=yaml">YAML</a></nav><pre>{escaped}</pre></body></html>"#
    )
}

fn graphics_html(module: &str) -> String {
    let data = b64::encode_standard(module.as_bytes());
    let loader = include_str!("../../runtime/vectormetal-graphics/web-loader.js");
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>VectorMetal preview</title>
<style>html,body{{margin:0;width:100%;height:100%;background:#040e11;color:#e6f4f2;font:16px system-ui}}canvas{{display:block;width:100%;height:100%}}[hidden]{{display:none!important}}[data-vectormetal-fallback]{{padding:1rem}}</style>
</head><body><main data-vectormetal-module="scene" style="width:100%;height:100%">
<canvas data-vectormetal-canvas aria-label="VectorMetal scene"></canvas>
<div data-vectormetal-fallback hidden>Unable to start the VectorMetal scene. WebGPU and a secure context are required.<p data-vectormetal-status role="status"></p></div>
</main><script type="module">const vectormetalModules = {{"scene":"data:text/javascript;base64,{data}"}};
{loader}
</script></body></html>"#
    )
}
