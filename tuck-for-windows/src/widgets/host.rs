//! The windows: one for each widget, layered, never active, at the bottom of the order, so above the wallpaper and the
//! desktop icons and under every program. Only documented calls; nothing enters another program (the event hook is
//! out of context). "Show desktop" raises the desktop over them: the hook sees it and they are lifted until a program
//! is in front again (the idea is Rainmeter's, see THIRD-PARTY-NOTICES.md).
//!
//! The owner calls `show` when something changed or the time `next` gave has come, on the thread that runs the
//! message loop. No timer and no thread of its own.
use super::{Config, Feed, Kind, draw::{self, Action, Hits}, layout, look::Theme, shows, wakes};
use crate::ui::gfx::{Gfx, Rect, in_rounded};
use chrono::NaiveDateTime;
use std::{cell::RefCell, rc::Rc};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Click(Action), /** the right button, anywhere on one: the picker */ Choose, Moved(Kind, f32, f32), /** the screen or its scale changed: call `show` again */ Again }
type Tell = Rc<dyn Fn(Event)>;

struct Win { kind: Kind, h: HWND, g: Option<Gfx>, scale: f32, shown: String, hits: Hits, /** grabbed at, in pixels; true once it moved */ drag: Option<(POINT, POINT, bool)> }

#[derive(Default)]
struct State { wins: Vec<Win>, tell: Option<Tell>, covered: bool, raised: bool, /** we order them ourselves now */ ordering: bool }
thread_local! { static STATE: RefCell<State> = RefCell::default(); }

const CLASS: PCWSTR = w!("TuckWidget");
/// Windows' word that Explorer is there anew, with another desktop.
fn explorer_back() -> u32 { static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new(); *N.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }) }

pub struct Host { hook: HWINEVENTHOOK }

impl Host {
    pub fn new(tell: impl Fn(Event) + 'static) -> Result<Self> { unsafe {
        let module = GetModuleHandleW(None)?;
        let c = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&c);
        STATE.with_borrow_mut(|s| s.tell = Some(Rc::new(tell)));
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
        Ok(Self { hook })
    } }

    /// Makes the windows match `c`, draws those whose content changed. Gives when to call again for the time's sake.
    pub fn show(&self, c: &Config, f: &Feed, t: &Theme, now: NaiveDateTime, clock24: bool) -> Option<NaiveDateTime> {
        let (work, scale) = screen();
        let wide = ((work.right - work.left) as f32 / scale, (work.bottom - work.top) as f32 / scale);
        let want = layout::arrange(c, wide);
        // destroyed with no lock held: it sends messages
        let gone: Vec<HWND> = STATE.with_borrow_mut(|s| {
            let gone = s.wins.iter().filter(|w| !want.iter().any(|k| k.0 == w.kind)).map(|w| w.h).collect();
            s.wins.retain(|w| want.iter().any(|k| k.0 == w.kind));
            gone
        });
        for h in gone { unsafe { let _ = DestroyWindow(h); } }
        for &(kind, x, y, w, h) in &want {
            let have = STATE.with_borrow(|s| s.wins.iter().any(|o| o.kind == kind));
            if !have {
                let Ok(hwnd) = create() else { continue };
                STATE.with_borrow_mut(|s| s.wins.push(Win { kind, h: hwnd, g: None, scale: 0.0, shown: String::new(), hits: vec![], drag: None }));
            }
            let Some((hwnd, dragged, covered)) = STATE.with_borrow(|s| s.wins.iter().find(|o| o.kind == kind).map(|o| (o.h, o.drag.is_some(), s.covered))) else { continue };
            if dragged { continue; }
            let px = |v: f32| (v * scale).round() as i32;
            // no lock is held across a call that sends messages to us
            unsafe { let _ = SetWindowPos(hwnd, None, work.left + px(x), work.top + px(y), (w * scale).ceil() as i32, (h * scale).ceil() as i32, SWP_NOZORDER | SWP_NOACTIVATE); }
            if covered { continue; }
            // what a theme or a clock format changes is part of what is shown
            let key = format!("{}|{t:?}|{clock24}|{scale}", shows(kind, f, c, now));
            let drew = STATE.with_borrow_mut(|s| {
                let o = s.wins.iter_mut().find(|o| o.kind == kind)?;
                if o.shown == key { return None; }
                if o.g.is_none() || o.scale != scale { o.g = Gfx::new(o.h, w, h, scale).ok(); o.scale = scale; }
                let g = o.g.as_ref()?;
                g.begin();
                o.hits = draw::widget(g, kind, Rect::new(0.0, 0.0, w, h), t, f, c, now, clock24);
                if g.present().is_ok() { o.shown = key.clone(); } else { o.g = None; }
                Some(())
            });
            if drew.is_some() && unsafe { !IsWindowVisible(hwnd).as_bool() } {
                order(hwnd, HWND_BOTTOM);
                unsafe { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); }
            }
        }
        want.iter().filter_map(|k| wakes(k.0, f, now)).min()
    }

    /// A game or a film covers the screen, or no longer does (app-v2 knows: `Scene::full_screen`). Covered: hidden and
    /// the pictures given back. Call `show` after it ends.
    pub fn covered(&self, on: bool) {
        let all: Vec<HWND> = STATE.with_borrow_mut(|s| {
            s.covered = on;
            if on { for w in &mut s.wins { w.g = None; w.shown.clear(); } }
            s.wins.iter().map(|w| w.h).collect()
        });
        if on { for h in all { unsafe { let _ = ShowWindow(h, SW_HIDE); } } }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        if !self.hook.is_invalid() { unsafe { let _ = UnhookWinEvent(self.hook); } }
        let all: Vec<HWND> = STATE.with_borrow_mut(|s| { s.tell = None; s.wins.drain(..).map(|w| w.h).collect() });
        for h in all { unsafe { let _ = DestroyWindow(h); } }
    }
}

