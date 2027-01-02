//! Paired Bluetooth devices. Windows' device watchers tell every change, so nothing here ever polls: two for the paired
//! devices (name, kind, connected), one for their driver nodes, where Windows keeps the battery level.
//! A device is one "container" to Windows, however many radios and services it has; that is our id for it.
use super::{Device, DeviceKind, Msg};
use std::{collections::{BTreeMap, HashSet}, sync::mpsc::Sender};
use windows::{core::*, Devices::Enumeration::*, Foundation::{IPropertyValue, TypedEventHandler}, Win32::{Foundation::PROPERTYKEY, Media::{Audio::*, KernelStreaming::*}, System::Com::*}};

const P_CONNECTED: &str = "System.Devices.Aep.IsConnected";
const P_PAIRED: &str = "System.Devices.Aep.IsPaired";
const P_CONTAINER: &str = "System.Devices.Aep.ContainerId";
const P_MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const P_MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const P_LOOK: &str = "System.Devices.Aep.Bluetooth.Le.Appearance";
const P_BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const P_NODE_CONTAINER: &str = "System.Devices.ContainerId";

/// Classic Bluetooth and Bluetooth LE. "No inquiry" must be said in just this form (it is Windows' own): any other makes
/// Windows search the air for half a minute, which also disturbs the sound of a connected headset.
const RADIOS: [&str; 2] = ["{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}", "{bb7bb05e-5972-42b5-94fc-76eaa7084d49}"];
fn paired(radio: &str) -> String { format!("System.Devices.DevObjectType:=5 AND System.Devices.Aep.ProtocolId:=\"{radio}\" AND (System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True OR System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#False)") }
const NODES: &str = "System.Devices.DeviceInstanceId:~<\"BTH\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From { Paired, Nodes }
/// Only what a watcher said: a missing field did not change.
#[derive(Debug, Default)]
pub struct Facts { name: Option<String>, container: Option<GUID>, connected: Option<bool>, paired: Option<bool>, major: Option<u16>, minor: Option<u16>, look: Option<u16>, battery: Option<u8> }
pub enum Note { Fact(From, String, Facts), Gone(From, String), /** all there were are told */ Ready(From) }

#[derive(Default)]
struct End { name: String, container: Option<GUID>, connected: bool, paired: bool, major: u16, minor: u16, look: u16 }
pub struct Bluetooth { tx: Sender<Msg>, watchers: Vec<(DeviceWatcher, [i64; 4])>, ends: BTreeMap<String, End>, nodes: BTreeMap<String, (Option<GUID>, Option<u8>)>, sound: HashSet<GUID>, /** paired watchers that have not told everything yet */ waiting: usize }

