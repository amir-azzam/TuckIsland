//! Notices a call and offers Mute, Deafen and Open, with Windows' documented sound functions only. Nothing is read
//! from the microphone: only how loud it is. At rest the thread sleeps until Windows says a sound session changed.
pub mod rules;

use crate::sys::helpers::{self, log_once};
use rules::{Config, Seen, Tracker, Undo};
use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::*}, mpsc}, time::{Duration, Instant}};
use windows::{core::*, Win32::{
    Foundation::{HWND, LPARAM, PROPERTYKEY},
    Media::Audio::{Endpoints::*, *},
    System::Com::*,
    UI::WindowsAndMessaging::*,
}};
use windows_core::implement;

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The program's exe in small letters; its full path (for the icon); the name shown.
    pub exe: String, pub path: String, pub name: String,
    pub since: Instant,
    /// Read back from Windows: the microphone the call uses. `None`: it could not be read.
    pub mic_muted: Option<bool>,
    pub deafened: bool,
    pub browser: bool,
}

enum Msg { News, Devices, Mute(bool), Deafen(bool), Open, Listen, Configure(Config), Quit }

pub struct Calls { tx: mpsc::Sender<Msg>, level: Arc<AtomicU32>, listening: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>> }

impl Calls {
    /// `dir`: where the note of what was muted is kept. `tell` comes from the service's thread, on changes only.
    pub fn start(mut cfg: Config, dir: PathBuf, tell: impl Fn(Option<State>) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let (level, listening) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (post, l, on) = (tx.clone(), level.clone(), listening.clone());
        let thread = crate::keep::keep("tuck-call", move || unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            Service::new(&mut cfg, dir.join("call-undo.json"), post.clone(), &l, &on, &tell).run(&rx);
            if com { CoUninitialize(); }
        });
        Self { tx, level, listening, thread }
    }
    pub fn mute(&self, on: bool) { let _ = self.tx.send(Msg::Mute(on)); }
    pub fn deafen(&self, on: bool) { let _ = self.tx.send(Msg::Deafen(on)); }
    /// Brings the call's window forward. Call it from the click, while Tuck may still give focus away.
    pub fn open(&self) { let _ = self.tx.send(Msg::Open); }
    /// Measure the microphone's level only while the panel shows it.
    pub fn listen(&self, on: bool) { if self.listening.swap(on, AcqRel) != on { let _ = self.tx.send(Msg::Listen); } }
    /// 0..1, his own microphone.
    pub fn level(&self) -> f32 { f32::from_bits(self.level.load(Relaxed)) }
    pub fn configure(&self, cfg: Config) { let _ = self.tx.send(Msg::Configure(cfg)); }
}
/// Waits until what was muted is given back.
impl Drop for Calls {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

// ---- Windows' callbacks: they only post

#[implement(IMMNotificationClient)]
struct OnDevices(mpsc::Sender<Msg>);
impl IMMNotificationClient_Impl for OnDevices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { let _ = self.0.send(Msg::Devices); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { let _ = self.0.send(Msg::Devices); Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { let _ = self.0.send(Msg::Devices); Ok(()) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}
#[implement(IAudioEndpointVolumeCallback)]
struct OnMicVolume(mpsc::Sender<Msg>);
impl IAudioEndpointVolumeCallback_Impl for OnMicVolume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> { let _ = self.0.send(Msg::News); Ok(()) }
}
#[implement(IAudioSessionNotification)]
struct OnNewSession(mpsc::Sender<Msg>);
impl IAudioSessionNotification_Impl for OnNewSession_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> { let _ = self.0.send(Msg::News); Ok(()) }
}
#[implement(IAudioSessionEvents)]
struct OnSession(mpsc::Sender<Msg>);
impl IAudioSessionEvents_Impl for OnSession_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> { let _ = self.0.send(Msg::News); Ok(()) }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> { let _ = self.0.send(Msg::News); Ok(()) }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> { let _ = self.0.send(Msg::News); Ok(()) }
}

// ---- what is held open; each unregisters when dropped

