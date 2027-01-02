//! Clipboard history: the last 30 things copied, in memory only, off unless turned on. What password managers mark as
//! private is never read. The reading is done on a thread of its own.
//!
//! The window: `AddClipboardFormatListener(hwnd)` once, then `clip.changed()` on every WM_CLIPBOARDUPDATE.
use super::{Update, util::{image_of, lock, log_once}};
use crate::bus::{Bus, Event, Image};
use chrono::{DateTime, Local};
use std::{collections::VecDeque, os::windows::ffi::{OsStrExt, OsStringExt}, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc}, time::Duration};
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, System::{DataExchange::*, Memory::*, Ole::*}, UI::{Shell::{DROPFILES, DragQueryFileW, HDROP}, WindowsAndMessaging::*}}, core::{PCWSTR, w}};
pub const KEEP: usize = 30;
/// All pictures together, and one; a longer text is left out.
const ALL_BYTES: usize = 160 << 20;
const IMAGE_BYTES: usize = 64 << 20;
const TEXT_BYTES: usize = 4 << 20;
#[derive(Clone, Debug, PartialEq)]
pub enum Content { Text(Arc<str>), Image(Image), Files(Vec<PathBuf>) }
impl Content {
    fn bytes(&self) -> usize { match self { Content::Text(t) => t.len(), Content::Image(i) => i.bgra.len(), Content::Files(f) => f.len() * 200 } }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub id: u64, pub content: Content, pub at: DateTime<Local> }

#[derive(Default)]
struct History { items: VecDeque<Item>, last_id: u64 }
impl History {
    /// To the top; the same thing copied again only moves.
    fn push(&mut self, content: Content) {
        let id = match self.items.iter().position(|i| i.content == content) { Some(i) => self.items.remove(i).map(|i| i.id), None => None };
        let id = id.unwrap_or_else(|| { self.last_id += 1; self.last_id });
        self.items.push_front(Item { id, content, at: Local::now() });
        self.items.truncate(KEEP);
        while self.items.len() > 1 && self.items.iter().map(|i| i.content.bytes()).sum::<usize>() > ALL_BYTES { self.items.pop_back(); }
    }
}
enum Ask { Look, Put(Content), Stop }
struct Inner { bus: Bus, on: AtomicBool, history: Mutex<History> }
pub struct Clip { inner: Arc<Inner>, ask: mpsc::Sender<Ask> }
impl Clip {
    pub fn start(bus: Bus) -> Self {
        let inner = Arc::new(Inner { bus, on: AtomicBool::new(false), history: Mutex::default() });
        let (ask, asked) = mpsc::channel();
        let i = inner.clone();
        crate::keep::keep("tuck-clip", move || i.run(&asked));
        Self { inner, ask }
    }
    /// Turning it off forgets everything.
    pub fn set_on(&self, on: bool) { if self.inner.on.swap(on, Ordering::AcqRel) != on && !on { self.clear(); } }
    /// Call on WM_CLIPBOARDUPDATE.
    pub fn changed(&self) { if self.inner.on.load(Ordering::Acquire) { let _ = self.ask.send(Ask::Look); } }
    /// Newest first.
    pub fn items(&self) -> Vec<Item> { lock(&self.inner.history).items.iter().cloned().collect() }
    /// Put it on the clipboard again (it moves to the top).
    pub fn copy(&self, id: u64) {
        let mut found = None;
        self.inner.change(|h| if let Some(i) = h.items.iter().find(|i| i.id == id).map(|i| i.content.clone()) { h.push(i.clone()); found = Some(i); });
        if let Some(c) = found { let _ = self.ask.send(Ask::Put(c)); }
    }
    /// Put any text on the clipboard (a calculator's answer). Works with the history off too.
    pub fn copy_text(&self, text: &str) { let _ = self.ask.send(Ask::Put(Content::Text(text.into()))); }
    pub fn remove(&self, id: u64) { self.inner.change(|h| h.items.retain(|i| i.id != id)) }
    pub fn clear(&self) { self.inner.change(|h| h.items.clear()) }
}
/// Not waited for: another program that holds the clipboard must not hold up our closing.
impl Drop for Clip { fn drop(&mut self) { let _ = self.ask.send(Ask::Stop); } }
impl Inner {
    fn change(&self, f: impl FnOnce(&mut History)) {
        let mut h = lock(&self.history);
        f(&mut h);
        self.bus.send(Event::Data(Update::Clip(h.items.iter().cloned().collect())));
    }
    fn run(&self, asked: &mpsc::Receiver<Ask>) {
        let private = private_formats();
        while let Ok(a) = asked.recv() {
            match a {
                Ask::Look => if let Some(c) = read(&private) {
                    // turned off while it was read: forget it
                    let mut h = lock(&self.history);
                    if self.on.load(Ordering::Acquire) { h.push(c); self.bus.send(Event::Data(Update::Clip(h.items.iter().cloned().collect()))); }
                },
                Ask::Put(c) => if !write(&c) { log_once("clipboard: could not be written", ""); },
                Ask::Stop => return,
            }
        }
    }
}

