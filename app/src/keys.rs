//! Tastencodes, Tastennamen und Umwandlung von Text in Tastendrücke.
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, MapVirtualKeyExW, ToUnicodeEx, VkKeyScanExW, HKL};

pub const CTRL: u32 = 1;
pub const SHIFT: u32 = 2;
pub const ALT: u32 = 4;
pub const WIN: u32 = 8;
pub const ALTGR: u32 = 64;

/// Scancode der Zeichentasten -> HID-Code. Beides bezeichnet die Position auf
/// der Tastatur und ist deshalb unabhängig von der Sprache.
const SCAN_ROWS: [(u32, &[u32]); 5] = [
    (0x02, &[0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E]),
    (0x10, &[0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30]),
    (0x1E, &[0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x35]),
    (0x2B, &[0x31, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38]),
    (0x56, &[0x64]),
];

fn scan_to_hid() -> impl Iterator<Item = (u32, u32)> {
    SCAN_ROWS.iter().flat_map(|(s, codes)| codes.iter().enumerate().map(move |(i, c)| (s + i as u32, *c))).chain([(0x39, 0x2C)])
}

/// Benannte Tasten: HID-Code, virtueller Tastencode von Windows, Name.
fn named() -> &'static [(u32, u32, String)] {
    static NAMED: OnceLock<Vec<(u32, u32, String)>> = OnceLock::new();
    NAMED.get_or_init(|| {
        let mut v = vec![];
        for i in 0..12 { v.push((0x3A + i, 0x70 + i, format!("F{}", i + 1))); }
        for i in 0..12 { v.push((0x68 + i, 0x7C + i, format!("F{}", i + 13))); }
        for (h, k, n) in [
            (0x2C, 0x20, "Leertaste"), (0x28, 0x0D, "Enter"), (0x29, 0x1B, "Esc"), (0x2A, 0x08, "Rücktaste"), (0x2B, 0x09, "Tab"),
            (0x4C, 0x2E, "Entf"), (0x49, 0x2D, "Einfg"), (0x4A, 0x24, "Pos1"), (0x4D, 0x23, "Ende"), (0x4B, 0x21, "Bild ↑"), (0x4E, 0x22, "Bild ↓"),
            (0x50, 0x25, "←"), (0x4F, 0x27, "→"), (0x52, 0x26, "↑"), (0x51, 0x28, "↓"), (0x46, 0x2C, "Druck"), (0x47, 0x91, "Rollen"),
            (0x48, 0x13, "Pause"), (0x39, 0x14, "Feststelltaste"), (0x65, 0x5D, "Menütaste"), (0x53, 0x90, "Num"),
        ] { v.push((h, k, n.into())); }
        for i in 1..=9 { v.push((0x58 + i, 0x60 + i, format!("Num {i}"))); }
        for (h, k, n) in [
            (0x62, 0x60, "Num 0"), (0x63, 0x6E, "Num ,"), (0x54, 0x6F, "Num /"), (0x55, 0x6A, "Num *"),
            (0x56, 0x6D, "Num -"), (0x57, 0x6B, "Num +"), (0x58, 0, "Num Enter"),
        ] { v.push((h, k, n.into())); }
        v
    })
}

fn layout() -> HKL { unsafe { GetKeyboardLayout(0) } }

fn char_name(scan: u32) -> Option<String> {
    let ch = unsafe { MapVirtualKeyExW(MapVirtualKeyExW(scan, 1, layout()), 2, layout()) } & 0x7FFF_FFFF;
    char::from_u32(ch).filter(|c| *c > ' ').map(|c| if c == 'ß' { "ß".into() } else { c.to_uppercase().collect() })
}

/// Alle wählbaren Tasten in der Reihenfolge der Auswahlliste.
pub fn all() -> Vec<(u32, String)> {
    let mut chars: Vec<(u32, String)> = scan_to_hid().filter(|(_, h)| *h != 0x2C).filter_map(|(s, h)| Some((h, char_name(s)?))).collect();
    chars.sort_by_key(|(_, n)| {
        let c = n.chars().next().unwrap();
        let class = if c.is_alphabetic() { 0 } else if c.is_ascii_digit() { 1 } else { 2 };
        (class, n.nfd().collect::<String>()) // Ä direkt hinter A
    });
    let mut list = vec![(0, "(keine)".to_string())];
    list.extend(chars);
    list.extend(named().iter().map(|(h, _, n)| (*h, n.clone())));
    list
}

pub fn name(code: u32) -> String {
    if let Some((_, _, n)) = named().iter().find(|k| k.0 == code) { return n.clone(); }
    scan_to_hid().find(|p| p.1 == code).and_then(|p| char_name(p.0)).unwrap_or_else(|| format!("Taste {code}"))
}

