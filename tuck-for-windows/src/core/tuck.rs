//! Tuck himself: what he does and how he moves, in stage units (the pill is 28 high, its right end is at 148).
//! Translated from Tuck Island by amir-azzam, `extension/core/tuck.js`
//! (https://github.com/amir-azzam/TuckIsland, GPL-3.0-or-later). Ours: `Mood` to clip, the beat from the real music,
//! eyes that follow the mouse, and the rests in which he keeps perfectly still so nothing is drawn.
use super::mood::Mood;
mod desk;
pub use desk::Body;
use std::f64::consts::{PI, TAU};

pub const HOME: f64 = 121.0;
pub const CHAIR: f64 = 113.0;
pub const LAMP: f64 = 136.0;
pub const FLOOR: f64 = 25.8;
pub const RIM: f64 = 27.5;
pub const RUNNER: f64 = 24.0;
pub const KNOB: (f64, f64) = (LAMP - 4.9, 14.0);
pub const STAGE: (f64, f64) = (148.0, 28.0);
/// The chair is out of sight.
pub const CHAIR_AWAY: f64 = 58.0;

const STEP: f64 = 1.0 / 240.0;
const MAX_CATCH_UP: f64 = 0.1;
const SEAT: f64 = CHAIR - HOME;
const TAIL_LINK: f64 = 3.7;
const TAIL_GRAVITY: f64 = 330.0;
const TAIL_REST: [(f64, f64); 3] = [(-1.9, -19.6), (-5.4, -20.6), (-8.6, -18.6)];
const TAIL_CEILING: [f64; 3] = [5.4, 4.2, 3.8];
const CROWN_CEILING: f64 = 7.4;
const KNOCKS: [f64; 5] = [0.95, 1.19, 2.75, 2.93, 3.11];
const NOTES: [f64; 8] = [1.0, 1.75, 2.5, 3.5, 4.25, 5.0, 6.0, 6.75];
const SNORES: [f64; 6] = [1.7, 2.7, 5.3, 6.3, 8.9, 9.9];
const PAGE_TURNS: [f64; 2] = [7.5, 9.65];
const HEAVES: [f64; 5] = [CHAIR_AWAY, 35.0, 15.0, 0.0, 0.0];

// ---- ours: how often he does something while nothing happens
const FRAME: f64 = 1.0 / 30.0;
const CALM_FRAME: f64 = 1.0 / 15.0;
const BLINK: f64 = 0.085;
/// Seconds between blinks; the short ones are double blinks.
const BLINKS: [f64; 8] = [3.9, 5.7, 0.3, 6.4, 4.6, 7.1, 0.3, 5.2];
/// A small act now and then while he is awake.
const ACT_EVERY: f64 = 60.0;
const ACTS: [Clip; 4] = [Clip::Wink, Clip::Breathe, Clip::Smile, Clip::Dance];
/// He falls asleep for this many rounds of his own clip, then lies still and takes a breath now and then.
const SLEEP_ROUNDS: u32 = 1;
const BREATH: f64 = 3.6;
const BREATH_EVERY: f64 = 60.0;
/// After this long nobody is watching any more.
const DEEP: f64 = 300.0;

/// Everything about him that moves on a spring.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum K { x, y, rot, tilt, s, lean, gx, gy, eL, eR, cL, cR, mc, mo, mw, mx, blush, bL, bR, lx, ly, rx, ry, ls, rs, grip, legs, hatK, pdy, prot, chair, rock, sit, lamp, lit, pull, reach, haul, book, open, bx, by, hold, phones, /** ours: turned to one side, radians */ side_on, /** how much longer his arms are */ stretch, /** heavy eyelids */ lid, /** what he holds up */ prop }
use K::*;
const COUNT: usize = prop as usize + 1;
/// Rest, frequency, damping.
const CHANNELS: [(f64, f64, f64); COUNT] = [
    (0.0, 3.2, 0.7), (0.0, 5.0, 0.62), (0.0, 3.4, 0.8), (0.0, 3.2, 0.5), (1.0, 5.0, 0.42), (1.0, 3.0, 0.75),
    (0.0, 9.0, 0.9), (0.0, 9.0, 0.9), (1.0, 17.0, 0.95), (1.0, 17.0, 0.95), (1.0, 9.0, 1.0), (1.0, 9.0, 1.0),
    (0.55, 6.0, 0.7), (0.0, 8.0, 0.8), (1.0, 7.0, 0.8), (0.0, 6.0, 0.7), (0.25, 2.0, 1.0), (0.0, 6.0, 0.5), (0.0, 6.0, 0.5),
    (-8.5, 6.0, 0.68), (-3.2, 6.0, 0.68), (8.5, 6.0, 0.68), (-3.2, 6.0, 0.68), (1.0, 9.0, 0.6), (1.0, 9.0, 0.6),
    (0.0, 7.0, 0.95), (0.0, 5.0, 0.6), (250.0, 3.0, 1.0), (0.0, 10.0, 0.36), (0.0, 6.0, 0.42),
    (CHAIR_AWAY, 2.4, 0.9), (0.0, 1.25, 0.13), (0.0, 5.0, 0.9), (0.0, 3.4, 0.8), (0.0, 13.0, 0.9), (0.0, 9.0, 0.45), (0.0, 4.6, 0.9), (0.0, 6.0, 0.95),
    (0.0, 7.0, 0.8), (0.0, 4.2, 0.62), (9.0, 5.0, 0.8), (-1.0, 5.0, 0.8), (0.0, 5.0, 0.9), (0.0, 3.0, 0.62),
    (0.0, 5.0, 0.85), (1.0, 7.0, 0.85), (0.0, 4.0, 1.0), (0.0, 5.0, 0.7),
];

pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn smooth(v: f64, from: f64, to: f64) -> f64 { let k = ((v - from) / (to - from)).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }
fn within(t: f64, from: f64, to: f64) -> bool { t >= from && t < to }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip { /** ours: awake and still */ Rest, Breathe, Listen, Read, Sleep, Dance, Smile, Wink, Knock, Sneak }
impl Clip {
    fn duration(self) -> f64 { match self { Clip::Rest => f64::INFINITY, Clip::Breathe => 5.0, Clip::Listen | Clip::Dance => 8.0, Clip::Read => 12.0, Clip::Sleep => 10.8, Clip::Smile => 6.6, Clip::Wink => 4.6, Clip::Knock => 6.8, Clip::Sneak => 9.2 } }
    /// The part that repeats for as long as the mood lasts.
    fn hold(self) -> Option<(f64, f64)> { match self { Clip::Listen => Some((1.5, 7.5)), Clip::Read => Some((6.07, 10.32)), _ => None } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Note, Z, Ring, Tick, Click, Ting, /** ours, on the desktop: a note and a Z that rise, dust, confetti */ Tune, Zz, Puff, Bit }
/// Ours: what his body does out on the desktop (`core::life`). It replaces the clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Act { #[default] None, Crouch, Leap, Fall, Land, Sit, Walk, Run, /** by his hands */ Hang, /** over an edge, up or down */ Haul, /** up a side */ Wall, Slide, /** lost his hold */ Tumble, /** sat down hard, shakes it off */ Dizzy, Carried,
    Stand, Dance, Joy, Ring, Rain, Tired, Calm, Sleep, Point, Poke, /** out from behind a side */ Lean, /** over an edge from below */ Peek }
/// Something that leaves him and fades: a note, a Z, a ring on the glass, sparks.
#[derive(Clone, Copy, Debug)]
pub struct Effect { pub kind: Kind, pub x: f64, pub y: f64, pub n: usize, pub age: f64, pub life: f64 }

