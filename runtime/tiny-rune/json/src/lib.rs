#![no_std]

extern crate alloc;

use alloc::format;
#[cfg(feature = "echo")]
use alloc::string::ToString;
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    ffi::c_void,
    ptr, str,
};

#[cfg(feature = "condition")]
mod condition;
#[cfg(feature = "storage")]
#[path = "../../../../src/json_file.rs"]
mod json_file;
#[cfg(feature = "verify")]
#[path = "../../../../src/json_number.rs"]
mod json_number;
#[cfg(feature = "verify")]
#[path = "../../../../src/schema_validation.rs"]
mod schema_validation;
#[cfg(feature = "storage")]
mod storage;
#[cfg(feature = "verify")]
mod verify;

// A request holds at most 4 KiB of JSON. The arena covers its parsed tree,
// transient collection growth, and formatted output, including many small maps.
const ARENA_SIZE: usize = 1024 * 1024;

#[repr(align(64))]
struct Storage([u8; ARENA_SIZE]);

struct Arena {
    bytes: UnsafeCell<Storage>,
    used: UnsafeCell<usize>,
}

// Tiny Rune calls the JSON handler exclusively from its single request loop.
unsafe impl Sync for Arena {}

#[global_allocator]
static ARENA: Arena = Arena {
    bytes: UnsafeCell::new(Storage([0; ARENA_SIZE])),
    used: UnsafeCell::new(0),
};

unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let bytes = ptr::addr_of_mut!((*self.bytes.get()).0).cast::<u8>();
        let align = layout.align();
        let cursor = bytes as usize + *self.used.get();
        let start = ((cursor + align - 1) & !(align - 1)) - bytes as usize;
        if let Some(end) = start
            .checked_add(layout.size())
            .filter(|end| *end <= ARENA_SIZE)
        {
            *self.used.get() = end;
            bytes.add(start)
        } else {
            ptr::null_mut()
        }
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {
        // All allocations are released together at the end of the request.
    }
}

extern "C" {
    fn tiny_json_response(context: *mut c_void, status: u32, bytes: *const u8, length: usize);
}

fn send(context: *mut c_void, status: u32, text: &str) {
    // The writer consumes the bytes before returning.
    unsafe { tiny_json_response(context, status, text.as_ptr(), text.len()) };
}

#[cfg(any(feature = "echo", feature = "verify"))]
enum BodyError {
    Utf8(str::Utf8Error),
    Json(serde_json::Error),
}

#[cfg(any(feature = "echo", feature = "verify"))]
fn parse_body(body: &[u8]) -> Result<serde_json::Value, BodyError> {
    let text = str::from_utf8(body).map_err(BodyError::Utf8)?;
    serde_json::from_str(text).map_err(BodyError::Json)
}

fn invalid_utf8(context: *mut c_void, error: str::Utf8Error) {
    send(
        context,
        400,
        &format!("Request body didn't contain valid UTF-8: {error}"),
    );
}

unsafe fn reset_arena() {
    // The request handler has finished using and dropping all arena allocations.
    *ARENA.used.get() = 0;
}

#[cfg(feature = "echo")]
fn echo(context: *mut c_void, body: &[u8]) {
    match parse_body(body) {
        Ok(value) => send(context, 0, &value.to_string()),
        Err(BodyError::Json(error)) => send(context, 500, &format!("parse-json error: {error}")),
        Err(BodyError::Utf8(error)) => invalid_utf8(context, error),
    }
}

/// The request loop must call this serially with a live context and body.
#[cfg(feature = "echo")]
#[no_mangle]
pub unsafe extern "C" fn tiny_json_echo(context: *mut c_void, body: *const u8, length: usize) {
    echo(context, core::slice::from_raw_parts(body, length));
    reset_arena();
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
