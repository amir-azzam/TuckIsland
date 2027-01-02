//! His body out on the desktop: every pose, in stage units from his feet (x right, y down, he is about 22 high).
//! `core::life` says where he is and what he does; the springs of `tuck` carry him from one pose to the next, so any
//! of them can follow any other.
use super::*;

/// What `core::life` knows and the pose needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub act: Act,
    /** -1 left, 1 right */ pub face: f64,
    /** the way walked so far, stage units */ pub travel: f64,
    /** stage units a second */ pub v: (f64, f64),
    /** he swings from what holds him, radians */ pub angle: f64,
    /** how far into a grip or a somersault, 0..1 */ pub k: f64,
    /** what his hands hold on to, from his feet */ pub hold: [Option<(f64, f64)>; 2],
    /** how far he came since the last picture, stage units: his hat stays behind */ pub moved: (f64, f64),
}
impl Default for Body { fn default() -> Self { Self { act: Act::None, face: 1.0, travel: 0.0, v: (0.0, 0.0), angle: 0.0, k: 0.0, hold: [None; 2], moved: (0.0, 0.0) } } }

/// One step of his, walking and running.
const STEP_WALK: f64 = 7.0;
const STEP_RUN: f64 = 13.0;
/// Where he is held when he swings: his hands on an edge, or his hat between two fingers.
const HANDS_UP: f64 = 16.6;
const SCRUFF: f64 = 18.0;

impl Tuck {
    /// Out on the desktop, for one picture. `advance` follows.
    pub fn go(&mut self, b: &Body) {
        let was = self.act;
        self.body = *b;
        if b.face != 0.0 { self.face = b.face.signum(); }
        if b.act == was { return; }
        (self.act, self.t, self.fresh, self.clip, self.mood, self.still_until) = (b.act, 0.0, true, Clip::Rest, Some(Mood::Awake), 0.0);
        self.fx.retain(|e| matches!(e.kind, Kind::Tune | Kind::Zz | Kind::Puff | Kind::Bit));
        self.blink_at = self.clock + 2.6;
        match b.act {
            Act::Land => { self.bump(s, -3.5); self.dust(6); }
            Act::Dizzy => { self.bump(s, -12.0); self.dust(8); }
            Act::Poke => self.bump(s, -6.0),
            _ => {}
        }
        // a somersault ends where it began
        if was == Act::Leap || was == Act::Fall { let c = &mut self.channels[rot as usize]; if c.v.abs() > PI { c.v -= TAU * c.v.signum(); } }
    }
    pub fn acting(&self) -> Act { self.act }
    /// A place on the stage in his own coordinates: `at` the other way round.
    pub fn local(&self, px: f64, py: f64) -> (f64, f64) {
        let (big, squash) = (self.v(lean), self.v(s));
        let (dx, dy) = (px - HOME - self.v(x), py - (FLOOR + self.v(y) - 8.0));
        let (sn, c) = self.v(rot).sin_cos();
        let (dx, dy) = (dx * c + dy * sn, -dx * sn + dy * c - 8.0);
        let (sn, c) = self.v(tilt).sin_cos();
        ((dx * c + dy * sn) * squash.powf(0.75) / big, (-dx * sn + dy * c) / (squash * big))
    }

    /// He moves by himself, whatever the springs do.
    pub(super) fn busy(&self) -> bool {
        let t = self.t;
        match self.act {
            Act::None => false,
            Act::Stand => false,
            Act::Crouch | Act::Land => t < 0.3,
            Act::Sit => t < 5.0,
            Act::Tired => t < 6.5, Act::Calm => t < 4.0, Act::Sleep => t < 14.4, Act::Point => t < 5.0, Act::Lean | Act::Peek => t < 4.0, Act::Poke => t < 1.0, Act::Dizzy => t < 1.7,
            _ => true,
        }
    }
    pub(super) fn blinks_here(&self) -> bool { matches!(self.act, Act::Sit | Act::Stand | Act::Point | Act::Lean | Act::Peek) }

