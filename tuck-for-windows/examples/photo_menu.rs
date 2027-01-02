//! Pictures of the small menu, drawn in memory. `photo_menu <folder>`
mod sample;
use tuck::{core::mood::Mood, ui::{gfx::Gfx, menu::{H, Panel, W}}};
fn main() {
    let to = std::env::args().nth(1).expect("folder");
    for arabic in [false, true] {
        for (name, chosen, hot, keys) in [("auto", None, None, false), ("read", Some(Mood::Read), Some(1), false), ("keys", Some(Mood::Nap), Some(2), true), ("settings", None, Some(5), false)] {
            let mut g = Gfx::offscreen(W, H, 2.0).unwrap(); g.rtl = arabic;
            let mut p = Panel::new(chosen, arabic, true); p.hot = hot; p.keys = keys;
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < 600 { g.begin(); p.draw(&g); g.present().unwrap(); }
            sample::save(&format!("{to}/menu-{name}-{}.png", if arabic { "ar" } else { "en" }), g.pixels().unwrap());
        }
    }
}
