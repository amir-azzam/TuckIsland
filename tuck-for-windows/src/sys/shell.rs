//! The taskbar taken from sight with documented calls only (ShowWindow, WinEvent hooks, a hot key): nothing is loaded into
//! Explorer, nothing patched, no administrator. Auto-hide, which frees the room it took, stays with the app's `sys::taskbar`.
//! No window title is read and nothing is polled.
use crate::core::hide::{Do, Event, Front, State, step};
use std::{cell::RefCell, sync::mpsc, thread::JoinHandle};
use windows::{core::*, Win32::{Foundation::*, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

#[derive(Clone, Debug)]
pub struct Config {
    /// The window classes of the taskbars: main screen, other screens.
    pub bars: Vec<String>,
    pub overflow: String,
    /// Calls the taskbar up and sends it away.
    pub key: (HOT_KEY_MODIFIERS, u32),
    /// The guard's own: shows the taskbar and ends the hiding, also when the app hangs.
    pub rescue: (HOT_KEY_MODIFIERS, u32),
    /// A named event the guard sets when `rescue` was pressed.
    pub stop: String,
    /// Give the called taskbar the keyboard (Win+B). Off in tests.
    pub focus: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self { bars: vec!["Shell_TrayWnd".into(), "Shell_SecondaryTrayWnd".into()], overflow: "TopLevelWindowForOverflowXamlIsland".into(),
            key: (MOD_CONTROL | MOD_ALT, b'B' as u32), rescue: (MOD_CONTROL | MOD_ALT | MOD_SHIFT, b'B' as u32), stop: r"Local\TuckTaskbarStop".into(), focus: true }
    }
}

pub fn class(h: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize; String::from_utf16_lossy(&b[..n]) }
fn pid(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }

/// The taskbars there are now.
pub fn bars(cfg: &Config) -> Vec<HWND> {
    struct Look<'a> { cfg: &'a Config, found: Vec<HWND> }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let look = unsafe { &mut *(l.0 as *mut Look) };
        if look.cfg.bars.contains(&class(h)) { look.found.push(h); }
        true.into()
    }
    let mut l = Look { cfg, found: vec![] };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut l as *mut _ as isize)) };
    l.found
}

/// Never waits for Explorer. Showing is safe at any time: a taskbar that is there stays as it is.
pub fn visible(cfg: &Config, on: bool) {
    for h in bars(cfg) { unsafe { if IsWindowVisible(h).as_bool() != on { let _ = ShowWindowAsync(h, if on { SW_SHOWNA } else { SW_HIDE }); } } }
}

/// Win+B: the taskbar slides in with the keyboard on the tray.
fn focus_tray() {
    let k = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    // the keys of our own shortcut may still be down
    let keys = [k(VK_CONTROL, true), k(VK_MENU, true), k(VK_SHIFT, true), k(VK_LWIN, false), k(VIRTUAL_KEY(b'B' as u16), false), k(VIRTUAL_KEY(b'B' as u16), true), k(VK_LWIN, true)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32); }
}

// ---------------------------------------------------------------- the thread that hides

const M_SHOWN: u32 = WM_APP + 1;
const M_FRONT: u32 = WM_APP + 2;
const M_QUIT: u32 = WM_APP + 3;
const AGAIN: usize = 1;