    fn dust(&mut self, n: usize) { for i in 0..n { let side = if i % 2 == 0 { -1.0 } else { 1.0 }; self.emit(Kind::Puff, HOME + side * (4.0 + (i / 2) as f64 * 1.6), FLOOR - 0.6, 0.38 + 0.05 * (i % 3) as f64, i); } }
    /// The hat stays where it was while he moves on.
    pub(super) fn trail(&mut self, dt: f64) {
        // the picture's way, spread over its steps; not more than a tail can take
        let share = (dt * 60.0).min(1.0);
        let (way_x, way_y) = (self.body.moved.0 * share, self.body.moved.1 * share);
        for b in &mut self.hat { b.x -= way_x; b.px -= way_x; b.y -= way_y; b.py -= way_y; }
        for e in &mut self.fx { if matches!(e.kind, Kind::Tune | Kind::Zz | Kind::Puff | Kind::Bit) { e.x -= way_x; e.y -= way_y; } }
    }
    /// The tail of his hat falls beside his face or behind it, never across.
    pub(super) fn off_his_face(&mut self) {
        for i in 0..3 {
            let (px, py) = self.local(self.hat[i].x, self.hat[i].y);
            let (side, top) = (10.6 - i as f64 * 0.3, -16.2 + i as f64 * 0.5);
            if py <= top || px.abs() >= side || py > 2.0 { continue; }
            let (nx, ny) = if py - top < side - px.abs() { (px, top) } else { (side * if px < 0.0 { -1.0 } else { 1.0 }, py) };
            (self.hat[i].x, self.hat[i].y) = self.at(nx, ny);
        }
    }
    /// Hands and feet go to what they hold, quickly but not at once.
    pub(super) fn reach_out(&mut self, dt: f64) {
        let quick = 1.0 - (-55.0 * dt).exp();
        let out = self.act != Act::None;
        for i in 0..2 {
            let h = self.body.hold[i].filter(|_| out);
            let hand = &mut self.hands[i];
            if let Some((hx, hy)) = h { if hand.2 < 0.02 { (hand.0, hand.1) = (hx, hy); } hand.0 += (hx - hand.0) * quick; hand.1 += (hy - hand.1) * quick; }
            hand.2 += (if h.is_some() { 1.0 } else { 0.0 } - hand.2) * (quick * 0.45);
        }
        let f = self.face;
        let steps = match self.act {
            Act::Walk => Some(self.steps(STEP_WALK, 0.5, 2.7, f)),
            Act::Run => Some(self.steps(STEP_RUN, 0.36, 5.2, f)),
            // feet against the side
            Act::Wall => { let u = smooth(self.body.k, 0.35, 1.0); Some([(f * 6.6, 1.0 + 3.0 * u - 2.0), (f * 5.0, 3.4 - 2.4 * u)]) }
            Act::Slide => Some([(f * 7.0, 2.2), (f * 6.2, -1.8)]),
            _ => None,
        };
        for i in 0..2 {
            let foot = &mut self.feet[i];
            if let Some(w) = steps { if foot.2 < 0.02 { (foot.0, foot.1) = w[i]; } foot.0 += (w[i].0 - foot.0) * quick; foot.1 += (w[i].1 - foot.1) * quick; }
            foot.2 += (if steps.is_some() { 1.0 } else { 0.0 } - foot.2) * (quick * 0.35);
        }
    }
    /// Where both feet are after `travel`: on the ground they stay in place, in the air they swing past.
    fn steps(&self, step: f64, ground: f64, lift: f64, f: f64) -> [(f64, f64); 2] {
        let cycle = step * 2.0;
        std::array::from_fn(|i| {
            let u = (self.body.travel / cycle + i as f64 * 0.5).rem_euclid(1.0);
            let half = ground * cycle / 2.0;
            let (along, up) = if u < ground { (half - u * cycle, 0.0) } else { let w = (u - ground) / (1.0 - ground); (mix(-half, half, smooth(w, 0.0, 1.0)), (PI * w).sin() * lift) };
            let hip = if i == 0 { -1.3 } else { 1.3 };
            (hip + f * along, -0.7 - up)
        })
    }
    /// He swings by `a` around a point so far above his feet. The point stays where it is.
    fn swing(&mut self, a: f64, up: f64) { self.set_at(9.0, 1.0, &[(tilt, a), (x, -up * a.sin()), (y, up * a.cos() - up)]); }
    fn shut(&mut self) { self.set(&[(eL, 0.0), (eR, 0.0), (cL, 1.0), (cR, 1.0)]); }
    fn wide(&mut self, how: f64) { self.set(&[(eL, how), (eR, how)]); }

