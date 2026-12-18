use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_3d, native_logic, native_scene},
    cli::vectormetal::graphics,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path};

const SCENE: &str = r##"
@Palette/colors
colors = {"r":"#ff0000","g":"#00ff00"}
@Model/red
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/green
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g"}
@Scene/demo
controls = demo
camera = player
things = ["objects"]
@Controls/demo
keys:
    KeyA -> left
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}
    objects = [{"x":2,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true},{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}]
action initialize():
    objects[0].angle = 0
action tick(input):
    objects[0].y += 2
    objects[0].angle += 20
    objects[0].pitch += 15
    objects[0].scale = 0.8
    objects[0].z = 0.2
"##;

fn compile(source: &str) -> anyhow::Result<(native_logic::CompiledLogic, native_3d::Scene3d)> {
    let doc = parse_rune(source)?;
    let logic = native_logic::compile_metadata(&doc, "demo")?;
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [128.0, 128.0])?;
    graphics::compile(&compiled.shader)?;
    Ok((logic, compiled))
}

#[test]
fn gallery_reuses_existing_models_and_compiles_perspective_shader() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/model_gallery/gallery.rune",
    ))
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "gallery").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "gallery"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [960.0, 540.0]).unwrap();
    let config = graphics::compile(&compiled.shader).unwrap();
    assert!(config.pipelines[0].depth);
    assert_eq!(config.buffers[1].count, 3);
    // Both stairs instances share one geometry range; the primitive exhibit
    // has its own range selected by the uploaded model ID.
    assert_eq!(compiled.shader.matches("origin = vec3f(").count(), 12);
    assert!(compiled.shader.contains("switch u32(obj.settings.w)"));
    assert_eq!(compiled.bindings.matches("else { 0.0 }, 0_f64]").count(), 2);
    assert_eq!(compiled.bindings.matches("else { 0.0 }, 1_f64]").count(), 1);
}

