//! Start with Windows: HKCU's Run key (for this user, no admin rights).
use std::path::Path;
use windows::{Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*}, core::{HSTRING, PCWSTR, w}};
/// A copy to try has a name of its own.
pub fn name() -> &'static str { if crate::ui::window::beside() { "TuckTry" } else { "Tuck" } }
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager and Windows' settings note what the user switched off.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Autostart { Off, On, /** on, but the user switched it off in Task Manager or Windows' settings: only they can turn it back on there */ Blocked }
/// `name`: `name()`.
pub fn read(name: &str) -> Autostart { unsafe {
    let name = HSTRING::from(name);
    if RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_REG_SZ, None, None, None).is_err() { return Autostart::Off; }
    let mut b = [0u8; 64];
    let mut n = b.len() as u32;
    let said = RegGetValueW(HKEY_CURRENT_USER, APPROVED, &name, RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)).is_ok();
    if said && n > 0 && b[0] & 1 == 1 { Autostart::Blocked } else { Autostart::On }
} }
/// Quick; false: Windows refused.
pub fn set(name: &str, exe: &Path, on: bool) -> bool { unsafe {
    let name = HSTRING::from(name);
    if !on { let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name); return r.is_ok() || r == ERROR_FILE_NOT_FOUND; }
    let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
    RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32).is_ok()
} }
