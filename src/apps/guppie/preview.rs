//! In-process native presentation for interpreted Guppie scenes.
use super::{
    interpreter::Interpreter,
    native_3d,
    native_bindings::{state_value, Binding},
};
use crate::apps::pixel::native_audio;
use serde_json::Value;
use std::collections::BTreeMap;

#[path = "../../../runtime/guppie/audio.rs"]
mod audio;
#[path = "../../../runtime/guppie/gpu_ui.rs"]
mod gpu_ui;
#[path = "../../../runtime/vectormetal-graphics/main.rs"]
#[allow(unused_imports)]
mod graphics;
#[path = "../../../runtime/guppie/host.rs"]
mod host;
#[path = "../../../runtime/guppie/native.rs"]
mod lifecycle;
#[path = "../../../runtime/guppie/window.rs"]
mod window;

const NATIVE_AUDIO_RUNTIME: &str =
    include_str!("../../../runtime/rune-web/dist/rune-native-audio.js");
const GUPPIE_AUDIO_RUNTIME: &str =
    include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js");

pub struct Game {
    pub interpreter: Interpreter,
    pub bindings: Vec<Binding>,
    pub scene_3d: Option<native_3d::Plan>,
    pub ui: Vec<(String, String)>,
}

impl lifecycle::Game for Game {
    type Error = String;

    fn initialize(&mut self) -> Result<(), String> {
        self.interpreter
            .invoke("initialize", &[])
            .map_err(|e| format!("{e:#}"))
    }

    fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<(), String> {
        self.interpreter.tick(input).map_err(|e| format!("{e:#}"))
    }

    fn command(&mut self, name: &str) -> Result<(), String> {
        self.interpreter
            .invoke(name, &[])
            .map_err(|e| format!("{e:#}"))
    }

    fn drain_audio_events(&mut self) -> Vec<String> {
        self.interpreter.take_audio()
    }
}

impl host::Snapshot for Game {
    fn storage_requirements(&self) -> Vec<(&'static str, u32)> {
        self.scene_3d.as_ref().map_or_else(Vec::new, |scene| {
            let count = scene
                .encode(self.interpreter.state())
                .expect("validated 3D snapshot")
                .len()
                - 1;
            vec![("objects", count as u32)]
        })
    }

    fn draw_counts(&self) -> Vec<(&'static str, u32, u32)> {
        self.scene_3d.as_ref().map_or_else(Vec::new, |scene| {
            let count = scene
                .encode(self.interpreter.state())
                .expect("validated 3D snapshot")
                .len()
                - 1;
            vec![("Models", count as u32 * 36, 1)]
        })
    }
    fn validate(&self) -> Result<(), String> {
        if let Some(scene) = &self.scene_3d {
            scene
                .encode(self.interpreter.state())
                .map_err(|e| format!("{e:#}"))?;
        }
        for binding in &self.bindings {
            binding.encode_writes(self.interpreter.state()).map_err(|e| format!("{e:#}"))?;
        }
        Ok(())
    }

