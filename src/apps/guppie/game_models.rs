//! True GPU-rasterized 3D game models (`@GameModel`):
//! - Standard glTF 2.0 / GLB import (`source = "./model.glb"`)
//! - Richer native triangle meshes (up to 65,536 vertices/triangles, smooth normals, vertex colors)
//! - Smooth-shaded rolling heightfield terrain (`terrain = { ... }`)

use crate::rune_ast::{Section, Value};
use anyhow::{bail, ensure, Context, Result};
use std::path::Path;

#[path = "gltf_loader.rs"]
mod gltf_loader;

pub const MAX_GAME_MODEL_VERTICES: usize = 65_536;
pub const MAX_GAME_MODEL_TRIANGLES: usize = 65_536;

#[derive(Clone, Debug)]
pub struct GameVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub emissive: f32,
}

#[derive(Clone, Debug)]
pub struct GameModelMesh {
    pub vertices: Vec<GameVertex>,
    pub contact_shadow: Option<f64>,
    pub wind: f32,
}

fn value_json(value: &Value) -> serde_json::Value {
    match value {
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| value.to_json()),
        _ => value.to_json(),
    }
}

fn parse_hex_color(s: &str) -> Result<[f32; 3]> {
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()),
        "color must be #rrggbb, got {s}"
    );
    let rgb = u32::from_str_radix(&s[1..], 16)?;
    Ok([
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
    ])
}

fn parse_vec3(value: &Value, label: &str) -> Result<[f32; 3]> {
    let j = value_json(value);
    let arr = j
        .as_array()
        .filter(|a| a.len() == 3)
        .with_context(|| format!("{label} must be [x, y, z]"))?;
    let mut out = [0.0_f32; 3];
    for (i, v) in arr.iter().enumerate() {
        let n = v
            .as_f64()
            .filter(|n| n.is_finite())
            .with_context(|| format!("{label} elements must be finite numbers"))?;
        out[i] = n as f32;
    }
    Ok(out)
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-8 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul_mat4_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0],
        m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1],
        m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2],
    ]
}

fn mul_mat4_dir(m: &[[f32; 4]; 4], d: [f32; 3]) -> [f32; 3] {
    normalize3([
        m[0][0] * d[0] + m[1][0] * d[1] + m[2][0] * d[2],
        m[0][1] * d[0] + m[1][1] * d[1] + m[2][1] * d[2],
        m[0][2] * d[0] + m[1][2] * d[1] + m[2][2] * d[2],
    ])
}

fn mul_mat4(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0_f32; 4]; 4];
    for col in 0..4 {
        for row in 0..4 {
            out[col][row] = a[0][row] * b[col][0]
                + a[1][row] * b[col][1]
                + a[2][row] * b[col][2]
                + a[3][row] * b[col][3];
        }
    }
    out
}

