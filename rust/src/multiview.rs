use super::*;
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModeKey {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub pixel_format: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraSpec {
    pub id: String,
    pub override_mode: Option<ModeKey>,
}

fn parse_pixel_format(s: &str) -> Result<&'static str> {
    match s.to_ascii_lowercase().as_str() {
        "mjpeg" => Ok("mjpeg"),
        "nv12" => Ok("nv12"),
        "yuyv" => Ok("yuyv"),
        "rgb8" => Ok("rgb8"),
        "bgra8" => Ok("bgra8"),
        "rgba8" => Ok("rgba8"),
        _ => Err("invalid_format"),
    }
}

fn to_pixel_format(name: &str) -> Result<PixelFormat> {
    match name {
        "mjpeg" => Ok(PixelFormat::Mjpeg),
        "nv12" => Ok(PixelFormat::Nv12),
        "yuyv" => Ok(PixelFormat::Yuyv),
        "rgb8" => Ok(PixelFormat::Rgb8),
        "bgra8" => Ok(PixelFormat::Bgra8),
        "rgba8" => Ok(PixelFormat::Rgba8),
        _ => Err("invalid_format"),
    }
}

/// Parses `<id>` or `<id>:<W>x<H>@<fps>:<fmt>`.
/// Note: Windows device IDs contain backslashes and hashes, not `:`, except never at the tail format spec.
pub fn parse_spec(raw: &str) -> Result<CameraSpec> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("invalid_id");
    }
    let parts: Vec<&str> = trimmed.rsplitn(3, ':').collect();
    if parts.len() == 3 && parts[1].contains('@') && parts[1].contains('x') {
        let fmt = parse_pixel_format(parts[0])?;
        let (wh, fps_s) = parts[1].split_once('@').ok_or("invalid_format")?;
        let (w_s, h_s) = wh.split_once('x').ok_or("invalid_format")?;
        let width: u32 = w_s.parse().map_err(|_| "invalid_format")?;
        let height: u32 = h_s.parse().map_err(|_| "invalid_format")?;
        let fps: u32 = fps_s.parse().map_err(|_| "invalid_format")?;
        if width == 0 || height == 0 || fps == 0 {
            return Err("invalid_format");
        }
        let id = parts[2].trim();
        if id.is_empty() {
            return Err("invalid_id");
        }
        return Ok(CameraSpec {
            id: id.to_string(),
            override_mode: Some(ModeKey {
                width,
                height,
                fps,
                pixel_format: fmt,
            }),
        });
    }
    Ok(CameraSpec {
        id: trimmed.to_string(),
        override_mode: None,
    })
}

fn format_key(f: &cameras::FormatDescriptor) -> ModeKey {
    ModeKey {
        width: f.resolution.width,
        height: f.resolution.height,
        fps: f.framerate_range.max.round().max(1.0) as u32,
        pixel_format: pixel_format_name(f.pixel_format),
    }
}

pub fn common_modes(lists: &[Vec<ModeKey>]) -> Vec<ModeKey> {
    let Some((first, rest)) = lists.split_first() else {
        return Vec::new();
    };
    let mut acc: BTreeSet<ModeKey> = first.iter().cloned().collect();
    for list in rest {
        let cur: BTreeSet<ModeKey> = list.iter().cloned().collect();
        acc.retain(|k| cur.contains(k));
    }
    let mut out: Vec<ModeKey> = acc.into_iter().collect();
    out.sort_by(|a, b| {
        (b.width as u64 * b.height as u64)
            .cmp(&(a.width as u64 * a.height as u64))
            .then_with(|| b.fps.cmp(&a.fps))
            .then_with(|| (a.pixel_format != "mjpeg").cmp(&(b.pixel_format != "mjpeg")))
            .then_with(|| a.pixel_format.cmp(b.pixel_format))
    });
    out
}

pub fn select_best_independent(modes: &[ModeKey]) -> Result<ModeKey> {
    let mut sorted = modes.to_vec();
    sorted.sort_by(|a, b| {
        (b.width as u64 * b.height as u64)
            .cmp(&(a.width as u64 * a.height as u64))
            .then_with(|| b.fps.cmp(&a.fps))
            .then_with(|| (a.pixel_format != "mjpeg").cmp(&(b.pixel_format != "mjpeg")))
            .then_with(|| a.pixel_format.cmp(b.pixel_format))
    });
    sorted.into_iter().next().ok_or("no_format")
}

