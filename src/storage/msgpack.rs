//! Minimal spec-compliant MessagePack codec over `serde_json::Value`.
//! Wire-compatible with `rmp_serde::to_vec_named` for JSON-model types.

use anyhow::{bail, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Number, Value};

pub fn to_vec_named<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let json = serde_json::to_value(value)?;
    let mut out = Vec::new();
    encode_value(&json, &mut out)?;
    Ok(out)
}

pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let mut pos = 0;
    let value = decode_value(bytes, &mut pos, 0)?;
    if pos != bytes.len() {
        bail!("trailing bytes in MessagePack payload");
    }
    Ok(serde_json::from_value(value)?)
}

fn encode_value(value: &Value, out: &mut Vec<u8>) -> Result<()> {
    match value {
        Value::Null => out.push(0xc0),
        Value::Bool(false) => out.push(0xc2),
        Value::Bool(true) => out.push(0xc3),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                encode_uint(u, out);
            } else if let Some(i) = n.as_i64() {
                encode_int(i, out);
            } else if let Some(f) = n.as_f64() {
                out.push(0xcb);
                out.extend_from_slice(&f.to_be_bytes());
            } else {
                bail!("unsupported number in MessagePack");
            }
        }
        Value::String(s) => encode_str(s, out)?,
        Value::Array(arr) => {
            let len = arr.len();
            if len <= 15 {
                out.push(0x90 | (len as u8));
            } else if len <= u16::MAX as usize {
                out.push(0xdc);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else if len <= u32::MAX as usize {
                out.push(0xdd);
                out.extend_from_slice(&(len as u32).to_be_bytes());
            } else {
                bail!("MessagePack array too large");
            }
            for item in arr {
                encode_value(item, out)?;
            }
        }
        Value::Object(map) => {
            let len = map.len();
            if len <= 15 {
                out.push(0x80 | (len as u8));
            } else if len <= u16::MAX as usize {
                out.push(0xde);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else if len <= u32::MAX as usize {
                out.push(0xdf);
                out.extend_from_slice(&(len as u32).to_be_bytes());
            } else {
                bail!("MessagePack map too large");
            }
            for (k, v) in map {
                encode_str(k, out)?;
                encode_value(v, out)?;
            }
        }
    }
    Ok(())
}

fn encode_uint(u: u64, out: &mut Vec<u8>) {
    if u <= 0x7f {
        out.push(u as u8);
    } else if u <= u8::MAX as u64 {
        out.push(0xcc);
        out.push(u as u8);
    } else if u <= u16::MAX as u64 {
        out.push(0xcd);
        out.extend_from_slice(&(u as u16).to_be_bytes());
    } else if u <= u32::MAX as u64 {
        out.push(0xce);
        out.extend_from_slice(&(u as u32).to_be_bytes());
    } else {
        out.push(0xcf);
        out.extend_from_slice(&u.to_be_bytes());
    }
}

fn encode_int(i: i64, out: &mut Vec<u8>) {
    if i >= 0 {
        encode_uint(i as u64, out);
    } else if i >= -32 {
        out.push(i as i8 as u8);
    } else if i >= i8::MIN as i64 {
        out.push(0xd0);
        out.push(i as i8 as u8);
    } else if i >= i16::MIN as i64 {
        out.push(0xd1);
        out.extend_from_slice(&(i as i16).to_be_bytes());
    } else if i >= i32::MIN as i64 {
        out.push(0xd2);
        out.extend_from_slice(&(i as i32).to_be_bytes());
    } else {
        out.push(0xd3);
        out.extend_from_slice(&i.to_be_bytes());
    }
}

fn encode_str(s: &str, out: &mut Vec<u8>) -> Result<()> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len <= 31 {
        out.push(0xa0 | (len as u8));
    } else if len <= u8::MAX as usize {
        out.push(0xd9);
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(0xda);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else if len <= u32::MAX as usize {
        out.push(0xdb);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    } else {
        bail!("MessagePack string too large");
    }
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_bytes<'a>(buf: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8]> {
    let end = pos
        .checked_add(n)
        .ok_or_else(|| anyhow::anyhow!("MessagePack length overflow"))?;
    if end > buf.len() {
        bail!("unexpected end of MessagePack input");
    }
    let slice = &buf[*pos..end];
    *pos = end;
    Ok(slice)
}

fn read_u8(buf: &[u8], pos: &mut usize) -> Result<u8> {
    Ok(read_bytes(buf, pos, 1)?[0])
}

fn read_u16(buf: &[u8], pos: &mut usize) -> Result<u16> {
    Ok(u16::from_be_bytes(read_bytes(buf, pos, 2)?.try_into()?))
}

fn read_u32(buf: &[u8], pos: &mut usize) -> Result<u32> {
    Ok(u32::from_be_bytes(read_bytes(buf, pos, 4)?.try_into()?))
}

fn read_u64(buf: &[u8], pos: &mut usize) -> Result<u64> {
    Ok(u64::from_be_bytes(read_bytes(buf, pos, 8)?.try_into()?))
}

fn decode_str(buf: &[u8], pos: &mut usize, len: usize) -> Result<String> {
    let slice = read_bytes(buf, pos, len)?;
    Ok(std::str::from_utf8(slice)?.to_string())
}

