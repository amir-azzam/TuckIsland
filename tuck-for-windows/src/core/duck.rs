//! Music steps back for a voice note and comes back after it. Some messaging apps (ZapFast) do that themselves: we act
//! only when the music still plays a moment into the note, and give back only what we took.

/// How long the messaging app has to pause the music itself.
pub const WAIT: f64 = 0.7;
/// Notes often come one after the other: the music stays back a little longer.
pub const REST: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do { Pause, Resume }

#[derive(Clone, Debug, Default)]
pub struct Duck { since: Option<f64>, /** the player we paused */ held: Option<String>, /** when the last note ended */ ended: Option<f64>, acted: bool }

impl Duck {
    /// `playing`: the player that plays now. Seconds on a steady clock. The player to command, and how.
    pub fn step(&mut self, voice: bool, playing: Option<&str>, now: f64) -> Option<(Do, String)> {
        if !voice {
            self.since = None; self.acted = false;
            self.held.as_ref()?;
            // the user started something in the meantime: theirs stays
            if playing.is_some() { self.held = None; self.ended = None; return None; }
            if now - *self.ended.get_or_insert(now) < REST { return None; }
            self.ended = None;
            return self.held.take().map(|p| (Do::Resume, p));
        }
        self.ended = None;
        let since = *self.since.get_or_insert(now);
        if self.acted || now - since < WAIT { return None; }
        self.acted = true;   // once a note: music the user starts during it is meant
        // still ours from the note before
        let p = playing?.to_string();
        self.held = Some(p.clone());
        Some((Do::Pause, p))
    }
    /// When to look again although nothing happens.
    pub fn wake(&self) -> Option<f64> { self.since.filter(|_| !self.acted).map(|s| s + WAIT).or(self.ended.map(|e| e + REST)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn pauses_and_gives_back() {
        let mut d = Duck::default();
        assert_eq!(None, d.step(true, Some("yt"), 0.0));
        assert_eq!(Some(0.7), d.wake());
        assert_eq!(Some((Do::Pause, "yt".into())), d.step(true, Some("yt"), 0.8));
        assert_eq!(None, d.step(true, None, 5.0));
        assert_eq!(None, d.step(false, None, 9.0));
        assert_eq!(Some(11.5), d.wake());
        assert_eq!(Some((Do::Resume, "yt".into())), d.step(false, None, 11.6));
        assert_eq!(None, d.step(false, None, 12.0));
    }
    #[test] fn stays_back_between_two_notes() {
        let mut d = Duck::default();
        d.step(true, Some("yt"), 0.0); d.step(true, Some("yt"), 1.0);
        assert_eq!(None, d.step(false, None, 5.0));
        assert_eq!(None, d.step(true, None, 6.5));   // the next note
        assert_eq!(None, d.step(true, None, 7.5));
        assert_eq!(None, d.step(false, None, 9.0));
        assert_eq!(Some((Do::Resume, "yt".into())), d.step(false, None, 11.6));
    }
    #[test] fn leaves_it_to_an_app_that_does_it_itself() {
        let mut d = Duck::default();
        d.step(true, Some("yt"), 0.0); assert_eq!(None, d.step(true, None, 0.8));
        assert_eq!(None, d.step(false, None, 5.0));
    }
    #[test] fn what_the_user_starts_is_theirs() {
        let mut d = Duck::default();
        d.step(true, Some("yt"), 0.0); d.step(true, Some("yt"), 1.0);
        assert_eq!(None, d.step(true, Some("yt"), 3.0));   // started again during the note
        assert_eq!(None, d.step(false, Some("yt"), 9.0));
    }
}
