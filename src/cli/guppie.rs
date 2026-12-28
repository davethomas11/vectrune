use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, ensure, Context, Result};
use clap::{ArgMatches, Command};
use font8x8::{UnicodeFonts, BASIC_FONTS};

use super::vectormetal::graphics;
use crate::{
    apps::guppie::{native_3d, native_bindings, native_logic, native_persistence, native_scene, native_ui},
    rune_ast::{RuneDocument, Section, Value},
};

mod canvas2d;

use crate::apps::rune_web::shared_runtime::RuntimeBundle;

const GUPPIE_HOST: RuntimeBundle = RuntimeBundle::new(
    "rune-guppie",
    concat!(
        "export function boot(GAME, MODULE, WORKER) {\n",
        include_str!("../../runtime/guppie/canvas2d.js"),
        "\n",
        include_str!("../../runtime/guppie/web-3d.js"),
        "\n",
        include_str!("../../runtime/guppie/web.js"),
        "\n}\n",
    ),
);
fn guppie_worker() -> RuntimeBundle {
    static SOURCE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        format!(
            "{}\n{}\n{}",
            crate::util::runtime_assets::rune_logic_test(),
            include_str!("../../runtime/guppie/lifecycle.js"),
            include_str!("../../runtime/guppie/web-worker.js"),
        )
    });
    RuntimeBundle::new("rune-guppie-worker", SOURCE.as_str())
}
fn guppie_audio() -> RuntimeBundle {
    RuntimeBundle::new(
        "rune-guppie-audio",
        crate::util::runtime_assets::rune_guppie_audio(),
    )
}
const SHARED_INPUT: RuntimeBundle = RuntimeBundle::new(
    "rune-shared-input",
    include_str!("../../runtime/rune-web/dist/rune-shared-input.js"),
);
const ASCII_BROWSER: RuntimeBundle = RuntimeBundle::new(
    "rune-ascii-browser",
    include_str!("../../runtime/rune-web/dist/rune-ascii-browser.js"),
);
fn ascii_logic() -> RuntimeBundle {
    RuntimeBundle::new(
        "rune-logic-test",
        crate::util::runtime_assets::rune_logic_test(),
    )
}
fn pixel_runtime() -> RuntimeBundle {
    RuntimeBundle::new("rune-pixel", crate::util::runtime_assets::rune_pixel())
}
fn pixel3d_runtime() -> RuntimeBundle {
    RuntimeBundle::new(
        "rune-pixel-3d",
        crate::util::runtime_assets::rune_pixel_3d(),
    )
}
fn sprite2d_runtime() -> RuntimeBundle {
    RuntimeBundle::new(
        "rune-sprite2d",
        crate::util::runtime_assets::rune_sprite2d(),
    )
}

fn module_url(config: &graphics::config::Config, runtime: Option<(&Path, &str)>) -> Result<String> {
    if let Some((directory, prefix)) = runtime {
        let engine = crate::apps::rune_web::shared_runtime::VECTORMETAL_RUNTIME
            .publish(directory, prefix)?;
        let module = graphics::shared_web_module(config, &engine)?;
        crate::apps::rune_web::shared_runtime::publish_module(directory, prefix, &module)
    } else {
        Ok(format!(
            "data:text/javascript;base64,{}",
            crate::util::base64::encode_standard(graphics::web_module(config)?)
        ))
    }
}

pub fn command() -> Command {
    Command::new("guppie")
        .about("Compile experimental native Guppie games")
        .subcommand_required(true)
        .subcommand(super::build::command())
}

pub fn run(matches: &ArgMatches) -> Result<()> {
    let (_, args) = matches.subcommand().context("guppie requires build")?;
    let source = args
        .get_one::<PathBuf>("source")
        .context("source required")?;
    let doc = crate::rune_parser::load_rune_document_from_path(source)?;
    ensure!(
        crate::core::get_app_type(&doc).is_some_and(|kind| kind.eq_ignore_ascii_case("guppie")),
        "guppie build requires @App type = guppie"
    );
    super::build::run(args)
}

