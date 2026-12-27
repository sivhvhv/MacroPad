//! Bearbeiten einer Taste: Aktion, Makroschritte und Aufnehmen von Tasten.
use crate::keys;
use crate::model::*;
use crate::theme::*;
use eframe::egui::*;
use std::collections::HashSet;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const P: Palette = LILAC;

/// Wartet auf einen Tastendruck für einen Schritt.
struct Capture { step: usize, mods: u32, down: HashSet<u32> }

#[derive(Default)]
pub struct State {
    capture: Option<Capture>,
    pause: Option<(usize, String)>, // Pause, die gerade getippt wird
}

impl State { pub fn capturing(&self) -> bool { self.capture.is_some() } }

pub fn action(ui: &mut Ui, a: &mut KeyAction, title: &str, st: &mut State, names: &[(u32, String)]) {
    ui.label(RichText::new(title).font(serif(34.0)));
    ui.add_space(-6.0);
    let summary = elide(ui, &a.summary(), italic(34.0), P.text, 306.0);
    ui.label(summary);
    caption(ui, P, "Was soll passieren?");
    let modes = Mode::ALL.map(Mode::title);
    let now = Mode::ALL.iter().position(|m| *m == a.mode);
    if let Some(i) = dropdown(ui, P, "mode", &modes, now, 308.0) { a.set_mode(Mode::ALL[i]); *st = State::default(); }

    if a.mode == Mode::Macro { macro_steps(ui, a, st, names); }
    else if let Some(s) = a.steps.first_mut() { step(ui, s, 0, st, names, 308.0); }

    if a.mode == Mode::None { return; }
    caption(ui, P, "Beschriftung in der App (optional)");
    text_field(ui, P, "label", &mut a.label, 24, 1, 308.0);
    ui.add_space(8.0);
}

fn macro_steps(ui: &mut Ui, a: &mut KeyAction, st: &mut State, names: &[(u32, String)]) {
    caption(ui, P, if a.steps.is_empty() { "Füge den ersten Schritt hinzu:" } else { "Die Schritte laufen von oben nach unten ab:" });
    let count = a.steps.len();
    let mut change = None;
    for (i, s) in a.steps.iter_mut().enumerate() {
        Frame::new().stroke(Stroke::new(1.0, P.line)).corner_radius(24).inner_margin(12).show(ui, |ui| {
            ui.set_width(282.0);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}. {}", i + 1, s.kind.title())).font(bold(14.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (icon, tip, to, on) in [("✕", "Schritt löschen", None, true), ("↓", "Nach unten", Some(i + 1), i + 1 < count), ("↑", "Nach oben", i.checked_sub(1), i > 0)] {
                            let r = ui.add_enabled_ui(on, |ui| Pill::new(icon).width(36.0).show(ui, P)).inner.on_hover_text(tip);
                            if r.clicked() { change = Some((i, to)); }
                            ui.add_space(4.0);
                        }
                    });
                });
                step(ui, s, i, st, names, 282.0);
            });
        });
        ui.add_space(8.0);
    }
    if let Some((i, to)) = change {
        let s = a.steps.remove(i);
        if let Some(to) = to { a.steps.insert(to, s); }
        *st = State::default();
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for kind in StepKind::ALL {
            if Pill::new(&format!("+ {}", kind.title())).show(ui, P).clicked() { a.steps.push(Step::new(kind)); st.capture = None; }
        }
    });
}