#[derive(Clone, Copy, Debug, Default)]
struct Channel { v: f64, d: f64, t: f64, f: f64, z: f64 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Bead { pub x: f64, pub y: f64, px: f64, py: f64 }

/// Where in the music he is: half a second a beat until real bass hits say otherwise.
#[derive(Clone, Copy, Debug)]
struct Tempo { beats: f64, len: f64, since: f64, armed: bool }
impl Tempo {
    fn new() -> Self { Self { beats: 0.0, len: 0.5, since: f64::INFINITY, armed: true } }
    fn hear(&mut self, bass: f64, dt: f64) {
        self.since += dt;
        if bass < 0.35 { self.armed = true; }
        if bass < 0.6 || !self.armed || self.since < 0.2 { return; }
        self.armed = false;
        let gap = std::mem::replace(&mut self.since, 0.0);
        if gap < 1.6 {
            // half or double time is still the same dance
            let mut g = gap; while g > 0.72 { g /= 2.0; } while g < 0.36 { g *= 2.0; }
            self.len += (g - self.len) * 0.3;
        }
        let phase = self.beats.fract();
        self.beats += if phase > 0.7 { 1.0 - phase } else if phase < 0.4 { -phase * 0.5 } else { 0.0 };
    }
}

pub struct Tuck {
    pub clip: Clip, pub t: f64, dt: f64, debt: f64, mood: Option<Mood>,
    channels: [Channel; COUNT], pub yaw: f64, pub kick: f64, pub flip: f64, pub fx: Vec<Effect>, pub crown: (f64, f64), pub hat: [Bead; 3],
    /** he sits on the notch's edge, his legs over it, while he has nothing else to do */ seated: Option<f64>, act: Act, /** the act is new and no step has posed it yet */ fresh: bool, body: Body, /** where hands and feet are held, from his feet, and how firmly */ pub hands: [(f64, f64, f64); 2], pub feet: [(f64, f64, f64); 2], /** where he heads: -1 left, 1 right */ face: f64,
    bass: f64, tempo: Tempo, beat_hit: bool, look: (f64, f64),
    /** seconds he has been in the open */ clock: f64, blink_at: f64, blink_left: f64, blinks: usize, act_at: f64, acts: usize, rounds: u32, asleep_at: f64, still_until: f64,
}

impl Default for Tuck { fn default() -> Self { Self::new() } }

impl Tuck {
    pub fn new() -> Self {
        let mut t = Self { clip: Clip::Smile, t: 0.0, dt: 0.0, debt: 0.0, mood: None, channels: CHANNELS.map(|(v, f, z)| Channel { v, d: 0.0, t: v, f, z }), yaw: 0.0, kick: 0.0, flip: 0.0, fx: vec![],
            crown: (HOME, 9.8), hat: Default::default(), bass: 0.0, tempo: Tempo::new(), beat_hit: false, look: (0.0, 0.0), clock: 0.0, blink_at: 0.0, blink_left: 0.0, blinks: 0, act_at: ACT_EVERY, acts: 0, rounds: 0, asleep_at: 0.0, still_until: 0.0, seated: None, act: Act::None, fresh: false, body: Body::default(), hands: [(0.0, 0.0, 0.0); 2], feet: [(-3.7, -0.7, 0.0), (3.7, -0.7, 0.0)], face: 1.0 };
        t.hat = TAIL_REST.map(|p| { let p = t.at(p.0, p.1); Bead { x: p.0, y: p.1, px: p.0, py: p.1 } });
        t
    }
    pub fn play(&mut self, clip: Clip) {
        self.clip = clip; self.t = 0.0; self.rounds = 0; self.still_until = 0.0;
        match clip {
            Clip::Rest => self.blink_at = self.clock + 2.4,
            Clip::Listen => self.tempo = Tempo::new(),
            Clip::Sleep => self.asleep_at = self.clock,
            _ => {}
        }
    }
    /// Sits down, so far below the edge his hands are on, or gets up.
    pub fn sit(&mut self, on: Option<f64>) { if on != self.seated { self.seated = on; self.fresh = true; } }
    /// What he does about a mood. Coming back to `Awake` he greets whoever woke him; a knock or a peek that is as good
    /// as over ends by itself.
    pub fn follow(&mut self, mood: Mood) {
        if self.mood == Some(mood) { return; }
        self.mood = Some(mood);
        let over = matches!(self.clip, Clip::Knock | Clip::Sneak) && self.clip.duration() - self.t < 0.7;
        if mood == Mood::Awake && (over || self.clip == Clip::Rest) { return; }
        self.act_at = self.clock + ACT_EVERY;
        self.play(match mood { Mood::Awake => Clip::Smile, Mood::Knock => Clip::Knock, Mood::Peek => Clip::Sneak, Mood::Dance => Clip::Listen, Mood::Read => Clip::Read, Mood::Nap => Clip::Sleep });
    }
    /// Seconds later; `bass` 0..1 is the music now, `look` where the mouse is, -1..1.
    pub fn advance(&mut self, seconds: f64, bass: f64, look: (f64, f64)) {
        let seconds = seconds.max(0.0);
        let still = !self.moves(look);
        self.clock += seconds; self.look = gaze(look); self.bass = bass.clamp(0.0, 1.0);
        self.wake();
        if still && !self.moves(look) { self.debt = 0.0; return; }
        if self.clip == Clip::Listen { self.tempo.hear(self.bass, seconds); }
        // after a rest the first picture must not be the middle of a blink
        self.debt += seconds.min(if still { FRAME } else { MAX_CATCH_UP });
        while self.debt >= STEP { self.debt -= STEP; self.step(STEP); }
    }
    /// Things that start by themselves after a rest.
    fn wake(&mut self) {
        if (self.act == Act::None || self.blinks_here()) && self.clip == Clip::Rest && self.mood.is_some() {
            if self.act == Act::None && self.clock >= self.act_at { self.act_at = self.clock + ACT_EVERY; let a = ACTS[self.acts % ACTS.len()]; self.acts += 1; self.play(a); }
            else if self.clock >= self.blink_at { self.blink_left = BLINK; self.blink_at = self.clock + BLINKS[self.blinks % BLINKS.len()]; self.blinks += 1; }
        }
        if self.still_until > 0.0 && self.clock >= self.still_until && self.clock - self.asleep_at < DEEP { self.still_until = 0.0; }
    }
    /// Lying or standing with nothing on his mind.
    fn idle(&self) -> bool { !self.fresh && !self.busy() && (self.clip == Clip::Rest && self.blink_left <= 0.0 || self.still_until > 0.0) }
    /// Would the next picture differ from the last?
    pub fn moves(&self, look: (f64, f64)) -> bool {
        if !self.idle() || !self.fx.is_empty() { return true; }
        let g = gaze(look);
        if self.clip == Clip::Rest && (g.0 - self.look.0).hypot(g.1 - self.look.1) > 0.03 { return true; }
        self.channels.iter().any(|c| (c.v - c.t).abs() > 0.004 || c.d.abs() > 0.04) || self.hat.iter().any(|b| (b.x - b.px).hypot(b.y - b.py) > 0.0004)
    }
    /// Seconds until he should be drawn again; `None`: only when something happens.
    pub fn next(&self, look: (f64, f64)) -> Option<f64> {
        if self.moves(look) { return Some(if matches!(self.clip, Clip::Breathe | Clip::Sleep) && self.t > 1.5 { CALM_FRAME } else { FRAME }); }
        let at = if self.still_until > 0.0 { if self.still_until - self.asleep_at >= DEEP { return None; } self.still_until } else if self.act == Act::None { self.act_at.min(self.blink_at) } else if self.blinks_here() { self.blink_at } else { return None };
        Some((at - self.clock).max(0.0))
    }
    /// Some of him is below the pill.
    pub fn outside(&self) -> bool { self.act == Act::None && (self.v(rot) > 0.05 || self.v(y) > 1.2 || self.seated.is_some() && self.v(legs) > 0.05) }
    /// Out on the desktop: nothing above him to bump his hat on.
    pub fn free(&self) -> bool { self.act != Act::None }

