use rune_runtime::{
    apps::guppie::{native_3d, native_logic, native_scene, native_ui},
    cli::vectormetal::graphics,
    rune_parser::load_rune_document_from_path,
};
use std::{fs, path::Path, process::Command};

#[test]
fn game_runs_as_compiled_native_logic_with_3d_bindings() {
    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/crystal_run/game.rune"))
            .unwrap();
    let logic = native_logic::compile_metadata(&doc, "run").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "run"])
        .unwrap();
    let scene = native_scene::compile(&doc, section, &logic).unwrap();
    let model = native_3d::compile(&doc, section, &logic, [960.0, 540.0]).unwrap();
    graphics::compile(&model.shader).unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    let ui = native_ui::compile(ui, &logic).unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let entries = |values: &std::collections::BTreeMap<String, String>| {
        values
            .iter()
            .map(|(key, value)| format!("({key:?}.into(), {value:?}.into()),"))
            .collect::<String>()
    };
    let keys = entries(&scene.keys);
    let commands = entries(&scene.commands);
    let source = format!(
        r#"
#[path = {lifecycle:?}] mod lifecycle;
#[path = {host:?}] mod host;
{logic}
{adapter}
{bindings}
{ui}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    game.a_start();
    game.f_player.f_y = -1.5;
    game.f_crystals.0.f_x = 1.26;
    game.a_tick(&Default::default());
    assert_eq!(game.f_score, 1.0);
    assert_eq!(game.f_crystals.0.f_x, 8.0);
    assert_eq!(game.f_audio_events, ["sound.play\0crystal_catch"]);
    game.f_audio_events.clear();
    game.f_crystals.1.f_x = 1.26;
    game.a_tick(&Default::default());
    assert_eq!(game.f_lives, 2.0);
    assert_eq!(game.f_crystals.1.f_x, 8.0);
    assert_eq!(game.f_audio_events, ["sound.play\0crystal_miss"]);
    game.f_score = 9.0;
    game.f_crystals.0.f_x = 1.26;
    game.f_crystals.1.f_x = 1.26;
    game.a_tick(&Default::default());
    assert_eq!(game.f_status, "won");
    assert_eq!(game.f_lives, 2.0);
    game.a_reset();
    game.a_start();
    game.f_lives = 1.0;
    game.f_crystals.0.f_x = 1.26;
    game.a_tick(&Default::default());
    assert_eq!(game.f_status, "lost");
    game.a_reset();
    game.validate().unwrap();
    let mut writes = Vec::new();
    game.upload(|name, offset, bytes| {{
        writes.push((name.to_owned(), offset, bytes.to_vec()));
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(writes.len(), 10);
    assert_eq!(writes[1].0, "objects");
    assert_eq!(f32::from_ne_bytes(writes[1].2[0..4].try_into().unwrap()), 4.0);
    let mut host = host::Host::start(State::default(), 60, [{keys}].into_iter().collect(), [{commands}].into_iter().collect()).unwrap();
    assert!(host.display().iter().any(|(key, text)| key == "message" && text.contains("ENTER")));
    host.key_down::<String>("Enter", false).unwrap();
    host.key_down::<String>("ArrowRight", false).unwrap();
    host.frame(std::time::Duration::ZERO, |_, _, _| Ok::<(), String>(())).unwrap();
    let mut camera_y = 0.0;
    host.frame(std::time::Duration::from_millis(17), |name, _, bytes| {{
        if name == "camera" {{ camera_y = f32::from_ne_bytes(bytes[4..8].try_into().unwrap()); }}
        Ok::<(), String>(())
    }}).unwrap();
    assert!((camera_y - 0.06).abs() < 0.0001);
    host.key_down::<String>("Space", false).unwrap();
    assert!(host.display().iter().any(|(key, text)| key == "message" && text.contains("PAUSED")));
}}
"#,
        logic = logic.source,
        adapter = scene.source,
        bindings = model.bindings,
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crystal_run.rs");
    let binary = dir.path().join("crystal_run");
    fs::write(&path, source).unwrap();
    let result = Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn native_game_renders_models_and_hud() {
    use font8x8::{UnicodeFonts, BASIC_FONTS};

    let doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/crystal_run/game.rune"))
            .unwrap();
    let logic = native_logic::compile_metadata(&doc, "run").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "run"])
        .unwrap();
    let model = native_3d::compile(&doc, scene, &logic, [960.0, 540.0]).unwrap();
    let ui = doc
        .sections
        .iter()
        .find(|section| section.path == ["UI", "hud"])
        .unwrap();
    let ui = native_ui::compile(ui, &logic).unwrap();
    let config = serde_json::to_string(&graphics::compile(&model.shader).unwrap()).unwrap();
    let glyphs: Vec<_> = (0..128)
        .map(|code| BASIC_FONTS.get(char::from(code as u8)).unwrap_or([0; 8]))
        .collect();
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
    let test = format!(
        r#"
#[cfg(test)] #[path = "lifecycle.rs"] mod lifecycle;
#[cfg(test)] #[path = "host.rs"] mod host;
#[cfg(test)] #[path = "gpu_ui.rs"] mod gpu_ui;
#[cfg(test)] #[path = "graphics.rs"] mod graphics;
#[cfg(test)]
mod test_crystal {{
    use super::*;
    use host::{{Display, Snapshot}};
    {logic}
    {bindings}
    {ui}
    #[test]
    fn capture_crystal_run() -> anyhow::Result<()> {{
        let config: graphics::config::Config = serde_json::from_str({config:?})?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
        let overlay = pollster::block_on(gpu_ui::Renderer::new(&gpu.device, format))?;
        let glyphs = {glyphs:?};
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {{
            label: None, size: wgpu::Extent3d {{ width: 256, height: 144, depth_or_array_layers: 1 }},
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
        }});
        let render = |game: &State, hud: bool| -> anyhow::Result<Vec<u8>> {{
            game.validate().map_err(anyhow::Error::msg)?;
            game.upload(|name, offset, data| gpu.upload_storage(name, offset, data))?;
            let view = texture.create_view(&Default::default());
            gpu.render(&view, graphics::Frame {{
                resolution: [256.0, 144.0], time: 0.0, delta: 0.0, pointer: [0.0; 2],
                pressed: 0, index: 0, scroll: 0.0, scroll_velocity: 0.0,
            }});
            if hud {{
                let display = game.display();
                let items = gpu_ui::layout(&display, &State::ui_styles(), [960, 540], [256, 144])?;
                overlay.render(&gpu.device, &gpu.queue, &view, [256, 144], &items, &glyphs)?;
            }}
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                label: None, size: 256 * 144 * 4, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            }});
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {{
                buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {{ offset: 0, bytes_per_row: Some(1024), rows_per_image: Some(144) }},
            }}, wgpu::Extent3d {{ width: 256, height: 144, depth_or_array_layers: 1 }});
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ tx.send(result).unwrap(); }});
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            Ok(buffer.slice(..).get_mapped_range().to_vec())
        }};
        let mut game = State::default();
        game.a_initialize();
        let models = render(&game, false)?;
        assert!(models.chunks_exact(4).filter(|pixel| pixel[0] > 30 || pixel[1] > 30 || pixel[2] > 30).count() > 200,
            "expected visible track and crystals");
        let ready = render(&game, true)?;
        assert_ne!(models, ready, "HUD must draw over the 3D scene");
        game.a_start();
        for _ in 0..15 {{
            game.a_tick(&[("right".into(), true)].into_iter().collect());
        }}
        let moved = render(&game, true)?;
        assert_ne!(ready, moved, "movement and HUD state must change the rendered game");
        game.a_pause();
        let paused = render(&game, true)?;
        assert_ne!(moved, paused, "pause message must appear in the rendered HUD");
        Ok(())
    }}
}}
"#,
        logic = logic.source,
        bindings = model.bindings,
    );
    fs::write(
        workspace.path().join("main.rs"),
        format!(
            "{}\n{test}",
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
    let output = Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("capture_crystal_run")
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
