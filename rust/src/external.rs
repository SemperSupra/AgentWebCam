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

pub fn parse_consent_value(text: &str) -> Option<&'static str> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Value") {
            let val = trimmed.split_whitespace().last()?.to_ascii_lowercase();
            return match val.as_str() {
                "allow" => Some("allow"),
                "deny" => Some("deny"),
                _ => None,
            };
        }
    }
    None
}

#[cfg(windows)]
fn query_consent_value(key: &str) -> Option<&'static str> {
    let out = std::process::Command::new("reg")
        .args(["query", key, "/v", "Value"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_consent_value(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(windows)]
fn is_elevated() -> bool {
    // Built-in `net session` succeeds only with elevated administrator rights.
    std::process::Command::new("net")
        .arg("session")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn policy_report() -> serde_json::Value {
    let ext = active_camera_users();
    #[cfg(windows)]
    {
        let cam_hklm = query_consent_value(
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam",
        );
        let cam_hkcu = query_consent_value(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam",
        );
        let mic_hklm = query_consent_value(
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone",
        );
        let mic_hkcu = query_consent_value(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone",
        );
        let camera_allowed = cam_hklm != Some("deny") && cam_hkcu != Some("deny");
        let mic_allowed = mic_hklm != Some("deny") && mic_hkcu != Some("deny");
        let elevated = is_elevated();
        let recommended_scope = if elevated { "all_users" } else { "per_user" };
        let allowed_scopes = if elevated {
            vec!["per_user", "all_users"]
        } else {
            vec!["per_user"]
        };
        return serde_json::json!({
            "platform": "windows",
            "camera_policy_allowed": camera_allowed,
            "camera_hklm": cam_hklm,
            "camera_hkcu": cam_hkcu,
            "microphone_policy_allowed": mic_allowed,
            "microphone_hklm": mic_hklm,
            "microphone_hkcu": mic_hkcu,
            "is_elevated": elevated,
            "allowed_install_scopes": allowed_scopes,
            "recommended_install_scope": recommended_scope,
            "local_only": true,
            "external_camera_users": ext,
        });
    }
    #[cfg(not(windows))]
    {
        serde_json::json!({
            "platform": std::env::consts::OS,
            "camera_policy_allowed": true,
            "microphone_policy_allowed": true,
            "is_elevated": false,
            "allowed_install_scopes": ["per_user"],
            "recommended_install_scope": "per_user",
            "local_only": true,
            "external_camera_users": ext,
        })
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

    #[test]
    fn parses_consent_policy_allow_and_deny() {
        let allow = "HKEY_LOCAL_MACHINE\\...\n    Value    REG_SZ    Allow\n";
        let deny = "HKEY_CURRENT_USER\\...\n    Value    REG_SZ    Deny\n";
        assert_eq!(parse_consent_value(allow), Some("allow"));
        assert_eq!(parse_consent_value(deny), Some("deny"));
        assert_eq!(parse_consent_value("empty"), None);
    }
}