impl Bluetooth {
    pub(super) fn new(tx: Sender<Msg>) -> Self { let mut b = Self { tx, watchers: vec![], ends: BTreeMap::new(), nodes: BTreeMap::new(), sound: HashSet::new(), waiting: 0 }; b.watch(); b }
    fn watch(&mut self) {
        self.stop(); self.ends.clear(); self.nodes.clear(); self.waiting = 0;
        let mut add = |from, filter: &str, props: &[&str], kind| match watcher(&self.tx, from, filter, props, kind) { Ok(w) => { self.watchers.push(w); true } Err(e) => { crate::note!("control: bluetooth watcher: {}", e.code()); false } };
        for r in RADIOS { self.waiting += add(From::Paired, &paired(r), &[P_CONNECTED, P_PAIRED, P_CONTAINER, P_MAJOR, P_MINOR, P_LOOK], DeviceInformationKind::AssociationEndpoint) as usize; }
        add(From::Nodes, NODES, &[P_BATTERY, P_NODE_CONTAINER], DeviceInformationKind::Device);
    }
    fn stop(&mut self) { for (w, t) in self.watchers.drain(..) { let _ = w.RemoveAdded(t[0]); let _ = w.RemoveUpdated(t[1]); let _ = w.RemoveRemoved(t[2]); let _ = w.RemoveEnumerationCompleted(t[3]); let _ = w.Stop(); } }
    /// Windows gives up on a watcher when its Bluetooth service restarts.
    pub fn check(&mut self) { if self.watchers.iter().any(|(w, _)| matches!(w.Status(), Ok(DeviceWatcherStatus::Aborted | DeviceWatcherStatus::Stopped))) { self.watch(); } }
    pub fn hear(&mut self, n: Note) {
        match n {
            Note::Ready(f) => if f == From::Paired { self.waiting = self.waiting.saturating_sub(1) },
            Note::Gone(From::Paired, id) => { self.ends.remove(&id); }
            Note::Gone(From::Nodes, id) => { self.nodes.remove(&id); }
            Note::Fact(From::Paired, id, f) => {
                let e = self.ends.entry(id).or_default();
                if let Some(v) = f.name && !v.is_empty() { e.name = v; }
                if f.container.is_some() { e.container = f.container; }
                (e.connected, e.paired) = (f.connected.unwrap_or(e.connected), f.paired.unwrap_or(e.paired));
                (e.major, e.minor, e.look) = (f.major.unwrap_or(e.major), f.minor.unwrap_or(e.minor), f.look.unwrap_or(e.look));
            }
            Note::Fact(From::Nodes, id, f) => {
                let e = self.nodes.entry(id).or_default();
                if f.container.is_some() { e.0 = f.container; }
                if f.battery.is_some() { e.1 = f.battery; }
            }
        }
    }
    /// Which of them are sound devices we can connect. Only the list needs to know.
    pub fn find_sound(&mut self) { self.sound = endpoints().into_iter().map(|e| e.0).collect(); }
    /// Connected ones first, then by name. None: Windows is still telling what there is.
    pub fn list(&self) -> Option<Vec<Device>> {
        if self.waiting > 0 { return None; }
        let mut all: BTreeMap<String, Device> = BTreeMap::new();
        for (id, e) in &self.ends {
            if e.name.is_empty() || !e.paired { continue; }
            // Phones and some earbuds are there twice, as classic and as LE.
            let d = all.entry(e.container.map_or_else(|| id.clone(), |c| key(&c))).or_insert_with(|| Device { name: e.name.clone(), ..Default::default() });
            if e.connected && !d.connected { d.name = e.name.clone(); d.connected = true; }
            if d.kind == DeviceKind::Other { d.kind = kind(e.major, e.minor, e.look); }
        }
        for (c, b) in self.nodes.values() {
            // The last level stays with a device that is away. That is no news of today.
            if let (Some(c), Some(b)) = (c, b) && let Some(d) = all.get_mut(&key(c)) && d.connected { d.battery = d.battery.or(Some((*b).min(100))); }
        }
        for c in &self.sound { if let Some(d) = all.get_mut(&key(c)) { d.switchable = d.kind != DeviceKind::Phone; } }
        let mut v: Vec<Device> = all.into_iter().map(|(id, d)| Device { id, ..d }).collect();
        v.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then_with(|| a.id.cmp(&b.id)));
        Some(v)
    }
}
impl Drop for Bluetooth { fn drop(&mut self) { self.stop() } }

fn key(c: &GUID) -> String { format!("{c:?}") }

