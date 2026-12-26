//! Pure-Rust 5-field cron expression matcher (`minute hour dom month dow`).

pub fn cron_matches(expr: &str, minute: u32, hour: u32, dom: u32, month: u32, dow: u32) -> bool {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    field_matches(fields[0], minute, 0, 59)
        && field_matches(fields[1], hour, 0, 23)
        && field_matches(fields[2], dom, 1, 31)
        && field_matches(fields[3], month, 1, 12)
        && field_matches(fields[4], dow, 0, 6)
}

fn field_matches(field: &str, value: u32, min: u32, max: u32) -> bool {
    for part in field.split(',') {
        let p = part.trim();
        if p == "*" {
            return true;
        }
        if let Some(step_str) = p.strip_prefix("*/") {
            if let Ok(step) = step_str.parse::<u32>() {
                if step > 0 && value % step == 0 {
                    return true;
                }
            }
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if start >= min && end <= max && value >= start && value <= end {
                    return true;
                }
            }
            continue;
        }
        if let Ok(exact) = p.parse::<u32>() {
            if exact >= min && exact <= max && value == exact {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_cron_expressions() {
        assert!(cron_matches("* * * * *", 15, 10, 2, 5, 3));
        assert!(cron_matches("*/5 * * * *", 15, 10, 2, 5, 3));
        assert!(!cron_matches("*/5 * * * *", 16, 10, 2, 5, 3));
        assert!(cron_matches("0 2 * * *", 0, 2, 1, 1, 0));
        assert!(!cron_matches("0 2 * * *", 1, 2, 1, 1, 0));
        assert!(cron_matches("30 9-17 * * 1,3,5", 30, 12, 1, 1, 3));
    }
}
