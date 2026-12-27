//! Hauptfenster: Zustand der App und Oberfläche.
use crate::arduino::{self, HostPlayer};
use crate::boards::{self, Board, Kind, SerialLink};
use crate::device::{self, int, text};
use crate::model::*;
use crate::picture::{self, Format};
use crate::theme::{self, *};
use crate::wizard::{Outcome, Wizard};
use crate::{edit, keys};
use eframe::egui::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Ergebnisse aus Hintergrund-Threads.
pub enum Msg {
    Found(Vec<Board>),
    Opened { key: String, result: Result<(SerialLink, Option<Value>), String> },
    Serial { link: u64, msg: Value },
    Saved { key: String, result: Result<(), String> },
    Console { installed: bool, result: Result<Option<SerialLink>, String> },
}

#[derive(Clone)]
pub struct Mail { tx: Sender<Msg>, ctx: Context }
impl Mail {
    pub fn send(&self, m: Msg) { let _ = self.tx.send(m); self.ctx.request_repaint(); }
}

pub enum Ask { DeleteProfile, SwitchBoard(Board), InstallFirmware, SaveAnyway, Quit }
struct Dialog { title: String, text: String, yes: &'static str, ask: Option<Ask> }

/// Ein Stand der Bearbeitung, für „Rückgängig“ und „Zurücksetzen“.
#[derive(Clone)]
struct Snapshot { profiles: Vec<Profile>, hw: Hardware, format: Format, current: usize, slot: usize, dirty: bool }

impl Snapshot {
    /// Gleicher Inhalt; welche Taste gerade ausgewählt ist, zählt nicht.
    fn same(&self, o: &Self) -> bool {
        self.hw == o.hw && self.profiles.len() == o.profiles.len() && self.profiles.iter().zip(&o.profiles).all(|(a, b)| {
            a.id == b.id && a.name == b.name && a.actions == b.actions && a.turns == b.turns && a.zoom == b.zoom && a.offset == b.offset && a.bmp == b.bmp
                && a.source.as_ref().map(Arc::as_ptr) == b.source.as_ref().map(Arc::as_ptr)
        })
    }
}

const UNDO_STEPS: usize = 50;

#[derive(Clone, Copy, PartialEq)]
enum Pick { Image, Sketch }

pub struct App {
    settings: PathBuf,
    mail: Mail,
    rx: Receiver<Msg>,
    pub dark: bool,
    gradients: Gradients,
    pictures: HashMap<u64, (TextureHandle, TextureHandle)>, // Vorschau, kleines Bild
    key_names: Vec<(u32, String)>,

    boards: Vec<Board>,
    pub board: Option<Board>,
    last_key: Option<String>, // zu welchem Board die gezeigten Profile gehören
    pub hw: Hardware,
    format: Format,
    link: Option<Arc<SerialLink>>, // nur bei Arduino/ESP32 dauerhaft offen
    link_no: u64,
    native_hid: bool, // Board ist selbst eine USB-Tastatur
    space: usize,     // Platz für Makros auf dem Arduino
    player: Option<HostPlayer>,
    host_profile: usize, // aktives Profil, wenn der PC die Makros ausführt

    pub profiles: Vec<Profile>,
    pub current: usize,
    pub slot: usize,
    undo: Vec<Snapshot>,
    base: Snapshot,          // Stand vor der laufenden Änderung
    saved: Option<Snapshot>, // Stand auf dem Board
    changed: Option<f64>,    // Zeitpunkt der letzten Änderung, die noch kein eigener Schritt ist
    scrolled: bool,          // Änderung kam vom Mausrad
    pub note: Option<String>, // letzte Meldung in der Statuszeile
    pub dirty: bool,
    pub busy: bool,
    connecting: bool,
    edit: edit::State,
    dialog: Option<Dialog>,
    pub wizard: Option<Wizard>,
    pick: Option<Pick>,
    quit: bool,
}

impl App {
    pub fn new(ctx: &Context, settings: PathBuf) -> Self {
        let (tx, rx) = channel();
        theme::load_fonts(ctx);
        let dark = load_dark(&settings);
        theme::apply(ctx, if dark { DARK } else { LIGHT });
        let mut app = App {
            settings, mail: Mail { tx, ctx: ctx.clone() }, rx, dark, gradients: Gradients::new(ctx), pictures: HashMap::new(), key_names: keys::all(),
            boards: vec![], board: None, last_key: None, hw: Hardware::pico_pad(), format: Format::default(),
            link: None, link_no: 0, native_hid: false, space: 0, player: None, host_profile: 0,
            profiles: vec![], current: 0, slot: 0, undo: vec![],
            base: Snapshot { profiles: vec![], hw: Hardware::default(), format: Format::default(), current: 0, slot: 0, dirty: false },
            saved: None, changed: None, scrolled: false, note: None, dirty: false, busy: false, connecting: false,
            edit: Default::default(), dialog: None, wizard: None, pick: None, quit: false,
        };
        app.show(vec![Profile::new("Profil 1")], Hardware::pico_pad());
        app
    }

    /// Regelmäßig nach Boards suchen.
    pub fn start_search(&self) {
        let mail = self.mail.clone();
        std::thread::spawn(move || loop {
            mail.send(Msg::Found(boards::find()));
            std::thread::sleep(Duration::from_millis(1500));
        });
    }

    pub fn palette(&self) -> Palette { if self.dark { DARK } else { LIGHT } }
    fn board_file(&self, key: &str) -> PathBuf { self.settings.join("boards").join(format!("{key}.json")) }
    fn info(&mut self, title: &str, text: impl Into<String>) { self.dialog = Some(Dialog { title: title.into(), text: text.into(), yes: "OK", ask: None }); }
    fn confirm(&mut self, title: &str, text: impl Into<String>, yes: &'static str, ask: Ask) {
        self.dialog = Some(Dialog { title: title.into(), text: text.into(), yes, ask: Some(ask) });
    }

