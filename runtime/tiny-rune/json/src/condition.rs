use crate::verify::{ResponseShape, Text};
use serde_json::Value;

#[repr(C)]
pub(crate) struct ConditionalResponse {
    field: Text,
    threshold: f64,
    operator: u32,
    pub when_true: &'static ResponseShape,
}

// Keep a separate symbol so builds without conditions can verify its absence.
#[inline(never)]
pub(crate) fn tiny_condition_matches(value: &Value, condition: &ConditionalResponse) -> bool {
    let Some(number) = value[condition.field.as_str()].as_f64() else {
        return false;
    };
    let threshold = condition.threshold;
    match condition.operator {
        0 => number == threshold,
        1 => number != threshold,
        2 => number < threshold,
        3 => number <= threshold,
        4 => number > threshold,
        5 => number >= threshold,
        _ => false,
    }
}
