//! Operates the interface without a window: buttons are found by their
//! screen reader label and clicked like with a mouse.
use crate::app::{load_dark, App};
use crate::boards::{self, Board, Kind};
use crate::model::*;
use crate::tests::{example, photo, Folder};
use crate::wizard::Wizard;
use eframe::egui::*;
use serde_json::json;
use std::time::{Duration, Instant};

struct Stage { ctx: Context, app: App, folder: Folder, time: f64, labels: Vec<(String, Rect)> }

impl Stage {
    fn new(name: &str) -> Self {
        let folder = Folder::board(name);
        std::fs::create_dir_all(folder.0.join("settings")).unwrap();
        std::fs::write(folder.0.join("settings/settings.json"), r#"{"dark":true}"#).unwrap();
        let ctx = Context::default();
        ctx.enable_accesskit();
        let app = App::new(&ctx, folder.0.join("settings"));
        let mut s = Stage { ctx, app, folder, time: 0.0, labels: vec![] };
        s.frames(3);
        s
    }

    /// Connect with an example as the CIRCUITPY drive.
    fn connected(name: &str, config: &str) -> Self {
        let mut s = Self::new(name);
        std::fs::copy(example(config), s.folder.0.join("config.json")).unwrap();
        s.app.connect(Board {
            kind: Kind::Circuit, key: "test".into(), title: "Test".into(), root: s.folder.0.clone(), port: String::new(), uid: String::new(), hint: "", needs_dtr: false,
        });
        s.frames(3);
        s
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1204.0, 801.0))), time: Some(self.time), focused: true, events, ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| { self.app.receive(); self.app.draw(ui) });
        out.textures_delta.clear(); // nothing is drawn here
        if let Some(u) = out.platform_output.accesskit_update {
            self.labels = u.nodes.iter().filter_map(|(_, n)| {
                let b = n.bounds()?;
                Some((n.label().or(n.value())?.to_string(), Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))))
            }).collect();
        }
    }
    fn frames(&mut self, n: usize) { for _ in 0..n { self.frame(vec![]); } }

    fn find(&self, label: &str) -> Option<Rect> { self.labels.iter().find(|l| l.0.starts_with(label)).map(|l| l.1) }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        if from != to { for k in 1..=4 { self.frame(vec![Event::PointerMoved(from + (to - from) * k as f32 / 4.0)]); } }
        self.frame(vec![button(to, false)]);
        self.frames(2);
    }

    fn click(&mut self, label: &str) {
        let r = self.find(label).unwrap_or_else(|| panic!("“{label}” is missing. Found: {:?}", self.labels.iter().map(|l| &l.0).collect::<Vec<_>>()));
        self.drag(r.center(), r.center());
    }

    fn profile(&self) -> &Profile { &self.app.profiles[self.app.current] }
}

#[test]
fn zoom_slider_and_moving_the_image() {
    let mut s = Stage::connected("zoom", "raspberry-pi-pico");
    s.app.profiles[0].source = Some(photo());
    s.click("Fill");
    let before = s.profile().bmp.clone();
    assert_eq!(s.profile().zoom, 1.0);
    let r = s.ctx.read_response(Id::unique("zoom")).unwrap().rect;
    s.drag(r.center() - vec2(80.0, 0.0), r.center());
    assert!((s.profile().zoom - 2.6).abs() < 0.4, "Zoom {}", s.profile().zoom);
    assert!(s.profile().bmp != before && s.app.dirty);
    let screen = s.ctx.read_response(Id::unique("preview")).unwrap().rect;
    s.drag(screen.center(), screen.center() + vec2(30.0, 0.0));
    assert!(s.profile().offset.0 > 5.0, "moved: {:?}", s.profile().offset);
    s.click("Fill");
    assert_eq!((s.profile().zoom, s.profile().offset, &s.profile().bmp), (1.0, (0.0, 0.0), &before));
    s.click("Remove");
    assert!(s.profile().bmp.is_none());
}

