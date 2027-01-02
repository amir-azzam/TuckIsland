//! Reading ICS text: events, repeats (RFC 5545), moved and cancelled occurrences, time zones. Pure. Translated from
//! Atoll's CalendarService and Recurrence (MIT).
use super::calendar::Event;
use chrono::{Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Weekday};
use std::{collections::{BTreeSet, HashMap, HashSet}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Freq { Daily, Weekly, Monthly, Yearly }
#[derive(Clone, Debug)]
pub(super) struct Rule { freq: Freq, interval: u32, count: u32, until: Option<NaiveDateTime>, by_day: Vec<(i32, Weekday)>, by_month_day: Vec<i32>, by_month: Vec<u32>, by_set_pos: Vec<i32>, week_start: Weekday }

fn day_of(d: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match d.to_ascii_uppercase().as_str() { "MO" => Mon, "TU" => Tue, "WE" => Wed, "TH" => Thu, "FR" => Fri, "SA" => Sat, "SU" => Sun, _ => return None })
}
impl Rule {
    /// `until`: turns UNTIL into the event's own clock. None: no repeat it knows.
    fn parse(text: &str, until: impl Fn(&str) -> Option<NaiveDateTime>) -> Option<Self> {
        let mut p: HashMap<String, &str> = HashMap::new();
        for (k, v) in text.split(';').filter_map(|x| x.split_once('=')) { p.entry(k.trim().to_ascii_uppercase()).or_insert(v.trim()); }
        let get = |k: &str| p.get(k).copied().unwrap_or("");
        let ints = |k: &str| get(k).split(',').filter_map(|x| x.trim().parse::<i32>().ok()).filter(|v| *v != 0 && v.abs() <= 366).collect::<Vec<_>>();
        Some(Self {
            freq: match get("FREQ").to_ascii_uppercase().as_str() { "DAILY" => Freq::Daily, "WEEKLY" => Freq::Weekly, "MONTHLY" => Freq::Monthly, "YEARLY" => Freq::Yearly, _ => return None },
            interval: get("INTERVAL").parse().unwrap_or(1).clamp(1, 10_000), count: get("COUNT").parse().unwrap_or(0),
            until: p.get("UNTIL").and_then(|u| until(u)),
            by_day: get("BYDAY").split(',').filter_map(|d| {
                let d = d.trim();
                let at = d.len().checked_sub(2).filter(|a| d.is_char_boundary(*a))?;
                Some((d[..at].parse().unwrap_or(0), day_of(&d[at..])?))
            }).collect(),
            by_month_day: ints("BYMONTHDAY"), by_month: ints("BYMONTH").into_iter().filter(|m| (1..=12).contains(m)).map(|m| m as u32).collect(),
            by_set_pos: ints("BYSETPOS"), week_start: day_of(get("WKST")).unwrap_or(Weekday::Mon),
        })
    }
    /// The repeats from `start` between `from` and `to`, all in the event's own clock. Without COUNT the periods long
    /// before `from` are skipped; with it every one from the first is counted.
    pub(super) fn expand(&self, start: NaiveDateTime, from: NaiveDateTime, to: NaiveDateTime) -> Vec<NaiveDateTime> {
        let mut out = vec![];
        let mut made = 0;
        let mut k = if self.count > 0 { 0 } else { (self.periods_before(start.date(), from.date()) - 1).max(0) };
        for _ in 0..50_000 {
            let Some((first, days)) = self.period(start.date(), k) else { break };
            k += 1;
            if first > to.date() || self.until.is_some_and(|u| first > u.date()) { break; }
            for d in days {
                let at = d.and_time(start.time());
                if at < start { continue; }
                if self.until.is_some_and(|u| at > u) || self.count > 0 && made >= self.count { return out; }
                made += 1;
                if at > to { return out; }
                if at >= from { out.push(at); }
            }
        }
        out
    }
    fn week_of(&self, d: NaiveDate) -> NaiveDate { d.week(self.week_start).checked_first_day().unwrap_or(d) }
    fn periods_before(&self, start: NaiveDate, from: NaiveDate) -> i64 {
        if from <= start { return 0; }
        let n = match self.freq {
            Freq::Daily => (from - start).num_days(),
            Freq::Weekly => (self.week_of(from) - self.week_of(start)).num_days() / 7,
            Freq::Monthly => i64::from(from.year() - start.year()) * 12 + i64::from(from.month()) - i64::from(start.month()),
            Freq::Yearly => i64::from(from.year() - start.year()),
        };
        n / i64::from(self.interval)
    }
    /// The k-th period of the series: its first day, and the days in it, in order.
    fn period(&self, start: NaiveDate, k: i64) -> Option<(NaiveDate, Vec<NaiveDate>)> {
        let n = u64::try_from(k).ok()?.checked_mul(self.interval.into())?;
        let month_ok = |d: &NaiveDate| self.by_month.is_empty() || self.by_month.contains(&d.month());
        let (first, mut days) = match self.freq {
            Freq::Daily => {
                let d = start.checked_add_days(Days::new(n))?;
                let ok = (self.by_day.is_empty() || self.by_day.iter().any(|b| b.1 == d.weekday())) && month_ok(&d)
                    && (self.by_month_day.is_empty() || self.month_days(d.with_day(1)?).contains(&d));
                (d, if ok { vec![d] } else { vec![] })
            }
            Freq::Weekly => {
                let first = self.week_of(start).checked_add_days(Days::new(n.checked_mul(7)?))?;
                let days = (0..7).filter_map(|i| first.checked_add_days(Days::new(i)))
                    .filter(|d| if self.by_day.is_empty() { d.weekday() == start.weekday() } else { self.by_day.iter().any(|b| b.1 == d.weekday()) }).filter(month_ok).collect();
                (first, days)
            }
            Freq::Monthly => {
                let first = start.with_day(1)?.checked_add_months(Months::new(n.try_into().ok()?))?;
                (first, if month_ok(&first) { self.in_month(first, start.day()) } else { vec![] })
            }
            Freq::Yearly => {
                let year = start.year().checked_add(n.try_into().ok()?)?;
                let first = NaiveDate::from_ymd_opt(year, 1, 1)?;
                // BYDAY alone spans the whole year: "MO" is every Monday, "20MO" the year's 20th
                let days = if !self.by_day.is_empty() && self.by_month.is_empty() && self.by_month_day.is_empty() {
                    self.weekdays(first, if first.leap_year() { 366 } else { 365 })
                } else {
                    let months: Vec<u32> = if !self.by_month.is_empty() { self.by_month.clone() } else if !self.by_month_day.is_empty() { (1..=12).collect() } else { vec![start.month()] };
                    months.iter().filter_map(|m| NaiveDate::from_ymd_opt(year, *m, 1)).flat_map(|m| self.in_month(m, start.day())).collect()
                };
                (first, days)
            }
        };
        days.sort();
        days.dedup();
        if !self.by_set_pos.is_empty() {
            let n = days.len() as i32;
            days = self.by_set_pos.iter().map(|p| if *p > 0 { p - 1 } else { n + p }).filter(|i| (0..n).contains(i)).map(|i| days[i as usize]).collect();
            days.sort();
            days.dedup();
        }
        Some((first, days))
    }
    fn month_days(&self, first: NaiveDate) -> Vec<NaiveDate> {
        let len = i32::from(first.num_days_in_month());
        self.by_month_day.iter().map(|d| if *d > 0 { *d } else { len + d + 1 }).filter(|d| (1..=len).contains(d)).filter_map(|d| first.with_day(d as u32)).collect()
    }
    fn in_month(&self, first: NaiveDate, start_day: u32) -> Vec<NaiveDate> {
        if !self.by_day.is_empty() {
            let mut picked = self.weekdays(first, first.num_days_in_month().into());
            if !self.by_month_day.is_empty() { let md = self.month_days(first); picked.retain(|d| md.contains(d)); }
            return picked;
        }
        if !self.by_month_day.is_empty() { return self.month_days(first); }
        first.with_day(start_day).into_iter().collect()   // the 31st in a month of 30: none that month
    }
    fn weekdays(&self, first: NaiveDate, len: u32) -> Vec<NaiveDate> {
        let mut out = vec![];
        for (ord, day) in &self.by_day {
            let all: Vec<_> = first.iter_days().take(len as usize).filter(|d| d.weekday() == *day).collect();
            match *ord { 0 => out.extend(all), o => out.extend(if o > 0 { all.get(o as usize - 1) } else { all.len().checked_sub(o.unsigned_abs() as usize).and_then(|i| all.get(i)) }) }
        }
        out
    }
}

