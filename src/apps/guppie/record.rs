//! Headless offscreen frame capture for Guppie games and VectorMetal scenes.
//!
//! Renders deterministic fixed-timestep RGBA8 frames via `wgpu` offscreen textures
//! (and `font8x8` rasterization for `ascii-animator` alternate renderers) with
//! optional lockstep offline native audio capture.

use std::{
    collections::BTreeMap,
    io::Write,
    time::Duration,
};

use anyhow::{anyhow, bail, Context, Result};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use rquickjs::{CaughtError, Context as JsContext, Runtime};

use super::{
    gpu_ui, graphics, host,
    Game, GUPPIE_AUDIO_RUNTIME, NATIVE_AUDIO_RUNTIME,
};
use super::super::native_bindings::Binding;
use crate::apps::pixel::native_audio::{Bridge, Mixer};

const RUNE_LOGIC_TEST_JS: &str =
    include_str!("../../../runtime/rune-web/dist/rune-logic-test.js");

#[derive(Clone, Debug)]
pub enum ScriptAction {
    Command(String),
    KeyDown(String),
    KeyUp(String),
    SwitchRenderer(String),
}

#[derive(Clone, Debug)]
pub struct ScriptEvent {
    pub frame: u32,
    pub action: ScriptAction,
}

pub enum AlternateTarget {
    Gpu {
        config_json: String,
        bindings: Vec<Binding>,
    },
    Ascii {
        logic_script: String,
        cols: u32,
        rows: u32,
    },
}

pub struct GuppieRecordInput<'a> {
    pub config_json: String,
    pub game: Game,
    pub tick_rate: u32,
    pub keys: BTreeMap<String, String>,
    pub commands: BTreeMap<String, String>,
    pub styles: Vec<(&'a str, [f32; 2], f32, [f32; 4])>,
    pub panels: Vec<(&'a str, [f32; 4], [f32; 4])>,
    pub effects: [String; 3],
    pub glyphs: [[u8; 8]; 128],
    pub audio_assets_json: String,
    pub alternates: BTreeMap<String, AlternateTarget>,
    pub initial_renderer: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: u32,
    pub events: Vec<ScriptEvent>,
    pub capture_audio: bool,
    pub audio_sample_rate: u32,
}

enum ActiveRenderer {
    PrimaryGpu,
    AlternateGpu {
        gpu: graphics::Gpu,
        overlay: gpu_ui::Renderer,
        bindings: Vec<Binding>,
        base_size: [u32; 2],
    },
    Ascii {
        _runtime: Runtime,
        context: JsContext,
        cols: u32,
        rows: u32,
    },
}

struct OfflineAudio {
    _runtime: Runtime,
    context: JsContext,
    mixer: Mixer,
    samples: Vec<f32>,
    sample_rate: u32,
}

impl OfflineAudio {
    fn new(assets_json: &str, sample_rate: u32) -> Result<Option<Self>> {
        let assets: serde_json::Value = serde_json::from_str(assets_json)?;
        let has_sounds = assets
            .get("sounds")
            .and_then(|v| v.as_object())
            .is_some_and(|m| !m.is_empty());
        let has_music = assets
            .get("music")
            .and_then(|v| v.as_object())
            .is_some_and(|m| !m.is_empty());
        if !has_sounds && !has_music {
            return Ok(None);
        }
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(64 * 1024 * 1024);
        runtime.set_max_stack_size(1024 * 1024);
        let context = JsContext::full(&runtime)?;
        let (mixer, bridge) = Mixer::new(sample_rate);
        install_offline_audio(&context, &bridge, &assets)?;
        Ok(Some(Self {
            _runtime: runtime,
            context,
            mixer,
            samples: Vec::new(),
            sample_rate,
        }))
    }

    fn dispatch(&self, events: &[String]) -> Result<()> {
        for event in events {
            let Some((op, args)) = event.split_once('\0') else {
                continue;
            };
            let js = match op {
                "sound.play" => {
                    let name = serde_json::to_string(args)?;
                    format!("__RuneGuppieAudio.playSound({name})")
                }
                "music.play" => {
                    let mut parts = args.split('\0');
                    let name = serde_json::to_string(parts.next().unwrap_or(""))?;
                    let beat = parts.next();
                    let fade = parts.next();
                    match (beat, fade) {
                        (Some(b), Some(f)) => {
                            let b: f64 = b.parse().unwrap_or(0.0);
                            let f: f64 = f.parse().unwrap_or(0.0);
                            format!("__RuneGuppieAudio.playMusic({name}, {b:?}, {f:?})")
                        }
                        _ => format!("__RuneGuppieAudio.playMusic({name})"),
                    }
                }
                "music.tempo" => {
                    let t: f64 = args.parse().unwrap_or(120.0);
                    format!("__RuneGuppieAudio.setMusicTempo({t:?})")
                }
                "music.stop" => "__RuneGuppieAudio.stopMusic()".to_string(),
                "music.pause" => "__RuneGuppieAudio.pauseMusic()".to_string(),
                "music.resume" => "__RuneGuppieAudio.resumeMusic()".to_string(),
                _ => continue,
            };
            self.context.with(|ctx| -> Result<()> {
                ctx.eval::<(), _>(js)
                    .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))
            })?;
        }
        Ok(())
    }

    fn advance_to(&mut self, target_samples: usize) -> Result<()> {
        while self.samples.len() < target_samples {
            self.context.with(|ctx| -> Result<()> {
                ctx.eval::<(), _>("__RuneNativeAudio.pump()")
                    .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))
            })?;
            self.mixer.commands();
            let frames = (target_samples - self.samples.len()).min(256);
            self.samples.extend((0..frames).map(|_| self.mixer.sample()));
            self.mixer.publish_clock();
        }
        Ok(())
    }
}

