//! Widgets on the desktop: what there is, what is kept about them, and what they show.
pub mod board;
pub mod draw;
pub mod host;
pub mod image;
pub mod layout;
pub mod lines;
pub mod look;
pub mod moon;
pub mod picker;
pub mod prayer;
pub mod wallpaper;

use crate::bus::Image;
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind { Clock, Playing, Todo, Habits, Prayer, Countdown, Photos, Weather, Moon, Water, Note, Reading, Line, /** the newest of the folder */ Pictures }
impl Kind {
    /// In the order of the picker.
    pub const ALL: [Self; 14] = [Self::Clock, Self::Playing, Self::Todo, Self::Habits, Self::Prayer, Self::Weather, Self::Moon, Self::Water, Self::Countdown, Self::Photos, Self::Pictures, Self::Note, Self::Reading, Self::Line];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clock => "Clock", Self::Playing => "Now playing", Self::Todo => "To-do", Self::Habits => "Habits", Self::Prayer => "Prayer times", Self::Countdown => "Countdown", Self::Photos => "Photos", Self::Weather => "Weather",
            Self::Moon => "Moon", Self::Water => "Water", Self::Note => "Note", Self::Reading => "Book", Self::Line => "Line of the day", Self::Pictures => "Newest pictures",
        }
    }
    /// Width and height in DIPs: whole cells of the grid, less the space between widgets.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Clock | Self::Reading => (228.0, 108.0), Self::Playing | Self::Todo | Self::Prayer => (228.0, 168.0), Self::Habits | Self::Note => (228.0, 128.0),
            Self::Photos => (228.0, 188.0), Self::Pictures => (228.0, 148.0), Self::Line => (228.0, 88.0),
            Self::Countdown | Self::Weather | Self::Moon | Self::Water => (108.0, 148.0),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habit { pub name: String, pub done: Vec<NaiveDate> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Countdown { pub name: String, pub date: NaiveDate }
/// Cups of one day; on another day there are none yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Water { pub goal: u32, pub cups: u32, pub day: Option<NaiveDate> }
impl Default for Water { fn default() -> Self { Self { goal: 8, cups: 0, day: None } } }
impl Water {
    pub const MOST: u32 = 20;
    pub fn on(&self, day: NaiveDate) -> u32 { if self.day == Some(day) { self.cups } else { 0 } }
    pub fn drink(&mut self, more: bool, day: NaiveDate) { let n = self.on(day); self.cups = if more { (n + 1).min(Self::MOST) } else { n.saturating_sub(1) }; self.day = Some(day); }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book { pub name: String, pub page: u32, pub pages: u32 }

/// Kept in the settings; how they look is there too, together with the dock. Only the clock and now playing are on until he says otherwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub on: Vec<Kind>,
    /// Corner of each widget he moved, in DIPs from the work area's corner.
    pub places: Vec<(Kind, f32, f32)>,
    pub countdown: Option<Countdown>,
    pub photos: Option<PathBuf>,
    pub habits: Vec<Habit>,
    pub water: Water,
    pub book: Option<Book>,
    /// Where the prayers are reckoned for, when that is not the city of the weather.
    pub prayer_place: Option<(f64, f64)>,
}
impl Default for Config {
    fn default() -> Self { Self { on: vec![Kind::Clock, Kind::Playing], places: vec![], countdown: None, photos: None, habits: vec![], water: Water::default(), book: None, prayer_place: None } }
}
impl Config {
    pub fn is_on(&self, k: Kind) -> bool { self.on.contains(&k) }
    pub fn set_on(&mut self, k: Kind, on: bool) { self.on.retain(|o| *o != k); if on { self.on.push(k); } }
    pub fn place(&self, k: Kind) -> Option<(f32, f32)> { self.places.iter().find(|p| p.0 == k).map(|p| (p.1, p.2)) }
    pub fn set_place(&mut self, k: Kind, x: f32, y: f32) { self.places.retain(|p| p.0 != k); self.places.push((k, x, y)); }
    /// Pages on or back, within the book.
    pub fn turn_page(&mut self, by: i32) { if let Some(b) = &mut self.book { b.page = b.page.saturating_add_signed(by).min(b.pages); } }
    /// A tick on a day, or takes it back.
    pub fn tick_habit(&mut self, n: usize, day: NaiveDate) {
        let Some(h) = self.habits.get_mut(n) else { return };
        match h.done.iter().position(|d| *d == day) { Some(i) => { h.done.remove(i); } None => h.done.push(day) }
        // two months are more than the widget shows
        h.done.retain(|d| *d > day - TimeDelta::days(62));
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song { pub title: String, pub artist: String, pub cover: Option<Image>, pub playing: bool, /** the line being sung */ pub line: Option<String>, /** how much of it has played, 0..1; `None`: not known */ pub at: Option<f32> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky { Clear, Partly, Cloudy, Fog, Rain, Snow, Storm }
#[derive(Clone, Debug, PartialEq)]
pub struct Weather { pub city: String, pub temp: f32, pub min: f32, pub max: f32, pub sky: Sky, pub day: bool }
/// What the app knows and the widgets show. The app fills it; nothing here asks for anything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub song: Option<Song>,
    /** id, text, done: in the user's order */ pub todo: Vec<(u64, String, bool)>,
    pub weather: Option<Weather>,
    pub prayers: Vec<(NaiveDate, [NaiveTime; 5])>,
    /** a place for them is known */ pub somewhere: bool,
    /** newest choice from the folder, at most two */ pub photos: Vec<Image>,
    /** the last three of the folder, the newest first */ pub newest: Vec<Image>,
    /** the note he wrote last */ pub note: Option<String>,
}

/// The five days of prayers around now: the next one and how it is called.
pub fn next_prayer(days: &[(NaiveDate, [NaiveTime; 5])], now: NaiveDateTime) -> Option<(usize, NaiveDateTime)> {
    days.iter().flat_map(|(d, t)| t.iter().enumerate().map(move |(n, t)| (n, d.and_time(*t)))).filter(|(_, at)| *at > now).min_by_key(|(_, at)| *at)
}

/// Everything a widget shows, as one line of words: it is drawn again only when this changes.
pub fn shows(k: Kind, f: &Feed, c: &Config, now: NaiveDateTime) -> String {
    let day = now.date();
    match k {
        Kind::Clock => format!("{day} {}:{}", now.hour(), now.minute()),
        Kind::Playing => f.song.as_ref().map_or(String::new(), |s| format!("{}\n{}\n{}\n{:?}\n{:?}\n{}", s.title, s.artist, s.playing, s.line, s.at.map(|a| (a * 200.0) as u32), s.cover.as_ref().map_or(0, |i| i.bgra.as_ptr() as usize))),
        Kind::Todo => format!("{:?}", f.todo),
        Kind::Habits => format!("{}{:?}", day, c.habits),
        Kind::Prayer => format!("{day} {} {:?} {:?}", f.somewhere, next_prayer(&f.prayers, now), f.prayers.iter().find(|d| d.0 == day)),
        Kind::Countdown => format!("{day} {:?}", c.countdown),
        Kind::Photos => format!("{:?}", f.photos.iter().map(|i| i.bgra.as_ptr() as usize).collect::<Vec<_>>()),
        Kind::Weather => format!("{:?}", f.weather),
        Kind::Moon => { let m = moon::moon(now); format!("{} {} {:.0}", m.name, m.full_in, m.angle) }
        Kind::Water => format!("{}/{}", c.water.on(day), c.water.goal),
        Kind::Note => format!("{:?}", f.note),
        Kind::Reading => format!("{:?}", c.book),
        Kind::Line => lines::of(day).into(),
        Kind::Pictures => format!("{:?}", f.newest.iter().map(|i| i.bgra.as_ptr() as usize).collect::<Vec<_>>()),
    }
}
/// When a widget next changes by itself; `None`: only when the app says so.
pub fn wakes(k: Kind, f: &Feed, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let minute = now.date().and_hms_opt(now.hour(), now.minute(), 0)? + TimeDelta::minutes(1);
    let midnight = now.date().succ_opt()?.and_hms_opt(0, 0, 0)?;
    match k {
        Kind::Clock => Some(minute),
        Kind::Prayer => Some(next_prayer(&f.prayers, now).map_or(midnight, |p| p.1.min(midnight))),
        Kind::Habits | Kind::Countdown | Kind::Photos | Kind::Water | Kind::Line => Some(midnight),
        // half a degree an hour; and new pictures are looked for as often
        Kind::Moon | Kind::Pictures => Some(now.date().and_hms_opt(now.hour(), 0, 0)? + TimeDelta::hours(1)),
        Kind::Playing | Kind::Todo | Kind::Weather | Kind::Note | Kind::Reading => None,
    }
}
/// Monday of this day's week.
pub fn monday(d: NaiveDate) -> NaiveDate { d - TimeDelta::days(d.weekday().num_days_from_monday() as i64) }

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str) -> NaiveDateTime { NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap() }
    #[test] fn only_clock_and_playing_are_on_at_first_and_an_old_file_reads() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.on, [Kind::Clock, Kind::Playing]);
        assert_eq!(serde_json::from_str::<Config>(&serde_json::to_string(&c).unwrap()).unwrap(), c);
    }
    #[test] fn the_clock_changes_once_a_minute_and_music_never_by_itself() {
        let (f, c) = (Feed::default(), Config::default());
        assert_eq!(shows(Kind::Clock, &f, &c, at("2026-12-31 10:00:01")), shows(Kind::Clock, &f, &c, at("2026-12-31 10:00:59")));
        assert_ne!(shows(Kind::Clock, &f, &c, at("2026-12-31 10:00:59")), shows(Kind::Clock, &f, &c, at("2026-12-31 10:01:00")));
        assert_eq!(wakes(Kind::Clock, &f, at("2026-12-31 23:59:30")), Some(at("2027-01-01 00:00:00")));
        assert_eq!(wakes(Kind::Playing, &f, at("2026-12-31 10:00:00")), None);
    }
    #[test] fn a_habit_is_ticked_and_unticked() {
        let mut c = Config { habits: vec![Habit { name: "Read".into(), done: vec![] }], ..Default::default() };
        let d = at("2026-12-31 00:00:00").date();
        c.tick_habit(0, d); assert_eq!(c.habits[0].done, [d]);
        c.tick_habit(0, d); assert!(c.habits[0].done.is_empty());
        c.tick_habit(9, d);
        assert_eq!(monday(d).to_string(), "2026-12-28");
    }
    #[test] fn water_is_a_days_and_starts_anew() {
        let (d, next) = (at("2026-12-31 23:50:00").date(), at("2027-01-01 00:00:00").date());
        let mut w = Water::default();
        w.drink(false, d); assert_eq!(w.on(d), 0);
        for _ in 0..3 { w.drink(true, d); }
        w.drink(false, d); assert_eq!((w.on(d), w.on(next)), (2, 0));
        w.drink(true, next); assert_eq!((w.on(next), w.on(d)), (1, 0));
        for _ in 0..50 { w.drink(true, next); }
        assert_eq!(w.on(next), Water::MOST);
        // at midnight it is drawn again by itself
        let c = Config { water: Water { goal: 8, cups: 5, day: Some(d) }, ..Default::default() };
        assert_eq!(wakes(Kind::Water, &Feed::default(), at("2026-12-31 23:50:00")), Some(at("2027-01-01 00:00:00")));
        assert_ne!(shows(Kind::Water, &Feed::default(), &c, at("2026-12-31 23:59:59")), shows(Kind::Water, &Feed::default(), &c, at("2027-01-01 00:00:00")));
    }
    #[test] fn a_page_stays_in_the_book() {
        let mut c = Config::default(); c.turn_page(1); assert!(c.book.is_none());
        c.book = Some(Book { name: "x".into(), page: 1, pages: 2 });
        c.turn_page(5); assert_eq!(c.book.as_ref().unwrap().page, 2);
        c.turn_page(-9); assert_eq!(c.book.as_ref().unwrap().page, 0);
    }
    #[test] fn after_isha_comes_tomorrows_fajr() {
        let t = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        let d = at("2026-12-31 00:00:00").date();
        let days = [(d, [t(5), t(12), t(15), t(17), t(19)]), (d.succ_opt().unwrap(), [t(5), t(12), t(15), t(17), t(19)])];
        assert_eq!(next_prayer(&days, at("2026-12-31 13:00:00")).unwrap().0, 2);
        assert_eq!(next_prayer(&days, at("2026-12-31 19:30:00")), Some((0, at("2027-01-01 05:00:00"))));
    }
}