    fn to(&mut self, k: K, t: f64) { self.channels[k as usize].t = t; }
    fn to_at(&mut self, k: K, t: f64, f: f64, z: f64) { let c = &mut self.channels[k as usize]; c.t = t; c.f = f; c.z = z; }
    fn set(&mut self, all: &[(K, f64)]) { for (k, t) in all { self.to(*k, *t); } }
    fn set_at(&mut self, f: f64, z: f64, all: &[(K, f64)]) { for (k, t) in all { self.to_at(*k, *t, f, z); } }
    fn bump(&mut self, k: K, d: f64) { self.channels[k as usize].d += d; }
    pub fn v(&self, k: K) -> f64 { self.channels[k as usize].v }
    fn hit(&self, at: f64) -> bool { self.t >= at && self.t - self.dt < at }
    fn blink(&mut self, times: &[f64]) { if times.iter().any(|at| within(self.t, *at, at + BLINK)) { self.set(&[(eL, 0.0), (eR, 0.0)]); } }
    fn emit(&mut self, kind: Kind, px: f64, py: f64, life: f64, n: usize) { self.fx.push(Effect { kind, x: px, y: py, n, age: 0.0, life }); }

    /// A point on his body, on the stage.
    pub fn at(&self, px: f64, py: f64) -> (f64, f64) {
        let (big, squash) = (self.v(lean), self.v(s));
        let (sx, sy) = (px * big / squash.powf(0.75), py * squash * big);
        let (sn, c) = self.v(tilt).sin_cos();
        let (tx, ty) = (sx * c - sy * sn, sx * sn + sy * c + 8.0);
        let (sn, c) = self.v(rot).sin_cos();
        let (px, py) = (HOME + self.v(x) + tx * c - ty * sn, FLOOR + self.v(y) - 8.0 + tx * sn + ty * c);
        let r = self.v(rock) * self.v(sit);
        let (cx, cy) = (CHAIR + self.v(chair), FLOOR - RUNNER);
        let (sn, c) = r.sin_cos();
        (cx + RUNNER * r + (px - cx) * c - (py - cy) * sn, cy + (px - cx) * sn + (py - cy) * c)
    }

    fn step(&mut self, dt: f64) {
        self.dt = dt;
        if self.still_until <= 0.0 { self.t += dt; }
        self.blink_left -= dt;
        let was = self.tempo.beats.floor();
        self.tempo.beats += dt / self.tempo.len;
        self.beat_hit = self.tempo.beats.floor() != was;
        match self.clip.hold() {
            Some((from, to)) if self.mood.is_some() => if self.t >= to { self.t -= to - from; },
            _ => if self.t >= self.clip.duration() { self.finish(); }
        }
        if self.rounds > SLEEP_ROUNDS && self.t >= BREATH { self.t = 0.0; self.still_until = self.clock + BREATH_EVERY; }
        for (c, (t, f, z)) in self.channels.iter_mut().zip(CHANNELS) { c.t = t; c.f = f; c.z = z; }
        self.yaw = 0.0; self.kick = 0.0; self.flip = 0.0;
        let t = self.t;
        self.fresh = false;
        if self.act != Act::None { self.pose(t); } else { match self.clip {
            Clip::Rest => self.rest(), Clip::Breathe => self.breathe(t), Clip::Listen => self.listen(t), Clip::Read => self.read(t), Clip::Sleep => self.sleep(t),
            Clip::Dance => self.dance(t), Clip::Smile => self.smile(t), Clip::Wink => self.wink(t), Clip::Knock => self.knock(t), Clip::Sneak => self.sneak(t),
        }
            if let Some(below) = self.seated {
                if matches!(self.clip, Clip::Rest | Clip::Breathe | Clip::Smile | Clip::Wink) { self.set_at(4.0, 0.8, &[(legs, 1.7)]); }
                if matches!(self.clip, Clip::Rest | Clip::Breathe) { self.set_at(4.0, 0.8, &[(lx, -10.0), (ly, -0.4 - below), (rx, 10.0), (ry, -0.4 - below)]); }
            }
        }
        for c in &mut self.channels { let w = c.f * TAU; c.d += (w * w * (c.t - c.v) - 2.0 * c.z * w * c.d) * dt; c.v += c.d * dt; }
        self.reach_out(dt);
        self.swing_hat(dt);
        for e in &mut self.fx { e.age += dt; }
        self.fx.retain(|e| e.age < e.life);
    }
    fn finish(&mut self) {
        match self.clip {
            Clip::Sleep if self.mood.is_some() => { self.t -= self.clip.duration(); self.rounds += 1; if self.rounds == SLEEP_ROUNDS { self.t = 0.0; self.rounds += 1; self.still_until = self.clock + BREATH_EVERY; } }
            _ if self.mood.is_some() => self.play(Clip::Rest),
            _ => self.t -= self.clip.duration(),
        }
    }
    /// The tail of his hat: three beads on a string, pulled back to their place.
    fn swing_hat(&mut self, dt: f64) {
        let stiff = self.v(hatK);
        let damp = (-6.5 * dt).exp();
        let root = self.at(0.2, -16.4);
        let free = self.free();
        self.crown = (root.0, if free { root.1 } else { root.1.max(CROWN_CEILING) });
        if free { self.trail(dt); }
        for i in 0..3 {
            let (rest_x, rest_y) = self.at(TAIL_REST[i].0, TAIL_REST[i].1);
            let pull_back = stiff * (1.5 - i as f64 * 0.35);
            let b = &mut self.hat[i];
            let (vx, vy) = ((b.x - b.px) * damp, (b.y - b.py) * damp);
            b.px = b.x; b.py = b.y;
            b.x += vx + (rest_x - b.x) * pull_back * dt * dt;
            b.y += vy + ((rest_y - b.y) * pull_back + TAIL_GRAVITY) * dt * dt;
        }
        for _ in 0..4 {
            for i in 0..3 {
                let from = if i == 0 { self.crown } else { (self.hat[i - 1].x, self.hat[i - 1].y) };
                let (dx, dy) = (self.hat[i].x - from.0, self.hat[i].y - from.1);
                let far = dx.hypot(dy); let far = if far == 0.0 { 1.0 } else { far };
                let extra = (far - TAIL_LINK) / far * if i > 0 { 0.5 } else { 1.0 };
                self.hat[i].x -= dx * extra; self.hat[i].y -= dy * extra;
                if i > 0 { self.hat[i - 1].x += dx * extra; self.hat[i - 1].y += dy * extra; }
            }
            if !free { for (b, top) in self.hat.iter_mut().zip(TAIL_CEILING) { b.y = b.y.max(top); } }
            else if self.act != Act::Sleep { self.off_his_face(); }
            else { for (b, r) in self.hat.iter_mut().zip([3.4, 2.6, 2.4]) { b.y = b.y.min(FLOOR - r); } }
        }
    }

