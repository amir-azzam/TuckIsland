//! What Tuck feels like doing, from what is going on. No drawing and no Windows here: the same moods drive the
//! placeholder now and Tuck later.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mood { #[default] Awake, /** knocks on the glass: nobody touched anything for a while */ Knock, /** hangs down to see what you work on */ Peek, /** music */ Dance, /** a video plays: chair, lamp, book */ Read, /** you stepped away */ Nap }

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals { /** seconds since the last key or mouse move */ pub idle: f64, pub music: bool, pub video: bool, /** the island is folded and free */ pub free: bool }

pub const KNOCK_AFTER: f64 = 60.0;
pub const NAP_AFTER: f64 = 180.0;
/// With music on, somebody may be listening from the sofa for a while; after this he dances to an empty room.
pub const AWAY_AFTER: f64 = 600.0;
/// As long as he takes for it (`core::tuck`).
const KNOCK_FOR: f64 = 6.8;
const PEEK_EVERY: f64 = 600.0;
const PEEK_FOR: f64 = 9.2;

#[derive(Clone, Debug, Default)]
pub struct Moods { mood: Mood, since: f64, last_peek: f64, knocked: bool }

impl Moods {
    pub fn mood(&self) -> Mood { self.mood }
    /// Seconds in this mood.
    pub fn age(&self, now: f64) -> f64 { now - self.since }
    /// `now`: seconds on a steady clock. True when the mood changed.
    pub fn step(&mut self, s: Signals, now: f64) -> bool {
        if s.idle < KNOCK_AFTER { self.knocked = false; }
        let next = if s.video { Mood::Read }
            else if s.music && s.idle < AWAY_AFTER { Mood::Dance }
            else if s.idle >= NAP_AFTER { Mood::Nap }
            else if self.mood == Mood::Knock && self.age(now) < KNOCK_FOR && s.idle >= KNOCK_AFTER { Mood::Knock }
            else if s.idle >= KNOCK_AFTER && !self.knocked && s.free { self.knocked = true; Mood::Knock }
            else if self.mood == Mood::Peek && self.age(now) < PEEK_FOR && s.free { Mood::Peek }
            else if s.free && s.idle < 5.0 && now - self.last_peek >= PEEK_EVERY { self.last_peek = now; Mood::Peek }
            else { Mood::Awake };
        if next == self.mood { return false; }
        self.mood = next; self.since = now; true
    }
    /// Seconds until something could change by time alone (the caller sleeps until then).
    pub fn next_look(&self, s: Signals, now: f64) -> f64 {
        let t = match self.mood {
            Mood::Knock => KNOCK_FOR - self.age(now), Mood::Peek => PEEK_FOR - self.age(now), Mood::Nap => 1.0,
            _ => [KNOCK_AFTER - s.idle, NAP_AFTER - s.idle, AWAY_AFTER - s.idle, PEEK_EVERY - (now - self.last_peek)].into_iter().filter(|t| *t > 0.0).fold(60.0, f64::min),
        };
        t.max(0.05)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FREE: Signals = Signals { idle: 0.0, music: false, video: false, free: true };
    #[test] fn knocks_once_then_naps_then_wakes() {
        let mut m = Moods::default();
        m.step(Signals { idle: 61.0, ..FREE }, 61.0); assert_eq!(Mood::Knock, m.mood());
        m.step(Signals { idle: 68.0, ..FREE }, 68.0); assert_eq!(Mood::Awake, m.mood());
        m.step(Signals { idle: 100.0, ..FREE }, 100.0); assert_eq!(Mood::Awake, m.mood());
        m.step(Signals { idle: 181.0, ..FREE }, 181.0); assert_eq!(Mood::Nap, m.mood());
        m.step(FREE, 182.0); assert_eq!(Mood::Awake, m.mood());
    }
    #[test] fn video_beats_music_and_both_beat_sleep() {
        let mut m = Moods::default();
        m.step(Signals { idle: 400.0, music: true, ..FREE }, 1.0); assert_eq!(Mood::Dance, m.mood());
        m.step(Signals { idle: 999.0, music: true, video: true, ..FREE }, 2.0); assert_eq!(Mood::Read, m.mood());
    }
    #[test] fn does_not_dance_to_an_empty_room() {
        let mut m = Moods::default();
        let playing = |idle| Signals { idle, music: true, ..FREE };
        m.step(playing(0.0), 1.0); assert_eq!(Mood::Dance, m.mood());
        assert!((m.next_look(playing(595.0), 100.0) - 5.0).abs() < 0.01);
        m.step(playing(601.0), 602.0); assert_eq!(Mood::Nap, m.mood());
        m.step(playing(0.0), 700.0); assert_eq!(Mood::Dance, m.mood());
    }
    #[test] fn peeks_now_and_then_and_never_while_in_use() {
        let mut m = Moods::default();
        m.step(Signals { free: false, ..FREE }, 700.0); assert_eq!(Mood::Awake, m.mood());
        m.step(FREE, 701.0); assert_eq!(Mood::Peek, m.mood());
        m.step(FREE, 711.0); assert_eq!(Mood::Awake, m.mood());
        m.step(FREE, 900.0); assert_eq!(Mood::Awake, m.mood());
    }
}
