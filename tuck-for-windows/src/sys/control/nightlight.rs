//! Night Light. Windows has no public switch for it.
//!
//! Reading: a small CloudStore record in the registry, which Windows' own tile keeps up to date.
//! Switching: through the code behind that tile (SettingsHandlers_Display.dll). Writing the record ourselves, as many
//! scripts do, changes the registry and nothing else on 26100 and later: Explorer, which colours the screen, never hears
//! of it. That was measured. Since the tile's interface is not documented, it runs in a short-lived copy of our own exe:
//! if a future Windows changes it, that copy fails and the island does not. Only on older Windows, where the record was
//! known to be enough, do we write it, and only if we understand its every byte.
//!
//! Newer builds also keep a "...stateperdevice" record. Windows' tile neither updates nor follows it, so neither do we.
use std::{ffi::c_void, mem::transmute, os::windows::process::CommandExt, process::{Command, Stdio}, time::{Duration, Instant}};
use windows::{core::*, Foundation::*, Win32::System::{LibraryLoader::*, Registry::*, Threading::*, WinRT::*}};

pub const STORE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current");
const RECORD: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate");

const HEAD: [u8; 10] = [0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6];
const MID: [u8; 3] = [0x2a, 0x2b, 0x0e];
const INNER: [u8; 4] = [0x43, 0x42, 1, 0];
const ON: [u8; 2] = [0x10, 0];
/// Follows the on mark, or stands where it would be; then comes the moment of the last switch.
const REST: [u8; 5] = [0xd0, 0x0a, 2, 0xc6, 0x14];

/// `time`: written, seconds since 1970. `switched`: 100 ns since 1601.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record { pub on: bool, pub time: u64, pub switched: u64 }

/// Seven bits a byte, low first, the top bit says "more".
fn number(v: &[u8]) -> Option<(u64, usize)> {
    let mut n = 0u64;
    for (i, b) in v.iter().take(9).enumerate() { n |= ((b & 0x7f) as u64) << (7 * i); if b & 0x80 == 0 { return Some((n, i + 1)); } }
    None
}
fn put(mut n: u64, out: &mut Vec<u8>) { while n > 0x7f { out.push(n as u8 | 0x80); n >>= 7; } out.push(n as u8); }

fn build(r: Record) -> Vec<u8> {
    let mut inner = INNER.to_vec();
    if r.on { inner.extend(ON); }
    inner.extend(REST); put(r.switched, &mut inner); inner.push(0);
    let mut v = HEAD.to_vec();
    put(r.time, &mut v); v.extend(MID); v.push(inner.len() as u8); v.extend(inner); v.extend([0; 3]);
    v
}
/// None: not exactly the form we know.
pub fn parse(v: &[u8]) -> Option<Record> {
    let (time, n) = number(v.strip_prefix(&HEAD)?)?;
    let inner = v[10 + n..].strip_prefix(&MID)?.get(1..)?.strip_prefix(&INNER)?;
    let (on, rest) = match inner.strip_prefix(&ON) { Some(r) => (true, r), None => (false, inner) };
    let r = Record { on, time, switched: number(rest.strip_prefix(&REST)?)?.0 };
    (n == 5 && build(r) == v).then_some(r) // every byte accounted for, or we don't touch it
}
/// The same record switched, stamped `now` (seconds since 1970), but always later than it was. None: unknown form.
pub fn edit(v: &[u8], on: bool, now: u64) -> Option<Vec<u8>> {
    let r = parse(v)?;
    if r.on == on { return Some(v.to_vec()); }
    let time = now.max(r.time + 1);
    let new = Record { on, time, switched: (time.checked_add(11_644_473_600)?).checked_mul(10_000_000)?.max(r.switched + 1) };
    let d = build(new);
    (parse(&d) == Some(new)).then_some(d)
}

