//! Native window adapter for compiled games using the VectorMetal renderer.

use super::{audio, gpu_ui, graphics, guppie_audio_runtime, host, lifecycle, persistence, NATIVE_AUDIO_RUNTIME};
use anyhow::{bail, Context, Result};
use std::{collections::BTreeMap, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

struct WindowHost<'a, G> {
    config: graphics::config::Config,
    game: host::Host<G>,
    audio: audio::Host,
    styles: Vec<gpu_ui::Style<'a>>,
    panels: Vec<gpu_ui::PanelStyle<'a>>,
    effects: [String; 3],
    glyphs: [[u8; 8]; 128],
    instance: wgpu::Instance,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    gpu: Option<graphics::Gpu>,
    overlay: Option<gpu_ui::Renderer>,
    start: Instant,
    previous: Option<Instant>,
    index: u32,
    focused: bool,
    occluded: bool,
    pointer_locked: bool,
    cursor_pos: (f64, f64),
    pending_mouse_delta: (f64, f64),
    state_dirty: bool,
    error: Option<anyhow::Error>,
    store: Option<persistence::Store>,
}

fn dispatch_audio<G>(game: &mut host::Host<G>, audio: &audio::Host) -> Result<()>
where
    G: lifecycle::Game + host::Snapshot,
{
    for event in game.drain_audio_events() {
        audio.event(&event)?;
    }
    audio.pump()
}

