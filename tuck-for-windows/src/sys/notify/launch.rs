//! Where a notice leads. Windows keeps each notice as its app wrote it; some apps put an address there that opens the very
//! chat ("protocol" activation). The reader's interface does not give it, so it is looked up by the notice's number in
//! Windows' own list, read only, with the SQLite that comes with Windows. The text of the notice is not looked at.
use std::{ffi::{CString, c_char, c_int, c_void}, ptr::null_mut};
use windows::{Win32::{System::{Com::*, LibraryLoader::*}, UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}}, core::{HSTRING, PCSTR, s, w}};

/// The address of the notice, if its app gave it one.
pub fn address(notice: u32) -> Option<String> { protocol(&payload(notice)?) }

pub fn go(address: &str) -> bool { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    ShellExecuteW(None, None, &HSTRING::from(address), None, None, SW_SHOWNORMAL).0 as usize > 32
} }

/// From `<toast activationType="protocol" launch="...">`: what Windows itself would open on a click.
fn protocol(xml: &str) -> Option<String> {
    let from = xml.find("<toast")?;
    let head = &xml[from..from + xml[from..].find('>')?];
    let get = |name: &str| {
        let at = head.match_indices(name).map(|m| m.0).find(|&i| head[..i].ends_with(char::is_whitespace) && head[i + name.len()..].trim_start().starts_with('='))?;
        let rest = head[at + name.len()..].trim_start()[1..].trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        rest[1..].split_once(quote).map(|r| r.0)
    };
    if !get("activationType")?.eq_ignore_ascii_case("protocol") { return None; }
    let a = get("launch")?.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    let scheme = a.split_once(':')?.0;
    // an address, not a path or a program
    let good = scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !["file", "shell", "javascript", "data"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
    (good && a.len() < 2048 && !a.contains(char::is_control)).then_some(a)
}

type Db = *mut c_void;
fn payload(notice: u32) -> Option<String> { unsafe {
    let path = std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let path = CString::new(path.to_str()?).ok()?;
    let lib = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
    let find = |name: PCSTR| GetProcAddress(lib, name);
    let open: unsafe extern "system" fn(*const c_char, *mut Db, c_int, *const c_char) -> c_int = std::mem::transmute(find(s!("sqlite3_open_v2"))?);
    let close: unsafe extern "system" fn(Db) -> c_int = std::mem::transmute(find(s!("sqlite3_close"))?);
    let wait: unsafe extern "system" fn(Db, c_int) -> c_int = std::mem::transmute(find(s!("sqlite3_busy_timeout"))?);
    let prepare: unsafe extern "system" fn(Db, *const c_char, c_int, *mut Db, *mut *const c_char) -> c_int = std::mem::transmute(find(s!("sqlite3_prepare_v2"))?);
    let bind: unsafe extern "system" fn(Db, c_int, i64) -> c_int = std::mem::transmute(find(s!("sqlite3_bind_int64"))?);
    let step: unsafe extern "system" fn(Db) -> c_int = std::mem::transmute(find(s!("sqlite3_step"))?);
    let blob: unsafe extern "system" fn(Db, c_int) -> *const u8 = std::mem::transmute(find(s!("sqlite3_column_blob"))?);
    let bytes: unsafe extern "system" fn(Db, c_int) -> c_int = std::mem::transmute(find(s!("sqlite3_column_bytes"))?);
    let finish: unsafe extern "system" fn(Db) -> c_int = std::mem::transmute(find(s!("sqlite3_finalize"))?);
    const READ_ONLY: c_int = 1;
    const ROW: c_int = 100;
    let mut db = null_mut();
    let mut out = None;
    if open(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0 {
        wait(db, 300);
        let mut q = null_mut();
        if prepare(db, c"SELECT Payload FROM Notification WHERE Id = ?1".as_ptr(), -1, &mut q, null_mut()) == 0 {
            if bind(q, 1, notice as i64) == 0 && step(q) == ROW {
                let (p, n) = (blob(q, 0), bytes(q, 0));
                if !p.is_null() && n > 0 { out = Some(String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned()); }
            }
            finish(q);
        }
    }
    close(db);
    out
} }

#[cfg(test)]
mod tests {
    use super::*;
    /// `TUCK_NOTICE=<number>`: prints the kind of address only.
    #[test] #[ignore = "needs a real notice"] fn a_real_notice() {
        let n = std::env::var("TUCK_NOTICE").unwrap().parse().unwrap();
        println!("read: {}, leads to: {:?}", payload(n).is_some(), address(n).map(|a| a.split(':').next().unwrap().to_string()));
        assert!(payload(u32::MAX - 5).is_none());
    }
    #[test] fn only_an_address_the_app_gave() {
        assert_eq!(protocol(r#"<?xml version="1.0"?><toast activationType="protocol" launch="slack://channel?id=C1&amp;team=T2"><visual/></toast>"#).as_deref(), Some("slack://channel?id=C1&team=T2"));
        assert_eq!(protocol("<toast launch='app:x' activationType = 'Protocol'>").as_deref(), Some("app:x"));
        for no in [r#"<toast launch="action=open">"#, r#"<toast activationType="foreground" launch="a:b">"#, r#"<toast activationType="protocol" launch="file:///C:/x.exe">"#, r#"<toast activationType="protocol" launch="C:\x.exe">"#,
            r#"<toast activationType="protocol">"#, r#"<toast><text>activationType="protocol" launch="a1:b"</text></toast>"#, "", "<toast"] { assert_eq!(protocol(no), None, "{no}"); }
    }
}