    // ---- the clips
    /// Ours: `breathe` holding its breath, with eyes for the mouse.
    fn rest(&mut self) {
        self.set(&[(s, 1.005), (mc, 0.75), (blush, 0.4)]);
        let l = self.look;
        self.set_at(5.0, 0.95, &[(gx, l.0), (gy, l.1)]);
        if self.blink_left > 0.0 { self.set(&[(eL, 0.0), (eR, 0.0)]); }
    }
    fn breathe(&mut self, t: f64) {
        self.to_at(s, 1.005 + 0.016 * (t * 2.1).sin(), 2.4, 0.9);
        self.to_at(tilt, 0.02 * (t * 1.05).sin(), 1.6, 0.9);
        self.set(&[(mc, 0.75), (blush, 0.4)]);
        if within(t, 1.7, 2.7) { self.set_at(5.0, 0.95, &[(gx, -0.7), (gy, 0.15)]); }
        self.blink(&[1.6, 3.9]);
    }
    /// Headphones on; he bobs with every beat, deeper when the bass is loud.
    fn listen(&mut self, t: f64) {
        let index = self.tempo.beats.floor();
        let phase = self.tempo.beats - index;
        let side = if (index / 2.0).floor() % 2.0 != 0.0 { 1.0 } else { -1.0 };
        if t < 0.2 { self.set(&[(eL, 1.15), (eR, 1.15), (gy, -0.9), (bL, -1.0), (bR, -1.0)]); }
        if t < 7.6 { self.to_at(phones, 1.0, 3.1, 0.66); }
        if t < 0.98 {
            let hy = -7.6 - 4.2 * (1.0 - smooth(t, 0.3, 0.56));
            self.set_at(8.0, 0.8, &[(lx, -10.9), (ly, hy), (rx, 10.9), (ry, hy), (gy, if t < 0.2 { -0.9 } else { 0.0 })]);
        }
        if self.hit(0.5) { self.bump(s, -3.2); self.bump(pdy, 10.0); }
        if t > 1.0 && t < 7.6 {
            let down = phase < 0.2;
            let hand = -2.7 - if down { 0.0 } else { 0.9 };
            let loud = self.bass * 0.05;
            self.set_at(6.5, 0.5, &[(s, if down { 0.93 - loud } else { 1.035 }), (y, if down { 0.2 } else { -0.5 - loud * 12.0 })]);
            self.to_at(tilt, side * if down { 0.11 } else { 0.06 }, 3.4, 0.55);
            self.to_at(x, side * 1.1, 2.2, 0.7);
            self.kick = 2.1 * (PI * smooth(phase, 0.3, 1.0)).sin();
            self.set(&[(eL, 0.0), (eR, 0.0), (cL, 1.0), (cR, 1.0), (mc, 1.05), (mw, 1.05), (blush, 0.85), (bL, -0.3), (bR, -0.3)]);
            self.set_at(6.0, 0.65, &[(lx, -8.8), (ly, hand), (rx, 8.8), (ry, hand)]);
            if within(t, 3.0, 5.0) { self.set_at(6.0, 0.7, &[(rx, 11.0), (ry, -7.2), (tilt, 0.13 * if down { 1.1 } else { 0.8 }), (mo, 0.3)]); }
            if within(t, 5.5, 6.5) { self.set(&[(eL, 1.05), (eR, 0.0), (gx, -0.5), (mx, 0.5)]); }
            if self.beat_hit { self.bump(pdy, 6.0); }
        }
        if t >= 7.6 { self.set_at(7.0, 0.75, &[(lx, -10.6), (ly, -11.4), (rx, 10.6), (ry, -11.4), (mc, 1.0)]); }
        for (n, at) in NOTES.into_iter().enumerate() { if self.hit(at) { self.emit(Kind::Note, 46.0, if n % 2 == 1 { 17.5 } else { 12.0 }, 2.9, n); } }
    }

