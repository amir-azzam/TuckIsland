//! Now, the next hours and the week, for one city.
use super::{calendar::DAYS, prelude::*};
use crate::data::weather::{fahrenheit, Place, Report, Sky};
use chrono::{Datelike, NaiveDateTime, Timelike};

#[derive(Default)]
pub struct Weather {
    city: String,
    /// What was last searched for.
    asked: Option<String>,
    changing: bool,
    /// The week is showing instead of now and the hours.
    week: bool,
}

const PLACE_H: f32 = 24.0;
const DAY_H: f32 = 22.0;

/// How long ago, as (the pattern, the number for it).
fn ago(at: NaiveDateTime, now: NaiveDateTime) -> (&'static str, i64) {
    let minutes = (now - at).num_minutes();
    let days = (now.date() - at.date()).num_days();
    if minutes < 1 { ("Now", 0) } else if minutes < 60 { ("{}m", minutes) } else if days <= 0 { ("{}h", minutes / 60) } else if days == 1 { ("Yesterday", 1) } else { ("{}d", days) }
}

/// The report, unless it is still the previous city's.
fn current(app: &App) -> Option<&Report> {
    app.weather.report.as_ref().filter(|r| app.settings.weather_city.as_ref().is_none_or(|c| (c.lat - r.place.lat).abs() < 0.1 && (c.lon - r.place.lon).abs() < 0.1))
}
fn searching(app: &App, changing: bool) -> bool { changing || (current(app).is_none() && app.settings.weather_city.is_none()) }

fn degrees(celsius: f32, f: bool) -> String {
    let v = if f { fahrenheit(celsius) } else { celsius };
    // no "-0°"; below zero the sign has to stay in front in Arabic too
    match v.round() as i32 { n if n < 0 => format!("\u{200E}{n}°\u{200E}"), n => format!("{n}°") }
}
fn name(sky: Sky) -> &'static str {
    match sky { Sky::Clear => "Clear sky", Sky::PartlyCloudy => "Partly cloudy", Sky::Cloudy => "Cloudy", Sky::Fog => "Fog", Sky::Drizzle => "Drizzle", Sky::Rain => "Rain", Sky::Snow => "Snow", Sky::Storm => "Storm" }
}

/// Windows' icon font has no weather set, so the sky is put together from the few it has.
fn sky_icon(ui: &Ui, sky: Sky, day: bool, c: Rect, back: Color) {
    let s = c.w.min(c.h);
    let at = |dx: f32, dy: f32, k: f32| Rect::new(c.cx() - s * k / 2.0 + dx * s, c.cy() - s * k / 2.0 + dy * s, s * k, s * k);
    let (orb, hue) = if day { ('\u{E706}', WARN) } else { ('\u{E708}', TEXT) };
    let cloud = |dy: f32| ui.icon('\u{E753}', at(0.0, dy, 1.0), s * 0.9, TEXT);
    match sky {
        Sky::Clear => ui.icon(orb, at(0.0, 0.0, 1.0), s * 0.82, hue),
        Sky::Cloudy => cloud(0.0),
        Sky::PartlyCloudy => {
            ui.icon(orb, at(0.2, -0.22, 0.7), s * 0.52, hue);
            ui.circle(at(-0.12, 0.14, 0.46), back);
            ui.icon('\u{E753}', at(-0.08, 0.12, 1.0), s * 0.76, TEXT);
        }
        Sky::Fog => {
            cloud(-0.16);
            for (n, w) in [0.7, 0.5].into_iter().enumerate() { ui.rect(Rect::new(c.cx() - s * w / 2.0, c.cy() + s * (0.24 + 0.14 * n as f32), s * w, (s * 0.055).max(1.0)), 1.0, SOFT); }
        }
        Sky::Rain | Sky::Drizzle => {
            cloud(-0.14);
            let (size, ink) = if sky == Sky::Rain { (0.3, ACCENT) } else { (0.19, ACCENT) };
            for dx in [-0.18, 0.18] { ui.icon('\u{EB42}', at(dx, 0.33, 0.34), s * size, ink); }
        }
        Sky::Snow => {
            cloud(-0.14);
            for (dx, dy) in [(-0.2, 0.28), (0.0, 0.4), (0.2, 0.28)] { ui.circle(at(dx, dy, 0.1), TEXT); }
        }
        Sky::Storm => {
            cloud(-0.14);
            ui.icon('\u{E945}', at(0.0, 0.3, 0.46), s * 0.42, WARN);
        }
    }
}

