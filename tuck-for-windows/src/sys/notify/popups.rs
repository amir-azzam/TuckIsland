//! Keeps Windows' own notification popups unseen and click-through, and makes sure they always come back.
//!
//! The popup is one long-lived window of ShellExperienceHost. We make it a layered window with alpha 0. Four things
//! undo that: turning it off, dropping, `restore` (start, panic hook), and a watchdog process that outlives us. With no
//! watchdog running, nothing is hidden.
//!
//! The watchdog is a program of its own (`src/bin/tuck-guard.rs`), carried inside ours and written beside the user's data, and is not our child, so ending every "tuck.exe" at once,
//! or Tuck with all its children, leaves it alive to do its work.
use std::{cell::{Cell, RefCell}, os::windows::{io::IntoRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, OnceLock, atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst}, mpsc}, thread::JoinHandle, time::Duration};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::*, SystemInformation::GetTickCount64, Threading::*}, UI::{Accessibility::*, WindowsAndMessaging::*}}};

/// First argument of the watchdog's command line.
pub const WATCHDOG_ARG: &str = "--tuck-popup-watchdog";
/// Starts the watchdog and ends, with the watchdog's process id as exit code. So the watchdog has no living parent.
const START_ARG: &str = "--tuck-popup-watchdog-start";
const PUT_BACK_ARG: &str = "--tuck-put-back";
const WATCHDOG_ENV: &str = "TUCK_POPUP_WATCHDOG";
const CLASS: PCWSTR = w!("Windows.UI.Core.CoreWindow");
/// Longer than this without one good read of the notification list: the island is not showing them, so Windows must.
const READ_LIMIT_MS: u64 = 45_000;

/// What the app asked for. `restore` clears it.
static WANT: AtomicBool = AtomicBool::new(false);
/// Tick count of the last good read of the notification list; 0: not reading.
static LAST_READ: AtomicU64 = AtomicU64::new(0);
/// A watchdog is watching over us now.
static GUARDED: AtomicBool = AtomicBool::new(false);
pub fn guarded() -> bool { GUARDED.load(SeqCst) }
static ON_GUARD: OnceLock<fn()> = OnceLock::new();
/// Runs whenever the watchdog is lost or is there again. One for the program.
pub fn on_guard(f: fn()) { let _ = ON_GUARD.set(f); }
pub fn overdue() -> bool { let l = LAST_READ.load(SeqCst); l != 0 && unsafe { GetTickCount64() }.saturating_sub(l) >= READ_LIMIT_MS }
pub fn reading(ok: bool) { LAST_READ.store(if ok { unsafe { GetTickCount64() }.max(1) } else { 0 }, SeqCst) }

// ---------------------------------------------------------------- which window

/// A CoreWindow of ShellExperienceHost, as far as picking needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate { pub title: String, pub w: i32, pub h: i32, pub topmost: bool, pub screen_w: i32, pub screen_h: i32 }

/// Is this the toast popup? `names`: what this Windows calls it, in the user's language; empty if we could not find out.
pub fn is_popup(c: &Candidate, names: &[String]) -> bool {
    if c.title.is_empty() { return false; }
    if !names.is_empty() { return names.contains(&c.title); }
    // No name to go by. The popup is a small card; Notification Center and the other flyouts are tall or wide.
    // The two English names are certain either way.
    match c.title.as_str() { "New notification" | "New notifications" => return true, "Notification Center" | "Quick settings" => return false, _ => {} }
    c.topmost && c.w > 0 && c.h > 0 && c.w * 2 < c.screen_w && c.h * 3 < c.screen_h
}

/// The popup's title comes from this string table, so it is right in every language.
fn names() -> &'static [String] {
    static N: OnceLock<Vec<String>> = OnceLock::new();
    N.get_or_init(|| unsafe {
        let Ok(m) = LoadLibraryExW(w!("NotificationController.dll"), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_SEARCH_SYSTEM32) else { return vec![] };
        let mut v = vec![];
        for id in [100, 101] {
            let mut b = [0u16; 256];
            let n = LoadStringW(Some(HINSTANCE(m.0)), id, PWSTR(b.as_mut_ptr()), 256);
            if n > 0 { v.push(String::from_utf16_lossy(&b[..n as usize])); }
        }
        let _ = FreeLibrary(m);
        v
    })
}

fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }
pub(super) fn exe_of(pid: u32) -> Option<String> { unsafe {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let (mut s, mut n) = ([0u16; 1024], 1024);
    let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(s.as_mut_ptr()), &mut n);
    let _ = CloseHandle(p);
    r.ok().map(|_| String::from_utf16_lossy(&s[..n as usize]))
} }
fn is_host(pid: u32) -> bool { exe_of(pid).is_some_and(|e| e.to_lowercase().ends_with(r"\shellexperiencehost.exe")) }

/// Every CoreWindow of ShellExperienceHost. EnumWindows leaves these out; FindWindowEx does not.
fn host_windows() -> Vec<HWND> { unsafe {
    let (mut v, mut h, mut known) = (vec![], HWND::default(), vec![]);
    for _ in 0..1000 {
        match FindWindowExW(None, Some(h), CLASS, None) { Ok(n) if !n.is_invalid() => h = n, _ => break }
        let pid = pid_of(h);
        let yes = match known.iter().find(|(p, _)| *p == pid) { Some((_, y)) => *y, None => { let y = is_host(pid); known.push((pid, y)); y } };
        if yes { v.push(h); }
    }
    v
} }
fn describe(h: HWND) -> Candidate { unsafe {
    let mut b = [0u16; 256];
    let n = GetWindowTextW(h, &mut b).max(0) as usize;
    let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    let s = m.rcMonitor;
    Candidate { title: String::from_utf16_lossy(&b[..n]), w: r.right - r.left, h: r.bottom - r.top, topmost: ex(h) & WS_EX_TOPMOST.0 != 0, screen_w: s.right - s.left, screen_h: s.bottom - s.top }
} }
fn find() -> Vec<HWND> { host_windows().into_iter().filter(|&h| is_popup(&describe(h), names())).collect() }

// ---------------------------------------------------------------- hide and show

const OURS: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
fn ex(h: HWND) -> u32 { unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 } }
/// Alpha 0 and click-through at once is our mark: Windows never does that to its own windows here.
fn hidden(h: HWND) -> bool { unsafe {
    if ex(h) & OURS != OURS { return false; }
    let (mut a, mut f) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
    GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut f)).is_ok() && a == 0 && f.contains(LWA_ALPHA)
} }
/// Hidden, or left halfway: both style bits on, but no attributes to read. Such a window shows nothing either.
fn touched(h: HWND) -> bool { unsafe { hidden(h) || (ex(h) & OURS == OURS && GetLayeredWindowAttributes(h, None, None, None).is_err()) } }
fn hide(h: HWND) -> bool { unsafe {
    if hidden(h) { return true; }
    // A layered window shows nothing until its alpha is set, so the popup can't flash between the two calls.
    SetWindowLongPtrW(h, GWL_EXSTYLE, (ex(h) | OURS) as isize);
    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
    hidden(h)
} }
fn show(h: HWND) -> bool { unsafe {
    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
    SetWindowLongPtrW(h, GWL_EXSTYLE, (ex(h) & !OURS) as isize);
    !touched(h)
} }
/// By our mark, not by name: this also undoes what an older run left, whatever the language was then.
fn show_all() -> usize { host_windows().into_iter().filter(|&h| touched(h) && show(h)).count() }

/// See `notify::restore`. Never waits more than about a second, even if the shell hangs.
pub fn restore() {
    WANT.store(false, SeqCst);
    let (tx, rx) = mpsc::channel();
    match std::thread::Builder::new().spawn(move || { show_all(); let _ = tx.send(()); }) {
        Ok(_) => { let _ = rx.recv_timeout(Duration::from_millis(1200)); }
        Err(_) => { show_all(); }
    }
}

