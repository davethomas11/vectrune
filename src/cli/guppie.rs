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
    apps::guppie::{native_3d, native_bindings, native_logic, native_scene, native_ui},
    rune_ast::{RuneDocument, Section, Value},
};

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

#[cfg(feature = "guppie-preview")]
pub fn preview(doc: &RuneDocument, source: &Path) -> Result<()> {
    use crate::apps::guppie::{interpreter::Interpreter, preview};

    let app = section(doc, "App", None)?;
    let game = section(doc, "Game", Some(text(app, "game")?))?;
    let scene = section(doc, "Scene", Some(text(game, "scene")?))?;
    let (config, _) = compile(doc, source)?;
    let logic_name = text(scene, "logic")?;
    let (interpreter, logic) = Interpreter::new(doc, logic_name)?;
    let scene_code = native_scene::compile(doc, scene, &logic)?;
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
    preview::run(
        &serde_json::to_string(&config)?,
        preview::Game {
            interpreter,
            bindings,
            scene_3d,
            ui: display,
        },
        number(game, "tick_rate", 1, 120)?,
        scene_code.keys,
        scene_code.commands,
        &style_refs,
        &panel_refs,
        glyphs,
        &audio,
    )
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

fn compile(doc: &RuneDocument, source: &Path) -> Result<(graphics::config::Config, String)> {
    let mut declarations = BTreeSet::new();
    for declaration in &doc.declarations {
        if declaration
            .path
            .first()
            .is_some_and(|kind| kind != "Action")
        {
            ensure!(
                declarations.insert(declaration.path.clone()),
                "duplicate native Guppie section @{}",
                declaration.path.join("/")
            );
        }
    }
    let app = section(doc, "App", None)?;
    fields(app, &["type", "name", "renderer", "game"], &[])?;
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
            &["logic", "controls", "camera", "things", "fov", "ui"]
        } else {
            &["logic", "controls", "camera", "render", "ui"]
        },
        &[],
    )?;
    let logic_name = text(scene, "logic")?;
    let controls = section(doc, "Controls", Some(text(scene, "controls")?))?;
    fields(controls, &[], &["keys", "commands"])?;
    let logic = native_logic::compile_metadata(doc, logic_name)?;
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(doc).map_err(anyhow::Error::msg)?;
    let audio_assets = serde_json::to_string(&serde_json::json!({
        "sounds": sounds,
        "music": music,
    }))?;
    let scene_code = native_scene::compile(doc, scene, &logic)?;
    let mut selected: BTreeSet<Vec<String>> = [app, game, scene, controls]
        .iter()
        .map(|s| s.path.clone())
        .collect();
    let ui_code = if scene.kv.contains_key("ui") {
        let ui = section(doc, "UI", Some(text(scene, "ui")?))?;
        selected.insert(ui.path.clone());
        native_ui::compile(ui, &logic)?
    } else {
        ensure!(is_3d, "native 2D scene requires ui");
        "impl host::Display for State { fn display(&self) -> Vec<(String, String)> { Vec::new() } }\nimpl State { pub fn ui_styles() -> Vec<(&'static str, [f32; 2], f32, [f32; 4])> { Vec::new() } pub fn ui_panels() -> Vec<(&'static str, [f32; 4], [f32; 4])> { Vec::new() } }\n".to_owned()
    };
    let (mut config, binding_code) = if is_3d {
        let compiled = native_3d::compile(doc, scene, &logic, size)?;
        for asset in doc.sections.iter().filter(|s| {
            s.path
                .first()
                .is_some_and(|kind| matches!(kind.as_str(), "Model" | "Palette"))
        }) {
            selected.insert(asset.path.clone());
        }
        (
            graphics::compile_with_growable_buffers(&compiled.shader, &["objects"])
                .context("compiling 3D model shader")?,
            compiled.bindings,
        )
    } else {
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
        fields(render, &["source"], &["bindings"])?;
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
        if selected.contains(&s.path)
            || s.path == ["Logic", logic_name]
            || s.path.first().is_some_and(|v| v == "Action")
            || s.path.first().is_some_and(|kind| {
                matches!(
                    kind.as_str(),
                    "Sound" | "Music" | "Voice" | "AudioEffects" | "Kit" | "Percussion"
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
    let program = format!(
        r#"
#![allow(dead_code, unused_parens)]
mod lifecycle;
mod host;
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
        State::ui_styles(), State::ui_panels(), {glyphs:?}, {audio_assets:?})
}}
"#,
        logic = logic.source,
        adapter = scene_code.source,
        audio_assets = audio_assets,
        font_license = include_str!("../../runtime/guppie/font8x8-LICENSE.txt")
    );
    Ok((config, program))
}

pub(super) fn build(doc: &RuneDocument, source: &Path, args: &ArgMatches) -> Result<()> {
    ensure!(
        !args.contains_id("cc") || args.get_one::<PathBuf>("cc").is_none(),
        "--cc applies only to VectorMetal console builds"
    );
    let (config, program) = compile(doc, source)?;
    graphics::build_guppie(&config, args, &program)
}
