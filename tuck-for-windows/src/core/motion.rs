//! How the dock moves, without Windows. No timers, no threads: whoever draws says what time it is and what happened,
//! and gets back where everything is. Across: from the middle of the screen, so nothing jumps when the bar changes width.
use super::{dock::*, spring::{MAX_STEP, PRESS, Preset, Spring}};

/// The launcher's name in `Press`.
pub const START_ID: &str = "";
/// One hop, in seconds; twelve of them are the longest wait.
pub const HOP: f64 = BOUNCE_FOR / 12.0;
pub const BOUNCE_FOR: f64 = 8.0;
pub const HOP_HIGH: f32 = 22.0;
/// How much an icon gives when it is pressed, and how long a quick click still shows.
pub const PRESSED: f32 = 0.07;
const SHOW_PRESS: f64 = 0.09;
/// An icon in the hand is this much above the others.
pub const HELD_UP: f32 = 8.0;
/// From the bottom of the screen to the bar when it has slid away.
pub const GONE: f32 = -(BAR + 4.0);
/// A longer pause than this is a PC that slept.
const LONGEST: f64 = 1.0;

const SLIDE_IN: Preset = Preset::new(330.0, 27.6); // ratio 0.76: a few pixels past, and back
const SLIDE_OUT: Preset = Preset::new(420.0, 41.0);
const SWELL: Preset = Preset::new(520.0, 42.0);
const PLACE: Preset = Preset::new(520.0, 32.0); // ratio 0.7: springs into its place
const SOFT: Preset = Preset::new(400.0, 40.0); // no overshoot: dots, shrinking, the width
const PUSH: Preset = Preset::new(1600.0, 80.0);

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    /// The pins in their order: at the start and whenever they change.
    Pins(&'a [&'a str]),
    /// How many of the next `Pins` are pinned; the rest only run, after a second line, and are not carried.
    Kept(usize),
    /// What `dock::stand` decided.
    Stands(Stand),
    /// The middle of the wave, from the bar's own left corner at rest; None: no wave.
    Wave(Option<f32>),
    Press(&'a str),
    Release,
    /// The app is being started: it hops until `Running(id, true)` or for 8 seconds.
    Launch(&'a str),
    Running(&'a str, bool),
    /// It asks for attention: one hop.
    Hop(&'a str),
    /// The icon is in the hand, the pointer here, from the bar's left corner.
    Drag(&'a str, f32),
    /// Let go: it takes its new place.
    Drop,
    /// The drag is off: back to where it was.
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub id: String,
    /// Its middle, from the middle of the screen.
    pub x: f32,
    /// How far its foot is above its resting place (a hop, or in the hand).
    pub lift: f32,
    pub scale: f32,
    pub opacity: f32,
    /// How much of the running dot, under `x`.
    pub dot: f32,
    pub held: bool,
    /// Unpinned and shrinking: keep its picture until it is out of the list.
    pub leaving: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// From the bottom of the screen to the bar.
    pub up: f32,
    /// The bar's ends, from the middle of the screen, stretched by the wave.
    pub left: f32,
    pub right: f32,
    pub opacity: f32,
    /// The line after the launcher and the launcher's middle, from the middle of the screen.
    pub line: f32,
    /// The line before the apps that only run.
    pub split: Option<f32>,
    pub start: f32,
    /// The launcher under a finger.
    pub start_scale: f32,
    /// The one in the hand is the last: draw them in this order.
    pub icons: Vec<Icon>,
    /// This picture is not the last one, or more are coming.
    pub draw: bool,
    /// Come again with the next frame. False: wait for an event.
    pub again: bool,
    /// Slid away: the window need not be there.
    pub unseen: bool,
}

struct One { id: String, x: Spring, dot: Spring, life: Spring, up: Spring, press: Spring, bounce: Option<(f64, f64)>, pressed_at: f64, leaving: bool }
impl One {
    fn new(id: &str, x: f64) -> Self {
        Self { id: id.into(), x: Spring::new(x, PLACE, 0.15), dot: Spring::new(0.0, SOFT, 0.004), life: Spring::new(1.0, SOFT, 0.004), up: Spring::new(0.0, PLACE, 0.01), press: Spring::new(0.0, PRESS, 0.008), bounce: None, pressed_at: 0.0, leaving: false }
    }
    fn springs(&mut self) -> [&mut Spring; 5] { [&mut self.x, &mut self.dot, &mut self.life, &mut self.up, &mut self.press] }
}

/// The icon in the hand: the pointer, and how far the icon still is from being under it.
struct Hand { id: String, at: f32, off: Spring }

pub struct Motion {
    icons: Vec<One>,
    /// Pins that are not leaving.
    n: usize,
    kept: usize,
    up: Spring, stand: Stand, wide: Spring,
    /// 0 no wave, 1 the whole wave; where its middle is, and what is left of the way there.
    much: Spring, mouse: f32, slide: Spring, waving: bool,
    start: Spring, start_at: f64,
    hand: Option<Hand>,
    now: f64, born: bool, again: bool,
    frame: Frame,
}

fn end(s: &mut Spring) { let t = s.target(); s.snap(t); }
/// `to`, and a press that was too short to be seen is held for a moment.
fn release(s: &mut Spring, since: f64) { if s.target() != 0.0 { s.preset = PRESS; s.to_after(0.0, SHOW_PRESS - since); } }
fn push_down(s: &mut Spring) { s.preset = PUSH; s.to(1.0); }

impl Motion {
    pub fn new(stand: Stand) -> Self {
        let up = Self::height(stand) as f64;
        Self { icons: vec![], n: 0, kept: usize::MAX, up: Spring::new(up, SLIDE_IN, 0.3), stand, wide: Spring::new(wide(0) as f64, SOFT, 0.15),
            much: Spring::new(0.0, SWELL, 0.004), mouse: 0.0, slide: Spring::new(0.0, SWELL, 0.15), waving: false,
            start: Spring::new(0.0, PRESS, 0.008), start_at: 0.0, hand: None, now: 0.0, born: false, again: false, frame: Frame::default() }
    }
    pub fn frame(&self) -> &Frame { &self.frame }
    fn height(s: Stand) -> f32 { match s { Stand::Rest => GAP, Stand::Lifted => LIFT, Stand::Gone => GONE } }
    /// The middle of this slot, from the middle of the screen.
    fn slot(&self, n: usize) -> f32 { x_of(n, self.kept, self.n) + ICON / 2.0 - self.width() / 2.0 }
    fn width(&self) -> f32 { wide_of(self.kept, self.n) }
    fn one(&mut self, id: &str) -> Option<&mut One> { self.icons.iter_mut().find(|o| o.id == id && !o.leaving) }

    /// `now`: seconds from any fixed moment, never backwards. `lively`: Windows' "animation effects" switch.
    pub fn step(&mut self, now: f64, lively: bool, events: &[Event]) -> &Frame {
        let mut dt = if self.born { (now - self.now).clamp(0.0, LONGEST) } else { 0.0 };
        // after a rest the time that went by is not motion
        if !self.again { dt = dt.min(1.0 / 60.0); }
        self.now = now;
        for e in events { self.hears(e); }
        self.born = true;
        self.aim();
        if lively { self.advance(dt); self.follow(dt); } else { self.finish(); }
        if self.stand == Stand::Gone && self.up.settled() { self.finish_all_but_hops(); }
        self.icons.retain(|o| !(o.leaving && o.life.settled() && o.life.value == 0.0));
        self.picture(lively)
    }

    fn hears(&mut self, e: &Event) {
        let now = self.now;
        match *e {
            Event::Kept(k) => self.kept = k,
            Event::Pins(ids) => self.pins(ids),
            Event::Stands(s) if s != self.stand => {
                self.stand = s;
                self.up.preset = if s == Stand::Gone { SLIDE_OUT } else { SLIDE_IN };
                self.up.to(Self::height(s) as f64);
            }
            Event::Stands(_) => {}
            Event::Wave(Some(x)) => {
                let new = x - self.width() / 2.0;
                if !self.waving {
                    // back before the wave was gone: it travels to the new place
                    let old = self.mouse + self.slide.value as f32;
                    if self.much.value > 0.01 { self.slide.snap((old - new) as f64); self.slide.to(0.0); } else { self.slide.snap(0.0); }
                }
                self.mouse = new; self.waving = true; self.much.to(1.0);
            }
            Event::Wave(None) => { self.waving = false; self.much.to(0.0); }
            Event::Press(START_ID) => { push_down(&mut self.start); self.start_at = now; }
            Event::Press(id) => if let Some(o) = self.one(id) { push_down(&mut o.press); o.pressed_at = now; },
            Event::Release => { release(&mut self.start, now - self.start_at); for o in &mut self.icons { release(&mut o.press, now - o.pressed_at); } }
            Event::Launch(id) => if let Some(o) = self.one(id) {
                // already hopping: it keeps its beat and waits anew
                let from = o.bounce.map_or(now, |b| b.0);
                o.bounce = Some((from, from + ((now - from + BOUNCE_FOR) / HOP - 1e-6).ceil() * HOP));
            },
            Event::Hop(id) => if let Some(o) = self.one(id) && o.bounce.is_none() { o.bounce = Some((now, now + HOP)); },
            Event::Running(id, on) => if let Some(o) = self.one(id) {
                o.dot.to(on as u8 as f64);
                // the hop under way is finished
                if on && let Some((from, to)) = o.bounce { o.bounce = Some((from, to.min(from + ((now - from) / HOP - 1e-6).ceil().max(1.0) * HOP))); }
            },
            Event::Drag(id, x) => {
                let at = x - self.width() / 2.0;
                if self.hand.as_ref().is_none_or(|h| h.id != id) {
                    let Some(o) = self.one(id) else { return };
                    let mut off = Spring::new(o.x.value - at as f64, PLACE.calm(), 0.15); off.to(0.0);
                    release(&mut o.press, SHOW_PRESS);
                    self.hand = Some(Hand { id: id.into(), at, off });
                }
                if let Some(h) = &mut self.hand { h.at = at; }
                self.waving = false; self.much.to(0.0);
            }
            Event::Drop => if let Some(h) = self.hand.take() {
                let live: Vec<usize> = (0..self.icons.len()).filter(|n| !self.icons[*n].leaving).collect();
                let Some(from) = live.iter().position(|n| self.icons[*n].id == h.id) else { return };
                let to = drop_at(self.kept.min(self.n), h.at + self.width() / 2.0);
                let mut l: Vec<One> = vec![];
                let mut gone: Vec<One> = vec![];
                for o in std::mem::take(&mut self.icons) { if o.leaving { gone.push(o) } else { l.push(o) } }
                moved(&mut l, from, to);
                gone.append(&mut l); self.icons = gone;
            },
            Event::Cancel => self.hand = None,
        }
    }

    fn pins(&mut self, ids: &[&str]) {
        let mut old = std::mem::take(&mut self.icons);
        self.n = ids.len();
        let mut new: Vec<One> = ids.iter().enumerate().map(|(n, id)| match old.iter().position(|o| o.id == *id) {
            Some(at) => { let mut o = old.swap_remove(at); o.leaving = false; o.life.to(1.0); o }
            None => { let mut o = One::new(id, self.slot(n) as f64); if self.born { o.life.snap(0.0); o.life.to(1.0); } o }
        }).collect();
        for mut o in old { o.leaving = true; o.life.to(0.0); o.bounce = None; o.dot.to(0.0); new.insert(0, o); }
        self.icons = new;
        if self.hand.as_ref().is_some_and(|h| !ids.contains(&h.id.as_str())) { self.hand = None; }
        self.wide.to(self.width() as f64);
        if !self.born { end(&mut self.wide); }
    }

    /// Where every icon is headed.
    fn aim(&mut self) {
        let from = self.hand.as_ref().and_then(|h| self.icons.iter().filter(|o| !o.leaving).position(|o| o.id == h.id));
        let to = self.hand.as_ref().map(|h| drop_at(self.kept.min(self.n), h.at + self.width() / 2.0));
        let mut n = 0;
        for i in 0..self.icons.len() {
            if self.icons[i].leaving { continue; }
            // the others make room for the one in the hand
            let slot = match (from, to) { (Some(f), Some(t)) if n != f && n < self.kept => { let m = if n > f { n - 1 } else { n }; if m >= t { m + 1 } else { m } } _ => n };
            let at = self.slot(slot) as f64;
            let held = from == Some(n);
            let o = &mut self.icons[i];
            o.up.to(held as u8 as f64);
            if !held { o.x.to(at); }
            n += 1;
        }
    }

    fn advance(&mut self, mut left: f64) {
        while left > 0.0 {
            let dt = left.min(MAX_STEP);
            left -= dt;
            for s in [&mut self.up, &mut self.wide, &mut self.much, &mut self.slide, &mut self.start] { s.step(dt); }
            let held = self.hand.as_mut().map(|h| { h.off.step(dt); h.id.clone() });
            for o in &mut self.icons {
                let in_hand = held.as_deref() == Some(&o.id);
                for (n, s) in o.springs().into_iter().enumerate() { if !(in_hand && n == 0) { s.step(dt); } }
            }
        }
    }

    /// The one in the hand goes with the pointer, and keeps that speed when it is let go.
    fn follow(&mut self, dt: f64) {
        let half = self.wide.value as f32 / 2.0 - ICON / 2.0;
        if let Some(h) = &self.hand {
            let at = (h.at + h.off.value as f32).clamp(-half.max(0.0), half.max(0.0)) as f64;
            if let Some(o) = self.icons.iter_mut().find(|o| o.id == h.id) {
                let v = if dt > 0.0 && self.again { ((at - o.x.value) / dt).clamp(-900.0, 900.0) } else { 0.0 };
                o.x.snap(at); o.x.kick(v);
            }
        }
    }

    /// Everything where it is headed.
    fn finish(&mut self) { self.finish_all_but_hops(); for o in &mut self.icons { o.bounce = None; } }
    fn finish_all_but_hops(&mut self) {
        for s in [&mut self.up, &mut self.wide, &mut self.much, &mut self.slide, &mut self.start] { end(s); }
        if let Some(h) = &mut self.hand { end(&mut h.off); }
        let width = self.width();
        for o in &mut self.icons {
            for s in o.springs() { end(s); }
            if let Some(h) = &self.hand && h.id == o.id { let half = (width - ICON).max(0.0) / 2.0; o.x.snap(h.at.clamp(-half, half) as f64); }
        }
    }

    fn picture(&mut self, lively: bool) -> &Frame {
        let now = self.now;
        let (much, mouse) = (self.much.value as f32, self.mouse + self.slide.value as f32);
        let half = self.wide.value as f32 / 2.0;
        let split = (self.kept > 0 && self.n > self.kept).then(|| { let x = -half + x_of(self.kept, self.kept, self.n) - (STEP - ICON + SPLIT) / 2.0; x + pushed(x - mouse, much) });
        let unseen = self.stand == Stand::Gone && self.up.settled();
        let held = self.hand.as_ref().map(|h| h.id.as_str());
        let mut hopping = false;
        let mut icons: Vec<Icon> = self.icons.iter_mut().map(|o| {
            if o.bounce.is_some_and(|b| now >= b.1) || !lively { o.bounce = None; }
            let hop = o.bounce.map_or(0.0, |(from, _)| { hopping = true; let p = ((now - from) / HOP).fract() as f32; HOP_HIGH * 4.0 * p * (1.0 - p) });
            let (x, up) = (o.x.value as f32, o.up.value as f32);
            let far = x - mouse;
            let life = (o.life.value as f32).clamp(0.0, 1.0);
            Icon { id: o.id.clone(),
                // the one in the hand is not pushed aside
                x: x + pushed(far, much) * (1.0 - up).clamp(0.0, 1.0),
                lift: hop + HELD_UP * up, scale: grown(far, much) * life * (1.0 - PRESSED * o.press.value as f32), opacity: life,
                dot: (o.dot.value as f32).clamp(0.0, 1.0) * life, held: held == Some(&o.id), leaving: o.leaving }
        }).collect();
        icons.sort_by_key(|i| i.held);
        let moving = self.hand.as_ref().is_some_and(|h| !h.off.settled())
            || [&self.up, &self.wide, &self.much, &self.slide, &self.start].iter().any(|s| !s.settled())
            || self.icons.iter().any(|o| [&o.x, &o.dot, &o.life, &o.up, &o.press].iter().any(|s| !s.settled()));
        let again = !unseen && (moving || hopping);
        let up = self.up.value as f32;
        let mut f = Frame { up, left: -half + pushed(-half - mouse, much), right: half + pushed(half - mouse, much),
            opacity: ((up - GONE) / (0.5 * (GAP - GONE))).clamp(0.0, 1.0),
            line: -half + 90.0 + pushed(-half + 90.0 - mouse, much), start: -half + pushed(-half - mouse, much) + START,
            start_scale: 1.0 - PRESSED * self.start.value as f32, split, icons, draw: false, again, unseen, };
        f.draw = !unseen && (again || Frame { draw: self.frame.draw, again: self.frame.again, ..f.clone() } != self.frame);
        self.again = again;
        self.frame = f;
        &self.frame
    }
}