pub fn resolve_modes(
    specs: &[CameraSpec],
    available: &[Vec<ModeKey>],
    match_format: bool,
    requested_common: Option<&ModeKey>,
) -> Result<Vec<ModeKey>> {
    if specs.is_empty() || specs.len() != available.len() {
        return Err("invalid_id");
    }
    if match_format || requested_common.is_some() {
        if specs.iter().any(|s| s.override_mode.is_some()) {
            return Err("invalid_format");
        }
        let common = common_modes(available);
        if common.is_empty() {
            return Err("no_common_format");
        }
        let chosen = match requested_common {
            Some(req) => common
                .iter()
                .find(|m| *m == req)
                .cloned()
                .ok_or("no_common_format")?,
            None => common[0].clone(),
        };
        return Ok(vec![chosen; specs.len()]);
    }
    let mut selected = Vec::with_capacity(specs.len());
    for (spec, modes) in specs.iter().zip(available.iter()) {
        let chosen = match &spec.override_mode {
            Some(req) => modes
                .iter()
                .find(|m| *m == req)
                .cloned()
                .ok_or("no_format")?,
            None => select_best_independent(modes)?,
        };
        selected.push(chosen);
    }
    Ok(selected)
}

pub fn estimated_mbps(m: &ModeKey) -> f64 {
    let bpp = match m.pixel_format {
        "yuyv" => 16.0,
        "nv12" => 12.0,
        "rgb8" => 24.0,
        "rgba8" | "bgra8" => 32.0,
        // Conservative peak for UVC MJPEG streams.
        "mjpeg" => 1.8,
        _ => 16.0,
    };
    (m.width as f64 * m.height as f64 * m.fps as f64 * bpp) / 1_000_000.0
}

pub const USB2_USABLE_MBPS: f64 = 280.0;
pub const USB3_USABLE_MBPS: f64 = 3200.0;

fn mode_json(m: &ModeKey) -> Value {
    let mbps = (estimated_mbps(m) * 10.0).round() / 10.0;
    json!({
        "width": m.width,
        "height": m.height,
        "fps": m.fps,
        "pixel_format": m.pixel_format,
        "estimated_mbps": mbps,
    })
}

pub fn resolve_modes_with_budget(
    specs: &[CameraSpec],
    available: &[Vec<ModeKey>],
    match_format: bool,
    requested_common: Option<&ModeKey>,
    max_mbps: Option<f64>,
) -> Result<Vec<ModeKey>> {
    if let Some(cap) = max_mbps {
        if cap <= 0.0 || !cap.is_finite() {
            return Err("invalid_format");
        }
        if match_format || requested_common.is_some() {
            if specs.iter().any(|s| s.override_mode.is_some()) {
                return Err("invalid_format");
            }
            let common = common_modes(available);
            if common.is_empty() {
                return Err("no_common_format");
            }
            let per_cam_cap = cap / specs.len() as f64;
            let chosen = match requested_common {
                Some(req) => {
                    if estimated_mbps(req) > per_cam_cap {
                        return Err("bandwidth_exceeded");
                    }
                    common
                        .iter()
                        .find(|m| *m == req)
                        .cloned()
                        .ok_or("no_common_format")?
                }
                None => common
                    .into_iter()
                    .find(|m| estimated_mbps(m) <= per_cam_cap)
                    .ok_or("bandwidth_exceeded")?,
            };
            return Ok(vec![chosen; specs.len()]);
        }
        // Independent budget-aware selection: satisfy explicit overrides first, then fit remaining.
        let mut chosen = Vec::with_capacity(specs.len());
        let mut used = 0.0;
        let remaining_auto = specs.iter().filter(|s| s.override_mode.is_none()).count();
        for (spec, modes) in specs.iter().zip(available.iter()) {
            let m = match &spec.override_mode {
                Some(req) => modes
                    .iter()
                    .find(|m| *m == req)
                    .cloned()
                    .ok_or("no_format")?,
                None => {
                    let fair_share = ((cap - used) / remaining_auto.max(1) as f64).max(0.0);
                    let mut sorted = modes.to_vec();
                    sorted.sort_by(|a, b| {
                        (b.width as u64 * b.height as u64)
                            .cmp(&(a.width as u64 * a.height as u64))
                            .then_with(|| b.fps.cmp(&a.fps))
                            .then_with(|| (a.pixel_format != "mjpeg").cmp(&(b.pixel_format != "mjpeg")))
                    });
                    sorted
                        .into_iter()
                        .find(|m| estimated_mbps(m) <= fair_share)
                        .ok_or("bandwidth_exceeded")?
                }
            };
            used += estimated_mbps(&m);
            chosen.push(m);
        }
        if used > cap {
            return Err("bandwidth_exceeded");
        }
        return Ok(chosen);
    }
    resolve_modes(specs, available, match_format, requested_common)
}

