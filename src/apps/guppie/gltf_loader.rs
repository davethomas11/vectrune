//! Lightweight glTF 2.0 / GLB triangle-mesh loader.
//! Supports positions, normals, vertex colors (`COLOR_0`), indices,
//! `baseColorFactor`, `emissiveFactor`, and hierarchical node transforms.

use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::path::Path;

pub(crate) struct GltfDocument {
    pub json: Value,
    pub buffers: Vec<Vec<u8>>,
}

pub(crate) fn import_gltf(path: &Path) -> Result<GltfDocument> {
    let raw = std::fs::read(path)
        .with_context(|| format!("failed to read glTF/GLB file {}", path.display()))?;
    let (json_bytes, bin_chunk): (&[u8], Option<Vec<u8>>) =
        if raw.len() >= 12 && &raw[0..4] == b"glTF" {
            let version = u32::from_le_bytes(raw[4..8].try_into()?);
            ensure!(version == 2, "unsupported GLB version {version}");
            let mut offset = 12usize;
            let mut json_slice: Option<&[u8]> = None;
            let mut bin_slice: Option<Vec<u8>> = None;
            while offset + 8 <= raw.len() {
                let chunk_len = u32::from_le_bytes(raw[offset..offset + 4].try_into()?) as usize;
                let chunk_type = u32::from_le_bytes(raw[offset + 4..offset + 8].try_into()?);
                offset += 8;
                ensure!(offset + chunk_len <= raw.len(), "truncated GLB chunk");
                let data = &raw[offset..offset + chunk_len];
                match chunk_type {
                    0x4E4F534A => json_slice = Some(data),
                    0x004E4942 => bin_slice = Some(data.to_vec()),
                    _ => {}
                }
                offset += chunk_len;
            }
            (
                json_slice.context("GLB file missing JSON chunk")?,
                bin_slice,
            )
        } else {
            (raw.as_slice(), None)
        };

    let json: Value = serde_json::from_slice(json_bytes).context("invalid glTF JSON")?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut buffers = Vec::new();
    if let Some(bufs) = json.get("buffers").and_then(Value::as_array) {
        for (idx, buf) in bufs.iter().enumerate() {
            if let Some(uri) = buf.get("uri").and_then(Value::as_str) {
                if let Some((_, b64)) = uri.split_once(";base64,") {
                    let decoded = crate::util::base64::decode_standard(b64)
                        .map_err(|e| anyhow::anyhow!("invalid glTF data URI base64: {e}"))?;
                    buffers.push(decoded);
                } else {
                    let buf_path = base_dir.join(uri);
                    let bytes = std::fs::read(&buf_path).with_context(|| {
                        format!("failed to read glTF buffer {}", buf_path.display())
                    })?;
                    buffers.push(bytes);
                }
            } else if idx == 0 {
                if let Some(bin) = &bin_chunk {
                    buffers.push(bin.clone());
                } else {
                    bail!("glTF buffer 0 has no URI and no GLB BIN chunk");
                }
            } else {
                bail!("glTF buffer {idx} missing URI");
            }
        }
    }

    Ok(GltfDocument { json, buffers })
}

pub(crate) fn node_matrix(node: &Value) -> [[f32; 4]; 4] {
    if let Some(arr) = node.get("matrix").and_then(Value::as_array) {
        if arr.len() == 16 {
            let mut m = [[0.0f32; 4]; 4];
            for col in 0..4 {
                for row in 0..4 {
                    m[col][row] = arr[col * 4 + row].as_f64().unwrap_or(0.0) as f32;
                }
            }
            return m;
        }
    }
    let t = read_vec3(node.get("translation"), [0.0, 0.0, 0.0]);
    let s = read_vec3(node.get("scale"), [1.0, 1.0, 1.0]);
    let q = read_vec4(node.get("rotation"), [0.0, 0.0, 0.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;

    [
        [(1.0 - 2.0 * (yy + zz)) * s[0], (2.0 * (xy + wz)) * s[0], (2.0 * (xz - wy)) * s[0], 0.0],
        [(2.0 * (xy - wz)) * s[1], (1.0 - 2.0 * (xx + zz)) * s[1], (2.0 * (yz + wx)) * s[1], 0.0],
        [(2.0 * (xz + wy)) * s[2], (2.0 * (yz - wx)) * s[2], (1.0 - 2.0 * (xx + yy)) * s[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

fn read_vec3(val: Option<&Value>, default: [f32; 3]) -> [f32; 3] {
    val.and_then(Value::as_array)
        .filter(|a| a.len() >= 3)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(default[0] as f64) as f32,
                a[1].as_f64().unwrap_or(default[1] as f64) as f32,
                a[2].as_f64().unwrap_or(default[2] as f64) as f32,
            ]
        })
        .unwrap_or(default)
}

fn read_vec4(val: Option<&Value>, default: [f32; 4]) -> [f32; 4] {
    val.and_then(Value::as_array)
        .filter(|a| a.len() >= 4)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(default[0] as f64) as f32,
                a[1].as_f64().unwrap_or(default[1] as f64) as f32,
                a[2].as_f64().unwrap_or(default[2] as f64) as f32,
                a[3].as_f64().unwrap_or(default[3] as f64) as f32,
            ]
        })
        .unwrap_or(default)
}