fn install_offline_audio(
    context: &JsContext,
    bridge: &Bridge,
    assets: &serde_json::Value,
) -> Result<()> {
    bridge.install(context, NATIVE_AUDIO_RUNTIME)?;
    context.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(GUPPIE_AUDIO_RUNTIME)
            .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))?;
        let config = serde_json::to_string(assets)?;
        ctx.eval::<(), _>(format!("__RuneGuppieAudio.install({config})"))
            .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))?;
        Ok(())
    })
}

/// Record a Guppie game headlessly, writing raw RGBA8 frames (`width * height * 4` bytes each)
/// to `writer`. Returns captured mono PCM audio samples when `capture_audio` is true.
pub fn record_guppie<W: Write + ?Sized>(
    input: GuppieRecordInput<'_>,
    writer: &mut W,
) -> Result<Option<Vec<f32>>> {
    let primary_config: graphics::config::Config = serde_json::from_str(&input.config_json)?;
    let primary_base_size = [primary_config.window.width, primary_config.window.height];
    let width = input.width;
    let height = input.height;

    let instance = wgpu::Instance::default();
    let (mut primary_gpu, primary_format) =
        pollster::block_on(graphics::Gpu::new(&instance, None, primary_config))?;
    let primary_overlay = pollster::block_on(gpu_ui::Renderer::new(&primary_gpu.device, primary_format))?;

    let primary_texture = create_offscreen_texture(&primary_gpu.device, width, height, primary_format);
    let primary_view = primary_texture.create_view(&Default::default());
    let pitch = (width * 4 + 255) / 256 * 256;
    let primary_readback = create_readback_buffer(&primary_gpu.device, pitch, height);

    let mut alt_renderers: BTreeMap<String, (ActiveRenderer, Option<(wgpu::Texture, wgpu::TextureView, wgpu::Buffer)>)> =
        BTreeMap::new();
    for (name, target) in input.alternates {
        match target {
            AlternateTarget::Gpu { config_json, bindings } => {
                let cfg: graphics::config::Config = serde_json::from_str(&config_json)?;
                let base_size = [cfg.window.width, cfg.window.height];
                let (gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, cfg))?;
                let overlay = pollster::block_on(gpu_ui::Renderer::new(&gpu.device, format))?;
                let tex = create_offscreen_texture(&gpu.device, width, height, format);
                let view = tex.create_view(&Default::default());
                let buf = create_readback_buffer(&gpu.device, pitch, height);
                alt_renderers.insert(
                    name,
                    (
                        ActiveRenderer::AlternateGpu {
                            gpu,
                            overlay,
                            bindings,
                            base_size,
                        },
                        Some((tex, view, buf)),
                    ),
                );
            }
            AlternateTarget::Ascii {
                logic_script,
                cols,
                rows,
            } => {
                let runtime = Runtime::new()?;
                runtime.set_memory_limit(64 * 1024 * 1024);
                runtime.set_max_stack_size(1024 * 1024);
                let context = JsContext::full(&runtime)?;
                context.with(|ctx| -> Result<()> {
                    ctx.eval::<(), _>(RUNE_LOGIC_TEST_JS)
                        .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))?;
                    ctx.eval::<(), _>(logic_script.as_str())
                        .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))?;
                    let _ = ctx.eval::<(), _>("__RuneWeb.invoke('initialize', [])");
                    Ok(())
                })?;
                alt_renderers.insert(
                    name,
                    (
                        ActiveRenderer::Ascii {
                            _runtime: runtime,
                            context,
                            cols,
                            rows,
                        },
                        None,
                    ),
                );
            }
        }
    }

    let mut game_host = host::Host::start(input.game, input.tick_rate, input.keys, input.commands)
        .map_err(|e| anyhow!("starting game: {e:?}"))?;

    let mut offline_audio = if input.capture_audio {
        OfflineAudio::new(&input.audio_assets_json, input.audio_sample_rate)?
    } else {
        None
    };

    // Index events by frame for O(1) lookup.
    let mut events_by_frame: BTreeMap<u32, Vec<ScriptAction>> = BTreeMap::new();
    for ev in input.events {
        events_by_frame.entry(ev.frame).or_default().push(ev.action);
    }

    let mut active_name = input.initial_renderer;
    let mut rgba_row_buf = vec![0u8; (width * height * 4) as usize];
    let delta = (1.0 / input.fps) as f32;

    for frame_idx in 0..input.frames {
        if let Some(actions) = events_by_frame.get(&frame_idx) {
            for action in actions {
                match action {
                    ScriptAction::Command(cmd) => {
                        game_host
                            .command_with_args(cmd, &[])
                            .map_err(|e| anyhow!("script command '{cmd}' at frame {frame_idx}: {e:?}"))?;
                    }
                    ScriptAction::KeyDown(key) => {
                        game_host
                            .key_down::<anyhow::Error>(key, false)
                            .map_err(|e| anyhow!("script key_down '{key}' at frame {frame_idx}: {e:?}"))?;
                    }
                    ScriptAction::KeyUp(key) => {
                        game_host
                            .key_up::<anyhow::Error>(key)
                            .map_err(|e| anyhow!("script key_up '{key}' at frame {frame_idx}: {e:?}"))?;
                    }
                    ScriptAction::SwitchRenderer(target) => {
                        if target != "default" && target != "vectormetal" && !alt_renderers.contains_key(target) {
                            bail!("Unknown renderer switch target '{target}' at frame {frame_idx}");
                        }
                        active_name = target.clone();
                    }
                }
            }
        }

        let now = Duration::from_secs_f64(f64::from(frame_idx) / input.fps);
        let mut primary_writes: Vec<(String, u64, Vec<u8>)> = Vec::new();
        game_host
            .frame(now, |name, offset, bytes| {
                if let Some((last_name, last_offset, last_bytes)) = primary_writes.last_mut() {
                    if last_name == name && *last_offset + last_bytes.len() as u64 == offset {
                        last_bytes.extend_from_slice(bytes);
                        return Ok::<(), anyhow::Error>(());
                    }
                }
                primary_writes.push((name.to_owned(), offset, bytes.to_vec()));
                Ok::<(), anyhow::Error>(())
            })
            .map_err(|e| anyhow!("game frame {frame_idx}: {e:?}"))?;

        let audio_events = game_host.drain_audio_events();
        if let Some(audio) = &mut offline_audio {
            audio.dispatch(&audio_events)?;
            let target_samples = (((frame_idx + 1) as f64 / input.fps) * f64::from(audio.sample_rate))
                .round() as usize;
            audio.advance_to(target_samples)?;
        }

        let frame_uniform = graphics::Frame {
            resolution: [width as f32, height as f32],
            time: (f64::from(frame_idx) / input.fps) as f32,
            delta,
            pointer: [0.0, 0.0],
            pressed: 0,
            index: frame_idx,
            scroll: 0.0,
            scroll_velocity: 0.0,
        };

        let display = game_host.display();

        if active_name == "default" || active_name == "vectormetal" {
            let (buffers, draws) = game_host.render_requirements();
            for (name, count) in buffers {
                primary_gpu.grow_storage(name, count)?;
            }
            for (name, offset, bytes) in &primary_writes {
                primary_gpu.upload_storage(name, *offset, bytes)?;
            }
            primary_gpu.render_with_draw_counts(&primary_view, frame_uniform, &draws)?;
            render_ui_overlay(
                &primary_gpu,
                &primary_overlay,
                &primary_view,
                &display,
                &input.styles,
                &input.panels,
                &input.effects,
                &input.glyphs,
                primary_base_size,
                [width, height],
            )?;
            readback_rgba(
                &primary_gpu,
                &primary_texture,
                &primary_readback,
                width,
                height,
                pitch,
                &mut rgba_row_buf,
            )?;
        } else if let Some((renderer, gpu_target)) = alt_renderers.get_mut(&active_name) {
            match renderer {
                ActiveRenderer::PrimaryGpu => unreachable!(),
                ActiveRenderer::AlternateGpu {
                    gpu,
                    overlay,
                    bindings,
                    base_size,
                } => {
                    let state = game_host.game().interpreter.state();
                    for binding in bindings.iter() {
                        let writes = binding
                            .encode_writes(state)
                            .map_err(|e| anyhow!("alternate binding encode: {e:#}"))?;
                        for (offset, bytes) in writes {
                            gpu.upload_storage(&binding.buffer, offset, &bytes)?;
                        }
                    }
                    let (tex, view, buf) = gpu_target.as_ref().expect("alternate GPU target");
                    gpu.render_with_draw_counts(view, frame_uniform, &[])?;
                    render_ui_overlay(
                        gpu,
                        overlay,
                        view,
                        &display,
                        &input.styles,
                        &input.panels,
                        &input.effects,
                        &input.glyphs,
                        *base_size,
                        [width, height],
                    )?;
                    readback_rgba(gpu, tex, buf, width, height, pitch, &mut rgba_row_buf)?;
                }
                ActiveRenderer::Ascii {
                    context,
                    cols,
                    rows,
                    ..
                } => {
                    let state_json = serde_json::to_string(game_host.game().interpreter.state())?;
                    let snapshot_str: String = context.with(|ctx| -> Result<String> {
                        ctx.eval::<(), _>(format!("__RuneWeb.invoke('paint', [{state_json}])"))
                            .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))?;
                        ctx.eval::<String, _>("__RuneWeb.snapshot()")
                            .map_err(|e| anyhow!(CaughtError::from_error(&ctx, e).to_string()))
                    })?;
                    let ascii_state: serde_json::Value = serde_json::from_str(&snapshot_str)?;
                    rasterize_ascii_canvas(
                        &ascii_state,
                        *cols,
                        *rows,
                        width,
                        height,
                        &mut rgba_row_buf,
                    );
                }
            }
        } else {
            bail!("Renderer '{active_name}' is not loaded");
        }

        writer.write_all(&rgba_row_buf)?;
    }

    writer.flush()?;
    Ok(offline_audio.map(|a| a.samples))
}