pub fn plan(
    raw_specs: &[String],
    match_format: bool,
    shared_mode: Option<ModeKey>,
    max_mbps: Option<f64>,
) -> Result<Value> {
    if raw_specs.is_empty() {
        return Err("invalid_id");
    }
    let specs: Vec<CameraSpec> = raw_specs
        .iter()
        .map(|s| parse_spec(s))
        .collect::<Result<Vec<_>>>()?;
    let all_devices = devices()?;
    let mut resolved_devices = Vec::with_capacity(specs.len());
    let mut available_modes = Vec::with_capacity(specs.len());
    for spec in &specs {
        let d = unique(all_devices.iter().filter(|d| d.id.0 == spec.id).cloned())?;
        let caps = cameras::probe(&d).map_err(backend)?;
        let modes: Vec<ModeKey> = caps
            .formats
            .iter()
            .filter(|f| f.resolution.width > 0 && f.resolution.height > 0)
            .map(format_key)
            .collect();
        resolved_devices.push(d);
        available_modes.push(modes);
    }
    let common = common_modes(&available_modes);
    let chosen = resolve_modes_with_budget(
        &specs,
        &available_modes,
        match_format,
        shared_mode.as_ref(),
        max_mbps,
    )?;
    let total_mbps: f64 = chosen.iter().map(estimated_mbps).sum();
    let total_rounded = (total_mbps * 10.0).round() / 10.0;
    let usb2_ok = total_mbps <= USB2_USABLE_MBPS;
    let usb3_ok = total_mbps <= USB3_USABLE_MBPS;
    let hint = if !usb3_ok {
        Some("Exceeds conservative USB 3.0 budget; switch to mjpeg or lower resolution/fps (or pass --max-mbps 2800).")
    } else if !usb2_ok {
        Some("Fits USB 3.0 SuperSpeed but exceeds USB 2.0 High-Speed budget (~280 Mbps). On a shared USB 2.0 hub, prefer mjpeg or pass --max-mbps 280.")
    } else {
        None
    };
    let cameras_json: Vec<Value> = resolved_devices
        .iter()
        .zip(chosen.iter())
        .map(|(d, m)| {
            json!({
                "id": d.id.0,
                "name": d.name,
                "mode": mode_json(m),
            })
        })
        .collect();
    Ok(json!({
        "match_format": match_format || shared_mode.is_some(),
        "common_mode_count": common.len(),
        "max_mbps": max_mbps,
        "total_estimated_mbps": total_rounded,
        "usb2_compatible": usb2_ok,
        "usb3_compatible": usb3_ok,
        "bandwidth_hint": hint,
        "cameras": cameras_json,
    }))
}

