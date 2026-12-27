//! Arduino und ESP32 ohne eigenes Laufwerk: Übertragen der Einstellungen und
//! Ausführen der Makros auf dem PC, wenn das Board selbst keine Tastatur sein kann.
use crate::boards::SerialLink;
use crate::device::{int, strings};
use crate::keys;
use crate::model::*;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const MAX_KEYS: usize = 20;
const MAX_ENCODERS: usize = 4;

pub fn read_hardware(id: &Value) -> Hardware {
    let encoders = strings(id, "encoders").chunks_exact(2).map(|p| EncoderPins { a: p[0].clone(), b: p[1].clone() }).collect();
    Hardware { keys: strings(id, "keys"), switch: int(id, "switch", -1) as i32, encoders, display: None }
}

pub fn hardware_command(hw: &Hardware) -> String {
    let mut parts = vec!["HW".to_string(), hw.keys.len().to_string()];
    parts.extend(hw.keys.iter().cloned());
    parts.push(hw.encoders.len().to_string());
    for e in &hw.encoders { parts.extend([e.a.clone(), e.b.clone()]); }
    parts.push(hw.switch.to_string());
    parts.join(" ")
}

/// Makros im Format des Sketches: Profile, Aktionen je Profil, dann je Aktion
/// Art, Länge (2 Bytes) und Daten.
pub fn blob(profiles: &[Profile], hw: &Hardware) -> Vec<u8> {
    let mut b = vec![profiles.len() as u8, hw.slots() as u8];
    for a in profiles.iter().flat_map(|p| p.slots(hw)) {
        let mut data = vec![];
        let mode = match (a.mode, a.steps.first()) {
            (Mode::Profile, _) => 4,
            (Mode::Keys, Some(s)) => { data.extend([s.mods as u8, s.code as u8]); 1 }
            (Mode::Media, Some(s)) => { data.extend((s.media as u16).to_le_bytes()); 2 }
            (Mode::Text | Mode::Macro, _) => { a.steps.iter().for_each(|s| add_step(&mut data, s)); 3 }
            _ => 0,
        };
        b.push(mode);
        b.extend((data.len() as u16).to_le_bytes());
        b.extend(data);
    }
    b
}

fn add_step(b: &mut Vec<u8>, s: &Step) {
    match s.kind {
        StepKind::Keys => b.extend([1, s.mods as u8, s.code as u8]),
        StepKind::Media => { b.push(3); b.extend((s.media as u16).to_le_bytes()); }
        StepKind::Delay => { b.push(4); b.extend((s.ms.min(65535) as u16).to_le_bytes()); }
        StepKind::Text => for part in keys::compile(&s.text).0.chunks(510) { b.extend([2, (part.len() / 2) as u8]); b.extend(part); },
    }
}

/// macros: Ergebnis von `blob`, leer bei Boards, für die der PC tippt.
pub fn save(link: &SerialLink, macros: &[u8], space: usize, hw: &Hardware) -> Result<(), String> {
    if hw.keys.len() > MAX_KEYS || hw.encoders.len() > MAX_ENCODERS {
        return Err(format!("Ein Arduino-Board kann höchstens {MAX_KEYS} Tasten und {MAX_ENCODERS} Encoder verwalten."));
    }
    if macros.len() > space {
        return Err(format!("Die Makros brauchen {} Bytes, auf dem Board ist Platz für {space}. Kürze Texte oder entferne ein Profil.", macros.len()));
    }
    link.ask(&hardware_command(hw), "ok", 3000).ok_or("Das Board hat die Hardware-Einstellungen nicht bestätigt.")?;
    for (i, part) in macros.chunks(32).enumerate() {
        link.ask(&format!("W {} {}", i * 32, keys::hex(part)), "ok", 3000).ok_or("Die Übertragung der Makros wurde unterbrochen. Bitte nochmal speichern.")?;
    }
    Ok(())
}

enum Job { Down(usize, KeyAction), Up(usize), Tap(KeyAction), ReleaseAll }

/// Führt Aktionen auf dem PC aus, für Boards ohne USB-Tastatur.
pub struct HostPlayer(Sender<Job>);

