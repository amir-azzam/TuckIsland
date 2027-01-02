//! The small menu of the island and its tray icon, in the island's own look: what Tuck does, shown by Tuck himself, and
//! the way to the settings. It lives on a thread and in a window of its own, so the island goes on moving behind it.
use super::{gfx::*, kit::{self, color::*}, lang, slot::{self, Character, Look}, window::{MOODS, WM_MENU}};
use crate::core::mood::Mood;
use std::{cell::RefCell, sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::*}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

pub const W: f32 = 324.0;
pub const H: f32 = 164.0;
const PAD: f32 = 12.0;
const TILE_H: f32 = 88.0;
const ROW_H: f32 = 44.0;
const GAP: f32 = 5.0;
const ENTER: f32 = 0.14;
/// How long the tile that shows "by himself" stays with one mood.
const TURN: f64 = 2.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick { Tuck(usize), Settings }
const LAST: usize = MOODS.len();
fn pick(n: usize) -> Pick { if n < LAST { Pick::Tuck(n) } else { Pick::Settings } }

/// What is in the window; drawn and asked without one in tests and pictures.
pub struct Panel { who: Vec<Box<dyn Character>>, since: Instant, /** the mood he was told, by its place in `MOODS` */ pub chosen: usize, /** under the mouse or the arrow keys */ pub hot: Option<usize>, pub keys: bool, arabic: bool, lively: bool }
impl Panel {
    pub fn new(chosen: Option<Mood>, arabic: bool, lively: bool) -> Self {
        let who = MOODS.iter().map(|(m, _)| { let mut c = slot::character(); c.settle(m.unwrap_or(if lively { Mood::Nap } else { Mood::Awake })); c }).collect();
        Self { who, since: Instant::now(), chosen: MOODS.iter().position(|m| m.0 == chosen).unwrap_or(0), hot: None, keys: false, arabic, lively }
    }
    fn place(&self, n: usize) -> Rect {
        let w = (W - 2.0 * PAD - GAP * (LAST - 1) as f32) / LAST as f32;
        let r = if n < LAST { Rect::new(PAD + n as f32 * (w + GAP), PAD, w, TILE_H) } else { Rect::new(PAD, PAD + TILE_H + 8.0, W - 2.0 * PAD, ROW_H) };
        self.mirror(r)
    }
    fn mirror(&self, r: Rect) -> Rect { if self.arabic { Rect { x: W - r.right(), ..r } } else { r } }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> { (0..=LAST).find(|&n| self.place(n).contains(x, y)) }
    /// Arrow keys: along the row of moods, down to the settings and back up to the chosen one.
    pub fn step(&mut self, key: u16) {
        self.keys = true;
        let side = |d: i32| if self.arabic { -d } else { d };
        let now = self.hot.unwrap_or(self.chosen);
        self.hot = Some(match key {
            _ if self.hot.is_none() => self.chosen,
            0x25 if now < LAST => (now as i32 + side(-1)).clamp(0, LAST as i32 - 1) as usize,
            0x27 if now < LAST => (now as i32 + side(1)).clamp(0, LAST as i32 - 1) as usize,
            0x26 => if now == LAST { self.chosen } else { now },
            0x28 => LAST,
            0x09 => (now + 1) % (LAST + 1),
            _ => now,
        });
    }
    fn word(&self, e: &'static str) -> &'static str { if self.arabic { lang::arabic(e).unwrap_or(e) } else { e } }
    /// The mood a tile shows now, and for how long already.
    fn shows(&self, n: usize, t: f64) -> (Mood, f64) {
        const ROUND: [Mood; 3] = [Mood::Nap, Mood::Dance, Mood::Awake];
        match MOODS[n].0 {
            Some(m) => (m, slot::SETTLED + t),
            None if !self.lively => (Mood::Awake, slot::SETTLED + t),
            None => { let k = (t / TURN) as usize; (ROUND[k % 3], if k == 0 { slot::SETTLED + t } else { t % TURN }) }
        }
    }
    /// Draws it all; seconds until the next picture is due.
    pub fn draw(&mut self, g: &Gfx) -> Option<f64> {
        let t = self.since.elapsed().as_secs_f64();
        let enter = if self.lively { (t as f32 / ENTER).min(1.0) } else { 1.0 };
        let ease = 1.0 - (1.0 - enter).powi(3);
        let all = Rect::new(0.0, 0.0, W, H);
        g.clip(all, 0.0, ease);
        g.transform(0.96 + 0.04 * ease, W / 2.0, H / 2.0, 0.0, 0.0);
        g.rect(all, 24.0, BLACK);
        g.outline(all.inset(0.5), 23.5, 1.0, Color::hex(0xFFFFFF).a(0.14));
        let mut next: Option<f64> = (enter < 1.0).then_some(0.0);
        let mut soon = |s: f64| next = Some(next.map_or(s, |n: f64| n.min(s)));
        for n in 0..LAST {
            let r = self.place(n);
            let (on, hot) = (n == self.chosen, self.hot == Some(n));
            g.rect(r, 12.0, if on { LINE } else if hot { TILE_HOT } else { TILE });
            let (mood, age) = self.shows(n, t);
            let who = &mut self.who[n];
            let h = 46.0;
            let w = who.width(mood) * h / 36.0;
            let spot = Rect::new(r.cx() - w.min(r.w) / 2.0, r.y + 10.0, w.min(r.w), h);
            let look = Look { mood, age, beat: 0.0, look: (0.0, 0.0), pill: r, free: r.x, seated: None };
            g.clip(r, 12.0, 1.0);
            who.draw(g, spot, look);
            g.unclip();
            if self.lively { if let Some(s) = who.next(look) { soon(s.max(1.0 / 30.0)); } if MOODS[n].0.is_none() { soon((TURN - t % TURN).max(0.01)); } }
            g.text(self.word(MOODS[n].1), Rect::new(r.x + 2.0, r.bottom() - 25.0, r.w - 4.0, 18.0), Text { color: if on || hot { TEXT } else { SOFT }, weight: if on { 600 } else { 400 }, ..Text::new(12.0, SOFT) }.center());
            if on { g.outline(r.inset(0.75), 11.25, 1.5, ACCENT); }
            if hot && self.keys { g.outline(r.inset(-2.0), 14.0, 1.5, TEXT); }
        }
        let r = self.place(LAST);
        { let hot = self.hot == Some(LAST); g.rect(r, 12.0, if hot { TILE_HOT } else { TILE }); if hot && self.keys { g.outline(r.inset(0.75), 11.25, 1.5, TEXT); } }
        g.icon('\u{E713}', self.mirror(Rect::new(PAD + 12.0, r.y, 18.0, r.h)), 18.0, TEXT);
        g.text(self.word("Settings"), self.mirror(Rect::new(PAD + 42.0, r.y, r.w - 54.0, r.h)), kit::BODY);
        g.transform(1.0, 0.0, 0.0, 0.0, 0.0);
        g.unclip();
        next
    }
}

struct Shown { panel: Panel, scale: f32, dirty: bool, tracked: bool, pressed: Option<usize>, done: Option<usize> }
thread_local! { static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) }; }
fn with(f: impl FnOnce(&mut Shown)) { SHOWN.with(|s| if let Ok(mut s) = s.try_borrow_mut() && let Some(s) = s.as_mut() { f(s) }) }

