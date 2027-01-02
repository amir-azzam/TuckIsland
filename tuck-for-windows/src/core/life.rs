//! Tuck's life across the desktop: why he goes somewhere, the way he takes, and when he keeps still. It grew out of
//! `dock-parts/jump` (island and dock only): the same curves, the same manners, more places. No Windows, no timers:
//! whoever draws says what time it is and what happened. Places are pixels of the virtual screen, at his feet.
use super::tuck::{mix, smooth, Act, Body};
use std::collections::VecDeque;

/// His height in DIPs out on the desktop.
const HIGH_OUT: f32 = 40.0;
/// Pixels of one stage unit at 100 %, out on the desktop.
pub const UNIT: f32 = HIGH_OUT / 28.0;
/// Stage units: from the edge his hands hold to his feet; from a side to his middle.
const HANG: f32 = 16.6;
const WALL: f32 = 9.8;
const GRIP: f32 = 13.0;
/// DIPs a second, and a second squared.
const WALK: f32 = 62.0;
const RUN: f32 = 165.0;
const SLIDE: f32 = 230.0;
const GRAVITY: f32 = 2600.0;
const FASTEST: f32 = 1500.0;
const ACROSS: f32 = 1180.0;

const CROUCH: f64 = 0.2;
const LAND: f64 = 0.26;
const PULL: f64 = 0.30;
const HAUL: f64 = 0.42;
const DIZZY: f64 = 1.75;
const FADE: f64 = 0.35;
/// Without a reason he goes for a walk this long after he was last out, not sooner.
pub const CALM_EVERY: f64 = 900.0;
pub const LIVELY_EVERY: f64 = 300.0;
/// The same reason again within this time moves nobody.
const AGAIN: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Widget { Music, Todo, Prayer, Weather, Other(u8) }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id { Notch, Dock, Banner, Widget(Widget), /** the top of an ordinary window; only told when he may */ Window(isize) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub id: Id, pub l: f32, pub t: f32, pub r: f32, pub b: f32, /** of its screen */ pub scale: f32 }
/// His seat at home. `edge`: what his hands can hold on to there. `shut`: a page or a banner is open, or it floats at another
/// side: nobody sees him leave or come, so he fades.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Home { pub x: f32, pub y: f32, pub edge: f32, /** pixels of a stage unit */ pub k: f32, pub scale: f32, pub shut: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub home: Home,
    pub places: Vec<Place>,
    /** there, but a window lies over it */ pub over: Vec<Id>,
    /** left, top, right, bottom of each, and its scale */ pub screens: Vec<([f32; 4], f32)>,
}
impl World { pub fn get(&self, id: Id) -> Option<Place> { self.places.iter().find(|p| p.id == id).copied() } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Energy { Lively, #[default] Calm, Still }

#[derive(Clone, Debug)]
pub enum Event {
    Places(World), Setting(Energy), Dnd(bool),
    /// A full screen, a video, a call or a recording: nothing of ours moves over it.
    Covered(bool),
    /// The field being typed in: left, top, right, bottom.
    Field(Option<[f32; 4]>),
    Music(bool), Rain(bool), Low(bool), Night(bool),
    Ticked, TimerDone, Message, Prayer,
    /// A program of the dock starts; the middle of its icon.
    App(f32),
    Click, Grab(f32, f32), Drag(f32, f32), Drop,
    /// Nothing is going on: a chance for a walk.
    Idle,
}

/// One picture of him.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /** the notch draws him only while this is false */ pub away: bool,
    pub x: f32, pub y: f32,
    /** pixels of a stage unit */ pub k: f32,
    pub alpha: f32,
    /** he looks out from behind a side, to the right (1) or left (-1) */ pub behind: Option<f32>,
    pub body: Body,
    /** come again with the next picture */ pub again: bool,
}

type P = (f32, f32);
/// One axis of a flight: from a place with a speed to a place with a speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Curve { p0: f32, v0: f32, p1: f32, v1: f32 }
impl Curve {
    fn at(&self, u: f32, t: f32) -> f32 {
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * self.p0 + (u3 - 2.0 * u2 + u) * self.v0 * t + (-2.0 * u3 + 3.0 * u2) * self.p1 + (u3 - u2) * self.v1 * t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Leg {
    Go { from: f32, to: f32, y: f32, run: bool, t: f64 },
    Crouch,
    Air { x: Curve, y: Curve, t: f64, flip: bool },
    Land,
    /// Over an edge with both hands on it; `late`: first up, then in.
    Haul { from: P, to: P, hands: [Option<P>; 2], k: (f32, f32), late: bool },
    Hang { t: f64, amp: f32 },
    Wall { x: f32, from: f32, to: f32, pulls: f32 },
    Slide { x: f32, from: f32, to: f32, t: f64 },
    Do { act: Act, t: f64 },
    /// Out from behind the banner and back.
    Lean { t: f64 },
    Fall, Dizzy, Carried,
    Fade { to: P, k: f32, act: Act },
    /// Fades where he is; the notch has him again after that.
    Leave { act: Act },
}
impl Leg {
    fn long(&self) -> f64 {
        match *self {
            Leg::Go { t, .. } | Leg::Air { t, .. } | Leg::Hang { t, .. } | Leg::Slide { t, .. } | Leg::Do { t, .. } | Leg::Lean { t } => t,
            Leg::Crouch => CROUCH, Leg::Land => LAND, Leg::Haul { .. } => HAUL, Leg::Wall { pulls, .. } => pulls as f64 * PULL, Leg::Dizzy => DIZZY, Leg::Fade { .. } => 2.0 * FADE, Leg::Leave { .. } => FADE,
            Leg::Fall | Leg::Carried => f64::INFINITY,
        }
    }
}

/// Where he is and what he can start from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On { Home, Top(Id), Floor, /** in the air, on a side, by his hands: anything without ground */ Loose, Held }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why { Prayer, Timer, Message, App, Tick, Night, Music, Rain, Low, Walk }
impl Why { fn rank(self) -> u8 { match self { Why::Prayer => 5, Why::Timer | Why::Message => 4, Why::App | Why::Tick => 3, Why::Night | Why::Music => 2, Why::Rain | Why::Low => 1, Why::Walk => 0 } } }
/// Go there, do that for so long, sit a while, go home.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Errand { why: Why, id: Id, x: f32, face: f32, act: Act, stay: f64, rest: f64 }

pub struct Life {
    world: World, energy: Energy, dnd: bool, covered: bool, field: Option<[f32; 4]>, lively: bool,
    night: bool,
    now: f64, leg: Option<Leg>, since: f64, queue: VecDeque<(Leg, On)>, on: On,
    x: f32, y: f32, k: f32, v: P, face: f32, travel: f32, angle: f32, spin: f32,
    /** his size at the start of a leg and where he goes */ sizes: P, /** falling and swinging are worked out up to here */ solved: f64,
    last: (f64, P, bool),
    errand: Option<Errand>, next: Option<Errand>,
    last_walk: f64, walks: usize, sent: Vec<(Why, i32, f64)>,
}
impl Default for Life { fn default() -> Self { Self::new() } }

fn unit(scale: f32) -> f32 { UNIT * scale }

impl Life {
    pub fn new() -> Self {
        Self { world: World::default(), energy: Energy::Calm, dnd: false, covered: false, field: None, lively: true, night: false, now: 0.0, leg: None, since: 0.0, queue: VecDeque::new(), on: On::Home,
            x: 0.0, y: 0.0, k: UNIT, v: (0.0, 0.0), face: -1.0, travel: 0.0, angle: 0.0, spin: 0.0, sizes: (UNIT, UNIT), solved: 0.0, last: (0.0, (0.0, 0.0), false), errand: None, next: None, last_walk: f64::NAN, walks: 0, sent: vec![] }
    }
    pub fn away(&self) -> bool { self.leg.is_some() }
    pub fn on(&self) -> On { self.on }
    /// When to look again though nothing moves.
    pub fn wake(&self) -> Option<f64> { match self.leg { Some(Leg::Do { t, .. }) if t.is_finite() => Some(self.since + t), _ => None } }

    /// `now`: seconds from any fixed moment. `lively`: Windows' animation switch.
    pub fn step(&mut self, now: f64, lively: bool, events: &[Event]) -> Frame {
        self.now = now.max(self.now);
        if self.last_walk.is_nan() { self.last_walk = self.now; }
        self.lively = lively;
        self.run();
        for e in events { self.hears(e); }
        self.obey();
        self.run();
        let (before, was, seen) = self.last;
        let dt = (self.now - before) as f32;
        let mut moved = (0.0, 0.0);
        if dt > 0.0 {
            if seen && self.away() && !matches!(self.leg, Some(Leg::Fade { .. } | Leg::Leave { .. })) {
                let d = (self.x - was.0, self.y - was.1);
                if !matches!(self.leg, Some(Leg::Fall)) { self.v = (d.0 / dt, d.1 / dt); }
                moved = ((d.0 / self.k) as f64, (d.1 / self.k) as f64);
            } else if !matches!(self.leg, Some(Leg::Fall)) { self.v = (0.0, 0.0); }
            self.last = (self.now, (self.x, self.y), self.away());
        }
        self.frame(moved)
    }

    fn frame(&self, moved: (f64, f64)) -> Frame {
        let t = self.now - self.since;
        let k = self.k;
        let mut b = Body { face: self.face as f64, travel: (self.travel / k) as f64, v: ((self.v.0 / k) as f64, (self.v.1 / k) as f64), angle: self.angle as f64, moved, ..Default::default() };
        let (mut alpha, mut behind) = (1.0, None);
        let rel = |p: P| Some((((p.0 - self.x) / k) as f64, ((p.1 - self.y) / k) as f64));
        b.act = match self.leg {
            None => Act::None,
            Some(Leg::Go { run, .. }) => if run { Act::Run } else { Act::Walk },
            Some(Leg::Crouch) => Act::Crouch,
            Some(Leg::Air { t: all, flip, .. }) => { if flip { b.k = (t / all).max(0.001); } if self.v.1 < 0.0 { Act::Leap } else { Act::Fall } }
            Some(Leg::Land) => Act::Land,
            Some(Leg::Haul { hands, .. }) => { b.k = (t / HAUL).min(1.0); if b.k < 0.92 { b.hold = hands.map(|h| h.and_then(rel)); } Act::Haul }
            Some(Leg::Hang { .. }) => { b.hold = [Some((-9.0, -HANG as f64)), Some((9.0, -HANG as f64))]; Act::Hang }
            Some(Leg::Wall { from, to, pulls, .. }) => {
                let u = ((t / PULL).fract()) as f32;
                let step = (from - to) / pulls / k;
                let h = if u < 0.38 { mix((-GRIP + step) as f64, -GRIP as f64, smooth(u as f64, 0.0, 0.38)) } else { -GRIP as f64 + step as f64 * smooth(u as f64, 0.38, 1.0) };
                b.k = u as f64;
                b.hold[(self.face > 0.0) as usize] = Some(((self.face * WALL) as f64, h));
                Act::Wall
            }
            Some(Leg::Slide { .. }) => { b.hold[(self.face > 0.0) as usize] = Some(((self.face * WALL) as f64, -11.5)); Act::Slide }
            Some(Leg::Do { act, .. }) => act,
            Some(Leg::Lean { t: all }) => { behind = Some(self.face); b.k = if t < 0.0 { 1.0 } else { smooth(t, all - 0.45, all - 0.05) }; if t > 0.25 && b.k < 0.5 { b.hold[(self.face < 0.0) as usize] = Some((self.face as f64 * 0.6, 1.0)); } Act::Lean }
            Some(Leg::Fall) => Act::Tumble,
            Some(Leg::Dizzy) => Act::Dizzy,
            Some(Leg::Carried) => Act::Carried,
            Some(Leg::Leave { act }) => { alpha = (1.0 - t / FADE).clamp(0.0, 1.0) as f32; act }
            Some(Leg::Fade { act, .. }) => { alpha = ((t - FADE).abs() / FADE).min(1.0) as f32; act }
        };
        Frame { away: self.away(), x: self.x, y: self.y, k, alpha, behind, body: b, again: !matches!(self.leg, None | Some(Leg::Do { .. })) }
    }

    // ---- manners
    fn quiet(&self) -> bool { self.dnd || self.covered }
    /// Would he be in the way of what is typed, standing there?
    fn on_field(&self, x: f32, y: f32, k: f32) -> bool { self.field.is_some_and(|f| x + 13.0 * k > f[0] && x - 13.0 * k < f[2] && y + 7.0 * k > f[1] && y - 23.0 * k < f[3]) }
    fn again(&mut self, why: Why, x: f32) -> bool {
        let (key, now) = ((x / 8.0).round() as i32, self.now);
        self.sent.retain(|s| now - s.2 < AGAIN);
        if self.sent.iter().any(|s| s.0 == why && s.1 == key) { return true; }
        self.sent.push((why, key, now));
        false
    }
    /// Home at once, without a way there.
    fn vanish(&mut self) { if self.leg.is_some() { self.last_walk = self.now; } self.leg = None; self.queue.clear(); self.on = On::Home; self.errand = None; self.next = None; self.v = (0.0, 0.0); self.angle = 0.0; self.at_home(); }
    fn at_home(&mut self) { let h = self.world.home; (self.x, self.y) = (h.x, h.y); self.k = if h.k > 0.0 { h.k } else { unit(1.0) }; }
    /// Rules that hold whatever he is doing.
    fn obey(&mut self) {
        if self.leg.is_none() { return; }
        if self.quiet() && self.on != On::Held { return self.vanish(); }
        if matches!(self.leg, Some(Leg::Do { .. })) && self.on != On::Home && self.on_field(self.x, self.y, self.k) { self.errand = None; self.next = None; self.go_home(); }
    }

    // ---- why he goes
    /// Where on a place he likes to be: at the end towards the middle of the screen, off the words.
    fn end_of(&self, p: Place) -> f32 {
        let s = self.screen_at((p.l + p.r) / 2.0, p.t).0;
        let m = 20.0 * p.scale;
        if p.r - p.l < 2.0 * m { return (p.l + p.r) / 2.0; }
        if (p.l + p.r) / 2.0 < (s[0] + s[2]) / 2.0 { p.r - m } else { p.l + m }
    }
    fn on_place(p: Place, x: f32) -> f32 { let m = (13.0 * unit(p.scale)).min((p.r - p.l) / 2.0); x.clamp(p.l + m, p.r - m) }
    /// By the prayer times: on what stands out beside or below them, or on their own edge.
    fn by_prayer(&self) -> Option<(Id, f32)> {
        let p = self.world.get(Id::Widget(Widget::Prayer))?;
        let need = 34.0 * p.scale;
        for q in &self.world.places {
            if !matches!(q.id, Id::Widget(_)) || q.id == p.id || q.t < p.t + 20.0 * p.scale || q.t > p.b + 24.0 * p.scale { continue; }
            if p.l - q.l >= need && p.l - q.r < 40.0 * p.scale { return Some((q.id, Self::on_place(*q, p.l - 20.0 * p.scale))); }
            if q.r - p.r >= need && q.l - p.r < 40.0 * p.scale { return Some((q.id, Self::on_place(*q, p.r + 20.0 * p.scale))); }
        }
        Some((p.id, self.end_of(p)))
    }
    fn errand_for(&mut self, why: Why, at: f32) -> Option<Errand> {
        let place = |id| self.world.get(id);
        let widget = |w| place(Id::Widget(w)).map(|p| (p.id, self.end_of(p)));
        let (spot, act, stay, rest) = match why {
            Why::Music => (widget(Widget::Music), Act::Dance, 12.0, 6.0),
            Why::Tick => (widget(Widget::Todo), Act::Joy, 1.9, 8.0),
            Why::Rain => (widget(Widget::Weather), Act::Rain, 12.0, 6.0),
            Why::Low => (place(Id::Dock).map(|d| (d.id, d.l + 34.0 * d.scale)), Act::Tired, 60.0, 0.0),
            Why::Night => (place(Id::Dock).map(|d| (d.id, d.r - 42.0 * d.scale)), Act::Sleep, f64::INFINITY, 0.0),
            // beside the icon, so his finger is on it
            Why::App => (place(Id::Dock).map(|d| (d.id, Self::on_place(d, at - 22.0 * d.scale))), Act::Point, 5.0, 12.0),
            Why::Prayer => (self.by_prayer(), Act::Calm, 600.0, 0.0),
            // wherever he is; from home on the nearest widget, else at home
            Why::Timer => (match self.on { On::Top(id) => Some((id, self.x)), _ => widget(Widget::Todo).or(widget(Widget::Music)).or(place(Id::Dock).map(|d| (d.id, (d.l + d.r) / 2.0))) }, Act::Ring, 3.0, 5.0),
            Why::Message => (place(Id::Banner).map(|b| (b.id, b.r)), Act::Lean, 3.6, 0.0),
            Why::Walk => {
                let all: Vec<Place> = self.world.places.iter().filter(|p| matches!(p.id, Id::Widget(_) | Id::Dock | Id::Window(_))).copied().collect();
                if all.is_empty() { return None; }
                let p = all[self.walks % all.len()];
                self.walks += 1;
                (Some((p.id, self.end_of(p))), Act::Sit, 45.0, 0.0)
            }
        };
        let (id, x) = spot?;
        let p = self.world.get(id)?;
        let mid = self.screen_at(x, p.t).0;
        let face = if why == Why::App { 1.0 } else if x < (mid[0] + mid[2]) / 2.0 { 1.0 } else { -1.0 };
        Some(Errand { why, id, x, face, act, stay, rest })
    }
    fn want(&mut self, why: Why, at: f32) {
        if self.quiet() || self.energy == Energy::Still || self.on == On::Held { return; }
        let Some(e) = self.errand_for(why, at) else { return };
        let Some(p) = self.world.get(e.id) else { return };
        if self.on_field(e.x, p.t, unit(p.scale)) { return; }
        // the banner opens over the notch: only from there can he look out from behind it
        if why == Why::Message { if self.on == On::Home && self.leg.is_none() && self.lively { self.lean(p); self.errand = Some(e); } return; }
        if self.again(why, if why == Why::App { at } else { 0.0 }) { return; }
        if let Some(c) = self.errand && !self.resting() && c.why.rank() > why.rank() { if c.why != Why::Prayer { self.next = Some(e); } return; }
        // what he is at already is finished first when it is as short as a hop
        if let Some(c) = self.errand && c.act == Act::Joy && !self.resting() && self.on == On::Top(c.id) && why.rank() < 4 { self.next = Some(e); return; }
        self.set_off(e);
    }
    /// He only sits there, his reason is over.
    fn resting(&self) -> bool { matches!(self.leg, Some(Leg::Do { act: Act::Sit | Act::Stand, .. })) }
    fn set_off(&mut self, e: Errand) {
        self.errand = Some(e);
        self.next = None;
        // a prayer has no jumps in it; and nobody would see him climb out of an open page
        if !self.lively || e.why == Why::Prayer || self.on == On::Home && self.world.home.shut {
            let Some(p) = self.world.get(e.id) else { return };
            self.queue.clear();
            self.face = e.face;
            if self.lively { let unseen = self.on == On::Home && self.world.home.shut; self.leg = Some(Leg::Fade { to: (e.x, p.t), k: unit(p.scale), act: self.posture() }); self.since = self.now - if unseen { FADE } else { 0.0 }; self.on = On::Top(e.id); self.finish_with(&e); }
            else { (self.x, self.y, self.k) = (e.x, p.t, unit(p.scale)); self.finish_with(&e); self.pop(self.now); }
            return;
        }
        self.plan(Some((e.id, e.x)));
        self.finish_with(&e);
    }
    /// How he looks while he fades: as he was.
    fn posture(&self) -> Act { match self.leg { Some(Leg::Do { act, .. } | Leg::Fade { act, .. }) => act, Some(Leg::Air { .. }) => Act::Fall, None => Act::Sit, _ => Act::Stand } }
    fn finish_with(&mut self, e: &Errand) {
        self.queue.push_back((Leg::Do { act: e.act, t: e.stay }, On::Top(e.id)));
        if e.rest > 0.0 { self.queue.push_back((Leg::Do { act: Act::Sit, t: e.rest }, On::Top(e.id))); }
    }
    /// His reason is over: the next one, the night, or home.
    fn over(&mut self) {
        self.errand = None;
        if let Some(e) = self.next.take() && self.world.get(e.id).is_some() { return self.set_off(e); }
        if self.night && !self.quiet() && self.energy != Energy::Still && let Some(e) = self.errand_for(Why::Night, 0.0) { return self.set_off(e); }
        self.go_home();
    }
    fn go_home(&mut self) {
        if self.on == On::Home || !self.lively { return self.vanish(); }
        if self.world.home.shut || matches!(self.leg, Some(Leg::Do { act: Act::Calm, .. })) { return self.leave(); }
        self.plan(None);
    }

    fn leave(&mut self) { if !matches!(self.leg, Some(Leg::Leave { .. })) { self.leg = Some(Leg::Leave { act: self.posture() }); self.since = self.now; } self.queue.clear(); self.errand = None; }

    // ---- the way there
    fn screen_at(&self, x: f32, y: f32) -> ([f32; 4], f32) {
        let far = |s: &[f32; 4]| (s[0] - x).max(x - s[2]).max(0.0) + (s[1] - y).max(y - s[3]).max(0.0);
        self.world.screens.iter().min_by(|a, b| far(&a.0).total_cmp(&far(&b.0))).copied().unwrap_or(([0.0, 0.0, 1920.0, 1080.0], 1.0))
    }
    /// A throw from standing: high enough to be seen, never above the screen, as quick as gravity or the distance ask.
    fn arc(&self, a: P, b: P, s: f32) -> Leg {
        let top = self.screen_at(a.0, a.1).0[1] + 34.0 * s;
        let dy = b.1 - a.1;
        let lift = if dy < 0.0 { -dy + 12.0 * s } else { (30.0 + (b.0 - a.0).abs() / s * 0.07).min(84.0) * s };
        let h = lift.min((a.1 - top).max(4.0 * s)).max(if dy < 0.0 { -dy + 2.0 * s } else { 4.0 * s });
        let roots = h.sqrt() + (h + dy).max(0.0).sqrt();
        let t = (roots * (2.0 / (GRAVITY * s)).sqrt()).max((b.0 - a.0).abs() / (ACROSS * s)).clamp(0.22, 1.15);
        let g = 2.0 * roots * roots / (t * t);
        let up = -(2.0 * g * h).sqrt();
        let vx = (b.0 - a.0) / t;
        Leg::Air { x: Curve { p0: a.0, v0: vx, p1: b.0, v1: vx }, y: Curve { p0: a.1, v0: up, p1: b.1, v1: up + g * t }, t: t as f64, flip: t > 0.78 && dy > 280.0 * s }
    }
    /// Another way from the middle of a movement, without a jolt.
    fn bend(&self, b: P, s: f32) -> Leg {
        let far = (b.0 - self.x).hypot(b.1 - self.y) / s;
        let t = (far / 950.0).clamp(0.3, 0.95);
        let most = 900.0 * s;
        let (vx, vy) = (self.v.0.clamp(-most, most), self.v.1.clamp(-most, 500.0 * s));
        let (dx, dy) = ((b.0 - self.x) / t, (b.1 - self.y) / t);
        Leg::Air { x: Curve { p0: self.x, v0: vx, p1: b.0, v1: dx * 0.6 }, y: Curve { p0: self.y, v0: vy, p1: b.1, v1: (dy * 1.6).max(0.0) }, t: t as f64, flip: false }
    }
    fn walk(from: f32, to: f32, y: f32, s: f32, hurry: bool) -> Option<Leg> {
        let far = (to - from).abs() / s;
        if far < 1.5 { return None; }
        let run = hurry || far > 90.0;
        Some(Leg::Go { from, to, y, run, t: (far / if run { RUN } else { WALK }) as f64 })
    }
    /// The free side of a place: towards `x`, unless there is no room between it and the screen's edge.
    fn side_of(&self, p: Place, x: f32) -> f32 {
        let s = self.screen_at((p.l + p.r) / 2.0, p.t).0;
        let room = 20.0 * unit(p.scale);
        let want = if x > (p.l + p.r) / 2.0 { 1.0 } else { -1.0 };
        let free = |side: f32| if side > 0.0 { s[2] - p.r > room } else { p.l - s[0] > room };
        if free(want) || !free(-want) { want } else { -want }
    }

    /// Fills the queue with the way to a place, or home.
    fn plan(&mut self, to: Option<(Id, f32)>) {
        let mut q: Vec<(Leg, On)> = vec![];
        let Home { x: hx, y: hy, edge, k: home_k, scale: hs, .. } = self.world.home;
        let out_k = unit(hs);
        let hands = [Some((hx - 9.0 * out_k, edge)), Some((hx + 9.0 * out_k, edge))];
        let below = (hx, edge + HANG * out_k);
        let mut c = (self.x, self.y);
        let mut on = self.on;
        let s = self.k / UNIT;
        let target = to.and_then(|(id, x)| self.world.get(id).map(|p| (p, Self::on_place(p, x))));
        if to.is_some() && target.is_none() { return self.plan(None); }
        if on == On::Home {
            if target.is_none() { return self.vanish(); }
            q.push((Leg::Haul { from: (hx, hy), to: below, hands, k: (home_k, out_k), late: false }, On::Loose));
            q.push((Leg::Hang { t: 0.72, amp: 0.34 }, On::Loose));
            c = below;
        }
        // interrupted without ground under him: straight from where he is
        let mut loose = on == On::Loose;
        if loose && matches!(self.leg, Some(Leg::Hang { .. })) { loose = false; }
        if on == On::Home { on = On::Loose; }
        match target {
            None => {
                if loose { q.push((self.bend(below, s), On::Loose)); }
                else {
                    self.run_up(&mut q, &mut c, on, below.0, s);
                    q.push((Leg::Crouch, on));
                    q.push((self.arc(c, below, s), On::Loose));
                }
                q.push((Leg::Hang { t: 0.42, amp: 0.3 }, On::Loose));
                q.push((Leg::Haul { from: below, to: (hx, hy), hands, k: (out_k, home_k), late: false }, On::Loose));
            }
            Some((p, x)) if on == On::Top(p.id) => { if let Some(l) = Self::walk(c.0, x, p.t, p.scale, false) { q.push((l, on)); } }
            Some((p, x)) => {
                let ps = p.scale;
                let pk = unit(ps);
                let stands = if let On::Top(id) = on { self.world.get(id) } else { None };
                // the next one down in the same column: over the edge and down the side
                let lower = stands.filter(|o| p.t >= o.b - 6.0 * ps && p.t - o.b < 48.0 * ps && p.l < o.r && p.r > o.l).and_then(|o| {
                    let side = self.side_of(o, c.0);
                    let sx = if side > 0.0 { o.r } else { o.l };
                    ((if side > 0.0 { p.r - sx } else { sx - p.l }) > -60.0 * ps && (if side > 0.0 { p.r - sx } else { sx - p.l }) < 30.0 * ps).then_some((o, side, sx))
                });
                if let Some((o, side, sx)) = lower {
                    let ledge = sx - side * 11.0 * pk;
                    if let Some(l) = Self::walk(c.0, ledge, o.t, ps, true) { q.push((l, on)); }
                    let wall = sx + side * WALL * pk;
                    let start = o.t + GRIP * pk;
                    let hold = Some((sx - side * 1.5 * pk, o.t));
                    let hold = if side > 0.0 { [hold, None] } else { [None, hold] };
                    q.push((Leg::Haul { from: (ledge, o.t), to: (wall, start), hands: hold, k: (pk, pk), late: false }, On::Loose));
                    let end = p.t + 2.0 * pk;
                    if end > start { q.push((Leg::Slide { x: wall, from: start, to: end, t: (((end - start) / (SLIDE * ps)).max(0.25)) as f64 }, On::Loose)); }
                    let inside = Self::on_place(p, wall - side * 28.0 * ps);
                    q.push((self.arc((wall, end.max(start)), (inside, p.t), ps), On::Loose));
                    q.push((Leg::Land, On::Top(p.id)));
                    c = (inside, p.t);
                } else if p.t < c.1 - 46.0 * ps {
                    // up: to its side, hand over hand, over the edge
                    let side = self.side_of(p, c.0);
                    let sx = if side > 0.0 { p.r } else { p.l };
                    let wall = sx + side * WALL * pk;
                    let top = p.t + GRIP * pk;
                    let grab = (p.t + 78.0 * ps).min(p.b.max(top + 6.0 * ps)).max(top);
                    if loose { q.push((self.bend((wall, grab), s), On::Loose)); }
                    else {
                        self.run_up(&mut q, &mut c, on, wall, s);
                        if on != On::Loose { q.push((Leg::Crouch, on)); }
                        q.push((self.arc(c, (wall, grab), s), On::Loose));
                    }
                    let pulls = ((grab - top) / (9.0 * pk)).ceil().max(1.0);
                    q.push((Leg::Wall { x: wall, from: grab, to: top, pulls }, On::Loose));
                    let hold = Some((sx - side * 1.5 * pk, p.t));
                    let hold = if side > 0.0 { [hold, None] } else { [None, hold] };
                    let inside = Self::on_place(p, sx - side * 13.0 * pk);
                    q.push((Leg::Haul { from: (wall, top), to: (inside, p.t), hands: hold, k: (pk, pk), late: true }, On::Loose));
                    c = (inside, p.t);
                } else {
                    if loose { q.push((self.bend((x, p.t), s), On::Loose)); }
                    else {
                        self.run_up(&mut q, &mut c, on, x, s);
                        if on != On::Loose { q.push((Leg::Crouch, on)); }
                        q.push((self.arc(c, (x, p.t), ps), On::Loose));
                    }
                    q.push((Leg::Land, On::Top(p.id)));
                    c = (x, p.t);
                }
                if let Some(l) = Self::walk(c.0, x, p.t, ps, false) { q.push((l, On::Top(p.id))); }
            }
        }
        self.sizes.1 = target.map_or(out_k, |(p, _)| unit(p.scale));
        self.queue = q.into();
        self.pop(self.now);
    }
    /// A long jump starts at the edge, if the edge is near.
    fn run_up(&self, q: &mut Vec<(Leg, On)>, c: &mut P, on: On, to: f32, s: f32) {
        let On::Top(id) = on else { return };
        let Some(p) = self.world.get(id) else { return };
        let edge = if to > p.r { p.r - 9.0 * unit(s) } else if to < p.l { p.l + 9.0 * unit(s) } else { return };
        if (edge - c.0).abs() < 110.0 * s && let Some(l) = Self::walk(c.0, edge, p.t, s, true) { q.push((l, on)); c.0 = edge; }
    }

    /// The next thing in the queue, begun at `since`.
    fn pop(&mut self, since: f64) {
        self.since = since;
        let Some((leg, on)) = self.queue.pop_front() else {
            // home, or his reason is over
            if self.errand.is_none() && self.on == On::Loose { return self.vanish(); }
            return self.over();
        };
        match leg {
            Leg::Go { from, to, .. } => { self.face = if to < from { -1.0 } else { 1.0 }; self.travel = 0.0; }
            Leg::Crouch => if let Some((Leg::Air { x, .. }, _)) = self.queue.front() { self.face = if x.p1 < x.p0 { -1.0 } else { 1.0 }; }
            Leg::Air { x, .. } => if (x.p1 - x.p0).abs() > 4.0 { self.face = if x.p1 < x.p0 { -1.0 } else { 1.0 }; },
            Leg::Wall { x, .. } | Leg::Slide { x, .. } => if let Some(p) = self.beside(x) { self.face = p; },
            Leg::Hang { .. } => if let Some((Leg::Air { x, .. }, _)) = self.queue.front() { self.face = if x.p1 < x.p0 { -1.0 } else { 1.0 }; },
            Leg::Do { act, .. } => if let Some(e) = self.errand && act != Act::Poke { self.face = e.face; },
            _ => {}
        }
        self.leg = Some(leg);
        self.on = on;
        self.sizes.0 = self.k;
        if !matches!(leg, Leg::Hang { .. } | Leg::Carried) { self.angle = 0.0; }
    }
    /// Which way the side is that he holds on to at `x`.
    fn beside(&self, x: f32) -> Option<f32> {
        let reach = (WALL + 2.0) * self.k;
        self.world.places.iter().filter(|p| self.y > p.t - 8.0 * self.k && self.y < p.b + 60.0 * self.k).find_map(|p| if (x - p.r).abs() < reach { Some(-1.0) } else if (p.l - x).abs() < reach { Some(1.0) } else { None })
    }
    fn lean(&mut self, b: Place) {
        self.queue.clear();
        (self.x, self.y, self.k, self.face) = (b.r, (b.t + 34.0 * b.scale).min(b.b - 6.0 * b.scale), unit(b.scale), 1.0);
        (self.leg, self.since, self.on) = (Some(Leg::Lean { t: 3.6 }), self.now + 0.25, On::Home);   // the banner opens first
    }

    /// Time alone.
    fn run(&mut self) {
        for _ in 0..24 {
            let Some(leg) = self.leg else { return self.at_home() };
            let t = self.now - self.since;
            let long = leg.long();
            let u = (t / long).clamp(0.0, 1.0) as f32;
            match leg {
                Leg::Go { from, to, y, .. } => { self.x = from + (to - from) * u; self.y = y; self.travel = (self.x - from).abs(); }
                Leg::Air { x, y, t: all, .. } => { (self.x, self.y) = (x.at(u, all as f32), y.at(u, all as f32)); self.k = self.sizes.0 + (self.sizes.1 - self.sizes.0) * u; self.keep_in(); }
                Leg::Haul { from, to, k, late, .. } => {
                    let e = |a: f64, b: f64| smooth(u as f64, a, b) as f32;
                    let (ex, ey) = if late { (e(0.35, 1.0), e(0.0, 0.8)) } else { (e(0.0, 0.7), e(0.1, 1.0)) };
                    (self.x, self.y, self.k) = (from.0 + (to.0 - from.0) * ex, from.1 + (to.1 - from.1) * ey, k.0 + (k.1 - k.0) * e(0.0, 1.0));
                }
                // first back, then towards where he wants to go
                Leg::Hang { t: all, amp } => { let w = 5.0 / all.max(0.6); self.angle = -self.face * amp * (t * w).sin() as f32 * -1.0; }
                Leg::Wall { x, from, to, pulls } => {
                    let n = ((t / PULL) as f32).min(pulls - 0.0001).max(0.0);
                    let step = (from - to) / pulls;
                    (self.x, self.y) = (x, from - step * (n.floor() + smooth(n.fract() as f64, 0.38, 1.0) as f32));
                    if u >= 1.0 { self.y = to; }
                }
                Leg::Slide { x, from, to, .. } => (self.x, self.y) = (x, from + (to - from) * (u * u * (1.6 - 0.6 * u))),
                Leg::Fade { to, k, .. } => if t >= FADE { (self.x, self.y, self.k) = (to.0, to.1, k); if let Some(e) = self.errand && let Some(Leg::Fade { act, .. }) = &mut self.leg { *act = e.act; } },
                Leg::Fall => { self.fall(); if !matches!(self.leg, Some(Leg::Fall)) { continue; } }
                Leg::Carried => self.dangle(),
                _ => {}
            }
            if t < long { return; }
            // the next one starts where and when this one ended
            let since = self.since + long;
            if matches!(leg, Leg::Do { .. }) && self.next.is_some() { self.queue.clear(); }
            if matches!(leg, Leg::Lean { .. } | Leg::Leave { .. }) { return self.vanish(); }
            if matches!(leg, Leg::Dizzy) && self.queue.is_empty() { self.queue.push_back((Leg::Do { act: Act::Sit, t: 12.0 }, self.on)); }
            self.pop(since);
        }
    }
    fn keep_in(&mut self) {
        let m = 14.0 * self.k;
        let (l, r) = self.world.screens.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.0[0]), a.1.max(s.0[2])));
        if l < r { self.x = self.x.clamp(l + m, r - m); }
    }
    /// Gravity and a little air, until something is under his feet; the lower edge of the screen is, in the end.
    fn fall(&mut self) {
        let mut left = (self.now - self.solved.max(self.since)).clamp(0.0, 0.25) as f32;
        self.solved = self.now;
        let s = self.k / UNIT;
        while left > 0.0 {
            let dt = left.min(1.0 / 240.0);
            left -= dt;
            self.v.0 *= 1.0 - 1.2 * dt;
            self.v.1 = (self.v.1 + GRAVITY * s * dt).min(FASTEST * s);
            let was = self.y;
            self.x += self.v.0 * dt;
            self.y += self.v.1 * dt;
            self.keep_in();
            let under = self.world.places.iter().filter(|p| !matches!(p.id, Id::Notch | Id::Banner) && self.x > p.l - 4.0 * s && self.x < p.r + 4.0 * s && was <= p.t + 1.0 && self.y >= p.t).min_by(|a, b| a.t.total_cmp(&b.t)).copied();
            let (screen, scale) = self.screen_at(self.x, self.y);
            let hit = under.map(|p| (On::Top(p.id), p.t, p.scale)).or((self.y >= screen[3]).then_some((On::Floor, screen[3], scale)));
            if let Some((on, y, scale)) = hit {
                (self.y, self.on, self.k) = (y, on, unit(scale));
                if let On::Top(id) = on && let Some(p) = self.world.get(id) { self.x = Self::on_place(p, self.x); }
                let hard = self.v.1 > 620.0 * s;
                self.v = (0.0, 0.0);
                (self.leg, self.since) = (Some(if hard { Leg::Dizzy } else { Leg::Land }), self.now);
                self.queue.clear();
                self.queue.push_back((Leg::Do { act: Act::Sit, t: 12.0 }, on));
                return;
            }
        }
    }
    /// Swings under the mouse.
    fn dangle(&mut self) {
        let mut left = (self.now - self.solved.max(self.since)).clamp(0.0, 0.1) as f32;
        self.solved = self.now;
        while left > 0.0 { let dt = left.min(1.0 / 240.0); left -= dt; self.spin += (-110.0 * self.angle.sin() - 5.0 * self.spin) * dt; self.angle = (self.angle + self.spin * dt).clamp(-1.3, 1.3); }
    }
    fn drop_him(&mut self) { self.queue.clear(); self.next = None; self.errand = None; (self.leg, self.since, self.on) = (Some(Leg::Fall), self.now, On::Loose); }