fn identity_mat4() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn apply_transform(
    v: [f32; 3],
    n: [f32; 3],
    scale: f32,
    offset: [f32; 3],
    rot_deg: [f32; 3],
    y_up: bool,
) -> ([f32; 3], [f32; 3]) {
    let (mut p, mut norm) = if y_up {
        ([v[0], -v[2], v[1]], [n[0], -n[2], n[1]])
    } else {
        (v, n)
    };
    let rotate = |vec: [f32; 3]| -> [f32; 3] {
        let (rx, ry, rz) = (
            rot_deg[0].to_radians(),
            rot_deg[1].to_radians(),
            rot_deg[2].to_radians(),
        );
        // X
        let y1 = vec[1] * rx.cos() - vec[2] * rx.sin();
        let z1 = vec[1] * rx.sin() + vec[2] * rx.cos();
        let x1 = vec[0];
        // Y
        let x2 = x1 * ry.cos() + z1 * ry.sin();
        let z2 = -x1 * ry.sin() + z1 * ry.cos();
        let y2 = y1;
        // Z
        let x3 = x2 * rz.cos() - y2 * rz.sin();
        let y3 = x2 * rz.sin() + y2 * rz.cos();
        [x3, y3, z2]
    };
    p = rotate(p);
    norm = normalize3(rotate(norm));
    p = [
        p[0] * scale + offset[0],
        p[1] * scale + offset[1],
        p[2] * scale + offset[2],
    ];
    (p, norm)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_gltf_model(
    source: &str,
    source_file: Option<&str>,
    scale: f32,
    offset: [f32; 3],
    rot_deg: [f32; 3],
    y_up: bool,
    tint: Option<[f32; 3]>,
) -> Result<Vec<GameVertex>> {
    let raw = Path::new(source);
    let resolved = if raw.is_absolute() {
        raw.to_path_buf()
    } else if let Some(base) = source_file.and_then(|s| Path::new(s).parent()) {
        base.join(raw)
    } else {
        raw.to_path_buf()
    };
    let doc = gltf_loader::import_gltf(&resolved)
        .with_context(|| format!("failed to import glTF/GLB model {}", resolved.display()))?;

    let mut out = Vec::new();
    fn visit_node(
        node_idx: usize,
        parent: [[f32; 4]; 4],
        doc: &gltf_loader::GltfDocument,
        out: &mut Vec<GameVertex>,
        scale: f32,
        offset: [f32; 3],
        rot_deg: [f32; 3],
        y_up: bool,
        tint: Option<[f32; 3]>,
    ) -> Result<()> {
        let Some(node) = doc.json.get("nodes").and_then(|n| n.get(node_idx)) else {
            return Ok(());
        };
        let world = mul_mat4(&parent, &gltf_loader::node_matrix(node));
        if let Some(mesh_idx) = node.get("mesh").and_then(serde_json::Value::as_u64) {
            if let Some(primitives) = doc
                .json
                .get("meshes")
                .and_then(|m| m.get(mesh_idx as usize))
                .and_then(|m| m.get("primitives"))
                .and_then(serde_json::Value::as_array)
            {
                for primitive in primitives {
                    let mode = primitive
                        .get("mode")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(4);
                    if mode != 4 {
                        continue;
                    }
                    let Some(attrs) = primitive.get("attributes") else {
                        continue;
                    };
                    let Some(pos_idx) = attrs.get("POSITION").and_then(serde_json::Value::as_u64)
                    else {
                        continue;
                    };
                    let Some(positions) = gltf_loader::read_vec3_f32(doc, pos_idx as usize) else {
                        continue;
                    };
                    let normals = attrs
                        .get("NORMAL")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|i| gltf_loader::read_vec3_f32(doc, i as usize));
                    let colors = attrs
                        .get("COLOR_0")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|i| gltf_loader::read_colors_rgb(doc, i as usize));
                    let indices: Vec<usize> = primitive
                        .get("indices")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|i| gltf_loader::read_indices(doc, i as usize))
                        .unwrap_or_else(|| (0..positions.len()).collect());

                    let mat = primitive
                        .get("material")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|i| doc.json.get("materials").and_then(|m| m.get(i as usize)));
                    let mat_rgb = mat
                        .and_then(|m| m.get("pbrMetallicRoughness"))
                        .and_then(|p| p.get("baseColorFactor"))
                        .and_then(serde_json::Value::as_array)
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            [
                                (a[0].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 1.0),
                                (a[1].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 1.0),
                                (a[2].as_f64().unwrap_or(1.0) as f32).clamp(0.0, 1.0),
                            ]
                        })
                        .unwrap_or([1.0, 1.0, 1.0]);
                    let emissive = mat
                        .and_then(|m| m.get("emissiveFactor"))
                        .and_then(serde_json::Value::as_array)
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            let sum = a[0].as_f64().unwrap_or(0.0)
                                + a[1].as_f64().unwrap_or(0.0)
                                + a[2].as_f64().unwrap_or(0.0);
                            if sum > 0.15 { 1.0 } else { 0.0 }
                        })
                        .unwrap_or(0.0);

                    for tri in indices.chunks_exact(3) {
                        ensure!(
                            out.len() / 3 < MAX_GAME_MODEL_TRIANGLES,
                            "glTF/GLB model exceeds {MAX_GAME_MODEL_TRIANGLES} triangles"
                        );
                        let p0 = mul_mat4_point(&world, positions[tri[0]]);
                        let p1 = mul_mat4_point(&world, positions[tri[1]]);
                        let p2 = mul_mat4_point(&world, positions[tri[2]]);
                        let face_n = normalize3(cross3(sub3(p1, p0), sub3(p2, p0)));
                        let raw_pts = [p0, p1, p2];
                        for (slot, &vi) in tri.iter().enumerate() {
                            let raw_n = normals
                                .as_ref()
                                .and_then(|ns| ns.get(vi).copied())
                                .map(|n| mul_mat4_dir(&world, n))
                                .unwrap_or(face_n);
                            let (pos, normal) =
                                apply_transform(raw_pts[slot], raw_n, scale, offset, rot_deg, y_up);
                            let mut col = colors
                                .as_ref()
                                .and_then(|cs| cs.get(vi).copied())
                                .map(|c| [c[0] * mat_rgb[0], c[1] * mat_rgb[1], c[2] * mat_rgb[2]])
                                .unwrap_or(mat_rgb);
                            if let Some(t) = tint {
                                col = [col[0] * t[0], col[1] * t[1], col[2] * t[2]];
                            }
                            out.push(GameVertex {
                                pos,
                                normal,
                                color: col,
                                emissive,
                            });
                        }
                    }
                }
            }
        }
        if let Some(children) = node.get("children").and_then(serde_json::Value::as_array) {
            for child in children {
                if let Some(child_idx) = child.as_u64() {
                    visit_node(
                        child_idx as usize,
                        world,
                        doc,
                        out,
                        scale,
                        offset,
                        rot_deg,
                        y_up,
                        tint,
                    )?;
                }
            }
        }
        Ok(())
    }

    let scene_idx = doc
        .json
        .get("scene")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    if let Some(nodes) = doc
        .json
        .get("scenes")
        .and_then(|s| s.get(scene_idx).or_else(|| s.get(0)))
        .and_then(|s| s.get("nodes"))
        .and_then(serde_json::Value::as_array)
    {
        for node in nodes {
            if let Some(node_idx) = node.as_u64() {
                visit_node(
                    node_idx as usize,
                    identity_mat4(),
                    &doc,
                    &mut out,
                    scale,
                    offset,
                    rot_deg,
                    y_up,
                    tint,
                )?;
            }
        }
    }
    ensure!(!out.is_empty(), "glTF/GLB model {} contains no triangles", resolved.display());
    Ok(out)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn compile_terrain(config: &serde_json::Value, label: &str) -> Result<Vec<GameVertex>> {
    let obj = config
        .as_object()
        .with_context(|| format!("@{label} terrain must be an object"))?;
    let width = obj
        .get("width")
        .and_then(|v| v.as_f64())
        .unwrap_or(80.0);
    let depth = obj
        .get("depth")
        .and_then(|v| v.as_f64())
        .unwrap_or(80.0);
    let step = obj
        .get("step")
        .and_then(|v| v.as_f64())
        .unwrap_or(2.0);
    ensure!(
        width.is_finite() && depth.is_finite() && step.is_finite()
            && width > 0.0 && depth > 0.0 && step >= 0.25,
        "@{label} terrain dimensions/step invalid"
    );
    let cols = (width / step).round() as usize;
    let rows = (depth / step).round() as usize;
    ensure!(
        cols >= 1 && rows >= 1 && cols * rows * 2 <= MAX_GAME_MODEL_TRIANGLES,
        "@{label} terrain grid ({cols}x{rows}) exceeds triangle budget"
    );
    let origin = obj
        .get("origin")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 2)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(-width * 0.5),
                a[1].as_f64().unwrap_or(-depth * 0.5),
            ]
        })
        .unwrap_or([-width * 0.5, -depth * 0.5]);
    let base_height = obj
        .get("base_height")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let mut waves: Vec<[f64; 4]> = Vec::new();
    if let Some(arr) = obj.get("waves").and_then(|v| v.as_array()) {
        for w in arr {
            let nums = w
                .as_array()
                .filter(|a| a.len() == 4)
                .with_context(|| format!("@{label} terrain wave must be [amp, fx, fy, phase]"))?;
            waves.push([
                nums[0].as_f64().unwrap_or(0.0),
                nums[1].as_f64().unwrap_or(0.0),
                nums[2].as_f64().unwrap_or(0.0),
                nums[3].as_f64().unwrap_or(0.0),
            ]);
        }
    }
    let low_col = obj
        .get("low_color")
        .and_then(|v| v.as_str())
        .map(parse_hex_color)
        .transpose()?
        .unwrap_or([0.23, 0.44, 0.21]);
    let mid_col = obj
        .get("mid_color")
        .and_then(|v| v.as_str())
        .map(parse_hex_color)
        .transpose()?
        .unwrap_or([0.36, 0.58, 0.25]);
    let high_col = obj
        .get("high_color")
        .and_then(|v| v.as_str())
        .map(parse_hex_color)
        .transpose()?
        .unwrap_or([0.55, 0.66, 0.30]);
    let slope_col = obj
        .get("slope_color")
        .and_then(|v| v.as_str())
        .map(parse_hex_color)
        .transpose()?
        .unwrap_or([0.45, 0.40, 0.30]);

    let max_amp: f64 = waves.iter().map(|w| w[0].abs()).sum::<f64>().max(1.0);

    let sample = |x: f64, y: f64| -> GameVertex {
        let mut h = base_height;
        let mut dhdx = 0.0;
        let mut dhdy = 0.0;
        for &[amp, fx, fy, phase] in &waves {
            let arg = x * fx + y * fy + phase;
            h += amp * arg.sin();
            let c = amp * arg.cos();
            dhdx += c * fx;
            dhdy += c * fy;
        }
        let normal = normalize3([-dhdx as f32, -dhdy as f32, 1.0]);
        let norm_h = ((h - base_height) / max_amp * 0.5 + 0.5).clamp(0.0, 1.0) as f32;
        let grass = if norm_h < 0.5 {
            lerp3(low_col, mid_col, norm_h * 2.0)
        } else {
            lerp3(mid_col, high_col, (norm_h - 0.5) * 2.0)
        };
        let steepness = (1.0 - normal[2]).clamp(0.0, 1.0);
        let slope_mix = ((steepness - 0.06) * 3.8).clamp(0.0, 0.80);
        // Layered meadow micro-variation (clover patches, sunlit grass tufts, wildflowers)
        let patch = ((x * 0.19).sin() * (y * 0.23).cos()) as f32 * 0.055;
        let fine = ((x * 0.63 + y * 0.51).sin() * (x * 0.41 - y * 0.77).cos()) as f32 * 0.04;
        let flower_hash = ((x * 1.31).sin() * (y * 1.73).cos() + (x * 0.89 - y * 1.13).sin()) as f32;
        let mut color = lerp3(grass, slope_col, slope_mix);
        color[0] = (color[0] + patch * 0.8 + fine * 0.7).clamp(0.0, 1.0);
        color[1] = (color[1] + patch * 1.1 + fine).clamp(0.0, 1.0);
        color[2] = (color[2] + patch * 0.5 + fine * 0.4).clamp(0.0, 1.0);
        if slope_mix < 0.2 && flower_hash > 1.62 {
            // Subtle sunlit yellow/white highland wildflower & heather specks
            color = lerp3(color, [0.94, 0.88, 0.46], 0.45);
        } else if slope_mix < 0.25 && flower_hash < -1.65 {
            color = lerp3(color, [0.68, 0.50, 0.74], 0.35);
        }
        GameVertex {
            pos: [x as f32, y as f32, h as f32],
            normal,
            color,
            emissive: 0.0,
        }
    };

    let grid_w = cols + 1;
    let grid_h = rows + 1;
    let mut grid = Vec::with_capacity(grid_w * grid_h);
    for r in 0..grid_h {
        let y = origin[1] + r as f64 * step;
        for c in 0..grid_w {
            let x = origin[0] + c as f64 * step;
            grid.push(sample(x, y));
        }
    }
    let mut vertices = Vec::with_capacity(cols * rows * 6);
    for r in 0..rows {
        for c in 0..cols {
            let i00 = r * grid_w + c;
            let i10 = r * grid_w + c + 1;
            let i01 = (r + 1) * grid_w + c;
            let i11 = (r + 1) * grid_w + c + 1;
            vertices.push(grid[i00].clone());
            vertices.push(grid[i10].clone());
            vertices.push(grid[i11].clone());
            vertices.push(grid[i00].clone());
            vertices.push(grid[i11].clone());
            vertices.push(grid[i01].clone());
        }
    }
    Ok(vertices)
}

