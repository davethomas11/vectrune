use alloc::string::ToString;
use core::{ffi::c_void, ptr, slice, str};

use crate::{invalid_utf8, json_file, reset_arena, send};
use json_file::{Failed, FileStore, Operation, IO_ERROR};

#[repr(C)]
pub struct StoreRoute {
    directory: *const u8,
    path: *const u8,
    lock: *const u8,
    temporary: *const u8,
    header: *const u8,
    header_length: usize,
    operation: u32,
}

#[cfg(windows)]
type FileHandle = isize;
#[cfg(not(windows))]
type FileHandle = i32;

extern "C" {
    fn tiny_store_lock(
        directory: *const u8,
        lock: *const u8,
        descriptor: *mut FileHandle,
    ) -> FileHandle;
    fn tiny_store_close(directory: FileHandle, lock: FileHandle);
    fn tiny_store_read(
        directory: FileHandle,
        path: *const u8,
        output: *mut u8,
        capacity: usize,
    ) -> isize;
    fn tiny_store_replace(
        directory: FileHandle,
        path: *const u8,
        temporary: *const u8,
        input: *const u8,
        length: usize,
    ) -> i32;
    fn tiny_store_delete(directory: FileHandle, path: *const u8) -> i32;
    fn tiny_json_shaped_response(
        context: *mut c_void,
        header: *const u8,
        header_length: usize,
        bytes: *const u8,
        length: usize,
    );
}

struct Backend<'a> {
    directory: FileHandle,
    lock: FileHandle,
    route: &'a StoreRoute,
}

impl Drop for Backend<'_> {
    fn drop(&mut self) {
        unsafe { tiny_store_close(self.directory, self.lock) };
    }
}

impl FileStore for Backend<'_> {
    fn read(&self, output: &mut [u8]) -> Result<Option<usize>, Failed> {
        match unsafe {
            tiny_store_read(
                self.directory,
                self.route.path,
                output.as_mut_ptr(),
                output.len(),
            )
        } {
            -2 => Ok(None),
            length if length >= 0 => Ok(Some(length as usize)),
            _ => Err(IO_ERROR),
        }
    }

    fn replace(&self, bytes: &[u8]) -> Result<(), Failed> {
        let result = unsafe {
            tiny_store_replace(
                self.directory,
                self.route.path,
                self.route.temporary,
                bytes.as_ptr(),
                bytes.len(),
            )
        };
        (result == 0).then_some(()).ok_or(IO_ERROR)
    }

    fn delete(&self) -> Result<bool, Failed> {
        match unsafe { tiny_store_delete(self.directory, self.route.path) } {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(IO_ERROR),
        }
    }
}

fn execute(context: *mut c_void, body: &[u8], route: &StoreRoute) {
    let operation = match route.operation {
        0 => Operation::Get,
        1 => Operation::Create,
        2 => Operation::Put,
        3 => Operation::Patch,
        4 => Operation::Delete,
        _ => return send(context, IO_ERROR.0.into(), IO_ERROR.1),
    };
    if operation.has_body() {
        if let Err(error) = str::from_utf8(body) {
            return invalid_utf8(context, error);
        }
    }
    let mut lock = -1;
    let directory = unsafe { tiny_store_lock(route.directory, route.lock, &mut lock) };
    if directory < 0 {
        return send(context, IO_ERROR.0.into(), IO_ERROR.1);
    }
    let store = Backend {
        directory,
        lock,
        route,
    };
    let result = json_file::apply(&store, operation, body);
    drop(store);
    match result {
        Ok(Some(value)) => {
            let bytes = value.to_string();
            unsafe {
                tiny_json_shaped_response(
                    context,
                    route.header,
                    route.header_length,
                    bytes.as_ptr(),
                    bytes.len(),
                );
            }
        }
        Ok(None) => unsafe {
            tiny_json_shaped_response(context, route.header, route.header_length, ptr::null(), 0);
        },
        Err(Failed(status, message)) => send(context, status.into(), message),
    }
}

/// Compiler-generated routes supply static paths and a live request body.
#[no_mangle]
pub unsafe extern "C" fn tiny_json_store(
    context: *mut c_void,
    bytes: *const u8,
    length: usize,
    route: &StoreRoute,
) {
    execute(context, slice::from_raw_parts(bytes, length), route);
    reset_arena();
}