/// A 24 high button as wide as its word, ending at `end`.
fn small(ui: &mut Ui, i: Id, end: f32, y: f32, words: &str) -> (bool, f32) {
    let w = (ui.g.measure(ui.t(words), BODY.bold()) + 20.0).ceil();
    let r = Rect::new(end - w, y, w, 24.0);
    // not the kit's button: it trims the label by 6 all round, which cuts the tails of letters in one this low
    let hit = ui.click(i, r);
    ui.rect(r, 8.0, if ui.hot(r) { TILE_HOT } else { TILE });
    ui.label(words, r, BODY.bold().center());
    (hit, w)
}

impl Weather {
    fn search(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let chosen = app.settings.weather_city.is_some() || current(app).is_some();
        ui.label(if chosen { "Change the city" } else { "Where are you?" }, Rect::new(r.x, r.y, r.w - 90.0, 24.0), TITLE);
        if self.changing && small(ui, id("cancel", 0), r.right(), r.y, "Cancel").0 { self.changing = false; self.city.clear(); self.asked = None; ui.again(); }
        let go = (ui.g.measure(ui.t("Search"), BODY.bold()) + 26.0).ceil();
        let typed = ui.field(id("city", 0), Rect::new(r.x, r.y + 30.0, r.w - go - 8.0, 32.0), &mut self.city, "Type a city, then press Enter");
        let pressed = ui.button(id("find", 0), Rect::new(r.right() - go, r.y + 30.0, go, 32.0), "Search", !self.city.trim().is_empty());
        let text = self.city.trim().to_string();
        if (typed || pressed) && !text.is_empty() {
            app.ask(|s| s.data.weather.search(&text, app.arabic));
            self.asked = Some(text);
            ui.again();
        }
        let list = Rect::new(r.x, r.y + 68.0, r.w, 4.0 * PLACE_H);
        ui.label("Weather by Open-Meteo", Rect::new(r.x, r.bottom() - 16.0, r.w, 16.0), Text { size: 11.0, ..SMALL });
        let Some(asked) = &self.asked else {
            ui.label("The city's name is searched at Open-Meteo. After that only its rounded position is sent, to get the weather.", Rect::new(list.x, list.y + 4.0, list.w, 60.0), Text { color: SOFT, ..SMALL.lines(3) });
            return;
        };
        if app.places.0 != *asked { ui.empty(list, "Searching..."); return; }
        if app.places.1.is_empty() { ui.empty(list, "No city found. Try another spelling."); return; }
        let places = &app.places.1;
        let mut picked: Option<Place> = None;
        let tall = places.len() as f32 * PLACE_H;
        let bar = if tall > list.h { 8.0 } else { 0.0 };
        ui.scroll(id("places", 0), list, tall, |ui, top| {
            for (i, p) in places.iter().enumerate() {
                let c = Rect::new(list.x, top + i as f32 * PLACE_H, list.w - bar, PLACE_H);
                if c.bottom() < list.y || c.y > list.bottom() { continue; }
                if ui.click(id("place", i), c) { picked = Some(p.clone()); }
                if ui.hot(c) { ui.rect(c, 6.0, TILE_HOT); }
                let name = ui.g.measure(&p.name, BODY).ceil().min(150.0) + 2.0;
                ui.text(&p.name, Rect::new(c.x + 8.0, c.y, name, c.h), BODY);
                ui.text(&p.region, Rect::new(c.x + name + 18.0, c.y, c.w - name - 26.0, c.h), SMALL.end());
            }
        });
        if let Some(p) = picked {
            app.ask(|s| s.data.change(|x| x.weather_city = Some(p)));
            self.changing = false; self.city.clear(); self.asked = None;
            ui.again();
        }
    }

