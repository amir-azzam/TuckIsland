//! Small things the data services share.
use crate::bus::Image;
use serde_json::Value;
use std::{collections::HashSet, io::Write, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard}, time::Duration};
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, System::{Com::CoTaskMemFree, Threading::*}, UI::Shell::*}, core::GUID};

/// A lock that a panic elsewhere doesn't poison for good.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// Says a problem once per `what`, then is quiet. Never pass the user's own text, addresses or file names.
pub fn log_once(what: &'static str, detail: impl std::fmt::Display) {
    static SAID: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    if lock(&SAID).get_or_insert_default().insert(what) { crate::note!("{what}: {detail}"); }
}

/// What a service's thread sleeps on: woken by `wake`, by the time running out, or (after the PC slept past it) as
/// soon as the PC is back, which an ordinary timed wait does not do.
pub struct Wake { event: HANDLE, timer: HANDLE }
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}
impl Wake {
    pub fn new() -> Self { unsafe {
        Self { event: CreateEventW(None, false, false, None).unwrap_or_default(), timer: CreateWaitableTimerW(None, false, None).unwrap_or_default() }
    } }
    pub fn wake(&self) { unsafe { let _ = SetEvent(self.event); } }
    pub fn event(&self) -> HANDLE { self.event }
    /// None: until woken.
    pub fn wait(&self, time: Option<Duration>) { unsafe {
        let Some(t) = time else {
            if WaitForSingleObject(self.event, INFINITE) == WAIT_FAILED { std::thread::sleep(Duration::from_secs(1)); }
            return;
        };
        let since_1601 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default() + Duration::from_secs(11_644_473_600) + t;
        let due = (since_1601.as_nanos() / 100).min(i64::MAX as u128) as i64;
        let set = SetWaitableTimer(self.timer, &due, 0, None, None, false).is_ok();
        let ms = t.as_micros().div_ceil(1000).min(INFINITE as u128 - 1) as u32;
        let both = [self.event, self.timer];
        if WaitForMultipleObjects(&both[..if set { 2 } else { 1 }], false, ms) == WAIT_FAILED { std::thread::sleep(t.min(Duration::from_secs(1))); }
        let _ = CancelWaitableTimer(self.timer);
    } }
}
impl Drop for Wake { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.event); let _ = CloseHandle(self.timer); } } }

/// Written whole beside it, then put in its place.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> { write_beside(path, bytes, |tmp| std::fs::rename(tmp, path)) }
/// The same for a file that must not be there yet: `AlreadyExists` when it is, up to the last moment.
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use windows::{Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW}, core::HSTRING};
    write_beside(path, bytes, |tmp| unsafe { MoveFileExW(&HSTRING::from(tmp), &HSTRING::from(path), MOVEFILE_WRITE_THROUGH) }
        .map_err(|_| std::io::Error::last_os_error()))
}
fn write_beside(path: &Path, bytes: &[u8], put: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let done = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        put(&tmp)
    })();
    if done.is_err() { let _ = std::fs::remove_file(&tmp); }
    done
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> { unsafe {
    let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    s.map(PathBuf::from)
} }

/// The web, asked politely: https only, nothing personal in the headers.
/// Encryption and certificates by Windows itself.
pub fn tls() -> ureq::tls::TlsConfig { ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build() }
pub fn web(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().tls_config(tls()).user_agent("Tuck").https_only(true).timeout_global(Some(timeout)).build().into()
}
pub fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Result<String, ureq::Error> {
    let mut r = agent.get(url).call()?;
    let bytes = r.body_mut().with_config().limit(limit).read_to_vec()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
pub fn percent(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) }
    }
    o
}

/// For comparing words: lower case, Arabic letters in one form, no vowel marks, ordinary digits.
pub fn fold(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).filter_map(|c| Some(match c {
        '\u{064B}'..='\u{0652}' | '\u{0640}' | '\u{0670}' | '\u{200E}' | '\u{200F}' => return None,
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا', 'ة' => 'ه', 'ى' => 'ي',
        '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
        '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
        '٫' => '.',
        _ => c,
    })).collect()
}

