//! Main window: app state and user interface.
use crate::arduino::{self, HostPlayer};
use crate::boards::{self, Board, Kind, SerialLink};
use crate::device::{self, int, text};
use crate::model::*;
use crate::picture::{self, Format};
use crate::theme::{self, *};
use crate::wizard::{Outcome, Wizard};
use crate::{autostart, edit, keys};
use eframe::egui::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Results from background threads.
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

/// One state of the user's edits, for Undo and Reset.
#[derive(Clone)]
struct Snapshot { profiles: Vec<Profile>, hw: Hardware, format: Format, current: usize, slot: usize, dirty: bool }

impl Snapshot {
    /// Same content; which key is selected does not matter.
    fn same(&self, o: &Self) -> bool {
        self.hw == o.hw && self.profiles.len() == o.profiles.len() && self.profiles.iter().zip(&o.profiles).all(|(a, b)| {
            a.id == b.id && a.name == b.name && a.actions == b.actions && a.turns == b.turns && a.zoom == b.zoom && a.offset == b.offset && a.bmp == b.bmp
                && a.source.as_ref().map(Arc::as_ptr) == b.source.as_ref().map(Arc::as_ptr)
        })
    }
}

const UNDO_STEPS: usize = 50;

/// Blurred background and the image it was made from.
struct Backdrop { source: Option<Arc<picture::Image>>, revision: u64, texture: TextureHandle }

#[derive(Clone, Copy, PartialEq)]
enum Pick { Image, Sketch }

pub struct App {
    settings: PathBuf,
    mail: Mail,
    rx: Receiver<Msg>,
    pub dark: bool,
    autostart: bool,
    pub background: bool, // start minimized
    gradients: Gradients,
    pictures: HashMap<u64, (TextureHandle, TextureHandle)>, // preview, thumbnail
    backdrop: Option<Backdrop>,
    key_names: Vec<(u32, String)>,

    boards: Vec<Board>,
    pub board: Option<Board>,
    last_key: Option<String>, // the board the shown profiles belong to
    pub hw: Hardware,
    format: Format,
    link: Option<Arc<SerialLink>>, // kept open only for Arduino/ESP32
    link_no: u64,
    native_hid: bool, // the board itself is a USB keyboard
    space: usize,     // room for macros on the Arduino
    player: Option<HostPlayer>,
    host_profile: usize, // active profile when the PC runs the macros

