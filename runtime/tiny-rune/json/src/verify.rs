use crate::{invalid_utf8, parse_body, reset_arena, schema_validation, send, BodyError};
use alloc::string::String;
use core::{ffi::c_void, fmt::Write, slice, str};
use serde_json::Value;

#[repr(C)]
pub(crate) struct Text {
    bytes: *const u8,
    length: usize,
}

impl Text {
    pub(crate) fn as_str(&self) -> &str {
        // The compiler emits spans of static UTF-8 text.
        unsafe { str::from_utf8_unchecked(slice::from_raw_parts(self.bytes, self.length)) }
    }
}

#[repr(C)]
struct SchemaField {
    name: Text,
    kind: Text,
}

#[repr(C)]
struct ResponsePart {
    text: Text,
    field: Text,
}

#[repr(C)]
pub(crate) struct ResponseShape {
    header: Text,
    parts: *const ResponsePart,
    part_count: usize,
}

#[repr(C)]
pub struct Validation {
    schema: Text,
    fields: *const SchemaField,
    field_count: usize,
    response: &'static ResponseShape,
    #[cfg(feature = "condition")]
    conditional: Option<&'static crate::condition::ConditionalResponse>,
}

extern "C" {
    fn tiny_json_shaped_response(
        context: *mut c_void,
        header: *const u8,
        header_length: usize,
        bytes: *const u8,
        length: usize,
    );
}

fn render(context: *mut c_void, value: &Value, shape: &ResponseShape) {
    let parts = unsafe { slice::from_raw_parts(shape.parts, shape.part_count) };
    let mut body = String::new();
    for part in parts {
        body.push_str(part.text.as_str());
        if part.field.length != 0 {
            let field = &value[part.field.as_str()];
            if let Value::Number(number) = field {
                if number.is_f64() {
                    let normalized = crate::json_number::numeric(number.as_f64().unwrap());
                    let _ = write!(body, "{normalized}");
                    continue;
                }
            }
            let _ = write!(body, "{field}");
        }
    }
    unsafe {
        tiny_json_shaped_response(
            context,
            shape.header.bytes,
            shape.header.length,
            body.as_ptr(),
            body.len(),
        );
    }
}

fn verify(context: *mut c_void, body: &[u8], validation: &Validation) {
    let value = match parse_body(body) {
        Ok(value) => value,
        Err(BodyError::Json(error)) => {
            drop(error);
            return send(context, 400, "verify: invalid JSON");
        }
        Err(BodyError::Utf8(error)) => return invalid_utf8(context, error),
    };

    // The compiler supplies static arrays containing the fields of this flat schema.
    let fields = unsafe { slice::from_raw_parts(validation.fields, validation.field_count) };
    let field_lookup = |_: &str| {
        fields
            .iter()
            .map(|field| (field.name.as_str(), field.kind.as_str()))
    };
    if let Err(error) =
        schema_validation::validate_value(&value, validation.schema.as_str(), &field_lookup, 0)
    {
        return send(context, 400, &error);
    }

    #[cfg(feature = "condition")]
    if let Some(condition) = validation.conditional {
        if crate::condition::tiny_condition_matches(&value, condition) {
            return render(context, &value, condition.when_true);
        }
    }
    render(context, &value, validation.response);
}

/// The request loop supplies live body bytes and a compiler-generated descriptor.
#[no_mangle]
pub unsafe extern "C" fn tiny_json_verify(
    context: *mut c_void,
    body: *const u8,
    length: usize,
    validation: &Validation,
) {
    verify(context, slice::from_raw_parts(body, length), validation);
    reset_arena();
}
