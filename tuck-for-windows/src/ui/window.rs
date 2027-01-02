//! The island's window: always on top, never takes focus, and only its drawn outline takes the mouse. It sleeps until
//! something happens: a message, a mouse move (raw input, so a still mouse costs nothing) or the scene's next deadline.
use crate::core::mood::Mood;
use super::gfx::{Gfx, Rect};
use std::{cell::{Cell, RefCell}, time::{Duration, Instant}};
use crate::data::settings::{Position, Side};
use std::path::PathBuf;
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{Com::*, DataExchange::{AddClipboardFormatListener, RegisterClipboardFormatW}, LibraryLoader::GetModuleHandleW, Memory::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
    UI::{Accessibility::*, HiDpi::*, Input::{*, KeyboardAndMouse::*}, Shell::*, WindowsAndMessaging::*}}};

/// The canvas around the island, in DIPs. The island hangs from the middle of its top edge.
pub const W: f32 = 760.0;
pub const H: f32 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input { Move, Leave, Down, Up, Right, Wheel(f32), Key(u16), Char(char) }

pub trait Scene {
    /// Mouse at `x, y` (DIPs in the canvas).
    fn input(&mut self, i: Input, x: f32, y: f32);
    /// Does the outline cover this point?
    fn hit(&self, x: f32, y: f32) -> bool;
    /// Moves on by `dt` seconds. True: draw a frame and come again at once.
    fn step(&mut self, dt: f64) -> bool;
    fn draw(&mut self, g: &Gfx);
    /// Everything the next `draw` may touch.
    fn extent(&self) -> Rect { Rect::new(0.0, 0.0, W, H) }
    /// The mouse is of no interest where it is now: looking a few times fewer is enough.
    fn far(&self) -> bool { false }
    /// When to wake although nothing happened.
    fn wake(&self) -> Option<Instant>;
    fn message(&mut self, _h: HWND, _m: u32, _w: WPARAM, _l: LPARAM) -> Option<LRESULT> { None }
    /// The mouse moved, anywhere. `under`: a program's window (not the bare desktop) is at that point.
    fn passing(&mut self, _x: f32, _y: f32, _under: bool) {}
    /// A game, a film or a show covers the island's screen, or no longer does.
    fn full_screen(&mut self, _on: bool) {}
    fn test_page(&mut self, _n: usize) {}
    fn test_fold(&mut self) {}
    /// Sends Tuck out: 0 music, 1 it ends, 2 a tick, 3 a timer, 4 a message, 5 prayer, 6 rain, 7 battery low, 8 night, 9 morning, 10 a walk, 11 a click.
    fn test_trip(&mut self, _n: usize) {}
    /// Breaks a part on purpose: 0 the island itself, 1 music, 2 sound, 3 controls, 4 notifications.
    fn test_break(&mut self, _part: usize) {}
    /// For the live test: what the island thinks, without anything private.
    fn state(&self) -> String { String::new() }
    /// A mouse button went down somewhere else.
    fn outside(&mut self) {}
    /// What was drawn is gone: draw it again.
    fn redraw(&mut self) {}
    /// Something is held over the island (what it is, when it can be told), or no longer.
    fn dropping(&mut self, _on: bool, _what: Option<Dropped>) {}
    fn dropped(&mut self, _d: Dropped) {}
    fn position(&self) -> Position { Position::default() }
    fn arabic(&self) -> bool { false }
    /// What he was told to do all the time.
    fn tuck(&self) -> Option<Mood> { None }
    fn command(&mut self, _c: Command) {}
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dropped { Files(Vec<PathBuf>), Text(String) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command { Bar, Toggle, Settings, Quit, /** what he does from now on */ Tuck(Option<Mood>) }
pub(super) const MOODS: [(Option<Mood>, &str); 5] = [(None, "Auto"), (Some(Mood::Awake), "Awake"), (Some(Mood::Dance), "Dancing"), (Some(Mood::Read), "Reading"), (Some(Mood::Nap), "Napping")];

const WM_TRAY: u32 = WM_APP + 2;
/// Only when started with TUCK_TEST=<file>: scripts/live_test.py plays the user. wParam: 1 page, 2 click, 3 wheel, 4 character,
/// 5 key, 6 fold, 7 write the state to the file, 8 press only, 9 move, 10 break a part, 11 send Tuck out. lParam: the page, the character, or x | y << 16.
const WM_TEST: u32 = WM_APP + 9;
pub(super) fn testing() -> Option<&'static std::path::Path> { static T: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new(); T.get_or_init(|| std::env::var_os("TUCK_TEST").map(PathBuf::from)).as_deref() }

/// With TUCK_BESIDE set this copy runs beside the installed one, for trying things: give it TUCK_DATA and TUCK_GUARD_DIR too.
pub fn beside() -> bool { std::env::var_os("TUCK_BESIDE").is_some() }
pub fn class() -> PCWSTR { if beside() { w!("TuckIslandBeside") } else { w!("TuckIsland") } }

/// Between two looks at a mouse that is far away.
const REST: Duration = Duration::from_millis(12);

struct Win { scene: Box<dyn Scene>, pending: Vec<(Input, f32, f32)>, over: bool, down: bool, scale: f32 }

/// What messages leave for the loop. Not in `Win`: a message can arrive while the scene is at work, and must not be lost.
#[derive(Default)]
struct Flags { /** the longest the loop was away from Windows' messages since the last `state`, in ms */ away: Cell<u32>, /** the longest single step of it, and when the last one ended */ slowest: Cell<(u32, &'static str)>, /** if that was a message: which */ message: Cell<(u32, u32, u32)>, since: Cell<Option<Instant>>, pressed: Cell<bool>, look: Cell<bool>, rebuild: Cell<bool>, replace: Cell<bool>, lost: Cell<bool>, high: Cell<u32>, before: Cell<isize>, scale: Cell<f32> }
thread_local! { static FLAGS: Flags = Flags::default(); }
fn flag<R>(f: impl FnOnce(&Flags) -> R) -> R { FLAGS.with(f) }
thread_local! { static WIN: RefCell<Option<Win>> = const { RefCell::new(None) }; }

thread_local! { static TASKBAR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }

fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> { WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f))) }

fn local(h: HWND, scale: f32) -> (f32, f32) { unsafe {
    let mut p = POINT::default(); let mut r = RECT::default();
    let _ = GetCursorPos(&mut p); let _ = GetWindowRect(h, &mut r);
    ((p.x - r.left) as f32 / scale, (p.y - r.top) as f32 / scale)
} }

/// On the outline the window takes the mouse, anywhere else the mouse goes to what is under it.
fn track(h: HWND) {
    with(|w| {
        let (x, y) = local(h, w.scale);
        super::dock::mouse();
        super::out::mouse();
        let near = x > -100.0 && y > -100.0 && x < W + 100.0 && y < H + 100.0;
        w.scene.passing(x, y, near && under(h));
        let over = w.down || w.scene.hit(x, y);
        if over != w.over {
            w.over = over;
            unsafe {
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE); let t = WS_EX_TRANSPARENT.0 as isize;
                SetWindowLongPtrW(h, GWL_EXSTYLE, if over { ex & !t } else { ex | t });
            }
            if !over { w.pending.push((Input::Leave, x, y)); }
        }
        if over { w.pending.push((Input::Move, x, y)); }
    });
}

extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if testing().is_none() { return heard(h, m, wp, lp); }
    let t = Instant::now();
    let r = heard(h, m, wp, lp);
    let ms = t.elapsed().as_millis() as u32;
    flag(|f| if ms > f.message.get().0 { f.message.set((ms, m, wp.0 as u32)); });
    r
}
fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    if let Some(Some(r)) = with(|w| w.scene.message(h, m, wp, lp)) { return r; }
    let push = |i| { with(|w| { let (x, y) = local(h, w.scale); w.pending.push((i, x, y)); }); };
    match m {
        WM_INPUT => {
            flag(|f| f.look.set(true));
            let mut d = RAWINPUT::default(); let mut n = size_of::<RAWINPUT>() as u32;
            if GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(&mut d as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32) != u32::MAX
                && d.header.dwType == RIM_TYPEMOUSE.0 && d.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 { flag(|f| f.pressed.set(true)); }
        }
        WM_MOUSEMOVE => flag(|f| f.look.set(true)),
        WM_KILLFOCUS => flag(|f| f.lost.set(true)),
        // Alt+F4 while a field has the keyboard is not meant for the island
        WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_CLOSE as usize => {}
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => { super::menu::close(); SetCapture(h); with(|w| w.down = true); push(Input::Down); }
        WM_LBUTTONUP => { push(Input::Up); with(|w| w.down = false); let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => { if with(|w| std::mem::take(&mut w.down)) == Some(true) { push(Input::Leave); } }
        WM_RBUTTONUP => push(Input::Right),
        WM_MOUSEWHEEL => push(Input::Wheel((wp.0 >> 16) as i16 as f32 / 120.0)),
        WM_KEYDOWN => push(Input::Key(wp.0 as u16)),
        WM_CHAR => match wp.0 as u32 {
            // an emoji comes in two halves
            h @ 0xD800..=0xDBFF => flag(|f| f.high.set(h)),
            l => { let h = flag(|f| f.high.take()); let c = if (0xDC00..=0xDFFF).contains(&l) { 0x10000 + ((h.wrapping_sub(0xD800) & 0x3ff) << 10) + (l - 0xDC00) } else { l }; if let Some(c) = char::from_u32(c) { push(Input::Char(c)); } }
        },
        WM_SETCURSOR => { let _ = SetCursor(LoadCursorW(None, IDC_ARROW).ok()); return LRESULT(1); }
        WM_DPICHANGED | WM_DISPLAYCHANGE => flag(|f| f.rebuild.set(true)),
        WM_SETTINGCHANGE => flag(|f| f.replace.set(true)),
        WM_HOTKEY => { with(|w| w.scene.command(if wp.0 == 1 { Command::Bar } else { Command::Toggle })); }
        WM_TRAY => match lp.0 as u32 & 0xffff { WM_LBUTTONUP => { with(|w| w.scene.command(Command::Toggle)); } WM_RBUTTONDOWN => super::menu::pressed(), WM_RBUTTONUP | WM_CONTEXTMENU => menu(h), _ => {} },
        WM_MENU => { with(|w| w.scene.command(match wp.0.checked_sub(10).and_then(|n| MOODS.get(n)) { Some(m) => Command::Tuck(m.0), None => Command::Settings })); }
        WM_CLOSE => PostQuitMessage(0),
        WM_TEST if testing().is_some() => { with(|w| {
            let (l, x, y) = (lp.0 as u32, (lp.0 & 0xffff) as i16 as f32, (lp.0 >> 16 & 0xffff) as i16 as f32);
            match wp.0 {
                1 => w.scene.test_page(l as usize),
                2 => w.pending.extend([(Input::Down, x, y), (Input::Up, x, y)]), 8 => w.pending.push((Input::Down, x, y)), 9 => w.pending.push((Input::Move, x, y)),
                3 => w.pending.extend([(Input::Move, W / 2.0, 100.0), (Input::Wheel(l as i32 as f32), W / 2.0, 100.0)]),
                4 => w.pending.extend(char::from_u32(l).map(|c| (Input::Char(c), 0.0, 0.0))), 5 => w.pending.push((Input::Key(l as u16), 0.0, 0.0)), 6 => w.pending.push((Input::Leave, 0.0, 0.0)),
                10 => w.scene.test_break(l as usize), 11 => w.scene.test_trip(l as usize),
                7 => { let _ = std::fs::write(testing().unwrap(), w.scene.state()); }
                _ => {}
            }
        }); }
        _ if m != 0 && m == TASKBAR.with(|t| t.get()) => tray(h, true),   // Explorer restarted
        WM_DESTROY => {}
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    if m == WM_INPUT { return DefWindowProcW(h, m, wp, lp); }
    LRESULT(0)
} }