pub fn web_html(
    doc: &RuneDocument,
    source: &Path,
    show_fallback: bool,
    show_alternates: bool,
    runtime: Option<(&Path, &str)>,
    report_progress: bool,
) -> Result<String> {
    use crate::apps::guppie::interpreter;

    let progress = report_progress
        .then(|| super::vectormetal::BuildProgress::guppie(source))
        .transpose()?;
    let app = section(doc, "App", None)?;
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    let scene = section(doc, "Scene", Some(text(game, "scene")?))?;
    let is_3d = scene.kv.contains_key("things");
    let (config, _, logic) = compile(doc, source, progress.as_ref(), false)?;
    let persistence = native_persistence::compile(doc, scene, &logic)?;
    let logic_name = text(scene, "logic")?;
    let scene_code = native_scene::compile(doc, scene, &logic)?;
    let render = if is_3d {
        None
    } else {
        Some(section(doc, "Render", Some(text(scene, "render")?))?)
    };
    let fallback_owner = render.unwrap_or(scene);
    ensure!(
        !show_fallback || fallback_owner.kv.contains_key("web_fallback"),
        "--show-web-fallback requires @Render or @Scene web_fallback"
    );
    let include_fallback =
        show_fallback || (show_alternates && fallback_owner.kv.contains_key("web_fallback"));
    let fallback = if include_fallback {
        Some(canvas2d::compile(
            fallback_owner,
            source,
            &logic,
            [config.window.width, config.window.height],
        )?)
    } else {
        None
    };
    let mut alternates = Vec::new();
    if show_alternates {
        let owner = render.unwrap_or(scene);
        let value = owner
            .kv
            .get("alternate_render")
            .context("--show-alternate-renders requires @Render or @Scene alternate_render")?;
        let paths = match value {
            Value::Map(paths) => paths,
            _ => bail!("alternate_render requires a map of names to paths"),
        };
        ensure!(
            !paths.is_empty() && paths.len() <= 16,
            "alternate_render supports 1..=16 paths"
        );
        let declaring = owner
            .source_file
            .as_deref()
            .map(Path::new)
            .unwrap_or(source);
        let mut paths = paths.iter().collect::<Vec<_>>();
        paths.sort_by_key(|(name, _)| *name);
        for (name, value) in paths {
            ensure!(!name.is_empty() && name.len() <= 64 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
                "alternate render names must contain only letters, numbers, underscores, or hyphens");
            let path = value
                .as_str()
                .context("alternate render path must be text")?;
            ensure!(!path.is_empty(), "alternate render path cannot be empty");
            let path = declaring.parent().unwrap_or(Path::new(".")).join(path);
            let alternate_doc = crate::rune_parser::load_rune_document_from_path(&path)
                .with_context(|| format!("loading alternate render {}", path.display()))?;
            let compiled =
                compile_alternate(&alternate_doc, &path, &scene_code, &logic, runtime)
                    .with_context(|| format!("compiling alternate render {}", path.display()))?;
            alternates.push((name.clone(), compiled));
        }
    }
    let buffers = config
        .buffers
        .iter()
        .map(|b| native_bindings::Buffer {
            name: b.name.clone(),
            count: b.count,
            stride: b.stride,
            fields: b.fields.clone(),
        })
        .collect::<Vec<_>>();
    let bindings = if let Some(render) = render {
        let rows = render.series.get("bindings").context("@Render requires bindings")?
            .iter().map(|v| v.as_str().map(str::to_owned).context("GPU binding must be text"))
            .collect::<Result<Vec<_>>>()?;
        native_bindings::plan(&logic, &buffers, &rows)?
    } else {
        Vec::new()
    };
    let scene_3d = if is_3d {
        if let Some(progress) = &progress {
            progress.step("Preparing browser 3D scene plan");
        }
        Some(native_3d::compile(doc, scene, &logic, pair(game, "size")?)?.plan)
    } else { None };
    let ui = scene.kv.get("ui").map(|_| section(doc, "UI", Some(text(scene, "ui")?))).transpose()?;
    if let Some(ui) = ui { native_ui::compile(ui, &logic)?; }
    let display = ui.into_iter().flat_map(|ui| ui.series["bindings"].iter())
        .map(|row| {
            let (name, path) = row
                .as_str()
                .context("invalid UI binding")?
                .split_once('=')
                .context("invalid UI binding")?;
            Ok((name.trim().to_owned(), path.trim().to_owned()))
        })
        .collect::<Result<Vec<_>>>()?;
    let styles = ui.into_iter().flat_map(|ui| ui.series["styles"].iter())
        .map(|row| {
            let (name, raw) = row
                .as_str()
                .context("invalid UI style")?
                .split_once('=')
                .context("invalid UI style")?;
            let values = raw
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|value| value.trim().parse::<f32>())
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok((name.trim().to_owned(), values))
        })
        .collect::<Result<Vec<_>>>()?;
    let names = display.iter().map(|(name, _)| name.clone()).collect();
    let effects = ui.map(|ui| native_ui::effects(ui, &names)).transpose()?.unwrap_or_default();
    let panels = ui.map(|ui| native_ui::parse_panels(ui, &names)).transpose()?.unwrap_or_default();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc).map_err(anyhow::Error::msg)?;
    if let Some(progress) = &progress {
        progress.step("Preparing browser game logic and worker");
    }
    let worker_program = if runtime.is_some() {
        interpreter::logic_script_with_runtime(doc, logic_name, &logic, "")?
    } else {
        format!(
            "{}\n{}\n{}",
            interpreter::logic_script(doc, logic_name, &logic)?,
            include_str!("../../runtime/guppie/lifecycle.js"),
            include_str!("../../runtime/guppie/web-worker.js")
        )
    };
    if let Some(progress) = &progress {
        progress.step("Packaging browser renderer and assets");
    }
    let module = module_url(&config, runtime)?;
    let worker_runtime = runtime
        .map(|(directory, prefix)| guppie_worker().publish(directory, prefix))
        .transpose()?;
    let browser_controls = &scene_code.browser_controls;
    let has_browser_controls = !browser_controls["gamepad"]
        .as_object()
        .is_none_or(|map| map.is_empty())
        || browser_controls
            .get("touch")
            .is_some_and(|touch| !touch.is_null())
        || alternates.iter().any(|(_, alternate)| {
            alternate["controls"]["cases"]
                .as_object()
                .is_some_and(|cases| {
                    cases.values().any(|case| {
                        !case["browserControls"]["gamepad"]
                            .as_object()
                            .is_none_or(|map| map.is_empty())
                    })
                })
        });
    let validation = serde_json::json!({
        "omittedEmptyArrays": &logic.omitted_empty_arrays,
        "recordFields": &logic.record_fields,
        "fixedArrayLengths": &logic.fixed_arrays,
        "nestedStringArrays": &logic.nested_string_arrays,
        "nestedRecordArrays": &logic.nested_record_arrays,
        "nestedRecordSources": &logic.nested_record_sources,
        "recordModelArrays": &logic.record_model_arrays,
        "mapTypes": &logic.map_types,
    });
    let data = serde_json::json!({
        "width": config.window.width, "height": config.window.height,
        "buffers": config.buffers.iter().map(|b| &b.name).collect::<Vec<_>>(),
        "bindings": bindings, "ui": display, "effects": effects, "styles": styles, "panels": panels, "fallback": fallback,
        "scene3d": scene_3d,
        "alternates": alternates,
        "audio": {"sounds": sounds, "music": music},
        "workerRuntime": worker_runtime,
        "persistence": persistence.as_ref().map(|p| serde_json::json!({
            "key": p.key, "state": p.state, "maps": logic.map_types,
        })),
        "worker": {
            "tickRate": number(game, "tick_rate", 1, 120)?,
            "tickAction": &scene_code.tick_action,
            "keys": scene_code.keys, "commands": scene_code.commands,
            "browserControls": if has_browser_controls { Some(browser_controls) } else { None },
            "collections": &logic.dynamic_collections,
            "soundNames": &logic.sound_names,
            "modelReferenceArrays": &logic.model_reference_arrays,
            "genericCollections": logic.generic_collections.keys().collect::<Vec<_>>(),
            "sharedCollections": &logic.shared_collections,
            "implicitCollections": logic.implicit_model_collections.union(&logic.implicit_generic_collections).collect::<Vec<_>>(),
            "fixedArrays": &logic.checked_arrays,
            "schema": &logic.state,
            "implicitNumbers": &logic.implicit_numbers,
            "implicitScalars": &logic.implicit_scalar_defaults,
            "collectionSchemas": &logic.generic_collections,
            "implicitModelStates": &logic.implicit_model_states,
            "implicitFlatRecords": &logic.implicit_flat_records,
            "openModelRecords": &logic.open_model_records,
            "omittedScalarFields": &logic.omitted_scalar_fields,
            "omittedRecordFields": &logic.omitted_record_fields,
            "hostRecords": &logic.host_records,
            "nullableRecords": &logic.nullable_records,
            "validation": validation,
            "sideMaps": crate::apps::guppie::native_sidemaps::compile_values(doc)?,
            "is3d": is_3d,
        }
    }).to_string().replace('<', "\\u003c");
    let title = crate::apps::rune_web::html_escape(&config.window.title);
    let script_url = |bundle: &RuntimeBundle| -> Result<String> {
        if let Some((directory, prefix)) = runtime {
            Ok(crate::apps::rune_web::html_escape(
                &bundle.publish(directory, prefix)?,
            ))
        } else {
            Ok(format!(
                "data:text/javascript;base64,{}",
                crate::util::base64::encode_standard(bundle.source.as_bytes())
            ))
        }
    };
    let host = if let Some((directory, prefix)) = runtime {
        let host_url = serde_json::to_string(&GUPPIE_HOST.publish(directory, prefix)?)?
            .replace('<', "\\u003c");
        format!("import(new URL({host_url}, location.href)).then(({{boot}}) => boot(GAME, MODULE, WORKER)).catch(error => {{ document.querySelector('[data-guppie-error]').hidden = false; document.querySelector('[data-guppie-status]').textContent = String(error); document.documentElement.dataset.runeGameState = 'ready'; if (window.parent !== window) window.parent.postMessage({{ type: 'rune-game-ready' }}, '*'); }});")
    } else {
        format!(
            "{}\n{}\n{}",
            include_str!("../../runtime/guppie/canvas2d.js"),
            include_str!("../../runtime/guppie/web-3d.js"),
            include_str!("../../runtime/guppie/web.js")
        )
    };
    let html = format!(
        r#"<!doctype html>
<html lang="en" data-rune-game-state="loading"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><style>html,body{{margin:0;width:100%;height:100%;background:#040e11;color:#e6f4f2;font:16px system-ui}}main{{position:relative;width:100%;height:100%;overflow:hidden}}canvas{{display:block;width:100%;height:100%}}[data-guppie-ui]{{position:absolute;transform-origin:top left;pointer-events:none}}[hidden]{{display:none!important}}[data-guppie-error]{{padding:1rem}}[data-guppie-fps]{{position:absolute;right:1rem;top:1rem;color:#a9efff;font:12px monospace;pointer-events:none}}[data-guppie-control-hint]{{position:absolute;left:1rem;bottom:1rem;z-index:2;padding:.4rem;background:#102936;color:white;border-radius:.3rem;font-size:.8rem;pointer-events:none}}[data-guppie-controls]{{position:absolute;right:1rem;bottom:1rem;z-index:2;display:flex;flex-wrap:wrap;gap:.4rem;justify-content:flex-end}}[data-guppie-controls] button{{padding:.55rem .8rem;background:#102936;color:white;border:1px solid #50dfff;border-radius:.4rem;cursor:pointer}}[data-guppie-controls] button small{{opacity:.72;font-size:.72em;margin-left:.35rem}}@media(pointer:coarse),(hover:none){{[data-guppie-controls]{{max-width:calc(100% - 96px);flex-wrap:nowrap;justify-content:flex-start;overflow-x:auto;touch-action:pan-x}}[data-guppie-controls] button{{flex:none;white-space:nowrap}}}}</style></head>
<body><main><canvas data-guppie-canvas aria-label="{title}"></canvas><canvas data-guppie-fallback-canvas aria-label="{title}" hidden></canvas><canvas data-guppie-ascii-canvas aria-label="{title} alternate display" hidden></canvas><canvas data-guppie-input tabindex="-1" aria-hidden="true" style="position:absolute;inset:0;pointer-events:none"></canvas><div data-guppie-ui></div><div data-guppie-fps hidden></div><div data-guppie-control-hint hidden></div><div data-guppie-error hidden role="alert">Unable to start Guppie.<p data-guppie-status></p></div>{controls}</main>
<script src="{audio}"></script>
{input}
{ascii}
<script type="module">const GAME={data}; const MODULE={module}; const WORKER="{worker}";
{host}
</script></body></html>"#,
        audio = script_url(&guppie_audio())?,
        input = if has_browser_controls {
            format!("<script src=\"{}\"></script>", script_url(&SHARED_INPUT)?)
        } else {
            String::new()
        },
        module = serde_json::to_string(&module)?.replace('<', "\\u003c"),
        worker = crate::util::base64::encode_standard(worker_program.as_bytes()),
        ascii = {
            let mut scripts = String::new();
            if alternates.iter().any(|(_, config)| config["kind"] == "ascii") {
                scripts.push_str(&format!(
                    "<script src=\"{}\"></script>",
                    script_url(&ASCII_BROWSER)?
                ));
            }
            if alternates.iter().any(|(_, config)| config["kind"] == "sprite2d") {
                scripts.push_str(&format!(
                    "<script src=\"{}\"></script>",
                    script_url(&sprite2d_runtime())?
                ));
            }
            scripts
        },
        controls = if include_fallback || !alternates.is_empty() {
            let mut buttons = String::new();
            for (index, (name, _)) in alternates.iter().enumerate() {
                let badge = if index < 9 {
                    format!("<small>Shift+{}</small>", index + 1)
                } else {
                    String::new()
                };
                buttons.push_str(&format!(
                    "<button data-guppie-alternate=\"{index}\" type=\"button\">Use {} {badge}</button>",
                    crate::apps::rune_web::html_escape(name)
                ));
            }
            if include_fallback {
                let slot = alternates.len() + 1;
                let badge = if slot <= 9 {
                    format!("<small>Shift+{slot}</small>")
                } else {
                    String::new()
                };
                buttons.push_str(&format!(
                    "<button data-guppie-switch type=\"button\">Use Canvas 2D {badge}</button>"
                ));
            }
            format!("<div data-guppie-controls>{buttons}</div>")
        } else {
            String::new()
        }
    );
    if let Some(progress) = &progress {
        progress.step("Starting browser preview server");
    }
    Ok(html)
}

fn compile_alternate(
    doc: &RuneDocument,
    source: &Path,
    base: &native_scene::Scene,
    game_logic: &native_logic::CompiledLogic,
    runtime: Option<(&Path, &str)>,
) -> Result<serde_json::Value> {
    let app = section(doc, "App", None)?;
    let kind = text(app, "type")?;
    ensure!(
        kind.eq_ignore_ascii_case("ascii-animator")
            || kind == "pixel"
            || kind == "pixel-3d"
            || kind == "sprite2d"
            || kind == "guppie-render",
        "alternate render type must be ascii-animator, pixel, pixel-3d, sprite2d, or guppie-render"
    );
    let scene_name = text(app, "scene")?;
    if kind == "guppie-render" {
        fields(app, &["type", "scene"], &[])?;
        let render = section(doc, "Render", Some(scene_name))?;
        fields(render, &["source", "controls"], &["bindings"])?;
        let declaring = render
            .source_file
            .as_deref()
            .map(Path::new)
            .unwrap_or(source);
        let path = declaring
            .parent()
            .unwrap_or(Path::new("."))
            .join(text(render, "source")?);
        let shader =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let config = graphics::compile(&shader)?;
        let buffers = config
            .buffers
            .iter()
            .map(|b| native_bindings::Buffer {
                name: b.name.clone(),
                count: b.count,
                stride: b.stride,
                fields: b.fields.clone(),
            })
            .collect::<Vec<_>>();
        let rows = render
            .series
            .get("bindings")
            .context("alternate @Render requires bindings")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .context("GPU binding must be text")
            })
            .collect::<Result<Vec<_>>>()?;
        let bindings = native_bindings::plan(game_logic, &buffers, &rows)?;
        let module = module_url(&config, runtime)?;
        return Ok(serde_json::json!({
            "kind": "guppie-render",
            "module": module,
            "buffers": config.buffers.iter().map(|b| &b.name).collect::<Vec<_>>(),
            "bindings": bindings,
            "controls": compile_alternate_controls(doc, render, base, game_logic)?,
        }));
    }
    let scene_kind = if kind.eq_ignore_ascii_case("ascii-animator") {
        "AsciiAnimator"
    } else {
        "Scene"
    };
    let scene = section(doc, scene_kind, Some(scene_name))?;
    let control_section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Render", scene_name]);
    let controls = match control_section {
        Some(render) => {
            ensure!(
                render.kv.keys().all(|key| key == "controls") && render.series.is_empty(),
                "alternate @Render supports controls only"
            );
            compile_alternate_controls(doc, render, base, game_logic)?
        }
        None => serde_json::Value::Null,
    };
    if kind.eq_ignore_ascii_case("ascii-animator") {
        let mut result = if runtime.is_some() {
            crate::apps::ascii_animator::compile_alternate_with_runtime(doc, "")?
        } else {
            crate::apps::ascii_animator::compile_alternate(doc)?
        };
        if let Some((directory, prefix)) = runtime {
            result["runtime"] = serde_json::json!(ascii_logic().publish(directory, prefix)?);
        }
        result["kind"] = serde_json::json!("ascii");
        result["controls"] = controls;
        return Ok(result);
    }
    for field in [
        "persistence",
        "controls",
        "keys",
        "commands",
        "menu",
        "menu_sounds",
        "ui",
        "pause_ui",
        "presentation",
        "title_scene",
        "tv",
        "overlays",
        "hud",
    ] {
        ensure!(
            !scene.kv.contains_key(field),
            "alternate render does not support Scene {field}"
        );
    }
    let frontend = crate::apps::rune_web::parser::parse_rune_web_frontend(doc, scene_name)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    ensure!(
        frontend.sounds.is_empty() && frontend.music.is_empty(),
        "alternate render does not support audio"
    );
    let logic = frontend
        .logic_definitions
        .get(text(scene, "logic")?)
        .context("alternate render requires scene logic")?;
    ensure!(
        logic.keys.is_empty() && logic.timer.is_none(),
        "alternate render does not support logic keys or timers"
    );
    let paint = logic
        .actions
        .get("paint")
        .context("alternate render requires action paint(state)")?;
    ensure!(
        paint.params.len() == 1,
        "alternate render paint must take one state argument"
    );
    let (width, height, script) = if kind == "pixel" {
        let game = if runtime.is_some() {
            crate::apps::pixel::compile_with_runtime(doc, "")?
        } else {
            crate::apps::pixel::compile(doc)?
        };
        (game.width, game.height, game.script)
    } else if kind == "sprite2d" {
        let game = if runtime.is_some() {
            crate::apps::sprite2d::compile_with_runtime(doc, "")?
        } else {
            crate::apps::sprite2d::compile(doc)?
        };
        (game.width, game.height, game.script)
    } else {
        let game = if runtime.is_some() {
            crate::apps::pixel3d::compile_with_runtime(doc, "")?
        } else {
            crate::apps::pixel3d::compile(doc)?
        };
        (game.width, game.height, game.script)
    };
    ensure!(
        (32..=1024).contains(&width) && (32..=1024).contains(&height),
        "alternate render resolution must be 32-1024 per axis"
    );
    let fps = app
        .kv
        .get("tick_rate")
        .map(|v| v.to_json())
        .unwrap_or(serde_json::json!(30));
    ensure!(
        fps.as_f64()
            .is_some_and(|n| (1.0..=60.0).contains(&n) && n.fract() == 0.0),
        "alternate render tick_rate must be 1-60"
    );
    let runtime_url = runtime
        .map(|(directory, prefix)| {
            if kind == "pixel" {
                pixel_runtime().publish(directory, prefix)
            } else if kind == "sprite2d" {
                sprite2d_runtime().publish(directory, prefix)
            } else {
                pixel3d_runtime().publish(directory, prefix)
            }
        })
        .transpose()?;
    Ok(
        serde_json::json!({"kind": kind, "width": width, "height": height, "fps": fps, "program": script, "controls": controls, "runtime": runtime_url}),
    )
}