fn accessor_slice<'a>(doc: &'a GltfDocument, acc_idx: usize) -> Option<(&'a [u8], usize, usize, u64, &'a str)> {
    let acc = doc.json.get("accessors")?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = doc.json.get("bufferViews")?.get(bv_idx)?;
    let buf_idx = bv.get("buffer")?.as_u64()? as usize;
    let buf = doc.buffers.get(buf_idx)?;
    let bv_offset = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let acc_offset = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let count = acc.get("count")?.as_u64()? as usize;
    let comp_type = acc.get("componentType")?.as_u64()?;
    let acc_type = acc.get("type")?.as_str()?;
    let elem_size = match comp_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return None,
    } * match acc_type {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        _ => return None,
    };
    let stride = bv
        .get("byteStride")
        .and_then(Value::as_u64)
        .map(|s| s as usize)
        .unwrap_or(elem_size);
    let start = bv_offset.checked_add(acc_offset)?;
    if start > buf.len() {
        return None;
    }
    Some((&buf[start..], count, stride, comp_type, acc_type))
}

pub(crate) fn read_vec3_f32(doc: &GltfDocument, acc_idx: usize) -> Option<Vec<[f32; 3]>> {
    let (data, count, stride, comp_type, acc_type) = accessor_slice(doc, acc_idx)?;
    if comp_type != 5126 || acc_type != "VEC3" {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * stride;
        if off + 12 > data.len() {
            return None;
        }
        let x = f32::from_le_bytes(data[off..off + 4].try_into().ok()?);
        let y = f32::from_le_bytes(data[off + 4..off + 8].try_into().ok()?);
        let z = f32::from_le_bytes(data[off + 8..off + 12].try_into().ok()?);
        out.push([x, y, z]);
    }
    Some(out)
}

pub(crate) fn read_colors_rgb(doc: &GltfDocument, acc_idx: usize) -> Option<Vec<[f32; 3]>> {
    let (data, count, stride, comp_type, acc_type) = accessor_slice(doc, acc_idx)?;
    if acc_type != "VEC3" && acc_type != "VEC4" {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * stride;
        let rgb = match comp_type {
            5126 => {
                if off + 12 > data.len() {
                    return None;
                }
                [
                    f32::from_le_bytes(data[off..off + 4].try_into().ok()?),
                    f32::from_le_bytes(data[off + 4..off + 8].try_into().ok()?),
                    f32::from_le_bytes(data[off + 8..off + 12].try_into().ok()?),
                ]
            }
            5121 => {
                if off + 3 > data.len() {
                    return None;
                }
                [
                    data[off] as f32 / 255.0,
                    data[off + 1] as f32 / 255.0,
                    data[off + 2] as f32 / 255.0,
                ]
            }
            5123 => {
                if off + 6 > data.len() {
                    return None;
                }
                [
                    u16::from_le_bytes(data[off..off + 2].try_into().ok()?) as f32 / 65535.0,
                    u16::from_le_bytes(data[off + 2..off + 4].try_into().ok()?) as f32 / 65535.0,
                    u16::from_le_bytes(data[off + 4..off + 6].try_into().ok()?) as f32 / 65535.0,
                ]
            }
            _ => return None,
        };
        out.push(rgb);
    }
    Some(out)
}

pub(crate) fn read_indices(doc: &GltfDocument, acc_idx: usize) -> Option<Vec<usize>> {
    let (data, count, stride, comp_type, acc_type) = accessor_slice(doc, acc_idx)?;
    if acc_type != "SCALAR" {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * stride;
        let idx = match comp_type {
            5121 => *data.get(off)? as usize,
            5123 => u16::from_le_bytes(data.get(off..off + 2)?.try_into().ok()?) as usize,
            5125 => u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize,
            _ => return None,
        };
        out.push(idx);
    }
    Some(out)
}
