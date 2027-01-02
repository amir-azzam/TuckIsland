//! What happened since the last look that sends Tuck somewhere. The app says how things stand; only changes become reasons.
use super::life::{Energy, Event};
use chrono::{NaiveDateTime, TimeDelta, Timelike};

/// How things stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    pub music: bool, pub rain: bool, pub low: bool,
    /** ids of the tasks that are done; None: the list is not read yet */ pub done: Option<Vec<u64>>,
    pub now: NaiveDateTime, /** around today; empty when the widget is off */ pub prayers: Vec<NaiveDateTime>,
    pub quiet: bool, /** a full screen, a video, a call, a recording */ pub covered: bool,
    pub energy: Energy, /** seconds since he touched the PC */ pub idle: f64,
}
/// Still for this long, he may see a walk; longer than the second, nobody would.
const RESTS: std::ops::Range<f64> = 30.0..240.0;
/// Told of a prayer later than this (the PC slept), it stays unsaid.
const LATE: TimeDelta = TimeDelta::seconds(120);
const OFFER: TimeDelta = TimeDelta::seconds(20);
pub fn night(hour: u32) -> bool { !(5..23).contains(&hour) }

#[derive(Default)]
pub struct Reasons { last: Option<Stand>, /** the last time he could have gone for a walk */ offered: Option<NaiveDateTime> }
impl Reasons {
    pub fn look(&mut self, s: Stand) -> Vec<Event> {
        let mut out = vec![];
        let old = self.last.take();
        let was = |f: fn(&Stand) -> bool| old.as_ref().is_some_and(f);
        // the rules first, so that nothing sets out against them
        if old.as_ref().map(|o| o.energy) != Some(s.energy) { out.push(Event::Setting(s.energy)); }
        if was(|o| o.quiet) != s.quiet { out.push(Event::Dnd(s.quiet)); }
        if was(|o| o.covered) != s.covered { out.push(Event::Covered(s.covered)); }
        if was(|o| o.music) != s.music { out.push(Event::Music(s.music)); }
        if was(|o| o.rain) != s.rain { out.push(Event::Rain(s.rain)); }
        if was(|o| o.low) != s.low { out.push(Event::Low(s.low)); }
        let dark = night(s.now.hour());
        if old.as_ref().is_some_and(|o| night(o.now.hour())) != dark { out.push(Event::Night(dark)); }
        if let (Some(a), Some(b)) = (old.as_ref().and_then(|o| o.done.as_ref()), &s.done) && b.iter().any(|id| !a.contains(id)) { out.push(Event::Ticked); }
        if let Some(o) = &old && s.prayers.iter().any(|t| *t > o.now && *t <= s.now && s.now - *t < LATE) { out.push(Event::Prayer); }
        if RESTS.contains(&s.idle) && self.offered.is_none_or(|t| (s.now - t).abs() >= OFFER) { self.offered = Some(s.now); out.push(Event::Idle); }
        self.last = Some(s);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime { chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(h, m, s).unwrap() }
    fn day() -> Stand { Stand { now: at(12, 0, 0), done: Some(vec![1]), ..Default::default() } }
    fn says(r: &mut Reasons, s: Stand) -> Vec<String> { r.look(s).iter().map(|e| format!("{e:?}")).collect() }
    #[test] fn only_what_changed() {
        let mut r = Reasons::default();
        assert_eq!(says(&mut r, day()), ["Setting(Calm)"]);
        assert!(says(&mut r, day()).is_empty());
        assert_eq!(says(&mut r, Stand { music: true, low: true, ..day() }), ["Music(true)", "Low(true)"]);
        assert_eq!(says(&mut r, day()), ["Music(false)", "Low(false)"]);
    }
    #[test] fn a_tick_counts_a_list_just_read_or_a_tick_taken_back_does_not() {
        let mut r = Reasons::default();
        r.look(Stand { done: None, ..day() });
        assert!(says(&mut r, day()).is_empty());
        assert_eq!(says(&mut r, Stand { done: Some(vec![1, 2]), ..day() }), ["Ticked"]);
        assert!(says(&mut r, Stand { done: Some(vec![2]), ..day() }).is_empty());
    }
    #[test] fn prayer_once_and_not_after_a_sleep() {
        let prayers = vec![at(11, 57, 0), at(14, 46, 0), at(17, 5, 0)];
        let s = |now| Stand { now, prayers: prayers.clone(), ..day() };
        let mut r = Reasons::default();
        r.look(s(at(14, 45, 0)));
        assert_eq!(says(&mut r, s(at(14, 46, 0))), ["Prayer"]);
        assert!(says(&mut r, s(at(14, 47, 0))).is_empty());
        assert!(says(&mut r, s(at(17, 30, 0))).is_empty(), "the PC slept through it");
    }
    #[test] fn night_and_rests() {
        let mut r = Reasons::default();
        r.look(Stand { now: at(22, 59, 0), ..day() });
        assert_eq!(says(&mut r, Stand { now: at(23, 0, 0), ..day() }), ["Night(true)"]);
        assert_eq!(says(&mut r, Stand { now: at(23, 1, 0), idle: 31.0, ..day() }), ["Idle"]);
        assert!(says(&mut r, Stand { now: at(23, 9, 0), idle: 500.0, ..day() }).is_empty());
        assert!(night(23) && night(0) && night(4) && !night(5) && !night(22));
    }
}
