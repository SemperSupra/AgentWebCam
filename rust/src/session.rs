use super::*;
use eframe::egui;
use std::{
    fs::File,
    io::{BufRead, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
};

use std::sync::{Mutex, OnceLock};

fn machine() -> &'static Mutex<lease_sm::LeaseMachine> {
    static SM: OnceLock<Mutex<lease_sm::LeaseMachine>> = OnceLock::new();
    SM.get_or_init(|| Mutex::new(lease_sm::LeaseMachine::new()))
}

pub struct Lease {
    _kernel: win_os::KernelMutex,
    _file: File,
    job: Option<win_os::ChildJob>,
    indicator: Option<Child>,
    epoch: u64,
}
fn lock(file: PathBuf) -> Result<File> {
    let f = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(file)
        .map_err(|e| {
            // Windows external exclusive opens (FileShare::None) raise ERROR_SHARING_VIOLATION (32).
            if cfg!(windows) && e.raw_os_error() == Some(32) {
                "busy"
            } else {
                "lock_unavailable"
            }
        })?;
    f.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => "busy",
        _ => "lock_unavailable",
    })?;
    Ok(f)
}
fn verify_device_match(
    id: &str,
    expected_name: &str,
    list: impl Iterator<Item = (String, String)>,
) -> Result<()> {
    let (_, current_name) = unique(list.filter(|(dev_id, _)| dev_id == id))?;
    if current_name != expected_name {
        return Err("device_changed");
    }
    Ok(())
}
fn short_id_tag(id: &str) -> String {
    let mut hash: u32 = 2166136261;
    for b in id.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    format!("{hash:06x}").chars().take(6).collect()
}

/// Formats human-friendly labels for a list of `(id, name)` pairs.
/// Unique names render cleanly as just `name`; duplicate names add a short `#N · xxxxxx` tag.
pub fn friendly_labels(items: &[(String, String)]) -> Vec<String> {
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for (_, name) in items {
        *counts.entry(name.as_str()).or_insert(0) += 1;
    }
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    items
        .iter()
        .map(|(id, name)| {
            let clean = name.trim();
            let base = if clean.is_empty() { "Camera" } else { clean };
            if counts.get(name.as_str()).copied().unwrap_or(0) > 1 {
                let n = seen.entry(name.as_str()).or_insert(0);
                *n += 1;
                format!("{base} (#{n} · {})", short_id_tag(id))
            } else {
                base.to_string()
            }
        })
        .collect()
}

fn stop_signal_path() -> Result<PathBuf> {
    let home = std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or("lock_unavailable")?;
    Ok(home.join(".agentwebcam-stop.signal"))
}

pub fn stop_requested_at(path: &std::path::Path) -> bool {
    path.exists()
}

pub fn request_global_stop() -> Result<Value> {
    let path = stop_signal_path()?;
    std::fs::write(&path, b"stop\n").map_err(|_| "stop_unavailable")?;
    events::emit("global_stop_set", json!({"path": path}));
    Ok(json!({"global_stop": true, "path": path}))
}

pub fn clear_global_stop() -> Result<Value> {
    let path = stop_signal_path()?;
    let existed = path.exists();
    if existed {
        std::fs::remove_file(&path).map_err(|_| "stop_unavailable")?;
    }
    events::emit("global_stop_cleared", json!({"was_set": existed}));
    Ok(json!({"global_stop": false, "was_set": existed}))
}

