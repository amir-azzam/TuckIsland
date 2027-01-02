//! The widgets as the app has them: what they show comes from `App`, what is pressed goes to the services. It lives on the
//! island's thread. What takes a moment (his photos, a month of prayers) is fetched on a thread of its own, and only while that
//! widget is on.
use super::{Config, Feed, Kind, Sky, Song, Weather, draw::Action, host::{self, Host}, image, prayer};
use crate::{bus::{Bus, Event, Image}, data::weather, sys::lyrics, ui::{app::App, material, window}};
use chrono::{NaiveDate, NaiveDateTime, Timelike};
use std::{path::PathBuf, time::{Duration, Instant}};

/// To the island's thread.
#[derive(Clone, Debug)]
pub enum News { Did(host::Event), Prayers(prayer::Days), Photos(Vec<Image>), Newest(Vec<Image>) }

#[derive(Default)]
pub struct Board { host: Option<Host>, next: Option<Instant>, feed: Feed, /** for which day and folder they were asked for */ prayed: Option<(NaiveDate, prayer::Place)>, pictured: Option<(NaiveDate, Option<PathBuf>)>, /** and in which hour */ newest: Option<(NaiveDate, u32, Option<PathBuf>)>, stale: bool }

fn sky(s: weather::Sky) -> Sky {
    use weather::Sky as S;
    match s { S::Clear => Sky::Clear, S::PartlyCloudy => Sky::Partly, S::Cloudy => Sky::Cloudy, S::Fog => Sky::Fog, S::Drizzle | S::Rain => Sky::Rain, S::Snow => Sky::Snow, S::Storm => Sky::Storm }
}
pub(super) fn weather(r: &weather::Report) -> Weather { Weather { city: r.place.name.clone(), temp: r.now.temp, min: r.days.first().map_or(r.now.temp, |d| d.min), max: r.days.first().map_or(r.now.temp, |d| d.max), sky: sky(r.now.sky), day: r.now.day } }
/// What the app knows, as the widgets that are on show it.
fn feed(app: &App, c: &Config, old: &mut Feed) {
    old.song = app.media.current.as_ref().filter(|t| c.is_on(Kind::Playing) && !t.title.is_empty()).map(|t| Song { title: t.title.clone(), artist: t.artist.clone(), cover: t.cover.clone(), playing: t.playing,
        line: lyrics::line_at(&app.lyrics, app.position()).and_then(|n| app.lyrics.lines.get(n)).map(|l| l.1.clone()).filter(|l| !l.trim().is_empty()),
        at: (t.duration > 1.0).then(|| (app.position() / t.duration) as f32) });
    old.somewhere = prayer_place(app).is_some();
    if !old.somewhere { old.prayers.clear(); }
    old.note = app.notes.first().filter(|_| c.is_on(Kind::Note)).map(|n| n.text.clone());
    old.todo = if c.is_on(Kind::Todo) { app.todo.iter().map(|t| (t.id, t.text.clone(), t.done)).collect() } else { vec![] };
    old.weather = app.weather.report.as_ref().filter(|_| c.is_on(Kind::Weather)).map(weather);
}
/// His own choice, else the city of the weather.
pub(super) fn prayer_place(app: &App) -> Option<prayer::Place> { app.settings.widgets.prayer_place.or_else(|| app.settings.weather_city.as_ref().map(|c| (c.lat, c.lon))) }
fn until(to: NaiveDateTime, now: NaiveDateTime) -> Instant { Instant::now() + (to - now).to_std().unwrap_or_default() + Duration::from_millis(30) }