fn decode_value(buf: &[u8], pos: &mut usize, depth: usize) -> Result<Value> {
    if depth > 128 {
        bail!("MessagePack nesting depth exceeded");
    }
    let tag = read_u8(buf, pos)?;
    match tag {
        0x00..=0x7f => Ok(Value::Number(Number::from(tag))),
        0xe0..=0xff => Ok(Value::Number(Number::from(tag as i8))),
        0xa0..=0xbf => Ok(Value::String(decode_str(buf, pos, (tag & 0x1f) as usize)?)),
        0x90..=0x9f => decode_array(buf, pos, (tag & 0x0f) as usize, depth + 1),
        0x80..=0x8f => decode_map(buf, pos, (tag & 0x0f) as usize, depth + 1),
        0xc0 => Ok(Value::Null),
        0xc2 => Ok(Value::Bool(false)),
        0xc3 => Ok(Value::Bool(true)),
        0xc4 => {
            let len = read_u8(buf, pos)? as usize;
            let bytes = read_bytes(buf, pos, len)?;
            Ok(Value::Array(bytes.iter().map(|&b| Value::from(b)).collect()))
        }
        0xc5 => {
            let len = read_u16(buf, pos)? as usize;
            let bytes = read_bytes(buf, pos, len)?;
            Ok(Value::Array(bytes.iter().map(|&b| Value::from(b)).collect()))
        }
        0xc6 => {
            let len = read_u32(buf, pos)? as usize;
            let bytes = read_bytes(buf, pos, len)?;
            Ok(Value::Array(bytes.iter().map(|&b| Value::from(b)).collect()))
        }
        0xca => {
            let f = f32::from_be_bytes(read_bytes(buf, pos, 4)?.try_into()?) as f64;
            Ok(Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null))
        }
        0xcb => {
            let f = f64::from_be_bytes(read_bytes(buf, pos, 8)?.try_into()?);
            Ok(Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null))
        }
        0xcc => Ok(Value::Number(Number::from(read_u8(buf, pos)?))),
        0xcd => Ok(Value::Number(Number::from(read_u16(buf, pos)?))),
        0xce => Ok(Value::Number(Number::from(read_u32(buf, pos)?))),
        0xcf => Ok(Value::Number(Number::from(read_u64(buf, pos)?))),
        0xd0 => Ok(Value::Number(Number::from(read_u8(buf, pos)? as i8))),
        0xd1 => Ok(Value::Number(Number::from(read_u16(buf, pos)? as i16))),
        0xd2 => Ok(Value::Number(Number::from(read_u32(buf, pos)? as i32))),
        0xd3 => Ok(Value::Number(Number::from(read_u64(buf, pos)? as i64))),
        0xd9 => {
            let len = read_u8(buf, pos)? as usize;
            Ok(Value::String(decode_str(buf, pos, len)?))
        }
        0xda => {
            let len = read_u16(buf, pos)? as usize;
            Ok(Value::String(decode_str(buf, pos, len)?))
        }
        0xdb => {
            let len = read_u32(buf, pos)? as usize;
            Ok(Value::String(decode_str(buf, pos, len)?))
        }
        0xdc => {
            let len = read_u16(buf, pos)? as usize;
            decode_array(buf, pos, len, depth + 1)
        }
        0xdd => {
            let len = read_u32(buf, pos)? as usize;
            decode_array(buf, pos, len, depth + 1)
        }
        0xde => {
            let len = read_u16(buf, pos)? as usize;
            decode_map(buf, pos, len, depth + 1)
        }
        0xdf => {
            let len = read_u32(buf, pos)? as usize;
            decode_map(buf, pos, len, depth + 1)
        }
        other => bail!("unsupported MessagePack tag 0x{other:02x}"),
    }
}

fn decode_array(buf: &[u8], pos: &mut usize, len: usize, depth: usize) -> Result<Value> {
    let mut items = Vec::with_capacity(len.min(1024));
    for _ in 0..len {
        items.push(decode_value(buf, pos, depth)?);
    }
    Ok(Value::Array(items))
}

fn decode_map(buf: &[u8], pos: &mut usize, len: usize, depth: usize) -> Result<Value> {
    let mut map = Map::with_capacity(len.min(1024));
    for _ in 0..len {
        let key = match decode_value(buf, pos, depth)? {
            Value::String(s) => s,
            other => bail!("expected string key in MessagePack map, got {other}"),
        };
        let val = decode_value(buf, pos, depth)?;
        map.insert(key, val);
    }
    Ok(Value::Object(map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn msgpack_roundtrips_all_json_types_and_widths() {
        let long_str = "x".repeat(300);
        let big_arr: Vec<i64> = (-20..20).collect();
        let mut big_map = Map::new();
        for i in 0..20 {
            big_map.insert(format!("k{i}"), json!(i * 1000));
        }
        let sample = json!({
            "null": null,
            "bools": [true, false],
            "ints": [-1, -32, -100, -10000, -100000, 0, 127, 250, 40000, 1000000, 9000000000i64],
            "float": 3.5,
            "str": "short",
            "long": long_str,
            "arr": big_arr,
            "map": big_map
        });
        let encoded = to_vec_named(&sample).unwrap();
        let decoded: Value = from_slice(&encoded).unwrap();
        assert_eq!(decoded, sample);
    }

    #[test]
    fn msgpack_rejects_truncated_and_trailing_bytes() {
        let mut bytes = to_vec_named(&json!({"a": 1})).unwrap();
        assert!(from_slice::<Value>(&bytes[..bytes.len() - 1]).is_err());
        bytes.push(0x00);
        assert!(from_slice::<Value>(&bytes).is_err());
    }
}