/// At start: what an older run left, unless we were asked to hide in the meantime.
pub fn restore_leftover() { if !WANT.load(SeqCst) { show_all(); } }

/// (popup windows found, how many of them can't be seen because of us)
pub fn look() -> (usize, usize) { let f = find(); (f.len(), f.iter().filter(|&&h| touched(h)).count()) }
/// One line per window of the notification process, for diagnosis. Window titles only, no notification text.
pub fn report() -> Vec<String> {
    host_windows().into_iter().map(|h| { let c = describe(h); format!("{:?} {}x{} ex={:08x} visible={} popup={} hidden={}", c.title, c.w, c.h, ex(h), unsafe { IsWindowVisible(h).as_bool() }, is_popup(&c, names()), hidden(h)) }).collect()
}

// ---------------------------------------------------------------- the watchdog process

fn started(p: HANDLE) -> Option<u64> { unsafe {
    let (mut c, mut a, mut b, mut d) = Default::default();
    GetProcessTimes(p, &mut c, &mut a, &mut b, &mut d).ok()?;
    Some((c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
} }

/// Call first thing in `main`: if this process was started as the watchdog, waits for its parent to end, puts the popups
/// back and returns true; then `main` must simply return. Also runs the Night Light helper (`control::nightlight`), which
/// ends the process itself.
pub fn run_watchdog_if_asked() -> bool {
    crate::sys::control::nightlight::run_helper_if_asked();
    guard_main()
}
/// All that the small guard program does.
pub fn guard_main() -> bool {
    let a: Vec<String> = std::env::args().collect();
    // by hand, or by scripts/tuck_back.py, when Tuck and its guard were both lost: everything back, whoever left it
    if a.iter().any(|x| x == PUT_BACK_ARG) {
        show_all(); crate::sys::mics::give_back(); crate::sys::shell::visible(&crate::sys::shell::Config::default(), true);
        for _ in 0..30 { if crate::sys::taskbar::give_back() { break; } std::thread::sleep(Duration::from_secs(1)); }
        std::process::exit(0)
    }
    if let Some(i) = a.iter().position(|x| x == START_ARG) {
        let pid = std::env::current_exe().ok().and_then(|e| spawn(&e, WATCHDOG_ARG, &a[i + 1..])).map_or(0, |c| c.id());
        std::process::exit(pid as i32)
    }
    let Some(i) = a.iter().position(|x| x == WATCHDOG_ARG) else {
        // The copy opened by hand: it must not become a second island.
        return guard_path().zip(std::env::current_exe().ok()).is_some_and(|(g, e)| same_path(&g, &e));
    };
    let (pid, born) = (a.get(i + 1).and_then(|x| x.parse().ok()).unwrap_or(0u32), a.get(i + 2).and_then(|x| x.parse().ok()).unwrap_or(0u64));
    let mut again = None;
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            if started(p) == Some(born) { // else the number was given to another process: the parent is gone
                if let Some(name) = a.get(i + 3) && let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(name)) { let _ = SetEvent(e); let _ = CloseHandle(e); }
                let since = std::time::Instant::now();
                // meanwhile it holds the key that brings the taskbar back, and shows it when the parent is gone
                crate::sys::shell::guard(&crate::sys::shell::Config::default(), p, || crate::sys::taskbar::after(pid));
                crate::sys::mics::give_back();
                let mut code = 0;
                // not in circles: one that breaks within a minute of starting stays down
                if since.elapsed() > Duration::from_secs(60) && GetExitCodeProcess(p, &mut code).is_ok() && broke(code) { again = a.get(i + 4).cloned(); }
            }
            let _ = CloseHandle(p);
        }
    }
    show_all();
    std::thread::sleep(Duration::from_millis(300)); // a last call of the parent may still have been on its way
    show_all();
    crate::sys::mics::give_back();
    crate::sys::taskbar::after(pid);
    if let Some(exe) = again && let Some(times) = once_more(&std::env::var(TIMES_ENV).unwrap_or_default(), unsafe { GetTickCount64() } / 1000) { let _ = Command::new(exe).env_remove(WATCHDOG_ENV).env(TIMES_ENV, times).spawn(); }
    true
}
const TIMES_ENV: &str = "TUCK_STARTED_AGAIN";
/// When it was started again before, in seconds, and now; `None`: three times in ten minutes is enough.
fn once_more(before: &str, now: u64) -> Option<String> {
    let mut t: Vec<u64> = before.split(',').filter_map(|t| t.parse().ok()).filter(|t| now.saturating_sub(*t) < 600).collect();
    if t.len() >= 3 { return None; }
    t.push(now);
    Some(t.iter().map(u64::to_string).collect::<Vec<_>>().join(","))
}
/// A crash of our own (Rust ends with 101, Windows with a code of its own), and not a quit, an update or the Task Manager.
fn broke(code: u32) -> bool { code == 101 || code >= 0xC000_0000 }

