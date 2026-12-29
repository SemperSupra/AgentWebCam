use super::*;
use std::{io::Cursor, path::Path, process::Command};

pub fn png(im: &Image) -> Result<Vec<u8>> {
    if im.received.elapsed() > Duration::from_secs(2) {
        return Err("stale");
    }
    if !(1..=1920).contains(&im.w)
        || !(1..=1080).contains(&im.h)
        || im.rgb.len() != (im.w * im.h * 3) as usize
    {
        return Err("invalid_frame");
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, im.w, im.h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|_| "encode")?;
        writer.write_image_data(&im.rgb).map_err(|_| "encode")?;
        writer.finish().map_err(|_| "encode")?;
    }
    Ok(bytes)
}
pub fn verify(bytes: &[u8], im: &Image) -> Result<()> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|_| "decode")?;
    let mut rgb = vec![0; im.rgb.len()];
    let header = reader.next_frame(&mut rgb).map_err(|_| "decode")?;
    reader.finish().map_err(|_| "decode")?;
    if (header.width, header.height) != (im.w, im.h) || rgb != im.rgb {
        return Err("decode");
    }
    Ok(())
}
fn check_video(file: &Path, w: u32, h: u32, count: u32) -> Result<()> {
    let out = Command::new(health::tool("ffprobe")?)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=width,height,nb_read_frames,duration",
            "-of",
            "json",
        ])
        .arg(file)
        .output()
        .map_err(|_| "ffprobe_missing")?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err("decode");
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "decode")?;
    let s = &v["streams"][0];
    let duration = s["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .ok_or("decode")?;
    if s["width"] != w
        || s["height"] != h
        || s["nb_read_frames"] != count.to_string()
        || !duration.is_finite()
        || (duration - count as f64 / 10.).abs() > 0.01
    {
        return Err("incomplete");
    }
    Ok(())
}
fn preflight(path: &Path, seconds: u32) -> Result<()> {
    let video = seconds != 0;
    let suffix = if video { "mp4" } else { "png" };
    if path.extension().and_then(|s| s.to_str()) != Some(suffix) {
        return Err("invalid_output");
    }
    if path.try_exists().map_err(|_| "invalid_output")? {
        return Err("exists");
    }
    if !path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .is_dir()
    {
        return Err("invalid_output");
    }
    Ok(())
}
pub fn capture(path: &Path, seconds: u32, id: &str, origin: &str) -> Result<Value> {
    preflight(path, seconds)?;
    let op = if seconds == 0 {
        "Save PNG".to_string()
    } else {
        format!("Record {seconds}s MP4 (silent)")
    };
    let mut lease = session::Lease::request(id, origin, &op)?;
    checked_save(path, seconds, Some(id), source(id)?, || lease.check())
}
pub fn capture_with_audio(
    path: &Path,
    seconds: u32,
    id: &str,
    origin: &str,
    audio_device: &str,
) -> Result<Value> {
    preflight(path, seconds)?;
    if seconds == 0 {
        return Err("invalid_output");
    }
    let op = format!("Record {seconds}s MP4 WITH AUDIO ({audio_device})");
    let mut lease = session::Lease::request(id, origin, &op)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "invalid_output")?;
    let video_only = tmp.path().join("video-only.mp4");
    let audio_wav = tmp.path().join("candidate-audio.wav");
    let muxed = tmp.path().join("muxed.mp4");
    let mut audio_child = audio::spawn_audio_capture(audio_device, seconds, tmp.path())?;
    events::emit("audio_recording_started", json!({"device": audio_device}));
    let save_res = checked_save(&video_only, seconds, Some(id), source(id)?, || lease.check());
    if save_res.is_err() {
        let _ = audio_child.kill();
        let _ = audio_child.wait();
        return save_res;
    }
    let mut meta = save_res?;
    let audio_status = audio_child.wait().map_err(|_| "audio_unavailable")?;
    if !audio_status.success() || !audio_wav.is_file() {
        return Err("audio_unavailable");
    }
    lease.check()?;
    events::emit("audio_muxing", json!({"device": audio_device}));
    let mux_args = audio::build_mux_args("video-only.mp4", "candidate-audio.wav", "muxed.mp4");
    let status = Command::new(health::tool("ffmpeg")?)
        .current_dir(tmp.path())
        .args(&mux_args)
        .status()
        .map_err(|_| "ffmpeg_missing")?;
    if !status.success() || !muxed.is_file() {
        return Err("encode");
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&muxed)
        .and_then(|f| f.sync_all())
        .map_err(|_| "write")?;
    lease.check()?;
    std::fs::hard_link(&muxed, path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "exists"
        } else {
            "publish"
        }
    })?;
    if let Some(obj) = meta.as_object_mut() {
        obj.insert("path".into(), json!(path));
        obj.insert("audio_device".into(), json!(audio_device));
        obj.insert("audio_enabled".into(), json!(true));
    }
    events::emit("published", json!({"path": path, "audio_enabled": true}));
    Ok(meta)
}
pub fn save(
    path: &Path,
    seconds: u32,
    id: Option<&str>,
    next: impl FnMut() -> Result<Image>,
) -> Result<Value> {
    checked_save(path, seconds, id, next, || Ok(()))
}
pub fn checked_save(
    path: &Path,
    seconds: u32,
    id: Option<&str>,
    mut next: impl FnMut() -> Result<Image>,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Value> {
    preflight(path, seconds)?;
    let video = seconds != 0;
    let suffix = if video { "mp4" } else { "png" };
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "invalid_output")?;
    let file = tmp.path().join(format!("candidate.{suffix}"));
    let count = (seconds * 10).max(1);
    let start = Instant::now();
    let mut dims = None;
    let mut previous = None;
    let mut dark = true;
    let mut age = 0;
    for n in 0..count {
        let due = start + Duration::from_millis(n as u64 * 100);
        if id.is_some() {
            std::thread::sleep(due.saturating_duration_since(Instant::now()))
        }
        check()?;
        let im = next()?;
        check()?;
        if let Some(p) = previous {
            fresh(p, im.stamp)?
        }
        previous = Some(im.stamp);
        if *dims.get_or_insert((im.w, im.h)) != (im.w, im.h) {
            return Err("format_changed");
        }
        if video && id.is_some() && due.elapsed() > Duration::from_millis(300) {
            return Err("late_frame");
        }
        dark &= im.rgb.iter().all(|&b| b < 5);
        let dest = if video {
            tmp.path().join(format!("{n:03}.png"))
        } else {
            file.clone()
        };
        std::fs::write(&dest, png(&im)?).map_err(|_| "write")?;
        if !video {
            verify(&std::fs::read(&dest).map_err(|_| "read")?, &im)?
        }
        age = im.received.elapsed().as_millis();
        events::emit(
            "capturing",
            json!({
                "frame": n + 1,
                "total": count,
                "black": dark,
                "processing_ms": age,
            }),
        );
    }
    drop(next);
    let (w, h) = dims.ok_or("empty")?;
    let elapsed = start.elapsed().as_millis();
    if video {
        events::emit(
            "encoding_started",
            json!({"frames": count, "width": w, "height": h}),
        );
        let job = win_os::ChildJob::new().ok();
        let mut child = Command::new(health::tool("ffmpeg")?)
            .current_dir(tmp.path())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-framerate",
                "10",
                "-i",
                "%03d.png",
                "-c:v",
                "mpeg4",
                "-q:v",
                "3",
                "candidate.mp4",
            ])
            .spawn()
            .map_err(|_| "ffmpeg_missing")?;
        if let Some(ref j) = job {
            let _ = j.assign(&child);
        }
        let encode_start = Instant::now();
        let timeout = Duration::from_secs((seconds as u64 * 5).max(15));
        let mut last_hb = Instant::now();
        loop {
            if let Err(e) = check() {
                let _ = child.kill();
                let _ = child.wait();
                events::emit("revoked", json!({"during": "encoding"}));
                return Err(e);
            }
            match child.try_wait().map_err(|_| "encode")? {
                Some(status) => {
                    if !status.success() {
                        return Err("encode");
                    }
                    break;
                }
                None => {
                    if encode_start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        events::emit(
                            "encode_timeout",
                            json!({"timeout_s": timeout.as_secs()}),
                        );
                        return Err("encode_timeout");
                    }
                    if last_hb.elapsed() >= Duration::from_secs(1) {
                        last_hb = Instant::now();
                        events::emit(
                            "encoding_heartbeat",
                            json!({"encode_ms": encode_start.elapsed().as_millis()}),
                        );
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
        events::emit("verifying", json!({"kind": "mp4", "frames": count}));
        check_video(&file, w, h, count)?;
    }
    // Same volume, complete and verified. Hard-link creation fails if another writer won.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .and_then(|f| f.sync_all())
        .map_err(|_| "write")?;
    check()?;
    std::fs::hard_link(&file, path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "exists"
        } else {
            "publish"
        }
    })?;
    events::emit(
        "published",
        json!({"path": path, "frames": count, "black": dark}),
    );
    Ok(
        json!({"path":path,"camera":id,"synthetic":id.is_none(),"width":w,"height":h,"frames":count,"duration_ms":seconds*1000,"collection_ms":elapsed,"last_frame_processing_ms":age,"black":dark,"signal":"unknown"}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revoke_before_publish() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("blocked.png");
        let mut calls = 0;
        let r = checked_save(&p, 0, None, pattern(), || {
            calls += 1;
            if calls == 3 { Err("revoked") } else { Ok(()) }
        });
        assert_eq!(r, Err("revoked"));
        assert_eq!(d.path().read_dir().unwrap().count(), 0);
    }
    #[test]
    fn no_clobber() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.png");
        save(&file, 0, None, pattern()).unwrap();
        let before = std::fs::read(&file).unwrap();
        assert_eq!(save(&file, 0, None, pattern()), Err("exists"));
        assert_eq!(before, std::fs::read(&file).unwrap());
    }
    #[test]
    fn disconnect() {
        let d = tempfile::tempdir().unwrap();
        let mut iter = pattern();
        let mut first = true;
        assert_eq!(
            save(&d.path().join("x.mp4"), 1, None, || {
                if std::mem::take(&mut first) {
                    iter()
                } else {
                    Err("disconnected")
                }
            }),
            Err("disconnected")
        );
        assert_eq!(d.path().read_dir().unwrap().count(), 0);
    }
    #[test]
    fn corrupt_and_stale() {
        let mut im = pattern()().unwrap();
        let bytes = png(&im).unwrap();
        assert!(verify(&bytes[..bytes.len() / 2], &im).is_err());
        im.received -= Duration::from_secs(3);
        assert_eq!(png(&im), Err("stale"));
    }
}