fn compile_alternate_controls(
    doc: &RuneDocument,
    scene: &Section,
    base: &native_scene::Scene,
    logic: &native_logic::CompiledLogic,
) -> Result<serde_json::Value> {
    let Some(value) = scene.kv.get("controls") else {
        return Ok(serde_json::Value::Null);
    };
    let config = value.to_json();
    let object = config
        .as_object()
        .context("alternate controls must be a state/cases map")?;
    ensure!(
        object
            .keys()
            .all(|key| ["state", "cases", "hints"].contains(&key.as_str())),
        "unknown alternate controls field"
    );
    let state = config["state"]
        .as_str()
        .context("alternate controls needs a state path")?;
    ensure!(
        !state.contains('[') && logic.state.get(state) == Some(&native_logic::Type::String),
        "alternate controls state must name a non-array string game state path"
    );
    let cases = config["cases"]
        .as_object()
        .context("alternate controls needs cases")?;
    ensure!(
        !cases.is_empty() && cases.len() <= 16,
        "alternate controls needs 1-16 cases"
    );
    let hints = match config.get("hints") {
        Some(value) => {
            let hints = value
                .as_object()
                .context("alternate controls hints must be a map")?;
            ensure!(
                hints.iter().all(|(name, hint)| cases.contains_key(name)
                    && hint
                        .as_str()
                        .is_some_and(|s| s.len() <= 120 && s.is_ascii())),
                "alternate control hints must be ASCII text for declared cases"
            );
            hints.clone()
        }
        None => serde_json::Map::new(),
    };
    let mut compiled = serde_json::Map::new();
    for (case, name) in cases {
        ensure!(
            !case.is_empty() && case.len() <= 64,
            "invalid alternate controls case"
        );
        let name = name
            .as_str()
            .context("alternate controls case must name a profile")?;
        let mut profile_scene = scene.clone();
        profile_scene.kv.clear();
        profile_scene.series.clear();
        profile_scene
            .kv
            .insert("controls".into(), Value::String(name.into()));
        let profile = crate::apps::game_controls::compile(doc, &profile_scene)?
            .context("missing alternate controls")?;
        ensure!(
            profile["mouse"].as_object().is_some_and(|m| m.is_empty()),
            "alternate controls do not support mouse"
        );
        ensure!(
            profile.get("touch").is_none_or(serde_json::Value::is_null),
            "alternate controls do not support touch"
        );
        let mut keys = base.keys.clone();
        let mut commands = base.commands.clone();
        let overrides = profile["keys"]
            .as_object()
            .context("invalid alternate keys")?;
        let command_overrides = profile["commands"]
            .as_object()
            .context("invalid alternate commands")?;
        for code in overrides.keys().chain(command_overrides.keys()) {
            ensure!(
                native_scene::supported_key(code),
                "unsupported alternate physical key {code}"
            );
        }
        for (code, target) in overrides {
            ensure!(
                !command_overrides.contains_key(code),
                "alternate control {code} cannot be both an input and a command"
            );
            keys.remove(code);
            commands.remove(code);
            if !target.is_null() {
                let target = target
                    .as_str()
                    .context("alternate keys must name boolean inputs")?;
                ensure!(
                    logic.inputs.contains(target),
                    "unknown alternate input {target}"
                );
                keys.insert(code.clone(), target.to_owned());
            }
        }
        for (code, target) in command_overrides {
            keys.remove(code);
            commands.remove(code);
            if !target.is_null() {
                let target = target
                    .as_str()
                    .context("alternate commands must name actions")?;
                ensure!(
                    logic.actions.get(target).is_some_and(Vec::is_empty),
                    "alternate command {target} must name an action with no parameters"
                );
                commands.insert(code.clone(), target.to_owned());
            }
        }
        let mut browser_controls = base.browser_controls.clone();
        let gamepad = browser_controls["gamepad"]
            .as_object_mut()
            .context("missing gamepad mappings")?;
        for (code, binding) in profile["gamepad"]
            .as_object()
            .context("invalid alternate gamepad")?
        {
            if binding.is_null() {
                gamepad.remove(code);
            } else {
                gamepad.insert(code.clone(), binding.clone());
            }
        }
        native_scene::validate_controls_profile(&browser_controls, logic)?;
        compiled.insert(case.clone(), serde_json::json!({"keys": keys, "commands": commands, "hint": hints.get(case), "browserControls": browser_controls}));
    }
    Ok(serde_json::json!({"state": state, "cases": compiled}))
}

