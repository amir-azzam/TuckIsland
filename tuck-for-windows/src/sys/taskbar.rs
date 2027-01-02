//! Windows' own "hide the taskbar automatically", and nothing else of the taskbar. How it was is on disk before it is
//! changed. Four things put it back: the dock going off, the program ending, the guard after a crash, the next start.
use std::{path::PathBuf, sync::{Mutex, atomic::{AtomicBool, Ordering::SeqCst}, mpsc}, time::Duration};
use windows::Win32::{Foundation::LPARAM, UI::Shell::*};

/// The file beside the guard program: the setting as it was, and whose change it is.
fn note() -> Option<PathBuf> { Some(super::notify::guard_path()?.with_file_name("taskbar.before")) }
static WANT: AtomicBool = AtomicBool::new(false);
/// The program is ending: nobody hides it any more.
static ENDING: AtomicBool = AtomicBool::new(false);
static ONE: Mutex<()> = Mutex::new(());

struct Keeper<'a> { note: PathBuf, get: &'a dyn Fn() -> u32, set: &'a dyn Fn(u32) }
impl Keeper<'_> {
    /// What the file says. One that cannot be understood: the taskbar was there, as on any PC.
    fn before(&self) -> Option<(u32, u32)> {
        let t = match std::fs::read_to_string(&self.note) { Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None, t => t.unwrap_or_default() };
        let mut n = t.split_whitespace().map(|n| n.parse().unwrap_or(0));
        Some((n.next().unwrap_or(0), n.next().unwrap_or(0)))
    }
    fn hide(&self, pid: u32) -> bool {
        let now = (self.get)();
        // a run before this one left its note: that is how it was, not what is there now
        let was = self.before().map_or(now, |b| b.0);
        if crate::data::util::write_whole(&self.note, format!("{was} {pid}").as_bytes()).is_err() { return false; }
        if now & ABS_AUTOHIDE == 0 { (self.set)(now | ABS_AUTOHIDE); }
        true
    }
    /// `of`: only what this process changed. True: nothing is left to put back.
    fn give_back(&self, of: Option<u32>) -> bool {
        let Some((was, by)) = self.before() else { return true };
        if of.is_some_and(|p| p != by) { return true; }
        if was & ABS_AUTOHIDE == 0 && (self.get)() & ABS_AUTOHIDE != 0 {
            (self.set)((self.get)() & !ABS_AUTOHIDE);
            if (self.get)() & ABS_AUTOHIDE != 0 { return false; }   // Explorer is not there: the note stays
        }
        std::fs::remove_file(&self.note).is_ok()
    }
}
fn ask(m: u32, state: u32) -> u32 { unsafe { let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, lParam: LPARAM(state as isize), ..Default::default() }; SHAppBarMessage(m, &mut d) as u32 } }
fn real<R>(f: impl FnOnce(&Keeper) -> R) -> Option<R> {
    let _one = crate::data::util::lock(&ONE);
    Some(f(&Keeper { note: note()?, get: &|| ask(ABM_GETSTATE, 0), set: &|s| { ask(ABM_SETSTATE, s); } }))
}

/// Asks Explorer: not on a thread that draws. Nothing is changed while no guard could undo it.
pub fn hide() -> bool {
    if !super::notify::guarded() { return false; }
    WANT.store(true, SeqCst);
    // `restore` may have come in between
    real(|k| WANT.load(SeqCst) && !ENDING.load(SeqCst) && k.hide(std::process::id())).unwrap_or(false)
}
pub fn give_back() -> bool { WANT.store(false, SeqCst); real(|k| k.give_back(None)).unwrap_or(true) }
pub fn end() { ENDING.store(true, SeqCst); restore(); }
/// The same from a thread that must not wait: never more than about a second, even if Explorer hangs.
pub fn restore() {
    WANT.store(false, SeqCst);
    if !note().is_some_and(|n| n.exists()) { return; }
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || { give_back(); let _ = tx.send(()); });
    let _ = rx.recv_timeout(Duration::from_millis(1200));
}
/// At the start, when the dock is off: what a power cut or an earlier run left. Explorer may be starting too, so it is tried for a while.
pub fn put_right() { if note().is_some_and(|n| n.exists()) { let _ = std::thread::Builder::new().name("taskbar back".into()).spawn(|| for _ in 0..30 { if give_back() { return; } std::thread::sleep(Duration::from_secs(1)); }); } }
/// For the guard: `pid` has ended. Explorer may be starting anew, so it is tried for a while.
pub fn after(pid: u32) { for _ in 0..30 { if real(|k| k.give_back(Some(pid))).unwrap_or(true) { return; } std::thread::sleep(Duration::from_secs(1)); } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn keeper<'a>(name: &str, get: &'a dyn Fn() -> u32, set: &'a dyn Fn(u32)) -> Keeper<'a> { Keeper { note: crate::data::util::test_dir(name).join("taskbar.before"), get, set } }
    #[test] fn a_crash_leaves_enough_to_put_it_back() {
        for was in [0, ABS_ALWAYSONTOP, ABS_AUTOHIDE, ABS_AUTOHIDE | ABS_ALWAYSONTOP] {
            let bar = Cell::new(was); let (get, set) = (|| bar.get(), |s| bar.set(s));
            let k = keeper(&format!("taskbar-{was}"), &get, &set);
            assert!(k.hide(7) && bar.get() & ABS_AUTOHIDE != 0);
            // killed here. The guard of another run leaves it alone, a new run keeps what was first
            assert!(k.give_back(Some(8)) && bar.get() & ABS_AUTOHIDE != 0 && k.note.exists());
            assert!(k.hide(9) && k.give_back(Some(7)) && bar.get() & ABS_AUTOHIDE != 0);
            assert!(k.give_back(Some(9)));
            assert_eq!((bar.get(), k.note.exists()), (was, false));
            assert!(k.give_back(None) && bar.get() == was, "a second time changes nothing");
        }
    }
    #[test] fn without_explorer_it_is_tried_again() {
        let (bar, there) = (Cell::new(0), Cell::new(true)); let (get, set) = (|| bar.get(), |s| if there.get() { bar.set(s) });
        let k = keeper("taskbar-away", &get, &set);
        k.hide(1); there.set(false);
        assert!(!k.give_back(Some(1)) && k.note.exists());
        there.set(true);
        assert!(k.give_back(Some(1)) && bar.get() == 0 && !k.note.exists());
    }
    #[test] fn after_a_power_cut_the_next_start_decides() {
        let bar = Cell::new(0); let (get, set) = (|| bar.get(), |s| bar.set(s));
        let k = keeper("taskbar-power", &get, &set);
        k.hide(1);
        // no guard, no end: the note and Windows' setting are what is left. With the dock on again it still knows how it was
        assert!(k.hide(2) && bar.get() == ABS_AUTOHIDE && k.before() == Some((0, 2)));
        // with the dock off, or taken away, it is put right
        assert!(k.give_back(None) && bar.get() == 0 && !k.note.exists());
    }
    #[test] fn a_spoilt_note_shows_the_taskbar() {
        let bar = Cell::new(ABS_AUTOHIDE); let (get, set) = (|| bar.get(), |s| bar.set(s));
        let k = keeper("taskbar-spoilt", &get, &set);
        std::fs::write(&k.note, "\u{0}?").unwrap();
        assert!(k.give_back(None) && bar.get() == 0);
    }
}