fn watcher(tx: &Sender<Msg>, from: From, filter: &str, props: &[&str], kind: DeviceInformationKind) -> Result<(DeviceWatcher, [i64; 4])> {
    let props: windows::Foundation::Collections::IIterable<HSTRING> = props.iter().map(|p| HSTRING::from(*p)).collect::<Vec<_>>().into();
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(filter), &props, kind)?;
    let (a, b, c, d) = (tx.clone(), tx.clone(), tx.clone(), tx.clone());
    let t = [
        w.Added(&TypedEventHandler::new(move |_, i: Ref<DeviceInformation>| { if let Some(i) = i.as_ref() { let mut f = facts(&i.Properties()?); f.name = Some(i.Name()?.to_string_lossy()); let _ = a.send(Msg::Bluetooth(Note::Fact(from, i.Id()?.to_string_lossy(), f))); } Ok(()) }))?,
        w.Updated(&TypedEventHandler::new(move |_, i: Ref<DeviceInformationUpdate>| { if let Some(i) = i.as_ref() { let mut f = facts(&i.Properties()?); f.name = look_up(&i.Properties()?, "System.ItemNameDisplay").and_then(|v| v.GetString().ok()).map(|s| s.to_string_lossy()); let _ = b.send(Msg::Bluetooth(Note::Fact(from, i.Id()?.to_string_lossy(), f))); } Ok(()) }))?,
        w.Removed(&TypedEventHandler::new(move |_, i: Ref<DeviceInformationUpdate>| { if let Some(i) = i.as_ref() { let _ = c.send(Msg::Bluetooth(Note::Gone(from, i.Id()?.to_string_lossy()))); } Ok(()) }))?,
        w.EnumerationCompleted(&TypedEventHandler::new(move |_, _| { let _ = d.send(Msg::Bluetooth(Note::Ready(from))); Ok(()) }))?,
    ];
    w.Start()?;
    Ok((w, t))
}
type Props = windows::Foundation::Collections::IMapView<HSTRING, IInspectable>;
fn look_up(p: &Props, name: &str) -> Option<IPropertyValue> { let n = HSTRING::from(name); if !p.HasKey(&n).ok()? { return None; } p.Lookup(&n).ok()?.cast().ok() }
fn facts(p: &Props) -> Facts {
    let get = |n| look_up(p, n);
    let container = |v: IPropertyValue| v.GetGuid().ok().filter(|g| *g != GUID::zeroed());
    Facts { name: None, connected: get(P_CONNECTED).and_then(|v| v.GetBoolean().ok()), paired: get(P_PAIRED).and_then(|v| v.GetBoolean().ok()), container: get(P_CONTAINER).or_else(|| get(P_NODE_CONTAINER)).and_then(container),
        major: get(P_MAJOR).and_then(|v| v.GetUInt16().ok()), minor: get(P_MINOR).and_then(|v| v.GetUInt16().ok()), look: get(P_LOOK).and_then(|v| v.GetUInt16().ok()), battery: get(P_BATTERY).and_then(|v| v.GetUInt8().ok()) }
}

/// From the numbers of the Bluetooth standard: class of device for classic, appearance for LE.
fn kind(major: u16, minor: u16, look: u16) -> DeviceKind {
    use DeviceKind::*;
    match (major, minor) {
        (2, _) => return Phone,
        (4, 1 | 2 | 6) => return Headphones, (4, 5 | 7 | 8 | 10) => return Speaker,
        (5, m) => match (m >> 4, m & 15) { (_, 1 | 2) => return Gamepad, (1 | 3, _) => return Keyboard, (2, _) => return Mouse, _ => {} },
        _ => {}
    }
    match (look >> 6, look & 63) { (1, _) => Phone, (15, 1) => Keyboard, (15, 2) => Mouse, (15, 3 | 4) => Gamepad, (0x21, _) => Speaker, (0x25, _) => Headphones, _ => Other }
}

// ---------------------------------------------------------------- connecting sound devices

