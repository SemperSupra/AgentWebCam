use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct VantageProfile {
    pub name: String,
    pub cameras: Vec<String>,
    #[serde(default)]
    pub match_format: bool,
    #[serde(default)]
    pub max_mbps: Option<f64>,
    #[serde(default)]
    pub audio_enabled: bool,
    #[serde(default)]
    pub audio_device: Option<String>,
    #[serde(default)]
    pub controls: BTreeMap<String, serde_json::Value>,
}

fn default_store_path() -> Result<PathBuf> {
    let home = std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or("vantage_store_unavailable")?;
    Ok(home.join(".agentwebcam-vantages.json"))
}

pub fn load_from(path: &std::path::Path) -> Result<BTreeMap<String, VantageProfile>> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(path).map_err(|_| "vantage_store_unavailable")?;
    let map: BTreeMap<String, VantageProfile> =
        serde_json::from_str(&text).map_err(|_| "vantage_store_corrupt")?;
    Ok(map)
}

pub fn save_to(path: &std::path::Path, map: &BTreeMap<String, VantageProfile>) -> Result<()> {
    let data = serde_json::to_string_pretty(map).map_err(|_| "vantage_store_unavailable")?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "vantage_store_unavailable")?;
    std::fs::write(tmp.path(), data.as_bytes()).map_err(|_| "vantage_store_unavailable")?;
    tmp.persist(path).map_err(|_| "vantage_store_unavailable")?;
    Ok(())
}

/// Extracts stable `VID_XXXX&PID_YYYY` token from a Windows/MF device ID if present.
pub fn vid_pid_key(id: &str) -> Option<String> {
    let up = id.to_ascii_uppercase();
    let start = up.find("VID_")?;
    let rest = &up[start..];
    if rest.len() >= 17 && &rest[8..13] == "&PID_" {
        return Some(rest[..17].to_string());
    }
    None
}

/// Resolves a stored camera spec against current live devices by exact ID first,
/// then falling back to a unique matching `VID_XXXX&PID_YYYY` (surviving USB port moves).
pub fn resolve_camera_id(stored_id: &str, live: &[(String, String)]) -> Result<String> {
    if let Some((id, _)) = live.iter().find(|(id, _)| id == stored_id) {
        return Ok(id.clone());
    }
    if let Some(vp) = vid_pid_key(stored_id) {
        let mut matches = live
            .iter()
            .filter(|(id, _)| vid_pid_key(id).as_deref() == Some(vp.as_str()));
        let first = matches.next().ok_or("unavailable")?;
        if matches.next().is_some() {
            return Err("ambiguous_id");
        }
        return Ok(first.0.clone());
    }
    Err("unavailable")
}

pub fn save_profile(profile: VantageProfile) -> Result<Value> {
    let name = profile.name.trim().to_string();
    if name.is_empty() || name.len() > 64 {
        return Err("invalid_vantage");
    }
    if profile.cameras.is_empty() {
        return Err("invalid_id");
    }
    let path = default_store_path()?;
    let mut map = load_from(&path)?;
    let entry = VantageProfile { name: name.clone(), ..profile };
    map.insert(name.clone(), entry.clone());
    save_to(&path, &map)?;
    Ok(json!({"saved": name, "profile": entry}))
}

pub fn list_profiles() -> Result<Value> {
    let path = default_store_path()?;
    let map = load_from(&path)?;
    let items: Vec<Value> = map.values().map(|p| json!(p)).collect();
    Ok(json!({"count": items.len(), "vantages": items}))
}

pub fn show_profile(name: &str) -> Result<Value> {
    let path = default_store_path()?;
    let map = load_from(&path)?;
    let p = map.get(name.trim()).ok_or("vantage_not_found")?;
    let live: Vec<(String, String)> = devices()?.into_iter().map(|d| (d.id.0, d.name)).collect();
    let resolved: Vec<Value> = p
        .cameras
        .iter()
        .map(|spec| {
            let parsed = multiview::parse_spec(spec);
            match parsed {
                Ok(cs) => match resolve_camera_id(&cs.id, &live) {
                    Ok(live_id) => json!({"spec": spec, "resolved_id": live_id, "present": true}),
                    Err(e) => json!({"spec": spec, "present": false, "error": e}),
                },
                Err(e) => json!({"spec": spec, "present": false, "error": e}),
            }
        })
        .collect();
    Ok(json!({"profile": p, "cameras": resolved}))
}

