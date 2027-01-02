//! Is a messaging app playing a voice note? Decided from looks at its sound level, a few a second.

/// So much sound in all makes a voice note: a notification's "ding" is shorter.
pub const START: f64 = 0.25;
/// So long without any ends it: people pause between words.
pub const END: f64 = 1.2;
/// A meter below this (-54 dB) is silence.
pub const HEARD: f32 = 0.002;
/// Before it counts as a voice note, a gap longer than this starts the sum again: two dings are not one note.
const GAP: f64 = 0.5;
/// One look answers for at most this long, however late the next comes.
const LOOK: f64 = 0.15;

/// The exe names of messaging apps, as `audio` spells them.
pub fn is_messenger(exe: &str) -> bool {
    const APPS: [&str; 14] = ["zapfast.exe", "whatsapp.exe", "whatsapp.root.exe", "telegram.exe", "ayugram.exe", "64gram.exe", "unigram.exe", "signal.exe",
        "signal-desktop.exe", "messenger.exe", "viber.exe", "line.exe", "beeper.exe", "wechat.exe"];
    APPS.contains(&exe)
}

/// One app's sound. Times are seconds of any rising clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gate { sum: f64, looked: f64, /** when sound was last heard */ heard: Option<f64>, on: bool }

impl Gate {
    /// One look. `call`: the app also uses the microphone, so whatever sounds is no voice note.
    pub fn look(&mut self, sound: bool, call: bool, now: f64) -> bool {
        if call { *self = Self::default(); return false }
        let silent = self.heard.map_or(f64::INFINITY, |h| now - h);
        if self.on { if !sound && silent >= END - 1e-6 { *self = Self::default(); } }
        else if silent > GAP { self.sum = 0.0; }
        // the time since the last look counts when both heard something
        else if sound && self.heard == Some(self.looked) { self.sum += (now - self.looked).clamp(0.0, LOOK); }
        if sound { self.heard = Some(now); }
        self.on |= self.sum >= START;
        self.looked = now;
        self.on
    }
    pub fn on(&self) -> bool { self.on }
    /// Nothing heard lately and nothing to end: no need to look again until its stream opens.
    pub fn at_rest(&self, now: f64) -> bool { !self.on && self.heard.is_none_or(|h| now - h > GAP) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Looks ten times a second; '#' is sound, '.' silence. Gives the look at which it went on and off.
    fn play(s: &str) -> Vec<(usize, bool)> {
        let (mut g, mut was, mut out) = (Gate::default(), false, vec![]);
        for (i, c) in s.chars().enumerate() { let on = g.look(c == '#', false, 100.0 + i as f64 * 0.1); if on != was { out.push((i, on)); was = on; } }
        out
    }
    #[test] fn a_voice_note_starts_and_ends() { assert_eq!(vec![(5, true), (21, false)], play("..########...............")); }
    #[test] fn a_ding_is_not_one() {
        assert!(play("..##.......").is_empty() && play("###.........###.........###").is_empty());
        assert!(play("#.#.#.#.#.#.#").is_empty(), "single looks add up to nothing");
    }
    #[test] fn a_pause_between_words_does_not_end_it() {
        assert_eq!(vec![(3, true)], play("######...........######...........###"));
        assert_eq!(vec![(3, true), (17, false), (25, true)], play("######................######"));
    }
    #[test] fn a_syllable_apart_still_starts() { assert_eq!(vec![(6, true)], play("##..#####")); }
    #[test] fn a_call_never_is_and_ends_one() {
        let mut g = Gate::default();
        for i in 0..20 { assert!(!g.look(true, true, i as f64 * 0.1)); }
        for i in 20..30 { g.look(true, false, i as f64 * 0.1); }
        assert!(g.on() && !g.look(true, true, 3.0) && g.at_rest(3.0));
    }
    #[test] fn late_looks_do_not_invent_sound() { let mut g = Gate::default(); assert!(!g.look(true, false, 0.0) && !g.look(true, false, 0.45)); }
    #[test] fn rest() {
        let mut g = Gate::default();
        assert!(g.at_rest(5.0));
        g.look(true, false, 5.0);
        assert!(!g.at_rest(5.3) && g.at_rest(5.6));
    }
    #[test] fn the_apps() { assert!(is_messenger("zapfast.exe") && is_messenger("whatsapp.root.exe") && !is_messenger("chrome.exe") && !is_messenger("spotify.exe")); }
}
