//! The control centre's switches. Radios, VPN and power follow Atoll's ControlCenter.cs (MIT).
//!
//! Two threads: `watch` hears Windows' change events, the worker reads and switches. `wifi` and `bluetooth` are the lists
//! behind the two tiles; their events come to the worker too. A new `State` goes out when
//! something changed, and always after a command, so a switch that did not take falls back on the island.
use crate::bus::{Bus, Event};
use std::{sync::{Arc, mpsc::{self, Receiver, Sender}}, time::{Duration, Instant}};
use watch::{Hint, Quit};
use windows::{core::*, Devices::Radios::*, Foundation::TypedEventHandler, Networking::Connectivity::*, Win32::{Foundation::*, Globalization::GetLocaleInfoW, NetworkManagement::Rras::*, Security::*, System::{Com::*, Power::*, Registry::*, Shutdown::*, Threading::*, WinRT::*}, UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*}}};

pub mod bluetooth;
pub mod brightness;
pub mod nightlight;
mod watch;
pub mod wifi;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch { Wifi, Bluetooth, Airplane, NightLight, DarkMode }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerMode { Saver, #[default] Balanced, Performance }
/// A Wi-Fi network in reach.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network { pub name: String, /** 0..=4 */ pub bars: u8, pub locked: bool, /** Windows knows how to join it */ pub known: bool, pub connected: bool, /** joins with a password alone (not a company login) */ pub simple: bool }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceKind { Headphones, Speaker, Mouse, Keyboard, Phone, Gamepad, #[default] Other }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device { pub id: String, pub name: String, pub kind: DeviceKind, pub connected: bool, /** percent, when it tells */ pub battery: Option<u8>, /** we can connect and disconnect it (sound devices); others only show */ pub switchable: bool }
/// Why the last try did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble { WrongPassword, OutOfReach, /** Windows shows Wi-Fi names only to apps that may use the location */ NeedsLocation, Failed }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session { Lock, Sleep, SignOut, Restart, ShutDown }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// None: this PC has no such thing, the tile is hidden.
    pub wifi: Option<bool>, pub bluetooth: Option<bool>, pub airplane: Option<bool>, pub night_light: Option<bool>, pub dark_mode: bool,
    pub network: Option<String>, pub power_mode: Option<PowerMode>, /** 0..1 */ pub brightness: Option<f32>,
    /** percent, charging */ pub battery: Option<(u8, bool)>, /** "EN", "AR" */ pub language: String,
    pub vpns: Vec<(String, bool)>, pub on_battery_saver: bool,
    /** in reach, the connected one first, then by strength; filled while `look_around(true)` */ pub networks: Vec<Network>, /** paired Bluetooth devices, connected ones first */ pub devices: Vec<Device>,
    /** the network or device being connected now */ pub joining: Option<String>, pub trouble: Option<Trouble>,
}

/// Call early in `main`, before anything else uses COM. Windows sends brightness events only to a process that let it act
/// in its name, and that can be said only once, at the start. Too late or not called: brightness is read every 10 s instead.
/// Leaves the calling thread's COM alone, so it may still become an STA.
pub fn prepare() { unsafe { let _ = CoIncrementMTAUsage(); let _ = CoInitializeSecurity(None, -1, None, None, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE, None); } }

enum Msg { Hint(u32), Set(Switch, bool), Power(PowerMode), Brightness(f32), /** Windows says it is this now */ Level(f32), NextLanguage, /** say it again, changed or not */ Again(u32),
    Around(bool), Join(String, Option<wifi::Secret<u8>>), Leave, Device(String, bool), /** the driver took our wish, or not */ Asked(String, bool), Wifi(wifi::Note), Bluetooth(bluetooth::Note), Break, Stop }
