//! The one way services talk to the island: they send an `Event` from any thread, the window thread takes them.
use std::sync::{Arc, Mutex, atomic::{AtomicIsize, Ordering}, mpsc};
use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, WM_APP}};

/// Posted to the window when events wait.
pub const WM_BUS: u32 = WM_APP + 1;

/// A picture ready to draw: premultiplied BGRA, `w * h * 4` bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Image { pub w: u32, pub h: u32, pub bgra: Arc<Vec<u8>> }

#[derive(Clone, Debug)]
pub enum Event {
    Media(crate::sys::media::State),
    Lyrics(crate::sys::lyrics::Lyrics),
    Audio(crate::sys::audio::State),
    Notice(crate::sys::notify::Notice),
    NoticeGone(u32),
    Control(crate::sys::control::State),
    Data(crate::data::Update),
    Widgets(crate::widgets::board::News),
    /// Another look, or another wallpaper under "From wallpaper".
    Look,
    /// A call began, changed or ended.
    Call(Option<crate::sys::call::State>),
    /// Something the island asks about itself is over (a recording): only to wake it.
    Wake,
}

#[derive(Clone)]
pub struct Bus { tx: mpsc::Sender<Event>, hwnd: Arc<AtomicIsize> }
pub struct Inbox { rx: Mutex<mpsc::Receiver<Event>>, hwnd: Arc<AtomicIsize> }

pub fn channel() -> (Bus, Inbox) {
    let (tx, rx) = mpsc::channel();
    let hwnd = Arc::new(AtomicIsize::new(0));
    (Bus { tx, hwnd: hwnd.clone() }, Inbox { rx: Mutex::new(rx), hwnd })
}
impl Bus {
    pub fn send(&self, e: Event) {
        if self.tx.send(e).is_err() { return; }
        let h = self.hwnd.load(Ordering::Acquire);
        if h != 0 { unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_BUS, WPARAM(0), LPARAM(0)); } }
    }
}
impl Inbox {
    pub fn attach(&self, h: HWND) { self.hwnd.store(h.0 as isize, Ordering::Release); }
    pub fn drain(&self) -> Vec<Event> { self.rx.lock().unwrap().try_iter().collect() }
}
