//! His whole desktop with every widget, drawn in memory over his own wallpaper, which is only read; nothing appears on the screen.
//! `photo_widgets <folder>` makes widgets-all.png (filled with examples), widgets-first.png (nothing filled in yet: what he sees
//! on the first day) and picker.png. `photo_widgets <folder> plain`: over hills drawn here and without a dock, for showing to others.
mod sample;
use std::sync::Arc;
use tuck::{core::{dock::Pin, mood::Mood}, data::{apps, settings::*}, ui::{app::App, dock::Bar, gfx::*, island::Island, material, window::{Input, Scene, H, W}}, widgets::{*, draw, image, layout, picker::Pictures, wallpaper::{Desk, Windows}}};
use windows::Win32::Foundation::HWND;

fn save(g: &Gfx, path: &str) {
    let (w, h, mut p) = g.pixels().unwrap();
    for p in p.chunks_exact_mut(4) { p.swap(0, 2); p[3] = 255; }
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&p).unwrap();
}
/// The notch, folded or with a page open, every spring at rest.
fn notch(mut a: App, page: Option<usize>, scale: f32, wheel: f32) -> tuck::bus::Image {
    let s = Arc::make_mut(&mut a.settings); s.tuck = Some(Mood::Awake); (s.dock.on, s.dock.hide_taskbar) = (true, true);
    let mut i = Island::new(a, None, HWND::default());
    let g = Gfx::offscreen(W, H, scale).unwrap();
    let run = |i: &mut Island, n| for _ in 0..n { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } };
    run(&mut i, 240);
    if let Some(p) = page { i.test_page(p); run(&mut i, 240); i.input(Input::Move, W / 2.0, 200.0); if wheel != 0.0 { i.input(Input::Wheel(wheel), W / 2.0, 200.0); } run(&mut i, 60); std::thread::sleep(std::time::Duration::from_millis(300)); run(&mut i, 60); }
    g.begin(); i.draw(&g); g.present().unwrap();
    let (w, h, p) = g.pixels().unwrap();
    tuck::bus::Image { w, h, bgra: Arc::new(p) }
}

