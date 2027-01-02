//! Tuck away from the notch: a window just large enough for him that travels along, on a thread of its own. Both are there
//! only while he is out; at home there is nothing. The notch is not drawn again for his sake, and a busy notch does not
//! make him stumble. Where he goes and what he does is `core::life`; this only shows it.
use super::{gfx::Gfx, paint::Pen, tuck::art::{self, desk::Behind}};
use crate::{core::{hand::{Hand, Touch, on_body}, life::{Event, Frame, Life}, tuck::{Act, Body, FLOOR, HOME, Tuck}}, data::util::lock};
use std::{cell::RefCell, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering::*}}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::*}, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

// ---------------------------------------------------------------- his picture

/// The room around him in stage units, from his feet: left, up, right, down. It holds everything he brings along.
const ROOM: [f64; 4] = [34.0, 60.0, 48.0, 18.0];

/// Draws him over and over on the same small canvas.
pub struct Easel { g: Gfx, k: f64, /** his feet in the picture */ pub foot: (i32, i32) }
impl Easel {
    /// `k`: pixels of a stage unit.
    pub fn new(k: f64) -> Result<Self> {
        let g = Gfx::offscreen(((ROOM[0] + ROOM[2]) * k).ceil() as f32 + 1.0, ((ROOM[1] + ROOM[3]) * k).ceil() as f32 + 1.0, 1.0)?;
        Ok(Self { g, k, foot: ((ROOM[0] * k).round() as i32, (ROOM[1] * k).round() as i32) })
    }
    /// `at`: the part of a pixel his feet are off the grid, so that a slow way is smooth too.
    pub fn draw(&self, tuck: &Tuck, at: (f64, f64), behind: Option<Behind>) -> Result<(u32, u32, Vec<u8>)> {
        self.g.begin();
        let mut p = Pen::new(&self.g);
        p.translate(self.foot.0 as f64 + at.0 - HOME * self.k, self.foot.1 as f64 + at.1 - FLOOR * self.k);
        p.scale(self.k, self.k);
        art::paint_free(&mut p, tuck, behind);
        drop(p);
        self.g.present()?;
        self.g.pixels()
    }
}
pub fn behind(f: &Frame) -> Option<Behind> { f.behind.map(|s| Behind::Side(s as f64)) }

/// As he sits on the notch, for the moment he leaves it.
pub fn at_home() -> Tuck { let mut t = Tuck::new(); t.go(&Body { act: Act::Sit, ..Default::default() }); for _ in 0..60 { t.advance(1.0 / 60.0, 0.0, (0.0, 0.0)); } t }
/// His body for one `Frame`, moved on by `dt` seconds. True: he is still swinging, draw again.
pub fn pose(tuck: &mut Tuck, f: &Frame, dt: f64, lively: bool) -> bool {
    let mut b = f.body;
    if b.act == Act::None { b.act = Act::Sit; }
    tuck.go(&b);
    // without animations he is simply there
    if !lively { for _ in 0..60 { tuck.advance(1.0 / 30.0, 0.0, (0.0, 0.0)); } return false; }
    tuck.advance(dt, 0.0, (0.0, 0.0));
    tuck.moves((0.0, 0.0))
}

// ---------------------------------------------------------------- between the threads

struct State { life: Life, /** news for the thread */ inbox: Vec<Event>, runs: bool }
struct Shared { state: Mutex<State>, away: AtomicBool, quit: AtomicBool, island: isize, since: Instant, /** pictures drawn, and where he is: for tests */ frames: AtomicU32, at: [AtomicI32; 2], does: Mutex<Act> }
pub struct Out(Arc<Shared>);

/// The window while there is one: the island's thread tells it of the mouse.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static NEAR: AtomicBool = AtomicBool::new(false);
/// A window or the caret moved while he is out.
static LOOK: AtomicBool = AtomicBool::new(false);
const WM_NEAR: u32 = WM_APP + 30;
const WM_NEWS: u32 = WM_APP + 31;

