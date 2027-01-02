//! The small pictures in the picker: each widget as it is drawn on the desktop, only smaller. What he has filled in is shown; for
//! the rest there are plain words ("Your habit"), never made-up entries that look like his.
use super::{Book, Config, Countdown, Feed, Habit, Kind, Sky, Song, Water, Weather, draw, prayer};
use crate::{bus::Image, ui::{app::App, gfx::{Color, Gfx, Picture, Rect}, material, window}};
use chrono::TimeDelta;
use std::{cell::RefCell, sync::Arc};

pub struct Pictures { pub feed: Feed, config: Config, /** each drawn once, with its place and the scale */ made: RefCell<Vec<(Kind, Rect, f32, Picture)>> }

/// Hills under a sky, for a print nobody has put a photo in yet.
fn scene(sky: (u32, u32), hills: [u32; 2], sun: (f32, f32)) -> Option<Image> {
    let g = Gfx::offscreen(160.0, 160.0, 1.0).ok()?;
    g.begin();
    g.rect_fade(Rect::new(0.0, 0.0, 160.0, 160.0), 0.0, Color::hex(sky.0), Color::hex(sky.1), 1.0);
    g.circle(sun.0, sun.1, 15.0, Color::hex(0xFFF3D6));
    g.circle(40.0, 214.0, 108.0, Color::hex(hills[0]));
    g.circle(140.0, 232.0, 112.0, Color::hex(hills[1]));
    g.present().ok()?;
    let (w, h, p) = g.pixels().ok()?;
    Some(Image { w, h, bgra: Arc::new(p) })
}

impl Pictures {
    pub fn of(app: &App) -> Self {
        let today = app.now().date();
        let mut config = app.settings.widgets.clone();
        if config.habits.is_empty() { config.habits = (0..3).map(|n| Habit { name: "Your habit".into(), done: (0..7).filter(|d| (d + n) % 3 != 0).map(|d| super::monday(today) + TimeDelta::days(d)).collect() }).collect(); }
        if config.countdown.is_none() { config.countdown = Some(Countdown { name: "Your day".into(), date: today + TimeDelta::days(24) }); }
        if config.book.is_none() { config.book = Some(Book { name: "Your book".into(), page: 40, pages: 100 }); }
        if config.water.on(today) == 0 { config.water = Water { cups: config.water.goal * 5 / 8, day: Some(today), ..config.water }; }
        config.photos = Some(Default::default());
        let hills: Vec<Image> = [scene((0x274B8F, 0xF2A65A), [0x3B5B4A, 0x26403A], (112.0, 70.0)), scene((0x7FB8E6, 0xE9F2F5), [0x6FA05A, 0x4F8248], (50.0, 40.0)), scene((0x3A2A5C, 0xE0708A), [0x4A3357, 0x2C2140], (90.0, 90.0))].into_iter().flatten().collect();
        let feed = Feed {
            song: Some(app.media.current.as_ref().filter(|t| !t.title.is_empty()).map_or(Song { title: "Your song".into(), artist: "Who sings it".into(), playing: true, at: Some(0.4), ..Default::default() }, |t| Song { title: t.title.clone(), artist: t.artist.clone(), cover: t.cover.clone(), playing: t.playing, line: None, at: Some(0.4) })),
            todo: if app.todo.is_empty() { vec![(1, "Something to do".into(), false), (2, "Something else".into(), false), (3, "Something done".into(), true)] } else { app.todo.iter().map(|t| (t.id, t.text.clone(), t.done)).collect() },
            weather: Some(app.weather.report.as_ref().map_or(Weather { city: "Your city".into(), temp: 20.0, min: 15.0, max: 25.0, sky: Sky::Partly, day: true }, super::board::weather)),
            // real ones or none: a wrong time could be believed
            prayers: app.ask(|s| s.data.dir()).map(|d| prayer::kept(&d, today, super::board::prayer_place(app))).unwrap_or_default(),
            photos: hills.iter().take(2).cloned().collect(),
            somewhere: true,
            note: Some(app.notes.first().map_or("Anything you want\nto see here".into(), |n| n.text.clone())),
            newest: hills,
        };
        Self { feed, config, made: Default::default() }
    }
    /// As large as fits, in the middle of `r`.
    pub fn draw(&self, g: &Gfx, k: Kind, r: Rect, app: &App) {
        let mut made = self.made.borrow_mut();
        let have = made.iter().position(|m| m.0 == k && m.2 == g.scale && (m.1.w, m.1.h) == (r.w, r.h));
        let n = match have {
            Some(n) => n,
            None => {
                made.retain(|m| m.0 != k);
                // at a whole pixel, so that it is sharp wherever it is shown
                let at = Rect::new(20.0, 20.0, r.w, r.h);
                let Some(p) = g.picture(at, || self.fresh(g, k, at, app)) else { return };
                made.push((k, at, g.scale, p)); made.len() - 1
            }
        };
        let whole = |v: f32| (v * g.scale).round() / g.scale;
        g.show(&made[n].3, whole(r.x - made[n].1.x), whole(r.y - made[n].1.y), 1.0);
    }
    fn fresh(&self, g: &Gfx, k: Kind, r: Rect, app: &App) {
        let (w, h) = k.size();
        let s = (r.w / w).min(r.h / h);
        let was = g.moved(s, 0.0, 0.0, r.cx() - w * s / 2.0, r.cy() - h * s / 2.0);
        // whatever way the page runs, a widget is drawn as on the desktop
        draw::widget(g, k, Rect::new(0.0, 0.0, w, h), &material::now(), &self.feed, &self.config, app.now(), window::clock_24h());
        g.back(was);
    }
}
