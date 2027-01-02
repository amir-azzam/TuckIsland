//! One tour over his whole desktop, drawn in memory by the real engine (`core::life`): `tour <wallpaper> <folder>`.
//! Every picture goes to ffmpeg as it is made; `tour <wallpaper> <folder> strip` saves the close-ups as numbered pictures.
mod sample;

use std::{io::Write, path::Path, process::{Command, Stdio}, sync::Arc};
use tuck::{bus::Image, core::mood::Mood, data::{apps, settings::*}, sys::lyrics::Lyrics, ui::{app::App, gfx::*, island::Island, window::{Input, Scene, H, W}}};
use tuck::{core::{life::{self, *}, tuck::Act}, ui::out::{self, Easel}, widgets::{self, Config, Countdown, Feed, Habit, Kind, Sky, Song, Weather}};
use windows::Win32::Foundation::HWND;

fn cut(i: &Image, x: u32, y: u32, w: u32, h: u32) -> Image {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h { let a = ((row * i.w + x) * 4) as usize; out.extend_from_slice(&i.bgra[a..a + (w * 4) as usize]); }
    Image { w, h, bgra: Arc::new(out) }
}
fn image(g: &Gfx) -> Image { let (w, h, p) = g.pixels().unwrap(); Image { w, h, bgra: Arc::new(p) } }
fn sleeve() -> Image {
    let g = Gfx::offscreen(240.0, 240.0, 1.0).unwrap();
    g.begin();
    g.rect_fade(Rect::new(0.0, 0.0, 240.0, 240.0), 0.0, Color::hex(0x2A1B5E), Color::hex(0xE0567A), 1.0);
    g.circle(150.0, 104.0, 46.0, Color::hex(0xFFE3C4));
    for (n, y) in [150.0, 172.0, 196.0].into_iter().enumerate() { g.rect(Rect::new(0.0, y, 240.0, 9.0 + n as f32 * 4.0), 0.0, Color::hex(0x2A1B5E).a(0.55)); }
    g.present().unwrap();
    image(&g)
}
/// The notch at rest with its song, without him: he is drawn here.
fn notch(song: &Image, scale: f32) -> Image {
    let mut set = Settings { language: Language::En, lyrics: true, tuck: Some(Mood::Awake), ..Default::default() };
    (set.dock.on, set.dock.hide_taskbar) = (true, true);
    let mut a = App::new(Arc::new(set), false);
    sample::sample(&mut a);
    a.fixed = Some((chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(19, 13, 0).unwrap(), 1_000_000));
    a.downloads = Default::default(); a.claude.clear(); a.audio.mic_in_use.clear(); a.control.language = "EN".into(); a.timers = Default::default();
    a.lyrics = Lyrics { lines: vec![(90.0, "the lamps come on along the river".into()), (100.0, "and every window learns your name".into()), (110.0, "stay".into())], ..a.lyrics.clone() };
    if let Some(t) = &mut a.media.current { t.cover = Some(song.clone()); }
    let mut i = Island::new(a, None, HWND::default());
    let g = Gfx::offscreen(W, H, scale).unwrap();
    for _ in 0..240 { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } }
    std::thread::sleep(std::time::Duration::from_millis(300));
    i.input(Input::Leave, -500.0, 900.0);
    for _ in 0..240 { i.step(1.0 / 60.0); }
    g.begin(); i.draw(&g); g.present().unwrap();
    let n = image(&g);
    let mut px = (*n.bgra).clone();
    // his own room on the tab: black above its edge, nothing below
    let left = 960.0 - W / 2.0;
    let at = |v: f32| (v * scale) as u32;
    for y in 0..at(60.0) { for x in at(1092.0 - left)..at(1129.0 - left) { let o = ((y * n.w + x) * 4) as usize; px[o..o + 4].copy_from_slice(if y < at(22.0) { &[0, 0, 0, 255] } else { &[0, 0, 0, 0] }); } }
    Image { bgra: Arc::new(px), ..n }
}
fn dock(scale: f32) -> Image {
    let pins = tuck::ui::dock::first_pins(&apps::list().unwrap_or_default());
    let icons: Vec<Option<Image>> = pins.iter().map(|p| if p.web() { None } else { apps::icon(&p.id, 112) }).collect();
    let mut b = tuck::ui::dock::Bar::new(pins.clone(), scale);
    b.sample(&[0, 1, 2], |p| pins.iter().position(|q| q == p).and_then(|n| icons[n].clone()), None);
    let (w, h) = b.size();
    let own = Gfx::offscreen(w, h, scale).unwrap();
    own.begin(); b.draw(&own); own.present().unwrap();
    image(&own)
}
struct Desk { scenes: Vec<Image>, wall: Image, small: Image, song: Image, config: Config }
impl Desk {
    fn new(wall: &Path) -> Self {
        let day = |n: u32| chrono::NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
        let config = Config {
            on: Kind::ALL.to_vec(), countdown: Some(Countdown { name: "Trip".into(), date: chrono::NaiveDate::from_ymd_opt(2027, 1, 24).unwrap() }),
            habits: vec![Habit { name: "Read".into(), done: vec![day(28), day(29), day(31)] }, Habit { name: "Train".into(), done: vec![day(29), day(30)] }, Habit { name: "Quran".into(), done: vec![day(28), day(29), day(30), day(31)] }],
            photos: Some("x".into()), water: widgets::Water { goal: 8, cups: 5, day: Some(day(31)) }, book: Some(widgets::Book { name: "The long river".into(), page: 84, pages: 312 }), ..Default::default()
        };
        tuck::ui::material::renew(&Settings::default());
        // the drawn pictures of the picker stand for his photos
        let scenes = widgets::picker::Pictures::of(&App::new(Arc::default(), false)).feed.newest;
        Self { scenes, small: widgets::image::load(wall, 64, 36).unwrap(), wall: widgets::image::load(wall, 4096, 4096).expect("wallpaper"), song: sleeve(), config }
    }
    /// The whole desktop without him: plain, and with the first task ticked.
    fn pictures(&self, scale: f32) -> [Image; 2] {
        let (tab, bar) = (notch(&self.song, scale), dock(scale));
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let at = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let theme = widgets::look::of(widgets::look::Look::Wallpaper, Some(&self.small));
        [false, true].map(|ticked| {
            let feed = Feed {
                song: Some(Song { title: "Northern Line".into(), artist: "Hollow Coast".into(), cover: Some(self.song.clone()), playing: true, line: Some("and every window learns your name".into()), at: Some(0.4) }),
                todo: vec![(1, "Send the client report".into(), ticked), (2, "Review the funnel copy".into(), false), (3, "Call the bank".into(), false), (4, "Back up the vault".into(), true)],
                weather: Some(Weather { city: "Cairo".into(), temp: 17.0, min: 12.0, max: 22.0, sky: Sky::Partly, day: false }),
                prayers: [day, day.succ_opt().unwrap()].map(|d| (d, [at(5, 17), at(11, 57), at(14, 46), at(17, 5), at(18, 28)])).to_vec(),
                somewhere: true, photos: self.scenes.iter().take(2).cloned().collect(),
                newest: self.scenes.clone(), note: Some("Milk and bread\nAsk about the parcel\nShoes for the walk".into()),
            };
            let g = Gfx::offscreen(1920.0, 1080.0, scale).unwrap();
            g.begin();
            g.image(&self.wall, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, 1.0);
            for (k, x, y, w, h) in widgets::layout::arrange(&self.config, (1920.0, 1080.0)) { widgets::draw::widget(&g, k, Rect::new(x, y, w, h), &theme, &feed, &self.config, day.and_time(at(19, 13)), false); }
            let (w, h) = (bar.w as f32 / scale, bar.h as f32 / scale);
            g.image(&bar, Rect::new((960.0 - w / 2.0).round(), 1080.0 - h, w, h), 0.0, 1.0);
            g.image(&tab, Rect::new(960.0 - W / 2.0, 0.0, W, H), 0.0, 1.0);
            g.present().unwrap();
            image(&g)
        })
    }
    fn world(&self) -> World {
        let mut places = vec![Place { id: Id::Notch, l: 784.0, t: 0.0, r: 1136.0, b: 22.0, scale: 1.0 }, Place { id: Id::Dock, l: 727.0, t: 977.0, r: 1193.0, b: 1060.0, scale: 1.0 }];
        for (k, x, y, w, h) in widgets::layout::arrange(&self.config, (1920.0, 1080.0)) {
            let id = match k { Kind::Playing => Widget::Music, Kind::Todo => Widget::Todo, Kind::Prayer => Widget::Prayer, Kind::Weather => Widget::Weather, o => Widget::Other(o as u8) };
            places.push(Place { id: Id::Widget(id), l: x, t: y, r: x + w, b: y + h, scale: 1.0 });
        }
        World { home: Home { x: 1110.0, y: 28.0, edge: 22.0, k: 32.0 / 28.0, scale: 1.0, shut: false }, over: vec![], places, screens: vec![([0.0, 0.0, 1920.0, 1080.0], 1.0)] }
    }
}
/// Premultiplied BGRA over a picture that is wholly there.
fn over(to: &mut [u8], (tw, th): (i32, i32), (w, h, px): &(u32, u32, Vec<u8>), x: i32, y: i32, alpha: f32) {
    let much = (alpha * 256.0) as u32;
    for j in 0..*h as i32 { for i in 0..*w as i32 {
        let (tx, ty) = (x + i, y + j);
        if tx < 0 || ty < 0 || tx >= tw || ty >= th { continue; }
        let s = &px[((j * *w as i32 + i) * 4) as usize..][..4];
        if s[3] == 0 { continue; }
        let d = &mut to[((ty * tw + tx) * 4) as usize..][..4];
        for c in 0..3 { d[c] = ((s[c] as u32 * much >> 8) + d[c] as u32 * (255 - (s[3] as u32 * much >> 8)) / 255).min(255) as u8; }
    } }
}
/// The part around him, so many times as large, in a frame.
const ZOOM: f32 = 4.5;
const LENS: i32 = 420;
const AT: (i32, i32) = (1476, 632);
const DT: f64 = 1.0 / 60.0;
const LONG: f64 = 13.2;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let strip = a.get(3).is_some_and(|s| s == "strip");
    let _com = apps::Com::new();
    let d = Desk::new(Path::new(&a[1]));
    let (small, large) = (d.pictures(1.0), d.pictures(3.0));
    let mut film = (!strip).then(|| Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", "1920x1080", "-r", "60", "-i", "-", "-c:v", "libx264", "-crf", "10", "-preset", "medium", "-pix_fmt", "yuv444p", &format!("{}/tour.mkv", a[2])]).stdin(Stdio::piped()).spawn().unwrap());
    let (mut life, mut him) = (Life::new(), out::at_home());
    let mut todo: Vec<(f64, life::Event)> = vec![(0.0, life::Event::Places(d.world())), (0.6, life::Event::Music(true)), (5.0, life::Event::Ticked), (7.3, life::Event::Night(true))];
    const TICKED: f64 = 4.85;
    let mut said = Act::None;
    let half = LENS as f32 / ZOOM / 2.0;
    let mut view = (1110.0f32, half);
    for n in 0..(LONG * 60.0) as usize {
        let now = n as f64 * DT;
        let events: Vec<life::Event> = todo.iter().filter(|e| e.0 <= now).map(|e| e.1.clone()).collect();
        todo.retain(|e| e.0 > now);
        let f = life.step(now, true, &events);
        if f.body.act != said { said = f.body.act; println!("{n:4} {now:6.2} {said:?} at {:.0},{:.0}", f.x, f.y); }
        out::pose(&mut him, &f, DT, true);
        let pick = (now >= TICKED) as usize;
        let mut out = (*small[pick].bgra).clone();
        let behind = out::behind(&f);
        let e = Easel::new(f.k as f64).unwrap();
        let p = e.draw(&him, ((f.x - f.x.floor()) as f64, (f.y - f.y.floor()) as f64), behind).unwrap();
        over(&mut out, (1920, 1080), &p, f.x.floor() as i32 - e.foot.0, f.y.floor() as i32 - e.foot.1, f.alpha);
        // the lens follows him, softly while he is about one place
        let want = (f.x.clamp(half, 1920.0 - half), (f.y - 12.0).clamp(half, 1080.0 - half));
        let far = (want.0 - view.0).hypot(want.1 - view.1);
        let ease = if far > 14.0 { 0.5 } else { 0.12 };
        view = (view.0 + (want.0 - view.0) * ease, view.1 + (want.1 - view.1) * ease);
        let (l, t) = (view.0 - half, view.1 - half);
        let mut lens = vec![0u8; (LENS * LENS * 4) as usize];
        let big = &large[pick];
        for y in 0..LENS { for x in 0..LENS {
            let (sx, sy) = (((l + x as f32 / ZOOM) * 3.0) as u32, ((t + y as f32 / ZOOM) * 3.0) as u32);
            let s = ((sy.min(big.h - 1) * big.w + sx.min(big.w - 1)) * 4) as usize;
            lens[((y * LENS + x) * 4) as usize..][..4].copy_from_slice(&big.bgra[s..s + 4]);
        } }
        let e = Easel::new((f.k * ZOOM) as f64).unwrap();
        let q = e.draw(&him, (0.0, 0.0), behind).unwrap();
        let foot = (((f.x - l) * ZOOM).round() as i32, ((f.y - t) * ZOOM).round() as i32);
        over(&mut lens, (LENS, LENS), &q, foot.0 - e.foot.0, foot.1 - e.foot.1, f.alpha);
        const R: i32 = 28;
        for y in 0..LENS { for x in 0..LENS {
            let (cx, cy) = ((R - x).max(x - (LENS - 1 - R)).max(0) as f32, (R - y).max(y - (LENS - 1 - R)).max(0) as f32);
            let r = if cx > 0.0 && cy > 0.0 { cx.hypot(cy) } else { cx.max(cy) };
            if r > R as f32 { continue; }
            let o = (((AT.1 + y) * 1920 + AT.0 + x) * 4) as usize;
            if r > R as f32 - 3.0 { out[o..o + 4].copy_from_slice(&[255, 255, 255, 255]); } else { out[o..o + 4].copy_from_slice(&lens[((y * LENS + x) * 4) as usize..][..4]); }
        } }
        if let Some(c) = &mut film { c.stdin.as_mut().unwrap().write_all(&out).unwrap(); continue; }
        for p in lens.chunks_exact_mut(4) { p.swap(0, 2); p[3] = 255; }
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(format!("{}/s{n:04}.png", a[2])).unwrap()), LENS as u32, LENS as u32);
        e.set_color(png::ColorType::Rgba); e.set_compression(png::Compression::Fast);
        e.write_header().unwrap().write_image_data(&lens).unwrap();
    }
    if let Some(mut c) = film { drop(c.stdin.take()); c.wait().unwrap(); }
}