    pub profiles: Vec<Profile>,
    pub current: usize,
    pub slot: usize,
    undo: Vec<Snapshot>,
    base: Snapshot,          // state before the change in progress
    saved: Option<Snapshot>, // state on the board
    changed: Option<f64>,    // time of the last change that is not an undo step yet
    scrolled: bool,          // the change came from the mouse wheel
    pub note: Option<String>, // last message in the status line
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
            settings, mail: Mail { tx, ctx: ctx.clone() }, rx, dark, autostart: autostart::enabled(), background: false, gradients: Gradients::new(ctx), pictures: HashMap::new(), backdrop: None, key_names: keys::all(),
            boards: vec![], board: None, last_key: None, hw: Hardware::pico_pad(), format: Format::default(),
            link: None, link_no: 0, native_hid: false, space: 0, player: None, host_profile: 0,
            profiles: vec![], current: 0, slot: 0, undo: vec![],
            base: Snapshot { profiles: vec![], hw: Hardware::default(), format: Format::default(), current: 0, slot: 0, dirty: false },
            saved: None, changed: None, scrolled: false, note: None, dirty: false, busy: false, connecting: false,
            edit: Default::default(), dialog: None, wizard: None, pick: None, quit: false,
        };
        app.show(vec![Profile::new("Profile 1")], Hardware::pico_pad());
        app
    }

    /// Look for boards at regular intervals.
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

    pub fn receive(&mut self) { while let Ok(m) = self.rx.try_recv() { self.handle(m); } }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Found(found) => self.found(found),
            Msg::Opened { key, result } => {
                self.connecting = false;
                if self.board.as_ref().map(|b| &b.key) != Some(&key) { return; }
                self.note = match result {
                    Err(_) => Some("Could not connect. Is another program (such as the Arduino IDE) using the port?".into()),
                    Ok((_, None)) => Some("The MacroPad sketch is missing. “Save sketch…” saves it for the Arduino IDE.".into()),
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
                        self.note = Some(if circuit { "Saved. The board is restarting." } else { "Saved." }.into());
                    }
                    Err(e) => { self.note = Some("Not saved.".into()); self.info("Saving failed", e); }
                }
            }
            Msg::Console { installed, result } => {
                self.busy = false;
                self.note = None;
                match result {
                    Err(e) => self.info("Detection failed", e),
                    Ok(Some(link)) => self.open_wizard(Arc::new(link), true),
                    Ok(None) if installed => self.info("No answer", "The board does not answer. Unplug it and plug it back in. Also close other programs that use the port (Mu, Thonny, Arduino IDE)."),
                    Ok(None) => self.confirm("Install firmware?", "Detection needs the current MacroPad firmware on the board. An existing code.py of your own is backed up as code_old.py first.", "Install", Ask::InstallFirmware),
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
            // Boards that are ready come first; never replace unsaved work automatically.
            let next = self.boards.iter().filter(|b| !self.dirty || self.last_key.is_none() || self.last_key.as_ref() == Some(&b.key))
                .min_by_key(|b| match b.kind { Kind::Circuit => 0, Kind::Arduino => 1, Kind::Setup => 2 }).cloned();
            if let Some(b) = next { self.connect(b); }
        }
    }

    fn close_link(&mut self) {
        if let Some(p) = &self.player { p.release_all(); }
        self.link_no += 1; // ignore late messages from the old connection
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
            // Just unplugged: the next search reconnects.
            Kind::Circuit => if self.open_drive(&b).is_err() { self.board = None; },
            Kind::Arduino => {
                self.connecting = true;
                self.note = Some("Connecting…".into());
                let mail = self.mail.clone();
                std::thread::spawn(move || {
                    let result = SerialLink::open(&b.port, b.needs_dtr).map_err(|e| e.to_string()).map(|l| {
                        // Ask several times in case the board restarts on connect.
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
        if self.dirty && self.last_key.as_ref() == Some(&b.key) { return Ok(()); } // briefly unplugged: keep the user's changes
        let (loaded, h, ready) = device::load(&b.root)?;
        self.last_key = Some(b.key.clone());
        if self.dirty {
            // Edited without a board: keep the profiles, take the hardware from the board.
            self.apply_hardware(h);
            self.restart_history();
            self.saved = None;
            self.note = Some("Your changes are not saved yet and would replace the profiles on the board.".into());
            return Ok(());
        }
        self.dirty = !ready && h.slots() > 0;
        if !ready {
            self.note = Some(if h.slots() > 0 { "Not set up yet. “Save” transfers the firmware, images and keys." } else { "Not set up yet. Click “Detect hardware…”." }.into());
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
                if h.slots() == 0 { self.note = Some("Not set up yet. Click “Detect hardware…”.".into()); }
                self.show(list, h);
                self.dirty = false;
            }
            Err(e) => { self.close_link(); self.note = Some(format!("Cannot read the saved profiles: {e}")); }
        }
    }

    /// Key presses from boards that cannot be a USB keyboard.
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
            self.note = Some(format!("Active profile: {}", self.profiles[self.host_profile].name));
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
                self.note = Some("Connecting to the board…".into());
                let mail = self.mail.clone();
                std::thread::spawn(move || mail.send(Msg::Console { installed: false, result: Ok(boards::open_console(&b.uid)) }));
            }
        }
    }

    fn install_firmware(&mut self) {
        let Some(b) = self.board.clone() else { return };
        self.busy = true;
        self.note = Some("Installing firmware. Do not unplug the board…".into());
        let mail = self.mail.clone();
        std::thread::spawn(move || {
            let result = boards::writable_root(&b).and_then(|root| device::install_firmware(&root)).map(|_| {
                std::thread::sleep(Duration::from_secs(3)); // the board restarts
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
        // The console of a CIRCUITPY board is only opened for the wizard.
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
        self.confirm("Save anyway?", format!("Your keyboard layout does not have these characters. They will be left out when typing:\n\n{}", bad.join(" ")), "Save", Ask::SaveAnyway);
    }

    pub fn save(&mut self) {
        let Some(b) = self.board.clone().filter(|_| self.ready() && !self.busy) else { return };
        self.commit();
        let (hw, mail, link, space, file) = (self.hw.clone(), self.mail.clone(), self.link.clone(), self.space, self.board_file(&b.key));
        let files = device::build(&mut self.profiles, &hw);
        let macros = if self.native_hid { arduino::blob(&self.profiles, &hw) } else { vec![] };
        self.busy = true;
        self.note = Some("Saving. Do not unplug the board…".into());
        std::thread::spawn(move || {
            let result = match link {
                _ if b.kind == Kind::Circuit => boards::writable_root(&b).and_then(|root| device::save(&root, &files, &hw)),
                Some(l) => arduino::save(&l, &macros, space, &hw).and_then(|_| {
                    let config = files.iter().find(|f| f.path == "config.json").map_or(&[][..], |f| &f.data);
                    device::save_local(&file, config).map_err(|e| e.to_string())
                }),
                None => Err("No connection to the board.".into()),
            };
            mail.send(Msg::Saved { key: b.key, result });
        });
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.changed = Some(self.mail.ctx.input(|i| i.time));
        if !self.busy { self.note = None; }
    }

    // --------------------------------------------------------- Undo, reset

    fn snapshot(&self) -> Snapshot {
        Snapshot { profiles: self.profiles.clone(), hw: self.hw.clone(), format: self.format, current: self.current, slot: self.slot, dirty: self.dirty }
    }

    fn restart_history(&mut self) {
        self.undo.clear();
        self.changed = None;
        self.base = self.snapshot();
    }

    /// Turn the change in progress into one undo step.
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

    /// A drag, typing or scrolling should be one step each, not dozens.
    fn settle(&mut self, ctx: &Context) {
        let Some(last) = self.changed else {
            // Undo jumps to where the change was made.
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

    /// The selected key as it was last saved.
    fn saved_action(&self) -> KeyAction {
        let id = self.profiles[self.current].id;
        let find = |s: &Snapshot| {
            let p = s.profiles.iter().find(|p| p.id == id)?;
            if self.slot < self.hw.keys.len() { p.actions.get(self.slot).cloned() } else { p.turns.get(self.slot - self.hw.keys.len()).cloned() }
        };
        self.saved.as_ref().and_then(find).unwrap_or_default()
    }

    pub fn ready(&self) -> bool { self.board.as_ref().is_some_and(|b| b.kind == Kind::Circuit || b.kind == Kind::Arduino && self.link.is_some()) }

    /// Only what matters right now; `status` has all details.
    fn short_status(&self) -> String {
        let Some(b) = &self.board else { return self.status() };
        if let Some(n) = &self.note { n.clone() }
        else if self.dirty && b.kind != Kind::Setup { "Not saved".into() }
        else if b.kind == Kind::Arduino && self.link.is_some() && !self.native_hid { "Keep the app open, it runs the macros".into() }
        else { b.title.clone() }
    }

    pub fn status(&self) -> String {
        let Some(b) = &self.board else { return "No board found. Connect your MacroPad via USB.".into() };
        let mut parts = vec![b.title.clone()];
        if let Some(n) = &self.note { parts.push(n.clone()); }
        else if b.kind == Kind::Setup { parts.push("Board detected, but not ready yet".into()); }
        else {
            parts.push(self.hw.summary());
            if self.dirty { parts.push("not saved".into()); }
            else if b.kind == Kind::Arduino && !self.native_hid { parts.push("Keep the app open, it runs the macros".into()); }
        }
        parts.join("  ·  ")
    }

    // ----------------------------------------------------------- Profiles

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

    /// Add missing actions and select a key that can be edited.
    fn fit(&mut self) {
        for p in &mut self.profiles { p.fit(&self.hw); }
        if self.slot >= self.hw.slots() || self.hw.is_fixed(self.slot) { self.slot = (0..self.hw.slots()).find(|i| !self.hw.is_fixed(*i)).unwrap_or(0); }
    }

    fn select(&mut self, i: usize) { self.current = i; self.edit = Default::default(); }

    fn add_profile(&mut self) {
        self.profiles.push(Profile::new(&format!("Profile {}", self.profiles.len() + 1)));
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
            None => self.info("Cannot read image", format!("Windows cannot open this image:\n{}\n\nSave it as JPG or PNG and try again.", path.display())),
        }
    }

    /// Textures of an image: sharp pixels for the preview, smooth for the list.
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

    /// The image of the current profile, blurred, as the background behind it.
    fn backdrop(&mut self) -> Option<TextureHandle> {
        let q = &self.profiles[self.current];
        let (source, revision) = (q.source.clone(), if q.source.is_some() { 0 } else { q.revision });
        let same = |b: &Backdrop| b.revision == revision && b.source.as_ref().map(Arc::as_ptr) == source.as_ref().map(Arc::as_ptr);
        if !self.backdrop.as_ref().is_some_and(same) {
            let stored = if source.is_none() { picture::decode(q.bmp.as_ref()?) } else { None };
            let b = picture::backdrop(source.as_deref().or(stored.as_ref())?, 108, 58);
            let texture = self.mail.ctx.load_texture("backdrop", ColorImage::from_rgba_unmultiplied([b.w, b.h], &b.px), TextureOptions::LINEAR);
            self.backdrop = Some(Backdrop { source, revision, texture });
        }
        self.backdrop.as_ref().map(|b| b.texture.clone())
    }

    // ------------------------------------------------------ User interface

    pub fn draw(&mut self, ui: &mut Ui) {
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
                match id { "left" => self.profile_list(&mut ui, p), "mid" => self.profile_view(&mut ui, p), _ => self.editor(&mut ui, p) }
            }
        }
        self.show_dialog(&ctx, p);
        self.settle(&ctx);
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
        if ui.add_enabled_ui(enabled, |ui| undo_button(ui, p)).inner.on_hover_text("Undo the last change (Ctrl+Z)").clicked() { self.undo(); }
        ui.add_space(8.0);
        // The next step is written out, everything else is only a symbol.
        let next = match &self.board {
            Some(b) if b.kind == Kind::Setup => Some("What to do next…"),
            Some(b) if b.kind == Kind::Arduino && self.link.is_none() => Some("Save sketch…"),
            Some(_) if self.hw.slots() == 0 => Some("Detect hardware…"),
            _ => None,
        };
        let enabled = self.board.is_some() && !self.busy && !self.connecting;
        let button = ui.add_enabled_ui(enabled, |ui| match next {
            Some(label) => Pill::new(label).big().show(ui, p),
            None => icon_button(ui, p, glyph::CHIP, "Detect hardware", 44.0),
        }).inner;
        if button.clicked() { self.detect_hardware(); }
        ui.add_space(8.0);
        if icon_switch(ui, p, glyph::MOON, "Dark Mode", 44.0, &mut self.dark).changed() {
            theme::apply(ui.ctx(), self.palette());
            if save_dark(&self.settings, self.dark).is_err() { self.note = Some("Could not save the Dark Mode setting.".into()); }
        }
        ui.add_space(8.0);
        let mut on = self.autostart;
        if icon_switch(ui, p, glyph::POWER, "Autostart with Windows", 44.0, &mut on).changed() {
            if autostart::set(on).is_err() { self.note = Some("Could not change the autostart.".into()); }
            self.autostart = autostart::enabled();
        }
        if self.boards.len() > 1 || self.boards.len() == 1 && self.board.is_none() {
            ui.add_space(16.0);
            let names: Vec<&str> = self.boards.iter().map(|b| b.title.as_str()).collect();
            let selected = self.board.as_ref().and_then(|b| self.boards.iter().position(|x| x.key == b.key));
            if let Some(i) = dropdown(ui, p, "boards", &names, selected, 190.0).filter(|_| !self.busy && !self.connecting) {
                let b = self.boards[i].clone();
                if self.dirty && self.last_key.as_ref() != Some(&b.key) {
                    self.confirm("Discard changes?", format!("There are unsaved changes. Discard them and open “{}”?", b.title), "Discard", Ask::SwitchBoard(b));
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
            let mut job = text::LayoutJob::simple(self.short_status(), sans(13.0), p.text, ui.available_width());
            job.wrap.max_rows = 3;
            let galley = ui.painter().layout_job(job);
            ui.label(galley).on_hover_text(status);
        });
    }

    fn profile_list(&mut self, ui: &mut Ui, p: Palette) {
        ui.add_space(4.0);
        title(ui, p, "Profiles");
        ui.add_space(10.0);
        let height = ui.available_height() - 50.0;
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
        ui.horizontal(|ui| {
            for (icon, name) in [(glyph::ADD, "New profile"), (glyph::UP, "Move up"), (glyph::DOWN, "Move down"), (glyph::DELETE, "Delete profile")] {
                let hit = icon_button(ui, p, icon, name, 40.0).clicked();
                ui.add_space(12.6);
                match name {
                    _ if !hit => {}
                    "New profile" => self.add_profile(),
                    "Move up" => self.move_profile(-1),
                    "Move down" => self.move_profile(1),
                    _ if self.profiles.len() == 1 => self.info("Not possible", "The last profile cannot be deleted."),
                    _ => self.confirm("Delete profile?", format!("Delete the profile “{}”?", self.profiles[self.current].name), "Delete", Ask::DeleteProfile),
                }
            }
        });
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
        let r = ui.add(edit).on_hover_text("Profile name: click to change");
        let color = if r.hovered() || r.has_focus() { p.accent } else { p.line };
        ui.painter().hline(r.rect.left()..=r.rect.left() + 540.0, r.rect.bottom() + 2.0, Stroke::new(1.0, color));
        if r.changed() { self.touch(); }
        ui.add_space(14.0);
    }

    fn image_view(&mut self, ui: &mut Ui, p: Palette) {
        let s = (392.0 / self.format.w as f32).min(230.0 / self.format.h as f32);
        let size = vec2(self.format.w as f32, self.format.h as f32) * s;
        let (stage, _) = ui.allocate_exact_size(vec2(540.0, size.y.round() + 68.0), Sense::hover());
        match self.backdrop() {
            Some(tex) => textured(ui, stage, 34, &tex),
            None => textured(ui, stage, 34, &self.gradients.stage),
        }
        let screen = Rect::from_center_size(stage.center(), size);
        ui.painter().rect_filled(screen, 0, Color32::BLACK);
        let picture = self.picture(self.current);
        if let Some((tex, _)) = picture { ui.painter().image(tex, screen, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE); }
        else {
            let name = elide(ui, &self.profiles[self.current].name, serif(34.0), Color32::WHITE, size.x - 20.0);
            ui.painter().galley(screen.center() - name.size() / 2.0, name, Color32::WHITE);
        }
        let has_source = self.profiles[self.current].source.is_some();
        let tip = if has_source { "Drag to move, mouse wheel to zoom" } else { "Click or drop an image here" };
        let r = ui.interact(screen, Id::unique("preview"), Sense::click_and_drag()).on_hover_text(tip).on_hover_cursor(if has_source { CursorIcon::Grab } else { CursorIcon::PointingHand });
        if has_source && r.dragged() && r.drag_delta() != Vec2::ZERO {
            let d = r.drag_delta() / s;
            let f = self.format;
            let q = &mut self.profiles[self.current];
            q.offset = (q.offset.0 + d.x as f64, q.offset.1 + d.y as f64);
            picture::render(f, q);
            self.touch();
        } else if !has_source && r.clicked() { self.pick = Some(Pick::Image); }
        if has_source && r.hovered() {
            // The mouse wheel zooms here instead of scrolling the page.
            let y = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
            if y != 0.0 { self.scrolled = true; self.set_zoom(self.profiles[self.current].zoom * (y as f64 * 0.002).exp(), false); }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let loaded = self.profiles[self.current].source.clone();
            for (icon, name) in [(glyph::PICTURE, "Choose image"), (glyph::FILL, "Fill the display"), (glyph::WHOLE, "Whole image"), (glyph::ROTATE, "Rotate image"), (glyph::CLOSE, "Remove image")] {
                let enabled = match name { "Choose image" => true, "Remove image" => self.profiles[self.current].bmp.is_some(), _ => loaded.is_some() };
                let hit = ui.add_enabled_ui(enabled, |ui| icon_button(ui, p, icon, name, 38.0)).inner.clicked();
                ui.add_space(7.0);
                if !hit { continue; }
                match (name, &loaded) {
                    ("Choose image", _) => self.pick = Some(Pick::Image),
                    ("Fill the display", _) => self.set_zoom(1.0, true),
                    ("Whole image", _) => self.set_zoom(0.0, true),
                    ("Rotate image", Some(img)) => { self.profiles[self.current].source = Some(Arc::new(img.rotated())); self.set_zoom(1.0, true); }
                    ("Remove image", _) => { let q = &mut self.profiles[self.current]; q.source = None; q.set_bmp(None); self.touch(); }
                    _ => {}
                }
            }
            ui.add_space(10.0);
            let q = &self.profiles[self.current];
            let (zoom, min) = (q.zoom, q.source.as_ref().map_or(0.2, |s| picture::fit_zoom(self.format, s)));
            let new = ui.add_enabled_ui(loaded.is_some(), |ui| slider(ui, p, Id::unique("zoom"), 250.0, zoom, min..=5.0)).inner;
            if let Some(z) = new { self.set_zoom(z, false); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let Some(d) = &mut self.hw.display else { return };
                if icon_switch(ui, p, glyph::FLIP, "Turn the picture on the MacroPad by 180°", 38.0, &mut d.flip).changed() { self.touch(); }
            });
        });
        ui.add_space(16.0);
    }

    fn key_view(&mut self, ui: &mut Ui, p: Palette) {
        let keys = self.hw.keys.len();
        if keys > 0 || self.hw.slots() == 0 { title(ui, p, "Keys"); ui.add_space(8.0); }
        if self.hw.slots() == 0 { ui.label(RichText::new("No keys set up yet. Click “Detect hardware…” at the top.").color(p.muted)); }
        self.tiles(ui, p, 0..keys, 3);
        if !self.hw.encoders.is_empty() {
            ui.add_space(10.0);
            title(ui, p, "Encoders");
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
                let (title, name) = (self.hw.slot_title(i), if fixed { "Switch profile" } else { names[i].as_str() });
                r.widget_info(|| WidgetInfo::labeled(Role::Button, !fixed, format!("{title}: {name}")));
                let tile = rect.shrink(3.0);
                let color = if fixed {
                    ui.painter().rect_filled(tile, 23, p.input.gamma_multiply(0.6));
                    p.text.gamma_multiply(0.5)
                } else {
                    textured(ui, tile, 23, &self.gradients.tiles[i % 5]);
                    if i % 5 == 0 { rgb(0x1D0D10) } else { Color32::WHITE } // only the light gradient needs dark text
                };
                let ring = if fixed { Color32::TRANSPARENT } else if i == self.slot { p.text } else if r.hovered() || r.has_focus() { p.accent } else { Color32::TRANSPARENT };
                ui.painter().rect_stroke(rect, 26, Stroke::new(2.0, ring), StrokeKind::Inside);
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

    fn editor(&mut self, ui: &mut Ui, p: Palette) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 34, p.editor);
        if self.hw.slots() == 0 || self.hw.is_fixed(self.slot) { return; }
        let title = self.hw.slot_title(self.slot);
        let saved = self.saved_action();
        let Some(action) = self.profiles[self.current].slot_mut(&self.hw, self.slot) else { return };
        let mut new = action.clone();
        let inner = Rect::from_min_max(rect.min + vec2(20.0, 20.0), rect.max - vec2(8.0, 20.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt(("editor", self.current, self.slot)).max_rect(inner).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical().id_salt("steps").auto_shrink([false, false]).show(&mut ui, |ui| {
            ui.set_width(308.0);
            edit::action(ui, p, &mut new, &title, &mut self.edit, &self.key_names);
            ui.add_space(10.0);
            let button = ui.add_enabled_ui(new != saved, |ui| Pill::new("Reset").width(308.0).show(ui, p)).inner;
            if button.on_hover_text(format!("Set {title} back to how it was last saved")).clicked() { new = saved.clone(); self.edit = Default::default(); }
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
                if d.ask.is_some() { no = Pill::new("Cancel").big().show(ui, p).clicked(); }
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
        // Alt+F4 while recording a key must not close the app.
        if self.busy || self.edit.capturing() { ctx.send_viewport_cmd(ViewportCommand::CancelClose); }
        else if self.dirty {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false)); // the question must be visible
            self.confirm("Close anyway?", "There are changes that are not saved to the board yet.", "Close", Ask::Quit);
        }
    }

    fn save_sketch(&mut self, chosen: &Path) {
        // The Arduino IDE requires a folder with the name of the sketch.
        let mut folder = chosen.parent().unwrap_or(chosen).to_path_buf();
        if folder.file_name().is_none_or(|n| n != "MacroPad") { folder.push("MacroPad"); }
        let file = folder.join("MacroPad.ino");
        if let Err(e) = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, device::SKETCH)) {
            self.info("Could not save the sketch", e.to_string());
            return;
        }
        let port = self.board.as_ref().map_or(String::new(), |b| b.port.clone());
        self.info("Sketch saved", format!("{}\n\n1. Open the file in the Arduino IDE.\n2. Under “Tools”, select your board and {port}.\n3. Click “Upload”, then close the serial monitor.\n4. Unplug the board and plug it back in.", file.display()));
    }
}

impl eframe::App for App {
    /// Also runs while the window is minimized, unlike `ui`: the app still has
    /// to run the macros for boards that are not a USB keyboard.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if std::mem::take(&mut self.background) { ctx.send_viewport_cmd(ViewportCommand::Minimized(true)); }
        self.receive();
        self.closing(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.draw(ui);
        // Open Windows file dialogs only after drawing, they block the window.
        match self.pick.take() {
            Some(Pick::Image) => {
                let title = format!("Choose an image for “{}”", self.profiles[self.current].name);
                let d = rfd::FileDialog::new().set_parent(frame).set_title(title)
                    .add_filter("Images", &["jpg", "jpeg", "png", "bmp", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "ico"]).add_filter("All files", &["*"]);
                if let Some(f) = d.pick_file() { self.open_image(&f); }
            }
            Some(Pick::Sketch) => {
                let d = rfd::FileDialog::new().set_parent(frame).set_title("Save MacroPad sketch").set_file_name("MacroPad.ino").add_filter("Arduino sketch", &["ino"]);
                if let Some(f) = d.save_file() { self.save_sketch(&f); }
            }
            None => {}
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        // Release keys held by the PC before the process ends.
        if let Some(p) = &self.player { p.release_all(); std::thread::sleep(Duration::from_millis(80)); }
    }
}

// -------------------------------------------------------------- Settings

pub fn settings_folder() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MacroPad") }

pub fn load_dark(folder: &Path) -> bool {
    let saved = std::fs::read(folder.join("settings.json")).ok().and_then(|d| serde_json::from_slice::<Value>(&d).ok());
    if let Some(on) = saved.and_then(|v| v["dark"].as_bool()) { return on; }
    windows_prefers_dark() // On first start, follow the Windows setting.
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
