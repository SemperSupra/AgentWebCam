use super::*;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct PnpNode {
    pub instance_id: String,
    pub description: String,
    pub class_name: String,
    pub parent: Option<String>,
}

/// Parses `pnputil /enum-devices /connected /relations` output into a map keyed by uppercased instance ID.
pub fn parse_pnputil_relations(text: &str) -> HashMap<String, PnpNode> {
    let mut map = HashMap::new();
    let mut cur_id: Option<String> = None;
    let mut cur_desc = String::new();
    let mut cur_class = String::new();
    let mut cur_parent: Option<String> = None;

    let flush = |map: &mut HashMap<String, PnpNode>,
                 id: &mut Option<String>,
                 desc: &mut String,
                 class_name: &mut String,
                 parent: &mut Option<String>| {
        if let Some(instance_id) = id.take() {
            let key = instance_id.to_ascii_uppercase();
            map.insert(
                key,
                PnpNode {
                    instance_id,
                    description: std::mem::take(desc),
                    class_name: std::mem::take(class_name),
                    parent: parent.take(),
                },
            );
        }
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush(
                &mut map,
                &mut cur_id,
                &mut cur_desc,
                &mut cur_class,
                &mut cur_parent,
            );
            continue;
        }
        if let Some(v) = line.strip_prefix("Instance ID:") {
            flush(
                &mut map,
                &mut cur_id,
                &mut cur_desc,
                &mut cur_class,
                &mut cur_parent,
            );
            cur_id = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Device Description:") {
            cur_desc = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Class Name:") {
            cur_class = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Parent:") {
            let p = v.trim();
            if !p.is_empty() {
                cur_parent = Some(p.to_string());
            }
        }
    }
    flush(
        &mut map,
        &mut cur_id,
        &mut cur_desc,
        &mut cur_class,
        &mut cur_parent,
    );
    map
}

/// Converts a Media Foundation symbolic link like `\\?\usb#vid_046d&pid_085e&mi_00#b&1326e6e4&0&0000#{guid}\global`
/// into a PnP instance ID like `USB\VID_046D&PID_085E&MI_00\B&1326E6E4&0&0000`.
pub fn symlink_to_instance_id(symlink: &str) -> Option<String> {
    let stripped = symlink.strip_prefix(r"\\?\").unwrap_or(symlink);
    let mut parts = stripped.split('#');
    let bus = parts.next()?;
    let dev = parts.next()?;
    let inst = parts.next()?;
    if bus.is_empty() || dev.is_empty() || inst.is_empty() {
        return None;
    }
    Some(format!(
        "{}\\{}\\{}",
        bus.to_ascii_uppercase(),
        dev.to_ascii_uppercase(),
        inst.to_ascii_uppercase()
    ))
}

#[derive(Clone, Debug)]
pub struct CameraChain {
    pub chain: Vec<PnpNode>,
    pub intermediate_hubs: usize,
    pub root_hub: Option<String>,
    pub host_controller: Option<String>,
    pub slowest_tier: &'static str,
}

pub fn walk_chain(map: &HashMap<String, PnpNode>, start_instance_id: &str) -> CameraChain {
    let mut chain = Vec::new();
    let mut cur = Some(start_instance_id.to_ascii_uppercase());
    let mut intermediate_hubs = 0usize;
    let mut root_hub = None;
    let mut host_controller = None;
    let mut saw_usb2_hub = false;
    let mut saw_usb3 = false;

    for depth in 0..12 {
        let Some(key) = cur.take() else { break };
        let Some(node) = map.get(&key) else { break };
        let desc_low = node.description.to_ascii_lowercase();
        let id_up = node.instance_id.to_ascii_uppercase();
        if id_up.starts_with(r"USB\ROOT_HUB") {
            root_hub = Some(node.instance_id.clone());
            if id_up.contains("ROOT_HUB30") || desc_low.contains("3.0") || desc_low.contains("3.1") {
                saw_usb3 = true;
            }
        } else if id_up.starts_with(r"PCI\") {
            host_controller = Some(node.description.clone());
            if desc_low.contains("usb 3.") || desc_low.contains("xhci") {
                saw_usb3 = true;
            }
            chain.push(node.clone());
            break;
        } else if depth > 0 && desc_low.contains("hub") {
            intermediate_hubs += 1;
            if desc_low.contains("superspeed") || desc_low.contains("usb 3.") {
                saw_usb3 = true;
            } else {
                saw_usb2_hub = true;
            }
        }
        cur = node.parent.as_ref().map(|p| p.to_ascii_uppercase());
        chain.push(node.clone());
    }

    let slowest_tier = if saw_usb2_hub {
        "usb2"
    } else if saw_usb3 {
        "usb3"
    } else {
        "unknown"
    };
    CameraChain {
        chain,
        intermediate_hubs,
        root_hub,
        host_controller,
        slowest_tier,
    }
}

fn classify_audio_endpoint(node: &PnpNode) -> Option<&'static str> {
    let class_up = node.class_name.to_ascii_uppercase();
    let desc_low = node.description.to_ascii_lowercase();
    if class_up == "AUDIOENDPOINT" {
        if desc_low.contains("microphone")
            || desc_low.contains("mic ")
            || desc_low.contains("line in")
            || desc_low.contains("input")
            || desc_low.contains("capture")
        {
            return Some("input");
        }
        if desc_low.contains("speaker")
            || desc_low.contains("headphone")
            || desc_low.contains("output")
            || desc_low.contains("playback")
            || desc_low.contains("earpiece")
        {
            return Some("output");
        }
        return Some("endpoint");
    }
    if class_up == "MEDIA"
        || (class_up == "USB"
            && (desc_low.contains("audio") || desc_low.contains("microphone")))
    {
        return Some("media");
    }
    None
}

