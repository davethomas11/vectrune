//! Native SideMap construction for the shared voxel runtime.
//!
//! The Guppie language compiler does not yet expose this component.

use super::shared_record::SharedRecord;
use super::voxel::{VoxelPlayer, VoxelWorld};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SideMapEntry {
    pub voxel: Option<f64>,
    pub center_voxel: Option<f64>,
    pub depth: Option<[f64; 2]>,
    pub model: Option<String>,
    pub y: Option<f64>,
    #[serde(rename = "zOffset")]
    pub z_offset: Option<f64>,
    pub scale: Option<f64>,
    pub angle: Option<f64>,
    pub spawn: Option<bool>,
    pub entity: Option<String>,
    pub role: Option<String>,
    pub barrier: Option<String>,
    pub hazard: Option<String>,
    pub ladder: Option<bool>,
    pub boss_door: Option<bool>,
    pub checkpoint: Option<bool>,
    pub pickup: Option<String>,
    pub hp: Option<f64>,
    pub tag: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SideMap {
    pub width: usize,
    pub height: usize,
    #[serde(rename = "planeY")]
    pub plane_y: Option<f64>,
    #[serde(rename = "depthY")]
    pub depth_y: Option<f64>,
    pub materials: Option<Vec<String>>,
    pub legend: BTreeMap<String, SideMapEntry>,
    pub rows: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SideLevelOptions {
    pub plane_y: Option<f64>,
    pub depth_y: Option<f64>,
    pub margin_z: Option<f64>,
    pub materials: Option<Vec<String>>,
}

#[derive(Debug)]
pub struct SideLevel {
    pub world: VoxelWorld,
    pub width: usize,
    pub height: usize,
    pub plane_y: f64,
    pub spawn: VoxelPlayer,
    pub scenery: Vec<Value>,
    pub entities: Vec<Value>,
    pub barriers: Vec<Value>,
    pub hazards: Vec<Value>,
    pub ladders: Vec<Value>,
    pub boss_doors: Vec<Value>,
    pub checkpoints: Vec<Value>,
    pub pickups: Vec<Value>,
    pub boss: Option<SharedRecord>,
}

pub fn side_level_named(
    maps: &BTreeMap<String, SideMap>,
    foreground: &str,
    background: Option<&str>,
    options: &SideLevelOptions,
) -> Result<SideLevel, String> {
    if foreground.is_empty() {
        return Err("side_level requires a foreground @SideMap name".into());
    }
    let fg = maps
        .get(foreground)
        .ok_or_else(|| format!("Unknown @SideMap/{foreground}"))?;
    let bg = background
        .filter(|name| !name.is_empty())
        .map(|name| {
            maps.get(name)
                .ok_or_else(|| format!("Unknown @SideMap/{name}"))
        })
        .transpose()?;
    side_level(foreground, fg, bg, options)
}

impl SideMap {
    fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.width > 4096
            || self.height == 0
            || self.height > 256
            || self.rows.len() != self.height
            || self
                .rows
                .iter()
                .any(|row| !row.is_ascii() || row.len() != self.width)
        {
            return Err("SideMap requires equally sized ASCII rows within the map limits".into());
        }
        for (symbol, entry) in &self.legend {
            let values = [
                entry.voxel,
                entry.center_voxel,
                entry.y,
                entry.z_offset,
                entry.scale,
                entry.angle,
                entry.hp,
            ];
            if values.into_iter().flatten().any(|value| !value.is_finite())
                || entry
                    .depth
                    .is_some_and(|depth| depth.into_iter().any(|value| !value.is_finite()))
            {
                return Err(format!(
                    "SideMap legend {symbol} requires finite numeric values"
                ));
            }
        }
        Ok(())
    }
}

fn nonempty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

fn scenery(entry: &SideMapEntry, x: f64, default_y: f64, z: f64) -> Value {
    json!({
        "x": x, "y": entry.y.unwrap_or(default_y), "z": z + entry.z_offset.unwrap_or(0.0),
        "model": entry.model.as_deref().unwrap_or(""),
        "scale": entry.scale.unwrap_or(1.0), "angle": entry.angle.unwrap_or(0.0)
    })
}

fn push_scenery(scenery: &mut Vec<Value>, value: Value) -> Result<(), String> {
    if scenery.len() >= 1_000_000 {
        return Err("entity_group needs an array".into());
    }
    scenery.push(value);
    Ok(())
}

/// Build all terrain and record collections from parsed foreground/background maps.
pub fn side_level(
    name: &str,
    foreground: &SideMap,
    background: Option<&SideMap>,
    options: &SideLevelOptions,
) -> Result<SideLevel, String> {
    foreground.validate()?;
    if let Some(background) = background {
        background.validate()?;
    }
    let width = foreground.width;
    let height = foreground.height;
    let plane_y = options.plane_y.or(foreground.plane_y).unwrap_or(7.0);
    let depth_y = options.depth_y.or(foreground.depth_y).unwrap_or(20.0);
    let margin_z = options.margin_z.unwrap_or(4.0);
    if !plane_y.is_finite() {
        return Err("SideMap plane_y must be finite".into());
    }
    let materials = options
        .materials
        .as_ref()
        .or(foreground.materials.as_ref())
        .ok_or_else(|| format!("@SideMap/{name} needs materials = [...]"))?
        .clone();
    for (symbol, entry) in &foreground.legend {
        if let Some(center) = entry.center_voxel {
            if !center.is_finite()
                || center.fract() != 0.0
                || center < 1.0
                || center > materials.len() as f64
                || entry.voxel.unwrap_or(0.0) <= 0.0
                || entry.depth.map_or(4.0, |depth| depth[1]) < 2.0
                || entry.boss_door.unwrap_or(false)
                || nonempty(&entry.barrier).is_some()
                || nonempty(&entry.hazard).is_some()
            {
                return Err(format!("@SideMap/{name} legend {symbol}: center_voxel needs a valid material and a solid span of at least two tiles"));
            }
        }
    }
    let world = VoxelWorld::new(width as f64, depth_y, height as f64 + margin_z, materials)?;
    let mut level = SideLevel {
        world,
        width,
        height,
        plane_y,
        spawn: VoxelPlayer {
            x: 4.5,
            y: plane_y,
            z: 3.0,
            ..VoxelPlayer::default()
        },
        scenery: Vec::new(),
        entities: Vec::new(),
        barriers: Vec::new(),
        hazards: Vec::new(),
        ladders: Vec::new(),
        boss_doors: Vec::new(),
        checkpoints: Vec::new(),
        pickups: Vec::new(),
        boss: None,
    };
    for (row, line) in foreground.rows.iter().enumerate() {
        let z = (height - 1 - row) as f64;
        let mut run: Option<(usize, f64, f64, f64, f64)> = None;
        for (x, byte) in line.bytes().enumerate().chain(std::iter::once((width, 0))) {
            let symbol = (byte as char).to_string();
            let entry = (x < width)
                .then(|| foreground.legend.get(&symbol))
                .flatten();
            let solid = entry.and_then(|entry| {
                let voxel = entry.voxel.unwrap_or(0.0);
                (voxel > 0.0 && !entry.boss_door.unwrap_or(false)).then(|| {
                    let [y, span] = entry
                        .depth
                        .unwrap_or([(plane_y.floor() - 2.0).max(0.0), 4.0]);
                    (voxel, y, span, entry.center_voxel.unwrap_or(0.0))
                })
            });
            if run.as_ref().is_some_and(|(_, voxel, y, span, center)| {
                solid != Some((*voxel, *y, *span, *center))
            }) {
                let (start, voxel, y, span, center) = run.take().unwrap();
                level
                    .world
                    .fill([start as f64, y, z], [(x - start) as f64, span, 1.0], voxel)?;
                if center > 0.0 {
                    level.world.fill(
                        [start as f64, y + ((span - 2.0) / 2.0).floor(), z],
                        [(x - start) as f64, 2.0, 1.0],
                        center,
                    )?;
                }
            }
            if run.is_none() {
                if let Some((voxel, y, span, center)) = solid {
                    run = Some((x, voxel, y, span, center));
                }
            }
            let Some(entry) = entry else { continue };
            let x = x as f64;
            let model = entry.model.as_deref().unwrap_or("");
            let [y_start, y_span] = entry
                .depth
                .unwrap_or([(plane_y.floor() - 2.0).max(0.0), 4.0]);
            if entry.spawn.unwrap_or(false) {
                level.spawn = VoxelPlayer {
                    x: x + 0.5,
                    y: plane_y,
                    z,
                    ..VoxelPlayer::default()
                };
            }
            if let Some(kind) = nonempty(&entry.barrier) {
                level
                    .barriers
                    .push(json!({"x":x,"z":z,"y_start":y_start,"y_span":y_span,
                    "kind":kind,"voxel":entry.voxel.unwrap_or(0.0),"open":false,
                    "model":model,"tag":entry.tag.as_deref().unwrap_or(kind)}));
            }
            if let Some(kind) = nonempty(&entry.hazard) {
                level
                    .hazards
                    .push(json!({"x":x,"z":z,"kind":kind,"frozen":false,"model":model}));
            }
            if entry.ladder.unwrap_or(false) {
                level
                    .ladders
                    .push(json!({"x":x+0.5,"y":entry.y.unwrap_or(plane_y),"z":z}));
                if nonempty(&entry.model).is_some() {
                    push_scenery(&mut level.scenery, scenery(entry, x + 0.5, plane_y, z))?;
                }
            }
            if entry.boss_door.unwrap_or(false) {
                level.boss_doors.push(json!({"x":x,"z":z,"y_start":y_start,"y_span":y_span,"voxel":entry.voxel.unwrap_or(4.0)}));
                if nonempty(&entry.model).is_some() {
                    push_scenery(&mut level.scenery, scenery(entry, x + 0.5, plane_y, z))?;
                }
            }
            if entry.checkpoint.unwrap_or(false) {
                level
                    .checkpoints
                    .push(json!({"x":x+0.5,"y":entry.y.unwrap_or(plane_y),
                    "z":z+entry.z_offset.unwrap_or(0.0),"active":false,"model":model}));
            }
            if let Some(kind) = nonempty(&entry.pickup) {
                let base = z + entry.z_offset.unwrap_or(0.35);
                level
                    .pickups
                    .push(json!({"x":x+0.5,"y":entry.y.unwrap_or(plane_y),
                    "z":base,"base":base,"kind":kind,"model":model,"visible":true}));
            }
            if let Some(kind) = nonempty(&entry.entity) {
                let z = z + entry.z_offset.unwrap_or(0.0);
                let hp = entry.hp.unwrap_or(3.0);
                let item = json!({"x":x+0.5,"y":entry.y.unwrap_or(plane_y),"z":z,
                    "home_x":x+0.5,"home_z":z,"kind":kind,"model":model,
                    "hp":hp,"max_hp":hp,"dir":-1,"cd":20,"alive":true,"visible":true});
                if entry.role.as_deref() == Some("boss") || kind == "boss" {
                    level.boss = Some(SharedRecord::from_json(item)?);
                } else {
                    level.entities.push(item);
                }
            } else if nonempty(&entry.model).is_some()
                && nonempty(&entry.barrier).is_none()
                && nonempty(&entry.hazard).is_none()
                && !entry.ladder.unwrap_or(false)
                && !entry.boss_door.unwrap_or(false)
                && !entry.checkpoint.unwrap_or(false)
                && nonempty(&entry.pickup).is_none()
            {
                push_scenery(&mut level.scenery, scenery(entry, x + 0.5, plane_y, z))?;
            }
        }
    }
    if let Some(background) = background {
        let x_scale = width as f64 / background.width as f64;
        for (row, line) in background.rows.iter().enumerate() {
            let z = (background.height - 1 - row) as f64;
            for (bx, byte) in line.bytes().enumerate() {
                let Some(entry) = background.legend.get(&(byte as char).to_string()) else {
                    continue;
                };
                let wx = (bx as f64 * x_scale).floor();
                if let Some(voxel) = entry.voxel.filter(|&value| value > 0.0) {
                    if !entry.boss_door.unwrap_or(false)
                        && wx < width as f64
                        && z < height as f64 + margin_z
                    {
                        let [y, span] = entry.depth.unwrap_or([0.0, 2.0]);
                        let count = (width as f64 - wx).min((x_scale + 0.5).floor()).max(1.0);
                        level.world.fill([wx, y, z], [count, span, 1.0], voxel)?;
                    }
                }
                if nonempty(&entry.model).is_some() {
                    push_scenery(
                        &mut level.scenery,
                        scenery(
                            entry,
                            (bx as f64 + 0.5) * x_scale,
                            background.plane_y.unwrap_or(2.5),
                            z,
                        ),
                    )?;
                }
            }
        }
    }
    Ok(level)
}