/// One rule of a zone the file describes itself: from `start` (and its repeats) on, the offset is `offset` seconds.
#[derive(Debug)]
struct Shift { start: NaiveDateTime, rule: Option<Rule>, offset: i64 }
/// Whose clock a time is on.
#[derive(Clone, Debug)]
enum Zone { Here, Utc, Named(chrono_tz::Tz), Described(Arc<Vec<Shift>>) }
impl Zone {
    fn offset(shifts: &[Shift], wall: NaiveDateTime) -> i64 {
        shifts.iter().filter_map(|s| {
            let on = match &s.rule { Some(r) => r.expand(s.start, wall - TimeDelta::days(400), wall).pop(), None => (s.start <= wall).then_some(s.start) };
            on.map(|on| (on, s.offset))
        }).max_by_key(|x| x.0).or(shifts.first().map(|s| (s.start, s.offset))).map_or(0, |x| x.1)
    }
    fn to_utc(&self, wall: NaiveDateTime) -> NaiveDateTime {
        // a time the clocks skip counts as the hour after
        fn of<T: TimeZone>(z: &T, wall: NaiveDateTime) -> NaiveDateTime {
            z.from_local_datetime(&wall).earliest().or_else(|| z.from_local_datetime(&(wall + TimeDelta::hours(1))).earliest()).map_or(wall, |t| t.naive_utc())
        }
        match self { Zone::Here => of(&Local, wall), Zone::Utc => wall, Zone::Named(z) => of(z, wall), Zone::Described(s) => wall - TimeDelta::seconds(Self::offset(s, wall)) }
    }
    fn from_utc(&self, utc: NaiveDateTime) -> NaiveDateTime {
        match self {
            Zone::Here => Local.from_utc_datetime(&utc).naive_local(), Zone::Utc => utc, Zone::Named(z) => z.from_utc_datetime(&utc).naive_local(),
            Zone::Described(s) => { let near = utc + TimeDelta::seconds(Self::offset(s, utc)); utc + TimeDelta::seconds(Self::offset(s, near)) }
        }
    }
    fn to_local(&self, wall: NaiveDateTime) -> NaiveDateTime { if let Zone::Here = self { wall } else { Zone::Here.from_utc(self.to_utc(wall)) } }
    fn from_local(&self, local: NaiveDateTime) -> NaiveDateTime { if let Zone::Here = self { local } else { self.from_utc(Zone::Here.to_utc(local)) } }
}
/// A zone by its name: "Europe/Berlin", Windows' "W. Europe Standard Time", "/mozilla.org/.../Europe/Berlin".
fn named_zone(name: &str) -> Option<chrono_tz::Tz> {
    let name = name.trim().trim_matches('"').trim_start_matches('/');
    if let Ok(z) = name.parse() { return Some(z); }
    let parts: Vec<&str> = name.split('/').collect();
    for i in 1..parts.len() { if let Ok(z) = parts[i..].join("/").parse() { return Some(z); } }
    let id: Vec<u16> = name.encode_utf16().collect();
    let mut out = [0u16; 128];
    let mut err = windows::Win32::Globalization::UErrorCode(0);
    if id.is_empty() { return None; }
    let n = unsafe { windows::Win32::Globalization::ucal_getTimeZoneIDForWindowsID(id.as_ptr(), id.len() as i32, windows::core::PCSTR::null(), out.as_mut_ptr(), out.len() as i32, &mut err) };
    if err.0 > 0 || n <= 0 || n as usize > out.len() { return None; }
    String::from_utf16_lossy(&out[..n as usize]).parse().ok()
}