/// The screen the island belongs to: by name, else the main one.
pub(super) fn screen(name: Option<&str>) -> (HMONITOR, MONITORINFOEXW) { unsafe {
    extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m); } true.into() }
    let mut all: Vec<HMONITOR> = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
    let all: Vec<_> = all.into_iter().map(|m| (m, info(m))).collect();
    all.iter().find(|a| name.is_some_and(|n| n == device(&a.1))).or_else(|| all.iter().find(|a| a.1.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0)).or(all.first()).copied()
        .unwrap_or_else(|| { let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY); (m, info(m)) })
} }
pub(super) fn info(m: HMONITOR) -> MONITORINFOEXW { unsafe { let mut i = MONITORINFOEXW::default(); i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32; let _ = GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO); i } }
fn device(i: &MONITORINFOEXW) -> String { let n = i.szDevice.iter().position(|c| *c == 0).unwrap_or(32); String::from_utf16_lossy(&i.szDevice[..n]) }

/// Every screen: left, top, right, bottom in pixels, and its scale.
pub(super) fn screens() -> Vec<([f32; 4], f32)> { unsafe {
    extern "system" fn each(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL { unsafe {
        let (mut dx, mut dy) = (96, 96); let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = *r; (*(l.0 as *mut Vec<([f32; 4], f32)>)).push(([r.left as f32, r.top as f32, r.right as f32, r.bottom as f32], dx as f32 / 96.0)); true.into()
    } }
    let mut all = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
    all
} }

/// Puts the canvas where the settings say. Gives the scale of that screen.
fn place(h: HWND, p: &Position) -> f32 { unsafe {
    let (m, i) = screen(p.monitor.as_deref());
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let scale = dx as f32 / 96.0;
    let (w, hh) = ((W * scale).ceil() as i32, (H * scale).ceil() as i32);
    let (full, work) = (i.monitorInfo.rcMonitor, i.monitorInfo.rcWork);
    // the open island stays on the screen wherever it is parked
    let along = |a: i32, b: i32, open: f32| { let half = (open * scale / 2.0) as i32 + 4; (a + ((b - a) as f32 * p.offset.clamp(0.0, 1.0)) as i32).clamp(a + half, (b - half).max(a + half)) };
    let (x, y) = match p.side {
        Side::Top => (along(full.left, full.right, 460.0) - w / 2, full.top),
        Side::Bottom => (along(full.left, full.right, 460.0) - w / 2, work.bottom - hh),
        Side::Left => (work.left, along(full.top, full.bottom, 470.0) - hh / 2),
        Side::Right => (work.right - w, along(full.top, full.bottom, 470.0) - hh / 2),
    };
    // the open menu stays above
    let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, hh, if super::menu::is_open() { SWP_NOACTIVATE | SWP_NOZORDER } else { SWP_NOACTIVATE });
    flag(|f| f.scale.set(scale));
    scale
} }
pub(super) fn scale() -> f32 { flag(|f| f.scale.get()) }
/// The settings moved the island.
pub fn moved() { flag(|f| f.replace.set(true)); }
pub(super) fn longest_away() -> (u32, String, u32) { let (a, (s, n), m) = (flag(|f| f.away.take()), flag(|f| f.slowest.take()), flag(|f| f.message.take())); (a, format!("{n} (slowest message {:#x} {}: {} ms)", m.1, m.2, m.0), s) }
/// For the live test: the step called `name` ends here. The longest one is remembered.
pub(super) fn step(name: &'static str) {
    if testing().is_none() { return; }
    flag(|f| { let now = Instant::now(); let ms = f.since.replace(Some(now)).map_or(0, |s| (now - s).as_millis() as u32); if ms > f.slowest.get().0 { f.slowest.set((ms, name)); } });
}
/// This thread draws what moves under his eyes: when others keep every core busy it still gets its few milliseconds in time. At rest it
/// does nothing, so it takes nothing from anybody.
pub(super) fn draws() { unsafe { use windows::Win32::System::Threading::*; let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL); } }
/// Look where the mouse is although it did not move.
pub fn look_again() { flag(|f| f.look.set(true)); }
/// Another program took the keyboard since the last call.
pub fn lost_keyboard() -> bool { flag(|f| f.lost.take()) }

