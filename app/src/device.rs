//! Reading and writing the CIRCUITPY drive (config.json, images, firmware).
use crate::keys;
use crate::model::*;
use crate::picture::{self, Format};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

const IMAGE_DIR: &str = "macropad";
const CODE: &[u8] = include_bytes!("../../firmware/circuitpython/code.py");
const SCAN: &[u8] = include_bytes!("../../firmware/circuitpython/macropad_scan.py");
pub const SKETCH: &[u8] = include_bytes!("../../firmware/arduino/MacroPad/MacroPad.ino");

pub struct DeviceFile { pub path: String, pub data: Vec<u8> }

// ---------------------------------------------------------- Reading JSON

pub fn int(v: &Value, key: &str, fallback: i64) -> i64 {
    match &v[key] {
        Value::Number(n) => n.as_i64().or(n.as_f64().map(|f| f as i64)).unwrap_or(fallback),
        Value::Bool(b) => *b as i64,
        Value::String(s) => s.parse().unwrap_or(fallback),
        _ => fallback,
    }
}
pub fn text(v: &Value, key: &str, fallback: &str) -> String { scalar(&v[key]).unwrap_or(fallback.into()) }
fn scalar(v: &Value) -> Option<String> {
    match v { Value::String(s) => Some(s.clone()), Value::Number(n) => Some(n.to_string()), _ => None }
}
pub fn items<'a>(v: &'a Value, key: &str) -> &'a [Value] { v[key].as_array().map_or(&[], |a| a) }
pub fn strings(v: &Value, key: &str) -> Vec<String> { items(v, key).iter().filter_map(scalar).collect() }

// --------------------------------------------------------------- Loading

fn blank() -> Vec<Profile> { vec![Profile::new("Profile 1")] }

/// Profiles, hardware and whether the board is already set up.
pub fn load(root: &Path) -> io::Result<(Vec<Profile>, Hardware, bool)> {
    for name in ["config.json", "config.bak"] {
        let path = root.join(name);
        if !path.is_file() { continue; }
        // A read error means the drive is gone. That must not count as empty.
        if let Some((list, hw)) = parse(root, &fs::read(path)?)? { if !list.is_empty() { return Ok((list, hw, true)); } }
    }
    let (alpha, obs) = (root.join("alpha.bmp"), root.join("obs.bmp"));
    if !alpha.is_file() || !obs.is_file() { return Ok((blank(), Hardware::default(), false)); }

    // Pad with the very first firmware: fixed keys and two images.
    let hw = Hardware::pico_pad();
    let make = |name: &str, codes: [u32; 5], image: &Path| -> io::Result<Profile> {
        let mut p = Profile::new(name);
        p.actions = codes.map(KeyAction::hold).to_vec();
        load_image(&mut p, image, Format::default(), true)?;
        Ok(p)
    };
    let list = vec![make("Alpha", [104, 105, 106, 107, 108], &alpha)?, make("OBS", [109, 110, 44, 112, 113], &obs)?];
    Ok((list, hw, false))
}

/// Settings for boards without a drive are stored on the PC.
pub fn load_local(file: &Path) -> io::Result<Vec<Profile>> {
    if !file.is_file() { return Ok(blank()); }
    let found = parse(file.parent().unwrap_or(file), &fs::read(file)?)?;
    Ok(found.map(|f| f.0).filter(|l| !l.is_empty()).unwrap_or_else(blank))
}

/// upside_down: images for the old firmware are stored rotated by 180°.
fn load_image(p: &mut Profile, path: &Path, f: Format, upside_down: bool) -> io::Result<()> {
    if !path.is_file() { return Ok(()); }
    let data = fs::read(path)?;
    let Some(img) = picture::decode(&data) else { return Ok(()) }; // broken image
    p.source = Some(Arc::new(if upside_down { img.rotated().rotated() } else { img }));
    if !upside_down && picture::is_device_format(f, &data) { p.set_bmp(Some(data)); } else { picture::render(f, p); }
    Ok(())
}

/// None: the file is not a valid configuration.
fn parse(root: &Path, data: &[u8]) -> io::Result<Option<(Vec<Profile>, Hardware)>> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let Ok(top) = serde_json::from_slice::<Value>(data) else { return Ok(None) };
    if !top["profiles"].is_array() { return Ok(None); }
    let hw = if top["hardware"].is_object() { parse_hardware(&top["hardware"]) } else {
        let mut hw = Hardware::pico_pad(); // configuration of firmware 1
        if let Some(d) = &mut hw.display { d.flip = int(&top, "rotation", 270) == 90; }
        hw
    };
    let f = hw.display.as_ref().map_or(Format::default(), |d| d.format());
    let mut list = vec![];
    for jp in items(&top, "profiles") {
        let mut p = Profile::new(&text(jp, "name", "Profile"));
        let img = text(jp, "image", "");
        if !img.is_empty() { load_image(&mut p, &root.join(img.trim_start_matches('/')), f, false)?; }
        p.actions = items(jp, "keys").iter().map(parse_action).collect();
        p.turns = items(jp, "turns").iter().filter_map(Value::as_array).flatten().map(parse_action).collect();
        list.push(p);
    }
    Ok(Some((list, hw)))
}

