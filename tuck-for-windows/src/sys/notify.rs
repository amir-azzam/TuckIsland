//! Windows' notifications on the island, with Windows' own popups kept unseen while we show them.
//! Reading follows Atoll's NotificationMirror.cs (MIT). Notification text never goes to a log.
//!
//! Windows gives change events only to packaged apps, and reading the list is not free (30 ms with 30
//! entries). So it is read when Windows puts a popup up, when the time stamp of Windows' own notification file moves
//! (looked at once a second; the file itself is never read), and every 30 s to be safe.
use crate::bus::{Bus, Event, Image};
use std::{collections::{HashMap, HashSet}, sync::{Arc, atomic::{AtomicU8, Ordering::SeqCst}, mpsc}, time::{Duration, Instant}};
use windows::{core::*, ApplicationModel::AppDisplayInfo, Graphics::Imaging::*, UI::Notifications::{*, Management::*}, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, Storage::Packaging::Appx::GetApplicationUserModelId, System::{Com::*, Threading::*, WinRT::*}, UI::{Shell::{*, PropertiesSystem::*}, WindowsAndMessaging::*}}};

mod popups;
mod launch;
mod cleared;
use cleared::Cleared;
pub use popups::{WATCHDOG_ARG, guard_path, guarded, on_guard, look as popup_state, report as popup_report, guard_main, run_watchdog_if_asked};

#[derive(Clone, Debug, PartialEq)]
pub struct Notice { pub id: u32, pub app_id: String, pub app: String, pub title: String, pub body: String, pub icon: Option<Image>, pub at: chrono::DateTime<chrono::Local>, /** there before we started: list it, don't pop it */ pub old: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access { Allowed, Denied, Unknown }

enum Cmd { Look, Dismiss(u32), Clear, Break, Stop }
pub struct Notify { tx: mpsc::Sender<Cmd>, access: Arc<AtomicU8>, popups: Option<Arc<popups::Popups>> }
impl Notify {
    pub fn start(bus: Bus) -> Self {
        // An older run that was ended the hard way may have left them hidden.
        std::thread::spawn(|| if popups::look().1 > 0 { popups::restore_leftover() });
        let (tx, rx) = mpsc::channel();
        let access = Arc::new(AtomicU8::new(2));
        let t = tx.clone();
        let popups = popups::Popups::start(move || { let _ = t.send(Cmd::Look); }).map(Arc::new);
        let (a, p) = (access.clone(), popups.as_ref().map(Arc::downgrade));
        let (mut known, mut first) = (HashMap::new(), true);
        let mut cleared = Cleared::load(crate::data::dir().join("cleared.json"));
        crate::keep::keep_trying("notify", move || {
            let nudge = || if let Some(p) = p.as_ref().and_then(|p| p.upgrade()) { p.nudge() };
            // however it ends: nobody reads now, so Windows shows its own
            struct Stopped<'a>(&'a dyn Fn());
            impl Drop for Stopped<'_> { fn drop(&mut self) { popups::reading(false); (self.0)(); } }
            let _stopped = Stopped(&nudge);
            run(&bus, &rx, &a, &nudge, &mut known, &mut first, &mut cleared)
        });
        Self { tx, access, popups }
    }
    pub fn access(&self) -> Access { match self.access.load(SeqCst) { 0 => Access::Allowed, 1 => Access::Denied, _ => Access::Unknown } }
    /// Keep Windows' popups unseen. Always undone on drop; a crash must not leave them hidden (see `restore`).
    /// Takes effect only while notifications can be read and the watchdog runs; otherwise Windows keeps showing its own.
    pub fn hide_popups(&self, on: bool) { if let Some(p) = &self.popups { p.hide(on) } }
    /// For the live test.
    #[doc(hidden)]
    pub fn break_down(&self) { let _ = self.tx.send(Cmd::Break); }
    pub fn dismiss(&self, id: u32) { let _ = self.tx.send(Cmd::Dismiss(id)); }
    pub fn clear(&self) { let _ = self.tx.send(Cmd::Clear); }
    /// What a notice is about, as near as Windows lets us know: a screenshot opens itself, else the app comes forward.
    /// An app that gives its notices an address of their own (Slack: the chat) is opened there.
    pub fn open_from(&self, app_id: &str, notice: u32, at: chrono::DateTime<chrono::Local>) {
        let id = app_id.to_string();
        if !id.starts_with("Microsoft.ScreenSketch") {
            let _ = std::thread::Builder::new().name("open chat".into()).spawn(move || if !launch::address(notice).is_some_and(|a| launch::go(&a)) && !id.is_empty() { open(&id) });
            return;
        }
        let _ = std::thread::Builder::new().name("open shot".into()).spawn(move || match shot_near(at) { Some(p) => open_shot(&id, &p), None => open(&id) });
    }
    /// Bring the app that sent it to the front (start it if needed).
    pub fn open(&self, app_id: &str) {
        let id = app_id.to_string();
        if !id.is_empty() { let _ = std::thread::Builder::new().name("open app".into()).spawn(move || open(&id)); }
    }
}
impl Drop for Notify { fn drop(&mut self) { let _ = self.tx.send(Cmd::Stop); } }

