pub(crate) mod config;
mod upload;

use anyhow::{bail, ensure, Context, Result};
use config::{Config, Step};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
};

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Frame {
    pub(crate) resolution: [f32; 2],
    pub(crate) time: f32,
    pub(crate) delta: f32,
    pub(crate) pointer: [f32; 2],
    pub(crate) pressed: u32,
    pub(crate) index: u32,
    pub(crate) scroll: f32,
    pub(crate) scroll_velocity: f32,
}

enum Pipeline {
    Compute(wgpu::ComputePipeline, Option<wgpu::BindGroup>),
    Render(wgpu::RenderPipeline, Option<wgpu::BindGroup>),
}

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    uniform: wgpu::Buffer,
    storage: Vec<wgpu::Buffer>,
    pipelines: Vec<Pipeline>,
    config: Config,
    depth: Mutex<Option<(u32, u32, wgpu::TextureView)>>,
}

impl Gpu {
    pub(crate) async fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        config: Config,
    ) -> Result<(Self, wgpu::TextureFormat)> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .context("no compatible GPU adapter")?;
        eprintln!(
            "GPU: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let format = if let Some(surface) = surface {
            surface
                .get_capabilities(&adapter)
                .formats
                .iter()
                .copied()
                .find(wgpu::TextureFormat::is_srgb)
                .context("GPU surface has no sRGB format")?
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("VectorMetal"),
                ..Default::default()
            })
            .await
            .context("requesting GPU device")?;
        let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let storage: Vec<_> = config
            .buffers
            .iter()
            .map(|b| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&b.name),
                    size: u64::from(b.count) * u64::from(b.stride),
                    usage: wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_DST
                        | if cfg!(test) {
                            wgpu::BufferUsages::COPY_SRC
                        } else {
                            wgpu::BufferUsages::empty()
                        },
                    mapped_at_creation: true,
                });
                buffer
                    .slice(..)
                    .get_mapped_range_mut()
                    .copy_from_slice(&vec![0; (b.count * b.stride) as usize]);
                buffer.unmap();
                buffer
            })
            .collect();
        let make_group = |layout: &wgpu::BindGroupLayout, bindings: &[u32]| {
            let entries: Vec<_> = bindings
                .iter()
                .map(|&binding| wgpu::BindGroupEntry {
                    binding,
                    resource: if binding == 0 {
                        uniform.as_entire_binding()
                    } else {
                        storage[binding as usize - 1].as_entire_binding()
                    },
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries: &entries,
            })
        };
        let modules: Vec<_> = config
            .shaders
            .iter()
            .map(|s| {
                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(&s.name),
                    source: wgpu::ShaderSource::Wgsl(s.source.as_str().into()),
                })
            })
            .collect();
        let mut pipelines = vec![];
        for pipeline in &config.pipelines {
            let module = &modules[pipeline.shader];
            pipelines.push(if let Some(entry) = &pipeline.compute {
                let compiled = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(&pipeline.name),
                    layout: None,
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let group = if pipeline.bindings.is_empty() {
                    None
                } else {
                    Some(make_group(
                        &compiled.get_bind_group_layout(0),
                        &pipeline.bindings,
                    ))
                };
                Pipeline::Compute(compiled, group)
            } else {
                let blend = match pipeline.blend.as_str() {
                    "alpha" => Some(wgpu::BlendState::ALPHA_BLENDING),
                    "additive" => Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    _ => None,
                };
                let compiled = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(&pipeline.name),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some(&pipeline.vertex),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: pipeline.depth.then_some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some(&pipeline.fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                });
                let group = if pipeline.bindings.is_empty() {
                    None
                } else {
                    Some(make_group(
                        &compiled.get_bind_group_layout(0),
                        &pipeline.bindings,
                    ))
                };
                Pipeline::Render(compiled, group)
            });
        }
        if let Some(error) = errors.pop().await {
            bail!("GPU pipeline validation: {error}");
        }
        Ok((
            Self {
                device,
                queue,
                uniform,
                storage,
                pipelines,
                config,
                depth: Mutex::new(None),
            },
            format,
        ))
    }

    #[allow(dead_code)]
    pub(crate) fn upload_storage(&self, name: &str, offset: u64, bytes: &[u8]) -> Result<()> {
        let index = upload::validate(&self.config.buffers, name, offset, bytes.len())?;
        self.queue.write_buffer(&self.storage[index], offset, bytes);
        Ok(())
    }

    pub(crate) fn render(&self, view: &wgpu::TextureView, frame: Frame) {
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&frame));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut first = true;
        let mut depth = self.depth.lock().expect("depth texture lock poisoned");
        if self.config.pipelines.iter().any(|pipeline| pipeline.depth) {
            let width = (frame.resolution[0] as u32).max(1);
            let height = (frame.resolution[1] as u32).max(1);
            if depth
                .as_ref()
                .is_none_or(|(w, h, _)| *w != width || *h != height)
            {
                let view = self
                    .device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("VectorMetal depth"),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Depth32Float,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default());
                *depth = Some((width, height, view));
            }
        }
        let mut first_depth = true;
        for step in &self.config.frame {
            match *step {
                Step::Dispatch { pipeline, groups } => {
                    let Pipeline::Compute(ref pipeline, ref group) = self.pipelines[pipeline]
                    else {
                        unreachable!()
                    };
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(pipeline);
                    if let Some(group) = group {
                        pass.set_bind_group(0, group, &[]);
                    }
                    pass.dispatch_workgroups(groups, 1, 1);
                }
                Step::Draw { pipeline } => {
                    let description = &self.config.pipelines[pipeline];
                    let Pipeline::Render(ref pipeline, ref group) = self.pipelines[pipeline] else {
                        unreachable!()
                    };
                    let depth_attachment = if description.depth {
                        Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &depth
                                .as_ref()
                                .expect("depth-enabled pipeline requires depth texture")
                                .2,
                            depth_ops: Some(wgpu::Operations {
                                load: if first_depth {
                                    wgpu::LoadOp::Clear(1.0)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        })
                    } else {
                        None
                    };
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            resolve_target: None,
                            depth_slice: None,
                            ops: wgpu::Operations {
                                load: if first {
                                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: depth_attachment,
                        ..Default::default()
                    });
                    pass.set_pipeline(pipeline);
                    if let Some(group) = group {
                        pass.set_bind_group(0, group, &[]);
                    }
                    pass.draw(0..description.vertices, 0..description.instances);
                    first = false;
                    if description.depth {
                        first_depth = false;
                    }
                }
            }
        }
        self.queue.submit([encoder.finish()]);
    }
}