pub struct Control { tx: Sender<Msg>, quit: Option<Arc<Quit>> }
impl Control {
    pub fn start(bus: Bus) -> Self {
        let (tx, rx) = mpsc::channel();
        let quit = Quit::new();
        if let Some(q) = quit.clone() { let t = tx.clone(); crate::keep::keep_trying("control events", move || watch::run(t.clone(), q.clone())); }
        if let Some(q) = quit.clone() { let t = tx.clone(); crate::keep::keep("brightness events", move || {
            unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
            brightness::listen(&q, |v| { let _ = t.send(v.map_or(Msg::Hint(Hint::Brightness as u32), Msg::Level)); });
        }); }
        let t = tx.clone();
        let mut stay = None;
        crate::keep::keep("control", move || Worker::run(bus.clone(), t.clone(), &rx, &mut stay));
        Self { tx, quit }
    }
    fn tell(&self, m: Msg) { let _ = self.tx.send(m); }
    /// For the live test.
    #[doc(hidden)]
    pub fn break_down(&self) { self.tell(Msg::Break) }
    pub fn set(&self, s: Switch, on: bool) { self.tell(Msg::Set(s, on)) }
    pub fn set_power_mode(&self, m: PowerMode) { self.tell(Msg::Power(m)) }
    /// Fine to call on every move of a slider: only the last value waiting is used.
    pub fn set_brightness(&self, v: f32) { self.tell(Msg::Brightness(v)) }
    /// A list is on screen: networks and devices are kept fresh (a scan now, then every 10 s). Off: nothing runs.
    pub fn look_around(&self, on: bool) { self.tell(Msg::Around(on)) }
    /// Join a network: a known one without a password, a new one with it.
    /// Our copy of the password is overwritten after use; a known network keeps the one Windows has.
    pub fn join(&self, name: &str, password: Option<&str>) { self.tell(Msg::Join(name.into(), password.map(wifi::Secret::new))) }
    pub fn leave(&self) { self.tell(Msg::Leave) }
    /// Connect or disconnect a paired device.
    pub fn device(&self, id: &str, connect: bool) { self.tell(Msg::Device(id.into(), connect)) }
    /// The next keyboard language, for the window in front.
    pub fn next_language(&self) { self.tell(Msg::NextLanguage) }
    /// Uses the sign-in Windows saved for the profile. If Windows can't connect with it, its VPN page opens.
    pub fn vpn(&self, name: &str, connect: bool) {
        let (name, tx) = (name.to_string(), self.tx.clone());
        let _ = std::thread::Builder::new().name("vpn".into()).spawn(move || {
            if vpns().iter().any(|(n, _)| *n == name) {
                let ok = vpn_command(&name, connect).status().is_ok_and(|s| s.success());
                if !ok && connect { launch("ms-settings:network-vpn"); }
            }
            let _ = tx.send(Msg::Again(Hint::Vpn as u32 | Hint::Network as u32));
        });
    }
    /// The island asks "sure?" first for all but Lock.
    pub fn session(&self, s: Session) { let _ = std::thread::Builder::new().name("session".into()).spawn(move || if let Err(e) = session(s, false) { crate::note!("control: {s:?}: {}", e.code()); }); }
    /// Windows' own snipping tool.
    pub fn screenshot(&self) { let _ = std::thread::Builder::new().name("screenshot".into()).spawn(|| launch("ms-screenclip:")); }
}
impl Drop for Control { fn drop(&mut self) { self.tell(Msg::Stop); if let Some(q) = &self.quit { q.set() } } }

// ---------------------------------------------------------------- the worker

/// Our own hint, beside `watch`'s: the Bluetooth watchers said something.
const DEVICES: u32 = 1 << 16;
const STEP: Duration = Duration::from_millis(40);
const SETTLE: Duration = Duration::from_millis(400);
struct Worker { tx: Sender<Msg>, s: State, radios: Vec<(Radio, i64)>, bright: brightness::Brightness, /** on before airplane mode */ before: Vec<RadioKind>, stepped: Instant, /** wanted level, when to look, tries left */ settle: Option<(f32, Instant, u8)>,
    /** the next scan while a list is open */ around: Option<Instant>, wifi: Option<wifi::Wifi>, found: Vec<wifi::Found>, bt: bluetooth::Bluetooth, attempt: Option<Attempt> }
