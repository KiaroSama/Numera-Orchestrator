#![forbid(unsafe_code)]
pub fn measure_coverage(covered: i64, count: i64) -> Result<serde_json::Value, String> {
    if count <= 0 || covered < 0 || covered > count {
        return Err("Invalid line counts.".into());
    }
    let percent = 100.0 * covered as f64 / count as f64;
    if percent <= 85.0 {
        return Err("Line coverage must exceed 85%.".into());
    }
    Ok(serde_json::json!(percent))
}
pub fn assert_true(condition: bool, message: String) -> Result<serde_json::Value, String> {
    if condition {
        Ok(serde_json::Value::Null)
    } else {
        Err(message)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict() {
        assert!(measure_coverage(85, 100).is_err());
        assert!(measure_coverage(86, 100).is_ok());
        assert!(measure_coverage(1, 0).is_err());
        assert!(assert_true(false, "failure".into()).is_err());
    }
}
#[test]
fn message_preserves_bom() {
    for text in [
        "\u{feff}bom",
        "hello world\u{feff}bom",
        "\u{feff}bom{name} has {count} items",
    ] {
        let actual = assert_true(false, text.into());
        assert_eq!(
            actual.as_ref().err().map(|s| s.as_bytes()),
            Some(text.as_bytes())
        );
    }
}