/// The record as it is; None when Night Light was never used here.
pub fn record() -> Option<Vec<u8>> { unsafe {
    let (mut v, mut n) = (vec![0u8; 1024], 1024u32);
    RegGetValueW(HKEY_CURRENT_USER, RECORD, w!("Data"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
    v.truncate(n as usize);
    Some(v)
} }
/// None: never set up here, or a form we don't know. Then there is no switch.
pub fn read() -> Option<bool> { parse(&record()?).map(|r| r.on) }
/// False: nothing changed. Takes about 0.1 s.
pub fn set(on: bool) -> bool { match read() { Some(now) if now == on => true, Some(_) => ask_helper(on) || (build_number() < 26100 && write(on)), None => false } }

fn write(on: bool) -> bool { unsafe {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let Some(v) = record().and_then(|old| edit(&old, on, now)) else { return false };
    RegSetKeyValueW(HKEY_CURRENT_USER, RECORD, w!("Data"), REG_BINARY.0, Some(v.as_ptr() as _), v.len() as u32).is_ok()
} }
fn build_number() -> u32 { unsafe {
    let (mut b, mut n) = ([0u16; 16], 32u32);
    let r = RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n));
    if r.is_err() { return u32::MAX; }
    super::text(&b).parse().unwrap_or(u32::MAX)
} }

// ---------------------------------------------------------------- the helper process

pub const HELPER_ARG: &str = "--tuck-night-light";
/// Only a helper ends with this, so an exe that does not know the argument can't be taken for one.
const DONE: i32 = 77;

fn ask_helper(on: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Ok(mut c) = Command::new(exe).arg(HELPER_ARG).arg(if on { "on" } else { "off" }).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn() else { return false };
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(4) {
        match c.try_wait() { Ok(Some(s)) => return s.code() == Some(DONE), Ok(None) => std::thread::sleep(Duration::from_millis(10)), Err(_) => break }
    }
    let _ = c.kill(); let _ = c.wait();
    false
}
/// Called through `notify::run_watchdog_if_asked`. Never returns when this process is the helper.
pub(in crate::sys) fn run_helper_if_asked() {
    let a: Vec<String> = std::env::args().collect();
    let Some(on) = a.iter().position(|x| x == HELPER_ARG).map(|i| a.get(i + 1).map(String::as_str)) else { return };
    let ok = match on { Some("on") => tile(true), Some("off") => tile(false), _ => None };
    // Not `exit`: the setting's DLL has threads running and crashes while it is unloaded.
    unsafe { let _ = TerminateProcess(GetCurrentProcess(), if ok.is_some() { DONE as u32 } else { 1 }); }
    std::process::abort()
}