static BUSY: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// When it last went, in Windows' milliseconds; and whether the press on the tray icon is what closed it.
static WENT: AtomicU64 = AtomicU64::new(0);
static SKIP: AtomicBool = AtomicBool::new(false);
fn tick() -> u64 { unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } }
pub fn is_open() -> bool { BUSY.load(Acquire) }
pub fn close() { let h = HWND(WINDOW.load(Acquire) as _); if !h.is_invalid() { unsafe { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } } }
/// The right button went down on the tray icon: that alone takes the front from an open menu, so letting go must not open it again.
pub fn pressed() { SKIP.store(is_open() || tick().saturating_sub(WENT.load(Acquire)) < 300, Release); }

/// Opens it at the mouse; when it is open already, closes it.
pub fn open(island: HWND, chosen: Option<Mood>, arabic: bool, lively: bool) {
    if SKIP.swap(false, AcqRel) { return close(); }
    if BUSY.swap(true, AcqRel) { return close(); }
    let to = island.0 as isize;
    let started = std::thread::Builder::new().name("menu".into()).spawn(move || {
        let _ = run(HWND(to as _), chosen, arabic, lively);
        SHOWN.with(|s| s.borrow_mut().take());
        WINDOW.store(0, Release); WENT.store(tick(), Release); BUSY.store(false, Release);
    });
    if started.is_err() { BUSY.store(false, Release); }
}

/// Beside the mouse, on the side with room, inside the part of the screen that is free. In pixels.
fn beside(p: (i32, i32), size: (i32, i32), free: RECT, gap: i32) -> (i32, i32) {
    let x = (p.0 - size.0 / 2).min(free.right - gap - size.0).max(free.left + gap);
    let above = p.1 - gap - size.1;
    let y = if p.1 > (free.top + free.bottom) / 2 { above } else { p.1 + gap };
    (x, y.min(free.bottom - gap - size.1).max(free.top + gap))
}