fn step(ui: &mut Ui, s: &mut Step, index: usize, st: &mut State, names: &[(u32, String)], width: f32) {
    ui.add_space(10.0);
    match s.kind {
        StepKind::Text => {
            text_field(ui, P, "text", &mut s.text, 1000, 4, width);
            let bad = keys::compile(&s.text).1;
            ui.add_space(4.0);
            if !bad.is_empty() { ui.label(RichText::new(format!("Nicht tippbar mit deinem Tastaturlayout: {}", bad.join(" "))).small().color(P.warn)); }
            ui.label(RichText::new("Keine Passwörter eintragen: Der Text wird unverschlüsselt gespeichert.").small().color(P.muted));
        }
        StepKind::Media => {
            let items = keys::MEDIA.map(|m| m.1);
            let now = keys::MEDIA.iter().position(|m| m.0 == s.media);
            if let Some(i) = dropdown(ui, P, "media", &items, now, width) { s.media = keys::MEDIA[i].0; }
        }
        StepKind::Delay => {
            ui.horizontal(|ui| {
                let mut text = st.pause.as_ref().filter(|p| p.0 == index).map_or(s.ms.to_string(), |p| p.1.clone());
                let r = text_field(ui, P, "pause", &mut text, 5, 1, 84.0);
                text.retain(|c| c.is_ascii_digit());
                if let (true, Ok(ms)) = (r.changed(), text.parse()) { s.ms = ms; }
                if r.has_focus() { st.pause = Some((index, text)); } else if st.pause.as_ref().is_some_and(|p| p.0 == index) { st.pause = None; }
                ui.add_space(8.0);
                ui.label("ms (1000 = 1 Sekunde)");
            });
        }
        StepKind::Keys => {
            let waiting = st.capture.as_ref().is_some_and(|c| c.step == index);
            let r = record_button(ui, P, if waiting { "Taste drücken… (Klick: Abbruch)" } else { "Tastendruck aufnehmen" });
            if r.clicked() {
                r.surrender_focus(); // sonst würden Enter und Leertaste den Knopf bedienen
                st.capture = if waiting { None } else { Some(Capture { step: index, mods: 0, down: pressed().collect() }) };
            } else if waiting {
                capture(ui, s, st);
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 6.0);
                for (bit, name) in [(keys::CTRL, "Strg"), (keys::SHIFT, "Umschalt"), (keys::ALT, "Alt"), (keys::ALTGR, "AltGr"), (keys::WIN, "Win")] {
                    let mut pill = Pill::new(name).strong(s.mods & bit != 0);
                    pill.padding = 11.0;
                    if pill.show(ui, P).clicked() { s.mods ^= bit; }
                }
            });
            ui.add_space(6.0);
            let items: Vec<&str> = names.iter().map(|n| n.1.as_str()).collect();
            if let Some(i) = dropdown(ui, P, "key", &items, names.iter().position(|n| n.0 == s.code), width) { s.code = names[i].0; }
        }
    }
}

/// Tasten, die gerade gedrückt sind. Ohne Maustasten und ohne die allgemeinen
/// Codes für Umschalt, Strg und Alt, die es zusätzlich zu links/rechts gibt.
fn pressed() -> impl Iterator<Item = u32> {
    (0x08..0xFFu32).filter(|k| !matches!(k, 0x10..=0x12)).filter(|k| unsafe { GetAsyncKeyState(*k as i32) } as u16 & 0x8000 != 0)
}

fn mod_bit(vk: u32) -> u32 {
    match vk { 0xA2 | 0xA3 => keys::CTRL, 0xA0 | 0xA1 => keys::SHIFT, 0xA4 => keys::ALT, 0xA5 => keys::ALTGR, 0x5B | 0x5C => keys::WIN, _ => 0 }
}

/// egui meldet nicht alle Tasten (z. B. Win und Druck), deshalb direkt Windows
/// fragen. Nur während der Aufnahme und nur, solange dieses Fenster vorn ist.
fn capture(ui: &Ui, s: &mut Step, st: &mut State) {
    if !ui.input(|i| i.focused) { st.capture = None; return; }
    ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_))));
    ui.ctx().request_repaint_after(Duration::from_millis(8));
    let Some(c) = &mut st.capture else { return };
    let now: HashSet<u32> = pressed().collect();
    if let Some((mods, code)) = advance(c, now) { s.mods = mods; s.code = code; st.capture = None; }
}

/// Neuer Zustand der Tastatur; liefert die fertige Kombination.
fn advance(c: &mut Capture, now: HashSet<u32>) -> Option<(u32, u32)> {
    let released = c.down.iter().any(|k| !now.contains(k) && mod_bit(*k) != 0);
    let fresh: Vec<u32> = now.difference(&c.down).copied().collect();
    c.down = now;
    for k in &fresh { c.mods |= mod_bit(*k); }
    // Windows meldet AltGr als Strg + AltGr.
    if c.mods & keys::ALTGR != 0 { c.mods &= !keys::CTRL; }
    let code = fresh.iter().filter(|k| mod_bit(**k) == 0).map(|k| keys::from_virtual_key(*k)).find(|c| *c != 0);
    match code { Some(code) => Some((c.mods, code)), None if released && c.mods != 0 => Some((c.mods, 0)), None => None }
}

#[cfg(test)]
#[test]
fn aufnehmen() {
    let run = |states: &[&[u32]]| {
        let mut c = Capture { step: 0, mods: 0, down: HashSet::from([0x0D]) }; // Enter noch gedrückt
        states.iter().find_map(|s| advance(&mut c, s.iter().copied().collect()))
    };
    assert_eq!(run(&[&[0x0D], &[]]), None);
    assert_eq!(run(&[&[0xA2], &[0xA2, 0xA0], &[0xA2, 0xA0, 0x7C]]), Some((keys::CTRL | keys::SHIFT, 104)));
    assert_eq!(run(&[&[0xA2, 0xA5], &[0xA2, 0xA5, 0x7C]]), Some((keys::ALTGR, 104)));
    assert_eq!(run(&[&[0x5B], &[]]), Some((keys::WIN, 0)));
}
