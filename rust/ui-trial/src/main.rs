use slint::{
    ComponentHandle,
    platform::{
        self, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::rc::Rc;
slint::slint! {
 export component Operator inherits Window {
    width: 320px; height: 160px;
    in property <bool> live: false;
    background: live ? #125843 : #313440;
    Text { text: root.live ? "Snapshot enabled" : "Camera unavailable"; color: white; }
 }
}
struct Display(Rc<MinimalSoftwareWindow>);
impl platform::Platform for Display {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}
fn main() {
    let ctx = egui::Context::default();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    platform::set_platform(Box::new(Display(window.clone()))).unwrap();
    let op = Operator::new().unwrap();
    op.show().unwrap();
    window.set_size(slint::PhysicalSize::new(320, 160));
    let mut last = None;
    for live in [false, true, false] {
        let mut enabled = None;
        let out = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(if live {
                    "Camera active"
                } else {
                    "Camera unavailable"
                });
                enabled = Some(
                    ui.add_enabled(live, egui::Button::new("Snapshot"))
                        .enabled(),
                );
            });
        });
        assert_eq!(enabled, Some(live));
        assert!(!out.shapes.is_empty());
        op.set_live(live);
        let mut buf = vec![slint::Rgb8Pixel::default(); 320 * 160];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut buf, 320);
        }));
        assert_ne!(last, Some(buf[0]));
        last = Some(buf[0]);
        println!("live={live} egui enabled={enabled:?} Slint status={last:?}");
    }
}
