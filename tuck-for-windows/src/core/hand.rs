//! What the mouse does with him, without Windows: a click, picking him up, letting go. And where his body is, so that
//! everything beside it (notes, rain, the air between his legs) lets the mouse through to what is below.
use super::{life::Event, tuck::Act};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch { Down(f32, f32), Move(f32, f32), Up(f32, f32), /** taken away with the button down: Alt+Tab, a lock screen */ Lost }

/// A hand that trembles this far (pixels at 100 %) still clicks.
const TREMBLE: f32 = 6.0;

#[derive(Debug, Default)]
pub struct Hand { from: Option<(f32, f32)>, carries: bool }
impl Hand {
    pub fn carries(&self) -> bool { self.carries }
    pub fn holds(&self) -> bool { self.from.is_some() }
    /// `scale`: of the screen under the mouse.
    pub fn does(&mut self, t: Touch, scale: f32) -> Option<Event> {
        match t {
            Touch::Down(x, y) => { *self = Self { from: Some((x, y)), carries: false }; None }
            Touch::Move(x, y) => {
                let (fx, fy) = self.from?;
                if self.carries { return Some(Event::Drag(x, y)); }
                self.carries = (x - fx).hypot(y - fy) > TREMBLE * scale;
                self.carries.then_some(Event::Grab(x, y))
            }
            Touch::Up(..) => { let was = std::mem::take(self); was.from.map(|_| if was.carries { Event::Drop } else { Event::Click }) }
            Touch::Lost => { let was = std::mem::take(self); was.carries.then_some(Event::Drop) }
        }
    }
}

/// Is a point on him? `dx`, `dy`: from his feet, in stage units.
pub fn on_body(act: Act, dx: f64, dy: f64) -> bool {
    let round = |cx: f64, cy: f64, rx: f64, ry: f64| ((dx - cx) / rx).powi(2) + ((dy - cy) / ry).powi(2) <= 1.0;
    match act {
        Act::Sleep => round(0.0, -8.5, 17.0, 10.0),
        // his legs hang down: they are thin, but nobody aims between them
        Act::Sit | Act::Tired | Act::Calm => round(0.0, -9.5, 11.5, 13.0) || dx.abs() < 7.0 && (0.0..6.0).contains(&dy),
        _ => round(0.0, -9.5, 12.5, 13.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Touch::*;
    fn all(t: &[Touch]) -> Vec<String> { let mut h = Hand::default(); t.iter().filter_map(|t| h.does(*t, 1.0)).map(|e| format!("{e:?}")).collect() }
    #[test] fn a_click_even_with_a_trembling_hand() { assert_eq!(all(&[Down(10.0, 10.0), Move(13.0, 12.0), Up(13.0, 12.0)]), ["Click"]); }
    #[test] fn picks_up_carries_and_lets_go() {
        assert_eq!(all(&[Down(10.0, 10.0), Move(18.0, 10.0), Move(90.0, 40.0), Move(91.0, 40.0), Up(91.0, 40.0)]), ["Grab(18.0, 10.0)", "Drag(90.0, 40.0)", "Drag(91.0, 40.0)", "Drop"]);
        // back to where it began is still a carry
        assert_eq!(all(&[Down(0.0, 0.0), Move(50.0, 0.0), Move(0.0, 0.0), Up(0.0, 0.0)]).last().unwrap(), "Drop");
    }
    #[test] fn taken_away_he_falls_and_a_mere_press_is_forgotten() {
        assert_eq!(all(&[Down(0.0, 0.0), Move(50.0, 0.0), Lost, Up(50.0, 0.0), Move(60.0, 0.0)]), ["Grab(50.0, 0.0)", "Drop"]);
        assert!(all(&[Down(0.0, 0.0), Lost, Up(0.0, 0.0)]).is_empty() && all(&[Move(5.0, 5.0), Up(0.0, 0.0)]).is_empty());
    }
    #[test] fn a_large_screen_needs_a_longer_pull() { let mut h = Hand::default(); h.does(Down(0.0, 0.0), 2.0); assert!(h.does(Move(9.0, 0.0), 2.0).is_none() && h.does(Move(13.0, 0.0), 2.0).is_some()); }
    #[test] fn only_his_body_takes_the_mouse() {
        assert!(on_body(Act::Stand, 0.0, -8.0) && on_body(Act::Stand, 8.0, -14.0) && on_body(Act::Sit, 3.0, 4.0) && on_body(Act::Sleep, -12.0, -8.0));
        for (x, y) in [(14.0, -9.0), (0.0, -25.0), (0.0, 7.0), (-20.0, -20.0), (16.0, -20.0)] { assert!(!on_body(Act::Rain, x, y), "{x} {y}"); }
    }
}