impl Board {
    /// Something they may show has changed. Costs next to nothing when it has not.
    pub fn stale(&mut self) { self.stale = true; }
    pub fn wake(&self) -> Option<Instant> { self.next }
    pub fn prayers(&self) -> &prayer::Days { &self.feed.prayers }
    pub fn covered(&mut self, on: bool) { if let Some(h) = &self.host { h.covered(on); } self.stale = true; }
    pub fn step(&mut self, app: &App) {
        let due = self.next.is_some_and(|t| Instant::now() >= t);
        if !std::mem::take(&mut self.stale) && !due { return; }
        let Some(bus) = app.ask(|s| s.bus.clone()) else { return };
        let c = &app.settings.widgets;
        self.next = None;
        if c.on.is_empty() { self.host = None; return; }
        if self.host.is_none() { let b = bus.clone(); self.host = Host::new(move |e| b.send(Event::Widgets(News::Did(e)))).inspect_err(|e| crate::note!("widgets: {}", e.code())).ok(); }
        let now = app.now();
        self.fetch(app, c, &bus, now.date());
        feed(app, c, &mut self.feed);
        let Some(h) = &self.host else { return };
        self.next = h.show(c, &self.feed, &material::now(), now, window::clock_24h()).map(|t| until(t, now));
        // the bar goes on by half a hundredth, and no oftener than once a second
        if let Some(t) = app.media.current.as_ref().filter(|t| t.playing && t.duration > 1.0 && self.feed.song.is_some()) { let t = Instant::now() + Duration::from_secs_f64((t.duration / 200.0).clamp(1.0, 60.0)); self.next = Some(self.next.map_or(t, |n| n.min(t))); }
        // the next line of the song
        if self.feed.song.as_ref().is_some_and(|s| s.playing) && !app.lyrics.lines.is_empty() {
            let at = app.position();
            if let Some(l) = app.lyrics.lines.iter().find(|l| l.0 > at) { let t = Instant::now() + Duration::from_secs_f64((l.0 - at).clamp(0.05, 600.0) + 0.02); self.next = Some(self.next.map_or(t, |n| n.min(t))); }
        }
    }
    fn fetch(&mut self, app: &App, c: &Config, bus: &Bus, today: NaiveDate) {
        if !c.is_on(Kind::Prayer) { self.prayed = None; }
        else if let Some(place) = prayer_place(app) && self.prayed != Some((today, place)) {
            self.prayed = Some((today, place)); self.feed.prayers.clear();
            if let Some(dir) = app.ask(|s| s.data.dir()) { let b = bus.clone(); let _ = std::thread::Builder::new().name("prayers".into()).spawn(move || b.send(Event::Widgets(News::Prayers(prayer::around(&dir, today, place))))); }
        }
        let want = (today, c.photos.clone());
        if !c.is_on(Kind::Photos) { self.pictured = None; self.feed.photos.clear(); }
        else if self.pictured.as_ref() != Some(&want) {
            self.pictured = Some(want);
            let (b, f) = (bus.clone(), c.photos.clone());
            let _ = std::thread::Builder::new().name("photos".into()).spawn(move || b.send(Event::Widgets(News::Photos(f.map_or(vec![], |f| image::pick(&f, today)).iter().filter_map(|p| image::load(p, 320, 320)).collect()))));
        }
        let want = (today, app.now().hour(), c.photos.clone());
        if !c.is_on(Kind::Pictures) { self.newest = None; self.feed.newest.clear(); }
        else if self.newest.as_ref() != Some(&want) {
            self.newest = Some(want);
            let (b, f) = (bus.clone(), c.photos.clone());
            let _ = std::thread::Builder::new().name("pictures".into()).spawn(move || b.send(Event::Widgets(News::Newest(f.map_or(vec![], |f| image::newest(&f, 3)).iter().filter_map(|p| image::load(p, 320, 320)).collect()))));
        }
    }
    pub fn hears(&mut self, app: &App, n: &News) {
        self.stale = true;
        match n {
            News::Prayers(p) => { self.feed.prayers = p.clone(); if p.is_empty() { self.prayed = None; self.next = Some(Instant::now() + Duration::from_secs(1800)); self.stale = false; } }
            News::Photos(p) => self.feed.photos = p.clone(),
            News::Newest(p) => self.feed.newest = p.clone(),
            // the picker and the pages are the island's
            News::Did(host::Event::Again | host::Event::Choose | host::Event::Click(Action::Setup | Action::Open(_))) => {}
            News::Did(host::Event::Moved(k, x, y)) => { app.ask(|s| s.data.change(|c| c.widgets.set_place(*k, *x, *y))); }
            News::Did(host::Event::Click(a)) => { let today = app.now().date(); app.ask(|s| match *a {
                Action::Previous => s.media.previous(), Action::Toggle => s.media.toggle(), Action::Next => s.media.next(),
                Action::Todo(id, done) => s.data.todo.set_done(id, done),
                Action::Habit(n) => s.data.change(|c| c.widgets.tick_habit(n, today)),
                Action::Cup(more) => s.data.change(|c| c.widgets.water.drink(more, today)),
                Action::Turn(by) => s.data.change(|c| c.widgets.turn_page(by)),
                Action::Setup | Action::Open(_) => {}
            }); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test] fn only_what_is_on_is_gathered() {
        let mut a = App::new(Arc::default(), false);
        a.media.current = Some(crate::sys::media::Track { title: "Song".into(), artist: "Someone".into(), playing: true, ..Default::default() });
        a.todo = vec![crate::data::todo::Task { id: 1, text: "x".into(), done: false, created: chrono::Local::now() }];
        let mut f = Feed::default();
        feed(&a, &Config::default(), &mut f);
        assert!(f.song.as_ref().is_some_and(|s| s.title == "Song" && s.line.is_none()) && f.todo.is_empty() && f.weather.is_none());
        let mut c = Config::default(); c.set_on(Kind::Todo, true); c.set_on(Kind::Playing, false);
        feed(&a, &c, &mut f);
        assert!(f.song.is_none() && f.todo.len() == 1);
        // a private browser window tells no title: nothing is shown of it
        a.media.current.as_mut().unwrap().title.clear(); feed(&a, &Config::default(), &mut f); assert!(f.song.is_none());
    }
}
