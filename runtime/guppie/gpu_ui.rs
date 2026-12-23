//! GPU text overlay. Positions and sizes are in physical pixels.
//!
//! The caller owns text, style, glyph data, ordering and redraw timing. This
//! layer never interprets game state or makes application-specific decisions.

use anyhow::{ensure, Result};
use wgpu::util::DeviceExt;

const MAX_GLYPHS: usize = 4096;

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
}

pub struct Text<'a> {
    pub value: &'a str,
    pub position: [f32; 2],
    /// Scale of one pixel in an 8x8 glyph.
    pub scale: f32,
    /// Linear RGBA.
    pub color: [f32; 4],
}

pub type Style<'a> = (&'a str, [f32; 2], f32, [f32; 4]);
pub type PanelStyle<'a> = (&'a str, [f32; 4], [f32; 4]);

pub struct Panel {
    pub rect: [f32; 4],
    pub color: [f32; 4],
}

pub fn layout_panels(
    display: &[(String, String)],
    styles: &[PanelStyle<'_>],
    canvas: [u32; 2],
    viewport: [u32; 2],
) -> Result<Vec<Panel>> {
    ensure!(
        canvas[0] > 0 && canvas[1] > 0 && viewport[0] > 0 && viewport[1] > 0,
        "UI canvas and viewport must be nonzero"
    );
    ensure!(styles.len() <= 1024, "UI supports at most 1024 panels");
    let scale = (viewport[0] as f32 / canvas[0] as f32).min(viewport[1] as f32 / canvas[1] as f32);
    let origin = [
        (viewport[0] as f32 - canvas[0] as f32 * scale) / 2.0,
        (viewport[1] as f32 - canvas[1] as f32 * scale) / 2.0,
    ];
    let mut result = Vec::new();
    for (name, rect, color) in styles {
        ensure!(
            rect.iter().all(|n| n.is_finite()) && rect[2] > 0.0 && rect[3] > 0.0,
            "UI panel rectangle must be finite with positive dimensions"
        );
        ensure!(
            color
                .iter()
                .all(|n| n.is_finite() && (0.0..=1.0).contains(n)),
            "UI panel color components must be in 0..=1"
        );
        let mut matches = display.iter().filter(|(key, _)| key == name);
        let value = &matches
            .next()
            .ok_or_else(|| anyhow::anyhow!("UI panel {name} has no display binding"))?
            .1;
        ensure!(matches.next().is_none(), "duplicate UI binding {name}");
        if !value.is_empty() {
            result.push(Panel {
                rect: [
                    origin[0] + rect[0] * scale,
                    origin[1] + rect[1] * scale,
                    rect[2] * scale,
                    rect[3] * scale,
                ],
                color: *color,
            });
        }
    }
    Ok(result)
}

/// Place application-authored styles in a centered, aspect-preserving canvas.
pub fn layout<'a>(
    display: &'a [(String, String)],
    styles: &[Style<'_>],
    canvas: [u32; 2],
    viewport: [u32; 2],
) -> Result<Vec<Text<'a>>> {
    ensure!(
        canvas[0] > 0 && canvas[1] > 0 && viewport[0] > 0 && viewport[1] > 0,
        "UI canvas and viewport must be nonzero"
    );
    ensure!(
        display.len() == styles.len(),
        "UI display and styles must have the same number of entries"
    );
    let scale = (viewport[0] as f32 / canvas[0] as f32).min(viewport[1] as f32 / canvas[1] as f32);
    let origin = [
        (viewport[0] as f32 - canvas[0] as f32 * scale) / 2.0,
        (viewport[1] as f32 - canvas[1] as f32 * scale) / 2.0,
    ];
    let mut names = std::collections::BTreeSet::new();
    styles
        .iter()
        .map(|(name, position, size, color)| {
            ensure!(names.insert(*name), "duplicate UI style {name}");
            let mut matches = display.iter().filter(|(key, _)| key == name);
            let value = &matches
                .next()
                .ok_or_else(|| anyhow::anyhow!("UI style {name} has no display binding"))?
                .1;
            ensure!(matches.next().is_none(), "duplicate UI binding {name}");
            Ok(Text {
                value,
                position: [
                    origin[0] + position[0] * scale,
                    origin[1] + position[1] * scale,
                ],
                scale: size * scale,
                color: *color,
            })
        })
        .collect()
}

