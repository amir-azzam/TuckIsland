//! Wi-Fi networks: what is in reach, joining, leaving. The handle to Windows' WLAN service, and with it every event, lives
//! only while a list is open or a network is being joined.
//!
//! Passwords: never logged, never kept. Every buffer of ours that held one is overwritten when it is dropped.
use super::{Msg, Network, Trouble};
use std::sync::mpsc::Sender;
use windows::{core::*, Win32::{Foundation::*, NetworkManagement::WiFi::*}};

/// Text that is overwritten before its memory is given back.
pub struct Secret<T: Copy + Default>(Vec<T>);
impl Secret<u8> { pub fn new(s: &str) -> Self { Self(s.as_bytes().to_vec()) } fn text(&self) -> &str { std::str::from_utf8(&self.0).unwrap_or_default() } }
impl<T: Copy + Default> Drop for Secret<T> { fn drop(&mut self) { for x in self.0.iter_mut() { unsafe { std::ptr::write_volatile(x, T::default()) } } std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst); } }

/// What Windows tells while the handle is open.
pub enum Note { /** the list may look different now */ List, /** one try failed, more may follow: profile, reason */ Stumbled(String, u32), /** the end of it: profile, reason (0: connected) */ Done(String, u32) }

/// A network in reach with what joining it takes.
#[derive(Clone)]
pub struct Found { pub net: Network, pub adapter: GUID, pub profile: String, ssid: Vec<u8>, auth: i32, cipher: i32 }

pub struct Wifi { h: HANDLE, ctx: *mut Sender<Msg> }
impl Wifi {
    pub(super) fn open(tx: Sender<Msg>) -> Option<Self> { unsafe {
        let (mut v, mut h) = (0, HANDLE::default());
        let r = WlanOpenHandle(2, None, &mut v, &mut h);
        if r != 0 { crate::note!("control: wi-fi service: {r}"); return None; }
        let w = Self { h, ctx: Box::into_raw(Box::new(tx)) };
        WlanRegisterNotification(h, WLAN_NOTIFICATION_SOURCE_ACM, true, Some(heard), Some(w.ctx as _), None, None);
        Some(w)
    } }
    fn adapters(&self) -> Vec<GUID> { unsafe {
        let mut p = std::ptr::null_mut();
        if WlanEnumInterfaces(self.h, None, &mut p) != 0 || p.is_null() { return vec![]; }
        let v = std::slice::from_raw_parts(&raw const (*p).InterfaceInfo as *const WLAN_INTERFACE_INFO, (*p).dwNumberOfItems as usize).iter().map(|i| i.InterfaceGuid).collect();
        WlanFreeMemory(p as _);
        v
    } }
    /// Asks for a scan; `Note::List` tells when it is done.
    pub fn scan(&self) { for a in self.adapters() { unsafe { WlanScan(self.h, &a, None, None, None); } } }
    /// The connected one first, then by strength. `Err(NeedsLocation)`: Windows keeps the names from us.
    pub fn list(&self) -> std::result::Result<Vec<Found>, Trouble> { unsafe {
        let (mut all, mut denied) = (vec![], false);
        for a in self.adapters() {
            let mut p = std::ptr::null_mut();
            let r = WlanGetAvailableNetworkList2(self.h, &a, 0, None, &mut p);
            denied |= r == ERROR_ACCESS_DENIED.0;
            if r != 0 || p.is_null() { continue; }
            all.extend(std::slice::from_raw_parts(&raw const (*p).Network as *const WLAN_AVAILABLE_NETWORK_V2, (*p).dwNumberOfItems as usize).iter().filter_map(|n| found(n, a)));
            WlanFreeMemory(p as _);
        }
        if denied && all.is_empty() { return Err(Trouble::NeedsLocation); }
        Ok(merge(all))
    } }
    pub fn leave(&self) { for a in self.adapters() { unsafe { WlanDisconnect(self.h, &a, None); } } }

