//! Tries each Windows feature alone: `cargo run --example try_shell -- <what>`. Every run ends within 30 s and puts back
//! what it changed. It never touches Wi-Fi, Bluetooth, airplane mode or a VPN, and never prints anyone's notifications.
use std::{process::{Child, Command}, thread::sleep, time::{Duration, Instant}};
use tuck::{bus::{self, Event, Inbox}, sys::{control::{self, *}, notify::{self, *}}};
use windows::{core::*, Data::Xml::Dom::XmlDocument, UI::Notifications::*, Win32::{Foundation::*, System::WinRT::*, UI::WindowsAndMessaging::*}};

const BODY: &str = "Tuck test, ignore";
const HELP: &str = "read | lists | profiles | windows | restore | popups | kill | killall | dog | panic | toasts | nightlight | nightlight-look | dark | power | brightness | language | session | screenshot | open | idle";

fn ms(n: u64) { sleep(Duration::from_millis(n)) }
fn check(what: &str, ok: bool) -> bool { println!("{} {what}", if ok { "PASS" } else { "FAIL" }); ok }
fn until(limit: u64, mut f: impl FnMut() -> bool) -> Option<u128> { let t = Instant::now(); while t.elapsed().as_millis() < limit as u128 { if f() { return Some(t.elapsed().as_millis()); } ms(15); } None }
/// Runs its closure at the end, also when the test panics.
struct Back<F: FnMut()>(F);
impl<F: FnMut()> Drop for Back<F> { fn drop(&mut self) { (self.0)() } }