    fn hears(&mut self, e: &Event) {
        match e {
            Event::Places(w) => self.moved(w.clone()),
            Event::Setting(e) => { self.energy = *e; if *e == Energy::Still && self.away() { self.errand = None; self.next = None; self.go_home(); } }
            Event::Dnd(on) => self.dnd = *on,
            Event::Covered(on) => self.covered = *on,
            Event::Field(f) => self.field = *f,
            Event::Music(true) => self.want(Why::Music, 0.0),
            Event::Rain(true) => self.want(Why::Rain, 0.0),
            Event::Low(true) => self.want(Why::Low, 0.0),
            Event::Night(true) => { self.night = true; self.want(Why::Night, 0.0); }
            Event::Music(false) => self.ends(Why::Music), Event::Rain(false) => self.ends(Why::Rain), Event::Low(false) => self.ends(Why::Low),
            Event::Night(false) => { self.night = false; self.ends(Why::Night); }
            Event::Ticked => self.want(Why::Tick, 0.0),
            Event::TimerDone => self.want(Why::Timer, 0.0),
            Event::Message => self.want(Why::Message, 0.0),
            Event::Prayer => self.want(Why::Prayer, 0.0),
            Event::App(x) => self.want(Why::App, *x),
            Event::Idle => {
                let every = match self.energy { Energy::Lively => LIVELY_EVERY, Energy::Calm => CALM_EVERY, Energy::Still => return };
                if self.away() { return; }
                // night began while something kept him from going to bed
                if self.night { return self.want(Why::Night, 0.0); }
                if self.now - self.last_walk < every { return; }
                self.want(Why::Walk, 0.0);
            }
            Event::Click => self.poked(),
            Event::Grab(x, y) => {
                if self.quiet() { return; }
                if !self.away() { self.at_home(); }
                self.k = unit(self.screen_at(*x, *y).1);
                self.queue.clear(); self.errand = None; self.next = None;
                (self.leg, self.since, self.on) = (Some(Leg::Carried), self.now, On::Held);
                (self.x, self.y, self.angle, self.spin) = (*x, *y + 18.0 * self.k, 0.0, 0.0);
            }
            Event::Drag(x, y) => if self.on == On::Held {
                self.k = unit(self.screen_at(*x, *y).1);
                let to = (*x, *y + 18.0 * self.k);
                // his feet stay behind
                self.spin += ((to.0 - self.x) / self.k * 0.22).clamp(-4.0, 4.0);
                (self.x, self.y) = to;
            },
            Event::Drop => if self.on == On::Held {
                let most = 900.0 * self.k / UNIT;
                let v = (self.v.0.clamp(-most, most), self.v.1.clamp(-most, most));
                self.drop_him();
                self.v = v;
                if !self.lively { self.vanish(); }
            },
        }
    }
    /// A small reaction where he is, then on with what he did.
    fn poked(&mut self) {
        if self.quiet() || !self.lively || self.errand.is_some_and(|e| e.why == Why::Prayer) { return; }
        match self.leg {
            None => { self.at_home(); (self.leg, self.since) = (Some(Leg::Do { act: Act::Poke, t: 1.0 }), self.now); self.queue.clear(); }
            Some(Leg::Do { act, t }) if act != Act::Poke && self.on != On::Home => {
                self.queue.push_front((Leg::Do { act, t: (t - (self.now - self.since)).max(1.0) }, self.on));
                (self.leg, self.since) = (Some(Leg::Do { act: Act::Poke, t: 1.0 }), self.now);
            }
            _ => {}
        }
    }
    fn ends(&mut self, why: Why) {
        if self.next.is_some_and(|e| e.why == why) { self.next = None; }
        if self.errand.is_some_and(|e| e.why == why) { self.over(); }
    }

