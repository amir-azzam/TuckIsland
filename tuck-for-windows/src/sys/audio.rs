//! Speakers, volume per app, sound outputs, and the live wave.
//! Device handling, output switching and privacy reading translated from Atoll (MIT), see THIRD-PARTY-NOTICES.md.
use crate::{bus::{Bus, Event}, core::{beat, voice::{self, Gate}}, sys::helpers::{self, Handle, log_once}};
use std::{collections::{HashMap, VecDeque}, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::*}, mpsc}, time::{Duration, Instant}};
use windows::{core::{*, implement, interface}, Win32::{
    Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName},
    Foundation::{PROPERTYKEY, WAIT_OBJECT_0},
    Media::Audio::{Endpoints::*, *},
    System::{Com::*, Registry::*, Threading::*},
}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App { pub id: String, pub name: String, pub volume: f32, pub muted: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output { pub id: String, pub name: String, pub current: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub volume: f32, pub muted: bool, pub apps: Vec<App>, pub outputs: Vec<Output>,
    pub mic_muted: Option<bool>, /** programs using the microphone / camera now */ pub mic_in_use: Vec<String>, pub camera_in_use: Vec<String>,
    /// A messaging app plays a voice note (or a video) now: `core::voice` says when that begins and ends.
    pub voice: Option<Voice>,
}
/// `id`: the app's exe name in small letters, "zapfast.exe".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice { pub id: String, pub name: String }
/// Bars 0..1 (bass left) and the bass hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wave { pub bars: [f32; 4], pub bass: f32 }
pub struct Audio { post: Post, ear: Arc<Ear> }

impl Audio {
    /// Sends `Event::Audio` when something changes (Windows' own callbacks, not a poll, where they exist).
    /// No outputs in the state: this computer has nothing to play through now.
    pub fn start(bus: Bus) -> Self { Self::start_also(bus, None) }
    /// For tests: this exe name counts as a messaging app too.
    #[doc(hidden)]
    pub fn start_also(bus: Bus, messenger: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        let post = Post { tx, wake: Arc::new(event()) };
        let ear = Arc::new(Ear { on: AtomicBool::new(false), quit: AtomicBool::new(false), device: AtomicU32::new(0), wake: event(), out: Default::default() });
        let (p, e) = (post.clone(), ear.clone());
        let mut again = false;
        crate::keep::keep("tuck-audio", move || with_com(|| { if std::mem::replace(&mut again, true) { while let Ok(m) = rx.try_recv() { if matches!(m, Msg::Quit) { return; } } } let mut s = Service::new(bus.clone(), p.clone(), e.clone()); s.also = messenger.clone(); s.run(&rx) }));
        let e = ear.clone();
        crate::keep::keep("tuck-wave", move || with_com(|| hear(&e)));
        Self { post, ear }
    }
    /// For the live test.
    #[doc(hidden)]
    pub fn break_down(&self) { self.post.send(Msg::Break); }
    pub fn set_volume(&self, v: f32) { self.post.send(Msg::SetVolume(v)); }
    pub fn set_muted(&self, m: bool) { self.post.send(Msg::SetMuted(m)); }
    pub fn set_app_volume(&self, id: &str, volume: f32) { self.post.send(Msg::SetAppVolume(id.into(), volume)); }
    pub fn set_app_muted(&self, id: &str, muted: bool) { self.post.send(Msg::SetAppMuted(id.into(), muted)); }
    pub fn set_output(&self, id: &str) { self.post.send(Msg::SetOutput(id.into())); }
    pub fn set_mic_muted(&self, m: bool) { self.post.send(Msg::SetMicMuted(m)); }
    /// Capture the sound playing only while asked to; stops costing anything when off.
    pub fn listen(&self, on: bool) { if self.ear.on.swap(on, AcqRel) != on { signal(&self.ear.wake); } }
    /// Cheap, called every frame while listening.
    pub fn wave(&self) -> Wave {
        let v: [f32; 5] = std::array::from_fn(|i| f32::from_bits(self.ear.out[i].load(Relaxed)));
        Wave { bars: [v[0], v[1], v[2], v[3]], bass: v[4] }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.post.send(Msg::Quit);
        self.ear.quit.store(true, Release);
        signal(&self.ear.wake);
    }
}

fn with_com(f: impl FnOnce()) { unsafe {
    let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
    f();
    if ok { CoUninitialize(); }
} }
/// An auto-reset event. If Windows gives none, waits on it fail and the services end quietly.
fn event() -> Handle { Handle(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default()) }
fn signal(h: &Handle) { unsafe { let _ = SetEvent(h.0); } }
fn level(v: f32) -> f32 { if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } }

// ---- messages and Windows' callbacks: they only post, all work happens on the service's thread

enum Msg { Volume, Sessions, Devices, SetVolume(f32), SetMuted(bool), SetAppVolume(String, f32), SetAppMuted(String, bool), SetOutput(String), SetMicMuted(bool), Break, Quit }
#[derive(Clone)]
struct Post { tx: mpsc::Sender<Msg>, wake: Arc<Handle> }
impl Post { fn send(&self, m: Msg) { if self.tx.send(m).is_ok() { signal(&self.wake); } } }

