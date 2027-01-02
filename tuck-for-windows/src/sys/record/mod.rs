//! Screen recording with Windows.Graphics.Capture and Media Foundation. Nothing exists until `start`: no thread, no
//! hook, no device. Windows' yellow capture border is left as it is. Nothing leaves the computer.
//! The one thread here pulls the newest frame at the film's pace, so a still screen costs little and the film's rate
//! is steady. It ends the film cleanly on Stop, quit, lock, sleep, shutdown, a closed window and a disk nearly full.
pub mod film;
pub mod sound;

use film::{Film, Gpu, film_size};
use sound::{Mix, RATE, Tap};
use std::{cell::RefCell, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, Ordering::SeqCst}, mpsc}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{core::*, Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}, SizeInt32},
    Win32::{Foundation::*, Graphics::{Direct3D11::ID3D11Texture2D, Dwm::*, Dxgi::IDXGIDevice, Gdi::*}, Media::MediaFoundation::*, Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Performance::*, RemoteDesktop::*, SystemInformation::GetLocalTime, Threading::*, WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop}},
        UI::{Shell::*, WindowsAndMessaging::*}}};

/// What to film. Handles as numbers, so they cross threads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source { Screen(isize), Window(isize) }

#[derive(Clone, Debug)]
pub struct Options {
    /// 30 or 60.
    pub fps: u32,
    pub system_sound: bool,
    /// Only ever on because he switched it on.
    pub microphone: bool,
    /// None: Videos\Tuck.
    pub folder: Option<PathBuf>,
    /// The film is closed when the disk has less than this left.
    pub reserve: u64,
    /// None: the source's own size.
    pub size: Option<(u32, u32)>,
    pub hardware: bool,
    /// Bytes free where the film goes; a test puts its own.
    pub free: fn(&Path) -> u64,
}
impl Default for Options {
    fn default() -> Self { Self { fps: 30, system_sound: true, microphone: false, folder: None, reserve: 500 << 20, size: None, hardware: true, free: free_space } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Why { Stopped = 1, Quit, Locked, Sleep, Shutdown, DiskFull, SourceClosed, Failed }
impl Why {
    /// What to tell him, in English; `Stopped` and `Quit` need no explanation.
    pub fn words(self) -> &'static str {
        match self { Why::Stopped | Why::Quit => "Recording saved", Why::Locked => "Saved: the computer was locked", Why::Sleep => "Saved: the computer went to sleep", Why::Shutdown => "Saved: Windows is closing",
            Why::DiskFull => "Saved: the disk is nearly full", Why::SourceClosed => "Saved: the window was closed", Why::Failed => "Recording stopped by an error" }
    }
}

#[derive(Clone, Debug)]
pub struct Ended { pub why: Why, pub path: PathBuf, pub seconds: f64, pub pictures: u64, /** left out because the encoder was behind */ pub dropped: u64, pub error: Option<String> }

#[derive(Debug, Clone, PartialEq)]
pub enum CannotStart { Unsupported, DiskFull, NoFolder, SourceGone, Error(String) }
impl CannotStart {
    pub fn words(&self) -> &'static str {
        match self { CannotStart::Unsupported => "This Windows cannot record the screen", CannotStart::DiskFull => "Not enough free space to record", CannotStart::NoFolder => "The Videos folder cannot be written",
            CannotStart::SourceGone => "That window is gone", CannotStart::Error(_) => "Recording could not start" }
    }
}
impl From<Error> for CannotStart { fn from(e: Error) -> Self { CannotStart::Error(e.to_string()) } }

struct Signal { why: AtomicU8, mic: AtomicBool, /** the event that wakes the thread */ wake: isize, over: Mutex<Option<Ended>> }
impl Drop for Signal { fn drop(&mut self) { unsafe { let _ = CloseHandle(HANDLE(self.wake as _)); } } }

/// A running recording. Dropped (Tuck quits): the film is finished first.
pub struct Recorder { signal: Arc<Signal>, thread: Option<JoinHandle<()>>, pub path: PathBuf, pub source: Source, pub encoder: (String, bool), pub size: (u32, u32), began: Instant }