thread_local! { static ME: RefCell<Option<(HWND, Config, u32)>> = const { RefCell::new(None) }; static EXPLORER_BACK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
fn post(h: HWND, m: u32, w: usize) { unsafe { let _ = PostMessageW(Some(h), m, WPARAM(w), LPARAM(0)); } }

unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 { return; }
    ME.with(|m| if let Some((me, cfg, _)) = &*m.borrow() && cfg.bars.contains(&class(h)) { post(*me, M_SHOWN, 0); });
}
unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    ME.with(|m| if let Some((me, cfg, shell)) = &*m.borrow() {
        let c = class(h);
        let win = unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 };
        post(*me, M_FRONT, what(cfg, &c, pid(h) == *shell, win) as usize);
    });
}
/// Explorer's folder windows are a program like any other; its menus and flyouts are part of the taskbar.
fn what(cfg: &Config, class: &str, of_shell: bool, win_key: bool) -> Front {
    let tray = cfg.bars.iter().any(|b| b == class) || class == cfg.overflow;
    if tray && win_key { Front::Called } else if tray || of_shell && class != "CabinetWClass" { Front::Shell } else { Front::Other }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let back = EXPLORER_BACK.with(|b| b.get());
    // broadcasts are sent, not posted: handed to the loop
    if (back != 0 && m == back) || m == WM_DISPLAYCHANGE || (m == WM_POWERBROADCAST && w.0 as u32 == PBT_APMRESUMEAUTOMATIC) {
        unsafe { let _ = PostMessageW(Some(h), WM_APP, WPARAM((m == back) as usize), LPARAM(0)); }
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why { /** no guard: nothing could bring it back after a crash */ NoGuard, /** another program has the key */ KeyTaken, NoWindow }

/// Hides while it lives. Dropped: the taskbar is shown again.
pub struct Hider { h: isize, thread: Option<JoinHandle<()>> }
impl Hider {
    /// `guarded`: the guard is running. `stopped` is told when the guard's key ended it.
    pub fn start(cfg: Config, guarded: bool, stopped: impl FnOnce() + Send + 'static) -> std::result::Result<Self, Why> {
        if !guarded { return Err(Why::NoGuard); }
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("taskbar-hide".into()).spawn(move || run(cfg, tx, stopped)).map_err(|_| Why::NoWindow)?;
        match rx.recv() {
            Ok(Ok(h)) => Ok(Self { h, thread: Some(thread) }),
            Ok(Err(e)) => { let _ = thread.join(); Err(e) }
            Err(_) => Err(Why::NoWindow),
        }
    }
    /// As its key does: call the taskbar up, or send it away.
    pub fn call(&self) { post(HWND(self.h as _), WM_HOTKEY, 1); }
}
impl Drop for Hider { fn drop(&mut self) { post(HWND(self.h as _), M_QUIT, 0); if let Some(t) = self.thread.take() { let _ = t.join(); } } }

struct Hook(HWINEVENTHOOK);
impl Drop for Hook { fn drop(&mut self) { if !self.0.is_invalid() { unsafe { let _ = UnhookWinEvent(self.0); } } } }
/// Watches the one process that owns the taskbar, and says whose it is.
fn hook_shown(cfg: &Config) -> (Option<Hook>, u32) {
    let shell = bars(cfg).first().map_or(0, |&h| pid(h));
    if shell == 0 { return (None, 0); }
    ME.with(|m| if let Some(me) = &mut *m.borrow_mut() { me.2 = shell; });
    (Some(Hook(unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), shell, 0, WINEVENT_OUTOFCONTEXT) })), shell)
}

/// Windows and hot keys, taken back however the thread ends, the taskbar shown first.
struct Own { h: HWND, cfg: Config, stop: HANDLE }
impl Drop for Own { fn drop(&mut self) { visible(&self.cfg, true); ME.with(|m| m.borrow_mut().take()); unsafe { let _ = UnregisterHotKey(Some(self.h), 1); let _ = DestroyWindow(self.h); let _ = CloseHandle(self.stop); } } }

fn open(cfg: &Config) -> std::result::Result<Own, Why> { unsafe {
    let inst: HINSTANCE = GetModuleHandleW(None).map_err(|_| Why::NoWindow)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("TuckTaskbarHider"), ..Default::default() });
    // top-level and never shown: only such a window hears that Explorer is back
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("TuckTaskbarHider"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None).map_err(|_| Why::NoWindow)?;
    if RegisterHotKey(Some(h), 1, cfg.key.0 | MOD_NOREPEAT, cfg.key.1).is_err() { let _ = DestroyWindow(h); return Err(Why::KeyTaken); }
    let Ok(stop) = CreateEventW(None, true, false, &HSTRING::from(&cfg.stop)) else { let _ = DestroyWindow(h); return Err(Why::NoWindow) };
    let _ = ResetEvent(stop);
    Ok(Own { h, cfg: cfg.clone(), stop })
} }