    pub(super) fn pose(&mut self, t: f64) {
        let f = self.face;
        let b = self.body;
        match self.act {
            Act::None => {}
            Act::Stand => { self.set(&[(s, 1.0), (mc, 0.8), (blush, 0.45), (gx, f * 0.15)]); }
            Act::Crouch => { self.set_at(9.0, 0.75, &[(s, 0.77), (tilt, 0.05 * f), (side_on, 0.4 * f), (gx, f * 0.7), (gy, 0.1), (lx, -10.6), (ly, -1.6), (rx, 10.6), (ry, -1.6), (bL, 0.5), (bR, 0.5), (mc, 0.7)]); self.wide(1.1); }
            Act::Leap | Act::Fall => self.fly(t),
            Act::Land => { let up = t > 0.11; self.set_at(8.0, 0.55, &[(s, if up { 1.03 } else { 0.78 }), (side_on, 0.15 * f), (lx, -12.0), (ly, if up { -5.0 } else { -2.0 }), (rx, 12.0), (ry, if up { -5.0 } else { -2.0 }), (mc, 1.1), (mw, 1.1), (blush, 0.8)]); if !up { self.shut(); } }
            Act::Sit => {
                let fade = 1.0 - smooth(t, 3.0, 5.0);
                self.kick = (t * 4.2).sin() * 1.7 * fade * smooth(t, 0.2, 0.8);
                self.set_at(4.0, 0.8, &[(s, 0.94), (legs, 1.7), (lx, -10.2), (ly, -0.4), (rx, 10.2), (ry, -0.4), (mc, 0.95), (blush, 0.55), (gy, 0.1), (gx, 0.3 * f), (tilt, 0.035 * (t * 2.1).sin() * fade)]);
            }
            Act::Walk => {
                let a = (b.travel / STEP_WALK * PI).sin();
                let bob = (b.travel / STEP_WALK * TAU).cos();
                self.set_at(9.0, 0.8, &[(side_on, 0.62 * f), (tilt, 0.07 * f + 0.045 * a), (y, -0.5 - 0.5 * bob), (s, 1.0 + 0.025 * bob), (lx, -8.4 - f * 3.0 * a), (ly, -2.4), (rx, 8.4 + f * 3.0 * a), (ry, -2.4), (mc, 0.95), (blush, 0.5), (gx, 0.2 * f)]);
            }
            Act::Run => {
                let a = (b.travel / STEP_RUN * PI).sin();
                let hop = (b.travel / STEP_RUN * PI + 0.5).sin().abs();
                self.set_at(12.0, 0.8, &[(side_on, 0.72 * f), (tilt, 0.24 * f), (y, -0.4 - 2.4 * hop), (s, 0.95 + 0.1 * hop), (lx, -7.6 - f * 4.6 * a), (ly, -4.6 - 2.0 * a), (rx, 7.6 + f * 4.6 * a), (ry, -4.6 + 2.0 * a), (mo, 0.4), (mw, 0.9), (mc, 1.0), (blush, 0.8), (gx, 0.2 * f), (bL, -0.4), (bR, -0.4)]);
                self.wide(1.12);
                self.to(hatK, 90.0);
            }
            Act::Hang => {
                self.swing(b.angle, HANDS_UP);
                self.kick = b.angle * 6.0 + (t * 7.0).sin() * 0.4;
                self.set(&[(stretch, 1.55), (legs, 0.95), (s, 1.06), (mc, 0.9), (mw, 0.9), (blush, 0.6), (gx, 0.6 * f), (gy, 0.35), (side_on, 0.3 * f), (hatK, 110.0)]);
                self.wide(1.1);
            }
            Act::Haul => {
                self.set_at(9.0, 0.75, &[(stretch, 1.5), (legs, 0.9 * (1.0 - smooth(b.k, 0.6, 1.0))), (s, 1.04 - 0.12 * (PI * b.k).sin()), (tilt, 0.05 * (t * 17.0).sin()), (mw, 0.7), (mc, -0.3), (blush, 0.9), (gy, -0.7), (bL, -0.6), (bR, -0.6)]);
                self.kick = (t * 24.0).sin() * 1.8;
                // over a side one hand holds, the other keeps the balance
                if b.hold[0].is_none() && b.hold[1].is_some() { self.set(&[(lx, -11.6), (ly, -8.6)]); }
                if b.hold[1].is_none() && b.hold[0].is_some() { self.set(&[(rx, 11.6), (ry, -8.6)]); }
                if b.k < 0.7 { self.set(&[(eL, 0.0), (eR, 0.0), (cL, -0.7), (cR, -0.7)]); }
            }
            Act::Wall => {
                // reach, then pull
                let up = b.k > 0.38;
                self.set_at(10.0, 0.75, &[(side_on, 0.42 * f), (stretch, 1.3), (legs, 0.6), (s, if up { 0.94 } else { 1.1 }), (tilt, f * if up { -0.05 } else { 0.1 }), (mw, 0.7), (mc, if up { -0.3 } else { 0.5 }), (blush, 0.75), (gx, 0.4 * f), (gy, -0.8), (bL, -0.5), (bR, -0.5)]);
                // the other arm keeps the balance
                let (ox, oy) = (11.4, if up { -6.8 } else { -3.6 });
                self.set_at(7.0, 0.6, &if f > 0.0 { [(lx, -ox), (ly, oy)] } else { [(rx, ox), (ry, oy)] });
                if up { self.set(&[(eL, 0.1), (eR, 0.1), (cL, -0.6), (cR, -0.6)]); } else { self.wide(1.1); }
            }
            Act::Slide => {
                let shake = (t * 38.0).sin() * 0.02;
                self.set_at(8.0, 0.7, &[(side_on, 0.3 * f), (stretch, 1.25), (legs, 0.7), (s, 1.05), (tilt, -0.2 * f + shake), (mo, 0.7), (mw, 1.05), (blush, 0.9), (gx, 0.0), (gy, 0.5), (bL, -1.1), (bR, -1.1)]);
                self.set_at(8.0, 0.6, &if f > 0.0 { [(lx, -10.6), (ly, -12.4)] } else { [(rx, 10.6), (ry, -12.4)] });
                self.wide(1.15);
                self.to(hatK, 40.0);
                if (t / 0.09).floor() != ((t - self.dt) / 0.09).floor() { self.emit(Kind::Puff, HOME + f * 9.0, FLOOR, 0.36, 1); }
            }
            Act::Tumble => {
                let a = (t * 23.0).sin();
                self.kick = a * 2.0;
                self.set_at(8.0, 0.7, &[(legs, 1.0), (s, 1.06), (tilt, 0.3 * (t * 6.0).sin() + (b.v.0 * 0.0012).clamp(-0.3, 0.3)), (lx, -12.0 + 1.5 * a), (ly, -10.0 - 2.0 * a), (rx, 12.0 + 1.5 * a), (ry, -10.0 + 2.0 * a), (mo, 0.75), (mw, 0.55), (bL, -1.8), (bR, -1.8), (gy, 0.6)]);
                self.wide(1.4);
                self.to(hatK, 45.0);
            }
            Act::Carried => {
                self.swing(b.angle, SCRUFF);
                self.kick = (t * 9.0).sin() * 1.5;
                let w = (t * 6.0).sin();
                self.set_at(6.0, 0.6, &[(legs, 1.0), (s, 1.1), (lx, -11.2), (ly, -6.6 + 1.6 * w), (rx, 11.2), (ry, -6.6 - 1.6 * w), (mo, 0.3), (mw, 0.42), (bL, -1.4), (bR, -1.4), (gy, -0.7), (hatK, 420.0)]);
                self.wide(1.25);
            }
            Act::Dizzy => self.dizzy(t),
            Act::Dance => {
                self.dance(t);
                self.to_at(phones, 1.0, 4.0, 0.7);
                let turning = self.yaw != 0.0;
                self.set(&[(gx, if turning { 0.0 } else { 0.25 * (t * TAU).sin() }), (legs, 0.0)]);
                for n in [t / 0.5] { if n.floor() != ((t - self.dt) / 0.5).floor() && t > 0.3 { let n = n as usize; let side = if n % 2 == 0 { -1.0 } else { 1.0 }; self.emit(Kind::Tune, HOME + side * 13.0, FLOOR - 15.0, 1.7, n); } }
            }
            Act::Joy => self.joy(t),
            Act::Ring => {
                let shake = (t * 27.0).sin();
                let hop = (t * PI / 0.3).sin().abs();
                self.set_at(12.0, 0.8, &[(prop, 1.0), (y, -2.6 * hop), (s, 0.95 + 0.1 * hop), (tilt, 0.05 * shake), (rx, 11.4), (ry, -11.6 + 0.8 * shake), (lx, -11.2), (ly, -8.4 - 1.4 * shake), (mo, 0.85), (mw, 1.1), (blush, 0.8), (stretch, 1.1), (bL, -0.8), (bR, -0.8)]);
                if (t / 0.36).floor() != ((t - self.dt) / 0.36).floor() { self.emit(Kind::Ring, HOME + 13.0, FLOOR - 20.0, 0.62, 0); }
            }
            Act::Rain => {
                self.set_at(5.0, 0.8, &[(prop, 1.0), (rx, 9.4), (ry, -7.4), (lx, -8.6), (ly, -2.6), (s, 0.98 + 0.015 * (t * 2.4).sin()), (tilt, 0.03 * (t * 1.3).sin()), (mc, 0.8), (blush, 0.6), (gy, -0.7), (gx, 0.3 * (t * 0.8).sin())]);
            }
            Act::Tired => {
                let yawn = smooth(t, 1.4, 1.9) * (1.0 - smooth(t, 3.0, 3.5));
                self.set_at(2.6, 0.9, &[(s, 0.84 + 0.03 * (t * 1.7).sin() + 0.12 * yawn), (legs, 1.7), (tilt, 0.12 * f), (lx, -7.6), (ly, -0.8), (rx, 7.6), (ry, -0.8), (lid, 0.62 + 0.3 * yawn), (mo, 0.95 * yawn), (mw, mix(0.75, 0.48, yawn)), (mc, -0.45), (bL, 1.3), (bR, 1.3), (blush, 0.15), (gy, 0.5), (hatK, 90.0)]);
                if yawn > 0.3 { self.set_at(6.0, 0.8, &[(rx, 4.8), (ry, -3.0)]); }
            }
            Act::Calm => {
                self.set_at(2.4, 1.0, &[(s, 0.92 + 0.012 * (t * 1.6).sin()), (legs, 1.5), (lx, -3.0), (ly, -1.7), (rx, 3.0), (ry, -1.7), (mc, 0.55), (mw, 0.8), (blush, 0.35), (bL, 0.7), (bR, 0.7), (eL, 0.0), (eR, 0.0), (cL, -0.9), (cR, -0.9), (gy, 0.35), (hatK, 160.0)]);
            }
            Act::Sleep => self.lie(t),
            Act::Point => {
                let poke = 0.8 * (t * 9.0).sin() * (1.0 - smooth(t, 1.4, 1.8));
                let to_him = within(t, 1.7, 3.0);
                self.set_at(6.0, 0.7, &[(tilt, 0.17 * f), (side_on, if to_him { -0.1 * f } else { 0.4 * f }), (s, 0.97), (stretch, 1.3), (gx, if to_him { -0.2 * f } else { 0.7 * f }), (gy, if to_him { -0.1 } else { 0.7 }), (mc, 1.0), (mo, if to_him { 0.5 } else { 0.0 }), (blush, 0.7), (bL, -0.6), (bR, -0.6), (prop, 1.0)]);
                let (px, py) = (14.6 + poke, 3.6 + poke);
                self.set_at(8.0, 0.65, &if f > 0.0 { [(rx, px), (ry, py), (lx, -9.8), (ly, -4.6)] } else { [(lx, -px), (ly, py), (rx, 9.8), (ry, -4.6)] });
            }
            Act::Poke => {
                let a = (t * 24.0).sin() * (1.0 - smooth(t, 0.6, 1.0));
                if self.v(legs) > 0.9 { self.set_at(4.0, 0.8, &[(legs, 1.7)]); }
                self.set_at(9.0, 0.6, &[(s, 0.96 + 0.05 * a), (tilt, 0.09 * a), (lx, -4.6), (ly, -2.6 + a), (rx, 4.6), (ry, -2.6 - a), (mo, 0.6), (mw, 1.2), (mc, 1.1), (blush, 1.0)]);
                self.shut();
            }
            Act::Lean => {
                let look_back = within(t, 1.5, 2.6);
                self.set_at(4.2, 0.72, &[(x, f * mix(-15.0, 1.6, smooth(t, 0.05, 0.5) * (1.0 - b.k))), (y, -1.0), (tilt, 0.34 * f), (side_on, 0.0), (stretch, 1.35), (gx, f * if look_back { -0.9 } else { 0.4 }), (gy, 0.1), (mc, 0.9), (mo, if look_back { 0.35 } else { 0.0 }), (mw, if look_back { 0.55 } else { 1.0 }), (blush, 0.7), (bL, -1.0), (bR, -1.0)]);
                self.wide(1.22);
            }
            Act::Peek => {
                let duck = within(t, 1.9, 2.3);
                self.set_at(4.5, 0.7, &[(y, if t < 0.1 { 24.0 } else if duck { 9.5 } else { 5.4 }), (tilt, 0.05 * f), (stretch, 1.1), (gx, if t < 1.0 { -0.8 } else if t < 1.9 { 0.8 } else { 0.0 }), (gy, 0.1), (mc, 0.8), (blush, 0.6), (bL, -0.9), (bR, -0.9)]);
                self.wide(1.2);
            }
        }
        if self.blink_left > 0.0 && self.blinks_here() { self.set(&[(eL, 0.0), (eR, 0.0)]); }
    }

