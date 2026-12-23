//! Presentation-neutral text for bounded UI meter bindings.

pub fn meter_text(label: &str, value: Option<f64>, max: Option<f64>) -> String {
    let (Some(value), Some(max)) = (value, max) else {
        return format!("{label} [INVALID METER]");
    };
    if !value.is_finite() || !max.is_finite() || max <= 0.0 {
        return format!("{label} [INVALID METER]");
    }

    let filled = ((value / max).clamp(0.0, 1.0) * 16.0).round() as usize;
    format!(
        "{label} [{}{}] {value}/{max}",
        "#".repeat(filled),
        "-".repeat(16 - filled)
    )
}

#[cfg(test)]
mod tests {
    use super::meter_text;

    #[test]
    fn clamps_and_reports_invalid_values() {
        assert_eq!(meter_text("HP", Some(-1.0), Some(8.0)), "HP [----------------] -1/8");
        assert_eq!(meter_text("HP", Some(12.0), Some(8.0)), "HP [################] 12/8");
        assert_eq!(meter_text("HP", None, Some(8.0)), "HP [INVALID METER]");
        assert_eq!(meter_text("HP", Some(1.0), Some(0.0)), "HP [INVALID METER]");
        assert_eq!(meter_text("HP", Some(f64::NAN), Some(8.0)), "HP [INVALID METER]");
    }
}