fn same_path(a: &Path, b: &Path) -> bool { a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase() }
/// Where the watchdog's copy of our exe lives (it may not be there yet). The uninstaller removes it; it ends by itself
/// within half a second of the island. `TUCK_GUARD_DIR` moves it, for tests.
pub fn guard_path() -> Option<PathBuf> {
    let dir = std::env::var_os("TUCK_GUARD_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(Path::new(&std::env::var_os("LOCALAPPDATA")?).join("Tuck")))?;
    Some(dir.join("tuck-guard.exe"))
}
/// The guard program, put there by scripts/release.ps1. Without it (a quick build) a copy of ourselves does the work.
#[cfg(has_guard)]
const GUARD: Option<&[u8]> = Some(include_bytes!(env!("TUCK_GUARD_EXE")));
#[cfg(not(has_guard))]
const GUARD: Option<&[u8]> = None;
/// The guard, made or brought up to date. None: it could not be.
fn guard() -> Option<PathBuf> {
    let to = guard_path()?;
    let ours = match GUARD { Some(g) => std::borrow::Cow::Borrowed(g), None => std::fs::read(std::env::current_exe().ok()?).ok()?.into() };
    if refresh(&to, &ours) { Some(to) } else { crate::note!("popups: no copy for the watchdog, it runs as our child"); None }
}
/// Makes `to` hold `want`, never half of it. The guard of a run that just ended may hold the file a moment longer.
fn refresh(to: &Path, want: &[u8]) -> bool {
    let same = || std::fs::metadata(to).is_ok_and(|m| m.len() == want.len() as u64) && std::fs::read(to).is_ok_and(|v| v == want);
    if same() { return true; }
    let new = to.with_extension(format!("{}.new", std::process::id()));
    if to.parent().is_none_or(|d| std::fs::create_dir_all(d).is_err()) { return false; }
    let ok = std::fs::write(&new, want).is_ok() && (0..10).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(150)); } std::fs::rename(&new, to).is_ok() || same() });
    let _ = std::fs::remove_file(&new);
    ok
}

fn spawn(exe: &Path, first: &str, rest: &[String]) -> Option<std::process::Child> {
    let make = |flags: u32| Command::new(exe).arg(first).args(rest).env(WATCHDOG_ENV, "1").current_dir(std::env::var_os("SystemRoot").unwrap_or("C:\\".into()))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(flags).spawn().ok();
    // Out of our job if the job allows it, so that ending the job does not end the watchdog too.
    make(CREATE_NO_WINDOW.0 | CREATE_BREAKAWAY_FROM_JOB.0).or_else(|| make(CREATE_NO_WINDOW.0))
}

/// How often a watchdog that dies is replaced. Something that keeps ending it (a security program) must not make us start
/// one after the other for ever, but one lost now and then over weeks is always replaced.
#[derive(Default)]
struct Patience { strikes: u32, born: Option<std::time::Instant>, rest: Option<std::time::Instant> }
impl Patience {
    const STRIKES: u32 = 4;
    fn may(&mut self, now: std::time::Instant) -> bool { if self.rest.is_some_and(|r| now >= r) { *self = Self::default(); } self.rest.is_none() }
    fn got(&mut self, now: std::time::Instant) { self.born = Some(now); }
    /// It ended, or did not even start. True: enough for ten minutes.
    fn lost(&mut self, now: std::time::Instant) -> bool {
        if self.born.take().is_some_and(|b| now - b > Duration::from_secs(60)) { self.strikes = 0; }
        self.strikes += 1;
        if self.strikes >= Self::STRIKES { self.rest = Some(now + Duration::from_secs(600)); }
        self.rest.is_some()
    }
}