/// What a worker leaves to the next one: a list on screen, the radios that were on before airplane mode.
struct Stay { around: bool, before: Vec<RadioKind> }
/// The one thing being joined or connected now, and when we stop waiting for it.
struct Attempt { due: Instant, what: Goal }
enum Goal { /** `made`: the adapter we gave a new profile, to take it back if this fails */ Network { profile: String, made: Option<GUID>, wpa3: bool, reason: u32 }, Device { id: String, connect: bool } }
const SCAN: Duration = Duration::from_secs(10);
impl Drop for Worker { fn drop(&mut self) { self.cancel(); for (r, t) in &self.radios { let _ = r.RemoveStateChanged(*t); } } }
impl Worker {
    fn run(bus: Bus, tx: Sender<Msg>, rx: &Receiver<Msg>, stay: &mut Option<Stay>) {
        // started again after a fault: what was pressed meanwhile is not all done now, but an open list stays open
        if let Some(s) = stay.as_mut() { while let Ok(m) = rx.try_recv() { match m { Msg::Stop => return, Msg::Around(on) => s.around = on, _ => {} } } }
        unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
        let t = tx.clone();
        struct Net(Option<i64>);
        impl Drop for Net { fn drop(&mut self) { if let Some(t) = self.0 { let _ = NetworkInformation::RemoveNetworkStatusChanged(t); } } }
        let _net = Net(NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| { let _ = t.send(Msg::Hint(Hint::Network as u32 | Hint::Vpn as u32)); Ok(()) })).ok());
        let bt = bluetooth::Bluetooth::new(tx.clone());
        let mut w = Self { tx, s: State::default(), radios: vec![], bright: brightness::Brightness::new(), before: vec![], stepped: Instant::now(), settle: None, around: None, wifi: None, found: vec![], bt, attempt: None };
        w.find_radios();
        w.look(!0);
        if let Some(s) = stay.take() { w.before = s.before; if s.around { w.look_around(true); } }
        *stay = Some(Stay { around: w.around.is_some(), before: w.before.clone() });
        bus.send(Event::Control(w.s.clone()));
        loop {
            let first = match w.due() { None => rx.recv().ok(), Some(due) => match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => { let old = w.s.clone(); w.on_time(); if w.s != old { bus.send(Event::Control(w.s.clone())); } continue }
                Err(_) => None,
            } };
            let old = w.s.clone();
            let (mut hints, mut again, mut level) = (0, false, None);
            let mut next = Some(first.unwrap_or(Msg::Stop));
            while let Some(m) = next {
                match m {
                    Msg::Stop => return,
                    Msg::Break => panic!("asked to"),
                    Msg::Hint(h) => hints |= h,
                    Msg::Again(h) => { hints |= h; again = true }
                    Msg::Brightness(v) => { level = Some(v); again = true }
                    Msg::Level(v) => if w.settle.is_none() { w.s.brightness = Some(v) },
                    Msg::Set(s, on) => { hints |= w.set(s, on); again = true }
                    Msg::Power(m) => { set_power_mode(m); hints |= Hint::PowerMode as u32; again = true }
                    Msg::Around(on) => w.look_around(on),
                    Msg::Join(n, p) => { w.join(n, p); again = true }
                    Msg::Leave => { if let Some(x) = w.wifi() { x.leave(); } w.networks(); hints |= Hint::Network as u32; again = true }
                    Msg::Device(id, on) => { w.device(id, on); again = true }
                    Msg::Asked(id, taken) => if !taken && matches!(&w.attempt, Some(Attempt { what: Goal::Device { id: i, .. }, .. }) if *i == id) { w.finish(Some(Trouble::Failed)); again = true },
                    Msg::Wifi(n) => { again |= w.hear_wifi(n); }
                    Msg::Bluetooth(n) => { w.bt.hear(n); hints |= DEVICES; }
                    Msg::NextLanguage => { next_language(); hints |= Hint::Language as u32; }
                }
                next = rx.try_recv().ok();
                // A slider sends faster than a screen follows: 25 steps a second, always the newest.
                if next.is_none() && level.is_some() { let e = w.stepped.elapsed(); if e < STEP { std::thread::sleep(STEP - e); next = rx.try_recv().ok(); } }
            }
            if let Some(v) = level {
                if w.bright.set(v) { let v = v.clamp(0.0, 1.0); w.s.brightness = Some(v); w.settle = Some((v, Instant::now() + SETTLE, 4)); hints &= !(Hint::Brightness as u32); }
                else { hints |= Hint::Brightness as u32; }
                w.stepped = Instant::now();
            }
            w.look(hints);
            *stay = Some(Stay { around: w.around.is_some(), before: w.before.clone() });
            if again || w.s != old { bus.send(Event::Control(w.s.clone())); }
        }
    }
    /// When to act without being told to.
    fn due(&self) -> Option<Instant> { [self.settle.map(|s| s.1), self.around, self.attempt.as_ref().map(|a| a.due)].into_iter().flatten().min() }
    fn on_time(&mut self) {
        let now = Instant::now();
        if self.settle.is_some_and(|s| s.1 <= now) { self.settled(); }
        if self.around.is_some_and(|t| t <= now) { self.around = Some(now + SCAN); if self.s.wifi == Some(true) && let Some(w) = self.wifi() { w.scan(); } self.networks(); }
        if self.attempt.as_ref().is_some_and(|a| a.due <= now) {
            let t = match &self.attempt { Some(Attempt { what: Goal::Network { reason, wpa3, .. }, .. }) if *reason != 0 => wifi::trouble(*reason, *wpa3), Some(Attempt { what: Goal::Device { connect: false, .. }, .. }) => Trouble::Failed, _ => Trouble::OutOfReach };
            self.finish(Some(t));
        }
    }

    // ---- the lists

    fn wifi(&mut self) -> Option<&wifi::Wifi> { if self.wifi.is_none() { self.wifi = wifi::Wifi::open(self.tx.clone()); } self.wifi.as_ref() }
    /// Closes the line to the WLAN service when neither a list nor a join needs it.
    fn rest(&mut self) { if self.around.is_none() && !matches!(&self.attempt, Some(Attempt { what: Goal::Network { .. }, .. })) { self.wifi = None; self.found.clear(); self.s.networks.clear(); } }
    fn look_around(&mut self, on: bool) {
        if on == self.around.is_some() { return; }
        self.s.trouble = None;
        if on { self.around = Some(Instant::now()); self.bt.check(); self.bt.find_sound(); self.devices(); } // the scan itself follows at once, through `on_time`
        else { self.around = None; self.rest(); }
    }
    fn networks(&mut self) {
        if self.around.is_none() { return self.rest(); }
        match self.wifi().map(|w| w.list()) {
            Some(Ok(v)) => { self.found = v; if self.s.trouble == Some(Trouble::NeedsLocation) { self.s.trouble = None; } }
            Some(Err(t)) => { self.found.clear(); self.s.trouble = Some(t); }
            None => self.found.clear(),
        }
        self.s.networks = self.found.iter().map(|f| f.net.clone()).collect();
    }
    fn devices(&mut self) {
        if let Some(v) = self.bt.list() { self.s.devices = v; }
        if let Some(Attempt { what: Goal::Device { id, connect }, .. }) = &self.attempt && self.s.devices.iter().any(|d| d.id == *id && d.connected == *connect) { self.finish(None); }
    }

    fn join(&mut self, name: String, password: Option<wifi::Secret<u8>>) {
        self.cancel();
        let r = (|| {
            let w = self.wifi().ok_or(Trouble::Failed)?;
            let f = match w.list() {
                Ok(v) => v.into_iter().find(|f| f.net.name == name).ok_or(Trouble::OutOfReach)?,
                // Without the list a known network can still be joined, since its profile mostly has its name.
                Err(t) => return w.connect(None, &name).map(|_| Some((name.clone(), None, false))).map_err(|_| t),
            };
            if f.net.connected { return Ok(None); }
            let (profile, made) = if f.net.known { (f.profile.clone(), None) } else { (w.learn(&f, &password.unwrap_or(wifi::Secret::new("")))?, Some(f.adapter)) };
            match w.connect(Some(f.adapter), &profile) { Ok(()) => Ok(Some((profile, made, made.is_some() && f.wpa3()))), Err(t) => { if let Some(a) = made { w.forget(&a, &profile); } Err(t) } }
        })();
        match r {
            Ok(Some((profile, made, wpa3))) => { self.s.joining = Some(name); self.attempt = Some(Attempt { due: Instant::now() + Duration::from_secs(40), what: Goal::Network { profile, made, wpa3, reason: 0 } }); }
            Ok(None) => self.rest(),
            Err(t) => { self.s.trouble = Some(t); self.rest(); }
        }
    }
    /// True: the island must hear of it.
    fn hear_wifi(&mut self, n: wifi::Note) -> bool {
        let mut end = None;
        if let Some(Attempt { due, what: Goal::Network { profile, wpa3, reason, .. } }) = &mut self.attempt { match &n {
            // The end is normally told right after; if not, don't wait the whole time for it.
            wifi::Note::Stumbled(p, r) if p == profile => { if *reason == 0 || wifi::trouble(*r, *wpa3) == Trouble::WrongPassword { *reason = *r; } *due = (*due).min(Instant::now() + Duration::from_secs(8)); }
            wifi::Note::Done(p, 0) if p == profile => end = Some(None),
            wifi::Note::Done(p, r) if p == profile => { let t = [*reason, *r].map(|r| wifi::trouble(r, *wpa3)); end = Some(Some(if t.contains(&Trouble::WrongPassword) { Trouble::WrongPassword } else { t[1] })); }
            _ => {}
        } }
        let ended = end.is_some();
        if let Some(t) = end { self.finish(t); }
        self.networks();
        if ended { self.s.network = network(); }
        ended
    }
    fn device(&mut self, id: String, connect: bool) {
        self.cancel();
        if self.s.devices.iter().any(|d| d.id == id && d.connected == connect) { return; }
        if connect { self.s.joining = Some(id.clone()); }
        self.attempt = Some(Attempt { due: Instant::now() + Duration::from_secs(if connect { 20 } else { 8 }), what: Goal::Device { id: id.clone(), connect } });
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new().name("bluetooth sound".into()).spawn(move || { unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); } let taken = bluetooth::switch(&id, connect); let _ = tx.send(Msg::Asked(id, taken)); });
    }
    /// The try is over: well (None), or not. Clears the trouble of the try before.
    fn finish(&mut self, t: Option<Trouble>) {
        if t.is_some() { self.forget(); }
        self.s.joining = None; self.s.trouble = t; self.attempt = None;
        self.rest();
    }
    /// A new wish, or our end, before the last try had one: its new profile was never proven, so it goes too.
    fn cancel(&mut self) { self.forget(); self.finish(None); }
    fn forget(&self) { if let (Some(Attempt { what: Goal::Network { profile, made: Some(a), .. }, .. }), Some(w)) = (&self.attempt, &self.wifi) { w.forget(a, profile); } }

    /// After quick steps Windows sometimes falls back to one of the earlier ones about 0.2 s later. So look once more
    /// when the slider rests, and say it again if need be.
    fn settled(&mut self) {
        let Some((v, _, tries)) = self.settle.take() else { return };
        let now = self.bright.read();
        if tries > 0 && now.is_some_and(|n| (n - v).abs() > 0.006) && self.bright.set(v) { self.settle = Some((v, Instant::now() + SETTLE, tries - 1)); }
        else { self.s.brightness = now; }
    }

    /// Reads again what the hints name.
    fn look(&mut self, h: u32) {
        let has = |x: Hint| h & x as u32 != 0;
        if has(Hint::Devices) && h != !0 { self.find_radios(); }
        if has(Hint::Displays) && h != !0 { self.bright = brightness::Brightness::new(); }
        if has(Hint::Radios) || has(Hint::Devices) {
            self.s.wifi = self.on(RadioKind::WiFi);
            self.s.bluetooth = self.on(RadioKind::Bluetooth);
            let mine = self.airplane_radios();
            self.s.airplane = (!mine.is_empty()).then(|| mine.iter().all(|r| !is_on(r)));
        }
        if has(Hint::Radios) || has(Hint::Network) { self.s.network = network(); }
        if self.around.is_some() && h != !0 {
            if has(Hint::Radios) { self.around = Some(Instant::now()); } // just switched on: scan now
            else if has(Hint::Network) { self.networks(); }
            if has(Hint::Devices) { self.bt.find_sound(); }
        }
        if (has(Hint::Radios) || has(Hint::Devices)) && h != !0 { self.bt.check(); }
        if h & DEVICES != 0 || has(Hint::Devices) { self.devices(); }
        if has(Hint::Battery) { (self.s.battery, self.s.on_battery_saver) = battery(); }
        if has(Hint::Battery) || has(Hint::PowerMode) { self.s.power_mode = power_mode(); }
        if has(Hint::Brightness) || has(Hint::Displays) { self.s.brightness = self.bright.read(); }
        if has(Hint::Theme) { self.s.dark_mode = dark(); }
        if has(Hint::NightLight) { self.s.night_light = nightlight::read(); }
        if has(Hint::Language) && let Some((_, k)) = watch::layout() { self.s.language = language(k.0 as usize as u32); }
        if has(Hint::Vpn) { self.s.vpns = vpns(); }
    }

    fn find_radios(&mut self) {
        for (r, t) in self.radios.drain(..) { let _ = r.RemoveStateChanged(t); }
        let _ = Radio::RequestAccessAsync().and_then(|o| o.join());
        let Ok(all) = Radio::GetRadiosAsync().and_then(|o| o.join()) else { return };
        for r in all {
            let t = self.tx.clone();
            let token = r.StateChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Msg::Hint(Hint::Radios as u32)); Ok(()) }));
            self.radios.push((r, token.unwrap_or_default()));
        }
    }
    fn of(&self, k: RadioKind) -> impl Iterator<Item = &Radio> { self.radios.iter().map(|(r, _)| r).filter(move |r| r.Kind() == Ok(k)) }
    fn on(&self, k: RadioKind) -> Option<bool> { let mut any = false; let mut on = false; for r in self.of(k) { any = true; on |= is_on(r); } any.then_some(on) }
    fn airplane_radios(&self) -> Vec<&Radio> { AIRPLANE.iter().flat_map(|k| self.of(*k)).collect() }
    fn switch(&self, k: RadioKind, on: bool) {
        for r in self.of(k) {
            let a = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|o| o.join());
            if a != Ok(RadioAccessStatus::Allowed) { crate::note!("control: radio {}: {a:?}", k.0); }
        }
    }
    /// Returns what to read again.
    fn set(&mut self, s: Switch, on: bool) -> u32 {
        match s {
            Switch::Wifi => { self.switch(RadioKind::WiFi, on); Hint::Radios as u32 }
            Switch::Bluetooth => { self.switch(RadioKind::Bluetooth, on); Hint::Radios as u32 }
            Switch::Airplane => {
                let lit: Vec<RadioKind> = AIRPLANE.into_iter().filter(|k| self.on(*k) == Some(true)).collect();
                for (k, v) in airplane_plan(on, &lit, &mut self.before) { self.switch(k, v); }
                Hint::Radios as u32
            }
            Switch::NightLight => { if !nightlight::set(on) { crate::note!("control: night light could not be switched"); } Hint::NightLight as u32 }
            Switch::DarkMode => { set_dark(on); Hint::Theme as u32 }
        }
    }
}

