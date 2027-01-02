//! Calendars from private ICS links, and the month grid. Translated in part from Atoll's CalendarService and
//! Recurrence (MIT).
use super::{Update, google::{self, Google, SignIn}, ics, settings::CalendarLink, util::{Wake, get, lock, web}};
use crate::bus::{self, Bus};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Weekday};
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::Duration};

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String, pub start: NaiveDateTime, /** exclusive; None: no length given */ pub end: Option<NaiveDateTime>,
    pub all_day: bool, pub location: String, /** the call to join */ pub link: Option<String>, /** `CalendarLink::name` */ pub calendar: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem { /** not an https or webcal address */ BadLink, Offline, /** the site refused: the link is wrong or was reset */ Refused, NotACalendar }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// By start; from a month back to a year ahead.
    pub events: Arc<Vec<Event>>,
    /// (calendar's name, what is wrong). Its events from the last good read stay.
    pub problems: Vec<(String, Problem)>,
    pub loaded: Option<DateTime<Local>>,
}
impl State {
    /// On now or still to come, soonest first; all-day ones last their whole day.
    pub fn upcoming(&self, now: NaiveDateTime) -> impl Iterator<Item = &Event> {
        // one with no length is there for a quarter of an hour
        self.events.iter().filter(move |e| e.end.unwrap_or(e.start + TimeDelta::minutes(15)) > now)
    }
    /// Everything that touches this day.
    pub fn on(&self, day: NaiveDate) -> impl Iterator<Item = &Event> {
        let from = day.and_time(NaiveTime::MIN);
        let to = from + TimeDelta::days(1);
        self.events.iter().filter(move |e| e.start < to && (e.start >= from || e.end.is_some_and(|end| end > from)))
    }
}
const EVERY: Duration = Duration::from_secs(15 * 60);
struct Inner { links: Mutex<Vec<CalendarLink>>, /** accounts taken off the list, still to be signed out */ gone: Mutex<Vec<String>>, google: Google, asked: AtomicBool, wake: Wake, stop: AtomicBool, bus: Bus }
pub struct Calendar { inner: Arc<Inner> }
impl Calendar {
    /// Reads nothing until it has links. Then every 15 minutes, sooner again after a failure.
    pub fn start(bus: Bus, dir: &std::path::Path) -> Self {
        let inner = Arc::new(Inner { links: Mutex::default(), gone: Mutex::default(), google: Google::new(dir), asked: AtomicBool::new(false), wake: Wake::new(), stop: AtomicBool::new(false), bus });
        let i = inner.clone();
        crate::keep::keep("tuck-calendar", move || i.run());
        Self { inner }
    }
    pub fn set_links(&self, links: Vec<CalendarLink>) {
        let mut l = lock(&self.inner.links);
        if *l == links { return; }
        lock(&self.inner.gone).extend(l.iter().filter(|o| !links.iter().any(|n| n.url == o.url)).filter_map(|o| o.url.strip_prefix(google::MARK)).map(String::from));
        *l = links; drop(l); self.refresh();
    }
    /// Whether this Tuck can sign in to Google at all.
    pub fn can_sign_in(&self) -> bool { self.inner.google.ready() }
    /// Opens the browser to pick a Google account. `Update::SignIn` tells how it goes.
    pub fn sign_in(&self) {
        let i = self.inner.clone();
        i.bus.send(bus::Event::Data(Update::SignIn(SignIn::Waiting)));
        let _ = std::thread::Builder::new().name("tuck-sign-in".into()).spawn(move || if let Some(s) = i.google.sign_in() { i.bus.send(bus::Event::Data(Update::SignIn(s))); });
    }
    pub fn stop_sign_in(&self) { self.inner.google.cancel(); self.inner.bus.send(bus::Event::Data(Update::SignIn(SignIn::Off))); }
    pub fn refresh(&self) { self.inner.asked.store(true, Ordering::Release); self.inner.wake.wake(); }
}
impl Drop for Calendar { fn drop(&mut self) { self.inner.google.cancel(); self.inner.stop.store(true, Ordering::Release); self.inner.wake.wake(); } }
impl Inner {
    fn run(&self) {
        let agent = web(Duration::from_secs(30));
        // the last good answer of each address, so a failure or a new day needs no download
        let mut had: Vec<(CalendarLink, Got)> = vec![];
        // started again after a fault: what it was asked before still holds
        let mut next = (!lock(&self.links).is_empty()).then_some(Duration::ZERO);
        let mut fails = 0;
        loop {
            self.wake.wait(next);
            if self.stop.load(Ordering::Acquire) { return; }
            self.asked.store(false, Ordering::Release);
            let gone = lock(&self.gone).clone();
            for email in gone {
                // removed and added again meanwhile: it stays
                if !lock(&self.links).iter().any(|l| l.url.strip_prefix(google::MARK) == Some(&email)) { self.google.forget(&agent, &email); }
                lock(&self.gone).retain(|g| *g != email);
            }
            let links: Vec<CalendarLink> = lock(&self.links).iter().filter(|l| l.on && !l.url.trim().is_empty()).cloned().collect();
            had.retain(|h| links.iter().any(|l| l.url == h.0.url));
            let (mut events, mut problems) = (vec![], vec![]);
            let now = Local::now();
            let (from, to) = (now.naive_local() - TimeDelta::days(45), now.naive_local() + TimeDelta::days(370));
            for l in &links {
                let got = match l.url.strip_prefix(google::MARK) {
                    Some(email) => self.google.events(&agent, email, &l.name, from, to).map(Got::Events),
                    None => fetch(&agent, &l.url).map(Got::Text),
                };
                match got {
                    Ok(g) => { had.retain(|h| h.0.url != l.url); had.push((l.clone(), g)); }
                    Err(p) => problems.push((l.name.clone(), p)),
                }
                if self.stop.load(Ordering::Acquire) { return; }
                if self.asked.load(Ordering::Acquire) { break; }
                if let Some(h) = had.iter().find(|h| h.0.url == l.url) {
                    match &h.1 { Got::Text(t) => events.extend(ics::read(t, &l.name, from, to).unwrap_or_default()), Got::Events(e) => events.extend(e.iter().cloned()) }
                }
            }
            // the links changed meanwhile: start over, say nothing of the old ones
            if self.asked.load(Ordering::Acquire) { next = Some(Duration::ZERO); continue; }
            events.sort_by_key(|e| (e.start, !e.all_day));
            let offline = problems.iter().any(|p| p.1 == Problem::Offline);
            fails = if offline { fails + 1 } else { 0 };
            self.bus.send(bus::Event::Data(Update::Calendar(State { events: Arc::new(events), problems, loaded: (!links.is_empty()).then_some(now) })));
            next = if links.is_empty() { None } else if offline { Some(Duration::from_secs(60 * (1 << fails.min(4))).min(EVERY)) } else { Some(EVERY) };
        }
    }
}
enum Got { Text(String), Events(Vec<Event>) }
/// The address to ask for; webcal is https by another name.
fn address(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    (matches!(scheme.to_ascii_lowercase().as_str(), "https" | "webcal" | "webcals") && rest.contains('.')).then(|| format!("https://{rest}"))
}
/// The address is a secret: it stays out of every error and log.
fn fetch(agent: &ureq::Agent, url: &str) -> Result<String, Problem> {
    let url = address(url).ok_or(Problem::BadLink)?;
    let text = get(agent, &url, 30 << 20).map_err(|e| match e {
        ureq::Error::StatusCode(400..=499) => Problem::Refused,
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => Problem::BadLink,
        _ => Problem::Offline,
    })?;
    if text.contains("BEGIN:VCALENDAR") { Ok(text) } else { Err(Problem::NotACalendar) }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day { pub date: NaiveDate, /** false: a day of the month before or after */ pub in_month: bool }
/// Six weeks that cover the month, each beginning on `first`.
pub fn month_grid(year: i32, month: u32, first: Weekday) -> [[Day; 7]; 6] {
    let one = NaiveDate::from_ymd_opt(year.clamp(-9999, 9999), month.clamp(1, 12), 1).unwrap_or_default();
    let start = one.week(first).first_day();
    std::array::from_fn(|w| std::array::from_fn(|d| { let date = start + Days::new((w * 7 + d) as u64); Day { date, in_month: date.month() == one.month() } }))
}
/// The day the week starts on, as set in Windows.
pub fn first_weekday() -> Weekday {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
    let mut b = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut b)) };
    // Windows counts from Monday = 0
    if n > 0 { Weekday::try_from((b[0] as u8).wrapping_sub(b'0')).unwrap_or(Weekday::Mon) } else { Weekday::Mon }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(m: u32, day: u32) -> NaiveDate { NaiveDate::from_ymd_opt(2026, m, day).unwrap() }
    #[test] fn grids() {
        let g = month_grid(2026, 12, Weekday::Sat);
        assert_eq!((g[0][0], g[0][3]), (Day { date: d(11, 28), in_month: false }, Day { date: d(12, 1), in_month: true }));
        let g = month_grid(2026, 2, Weekday::Mon);
        assert_eq!((g[0][0].date, g[0][6].date), (d(1, 26), d(2, 1)));
        for f in [Weekday::Mon, Weekday::Sun, Weekday::Sat] { for m in 1..=12 {
            let g = month_grid(2026, m, f);
            assert!(g.iter().all(|w| w[0].date.weekday() == f) && g.iter().flatten().filter(|x| x.in_month).count() == d(m, 1).num_days_in_month() as usize);
        } }
    }
    #[test] fn days_and_upcoming() {
        let e = |title: &str, a: (u32, u32), b: Option<(u32, u32)>, all_day| Event { title: title.into(), start: d(12, a.0).and_hms_opt(a.1, 0, 0).unwrap(), end: b.map(|b| d(12, b.0).and_hms_opt(b.1, 0, 0).unwrap()), all_day, location: String::new(), link: None, calendar: String::new() };
        let s = State { events: Arc::new(vec![e("trip", (1, 0), Some((3, 0)), true), e("call", (2, 9), Some((2, 10)), false), e("late", (2, 23), Some((3, 1)), false), e("ping", (3, 9), None, false)]), ..Default::default() };
        let on = |x| s.on(d(12, x)).map(|e| e.title.clone()).collect::<Vec<_>>();
        assert_eq!((on(1), on(2), on(3)), (vec!["trip".into()], vec!["trip".into(), "call".into(), "late".into()], vec!["late".into(), "ping".into()]));
        let up = |h, m| s.upcoming(d(12, 3).and_hms_opt(h, m, 0).unwrap()).map(|e| e.title.clone()).collect::<Vec<_>>();
        assert_eq!((up(0, 30), up(9, 10), up(9, 20)), (vec!["late".to_string(), "ping".into()], vec!["ping".into()], vec![]));
    }
    #[test] fn only_https_addresses() {
        assert_eq!(address(" webcal://a.example/x.ics ").as_deref(), Some("https://a.example/x.ics"));
        for bad in ["http://a.example/x", "file:///C:/x.ics", "x", ""] { assert_eq!(address(bad), None); }
        assert_eq!(fetch(&web(Duration::from_secs(1)), "file:///C:/x.ics"), Err(Problem::BadLink));
    }
}
