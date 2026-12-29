//! Cross-platform, filesystem-safe artifact naming:
//! `<prefix>-<yyyymmddthhmmssz>-<salt6>.<ext>` (lowercase ASCII, no spaces, no colons).

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

/// Howard Hinnant's civil-from-days algorithm: converts days since 1970-01-01 to `(year, month, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + i64::from(m <= 2), m, d)
}

fn sanitize_token(raw: &str, max_len: usize) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
        } else if (lower == '-' || lower == '_' || lower == ' ') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= max_len {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "artifact".into()
    } else {
        out
    }
}

/// Formats an epoch duration as lowercase basic ISO-8601 UTC (`yyyymmddthhmmssz`).
pub fn iso8601_basic_utc(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let sod = epoch_secs % 86_400;
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}t{hour:02}{min:02}{sec:02}z")
}

/// Generates a deterministic-length lowercase 6-hex-char salt unique across calls and processes.
fn salt6(epoch_nanos: u128) -> String {
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as u64;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in [epoch_nanos as u64, (epoch_nanos >> 64) as u64, seq, pid] {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{:06x}", h & 0x00ff_ffff)
}

pub fn artifact_filename(prefix: &str, ext: &str) -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let p = sanitize_token(prefix, 20);
    let e = sanitize_token(ext, 8);
    let ts = iso8601_basic_utc(dur.as_secs());
    let s = salt6(dur.as_nanos());
    format!("{p}-{ts}-{s}.{e}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_basic_epoch_and_known_date() {
        assert_eq!(iso8601_basic_utc(0), "19700101t000000z");
        // 2026-12-29T10:28:36Z = 1798540116 seconds since epoch
        assert_eq!(iso8601_basic_utc(1_798_540_116), "20261229t102836z");
    }

    #[test]
    fn artifact_filename_is_lowercase_short_portable_and_unique() {
        let a = artifact_filename("Multi View Cam", "PNG");
        let b = artifact_filename("Multi View Cam", "PNG");
        assert_ne!(a, b);
        assert!(a.starts_with("multi-view-cam-"));
        assert!(a.ends_with(".png"));
        assert!(a.len() <= 48, "name too long: {a}");
        assert!(a
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'.'));
    }
}