/// The clipboard, open; closed on drop.
struct Open;
impl Open {
    /// Another program may hold it for a moment.
    fn new(owner: Option<HWND>) -> Option<Self> {
        for i in 0..12 {
            if i > 0 { std::thread::sleep(Duration::from_millis(15)); }
            if unsafe { OpenClipboard(owner) }.is_ok() { return Some(Open); }
        }
        None
    }
}
impl Drop for Open { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

struct Private { /** there: leave it alone */ marks: [u32; 2], /** there and 0: leave it alone */ may: u32 }
fn private_formats() -> Private { unsafe { Private {
    marks: [RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"))],
    may: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
} } }
unsafe fn has(format: u32) -> bool { unsafe { IsClipboardFormatAvailable(format).is_ok() } }
/// The bytes behind a format. The clipboard must be open.
unsafe fn bytes(format: u32, max: usize) -> Option<Vec<u8>> { unsafe {
    let h = HGLOBAL(GetClipboardData(format).ok()?.0);
    let n = GlobalSize(h);
    if n > max { return None; }
    let p = GlobalLock(h) as *const u8;
    if p.is_null() { return None; }
    let v = std::slice::from_raw_parts(p, n).to_vec();
    let _ = GlobalUnlock(h);
    Some(v)
} }
fn read(private: &Private) -> Option<Content> { unsafe {
    let _open = Open::new(None)?;
    if private.marks.iter().any(|f| has(*f)) { return None; }
    // a DWORD; one that can't be read counts as "no"
    if has(private.may) && bytes(private.may, 4096).is_none_or(|b| b.len() < 4 || b[..4] == [0; 4]) { return None; }
    if has(CF_HDROP.0.into()) {
        let h = HDROP(GetClipboardData(CF_HDROP.0.into()).ok()?.0);
        let files: Vec<PathBuf> = (0..DragQueryFileW(h, u32::MAX, None).min(5000)).map(|i| {
            let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
            std::ffi::OsString::from_wide(&b[..n]).into()
        }).collect();
        return (!files.is_empty()).then_some(Content::Files(files));
    }
    if has(CF_UNICODETEXT.0.into()) {
        let b = bytes(CF_UNICODETEXT.0.into(), TEXT_BYTES)?;
        let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        let t = String::from_utf16_lossy(&t);
        return (!t.trim().is_empty()).then(|| Content::Text(t.into()));
    }
    if has(CF_BITMAP.0.into()) { return image_of(HBITMAP(GetClipboardData(CF_BITMAP.0.into()).ok()?.0), true, IMAGE_BYTES).map(Content::Image); }
    None
} }
fn encode(c: &Content) -> (u32, Vec<u8>) {
    let wide = |s: &mut dyn Iterator<Item = u16>| s.flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    match c {
        Content::Text(t) => (CF_UNICODETEXT.0.into(), wide(&mut t.encode_utf16().chain([0]))),
        Content::Files(f) => {
            let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
            let mut b = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<DROPFILES>()) }.to_vec();
            for p in f { b.extend(wide(&mut p.as_os_str().encode_wide().chain([0]))); }
            b.extend([0, 0]);
            (CF_HDROP.0.into(), b)
        }
        Content::Image(i) => {
            // a DIB: the header, then the rows from the bottom up
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: i.w as i32, biHeight: i.h as i32, biPlanes: 1, biBitCount: 32, biSizeImage: i.w * i.h * 4, ..Default::default() };
            let mut b = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<BITMAPINFOHEADER>()) }.to_vec();
            for row in i.bgra.chunks_exact((i.w as usize * 4).max(1)).rev() { b.extend(row); }
            (CF_DIB.0.into(), b)
        }
    }
}
fn write(c: &Content) -> bool { unsafe {
    let (format, data) = encode(c);
    // the clipboard wants an owner window. It goes at once: other programs must not wait for its answers
    let Ok(owner) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), PCWSTR::null(), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return false };
    let done = (|| {
        let _open = Open::new(Some(owner))?;
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len()).ok()?;
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() { let _ = GlobalFree(Some(mem)); return None; }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(mem);
        // from here the memory is Windows', if it takes it
        if EmptyClipboard().is_err() || SetClipboardData(format, Some(HANDLE(mem.0))).is_err() { let _ = GlobalFree(Some(mem)); return None; }
        Some(())
    })().is_some();
    let _ = DestroyWindow(owner);
    done
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn text(s: &str) -> Content { Content::Text(s.into()) }
    #[test] fn keeps_thirty_and_moves_what_is_copied_again() {
        let mut h = History::default();
        for i in 0..40 { h.push(text(&i.to_string())); }
        assert_eq!((h.items.len(), &h.items[0].content), (KEEP, &text("39")));
        let id = h.items[5].id;
        let same = h.items[5].content.clone();
        h.push(same);
        assert_eq!((h.items[0].id, h.items.len()), (id, KEEP));
    }
    #[test] fn big_pictures_push_out_the_oldest() {
        let mut h = History::default();
        for i in 0..5u8 { h.push(Content::Image(Image { w: 1, h: 1, bgra: Arc::new(vec![i; 50 << 20]) })); }
        assert_eq!(h.items.len(), 3);
    }
    #[test] fn off_until_turned_on_and_forgets_when_turned_off() {
        let (bus, inbox) = crate::bus::channel();
        let c = Clip::start(bus);
        c.changed();
        std::thread::sleep(Duration::from_millis(50));
        assert!(inbox.drain().is_empty() && c.items().is_empty());
        c.set_on(true);
        lock(&c.inner.history).push(text("a"));
        c.set_on(false);
        assert!(c.items().is_empty());
    }
    #[test] fn files_and_pictures_are_laid_out_as_windows_wants() {
        let (f, b) = encode(&Content::Files(vec!["C:\\a".into()]));
        assert_eq!((f, b.len(), &b[20..]), (15, 20 + 10 + 2, &b"C\0:\0\\\0a\0\0\0\0\0"[..]));
        let (f, b) = encode(&Content::Image(Image { w: 1, h: 2, bgra: Arc::new(vec![1, 1, 1, 255, 2, 2, 2, 255]) }));
        assert_eq!((f, b.len(), b[40]), (8, 48, 2));
    }
}