impl HostPlayer {
    pub fn new() -> Self {
        let (queue, jobs) = channel();
        // Eigener Thread, damit Pausen in Makros die App nicht anhalten.
        std::thread::spawn(move || {
            let mut held: HashMap<usize, Step> = HashMap::new();
            for job in jobs {
                match job {
                    Job::Down(slot, a) => match a.steps.first() {
                        Some(s) if matches!(a.mode, Mode::Keys | Mode::Media) => { hold(s, true); held.insert(slot, s.clone()); }
                        _ => run(&a.steps),
                    },
                    Job::Up(slot) => if let Some(s) = held.remove(&slot) { hold(&s, false); },
                    Job::Tap(a) => run(&a.steps),
                    Job::ReleaseAll => for (_, s) in held.drain() { hold(&s, false); },
                }
            }
        });
        HostPlayer(queue)
    }
    fn add(&self, j: Job) { let _ = self.0.send(j); }
    pub fn down(&self, slot: usize, a: &KeyAction) { self.add(Job::Down(slot, a.clone())); }
    pub fn up(&self, slot: usize) { self.add(Job::Up(slot)); }
    pub fn tap(&self, a: &KeyAction) { self.add(Job::Tap(a.clone())); }
    pub fn release_all(&self) { self.add(Job::ReleaseAll); }
}

fn send(vk: u16, scan: u16, flags: u32) {
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32); }
}

fn key(hid: u32, down: bool) {
    const MOD_VK: [u16; 8] = [0xA2, 0xA0, 0xA4, 0x5B, 0xA3, 0xA1, 0xA5, 0x5C];
    let up = if down { 0 } else { KEYEVENTF_KEYUP };
    let ext = |on: bool| if on { KEYEVENTF_EXTENDEDKEY } else { 0 };
    if (0xE0..=0xE7).contains(&hid) { send(MOD_VK[hid as usize - 0xE0], 0, up | ext(matches!(hid, 0xE3 | 0xE4 | 0xE6 | 0xE7))); return; }
    let (scan, vk) = (keys::scan_code(hid), keys::virtual_key(hid));
    if scan != 0 { send(0, scan as u16, up | KEYEVENTF_SCANCODE); }
    else if hid == 0x58 { send(0x0D, 0, up | ext(true)); } // Num Enter
    else if vk != 0 { send(vk as u16, 0, up | ext(matches!(hid, 0x49..=0x52 | 0x54 | 0x65 | 0x46))); }
}

fn hold(s: &Step, down: bool) {
    if s.kind == StepKind::Media {
        const VK: [(u32, u16); 8] = [(0xCD, 0xB3), (0xB5, 0xB0), (0xB6, 0xB1), (0xB7, 0xB2), (0xE2, 0xAD), (0xE9, 0xAF), (0xEA, 0xAE), (0x192, 0xB7)];
        if let Some(k) = VK.iter().find(|k| k.0 == s.media) { send(k.1, 0, KEYEVENTF_EXTENDEDKEY | if down { 0 } else { KEYEVENTF_KEYUP }); }
        return;
    }
    if !down && s.code != 0 { key(s.code, false); }
    for bit in (0..8).filter(|b| s.mods & (1 << b) != 0) { key(0xE0 + bit, down); }
    if down && s.code != 0 { key(s.code, true); }
}

fn run(steps: &[Step]) {
    for s in steps {
        match s.kind {
            StepKind::Delay => std::thread::sleep(Duration::from_millis(s.ms as u64)),
            StepKind::Text => for c in s.text.replace("\r\n", "\n").encode_utf16() {
                match c {
                    0x0A | 0x09 => { let k = if c == 0x0A { 0x28 } else { 0x2B }; key(k, true); key(k, false); }
                    _ => { send(0, c, KEYEVENTF_UNICODE); send(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP); }
                }
                std::thread::sleep(Duration::from_millis(2));
            },
            _ => { hold(s, true); std::thread::sleep(Duration::from_millis(10)); hold(s, false); }
        }
    }
}
