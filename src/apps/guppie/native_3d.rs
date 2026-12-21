//! Compile state-bound Pixel 3D model instances into a depth-tested GPU scene.

use super::{
    native_bindings::state_value,
    native_logic::{field, CompiledLogic, Type},
    native_models, point_lights, voxel::VoxelWorld,
};
use crate::apps::pixel3d::{
    model::{BlockModel, ModelShape},
    raster::Texture,
};
use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

pub struct Scene3d {
    pub shader: String,
    pub bindings: String,
    pub plan: Plan,
}

pub struct Plan {
    camera: String,
    instances: Vec<Instance>,
    dynamic: Vec<String>,
    order: Vec<(bool, usize)>,
    model_ids: BTreeMap<String, usize>,
    model_parts: BTreeMap<String, usize>,
    lights: Option<(String, Type)>,
    voxel_world: Option<String>,
    texture_ids: BTreeMap<String, u32>,
}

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

fn voxel_texture_shader(textures: &BTreeMap<String, Texture>) -> Result<(String, BTreeMap<String, u32>)> {
    ensure!(!textures.is_empty(), "voxel terrain requires @Texture material assets");
    ensure!(textures.len() <= 256, "voxel terrain supports at most 256 textures");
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
        if next.y < next.x && next.y < next.z { axis = 1u; }
        else if next.z < next.x && next.z < next.y { axis = 2u; }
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
        fn object(item: &Json, path: &str, id: usize) -> Result<Vec<u8>> {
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
                0.0,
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
            .map(VoxelWorld::from_snapshot)
            .transpose()
            .map_err(anyhow::Error::msg)?;
        let voxel_dimensions = voxel
            .as_ref()
            .map(|world| world.dimensions())
            .unwrap_or([0; 3]);
        let terrain_records = voxel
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
                voxel_dimensions[0] as f64,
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
        for &(dynamic, index) in &self.order {
            if dynamic {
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
                    total_parts += self.model_parts[model];
                    ensure!(slot < 1024, "3D scene supports at most 1024 instances");
                    ensure!(
                        total_parts <= 8192,
                        "3D scene supports at most 8192 model blocks"
                    );
                    writes.push((
                        "objects".to_owned(),
                        slot as u64 * 48,
                        object(item, path, *id)?,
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
            writes.push((
                "objects".to_owned(),
                slot as u64 * 48,
                object(item, &instance.path, instance.id)?,
            ));
            slot += 1;
            total_parts += self.model_parts[&instance.model];
            ensure!(slot <= 1024, "3D scene supports at most 1024 instances");
            ensure!(
                total_parts <= 8192,
                "3D scene supports at most 8192 model blocks"
            );
        }
        if self.voxel_world.is_some() {
            writes.extend(terrain_records.into_iter().enumerate().map(|(index, record)| {
                (
                    "terrain_data".to_owned(),
                    index as u64 * 16,
                    record
                        .into_iter()
                        .flat_map(u32::to_ne_bytes)
                        .collect(),
                )
            }));
        }
        Ok(writes)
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

fn register_model(
    name: &str,
    model: &BlockModel,
    ids: &mut BTreeMap<String, usize>,
    blocks: &mut String,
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
        blocks.push_str(&format!("    case {count}u: {{ origin = vec3f({x:?}, {y:?}, {z:?}); extent = vec3f({a:?}, {b:?}, {c:?}); color = vec3f({red:?}, {green:?}, {blue:?}); shape = {shape}u; }}\n"));
        *count += 1;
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
    let models = native_models::compile(doc)?;
    let mut seen = BTreeSet::new();
    let mut model_ids = BTreeMap::new();
    let mut instances = Vec::new();
    let mut blocks = String::new();
    let mut bounds = String::new();
    let mut block_count = 0usize;
    let mut total_blocks = 0usize;
    let mut slot_count = 0usize;
    let mut dynamic = Vec::new();
    let mut order = Vec::new();
    for path in paths {
        ensure!(
            seen.insert(path.clone()),
            "duplicate things state path {path}"
        );
        ensure!(
            !logic.host_records.contains(&path),
            "3D things cannot bind a shared host record: {path}"
        );
        let array = resolve(logic, &path)?
            .as_array()
            .with_context(|| format!("{path} must be an array"))?;
        if logic.dynamic_collections.contains(&path) {
            ensure!(
                !models.is_empty(),
                "dynamic 3D collections require at least one model"
            );
            for (name, model) in &models {
                register_model(
                    name,
                    model,
                    &mut model_ids,
                    &mut blocks,
                    &mut bounds,
                    &mut block_count,
                )?;
            }
            order.push((true, dynamic.len()));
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
                total_blocks + model.blocks.len() <= 8192,
                "3D scene supports at most 8192 model blocks"
            );
            total_blocks += model.blocks.len();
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
                &mut model_ids,
                &mut blocks,
                &mut bounds,
                &mut block_count,
            )?;
            order.push((false, instances.len()));
            instances.push((slot_count, base, model_name.to_owned(), values, id));
            slot_count += 1;
        }
    }
    ensure!(
        (slot_count > 0 || !dynamic.is_empty()) && slot_count <= 1024,
        "3D scene requires 1..=1024 instances"
    );
    ensure!(
        block_count > 0 && block_count <= 8192,
        "3D scene supports 1..=8192 model blocks"
    );
    let mut validation = format!(
        "let camera = [{}];\nif camera.iter().any(|n: &f64| !n.is_finite() || n.abs() > 1e6) || camera[2] <= 0.0 || camera[4].abs() > 85.0 {{ return Err(\"invalid 3D camera\".into()); }}\n",
        camera_values.join(", ")
    );
    let mut writes = format!(
        "write(\"camera\", 0, &[{}, {}, {}, {}, {}, 0.0, 0.0, 0.0])?;\n",
        camera_values[0], camera_values[1], camera_values[2], camera_values[3], camera_values[4]
    );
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
    let match_parts = models
        .iter()
        .map(|(name, model)| format!("{name:?} => {},", model.blocks.len()))
        .collect::<String>();
    validation.push_str(&format!("let mut instance_count: usize = {slot_count}; let mut part_count: usize = {total_blocks};\n"));
    writes.push_str("let mut offset = 0_u64;\n");
    for &(is_dynamic, index) in &order {
        if is_dynamic {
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
    write("objects", offset, &[item.f_x, item.f_y, item.f_z, item.f_angle, item.f_pitch, item.f_scale, if item.f_visible {{ 1.0 }} else {{ 0.0 }}, model, item.f_dissolve, 0.0, 0.0, 0.0])?;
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
        writes.push_str(&format!(
            "write(\"objects\", {}, &[{}, {}, {}, {}, {}, {}, if {} {{ 1.0 }} else {{ 0.0 }}, {}_f64, {}, 0.0, 0.0, 0.0])?;\n",
            "offset", values[0], values[1], values[2], values[3], values[4], values[5], values[6], model_id, values[7]
        ));
        writes.push_str("offset += 48;\n");
    }
    validation.push_str("if instance_count > 1024 { return Err(\"3D scene supports at most 1024 instances\".into()); }\nif part_count > 8192 { return Err(\"3D scene supports at most 8192 model blocks\".into()); }\n");
    let bindings = format!(
        r#"
{light_module}
impl host::Snapshot for State {{
    fn validate(&self) -> Result<(), String> {{ {validation} Ok(()) }}
    fn draw_counts(&self) -> Vec<(&'static str, u32, u32)> {{
        vec![("Models", ({slot_count} {dynamic_count}) as u32 * 36, 1)]
    }}
    fn storage_requirements(&self) -> Vec<(&'static str, u32)> {{
        vec![("objects", ({slot_count} {dynamic_count}) as u32)]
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
        dynamic_count = dynamic
            .iter()
            .map(|name| format!("+ self.f_{name}.len()"))
            .collect::<String>()
    );
    let fov_scale = (fov.to_radians() / 2.0).tan();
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
    let terrain_fragment = if voxel_world.is_some() {
        r#"
        let terrain_hit = terrain_trace(eye.xyz, vec3f(rx, ry, sin(p) + cos(p) * v));
        if terrain_hit.y > 0.0 && terrain_hit.x < closest {
            let block = u32(terrain_hit.y);
            if block <= terrain_data[1].data.x {
                let material_base = 2u + terrain_data[0].data.w * 9u;
                let texture_id = terrain_data[material_base + block - 1u].data.x;
                let hit_point = eye.xyz + vec3f(rx, ry, sin(p) + cos(p) * v) * terrain_hit.x;
                let face = u32(terrain_hit.z);
                let uv = select(select(hit_point.xy, hit_point.xz, face == 1u), hit_point.yz, face == 0u);
                let shade = select(select(0.65, 0.8, face == 0u), 1.0, face == 2u);
                result_srgb = floor(terrain_texture(texture_id, uv) * (255.0 * shade)) / 255.0;
                closest = terrain_hit.x;
                written = true;
            }
        }
"#
    } else {
        ""
    };
    let shader = format!(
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
@Shader/Models
code:
{voxel_textures}
{voxel_trace}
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
            let hash = pixel.x * 73856093u ^ pixel.y * 19349663u;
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
            }}
            var hit = near;
            if near <= 0.001 {{ hit = far; face = exit_face; }}
            if valid && far >= near && hit > 0.001 && (!written || hit <= closest + max(hit, 1.0) * 1e-5) {{
                closest = min(closest, hit);
                written = true;
                var shade = select(select(0.65, 0.8, face == 0u), 1.0, face == 2u);
                if face == 3u {{ shade = 0.9; }}
                if shape == 1u || shape == 2u {{ shade = curved; }}
                result_srgb = floor(color * 255.0 * shade) / 255.0;
            }}
        }}
{terrain_fragment}
        if !written {{ discard; }}
{lighting}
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
@Pass/frame
run:
    draw Models
"#,
        terrain_buffer = terrain_buffer,
        voxel_textures = voxel_textures,
        voxel_trace = if voxel_world.is_some() {
            voxel_trace_shader()
        } else {
            ""
        },
        terrain_fragment = terrain_fragment,
        instance_count = slot_count.max(1),
        vertices = slot_count.max(1) * 36,
        base_width = size[0],
        base_height = size[1]
    );
    let plan = Plan {
        camera: camera_path.to_owned(),
        instances: instances
            .into_iter()
            .map(|(_, path, model, _, id)| Instance { path, model, id })
            .collect(),
        dynamic,
        order,
        model_parts: models
            .iter()
            .map(|(name, model)| (name.clone(), model.blocks.len()))
            .collect(),
        model_ids,
        lights,
        voxel_world,
        texture_ids,
    };
    Ok(Scene3d {
        shader,
        bindings,
        plan,
    })
}