/// A dusk of our own.
fn hills() -> tuck::bus::Image {
    let g = Gfx::offscreen(1920.0, 1080.0, 1.0).unwrap();
    g.begin();
    g.rect_fade(Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, Color::hex(0x24305E), Color::hex(0xE89A6B), 0.85);
    g.circle(1180.0, 560.0, 58.0, Color::hex(0xFFF0CF));
    for (x, y, r, c) in [(300.0, 1750.0, 1060.0, 0x6B5B86), (1500.0, 1820.0, 1080.0, 0x5A4C78), (900.0, 2060.0, 1240.0, 0x40395F), (100.0, 2300.0, 1400.0, 0x2C2A48), (1800.0, 2320.0, 1420.0, 0x23233D)] { g.circle(x, y, r, Color::hex(c)); }
    g.present().unwrap();
    let (w, h, p) = g.pixels().unwrap();
    tuck::bus::Image { w, h, bgra: Arc::new(p) }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let _com = apps::Com::new();
    material::renew(&Settings::default());
    let plain_one = a.get(2).is_some_and(|p| p == "plain");
    let pins: Vec<Pin> = tuck::ui::dock::first_pins(&apps::list().unwrap());
    let size = tuck::core::dock::Size::default();
    let mut bar = Bar::new(pins, size.by()); bar.how = size;
    bar.sample(&[0, 1, 2], |p| if p.web() { None } else { apps::dock_icon(&p.id, 77) }, None);
    let dock = {
        let (w, h) = bar.size();
        let g = Gfx::offscreen(w, h, size.by()).unwrap();
        g.begin(); bar.draw(&g); g.present().unwrap();
        let (w, h, p) = g.pixels().unwrap();
        tuck::bus::Image { w, h, bgra: Arc::new(p) }
    };
    let wall = if plain_one { hills() } else { image::load(&Windows.now().unwrap(), 1920, 1080).unwrap() };
    let theme = if plain_one { look::of(look::Look::Wallpaper, Some(&wall)) } else { material::now() };
    let all = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(21, 45, 0).unwrap();
    let today = now.date();
    let plain = || { let mut s = App::new(Arc::default(), false); s.fixed = Some((now, 1_000_000)); s };
    // the examples: those of the picker, with a few words of their own
    let mut app = plain();
    let c = &mut Arc::make_mut(&mut app.settings).widgets;
    c.on = Kind::ALL.to_vec();
    let day = |n: u32| chrono::NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
    let habit = |name: &str, d: &[u32]| Habit { name: name.into(), done: d.iter().map(|d| day(*d)).collect() };
    c.habits = vec![habit("Read", &[28, 29, 31]), habit("Train", &[29, 30]), habit("Walk", &[28, 29, 30, 31])];
    c.countdown = Some(Countdown { name: "Trip".into(), date: chrono::NaiveDate::from_ymd_opt(2027, 1, 24).unwrap() });
    c.water = Water { goal: 8, cups: 5, day: Some(today) };
    c.book = Some(Book { name: "The long river".into(), page: 84, pages: 312 });
    app.notes = vec![tuck::data::notes::Note { id: 1, text: "Milk and bread\nAsk about the parcel\nShoes for the walk".into(), created: chrono::Local::now(), changed: chrono::Local::now() }];
    let at = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
    let kept = [today, today.succ_opt().unwrap()].map(|d| (d, [at(5, 17), at(11, 57), at(14, 46), at(17, 5), at(18, 28)])).to_vec();
    let (pictures, config) = (Pictures::of(&app), app.settings.widgets.clone());
    let mut feed = pictures.feed.clone();
    feed.prayers = kept.clone();
    if let Some(s) = &mut feed.song { s.title = "Northern Line".into(); s.artist = "Hollow Coast".into(); s.line = Some("and every window learns your name".into()); s.cover = feed.newest.get(2).cloned(); }
    feed.weather = Some(Weather { city: "Cairo".into(), temp: 15.0, min: 11.0, max: 21.0, sky: Sky::Partly, day: false });
    let empty = Config { on: Kind::ALL.to_vec(), ..Default::default() };
    let first = Feed { prayers: kept, ..Default::default() };
    for (name, f, c) in [("widgets-all", &feed, &config), ("widgets-first", &first, &empty)].into_iter().take(if plain_one { 1 } else { 2 }) {
        let g = Gfx::offscreen(1920.0, 1080.0, 1.0).unwrap();
        g.begin();
        g.image(&wall, all, 0.0, 1.0);
        for (k, x, y, w, h) in layout::arrange(c, (1920.0, 1080.0)) { draw::widget(&g, k, Rect::new(x, y, w, h), &theme, f, c, now, false); }
        g.image(&notch(plain(), None, 1.0, 0.0), Rect::new(960.0 - W / 2.0, 0.0, W, H), 0.0, 1.0);
        if !plain_one { g.image(&dock, Rect::new(((1920 - dock.w) / 2) as f32, 1080.0 - dock.h as f32, dock.w as f32, dock.h as f32), 0.0, 1.0); }
        g.present().unwrap();
        save(&g, &format!("{}/{name}.png", a[1]));
    }
    if plain_one { return; }
    // the picker, opened from a widget: its first part and its end
    let g = Gfx::offscreen(1560.0, 960.0, 1.0).unwrap();
    g.begin();
    g.image(&wall, Rect::new(0.0, 0.0, 1560.0, 960.0), 0.0, 1.0);
    for (n, wheel) in [0.0, -8.0].into_iter().enumerate() {
        let mut p = plain(); p.settings = app.settings.clone(); Arc::make_mut(&mut p.settings).widgets.set_on(Kind::Line, false); p.notes = app.notes.clone();
        let i = notch(p, Some(103), 1.8, wheel);
        let cut = Rect::new(n as f32 * 780.0, 0.0, 780.0, 960.0);
        g.clip(cut, 0.0, 1.0); g.image(&i, Rect::new(cut.cx() - i.w as f32 / 2.0, 0.0, i.w as f32, i.h as f32), 0.0, 1.0); g.unclip();
    }
    g.present().unwrap();
    save(&g, &format!("{}/picker.png", a[1]));
}