struct Dog(HANDLE);
impl Dog {
    /// Returns only once the watchdog says it is watching.
    fn start() -> Option<Self> {
        if std::env::var_os(WATCHDOG_ENV).is_some() { return None; } // we are inside one: never start a chain
        guard().and_then(|g| Self::ready(|a| Self::apart(&g, a))).or_else(|| Self::ready(|a| std::env::current_exe().ok().and_then(|e| spawn(&e, WATCHDOG_ARG, a)).map(|c| Dog(HANDLE(c.into_raw_handle())))))
    }
    /// From the copy, through a starter that ends at once.
    fn apart(guard: &Path, args: &[String]) -> Option<Self> { unsafe {
        let starter = Dog(HANDLE(spawn(guard, START_ARG, args)?.into_raw_handle()));
        if WaitForSingleObject(starter.0, 4000) != WAIT_OBJECT_0 { return None; }
        let mut pid = 0;
        GetExitCodeProcess(starter.0, &mut pid).ok()?;
        if pid == 0 || !exe_of(pid).is_some_and(|e| same_path(Path::new(&e), guard)) { return None; }
        OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid).ok().map(Dog)
    } }
    fn ready(make: impl FnOnce(&[String]) -> Option<Dog>) -> Option<Self> { unsafe {
        static N: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let name = format!(r"Local\TuckPopups-{pid}-{}", N.fetch_add(1, SeqCst));
        let ready = CreateEventW(None, true, false, &HSTRING::from(&name)).ok()?;
        let dog = started(GetCurrentProcess()).and_then(|t| make(&[pid.to_string(), t.to_string(), name, std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()]));
        let ok = dog.as_ref().is_some_and(|d| WaitForMultipleObjects(&[ready, d.0], false, 4000) == WAIT_OBJECT_0);
        let _ = CloseHandle(ready);
        dog.filter(|_| ok) // dropping ends it
    } }
    fn handle(&self) -> HANDLE { self.0 }
    pub fn alive(&self) -> bool { unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT } }
}
impl Drop for Dog { fn drop(&mut self) { unsafe { let _ = TerminateProcess(self.0, 1); WaitForSingleObject(self.0, 2000); let _ = CloseHandle(self.0); } } }

// ---------------------------------------------------------------- the thread

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static SHOWN: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) { unsafe {
    if object != OBJID_WINDOW.0 || h.is_invalid() { return; }
    let mut b = [0u16; 64];
    let n = GetClassNameW(h, &mut b).max(0) as usize;
    if b[..n] == *CLASS.as_wide() { DIRTY.with(|d| d.set(true)); }
} }

/// Watches ShellExperienceHost's window events; before it runs, everyone's, to catch it being born.
struct Watch { hooks: Vec<HWINEVENTHOOK>, host: Option<(u32, HANDLE)> }
impl Watch {
    fn new() -> Self { unsafe {
        let host = host_windows().first().map(|&h| pid_of(h)).and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok().map(|h| (p, h)));
        let pid = host.map_or(0, |h| h.0);
        let hook = |a, b| SetWinEventHook(a, b, None, Some(on_event), pid, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let hooks = [hook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW), hook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)].into_iter().filter(|h| !h.is_invalid()).collect();
        Self { hooks, host }
    } }
}
impl Drop for Watch { fn drop(&mut self) { unsafe { for h in &self.hooks { let _ = UnhookWinEvent(*h); } if let Some((_, p)) = self.host { let _ = CloseHandle(p); } } } }