/// Puts Windows' popups back as they were. Safe to call any time, at start and from a panic hook.
/// They stay with Windows until `hide_popups(true)` is called again.
pub fn restore() { popups::restore() }

// ---------------------------------------------------------------- the reader

fn run(bus: &Bus, rx: &mpsc::Receiver<Cmd>, access: &AtomicU8, nudge: &dyn Fn(), known: &mut HashMap<u32, i64>, first: &mut bool, cleared: &mut Cleared) -> bool {
    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
    let listener = match UserNotificationListener::Current() { Ok(l) => l, Err(e) => { crate::note!("notifications: no listener: {}", e.code()); access.store(1, SeqCst); return false; } };
    let note = |s: UserNotificationListenerAccessStatus| access.store(match s { UserNotificationListenerAccessStatus::Allowed => 0, UserNotificationListenerAccessStatus::Denied => 1, _ => 2 }, SeqCst);
    if let Ok(s) = listener.RequestAccessAsync().and_then(|o| o.join()) { note(s); }
    let mut icons: HashMap<String, Option<Image>> = HashMap::new();
    let (mut bad, mut healthy) = (0u32, false);
    loop {
        // Taken before reading: a write during the read makes us read again.
        let (seen, at) = (stamp(), Instant::now());
        if access.load(SeqCst) == 0 {
            match read(bus, &listener, known, &mut icons, *first, cleared) {
                // after a long sleep Windows' own were shown again: hide them now, not at the next one
                Ok(()) => { *first = false; bad = 0; let late = popups::overdue(); popups::reading(true); if !healthy || late { healthy = true; nudge(); } }
                Err(e) => {
                    bad += 1;
                    if bad == 1 { crate::note!("notifications: could not read the list: {}", e.code()); }
                    if bad == 3 { healthy = false; popups::reading(false); nudge(); }
                    if let Ok(s) = listener.GetAccessStatus() { note(s); }
                }
            }
        } else {
            if healthy { healthy = false; popups::reading(false); nudge(); }
            if let Ok(s) = listener.GetAccessStatus() { note(s); }
        }
        let allowed = access.load(SeqCst) == 0;
        let mut next = loop {
            let r = rx.recv_timeout(Duration::from_millis(if allowed { 1000 } else { 5000 }));
            let idle = matches!(r, Err(mpsc::RecvTimeoutError::Timeout)) && allowed && bad == 0;
            if !idle || stamp() != seen || at.elapsed() > Duration::from_secs(if seen.is_some() { 30 } else { 3 }) { break r; }
        };
        loop {
            match next {
                Ok(Cmd::Look) => {}
                Ok(Cmd::Break) => panic!("asked to"),
                Ok(Cmd::Dismiss(id)) => take_away(bus, &listener, known, cleared, &[id]),
                // one by one: with `ClearNotifications` they all stayed in the list, and nothing said so
                Ok(Cmd::Clear) => { let all: Vec<u32> = known.keys().copied().collect(); take_away(bus, &listener, known, cleared, &all); }
                Ok(Cmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => { popups::reading(false); return true; }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
            next = match rx.try_recv() { Ok(c) => Ok(c), Err(_) => break };
        }
    }
}

/// Off the island at once and for good, and out of Windows' list. What Windows keeps nevertheless is remembered as cleared.
fn take_away(bus: &Bus, l: &UserNotificationListener, known: &mut HashMap<u32, i64>, cleared: &mut Cleared, ids: &[u32]) {
    let gone: Vec<(u32, i64)> = ids.iter().filter_map(|id| known.remove(id).map(|at| (*id, at))).collect();
    cleared.add(&gone);
    for (id, _) in &gone { bus.send(Event::NoticeGone(*id)); }
    let no: Vec<HRESULT> = gone.iter().filter_map(|(id, _)| l.RemoveNotification(*id).err()).map(|e| e.code()).collect();
    if let Some(e) = no.first() { crate::note!("notifications: Windows kept {} of {} that were cleared: {e}", no.len(), gone.len()); }
}
/// For the tests: a copy beside sees, and can take away, only nameless notices without words, made after this moment (seconds
/// since 1970). His own are never in its list (`scripts/notices_unseen.py`).
fn only() -> Option<i64> {
    static O: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();
    *O.get_or_init(|| if crate::ui::window::beside() { std::env::var("TUCK_NOTICES_TRY").ok()?.parse().ok() } else { None })
}
fn texts(n: &UserNotification) -> Vec<String> {
    (|| -> Result<Vec<String>> {
        let b = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
        Ok(b.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string_lossy()).collect())
    })().unwrap_or_default()
}

/// When Windows last wrote to its notification store, and the size. Asked by handle: the folder's copy lags behind.
fn stamp() -> Option<(u64, u64)> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    let p = std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db-wal");
    let m = std::fs::OpenOptions::new().access_mode(0).share_mode(7).open(p).ok()?.metadata().ok()?;
    Some((m.last_write_time(), m.file_size()))
}
/// Sends what is new and what is gone.
fn read(bus: &Bus, l: &UserNotificationListener, known: &mut HashMap<u32, i64>, icons: &mut HashMap<String, Option<Image>>, first: bool, cleared: &mut Cleared) -> Result<()> {
    let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let (mut now, mut new, mut there) = (HashMap::new(), vec![], HashSet::new());
    for n in list {
        let Ok(id) = n.Id() else { continue };
        let at = n.CreationTime().map_or(0, |t| t.universal_time);
        if only().is_some_and(|from| local_time(at).timestamp() < from || n.AppInfo().is_ok() || texts(&n).iter().any(|t| !t.is_empty())) { continue; }
        there.insert((id, at));
        if cleared.has(id, at) { continue; }
        now.insert(id, at);
        if !known.contains_key(&id) { new.push((id, n)); }
    }
    cleared.tidy(&there);
    let gone: Vec<u32> = known.keys().filter(|k| !now.contains_key(k)).copied().collect();
    for id in &gone { bus.send(Event::NoticeGone(*id)); }
    let mut out: Vec<Notice> = new.into_iter().filter_map(|(id, n)| notice(id, &n, icons, first)).collect();
    out.sort_by_key(|n| n.at);
    for n in out { bus.send(Event::Notice(n)); }
    *known = now;
    Ok(())
}