    fn upload<E>(
        &self,
        mut write: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
    ) -> Result<(), host::SnapshotError<E>> {
        if let Some(scene) = &self.scene_3d {
            let writes = scene
                .encode(self.interpreter.state())
                .map_err(|error| host::SnapshotError::Invalid(format!("{error:#}")))?;
            for (name, offset, bytes) in writes {
                write(&name, offset, &bytes).map_err(host::SnapshotError::Upload)?;
            }
            return Ok(());
        }
        let encoded = self
            .bindings
            .iter()
            .map(|binding| {
                binding
                    .encode_writes(self.interpreter.state())
                    .map_err(|error| host::SnapshotError::Invalid(format!("{error:#}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (binding, writes) in self.bindings.iter().zip(encoded) {
            for (offset, bytes) in writes {
                write(&binding.buffer, offset, &bytes).map_err(host::SnapshotError::Upload)?;
            }
        }
        Ok(())
    }
}

impl host::Display for Game {
    fn display(&self) -> Vec<(String, String)> {
        self.ui
            .iter()
            .map(|(name, path)| {
                if let Some(root) = path.strip_suffix(".length") {
                    if let Ok(value) = state_value(self.interpreter.state(), root) {
                        if let Some(items) = value.as_array() {
                            return (name.clone(), items.len().to_string());
                        }
                    }
                }
                let value = state_value(self.interpreter.state(), path)
                    .expect("interpreter validates UI state before rendering");
                let text = match value {
                    Value::String(value) => value.clone(),
                    Value::Number(value) => value
                        .as_f64()
                        .expect("interpreter validates numeric UI state")
                        .to_string(),
                    other => other.to_string(),
                };
                (name.clone(), text)
            })
            .collect()
    }
}

pub fn run(
    config_json: &str,
    game: Game,
    tick_rate: u32,
    keys: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    styles: &[(&str, [f32; 2], f32, [f32; 4])],
    panels: &[(&str, [f32; 4], [f32; 4])],
    glyphs: [[u8; 8]; 128],
    audio: &str,
) -> anyhow::Result<()> {
    let config = serde_json::from_str(config_json)?;
    window::run(
        config,
        game,
        tick_rate,
        keys,
        commands,
        styles.to_vec(),
        panels.to_vec(),
        glyphs,
        audio,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apps::guppie::native_ui, cli::vectormetal::graphics as compiler, rune_parser::parse_rune,
    };
    use host::{Display, Snapshot};

    #[test]
    fn structured_ui_uses_validated_interpreter_state() {
        let doc = parse_rune(
            r#"
@Logic/game
state:
    things = [{"x":2,"name":"crate"}]
action tick(input):
    things[0].x += 0.5
    things[0].name = "moved"
@UI/hud
layout = top
bindings:
    title = things[0].name
    position = things[0].x
styles:
    title = [0, 0, 1, 1, 1, 1, 1]
    position = [0, 1, 1, 1, 1, 1, 1]
"#,
        )
        .unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let section = doc
            .sections
            .iter()
            .find(|section| section.path == ["UI", "hud"])
            .unwrap();
        native_ui::compile(section, &logic).unwrap();
        let mut game = Game {
            interpreter,
            bindings: Vec::new(),
            scene_3d: None,
            ui: vec![
                ("title".into(), "things[0].name".into()),
                ("position".into(), "things[0].x".into()),
            ],
        };
        assert_eq!(
            game.display(),
            [
                ("title".into(), "crate".into()),
                ("position".into(), "2".into())
            ]
        );
        game.interpreter.tick(&BTreeMap::new()).unwrap();
        assert_eq!(
            game.display(),
            [
                ("title".into(), "moved".into()),
                ("position".into(), "2.5".into())
            ]
        );
    }

    #[test]
    fn dynamic_collection_length_updates_ui() {
        let doc = parse_rune(
            r#"
@Scene/demo
logic = game
things = ["items"]
@Logic/game
state:
    items = []
action add():
    items.push({"x":0,"y":0,"model":"red"})
@UI/hud
layout = top
bindings:
    count = items.length
styles:
    count = [0, 0, 1, 1, 1, 1, 1]
"#,
        )
        .unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let ui = doc
            .sections
            .iter()
            .find(|s| s.path == ["UI", "hud"])
            .unwrap();
        native_ui::compile(ui, &logic).unwrap();
        let mut game = Game {
            interpreter,
            bindings: Vec::new(),
            scene_3d: None,
            ui: vec![("count".into(), "items.length".into())],
        };
        assert_eq!(game.display(), [("count".into(), "0".into())]);
        game.interpreter.invoke("add", &[]).unwrap();
        assert_eq!(game.display(), [("count".into(), "1".into())]);
    }

    #[test]
    fn dynamic_collection_binding_uploads_and_clears_slots() {
        let doc = parse_rune(r#"
@Logic/game
state:
    balls = []
action add():
    balls.push({"x":3,"y":4})
action clear():
    balls = []
"#).unwrap();
        let (interpreter, logic) = Interpreter::new(&doc, "game").unwrap();
        let buffers = [super::super::native_bindings::Buffer {
            name: "items".into(), count: 2, stride: 8,
            fields: vec![("position".into(), "vec2f".into())],
        }];
        let bindings = super::super::native_bindings::plan(
            &logic, &buffers, &["items[].position = [balls[].x, balls[].y]".into()]
        ).unwrap();
        let mut game = Game { interpreter, bindings, scene_3d: None, ui: Vec::new() };
        game.interpreter.invoke("add", &[]).unwrap();
        let mut writes = Vec::new();
        game.upload(|name, offset, bytes| {
            writes.push((name.to_owned(), offset, bytes.to_vec()));
            Ok::<(), String>(())
        }).unwrap();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].2, [3.0_f32, 4.0].iter().flat_map(|v| v.to_ne_bytes()).collect::<Vec<_>>());
        assert_eq!(writes[1].2, vec![0; 8]);
        game.interpreter.invoke("clear", &[]).unwrap();
        writes.clear();
        game.upload(|name, offset, bytes| {
            writes.push((name.to_owned(), offset, bytes.to_vec()));
            Ok::<(), String>(())
        }).unwrap();
        assert_eq!(writes[0].2, vec![0; 8]);
        game.interpreter.invoke("add", &[]).unwrap();
        game.interpreter.invoke("add", &[]).unwrap();
        game.interpreter.invoke("add", &[]).unwrap();
        writes.clear();
        assert!(game.upload(|name, offset, bytes| {
            writes.push((name.to_owned(), offset, bytes.to_vec()));
            Ok::<(), String>(())
        }).is_err());
        assert!(writes.is_empty());
    }

    #[test]
    #[ignore = "requires a native GPU"]
    fn interpreted_3d_upload_renders_depth_and_movement() -> anyhow::Result<()> {
        let doc = parse_rune(
            r##"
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
logic = demo
camera = player
things = ["objects", "more"]
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}
    objects = [{"x":2,"y":0,"model":"red"},{"x":4,"y":0,"model":"green"}]
    more = []
action tick(input):
    objects[0].y += 2
action add():
    more.push({"x":2,"y":0,"model":"red"})
action remove():
    delete more[0]
action clear():
    more = []
"##,
        )?;
        let (interpreter, logic) = Interpreter::new(&doc, "demo")?;
        let section = doc
            .sections
            .iter()
            .find(|s| s.path == ["Scene", "demo"])
            .unwrap();
        let scene = native_3d::compile(&doc, section, &logic, [128., 128.])?;
        let config = serde_json::from_value(serde_json::to_value(
            compiler::compile_with_growable_buffers(&scene.shader, &["objects"])?,
        )?)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (mut gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
        let mut game = Game {
            interpreter,
            bindings: Vec::new(),
            scene_3d: Some(scene.plan),
            ui: Vec::new(),
        };
        let mut render = |game: &Game| -> anyhow::Result<Vec<u8>> {
            game.validate().map_err(anyhow::Error::msg)?;
            for (name, count) in game.storage_requirements() {
                gpu.grow_storage(name, count)?;
            }
            game.upload(|name, offset, data| gpu.upload_storage(name, offset, data))?;
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            gpu.render_with_draw_counts(
                &texture.create_view(&Default::default()),
                graphics::Frame {
                    resolution: [128., 128.],
                    time: 0.,
                    delta: 0.,
                    pointer: [0.; 2],
                    pressed: 0,
                    index: 0,
                    scroll: 0.,
                    scroll_velocity: 0.,
                },
                &game.draw_counts(),
            )?;
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 128 * 128 * 4,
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
                        bytes_per_row: Some(512),
                        rows_per_image: Some(128),
                    },
                },
                wgpu::Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
            );
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    tx.send(result).unwrap();
                });
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            Ok(buffer.slice(..).get_mapped_range().to_vec())
        };
        let before = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(
            before[center] > 150 && before[center + 1] < 5,
            "near red must occlude green"
        );
        game.interpreter.tick(&BTreeMap::new())?;
        let after = render(&game)?;
        assert!(
            after[center + 1] > 150 && after[center] < 5,
            "moving red must reveal green"
        );
        game.interpreter.invoke("add", &[])?;
        let added = render(&game)?;
        assert!(
            added[center] > 150 && added[center + 1] < 5,
            "dynamic red must occlude green"
        );
        game.interpreter.invoke("remove", &[])?;
        let removed = render(&game)?;
        assert_eq!(removed, after, "removed dynamic slots must be cleared");
        for _ in 0..40 {
            game.interpreter.invoke("add", &[])?;
        }
        assert_eq!(game.draw_counts(), [("Models", 42 * 36, 1)]);
        let many = render(&game)?;
        assert!(many[center] > 150 && many[center + 1] < 5);
        game.interpreter.invoke("clear", &[])?;
        assert_eq!(
            render(&game)?,
            after,
            "shrinking draw must hide stale instances"
        );
        Ok(())
    }
}
