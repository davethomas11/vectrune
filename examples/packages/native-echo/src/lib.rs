use serde_json::{json, Value};
use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    ptr, slice,
};

#[repr(C)]
pub struct Buffer {
    data: *mut u8,
    len: usize,
}

struct Echo {
    prefix: String,
}

// The exported functions follow native/extensions/v1.h. Inputs are borrowed;
// instances and response buffers are allocated and released by this library.
#[no_mangle]
pub extern "C" fn vectrune_extension_abi_version() -> u32 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn vectrune_extension_create(
    config: *const u8,
    len: usize,
    instance: *mut *mut c_void,
    out: *mut Buffer,
) -> i32 {
    *instance = ptr::null_mut();
    let mut state = None;
    let status = reply(out, || {
        let config = parse(config, len)?;
        let prefix = match config.get("settings") {
            None if config.as_object().is_some_and(|object| object.is_empty()) => "",
            Some(settings) => settings["prefix"]
                .as_str()
                .ok_or("prefix must be a string")?,
            None => return Err("expected settings"),
        };
        state = Some(Echo {
            prefix: prefix.to_owned(),
        });
        Ok(json!({}))
    });
    if let (0, Some(state)) = (status, state) {
        *instance = Box::into_raw(Box::new(state)).cast();
    }
    status
}

#[no_mangle]
pub unsafe extern "C" fn vectrune_extension_invoke(
    instance: *mut c_void,
    request: *const u8,
    len: usize,
    out: *mut Buffer,
) -> i32 {
    reply(out, || {
        let state = &*instance.cast::<Echo>();
        let request = parse(request, len)?;
        if request["version"].as_u64() != Some(1) {
            return Err("expected protocol version 1");
        }
        let input = &request["input"];
        match request["action"].as_str() {
            Some("extension.describe") if input.is_null() => Ok(json!({
                "version": 1,
                "owner": "echo",
                "sections": ["Echo"],
                "actions": ["echo.message"],
                "execution": 1
            })),
            Some("extension.execute") if input["action"] == "echo.message" => {
                let Some(message) = input["input"]["message"].as_str() else {
                    return Ok(json!({"outcome": "failed"}));
                };
                Ok(json!({
                    "outcome": "acknowledged",
                    "result": {"text": format!("{} {message}", state.prefix)}
                }))
            }
            _ => Err("unsupported request"),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn vectrune_extension_free(buffer: Buffer) {
    let bytes = ptr::slice_from_raw_parts_mut(buffer.data, buffer.len);
    drop(Box::from_raw(bytes));
}

#[no_mangle]
pub unsafe extern "C" fn vectrune_extension_destroy(instance: *mut c_void) {
    drop(Box::from_raw(instance.cast::<Echo>()));
}

unsafe fn parse(data: *const u8, len: usize) -> Result<Value, &'static str> {
    serde_json::from_slice(slice::from_raw_parts(data, len)).map_err(|_| "invalid JSON")
}

unsafe fn reply(out: *mut Buffer, operation: impl FnOnce() -> Result<Value, &'static str>) -> i32 {
    let (status, body) = match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(body)) => (0, body),
        Ok(Err(message)) => (1, json!({"error": message})),
        Err(_) => (1, json!({"error": "extension panicked"})),
    };
    let bytes = body.to_string().into_bytes().into_boxed_slice();
    let len = bytes.len();
    *out = Buffer {
        data: Box::into_raw(bytes).cast(),
        len,
    };
    status
}