/// Title and body from the texts of a toast; blank ones dropped, the app's name when there is no title.
fn words(texts: Vec<String>, app: &str) -> (String, String) {
    let mut t = texts.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let title = t.next().unwrap_or_else(|| app.to_string());
    (title, t.collect::<Vec<_>>().join("\n"))
}
/// Windows counts 100 ns from 1601, chrono from 1970.
fn local_time(ticks: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp_micros((ticks - 116_444_736_000_000_000) / 10).map_or_else(chrono::Local::now, |t| t.with_timezone(&chrono::Local))
}

fn notice(id: u32, n: &UserNotification, icons: &mut HashMap<String, Option<Image>>, old: bool) -> Option<Notice> {
    let info = n.AppInfo().ok(); // missing for some desktop apps
    let app_id = info.as_ref().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let show = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let app = show.as_ref().and_then(|d| d.DisplayName().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let mut texts = texts(n);
    if only().is_some() { texts = vec!["Test".into()]; }
    if texts.is_empty() && app.is_empty() { return None; }
    let (title, body) = words(texts, &app);
    if icons.len() > 64 { icons.clear(); }
    let icon = icons.entry(app_id.clone()).or_insert_with(|| show.as_ref().and_then(|d| logo(d).ok()).or_else(|| shell_icon(&app_id).ok())).clone();
    let at = n.CreationTime().map_or_else(|_| chrono::Local::now(), |t| local_time(t.universal_time));
    Some(Notice { id, app_id, app, title, body, icon, at, old })
}

const ICON: u32 = 64;
fn logo(d: &AppDisplayInfo) -> Result<Image> {
    let s = d.GetLogo(windows::Foundation::Size { Width: ICON as f32, Height: ICON as f32 })?.OpenReadAsync()?.join()?;
    let dec = BitmapDecoder::CreateAsync(&s)?.join()?;
    let (w, h) = (dec.PixelWidth()?, dec.PixelHeight()?);
    if w == 0 || h == 0 { return Err(E_FAIL.into()); }
    let k = (ICON as f32 / w.max(h) as f32).min(1.0);
    let (w, h) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(w)?; t.SetScaledHeight(h)?; t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let px = dec.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?.DetachPixelData()?.to_vec();
    picture(w, h, px)
}
/// The Start menu's icon of the app.
fn shell_icon(app_id: &str) -> Result<Image> { unsafe {
    if app_id.is_empty() { return Err(E_INVALIDARG.into()); }
    let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{app_id}")), None)?;
    let b = f.GetImage(SIZE { cx: ICON as i32, cy: ICON as i32 }, SIIGBF_ICONONLY)?;
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: ICON as i32, biHeight: -(ICON as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u8; (ICON * ICON * 4) as usize];
    let dc = GetDC(None);
    let n = GetDIBits(dc, b, 0, ICON, Some(px.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    let _ = DeleteObject(b.into());
    if n == 0 { return Err(E_FAIL.into()); }
    picture(ICON, ICON, px)
} }
/// Refuses a picture with nothing on it.
fn picture(w: u32, h: u32, px: Vec<u8>) -> Result<Image> {
    if px.len() != (w * h * 4) as usize || px.chunks_exact(4).all(|p| p[3] == 0) { return Err(E_FAIL.into()); }
    Ok(Image { w, h, bgra: Arc::new(px) })
}

// ---------------------------------------------------------------- opening the app

const PKEY_AUMID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const PKEY_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

/// The picture or recording the Snipping Tool saved when it sent the notice.
fn shot_near(at: chrono::DateTime<chrono::Local>) -> Option<std::path::PathBuf> { unsafe {
    let folders = [FOLDERID_Screenshots, FOLDERID_Videos].into_iter().filter_map(|f| {
        let p = SHGetKnownFolderPath(&f, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.map(std::path::PathBuf::from)
    }).flat_map(|p| [p.join("Screen Recordings"), p]);
    let files = folders.filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| ["png", "jpg", "jpeg", "mp4"].contains(&&*x.to_string_lossy().to_lowercase())))
        .filter_map(|e| Some((e.path(), chrono::DateTime::<chrono::Local>::from(e.metadata().ok()?.modified().ok()?))));
    nearest(files, at)
} }
/// Saved at most 20 s before or 5 s after the notice.
fn nearest(files: impl Iterator<Item = (std::path::PathBuf, chrono::DateTime<chrono::Local>)>, at: chrono::DateTime<chrono::Local>) -> Option<std::path::PathBuf> {
    files.map(|(p, t)| (p, (at - t).num_milliseconds())).filter(|(_, d)| (-5_000..=20_000).contains(d)).min_by_key(|(_, d)| d.abs()).map(|f| f.0)
}
/// As Windows does it: in the Snipping Tool, ready to crop and draw on. A recording, or a tool that refuses: the usual program.
fn open_shot(app: &str, p: &std::path::Path) { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    let picture = p.extension().is_some_and(|e| !e.eq_ignore_ascii_case("mp4"));
    // Store apps refuse a file by their app id; by the name their "open with" entry has, they take it
    let done = picture && handler(app, &p.extension().unwrap_or_default().to_string_lossy()).is_some_and(|class| {
        let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_CLASSNAME | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC, lpVerb: w!("open"), nShow: SW_SHOWNORMAL.0, ..Default::default() };
        let (file, class) = (HSTRING::from(p.as_os_str()), HSTRING::from(class));
        (i.lpFile, i.lpClass) = (PCWSTR(file.as_ptr()), PCWSTR(class.as_ptr()));
        ShellExecuteExW(&mut i).inspect_err(|e| crate::note!("notifications: the Snipping Tool did not take the picture ({:08x})", e.code().0)).is_ok()
    });
    if !done { open_file(p); }
} }
/// The name under which Windows lists this app for files with this ending; it changes with the app's version.
fn handler(app: &str, ending: &str) -> Option<String> { unsafe {
    use windows::Win32::System::Registry::*;
    let mut list = HKEY::default();
    RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(format!(r".{ending}\OpenWithProgids")), None, KEY_READ, &mut list).ok().ok()?;
    let mut found = None;
    for n in 0..500 {
        let (mut b, mut len) = ([0u16; 256], 256);
        if RegEnumValueW(list, n, Some(PWSTR(b.as_mut_ptr())), &mut len, None, None, None, None).is_err() { break; }
        let name = String::from_utf16_lossy(&b[..len as usize]);
        let (mut id, mut size) = ([0u16; 256], 512u32);
        let got = RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(format!(r"{name}\Shell\open")), w!("AppUserModelID"), RRF_RT_REG_SZ, None, Some(id.as_mut_ptr() as _), Some(&mut size));
        if got.is_ok() && PCWSTR(id.as_ptr()).to_string().is_ok_and(|i| i.eq_ignore_ascii_case(app)) { found = Some(name); break; }
    }
    let _ = RegCloseKey(list);
    found
} }
/// For `examples/try_shell.rs shot`.
pub fn try_shot(p: &std::path::Path) { open_shot("Microsoft.ScreenSketch_8wekyb3d8bbwe!App", p); }
fn open_file(p: &std::path::Path) { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    ShellExecuteW(None, None, &HSTRING::from(p.as_os_str()), None, None, SW_SHOWNORMAL);
} }