// ---------------------------------------------------------------- radios and network

const AIRPLANE: [RadioKind; 3] = [RadioKind::WiFi, RadioKind::Bluetooth, RadioKind::MobileBroadband];
fn is_on(r: &Radio) -> bool { r.State() == Ok(RadioState::On) }
/// On: every radio that is on goes off, and is remembered. Off: those come back; all of them if we don't know.
fn airplane_plan(on: bool, lit: &[RadioKind], before: &mut Vec<RadioKind>) -> Vec<(RadioKind, bool)> {
    if on { if !lit.is_empty() { *before = lit.to_vec(); } return lit.iter().map(|k| (*k, false)).collect(); }
    let back = std::mem::take(before);
    (if back.is_empty() { AIRPLANE.to_vec() } else { back }).into_iter().map(|k| (k, true)).collect()
}
/// The network we are online through; None when offline.
fn network() -> Option<String> {
    let p = NetworkInformation::GetInternetConnectionProfile().ok()?;
    if p.GetNetworkConnectivityLevel().ok()? == NetworkConnectivityLevel::None { return None; }
    // Windows hides the Wi-Fi name from apps without location access; the profile carries the same name.
    let ssid = p.IsWlanConnectionProfile().unwrap_or(false).then(|| p.WlanConnectionProfileDetails().and_then(|d| d.GetConnectedSsid()).ok()).flatten().map(|s| s.to_string_lossy()).filter(|s| !s.is_empty());
    ssid.or_else(|| p.ProfileName().ok().map(|s| s.to_string_lossy()).filter(|s| !s.is_empty()))
}

