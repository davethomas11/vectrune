//! Compile state-bound Pixel 3D model instances into a depth-tested GPU scene.

use super::{
    native_bindings::state_value,
    native_logic::{field, CompiledLogic, Type},
    native_models, point_lights,
    voxel::VoxelWorld,
};
use crate::apps::pixel3d::{
    model::{BlockModel, ModelShape},
    raster::Texture,
};
use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

pub struct Scene3d {
    pub shader: String,
    pub bindings: String,
    pub plan: Plan,
}

#[derive(serde::Serialize)]
pub struct Plan {
    camera: String,
    instances: Vec<Instance>,
    dynamic: Vec<String>,
    singles: Vec<String>,
    order: Vec<(u8, usize)>,
    model_ids: BTreeMap<String, usize>,
    model_shadows: BTreeMap<String, f64>,
    model_parts: BTreeMap<String, usize>,
    lights: Option<(String, Type)>,
    voxel_world: Option<String>,
    texture_ids: BTreeMap<String, u32>,
    glass: bool,
    sky: Option<(usize, BTreeMap<String, usize>, bool)>,
    enhanced_lighting: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    game_model_ranges: BTreeMap<String, [u32; 2]>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    game_model_vertices_b64: String,
    #[serde(skip)]
    game_model_vertex_bytes: Vec<u8>,
    #[serde(skip)]
    game_meshes_uploaded: std::cell::Cell<bool>,
}

#[derive(serde::Serialize)]
struct Instance {
    path: String,
    model: String,
    id: usize,
}

fn compile_voxel_textures(doc: &RuneDocument) -> Result<BTreeMap<String, Texture>> {
    let sections = doc
        .sections
        .iter()
        .filter(|section| {
            section
                .path
                .first()
                .is_some_and(|kind| matches!(kind.as_str(), "Palette" | "Texture"))
        })
        .cloned()
        .collect();
    let assets = crate::apps::pixel3d::compile_assets(&RuneDocument::new(sections))?;
    let textures = assets["textures"]
        .as_object()
        .context("missing compiled textures")?;
    textures
        .iter()
        .map(|(name, value)| {
            let texture = serde_json::from_value(value.clone())
                .with_context(|| format!("invalid voxel material texture {name}"))?;
            Ok((name.clone(), texture))
        })
        .collect()
}