#[implement(IMMNotificationClient)]
struct OnDevices(Post);
impl IMMNotificationClient_Impl for OnDevices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { self.0.send(Msg::Devices); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { self.0.send(Msg::Devices); Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { self.0.send(Msg::Devices); Ok(()) }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> { self.0.send(Msg::Devices); Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, k: &PROPERTYKEY) -> Result<()> {
        if *k == PKEY_Device_DeviceDesc || *k == PKEY_Device_FriendlyName { self.0.send(Msg::Devices); }   // renamed
        Ok(())
    }
}
#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume(Post);
impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> { self.0.send(Msg::Volume); Ok(()) }
}
#[implement(IAudioSessionNotification)]
struct OnNewSession(Post);
impl IAudioSessionNotification_Impl for OnNewSession_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> { self.0.send(Msg::Sessions); Ok(()) }
}
#[implement(IAudioSessionEvents)]
struct OnSession(Post);
impl IAudioSessionEvents_Impl for OnSession_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> { self.0.send(Msg::Volume); Ok(()) }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> { Ok(()) }
    fn OnStateChanged(&self, s: AudioSessionState) -> Result<()> { self.0.send(if s == AudioSessionStateExpired { Msg::Sessions } else { Msg::Volume }); Ok(()) }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> { self.0.send(Msg::Sessions); Ok(()) }
}

/// How Windows' own sound settings set the default device: not in the SDK, the same since Windows 7.
/// Only the last method is called; the ones before it hold their places.
#[interface("F8679F50-850A-41CF-9C72-430F290290C8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// ---- what is held open. Each unregisters its callback when dropped: Windows keeps the object alive otherwise

struct Endpoint { id: String, volume: IAudioEndpointVolume, callback: IAudioEndpointVolumeCallback }
impl Endpoint {
    fn open(d: &IMMDevice, post: &Post) -> Result<Self> { unsafe {
        let volume: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
        let callback: IAudioEndpointVolumeCallback = OnVolume(post.clone()).into();
        volume.RegisterControlChangeNotify(&callback)?;
        Ok(Self { id: id_of(d)?, volume, callback })
    } }
}
impl Drop for Endpoint { fn drop(&mut self) { unsafe { let _ = self.volume.UnregisterControlChangeNotify(&self.callback); } } }

struct Session { exe: String, name: String, control: IAudioSessionControl, volume: ISimpleAudioVolume, callback: IAudioSessionEvents, talker: Option<Talker> }
/// What a messaging app's sound needs besides. `marks`: the names Windows may write its microphone use under.
struct Talker { id: String, name: String, marks: Vec<String>, meter: IAudioMeterInformation }
impl Drop for Session { fn drop(&mut self) { unsafe { let _ = self.control.UnregisterAudioSessionNotification(&self.callback); } } }

struct Sessions { list: Vec<Session>, manager: IAudioSessionManager2, callback: IAudioSessionNotification }
impl Sessions {
    fn open(d: &IMMDevice, post: &Post) -> Result<Self> { unsafe {
        let manager: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let callback: IAudioSessionNotification = OnNewSession(post.clone()).into();
        manager.RegisterSessionNotification(&callback)?;
        Ok(Self { list: vec![], manager, callback })
    } }
    /// Also what makes Windows start telling of new sessions.
    fn scan(&mut self, post: &Post, names: &mut HashMap<String, String>, also: Option<&str>) -> Result<()> { unsafe {
        self.list.clear();
        let mut tree = None;
        let all = self.manager.GetSessionEnumerator()?;
        for i in 0..all.GetCount()? {
            let Ok(control) = all.GetSession(i) else { continue };
            if let Some(s) = Self::one(control, post, names, also, &mut tree) { self.list.push(s); }
        }
        Ok(())
    } }
    fn one(control: IAudioSessionControl, post: &Post, names: &mut HashMap<String, String>, also: Option<&str>, tree: &mut Option<Vec<(u32, u32, String)>>) -> Option<Session> { unsafe {
        let c2: IAudioSessionControl2 = control.cast().ok()?;
        if c2.IsSystemSoundsSession() == HRESULT(0) || control.GetState().ok()? == AudioSessionStateExpired { return None }
        let pid = c2.GetProcessId().ok()?;
        if pid == 0 || pid == std::process::id() { return None }
        let path = helpers::path_of(pid)?;
        if names.len() > 200 { names.clear(); }
        let name = names.entry(path.clone()).or_insert_with(|| helpers::program_name(&path)).clone();
        let exe = helpers::file_name(&path).to_lowercase();
        let talker = Self::talker(&control, pid, &exe, &name, also, tree);
        let volume = control.cast().ok()?;
        let callback: IAudioSessionEvents = OnSession(post.clone()).into();
        control.RegisterAudioSessionNotification(&callback).ok()?;
        Some(Session { exe, name, control, volume, callback, talker })
    } }
    fn talker(control: &IAudioSessionControl, pid: u32, exe: &str, name: &str, also: Option<&str>, tree: &mut Option<Vec<(u32, u32, String)>>) -> Option<Talker> {
        let (mut pid, mut id, mut name, mut marks) = (pid, exe.to_string(), name.to_string(), vec![exe.to_string()]);
        if exe == helpers::WEB_PART {
            pid = helpers::web_host(pid, tree.get_or_insert_with(helpers::family_tree))?;
            let path = helpers::path_of(pid)?;
            (id, name) = (helpers::file_name(&path).to_lowercase(), helpers::program_name(&path));
            marks.push(id.clone());
        }
        if !voice::is_messenger(&id) && also != Some(id.as_str()) { return None }
        marks.extend(helpers::family_of(pid).map(|f| f.to_lowercase()));
        Some(Talker { name: name.trim_end_matches(".Root").into(), id, marks, meter: control.cast().ok()? })
    }
}
impl Drop for Sessions { fn drop(&mut self) { self.list.clear(); unsafe { let _ = self.manager.UnregisterSessionNotification(&self.callback); } } }

