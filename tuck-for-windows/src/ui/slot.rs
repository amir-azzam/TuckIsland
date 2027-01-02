//! TUCK'S SLOT. Whoever draws Tuck implements `Character` and returns it from `character()`. Everything it needs to
//! know arrives in `Look`; nothing else in the app has to change.
use super::gfx::*;
use crate::core::mood::Mood;

#[derive(Clone, Copy, Debug)]
pub struct Look { pub mood: Mood, /** seconds in this mood */ pub age: f64, /** bass hit 0..1 while music plays */ pub beat: f32, /** where the mouse is from the character, -1..1 */ pub look: (f32, f32), /** the island's outline now */ pub pill: Rect, /** the pill is free from here to it */ pub free: f32, /** on an edge: he sits there, so far below it (his feet's floor, of 28 for all of him), his hands on it */ pub seated: Option<f32> }

pub trait Character {
    /// Draw inside `r` (it stands on the bottom edge), and in the free part of the pill beside it. While `outside`, it may
    /// hang below by up to `r.h * 1.5`.
    fn draw(&mut self, g: &Gfx, r: Rect, l: Look);
    /// Does it move by itself right now (frames wanted), or is one picture enough?
    fn moves(&self, l: Look) -> bool;
    /// Seconds until it wants the next picture; `None`: not before something happens. A resting character blinks this way.
    fn next(&self, l: Look) -> Option<f64> { self.moves(l).then_some(1.0 / 30.0) }
    /// As if it had been in this mood for `SETTLED` seconds: no coming and going to be seen.
    fn settle(&mut self, _: Mood) {}
    /// How wide it wants to stand, in DIPs, in a pill 36 high.
    fn width(&self, _: Mood) -> f32 { 38.0 }
    /// Part of it is below the pill: do not clip.
    fn outside(&self) -> bool { false }
}

pub const SETTLED: f64 = 8.0;

pub fn character() -> Box<dyn Character> { Box::new(super::tuck::Gnome::default()) }