    fn report(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let Some(rep) = current(app) else { return };
        let (change, w) = small(ui, id("change", 0), r.right(), r.y, "Change");
        if change { self.changing = true; ui.again(); }
        let (view, v) = small(ui, id("view", 0), r.right() - w - 4.0, r.y, if self.week { "Now" } else { "Week" });
        if view { self.week = !self.week; ui.again(); }
        let room = r.w - w - v - 16.0;
        let title = ui.g.measure(&rep.place.name, TITLE).ceil().min(room);
        ui.text(&rep.place.name, Rect::new(r.x, r.y, title + 2.0, 24.0), TITLE);
        if room - title > 40.0 { ui.text(&rep.place.region, Rect::new(r.x + title + 8.0, r.y, room - title - 8.0, 24.0), SMALL); }
        if self.week { Self::week(ui, r, rep, app) } else { Self::now(ui, r, rep, app) }
    }

    fn now(ui: &mut Ui, r: Rect, rep: &Report, app: &App) {
        let f = app.settings.fahrenheit;
        let now = &rep.now;
        let top = r.y + 34.0;
        sky_icon(ui, now.sky, now.day, Rect::new(r.x, top + 4.0, 40.0, 40.0), BLACK);
        let temp = degrees(now.temp, f);
        let big = Text::new(40.0, TEXT).bold();
        let temp_w = ui.g.measure(&temp, big).ceil().min(100.0);
        ui.text(&temp, Rect::new(r.x + 50.0, top, temp_w + 2.0, 48.0), big);
        let wind = ui.t("Wind {} km/h").replace("{}", &format!("{}", now.wind.round() as i32));
        let wet = ui.t("Humidity {}%").replace("{}", &format!("{}", now.humidity.round() as i32));
        let side = ui.g.measure(&wind, SMALL).max(ui.g.measure(&wet, SMALL)).ceil() + 2.0;
        let after = r.x + 50.0 + temp_w + 12.0;
        let mid = (r.right() - side - 8.0 - after).max(0.0);
        ui.label(name(now.sky), Rect::new(after, top + 6.0, mid, 18.0), BODY.bold());
        let feels = ui.t("Feels like {}").replace("{}", &degrees(now.feels, f));
        ui.text(&feels, Rect::new(after, top + 25.0, mid, 17.0), SMALL);
        ui.text(&wind, Rect::new(r.right() - side, top + 6.0, side, 18.0), SMALL.end());
        ui.text(&wet, Rect::new(r.right() - side, top + 25.0, side, 17.0), SMALL.end());

        let top = r.y + 96.0;
        let step = r.w / 7.0;
        for (n, h) in rep.hours.iter().take(7).enumerate() {
            let c = Rect::new(r.x + step * n as f32, top, step, 62.0);
            ui.text(&format!("{}:{:02}", h.at.hour(), h.at.minute()), Rect::new(c.x, c.y, c.w, 15.0), Text { size: 11.0, ..SMALL.center() });
            sky_icon(ui, h.sky, h.day, Rect::new(c.cx() - 11.0, c.y + 19.0, 22.0, 22.0), BLACK);
            ui.text(&degrees(h.temp, f), Rect::new(c.x, c.y + 45.0, c.w, 17.0), BODY.center());
        }

        let foot = Rect::new(r.x, r.bottom() - 16.0, r.w, 16.0);
        ui.label("Weather by Open-Meteo", foot, Text { size: 11.0, ..SMALL });
        if app.weather.offline {
            let (pattern, many) = ago(rep.fetched.naive_local(), app.now());
            let when = ui.t(pattern).replace("{}", &many.to_string());
            let words = ui.t("Offline. Last updated: {}").replace("{}", &when);
            ui.text(&words, foot, Text { size: 11.0, color: WARN, ..SMALL.end() });
        }
    }

