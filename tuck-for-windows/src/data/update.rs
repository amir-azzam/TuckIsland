//! Looks for a newer Tuck on GitHub, downloads the installer and checks it against the release's SHA-256 file. Never
//! installs by itself. No address set: does nothing. Translated in part from Atoll's Updater (MIT).
//!
//! A release needs `...setup.exe` and its checksum: `...setup.exe.sha256`, or a `SHA256SUMS` / `checksums.txt` that names it.
use super::util::{Wake, get, lock, web};
use crate::bus::{Bus, Event};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::{Read, Write}, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, Ordering}}, time::Duration};
/// "owner/repo". None until Tuck has a home.
pub const REPO: Option<&str> = None;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem { Offline, /** no installer, or no checksum to check it with */ NotUsable, /** the file is not what was published: deleted */ WrongChecksum, Disk }
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// No address is set: it never looks.
    Off,
    /// It will look; no answer yet.
    #[default] Nothing,
    UpToDate,
    Available { version: String, page: String },
    Downloading { version: String, /** 0..1 */ done: f32 },
    /// Checked. Run it only on the user's click, after `verify(path, sha256)` once more.
    Ready { version: String, path: PathBuf, sha256: String },
    Failed(Problem),
}
#[derive(Clone, Debug, PartialEq)]
struct Release { version: String, page: String, setup: Option<(String, String)>, sums: Option<String> }

/// "v1.2.3-beta.1" to numbers that compare; a beta is older than its own release.
fn version(s: &str) -> Option<([u32; 3], bool, Vec<u32>)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split('+').next()?;
    let (n, pre) = s.split_once('-').map_or((s, None), |(n, p)| (n, Some(p)));
    let mut v = [0; 3];
    for (i, p) in n.split('.').enumerate() { let p = p.parse().ok()?; if i < 3 { v[i] = p; } }
    Some((v, pre.is_none(), pre.unwrap_or("").split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect()))
}
fn newer(tag: &str, current: &str) -> bool { matches!((version(tag), version(current)), (Some(a), Some(b)) if a > b) }