pub fn remove_profile(name: &str) -> Result<Value> {
    let path = default_store_path()?;
    let mut map = load_from(&path)?;
    if map.remove(name.trim()).is_none() {
        return Err("vantage_not_found");
    }
    save_to(&path, &map)?;
    Ok(json!({"removed": name.trim()}))
}

pub fn update_profile(
    name: &str,
    cameras: Option<Vec<String>>,
    match_format: Option<bool>,
    max_mbps: Option<f64>,
    audio_enabled: Option<bool>,
    audio_device: Option<String>,
) -> Result<Value> {
    let path = default_store_path()?;
    let mut map = load_from(&path)?;
    let key = name.trim().to_string();
    let p = map.get_mut(&key).ok_or("vantage_not_found")?;
    if let Some(c) = cameras {
        if c.is_empty() {
            return Err("invalid_id");
        }
        p.cameras = c;
    }
    if let Some(m) = match_format {
        p.match_format = m;
    }
    if let Some(cap) = max_mbps {
        p.max_mbps = Some(cap);
    }
    if let Some(a) = audio_enabled {
        p.audio_enabled = a;
    }
    if let Some(dev) = audio_device {
        p.audio_device = if dev.trim().is_empty() {
            None
        } else {
            Some(dev)
        };
    }
    let updated = p.clone();
    save_to(&path, &map)?;
    Ok(json!({"updated": key, "profile": updated}))
}

/// Safely switches to a saved vantage profile: resolves every camera (surviving USB port moves),
/// validates the full multiview & USB bandwidth plan BEFORE requesting one atomic consent prompt.
pub fn activate_profile(name: &str) -> Result<Value> {
    let path = default_store_path()?;
    let map = load_from(&path)?;
    let p = map.get(name.trim()).ok_or("vantage_not_found")?;
    let live: Vec<(String, String)> = devices()?.into_iter().map(|d| (d.id.0, d.name)).collect();
    let mut resolved_specs = Vec::with_capacity(p.cameras.len());
    let mut resolved_ids = Vec::with_capacity(p.cameras.len());
    for raw in &p.cameras {
        let parsed = multiview::parse_spec(raw)?;
        let live_id = resolve_camera_id(&parsed.id, &live)?;
        let spec = match parsed.override_mode {
            Some(m) => format!("{live_id}:{}x{}@{}:{}", m.width, m.height, m.fps, m.pixel_format),
            None => live_id.clone(),
        };
        resolved_ids.push(live_id);
        resolved_specs.push(spec);
    }
    // Validate format negotiation & USB bandwidth budget before mutating anything or prompting.
    let plan = multiview::plan(&resolved_specs, p.match_format, None, p.max_mbps)?;
    events::emit(
        "profile_activated",
        json!({"name": p.name, "camera_count": resolved_ids.len(), "match_format": p.match_format}),
    );
    Ok(json!({
        "activated": p.name,
        "profile": p,
        "plan": plan,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_vidpid_port_move_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vantages.json");
        let mut map = BTreeMap::new();
        map.insert(
            "bench".into(),
            VantageProfile {
                name: "bench".into(),
                cameras: vec![r"\\?\usb#vid_046d&pid_085e&mi_00#old_port\global".into()],
                match_format: true,
                max_mbps: Some(280.0),
                audio_enabled: false,
                audio_device: None,
                controls: BTreeMap::new(),
            },
        );
        save_to(&path, &map).unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded["bench"].max_mbps, Some(280.0));

        // Simulate camera moved to a different USB port instance ID.
        let live = vec![(
            r"\\?\usb#vid_046d&pid_085e&mi_00#new_port\global".into(),
            "Logitech BRIO".into(),
        )];
        let resolved = resolve_camera_id(&loaded["bench"].cameras[0], &live).unwrap();
        assert_eq!(resolved, live[0].0);

        // Two identical VID/PID cameras without exact match must fail closed as ambiguous.
        let dup = vec![
            (r"\\?\usb#vid_046d&pid_085e&mi_00#port_a\global".into(), "BRIO A".into()),
            (r"\\?\usb#vid_046d&pid_085e&mi_00#port_b\global".into(), "BRIO B".into()),
        ];
        assert_eq!(
            resolve_camera_id(&loaded["bench"].cameras[0], &dup),
            Err("ambiguous_id")
        );
    }
}
