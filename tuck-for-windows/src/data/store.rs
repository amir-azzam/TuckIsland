//! JSON files in one folder. Written whole to a temp file, then renamed. A file that can't be read is copied aside; if
//! even that fails, it is never written over.
//! A save that fails is kept and tried again, and `Update::Unsaved` tells the user.
use super::util::{lock, log_once, only_good, write_whole};
use crate::bus::{Bus, Event};
use serde::{Serialize, de::DeserializeOwned};
use std::{collections::{BTreeMap, HashSet}, io, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex}, thread::JoinHandle, time::{Duration, Instant}};

/// `fails`: how often in a row this file could not be written; `due`: when to try.
struct Job { bytes: Vec<u8>, due: Instant, fails: u32 }
#[derive(Default)]
struct Queue { waiting: BTreeMap<String, Job>, writing: bool, stop: bool, /** the user was told that saving fails */ told: bool }
/// How long after a failure it is tried again.
fn pause(fails: u32) -> Duration { Duration::from_secs(match fails { 0 | 1 => 1, 2 => 5, _ => 30 }) }
struct Files {
    dir: PathBuf,
    /// Files that couldn't be read nor copied: left alone.
    keep_off: Mutex<HashSet<String>>,
    disk: Mutex<()>, queue: Mutex<Queue>, bell: Condvar, bus: Mutex<Option<Bus>>,
}
struct Writer { files: Arc<Files>, thread: Option<JoinHandle<()>> }
#[derive(Clone)]
pub struct Store { w: Arc<Writer> }

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let files = Arc::new(Files { dir: dir.into(), keep_off: Default::default(), disk: Default::default(), queue: Default::default(), bell: Condvar::new(), bus: Default::default() });
        let f = files.clone();
        let thread = crate::keep::keep("tuck-store", move || f.run());
        Self { w: Arc::new(Writer { files, thread }) }
    }
    /// Where `Update::Unsaved` goes.
    pub fn tell(&self, bus: Bus) { *lock(&self.w.files.bus) = Some(bus); }
    pub fn dir(&self) -> &Path { &self.w.files.dir }
    /// `name` without ".json". Missing file: the default.
    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.w.files.path(name);
        let mut read = std::fs::read(&path);
        for _ in 0..3 {
            match &read { Err(e) if e.kind() != io::ErrorKind::NotFound => { std::thread::sleep(Duration::from_millis(30)); read = std::fs::read(&path) } _ => break }
        }
        match read {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return T::default(),
            Ok(b) => if let Ok(v) = serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)) { return v; },
            Err(_) => {}
        }
        log_once("a settings file could not be read; a copy was kept", name);
        self.keep_copy(name);
        T::default()
    }
    /// A list, entry by entry: one that can't be read is left out and the rest kept, after a copy of the file.
    pub fn load_list<T: DeserializeOwned>(&self, name: &str) -> Vec<T> {
        let mut all: serde_json::Value = self.load(name);
        if all.is_null() { return vec![]; }
        if only_good::<T>(&mut all) || !all.is_array() {
            self.keep_copy(name);
            // so that the next start doesn't find it again and make another copy
            if all.is_array() { self.save_soon(name, &all); }
        }
        serde_json::from_value(all).unwrap_or_default()
    }
    /// Puts a copy of the file aside, for when it can't be fully understood. Until that succeeds the file is never written over.
    pub fn keep_copy(&self, name: &str) { if !self.w.files.copy(name) { lock(&self.w.files.keep_off).insert(name.into()); } }
    pub fn save<T: Serialize + ?Sized>(&self, name: &str, value: &T) -> io::Result<()> {
        self.w.files.write(name, &serde_json::to_vec_pretty(value)?)
    }
    /// The same on the store's own thread; of several quick saves only the last is written. One that fails is tried
    /// again after 1, 5, then every 30 seconds.
    pub fn save_soon<T: Serialize + ?Sized>(&self, name: &str, value: &T) {
        let Ok(bytes) = serde_json::to_vec_pretty(value) else { return };
        let mut q = lock(&self.w.files.queue);
        let fails = q.waiting.get(name).map_or(0, |j| j.fails);
        q.waiting.insert(name.into(), Job { bytes, due: Instant::now(), fails });
        drop(q);
        self.w.files.bell.notify_all();
    }
    /// Waits until everything asked for is on disk, or was tried once more and failed. At most 5 seconds. (Also done
    /// when the last `Store` is dropped.)
    pub fn flush(&self) {
        let f = &self.w.files;
        let end = Instant::now() + Duration::from_secs(5);
        let mut q = lock(&f.queue);
        q.now();
        f.bell.notify_all();
        while q.writing || q.waiting.values().any(|j| j.due <= Instant::now()) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() { return; }
            q = f.bell.wait_timeout(q, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}
impl Queue { fn now(&mut self) { let now = Instant::now(); for j in self.waiting.values_mut() { j.due = now; } } }
impl Files {
    fn path(&self, name: &str) -> PathBuf { self.dir.join(format!("{name}.json")) }
    fn copy(&self, name: &str) -> bool {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let to = (0..100).map(|i| self.dir.join(if i == 0 { format!("{name}.broken-{stamp}.json") } else { format!("{name}.broken-{stamp}-{i}.json") })).find(|p| !p.exists());
        let from = self.path(name);
        to.is_some_and(|to| std::fs::copy(&from, to).is_ok()) || matches!(from.try_exists(), Ok(false))
    }
    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let _one = lock(&self.disk);
        if lock(&self.keep_off).contains(name) {
            // perhaps another program only held it for a while: once there is a copy, all is well
            if !self.copy(name) { return Err(io::Error::other("the file there could not be read, so it is left alone")); }
            lock(&self.keep_off).remove(name);
        }
        write_whole(&self.path(name), bytes)
    }
    fn say(&self, unsaved: bool) { if let Some(b) = &*lock(&self.bus) { b.send(Event::Data(super::Update::Unsaved(unsaved))); } }
    fn run(&self) {
        let mut q = lock(&self.queue);
        q.writing = false;
        loop {
            let now = Instant::now();
            let Some(name) = q.waiting.iter().find(|(_, j)| j.due <= now).map(|(n, _)| n.clone()) else {
                if q.stop { return; }
                q = match q.waiting.values().map(|j| j.due).min() {
                    None => self.bell.wait(q).unwrap_or_else(|e| e.into_inner()),
                    Some(due) => self.bell.wait_timeout(q, due - now).unwrap_or_else(|e| e.into_inner()).0,
                };
                continue;
            };
            let Some(mut job) = q.waiting.remove(&name) else { continue };
            q.writing = true;
            drop(q);
            // whatever goes wrong, the user's things stay in the queue
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.write(&name, &job.bytes))).unwrap_or_else(|_| Err(io::Error::other("broke")));
            q = lock(&self.queue);
            q.writing = false;
            if let Err(e) = done {
                log_once("saving failed; it will be tried again", e.kind());
                job.fails += 1;
                job.due = Instant::now() + pause(job.fails);
                // a newer save that came meanwhile stays, and is tried at once
                let fails = job.fails;
                q.waiting.entry(name).or_insert(job).fails = fails;
            } else if let Some(newer) = q.waiting.get_mut(&name) { newer.fails = 0; }
            let failing = q.waiting.values().any(|j| j.fails > 0);
            if failing != q.told { q.told = failing; self.say(failing); }
            self.bell.notify_all();
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        { let mut q = lock(&self.files.queue); q.stop = true; q.now(); }
        self.files.bell.notify_all();
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::util::test_dir, *};
    #[test] fn round_trip_and_missing() {
        let s = Store::new(test_dir("store"));
        assert_eq!(s.load::<Vec<u32>>("x"), Vec::<u32>::new());
        s.save("x", &vec![1, 2]).unwrap();
        assert_eq!(s.load::<Vec<u32>>("x"), [1, 2]);
        assert!(!s.dir().join("x.json.tmp").exists());
        for i in 0..50 { s.save_soon("x", &vec![i]); }
        s.flush();
        assert_eq!(s.load::<Vec<u32>>("x"), [49]);
    }
    #[test] fn a_broken_file_is_copied_before_it_is_replaced() {
        let d = test_dir("broken");
        std::fs::write(d.join("x.json"), "{ not json").unwrap();
        let s = Store::new(&d);
        assert_eq!(s.load::<Vec<u32>>("x"), Vec::<u32>::new());
        s.save("x", &vec![7]).unwrap();
        let kept: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("x.broken-")).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ not json");
    }
    #[test] fn what_cannot_be_read_nor_copied_is_never_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = test_dir("locked");
        std::fs::write(d.join("x.json"), "[1]").unwrap();
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(d.join("x.json")).unwrap();
        let s = Store::new(&d);
        assert_eq!(s.load::<Vec<u32>>("x"), Vec::<u32>::new());
        assert!(s.save("x", &vec![7]).is_err());
        drop(hold);
        assert_eq!(std::fs::read_to_string(d.join("x.json")).unwrap(), "[1]");
        // let go of, it is copied first
        s.save("x", &vec![7]).unwrap();
        assert_eq!(s.load::<Vec<u32>>("x"), [7]);
        assert!(std::fs::read_dir(&d).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("x.broken-") && std::fs::read_to_string(f.path()).unwrap() == "[1]"));
    }
    #[test] fn a_failed_save_is_kept_told_and_tried_again() {
        let d = test_dir("retry");
        let (bus, inbox) = crate::bus::channel();
        let told = || inbox.drain().into_iter().filter_map(|e| if let Event::Data(super::super::Update::Unsaved(u)) = e { Some(u) } else { None }).collect::<Vec<_>>();
        let s = Store::new(&d);
        s.tell(bus);
        // a folder where the file should be: every write fails
        std::fs::create_dir(d.join("x.json")).unwrap();
        s.save_soon("x", &1);
        s.flush();
        s.save_soon("x", &2);
        s.flush();
        s.save_soon("y", &3);
        s.flush();
        assert_eq!(told(), [true], "told once");
        assert_eq!(std::fs::read_to_string(d.join("y.json")).unwrap(), "3", "one bad file doesn't hold up the others");
        std::fs::remove_dir(d.join("x.json")).unwrap();
        s.flush();
        assert_eq!((std::fs::read_to_string(d.join("x.json")).unwrap().as_str(), told()), ("2", vec![false]));
        // by itself, without a flush
        std::fs::create_dir(d.join("z.json")).unwrap();
        s.save_soon("z", &4);
        std::thread::sleep(Duration::from_millis(200));
        std::fs::remove_dir(d.join("z.json")).unwrap();
        std::thread::sleep(Duration::from_millis(1300));
        assert_eq!((std::fs::read_to_string(d.join("z.json")).unwrap().as_str(), told()), ("4", vec![true, false]));
        assert_eq!([1, 2, 3, 9].map(|n| pause(n).as_secs()), [1, 5, 30, 30]);
    }
    #[test] fn one_bad_entry_loses_only_itself() {
        let d = test_dir("entries");
        std::fs::write(d.join("x.json"), "[1, \"two\", 3]").unwrap();
        std::fs::write(d.join("y.json"), "{}").unwrap();
        let s = Store::new(&d);
        let copies = |n: &str| std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with(n)).count();
        assert_eq!(s.load_list::<u32>("x"), [1, 3]);
        s.flush();
        assert_eq!(s.load_list::<u32>("x"), [1, 3]);
        assert_eq!(copies("x.broken-"), 1, "one copy, not one each start");
        assert!(s.load_list::<u32>("y").is_empty() && s.load_list::<u32>("none").is_empty());
        assert_eq!(copies("y.broken-"), 1);
    }
    #[test] fn the_last_drop_writes_what_waits() {
        let d = test_dir("drop");
        let s = Store::new(&d);
        s.save_soon("y", &5);
        drop(s);
        assert_eq!(std::fs::read_to_string(d.join("y.json")).unwrap(), "5");
    }
}
