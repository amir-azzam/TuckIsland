//! Tuck in his slot: his life (`core::tuck`) and his looks (`art`), put on the island at the right place and size.
pub mod art;
use super::{gfx::{Gfx, Rect}, paint::Pen, slot::{Character, Look}};
use crate::core::{mood::Mood, tuck::{mix, smooth, Tuck, CHAIR_AWAY, HOME, K, STAGE}};

/// How much of the stage he needs, from its right end: himself, and with chair and lamp.
const ALONE: f32 = 45.0;
const READING: f32 = 56.0;

#[derive(Default)]
pub struct Gnome { tuck: Tuck, seen: Option<(Mood, f64)> }

impl Gnome {
    fn since(&self, l: Look) -> f64 { match self.seen { Some((m, age)) if m == l.mood && l.age >= age => l.age - age, Some(_) => l.age.min(1.0 / 30.0), None => 0.0 } }
}
fn eyes(l: Look) -> (f64, f64) { (l.look.0 as f64, l.look.1 as f64) }

impl Character for Gnome {
    fn width(&self, m: Mood) -> f32 { (if m == Mood::Read { READING } else { ALONE }) * 36.0 / STAGE.1 as f32 }
    fn moves(&self, l: Look) -> bool { self.seen.is_none_or(|s| s.0 != l.mood) || self.tuck.moves(eyes(l)) }
    fn next(&self, l: Look) -> Option<f64> { if self.seen.is_none_or(|s| s.0 != l.mood) { Some(0.0) } else { self.tuck.next(eyes(l)).map(|t| (t - self.since(l)).max(0.0)) } }
    fn settle(&mut self, m: Mood) {
        self.tuck.follow(m);
        for _ in 0..(super::slot::SETTLED * 30.0) as usize { self.tuck.advance(1.0 / 30.0, 0.0, (0.0, 0.0)); }
        self.seen = Some((m, super::slot::SETTLED));
    }
    fn outside(&self) -> bool { self.tuck.outside() }
    fn draw(&mut self, g: &Gfx, r: Rect, l: Look) {
        self.tuck.follow(l.mood);
        self.tuck.sit(l.seated.map(f64::from));
        self.tuck.advance(self.since(l), l.beat as f64, eyes(l));
        self.seen = Some((l.mood, l.age));
        // room for all of him: his place is the right end of the stage. In a narrow one (the island on a side of the
        // screen) he stands in the middle, and shrinks while the chair is there.
        let k = r.h as f64 / STAGE.1;
        let (k, x) = if r.w >= ALONE * k as f32 - 0.5 { (k, r.right() as f64 - STAGE.0 * k) } else {
            let with_chair = smooth(1.0 - self.tuck.v(K::chair) / CHAIR_AWAY, 0.3, 1.0);
            let k = mix(k, k.min(r.w as f64 / 50.0), with_chair);
            (k, r.cx() as f64 - mix(HOME, 119.5, with_chair) * k)
        };
        let y = r.bottom() as f64 - STAGE.1 * k;
        let mut p = Pen::new(g);
        p.translate(x, y); p.scale(k, k);
        let o = l.pill;
        art::paint(&mut p, &self.tuck, [(o.x as f64 - x) / k, (o.y as f64 - y) / k, o.w as f64 / k, o.h as f64 / k], (l.free as f64 - x) / k);
    }
}