    fn fetch_chair(&mut self, t: f64) {
        if t < 0.2 {
            self.set(&[(gx, 1.0), (gy, -0.3), (eL, 1.2), (eR, 1.2), (bL, -1.2), (bR, -1.2), (mc, 0.9), (s, 0.9)]);
        } else if t < 0.78 {
            let swing = (t * 30.0).sin();
            self.set_at(3.4, 0.95, &[(x, 47.0), (tilt, 0.22), (gx, 1.0), (mc, 0.9)]);
            self.set_at(8.0, 0.8, &[(lx, -9.4 + swing), (ly, -4.6 - 1.6 * swing), (rx, 9.4 + swing), (ry, -4.6 + 1.6 * swing)]);
            self.kick = swing * 1.6;
        } else if t < 2.2 {
            let heave = (t - 0.82) / 0.36;
            let pulling = heave % 1.0 < 0.5;
            let p = |a: f64, b: f64| if pulling { a } else { b };
            self.to_at(chair, HEAVES[(heave.floor().clamp(-1.0, 3.0) + 1.0) as usize], 2.5, 0.95);
            self.to(haul, 1.0);
            self.to_at(x, self.v(chair) + SEAT - 23.9, 9.0, 1.0);
            self.set_at(7.0, 0.7, &[(tilt, p(-0.24, -0.08)), (s, p(0.93, 1.02)), (gx, 0.7), (eL, p(0.0, 1.0)), (eR, p(0.0, 1.0)), (cL, -0.7), (cR, -0.7), (mw, 0.7), (mc, p(-0.5, 0.4)), (blush, 0.7)]);
            self.set_at(5.0, 0.7, &[(lx, p(-11.6, -9.4)), (ly, p(-6.8, -3.4))]);
            self.to_at(rock, p(0.05, -0.03), 2.2, 0.6);
            self.kick = (t * 24.0).sin() * 1.5;
        } else if t < 11.42 { self.to_at(chair, 0.0, 2.5, 0.95); }
        if self.hit(2.02) { self.bump(rock, -1.0); }
        if within(t, 2.2, 2.64) {
            let rub = (t * 34.0).sin() * 0.9;
            self.set_at(7.0, 0.75, &[(x, SEAT - 21.5), (gx, 0.4), (mc, 1.1), (mw, 1.1), (lx, -2.6 + rub * 0.5), (ly, -1.5 + rub), (rx, 2.6 + rub * 0.5), (ry, -1.5 - rub)]);
        }
        if within(t, 2.64, 2.8) { self.set_at(8.0, 0.7, &[(x, SEAT - 21.5), (s, 0.74), (gx, 0.9), (gy, -0.3), (lx, -10.8), (ly, -3.0), (rx, 10.8), (ry, -3.0)]); }
        if within(t, 2.8, 2.98) {
            self.set_at(5.0, 0.75, &[(x, SEAT - 2.5), (s, 0.94), (tilt, 0.16), (gx, 0.5), (lx, -11.0), (ly, -10.6), (rx, 11.0), (ry, -10.6), (eL, 1.2), (eR, 1.2)]);
            self.to_at(y, -5.8, 4.6, 0.9);
            self.to(hatK, 520.0);
            self.kick = 1.2;
        }
    }
    fn settle_in(&mut self, t: f64) {
        if within(t, 2.92, 11.5) {
            self.to(sit, 1.0);
            if t >= 2.98 { self.set_at(5.0, 0.7, &[(x, SEAT + 0.9), (y, -4.7)]); }
            self.set(&[(s, 0.91), (hatK, 105.0), (tilt, 0.05), (lx, -8.6), (ly, -3.2), (rx, 9.5), (ry, -5.0)]);
            let rhythm = smooth(t, 3.9, 5.2);
            self.to_at(rock, mix(0.03, 0.012 + 0.082 * ((t - 3.9) * TAU * 0.44).sin(), rhythm), mix(0.8, 2.4, rhythm), mix(0.13, 0.8, rhythm));
        }
        if self.hit(3.12) { self.bump(rock, 1.15); self.bump(s, -5.0); self.bump(pdy, 16.0); }
        if within(t, 3.12, 3.95) { self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.1), (mw, 1.15), (mo, if t < 3.6 { 0.3 } else { 0.0 }), (blush, 0.9)]); }
    }
    fn light_lamp(&mut self, t: f64) {
        if within(t, 3.55, 11.42) { self.to_at(lamp, 1.0, 2.5, 0.72); }
        if within(t, 3.95, 4.92) { self.set(&[(gx, 0.3), (gy, -0.6), (bL, -0.8), (bR, -0.8), (eL, 1.12), (eR, 1.12), (mc, 0.6)]); }
        if within(t, 4.16, 4.88) { self.set_at(4.0, 0.85, &[(reach, 1.0), (x, SEAT + 2.9), (tilt, 0.18)]); self.to_at(rock, 0.07, 2.4, 0.8); }
        if within(t, 4.62, 4.78) { self.set_at(9.0, 0.7, &[(pull, 1.0), (s, 0.84)]); }
        if within(t, 4.7, 11.18) { self.to(lit, if within(t, 4.77, 4.83) { 0.25 } else { 1.0 }); }
        if self.hit(4.7) { self.emit(Kind::Click, KNOB.0, KNOB.1, 0.34, 0); }
        if within(t, 4.88, 5.12) { self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.1), (mw, 1.1), (blush, 1.0)]); }
    }
    fn hold_book(&mut self, t: f64) {
        let reading = within(t, 5.5, 10.4);
        if within(t, 4.98, 5.24) { self.set_at(7.0, 0.85, &[(rx, 11.4), (ry, -3.4), (gx, 0.7), (gy, 0.6), (bx, 11.0), (by, -2.6), (book, if t > 5.08 { 1.0 } else { 0.0 })]); }
        if within(t, 5.24, 10.62) {
            self.set(&[(book, 1.0), (bx, -0.3), (by, -1.35), (hold, 1.0), (open, if reading { 1.0 } else { 0.0 })]);
            let (px, py) = (self.v(bx), self.v(by));
            let edge = mix(3.6, 6.6, self.v(open).clamp(0.0, 1.0));
            self.set_at(if t < 5.6 { 7.0 } else { 10.0 }, 0.9, &[(lx, px.min(-0.3) - edge), (ly, py + 0.7), (rx, (px + edge).min(11.4)), (ry, py + 0.7), (ls, 0.9), (rs, 0.9)]);
            self.set(&[(gx, -0.05), (gy, 0.12), (bL, -0.9), (bR, -0.9), (mc, 0.95), (mw, 0.85), (blush, 0.7), (tilt, -0.02), (s, 0.97)]);
        }
        if !reading { return; }
        let line = (t - 5.9) / 0.85;
        let across = (line % 1.0).clamp(0.0, 1.0);
        self.set_at(6.0, 0.95, &[(gx, if across < 0.82 { 0.4 - 0.95 * across } else { 0.4 }), (gy, 0.06 + 0.09 * (line.floor() % 3.0))]);
        for start in PAGE_TURNS {
            if !within(t, start, start + 0.66) { continue; }
            let k = (t - start) / 0.66;
            let lift = (PI * (k / 0.62).clamp(0.0, 1.0)).sin();
            let greet = (PI * ((k - 0.5) / 0.5).clamp(0.0, 1.0)).sin();
            let (px, py) = (self.v(bx), self.v(by));
            self.flip = smooth(k, 0.1, 0.94);
            self.set_at(11.0, 0.9, &[(lx, px - 6.6 + 1.5 * lift), (ly, py + 0.7 - 3.5 * lift), (rx, px + 6.6 - 0.2 * greet), (ry, py + 0.7 - 1.6 * greet)]);
            self.to_at(gx, mix(-0.4, 0.4, self.flip), 8.0, 0.95);
        }
        if within(t, 8.4, 9.3) {
            self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.15), (mw, 1.05), (blush, 1.0), (tilt, -0.05)]);
            self.to_at(s, 0.96 + 0.03 * (t * 26.0).sin(), 7.0, 0.6);
        }
    }
    fn pack_up(&mut self, t: f64) {
        if within(t, 10.62, 10.86) { self.set_at(6.0, 0.9, &[(book, 1.0), (bx, 11.4), (by, -2.4), (rx, 11.4), (ry, -3.4), (hold, 0.3), (gx, 0.6), (gy, 0.6)]); }
        if within(t, 10.84, 11.3) {
            self.set_at(5.0, 0.85, &[(reach, 1.0), (x, SEAT + 2.9), (tilt, 0.18)]);
            self.to_at(rock, 0.07, 2.4, 0.8);
            self.set(&[(gx, 0.3), (gy, -0.5), (mc, 0.8)]);
        }
        if within(t, 11.12, 11.26) { self.to_at(pull, 1.0, 9.0, 0.7); }
        if t >= 11.42 { self.to_at(chair, CHAIR_AWAY, 2.5, 0.9); }
        if within(t, 11.5, 11.75) { self.set_at(8.0, 0.65, &[(eL, 1.3), (eR, 1.3), (bL, -1.4), (bR, -1.4), (mw, 0.4), (mo, 0.35), (lx, -11.4), (ly, -9.0), (rx, 11.4), (ry, -9.0)]); }
        if self.hit(11.66) { self.bump(s, -4.0); self.bump(pdy, 10.0); }
        if t >= 11.75 { self.set(&[(mc, 1.1), (mw, 1.1), (blush, 0.7)]); }
    }
    fn read(&mut self, t: f64) {
        self.fetch_chair(t); self.settle_in(t); self.light_lamp(t); self.hold_book(t); self.pack_up(t);
        self.blink(&[4.1, 6.55, 7.42, 10.45, 11.85]);
    }

    fn sleep(&mut self, t: f64) {
        let phase = (t % BREATH) / BREATH;
        let breath = if phase < 0.4 { smooth(phase, 0.0, 0.4) } else { 1.0 - smooth(phase, 0.42, 0.95) };
        self.set_at(3.0, 0.9, &[(s, 0.8 + 0.09 * breath), (x, -1.0)]);
        self.to_at(tilt, -0.15 - 0.03 * breath, 1.6, 0.8);
        self.set(&[(eL, 0.0), (eR, 0.0), (cL, -1.0), (cR, -1.0), (bL, 1.5), (bR, 1.0), (hatK, 62.0), (blush, 0.7), (lx, -5.0), (ly, -1.9), (rx, 5.0), (ry, -1.9), (gx, -0.25), (gy, 0.35)]);
        self.set_at(3.0, 1.0, &[(mw, 0.42), (mo, 0.16 + 0.2 * (1.0 - breath)), (mc, 0.2)]);
        if within(t, 6.1, 7.5) {
            self.set(&[(mc, 0.9), (mw, 0.9), (mo, 0.0)]);
            self.kick = if t < 6.7 { ((t - 6.1) * 22.0).sin() * 0.7 } else { 0.0 };
        }
        for at in SNORES { if self.hit(at) { self.emit(Kind::Z, HOME - 13.0, 15.0, 3.4, 0); } }
    }

    fn dance(&mut self, t: f64) {
        let beat = t / 0.5;
        let index = beat.floor();
        let phase = beat - index;
        let side = if index % 2.0 != 0.0 { 1.0 } else { -1.0 };
        let spinning = index % 8.0 >= 6.0;
        self.to_at(y, -3.4 * 4.0 * phase * (1.0 - phase) * if spinning { 1.15 } else { 1.0 }, 13.0, 0.8);
        self.to_at(s, if phase < 0.17 { 0.76 } else if phase < 0.5 { 1.13 } else { 1.02 }, 7.0, 0.45);
        self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.0), (mo, 0.85), (mw, 1.1), (blush, 0.8), (gx, side * 0.35)]);
        if index > 0.0 && self.hit(index * 0.5) { self.bump(pdy, 14.0); self.bump(prot, side * 0.035); }
        if spinning {
            let k = (beat - (beat / 8.0).floor() * 8.0 - 6.0) / 2.0;
            let turn = smooth(k, 0.08, 0.86);
            let wide = 12.6 - 2.4 * (PI * turn).sin();
            let hand = -7.6 - 1.6 * (PI * k).sin();
            self.yaw = TAU * turn;
            self.set_at(5.0, 0.8, &[(lx, -wide), (ly, hand), (rx, wide), (ry, hand)]);
            self.set(&[(x, 0.0), (eL, 1.1), (eR, 1.1)]);
        } else if index >= 8.0 {
            let sway = (beat * TAU).sin() * 1.3;
            self.set(&[(x, side * 1.4), (tilt, -side * 0.09)]);
            self.set_at(7.0, 0.7, &[(lx, -10.9), (ly, -10.2 + sway), (rx, 10.9), (ry, -10.2 - sway)]);
        } else {
            let (hx, hy) = if phase < 0.2 { (11.4, -8.6) } else { (10.8, -11.4) };
            self.set(&[(x, side * 3.2), (tilt, side * 0.17)]);
            self.set_at(6.5, 0.65, &if side > 0.0 { [(rx, hx), (ry, hy), (lx, -9.8), (ly, -3.4)] } else { [(lx, -hx), (ly, hy), (rx, 9.8), (ry, -3.4)] });
        }
    }
    fn smile(&mut self, t: f64) {
        self.to_at(tilt, 0.05 * (t * 1.9).sin(), 2.0, 0.8);
        self.to_at(s, 1.01 + 0.018 * (t * 2.6).sin(), 3.0, 0.8);
        self.set(&[(mc, 0.9), (mw, 1.05), (blush, 0.55)]);
        if t < 0.5 { self.set(&[(s, 1.07), (eL, 1.18), (eR, 1.18), (bL, -0.9), (bR, -0.9)]); }
        if within(t, 1.05, 3.3) {
            self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.05), (mw, 1.25), (mo, 0.42), (blush, 1.0), (bL, -0.6), (bR, -0.6), (tilt, 0.1)]);
            if t < 2.95 { let a: f64 = 0.24 + 0.46 * ((t - 1.05) * 13.0).sin(); self.set_at(9.0, 0.85, &[(rx, 10.8 + 4.2 * a.sin()), (ry, -6.9 - 4.2 * a.cos())]); }
        }
        if within(t, 4.9, 5.6) { self.set(&[(gx, -0.8), (gy, 0.4)]); }
        self.blink(&[0.62, 3.95, 4.17, 5.62]);
    }
    fn wink(&mut self, t: f64) {
        self.to_at(s, 1.0 + 0.012 * (t * 2.6).sin(), 3.0, 0.8);
        if t < 0.45 { self.set(&[(gx, -0.95), (gy, -0.2), (mc, 0.25)]); }
        else if t < 0.8 { self.set(&[(gx, -0.5), (s, 0.9), (tilt, -0.11), (mc, 0.35), (mx, 0.4), (rx, 10.8), (ry, -7.6)]); }
        else if t < 1.95 {
            self.set_at(16.0, 0.75, &[(eR, 0.0), (cR, 1.15), (eL, 1.12), (bR, 1.9), (bL, -1.1), (mx, 1.0), (mc, 1.15), (mw, 1.05), (blush, 0.95), (gx, 0.1)]);
            self.to_at(tilt, 0.2, 4.6, 0.42);
            self.to_at(s, 1.05, 6.0, 0.4);
            self.set_at(8.0, 0.7, &[(rx, 9.9), (ry, -11.3)]);
        } else if t < 2.2 { self.set(&[(rx, 12.8), (ry, -10.6), (tilt, 0.05), (mc, 1.0), (mx, 0.6), (blush, 0.9), (bR, -1.0), (bL, -1.0)]); }
        else {
            self.set(&[(mc, 0.95), (mx, if t < 3.4 { 0.35 } else { 0.0 }), (blush, 0.6)]);
            if within(t, 2.5, 2.62) || within(t, 2.74, 2.86) { self.set_at(10.0, 0.6, &[(bL, -1.7), (bR, -1.7)]); }
        }
        if self.hit(0.84) { self.emit(Kind::Ting, 0.0, 0.0, 0.32, 0); }
        self.blink(&[3.5]);
    }
    fn knock(&mut self, t: f64) {
        self.set(&[(x, -1.5), (mc, 0.2), (mw, 0.7), (lean, 1.05)]);
        if t < 0.75 { self.set(&[(gx, 0.0), (gy, -0.25), (eL, 1.12), (eR, 1.12), (bL, -0.7), (bR, -0.7)]); }
        if within(t, 0.68, 1.36) || within(t, 2.5, 3.28) {
            self.set(&[(gx, -0.75), (gy, -0.05), (tilt, -0.07), (mw, 0.6)]);
            self.set_at(10.0, 0.75, &[(lx, -10.8), (ly, -10.4), (ls, 0.95)]);
            if KNOCKS.iter().any(|at| within(t, at - 0.05, at + 0.055)) {
                self.set_at(17.0, 0.75, &[(lx, -14.4), (ly, -8.0), (ls, 1.25)]);
                self.set_at(8.0, 0.6, &[(tilt, -0.14), (x, -2.4), (s, 0.96)]);
            }
        }
        for at in KNOCKS {
            if !self.hit(at) { continue; }
            self.emit(Kind::Ring, HOME - 19.4, 16.0, 0.62, 0);
            self.emit(Kind::Tick, HOME - 19.4, 16.0, 0.24, 0);
            self.bump(pdy, 44.0); self.bump(prot, -0.07); self.bump(s, -1.4);
        }
        if within(t, 1.42, 2.45) { self.set(&[(tilt, 0.2), (rx, 10.7), (ry, -8.6), (rs, 1.05), (gx, 0.7), (gy, -0.6), (bL, -1.2), (bR, 0.3), (mc, 0.05), (mw, 0.5)]); }
        if within(t, 3.36, 5.2) {
            self.set(&[(lean, 1.13), (x, -2.5), (lx, -10.4), (ly, -8.0), (rx, 10.4), (ry, -8.0), (ls, 1.15), (rs, 1.15), (eL, 1.28), (eR, 1.28), (bL, -1.3), (bR, -1.3), (mw, 0.42), (mo, 0.3)]);
            self.to(gx, if t < 3.95 { -1.0 } else if t < 4.55 { 1.0 } else { 0.0 });
        }
        if t >= 5.2 { self.set(&[(eL, 0.0), (eR, 0.0), (mc, 1.1), (mw, 1.2), (mo, if t < 6.2 { 0.4 } else { 0.0 }), (blush, 1.0), (lean, 1.0), (x, 0.0)]); }
        if t >= 6.3 { self.set(&[(eL, 1.0), (eR, 1.0)]); }
        self.blink(&[0.5, 1.95, 4.66]);
    }
    fn hang(&mut self, t: f64) {
        self.to_at(rot, PI, 3.6, 0.82);
        self.set(&[(grip, if self.v(rot) > 1.7 { 1.0 } else { 0.0 }), (legs, 1.0), (mo, 0.13), (mw, 0.45), (hatK, 70.0)]);
        self.kick = (t * 7.5).sin() * 0.9;
        self.set_at(4.0, 0.5, &[(pdy, 0.7), (prot, 0.003)]);
        if t < 2.55 {
            self.to_at(y, 12.8, 3.0, 0.72);
            self.set(&[(bL, 0.2), (bR, 0.2), (eL, 1.1), (eR, 1.1), (gy, 0.5)]);
            self.to(gx, if t < 1.75 { -1.0 } else if t < 2.2 { 1.0 } else { 0.2 });
            return;
        }
        self.to_at(y, 16.4 + 0.5 * (t * 2.2).sin(), 2.0, 0.6);
        self.to_at(s, 1.07, 3.0, 0.5);
        self.set(&[(eL, 1.2), (eR, 1.2), (bL, -1.0), (bR, -1.0)]);
        if t < 5.35 {
            let line = ((t - 2.95) / 0.8).max(0.0);
            let at = -1.0 + ((line % 1.0) * 5.4).floor().min(4.0) * 0.5;
            self.set_at(13.0, 0.95, &[(gx, at), (gy, 0.35 + 0.25 * line.min(2.9).floor())]);
            self.to_at(tilt, -0.05 * at, 2.5, 0.7);
        } else {
            self.set_at(13.0, 0.7, &[(gx, 0.0), (gy, -0.15), (eL, 1.45), (eR, 1.45), (mw, 0.38), (mo, 0.42), (bL, -2.0), (bR, -2.0), (s, 0.95)]);
            self.kick = 0.0;
        }
    }
    fn sneak(&mut self, t: f64) {
        if t < 0.85 { let side = if t < 0.4 { -1.0 } else { 1.0 }; self.set(&[(s, 0.86), (bL, 1.1), (bR, 1.1), (mc, 0.1), (mw, 0.6), (gx, side), (x, side)]); }
        else if t < 1.08 { self.set(&[(s, 1.14), (y, -1.5), (gy, 1.0), (mc, 0.3), (eL, 1.1), (eR, 1.1)]); }
        else if t < 6.2 { self.hang(t); }
        else if t < 6.32 {
            self.set(&[(rot, PI), (grip, 1.0), (legs, 0.4), (hatK, 70.0), (eL, 1.45), (eR, 1.45), (mw, 0.38), (mo, 0.42), (bL, -2.0), (bR, -2.0), (pdy, 1.6)]);
            self.to_at(y, 18.2, 8.0, 0.8);
            self.to_at(s, 0.8, 9.0, 0.7);
        } else if t < 6.52 {
            self.to_at(y, -1.0, 9.0, 0.85);
            self.to_at(rot, 0.0, 6.5, 0.9);
            self.to_at(s, 1.34, 10.0, 0.7);
            self.set(&[(grip, 0.0), (eL, 0.0), (eR, 0.0), (mw, 0.5), (hatK, 120.0)]);
        } else {
            if self.hit(6.6) { self.bump(pdy, -45.0); self.bump(prot, 0.06); self.bump(s, -6.0); }
            let fidget = 0.35 * (t * 11.0).sin();
            self.set(&[(gx, 0.85), (gy, -0.75), (mw, 0.36), (mo, 0.3), (bL, -0.7), (bR, -0.7), (tilt, 0.07 * (t * 5.5).sin()), (blush, 0.6), (lx, -2.9), (ly, -1.1 + fidget), (rx, 2.9), (ry, -1.1 - fidget)]);
            if within(t, 7.75, 8.2) { self.set(&[(gx, -0.35), (gy, 0.0)]); }
            if t > 8.45 { self.set(&[(gx, 0.0), (gy, 0.0), (mc, 1.0), (mw, 1.1), (mo, 0.0)]); }
        }
        self.blink(&[2.62, 5.72, 5.9, 7.5, 8.36]);
    }
}

