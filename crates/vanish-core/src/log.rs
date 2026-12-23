//! Privacy-preserving event log.
//!
//! Log lines contain event names, numeric counters, session IDs and error
//! codes only. Never pass URLs, cookies, tokens, form data or page text.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

struct Logger {
    file: Mutex<Option<File>>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

fn logger() -> &'static Logger {
    LOGGER.get_or_init(|| Logger {
        file: Mutex::new(None),
    })
}

/// Open the local log file for appending. Creates parent directories.
pub fn init(log_path: &std::path::Path) -> bool {
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match OpenOptions::new().create(true).append(true).open(log_path) {
        Ok(file) => {
            if let Ok(mut guard) = logger().file.lock() {
                *guard = Some(file);
            }
            true
        }
        Err(_) => false,
    }
}

/// Write one structured event line. `fields` values must already be free of
/// sensitive data.
pub fn event(name: &str, fields: &[(&str, &str)]) {
    let mut line = format!("{} event={}", utc_timestamp(), safe_token(name));
    for (k, v) in fields {
        line.push(' ');
        line.push_str(&safe_token(k));
        line.push('=');
        line.push_str(&quote_value(v));
    }
    line.push('\n');
    if let Some(logger) = LOGGER.get() {
        if let Ok(mut guard) = logger.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
            }
        }
    }
    #[cfg(debug_assertions)]
    {
        eprint!("{line}");
    }
}

/// Close the log file (called at shutdown so handles are released).
pub fn shutdown() {
    if let Some(logger) = LOGGER.get() {
        if let Ok(mut guard) = logger.file.lock() {
            *guard = None;
        }
    }
}

fn safe_token(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(64)
        .collect()
}

/// Values are logged quoted and with control characters stripped; values are
/// expected to be non-sensitive by contract. Limit length to 200 chars.
fn quote_value(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .map(|c| if c == '"' { '\'' } else { c })
        .collect();
    format!("\"{cleaned}\"")
}

/// Format the current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix(secs)
}

/// Convert Unix seconds to `YYYY-MM-DDTHH:MM:SSZ` (civil date algorithm).
pub fn format_unix(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_format() {
        assert_eq!(format_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn values_are_sanitized() {
        assert_eq!(safe_token("a b;c="), "abc");
        assert_eq!(quote_value("x\ny\"z"), "\"xy'z\"");
    }
}