/// GitHub's answer about the latest release; None: not understood.
fn release(json: &str, repo: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let tag = v["tag_name"].as_str()?;
    version(tag)?;
    // only files of this very repository's releases
    let ours = format!("https://github.com/{repo}/releases/");
    let files: Vec<(&str, &str)> = v["assets"].as_array()?.iter().filter_map(|a| Some((a["name"].as_str()?, a["browser_download_url"].as_str()?)))
        .filter(|(_, u)| u.get(..ours.len()).is_some_and(|p| p.eq_ignore_ascii_case(&ours))).collect();
    let setup = files.iter().find(|(n, _)| n.to_ascii_lowercase().ends_with("setup.exe"));
    let sums = files.iter().find(|(n, _)| setup.is_some_and(|s| n.eq_ignore_ascii_case(&format!("{}.sha256", s.0))))
        .or_else(|| files.iter().find(|(n, _)| ["sha256sums", "sha256sums.txt", "checksums.txt"].contains(&n.to_ascii_lowercase().as_str())));
    Some(Release {
        version: tag.trim_start_matches(['v', 'V']).into(), page: format!("{ours}tag/{}", super::util::percent(tag)),
        setup: setup.map(|(n, u)| (n.to_string(), u.to_string())), sums: sums.map(|s| s.1.to_string()),
    })
}
/// The checksum of `file` in a "hash  name" list, or a file that is only the hash.
fn checksum(sums: &str, file: &str) -> Option<String> {
    let good = |h: &str| (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase());
    let lines: Vec<&str> = sums.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if let [one] = lines[..] && !one.contains(char::is_whitespace) { return good(one); }
    lines.iter().find_map(|l| { let (h, n) = l.split_once(char::is_whitespace)?; (n.trim().trim_start_matches('*') == file).then(|| good(h))? })
}
fn hash(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let (mut h, mut b) = (Sha256::new(), vec![0; 1 << 16]);
    loop { let n = f.read(&mut b)?; if n == 0 { break; } h.update(&b[..n]); }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
pub fn verify(path: &Path, sha256: &str) -> bool { hash(path).is_ok_and(|h| h.eq_ignore_ascii_case(sha256)) }

const LOOK: u8 = 1;
const FETCH: u8 = 2;
struct Inner { bus: Bus, repo: String, current: String, dir: PathBuf, state: Mutex<State>, ask: AtomicU8, wake: Wake, stop: AtomicBool }
pub struct Updater { inner: Option<Arc<Inner>> }
impl Updater {
    /// Looks now and once a day. `current`: `env!("CARGO_PKG_VERSION")`. `dir`: where the installer is put.
    pub fn start(bus: Bus, repo: Option<&str>, current: &str, dir: PathBuf) -> Self {
        let Some(repo) = repo else { bus.send(Event::Data(super::Update::Update(State::Off))); return Self { inner: None } };
        let inner = Arc::new(Inner { bus, repo: repo.into(), current: current.into(), dir, state: Mutex::default(), ask: AtomicU8::new(LOOK), wake: Wake::new(), stop: AtomicBool::new(false) });
        let i = inner.clone();
        crate::keep::keep("tuck-update", move || i.run());
        Self { inner: Some(inner) }
    }
    fn ask(&self, what: u8) { if let Some(i) = &self.inner { i.ask.fetch_or(what, Ordering::AcqRel); i.wake.wake(); } }
    pub fn check(&self) { self.ask(LOOK) }
    /// Download what `Available` told of.
    pub fn download(&self) { self.ask(FETCH) }
    pub fn state(&self) -> State { self.inner.as_ref().map_or(State::Off, |i| lock(&i.state).clone()) }
}
impl Drop for Updater { fn drop(&mut self) { if let Some(i) = &self.inner { i.stop.store(true, Ordering::Release); i.wake.wake(); } } }
impl Inner {
    fn say(&self, s: State) { *lock(&self.state) = s.clone(); self.bus.send(Event::Data(super::Update::Update(s))); }
    fn run(&self) {
        let mut found: Option<Release> = None;
        loop {
            if self.stop.load(Ordering::Acquire) { return; }
            let ask = self.ask.swap(0, Ordering::AcqRel);
            if ask & LOOK != 0 && !matches!(*lock(&self.state), State::Ready { .. }) {
                match get(&web(Duration::from_secs(20)), &format!("https://api.github.com/repos/{}/releases/latest", self.repo), 4 << 20).ok().map(|t| release(&t, &self.repo)) {
                    None => self.say(State::Failed(Problem::Offline)),
                    Some(Some(r)) if newer(&r.version, &self.current) => { self.say(State::Available { version: r.version.clone(), page: r.page.clone() }); found = Some(r); }
                    Some(_) => self.say(State::UpToDate),
                }
            }
            if ask & FETCH != 0 && let Some(r) = &found { let s = self.fetch(r).unwrap_or_else(State::Failed); if self.stop.load(Ordering::Acquire) { return; } self.say(s); }
            if self.ask.load(Ordering::Acquire) == 0 { self.wake.wait(Some(Duration::from_secs(86_400))); if self.ask.load(Ordering::Acquire) == 0 { self.ask.store(LOOK, Ordering::Release); } }
        }
    }
    fn fetch(&self, r: &Release) -> Result<State, Problem> {
        let ((name, url), sums) = r.setup.as_ref().zip(r.sums.as_ref()).ok_or(Problem::NotUsable)?;
        let say = |done| self.say(State::Downloading { version: r.version.clone(), done });
        say(0.0);
        let want = checksum(&get(&web(Duration::from_secs(20)), sums, 1 << 20).map_err(|_| Problem::Offline)?, name).ok_or(Problem::NotUsable)?;
        std::fs::create_dir_all(&self.dir).map_err(|_| Problem::Disk)?;
        let path = self.dir.join("tuck-setup.exe");
        let part = self.dir.join("tuck-setup.part");
        let mut resp = web(Duration::from_secs(1800)).get(url).call().map_err(|_| Problem::Offline)?;
        let total = resp.body().content_length().unwrap_or(0);
        let mut from = resp.body_mut().with_config().limit(1 << 30).reader();
        let mut to = std::fs::File::create(&part).map_err(|_| Problem::Disk)?;
        let (mut b, mut done, mut told) = (vec![0; 1 << 16], 0u64, 0u64);
        loop {
            if self.stop.load(Ordering::Acquire) { drop(to); let _ = std::fs::remove_file(&part); return Err(Problem::Offline); }
            let n = from.read(&mut b).map_err(|_| Problem::Offline)?;
            if n == 0 { break; }
            to.write_all(&b[..n]).map_err(|_| Problem::Disk)?;
            done += n as u64;
            if total > 0 && (done - told) * 100 >= total { told = done; say(done as f32 / total as f32); }
        }
        to.sync_all().map_err(|_| Problem::Disk)?;
        drop(to);
        if !verify(&part, &want) { let _ = std::fs::remove_file(&part); return Err(Problem::WrongChecksum); }
        std::fs::rename(&part, &path).map_err(|_| Problem::Disk)?;
        Ok(State::Ready { version: r.version.clone(), path, sha256: want })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHA: &str = "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF";
    #[test] fn versions() {
        for (tag, current, update) in [("v2.0.1", "2.0.0", true), ("2.0.1", "2.0.0", true), ("v2.1", "2.0.9", true), ("v2.0.10", "2.0.9", true), ("v2.0.0", "2.0.0", false), ("v1.9.9", "2.0.0", false), ("v2.0.0.7", "2.0.0", false), ("nightly", "2.0.0", false),
            ("v2.3.0", "2.3.0-beta.1", true), ("v2.2.0", "2.3.0-beta.1", false), ("v2.3.0-beta.2", "2.3.0-beta.1", true), ("v2.3.0-beta.1", "2.3.0", false)] { assert_eq!(newer(tag, current), update, "{tag} {current}"); }
    }
    #[test] fn only_this_repositorys_files() {
        let json = |url: &str| format!(r#"{{"tag_name":"v1.2.0","assets":[{{"name":"Tuck-setup.exe","browser_download_url":"{url}Tuck-setup.exe"}},{{"name":"SHA256SUMS","browser_download_url":"{url}SHA256SUMS"}}]}}"#);
        let r = release(&json("https://github.com/a/tuck/releases/download/v1.2.0/"), "a/tuck").unwrap();
        assert!(r.version == "1.2.0" && r.setup.is_some() && r.sums.is_some());
        for bad in ["https://github.com.evil.example/a/tuck/releases/", "http://github.com/a/tuck/releases/", "https://github.com/b/tuck/releases/", "file:///C:/"] {
            let r = release(&json(bad), "a/tuck").unwrap();
            assert!(r.setup.is_none() && r.sums.is_none(), "{bad}");
        }
        assert!(release("{}", "a/tuck").is_none());
    }
    #[test] fn checksums() {
        let want = Some(SHA.to_ascii_lowercase());
        assert_eq!(checksum(SHA, "a.exe"), want);
        assert_eq!(checksum(&format!("{}  b.exe\n{SHA} *a.exe\n", "0".repeat(64)), "a.exe"), want);
        assert_eq!(checksum(&format!("{SHA}  b.exe"), "a.exe"), None);
        assert_eq!(checksum("abc", "a.exe"), None);
    }
    #[test] fn a_changed_file_is_refused() {
        let p = super::super::util::test_dir("update").join("x");
        std::fs::write(&p, "abc").unwrap();
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(&p, sha));
        std::fs::write(&p, "abd").unwrap();
        assert!(!verify(&p, sha));
    }
    #[test] fn no_address_does_nothing() {
        let (bus, inbox) = crate::bus::channel();
        let u = Updater::start(bus, REPO, "0.1.0", PathBuf::new());
        u.check(); u.download();
        assert_eq!(u.state(), State::Off);
        assert!(matches!(&inbox.drain()[..], [Event::Data(super::super::Update::Update(State::Off))]));
    }
}