impl Recorder {
    /// `told` runs on the recording's thread once the file is closed, however it ended.
    pub fn start(source: Source, options: Options, told: impl FnOnce(Ended) + Send + 'static) -> std::result::Result<Self, CannotStart> {
        let folder = options.folder.clone().or_else(videos).ok_or(CannotStart::NoFolder)?;
        std::fs::create_dir_all(&folder).map_err(|_| CannotStart::NoFolder)?;
        if (options.free)(&folder) < options.reserve { return Err(CannotStart::DiskFull); }
        let path = free_name(&folder, &stamp());
        let wake = unsafe { CreateEventW(None, false, false, None) }?;
        let signal = Arc::new(Signal { why: AtomicU8::new(0), mic: AtomicBool::new(options.microphone), wake: wake.0 as isize, over: Mutex::default() });
        let (tx, rx) = mpsc::channel();
        let (s, p) = (signal.clone(), path.clone());
        let thread = std::thread::Builder::new().name("tuck-record".into()).spawn(move || run(source, options, p, s, tx, Box::new(told))).map_err(|e| CannotStart::Error(e.to_string()))?;
        match rx.recv() {
            Ok(Ok((encoder, size))) => Ok(Self { signal, thread: Some(thread), path, source, encoder, size, began: Instant::now() }),
            Ok(Err(e)) => { let _ = thread.join(); Err(e) }
            Err(_) => { let _ = thread.join(); Err(CannotStart::Error("the recording thread ended".into())) }
        }
    }
    pub fn seconds(&self) -> f64 { self.began.elapsed().as_secs_f64() }
    /// The microphone is opened only now, and closed again when switched off.
    pub fn microphone(&self, on: bool) { self.signal.mic.store(on, SeqCst); }
    pub fn microphone_on(&self) -> bool { self.signal.mic.load(SeqCst) }
    /// Ended on its own (lock, disk, window closed).
    pub fn over(&self) -> Option<Ended> { self.signal.over.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    /// Closes the film and waits for it.
    pub fn stop(mut self) -> Option<Ended> { self.end(Why::Stopped); self.over() }
    fn end(&mut self, why: Why) {
        let Some(t) = self.thread.take() else { return };
        let _ = self.signal.why.compare_exchange(0, why as u8, SeqCst, SeqCst);
        unsafe { let _ = SetEvent(HANDLE(self.signal.wake as _)); }
        let _ = t.join();
    }
}
impl Drop for Recorder { fn drop(&mut self) { self.end(Why::Quit); } }

// ---------------------------------------------------------------- the thread

struct Capture { pool: Direct3D11CaptureFramePool, session: GraphicsCaptureSession, size: SizeInt32, device: IDirect3DDevice, closed: Arc<AtomicBool> }
impl Drop for Capture { fn drop(&mut self) { let _ = self.session.Close(); let _ = self.pool.Close(); } }

struct Run {
    film: Option<Film>, source: Source, capture: Capture, gpu: Gpu, latest: ID3D11Texture2D,
    system: Option<Tap>, mic: Option<Tap>, want_system: bool, mix: Mix,
    start: i64, next: i64, pictures: u64, dropped: u64, heard: i64, checked: Instant, looked: Instant,
    path: PathBuf, reserve: u64, free: fn(&Path) -> u64, signal: Arc<Signal>,
    told: Option<Box<dyn FnOnce(Ended) + Send>>,
}

fn now() -> i64 { unsafe { let (mut t, mut f) = (0, 0); let _ = QueryPerformanceCounter(&mut t); let _ = QueryPerformanceFrequency(&mut f); (t as i128 * 10_000_000 / f.max(1) as i128) as i64 } }

fn open(source: Source, o: &Options, path: &Path, signal: Arc<Signal>) -> std::result::Result<Run, CannotStart> { unsafe {
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) { return Err(CannotStart::Unsupported); }
    let maker = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = match source {
        Source::Screen(m) => maker.CreateForMonitor(HMONITOR(m as _)),
        Source::Window(w) => maker.CreateForWindow(HWND(w as _)),
    }.map_err(|_| CannotStart::SourceGone)?;
    let size = item.Size()?;
    let gpu = Gpu::new()?;
    let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    let closed = Arc::new(AtomicBool::new(false));
    let c = closed.clone();
    item.Closed(&windows::Foundation::TypedEventHandler::new(move |_, _| { c.store(true, SeqCst); Ok(()) }))?;

    let out = o.size.unwrap_or_else(|| film_size(size.Width.max(1) as u32, size.Height.max(1) as u32));
    let fps = if o.fps >= 60 { 60 } else { 30 };
    let film = match Film::new(&gpu, path, out, fps, o.hardware) {
        Err(_) if o.hardware => Film::new(&gpu, path, out, fps, false)?,
        other => other?,
    };
    let latest = gpu.picture(size.Width.max(1) as u32, size.Height.max(1) as u32, None)?;
    session.StartCapture()?;
    Ok(Run { film: Some(film), source, capture: Capture { pool, session, size, device, closed }, gpu, latest,
        system: o.system_sound.then(|| Tap::open(false).ok()).flatten(), mic: None, want_system: o.system_sound, mix: Mix::default(),
        start: now(), next: 0, pictures: 0, dropped: 0, heard: 0, checked: Instant::now(), looked: Instant::now(),
        path: path.to_owned(), reserve: o.reserve, free: o.free, signal, told: None })
} }

