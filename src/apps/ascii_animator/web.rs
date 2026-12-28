use super::{compile_with_runtime, logic_runtime};
use crate::apps::rune_web::{html_escape, shared_runtime::RuntimeBundle};
use crate::rune_ast::RuneDocument;
use anyhow::{ensure, Result};
use serde_json::json;
use std::path::Path;

const BROWSER: RuntimeBundle = RuntimeBundle::new(
    "rune-ascii-browser",
    include_str!("../../../runtime/rune-web/dist/rune-ascii-browser.js"),
);
#[cfg(not(target_arch = "wasm32"))]
fn worker_bundle() -> RuntimeBundle {
    RuntimeBundle::new("rune-ascii-logic", logic_runtime())
}

pub fn export_html(doc: &RuneDocument, shared: Option<(&Path, &str)>) -> Result<String> {
    let animation = compile_with_runtime(doc, "")?;
    ensure!(
        animation.scenes.is_empty(),
        "ASCII HTML export does not yet support @Ascii3D"
    );
    ensure!(
        animation.command.is_none(),
        "ASCII HTML export does not yet support typed commands"
    );
    ensure!(
        animation.tones.is_empty() && animation.music.is_empty(),
        "ASCII HTML export does not yet support @AsciiTone or @AsciiMusic"
    );
    let title = doc
        .get_section("App")
        .and_then(|app| app.kv.get("name").or_else(|| app.kv.get("scene")))
        .and_then(|value| value.as_str())
        .unwrap_or("ASCII Animator");
    let sprites: serde_json::Map<_, _> = animation.sprites.iter().map(|(name, sprite)| {
        (name.clone(), json!({
            "frames": sprite.frames, "fps": sprite.fps, "masks": sprite.masks, "delays": sprite.delays,
        }))
    }).collect();
    #[cfg(not(target_arch = "wasm32"))]
    let (logic_url, inline_logic) = if let Some((directory, url)) = shared {
        (Some(worker_bundle().publish(directory, url)?), "")
    } else {
        (None, logic_runtime())
    };
    #[cfg(target_arch = "wasm32")]
    let (logic_url, inline_logic) = (None::<String>, logic_runtime());
    let config = json!({
        "width": animation.width, "height": animation.height, "fps": animation.fps,
        "keys": animation.keys, "canvas": animation.canvas, "sprites": sprites,
        "logicUrl": logic_url, "logic": inline_logic, "program": animation.source,
    })
    .to_string()
    .replace('<', "\\u003c");
    let browser = if shared.is_some() { "" } else { BROWSER.source };
    let script = BROWSER.game_script_tag(
        shared,
        &format!("{browser}\n__RuneAsciiBrowser.mount({config});"),
    )?;
    let title = html_escape(title);
    Ok(format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} | ASCII Animator</title>
<style>
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; padding: 1rem; font: 1rem system-ui, sans-serif; background: #101c20; color: #e6f3ee; }}
  main {{ max-width: 64rem; margin-inline: auto; }}
  canvas {{ display: block; width: 100%; height: auto; background: #081418; border: 1px solid #4e6e70; border-radius: 8px; }}
  .controls {{ display: flex; flex-wrap: wrap; gap: .4rem; margin-top: .7rem; }}
  button {{ padding: .5rem .8rem; min-height: 44px; text-transform: none; font: inherit; border: 1px solid #648889; border-radius: 6px; background: #1c373e; color: inherit; cursor: pointer; }}
  button:focus-visible, canvas:focus-visible {{ outline: 2px solid #82ead3; outline-offset: 2px; }}
</style>
</head>
<body>
<main>
  <canvas tabindex="0" aria-label="{title} character display" aria-describedby="ascii-controls"></canvas>
  <div class="controls" id="ascii-controls" role="group" aria-label="Animation controls">
    <button type="button" id="ascii-play">Play</button>
    <button type="button" id="ascii-reset">Reset</button>
  </div>
  <p role="status" id="ascii-status"></p>
</main>
{script}
</body>
</html>"#
    ))
}