/// While dragged: the point it was taken by stays under the mouse.
pub fn follow(h: HWND, by: (f32, f32)) { unsafe {
    let s = flag(|f| f.scale.get());   // the canvas keeps its scale until it is let go
    let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
    let _ = SetWindowPos(h, None, p.x - (by.0 * s) as i32, p.y - (by.1 * s) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
} }
/// The notch stays on the top edge of the screen it was on, whatever the hand does.
pub fn follow_along(h: HWND, by: f32) { unsafe {
    let (s, mut p, mut r) = (flag(|f| f.scale.get()), POINT::default(), RECT::default());
    let _ = GetCursorPos(&mut p); let _ = GetWindowRect(h, &mut r);
    let _ = SetWindowPos(h, None, p.x - (by * s) as i32, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
} }
/// Let go: the top edge of the screen under the mouse.
pub fn nearest_along() -> Option<Position> { unsafe {
    let mut p = POINT::default(); GetCursorPos(&mut p).ok()?;
    let i = info(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST));
    let r = i.monitorInfo.rcMonitor;
    let o = (p.x - r.left) as f32 / (r.right - r.left).max(1) as f32;
    Some(Position { monitor: Some(device(&i)), side: Side::Top, offset: if (o - 0.5).abs() < 0.08 { 0.5 } else { o.clamp(0.0, 1.0) } })
} }
/// Let go: the nearest edge of the screen under the mouse. Near the middle of an edge it snaps to it.
pub fn nearest(_h: HWND) -> Option<Position> { unsafe {
    let mut p = POINT::default(); GetCursorPos(&mut p).ok()?;
    let i = info(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST));
    let r = i.monitorInfo.rcMonitor;
    let (fx, fy) = ((p.x - r.left) as f32 / (r.right - r.left) as f32, (p.y - r.top) as f32 / (r.bottom - r.top) as f32);
    let (side, offset) = edge(fx, fy);
    Some(Position { monitor: Some(device(&i)), side, offset })
} }
fn edge(fx: f32, fy: f32) -> (Side, f32) {
    let (side, o) = [(Side::Top, fy, fx), (Side::Bottom, 1.0 - fy, fx), (Side::Left, fx, fy), (Side::Right, 1.0 - fx, fy)].into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|e| (e.0, e.2)).unwrap();
    (side, if (o - 0.5).abs() < 0.08 { 0.5 } else { o.clamp(0.0, 1.0) })
}

