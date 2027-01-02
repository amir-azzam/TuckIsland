//! The dock drawn in memory over a picture, with the icons of this PC's own apps, and a widget's empty card in the same
//! material to compare. The wallpaper is only read. `photo_dock <out.png> [mouse on icon n]`
mod sample;
use tuck::{core::dock::Pin, data::{apps, settings::Settings}, ui::{dock::Bar, gfx::{Gfx, Rect}, material}, widgets::{image, wallpaper::{Desk, Windows}}};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let _com = apps::Com::new();
    material::renew(&Settings::default());
    println!("{:?}", material::now());
    let pins: Vec<Pin> = tuck::ui::dock::first_pins(&apps::list().unwrap());
    let size = tuck::core::dock::Size::default();
    let mut b = Bar::new(pins, size.by()); b.how = size;
    b.sample(&[0, 1, 2], |p| if p.web() { None } else { apps::dock_icon(&p.id, 77) }, a.get(2).and_then(|n| n.parse().ok()));
    let (w, h) = { let s = b.size(); (s.0 * size.by(), s.1 * size.by()) };
    let wall = image::load(&Windows.now().unwrap(), 1920, 1080).unwrap();
    let g = Gfx::offscreen(1920.0, 1080.0, 1.0).unwrap();
    g.begin();
    g.image(&wall, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, 1.0);
    material::panel(&g, Rect::new(24.0, 374.0, 228.0, 168.0), material::RADIUS, &material::now());
    g.transform(1.0, 0.0, 0.0, (1920.0 - w) / 2.0, 1080.0 - h);
    b.draw(&g);
    g.present().unwrap();
    sample::save(&a[1], g.pixels().unwrap());
}