impl<G> WindowHost<'_, G>
where
    G: lifecycle::Game<Error = String> + host::Snapshot + host::Display,
{
    fn save(&mut self) -> Result<()> {
        if let Some(store) = &mut self.store {
            let snapshot = self.game.persistence_snapshot().map_err(anyhow::Error::msg)?;
            store.save(&snapshot).context("saving game")?;
        }
        Ok(())
    }

    fn release_pointer(&mut self) {
        if self.pointer_locked {
            if let Some(window) = &self.window {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
            self.pointer_locked = false;
            self.pending_mouse_delta = (0.0, 0.0);
        }
    }

    fn suspend(&mut self) -> Result<()> {
        self.release_pointer();
        self.game
            .suspend::<anyhow::Error>()
            .map_err(|e| anyhow::anyhow!("suspending game: {e:?}"))?;
        self.audio.pause_music()?;
        self.previous = None;
        Ok(())
    }

    fn event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) -> Result<()> {
        match event {
            WindowEvent::CloseRequested => {
                self.save()?;
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.suspend()?;
                } else if !self.occluded {
                    self.audio.resume_music()?;
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if occluded {
                    self.suspend()?;
                } else if self.focused {
                    self.audio.resume_music()?;
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    if size.width > 0 && size.height > 0 {
                        self.cursor_pos = (
                            position.x / f64::from(size.width) * f64::from(self.config.window.width),
                            position.y / f64::from(size.height) * f64::from(self.config.window.height),
                        );
                    }
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. }
                if self.focused && !self.occluded =>
            {
                if state == ElementState::Pressed {
                    if !self.pointer_locked {
                        if self.game.has_action("ui_click") {
                            let (ux, uy) = self.cursor_pos;
                            self.game
                                .command_with_args(
                                    "ui_click",
                                    &[
                                        lifecycle::ActionArgument::Number(ux),
                                        lifecycle::ActionArgument::Number(uy),
                                    ],
                                )
                                .map_err(|e| anyhow::anyhow!("ui click: {e:?}"))?;
                            self.state_dirty = true;
                            self.save()?;
                            dispatch_audio(&mut self.game, &self.audio)?;
                        }
                        if self.game.has_action("mouse_look") {
                            if let Some(window) = &self.window {
                                if window
                                    .set_cursor_grab(CursorGrabMode::Locked)
                                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                                    .is_ok()
                                {
                                    window.set_cursor_visible(false);
                                    self.pointer_locked = true;
                                }
                            }
                        }
                    } else if self.game.has_key_binding("MouseLeft") {
                        self.game
                            .key_down::<anyhow::Error>("MouseLeft", false)
                            .map_err(|e| anyhow::anyhow!("game input: {e:?}"))?;
                        self.state_dirty = true;
                        dispatch_audio(&mut self.game, &self.audio)?;
                    }
                } else if self.game.has_key_binding("MouseLeft") {
                    self.game
                        .key_up::<anyhow::Error>("MouseLeft")
                        .map_err(|e| anyhow::anyhow!("game input: {e:?}"))?;
                    self.state_dirty = true;
                }
            }
            WindowEvent::KeyboardInput { event, .. } if self.focused && !self.occluded => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let name = format!("{code:?}");
                    if code == KeyCode::Escape && event.state == ElementState::Pressed && self.pointer_locked {
                        self.release_pointer();
                    } else if code == KeyCode::Escape
                        && event.state == ElementState::Pressed
                        && !self.game.has_key_binding(&name)
                    {
                        event_loop.exit();
                    } else {
                        match event.state {
                            ElementState::Pressed => {
                                self.game.key_down::<anyhow::Error>(&name, event.repeat)
                            }
                            ElementState::Released => self.game.key_up::<anyhow::Error>(&name),
                        }
                        .map_err(|e| anyhow::anyhow!("game input: {e:?}"))?;
                        self.state_dirty = true;
                        self.save()?;
                        dispatch_audio(&mut self.game, &self.audio)?;
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    self.suspend()?;
                } else {
                    let config = self
                        .surface_config
                        .as_mut()
                        .context("missing surface configuration")?;
                    config.width = size.width;
                    config.height = size.height;
                    self.surface
                        .as_ref()
                        .context("missing surface")?
                        .configure(&self.gpu.as_ref().context("missing GPU")?.device, config);
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            WindowEvent::RedrawRequested if self.focused && !self.occluded => {
                let size = self.window.as_ref().context("missing window")?.inner_size();
                if size.width == 0 || size.height == 0 {
                    return Ok(());
                }
                let surface = self.surface.as_ref().context("missing surface")?;
                let texture = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(texture)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
                    wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                        surface.configure(
                            &self.gpu.as_ref().context("missing GPU")?.device,
                            self.surface_config
                                .as_ref()
                                .context("missing surface configuration")?,
                        );
                        self.window.as_ref().unwrap().request_redraw();
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Timeout => {
                        eprintln!("GPU surface timeout; retrying frame");
                        self.window.as_ref().unwrap().request_redraw();
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Occluded => {
                        self.occluded = true;
                        self.suspend()?;
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Validation => {
                        bail!("GPU surface validation failed")
                    }
                };
                let now = Instant::now();
                if self.pending_mouse_delta != (0.0, 0.0) {
                    let (dx, dy) = std::mem::replace(&mut self.pending_mouse_delta, (0.0, 0.0));
                    self.game
                        .command_with_args(
                            "mouse_look",
                            &[
                                lifecycle::ActionArgument::Number(dx),
                                lifecycle::ActionArgument::Number(dy),
                            ],
                        )
                        .map_err(|e| anyhow::anyhow!("mouse look: {e:?}"))?;
                    self.state_dirty = true;
                }
                let mut writes: Vec<(String, u64, Vec<u8>)> = Vec::new();
                let steps = self.game
                    .frame(now.duration_since(self.start), |name, offset, bytes| {
                        if let Some((last_name, last_offset, last_bytes)) = writes.last_mut() {
                            if last_name == name && *last_offset + last_bytes.len() as u64 == offset
                            {
                                last_bytes.extend_from_slice(bytes);
                                return Ok::<(), anyhow::Error>(());
                            }
                        }
                        writes.push((name.to_owned(), offset, bytes.to_vec()));
                        Ok::<(), anyhow::Error>(())
                    })
                    .map_err(|e| anyhow::anyhow!("game frame: {e:?}"))?;
                if steps > 0 {
                    self.state_dirty = true;
                    self.save()?;
                }
                let gpu = self.gpu.as_mut().context("missing GPU")?;
                let (buffers, draws) = self.game.render_requirements();
                if self.state_dirty {
                    for (name, count) in buffers {
                        gpu.grow_storage(name, count)?;
                    }
                    for (name, offset, bytes) in writes {
                        gpu.upload_storage(&name, offset, &bytes)?;
                    }
                    self.state_dirty = false;
                }
                dispatch_audio(&mut self.game, &self.audio)?;
                let view = texture.texture.create_view(&Default::default());
                gpu.render_with_draw_counts(
                    &view,
                    graphics::Frame {
                        resolution: [size.width as f32, size.height as f32],
                        time: now.duration_since(self.start).as_secs_f32(),
                        delta: self.previous.map_or(0.0, |previous| {
                            now.duration_since(previous).as_secs_f32().min(0.1)
                        }),
                        pointer: [0.0, 0.0],
                        pressed: 0,
                        index: self.index,
                        scroll: 0.0,
                        scroll_velocity: 0.0,
                    },
                    &draws,
                )?;
                let display = self.game.display();
                let mut items = gpu_ui::layout(
                    &display,
                    &self.styles,
                    [self.config.window.width, self.config.window.height],
                    [size.width, size.height],
                )?;
                let mut panels = gpu_ui::layout_panels(
                    &display,
                    &self.panels,
                    [self.config.window.width, self.config.window.height],
                    [size.width, size.height],
                )?;
                gpu_ui::apply_effects(
                    &self.effects,
                    &self.styles,
                    &mut items,
                    &mut panels,
                    [self.config.window.width, self.config.window.height],
                    [size.width, size.height],
                )?;
                self.overlay
                    .as_ref()
                    .context("missing UI renderer")?
                    .render_with_panels(
                        &gpu.device,
                        &gpu.queue,
                        &view,
                        [size.width, size.height],
                        &panels,
                        &items,
                        &self.glyphs,
                    )?;
                texture.present();
                self.previous = Some(now);
                self.index = self.index.wrapping_add(1);
                self.window.as_ref().unwrap().request_redraw();
            }
            _ => {}
        }
        Ok(())
    }
}

impl<G> ApplicationHandler for WindowHost<'_, G>
where
    G: lifecycle::Game<Error = String> + host::Snapshot + host::Display,
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let result = (|| -> Result<()> {
            let window = Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title(&self.config.window.title)
                        .with_inner_size(PhysicalSize::new(
                            self.config.window.width,
                            self.config.window.height,
                        )),
                )?,
            );
            let surface = self.instance.create_surface(window.clone())?;
            let (gpu, format) = pollster::block_on(graphics::Gpu::new(
                &self.instance,
                Some(&surface),
                self.config.clone(),
            ))?;
            let overlay = pollster::block_on(gpu_ui::Renderer::new(&gpu.device, format))?;
            let size = window.inner_size();
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: vec![],
            };
            surface.configure(&gpu.device, &config);
            window.request_redraw();
            self.window = Some(window);
            self.surface = Some(surface);
            self.surface_config = Some(config);
            self.gpu = Some(gpu);
            self.overlay = Some(overlay);
            Ok(())
        })();
        if let Err(error) = result {
            self.error = Some(error);
            event_loop.exit();
        }
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.suspend() {
            self.error = Some(error);
            event_loop.exit();
        }
        self.focused = false;
        self.occluded = false;
        self.overlay = None;
        self.gpu = None;
        self.surface = None;
        self.surface_config = None;
        self.window = None;
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.focused
                && !self.occluded
                && self.pointer_locked
                && self.game.has_action("mouse_look")
                && dx.is_finite()
                && dy.is_finite()
            {
                self.pending_mouse_delta.0 += dx;
                self.pending_mouse_delta.1 += dy;
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_some_and(|window| window.id() == id) {
            if let Err(error) = self.event(event_loop, event) {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }
}

pub fn run<G>(
    config: graphics::config::Config,
    mut game: G,
    tick_rate: u32,
    keys: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    styles: Vec<gpu_ui::Style<'_>>,
    panels: Vec<gpu_ui::PanelStyle<'_>>,
    effects: [String; 3],
    glyphs: [[u8; 8]; 128],
    audio_assets: &str,
    persistence_config: Option<(&str, &str)>,
) -> Result<()>
where
    G: lifecycle::Game<Error = String> + host::Snapshot + host::Display,
{
    let mut store = persistence_config
        .map(|(folder, key)| persistence::Store::open(folder, key))
        .transpose()?;
    if let Some(store) = &mut store {
        if let Some(data) = store.load()? {
            game.persistence_restore(&data)
                .map_err(|error| anyhow::anyhow!("restoring game save: {error}"))?;
        }
    }
    let audio = audio::Host::new(audio_assets, NATIVE_AUDIO_RUNTIME, guppie_audio_runtime())?;
    let mut game = host::Host::start(game, tick_rate, keys, commands)
        .map_err(|e| anyhow::anyhow!("initializing game: {e:?}"))?;
    for event in game.drain_audio_events() {
        audio.event(&event)?;
    }
    let event_loop = EventLoop::new()?;
    let mut host = WindowHost {
        config,
        game,
        audio,
        styles,
        panels,
        effects,
        glyphs,
        instance: wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        ))),
        window: None,
        surface: None,
        surface_config: None,
        gpu: None,
        overlay: None,
        start: Instant::now(),
        previous: None,
        index: 0,
        focused: false,
        occluded: false,
        pointer_locked: false,
        cursor_pos: (0.0, 0.0),
        pending_mouse_delta: (0.0, 0.0),
        state_dirty: true,
        error: None,
        store,
    };
    host.save()?;
    event_loop.run_app(&mut host)?;
    if let Some(error) = host.error {
        return Err(error);
    }
    host.save()?;
    Ok(())
}