struct Devices { list: IMMDeviceEnumerator, callback: IMMNotificationClient }
impl Devices {
    fn open(post: &Post) -> Result<Self> { unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let callback: IMMNotificationClient = OnDevices(post.clone()).into();
        list.RegisterEndpointNotificationCallback(&callback)?;
        Ok(Self { list, callback })
    } }
    fn default(&self, flow: EDataFlow, role: ERole) -> Option<IMMDevice> { unsafe { self.list.GetDefaultAudioEndpoint(flow, role).ok() } }
}
impl Drop for Devices { fn drop(&mut self) { unsafe { let _ = self.list.UnregisterEndpointNotificationCallback(&self.callback); } } }

unsafe fn take(p: PWSTR) -> String { unsafe { let s = if p.is_null() { String::new() } else { p.to_string().unwrap_or_default() }; CoTaskMemFree(Some(p.0 as _)); s } }
fn id_of(d: &IMMDevice) -> Result<String> { unsafe { Ok(take(d.GetId()?)) } }

// ---- the service

struct Service {
    bus: Bus, post: Post, ear: Arc<Ear>, sent: Option<State>, now: State, names: HashMap<String, String>,
    // order matters: sessions and endpoints are let go before the list of devices
    /** our button muted the microphone */ noted: bool,
    sessions: Option<Sessions>, speaker: Option<Endpoint>, mic: Option<Endpoint>, devices: Option<Devices>,
    privacy: Privacy, retry: bool,
    /// Who uses the microphone, as `Talker::marks` spells it; messaging apps being listened to; the next look at them.
    talking: Vec<String>, gates: Vec<(Voice, Gate)>, look_at: Option<Instant>, epoch: Instant, also: Option<String>,
}

impl Service {
    fn new(bus: Bus, post: Post, ear: Arc<Ear>) -> Self {
        Self { noted: false, bus, post, ear, sent: None, now: State::default(), names: HashMap::new(), sessions: None, speaker: None, mic: None, devices: None, privacy: Privacy::open(), retry: false,
            talking: vec![], gates: vec![], look_at: None, epoch: Instant::now(), also: None }
    }

    fn run(mut self, rx: &mpsc::Receiver<Msg>) {
        self.open();
        self.read_privacy();
        self.look();
        self.tell();
        let mut ticked = Instant::now();
        loop {
            let hot = !self.now.mic_in_use.is_empty() || !self.now.camera_in_use.is_empty();
            // callbacks bring everything; the clock is for what has none (a program that dies while recording never says
            // so, a restarted sound service forgets its callbacks)
            let wait = if self.retry || hot { 5_000 } else { 60_000 };
            let due = ticked + Duration::from_millis(wait);
            let until = self.look_at.map_or(due, |l| l.min(due)).saturating_duration_since(Instant::now());
            let r = unsafe { WaitForMultipleObjects(&[self.post.wake.0, self.privacy.changed.0], false, until.as_millis() as u32 + 1) };
            if r.0 > WAIT_OBJECT_0.0 + 1 && r != windows::Win32::Foundation::WAIT_TIMEOUT { return }
            let tick = Instant::now() >= due;
            if tick { ticked = Instant::now(); }
            let (mut devices, mut sessions, mut volume) = (tick && self.stale(), false, tick);
            let mut settled = false;
            loop {
                match rx.try_recv() {
                    Ok(Msg::Quit) | Err(mpsc::TryRecvError::Disconnected) => return,
                    Ok(Msg::Break) => panic!("asked to"),
                    Ok(Msg::Devices) => devices = true,
                    Ok(Msg::Sessions) => sessions = true,
                    Ok(Msg::Volume) => volume = true,
                    Ok(m) => { volume = true; self.obey(m); }
                    // plugging a headphone in is a burst of news, a dragged slider too: taken together
                    Err(_) if !settled && (devices || sessions || volume) => { settled = true; std::thread::sleep(Duration::from_millis(if devices { 120 } else if sessions { 40 } else { 8 })); }
                    Err(_) => break,
                }
            }
            if devices { self.open(); }
            else if sessions { self.scan(); self.read(); }
            else if volume { self.read(); }
            if r.0 == WAIT_OBJECT_0.0 + 1 { std::thread::sleep(Duration::from_millis(30)); self.privacy.watch(); }
            if tick || r.0 == WAIT_OBJECT_0.0 + 1 { self.read_privacy(); }
            // while nothing is looked at, any news may be a messaging app's stream opening
            if self.look_at.is_none_or(|l| Instant::now() >= l) { self.look(); }
            self.tell();
        }
    }