/// A bitmap as premultiplied BGRA. `opaque`: it has no transparency worth reading.
pub fn image_of(bmp: HBITMAP, opaque: bool, max_bytes: usize) -> Option<Image> { unsafe {
    let mut b = BITMAP::default();
    if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 { return None; }
    let (w, h) = (b.bmWidth, b.bmHeight.checked_abs()?);
    let bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w <= 0 || h <= 0 || bytes > max_bytes { return None; }
    let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u8; bytes];
    let dc = CreateCompatibleDC(None);
    let got = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if got != h { return None; }
    if opaque || px.chunks_exact(4).all(|p| p[3] == 0) { px.chunks_exact_mut(4).for_each(|p| p[3] = 255); }
    else { premultiply(&mut px); }
    Some(Image { w: w as u32, h: h as u32, bgra: Arc::new(px) })
} }
/// Windows hands out icons with plain colours or premultiplied ones and doesn't say which. A colour stronger than its
/// alpha can only be plain.
fn premultiply(px: &mut [u8]) {
    if !px.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3].saturating_add(1))) { return; }
    for p in px.chunks_exact_mut(4) { let a = u32::from(p[3]); for c in &mut p[..3] { *c = ((u32::from(*c) * a + 127) / 255) as u8; } }
}

/// Drops what can't be read as a `T` from a JSON list, and keeps the rest. True: something was dropped.
pub fn only_good<T: serde::de::DeserializeOwned>(list: &mut Value) -> bool {
    let Some(a) = list.as_array_mut() else { return false };
    let n = a.len();
    a.retain(|v| T::deserialize(v).is_ok());
    a.len() != n
}
/// Reads a saved object field by field: one that can't be read takes its default alone, unknown ones are passed over.
/// True: something could not be read.
pub fn lenient<T: Default + serde::Serialize + serde::de::DeserializeOwned>(saved: Value) -> (T, bool) {
    let mut lost = false;
    let (Ok(mut good), Value::Object(saved)) = (serde_json::to_value(T::default()), saved) else { return (T::default(), false) };
    for (key, v) in saved {
        let Some(old) = good.get(&key).cloned() else { continue };
        good[&key] = v;
        if T::deserialize(&good).is_err() { good[&key] = old; lost = true; }
    }
    (serde_json::from_value(good).unwrap_or_default(), lost)
}

/// A list kept on disk and told to the bus on every change.
pub struct List<T> { items: Mutex<Vec<T>>, bus: crate::bus::Bus, store: super::store::Store, name: &'static str, tell: fn(Vec<T>) -> super::Update }
impl<T: Clone + PartialEq + serde::Serialize + serde::de::DeserializeOwned> List<T> {
    pub fn start(bus: crate::bus::Bus, store: super::store::Store, name: &'static str, tell: fn(Vec<T>) -> super::Update) -> Self {
        let items: Vec<T> = store.load_list(name);
        bus.send(crate::bus::Event::Data(tell(items.clone())));
        Self { items: Mutex::new(items), bus, store, name, tell }
    }
    pub fn all(&self) -> Vec<T> { lock(&self.items).clone() }
    pub fn change<R>(&self, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        let mut l = lock(&self.items);
        let before = l.clone();
        let r = f(&mut l);
        if *l != before {
            self.store.save_soon(self.name, &*l);
            self.bus.send(crate::bus::Event::Data((self.tell)(l.clone())));
        }
        r
    }
}
/// An id no item of the list has.
pub fn next_id(ids: impl Iterator<Item = u64>) -> u64 { ids.max().unwrap_or(0) + 1 }

#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tuck-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn waking_and_waiting() {
        let w = Arc::new(Wake::new());
        let t = std::time::Instant::now();
        w.wait(Some(Duration::from_millis(60)));
        assert!(t.elapsed() >= Duration::from_millis(55) && t.elapsed() < Duration::from_secs(2));
        let w2 = w.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(50)); w2.wake(); });
        let t = std::time::Instant::now();
        w.wait(Some(Duration::from_secs(20)));
        assert!(t.elapsed() < Duration::from_secs(5));
    }
    #[test] fn folding() { assert_eq!(fold("إلى الغُرْفة ٢٠ ABC"), "الي الغرفه 20 abc"); }
    #[test] fn plain_colours_are_premultiplied_once() {
        let mut p = vec![200, 100, 0, 128, 9, 9, 9, 255];
        premultiply(&mut p);
        assert_eq!(p, [100, 50, 0, 128, 9, 9, 9, 255]);
        premultiply(&mut p);
        assert_eq!(p, [100, 50, 0, 128, 9, 9, 9, 255]);
    }
    #[test] fn percent_encoding() { assert_eq!(percent("a b&ق"), "a%20b%26%D9%82"); }
}