fn find_paired_audio(
    map: &HashMap<String, PnpNode>,
    composite_parent_key: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let parent_key = composite_parent_key.to_ascii_uppercase();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut media = Vec::new();
    let mut visited = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(parent_key.clone());
    visited.insert(parent_key);

    // Build parent -> children index once for fast traversal under this composite parent.
    let mut children = HashMap::<String, Vec<&PnpNode>>::new();
    for node in map.values() {
        if let Some(ref p) = node.parent {
            children
                .entry(p.to_ascii_uppercase())
                .or_default()
                .push(node);
        }
    }
    while let Some(cur) = queue.pop_front() {
        if let Some(kids) = children.get(&cur) {
            for kid in kids {
                let k_up = kid.instance_id.to_ascii_uppercase();
                if !visited.insert(k_up.clone()) {
                    continue;
                }
                match classify_audio_endpoint(kid) {
                    Some("input") => inputs.push(kid.description.clone()),
                    Some("output") => outputs.push(kid.description.clone()),
                    Some("media") => media.push(kid.description.clone()),
                    _ => {}
                }
                queue.push_back(k_up);
            }
        }
    }
    inputs.sort();
    inputs.dedup();
    outputs.sort();
    outputs.dedup();
    media.sort();
    media.dedup();
    (inputs, outputs, media)
}

