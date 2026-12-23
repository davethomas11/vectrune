//! High-fidelity 2D sprite engine (`type = sprite2d`).
//!
//! Compiles compact Rune vector sprites (`type = svg`, default) and raster PNG/atlas sprites
//! (`type = png`), shares `@Logic`, `@Controls`, `@Sound`/`@Music`, and persistence with the rest
//! of Vectrune, and emits a hardware-accelerated draw-list runtime for Web and Desktop.

pub mod assets;

use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value as Json};
use std::collections::HashMap;

fn text<'a>(section: &'a crate::rune_ast::Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str)
}

pub struct Game {
    pub title: String,
    pub width: usize,
    pub height: usize,
    pub script: String,
}

fn validate_layers(layers: &Json) -> Result<()> {
    let list = layers
        .as_array()
        .context("Scene layers must be a list of layer descriptors or state paths")?;
    ensure!(!list.is_empty(), "Scene layers cannot be empty");
    for item in list {
        if item.is_string() {
            continue;
        }
        let obj = item
            .as_object()
            .context("Each layer must be a state path string or { type, state, ... } object")?;
        let kind = obj.get("type").and_then(Json::as_str).unwrap_or("sprites");
        ensure!(
            matches!(kind, "sprites" | "shapes" | "parallax" | "starfield" | "ui"),
            "Unsupported sprite2d layer type '{kind}' (expected sprites, shapes, parallax, starfield, or ui)"
        );
        if kind != "starfield" {
            ensure!(
                obj.get("state")
                    .and_then(Json::as_str)
                    .is_some_and(|s| !s.is_empty()),
                "Layer of type '{kind}' needs a non-empty 'state' path"
            );
        }
        if let Some(blend) = obj.get("blend") {
            ensure!(
                blend
                    .as_str()
                    .is_some_and(|b| matches!(b, "normal" | "add" | "screen" | "multiply")),
                "Layer blend must be normal, add, screen, or multiply"
            );
        }
    }
    Ok(())
}

const BROWSER_RUNTIME: crate::apps::rune_web::shared_runtime::RuntimeBundle =
    crate::apps::rune_web::shared_runtime::RuntimeBundle::new(
        "rune-sprite2d",
        include_str!("../../../runtime/rune-web/dist/rune-sprite2d.js"),
    );

pub fn compile(doc: &RuneDocument) -> Result<Game> {
    compile_with_runtime(doc, BROWSER_RUNTIME.source)
}

