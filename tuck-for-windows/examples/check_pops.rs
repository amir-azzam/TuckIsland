//! What a pop-out leaves behind in memory, drawn in memory: many notices, then a running clock.
mod sample;
use std::sync::Arc;
use tuck::{bus::Event, data::settings::*, sys::notify::Notice, ui::{app::App, gfx::Gfx, island::Island, window::{Scene, H, W}}};
use windows::Win32::{Foundation::HWND, System::{ProcessStatus::*, Threading::*}};
fn mem() -> f64 { unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); m.PrivateUsage as f64 / 1048576.0 } }
fn main() {
    let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false); sample::sample(&mut app); app.media = Default::default(); app.timers = Default::default();
    let mut i = Island::new(app, None, HWND::default()); let g = Gfx::offscreen(W, H, 1.0).unwrap();
    let run = |i: &mut Island, n: usize| for _ in 0..n { if i.step(1.0 / 60.0) { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); } };
    run(&mut i, 300); let mut a = mem(); println!("start {a:.1}");
    for r in 0..6 { for n in 0..40u32 { let id = 1000 + r * 100 + n; i.event(Event::Notice(Notice { id, app_id: "x".into(), app: "Slack".into(), title: format!("Name {id}"), body: format!("message {n}"), icon: i.app.notices.last().and_then(|n| n.icon.clone()), at: chrono::Local::now(), old: false })); run(&mut i, 60); i.event(Event::NoticeGone(id)); i.outside(); i.test_page(2); run(&mut i, 3); i.input(tuck::ui::window::Input::Key(27), 0.0, 0.0); run(&mut i, 30); } let b = mem(); println!("40 notices: {b:.1} ({:+.0} KB each)", (b - a) * 1024.0 / 40.0); a = b; }
}