#[cfg(feature = "guppie-preview")]
pub fn preview(doc: &RuneDocument, source: &Path) -> Result<()> {
    use crate::apps::guppie::{interpreter::Interpreter, preview};

    let progress = super::vectormetal::BuildProgress::guppie(source)?;
    let app = section(doc, "App", None)?;
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    let scene = section(doc, "Scene", Some(text(game, "scene")?))?;
    let (config, _, logic) = compile(doc, source, Some(&progress), false)?;
    let logic_name = text(scene, "logic")?;
    progress.step("Preparing interpreted game state");
    let mut interpreter = Interpreter::with_metadata(doc, logic_name, &logic)?;
    let persistence = native_persistence::compile(doc, scene, &logic)?;
    if let Some(config) = &persistence {
        interpreter.configure_persistence(config, &logic)?;
    }
    let scene_code = native_scene::compile(doc, scene, &logic)?;
    progress.step("Preparing preview scene and UI");
    let (bindings, scene_3d) = if scene.kv.contains_key("things") {
        (
            Vec::new(),
            Some(native_3d::compile(doc, scene, &logic, pair(game, "size")?)?.plan),
        )
    } else {
        let render = section(doc, "Render", Some(text(scene, "render")?))?;
        let buffers = config
            .buffers
            .iter()
            .map(|buffer| native_bindings::Buffer {
                name: buffer.name.clone(),
                count: buffer.count,
                stride: buffer.stride,
                fields: buffer.fields.clone(),
            })
            .collect::<Vec<_>>();
        let rows = render.series["bindings"]
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .context("GPU binding must be text")
            })
            .collect::<Result<Vec<_>>>()?;
        (native_bindings::plan(&logic, &buffers, &rows)?, None)
    };
    let mut display = Vec::new();
    let mut styles = Vec::new();
    let mut panels = Vec::new();
    let mut effects = Default::default();
    if let Some(ui_name) = scene.kv.get("ui") {
        let ui = section(
            doc,
            "UI",
            Some(ui_name.as_str().context("invalid UI name")?),
        )?;
        native_ui::compile(ui, &logic)?;
        for row in &ui.series["bindings"] {
            let (label, path) = row
                .as_str()
                .context("UI binding must be text")?
                .split_once('=')
                .context("UI binding requires =")?;
            display.push((label.trim().to_owned(), path.trim().to_owned()));
        }
        for row in &ui.series["styles"] {
            let (label, values) = row
                .as_str()
                .context("UI style must be text")?
                .split_once('=')
                .context("UI style requires =")?;
            let values = values
                .trim()
                .strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .context("invalid UI style")?
                .split(',')
                .map(|value| value.trim().parse::<f32>())
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(values.len() == 7, "UI style requires seven values");
            styles.push((
                label.trim().to_owned(),
                [values[0], values[1]],
                values[2],
                [values[3], values[4], values[5], values[6]],
            ));
        }
        let names = display.iter().map(|(name, _)| name.clone()).collect();
        effects = native_ui::effects(ui, &names)?;
        panels = native_ui::parse_panels(ui, &names)?;
    }
    let style_refs = styles
        .iter()
        .map(|(name, position, size, color)| (name.as_str(), *position, *size, *color))
        .collect::<Vec<_>>();
    let panel_refs = panels
        .iter()
        .map(|(name, rect, color)| (name.as_str(), *rect, *color))
        .collect::<Vec<_>>();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc).map_err(anyhow::Error::msg)?;
    let audio = serde_json::json!({"sounds": sounds, "music": music}).to_string();
    let glyphs =
        std::array::from_fn(|index| BASIC_FONTS.get(char::from(index as u8)).unwrap_or([0; 8]));
    progress.step("Opening native preview window");
    progress.finish();
    preview::run(
        &serde_json::to_string(&config)?,
        preview::Game {
            interpreter,
            tick_action: scene_code.tick_action.clone(),
            bindings,
            scene_3d,
            ui: display,
            scene_3d_cache: Default::default(),
        },
        number(game, "tick_rate", 1, 120)?,
        scene_code.keys,
        scene_code.commands,
        &style_refs,
        &panel_refs,
        effects,
        glyphs,
        &audio,
        persistence.as_ref().map(|p| (p.folder.as_str(), p.key.as_str())),
    )
}

