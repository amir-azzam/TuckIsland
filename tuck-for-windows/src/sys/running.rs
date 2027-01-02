//! The windows of other programs: whose they are, bringing one forward, putting it away. It may have to wait for another
//! program: never call it on a thread that draws.
use super::{helpers, notify::{class, empty_frame, target_of}};
use crate::core::{dock::{APPS, Pin, Whose, Window, belongs}, open::{Facts, Order, counts}};
use std::collections::HashMap;
use windows::{core::*, Win32::{Foundation::*, Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute}, Storage::Packaging::Appx::GetApplicationUserModelId, System::Threading::*, UI::{Input::KeyboardAndMouse::*, Shell::PropertiesSystem::*, WindowsAndMessaging::*}}};

const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

/// What was found out about each window, kept while it lives: its process and whose it is.
#[derive(Default)]
pub struct Known(HashMap<isize, (u32, Whose)>, Order, /** what stands for an app, by what its window says */ HashMap<String, Pin>, /** the Start menu, read when first needed */ Option<Vec<Pin>>);
const EXPLORER: &str = "Microsoft.Windows.Explorer";

fn title(h: HWND) -> String { let mut b = [0u16; 512]; let n = unsafe { GetWindowTextW(h, &mut b) }.max(0) as usize; String::from_utf16_lossy(&b[..n]) }
/// Tells one title from another without keeping either.
pub fn title_mark(h: isize) -> u64 { use std::hash::{DefaultHasher, Hash, Hasher}; let mut s = DefaultHasher::new(); title(HWND(h as _)).hash(&mut s); s.finish() }
fn whose(h: HWND, pid: u32) -> Whose { unsafe {
    let on_window = SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&APP_ID)).ok().map(|v| v.to_string()).filter(|s| !s.is_empty());
    let app = on_window.or_else(|| {
        let p = helpers::Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut b, mut n) = ([0u16; 256], 256);
        (GetApplicationUserModelId(p.0, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]))
    });
    let exe = helpers::path_of(pid).unwrap_or_default();
    // folders: their Start entry names no program
    let app = app.or_else(|| (class(h) == "CabinetWClass" && exe.to_lowercase().ends_with("\\explorer.exe")).then(|| EXPLORER.into()));
    Whose { app, exe, title: String::new() }
} }

/// The windows a taskbar would show, the uppermost first.
fn all() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let has = |f: WINDOW_EX_STYLE| ex & f.0 != 0;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let f = Facts { visible: IsWindowVisible(h).as_bool(), owned: GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()), tool: has(WS_EX_TOOLWINDOW), app_window: has(WS_EX_APPWINDOW), no_activate: has(WS_EX_NOACTIVATE),
            cloaked: cloaked != 0, small: IsIconic(h).as_bool(), titled: GetWindowTextLengthW(h) > 0, dropped: !GetPropW(h, w!("ITaskList_Deleted")).is_invalid() };
        if counts(f) { (*(l.0 as *mut Vec<HWND>)).push(h); }
        true.into()
    } }
    let mut v = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v.retain(|&h| class(h) != "Windows.UI.Core.CoreWindow" && !empty_frame(h));
    v
}
fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }
/// The window in front; for a question box, the window it belongs to.
fn front() -> HWND { unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) } }