/// Record a standalone VectorMetal graphics config headlessly.
pub fn record_vectormetal<W: Write + ?Sized>(
    config_json: &str,
    width: u32,
    height: u32,
    fps: f64,
    frames: u32,
    writer: &mut W,
) -> Result<()> {
    let config: graphics::config::Config = serde_json::from_str(config_json)?;
    let instance = wgpu::Instance::default();
    let (gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
    let texture = create_offscreen_texture(&gpu.device, width, height, format);
    let view = texture.create_view(&Default::default());
    let pitch = (width * 4 + 255) / 256 * 256;
    let readback = create_readback_buffer(&gpu.device, pitch, height);
    let mut rgba_buf = vec![0u8; (width * height * 4) as usize];
    let delta = (1.0 / fps) as f32;

    for frame_idx in 0..frames {
        gpu.render(
            &view,
            graphics::Frame {
                resolution: [width as f32, height as f32],
                time: (f64::from(frame_idx) / fps) as f32,
                delta,
                pointer: [0.5, 0.5],
                pressed: 0,
                index: frame_idx,
                scroll: 0.0,
                scroll_velocity: 0.0,
            },
        );
        readback_rgba(&gpu, &texture, &readback, width, height, pitch, &mut rgba_buf)?;
        writer.write_all(&rgba_buf)?;
    }
    writer.flush()?;
    Ok(())
}

fn create_offscreen_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless-record-target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn create_readback_buffer(device: &wgpu::Device, pitch: u32, height: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("headless-record-readback"),
        size: u64::from(pitch) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn render_ui_overlay(
    gpu: &graphics::Gpu,
    overlay: &gpu_ui::Renderer,
    view: &wgpu::TextureView,
    display: &[(String, String)],
    styles: &[(&str, [f32; 2], f32, [f32; 4])],
    panels: &[(&str, [f32; 4], [f32; 4])],
    effects: &[String; 3],
    glyphs: &[[u8; 8]; 128],
    base_size: [u32; 2],
    output_size: [u32; 2],
) -> Result<()> {
    if styles.is_empty() && panels.is_empty() {
        return Ok(());
    }
    let mut items = gpu_ui::layout(display, styles, base_size, output_size)?;
    let mut laid_out_panels = gpu_ui::layout_panels(display, panels, base_size, output_size)?;
    gpu_ui::apply_effects(
        effects,
        styles,
        &mut items,
        &mut laid_out_panels,
        base_size,
        output_size,
    )?;
    overlay.render_with_panels(
        &gpu.device,
        &gpu.queue,
        view,
        output_size,
        &laid_out_panels,
        &items,
        glyphs,
    )
}

fn readback_rgba(
    gpu: &graphics::Gpu,
    texture: &wgpu::Texture,
    buffer: &wgpu::Buffer,
    width: u32,
    height: u32,
    pitch: u32,
    out: &mut [u8],
) -> Result<()> {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv().context("GPU readback channel closed")??;
    {
        let mapped = buffer.slice(..).get_mapped_range();
        let row_bytes = (width * 4) as usize;
        for (y, row) in mapped.chunks_exact(pitch as usize).take(height as usize).enumerate() {
            let dst = y * row_bytes;
            out[dst..dst + row_bytes].copy_from_slice(&row[..row_bytes]);
        }
    }
    buffer.unmap();
    Ok(())
}

/// Rasterize an `@AsciiAnimator` `canvas` array onto an RGBA8 framebuffer using `font8x8`.
fn rasterize_ascii_canvas(
    state: &serde_json::Value,
    cols: u32,
    rows: u32,
    width: u32,
    height: u32,
    out: &mut [u8],
) {
    // Deep terminal background (#070B14)
    for px in out.chunks_exact_mut(4) {
        px[0] = 7;
        px[1] = 11;
        px[2] = 20;
        px[3] = 255;
    }

    let cols = cols.max(1) as usize;
    let rows = rows.max(1) as usize;
    let mut grid = vec![(' ', [220u8, 230u8, 240u8]); cols * rows];

    let items = state
        .get("state")
        .and_then(|s| s.get("canvas"))
        .or_else(|| state.get("canvas"))
        .and_then(|v| v.as_array());
    if let Some(items) = items {
        for item in items {
            let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let color = ansi_color(item.get("color").and_then(|v| v.as_str()).unwrap_or("white"));
            let x = item.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as isize;
            let y = item.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as isize;
            match kind {
                "box" => {
                    let w = item.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as isize;
                    let h = item.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0).round() as isize;
                    if w >= 2 && h >= 2 {
                        set_cell(&mut grid, cols, rows, x, y, '+', color);
                        set_cell(&mut grid, cols, rows, x + w - 1, y, '+', color);
                        set_cell(&mut grid, cols, rows, x, y + h - 1, '+', color);
                        set_cell(&mut grid, cols, rows, x + w - 1, y + h - 1, '+', color);
                        for cx in (x + 1)..(x + w - 1) {
                            set_cell(&mut grid, cols, rows, cx, y, '-', color);
                            set_cell(&mut grid, cols, rows, cx, y + h - 1, '-', color);
                        }
                        for cy in (y + 1)..(y + h - 1) {
                            set_cell(&mut grid, cols, rows, x, cy, '|', color);
                            set_cell(&mut grid, cols, rows, x + w - 1, cy, '|', color);
                        }
                    }
                }
                "line" => {
                    let x2 = item.get("x2").and_then(|v| v.as_f64()).unwrap_or(x as f64).round() as isize;
                    let y2 = item.get("y2").and_then(|v| v.as_f64()).unwrap_or(y as f64).round() as isize;
                    let glyph = item
                        .get("glyph")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.chars().next())
                        .unwrap_or('#');
                    let steps = (x2 - x).abs().max((y2 - y).abs()).max(1);
                    for s in 0..=steps {
                        let cx = x + (x2 - x) * s / steps;
                        let cy = y + (y2 - y) * s / steps;
                        set_cell(&mut grid, cols, rows, cx, cy, glyph, color);
                    }
                }
                "text" => {
                    let text = item.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    for (i, ch) in text.chars().enumerate() {
                        set_cell(&mut grid, cols, rows, x + i as isize, y, ch, color);
                    }
                }
                _ => {}
            }
        }
    }

    // Scale 8x8 glyphs cleanly to fit inside width x height with centered aspect ratio.
    let cell_w = (width as usize / cols).max(8);
    let cell_h = (height as usize / rows).max(8);
    let scale = (cell_w / 8).min(cell_h / 8).max(1);
    let glyph_px = 8 * scale;
    let total_w = cols * cell_w;
    let total_h = rows * cell_h;
    let off_x = (width as usize).saturating_sub(total_w) / 2 + (cell_w.saturating_sub(glyph_px)) / 2;
    let off_y = (height as usize).saturating_sub(total_h) / 2 + (cell_h.saturating_sub(glyph_px)) / 2;

    for row in 0..rows {
        for col in 0..cols {
            let (ch, rgb) = grid[row * cols + col];
            if ch == ' ' {
                continue;
            }
            let bitmap = BASIC_FONTS.get(ch).unwrap_or([0; 8]);
            let base_x = off_x + col * cell_w;
            let base_y = off_y + row * cell_h;
            for (gy, bits) in bitmap.iter().enumerate() {
                if *bits == 0 {
                    continue;
                }
                for gx in 0..8 {
                    if (bits >> gx) & 1 == 0 {
                        continue;
                    }
                    for sy in 0..scale {
                        let py = base_y + gy * scale + sy;
                        if py >= height as usize {
                            continue;
                        }
                        for sx in 0..scale {
                            let px = base_x + gx * scale + sx;
                            if px >= width as usize {
                                continue;
                            }
                            let idx = (py * width as usize + px) * 4;
                            out[idx] = rgb[0];
                            out[idx + 1] = rgb[1];
                            out[idx + 2] = rgb[2];
                            out[idx + 3] = 255;
                        }
                    }
                }
            }
        }
    }
}

fn set_cell(
    grid: &mut [(char, [u8; 3])],
    cols: usize,
    rows: usize,
    x: isize,
    y: isize,
    ch: char,
    color: [u8; 3],
) {
    if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
        grid[y as usize * cols + x as usize] = (ch, color);
    }
}

fn ansi_color(name: &str) -> [u8; 3] {
    match name.to_ascii_lowercase().as_str() {
        "cyan" => [56, 238, 255],
        "blue" => [90, 150, 255],
        "magenta" | "purple" => [245, 92, 255],
        "red" => [255, 84, 104],
        "yellow" => [255, 224, 90],
        "green" => [80, 240, 140],
        "gray" | "grey" => [130, 142, 165],
        "black" => [20, 24, 34],
        _ => [235, 242, 255],
    }
}
