//! Services that come back by themselves, and the log that says why they had to. The log never holds the user's own text:
//! callers pass fixed words and Windows' error codes, and of a panic only its place in our code is written.
use std::{io::Write, panic::{AssertUnwindSafe, catch_unwind}, path::PathBuf, sync::{Condvar, Mutex, OnceLock}, thread::JoinHandle, time::{Duration, Instant}};

static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();
const MOST: u64 = 200 * 1024;

/// From here on lines go to this file; before, and in tests, to the console.
pub fn log_to(file: PathBuf) { let _ = LOG.set(Mutex::new(file)); }

pub fn say(line: std::fmt::Arguments) {
    let Some(file) = LOG.get() else { let _ = writeln!(std::io::stderr(), "tuck: {line}"); return };
    let file = crate::data::util::lock(file);
    // the older half is kept in a file of its own, so the last line before trouble is never the one thrown away
    if std::fs::metadata(&*file).is_ok_and(|m| m.len() > MOST / 2) { let _ = std::fs::rename(&*file, file.with_extension("old.log")); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&*file) { let _ = writeln!(f, "{} {line}", chrono::Local::now().format("%F %T")); }
}
/// `keep::note!("control: {code}")`
#[macro_export]
macro_rules! note { ($($t:tt)*) => { $crate::keep::say(format_args!($($t)*)) } }

/// Runs `work` on a thread of its own until it returns. When it breaks it starts again: after a second, then after
/// longer and longer up to a minute, so that a part which can't work costs nothing.
pub fn keep(name: &'static str, mut work: impl FnMut() + Send + 'static) -> Option<JoinHandle<()>> { keep_trying(name, move || { work(); true }) }

/// Gives back what Windows' memory manager holds in reserve. For when a busy moment is over: it takes a moment itself.
pub fn give_back() { unsafe {
    use windows::Win32::System::Memory::*;
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags
    let i = [1u32, 0];
    let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&i as *const _ as _), size_of_val(&i));
} }

static LEAVING: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
/// The program is closing: nobody starts again, and whoever rests stops at once, so that nothing waits for them.
pub fn leaving() { *crate::data::util::lock(&LEAVING.0) = true; LEAVING.1.notify_all(); }
fn rest_for(t: Duration) -> bool { let l = crate::data::util::lock(&LEAVING.0); !*LEAVING.1.wait_timeout_while(l, t, |l| !*l).unwrap_or_else(|e| e.into_inner()).0 }

/// The same for work that may find Windows not ready: `false` means try again later.
pub fn keep_trying(name: &'static str, mut work: impl FnMut() -> bool + Send + 'static) -> Option<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let mut rest = FIRST;
        loop {
            let began = Instant::now();
            let ended = catch_unwind(AssertUnwindSafe(&mut work));
            if matches!(ended, Ok(true)) { return; }
            if began.elapsed() > Duration::from_secs(300) { rest = FIRST; }
            note!("{name} {} and starts again in {} s", if ended.is_err() { "broke" } else { "could not work" }, rest.as_secs());
            if !rest_for(rest) { return; }
            rest = (rest * 2).min(Duration::from_secs(60));
        }
    }).inspect_err(|e| note!("{name} did not start: {}", e.kind())).ok()
}
const FIRST: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicU32, Ordering::SeqCst}, mpsc};
    #[test] fn a_broken_service_comes_back_and_still_hears() {
        let (tx, rx) = mpsc::channel::<u32>();
        let (runs, sum) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (r, s) = (runs.clone(), sum.clone());
        let t = keep("test", move || { r.fetch_add(1, SeqCst); while let Ok(n) = rx.recv() { assert!(n != 7, "seven"); s.fetch_add(n, SeqCst); } }).unwrap();
        for n in [1, 7, 2] { tx.send(n).unwrap(); }
        drop(tx); t.join().unwrap();
        assert_eq!((2, 3), (runs.load(SeqCst), sum.load(SeqCst)));
    }
}