/// Horizontal nearest-neighbor tile stitcher scaling all inputs to a shared height.
pub fn stitch_horizontal(images: &[Image]) -> Result<Image> {
    if images.is_empty() {
        return Err("empty");
    }
    let target_h = images.iter().map(|i| i.h).max().ok_or("empty")?.min(1080);
    if target_h == 0 {
        return Err("invalid_frame");
    }
    let scaled_widths: Vec<u32> = images
        .iter()
        .map(|im| {
            let w = ((im.w as u64 * target_h as u64) / im.h.max(1) as u64).max(1) as u32;
            w
        })
        .collect();
    let total_w: u32 = scaled_widths.iter().sum();
    if total_w == 0 || total_w > 1920 {
        // Fit total width within media::png's 1920x1080 bound while preserving aspect ratios.
        let scale = 1920.0 / total_w.max(1) as f64;
        let fit_h = ((target_h as f64 * scale).floor() as u32).max(1);
        let fit_widths: Vec<u32> = images
            .iter()
            .map(|im| ((im.w as f64 * fit_h as f64) / im.h.max(1) as f64).floor().max(1.0) as u32)
            .collect();
        let fit_total_w: u32 = fit_widths.iter().sum();
        return stitch_to(images, &fit_widths, fit_total_w, fit_h);
    }
    stitch_to(images, &scaled_widths, total_w, target_h)
}

fn stitch_to(images: &[Image], widths: &[u32], total_w: u32, target_h: u32) -> Result<Image> {
    let mut rgb = vec![0u8; (total_w * target_h * 3) as usize];
    let mut x_off = 0u32;
    for (im, &tile_w) in images.iter().zip(widths.iter()) {
        for y in 0..target_h {
            let sy = ((y as u64 * im.h as u64) / target_h as u64).min(im.h as u64 - 1) as usize;
            for x in 0..tile_w {
                let sx = ((x as u64 * im.w as u64) / tile_w as u64).min(im.w as u64 - 1) as usize;
                let src = (sy * im.w as usize + sx) * 3;
                let dst = (y as usize * total_w as usize + (x_off + x) as usize) * 3;
                rgb[dst..dst + 3].copy_from_slice(&im.rgb[src..src + 3]);
            }
        }
        x_off += tile_w;
    }
    Ok(Image {
        w: total_w,
        h: target_h,
        rgb,
        stamp: images[0].stamp,
        received: Instant::now(),
    })
}

