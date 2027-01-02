//! Tries the parts of `data` that need the real Windows or the web. Everything goes to a folder in %TEMP%.
//!   cargo run --example try_data -- apps | weather <city> | ics <https link> | downloads | clip | autostart | timers | settings
//!                                   | places | locale | hub | idle | update <owner/repo> [get] | launch <app> | claude-server | claude-client < hook.json
//! `claude-server` shows one request and answers it as its second word says (allow, deny, terminal).
use std::{path::PathBuf, time::{Duration, Instant}};
use tuck::{bus::{self, Event, Inbox}, data::{self, Update, *}};

fn dir() -> PathBuf { let d = std::env::temp_dir().join("tuck-try"); std::fs::create_dir_all(&d).unwrap(); d }
/// The first update that `f` takes.
fn wait<T>(i: &Inbox, secs: u64, mut f: impl FnMut(Update) -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for e in i.drain() { if let Event::Data(u) = e && let Some(t) = f(u) { return Some(t); } }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
    let (bus, inbox) = bus::channel();
    match arg(0) {
        "apps" => {
            let t = Instant::now();
            let apps = apps::Apps::start(bus);
            wait(&inbox, 20, |u| matches!(u, Update::Apps).then_some(())).expect("no list");
            let all = apps.all();
            println!("{} apps in {:?}", all.len(), t.elapsed());
            for q in ["calc", "notepad", "settings"] {
                let Some(found) = apps::search(&all, q, 1).first().copied().cloned() else { println!("{q}: none"); continue };
                let t = Instant::now();
                apps.icon(&found.id, 48);
                let img = wait(&inbox, 10, |u| if let Update::Icon(id, i) = u { (id == found.id).then_some(i) } else { None });
                let s = img.map(|i| { let p = i.bgra.chunks_exact(4); (i.w, i.h, p.clone().filter(|p| p[3] == 0).count(), p.clone().filter(|p| p[3] == 255).count(), p.clone().map(|p| p[..3].iter().map(|c| i32::from(*c) - i32::from(p[3])).max().unwrap()).max().unwrap(), p.clone().filter(|p| p[..3].iter().any(|c| *c > p[3])).count()) });
                println!("{q}: {} | icon (w, h, clear px, solid px, colour over alpha: most, how many) {s:?} in {:?}", found.name, t.elapsed());
            }
            let t = Instant::now();
            for a in all.iter() { apps.icon(&a.id, 48); }
            let mut n = 0;
            wait(&inbox, 30, |u| { n += usize::from(matches!(u, Update::Icon(..))); (n + 3 >= all.len()).then_some(()) });
            println!("{n} more icons in {:?}", t.elapsed());
        }
        "launch" => {
            let apps = apps::Apps::start(bus);
            wait(&inbox, 20, |u| matches!(u, Update::Apps).then_some(())).expect("no list");
            let f = apps::search(&apps.all(), arg(1), 1).first().copied().cloned().expect("no such app");
            apps.launch(&f.id);
            std::thread::sleep(Duration::from_secs(3));
            println!("asked Windows to open {}", f.name);
        }
        "places" | "weather" => {
            let w = weather::Weather::start(bus);
            w.search("nothing", false);
            w.search(if arg(1).is_empty() { "Cairo" } else { arg(1) }, arg(2) == "ar");
            let found = wait(&inbox, 20, |u| if let Update::Places(t, p) = u { println!("answer for {t:?}"); Some(p) } else { None }).expect("no answer");
            for p in &found { println!("  {} | {} | {:.2} {:.2}", p.name, p.region, p.lat, p.lon); }
            w.set_place(found.first().cloned());
            let s = wait(&inbox, 25, |u| if let Update::Weather(s) = u { Some(s) } else { None }).expect("no weather");
            let r = s.report.expect("offline");
            println!("{:?}\n{} hours from {:?}\n{} days, first {:?}", r.now, r.hours.len(), r.hours.first(), r.days.len(), r.days.first());
            w.set_place(None);
            println!("without a city: {:?}", wait(&inbox, 5, |u| if let Update::Weather(s) = u { Some(s) } else { None }));
        }
        "ics" => {
            let c = calendar::Calendar::start(bus, &std::env::temp_dir());
            let link = |name: &str, url: &str| settings::CalendarLink { name: name.into(), url: url.into(), on: true };
            c.set_links(vec![link("asked", arg(1)), link("no such page", "https://www.google.com/calendar/none.ics"), link("not a calendar", "https://example.com/"), link("bad", "file:///c:/x")]);
            let s = wait(&inbox, 60, |u| if let Update::Calendar(s) = u { Some(s) } else { None }).expect("no answer");
            println!("{} events, problems {:?}", s.events.len(), s.problems);
            for e in s.upcoming(chrono::Local::now().naive_local()).take(5) { println!("  {} {} {}", e.start, if e.all_day { "all day" } else { "" }, e.title); }
        }
        "downloads" => {
            println!("the Downloads folder is known: {}", downloads::downloads_folder().is_some_and(|d| d.is_dir()));
            let d = dir().join("downloads");
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            let _w = downloads::Downloads::start(bus, d.clone());
            std::thread::sleep(Duration::from_millis(300));
            let (p, q) = (d.join("Unconfirmed 48151.crdownload"), d.join("film.mkv.crdownload"));
            // a browser keeps the file open while it writes
            std::thread::spawn(move || {
                use std::{io::Write, os::windows::fs::OpenOptionsExt};
                let mut f = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(7).open(&p).unwrap();
                for i in 0..5 { f.write_all(&vec![0; 1 << 20]).unwrap(); if i == 2 { std::fs::rename(&p, &q).unwrap(); } std::thread::sleep(Duration::from_millis(1000)); }
                drop(f);
                std::fs::rename(&q, d.join("film.mkv")).unwrap();
            });
            let done = wait(&inbox, 15, |u| match u {
                Update::Downloads(s) => { for a in s.active { println!("  {:?} {} bytes, {:.0} KB/s", a.name, a.bytes, a.bytes_per_second / 1024.0); } None }
                Update::Downloaded(p) => Some(p), _ => None,
            });
            println!("finished: {:?}", done.and_then(|p| p.file_name().map(|n| n.to_os_string())));
        }
        "clip" => clip_test(bus, &inbox),
        "autostart" => {
            const KEY: &str = "TuckTryDeleteMe";
            let exe = std::env::current_exe().unwrap();
            println!("before {:?}", autostart::read(KEY));
            println!("set {} -> {:?}", autostart::set(KEY, &exe, true), autostart::read(KEY));
            println!("unset {} -> {:?}", autostart::set(KEY, &exe, false), autostart::read(KEY));
            println!("unset again {}", autostart::set(KEY, &exe, false));
        }
        "locale" => println!("week starts on {:?}; Windows in Arabic: {}", calendar::first_weekday(), settings::Settings::default().arabic()),
        "timers" => {
            let store = store::Store::new(dir().join("timers"));
            let t = timer::Timers::start(bus, store);
            let start = Instant::now();
            t.countdown(Duration::from_millis(2500), "test");
            t.pause_countdown(true); std::thread::sleep(Duration::from_millis(500)); t.pause_countdown(false);
            t.remind("soon", timer::Now::real().wall + chrono::TimeDelta::seconds(5));
            for _ in 0..2 { let r = wait(&inbox, 10, |u| if let Update::Rang(r) = u { Some(r) } else { None }); println!("{:?}: {r:?}", start.elapsed()); }
        }
        "hub" => {
            let t = Instant::now();
            let d = Data::start(bus, dir().join("hub"));
            println!("started in {:?}", t.elapsed());
            wait(&inbox, 20, |u| matches!(u, Update::Apps).then_some(()));
            d.change(|s| { s.claude_code = !s.claude_code; s.lyrics = true; });
            println!("claude listening: {}", d.claude.listening());
            for q in ["calc", "timer 25", "12*(3+4)", "call mum tomorrow 9:00", "فكرني أكلم ماما بعد ساعة"] {
                let t = Instant::now();
                let h = d.command(q);
                println!("{q} -> {:?} ({} answers, {:?})", h[0].action, h.len(), t.elapsed());
            }
            let t = Instant::now();
            d.change(|s| s.claude_code = false);
            drop(d);
            println!("closed in {:?}; files: {:?}", t.elapsed(), std::fs::read_dir(dir().join("hub")).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>());
        }
        // no arguments; `idle` alone: what the whole of `data` costs while nothing happens, and whether icons leak
        "idle" => {
            #[link(name = "user32")] unsafe extern "system" { fn GetGuiResources(p: isize, what: u32) -> u32; }
            #[link(name = "kernel32")] unsafe extern "system" { fn GetProcessHandleCount(p: isize, n: *mut u32) -> i32; fn GetProcessTimes(p: isize, a: *mut u64, b: *mut u64, k: *mut u64, u: *mut u64) -> i32; }
            let look = || unsafe { let (mut n, mut a, mut b, mut k, mut u) = (0, 0, 0, 0, 0); GetProcessHandleCount(-1, &mut n); GetProcessTimes(-1, &mut a, &mut b, &mut k, &mut u); (GetGuiResources(-1, 0), n, (k + u) / 10_000) };
            let d = Data::start(bus, dir().join("idle"));
            d.change(|s| { s.claude_code = true; s.clipboard_history = true; });
            wait(&inbox, 20, |u| matches!(u, Update::Apps).then_some(()));
            let some: Vec<_> = d.apps.all().iter().take(40).cloned().collect();
            for round in 0..5u32 {
                for a in &some { d.apps.icon(&a.id, 40 + round); }
                let mut n = 0;
                wait(&inbox, 15, |u| { n += usize::from(matches!(u, Update::Icon(..))); (n == some.len()).then_some(()) });
                println!("round {round}: (GDI objects, handles, CPU ms) {:?}", look());
            }
            let before = look();
            std::thread::sleep(Duration::from_secs(20));
            println!("20 s of nothing: {:?} -> {:?}", before, look());
            d.change(|s| { s.claude_code = false; s.clipboard_history = false; });
        }
        "update" => {
            let u = update::Updater::start(bus, Some(arg(1)), "0.0.1", dir().join("update"));
            println!("{:?}", wait(&inbox, 25, |u| if let Update::Update(s) = u { Some(s) } else { None }));
            if arg(2) == "get" { u.download(); wait(&inbox, 50, |u| if let Update::Update(s) = u { println!("{s:?}"); matches!(s, update::State::Ready { .. } | update::State::Failed(_)).then_some(()) } else { None }); }
        }
        "claude-server" => {
            let b = claude::Bridge::start(bus, dir().join("claude"));
            b.set_on(true);
            println!("listening: {}", b.listening());
            let say = match arg(1) { "allow" => claude::Decision::Allow, "deny" => claude::Decision::Deny, _ => claude::Decision::Terminal };
            wait(&inbox, 40, |u| { if let Update::Claude(e) = u { println!("{e:?}"); match e { claude::Event::Asks(r) => b.answer(r.id, say), claude::Event::Gone(_) => return Some(()), _ => {} } } None });
            std::thread::sleep(Duration::from_millis(300));
        }
        "claude-client" => {
            let mut input = vec![];
            std::io::Read::read_to_end(&mut std::io::stdin(), &mut input).unwrap();
            if let Some(o) = claude::hook(&dir().join("claude"), &input) { print!("{o}"); }
        }
        // what the exe's `main` does first
        "main" | "--claude-hook" => { if let Some(c) = claude::hook_main() { std::process::exit(c) } }
        _ => println!("see the top of examples/try_data.rs"),
    }
    let _ = data::default_dir;
}
/// In a window station of its own, which has its own clipboard: the user's is never read nor changed.
fn clip_test(bus: bus::Bus, inbox: &Inbox) {
    use windows::{Win32::{Foundation::*, System::{DataExchange::*, Memory::*, Ole::*}, UI::WindowsAndMessaging::*}, core::*};
    // every write has a window of its own that goes at once: Windows asks the last owner to let go, and one that
    // doesn't answer holds everybody up
    fn put(items: &[(u32, Vec<u8>)]) { unsafe {
        let own = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
        for _ in 0..50 { if OpenClipboard(Some(own)).is_ok() { break; } std::thread::sleep(Duration::from_millis(20)); }
        let _ = EmptyClipboard();
        for (f, b) in items { let m = GlobalAlloc(GMEM_MOVEABLE, b.len()).unwrap(); std::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(m) as *mut u8, b.len()); let _ = GlobalUnlock(m); let _ = SetClipboardData(*f, Some(HANDLE(m.0))); }
        let _ = CloseClipboard();
        let _ = DestroyWindow(own);
    } }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(name: PCWSTR, flags: u32, access: u32, security: *const u8) -> isize;
        fn SetProcessWindowStation(h: isize) -> i32;
        fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> isize;
        fn SetThreadDesktop(h: isize) -> i32;
    }
    unsafe {
        let station = CreateWindowStationW(PCWSTR::null(), 0, 0x37f, std::ptr::null());
        assert!(station != 0 && SetProcessWindowStation(station) != 0, "no window station of our own: stopped before touching anything");
        let desk = CreateDesktopW(w!("Default"), PCWSTR::null(), std::ptr::null(), 0, 0x1ff, std::ptr::null());
        assert!(desk != 0 && SetThreadDesktop(desk) != 0, "no desktop of our own: stopped before touching anything");
        OpenClipboard(None).unwrap();
        assert!(CountClipboardFormats() == 0, "a new clipboard is empty: stopped");
        CloseClipboard().unwrap();
        let text = |s: &str| (CF_UNICODETEXT.0 as u32, s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
        let c = clip::Clip::start(bus);
        let news = |secs| wait(inbox, secs, |u| if let Update::Clip(i) = u { Some(i) } else { None });
        put(&[text("tuck off")]);
        c.changed();
        println!("off: nothing kept: {}", news(1).is_none());
        c.set_on(true);
        put(&[text("tuck one ملاحظة")]);
        c.changed();
        println!("text kept: {}", news(3).is_some_and(|i| i[0].content == clip::Content::Text("tuck one ملاحظة".into())));
        let f = |n: PCWSTR| RegisterClipboardFormatW(n);
        for (name, format, v) in [("Exclude...", f(w!("ExcludeClipboardContentFromMonitorProcessing")), 1u32), ("Viewer Ignore", f(w!("Clipboard Viewer Ignore")), 1), ("CanInclude = 0", f(w!("CanIncludeInClipboardHistory")), 0)] {
            put(&[text("tuck secret"), (format, v.to_le_bytes().to_vec())]);
            c.changed();
            println!("{name}: left alone: {}", news(1).is_none());
        }
        put(&[text("tuck two"), (f(w!("CanIncludeInClipboardHistory")), 1u32.to_le_bytes().to_vec())]);
        c.changed();
        println!("CanInclude = 1: kept: {}", news(3).is_some_and(|i| i.len() == 2));
        // a 2x2 picture and a file list, as other programs put them
        let mut dib = vec![40u8, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]; dib.resize(40, 0); dib.extend((0..16u8).map(|i| i * 10));
        put(&[(CF_DIB.0.into(), dib)]);
        c.changed();
        let img = news(3).map(|i| i[0].content.clone());
        println!("picture kept, top row first: {}", matches!(&img, Some(clip::Content::Image(i)) if (i.w, i.h) == (2, 2) && i.bgra[..4] == [80, 90, 100, 255]));
        let seq = GetClipboardSequenceNumber();
        let ids: Vec<u64> = c.items().iter().map(|i| i.id).collect();
        c.copy(ids[2]);
        news(3);
        std::thread::sleep(Duration::from_millis(300));
        c.changed();
        let again = news(3).unwrap();
        println!("copy again: on the clipboard {}, on top {}, no double {}", GetClipboardSequenceNumber() != seq, again[0].id == ids[2], again.len() == 3);
        c.copy(ids[0]);
        news(3); std::thread::sleep(Duration::from_millis(300));
        c.changed();
        println!("the picture again is the same picture: {}", news(3).is_some_and(|i| i[0].id == ids[0] && i.len() == 3));
        c.set_on(false);
        println!("turned off: empty: {}", c.items().is_empty());
    }
}