    /// By the profile Windows has. `adapter` None: the list is kept from us, so every adapter is tried.
    pub fn connect(&self, adapter: Option<GUID>, profile: &str) -> std::result::Result<(), Trouble> {
        let name = HSTRING::from(profile);
        let p = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(name.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
        let mut last = Trouble::Failed;
        for a in adapter.map_or_else(|| self.adapters(), |a| vec![a]) {
            match unsafe { WlanConnect(self.h, &a, &p, None) } {
                0 => return Ok(()),
                r => { crate::note!("control: wi-fi connect: {r}"); if r == ERROR_NOT_FOUND.0 { last = Trouble::OutOfReach } }
            }
        }
        Err(last)
    }
    /// Teaches Windows a new network. Never replaces a profile. Returns the profile's name.
    pub fn learn(&self, f: &Found, password: &Secret<u8>) -> std::result::Result<String, Trouble> { unsafe {
        let name = profile_name(&f.net.name);
        let xml = profile(&name, f, password.text()).ok_or(Trouble::Failed)?;
        let mut why = 0;
        // For everyone on this PC, as Windows' own list does; just for this user where that is not allowed.
        let mut r = WlanSetProfile(self.h, &f.adapter, 0, PCWSTR(xml.0.as_ptr()), None, false, None, &mut why);
        if r == ERROR_ACCESS_DENIED.0 { r = WlanSetProfile(self.h, &f.adapter, WLAN_PROFILE_USER, PCWSTR(xml.0.as_ptr()), None, false, None, &mut why); }
        if r == 0 { return Ok(name); }
        crate::note!("control: wi-fi profile: {r}, reason {why}");
        Err(trouble(why, false))
    } }
    pub fn forget(&self, adapter: &GUID, profile: &str) { unsafe { WlanDeleteProfile(self.h, adapter, &HSTRING::from(profile), None); } }
}
impl Drop for Wifi { fn drop(&mut self) { unsafe {
    WlanRegisterNotification(self.h, WLAN_NOTIFICATION_SOURCES(0), true, None, None, None, None); // waits for a running callback
    WlanCloseHandle(self.h, None);
    drop(Box::from_raw(self.ctx));
} } }

#[allow(non_upper_case_globals)] // Windows' names
unsafe extern "system" fn heard(d: *mut L2_NOTIFICATION_DATA, ctx: *mut core::ffi::c_void) { unsafe {
    let (d, tx) = (&*d, &*(ctx as *const Sender<Msg>));
    let code = WLAN_NOTIFICATION_ACM(d.NotificationCode as i32);
    let about = || {
        let c = d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA;
        (!c.is_null() && d.dwDataSize as usize >= std::mem::offset_of!(WLAN_CONNECTION_NOTIFICATION_DATA, dwFlags)).then(|| (super::text(&*(&raw const (*c).strProfileName)), (&raw const (*c).wlanReasonCode).read()))
    };
    let _ = match code {
        wlan_notification_acm_connection_attempt_fail => about().map(|(p, r)| Note::Stumbled(p, r)),
        wlan_notification_acm_connection_complete => about().map(|(p, r)| Note::Done(p, r)),
        wlan_notification_acm_scan_complete | wlan_notification_acm_scan_fail | wlan_notification_acm_scan_list_refresh | wlan_notification_acm_disconnected | wlan_notification_acm_profile_change
        | wlan_notification_acm_interface_arrival | wlan_notification_acm_interface_removal => Some(Note::List),
        _ => None,
    }.map(|n| tx.send(Msg::Wifi(n)));
} }

fn found(n: &WLAN_AVAILABLE_NETWORK_V2, adapter: GUID) -> Option<Found> {
    let ssid = n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)].to_vec();
    if ssid.iter().all(|b| *b == 0) || n.dot11BssType != dot11_BSS_type_infrastructure { return None; } // hidden, or PC to PC
    let (auth, cipher, locked) = (n.dot11DefaultAuthAlgorithm, n.dot11DefaultCipherAlgorithm, n.bSecurityEnabled.as_bool());
    let has = |f: u32| n.dwFlags & f != 0;
    Some(Found {
        net: Network { name: String::from_utf8_lossy(&ssid).into_owned(), bars: bars(n.wlanSignalQuality), locked: locked && auth != DOT11_AUTH_ALGO_OWE, known: has(WLAN_AVAILABLE_NETWORK_HAS_PROFILE), connected: has(WLAN_AVAILABLE_NETWORK_CONNECTED), simple: method(auth.0, cipher.0).is_some() },
        adapter, profile: super::text(&n.strProfileName), ssid, auth: auth.0, cipher: cipher.0,
    })
}
/// Percent to bars, about as Windows' own icon does.
fn bars(quality: u32) -> u8 { match quality { 80.. => 4, 55.. => 3, 30.. => 2, 5.. => 1, _ => 0 } }
/// One line per name: what Windows is on or knows wins, then the strongest; the bars are the best of all.
fn merge(all: Vec<Found>) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    for f in all {
        let Some(o) = out.iter_mut().find(|o| o.ssid == f.ssid) else { out.push(f); continue };
        let best = o.net.bars.max(f.net.bars);
        let rank = |f: &Found| (f.net.connected, f.net.known, f.net.bars);
        if rank(&f) > rank(o) { *o = f; }
        o.net.bars = best;
    }
    out.sort_by(|a, b| (b.net.connected, b.net.bars).cmp(&(a.net.connected, a.net.bars)).then_with(|| a.net.name.to_lowercase().cmp(&b.net.name.to_lowercase())));
    out
}