struct Session { exe: String, path: String, control: IAudioSessionControl, volume: ISimpleAudioVolume, callback: IAudioSessionEvents }
impl Session {
    fn active(&self) -> bool { unsafe { self.control.GetState() }.ok() == Some(AudioSessionStateActive) }
    fn alive(&self) -> bool { unsafe { self.control.GetState() }.is_ok_and(|s| s != AudioSessionStateExpired) }
}
impl Drop for Session { fn drop(&mut self) { unsafe { let _ = self.control.UnregisterAudioSessionNotification(&self.callback); } } }

struct Mic { volume: IAudioEndpointVolume, callback: IAudioEndpointVolumeCallback, meter: Option<IAudioMeterInformation> }
impl Drop for Mic { fn drop(&mut self) { unsafe { let _ = self.volume.UnregisterControlChangeNotify(&self.callback); } } }

/// One sound device, in or out.
struct End { id: String, manager: IAudioSessionManager2, callback: IAudioSessionNotification, sessions: Vec<Session>, mic: Option<Mic> }
impl Drop for End { fn drop(&mut self) { self.sessions.clear(); unsafe { let _ = self.manager.UnregisterSessionNotification(&self.callback); } } }
impl End {
    fn open(d: &IMMDevice, capture: bool, post: &mpsc::Sender<Msg>) -> Result<Self> { unsafe {
        let p = d.GetId()?;
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        let manager: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let callback: IAudioSessionNotification = OnNewSession(post.clone()).into();
        manager.RegisterSessionNotification(&callback)?;
        let mic = if capture {
            let volume: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback = OnMicVolume(post.clone()).into();
            volume.RegisterControlChangeNotify(&callback)?;
            Some(Mic { volume, callback, meter: d.Activate(CLSCTX_ALL, None).ok() })
        } else { None };
        Ok(Self { id, manager, callback, sessions: vec![], mic })
    } }
    /// Only the listed programs' sessions are kept and heard from. Asking is also what makes Windows tell of new ones.
    fn scan(&mut self, cfg: &Config, post: &mpsc::Sender<Msg>) { unsafe {
        self.sessions.clear();
        let Ok(all) = self.manager.GetSessionEnumerator() else { return };
        let mut tree = None;
        for i in 0..all.GetCount().unwrap_or(0) {
            let Ok(control) = all.GetSession(i) else { continue };
            let Ok(c2) = control.cast::<IAudioSessionControl2>() else { continue };
            let Ok(pid) = c2.GetProcessId() else { continue };
            if pid == 0 || pid == std::process::id() || control.GetState().ok() == Some(AudioSessionStateExpired) { continue }
            let Some(mut path) = helpers::path_of(pid) else { continue };
            // apps made of a web page (new Teams, WhatsApp) sound through Edge's browser part
            if helpers::file_name(&path).eq_ignore_ascii_case(helpers::WEB_PART) {
                let Some(p) = helpers::web_host(pid, tree.get_or_insert_with(helpers::family_tree)).and_then(helpers::path_of) else { continue };
                path = p;
            }
            let exe = helpers::file_name(&path).to_lowercase();
            if cfg.find(&exe).is_none() { continue }
            let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
            let callback: IAudioSessionEvents = OnSession(post.clone()).into();
            if control.RegisterAudioSessionNotification(&callback).is_err() { continue }
            self.sessions.push(Session { exe, path, control, volume, callback });
        }
    } }
}

struct Devices { list: IMMDeviceEnumerator, callback: IMMNotificationClient }
impl Drop for Devices { fn drop(&mut self) { unsafe { let _ = self.list.UnregisterEndpointNotificationCallback(&self.callback); } } }

struct Call { state: State, want_mute: bool, /** microphones the mute already covers */ covered: Vec<String> }

struct Service<'a> {
    cfg: &'a mut Config, note: PathBuf, undo: Undo, post: mpsc::Sender<Msg>,
    level: &'a AtomicU32, listening: &'a AtomicBool, tell: &'a dyn Fn(Option<State>),
    // order matters: the devices' things are let go before the list of devices
    ends: Vec<End>, devices: Option<Devices>,
    tracker: Tracker, call: Option<Call>, sent: Option<State>, epoch: Instant,
}