fn vertices(size: [u32; 2], text: &[Text<'_>], glyphs: &[[u8; 8]; 128]) -> Result<Vec<Vertex>> {
    ensure!(size[0] > 0 && size[1] > 0, "UI viewport must be nonzero");
    let mut result = Vec::new();
    let mut count = 0usize;
    for item in text {
        ensure!(
            item.position.iter().all(|n| n.is_finite()),
            "UI position must be finite"
        );
        ensure!(
            item.scale.is_finite() && item.scale > 0.0,
            "UI scale must be greater than zero"
        );
        ensure!(
            item.color
                .iter()
                .all(|n| n.is_finite() && (0.0..=1.0).contains(n)),
            "UI color components must be in 0..=1"
        );
        let mut x = item.position[0];
        let mut y = item.position[1];
        for ch in item.value.chars() {
            if ch == '\n' {
                x = item.position[0];
                y += item.scale * 10.0;
                ensure!(y.is_finite(), "UI text position overflow");
                continue;
            }
            ensure!(
                (32..=126).contains(&(ch as u32)),
                "UI text supports printable ASCII and newlines; unsupported character U+{:04X}",
                ch as u32
            );
            count += 1;
            ensure!(count <= MAX_GLYPHS, "UI text exceeds {MAX_GLYPHS} glyphs");
            let glyph = &glyphs[ch as usize];
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) == 0 {
                        continue;
                    }
                    let left = x + col as f32 * item.scale;
                    let top = y + row as f32 * item.scale;
                    let right = left + item.scale;
                    let bottom = top + item.scale;
                    ensure!(
                        right.is_finite() && bottom.is_finite(),
                        "UI text position overflow"
                    );
                    let point = |px: f32, py: f32| Vertex {
                        position: [
                            px / size[0] as f32 * 2.0 - 1.0,
                            1.0 - py / size[1] as f32 * 2.0,
                        ],
                        color: item.color,
                    };
                    let a = point(left, top);
                    let b = point(right, top);
                    let c = point(left, bottom);
                    let d = point(right, bottom);
                    result.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }
            x += item.scale * 8.0;
            ensure!(x.is_finite(), "UI text position overflow");
        }
    }
    Ok(result)
}

pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
}