/// Windows' own setting. Before a call that matters, everything that can be checked is: the interface's id, the setting's
/// name, the type of its value. The interface: id, type, by policy, enabled, applicable, description, updating, get, set.
fn tile(on: bool) -> Option<()> { unsafe {
    const SETTING: &str = "SystemSettings_Display_BlueLight_ManualToggleQuickAction";
    type Two = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
    type Three = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;
    let _ = RoInitialize(RO_INIT_MULTITHREADED);
    let m = LoadLibraryExW(w!("SettingsHandlers_Display.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
    let get: Three = transmute(GetProcAddress(m, s!("GetSetting"))?);
    let id = HSTRING::from(SETTING);
    let (mut p, mut item) = (std::ptr::null_mut::<c_void>(), std::ptr::null_mut::<c_void>());
    get(std::mem::transmute_copy(&id), &mut p as *mut _ as _, std::ptr::null_mut()).ok().ok()?;
    if p.is_null() { return None; }
    IUnknown::from_raw(p).query(&GUID::from_u128(0x40c037cc_d8bf_489e_8697_d66baa3221bf), &mut item).ok().ok()?;
    let table = *(item as *const *const *const c_void);
    let (name_of, value, set_value): (Two, Three, Three) = (transmute(*table.add(6)), transmute(*table.add(13)), transmute(*table.add(14)));
    let mut said = HSTRING::new();
    name_of(item, &mut said as *mut _ as _).ok().ok()?;
    if said.to_string_lossy() != SETTING { return None; }
    let key = HSTRING::from("Value");
    let now = || -> Option<bool> { let mut o = std::ptr::null_mut::<c_void>(); value(item, std::mem::transmute_copy(&key), &mut o as *mut _ as _).ok().ok()?; if o.is_null() { return None; } IInspectable::from_raw(o).cast::<IPropertyValue>().ok()?.GetBoolean().ok() };
    // It loads on a thread of its own. Until it says "enabled" and "applicable", a set is accepted and lost.
    let (enabled, applicable): (Two, Two) = (transmute(*table.add(9)), transmute(*table.add(10)));
    let yes = |f: Two| { let mut b = [0u8; 8]; f(item, b.as_mut_ptr() as _).is_ok() && b[0] != 0 };
    let t = Instant::now();
    while !(yes(enabled) && yes(applicable) && now() == read()) { if t.elapsed() > Duration::from_secs(1) { return None; } std::thread::sleep(Duration::from_millis(10)); }
    let v = PropertyValue::CreateBoolean(on).ok()?;
    set_value(item, std::mem::transmute_copy(&key), v.as_raw()).ok().ok()?;
    // The write goes out in the background: stay until it is there.
    let t = Instant::now();
    while read() != Some(on) { if t.elapsed() > Duration::from_secs(2) { return None; } std::thread::sleep(Duration::from_millis(10)); }
    std::thread::sleep(Duration::from_millis(150));
    Some(())
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(s: &str) -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() }
    // Written by Windows' own tile code on 26300: switched off, then on again two seconds later.
    const OFF: &str = "434201000a0201002a06fef1d4d9062a2b0e1343420100d00a02c614c7ada7b4f78fe6ee0100000000";
    const LIT: &str = "434201000a0201002a0680f2d4d9062a2b0e15434201001000d00a02c6148caebbbbf78fe6ee0100000000";
    const PER_DEVICE: &str = "434201000a0201002a06cfb2bad9062a2b0e16434201001000d00a02c614bd9fceb7cff3e4ee010100000000";

    #[test] fn reads_what_windows_writes() {
        let (a, b) = (parse(&hex(OFF)).unwrap(), parse(&hex(LIT)).unwrap());
        assert_eq!((a.on, a.time, b.on, b.time), (false, 1798650110, true, 1798650112));
        // Both clocks tell the same second.
        for r in [a, b] { assert!((r.switched / 10_000_000 - 11_644_473_600).abs_diff(r.time) <= 1, "{r:?}"); }
    }
    #[test] fn writes_what_windows_writes() {
        // The same but for the fraction of a second in the last switch.
        let v = edit(&hex(OFF), true, 1798650112).unwrap(); let w = hex(LIT);
        assert_eq!((v.len(), &v[..30]), (w.len(), &w[..30]));
        assert_eq!(parse(&v).unwrap().switched / 10_000_000, parse(&w).unwrap().switched / 10_000_000);
        let v = edit(&hex(LIT), false, 1798650110).unwrap(); // a clock set back still moves forward
        assert_eq!((v.len(), parse(&v).unwrap().time), (hex(OFF).len(), 1798650113));
    }
    #[test] fn already_there_changes_nothing() { assert_eq!(edit(&hex(LIT), true, 1).unwrap(), hex(LIT)); }
    #[test] fn refuses_what_it_does_not_know() {
        let v = hex(LIT);
        for i in (0..10).chain(15..28).chain(39..v.len()) { let mut w = v.clone(); w[i] ^= 0x41; assert_eq!(edit(&w, false, 0), None, "byte {i}"); }
        for n in 0..v.len() { assert_eq!(parse(&v[..n]), None, "cut to {n}"); }
        let mut w = v.clone(); w.push(0); assert_eq!(parse(&w), None);
        assert_eq!(parse(&hex(PER_DEVICE)), None);
        assert_eq!(edit(&v, false, 1 << 40), None);
    }
}