fn toast(t: &str) -> Result<()> {
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(format!("<toast><visual><binding template='ToastGeneric'><text>{t}</text><text>{BODY}</text></binding></visual><audio silent='true'/></toast>")))?;
    ToastNotificationManager::CreateToastNotifierWithId(h!(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe"))?.Show(&ToastNotification::CreateToastNotification(&x)?)
}
/// Waits for our own toast; everything else is only counted.
fn mine(i: &Inbox, title: &str, limit: u64) -> Option<(Notice, u128)> {
    let mut got = None;
    until(limit, || { for e in i.drain() { if let Event::Notice(n) = e && n.body == BODY && n.title == title { got = Some(n); } } got.is_some() }).map(|t| (got.unwrap(), t))
}
fn last(i: &Inbox) -> Option<State> { i.drain().into_iter().rev().find_map(|e| if let Event::Control(s) = e { Some(s) } else { None }) }
fn state(i: &Inbox, limit: u64, mut f: impl FnMut(&State) -> bool) -> Option<u128> { until(limit, || last(i).is_some_and(|s| f(&s))) }
fn control() -> (Control, Inbox, State) {
    let (b, i) = bus::channel();
    let t = Instant::now(); let c = Control::start(b); let took = t.elapsed();
    let mut s = None; let first = until(10_000, || { s = last(&i); s.is_some() });
    check(&format!("start returned in {} us, first state after {first:?} ms", took.as_micros()), s.is_some());
    (c, i, s.expect("no state"))
}
fn me(what: &str) -> Child { Command::new(std::env::current_exe().unwrap()).arg(what).spawn().unwrap() }
fn hidden() -> bool { let (n, h) = popup_state(); n > 0 && n == h }

fn main() {
    // Our copy must not take the place of the real app's.
    if std::env::var_os("TUCK_GUARD_DIR").is_none() { unsafe { std::env::set_var("TUCK_GUARD_DIR", std::env::temp_dir().join("tuck-try-guard")); } }
    if notify::run_watchdog_if_asked() { return; }
    if std::env::args().nth(2).as_deref() != Some("unprepared") { control::prepare(); }
    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
    match std::env::args().nth(1).as_deref().unwrap_or("") {
        "read" => read(), "lists" => lists(), "profiles" => profiles(), "windows" => for l in popup_report() { println!("{l}") }, "restore" => { notify::restore(); println!("{:?}", popup_state()) }
        "popups" => popups(), "kill" => kill(), "killall" => killall(), "dog" => dog(), "panic" => panics(), "toasts" => toasts(),
        "shot" => tuck::sys::notify::try_shot(std::path::Path::new(&std::env::args().nth(2).expect("a picture"))),
        "nightlight" => nightlight(), "nightlight-look" => nightlight_look(), "dark" => dark(), "power" => power(), "brightness" => brightness(), "language" => language(),
        "session" => sessions(), "screenshot" => screenshot(), "open" => open(), "idle" => idle(),
        "child-hide" => { let (b, _i) = bus::channel(); let n = Notify::start(b); n.hide_popups(true); ms(25_000) }
        "child-panic" => { std::panic::set_hook(Box::new(|_| notify::restore())); let (b, _i) = bus::channel(); let n = Notify::start(b); n.hide_popups(true); until(8000, hidden); ms(400); std::mem::forget(n); panic!() }
        _ => println!("try_shell <{HELP}>"),
    }
}

fn read() {
    let (_c, _i, s) = control();
    println!("wifi {:?}, bluetooth {:?}, airplane {:?}, night light {:?}, dark {}, online {}, power {:?}, brightness {:?}, battery {:?}, saver {}, language {}, vpn profiles {} ({} up)",
        s.wifi, s.bluetooth, s.airplane, s.night_light, s.dark_mode, s.network.is_some(), s.power_mode, s.brightness, s.battery, s.on_battery_saver, s.language, s.vpns.len(), s.vpns.iter().filter(|v| v.1).count());
    println!("outside monitors that answer: {:?}", control::brightness::outside());
    let (b, i) = bus::channel(); let n = Notify::start(b);
    until(4000, || n.access() != Access::Unknown); ms(1500);
    let (mut all, mut icons, mut fresh, mut named) = (0, 0, 0, 0);
    for e in i.drain() { if let Event::Notice(n) = e { all += 1; icons += n.icon.is_some() as i32; fresh += !n.old as i32; named += !n.app.is_empty() as i32; } }
    check(&format!("notifications: {:?}; {all} listed, {named} with an app name, {icons} with an icon, {fresh} not marked old", n.access()), n.access() == Access::Allowed && fresh == 0);
}

/// Wi-Fi networks and Bluetooth devices. Only looks: joins nothing, leaves nothing. Networks around are counted, not named.
fn lists() {
    let (c, i, s) = control();
    let mut st = s; let t = Instant::now();
    let bt = until(5000, || { if let Some(s) = last(&i) { st = s; } !st.devices.is_empty() });
    check(&format!("devices without asking for the list, after {bt:?} ms; no networks yet"), bt.is_some() && st.networks.is_empty());
    ms(700); if let Some(s) = last(&i) { st = s; }
    println!("  at rest: {:?}", st.devices.iter().filter(|d| d.connected).map(|d| (&d.name, d.kind, d.battery)).collect::<Vec<_>>());
    c.look_around(true);
    let mut first = None; let mut news = 0; let t0 = Instant::now(); let mut most = 0;
    while t0.elapsed().as_secs() < 13 { if let Some(s) = last(&i) { news += 1; if first.is_none() && !s.networks.is_empty() { first = Some(t0.elapsed().as_millis()); } most = most.max(s.networks.len()); st = s; } ms(20); }
    let n = &st.networks;
    check(&format!("{} networks (first after {first:?} ms, {most} at most, {news} updates in 13 s), trouble {:?}", n.len(), st.trouble), !n.is_empty() || st.trouble == Some(Trouble::NeedsLocation));
    println!("  bars {:?}, locked {}, known {}, can be joined with a password {}, connected {:?}", n.iter().map(|n| n.bars).collect::<Vec<_>>(), n.iter().filter(|n| n.locked).count(), n.iter().filter(|n| n.known).count(), n.iter().filter(|n| n.simple).count(), n.iter().position(|n| n.connected));
    check("names differ, the connected one is first and is the one the tile names", n.iter().enumerate().all(|(k, a)| n[..k].iter().all(|b| a.name != b.name)) && (n.is_empty() || n[0].connected && Some(&n[0].name) == st.network.as_ref()));
    for d in &st.devices { println!("  {:?} {:?} connected {} battery {:?} switchable {}", d.name, d.kind, d.connected, d.battery, d.switchable); }
    c.look_around(false);
    check("closed: networks gone, devices stay", state(&i, 1000, |s| s.networks.is_empty() && !s.devices.is_empty()).is_some());
    ms(500); i.drain(); ms(11_000);
    check(&format!("then silence for 11 s: {} messages ({} s in all)", i.drain().len(), t.elapsed().as_secs()), true);
}
/// The profile we would write has only elements that Windows' own profile of the present network has. Writes nothing.
fn profiles() {
    match control::wifi::shape_of_profiles() { None => println!("SKIP no Wi-Fi connection, or its profile may not be read"), Some((theirs, ours)) => {
        println!("  Windows: {theirs}\n  ours:    {ours}");
        let v: Vec<&str> = theirs.split(' ').collect(); let extra: Vec<&str> = ours.split(' ').filter(|t| !v.contains(t)).collect();
        check(&format!("nothing in ours that Windows does not write: {extra:?}"), extra.is_empty()); } }
}
fn popups() {
    for l in popup_report() { println!("  before: {l}") }
    let (b, i) = bus::channel(); let n = Notify::start(b);
    until(5000, || n.access() == Access::Allowed); ms(300);
    n.hide_popups(true);
    let t = until(8000, hidden);
    check(&format!("popup window hidden ahead of time, {t:?} ms"), t.is_some());
    for (k, name) in ["One", "Two"].iter().enumerate() {
        toast(name).unwrap();
        let mut seen = 0; let mut looks = 0;
        let got = mine(&i, name, 6000);
        until(2500, || { looks += 1; let (n, h) = popup_state(); if n != h { seen += 1; } false });
        match got { Some((m, t)) => { check(&format!("toast {} on the bus after {t} ms: app name {}, icon {:?}, app id {}, old {}", k + 1, !m.app.is_empty(), m.icon.as_ref().map(|i| (i.w, i.h)), !m.app_id.is_empty(), m.old), !m.old && !m.app.is_empty());
            n.dismiss(m.id);
            check("dismissed: gone from the list", until(3000, || i.drain().iter().any(|e| matches!(e, Event::NoticeGone(x) if *x == m.id))).is_some()); }
            None => { check(&format!("toast {} read", k + 1), false); } }
        check(&format!("popup stayed hidden in {looks} looks, {seen} slips"), seen == 0);
    }
    for l in popup_report() { println!("  hidden: {l}") }
    n.hide_popups(false);
    check(&format!("switched off: back after {:?} ms", until(3000, || popup_state().1 == 0)), popup_state().1 == 0);
    toast("Three").unwrap(); ms(1500);
    check("Windows shows its own popup again", popup_up());
    if let Some((m, _)) = mine(&i, "Three", 3000) { n.dismiss(m.id); ms(300); }
    n.hide_popups(true); until(6000, hidden);
    let t = Instant::now(); drop(n);
    check(&format!("dropped in {} ms: back", t.elapsed().as_millis()), popup_state().1 == 0);
    for l in popup_report() { println!("  after: {l}") }
}
/// The popup is on screen: at a point inside it, it is the window that a click would hit.
fn popup_up() -> bool { unsafe {
    let mut h = HWND::default();
    while let Ok(n) = FindWindowExW(None, Some(h), w!("Windows.UI.Core.CoreWindow"), w!("New notification")) {
        if n.is_invalid() { break } h = n;
        let mut r = RECT::default(); let _ = GetWindowRect(h, &mut r);
        let p = WindowFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
        if IsWindowVisible(h).as_bool() && (p == h || GetAncestor(p, GA_ROOT) == h) { return true; }
    }
    false
} }

fn ps(q: &str) -> String { String::from_utf8_lossy(&Command::new("powershell.exe").args(["-NoProfile", "-Command", q]).output().unwrap().stdout).trim().to_string() }
/// A running Tuck hides the popups too, so "hidden" alone does not say that we did it.
fn real_tuck() -> bool { let r = ps("@(Get-Process tuck -EA 0).Count") != "0"; if r { println!("note: the real Tuck is running and hides popups as well"); } r }
/// The watchdog that watches process `pid`; waits for it.
fn dog_of(pid: u32) -> String { let mut g = String::new(); until(8000, || { g = ps(&format!("(Get-CimInstance Win32_Process | ? Name -ne 'powershell.exe' | ? CommandLine -like '*{WATCHDOG_ARG} {pid} *').ProcessId")); !g.is_empty() }); g }
fn kill() {
    let real = real_tuck();
    let mut c = me("child-hide");
    let _b = Back(notify::restore);
    check("the child has a watchdog and popups are hidden", !dog_of(c.id()).is_empty() && until(6000, hidden).is_some());
    ms(500);
    c.kill().unwrap(); let _ = c.wait();
    let t = until(5000, || popup_state().1 == 0);
    check(&format!("child killed: popups back after {t:?} ms, by the watchdog"), t.is_some());
    if real { println!("SKIP Windows showing its own popup again: the real Tuck hides it"); return; }
    toast("Four").unwrap(); ms(1500);
    check("Windows shows its own popup again", popup_up());
    let (b, i) = bus::channel(); let n = Notify::start(b);
    // It was there before this reader started, so it comes marked old.
    if let Some((m, _)) = mine(&i, "Four", 5000) { check("a toast from before is marked old", m.old); n.dismiss(m.id); ms(500); }
}
/// Ends the test island in the ways that take every process of its name, or all its children, with it. Safe next to a
/// running Tuck: it keeps its popups hidden, but it never shows them, so a moment of "not hidden" can only come from our
/// guard. The control, without a guard copy, proves that: there nothing may show them.
fn killall() {
    const NAME: &str = "tuck-try-child.exe";
    let tmp = std::env::temp_dir().join(format!("tuck-try-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let child = tmp.join(NAME); std::fs::copy(std::env::current_exe().unwrap(), &child).unwrap();
    let _b = Back(|| { let _ = Command::new("taskkill").args(["/f", "/im", NAME]).output(); notify::restore(); ms(600); let _ = std::fs::remove_dir_all(&tmp); });
    real_tuck();
    // (what, with a guard copy)
    for (what, guarded) in [("control, no copy possible: taskkill /im", false), ("taskkill /im", true), ("taskkill /t", true), ("Stop-Process -Name", true)] {
        // For the control the folder is a file, so the copy fails and the watchdog has the child's name again.
        let dir = if guarded { tmp.join("guard") } else { child.clone() };
        let guard = dir.join("tuck-guard.exe");
        let mut c = Command::new(&child).arg("child-hide").env("TUCK_GUARD_DIR", &dir).spawn().unwrap();
        ms(3500);
        let g = ps(&format!("Get-CimInstance Win32_Process | ? CommandLine -like '*{WATCHDOG_ARG} {}*' | ? Name -ne 'powershell.exe' | % {{ $_.Name + ' ' + [bool](Get-Process -Id $_.ParentProcessId -EA 0) }}", c.id()));
        check(&format!("{what}: watchdog and whether its parent lives: {g:?}"), g == if guarded { "tuck-guard.exe False".to_string() } else { format!("{NAME} True") } && guard.exists() == guarded);
        // From here on, watch without a gap.
        if !check("  hidden before", hidden()) { let _ = c.kill(); continue; }
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); let s = stop.clone();
        let t = Instant::now();
        let w = std::thread::spawn(move || { while !s.load(std::sync::atomic::Ordering::SeqCst) { if popup_state().1 == 0 { return Some(t.elapsed().as_millis()); } ms(1); } None });
        match what { "taskkill /t" => { let _ = Command::new("taskkill").args(["/f", "/t", "/pid", &c.id().to_string()]).output(); }
            "Stop-Process -Name" => { ps(&format!("Stop-Process -Force -Name {}", NAME.trim_end_matches(".exe"))); }
            _ => { let _ = Command::new("taskkill").args(["/f", "/im", NAME]).output(); } }
        let _ = c.wait(); let dead = t.elapsed().as_millis(); ms(1500);
        stop.store(true, std::sync::atomic::Ordering::SeqCst); let seen = w.join().unwrap();
        if guarded { check(&format!("  all ended by {dead} ms, popups shown again at {seen:?} ms"), seen.is_some()); }
        else { check(&format!("  all ended by {dead} ms, popups stayed hidden ({seen:?}): the hole is real"), seen.is_none()); notify::restore(); }
        ms(300);
        check("  no process of ours is left", ps(&format!("@(Get-CimInstance Win32_Process | ? ExecutablePath -like '{}*').Count", tmp.display())) == "0");
    }
}
fn dog() {
    let (b, _i) = bus::channel(); let n = Notify::start(b); n.hide_popups(true);
    real_tuck(); let id = std::process::id();
    let a = dog_of(id);
    check("one watchdog runs, popups hidden", !a.is_empty() && !a.contains('\n') && until(3000, hidden).is_some());
    let _ = Command::new("taskkill").args(["/F", "/PID", &a]).output();
    ms(1500); let b = dog_of(id);
    check("killed watchdog was replaced, popups still hidden", !b.is_empty() && !b.contains('\n') && b != a && hidden());
    drop(n); let t = until(300, || popup_state().1 == 0);
    check(&format!("dropped: popups back ({t:?} ms), no watchdog left"), t.is_some() && ps(&format!("@(Get-CimInstance Win32_Process | ? Name -ne 'powershell.exe' | ? CommandLine -like '*{WATCHDOG_ARG} {id} *').Count")) == "0");
}
fn panics() {
    let mut c = me("child-panic"); let _b = Back(notify::restore);
    let h = until(9000, hidden); let _ = c.wait();
    check(&format!("child hid them ({h:?} ms), panicked, popups back"), h.is_some() && until(1000, || popup_state().1 == 0).is_some());
}
/// Takes our own test toasts out of the list, by their text.
fn toasts() {
    let (b, i) = bus::channel(); let n = Notify::start(b); ms(3000);
    let ids: Vec<u32> = i.drain().into_iter().filter_map(|e| if let Event::Notice(n) = e { (n.body == BODY).then_some(n.id) } else { None }).collect();
    for id in &ids { n.dismiss(*id) } ms(1000); println!("own test toasts removed: {}", ids.len());
}
/// Starts the calculator, brings it back from minimised, closes it.
fn open() {
    let id = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
    let runs = String::from_utf8_lossy(&Command::new("tasklist").output().unwrap().stdout).contains("CalculatorApp");
    if runs { println!("SKIP the calculator is in use"); return; }
    let old = unsafe { GetForegroundWindow() };
    let (b, _i) = bus::channel(); let n = Notify::start(b);
    n.open(id);
    let mut h = HWND::default();
    let t = until(8000, || notify::window_of(id).inspect(|w| h = *w).is_some());
    if !check(&format!("not running: started, window after {t:?} ms"), t.is_some()) { return; }
    ms(1500); if let Some(w) = notify::window_of(id) { h = w; }
    let _b = Back(|| for _ in 0..4 { if let Some(w) = notify::window_of(id) { unsafe { let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)); let _ = SetForegroundWindow(old); } ms(500); } });
    unsafe { let _ = ShowWindowAsync(h, SW_MINIMIZE); } ms(700); check("minimised", unsafe { IsIconic(h).as_bool() });
    n.open(id); ms(1500);
    check("open again: the same window is back, no second one", unsafe { !IsIconic(h).as_bool() } && notify::window_of(id) == Some(h));
    println!("  and in front: {} (Windows may refuse that to a program in a terminal's background)", unsafe { GetForegroundWindow() } == h);
}
fn nightlight_look() { match control::nightlight::record() { None => println!("no record"), Some(v) => println!("{:?} {}", control::nightlight::parse(&v), v.iter().map(|b| format!("{b:02x}")).collect::<String>()) } }
/// Processor cycles of the Explorer that runs the taskbar, in millions. Its Night Light part colours the screen; an
/// Explorer at rest stays near zero.
fn explorer_cycles() -> f64 { unsafe { use windows::Win32::System::Threading::*;
    link!("kernel32.dll" "system" fn QueryProcessCycleTime(p: HANDLE, n: *mut u64) -> BOOL);
    let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) else { return 0.0 }; let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0.0 };
    let mut n = 0u64; let _ = QueryProcessCycleTime(p, &mut n); let _ = CloseHandle(p); n as f64 / 1e6
} }
/// Mid blue of each screen's gamma curve.
fn gamma() -> Vec<u16> { unsafe { use windows::Win32::Graphics::Gdi::*;
    let (mut out, mut i) = (vec![], 0);
    loop { let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !EnumDisplayDevicesW(None, i, &mut d, 0).as_bool() { return out; } i += 1;
        if !d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) { continue; }
        let dc = CreateDCW(PCWSTR(d.DeviceName.as_ptr()), PCWSTR(d.DeviceName.as_ptr()), None, None); let mut r = [[0u16; 256]; 3];
        let _ = windows::Win32::UI::ColorSystem::GetDeviceGammaRamp(dc, r.as_mut_ptr() as _); out.push(r[2][128]); let _ = DeleteDC(dc); }
} }
fn nightlight() {
    let (c, i, s) = control();
    let Some(was) = s.night_light else { check("this PC has a record we understand", false); return };
    ms(700); let rest = (0..4).map(|_| { let e0 = explorer_cycles(); ms(500); explorer_cycles() - e0 }).fold(f64::MAX, f64::min) * 3.6;
    println!("on: {was}, blue {:?}; Explorer at rest: {rest:.1} M cycles", gamma());
    { let _b = Back(|| { control::nightlight::set(was); });
      let e0 = explorer_cycles(); c.set(Switch::NightLight, !was);
      let t = state(&i, 5000, |s| s.night_light == Some(!was));
      check(&format!("switched, state says so after {t:?} ms"), t.is_some());
      println!("  look at the screen: its colour should change now"); ms(1500);
      let used = explorer_cycles() - e0; println!("  blue {:?}; Explorer: {used:.1} M cycles", gamma());
      check("Explorer acted on it", used > 2.0 * rest + 3.0);
      check("Windows left it so", control::nightlight::read() == Some(!was)); }
    check("put back, heard through the change event", state(&i, 5000, |s| s.night_light == Some(was)).is_some());
    ms(1000); println!("  blue {:?}", gamma());
}
fn dark() {
    let (c, i, s) = control(); let was = s.dark_mode;
    { let c = &c; let _b = Back(move || c.set(Switch::DarkMode, was));
      c.set(Switch::DarkMode, !was);
      check("switched, state says so", state(&i, 3000, |s| s.dark_mode != was).is_some());
      let told = until(2000, || uses_light() == Some(was));
      check(&format!("Windows' own colours followed after {told:?} ms (UISettings)"), told.is_some()); ms(800); }
    check("put back", state(&i, 3000, |s| s.dark_mode == was).is_some()); ms(500);
}
/// Asked in a fresh process, since UISettings keeps its answer without a message loop.
fn uses_light() -> Option<bool> {
    let o = Command::new("powershell.exe").args(["-NoProfile", "-Command", "[void][Windows.UI.ViewManagement.UISettings,Windows.UI.ViewManagement,ContentType=WindowsRuntime];(New-Object Windows.UI.ViewManagement.UISettings).GetColorValue('Background').R"]).output().ok()?;
    match String::from_utf8_lossy(&o.stdout).trim() { "255" => Some(true), "0" => Some(false), _ => None }
}
fn power() {
    let (c, i, s) = control(); let Some(was) = s.power_mode else { check("this PC has power modes", false); return };
    println!("now {was:?}");
    let _b = { let c = &c; Back(move || c.set_power_mode(was)) };
    for m in [PowerMode::Saver, PowerMode::Performance, PowerMode::Balanced, was] { c.set_power_mode(m); check(&format!("{m:?}"), state(&i, 2000, |s| s.power_mode == Some(m)).is_some()); ms(300); }
}
fn brightness() {
    let (c, i, s) = control(); let Some(was) = s.brightness else { check("this PC has a screen we can dim", false); return };
    println!("now {was}, outside {:?}", control::brightness::outside());
    let to = if was > 0.5 { was - 0.3 } else { was + 0.3 };
    { let c = &c; let _b = Back(move || c.set_brightness(was));
      let t = Instant::now(); for k in 0..=30 { c.set_brightness(was + (to - was) * k as f32 / 30.0); ms(8); }
      let near = |v: Option<f32>| v.is_some_and(|v| (v - to).abs() < 0.006);
      check("31 slider steps, last one won", state(&i, 3000, |s| near(s.brightness)).is_some());
      println!("  settled {} ms after the first step", t.elapsed().as_millis());
      ms(1200); let now = control::brightness::Brightness::new().read(); check(&format!("a fresh read from Windows agrees: {now:?}"), near(now)); }
    check("put back", until(3000, || control::brightness::Brightness::new().read() == Some(was)).is_some());
    // Changed behind the worker's back: does the event come?
    ms(1000); i.drain(); let other = control::brightness::Brightness::new(); other.set(to);
    let heard = state(&i, 11_000, |s| s.brightness.is_some_and(|v| (v - to).abs() < 0.02));
    ms(1000); other.set(was); // not at once: Windows would show the old level but remember this one
    check(&format!("change made elsewhere heard after {heard:?} ms"), heard.is_some()); ms(500);
}
fn language() {
    let (c, i, s) = control(); let was = s.language.clone();
    println!("now {was}");
    c.next_language();
    let mut to = String::new(); let t = state(&i, 2000, |s| { to = s.language.clone(); to != was });
    check(&format!("next language: {to:?} after {t:?} ms"), t.is_some());
    for _ in 0..8 { if t.is_none() { break; } c.next_language(); if state(&i, 1500, |s| s.language == was).is_some() { break; } }
    if t.is_some() { ms(300); drop(c); let (_c, _i, s) = control(); check("put back", s.language == was); }
}
fn sessions() { for s in [Session::Lock, Session::Sleep, Session::SignOut, Session::Restart, Session::ShutDown] { let r = control::session(s, true); check(&format!("{s:?}, dry: would call {r:?}"), r.is_ok()); } }
fn screenshot() {
    let (b, _i) = bus::channel(); let c = Control::start(b);
    let name = || unsafe { let h = GetForegroundWindow(); let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); (h, exe(p)) };
    let old = name().0; c.screenshot();
    let ok = until(8000, || { let n = name().1; n.contains("snippingtool") || n.contains("screenclip") });
    check(&format!("the snipping tool is in front after {ok:?} ms"), ok.is_some()); ms(500);
    if ok.is_some() { unsafe { use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let k = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, dwFlags: f, ..Default::default() } } };
        let n = name().1; if n.contains("snip") || n.contains("screenclip") { SendInput(&[k(KEYBD_EVENT_FLAGS(0)), k(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32); } ms(700);
        check("closed again", !name().1.contains("snippingtool")); let _ = SetForegroundWindow(old); } }
}
fn exe(pid: u32) -> String { unsafe { use windows::Win32::System::Threading::*;
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
    let (mut s, mut n) = ([0u16; 1024], 1024); let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(s.as_mut_ptr()), &mut n); let _ = CloseHandle(p);
    String::from_utf16_lossy(&s[..n as usize]).to_lowercase()
} }
/// Both services at rest for 20 s: processor time, handles, messages.
fn idle() { unsafe { use windows::Win32::System::Threading::*;
    let cpu = || { let (mut a, mut b, mut k, mut u) = Default::default(); GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap(); (k.dwLowDateTime as u64 + u.dwLowDateTime as u64) / 10_000 };
    let handles = || { let mut n = 0; GetProcessHandleCount(GetCurrentProcess(), &mut n).unwrap(); n };
    for _ in 0..5 { let (b, i) = bus::channel(); let c = Control::start(b.clone()); let n = Notify::start(b); until(5000, || last(&i).is_some()); drop((c, n)); ms(300); }
    let h0 = handles();
    for _ in 0..5 { let (b, i) = bus::channel(); let c = Control::start(b.clone()); let n = Notify::start(b); until(5000, || last(&i).is_some()); drop((c, n)); ms(300); }
    check(&format!("5 starts and stops: handles {h0} -> {}", handles()), handles() <= h0 + 10);
    let (b, i) = bus::channel(); let _c = Control::start(b.clone()); let _n = Notify::start(b); ms(3000); i.drain();
    let (c0, h0) = (cpu(), handles()); ms(12_000);
    let used = cpu() - c0; check(&format!("12 s at rest: {used} ms of processor time, handles {h0} -> {}, {} messages", handles(), i.drain().len()), used < 120);
} }