fn parse_action(j: &Value) -> KeyAction {
    let steps = items(j, "steps").iter().filter_map(|js| {
        let mut s = Step::new(StepKind::parse(js["t"].as_str()?)?);
        match s.kind {
            StepKind::Text => s.text = text(js, "text", ""),
            StepKind::Media => s.media = int(js, "code", 0xCD) as u32,
            StepKind::Delay => s.ms = int(js, "ms", 200).clamp(0, 99999) as u32,
            StepKind::Keys => for c in items(js, "codes").iter().filter_map(Value::as_u64) {
                if (0xE0..=0xE7).contains(&c) { s.mods |= 1 << (c - 0xE0); } else { s.code = c as u32; }
            },
        }
        Some(s)
    }).collect();
    KeyAction { label: text(j, "label", ""), mode: Mode::parse(&text(j, "mode", "none")), steps }
}

fn parse_hardware(j: &Value) -> Hardware {
    let encoders = items(j, "encoders").iter().map(|e| EncoderPins { a: text(e, "a", ""), b: text(e, "b", "") }).collect();
    let d = &j["display"];
    let display = d.is_object().then(|| {
        let (kind, w, h) = (text(d, "type", ""), int(d, "width", 0).max(1) as u32, int(d, "height", 0).max(1) as u32);
        let mut i = DisplayInfo::presets().into_iter().find(|p| p.kind == kind && p.width == w && p.height == h).unwrap_or_else(|| DisplayInfo::builtin(w, h));
        i.kind = kind;
        i.row_start = int(d, "rowstart", i.row_start);
        i.col_start = int(d, "colstart", i.col_start);
        i.rotation = int(d, "rotation", i.rotation);
        i.address = int(d, "address", 0x3C);
        i.flip = int(d, "flip", 0) != 0;
        for (k, v) in d["pins"].as_object().into_iter().flatten() { if let Some(v) = scalar(v) { i.pins.insert(k.clone(), v); } }
        i
    });
    Hardware { keys: strings(j, "keys"), switch: int(j, "switch", -1) as i32, encoders, display }
}

// ---------------------------------------------------------------- Saving

fn action_json(a: &KeyAction) -> Value {
    let steps: Vec<Value> = a.steps.iter().filter(|s| a.mode != Mode::None && !s.is_empty()).map(|s| match s.kind {
        StepKind::Text => json!({ "t": "text", "text": s.text, "seq": keys::hex(&keys::compile(&s.text).0) }),
        StepKind::Media => json!({ "t": "media", "code": s.media }),
        StepKind::Delay => json!({ "t": "delay", "ms": s.ms }),
        StepKind::Keys => {
            let mut codes: Vec<u32> = (0..8).filter(|b| s.mods & (1 << b) != 0).map(|b| 0xE0 + b).collect();
            if s.code != 0 { codes.push(s.code); }
            json!({ "t": "keys", "codes": codes })
        }
    }).collect();
    json!({ "label": a.label, "mode": a.mode.id(), "steps": steps })
}

fn hardware_json(hw: &Hardware) -> Value {
    let display = hw.display.as_ref().map(|d| {
        let pins: serde_json::Map<_, _> = d.pins.iter().filter(|p| !p.1.is_empty()).map(|(k, v)| (k.clone(), json!(v))).collect();
        json!({ "type": d.kind, "width": d.width, "height": d.height, "rowstart": d.row_start, "colstart": d.col_start,
            "rotation": d.rotation, "flip": d.flip, "address": d.address, "pins": pins })
    });
    let encoders: Vec<Value> = hw.encoders.iter().map(|e| json!({ "a": e.a, "b": e.b })).collect();
    json!({ "keys": hw.keys, "switch": hw.switch, "encoders": encoders, "display": display })
}

