//! Plays an impatient user against the island in memory, at random, for as long as asked: `stress <minutes> <threads> [seed]`.
//! Nothing appears on the screen and no service runs. After every step: no panic, sizes that make sense, nothing drawn
//! outside `extent`, and after a while alone it must come to rest. Prints one line a minute; ends with an error on a fault.
mod sample;
use std::{panic, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};
use tuck::{bus::Event, core::mood::Mood, data::{self, settings::*, timer::{self, Ring}, claude, Update}, sys::notify::Notice, ui::{app::App, gfx::{Gfx, Rect}, island::Island, window::{Command, Dropped, Input, Scene, H, W}}};
use windows::Win32::{Foundation::HWND, System::{ProcessStatus::*, Threading::*}};

struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.roll() % n as u64) as usize }
    fn one(&mut self, in_: usize) -> bool { self.below(in_) == 0 }
    fn part(&mut self) -> f32 { self.below(10_000) as f32 / 10_000.0 }
}
const WORDS: [&str; 14] = ["", " ", "a", "Omar Adel", "يا باشا بخصوص ميعاد بكرة الساعة ٥", "👨‍👩‍👧‍👦🙂🔥", "one two three four five six seven eight nine ten eleven twelve thirteen", "line\nbreak\r\nand\ttab", "ـــــــــــ",
    "Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww", "\u{202e}turned\u{202c}", "\u{0}\u{1}\u{ffff}", "漢字かな交じり文", "e\u{301}\u{301}\u{301}\u{301}"];
fn mem() -> (f64, u32) { unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); let mut h = 0; let _ = GetProcessHandleCount(GetCurrentProcess(), &mut h); (m.PrivateUsage as f64 / 1048576.0, h) } }

