//! Every icon at 16, 18 and 48, drawn in memory. `photo_icons <out.png>`
mod sample;
use tuck::ui::{gfx::*, icons};
fn main() {
    let all: Vec<char> = icons::all().collect();
    let rows = all.len().div_ceil(10);
    let g = Gfx::offscreen(1000.0, rows as f32 * 70.0, 2.0).unwrap();
    g.begin();
    g.rect(Rect::new(0.0, 0.0, 1000.0, rows as f32 * 70.0), 0.0, Color::hex(0));
    for (i, c) in all.iter().enumerate() {
        let (x, y) = ((i % 10) as f32 * 100.0, (i / 10) as f32 * 70.0);
        for (dx, s) in [(4.0, 16.0), (4.0, 18.0), (32.0, 48.0)] { g.icon(*c, Rect::new(x + dx, y + if s == 18.0 { 28.0 } else { 4.0 }, s, s), s, Color::hex(0xF5F5F7)); }
        g.text(&format!("{:X}", *c as u32), Rect::new(x, y + 52.0, 90.0, 14.0), Text::new(10.0, Color::hex(0x98989D)));
    }
    g.present().unwrap();
    sample::save(&std::env::args().nth(1).expect("out.png"), g.pixels().unwrap());
}
