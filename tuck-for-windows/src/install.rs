//! Putting Tuck on a PC and taking it off again, for this user only: no administrator rights.
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Registry::*, Threading::*}, UI::{Shell::*, WindowsAndMessaging::*}}};

/// A copy to try is installed beside the real one, under a name of its own.
fn entry() -> String { format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", crate::data::autostart::name()) }

/// The GPL and the notices go with the program.
const PAPERS: [(&str, &str); 3] = [("LICENSE.txt", include_str!("../LICENSE")), ("THIRD-PARTY-NOTICES.md", include_str!("../THIRD-PARTY-NOTICES.md")), ("Inter-OFL.txt", include_str!("../assets/fonts/OFL.txt"))];

pub fn folder() -> Option<PathBuf> { std::env::var_os("LOCALAPPDATA").map(|p| Path::new(&p).join("Programs").join("Tuck")) }
fn shortcut() -> Option<PathBuf> { std::env::var_os("APPDATA").map(|p| Path::new(&p).join(r"Microsoft\Windows\Start Menu\Programs\Tuck.lnk")) }

/// Closes the running island and waits until its program is gone.
pub fn close_running() -> bool { unsafe {
    let Ok(h) = FindWindowW(crate::ui::window::class(), None) else { return true };
    let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    let gone = WaitForSingleObject(p, 20_000) == WAIT_OBJECT_0;
    let _ = CloseHandle(p);
    gone
} }

pub fn install(program: &[u8], autostart: bool) -> std::result::Result<PathBuf, String> {
    let dir = folder().ok_or("Windows gave no place for programs")?;
    if !close_running() { return Err("Tuck is still running. Close it and try again.".into()); }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (exe, new) = (dir.join("tuck.exe"), dir.join("tuck.new"));
    fs::write(&new, program).map_err(|e| e.to_string())?;
    // the helper of the old version may hold the file a moment longer
    let until = Instant::now() + Duration::from_secs(5);
    while let Err(e) = fs::rename(&new, &exe) { if Instant::now() > until { let _ = fs::remove_file(&new); return Err(e.to_string()); } std::thread::sleep(Duration::from_millis(150)); }
    for (n, t) in PAPERS { fs::write(dir.join(n), t).map_err(|e| e.to_string())?; }
    let q = |s: &str| format!("\"{}\" {s}", exe.display());
    for (n, v) in [("DisplayName", "Tuck".to_string()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Tuck".into()), ("DisplayIcon", exe.display().to_string()), ("InstallLocation", dir.display().to_string()),
        ("UninstallString", q("--uninstall")), ("QuietUninstallString", q("--uninstall --quiet"))] { text(n, &v)?; }
    for (n, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", (program.len() / 1024) as u32)] { number(n, v)?; }
    // Tuck works without a shortcut
    if let Some(l) = shortcut() { let _ = link(&l, &exe); }
    // Claude Code was connected to a Tuck in another place: it goes on with this one. Failing that, Settings says so.
    if let Some(s) = crate::data::claude::settings_path() && crate::data::claude::connected(&s, &exe) == crate::data::claude::Connected::Elsewhere { let _ = crate::data::claude::connect(&s, &exe); }
    // it was on for a Tuck in another place: it stays on, for this one
    if autostart || crate::data::autostart::read(crate::data::autostart::name()) != crate::data::autostart::Autostart::Off { crate::data::autostart::set(crate::data::autostart::name(), &exe, true); }
    Ok(exe)
}

/// Takes away what `install` put there and nothing else. The user's own notes and settings stay unless `data`.
/// `Err`: nothing was taken away. `Ok(Some(..))`: done, with one thing the user should know.
pub fn uninstall(data: Option<&Path>) -> std::result::Result<Option<String>, String> {
    if !close_running() { return Err("Tuck is still running. Close it and try again.".into()); }
    let mut note = None;
    crate::sys::notify::restore();
    crate::sys::taskbar::restore();
    // before his data goes, and with it the note of what was muted
    crate::sys::mics::give_back();
    crate::sys::shell::visible(&crate::sys::shell::Config::default(), true);
    if let Some(s) = crate::data::claude::settings_path() {
        if let Err(e) = crate::data::claude::disconnect(&s).or_else(|_| { std::thread::sleep(Duration::from_millis(400)); crate::data::claude::disconnect(&s) }) {
            note = Some(format!("Claude Code's settings still mention Tuck: {e}\nRemove the hooks that run tuck.exe from {}", s.display()));
        }
    }
    if let Ok(me) = std::env::current_exe() { crate::data::autostart::set(crate::data::autostart::name(), &me, false); }
    if let Some(l) = shortcut() { let _ = fs::remove_file(l); }
    unsafe { let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(entry())); }
    // the popup guard ends with the island; it may hold its file a moment longer
    if let Some(g) = crate::sys::notify::guard_path() {
        for _ in 0..15 { if !g.exists() || fs::remove_file(&g).is_ok() { break; } std::thread::sleep(Duration::from_millis(200)); }
        if let Some(d) = g.parent() { let _ = fs::remove_dir(d); }   // only when empty
    }
    if let Some(d) = data { let _ = fs::remove_dir_all(d); }
    if let Some(dir) = folder() {
        for (n, _) in PAPERS { let _ = fs::remove_file(dir.join(n)); }
        let exe = dir.join("tuck.exe");
        // a running program cannot delete itself: a shell does it a moment later, and the folder only if it is empty
        let _ = Command::new("cmd").raw_arg(format!("/d /c for /l %i in (1,1,15) do (if exist \"{0}\" (ping -n 3 127.0.0.1 >nul & del /q \"{0}\" 2>nul)) & rmdir \"{1}\" 2>nul", exe.display(), dir.display())).creation_flags(CREATE_NO_WINDOW.0).spawn();
    }
    Ok(note)
}

fn text(name: &str, v: &str) -> std::result::Result<(), String> { let w: Vec<u16> = v.encode_utf16().chain([0]).collect(); put(name, REG_SZ, unsafe { std::slice::from_raw_parts(w.as_ptr() as _, w.len() * 2) }) }
fn number(name: &str, v: u32) -> std::result::Result<(), String> { put(name, REG_DWORD, &v.to_le_bytes()) }
fn put(name: &str, kind: REG_VALUE_TYPE, v: &[u8]) -> std::result::Result<(), String> { unsafe {
    RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(entry()), &HSTRING::from(name), kind.0, Some(v.as_ptr() as _), v.len() as u32).ok().map_err(|e| e.message())
} }
fn link(at: &Path, to: &Path) -> Result<()> { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    l.SetPath(&HSTRING::from(to.as_os_str()))?;
    if let Some(d) = to.parent() { l.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?; }
    l.SetDescription(w!("Tuck"))?;
    l.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
} }

