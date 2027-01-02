//! Which of the first pins have a window on this PC now, and what it costs to ask. No titles are printed.
use tuck::{data::apps, sys::running, ui::dock::{crowded, first_pins}};
fn main() {
    let _com = apps::Com::new();
    let mut p = first_pins(&apps::list().unwrap());
    for p in &mut p { p.exe = running::target(&p.id); }
    let mut k = running::Known::default();
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let w = k.windows(&p);
        println!("asked in {:?}", t.elapsed());
        for (p, w) in p.iter().zip(&w) { println!("  {:16} {} windows, {} away, in front {}", p.name, w.len(), w.iter().filter(|w| w.small).count(), w.iter().any(|w| w.front)); }
    }
    let place = windows::Win32::Foundation::RECT { left: 725, top: 976, right: 1195, bottom: 1060 };
    let t = std::time::Instant::now(); let mut on = false;
    for _ in 0..100 { on = crowded(place); }
    println!("a window over its place: {on}, asked in {:?}", t.elapsed() / 100);
}