    // -------------------------------------------------------------- Board

    fn receive(&mut self) { while let Ok(m) = self.rx.try_recv() { self.handle(m); } }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Found(found) => self.found(found),
            Msg::Opened { key, result } => {
                self.connecting = false;
                if self.board.as_ref().map(|b| &b.key) != Some(&key) { return; }
                self.note = match result {
                    Err(_) => Some("Verbindung nicht möglich. Benutzt ein anderes Programm (z. B. die Arduino IDE) den Port?".into()),
                    Ok((_, None)) => Some("Der MacroPad-Sketch fehlt. „Sketch speichern…“ legt ihn für die Arduino IDE ab.".into()),
                    Ok((link, Some(id))) => {
                        let link = Arc::new(link);
                        self.listen(&link);
                        self.link = Some(link);
                        self.note = None;
                        self.attach_arduino(&id);
                        return;
                    }
                };
            }
            Msg::Serial { link, msg } if link == self.link_no => match &mut self.wizard {
                Some(w) => w.on_message(&msg),
                None => self.on_board_message(&msg),
            },
            Msg::Serial { .. } => {}
            Msg::Saved { key, result } => {
                self.busy = false;
                match result {
                    Ok(()) => {
                        self.dirty = false;
                        self.saved = Some(self.snapshot());
                        self.last_key = Some(key);
                        let circuit = self.board.as_ref().is_some_and(|b| b.kind == Kind::Circuit);
                        self.note = Some(if circuit { "Gespeichert. Das Board startet neu." } else { "Gespeichert." }.into());
                    }
                    Err(e) => { self.note = Some("Nicht gespeichert.".into()); self.info("Speichern hat nicht geklappt", e); }
                }
            }
            Msg::Console { installed, result } => {
                self.busy = false;
                self.note = None;
                match result {
                    Err(e) => self.info("Die Erkennung hat nicht geklappt", e),
                    Ok(Some(link)) => self.open_wizard(Arc::new(link), true),
                    Ok(None) if installed => self.info("Keine Antwort", "Das Board antwortet nicht. Stecke es kurz ab und wieder an. Schließe auch andere Programme, die den Port benutzen (Mu, Thonny, Arduino IDE)."),
                    Ok(None) => self.confirm("Firmware installieren?", "Für die Erkennung muss die aktuelle MacroPad-Firmware auf das Board. Eine fremde code.py wird vorher als code_alt.py gesichert.", "Installieren", Ask::InstallFirmware),
                }
            }
        }
    }

    fn found(&mut self, found: Vec<Board>) {
        if self.busy || self.connecting || self.wizard.is_some() || self.dialog.is_some() { return; }
        self.boards = found;
        let gone = self.board.as_ref().is_some_and(|b| self.boards.iter().all(|f| f.key != b.key)) || self.link.as_ref().is_some_and(|l| l.closed());
        if gone { self.board = None; self.note = None; self.close_link(); }
        if self.board.is_none() {
            // Fertige Boards zuerst; ungespeicherte Arbeit nie automatisch ersetzen.
            let next = self.boards.iter().filter(|b| !self.dirty || self.last_key.is_none() || self.last_key.as_ref() == Some(&b.key))
                .min_by_key(|b| match b.kind { Kind::Circuit => 0, Kind::Arduino => 1, Kind::Setup => 2 }).cloned();
            if let Some(b) = next { self.connect(b); }
        }
    }

    fn close_link(&mut self) {
        if let Some(p) = &self.player { p.release_all(); }
        self.link_no += 1; // spätere Nachrichten der alten Verbindung ignorieren
        self.link = None;
    }

    fn listen(&mut self, link: &SerialLink) {
        self.link_no += 1;
        let (no, mail) = (self.link_no, self.mail.clone());
        link.listen(Some(Box::new(move |msg| mail.send(Msg::Serial { link: no, msg }))));
    }

    pub fn connect(&mut self, b: Board) {
        self.close_link();
        self.note = None;
        self.board = Some(b.clone());
        match b.kind {
            // Gerade abgesteckt: Beim nächsten Suchlauf wird neu verbunden.
            Kind::Circuit => if self.open_drive(&b).is_err() { self.board = None; },
            Kind::Arduino => {
                self.connecting = true;
                self.note = Some("Verbindung wird aufgebaut…".into());
                let mail = self.mail.clone();
                std::thread::spawn(move || {
                    let result = SerialLink::open(&b.port, b.needs_dtr).map_err(|e| e.to_string()).map(|l| {
                        // Falls das Board beim Verbinden neu startet, mehrmals fragen.
                        let id = (0..4).find_map(|_| l.ask("MP?", "id", 1000));
                        (l, id)
                    });
                    mail.send(Msg::Opened { key: b.key, result });
                });
            }
            Kind::Setup => {}
        }
    }

    fn open_drive(&mut self, b: &Board) -> std::io::Result<()> {
        if self.dirty && self.last_key.as_ref() == Some(&b.key) { return Ok(()); } // kurz abgesteckt: eigene Änderungen behalten
        let (loaded, h, ready) = device::load(&b.root)?;
        self.last_key = Some(b.key.clone());
        if self.dirty {
            // Ohne Board bearbeitet: Profile behalten, Hardware vom Board nehmen.
            self.apply_hardware(h);
            self.restart_history();
            self.saved = None;
            self.note = Some("Deine Änderungen sind noch nicht gespeichert und würden die Profile auf dem Board ersetzen.".into());
            return Ok(());
        }
        self.dirty = !ready && h.slots() > 0;
        if !ready {
            self.note = Some(if h.slots() > 0 { "Noch nicht eingerichtet. Mit „Speichern“ werden Firmware, Bilder und Tasten übertragen." } else { "Noch nicht eingerichtet. Klicke auf „Hardware erkennen…“." }.into());
        }
        self.show(loaded, h);
        if !ready { self.saved = None; }
        Ok(())
    }

    pub fn attach_arduino(&mut self, id: &Value) {
        let Some(b) = &mut self.board else { return };
        self.native_hid = int(id, "hid", 0) == 1;
        self.space = int(id, "space", 0).max(0) as usize;
        let name = text(id, "board", "");
        if !name.is_empty() { b.title = format!("{name} ({})", b.port); }
        let key = b.key.clone();
        if !self.native_hid && self.player.is_none() { self.player = Some(HostPlayer::new()); }
        self.host_profile = 0;
        if self.dirty && self.last_key.as_ref() == Some(&key) { return; }
        let h = arduino::read_hardware(id);
        match device::load_local(&self.board_file(&key)) {
            Ok(list) => {
                self.last_key = Some(key);
                if h.slots() == 0 { self.note = Some("Noch nicht eingerichtet. Klicke auf „Hardware erkennen…“.".into()); }
                self.show(list, h);
                self.dirty = false;
            }
            Err(e) => { self.close_link(); self.note = Some(format!("Gespeicherte Profile nicht lesbar: {e}")); }
        }
    }

    /// Tasten von Boards, die keine USB-Tastatur sein können.
    fn on_board_message(&mut self, m: &Value) {
        let Some(player) = &self.player else { return };
        let ev = text(m, "ev", "");
        if self.native_hid || (ev != "key" && ev != "turn") || self.profiles.is_empty() { return; }
        let (n, v) = (int(m, "n", -1), int(m, "v", 0));
        let Ok(n) = usize::try_from(n) else { return };
        if self.host_profile >= self.profiles.len() { self.host_profile = 0; }
        let p = &mut self.profiles[self.host_profile];
        p.fit(&self.hw);
        let mut change = 0;
        if ev == "turn" {
            if n >= self.hw.encoders.len() { return; }
            let a = &p.turns[n * 2 + (v > 0) as usize];
            if a.mode == Mode::Profile { change = v.signum(); } else { player.tap(a); }
        } else if v == 0 { player.up(n); }
        else if self.hw.is_fixed(n) { change = 1; }
        else if n < self.hw.keys.len() {
            if p.actions[n].mode == Mode::Profile { change = 1; } else { player.down(n, &p.actions[n]); }
        }
        if change != 0 {
            self.host_profile = (self.host_profile as i64 + change).rem_euclid(self.profiles.len() as i64) as usize;
            self.note = Some(format!("Aktives Profil: {}", self.profiles[self.host_profile].name));
        }
    }

    fn detect_hardware(&mut self) {
        let Some(b) = self.board.clone() else { return };
        match (b.kind, self.link.clone()) {
            (Kind::Setup, _) => self.info(&b.title, b.hint),
            (Kind::Arduino, None) => self.pick = Some(Pick::Sketch),
            (Kind::Arduino, Some(l)) => self.open_wizard(l, false),
            (Kind::Circuit, _) => {
                self.busy = true;
                self.note = Some("Verbindung zum Board wird aufgebaut…".into());
                let mail = self.mail.clone();
                std::thread::spawn(move || mail.send(Msg::Console { installed: false, result: Ok(boards::open_console(&b.uid)) }));
            }
        }
    }

    fn install_firmware(&mut self) {
        let Some(b) = self.board.clone() else { return };
        self.busy = true;
        self.note = Some("Firmware wird installiert. Board nicht abstecken…".into());
        let mail = self.mail.clone();
        std::thread::spawn(move || {
            let result = device::install_firmware(&b.root).map(|_| {
                std::thread::sleep(Duration::from_secs(3)); // Neustart des Boards
                boards::open_console(&b.uid).or_else(|| boards::open_console(&b.uid))
            });
            mail.send(Msg::Console { installed: true, result });
        });
    }

    fn open_wizard(&mut self, link: Arc<SerialLink>, displays: bool) {
        self.listen(&link);
        self.edit = Default::default();
        self.wizard = Some(Wizard::new(&self.hw, Some(link), displays));
    }

    fn close_wizard(&mut self, result: Option<Hardware>) {
        let Some(w) = self.wizard.take() else { return };
        w.finish();
        // Die Konsole des CIRCUITPY-Boards wird nur für den Assistenten geöffnet.
        if self.link.is_none() { self.link_no += 1; }
        if let Some(h) = result { self.apply_hardware(h); }
    }

    pub fn apply_hardware(&mut self, h: Hardware) {
        if let Some(d) = &h.display {
            let f = d.format();
            if f != self.format {
                for p in &mut self.profiles {
                    if let Some(src) = &p.source { p.zoom = p.zoom.max(picture::fit_zoom(f, src)); picture::render(f, p); }
                }
            }
            self.format = f;
        }
        self.hw = h;
        self.slot = 0;
        self.fit();
        self.touch();
    }

    fn check_save(&mut self) {
        let native = self.board.as_ref().is_some_and(|b| b.kind == Kind::Circuit) || self.native_hid;
        let mut bad: Vec<String> = vec![];
        if native {
            for s in self.profiles.iter().flat_map(|p| p.slots(&self.hw)).flat_map(|a| &a.steps).filter(|s| s.kind == StepKind::Text) {
                for c in keys::compile(&s.text).1 { if !bad.contains(&c) { bad.push(c); } }
            }
        }
        if bad.is_empty() { self.save(); return; }
        self.confirm("Trotzdem speichern?", format!("Diese Zeichen gibt es auf deinem Tastaturlayout nicht, sie werden beim Tippen ausgelassen:\n\n{}", bad.join(" ")), "Speichern", Ask::SaveAnyway);
    }

    pub fn save(&mut self) {
        let Some(b) = self.board.clone().filter(|_| self.ready() && !self.busy) else { return };
        self.commit();
        let (hw, mail, link, space, file) = (self.hw.clone(), self.mail.clone(), self.link.clone(), self.space, self.board_file(&b.key));
        let files = device::build(&mut self.profiles, &hw);
        let macros = if self.native_hid { arduino::blob(&self.profiles, &hw) } else { vec![] };
        self.busy = true;
        self.note = Some("Wird gespeichert. Board nicht abstecken…".into());
        std::thread::spawn(move || {
            let result = match link {
                _ if b.kind == Kind::Circuit => device::save(&b.root, &files, &hw),
                Some(l) => arduino::save(&l, &macros, space, &hw).and_then(|_| {
                    let config = files.iter().find(|f| f.path == "config.json").map_or(&[][..], |f| &f.data);
                    device::save_local(&file, config).map_err(|e| e.to_string())
                }),
                None => Err("Keine Verbindung zum Board.".into()),
            };
            mail.send(Msg::Saved { key: b.key, result });
        });
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.changed = Some(self.mail.ctx.input(|i| i.time));
        if !self.busy { self.note = None; }
    }

    // ------------------------------------------- Rückgängig, Zurücksetzen

    fn snapshot(&self) -> Snapshot {
        Snapshot { profiles: self.profiles.clone(), hw: self.hw.clone(), format: self.format, current: self.current, slot: self.slot, dirty: self.dirty }
    }

    fn restart_history(&mut self) {
        self.undo.clear();
        self.changed = None;
        self.base = self.snapshot();
    }

    /// Die laufende Änderung wird ein eigener Schritt für „Rückgängig“.
    fn commit(&mut self) {
        if self.changed.take().is_none() { return; }
        self.scrolled = false;
        let now = self.snapshot();
        if let Some(s) = &self.saved { self.dirty = !s.same(&now); }
        let same = self.base.same(&now);
        let old = std::mem::replace(&mut self.base, now);
        if same { return; }
        if self.undo.len() == UNDO_STEPS { self.undo.remove(0); }
        self.undo.push(old);
    }

    /// Ziehen, Tippen und Mausrad sollen je ein Schritt sein, nicht Dutzende.
    fn settle(&mut self, ctx: &Context) {
        let Some(last) = self.changed else {
            // „Rückgängig“ springt dorthin, wo die Änderung passiert ist.
            (self.base.current, self.base.slot) = (self.current, self.slot);
            return;
        };
        let (down, now) = ctx.input(|i| (i.pointer.any_down(), i.time));
        let soft = self.scrolled || ctx.egui_wants_keyboard_input();
        if down { return; }
        if soft && now - last < 0.7 { ctx.request_repaint_after(Duration::from_millis(720)); } else { self.commit(); }
    }

    fn undo(&mut self) {
        self.commit();
        let Some(s) = self.undo.pop() else { return };
        self.dirty = self.saved.as_ref().map_or(s.dirty, |saved| !saved.same(&s));
        (self.profiles, self.hw, self.format, self.current, self.slot) = (s.profiles, s.hw, s.format, s.current, s.slot);
        self.base = self.snapshot();
        self.edit = Default::default();
        self.note = None;
    }

    /// Die ausgewählte Taste, wie sie zuletzt gespeichert wurde.
    fn saved_action(&self) -> KeyAction {
        let id = self.profiles[self.current].id;
        let find = |s: &Snapshot| {
            let p = s.profiles.iter().find(|p| p.id == id)?;
            if self.slot < self.hw.keys.len() { p.actions.get(self.slot).cloned() } else { p.turns.get(self.slot - self.hw.keys.len()).cloned() }
        };
        self.saved.as_ref().and_then(find).unwrap_or_default()
    }

    pub fn ready(&self) -> bool { self.board.as_ref().is_some_and(|b| b.kind == Kind::Circuit || b.kind == Kind::Arduino && self.link.is_some()) }

    pub fn status(&self) -> String {
        let Some(b) = &self.board else { return "Kein Board gefunden. Schließe dein MacroPad per USB an.".into() };
        let mut parts = vec![b.title.clone()];
        if let Some(n) = &self.note { parts.push(n.clone()); }
        else if b.kind == Kind::Setup { parts.push("Board erkannt, aber noch nicht bereit".into()); }
        else {
            parts.push(self.hw.summary());
            if self.dirty { parts.push("nicht gespeichert".into()); }
            else if b.kind == Kind::Arduino && !self.native_hid { parts.push("App offen lassen, sie führt die Makros aus".into()); }
        }
        parts.join("  ·  ")
    }

    // ------------------------------------------------------------ Profile

    fn show(&mut self, list: Vec<Profile>, h: Hardware) {
        if let Some(d) = &h.display { self.format = d.format(); }
        self.hw = h;
        self.profiles = list;
        self.current = 0;
        self.slot = 0;
        self.edit = Default::default();
        self.fit();
        self.restart_history();
        self.saved = Some(self.snapshot());
    }

    /// Fehlende Aktionen ergänzen und eine bearbeitbare Taste auswählen.
    fn fit(&mut self) {
        for p in &mut self.profiles { p.fit(&self.hw); }
        if self.slot >= self.hw.slots() || self.hw.is_fixed(self.slot) { self.slot = (0..self.hw.slots()).find(|i| !self.hw.is_fixed(*i)).unwrap_or(0); }
    }

    fn select(&mut self, i: usize) { self.current = i; self.edit = Default::default(); }

    fn add_profile(&mut self) {
        self.profiles.push(Profile::new(&format!("Profil {}", self.profiles.len() + 1)));
        self.fit();
        self.select(self.profiles.len() - 1);
        self.touch();
    }

    fn move_profile(&mut self, by: isize) {
        let Some(to) = self.current.checked_add_signed(by).filter(|t| *t < self.profiles.len()) else { return };
        self.profiles.swap(self.current, to);
        self.select(to);
        self.touch();
    }

    fn set_zoom(&mut self, zoom: f64, center: bool) {
        let f = self.format;
        let p = &mut self.profiles[self.current];
        let Some(src) = &p.source else { return };
        let zoom = zoom.min(5.0).max(picture::fit_zoom(f, src));
        let k = zoom / p.zoom;
        p.offset = if center { (0.0, 0.0) } else { (p.offset.0 * k, p.offset.1 * k) };
        p.zoom = zoom;
        picture::render(f, p);
        self.touch();
    }

    pub fn open_image(&mut self, path: &Path) {
        match std::fs::read(path).ok().and_then(|d| picture::decode(&d)) {
            Some(img) => { self.profiles[self.current].source = Some(Arc::new(img)); self.set_zoom(1.0, true); }
            None => self.info("Bild nicht lesbar", format!("Dieses Bild kann Windows nicht öffnen:\n{}\n\nSpeichere es als JPG oder PNG und versuche es nochmal.", path.display())),
        }
    }

    /// Texturen eines Bildes: scharfe Pixel für die Vorschau, weich für die Liste.
    fn picture(&mut self, i: usize) -> Option<(TextureId, TextureId)> {
        let p = &self.profiles[i];
        let (bmp, rev) = (p.bmp.as_ref()?, p.revision);
        if !self.pictures.contains_key(&rev) {
            let img = picture::decode(bmp)?;
            let img = ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.px);
            let ctx = &self.mail.ctx;
            let pair = (ctx.load_texture("preview", img.clone(), TextureOptions::NEAREST), ctx.load_texture("thumb", img, TextureOptions::LINEAR));
            self.pictures.retain(|r, _| self.profiles.iter().any(|p| p.revision == *r));
            self.pictures.insert(rev, pair);
        }
        self.pictures.get(&rev).map(|t| (t.0.id(), t.1.id()))
    }

    // --------------------------------------------------------- Oberfläche

    pub fn draw(&mut self, ui: &mut Ui) {
        self.receive();
        let p = self.palette();
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0, p.bg);
        if ctx.input(|i| i.pointer.any_pressed()) { self.commit(); }
        let free = !self.busy && self.dialog.is_none() && self.wizard.is_none() && !self.edit.capturing() && !ctx.egui_wants_keyboard_input();
        if free && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) { self.undo(); }
        let child = |ui: &mut Ui, id: &str, rect: Rect, layout: Layout| ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(layout));

        if let Some(w) = &mut self.wizard {
            let outcome = w.ui(&mut child(ui, "wizard", full, Layout::top_down(Align::Min)), p);
            match outcome { Some(Outcome::Apply(h)) => self.close_wizard(Some(h)), Some(Outcome::Cancel) => self.close_wizard(None), None => {} }
        } else {
            self.drop_file(&ctx);
            let top = Rect::from_min_max(full.min + vec2(24.0, 14.0), pos2(full.right() - 24.0, full.top() + 58.0));
            self.header(&mut child(ui, "top", top, Layout::right_to_left(Align::Center)), p);
            let body = Rect::from_min_max(pos2(full.left() + 24.0, full.top() + 72.0), pos2(full.right() - 24.0, full.bottom() - 20.0));
            let side = Rect::from_min_max(pos2(body.right() - 348.0, body.top()), body.max);
            let left = Rect::from_min_max(body.min, pos2(body.left() + 198.0, body.bottom()));
            let mid = Rect::from_min_max(pos2(left.right() + 8.0, body.top()), pos2(side.left() - 8.0, full.bottom()));
            for (id, rect) in [("left", left), ("mid", mid), ("side", side)] {
                let mut ui = child(ui, id, rect, Layout::top_down(Align::Min));
                if self.busy { ui.disable(); }
                match id { "left" => self.profile_list(&mut ui, p), "mid" => self.profile_view(&mut ui, p), _ => self.editor(&mut ui) }
            }
        }
        self.show_dialog(&ctx, p);
        self.settle(&ctx);
        self.closing(&ctx);
    }

    fn drop_file(&mut self, ctx: &Context) {
        let file = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(f) = file.filter(|_| !self.busy && self.hw.display.is_some()) { self.open_image(&f); }
    }

    fn header(&mut self, ui: &mut Ui, p: Palette) {
        let enabled = self.ready() && !self.busy;
        if ui.add_enabled_ui(enabled, |ui| save_button(ui, p)).inner.clicked() { self.check_save(); }
        ui.add_space(8.0);
        let enabled = !self.busy && (!self.undo.is_empty() || self.changed.is_some());
        if ui.add_enabled_ui(enabled, |ui| undo_button(ui, p)).inner.on_hover_text("Letzte Änderung rückgängig machen (Strg+Z)").clicked() { self.undo(); }
        ui.add_space(8.0);
        let label = match &self.board {
            Some(b) if b.kind == Kind::Setup => "So geht es weiter…",
            Some(b) if b.kind == Kind::Arduino && self.link.is_none() => "Sketch speichern…",
            _ => "Hardware erkennen…",
        };
        let enabled = self.board.is_some() && !self.busy && !self.connecting;
        if ui.add_enabled_ui(enabled, |ui| Pill::new(label).big().show(ui, p)).inner.clicked() { self.detect_hardware(); }
        ui.add_space(18.0);
        if switch(ui, p, "Dark Mode", &mut self.dark).changed() {
            theme::apply(ui.ctx(), self.palette());
            if save_dark(&self.settings, self.dark).is_err() { self.note = Some("Dark Mode konnte nicht gespeichert werden.".into()); }
        }
        if self.boards.len() > 1 || self.boards.len() == 1 && self.board.is_none() {
            ui.add_space(16.0);
            let names: Vec<&str> = self.boards.iter().map(|b| b.title.as_str()).collect();
            let selected = self.board.as_ref().and_then(|b| self.boards.iter().position(|x| x.key == b.key));
            if let Some(i) = dropdown(ui, p, "boards", &names, selected, 190.0).filter(|_| !self.busy && !self.connecting) {
                let b = self.boards[i].clone();
                if self.dirty && self.last_key.as_ref() != Some(&b.key) {
                    self.confirm("Änderungen verwerfen?", format!("Es gibt nicht gespeicherte Änderungen. Verwerfen und „{}“ öffnen?", b.title), "Verwerfen", Ask::SwitchBoard(b));
                } else { self.connect(b); }
            }
        }
        ui.add_space(16.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new("Macro").font(serif(31.0)));
            ui.label(RichText::new("Pad").font(italic(31.0)));
            ui.add_space(24.0);
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, rgb(if self.ready() { 0x1E9E5A } else { 0x9AA1AF }));
            ui.add_space(10.0);
            let status = self.status();
            let mut job = text::LayoutJob::simple(status.clone(), sans(13.0), p.text, ui.available_width());
            job.wrap.max_rows = 3;
            let galley = ui.painter().layout_job(job);
            ui.label(galley).on_hover_text(status);
        });
    }

    fn profile_list(&mut self, ui: &mut Ui, p: Palette) {
        ui.add_space(4.0);
        title(ui, p, "Profile");
        ui.add_space(10.0);
        let height = ui.available_height() - 86.0;
        let mut clicked = None;
        ScrollArea::vertical().id_salt("profiles").max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(ui, |ui| {
            for i in 0..self.profiles.len() {
                let thumb = self.picture(i).filter(|_| self.hw.display.is_some());
                let (rect, r) = ui.allocate_exact_size(vec2(198.0, if thumb.is_some() { 142.0 } else { 46.0 }), Sense::click());
                r.widget_info(|| WidgetInfo::selected(Role::Button, true, i == self.current, &self.profiles[i].name));
                let line = if i == self.current { p.accent } else if r.hovered() || r.has_focus() { p.line } else { Color32::TRANSPARENT };
                ui.painter().rect(rect, 23, p.panel, Stroke::new(2.0, line), StrokeKind::Inside);
                let inner = rect.shrink(11.0);
                if let Some((_, tex)) = thumb {
                    let frame = Rect::from_min_size(inner.min, vec2(inner.width(), 92.0));
                    ui.painter().rect_filled(frame, 14, Color32::BLACK);
                    let (w, h) = (self.format.w as f32, self.format.h as f32);
                    let s = (frame.width() / w).min(frame.height() / h);
                    let pic = Rect::from_center_size(frame.center(), vec2(w, h) * s);
                    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    ui.painter().add(epaint::RectShape::filled(pic, 14, Color32::WHITE).with_texture(tex, uv));
                }
                let name = elide(ui, &self.profiles[i].name, serif(19.0), p.text, inner.width() - 10.0);
                ui.painter().galley(pos2(inner.left() + 5.0, inner.bottom() + 1.0 - name.size().y), name, p.text);
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { clicked = Some(i); }
                ui.add_space(9.0);
            }
        });
        if let Some(i) = clicked { self.select(i); }
        ui.add_space(8.0);
        for (a, b) in [("Nach oben", "Nach unten"), ("Neu", "Löschen")] {
            ui.horizontal(|ui| {
                let one = Pill::new(a).width(96.0).show(ui, p).clicked();
                ui.add_space(6.0);
                let two = Pill::new(b).width(96.0).show(ui, p).clicked();
                match (a, one, two) {
                    ("Neu", true, _) => self.add_profile(),
                    ("Neu", _, true) if self.profiles.len() == 1 => self.info("Nicht möglich", "Das letzte Profil kann nicht gelöscht werden."),
                    ("Neu", _, true) => self.confirm("Profil löschen?", format!("Soll das Profil „{}“ gelöscht werden?", self.profiles[self.current].name), "Löschen", Ask::DeleteProfile),
                    (_, true, _) => self.move_profile(-1),
                    (_, _, true) => self.move_profile(1),
                    _ => {}
                }
            });
            ui.add_space(6.0);
        }
    }

    fn profile_view(&mut self, ui: &mut Ui, p: Palette) {
        let margin = ((ui.available_width() - 540.0) / 2.0).max(0.0);
        ScrollArea::vertical().id_salt("view").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(margin);
                ui.vertical(|ui| {
                    ui.set_width(540.0);
                    self.profile_name(ui, p);
                    if self.hw.display.is_some() { self.image_view(ui, p); }
                    self.key_view(ui, p);
                    ui.add_space(20.0);
                });
            });
        });
    }

    fn profile_name(&mut self, ui: &mut Ui, p: Palette) {
        let edit = TextEdit::singleline(&mut self.profiles[self.current].name).id(Id::unique("profile-name")).char_limit(24)
            .font(italic(34.0)).desired_width(540.0).frame(Frame::new());
        let r = ui.add(edit).on_hover_text("Profilname: hineinklicken zum Ändern");
        let color = if r.hovered() || r.has_focus() { p.accent } else { p.line };
        ui.painter().hline(r.rect.left()..=r.rect.left() + 540.0, r.rect.bottom() + 2.0, Stroke::new(1.0, color));
        if r.changed() { self.touch(); }
        ui.add_space(14.0);
    }

    fn image_view(&mut self, ui: &mut Ui, p: Palette) {
        let s = (392.0 / self.format.w as f32).min(230.0 / self.format.h as f32);
        let size = vec2(self.format.w as f32, self.format.h as f32) * s;
        let (stage, _) = ui.allocate_exact_size(vec2(540.0, size.y.round() + 68.0), Sense::hover());
        textured(ui, stage, 34, &self.gradients.stage);
        let screen = Rect::from_center_size(stage.center(), size);
        ui.painter().rect_filled(screen, 0, Color32::BLACK);
        let picture = self.picture(self.current);
        if let Some((tex, _)) = picture { ui.painter().image(tex, screen, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE); }
        else {
            let name = elide(ui, &self.profiles[self.current].name, serif(34.0), Color32::WHITE, size.x - 20.0);
            ui.painter().galley(screen.center() - name.size() / 2.0, name, Color32::WHITE);
        }
        let has_source = self.profiles[self.current].source.is_some();
        let r = ui.interact(screen, Id::unique("preview"), Sense::click_and_drag()).on_hover_cursor(if has_source { CursorIcon::Grab } else { CursorIcon::PointingHand });
        if has_source && r.dragged() && r.drag_delta() != Vec2::ZERO {
            let d = r.drag_delta() / s;
            let f = self.format;
            let q = &mut self.profiles[self.current];
            q.offset = (q.offset.0 + d.x as f64, q.offset.1 + d.y as f64);
            picture::render(f, q);
            self.touch();
        } else if !has_source && r.clicked() { self.pick = Some(Pick::Image); }
        if has_source && r.hovered() {
            // Das Mausrad zoomt hier, statt die Seite zu verschieben.
            let y = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
            if y != 0.0 { self.scrolled = true; self.set_zoom(self.profiles[self.current].zoom * (y as f64 * 0.002).exp(), false); }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            for name in ["Bild wählen…", "Ausfüllen", "Ganzes Bild", "Drehen", "Entfernen"] {
                let hit = Pill::new(name).show(ui, p).clicked();
                ui.add_space(7.0);
                if !hit { continue; }
                match (name, self.profiles[self.current].source.clone()) {
                    ("Bild wählen…", _) => self.pick = Some(Pick::Image),
                    ("Ausfüllen", _) => self.set_zoom(1.0, true),
                    ("Ganzes Bild", _) => self.set_zoom(0.0, true),
                    ("Drehen", Some(img)) => { self.profiles[self.current].source = Some(Arc::new(img.rotated())); self.set_zoom(1.0, true); }
                    ("Entfernen", _) => { let q = &mut self.profiles[self.current]; q.source = None; q.set_bmp(None); self.touch(); }
                    _ => {}
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Zoom");
            ui.add_space(10.0);
            let q = &self.profiles[self.current];
            let (zoom, min) = (q.zoom, q.source.as_ref().map_or(0.2, |s| picture::fit_zoom(self.format, s)));
            let enabled = q.source.is_some();
            let new = ui.add_enabled_ui(enabled, |ui| slider(ui, p, Id::unique("zoom"), 296.0, zoom, min..=5.0)).inner;
            if let Some(z) = new { self.set_zoom(z, false); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let Some(d) = &mut self.hw.display else { return };
                if switch(ui, p, "Display 180° drehen", &mut d.flip).on_hover_text("Dreht die Anzeige auf dem MacroPad, nicht die Vorschau").changed() { self.touch(); }
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Bild hineinziehen, dann mit der Maus verschieben und mit dem Mausrad zoomen.").small().color(p.muted));
        ui.add_space(10.0);
    }

    fn key_view(&mut self, ui: &mut Ui, p: Palette) {
        let keys = self.hw.keys.len();
        if keys > 0 || self.hw.slots() == 0 { title(ui, p, "Tasten"); ui.add_space(8.0); }
        if self.hw.slots() == 0 { ui.label(RichText::new("Noch keine Tasten eingerichtet. Klicke oben auf „Hardware erkennen…“.").color(p.muted)); }
        self.tiles(ui, p, 0..keys, 3);
        if !self.hw.encoders.is_empty() {
            ui.add_space(10.0);
            title(ui, p, "Encoder");
            ui.add_space(8.0);
            self.tiles(ui, p, keys..self.hw.slots(), 2);
        }
    }

    fn tiles(&mut self, ui: &mut Ui, p: Palette, slots: std::ops::Range<usize>, columns: usize) {
        let width = (540.0 - 8.0 * (columns - 1) as f32) / columns as f32;
        let names: Vec<String> = self.profiles[self.current].slots(&self.hw).map(KeyAction::summary).collect();
        for row in slots.collect::<Vec<_>>().chunks(columns) {
            ui.horizontal(|ui| for &i in row {
                let fixed = self.hw.is_fixed(i);
                let (rect, r) = ui.allocate_exact_size(vec2(width, 94.0), if fixed { Sense::hover() } else { Sense::click() });
                let (title, name) = (self.hw.slot_title(i), if fixed { "Profil wechseln" } else { names[i].as_str() });
                r.widget_info(|| WidgetInfo::labeled(Role::Button, !fixed, format!("{title}: {name}")));
                let tile = rect.shrink(3.0);
                let color = if fixed {
                    ui.painter().rect_filled(tile, 23, p.input.gamma_multiply(0.6));
                    p.text.gamma_multiply(0.5)
                } else {
                    textured(ui, tile, 23, &self.gradients.tiles[i % 5]);
                    if i % 5 == 0 { rgb(0x1D0D10) } else { Color32::WHITE } // nur der helle Verlauf braucht dunkle Schrift
                };
                let ring = if fixed { Color32::TRANSPARENT } else if i == self.slot { p.text } else if r.hovered() || r.has_focus() { p.accent } else { Color32::TRANSPARENT };
                ui.painter().rect_stroke(rect, 26, Stroke::new(3.0, ring), StrokeKind::Inside);
                ui.painter().text(rect.min + vec2(17.0, 12.0), Align2::LEFT_TOP, &title, sans(12.5), color);
                let galley = elide(ui, name, serif(22.0), color, width - 34.0);
                ui.painter().galley(pos2(rect.left() + 17.0, rect.bottom() - 10.0 - galley.size().y), galley, color);
                let r = r.on_hover_text(name);
                if !fixed && r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.slot = i; self.edit = Default::default(); }
                ui.add_space(8.0);
            });
            ui.add_space(8.0);
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        textured(ui, rect, 34, &self.gradients.lilac);
        if self.hw.slots() == 0 || self.hw.is_fixed(self.slot) { return; }
        theme::style(ui.style_mut(), LILAC);
        let title = self.hw.slot_title(self.slot);
        let saved = self.saved_action();
        let Some(action) = self.profiles[self.current].slot_mut(&self.hw, self.slot) else { return };
        let mut new = action.clone();
        let inner = Rect::from_min_max(rect.min + vec2(20.0, 20.0), rect.max - vec2(8.0, 20.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt(("editor", self.current, self.slot)).max_rect(inner).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical().id_salt("steps").auto_shrink([false, false]).show(&mut ui, |ui| {
            ui.set_width(308.0);
            edit::action(ui, &mut new, &title, &mut self.edit, &self.key_names);
            ui.add_space(10.0);
            let button = ui.add_enabled_ui(new != saved, |ui| Pill::new("Zurücksetzen").width(308.0).show(ui, LILAC)).inner;
            if button.on_hover_text(format!("{title} wieder so einstellen, wie sie zuletzt gespeichert wurde")).clicked() { new = saved.clone(); self.edit = Default::default(); }
        });
        if new != *action { *action = new; self.touch(); }
    }

    fn show_dialog(&mut self, ctx: &Context, p: Palette) {
        let Some(d) = &self.dialog else { return };
        let (mut yes, mut no) = (false, false);
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(28).inner_margin(26);
        let modal = Modal::new(Id::unique("dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width(420.0);
            title(ui, p, &d.title);
            ui.add_space(12.0);
            ui.label(&d.text);
            ui.add_space(22.0);
            ui.allocate_ui_with_layout(vec2(420.0, 44.0), Layout::right_to_left(Align::Center), |ui| {
                yes = Pill::new(d.yes).big().strong(true).show(ui, p).clicked();
                ui.add_space(10.0);
                if d.ask.is_some() { no = Pill::new("Abbrechen").big().show(ui, p).clicked(); }
            });
        });
        no |= modal.should_close();
        if !yes && !no { return; }
        let Some(d) = self.dialog.take() else { return };
        match d.ask.filter(|_| yes) {
            Some(Ask::DeleteProfile) => { self.profiles.remove(self.current); self.select(self.current.min(self.profiles.len() - 1)); self.touch(); }
            Some(Ask::SwitchBoard(b)) => { self.dirty = false; self.connect(b); }
            Some(Ask::InstallFirmware) => self.install_firmware(),
            Some(Ask::SaveAnyway) => self.save(),
            Some(Ask::Quit) => { self.quit = true; ctx.send_viewport_cmd(ViewportCommand::Close); }
            None => {}
        }
    }

    fn closing(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.quit { return; }
        // Alt+F4 beim Aufnehmen einer Taste soll die App nicht schließen.
        if self.busy || self.edit.capturing() { ctx.send_viewport_cmd(ViewportCommand::CancelClose); }
        else if self.dirty {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm("Trotzdem schließen?", "Es gibt Änderungen, die noch nicht auf dem Board gespeichert sind.", "Schließen", Ask::Quit);
        }
    }

    fn save_sketch(&mut self, chosen: &Path) {
        // Die Arduino IDE verlangt einen Ordner mit dem Namen des Sketches.
        let mut folder = chosen.parent().unwrap_or(chosen).to_path_buf();
        if folder.file_name().is_none_or(|n| n != "MacroPad") { folder.push("MacroPad"); }
        let file = folder.join("MacroPad.ino");
        if let Err(e) = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, device::SKETCH)) {
            self.info("Der Sketch konnte nicht gespeichert werden", e.to_string());
            return;
        }
        let port = self.board.as_ref().map_or(String::new(), |b| b.port.clone());
        self.info("Sketch gespeichert", format!("{}\n\n1. Datei in der Arduino IDE öffnen.\n2. Unter „Werkzeuge“ dein Board und {port} wählen.\n3. Auf „Hochladen“ klicken und danach den seriellen Monitor schließen.\n4. Board kurz ab- und wieder anstecken.", file.display()));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.draw(ui);
        // Windows-Dateidialoge erst nach dem Zeichnen, sie halten das Fenster an.
        match self.pick.take() {
            Some(Pick::Image) => {
                let title = format!("Bild für „{}“ wählen", self.profiles[self.current].name);
                let d = rfd::FileDialog::new().set_parent(frame).set_title(title)
                    .add_filter("Bilder", &["jpg", "jpeg", "png", "bmp", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "ico"]).add_filter("Alle Dateien", &["*"]);
                if let Some(f) = d.pick_file() { self.open_image(&f); }
            }
            Some(Pick::Sketch) => {
                let d = rfd::FileDialog::new().set_parent(frame).set_title("MacroPad-Sketch speichern").set_file_name("MacroPad.ino").add_filter("Arduino-Sketch", &["ino"]);
                if let Some(f) = d.save_file() { self.save_sketch(&f); }
            }
            None => {}
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        // Vom PC gehaltene Tasten loslassen, bevor der Prozess endet.
        if let Some(p) = &self.player { p.release_all(); std::thread::sleep(Duration::from_millis(80)); }
    }
}

// --------------------------------------------------------- Einstellungen

pub fn settings_folder() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MacroPad") }

pub fn load_dark(folder: &Path) -> bool {
    let saved = std::fs::read(folder.join("settings.json")).ok().and_then(|d| serde_json::from_slice::<Value>(&d).ok());
    if let Some(on) = saved.and_then(|v| v["dark"].as_bool()) { return on; }
    windows_prefers_dark() // Beim ersten Start gilt die Einstellung von Windows.
}

fn windows_prefers_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("AppsUseLightTheme"));
    let (mut light, mut size) = (1u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut light as *mut u32).cast(), &mut size) };
    light == 0
}

fn save_dark(folder: &Path, dark: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join("settings.json"), json!({ "dark": dark }).to_string())
}