impl Run {
    /// Takes the newest frame the screen gave, if it gave one.
    fn look(&mut self) -> Result<()> {
        let mut newest = None;
        while let Ok(f) = self.capture.pool.TryGetNextFrame() { newest = Some(f); }
        let Some(frame) = newest else { return Ok(()) };
        let size = frame.ContentSize()?;
        let surface = frame.Surface()?;
        let texture: ID3D11Texture2D = unsafe { surface.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
        if size != self.capture.size && size.Width > 0 && size.Height > 0 {
            // the window was resized: new frames at the new size, fitted into the same film
            self.capture.size = size;
            self.latest = self.gpu.picture(size.Width as u32, size.Height as u32, None)?;
            frame.Close()?;
            self.capture.pool.Recreate(&self.capture.device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            return Ok(());
        }
        unsafe { self.gpu.context.CopyResource(&self.latest, &texture); }
        frame.Close()
    }
    fn hear(&mut self, upto: i64) -> Result<()> {
        let want = self.signal.mic.load(SeqCst);
        if !want { self.mic = None; }
        // a device unplugged or changed: tried again once a second
        if self.looked.elapsed() >= Duration::from_secs(1) || want && self.mic.is_none() && self.pictures < 2 {
            self.looked = Instant::now();
            if self.want_system && self.system.is_none() { self.system = Tap::open(false).ok(); }
            if want && self.mic.is_none() { self.mic = Tap::open(true).ok(); }
        }
        if self.system.as_ref().is_some_and(|t| t.drain(&mut self.mix, 0, self.start).is_err()) { self.system = None; }
        if self.mic.as_ref().is_some_and(|t| t.drain(&mut self.mix, 1, self.start).is_err()) { self.mic = None; }
        let samples = self.mix.take(upto);
        if let Some(f) = &mut self.film { f.sound(&samples, self.heard)?; }
        self.heard = self.heard.max(upto);
        Ok(())
    }
    /// One turn: a picture for every beat that has passed (one, or a longer one if we were held up).
    fn turn(&mut self) -> std::result::Result<(), (Why, Option<String>)> {
        let failed = |e: Error| (if disk_full(&e) { Why::DiskFull } else { Why::Failed }, Some(e.to_string()));
        // Windows does not always say when a window goes
        let gone = matches!(self.source, Source::Window(w) if !unsafe { IsWindow(Some(HWND(w as _))) }.as_bool());
        if gone || self.capture.closed.load(SeqCst) { return Err((Why::SourceClosed, None)); }
        if self.checked.elapsed() >= Duration::from_secs(1) {
            self.checked = Instant::now();
            if (self.free)(self.path.parent().unwrap_or(&self.path)) < self.reserve { return Err((Why::DiskFull, None)); }
        }
        let Some(fps) = self.film.as_ref().map(|f| f.fps as i64) else { return Ok(()) };
        let elapsed = now() - self.start;
        let beat = elapsed * fps / 10_000_000;
        if beat >= self.next {
            self.look().map_err(failed)?;
            let at = |n: i64| n * 10_000_000 / fps;
            let film = self.film.as_mut().ok_or((Why::Failed, None))?;
            if film.picture(&self.latest, at(self.next), at(beat + 1) - at(self.next)).map_err(failed)? { self.pictures += 1; self.next = beat + 1; } else { self.dropped += 1; }
        }
        // sound is kept a fifth of a second back, so late packets still find their place
        self.hear((elapsed - 2_000_000).max(0) * RATE as i64 / 10_000_000).map_err(failed)
    }
    /// Closes the file and says so. Safe to call twice.
    fn finish(&mut self, why: Why, error: Option<String>) {
        if self.film.is_none() { return; }
        let elapsed = now() - self.start;
        let last = if matches!(why, Why::Failed) { Ok(()) } else { self.hear(elapsed * RATE as i64 / 10_000_000) };
        (self.system, self.mic) = (None, None);
        let closed = self.film.take().map_or(Ok(()), Film::finish);
        let error = error.or_else(|| last.and(closed).err().map(|e| e.to_string()));
        let ended = Ended { why, path: self.path.clone(), seconds: elapsed as f64 / 1e7, pictures: self.pictures, dropped: self.dropped, error };
        *self.signal.over.lock().unwrap_or_else(|e| e.into_inner()) = Some(ended.clone());
        if let Some(t) = self.told.take() { t(ended); }
    }
}
fn disk_full(e: &Error) -> bool { e.code() == ERROR_DISK_FULL.to_hresult() || e.code() == ERROR_HANDLE_DISK_FULL.to_hresult() }

thread_local! { static RUN: RefCell<Option<Run>> = const { RefCell::new(None) }; }
fn finish_now(why: Why) { RUN.with(|r| if let Ok(mut r) = r.try_borrow_mut() && let Some(run) = r.as_mut() { run.finish(why, None) }) }

/// Windows says these to a window: lock, sleep, shutdown. The film is closed before we answer.
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_WTSSESSION_CHANGE if w.0 as u32 == WTS_SESSION_LOCK => finish_now(Why::Locked),
        WM_POWERBROADCAST if w.0 as u32 == PBT_APMSUSPEND => finish_now(Why::Sleep),
        WM_ENDSESSION if w.0 != 0 => finish_now(Why::Shutdown),
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn ears() -> Result<HWND> { unsafe {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let class = w!("TuckRecordEars");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
    // a real top window, never shown: message-only ones hear no broadcasts
    let h = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
    let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
    Ok(h)
} }

type Started = std::result::Result<((String, bool), (u32, u32)), CannotStart>;
fn run(source: Source, options: Options, path: PathBuf, signal: Arc<Signal>, tx: mpsc::Sender<Started>, told: Box<dyn FnOnce(Ended) + Send>) { unsafe {
    let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
    let media = MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok();
    let wake = HANDLE(signal.wake as _);
    match open(source, &options, &path, signal.clone()) {
        Err(e) => { let _ = std::fs::remove_file(&path); let _ = tx.send(Err(e)); }
        Ok(mut r) => {
            r.told = Some(told);
            let film = r.film.as_ref().map(|f| (f.encoder.clone(), f.size, f.fps)).unwrap_or_default();
            RUN.with(|x| *x.borrow_mut() = Some(r));
            let window = ears().ok();
            let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).unwrap_or_default();
            let ms = (1000 / film.2.max(1)) as i32;
            let _ = SetWaitableTimer(timer, &-1i64, ms, None, None, false);
            let _ = tx.send(Ok((film.0, film.1)));
            loop {
                MsgWaitForMultipleObjects(Some(&[timer, wake]), false, 100, QS_ALLINPUT);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
                let asked = signal.why.load(SeqCst);
                let done = RUN.with(|x| {
                    let mut x = x.borrow_mut();
                    let Some(r) = x.as_mut() else { return true };
                    if r.film.is_none() { return true; }
                    if asked != 0 { r.finish(if asked == Why::Quit as u8 { Why::Quit } else { Why::Stopped }, None); return true; }
                    if let Err((why, error)) = r.turn() { r.finish(why, error); return true; }
                    false
                });
                if done { break; }
            }
            RUN.with(|x| x.borrow_mut().take());
            let _ = CloseHandle(timer);
            if let Some(h) = window { let _ = WTSUnRegisterSessionNotification(h); let _ = DestroyWindow(h); }
        }
    }
    if media { let _ = MFShutdown(); }
    if com { CoUninitialize(); }
} }

// ---------------------------------------------------------------- where, and what can be filmed

pub fn videos() -> Option<PathBuf> { unsafe {
    let p = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    Some(PathBuf::from(s?).join("Tuck"))
} }
pub fn free_space(folder: &Path) -> u64 {
    let mut free = 0u64;
    // unknown (a strange drive): do not stand in the way
    match unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_os_str()), Some(&mut free), None, None) } { Ok(()) => free, Err(_) => u64::MAX }
}
fn stamp() -> String { let t = unsafe { GetLocalTime() }; format!("Recording {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond) }
/// Never over a film that is there.
pub fn free_name(folder: &Path, name: &str) -> PathBuf {
    (1..).map(|n| folder.join(if n == 1 { format!("{name}.mp4") } else { format!("{name} ({n}).mp4") })).find(|p| !p.exists()).unwrap_or_else(|| folder.join(name))
}

/// The screen the pointer is on.
pub fn screen_here() -> Source { unsafe {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    Source::Screen(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY).0 as isize)
} }

/// Screens first, then the windows a taskbar would show, the uppermost first.
pub fn sources() -> Vec<(Source, String)> { unsafe {
    unsafe extern "system" fn screen(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { unsafe {
        let v = &mut *(l.0 as *mut Vec<(Source, String)>);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            let r = i.rcMonitor;
            v.push((Source::Screen(m.0 as isize), format!("Screen {} ({} x {})", v.len() + 1, r.right - r.left, r.bottom - r.top)));
        }
        true.into()
    } }
    unsafe extern "system" fn window(h: HWND, l: LPARAM) -> BOOL { unsafe {
        let v = &mut *(l.0 as *mut Vec<(Source, String)>);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked != 0 || pid == GetCurrentProcessId() || ex & WS_EX_TOOLWINDOW.0 != 0 || owned && ex & WS_EX_APPWINDOW.0 == 0 { return true.into(); }
        let mut title = [0u16; 128];
        let n = GetWindowTextW(h, &mut title).max(0) as usize;
        if n > 0 { v.push((Source::Window(h.0 as isize), String::from_utf16_lossy(&title[..n]))); }
        true.into()
    } }
    let mut v: Vec<(Source, String)> = vec![];
    let to = LPARAM(&mut v as *mut _ as isize);
    let _ = EnumDisplayMonitors(None, None, Some(screen), to);
    let _ = EnumWindows(Some(window), to);
    v
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn no_film_is_written_over() {
        let d = std::env::temp_dir().join(format!("tuck-quick-names-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(d.join("a.mp4"), free_name(&d, "a"));
        std::fs::write(d.join("a.mp4"), b"x").unwrap();
        assert_eq!(d.join("a (2).mp4"), free_name(&d, "a"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test] fn a_full_disk_does_not_start() {
        let o = Options { folder: Some(std::env::temp_dir()), free: |_| 1000, ..Default::default() };
        assert_eq!(Some(CannotStart::DiskFull), Recorder::start(Source::Window(0), o, |_| {}).err());
    }
    #[test] fn the_defaults_keep_the_microphone_off() { let o = Options::default(); assert!(!o.microphone && o.system_sound && o.fps == 30 && o.hardware); }
}