    fn read_privacy(&mut self) { (self.now.mic_in_use, self.now.camera_in_use, self.talking) = self.privacy.read(); }

    /// The sound levels of messaging apps whose stream is open; without one, no further look is planned.
    fn look(&mut self) {
        let now = self.epoch.elapsed().as_secs_f64();
        let mut open: Vec<(&Talker, bool)> = vec![];   // and whether it sounds
        for s in self.sessions.iter().flat_map(|s| &s.list) {
            let Some(t) = &s.talker else { continue };
            if unsafe { s.control.GetState() }.ok() != Some(AudioSessionStateActive) { continue }
            let sound = unsafe { t.meter.GetPeakValue() }.is_ok_and(|p| p > voice::HEARD);
            match open.iter_mut().find(|o| o.0.id == t.id) { Some(o) => o.1 |= sound, None => open.push((t, sound)) }
        }
        for (t, _) in &open {
            if !self.gates.iter().any(|g| g.0.id == t.id) { self.gates.push((Voice { id: t.id.clone(), name: t.name.clone() }, Gate::default())); }
        }
        for (v, g) in &mut self.gates {
            let o = open.iter().find(|o| o.0.id == v.id);
            g.look(o.is_some_and(|o| o.1), o.is_some_and(|o| o.0.marks.iter().any(|m| self.talking.contains(m))), now);
        }
        self.gates.retain(|(v, g)| !g.at_rest(now) || open.iter().any(|o| o.0.id == v.id));
        self.now.voice = speaking(&self.gates, self.now.voice.as_ref());
        // a call is no voice note: while the microphone is in use a look now and then will do
        let call = !open.is_empty() && open.iter().all(|o| o.0.marks.iter().any(|m| self.talking.contains(m)));
        self.look_at = (!self.gates.is_empty()).then(|| Instant::now() + if call { LOOK * 10 } else { LOOK });
    }

    /// Something no callback told of: another default device, or one that no longer answers.
    fn stale(&self) -> bool {
        let Some(d) = &self.devices else { return true };
        let speaker = d.default(eRender, eMultimedia).and_then(|d| id_of(&d).ok());
        let mic = d.default(eCapture, eCommunications).and_then(|d| id_of(&d).ok());
        self.retry || speaker.as_ref() != self.speaker.as_ref().map(|e| &e.id) || mic.as_ref() != self.mic.as_ref().map(|e| &e.id)
            || self.speaker.as_ref().is_some_and(|e| unsafe { e.volume.GetMute() }.is_err())
    }

    /// Everything taken anew from Windows. Fine with no device at all.
    fn open(&mut self) {
        self.retry = false;
        let old = self.speaker.take().map(|e| e.id.clone());
        (self.sessions, self.mic) = (None, None);
        // the sound service itself went away and came back: what was got from the old one is dead
        if self.devices.as_ref().is_some_and(|d| unsafe { d.list.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }.is_err()) { self.devices = None; }
        if self.devices.is_none() {
            match Devices::open(&self.post) { Ok(d) => self.devices = Some(d), Err(e) => { log_once("audio: devices", &e); self.retry = true; } }
        }
        if let Some(d) = &self.devices {
            if let Some(s) = d.default(eRender, eMultimedia) {
                match Endpoint::open(&s, &self.post) { Ok(e) => self.speaker = Some(e), Err(e) => { log_once("audio: speaker", &e); self.retry = true; } }
                match Sessions::open(&s, &self.post) { Ok(e) => self.sessions = Some(e), Err(e) => { log_once("audio: sessions", &e); self.retry = true; } }
            }
            if let Some(m) = d.default(eCapture, eCommunications) {
                match Endpoint::open(&m, &self.post) { Ok(e) => self.mic = Some(e), Err(e) => { log_once("audio: microphone", &e); self.retry = true; } }
            }
            self.now.outputs = outputs(&d.list, self.speaker.as_ref().map(|e| e.id.as_str()));
        } else { self.now.outputs.clear(); }
        if old != self.speaker.as_ref().map(|e| e.id.clone()) { self.ear.device.fetch_add(1, AcqRel); signal(&self.ear.wake); }
        self.scan();
        self.read();
    }