/// name -> (parameters, value), in file order.
type Props = HashMap<String, Vec<(String, String)>>;
fn one<'a>(p: &'a Props, k: &str) -> Option<(&'a str, &'a str)> { p.get(k)?.first().map(|(a, b)| (a.as_str(), b.as_str())) }
/// One BEGIN...END, without what is inside its own children.
struct Block { name: String, props: Props, parent_tzid: Option<usize> }

fn blocks(ics: &str) -> Vec<Block> {
    let text = ics.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out: Vec<Block> = vec![];
    let mut open: Vec<usize> = vec![];
    for line in text.lines() {
        // the colon that ends the name and parameters is the first one outside quotes
        let mut quoted = false;
        let Some(colon) = line.char_indices().find(|(_, c)| { if *c == '"' { quoted = !quoted; } *c == ':' && !quoted }).map(|(i, _)| i) else { continue };
        let (head, value) = (&line[..colon], line[colon + 1..].trim_end_matches('\r'));
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        let name = name.trim().to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" => { out.push(Block { name: value.trim().to_ascii_uppercase(), props: Props::new(), parent_tzid: open.last().copied() }); open.push(out.len() - 1); }
            "END" => { let v = value.trim().to_ascii_uppercase(); if let Some(i) = open.iter().rposition(|i| out[*i].name == v) { open.truncate(i); } }
            _ => if let Some(i) = open.last() { out[*i].props.entry(name).or_default().push((params.into(), value.into())); }
        }
    }
    out
}

