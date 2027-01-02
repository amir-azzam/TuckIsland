//! The control centre's ears: one quiet thread that turns Windows' change events into hints of what to read again.
use super::Msg;
use std::{cell::{Cell, RefCell}, sync::{Arc, atomic::{AtomicIsize, Ordering::SeqCst}, mpsc::Sender}};
use windows::{core::*, Win32::{Foundation::*, NetworkManagement::Rras::RasConnectionNotificationW, System::{LibraryLoader::GetModuleHandleW, Power::*, Registry::*, SystemServices::*, Threading::*}, UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Hint { Radios = 1, Network = 2, Battery = 4, Brightness = 8, Theme = 16, NightLight = 32, Language = 64, Vpn = 128, Displays = 256, PowerMode = 512, Devices = 1024 }

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const T_LANGUAGE: usize = 1; const T_DEVICES: usize = 2; const T_SLOW: usize = 3;

thread_local! {
    static OUT: RefCell<Option<Sender<Msg>>> = const { RefCell::new(None) };
    static SHELL_MSG: Cell<u32> = const { Cell::new(0) };
    static LAYOUT: Cell<isize> = const { Cell::new(0) };
}
fn hint(h: Hint) { OUT.with(|o| if let Some(t) = &*o.borrow() { let _ = t.send(Msg::Hint(h as u32)); }) }

/// The last window in front that is not ours: the island may be in front while its language button is clicked.
static FRONT: AtomicIsize = AtomicIsize::new(0);
pub fn front() -> Option<HWND> { unsafe {
    let mine = |h: HWND| { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); p == std::process::id() };
    let now = GetForegroundWindow();
    if !now.is_invalid() && !mine(now) { FRONT.store(now.0 as isize, SeqCst); return Some(now); }
    let last = HWND(FRONT.load(SeqCst) as _);
    IsWindow(Some(last)).as_bool().then_some(last)
} }
/// The window that has the keyboard there, and its layout.
pub fn layout() -> Option<(HWND, HKL)> { unsafe {
    let h = front()?;
    let t = GetWindowThreadProcessId(h, None);
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let f = if GetGUIThreadInfo(t, &mut g).is_ok() && !g.hwndFocus.is_invalid() { g.hwndFocus } else { h };
    let k = GetKeyboardLayout(GetWindowThreadProcessId(f, None));
    (!k.is_invalid()).then_some((f, k))
} }
fn look_language() { if let Some((_, k)) = layout() && LAYOUT.with(|l| l.replace(k.0 as isize)) != k.0 as isize { hint(Hint::Language) } }

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) { look_language() }
unsafe extern "system" fn on_mode(_: EFFECTIVE_POWER_MODE, c: *const core::ffi::c_void) { let t = unsafe { &*(c as *const Sender<Msg>) }; let _ = t.send(Msg::Hint(Hint::PowerMode as u32)); }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    match m {
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_POWERSETTINGCHANGE {
                hint(Hint::Battery);
            } else { hint(Hint::Battery); hint(Hint::Brightness); }
            return LRESULT(1);
        }
        WM_SETTINGCHANGE => { if l.0 != 0 && PCWSTR(l.0 as _).as_wide() == w!("ImmersiveColorSet").as_wide() { hint(Hint::Theme) } }
        WM_DISPLAYCHANGE => hint(Hint::Displays),
        // Devices come in bursts: one look, a second after the last word.
        WM_DEVICECHANGE => { SetTimer(Some(h), T_DEVICES, 1000, None); }
        WM_TIMER => match w.0 {
            T_LANGUAGE => look_language(),
            T_DEVICES => { let _ = KillTimer(Some(h), T_DEVICES); hint(Hint::Devices) }
            _ => for x in [Hint::Battery, Hint::Network, Hint::NightLight, Hint::PowerMode] { hint(x) },
        },
        _ if m == SHELL_MSG.with(|s| s.get()) && m != 0 => { if w.0 & 0x7fff == 8 { look_language() } } // HSHELL_LANGUAGE
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
} }

/// A registry key that tells when it changes.
struct Key { path: PCWSTR, tree: bool, key: HKEY, event: HANDLE }
impl Key {
    fn new(path: PCWSTR, tree: bool) -> Self { let mut k = Self { path, tree, key: HKEY::default(), event: unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default() }; k.arm(); k }
    fn arm(&mut self) { unsafe {
        let ask = |s: &Self| RegNotifyChangeKeyValue(s.key, s.tree, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, Some(s.event), true).is_ok();
        if !self.key.is_invalid() && ask(self) { return; }
        if !self.key.is_invalid() { let _ = RegCloseKey(self.key); self.key = HKEY::default(); }
        if RegOpenKeyExW(HKEY_CURRENT_USER, self.path, None, KEY_NOTIFY, &mut self.key).is_ok() { ask(self); } else { self.key = HKEY::default(); }
    } }
}
impl Drop for Key { fn drop(&mut self) { unsafe { if !self.key.is_invalid() { let _ = RegCloseKey(self.key); } let _ = CloseHandle(self.event); } } }