pub fn capture_multiview(
    raw_specs: &[String],
    match_format: bool,
    shared_mode: Option<ModeKey>,
    max_mbps: Option<f64>,
    output: &Path,
) -> Result<Value> {
    if output.extension().and_then(|s| s.to_str()) != Some("png") {
        return Err("invalid_output");
    }
    if output.try_exists().map_err(|_| "invalid_output")? {
        return Err("exists");
    }
    let specs: Vec<CameraSpec> = raw_specs
        .iter()
        .map(|s| parse_spec(s))
        .collect::<Result<Vec<_>>>()?;
    let plan_val = plan(raw_specs, match_format, shared_mode, max_mbps)?;
    let chosen_modes = plan_val["cameras"]
        .as_array()
        .ok_or("backend_error")?
        .iter()
        .map(|c| {
            let m = &c["mode"];
            Ok(ModeKey {
                width: m["width"].as_u64().ok_or("backend_error")? as u32,
                height: m["height"].as_u64().ok_or("backend_error")? as u32,
                fps: m["fps"].as_u64().ok_or("backend_error")? as u32,
                pixel_format: parse_pixel_format(
                    m["pixel_format"].as_str().ok_or("backend_error")?,
                )?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let ids: Vec<String> = specs.iter().map(|s| s.id.clone()).collect();
    let mode_label = if match_format {
        "matched"
    } else {
        "independent"
    };
    let op = format!("Capture {} {}-camera multiview PNG", mode_label, specs.len());
    let mut lease = session::Lease::request_many(&ids, "CLI-MULTIVIEW", &op)?;
    events::emit(
        "plan_ready",
        json!({"cameras": specs.len(), "match_format": match_format}),
    );
    let all_devices = devices()?;
    let start = Instant::now();
    let barrier = std::sync::Barrier::new(specs.len());
    let aborted = std::sync::atomic::AtomicBool::new(false);
    let captured: Vec<(usize, Image, u128, u128)> = std::thread::scope(|scope| {
        let handles: Vec<_> = specs
            .iter()
            .zip(chosen_modes.iter())
            .enumerate()
            .map(|(idx, (spec, mode))| {
                let d = unique(all_devices.iter().filter(|d| d.id.0 == spec.id).cloned());
                let mode = mode.clone();
                let barrier = &barrier;
                let aborted = &aborted;
                scope.spawn(move || -> Result<(usize, Image, u128, u128)> {
                    let open_result = (|| -> Result<cameras::Camera> {
                        let d = d?;
                        let cfg = StreamConfig {
                            resolution: cameras::Resolution {
                                width: mode.width,
                                height: mode.height,
                            },
                            pixel_format: to_pixel_format(mode.pixel_format)?,
                            framerate: mode.fps,
                        };
                        let cam = cameras::open(&d, cfg).map_err(backend)?;
                        let read = |c: &cameras::Camera| {
                            cameras::next_frame(c, Duration::from_secs(2)).map_err(backend)
                        };
                        let _ = read(&cam)?;
                        for _ in 0..8 {
                            let frame = read(&cam)?;
                            if let Ok(rgb) = cameras::to_rgb8(&frame) {
                                if !is_black(&rgb) {
                                    break;
                                }
                            }
                        }
                        Ok(cam)
                    })();
                    let cam = match open_result {
                        Ok(c) => c,
                        Err(e) => {
                            aborted.store(true, std::sync::atomic::Ordering::Release);
                            barrier.wait();
                            return Err(e);
                        }
                    };
                    let warmup_ms = start.elapsed().as_millis();
                    events::emit(
                        "camera_warm",
                        json!({"index": idx, "warmup_ms": warmup_ms}),
                    );
                    barrier.wait();
                    if aborted.load(std::sync::atomic::Ordering::Acquire) {
                        return Err("worker");
                    }
                    // Common-t0 latch: grab the very next fresh frame from the warm stream.
                    let latch = cameras::next_frame(&cam, Duration::from_secs(2)).map_err(backend)?;
                    let latched_ms = start.elapsed().as_millis();
                    let rgb = cameras::to_rgb8(&latch).map_err(backend)?;
                    Ok((
                        idx,
                        Image {
                            w: latch.width,
                            h: latch.height,
                            rgb,
                            stamp: latch.timestamp,
                            received: Instant::now(),
                        },
                        warmup_ms,
                        latched_ms,
                    ))
                })
            })
            .collect();
        let mut results = Vec::with_capacity(handles.len());
        for h in handles {
            results.push(h.join().unwrap_or(Err("worker"))?);
        }
        Ok::<_, &'static str>(results)
    })?;
    lease.check()?;
    let mut ordered = captured;
    ordered.sort_by_key(|(idx, _, _, _)| *idx);
    let warmup_ms = ordered.iter().map(|(_, _, w, _)| *w).max().unwrap_or(0);
    let min_ms = ordered.iter().map(|(_, _, _, t)| *t).min().unwrap_or(0);
    let max_ms = ordered.iter().map(|(_, _, _, t)| *t).max().unwrap_or(0);
    let skew_ms = max_ms.saturating_sub(min_ms);
    events::emit(
        "barrier_latched",
        json!({"warmup_ms": warmup_ms, "skew_ms": skew_ms, "tile_count": ordered.len()}),
    );
    let images: Vec<Image> = ordered.into_iter().map(|(_, im, _, _)| im).collect();
    let stitched = stitch_horizontal(&images)?;
    let bytes = media::png(&stitched)?;
    media::verify(&bytes, &stitched)?;
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "invalid_output")?;
    let candidate = tmp.path().join("multiview.png");
    std::fs::write(&candidate, &bytes).map_err(|_| "write")?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&candidate)
        .and_then(|f| f.sync_all())
        .map_err(|_| "write")?;
    lease.check()?;
    std::fs::hard_link(&candidate, output).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "exists"
        } else {
            "publish"
        }
    })?;
    events::emit(
        "published",
        json!({"path": output, "width": stitched.w, "height": stitched.h, "skew_ms": skew_ms}),
    );
    Ok(json!({
        "path": output,
        "width": stitched.w,
        "height": stitched.h,
        "tile_count": images.len(),
        "warmup_ms": warmup_ms,
        "capture_ms": start.elapsed().as_millis(),
        "skew_ms": skew_ms,
        "sync_mode": "barrier_latch",
        "black": is_black(&stitched.rgb),
        "plan": plan_val,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(w: u32, h: u32, fps: u32, pf: &'static str) -> ModeKey {
        ModeKey {
            width: w,
            height: h,
            fps,
            pixel_format: pf,
        }
    }

    #[test]
    fn multiview_parse_spec_variants() {
        let plain = parse_spec(r"\\?\usb#vid_046d\global").unwrap();
        assert_eq!(plain.id, r"\\?\usb#vid_046d\global");
        assert!(plain.override_mode.is_none());

        let with_mode = parse_spec(r"\\?\usb#vid_046d\global:1280x720@30:mjpeg").unwrap();
        assert_eq!(with_mode.id, r"\\?\usb#vid_046d\global");
        assert_eq!(with_mode.override_mode, Some(mk(1280, 720, 30, "mjpeg")));

        assert_eq!(
            parse_spec("cam1:1280x720@30:invalidfmt"),
            Err("invalid_format")
        );
    }

    #[test]
    fn multiview_common_and_independent_modes() {
        let brio = vec![mk(3840, 2160, 30, "mjpeg"), mk(1280, 720, 30, "mjpeg")];
        let integ = vec![mk(1280, 720, 30, "mjpeg"), mk(640, 480, 30, "yuyv")];
        let specs = vec![parse_spec("brio").unwrap(), parse_spec("integ").unwrap()];

        let matched = resolve_modes(&specs, &[brio.clone(), integ.clone()], true, None).unwrap();
        assert_eq!(matched, vec![mk(1280, 720, 30, "mjpeg"), mk(1280, 720, 30, "mjpeg")]);

        let indep = resolve_modes(&specs, &[brio.clone(), integ.clone()], false, None).unwrap();
        assert_eq!(indep, vec![mk(3840, 2160, 30, "mjpeg"), mk(1280, 720, 30, "mjpeg")]);

        let disjoint = vec![mk(640, 480, 15, "nv12")];
        assert_eq!(
            resolve_modes(&specs, &[brio, disjoint], true, None),
            Err("no_common_format")
        );
    }

    #[test]
    fn stitch_horizontal_scales_to_common_height() {
        let a = Image {
            w: 160,
            h: 120,
            rgb: vec![200u8; 160 * 120 * 3],
            stamp: Duration::from_millis(10),
            received: Instant::now(),
        };
        let b = Image {
            w: 80,
            h: 60,
            rgb: vec![50u8; 80 * 60 * 3],
            stamp: Duration::from_millis(10),
            received: Instant::now(),
        };
        let out = stitch_horizontal(&[a, b]).unwrap();
        assert_eq!((out.w, out.h), (320, 120));
        assert_eq!(out.rgb.len(), (320 * 120 * 3) as usize);
    }

    #[test]
    fn usb_bandwidth_budget_selects_compatible_modes() {
        let brio = vec![
            mk(4096, 2160, 30, "mjpeg"),
            mk(1280, 720, 30, "mjpeg"),
            mk(640, 480, 30, "yuyv"),
        ];
        let integ = vec![
            mk(1280, 720, 30, "mjpeg"),
            mk(1280, 720, 30, "nv12"),
            mk(640, 480, 30, "yuyv"),
        ];
        let specs = vec![parse_spec("brio").unwrap(), parse_spec("integ").unwrap()];
        // Unconstrained independent picks 4K MJPEG (~478 Mbps) + 720p MJPEG (~50 Mbps)
        assert!(estimated_mbps(&mk(4096, 2160, 30, "mjpeg")) > USB2_USABLE_MBPS);
        assert!(estimated_mbps(&mk(1280, 720, 30, "mjpeg")) * 2.0 <= USB2_USABLE_MBPS);

        // Under USB 2.0 budget (280 Mbps), independent downgrades BRIO from 4K to 720p MJPEG
        let capped =
            resolve_modes_with_budget(&specs, &[brio.clone(), integ.clone()], false, None, Some(280.0))
                .unwrap();
        assert_eq!(capped, vec![mk(1280, 720, 30, "mjpeg"), mk(1280, 720, 30, "mjpeg")]);

        // Impossible cap fails closed
        assert_eq!(
            resolve_modes_with_budget(&specs, &[brio, integ], true, None, Some(10.0)),
            Err("bandwidth_exceeded")
        );
    }
}