/// Where each stands now, in pixels of the screen, and the scale. Also under his hand while he drags one.
pub fn places() -> Vec<(Kind, RECT, f32)> {
    let all: Vec<(Kind, HWND, f32)> = STATE.with(|s| s.try_borrow().map(|s| if s.covered { vec![] } else { s.wins.iter().map(|w| (w.kind, w.h, w.scale)).collect() }).unwrap_or_default());
    all.into_iter().filter_map(|(k, h, s)| unsafe { let mut r = RECT::default(); (IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok()).then_some((k, r, s)) }).collect()
}

fn create() -> Result<HWND> { unsafe {
    CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("Tuck widget"), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None)
} }

/// The main screen's work area in pixels, and its scale.
fn screen() -> (RECT, f32) { unsafe {
    let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(m, &mut i);
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    (i.rcWork, dx as f32 / 96.0)
} }

fn order(h: HWND, after: HWND) {
    STATE.with_borrow_mut(|s| s.ordering = true);
    unsafe { let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    STATE.with_borrow_mut(|s| s.ordering = false);
}

/// Does the desktop (the window that holds the icons) lie above this one?
fn under_desktop(ours: HWND) -> bool { unsafe {
    let mut h = ours;
    for _ in 0..2000 {
        h = match GetWindow(h, GW_HWNDPREV) { Ok(h) if !h.is_invalid() => h, _ => return false };
        if h == GetShellWindow() || FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok_and(|v| !v.is_invalid()) { return IsWindowVisible(h).as_bool(); }
    }
    false
} }

extern "system" fn foreground(_: HWINEVENTHOOK, _: u32, front: HWND, _: i32, _: i32, _: u32, _: u32) {
    let (all, raised) = STATE.with_borrow(|s| (s.wins.iter().map(|w| w.h).collect::<Vec<_>>(), s.raised));
    let Some(&one) = all.first() else { return };
    let desktop = unsafe { let mut b = [0u16; 16]; let n = GetClassNameW(front, &mut b) as usize; matches!(&*String::from_utf16_lossy(&b[..n]), "Progman" | "WorkerW") };
    let mut lifted = under_desktop(one);
    // the event can come a moment before the desktop is moved up
    for _ in 0..4 { if lifted || !desktop || raised { break; } std::thread::sleep(std::time::Duration::from_millis(4)); lifted = under_desktop(one); }
    if lifted {
        STATE.with_borrow_mut(|s| s.raised = true);
        for h in all { order(h, HWND_TOPMOST); }
    } else if raised {
        // the desktop itself came forward again: stay up
        if desktop || all.contains(&front) { return; }
        STATE.with_borrow_mut(|s| s.raised = false);
        for h in all { order(h, HWND_NOTOPMOST); order(h, HWND_BOTTOM); }
    }
}

fn tell(e: Event) { if let Some(t) = STATE.with_borrow(|s| s.tell.clone()) { t(e) } }

extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    let point = || ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match m {
        // a click must not lift it over a program's window
        WM_WINDOWPOSCHANGING => {
            if STATE.with(|s| s.try_borrow().is_ok_and(|s| !s.ordering)) { (*(lp.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER; }
            DefWindowProcW(h, m, wp, lp)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let mut at = POINT::default(); let mut r = RECT::default();
            let _ = GetCursorPos(&mut at); let _ = GetWindowRect(h, &mut r);
            STATE.with_borrow_mut(|s| if let Some(w) = s.wins.iter_mut().find(|w| w.h == h) { w.drag = Some((at, POINT { x: r.left, y: r.top }, false)); });
            SetCapture(h);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut at = POINT::default(); let _ = GetCursorPos(&mut at);
            let to = STATE.with_borrow_mut(|s| {
                let (from, corner, moved) = s.wins.iter_mut().find(|w| w.h == h)?.drag.as_mut()?;
                let (dx, dy) = (at.x - from.x, at.y - from.y);
                *moved |= dx.abs() > GetSystemMetrics(SM_CXDRAG) || dy.abs() > GetSystemMetrics(SM_CYDRAG);
                moved.then_some((corner.x + dx, corner.y + dy))
            });
            if let Some((x, y)) = to { let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let done = STATE.with_borrow_mut(|s| {
                let w = s.wins.iter_mut().find(|w| w.h == h)?;
                let (_, _, moved) = w.drag.take()?;
                Some((w.kind, moved, w.scale.max(1.0), w.hits.clone()))
            });
            if m == WM_LBUTTONUP { let _ = ReleaseCapture(); }
            match done {
                Some((kind, true, scale, _)) => {
                    let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
                    let (work, _) = screen();
                    let size = kind.size();
                    let wide = ((work.right - work.left) as f32 / scale, (work.bottom - work.top) as f32 / scale);
                    let others: Vec<HWND> = STATE.with_borrow(|s| s.wins.iter().filter(|w| w.h != h).map(|w| w.h).collect());
                    let dip = |r: RECT| ((r.left - work.left) as f32 / scale, (r.top - work.top) as f32 / scale, (r.right - r.left) as f32 / scale, (r.bottom - r.top) as f32 / scale);
                    let taken: Vec<_> = others.into_iter().map(|o| { let mut r = RECT::default(); let _ = GetWindowRect(o, &mut r); dip(r) }).chain(layout::kept(wide)).collect();
                    let at = dip(r);
                    let (x, y) = layout::snap((at.0, at.1), size, wide, &taken);
                    let _ = SetWindowPos(h, None, work.left + (x * scale).round() as i32, work.top + (y * scale).round() as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    tell(Event::Moved(kind, x, y));
                }
                Some((_, false, scale, hits)) if m == WM_LBUTTONUP => {
                    let (x, y) = point();
                    let (x, y) = (x as f32 / scale, y as f32 / scale);
                    if let Some(a) = hits.iter().find(|a| in_rounded(a.0, 4.0, x, y)) { tell(Event::Click(a.1)); }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => { tell(Event::Choose); LRESULT(0) }
        // the new desktop may have come up over them, and they may have been lifted for the old one
        _ if m != 0 && m == explorer_back() => {
            let covered = STATE.with_borrow_mut(|s| { s.raised = false; s.covered });
            order(h, HWND_NOTOPMOST); order(h, HWND_BOTTOM);
            if !covered { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
            tell(Event::Again);
            LRESULT(0)
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE => { tell(Event::Again); LRESULT(0) }
        WM_SETTINGCHANGE => { if wp.0 == SPI_SETWORKAREA.0 as usize { tell(Event::Again); } LRESULT(0) }
        _ => DefWindowProcW(h, m, wp, lp),
    }
} }