struct Zones { described: HashMap<String, Arc<Vec<Shift>>> }
impl Zones {
    fn new(all: &[Block]) -> Self {
        let mut described: HashMap<String, Vec<Shift>> = HashMap::new();
        for b in all.iter().filter(|b| matches!(b.name.as_str(), "STANDARD" | "DAYLIGHT")) {
            let Some(id) = b.parent_tzid.and_then(|i| one(&all[i].props, "TZID")) else { continue };
            let (Some(start), Some(offset)) = (one(&b.props, "DTSTART").and_then(|d| stamp(d.1)), one(&b.props, "TZOFFSETTO").and_then(|o| offset(o.1))) else { continue };
            let rule = one(&b.props, "RRULE").and_then(|r| Rule::parse(r.1, |u| stamp(u.trim_end_matches('Z'))));
            described.entry(id.1.trim().into()).or_default().push(Shift { start, rule, offset });
        }
        Self { described: described.into_iter().map(|(k, v)| (k, Arc::new(v))).collect() }
    }
    fn of(&self, params: &str) -> Zone {
        let Some(id) = params.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0.eq_ignore_ascii_case("TZID")).map(|p| p.1.trim().trim_matches('"')) else { return Zone::Here };
        if let Some(z) = named_zone(id) { return Zone::Named(z); }
        // Outlook's "Customized Time Zone": as the file itself describes it
        if let Some(s) = self.described.get(id) { return Zone::Described(s.clone()); }
        super::util::log_once("calendar: unknown time zone, taken as this PC's", "");
        Zone::Here
    }
}
fn offset(s: &str) -> Option<i64> {
    let s = s.trim();
    let (sign, d) = match s.as_bytes().first()? { b'-' => (-1, &s[1..]), b'+' => (1, &s[1..]), _ => (1, s) };
    let n = |r: std::ops::Range<usize>| d.get(r).and_then(|x| x.parse::<i64>().ok());
    Some(sign * (n(0..2)? * 3600 + n(2..4)? * 60 + n(4..6).unwrap_or(0)))
}
fn stamp(s: &str) -> Option<NaiveDateTime> { NaiveDateTime::parse_from_str(s.trim(), "%Y%m%dT%H%M%S").ok() }

struct Time { local: NaiveDateTime, wall: NaiveDateTime, all_day: bool, zone: Zone }
fn time(z: &Zones, (params, value): (&str, &str)) -> Option<Time> {
    let value = value.trim();
    if value.len() == 8 {
        let d = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?.and_time(NaiveTime::MIN);
        return Some(Time { local: d, wall: d, all_day: true, zone: Zone::Here });
    }
    let wall = stamp(value.trim_end_matches('Z'))?;
    if !(1800..2300).contains(&wall.year()) { return None; }
    let zone = if value.ends_with('Z') { Zone::Utc } else { z.of(params) };
    Some(Time { local: zone.to_local(wall), wall, all_day: false, zone })
}
fn until(value: &str, zone: &Zone) -> Option<NaiveDateTime> {
    if value.len() == 8 { return NaiveDate::parse_from_str(value, "%Y%m%d").ok()?.and_hms_opt(23, 59, 59); }
    let t = stamp(value.trim_end_matches('Z'))?;
    Some(if value.ends_with('Z') { zone.from_utc(t) } else { t })
}
/// "PT1H30M", "P1D", "P2W"
fn duration(s: &str) -> Option<TimeDelta> {
    let s = s.trim().trim_start_matches('+').strip_prefix('P')?;
    let (mut n, mut secs) = (0i64, 0i64);
    for c in s.chars() {
        let times = match c { '0'..='9' => { n = n.checked_mul(10)?.checked_add(i64::from(c as u32 - 48))?; continue; } 'T' => continue, 'W' => 604_800, 'D' => 86_400, 'H' => 3600, 'M' => 60, 'S' => 1, _ => return None };
        secs = secs.checked_add(n.checked_mul(times)?)?;
        n = 0;
    }
    (secs <= 10 * 366 * 86_400).then(|| TimeDelta::seconds(secs))
}
fn length(z: &Zones, p: &Props, start: &Time, otherwise: TimeDelta) -> TimeDelta {
    if let Some(e) = one(p, "DTEND").and_then(|e| time(z, e)).filter(|e| e.local > start.local) { return e.local - start.local; }
    one(p, "DURATION").and_then(|d| duration(d.1)).unwrap_or(otherwise)
}
fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' { o.push(c); continue; }
        match it.next() { Some('n' | 'N') => o.push(' '), Some(c) => o.push(c), None => {} }
    }
    o.trim().to_string()
}

