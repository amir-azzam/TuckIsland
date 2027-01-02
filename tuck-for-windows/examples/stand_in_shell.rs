//! A desktop and a taskbar of our own, for the unseen desktop of the tests: Windows takes the first for the real one there.
//! Puts both up, tells every window that a taskbar is there, as Explorer does, and stays until it is ended.
#![windows_subsystem = "windows"]
use windows::{core::*, Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};
#[link(name = "user32")] unsafe extern "system" { fn SetShellWindow(h: HWND) -> BOOL; }
unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
fn main() -> Result<()> { unsafe {
    // never on a desktop where Explorer is
    if FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|h| !h.is_invalid()) || !GetShellWindow().is_invalid() { std::process::exit(3); }
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let make = |class: PCWSTR, x: i32, y: i32, w: i32, h: i32, style: WINDOW_STYLE, parent: Option<HWND>| {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: inst, lpszClassName: class, ..Default::default() });
        CreateWindowExW(if parent.is_some() { WINDOW_EX_STYLE(0) } else { WS_EX_TOOLWINDOW }, class, None, style | WS_VISIBLE, x, y, w, h, parent, None, Some(inst), None)
    };
    let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let desk = make(w!("Progman"), 0, 0, w, h, WS_POPUP, None)?;
    make(w!("SHELLDLL_DefView"), 0, 0, w, h, WS_CHILD, Some(desk))?;
    let _ = SetShellWindow(desk);
    make(w!("StandInTray"), 0, h - 48, w, 48, WS_POPUP, None)?;
    let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    Ok(())
} }