#[cfg(feature = "guppie-preview")]
pub fn game_size(doc: &RuneDocument) -> Result<(u32, u32)> {
    let app = section(doc, "App", None)?;
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    let [w, h] = pair(game, "size")?;
    Ok((w.round() as u32, h.round() as u32))
}

#[cfg(feature = "guppie-preview")]
#[allow(clippy::too_many_arguments)]
pub fn record_headless<W: std::io::Write + ?Sized>(
    doc: &RuneDocument,
    source: &Path,
    initial_renderer: &str,
    requested_renderers: &BTreeSet<String>,
    allow_fallback: bool,
    width_override: Option<u32>,
    height_override: Option<u32>,
    fps: f64,
    frames: u32,
    events: Vec<crate::apps::guppie::preview::record::ScriptEvent>,
    capture_audio: bool,
    audio_sample_rate: u32,
    writer: &mut W,
) -> Result<(u32, u32, Option<Vec<f32>>)> {
    use crate::apps::guppie::{
        interpreter::Interpreter,
        preview::{
            self,
            record::{AlternateTarget, GuppieRecordInput},
        },
    };

    let app = section(doc, "App", None)?;
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    let scene = section(doc, "Scene", Some(text(game, "scene")?))?;
    let (config, _, logic) = compile(doc, source, None, false)?;
    let logic_name = text(scene, "logic")?;
    let interpreter = Interpreter::with_metadata(doc, logic_name, &logic)?;
    let scene_code = native_scene::compile(doc, scene, &logic)?;

    let game_size = pair(game, "size")?;
    let width = width_override.unwrap_or(game_size[0].round() as u32);
    let height = height_override.unwrap_or(game_size[1].round() as u32);

    let (bindings, scene_3d, render_section) = if scene.kv.contains_key("things") {
        (
            Vec::new(),
            Some(native_3d::compile(doc, scene, &logic, game_size)?.plan),
            None,
        )
    } else {
        let render = section(doc, "Render", Some(text(scene, "render")?))?;
        let buffers = config
            .buffers
            .iter()
            .map(|buffer| native_bindings::Buffer {
                name: buffer.name.clone(),
                count: buffer.count,
                stride: buffer.stride,
                fields: buffer.fields.clone(),
            })
            .collect::<Vec<_>>();
        let rows = render.series["bindings"]
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .context("GPU binding must be text")
            })
            .collect::<Result<Vec<_>>>()?;
        (native_bindings::plan(&logic, &buffers, &rows)?, None, Some(render))
    };

    // Load any requested alternate renderers (guppie-render or ascii-animator).
    let mut alternates = std::collections::BTreeMap::new();
    let alt_map = render_section
        .and_then(|r| r.kv.get("alternate_render"))
        .or_else(|| scene.kv.get("alternate_render"));
    let declaring_base = render_section
        .and_then(|r| r.source_file.as_deref())
        .or(scene.source_file.as_deref())
        .map(Path::new)
        .unwrap_or(source)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();

    let mut effective_initial = initial_renderer.to_string();
    let mut remapped_events = events;

    for name in requested_renderers {
        if name == "default" || name == "vectormetal" {
            continue;
        }
        let rel_path = alt_map.and_then(|v| match v {
            Value::Map(map) => map.get(name).and_then(Value::as_str),
            _ => None,
        });
        let Some(rel_path) = rel_path else {
            if allow_fallback {
                eprintln!("Warning: renderer '{name}' not declared; falling back to vectormetal");
                remap_renderer_name(&mut effective_initial, &mut remapped_events, name, "vectormetal");
                continue;
            }
            bail!(
                "Renderer '{name}' is not declared in alternate_render (use --allow-fallback to fall back to vectormetal)"
            );
        };
        let alt_path = declaring_base.join(rel_path);
        let alt_doc = crate::rune_parser::load_rune_document_from_path(&alt_path)
            .with_context(|| format!("loading alternate renderer {}", alt_path.display()))?;
        let alt_app = section(&alt_doc, "App", None)?;
        let alt_kind = text(alt_app, "type")?;
        if alt_kind == "guppie-render" {
            let alt_scene = text(alt_app, "scene")?;
            let alt_render = section(&alt_doc, "Render", Some(alt_scene))?;
            let alt_base = alt_render
                .source_file
                .as_deref()
                .map(Path::new)
                .unwrap_or(&alt_path)
                .parent()
                .unwrap_or(Path::new("."));
            let shader_path = alt_base.join(text(alt_render, "source")?);
            let shader_src = fs::read_to_string(&shader_path)
                .with_context(|| format!("reading {}", shader_path.display()))?;
            let alt_config = graphics::compile(&shader_src)?;
            let buffers = alt_config
                .buffers
                .iter()
                .map(|b| native_bindings::Buffer {
                    name: b.name.clone(),
                    count: b.count,
                    stride: b.stride,
                    fields: b.fields.clone(),
                })
                .collect::<Vec<_>>();
            let rows = alt_render
                .series
                .get("bindings")
                .context("alternate @Render requires bindings")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .context("GPU binding must be text")
                })
                .collect::<Result<Vec<_>>>()?;
            let alt_bindings = native_bindings::plan(&logic, &buffers, &rows)?;
            alternates.insert(
                name.clone(),
                AlternateTarget::Gpu {
                    config_json: serde_json::to_string(&alt_config)?,
                    bindings: alt_bindings,
                },
            );
        } else if alt_kind.eq_ignore_ascii_case("ascii-animator") {
            let compiled = crate::apps::ascii_animator::compile_alternate_with_runtime(&alt_doc, "")?;
            let logic_script = compiled["program"]
                .as_str()
                .context("Missing compiled ASCII alternate program")?
                .to_string();
            let cols = compiled["width"].as_u64().unwrap_or(80) as u32;
            let rows = compiled["height"].as_u64().unwrap_or(27) as u32;
            alternates.insert(
                name.clone(),
                AlternateTarget::Ascii {
                    logic_script,
                    cols,
                    rows,
                },
            );
        } else if allow_fallback {
            eprintln!(
                "Warning: alternate renderer '{name}' (type '{alt_kind}') is browser-only; falling back to vectormetal"
            );
            remap_renderer_name(&mut effective_initial, &mut remapped_events, name, "vectormetal");
        } else {
            bail!(
                "Alternate renderer '{name}' has type '{alt_kind}', which is not supported in native headless mode yet (supported: vectormetal, guppie-render, ascii-animator; pass --allow-fallback to substitute vectormetal)"
            );
        }
    }

    let mut display = Vec::new();
    let mut styles = Vec::new();
    let mut panels = Vec::new();
    let mut effects = Default::default();
    if let Some(ui_name) = scene.kv.get("ui") {
        let ui = section(
            doc,
            "UI",
            Some(ui_name.as_str().context("invalid UI name")?),
        )?;
        native_ui::compile(ui, &logic)?;
        for row in &ui.series["bindings"] {
            let (label, path) = row
                .as_str()
                .context("UI binding must be text")?
                .split_once('=')
                .context("UI binding requires =")?;
            display.push((label.trim().to_owned(), path.trim().to_owned()));
        }
        for row in &ui.series["styles"] {
            let (label, values) = row
                .as_str()
                .context("UI style must be text")?
                .split_once('=')
                .context("UI style requires =")?;
            let values = values
                .trim()
                .strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .context("invalid UI style")?
                .split(',')
                .map(|value| value.trim().parse::<f32>())
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(values.len() == 7, "UI style requires seven values");
            styles.push((
                label.trim().to_owned(),
                [values[0], values[1]],
                values[2],
                [values[3], values[4], values[5], values[6]],
            ));
        }
        let names = display.iter().map(|(name, _)| name.clone()).collect();
        effects = native_ui::effects(ui, &names)?;
        panels = native_ui::parse_panels(ui, &names)?;
    }
    let style_refs = styles
        .iter()
        .map(|(name, position, size, color)| (name.as_str(), *position, *size, *color))
        .collect::<Vec<_>>();
    let panel_refs = panels
        .iter()
        .map(|(name, rect, color)| (name.as_str(), *rect, *color))
        .collect::<Vec<_>>();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc).map_err(anyhow::Error::msg)?;
    let audio = serde_json::json!({"sounds": sounds, "music": music}).to_string();
    let glyphs =
        std::array::from_fn(|index| BASIC_FONTS.get(char::from(index as u8)).unwrap_or([0; 8]));

    let captured_audio = preview::record::record_guppie(
        GuppieRecordInput {
            config_json: serde_json::to_string(&config)?,
            game: preview::Game {
                interpreter,
                tick_action: scene_code.tick_action.clone(),
                bindings,
                scene_3d,
                ui: display,
                scene_3d_cache: Default::default(),
            },
            tick_rate: number(game, "tick_rate", 1, 120)?,
            keys: scene_code.keys,
            commands: scene_code.commands,
            styles: style_refs,
            panels: panel_refs,
            effects,
            glyphs,
            audio_assets_json: audio,
            alternates,
            initial_renderer: effective_initial,
            width,
            height,
            fps,
            frames,
            events: remapped_events,
            capture_audio,
            audio_sample_rate,
        },
        writer,
    )?;

    Ok((width, height, captured_audio))
}