#[test]
fn assigns_a_key_and_saves() {
    let mut s = Stage::connected("assign", "raspberry-pi-pico");
    assert!(s.app.ready() && !s.app.dirty);
    s.click("Key 2:");
    assert_eq!(s.app.slot, 1);
    let mods = |s: &Stage| s.profile().actions[1].steps[0].mods;
    let before = mods(&s);
    s.click("Shift");
    assert_eq!(mods(&s), before ^ crate::keys::SHIFT);
    s.click("Key 6:");
    assert_eq!(s.app.slot, 1, "the fixed profile key cannot be edited");
    let count = s.app.profiles.len();
    s.click("New");
    assert_eq!((s.app.profiles.len(), s.app.current), (count + 1, count));
    s.click("Delete");
    assert!(s.find("Cancel").is_some(), "asks before deleting");
    s.click("Cancel");
    assert_eq!(s.app.profiles.len(), count + 1);

    s.click("Save");
    let start = Instant::now();
    while s.app.busy && start.elapsed() < Duration::from_secs(15) { std::thread::sleep(Duration::from_millis(20)); s.frame(vec![]); }
    assert_eq!(s.app.note.as_deref(), Some("Saved. The board is restarting."));
    assert!(!s.app.dirty);
    let (saved, hw, _) = crate::device::load(&s.folder.0).unwrap();
    assert_eq!((saved.len(), &hw), (count + 1, &s.app.hw));
    assert_eq!(saved[0].actions[1].steps[0].mods, before ^ crate::keys::SHIFT);
}

#[test]
fn dark_mode_is_remembered() {
    let mut s = Stage::new("dark");
    let settings = s.folder.0.join("settings");
    assert!(s.app.dark);
    s.click("Dark Mode");
    assert!(!s.app.dark && !load_dark(&settings));
    s.click("Dark Mode");
    assert!(s.app.dark && load_dark(&settings));
}

#[test]
fn autostart_switch_is_shown() {
    let s = Stage::new("autostart");
    assert!(s.find("Autostart").is_some());
}

#[test]
fn wizard_applies_hardware() {
    let mut s = Stage::connected("wizard", "esp32-s3");
    assert_eq!((s.app.hw.keys.len(), s.app.hw.encoders.len()), (9, 2));
    assert!(s.find("Encoder 2 right:").is_some());
    let mut w = Wizard::new(&s.app.hw, None, true);
    w.on_message(&json!({ "ev": "scan", "pins": ["IO1", "IO2", "IO8", "IO9"], "i2c": [{ "sda": "IO8", "scl": "IO9", "addresses": [60] }], "builtin": null }));
    s.app.wizard = Some(w);
    s.frames(3);
    s.click("Clear list");
    let w = s.app.wizard.as_mut().unwrap();
    for (pin, v, t) in [("IO1", 0, 100), ("IO1", 1, 200), ("IO2", 0, 300), ("IO2", 1, 400)] { w.on_message(&json!({ "ev": "pin", "pin": pin, "v": v, "t": t })); }
    w.switch = 2;
    s.frames(2);
    s.click("Apply");
    let hw = &s.app.hw;
    assert!(s.app.wizard.is_none() && hw.keys == ["IO1", "IO2"] && hw.switch == 1 && hw.encoders.is_empty());
    assert_eq!(hw.display.as_ref().unwrap().pins["sda"], "IO8");
    assert!(s.find("Key 2:").is_some() && s.find("Key 3:").is_none() && s.find("Encoder 1").is_none());
}

#[test]
fn arduino_without_display() {
    let mut s = Stage::new("arduino");
    s.app.board = boards::identify("2341:0043", "COM9", "test");
    s.app.attach_arduino(&json!({ "ev": "id", "board": "Arduino Uno", "hid": 0, "space": 984, "switch": -1, "keys": [2, 3, 4, 5], "encoders": [8, 9] }));
    s.frames(3);
    assert!(s.find("Choose image").is_none() && s.find("Key 4:").is_some() && s.find("Encoder 1 left:").is_some());
    assert!(s.app.status().contains("Keep the app open") && !s.app.dirty);
}