struct Host {
    config: Config,
    instance: wgpu::Instance,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    gpu: Option<Gpu>,
    start: Instant,
    previous: Instant,
    pointer: [f32; 2],
    pressed: u32,
    frame: u32,
    frame_limit: Option<u32>,
    error: Option<anyhow::Error>,
}

impl Host {
    fn event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) -> Result<()> {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                    PhysicalKey::Code(KeyCode::KeyF) => {
                        let window = self.window.as_ref().unwrap();
                        window.set_fullscreen(if window.fullscreen().is_some() {
                            None
                        } else {
                            Some(Fullscreen::Borderless(None))
                        });
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let size = self.window.as_ref().unwrap().inner_size();
                self.pointer = [
                    (position.x / f64::from(size.width.max(1))) as f32,
                    (position.y / f64::from(size.height.max(1))) as f32,
                ];
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.pressed = u32::from(state == ElementState::Pressed),
            WindowEvent::Focused(false) => self.pressed = 0,
            WindowEvent::Focused(true) | WindowEvent::Occluded(false) => {
                self.window.as_ref().unwrap().request_redraw();
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                let config = self.surface_config.as_mut().unwrap();
                config.width = size.width;
                config.height = size.height;
                self.surface
                    .as_ref()
                    .unwrap()
                    .configure(&self.gpu.as_ref().unwrap().device, config);
                self.window.as_ref().unwrap().request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let size = self.window.as_ref().unwrap().inner_size();
                if size.width == 0 || size.height == 0 {
                    return Ok(());
                }
                let surface = self.surface.as_ref().unwrap();
                let gpu = self.gpu.as_ref().unwrap();
                let texture = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(texture)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
                    wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                        surface.configure(&gpu.device, self.surface_config.as_ref().unwrap());
                        self.window.as_ref().unwrap().request_redraw();
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Timeout => {
                        eprintln!("GPU surface timeout; retrying frame");
                        self.window.as_ref().unwrap().request_redraw();
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Occluded => {
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Validation => {
                        bail!("GPU surface validation failed")
                    }
                };
                let now = Instant::now();
                gpu.render(
                    &texture.texture.create_view(&Default::default()),
                    Frame {
                        resolution: [size.width as f32, size.height as f32],
                        time: self.start.elapsed().as_secs_f32(),
                        delta: now.duration_since(self.previous).as_secs_f32().min(0.1),
                        pointer: self.pointer,
                        pressed: self.pressed,
                        index: self.frame,
                        scroll: 0.0,
                        scroll_velocity: 0.0,
                    },
                );
                self.previous = now;
                texture.present();
                self.frame += 1;
                if self.frame_limit.is_some_and(|limit| self.frame >= limit) {
                    event_loop.exit();
                } else {
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl ApplicationHandler for Host {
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
            let (gpu, format) = pollster::block_on(Gpu::new(
                &self.instance,
                Some(&surface),
                self.config.clone(),
            ))?;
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
            self.start = Instant::now();
            self.previous = self.start;
            Ok(())
        })();
        if let Err(error) = result {
            self.error = Some(error);
            event_loop.exit();
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Err(error) = self.event(event_loop, event) {
            self.error = Some(error);
            event_loop.exit();
        }
    }
}

async fn capture(config: Config, output: PathBuf, frames: u32) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let width = config.window.width;
    let height = config.window.height;
    let (gpu, format) = Gpu::new(&instance, None, config).await?;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("capture"),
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
    });
    let view = texture.create_view(&Default::default());
    for index in 0..frames {
        gpu.render(
            &view,
            Frame {
                resolution: [width as f32, height as f32],
                time: index as f32 / 60.0,
                delta: 1.0 / 60.0,
                pointer: [0.5, 0.5],
                pressed: 0,
                index,
                scroll: 0.0,
                scroll_velocity: 0.0,
            },
        );
    }
    let pitch = (width * 4 + 255) / 256 * 256;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(pitch) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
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
    let mapped = buffer.slice(..).get_mapped_range();
    let mut image = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)?;
    write!(image, "P6\n{width} {height}\n255\n")?;
    for row in mapped.chunks_exact(pitch as usize) {
        for pixel in row[..width as usize * 4].chunks_exact(4) {
            image.write_all(&pixel[..3])?;
        }
    }
    image.flush()?;
    eprintln!("Captured {} GPU frames to {}", frames, output.display());
    Ok(())
}

