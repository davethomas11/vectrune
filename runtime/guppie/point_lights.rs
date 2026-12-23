//! Shared validation and packing for native 3D point lights.

pub const LIMIT: usize = 8;
const ERROR: &str =
    "3D point light needs finite x/y/z, radius in (0, 64], intensity in [0, 1], and an RGB color";

pub fn color_string(value: &str) -> Result<u32, String> {
    let bytes = value.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' || !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err(ERROR.into());
    }
    u32::from_str_radix(&value[1..], 16).map_err(|_| ERROR.into())
}

pub fn color_number(value: f64) -> Result<u32, String> {
    if !value.is_finite() || value.fract() != 0.0 || !(0.0..=0xffffff as f64).contains(&value) {
        return Err(ERROR.into());
    }
    Ok(value as u32)
}

pub fn pack(
    x: f64,
    y: f64,
    z: f64,
    radius: f64,
    intensity: f64,
    rgb: u32,
) -> Result<[f64; 8], String> {
    if [x, y, z, radius, intensity].iter().any(|n| !n.is_finite())
        || [x, y, z].iter().any(|n| !(*n as f32).is_finite())
        || radius <= 0.0
        || radius > 64.0
        || radius as f32 == 0.0
        || !(0.0..=1.0).contains(&intensity)
        || rgb > 0xffffff
    {
        return Err(ERROR.into());
    }
    Ok([
        x,
        y,
        z,
        radius,
        ((rgb >> 16) & 255) as f64,
        ((rgb >> 8) & 255) as f64,
        (rgb & 255) as f64,
        intensity,
    ])
}