/// Is a program's window at the mouse, not counting ours and the desktop?
fn under(ours: HWND) -> bool { unsafe {
    let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
    let at = GetAncestor(WindowFromPoint(p), GA_ROOT);
    if at == ours || at.is_invalid() { return false; }
    let mut b = [0u16; 32]; let n = GetClassNameW(at, &mut b) as usize;
    !matches!(&*String::from_utf16_lossy(&b[..n]), "Progman" | "WorkerW" | "Shell_TrayWnd")
} }

/// Does a program cover the island's whole screen? Looks at the topmost real window in the middle of that screen, so a
/// film there counts also while the user works on another screen.
fn covered(ours: HWND) -> bool { unsafe {
    if matches!(SHQueryUserNotificationState(), Ok(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)) { return true; }
    let i = info(MonitorFromWindow(ours, MONITOR_DEFAULTTONEAREST)).monitorInfo.rcMonitor;
    let (cx, cy) = ((i.left + i.right) / 2, (i.top + i.bottom) / 2);
    let mut h = GetTopWindow(None).unwrap_or_default();
    for _ in 0..1000 {
        if h.is_invalid() { return false; }
        let at = h;
        h = GetWindow(at, GW_HWNDNEXT).unwrap_or_default();
        let ex = GetWindowLongPtrW(at, GWL_EXSTYLE) as u32;
        if at == ours || !IsWindowVisible(at).as_bool() || IsIconic(at).as_bool() || ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 { continue; }
        let mut r = RECT::default();
        if GetWindowRect(at, &mut r).is_err() || cx < r.left || cx >= r.right || cy < r.top || cy >= r.bottom { continue; }
        let mut cloaked = 0u32;
        use windows::Win32::Graphics::Dwm::*;
        if DwmGetWindowAttribute(at, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 { continue; }
        let mut b = [0u16; 64]; let n = GetClassNameW(at, &mut b) as usize;
        if matches!(&*String::from_utf16_lossy(&b[..n]), "Progman" | "WorkerW") { return false; }
        if matches!(&*String::from_utf16_lossy(&b[..n]), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame") { continue; }
        // a maximised window with a title bar covers the screen too when the taskbar hides itself
        let framed = IsZoomed(at).as_bool() && GetWindowLongPtrW(at, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        return !framed && r.left <= i.left && r.top <= i.top && r.right >= i.right && r.bottom >= i.bottom;
    }
    false
} }

/// The same for the dock, which is told right after the island was looked after: on one screen the answer is there already.
pub(super) fn covered_too(dock: HWND, island: HWND) -> bool {
    if unsafe { MonitorFromWindow(dock, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST) } { COVERED.load(std::sync::atomic::Ordering::Acquire) } else { covered(dock) }
}
/// Is something over the whole of the island's screen? Asked on a thread of its own, which hears when windows come and go:
/// Windows may take a second to answer (it asks Explorer), and nobody may wait for that with a hand on the island.
struct Cover { thread: u32 }
static COVERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! { static HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) }; static LOOK: Cell<bool> = const { Cell::new(true) }; }
thread_local! { static OURS: Cell<isize> = const { Cell::new(0) }; }
fn ours_now() -> HWND { HWND(OURS.with(|o| o.get()) as _) }
/// Another window came to the front, or the one in front changed its size (F11).
extern "system" fn front(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) { unsafe {
    if e == EVENT_SYSTEM_FOREGROUND {
        let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
        let old = HOOK.with(|k| k.replace(if pid != 0 && pid != std::process::id() { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(front), pid, 0, WINEVENT_OUTOFCONTEXT) } else { HWINEVENTHOOK::default() }));
        if !old.is_invalid() { let _ = UnhookWinEvent(old); }
    } else if object == OBJID_CARET.0 { return super::out::caret_moved(ours_now()); }
    else if object != OBJID_WINDOW.0 || h != GetForegroundWindow() { return; }
    LOOK.with(|l| l.set(true));
} }
impl Cover {
    fn watch(ours: HWND) -> Self {
        let (h, (tell, told)) = (ours.0 as isize, std::sync::mpsc::channel());
        crate::keep::keep("cover", move || unsafe {
            let ours = HWND(h as _);
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);   // from here on it can be sent messages
            let _ = tell.send(windows::Win32::System::Threading::GetCurrentThreadId());
            struct Hooks(HWINEVENTHOOK);
            impl std::ops::Drop for Hooks { fn drop(&mut self) { unsafe { let _ = UnhookWinEvent(self.0); let old = HOOK.with(|k| k.replace(Default::default())); if !old.is_invalid() { let _ = UnhookWinEvent(old); } } } }
            OURS.with(|o| o.set(h));
            let _hooks = Hooks(SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT));
            front(_hooks.0, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow(), 0, 0, 0, 0);
            loop {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { return; } if m.message == WM_LOOK { LOOK.with(|l| l.set(true)); } DispatchMessageW(&m); }
                if LOOK.with(|l| l.replace(false)) {
                    let on = covered(ours);
                    if COVERED.swap(on, std::sync::atomic::Ordering::AcqRel) != on { let _ = PostMessageW(Some(ours), WM_NULL, WPARAM(0), LPARAM(0)); }
                    super::dock::windows_moved();
                    super::out::windows_moved(ours);
                    // a window being dragged tells of every step
                    std::thread::sleep(Duration::from_millis(80));
                    continue;
                }
                MsgWaitForMultipleObjectsEx(None, u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        });
        Self { thread: told.recv_timeout(Duration::from_secs(2)).unwrap_or(0) }
    }
    /// The island moved to another screen.
    fn look(&self) { if self.thread != 0 { unsafe { let _ = PostThreadMessageW(self.thread, WM_LOOK, WPARAM(0), LPARAM(0)); } } }
    fn over(&self) -> bool { COVERED.load(std::sync::atomic::Ordering::Acquire) }
}
impl std::ops::Drop for Cover { fn drop(&mut self) { if self.thread != 0 { unsafe { let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)); } } } }
const WM_LOOK: u32 = WM_APP + 4;

