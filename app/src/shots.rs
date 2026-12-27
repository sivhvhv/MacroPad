//! Nur im Entwicklungs-Build: Bilder der Oberfläche speichern (--shots <Ordner>).
use crate::app::App;
use crate::boards::{Board, Kind};
use crate::model::*;
use crate::theme;
use crate::wizard::Wizard;
use eframe::egui::{Context, Ui, ViewportCommand};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

pub const VIEWS: [&str; 5] = ["dunkel", "hell", "makro", "assistent", "dialog"];

/// Beispielzustand ohne angeschlossenes Board.
pub fn prepare(app: &mut App, ctx: &Context, view: &str) {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("examples");
    let example = if view == "hell" { "esp32-s3" } else { "raspberry-pi-pico" };
    app.dirty = false;
    app.connect(Board {
        kind: Kind::Circuit, key: format!("demo-{view}"), title: format!("{} (E:)", if view == "hell" { "ESP32-S3" } else { "Raspberry Pi Pico" }),
        root: examples.join(example), port: String::new(), uid: String::new(), hint: "", needs_dtr: false,
    });
    app.dark = view != "hell";
    theme::apply(ctx, app.palette());
    let (w, h) = (600usize, 338usize);
    let px = (0..w * h).flat_map(|i| {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        let k = (x + y) / (w + h) as f32;
        let mix = |a: f32, b: f32| (a + (b - a) * k) as u8;
        if (x - 300.0).hypot(y - 169.0) < 140.0 { [255, 215, 0, 255] } else { [mix(215.0, 40.0), mix(90.0, 165.0), mix(45.0, 210.0), 255] }
    }).collect();
    app.profiles[0].source = Some(Arc::new(crate::picture::Image { w, h, px }));
    let f = app.hw.display.as_ref().unwrap().format();
    crate::picture::render(f, &mut app.profiles[0]);
    app.wizard = None;
    match view {
        "hell" => app.slot = 12,
        "makro" => {
            let mut text = Step::new(StepKind::Text);
            text.text = "Hallo 😀".into();
            app.profiles[0].actions[0] = KeyAction { label: String::new(), mode: Mode::Macro, steps: vec![Step::new(StepKind::Keys), text, Step::new(StepKind::Delay)] };
        }
        "assistent" => {
            let mut w = Wizard::new(&app.hw, None, true);
            w.on_message(&json!({ "ev": "scan", "pins": ["GP2", "GP3", "GP10", "GP11"], "i2c": [], "builtin": null }));
            for t in 0..3 { for (i, (pin, v)) in [("GP10", 0), ("GP11", 0), ("GP10", 1), ("GP11", 1)].iter().enumerate() { w.on_message(&json!({ "ev": "pin", "pin": pin, "v": v, "t": t * 100 + i })); } }
            w.on_message(&json!({ "ev": "pin", "pin": "GP3", "v": 0, "t": 900 }));
            app.wizard = Some(w);
        }
        "dialog" => app.open_image(std::path::Path::new("C:\\gibt-es-nicht.jpg")),
        _ => {}
    }
}

struct Shots { app: App, folder: PathBuf, frame: usize }

pub fn run(options: eframe::NativeOptions, folder: PathBuf) -> eframe::Result {
    eframe::run_native("MacroPad", options, Box::new(|cc| Ok(Box::new(Shots { app: App::new(&cc.egui_ctx, folder.join("settings")), folder, frame: 0 }))))
}

impl eframe::App for Shots {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let Some(view) = VIEWS.get(self.frame / 12) else { self.app.dirty = false; ctx.send_viewport_cmd(ViewportCommand::Close); return };
        if self.frame % 12 == 0 { prepare(&mut self.app, &ctx, view); }
        self.app.draw(ui);
        if self.frame % 12 == 8 {
            let file = self.folder.join(format!("rust-{view}.png"));
            ctx.request_screenshot(move |img| {
                let px: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
                let _ = image::save_buffer(file, &px, img.resolution()[0] as u32, img.resolution()[1] as u32, image::ColorType::Rgb8);
            });
        }
        self.frame += 1;
        ctx.request_repaint();
    }
}