    /// Screens, scaling, a widget dragged or switched off, the dock's coming and going.
    fn moved(&mut self, w: World) {
        if w == self.world { return; }
        let old = std::mem::replace(&mut self.world, w);
        if self.leg.is_none() { return self.at_home(); }
        let gone = |id| self.world.get(id).is_none();
        if self.next.is_some_and(|e| gone(e.id)) { self.next = None; }
        // the ground under his feet
        if let On::Top(id) = self.on {
            match (old.get(id), self.world.get(id)) {
                (Some(a), Some(b)) if a != b => {
                    let share = (self.x - a.l) / (a.r - a.l).max(1.0);
                    let settled = matches!(self.leg, Some(Leg::Do { .. } | Leg::Land | Leg::Dizzy));
                    (self.x, self.y, self.k) = (Self::on_place(b, b.l + share * (b.r - b.l)), b.t, unit(b.scale));
                    // he rides along; a way begun is worked out again
                    self.last.1 = (self.x, self.y);
                    if !settled { self.retry(); }
                    else if let Some(e) = &mut self.errand { if e.id == id { e.x = self.x; } }
                    return;
                }
                (_, None) => {
                    // a window came over it: he does not walk about on what somebody works in
                    if !self.lively || id == Id::Dock || self.world.over.contains(&id) { return self.vanish(); }
                    self.v = (0.0, 0.0);
                    return self.drop_him();
                }
                _ => {}
            }
        }
        if self.on == On::Home && matches!(self.leg, Some(Leg::Do { .. })) { return self.at_home(); }
        if matches!(self.leg, Some(Leg::Lean { .. })) { if gone(Id::Banner) { self.vanish(); } return; }
        if self.world.home.shut && !old.home.shut && self.errand.is_none() && matches!(self.leg, Some(Leg::Air { .. } | Leg::Hang { .. } | Leg::Haul { .. } | Leg::Crouch)) { return self.leave(); }
        if matches!(self.leg, Some(Leg::Leave { .. })) { return; }
        // under way: did anything on it change?
        if let Some(e) = self.errand {
            if gone(e.id) { self.errand = None; if self.on == On::Held || matches!(self.leg, Some(Leg::Fall)) { return; } return self.go_home(); }
            if old.get(e.id) != self.world.get(e.id) || self.near_home(&old) { self.retry(); }
        } else if !matches!(self.leg, Some(Leg::Carried | Leg::Fall | Leg::Do { .. } | Leg::Dizzy)) && self.near_home(&old) { self.go_home(); }
    }
    /// The notch moved while he holds on to it or jumps at it. (That it opened or shut is told apart.)
    fn near_home(&self, old: &World) -> bool {
        let still = Home { shut: self.world.home.shut, ..old.home };
        still != self.world.home && (self.errand.is_none() || matches!(self.leg, Some(Leg::Haul { .. } | Leg::Hang { .. })))
    }
    /// The same errand from where he is now.
    fn retry(&mut self) {
        let Some(mut e) = self.errand else { return self.go_home() };
        let Some(p) = self.world.get(e.id) else { self.errand = None; return self.go_home() };
        e.x = if e.why == Why::App { Self::on_place(p, e.x) } else if e.why == Why::Night { p.r - 42.0 * p.scale } else { self.end_of(p) };
        if e.why == Why::Prayer { if let Some((id, x)) = self.by_prayer() { (e.id, e.x) = (id, x); } }
        self.set_off(e);
    }
}