// ---------------------------------------------------------------- VPN

fn text(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }
/// The VPN profiles made in Windows' settings, and whether each is connected.
fn vpns() -> Vec<(String, bool)> { unsafe {
    let size = size_of::<RASENTRYNAMEW>() as u32;
    let (mut bytes, mut n) = (size, 0);
    let mut v = vec![RASENTRYNAMEW { dwSize: size, ..Default::default() }];
    let mut r = RasEnumEntriesW(None, None, Some(v.as_mut_ptr()), &mut bytes, &mut n);
    if r == 603 { // ERROR_BUFFER_TOO_SMALL
        v = vec![RASENTRYNAMEW { dwSize: size, ..Default::default() }; bytes.div_ceil(size) as usize];
        r = RasEnumEntriesW(None, None, Some(v.as_mut_ptr()), &mut bytes, &mut n);
    }
    if r != 0 || n == 0 { return vec![]; }
    let up = connected();
    let mut out: Vec<(String, bool)> = vec![];
    for e in v.iter().take(n as usize) { let name = { let b = e.szEntryName; text(&b) }; if !out.iter().any(|(o, _)| *o == name) { let c = up.contains(&name); out.push((name, c)); } }
    out
} }
fn connected() -> Vec<String> { unsafe {
    let size = size_of::<RASCONNW>() as u32;
    let mut v = vec![RASCONNW { dwSize: size, ..Default::default() }; 16];
    let (mut bytes, mut n) = (size * 16, 0);
    if RasEnumConnectionsW(Some(v.as_mut_ptr()), &mut bytes, &mut n) != 0 { return vec![]; }
    v.iter().take(n as usize).filter(|c| {
        let mut s = RASCONNSTATUSW { dwSize: size_of::<RASCONNSTATUSW>() as u32, ..Default::default() };
        RasGetConnectStatusW(c.hrasconn, &mut s) == 0 && { let st = s.rasconnstate; st == RASCS_Connected }
    }).map(|c| { let b = c.szEntryName; text(&b) }).collect()
} }
fn vpn_command(name: &str, connect: bool) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("rasdial.exe");
    c.arg(name).creation_flags(CREATE_NO_WINDOW.0).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    if !connect { c.arg("/disconnect"); }
    c
}

