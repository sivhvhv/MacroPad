//! Wizard: shows live which keys, encoders and displays are connected.
use crate::boards::SerialLink;
use crate::device::{int, items, strings, text};
use crate::model::*;
use crate::theme::*;
use eframe::egui::*;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Outcome { Apply(Hardware), Cancel }

pub struct Wizard {
    old: Hardware,
    displays: bool, // Arduino sketch: no display
    link: Option<Arc<SerialLink>>,
    scan: Option<Receiver<bool>>, // reports whether the board answered SCAN
    ping: Instant,
    guide: String,
    hint: String,
    classifier: PinClassifier,
    pins: Vec<String>,
    down: HashSet<String>, // pins that are currently pressed
    pub switch: usize,     // 0 = no fixed key
    types: Vec<DisplayInfo>,
    display: usize, // 0 = no display
}

impl Wizard {
    pub fn new(current: &Hardware, link: Option<Arc<SerialLink>>, displays: bool) -> Self {
        let mut types = DisplayInfo::presets();
        let mut display = 0;
        if let Some(d) = &current.display {
            let i = types.iter().position(|t| t.same_model(d)).unwrap_or_else(|| { types.push(d.clone()); types.len() - 1 });
            types[i] = d.clone();
            display = i + 1;
        }
        let mut classifier = PinClassifier::default();
        classifier.keys = current.keys.clone();
        classifier.encoders = current.encoders.clone();
        let scan = link.clone().map(|l| {
            let (tx, rx) = channel();
            // The I2C search on the board can take a few seconds.
            std::thread::spawn(move || { let _ = tx.send(l.ask("SCAN", "scan", 15000).is_some()); });
            rx
        });
        Wizard {
            old: current.clone(), displays, link, scan, ping: Instant::now(), guide: "Connecting…".into(),
            hint: "Displays with SCK/MOSI do not answer, so you select them here. OLEDs on the I2C bus and built-in displays are found automatically.".into(),
            classifier, pins: vec![], down: HashSet::new(), switch: (current.switch + 1).max(0) as usize, types, display,
        }
    }

    pub fn finish(self) { if let Some(l) = self.link { l.listen(None); let _ = l.send("END"); } }

    fn lost(&mut self) {
        self.scan = None;
        self.guide = "The connection to the board was lost. Click Cancel, plug the board in again and retry.".into();
    }

    pub fn on_message(&mut self, m: &Value) {
        match text(m, "ev", "").as_str() {
            "scan" => {
                self.pins = strings(m, "pins");
                self.guide = "Press every key once, one after another. Turn each encoder a few clicks to the right, then press it. Whatever you press lights up in the list.".into();
                self.found_displays(m);
            }
            "pin" => {
                let (pin, pressed) = (text(m, "pin", ""), int(m, "v", 1) == 0);
                self.classifier.add(&pin, pressed, int(m, "t", 0));
                if pressed { self.down.insert(pin); } else { self.down.remove(&pin); }
            }
            _ => {}
        }
    }

    fn found_displays(&mut self, m: &Value) {
        if let [w, h] = items(m, "builtin") {
            let mut d = DisplayInfo::builtin(w.as_u64().unwrap_or(1) as u32, h.as_u64().unwrap_or(1) as u32);
            d.flip = self.old.display.as_ref().is_some_and(|o| o.kind == "builtin" && o.flip);
            self.types.retain(|t| t.kind != "builtin");
            self.types.push(d);
            self.display = self.types.len();
            self.hint = "Built-in display found automatically.".into();
            return;
        }
        for bus in items(m, "i2c") {
            let Some(address) = items(bus, "addresses").iter().filter_map(Value::as_i64).find(|a| *a == 0x3C || *a == 0x3D) else { continue };
            for t in self.types.iter_mut().filter(|t| t.kind == "ssd1306") {
                t.address = address;
                for pin in ["sda", "scl"] { t.pins.insert(pin.into(), text(bus, pin, "")); }
            }
            if self.old.display.as_ref().is_none_or(|d| d.kind != "ssd1306") {
                self.display = self.types.iter().position(|t| t.kind == "ssd1306").map_or(0, |i| i + 1);
            }
            self.hint = format!("OLED found automatically (address 0x{address:02X}). Just check that the size is right.");
            return;
        }
    }

