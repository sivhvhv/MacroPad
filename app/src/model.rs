//! Profile, Tastenaktionen und angeschlossene Hardware.
use crate::keys;
use crate::picture::{Format, Image};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StepKind { Keys, Text, Media, Delay }

impl StepKind {
    pub const ALL: [StepKind; 4] = [StepKind::Keys, StepKind::Text, StepKind::Media, StepKind::Delay];
    pub fn id(self) -> &'static str {
        match self { Self::Keys => "keys", Self::Text => "text", Self::Media => "media", Self::Delay => "delay" }
    }
    pub fn title(self) -> &'static str {
        match self { Self::Keys => "Taste", Self::Text => "Text", Self::Media => "Medientaste", Self::Delay => "Pause" }
    }
    pub fn parse(s: &str) -> Option<Self> { Self::ALL.into_iter().find(|k| k.id() == s) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    pub mods: u32, // Modifier-Bits wie im USB-HID-Report
    pub code: u32, // HID-Tastencode (Position, nicht Zeichen)
    pub text: String,
    pub media: u32,
    pub ms: u32,
}

impl Step {
    pub fn new(kind: StepKind) -> Self { Step { kind, mods: 0, code: 0, text: String::new(), media: 0xCD, ms: 200 } }
    pub fn is_empty(&self) -> bool {
        match self.kind {
            StepKind::Keys => self.mods == 0 && self.code == 0,
            StepKind::Text => self.text.is_empty(),
            _ => false,
        }
    }
    fn describe(&self) -> String {
        match self.kind {
            StepKind::Text if self.text.is_empty() => "Text".into(),
            StepKind::Text => format!("„{}“", self.text.replace('\r', "").replace('\n', " ")),
            StepKind::Media => keys::media_name(self.media),
            _ => keys::combo_name(self.mods, self.code),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode { Keys, Text, Media, Macro, Profile, None }

impl Mode {
    pub const ALL: [Mode; 6] = [Mode::Keys, Mode::Text, Mode::Media, Mode::Macro, Mode::Profile, Mode::None];
    pub fn id(self) -> &'static str {
        match self {
            Self::Keys => "keys", Self::Text => "text", Self::Media => "media",
            Self::Macro => "macro", Self::Profile => "profile", Self::None => "none",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Keys => "Taste oder Kombination", Self::Text => "Text tippen", Self::Media => "Medientaste",
            Self::Macro => "Makro aus mehreren Schritten", Self::Profile => "Profil wechseln", Self::None => "Nichts",
        }
    }
    pub fn parse(s: &str) -> Self { Self::ALL.into_iter().find(|m| m.id() == s).unwrap_or(Self::None) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyAction { pub label: String, pub mode: Mode, pub steps: Vec<Step> }

impl Default for KeyAction {
    fn default() -> Self { KeyAction { label: String::new(), mode: Mode::None, steps: vec![] } }
}

impl KeyAction {
    pub fn hold(code: u32) -> Self {
        KeyAction { mode: Mode::Keys, steps: vec![Step { code, ..Step::new(StepKind::Keys) }], ..Default::default() }
    }

    pub fn summary(&self) -> String {
        if !self.label.trim().is_empty() { return self.label.trim().into(); }
        match self.mode {
            Mode::Profile => "Profil wechseln".into(),
            Mode::None => "–".into(),
            _ if self.steps.is_empty() => "–".into(),
            Mode::Macro => format!("Makro ({})", self.steps.len()),
            _ => self.steps[0].describe(),
        }
    }

    /// Beim Wechsel zu "Makro" bleibt die bisherige Aktion als erster Schritt.
    pub fn set_mode(&mut self, mode: Mode) {
        let single = match mode { Mode::Keys => Some(StepKind::Keys), Mode::Text => Some(StepKind::Text), Mode::Media => Some(StepKind::Media), _ => None };
        if let Some(kind) = single {
            let keep = self.steps.iter().find(|s| s.kind == kind).cloned().unwrap_or_else(|| Step::new(kind));
            self.steps = vec![keep];
        } else if mode != Mode::Macro {
            self.steps.clear();
        }
        self.mode = mode;
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct Profile {
    pub id: u64, // bleibt beim Umbenennen und Verschieben gleich
    pub name: String,
    pub actions: Vec<KeyAction>,    // je Taste eine
    pub turns: Vec<KeyAction>,      // je Encoder links, rechts
    pub bmp: Option<Vec<u8>>,       // fertiges Bild für das Display
    pub source: Option<Arc<Image>>, // Vorlage für Zoom und Ausschnitt
    pub zoom: f64,
    pub offset: (f64, f64),
    pub revision: u64, // ändert sich mit dem Bild, für den Texturspeicher
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Profile { id: NEXT.fetch_add(1, Ordering::Relaxed), name: name.into(), actions: vec![], turns: vec![], bmp: None, source: None, zoom: 1.0, offset: (0.0, 0.0), revision: 0 }
    }

    pub fn set_bmp(&mut self, bmp: Option<Vec<u8>>) {
        self.bmp = bmp;
        self.revision = NEXT.fetch_add(1, Ordering::Relaxed);
    }

    /// Fehlende Aktionen ergänzen. Überzählige bleiben erhalten, falls die
    /// Hardware nur vorübergehend weniger Tasten hat.
    pub fn fit(&mut self, hw: &Hardware) {
        if self.actions.len() < hw.keys.len() { self.actions.resize_with(hw.keys.len(), Default::default); }
        if self.turns.len() < 2 * hw.encoders.len() { self.turns.resize_with(2 * hw.encoders.len(), Default::default); }
    }

    /// Alle Aktionen der vorhandenen Tasten und Encoder; vorher `fit` aufrufen.
    pub fn slots(&self, hw: &Hardware) -> impl Iterator<Item = &KeyAction> {
        self.actions.iter().take(hw.keys.len()).chain(self.turns.iter().take(2 * hw.encoders.len()))
    }

    pub fn slot_mut(&mut self, hw: &Hardware, i: usize) -> Option<&mut KeyAction> {
        if i < hw.keys.len() { self.actions.get_mut(i) } else if i < hw.slots() { self.turns.get_mut(i - hw.keys.len()) } else { None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EncoderPins { pub a: String, pub b: String }

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub name: String,
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub row_start: i64,
    pub col_start: i64,
    pub rotation: i64,
    pub address: i64,
    pub flip: bool,
    pub pin_names: &'static [&'static str], // benötigte Anschlüsse, z. B. "sck"
    pub pins: BTreeMap<String, String>,
}

impl DisplayInfo {
    fn make(name: &str, kind: &str, size: (u32, u32), start: (i64, i64), rotation: i64, pin_names: &'static [&'static str]) -> Self {
        DisplayInfo {
            name: name.into(), kind: kind.into(), width: size.0, height: size.1, row_start: start.0, col_start: start.1,
            rotation, address: 0x3C, flip: false, pin_names, pins: BTreeMap::new(),
        }
    }

    pub fn presets() -> Vec<Self> {
        const SPI: &[&str] = &["sck", "mosi", "cs", "dc", "rst", "bl"];
        const I2C: &[&str] = &["sda", "scl"];
        vec![
            Self::make("ST7789, 240×135 (1,14 Zoll)", "st7789", (240, 135), (40, 53), 270, SPI),
            Self::make("ST7789, 240×240 (1,3 / 1,54 Zoll)", "st7789", (240, 240), (80, 0), 180, SPI),
            Self::make("ST7789, 320×240 (2 Zoll)", "st7789", (320, 240), (0, 0), 270, SPI),
            Self::make("OLED SSD1306, 128×64", "ssd1306", (128, 64), (0, 0), 0, I2C),
            Self::make("OLED SSD1306, 128×32", "ssd1306", (128, 32), (0, 0), 0, I2C),
        ]
    }

    pub fn builtin(w: u32, h: u32) -> Self { Self::make(&format!("Eingebautes Display, {w}×{h}"), "builtin", (w, h), (0, 0), 0, &[]) }

    pub fn format(&self) -> Format { Format { w: self.width as usize, h: self.height as usize, mono: self.kind == "ssd1306" } }

    pub fn same_model(&self, o: &Self) -> bool { self.kind == o.kind && self.width == o.width && self.height == o.height }

    /// Anschlüsse, ohne die das Display trotzdem läuft.
    pub fn optional(pin: &str) -> bool { matches!(pin, "bl" | "rst" | "cs") }

    pub fn pin_label(pin: &str) -> String {
        match pin {
            "sck" => "SCK (auch SCL, CLK)".into(),
            "mosi" => "MOSI (auch SDA, DIN)".into(),
            "bl" => "BL (Beleuchtung)".into(),
            _ => pin.to_uppercase(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub keys: Vec<String>,
    pub switch: i32, // Taste, die in jedem Profil das Profil wechselt, oder -1
    pub encoders: Vec<EncoderPins>,
    pub display: Option<DisplayInfo>,
}

impl Default for Hardware {
    fn default() -> Self { Hardware { keys: vec![], switch: -1, encoders: vec![], display: None } }
}

impl Hardware {
    pub fn slots(&self) -> usize { self.keys.len() + 2 * self.encoders.len() }

    pub fn slot_title(&self, i: usize) -> String {
        if i < self.keys.len() { return format!("Taste {}", i + 1); }
        let turn = i - self.keys.len();
        format!("Encoder {} {}", turn / 2 + 1, if turn % 2 == 0 { "links" } else { "rechts" })
    }

    pub fn is_fixed(&self, i: usize) -> bool { i as i32 == self.switch }

    pub fn summary(&self) -> String {
        let display = self.display.as_ref().map_or("kein Display".into(), |d| format!("Display {}×{}", d.width, d.height));
        format!("{} {}, {} Encoder, {display}", self.keys.len(), if self.keys.len() == 1 { "Taste" } else { "Tasten" }, self.encoders.len())
    }

    /// Das ursprüngliche Pico-Pad: sechs Tasten und ein 240x135-Display.
    pub fn pico_pad() -> Self {
        let mut d = DisplayInfo::presets().remove(0);
        for (name, pin) in d.pin_names.iter().zip(["GP18", "GP19", "GP17", "GP16", "GP20", "GP21"]) { d.pins.insert(name.to_string(), pin.into()); }
        Hardware { keys: (2..8).map(|n| format!("GP{n}")).collect(), switch: 5, encoders: vec![], display: Some(d) }
    }

    /// Liefert eine verständliche Meldung oder None, wenn alles passt.
    pub fn problem(&self) -> Option<String> {
        let mut claims: Vec<(String, String)> = vec![];
        for (i, k) in self.keys.iter().enumerate() { claims.push((k.clone(), format!("Taste {}", i + 1))); }
        for (i, e) in self.encoders.iter().enumerate() {
            for p in [&e.a, &e.b] { claims.push((p.clone(), format!("Encoder {}", i + 1))); }
        }
        let mut missing = None;
        if let Some(d) = &self.display {
            for name in d.pin_names {
                match d.pins.get(*name).filter(|p| !p.is_empty()) {
                    Some(p) => claims.push((p.clone(), format!("Display {}", name.to_uppercase()))),
                    None if !DisplayInfo::optional(name) && missing.is_none() => missing = Some(format!("Beim Display fehlt der Pin {}.", DisplayInfo::pin_label(name))),
                    None => {}
                }
            }
        }
        let mut used: HashMap<&str, &str> = HashMap::new();
        for (pin, by) in &claims {
            if let Some(other) = used.insert(pin, by) { return Some(format!("Pin {pin} ist doppelt vergeben: {other} und {by}.")); }
        }
        missing
    }
}

/// Erkennt aus den Pin-Änderungen Tasten und Encoder:
/// Taste:   X an, X aus, ohne dass sich dazwischen ein anderer Pin ändert.
/// Encoder: A an, B an, A aus, B aus (überlappend), beim Rechtsdrehen A zuerst.
#[derive(Default)]
pub struct PinClassifier {
    last: Vec<(String, bool, i64)>,
    cycles: HashMap<(String, String), u32>,
    pub keys: Vec<String>,
    pub encoders: Vec<EncoderPins>,
}

impl PinClassifier {
    const MIN_PRESS_MS: i64 = 15;

    fn is_encoder(&self, pin: &str) -> bool { self.encoders.iter().any(|e| e.a == pin || e.b == pin) }

    pub fn add(&mut self, pin: &str, on: bool, time: i64) {
        self.last.push((pin.into(), on, time));
        if self.last.len() > 4 { self.last.remove(0); }
        let l = &self.last;
        let n = l.len();

        if n == 4 && l[0].1 && l[1].1 && !l[2].1 && !l[3].1 && l[0].0 == l[2].0 && l[1].0 == l[3].0 && l[0].0 != l[1].0 {
            let (a, b) = (l[0].0.clone(), l[1].0.clone());
            let count = self.cycles.entry((a.clone(), b.clone())).or_insert(0);
            *count += 1;
            // Zwei Umläufe, damit zwei kurz überlappende Tasten kein Encoder werden.
            if *count == 2 && !self.is_encoder(&a) && !self.is_encoder(&b) {
                self.keys.retain(|k| *k != a && *k != b);
                self.encoders.push(EncoderPins { a, b });
            }
            return;
        }

        if n >= 2 && !on && l[n - 2].1 && l[n - 2].0 == pin && time - l[n - 2].2 >= Self::MIN_PRESS_MS
            && (n < 3 || !l[n - 3].1 || l[n - 3].0 == pin)
            && !self.keys.iter().any(|k| k == pin) && !self.is_encoder(pin)
        {
            self.keys.push(pin.into());
        }
    }

    pub fn forget(&mut self, pin: &str) {
        self.keys.retain(|k| k != pin);
        self.encoders.retain(|e| e.a != pin && e.b != pin);
        self.cycles.retain(|(a, b), _| a != pin && b != pin);
        self.last.clear();
    }
}
