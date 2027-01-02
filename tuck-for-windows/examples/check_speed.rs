//! Milliseconds a frame takes: the pill, open pages, a page sliding in.
mod sample;
use std::{sync::Arc, time::Instant};
use tuck::{data::settings::*, ui::{app::App, gfx::{Gfx, Rect, Color}, island::Island, window::{Scene, H, W}}};
use windows::Win32::Foundation::HWND;
fn main() {
    let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false); sample::sample(&mut app);
    let mut i = Island::new(app, None, HWND::default()); let g = Gfx::offscreen(W, H, 1.25).unwrap();
    println!("page picture for the slide works: {}", { g.begin(); let p = g.picture(Rect::new(0.0, 0.0, 50.0, 50.0), || g.rect(Rect::new(0.0, 0.0, 50.0, 50.0), 0.0, Color::hex(0xff0000))); if let Some(p) = &p { g.show(p, 0.0, 0.0, 1.0); } g.present().unwrap(); p.is_some() && g.pixels().unwrap().2[2] > 200 });
    let mut go = |n: &str, i: &mut Island| { let (mut all, mut worst, mut k) = (0.0, 0.0f64, 0); for _ in 0..90 { i.step(1.0 / 60.0); let t = Instant::now(); g.begin(); i.draw(&g); g.present().unwrap(); let ms = t.elapsed().as_secs_f64() * 1e3; all += ms; worst = worst.max(ms); k += 1; } println!("{n:<10} average {:.2} ms, worst {worst:.1} ms", all / k as f64); };
    go("pill", &mut i); for p in 0..13 { i.test_page(p); go(&format!("page {p}"), &mut i); }
}
