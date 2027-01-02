#![windows_subsystem = "windows"]
//! `tuck`            the island
//! run by Claude Code as a hook: asks the island, prints its answer (see `data::claude::hook_main`)
//! `tuck --demo`     the island without any services
use std::{panic, path::PathBuf, sync::Arc};
use tuck::{bus, data::{self, Data}, install, sys::{audio::Audio, call::Calls, control::{self, Control}, media::Media, notify::{self, Notify}, shell, taskbar}, ui::{app::*, dock::Dock, island::{Island, CHIMES}, window}};
use windows::{core::w, Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM}, System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess}, UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_HOTKEY}}};

fn main() {
    if notify::run_watchdog_if_asked() { return; }
    if let Some(code) = data::claude::hook_main() { std::process::exit(code); }
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--uninstall" {
        let quiet = std::env::args().any(|a| a == "--quiet");
        let data = if quiet { Some(false) } else { install::ask("Remove Tuck?", "Your notes, to-do list and settings are kept unless you tick the box.", "Remove", Some(("Delete my notes, to-do list and settings too", false))) };
        if let Some(d) = data { let dir = data::dir(); match install::uninstall(d.then_some(&*dir)) { Ok(None) => {} Ok(Some(n)) if !quiet => { install::ask("Tuck was removed", &n, "OK", None); } Err(e) if !quiet => { install::ask("Tuck was not removed", &e, "OK", None); } Err(_) => std::process::exit(1), Ok(_) => {} } }
        return;
    }
    let demo = arg == "--demo";

    // one island: a second start opens the first one
    let _one = unsafe {
        let m = CreateMutexW(None, true, &windows::core::HSTRING::from(match std::env::var("TUCK_BESIDE") { Ok(n) => format!(r"Local\TuckIslandBeside{n}"), Err(_) => r"Local\TuckIsland".into() }));
        if GetLastError() == ERROR_ALREADY_EXISTS { if let Ok(h) = FindWindowW(window::class(), None) { let _ = PostMessageW(Some(h), WM_HOTKEY, WPARAM(2), LPARAM(0)); } return; }
        m
    };
    let dir: PathBuf = data::dir();
    let _ = std::fs::create_dir_all(&dir);
    tuck::keep::log_to(dir.join("tuck.log"));
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |i| {
        // Windows' popups must never stay hidden because of us
        // (a service that broke comes back by itself: `keep`)
        let thread = std::thread::current(); let name = thread.name().unwrap_or("a helper");
        if matches!(name, "main" | "popups") { notify::restore(); }
        if name == "main" { taskbar::end(); }
        tuck::note!("{} {name} broke at {}", env!("CARGO_PKG_VERSION"), i.location().map(|l| l.to_string()).unwrap_or_default());
        before(i);
    }));
    let _ = CHIMES.set(());
    // after a power cut nobody was there to do it
    let _ = std::thread::Builder::new().name("mics back".into()).spawn(tuck::sys::mics::give_back);

    control::prepare();
    notify::restore();
    let (tx, inbox) = bus::channel();
    let end = window::run(move |hwnd| {
        inbox.attach(hwnd);
        if demo { return Box::new(Island::new(App::new(Arc::default(), false), None, hwnd)); }
        let (call, focus) = ({ let t = tx.clone(); Calls::start(Default::default(), dir.clone(), move |c| t.send(bus::Event::Call(c))) }, data::quick::Focus::load(dir.join("focus")));
        let data = Data::start(tx.clone(), dir);
        let settings = data.settings.get();
        // what a run before this one left; with the dock on it stays as it is
        if !settings.dock.on { taskbar::put_right(); }
        shell::visible(&shell::Config::default(), true);
        tuck::ui::material::renew_soon(settings.clone(), tx.clone());
        let notify = Notify::start(tx.clone());
        notify.hide_popups(settings.hide_popups);
        let mut app = App::new(settings.clone(), settings.arabic());
        app.quick.focus = focus;
        app.quick.wake = Some({ let t = std::sync::Mutex::new(tx.clone()); Arc::new(move || if let Ok(t) = t.lock() { t.send(bus::Event::Wake); }) });
        app.svc = Some(Services { call: Some(call), media: Media::start(tx.clone()), audio: Audio::start(tx.clone()), notify, control: Control::start(tx.clone()), dock: Dock::new(data.settings.clone(), hwnd), data, bus: tx });
        Box::new(Island::new(app, Some(inbox), hwnd))
    });
    notify::restore();
    taskbar::end();
    shell::visible(&shell::Config::default(), true);
    // Everything is saved and given back by now. A normal exit takes seconds more, while Windows' audio and network
    // libraries unload; an installer or a restart of Windows waits for that.
    unsafe { let _ = TerminateProcess(GetCurrentProcess(), end.is_err() as u32); }
}