#[cfg(feature = "guppie-preview")]
fn remap_renderer_name(
    initial: &mut String,
    events: &mut [crate::apps::guppie::preview::record::ScriptEvent],
    from: &str,
    to: &str,
) {
    if initial == from {
        *initial = to.to_string();
    }
    for ev in events {
        if let crate::apps::guppie::preview::record::ScriptAction::SwitchRenderer(target) =
            &mut ev.action
        {
            if target == from {
                *target = to.to_string();
            }
        }
    }
}

fn section<'a>(doc: &'a RuneDocument, kind: &str, name: Option<&str>) -> Result<&'a Section> {
    let matches: Vec<_> = doc
        .sections
        .iter()
        .filter(|s| {
            s.path.first().is_some_and(|p| p == kind)
                && match name {
                    Some(name) => s.path.len() == 2 && s.path[1] == name,
                    None => s.path.len() == 1,
                }
        })
        .collect();
    ensure!(
        matches.len() == 1,
        "expected exactly one @{kind}{}",
        name.map(|n| format!("/{n}")).unwrap_or_default()
    );
    Ok(matches[0])
}

fn fields(s: &Section, values: &[&str], blocks: &[&str]) -> Result<()> {
    ensure!(
        s.kv.keys().all(|k| values.contains(&k.as_str()))
            && s.series.keys().all(|k| blocks.contains(&k.as_str()))
            && s.records.is_empty()
            && s.mapper_config.is_none(),
        "unsupported field in @{}",
        s.path.join("/")
    );
    Ok(())
}