pub fn build_report(camera_items: &[(String, String)], map: &HashMap<String, PnpNode>) -> Value {
    let labels = session::friendly_labels(camera_items);
    let mut root_counts = HashMap::<String, usize>::new();
    let mut entries = Vec::with_capacity(camera_items.len());
    for ((id, _), label) in camera_items.iter().zip(labels.iter()) {
        let inst = symlink_to_instance_id(id);
        let walked = inst.as_deref().map(|i| walk_chain(map, i));
        if let Some(ref w) = walked {
            if let Some(ref rh) = w.root_hub {
                *root_counts.entry(rh.to_ascii_uppercase()).or_insert(0) += 1;
            }
        }
        let hops: Vec<Value> = walked
            .as_ref()
            .map(|w| {
                w.chain
                    .iter()
                    .enumerate()
                    .map(|(depth, n)| {
                        json!({
                            "depth": depth,
                            "name": n.description,
                            "class": n.class_name,
                            "node_kind": if n.instance_id.to_ascii_uppercase().starts_with(r"PCI\") {
                                "host_controller"
                            } else if n.instance_id.to_ascii_uppercase().starts_with(r"USB\ROOT_HUB") {
                                "root_hub"
                            } else if n.description.to_ascii_lowercase().contains("hub") {
                                "chained_hub"
                            } else {
                                "device"
                            }
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (audio_inputs, audio_outputs, audio_interfaces) = walked
            .as_ref()
            .and_then(|w| w.chain.get(1))
            .filter(|parent| {
                let up = parent.instance_id.to_ascii_uppercase();
                !up.starts_with(r"USB\ROOT_HUB") && !up.starts_with(r"PCI\")
            })
            .map(|parent| find_paired_audio(map, &parent.instance_id))
            .unwrap_or_default();
        entries.push(json!({
            "name": label,
            "id": id,
            "intermediate_hubs": walked.as_ref().map(|w| w.intermediate_hubs).unwrap_or(0),
            "slowest_tier": walked.as_ref().map(|w| w.slowest_tier).unwrap_or("unknown"),
            "root_hub": walked.as_ref().and_then(|w| w.root_hub.clone()),
            "host_controller": walked.as_ref().and_then(|w| w.host_controller.clone()),
            "audio_inputs": audio_inputs,
            "audio_outputs": audio_outputs,
            "audio_interfaces": audio_interfaces,
            "path": hops,
        }));
    }
    let shared_root_hubs: Vec<String> = root_counts
        .into_iter()
        .filter(|(_, c)| *c > 1)
        .map(|(rh, _)| rh)
        .collect();
    let max_chained = entries
        .iter()
        .filter_map(|e| e["intermediate_hubs"].as_u64())
        .max()
        .unwrap_or(0);
    let recommendation = if !shared_root_hubs.is_empty() {
        "Multiple cameras share the same USB root hub — budget their combined bandwidth together (e.g. prefer mjpeg or pass --max-mbps 280 if behind a USB 2.0 hub)."
    } else if max_chained > 0 {
        "Chained external USB hub detected — keep high-resolution multi-view streams on mjpeg or separate host controllers."
    } else {
        "No shared root hub or chained external hub bottleneck detected."
    };
    json!({
        "camera_count": entries.len(),
        "max_chained_hubs": max_chained,
        "shared_root_hub_count": shared_root_hubs.len(),
        "recommendation": recommendation,
        "cameras": entries,
    })
}

pub fn format_tree(report: &Value) -> String {
    let mut out = String::new();
    if let Some(cams) = report["cameras"].as_array() {
        for cam in cams {
            let name = cam["name"].as_str().unwrap_or("Camera");
            let tier = cam["slowest_tier"].as_str().unwrap_or("unknown");
            let hubs = cam["intermediate_hubs"].as_u64().unwrap_or(0);
            out.push_str(&format!("{name}  [tier={tier}, chained_hubs={hubs}]\n"));
            if let Some(hops) = cam["path"].as_array() {
                for (i, hop) in hops.iter().enumerate() {
                    let indent = "  ".repeat(i + 1);
                    let hname = hop["name"].as_str().unwrap_or("?");
                    let kind = hop["node_kind"].as_str().unwrap_or("device");
                    out.push_str(&format!("{indent}`- {hname} ({kind})\n"));
                }
            }
            for (label, key) in [
                ("audio_in", "audio_inputs"),
                ("audio_out", "audio_outputs"),
                ("audio_if", "audio_interfaces"),
            ] {
                if let Some(list) = cam[key].as_array() {
                    for item in list {
                        if let Some(s) = item.as_str() {
                            out.push_str(&format!("  [{label}] {s}\n"));
                        }
                    }
                }
            }
        }
    }
    if let Some(rec) = report["recommendation"].as_str() {
        out.push_str(&format!("\nRecommendation: {rec}\n"));
    }
    out
}

pub fn list_all_audio_endpoints() -> Result<Value> {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("pnputil")
            .args(["/enum-devices", "/connected", "/relations"])
            .output()
            .map_err(|_| "topology_unavailable")?;
        if !out.status.success() {
            return Err("topology_unavailable");
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let map = parse_pnputil_relations(&text);
        let cam_items: Vec<(String, String)> = devices()
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.id.0, d.name))
            .collect();
        let report = build_report(&cam_items, &map);
        let mut paired_map = HashMap::<String, String>::new();
        if let Some(cams) = report["cameras"].as_array() {
            for c in cams {
                let cname = c["name"].as_str().unwrap_or("Camera").to_string();
                for k in ["audio_inputs", "audio_outputs"] {
                    if let Some(arr) = c[k].as_array() {
                        for ep in arr {
                            if let Some(s) = ep.as_str() {
                                paired_map.insert(s.to_string(), cname.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for node in map.values() {
            if let Some(kind) = classify_audio_endpoint(node) {
                if kind == "input" || kind == "output" {
                    let paired_with = paired_map.get(&node.description).cloned();
                    let entry = json!({
                        "name": node.description,
                        "paired": paired_with.is_some(),
                        "paired_camera": paired_with,
                    });
                    if kind == "input" {
                        inputs.push(entry);
                    } else {
                        outputs.push(entry);
                    }
                }
            }
        }
        inputs.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        outputs.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        return Ok(json!({
            "inputs": inputs,
            "outputs": outputs,
        }));
    }
    #[cfg(not(windows))]
    {
        Ok(json!({"inputs": [], "outputs": []}))
    }
}

pub fn probe_topology() -> Result<Value> {
    let camera_items: Vec<(String, String)> = devices()?
        .into_iter()
        .map(|d| (d.id.0, d.name))
        .collect();
    #[cfg(windows)]
    {
        let out = std::process::Command::new("pnputil")
            .args(["/enum-devices", "/connected", "/relations"])
            .output()
            .map_err(|_| "topology_unavailable")?;
        if !out.status.success() {
            return Err("topology_unavailable");
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let map = parse_pnputil_relations(&text);
        return Ok(build_report(&camera_items, &map));
    }
    #[cfg(not(windows))]
    {
        Ok(build_report(&camera_items, &HashMap::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_chained_hubs_and_usb2_bottleneck() {
        let sample = r#"
Instance ID:                USB\VID_046D&PID_085E&MI_00\B&1326E6E4&0&0000
Device Description:         Logitech BRIO
Class Name:                 Image
Parent:                     USB\VID_2109&PID_2817\MSFT200

Instance ID:                USB\VID_2109&PID_2817\MSFT200
Device Description:         Generic USB Hub
Class Name:                 USB
Parent:                     USB\ROOT_HUB30\4&30F349DA&0&0

Instance ID:                USB\VID_0BDA&PID_58F6&MI_00\6&34E80799&0&0000
Device Description:         Integrated Webcam
Class Name:                 Camera
Parent:                     USB\ROOT_HUB30\4&30F349DA&0&0

Instance ID:                USB\ROOT_HUB30\4&30F349DA&0&0
Device Description:         USB Root Hub (USB 3.0)
Class Name:                 USB
Parent:                     PCI\VEN_8086&DEV_A36D\3&11583659&0&A0

Instance ID:                PCI\VEN_8086&DEV_A36D\3&11583659&0&A0
Device Description:         Intel(R) USB 3.1 eXtensible Host Controller
Class Name:                 USB
"#;
        let map = parse_pnputil_relations(sample);
        let cams = vec![
            (
                r"\\?\usb#vid_046d&pid_085e&mi_00#b&1326e6e4&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\global".to_string(),
                "Logitech BRIO".to_string(),
            ),
            (
                r"\\?\usb#vid_0bda&pid_58f6&mi_00#6&34e80799&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\global".to_string(),
                "Integrated Webcam".to_string(),
            ),
        ];
        let report = build_report(&cams, &map);
        assert_eq!(report["camera_count"], 2);
        assert_eq!(report["max_chained_hubs"], 1);
        assert_eq!(report["shared_root_hub_count"], 1);
        assert_eq!(report["cameras"][0]["slowest_tier"], "usb2");
        assert_eq!(report["cameras"][1]["slowest_tier"], "usb3");
    }

    #[test]
    fn pairs_composite_audio_inputs_and_outputs() {
        let sample = r#"
Instance ID:                USB\VID_046D&PID_085E\58112150
Device Description:         Logitech BRIO
Class Name:                 USB
Parent:                     USB\ROOT_HUB30\4&30F349DA&0&0

Instance ID:                USB\VID_046D&PID_085E&MI_00\B&1326E6E4&0&0000
Device Description:         Logitech BRIO
Class Name:                 Image
Parent:                     USB\VID_046D&PID_085E\58112150

Instance ID:                USB\VID_046D&PID_085E&MI_03\B&1326E6E4&0&0003
Device Description:         Logitech BRIO Audio
Class Name:                 MEDIA
Parent:                     USB\VID_046D&PID_085E\58112150

Instance ID:                SWD\MMDEVAPI\{0.0.1.00000000}.{AAA}
Device Description:         Microphone (Logitech BRIO)
Class Name:                 AudioEndpoint
Parent:                     USB\VID_046D&PID_085E&MI_03\B&1326E6E4&0&0003

Instance ID:                SWD\MMDEVAPI\{0.0.0.00000000}.{BBB}
Device Description:         Speakers (Conference Bar)
Class Name:                 AudioEndpoint
Parent:                     USB\VID_046D&PID_085E&MI_03\B&1326E6E4&0&0003
"#;
        let map = parse_pnputil_relations(sample);
        let cams = vec![(
            r"\\?\usb#vid_046d&pid_085e&mi_00#b&1326e6e4&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\global".to_string(),
            "Logitech BRIO".to_string(),
        )];
        let report = build_report(&cams, &map);
        assert_eq!(
            report["cameras"][0]["audio_inputs"],
            json!(["Microphone (Logitech BRIO)"])
        );
        assert_eq!(
            report["cameras"][0]["audio_outputs"],
            json!(["Speakers (Conference Bar)"])
        );
        assert_eq!(
            report["cameras"][0]["audio_interfaces"],
            json!(["Logitech BRIO Audio"])
        );
    }
}
