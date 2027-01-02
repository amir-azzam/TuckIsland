//! Pictures of pages with sample data, drawn in memory: nothing appears on the screen.
//! `photo <page|settings|command> <en|ar> <out.png> [--empty] [--mouse x,y] [--click x,y] [--type text] [--wheel notches]`
//! x,y are inside the picture, in its own pixels / 2. `--click` presses, lets go, then draws again.
mod sample;
use std::{sync::Arc, time::Instant};
use chrono::NaiveDate;
use tuck::{data::settings::*, ui::{app::*, gfx::*, kit::*, pages, window::Input}};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let val = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let pt = |n: &str| val(n).and_then(|v| v.split_once(',').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))));
    let arabic = a[2] == "ar";
    let mut set = Settings::default();
    set.language = if arabic { Language::Ar } else { Language::En };
    set.favourites = ["files", "chrome", "calendar", "editor", "spotify"].map(String::from).to_vec();
    set.calendars = vec![CalendarLink { name: "Work".into(), url: "https://example.com/private.ics".into(), on: true }];
    set.notices.known = [("slack", "Slack"), ("wa", "WhatsApp"), ("dc", "Discord"), ("zap", "ZapFast")].map(|(i, n)| KnownApp { id: i.into(), name: n.into() }).to_vec(); set.notices.private = vec!["wa".into()]; set.notices.muted = vec!["dc".into()];
    if a.iter().any(|x| x == "--bottom") { set.dots = Dots::Bottom; }
    let mut app = App::new(Arc::new(set), arabic);
    if !a.iter().any(|x| x == "--empty") { sample::sample(&mut app); } else { app.fixed = Some((NaiveDate::from_ymd_opt(2026, 12, 30).unwrap().and_hms_opt(18, 40, 0).unwrap(), 0)); }
    let mut page = match a[1].as_str() { "settings" => pages::settings(), "command" => pages::command(), n => pages::page(*Page::ALL.iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(n)).expect("no such page")) };
    page.shown(&mut app);
    let mut m = Memory::default();
    let pad = 16.0;
    let mut went: Vec<Input> = vec![];
    let at = pt("--click").or(pt("--mouse"));
    if at.is_some() { went.push(Input::Move); }
    if pt("--click").is_some() { went.extend([Input::Down, Input::Up]); }
    if let Some(n) = val("--wheel").and_then(|n| n.parse::<usize>().ok()) { went.extend(std::iter::repeat_n(Input::Wheel(-1.0), n)); }
    if let Some(t) = val("--type") { went.extend(t.chars().map(Input::Char)); }
    let h = page.height(&app).max(pages::CARD);
    assert!(h <= pages::MAX_HEIGHT, "taller than MAX_HEIGHT: {h}");
    let mut g = Gfx::offscreen(pages::WIDTH, pages::MAX_HEIGHT + 2.0 * pad, 2.0).unwrap();
    g.rtl = arabic;
    let t = Instant::now();
    for step in 0..went.len() + 2 {
        if let (Some(i), Some((x, y))) = (step.checked_sub(1).and_then(|s| went.get(s)), at) { m.input(*i, x, y); }
        let h = page.height(&app).max(pages::CARD);
        let all = Rect::new(0.0, 0.0, pages::WIDTH, h + 2.0 * pad);
        g.begin();
        g.rect(all, 24.0, BLACK);
        let r = Rect { w: all.w - pad - pages::RAIL, ..all.inset(pad) };
        let r = if arabic { Rect { x: all.right() - pad - r.w, ..r } } else { r };
        let mut ui = Ui::new(&g, &mut m, r, arabic);
        page.draw(&mut ui, r, &mut app);
        ui.finish();
        g.present().unwrap();
        m.end();
    }
    use tuck::ui::kit::color::BLACK;
    sample::save(&a[3], g.pixels().unwrap());
    println!("{} {} height {} asked {:?} drawn in {:?}", a[1], a[2], page.height(&app), app.wants, t.elapsed());
}