/// A mouse nearby holds his eyes; one far away (the edge of -1..1) does not.
fn gaze(look: (f64, f64)) -> (f64, f64) { let k = 1.0 - smooth(look.0.hypot(look.1), 0.75, 0.98); (look.0 * k, look.1 * k) }

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Clip; 9] = [Clip::Breathe, Clip::Listen, Clip::Read, Clip::Sleep, Clip::Dance, Clip::Smile, Clip::Wink, Clip::Knock, Clip::Sneak];
    const F: f64 = 1.0 / 60.0;
    fn playing(c: Clip) -> Tuck { let mut t = Tuck::new(); t.play(c); t }
    fn run(t: &mut Tuck, frames: usize) { for _ in 0..frames { t.advance(F, 0.0, (0.0, 0.0)); } }
    fn feel(t: &mut Tuck, m: Mood, seconds: f64) { t.follow(m); run(t, (seconds * 60.0) as usize); }

    /// Numbers read from the original running in Node, at 60 steps a second: x y rot tilt s gx mo lx ry rock book, the bell, effects.
    const GOLD: &[(Clip, usize, [f64; 13], usize)] = &[
        (Clip::Breathe, 150, [0.0, 0.0, 0.0, 0.013, 0.99, -0.7, 0.0, -8.5, -3.2, 0.0, 0.0, 112.617, 8.9], 0),
        (Clip::Listen, 54, [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -10.9, -7.6, 0.0, 0.0, 112.419, 8.608], 0),
        (Clip::Listen, 156, [-1.097, 0.255, 0.0, -0.106, 0.922, 0.0, 0.0, -8.8, -2.676, 0.0, 0.0, 110.183, 10.462], 3),
        (Clip::Listen, 258, [-1.187, -0.493, 0.0, 0.104, 1.034, 0.0, 0.3, -8.8, -7.2, 0.0, 0.0, 112.542, 6.57], 4),
        (Clip::Read, 42, [46.995, 0.0, 0.0, 0.22, 1.0, 1.0, 0.0, -8.578, -3.284, 0.0, 0.0, 161.471, 7.795], 0),
        (Clip::Read, 96, [-18.412, 0.0, 0.0, -0.231, 0.935, 0.7, 0.0, -11.049, -3.2, -0.012, 0.0, 92.626, 6.543], 0),
        (Clip::Read, 180, [-9.705, -5.554, 0.0, 0.061, 0.914, 0.284, 0.0, -8.859, -5.65, -0.002, 0.0, 109.218, 3.8], 0),
        (Clip::Read, 282, [-5.1, -4.7, 0.0, 0.18, 0.839, 0.3, 0.0, -8.6, -5.0, 0.07, 0.0, 111.757, 6.801], 1),
        (Clip::Read, 468, [-7.1, -4.7, 0.0, -0.02, 0.97, -0.16, 0.0, -5.647, -0.65, -0.059, 1.0, 103.793, 7.244], 0),
        (Clip::Read, 594, [-7.1, -4.7, 0.0, -0.02, 0.97, -0.252, 0.0, -5.44, -0.65, -0.034, 1.0, 104.391, 7.252], 0),
        (Clip::Read, 702, [0.251, 0.029, 0.0, -0.005, 0.928, 0.0, 0.35, -11.399, -8.998, 0.007, 0.0, 114.5, 7.124], 0),
        (Clip::Sleep, 120, [-1.0, 0.0, 0.0, -0.177, 0.88, -0.25, 0.182, -5.0, -1.9, 0.0, 0.0, 108.451, 17.014], 1),
        (Clip::Sleep, 390, [-1.0, 0.0, 0.0, -0.159, 0.822, -0.25, 0.002, -5.0, -1.9, 0.0, 0.0, 108.673, 17.795], 2),
        (Clip::Dance, 78, [-3.293, -3.326, 0.0, -0.169, 1.02, -0.35, 0.85, -10.802, -3.399, 0.0, 0.0, 104.787, 4.145], 0),
        (Clip::Dance, 210, [0.002, -0.457, 0.0, -0.001, 1.011, -0.311, 0.85, -10.247, -9.177, 0.0, 0.0, 112.13, 6.687], 0),
        (Clip::Dance, 372, [-1.498, -3.158, 0.0, 0.115, 1.142, -0.35, 0.85, -10.9, -11.269, 0.0, 0.0, 114.54, 7.832], 0),
        (Clip::Smile, 24, [0.0, 0.0, 0.0, 0.025, 1.07, 0.0, 0.0, -8.5, -3.2, 0.0, 0.0, 113.215, 7.05], 0),
        (Clip::Smile, 132, [0.0, 0.0, 0.0, 0.1, 0.998, 0.0, 0.42, -8.5, -10.279, 0.0, 0.0, 114.293, 8.133], 0),
        (Clip::Wink, 78, [0.0, 0.0, 0.0, 0.2, 1.05, 0.1, 0.0, -8.5, -11.3, 0.0, 0.0, 117.53, 7.14], 0),
        (Clip::Wink, 156, [0.0, 0.0, 0.0, 0.001, 1.003, 0.0, 0.0, -8.5, -3.2, 0.0, 0.0, 112.125, 8.964], 0),
        (Clip::Knock, 60, [-2.431, 0.0, 0.0, -0.142, 0.954, -0.75, 0.0, -14.4, -3.2, 0.0, 0.0, 107.344, 9.753], 2),
        (Clip::Knock, 174, [-2.039, 0.0, 0.0, -0.107, 0.989, -0.75, 0.0, -13.845, -3.2, 0.0, 0.0, 106.906, 9.087], 2),
        (Clip::Knock, 240, [-2.5, 0.0, 0.0, 0.0, 1.0, 0.735, 0.3, -10.4, -8.0, 0.0, 0.0, 109.101, 6.348], 0),
        (Clip::Knock, 360, [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.4, -8.5, -3.2, 0.0, 0.0, 112.575, 9.077], 0),
        (Clip::Sneak, 90, [0.0, 12.802, 3.142, 0.0, 1.0, -1.0, 0.13, -8.5, -3.2, 0.0, 0.0, 124.86, 37.646], 0),
        (Clip::Sneak, 246, [0.0, 16.688, 3.142, 0.021, 1.07, -0.03, 0.13, -8.5, -3.2, 0.0, 0.0, 126.838, 51.72], 0),
        (Clip::Sneak, 378, [0.0, 18.201, 3.142, 0.0, 0.798, 0.0, 0.42, -8.5, -3.2, 0.0, 0.0, 128.021, 49.178], 0),
        (Clip::Sneak, 414, [0.0, 0.0, 0.0, 0.0, 0.998, 0.85, 0.3, -2.9, -1.149, 0.0, 0.0, 115.415, 7.781], 0),
    ];
    #[test] fn moves_exactly_like_the_original() {
        for (clip, frames, want, fx) in GOLD {
            let mut t = playing(*clip); run(&mut t, *frames);
            let got = [t.v(x), t.v(y), t.v(rot), t.v(tilt), t.v(s), t.v(gx), t.v(mo), t.v(lx), t.v(ry), t.v(rock), t.v(book), t.hat[2].x, t.hat[2].y];
            for (i, (a, b)) in got.iter().zip(want).enumerate() { assert!((a - b).abs() < 0.03, "{clip:?} after {frames}, number {i}: {a} is not {b}"); }
            assert_eq!(*fx, t.fx.len(), "{clip:?} after {frames}");
        }
    }
    #[test] fn every_clip_stays_finite() {
        for c in ALL {
            let mut t = playing(c);
            for _ in 0..1560 {
                run(&mut t, 1);
                assert_eq!(c, t.clip);
                assert!(t.channels.iter().flat_map(|c| [c.v, c.d]).chain(t.hat.iter().flat_map(|b| [b.x, b.y])).all(|v| v.is_finite() && v.abs() < 5000.0), "{c:?}");
                assert!(t.fx.len() <= 16);
            }
        }
    }
    #[test] fn hangs_below_the_pill_only_while_peeking() {
        let mut t = playing(Clip::Sneak);
        let (mut seen, mut deepest) = (vec![], 0.0f64);
        for _ in 0..540 { run(&mut t, 1); if seen.last() != Some(&t.outside()) { seen.push(t.outside()); } deepest = t.hat.iter().fold(deepest, |d, b| d.max(b.y)); }
        assert_eq!(vec![false, true, false], seen); assert!(deepest > 40.0 && deepest < 67.0, "{deepest}");
    }
    #[test] fn an_interruption_never_jumps() {
        for from in ALL { for to in ALL {
            let mut t = playing(from); run(&mut t, 258);
            let was = t.channels; t.play(to); t.step(STEP);
            for (a, b) in was.iter().zip(&t.channels) { assert!((a.v - b.v).abs() < 0.5 + 0.2 * (b.t - a.v).abs(), "{from:?} to {to:?}"); }
        } }
        let mut t = playing(Clip::Read); run(&mut t, 378);
        assert!(t.v(lit) > 0.9 && t.v(chair) < 1.0);
        t.play(Clip::Smile); run(&mut t, 180);
        assert!(t.v(lit) < 0.05 && t.v(book) < 0.05 && t.v(chair) > 52.0);
    }
    #[test] fn keeps_his_things_while_the_mood_lasts() {
        for (m, k) in [(Mood::Dance, phones), (Mood::Read, book)] {
            let mut t = Tuck::new(); feel(&mut t, m, 7.0);
            for _ in 0..1800 { run(&mut t, 1); assert!(t.v(k) > 0.8, "{m:?} at {}", t.t); }
            feel(&mut t, Mood::Awake, 4.0); assert!(t.v(k) < 0.05, "{m:?} never ended");
        }
    }
    #[test] fn odd_time_steps_do_no_harm() {
        let mut t = Tuck::new();
        t.advance(-4.0, 0.0, (0.0, 0.0)); assert_eq!(0.0, t.t);
        t.advance(3600.0, 0.0, (0.0, 0.0)); assert!(t.t <= 0.11);
    }
    #[test] fn knocks_and_peeks_once_then_rests() {
        for (m, long) in [(Mood::Knock, 6.8), (Mood::Peek, 9.2)] {
            let mut t = Tuck::new(); feel(&mut t, m, long - 0.2); feel(&mut t, Mood::Awake, 0.4);
            assert_eq!(Clip::Rest, t.clip); assert!(!t.outside());
        }
    }
    #[test] fn greets_whoever_wakes_him() { let mut t = Tuck::new(); feel(&mut t, Mood::Nap, 5.0); feel(&mut t, Mood::Awake, 0.1); assert_eq!(Clip::Smile, t.clip); }
    /// Lets the app's loop run: a picture only when he asks for one. Pictures in `seconds`.
    fn pictures(t: &mut Tuck, seconds: f64) -> usize { let (mut now, mut n) = (0.0, 0); while let Some(d) = t.next((0.0, 0.0)) { let d = d.max(0.004); now += d; if now > seconds { break; } t.advance(d, 0.0, (0.0, 0.0)); n += 1; } n }
    #[test] fn stands_still_between_blinks() {
        let mut t = Tuck::new(); feel(&mut t, Mood::Awake, 8.5);
        assert!(!t.moves((0.0, 0.0)) && t.next((0.0, 0.0)).unwrap() > 0.1);
        let was = t.channels.map(|c| c.v); t.advance(0.2, 0.0, (0.0, 0.0)); assert_eq!(was, t.channels.map(|c| c.v));
        let n = pictures(&mut t, 3600.0); assert!(n < 3600 * 6, "{n} pictures in an hour");
        println!("awake: {n} pictures an hour");
    }
    #[test] fn blinks_can_be_seen() {
        let mut t = Tuck::new(); feel(&mut t, Mood::Awake, 8.5);
        let mut shut = 0; for _ in 0..600 { let Some(d) = t.next((0.0, 0.0)) else { panic!("never blinks") }; t.advance(d, 0.0, (0.0, 0.0)); if t.v(eL) < 0.3 { shut += 1; } }
        assert!(shut > 5, "{shut}");
    }
    #[test] fn sleeps_quietly_and_then_not_at_all() {
        let mut t = Tuck::new(); t.follow(Mood::Nap);
        let n = pictures(&mut t, 900.0); println!("asleep: {n} pictures in the first quarter hour");
        assert!(n < 900 * 6, "{n}"); pictures(&mut t, 60.0);
        assert_eq!(None, t.next((0.0, 0.0))); assert!(t.v(eL) < 0.1);
        t.follow(Mood::Awake); assert!(t.moves((0.0, 0.0)));
    }
    #[test] fn eyes_follow_a_mouse_that_is_near() {
        let mut t = Tuck::new(); feel(&mut t, Mood::Awake, 8.5);
        assert!(t.moves((-0.5, 0.2)) && !t.moves((-1.0, 0.0)));
        for _ in 0..60 { t.advance(F, 0.0, (-0.5, 0.2)); }
        assert!((t.v(gx) + 0.5).abs() < 0.02 && !t.moves((-0.5, 0.2)));
    }
    #[test] fn dances_to_the_music_he_hears() {
        let mut t = Tuck::new(); t.follow(Mood::Dance);
        let (mut off, mut n) = (0.0, 0);
        for i in 0..1800 {
            let now = i as f64 * F; let since = now % 0.6;
            t.advance(F, if since < 0.1 { 1.0 } else { 0.0 }, (0.0, 0.0));
            if now > 15.0 && t.beat_hit { off += since.min(0.6 - since); n += 1; }
        }
        assert!((t.tempo.len - 0.6).abs() < 0.03, "{}", t.tempo.len); assert!(n > 2 && off / (n as f64) < 0.08, "{} over {n}", off / n as f64);
    }
}
