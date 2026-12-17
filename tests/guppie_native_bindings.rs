use rune_runtime::{
    apps::guppie::{native_bindings, native_logic, native_scene, native_ui},
    cli::vectormetal::graphics,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path};

fn pong() -> (
    native_logic::CompiledLogic,
    Vec<native_bindings::Buffer>,
    Vec<String>,
) {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let logic = native_logic::compile_metadata(&doc, "match").unwrap();
    let shader = fs::read_to_string("examples/games/guppie/pong/pong-metal.rune").unwrap();
    let graphics = graphics::compile(&shader).unwrap();
    let buffers = graphics
        .buffers
        .into_iter()
        .map(|buffer| native_bindings::Buffer {
            name: buffer.name,
            count: buffer.count,
            stride: buffer.stride,
            fields: buffer.fields,
        })
        .collect();
    let render = doc
        .sections
        .iter()
        .find(|section| section.path == ["Render", "neon_court"])
        .unwrap();
    let bindings = render.series["bindings"]
        .iter()
        .map(|value| value.as_str().unwrap().to_owned())
        .collect();
    (logic, buffers, bindings)
}

#[test]
fn pong_binding_is_generated_from_shader_layout_and_numeric_state() {
    let (logic, buffers, bindings) = pong();
    let source = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    assert!(source.contains("upload(\"court\", 0,"));
    for field in ["left_y", "right_y", "ball_x", "ball_y"] {
        assert!(source.contains(&format!("self.f_{field} as f32")));
    }
}

#[test]
fn bindings_reject_unknown_invalid_and_out_of_bounds_targets() {
    let (logic, buffers, _) = pong();
    for binding in [
        "bad[0].positions = [left_y, right_y, ball_x, ball_y]",
        "court[1].positions = [left_y, right_y, ball_x, ball_y]",
        "court[0].missing = [left_y, right_y, ball_x, ball_y]",
        "court[0].positions = [left_y, right_y]",
        "court[0].positions = [status, right_y, ball_x, ball_y]",
        "court[0].positions = [missing, right_y, ball_x, ball_y]",
        "court[-1].positions = [left_y, right_y, ball_x, ball_y]",
    ] {
        assert!(
            native_bindings::compile(&logic, &buffers, &[binding.into()]).is_err(),
            "{binding}"
        );
    }
    let binding = "court[0].positions = [left_y, right_y, ball_x, ball_y]".to_string();
    assert!(native_bindings::compile(&logic, &buffers, &[binding.clone(), binding]).is_err());
    assert!(native_bindings::compile(&logic, &buffers, &[]).is_err());
}

#[test]
fn field_offsets_respect_gpu_alignment_and_element_stride() {
    let doc = parse_rune("@Logic/game\nstate:\n    x = 1\n    y = 2\n").unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffer = native_bindings::Buffer {
        name: "items".into(),
        count: 2,
        stride: 32,
        fields: vec![
            ("a".into(), "f32".into()),
            ("b".into(), "vec2f".into()),
            ("c".into(), "vec3f".into()),
        ],
    };
    let source =
        native_bindings::compile(&logic, &[buffer], &["items[1].b = [x, y]".into()]).unwrap();
    assert!(source.contains("upload(\"items\", 40,"));
}

#[test]
fn pong_bindings_produce_runtime_plan_in_declaration_order() {
    let (logic, buffers, bindings) = pong();
    let plan = native_bindings::plan(&logic, &buffers, &bindings).unwrap();
    assert_eq!(plan.len(), 4);
    assert_eq!(plan[0].buffer, "court");
    assert_eq!(plan[0].offset, 0);
    assert_eq!(plan[0].state, ["left_y", "right_y", "ball_x", "ball_y"]);
    assert_eq!(plan[1].offset, 16);
    assert_eq!(plan[2].offset, 32);
    assert_eq!(plan[3].offset, 48);
    assert_eq!(plan[3].state, ["impact_flash"]);
    let bytes = plan[0]
        .encode(&serde_json::json!({
            "left_y": 100, "right_y": 200, "ball_x": 300, "ball_y": 400
        }))
        .unwrap();
    assert_eq!(
        bytes
            .chunks_exact(4)
            .map(|part| f32::from_ne_bytes(part.try_into().unwrap()))
            .collect::<Vec<_>>(),
        [100.0, 200.0, 300.0, 400.0]
    );
    assert!(plan[0].encode(&serde_json::json!({"left_y": 1})).is_err());
    assert!(plan[0]
        .encode(&serde_json::json!({"left_y": "bad"}))
        .is_err());
}