fn post(h: isize, m: u32) { if h != 0 { unsafe { let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(0), LPARAM(0)); } } }
/// The mouse moved, anywhere. Costs next to nothing while he is at home.
pub(super) fn mouse() {
    let h = WINDOW.load(Acquire);
    if h == 0 { return; }
    let (mut p, mut r) = (POINT::default(), RECT::default());
    unsafe { if GetCursorPos(&mut p).is_err() || GetWindowRect(HWND(h as _), &mut r).is_err() { return; } }
    let near = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
    if NEAR.swap(near, AcqRel) || near { post(h, WM_NEAR); }
}
fn look(island: HWND) { if WINDOW.load(Acquire) != 0 && !LOOK.swap(true, AcqRel) { post(island.0 as isize, WM_NULL); } }
pub(super) fn windows_moved(island: HWND) { look(island); }
pub(super) fn caret_moved(island: HWND) { look(island); }
/// Did a window or the caret move since the last call?
pub fn moved() -> bool { LOOK.swap(false, AcqRel) }
/// The place around what is being typed. A program that draws its own caret tells of none.
pub fn field() -> Option<[f32; 4]> { unsafe {
    let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    GetGUIThreadInfo(0, &mut i).ok()?;
    if i.hwndCaret.is_invalid() { return None; }
    let mut p = POINT { x: i.rcCaret.left, y: i.rcCaret.top };
    if !ClientToScreen(i.hwndCaret, &mut p).as_bool() { return None; }
    let (x, y, h) = (p.x as f32, p.y as f32, (i.rcCaret.bottom - i.rcCaret.top) as f32);
    Some([x - 220.0, y - 12.0, x + 220.0, y + h + 12.0])
} }

impl Out {
    pub fn new(island: HWND) -> Self { Self(Arc::new(Shared { state: Mutex::new(State { life: Life::new(), inbox: vec![], runs: false }), away: false.into(), quit: false.into(), island: island.0 as isize, since: Instant::now(), frames: 0.into(), at: Default::default(), does: Default::default() })) }
    /// The notch does not draw him while this is true.
    pub fn away(&self) -> bool { self.0.away.load(Acquire) }
    /// What happened, in order. Starts the thread when it sends him out.
    pub fn tell(&self, news: Vec<Event>, lively: bool) {
        if news.is_empty() { return; }
        let mut s = lock(&self.0.state);
        if s.runs { s.inbox.extend(news); drop(s); post(WINDOW.load(Acquire), WM_NEWS); return; }
        // in tests and pictures there is no window to travel in
        let f = s.life.step(self.0.since.elapsed().as_secs_f64(), lively, &news);
        if !f.away || self.0.island == 0 { return; }
        s.runs = true;
        let me = self.0.clone();
        let started = std::thread::Builder::new().name("tuck-out".into()).spawn(move || {
            // whatever breaks out there, the notch has him again
            struct Home(Arc<Shared>);
            impl Drop for Home { fn drop(&mut self) { let mut s = lock(&self.0.state); if !s.runs { return; } WINDOW.store(0, Release); self.0.away.store(false, Release); s.runs = false; s.life = Life::new(); drop(s); post(self.0.island, WM_NULL); } }
            let home = Home(me.clone());
            if let Err(e) = travel(&me) { crate::note!("Tuck out: {}", e.code()); }
            drop(home);
        });
        if started.is_err() { s.runs = false; s.life = Life::new(); }
    }
    /// For tests.
    pub fn told(&self) -> (bool, String, [i32; 2], u32) { let a = &self.0; (self.away(), format!("{:?}", *lock(&a.does)), [a.at[0].load(Relaxed), a.at[1].load(Relaxed)], a.frames.load(Relaxed)) }
}
impl Drop for Out { fn drop(&mut self) { self.0.quit.store(true, Release); post(WINDOW.load(Acquire), WM_NEWS); } }

// ---------------------------------------------------------------- the window

thread_local! { static TOUCHES: RefCell<Vec<Touch>> = const { RefCell::new(vec![]) }; static MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    let touch = |f: fn(f32, f32) -> Touch| { let mut p = POINT::default(); let there = GetCursorPos(&mut p).is_ok(); if super::window::testing().is_some() { p = POINT { x: (l.0 & 0xffff) as i16 as i32, y: (l.0 >> 16 & 0xffff) as i16 as i32 }; } if there || super::window::testing().is_some() { TOUCHES.with_borrow_mut(|t| t.push(f(p.x as f32, p.y as f32))); } LRESULT(0) };
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => { SetCapture(h); touch(Touch::Down) }
        WM_MOUSEMOVE => touch(Touch::Move),
        WM_LBUTTONUP => { let r = touch(Touch::Up); let _ = ReleaseCapture(); r }
        // in tests there is no real button to keep the capture
        WM_CAPTURECHANGED if super::window::testing().is_none() => touch(|_, _| Touch::Lost),
        WM_RBUTTONUP => { MENU.set(true); LRESULT(0) }
        _ => DefWindowProcW(h, m, w, l),
    }
} }