impl<'a> Service<'a> {
    fn new(cfg: &'a mut Config, note: PathBuf, post: mpsc::Sender<Msg>, level: &'a AtomicU32, listening: &'a AtomicBool, tell: &'a dyn Fn(Option<State>)) -> Self {
        let undo = crate::sys::mics::read(&note);
        Self { cfg, note, undo, post, level, listening, tell, ends: vec![], devices: None, tracker: Tracker::default(), call: None, sent: None, epoch: Instant::now() }
    }

    fn run(mut self, rx: &mpsc::Receiver<Msg>) {
        self.open_devices();
        // a run that ended without giving back: now
        self.return_mics();
        self.look();
        let mut looked = Instant::now();
        loop {
            let now = self.now();
            let meter = self.call.is_some() && self.listening.load(Acquire);
            // the 5 s look in a call is for a program that dies without a word
            let wait = if meter { Some(Duration::from_millis(100)) }
                else { self.tracker.due(now, self.cfg).map(|t| Duration::from_secs_f64((t - now).max(0.0) + 0.01)).or(self.call.is_some().then_some(Duration::from_secs(5))) };
            let msg = match wait { Some(w) => rx.recv_timeout(w), None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
            match msg {
                Ok(Msg::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => { self.give_back(); return }
                Ok(Msg::Devices) => { self.open_devices(); if self.call.is_none() { self.return_mics(); } self.look(); }
                Ok(Msg::News) => { self.scan(); self.look(); }
                Ok(Msg::Mute(on)) => { self.mute(on); self.look(); }
                Ok(Msg::Deafen(on)) => { self.deafen(on); self.look(); }
                Ok(Msg::Open) => self.open_window(),
                Ok(Msg::Configure(c)) => { *self.cfg = c; self.scan(); self.look(); }
                Ok(Msg::Listen) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => if !meter || looked.elapsed() >= Duration::from_secs(5) || self.tracker.due(now, self.cfg).is_some_and(|t| t <= self.now()) { looked = Instant::now(); self.scan(); self.look(); },
            }
            self.measure();
        }
    }

    fn now(&self) -> f64 { self.epoch.elapsed().as_secs_f64() }
    fn save(&self) {
        crate::sys::mics::write(&self.note, &self.undo);
    }

    fn open_devices(&mut self) {
        self.ends.clear();
        if self.devices.is_none() {
            let got = (|| unsafe {
                let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let callback: IMMNotificationClient = OnDevices(self.post.clone()).into();
                list.RegisterEndpointNotificationCallback(&callback)?;
                Ok::<_, Error>(Devices { list, callback })
            })();
            match got { Ok(d) => self.devices = Some(d), Err(e) => log_once("call: devices", &e) }
        }
        let Some(d) = &self.devices else { return };
        for capture in [true, false] {
            let Ok(all) = (unsafe { d.list.EnumAudioEndpoints(if capture { eCapture } else { eRender }, DEVICE_STATE_ACTIVE) }) else { continue };
            for i in 0..unsafe { all.GetCount() }.unwrap_or(0) {
                match unsafe { all.Item(i) }.and_then(|d| End::open(&d, capture, &self.post)) { Ok(e) => self.ends.push(e), Err(e) => log_once("call: a device", &e) }
            }
        }
        self.scan();
    }
    fn scan(&mut self) { for e in &mut self.ends { e.scan(self.cfg, &self.post); } }

    fn sessions(&self, capture: bool) -> impl Iterator<Item = &Session> {
        self.ends.iter().filter(move |e| e.mic.is_some() == capture).flat_map(|e| &e.sessions)
    }
    fn seen(&self) -> Vec<Seen> {
        let mut out: Vec<Seen> = vec![];
        for capture in [true, false] {
            for s in self.sessions(capture).filter(|s| s.active()) {
                let n = out.iter().position(|o| o.exe == s.exe).unwrap_or_else(|| { out.push(Seen { exe: s.exe.clone(), mic: false, sound: false }); out.len() - 1 });
                if capture { out[n].mic = true } else { out[n].sound = true }
            }
        }
        out
    }
    /// The microphones the call's program holds.
    fn mics(&self, exe: &str) -> impl Iterator<Item = (&String, &Mic)> {
        self.ends.iter().filter(move |e| e.sessions.iter().any(|s| s.exe == exe && s.alive())).filter_map(|e| Some((&e.id, e.mic.as_ref()?)))
    }

    fn look(&mut self) {
        let (seen, now) = (self.seen(), self.now());
        let got = self.tracker.step(&seen, now, self.cfg).map(|(e, t)| (e.to_string(), t));
        if got.as_ref().map(|g| &g.0) != self.call.as_ref().map(|c| &c.state.exe) {
            if self.call.is_some() { self.give_back(); }
            self.call = got.and_then(|(exe, since)| {
                let p = self.cfg.find(&exe)?;
                let path = self.sessions(true).find(|s| s.exe == exe)?.path.clone();
                let state = State { name: p.name.clone(), browser: p.browser, since: self.epoch + Duration::from_secs_f64(since), path, exe, mic_muted: None, deafened: false };
                Some(Call { state, want_mute: false, covered: vec![] })
            });
        }
        self.settle();
        let state = self.call.as_ref().map(|c| c.state.clone());
        if state != self.sent { self.sent = state.clone(); (self.tell)(state); }
    }

    /// Makes the call's devices and sessions what was asked, then reads back what Windows says.
    fn settle(&mut self) {
        let Some(mut call) = self.call.take() else { self.return_sounds(); return };
        let mics: Vec<(String, IAudioEndpointVolume)> = self.mics(&call.state.exe).map(|(id, m)| (id.clone(), m.volume.clone())).collect();
        let muted = |v: &IAudioEndpointVolume| unsafe { v.GetMute() }.ok().map(|m| m.as_bool());
        if call.want_mute {
            // unmuted by a key or another program: his word, not ours
            if mics.iter().any(|(id, v)| call.covered.contains(id) && muted(v) == Some(false)) {
                call.want_mute = false;
                self.undo.mics.retain(|m| !call.covered.contains(m));
                call.covered.clear();
                self.save();
            } else {
                for (id, v) in &mics { if !call.covered.contains(id) { self.mute_one(id, v); call.covered.push(id.clone()); } }
            }
        }
        call.state.mic_muted = mics.iter().map(|m| muted(&m.1)).collect::<Option<Vec<_>>>().filter(|m| !m.is_empty()).map(|m| m.iter().all(|m| *m));
        if call.state.deafened {
            for s in self.sessions(false).filter(|s| s.exe == call.state.exe) { unsafe { if s.volume.GetMute().is_ok_and(|m| !m.as_bool()) { let _ = s.volume.SetMute(true, &GUID::zeroed()); } } }
        }
        if call.state.browser && self.cfg.find(&call.state.exe).is_some_and(|p| p.name == call.state.name) {
            if let Some(label) = windows_of(&call.state.exe).into_iter().find_map(|w| w.1) { call.state.name = label.into(); }
        }
        self.call = Some(call);
        self.return_sounds();
    }

    fn mute_one(&mut self, id: &str, v: &IAudioEndpointVolume) {
        if unsafe { v.GetMute() }.is_ok_and(|m| m.as_bool()) { return }   // was muted already: not ours to undo
        if !self.undo.mics.iter().any(|m| m == id) { self.undo.mics.push(id.into()); self.save(); }
        if let Err(e) = unsafe { v.SetMute(true, &GUID::zeroed()) } { log_once("call: mute", &e); }
    }
    fn mute(&mut self, on: bool) {
        let Some(mut call) = self.call.take() else { return };
        call.want_mute = on;
        call.covered.clear();
        if !on {
            // his click: unmuted, whoever muted it
            for (_, m) in self.mics(&call.state.exe) { unsafe { let _ = m.volume.SetMute(false, &GUID::zeroed()); } }
            self.return_mics();
        }
        self.call = Some(call);
    }
    fn deafen(&mut self, on: bool) {
        let Some(exe) = self.call.as_mut().map(|c| { c.state.deafened = on; c.state.exe.clone() }) else { return };
        let noted = self.undo.sounds.contains(&exe);
        if on {
            // what he had muted himself stays muted afterwards
            let heard = self.sessions(false).any(|s| s.exe == exe && unsafe { s.volume.GetMute() }.is_ok_and(|m| !m.as_bool()));
            if !noted && heard { self.undo.sounds.push(exe); self.save(); }
        } else {
            if !noted { self.undo.sounds.push(exe); }   // his click: heard again, whoever muted it
            self.return_sounds();
        }
    }

    /// Gives back every microphone noted. One that is unplugged stays noted for the next start.
    fn return_mics(&mut self) {
        if self.undo.mics.is_empty() { return }
        let ends = &self.ends;
        self.undo.mics.retain(|id| !ends.iter().filter(|e| &e.id == id).filter_map(|e| e.mic.as_ref())
            .any(|m| unsafe { m.volume.SetMute(false, &GUID::zeroed()) }.is_ok()));
        self.save();
    }
    /// A program's mute is remembered by Windows: kept noted until one of its live sessions could be given back.
    fn return_sounds(&mut self) {
        if self.undo.sounds.is_empty() { return }
        let deaf = self.call.as_ref().filter(|c| c.state.deafened).map(|c| c.state.exe.clone());
        let mut left = self.undo.sounds.clone();
        left.retain(|exe| {
            if deaf.as_ref() == Some(exe) { return true }
            let mut done = false;
            for s in self.sessions(false).filter(|s| &s.exe == exe && s.alive()) { done |= unsafe { s.volume.SetMute(false, &GUID::zeroed()) }.is_ok(); }
            !done
        });
        if left != self.undo.sounds { self.undo.sounds = left; self.save(); }
    }
    /// The call is over or Tuck closes: nothing stays muted because of us.
    fn give_back(&mut self) {
        self.call = None;
        self.level.store(0, Relaxed);
        self.return_mics();
        self.return_sounds();
    }

    fn measure(&self) {
        let v = match &self.call {
            Some(c) if self.listening.load(Acquire) && c.state.mic_muted != Some(true) => self.mics(&c.state.exe)
                .filter_map(|(_, m)| unsafe { m.meter.as_ref()?.GetPeakValue() }.ok()).fold(0.0, f32::max),
            _ => 0.0,
        };
        self.level.store(v.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    fn open_window(&self) {
        let Some(c) = &self.call else { return };
        let all = windows_of(&c.state.exe);
        let Some(w) = all.iter().find(|w| w.1 == Some(c.state.name.as_str())).or(all.first()) else { return };
        unsafe {
            if IsIconic(w.0).as_bool() { let _ = ShowWindowAsync(w.0, SW_RESTORE); }
            let _ = SetForegroundWindow(w.0);
        }
    }
}

/// The program's visible top windows, front first, each with the web call its title shows. Titles go no further.
fn windows_of(exe: &str) -> Vec<(HWND, Option<&'static str>)> {
    unsafe extern "system" fn each(w: HWND, out: LPARAM) -> BOOL { unsafe {
        (*(out.0 as *mut Vec<HWND>)).push(w);
        true.into()
    } }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let pids: Vec<u32> = helpers::processes().into_iter().filter(|p| p.1.eq_ignore_ascii_case(exe)).map(|p| p.0).collect();
    all.into_iter().filter_map(|w| unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if !pids.contains(&pid) || !IsWindowVisible(w).as_bool() || GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid()) || GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 { return None }
        let mut b = [0u16; 512];
        let n = GetWindowTextW(w, &mut b);
        (n > 0).then(|| (w, rules::web_call(&String::from_utf16_lossy(&b[..n as usize]))))
    }).collect()
}