#[test]
fn interpreted_3d_snapshot_updates_and_rejects_invalid_state() {
    let doc = parse_rune(SCENE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, scene, &logic, [128.0, 128.0])
        .unwrap()
        .plan;
    let writes = plan.encode(game.state()).unwrap();
    let floats = |bytes: &[u8]| {
        bytes
            .chunks_exact(4)
            .map(|part| f32::from_ne_bytes(part.try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    assert_eq!(writes.len(), 3);
    assert_eq!(writes[0].0, "camera");
    assert_eq!(floats(&writes[0].2), [0., 0., 0.5, 0., 0., 0., 0., 0.]);
    assert_eq!(floats(&writes[1].2), [2., 0., 0., 0., 0., 1., 1., 0.]);
    assert_eq!(writes[2].1, 32);
    assert_eq!(floats(&writes[2].2)[7], 1.);
    game.tick(&Default::default()).unwrap();
    let moved = plan.encode(game.state()).unwrap();
    assert_eq!(floats(&moved[1].2), [2., 2., 0.2, 20., 15., 0.8, 1., 0.]);
    for (path, value) in [
        ("/player/height", serde_json::json!(0)),
        ("/player/pitch", serde_json::json!(86)),
        ("/objects/0/scale", serde_json::json!(0)),
        ("/objects/0/model", serde_json::json!("green")),
        ("/objects/0/x", serde_json::json!(1_000_001)),
    ] {
        let mut state = game.state().clone();
        *state.pointer_mut(path).unwrap() = value;
        assert!(plan.encode(&state).is_err(), "{path}");
    }
}

#[test]
fn interpreted_and_compiled_3d_uploads_match() {
    let doc = parse_rune(SCENE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    for step in 0..2 {{
        if step == 1 {{ game.a_tick(&Default::default()); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("parity.rs");
    let executable = dir.path().join("parity");
    fs::write(&file, source).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(output.status.success());
    for (step, line) in String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .enumerate()
    {
        if step == 1 {
            game.tick(&Default::default()).unwrap();
        }
        let expected: Vec<u8> = serde_json::from_str(line).unwrap();
        let actual: Vec<u8> = scene
            .plan
            .encode(game.state())
            .unwrap()
            .into_iter()
            .flat_map(|(_, _, bytes)| bytes)
            .collect();
        assert_eq!(actual, expected, "snapshot {step}");
    }
}

#[test]
fn imported_gallery_runs_interpreted_updates() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/model_gallery/gallery.rune",
    ))
    .unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "gallery").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "gallery"])
        .unwrap();
    let plan = native_3d::compile(&doc, scene, &logic, [960., 540.])
        .unwrap()
        .plan;
    game.invoke("initialize", &[]).unwrap();
    let before = plan.encode(game.state()).unwrap();
    game.tick(&std::collections::BTreeMap::from([("left".into(), true)]))
        .unwrap();
    let after = plan.encode(game.state()).unwrap();
    assert_ne!(before[0].2, after[0].2);
    assert_ne!(before[1].2, after[1].2);
}

#[test]
fn rejects_unsupported_3d_values_and_missing_state() {
    for (from, to) in [
        ("things = [\"objects\"]", "things = [\"missing\"]"),
        (
            "things = [\"objects\"]",
            "things = [\"objects\", \"objects\"]",
        ),
        ("camera = player", "camera = missing"),
        ("\"height\":0.5", "\"height\":\"high\""),
        ("\"height\":0.5", "\"height\":0.5,\"z\":1"),
        ("\"model\":\"red\"", "\"model\":\"missing\""),
        ("\"model\":\"red\"", "\"model\":\"red\",\"dissolve\":0.5"),
        (
            "{\"from\":[-2,-2,0],\"size\":[4,4,4],\"color\":\"r\"}",
            "{\"from\":[-2,-2,0],\"size\":[4,4,4],\"color\":\"r\",\"order\":1001}",
        ),
        (
            "palette = colors\nunit",
            "palette = colors\nglass = [1,1]\nunit",
        ),
        (
            "@Scene/demo",
            "@Animation/demo\nframes = [\"red\"]\n@Scene/demo\nfov = 180",
        ),
    ] {
        assert!(compile(&SCENE.replace(from, to)).is_err(), "{from} -> {to}");
    }
    let error = match compile(&SCENE.replace("unit = 0.25", "unit = 1e-300")) {
        Ok(_) => panic!("subnormal geometry must be rejected"),
        Err(error) => error,
    };
    assert!(
        error
            .to_string()
            .contains("too small for 32-bit GPU coordinates"),
        "{error:#}"
    );
}

#[test]
fn cli_rejects_unsupported_3d_declarations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.rune");
    let app = "@App\ntype = guppie\ngame = demo\n@Game/demo\nscene = demo\ntitle = Demo\nsize = [128,128]\ntick_rate = 60\n";
    let source = SCENE.replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n");
    for (from, to, expected) in [
        (
            "@Scene/demo\n",
            "@Animation/demo\nframes = [\"red\"]\n@Scene/demo\n",
            "unsupported or unreferenced",
        ),
        (
            "camera = player",
            "camera = player\nrender = custom",
            "unsupported field",
        ),
        (
            "\"model\":\"red\"",
            "\"model\":\"missing\"",
            "unknown model",
        ),
        (
            "\"model\":\"red\"",
            "\"model\":\"red\",\"dissolve\":0.5",
            "unsupported instance property",
        ),
        (
            "palette = colors\nunit",
            "palette = colors\nglass = [1,1]\nunit",
            "unsupported property",
        ),
    ] {
        fs::write(&path, format!("{app}{}", source.replace(from, to))).unwrap();
        let output = assert_cmd::Command::cargo_bin("vectrune")
            .unwrap()
            .arg("build")
            .arg(&path)
            .assert()
            .failure();
        let error = String::from_utf8_lossy(&output.get_output().stderr);
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn native_3d_renders_depth_camera_and_language_updates() {
    capture_scenario(SCENE, "");
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn dynamic_collections_render_mutations_and_clear_stale_slots() {
    let source = SCENE
        .replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
        .replace(
            "objects = [{\"x\":2,\"y\":0,\"z\":0,\"model\":\"red\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true},{\"x\":4,\"y\":0,\"z\":0,\"model\":\"green\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true}]",
            "objects = []",
        )
        .replace(
            "    objects[0].angle = 0\naction tick(input):\n    objects[0].y += 2\n    objects[0].angle += 20\n    objects[0].pitch += 15\n    objects[0].scale = 0.8\n    objects[0].z = 0.2",
            "    objects = []\naction tick(input):\n    stop when objects.length == 0\n    objects[0].y += 2\naction add():\n    objects.push({\"x\":2,\"y\":0,\"model\":\"red\"})\n    objects.push({\"x\":4,\"y\":0,\"model\":\"green\"})\naction change_model():\n    objects[0].model = \"green\"\naction remove():\n    delete objects[0]\naction clear():\n    objects = []",
        );
    capture_with_checks(
        &source,
        "",
        Some(
            r#"
        let center = (64 * 128 + 64) * 4;
        game.a_initialize();
        let empty = render(&game)?;
        assert!(empty[center] < 5 && empty[center + 1] < 5);
        game.a_add();
        let both = render(&game)?;
        assert!(both[center] > 150 && both[center + 1] < 5, "near red must occlude green");
        game.a_change_model();
        let changed = render(&game)?;
        assert!(changed[center + 1] > 150 && changed[center] < 5, "model changes must select the new catalog geometry");
        game.a_tick(&Default::default());
        let moved = render(&game)?;
        assert!(moved[center + 1] > 150 && moved[center] < 5, "moving red must reveal green");
        game.a_remove();
        let removed = render(&game)?;
        assert!(removed[center + 1] > 150 && removed[center] < 5);
        game.a_clear();
        let cleared = render(&game)?;
        assert_eq!(empty, cleared, "cleared slots must not retain old geometry");
        for _ in 0..40 {{ game.a_add(); }}
        assert_eq!(game.f_objects.len(), 80);
        assert_eq!(game.draw_counts(), [("Models", 2880, 1)]);
        let many = render(&game)?;
        assert!(many[center] > 150 && many[center + 1] < 5, "grown buffer must render instances");
        game.a_clear();
        assert_eq!(render(&game)?, empty, "shrinking the draw must hide all stale data");
"#,
        ),
    );
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn native_shapes_and_order_match_pixel3d() {
    use rune_runtime::apps::pixel3d::{
        self,
        raster::{Camera3D, Thing3D},
    };

    let models = r##"
@Model/sphere
palette = colors
unit = 0.25
shapes:
    {"type":"sphere","center":[0,0,2],"radius":2,"color":"r"}
@Model/cylinder
palette = colors
unit = 0.25
shapes:
    {"type":"cylinder","center":[0,0,2],"radius":2,"height":4,"color":"r"}
@Model/ramp
palette = colors
unit = 0.25
shapes:
    {"type":"ramp","from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/ordered
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g","order":5}
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r","order":-5}
@Model/tolerance
palette = colors
unit = 0.25
shapes:
    {"type":"ramp","from":[-2,-2,0],"size":[4,4,4],"color":"r"}
    {"type":"ramp","from":[-1.999996,-2,0],"size":[4,4,4],"color":"g"}
"##;
    let original =
        r#"{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}]"#;
    let expanded = format!(
        r#"{{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}},{}]"#,
        ["sphere", "cylinder", "ramp", "ordered", "tolerance"]
            .iter()
            .map(|name| format!(r#"{{"x":2,"y":0,"z":0,"model":"{name}","angle":0,"pitch":0,"scale":1,"visible":false}}"#))
            .collect::<Vec<_>>().join(",")
    );
    let source = format!("{}\n{models}", SCENE.replace(original, &expanded));
    let doc = parse_rune(&source).unwrap();
    let assets = pixel3d::compile_assets(&doc).unwrap();
    let mut extra = String::from("game.f_objects.0.f_y = 0.0; game.f_objects.0.f_visible = false; game.f_objects.1.f_visible = false;\n");
    for (index, name) in ["sphere", "cylinder", "ramp", "ordered", "tolerance"]
        .iter()
        .enumerate()
    {
        let model = serde_json::from_value(assets["models"][*name].clone()).unwrap();
        let mut thing = Thing3D {
            x: 2.0,
            y: 0.0,
            sprite: String::new(),
            model: Some(name.to_string()),
            dissolve: None,
            z: Some(0.0),
            angle: Some(0.0),
            scale: Some(1.0),
            visible: Some(true),
        };
        let field = index + 2;
        let mut scenarios = vec![(0.0_f64, 0.0, 0.0, 0.0, 2.0), (12.0, 8.0, 30.0, 20.0, 2.0)];
        if *name == "sphere" || *name == "cylinder" {
            scenarios.push((0.0, 0.0, 0.0, 0.0, 0.0));
        }
        for (camera_angle, camera_pitch, object_angle, object_pitch, object_x) in scenarios {
            let camera = Camera3D {
                x: 0.0,
                y: 0.0,
                angle: camera_angle,
            };
            thing.angle = Some(object_angle);
            thing.x = object_x;
            let mut pixels = vec![0u32; 128 * 128];
            let mut depth = vec![f64::INFINITY; 128 * 128];
            pixel3d::model::render_model_oriented(
                &model,
                &thing,
                &camera,
                0.5,
                camera_pitch,
                object_pitch,
                [
                    camera_angle.to_radians().cos(),
                    camera_angle.to_radians().sin(),
                ],
                (33.0_f64.to_radians()).tan(),
                128,
                128,
                &mut pixels,
                &mut depth,
            );
            let mut checks = Vec::new();
            for y in (16..112).step_by(4) {
                for x in (16..112).step_by(4) {
                    let expected = pixels[y * 128 + x];
                    if (-1..=1).all(|dy| {
                        (-1..=1).all(|dx| {
                            (pixels[(y as isize + dy) as usize * 128 + (x as isize + dx) as usize]
                                != 0)
                                == (expected != 0)
                        })
                    }) {
                        checks.push((
                            y * 128 + x,
                            expected & 255,
                            (expected >> 8) & 255,
                            (expected >> 16) & 255,
                        ));
                    }
                }
            }
            assert!(checks.len() > 200);
            assert!(
                checks.iter().filter(|(_, r, g, b)| r + g + b > 0).count() > 30,
                "{name}"
            );
            extra.push_str(&format!(r#"
        game.f_player.f_angle = {camera_angle:?};
        game.f_player.f_pitch = {camera_pitch:?};
        game.f_objects.{field}.f_angle = {object_angle:?};
        game.f_objects.{field}.f_pitch = {object_pitch:?};
        game.f_objects.{field}.f_x = {object_x:?};
        game.f_objects.{field}.f_visible = true;
        let image = render(&game)?;
        for (index, red, green, blue) in {checks:?} {{
            let pixel = &image[index * 4..index * 4 + 3];
            assert!((pixel[0] as i32 - red as i32).abs() <= 3 && (pixel[1] as i32 - green as i32).abs() <= 3 && (pixel[2] as i32 - blue as i32).abs() <= 3,
                "{name} mismatch at {{index}}: {{pixel:?}} expected {{red}} {{green}} {{blue}}");
        }}
        game.f_objects.{field}.f_visible = false;
"#));
        }
    }
    extra.push_str(r#"
        game.f_player.f_angle = 0.0;
        game.f_player.f_pitch = 0.0;
        game.f_objects.5.f_angle = 0.0;
        game.f_objects.5.f_pitch = 0.0;
        game.f_objects.5.f_visible = true;
        game.f_objects.0.f_visible = true;
        let tied = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(tied[center] > 150 && tied[center + 1] < 5, "earlier instance wins equal depth");
        game.f_objects.0.f_x = 3.0;
        let nearer = render(&game)?;
        assert!(nearer[center + 1] > 150 && nearer[center] < 5, "ordered instance must occlude a farther instance");
"#);
    capture_scenario(&source, &extra);
}

fn capture_scenario(source: &str, extra: &str) {
    capture_with_checks(source, extra, None);
}

fn capture_with_checks(source: &str, extra: &str, checks: Option<&str>) {
    let (logic, scene) = compile(source).unwrap();
    let doc = parse_rune(source).unwrap();
    let scene_section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let adapter = native_scene::compile(&doc, scene_section, &logic).unwrap();
    let config = serde_json::to_string(
        &graphics::compile_with_growable_buffers(&scene.shader, &["objects"]).unwrap(),
    )
    .unwrap();
    let workspace = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Cargo.toml",
            include_str!("../runtime/vectormetal-graphics/Cargo.toml"),
        ),
        (
            "Cargo.lock",
            include_str!("../runtime/vectormetal-graphics/Cargo.lock"),
        ),
        (
            "config.rs",
            include_str!("../runtime/vectormetal-graphics/config.rs"),
        ),
        (
            "upload.rs",
            include_str!("../runtime/vectormetal-graphics/upload.rs"),
        ),
        ("lifecycle.rs", include_str!("../runtime/guppie/native.rs")),
        ("host.rs", include_str!("../runtime/guppie/host.rs")),
        (
            "graphics.rs",
            include_str!("../runtime/vectormetal-graphics/main.rs"),
        ),
        ("app.json", "{}"),
    ] {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let program = format!(
        r#"
#[cfg(test)] #[path = "lifecycle.rs"] mod lifecycle;
#[cfg(test)] #[path = "host.rs"] mod host;
#[cfg(test)] #[path = "graphics.rs"] mod graphics;
#[cfg(test)]
mod test_3d {{
    use super::*;
    use host::Snapshot;
    {logic}
    {adapter}
    {bindings}
    #[test]
    fn capture_models() -> anyhow::Result<()> {{
        let config: graphics::config::Config = serde_json::from_str({config:?})?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (mut gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
        let mut game = State::default();
        let capture = |gpu: &graphics::Gpu, draws: &[(&str, u32, u32)]| -> anyhow::Result<Vec<u8>> {{
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                label: None, size: wgpu::Extent3d {{ width: 128, height: 128, depth_or_array_layers: 1 }},
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
            }});
            gpu.render_with_draw_counts(&texture.create_view(&Default::default()), graphics::Frame {{
                resolution: [128.0, 128.0], time: 0.0, delta: 0.0, pointer: [0.0; 2],
                pressed: 0, index: 0, scroll: 0.0, scroll_velocity: 0.0,
            }}, draws)?;
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                label: None, size: 128 * 128 * 4, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            }});
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {{
                buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {{ offset: 0, bytes_per_row: Some(512), rows_per_image: Some(128) }},
            }}, wgpu::Extent3d {{ width: 128, height: 128, depth_or_array_layers: 1 }});
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ tx.send(result).unwrap(); }});
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            Ok(buffer.slice(..).get_mapped_range().to_vec())
        }};
        let render = |game: &State, gpu: &mut graphics::Gpu| -> anyhow::Result<Vec<u8>> {{
            game.validate().map_err(anyhow::Error::msg)?;
            for (name, count) in game.storage_requirements() {{ gpu.grow_storage(name, count)?; }}
            game.upload(|name, offset, data| gpu.upload_storage(name, offset, data))?;
            capture(gpu, &game.draw_counts())
        }};
        let mut host = host::Host::start(State::default(), 60,
            [("KeyA".to_owned(), "left".to_owned())].into_iter().collect(), std::collections::BTreeMap::new()).unwrap();
        host.frame(std::time::Duration::ZERO, |name, offset, data| gpu.upload_storage(name, offset, data)).unwrap();
        let first = capture(&gpu, &host.render_requirements().1)?;
        host.frame(std::time::Duration::from_millis(17), |name, offset, data| gpu.upload_storage(name, offset, data)).unwrap();
        let second = capture(&gpu, &host.render_requirements().1)?;
        assert_ne!(first, second, "compiled scene lifecycle must update rendered model state");
        game.a_initialize();
        let before = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(before[center] > 150 && before[center + 1] < 5, "near red model must occlude far green: {{:?}}", &before[center..center+4]);
        game.validate().map_err(anyhow::Error::msg)?;
        game.upload(|name, offset, data| {{
            if name == "objects" && offset == 0 {{
                let mut selected = data.to_vec();
                selected[28..32].copy_from_slice(&1.0_f32.to_ne_bytes());
                gpu.upload_storage(name, offset, &selected)
            }} else {{
                gpu.upload_storage(name, offset, data)
            }}
        }})?;
        let changed_model_id = capture(&gpu, &game.draw_counts())?;
        assert!(changed_model_id[center + 1] > 150 && changed_model_id[center] < 5,
            "GPU model selection must use the uploaded catalog ID");
        game.f_objects.0.f_visible = false;
        let hidden = render(&game)?;
        assert!(hidden[center + 1] > 150 && hidden[center] < 5, "hidden instance must reveal far model");
        let red_pixels = before.chunks_exact(4).filter(|pixel| pixel[0] > 150 && pixel[1] < 5).count();
        let green_pixels = hidden.chunks_exact(4).filter(|pixel| pixel[1] > 150 && pixel[0] < 5).count();
        assert!(red_pixels > green_pixels * 3, "near model should appear larger: {{red_pixels}} vs {{green_pixels}}");
        game.f_objects.0.f_visible = true;
        game.a_tick(&std::collections::BTreeMap::new());
        let moved = render(&game)?;
        assert!(moved[center + 1] > 150 && moved[center] < 5, "moving near instance must reveal far model: {{:?}}", &moved[center..center+4]);
        game.f_player.f_angle = 45.0;
        let diagonal = render(&game)?;
        assert!(diagonal[center] > 150 && diagonal[center + 1] < 5, "positive yaw must turn toward +y");
        game.f_objects.0.f_angle = 0.0;
        game.f_objects.0.f_pitch = 0.0;
        game.f_objects.0.f_scale = 1.0;
        game.f_objects.0.f_z = 0.0;
        let untransformed = render(&game)?;
        assert_ne!(diagonal, untransformed, "instance angle, pitch, scale and height must affect geometry");
        game.f_player.f_angle = 90.0;
        let turned = render(&game)?;
        assert!(turned[center] < 5 && turned[center + 1] < 5, "yaw must look along +y");
        game.f_player.f_angle = 0.0;
        game.f_player.f_pitch = 20.0;
        let pitched = render(&game)?;
        assert!(pitched[center + 1] < 5, "positive pitch must look above the far model");
        let bottom = (108 * 128 + 64) * 4;
        assert!(pitched[bottom + 1] > 150, "positive pitch moves level objects down");
        game.f_player.f_pitch = 0.0;
        game.f_player.f_height = 2.0;
        let raised = render(&game)?;
        assert!(raised[center + 1] < 5, "height is an absolute eye position");
        game.f_player.f_height = 0.5;
        game.f_player.f_y = 2.0;
        let translated_camera = render(&game)?;
        assert!(translated_camera[center + 1] < 5, "camera position must translate the view");
        game.f_player.f_y = 0.0;
        game.f_player.f_pitch = 86.0;
        assert!(game.validate().is_err());
        game.f_player.f_pitch = 0.0;
        game.f_objects.0.f_scale = -1.0;
        assert!(game.validate().is_err());
        game.f_objects.0.f_scale = 1e-300;
        assert!(game.validate().is_err());
        game.f_objects.0.f_scale = 1.0;
        game.f_objects.0.f_x = f64::NAN;
        assert!(game.validate().is_err());
        game.f_objects.0.f_x = 2.0;
        game.f_objects.0.f_model = "green".into();
        assert!(game.validate().is_err());
        game.f_objects.0.f_model = "red".into();
        {extra}
        Ok(())
    }}
}}
"#,
        logic = logic.source,
        adapter = adapter.source,
        bindings = scene.bindings
    );
    let program = if let Some(checks) = checks {
        let start = program
            .find("        let mut host = host::Host::start")
            .unwrap();
        let end = program.rfind("        Ok(())\n    }\n}").unwrap();
        format!("{}{checks}{}", &program[..start], &program[end..])
    } else {
        program
    };
    let program = program.replace("render(&game)?", "render(&game, &mut gpu)?");
    fs::write(
        workspace.path().join("main.rs"),
        format!(
            "{}\n{program}",
            include_str!("../runtime/vectormetal-graphics/main.rs")
        ),
    )
    .unwrap();
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/vectormetal-graphics");
    fs::create_dir_all(&cache).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))
        .unwrap();
    lock.lock().unwrap();
    let output = std::process::Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("capture_models")
        .env("CARGO_TARGET_DIR", cache)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