// ---------------------------------------------------------------- power

link!("powrprof.dll" "system" fn PowerGetEffectiveOverlayScheme(id: *mut GUID) -> u32);
link!("powrprof.dll" "system" fn PowerSetActiveOverlayScheme(id: GUID) -> u32);
const SAVER: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const BETTER: GUID = GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f);
const PERFORMANCE: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

fn mode_of(g: &GUID) -> PowerMode { match *g { SAVER => PowerMode::Saver, PERFORMANCE | BETTER => PowerMode::Performance, _ => PowerMode::Balanced } }
fn power_mode() -> Option<PowerMode> { let mut g = GUID::zeroed(); (unsafe { PowerGetEffectiveOverlayScheme(&mut g) } == 0).then(|| mode_of(&g)) }
fn set_power_mode(m: PowerMode) {
    let r = unsafe { PowerSetActiveOverlayScheme(match m { PowerMode::Saver => SAVER, PowerMode::Balanced => GUID::zeroed(), PowerMode::Performance => PERFORMANCE }) };
    if r != 0 { crate::note!("control: power mode: {r}"); }
}
fn battery() -> (Option<(u8, bool)>, bool) {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() { return (None, false); }
    (battery_of(&s), s.SystemStatusFlag == 1)
}
/// "Charging" is "plugged in", as in Atoll: a battery held at 80 % on the cable still wears the bolt.
fn battery_of(s: &SYSTEM_POWER_STATUS) -> Option<(u8, bool)> { (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1)) }

