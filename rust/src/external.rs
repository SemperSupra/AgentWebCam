//! Read-only detection of external Windows apps currently holding camera access
//! via `CapabilityAccessManager\ConsentStore\webcam` (`LastUsedTimeStart > 0 && LastUsedTimeStop == 0`).

use std::path::Path;

/// Parses `reg query <key> /s` output and returns short app names currently using the webcam.
pub fn parse_consent_store(text: &str) -> Vec<String> {
    let mut active = Vec::new();
    let mut current_key: Option<&str> = None;
    let mut start_val: Option<u64> = None;
    let mut stop_val: Option<u64> = None;

    let flush = |active: &mut Vec<String>,
                 key: &mut Option<&str>,
                 start: &mut Option<u64>,
                 stop: &mut Option<u64>| {
        if let (Some(k), Some(s), Some(e)) = (key.take(), start.take(), stop.take()) {
            if s > 0 && e == 0 {
                let raw = k.rsplit('\\').next().unwrap_or(k);
                let normalized = raw.replace('#', "\\");
                let short = Path::new(&normalized)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(raw)
                    .to_string();
                if !short.is_empty() && !active.contains(&short) {
                    active.push(short);
                }
            }
        } else {
            *key = None;
            *start = None;
            *stop = None;
        }
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("HKEY_") {
            flush(&mut active, &mut current_key, &mut start_val, &mut stop_val);
            current_key = Some(line);
        } else if line.starts_with("LastUsedTimeStart") {
            start_val = parse_reg_qword(line);
        } else if line.starts_with("LastUsedTimeStop") {
            stop_val = parse_reg_qword(line);
        }
    }
    flush(&mut active, &mut current_key, &mut start_val, &mut stop_val);
    active.sort();
    active
}

fn parse_reg_qword(line: &str) -> Option<u64> {
    let tok = line.split_whitespace().last()?;
    if let Some(hex) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        tok.parse::<u64>().ok()
    }
}

pub fn active_camera_users() -> Vec<String> {
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
        let Ok(out) = std::process::Command::new("reg")
            .args(["query", key, "/s"])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        return parse_consent_store(&text);
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_only_active_readers_with_zero_stop_time() {
        let sample = r#"
HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam\NonPackaged\C:#Program Files#Google#Chrome#Application#chrome.exe
    LastUsedTimeStart    REG_QWORD    0x1db5a1234567890
    LastUsedTimeStop    REG_QWORD    0x0

HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam\NonPackaged\C:#Users#Mark#App#oldapp.exe
    LastUsedTimeStart    REG_QWORD    0x1db5a1234567890
    LastUsedTimeStop    REG_QWORD    0x1db5a1239999999
"#;
        let active = parse_consent_store(sample);
        assert_eq!(active, vec!["chrome.exe"]);
    }
}