/// Seconds since the last key or mouse move.
pub fn idle() -> f64 { unsafe {
    let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if GetLastInputInfo(&mut l).as_bool() { windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(l.dwTime) as f64 / 1000.0 } else { 0.0 }
} }
/// Does Windows show 24-hour time?
pub fn clock_24h() -> bool { unsafe {
    use windows::Win32::Globalization::*;
    let mut b = [0u16; 32];
    let n = GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut b)) as usize;
    n == 0 || String::from_utf16_lossy(&b[..n.min(32)]).contains('H')
} }
/// Dropped text as an address: itself when it is one, a search for it otherwise. Never anything but http(s).
pub fn web_address(t: &str) -> String {
    let t = t.trim();
    let low = t.to_ascii_lowercase();
    if (low.starts_with("https://") || low.starts_with("http://")) && !t.contains(char::is_whitespace) { return t.into(); }
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let ends = host.rsplit('.').next().unwrap_or("");
    if !t.contains(char::is_whitespace) && !t.contains('@') && !t.contains('\\') && !host.contains(':') && host.contains('.') && !host.starts_with('.') && ends.len() >= 2 && ends.chars().all(|c| c.is_ascii_alphabetic()) { return format!("https://{t}"); }
    let q: String = t.chars().take(400).collect::<String>().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("https://www.google.com/search?q={q}")
}

/// Opens the menu as soon as the scene has finished what it is doing.
pub fn ask_menu(h: HWND) { unsafe { let _ = PostMessageW(Some(h), WM_TRAY, WPARAM(0), LPARAM(WM_RBUTTONUP as isize)); } }
/// The small menu: right click on the island or its tray icon.
fn menu(h: HWND) {
    let (arabic, now) = with(|w| (w.scene.arabic(), w.scene.tuck())).unwrap_or_default();
    super::menu::open(h, now, arabic, super::island::lively());
}
/// What was picked there: 2 the settings, 10 and on one of `MOODS`.
pub(super) const WM_MENU: u32 = WM_APP + 3;