    fn week(ui: &mut Ui, r: Rect, rep: &Report, app: &App) {
        let f = app.settings.fahrenheit;
        let today = app.now().date();
        let days = &rep.days[..rep.days.len().min(7)];
        // one scale for the week, so the bars compare
        let (low, high) = days.iter().fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d.min), b.max(d.max)));
        let span = (high - low).max(1.0);
        for (n, d) in days.iter().enumerate() {
            let y = r.y + 27.0 + DAY_H * n as f32;
            let word = if d.date == today { "Today" } else { DAYS[d.date.weekday().num_days_from_monday() as usize] };
            ui.label(word, Rect::new(r.x, y, 62.0, DAY_H), BODY);
            sky_icon(ui, d.sky, true, Rect::new(r.x + 64.0, y + 2.0, 18.0, 18.0), BLACK);
            if d.rain_chance >= 20.0 { ui.text(&format!("{}%", d.rain_chance.round() as i32), Rect::new(r.x + 87.0, y, 34.0, DAY_H), Text { color: ACCENT, size: 11.0, ..SMALL }); }
            ui.text(&degrees(d.min, f), Rect::new(r.x + 120.0, y, 34.0, DAY_H), Text { color: SOFT, ..BODY.end() });
            let bar = Rect::new(r.x + 164.0, y + DAY_H / 2.0 - 2.0, r.w - 164.0 - 46.0, 4.0);
            ui.rect(bar, 2.0, LINE);
            let from = ((d.min - low) / span).clamp(0.0, 1.0);
            let to = ((d.max - low) / span).clamp(from, 1.0);
            ui.rect(Rect::new(bar.x + bar.w * from, bar.y, (bar.w * (to - from)).max(4.0), 4.0), 2.0, ACCENT);
            ui.text(&degrees(d.max, f), Rect::new(r.right() - 38.0, y, 38.0, DAY_H), BODY.end());
        }
    }
}

impl Page for Weather {
    fn height(&self, _app: &App) -> f32 { CARD }
    fn notch_height(&self, _app: &App) -> f32 { if self.week || self.changing { CARD } else { 184.0 } }

    /// The age of an old report.
    fn beat(&self, app: &App) -> Option<f64> { (app.weather.offline && current(app).is_some()).then_some(60.0) }

    fn shown(&mut self, _app: &mut App) { self.changing = false; self.week = false; self.asked = None; self.city.clear(); }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if searching(app, self.changing) { return self.search(ui, r, app); }
        if current(app).is_some() { return self.report(ui, r, app); }
        let offline = app.weather.offline;
        let words = if offline { "Can't get the weather. Check the internet connection." } else { "Getting the weather..." };
        ui.label(words, Rect::new(r.x + 20.0, r.y + 50.0, r.w - 40.0, 40.0), Text { color: SOFT, ..BODY.center().lines(2) });
        if offline && ui.button(id("retry", 0), Rect::new(r.cx() - 104.0, r.y + 110.0, 100.0, 32.0), "Try again", true) { app.ask(|s| s.data.weather.refresh()); }
        let x = if offline { r.cx() + 4.0 } else { r.cx() - 50.0 };
        if ui.button(id("change", 1), Rect::new(x, r.y + 110.0, 100.0, 32.0), "Change", false) { self.changing = true; ui.again(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn temperatures() { assert_eq!((degrees(17.4, false), degrees(-0.3, false), degrees(0.0, true)), ("17°".into(), "0°".into(), "32°".into())); }
    #[test] fn an_old_city_is_not_shown_as_the_new_one() {
        let mut app = App::new(Default::default(), false);
        let place = Place { name: "Cairo".into(), region: String::new(), lat: 30.04, lon: 31.24 };
        app.weather.report = Some(Report { place: place.clone(), now: crate::data::weather::Current { temp: 0.0, feels: 0.0, sky: Sky::Clear, day: true, humidity: 0.0, wind: 0.0 }, hours: vec![], days: vec![], fetched: chrono::Local::now() });
        assert!(current(&app).is_some() && !searching(&app, false));
        app.settings = std::sync::Arc::new(crate::data::settings::Settings { weather_city: Some(Place { lat: 51.5, lon: -0.1, ..place }), ..Default::default() });
        assert!(current(&app).is_none() && !searching(&app, false));
    }
}