const CALLS: [&str; 14] = ["zoom.us", "zoom.com", "meet.google.com", "teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "webex.com", "meet.jit.si", "discord.gg", "discord.com", "whereby.com", "skype.com", "gotomeeting.com", "around.co"];
/// The address of the call: a known meeting site in any field, else the event's own link.
fn call(p: &Props) -> Option<String> {
    let mut first = None;
    for key in ["X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL", "URL", "LOCATION", "DESCRIPTION"] {
        let Some((_, v)) = one(p, key) else { continue };
        let v = unescape(v);
        for (link, call) in links(&v) {
            if call { return Some(link.into()); }
            if !matches!(key, "LOCATION" | "DESCRIPTION") { first.get_or_insert_with(|| link.to_string()); }
        }
    }
    first
}
/// The first link to a call in a text.
pub(super) fn call_in(text: &str) -> Option<String> { links(text).find(|l| l.1).map(|l| l.0.to_string()) }
/// The https links of a text, and whether each is a call.
fn links(v: &str) -> impl Iterator<Item = (&str, bool)> {
    v.match_indices("https://").filter_map(move |(i, _)| {
        let link = v[i..].split(|c: char| c.is_whitespace() || c.is_control() || "\\\"<>,;".contains(c)).next().unwrap_or("").trim_end_matches(['.', ')', ']']);
        let host = link[8..].split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if host.is_empty() || host.contains(['@', ':']) { return None; }
        Some((link, CALLS.iter().any(|c| host == *c || host.strip_suffix(c).is_some_and(|r| r.ends_with('.')))))
    })
}

/// The events between `from` and `to` (this PC's clock), by start. None: this is no calendar.
pub(super) fn read(ics: &str, calendar: &str, from: NaiveDateTime, to: NaiveDateTime) -> Option<Vec<Event>> {
    let all = blocks(ics);
    if !all.iter().any(|b| b.name == "VCALENDAR") { return None; }
    let z = Zones::new(&all);
    let uid = |p: &Props| one(p, "UID").map_or(String::new(), |u| u.1.to_string());
    let events: Vec<&Props> = all.iter().filter(|b| b.name == "VEVENT").map(|b| &b.props).collect();
    let mut moved: HashMap<String, Vec<&Props>> = HashMap::new();
    for e in events.iter().filter(|e| e.contains_key("RECURRENCE-ID")) { moved.entry(uid(e)).or_default().push(e); }
    let mut out = vec![];
    for e in events.iter().filter(|e| !e.contains_key("RECURRENCE-ID")) {
        let m = moved.remove(&uid(e)).unwrap_or_default();
        add(&z, e, &m, calendar, from, to, &mut out);
    }
    // moved occurrences whose series isn't in the file: on their own
    for e in moved.into_values().flatten() { add(&z, e, &[], calendar, from, to, &mut out); }
    out.sort_by(|a, b| (a.start, !a.all_day, &a.title).cmp(&(b.start, !b.all_day, &b.title)));
    Some(out)
}
fn add(z: &Zones, e: &Props, moved: &[&Props], calendar: &str, from: NaiveDateTime, to: NaiveDateTime, out: &mut Vec<Event>) {
    let cancelled = |p: &Props| one(p, "STATUS").is_some_and(|s| s.1.trim().eq_ignore_ascii_case("CANCELLED"));
    let Some(start) = one(e, "DTSTART").and_then(|d| time(z, d)) else { return };
    if cancelled(e) { return; }
    let text = |p: &Props, k: &str| one(p, k).map(|s| unescape(s.1));
    let (title, location, link) = (text(e, "SUMMARY").unwrap_or_default(), text(e, "LOCATION").unwrap_or_default(), call(e));
    let len = length(z, e, &start, if start.all_day { TimeDelta::days(1) } else { TimeDelta::zero() });
    let minute = |t: NaiveDateTime| t.and_utc().timestamp().div_euclid(60);
    let times = |k: &str| -> Vec<Time> { e.get(k).into_iter().flatten().flat_map(|(p, v)| v.split(',').filter_map(|v| time(z, (p, v.split('/').next()?))).collect::<Vec<_>>()).collect() };

    // the dates the series leaves out, and those moved or cancelled on their own
    let (mut skip, mut skip_days) = (HashSet::new(), HashSet::new());
    for x in times("EXDATE") { if x.all_day && !start.all_day { skip_days.insert(x.local.date()); } else { skip.insert(minute(x.local)); } }
    for m in moved { if let Some(was) = one(m, "RECURRENCE-ID").and_then(|r| time(z, r)) { if was.all_day && !start.all_day { skip_days.insert(was.local.date()); } else { skip.insert(minute(was.local)); } } }

    let mut starts = BTreeSet::new();
    match one(e, "RRULE").and_then(|r| Rule::parse(r.1, |u| until(u, &start.zone))) {
        None => { starts.insert(start.local); }
        // in the event's own clock, a day either side and back by its length (one begun before the window may still be on)
        Some(rule) => {
            let a = start.zone.from_local(from - TimeDelta::days(1) - len);
            for at in rule.expand(start.wall, a, start.zone.from_local(to + TimeDelta::days(1))) { starts.insert(start.zone.to_local(at)); }
        }
    }
    starts.extend(times("RDATE").into_iter().map(|t| t.local));
    let mut seen = HashSet::new();
    let within = |s: NaiveDateTime, len: TimeDelta| s + len >= from && s <= to;
    let end = |s: NaiveDateTime, len: TimeDelta| (len > TimeDelta::zero()).then(|| s + len);
    for s in starts {
        if seen.insert(minute(s)) && !skip.contains(&minute(s)) && !skip_days.contains(&s.date()) && within(s, len) {
            out.push(Event { title: title.clone(), start: s, end: end(s, len), all_day: start.all_day, location: location.clone(), link: link.clone(), calendar: calendar.into() });
        }
    }
    for m in moved.iter().filter(|m| !cancelled(m)) {
        let Some(at) = one(m, "DTSTART").and_then(|d| time(z, d)) else { continue };
        let len = length(z, m, &at, len);
        if !within(at.local, len) { continue; }
        out.push(Event { title: text(m, "SUMMARY").unwrap_or_else(|| title.clone()), start: at.local, end: end(at.local, len), all_day: at.all_day,
            location: text(m, "LOCATION").unwrap_or_else(|| location.clone()), link: call(m).or_else(|| link.clone()), calendar: calendar.into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u32, day: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(y, m, day).unwrap().and_time(NaiveTime::MIN) }
    fn t(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(y, m, day).unwrap().and_hms_opt(h, min, 0).unwrap() }
    fn ics(events: &[&str]) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}END:VCALENDAR\r\n", events.iter().map(|e| format!("BEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\n", e.trim().replace('\n', "\r\n"))).collect::<String>())
    }
    fn ev(events: &[&str], from: NaiveDateTime, to: NaiveDateTime) -> Vec<Event> { read(&ics(events), "c", from, to).unwrap() }
    fn starts(e: &str, from: NaiveDateTime, to: NaiveDateTime) -> Vec<NaiveDateTime> { ev(&[e], from, to).iter().map(|e| e.start).collect() }
    fn utc(e: &[Event]) -> Vec<NaiveDateTime> { e.iter().map(|e| Zone::Here.to_utc(e.start)).collect() }
    const WEEKLY: &str = "UID:series-1\nSUMMARY:Planning\nDTSTART:20261201T090000\nDTEND:20261201T093000\nRRULE:FREQ=WEEKLY;COUNT=3";

    #[test] fn a_moved_occurrence_replaces_the_one_of_the_series() {
        let got = ev(&[WEEKLY, "UID:series-1\nRECURRENCE-ID:20261208T090000\nDTSTART:20261208T120000\nDTEND:20261208T123000"], d(2026, 11, 30), d(2026, 12, 20));
        assert_eq!(got.iter().map(|e| e.start).collect::<Vec<_>>(), [t(2026, 12, 1, 9, 0), t(2026, 12, 8, 12, 0), t(2026, 12, 15, 9, 0)]);
        assert_eq!((got[1].end, got[1].title.as_str()), (Some(t(2026, 12, 8, 12, 30)), "Planning"));
    }
    #[test] fn a_cancelled_occurrence_is_gone_and_the_series_stays() {
        let got = ev(&[WEEKLY, "UID:series-1\nRECURRENCE-ID:20261208T090000\nSTATUS:CANCELLED\nDTSTART:20261208T090000"], d(2026, 11, 30), d(2026, 12, 20));
        assert_eq!(got.iter().map(|e| e.start).collect::<Vec<_>>(), [t(2026, 12, 1, 9, 0), t(2026, 12, 15, 9, 0)]);
    }
    #[test] fn exdate_leaves_a_date_out() {
        for x in ["EXDATE:20261208T090000", "EXDATE;VALUE=DATE:20261208"] { assert_eq!(starts(&format!("{WEEKLY}\n{x}"), d(2026, 11, 30), d(2026, 12, 20)).len(), 2, "{x}"); }
    }
    #[test] fn months() {
        let (a, b) = (d(2026, 1, 1), d(2026, 12, 31));
        assert_eq!(starts("DTSTART:20260131T100000\nRRULE:FREQ=MONTHLY;COUNT=4", a, b), [t(2026, 1, 31, 10, 0), t(2026, 3, 31, 10, 0), t(2026, 5, 31, 10, 0), t(2026, 7, 31, 10, 0)]);
        assert_eq!(starts("DTSTART:20260105T000000\nRRULE:FREQ=MONTHLY;BYDAY=1MO;COUNT=4", a, b), [d(2026, 1, 5), d(2026, 2, 2), d(2026, 3, 2), d(2026, 4, 6)]);
        assert_eq!(starts("DTSTART:20260130T000000\nRRULE:FREQ=MONTHLY;BYDAY=-1FR;COUNT=3", a, b), [d(2026, 1, 30), d(2026, 2, 27), d(2026, 3, 27)]);
        assert_eq!(starts("DTSTART:20260130T000000\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=3", a, b), [d(2026, 1, 30), d(2026, 2, 27), d(2026, 3, 31)]);
    }
    #[test] fn a_daily_series_begun_long_ago_is_still_there() {
        assert_eq!(starts("DTSTART:20200101T080000\nRRULE:FREQ=DAILY", d(2026, 12, 1), t(2026, 12, 3, 23, 0)), [t(2026, 12, 1, 8, 0), t(2026, 12, 2, 8, 0), t(2026, 12, 3, 8, 0)]);
    }
    #[test] fn weeks() {
        assert_eq!(starts("DTSTART:20200106T000000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO", d(2026, 11, 30), d(2026, 12, 31)), [d(2026, 11, 30), d(2026, 12, 14), d(2026, 12, 28)]);
        assert_eq!(starts("DTSTART:20261212T200000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=SA,SU;WKST=SU;COUNT=4", d(2026, 12, 1), d(2027, 2, 1)),
            [t(2026, 12, 12, 20, 0), t(2026, 12, 20, 20, 0), t(2026, 12, 26, 20, 0), t(2027, 1, 3, 20, 0)]);
        assert_eq!(starts("DTSTART:20261205T000000\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=3", d(2026, 12, 1), d(2026, 12, 31)), [d(2026, 12, 7), d(2026, 12, 8), d(2026, 12, 9)]);
    }
    #[test] fn years() {
        let got = ev(&["DTSTART;VALUE=DATE:20240229\nRRULE:FREQ=YEARLY;COUNT=3"], d(2024, 1, 1), d(2032, 12, 31));
        assert_eq!(got.iter().map(|e| e.start).collect::<Vec<_>>(), [d(2024, 2, 29), d(2028, 2, 29), d(2032, 2, 29)]);
        assert!(got.iter().all(|e| e.all_day && e.end == Some(e.start + TimeDelta::days(1))));
        assert_eq!(starts("DTSTART:20260105T000000\nRRULE:FREQ=YEARLY;BYDAY=MO", d(2026, 6, 1), d(2026, 6, 30)), [d(2026, 6, 1), d(2026, 6, 8), d(2026, 6, 15), d(2026, 6, 22), d(2026, 6, 29)]);
        let (a, b) = (d(2026, 1, 1), d(2027, 12, 31));
        assert_eq!(starts("DTSTART:20260518T000000\nRRULE:FREQ=YEARLY;BYDAY=20MO;COUNT=2", a, b), [d(2026, 5, 18), d(2027, 5, 17)]);
        assert_eq!(starts("DTSTART:20260309T000000\nRRULE:FREQ=YEARLY;BYDAY=MO;BYSETPOS=10;COUNT=2", a, b), [d(2026, 3, 9), d(2027, 3, 8)]);
        assert_eq!(starts("DTSTART:20261126T000000\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH;COUNT=2", a, b), [d(2026, 11, 26), d(2027, 11, 25)]);
        assert_eq!(starts("DTSTART:20261212T000000\nRRULE:FREQ=YEARLY;BYMONTHDAY=12;COUNT=4", a, b), [d(2026, 12, 12), d(2027, 1, 12), d(2027, 2, 12), d(2027, 3, 12)]);
    }
    #[test] fn a_repeat_keeps_its_own_zones_time_across_a_change_of_the_clocks() {
        for zone in ["Europe/Berlin", "\"W. Europe Standard Time\"", "\"/Europe/Berlin\"", "/mozilla.org/20050126_1/Europe/Berlin"] {
            let got = ev(&[&format!("DTSTART;TZID={zone}:20260322T090000\nRRULE:FREQ=WEEKLY;COUNT=2")], d(2026, 3, 20), d(2026, 4, 2));
            assert_eq!(utc(&got), [t(2026, 3, 22, 8, 0), t(2026, 3, 29, 7, 0)], "{zone}");
        }
    }
    #[test] fn a_zone_the_file_describes_itself() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:Customized Time Zone\nBEGIN:STANDARD\nDTSTART:16010101T030000\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\nEND:STANDARD\n\
            BEGIN:DAYLIGHT\nDTSTART:16010101T020000\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE\n\
            BEGIN:VEVENT\nDTSTART;TZID=Customized Time Zone:20260322T090000\nRRULE:FREQ=WEEKLY;COUNT=2\nEND:VEVENT\nEND:VCALENDAR";
        assert_eq!(utc(&read(text, "", d(2026, 3, 20), d(2026, 4, 2)).unwrap()), [t(2026, 3, 22, 8, 0), t(2026, 3, 29, 7, 0)]);
    }
    #[test] fn utc_times_and_until_in_utc() {
        let got = ev(&["DTSTART:20261201T070000Z\nRRULE:FREQ=DAILY;UNTIL=20261203T070000Z"], d(2026, 11, 30), d(2026, 12, 10));
        assert_eq!(utc(&got), [t(2026, 12, 1, 7, 0), t(2026, 12, 2, 7, 0), t(2026, 12, 3, 7, 0)]);
    }
    #[test] fn an_alarm_inside_an_event_does_not_become_the_event() {
        let got = ev(&["SUMMARY:Planning\nDESCRIPTION:Join: https://us02web.zoom.us/j/12345?pwd=a.\nDTSTART:20261202T100000\nBEGIN:VALARM\nSUMMARY:Alarm notification\nDESCRIPTION:Reminder\nEND:VALARM"], d(2026, 12, 1), d(2026, 12, 3));
        assert_eq!((got[0].title.as_str(), got[0].link.as_deref()), ("Planning", Some("https://us02web.zoom.us/j/12345?pwd=a")));
    }
    #[test] fn only_real_meeting_hosts_are_join_links() {
        let link = |x: &str| ev(&[&format!("DTSTART:20261202T100000\n{x}")], d(2026, 12, 1), d(2026, 12, 3))[0].link.clone();
        assert_eq!(link("DESCRIPTION:see https://zoom.us.evil.example/j/1"), None);
        assert_eq!(link("DESCRIPTION:see https://notzoom.us/j/1"), None);
        assert_eq!(link("DESCRIPTION:see https://zoom.us@evil.example/"), None);
        assert_eq!(link("URL:https://example.com/a\nDESCRIPTION:x https://meet.google.com/abc"), Some("https://meet.google.com/abc".into()));
        assert_eq!(link("URL:https://example.com/a"), Some("https://example.com/a".into()));
    }
    #[test] fn text_is_unfolded_and_unescaped() {
        let got = ev(&["SUMMARY:First\\Nsecond\\, th\n ird \\\\n اجتماع\nDTSTART:20261202T100000"], d(2026, 12, 1), d(2026, 12, 3));
        assert_eq!(got[0].title, "First second, third \\n اجتماع");
    }
    #[test] fn lengths() {
        let one = |e: &str, from| ev(&[e], from, d(2026, 12, 31));
        assert_eq!(one("DTSTART:20261202T100000\nDURATION:PT1H30M", d(2026, 12, 1))[0].end, Some(t(2026, 12, 2, 11, 30)));
        assert_eq!(one("DTSTART:20261202T100000", d(2026, 12, 1))[0].end, None);
        assert_eq!(one("DTSTART:20261202T100000\nDTEND:20261202T120000", t(2026, 12, 2, 11, 0)).len(), 1, "still on");
        assert_eq!(starts("DTSTART:20261201T100000\nDTEND:20261216T100000\nRRULE:FREQ=MONTHLY;COUNT=2", t(2026, 12, 11, 18, 0), t(2027, 1, 21, 18, 0)), [t(2026, 12, 1, 10, 0), t(2027, 1, 1, 10, 0)]);
        let got = ev(&["UID:m\nDTSTART:20261212T200000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2", "UID:m\nRECURRENCE-ID:20261213T200000\nDTSTART:20261213T210000\nDURATION:PT2H"], d(2026, 12, 1), d(2026, 12, 31));
        assert_eq!((got.len(), got[1].end), (2, Some(t(2026, 12, 13, 23, 0))));
    }
    #[test] fn rdate_adds_exdate_wins_and_a_date_counts_once() {
        let (a, b) = (d(2026, 12, 1), d(2026, 12, 31));
        assert_eq!(starts("DTSTART:20261202T100000\nRDATE:20261209T100000,20261216T100000", a, b).len(), 3);
        assert_eq!(starts("DTSTART:20261212T200000\nRDATE:20261214T200000\nEXDATE:20261212T200000", a, b), [t(2026, 12, 14, 20, 0)]);
        assert_eq!(starts("DTSTART:20261212T200000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20261213T200000", a, b).len(), 3);
    }
    #[test] fn broken_text_does_not_panic() {
        assert!(!starts("DTSTART:20261202T100000\nRRULE:FREQ=WEEKLY;BYDAY=X,,1,é;INTERVAL=0", d(2026, 12, 1), d(2026, 12, 20)).is_empty());
        assert!(read("<html>not a calendar</html>", "", d(2026, 1, 1), d(2027, 1, 1)).is_none());
        for x in ["DTSTART:99999999T999999", "DTSTART;TZID=:20261202T100000", "DTSTART:20261202T100000\nDURATION:P99999999999999999999D", "DTSTART:20261202T100000\nRRULE:FREQ=YEARLY;INTERVAL=4000000000;COUNT=9",
            "DTSTART:20260230T100000", "DTSTART:20261202T100000\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=2", "END:VEVENT\nEND:X", "DTSTART:20261202T100000\nRRULE:FREQ=YEARLY;BYDAY=-2147483648MO;COUNT=2"] {
            let _ = ev(&[x], d(2026, 1, 1), d(2027, 1, 1));
        }
    }
}