fn compile_native_mesh(
    section: &Section,
    label: &str,
    scale: f32,
    offset: [f32; 3],
    rot_deg: [f32; 3],
    smooth: bool,
) -> Result<Vec<GameVertex>> {
    let raw_verts = section
        .series
        .get("vertices")
        .with_context(|| format!("@{label} needs vertices:"))?;
    let raw_tris = section
        .series
        .get("triangles")
        .with_context(|| format!("@{label} needs triangles:"))?;
    ensure!(
        (3..=MAX_GAME_MODEL_VERTICES).contains(&raw_verts.len()),
        "@{label} needs 3..={MAX_GAME_MODEL_VERTICES} vertices"
    );
    ensure!(
        (1..=MAX_GAME_MODEL_TRIANGLES).contains(&raw_tris.len()),
        "@{label} needs 1..={MAX_GAME_MODEL_TRIANGLES} triangles"
    );

    let mut positions = Vec::with_capacity(raw_verts.len());
    for value in raw_verts {
        let j = value_json(value);
        let arr = j
            .as_array()
            .filter(|a| a.len() == 3)
            .with_context(|| format!("@{label} vertex needs three numbers"))?;
        let mut p = [0.0_f32; 3];
        for (i, v) in arr.iter().enumerate() {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && n.abs() <= 512.0)
                .with_context(|| format!("@{label} vertex coordinate invalid"))?;
            p[i] = n as f32;
        }
        let (tp, _) = apply_transform(p, [0.0, 0.0, 1.0], scale, offset, rot_deg, false);
        positions.push(tp);
    }

    struct TriDef {
        idx: [usize; 3],
        colors: [[f32; 3]; 3],
        emissive: f32,
        face_normal: [f32; 3],
    }

    let mut tris = Vec::with_capacity(raw_tris.len());
    let mut accum_normals = vec![[0.0_f32; 3]; positions.len()];

    for value in raw_tris {
        let j = value_json(value);
        let fields = j
            .as_object()
            .with_context(|| format!("@{label} triangle must be an object"))?;
        let idx_arr = fields
            .get("vertices")
            .and_then(|v| v.as_array())
            .filter(|a| a.len() == 3)
            .with_context(|| format!("@{label} triangle needs vertices: [a, b, c]"))?;
        let mut idx = [0usize; 3];
        for (slot, v) in idx_arr.iter().enumerate() {
            let i = v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n < positions.len())
                .with_context(|| format!("@{label} triangle vertex index out of range"))?;
            idx[slot] = i;
        }
        let colors = if let Some(arr) = fields.get("colors").and_then(|v| v.as_array()) {
            ensure!(arr.len() == 3, "@{label} triangle colors needs 3 hex strings");
            [
                parse_hex_color(arr[0].as_str().unwrap_or("#ffffff"))?,
                parse_hex_color(arr[1].as_str().unwrap_or("#ffffff"))?,
                parse_hex_color(arr[2].as_str().unwrap_or("#ffffff"))?,
            ]
        } else {
            let col = fields
                .get("color")
                .and_then(|v| v.as_str())
                .with_context(|| format!("@{label} triangle needs color"))?;
            let c = parse_hex_color(col)?;
            [c, c, c]
        };
        let emissive = match fields.get("emissive") {
            None => 0.0,
            Some(serde_json::Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
            _ => bail!("@{label} triangle emissive must be boolean"),
        };
        let cross = cross3(
            sub3(positions[idx[1]], positions[idx[0]]),
            sub3(positions[idx[2]], positions[idx[0]]),
        );
        let area_sq = cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2];
        ensure!(area_sq > 1e-12, "@{label} has a degenerate triangle");
        let face_normal = normalize3(cross);
        if smooth {
            for &vi in &idx {
                accum_normals[vi][0] += cross[0];
                accum_normals[vi][1] += cross[1];
                accum_normals[vi][2] += cross[2];
            }
        }
        tris.push(TriDef {
            idx,
            colors,
            emissive,
            face_normal,
        });
    }

    let mut out = Vec::with_capacity(tris.len() * 3);
    for tri in tris {
        for slot in 0..3 {
            let vi = tri.idx[slot];
            let normal = if smooth {
                normalize3(accum_normals[vi])
            } else {
                tri.face_normal
            };
            out.push(GameVertex {
                pos: positions[vi],
                normal,
                color: tri.colors[slot],
                emissive: tri.emissive,
            });
        }
    }
    Ok(out)
}

