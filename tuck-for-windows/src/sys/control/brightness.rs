//! Screen brightness: the built-in panel through WMI and outside monitors through DDC/CI, together.
use std::{cell::RefCell, sync::mpsc, time::Duration};
use windows::{core::*, Win32::{Devices::Display::*, Foundation::*, Graphics::Gdi::*, System::{Com::*, Variant::*, Wmi::*}}};

const RPC_C_AUTHN_WINNT: u32 = 10;
/// One level for every screen: the laptop's own at once, the outside ones a moment later.
pub struct Brightness { /** None: this PC has no screen of its own */ wmi: Option<RefCell<IWbemServices>>, outside: Option<Outside> }

impl Brightness {
    /// Slow with outside monitors (they are asked over the cable).
    pub fn new() -> Self {
        let mut b = Self { wmi: wmi().ok().map(RefCell::new), outside: Outside::start() };
        if b.panel().is_none() { b.wmi = None; }
        b
    }
    /// Windows' WMI service may have been started anew: then the old connection is dead for good.
    fn renew(&self) -> bool { match (&self.wmi, wmi()) { (Some(s), Ok(n)) => { s.replace(n); true } _ => false } }
    fn panel(&self) -> Option<f32> { panels(&*self.wmi.as_ref()?.borrow(), "WmiMonitorBrightness").ok()?.first().and_then(|o| number(o, w!("CurrentBrightness"))).map(|n| n as f32 / 100.0) }
    /// The laptop's own screen speaks for all; without one, the first outside monitor.
    pub fn read(&self) -> Option<f32> {
        if self.wmi.is_some() { return self.panel().or_else(|| self.renew().then(|| self.panel()).flatten()); }
        self.outside.as_ref().and_then(|o| o.read())
    }
    pub fn set(&self, v: f32) -> bool {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { return false };
        if let Some(o) = &self.outside { o.set(v); }
        match &self.wmi { Some(s) => { let set = || set_panel(&s.borrow(), (v * 100.0).round() as u8).is_ok(); set() || self.renew() && set() } None => self.outside.is_some() }
    }
}

enum Ask { Set(f32), Read(mpsc::Sender<Option<f32>>) }
/// The outside monitors on a thread of their own: each takes about 0.1 s to obey, so only the newest level counts.
struct Outside(mpsc::Sender<Ask>);
impl Outside {
    /// None: no monitor answers.
    fn start() -> Option<Self> {
        let (tx, rx) = mpsc::channel(); let (say, any) = mpsc::channel();
        crate::keep::keep("tuck-monitors", move || {
            let all = Monitors(monitors());
            let _ = say.send(!all.0.is_empty());
            if all.0.is_empty() { return; }
            while let Ok(first) = rx.recv() {
                let mut want = None;
                for a in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
                    match a { Ask::Set(v) => want = Some(v), Ask::Read(to) => { let _ = to.send(want.or_else(|| all.read())); } }
                }
                if let Some(v) = want { for (m, lo, hi) in &all.0 { unsafe { SetMonitorBrightness(m.hPhysicalMonitor, of_share(v, *lo, *hi)); } } }
            }
        })?;
        any.recv_timeout(Duration::from_secs(5)).ok()?.then_some(Self(tx))
    }
    fn set(&self, v: f32) { let _ = self.0.send(Ask::Set(v)); }
    fn read(&self) -> Option<f32> { let (tx, rx) = mpsc::channel(); self.0.send(Ask::Read(tx)).ok()?; rx.recv_timeout(Duration::from_secs(2)).ok()? }
}
struct Monitors(Vec<(PHYSICAL_MONITOR, u32, u32)>);
impl Monitors { fn read(&self) -> Option<f32> { self.0.iter().find_map(|(m, lo, hi)| level(m).map(|(_, now, _)| share(now, *lo, *hi))) } }
impl Drop for Monitors { fn drop(&mut self) { for (m, ..) in &self.0 { unsafe { let _ = DestroyPhysicalMonitors(&[*m]); } } } }

fn share(now: u32, lo: u32, hi: u32) -> f32 { if hi <= lo { 0.0 } else { (now.saturating_sub(lo) as f32 / (hi - lo) as f32).min(1.0) } }
fn of_share(v: f32, lo: u32, hi: u32) -> u32 { lo + (v * hi.saturating_sub(lo) as f32).round() as u32 }