fn open(id: &str) { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    // Never start an app that has a window: many would open a second one.
    if let Some(h) = window_of(id) {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    } else {
        let r = ShellExecuteW(None, None, &HSTRING::from(format!(r"shell:AppsFolder\{id}")), None, None, SW_SHOWNORMAL);
        if r.0 as isize <= 32 { crate::note!("notifications: the app could not be opened ({})", r.0 as isize); }
    }
    CoUninitialize();
} }
pub(super) fn class(h: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize; String::from_utf16_lossy(&b[..n]) }
/// Windows keeps invisible frames of Store apps that were closed.
pub(super) fn empty_frame(h: HWND) -> bool {
    let mut cloaked = 0u32;
    class(h) == "ApplicationFrameWindow" && unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 && !IsIconic(h).as_bool() }
}
/// The program a Start menu entry points at.
pub(super) fn target_of(id: &str) -> Option<String> { unsafe {
    SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None).and_then(|i| i.GetString(&PKEY_TARGET)).ok()
        .map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).filter(|s| s.to_lowercase().ends_with(".exe"))
} }
/// The app's frontmost window: same app id on the window or its process, or the program its Start entry points at.
pub fn window_of(id: &str) -> Option<HWND> { unsafe {
    let target = target_of(id).map(|s| s.to_lowercase());
    let mut all: Vec<HWND> = vec![];
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
        if IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).map_or(true, |o| o.is_invalid()) && GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 && GetWindowTextLengthW(h) > 0 { (*(l.0 as *mut Vec<HWND>)).push(h); }
        true.into()
    } }
    let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    let on_window = |h: HWND| SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AUMID)).ok().map(|v| v.to_string()).filter(|s| !s.is_empty());
    all.into_iter().find(|&h| {
        // The inside of a Store app stands alone while it is minimised or starting. Its frame is the window to use.
        if class(h) == "Windows.UI.Core.CoreWindow" || empty_frame(h) { return false; }
        if let Some(w) = on_window(h) { return w == id; }
        let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let (mut b, mut n) = ([0u16; 256], 256);
            let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
            let _ = CloseHandle(p);
            if r == ERROR_SUCCESS { return String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]) == id; }
        }
        target.as_ref().is_some_and(|t| popups::exe_of(pid).is_some_and(|e| e.to_lowercase() == *t))
    })
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn texts_become_title_and_body() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(words(v(&["Sara", " ", "hi", "there"]), "Chat"), ("Sara".into(), "hi\nthere".into()));
        assert_eq!(words(v(&[]), "Chat"), ("Chat".into(), "".into()));
    }
    #[test] fn a_notice_finds_its_own_picture() {
        let at = chrono::Local::now(); let f = |n: &str, s: i64| (std::path::PathBuf::from(n), at - chrono::Duration::seconds(s));
        assert_eq!(Some("b".into()), nearest([f("a", 300), f("b", 1), f("c", 15)].into_iter(), at));
        assert_eq!(None, nearest([f("a", 300), f("later", -60)].into_iter(), at));
    }
    #[test] fn windows_time() { assert_eq!(local_time(116_444_736_000_000_000 + 10_000_000).timestamp(), 1); }
    #[test] fn empty_picture_is_refused() { assert!(picture(1, 1, vec![0; 4]).is_err()); assert!(picture(1, 1, vec![9; 4]).is_ok()); assert!(picture(2, 1, vec![9; 4]).is_err()); }
}