pub struct Popups { wake: Arc<Event>, quit: Arc<AtomicBool>, thread: Option<JoinHandle<()>> }
struct Event(AtomicIsize);
impl Event {
    fn h(&self) -> HANDLE { HANDLE(self.0.load(SeqCst) as _) }
    fn set(&self) { unsafe { let _ = SetEvent(self.h()); } }
}
impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.h()); } } }

impl Popups {
    /// `shown` runs when Windows puts a popup up, seen or not: the moment to read the list.
    pub fn start(shown: impl Fn() + Send + 'static) -> Option<Self> {
        let wake = Arc::new(Event(AtomicIsize::new(unsafe { CreateEventW(None, false, false, None) }.ok()?.0 as isize)));
        let quit = Arc::new(AtomicBool::new(false));
        let (w, q) = (wake.clone(), quit.clone());
        let mut shown = Some(shown);
        let thread = crate::keep::keep("popups", move || { if let Some(f) = shown.take() { SHOWN.with(|s| *s.borrow_mut() = Some(Box::new(f))); } run(&w, &q) })?;
        Some(Self { wake, quit, thread: Some(thread) })
    }
    pub fn hide(&self, on: bool) { WANT.store(on, SeqCst); self.wake.set(); }
    /// The health of the reader changed: look again.
    pub fn nudge(&self) { self.wake.set(); }
}
impl Drop for Popups {
    fn drop(&mut self) {
        WANT.store(false, SeqCst);
        self.quit.store(true, SeqCst); self.wake.set();
        // The thread shows the popups on its way out. If the shell hangs, leave it to that and to the watchdog.
        if let Some(t) = self.thread.take() {
            for _ in 0..100 { if t.is_finished() { let _ = t.join(); return; } std::thread::sleep(Duration::from_millis(20)); }
        }
    }
}

