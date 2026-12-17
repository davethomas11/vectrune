//! Compile named state-to-buffer bindings into direct native writes.

use super::native_logic::{field as state_field, CompiledLogic, Type};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct Buffer {
    pub name: String,
    pub count: u32,
    pub stride: u32,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub buffer: String,
    pub offset: u64,
    pub state: Vec<String>,
}

impl Binding {
    /// Encode values from a runtime state snapshot using the same f32 layout as
    /// the generated native uploader.
    pub fn encode(&self, state: &serde_json::Value) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.state.len() * 4);
        for path in &self.state {
            let number = state_value(state, path)?
                .as_f64()
                .with_context(|| format!("state {path} must be a number"))?;
            bytes.extend_from_slice(&(number as f32).to_ne_bytes());
        }
        Ok(bytes)
    }
}

pub fn state_value<'a>(state: &'a serde_json::Value, path: &str) -> Result<&'a serde_json::Value> {
    let mut value = state;
    let mut remaining = path;
    while !remaining.is_empty() {
        if let Some(after) = remaining.strip_prefix('.') {
            remaining = after;
        }
        if let Some(after) = remaining.strip_prefix('[') {
            let (index, rest) = after.split_once(']').context("invalid state index")?;
            let index: usize = index.parse().context("invalid state index")?;
            value = value
                .get(index)
                .with_context(|| format!("missing state {path}"))?;
            remaining = rest;
        } else {
            let end = remaining.find(['.', '[']).unwrap_or(remaining.len());
            ensure!(end > 0, "invalid state path {path}");
            value = value
                .get(&remaining[..end])
                .with_context(|| format!("missing state {path}"))?;
            remaining = &remaining[end..];
        }
    }
    Ok(value)
}

fn layout(ty: &str) -> Result<(u32, u32, usize)> {
    match ty {
        "f32" | "u32" | "i32" => Ok((4, 4, 1)),
        "vec2f" => Ok((8, 8, 2)),
        "vec3f" => Ok((16, 12, 3)),
        "vec4f" => Ok((16, 16, 4)),
        _ => bail!("unsupported GPU field type {ty}"),
    }
}

/// Validate and resolve each `buffer[index].field = [numeric_state, ...]` binding.
pub fn plan(
    logic: &CompiledLogic,
    buffers: &[Buffer],
    bindings: &[String],
) -> Result<Vec<Binding>> {
    let mut targets = BTreeSet::new();
    let mut resolved = Vec::new();
    for row in bindings {
        let (target, values) = row.split_once('=').context("GPU binding requires =")?;
        let target = target.trim();
        let (buffer, suffix) = target
            .split_once('[')
            .context("GPU binding requires buffer[index].field")?;
        let (index, field) = suffix
            .split_once("].")
            .context("GPU binding requires buffer[index].field")?;
        let index: u32 = index
            .parse()
            .context("GPU binding index must be an unsigned integer")?;
        let buffer = buffers
            .iter()
            .find(|item| item.name == buffer)
            .with_context(|| format!("unknown GPU buffer {buffer}"))?;
        ensure!(
            index < buffer.count,
            "GPU binding index is outside buffer {}",
            buffer.name
        );
        ensure!(
            targets.insert((buffer.name.clone(), index, field.to_owned())),
            "duplicate GPU binding {target}"
        );
        let mut offset = 0u32;
        let mut selected = None;
        for (name, ty) in &buffer.fields {
            let (align, size, components) = layout(ty)?;
            offset = offset
                .checked_add(align - 1)
                .context("GPU field offset overflow")?
                / align
                * align;
            if name == field {
                ensure!(
                    ty == "f32" || ty.starts_with("vec"),
                    "GPU binding {target} must use floating-point fields"
                );
                selected = Some((offset, components));
            }
            offset = offset
                .checked_add(size)
                .context("GPU field offset overflow")?;
        }
        let (field_offset, components) =
            selected.with_context(|| format!("unknown GPU field {target}"))?;
        ensure!(
            field_offset
                .checked_add(4 * components as u32)
                .is_some_and(|end| end <= buffer.stride),
            "GPU field exceeds buffer stride"
        );
        let offset = u64::from(index) * u64::from(buffer.stride) + u64::from(field_offset);
        let values = values
            .trim()
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .context("GPU binding values must be a list")?;
        let values: Vec<_> = values.split(',').map(str::trim).collect();
        ensure!(
            values.len() == components,
            "GPU binding {target} requires {components} state values"
        );
        for value in &values {
            ensure!(
                logic.state.get(*value) == Some(&Type::Number),
                "GPU binding {target} requires numeric state, found {value}"
            );
        }
        resolved.push(Binding {
            buffer: buffer.name.clone(),
            offset,
            state: values.into_iter().map(str::to_owned).collect(),
        });
    }
    ensure!(!bindings.is_empty(), "at least one GPU binding is required");
    Ok(resolved)
}

/// Compile the same validated binding plan used by runtime consumers.
pub fn compile(logic: &CompiledLogic, buffers: &[Buffer], bindings: &[String]) -> Result<String> {
    let mut writes = String::new();
    for binding in plan(logic, buffers, bindings)? {
        let components = binding.state.len();
        let expressions = binding
            .state
            .iter()
            .map(|name| format!("{} as f32", state_field(name)))
            .collect::<Vec<_>>()
            .join(", ");
        writes.push_str(&format!(
            "{{ let values: [f32; {components}] = [{expressions}]; let mut bytes = [0u8; {size}]; for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {{ slot.copy_from_slice(&value.to_ne_bytes()); }} upload({name:?}, {offset}, &bytes).map_err(host::SnapshotError::Upload)?; }}\n",
            size = components * 4, name = binding.buffer, offset = binding.offset
        ));
    }
    Ok(format!("impl host::Snapshot for State {{ fn upload<E>(&self, mut upload: impl FnMut(&str, u64, &[u8]) -> Result<(), E>) -> Result<(), host::SnapshotError<E>> {{\n{writes}Ok(()) }} }}\n"))
}