    fn scan(&mut self) {
        if let Some(s) = &mut self.sessions && let Err(e) = s.scan(&self.post, &mut self.names, self.also.as_deref()) { log_once("audio: list of programs", &e); self.retry = true; }
    }

    fn read(&mut self) { unsafe {
        let s = self.speaker.as_ref().and_then(|e| Some((e.volume.GetMasterVolumeLevelScalar().ok()?, e.volume.GetMute().ok()?.as_bool())));
        if s.is_none() && self.speaker.is_some() { self.retry = true; }
        (self.now.volume, self.now.muted) = s.unwrap_or_default();
        self.now.mic_muted = self.mic.as_ref().and_then(|m| m.volume.GetMute().ok()).map(|m| m.as_bool());
        // unmuted by a key or another program: what he mutes later is his own
        if self.noted && self.now.mic_muted == Some(false) { self.noted = false; if let Some(m) = &self.mic { super::mics::forget(&m.id); } }
        self.now.apps = group(self.sessions.iter().flat_map(|s| &s.list).filter_map(|s| Some(Sound {
            exe: &s.exe, name: &s.name, volume: s.volume.GetMasterVolume().ok()?, muted: s.volume.GetMute().ok()?.as_bool(),
            active: s.control.GetState().ok()? == AudioSessionStateActive,
        })));
    } }

    fn tell(&mut self) {
        if self.sent.as_ref() == Some(&self.now) { return }
        self.sent = Some(self.now.clone());
        self.bus.send(Event::Audio(self.now.clone()));
    }

    fn obey(&mut self, m: Msg) { unsafe {
        let none = &GUID::zeroed();
        let r = match m {
            Msg::SetVolume(v) => self.speaker.as_ref().map(|e| e.volume.SetMasterVolumeLevelScalar(level(v), none)),
            Msg::SetMuted(m) => self.speaker.as_ref().map(|e| e.volume.SetMute(m, none)),
            // noted before it is muted: whatever happens to us, he is heard again
            Msg::SetMicMuted(true) => self.mic.as_ref().map(|e| if e.volume.GetMute().is_ok_and(|m| m.as_bool()) || !super::mics::note(&e.id) { Ok(()) } else { self.noted = true; e.volume.SetMute(true, none) }),
            Msg::SetMicMuted(false) => self.mic.as_ref().map(|e| { let r = e.volume.SetMute(false, none); super::mics::forget(&e.id); r }),
            // gone meanwhile: nothing to set
            Msg::SetAppVolume(id, v) => {
                for s in self.sessions.iter().flat_map(|s| &s.list).filter(|s| s.exe == id) { let _ = s.volume.SetMasterVolume(level(v), none); }
                None
            }
            Msg::SetAppMuted(id, m) => {
                for s in self.sessions.iter().flat_map(|s| &s.list).filter(|s| s.exe == id) { let _ = s.volume.SetMute(m, none); }
                None
            }
            Msg::SetOutput(id) if self.now.outputs.iter().any(|o| o.id == id) => Some(make_default(&id)),
            _ => None,
        };
        if let Some(Err(e)) = r { log_once("audio: change refused", &e); }
    } }
}

/// How often an open messaging app's level is looked at.
const LOOK: Duration = Duration::from_millis(100);
/// The one told of stays while it speaks, even if another begins.
fn speaking(gates: &[(Voice, Gate)], told: Option<&Voice>) -> Option<Voice> {
    let on = || gates.iter().filter(|g| g.1.on()).map(|g| &g.0);
    on().find(|v| Some(*v) == told).or_else(|| on().next()).cloned()
}

fn make_default(id: &str) -> Result<()> { unsafe {
    let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
    let id = helpers::wide(id);
    for role in [eConsole, eMultimedia, eCommunications] { policy.set_default_endpoint(PCWSTR(id.as_ptr()), role).ok()?; }
    Ok(())
} }

fn outputs(list: &IMMDeviceEnumerator, current: Option<&str>) -> Vec<Output> { unsafe {
    let mut found = vec![];
    if let Ok(all) = list.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
        for i in 0..all.GetCount().unwrap_or(0) {
            let Ok(d) = all.Item(i) else { continue };
            let (Ok(id), Ok(p)) = (id_of(&d), d.OpenPropertyStore(STGM_READ)) else { continue };
            let text = |k: &PROPERTYKEY| p.GetValue(k).map(|v| v.to_string()).unwrap_or_default();
            found.push((id, text(&PKEY_Device_DeviceDesc), text(&PKEY_Device_FriendlyName)));
        }
    }
    name_outputs(found, current)
} }
/// "Speakers" where only one is called so, "Speakers (Realtek Audio)" where two are.
fn name_outputs(found: Vec<(String, String, String)>, current: Option<&str>) -> Vec<Output> {
    found.iter().map(|(id, short, full)| Output {
        id: id.clone(), current: current == Some(id.as_str()),
        name: if !short.is_empty() && found.iter().filter(|o| o.1 == *short).count() == 1 { short.clone() } else { full.clone() },
    }).collect()
}

