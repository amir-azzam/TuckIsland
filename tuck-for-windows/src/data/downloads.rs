//! What browsers are downloading into the Downloads folder (.crdownload, .part). Windows tells us when the folder
//! changes; sizes are read once a second only while something is being written. Browsers don't tell the full size, so
//! there is no percentage. Translated in part from Atoll's DownloadWatcher (MIT).
use super::{Update, util::{Wake, known_folder, log_once}};
use crate::bus::{Bus, Event};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Storage::FileSystem::*, System::{IO::*, Threading::*}, UI::Shell::FOLDERID_Downloads}, core::HSTRING};
#[derive(Clone, Debug, PartialEq)]
pub struct Download { /** empty: the browser has not named it yet */ pub name: String, pub path: PathBuf, pub bytes: u64, pub bytes_per_second: f64, /** nothing written for some seconds */ pub stalled: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State { pub active: Vec<Download> }
/// What the folder's changes mean. Pure: the caller gives the names, sizes and time.
#[derive(Default)]
struct Watch { files: HashMap<String, Seen> }
struct Seen { bytes: u64, speed: f64, /** the last look, the last growth */ looked: Instant, grew: Option<Instant> }
const STALLED: Duration = Duration::from_secs(8);
/// A download untouched for this long is left over or paused: not shown till it grows again.
const FORGET: Duration = Duration::from_secs(120);
fn partial(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    ["crdownload", "part", "partial", "opdownload"].iter().any(|x| ext.eq_ignore_ascii_case(x)).then_some(stem)
}
/// The name it will have; empty when the browser has not chosen yet ("Unconfirmed 123.crdownload").
fn title(name: &str) -> &str {
    let stem = partial(name).unwrap_or(name);
    // Edge and Chrome's first name, in any language, is words and a number with no extension
    let unnamed = !stem.contains('.') && stem.rsplit_once(' ').is_some_and(|(_, n)| n.len() >= 3 && n.bytes().all(|b| b.is_ascii_digit()));
    if unnamed { "" } else { stem }
}
impl Watch {
    /// `new`: made while we watched, so it is a download from its first byte.
    fn look(&mut self, name: &str, bytes: u64, now: Instant, new: bool) {
        if partial(name).is_none() { return; }
        let s = self.files.entry(name.into()).or_insert(Seen { bytes, speed: 0.0, looked: now, grew: new.then_some(now) });
        let secs = now.duration_since(s.looked).as_secs_f64();
        if bytes > s.bytes { s.grew = Some(now); }
        if secs >= 0.5 {
            let speed = bytes.saturating_sub(s.bytes) as f64 / secs;
            s.speed = if s.speed == 0.0 { speed } else { s.speed * 0.6 + speed * 0.4 };
            (s.bytes, s.looked) = (bytes, now);
        } 
    }
    /// The finished file's name, when this rename ends a download.
    fn renamed(&mut self, from: &str, to: &str) -> Option<String> {
        let was = self.files.remove(from);
        if partial(from).is_none() { return None; }
        if partial(to).is_some() { if let Some(w) = was { self.files.insert(to.into(), w); } return None; }
        Some(to.into())
    }
    fn active(&self, folder: &Path, now: Instant) -> Vec<Download> {
        let mut v: Vec<Download> = self.files.iter().filter_map(|(name, s)| {
            let quiet = now.duration_since(s.grew?);
            (quiet < FORGET).then(|| Download { name: title(name).into(), path: folder.join(name), bytes: s.bytes, bytes_per_second: if quiet > STALLED { 0.0 } else { s.speed }, stalled: quiet > STALLED })
        }).collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        v
    }
}
struct Inner { folder: PathBuf, bus: Bus, wake: Wake, stop: AtomicBool }
pub struct Downloads { inner: Arc<Inner>, thread: Option<JoinHandle<()>> }
struct Handle(HANDLE);
impl Drop for Handle { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
impl Inner {
    fn run(&self) {
        // the folder may be missing or on a drive that goes away: look again later
        while !self.stop.load(Ordering::Acquire) {
            if let Err(e) = self.watch() { log_once("downloads: the folder can't be watched", e.code()); }
            self.bus.send(Event::Data(Update::Downloads(State::default())));
            if !self.stop.load(Ordering::Acquire) { self.wake.wait(Some(Duration::from_secs(60))); }
        }
    }
    /// Opened for its true size: a listing's is stale while the browser writes.
    fn size(&self, name: &str) -> Option<u64> {
        let p = self.folder.join(name);
        std::fs::File::open(&p).and_then(|f| f.metadata()).or_else(|_| std::fs::metadata(&p)).ok().filter(|m| m.is_file()).map(|m| m.len())
    }
    fn look_all(&self, w: &mut Watch, new: bool) {
        let now = Instant::now();
        let names: Vec<String> = std::fs::read_dir(&self.folder).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| partial(n).is_some()).collect();
        w.files.retain(|k, _| names.contains(k));
        for n in names { if let Some(b) = self.size(&n) { let known = w.files.contains_key(&n); w.look(&n, b, now, new && !known); } }
    }
    fn watch(&self) -> windows::core::Result<()> { unsafe {
        let dir = Handle(CreateFileW(&HSTRING::from(self.folder.as_path()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None)?);
        let ready = Handle(CreateEventW(None, true, false, None)?);
        let mut buf = vec![0u32; 16 * 1024];   // DWORD-aligned, as Windows wants
        let mut w = Watch::default();
        self.look_all(&mut w, false);
        let mut told: Vec<Download> = vec![];
        loop {
            let mut io = OVERLAPPED { hEvent: ready.0, ..Default::default() };
            ResetEvent(ready.0)?;
            ReadDirectoryChangesW(dir.0, buf.as_mut_ptr() as _, (buf.len() * 4) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE, None, Some(&mut io), None)?;
            // the buffer and `io` belong to Windows until the read has ended
            let changed = loop {
                let active = w.active(&self.folder, Instant::now());
                if active != told { told = active.clone(); self.bus.send(Event::Data(Update::Downloads(State { active }))); }
                // each second while something is written; now and then while a paused one may go on
                let ms = if !told.is_empty() { 1000 } else if !w.files.is_empty() { 60_000 } else { INFINITE };
                let r = WaitForMultipleObjects(&[ready.0, self.wake.event()], false, ms);
                if self.stop.load(Ordering::Acquire) || r == WAIT_FAILED { break false; }
                if r == WAIT_OBJECT_0 { break true; }
                self.look_all(&mut w, true);
            };
            if !changed { let _ = CancelIoEx(dir.0, Some(&io)); }
            let mut n = 0u32;
            let read = GetOverlappedResult(dir.0, &io, &mut n, true);
            if !changed { return Ok(()); }
            read?;
            if n == 0 { self.look_all(&mut w, true); continue; }   // too much at once: Windows dropped the list
            let bytes = std::slice::from_raw_parts(buf.as_ptr() as *const u8, (n as usize).min(buf.len() * 4));
            let mut from: Option<String> = None;
            for (what, name) in changes(bytes) {
                match what {
                    FILE_ACTION_RENAMED_OLD_NAME => from = Some(name),
                    FILE_ACTION_RENAMED_NEW_NAME => if let Some(done) = from.take().and_then(|f| w.renamed(&f, &name)) { self.bus.send(Event::Data(Update::Downloaded(self.folder.join(done)))); },
                    FILE_ACTION_REMOVED => { w.files.remove(&name); }
                    _ => if partial(&name).is_some() && let Some(b) = self.size(&name) { w.look(&name, b, Instant::now(), what == FILE_ACTION_ADDED); },
                }
            }
        }
    } }
}
/// FILE_NOTIFY_INFORMATION records: next offset, action, name length in bytes, name.
fn changes(b: &[u8]) -> Vec<(FILE_ACTION, String)> {
    let mut out = vec![];
    let mut at = 0usize;
    let int = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    while let (Some(next), Some(action), Some(len)) = (int(at), int(at + 4), int(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        let wide: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push((FILE_ACTION(action), String::from_utf16_lossy(&wide)));
        if next == 0 { break; }
        at += next as usize;
    }
    out
}
impl Drop for Downloads {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Release);
        self.inner.wake.wake();
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}
impl Downloads {
    /// `folder`: normally `downloads_folder()`.
    pub fn start(bus: Bus, folder: PathBuf) -> Self {
        let inner = Arc::new(Inner { folder, bus, wake: Wake::new(), stop: AtomicBool::new(false) });
        let i = inner.clone();
        let thread = crate::keep::keep("tuck-downloads", move || i.run());
        Self { inner, thread }
    }
}
pub fn downloads_folder() -> Option<PathBuf> { known_folder(&FOLDERID_Downloads) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn names() {
        assert_eq!((title("film.mkv.crdownload"), title("Unconfirmed 123456.crdownload"), title("report 2026.pdf.part")), ("film.mkv", "", "report 2026.pdf"));
        assert!(partial("a.txt").is_none() && partial("part").is_none());
    }
    #[test] fn speed_stall_and_forget() {
        let (t, f) = (Instant::now(), Path::new("C:/d"));
        let s = |n| t + Duration::from_secs(n);
        let mut w = Watch::default();
        w.look("old.zip.part", 500, t, false);
        assert!(w.active(f, t).is_empty(), "left over from last week");
        w.look("a.zip.crdownload", 0, t, true);
        w.look("a.zip.crdownload", 2000, s(1), false);
        w.look("a.zip.crdownload", 4000, s(2), false);
        let a = &w.active(f, s(2))[0];
        assert_eq!((a.name.as_str(), a.bytes, a.bytes_per_second, a.stalled), ("a.zip", 4000, 2000.0, false));
        assert!(w.active(f, s(12))[0].stalled);
        assert!(w.active(f, s(200)).is_empty());
        w.look("a.zip.crdownload", 5000, s(201), false);
        assert_eq!(w.active(f, s(201)).len(), 1, "resumed");
    }
    #[test] fn renames() {
        let mut w = Watch::default();
        w.look("Unconfirmed 1234.crdownload", 1, Instant::now(), true);
        assert_eq!(w.renamed("Unconfirmed 1234.crdownload", "a.zip.crdownload"), None);
        assert!(w.files.contains_key("a.zip.crdownload"));
        assert_eq!(w.renamed("a.zip.crdownload", "a.zip"), Some("a.zip".into()));
        assert_eq!(w.renamed("notes.txt", "other.txt"), None);
        assert!(w.files.is_empty());
    }
    #[test] fn a_real_folder() {
        let d = super::super::util::test_dir("downloads");
        let (bus, inbox) = crate::bus::channel();
        let s = Downloads::start(bus, d.clone());
        std::thread::sleep(Duration::from_millis(200));
        let p = d.join("film.mkv.crdownload");
        let mut f = std::fs::File::create(&p).unwrap();
        for _ in 0..3 { std::io::Write::write_all(&mut f, &[0; 50_000]).unwrap(); std::thread::sleep(Duration::from_millis(1200)); }   // it is looked at once a second
        drop(f);
        std::fs::rename(&p, d.join("film.mkv")).unwrap();
        std::fs::write(d.join("gone.zip.part"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        std::fs::remove_file(d.join("gone.zip.part")).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        drop(s);
        let (mut best, mut done) = (0, vec![]);
        for e in inbox.drain() { match e {
            Event::Data(Update::Downloads(s)) => for a in s.active { if a.name == "film.mkv" { best = best.max(a.bytes) } },
            Event::Data(Update::Downloaded(p)) => done.push(p),
            _ => {}
        } }
        assert_eq!((best, done), (150_000, vec![d.join("film.mkv")]), "one finished, the cancelled one not");
    }
}