fn compile_with_runtime(doc: &RuneDocument, runtime_source: &str) -> Result<Game> {
    use crate::apps::rune_web::{jscodegen::JsCodegen, parser::parse_rune_web_frontend};

    let app = doc.get_section("App").context("sprite2d game needs @App")?;
    let scene_name = text(app, "scene").context("sprite2d @App needs scene = <name>")?;
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", scene_name])
        .with_context(|| format!("Unknown @Scene/{scene_name}"))?;
    let logic_name = text(scene, "logic").context("Scene needs logic = <name>")?;

    let resolution = if app.kv.contains_key("resolution") {
        assets::integers(app.kv.get("resolution"), 2, "App resolution")?
    } else {
        vec![960, 540]
    };
    ensure!(
        resolution.iter().all(|n| (32..=4096).contains(n)),
        "sprite2d resolution must be 32–4096 per axis"
    );

    let tick_rate = app
        .kv
        .get("tick_rate")
        .map(assets::json_value)
        .unwrap_or(json!(60));
    ensure!(
        tick_rate
            .as_f64()
            .is_some_and(|n| (1.0..=120.0).contains(&n) && n.fract() == 0.0),
        "tick_rate must be an integer from 1 to 120"
    );

    let mut parse_doc = doc.clone();
    if !parse_doc
        .sections
        .iter()
        .any(|s| s.path.first().map(String::as_str) == Some("Page"))
    {
        parse_doc.sections.push(crate::rune_ast::Section {
            path: vec!["Page".into(), scene_name.into()],
            kv: HashMap::from([("logic".into(), Value::String(logic_name.into()))]),
            series: HashMap::from([("view".into(), vec![Value::String("div \"\"".into())])]),
            records: vec![],
            mapper_config: None,
            source_file: None,
        });
    }
    let frontend = parse_rune_web_frontend(&parse_doc, scene_name)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let logic = frontend
        .logic_definitions
        .get(logic_name)
        .context("Unknown scene @Logic")?
        .clone();
    ensure!(
        logic.timer.is_none(),
        "sprite2d scenes own the game clock; remove @Logic timer"
    );
    for action in ["start", "tick"] {
        ensure!(
            logic.actions.contains_key(action),
            "sprite2d logic needs action {action}"
        );
    }

    let mut config = assets::compile_assets(doc)?;
    config["width"] = json!(resolution[0]);
    config["height"] = json!(resolution[1]);
    config["tickRate"] = tick_rate;

    let bg = assets::normalize_color(text(scene, "background").unwrap_or("#080c16"))?;
    ensure!(bg != "none", "Scene background cannot be transparent");
    config["background"] = json!(bg);

    config["camera"] = scene
        .kv
        .get("camera")
        .map(assets::json_value)
        .unwrap_or(Json::Null);
    if let Some(cam_field) = config["camera"].as_str() {
        ensure!(
            logic.state.contains_key(cam_field),
            "Scene camera field '{cam_field}' is missing from @Logic state"
        );
    }

    config["cutscene"] = scene
        .kv
        .get("cutscene")
        .map(assets::json_value)
        .unwrap_or(Json::Null);
    if let Some(cs_field) = config["cutscene"].as_str() {
        ensure!(
            logic.state.contains_key(cs_field),
            "Scene cutscene field '{cs_field}' is missing from @Logic state"
        );
    }
    if let Some(cutscenes) = config["cutscenes"].as_object() {
        for (name, cs) in cutscenes {
            if let Some(next_action) = cs.get("next").and_then(Json::as_str) {
                ensure!(
                    logic.actions.contains_key(next_action),
                    "@Cutscene/{name}: next action '{next_action}' is missing from @Logic"
                );
            }
        }
    }

    config["layers"] = scene
        .kv
        .get("layers")
        .map(assets::json_value)
        .unwrap_or(json!([]));
    validate_layers(&config["layers"])?;

    config["overlays"] = scene
        .kv
        .get("overlays")
        .map(assets::json_value)
        .unwrap_or(json!({}));
    ensure!(
        config["overlays"]
            .as_object()
            .is_some_and(|m| m.values().all(Json::is_string)),
        "Scene overlays must map status names to text"
    );

    config["commands"] = scene
        .kv
        .get("commands")
        .map(assets::json_value)
        .unwrap_or(json!({}));
    ensure!(
        config["commands"]
            .as_object()
            .is_some_and(|map| map.values().all(|v| v
                .as_str()
                .is_some_and(|name| logic.actions.contains_key(name)))),
        "Scene commands must map keys to existing actions"
    );

    config["keys"] = scene
        .kv
        .get("keys")
        .map(assets::json_value)
        .unwrap_or(json!({
            "ArrowLeft": "left",
            "ArrowRight": "right",
            "ArrowUp": "up",
            "ArrowDown": "down",
            "KeyA": "left",
            "KeyD": "right",
            "KeyW": "up",
            "KeyS": "down",
            "Space": "fire"
        }));
    ensure!(
        config["keys"]
            .as_object()
            .is_some_and(|map| map.values().all(Json::is_string)),
        "Scene keys must map keyboard codes to input names"
    );

    config["persistence"] = scene
        .kv
        .get("persistence")
        .map(assets::json_value)
        .unwrap_or(Json::Null);
    if !config["persistence"].is_null() {
        let save = &config["persistence"];
        ensure!(
            save["key"].as_str().is_some_and(|s| !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')),
            "Persistence key must contain 1-64 letters, digits, hyphens or underscores"
        );
        let field = save["state"]
            .as_str()
            .context("Persistence needs a state field")?;
        ensure!(
            logic.state.contains_key(field),
            "Persistence state field is missing"
        );
        crate::apps::pixel::validate_save_schedule(save, &logic)?;
    }

    if let Some(profile) = crate::apps::game_controls::compile(doc, scene)? {
        crate::apps::game_controls::validate_actions(&profile, |name| {
            logic.actions.contains_key(name)
        })?;
        config["keys"] = json!(profile["keys"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(code, binding)| {
                binding
                    .as_str()
                    .or_else(|| binding["input"].as_str())
                    .map(|name| (code.clone(), json!(name)))
            })
            .collect::<Map<String, Json>>());
        config["commands"] = json!(profile["commands"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, action)| action.as_str().is_some_and(|s| !s.starts_with("host.")))
            .map(|(key, action)| (key.clone(), action.clone()))
            .collect::<Map<String, Json>>());
        config["controls"] = profile;
    }

    let runtime = format!(
        "{}\n__RuneSprite2DRuntime.configure({});",
        runtime_source,
        config.to_string().replace('<', "\\u003c")
    );
    let script = JsCodegen::new(
        crate::apps::rune_web::ast::ViewNode::Comment("sprite2d".into()),
        logic,
        "{}".into(),
        None,
        HashMap::new(),
        None,
        None,
        None,
        frontend.sounds,
        frontend.music,
    )
    .with_partitions(frontend.partitions)
    .generate_with_runtime(&runtime)
    .replacen("__RuneWeb.boot({", "__RuneSprite2DRuntime.boot({", 1);

    Ok(Game {
        title: text(app, "name").unwrap_or("Rune Sprite2D").into(),
        width: resolution[0] as usize,
        height: resolution[1] as usize,
        script,
    })
}

