use super::*;
use eframe::egui::{self, Color32, RichText};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

type Choices = Vec<(String, String)>;
enum Request {
    Save(PathBuf),
    Record(PathBuf),
    Stop,
}
#[derive(Default)]
struct Feed {
    frame: Option<Image>,
    fault: Option<&'static str>,
    receipt: Option<String>,
}
struct Session {
    tx: mpsc::SyncSender<Request>,
    latest: Arc<Mutex<Feed>>,
    task: thread::JoinHandle<()>,
}
fn stream(id: Option<String>) -> Session {
    let (tx, rx) = mpsc::sync_channel(1);
    let latest = Arc::new(Mutex::new(Feed::default()));
    let shared = latest.clone();
    let task = thread::spawn(move || {
        let result = (|| -> Result<()> {
            let _lease = id.as_ref().map(|_| session::Lease::local()).transpose()?;
            let mut next: Box<dyn FnMut() -> Result<Image>> = match &id {
                Some(s) => Box::new(source(s)?),
                None => Box::new(pattern()),
            };
            loop {
                let command = rx.try_recv();
                if matches!(
                    command,
                    Ok(Request::Stop) | Err(mpsc::TryRecvError::Disconnected)
                ) {
                    return Ok(());
                }
                if id.is_none() {
                    thread::sleep(Duration::from_millis(65))
                }
                if let Ok(Request::Record(path)) = command {
                    let result =
                        media::checked_save(&path, 2, id.as_deref(), &mut next, || {
                            match rx.try_recv() {
                                Err(mpsc::TryRecvError::Empty) => Ok(()),
                                _ => Err("revoked"),
                            }
                        });
                    if result == Err("revoked") {
                        return Ok(());
                    }
                    shared.lock().unwrap().receipt = Some(match result {
                        Ok(_) => format!("Saved {}", path.display()),
                        Err(e) => format!("Clip failed · {e}"),
                    });
                    continue;
                }
                let frame = next()?;
                if let Ok(Request::Save(path)) = command {
                    let mut one = Some(frame);
                    let result = media::save(&path, 0, id.as_deref(), || one.take().ok_or("empty"));
                    shared.lock().unwrap().receipt = Some(match result {
                        Ok(_) => format!("Saved {}", path.display()),
                        Err(e) => format!("Save failed · {e}"),
                    });
                } else {
                    shared.lock().unwrap().frame = Some(frame)
                }
            }
        })();
        let mut feed = shared.lock().unwrap();
        feed.frame = None;
        feed.fault = result.err();
    });
    Session { tx, latest, task }
}
struct Panel {
    demo: bool,
    choices: Choices,
    selected: Option<usize>,
    scan: Option<thread::JoinHandle<Result<Choices>>>,
    session: Option<Session>,
    stopping: bool,
    pending: bool,
    recording: bool,
    texture: Option<egui::TextureHandle>,
    received: Option<Instant>,
    status: String,
    folder: String,
    black: bool,
}
impl Panel {
    fn new(demo: bool) -> Self {
        let mut app = Self {
            demo,
            choices: vec![],
            selected: None,
            scan: None,
            session: None,
            stopping: false,
            pending: false,
            recording: false,
            texture: None,
            received: None,
            status: String::new(),
            folder: std::env::current_dir()
                .unwrap_or_default()
                .display()
                .to_string(),
            black: false,
        };
        if demo {
            app.session = Some(stream(None))
        } else {
            app.refresh()
        }
        app
    }
    fn refresh(&mut self) {
        self.selected = None;
        self.choices.clear();
        self.status = "Scanning…".into();
        self.scan = Some(thread::spawn(|| {
            Ok(devices()?.into_iter().map(|d| (d.id.0, d.name)).collect())
        }));
    }
    fn stop(&mut self) {
        if let Some(s) = &self.session {
            let _ = s.tx.try_send(Request::Stop);
            self.stopping = true;
        }
        self.received = None;
        self.texture = None;
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if self.scan.as_ref().is_some_and(|s| s.is_finished()) {
            match self.scan.take().unwrap().join().unwrap_or(Err("worker")) {
                Ok(list) => {
                    self.choices = list;
                    self.status = if self.choices.is_empty() {
                        "No camera found. Connect a device and rescan."
                    } else {
                        "Select a source to begin."
                    }
                    .into()
                }
                Err(e) => self.status = format!("Scan failed · {e}"),
            }
        }
        let Some(s) = &self.session else { return };
        if self.stopping {
            let _ = s.tx.try_send(Request::Stop);
        }
        let mut feed = s.latest.lock().unwrap();
        if let Some(msg) = feed.receipt.take() {
            self.pending = false;
            self.recording = false;
            self.status = msg
        }
        if s.task.is_finished() {
            self.status = feed
                .fault
                .map(|e| format!("Preview ended · {e}. Rescan to retry."))
                .unwrap_or_else(|| "Stopped".into());
            drop(feed);
            self.session = None;
            self.stopping = false;
            self.pending = false;
            self.recording = false;
            self.texture = None;
            self.received = None;
            self.selected = None;
            return;
        }
        if self.stopping {
            return;
        }
        if let Some(f) = feed.frame.take() {
            drop(feed);
            self.received = Some(f.received);
            self.black = f.rgb.iter().all(|&b| b < 5);
            let pixels = egui::ColorImage::from_rgb([f.w as usize, f.h as usize], &f.rgb);
            if let Some(tex) = &mut self.texture {
                tex.set(pixels, egui::TextureOptions::LINEAR)
            } else {
                self.texture =
                    Some(ctx.load_texture("preview", pixels, egui::TextureOptions::LINEAR))
            }
        }
    }
    fn ready(&self) -> bool {
        !self.stopping
            && !self.pending
            && self.session.is_some()
            && self
                .received
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
    fn save(&mut self) {
        self.submit(false)
    }
    fn submit(&mut self, video: bool) {
        if !self.ready() {
            return;
        }
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = PathBuf::from(&self.folder).join(format!(
            "{}-{t}.{}",
            if self.demo { "demo" } else { "capture" },
            if video { "mp4" } else { "png" }
        ));
        if self
            .session
            .as_ref()
            .unwrap()
            .tx
            .try_send(if video {
                Request::Record(path)
            } else {
                Request::Save(path)
            })
            .is_ok()
        {
            self.pending = true;
            self.recording = video;
            self.status = if video {
                "Recording or verifying clip…"
            } else {
                "Saving next frame…"
            }
            .into()
        }
    }
    fn draw(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        ctx.request_repaint_after(Duration::from_millis(40));
        let idle = self.session.is_none() && self.scan.is_none();
        let accent = if self.recording {
            Color32::from_rgb(255, 111, 103)
        } else {
            Color32::from_rgb(89, 216, 190)
        };
        let mode = if self.stopping {
            "STOPPING"
        } else if self.recording {
            if self.demo {
                "DEMO CLIP"
            } else {
                "RECORDING / PROCESSING"
            }
        } else if self.demo {
            "SYNTHETIC DEMO"
        } else if self.session.is_none() {
            "IDLE"
        } else if self.received.is_none() {
            "OPENING"
        } else if self
            .received
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
        {
            "STALE"
        } else {
            "LIVE PREVIEW"
        };
        if !self.demo
            && self.session.is_some()
            && ctx.input(|i| i.viewport().minimized == Some(true))
        {
            self.stop()
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stop()
        }

        egui::TopBottomPanel::top("title").show(ctx, |ui| {
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ui.heading("AgentWebCam");
                ui.label(format!(
                    "Local operator · PID {} · Input disabled",
                    std::process::id()
                ));
                ui.separator();
                ui.label(RichText::new(mode).color(accent));
            });
            ui.add_space(8.);
        });
        egui::SidePanel::left("controls")
            .exact_width(255.)
            .show(ctx, |ui| {
                ui.add_space(15.);
                ui.strong("Source");
                if !self.demo {
                    let labels = session::friendly_labels(&self.choices);
                    ui.add_enabled_ui(idle, |ui| {
                        egui::ComboBox::from_id_salt("source")
                            .width(224.)
                            .selected_text(
                                self.selected
                                    .map(|i| labels[i].as_str())
                                    .unwrap_or("Choose camera"),
                            )
                            .show_ui(ui, |ui| {
                                for (i, label) in labels.iter().enumerate() {
                                    ui.selectable_value(&mut self.selected, Some(i), label);
                                }
                            });
                        if ui.button("Rescan").clicked() {
                            self.refresh()
                        }
                    });
                } else {
                    ui.label("Generated test pattern");
                }
                if self.session.is_none() {
                    if ui
                        .add_enabled(
                            idle && (self.demo || self.selected.is_some()),
                            egui::Button::new("Start preview"),
                        )
                        .clicked()
                    {
                        self.session =
                            Some(stream(self.selected.map(|i| self.choices[i].0.clone())));
                        self.status = "Waiting for frames".into()
                    }
                } else if ui
                    .add_enabled(!self.stopping, egui::Button::new("Stop preview"))
                    .clicked()
                {
                    self.stop()
                }
                ui.add_space(16.);
                ui.separator();
                ui.strong("Capture folder");
                ui.text_edit_singleline(&mut self.folder);
                if ui
                    .add_enabled(
                        self.ready() && !self.folder.trim().is_empty(),
                        egui::Button::new("Save next frame · PNG")
                            .min_size(egui::vec2(220., 36.))
                            .fill(Color32::from_rgb(20, 99, 94)),
                    )
                    .clicked()
                {
                    self.save()
                }
                ui.add_space(12.);
                if ui
                    .add_enabled(
                        self.ready() && !self.folder.trim().is_empty(),
                        egui::Button::new("Record 2 s · MP4"),
                    )
                    .clicked()
                {
                    self.submit(true)
                }
                ui.label(&self.status);
                ui.separator();
                ui.label("Esc stops this preview");
                ui.collapsing("Diagnostics", |ui| {
                    let h = health::report();
                    let p = external::policy_report();
                    ui.label(format!(
                        "FFmpeg present: {}\nffprobe present: {}\nLocal only: {}\nCamera policy allowed: {}\nMic policy allowed: {}\nInstall scope: {}\nExternal camera users: {}\nUpdates: manual",
                        h["ffmpeg_present"],
                        h["ffprobe_present"],
                        p["local_only"],
                        p["camera_policy_allowed"],
                        p["microphone_policy_allowed"],
                        p["recommended_install_scope"],
                        p["external_camera_users"]
                    ));
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            if let (Some(tex), Some(t)) = (&self.texture, self.received) {
                if t.elapsed() < Duration::from_secs(2) {
                    ui.label(format!(
                        "{} × {}   ·   received {} ms ago   ·   {}",
                        tex.size()[0],
                        tex.size()[1],
                        t.elapsed().as_millis(),
                        if self.black {
                            "Black scene · signal unknown"
                        } else {
                            "Signal unverified"
                        }
                    ));
                    let size = tex.size_vec2();
                    let room = ui.available_size();
                    ui.image((tex.id(), size * (room.x / size.x).min(room.y / size.y)));
                    return;
                }
            }
            ui.centered_and_justified(|ui| {
                ui.heading(if self.stopping {
                    "Releasing source…"
                } else if self.received.is_some() {
                    "Stale frame · preview hidden"
                } else {
                    "No current frame"
                });
            });
        });
    }
}
impl eframe::App for Panel {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx)
    }
}
pub fn start(demo: bool) -> eframe::Result {
    eframe::run_native(
        "AgentWebCam",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1024., 640.]),
            ..Default::default()
        },
        Box::new(move |_| Ok(Box::new(Panel::new(demo)))),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operator_journey() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = Panel::new(true);
        app.folder = dir.path().display().to_string();
        let pump = |a: &mut Panel| {
            let _ = ctx.run(Default::default(), |ctx| a.draw(ctx));
            thread::sleep(Duration::from_millis(20));
        };
        for _ in 0..100 {
            pump(&mut app);
            if app.ready() {
                break;
            }
        }
        assert!(app.ready());
        for count in 1..=2 {
            app.save();
            assert!(!app.ready());
            for _ in 0..150 {
                pump(&mut app);
                if !app.pending {
                    break;
                }
            }
            assert_eq!(dir.path().read_dir().unwrap().count(), count);
        }
        app.received = Some(Instant::now() - Duration::from_secs(3));
        assert!(!app.ready());
        app.stop();
        for _ in 0..100 {
            pump(&mut app);
            if app.session.is_none() {
                break;
            }
        }
        assert!(app.session.is_none() && !app.ready() && app.texture.is_none());
    }
}