/// Windows' own question box. `Some(tick)`: the first button was pressed, and whether the box was ticked.
pub fn ask(title: &str, body: &str, yes: &str, tick: Option<(&str, bool)>) -> Option<bool> { unsafe {
    use windows::Win32::UI::Controls::*;
    let (t, b, y, k) = (HSTRING::from(title), HSTRING::from(body), HSTRING::from(yes), HSTRING::from(tick.map_or("", |t| t.0)));
    let buttons = [TASKDIALOG_BUTTON { nButtonID: 100, pszButtonText: PCWSTR(y.as_ptr()) }];
    let c = TASKDIALOGCONFIG { cbSize: size_of::<TASKDIALOGCONFIG>() as u32, pszWindowTitle: w!("Tuck"), pszMainInstruction: PCWSTR(t.as_ptr()), pszContent: PCWSTR(b.as_ptr()),
        cButtons: 1, pButtons: buttons.as_ptr(), nDefaultButton: 100, dwCommonButtons: TDCBF_CANCEL_BUTTON, pszVerificationText: if tick.is_some() { PCWSTR(k.as_ptr()) } else { PCWSTR::null() },
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | if tick.is_some_and(|t| t.1) { TDF_VERIFICATION_FLAG_CHECKED } else { TASKDIALOG_FLAGS(0) }, ..Default::default() };
    let (mut pressed, mut ticked) = (0, BOOL(0));
    TaskDialogIndirect(&c, Some(&mut pressed), None, Some(&mut ticked)).ok()?;
    (pressed == 100).then_some(ticked.as_bool())
} }
