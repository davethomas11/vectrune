//! Compile named state-to-buffer bindings into direct native writes.

use super::native_logic::{CompiledLogic, Type};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct Buffer {
    pub name: String,
    pub count: u32,
    pub stride: u32,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Binding {
    pub buffer: String,
    pub offset: u64,
    pub state: Vec<String>,
    pub collection: Option<CollectionBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CollectionBinding {
    pub root: String,
    pub fields: Vec<String>,
    pub capacity: u32,
    pub stride: u32,
    pub dynamic: bool,
    pub fixed_len: usize,
}

impl Binding {
    /// Encode values from a runtime state snapshot using the same f32 layout as
    /// the generated native uploader.
    pub fn encode(&self, state: &serde_json::Value) -> Result<Vec<u8>> {
        ensure!(
            self.collection.is_none(),
            "collection binding requires multiple writes"
        );
        let mut bytes = Vec::with_capacity(self.state.len() * 4);
        for path in &self.state {
            let number = if let Some(root) = path.strip_suffix(".length") {
                let value = state_value(state, root)?;
                if let Some(items) = value.as_array() {
                    items.len() as f64
                } else {
                    state_value(state, path)?
                        .as_f64()
                        .with_context(|| format!("state {path} must be a number"))?
                }
            } else {
                state_value(state, path)?
                    .as_f64()
                    .with_context(|| format!("state {path} must be a number"))?
            };
            bytes.extend_from_slice(&(number as f32).to_ne_bytes());
        }
        Ok(bytes)
    }

    pub fn encode_writes(&self, state: &serde_json::Value) -> Result<Vec<(u64, Vec<u8>)>> {
        let Some(collection) = &self.collection else {
            return Ok(vec![(self.offset, self.encode(state)?)]);
        };
        let items = state_value(state, &collection.root)?
            .as_array()
            .with_context(|| format!("{} must be an array", collection.root))?;
        ensure!(
            items.len() <= collection.capacity as usize,
            "{} length {} exceeds GPU buffer {} capacity {}",
            collection.root,
            items.len(),
            self.buffer,
            collection.capacity
        );
        if !collection.dynamic {
            ensure!(
                items.len() == collection.fixed_len,
                "invalid fixed array {}",
                collection.root
            );
        }
        let mut writes = Vec::with_capacity(collection.capacity as usize);
        for index in 0..collection.capacity as usize {
            let mut bytes = Vec::with_capacity(collection.fields.len() * 4);
            for field in &collection.fields {
                let value = if let Some(item) = items.get(index) {
                    item.get(field)
                        .and_then(serde_json::Value::as_f64)
                        .with_context(|| {
                            format!("{}.{} must be a number", collection.root, field)
                        })? as f32
                } else {
                    0.0
                };
                bytes.extend_from_slice(&value.to_ne_bytes());
            }
            writes.push((
                self.offset + index as u64 * u64::from(collection.stride),
                bytes,
            ));
        }
        Ok(writes)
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
    let mut wildcard_targets = BTreeSet::new();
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
        let wildcard = index.is_empty();
        let index: u32 = if wildcard {
            0
        } else {
            index
                .parse()
                .context("GPU binding index must be an unsigned integer")?
        };
        let buffer = buffers
            .iter()
            .find(|item| item.name == buffer)
            .with_context(|| format!("unknown GPU buffer {buffer}"))?;
        ensure!(
            index < buffer.count,
            "GPU binding index is outside buffer {}",
            buffer.name
        );
        if wildcard {
            ensure!(
                !targets
                    .iter()
                    .any(
                        |(name, _, item_field): &(String, u32, String)| name == &buffer.name
                            && item_field == field
                    )
                    && wildcard_targets.insert((buffer.name.clone(), field.to_owned())),
                "duplicate GPU binding {target}"
            );
        } else {
            ensure!(
                !wildcard_targets.contains(&(buffer.name.clone(), field.to_owned()))
                    && targets.insert((buffer.name.clone(), index, field.to_owned())),
                "duplicate GPU binding {target}"
            );
        }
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
                !value
                    .strip_suffix(".length")
                    .is_some_and(|root| logic.omitted_empty_arrays.contains(root)),
                "GPU binding {target} cannot address potentially absent array fields"
            );
            ensure!(
                !logic
                    .implicit_model_collections
                    .iter()
                    .chain(&logic.implicit_generic_collections)
                    .any(|root| {
                        *value == format!("{root}.length") || value.starts_with(&format!("{root}["))
                    }),
                "GPU binding {target} cannot address implicit collections"
            );
            ensure!(
                !logic
                    .nullable_records
                    .keys()
                    .any(|root| value.starts_with(&format!("{root}."))),
                "GPU binding {target} cannot address nullable record state"
            );
        }
        if wildcard {
            let mut root = None;
            let mut fields = Vec::new();
            for value in &values {
                let (name, member) = value
                    .split_once("[].")
                    .context("collection binding values require collection[].field")?;
                ensure!(
                    !name.is_empty() && !member.is_empty() && !member.contains(['.', '[', ']']),
                    "collection binding requires flat object fields"
                );
                ensure!(
                    root.is_none_or(|r| r == name),
                    "collection binding must use one collection"
                );
                root = Some(name);
                fields.push(member.to_owned());
            }
            let root = root.context("collection binding requires a collection")?;
            let dynamic = logic.dynamic_collections.contains(root);
            let fixed_len = if dynamic {
                0
            } else {
                logic
                    .structured
                    .get(root)
                    .and_then(|v| v.as_array())
                    .filter(|items| !items.is_empty())
                    .with_context(|| format!("{root} must be a state object array"))?
                    .len()
            };
            ensure!(
                fixed_len <= buffer.count as usize,
                "{root} exceeds GPU buffer {} capacity {}",
                buffer.name,
                buffer.count
            );
            for member in &fields {
                let count = if dynamic { 1 } else { fixed_len };
                for index in 0..count {
                    ensure!(
                        logic.state.get(&format!("{root}[{index}].{member}"))
                            == Some(&Type::Number),
                        "collection binding requires numeric field {root}[{index}].{member}"
                    );
                }
            }
            resolved.push(Binding {
                buffer: buffer.name.clone(),
                offset: u64::from(field_offset),
                state: values.into_iter().map(str::to_owned).collect(),
                collection: Some(CollectionBinding {
                    root: root.to_owned(),
                    fields,
                    capacity: buffer.count,
                    stride: buffer.stride,
                    dynamic,
                    fixed_len,
                }),
            });
            continue;
        }
        for value in &values {
            ensure!(
                !logic
                    .dynamic_collections
                    .iter()
                    .any(|name| { value.starts_with(&format!("{name}[")) }),
                "GPU binding {target} cannot address dynamic collection state"
            );
            ensure!(
                logic.state.get(*value) == Some(&Type::Number)
                    || value.strip_suffix(".length").is_some_and(|root| {
                        logic
                            .structured
                            .get(root)
                            .and_then(|v| v.as_array())
                            .is_some_and(|items| !items.is_empty())
                    }),
                "GPU binding {target} requires numeric state, found {value}"
            );
        }
        resolved.push(Binding {
            buffer: buffer.name.clone(),
            offset,
            state: values.into_iter().map(str::to_owned).collect(),
            collection: None,
        });
    }
    ensure!(!bindings.is_empty(), "at least one GPU binding is required");
    Ok(resolved)
}

