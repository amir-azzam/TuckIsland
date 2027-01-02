//! Which part of a picture of the open notch costs what: this thread's own processor time, so other programs do not count.
mod sample;
use std::sync::Arc;
use tuck::{data::settings::*, ui::{app::App, gfx::*, island::Island, notch, window::{Scene, H, W}}};
use windows::Win32::{Foundation::HWND, System::{Performance::*, WindowsProgramming::QueryThreadCycleTime, Threading::GetCurrentThread}};
fn cycles() -> f64 { let mut c = 0; unsafe { let _ = QueryThreadCycleTime(GetCurrentThread(), &mut c); } c as f64 }
fn main() {
    // cycles in a millisecond of work
    let mut f = 0; unsafe { let _ = QueryPerformanceFrequency(&mut f); }
    let rate = (0..20).map(|_| { let (t, c) = (std::time::Instant::now(), cycles()); let mut x = 1u64; for n in 0..3_000_000u64 { x = std::hint::black_box(x.wrapping_mul(n | 1)); } std::hint::black_box(x); (cycles() - c) / t.elapsed().as_secs_f64() / 1e3 }).fold(0.0, f64::max);
    let r = Rect::new((W - 380.0) / 2.0, 0.0, 380.0, 400.0);
    let run = |n: &str, f: &mut dyn FnMut(&Gfx)| { let g = Gfx::offscreen(W, H, 1.0).unwrap(); let mut c = 0.0; for k in 0..60 { if k == 10 { c = cycles(); } g.begin_in(r.inset(-36.0)); f(&g); g.present().unwrap(); } println!("{n:44} {:6.2} ms", (cycles() - c) / 50.0 / rate); };
    let white = Color::hex(0xffffff);
    run("nothing", &mut |_| {});
    run("the body and its shadow", &mut |g| notch::body(g, r, notch::QUIET));
    run("a mask of its shape, one tile", &mut |g| { notch::clip(g, r); g.rect(r, 0.0, white); g.unclip(); });
    run("a fade, one tile", &mut |g| { g.clip(r, 0.0, 0.5); g.rect(Rect::new(r.x, 40.0, 100.0, 40.0), 8.0, white); g.unclip(); });
    run("ten cards of 340 by 68", &mut |g| for n in 0..5 { g.rect(Rect::new(r.x + 20.0, 40.0 + n as f32 * 72.0, 340.0, 68.0), 12.0, white.a(0.1)); g.rect(Rect::new(r.x + 20.0, 40.0 + n as f32 * 72.0, 340.0, 68.0), 12.0, white.a(0.1)); });
    run("ten cards in a mask", &mut |g| { notch::clip(g, r); for n in 0..10 { g.rect(Rect::new(r.x + 20.0, 40.0 + n as f32 * 36.0, 340.0, 34.0), 12.0, white.a(0.1)); } g.unclip(); });
    run("forty words", &mut |g| for n in 0..40 { g.text("Something to read", Rect::new(r.x + 20.0 + (n % 2) as f32 * 170.0, 40.0 + (n / 2) as f32 * 17.0, 160.0, 17.0), Text::new(13.0, white)); });
    for (name, page) in [("clock", 2), ("music", 3), ("notifications", 4), ("control", 5), ("settings", 100), ("picker", 103)] {
        let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false);
        sample::sample(&mut app);
        app.timers = Default::default(); app.downloads = Default::default(); app.claude.clear(); app.audio.voice = None;
        let mut i = Island::new(app, None, HWND::default());
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        for _ in 0..60 { i.step(1.0 / 60.0); }
        i.test_page(page);
        let (mut all, mut n, mut most) = (0.0f64, 0, 0.0f64);
        while n < 60 { let c = cycles(); let go = i.step(1.0 / 60.0); if go { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); } let t = (cycles() - c) / rate; if !go { break; } all += t; most = most.max(t); n += 1; }
        println!("opening, {name:35} {:6.2} ms a picture, the worst {most:.1}, {n} pictures", all / n as f64);
        let mut last = 0.0; for _ in 0..10 { let c = cycles(); g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); last = (cycles() - c) / rate; }
        println!("open and still, {name:28} {last:6.2} ms");
        i.test_fold(); let c = cycles(); i.step(1.0 / 60.0); g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); println!("first of folding, {name:26} {:6.2} ms", (cycles() - c) / rate);
    }
}
