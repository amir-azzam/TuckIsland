//! Countdown, pomodoro, stopwatch, alarms, and the reminders' ringing. The state is pure (the time is passed in); one
//! thread sleeps until the next thing is due. Translated in part from Atoll's TimerService and AlarmService (MIT).
//!
//! Countdowns count `tick()`: milliseconds that run on while the PC sleeps and don't move when the clock is changed.
//! Alarms and reminders go by the wall clock.
use super::{Update, store::Store, util::{Wake, lenient, lock, next_id, only_good}};
use crate::bus::{Bus, Event};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread::JoinHandle, time::Duration};

/// Milliseconds since Windows started, sleep included. The `now` of every countdown and stopwatch method.
pub fn tick() -> u64 { unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now { pub tick: u64, pub wall: NaiveDateTime }
impl Now { pub fn real() -> Self { Self { tick: tick(), wall: Local::now().naive_local() } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Run { /** ends at this tick */ Going(u64), /** milliseconds left */ Paused(u64) }
impl Run {
    pub fn left_ms(&self, tick: u64) -> u64 { match *self { Run::Going(end) => end.saturating_sub(tick), Run::Paused(left) => left } }
    pub fn paused(&self) -> bool { matches!(self, Run::Paused(_)) }
    fn pause(&mut self, paused: bool, tick: u64) {
        let left = self.left_ms(tick);
        *self = if paused { Run::Paused(left) } else { Run::Going(tick + left) };
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Countdown { pub label: String, pub total_ms: u64, pub run: Run }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase { Work, ShortBreak, LongBreak }
/// Minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lengths { pub work: u32, pub short_break: u32, pub long_break: u32 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pomodoro { pub phase: Phase, /** 1..=4 */ pub round: u8, pub total_ms: u64, pub run: Run, pub lengths: Lengths }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch { /** running since this tick */ pub since: Option<u64>, /** counted before the last pause */ pub before_ms: u64, /** total time at each lap */ pub laps: Vec<u64> }
impl Stopwatch { pub fn elapsed_ms(&self, tick: u64) -> u64 { self.before_ms + self.since.map_or(0, |s| tick.saturating_sub(s)) } }

pub const WEEKDAYS: u8 = 0b0011111;
pub const EVERY_DAY: u8 = 0b1111111;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    /// 0 for a new one: `set_alarm` gives it its id.
    pub id: u64, pub hour: u8, pub minute: u8,
    /// Bits: Monday 1, Tuesday 2 ... Sunday 64. 0: once, then it turns itself off.
    pub days: u8, pub on: bool, pub label: String,
    /// Kept by the service.
    pub last_rang: Option<NaiveDateTime>, pub armed: Option<NaiveDateTime>, pub snoozed: Option<NaiveDateTime>,
}
impl Alarm {
    /// The next time it rings; None: off.
    pub fn next(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let snoozed = self.snoozed.filter(|s| *s > now);
        let own = self.on.then(|| (0..=7).filter_map(|d| self.at(now.date() + TimeDelta::days(d))).find(|at| *at > now)).flatten();
        [snoozed, own].into_iter().flatten().min()
    }
    /// When it is set for on that day; None: not that day. A time the clocks skip that night becomes the first minute
    /// that exists.
    fn at(&self, day: NaiveDate) -> Option<NaiveDateTime> {
        if self.days != 0 && self.days & (1 << day.weekday().num_days_from_monday()) == 0 { return None; }
        let mut at = day.and_time(NaiveTime::from_hms_opt(self.hour.into(), self.minute.into(), 0)?);
        for _ in 0..180 { if Local.from_local_datetime(&at).earliest().is_some() { break; } at += TimeDelta::minutes(1); }
        Some(at)
    }
    /// What is due now: its ring, or, too late for that, word that it was missed. `rang` answers for both.
    fn due(&self, now: NaiveDateTime) -> Option<Due> {
        let fresh = |at: NaiveDateTime| now - at <= GRACE;
        let snoozed = self.snoozed.filter(|s| *s <= now);
        // a mark from the future was made while the PC's clock was wrong: it must not keep the alarm quiet
        let mark = |t: Option<NaiveDateTime>| t.filter(|t| *t <= now + TimeDelta::hours(2));
        let (rang, armed) = (mark(self.last_rang), mark(self.armed));
        // the last time it was set for: today's, yesterday's just after midnight, or up to a week back
        let own = self.on.then(|| (0..=7).filter_map(|back| self.at(now.date() - TimeDelta::days(back))).find(|at| *at <= now)).flatten()
            .filter(|at| rang.is_none_or(|r| r < *at) && armed.is_none_or(|a| *at >= a));
        if snoozed.is_some_and(fresh) || own.is_some_and(fresh) { return Some(Due::Ring); }
        // with neither mark nobody knows that it was already set then
        (snoozed.is_some() || own.is_some() && (rang.is_some() || armed.is_some())).then_some(Due::Missed)
    }
    fn rang(&mut self, now: NaiveDateTime) {
        self.last_rang = Some(now);
        self.snoozed = None;
        if self.days == 0 { self.on = false; }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Due { Ring, Missed }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder { pub id: u64, pub text: String, pub at: NaiveDateTime, /** it rang and waits for "done" or "later" */ pub rang: bool }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub countdown: Option<Countdown>, pub pomodoro: Option<Pomodoro>, pub stopwatch: Stopwatch,
    pub alarms: Vec<Alarm>, /** soonest first */ pub reminders: Vec<Reminder>,
    /// Work sessions finished on `counted_on`.
    pub pomodoros: u32, pub counted_on: Option<chrono::NaiveDate>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Ring {
    Countdown { label: String, total_ms: u64 },
    /// The next phase is already running.
    Pomodoro { finished: Phase, next: Phase, round: u8 },
    Alarm(Alarm),
    /// The PC was off or asleep at its time, for longer than a late ring makes sense: only tell. Sent once.
    Missed(Alarm),
    /// `late`: the PC was off or asleep at its time.
    Reminder { reminder: Reminder, late: bool },
}

/// A missed alarm (the PC slept through it) still rings if it is at most this late.
const GRACE: TimeDelta = TimeDelta::minutes(10);

impl State {
    fn start_phase(p: &mut Pomodoro, phase: Phase, tick: u64) {
        let minutes = match phase { Phase::Work => p.lengths.work, Phase::ShortBreak => p.lengths.short_break, Phase::LongBreak => p.lengths.long_break };
        p.phase = phase;
        p.total_ms = u64::from(minutes.max(1)) * 60_000;
        p.run = Run::Going(tick + p.total_ms);
    }
    /// On to the next phase: (finished, next).
    fn next_phase(p: &mut Pomodoro, tick: u64) -> (Phase, Phase) {
        let was = p.phase;
        let next = match was {
            Phase::Work if p.round >= 4 => Phase::LongBreak,
            Phase::Work => Phase::ShortBreak,
            _ => { p.round = if p.round >= 4 { 1 } else { p.round + 1 }; Phase::Work }
        };
        Self::start_phase(p, next, tick);
        (was, next)
    }
    /// What is due now, once each.
    pub fn due(&mut self, now: Now) -> Vec<Ring> {
        let mut out = vec![];
        if let Some(c) = &self.countdown && !c.run.paused() && c.run.left_ms(now.tick) == 0 {
            out.push(Ring::Countdown { label: c.label.clone(), total_ms: c.total_ms });
            self.countdown = None;
        }
        if let Some(p) = &mut self.pomodoro && !p.run.paused() && p.run.left_ms(now.tick) == 0 {
            // the next phase begins now, also when the PC slept past several
            let (finished, next) = Self::next_phase(p, now.tick);
            if finished == Phase::Work {
                let today = now.wall.date();
                self.pomodoros = if self.counted_on == Some(today) { self.pomodoros + 1 } else { 1 };
                self.counted_on = Some(today);
            }
            out.push(Ring::Pomodoro { finished, next, round: p.round });
        }
        for a in &mut self.alarms {
            if let Some(d) = a.due(now.wall) { a.rang(now.wall); out.push(if d == Due::Ring { Ring::Alarm(a.clone()) } else { Ring::Missed(a.clone()) }); }
        }
        for r in &mut self.reminders {
            if !r.rang && r.at <= now.wall { r.rang = true; out.push(Ring::Reminder { reminder: r.clone(), late: now.wall - r.at > TimeDelta::minutes(2) }); }
        }
        out
    }
    /// How long until something is due; None: nothing will be.
    pub fn until_next(&self, now: Now) -> Option<Duration> {
        let runs = [self.countdown.as_ref().map(|c| c.run), self.pomodoro.as_ref().map(|p| p.run)].into_iter().flatten()
            .filter(|r| !r.paused()).map(|r| Duration::from_millis(r.left_ms(now.tick)));
        let walls = self.alarms.iter().filter_map(|a| if a.due(now.wall).is_some() { Some(now.wall) } else { a.next(now.wall) })
            .chain(self.reminders.iter().filter(|r| !r.rang).map(|r| r.at)).map(|at| (at - now.wall).to_std().unwrap_or_default());
        runs.chain(walls).min()
    }
    /// Work sessions finished today.
    pub fn pomodoros_today(&self, today: NaiveDate) -> u32 { if self.counted_on == Some(today) { self.pomodoros } else { 0 } }

    /// Read back after a restart: `ticks` count from the PC's start, so they are moved by the real time that passed.
    fn came_back(mut self, saved_tick: u64, away_ms: u64, now: Now) -> Self {
        // None: it ended so long ago that ringing would only puzzle
        let moved = |end: u64| {
            let left = end.saturating_sub(saved_tick);
            if left >= away_ms { Some(now.tick + left - away_ms) } else if away_ms - left <= GRACE.num_milliseconds() as u64 { Some(now.tick) } else { None }
        };
        self.countdown = self.countdown.and_then(|mut c| { if let Run::Going(e) = c.run { c.run = Run::Going(moved(e)?); } Some(c) });
        self.pomodoro = self.pomodoro.and_then(|mut p| { if let Run::Going(e) = p.run { p.run = Run::Going(moved(e)?); } Some(p) });
        if let Some(s) = self.stopwatch.since { self.stopwatch.before_ms += saved_tick.saturating_sub(s) + away_ms; self.stopwatch.since = Some(now.tick); }
        self
    }
}

#[derive(Default, Serialize)]
struct Saved { tick: u64, utc_ms: i64, state: State }
const FILE: &str = "timers";
/// What can be understood of the file; true: something in it could not be.
fn read(mut v: serde_json::Value) -> (Saved, bool) {
    let mut state = v.get_mut("state").map(serde_json::Value::take).unwrap_or_default();
    let lost = state.get_mut("alarms").is_some_and(only_good::<Alarm>) | state.get_mut("reminders").is_some_and(only_good::<Reminder>);
    let (state, more): (State, bool) = lenient(state);
    let clock = v["tick"].as_u64().zip(v["utc_ms"].as_i64());
    // without the clock they were saved at, what was running means nothing
    let state = if clock.is_some() { state } else { State { countdown: None, pomodoro: None, stopwatch: Stopwatch::default(), ..state } };
    let (tick, utc_ms) = clock.unwrap_or_default();
    (Saved { tick, utc_ms, state }, lost || more || clock.is_none() && !v.is_null())
}

struct Inner { state: Mutex<State>, wake: Wake, stop: AtomicBool, bus: Bus, store: Store }
pub struct Timers { inner: Arc<Inner>, thread: Option<JoinHandle<()>> }
impl Inner {
    fn tell(&self, s: &State, now: Now) {
        self.bus.send(Event::Data(Update::Timer(Arc::new(s.clone()))));
        self.store.save_soon(FILE, &Saved { tick: now.tick, utc_ms: chrono::Utc::now().timestamp_millis(), state: s.clone() });
    }
    fn run(&self) {
        while !self.stop.load(Ordering::Acquire) {
            let wait = {
                let mut s = lock(&self.state);
                let now = Now::real();
                let rings = s.due(now);
                if !rings.is_empty() {
                    self.tell(&s, now);
                    for r in rings { self.bus.send(Event::Data(Update::Rang(r))); }
                }
                // looked at once a minute even so: someone may set the clock or change the time zone
                s.until_next(Now::real()).map(|d| d.min(Duration::from_secs(60)))
            };
            self.wake.wait(wait);
        }
    }
}
impl Timers {
    pub fn start(bus: Bus, store: Store) -> Self {
        let now = Now::real();
        let (saved, lost) = read(store.load(FILE));
        if lost { store.keep_copy(FILE); }
        let away = (chrono::Utc::now().timestamp_millis() - saved.utc_ms).max(0) as u64;
        let state = saved.state.came_back(saved.tick, away, now);
        let inner = Arc::new(Inner { state: Mutex::new(state), wake: Wake::new(), stop: AtomicBool::new(false), bus, store });
        if lost { inner.tell(&lock(&inner.state), now); } else { inner.bus.send(Event::Data(Update::Timer(Arc::new(lock(&inner.state).clone())))); }
        let i = inner.clone();
        let thread = crate::keep::keep("tuck-timers", move || i.run());
        Self { inner, thread }
    }
    pub fn state(&self) -> Arc<State> { Arc::new(lock(&self.inner.state).clone()) }
    fn change(&self, f: impl FnOnce(&mut State, Now)) {
        let now = Now::real();
        let mut s = lock(&self.inner.state);
        let before = s.clone();
        f(&mut s, now);
        s.reminders.sort_by_key(|r| r.at);
        if *s != before { self.inner.tell(&s, now); }
        drop(s);
        self.inner.wake.wake();
    }
    /// Replaces the countdown there is.
    pub fn countdown(&self, length: Duration, label: &str) {
        let ms = length.as_millis().min(365 * 86_400_000) as u64;
        if ms > 0 { self.change(|s, n| s.countdown = Some(Countdown { label: label.into(), total_ms: ms, run: Run::Going(n.tick + ms) })); }
    }
    pub fn pause_countdown(&self, paused: bool) { self.change(|s, n| if let Some(c) = &mut s.countdown { c.run.pause(paused, n.tick) }) }
    /// "+5 min".
    pub fn add(&self, more: Duration) {
        let ms = more.as_millis().min(86_400_000) as u64;
        self.change(|s, _| if let Some(c) = &mut s.countdown { c.total_ms += ms; match &mut c.run { Run::Going(t) | Run::Paused(t) => *t += ms } })
    }
    pub fn stop_countdown(&self) { self.change(|s, _| s.countdown = None) }
    pub fn pomodoro(&self, lengths: Lengths) {
        self.change(|s, n| {
            let mut p = Pomodoro { phase: Phase::Work, round: 1, total_ms: 0, run: Run::Paused(0), lengths };
            State::start_phase(&mut p, Phase::Work, n.tick);
            s.pomodoro = Some(p);
        })
    }
    pub fn pause_pomodoro(&self, paused: bool) { self.change(|s, n| if let Some(p) = &mut s.pomodoro { p.run.pause(paused, n.tick) }) }
    /// On to the next phase now.
    pub fn skip_phase(&self) { self.change(|s, n| if let Some(p) = &mut s.pomodoro { State::next_phase(p, n.tick); }) }
    pub fn stop_pomodoro(&self) { self.change(|s, _| s.pomodoro = None) }
    pub fn stopwatch(&self, running: bool) {
        self.change(|s, n| { let w = &mut s.stopwatch; if running != w.since.is_some() { w.before_ms = w.elapsed_ms(n.tick); w.since = running.then_some(n.tick); } })
    }
    pub fn lap(&self) { self.change(|s, n| { let t = s.stopwatch.elapsed_ms(n.tick); if s.stopwatch.since.is_some() && s.stopwatch.laps.len() < 999 { s.stopwatch.laps.push(t) } }) }
    pub fn reset_stopwatch(&self) { self.change(|s, _| s.stopwatch = Stopwatch::default()) }
    /// Adds (id 0) or changes an alarm, and arms it.
    pub fn set_alarm(&self, mut a: Alarm) {
        a.hour = a.hour.min(23);
        a.minute = a.minute.min(59);
        a.days &= EVERY_DAY;
        self.change(|s, n| {
            a.armed = Some(n.wall);
            (a.snoozed, a.last_rang) = (None, None);
            if a.id == 0 { a.id = next_id(s.alarms.iter().map(|x| x.id)); }
            match s.alarms.iter_mut().find(|x| x.id == a.id) { Some(x) => *x = a, None => s.alarms.push(a) }
        })
    }
    pub fn remove_alarm(&self, id: u64) { self.change(|s, _| s.alarms.retain(|a| a.id != id)) }
    pub fn snooze_alarm(&self, id: u64, by: Duration) {
        self.change(|s, n| if let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) { a.snoozed = Some(later(n.wall, by)) })
    }
    pub fn remind(&self, text: &str, at: NaiveDateTime) {
        self.change(|s, _| { let id = next_id(s.reminders.iter().map(|r| r.id)); s.reminders.push(Reminder { id, text: text.into(), at, rang: false }) })
    }
    pub fn snooze_reminder(&self, id: u64, by: Duration) {
        self.change(|s, n| if let Some(r) = s.reminders.iter_mut().find(|r| r.id == id) { r.at = later(n.wall, by); r.rang = false })
    }
    /// Done, or not wanted any more.
    pub fn remove_reminder(&self, id: u64) { self.change(|s, _| s.reminders.retain(|r| r.id != id)) }
}
impl Drop for Timers {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Release);
        self.inner.wake.wake();
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}
fn later(now: NaiveDateTime, by: Duration) -> NaiveDateTime { now + TimeDelta::from_std(by.min(Duration::from_secs(366 * 86_400))).unwrap_or_default() }
impl Default for Lengths { fn default() -> Self { Self { work: 25, short_break: 5, long_break: 15 } } }
impl Default for Alarm {
    fn default() -> Self { Self { id: 0, hour: 7, minute: 0, days: 0, on: true, label: String::new(), last_rang: None, armed: None, snoozed: None } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(d: u32, h: u32, m: u32, s: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, s).unwrap() }
    fn alarm(hour: u8, minute: u8, days: u8) -> Alarm { Alarm { id: 1, hour, minute, days, ..Default::default() } }
    // 2026-12-02 is a Wednesday
    #[test] fn rings_at_its_time_once_and_within_grace() {
        let mut a = alarm(7, 0, EVERY_DAY);
        assert!(a.due(t(2, 6, 59, 59)).is_none());
        assert!(a.due(t(2, 7, 0, 0)) == Some(Due::Ring) && a.due(t(2, 7, 9, 0)) == Some(Due::Ring));
        assert!(a.due(t(2, 7, 11, 0)).is_none());
        a.rang(t(2, 7, 0, 0));
        assert!(a.due(t(2, 7, 0, 30)).is_none() && a.due(t(3, 7, 0, 0)) == Some(Due::Ring) && a.on);
        a.hour = 9;
        assert!(a.due(t(2, 9, 0, 0)) == Some(Due::Ring), "changed later the same day");
    }
    #[test] fn weekdays_only() {
        let a = alarm(8, 30, WEEKDAYS);
        assert!(a.due(t(2, 8, 30, 0)) == Some(Due::Ring) && a.due(t(5, 8, 30, 0)).is_none());
        assert_eq!(a.next(t(4, 9, 0, 0)), Some(t(7, 8, 30, 0)));
        // Friday's 23:58 still rings on Saturday at 00:03, Saturday's own doesn't
        let a = alarm(23, 58, WEEKDAYS);
        assert!(a.due(t(5, 0, 3, 0)) == Some(Due::Ring) && a.due(t(5, 23, 58, 30)).is_none());
    }
    #[test] fn once_turns_itself_off() {
        let mut a = alarm(6, 0, 0);
        a.rang(t(2, 6, 0, 0));
        assert!(!a.on && a.next(t(2, 7, 0, 0)).is_none() && a.due(t(3, 6, 0, 0)).is_none());
    }
    #[test] fn before_midnight_rings_just_after() {
        let mut a = alarm(23, 59, EVERY_DAY);
        assert!(a.due(t(2, 0, 1, 0)) == Some(Due::Ring));
        a.rang(t(2, 0, 1, 0));
        assert!(a.due(t(2, 0, 2, 0)).is_none() && a.due(t(2, 23, 59, 10)) == Some(Due::Ring));
    }
    #[test] fn set_for_a_time_past_waits_for_tomorrow() {
        let a = Alarm { armed: Some(t(1, 7, 5, 0)), ..alarm(7, 0, 0) };
        assert!(a.due(t(1, 7, 5, 0)).is_none());
        assert_eq!(a.next(t(1, 7, 5, 0)), Some(t(2, 7, 0, 0)));
        assert!(a.due(t(2, 7, 0, 5)) == Some(Due::Ring));
    }
    #[test] fn a_missed_alarm_is_told_once() {
        // off from Monday evening to Friday 10:00: the last one missed is told, once
        let mut s = State { alarms: vec![Alarm { armed: Some(t(1, 20, 0, 0)), ..alarm(7, 0, EVERY_DAY) }], ..Default::default() };
        let now = |d, h, m| Now { tick: 0, wall: t(d, h, m, 0) };
        assert_eq!(s.until_next(now(4, 10, 0)), Some(Duration::ZERO));
        assert!(matches!(&s.due(now(4, 10, 0))[..], [Ring::Missed(a)] if a.id == 1 && a.on));
        assert!(s.due(now(4, 10, 1)).is_empty());
        assert!(matches!(&s.due(now(5, 7, 0))[..], [Ring::Alarm(_)]));
        // once: off afterwards
        s.alarms = vec![Alarm { armed: Some(t(1, 20, 0, 0)), ..alarm(7, 0, 0) }];
        assert!(matches!(&s.due(now(2, 7, 11))[..], [Ring::Missed(a)] if !a.on));
        assert!(s.due(now(3, 7, 0)).is_empty() && s.until_next(now(3, 7, 0)).is_none());
        // snoozed, then the lid was closed
        s.alarms = vec![Alarm { on: false, last_rang: Some(t(2, 7, 0, 0)), snoozed: Some(t(2, 7, 5, 0)), ..alarm(7, 0, 0) }];
        assert!(matches!(&s.due(now(2, 9, 0))[..], [Ring::Missed(a)] if a.snoozed.is_none()));
        assert!(s.due(now(2, 9, 1)).is_empty());
        // set after today's time, or not known since when: nothing was missed
        for a in [Alarm { armed: Some(t(2, 8, 0, 0)), ..alarm(7, 0, EVERY_DAY) }, alarm(7, 0, EVERY_DAY)] { s.alarms = vec![a]; assert!(s.due(now(2, 12, 0)).is_empty()); }
    }
    #[test] fn one_bad_alarm_does_not_lose_the_others() {
        let good = serde_json::to_value(alarm(6, 0, 0)).unwrap();
        let (s, lost) = read(serde_json::json!({ "tick": 5, "utc_ms": 6, "state": { "alarms": [good, { "hour": "x" }], "reminders": [{ "id": 1 }], "stopwatch": 7, "pomodoros": 3 } }));
        assert!(lost && s.state.alarms.len() == 1 && s.state.reminders.is_empty() && s.state.pomodoros == 3 && s.tick == 5);
        assert!(!read(serde_json::Value::Null).1);
        let whole = serde_json::to_value(Saved { tick: 1, utc_ms: 2, state: State { alarms: vec![alarm(6, 0, 0)], ..Default::default() } }).unwrap();
        assert!(!read(whole).1);
    }
    #[test] fn snoozed_rings_again_once() {
        let mut a = alarm(7, 0, 0);
        a.rang(t(1, 7, 0, 2));
        a.snoozed = Some(t(1, 7, 5, 2));
        assert!(a.due(t(1, 7, 4, 2)).is_none());
        assert_eq!(a.next(t(1, 7, 1, 0)), Some(t(1, 7, 5, 2)));
        assert!(a.due(t(1, 7, 5, 2)) == Some(Due::Ring));
        a.rang(t(1, 7, 5, 2));
        assert!(a.due(t(1, 7, 6, 2)).is_none() && a.next(t(1, 7, 6, 2)).is_none());
    }
    #[test] fn a_clock_set_back_neither_rings_twice_nor_stays_quiet() {
        let mut a = alarm(7, 0, EVERY_DAY);
        a.rang(t(2, 7, 0, 1));
        assert!(a.due(t(2, 7, 0, 0)).is_none(), "clock set back a little");
        a.last_rang = Some(t(30, 7, 0, 0));
        assert!(a.due(t(3, 7, 0, 0)) == Some(Due::Ring), "the clock was weeks ahead once");
    }
    fn at(tick: u64) -> Now { Now { tick, wall: t(2, 12, 0, 0) } }
    #[test] fn countdown_pauses_and_rings_once_whatever_the_clock_says() {
        let mut s = State { countdown: Some(Countdown { label: "tea".into(), total_ms: 5000, run: Run::Going(6000) }), ..Default::default() };
        assert_eq!(s.until_next(at(1000)), Some(Duration::from_secs(5)));
        s.countdown.as_mut().unwrap().run.pause(true, 3000);
        assert!(s.due(at(99_000)).is_empty() && s.until_next(at(99_000)).is_none());
        s.countdown.as_mut().unwrap().run.pause(false, 100_000);
        assert!(s.due(Now { tick: 102_999, wall: t(20, 0, 0, 0) }).is_empty());
        assert_eq!(s.due(Now { tick: 103_000, wall: t(1, 0, 0, 0) }), [Ring::Countdown { label: "tea".into(), total_ms: 5000 }]);
        assert!(s.due(at(200_000)).is_empty());
    }
    #[test] fn pomodoro_goes_round() {
        let l = Lengths { work: 1, short_break: 2, long_break: 3 };
        let mut p = Pomodoro { phase: Phase::Work, round: 1, total_ms: 0, run: Run::Paused(0), lengths: l };
        State::start_phase(&mut p, Phase::Work, 0);
        let mut s = State { pomodoro: Some(p), ..Default::default() };
        let mut now = 0;
        let mut seen = vec![];
        for _ in 0..9 {
            now += s.pomodoro.as_ref().unwrap().run.left_ms(now);
            match &s.due(at(now))[..] { [Ring::Pomodoro { next, round, .. }] => seen.push((*next, *round)), x => panic!("{x:?}") }
        }
        use Phase::*;
        assert_eq!(seen, [(ShortBreak, 1), (Work, 2), (ShortBreak, 2), (Work, 3), (ShortBreak, 3), (Work, 4), (LongBreak, 4), (Work, 1), (ShortBreak, 1)]);
        assert_eq!((s.pomodoros_today(t(2, 0, 0, 0).date()), s.pomodoros_today(t(3, 0, 0, 0).date())), (5, 0));
        // the PC slept past many phases: one ring, and the next phase is whole
        let r = s.due(at(now + 86_400_000));
        assert_eq!(r.len(), 1);
        assert_eq!(s.pomodoro.unwrap().run.left_ms(now + 86_400_000), 60_000);
    }
    #[test] fn reminders_ring_even_late() {
        let r = Reminder { id: 1, text: "x".into(), at: t(1, 9, 0, 0), rang: false };
        let mut s = State { reminders: vec![r], ..Default::default() };
        assert!(matches!(&s.due(at(0))[..], [Ring::Reminder { late: true, .. }]));
        assert!(s.due(at(0)).is_empty() && s.until_next(at(0)).is_none());
    }
    #[test] fn a_restart_keeps_the_timers() {
        let s = State { countdown: Some(Countdown { label: String::new(), total_ms: 60_000, run: Run::Going(1_060_000) }),
            stopwatch: Stopwatch { since: Some(990_000), before_ms: 5, laps: vec![] }, ..Default::default() };
        let b = s.clone().came_back(1_000_000, 20_000, at(500));   // Windows restarted: its ticks began again
        assert_eq!(b.countdown.unwrap().run.left_ms(500), 40_000);
        assert_eq!(b.stopwatch.elapsed_ms(500), 30_005);
        assert!(s.clone().came_back(1_000_000, 120_000, at(500)).countdown.is_some_and(|c| c.run.left_ms(500) == 0), "just missed: rings");
        assert!(s.came_back(1_000_000, 86_400_000, at(500)).countdown.is_none(), "yesterday's: gone");
    }
    #[test] fn the_service_rings_and_saves() {
        let store = Store::new(super::super::util::test_dir("timers"));
        let (bus, inbox) = crate::bus::channel();
        let timers = Timers::start(bus.clone(), store.clone());
        timers.countdown(Duration::from_millis(80), "x");
        timers.stopwatch(true);
        timers.set_alarm(Alarm { hour: 5, ..Default::default() });
        timers.remind("y", Now::real().wall + TimeDelta::days(1));
        std::thread::sleep(Duration::from_millis(400));
        let rings = inbox.drain().into_iter().filter(|e| matches!(e, Event::Data(Update::Rang(Ring::Countdown { .. })))).count();
        assert_eq!(rings, 1);
        timers.lap();
        assert!(timers.state().stopwatch.laps[0] >= 300);
        drop(timers);
        store.flush();
        let s = Timers::start(bus, store).state();
        assert!(s.countdown.is_none() && s.alarms[0].id == 1 && s.reminders.len() == 1 && s.stopwatch.since.is_some());
    }
}
