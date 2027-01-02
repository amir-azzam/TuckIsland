//! What sliding is like: every movement at the pace of the screen, in a real see-through window far outside every screen, with the
//! hand-over and the wait for the screen as in the program. For each: pictures shown, pictures a second, the middle and the worst
//! time between two, how many came late (over 20 ms at 60 Hz), the work for one, the worst work, and how long the movement took.
//! `slide_times [scale]`
mod sample;
use std::{sync::Arc, time::Instant};
use tuck::{core::dock::Size, data::{apps, settings::*}, ui::{app::App, dock::Bar, gfx::Gfx, island::Island, material, window::{Scene, H, W}}};
use windows::{core::w, Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};

#[derive(Default)]
struct Times { gaps: Vec<f64>, work: Vec<f64>, all: f64 }
impl Times {
    fn say(&mut self, name: &str) {
        let (n, worst) = (self.gaps.len().max(1), self.gaps.iter().copied().fold(0.0, f64::max));
        let first = self.work.first().copied().unwrap_or(0.0);
        let late = self.gaps.iter().filter(|g| **g > 20.0).count();
        let mean = self.work.iter().sum::<f64>() / self.work.len().max(1) as f64;
        let top = self.work.iter().copied().fold(0.0, f64::max);
        self.gaps.sort_by(f64::total_cmp);
        println!("{name:26} {n:3} pictures {:5.1}/s  middle {:5.1}  worst {worst:5.1}  late {late:2}  work {mean:5.1}  first {first:5.1}  worst {top:5.1}  took {:4.0} ms", n as f64 / self.all * 1e3, self.gaps[self.gaps.len() / 2], self.all);
    }
}
fn window(w: i32, h: i32) -> HWND { unsafe {
    let inst = GetModuleHandleW(None).unwrap().into();
    unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, a, b) } }
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("TuckSlides"), ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("TuckSlides"), w!(""), WS_POPUP, -9000, -9000, w, h, None, None, Some(inst), None).unwrap();
    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    h
} }
/// `step` gives false when nothing moves any more.
fn run(name: &str, mut step: impl FnMut(f64) -> bool, mut draw: impl FnMut() -> f64) {
    let (mut t, start, mut last) = (Times::default(), Instant::now(), Instant::now());
    let mut dt = 1.0 / 60.0;
    loop {
        let began = Instant::now();
        if !step(dt) { break; }
        // up to the hand-over; the wait for the screen is not work
        let waited = draw();
        let now = Instant::now();
        t.work.push((now - began).as_secs_f64() * 1e3 - waited);
        t.gaps.push((now - last).as_secs_f64() * 1e3);
        dt = (now - last).as_secs_f64(); last = now;
        if start.elapsed().as_secs_f64() > 1.5 { break; }
    }
    t.all = start.elapsed().as_secs_f64() * 1e3;
    t.say(name);
}

fn main() {
    let scale: f32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let _com = apps::Com::new();
    material::renew(&Settings::default());
    println!("scale {scale}");
    // as in the program
    unsafe { use windows::Win32::System::Threading::*; let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL); }
    let h = window((W * scale) as i32, (H * scale) as i32);
    let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false);
    sample::sample(&mut app);
    app.timers = Default::default(); app.downloads = Default::default(); app.audio.voice = None; app.media.current = None; app.claude.clear();
    let i = std::cell::RefCell::new(Island::new(app, None, HWND::default()));
    let g = Gfx::new(h, W, H, scale).unwrap();
    let draw = || { let mut i = i.borrow_mut(); g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); g.waited() };
    for _ in 0..60 { i.borrow_mut().step(1.0 / 60.0); draw(); }
    let all: [(&str, Option<usize>); 11] = [("open, clock", Some(2)), ("to music", Some(3)), ("to notifications", Some(4)), ("to control centre", Some(5)), ("fold", None), ("open, notifications", Some(4)), ("fold again", None), ("open, settings", Some(100)), ("fold once more", None), ("open, picker", Some(103)), ("fold at last", None)];
    for (name, page) in all {
        // it rests between two, so the letters are given back as in use
        std::thread::sleep(std::time::Duration::from_millis(500));
        match page { Some(p) => i.borrow_mut().test_page(p), None => i.borrow_mut().test_fold() }
        run(name, |dt| i.borrow_mut().step(dt), draw);
    }
    // ---- the dock
    let pins = tuck::ui::dock::first_pins(&apps::list().unwrap());
    let k = scale * Size::default().by();
    let mut bar = Bar::new(pins, k); bar.how = Size::default();
    bar.sample(&[0, 1, 2], |p| if p.web() { None } else { apps::dock_icon(&p.id, (56.0 * k * 1.38) as u32) }, None);
    let (dw, dh) = bar.size();
    let h = window((dw * k).ceil() as i32, (dh * k).ceil() as i32);
    let g = Gfx::new(h, dw, dh, k).unwrap();
    let bar = std::cell::RefCell::new(bar);
    let draw = || { let b = bar.borrow(); g.begin_in(b.extent()); b.draw(&g); g.present().unwrap(); g.waited() };
    for (name, what) in [("dock comes", 1), ("dock goes", 0), ("dock comes again", 1)] {
        std::thread::sleep(std::time::Duration::from_millis(300));
        bar.borrow_mut().test_away(what == 0);
        run(name, |_| bar.borrow_mut().step(), draw);
    }
    // the mouse goes over it from end to end in 0.8 s, telling 125 times a second
    let start = Instant::now();
    run("mouse along the dock", |_| { let t = start.elapsed().as_secs_f32() / 0.8; let mut b = bar.borrow_mut(); if t < 1.0 { let (w, _) = b.size(); b.test_point(w * (0.2 + 0.6 * t)); } b.step() || t < 1.0 }, draw);
}