fn run(cfg: Config, ready: mpsc::Sender<std::result::Result<isize, Why>>, stopped: impl FnOnce()) {
    let own = match open(&cfg) { Ok(o) => o, Err(e) => { let _ = ready.send(Err(e)); return } };
    let h = own.h;
    EXPLORER_BACK.with(|b| b.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }));
    ME.with(|m| *m.borrow_mut() = Some((h, cfg.clone(), 0)));
    let mut shown = hook_shown(&cfg).0;
    let _front = Hook(unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT) });
    let mut state = State::Off;
    let act = |state: &mut State, e: Event| {
        let (new, d) = step(*state, e);
        *state = new;
        match d {
            Do::Nothing => {}
            Do::Hide => visible(&cfg, false),
            Do::Show => visible(&cfg, true),
            Do::Call => { visible(&cfg, true); if cfg.focus { focus_tray(); } }
        }
    };
    act(&mut state, Event::On { way_back: true });
    let _ = ready.send(Ok(h.0 as isize));
    loop {
        let r = unsafe { MsgWaitForMultipleObjectsEx(Some(&[own.stop]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if r == WAIT_OBJECT_0 { act(&mut state, Event::Off); drop(own); stopped(); return; }
        if r == WAIT_FAILED { return; }
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            match m.message {
                M_QUIT => return,
                M_SHOWN => act(&mut state, Event::Reshown),
                M_FRONT => act(&mut state, Event::Front(match m.wParam.0 { x if x == Front::Called as usize => Front::Called, x if x == Front::Shell as usize => Front::Shell, _ => Front::Other })),
                WM_HOTKEY => act(&mut state, Event::Key),
                WM_APP => {
                    if m.wParam.0 == 1 { drop(shown.take()); shown = hook_shown(&cfg).0; }
                    act(&mut state, Event::Changed);
                    // a second screen's taskbar may come a little later
                    unsafe { SetTimer(Some(h), AGAIN, 3000, None); }
                }
                WM_TIMER => { unsafe { let _ = KillTimer(Some(h), AGAIN); } if shown.is_none() { shown = hook_shown(&cfg).0; } act(&mut state, Event::Changed); }
                _ => unsafe { DispatchMessageW(&m); },
            }
        }
    }
}

// ---------------------------------------------------------------- the guard's side

/// For the guard program: waits for `parent` to end, then shows the taskbar. Until then it holds the rescue key, which
/// works also when the app hangs. `undo` puts back what else was changed (auto-hide). Every two seconds it looks whether
/// the desktop itself is still there (`sys::mend`).
pub fn guard(cfg: &Config, parent: HANDLE, mut undo: impl FnMut()) {
    use super::mend::{self, Do as Mend};
    let desk = mend::Shell::find(&cfg.bars);
    let mut watch = mend::Watch::default();
    let mut next = std::time::Instant::now();
    let key = unsafe { RegisterHotKey(None, 2, cfg.rescue.0 | MOD_NOREPEAT, cfg.rescue.1) }.is_ok();
    loop {
        let now = std::time::Instant::now();
        if let Some(d) = &desk && now >= next {
            next = now + mend::EVERY;
            match watch.look(d.sight(), now) { Mend::Nothing => {} Mend::Explorer => d.start(), Mend::Taskbar => { d.show(); undo(); } }
        }
        let wait = if desk.is_some() { next.saturating_duration_since(std::time::Instant::now()).as_millis() as u32 + 1 } else { INFINITE };
        let r = unsafe { MsgWaitForMultipleObjectsEx(Some(&[parent]), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if r == WAIT_TIMEOUT { continue; }
        if r.0 != WAIT_OBJECT_0.0 + 1 { break; }
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            if m.message != WM_HOTKEY { continue; }
            // told first, so a living app does not hide it again
            if let Ok(e) = unsafe { CreateEventW(None, true, false, &HSTRING::from(&cfg.stop)) } { unsafe { let _ = SetEvent(e); } std::thread::sleep(std::time::Duration::from_millis(200)); visible(cfg, true); undo(); unsafe { let _ = CloseHandle(e); } } else { visible(cfg, true); undo(); }
        }
    }
    // without Explorer there is no taskbar to put right: that first
    if let Some(d) = &desk { mend::last(d, &watch); }
    visible(cfg, true);
    undo();
    if key { unsafe { let _ = UnregisterHotKey(None, 2); } }
}