fn event(d: &mut Dice, app: &App) -> Event {
    let word = |d: &mut Dice| WORDS[d.below(WORDS.len())].to_string();
    match d.below(16) {
        0 | 1 => Event::Notice(Notice { id: d.below(40) as u32, app_id: word(d), app: word(d), title: word(d), body: format!("{} {}", word(d), word(d).repeat(d.below(6))), icon: app.notices.first().and_then(|n| n.icon.clone()), at: chrono::Local::now(), old: d.one(6) }),
        2 => Event::NoticeGone(d.below(40) as u32),
        3 => { let mut m = app.media.clone(); if d.one(5) { m.current = None; } else if m.current.is_none() { m.current = Some(Default::default()); } if let Some(t) = &mut m.current { t.playing = d.one(2); t.video = d.one(4); t.title = word(d); t.artist = word(d); t.duration = [0.0, 1.0, 254.0, 1e7, f64::NAN][d.below(5)]; t.position = [0.0, 3.0, -5.0, 1e9, f64::NAN][d.below(5)]; t.can_seek = d.one(2); if d.one(4) { t.cover = None; } } Event::Media(m) }
        4 => { let mut a = app.audio.clone(); a.volume = d.part(); a.muted = d.one(4); if d.one(6) { a.apps.clear(); } if d.one(6) { a.outputs.clear(); } a.voice = d.one(5).then(|| tuck::sys::audio::Voice { id: "z".into(), name: word(d) }); Event::Audio(a) }
        5 => { let mut c = app.control.clone(); c.brightness = (!d.one(5)).then(|| d.part()); c.battery = (!d.one(5)).then(|| (d.below(101) as u8, d.one(2))); c.bluetooth = [None, Some(true), Some(false)][d.below(3)]; for x in &mut c.devices { x.connected = d.one(2); } for n in &mut c.networks { if d.one(5) { n.name = word(d); } } if d.one(8) { c.networks.clear(); c.devices.clear(); } Event::Control(c) }
        6 => Event::Data(Update::Rang(match d.below(4) { 0 => Ring::Alarm(timer::Alarm { id: d.below(9) as u64, hour: 7, minute: 30, label: word(d), ..Default::default() }), 1 => Ring::Countdown { label: word(d), total_ms: 60_000 }, 2 => Ring::Pomodoro { finished: timer::Phase::Work, next: timer::Phase::Work, round: 1 }, _ => Ring::Missed(timer::Alarm { label: word(d), ..Default::default() }) })),
        7 => Event::Data(Update::Claude(claude::Event::Asks(claude::Request { id: d.below(9) as u64, tool: word(d), what: word(d).repeat(1 + d.below(30)), description: word(d), input: word(d).repeat(d.below(60)), cut: d.one(3), project: word(d), folder: word(d) }))),
        8 => Event::Data(Update::Claude(claude::Event::Gone(d.below(9) as u64))),
        9 => Event::Data(Update::Claude(claude::Event::Finished { project: word(d), message: word(d) })),
        10 => Event::Data(Update::Downloaded("C:/x/very long name of a file.zip".into())),
        11 => { let mut l = app.todo.clone(); if d.one(3) { l.clear(); } else { while l.len() < d.below(400) { l.push(data::todo::Task { id: 1000 + l.len() as u64, text: word(d), done: d.one(3), created: chrono::Local::now() }); } } Event::Data(Update::Todo(l)) }
        12 => { let mut l = app.notes.clone(); if d.one(3) { l.clear(); } else { while l.len() < d.below(200) { l.push(data::notes::Note { id: 1000 + l.len() as u64, text: word(d).repeat(1 + d.below(9)), created: chrono::Local::now(), changed: chrono::Local::now() }); } } Event::Data(Update::Notes(l)) }
        13 => Event::Data(Update::Unsaved(d.one(2))),
        14 => { let mut t = (*app.timers).clone(); if d.one(2) { t.countdown = None; } t.pomodoro = None; Event::Data(Update::Timer(Arc::new(t))) }
        _ => { let mut s = (*app.settings).clone(); s.language = [Language::En, Language::Ar][d.below(2)]; s.dots = [Dots::Right, Dots::Bottom][d.below(2)]; s.position.side = [Side::Top, Side::Bottom, Side::Left, Side::Right][d.below(4)]; s.tuck = [None, None, Some(Mood::Dance), Some(Mood::Read), Some(Mood::Nap), Some(Mood::Knock), Some(Mood::Peek)][d.below(7)]; for p in &mut s.pages { p.shown = !d.one(6); } s.pages[0].shown = true; s.notices.quiet = d.one(8); s.notices.hide_text(); Event::Data(Update::Settings(Arc::new(s))) }
    }
}
trait Hide { fn hide_text(&mut self); }
impl Hide for NoticeRules { fn hide_text(&mut self) { if self.private.is_empty() { self.private.push("a".into()); } } }

fn act(d: &mut Dice, i: &mut Island, at: &mut (f32, f32)) -> &'static str {
    match d.below(24) {
        0..=6 => { *at = if d.one(4) { (d.part() * W, d.part() * H) } else { let r = i.extent(); (r.x + d.part() * r.w, r.y + d.part() * r.h) }; i.passing(at.0, at.1, d.one(2)); if i.hit(at.0, at.1) { i.input(Input::Move, at.0, at.1); } else { i.input(Input::Leave, at.0, at.1); } "move" }
        7..=10 => { if i.hit(at.0, at.1) { i.input(Input::Down, at.0, at.1); if !d.one(5) { i.input(Input::Up, at.0, at.1); } } "click" }
        11 => { i.input(Input::Up, at.0, at.1); "up" }
        12 | 13 => { i.input(Input::Wheel([-1.0, 1.0, -0.2, 6.0, -9.0][d.below(5)]), at.0, at.1); "wheel" }
        14 => { let k = [0x25u16, 0x26, 0x27, 0x28, 27, 13, 8, 46, 9, 36, 35][d.below(11)]; i.input(Input::Key(k), 0.0, 0.0); "key" }
        15 | 16 => { for c in WORDS[d.below(WORDS.len())].chars().take(30) { i.input(Input::Char(c), 0.0, 0.0); } "type" }
        17 => { i.test_page(d.below(13)); "page" }
        18 => { i.test_page(100 + d.below(2)); "settings or bar" }
        19 => { i.full_screen(d.one(2)); "full screen" }
        20 => { let w = match d.below(3) { 0 => Dropped::Files(vec!["C:/a/b.lnk".into()]), 1 => Dropped::Files(vec!["C:/a/قائمة.png".into(), "C:/x".into()]), _ => Dropped::Text(WORDS[d.below(WORDS.len())].into()) }; i.dropping(true, d.one(2).then(|| w.clone())); if d.one(2) { i.dropped(w); } else { i.dropping(false, None); } "drop" }
        21 => { i.command([Command::Bar, Command::Toggle, Command::Settings][d.below(3)]); "command" }
        22 => { i.outside(); "outside" }
        _ => { let e = event(d, &i.app); i.event(e); "event" }
    }
}

