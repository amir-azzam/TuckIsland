//! Opens every page again and again in memory and prints what stays behind.
mod sample;
use std::sync::Arc;
use tuck::{data::settings::*, ui::{app::App, gfx::Gfx, island::Island, window::{Input, Scene, H, W}}};
use windows::Win32::{Foundation::HWND, System::{ProcessStatus::*, Threading::*}};
fn mem() -> f64 { unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); m.PrivateUsage as f64 / 1048576.0 } }
fn main() {
    let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false);
    sample::sample(&mut app);
    println!("start {:.1}", mem());
    let mut i = Island::new(app, None, HWND::default());
    let mut g = Gfx::offscreen(W, H, 1.25).unwrap();
    println!("engine {:.1}", mem());
    let run_on = |g: &Gfx, i: &mut Island, n: u32| for _ in 0..n { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } };
    run_on(&g, &mut i, 60); println!("pill {:.1}", mem());
    for round in 0..6 {
        for p in 0..13 {
            i.test_page(p); run_on(&g, &mut i, 40);
            if round == 0 { println!("  page {p:2} {:.1}", mem()); }
        }
        i.input(Input::Leave, 0.0, 900.0); run_on(&g, &mut i, 40);
        println!("round {round}: {:.1}", mem());
    }
    run_on(&g, &mut i, 3000); println!("then 3000 steps of the pill: {:.1}", mem());
    for n in 0..3 {
        i.redraw(); drop(g); unsafe { let _ = windows::Win32::System::Memory::HeapCompact(windows::Win32::System::Memory::GetProcessHeap().unwrap(), Default::default()); }
        println!("engine thrown away: {:.1}", mem());
        g = Gfx::offscreen(W, H, 1.25).unwrap(); i.redraw(); run_on(&g, &mut i, 60); println!("fresh one, pill drawn: {:.1}", mem());
        for p in 0..13 { i.test_page(p); run_on(&g, &mut i, 40); } i.input(Input::Leave, 0.0, 900.0); run_on(&g, &mut i, 40); println!("round {n} again: {:.1}", mem());
    }
}