fn text<'a>(s: &'a Section, key: &str) -> Result<&'a str> {
    let value =
        s.kv.get(key)
            .and_then(Value::as_str)
            .with_context(|| format!("@{} requires {key}", s.path.join("/")))?;
    ensure!(!value.is_empty(), "{key} cannot be empty");
    Ok(value)
}

fn number(s: &Section, key: &str, min: u32, max: u32) -> Result<u32> {
    let Some(Value::Number(n)) = s.kv.get(key) else {
        bail!("@{} requires numeric {key}", s.path.join("/"));
    };
    ensure!(
        n.is_finite() && n.fract() == 0.0 && *n >= f64::from(min) && *n <= f64::from(max),
        "{key} must be an integer in {min}..={max}"
    );
    Ok(*n as u32)
}

fn pair(s: &Section, key: &str) -> Result<[f64; 2]> {
    let value =
        s.kv.get(key)
            .with_context(|| format!("@{} requires {key} = [width, height]", s.path.join("/")))?;
    let list = match value {
        Value::List(list) => list.clone(),
        Value::String(raw) => {
            let parsed: serde_json::Value =
                serde_json::from_str(raw).context("invalid size array")?;
            parsed
                .as_array()
                .context("size must be an array")?
                .iter()
                .map(crate::rune_ast::json_to_ast_value)
                .collect()
        }
        _ => bail!("{key} must be an array"),
    };
    ensure!(list.len() == 2, "{key} requires two numbers");
    let mut result = [0.0; 2];
    for (out, value) in result.iter_mut().zip(&list) {
        let Value::Number(n) = value else {
            bail!("{key} requires numbers");
        };
        ensure!(
            n.is_finite() && *n > 0.0 && *n <= 8192.0,
            "{key} dimensions must be in (0, 8192]"
        );
        *out = *n;
    }
    Ok(result)
}

