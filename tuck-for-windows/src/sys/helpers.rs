//! Small things the sound services share: quiet logging, processes and the names people know programs by.
use std::sync::Mutex;
use windows::{core::{PCWSTR, PWSTR, w}, Win32::{
    Foundation::{CloseHandle, HANDLE},
    Storage::{FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW}, Packaging::Appx::GetPackageFamilyName},
    System::{Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW}},
}};

/// Says `what` once per run, with the error's code only: never a title, a path or anything of the user's.
pub fn log_once(what: &'static str, e: &windows::core::Error) { log(what, format_args!("{:#010x}", e.code().0)) }
pub fn log(what: &'static str, detail: std::fmt::Arguments) {
    static SAID: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|p| p.into_inner());
    if said.contains(&what) { return }
    said.push(what);
    crate::note!("{what}: {detail}");
}

/// A handle closed when dropped.
pub struct Handle(pub HANDLE);
impl Drop for Handle { fn drop(&mut self) { if !self.0.is_invalid() { unsafe { let _ = CloseHandle(self.0); } } } }
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

fn open(pid: u32) -> Option<Handle> { unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(Handle) } }

/// The full path of a running program.
pub fn path_of(pid: u32) -> Option<String> {
    let h = open(pid)?;
    let mut b = vec![0u16; 1024];
    let mut n = b.len() as u32;
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?; }
    Some(String::from_utf16_lossy(b.get(..n as usize)?))
}

/// A Store app's package family.
pub fn family_of(pid: u32) -> Option<String> {
    let h = open(pid)?;
    let mut b = [0u16; 256];
    let mut n = b.len() as u32;
    if unsafe { GetPackageFamilyName(h.0, &mut n, Some(PWSTR(b.as_mut_ptr()))) }.0 != 0 { return None }
    Some(String::from_utf16_lossy(b.get(..(n as usize).saturating_sub(1))?))
}

/// Every running process: its id and exe name.
pub fn processes() -> Vec<(u32, String)> { family_tree().into_iter().map(|p| (p.0, p.2)).collect() }

/// Every running process: its id, the one that started it, and its exe name.
pub fn family_tree() -> Vec<(u32, u32, String)> { unsafe {
    let mut out = vec![];
    let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
    let s = Handle(s);
    let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = Process32FirstW(s.0, &mut e).is_ok();
    while more { out.push((e.th32ProcessID, e.th32ParentProcessID, from_wide(&e.szExeFile))); more = Process32NextW(s.0, &mut e).is_ok(); }
    out
} }

/// An app made of a web page (WhatsApp) sounds through Microsoft's browser part: the program that owns it.
pub fn web_host(pid: u32, tree: &[(u32, u32, String)]) -> Option<u32> {
    let mut at = pid;
    for _ in 0..8 {
        let parent = tree.iter().find(|p| p.0 == at)?.1;
        let p = tree.iter().find(|p| p.0 == parent && p.0 != at)?;
        if !p.2.eq_ignore_ascii_case(WEB_PART) { return Some(p.0) }
        at = parent;
    }
    None
}
pub const WEB_PART: &str = "msedgewebview2.exe";

pub fn from_wide(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// "chrome.exe" of a path, as the file spells it.
pub fn file_name(path: &str) -> &str { path.rsplit(['\\', '/']).next().unwrap_or(path) }
/// Without ".exe", first letter large: the name when a program tells no better one.
pub fn plain_name(exe: &str) -> String {
    let n = if exe.to_lowercase().ends_with(".exe") { &exe[..exe.len() - 4] } else { exe };
    let mut c = n.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// What the program calls itself ("Google Chrome"), else its file name.
pub fn program_name(path: &str) -> String {
    description(path).map(|d| d.trim().to_string()).filter(|d| !d.is_empty() && d.chars().count() <= 40)
        .unwrap_or_else(|| plain_name(file_name(path)))
}

fn description(path: &str) -> Option<String> { unsafe {
    let p = wide(path);
    let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
    if n == 0 { return None }
    let mut block = vec![0u32; n as usize / 4 + 1];   // u32: the block is read as aligned data
    GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, block.as_mut_ptr() as _).ok()?;
    let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
    if !VerQueryValueW(block.as_ptr() as _, w!(r"\VarFileInfo\Translation"), &mut at, &mut len).as_bool() || len < 4 || at.is_null() { return None }
    let t = std::slice::from_raw_parts(at as *const u16, 2);
    let key = wide(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
    if !VerQueryValueW(block.as_ptr() as _, PCWSTR(key.as_ptr()), &mut at, &mut len).as_bool() || len == 0 || at.is_null() { return None }
    Some(from_wide(std::slice::from_raw_parts(at as *const u16, len as usize)))
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_web_app_is_found_through_its_browser_part() {
        let t = |v: &[(u32, u32, &str)]| v.iter().map(|p| (p.0, p.1, p.2.to_string())).collect::<Vec<_>>();
        let tree = t(&[(1, 0, "explorer.exe"), (5, 1, "WhatsApp.Root.exe"), (6, 5, "msedgewebview2.exe"), (7, 6, "msedgewebview2.exe"), (8, 99, "msedgewebview2.exe")]);
        assert_eq!([Some(5), Some(5), None, None], [web_host(7, &tree), web_host(6, &tree), web_host(8, &tree), web_host(77, &tree)]);
        assert_eq!(None, web_host(2, &t(&[(2, 3, "msedgewebview2.exe"), (3, 2, "msedgewebview2.exe")])));
    }
    #[test] fn names() {
        assert_eq!("Spotify", plain_name("spotify.exe"));
        assert_eq!("", plain_name(".exe"));
        assert_eq!("Яндекс", plain_name("яндекс.EXE"));
        assert_eq!("a.exe", file_name(r"C:\x\a.exe"));
    }
}
