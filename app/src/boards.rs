//! Finds connected microcontrollers and talks to them over USB serial.
use crate::device;
use serde_json::Value;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegQueryValueExW, KEY_READ};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Circuit, // CIRCUITPY drive
    Arduino, // MacroPad sketch over serial
    Setup,   // board detected, but the basic software is still missing
}

#[derive(Clone, Debug)]
pub struct Board {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub root: PathBuf,
    pub port: String,
    pub uid: String,
    pub hint: &'static str,
    pub needs_dtr: bool,
}

const USE_CIRCUITPYTHON: &str = "CircuitPython is available for this board: download it from circuitpython.org/downloads and install it. After that, the CIRCUITPY drive appears.";
const S3_HINT: &str = "The ESP32-S3 works with CircuitPython (circuitpython.org/downloads). The ESP32-C3 cannot be a USB keyboard and is not supported.";
const UNSUPPORTED: &str = "This board is not supported yet.";

/// USB ID, name, needs DTR, hint. Converter chips are used in many boards;
/// the MacroPad sketch later reports which one it is exactly.
const KNOWN: &[(&str, &str, bool, &str)] = &[
    ("2341:0043", "Arduino Uno", false, ""), ("2341:0001", "Arduino Uno", false, ""),
    ("2341:0243", "Arduino Uno", false, ""), ("2A03:0043", "Arduino Uno", false, ""),
    ("2341:0010", "Arduino Mega", false, ""), ("2341:0042", "Arduino Mega", false, ""), ("2A03:0042", "Arduino Mega", false, ""),
    ("2341:8036", "Arduino Leonardo / Pro Micro", true, ""), ("2341:0036", "Arduino Leonardo / Pro Micro", true, ""),
    ("2A03:8036", "Arduino Leonardo / Pro Micro", true, ""),
    ("2341:8037", "Arduino Micro", true, ""), ("2341:0037", "Arduino Micro", true, ""),
    ("1B4F:9205", "SparkFun Pro Micro", true, ""), ("1B4F:9206", "SparkFun Pro Micro", true, ""),
    ("1A86:7523", "Arduino Nano / Uno or ESP32 (CH340)", false, ""), ("1A86:55D4", "ESP32 (CH9102)", false, ""),
    ("10C4:EA60", "ESP32 (CP210x)", false, ""), ("0403:6001", "Arduino Nano (FTDI)", false, ""),
    ("303A:1001", "ESP32-S3 / ESP32-C3", false, S3_HINT),
    ("2341:0070", "Arduino Nano ESP32", false, USE_CIRCUITPYTHON), ("2341:005E", "Arduino Nano RP2040 Connect", false, USE_CIRCUITPYTHON),
    ("2E8A:0005", "Raspberry Pi Pico with MicroPython", false, USE_CIRCUITPYTHON), ("2E8A:000A", "Raspberry Pi Pico", false, USE_CIRCUITPYTHON),
    ("2341:0069", "Arduino Uno R4", false, UNSUPPORTED), ("2341:1002", "Arduino Uno R4 WiFi", false, UNSUPPORTED),
    ("2341:0058", "Arduino Nano Every", false, UNSUPPORTED),
];

struct PortInfo { port: String, id: String, instance: String }