    pub fn build(&self) -> Hardware {
        let switch = if self.switch <= self.classifier.keys.len() { self.switch as i32 - 1 } else { -1 };
        let display = if self.displays && self.display > 0 { Some(self.types[self.display - 1].clone()) } else { None };
        Hardware { keys: self.classifier.keys.clone(), switch, encoders: self.classifier.encoders.clone(), display }
    }

    pub fn restart(&mut self) { self.classifier = PinClassifier::default(); }

    fn watch_link(&mut self, ctx: &Context) {
        let Some(link) = self.link.clone() else { return };
        ctx.request_repaint_after(Duration::from_millis(500));
        match self.scan.as_ref().map(|r| r.try_recv()) {
            Some(Ok(false) | Err(TryRecvError::Disconnected)) => { self.lost(); self.link = None; }
            Some(Ok(true)) => self.scan = None,
            _ if self.ping.elapsed() > Duration::from_secs(2) => {
                self.ping = Instant::now();
                if link.closed() || link.send("PING").is_err() { self.lost(); self.link = None; }
            }
            _ => {}
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: Palette) -> Option<Outcome> {
        self.watch_link(ui.ctx());
        let full = ui.max_rect();
        let hw = self.build();
        let problem = hw.problem();
        let mut outcome = None;

        let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - 68.0), full.max);
        ui.painter().rect_filled(bar, 0, p.panel);
        ui.painter().hline(bar.x_range(), bar.top(), Stroke::new(1.0, p.line));
        let mut b = ui.new_child(UiBuilder::new().id_salt("bar").max_rect(bar.shrink2(vec2(24.0, 12.0))).layout(Layout::right_to_left(Align::Center)));
        if b.add_enabled_ui(problem.is_none(), |ui| Pill::new("Apply").big().strong(true).show(ui, p)).inner.clicked() { outcome = Some(Outcome::Apply(hw)); }
        b.add_space(10.0);
        if Pill::new("Cancel").big().show(&mut b, p).clicked() || b.input(|i| i.key_pressed(Key::Escape)) { outcome = Some(Outcome::Cancel); }
        b.add_space(16.0);
        if let Some(t) = &problem { b.add(Label::new(RichText::new(t).color(p.warn)).wrap()); }