struct Sound<'a> { exe: &'a str, name: &'a str, volume: f32, muted: bool, active: bool }
/// One row per program, by name. A browser has several sounds: the one playing speaks for it; muted when all are.
fn group<'a>(sounds: impl Iterator<Item = Sound<'a>>) -> Vec<App> {
    let mut out: Vec<(App, bool)> = vec![];
    for s in sounds {
        match out.iter_mut().find(|a| a.0.id == s.exe) {
            Some((a, active)) => {
                a.muted &= s.muted;
                if s.active && !*active { a.volume = s.volume; *active = true; }
            }
            None => out.push((App { id: s.exe.into(), name: s.name.into(), volume: s.volume, muted: s.muted }, s.active)),
        }
    }
    let mut out: Vec<App> = out.into_iter().map(|a| a.0).collect();
    out.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone()));
    out
}

// ---- who uses the microphone and the camera: Windows writes it down for its own taskbar icon

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.0); } } }
impl Key {
    fn open(parent: HKEY, path: &str) -> Option<Self> { unsafe {
        let mut k = HKEY::default();
        RegOpenKeyExW(parent, PCWSTR(helpers::wide(path).as_ptr()), None, KEY_READ, &mut k).is_ok().then_some(Self(k))
    } }
    fn children(&self) -> Vec<String> { unsafe {
        let mut out = vec![];
        for i in 0.. {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            if RegEnumKeyExW(self.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() { break }
            out.push(String::from_utf16_lossy(&b[..(n as usize).min(b.len())]));
        }
        out
    } }
    fn number(&self, child: &str, name: PCWSTR) -> u64 { unsafe {
        let (mut v, mut n) = (0u64, 8u32);
        if RegGetValueW(self.0, PCWSTR(helpers::wide(child).as_ptr()), name, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok() { v } else { 0 }
    } }
}

struct Privacy { mic: Option<Key>, camera: Option<Key>, changed: Handle }
impl Privacy {
    fn open() -> Self {
        let at = |what: &str| Key::open(HKEY_CURRENT_USER, &format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{what}"));
        let p = Self { mic: at("microphone"), camera: at("webcam"), changed: event() };
        p.watch();
        p
    }
    /// Asks to be told of the next change (each asking is good for one).
    fn watch(&self) {
        for k in [&self.mic, &self.camera].into_iter().flatten() {
            unsafe { let _ = RegNotifyChangeKeyValue(k.0, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC, Some(self.changed.0), true); }
        }
    }
    /// Microphone and camera users by name, and the microphone's by exe name or package family in small letters.
    fn read(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut running = None;
        let ((mic, marks), (camera, _)) = (Self::users(&self.mic, &mut running), Self::users(&self.camera, &mut running));
        (mic, camera, marks)
    }
    fn users(root: &Option<Key>, running: &mut Option<Vec<(u32, String)>>) -> (Vec<String>, Vec<String>) {
        let Some(root) = root else { return Default::default() };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let live = |k: &Key, child: &str| in_use(k.number(child, w!("LastUsedTimeStart")), k.number(child, w!("LastUsedTimeStop")), now);
        let (mut out, mut marks) = (vec![], vec![]);
        // Windows sometimes never closes a record (the program crashed or was updated mid-call): trusted only while it runs
        for family in root.children() {
            if family == "NonPackaged" {
                let Some(k) = Key::open(root.0, &family) else { continue };
                for child in k.children() {
                    if !live(&k, &child) { continue }
                    let path = child.replace('#', "\\");
                    let exe = helpers::file_name(&path);
                    let runs = running.get_or_insert_with(helpers::processes).iter().filter(|p| p.0 != std::process::id() && p.1.eq_ignore_ascii_case(exe))
                        .any(|p| helpers::path_of(p.0).is_none_or(|x| x.eq_ignore_ascii_case(&path)));   // unreadable: its name is enough
                    if runs { out.push(helpers::program_name(&path)); marks.push(exe.to_lowercase()); }
                }
            } else if live(root, &family)
                && running.get_or_insert_with(helpers::processes).iter().any(|p| helpers::family_of(p.0).is_some_and(|f| f.eq_ignore_ascii_case(&family))) {
                out.push(package_name(&family));
                marks.push(family.to_lowercase());
            }
        }
        out.sort();
        out.dedup();
        (out, marks)
    }
}
/// Started, not stopped, and within a day: older marks are leftovers. The two times are Windows' (100 ns since 1601).
fn in_use(start: u64, stop: u64, now_unix: u64) -> bool {
    start > 0 && stop == 0 && now_unix.saturating_sub((start / 10_000_000).saturating_sub(11_644_473_600)) < 86_400
}
/// "Microsoft.WindowsCamera_8wekyb3d8bbwe": "WindowsCamera".
fn package_name(family: &str) -> String { let n = family.split('_').next().unwrap_or(family); n.rsplit('.').next().unwrap_or(n).to_string() }

// ---- the wave

/// Shared with the listening thread, which sleeps on `wake` while off.
struct Ear { on: AtomicBool, quit: AtomicBool, /** counts changes of the default speaker */ device: AtomicU32, wake: Handle, out: [AtomicU32; 5] }
impl Ear { fn show(&self, b: &beat::Beat) { for (o, v) in self.out.iter().zip(b.levels.iter().chain([&b.bass])) { o.store(v.to_bits(), Relaxed); } } }

const FRAME_MS: i32 = 33;

fn hear(ear: &Ear) {
    // the usual timer wakes only every 15.6 ms: 33 would become 46 and the bars would stutter
    let clock = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.map(Handle);
    let ticking = clock.as_ref().is_ok_and(|c| unsafe { SetWaitableTimer(c.0, &0, 0, None, None, false) }.is_ok());
    while !ear.quit.load(Acquire) {
        if !ear.on.load(Acquire) {
            ear.show(&Default::default());
            if unsafe { WaitForSingleObject(ear.wake.0, INFINITE) } != WAIT_OBJECT_0 { return }
            continue;
        }
        let device = ear.device.load(Acquire);
        let mut tap = match Tap::open() { Ok(t) => t, Err(e) => {
            // no speaker, or a program holds it alone: again when the default changes, or in a while
            if e.code() != HRESULT(0x80070490u32 as i32) { log_once("wave: speaker", &e); }
            ear.show(&Default::default());
            unsafe { WaitForSingleObject(ear.wake.0, 5000); }
            continue;
        } };
        let (mut beat, mut next) = (beat::Beat::default(), Instant::now());
        while ear.on.load(Acquire) && !ear.quit.load(Acquire) && ear.device.load(Acquire) == device {
            next = (next + Duration::from_millis(FRAME_MS as u64)).max(Instant::now());
            match &clock {
                Ok(c) if ticking => unsafe {
                    let due = -((next - Instant::now()).as_nanos() as i64 / 100).max(1);
                    let _ = SetWaitableTimer(c.0, &due, 0, None, None, false);
                    WaitForMultipleObjects(&[ear.wake.0, c.0], false, 100);
                },
                _ => unsafe { WaitForSingleObject(ear.wake.0, FRAME_MS as u32); },
            }
            if tap.take().is_err() { unsafe { WaitForSingleObject(ear.wake.0, 300); } break }   // unplugged: opened again on what is default now
            if tap.quiet && beat.levels.iter().all(|l| *l < 0.002) && beat.bass < 0.002 { ear.show(&Default::default()); continue }
            beat.step(&beat::bands(tap.samples.make_contiguous(), &tap.edges));
            ear.show(&beat);
        }
    }
}

/// The sound the default speaker plays, as Windows mixes it.
struct Tap { client: IAudioClient, capture: IAudioCaptureClient, samples: VecDeque<f32>, edges: [usize; beat::BANDS + 1], rate: u32, channels: usize, sample: Sample, heard: Instant, /** nothing but silence in `samples` */ quiet: bool, silent: usize }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sample { F32, I16, I24, I32 }

impl Tap {
    fn open() -> Result<Self> { unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = list.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let f = format.read_unaligned();
        let tag = if f.wFormatTag as u32 == 0xFFFE && f.cbSize >= 22 { (format as *const WAVEFORMATEXTENSIBLE).read_unaligned().SubFormat.data1 } else { f.wFormatTag as u32 };
        let sample = match (tag, f.wBitsPerSample) { (3, 32) => Some(Sample::F32), (1, 16) => Some(Sample::I16), (1, 24) => Some(Sample::I24), (1, 32) => Some(Sample::I32), _ => None };
        let started = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, format, None);
        CoTaskMemFree(Some(format as _));
        started?;
        let sample = sample.ok_or_else(|| Error::from_hresult(AUDCLNT_E_UNSUPPORTED_FORMAT))?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let rate = f.nSamplesPerSec.max(8000);
        Ok(Self { client, capture, samples: vec![0.0; beat::SIZE].into(), edges: beat::band_edges(rate), rate, channels: f.nChannels.max(1) as usize, sample, heard: Instant::now(), quiet: true, silent: beat::SIZE })
    } }

    /// Everything that came since the last call. Windows sends nothing at all while nothing plays: that is silence.
    fn take(&mut self) -> Result<()> { unsafe {
        while self.capture.GetNextPacketSize()? > 0 {
            let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            self.capture.GetBuffer(&mut p, &mut frames, &mut flags, None, None)?;
            if frames == 0 { break }
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
            if silent { self.push_silence(frames as usize); }
            else {
                let width = match self.sample { Sample::F32 | Sample::I32 => 4, Sample::I24 => 3, Sample::I16 => 2 };
                let bytes = std::slice::from_raw_parts(p, frames as usize * self.channels * width);
                for frame in bytes.chunks_exact(self.channels * width) {
                    let v = mono(frame, self.sample, width, self.channels);
                    self.silent = if v.abs() > 1e-5 { 0 } else { self.silent + 1 };
                    self.samples.push_back(v);
                }
            }
            self.capture.ReleaseBuffer(frames)?;
            self.heard = Instant::now();
        }
        if self.heard.elapsed() > Duration::from_millis(80) { self.push_silence(self.rate as usize * FRAME_MS as usize / 1000); }
        let extra = self.samples.len().saturating_sub(beat::SIZE);
        self.samples.drain(..extra);
        self.quiet = self.silent >= beat::SIZE;
        Ok(())
    } }
    fn push_silence(&mut self, n: usize) { let n = n.min(beat::SIZE); self.samples.extend(std::iter::repeat_n(0.0, n)); self.silent += n; }
}
impl Drop for Tap { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }

fn mono(frame: &[u8], s: Sample, width: usize, channels: usize) -> f32 {
    let sum: f32 = frame.chunks_exact(width).map(|b| match s {
        Sample::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        Sample::I16 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
        Sample::I24 => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.0,
        Sample::I32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2147483648.0,
    }).sum();
    if sum.is_finite() { sum / channels as f32 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn one_row_per_program() {
        let s = |exe, name, volume, muted, active| Sound { exe, name, volume, muted, active };
        let g = group([s("chrome.exe", "Google Chrome", 1.0, true, false), s("b.exe", "B", 0.5, true, true), s("chrome.exe", "Google Chrome", 0.3, false, true), s("a.exe", "a", 0.2, false, false)].into_iter());
        assert_eq!(["a", "B", "Google Chrome"], [&*g[0].name, &*g[1].name, &*g[2].name]);
        assert!(g[1].muted && !g[2].muted && g[2].volume == 0.3);
    }
    #[test] fn outputs_are_told_apart() {
        let o = |i: &str, s: &str, f: &str| (i.to_string(), s.to_string(), f.to_string());
        let n = name_outputs(vec![o("1", "Speakers", "Speakers (Realtek)"), o("2", "Speakers", "Speakers (USB)"), o("3", "Headphones", "Headphones (X)")], Some("3"));
        assert_eq!(["Speakers (Realtek)", "Speakers (USB)", "Headphones"], [&*n[0].name, &*n[1].name, &*n[2].name]);
        assert!(n[2].current && !n[0].current);
    }
    #[test] fn recording_marks() {
        let now = 1_800_000_000u64;
        let at = |unix: u64| (unix + 11_644_473_600) * 10_000_000;
        assert!(in_use(at(now - 60), 0, now));
        assert!(!in_use(at(now - 60), at(now - 10), now) && !in_use(0, 0, now) && !in_use(at(now - 90_000), 0, now));
        assert_eq!("WindowsCamera", package_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"));
    }
    #[test] fn samples_of_every_kind() {
        assert_eq!(0.5, mono(&[0.25f32.to_le_bytes(), 0.75f32.to_le_bytes()].concat(), Sample::F32, 4, 2));
        assert_eq!(-1.0, mono(&(-32768i16).to_le_bytes(), Sample::I16, 2, 1));
        assert_eq!(0.5, mono(&[0, 0, 0x40], Sample::I24, 3, 1));
        assert_eq!(0.0, mono(&f32::NAN.to_le_bytes(), Sample::F32, 4, 1));
    }
    #[test] fn levels() { assert_eq!([0.0, 1.0, 0.0], [level(-1.0), level(7.0), level(f32::NAN)]); }
    #[test] fn the_voice_told_of_stays() {
        let g = |id: &str, on: bool| { let mut g = Gate::default(); for i in 0..5 { g.look(on, false, i as f64 * 0.1); } (Voice { id: id.into(), name: id.into() }, g) };
        let b = Voice { id: "b".into(), name: "b".into() };
        assert_eq!(Some("b".to_string()), speaking(&[g("a", true), g("b", true)], Some(&b)).map(|v| v.id));
        assert_eq!(Some("a".to_string()), speaking(&[g("a", true), g("b", false)], Some(&b)).map(|v| v.id));
        assert_eq!(None, speaking(&[g("a", false)], Some(&b)));
    }
    #[test] fn no_device_is_an_empty_state() {
        let (bus, inbox) = crate::bus::channel();
        let (tx, _rx) = mpsc::channel();
        let ear = Arc::new(Ear { on: AtomicBool::new(false), quit: AtomicBool::new(false), device: AtomicU32::new(0), wake: event(), out: Default::default() });
        let mut s = Service::new(bus, Post { tx, wake: Arc::new(event()) }, ear);
        for m in [Msg::SetVolume(0.5), Msg::SetMuted(true), Msg::SetMicMuted(true), Msg::SetAppVolume("a".into(), 1.0), Msg::SetAppMuted("a".into(), false), Msg::SetOutput("x".into())] { s.obey(m); }
        s.scan(); s.read(); s.tell(); s.tell();
        assert!(matches!(&inbox.drain()[..], [Event::Audio(st)] if *st == State::default()));
    }
}