fn voxel_snapshot(value: &Json) -> Result<VoxelWorld> {
    let number = |name: &str| {
        value
            .get(name)
            .and_then(Json::as_f64)
            .with_context(|| format!("Voxel snapshot needs numeric {name}"))
    };
    let materials = value
        .get("materials")
        .and_then(Json::as_array)
        .context("Voxel snapshot needs material names")?
        .iter()
        .map(|material| {
            material
                .as_str()
                .map(str::to_owned)
                .context("Voxel material names must be strings")
        })
        .collect::<Result<Vec<_>>>()?;
    let (width, height, depth) = (number("width")?, number("height")?, number("depth")?);
    if let Some(chunks) = value.get("chunks").and_then(Json::as_object) {
        let chunks = chunks
            .iter()
            .map(|(id, cells)| {
                let id = id.parse::<usize>().context("Invalid voxel chunk index")?;
                let values = cells
                    .as_array()
                    .filter(|cells| cells.len() == 64)
                    .context("Voxel chunks must contain 64 cells")?;
                let mut parsed = [0; 64];
                for (target, value) in parsed.iter_mut().zip(values) {
                    *target = value
                        .as_u64()
                        .filter(|value| *value <= u64::from(u16::MAX))
                        .context("Invalid voxel block ID")? as u16;
                }
                Ok((id, parsed))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        return VoxelWorld::from_chunks(width, height, depth, materials, chunks)
            .map_err(anyhow::Error::msg);
    }
    let cells = value
        .get("cells")
        .and_then(Json::as_array)
        .context("Voxel snapshot needs cells or chunks")?
        .iter()
        .map(|cell| {
            cell.as_u64()
                .filter(|block| *block <= u64::from(u16::MAX))
                .map(|block| block as u16)
                .context("Invalid voxel block ID")
        })
        .collect::<Result<Vec<_>>>()?;
    VoxelWorld::from_cells(width, height, depth, materials, cells).map_err(anyhow::Error::msg)
}

fn voxel_texture_shader(
    textures: &BTreeMap<String, Texture>,
) -> Result<(String, BTreeMap<String, u32>)> {
    ensure!(
        !textures.is_empty(),
        "voxel terrain requires @Texture material assets"
    );
    ensure!(
        textures.len() <= 256,
        "voxel terrain supports at most 256 textures"
    );
    let mut ids = BTreeMap::new();
    let mut functions = String::new();
    for (index, (name, texture)) in textures.iter().enumerate() {
        ensure!(
            texture.width > 0
                && texture.width == texture.height
                && texture.width.is_power_of_two()
                && texture.width <= 256
                && texture.pixels.len() == texture.width * texture.height,
            "invalid voxel material texture {name}"
        );
        ids.insert(name.clone(), index as u32);
        let pixels = texture
            .pixels
            .iter()
            .map(|pixel| format!("0x{pixel:08x}u"))
            .collect::<Vec<_>>()
            .join(", ");
        functions.push_str(&format!(
            "    case {index}u: {{ let pixels = array<u32, {}>({pixels}); let x = u32(floor(fract(uv.x) * {}.0)) & {}u; let y = u32(floor(fract(uv.y) * {}.0)) & {}u; let pixel = pixels[y * {}u + x]; return vec3f(f32(pixel & 255u), f32((pixel >> 8u) & 255u), f32((pixel >> 16u) & 255u)) / 255.0; }}\n",
            texture.pixels.len(),
            texture.width,
            texture.width - 1,
            texture.height,
            texture.height - 1,
            texture.width
        ));
    }
    Ok((
        format!(
            "fn terrain_texture(id: u32, uv: vec2f) -> vec3f {{ switch id {{\n{functions}    default: {{ return vec3f(1.0, 0.0, 1.0); }}\n}} }}\n"
        ),
        ids,
    ))
}

fn voxel_trace_shader() -> &'static str {
    r#"
fn terrain_block(cell: vec3i) -> u32 {
    let header = terrain_data[0].data;
    let dimensions = vec3i(header.xyz);
    if any(cell < vec3i(0)) || any(cell >= dimensions) { return 0u; }
    let chunks_x = (header.x + 3u) / 4u;
    let chunks_y = (header.y + 3u) / 4u;
    let chunk_id = (u32(cell.z) / 4u * chunks_y + u32(cell.y) / 4u) * chunks_x + u32(cell.x) / 4u;
    var low = 0u;
    var high = header.w;
    while low < high {
        let middle = low + (high - low) / 2u;
        let id = terrain_data[2u + middle * 9u].data.x;
        if id < chunk_id { low = middle + 1u; } else { high = middle; }
    }
    if low >= header.w || terrain_data[2u + low * 9u].data.x != chunk_id { return 0u; }
    let local = (u32(cell.z) % 4u * 4u + u32(cell.y) % 4u) * 4u + u32(cell.x) % 4u;
    let packed = terrain_data[3u + low * 9u + local / 8u].data[(local % 8u) / 2u];
    return (packed >> ((local % 2u) * 16u)) & 65535u;
}

fn terrain_trace(origin: vec3f, ray: vec3f) -> vec3f {
    let header = terrain_data[0].data;
    let dimensions = vec3f(header.xyz);
    if any(dimensions <= vec3f(0.0)) || header.w == 0u { return vec3f(-1.0, 0.0, 0.0); }
    var enter = -1e30;
    var exit = 1e30;
    var entering_face = 2u;
    for (var axis = 0u; axis < 3u; axis++) {
        if abs(ray[axis]) < 1e-12 {
            if origin[axis] < 0.0 || origin[axis] >= dimensions[axis] { return vec3f(-1.0, 0.0, 0.0); }
        } else {
            let first = (0.0 - origin[axis]) / ray[axis];
            let second = (dimensions[axis] - origin[axis]) / ray[axis];
            let near = min(first, second);
            let far = max(first, second);
            if near > enter { enter = near; entering_face = axis; }
            exit = min(exit, far);
        }
    }
    let distance = max(enter, 0.001);
    if exit < distance { return vec3f(-1.0, 0.0, 0.0); }
    var cell = vec3i(floor(origin + ray * distance));
    if any(cell < vec3i(0)) || any(cell >= vec3i(header.xyz)) { return vec3f(-1.0, 0.0, 0.0); }
    var step = vec3i(1, 1, 1);
    for (var axis = 0u; axis < 3u; axis++) { if ray[axis] < 0.0 { step[axis] = -1; } }
    var next = array<f32, 3>(1e30, 1e30, 1e30);
    var delta = array<f32, 3>(1e30, 1e30, 1e30);
    for (var axis = 0u; axis < 3u; axis++) {
        if abs(ray[axis]) >= 1e-12 {
            let boundary = f32(cell[axis] + select(0, 1, ray[axis] > 0.0));
            next[axis] = distance + (boundary - (origin[axis] + ray[axis] * distance)) / ray[axis];
            delta[axis] = abs(1.0 / ray[axis]);
        }
    }
    var face = entering_face;
    var traveled = distance;
    for (var iteration = 0u; iteration < 16384u; iteration++) {
        if traveled > exit { break; }
        let block = terrain_block(cell);
        if block != 0u { return vec3f(traveled, f32(block), f32(face)); }
        var axis = 0u;
        if next[1] < next[axis] { axis = 1u; }
        if next[2] < next[axis] { axis = 2u; }
        traveled = next[axis];
        next[axis] += delta[axis];
        cell[axis] += step[axis];
        face = axis;
        if any(cell < vec3i(0)) || any(cell >= vec3i(header.xyz)) { break; }
    }
    return vec3f(-1.0, 0.0, 0.0);
}
"#
}

fn indent_shader_code(source: &str) -> String {
    source.lines().map(|line| format!("    {line}\n")).collect()
}

fn sky_shader(
    skies: &BTreeMap<String, Option<crate::apps::pixel3d::raster::Sky>>,
    ids: &BTreeMap<String, usize>,
    size: [f64; 2],
    fov_scale: f64,
) -> String {
    let rgb = |value: u32| {
        format!("vec3f({}.0, {}.0, {}.0) / 255.0",
            value & 255, (value >> 8) & 255, (value >> 16) & 255)
    };
    let cases = ids.iter().map(|(name, id)| {
        let sky = skies[name].as_ref().expect("sky IDs contain only sky maps");
        format!(
            "        case {id}u: {{ seed = {}u; horizon = {}; zenith = {}; cloud = {}; below = {}; has_below = {}; speed = {:?}; wave_amount = {:?}; glow = {:?}; }}\n",
            sky.seed, rgb(sky.horizon), rgb(sky.zenith), rgb(sky.cloud),
            rgb(sky.below.unwrap_or(sky.horizon)), sky.below.is_some(), sky.speed, sky.cloud_wave, sky.cloud_glow
        )
    }).collect::<String>();
    format!(r#"
@Shader/Sky
code:
    fn sky_noise(x: i32, y: i32, salt: u32) -> f32 {{
        var n = bitcast<u32>(x) * 374761393u + bitcast<u32>(y) * 668265263u + salt;
        n = (n ^ (n >> 13u)) * 1274126177u;
        return f32(n ^ (n >> 16u)) / 4294967295.0;
    }}
    fn sky_density(p: vec2f, salt: u32, mask: i32) -> f32 {{
        let cell = vec2i(floor(p));
        let f = fract(p);
        let s = f * f * (vec2f(3.0) - 2.0 * f);
        let x = cell.x & mask;
        let xx = (cell.x + 1) & mask;
        let a = mix(sky_noise(x, cell.y, salt), sky_noise(xx, cell.y, salt), s.x);
        let b = mix(sky_noise(x, cell.y + 1, salt), sky_noise(xx, cell.y + 1, salt), s.x);
        return clamp((mix(a, b, s.y) - 0.5) * 4.0, 0.0, 1.0);
    }}
    fn sky_mix(a: vec3f, b: vec3f, t: f32) -> vec3f {{
        return floor(mix(a, b, t) * 255.0) / 255.0;
    }}
    @vertex
    fn sky_vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {{
        let corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
            vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
        return vec4f(corners[vertex], 0.0, 1.0);
    }}
    @fragment
    fn sky_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {{
        var seed = 0u; var horizon = vec3f(0.0); var zenith = vec3f(0.0);
        var cloud = vec3f(0.0); var below = vec3f(0.0); var has_below = false;
        var speed = 0.0; var wave_amount = 0.0; var glow = 0.0;
        switch u32(camera[0].settings.y) {{
{cases}            default: {{}}
        }}
        let angle = radians(camera[0].position.w);
        let pitch = radians(camera[0].settings.x);
        let aspect = frame.resolution.x * {height:?} / (frame.resolution.y * {width:?});
        let cx = (2.0 * (position.x - 0.5) / frame.resolution.x - 1.0) * aspect;
        let v = (floor(frame.resolution.y / 2.0) - position.y) / frame.resolution.y;
        let direction = vec2f(cos(angle) * cos(pitch) - sin(angle) * {fov_scale:?} * cx - cos(angle) * sin(pitch) * v,
            sin(angle) * cos(pitch) + cos(angle) * {fov_scale:?} * cx - sin(angle) * sin(pitch) * v);
        let altitude = clamp(sin(pitch) + cos(pitch) * v, -1.0, 1.0);
        let longitude = atan2(direction.y, direction.x);
        let u = longitude * (64.0 / 6.28318530718);
        let drift = frame.time * speed;
        var color = horizon;
        if altitude < 0.0 && has_below {{
            let depth = -altitude;
            let gradient = sky_mix(horizon, below, floor(sqrt(depth) * 32.0) / 32.0);
            let far = sky_density(vec2f(u + drift * 0.35, depth * 23.0), seed, 63);
            let near = sky_density(vec2f(u / 2.0 + drift, depth * 14.0 + 13.0), seed + 719u, 31);
            color = sky_mix(gradient, cloud, (far * 0.18 + near * 0.42) * min(1.0, depth * 7.0));
        }} else if altitude > 0.0 {{
            let wave = wave_amount * sin(longitude * 3.0 + frame.time * 0.35);
            let density = sky_density(vec2f(u + drift, altitude * 12.0 + wave), seed, 63);
            let fade = min(1.0, altitude * 5.0);
            let gradient = sky_mix(horizon, zenith, floor(altitude * 16.0) / 16.0);
            color = sky_mix(gradient, cloud, density * fade);
            if glow > 0.0 {{ color = sky_mix(color, vec3f(1.0), glow * density * density * fade * 0.5); }}
        }}
        let linear = select(pow((color + vec3f(0.055)) / 1.055, vec3f(2.4)), color / 12.92, color <= vec3f(0.04045));
        return vec4f(linear, 1.0);
    }}
@Pipeline/Sky
shader = Sky
vertex = sky_vs
fragment = sky_fs
vertices = 6
"#, height = size[1], width = size[0])
}

impl Plan {
    /// Validate a snapshot before returning any GPU writes.
    pub fn encode(&self, state: &Json) -> Result<Vec<(String, u64, Vec<u8>)>> {
        fn number(object: &Json, name: &str, default: Option<f64>) -> Result<f64> {
            match object.get(name) {
                Some(value) => value.as_f64().with_context(|| format!("invalid {name}")),
                None => default.with_context(|| format!("missing {name}")),
            }
        }
        fn bytes<const N: usize>(values: [f64; N]) -> Vec<u8> {
            values
                .into_iter()
                .flat_map(|value| (value as f32).to_ne_bytes())
                .collect()
        }
        fn object(item: &Json, path: &str, id: usize, shadow: f64) -> Result<Vec<u8>> {
            let values = [
                number(item, "x", None)?,
                number(item, "y", None)?,
                number(item, "z", Some(0.0))?,
                number(item, "angle", Some(0.0))?,
                number(item, "pitch", Some(0.0))?,
                number(item, "scale", Some(1.0))?,
            ];
            ensure!(
                values.iter().all(|n| n.is_finite() && n.abs() <= 1e6)
                    && values[5] > 0.0
                    && values[5] as f32 != 0.0,
                "invalid {path} transform"
            );
            let visible = match item.get("visible") {
                Some(value) => value.as_bool().context("invalid visible")?,
                None => true,
            };
            let dissolve = number(item, "dissolve", Some(0.0))?;
            ensure!(
                dissolve.is_finite() && (0.0..=1.0).contains(&dissolve),
                "invalid {path} dissolve"
            );
            Ok(bytes([
                values[0],
                values[1],
                values[2],
                values[3],
                values[4],
                values[5],
                if visible { 1.0 } else { 0.0 },
                id as f64,
                dissolve,
                shadow,
                0.0,
                0.0,
            ]))
        }
        let camera = state_value(state, &self.camera)?;
        ensure!(
            !(camera.get("height").is_some() && camera.get("z").is_some()),
            "3D camera cannot declare both height and z"
        );
        let camera_height = match camera.get("height").or_else(|| camera.get("z")) {
            Some(value) => value.as_f64().context("invalid camera height")?,
            None => 0.5,
        };
        ensure!(camera_height.is_finite(), "invalid 3D camera height");
        let camera_values = [
            number(camera, "x", None)?,
            number(camera, "y", None)?,
            camera_height,
            number(camera, "angle", None)?,
            number(camera, "pitch", Some(0.0))?,
        ];
        ensure!(
            camera_values
                .iter()
                .all(|n| n.is_finite() && n.abs() <= 1e6)
                && camera_values[2] > 0.0
                && camera_values[4].abs() <= 85.0,
            "invalid 3D camera"
        );
        let voxel = self
            .voxel_world
            .as_ref()
            .map(|path| state_value(state, path))
            .transpose()?
            .filter(|value| !value.is_null())
            .map(voxel_snapshot)
            .transpose()
            .map_err(anyhow::Error::msg)?;
        let voxel_dimensions = voxel
            .as_ref()
            .map(|world| world.dimensions())
            .unwrap_or([0; 3]);
        let sky_id = if let Some((default, ids, dynamic)) = &self.sky {
            if *dynamic {
                let name = state_value(state, "level_map")?
                    .as_str()
                    .context("level_map must be a string")?;
                *ids.get(name).with_context(|| format!("unknown sky map {name}"))?
            } else {
                *default
            }
        } else {
            voxel_dimensions[0] as usize
        };
        let mut terrain_records = voxel
            .as_ref()
            .map(|world| world.render_buffer(&self.texture_ids))
            .transpose()
            .map_err(anyhow::Error::msg)?
            .unwrap_or_else(|| vec![[0; 4]; 2]);
        let mut writes = vec![(
            "camera".to_owned(),
            0,
            bytes([
                camera_values[0],
                camera_values[1],
                camera_values[2],
                camera_values[3],
                camera_values[4],
                sky_id as f64,
                voxel_dimensions[1] as f64,
                voxel_dimensions[2] as f64,
            ]),
        )];
        if let Some((path, color_type)) = &self.lights {
            let lights = state_value(state, path)?
                .as_array()
                .with_context(|| format!("{path} must be an array"))?;
            ensure!(
                lights.len() <= point_lights::LIMIT,
                "3D lights needs an array of up to 8 point lights"
            );
            for index in 0..point_lights::LIMIT {
                let values = if let Some(light) = lights.get(index) {
                    let color = light.get("color").context("missing color")?;
                    let rgb = match color_type {
                        Type::String => {
                            point_lights::color_string(color.as_str().context("invalid color")?)
                        }
                        Type::Number => {
                            point_lights::color_number(color.as_f64().context("invalid color")?)
                        }
                        _ => unreachable!("light color schema validated during compilation"),
                    };
                    let rgb = rgb.map_err(anyhow::Error::msg)?;
                    point_lights::pack(
                        number(light, "x", None)?,
                        number(light, "y", None)?,
                        number(light, "z", None)?,
                        number(light, "radius", None)?,
                        number(light, "intensity", None)?,
                        rgb,
                    )
                    .map_err(anyhow::Error::msg)?
                } else {
                    [0.0; 8]
                };
                writes.push(("lights".into(), index as u64 * 32, bytes(values)));
            }
        }
        let mut total_parts = 0usize;
        let mut slot = 0usize;
        let mut mesh_draws: Vec<[f32; 4]> = Vec::new();
        let mut mesh_total_verts: u32 = 0;
        let mut push_mesh_draw = |model_name: &str, obj_slot: usize| {
            if let Some(&[v_start, v_count]) = self.game_model_ranges.get(model_name) {
                if v_count > 0 {
                    mesh_total_verts = mesh_total_verts.saturating_add(v_count);
                    mesh_draws.push([
                        obj_slot as f32,
                        v_start as f32,
                        mesh_total_verts as f32,
                        0.0,
                    ]);
                }
            }
        };
        for &(kind, index) in &self.order {
            if kind == 2 {
                let path = &self.singles[index];
                let item = state_value(state, path)?;
                if item.is_null() {
                    ensure!(slot < 1024, "3D scene supports at most 1024 instances");
                    writes.push(("objects".to_owned(), slot as u64 * 48, bytes([0.0; 12])));
                    slot += 1;
                    continue;
                }
                ensure!(item.is_object(), "{path} must be a model record");
                let visible = match item.get("visible") {
                    Some(value) => value.as_bool().context("invalid visible")?,
                    None => true,
                };
                let data = if visible {
                    let model = item.get("model").and_then(Json::as_str)
                        .context("visible model instance requires model")?;
                    let id = self.model_ids.get(model)
                        .with_context(|| format!("unknown model {model}"))?;
                    total_parts += self.model_parts[model];
                    push_mesh_draw(model, slot);
                    object(item, path, *id, self.model_shadows.get(model).copied().unwrap_or(0.0))?
                } else {
                    bytes([0.0; 12])
                };
                ensure!(slot < 1024, "3D scene supports at most 1024 instances");
                ensure!(total_parts <= 8192, "3D scene supports at most 8192 model blocks");
                writes.push(("objects".to_owned(), slot as u64 * 48, data));
                slot += 1;
                continue;
            }
            if kind == 1 {
                let path = &self.dynamic[index];
                let items = state_value(state, path)?
                    .as_array()
                    .with_context(|| format!("{path} must be an array"))?;
                for item in items {
                    let model = item
                        .get("model")
                        .and_then(Json::as_str)
                        .context("invalid model")?;
                    let id = self
                        .model_ids
                        .get(model)
                        .with_context(|| format!("unknown model {model}"))?;
                    let shadow = self.model_shadows.get(model).copied().unwrap_or(0.0);
                    let visible = item.get("visible").and_then(Json::as_bool).unwrap_or(true);
                    total_parts += self.model_parts[model];
                    ensure!(slot < 1024, "3D scene supports at most 1024 instances");
                    ensure!(
                        total_parts <= 8192,
                        "3D scene supports at most 8192 model blocks"
                    );
                    if visible {
                        push_mesh_draw(model, slot);
                    }
                    writes.push((
                        "objects".to_owned(),
                        slot as u64 * 48,
                        object(item, path, *id, shadow)?,
                    ));
                    slot += 1;
                }
                continue;
            }
            let instance = &self.instances[index];
            let item = state_value(state, &instance.path)?;
            ensure!(
                item.get("model").and_then(Json::as_str) == Some(instance.model.as_str()),
                "{}.model cannot change in this profile",
                instance.path
            );
            let visible = item.get("visible").and_then(Json::as_bool).unwrap_or(true);
            if visible {
                push_mesh_draw(&instance.model, slot);
            }
            writes.push((
                "objects".to_owned(),
                slot as u64 * 48,
                object(
                    item,
                    &instance.path,
                    instance.id,
                    self.model_shadows
                        .get(&instance.model)
                        .copied()
                        .unwrap_or(0.0),
                )?,
            ));
            slot += 1;
            total_parts += self.model_parts[&instance.model];
            ensure!(slot <= 1024, "3D scene supports at most 1024 instances");
            ensure!(
                total_parts <= 8192,
                "3D scene supports at most 8192 model blocks"
            );
        }
        writes[0].2[28..32].copy_from_slice(&(slot as f32).to_ne_bytes());
        if !self.game_model_ranges.is_empty() {
            let mut draw_bytes = Vec::with_capacity((1 + mesh_draws.len()) * 16);
            for v in [mesh_draws.len() as f32, mesh_total_verts as f32, 0.0, 0.0] {
                draw_bytes.extend_from_slice(&v.to_ne_bytes());
            }
            for entry in &mesh_draws {
                for v in entry {
                    draw_bytes.extend_from_slice(&v.to_ne_bytes());
                }
            }
            writes.push(("game_meshes".to_owned(), 0, draw_bytes));
            if !self.game_model_vertex_bytes.is_empty() && !self.game_meshes_uploaded.get() {
                self.game_meshes_uploaded.set(true);
                writes.push((
                    "game_meshes".to_owned(),
                    1025 * 16,
                    self.game_model_vertex_bytes.clone(),
                ));
            }
        }
        if self.voxel_world.is_some() {
            terrain_records[1][1] = slot as u32;
            writes.extend(
                terrain_records
                    .into_iter()
                    .enumerate()
                    .map(|(index, record)| {
                        (
                            "terrain_data".to_owned(),
                            index as u64 * 16,
                            record.into_iter().flat_map(u32::to_ne_bytes).collect(),
                        )
                    }),
            );
        }
        Ok(writes)
    }

    pub fn render_requirements(
        &self,
        state: &Json,
    ) -> Result<(Vec<(&'static str, u32)>, Vec<(&'static str, u32, u32)>)> {
        let writes = self.encode(state)?;
        Ok(self.requirements_for_writes(&writes))
    }

    pub(crate) fn requirements_for_writes(
        &self,
        writes: &[(String, u64, Vec<u8>)],
    ) -> (Vec<(&'static str, u32)>, Vec<(&'static str, u32, u32)>) {
        let count = writes.iter().filter(|(name, _, _)| name == "objects").count() as u32;
        let mut storage = vec![("objects", count)];
        let mut draws = vec![("Models", count * 36, 1)];
        if self.enhanced_lighting {
            draws.push(("Emission", count * 36, 1));
        }
        if self.voxel_world.is_some() {
            let terrain = writes.iter().filter(|(name, _, _)| name == "terrain_data").count();
            storage.push(("terrain_data", terrain as u32));
            draws.push(("Terrain", 6, 1));
        }
        if self.glass {
            draws.push(("Glass", 6, 1));
        }
        if self.sky.is_some() {
            draws.push(("Sky", 6, 1));
        }
        if !self.game_model_ranges.is_empty() {
            let total_verts = writes
                .iter()
                .find(|(name, offset, _)| name == "game_meshes" && *offset == 0)
                .and_then(|(_, _, data)| {
                    if data.len() >= 8 {
                        Some(f32::from_ne_bytes([data[4], data[5], data[6], data[7]]) as u32)
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            draws.push(("GameModels", total_verts.max(3), 1));
        }
        (storage, draws)
    }
}

fn resolve<'a>(logic: &'a CompiledLogic, path: &str) -> Result<&'a Json> {
    let mut parts = path.split('.');
    let first = parts.next().context("empty state path")?;
    let mut value = logic
        .structured
        .get(first)
        .with_context(|| format!("unknown structured state {path}"))?;
    for part in parts {
        value = value
            .get(part)
            .with_context(|| format!("unknown state path {path}"))?;
    }
    Ok(value)
}

fn property(
    logic: &CompiledLogic,
    base: &str,
    object: &Json,
    name: &str,
    ty: Type,
    default: Option<&str>,
) -> Result<String> {
    let path = format!("{base}.{name}");
    if object.get(name).is_some() {
        ensure!(
            logic.state.get(&path) == Some(&ty),
            "{path} has invalid type"
        );
        Ok(logic.state_field(&path))
    } else {
        default
            .map(str::to_owned)
            .with_context(|| format!("{path} is required"))
    }
}

fn singleton_property(logic: &CompiledLogic, base: &str, name: &str, ty: Type, default: &str) -> Result<String> {
    let path = format!("{base}.{name}");
    let value = logic.state_field(&path);
    match (logic.state.get(&path), ty) {
        (Some(actual), expected) if *actual == expected => Ok(value),
        (Some(Type::OptionalNumber), Type::Number) | (Some(Type::OptionalBool), Type::Bool) =>
            Ok(format!("{value}.unwrap_or({default})")),
        (None, _) => Ok(default.to_owned()),
        _ => bail!("{path} has invalid type"),
    }
}

fn register_model(
    name: &str,
    model: &BlockModel,
    meshes: &BTreeMap<String, Vec<native_models::MeshTriangle>>,
    ids: &mut BTreeMap<String, usize>,
    blocks: &mut String,
    triangles_code: &mut String,
    bounds: &mut String,
    count: &mut usize,
) -> Result<usize> {
    if let Some(id) = ids.get(name) {
        return Ok(*id);
    }
    let id = ids.len();
    let start = *count;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for block in &model.blocks {
        for axis in 0..3 {
            let origin = block.from[axis] as f32;
            let extent = block.size[axis] as f32;
            ensure!(
                origin.is_finite()
                    && extent.is_finite()
                    && extent > 0.0
                    && origin + extent > origin,
                "model {name} has geometry too small for 32-bit GPU coordinates"
            );
            min[axis] = min[axis].min(block.from[axis]);
            max[axis] = max[axis].max(block.from[axis] + block.size[axis]);
        }
        let [x, y, z] = block.from;
        let [a, b, c] = block.size;
        let red = (block.color & 255) as f64 / 255.0;
        let green = ((block.color >> 8) & 255) as f64 / 255.0;
        let blue = ((block.color >> 16) & 255) as f64 / 255.0;
        let shape = match block.shape {
            ModelShape::Box => 0,
            ModelShape::Sphere => 1,
            ModelShape::Cylinder => 2,
            ModelShape::Ramp => 3,
        };
        blocks.push_str(&format!("    case {count}u: {{ origin = vec3f({x:?}, {y:?}, {z:?}); extent = vec3f({a:?}, {b:?}, {c:?}); color = vec3f({red:?}, {green:?}, {blue:?}); shape = {shape}u; emissive = {}; }}\n", block.emissive));
        *count += 1;
    }
    if let Some(triangles) = meshes.get(name) {
        for triangle in triangles {
            for point in triangle.vertices {
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
            let [a, b, c] = triangle.vertices;
            let [red, green, blue] = triangle.color.map(|n| n as f64 / 255.0);
            blocks.push_str(&format!("    case {count}u: {{ shape = 4u; }}\n"));
            triangles_code.push_str(&format!(
                "    case {count}u: {{ data.a = vec3f({:?}, {:?}, {:?}); data.b = vec3f({:?}, {:?}, {:?}); data.c = vec3f({:?}, {:?}, {:?}); data.color = vec3f({red:?}, {green:?}, {blue:?}); data.emissive = {}; }}\n",
                a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], triangle.emissive
            ));
            *count += 1;
        }
    }
    if start == *count {
        bounds.push_str(&format!(
            "    case {id}u: {{ origin = vec3f(0.0); extent = vec3f(0.0); start = {start}u; end = {start}u; }}\n"
        ));
        ids.insert(name.to_owned(), id);
        return Ok(id);
    }
    for axis in 0..3 {
        if max[axis] == min[axis] {
            min[axis] -= 0.0001;
            max[axis] += 0.0001;
        }
    }
    let [x, y, z] = min;
    let [a, b, c] = std::array::from_fn::<_, 3, _>(|axis| max[axis] - min[axis]);
    bounds.push_str(&format!("    case {id}u: {{ origin = vec3f({x:?}, {y:?}, {z:?}); extent = vec3f({a:?}, {b:?}, {c:?}); start = {start}u; end = {count}u; }}\n"));
    ids.insert(name.to_owned(), id);
    Ok(id)
}

pub fn compile(
    doc: &RuneDocument,
    scene: &Section,
    logic: &CompiledLogic,
    size: [f64; 2],
) -> Result<Scene3d> {
    let enhanced_lighting = match scene.kv.get("enhanced_lighting") {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => bail!("3D enhanced_lighting must be a boolean"),
    };
    let voxel_world = scene
        .kv
        .get("world")
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .context("3D world must name voxel-world state")
        })
        .transpose()?;
    let (voxel_textures, texture_ids) = if voxel_world.is_some() {
        let textures = compile_voxel_textures(doc)?;
        voxel_texture_shader(&textures)?
    } else {
        (String::new(), BTreeMap::new())
    };
    let voxel_textures = indent_shader_code(&voxel_textures);
    let voxel_trace = if voxel_world.is_some() {
        indent_shader_code(voxel_trace_shader())
    } else {
        String::new()
    };
    if let Some(path) = &voxel_world {
        ensure!(
            logic.state.get(path) == Some(&Type::OptionalVoxelWorld),
            "3D world {path} must name nullable voxel-world state"
        );
        ensure!(
            !logic.host_records.contains(path),
            "3D world cannot bind a shared host record"
        );
    }
    let camera_path = scene
        .kv
        .get("camera")
        .and_then(Value::as_str)
        .context("3D scene requires camera state path")?;
    ensure!(
        !logic.host_records.contains(camera_path),
        "3D camera cannot bind a shared host record"
    );
    let camera = resolve(logic, camera_path)?;
    let camera_object = camera
        .as_object()
        .context("3D camera must be a state object")?;
    ensure!(
        camera_object
            .keys()
            .all(|key| ["x", "y", "height", "z", "angle", "pitch"].contains(&key.as_str())),
        "unsupported 3D camera property"
    );
    ensure!(
        !(camera.get("height").is_some() && camera.get("z").is_some()),
        "3D camera cannot declare both height and z"
    );
    let vertical = if camera.get("z").is_some() {
        "z"
    } else {
        "height"
    };
    let camera_values = [
        property(logic, camera_path, camera, "x", Type::Number, None)?,
        property(logic, camera_path, camera, "y", Type::Number, None)?,
        property(
            logic,
            camera_path,
            camera,
            vertical,
            Type::Number,
            Some("0.5_f64"),
        )?,
        property(logic, camera_path, camera, "angle", Type::Number, None)?,
        property(
            logic,
            camera_path,
            camera,
            "pitch",
            Type::Number,
            Some("0.0_f64"),
        )?,
    ];
    let paths = match scene.kv.get("things").context("3D scene requires things")? {
        Value::List(items) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .context("things must be state path strings")
            })
            .collect::<Result<Vec<_>>>()?,
        Value::String(raw) => {
            serde_json::from_str::<Vec<String>>(raw).context("things must be state path strings")?
        }
        _ => bail!("things must be state path strings"),
    };
    let lights = match scene.kv.get("lights") {
        None => None,
        Some(value) => {
            let path = value
                .as_str()
                .context("3D lights must name a dynamic state array")?;
            let schema = logic
                .generic_collections
                .get(path)
                .context("3D lights must name a dynamic flat-object state array")?;
            for name in ["x", "y", "z", "radius", "intensity"] {
                ensure!(
                    schema.get(name) == Some(&Type::Number),
                    "3D light {name} must be a required number"
                );
            }
            let color = *schema.get("color").context("3D light color is required")?;
            ensure!(
                matches!(color, Type::String | Type::Number),
                "3D light color must be a required string or number"
            );
            Some((path.to_owned(), color))
        }
    };
    ensure!(!paths.is_empty(), "3D scene things must not be empty");
    let fov = match scene.kv.get("fov") {
        None => 66.0,
        Some(Value::Number(n)) if n.is_finite() && *n > 0.0 && *n < 180.0 => *n,
        _ => bail!("3D scene fov must be finite and between 0 and 180 degrees"),
    };
    let compiled_models = native_models::compile(doc)?;
    let skies = compiled_models.skies;
    let models = compiled_models.models;
    let meshes = compiled_models.meshes;
    let game_models = compiled_models.game_models;
    let mut game_model_ranges: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    let mut game_model_vertex_bytes: Vec<u8> = Vec::new();
    let mut game_model_total_verts: u32 = 0;
    for (name, gm) in &game_models {
        let start = game_model_total_verts;
        let count = gm.vertices.len() as u32;
        game_model_ranges.insert(name.clone(), [start, count]);
        game_model_total_verts += count;
        let (min_z, max_z) = if gm.wind > 0.0 {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for v in &gm.vertices {
                lo = lo.min(v.pos[2]);
                hi = hi.max(v.pos[2]);
            }
            (lo, hi)
        } else {
            (0.0, 1.0)
        };
        let span_z = (max_z - min_z).max(0.01);
        for v in &gm.vertices {
            let wind_w = if gm.wind > 0.0 {
                let h = ((v.pos[2] - min_z) / span_z).clamp(0.0, 1.0);
                gm.wind * h * h.sqrt()
            } else {
                0.0
            };
            for f in [
                v.pos[0], v.pos[1], v.pos[2], v.emissive,
                v.normal[0], v.normal[1], v.normal[2], wind_w,
                v.color[0], v.color[1], v.color[2], 0.0,
            ] {
                game_model_vertex_bytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
    }
    let has_game_models = !game_model_ranges.is_empty();
    let game_model_vertices_b64 = if has_game_models {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(&game_model_vertex_bytes)
    } else {
        String::new()
    };
    let part_count = |name: &str, model: &BlockModel| {
        model.blocks.len() + meshes.get(name).map_or(0, Vec::len)
    };
    let model_shadows = compiled_models.contact_shadows;
    let glass_models = compiled_models.glass;
    let sky_binding = scene.kv.get("map").map(|value| {
        let name = value.as_str().context("3D map must name a map")?;
        let ids = skies.iter().filter(|(_, sky)| sky.is_some()).enumerate()
            .map(|(id, (name, _))| (name.clone(), id)).collect::<BTreeMap<_, _>>();
        let default = *ids.get(name).with_context(|| format!("3D map {name} must have a sky"))?;
        let dynamic = logic.state.contains_key("level_map");
        if dynamic {
            ensure!(logic.state.get("level_map") == Some(&Type::String),
                "level_map must be string state");
        }
        Ok::<_, anyhow::Error>((default, ids, dynamic))
    }).transpose()?;
    let haze_color = if enhanced_lighting {
        let cases = sky_binding
            .as_ref()
            .map(|(_, ids, _)| {
                ids.iter()
                    .map(|(name, id)| {
                        let color = skies[name].as_ref().expect("sky IDs contain only sky maps").horizon;
                        format!(
                            "        case {id}u: {{ return vec3f({}.0, {}.0, {}.0) / 255.0; }}\n",
                            color & 255,
                            (color >> 8) & 255,
                            (color >> 16) & 255
                        )
                    })
                    .collect::<String>()
            })
            .unwrap_or_default();
        format!(
            "    fn haze_color() -> vec3f {{ switch u32(camera[0].settings.y) {{\n{cases}        default: {{ return vec3f(58.0, 56.0, 73.0) / 255.0; }}\n    }} }}\n"
        )
    } else {
        String::new()
    };
    let mut seen = BTreeSet::new();
    let mut model_ids = BTreeMap::new();
    let mut instances = Vec::new();
    let mut blocks = String::new();
    let mut triangles_code = String::new();
    let mut bounds = String::new();
    let mut block_count = 0usize;
    let mut total_blocks = 0usize;
    let mut slot_count = 0usize;
    let mut dynamic = Vec::new();
    let mut singles: Vec<(String, [String; 8], String)> = Vec::new();
    let mut order = Vec::new();
    for path in paths {
        ensure!(
            seen.insert(path.clone()),
            "duplicate things state path {path}"
        );
        let value = resolve(logic, &path)?;
        if logic.host_records.contains(&path) {
            ensure!(!path.contains('.'), "3D host models require a top-level state record: {path}");
            for (name, model) in &models {
                register_model(name, model, &meshes, &mut model_ids, &mut blocks, &mut triangles_code, &mut bounds, &mut block_count)?;
            }
            order.push((2, singles.len()));
            singles.push((path, std::array::from_fn(|_| String::new()), String::new()));
            slot_count += 1;
            continue;
        }
        if value.is_object() {
            ensure!(!path.contains('.') && !logic.shared_records.contains(&path),
                "3D individual models require an unshared top-level state record: {path}");
            for name in ["x", "y"] {
                ensure!(matches!(logic.state.get(&format!("{path}.{name}")), Some(Type::Number | Type::OptionalNumber)),
                    "{path}.{name} must be numeric");
            }
            let model_path = format!("{path}.model");
            let model_field = logic.state_field(&model_path);
            let model = match logic.state.get(&model_path) {
                Some(Type::String) => format!("{model_field}.as_str()"),
                Some(Type::OptionalString) => format!("{model_field}.as_deref().unwrap_or(\"\")"),
                _ => bail!("{model_path} must be a string"),
            };
            for (name, model) in &models {
                register_model(name, model, &meshes, &mut model_ids, &mut blocks, &mut triangles_code, &mut bounds, &mut block_count)?;
            }
            let values = [
                singleton_property(logic, &path, "x", Type::Number, "f64::NAN")?,
                singleton_property(logic, &path, "y", Type::Number, "f64::NAN")?,
                singleton_property(logic, &path, "z", Type::Number, "0.0_f64")?,
                singleton_property(logic, &path, "angle", Type::Number, "0.0_f64")?,
                singleton_property(logic, &path, "pitch", Type::Number, "0.0_f64")?,
                singleton_property(logic, &path, "scale", Type::Number, "1.0_f64")?,
                singleton_property(logic, &path, "visible", Type::Bool, "true")?,
                singleton_property(logic, &path, "dissolve", Type::Number, "0.0_f64")?,
            ];
            order.push((2, singles.len()));
            singles.push((path, values, model));
            slot_count += 1;
            continue;
        }
        let array = value.as_array().with_context(|| format!("{path} must be an array or model record"))?;
        if logic.dynamic_collections.contains(&path) {
            ensure!(
                !models.is_empty(),
                "dynamic 3D collections require at least one model"
            );
            for (name, model) in &models {
                register_model(
                    name,
                    model,
                    &meshes,
                    &mut model_ids,
                    &mut blocks,
                    &mut triangles_code,
                    &mut bounds,
                    &mut block_count,
                )?;
            }
            order.push((1, dynamic.len()));
            dynamic.push(path.clone());
            continue;
        }
        for (index, item) in array.iter().enumerate() {
            let base = format!("{path}[{index}]");
            let object = item
                .as_object()
                .with_context(|| format!("{base} must be an object"))?;
            ensure!(
                object.keys().all(|key| [
                    "x", "y", "z", "model", "angle", "pitch", "scale", "visible", "dissolve"
                ]
                .contains(&key.as_str())),
                "unsupported instance property in {base}"
            );
            let model_name = item
                .get("model")
                .and_then(Json::as_str)
                .with_context(|| format!("{base}.model is required"))?;
            let model = models
                .get(model_name)
                .with_context(|| format!("unknown model {model_name}"))?;
            ensure!(
                slot_count < 1024,
                "3D scene supports at most 1024 instances"
            );
            ensure!(
                total_blocks + part_count(model_name, model) <= 8192,
                "3D scene supports at most 8192 model blocks"
            );
            total_blocks += part_count(model_name, model);
            let values = [
                property(logic, &base, item, "x", Type::Number, None)?,
                property(logic, &base, item, "y", Type::Number, None)?,
                property(logic, &base, item, "z", Type::Number, Some("0.0_f64"))?,
                property(logic, &base, item, "angle", Type::Number, Some("0.0_f64"))?,
                property(logic, &base, item, "pitch", Type::Number, Some("0.0_f64"))?,
                property(logic, &base, item, "scale", Type::Number, Some("1.0_f64"))?,
                property(logic, &base, item, "visible", Type::Bool, Some("true"))?,
                property(
                    logic,
                    &base,
                    item,
                    "dissolve",
                    Type::Number,
                    Some("0.0_f64"),
                )?,
            ];
            let id = register_model(
                model_name,
                model,
                &meshes,
                &mut model_ids,
                &mut blocks,
                &mut triangles_code,
                &mut bounds,
                &mut block_count,
            )?;
            order.push((0, instances.len()));
            instances.push((slot_count, base, model_name.to_owned(), values, id));
            slot_count += 1;
        }
    }
    ensure!(
        (slot_count > 0 || !dynamic.is_empty()) && slot_count <= 1024,
        "3D scene requires 1..=1024 instances"
    );
    ensure!(
        (block_count > 0 || has_game_models) && block_count <= 8192,
        "3D scene supports 1..=8192 model blocks"
    );
    let glass_cases = model_ids
        .iter()
        .filter_map(|(name, id)| {
            glass_models.get(name).map(|[width, height]| {
                format!("        case {id}u: {{ size = vec2f({width:?}, {height:?}); }}\n")
            })
        })
        .collect::<String>();
    let has_glass = !glass_cases.is_empty();
    let dynamic_count = dynamic
        .iter()
        .map(|name| format!("+ self.f_{name}.len()"))
        .collect::<String>();
    let mut validation = format!(
        "let camera = [{}];\nif camera.iter().any(|n: &f64| !n.is_finite() || n.abs() > 1e6) || camera[2] <= 0.0 || camera[4].abs() > 85.0 {{ return Err(\"invalid 3D camera\".into()); }}\n",
        camera_values.join(", ")
    );
    let sky_value = if let Some((default, ids, dynamic)) = &sky_binding {
        if *dynamic {
            let cases = ids.iter().map(|(name, id)| format!("{name:?} => {id}_f64,")).collect::<String>();
            validation.push_str(&format!(
                "if !matches!(self.f_level_map.as_str(), {}) {{ return Err(format!(\"unknown sky map {{}}\", self.f_level_map)); }}\n",
                ids.keys().map(|name| format!("{name:?}")).collect::<Vec<_>>().join(" | ")
            ));
            format!("match self.f_level_map.as_str() {{ {cases} _ => unreachable!(\"validated sky map\") }}")
        } else {
            format!("{default}_f64")
        }
    } else {
        "0.0".to_owned()
    };
    let mut writes = if let Some(path) = &voxel_world {
        format!(
            "let terrain_dimensions = self.f_{path}.as_ref().map(|world| world.borrow().dimensions()).unwrap_or([0; 3]);\nwrite(\"camera\", 0, &[{}, {}, {}, {}, {}, {}, terrain_dimensions[1] as f64, ({slot_count} {dynamic_count}) as f64])?;\n",
            camera_values[0], camera_values[1], camera_values[2], camera_values[3], camera_values[4],
            if sky_binding.is_some() { sky_value.as_str() } else { "terrain_dimensions[0] as f64" }
        )
    } else {
        format!(
            "write(\"camera\", 0, &[{}, {}, {}, {}, {}, {}, 0.0, ({slot_count} {dynamic_count}) as f64])?;\n",
            camera_values[0],
            camera_values[1],
            camera_values[2],
            camera_values[3],
            camera_values[4],
            sky_value
        )
    };
    if let Some((path, color_type)) = &lights {
        let borrow = if logic.shared_collections.contains(path) {
            "let item = item.borrow();"
        } else {
            ""
        };
        let color = if *color_type == Type::String {
            "guppie_point_lights::color_string(&item.f_color)?"
        } else {
            "guppie_point_lights::color_number(item.f_color)?"
        };
        validation.push_str(&format!(r#"
if self.f_{path}.len() > guppie_point_lights::LIMIT {{ return Err("3D lights needs an array of up to 8 point lights".into()); }}
for item in &self.f_{path} {{
    {borrow}
    let color = {color};
    guppie_point_lights::pack(item.f_x, item.f_y, item.f_z, item.f_radius, item.f_intensity, color)?;
}}
"#));
        let upload_color = color.replace('?', ".map_err(host::SnapshotError::Invalid)?");
        writes.push_str(&format!(r#"
for index in 0..guppie_point_lights::LIMIT {{
    let values = if let Some(item) = self.f_{path}.get(index) {{
        {borrow}
        let color = {upload_color};
        guppie_point_lights::pack(item.f_x, item.f_y, item.f_z, item.f_radius, item.f_intensity, color).map_err(host::SnapshotError::Invalid)?
    }} else {{ [0.0; 8] }};
    write("lights", index as u64 * 32, &values)?;
}}
"#));
    }
    let match_ids = model_ids
        .iter()
        .map(|(name, id)| format!("{name:?} => {id}_f64,"))
        .collect::<String>();
    let match_shadows = model_ids
        .keys()
        .map(|name| {
            format!(
                "{name:?} => {}_f64,",
                model_shadows.get(name).copied().unwrap_or(0.0)
            )
        })
        .collect::<String>();
    let match_parts = models
        .iter()
        .map(|(name, model)| format!("{name:?} => {},", part_count(name, model)))
        .collect::<String>();
    validation.push_str(&format!("let mut instance_count: usize = {slot_count}; let mut part_count: usize = {total_blocks};\n"));
    writes.push_str("let mut offset = 0_u64;\n");
    if has_game_models {
        writes.push_str("let mut mesh_draws: Vec<[f32; 4]> = Vec::new();\nlet mut mesh_total_verts: u32 = 0;\n");
    }
    let gm_push_host = if has_game_models {
        "if let Some((vs, vc)) = guppie_game_model_range(model_name.as_str()) { mesh_total_verts = mesh_total_verts.saturating_add(vc); mesh_draws.push([(offset / 48) as f32, vs as f32, mesh_total_verts as f32, 0.0]); }"
    } else {
        ""
    };
    let gm_push_single = if has_game_models {
        "if let Some((vs, vc)) = guppie_game_model_range(model_name) { mesh_total_verts = mesh_total_verts.saturating_add(vc); mesh_draws.push([(offset / 48) as f32, vs as f32, mesh_total_verts as f32, 0.0]); }"
    } else {
        ""
    };
    let gm_push_dyn = if has_game_models {
        "if item.f_visible { if let Some((vs, vc)) = guppie_game_model_range(item.f_model.as_str()) { mesh_total_verts = mesh_total_verts.saturating_add(vc); mesh_draws.push([(offset / 48) as f32, vs as f32, mesh_total_verts as f32, 0.0]); } }"
    } else {
        ""
    };
    for &(kind, index) in &order {
        if kind == 2 {
            let (path, values, model) = &singles[index];
            if logic.host_records.contains(path) {
                validation.push_str(&format!(r#"
if let Some((model, values, dissolve)) = guppie_scene_host_model(&self.f_{path})? {{
    part_count += match model.as_str() {{ {match_parts} _ => return Err(format!("unknown model {{}}", model)) }};
    if values.iter().any(|n| !n.is_finite() || n.abs() > 1e6) || values[5] <= 0.0 || values[5] as f32 == 0.0 {{
        return Err({invalid:?}.into());
    }}
    if !dissolve.is_finite() || !(0.0..=1.0).contains(&dissolve) {{ return Err({invalid_dissolve:?}.into()); }}
}}
"#, invalid=format!("invalid {path} transform"), invalid_dissolve=format!("invalid {path} dissolve")));
                writes.push_str(&format!(r#"
if let Some((model_name, values, dissolve)) = guppie_scene_host_model(&self.f_{path}).map_err(host::SnapshotError::Invalid)? {{
    let model = match model_name.as_str() {{ {match_ids} _ => return Err(host::SnapshotError::Invalid(format!("unknown model {{}}", model_name))) }};
    let shadow = match model_name.as_str() {{ {match_shadows} _ => 0.0 }};
    {gm_push_host}
    write("objects", offset, &[values[0], values[1], values[2], values[3], values[4], values[5], 1.0, model, dissolve, shadow, 0.0, 0.0])?;
}} else {{
    write("objects", offset, &[0.0; 12])?;
}}
offset += 48;
"#));
                continue;
            }
            validation.push_str(&format!(r#"
if {visible} {{
    part_count += match {model} {{ {match_parts} _ => return Err(format!("unknown model {{}}", {model})) }};
    let values = [{x}, {y}, {z}, {angle}, {pitch}, {scale}];
    if values.iter().any(|n: &f64| !n.is_finite() || n.abs() > 1e6) || values[5] <= 0.0 || values[5] as f32 == 0.0 {{
        return Err({invalid:?}.into());
    }}
    let dissolve = {dissolve};
    if !dissolve.is_finite() || !(0.0..=1.0).contains(&dissolve) {{ return Err({invalid_dissolve:?}.into()); }}
}}
"#, visible=values[6], x=values[0], y=values[1], z=values[2], angle=values[3], pitch=values[4], scale=values[5], dissolve=values[7], invalid=format!("invalid {path} transform"), invalid_dissolve=format!("invalid {path} dissolve")));
            writes.push_str(&format!(r#"
if {visible} {{
    let model_name = {model};
    let model = match model_name {{ {match_ids} _ => return Err(host::SnapshotError::Invalid(format!("unknown model {{}}", model_name))) }};
    let shadow = match model_name {{ {match_shadows} _ => 0.0 }};
    {gm_push_single}
    write("objects", offset, &[{x}, {y}, {z}, {angle}, {pitch}, {scale}, 1.0, model, {dissolve}, shadow, 0.0, 0.0])?;
}} else {{
    write("objects", offset, &[0.0; 12])?;
}}
offset += 48;
"#, visible=values[6], x=values[0], y=values[1], z=values[2], angle=values[3], pitch=values[4], scale=values[5], dissolve=values[7]));
            continue;
        }
        if kind == 1 {
            let path = &dynamic[index];
            let borrow = if logic.shared_collections.contains(path) {
                "let item = item.borrow();"
            } else {
                ""
            };
            validation.push_str(&format!(
                r#"instance_count += self.f_{path}.len();
for item in &self.f_{path} {{
    {borrow}
    part_count += match item.f_model.as_str() {{ {match_parts} _ => return Err(format!("unknown model {{}}", item.f_model)) }};
    let values = [item.f_x, item.f_y, item.f_z, item.f_angle, item.f_pitch, item.f_scale];
    if values.iter().any(|n| !n.is_finite() || n.abs() > 1e6) || item.f_scale <= 0.0 || item.f_scale as f32 == 0.0 {{
        return Err({invalid:?}.into());
    }}
    if !item.f_dissolve.is_finite() || !(0.0..=1.0).contains(&item.f_dissolve) {{
        return Err({invalid_dissolve:?}.into());
    }}
}}
"#, invalid = format!("invalid {path} transform"), invalid_dissolve = format!("invalid {path} dissolve")));
            writes.push_str(&format!(
                r#"for item in &self.f_{path} {{
    {borrow}
    let model = match item.f_model.as_str() {{ {match_ids} _ => return Err(host::SnapshotError::Invalid(format!("unknown model {{}}", item.f_model))) }};
                    let shadow = match item.f_model.as_str() {{ {match_shadows} _ => 0.0 }};
                    {gm_push_dyn}
                    write("objects", offset, &[item.f_x, item.f_y, item.f_z, item.f_angle, item.f_pitch, item.f_scale, if item.f_visible {{ 1.0 }} else {{ 0.0 }}, model, item.f_dissolve, shadow, 0.0, 0.0])?;
    offset += 48;
}}
"#));
            continue;
        }
        let (_, base, model, values, model_id) = &instances[index];
        let model_field = field(&format!("{base}.model"));
        validation.push_str(&format!(
            "if {model_field} != {model:?} {{ return Err({:?}.into()); }}\n",
            format!("{base}.model cannot change in this profile")
        ));
        validation.push_str(&format!(
            "let item = [{}, {}, {}, {}, {}, {}];\nif item.iter().any(|n: &f64| !n.is_finite() || n.abs() > 1e6) || item[5] <= 0.0 || item[5] as f32 == 0.0 {{ return Err({:?}.into()); }}\n",
            values[0], values[1], values[2], values[3], values[4], values[5], format!("invalid {base} transform")
        ));
        validation.push_str(&format!(
            "let dissolve = {};\nif !dissolve.is_finite() || !(0.0..=1.0).contains(&dissolve) {{ return Err({:?}.into()); }}\n",
            values[7], format!("invalid {base} dissolve")
        ));
        let shadow = model_shadows.get(model).copied().unwrap_or(0.0);
        if has_game_models && game_model_ranges.contains_key(model) {
            writes.push_str(&format!(
                "if {} {{ if let Some((vs, vc)) = guppie_game_model_range({model:?}) {{ mesh_total_verts = mesh_total_verts.saturating_add(vc); mesh_draws.push([(offset / 48) as f32, vs as f32, mesh_total_verts as f32, 0.0]); }} }}\n",
                values[6]
            ));
        }
        writes.push_str(&format!(
            "write(\"objects\", {}, &[{}, {}, {}, {}, {}, {}, if {} {{ 1.0 }} else {{ 0.0 }}, {}_f64, {}, {}_f64, 0.0, 0.0])?;\n",
            "offset", values[0], values[1], values[2], values[3], values[4], values[5], values[6], model_id, values[7], shadow
        ));
        writes.push_str("offset += 48;\n");
    }
    validation.push_str("if instance_count > 1024 { return Err(\"3D scene supports at most 1024 instances\".into()); }\nif part_count > 8192 { return Err(\"3D scene supports at most 8192 model blocks\".into()); }\n");
    let texture_id_map = format!(
        "std::collections::BTreeMap::from([{}])",
        texture_ids
            .iter()
            .map(|(name, id)| format!("({name:?}.to_owned(), {id}u32)"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let (terrain_validation, terrain_capacity, terrain_writes) = if let Some(path) = &voxel_world {
        (
                format!(
                    "if let Some(world) = self.f_{path}.as_ref() {{ world.borrow().render_buffer(&{texture_id_map})?; }}\n"
                ),
                format!(
                    "self.f_{path}.as_ref().map(|world| {{ let world = world.borrow(); 2 + world.resident_chunks() * 9 + world.materials().len() }}).unwrap_or(2) as u32"
                ),
                format!(
                    r#"
let mut terrain_records = if let Some(world) = self.f_{path}.as_ref() {{
    world.borrow().render_buffer(&{texture_id_map}).map_err(host::SnapshotError::Invalid)?
}} else {{
    vec![[0u32; 4]; 2]
}};
terrain_records[1][1] = (offset / 48) as u32;
for (index, record) in terrain_records.into_iter().enumerate() {{
    let bytes = record.into_iter().flat_map(u32::to_ne_bytes).collect::<Vec<_>>();
    upload("terrain_data", index as u64 * 16, &bytes).map_err(host::SnapshotError::Upload)?;
}}
"#
                ),
            )
    } else {
        (String::new(), "0u32".to_owned(), String::new())
    };
    let terrain_draw_counts = if voxel_world.is_some() {
        ", (\"Terrain\", 6, 1)"
    } else {
        ""
    };
    let glass_draw_counts = if has_glass { ", (\"Glass\", 6, 1)" } else { "" };
    let sky_draw_counts = if sky_binding.is_some() { ", (\"Sky\", 6, 1)" } else { "" };
    let game_model_draw_counts = if has_game_models {
        ", (\"GameModels\", GUPPIE_GAME_MESH_TOTAL_VERTS.load(std::sync::atomic::Ordering::Relaxed).max(3), 1)"
    } else {
        ""
    };
    let game_model_helper = if has_game_models {
        let range_arms = game_model_ranges
            .iter()
            .map(|(name, [start, count])| format!("{name:?} => Some(({start}u32, {count}u32)),"))
            .collect::<String>();
        format!(
            r#"
static GUPPIE_GAME_MESH_TOTAL_VERTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(3);
static GUPPIE_GAME_MESHES_UPLOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static GUPPIE_GAME_MESH_VERTICES_B64: &str = {b64:?};
fn guppie_game_model_range(name: &str) -> Option<(u32, u32)> {{
    match name {{
        {range_arms}
        _ => None,
    }}
}}
fn guppie_decode_game_mesh_vertices() -> Vec<u8> {{
    let mut out = Vec::with_capacity(GUPPIE_GAME_MESH_VERTICES_B64.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in GUPPIE_GAME_MESH_VERTICES_B64.bytes() {{
        let val = match b {{
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        }};
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {{
            bits -= 8;
            out.push((buf >> bits) as u8);
        }}
    }}
    out
}}
"#,
            b64 = game_model_vertices_b64,
        )
    } else {
        String::new()
    };
    let game_model_writes = if has_game_models {
        r#"
GUPPIE_GAME_MESH_TOTAL_VERTS.store(mesh_total_verts, std::sync::atomic::Ordering::Relaxed);
let mut draw_bytes = Vec::with_capacity((1 + mesh_draws.len()) * 16);
for v in [mesh_draws.len() as f32, mesh_total_verts as f32, 0.0, 0.0] {
    draw_bytes.extend_from_slice(&v.to_ne_bytes());
}
for entry in &mesh_draws {
    for v in entry {
        draw_bytes.extend_from_slice(&v.to_ne_bytes());
    }
}
upload("game_meshes", 0, &draw_bytes).map_err(host::SnapshotError::Upload)?;
if !GUPPIE_GAME_MESHES_UPLOADED.swap(true, std::sync::atomic::Ordering::Relaxed) {
    let vbytes = guppie_decode_game_mesh_vertices();
    if !vbytes.is_empty() {
        upload("game_meshes", 1025 * 16, &vbytes).map_err(host::SnapshotError::Upload)?;
    }
}
"#
    } else {
        ""
    };
    let host_model_helper = if singles.iter().any(|(path, _, _)| logic.host_records.contains(path)) {
        r#"
fn guppie_scene_host_model(record: &Option<shared_record::SharedRecord>) -> Result<Option<(String, [f64; 6], f64)>, String> {
    let Some(record) = record else { return Ok(None); };
    let visible = match record.get("visible") {
        None => true,
        Some(value) => value.as_bool().ok_or("invalid visible")?,
    };
    if !visible { return Ok(None); }
    let model = record.get("model").and_then(|value| value.as_str().map(str::to_owned))
        .ok_or("visible model instance requires model")?;
    let number = |name: &str, default: f64| -> Result<f64, String> {
        match record.get(name) {
            None => Ok(default),
            Some(value) => value.as_f64().ok_or_else(|| format!("invalid {name}")),
        }
    };
    Ok(Some((model, [
        number("x", f64::NAN)?, number("y", f64::NAN)?, number("z", 0.0)?,
        number("angle", 0.0)?, number("pitch", 0.0)?, number("scale", 1.0)?,
    ], number("dissolve", 0.0)?)))
}
"#
    } else { "" };
    let bindings = format!(
        r#"
{light_module}
{host_model_helper}
{game_model_helper}
impl host::Snapshot for State {{
    fn validate(&self) -> Result<(), String> {{ {terrain_validation} {validation} Ok(()) }}
    fn draw_counts(&self) -> Vec<(&'static str, u32, u32)> {{
        vec![("Models", ({slot_count} {dynamic_count}) as u32 * 36, 1){game_model_draw_counts}{emission_draw_counts}{terrain_draw_counts}{glass_draw_counts}{sky_draw_counts}]
    }}
    fn storage_requirements(&self) -> Vec<(&'static str, u32)> {{
        vec![("objects", ({slot_count} {dynamic_count}) as u32), {terrain_requirement}]
    }}
    fn upload<E>(&self, mut upload: impl FnMut(&str, u64, &[u8]) -> Result<(), E>) -> Result<(), host::SnapshotError<E>> {{
        self.validate().map_err(host::SnapshotError::Invalid)?;
        let mut write = |name, offset, values: &[f64]| {{
            let mut bytes = [0u8; 48];
            for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {{
                slot.copy_from_slice(&(*value as f32).to_ne_bytes());
            }}
            upload(name, offset, &bytes[..values.len() * 4]).map_err(host::SnapshotError::Upload)
        }};
        {writes}
        drop(write);
        {game_model_writes}
        {terrain_writes}
        Ok(())
    }}
}}
"#,
        light_module = if lights.is_some() {
            format!(
                "mod guppie_point_lights {{\n{}\n}}",
                include_str!("../../../runtime/guppie/point_lights.rs")
            )
        } else {
            String::new()
        },
        terrain_requirement = if voxel_world.is_some() {
            format!("(\"terrain_data\", {terrain_capacity})")
        } else {
            String::new()
        },
        terrain_validation = terrain_validation,
        terrain_writes = terrain_writes,
        emission_draw_counts = if enhanced_lighting {
            format!(", (\"Emission\", ({slot_count} {dynamic_count}) as u32 * 36, 1)")
        } else {
            String::new()
        },
    );
    let fov_scale = (fov.to_radians() / 2.0).tan();
    let sky_pipeline = sky_binding.as_ref()
        .map(|(_, ids, _)| sky_shader(&skies, ids, size, fov_scale))
        .unwrap_or_default();
    let sky_draw = if sky_binding.is_some() { "    draw Sky\n" } else { "" };
    let light_buffer = if lights.is_some() {
        "@Buffer/lights\ncount = 8\nfields:\n    position = vec4f\n    color = vec4f\n"
    } else {
        ""
    };
    let terrain_buffer = if voxel_world.is_some() {
        "@Buffer/terrain_data\ncount = 2\nfields:\n    data = vec4u\n"
    } else {
        ""
    };
    let lighting = if lights.is_some() {
        r#"
        let world_hit = eye.xyz + vec3f(rx, ry, sin(p) + cos(p) * v) * closest;
        var lit = result_srgb * 255.0;
        for (var i = 0u; i < 8u; i++) {
            let light = lights[i];
            let delta = world_hit - light.position.xyz;
            let radius_squared = light.position.w * light.position.w;
            if light.color.w > 0.0 && radius_squared > 0.0 {
                let distance_squared = dot(delta, delta);
                if distance_squared < radius_squared {
                    let edge = 1.0 - distance_squared / radius_squared;
                    lit = floor(min(vec3f(255.0), lit + light.color.rgb * light.color.w * edge * edge));
                }
            }
        }
        result_srgb = lit / 255.0;
"#
    } else {
        ""
    };
    let terrain_lighting = if lights.is_some() {
        r#"
        var lit = srgb * 255.0;
        for (var index = 0u; index < 8u; index++) {
            let light = lights[index];
            let delta = hit_point - light.position.xyz;
            let radius_squared = light.position.w * light.position.w;
            if light.color.w > 0.0 && radius_squared > 0.0 {
                let distance_squared = dot(delta, delta);
                if distance_squared < radius_squared {
                    let edge = 1.0 - distance_squared / radius_squared;
                    lit = floor(min(vec3f(255.0), lit + light.color.rgb * light.color.w * edge * edge));
                }
            }
        }
        srgb = lit / 255.0;
"#
    } else {
        ""
    };
    let terrain_haze = if enhanced_lighting {
        r#"
        srgb = mix(srgb, haze_color(), clamp((hit.x - 22.0) * 0.008, 0.0, 0.30));
"#
    } else {
        ""
    };
    let model_haze = if enhanced_lighting {
        r#"
        let forward = (obj.position.x - eye.x) * cos(a) + (obj.position.y - eye.y) * sin(a);
        result_srgb = mix(result_srgb, haze_color(), clamp((forward - 11.0) * 0.025, 0.0, 0.20));
"#.to_owned()
    } else {
        String::new()
    };
    let terrain_pipeline = if voxel_world.is_some() {
        format!(
            r#"
@Shader/Terrain
code:
{voxel_textures}{voxel_trace}{haze_color}    struct TerrainFragment {{ @location(0) color: vec4f, @builtin(frag_depth) depth: f32 }}
    @vertex
    fn terrain_vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {{
        let corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
            vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
        return vec4f(corners[vertex], 0.999, 1.0);
    }}
    @fragment
    fn terrain_fs(@builtin(position) position: vec4f) -> TerrainFragment {{
        let eye = camera[0].position;
        let a = radians(eye.w);
        let p = radians(camera[0].settings.x);
        let aspect_scale = frame.resolution.x * {base_height:?} / (frame.resolution.y * {base_width:?});
        let cx = (2.0 * (position.x - 0.5) / frame.resolution.x - 1.0) * aspect_scale;
        let v = (floor(frame.resolution.y / 2.0) - position.y) / frame.resolution.y;
        let rx = cos(a) * cos(p) - sin(a) * {fov_scale:?} * cx - cos(a) * sin(p) * v;
        let ry = sin(a) * cos(p) + cos(a) * {fov_scale:?} * cx - sin(a) * sin(p) * v;
        let ray = vec3f(rx, ry, sin(p) + cos(p) * v);
        let hit = terrain_trace(eye.xyz, ray);
        if hit.y <= 0.0 {{ discard; }}
        let block = u32(hit.y);
        if block > terrain_data[1].data.x {{ discard; }}
        let material_base = 2u + terrain_data[0].data.w * 9u;
        let texture_id = terrain_data[material_base + block - 1u].data.x;
        let hit_point = eye.xyz + ray * hit.x;
        let face = u32(hit.z);
        let uv = select(select(hit_point.xy, hit_point.xz, face == 1u), hit_point.yz, face == 0u);
        let shade = select(select(0.65, 0.8, face == 0u), 1.0, face == 2u);
        var srgb = floor(terrain_texture(texture_id, uv) * (255.0 * shade)) / 255.0;
        for (var index = 0u; index < terrain_data[1].data.y; index++) {{
            let instance = objects[index];
            let height = instance.position.z - hit_point.z;
            let radius = instance.effects.y * instance.settings.y;
            if instance.settings.z > 0.0 && radius > 0.0 && height >= -0.05 && height <= 2.0 && instance.effects.x < 1.0 {{
                let offset = (hit_point.xy - instance.position.xy) / vec2f(radius, radius * 0.77);
                let fade = 1.0 - dot(offset, offset);
                if fade > 0.0 {{
                    let strength = 0.33 * max(1.0 - height * 0.6, 0.0) * (1.0 - instance.effects.x);
                    srgb = mix(srgb, vec3f(16.0, 9.0, 11.0) / 255.0, fade * strength);
                }}
            }}
        }}
{terrain_lighting}
{terrain_haze}
        let color = select(pow((srgb + vec3f(0.055)) / 1.055, vec3f(2.4)), srgb / 12.92, srgb <= vec3f(0.04045));
        var result: TerrainFragment;
        result.color = vec4f(color, 1.0);
        result.depth = 1.0 - 0.001 / hit.x;
        return result;
    }}
@Pipeline/Terrain
shader = Terrain
vertex = terrain_vs
fragment = terrain_fs
depth = less
vertices = 6
"#,
            voxel_textures = voxel_textures,
            voxel_trace = voxel_trace,
            base_width = size[0],
            base_height = size[1],
            fov_scale = fov_scale,
        )
    } else {
        String::new()
    };
    let terrain_draw = if voxel_world.is_some() {
        "    draw Terrain\n"
    } else {
        ""
    };
    let glass_shadow_state = if enhanced_lighting {
        r#"
        var pane_center = vec3f(0.0);
        var pane_axis_a = vec3f(0.0);
        var pane_axis_b = vec3f(0.0);
        var pane_half_size = vec2f(0.0);
"#
    } else {
        ""
    };
    let glass_shadow_capture = if enhanced_lighting {
        r#"
            pane_center = obj.position.xyz;
            pane_axis_a = axis_a;
            pane_axis_b = axis_b;
            pane_half_size = half_size;
"#
    } else {
        ""
    };
    let glass_shadows = if enhanced_lighting {
        r#"
        if abs(pane_axis_a.z) <= 0.01 {
            let hit_point = eye.xyz + ray * closest;
            for (var index = 0u; index < u32(camera[0].settings.w); index++) {
                let instance = objects[index];
                let height = instance.position.z - pane_center.z;
                let radius = instance.effects.y * instance.settings.y;
                let center_offset = instance.position.xyz - pane_center;
                if instance.settings.z <= 0.0 || instance.effects.x >= 1.0 ||
                    radius <= 0.0 || height < -0.05 || height > 1.65 ||
                    abs(dot(center_offset, pane_axis_a)) > pane_half_size.x ||
                    abs(dot(center_offset, pane_axis_b)) > pane_half_size.y {
                    continue;
                }
                let offset = (hit_point.xy - instance.position.xy) / vec2f(radius, radius * 0.77);
                let fade = 1.0 - dot(offset, offset);
                if fade > 0.0 {
                    let shadow = fade * 0.33 * max(1.0 - height * 0.6, 0.0) * (1.0 - instance.effects.x);
                    let combined = alpha + shadow * (1.0 - alpha);
                    srgb = (srgb * alpha + vec3f(16.0, 9.0, 11.0) / 255.0 * shadow * (1.0 - alpha)) / combined;
                    alpha = combined;
                }
            }
        }
"#
    } else {
        ""
    };
    let glass_pipeline = if has_glass {
        format!(
            r#"
@Shader/Glass
code:
    struct GlassFragment {{ @location(0) color: vec4f, @builtin(frag_depth) depth: f32 }}
    @vertex
    fn glass_vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {{
        let corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
            vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
        return vec4f(corners[vertex], 0.999, 1.0);
    }}
    @fragment
    fn glass_fs(@builtin(position) position: vec4f) -> GlassFragment {{
        let eye = camera[0].position;
        let a = radians(eye.w);
        let p = radians(camera[0].settings.x);
        let aspect_scale = frame.resolution.x * {base_height:?} / (frame.resolution.y * {base_width:?});
        let cx = (2.0 * (position.x - 0.5) / frame.resolution.x - 1.0) * aspect_scale;
        let v = (floor(frame.resolution.y / 2.0) - position.y) / frame.resolution.y;
        let ray = vec3f(cos(a) * cos(p) - sin(a) * {fov_scale:?} * cx - cos(a) * sin(p) * v,
            sin(a) * cos(p) + cos(a) * {fov_scale:?} * cx - sin(a) * sin(p) * v,
            sin(p) + cos(p) * v);
        var closest = 1e30;
        var alpha = 0.0;
{glass_shadow_state}
        for (var index = 0u; index < u32(camera[0].settings.w); index++) {{
            let obj = objects[index];
            if obj.settings.z <= 0.0 || obj.effects.x >= 1.0 {{ continue; }}
            var size = vec2f(0.0);
            switch u32(obj.settings.w) {{
{glass_cases}                default: {{}}
            }}
            if size.x <= 0.0 {{ continue; }}
            let yaw = radians(obj.position.w);
            let pitch = radians(obj.settings.x);
            let axis_a = vec3f(cos(yaw) * cos(pitch), sin(yaw) * cos(pitch), -sin(pitch));
            let axis_b = vec3f(-sin(yaw), cos(yaw), 0.0);
            let normal = cross(axis_a, axis_b);
            let rate = dot(ray, normal);
            if abs(rate) < 1e-12 {{ continue; }}
            let offset = eye.xyz - obj.position.xyz;
            let distance = -dot(offset, normal) / rate;
            if distance <= 0.1 || distance >= closest {{ continue; }}
            let point = offset + ray * distance;
            let half_size = size * obj.settings.y / 2.0;
            let edge = min(half_size.x - abs(dot(point, axis_a)), half_size.y - abs(dot(point, axis_b)));
            if edge < 0.0 {{ continue; }}
            let grazing = max(1.0 - abs(rate), 0.0);
            let rim = max(1.0 - edge / (0.26 * obj.settings.y), 0.0);
            alpha = (10.0 + 23.0 * grazing * grazing + (22.0 + 28.0 * grazing) * rim) / 255.0;
            closest = distance;
{glass_shadow_capture}
        }}
        if alpha == 0.0 {{ discard; }}
        var srgb = vec3f(129.0, 201.0, 240.0) / 255.0;
{glass_shadows}
        let color = select(pow((srgb + vec3f(0.055)) / 1.055, vec3f(2.4)), srgb / 12.92, srgb <= vec3f(0.04045));
        var result: GlassFragment;
        result.color = vec4f(color, alpha);
        result.depth = 1.0 - 0.001 / closest;
        return result;
    }}
@Pipeline/Glass
shader = Glass
vertex = glass_vs
fragment = glass_fs
depth = less
blend = alpha
vertices = 6
"#,
            base_width = size[0],
            base_height = size[1],
        )
    } else {
        String::new()
    };
    let glass_draw = if has_glass { "    draw Glass\n" } else { "" };
    let game_mesh_vec4_count = 1025usize + (game_model_total_verts as usize) * 3;
    let game_model_buffer = if has_game_models {
        format!(
            "@Buffer/game_meshes\ncount = {game_mesh_vec4_count}\nfields:\n    data = vec4f\n"
        )
    } else {
        String::new()
    };
    let game_model_pipeline = if has_game_models {
        format!(
            r#"@Shader/GameModels
code:
    struct GameOut {{
        @builtin(position) position: vec4f,
        @location(0) world_normal: vec3f,
        @location(1) color: vec3f,
        @location(2) emissive: f32,
        @location(3) dist: f32,
        @location(4) world_pos: vec3f,
    }}
    fn gm_hash(p: vec2f) -> f32 {{
        let h = dot(p, vec2f(127.1, 311.7));
        return fract(sin(h) * 43758.5453);
    }}
    fn gm_noise(p: vec2f) -> f32 {{
        let i = floor(p);
        let f = fract(p);
        let u = f * f * (vec2f(3.0) - 2.0 * f);
        let a = gm_hash(i);
        let b = gm_hash(i + vec2f(1.0, 0.0));
        let c = gm_hash(i + vec2f(0.0, 1.0));
        let d = gm_hash(i + vec2f(1.0, 1.0));
        return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
    }}
    @vertex
    fn gm_vs(@builtin(vertex_index) vid: u32) -> GameOut {{
        var out: GameOut;
        let header = game_meshes[0u].data;
        let count = u32(header.x);
        let total = u32(header.y);
        if count == 0u || vid >= total {{
            out.position = vec4f(2.0, 2.0, 2.0, 1.0);
            return out;
        }}
        var lo = 1u;
        var hi = count;
        for (var step = 0u; step < 11u; step++) {{
            if lo >= hi {{ break; }}
            let mid = (lo + hi) / 2u;
            if vid < u32(game_meshes[mid].data.z) {{
                hi = mid;
            }} else {{
                lo = mid + 1u;
            }}
        }}
        let entry = game_meshes[lo].data;
        let prev_end = select(0u, u32(game_meshes[lo - 1u].data.z), lo > 1u);
        let obj = objects[u32(entry.x)];
        let v_idx = 1025u + (u32(entry.y) + (vid - prev_end)) * 3u;
        let pos_em = game_meshes[v_idx].data;
        let norm_p = game_meshes[v_idx + 1u].data;
        let col_p = game_meshes[v_idx + 2u].data;
        let local = pos_em.xyz * obj.settings.y;
        let tilt = radians(obj.settings.x);
        let ct = cos(tilt); let st = sin(tilt);
        let lx = local.x * ct + local.z * st;
        let lz = -local.x * st + local.z * ct;
        let yaw = radians(obj.position.w);
        let cy = cos(yaw); let sy = sin(yaw);
        var world = vec3f(
            obj.position.x + lx * cy - local.y * sy,
            obj.position.y + lx * sy + local.y * cy,
            obj.position.z + lz
        );
        let wind_w = norm_p.w;
        if wind_w > 0.001 {{
            let phase = frame.time * 1.85 + world.x * 0.24 + world.y * 0.19;
            let gust = sin(phase) * 0.65 + sin(phase * 2.13 + 1.1) * 0.35;
            world.x += gust * wind_w * 0.24;
            world.y += cos(phase * 0.85) * wind_w * 0.14;
        }}
        let nx1 = norm_p.x * ct + norm_p.z * st;
        let nz1 = -norm_p.x * st + norm_p.z * ct;
        let wn = normalize(vec3f(nx1 * cy - norm_p.y * sy, nx1 * sy + norm_p.y * cy, nz1));
        let eye = camera[0].position;
        let a = radians(eye.w);
        let p = radians(camera[0].settings.x);
        let delta = world - eye.xyz;
        let forward = delta.x * cos(a) + delta.y * sin(a);
        let side = -delta.x * sin(a) + delta.y * cos(a);
        let distance = forward * cos(p) + delta.z * sin(p);
        let up = delta.z * cos(p) - forward * sin(p);
        let aspect_scale = frame.resolution.x * {base_height:?} / (frame.resolution.y * {base_width:?});
        out.position = vec4f(side / ({fov_scale:?} * aspect_scale), up * 2.0, (distance - 0.001) * 1.000000001, distance);
        if obj.settings.z == 0.0 {{ out.position = vec4f(2.0, 2.0, 2.0, 1.0); }}
        out.world_normal = wn;
        out.color = col_p.xyz;
        out.emissive = pos_em.w;
        out.dist = max(distance, 0.0);
        out.world_pos = world;
        return out;
    }}
    @fragment
    fn gm_fs(input: GameOut) -> @location(0) vec4f {{
        let n = normalize(input.world_normal);
        let eye = camera[0].position.xyz;
        let view_dir = normalize(eye - input.world_pos);
        let sun = normalize(vec3f(0.48, 0.36, 0.80));
        // Subtle world-space procedural micro-texture (grass blades on tops, grain on sides)
        let n_coarse = gm_noise(input.world_pos.xy * 0.38);
        let n_fine = gm_noise(input.world_pos.xy * 2.9 + vec2f(input.world_pos.z * 1.4, -input.world_pos.z * 0.9));
        let detail = mix((n_fine - 0.5) * 0.14, (n_coarse - 0.5) * 0.12 + (n_fine - 0.5) * 0.10, smoothstep(0.45, 0.82, n.z));
        let detail_fade = 1.0 - smoothstep(18.0, 62.0, input.dist);
        let base_col = clamp(input.color * (1.0 + detail * detail_fade), vec3f(0.0), vec3f(1.0));
        // Warm sunlit diffuse + hemisphere ambient + subtle sheen + sunlit rim
        let ndl = max(dot(n, sun), 0.0);
        let wrap = max((dot(n, sun) + 0.25) / 1.25, 0.0);
        let hemi = mix(vec3f(0.28, 0.27, 0.25), vec3f(0.64, 0.76, 0.90), clamp(n.z * 0.5 + 0.5, 0.0, 1.0));
        let half_vec = normalize(sun + view_dir);
        let spec = pow(max(dot(n, half_vec), 0.0), 28.0) * 0.14 * ndl;
        let fresnel = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0);
        let rim = fresnel * max(dot(sun, -view_dir) * 0.45 + 0.55, 0.0) * vec3f(0.22, 0.19, 0.12) * smoothstep(-0.1, 0.6, n.z);
        var lit = base_col * (hemi * 0.60 + vec3f(1.08, 0.99, 0.84) * (ndl * 0.64 + wrap * 0.16)) + vec3f(spec) + rim;
        // Soft ground contact shadows from objects with contact_shadow > 0
        if n.z > 0.42 && input.dist < 58.0 {{
            let obj_count = min(u32(camera[0].settings.w), 128u);
            var shadow = 0.0;
            for (var oi = 0u; oi < obj_count; oi++) {{
                let inst = objects[oi];
                let rad = inst.effects.y * inst.settings.y;
                if inst.settings.z > 0.0 && rad > 0.01 {{
                    let dz = inst.position.z - input.world_pos.z;
                    if dz >= -0.35 && dz <= 2.8 {{
                        let dxy = (input.world_pos.xy - inst.position.xy) / vec2f(rad * 1.15, rad * 0.95);
                        let d2 = dot(dxy, dxy);
                        if d2 < 1.0 {{
                            let fade = (1.0 - d2) * (1.0 - clamp(max(dz, 0.0) / 2.8, 0.0, 1.0));
                            shadow = max(shadow, fade * 0.42);
                        }}
                    }}
                }}
            }}
            lit = lit * (1.0 - shadow);
        }}
{gm_point_lights}
        var srgb = clamp(select(lit, input.color * (1.0 + input.emissive * 0.35), input.emissive > 0.5), vec3f(0.0), vec3f(1.0));
        // Sunlit highland aerial perspective fog
        let fog = 1.0 - exp(-max(input.dist - 22.0, 0.0) * 0.0095);
        let sun_align = pow(max(dot(-view_dir, sun), 0.0), 4.0);
        let haze = mix(vec3f(0.72, 0.82, 0.91), vec3f(0.95, 0.90, 0.78), sun_align * 0.45);
        srgb = mix(srgb, haze, clamp(fog * 0.74, 0.0, 0.78));
        let linear = select(pow((srgb + vec3f(0.055)) / 1.055, vec3f(2.4)), srgb / 12.92, srgb <= vec3f(0.04045));
        return vec4f(linear, 1.0);
    }}
@Pipeline/GameModels
shader = GameModels
vertex = gm_vs
fragment = gm_fs
depth = less
vertices = 3
"#,
            base_width = size[0],
            base_height = size[1],
            fov_scale = fov_scale,
            gm_point_lights = if lights.is_some() {
                r#"        for (var li = 0u; li < 8u; li++) {
            let light = lights[li];
            let r2 = light.position.w * light.position.w;
            if light.color.w > 0.0 && r2 > 0.0 {
                let to_l = light.position.xyz - input.world_pos;
                let d2 = dot(to_l, to_l);
                if d2 < r2 {
                    let att = 1.0 - d2 / r2;
                    let ndl_p = max(dot(n, normalize(to_l)) * 0.65 + 0.35, 0.0);
                    lit = lit + base_col * (light.color.rgb / 255.0) * light.color.w * att * att * ndl_p * 1.45;
                }
            }
        }"#
            } else {
                ""
            },
        )
    } else {
        String::new()
    };
    let game_model_draw = if has_game_models {
        "    draw GameModels\n"
    } else {
        ""
    };
    let mut shader = format!(
        r#"
@App
type = vectormetal
@Window
width = 640
height = 480
@Buffer/camera
count = 1
fields:
    position = vec4f
    settings = vec4f
@Buffer/objects
count = {instance_count}
fields:
    position = vec4f
    settings = vec4f
    effects = vec4f
{light_buffer}
{terrain_buffer}
{game_model_buffer}
@Shader/Models
code:
{haze_color}
    struct TriangleData {{
        a: vec3f, b: vec3f, c: vec3f, color: vec3f, emissive: bool,
    }}
    fn triangle_data(index: u32) -> TriangleData {{
        var data: TriangleData;
        switch index {{
{triangles_code}
            default: {{}}
        }}
        return data;
    }}
    struct Output {{
        @builtin(position) position: vec4f,
        @location(0) @interpolate(flat) object_index: u32,
        @location(1) @interpolate(flat) start: u32,
        @location(2) @interpolate(flat) end: u32,
    }}
    @vertex
    fn vs_main(@builtin(vertex_index) vertex: u32) -> Output {{
        var origin = vec3f(0.0);
        var extent = vec3f(1.0);
        var start = 0u;
        var end = 0u;
        let object_index = vertex / 36u;
        let obj = objects[object_index];
        switch u32(obj.settings.w) {{
{bounds}
            default: {{}}
        }}
        let corners = array<u32, 36>(0u,2u,6u,0u,6u,4u, 1u,5u,7u,1u,7u,3u,
            0u,4u,5u,0u,5u,1u, 2u,3u,7u,2u,7u,6u,
            0u,1u,3u,0u,3u,2u, 4u,6u,7u,4u,7u,5u);
        let corner = corners[vertex % 36u];
        let local = (origin + extent * vec3f(f32(corner & 1u), f32((corner >> 1u) & 1u), f32((corner >> 2u) & 1u))) * obj.settings.y;
        let tilt = radians(obj.settings.x);
        let lx = local.x * cos(tilt) + local.z * sin(tilt);
        let lz = -local.x * sin(tilt) + local.z * cos(tilt);
        let yaw = radians(obj.position.w);
        let world = vec3f(obj.position.x + lx * cos(yaw) - local.y * sin(yaw),
            obj.position.y + lx * sin(yaw) + local.y * cos(yaw), obj.position.z + lz);
        let eye = camera[0].position;
        let a = radians(eye.w);
        let p = radians(camera[0].settings.x);
        let delta = world - eye.xyz;
        let forward = delta.x * cos(a) + delta.y * sin(a);
        let side = -delta.x * sin(a) + delta.y * cos(a);
        let distance = forward * cos(p) + delta.z * sin(p);
        let up = delta.z * cos(p) - forward * sin(p);
        var output: Output;
        let aspect_scale = frame.resolution.x * {base_height:?} / (frame.resolution.y * {base_width:?});
        output.position = vec4f(side / ({fov_scale:?} * aspect_scale), up * 2.0, (distance - 0.001) * 1.000000001, distance);
        if obj.settings.z == 0.0 {{ output.position = vec4f(2.0, 2.0, 2.0, 1.0); }}
        output.object_index = object_index;
        output.start = start;
        output.end = end;
        return output;
    }}
    struct Fragment {{ @location(0) color: vec4f, @builtin(frag_depth) depth: f32 }}
    @fragment
    fn fs_main(input: Output) -> Fragment {{
        let obj = objects[input.object_index];
        if obj.effects.x >= 1.0 {{ discard; }}
        if obj.effects.x > 0.0 {{
            let pixel = vec2u(input.position.xy) / 2u;
            let hash = (pixel.x * 73856093u) ^ (pixel.y * 19349663u);
            let noise = f32((hash ^ (hash >> 13u)) * 1274126177u) / 4294967296.0;
            if noise < obj.effects.x {{ discard; }}
        }}
        let eye = camera[0].position;
        let yaw = radians(obj.position.w);
        let tilt = radians(obj.settings.x);
        let a = radians(eye.w);
        let p = radians(camera[0].settings.x);
        let offset = eye.xyz - obj.position.xyz;
        let ox = (offset.x * cos(yaw) + offset.y * sin(yaw)) / obj.settings.y;
        let oy = (-offset.x * sin(yaw) + offset.y * cos(yaw)) / obj.settings.y;
        let oz = offset.z / obj.settings.y;
        let ray_origin = vec3f(ox * cos(tilt) - oz * sin(tilt), oy, ox * sin(tilt) + oz * cos(tilt));
        let aspect_scale = frame.resolution.x * {base_height:?} / (frame.resolution.y * {base_width:?});
        let cx = (2.0 * (input.position.x - 0.5) / frame.resolution.x - 1.0) * aspect_scale;
        let v = (floor(frame.resolution.y / 2.0) - input.position.y) / frame.resolution.y;
        let rx = cos(a) * cos(p) - sin(a) * {fov_scale:?} * cx - cos(a) * sin(p) * v;
        let ry = sin(a) * cos(p) + cos(a) * {fov_scale:?} * cx - sin(a) * sin(p) * v;
        let dx = (rx * cos(yaw) + ry * sin(yaw)) / obj.settings.y;
        let dy = (-rx * sin(yaw) + ry * cos(yaw)) / obj.settings.y;
        let dz = (sin(p) + cos(p) * v) / obj.settings.y;
        let ray = vec3f(dx * cos(tilt) - dz * sin(tilt), dy, dx * sin(tilt) + dz * cos(tilt));
        var closest = 1e30;
        var result_srgb = vec3f(0.0);
        var written = false;
        for (var index = input.start; index < input.end; index++) {{
            var origin = vec3f(0.0);
            var extent = vec3f(1.0);
            var color = vec3f(1.0);
            var shape = 0u;
            var emissive = false;
            switch index {{
{blocks}
                default: {{}}
            }}
            var near = -1e30;
            var far = 1e30;
            var face = 0u;
            var exit_face = 0u;
            var valid = true;
            for (var axis = 0u; axis < 3u; axis++) {{
                if abs(ray[axis]) < 1e-12 {{
                    if ray_origin[axis] < origin[axis] || ray_origin[axis] > origin[axis] + extent[axis] {{ valid = false; }}
                }} else {{
                    let first = (origin[axis] - ray_origin[axis]) / ray[axis];
                    let second = (origin[axis] + extent[axis] - ray_origin[axis]) / ray[axis];
                    let entry = min(first, second);
                    let exit = max(first, second);
                    if entry > near {{ near = entry; face = axis; }}
                    if exit < far {{ far = exit; exit_face = axis; }}
                }}
            }}
            var curved = 0.0;
            if shape == 1u || shape == 2u {{
                let sphere = shape == 1u;
                let center = origin + extent / 2.0;
                let relative = ray_origin - center;
                let radius = extent.x / 2.0;
                let qa = dot(ray.xy, ray.xy) + select(0.0, ray.z * ray.z, sphere);
                let qb = dot(relative.xy, ray.xy) + select(0.0, relative.z * ray.z, sphere);
                let qc = dot(relative.xy, relative.xy) + select(0.0, relative.z * relative.z, sphere) - radius * radius;
                if qa < 1e-20 {{
                    if qc > 0.0 {{ valid = false; }}
                }} else {{
                    let discriminant = qb * qb - qa * qc;
                    if discriminant < 0.0 {{ valid = false; }}
                    else {{
                        let root = sqrt(discriminant);
                        near = max(near, (-qb - root) / qa);
                        far = min(far, (-qb + root) / qa);
                    }}
                }}
                let distance = select(far, near, near > 0.001);
                let normal = relative + ray * distance;
                let cap = !sphere && abs(abs(normal.z) - extent.z / 2.0) < 1e-7;
                let length = select(length(normal.xy), radius, sphere);
                var light = (-0.4 * normal.x - 0.5 * normal.y + select(0.0, 0.75 * normal.z, sphere)) / max(length, 1e-20);
                if cap {{ light = select(-0.75, 0.75, normal.z > 0.0); }}
                curved = 0.55 + 0.45 * max(light, 0.0);
            }} else if shape == 3u {{
                let slope = extent.z / extent.x;
                let offset = ray_origin.z - origin.z - slope * (ray_origin.x - origin.x);
                let rate = ray.z - slope * ray.x;
                if abs(rate) < 1e-12 {{
                    if offset > 0.0 {{ valid = false; }}
                }} else if rate < 0.0 && -offset / rate > near {{
                    near = -offset / rate; face = 3u;
                }} else if rate > 0.0 && -offset / rate < far {{
                    far = -offset / rate; exit_face = 3u;
                }}
            }} else if shape == 4u {{
                let triangle = triangle_data(index);
                color = triangle.color;
                emissive = triangle.emissive;
                let edge1 = triangle.b - triangle.a;
                let edge2 = triangle.c - triangle.a;
                let cross_ray = cross(ray, edge2);
                let determinant = dot(edge1, cross_ray);
                valid = false;
                if abs(determinant) > 1e-8 * length(cross(edge1, edge2)) * length(ray) {{
                    let inverse = 1.0 / determinant;
                    let relative = ray_origin - triangle.a;
                    let u = dot(relative, cross_ray) * inverse;
                    let q = cross(relative, edge1);
                    let v = dot(ray, q) * inverse;
                    let distance = dot(edge2, q) * inverse;
                    valid = u >= 0.0 && v >= 0.0 && u + v <= 1.0 && distance > 0.001;
                    near = distance;
                    far = distance;
                    var normal = normalize(cross(edge1, edge2));
                    if dot(normal, ray) > 0.0 {{ normal = -normal; }}
                    curved = 0.55 + 0.45 * max(dot(normal, vec3f(-0.4, -0.5, 0.75)), 0.0);
                }}
            }}
            var hit = near;
            if near <= 0.001 {{ hit = far; face = exit_face; }}
            if valid && far >= near && hit > 0.001 && (!written || hit <= closest + max(hit, 1.0) * 1e-5) {{
                closest = min(closest, hit);
                written = true;
                var shade = select(select(0.65, 0.8, face == 0u), 1.0, face == 2u);
                if face == 3u {{ shade = 0.9; }}
                if shape == 1u || shape == 2u || shape == 4u {{ shade = curved; }}
                if emissive {{ shade = 1.0; }}
                result_srgb = floor(color * 255.0 * shade) / 255.0;
            }}
        }}
        if !written {{ discard; }}
{lighting}
{model_haze}
        let result_color = select(pow((result_srgb + vec3f(0.055)) / 1.055, vec3f(2.4)), result_srgb / 12.92, result_srgb <= vec3f(0.04045));
        var result: Fragment;
        result.color = vec4f(result_color, 1.0);
        result.depth = 1.0 - 0.001 / closest;
        return result;
    }}
@Pipeline/Models
shader = Models
depth = less
vertices = {vertices}
{game_model_pipeline}
{terrain_pipeline}
{glass_pipeline}
{sky_pipeline}
@Pass/frame
run:
{sky_draw}
{game_model_draw}
    draw Models
{terrain_draw}
{enhanced_pre_draw}
{glass_draw}
{enhanced_post_draw}
"#,
        terrain_buffer = terrain_buffer,
        terrain_pipeline = terrain_pipeline,
        terrain_draw = terrain_draw,
        instance_count = slot_count.max(1),
        vertices = slot_count.max(1) * 36,
        base_width = size[0],
        base_height = size[1],
        enhanced_pre_draw = if enhanced_lighting { "    draw Emission" } else { "" },
        enhanced_post_draw = if enhanced_lighting { "    draw Bloom" } else { "" }
    );
    if enhanced_lighting {
        let start = shader.find("@Shader/Models\n").expect("generated model shader");
        let end = shader.find("@Pipeline/Models\n").expect("generated model pipeline");
        let mut emission_shader = shader[start..end].to_owned();
        // Reverse draw order so equal-depth emission preserves the opaque pass's first winner.
        for (original, replacement) in [
            ("@Shader/Models\n", "@Shader/Emission\n"),
            (
                "let object_index = vertex / 36u;",
                "let object_index = u32(camera[0].settings.w) - 1u - vertex / 36u;",
            ),
            ("var written = false;", "var written = false;\n        var emission_srgb = vec3f(0.0);"),
            (
                "result_srgb = floor(color * 255.0 * shade) / 255.0;",
                "result_srgb = floor(color * 255.0 * shade) / 255.0;\n                emission_srgb = select(vec3f(0.0), color, emissive);",
            ),
            (
                "let result_color = select(pow((result_srgb + vec3f(0.055)) / 1.055, vec3f(2.4)), result_srgb / 12.92, result_srgb <= vec3f(0.04045));",
                "let result_color = emission_srgb;",
            ),
        ] {
            ensure!(emission_shader.matches(original).count() == 1, "internal error generating emission shader");
            emission_shader = emission_shader.replacen(original, replacement, 1);
        }
        let bloom = format!(r#"
@Target/emission
{emission_shader}
@Pipeline/Emission
shader = Emission
target = emission
depth = equal
vertices = {vertices}
@Shader/Bloom
code:
    @vertex
    fn bloom_vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {{
        let corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
            vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
        return vec4f(corners[vertex], 0.0, 1.0);
    }}
    @fragment
    fn bloom_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {{
        let dimensions = vec2i(textureDimensions(target_emission));
        let center = vec2i(position.xy);
        let weights = array<f32, 5>(1.0, 2.0, 4.0, 2.0, 1.0);
        var glow = vec3f(0.0);
        for (var y = 0; y < 5; y++) {{
            for (var x = 0; x < 5; x++) {{
                let sample_position = center + vec2i(x - 2, y - 2);
                if all(sample_position >= vec2i(0)) && all(sample_position < dimensions) {{
                    glow += textureLoad(target_emission, sample_position, 0).rgb * weights[x] * weights[y] / 100.0;
                }}
            }}
        }}
        let linear = select(pow((glow + vec3f(0.055)) / 1.055, vec3f(2.4)), glow / 12.92, glow <= vec3f(0.04045));
        return vec4f(linear, 1.0);
    }}
@Pipeline/Bloom
shader = Bloom
vertex = bloom_vs
fragment = bloom_fs
texture = emission
blend = additive
vertices = 6
"#, vertices = slot_count.max(1) * 36);
        shader = shader.replace("@Pass/frame\n", &format!("{bloom}\n@Pass/frame\n"));
    }
    let plan = Plan {
        camera: camera_path.to_owned(),
        instances: instances
            .into_iter()
            .map(|(_, path, model, _, id)| Instance { path, model, id })
            .collect(),
        dynamic,
        singles: singles.into_iter().map(|(path, _, _)| path).collect(),
        order,
        model_parts: models
            .iter()
            .map(|(name, model)| (name.clone(), part_count(name, model)))
            .collect(),
        model_ids,
        model_shadows,
        lights,
        voxel_world,
        texture_ids,
        glass: has_glass,
        sky: sky_binding,
        enhanced_lighting,
        game_model_ranges,
        game_model_vertices_b64,
        game_model_vertex_bytes,
        game_meshes_uploaded: std::cell::Cell::new(false),
    };
    Ok(Scene3d {
        shader,
        bindings,
        plan,
    })
}