struct Window { h: HWND, dc: HDC, map: Option<(HBITMAP, HGDIOBJ, *mut u8, (u32, u32))>, solid: bool, shown: bool }
impl Window {
    fn new() -> Result<Self> { unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: inst, lpszClassName: w!("TuckOut"), hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("TuckOut"), w!("Tuck out"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
        Ok(Self { h, dc: CreateCompatibleDC(None), map: None, solid: false, shown: false })
    } }
    fn free(&mut self) { if let Some((m, was, ..)) = self.map.take() { unsafe { SelectObject(self.dc, was); let _ = DeleteObject(m.into()); } } }
    /// Picture and place in one call: he never shows at the old place in the new pose.
    fn show(&mut self, (w, h, px): &(u32, u32, Vec<u8>), at: (i32, i32), alpha: f32) -> Result<()> { unsafe {
        if self.map.as_ref().map(|m| m.3) != Some((*w, *h)) {
            self.free();
            let look = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: *w as i32, biHeight: -(*h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let m = CreateDIBSection(Some(self.dc), &look, DIB_RGB_COLORS, &mut bits, None, 0)?;
            self.map = Some((m, SelectObject(self.dc, m.into()), bits as _, (*w, *h)));
        }
        let Some((_, _, bits, _)) = &self.map else { return Err(Error::from_hresult(E_FAIL)) };
        let _ = GdiFlush();
        std::ptr::copy_nonoverlapping(px.as_ptr(), *bits, px.len());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (alpha * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        UpdateLayeredWindow(self.h, None, Some(&POINT { x: at.0, y: at.1 }), Some(&SIZE { cx: *w as i32, cy: *h as i32 }), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA)?;
        if !self.shown { self.shown = true; let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE); }
        Ok(())
    } }
    fn hide(&mut self) { self.shown = false; unsafe { let _ = ShowWindow(self.h, SW_HIDE); } }
    /// Only his body takes the mouse; everywhere else it goes to what is below.
    fn feel(&mut self, f: &Frame, held: bool) { unsafe {
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() { return; }
        let k = f.k as f64;
        let on = held || f.alpha > 0.9 && on_body(f.body.act, (p.x as f32 - f.x) as f64 / k, (p.y as f32 - f.y) as f64 / k);
        if on == self.solid { return; }
        self.solid = on;
        let (ex, t) = (GetWindowLongPtrW(self.h, GWL_EXSTYLE), WS_EX_TRANSPARENT.0 as isize);
        SetWindowLongPtrW(self.h, GWL_EXSTYLE, if on { ex & !t } else { ex | t });
    } }
}
impl Drop for Window { fn drop(&mut self) { self.free(); unsafe { let _ = DeleteDC(self.dc); let _ = DestroyWindow(self.h); } } }

/// Until the next picture can be seen: every refresh of a 60 Hz screen, every other one of a faster screen. With no screen to
/// wait for, a sixtieth of a second.
fn beat(last: &mut Instant) {
    for _ in 0..2 { if unsafe { DwmFlush() }.is_err() || last.elapsed() > Duration::from_millis(12) { break; } }
    let gone = last.elapsed();
    if gone < Duration::from_millis(12) { std::thread::sleep(Duration::from_micros(16_600) - gone); }
    *last = Instant::now();
}

fn travel(me: &Shared) -> Result<()> { unsafe {
    let mut win = Window::new()?;
    WINDOW.store(win.h.0 as isize, Release);
    let (mut him, mut hand, mut easel): (Tuck, Hand, Option<Easel>) = (at_home(), Hand::default(), None);
    let (mut before, mut last, mut looked, mut beaten, mut rested) = (None::<Frame>, Instant::now(), Instant::now(), Instant::now(), true);
    let mut lively = super::island::lively();
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        if me.quit.load(Acquire) { return Ok(()); }
        if MENU.take() { super::window::ask_menu(HWND(me.island as _)); }
        if looked.elapsed() > Duration::from_secs(2) { looked = Instant::now(); lively = super::island::lively(); }
        let scale = before.map_or(1.0, |f| f.k / crate::core::life::UNIT);
        let touched: Vec<Event> = TOUCHES.take().into_iter().filter_map(|t| hand.does(t, scale)).collect();
        let f = {
            let mut s = lock(&me.state);
            let mut news = std::mem::take(&mut s.inbox);
            news.extend(touched);
            s.life.step(me.since.elapsed().as_secs_f64(), lively, &news)
        };
        if !f.away {
            // the notch has him before the window goes: for a picture there are two, never none
            me.away.store(false, Release); post(me.island, WM_NULL);
            beat(&mut beaten); beat(&mut beaten);
            win.hide();
            let mut s = lock(&me.state);
            if s.inbox.is_empty() { WINDOW.store(0, Release); s.runs = false; return Ok(()); }
            // something came in the last moment
            (him, hand, before, rested) = (at_home(), Hand::default(), None, true);
            continue;
        }
        let now = Instant::now();
        // after a rest the first step is one picture long
        let dt = if rested { 1.0 / 60.0 } else { (now - last).as_secs_f64().min(0.1) };
        (last, rested) = (now, false);
        let swings = pose(&mut him, &f, dt, lively);
        if swings || before != Some(f) {
            let k = f.k as f64;
            if easel.as_ref().is_none_or(|e| (e.k - k).abs() > 0.001) { easel = Some(Easel::new(k)?); }
            if let Some(e) = &easel {
                let p = e.draw(&him, ((f.x - f.x.floor()) as f64, (f.y - f.y.floor()) as f64), behind(&f))?;
                win.show(&p, (f.x.floor() as i32 - e.foot.0, f.y.floor() as i32 - e.foot.1), f.alpha)?;
            }
            me.frames.fetch_add(1, Relaxed); me.at[0].store(f.x as i32, Relaxed); me.at[1].store(f.y as i32, Relaxed); *lock(&me.does) = f.body.act;
            // from the first picture on he is not drawn in the notch any more
            if !me.away.swap(true, AcqRel) { post(me.island, WM_NULL); }
        }
        win.feel(&f, hand.holds());
        before = Some(f);
        if f.again || swings { beat(&mut beaten); continue; }
        // nothing moves: sleep until something does
        let due = { let s = lock(&me.state); if !s.inbox.is_empty() { continue; } s.life.wake().map(|t| t - me.since.elapsed().as_secs_f64()) };
        let due = [due, him.next((0.0, 0.0)).filter(|_| lively)].into_iter().flatten().fold(f64::INFINITY, f64::min);
        let wait = if due.is_finite() { (due.max(0.0) * 1000.0) as u32 + 1 } else { u32::MAX };
        MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        // the clock of his blinks went on
        rested = true;
        if lively { him.advance(now.elapsed().as_secs_f64(), 0.0, (0.0, 0.0)); }
    }
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn at_home_nothing_runs() {
        let o = Out::new(HWND::default());
        o.tell(vec![Event::Music(true), Event::Idle], true);
        assert!(!o.away() && WINDOW.load(Acquire) == 0);
    }
    #[test] fn the_room_holds_every_picture_at_every_scale() {
        for k in [1.0, 1.43, 2.86] {
            let e = Easel::new(k).unwrap();
            for act in [Act::Rain, Act::Ring, Act::Joy, Act::Dance, Act::Sleep, Act::Run, Act::Point, Act::Carried] {
                let mut t = at_home();
                for n in 0..150 {
                    t.go(&Body { act, ..Default::default() }); t.advance(1.0 / 60.0, 0.0, (0.0, 0.0));
                    if n % 10 != 0 { continue; }
                    let (w, h, px) = e.draw(&t, (0.5, 0.5), None).unwrap();
                    let clear = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] == 0;
                    assert!((0..w).all(|x| clear(x, h - 1)) && (0..h).all(|y| clear(0, y) && clear(w - 1, y)), "{act:?} is cut off at {k}");
                }
            }
        }
    }
}
