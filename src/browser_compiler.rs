//! Static browser builds of the same game exporters used by the CLI.
use crate::{apps, rune_parser};
use anyhow::{bail, ensure, Result};
use futures::FutureExt;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Request {
    source: String,
    engine: String,
    #[serde(rename = "runtimePrefix")]
    runtime_prefix: String,
}

fn compile(request: Request) -> Result<String> {
    ensure!(
        request.source.len() <= 128 * 1024,
        "Rune source must be at most 128 KiB"
    );
    let (imports, source) = rune_parser::extract_imports(&request.source, "practice.rune")?;
    ensure!(
        imports.is_empty(),
        "Browser previews require a single Rune file. Use the CLI for imports."
    );
    let doc = rune_parser::parse_rune(&source)?;
    let application_type = doc
        .get_section("App")
        .and_then(|app| app.kv.get("type"))
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let runtime = Some((Path::new("."), request.runtime_prefix.as_str()));
    let html = match request.engine.as_str() {
        "rune-web" if application_type == "rest" => {
            let path = doc
                .get_section("Frontend")
                .and_then(|frontend| frontend.kv.get("path"))
                .and_then(|value| value.as_str())
                .unwrap_or("/");
            apps::rune_web::export_static_html(&doc, path, runtime, None).now_or_never()
        }
        "pixel" if application_type == "pixel" => {
            apps::pixel::export_html(&doc, runtime).now_or_never()
        }
        "sprite2d" if application_type == "sprite2d" => {
            apps::sprite2d::export_html(&doc, runtime).now_or_never()
        }
        "pixel-3d" if application_type == "pixel-3d" => {
            apps::pixel3d::export_html(&doc, runtime).now_or_never()
        }
        "ascii-animator" if application_type == "ascii-animator" => {
            return apps::ascii_animator::export_html(&doc, runtime);
        }
        _ => bail!("Keep this practice game's original application type"),
    };
    html.ok_or_else(|| anyhow::anyhow!("The browser compiler cannot complete a server request"))?
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::{compile, Request};
    use std::cell::RefCell;

    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[no_mangle]
    pub extern "C" fn reserve_input(length: u32) -> *mut u8 {
        // The encoded request can be larger than the source due to JSON escaping.
        if length > 1024 * 1024 {
            return std::ptr::null_mut();
        }
        INPUT.with_borrow_mut(|input| {
            input.resize(length as usize, 0);
            input.as_mut_ptr()
        })
    }

    #[no_mangle]
    pub extern "C" fn compile_preview() -> u32 {
        let result = INPUT.with_borrow(|input| {
            let request: Request = serde_json::from_slice(input)?;
            compile(request)
        });
        OUTPUT.with_borrow_mut(|output| {
            let response = match result {
                Ok(html) => serde_json::json!({ "html": html }),
                Err(error) => serde_json::json!({ "error": format!("{error:#}") }),
            };
            output.clear();
            serde_json::to_writer(&mut *output, &response).expect("serialize compiler response");
            output.len() as u32
        })
    }

    #[no_mangle]
    pub extern "C" fn preview_output() -> *const u8 {
        OUTPUT.with_borrow(|output| output.as_ptr())
    }
}