fn compile(
    doc: &RuneDocument,
    source: &Path,
    progress: Option<&super::vectormetal::BuildProgress>,
    emit_native_program: bool,
) -> Result<(graphics::config::Config, String, native_logic::CompiledLogic)> {
    if let Some(progress) = progress {
        progress.step("Validating application and scene declarations");
    }
    let mut declarations = BTreeSet::new();
    for declaration in &doc.declarations {
        if declaration
            .path
            .first()
            .is_some_and(|kind| kind != "Action")
        {
            if declaration.path.first().is_some_and(|kind| kind == "Logic")
                && declaration.path.len() == 2
            {
                continue;
            }
            ensure!(
                declarations.insert(declaration.path.clone()),
                "duplicate native Guppie section @{}",
                declaration.path.join("/")
            );
        }
    }
    let app = section(doc, "App", None)?;
    fields(app, &["type", "name", "renderer", "game", "runtime"], &[])?;
    ensure!(
        text(app, "type")?.eq_ignore_ascii_case("guppie"),
        "expected @App type = guppie"
    );
    if let Some(renderer) = app.kv.get("renderer") {
        ensure!(
            renderer
                .as_str()
                .is_some_and(|v| v.eq_ignore_ascii_case("vectormetal")),
            "native Guppie supports only renderer = vectormetal"
        );
    }
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    fields(game, &["scene", "title", "size", "tick_rate"], &[])?;
    let size = pair(game, "size")?;
    ensure!(
        size.iter().all(|n| n.fract() == 0.0),
        "game size must use integer pixels"
    );
    let tick_rate = number(game, "tick_rate", 1, 120)?;
    let scene = section(doc, "Scene", Some(text(game, "scene")?))?;
    let is_3d = scene.kv.contains_key("things");
    fields(
        scene,
        if is_3d {
            &[
                "logic", "controls", "camera", "things", "lights", "enhanced_lighting", "fov", "ui", "world", "map", "persistence", "tick", "alternate_render", "web_fallback",
            ]
        } else {
            &["logic", "controls", "camera", "render", "ui", "persistence", "tick"]
        },
        &[],
    )?;
    let logic_name = text(scene, "logic")?;
    let controls = section(doc, "Controls", Some(text(scene, "controls")?))?;
    fields(
        controls,
        &["extends", "touch", "gamepad", "mouse"],
        &["keys", "commands", "gamepad", "mouse"],
    )?;
    if let Some(progress) = progress {
        progress.step(format!("Compiling game logic @{logic_name}"));
    }
    let dynamic = app.kv.contains_key("runtime");
    let logic = if dynamic {
        let runtime = text(app, "runtime")?;
        ensure!(
            is_3d && (runtime == "dynamic" || (runtime == "interpreted" && !emit_native_program)),
            "3D variable records require runtime = dynamic for native builds or interpreted for preview"
        );
        let mut metadata = crate::apps::guppie::dynamic_scene::compile(doc, scene, logic_name)?;
        if emit_native_program {
            metadata.source = native_logic::dynamic::generate(doc, scene, logic_name, &metadata)?;
            metadata.checked = true;
        }
        metadata
    } else if emit_native_program {
        native_logic::compile_metadata(doc, logic_name)?
    } else {
        native_logic::compile_metadata_only(doc, logic_name)?
    };
    if let Some(progress) = progress {
        progress.step("Compiling audio and input controls");
    }
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc).map_err(anyhow::Error::msg)?;
    let audio_assets = serde_json::to_string(&serde_json::json!({
        "sounds": sounds,
        "music": music,
    }))?;
    let scene_code = native_scene::compile(doc, scene, &logic)?;
    let persistence = native_persistence::compile(doc, scene, &logic)?;
    let mut selected: BTreeSet<Vec<String>> = [app, game, scene, controls]
        .iter()
        .map(|s| s.path.clone())
        .collect();
    if persistence.is_some() {
        selected.insert(vec!["System".to_owned()]);
    }
    let mut profile = controls;
    while let Some(parent) = profile.kv.get("extends") {
        let name = parent.as_str().context("Controls extends needs a profile name")?;
        profile = section(doc, "Controls", Some(name))?;
        ensure!(
            selected.insert(profile.path.clone()),
            "Controls inheritance cycle at @Controls/{name}"
        );
    }
    if logic.uses_side_levels {
        selected.extend(
            doc.sections
                .iter()
                .filter(|section| section.path.first().is_some_and(|kind| kind == "SideMap"))
                .map(|section| section.path.clone()),
        );
    }
    let ui_code = if scene.kv.contains_key("ui") {
        if let Some(progress) = progress {
            progress.step("Compiling UI bindings");
        }
        let ui = section(doc, "UI", Some(text(scene, "ui")?))?;
        selected.insert(ui.path.clone());
        native_ui::compile(ui, &logic)?
    } else {
        ensure!(is_3d, "native 2D scene requires ui");
        "impl host::Display for State { fn display(&self) -> Vec<(String, String)> { Vec::new() } }\nimpl State { pub fn ui_effects() -> [String;3] { Default::default() } pub fn ui_styles() -> Vec<(&'static str, [f32; 2], f32, [f32; 4])> { Vec::new() } pub fn ui_panels() -> Vec<(&'static str, [f32; 4], [f32; 4])> { Vec::new() } }\n".to_owned()
    };
    let (mut config, binding_code) = if is_3d {
        if let Some(progress) = progress {
            progress.step("Compiling 3D assets, scene bindings, and GPU shaders");
        }
        let compiled = native_3d::compile(doc, scene, &logic, size)?;
        for asset in doc.sections.iter().filter(|s| {
            s.path
                .first()
                .is_some_and(|kind| matches!(kind.as_str(), "Model" | "Mesh" | "GameModel" | "Palette" | "Texture" | "Sprite" | "Map"))
        }) {
            selected.insert(asset.path.clone());
        }
        (
            graphics::compile_with_growable_buffers(&compiled.shader, &["objects", "terrain_data"])
                .context("compiling 3D model shader")?,
            compiled.bindings,
        )
    } else {
        if let Some(progress) = progress {
            progress.step("Compiling 2D scene bindings and GPU shaders");
        }
        let camera = section(doc, "Camera", Some(text(scene, "camera")?))?;
        fields(camera, &["size", "fit", "origin"], &[])?;
        let camera_size = pair(camera, "size")?;
        ensure!(
            text(camera, "fit")? == "contain" && text(camera, "origin")? == "top-left",
            "native Guppie supports only contain, top-left camera declarations"
        );
        ensure!(
            (camera_size[0] / camera_size[1] - size[0] / size[1]).abs() < 1e-6,
            "camera and game must have the same aspect ratio"
        );
        let render = section(doc, "Render", Some(text(scene, "render")?))?;
        fields(
            render,
            &["source", "web_fallback", "alternate_render"],
            &["bindings"],
        )?;
        if render.kv.contains_key("web_fallback") {
            text(render, "web_fallback")?;
        }
        selected.insert(camera.path.clone());
        selected.insert(render.path.clone());
        let declaring = render
            .source_file
            .as_deref()
            .map(Path::new)
            .unwrap_or(source);
        let shader_path = declaring
            .parent()
            .unwrap_or(Path::new("."))
            .join(text(render, "source")?);
        let shader = fs::read_to_string(&shader_path)
            .with_context(|| format!("reading {}", shader_path.display()))?;
        let config = graphics::compile(&shader)?;
        let buffers = config
            .buffers
            .iter()
            .map(|b| native_bindings::Buffer {
                name: b.name.clone(),
                count: b.count,
                stride: b.stride,
                fields: b.fields.clone(),
            })
            .collect::<Vec<_>>();
        let bindings = render
            .series
            .get("bindings")
            .context("@Render requires bindings")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .context("GPU binding must be text")
            })
            .collect::<Result<Vec<_>>>()?;
        let binding_code = native_bindings::compile(&logic, &buffers, &bindings)?;
        (config, binding_code)
    };
    config.window.title = text(game, "title")?.to_owned();
    config.window.width = size[0] as u32;
    config.window.height = size[1] as u32;
    for s in &doc.sections {
        // Shared game sources may include presentation for other hosts.
        if (dynamic && matches!(s.path.first().map(String::as_str), Some("Perspective" | "Camera" | "Scene")))
            || selected.contains(&s.path)
            || s.path == ["Logic", logic_name]
            || s.path.first().is_some_and(|v| v == "Action")
            || s.path.first().is_some_and(|kind| {
                matches!(
                    kind.as_str(),
                    "Sound" | "Music" | "Voice" | "SampledVoice" | "PCM" | "AudioEffects" | "Kit" | "Percussion"
                )
            })
        {
            continue;
        }
        bail!(
            "unsupported or unreferenced native Guppie section @{}",
            s.path.join("/")
        );
    }
    let program = if emit_native_program {
        let keys = scene_code
            .keys
            .iter()
            .map(|(k, v)| format!("({k:?}.into(), {v:?}.into()),"))
            .collect::<String>();
        let commands = scene_code
            .commands
            .iter()
            .map(|(k, v)| format!("({k:?}.into(), {v:?}.into()),"))
            .collect::<String>();
        let glyphs: Vec<_> = (0..128)
            .map(|n| BASIC_FONTS.get(char::from(n as u8)).unwrap_or([0; 8]))
            .collect();
        if let Some(progress) = progress {
            progress.step("Generating game program");
        }
        format!(
            r#"
#![allow(dead_code, unused_parens)]
mod lifecycle;
mod host;
mod persistence;
mod audio;
mod tone;
mod native_audio;
mod gpu_ui;
mod window;
#[path = "graphics.rs"] mod graphics;
const NATIVE_AUDIO_RUNTIME: &str = include_str!("rune-native-audio.js");
const GUPPIE_AUDIO_RUNTIME: &str = include_str!("rune-guppie-audio.js");
{logic}
{adapter}
{binding_code}
{ui_code}
fn main() -> anyhow::Result<()> {{
    for arg in std::env::args().skip(1) {{
        if arg == "--help" || arg == "-h" {{
            println!("Native Guppie game [--help] [--licenses]\nEsc: quit. Game controls are defined by the application.");
            return Ok(());
        }}
        if arg == "--licenses" {{
            println!("font8x8 bitmap font:\n{{}}", {font_license:?});
            return Ok(());
        }}
        anyhow::bail!("unknown argument {{arg}}");
    }}
    let config = serde_json::from_str(include_str!("app.json"))?;
    window::run(config, State::default(), {tick_rate},
        [{keys}].into_iter().collect(), [{commands}].into_iter().collect(),
        State::ui_styles(), State::ui_panels(), State::ui_effects(), {glyphs:?}, {audio_assets:?}, {persistence_config})
}}
"#,
            logic = logic.source,
            adapter = scene_code.source,
            persistence_config = persistence.as_ref().map_or_else(|| "None".to_owned(), |p| format!("Some(({:?}, {:?}))", p.folder, p.key)),
            audio_assets = audio_assets,
            font_license = include_str!("../../runtime/guppie/font8x8-LICENSE.txt")
        )
    } else {
        String::new()
    };
    Ok((config, program, logic))
}

pub(super) fn build(doc: &RuneDocument, source: &Path, args: &ArgMatches) -> Result<()> {
    ensure!(
        !args.contains_id("cc") || args.get_one::<PathBuf>("cc").is_none(),
        "--cc applies only to VectorMetal console builds"
    );
    let output = args
        .get_one::<PathBuf>("output")
        .context("output required")?;
    super::vectormetal::check_output(source, output, args.get_flag("force"))?;
    let progress = super::vectormetal::BuildProgress::guppie(source)?;
    let (config, program, _) = compile(doc, source, Some(&progress), true)?;
    graphics::build_guppie(&config, args, &program, &progress)
}