fn from_wide(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// "USB\VID_2341&PID_0043\7573…" -> ("2341:0043", "7573…"). FTDI separates with "+".
pub fn usb_id(instance_id: &str) -> Option<(String, String)> {
    let upper = instance_id.to_uppercase();
    let hex4 = |tag: &str| {
        let v = upper.split(tag).nth(1)?.get(..4)?;
        v.bytes().all(|c| c.is_ascii_hexdigit()).then(|| v.to_string())
    };
    Some((format!("{}:{}", hex4("VID_")?, hex4("PID_")?), instance_id.rsplit('\\').next()?.into()))
}

fn ports() -> Vec<PortInfo> {
    const PORTS: GUID = GUID::from_u128(0x4d36e978_e325_11ce_bfc1_08002be10318);
    let mut found = vec![];
    unsafe {
        let set = SetupDiGetClassDevsW(&PORTS, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT);
        if set as isize == -1 { return found; }
        let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
        info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        let mut i = 0;
        while SetupDiEnumDeviceInfo(set, i, &mut info) != 0 {
            i += 1;
            let mut id = [0u16; 400];
            if SetupDiGetDeviceInstanceIdW(set, &info, id.as_mut_ptr(), 400, std::ptr::null_mut()) == 0 { continue; }
            let key = SetupDiOpenDevRegKey(set, &info, DICS_FLAG_GLOBAL, 0, DIREG_DEV, KEY_READ);
            if key as isize == -1 { continue; }
            let mut name = [0u16; 64];
            let mut size = 126u32;
            let ok = RegQueryValueExW(key, wide("PortName").as_ptr(), std::ptr::null(), std::ptr::null_mut(), name.as_mut_ptr().cast(), &mut size) == 0;
            RegCloseKey(key);
            let port = from_wide(&name);
            if !ok || !port.starts_with("COM") { continue; }
            if let Some((id, instance)) = usb_id(&from_wide(&id)) { found.push(PortInfo { port, id, instance }); }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    found
}

pub fn identify(id: &str, port: &str, instance: &str) -> Option<Board> {
    let k = KNOWN.iter().find(|k| k.0 == id)?;
    Some(Board {
        kind: if k.3.is_empty() { Kind::Arduino } else { Kind::Setup },
        // Also the file name of the saved settings, so do not change it.
        key: format!("{id}_{instance}").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(),
        title: format!("{} ({port})", k.1), root: PathBuf::new(), port: port.into(), uid: String::new(), hint: k.3, needs_dtr: k.2,
    })
}

fn drive_name(root: &Path) -> String { root.to_string_lossy().trim_end_matches('\\').into() }

pub fn from_drive(root: &Path) -> io::Result<Board> {
    let info = String::from_utf8_lossy(&std::fs::read(root.join("boot_out.txt"))?).into_owned();
    let name = info.split_once("; ").and_then(|p| p.1.split_once(" with ")).map_or("CircuitPython board", |p| p.0);
    let uid = info.split_once("UID:").and_then(|p| p.1.split_whitespace().next()).unwrap_or("").to_lowercase();
    let key = if uid.is_empty() { root.to_string_lossy().into_owned() } else { uid.clone() };
    Ok(Board {
        kind: Kind::Circuit, key: format!("circuit_{key}"), title: format!("{name} ({})", drive_name(root)),
        root: root.into(), port: String::new(), uid, hint: "", needs_dtr: false,
    })
}

pub fn find() -> Vec<Board> {
    let mut list = vec![];
    let mask = unsafe { GetLogicalDrives() };
    for i in (0..26u8).filter(|i| mask & (1 << i) != 0) {
        let name = format!("{}:\\", (b'A' + i) as char);
        let (path, root) = (wide(&name), PathBuf::from(&name));
        let mut label = [0u16; 64];
        let ready = unsafe {
            GetDriveTypeW(path.as_ptr()) == 2 // removable drive
                && GetVolumeInformationW(path.as_ptr(), label.as_mut_ptr(), 64, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) != 0
        };
        if !ready { continue; }
        let label = from_wide(&label);
        if root.join("boot_out.txt").is_file() {
            list.extend(from_drive(&root));
        } else if label == "RPI-RP2" || label == "RP2350" || label.ends_with("BOOT") && root.join("INFO_UF2.TXT").is_file() {
            list.push(Board {
                kind: Kind::Setup, key: format!("boot_{name}"), title: format!("Board in boot mode ({})", drive_name(&root)),
                root, port: String::new(), uid: String::new(), hint: USE_CIRCUITPYTHON, needs_dtr: false,
            });
        }
    }
    list.extend(ports().iter().filter_map(|p| identify(&p.id, &p.port, &p.instance)));
    list
}

/// Find the console of a CIRCUITPY board: the serial number decides.
/// None: no port answers, so the MacroPad firmware is missing.
pub fn open_console(uid: &str) -> Option<SerialLink> {
    for p in ports().iter().filter(|p| KNOWN.iter().all(|k| k.0 != p.id)) {
        let Ok(link) = SerialLink::open(&p.port, true) else { continue };
        if let Some(id) = link.ask("MP?", "id", 2500) {
            if uid.is_empty() || device::text(&id, "uid", "") == uid { return Some(link); }
        }
    }
    None
}

fn read_only(root: &Path) -> bool {
    const READ_ONLY_VOLUME: u32 = 0x80000;
    let (path, mut flags) = (wide(&root.to_string_lossy()), 0u32);
    let ok = unsafe { GetVolumeInformationW(path.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), &mut flags, std::ptr::null_mut(), 0) };
    ok != 0 && flags & READ_ONLY_VOLUME != 0
}

/// If the PC restarts while USB keeps the board powered, CircuitPython 10 stays
/// write-protected until the board restarts too. So restart it, then return the
/// drive, whose letter may have changed.
pub fn writable_root(b: &Board) -> Result<PathBuf, String> {
    if !read_only(&b.root) { return Ok(b.root.clone()); }
    const HELP: &str = "The board is write-protected. Unplug it, plug it back in and save again. Your changes stay in the app.";
    let link = open_console(&b.uid).ok_or(HELP)?;
    let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
    // Stop the firmware, then restart from the Python prompt.
    let _ = link.send("\x03\x03");
    pause(700);
    let _ = link.send("\r\x03\rimport microcontroller; microcontroller.reset()\r"); // the port disappears here
    pause(700);
    drop(link);
    for _ in 0..40 {
        pause(500);
        let back = find().into_iter().find(|f| f.key == b.key || !b.uid.is_empty() && f.uid == b.uid);
        if let Some(f) = back.filter(|f| !read_only(&f.root)) { return Ok(f.root); }
    }
    Err(HELP.into())
}

pub type Listener = Box<dyn Fn(Value) + Send>;

#[derive(Default)]
struct Shared { inbox: Mutex<Vec<Value>>, arrived: Condvar, closed: AtomicBool, listener: Mutex<Option<Listener>> }

/// Line-based connection. Messages from the board start with "MP:" + JSON.
pub struct SerialLink { port: Mutex<Box<dyn serialport::SerialPort>>, shared: Arc<Shared>, reader: Option<JoinHandle<()>> }

impl SerialLink {
    pub fn open(name: &str, dtr: bool) -> io::Result<Self> {
        // Without DTR/RTS, Uno and ESP32 do not restart on connect.
        let mut port = serialport::new(name, 115200).timeout(Duration::from_millis(50)).dtr_on_open(dtr).open()?;
        port.write_request_to_send(dtr)?;
        let mut input = port.try_clone()?;
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        let reader = std::thread::spawn(move || {
            let (mut pending, mut buffer) = (Vec::new(), [0u8; 4096]);
            while !s.closed.load(Ordering::Relaxed) {
                match input.read(&mut buffer) {
                    Ok(n) => pending.extend_from_slice(&buffer[..n]),
                    Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => continue,
                    Err(_) => break, // unplugged
                }
                while let Some(end) = pending.iter().position(|c| *c == b'\n') {
                    let line: Vec<u8> = pending.drain(..=end).collect();
                    let Some(m) = parse(&String::from_utf8_lossy(&line)) else { continue };
                    {
                        let mut inbox = s.inbox.lock().unwrap();
                        inbox.push(m.clone());
                        if inbox.len() > 50 { inbox.remove(0); }
                    }
                    s.arrived.notify_all();
                    if let Some(l) = &*s.listener.lock().unwrap() { l(m); }
                }
                if pending.len() > 65536 { pending.clear(); }
            }
            s.closed.store(true, Ordering::Relaxed);
            s.arrived.notify_all();
        });
        Ok(SerialLink { port: Mutex::new(port), shared, reader: Some(reader) })
    }

    pub fn closed(&self) -> bool { self.shared.closed.load(Ordering::Relaxed) }
    pub fn listen(&self, l: Option<Listener>) { *self.shared.listener.lock().unwrap() = l; }

    pub fn send(&self, line: &str) -> io::Result<()> {
        let data = format!("{line}\n").into_bytes();
        let (mut port, mut at, until) = (self.port.lock().unwrap(), 0, Instant::now() + Duration::from_secs(2));
        while at < data.len() {
            match port.write(&data[at..]) {
                Ok(n) => at += n,
                Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
                Err(e) => return Err(e),
            }
            if at < data.len() && Instant::now() > until { return Err(io::ErrorKind::TimedOut.into()); }
        }
        Ok(())
    }

    /// Send a command and wait for the answer; None if there is none.
    pub fn ask(&self, line: &str, answer: &str, ms: u64) -> Option<Value> {
        self.shared.inbox.lock().unwrap().clear();
        self.send(line).ok()?;
        let until = Instant::now() + Duration::from_millis(ms);
        let mut inbox = self.shared.inbox.lock().unwrap();
        loop {
            if let Some(hit) = inbox.iter().find(|m| m["ev"] == answer || m["ev"] == "error") { return (hit["ev"] == answer).then(|| hit.clone()); }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.closed() { return None; }
            inbox = self.shared.arrived.wait_timeout(inbox, left).unwrap().0;
        }
    }
}

impl Drop for SerialLink {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        if let Some(r) = self.reader.take() { let _ = r.join(); } // only then is the port free
    }
}

pub fn parse(line: &str) -> Option<Value> {
    let at = line.find("MP:{")?;
    serde_json::from_str(line[at + 3..].trim()).ok() // garbled line: None
}
