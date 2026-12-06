//! Shared operations for a single persistent JSON object. The host holds the
//! file lock across execution, including the read and replace of a patch.
extern crate alloc;

use alloc::vec::Vec;
use serde_json::Value;

pub(crate) const LIMIT: usize = 4096;

#[derive(Clone, Copy)]
#[repr(u32)]
pub(crate) enum Operation {
    Get,
    Create,
    Put,
    Patch,
    Delete,
}

impl Operation {
    pub(crate) const fn has_body(self) -> bool {
        matches!(self, Self::Create | Self::Put | Self::Patch)
    }
}

pub(crate) struct Failed(pub u16, pub &'static str);
pub(crate) const IO_ERROR: Failed = Failed(500, "json.store: storage unavailable");

pub(crate) trait FileStore {
    fn read(&self, output: &mut [u8]) -> Result<Option<usize>, Failed>;
    fn replace(&self, bytes: &[u8]) -> Result<(), Failed>;
    fn delete(&self) -> Result<bool, Failed>;
}

pub(crate) fn apply(
    store: &impl FileStore,
    operation: Operation,
    body: &[u8],
) -> Result<Option<Value>, Failed> {
    const MISSING: Failed = Failed(404, "json.store: document not found");
    if matches!(operation, Operation::Delete) {
        return if store.delete()? {
            Ok(None)
        } else {
            Err(MISSING)
        };
    }

    let mut incoming = if operation.has_body() {
        if body.len() > LIMIT {
            return Err(Failed(413, ""));
        }
        Some(parse_object(
            body,
            Failed(400, "json.store: expected a JSON object"),
        )?)
    } else {
        None
    };

    if !matches!(operation, Operation::Put) {
        let mut stored = [0; LIMIT + 1];
        let read = store.read(&mut stored)?;
        if matches!(operation, Operation::Create) {
            if read.is_some() {
                return Err(Failed(409, "json.store: document already exists"));
            }
        } else {
            let length = read.ok_or(MISSING)?;
            if length > LIMIT {
                return Err(IO_ERROR);
            }
            let mut current = parse_object(&stored[..length], IO_ERROR)?;
            if matches!(operation, Operation::Get) {
                return Ok(Some(current));
            }
            current
                .as_object_mut()
                .unwrap()
                .append(incoming.as_mut().unwrap().as_object_mut().unwrap());
            incoming = Some(current);
        }
    }

    let value = incoming.unwrap();
    let bytes: Vec<u8> = serde_json::to_vec(&value).map_err(|_| IO_ERROR)?;
    if bytes.len() > LIMIT {
        return Err(Failed(413, ""));
    }
    store.replace(&bytes)?;
    Ok(Some(value))
}

fn parse_object(bytes: &[u8], error: Failed) -> Result<Value, Failed> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(error),
    }
}