pub fn compile_game_model(section: &Section) -> Result<GameModelMesh> {
    let label = section.path.join("/");
    ensure!(section.path.len() >= 2, "expected @GameModel/<name>");
    let allowed_kv = [
        "source",
        "terrain",
        "scale",
        "offset",
        "rotate",
        "y_up",
        "smooth",
        "color",
        "contact_shadow",
        "wind",
    ];
    ensure!(
        section.kv.keys().all(|k| allowed_kv.contains(&k.as_str()))
            && section
                .series
                .keys()
                .all(|k| k == "vertices" || k == "triangles")
            && section.records.is_empty()
            && section.mapper_config.is_none(),
        "unsupported property in @{label}"
    );

    let scale = match section.kv.get("scale") {
        None => 1.0_f32,
        Some(Value::Number(n)) if n.is_finite() && *n > 0.0 && *n <= 256.0 => *n as f32,
        _ => bail!("@{label} scale must be a positive number"),
    };
    let offset = match section.kv.get("offset") {
        None => [0.0; 3],
        Some(v) => parse_vec3(v, "offset")?,
    };
    let rot_deg = match section.kv.get("rotate") {
        None => [0.0; 3],
        Some(v) => parse_vec3(v, "rotate")?,
    };
    let y_up = match section.kv.get("y_up") {
        None => true,
        Some(Value::Bool(b)) => *b,
        _ => bail!("@{label} y_up must be a boolean"),
    };
    let smooth = match section.kv.get("smooth") {
        None => false,
        Some(Value::Bool(b)) => *b,
        _ => bail!("@{label} smooth must be a boolean"),
    };
    let tint = match section.kv.get("color") {
        None => None,
        Some(Value::String(s)) => Some(parse_hex_color(s)?),
        _ => bail!("@{label} color must be #rrggbb"),
    };
    let contact_shadow = match section.kv.get("contact_shadow") {
        None => None,
        Some(Value::Number(n)) if n.is_finite() && *n > 0.0 && *n <= 4.0 => Some(*n),
        _ => bail!("@{label} contact_shadow must be in (0, 4]"),
    };
    let wind = match section.kv.get("wind") {
        None => 0.0_f32,
        Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 && *n <= 2.0 => *n as f32,
        _ => bail!("@{label} wind must be in [0, 2]"),
    };

    let vertices = if let Some(source) = section.kv.get("source") {
        let path = source
            .as_str()
            .with_context(|| format!("@{label} source must be a path string"))?;
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            bail!("@{label}: glTF/GLB loading is not supported in browser-compiler wasm mode");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            load_gltf_model(
                path,
                section.source_file.as_deref(),
                scale,
                offset,
                rot_deg,
                y_up,
                tint,
            )?
        }
    } else if let Some(terrain) = section.kv.get("terrain") {
        compile_terrain(&value_json(terrain), &label)?
    } else {
        compile_native_mesh(section, &label, scale, offset, rot_deg, smooth)?
    };

    Ok(GameModelMesh {
        vertices,
        contact_shadow,
        wind,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn compiles_smooth_native_mesh_and_rolling_terrain() {
        let src = r##"
@GameModel/hills
terrain = {"width":20,"depth":20,"step":2,"waves":[[2.0,0.1,0.1,0.0]],"low_color":"#3a6630","mid_color":"#588c3e","high_color":"#8ea64a","slope_color":"#6e634c"}

@GameModel/pyramid
smooth = true
vertices:
    [-1, -1, 0]
    [1, -1, 0]
    [1, 1, 0]
    [-1, 1, 0]
    [0, 0, 2]
triangles:
    {"vertices":[0,1,4],"color":"#c2a378"}
    {"vertices":[1,2,4],"color":"#c2a378"}
    {"vertices":[2,3,4],"color":"#c2a378"}
    {"vertices":[3,0,4],"color":"#c2a378"}
"##;
        let doc = crate::rune_parser::parse_rune(src).unwrap();
        let compiled = crate::apps::guppie::native_models::compile(&doc).unwrap();
        let hills = compiled.game_models.get("hills").expect("hills terrain");
        assert_eq!(hills.vertices.len(), 10 * 10 * 6);
        let pyr = compiled.game_models.get("pyramid").expect("pyramid mesh");
        assert_eq!(pyr.vertices.len(), 12);
        // Apex vertex normal should point straight up (+Z) due to smooth averaging
        let apex_n = pyr.vertices[2].normal;
        assert!(apex_n[2] > 0.99, "expected upward apex normal, got {apex_n:?}");
    }
}
