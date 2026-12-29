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
