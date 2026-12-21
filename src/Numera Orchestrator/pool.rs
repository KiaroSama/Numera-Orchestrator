//! Profile selection and stable on-disk role identifiers.
#![forbid(unsafe_code)]

pub const LIMIT: usize = 16;

pub fn select(slots: i64, auto_size: bool, cap: i64, packages: i64) -> Result<Vec<i64>, String> {
    if !(1..=LIMIT as i64).contains(&slots) || !(1..=slots).contains(&cap) {
        return Err(
            "System.InvalidOperationException: Check the executor count and parallel limit.".into(),
        );
    }
    let used = if auto_size {
        packages.clamp(1, slots)
    } else {
        slots
    };
    Ok((1..=used)
        .map(|number| if number == 1 { 1 } else { number + 2 })
        .collect())
}

pub fn agent_name(index: i64) -> Result<String, String> {
    const KEYS: [&str; 4] = ["orchestrator", "orch_executor", "orch_light", "orch_review"];
    let index = usize::try_from(index).ok().filter(|i| *i < LIMIT + 3)
        .ok_or_else(|| "System.ArgumentOutOfRangeException: Specified argument was out of the range of valid values. (Parameter 'index')".to_string())?;
    Ok(match KEYS.get(index) {
        Some(key) => key.to_string(),
        None => format!("{}_{}", KEYS[1], index - 2),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saturates_after_first_slot() {
        assert_eq!(select(6, true, 3, 4), Ok(vec![1, 4, 5, 6]));
        assert_eq!(select(2, false, 1, 0), Ok(vec![1, 4]));
        assert!(select(3, true, 4, 0).is_err());
        assert!(agent_name(19).is_err());
    }
}
