//! The apps in the Start menu, Store apps too: names, icons, search, launch. Translated in part from Atoll's AppIndex
//! and ShellIcons (MIT).
use super::{Update, util::{fold, image_of, lock, log_once}};
use crate::bus::{Bus, Event, Image};
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex, mpsc}};
use windows::{Win32::{Foundation::SIZE, Graphics::Gdi::DeleteObject, System::Com::*, UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL}}, core::{GUID, HSTRING, PCWSTR}};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App { /** `shell:AppsFolder\...`; steady, fit for the settings */ pub id: String, pub name: String }

enum Ask { List, Icon(String, u32), Stop }
#[derive(Default)]
struct Icons { have: HashMap<(String, u32), Option<Image>>, asked: HashSet<(String, u32)> }
/// About 5 MB at 48 pixels.
const ICONS: usize = 600;
struct Inner { bus: Bus, apps: Mutex<Arc<Vec<App>>>, icons: Mutex<Icons> }
pub struct Apps { inner: Arc<Inner>, ask: mpsc::Sender<Ask>, read: std::sync::atomic::AtomicBool }
impl Apps {
    /// Reads the list in the background, then sends `Update::Apps`.
    pub fn start(bus: Bus) -> Self {
        let inner = Arc::new(Inner { bus, apps: Mutex::default(), icons: Mutex::default() });
        let (ask, asked) = mpsc::channel();
        let i = inner.clone();
        crate::keep::keep("tuck-apps", move || i.run(&asked));
        Self { inner, ask, read: Default::default() }
    }
    /// By name. Empty the first time: reading the list loads a good part of Windows' shell, so it waits until someone
    /// asks; `Update::Apps` tells when it is there.
    pub fn all(&self) -> Arc<Vec<App>> {
        if !self.read.swap(true, std::sync::atomic::Ordering::Relaxed) { let _ = self.ask.send(Ask::List); }
        lock(&self.inner.apps).clone()
    }
    /// Read the list again (an app was installed).
    pub fn refresh(&self) { let _ = self.ask.send(Ask::List); }
    /// The icon of an app id or of any file's path. None the first time: it comes as `Update::Icon`, and is kept.
    pub fn icon(&self, id: &str, size: u32) -> Option<Image> {
        let key = (id.to_string(), size.clamp(16, 256));
        let mut i = lock(&self.inner.icons);
        if let Some(x) = i.have.get(&key) { return x.clone(); }
        if i.asked.insert(key.clone()) { let _ = self.ask.send(Ask::Icon(key.0, key.1)); }
        None
    }
    /// An app id, a file or a folder. For a web address use `open_web`.
    pub fn launch(&self, id: &str) {
        let path = std::path::Path::new(id);
        if id.starts_with(FOLDER) || path.is_absolute() { open(id.into()); }
    }
    /// Opens an https or http address in the browser; anything else is refused.
    pub fn open_web(&self, url: &str) { if is_web(url) { open(url.into()); } }
    /// Opens a page of Windows' Settings, an `ms-settings:` address; anything else is refused.
    pub fn open_settings(&self, page: &str) { if is_settings(page) { open(page.into()); } }
}
impl Drop for Apps { fn drop(&mut self) { let _ = self.ask.send(Ask::Stop); } }
const FOLDER: &str = "shell:AppsFolder\\";
/// A Start menu entry by its id, if there is one.
pub fn entry(id: &str) -> Option<crate::core::dock::Pin> { unsafe {
    let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(id), None).ok()?;
    Some(crate::core::dock::Pin { id: id.into(), name: name(&i, SIGDN_NORMALDISPLAY)?, exe: crate::sys::running::target(id) })
} }
fn is_web(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    (l.starts_with("https://") || l.starts_with("http://")) && !url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"')
}
fn is_settings(page: &str) -> bool {
    page.strip_prefix("ms-settings:").is_some_and(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.?=&".contains(c)))
}
/// COM on this thread for as long as it lives.
pub struct Com;
#[allow(clippy::new_without_default)]
impl Com { pub fn new() -> Self { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); } Com } }
impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() } } }
/// On a thread of its own: starting an app can take seconds.
pub fn open(what: String) {
    let _ = std::thread::Builder::new().name("tuck-open".into()).spawn(move || unsafe {
        let _com = Com::new();
        let file = HSTRING::from(what);
        let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, lpFile: PCWSTR(file.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
        if let Err(e) = ShellExecuteExW(&mut info) { log_once("could not open an app", e.code()); }
    });
}
impl Inner {
    fn run(&self, asked: &mpsc::Receiver<Ask>) {
        let _com = Com::new();
        while let Ok(a) = asked.recv() {
            match a {
                Ask::List => match list() {
                    Ok(l) => { *lock(&self.apps) = Arc::new(l); self.bus.send(Event::Data(Update::Apps)); }
                    Err(e) => log_once("the Start menu could not be read", e.code()),
                },
                Ask::Icon(id, size) => {
                    let got = icon(&id, size);
                    let key = (id, size);
                    {
                        let mut i = lock(&self.icons);
                        if i.have.len() >= ICONS { i.have.clear(); }
                        i.asked.remove(&key);
                        i.have.insert(key.clone(), got.clone());
                    }
                    if let Some(img) = got { self.bus.send(Event::Data(Update::Icon(key.0, img))); }
                }
                Ask::Stop => return,
            }
        }
    }
}
unsafe fn name(i: &IShellItem, kind: SIGDN) -> Option<String> { unsafe {
    let p = i.GetDisplayName(kind).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    s.filter(|s| !s.trim().is_empty())
} }
/// Everything in the Start menu's "All apps": programs and Store apps alike.
pub fn list() -> windows::core::Result<Vec<App>> { unsafe {
    const APPS_FOLDER: GUID = GUID::from_u128(0x1e87508d_89c2_42f0_8a7e_645a0f50ca58);
    let folder: IShellItem = SHGetKnownFolderItem(&APPS_FOLDER, KF_FLAG_DEFAULT, None)?;
    let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
    let mut out: Vec<App> = vec![];
    let mut seen = HashSet::new();
    loop {
        let mut one = [None];
        if all.Next(&mut one, None).is_err() { break; }
        let [Some(i)] = one else { break };
        let (Some(name), Some(id)) = (name(&i, SIGDN_NORMALDISPLAY), name(&i, SIGDN_PARENTRELATIVEPARSING)) else { continue };
        if wanted(&name, &id) && seen.insert(fold(&name)) { out.push(App { id: format!("{FOLDER}{id}"), name }); }
    }
    out.sort_by_cached_key(|a| fold(&a.name));
    Ok(out)
} }
/// Not uninstallers, nor links to websites that programs put beside themselves.
fn wanted(name: &str, id: &str) -> bool {
    let n = fold(name);
    !["uninstall", "الغاء تثبيت", "ازاله تثبيت", "الغاء التثبيت"].iter().any(|u| n.contains(u)) && !is_web(id)
}
pub fn icon(id: &str, size: u32) -> Option<Image> { unsafe {
    let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(id), None).ok()?;
    let bmp = item.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY).ok()?;
    let img = image_of(bmp, false, 4 * 1024 * 1024);
    let _ = DeleteObject(bmp.into());
    img
} }
/// For the dock: the largest real picture, on a canvas of `n` pixels, as large to the eye as the others.
pub fn dock_icon(id: &str, n: u32) -> Option<Image> {
    let (w, h, p) = crate::core::icon::best(|s| icon(id, s).map(|i| (i.w, i.h, i.bgra.to_vec())))?;
    Some(Image { w: n, h: n, bgra: Arc::new(crate::core::icon::even(w, h, &p, n)) })
}
fn score(name: &str, q: &str) -> u32 {
    let words = || name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    if name == q { 100 } else if name.starts_with(q) { 80 } else if words().any(|w| w.starts_with(q)) { 60 }
    // "vsc" for Visual Studio Code
    else if q.chars().count() >= 2 && words().filter_map(|w| w.chars().next()).collect::<String>().starts_with(q) { 50 }
    // "studio code vis": every word begins one of the name's
    else if q.contains(' ') && q.split(' ').all(|p| words().any(|w| w.starts_with(p))) { 45 }
    else if q.chars().count() >= 2 && name.contains(q) { 30 } else { 0 }
}
/// With scores (0..100), best first.
pub(super) fn ranked<'a>(apps: &'a [App], text: &str, max: usize) -> Vec<(&'a App, u32)> {
    let q = fold(text.trim());
    if q.is_empty() { return vec![]; }
    let mut v: Vec<(&App, u32)> = apps.iter().map(|a| (a, score(&fold(&a.name), &q))).filter(|x| x.1 > 0).collect();
    v.sort_by_key(|(a, s)| (std::cmp::Reverse(*s), a.name.len()));
    v.truncate(max);
    v
}
/// Best first.
pub fn search<'a>(apps: &'a [App], text: &str, max: usize) -> Vec<&'a App> { ranked(apps, text, max).into_iter().map(|x| x.0).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn finds_the_best_first() {
        let apps: Vec<App> = ["Microsoft Edge", "Edge Tools", "Visual Studio Code", "Knowledge Base", "الآلة الحاسبة"].iter().map(|n| App { id: n.to_string(), name: n.to_string() }).collect();
        let f = |q| search(&apps, q, 5).iter().map(|a| a.name.as_str()).collect::<Vec<_>>();
        assert_eq!(f("edge"), ["Edge Tools", "Microsoft Edge", "Knowledge Base"]);
        assert_eq!(f("vsc"), ["Visual Studio Code"]);
        assert_eq!(f("code vis"), ["Visual Studio Code"]);
        assert_eq!(f("الالة"), ["الآلة الحاسبة"]);
        assert!(f("").is_empty() && f("zz").is_empty() && f("  ").is_empty());
    }
    #[test] fn only_settings_pages_are_settings_pages() {
        assert!(is_settings("ms-settings:privacy-notifications") && is_settings("ms-settings:"));
        for bad in ["", "https://a.example", "C:/x.exe", "ms-settings:a b", "ms-settings:\\..\\x", "file:ms-settings:x"] { assert!(!is_settings(bad), "{bad}"); }
    }
    #[test] fn what_is_left_out() {
        assert!(wanted("Paint", "x!App") && !wanted("Uninstall Foo", "x") && !wanted("Foo website", "https://foo.example/"));
        assert!(is_web("https://a.example/?q=1") && !is_web("file:///c:/x.exe") && !is_web("https://a \"b"));
    }
}