/// Restart, shut down and sleep need this right switched on.
fn shutdown_right() -> Result<()> { unsafe {
    let mut t = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t)?;
    let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
    p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
    let r = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid).and_then(|_| AdjustTokenPrivileges(t, false, Some(&p), 0, None, None));
    let e = GetLastError(); // "not all assigned" comes with success
    let _ = CloseHandle(t);
    r?;
    if e == ERROR_NOT_ALL_ASSIGNED { Err(e.into()) } else { Ok(()) }
} }
fn modern_standby() -> bool { unsafe { let mut c = SYSTEM_POWER_CAPABILITIES::default(); GetPwrCapabilities(&mut c) != 0 && c.AoAc != 0 } }
/// `dry`: everything but the last call. Returns the call that is, or would be, made.
pub fn session(s: Session, dry: bool) -> Result<&'static str> { unsafe {
    let why = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    match s {
        Session::Lock => { if !dry { LockWorkStation()?; } Ok("LockWorkStation") }
        Session::SignOut => { if !dry { ExitWindowsEx(EWX_LOGOFF, why)?; } Ok("ExitWindowsEx(log off)") }
        Session::Restart => { shutdown_right()?; if !dry { ExitWindowsEx(EWX_REBOOT, why)?; } Ok("ExitWindowsEx(reboot)") }
        Session::ShutDown => { shutdown_right()?; if !dry { ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, why)?; } Ok("ExitWindowsEx(power off)") }
        // A modern standby PC sleeps when its screen is switched off; it has no S3 to ask for.
        Session::Sleep if modern_standby() => { if !dry { std::thread::sleep(Duration::from_millis(500)); PostMessageW(Some(GetDesktopWindow()), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2))?; } Ok("screen off, which starts modern standby") }
        Session::Sleep => { shutdown_right()?; if !dry && SetSuspendState(0, 0, 0) == 0 { return Err(Error::from_thread()); } Ok("SetSuspendState(sleep)") }
    }
} }