fn run(island: HWND, chosen: Option<Mood>, arabic: bool, lively: bool) -> Result<()> { unsafe {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let class = w!("TuckMenu");
    // registered once for the program; a second time fails and is fine
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: inst, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: class, ..Default::default() });
    let mut p = POINT::default(); GetCursorPos(&mut p)?;
    let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; GetMonitorInfoW(m, &mut about).ok()?;
    let (mut dx, mut dy) = (96, 96); let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let scale = dx as f32 / 96.0;
    let size = ((W * scale).ceil() as i32, (H * scale).ceil() as i32);
    let (x, y) = beside((p.x, p.y), size, about.rcWork, (8.0 * scale) as i32);
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, class, w!("Tuck"), WS_POPUP, x, y, size.0, size.1, None, None, Some(inst), None)?;
    let mut g = Gfx::new(h, W, H, scale)?; g.rtl = arabic;
    SHOWN.with(|s| *s.borrow_mut() = Some(Shown { panel: Panel::new(chosen, arabic, lively), scale, dirty: true, tracked: false, pressed: None, done: None }));
    WINDOW.store(h.0 as isize, Release);
    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    let before = GetForegroundWindow();
    let _ = SetForegroundWindow(h);
    // Windows may refuse; then nobody tells us about clicks elsewhere, and we look ourselves
    let mut mine = false;
    let mut due: Option<Instant> = None;
    loop {
        let mut m = MSG::default();
        let mut quit = false;
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { quit = true; break; } DispatchMessageW(&m); }
        let mut done = None;
        with(|s| done = s.done.take());
        if let Some(n) = done {
            let (what, stays) = match pick(n) { Pick::Tuck(n) => (10 + n, true), Pick::Settings => (2, false) };
            let _ = PostMessageW(Some(island), WM_MENU, WPARAM(what), LPARAM(0));
            // he changes at once, on the island and here: it stays open to try another
            if !stays { quit = true; }
        }
        let front = GetForegroundWindow();
        if front == h { mine = true; } else if !mine && front != before { quit = true; }
        if quit { break; }
        if due.is_some_and(|d| Instant::now() >= d) { with(|s| s.dirty = true); }
        let mut failed = false;
        with(|s| if s.dirty { s.dirty = false; g.begin(); let next = s.panel.draw(&g); due = next.map(|t| Instant::now() + Duration::from_secs_f64(t)); failed = g.present().is_err(); });
        if failed { break; }
        let wait = due.map_or(u32::MAX, |d| d.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32).min(if mine { u32::MAX } else { 150 });
        MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
    SHOWN.with(|s| s.borrow_mut().take());
    WINDOW.store(0, Release);
    if GetForegroundWindow() == h && !before.is_invalid() && IsWindow(Some(before)).as_bool() { let _ = SetForegroundWindow(before); }
    let _ = DestroyWindow(h);
    Ok(())
} }

unsafe extern "system" fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    let at = |s: &Shown| s.panel.at((lp.0 & 0xffff) as i16 as f32 / s.scale, (lp.0 >> 16 & 0xffff) as i16 as f32 / s.scale);
    match m {
        WM_MOUSEMOVE => with(|s| {
            if !s.tracked { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; s.tracked = TrackMouseEvent(&mut t).is_ok(); }
            let n = at(s); if n != s.panel.hot || s.panel.keys { s.panel.hot = n; s.panel.keys = false; s.dirty = true; }
        }),
        WM_MOUSELEAVE => with(|s| { s.tracked = false; if !s.panel.keys { s.panel.hot = None; s.dirty = true; } }),
        WM_LBUTTONDOWN => with(|s| s.pressed = at(s)),
        WM_LBUTTONUP => with(|s| { let n = at(s); if n.is_some() && s.pressed.take() == n { choose(s, n.unwrap()); } }),
        WM_KEYDOWN => match wp.0 as u16 {
            0x1B => PostQuitMessage(0),
            0x0D | 0x20 => with(|s| if let Some(n) = s.panel.hot { choose(s, n); }),
            k @ (0x09 | 0x25..=0x28) => with(|s| { s.panel.step(k); s.dirty = true; }),
            _ => {}
        },
        // a click anywhere else, or another program came forward
        WM_ACTIVATE if wp.0 & 0xffff == 0 => PostQuitMessage(0),
        WM_CLOSE => PostQuitMessage(0),
        WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
} }
fn choose(s: &mut Shown, n: usize) { if n < LAST { s.panel.chosen = n; } s.done = Some(n); s.dirty = true; }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn stays_on_the_screen_beside_the_mouse() {
        let free = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(beside((960, 20), (324, 164), free, 8), (798, 28));
        assert_eq!(beside((1800, 1060), (324, 164), free, 8), (1588, 860));
        assert_eq!(beside((-1900, 500), (324, 164), RECT { left: -1920, top: 0, right: 0, bottom: 1080 }, 8), (-1912, 508));
    }
    #[test] fn every_place_is_found_and_mirrored() {
        for arabic in [false, true] {
            let p = Panel::new(Some(Mood::Read), arabic, false);
            for n in 0..=LAST { let r = p.place(n); assert!(r.x >= PAD - 0.01 && r.right() <= W - PAD + 0.01 && r.bottom() <= H - PAD + 0.01); assert_eq!(p.at(r.cx(), r.cy()), Some(n)); }
            assert_eq!(MOODS[p.chosen].0, Some(Mood::Read));
            assert_eq!(p.place(0).x < p.place(4).x, !arabic);
        }
    }
    #[test] fn arrows_walk_the_way_they_point() {
        let mut p = Panel::new(None, false, false);
        p.step(0x27); assert_eq!(p.hot, Some(0)); p.step(0x27); assert_eq!(p.hot, Some(1)); p.step(0x28); assert_eq!(p.hot, Some(LAST)); p.step(0x26); assert_eq!(p.hot, Some(0)); p.step(0x25); assert_eq!(p.hot, Some(0));
        let mut p = Panel::new(None, true, false);
        p.step(0x25); p.step(0x25); assert_eq!(p.hot, Some(1));
    }
}