    /// The flight: stretched along his way, arms first up, then out for the landing.
    fn fly(&mut self, t: f64) {
        let (f, b) = (self.face, self.body);
        let up = (-b.v.1 / 260.0).clamp(-1.0, 1.0);
        let side = (b.v.0 / 700.0).clamp(-1.0, 1.0);
        let rise = smooth(up, -0.6, 0.6);
        self.kick = (t * 19.0).sin() * 1.1;
        self.set_at(8.0, 0.65, &[(s, 1.05 + 0.09 * up.abs()), (tilt, side * mix(-0.12, 0.42, rise)), (side_on, 0.4 * f), (legs, mix(1.0, 0.75, rise)), (lx, mix(-12.4, -10.2, rise)), (ly, mix(-8.6, -12.6, rise)), (rx, mix(12.4, 10.2, rise)), (ry, mix(-8.6, -12.6, rise)), (mo, 0.55), (mw, 0.95), (mc, 1.0), (blush, 0.75), (bL, -1.0), (bR, -1.0), (gx, 0.4 * f), (gy, mix(0.7, -0.3, rise)), (hatK, 60.0)]);
        self.wide(1.2);
        if b.k > 0.0 {
            // the somersault: in the middle of the flight, rolled up small
            let u = smooth(b.k, 0.14, 0.78);
            let c = &mut self.channels[rot as usize];
            (c.v, c.t, c.d) = (f * TAU * u, f * TAU * u, 0.0);
            let ball = smooth(b.k, 0.12, 0.28) * (1.0 - smooth(b.k, 0.6, 0.78));
            if ball > 0.2 { self.set_at(9.0, 0.8, &[(s, 0.9), (legs, 0.15), (lx, -6.6), (ly, -2.0), (rx, 6.6), (ry, -2.0), (tilt, 0.0), (mo, 0.7), (mw, 1.1)]); self.shut(); }
        }
    }
    fn dizzy(&mut self, t: f64) {
        self.set(&[(legs, 0.35), (blush, 0.7)]);
        if t < 0.16 { self.set_at(12.0, 0.7, &[(s, 0.5), (lx, -13.0), (ly, -1.4), (rx, 13.0), (ry, -1.4), (cL, -0.8), (cR, -0.8), (eL, 0.0), (eR, 0.0), (mc, -0.6)]); return; }
        if t < 0.85 { let a = t * 9.0; self.set_at(4.0, 0.6, &[(s, 0.86), (tilt, 0.13 * a.sin()), (gx, a.cos()), (gy, a.sin()), (mo, 0.25), (mw, 0.6), (bL, 1.0), (bR, 0.2), (prop, 1.0), (lx, -10.4), (ly, -1.0), (rx, 10.4), (ry, -1.0)]); return; }
        // shakes his head, the hat flies
        let k = smooth(t, 0.85, 0.95) * (1.0 - smooth(t, 1.3, 1.5));
        let a = (t * 34.0).sin() * k;
        self.yaw = 0.75 * a;
        self.set_at(14.0, 0.8, &[(s, mix(1.0, 0.92, k)), (tilt, 0.12 * a), (lx, -10.6), (ly, -3.0), (rx, 10.6), (ry, -3.0), (mc, 1.0), (hatK, 60.0)]);
        if k > 0.1 { self.shut(); }
    }
    /// Three hops, the last with a turn.
    fn joy(&mut self, t: f64) {
        const HOP: f64 = 0.46;
        let n = (t / HOP).floor();
        let u = t / HOP - n;
        let high = if n == 2.0 { 13.0 } else { 9.0 };
        let air = ((u - 0.16) / 0.84).max(0.0);
        if n < 3.0 {
            self.to_at(y, -high * 4.0 * air * (1.0 - air), 15.0, 0.85);
            self.to_at(s, if u < 0.16 { 0.8 } else if u < 0.55 { 1.14 } else { 1.04 }, 9.0, 0.5);
            self.set_at(8.0, 0.65, &[(lx, -10.8), (ly, if u < 0.16 { -3.0 } else { -12.4 }), (rx, 10.8), (ry, if u < 0.16 { -3.0 } else { -12.4 }), (tilt, if n == 1.0 { 0.12 } else { -0.12 })]);
            self.to(legs, if u > 0.2 && u < 0.9 { 0.75 } else { 0.0 });
            self.kick = 1.6 * (u * TAU).sin();
            if n == 2.0 { self.yaw = TAU * smooth(air, 0.05, 0.9); }
            self.shut();
            if self.hit(n * HOP + 0.18 * HOP) { for i in 0..7 { self.emit(Kind::Bit, HOME, FLOOR - 21.0 + self.v(y), 1.1, i + n as usize * 7); } }
        } else {
            // proud
            self.set_at(6.0, 0.6, &[(lx, -8.6), (ly, -3.4), (rx, 10.8), (ry, -10.6), (tilt, 0.08)]);
            self.shut();
        }
        self.set(&[(mo, 0.8), (mw, 1.2), (mc, 1.1), (blush, 1.0)]);
    }
    /// Lies on his side, the hat for a pillow.
    fn lie(&mut self, t: f64) {
        let f = self.face;
        let phase = (t % BREATH) / BREATH;
        let breath = if phase < 0.4 { smooth(phase, 0.0, 0.4) } else { 1.0 - smooth(phase, 0.42, 0.95) };
        if t < 1.1 {
            // a yawn and a stretch first
            let k = smooth(t, 0.1, 0.4);
            self.set_at(5.0, 0.8, &[(s, 0.95 + 0.17 * k), (mo, 0.95 * k), (mw, 0.5), (eL, 0.0), (eR, 0.0), (cL, -0.9), (cR, -0.9), (lx, -11.0), (ly, -11.0 * k), (rx, 11.0), (ry, -11.0 * k), (tilt, -0.06 * f), (blush, 0.5)]);
            return;
        }
        self.set_at(1.9, 0.8, &[(rot, f * 1.34), (y, -1.4)]);
        self.set_at(2.4, 0.95, &[(s, 0.9 + 0.055 * breath), (legs, 0.25)]);
        self.set(&[(eL, 0.0), (eR, 0.0), (cL, -1.0), (cR, -1.0), (bL, 0.9), (bR, 0.9), (hatK, 30.0), (blush, 0.75), (lx, -4.4), (ly, -2.4), (rx, 4.4), (ry, -2.4), (tilt, 0.0), (mw, 0.42), (mo, 0.14 + 0.2 * (1.0 - breath)), (mc, 0.2)]);
        for n in 0..4 { if self.hit(2.4 + n as f64 * BREATH) || self.hit(3.3 + n as f64 * BREATH) { self.emit(Kind::Zz, HOME + f * 14.0, FLOOR - 15.0, 2.6, n); } }
    }
}
