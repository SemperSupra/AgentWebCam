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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Preview,
    Profiles,
    MultiView,
    Topology,
    Controls,
}

struct Panel {
    tab: Tab,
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
    // Profiles tab state
    profiles: Vec<vantages::VantageProfile>,
    profile_name: String,
    profile_match_format: bool,
    profile_max_mbps: String,
    profile_audio: bool,
    profile_msg: String,
    // Multi-View tab state
    mv_selected: Vec<bool>,
    mv_match_format: bool,
    mv_max_mbps: String,
    mv_plan_text: String,
    mv_busy: bool,
    mv_task: Option<thread::JoinHandle<Result<String>>>,
    // Topology & Audio tab state
    topo_text: String,
    audio_text: String,
    topo_task: Option<thread::JoinHandle<Result<(String, String)>>>,
    // Controls tab state
    ctrl_cam_idx: Option<usize>,
    ctrl_caps: Option<Value>,
    ctrl_vals: Option<Value>,
    ctrl_msg: String,
}
impl Panel {
    fn new(demo: bool) -> Self {
        let mut app = Self {
            tab: Tab::Preview,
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
            profiles: vec![],
            profile_name: String::new(),
            profile_match_format: true,
            profile_max_mbps: "280".into(),
            profile_audio: false,
            profile_msg: String::new(),
            mv_selected: vec![],
            mv_match_format: true,
            mv_max_mbps: "280".into(),
            mv_plan_text: String::new(),
            mv_busy: false,
            mv_task: None,
            topo_text: "Click Refresh to inspect USB hub/controller topology.".into(),
            audio_text: String::new(),
            topo_task: None,
            ctrl_cam_idx: None,
            ctrl_caps: None,
            ctrl_vals: None,
            ctrl_msg: String::new(),
        };
        if demo {
            app.session = Some(stream(None))
        } else {
            app.refresh();
            app.reload_profiles();
        }
        app
    }
    fn reload_profiles(&mut self) {
        if let Ok(v) = vantages::list_profiles() {
            self.profiles = v["vantages"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| serde_json::from_value(item.clone()).ok())
                        .collect()
                })
                .unwrap_or_default();
        }
    }
    fn start_topo_refresh(&mut self) {
        if self.topo_task.is_some() {
            return;
        }
        self.topo_text = "Scanning USB topology & audio endpoints…".into();
        self.audio_text.clear();
        self.topo_task = Some(thread::spawn(|| {
            let topo = topology::probe_topology()?;
            let tree = topology::format_tree(&topo);
            let audio = topology::list_all_audio_endpoints()?;
            let audio_str = serde_json::to_string_pretty(&audio).unwrap_or_default();
            Ok((tree, audio_str))
        }));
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
                    self.mv_selected = vec![true; list.len()];
                    if self.ctrl_cam_idx.is_none() && !list.is_empty() {
                        self.ctrl_cam_idx = Some(0);
                    }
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
        if self.topo_task.as_ref().is_some_and(|t| t.is_finished()) {
            match self.topo_task.take().unwrap().join().unwrap_or(Err("worker")) {
                Ok((tree, audio)) => {
                    self.topo_text = tree;
                    self.audio_text = audio;
                }
                Err(e) => self.topo_text = format!("Topology failed · {e}"),
            }
        }
        if self.mv_task.as_ref().is_some_and(|t| t.is_finished()) {
            self.mv_busy = false;
            match self.mv_task.take().unwrap().join().unwrap_or(Err("worker")) {
                Ok(msg) => self.mv_plan_text = msg,
                Err(e) => self.mv_plan_text = format!("Multi-view failed · {e}"),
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
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.heading("AgentWebCam");
                ui.label(format!(
                    "Local operator · PID {} · Input disabled",
                    std::process::id()
                ));
                ui.separator();
                ui.label(RichText::new(mode).color(accent));
            });
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Preview, "Preview");
                if !self.demo {
                    ui.selectable_value(&mut self.tab, Tab::Profiles, "Profiles");
                    ui.selectable_value(&mut self.tab, Tab::MultiView, "Multi-View");
                    if ui
                        .selectable_label(self.tab == Tab::Topology, "Topology & Audio")
                        .clicked()
                    {
                        self.tab = Tab::Topology;
                        if self.topo_text.starts_with("Click Refresh") {
                            self.start_topo_refresh();
                        }
                    }
                    ui.selectable_value(&mut self.tab, Tab::Controls, "Controls");
                }
            });
            ui.add_space(4.);
        });
        if self.tab != Tab::Preview {
            egui::CentralPanel::default().show(ctx, |ui| match self.tab {
                Tab::Profiles => self.draw_profiles(ui),
                Tab::MultiView => self.draw_multiview(ui),
                Tab::Topology => self.draw_topology(ui),
                Tab::Controls => self.draw_controls(ui),
                Tab::Preview => {}
            });
            return;
        }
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
impl Panel {
    fn draw_profiles(&mut self, ui: &mut egui::Ui) {
        ui.heading("Vantage Profiles (CRUD)");
        ui.label("Named profiles survive USB port moves via VID/PID matching.");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Name:");
            ui.text_edit_singleline(&mut self.profile_name);
            ui.checkbox(&mut self.profile_match_format, "Match format");
            ui.label("Max Mbps:");
            ui.add(egui::TextEdit::singleline(&mut self.profile_max_mbps).desired_width(60.));
            ui.checkbox(&mut self.profile_audio, "Audio");
            if ui.button("Save from checked cameras").clicked() {
                let cams: Vec<String> = self
                    .choices
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.mv_selected.get(*i).copied().unwrap_or(false))
                    .map(|(_, (id, _))| id.clone())
                    .collect();
                let max_mbps = self.profile_max_mbps.trim().parse::<f64>().ok();
                let res = vantages::save_profile(vantages::VantageProfile {
                    name: self.profile_name.clone(),
                    cameras: cams,
                    match_format: self.profile_match_format,
                    max_mbps,
                    audio_enabled: self.profile_audio,
                    audio_device: None,
                    controls: std::collections::BTreeMap::new(),
                });
                match res {
                    Ok(_) => {
                        self.profile_msg = format!("Saved profile '{}'", self.profile_name.trim());
                        self.reload_profiles();
                    }
                    Err(e) => self.profile_msg = format!("Save failed · {e}"),
                }
            }
            if ui.button("Refresh").clicked() {
                self.reload_profiles();
            }
        });
        ui.horizontal(|ui| {
            let labels = session::friendly_labels(&self.choices);
            for (i, label) in labels.iter().enumerate() {
                if let Some(flag) = self.mv_selected.get_mut(i) {
                    ui.checkbox(flag, label);
                }
            }
        });
        if !self.profile_msg.is_empty() {
            ui.strong(&self.profile_msg);
        }
        ui.separator();
        let mut to_remove: Option<String> = None;
        let mut to_activate: Option<String> = None;
        let mut to_load: Option<vantages::VantageProfile> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.profiles.is_empty() {
                ui.label("No saved profiles yet. Check cameras above, enter a name, and click Save.");
            }
            for p in &self.profiles {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(&p.name);
                        ui.label(format!(
                            "· {} camera(s) · match={} · max_mbps={:?} · audio={}",
                            p.cameras.len(),
                            p.match_format,
                            p.max_mbps,
                            p.audio_enabled
                        ));
                        if ui.button("Activate").clicked() {
                            to_activate = Some(p.name.clone());
                        }
                        if ui.button("Load to editor").clicked() {
                            to_load = Some(p.clone());
                        }
                        if ui.button("Delete").clicked() {
                            to_remove = Some(p.name.clone());
                        }
                    });
                });
            }
        });
        if let Some(p) = to_load {
            self.profile_name = p.name;
            self.profile_match_format = p.match_format;
            self.profile_max_mbps = p.max_mbps.map(|m| m.to_string()).unwrap_or_default();
            self.profile_audio = p.audio_enabled;
            self.profile_msg = "Loaded into editor — modify and click Save to update.".into();
        }
        if let Some(name) = to_activate {
            match vantages::activate_profile(&name) {
                Ok(v) => {
                    self.profile_msg = format!(
                        "Activated '{name}' — {} Mbps (usb2={}, usb3={})",
                        v["plan"]["total_estimated_mbps"],
                        v["plan"]["usb2_compatible"],
                        v["plan"]["usb3_compatible"]
                    );
                }
                Err(e) => self.profile_msg = format!("Activate failed · {e}"),
            }
        }
        if let Some(name) = to_remove {
            match vantages::remove_profile(&name) {
                Ok(_) => {
                    self.profile_msg = format!("Deleted profile '{name}'");
                    self.reload_profiles();
                }
                Err(e) => self.profile_msg = format!("Delete failed · {e}"),
            }
        }
    }

    fn draw_multiview(&mut self, ui: &mut egui::Ui) {
        ui.heading("Multi-View (Matched & Independent Modes)");
        ui.label("Select cameras below to inspect the USB bandwidth plan or capture a synced side-by-side PNG.");
        ui.separator();
        let labels = session::friendly_labels(&self.choices);
        ui.horizontal(|ui| {
            for (i, label) in labels.iter().enumerate() {
                if let Some(flag) = self.mv_selected.get_mut(i) {
                    ui.checkbox(flag, label);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.mv_match_format, "Match common format");
            ui.label("Max Mbps:");
            ui.add(egui::TextEdit::singleline(&mut self.mv_max_mbps).desired_width(70.));
            let selected_ids: Vec<String> = self
                .choices
                .iter()
                .enumerate()
                .filter(|(i, _)| self.mv_selected.get(*i).copied().unwrap_or(false))
                .map(|(_, (id, _))| id.clone())
                .collect();
            let can_run = !self.mv_busy && !selected_ids.is_empty();
            if ui.add_enabled(can_run, egui::Button::new("Plan (Read-only)")).clicked() {
                let ids = selected_ids.clone();
                let match_fmt = self.mv_match_format;
                let max_mbps = self.mv_max_mbps.trim().parse::<f64>().ok();
                self.mv_busy = true;
                self.mv_plan_text = "Negotiating multi-view plan…".into();
                self.mv_task = Some(thread::spawn(move || {
                    let v = multiview::plan(&ids, match_fmt, None, max_mbps)?;
                    Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
                }));
            }
            if ui
                .add_enabled(can_run, egui::Button::new("Capture Synced PNG"))
                .clicked()
            {
                let match_fmt = self.mv_match_format;
                let max_mbps = self.mv_max_mbps.trim().parse::<f64>().ok();
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                let out_path = PathBuf::from(&self.folder).join(format!("multiview-{t}.png"));
                self.mv_busy = true;
                self.mv_plan_text = "Waiting for local consent & capturing…".into();
                self.mv_task = Some(thread::spawn(move || {
                    let v = multiview::capture_multiview(&selected_ids, match_fmt, None, max_mbps, &out_path)?;
                    Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
                }));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.monospace(&self.mv_plan_text);
        });
    }

    fn draw_topology(&mut self, ui: &mut egui::Ui) {
        ui.heading("USB Topology, Chained Hubs & Audio Pairing");
        if ui.button("Refresh").clicked() {
            self.start_topo_refresh();
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.strong("USB Tree");
            ui.monospace(&self.topo_text);
            if !self.audio_text.is_empty() {
                ui.separator();
                ui.strong("All Audio Endpoints (Standalone & Paired)");
                ui.monospace(&self.audio_text);
            }
        });
    }

    fn draw_controls(&mut self, ui: &mut egui::Ui) {
        ui.heading("Hardware Camera Controls (PTZ, Focus, Exposure)");
        let labels = session::friendly_labels(&self.choices);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("ctrl_cam")
                .selected_text(
                    self.ctrl_cam_idx
                        .and_then(|i| labels.get(i))
                        .map(|s| s.as_str())
                        .unwrap_or("Choose camera"),
                )
                .show_ui(ui, |ui| {
                    for (i, label) in labels.iter().enumerate() {
                        ui.selectable_value(&mut self.ctrl_cam_idx, Some(i), label);
                    }
                });
            if ui.button("Read current").clicked() {
                if let Some((id, _)) = self.ctrl_cam_idx.and_then(|i| self.choices.get(i)) {
                    match (probe_capabilities(id), controls::read(id)) {
                        (Ok(caps), Ok(vals)) => {
                            self.ctrl_caps = Some(caps["controls"].clone());
                            self.ctrl_vals = Some(vals["controls"].clone());
                            self.ctrl_msg = "Read current hardware controls.".into();
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            self.ctrl_msg = format!("Read failed · {e}");
                        }
                    }
                }
            }
            if ui.button("Reset to defaults (consented)").clicked() {
                if let Some((id, _)) = self.ctrl_cam_idx.and_then(|i| self.choices.get(i)) {
                    match controls::reset(id, "GUI") {
                        Ok(vals) => {
                            self.ctrl_vals = Some(vals["controls"].clone());
                            self.ctrl_msg = "Reset to device defaults.".into();
                        }
                        Err(e) => self.ctrl_msg = format!("Reset failed · {e}"),
                    }
                }
            }
        });
        if !self.ctrl_msg.is_empty() {
            ui.strong(&self.ctrl_msg);
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Some(vals) = &self.ctrl_vals {
                ui.strong("Current Values");
                ui.monospace(serde_json::to_string_pretty(vals).unwrap_or_default());
            } else {
                ui.label("Click 'Read current' to inspect supported ranges and live values.");
            }
            if let Some(caps) = &self.ctrl_caps {
                ui.separator();
                ui.strong("Supported Ranges");
                ui.monospace(serde_json::to_string_pretty(caps).unwrap_or_default());
            }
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