/// (authentication, encryption, needs a password) in the words of a profile. None: a company login, WEP, or unknown.
fn method(auth: i32, cipher: i32) -> Option<(&'static str, &'static str, bool)> {
    let (auth, cipher) = (DOT11_AUTH_ALGORITHM(auth), DOT11_CIPHER_ALGORITHM(cipher));
    let enc = match cipher { DOT11_CIPHER_ALGO_TKIP => "TKIP", DOT11_CIPHER_ALGO_GCMP_256 => "GCMP256", _ => "AES" };
    match auth {
        DOT11_AUTH_ALGO_80211_OPEN if cipher == DOT11_CIPHER_ALGO_NONE => Some(("open", "none", false)),
        DOT11_AUTH_ALGO_OWE => Some(("OWE", "AES", false)),
        DOT11_AUTH_ALGO_WPA_PSK => Some(("WPAPSK", enc, true)),
        DOT11_AUTH_ALGO_RSNA_PSK => Some(("WPA2PSK", enc, true)),
        DOT11_AUTH_ALGO_WPA3_SAE => Some(("WPA3SAE", enc, true)),
        _ => None,
    }
}
/// The network's name without what XML cannot carry. The profile finds its network by the exact bytes, not by this.
fn profile_name(name: &str) -> String { let n: String = name.chars().filter(|c| allowed(*c)).collect(); if n.trim().is_empty() { "Wi-Fi".into() } else { n } }
fn allowed(c: char) -> bool { !(c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')) }
/// None: a network we can't make a profile for, or a password XML can't carry.
fn profile(name: &str, f: &Found, password: &str) -> Option<Secret<u16>> {
    let (auth, enc, locked) = method(f.auth, f.cipher)?;
    if locked && (password.is_empty() || !password.chars().all(allowed)) { return None; }
    // Room for the worst case at once: growing would leave copies of the password behind.
    let mut x = Secret(Vec::with_capacity(2048 + name.len() * 6 + password.len() * 6));
    fn raw(x: &mut Secret<u16>, s: &str) { x.0.extend(s.encode_utf16()) }
    fn escaped(x: &mut Secret<u16>, s: &str) { for c in s.chars() { match c { '&' => raw(x, "&amp;"), '<' => raw(x, "&lt;"), '>' => raw(x, "&gt;"), '"' => raw(x, "&quot;"), '\'' => raw(x, "&apos;"), c => x.0.extend_from_slice(c.encode_utf16(&mut [0; 2])) } } }
    raw(&mut x, "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>"); escaped(&mut x, name);
    raw(&mut x, "</name><SSIDConfig><SSID><hex>"); for b in &f.ssid { raw(&mut x, &format!("{b:02X}")); }
    raw(&mut x, "</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>");
    raw(&mut x, auth); raw(&mut x, "</authentication><encryption>"); raw(&mut x, enc); raw(&mut x, "</encryption><useOneX>false</useOneX></authEncryption>");
    if locked {
        // 64 hex digits are the key itself; anything else is a passphrase.
        let key = auth != "WPA3SAE" && password.len() == 64 && password.bytes().all(|b| b.is_ascii_hexdigit());
        raw(&mut x, "<sharedKey><keyType>"); raw(&mut x, if key { "networkKey" } else { "passPhrase" });
        raw(&mut x, "</keyType><protected>false</protected><keyMaterial>"); escaped(&mut x, password); raw(&mut x, "</keyMaterial></sharedKey>");
    }
    raw(&mut x, "</security></MSM></WLANProfile>\0");
    Some(x)
}

/// Windows' reason in our words. `typed`: a password was typed just now for a WPA3 network, whose refusal looks like any other.
pub fn trouble(reason: u32, typed_wpa3: bool) -> Trouble { match reason {
    WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED | WLAN_REASON_CODE_MSMSEC_KEY_FORMAT | WLAN_REASON_CODE_MSMSEC_PROFILE_PASSPHRASE_CHAR | WLAN_REASON_CODE_MSMSEC_PROFILE_KEYMATERIAL_CHAR
    | WLAN_REASON_CODE_MSMSEC_PROFILE_PSK_LENGTH | WLAN_REASON_CODE_KEY_MISMATCH | WLAN_REASON_CODE_MSMSEC_KEY_START_TIMEOUT | WLAN_REASON_CODE_MSMSEC_KEY_SUCCESS_TIMEOUT => Trouble::WrongPassword,
    WLAN_REASON_CODE_ASSOCIATION_FAILURE | WLAN_REASON_CODE_SECURITY_FAILURE if typed_wpa3 => Trouble::WrongPassword,
    WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE | WLAN_REASON_CODE_NO_VISIBLE_AP | WLAN_REASON_CODE_ASSOCIATION_TIMEOUT => Trouble::OutOfReach,
    _ => Trouble::Failed,
} }
impl Found { pub fn wpa3(&self) -> bool { DOT11_AUTH_ALGORITHM(self.auth) == DOT11_AUTH_ALGO_WPA3_SAE } }

/// For `examples/try_shell.rs`: only the names of the elements in the profile of the network we are on, and in one of ours.
pub fn shape_of_profiles() -> Option<(String, String)> { unsafe {
    let tags = |s: &str| s.split('<').skip(1).filter_map(|t| t.split(['>', ' ', '/']).next()).filter(|t| !t.is_empty() && !t.starts_with('?')).collect::<Vec<_>>().join(" ");
    let w = Wifi::open(std::sync::mpsc::channel().0)?;
    let f = w.list().ok()?.into_iter().find(|f| f.net.connected)?;
    let (mut p, mut flags) = (PWSTR::null(), 0u32); // without the flag that asks for the key in the clear
    if WlanGetProfile(w.h, &f.adapter, &HSTRING::from(&f.profile), None, &mut p, Some(&mut flags), None) != 0 { return None; }
    let theirs = tags(&p.to_string().ok()?);
    WlanFreeMemory(p.0 as _);
    Some((theirs, tags(&String::from_utf16_lossy(&profile("x", &f, "not a password")?.0))))
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn f(name: &[u8], bars: u8, auth: i32, cipher: i32) -> Found { Found { net: Network { name: String::from_utf8_lossy(name).into(), bars, ..Default::default() }, adapter: GUID::zeroed(), profile: String::new(), ssid: name.to_vec(), auth, cipher } }
    fn xml(f: &Found, p: &str) -> Option<String> { profile(&profile_name(&f.net.name), f, p).map(|x| { assert_eq!(x.0.last(), Some(&0)); String::from_utf16(&x.0[..x.0.len() - 1]).unwrap() }) }
    /// Windows' own XML reader, so nothing here agrees only with itself.
    fn read(x: &str, tag: &str) -> Option<String> {
        let d = windows::Data::Xml::Dom::XmlDocument::new().unwrap(); d.LoadXml(&HSTRING::from(x)).unwrap();
        let l = d.GetElementsByTagName(&HSTRING::from(tag)).unwrap(); (l.Length().unwrap() == 1).then(|| l.Item(0).unwrap().InnerText().unwrap().to_string_lossy())
    }
    #[test] fn odd_names_and_passwords_survive() {
        for (name, pass) in [("Home", "correct horse"), ("A&B <\"café\">'", "p&<>\"'\\ü%{}]]>x"), ("بيت يوسف 🏠", "  spaces  kept  "), ("--><!--", "&amp;&#x41;")] {
            let x = xml(&f(name.as_bytes(), 1, 7, 4), pass).unwrap();
            assert_eq!(read(&x, "name").as_deref(), Some(name));
            assert_eq!(read(&x, "keyMaterial").as_deref(), Some(pass));
            assert_eq!(read(&x, "hex").unwrap(), name.bytes().map(|b| format!("{b:02X}")).collect::<String>());
            assert_eq!((read(&x, "authentication").unwrap().as_str(), read(&x, "encryption").unwrap().as_str(), read(&x, "keyType").unwrap().as_str()), ("WPA2PSK", "AES", "passPhrase"));
        }
    }
    #[test] fn names_that_are_not_text_keep_their_bytes() {
        let x = xml(&f(&[0xff, 0x07, b'a'], 1, 7, 4), "12345678").unwrap();
        assert_eq!((read(&x, "hex").as_deref(), read(&x, "name").as_deref()), (Some("FF0761"), Some("\u{fffd}a")));
        assert_eq!(profile_name("\u{1}\u{2}"), "Wi-Fi");
    }
    #[test] fn each_kind_of_lock() {
        let x = xml(&f(b"n", 1, 9, 4), "12345678").unwrap(); assert_eq!(read(&x, "authentication").as_deref(), Some("WPA3SAE"));
        let x = xml(&f(b"n", 1, 1, 0), "").unwrap(); assert_eq!((read(&x, "authentication").as_deref(), read(&x, "keyMaterial")), (Some("open"), None));
        let x = xml(&f(b"n", 1, 7, 4), &"aF".repeat(32)).unwrap(); assert_eq!(read(&x, "keyType").as_deref(), Some("networkKey"));
        assert!(xml(&f(b"n", 1, 6, 4), "12345678").is_none()); // company login
        assert!(xml(&f(b"n", 1, 1, 257), "12345678").is_none()); // WEP
        assert!(xml(&f(b"n", 1, 7, 4), "").is_none() && xml(&f(b"n", 1, 7, 4), "1234\u{0}5678").is_none());
    }
    #[test] fn the_buffer_never_moves() { let n = f("&".repeat(32).as_bytes(), 1, 7, 4); let x = profile(&n.net.name, &n, &"\"".repeat(63)).unwrap(); assert!(x.0.capacity() < 4096 && x.0.len() < 2048 + 95 * 6); }
    #[test] fn one_line_per_name() {
        let mut known = f(b"home", 1, 7, 4); known.net.known = true; known.profile = "home".into();
        let mut on = f(b"work", 1, 7, 4); on.net.connected = true;
        let v = merge(vec![f(b"home", 4, 1, 0), known, f(b"cafe", 2, 1, 0), f(b"home", 3, 7, 4), on, f(b"Home", 2, 7, 4)]);
        assert_eq!(v.iter().map(|f| (f.net.name.as_str(), f.net.bars, f.net.known)).collect::<Vec<_>>(), [("work", 1, false), ("home", 4, true), ("cafe", 2, false), ("Home", 2, false)]);
        assert_eq!(v[1].auth, 7);
    }
    #[test] fn reasons() {
        assert_eq!((trouble(294932, false), trouble(163851, false), trouble(229378, false), trouble(229378, true), trouble(1, true)), (Trouble::WrongPassword, Trouble::OutOfReach, Trouble::Failed, Trouble::WrongPassword, Trouble::Failed));
        assert_eq!([100, 80, 79, 30, 29, 5, 0].map(bars), [4, 4, 3, 2, 1, 1, 0]);
    }
}