pub struct Quit(isize);
impl Quit {
    pub fn new() -> Option<Arc<Self>> { Some(Arc::new(Self(unsafe { CreateEventW(None, true, false, None) }.ok()?.0 as isize))) }
    pub fn set(&self) { unsafe { let _ = SetEvent(HANDLE(self.0 as _)); } }
    /// Waits up to `ms`; true once we are to stop.
    pub fn wait(&self, ms: u32) -> bool { unsafe { WaitForSingleObject(HANDLE(self.0 as _), ms) == WAIT_OBJECT_0 } }
}
impl Drop for Quit { fn drop(&mut self) { unsafe { let _ = CloseHandle(HANDLE(self.0 as _)); } } }

/// Everything Windows was asked to tell us, taken back in the right order however the thread ends.
struct Ears { h: HWND, class: PCWSTR, inst: HINSTANCE, power: Vec<HPOWERNOTIFY>, /** Windows holds its address until `mode` is given back */ ctx: Box<Sender<Msg>>, mode: Option<*mut core::ffi::c_void>, hook: HWINEVENTHOOK, theme: Key, night: Key, vpn: HANDLE }
impl Ears {
    fn open(tx: Sender<Msg>) -> Option<Self> { unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("TuckControlEars");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
        // A real top-level window, never shown: broadcasts don't reach message-only windows.
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None) else { crate::note!("control: no window for events"); return None };
        SHELL_MSG.with(|s| s.set(RegisterWindowMessageW(w!("SHELLHOOK"))));
        let _ = RegisterShellHookWindow(h);
        let power = [GUID_BATTERY_PERCENTAGE_REMAINING, GUID_ACDC_POWER_SOURCE, GUID_POWER_SAVING_STATUS].iter()
            .filter_map(|g| RegisterPowerSettingNotification(HANDLE(h.0), g, DEVICE_NOTIFY_WINDOW_HANDLE).ok()).collect();
        let ctx = Box::new(tx);
        let mut mode = std::ptr::null_mut();
        let mode_ok = PowerRegisterForEffectivePowerModeNotifications(2, Some(on_mode), Some(&*ctx as *const Sender<Msg> as _), &mut mode).is_ok();
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let vpn = CreateEventW(None, false, false, None).unwrap_or_default();
        RasConnectionNotificationW(windows::Win32::NetworkManagement::Rras::HRASCONN(INVALID_HANDLE_VALUE.0 as _), vpn, 3); // any connection: made, lost
        // Windows tells of most changes of language; this is for the programs that keep it to themselves
        SetTimer(Some(h), T_LANGUAGE, 2000, None);
        SetTimer(Some(h), T_SLOW, 60_000, None);
        Some(Self { h, class, inst, power, ctx, mode: mode_ok.then_some(mode), hook, theme: Key::new(PERSONALIZE, false), night: Key::new(super::nightlight::STORE, true), vpn })
    } }
}
impl Drop for Ears { fn drop(&mut self) { unsafe {
    for p in self.power.drain(..) { let _ = UnregisterPowerSettingNotification(p); }
    if let Some(m) = self.mode.take() { let _ = PowerUnregisterFromEffectivePowerModeNotifications(m); } // waits for a running callback
    let _ = &self.ctx;
    let _ = UnhookWinEvent(self.hook);
    let _ = DeregisterShellHookWindow(self.h);
    let _ = DestroyWindow(self.h);
    let _ = UnregisterClassW(self.class, Some(self.inst));
    let _ = CloseHandle(self.vpn);
    let _ = OUT.try_with(|o| if let Ok(mut o) = o.try_borrow_mut() { *o = None; });
} } }

/// False: Windows gave no window, try again later.
pub fn run(tx: Sender<Msg>, quit: Arc<Quit>) -> bool { unsafe {
    OUT.with(|o| *o.borrow_mut() = Some(tx.clone()));
    let Some(mut e) = Ears::open(tx) else { return false };
    look_language();
    // whatever changed before we listened, or while we were away
    for x in [Hint::Battery, Hint::Network, Hint::Theme, Hint::NightLight, Hint::PowerMode, Hint::Vpn] { hint(x) }
    let hs = [HANDLE(quit.0 as _), e.theme.event, e.night.event, e.vpn];
    loop {
        let r = MsgWaitForMultipleObjects(Some(&hs), false, INFINITE, QS_ALLINPUT);
        match r.0.wrapping_sub(WAIT_OBJECT_0.0) {
            0 => return true,
            1 => { e.theme.arm(); hint(Hint::Theme) }
            2 => { e.night.arm(); hint(Hint::NightLight) }
            3 => hint(Hint::Vpn),
            4 => {}
            _ => std::thread::sleep(std::time::Duration::from_secs(1)),
        }
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        if e.night.key.is_invalid() { e.night.arm(); }
    }
} }
