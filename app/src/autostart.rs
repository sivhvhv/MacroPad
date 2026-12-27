//! Start together with Windows, minimized, and never run twice.
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};

/// Command line option for a start in the background.
pub const BACKGROUND: &str = "--background";
const NAME: &str = "MacroPad";
// Tests must not change the real autostart.
const ROOT: &str = if cfg!(test) { r"Software\MacroPadTest" } else { r"Software\Microsoft\Windows\CurrentVersion" };

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn run_key() -> Vec<u16> { wide(&format!(r"{ROOT}\Run")) }
/// Windows notes here what was switched off in Task Manager.
fn approved_key() -> Vec<u16> { wide(&format!(r"{ROOT}\Explorer\StartupApproved\Run")) }

fn command() -> std::io::Result<String> { Ok(format!("\"{}\" {BACKGROUND}", std::env::current_exe()?.display())) }

fn read(key: &[u16], kind: u32) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 2048];
    let mut size = data.len() as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), wide(NAME).as_ptr(), kind, null_mut(), data.as_mut_ptr().cast(), &mut size) };
    (r == 0).then(|| { data.truncate(size as usize); data })
}

/// Only true for this very file: after moving the app, the switch shows "off".
pub fn enabled() -> bool {
    let Ok(cmd) = command() else { return false };
    let expected: Vec<u8> = wide(&cmd).iter().flat_map(|c| c.to_le_bytes()).collect();
    let blocked = read(&approved_key(), RRF_RT_REG_BINARY).is_some_and(|d| d.first().is_some_and(|b| b & 1 == 1));
    !blocked && read(&run_key(), RRF_RT_REG_SZ) == Some(expected)
}

pub fn set(on: bool) -> std::io::Result<()> {
    let check = |r: u32| if r == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r as i32)) };
    let name = wide(NAME);
    unsafe {
        if on {
            let cmd = wide(&command()?);
            check(RegSetKeyValueW(HKEY_CURRENT_USER, run_key().as_ptr(), name.as_ptr(), REG_SZ, cmd.as_ptr().cast(), cmd.len() as u32 * 2))?;
            RegDeleteKeyValueW(HKEY_CURRENT_USER, approved_key().as_ptr(), name.as_ptr()); // usually does not exist
            Ok(())
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, run_key().as_ptr(), name.as_ptr()) { 2 => Ok(()), r => check(r) } // 2: was not there
        }
    }
}

/// Two running apps would compete for the USB port. True if one is already
/// running; its window then comes to the front unless `quiet`.
pub fn already_running(quiet: bool) -> bool {
    let (class, title) = (wide("Window Class"), wide("MacroPad")); // class name used by winit
    unsafe {
        let window = FindWindowW(class.as_ptr(), title.as_ptr());
        if window.is_null() { return false; }
        if !quiet {
            if IsIconic(window) != 0 { ShowWindow(window, SW_RESTORE); }
            SetForegroundWindow(window);
        }
    }
    true
}

#[test]
fn autostart_on_and_off() {
    set(false).unwrap();
    assert!(!enabled());
    set(true).unwrap();
    assert!(enabled());
    // Switched off in Task Manager; switching on in the app wins again.
    let off = [3u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, approved_key().as_ptr(), wide(NAME).as_ptr(), REG_BINARY, off.as_ptr().cast(), 12) };
    assert!(!enabled());
    set(true).unwrap();
    assert!(enabled());
    set(false).unwrap();
    assert!(!enabled());
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(ROOT).as_ptr()) };
}
