//! A small window of our own to film, drawn here: nothing of the user's screen is ever in a test film.
#![allow(dead_code)]
use std::{path::PathBuf, sync::mpsc, thread::JoinHandle};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

pub fn films() -> PathBuf {
    let d = std::env::temp_dir().join("tuck-test-films");
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub struct Show { pub hwnd: isize, thread: Option<JoinHandle<()>> }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    match m {
        WM_TIMER => { SetWindowLongPtrW(h, GWLP_USERDATA, GetWindowLongPtrW(h, GWLP_USERDATA) + 1); let _ = InvalidateRect(Some(h), None, false); LRESULT(0) }
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let n = GetWindowLongPtrW(h, GWLP_USERDATA) as i32;
            let fill = |r: RECT, rgb: u32| { let b = CreateSolidBrush(COLORREF(rgb)); FillRect(dc, &r, b); let _ = DeleteObject(b.into()); };
            fill(r, 0x00402010);
            // red, green, blue squares in that order (COLORREF is blue-green-red)
            for (k, c) in [0x000000FFu32, 0x0000FF00, 0x00FF0000].into_iter().enumerate() { let x = 20 + 110 * k as i32; fill(RECT { left: x, top: 20, right: x + 90, bottom: 110 }, c); }
            let x = (n * 6) % (r.right.max(1));
            fill(RECT { left: x, top: r.bottom / 2, right: x + 40, bottom: r.bottom / 2 + 60 }, 0x00FFFFFF);
            let words: Vec<u16> = format!("TUCK TEST WINDOW  picture {n}").encode_utf16().collect();
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FFFFFF));
            let _ = TextOutW(dc, 20, r.bottom - 50, &words);
            let _ = EndPaint(h, &p);
            LRESULT(0)
        }
        WM_CLOSE => { let _ = DestroyWindow(h); LRESULT(0) }
        WM_DESTROY => { PostQuitMessage(0); LRESULT(0) }
        _ => DefWindowProcW(h, m, w, l),
    }
} }

impl Show {
    pub fn open(w: i32, h: i32) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let class = w!("TuckTestShow");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST, class, w!("Tuck test window"), WS_POPUP, 40, 60, w, h, None, None, Some(inst), None).unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(hwnd), 1, 15, None);
            tx.send(hwnd.0 as isize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        });
        Self { hwnd: rx.recv().unwrap(), thread: Some(thread) }
    }
    pub fn close(&mut self) {
        if let Some(t) = self.thread.take() { unsafe { let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_CLOSE, WPARAM(0), LPARAM(0)); } let _ = t.join(); }
    }
}
impl Drop for Show { fn drop(&mut self) { self.close(); } }

/// Says to the recorder's own hidden window what Windows would say.
pub fn tell_recorder(message: u32, w: usize) -> bool {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
        let (mut name, mut pid) = ([0u16; 64], 0);
        let n = GetClassNameW(h, &mut name).max(0) as usize;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() && String::from_utf16_lossy(&name[..n]) == "TuckRecordEars" { (*(l.0 as *mut Vec<isize>)).push(h.0 as isize); }
        true.into()
    } }
    let mut found: Vec<isize> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize));
        for h in &found { SendMessageW(HWND(*h as _), message, Some(WPARAM(w)), Some(LPARAM(0))); }
    }
    !found.is_empty()
}