fn run(wake: &Event, quit: &AtomicBool) { unsafe {
    let mut watch = Watch::new();
    let mut dog: Option<Dog> = None;
    let mut patience = Patience::default();
    let mut is_hiding = false;
    loop {
        if quit.load(SeqCst) { break; }
        let last = LAST_READ.load(SeqCst);
        let want = WANT.load(SeqCst) && last != 0 && GetTickCount64().saturating_sub(last) < READ_LIMIT_MS;
        // it watches in any case: it also starts Tuck again after a crash
        if dog.as_ref().is_some_and(|d| !d.alive()) { dog = None; patience.lost(std::time::Instant::now()); }
        if dog.is_none() && patience.may(std::time::Instant::now()) && !quit.load(SeqCst) { dog = Dog::start(); if dog.is_some() { patience.got(std::time::Instant::now()); } else if patience.lost(std::time::Instant::now()) { crate::note!("popups: no watchdog for now, so Windows' popups stay on"); } }
        if GUARDED.swap(dog.is_some(), SeqCst) != dog.is_some() && let Some(f) = ON_GUARD.get() { f(); }
        if want {
            // Asked again: `restore` may have run while the watchdog was starting.
            if dog.is_some() && WANT.load(SeqCst) {
                for h in find() { if !hide(h) { show(h); } }
                is_hiding = true;
                if !WANT.load(SeqCst) { show_all(); }
            } else if is_hiding { show_all(); is_hiding = false; }
        } else {
            if is_hiding { show_all(); is_hiding = false; }
        }
        // Wait: our wake event, the end of the host or of the watchdog, a window event; and a slow look in case one was missed.
        let mut hs = vec![wake.h()];
        if let Some((_, p)) = watch.host { hs.push(p); }
        if let Some(d) = &dog { hs.push(d.handle()); }
        loop {
            let r = MsgWaitForMultipleObjects(Some(&hs), false, if want { 5000 } else if watch.host.is_none() || dog.is_none() { 30_000 } else { INFINITE }, QS_ALLINPUT);
            if r == WAIT_FAILED { std::thread::sleep(Duration::from_secs(1)); }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            let dirty = DIRTY.with(|d| d.replace(false));
            if watch.host.is_none_or(|(_, p)| WaitForSingleObject(p, 0) == WAIT_OBJECT_0) && (dirty || watch.host.is_some() || r == WAIT_TIMEOUT) { watch = Watch::new(); }
            if dirty { SHOWN.with(|s| if let Some(f) = &*s.borrow() { f() }); }
            if dirty || r.0 != WAIT_OBJECT_0.0 + hs.len() as u32 { break; }
        }
    }
    show_all();
    drop(dog);
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn c(t: &str, w: i32, h: i32) -> Candidate { Candidate { title: t.into(), w, h, topmost: true, screen_w: 1920, screen_h: 1080 } }
    #[test] fn by_name_in_any_language() {
        let de = vec!["Neue Benachrichtigung".to_string(), "Neue Benachrichtigungen".to_string()];
        assert!(is_popup(&c("Neue Benachrichtigung", 396, 152), &de));
        assert!(!is_popup(&c("Benachrichtigungscenter", 396, 1000), &de));
        // A small window that has another name is not ours, whatever its size.
        assert!(!is_popup(&c("Akku", 300, 100), &de));
        assert!(!is_popup(&c("", 396, 152), &de));
    }
    #[test] fn the_copy_is_made_refreshed_and_never_left_half() {
        let d = std::env::temp_dir().join(format!("tuck-guard-test-{}", std::process::id()));
        let f = d.join("sub").join("tuck-guard.exe");
        assert!(refresh(&f, b"one") && std::fs::read(&f).unwrap() == b"one");
        assert!(refresh(&f, b"two") && std::fs::read(&f).unwrap() == b"two"); // same length, other bytes
        assert!(refresh(&f, b"two"));
        assert_eq!(std::fs::read_dir(d.join("sub")).unwrap().count(), 1);
        assert!(!refresh(&f.join("x.exe"), b"one")); // its folder is a file
        let _ = std::fs::remove_dir_all(&d);
    }
    /// A window of our own stands in for the popup: Windows treats the style bits and the alpha of any window alike.
    #[test] fn a_window_left_halfway_is_noticed_and_undone() { unsafe {
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 9, 9, None, None, None, None).unwrap();
        let before = ex(h);
        assert!(!touched(h));
        SetWindowLongPtrW(h, GWL_EXSTYLE, (before | OURS) as isize); // the first half of `hide`, then nothing
        assert!(!hidden(h) && touched(h));
        assert!(show(h) && !touched(h) && ex(h) == before);
        assert!(hide(h) && hidden(h) && touched(h));
        assert!(show(h) && ex(h) == before);
        let _ = DestroyWindow(h);
    } }
    #[test] fn by_shape_when_the_name_is_unknown() {
        assert!(is_popup(&c("Nouvelle notification", 396, 152), &[]));
        assert!(!is_popup(&c("Centre de notifications", 396, 1032), &[]));
        assert!(!is_popup(&c("Notification Center", 396, 152), &[]));
        assert!(!is_popup(&c("x", 1920, 1080), &[]));
        assert!(!is_popup(&Candidate { topmost: false, ..c("x", 396, 152) }, &[]));
    }
    #[test] fn a_lost_watchdog_is_always_replaced_but_not_in_circles() {
        let t = std::time::Instant::now(); let at = |s: u64| t + Duration::from_secs(s);
        let mut p = Patience::default();
        for i in 0..50 { assert!(p.may(at(i * 100))); p.got(at(i * 100)); assert!(!p.lost(at(i * 100 + 90))); }
        let mut p = Patience::default();
        for i in 0..4 { assert!(p.may(at(i))); p.got(at(i)); assert_eq!(i == 3, p.lost(at(i))); }
        assert!(!p.may(at(500)) && p.may(at(604)));
    }
    #[test] fn it_is_not_started_again_in_circles() {
        let mut t = String::new();
        for now in [1000, 1070, 1140] { t = once_more(&t, now).unwrap(); }
        assert_eq!(None, once_more(&t, 1210)); assert_eq!(Some("1070,1140,1601".into()), once_more(&t, 1601));
        assert!(broke(101) && broke(0xC000_0409) && !broke(0) && !broke(1));
    }
}