impl Known {
    fn of(&mut self, h: HWND) -> Whose {
        let pid = pid_of(h);
        if self.0.get(&(h.0 as isize)).is_none_or(|k| k.0 != pid) { self.0.insert(h.0 as isize, (pid, whose(h, pid))); }
        Whose { title: title(h), ..self.0[&(h.0 as isize)].1.clone() }
    }
    /// For each pin its windows, the uppermost first.
    pub fn windows(&mut self, pins: &[Pin]) -> Vec<Vec<Window>> {
        let known = self.look();
        pins.iter().map(|p| known.iter().filter(|(_, w)| belongs(p, w)).map(|k| k.0).collect()).collect()
    }
    /// The same, and the apps that run without being pinned, in the order they were opened; their windows follow the pins'.
    pub fn all_apps(&mut self, pins: &[Pin]) -> (Vec<Vec<Window>>, Vec<Pin>) {
        let known = self.look();
        let mut found: Vec<(Pin, u64)> = vec![];
        for (at, w) in &known {
            if pins.iter().any(|p| belongs(p, w)) { continue; }
            let Some(pin) = self.stands_for(w) else { continue };
            if !pins.iter().any(|p| p.id.eq_ignore_ascii_case(&pin.id)) && !found.iter().any(|f| f.0.id == pin.id) { found.push((pin, started(pid_of(HWND(at.handle as _))))); }
        }
        let now: Vec<(String, u64)> = found.iter().map(|f| (f.0.id.clone(), f.1)).collect();
        let others = self.1.update(&now).iter().filter_map(|id| found.iter().find(|f| f.0.id == *id).map(|f| f.0.clone())).collect();
        let others: Vec<Pin> = others;
        (pins.iter().chain(&others).map(|p| known.iter().filter(|(_, w)| belongs(p, w)).map(|k| k.0).collect()).collect(), others)
    }
    /// The Start menu entry of a window's app; without one, its program.
    fn stands_for(&mut self, w: &Whose) -> Option<Pin> {
        let key = w.app.clone().unwrap_or_else(|| w.exe.to_lowercase());
        // a Store app's frame before it says whose it is
        if key.is_empty() || w.app.is_none() && key.ends_with("\\applicationframehost.exe") { return None; }
        if let Some(p) = self.2.get(&key) { return Some(p.clone()); }
        let named = w.app.as_ref().and_then(|a| crate::data::apps::entry(&format!("{APPS}{a}")));
        let pin = named.or_else(|| {
            // asking each entry for its program is slow (over a second for all): the one of the same name first
            let program = helpers::program_name(&w.exe).to_lowercase();
            let with = |p: &Pin| Pin { exe: target(&p.id), ..p.clone() };
            let list = self.3.get_or_insert_with(|| crate::data::apps::list().unwrap_or_default().into_iter().map(|a| Pin { id: a.id, name: a.name, exe: String::new() }).collect());
            if let Some(p) = list.iter().filter(|p| p.name.to_lowercase() == program).map(with).find(|p| belongs(p, w)) { return Some(p); }
            if list.iter().all(|p| p.exe.is_empty()) { for p in list.iter_mut() { p.exe = target(&p.id); } }
            let mut fits = list.iter().filter(|p| belongs(p, w));
            let one = fits.next();
            one.filter(|_| fits.next().is_none()).cloned()
        }).or_else(|| (!w.exe.is_empty()).then(|| Pin { id: w.exe.clone(), name: helpers::program_name(&w.exe), exe: w.exe.clone() }))?;
        self.2.insert(key, pin.clone());
        Some(pin)
    }
    fn look(&mut self) -> Vec<(Window, Whose)> {
        let (now, front) = (all(), front());
        self.0.retain(|h, _| now.iter().any(|n| n.0 as isize == *h));
        now.into_iter().map(|h| (Window { handle: h.0 as isize, small: unsafe { IsIconic(h).as_bool() }, front: h == front }, self.of(h))).collect()
    }
    /// The app in front, as something to pin.
    pub fn front(&mut self) -> Option<Pin> {
        let h = front();
        if !all().contains(&h) || pid_of(h) == std::process::id() { return None; }
        let w = self.of(h);
        let listed = w.app.as_ref().and_then(|a| crate::data::apps::entry(&format!("{APPS}{a}")));
        listed.or_else(|| (!w.exe.is_empty()).then(|| Pin { id: w.exe.clone(), name: helpers::program_name(&w.exe), exe: w.exe.clone() }))
    }
}
/// When a program started, to order those found together.
fn started(pid: u32) -> u64 { unsafe {
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return u64::MAX };
    let p = helpers::Handle(p);
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    if GetProcessTimes(p.0, a, b, c, d).is_err() { return u64::MAX; }
    (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64
} }
pub fn in_front(h: isize) -> bool { front().0 as isize == h }
/// The program a Start menu entry starts.
pub fn target(id: &str) -> String { id.strip_prefix(APPS).and_then(target_of).unwrap_or_default() }

pub fn bring(h: isize) { let h = HWND(h as _); unsafe { if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } }
pub fn put_away(h: isize) { unsafe { let _ = ShowWindowAsync(HWND(h as _), SW_MINIMIZE); } }
/// As its own cross does: the program may still ask about unsaved work.
pub fn close(h: isize) { unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); } }
/// Start, or the search it turns into, is open.
pub fn start_is_open() -> bool { let p = helpers::path_of(pid_of(unsafe { GetForegroundWindow() })).unwrap_or_default().to_lowercase(); p.ends_with(r"\startmenuexperiencehost.exe") || p.ends_with(r"\searchhost.exe") }
/// Closes it: whatever lies on top comes forward again. Its key would do that too, but not right after a click.
pub fn leave_start() { unsafe { let h = all().into_iter().find(|h| !IsIconic(*h).as_bool()).unwrap_or(GetShellWindow()); let _ = SetForegroundWindow(h); } }
/// Opens or closes Windows' Start, as its key does.
pub fn start_menu() { unsafe {
    let k = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: flags, ..Default::default() } } };
    SendInput(&[k(KEYBD_EVENT_FLAGS(0)), k(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
} }