#[test]
fn undo_and_reset() {
    let mut s = Stage::connected("undo", "raspberry-pi-pico");
    let original = s.profile().actions.clone();
    let code = |s: &Stage, i: usize| s.profile().actions[i].steps[0].mods;
    s.click("Undo");
    assert_eq!(s.profile().actions, original, "nothing to undo at the start");

    // Every click is one step, and undo jumps to the changed key.
    s.click("Key 2:");
    s.click("Shift");
    s.click("Ctrl");
    s.click("Key 3:");
    s.click("Alt");
    s.click("Undo");
    assert_eq!((s.app.slot, code(&s, 2)), (2, original[2].steps[0].mods));
    s.click("Undo");
    assert_eq!((s.app.slot, code(&s, 1)), (1, original[1].steps[0].mods ^ crate::keys::SHIFT));
    assert!(s.app.dirty);
    s.click("Undo");
    assert!(s.profile().actions == original && !s.app.dirty);

    // Reset only affects the selected key and can be undone too.
    s.click("Key 1:");
    s.click("Alt");
    s.click("Key 2:");
    s.click("Shift");
    s.click("Ctrl");
    let changed = s.profile().actions.clone();
    s.click("Reset");
    assert!(s.profile().actions[1] == original[1] && s.profile().actions[0] == changed[0] && s.app.dirty);
    s.click("Undo");
    assert_eq!(s.profile().actions, changed);

    // A deleted profile comes back.
    let (count, name) = (s.app.profiles.len(), s.profile().name.clone());
    s.click("Delete");
    let r = s.labels.iter().rfind(|l| l.0 == "Delete").unwrap().1;
    s.drag(r.center(), r.center());
    assert_eq!(s.app.profiles.len(), count - 1);
    s.click("Undo");
    assert_eq!((s.app.profiles.len(), &s.profile().name), (count, &name));
}

#[test]
fn dragging_zoom_is_one_step() {
    let mut s = Stage::connected("undo-zoom", "raspberry-pi-pico");
    s.app.profiles[0].source = Some(photo());
    s.click("Fill");
    let before = s.profile().bmp.clone();
    let r = s.ctx.read_response(Id::unique("zoom")).unwrap().rect;
    s.drag(r.center() - vec2(80.0, 0.0), r.center());
    assert!(s.profile().zoom > 2.0);
    s.click("Undo");
    assert_eq!((s.profile().zoom, &s.profile().bmp), (1.0, &before));
    // Ctrl+Z does the same.
    s.drag(r.center() - vec2(80.0, 0.0), r.center());
    s.frame(vec![Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL | Modifiers::COMMAND }]);
    s.frames(2);
    assert_eq!(s.profile().zoom, 1.0);
}

#[test]
fn icons_explain_themselves() {
    let mut s = Stage::connected("icons", "raspberry-pi-pico");
    for name in ["Detect hardware", "Rotate image", "Move up"] {
        let at = s.find(name).unwrap().center();
        let count = |s: &Stage| s.labels.iter().filter(|l| l.0 == name).count();
        let before = count(&s);
        s.frame(vec![Event::PointerMoved(at)]);
        s.frames(30);
        assert!(count(&s) > before, "no hover text for {name}");
        s.frame(vec![Event::PointerMoved(pos2(5.0, 5.0))]);
        s.frames(5);
    }
}

#[test]
fn background_ignores_black_bars() {
    // Red picture with black bars at the top and bottom.
    let px = (0..100 * 80).flat_map(|i| if (20..60).contains(&(i / 100)) { [200u8, 0, 0, 255] } else { [0, 0, 0, 255] }).collect();
    let b = crate::picture::backdrop(&crate::picture::Image { w: 100, h: 80, px }, 108, 58);
    assert_eq!(b.px.len(), 108 * 58 * 4);
    assert!(b.px.chunks(4).all(|c| c[0] > 150 && c[1] == 0 && c[3] == 255));
}
