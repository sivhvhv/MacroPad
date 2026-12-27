//! Tests ohne angeschlossenes Board.
use crate::model::*;
use crate::{arduino, boards, device, keys, picture};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Eigener Ordner je Test, der danach wieder verschwindet.
pub struct Folder(pub PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("macropad-rust-{}-{name}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
    pub fn board(name: &str) -> Self {
        let f = Self::new(name);
        for lib in ["adafruit_hid", "adafruit_imageload", "adafruit_display_text"] { fs::create_dir_all(f.0.join("lib").join(lib)).unwrap(); }
        fs::write(f.0.join("lib/adafruit_st7789.mpy"), "x").unwrap();
        f
    }
}
impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

pub fn photo() -> Arc<picture::Image> {
    let (w, h) = (600usize, 800usize);
    let mut px = vec![];
    for y in 0..h { for x in 0..w {
        let round = (x as f32 - 300.0).hypot(y as f32 - 400.0) < 150.0;
        px.extend(if round { [255, 215, 0, 255] } else { [(x * 255 / w) as u8, (y * 255 / h) as u8, 160, 255] });
    } }
    Arc::new(picture::Image { w, h, px })
}

pub fn example(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("examples").join(name).join("config.json") }

#[test]
fn tasten_und_encoder_erkennen() {
    let mut c = PinClassifier::default();
    let mut t = 0;
    let mut edge = |c: &mut PinClassifier, pin: &str, on: bool, wait: i64| { t += wait; c.add(pin, on, t); };
    // Taste mit Prellen
    for (on, wait) in [(true, 30), (false, 1), (true, 1), (false, 80), (true, 1), (false, 1)] { edge(&mut c, "P1", on, wait); }
    for (p, on, w) in [("P2", true, 30), ("P2", false, 60), ("P1", true, 30), ("P1", false, 60)] { edge(&mut c, p, on, w); }
    assert_eq!(c.keys, ["P1", "P2"], "zwei Tasten, jede einmal");
    for _ in 0..3 { for (p, on, w) in [("A", true, 30), ("B", true, 5), ("A", false, 5), ("B", false, 5)] { edge(&mut c, p, on, w); } }
    let right = [EncoderPins { a: "A".into(), b: "B".into() }];
    assert_eq!(c.encoders, right, "rechts: A schaltet zuerst");
    for _ in 0..3 { for (p, on, w) in [("B", true, 30), ("A", true, 5), ("B", false, 5), ("A", false, 5)] { edge(&mut c, p, on, w); } }
    assert_eq!(c.encoders, right, "Linksdrehen ändert nichts");
    for (p, on) in [("P3", true), ("P4", true), ("P3", false), ("P4", false)] { edge(&mut c, p, on, 30); }
    assert_eq!(c.encoders.len(), 1, "zwei überlappende Tasten sind kein Encoder");
    for (p, on) in [("P3", true), ("P3", false), ("P4", true), ("P4", false)] { edge(&mut c, p, on, 30); }
    assert_eq!(c.keys, ["P1", "P2", "P3", "P4"]);
    c.forget("P2");
    assert_eq!(c.keys, ["P1", "P3", "P4"]);
}

#[test]
fn boards_erkennen() {
    for (id, title, kind) in [
        ("2341:0043", "Arduino Uno", boards::Kind::Arduino), ("1B4F:9206", "Pro Micro", boards::Kind::Arduino),
        ("10C4:EA60", "ESP32", boards::Kind::Arduino), ("2E8A:0005", "Pico", boards::Kind::Setup),
    ] {
        let b = boards::identify(id, "COM9", "5&1").unwrap();
        assert!(b.title.contains(title) && b.kind == kind, "{id}");
    }
    assert!(boards::identify("1234:5678", "COM9", "").is_none());
    // Muss zum Dateinamen der C#-App passen, sonst wären gespeicherte Profile weg.
    assert_eq!(boards::identify("2341:0043", "COM9", "6&2A&0").unwrap().key, "2341_0043_6_2A_0");
    assert_eq!(boards::usb_id(r"USB\VID_2341&PID_8036&MI_00\6&2a&0").unwrap(), ("2341:8036".into(), "6&2a&0".into()));
    assert_eq!(boards::usb_id(r"FTDIBUS\VID_0403+PID_6001+A50285BIA\0000").unwrap().0, "0403:6001");

    let f = Folder::new("drive");
    fs::write(f.0.join("boot_out.txt"), "Adafruit CircuitPython 10.2.1 on 2026-05-13; Raspberry Pi Pico with rp2040\r\nBoard ID:raspberry_pi_pico\r\nUID:50AB\r\n").unwrap();
    let b = boards::from_drive(&f.0).unwrap();
    assert!(b.title.starts_with("Raspberry Pi Pico (") && b.uid == "50ab" && b.key == "circuit_50ab");
    assert_eq!(boards::parse("\u{1b}]0;x\\MP:{\"ev\":\"id\"}\r").unwrap()["ev"], "id");
    assert!(boards::parse("MP:{\"ev\":\"i").is_none());
}

#[test]
fn bilder_umwandeln() {
    for d in DisplayInfo::presets() {
        let mut p = Profile::new("x");
        p.source = Some(photo());
        picture::render(d.format(), &mut p);
        let bmp = p.bmp.as_ref().unwrap();
        let i = picture::decode(bmp).unwrap();
        assert!(picture::is_device_format(d.format(), bmp) && (i.w, i.h) == (d.width as usize, d.height as usize), "{}", d.name);
        if !d.format().mono {
            let mid = (i.h / 2 * i.w + i.w / 2) * 4;
            assert!(i.px[mid] > 235 && i.px[mid + 2] < 25, "Mitte ist gelb: {:?}", &i.px[mid..mid + 3]);
        }
    }
    let i = picture::Image { w: 2, h: 1, px: vec![1, 1, 1, 255, 2, 2, 2, 255] }.rotated();
    assert_eq!((i.w, i.h, i.px[0], i.px[4]), (1, 2, 1, 2));
}

fn sample() -> (Profile, Hardware) {
    let mut oled = DisplayInfo::presets().remove(3);
    oled.pins = [("sda", "IO8"), ("scl", "IO9")].map(|(k, v)| (k.to_string(), v.to_string())).into();
    oled.address = 0x3D;
    oled.flip = true;
    let hw = Hardware { keys: ["IO1", "IO2", "IO3"].map(String::from).to_vec(), switch: -1, encoders: vec![EncoderPins { a: "IO4".into(), b: "IO5".into() }], display: Some(oled) };
    let mut p = Profile::new("Füße");
    p.fit(&hw);
    p.source = Some(photo());
    picture::render(hw.display.as_ref().unwrap().format(), &mut p);
    let step = |kind| Step::new(kind);
    p.actions[0] = KeyAction { label: "Gruß".into(), mode: Mode::Macro, steps: vec![
        Step { mods: 8, code: 21, ..step(StepKind::Keys) }, Step { ms: 300, ..step(StepKind::Delay) },
        Step { text: "ab\n".into(), ..step(StepKind::Text) }, Step { media: 205, ..step(StepKind::Media) },
    ] };
    p.actions[1] = KeyAction::hold(104);
    p.actions[2].set_mode(Mode::Profile);
    for (i, code) in [234, 233].into_iter().enumerate() { p.turns[i].set_mode(Mode::Media); p.turns[i].steps[0].media = code; }
    (p, hw)
}

#[test]
fn speichern_und_laden() {
    let (p, mut hw) = sample();
    assert_eq!(hw.problem(), None);
    hw.keys[2] = "IO8".into();
    assert_eq!(hw.problem().unwrap(), "Pin IO8 ist doppelt vergeben: Taste 3 und Display SDA.");
    hw.keys[2] = "IO3".into();

    let f = Folder::board("save");
    let (_, h, ready) = device::load(&f.0).unwrap();
    assert!(!ready && h.slots() == 0, "neues Board");
    fs::write(f.0.join("code.py"), "print(\"fremd\")").unwrap();
    let old = f.0.join("macropad");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("0123abcd.bmp"), "alt").unwrap();
    fs::write(old.join("urlaub99.bmp"), "eigenes").unwrap();
    let mut list = vec![p.clone()];
    device::save(&f.0, &device::build(&mut list, &hw), &hw).unwrap();
    assert!(!old.join("0123abcd.bmp").exists() && old.join("urlaub99.bmp").exists(), "nur eigene Bilder aufräumen");
    let (r, h, ready) = device::load(&f.0).unwrap();
    assert!(ready);
    assert_eq!(h, hw);
    assert_eq!((&r[0].name, &r[0].actions, &r[0].turns, &r[0].bmp), (&p.name, &p.actions, &p.turns, &p.bmp));
    assert!(fs::read_to_string(f.0.join("code_alt.py")).unwrap().contains("fremd"));

    fs::remove_file(f.0.join("lib/adafruit_st7789.mpy")).unwrap();
    assert_eq!(device::missing_libraries(&f.0, &Hardware::pico_pad()), ["adafruit_st7789"]);
    assert!(device::save(&f.0, &[], &Hardware::pico_pad()).unwrap_err().contains("adafruit_st7789"));
}