pub async fn html(doc: &RuneDocument) -> Result<String> {
    export_html(doc, None).await
}

pub async fn export_html(
    doc: &RuneDocument,
    runtime: Option<(&std::path::Path, &str)>,
) -> Result<String> {
    let game = if runtime.is_some() {
        compile_with_runtime(doc, "")?
    } else {
        compile(doc)?
    };
    let script = BROWSER_RUNTIME.game_script_tag(runtime, &game.script)?;
    if let Some(shell) = doc.get_section("App").and_then(|s| text(s, "shell")) {
        let frontend = crate::apps::rune_web::parser::parse_rune_web_frontend(doc, shell)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let page = frontend
            .page_views
            .get(shell)
            .with_context(|| format!("Unknown shell @Page/{shell}"))?;
        fn count_canvases(node: &Json) -> usize {
            match node {
                Json::Object(map) => {
                    let own = map.get("Element").is_some_and(|el| {
                        el["tag"] == "canvas" && el["attrs"].get("data-rune-sprite2d").is_some()
                    }) as usize;
                    own + map.values().map(count_canvases).sum::<usize>()
                }
                Json::Array(nodes) => nodes.iter().map(count_canvases).sum(),
                _ => 0,
            }
        }
        if count_canvases(&serde_json::to_value(&page.view_tree)?) != 1 {
            bail!("sprite2d shell must contain one canvas data-rune-sprite2d=true");
        }
        let mut shell_doc = doc.clone();
        shell_doc
            .sections
            .retain(|s| s.path.first().map(String::as_str) != Some("Frontend"));
        shell_doc.sections.push(crate::rune_ast::Section {
            path: vec!["Frontend".into()],
            kv: HashMap::from([
                ("type".into(), Value::String("rune-web".into())),
                ("page".into(), Value::String(shell.into())),
                ("path".into(), Value::String("/".into())),
            ]),
            series: HashMap::new(),
            records: vec![],
            mapper_config: None,
            source_file: None,
        });
        let html =
            crate::apps::rune_web::export_static_html(&shell_doc, "/", runtime, None).await?;
        return Ok(html.replace("</body>", &format!("{script}</body>")));
    }

    let title = game
        .title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let shell = include_str!("shell.html")
        .replace("__TITLE__", &title)
        .replace("__WIDTH__", &game.width.to_string())
        .replace("__HEIGHT__", &game.height.to_string());
    Ok(shell.replace("<script>/*__GAME__*/</script>", &script))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn router(doc: &RuneDocument) -> axum::Router {
    use axum::{response::Html, routing::get};
    match html(doc).await {
        Ok(html) => {
            let router =
                axum::Router::new().route("/", get(move || async move { Html(html.clone()) }));
            crate::partitions::mount_partial_routes(router, std::sync::Arc::new(doc.clone()), None)
        }
        Err(error) => {
            let error = error.to_string();
            axum::Router::new().fallback(move || {
                let error = error.clone();
                async move { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, error) }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::load_rune_document_from_path;
    use std::path::Path;

    #[test]
    fn compiles_and_simulates_star_viper_in_quickjs() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/games/sprite2d/star_viper/star_viper.rune");
        let doc = load_rune_document_from_path(&path).expect("load star_viper.rune");
        let game = compile(&doc).expect("compile star_viper");
        assert_eq!(game.title, "Star Viper");
        assert_eq!(game.width, 960);
        assert_eq!(game.height, 540);

        let rt = rquickjs::Runtime::new().unwrap();
        let ctx = rquickjs::Context::full(&rt).unwrap();
        ctx.with(|ctx| {
            ctx.eval::<(), _>(game.script.as_str())
                .map_err(|e| rquickjs::CaughtError::from_error(&ctx, e).to_string())
                .expect("boot star_viper script in QuickJS");
            let summary: String = ctx
                .eval(
                    r#"
                    const initialStatus = __RuneSprite2D.app.state.status;
                    // Click title screen -> opens glowing 2D Star Chart map
                    __RuneSprite2D.click(480, 378);
                    const mapStatus = __RuneSprite2D.app.state.status;
                    // Click DEPLOY button on map -> enters Orbital Gate briefing cutscene
                    __RuneSprite2D.click(790, 466);
                    const inBriefing = __RuneSprite2D.inCutscene;
                    // Advance first line then skip to launch gameplay
                    __RuneSprite2D.step({});
                    __RuneSprite2D.click(480, 450);
                    __RuneSprite2D.skipCutscene();
                    for (let i = 0; i < 120; i++) {
                        __RuneSprite2D.step({ right: i < 20, up: i >= 20 && i < 35, fire: true });
                    }
                    const f = __RuneSprite2D.frame();
                    JSON.stringify({
                        initialStatus,
                        mapStatus,
                        inBriefing,
                        inCutsceneAfter: __RuneSprite2D.inCutscene,
                        status: __RuneSprite2D.app.state.status,
                        px: __RuneSprite2D.app.state.player.x,
                        beams: __RuneSprite2D.app.state.beams.length,
                        enemies: __RuneSprite2D.app.state.enemies.length,
                        layers: f.layers.length,
                        hud: __RuneSprite2D.app.state.hud.length,
                    });
                    "#,
                )
                .map_err(|e| rquickjs::CaughtError::from_error(&ctx, e).to_string())
                .expect("simulate star_viper");
            let v: Json = serde_json::from_str(&summary).unwrap();
            assert_eq!(v["initialStatus"], "ready", "summary: {summary}");
            assert_eq!(
                v["mapStatus"], "map",
                "click on title should open galaxy map: {summary}"
            );
            assert_eq!(
                v["inBriefing"], true,
                "deploy on map should start briefing cutscene: {summary}"
            );
            assert_eq!(
                v["inCutsceneAfter"], false,
                "skip should exit cutscene: {summary}"
            );
            assert_eq!(v["status"], "playing", "summary: {summary}");
            assert!(
                v["px"].as_f64().is_some_and(|x| x > 140.0),
                "ship should move right: {summary}"
            );
            assert!(
                v["beams"].as_u64().is_some_and(|n| n > 0),
                "ship should fire beams: {summary}"
            );
            assert!(
                v["enemies"].as_u64().is_some_and(|n| n > 0),
                "enemies should spawn: {summary}"
            );
            assert!(
                v["layers"].as_u64().is_some_and(|n| n >= 8),
                "frame should have layers: {summary}"
            );
            assert!(
                v["hud"].as_u64().is_some_and(|n| n >= 10),
                "HUD should render power bar: {summary}"
            );
        });
    }

    #[test]
    fn aot_matches_interpreted_star_viper_simulation() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/games/sprite2d/star_viper/star_viper.rune");
        let doc_aot = load_rune_document_from_path(&path).expect("load star_viper.rune");
        let mut doc_interp = doc_aot.clone();
        for sec in &mut doc_interp.sections {
            if sec.path == ["Logic", "viper"] {
                sec.kv
                    .insert("aot".into(), Value::String("disabled".into()));
            }
        }
        let game_aot = compile(&doc_aot).expect("compile AOT");
        let game_interp = compile(&doc_interp).expect("compile interpreted");
        assert!(
            game_aot.script.contains("\"tick\":function(S,L,R)"),
            "expected tick to be AOT compiled"
        );
        assert!(
            game_interp.script.contains("compiledActions: {}"),
            "expected aot = disabled to emit empty compiledActions"
        );

        let run = |script: &str| -> Json {
            let rt = rquickjs::Runtime::new().unwrap();
            let ctx = rquickjs::Context::full(&rt).unwrap();
            ctx.with(|ctx| {
                ctx.eval::<(), _>(script)
                    .map_err(|e| rquickjs::CaughtError::from_error(&ctx, e).to_string())
                    .unwrap();
                let s: String = ctx
                    .eval(
                        r#"
                        __RuneSprite2D.click(480, 378);
                        __RuneSprite2D.click(790, 466);
                        __RuneSprite2D.skipCutscene();
                        for (let i = 0; i < 120; i++) {
                            __RuneSprite2D.step({ right: i < 20, up: i >= 20 && i < 35, fire: true, roll: i === 40 });
                        }
                        JSON.stringify({
                            status: __RuneSprite2D.app.state.status,
                            score: __RuneSprite2D.app.state.score,
                            px: Math.round(__RuneSprite2D.app.state.player.x * 100),
                            py: Math.round(__RuneSprite2D.app.state.player.y * 100),
                            beams: __RuneSprite2D.app.state.beams.length,
                            enemies: __RuneSprite2D.app.state.enemies.length,
                            hud: __RuneSprite2D.app.state.hud.length,
                        });
                        "#,
                    )
                    .map_err(|e| rquickjs::CaughtError::from_error(&ctx, e).to_string())
                    .unwrap();
                serde_json::from_str(&s).unwrap()
            })
        };

        let aot_out = run(&game_aot.script);
        let interp_out = run(&game_interp.script);
        assert_eq!(
            aot_out, interp_out,
            "AOT and interpreted simulation diverged"
        );
    }
}