static STEPS: AtomicU64 = AtomicU64::new(0); static SHOWN: AtomicU64 = AtomicU64::new(0); static CHECKED: AtomicU64 = AtomicU64::new(0); static RESTS: AtomicU64 = AtomicU64::new(0); static FAULTS: AtomicU64 = AtomicU64::new(0);

/// One life of the island; what went wrong, if anything did.
fn life(seed: u64, until: Instant) -> Result<(), String> {
    let mut d = Dice(seed | 1);
    for _ in 0..8 { d.roll(); }
    let scale = [1.0, 1.25, 1.5, 1.75, 2.0][d.below(5)];
    let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false);
    if !d.one(5) { sample::sample(&mut app); }
    let mut i = Island::new(app, None, HWND::default());
    let g = Gfx::offscreen(W, H, scale).map_err(|e| format!("no canvas: {e}"))?;
    let mut at = (W / 2.0, 20.0);
    let mut last = std::collections::VecDeque::new();
    for n in 0..4000u32 {
        if Instant::now() > until { return Ok(()); }
        if d.one(3) { last.push_back(act(&mut d, &mut i, &mut at)); if last.len() > 12 { last.pop_front(); } }
        STEPS.fetch_add(1, Relaxed);
        if i.step([1.0 / 60.0, 1.0 / 144.0, 0.2, 0.0][d.below(4)]) {
            let e = i.extent();
            if ![e.x, e.y, e.w, e.h].iter().all(|v| v.is_finite() && v.abs() < 5000.0) { return Err(format!("extent {e:?} after {last:?}")); }
            SHOWN.fetch_add(1, Relaxed);
            // now and then the whole canvas is drawn and searched for what lies outside
            if n % 23 == 0 { g.begin(); i.draw(&g); g.present().unwrap(); CHECKED.fetch_add(1, Relaxed); if let Some(p) = stray(&g, e, scale) { return Err(format!("drawn outside {e:?} at {p:?}, scale {scale}, after {last:?}, {}", i.state())); } }
            else { g.begin_in(e); i.draw(&g); g.present().unwrap(); }
        }
        if n % 4 == 0 { std::thread::sleep(Duration::from_millis(1)); }
    }
    // everybody leaves: it folds, or waits for an answer, and stops drawing
    i.full_screen(false); i.event(Event::Media(Default::default())); let mut a = i.app.audio.clone(); a.voice = None; i.event(Event::Audio(a)); i.event(Event::Data(Update::Timer(Default::default())));
    let mut s = (*i.app.settings).clone(); s.tuck = None; i.event(Event::Data(Update::Settings(Arc::new(s))));
    i.input(Input::Up, 0.0, 590.0); i.input(Input::Leave, 0.0, 590.0); i.passing(0.0, 590.0, false); i.outside();
    for _ in 0..40 { i.step(0.05); std::thread::sleep(Duration::from_millis(2)); }
    // nobody can click elsewhere here, which would take the keyboard from an open field: Escape does it
    for _ in 0..3 { i.input(Input::Key(27), 0.0, 590.0); for _ in 0..4 { if i.step(1.0 / 60.0) { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); } } }
    i.input(Input::Leave, 0.0, 590.0);
    // what waits to be told is told first; an alarm rings for its minute
    let t = Instant::now();
    loop {
        let s: serde_json::Value = serde_json::from_str(&i.state()).unwrap();
        if s["pop"] == "Ring" || s["queue"] == 0 && s["pop"].is_null() || Instant::now() > until { break; }
        if t.elapsed() > Duration::from_secs(60) { return Err(format!("still telling after a minute: {}", i.state())); }
        if i.step(1.0 / 60.0) { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); } std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..150 { i.step(1.0 / 60.0); std::thread::sleep(Duration::from_millis(5)); }
    let t = Instant::now(); let mut drawn = 0;
    while t.elapsed() < Duration::from_millis(1500) { if i.step(1.0 / 60.0) { drawn += 1; g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); } std::thread::sleep(Duration::from_millis(5)); }
    RESTS.fetch_add(1, Relaxed);
    // his own small moves are at most 30 a second
    if drawn > 75 { return Err(format!("{drawn} pictures in 1.5 s while nothing happens, after {last:?}: {}", i.state())); }
    Ok(())
}
fn stray(g: &Gfx, e: Rect, scale: f32) -> Option<(u32, u32)> {
    let (w, _, px) = g.pixels().unwrap();
    let (l, t, r, b) = ((e.x * scale).floor() as i64, (e.y * scale).floor() as i64, (e.right() * scale).ceil() as i64, (e.bottom() * scale).ceil() as i64);
    px.chunks_exact(4).enumerate().find(|(n, p)| { let (x, y) = ((n % w as usize) as i64, (n / w as usize) as i64); p[3] > 8 && (x < l || x >= r || y < t || y >= b) }).map(|(n, _)| ((n % w as usize) as u32, (n / w as usize) as u32))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |n: usize, or: f64| a.get(n).and_then(|v| v.parse().ok()).unwrap_or(or);
    let until = Instant::now() + Duration::from_secs_f64(num(1, 1.0) * 60.0);
    unsafe { let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS); }
    let first = num(3, 0.0) as u64; let next = Arc::new(AtomicU64::new(if first > 0 { first } else { 1 }));
    let place = Arc::new(Mutex::new(String::new())); let p = place.clone();
    panic::set_hook(Box::new(move |i| { *p.lock().unwrap() = format!("{} {}", i.location().map(|l| l.to_string()).unwrap_or_default(), i.payload_as_str().unwrap_or("")); }));
    let threads: Vec<_> = (0..num(2, 4.0) as usize).map(|_| { let (next, place) = (next.clone(), place.clone()); std::thread::spawn(move || while Instant::now() < until {
        let seed = next.fetch_add(1, Relaxed);
        let r = panic::catch_unwind(|| life(seed.wrapping_mul(0x9E3779B97F4A7C15), until)).unwrap_or_else(|_| Err(format!("PANIC {}", place.lock().unwrap())));
        if let Err(e) = r { FAULTS.fetch_add(1, Relaxed); println!("FAULT seed {seed}: {}", e.chars().take(900).collect::<String>()); }
        if first > 0 { break; }
    }) }).collect();
    let mut said = Instant::now();
    while threads.iter().any(|t| !t.is_finished()) {
        std::thread::sleep(Duration::from_millis(200));
        if said.elapsed() > Duration::from_secs(60) || threads.iter().all(|t| t.is_finished()) { said = Instant::now(); let m = mem(); println!("{} lives {} steps {} pictures {} searched {} rests {} faults {} private {:.1} MB handles {}", chrono::Local::now().format("%T"), next.load(Relaxed), STEPS.load(Relaxed), SHOWN.load(Relaxed), CHECKED.load(Relaxed), RESTS.load(Relaxed), FAULTS.load(Relaxed), m.0, m.1); }
    }
    std::process::exit((FAULTS.load(Relaxed) > 0) as i32);
}