/// Compile the same validated binding plan used by runtime consumers.
pub fn compile(logic: &CompiledLogic, buffers: &[Buffer], bindings: &[String]) -> Result<String> {
    let mut writes = String::new();
    let mut checks = String::new();
    for binding in plan(logic, buffers, bindings)? {
        if let Some(collection) = &binding.collection {
            let root = &collection.root;
            let capacity = collection.capacity;
            let stride = collection.stride;
            if collection.dynamic {
                checks.push_str(&format!(
                    "if self.f_{root}.len() > {capacity} {{ return Err(format!({:?}, self.f_{root}.len())); }}\n",
                    format!("{root} length {{}} exceeds GPU buffer {} capacity {capacity}", binding.buffer)
                ));
            }
            let values = collection
                .fields
                .iter()
                .map(|field| {
                    if logic.shared_collections.contains(root) {
                        format!("item.borrow().f_{field} as f32")
                    } else {
                        format!("item.f_{field} as f32")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let components = collection.fields.len();
            if collection.dynamic {
                writes.push_str(&format!(
                    "for index in 0..{capacity}usize {{ let values: [f32; {components}] = if let Some(item) = self.f_{root}.get(index) {{ [{values}] }} else {{ [0.0; {components}] }}; let mut bytes = [0u8; {size}]; for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {{ slot.copy_from_slice(&value.to_ne_bytes()); }} upload({name:?}, {offset} + index as u64 * {stride}, &bytes).map_err(host::SnapshotError::Upload)?; }}\n",
                    size = components * 4, name = binding.buffer, offset = binding.offset
                ));
            } else {
                for index in 0..collection.fixed_len {
                    let values = collection
                        .fields
                        .iter()
                        .map(|field| format!("self.f_{root}.{index}.f_{field} as f32"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    writes.push_str(&format!(
                        "{{ let values: [f32; {components}] = [{values}]; let mut bytes = [0u8; {size}]; for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {{ slot.copy_from_slice(&value.to_ne_bytes()); }} upload({name:?}, {offset}, &bytes).map_err(host::SnapshotError::Upload)?; }}\n",
                        size = components * 4, name = binding.buffer, offset = binding.offset + index as u64 * u64::from(stride)
                    ));
                }
                if collection.fixed_len < capacity as usize {
                    writes.push_str(&format!(
                        "for index in {}..{capacity}usize {{ upload({:?}, {} + index as u64 * {stride}, &[0u8; {}]).map_err(host::SnapshotError::Upload)?; }}\n",
                        collection.fixed_len, binding.buffer, binding.offset, components * 4
                    ));
                }
            }
            continue;
        }
        let components = binding.state.len();
        let expressions = binding
            .state
            .iter()
            .map(|name| {
                if let Some(root) = name.strip_suffix(".length") {
                    if logic.dynamic_collections.contains(root) {
                        return format!("self.f_{root}.len() as f32");
                    }
                    if let Some(items) = logic.structured.get(root).and_then(|v| v.as_array()) {
                        return format!("{} as f32", items.len());
                    }
                }
                format!("{} as f32", logic.state_field(name))
            })
            .collect::<Vec<_>>()
            .join(", ");
        writes.push_str(&format!(
            "{{ let values: [f32; {components}] = [{expressions}]; let mut bytes = [0u8; {size}]; for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {{ slot.copy_from_slice(&value.to_ne_bytes()); }} upload({name:?}, {offset}, &bytes).map_err(host::SnapshotError::Upload)?; }}\n",
            size = components * 4, name = binding.buffer, offset = binding.offset
        ));
    }
    Ok(format!("impl host::Snapshot for State {{ fn validate(&self) -> Result<(), String> {{\n{checks} Ok(()) }} fn upload<E>(&self, mut upload: impl FnMut(&str, u64, &[u8]) -> Result<(), E>) -> Result<(), host::SnapshotError<E>> {{\n<Self as host::Snapshot>::validate(self).map_err(host::SnapshotError::Invalid)?;\n{writes}Ok(()) }} }}\n"))
}
