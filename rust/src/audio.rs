use super::*;
use std::process::Command;

/// Selects an audio input name for a camera: explicit override wins,
/// otherwise picks the first composite-paired `audio_inputs` entry from `topology`.
pub fn select_audio_input(
    camera_id: &str,
    explicit_override: Option<&str>,
    topology_report: &Value,
) -> Result<String> {
    if let Some(name) = explicit_override.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(name.to_string());
    }
    let cams = topology_report["cameras"]
        .as_array()
        .ok_or("audio_unavailable")?;
    let entry = cams
        .iter()
        .find(|c| c["id"].as_str() == Some(camera_id))
        .ok_or("audio_unavailable")?;
    let first = entry["audio_inputs"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("audio_unavailable")?;
    Ok(first.to_string())
}

/// Builds Windows DirectShow FFmpeg arguments to record a bounded audio clip to WAV.
pub fn build_dshow_record_args(device_name: &str, seconds: u32, out_file: &str) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        "-y".into(),
        "-f".into(),
        "dshow".into(),
        "-i".into(),
        format!("audio={device_name}"),
        "-t".into(),
        seconds.to_string(),
        "-ac".into(),
        "1".into(),
        "-ar".into(),
        "48000".into(),
        out_file.into(),
    ]
}

/// Builds FFmpeg arguments to mux already-encoded video + recorded WAV into an MP4.
pub fn build_mux_args(video_file: &str, audio_file: &str, out_file: &str) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        "-xerror".into(),
        "-abort_on".into(),
        "empty_output".into(),
        "-i".into(),
        video_file.into(),
        "-i".into(),
        audio_file.into(),
        "-c:v".into(),
        "copy".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-shortest".into(),
        out_file.into(),
    ]
}

#[cfg(windows)]
pub fn spawn_audio_capture(
    device_name: &str,
    seconds: u32,
    dir: &std::path::Path,
) -> Result<std::process::Child> {
    let args = build_dshow_record_args(device_name, seconds, "candidate-audio.wav");
    Command::new(health::tool("ffmpeg")?)
        .current_dir(dir)
        .args(&args)
        .spawn()
        .map_err(|_| "ffmpeg_missing")
}

#[cfg(not(windows))]
pub fn spawn_audio_capture(
    _device_name: &str,
    _seconds: u32,
    _dir: &std::path::Path,
) -> Result<std::process::Child> {
    Err("audio_unavailable")
}

/// Records standalone audio (no camera required) into a `.wav` file with explicit local consent.
pub fn record_standalone(device_name: &str, seconds: u32, output: &std::path::Path) -> Result<Value> {
    let dev = device_name.trim();
    if dev.is_empty() {
        return Err("audio_unavailable");
    }
    if output.extension().and_then(|s| s.to_str()) != Some("wav") {
        return Err("invalid_output");
    }
    if output.try_exists().map_err(|_| "invalid_output")? {
        return Err("exists");
    }
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    if !dir.is_dir() {
        return Err("invalid_output");
    }
    let op = format!("Record {seconds}s AUDIO ONLY ({dev})");
    let mut lease = session::Lease::request_audio(dev, "CLI", &op)?;
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "invalid_output")?;
    let job = win_os::ChildJob::new().ok();
    let mut child = spawn_audio_capture(dev, seconds, tmp.path())?;
    if let Some(ref j) = job {
        let _ = j.assign(&child);
    }
    events::emit(
        "audio_recording_started",
        json!({"device": dev, "seconds": seconds, "standalone": true}),
    );
    let start = Instant::now();
    let timeout = Duration::from_secs((seconds as u64 + 10).max(15));
    let mut last_hb = Instant::now();
    loop {
        if let Err(e) = lease.check() {
            let _ = child.kill();
            let _ = child.wait();
            events::emit("revoked", json!({"during": "audio_record"}));
            return Err(e);
        }
        match child.try_wait().map_err(|_| "audio_unavailable")? {
            Some(status) => {
                if !status.success() {
                    return Err("audio_unavailable");
                }
                break;
            }
            None => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("encode_timeout");
                }
                if last_hb.elapsed() >= Duration::from_secs(1) {
                    last_hb = Instant::now();
                    events::emit(
                        "audio_heartbeat",
                        json!({"elapsed_ms": start.elapsed().as_millis()}),
                    );
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    let wav = tmp.path().join("candidate-audio.wav");
    if !wav.is_file() {
        return Err("audio_unavailable");
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&wav)
        .and_then(|f| f.sync_all())
        .map_err(|_| "write")?;
    std::fs::hard_link(&wav, output).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "exists"
        } else {
            "publish"
        }
    })?;
    events::emit("published", json!({"path": output, "standalone_audio": true}));
    Ok(json!({
        "path": output,
        "audio_device": dev,
        "duration_ms": seconds * 1000,
        "standalone": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_audio_input_prefers_override_and_pairs_from_topology() {
        let report = json!({
            "cameras": [
                {
                    "id": "cam-brio",
                    "audio_inputs": ["Microphone (Logitech BRIO)"],
                },
                {
                    "id": "cam-silent",
                    "audio_inputs": [],
                }
            ]
        });
        assert_eq!(
            select_audio_input("cam-brio", None, &report).unwrap(),
            "Microphone (Logitech BRIO)"
        );
        assert_eq!(
            select_audio_input("cam-brio", Some("Desk Mic"), &report).unwrap(),
            "Desk Mic"
        );
        assert_eq!(
            select_audio_input("cam-silent", None, &report),
            Err("audio_unavailable")
        );
    }

    #[test]
    fn dshow_and_mux_args_are_bounded_and_well_formed() {
        let rec = build_dshow_record_args("Microphone (Logitech BRIO)", 3, "a.wav");
        assert!(rec.contains(&"audio=Microphone (Logitech BRIO)".to_string()));
        assert!(rec.contains(&"3".to_string()));
        let mux = build_mux_args("v.mp4", "a.wav", "out.mp4");
        assert!(mux.contains(&"aac".to_string()));
        assert!(mux.contains(&"-shortest".to_string()));
    }
}