/// Everything that belongs on the drive, in the order it is written.
pub fn build(profiles: &mut [Profile], hw: &Hardware) -> Vec<DeviceFile> {
    let mut files = firmware_files();
    let mut list = vec![];
    for p in profiles {
        p.fit(hw);
        let mut image = String::new();
        if let (Some(bmp), Some(_)) = (&p.bmp, &hw.display) {
            let path = format!("{IMAGE_DIR}/{}.bmp", keys::hex(&md5::compute(bmp)[..4]));
            image = format!("/{path}");
            if files.iter().all(|f| f.path != path) { files.push(DeviceFile { path, data: bmp.clone() }); }
        }
        let keys: Vec<Value> = p.actions.iter().take(hw.keys.len()).map(action_json).collect();
        let turns: Vec<Value> = p.turns.chunks_exact(2).take(hw.encoders.len()).map(|t| json!([action_json(&t[0]), action_json(&t[1])])).collect();
        list.push(json!({ "name": p.name, "image": image, "keys": keys, "turns": turns }));
    }
    let top = json!({ "version": 2, "hardware": hardware_json(hw), "profiles": list });
    files.push(DeviceFile { path: "config.json".into(), data: top.to_string().into_bytes() });
    files
}

fn firmware_files() -> Vec<DeviceFile> {
    vec![DeviceFile { path: "macropad_scan.py".into(), data: SCAN.into() }, DeviceFile { path: "code.py".into(), data: CODE.into() }]
}

pub fn save_local(file: &Path, config: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() { fs::create_dir_all(dir)?; }
    write(file, config)
}

fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all() // really onto the board, not just into the cache
}

pub fn missing_libraries(root: &Path, hw: &Hardware) -> Vec<&'static str> {
    let mut need = vec!["adafruit_hid"];
    if let Some(d) = &hw.display {
        need.extend(["adafruit_imageload", "adafruit_display_text"]);
        if d.kind == "st7789" { need.push("adafruit_st7789"); }
    }
    let lib = root.join("lib");
    need.retain(|n| !lib.join(n).is_dir() && !lib.join(format!("{n}.mpy")).is_file() && !lib.join(format!("{n}.py")).is_file());
    need
}

pub fn save(root: &Path, files: &[DeviceFile], hw: &Hardware) -> Result<(), String> {
    let missing = missing_libraries(root, hw);
    if !missing.is_empty() {
        return Err(format!("The board is missing libraries in the “lib” folder:\n{}\n\nYou can find them in the “Bundle” on circuitpython.org/libraries.", missing.join("\n")));
    }
    install(root, files).map_err(|e| e.to_string())
}

pub fn install_firmware(root: &Path) -> Result<(), String> {
    if !missing_libraries(root, &Hardware::default()).is_empty() {
        return Err("The board is missing the library “lib/adafruit_hid”. You can find it in the “Bundle” on circuitpython.org/libraries.".into());
    }
    install(root, &firmware_files()).map_err(|e| e.to_string())
}

fn free_space(root: &Path) -> u64 {
    let path: Vec<u16> = root.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    if ok == 0 { 0 } else { free }
}

fn install(root: &Path, files: &[DeviceFile]) -> io::Result<()> {
    let (dir, config, bak) = (root.join(IMAGE_DIR), root.join("config.json"), root.join("config.bak"));
    fs::create_dir_all(&dir)?;
    let todo: Vec<&DeviceFile> = files.iter().filter(|f| fs::read(root.join(&f.path)).map_or(true, |d| d != f.data)).collect();
    if todo.iter().map(|f| f.data.len() as u64).sum::<u64>() + 20000 > free_space(root) {
        return Err(io::Error::other("Not enough free space on the board. Remove a profile or files you do not need."));
    }

    // Back up someone else's code.py once before the firmware replaces it.
    let (code, old) = (root.join("code.py"), root.join("code_old.py"));
    if code.is_file() && !old.is_file() {
        let data = fs::read(&code)?;
        let start = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data);
        // The German header comes from firmware written by earlier versions.
        if ![&b"# MacroPad firmware"[..], b"# MacroPad-Firmware"].iter().any(|h| start.starts_with(h)) { write(&old, &data)?; }
    }
    for f in todo {
        if f.path == "config.json" && config.is_file() { write(&bak, &fs::read(&config)?)?; }
        write(&root.join(&f.path), &f.data)?;
    }

    if files.iter().all(|f| f.path != "config.json") { return Ok(()); }
    // Only clean up our own images that neither config.json nor config.bak needs.
    let backup = if bak.is_file() { String::from_utf8_lossy(&fs::read(&bak)?).into_owned() } else { String::new() };
    for entry in fs::read_dir(&dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let own = name.strip_suffix(".bmp").is_some_and(|n| n.len() == 8 && n.bytes().all(|c| c.is_ascii_hexdigit()));
        if own && !backup.contains(&name) && files.iter().all(|f| f.path != format!("{IMAGE_DIR}/{name}")) { fs::remove_file(dir.join(&name))?; }
    }
    Ok(())
}
