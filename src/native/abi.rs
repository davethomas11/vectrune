//! Experimental native-library host primitives for approved REST extensions.
//!
//! Native libraries are not sandboxed. Loading one executes code with the
//! privileges of this process, potentially before any exported function runs.

use anyhow::{bail, Context, Result};
use libloading::Library;
use serde_json::Value;
use std::{
    ffi::c_void,
    io::{self, Write},
    path::Path,
    ptr,
    sync::Arc,
};

const ABI_VERSION: u32 = 1;
const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

struct BoundedInput {
    bytes: Vec<u8>,
    exceeded: bool,
}

impl Write for BoundedInput {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > MAX_INPUT_BYTES - self.bytes.len() {
            self.exceeded = true;
            return Err(io::Error::other(
                "native extension input size limit exceeded",
            ));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn serialize_input(value: &Value, kind: &str) -> Result<Vec<u8>> {
    let mut output = BoundedInput {
        bytes: Vec::new(),
        exceeded: false,
    };
    if let Err(error) = serde_json::to_writer(&mut output, value) {
        if output.exceeded {
            bail!("Native extension {kind} exceeds {MAX_INPUT_BYTES} serialized bytes");
        }
        return Err(error).with_context(|| format!("Cannot serialize native extension {kind}"));
    }
    Ok(output.bytes)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    data: *mut u8,
    len: usize,
}

type Version = unsafe extern "C" fn() -> u32;
type Create = unsafe extern "C" fn(*const u8, usize, *mut *mut c_void, *mut Buffer) -> i32;
type Invoke = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut Buffer) -> i32;
type Free = unsafe extern "C" fn(Buffer);
type Destroy = unsafe extern "C" fn(*mut c_void);

/// A library's explicit status and JSON response. A nonzero status is failure.
#[derive(Debug)]
pub struct ExtensionResponse {
    pub status: i32,
    pub body: Value,
}

/// Initialization failed. The response is available for explicit inspection
/// but is not printed automatically, because it may contain sensitive data.
pub struct InitializationError(pub ExtensionResponse);

impl std::fmt::Debug for InitializationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InitializationError")
            .field("status", &self.0.status)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Display for InitializationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Native extension initialization failed with status {}",
            self.0.status
        )
    }
}

impl std::error::Error for InitializationError {}

/// Invocation failed. The response is available for explicit inspection but
/// is not included in formatted errors because it may contain sensitive data.
pub struct InvocationError(pub ExtensionResponse);

impl std::fmt::Debug for InvocationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InvocationError")
            .field("status", &self.0.status)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Display for InvocationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Native extension invocation failed with status {}",
            self.0.status
        )
    }
}

impl std::error::Error for InvocationError {}

/// Owns an instance and keeps its library loaded until after destruction.
pub struct NativeExtension {
    instance: *mut c_void,
    invoke: Invoke,
    free: Free,
    destroy: Destroy,
    _library: Arc<Library>,
}

impl NativeExtension {
    /// Loads and initializes one instance of a trusted native library.
    ///
    /// # Safety
    ///
    /// The caller must trust the library and its dependencies to follow the
    /// ABI in `native/extensions/v1.h`. Native code can corrupt memory, execute
    /// arbitrary code, or terminate the process, including during loading.
    pub unsafe fn load(path: &Path, config: &Value) -> Result<(Self, ExtensionResponse)> {
        Self::load_with_library_guard(path, config, |_| {})
    }

    pub(crate) unsafe fn load_with_library_guard(
        path: &Path,
        config: &Value,
        keep_loaded: impl FnOnce(Arc<Library>),
    ) -> Result<(Self, ExtensionResponse)> {
        let config = serialize_input(config, "configuration")?;
        let library = Arc::new(
            Library::new(path)
                .with_context(|| format!("Cannot load native extension {}", path.display()))?,
        );
        keep_loaded(Arc::clone(&library));
        let version: Version = *library
            .get(b"vectrune_extension_abi_version\0")
            .context("Native extension is missing ABI version symbol")?;
        let actual = version();
        if actual != ABI_VERSION {
            bail!("Unsupported native extension ABI version {actual}; expected {ABI_VERSION}");
        }
        let create: Create = *library
            .get(b"vectrune_extension_create\0")
            .context("Native extension is missing create symbol")?;
        let invoke: Invoke = *library
            .get(b"vectrune_extension_invoke\0")
            .context("Native extension is missing invoke symbol")?;
        let free: Free = *library
            .get(b"vectrune_extension_free\0")
            .context("Native extension is missing free symbol")?;
        let destroy: Destroy = *library
            .get(b"vectrune_extension_destroy\0")
            .context("Native extension is missing destroy symbol")?;
        let mut instance = ptr::null_mut();
        let mut buffer = Buffer {
            data: ptr::null_mut(),
            len: 0,
        };
        let status = create(config.as_ptr(), config.len(), &mut instance, &mut buffer);
        let response = read_response(status, buffer, free);
        if status != 0 || response.is_err() {
            if !instance.is_null() {
                destroy(instance);
            }
            let response = response?;
            return Err(InitializationError(response).into());
        }
        if instance.is_null() {
            bail!("Native extension returned a null instance on successful initialization");
        }
        Ok((
            Self {
                instance,
                invoke,
                free,
                destroy,
                _library: library,
            },
            response?,
        ))
    }

    /// Invoke an instance serially. Nonzero extension statuses are errors.
    /// Calls may block; async callers must arrange appropriate blocking-thread
    /// execution and shutdown coordination.
    pub fn invoke(&mut self, request: &Value) -> Result<ExtensionResponse> {
        let request = serialize_input(request, "request")?;
        let mut buffer = Buffer {
            data: ptr::null_mut(),
            len: 0,
        };
        // The instance and function pointers remain valid while the library is held.
        let status =
            unsafe { (self.invoke)(self.instance, request.as_ptr(), request.len(), &mut buffer) };
        let response = unsafe { read_response(status, buffer, self.free) }?;
        if response.status != 0 {
            return Err(InvocationError(response).into());
        }
        Ok(response)
    }
}

impl Drop for NativeExtension {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.instance) }
    }
}

unsafe fn read_response(status: i32, buffer: Buffer, free: Free) -> Result<ExtensionResponse> {
    let result = if buffer.data.is_null() {
        Err(anyhow::anyhow!(
            "Native extension returned a null response buffer"
        ))
    } else if buffer.len > MAX_RESPONSE_BYTES {
        Err(anyhow::anyhow!(
            "Native extension response exceeds {MAX_RESPONSE_BYTES} bytes"
        ))
    } else {
        let bytes = std::slice::from_raw_parts(buffer.data, buffer.len);
        serde_json::from_slice(bytes)
            .map(|body| ExtensionResponse { status, body })
            .context("Native extension response is not valid UTF-8 JSON")
    };
    if !buffer.data.is_null() {
        free(buffer);
    }
    result
}
