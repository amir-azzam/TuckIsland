//! Proof: (1) Night Light can be switched and put back, (2) a notification can be read while Windows' popup stays unseen.
use std::{thread::sleep, time::Duration};
use windows::{core::*, Data::Xml::Dom::XmlDocument, UI::Notifications::{*, Management::*}, Win32::{Foundation::*, Graphics::Gdi::*, System::{Registry::*, Threading::*, WinRT::*}, UI::WindowsAndMessaging::*}};

const NL: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate");

fn nl_read() -> Option<Vec<u8>> { unsafe {
    let mut n = 0u32;
    if RegGetValueW(HKEY_CURRENT_USER, NL, w!("Data"), RRF_RT_REG_BINARY, None, None, Some(&mut n)).is_err() { return None; }
    let mut v = vec![0u8; n as usize];
    RegGetValueW(HKEY_CURRENT_USER, NL, w!("Data"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
    v.truncate(n as usize); Some(v)
} }
fn nl_on(v: &[u8]) -> Option<bool> { match (v.get(18)?, v.get(23)?, v.get(24)?) { (0x15, 0x10, 0) => Some(true), (0x13, 0xd0, 0x0a) => Some(false), _ => None } }
fn nl_flip(v: &[u8]) -> Option<Vec<u8>> {
    let mut d = v.to_vec();
    if nl_on(v)? { d[18] = 0x13; d.drain(23..25); } else { d[18] = 0x15; d.splice(23..23, [0x10, 0]); }
    for i in 10..15 { if d[i] != 0xff { d[i] += 1; break; } }
    Some(d)
}
fn nl_write(v: &[u8]) -> bool { unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, NL, w!("Data"), REG_BINARY.0, Some(v.as_ptr() as _), v.len() as u32).is_ok() } }

struct Found(Vec<(HWND, String, RECT, bool)>);
extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
    let f = &mut *(l.0 as *mut Found);
    let mut b = [0u16; 128];
    let n = GetClassNameW(h, &mut b) as usize;
    if String::from_utf16_lossy(&b[..n]) == "Windows.UI.Core.CoreWindow" {
        let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
        let mut name = String::new();
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut s = [0u16; 512]; let mut k = 512;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(s.as_mut_ptr()), &mut k).is_ok() { name = String::from_utf16_lossy(&s[..k as usize]); }
            let _ = CloseHandle(p);
        }
        if name.to_lowercase().ends_with("shellexperiencehost.exe") {
            let n = GetWindowTextW(h, &mut b) as usize;
            let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
            f.0.push((h, String::from_utf16_lossy(&b[..n]), r, IsWindowVisible(h).as_bool()));
        }
    }
    true.into()
} }
fn hosts() -> Vec<(HWND, String, RECT, bool)> { let mut f = Found(vec![]); unsafe { let mut h = HWND::default();
    while let Ok(n) = FindWindowExW(None, Some(h), w!("Windows.UI.Core.CoreWindow"), None) { if n.is_invalid() { break } h = n; let _ = each(h, LPARAM(&mut f as *mut _ as isize)); } } f.0 }

fn toast(t: &str) -> Result<()> {
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(format!("<toast><visual><binding template='ToastGeneric'><text>{t}</text><text>Tuck test, ignore</text></binding></visual><audio silent='true'/></toast>")))?;
    let n = ToastNotification::CreateToastNotification(&x)?;
    ToastNotificationManager::CreateToastNotifierWithId(h!(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe"))?.Show(&n)
}

/// Mid-grey of the blue and red gamma curves of every screen: Night Light lowers blue if it works through them.
fn gamma() -> Vec<(u16, u16)> { unsafe {
    let mut out = vec![]; let mut i = 0;
    loop {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !EnumDisplayDevicesW(None, i, &mut d, 0).as_bool() { break } i += 1;
        if !d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) { continue }
        let dc = CreateDCW(PCWSTR(d.DeviceName.as_ptr()), PCWSTR(d.DeviceName.as_ptr()), None, None);
        let mut r = [[0u16; 256]; 3];
        let ok = windows::Win32::UI::ColorSystem::GetDeviceGammaRamp(dc, r.as_mut_ptr() as _).as_bool();
        out.push(if ok { (r[0][128], r[2][128]) } else { (0, 0) }); let _ = DeleteDC(dc);
    }
    out
} }

fn main() -> Result<()> { unsafe {
    RoInitialize(RO_INIT_MULTITHREADED)?;
    if std::env::args().any(|a| a == "nl") { match nl_read() {
        None => println!("night light: no record"),
        Some(a) => {
            println!("night light at start: {:?} red/blue {:?}", nl_on(&a), gamma());
            if let Some(b) = nl_flip(&a) {
                println!("  write: {}", nl_write(&b)); sleep(Duration::from_secs(3));
                let c = nl_read().unwrap(); println!("  after flip: {:?} red/blue {:?}", nl_on(&c), gamma());
                let d = nl_flip(&c).unwrap(); nl_write(&d); sleep(Duration::from_secs(2));
                println!("  put back: {:?} red/blue {:?}", nl_on(&nl_read().unwrap()), gamma());
            }
        }
    } }
    let l = UserNotificationListener::Current()?;
    println!("listener access: {:?}", l.RequestAccessAsync()?.join()?);
    println!("windows says popups are (5 = allowed): {:?}", windows::Win32::UI::Shell::SHQueryUserNotificationState());
    println!("hosts before: {:?}", hosts().iter().map(|x| (&x.1, x.2, x.3)).collect::<Vec<_>>());
    toast("One")?; sleep(Duration::from_millis(1500));
    let hs = hosts();
    println!("hosts with popup up: {:?}", hs.iter().map(|x| (&x.1, x.2, x.3)).collect::<Vec<_>>());
    for (h, t, r, vis) in &hs {
        if !vis { continue; }
        let ex = GetWindowLongPtrW(*h, GWL_EXSTYLE);
        let set = SetWindowLongPtrW(*h, GWL_EXSTYLE, ex | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize);
        let a = SetLayeredWindowAttributes(*h, COLORREF(0), 0, LWA_ALPHA);
        println!("hide '{t}': style {} alpha {:?}", set != 0, a);
        sleep(Duration::from_millis(400));
        let mid = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        println!("  click goes through: {}", WindowFromPoint(mid) != *h);
        let dc = GetDC(None); let p = GetPixel(dc, mid.x, mid.y).0;
        let _ = SetLayeredWindowAttributes(*h, COLORREF(0), 255, LWA_ALPHA); sleep(Duration::from_millis(400));
        let q = GetPixel(dc, mid.x, mid.y).0; ReleaseDC(None, dc);
        println!("  pixel hidden {p:06x}, shown {q:06x} -> popup unseen while hidden: {}", p != q);
        SetWindowLongPtrW(*h, GWL_EXSTYLE, ex);
    }
    let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut mine = 0;
    for n in list {
        let ok = (|| -> Result<bool> { let b = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?; for t in b.GetTextElements()? { if t.Text()? == "Tuck test, ignore" { return Ok(true); } } Ok(false) })().unwrap_or(false);
        if ok { mine += 1; let _ = l.RemoveNotification(n.Id()?); }
    }
    println!("test notifications read and cleared: {mine}");
    Ok(())
} }