fn wmi() -> Result<IWbemServices> { unsafe {
    let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let e = BSTR::new();
    let s = l.ConnectServer(&BSTR::from(r"ROOT\WMI"), &e, &e, &e, WBEM_FLAG_CONNECT_USE_MAX_WAIT.0, &e, None)?;
    blanket(&s)?;
    Ok(s)
} }
/// Tells `f` the new level whenever the built-in panel changes, whoever did it, until `quit`. While Windows gives no
/// events (see `control::prepare`; its WMI service was started anew) `f` is called every 10 s with None: read it yourself.
pub(super) fn listen(quit: &super::watch::Quit, f: impl Fn(Option<f32>)) { unsafe {
    let events = || wmi().and_then(|s| { let e = s.ExecNotificationQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?; blanket(&e)?; Ok(e) });
    loop {
        if let Ok(e) = events() {
            loop {
                if quit.wait(0) { return; }
                let (mut o, mut n) = ([None], 0);
                let r = e.Next(5000, &mut o, &mut n); // waits here, in our own process; the limit is only there to see `quit`
                if n > 0 { f(o[0].as_ref().and_then(|o| number(o, w!("Brightness"))).map(|n| n as f32 / 100.0)) } else if r.is_err() { break; }
            }
        }
        for _ in 0..6 { if quit.wait(10_000) { return; } f(None); }
    }
} }
fn blanket(p: &impl Interface) -> Result<()> { unsafe { CoSetProxyBlanket(&p.cast::<IUnknown>()?, RPC_C_AUTHN_WINNT, 0, None, RPC_C_AUTHN_LEVEL(6), RPC_C_IMP_LEVEL(3), None, EOAC_NONE) } }
/// The active screens of a WMI class.
fn panels(s: &IWbemServices, class: &str) -> Result<Vec<IWbemClassObject>> { unsafe {
    let e = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE")), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
    blanket(&e)?;
    let mut out = vec![];
    loop {
        let (mut o, mut n) = ([None], 0);
        if e.Next(3000, &mut o, &mut n).is_err() || n == 0 { break; }
        out.extend(o.into_iter().flatten());
    }
    Ok(out)
} }
fn number(o: &IWbemClassObject, name: PCWSTR) -> Option<i32> { unsafe { let mut v = VARIANT::default(); o.Get(name, 0, &mut v, None, None).ok()?; i32::try_from(&v).ok() } }
fn set_panel(s: &IWbemServices, percent: u8) -> Result<()> { unsafe {
    let class = BSTR::from("WmiMonitorBrightnessMethods");
    let mut def = None;
    s.GetObject(&class, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut def), None)?;
    let (mut args, mut out) = (None, None);
    def.ok_or(E_FAIL)?.GetMethod(w!("WmiSetBrightness"), 0, &mut args, &mut out)?;
    let args = args.ok_or(E_FAIL)?.SpawnInstance(0)?;
    args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
    args.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
    let mut done = Err(E_FAIL.into());
    for o in panels(s, "WmiMonitorBrightnessMethods")? {
        let mut path = VARIANT::default();
        o.Get(w!("__PATH"), 0, &mut path, None, None)?;
        done = s.ExecMethod(&BSTR::try_from(&path)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None);
    }
    done
} }

fn level(m: &PHYSICAL_MONITOR) -> Option<(u32, u32, u32)> { unsafe {
    let (mut lo, mut now, mut hi) = (0, 0, 0);
    (GetMonitorBrightness(m.hPhysicalMonitor, &mut lo, &mut now, &mut hi) != 0 && hi > lo).then_some((lo, now, hi))
} }
/// The outside monitors that answer over DDC/CI: (monitor, lowest, highest).
fn monitors() -> Vec<(PHYSICAL_MONITOR, u32, u32)> { unsafe {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m); true.into() } }
    let (mut hs, mut out): (Vec<HMONITOR>, Vec<_>) = Default::default();
    let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut hs as *mut _ as isize));
    for h in hs {
        let mut n = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).is_err() || n == 0 { continue; }
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        if GetPhysicalMonitorsFromHMONITOR(h, &mut v).is_err() { continue; }
        for m in v { match level(&m) { Some((lo, _, hi)) => out.push((m, lo, hi)), None => { let _ = DestroyPhysicalMonitors(&[m]); } } }
    }
    out
} }
/// For the tests in `examples/try_shell.rs`: what the outside monitors say, 0..1.
pub fn outside() -> Vec<f32> { let b = Monitors(monitors()); b.0.iter().filter_map(|(m, lo, hi)| level(m).map(|(_, n, _)| share(n, *lo, *hi))).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn monitor_ranges() { assert_eq!(share(50, 0, 100), 0.5); assert_eq!(share(5, 10, 10), 0.0); assert_eq!(of_share(0.5, 20, 100), 60); assert_eq!(share(of_share(0.25, 0, 80), 0, 80), 0.25); }
}
