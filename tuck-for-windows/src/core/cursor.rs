//! When the island steps aside for a cursor that is only passing by. Ported from Atoll (MIT), see THIRD-PARTY-NOTICES.md.

#[derive(Clone, Copy, Debug)]
pub struct Look { pub ms: u64, pub x: f64, pub y: f64, pub inside: bool, pub at_top: bool, pub window_under: bool, pub game: bool }

#[derive(Clone, Debug, Default)]
pub struct CursorYield { trail: Vec<(u64, f64, f64)>, was_inside: bool, still_since: u64, still_at: (f64, f64), yielding: bool }

impl CursorYield {
    pub fn yielding(&self) -> bool { self.yielding }
    pub fn reset(&mut self) { *self = Self::default(); }
    pub fn step(&mut self, l: Look) -> bool {
        self.trail.push((l.ms, l.x, l.y));
        while self.trail.len() > 2 && l.ms - self.trail[0].0 > 120 { self.trail.remove(0); }
        let entered = l.inside && !self.was_inside;
        self.was_inside = l.inside;
        if !l.inside || !l.window_under { self.yielding = false; }
        else if !self.yielding {
            if l.game || entered && self.speed() >= 1200.0 { self.yielding = true; self.still_since = l.ms; self.still_at = (l.x, l.y); }
        } else if !l.game {
            if l.at_top { self.yielding = false; }
            else if (l.x - self.still_at.0).hypot(l.y - self.still_at.1) > 5.0 { self.still_at = (l.x, l.y); self.still_since = l.ms; }
            else if l.ms - self.still_since >= 350 { self.yielding = false; }
        }
        self.yielding
    }
    /// Pixels a second at `ms`; a mouse that sends nothing has stopped.
    pub fn pace(&self, ms: u64) -> f64 { if self.trail.last().is_none_or(|l| ms.saturating_sub(l.0) > 60) { 0.0 } else { self.speed() } }
    fn speed(&self) -> f64 {
        let last = *self.trail.last().unwrap();
        let first = self.trail.iter().rev().skip(1).find(|p| last.0 - p.0 >= 60).copied().unwrap_or(self.trail[0]);
        let dt = last.0 - first.0;
        if dt == 0 { 0.0 } else { (last.1 - first.1).hypot(last.2 - first.2) * 1000.0 / dt as f64 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(ms: u64, y: f64, inside: bool) -> Look { Look { ms, x: 0.0, y, inside, at_top: false, window_under: true, game: false } }
    #[test] fn fast_pass_yields_then_rest_brings_it_back() {
        let mut c = CursorYield::default();
        for i in 0..5 { assert!(!c.step(at(i * 16, 400.0 - i as f64 * 40.0, false))); }
        assert!(c.step(at(80, 40.0, true)));
        assert!(c.step(at(300, 40.0, true)));
        assert!(!c.step(at(440, 40.0, true)));
    }
    #[test] fn a_mouse_at_rest_has_no_pace() {
        let mut c = CursorYield::default();
        for i in 0..8 { c.step(at(i * 16, 60.0 - i as f64 * 12.0, false)); }
        assert!(c.pace(112) > 600.0 && c.pace(112 + 61) == 0.0);
    }
    #[test] fn slow_approach_never_yields() {
        let mut c = CursorYield::default();
        for i in 0..20 { assert!(!c.step(at(i * 16, 60.0 - i as f64, i > 10))); }
    }
    #[test] fn game_yields_until_the_cursor_leaves() {
        let mut c = CursorYield::default();
        assert!(c.step(Look { game: true, ..at(0, 10.0, true) }));
        assert!(c.step(Look { game: true, ..at(5000, 10.0, true) }));
        assert!(!c.step(Look { game: true, ..at(5016, 200.0, false) }));
    }
    #[test] fn over_the_bare_desktop_nothing_is_in_the_way() {
        let mut c = CursorYield::default();
        c.step(at(0, 400.0, false));
        assert!(!c.step(Look { window_under: false, ..at(60, 20.0, true) }));
    }
}