#[test]
fn alte_konfigurationen_und_beispiele() {
    let f = Folder::board("old");
    let config = f.0.join("config.json");
    fs::write(&config, r#"{"version":1,"rotation":90,"profiles":[{"name":"Alt","image":"","keys":[{"mode":"keys","steps":[{"t":"keys","codes":[104]}]}]}]}"#).unwrap();
    let (r, h, _) = device::load(&f.0).unwrap();
    assert!(h.keys.len() == 6 && h.switch == 5 && h.display.unwrap().flip && r[0].actions[0].steps[0].code == 104);
    fs::write(&config, "{kaputt").unwrap();
    fs::copy(example("esp32-s3"), f.0.join("config.bak")).unwrap();
    assert!(device::load(&f.0).unwrap().2, "Sicherung wird benutzt");
    for name in ["esp32-s3", "raspberry-pi-pico"] {
        fs::copy(example(name), &config).unwrap();
        let (r, h, ready) = device::load(&f.0).unwrap();
        assert!(ready && h.problem().is_none() && h.slots() > 0 && !r.is_empty(), "{name}");
    }
}

#[test]
fn pad_mit_allererster_firmware() {
    let f = Folder::new("first");
    let backup = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("backup");
    if !backup.join("alpha.bmp").is_file() { return; } // nur auf dem Entwickler-PC vorhanden
    for n in ["alpha.bmp", "obs.bmp"] { fs::copy(backup.join(n), f.0.join(n)).unwrap(); }
    let (r, h, ready) = device::load(&f.0).unwrap();
    assert!(!ready && h == Hardware::pico_pad() && r[0].name == "Alpha" && r[1].actions[2].steps[0].code == 44);
    assert!(r.iter().all(|p| p.bmp.is_some()));
}

#[test]
fn arduino_befehle() {
    let (p, _) = sample();
    let hw = Hardware { keys: ["2", "3", "4"].map(String::from).to_vec(), switch: 2, encoders: vec![EncoderPins { a: "5".into(), b: "6".into() }], display: None };
    assert_eq!(arduino::hardware_command(&hw), "HW 3 2 3 4 1 5 6 2");
    // Profile, Aktionen | Makro: Taste, Pause, Text (3 Zeichen), Medien | F13 halten | Profil | leiser | lauter
    let want = "01050311000108150 42c0102030004000500 2803cd00 01020000680400000202 00ea00020200e900".replace(' ', "");
    assert_eq!(keys::hex(&arduino::blob(&[p], &hw)), want);
    let h = arduino::read_hardware(&json!({ "ev": "id", "switch": 2, "keys": [2, 3, 4], "encoders": [5, 6] }));
    assert_eq!(h, hw);
}

#[test]
fn tasten_und_text() {
    assert_eq!(keys::from_virtual_key(0x7C), 104); // F13
    assert_eq!(keys::from_virtual_key('A' as u32), 0x04);
    assert_eq!(keys::combo_name(keys::CTRL | keys::SHIFT, 0x68), "Strg + Umschalt + F13");
    assert!(keys::all().len() > 90);
    let (out, bad) = keys::compile("a\t😀");
    assert_eq!((out, bad), (vec![0, 4, 0, 0x2B], vec!["Emojis".to_string()]));
    let mut a = KeyAction::hold(5);
    a.set_mode(Mode::Macro);
    assert_eq!(a.steps[0].code, 5, "Aktion bleibt als erster Schritt");
    assert_eq!(a.summary(), "Makro (1)");
}

/// Die fertigen Pakete in boards/ müssen zur Firmware passen (boards\update.ps1).
#[test]
fn board_pakete_sind_aktuell() {
    fn files(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() { files(&p, base, out); } else { out.push((p.strip_prefix(base).unwrap().into(), fs::read(&p).unwrap())); }
        }
        out.sort();
    }
    let all = |dir: PathBuf| { let mut v = vec![]; files(&dir, &dir, &mut v); v };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for (firmware, folder, boards) in [
        ("circuitpython", "CIRCUITPY", &["raspberry-pi-pico", "esp32-s2-s3"][..]),
        ("arduino/MacroPad", "MacroPad", &["arduino-leonardo-micro", "arduino-uno-nano-mega", "esp32"][..]),
    ] {
        let want = all(root.join("firmware").join(firmware));
        for b in boards { assert!(all(root.join("boards").join(b).join(folder)) == want, "boards/{b} ist veraltet"); }
    }
    // Mit dem Paket fehlt der App keine Bibliothek, auch nicht für Displays.
    let pack = root.join("boards/raspberry-pi-pico/CIRCUITPY");
    assert!(device::missing_libraries(&pack, &Hardware::pico_pad()).is_empty());
}
