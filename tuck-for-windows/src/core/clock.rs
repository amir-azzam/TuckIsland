//! The playing position between Windows' rare reports. Ported from Atoll (MIT), see THIRD-PARTY-NOTICES.md.

/// Times in seconds. `now` is any steadily rising clock.
#[derive(Clone, Debug, Default)]
pub struct PlaybackClock { key: String, playing: bool, base: f64, at: f64, hold_until: f64 }

impl PlaybackClock {
    pub fn position(&self, now: f64) -> f64 { if self.playing { self.base + now - self.at } else { self.base } }
    pub fn report(&mut self, track: &str, reported: f64, playing: bool, now: f64) {
        let agrees = (reported - self.position(now)).abs() <= 0.3;
        if now < self.hold_until && track == self.key {
            if agrees { self.hold_until = 0.0 } else {
                // the old position, but pausing or playing is news
                if playing != self.playing { self.base = self.position(now); self.at = now; self.playing = playing; }
                return;
            }
        }
        if track != self.key || playing != self.playing || !agrees {
            *self = Self { key: track.into(), playing, base: reported, at: now, hold_until: self.hold_until };
        }
    }
    /// The user moved the position: for up to 2 s the player's old position is ignored.
    pub fn seeked(&mut self, to: f64, now: f64) { self.base = to; self.at = now; self.hold_until = now + 2.0; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn runs_between_reports_and_ignores_small_differences() {
        let mut c = PlaybackClock::default();
        c.report("a", 10.0, true, 100.0);
        assert_eq!(15.0, c.position(105.0));
        c.report("a", 15.2, true, 105.0); assert_eq!(15.0, c.position(105.0));
        c.report("a", 20.0, true, 105.0); assert_eq!(20.0, c.position(105.0));
    }
    #[test] fn pause_freezes_and_new_track_restarts() {
        let mut c = PlaybackClock::default();
        c.report("a", 10.0, true, 0.0);
        c.report("a", 12.0, false, 2.0); assert_eq!(12.0, c.position(50.0));
        c.report("b", 0.0, true, 60.0); assert_eq!(1.0, c.position(61.0));
    }
    #[test] fn pause_right_after_a_seek_counts() {
        let mut c = PlaybackClock::default();
        c.report("a", 10.0, true, 0.0);
        c.seeked(60.0, 1.0);
        c.report("a", 11.0, false, 2.0);
        assert_eq!(61.0, c.position(30.0));
    }
    #[test] fn seek_is_not_undone_by_the_old_position() {
        let mut c = PlaybackClock::default();
        c.report("a", 10.0, true, 0.0);
        c.seeked(60.0, 1.0);
        c.report("a", 11.5, true, 1.5); assert_eq!(60.5, c.position(1.5));
        c.report("a", 14.0, true, 4.0); assert_eq!(14.0, c.position(4.0));
    }
}