        let area = Rect::from_min_max(full.min + vec2(24.0, 18.0), pos2(full.right() - 24.0, bar.top() - 18.0));
        let half = ((area.width() - 28.0) / 2.0).min(560.0);
        let left = area.center().x - half - 14.0;
        for (id, x) in [("found", left), ("setup", left + half + 28.0)] {
            let rect = Rect::from_min_size(pos2(x, area.top()), vec2(half, area.height()));
            let mut c = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(Layout::top_down(Align::Min)));
            if id == "found" { self.found_ui(&mut c, p, half); } else {
                ScrollArea::vertical().auto_shrink([false, false]).show(&mut c, |ui| self.setup_ui(ui, p, half));
            }
        }
        outcome
    }

    fn found_ui(&mut self, ui: &mut Ui, p: Palette, width: f32) {
        title(ui, p, "Keys and encoders");
        ui.add_space(8.0);
        ui.label(&self.guide);
        ui.add_space(10.0);
        let card = Rect::from_min_size(ui.cursor().min, vec2(width, (ui.available_height() - 46.0).max(80.0)));
        ui.painter().rect(card, 24, p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
        ui.allocate_rect(card, Sense::hover());
        let mut c = ui.new_child(UiBuilder::new().id_salt("list").max_rect(card.shrink(12.0)).layout(Layout::top_down(Align::Min)));
        let mut forget = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(&mut c, |ui| {
            if self.classifier.keys.is_empty() && self.classifier.encoders.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| { ui.add_space(8.0); ui.label(RichText::new("Nothing detected yet.").color(p.muted)); });
            }
            for (i, pin) in self.classifier.keys.iter().enumerate() {
                if row(ui, p, &format!("Key {}", i + 1), &format!("Pin {pin}"), self.down.contains(pin), None) { forget = Some(pin.clone()); }
            }
            for (i, e) in self.classifier.encoders.iter_mut().enumerate() {
                let (lit, detail) = (self.down.contains(&e.a) || self.down.contains(&e.b), format!("Pins {} and {}", e.a, e.b));
                if row(ui, p, &format!("Encoder {}", i + 1), &detail, lit, Some(e)) { forget = Some(e.a.clone()); }
            }
        });
        if let Some(pin) = forget { self.classifier.forget(&pin); }
        ui.add_space(10.0);
        if Pill::new("Clear list and start over").width(width).show(ui, p).clicked() { self.restart(); }
    }

    fn setup_ui(&mut self, ui: &mut Ui, p: Palette, width: f32) {
        title(ui, p, "Switch profile with");
        ui.add_space(8.0);
        let mut names = vec!["No fixed key".to_string()];
        names.extend((1..=self.classifier.keys.len()).map(|i| format!("Key {i}")));
        // Remember the choice even if the key has not been detected yet.
        let now = if self.switch < names.len() { self.switch } else { 0 };
        if let Some(i) = dropdown(ui, p, "switch", &names, Some(now), width) { self.switch = i; }
        if !self.displays { return; }

        ui.add_space(22.0);
        title(ui, p, "Display");
        ui.add_space(8.0);
        let mut names = vec!["No display"];
        names.extend(self.types.iter().map(|t| t.name.as_str()));
        if let Some(i) = dropdown(ui, p, "display", &names, Some(self.display), width) { self.display = i; }
        ui.add_space(8.0);
        ui.label(RichText::new(&self.hint).small().color(p.muted));
        ui.add_space(4.0);
        if self.display == 0 { return; }
        let d = &mut self.types[self.display - 1];
        for pin in d.pin_names {
            let value = d.pins.get(*pin).cloned().unwrap_or_default();
            let mut options = vec!["–".to_string()];
            options.extend(self.pins.iter().cloned());
            if !value.is_empty() && !options.contains(&value) { options.push(value.clone()); }
            let now = options.iter().position(|o| *o == value).unwrap_or(0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(format!("{}{}", DisplayInfo::pin_label(pin), if DisplayInfo::optional(pin) { ", optional" } else { "" }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(i) = dropdown(ui, p, ("pin", *pin), &options, Some(now), 120.0) { d.pins.insert(pin.to_string(), if i == 0 { String::new() } else { options[i].clone() }); }
                });
            });
        }
    }
}

/// A detected key or encoder; true = remove.
fn row(ui: &mut Ui, p: Palette, title: &str, detail: &str, lit: bool, encoder: Option<&mut EncoderPins>) -> bool {
    let fill = if lit { p.selected } else { Color32::TRANSPARENT };
    Frame::new().fill(fill).corner_radius(18).inner_margin(Margin { left: 12, right: 6, top: 5, bottom: 5 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(150.0);
                ui.label(RichText::new(title).font(bold(14.0)));
                ui.label(RichText::new(detail).small().color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let gone = Pill::new("✕").width(36.0).show(ui, p).on_hover_text(format!("Remove {title}")).clicked();
                if let Some(e) = encoder {
                    ui.add_space(6.0);
                    if Pill::new("Swap direction").show(ui, p).clicked() { std::mem::swap(&mut e.a, &mut e.b); }
                }
                gone
            }).inner
        }).inner
    }).inner
}