// ---------------------------------------------------------------- dark mode

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
fn dark() -> bool { unsafe {
    let (mut v, mut n) = (1u32, 4u32);
    RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok() && v == 0
} }
fn set_dark(on: bool) { unsafe {
    let v = !on as u32;
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some(&v as *const _ as _), 4); }
    // Every window hears it one after the other; that may take a while, so not on the worker.
    // Twice: some apps (ZapFast, others on older winit) ask Windows too early on the first and end up in the opposite mode.
    let _ = std::thread::Builder::new().spawn(|| for n in 0..2 {
        if n > 0 { std::thread::sleep(std::time::Duration::from_millis(400)); }
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize), SMTO_ABORTIFHUNG, 200, None);
    });
} }

// ---------------------------------------------------------------- language

/// "EN" for a keyboard layout. The low half of the handle is the language.
fn language(layout: u32) -> String {
    let mut b = [0u16; 16];
    let n = unsafe { GetLocaleInfoW(layout & 0xffff, 0x59, Some(&mut b)) }; // LOCALE_SISO639LANGNAME
    code(&if n > 0 { text(&b) } else { String::new() })
}
/// Two or three letters, capital; "?" when Windows has no code.
fn code(iso: &str) -> String { let c: String = iso.chars().take_while(|c| c.is_ascii_alphabetic()).take(3).collect::<String>().to_uppercase(); if c.is_empty() { "?".into() } else { c } }
fn after<T: PartialEq + Copy>(all: &[T], now: T) -> Option<T> { if all.len() < 2 { return None; } Some(all[all.iter().position(|x| *x == now).map_or(0, |i| (i + 1) % all.len())]) }
fn next_language() { unsafe {
    let Some((h, now)) = watch::layout() else { return };
    let mut v = [HKL::default(); 32];
    let n = GetKeyboardLayoutList(Some(&mut v)).max(0) as usize;
    let Some(next) = after(&v[..n], now) else { return };
    if PostMessageW(Some(h), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(next.0 as isize)).is_err() { crate::note!("control: that window does not take a language change from us"); return; }
    // The app answers when it gets to it.
    for _ in 0..10 { std::thread::sleep(Duration::from_millis(30)); if watch::layout().is_some_and(|(_, k)| k != now) { return; } }
} }

fn launch(what: &str) { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    let r = ShellExecuteW(None, None, &HSTRING::from(what), None, None, SW_SHOWNORMAL);
    if r.0 as isize <= 32 { crate::note!("control: {what} did not open ({})", r.0 as isize); }
    CoUninitialize();
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn codes() {
        assert_eq!((code("en"), code("ar"), code("fil"), code("")), ("EN".into(), "AR".into(), "FIL".into(), "?".into()));
        // Layout handles as Windows gives them: language low, device high.
        assert_eq!((language(0x0409_0409), language(0x0c01_0c01), language(0xf0c0_0401), language(0x0407_0407)), ("EN".into(), "AR".into(), "AR".into(), "DE".into()));
    }
    #[test] fn next_goes_round() { assert_eq!((after(&[1, 2, 3], 3), after(&[1, 2], 1), after(&[1, 2], 9), after(&[1], 1)), (Some(1), Some(2), Some(1), None)); }
    #[test] fn airplane_brings_back_only_what_was_on() {
        let mut b = vec![];
        assert_eq!(airplane_plan(true, &[RadioKind::WiFi], &mut b), [(RadioKind::WiFi, false)]);
        assert_eq!(airplane_plan(true, &[], &mut b), []); // twice does not forget
        assert_eq!(airplane_plan(false, &[], &mut b), [(RadioKind::WiFi, true)]);
        assert_eq!(airplane_plan(false, &[], &mut b).len(), 3);
    }
    #[test] fn modes() { assert_eq!((mode_of(&SAVER), mode_of(&GUID::zeroed()), mode_of(&PERFORMANCE)), (PowerMode::Saver, PowerMode::Balanced, PowerMode::Performance)); }
    #[test] fn batteries() {
        let s = |f, p, a| SYSTEM_POWER_STATUS { BatteryFlag: f, BatteryLifePercent: p, ACLineStatus: a, ..Default::default() };
        assert_eq!((battery_of(&s(8, 55, 1)), battery_of(&s(1, 90, 0)), battery_of(&s(128, 255, 1)), battery_of(&s(255, 255, 255))), (Some((55, true)), Some((90, false)), None, None));
    }
}
