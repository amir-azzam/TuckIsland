//! Makes and drops the menu's drawing 60 times, each on a thread of its own as the real one, and prints what stays behind.
use tuck::ui::{gfx::Gfx, menu::{H, Panel, W}};
use windows::Win32::System::{ProcessStatus::*, Threading::*};
fn mem() -> f64 { unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); m.PrivateUsage as f64 / 1048576.0 } }
fn main() {
    for n in 0..=60 {
        if n % 10 == 0 { println!("after {n}: {:.1} MB", mem()); }
        let t = std::time::Instant::now();
        std::thread::spawn(|| { let g = Gfx::offscreen(W, H, 1.0).unwrap(); let mut p = Panel::new(None, false, true); for _ in 0..5 { g.begin(); p.draw(&g); g.present().unwrap(); } }).join().unwrap();
        if n == 1 { println!("one takes {} ms", t.elapsed().as_millis()); }
    }
}
