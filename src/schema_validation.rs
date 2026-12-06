//! Runtime verification of a JSON value against declared Rune schema fields.
extern crate alloc;

use alloc::{format, string::String};
use serde_json::Value;

pub(crate) const MAX_DEPTH: usize = 64;

/// The field provider supplies the fields of a checked schema in name order.
pub(crate) fn validate_value<'a, Fields>(
    value: &Value,
    schema: &str,
    fields: &impl Fn(&str) -> Fields,
    depth: usize,
) -> Result<(), String>
where
    Fields: IntoIterator<Item = (&'a str, &'a str)>,
{
    if depth > MAX_DEPTH {
        return Err("verify: value nesting exceeds limit".into());
    }
    let object = value
        .as_object()
        .ok_or_else(|| format!("verify: expected an object for schema `{schema}`"))?;
    for (field, kind) in fields(schema) {
        let field_value = object
            .get(field)
            .ok_or_else(|| format!("verify: missing field `{field}`"))?;
        let kind = kind.trim();
        if let Some(inner) = kind
            .strip_prefix('[')
            .and_then(|kind| kind.strip_suffix(']'))
        {
            let items = field_value
                .as_array()
                .ok_or_else(|| format!("verify: field `{field}` must be an array"))?;
            for item in items {
                validate_type(item, inner.trim(), field, fields, depth + 1)?;
            }
        } else {
            validate_type(field_value, kind, field, fields, depth + 1)?;
        }
    }
    Ok(())
}

fn validate_type<'a, Fields>(
    value: &Value,
    kind: &str,
    field: &str,
    fields: &impl Fn(&str) -> Fields,
    depth: usize,
) -> Result<(), String>
where
    Fields: IntoIterator<Item = (&'a str, &'a str)>,
{
    let matches = match kind {
        "string" => value.is_string(),
        "number" => value.is_number(),
        "bool" => value.is_boolean(),
        _ => return validate_value(value, kind, fields, depth),
    };
    if matches {
        Ok(())
    } else {
        Err(format!("verify: field `{field}` type mismatch"))
    }
}