pub fn combo_name(mods: u32, code: u32) -> String {
    let mut parts: Vec<String> = [(0x11, "Strg"), (0x22, "Umschalt"), (ALT, "Alt"), (ALTGR, "AltGr"), (0x88, "Win")]
        .iter().filter(|(bits, _)| mods & bits != 0).map(|(_, n)| n.to_string()).collect();
    if code != 0 { parts.push(name(code)); }
    if parts.is_empty() { "–".into() } else { parts.join(" + ") }
}

pub fn scan_code(hid: u32) -> u32 { scan_to_hid().find(|p| p.1 == hid).map_or(0, |p| p.0) }
pub fn virtual_key(hid: u32) -> u32 { named().iter().find(|k| k.0 == hid).map_or(0, |k| k.1) }

pub fn from_virtual_key(vk: u32) -> u32 {
    if let Some(k) = named().iter().find(|k| k.1 == vk && vk != 0) { return k.0; }
    let scan = unsafe { MapVirtualKeyExW(vk, 0, layout()) };
    scan_to_hid().find(|p| p.0 == scan).map_or(0, |p| p.1)
}

/// Liefert Modifier, HID-Code und ob es eine tote Taste ist.
fn lookup(ch: char) -> Option<(u32, u32, bool)> {
    let r = unsafe { VkKeyScanExW(u16::try_from(ch as u32).ok()?, layout()) };
    if r == -1 { return None; }
    let (vk, shift) = (r as u32 & 0xFF, (r as u32 >> 8) & 0xFF);
    let scan = unsafe { MapVirtualKeyExW(vk, 0, layout()) };
    let code = scan_to_hid().find(|p| p.0 == scan)?.1;
    let mut mods = 0;
    let mut state = [0u8; 256];
    if shift & 1 != 0 { mods |= SHIFT; state[0x10] = 0x80; }
    if shift & 6 == 6 { mods |= ALTGR; state[0x11] = 0x80; state[0x12] = 0x80; } else if shift & 6 != 0 { return None; }
    let mut buf = [0u16; 8];
    // Flag 4: Zustand der echten Tastatur nicht verändern.
    let dead = unsafe { ToUnicodeEx(vk, scan, state.as_ptr(), buf.as_mut_ptr(), 8, 4, layout()) } < 0;
    Some((mods, code, dead))
}

/// Wandelt Text in Tastendrücke für das aktuelle Windows-Layout um: je
/// Tastendruck Modifier-Byte und HID-Code. Dazu alles, was nicht tippbar ist.
pub fn compile(text: &str) -> (Vec<u8>, Vec<String>) {
    let (mut out, mut bad): (Vec<u8>, Vec<String>) = (vec![], vec![]);
    let mut miss = |s: String| if !bad.contains(&s) { bad.push(s) };
    for ch in text.replace("\r\n", "\n").replace('\r', "\n").nfc() {
        if ch as u32 > 0xFFFF { miss("Emojis".into()); continue; }
        if ch == '\n' { out.extend([0, 0x28]); continue; }
        if ch == '\t' { out.extend([0, 0x2B]); continue; }
        if let Some((m, c, dead)) = lookup(ch) {
            out.extend([m as u8, c as u8]);
            if dead { out.extend([0, 0x2C]); }
            continue;
        }
        // z. B. "ê" = tote Taste "^", danach "e"
        let d: Vec<char> = std::iter::once(ch).nfd().collect();
        let accent = if d.len() == 2 { "\u{302}\u{301}\u{300}\u{308}\u{303}".chars().position(|a| a == d[1]) } else { None };
        let dead = accent.and_then(|i| lookup("^´`¨~".chars().nth(i).unwrap())).filter(|k| k.2);
        match (dead, d.first().and_then(|b| lookup(*b))) {
            (Some(a), Some(b)) => out.extend([a.0 as u8, a.1 as u8, b.0 as u8, b.1 as u8]),
            _ => miss(ch.to_string()),
        }
    }
    (out, bad)
}

pub const MEDIA: [(u32, &str); 8] = [
    (0xCD, "Play / Pause"), (0xB5, "Nächster Titel"), (0xB6, "Vorheriger Titel"), (0xB7, "Stopp"),
    (0xE2, "Ton aus/an"), (0xE9, "Lauter"), (0xEA, "Leiser"), (0x192, "Taschenrechner"),
];

pub fn media_name(code: u32) -> String {
    MEDIA.iter().find(|m| m.0 == code).map_or_else(|| format!("Medientaste {code}"), |m| m.1.into())
}

pub fn hex(data: &[u8]) -> String { data.iter().map(|b| format!("{b:02x}")).collect() }
