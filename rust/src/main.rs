mod audio;
mod controls;
mod events;
mod external;
mod health;
mod lease_sm;
mod media;
mod multiview;
mod naming;
mod operator;
mod server;
mod session;
mod topology;
mod vantages;
mod win_os;
use cameras::{Device, Error, PixelFormat, StreamConfig};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
type Result<T, E = &'static str> = std::result::Result<T, E>;

#[derive(Parser)]
#[command(
    version,
    about = "Local observation. No default device and no overwrite."
)]
struct App {
    /// Emit structured JSONL lifecycle and heartbeat events to stderr.
    #[arg(long, global = true)]
    events: bool,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Report dependency presence and permission limits without opening a device.
    Doctor,
    #[command(hide = true)]
    Indicator,
    /// Open the operator window. Demo never touches a camera.
    Gui {
        #[arg(long)]
        demo: bool,
    },
    /// List OS device IDs. Re-list after any connection change.
    List,
    /// Show read-only USB hub/controller topology for attached cameras.
    Topology {
        /// Print a human-friendly indented tree instead of JSON.
        #[arg(long)]
        tree: bool,
    },
    /// Inspect OS camera/microphone privacy policies, elevation, and allowed install scopes.
    Policy,
    /// Manage persistent named vantage profiles (survive USB port moves via VID/PID).
    Vantage {
        #[command(subcommand)]
        op: VantageOp,
    },
    /// Discover and record standalone audio endpoints (no camera required).
    Audio {
        #[command(subcommand)]
        op: AudioOp,
    },
    /// Read, adjust (consented), or reset hardware camera controls (PTZ, focus, exposure, etc.).
    Control {
        #[command(subcommand)]
        op: ControlOp,
    },
    /// Set the global stop signal so all active CLI/MCP captures preempt immediately.
    Stop,
    /// Clear the global stop signal to allow new consented captures.
    Resume,
    /// Probe full read-only format capabilities for an explicit device ID without opening a stream.
    Capabilities {
        #[arg(long)]
        camera: String,
    },
    /// Plan or capture a combined side-by-side multi-view PNG across cameras (matched or independent modes).
    Multiview {
        /// Camera spec: `<id>` or `<id>:<W>x<H>@<fps>:<fmt>`. Repeatable.
        #[arg(long = "camera", required = true)]
        cameras: Vec<String>,
        /// Force all cameras into a single common format/mode intersection.
        #[arg(long)]
        match_format: bool,
        /// Optional aggregate USB bandwidth cap in Mbps (e.g. 280 for USB 2.0 hubs).
        #[arg(long)]
        max_mbps: Option<f64>,
        /// Optional output PNG path. Omit for read-only negotiation plan.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Save one verified PNG from an explicit device ID.
    Snap {
        #[arg(long)]
        camera: String,
        #[arg(long)]
        output: PathBuf,
    },
    /// Record a short MP4 (silent by default). Requires ffmpeg and ffprobe.
    Record {
        #[arg(long)]
        camera: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long,default_value_t=2,value_parser=clap::value_parser!(u32).range(1..=10))]
        seconds: u32,
        /// Opt-in: record paired composite camera microphone (separate explicit consent label).
        #[arg(long)]
        audio: bool,
        /// Optional explicit audio input device name (implies --audio).
        #[arg(long)]
        audio_device: Option<String>,
    },
    /// Synthetic pattern, no device access. PNG by default, MP4 with --video.
    SelfTest {
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        video: bool,
    },
    /// Local MCP over stdio. List devices and return PNG snapshots inline.
    Mcp,
}
#[derive(Subcommand)]
enum ControlOp {
    /// Read current hardware control values without opening a stream.
    Get {
        #[arg(long)]
        camera: String,
    },
    /// Apply requested hardware control values (requires local human approval).
    Set {
        #[arg(long)]
        camera: String,
        #[arg(long)]
        focus: Option<f32>,
        #[arg(long)]
        auto_focus: Option<bool>,
        #[arg(long)]
        exposure: Option<f32>,
        #[arg(long)]
        auto_exposure: Option<bool>,
        #[arg(long)]
        white_balance: Option<f32>,
        #[arg(long)]
        auto_white_balance: Option<bool>,
        #[arg(long)]
        brightness: Option<f32>,
        #[arg(long)]
        contrast: Option<f32>,
        #[arg(long)]
        saturation: Option<f32>,
        #[arg(long)]
        sharpness: Option<f32>,
        #[arg(long)]
        gain: Option<f32>,
        #[arg(long)]
        backlight: Option<f32>,
        #[arg(long)]
        pan: Option<f32>,
        #[arg(long)]
        tilt: Option<f32>,
        #[arg(long)]
        zoom: Option<f32>,
    },
    /// Reset hardware controls to device defaults (requires local human approval).
    Reset {
        #[arg(long)]
        camera: String,
    },
}
#[derive(Subcommand)]
enum AudioOp {
    /// List all connected microphones and speakers, marking standalone vs camera-paired.
    List,
    /// Record standalone audio (no camera required) to a new WAV file.
    Record {
        #[arg(long)]
        device: String,
        #[arg(long,default_value_t=2,value_parser=clap::value_parser!(u32).range(1..=10))]
        seconds: u32,
        #[arg(long)]
        output: PathBuf,
    },
}
#[derive(Subcommand)]
enum VantageOp {
    Save {
        #[arg(long)]
        name: String,
        #[arg(long = "camera", required = true)]
        cameras: Vec<String>,
        #[arg(long)]
        match_format: bool,
        #[arg(long)]
        max_mbps: Option<f64>,
        #[arg(long)]
        audio: bool,
        #[arg(long)]
        audio_device: Option<String>,
    },
    Update {
        #[arg(long)]
        name: String,
        #[arg(long = "camera")]
        cameras: Option<Vec<String>>,
        #[arg(long)]
        match_format: Option<bool>,
        #[arg(long)]
        max_mbps: Option<f64>,
        #[arg(long)]
        audio_enabled: Option<bool>,
        #[arg(long)]
        audio_device: Option<String>,
    },
    List,
    Show {
        #[arg(long)]
        name: String,
    },
    Activate {
        #[arg(long)]
        name: String,
    },
    Remove {
        #[arg(long)]
        name: String,
    },
}
fn backend(e: Error) -> &'static str {
    match e {
        Error::PermissionDenied => "permission_denied",
        Error::DeviceInUse => "busy",
        Error::Timeout => "timeout",
        Error::DeviceNotFound(_) => "unavailable",
        Error::StreamEnded => "disconnected",
        _ => "backend_error",
    }
}
fn devices() -> Result<Vec<Device>> {
    cameras::devices().map_err(backend)
}
fn list() -> Result<Value> {
    Ok(
        json!({"cameras":devices()?.iter().map(|d|json!({"id":d.id.0,"name":d.name,"position":format!("{:?}",d.position),"transport":format!("{:?}",d.transport)})).collect::<Vec<_>>()}),
    )
}
fn pixel_format_name(pf: PixelFormat) -> &'static str {
    match pf {
        PixelFormat::Mjpeg => "mjpeg",
        PixelFormat::Nv12 => "nv12",
        PixelFormat::Yuyv => "yuyv",
        PixelFormat::Rgb8 => "rgb8",
        PixelFormat::Bgra8 => "bgra8",
        PixelFormat::Rgba8 => "rgba8",
        _ => "other",
    }
}
fn summarize_formats(formats: &[cameras::FormatDescriptor]) -> (Vec<Value>, Option<Value>) {
    let mut rows: Vec<(u32, u32, f64, f64, &'static str)> = formats
        .iter()
        .map(|f| {
            (
                f.resolution.width,
                f.resolution.height,
                f.framerate_range.min,
                f.framerate_range.max,
                pixel_format_name(f.pixel_format),
            )
        })
        .collect();
    rows.sort_by(|a, b| {
        (b.0 as u64 * b.1 as u64)
            .cmp(&(a.0 as u64 * a.1 as u64))
            .then_with(|| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.4.cmp(b.4))
    });
    let max_res = rows
        .first()
        .map(|r| json!({"width": r.0, "height": r.1}));
    let list = rows
        .into_iter()
        .map(|(w, h, fps_min, fps_max, pf)| {
            json!({
                "width": w,
                "height": h,
                "fps_min": fps_min,
                "fps_max": fps_max,
                "pixel_format": pf,
            })
        })
        .collect();
    (list, max_res)
}
fn range_json(r: &Option<cameras::controls::ControlRange>) -> Value {
    match r {
        Some(c) => json!({"min": c.min, "max": c.max, "step": c.step, "default": c.default}),
        None => Value::Null,
    }
}
fn controls_json(d: &Device) -> Value {
    match cameras::controls::control_capabilities(d) {
        Ok(c) => json!({
            "available": true,
            "focus": range_json(&c.focus),
            "auto_focus": c.auto_focus,
            "exposure": range_json(&c.exposure),
            "auto_exposure": c.auto_exposure,
            "white_balance_temperature": range_json(&c.white_balance_temperature),
            "auto_white_balance": c.auto_white_balance,
            "brightness": range_json(&c.brightness),
            "contrast": range_json(&c.contrast),
            "saturation": range_json(&c.saturation),
            "sharpness": range_json(&c.sharpness),
            "gain": range_json(&c.gain),
            "backlight_compensation": range_json(&c.backlight_compensation),
            "power_line_frequency": c.power_line_frequency.map(|p| json!({
                "disabled": p.disabled,
                "hz50": p.hz50,
                "hz60": p.hz60,
                "auto": p.auto,
                "default": format!("{:?}", p.default),
            })),
            "pan": range_json(&c.pan),
            "tilt": range_json(&c.tilt),
            "zoom": range_json(&c.zoom),
        }),
        Err(e) => json!({"available": false, "error": backend(e)}),
    }
}
fn probe_capabilities(id: &str) -> Result<Value> {
    if id.trim().is_empty() {
        return Err("invalid_id");
    }
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    let caps = cameras::probe(&d).map_err(backend)?;
    let (formats, max_resolution) = summarize_formats(&caps.formats);
    let controls = controls_json(&d);
    Ok(json!({
        "id": d.id.0,
        "name": d.name,
        "position": format!("{:?}", d.position),
        "transport": format!("{:?}", d.transport),
        "format_count": formats.len(),
        "max_resolution": max_resolution,
        "formats": formats,
        "controls_exposed": controls["available"] == true,
        "controls": controls,
    }))
}
fn unique<T>(mut iter: impl Iterator<Item = T>) -> Result<T> {
    let first = iter.next().ok_or("unavailable")?;
    if iter.next().is_some() {
        return Err("ambiguous_id");
    }
    Ok(first)
}
fn open(id: &str) -> Result<cameras::Camera> {
    if id.trim().is_empty() {
        return Err("invalid_id");
    }
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    let caps = cameras::probe(&d).map_err(backend)?;
    let f = caps
        .formats
        .iter()
        .filter(|f| {
            matches!(
                f.pixel_format,
                PixelFormat::Mjpeg
                    | PixelFormat::Nv12
                    | PixelFormat::Yuyv
                    | PixelFormat::Rgb8
                    | PixelFormat::Bgra8
                    | PixelFormat::Rgba8
            ) && f.resolution.width <= 1920
                && f.resolution.height <= 1080
                && f.resolution.width > 0
                && f.resolution.height > 0
        })
        .min_by_key(|f| {
            (
                f.resolution.width.abs_diff(1280) + f.resolution.height.abs_diff(720),
                f.pixel_format != PixelFormat::Mjpeg,
            )
        })
        .ok_or("no_format")?;
    let config = StreamConfig {
        resolution: f.resolution,
        pixel_format: f.pixel_format,
        framerate: f.framerate_range.max.round().max(1.) as u32,
    };
    cameras::open(&d, config).map_err(backend)
}
struct Image {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
    stamp: Duration,
    received: Instant,
}
fn fresh(previous: Duration, current: Duration) -> Result<()> {
    if current <= previous {
        Err("stale")
    } else {
        Ok(())
    }
}
fn is_black(rgb: &[u8]) -> bool {
    rgb.iter().all(|&b| b < 5)
}
fn source(id: &str) -> Result<impl FnMut() -> Result<Image>> {
    let cam = open(id)?;
    let read =
        |cam: &cameras::Camera| cameras::next_frame(cam, Duration::from_secs(2)).map_err(backend);
    let mut stamp = read(&cam)?.timestamp;
    for _ in 0..3 {
        stamp = read(&cam)?.timestamp
    }
    // Some USB cameras (e.g. Logitech BRIO) emit dark auto-exposure frames on cold open/replug.
    // Perform a bounded extra warmup while still reporting `black: true` if the scene stays dark.
    for _ in 0..8 {
        let frame = read(&cam)?;
        stamp = frame.timestamp;
        if let Ok(rgb) = cameras::to_rgb8(&frame) {
            if !is_black(&rgb) {
                break;
            }
        }
    }
    Ok(move || {
        let mut frame = read(&cam)?;
        // Bound draining even on a continuously busy producer.
        for _ in 0..8 {
            match cameras::try_next_frame(&cam) {
                Some(v) => frame = v.map_err(backend)?,
                None => break,
            }
        }
        let received = Instant::now();
        fresh(stamp, frame.timestamp)?;
        stamp = frame.timestamp;
        let rgb = cameras::to_rgb8(&frame).map_err(backend)?;
        Ok(Image {
            w: frame.width,
            h: frame.height,
            rgb,
            stamp,
            received,
        })
    })
}
fn pattern() -> impl FnMut() -> Result<Image> {
    let mut i = 0u64;
    move || {
        i += 1;
        let rgb = (0..160 * 120)
            .flat_map(|x| [(x % 160) as u8, (x / 160) as u8, (i * 17) as u8])
            .collect();
        Ok(Image {
            w: 160,
            h: 120,
            rgb,
            stamp: Duration::from_millis(i * 100),
            received: Instant::now(),
        })
    }
}
fn run(a: Action) -> Result<Value> {
    match a {
        Action::Doctor => Ok(health::report()),
        Action::Indicator => unreachable!(),
        Action::List => list(),
        Action::Topology { tree: _ } => topology::probe_topology(),
        Action::Policy => Ok(external::policy_report()),
        Action::Vantage { op } => match op {
            VantageOp::Save {
                name,
                cameras,
                match_format,
                max_mbps,
                audio,
                audio_device,
            } => vantages::save_profile(vantages::VantageProfile {
                name,
                cameras,
                match_format,
                max_mbps,
                audio_enabled: audio || audio_device.is_some(),
                audio_device,
                controls: std::collections::BTreeMap::new(),
            }),
            VantageOp::Update {
                name,
                cameras,
                match_format,
                max_mbps,
                audio_enabled,
                audio_device,
            } => vantages::update_profile(
                &name,
                cameras,
                match_format,
                max_mbps,
                audio_enabled,
                audio_device,
            ),
            VantageOp::List => vantages::list_profiles(),
            VantageOp::Show { name } => vantages::show_profile(&name),
            VantageOp::Activate { name } => vantages::activate_profile(&name),
            VantageOp::Remove { name } => vantages::remove_profile(&name),
        },
        Action::Audio { op } => match op {
            AudioOp::List => topology::list_all_audio_endpoints(),
            AudioOp::Record {
                device,
                seconds,
                output,
            } => audio::record_standalone(&device, seconds, &output),
        },
        Action::Control { op } => match op {
            ControlOp::Get { camera } => controls::read(&camera),
            ControlOp::Set {
                camera,
                focus,
                auto_focus,
                exposure,
                auto_exposure,
                white_balance,
                auto_white_balance,
                brightness,
                contrast,
                saturation,
                sharpness,
                gain,
                backlight,
                pan,
                tilt,
                zoom,
            } => controls::set(
                &camera,
                &controls::ControlPatch {
                    focus,
                    auto_focus,
                    exposure,
                    auto_exposure,
                    white_balance_temperature: white_balance,
                    auto_white_balance,
                    brightness,
                    contrast,
                    saturation,
                    sharpness,
                    gain,
                    backlight_compensation: backlight,
                    pan,
                    tilt,
                    zoom,
                },
                "CLI",
            ),
            ControlOp::Reset { camera } => controls::reset(&camera, "CLI"),
        },
        Action::Stop => session::request_global_stop(),
        Action::Resume => session::clear_global_stop(),
        Action::Capabilities { camera } => probe_capabilities(&camera),
        Action::Multiview {
            cameras,
            match_format,
            max_mbps,
            output,
        } => match output {
            Some(path) => multiview::capture_multiview(&cameras, match_format, None, max_mbps, &path),
            None => multiview::plan(&cameras, match_format, None, max_mbps),
        },
        Action::Snap { camera, output } => media::capture(&output, 0, &camera, "CLI"),
        Action::Record {
            camera,
            output,
            seconds,
            audio,
            audio_device,
        } => {
            if audio || audio_device.is_some() {
                let topo = topology::probe_topology()?;
                let mic = audio::select_audio_input(&camera, audio_device.as_deref(), &topo)?;
                media::capture_with_audio(&output, seconds, &camera, "CLI", &mic)
            } else {
                media::capture(&output, seconds, &camera, "CLI")
            }
        }
        Action::SelfTest { output, video } => {
            media::save(&output, u32::from(video), None, pattern())
        }
        Action::Gui { .. } | Action::Mcp => unreachable!(),
    }
}
fn envelope(v: Result<Value>) -> Value {
    match v {
        Ok(data) => json!({"version":1,"ok":true,"data":data}),
        Err(code) => {
            json!({"version":1,"ok":false,"error":code,"retry":match code{"approval_required"=>"obtain local permission before retrying","audio_unavailable"=>"connect a paired mic or pass --audio-device <name>","device_changed"=>"list devices again and request new local approval","control_unsupported"=>"inspect capabilities --camera <id> for supported controls","control_out_of_range"=>"pick a value within the reported min..max range","invalid_control_value"=>"provide a finite number","encode_timeout"=>"lower clip duration or check encoder load","bandwidth_exceeded"=>"raise --max-mbps, switch to mjpeg, or lower resolution/fps","no_common_format"=>"disable --match-format to let cameras vary independently","invalid_format"=>"use <id> or <id>:<W>x<H>@<fps>:<fmt>","revoked"=>"stop and consult the operator","exists"=>"choose a new path","permission_denied"=>"check local camera permissions","busy"=>"release the other camera owner","invalid_output"=>"check extension and parent directory",_=>"check source and dependencies, then list again"}})
        }
    }
}
fn main() {
    let args = App::parse();
    events::enable(args.events);
    if matches!(args.command, Action::Indicator) {
        if session::indicator().is_err() {
            std::process::exit(1)
        }
        return;
    }
    if let Action::Gui { demo } = args.command {
        if let Err(e) = operator::start(demo) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if matches!(args.command, Action::Mcp) {
        if server::start().is_err() {
            std::process::exit(1)
        }
        return;
    }
    if matches!(args.command, Action::Topology { tree: true }) {
        match topology::probe_topology() {
            Ok(report) => {
                print!("{}", topology::format_tree(&report));
                return;
            }
            Err(e) => {
                println!("{}", envelope(Err(e)));
                std::process::exit(1);
            }
        }
    }
    let v = run(args.command);
    let failed = v.is_err();
    println!("{}", envelope(v));
    if failed {
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity() {
        assert_eq!(unique([1, 1].into_iter()), Err("ambiguous_id"));
        assert_eq!(unique(std::iter::empty::<u8>()), Err("unavailable"))
    }
    #[test]
    fn timestamps() {
        assert_eq!(fresh(Duration::ZERO, Duration::ZERO), Err("stale"));
        assert!(fresh(Duration::from_secs(1), Duration::ZERO).is_err())
    }
    #[test]
    fn black_frame_detection() {
        assert!(is_black(&[0, 1, 4, 0, 2, 3]));
        assert!(!is_black(&[0, 1, 5, 0, 2, 3]));
    }
    #[test]
    fn summarize_formats_empty() {
        let (rows, max_res) = summarize_formats(&[]);
        assert!(rows.is_empty());
        assert!(max_res.is_none());
    }
}