/// On a thread of its own: Windows waits for the taskbar to answer, for seconds when Explorer is busy or starting anew.
fn tray(h: HWND, add: bool) {
    if !add { tray_now(h, false); return; }
    let to = h.0 as isize;
    let _ = std::thread::Builder::new().name("tray".into()).spawn(move || for wait in [0, 2, 5, 15] {
        std::thread::sleep(Duration::from_secs(wait));
        if tray_now(HWND(to as _), true) { return; }   // a taskbar that is only just there may refuse at first
    });
}
fn tray_now(h: HWND, add: bool) -> bool { unsafe {
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
    if !add { return Shell_NotifyIconW(NIM_DELETE, &d).as_bool(); }
    let inst = GetModuleHandleW(None).unwrap_or_default();
    d.hIcon = LoadIconW(Some(inst.into()), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
    for (a, b) in d.szTip.iter_mut().zip("Tuck".encode_utf16()) { *a = b; }
    // it may be there already: then only its picture and window are set again
    Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool()
} }

/// Links, text and files dropped on the island.
#[implement(IDropTarget)]
struct Drop {}
impl Drop {
    fn read(o: &IDataObject) -> Option<Dropped> { unsafe {
        let get = |f: u16| { let e = FORMATETC { cfFormat: f, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }; o.GetData(&e).ok() };
        if let Some(mut m) = get(CF_HDROP.0) {
            let d = HDROP(m.u.hGlobal.0);
            let n = DragQueryFileW(d, u32::MAX, None);
            let f = (0..n.min(200)).map(|i| { let l = DragQueryFileW(d, i, None) as usize; let mut b = vec![0u16; l + 1]; DragQueryFileW(d, i, Some(&mut b)); PathBuf::from(String::from_utf16_lossy(&b[..l])) }).collect::<Vec<_>>();
            ReleaseStgMedium(&mut m);
            if !f.is_empty() { return Some(Dropped::Files(f)); }
        }
        let url = RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16;
        for f in [url, CF_UNICODETEXT.0] {
            if let Some(mut m) = get(f) {
                let p = GlobalLock(m.u.hGlobal) as *const u16;
                let t = if p.is_null() { String::new() } else { let all = std::slice::from_raw_parts(p, GlobalSize(m.u.hGlobal) / 2); String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]) };
                let _ = GlobalUnlock(m.u.hGlobal);
                ReleaseStgMedium(&mut m);
                if !t.trim().is_empty() { return Some(Dropped::Text(t)); }
            }
        }
        None
    } }
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for Drop_Impl {
    fn DragEnter(&self, o: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> { let d = o.ok().ok().and_then(Drop::read); with(|w| w.scene.dropping(true, d)); unsafe { *e = DROPEFFECT_COPY & *e | DROPEFFECT_LINK & *e; } Ok(()) }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { *e = if (*e & DROPEFFECT_COPY).0 != 0 { DROPEFFECT_COPY } else { *e & DROPEFFECT_LINK }; } Ok(()) }
    fn DragLeave(&self) -> Result<()> { with(|w| w.scene.dropping(false, None)); Ok(()) }
    fn Drop(&self, o: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let d = o.ok().ok().and_then(Drop::read);
        with(|w| match d { Some(d) => w.scene.dropped(d), None => w.scene.dropping(false, None) });
        unsafe { *e = if (*e & DROPEFFECT_COPY).0 != 0 { DROPEFFECT_COPY } else { *e & DROPEFFECT_LINK }; }
        Ok(())
    }
}

/// Opens the window and runs until it is closed. `make` gets the window handle.
pub fn run(make: impl FnOnce(HWND) -> Box<dyn Scene>) -> Result<()> { unsafe {
    // it does little and must answer a hand at once, also while a render fills the processor
    { use windows::Win32::System::Threading::*; let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL); }
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let cls = class();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: cls, ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        cls, w!("Tuck"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
    RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32)?;
    let _ = OleInitialize(None);
    draws();
    let scene = make(h);
    let mut scale = place(h, &scene.position());
    WIN.with(|w| *w.borrow_mut() = Some(Win { scene, pending: vec![], over: false, down: false, scale }));
    look_again();
    TASKBAR.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
    tray(h, true);
    let _ = AddClipboardFormatListener(h);
    let _ = RegisterHotKey(Some(h), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32);
    let _ = RegisterHotKey(Some(h), 2, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'I' as u32);
    let target: IDropTarget = Drop {}.into();
    let _ = RegisterDragDrop(h, &target);
    let cover = Cover::watch(h);
    let mut full = false;
    let mut gfx = Some(Gfx::new(h, W, H, scale)?);
    let mut retry = Instant::now();
    let mut last = Instant::now();
    let (mut running, mut shown) = (false, false);
    let mut busy = Instant::now();
    let worked = |since: &mut Instant| { let ms = since.elapsed().as_millis() as u32; *since = Instant::now(); flag(|f| f.away.set(f.away.get().max(ms))); };
    'all: loop {
        let mut m = MSG::default();
        // in a flood of news there is still a picture now and then: the rest waits its turn
        let turn = Instant::now();
        while turn.elapsed() < Duration::from_millis(8) && PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT { break 'all; }
            step("waiting messages");
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
            step("a message");
        }
        step("waiting messages");
        if flag(|f| f.look.take()) { track(h); }
        step("mouse");
        if flag(|f| f.pressed.take()) { super::dock::pressed(); with(|w| if !w.over { w.scene.outside(); }); }
        if cover.over() != full { full = !full; with(|w| w.scene.full_screen(full)); }
        let held = with(|w| w.down).unwrap_or(false);   // not under the user's hand
        let replace = !held && flag(|f| f.replace.take());
        let mut rebuild = !held && flag(|f| f.rebuild.take());
        let elsewhere = replace || rebuild;
        if replace && !rebuild {
            let p = with(|w| w.scene.position()).unwrap_or_default();
            rebuild = place(h, &p) != scale;
        }
        if rebuild {
            let p = with(|w| w.scene.position()).unwrap_or_default();
            scale = place(h, &p);
            with(|w| w.scale = scale);
            gfx = None;
        }
        if elsewhere { cover.look(); }
        // the window takes a new surface only after the old one is gone; right after a wake the card may not be ready
        if gfx.is_none() && Instant::now() >= retry {
            match Gfx::new(h, W, H, scale) { Ok(g) => { gfx = Some(g); with(|w| w.scene.redraw()); } Err(_) => retry = Instant::now() + Duration::from_millis(500) }
        }
        let now = Instant::now();
        // after a rest the first step is one frame long, not the whole rest
        let dt = if running { (now - last).as_secs_f64() } else { 1.0 / 60.0 };
        last = now;
        running = with(|w| { for (i, x, y) in std::mem::take(&mut w.pending) { w.scene.input(i, x, y); } w.scene.step(dt) }).unwrap_or(false);
        step("scene");
        if let (true, Some(g)) = (running, gfx.as_mut()) {
            g.rtl = with(|w| w.scene.arabic()).unwrap_or(false);
            with(|w| { g.begin_in(w.scene.extent()); w.scene.draw(g); });
            step("drawing");
            if g.present().is_err() { gfx = None; retry = Instant::now() + Duration::from_millis(200); }
            else if !shown { shown = true; let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
            // the outline moved under a still mouse
            track(h);
            worked(&mut busy);
        } else {
            let wait = with(|w| w.scene.wake()).flatten().map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
            let wait = if gfx.is_none() { wait.min(retry.saturating_duration_since(Instant::now()).as_millis() as u32 + 1) } else { wait };
            step("rest");
            worked(&mut busy);
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            busy = Instant::now();
            flag(|f| f.since.set(Some(busy)));
            // a gaming mouse reports a thousand times a second, from every corner of every screen: far away they are taken together
            if with(|w| w.scene.far()) == Some(true) && now.elapsed() < REST {
                // but the next picture comes in time
                let due = with(|w| w.scene.wake()).flatten().map_or(REST, |t| t.saturating_duration_since(Instant::now()));
                std::thread::sleep(REST.min(due));
            }
        }
    }
    crate::keep::leaving();
    let _ = RevokeDragDrop(h);
    tray(h, false);
    drop(cover);
    drop(WIN.with(|w| w.borrow_mut().take()));
    let _ = DestroyWindow(h);
    Ok(())
} }