impl Renderer {
    pub async fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Result<Self> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Guppie UI"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
}
@vertex fn vertex(@location(0) position: vec2f, @location(1) color: vec4f) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4f(position, 0.0, 1.0);
    output.color = color;
    return output;
}
@fragment fn fragment(input: VertexOutput) -> @location(0) vec4f {
    return input.color;
}
"#
                .into(),
            ),
        });
        const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Guppie UI"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRIBUTES,
                }],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = scope.pop().await {
            anyhow::bail!("GPU UI pipeline validation: {error}");
        }
        Ok(Self { pipeline })
    }

    /// Render over existing content. Errors are returned before any draw is submitted.
    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: [u32; 2],
        text: &[Text<'_>],
        glyphs: &[[u8; 8]; 128],
    ) -> Result<()> {
        self.render_with_panels(device, queue, target, size, &[], text, glyphs)
    }

    pub fn render_with_panels(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: [u32; 2],
        panels: &[Panel],
        text: &[Text<'_>],
        glyphs: &[[u8; 8]; 128],
    ) -> Result<()> {
        let text_vertices = vertices(size, text, glyphs)?;
        ensure!(panels.len() <= 1024, "UI supports at most 1024 panels");
        let mut vertices = Vec::with_capacity(panels.len() * 6 + text_vertices.len());
        for panel in panels {
            let [x, y, width, height] = panel.rect;
            ensure!(
                [x, y, width, height, x + width, y + height]
                    .iter()
                    .all(|n| n.is_finite())
                    && width > 0.0
                    && height > 0.0,
                "invalid UI panel rectangle"
            );
            ensure!(
                panel
                    .color
                    .iter()
                    .all(|n| n.is_finite() && (0.0..=1.0).contains(n)),
                "invalid UI panel color"
            );
            let point = |px: f32, py: f32| Vertex {
                position: [
                    px / size[0] as f32 * 2.0 - 1.0,
                    1.0 - py / size[1] as f32 * 2.0,
                ],
                color: panel.color,
            };
            let (a, b, c, d) = (
                point(x, y),
                point(x + width, y),
                point(x, y + height),
                point(x + width, y + height),
            );
            vertices.extend_from_slice(&[a, c, b, b, c, d]);
        }
        vertices.extend(text_vertices);
        if vertices.is_empty() {
            return Ok(());
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Guppie UI vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Guppie UI overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        queue.submit([encoder.finish()]);
        Ok(())
    }
}

// Keep projection in sync with updateCrawl in web.js. Blank lines consume distance.
pub fn apply_effects<'a>(
    effects: &[String; 3],
    styles: &[Style<'_>],
    items: &mut Vec<Text<'a>>,
    panels: &mut Vec<Panel>,
    canvas: [u32; 2],
    viewport: [u32; 2],
) -> Result<()> {
    let [story, travel, fade] = effects;
    let index = |name: &String| {
        styles
            .iter()
            .position(|s| s.0 == name)
            .ok_or_else(|| anyhow::anyhow!("missing UI effect style {name}"))
    };
    let control = |item: &mut Text| -> Result<f32> {
        let value = item.value.parse::<f32>()?;
        ensure!(value.is_finite(), "UI effect requires a finite number");
        item.value = "";
        Ok(value.clamp(0., 1.))
    };
    if !story.is_empty() {
        let progress = control(&mut items[index(travel)?])?;
        let source = &mut items[index(story)?];
        let text = std::mem::take(&mut source.value);
        let [x, horizon] = source.position;
        let (size, tint) = (source.scale, source.color);
        let zoom =
            (viewport[0] as f32 / canvas[0] as f32).min(viewport[1] as f32 / canvas[1] as f32);
        let bottom = (viewport[1] as f32 + canvas[1] as f32 * zoom) * 0.5;
        let distance = progress * (text.split('\n').count() + 12) as f32;
        for (i, line) in text.split('\n').enumerate() {
            let t = (distance - i as f32) / 13.;
            if line.is_empty() || t <= 0. || t >= 1. {
                continue;
            }
            let factor = 1. / (1. + 1.45 * t);
            let scale = size * factor;
            let mut color = tint;
            color[3] *= (t * 40.).min(1.).min((1. - t) * 4.);
            items.push(Text {
                value: line,
                scale,
                color,
                position: [
                    x - line.len() as f32 * 4. * scale,
                    bottom - (bottom - horizon) * 2.45 * t * factor,
                ],
            });
        }
    }
    if !fade.is_empty() {
        let alpha = control(&mut items[index(fade)?])?;
        if alpha > 0. {
            panels.push(Panel {
                rect: [0., 0., viewport[0] as f32, viewport[1] as f32],
                color: [0., 0., 0., alpha],
            });
            for item in items {
                item.color[3] *= 1. - alpha;
            }
        }
    }
    Ok(())
}

#[test]
fn crawl_projects_rows_and_fades_the_entire_viewport() {
    let names = ["story", "progress", "fade"].map(String::from);
    let styles = [
        ("story", [100., 10.], 2., [1.; 4]),
        ("progress", [0.; 2], 1., [1.; 4]),
        ("fade", [0.; 2], 1., [1.; 4]),
    ];
    let display = [
        ("story".into(), "A\n\nB".into()),
        ("progress".into(), "0.5".into()),
        ("fade".into(), "0.25".into()),
    ];
    let mut items = layout(&display, &styles, [200, 100], [400, 300]).unwrap();
    let mut panels = vec![];
    apply_effects(
        &names,
        &styles,
        &mut items,
        &mut panels,
        [200, 100],
        [400, 300],
    )
    .unwrap();
    assert_eq!(items.len(), 5);
    assert!(items[..3].iter().all(|item| item.value.is_empty()));
    assert!(items[3].scale < items[4].scale);
    assert!(items[3].position[1] < items[4].position[1]);
    assert_eq!(items[3].position[0] + 4. * items[3].scale, 200.);
    assert_eq!(items[3].color[3], 0.75);
    assert_eq!(panels[0].rect, [0., 0., 400., 300.]);
    assert_eq!(panels[0].color[3], 0.25);
}
