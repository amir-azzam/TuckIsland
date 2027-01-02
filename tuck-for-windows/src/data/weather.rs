//! Weather from Open-Meteo (free, no key). Only the city's rounded coordinates are sent.
use super::{Update, util::{Wake, get, lock, percent, web}};
use crate::bus::{Bus, Event};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}}, time::Duration};
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place { pub name: String, /** "Giza, Egypt" */ pub region: String, pub lat: f64, pub lon: f64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky { Clear, PartlyCloudy, Cloudy, Fog, Drizzle, Rain, Snow, Storm }
/// Celsius, km/h, percent.
#[derive(Clone, Debug, PartialEq)]
pub struct Current { pub temp: f32, pub feels: f32, pub sky: Sky, pub day: bool, pub humidity: f32, pub wind: f32 }
#[derive(Clone, Debug, PartialEq)]
pub struct Hour { pub at: NaiveDateTime, pub temp: f32, pub sky: Sky, pub day: bool, pub rain_chance: f32 }
#[derive(Clone, Debug, PartialEq)]
pub struct Day { pub date: NaiveDate, pub min: f32, pub max: f32, pub sky: Sky, pub rain_chance: f32, pub sunrise: Option<NaiveDateTime>, pub sunset: Option<NaiveDateTime> }
#[derive(Clone, Debug, PartialEq)]
pub struct Report { pub place: Place, pub now: Current, /** the next 24 */ pub hours: Vec<Hour>, /** 7, today first */ pub days: Vec<Day>, pub fetched: DateTime<Local> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State { /** None: no city, or nothing read yet */ pub report: Option<Report>, /** the last try failed; the report is the older one */ pub offline: bool }
const EVERY: Duration = Duration::from_secs(30 * 60);
struct Inner { place: Mutex<Option<Place>>, changed: AtomicBool, wake: Wake, stop: AtomicBool, searches: AtomicU64, bus: Bus }
pub struct Weather { inner: Arc<Inner> }
impl Weather {
    /// Asks nothing until it has a place. Then every half an hour, sooner again after a failure.
    pub fn start(bus: Bus) -> Self {
        let inner = Arc::new(Inner { place: Mutex::default(), changed: AtomicBool::new(false), wake: Wake::new(), stop: AtomicBool::new(false), searches: AtomicU64::new(0), bus });
        let i = inner.clone();
        crate::keep::keep("tuck-weather", move || i.run());
        Self { inner }
    }
    pub fn set_place(&self, p: Option<Place>) {
        let mut now = lock(&self.inner.place);
        if *now != p { *now = p; self.inner.changed.store(true, Ordering::Release); self.inner.wake.wake(); }
    }
    pub fn refresh(&self) { self.inner.wake.wake(); }
    /// Cities by name in any language; answers with `Update::Places`. A newer search drops the older one.
    pub fn search(&self, text: &str, arabic: bool) {
        let (i, text) = (self.inner.clone(), text.trim().to_string());
        let mine = i.searches.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = std::thread::Builder::new().name("tuck-places".into()).spawn(move || {
            // typing goes on: only the last search is sent
            std::thread::sleep(Duration::from_millis(250));
            let last = || i.searches.load(Ordering::Acquire) == mine;
            if !last() { return; }
            let found = find_places(&text, arabic).unwrap_or_default();
            if last() { i.bus.send(Event::Data(Update::Places(text, found))); }
        });
    }
}
impl Drop for Weather { fn drop(&mut self) { self.inner.stop.store(true, Ordering::Release); self.inner.wake.wake(); } }
impl Inner {
    fn run(&self) {
        let agent = web(Duration::from_secs(20));
        let (mut state, mut fails, mut next) = (State::default(), 0u32, lock(&self.place).is_some().then_some(Duration::ZERO));
        loop {
            self.wake.wait(next);
            if self.stop.load(Ordering::Acquire) { return; }
            let new = self.changed.swap(false, Ordering::AcqRel);
            let place = lock(&self.place).clone();
            if new { state = State::default(); fails = 0; }
            let Some(place) = place else { next = None; if new { self.bus.send(Event::Data(Update::Weather(state.clone()))); } continue };
            let got = get(&agent, &address(&place), 2 << 20).ok().and_then(|t| read(&t, &place));
            if self.changed.load(Ordering::Acquire) { next = Some(Duration::ZERO); continue; }
            state.offline = got.is_none();
            fails = if state.offline { fails + 1 } else { 0 };
            if got.is_some() { state.report = got; }
            next = Some(if state.offline { Duration::from_secs(60 * (1 << fails.min(5))).min(EVERY) } else { EVERY });
            self.bus.send(Event::Data(Update::Weather(state.clone())));
        }
    }
}
/// Two decimals: about a kilometre, enough for the weather and no more than it needs.
fn address(p: &Place) -> String {
    format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
        &hourly=temperature_2m,weather_code,is_day,precipitation_probability&daily=weather_code,sunrise,sunset,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=7", p.lat, p.lon)
}
fn sky(code: i64) -> Sky {
    match code { 0 | 1 => Sky::Clear, 2 => Sky::PartlyCloudy, 45 | 48 => Sky::Fog, 51..=57 => Sky::Drizzle, 61..=67 | 80..=82 => Sky::Rain, 71..=77 | 85 | 86 => Sky::Snow, 95.. => Sky::Storm, _ => Sky::Cloudy }
}
/// Open-Meteo's answer. Times stay in the city's own zone.
fn read(json: &str, place: &Place) -> Option<Report> {
    let v: Value = serde_json::from_str(json).ok()?;
    let when = |v: &Value| NaiveDateTime::parse_from_str(v.as_str()?, "%Y-%m-%dT%H:%M").ok();
    let num = |v: &Value| v.as_f64().map(|n| n as f32);
    let (c, h, d) = (&v["current"], &v["hourly"], &v["daily"]);
    let now = when(&c["time"])?;
    let hours = h["time"].as_array()?.iter().enumerate().filter_map(|(i, t)| {
        let at = when(t).filter(|t| *t > now - TimeDelta::hours(1))?;
        Some(Hour { at, temp: num(&h["temperature_2m"][i])?, sky: sky(h["weather_code"][i].as_i64().unwrap_or(3)), day: h["is_day"][i].as_i64() == Some(1), rain_chance: num(&h["precipitation_probability"][i]).unwrap_or(0.0) })
    }).take(24).collect();
    let days = d["time"].as_array()?.iter().enumerate().filter_map(|(i, t)| Some(Day {
        date: t.as_str()?.parse().ok()?, min: num(&d["temperature_2m_min"][i])?, max: num(&d["temperature_2m_max"][i])?, sky: sky(d["weather_code"][i].as_i64().unwrap_or(3)),
        rain_chance: num(&d["precipitation_probability_max"][i]).unwrap_or(0.0), sunrise: when(&d["sunrise"][i]), sunset: when(&d["sunset"][i]),
    })).collect();
    let temp = num(&c["temperature_2m"])?;
    Some(Report {
        place: place.clone(), hours, days, fetched: Local::now(),
        now: Current { temp, feels: num(&c["apparent_temperature"]).unwrap_or(temp), sky: sky(c["weather_code"].as_i64().unwrap_or(3)), day: c["is_day"].as_i64() != Some(0), humidity: num(&c["relative_humidity_2m"]).unwrap_or(0.0), wind: num(&c["wind_speed_10m"]).unwrap_or(0.0) },
    })
}
fn find_places(text: &str, arabic: bool) -> Option<Vec<Place>> {
    if text.chars().count() < 2 { return Some(vec![]); }
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=8&language={}&format=json", percent(text), if arabic { "ar" } else { "en" });
    places(&get(&web(Duration::from_secs(12)), &url, 1 << 20).ok()?)
}
fn places(json: &str) -> Option<Vec<Place>> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some(v["results"].as_array().into_iter().flatten().filter_map(|r| {
        let name = r["name"].as_str()?.to_string();
        let mut region: Vec<&str> = vec![];
        for part in [&r["admin1"], &r["country"]] { if let Some(p) = part.as_str().filter(|p| !p.is_empty() && *p != name && !region.contains(p)) { region.push(p); } }
        Some(Place { region: region.join(", "), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()?, name })
    }).collect())
}

pub fn fahrenheit(c: f32) -> f32 { c * 1.8 + 32.0 }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_the_answer() {
        let json = r#"{"current":{"time":"2026-12-30T18:15","temperature_2m":15.4,"apparent_temperature":13.9,"relative_humidity_2m":60,"weather_code":2,"is_day":0,"wind_speed_10m":11.2},
            "hourly":{"time":["2026-12-30T17:00","2026-12-30T18:00","2026-12-30T19:00"],"temperature_2m":[17,16,null],"weather_code":[0,61,3],"is_day":[1,0,0],"precipitation_probability":[0,40,5]},
            "daily":{"time":["2026-12-30"],"weather_code":[95],"sunrise":["2026-12-30T06:50"],"sunset":["2026-12-30T17:04"],"temperature_2m_max":[20.1],"temperature_2m_min":[10.0],"precipitation_probability_max":[null]}}"#;
        let r = read(json, &Place::default()).unwrap();
        assert_eq!((r.now.temp, r.now.sky, r.now.day), (15.4, Sky::PartlyCloudy, false));
        assert_eq!((r.hours.len(), r.hours[0].at.format("%H").to_string(), r.hours[0].sky), (1, "18".into(), Sky::Rain), "from this hour on");
        assert_eq!((r.days[0].sky, r.days[0].rain_chance, r.days[0].sunset.is_some()), (Sky::Storm, 0.0, true));
        assert!(read("{}", &Place::default()).is_none() && read(r#"{"error":true}"#, &Place::default()).is_none());
    }
    #[test] fn reads_cities() {
        let p = places(r#"{"results":[{"name":"Giza","latitude":30.01,"longitude":31.21,"admin1":"Giza","country":"Egypt"},{"name":"x"}]}"#).unwrap();
        assert_eq!((p.len(), p[0].region.as_str()), (1, "Egypt"));
        assert_eq!(places("{}").unwrap(), []);
    }
    #[test] fn only_a_rounded_place_is_sent() { assert!(address(&Place { lat: 30.044419, lon: 31.235712, ..Default::default() }).contains("latitude=30.04&longitude=31.24&")); }
}