/// Text from the clipboard.
pub fn paste() -> Option<String> { unsafe {
    use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT};
    OpenClipboard(None).ok()?;
    let text = (|| {
        let h = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let p = GlobalLock(h) as *const u16;
        if p.is_null() { return None; }
        let most = GlobalSize(h) / 2;
        let all = std::slice::from_raw_parts(p, most);
        let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(most)]);
        let _ = GlobalUnlock(h);
        Some(s)
    })();
    let _ = CloseClipboard();
    text
} }

/// Windows lets only the program that got the last input take the front: a hotkey or a click was ours.
fn take_front(h: HWND) { unsafe {
    let f = GetForegroundWindow();
    let mut pid = 0; GetWindowThreadProcessId(f, Some(&mut pid));
    if pid != std::process::id() { flag(|x| x.before.set(f.0 as isize)); }
    let _ = SetForegroundWindow(h);
} }
/// Back to the program the user was in, unless they went elsewhere themselves.
fn give_front(h: HWND) { unsafe {
    let b = HWND(flag(|f| f.before.take()) as _);
    if GetForegroundWindow() == h && !b.is_invalid() && IsWindow(Some(b)).as_bool() { let _ = SetForegroundWindow(b); }
} }

/// Takes the keyboard for a text field, or gives it up.
pub fn keyboard(h: HWND, on: bool) { unsafe {
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE); let n = WS_EX_NOACTIVATE.0 as isize;
    SetWindowLongPtrW(h, GWL_EXSTYLE, if on { ex & !n } else { ex | n });
    if on { take_front(h); let _ = SetFocus(Some(h)); flag(|f| f.lost.set(false)); } else { give_front(h); }
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn dropped_text_becomes_a_safe_address() {
        assert_eq!("https://example.com/a", web_address(" https://example.com/a "));
        assert_eq!("https://github.com/x/y", web_address("github.com/x/y"));
        for t in ["two words", "javascript:alert(1)", "file:///C:/x", "C:\\x.exe", "me@example.com", "3.14", "قهوة", "..", "http://a b"] { assert!(web_address(t).starts_with("https://www.google.com/search?q="), "{t} {}", web_address(t)); }
    }
    #[test] fn lets_go_at_the_nearest_edge() {
        assert_eq!((Side::Top, 0.5), edge(0.52, 0.03));
        assert_eq!((Side::Right, 0.8), edge(0.99, 0.8));
        assert_eq!((Side::Bottom, 0.2), edge(0.2, 0.9));
    }
}