const PKEY_CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
/// Every Bluetooth sound endpoint, connected or not: its container, and the driver's filter that takes our wish.
fn endpoints() -> Vec<(GUID, String)> { unsafe {
    let get = || -> Result<Vec<(GUID, String)>> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let l = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_NOTPRESENT.0))?;
        let mut out: Vec<(GUID, String)> = vec![];
        for i in 0..l.GetCount()? {
            let one = || -> Result<(GUID, String)> {
                let d = l.Item(i)?;
                let p = d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo()?;
                let filter = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _));
                let c = GUID::try_from(&*d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_CONTAINER)?.to_string().trim_matches(['{', '}']).to_string())?;
                Ok((c, filter))
            };
            if let Ok(x) = one() && x.1.to_lowercase().contains(r"\\?\bth") && !out.contains(&x) { out.push(x); }
        }
        Ok(out)
    };
    get().unwrap_or_default()
} }
/// Asks the Bluetooth sound driver to connect or disconnect the device: what Windows' own list does. The answer to
/// "did it work" comes through the watcher. False: nobody took the wish. May take seconds.
pub fn switch(id: &str, connect: bool) -> bool { unsafe {
    let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return false };
    let wish = if connect { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let mut p = KSIDENTIFIER::default();
    p.Anonymous.Anonymous.Set = KSPROPSETID_BtAudio; p.Anonymous.Anonymous.Id = wish.0 as u32; p.Anonymous.Anonymous.Flags = KSPROPERTY_TYPE_GET;
    let mut taken = false;
    for (_, filter) in endpoints().into_iter().filter(|(c, _)| key(c) == id) {
        let mut n = 0;
        let r = e.GetDevice(&HSTRING::from(filter)).and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None)).and_then(|k| k.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n));
        match r { Ok(()) => taken = true, Err(e) => crate::note!("control: bluetooth sound: {}", e.code()) }
    }
    taken
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn bt() -> Bluetooth { Bluetooth { tx: std::sync::mpsc::channel().0, watchers: vec![], ends: BTreeMap::new(), nodes: BTreeMap::new(), sound: HashSet::new(), waiting: 2 } }
    fn end(name: &str, c: u128, on: bool, major: u16, minor: u16) -> Facts { Facts { name: Some(name.into()), container: Some(GUID::from_u128(c)), connected: Some(on), paired: Some(true), major: Some(major), minor: Some(minor), ..Default::default() } }
    fn level(c: u128, b: u8) -> Facts { Facts { container: Some(GUID::from_u128(c)), battery: Some(b), ..Default::default() } }
    #[test] fn a_day_with_devices() {
        let mut b = bt();
        b.hear(Note::Fact(From::Paired, "p1".into(), end("Phone", 1, false, 2, 3)));
        b.hear(Note::Fact(From::Paired, "p1le".into(), Facts { look: Some(64), ..end("Phone LE", 1, false, 0, 0) }));
        b.hear(Note::Fact(From::Paired, "h".into(), end("Buds", 2, true, 4, 6)));
        b.hear(Note::Fact(From::Nodes, "n1".into(), level(2, 20)));
        b.hear(Note::Fact(From::Nodes, "n2".into(), level(1, 90)));
        assert_eq!(b.list(), None);
        for f in [From::Nodes, From::Paired] { b.hear(Note::Ready(f)); assert_eq!(b.list(), None); }
        b.hear(Note::Ready(From::Paired));
        b.hear(Note::Fact(From::Paired, "x".into(), Facts { paired: Some(false), ..end("Stranger", 9, false, 2, 3) }));
        b.sound = [GUID::from_u128(1), GUID::from_u128(2)].into();
        let v = b.list().unwrap();
        assert_eq!(v.iter().map(|d| (d.name.as_str(), d.kind, d.connected, d.battery, d.switchable)).collect::<Vec<_>>(), [("Buds", DeviceKind::Headphones, true, Some(20), true), ("Phone", DeviceKind::Phone, false, None, false)]);
        // An update says only what changed.
        b.hear(Note::Fact(From::Nodes, "n1".into(), Facts { battery: Some(10), ..Default::default() }));
        b.hear(Note::Fact(From::Paired, "p1le".into(), Facts { connected: Some(true), ..Default::default() }));
        let v = b.list().unwrap();
        assert_eq!(v.iter().map(|d| (d.name.as_str(), d.battery)).collect::<Vec<_>>(), [("Buds", Some(10)), ("Phone LE", Some(90))]);
        b.hear(Note::Fact(From::Paired, "h".into(), Facts { connected: Some(false), ..Default::default() }));
        assert_eq!(b.list().unwrap()[1].battery, None);
        b.hear(Note::Gone(From::Paired, "h".into())); assert_eq!(b.list().unwrap().len(), 1);
    }
    #[test] fn kinds() {
        use DeviceKind::*;
        assert_eq!([(2, 3, 0), (4, 1, 0), (4, 6, 0), (4, 5, 0), (5, 0x10, 0), (5, 0x20, 0), (5, 0x30, 0), (5, 2, 0), (0, 0, 961), (0, 0, 962), (0, 0, 964), (0, 0, 0x941), (0, 0, 0), (1, 3, 0)].map(|(a, b, c)| kind(a, b, c)),
            [Phone, Headphones, Headphones, Speaker, Keyboard, Mouse, Keyboard, Gamepad, Keyboard, Mouse, Gamepad, Headphones, Other, Other]);
    }
}