#[cfg(not(feature = "guppie-preview"))]
fn main() -> Result<()> {
    let config: Config = serde_json::from_str(include_str!("app.json"))?;
    let mut args = std::env::args().skip(1);
    let mut output = None;
    let mut frames = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--capture" => {
                output = Some(PathBuf::from(
                    args.next().context("--capture requires a PPM path")?,
                ))
            }

            "--frames" => {
                let n: u32 = args
                    .next()
                    .context("--frames requires a positive count")?
                    .parse()?;
                ensure!(n > 0 && n <= 36000, "--frames must be 1..36000");
                frames = Some(n);
            }
            "--help" => {
                println!("GPU app [--frames N] [--capture IMAGE.ppm]\nEsc: quit; F: fullscreen; pointer/left mouse are available to shaders.\nCapture runs offscreen on the GPU at fixed 1/60-second steps (default 1 frame).");
                return Ok(());
            }
            _ => bail!("unknown argument {arg}"),
        }
    }
    if let Some(output) = output {
        return pollster::block_on(capture(config, output, frames.unwrap_or(1)));
    }
    let event_loop = EventLoop::new()?;
    let now = Instant::now();
    let mut host = Host {
        config,
        instance: wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        ))),
        window: None,
        surface: None,
        surface_config: None,
        gpu: None,
        start: now,
        previous: now,
        pointer: [0.5, 0.5],
        pressed: 0,
        frame: 0,
        frame_limit: frames,
        error: None,
    };
    event_loop.run_app(&mut host)?;
    if let Some(error) = host.error {
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_upload_reaches_gpu() -> Result<()> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let config = Config {
            window: config::Window {
                title: "test".into(),
                width: 1,
                height: 1,
            },
            buffers: vec![config::Buffer {
                name: "values".into(),
                count: 1,
                stride: 16,
                fields: vec![("value".into(), "vec4f".into())],
            }],
            shaders: vec![],
            pipelines: vec![],
            frame: vec![],
        };
        let (gpu, _) = pollster::block_on(Gpu::new(&instance, None, config))?;
        let values = [1.0_f32, 2.0, 3.0, 4.0];
        gpu.upload_storage("values", 0, bytemuck::cast_slice(&values))?;
        assert!(gpu.upload_storage("unknown", 0, &[0; 4]).is_err());
        assert!(gpu.upload_storage("values", 12, &[0; 8]).is_err());
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("upload test readback"),
            size: 16,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&gpu.storage[0], 0, &readback, 0, 16);
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv().context("GPU upload readback channel closed")??;
        let mapped = readback.slice(..).get_mapped_range();
        assert_eq!(&*mapped, bytemuck::cast_slice::<f32, u8>(&values));
        Ok(())
    }
}