#[test]
fn structured_state_can_bind_to_gpu_and_ui() {
    let doc = parse_rune(
        r#"
@Logic/game
state:
    things = [{"x":2,"name":"crate"}]
@UI/hud
layout = top
bindings:
    title = things[0].name
styles:
    title = [0, 0, 1, 1, 1, 1, 1]
"#,
    )
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "game").unwrap();
    let buffer = native_bindings::Buffer {
        name: "items".into(),
        count: 1,
        stride: 4,
        fields: vec![("x".into(), "f32".into())],
    };
    let rows = ["items[0].x = [things[0].x]".into()];
    let plan = native_bindings::plan(&logic, std::slice::from_ref(&buffer), &rows).unwrap();
    assert_eq!(
        plan[0]
            .encode(&serde_json::json!({"things":[{"x":3.5}]}))
            .unwrap(),
        3.5_f32.to_ne_bytes()
    );
    assert!(plan[0].encode(&serde_json::json!({"things":[]})).is_err());
    let binding = native_bindings::compile(&logic, &[buffer], &rows).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{}
{binding}
{ui}
fn main() {{
    use host::{{Display, Snapshot}};
    let mut game = State::default();
    game.f_things.0.f_x = 3.5;
    game.upload(|name, offset, bytes| {{
        assert_eq!((name, offset), ("items", 0));
        assert_eq!(f32::from_ne_bytes(bytes.try_into().unwrap()), 3.5);
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(game.display(), [("title".to_owned(), "crate".to_owned())]);
}}
"#,
        logic.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("bindings.rs");
    let binary = dir.path().join("bindings");
    fs::write(&source, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(std::process::Command::new(binary)
        .status()
        .unwrap()
        .success());
}

#[test]
fn pong_controls_and_bindings_run_through_compiled_native_scene() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (logic, buffers, bindings) = pong();
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "match"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    let bindings = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "scoreboard"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let key_entries = scene
        .keys
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let command_entries = scene
        .commands
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let program = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{logic}
{adapter}
{bindings}
{ui}
fn main() {{
    let mut engine = host::Host::start(State::default(), 60, [{key_entries}].into_iter().collect(), [{command_entries}].into_iter().collect()).unwrap();
    let ui = engine.display();
    assert_eq!(ui[0], ("left_score".to_owned(), "0".to_owned()));
    assert_eq!(ui[1], ("right_score".to_owned(), "0".to_owned()));
    assert!(ui[2].1.contains("Press Enter"));
    let styles = State::ui_styles();
    assert_eq!(styles.len(), 6);
    assert_eq!(styles[0], ("left_score", [405.0, 28.0], 4.0, [0.05, 0.8, 1.0, 1.0]));
    engine.key_down::<String>("Enter", false).unwrap();
    assert!(engine.display()[2].1.contains("First to 7"));
    engine.key_down::<String>("KeyS", false).unwrap();
    engine.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())).unwrap();
    engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| {{
        assert_eq!(name, "court");
        let values = bytes.chunks_exact(4).map(|part| f32::from_ne_bytes(part.try_into().unwrap())).collect::<Vec<_>>();
        match offset {{
            0 => assert_eq!(values, [289.25, 281.25, 500.0, 281.25]),
            16 => assert_eq!(values, [500.0, 281.25, 500.0, 281.25]),
            32 => assert_eq!(values, [500.0, 281.25, 500.0, 281.25]),
            48 => assert_eq!(values, [0.0]),
            _ => panic!("unexpected binding offset {{offset}}"),
        }}
        Ok::<(), String>(())
    }}).unwrap();
}}
"#,
        logic = logic.source,
        adapter = scene.source
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("scene.rs");
    let binary = dir.path().join("scene");
    fs::write(&source, program).unwrap();
    let result = std::process::Command::new("rustc")
        .args(["--edition=2021", "-O"])
        .arg(source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = std::process::Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn native_ui_rejects_unknown_invalid_or_unsupported_bindings() {
    let (logic, _, _) = pong();
    for source in [
        "@UI/test\nlayout = top\nbindings:\n    score = missing\n",
        "@UI/test\nlayout = bottom\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\n    score = right_score\n",
        "@UI/test\nlayout = top\nbindings:\n    bad-name = left_score\n",
        "@UI/test\nlayout = top\nunexpected = yes\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    score = [0, 0, 0, 1, 1, 1, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    bad = [0, 0, 1, 1, 1, 1, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\nstyles:\n    score = [0, 0, 1, 1, 1, 2, 1]\n",
        "@UI/test\nlayout = top\nbindings:\n    score = left_score\n",
        "@UI/test\nlayout = top\nbindings:\n    a = left_score\n    b = right_score\nstyles:\n    a = [0, 0, 1, 1, 1, 1, 1]\n",
    ] {
        let doc = parse_rune(source).unwrap();
        assert!(
            native_ui::compile(&doc.sections[0], &logic).is_err(),
            "{source}"
        );
    }
}

#[test]
fn native_scene_rejects_unsupported_controls_and_wrong_actions() {
    let (logic, _, _) = pong();
    for (controls, expected) in [
        (
            "keys:\n    KeyF -> up\ncommands:\n    KeyF -> start\n",
            "both an input and a command",
        ),
        ("commands:\n    Enter -> tick\n", "no parameters"),
        ("commands:\n    Enter -> missing\n", "no parameters"),
        ("keys:\n    F1 -> up\n", "unsupported native physical key"),
        ("gamepad:\n    Button0 -> up\n", "keyboard controls only"),
    ] {
        let doc = parse_rune(&format!(
            "@Scene/demo\ncontrols = demo\n@Controls/demo\n{controls}"
        ))
        .unwrap();
        let scene = doc
            .sections
            .iter()
            .find(|section| section.path == ["Scene", "demo"])
            .unwrap();
        let error = native_scene::compile(&doc, scene, &logic).err().unwrap();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn compiled_pong_scene_uploads_to_native_gpu() {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    let (logic, buffers, bindings) = pong();
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "match"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    let bindings = native_bindings::compile(&logic, &buffers, &bindings).unwrap();
    let ui_section = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "scoreboard"])
        .unwrap();
    let ui = native_ui::compile(ui_section, &logic).unwrap();
    let glyphs: Vec<_> = (0..128)
        .map(|code| BASIC_FONTS.get(char::from(code as u8)).unwrap_or([0; 8]))
        .collect();
    let shader = fs::read_to_string("examples/games/guppie/pong/pong-metal.rune").unwrap();
    let graphics_config = serde_json::to_string(&graphics::compile(&shader).unwrap()).unwrap();
    let keys = scene
        .keys
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
    let commands = scene
        .commands
        .iter()
        .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
        .collect::<String>();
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
        ("gpu_ui.rs", include_str!("../runtime/guppie/gpu_ui.rs")),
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
    #[cfg(test)]
    #[path = "lifecycle.rs"] mod lifecycle;
    #[cfg(test)]
    #[path = "host.rs"] mod host;
    #[cfg(test)]
    #[path = "gpu_ui.rs"] mod gpu_ui;
    #[cfg(test)]
    #[path = "graphics.rs"] mod graphics;
    #[cfg(test)]
    mod pong_gpu_integration {{
        use super::*;
        {logic}
        {adapter}
        {bindings}
        {ui}
        #[test]
        fn compiled_scene_uploads() -> Result<()> {{
            let mut engine = host::Host::start(State::default(), 60, [{keys}].into_iter().collect(), [{commands}].into_iter().collect()).unwrap();
            engine.key_down::<anyhow::Error>("Enter", false).unwrap();
            engine.key_down::<anyhow::Error>("KeyS", false).unwrap();
            let config: Config = serde_json::from_str({graphics_config:?})?;
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let (gpu, format) = pollster::block_on(Gpu::new(&instance, None, config))?;
            let overlay = pollster::block_on(gpu_ui::Renderer::new(&gpu.device, format))?;
            let glyphs: [[u8; 8]; 128] = {glyphs:?};
            let display = engine.display();
            let styles = State::ui_styles();
            let letterboxed = gpu_ui::layout(&display, &styles, [1280, 720], [640, 480])?;
            assert_eq!(letterboxed[0].position, [202.5, 74.0]);
            assert!(gpu_ui::layout(&display, &styles, [0, 720], [640, 480]).is_err());
            assert!(gpu_ui::layout(&display, &styles[..1], [1280, 720], [640, 480]).is_err());
            let enlarged = gpu_ui::layout(&display, &styles, [1, 1], [100, 100])?;
            let invalid_target = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                label: None, size: wgpu::Extent3d {{ width: 1, height: 1, depth_or_array_layers: 1 }},
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
            }});
            let invalid_view = invalid_target.create_view(&Default::default());
            overlay.render(&gpu.device, &gpu.queue, &invalid_view, [1, 1], &enlarged[..1], &glyphs)?;
            for item in [
                gpu_ui::Text {{ value: "non-ASCII: \u{{00e9}}", position: [0.0, 0.0], scale: 1.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [f32::NAN, 0.0], scale: 1.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [0.0, 0.0], scale: 0.0, color: [1.0; 4] }},
                gpu_ui::Text {{ value: "x", position: [0.0, 0.0], scale: 1.0, color: [2.0; 4] }},
            ] {{
                assert!(overlay.render(&gpu.device, &gpu.queue, &invalid_view, [1, 1], &[item], &glyphs).is_err());
            }}
            let capture = |gpu: &Gpu, show_ui: bool, time: f32| -> Result<Vec<u8>> {{
                let width = 320;
                let height = 180;
                let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                    label: None, size: wgpu::Extent3d {{ width, height, depth_or_array_layers: 1 }},
                    mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                    format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
                }});
                gpu.render(&texture.create_view(&Default::default()), Frame {{
                    resolution: [width as f32, height as f32], time, delta: 0.0,
                    pointer: [0.0, 0.0], pressed: 0, index: 0, scroll: 0.0, scroll_velocity: 0.0,
                }});
                if show_ui {{
                    let items = gpu_ui::layout(&display, &styles, [1280, 720], [width, height])?;
                    overlay.render(&gpu.device, &gpu.queue, &texture.create_view(&Default::default()), [width, height], &items, &glyphs)?;
                }}
                let pitch = (width * 4 + 255) / 256 * 256;
                let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                    label: None, size: u64::from(pitch * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
                }});
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {{
                    buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {{ offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(height) }},
                }}, wgpu::Extent3d {{ width, height, depth_or_array_layers: 1 }});
                gpu.queue.submit([encoder.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ let _ = tx.send(result); }});
                gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
                rx.recv()??;
                Ok(buffer.slice(..).get_mapped_range().to_vec())
            }};
            engine.frame(std::time::Duration::ZERO, |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let before = capture(&gpu, false, 0.0)?;
            let with_ui = capture(&gpu, true, 0.0)?;
            assert!(before.iter().zip(with_ui.iter()).filter(|(a, b)| a != b).count() > 200, "UI overlay did not change the rendered image");
            let animated = capture(&gpu, false, 4.0)?;
            assert!(before.iter().zip(animated.iter()).filter(|(a, b)| a != b).count() > 200, "background should animate independently of the ball");
            engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let after = capture(&gpu, false, 0.0)?;
            assert!(before.iter().zip(after.iter()).filter(|(a, b)| a != b).count() > 100, "paddle movement did not change the rendered image");
            let write_floats = |offset, values: &[f32]| -> Result<()> {{
                let bytes = values.iter().flat_map(|value| value.to_ne_bytes()).collect::<Vec<_>>();
                gpu.upload_storage("court", offset, &bytes)
            }};
            write_floats(0, &[289.25, 281.25, 550.0, 280.0])?;
            write_floats(16, &[530.0, 280.0, 510.0, 280.0])?;
            write_floats(32, &[490.0, 280.0, 550.0, 280.0])?;
            write_floats(48, &[0.0])?;
            let streak = capture(&gpu, false, 0.0)?;
            write_floats(16, &[550.0, 280.0, 550.0, 280.0])?;
            write_floats(32, &[550.0, 280.0, 550.0, 280.0])?;
            let no_streak = capture(&gpu, false, 0.0)?;
            let pixel = ((90 * 320 + 160) * 4) as usize;
            assert!(streak[pixel + 2] > no_streak[pixel + 2] + 8, "recorded trail must brighten pixels behind the ball");
            write_floats(48, &[0.7])?;
            let impact = capture(&gpu, false, 0.0)?;
            assert!(impact.iter().zip(no_streak.iter()).filter(|(a, b)| a != b).count() > 100, "impact must illuminate the arena");
            engine.frame(std::time::Duration::from_millis(17), |name, offset, bytes| gpu.upload_storage(name, offset, bytes)).unwrap();
            let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                label: None, size: 16, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            }});
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&gpu.storage[0], 0, &readback, 0, 16);
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ let _ = tx.send(result); }});
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            let mapped = readback.slice(..).get_mapped_range();
            let values = mapped.chunks_exact(4).map(|part| f32::from_ne_bytes(part.try_into().unwrap())).collect::<Vec<_>>();
            assert_eq!(values, [289.25, 281.25, 500.0, 281.25]);
            Ok(())
        }}
    }}
    "#,
        logic = logic.source,
        adapter = scene.source
    );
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
    let rustc = std::process::Command::new("rustc")
        .arg("-vV")
        .output()
        .unwrap();
    assert!(rustc.status.success());
    let version = String::from_utf8(rustc.stdout).unwrap();
    let triple = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap();
    let output = std::process::Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--target",
            triple,
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("compiled_scene_uploads")
        .env("CARGO_TARGET_DIR", cache)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
