//! The guard looks after the desktop itself: Explorer gone for ten seconds is started again, and a taskbar that is hidden while
//! no dock is there is shown. A test that ends Explorer and is cut off would else leave the user without a desktop.
//! A look every two seconds costs one question to Windows; only when there is no taskbar are the running programs gone through.
use std::{path::PathBuf, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId}, UI::WindowsAndMessaging::*}};

pub const EVERY: Duration = Duration::from_secs(2);
const LONG: Duration = Duration::from_secs(10);
/// Something that ends Explorer again and again is not fought.
const MOST: usize = 3;
const WITHIN: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sight { pub explorer: bool, /** a taskbar is there and cannot be seen */ pub hidden: bool, pub dock: bool, /** he signs out or shuts down */ pub ending: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do { Nothing, Explorer, Taskbar }

#[derive(Default)]
pub struct Watch { /** it was there once: a PC with another shell is left alone */ seen: bool, gone: Option<Instant>, bare: Option<Instant>, started: Vec<Instant> }
impl Watch {
    pub fn look(&mut self, s: Sight, now: Instant) -> Do {
        self.seen |= s.explorer;
        if s.ending || s.explorer { self.gone = None; }
        if s.ending || !s.hidden || s.dock || !s.explorer { self.bare = None; }
        if s.ending || !self.seen { return Do::Nothing; }
        if !s.explorer {
            if now - *self.gone.get_or_insert(now) < LONG { return Do::Nothing; }
            self.started.retain(|t| now - *t < WITHIN);
            if self.started.len() >= MOST { return Do::Nothing; }
            self.started.push(now); self.gone = Some(now);
            return Do::Explorer;
        }
        if s.hidden && !s.dock && now - *self.bare.get_or_insert(now) >= LONG { self.bare = Some(now); return Do::Taskbar; }
        Do::Nothing
    }
    /// It is gone now, though it was there.
    pub fn missing(&self, s: Sight) -> bool { self.seen && !s.explorer && !s.ending }
}

/// Which program is the desktop, and its taskbars.
pub struct Shell { exe: PathBuf, pub bars: Vec<String> }
impl Shell {
    /// `None`: a copy that is only tried out leaves the desktop alone. `TUCK_SHELL_TRY=<program>|<class of its taskbar>` gives such
    /// a copy one to look after (`scripts/mend_unseen.py`).
    pub fn find(bars: &[String]) -> Option<Self> {
        if crate::ui::window::beside() { let t = std::env::var("TUCK_SHELL_TRY").ok()?; let (exe, bar) = t.split_once('|')?; return Some(Self { exe: exe.into(), bars: vec![bar.into()] }); }
        Some(Self { exe: PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("explorer.exe"), bars: bars.to_vec() })
    }
    fn window(&self) -> Vec<HWND> {
        let mut v = vec![];
        for b in &self.bars { let mut h = HWND::default(); for _ in 0..16 { match unsafe { FindWindowExW(None, Some(h), &HSTRING::from(b), None) } { Ok(n) if !n.is_invalid() => { v.push(n); h = n; } _ => break } } }
        v
    }
    /// The program runs for this user, with or without its taskbar yet.
    fn runs(&self) -> bool { unsafe {
        let name = self.exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let session = |pid: u32| { let mut s = 0; ProcessIdToSessionId(pid, &mut s).ok().map(|_| s) };
        // not to be told is not to be gone
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return true };
        let ours = session(std::process::id());
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more && !found {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() == name && session(e.th32ProcessID) == ours;
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    } }
    pub fn sight(&self) -> Sight { unsafe {
        let w = self.window();
        Sight { explorer: !w.is_empty() || self.runs(), hidden: w.iter().any(|h| !IsWindowVisible(*h).as_bool()), dock: FindWindowW(w!("TuckDock"), None).is_ok_and(|h| !h.is_invalid()), ending: GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    } }
    pub fn start(&self) {
        // asked again at the last moment: a second Explorer would only open a folder
        if self.runs() { return; }
        let mut c = std::process::Command::new(&self.exe);
        // everything he opens afterwards has this program's variables from it: none of ours
        for (n, _) in std::env::vars_os() { if n.to_string_lossy().starts_with("TUCK_") { c.env_remove(n); } }
        let _ = c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    }
    pub fn show(&self) { for h in self.window() { unsafe { if !IsWindowVisible(h).as_bool() { let _ = ShowWindowAsync(h, SW_SHOWNA); } } } }
}

/// Tuck has ended too. If the desktop is gone just now it is waited for, and started: nobody comes after this.
pub fn last(shell: &Shell, w: &Watch) {
    if !w.missing(shell.sight()) { return; }
    let end = Instant::now() + LONG;
    while Instant::now() < end { std::thread::sleep(Duration::from_millis(500)); if !w.missing(shell.sight()) { return; } }
    shell.start();
}

#[cfg(test)]
mod tests {
    use super::*;
    const WELL: Sight = Sight { explorer: true, hidden: false, dock: false, ending: false };
    fn run(w: &mut Watch, s: Sight, from: Instant, secs: std::ops::Range<u64>) -> Vec<(u64, Do)> { secs.step_by(2).filter_map(|n| { let d = w.look(s, from + Duration::from_secs(n)); (d != Do::Nothing).then_some((n, d)) }).collect() }
    #[test] fn explorer_gone_for_ten_seconds_is_started() {
        let (mut w, t) = (Watch::default(), Instant::now());
        assert!(run(&mut w, WELL, t, 0..60).is_empty());
        let gone = Sight { explorer: false, ..WELL };
        // Windows itself has it back in a moment
        assert!(run(&mut w, gone, t, 60..68).is_empty() && run(&mut w, WELL, t, 68..80).is_empty());
        assert_eq!(run(&mut w, gone, t, 80..92), [(90, Do::Explorer)]);
        assert!(run(&mut w, WELL, t, 92..200).is_empty());
    }
    #[test] fn but_not_for_ever_not_at_the_end_and_not_where_it_never_was() {
        let t = Instant::now();
        let gone = Sight { explorer: false, ..WELL };
        let mut w = Watch::default(); w.look(WELL, t);
        assert_eq!(run(&mut w, gone, t, 2..500).len(), MOST);
        assert!(!run(&mut w, gone, t, 602..700).is_empty(), "later it is tried again");
        let mut w = Watch::default(); w.look(WELL, t);
        assert!(run(&mut w, Sight { ending: true, ..gone }, t, 2..100).is_empty());
        assert!(run(&mut Watch::default(), gone, t, 0..100).is_empty());
        assert!(!Watch::default().missing(gone));
    }
    #[test] fn a_taskbar_hidden_without_a_dock_is_shown() {
        let t = Instant::now();
        let hidden = Sight { hidden: true, ..WELL };
        let mut w = Watch::default();
        assert!(run(&mut w, Sight { dock: true, ..hidden }, t, 0..100).is_empty(), "the dock hides it");
        assert_eq!(run(&mut w, hidden, t, 100..112), [(110, Do::Taskbar)]);
        // a moment between two docks is nothing
        assert!(run(&mut w, WELL, t, 112..120).is_empty() && run(&mut w, hidden, t, 120..128).is_empty() && run(&mut w, Sight { dock: true, ..hidden }, t, 128..200).is_empty());
    }
}