impl Lease {
    pub fn local() -> Result<Self> {
        let home = std::env::home_dir()
            .filter(|p| p.is_absolute())
            .ok_or("lock_unavailable")?;
        if stop_requested_at(&home.join(".agentwebcam-stop.signal")) {
            return Err("revoked");
        }
        let kernel = win_os::KernelMutex::try_acquire("AgentWebCam-Capture-Mutex")?;
        if kernel.recovered_abandoned {
            events::emit("lock_recovered", json!({"scope": kernel.scope}));
        }
        let file = lock(home.join(".agentwebcam-capture.lock"))?;
        let job = win_os::ChildJob::new().ok();
        let req_id = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let epoch = match machine().lock() {
            Ok(mut sm) => {
                // Local CLI/GUI callers start in Idle; reset stale state if needed via explicit transition.
                match sm.apply(lease_sm::Event::Request {
                    request_id: req_id,
                    actor: lease_sm::Actor::Automation("local".into()),
                }) {
                    Ok(lease_sm::Effect::PromptConsent { epoch }) => epoch,
                    Ok(lease_sm::Effect::BeginCapture { epoch }) => epoch,
                    _ => 0,
                }
            }
            Err(_) => 0,
        };
        Ok(Self {
            _kernel: kernel,
            _file: file,
            job,
            indicator: None,
            epoch,
        })
    }
    pub fn request(id: &str, origin: &str, operation: &str) -> Result<Self> {
        Self::request_many(&[id.to_string()], origin, operation)
    }
    /// Acquires the exclusive lease and requests local human approval for standalone audio (no camera).
    pub fn request_audio(device_name: &str, origin: &str, operation: &str) -> Result<Self> {
        let mut lease = Self::local()?;
        events::emit(
            "lock_acquired",
            json!({"origin": origin, "audio_device": device_name, "epoch": lease.epoch, "lock_scope": lease._kernel.scope}),
        );
        let exe = std::env::current_exe().map_err(|_| "indicator_unavailable")?;
        let mut child = Command::new(exe)
            .arg("indicator")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| "indicator_unavailable")?;
        let out = child.stdout.take().unwrap();
        if let Some(ref job) = lease.job {
            let _ = job.assign(&child);
        }
        lease.indicator = Some(child);
        let title = format!("{} · PID {} · {}", origin, std::process::id(), operation);
        writeln!(
            lease.indicator.as_mut().unwrap().stdin.as_mut().unwrap(),
            "{}",
            json!([title, device_name])
        )
        .map_err(|_| "indicator_unavailable")?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = std::io::BufReader::new(out).read_line(&mut line);
            let _ = tx.send(line);
        });
        let response = rx.recv_timeout(Duration::from_secs(30));
        if response.as_deref() != Ok("ALLOW\n") {
            events::emit("consent_denied", json!({"audio_device": device_name}));
            return Err("approval_required");
        }
        lease.check()?;
        events::emit("consent_granted", json!({"audio_device": device_name}));
        Ok(lease)
    }
    pub fn request_many(ids: &[String], origin: &str, operation: &str) -> Result<Self> {
        if ids.is_empty() {
            return Err("invalid_id");
        }
        let mut lease = Self::local()?;
        let ext_users = external::active_camera_users();
        if !ext_users.is_empty() {
            events::emit("external_camera_in_use", json!({"apps": ext_users}));
        }
        events::emit(
            "lock_acquired",
            json!({"origin": origin, "camera_count": ids.len(), "epoch": lease.epoch, "lock_scope": lease._kernel.scope}),
        );
        let all = devices()?;
        let mut approved = Vec::with_capacity(ids.len());
        for id in ids {
            let device = unique(all.iter().filter(|d| d.id.0 == *id))?;
            approved.push((id.clone(), device.name.clone()));
        }
        let labels = friendly_labels(&approved);
        let exe = std::env::current_exe().map_err(|_| "indicator_unavailable")?;
        let mut child = Command::new(exe)
            .arg("indicator")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| "indicator_unavailable")?;
        let out = child.stdout.take().unwrap();
        if let Some(ref job) = lease.job {
            let _ = job.assign(&child);
        }
        lease.indicator = Some(child);
        let title = format!("{} · PID {} · {}", origin, std::process::id(), operation);
        let label = labels.join("\n");
        writeln!(
            lease.indicator.as_mut().unwrap().stdin.as_mut().unwrap(),
            "{}",
            json!([title, label])
        )
        .map_err(|_| "indicator_unavailable")?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = std::io::BufReader::new(out).read_line(&mut line);
            let _ = tx.send(line);
        });
        let wait_start = Instant::now();
        let deadline = wait_start + Duration::from_secs(30);
        let mut last_hb = Instant::now();
        events::emit(
            "awaiting_consent",
            json!({"cameras": labels, "timeout_s": 30}),
        );
        let response = loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(line) => break Ok(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err("approval_required"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline {
                        break Err("approval_required");
                    }
                    if last_hb.elapsed() >= Duration::from_secs(1) {
                        last_hb = Instant::now();
                        events::emit(
                            "awaiting_consent_heartbeat",
                            json!({"waited_s": wait_start.elapsed().as_secs()}),
                        );
                    }
                }
            }
        };
        if response.as_deref() != Ok("ALLOW\n") {
            events::emit("consent_denied", json!({"cameras": labels}));
            return Err("approval_required");
        }
        lease.check()?;
        let after: Vec<(String, String)> = devices()?.into_iter().map(|d| (d.id.0, d.name)).collect();
        for (id, approved_name) in &approved {
            verify_device_match(id, approved_name, after.iter().cloned())?;
        }
        events::emit(
            "consent_granted",
            json!({"cameras": labels, "device_reverified": true}),
        );
        Ok(lease)
    }
    pub fn check(&mut self) -> Result<()> {
        if let Ok(p) = stop_signal_path() {
            if stop_requested_at(&p) {
                events::emit("revoked", json!({"reason": "global_stop"}));
                return Err("revoked");
            }
        }
        if let Some(child) = &mut self.indicator {
            if !matches!(child.try_wait(), Ok(None)) {
                return Err("revoked");
            }
        }
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(mut c) = self.indicator.take() {
            drop(c.stdin.take());
            let _ = c.kill();
            let _ = c.wait();
        }
        if self.epoch > 0 {
            if let Ok(mut sm) = machine().lock() {
                let _ = sm.apply(lease_sm::Event::Release { epoch: self.epoch });
            }
        }
    }
}
struct Prompt {
    title: String,
    device: String,
    active: bool,
    ended: mpsc::Receiver<()>,
    start: Instant,
}
impl eframe::App for Prompt {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.ended.try_recv().is_ok() || (!self.active && self.start.elapsed().as_secs() >= 29) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Keyboard-only AX: Escape always denies or stops the request immediately.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            std::process::exit(0);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(if self.active {
                "Camera authorized · capture or processing"
            } else {
                "Allow one camera request?"
            });
            ui.strong(&self.title);
            ui.label("Caller identity unverified · No keyboard or mouse control");
            egui::ScrollArea::vertical().max_height(68.).show(ui, |ui| {
                ui.label(&self.device);
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(if self.active { "STOP REQUEST" } else { "Deny" })
                            .fill(egui::Color32::from_rgb(157, 36, 49)),
                    )
                    .clicked()
                {
                    std::process::exit(0)
                }
                if !self.active && ui.button("Allow once").clicked() {
                    self.active = true;
                    println!("ALLOW");
                    let _ = std::io::stdout().flush();
                }
            });
            ui.label(if self.active {
                "Stop requests cancellation at the next checkpoint."
            } else {
                "No response denies access after 30 seconds."
            });
        });
    }
}
pub fn indicator() -> Result<()> {
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|_| "request")?;
    let [title, device]: [String; 2] = serde_json::from_str(&line).map_err(|_| "request")?;
    let (tx, ended) = mpsc::channel();
    thread::spawn(move || {
        let _ = std::io::stdin().read(&mut [0]);
        let _ = tx.send(());
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([520., 250.])
            .with_always_on_top()
            .with_minimize_button(false),
        ..Default::default()
    };
    eframe::run_native(
        "AgentWebCam · Camera request",
        options,
        Box::new(move |_| {
            Ok(Box::new(Prompt {
                title,
                device,
                active: false,
                ended,
                start: Instant::now(),
            }))
        }),
    )
    .map_err(|_| "graphics")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusivity_and_recovery() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("lease");
        let a = lock(p.clone()).unwrap();
        assert_eq!(lock(p.clone()).unwrap_err(), "busy");
        drop(a);
        assert!(lock(p).is_ok());
    }
    #[test]
    fn device_reverification_fails_closed() {
        let same = vec![("cam-1".into(), "Studio Cam".into())];
        assert!(verify_device_match("cam-1", "Studio Cam", same.into_iter()).is_ok());

        let swapped = vec![("cam-1".into(), "Other Cam".into())];
        assert_eq!(
            verify_device_match("cam-1", "Studio Cam", swapped.into_iter()),
            Err("device_changed")
        );

        assert_eq!(
            verify_device_match("cam-1", "Studio Cam", std::iter::empty()),
            Err("unavailable")
        );

        let dup = vec![
            ("cam-1".into(), "Studio Cam".into()),
            ("cam-1".into(), "Studio Cam".into()),
        ];
        assert_eq!(
            verify_device_match("cam-1", "Studio Cam", dup.into_iter()),
            Err("ambiguous_id")
        );
    }
    #[test]
    fn friendly_labels_hide_raw_paths_and_disambiguate_duplicates() {
        let items = vec![
            (r"\\?\usb#vid_046d&pid_085e\global".into(), "Logitech BRIO".into()),
            (r"\\?\usb#vid_0bda&a\global".into(), "Integrated Webcam".into()),
            (r"\\?\usb#vid_0bda&b\global".into(), "Integrated Webcam".into()),
        ];
        let labels = friendly_labels(&items);
        assert_eq!(labels[0], "Logitech BRIO");
        assert!(labels[1].starts_with("Integrated Webcam (#1 · "));
        assert!(labels[2].starts_with("Integrated Webcam (#2 · "));
        assert_ne!(labels[1], labels[2]);
        assert!(!labels[0].contains("vid_"));
    }
    #[test]
    fn global_stop_signal_preempts() {
        let d = tempfile::tempdir().unwrap();
        let sig = d.path().join("stop.signal");
        assert!(!stop_requested_at(&sig));
        std::fs::write(&sig, b"stop").unwrap();
        assert!(stop_requested_at(&sig));
        std::fs::remove_file(&sig).unwrap();
        assert!(!stop_requested_at(&sig));
    }
}
