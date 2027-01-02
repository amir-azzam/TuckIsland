//! The island: folded pill, things that pop out of it, and the open pages. Everything moves on springs.
use super::{app::*, gfx::*, kit::{self, color::*, id, Memory, Ui}, notch, pages::{self, Page}, slot::{self, Character, Look}, window::{self, Input, Scene, H, W}};
use super::out::{self, Out};
use crate::core::{hand::{Hand, Touch}, life::{Energy, Event as Trip, Home, Id, Place, Widget, World}, reasons::{Reasons, Stand}};
use crate::{bus::{Event, Image, Inbox}, core::{cursor::{CursorYield, Look as Glance}, duck::{Do, Duck}, mood::{AWAY_AFTER, Mood, Moods, Signals}, spring::*}, data::{self, claude, settings::{Dots, KnownApp, Page as Name, Shape, Shows, Side}, timer::Ring}, sys::control::Session};
use std::{collections::VecDeque, time::{Duration, Instant}};
use windows::Win32::{Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM}, UI::WindowsAndMessaging::*};

/// The folded pill without its character, who brings his own width (`Character::width`).
const PILL: f32 = 95.0;
const LIVE: f32 = 133.0;
/// Something with a name: a voice note, a download.
const NAMED: f32 = 196.0;
/// Music and a timer.
const BOTH: f32 = 170.0;
/// All of these, and the levels and statuses that come out of them.
const SLIM: f32 = 32.0;
/// Folded on the left or right edge it stands upright.
const UPRIGHT: (f32, f32) = (44.0, 128.0);
const PAD: f32 = 16.0;
const RADIUS: f32 = 24.0;
/// A figure or a short line in the slim island.
const FIGURE: Text = Text::new(14.0, TEXT).medium();
const OPEN_AFTER: Duration = Duration::from_millis(130);
/// Pixels a second. Nobody aims at a small pill this fast.
const CROSSING: f64 = 260.0;
const FOLD_AFTER: Duration = Duration::from_millis(420);
/// It floats this far from its edge.
const GAP: f32 = 14.0;
/// So near the mouse must be for his eyes to follow it.
const EYES: f32 = 240.0;
/// How far past the outline the mouse still counts as staying.
const NEAR: f32 = 18.0;
const LEVEL_FOR: Duration = Duration::from_millis(1600);
const STATUS_FOR: Duration = Duration::from_millis(2400);
const TIDY: Duration = Duration::from_secs(6);
const LINGERS: Duration = Duration::from_secs(45);
const POP_FOR: Duration = Duration::from_millis(4800);
/// The notch lies where windows have their title bars and tabs: a mouse on its way there must rest a little longer.
const NOTCH_AFTER: Duration = Duration::from_millis(170);
const NOTCH_FOLD_AFTER: Duration = Duration::from_millis(200);
/// And it must rest there, not only slow down: the notch lies on the way.
const NOTCH_CROSSING: f64 = 110.0;
/// A page that goes with the notch fades before the tab is back.
const GOING: f32 = 0.11;
/// Letters and signs in the tab.
const SMALL_FIGURE: Text = Text::new(12.0, TEXT).medium();
/// Tuck in the notch: larger than the tab, or nobody could read his face. The whole hat is on the screen, so he
/// sits a little below the tab's foot and holds on to it.
const HIS: f32 = 32.0;
const LOW: f32 = 6.0;
/// The empty part of his stage at the right lies beyond the tab.
const HANGS: f32 = 7.0;

/// From one page to the next, as in Tuck Island; there sideways, here up and down like the dots and the wheel.
const SLIDE: f32 = 0.18;
/// How long the name of a page stands beside its dot after a turn, and then takes to go.
const NAMED_FOR: f32 = 0.9;
const NAME_GOES: f32 = 0.18;
/// The page that goes: first itself, then a picture of it.
struct Slide { from: Instant, /** 1: the new one comes from below */ by: f32, old: Option<(Box<dyn Page>, f32)>, was: Option<Picture> }
impl Slide { fn at(&self) -> f32 { let t = (self.from.elapsed().as_secs_f32() / SLIDE).min(1.0); 1.0 - (1.0 - t).powi(3) } }

#[derive(Clone, Debug, PartialEq)]
enum View { Page(Name), Settings, /** the picker: a picture of each, on or off */ Widgets, Command, /** behind the notch's four dots */ Quick, /** the call that goes on; the notch only */ Call }

#[derive(Clone, Debug)]
enum Pop {
    /// The volume or the brightness changed: glyph, how much.
    Level(char, f32),
    /// Slim: a glyph and a value in a colour, a name between them (the charger, a Bluetooth device).
    Status(char, Color, String, String),
    /// `from`: the app's name.
    Notice { app: String, from: String, id: u32, at: chrono::DateTime<chrono::Local>, title: String, body: String, icon: Option<Image> },
    Ring(Ring),
    Downloaded(std::path::PathBuf),
    /// A recording is over: what became of it, and the film.
    Filmed(&'static str, std::path::PathBuf),
    /// A glyph and a line (a drop landed, Claude finished).
    Say(char, String, String),
}
impl Pop {
    /// Stays until answered.
    fn waits(&self) -> bool { matches!(self, Pop::Ring(Ring::Alarm(_) | Ring::Reminder { .. } | Ring::Countdown { .. })) }
}

#[derive(Clone, Debug, PartialEq)]
enum Mode { Folded, Pop, Open(View) }

struct Drag { from: (f32, f32), moved: bool }

/// The page the notch folds away: first itself, then a picture of it.
struct Going { from: Instant, old: Option<(View, Box<dyn Page>)>, tall: f32, was: Option<Picture> }
impl Going { fn at(&self) -> f32 { (self.from.elapsed().as_secs_f32() / GOING).min(1.0) } }

/// Everything only the notch has.
struct Notch {
    /** how wide the tab wants to be: known once its words are measured */ wide: f32, /** where the language stands: from the right end, and its width */ language: Option<(f32, f32)>, /** the square that ends a recording: from the left end */ stop: Option<(f32, f32)>,
    /** the colour now, the one before it, and how far from one to the other */ tint: (Color, Color), blend: Spring, /** colours of pictures already looked at */ known: Vec<(Image, Color)>,
    going: Option<Going>, /** the line of the song in the tab, and since when */ line: (String, Option<Instant>),
}
impl Default for Notch { fn default() -> Self { Self { wide: notch::NARROW, language: None, stop: None, tint: (notch::QUIET, notch::QUIET), blend: Spring::new(1.0, Preset::of(0.35, 1.0), FRACTION), known: vec![], going: None, line: Default::default() } } }

pub struct Island {
    /** Tuck away from here, what sends him, and what he was told last */ out: Out, reasons: Reasons, trip: Vec<Trip>, world: World, over_them: Vec<Id>, typed: Option<[f32; 4]>, was_away: bool, /** the mouse on him while he sits here */ grip: Hand,
    /** on the desktop */ widgets: crate::widgets::board::Board, pub app: App, inbox: Option<Inbox>, hwnd: HWND, mem: Memory, mode: Mode, last: Name,
    w: Spring, h: Spring, squash: Spring, fade: Spring, body: Spring,
    page: Option<(View, Box<dyn Page>)>, pop: Option<Pop>, queue: VecDeque<Pop>, pop_until: Option<Instant>, ring_again: Option<Instant>, ring_until: Option<Instant>,
    sure: Option<Session>, over: bool, open_at: Option<Instant>, fold_at: Option<Instant>, drag: Option<Drag>,
    duck: Duck, moods: Moods, slot: Box<dyn Character>, mouse: (f32, f32), aside: CursorYield, game: bool, hidden: bool, dropping: bool,
    /** when the mode last changed: a click aimed at what was there before must not land on what came */ changed: Instant,
    /** an open page a ring covered; it comes back with what was typed */ back: Option<View>, /** a click on the background keeps it open */ pinned: bool, /** the largest outline since it opened: a smaller page must not slip away from under the mouse */ room: Rect, /** a Claude request nobody has seen yet */ asked: bool, was_busy: bool, wheel: f32,
    listening: bool, keyboard: bool, dirty: bool, /** see `TIDY` */ busy_until: Option<Instant>, frames: u64, /** the notice has more than two lines */ long: bool, /** when music was last heard; paused, it stays in the pill a while */ heard: Option<Instant>, lingers: bool, /** the pop-out tells what a drop will do */ preview: bool, /** opened from the menu or by a key: it waits for the mouse, wherever that is */ called: bool, next_frame: Option<Instant>, minute: i64,
    slide: Option<Slide>, /** which way the wheel turned, where the list starts over */ turned: Option<f32>, /** since when the page's name shows */ named: Option<Instant>, n: Notch,
}

fn ms(n: u64) -> Duration { Duration::from_millis(n) }

impl Island {
    pub fn new(app: App, inbox: Option<Inbox>, hwnd: HWND) -> Self {
        let last = app.settings.shown().next().unwrap_or(Name::Media);
        Self { out: Out::new(hwnd), reasons: Default::default(), trip: vec![], world: Default::default(), over_them: vec![], typed: None, was_away: false, grip: Default::default(), widgets: Default::default(), app, inbox, hwnd, mem: Memory::default(), mode: Mode::Folded, last, w: Spring::new(12.0, WIDTH, PX), h: Spring::new(12.0, HEIGHT, PX), squash: Spring::new(1.0, JELLY, SCALE),
            fade: Spring::new(1.0, Preset::of(0.3, 1.0), FRACTION), body: Spring::new(1.0, Preset::of(0.34, 1.0), FRACTION), page: None, pop: None, queue: VecDeque::new(), pop_until: None, ring_again: None, ring_until: None,
            sure: None, over: false, open_at: None, fold_at: None, drag: None, duck: Duck::default(), moods: Moods::default(), slot: slot::character(), mouse: (0.0, 0.0), aside: CursorYield::default(), game: false, hidden: false, dropping: false,
            changed: Instant::now(), back: None, pinned: false, room: Rect::default(), asked: false, was_busy: false, wheel: 0.0, listening: false, keyboard: false, dirty: true, busy_until: None, frames: 0, long: false, heard: None, lingers: false, preview: false, called: false, next_frame: None, minute: -1, slide: None, turned: None, named: None, n: Notch::default() }
    }

    fn clock_ms(&self) -> u64 { (self.app.secs() * 1000.0) as u64 }
    fn near(&self, d: f32) -> bool { self.shape().inset(-d).contains(self.mouse.0, self.mouse.1) }
    /// The notch is joined to the top edge; the island may be anywhere.
    fn side(&self) -> Side { if self.app.notch() { Side::Top } else { self.app.settings.position.side } }
    fn gap(&self) -> f32 { if self.app.notch() { 0.0 } else { GAP } }
    fn covers(&self, x: f32, y: f32) -> bool { if self.app.notch() { notch::on(self.shape(), x, y) } else { in_rounded(self.shape(), self.radius(), x, y) } }
    fn open_after(&self) -> Duration { if self.app.notch() { NOTCH_AFTER } else { OPEN_AFTER } }
    fn fold_after(&self) -> Duration { if self.app.notch() { NOTCH_FOLD_AFTER } else { FOLD_AFTER } }
    fn upright(&self) -> bool { matches!(self.side(), Side::Left | Side::Right) }
    /// Music and a timer share the pill.
    fn both(&self) -> bool { self.app.playing() && self.timer().is_some() && self.app.audio.voice.is_none() }
    fn live(&self) -> bool { self.lingers || self.app.audio.voice.is_some() || self.app.media.current.as_ref().is_some_and(|t| t.playing) || self.app.timers.countdown.is_some() || self.app.timers.pomodoro.is_some() || self.app.timers.stopwatch.since.is_some() || !self.app.downloads.active.is_empty() }

    /// The outline now, in the canvas.
    fn shape(&self) -> Rect {
        let (w, h) = ((self.w.value as f32).max(0.0), (self.h.value as f32).max(0.0));
        match self.side() {
            Side::Top => Rect::new((W - w) / 2.0, self.gap(), w, h), Side::Bottom => Rect::new((W - w) / 2.0, H - GAP - h, w, h),
            Side::Left => Rect::new(GAP, (H - h) / 2.0, w, h), Side::Right => Rect::new(W - GAP - w, (H - h) / 2.0, w, h),
        }
    }
    /// 16 for the slim ones, 20 for a notice, 24 for a card, and between them while it grows.
    fn radius(&self) -> f32 { let r = self.shape(); let s = r.w.min(r.h); (s / 2.0).min(16.0 + (s - SLIM).max(0.0) * 0.1).min(RADIUS) }

    fn goal(&self) -> (f32, f32) {
        if self.app.notch() {
            return match &self.mode {
                Mode::Folded => (self.n.wide, notch::TAB),
                Mode::Pop => match &self.pop { Some(Pop::Level(..)) => (248.0, 34.0), Some(Pop::Status(..)) => (264.0, 34.0), Some(Pop::Say(..) | Pop::Downloaded(_) | Pop::Filmed(..)) => (344.0, 56.0), Some(Pop::Ring(_)) => (344.0, 118.0), _ => (notch::WIDE, if self.long { 102.0 } else { 70.0 }) },
                Mode::Open(_) => (notch::WIDE, notch::HEAD + notch::FOOT + if self.sure.is_some() { 88.0 } else { self.page.as_ref().map_or(pages::CARD, |p| p.1.notch_height(&self.app).clamp(60.0, pages::MAX_HEIGHT)) }),
            };
        }
        match &self.mode {
            Mode::Folded if self.upright() => UPRIGHT,
            Mode::Folded => {
                let w = if self.both() { BOTH } else if self.app.audio.voice.is_some() || self.live() && !self.app.playing() && !self.lingers && self.timer().is_none() { NAMED } else if self.live() { LIVE } else { PILL };
                (w + self.status_wide() + self.slot.width(self.mood()) * SLIM / 36.0, SLIM)
            }
            Mode::Pop => match &self.pop { Some(Pop::Level(..)) => (248.0, SLIM), Some(Pop::Status(..)) => (264.0, SLIM), Some(Pop::Say(..) | Pop::Downloaded(_) | Pop::Filmed(..)) => (344.0, 48.0), Some(Pop::Ring(_)) => (344.0, 112.0), _ => (344.0, if self.long { 98.0 } else { 72.0 }) },
            Mode::Open(v) => {
                let page = if self.sure.is_some() { pages::CARD } else { self.page.as_ref().map_or(pages::CARD, |p| p.1.height(&self.app).clamp(pages::CARD, pages::MAX_HEIGHT)) };
                let _ = v;
                (pages::WIDTH, page + 2.0 * PAD)
            }
        }
    }
    /// Sends the springs to the goal; which side goes first makes it open sideways and fold upwards.
    fn aim(&mut self) {
        let (w, h) = self.goal(); let (w, h) = (w as f64, h as f64);
        if (w - self.w.target()).abs() < 0.5 && (h - self.h.target()).abs() < 0.5 { return; }
        let grows = h > self.h.target();
        if self.app.notch() {
            // a third of a second, both ways, and no bounce to speak of
            let p = if grows { Preset::of(0.33, 0.88) } else { Preset::of(0.30, 1.0) };
            self.w.preset = p; self.h.preset = p;
            if lively() { self.w.to(w); self.h.to(h); } else { self.w.snap(w); self.h.snap(h); }
            self.dirty = true;
            return;
        }
        self.w.preset = WIDTH;
        self.h.preset = if grows { HEIGHT } else { HEIGHT_FOLDING };
        let both = (w - self.w.target()).abs() > 40.0 && (h - self.h.target()).abs() > 40.0;
        if grows { self.w.to(w); self.h.to_after(h, if both { 0.05 } else { 0.0 }); } else { self.h.to(h); self.w.to_after(w, if both { 0.05 } else { 0.0 }); }
        self.dirty = true;
    }

    fn go(&mut self, m: Mode) {
        if self.mode == m { return; }
        let (turned, tall) = (self.turned.take(), self.goal().1);
        let fades = self.app.notch() && m == Mode::Folded && lively();
        self.n.going = None;
        self.slide = None;
        if let Some((_, p)) = &mut self.page { p.leaving(&mut self.app); }
        self.mem.forget();
        self.sure = None;
        self.changed = Instant::now();
        self.wheel = 0.0;
        if !matches!(m, Mode::Open(_)) { self.pinned = false; self.room = Rect::default(); }
        let back = self.back.take();
        if let Mode::Open(v) = &m {
            if self.page.as_ref().is_none_or(|p| p.0 != *v) {
                let mut p = match v { View::Page(n) => { self.last = *n; pages::page(*n) } View::Settings => pages::settings(), View::Widgets => pages::widgets(), View::Command => pages::command(), View::Quick => pages::quick(), View::Call => pages::call() };
                p.shown(&mut self.app);
                let old = self.page.replace((v.clone(), p));
                if let (Mode::Open(View::Page(a)), View::Page(b), Some((_, old)), true) = (&self.mode, v, old, lively()) {
                    let at = |n: &Name| self.app.settings.shown().position(|p| p == *n);
                    let by = turned.unwrap_or(if at(b) > at(a) { 1.0 } else { -1.0 });
                    self.slide = Some(Slide { from: Instant::now(), by, old: Some((old, tall)), was: None });
                }
            } else if back.as_ref() != Some(v) { if let Some(p) = &mut self.page { p.1.shown(&mut self.app); } }
        }
        if m == Mode::Folded {
            let old = self.page.take(); self.slide = None; self.fold_at = None;
            if fades && let (Some(old), Mode::Open(_)) = (old, &self.mode) { self.n.going = Some(Going { from: Instant::now(), old: Some(old), tall, was: None }); }
        }
        if m == Mode::Pop { self.back = back.or(match &self.mode { Mode::Open(v) => Some(v.clone()), _ => None }); }
        self.mode = m;
        if self.slide.is_some() || self.app.notch() && !lively() { self.body.snap(1.0); } else { self.body.snap(0.0); if self.n.going.is_some() { self.body.to_after(1.0, GOING as f64); } else { self.body.to(1.0); } }
        self.dirty = true;
    }
    /// What it opens on: the music that plays, the timer that runs, else the clock; what the user hid gives way to the page he was on.
    fn first(&self) -> Name {
        let t = &self.app.timers;
        let now = if self.app.playing() { Name::Media } else if t.countdown.is_some() || t.pomodoro.is_some() || t.stopwatch.since.is_some() { Name::Timers } else { Name::Home };
        if self.app.settings.shown().any(|p| p == now) { now } else { self.last }
    }
    pub fn open(&mut self, name: Option<Name>) { if name.is_none() && self.app.notch() && self.app.call.is_some() { return self.go(Mode::Open(View::Call)); } let n = name.unwrap_or_else(|| self.first()); self.go(Mode::Open(View::Page(n))); }
    fn turn(&mut self, by: i32) {
        let all: Vec<Name> = self.app.settings.shown().collect();
        let here = match &self.mode { Mode::Open(View::Page(n)) => Some(*n), Mode::Open(View::Quick) if by > 0 => all.last().copied(), Mode::Open(View::Quick) => all.first().copied(), Mode::Open(View::Call) if by > 0 => all.last().copied(), Mode::Open(View::Call) => all.first().copied(), _ => None };
        if let (Some(n), false) = (here, all.is_empty()) {
            let at = all.iter().position(|p| *p == n).unwrap_or(0) as i32;
            let to = all[(at + by).rem_euclid(all.len() as i32) as usize];
            self.turned = Some(by as f32);
            self.go(Mode::Open(View::Page(to)));
            // in the notch the lit icon says it
            if !self.app.notch() { self.named = Some(Instant::now()); }
        }
    }

    // ---- pop-outs
    fn show(&mut self, p: Pop) {
        let ring = matches!(p, Pop::Ring(_));
        if self.pop.as_ref().is_some_and(|p| p.waits()) || !ring && (matches!(self.mode, Mode::Open(_)) || self.hidden) {
            // rings are never dropped and go before notices
            if ring { let at = self.queue.iter().take_while(|p| matches!(p, Pop::Ring(_))).count(); self.queue.insert(at, p); } else if self.queue.len() < 5 { self.queue.push_back(p); }
            return;
        }
        self.pop_now(p);
    }
    fn pop_now(&mut self, p: Pop) {
        let now = Instant::now();
        if p.waits() { self.ring_again = Some(now); self.ring_until = Some(now + Duration::from_secs(60)); self.pop_until = None; }
        else { self.ring_again = None; self.pop_until = Some(now + match p { Pop::Level(..) => LEVEL_FOR, Pop::Status(..) => STATUS_FOR, _ => POP_FOR }); if matches!(p, Pop::Ring(_)) { chime(false); } }
        // a ring is seen even over a film
        if self.hidden { self.hidden = false; self.fade.to(1.0); }
        self.long = false;
        if matches!(p, Pop::Notice { .. }) { self.trip.push(Trip::Message); }
        self.pop = Some(p);
        if self.mode == Mode::Pop { self.mem.forget(); self.changed = now; self.body.snap(0.0); self.body.to(1.0); self.dirty = true; } else { self.go(Mode::Pop); }
        self.squash.kick(2.2);
    }
    fn pop_done(&mut self) {
        self.pop = None; self.ring_again = None; self.pop_until = None;
        if self.mode != Mode::Pop { return; }
        if self.queue.front().is_some_and(|p| matches!(p, Pop::Ring(_))) || self.back.is_none() && !self.game { if let Some(p) = self.queue.pop_front() { self.pop_now(p); return; } }
        match self.back.clone() { Some(v) => self.go(Mode::Open(v)), None => self.go(Mode::Folded) }
        if self.game { self.hide(true); }
    }

    fn hide(&mut self, on: bool) {
        // the red dot and its Stop are never lost, not even over a film
        if on && (self.filming() || self.pop.as_ref().is_some_and(|p| p.waits())) || on == self.hidden { return; }
        self.hidden = on; self.fade.to(if on { 0.0 } else { 1.0 }); self.dirty = true;
        if on { self.go(Mode::Folded); }
    }

    fn filming(&self) -> bool { self.app.notch() && self.app.quick.seconds().is_some() }
    /// Shows a level for a moment, moving in place while it changes.
    fn level(&mut self, glyph: char, v: f32) {
        if self.hidden || matches!(self.mode, Mode::Open(_)) || self.pop.as_ref().is_some_and(|p| !matches!(p, Pop::Level(..))) { return; }
        if self.mode == Mode::Pop { self.pop = Some(Pop::Level(glyph, v)); self.pop_until = Some(Instant::now() + LEVEL_FOR); } else { self.pop_now(Pop::Level(glyph, v)); }
    }
    fn differences(&mut self, e: &Event) {
        match e {
            Event::Audio(a) if !self.app.audio.outputs.is_empty() && !a.outputs.is_empty() => {
                let was = &self.app.audio;
                // another output has its own volume: that is no change of the user's
                let same = was.outputs.iter().find(|o| o.current).map(|o| &o.id) == a.outputs.iter().find(|o| o.current).map(|o| &o.id);
                if same && ((was.volume - a.volume).abs() > 0.004 || was.muted != a.muted) { self.level(if a.muted || a.volume <= 0.0 { '\u{E74F}' } else if a.volume < 0.34 { '\u{E993}' } else if a.volume < 0.67 { '\u{E994}' } else { '\u{E995}' }, if a.muted { 0.0 } else { a.volume }); }
            }
            Event::Control(c) => {
                if let (Some(b), Some(n)) = (self.app.control.brightness, c.brightness) { if (b - n).abs() > 0.004 { self.level('\u{E706}', n); } }
                if let (Some((before, was)), Some((p, on))) = (self.app.control.battery, c.battery) {
                    let says = |t: &str| Some(self.word(t));
                    let (glyph, tone, t) = if was != on { if on { ('\u{EA93}', GOOD, says("Charging")) } else { ('\u{E857}', TEXT, says("On battery")) } }
                        else if !on && p < 10 && before >= 10 { ('\u{E850}', BAD, says("Battery critical")) } else if !on && p < 20 && before >= 20 { ('\u{E850}', WARN, says("Low battery")) } else { (' ', TEXT, None) };
                    if let Some(t) = t { self.show(Pop::Status(glyph, tone, t, format!("{p}%"))); }
                }
                // a list read for the first time is no news, and with Bluetooth off they are all gone at once
                if c.bluetooth == Some(true) && !self.app.control.devices.is_empty() {
                    let was = |id: &str| self.app.control.devices.iter().any(|d| d.id == id && d.connected);
                    let news: Vec<_> = c.devices.iter().filter(|d| d.connected != was(&d.id)).cloned().collect();
                    for d in news {
                        let value = match (d.connected, d.battery) { (true, Some(p)) => format!("{p}%"), (true, None) => self.word("Connected"), _ => self.word("Disconnected") };
                        self.show(Pop::Status('\u{E702}', if d.connected { GOOD } else { SOFT }, d.name, value));
                    }
                }
            }
            _ => {}
        }
    }

    pub fn event(&mut self, e: Event) {
        self.differences(&e);
        if let Event::Audio(a) = &e { if self.app.media.current.is_none() && a.apps != self.app.audio.apps { self.app.ask(|s| s.media.look()); } }
        let looks = self.app.settings.looks.look;
        self.app.take(&e);
        match &e {
            Event::Widgets(n) => {
                use crate::widgets::{board::News, draw::Action, host::Event as Did};
                self.widgets.hears(&self.app, n);
                let to = match n { News::Did(Did::Choose | Did::Click(Action::Setup)) => View::Widgets, News::Did(Did::Click(Action::Open(p))) => View::Page(*p), _ => return };
                // the mouse is far away, on the widget: it stays until the mouse has been here, or clicks elsewhere
                self.called = !self.over;
                if self.hidden { self.hidden = false; self.fade.to(1.0); }
                self.go(Mode::Open(to)); self.fold_at = None;
                return;
            }
            Event::Look => { self.widgets.stale(); self.app.ask(|s| s.dock.look()); }
            Event::Media(_) | Event::Lyrics(_) | Event::Data(data::Update::Settings(_) | data::Update::Todo(_) | data::Update::Weather(_) | data::Update::Notes(_)) => self.widgets.stale(),
            _ => {}
        }
        if looks != self.app.settings.looks.look { self.renew_look(); }
        self.dirty = true;
        let s = self.app.settings.clone();
        if let Event::Notice(n) = &e && !n.app_id.is_empty() && !s.notices.known.iter().any(|k| k.id == n.app_id) {
            let k = KnownApp { id: n.app_id.clone(), name: n.app.clone() };
            self.app.ask(|s| s.data.change(|c| if !c.notices.known.iter().any(|o| o.id == k.id) { c.notices.known.push(k); if c.notices.known.len() > 60 { c.notices.known.remove(0); } }));
        }
        match e {
            Event::Notice(n) if !n.old && !s.notices.quiet && s.notices.shows(&n.app_id) != Shows::Nothing => {
                let (title, body) = if s.notices.shows(&n.app_id) == Shows::Private { (n.app.clone(), self.word("New notification")) } else { (n.title, n.body.split_whitespace().collect::<Vec<_>>().join(" ")) };
                self.show(Pop::Notice { app: n.app_id, from: n.app, id: n.id, at: n.at, title, body, icon: n.icon });
            }
            Event::Data(data::Update::Rang(r)) => { self.trip.push(Trip::TimerDone); self.show(Pop::Ring(r)); }
            Event::Data(data::Update::Downloaded(p)) if !s.notices.quiet => self.show(Pop::Downloaded(p)),
            Event::Data(data::Update::Claude(claude::Event::Asks(_))) => { chime(false); self.asked = true; }
            Event::Data(data::Update::Claude(claude::Event::Finished { project, .. })) if !s.notices.quiet => { let t = self.word("Claude finished"); self.show(Pop::Say('\u{E73E}', t, project)); }
            Event::Data(data::Update::Unsaved(true)) => { let t = self.word("Could not save"); let b = self.word("Your changes are kept and tried again"); self.show(Pop::Say('\u{E7BA}', t, b)); }
            Event::Data(data::Update::Settings(_)) => { window::moved(); if let Mode::Folded = self.mode { self.aim(); } }
            _ => {}
        }
    }
    fn renew_look(&self) { let s = self.app.settings.clone(); self.app.ask(|v| super::material::renew_soon(s, v.bus.clone())); }
    fn word(&self, e: &str) -> String { if self.app.arabic { super::lang::arabic(e).unwrap_or(e).into() } else { e.into() } }

    fn wants(&mut self) {
        for w in std::mem::take(&mut self.app.wants) {
            match w {
                Want::Fold => self.go(Mode::Folded),
                Want::Page(n) => self.open(Some(n)),
                Want::Settings => self.go(Mode::Open(View::Settings)),
                Want::Command => self.go(Mode::Open(View::Command)),
                Want::Session(Session::Lock) => { self.app.ask(|s| s.control.session(Session::Lock)); self.go(Mode::Folded); }
                Want::Session(s) => { self.sure = Some(s); self.dirty = true; }
                Want::Quit => unsafe { let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); },
            }
        }
    }

    // ---- drawing
    fn draw_folded(&mut self, g: &Gfx, r: Rect) {
        if self.app.notch() { return self.draw_tab(g, r); }
        let a = self.body.value.clamp(0.0, 1.0) as f32;
        let who = self.who(r);
        let x = r.x + 16.0;
        let white = TEXT.a(a);
        let line = Text { color: white, ..FIGURE };
        let upright = self.upright();
        let mics = !self.app.audio.camera_in_use.is_empty() as u8 + !self.app.audio.mic_in_use.is_empty() as u8;
        let stat = self.status_wide();
        // what stands beside him ends here; his notes come no nearer
        let mut end = x;
        let room = |from: f32| Rect::new(from, r.y, (who.x - 6.0 - 11.0 * mics as f32 - stat - from).max(0.0), r.h);
        let mark = |glyph: char, c: Color| g.icon(glyph, Rect::new(x, r.y, 18.0, r.h), 18.0, c.a(a));
        let art = || { let c = Rect::new(x, r.cy() - 10.0, 20.0, 20.0); match self.app.media.current.as_ref().and_then(|t| t.cover.as_ref()) { Some(i) => g.image(i, c, 6.0, a), None => g.icon('\u{E8D6}', c, 16.0, white) } };
        // three bars: bass, voice, treble
        let bars = |x: f32| { let b = self.app.wave.bars; for (i, v) in [b[0], (b[1] + b[2]) / 2.0, b[3]].into_iter().enumerate() { let h = 16.0 * (0.25 + 0.75 * v); g.rect(Rect::new(x + i as f32 * 4.0, r.cy() - h / 2.0, 2.0, h), 1.0, white); } x + 10.0 };
        let text = |s: &str, from: f32| { let at = room(from); let w = (g.measure(s, line) + 1.0).min(at.w); g.text(s, Rect { w, ..at }, line); from + w };
        if upright {
            let now = self.app.now();
            let t = Text { color: white, ..FIGURE.center() };
            g.text(&now.format(if window::clock_24h() { "%H" } else { "%-I" }).to_string(), Rect::new(r.x, r.y + 14.0, r.w, 18.0), t);
            g.text(&now.format("%M").to_string(), Rect::new(r.x, r.y + 31.0, r.w, 18.0), t);
        } else if let Some(v) = &self.app.audio.voice {
            // a voice note: whose it is, Windows does not say
            mark('\u{E8BD}', ACCENT);
            let at = room(x + 26.0);
            g.text(&v.name, Rect { w: (g.measure(&v.name, line) + 1.0).min((at.w - 18.0).max(0.0)), ..at }, line);
            end = bars(at.right() - 12.0);
        } else if let Some((left, paused)) = self.timer() {
            let mut from = x;
            if self.app.playing() { art(); from = bars(x + 28.0) + 14.0; }
            g.icon(if paused { '\u{E769}' } else { '\u{E916}' }, Rect::new(from, r.y, 18.0, r.h), 18.0, white);
            end = text(&kit::clock(left), from + 26.0);
        } else if self.app.playing() {
            art();
            end = bars(x + 28.0);
        } else if self.lingers {
            art();
            g.icon('\u{E769}', Rect::new(x + 26.0, r.y, 14.0, r.h), 14.0, white);
            end = x + 40.0;
        } else if let Some(d) = self.app.downloads.active.first() {
            mark('\u{E896}', ACCENT);
            end = text(&d.name, x + 26.0);
        } else {
            end = text(&self.app.now().format(if window::clock_24h() { "%H:%M" } else { "%-I:%M" }).to_string(), x);
        }
        if stat > 0.0 { self.draw_status(g, r, a); end = who.x - 8.0; }
        if self.mode == Mode::Folded {
            // he comes in with the rest of the pill
            let look = Look { free: if upright { r.x } else { end + 4.0 }, ..self.look(who) };
            if a < 0.995 { g.clip(r, 0.0, a); }
            self.slot.draw(g, who, look);
            if a < 0.995 { g.unclip(); }
        }
        if upright { return; }
        // like a phone: orange for the microphone, green for the camera
        let mut dx = who.x - 8.0;
        if !self.app.audio.camera_in_use.is_empty() { g.circle(dx, r.cy(), 3.0, GOOD.a(a)); dx -= 9.0; }
        if !self.app.audio.mic_in_use.is_empty() { g.circle(dx, r.cy(), 3.0, WARN.a(a)); }
    }
    // ---- what the taskbar showed all the time: with the dock on that is gone, so the folded pill says it
    /// The time, unless the pill shows it anyway; the battery, when there is one; the keyboard's language. How wide each is.
    fn status(&self) -> [f32; 3] {
        if !self.app.settings.dock.on || self.upright() || self.app.notch() { return [0.0; 3]; }
        let s = self.app.status();
        [if self.live() { 48.0 } else { 0.0 }, if s.battery.is_some() { 66.0 } else { 0.0 }, if s.language.is_empty() { 0.0 } else { 32.0 }]
    }
    fn status_wide(&self) -> f32 { self.status().iter().sum() }
    /// The language in the folded pill `r`: a click there changes it.
    fn language_at(&self, r: Rect) -> Option<Rect> {
        if self.app.notch() { return self.n.language.filter(|_| self.mode == Mode::Folded).map(|(from, w)| Rect::new(r.right() - from, r.y, w, notch::TAB)); }
        let w = self.status()[2];
        let mics = !self.app.audio.camera_in_use.is_empty() as u8 + !self.app.audio.mic_in_use.is_empty() as u8;
        (w > 0.0 && self.mode == Mode::Folded).then(|| Rect::new(self.who(r).x - 4.0 - 11.0 * mics as f32 - w, r.y, w, r.h))
    }
    /// The square in the tab that ends a recording.
    fn stop_at(&self, r: Rect) -> Option<Rect> { self.n.stop.filter(|_| self.mode == Mode::Folded && self.filming()).map(|(x, w)| Rect::new(r.x + x, r.y, w, notch::TAB)) }
    fn draw_status(&self, g: &Gfx, r: Rect, a: f32) {
        let [time, battery, _] = self.status();
        let Some(at) = self.language_at(r).or_else(|| (time + battery > 0.0).then(|| Rect::new(self.who(r).x - 4.0, r.y, 0.0, r.h))) else { return };
        let s = self.app.status();
        let soft = Text { color: SOFT.a(a), ..Text::new(12.0, SOFT).medium() };
        if at.w > 0.0 { g.text(&s.language, at, Text { color: if at.contains(self.mouse.0, self.mouse.1) && self.over { TEXT.a(a) } else { SOFT.a(a) }, ..soft.center() }); }
        let mut x = at.x;
        if let Some(super::app::Battery { percent, plugged, low }) = s.battery {
            x -= battery;
            let c = if plugged { GOOD } else if low { BAD } else { TEXT }.a(a);
            let b = Rect::new(x + 2.0, r.cy() - 4.5, 17.0, 9.0);
            g.outline(b.inset(0.5), 2.8, 1.0, c.a(0.8));
            g.rect(Rect::new(b.right() + 1.0, r.cy() - 1.5, 1.5, 3.0), 0.7, c.a(0.8));
            let full = b.inset(2.0);
            g.rect(Rect { w: (full.w * percent as f32 / 100.0).max(1.0), ..full }, 1.2, c);
            g.text(&format!("{percent}%"), Rect::new(b.right() + 6.0, r.y, battery - 23.0, r.h), if low { Text { color: BAD.a(a), ..soft } } else { soft });
        }
        if time > 0.0 { g.text(&s.time, Rect::new(x - time, r.y, time - 8.0, r.h), Text { color: TEXT.a(a), ..FIGURE.center() }); }
    }
    /// The running timer for the pill: seconds to show, and whether it is held.
    fn timer(&self) -> Option<(f64, bool)> {
        let (t, now) = (&self.app.timers, self.app.tick());
        if let Some(c) = &t.countdown { return Some(((c.run.left_ms(now) as f64 / 1000.0).ceil(), c.run.paused())); }
        if let Some(p) = &t.pomodoro { return Some(((p.run.left_ms(now) as f64 / 1000.0).ceil(), p.run.paused())); }
        t.stopwatch.since.map(|s| ((t.stopwatch.before_ms + now.saturating_sub(s)) as f64 / 1000.0, false))
    }
    /// His place in the folded pill `r`: the right end, in both languages; the foot of an upright one.
    fn who(&self, r: Rect) -> Rect {
        if self.app.notch() { let w = self.slot.width(self.mood()) * HIS / 36.0; return Rect::new(r.right() + HANGS - w, r.bottom() + LOW + 2.2 * HIS / 28.0 - HIS, w, HIS); }
        if self.upright() { return Rect::new(r.x, r.bottom() - 42.0, r.w, 34.0); }
        let w = self.slot.width(self.mood()) * r.h / 36.0;
        Rect::new(r.right() - w, r.y, w, r.h)
    }
    // ---- Tuck out on the desktop
    /// His feet as he sits in the folded pill `r`, and how large a unit of his is.
    fn feet(&self, r: Rect) -> (f32, f32, f32) { let w = self.who(r); let k = w.h / 28.0; (w.right() - 27.0 * k, w.bottom() - 2.2 * k, k) }
    /// The mouse is on the part of him that lies on the tab: he answers, not the notch.
    fn on_him(&self, x: f32, y: f32) -> bool {
        if !self.app.notch() || self.mode != Mode::Folded || self.hidden || self.out.away() || !self.covers(x, y) || self.mood() == Mood::Read || (self.shape().w - self.n.wide).abs() > 4.0 { return false; }
        let (fx, fy, k) = self.feet(self.shape());
        crate::core::hand::on_body(crate::core::tuck::Act::Sit, ((x - fx) / k) as f64, ((y - fy) / k) as f64) && { let s = self.stand(); !s.quiet && !s.covered }
    }
    fn stand(&self) -> Stand {
        use crate::data::weather::Sky;
        let a = &self.app;
        let t = a.media.current.as_ref().filter(|t| t.playing);
        Stand {
            music: t.is_some_and(|t| !t.video), rain: a.weather.report.as_ref().is_some_and(|r| matches!(r.now.sky, Sky::Drizzle | Sky::Rain | Sky::Storm)), low: a.control.battery.is_some_and(|(p, on)| p <= 15 && !on),
            done: (!a.todo.is_empty()).then(|| a.todo.iter().filter(|t| t.done).map(|t| t.id).collect()), now: a.now(), prayers: self.widgets.prayers().iter().flat_map(|(d, t)| t.iter().map(|t| d.and_time(*t))).collect(),
            quiet: a.settings.notices.quiet, covered: self.game || t.is_some_and(|t| t.video) || a.call.is_some() || !a.audio.camera_in_use.is_empty() || self.filming(),
            // told to do one thing all the time, he does it here
            energy: if a.settings.tuck.is_some() { Energy::Still } else { a.settings.trips }, idle: window::idle(),
        }
    }
    /// Every place he may go to, where it is now. `look`: windows moved, see again what lies over the widgets.
    fn places(&mut self, look: bool) -> World {
        use crate::widgets::{Kind, host};
        let mut r = RECT::default();
        if self.hwnd.is_invalid() || unsafe { GetWindowRect(self.hwnd, &mut r) }.is_err() { return World::default(); }
        let s = window::scale();
        let folded = if self.mode == Mode::Folded { self.shape() } else { let (w, h) = if self.app.notch() { (self.n.wide, notch::TAB) } else { (PILL, SLIM) }; self.sized(self.shape(), (w, h)) };
        let (x, y) = (r.left as f32, r.top as f32);
        let (fx, fy, k) = self.feet(folded);
        let mut w = World { home: Home { x: x + fx * s, y: y + fy * s, edge: y + folded.bottom() * s, k: k * s, scale: s, shut: self.mode != Mode::Folded || self.hidden || self.side() != Side::Top }, places: vec![], over: vec![], screens: window::screens() };
        w.places.push(Place { id: Id::Notch, l: x + folded.x * s, t: y, r: x + folded.right() * s, b: y + folded.bottom() * s, scale: s });
        if let Some((d, k)) = super::dock::ledge() { w.places.push(Place { id: Id::Dock, l: d.left as f32, t: d.top as f32, r: d.right as f32, b: d.bottom as f32, scale: k }); }
        if self.app.notch() && self.mode == Mode::Pop && matches!(self.pop, Some(Pop::Notice { .. })) { let b = self.full(self.shape()); w.places.push(Place { id: Id::Banner, l: x + b.x * s, t: y, r: x + b.right() * s, b: y + b.bottom() * s, scale: s }); }
        let all: Vec<(Id, RECT, f32)> = host::places().into_iter().map(|(k, r, s)| (Id::Widget(match k { Kind::Playing => Widget::Music, Kind::Todo => Widget::Todo, Kind::Prayer => Widget::Prayer, Kind::Weather => Widget::Weather, k => Widget::Other(k as u8) }), r, s)).collect();
        // he needs its upper edge and the room above it
        if look { self.over_them = all.iter().filter(|(_, r, s)| super::dock::crowded(RECT { top: r.top - (30.0 * s) as i32, bottom: r.top + (12.0 * s) as i32, ..*r })).map(|a| a.0).collect(); }
        for (id, r, scale) in all { if self.over_them.contains(&id) { w.over.push(id); } else { w.places.push(Place { id, l: r.left as f32, t: r.top as f32, r: r.right as f32, b: r.bottom as f32, scale }); } }
        w
    }
    /// Tells him what happened, and where everything is while he is out or about to go.
    fn trips(&mut self) {
        let mut news = self.reasons.look(self.stand());
        news.extend(super::dock::started().into_iter().map(Trip::App));
        news.append(&mut self.trip);
        let (away, look) = (self.out.away(), out::moved());
        if away != self.was_away { self.was_away = away; self.dirty = true; }
        if news.is_empty() && !away { return; }
        let w = self.places(look || !away);
        let field = if look || !away { out::field() } else { self.typed };
        if field != self.typed { self.typed = field; news.insert(0, Trip::Field(field)); }
        if w != self.world { self.world = w.clone(); news.insert(0, Trip::Places(w)); }
        self.out.tell(news, lively());
    }
    fn cursor() -> (f32, f32) { let mut p = POINT::default(); let _ = unsafe { GetCursorPos(&mut p) }; (p.x as f32, p.y as f32) }

    /// He hangs out of the top edge's pill only: under the others there is no room, or no straight edge.
    fn mood(&self) -> Mood { match self.app.settings.tuck.unwrap_or(self.moods.mood()) { Mood::Peek if self.side() != Side::Top => Mood::Awake, m => m } }
    fn look(&self, who: Rect) -> Look {
        // what is far away does not interest him: he looks ahead, and nothing needs drawing while the mouse is at work elsewhere
        let (dx, dy) = if self.near(EYES) { (self.mouse.0 - who.cx(), self.mouse.1 - who.cy()) } else { (0.0, 0.0) };
        let d = dx.hypot(dy).max(1.0); let k = (d / 160.0).min(1.0) / d;
        Look { mood: self.mood(), age: self.moods.age(self.app.secs()), beat: self.app.wave.bass, look: (dx * k, dy * k), pill: self.shape(), free: self.shape().x, seated: self.app.notch().then_some(LOW * 28.0 / HIS) }
    }

    fn draw_pop(&mut self, g: &Gfx, r: Rect) {
        let Some(p) = self.pop.clone() else { return };
        let arabic = self.app.arabic;
        let r = self.full(r);
        let inner = Rect::new(r.x + 16.0, r.y, r.w - 32.0, r.h);
        let mut ui = Ui::new(g, &mut self.mem, inner, arabic);
        let mut done = false;
        // an icon, a title and what it is about, in `h` from the top
        let head = |ui: &Ui, icon: Option<&Image>, glyph: char, size: f32, tone: Color, title: &str, body: &str, h: f32| {
            let c = Rect::new(inner.x, r.y + (h - size) / 2.0, size, size);
            match icon { Some(i) => ui.image(i, c, 6.0), None => ui.icon(glyph, c, size, tone) }
            let tx = Rect::new(c.right() + 12.0, r.y, inner.right() - c.right() - 12.0, 20.0);
            if body.is_empty() { ui.text(title, Rect { h, ..tx }, kit::TITLE); return; }
            let soft = Text { color: SOFT, ..kit::BODY };
            let two = h > 60.0 && g.measure(body, soft) > tx.w;
            let top = r.y + (h - if two { 52.0 } else { 38.0 }) / 2.0;
            ui.text(title, Rect { y: top, ..tx }, kit::TITLE);
            ui.text(body, Rect { y: top + 20.0, h: if two { 34.0 } else { 18.0 }, ..tx }, soft.lines(if two { 2 } else { 1 }));
        };
        match p.clone() {
            Pop::Level(glyph, v) => {
                ui.icon(glyph, Rect::new(inner.x, r.y, 18.0, r.h), 18.0, TEXT);
                let value = format!("{}%", (v * 100.0).round());
                let w = g.measure(&value, FIGURE).max(g.measure("00%", FIGURE)) + 1.0;
                ui.text(&value, Rect::new(inner.right() - w, r.y, w, r.h), FIGURE.end());
                let bar = Rect::new(inner.x + 30.0, r.cy() - 2.0, inner.w - 30.0 - 12.0 - w, 4.0);
                ui.rect(bar, 2.0, LINE);
                if v > 0.0 { ui.rect(Rect { w: (bar.w * v.min(1.0)).max(4.0), ..bar }, 2.0, ACCENT); }
            }
            Pop::Status(glyph, tone, title, value) => {
                ui.icon(glyph, Rect::new(inner.x, r.y, 18.0, r.h), 18.0, tone);
                let w = g.measure(&value, FIGURE) + 1.0;
                ui.text(&value, Rect::new(inner.right() - w, r.y, w, r.h), Text { color: tone, ..FIGURE.end() });
                ui.text(&title, Rect::new(inner.x + 30.0, r.y, inner.w - 30.0 - 12.0 - w, r.h), kit::TITLE);
                done = ui.click(id("pop", 0), inner);
            }
            Pop::Notice { app, from, id: number, at, title, body, icon } => {
                // who and from where, then the message: two lines of it, and more on request
                let soft = Text { color: SOFT, ..kit::BODY };
                let tx = inner.x + 28.0 + 12.0;
                let tw = inner.right() - tx;
                let lines = if body.is_empty() { 0 } else { g.lines(&body, tw, soft) };
                let long = lines > 2;
                if self.app.notch() {
                    let pic = Rect::new(inner.x, r.y + (r.h.min(70.0) - 42.0) / 2.0, 42.0, 42.0);
                    let (tx, tone) = (pic.right() + 14.0, notch::of_name(&title));
                    let tw = inner.right() - tx;
                    // Windows hands over the app's picture, never the sender's: his letter stands for him, the app is its badge
                    let letter = notch::letter(&title);
                    let own = from == title || letter.is_empty();
                    match &icon { Some(i) if own => ui.image(i, pic, 21.0), None if own => { ui.circle(pic, tone); ui.icon('\u{EA8F}', pic, 20.0, TEXT); } _ => {
                        ui.circle(pic.inset(3.0), tone);
                        ui.text(&letter, pic, Text::new(18.0, TEXT).bold().center());
                    } }
                    ui.hoop(pic.inset(0.75), 1.5, if own { TEXT.a(0.35) } else { tone.mix(TEXT, 0.35) });
                    if !own { if let Some(i) = &icon {
                        let b = Rect::new(pic.right() - 14.0, pic.bottom() - 14.0, 18.0, 18.0);
                        ui.circle(b.inset(-2.0), BLACK);
                        ui.image(i, b, 9.0);
                    } }
                    let small = kit::SMALL.end();
                    let fw = if from.is_empty() || own { 0.0 } else { (g.measure(&from, small) + 1.0).min(tw * 0.4) };
                    if fw > 0.0 { ui.text(&from, Rect::new(inner.right() - fw, r.y + 14.0, fw, 20.0), small); }
                    let lines = if body.is_empty() { 0 } else { g.lines(&body, tw, kit::BODY) };
                    let (long, top) = (lines > 1, if lines == 0 { r.y + 25.0 } else { r.y + 14.0 });
                    ui.text(&title, Rect::new(tx, top, tw - fw - if fw > 0.0 { 8.0 } else { 0.0 }, 20.0), kit::TITLE);
                    // more than fits is there for the asking: the banner grows by two lines
                    if lines > 0 { let n = if long { 4 } else { 1 }; ui.text(&body, Rect::new(tx, top + 21.0, tw, 17.0 * n.min(lines) as f32 + 1.0), Text { color: TEXT.a(0.82), ..kit::BODY }.lines(n)); }
                    if ui.click(id("pop", 0), inner) { self.app.ask(|s| s.notify.open_from(&app, number, at)); done = true; }
                    if long != self.long { self.long = long; self.dirty = true; if long { self.pop_until = self.pop_until.map(|t| t + ms(2500)); } }
                    if done { self.pop_done(); }
                    return;
                }
                let all = 20.0 + 17.0 * lines.min(2) as f32 + if long { 26.0 } else { 0.0 };
                let top = r.y + (r.h - all) / 2.0;
                let pic = Rect::new(inner.x, if long { top + 2.0 } else { r.cy() - 14.0 }, 28.0, 28.0);
                match &icon { Some(i) => ui.image(i, pic, 6.0), None => ui.icon('\u{EA8F}', pic, 28.0, TEXT) }
                let small = kit::SMALL.end();
                let fw = if from.is_empty() || from == title { 0.0 } else { (g.measure(&from, small) + 1.0).min(tw * 0.4) };
                if fw > 0.0 { ui.text(&from, Rect::new(tx + tw - fw, top, fw, 20.0), small); }
                ui.text(&title, Rect::new(tx, top, tw - fw - if fw > 0.0 { 8.0 } else { 0.0 }, 20.0), kit::TITLE);
                if lines > 0 { ui.text(&body, Rect::new(tx, top + 20.0, tw, 17.0 * lines.min(2) as f32 + 1.0), soft.lines(lines.min(2))); }
                if long { ui.label("Show more", Rect::new(tx, top + 58.0, tw, 20.0), Text { color: ACCENT, weight: 500, ..kit::BODY }); }
                if ui.click(id("pop", 0), inner) { self.app.ask(|s| s.notify.open_from(&app, number, at)); done = true; }
                if long != self.long { self.long = long; self.dirty = true; if long { self.pop_until = self.pop_until.map(|t| t + ms(2500)); } }
            }
            Pop::Say(glyph, title, body) => { head(&ui, None, glyph, 18.0, match glyph { '\u{E73E}' => GOOD, '\u{E7BA}' => WARN, _ => ACCENT }, &title, &body, r.h); done = ui.click(id("pop", 0), inner); }
            Pop::Downloaded(_) | Pop::Filmed(..) => {
                let (path, glyph, tone, words) = match &p { Pop::Filmed(w, f) => (f, '\u{E73E}', GOOD, *w), Pop::Downloaded(f) => (f, '\u{E896}', ACCENT, "Download finished"), _ => return };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let t = ui.t(words).to_string();
                head(&ui, None, glyph, 18.0, tone, &t, &name, r.h);
                if ui.click(id("pop", 0), inner) { if let Some(d) = path.parent() { let d = d.to_string_lossy().into_owned(); self.app.ask(|s| s.data.apps.launch(&d)); } done = true; }
            }
            Pop::Ring(ring) => {
                let (title, body) = match &ring {
                    Ring::Countdown { label, .. } => (ui.t("Time's up").to_string(), label.clone()),
                    Ring::Pomodoro { next, .. } => (ui.t(if *next == data::timer::Phase::Work { "Back to work" } else { "Take a break" }).to_string(), String::new()),
                    Ring::Alarm(a) => (format!("{}:{:02}", a.hour, a.minute), a.label.clone()),
                    Ring::Missed(a) => (ui.t("Missed alarm").to_string(), format!("{}:{:02} {}", a.hour, a.minute, a.label)),
                    Ring::Reminder { reminder, late } => (ui.t(if *late { "Missed reminder" } else { "Reminder" }).to_string(), reminder.text.clone()),
                };
                let timer = matches!(ring, Ring::Countdown { .. } | Ring::Pomodoro { .. });
                head(&ui, None, if timer { '\u{E916}' } else { '\u{EA8F}' }, 18.0, WARN, &title, &body, 64.0);
                let half = (inner.w - 8.0) / 2.0;
                let (a, b) = (Rect::new(inner.x, r.y + 64.0, half, 32.0), Rect::new(inner.x + half + 8.0, r.y + 64.0, half, 32.0));
                let five = ms(300_000);
                match &ring {
                    Ring::Alarm(al) => { let i = al.id; if ui.button(id("ring", 0), a, "Snooze 5 min", false) { self.app.ask(|s| s.data.timers.snooze_alarm(i, five)); done = true; } if ui.button(id("ring", 1), b, "Stop", true) { done = true; } }
                    Ring::Reminder { reminder, .. } => { let i = reminder.id; if ui.button(id("ring", 0), a, "Later", false) { self.app.ask(|s| s.data.timers.snooze_reminder(i, five)); done = true; } if ui.button(id("ring", 1), b, "Done", true) { self.app.ask(|s| s.data.timers.remove_reminder(i)); done = true; } }
                    Ring::Countdown { label, .. } => { let l = label.clone(); if ui.button(id("ring", 0), a, "+5 min", false) { self.app.ask(|s| s.data.timers.countdown(five, &l)); done = true; } if ui.button(id("ring", 1), b, "Stop", true) { done = true; } }
                    Ring::Pomodoro { .. } | Ring::Missed(_) => { if ui.button(id("ring", 1), Rect { w: inner.w, ..a }, "OK", true) { done = true; } }
                }
            }
        }
        if done { self.pop_done(); }
    }

    /// The island at its final size, on the outline `r` of now: laid out there, nothing shifts while it grows.
    fn full(&self, r: Rect) -> Rect { self.sized(r, self.goal()) }
    fn sized(&self, r: Rect, (w, h): (f32, f32)) -> Rect {
        match self.side() { Side::Bottom => Rect::new(r.cx() - w / 2.0, r.bottom() - h, w, h), Side::Left => Rect::new(r.x, r.cy() - h / 2.0, w, h), Side::Right => Rect::new(r.right() - w, r.cy() - h / 2.0, w, h), Side::Top => Rect::new(r.cx() - w / 2.0, r.y, w, h) }
    }
    /// The dots stand under the page, and the pages go sideways.
    fn below(&self) -> bool { self.app.notch() || self.app.settings.dots == Dots::Bottom }
    /// The page's part of the open island: the rail is beside it, or under it.
    fn area(&self, full: Rect) -> Rect {
        if self.app.notch() { return Rect::new(full.x + notch::SIDE, full.y + notch::HEAD, full.w - 2.0 * notch::SIDE, full.h - notch::HEAD - notch::FOOT); }
        // the strip at the bottom is as high as the padding there: both ways the island has one size
        if self.below() { return Rect::new(full.x + PAD, full.y + PAD, full.w - 2.0 * PAD, full.h - PAD - pages::STRIP); }
        let a = Rect::new(full.x + PAD, full.y + PAD, full.w - PAD - pages::RAIL, full.h - 2.0 * PAD);
        if self.app.arabic { Rect { x: full.right() - PAD - a.w, ..a } } else { a }
    }
    /// The page that goes, once, before anything is clipped.
    fn keep_old(&mut self, g: &Gfx, r: Rect) {
        let Some((mut old, tall)) = self.slide.as_mut().and_then(|s| s.old.take()) else { return };
        let full = self.sized(r, (if self.app.notch() { notch::WIDE } else { pages::WIDTH }, tall));
        let area = self.area(full);
        let mut mem = Memory::default();
        self.mem.lend_scroll(&mut mem);
        let was = g.picture(full, || { let mut ui = Ui::new(g, &mut mem, area, self.app.arabic); old.draw(&mut ui, area, &mut self.app); });
        mem.lend_scroll(&mut self.mem);
        if let Some(s) = &mut self.slide { s.was = was; s.from = Instant::now(); }
    }
    fn draw_open(&mut self, g: &Gfx, r: Rect) {
        let full = self.full(r);
        let (notched, paged) = (self.app.notch(), matches!(self.mode, Mode::Open(View::Page(_) | View::Quick | View::Call)));
        let area = self.area(full);
        let (arabic, below) = (self.app.arabic, self.below());
        // how far the pages go: with the dots, along the row (from the other side in Arabic) or up and down
        let slide = self.slide.as_ref().map(|s| (s.at(), if below { (s.by * full.w * if arabic { -1.0 } else { 1.0 }, 0.0) } else { (0.0, s.by * full.h) }));
        if let (Some((t, far)), Some(p)) = (slide, self.slide.as_ref().and_then(|s| s.was.as_ref())) { g.show(p, -far.0 * t, -far.1 * t, 1.0 - t); }
        let mut ui = Ui::new(g, &mut self.mem, area, arabic);
        if let Some(s) = self.sure {
            let q = match s { Session::Sleep => "Put the PC to sleep?", Session::SignOut => "Sign out?", Session::Restart => "Restart the PC?", Session::ShutDown => "Shut down the PC?", Session::Lock => "Lock?" };
            ui.label(q, Rect::new(area.x, area.y + 6.0, area.w, 24.0), kit::TITLE.center());
            let half = (area.w - 8.0) / 2.0;
            if ui.button(id("sure", 0), Rect::new(area.x, area.y + 46.0, half, 36.0), "Cancel", false) { self.sure = None; }
            else if ui.button(id("sure", 1), Rect::new(area.x + half + 8.0, area.y + 46.0, half, 36.0), "Yes", true) { self.app.ask(|x| x.control.session(s)); self.sure = None; self.app.want(Want::Fold); }
            return;
        }
        let Some((_, page)) = &mut self.page else { return };
        let moved = slide.map(|(t, far)| { g.clip(full, 0.0, t); g.moved(1.0, 0.0, 0.0, far.0 * (1.0 - t), far.1 * (1.0 - t)) });
        page.draw(&mut ui, area, &mut self.app);
        ui.finish();
        if let Some(was) = moved { g.back(was); g.unclip(); }
        let spare = ui.m.spare_click() && ui.m.focus.is_none();
        if self.pinned && !notched { ui.icon('\u{E840}', Rect::new(full.right() - 20.0, full.y + 5.0, 16.0, 12.0), 9.0, SOFT); }
        let left = ui.wheel_left();
        let mut to = None;
        if notched {
            let left = left + ui.wheel_left();
            if let Some(v) = self.draw_head(g, full, None) { self.go(Mode::Open(v)); }
            else if spare { self.pinned = !self.pinned; self.dirty = true; }
            else if left != 0.0 && paged { self.wheeled(left); }
            return;
        }
        if paged {
            let all: Vec<Name> = self.app.settings.shown().collect();
            let long = if below { full.w } else { full.h };
            let step = (long - 2.0 * 14.0).min(14.0 * all.len() as f32) / all.len().max(1) as f32;
            let from = if below { full.cx() } else { full.cy() } - step * all.len() as f32 / 2.0;
            ui.area = full;   // the rail is mirrored with the whole card
            let since = self.named.map(|t| t.elapsed().as_secs_f32());
            let mut name = None;
            for (i, n) in all.iter().enumerate() {
                let c = if below { Rect::new(from + step * i as f32, full.bottom() - pages::STRIP, step, pages::STRIP - 2.0) } else { Rect::new(full.right() - pages::RAIL, from + step * i as f32, pages::RAIL, step) };
                let me = *n == self.last;
                let d = if me { 6.0 } else { 4.0 };
                ui.circle(Rect::new(c.cx() - d / 2.0, c.cy() - d / 2.0, d, d), if me { TEXT } else if ui.hot(c) { SOFT } else { FAINT });
                if ui.hot(c) && since.is_none() { name = Some((c, *n, 1.0)); }
                if let (true, Some(t)) = (me, since) { name = Some((c, *n, 1.0 - ((t - NAMED_FOR) / NAME_GOES).clamp(0.0, 1.0))); }
                if ui.click(id("dot", i), c) { to = Some(*n); }
            }
            // which page it is, beside its dot
            if let Some((c, n, a)) = name {
                let s = ui.t(pages::title(n)).to_string();
                let w = g.measure(&s, kit::SMALL) + 18.0;
                let b = if below { Rect::new((c.cx() - w / 2.0).clamp(full.x + 6.0, full.right() - w - 6.0), c.y - 26.0, w, 24.0) } else { Rect::new(c.x - w, (c.cy() - 12.0).clamp(full.y + 6.0, full.bottom() - 30.0), w, 24.0) };
                ui.rect(b, 6.0, LINE.a(a));
                ui.text(&s, b, Text { color: TEXT.a(a), ..kit::SMALL.center() });
            }
        }
        if spare && to.is_none() { self.pinned = !self.pinned; self.dirty = true; }
        if let Some(n) = to { self.open(Some(n)); } else if left != 0.0 && paged { self.wheeled(left); }
    }
    /// A touchpad sends many small steps: one page for each whole notch, and not faster than one can see.
    fn wheeled(&mut self, by: f32) {
        self.wheel += by;
        if self.wheel.abs() >= 1.0 { let by = if self.wheel < 0.0 { 1 } else { -1 }; if self.changed.elapsed() > ms(180) { self.turn(by); } self.wheel = 0.0; }
    }

    // ---- the notch
    /// The row of icons along the top, for the page that is open or, as `of`, one that goes. Gives the one picked.
    fn draw_head(&mut self, g: &Gfx, full: Rect, of: Option<&View>) -> Option<View> {
        let (mut spare, time) = (Memory::default(), self.app.status().time);
        let now = match (of, &self.mode) { (Some(v), _) => Some(v.clone()), (None, Mode::Open(v)) => Some(v.clone()), _ => None };
        let call = self.app.call.is_some() || of == Some(&View::Call);
        let (row, rest) = notch::split(&self.app.settings, call);
        let mut ui = Ui::new(g, if of.is_some() { &mut spare } else { &mut self.mem }, full, self.app.arabic);
        let mut to = None;
        let y = full.y + 8.0;
        for (n, v) in call.then_some(View::Call).into_iter().chain(row.iter().map(|p| View::Page(*p))).chain([View::Quick]).enumerate() {
            let c = Rect::new(full.x + notch::SIDE - 7.0 + notch::SLOT * n as f32, y, notch::SLOT, 28.0);
            // the four dots stand for the pages behind them
            let me = now.as_ref() == Some(&v) || v == View::Quick && match &now { Some(View::Page(p)) => rest.contains(p), Some(View::Settings | View::Widgets | View::Command) => true, _ => false };
            let i = id("head", n);
            if ui.click(i, c) { to = Some(v.clone()); }
            let hot = ui.hot(c);
            if me { ui.rect(c.inset(1.0), 13.0, TEXT.a(0.17)); }
            let (glyph, name) = match &v { View::Page(p) => (notch::glyph(*p), pages::title(*p)), View::Call => (notch::CALL, "Call"), _ => (notch::DOTS, "More") };
            ui.icon(glyph, c, 17.0, if me { TEXT } else if hot { TEXT.a(0.85) } else { TEXT.a(0.5) });
            ui.tip(i, c, name);
        }
        // what a click on the ground did, else the time: with the dock on nothing else says it
        let end = Rect::new(full.right() - notch::SIDE - 46.0, y, 46.0, 28.0);
        if self.pinned { ui.icon('\u{E840}', Rect::new(end.right() - 14.0, y, 14.0, 28.0), 12.0, SOFT); }
        else if now != Some(View::Page(Name::Home)) { ui.text(&time, end, Text { color: SOFT, ..SMALL_FIGURE.end() }); }
        ui.finish();
        to.filter(|v| now.as_ref() != Some(v))
    }
    /// The page that goes, once, as a picture.
    fn keep_going(&mut self, g: &Gfx, r: Rect) {
        let Some((v, mut p, tall)) = self.n.going.as_mut().and_then(|n| n.old.take().map(|(v, p)| (v, p, n.tall))) else { return };
        let full = self.sized(r, (notch::WIDE, tall));
        let (area, arabic) = (self.area(full), self.app.arabic);
        let mut mem = Memory::default();
        self.mem.lend_scroll(&mut mem);
        let was = g.picture(full, || { { let mut ui = Ui::new(g, &mut mem, area, arabic); p.draw(&mut ui, area, &mut self.app); } self.draw_head(g, full, Some(&v)); });
        mem.lend_scroll(&mut self.mem);
        self.app.wants.clear();
        if let Some(n) = &mut self.n.going { n.was = was; n.from = Instant::now(); }
    }
    /// The colour of a picture, worked out once.
    fn colour(&mut self, i: &Image) -> Color {
        if let Some(k) = self.n.known.iter().find(|k| std::sync::Arc::ptr_eq(&k.0.bgra, &i.bgra)) { return k.1; }
        let c = notch::tint(i);
        if self.n.known.len() >= 3 { self.n.known.remove(0); }
        self.n.known.push((i.clone(), c));
        c
    }
    /// From the cover, the app that sent something, the thing that rings; else a quiet one.
    fn tint_wanted(&mut self) -> Color {
        if self.dropping { return notch::dark(ACCENT); }
        let i = match (&self.mode, &self.pop) {
            (Mode::Pop, Some(Pop::Notice { title, from, .. })) if title != from => return notch::dark(notch::of_name(title)),
            (Mode::Pop, Some(Pop::Notice { icon, .. })) => icon.clone(),
            (Mode::Pop, Some(Pop::Ring(_))) => return notch::dark(WARN),
            (Mode::Open(View::Call), _) => return notch::dark(Color::hex(if self.app.call.as_ref().is_some_and(|c| c.mic_muted == Some(true)) { 0x5A5FD0 } else { 0x2F9E6E })),
            (Mode::Open(View::Page(Name::Media)), _) => self.app.media.current.as_ref().and_then(|t| t.cover.clone()),
            _ => None,
        };
        i.map_or(notch::QUIET, |i| self.colour(&i))
    }
    fn tint(&mut self) -> Color {
        let to = self.tint_wanted();
        let t = self.n.blend.value.clamp(0.0, 1.0) as f32;
        if to != self.n.tint.1 {
            self.n.tint = (self.n.tint.0.mix(self.n.tint.1, t), to);
            // it grows in its colour already
            if self.h.value < 40.0 || !lively() { self.n.blend.snap(1.0); } else { self.n.blend.snap(0.0); self.n.blend.to(1.0); self.dirty = true; }
        }
        self.n.tint.0.mix(self.n.tint.1, self.n.blend.value.clamp(0.0, 1.0) as f32)
    }
    /// The line being sung, and how long until the next one. Nothing before the first, nor for an empty one.
    fn sung(&self) -> (Option<&str>, Option<f64>) {
        let (l, at) = (&self.app.lyrics.lines, self.app.position());
        let n = l.partition_point(|l| l.0 <= at);
        (n.checked_sub(1).map(|n| l[n].1.trim()).filter(|s| !s.is_empty()), l.get(n).map(|l| l.0 - at))
    }
    /// The tab at rest: what goes on now, the time, the battery, the language, and Tuck on its edge.
    fn draw_tab(&mut self, g: &Gfx, whole: Rect) {
        let a = self.body.value.clamp(0.0, 1.0) as f32;
        let r = Rect { h: notch::TAB, ..whole };
        let who = self.who(whole);
        let line = Text { color: TEXT.a(a), ..SMALL_FIGURE };
        let wide = |s: &str| g.measure(s, line).ceil() + 1.0;
        let playing = self.app.playing();
        let status = self.app.status();
        let docked = self.app.settings.dock.on;
        // ---- what there is to say, from the left
        let film = self.app.quick.seconds().map(kit::clock);
        // a call comes before what else there is to say; the song waits
        let call = self.app.call.clone();
        let (called, rings) = (call.is_some(), call.as_ref().map(|c| (pages::call::time(&self.app), self.app.icon(&c.path), c.mic_muted == Some(true))));
        let (voice, timer) = (self.app.audio.voice.as_ref().filter(|_| !called).map(|v| v.name.clone()), self.timer());
        let sung = if playing && voice.is_none() && !called { self.sung().0.map(str::to_string) } else { None };
        let song = self.app.media.current.as_ref().filter(|_| voice.is_none() && !called && (playing || self.lingers)).cloned();
        let load = self.app.downloads.active.first().map(|d| d.name.clone()).filter(|_| voice.is_none() && !called && song.is_none() && timer.is_none());
        let clock = timer.filter(|_| voice.is_none()).map(|(left, held)| (kit::clock(left), held));
        let idle = voice.is_none() && !called && song.is_none() && load.is_none() && clock.is_none();
        let words = voice.or(load.clone()).or(sung.clone().filter(|_| clock.is_none()));
        if words.as_deref().unwrap_or("") != self.n.line.0 { self.n.line = (words.clone().unwrap_or_default(), lively().then(Instant::now)); }
        let sign = if song.is_some() { 24.0 } else if idle || called && clock.is_none() { 0.0 } else { 20.0 };
        let (filmed, ringing) = (film.as_ref().map_or(0.0, |s| 12.0 + wide(s) + 22.0), rings.as_ref().map_or(0.0, |s| 22.0 + wide(&s.0) + 18.0));
        let said = words.as_ref().map_or(0.0, |s| wide(s).min(notch::LINE_MOST));
        let ticks = clock.as_ref().map_or(0.0, |c| wide(&c.0) + if song.is_some() { 24.0 } else { 0.0 });
        let beats = !called && (self.app.audio.voice.is_some() || playing && song.is_some());
        // ---- and what the taskbar said, as far as there is room: beside a line of a song only the time
        let room = sung.is_none() || clock.is_some();
        let low = status.battery.is_some_and(|b| b.low);
        let time = if idle || docked { wide(&status.time) } else { 0.0 };
        let battery = if status.battery.is_some() && ((idle || docked) && room || low) { 21.0 } else { 0.0 };
        let language = if !status.language.is_empty() && (idle || docked) && room { wide(&status.language) } else { 0.0 };
        let (mic, camera) = (!self.app.audio.mic_in_use.is_empty() && !called, !self.app.audio.camera_in_use.is_empty());
        let eyes = (mic as u8 + camera as u8) as f32 * 9.0;
        const PART: f32 = 9.0;
        let parts = [filmed, ringing, said, ticks, if beats { 14.0 } else { 0.0 }, time, battery, language, eyes];
        let (many, sum) = parts.iter().filter(|p| **p > 0.0).fold((0.0, 0.0), |(n, s), p| (n + 1.0, s + p));
        let his = self.slot.width(self.mood()) * HIS / 36.0 - HANGS;
        let want = (11.0 + sign + sum + PART * (many - 1.0f32).max(0.0) + his).max(notch::NARROW);
        if (want - self.n.wide).abs() > 0.5 { self.n.wide = want; self.dirty = true; }
        // ---- drawn: words from the left, the rest from Tuck towards them, so a tab on the move keeps both ends right
        g.clip(Rect::new(whole.x, r.y, whole.w, whole.h), 0.0, 1.0);
        let mut left = r.x + 11.0;
        let mark = |glyph: char, x: f32, c: Color| g.icon(glyph, Rect::new(x, r.y, 14.0, r.h), 14.0, c.a(a));
        self.n.stop = None;
        if let Some(s) = &film {
            g.circle(left + 4.0, r.cy(), 3.5, pages::quick::RED.a(a));
            g.text(s, Rect::new(left + 12.0, r.y, wide(s), r.h), line);
            // the square that ends it: a click there does not open the notch
            let x = left + 12.0 + wide(s) + 4.0;
            g.circle(x + 8.0, r.cy(), 8.0, TEXT.a(a * 0.22));
            g.rect(Rect::new(x + 5.0, r.cy() - 3.0, 6.0, 6.0), 1.5, line.color);
            self.n.stop = Some((x - 3.0 - r.x, 22.0));
            left += filmed + PART;
        }
        if let Some((s, icon, muted)) = &rings {
            let c = Rect::new(left, r.cy() - 8.0, 16.0, 16.0);
            match icon { Some(i) => g.image(i, c, 4.0, a), None => g.icon(notch::CALL, c, 14.0, line.color) }
            g.text(s, Rect::new(left + 22.0, r.y, wide(s), r.h), Text { color: pages::call::GREEN.a(a), ..line });
            g.icon(if *muted { '\u{F781}' } else { '\u{E720}' }, Rect::new(left + 22.0 + wide(s) + 4.0, r.y, 14.0, r.h), 13.0, if *muted { pages::call::RED } else { TEXT.a(0.8) }.a(a));
            left += ringing + PART;
        }
        let left = left;
        let mut end = who.x;
        if camera { end -= 6.0; g.circle(end + 3.0, r.cy(), 2.5, GOOD.a(a)); end -= 3.0; }
        if mic { end -= 6.0; g.circle(end + 3.0, r.cy(), 2.5, WARN.a(a)); end -= 3.0; }
        if eyes > 0.0 { end -= PART - 3.0; }
        self.n.language = (language > 0.0).then(|| (r.right() - (end - language - 4.0), language + 8.0));
        if language > 0.0 {
            let hot = self.over && self.language_at(whole).is_some_and(|l| l.contains(self.mouse.0, self.mouse.1));
            g.text(&status.language, Rect::new(end - language, r.y, language, r.h), Text { color: TEXT.a(a * if hot { 1.0 } else { 0.64 }), ..SMALL_FIGURE });
            end -= language + PART;
        }
        if let (true, Some(b)) = (battery > 0.0, status.battery) {
            let c = if b.plugged { GOOD } else if b.low { BAD } else { TEXT }.a(a);
            let shell = Rect::new(end - 20.0, r.cy() - 4.5, 17.0, 9.0);
            g.outline(shell.inset(0.5), 2.8, 1.0, c.a(0.75));
            g.rect(Rect::new(shell.right() + 1.0, r.cy() - 1.5, 1.5, 3.0), 0.7, c.a(0.75));
            let full = shell.inset(2.0);
            g.rect(Rect { w: (full.w * b.percent as f32 / 100.0).max(1.0), ..full }, 1.2, c);
            end -= battery + PART;
        }
        if time > 0.0 && !idle { g.text(&status.time, Rect::new(end - time, r.y, time, r.h), line); end -= time + PART; }
        if beats {
            // four small bars; without animations they stand
            let b = if lively() { self.app.wave.bars } else { [0.5, 0.9, 0.7, 0.4] };
            for (i, v) in b.into_iter().enumerate() { let h = 11.0 * (0.27 + 0.73 * v.clamp(0.0, 1.0)); g.rect(Rect::new(end - 14.0 + i as f32 * 4.0, r.cy() - h / 2.0, 2.0, h), 1.0, line.color); }
            end -= 14.0 + PART;
        }
        if idle { g.text(&status.time, Rect::new(left, r.y, time, r.h), line); }
        else {
            if !called || clock.is_some() { match (&song, &load) {
                (Some(t), _) => { let c = Rect::new(left - 2.0, r.cy() - 8.0, 16.0, 16.0); match &t.cover { Some(i) => g.image(i, c, 4.0, a), None => g.icon('\u{E8D6}', c, 13.0, line.color) } }
                (None, Some(_)) => mark('\u{E896}', left, ACCENT),
                _ if clock.is_none() => mark('\u{E8BD}', left, ACCENT),
                _ => {}
            } }
            let mut x = left + sign - if song.is_some() { 2.0 } else { 0.0 };
            if let Some((c, held)) = &clock {
                if song.is_some() { mark(if *held { '\u{E769}' } else { '\u{E916}' }, x, TEXT); x += 18.0; } else { mark(if *held { '\u{E769}' } else { '\u{E916}' }, left, TEXT); }
                g.text(c, Rect::new(x, r.y, wide(c), r.h), line);
            } else if let Some(s) = &words {
                // a new line comes up softly
                let new = self.n.line.1.map_or(1.0, |t| (t.elapsed().as_secs_f32() / 0.18).min(1.0));
                g.text(s, Rect::new(x, r.y + (1.0 - new) * 3.0, (end - x).max(0.0).min(said), r.h), Text { color: line.color.a(new), ..line });
            } else if song.is_some() && !playing { mark('\u{E769}', x, TEXT); }
        }
        g.unclip();
        let look = Look { free: end + 4.0, ..self.look(who) };
        if a < 0.995 { g.clip(Rect::new(0.0, 0.0, W, H), 0.0, a); }
        if !self.out.away() { self.slot.draw(g, who, look); }
        if a < 0.995 { g.unclip(); }
    }

    fn step_time(&mut self, now: Instant) {
        // pages follow the pointer: it comes, the island opens; it leaves, the island folds
        // but not a pointer that is only crossing it, on the way to a browser's tabs: it opens as soon as that slows down
        if self.open_at.is_some_and(|t| now >= t) { if self.over && self.aside.pace(self.clock_ms()) > if self.app.notch() { NOTCH_CROSSING } else { CROSSING } { self.open_at = Some(now + ms(25)); } else { self.open_at = None; if self.over && self.drag.is_none() && self.mode == Mode::Folded && !self.aside.yielding() { self.open(None); } } }
        let busy = self.pinned || self.keyboard || self.mem.down || self.dropping || self.mem.focus.is_some() || matches!(&self.mode, Mode::Open(View::Page(Name::Claude))) && !self.app.claude.is_empty();
        if std::mem::replace(&mut self.was_busy, busy) && !busy && !self.over { self.fold_at = Some(now + self.fold_after()); }
        if matches!(self.mode, Mode::Open(_)) { let s = self.shape(); self.room = self.room.around(s); }
        // still where the larger page was: wait until the mouse goes away from there (`passing`)
        let stays = matches!(self.mode, Mode::Open(_)) && self.room.w > 0.0 && self.room.inset(-NEAR).contains(self.mouse.0, self.mouse.1);
        if self.fold_at.is_some_and(|t| now >= t) { self.fold_at = None; if !self.over && !busy && !stays && matches!(self.mode, Mode::Open(_)) { self.go(Mode::Folded); } }
        let rings = self.pop.as_ref().is_some_and(|p| p.waits());
        if self.app.claude.is_empty() { self.asked = false; }
        // nobody can see it: the terminal asks instead of waiting for us
        if self.asked && self.hidden { self.asked = false; for r in std::mem::take(&mut self.app.claude) { self.app.ask(|s| s.data.claude.answer(r.id, claude::Decision::Terminal)); } }
        pages::quick::tick(&mut self.app);
        if let Some((words, film)) = self.app.quick.done.take() { self.dirty = true; self.show(Pop::Filmed(words, film)); }
        // a film or a game goes on: once nothing is recorded any more, away again
        if self.game && !self.hidden && !self.filming() && self.mode == Mode::Folded && self.pop.is_none() { self.hide(true); }
        if self.app.call.is_none() && self.mode == Mode::Open(View::Call) { self.go(Mode::Folded); }
        let looks = self.mode == Mode::Open(View::Call) && !self.hidden; self.app.calls(|c| c.listen(looks));
        if self.asked && !self.hidden && !rings && self.mem.focus.is_none() { self.asked = false; self.pop = None; self.pop_until = None; self.back = None; self.open(Some(Name::Claude)); }
        // whatever took a ring's place, it comes back; what waited its turn gets it
        if rings && self.mode != Mode::Pop { self.go(Mode::Pop); }
        if self.mode == Mode::Folded && self.pop.is_none() && !self.hidden { if let Some(p) = self.queue.pop_front() { self.pop_now(p); } }
        if self.pop_until.is_some_and(|t| now >= t) { if self.over { self.pop_until = Some(now + ms(1500)); } else { self.pop_done(); } }
        if self.ring_again.is_some_and(|t| now >= t) { chime(true); self.ring_again = if self.ring_until.is_some_and(|u| now < u) { Some(now + ms(2200)) } else { None }; }
        if self.mode == Mode::Pop && self.pop.is_none() { self.go(Mode::Folded); }
        let m = self.app.now().and_utc().timestamp() / 60;
        if m != self.minute { self.minute = m; if matches!(self.mode, Mode::Folded | Mode::Open(View::Page(Name::Home))) { self.dirty = true; } }

        // a while after the last page or pop-out the memory they took goes back
        if self.mode != Mode::Folded { self.busy_until = Some(now + TIDY); } else if self.busy_until.is_some_and(|t| now >= t) { self.busy_until = None; window::step("before giving back"); crate::keep::give_back(); window::step("giving back memory"); }

        // paused music stays in the pill for a moment, one click away
        if self.app.playing() { self.heard = Some(now); }
        let lingers = !self.app.playing() && self.app.media.current.is_some() && self.heard.is_some_and(|t| now < t + LINGERS);
        if lingers != self.lingers { self.lingers = lingers; self.dirty = true; }
        let playing = self.app.media.current.as_ref().filter(|t| t.playing).map(|t| t.player_id.clone());
        if let Some((what, id)) = self.duck.step(self.app.audio.voice.is_some(), playing.as_deref(), self.app.secs()) { self.app.ask(|s| s.media.set_playing(&id, what == Do::Resume)); }
        let sig = self.signals();
        if self.moods.step(sig, self.app.secs()) { self.dirty = true; }
        // the wave: only while something plays and the island can be seen; rests in a long silence
        let want = (self.app.playing() || self.app.audio.voice.is_some()) && (sig.idle < AWAY_AFTER || sig.video || self.app.audio.voice.is_some()) && !self.hidden && matches!(self.mode, Mode::Folded | Mode::Open(View::Page(Name::Media)));
        if want != self.listening { self.listening = want; self.app.ask(|s| s.audio.listen(want)); if !want { self.app.wave = Default::default(); } }
        if want { if let Some(w) = self.app.ask(|s| s.audio.wave()) { self.app.wave = w; } }
    }
    fn signals(&self) -> Signals {
        let t = self.app.media.current.as_ref().filter(|t| t.playing);
        Signals { idle: window::idle(), music: t.is_some_and(|t| !t.video), video: t.is_some_and(|t| t.video), free: self.mode == Mode::Folded && !self.hidden }
    }
    /// Moves without input: how soon is the next picture due?
    fn frame_due(&self) -> Option<f64> {
        if self.hidden { return None; }
        let mut d: Option<f64> = None;
        let mut soon = |t: f64| d = Some(d.map_or(t, |x: f64| x.min(t)));
        if self.mode == Mode::Folded {
            if !self.out.away() && let Some(t) = self.slot.next(self.look(self.who(self.shape()))) { soon(t); }
            if (self.app.playing() || self.app.audio.voice.is_some()) && self.app.wave.bars.iter().any(|b| *b > 0.01) { soon(1.0 / 30.0); } else if self.listening { soon(0.25); }
            if self.timer().is_some_and(|t| !t.1) { soon(1.0); }
            if self.app.notch() {
                if self.app.quick.seconds().is_some() || self.app.call.is_some() { soon(1.0); }
                if self.app.playing() && let Some(t) = self.sung().1 { soon(t.max(0.0) + 0.02); }
                if self.n.line.1.is_some_and(|t| t.elapsed().as_secs_f32() < 0.2) { soon(1.0 / 60.0); }
            }
        } else if let (Mode::Open(_), Some((_, p))) = (&self.mode, &self.page) {
            if let Some(t) = self.named { let left = NAMED_FOR - t.elapsed().as_secs_f32(); soon(left.max(1.0 / 60.0) as f64); }
            if let Some(b) = p.beat(&self.app) { soon(b.max(1.0 / 60.0)); } }
        d
    }
}

/// Does the user want things to move (Settings, Accessibility, Visual effects)?
/// Only programs and shortcuts: those go to the apps.
fn programs(f: &[std::path::PathBuf]) -> bool { !f.is_empty() && f.iter().all(|p| p.is_absolute() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("exe"))) }
pub(super) fn lively() -> bool { let mut on = windows::core::BOOL(1); unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()); } on.as_bool() }

/// Set by the real app: pictures and tests stay silent.
pub static CHIMES: std::sync::OnceLock<()> = std::sync::OnceLock::new();
/// Windows' own sounds: a soft one, or the one for a ring.
fn chime(ring: bool) { unsafe {
    if CHIMES.get().is_none() { return; }
    use windows::{core::w, Win32::Media::Audio::*};
    let _ = PlaySoundW(if ring { w!("Notification.Looping.Alarm") } else { w!("Notification.Default") }, None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
} }

impl Drop for Island { fn drop(&mut self) { if let Some((_, p)) = &mut self.page { p.leaving(&mut self.app); } self.app.finish(); self.app.ask(|s| s.data.flush()); } }

impl Scene for Island {
    fn input(&mut self, i: Input, x: f32, y: f32) {
        let now = Instant::now();
        self.mouse = (x, y);
        // he himself: a click, or he is picked up
        if self.grip.holds() || i == Input::Down && self.on_him(x, y) {
            let at = Self::cursor();
            let t = match i { Input::Down => Touch::Down(at.0, at.1), Input::Move => Touch::Move(at.0, at.1), Input::Up => Touch::Up(at.0, at.1), Input::Leave => Touch::Lost, _ => return };
            self.open_at = None; self.fold_at = None; self.over = i != Input::Leave;
            if let Some(e) = self.grip.does(t, window::scale()) { self.trip.push(e); }
            return;
        }
        match i {
            Input::Move => {
                // over the dots, the one under the mouse says its name
                let r = self.shape();
                if self.named.is_some() && if self.below() { y > r.bottom() - pages::STRIP } else if self.app.arabic { x < r.x + pages::RAIL } else { x > r.right() - pages::RAIL } { self.named = None; }
                self.called = false;
                // over the language it waits for a click
                if self.language_at(r).is_some_and(|l| l.contains(x, y)) || self.stop_at(r).is_some_and(|s| s.contains(x, y)) || self.on_him(x, y) { self.over = true; self.fold_at = None; self.open_at = None; self.dirty = true; if self.drag.is_none() { return; } } else if self.over && self.mode == Mode::Folded && self.open_at.is_none() && (self.status_wide() > 0.0 || self.n.language.is_some() || self.n.stop.is_some() || self.app.notch()) && self.drag.is_none() { self.open_at = Some(now + self.open_after()); }
                if !self.over { self.over = true; self.fold_at = None; if self.mode == Mode::Folded { self.open_at = Some(now + self.open_after()); } }
                if let Some(d) = &mut self.drag {
                    if !d.moved && (x - d.from.0).hypot(y - d.from.1) > 14.0 { d.moved = true; self.open_at = None; }
                    if d.moved { if self.app.settings.shape == Shape::Notch { window::follow_along(self.hwnd, d.from.0); } else { window::follow(self.hwnd, d.from); } return; }
                }
            }
            // also when the mouse was taken away with the button down (Alt+Tab, a lock screen)
            Input::Leave => { self.over = false; self.open_at = None; self.fold_at = Some(now + self.fold_after()); if self.drag.take().is_some_and(|d| d.moved) { window::moved(); } }
            Input::Down if self.mode == Mode::Folded => { self.drag = Some(Drag { from: (x, y), moved: false }); self.squash.kick(-1.2); self.dirty = true; return; }
            Input::Down if self.changed.elapsed() < ms(350) => return,
            Input::Up => if let Some(d) = self.drag.take() {
                if d.moved { if let Some(p) = if self.app.notch() { window::nearest_along() } else { window::nearest(self.hwnd) } { self.app.ask(|s| s.data.change(|c| c.position = p.clone())); if self.app.svc.is_none() { let mut c = (*self.app.settings).clone(); c.position = p; self.app.settings = c.into(); } } window::moved(); }
                else if self.stop_at(self.shape()).is_some_and(|s| s.contains(x, y)) { self.app.quick.stop(); }
                else if self.language_at(self.shape()).is_some_and(|l| l.contains(x, y)) { self.app.next_language(); }
                else if self.mode == Mode::Folded { self.open(None); }
                self.dirty = true; return;
            },
            Input::Right => { window::ask_menu(self.hwnd); return; }
            Input::Key(27) if self.mem.focus.is_none() => { self.go(Mode::Folded); return; }
            Input::Key(k @ (0x25 | 0x27)) if self.mem.focus.is_none() && self.below() => { self.turn(if (k == 0x27) != self.app.arabic { 1 } else { -1 }); return; }
            Input::Key(k @ (0x26 | 0x28)) if self.mem.focus.is_none() => { self.turn(if k == 0x28 { 1 } else { -1 }); return; }
            _ => {}
        }
        self.mem.input(i, x, y);
        if self.mode != Mode::Folded { self.dirty = true; }
    }
    fn hit(&self, x: f32, y: f32) -> bool { !self.hidden && !self.aside.yielding() && self.covers(x, y) }
    fn passing(&mut self, x: f32, y: f32, under: bool) {
        let inside = self.mode == Mode::Folded && !self.hidden && self.covers(x, y);
        let was = self.aside.yielding();
        let g = Glance { ms: self.clock_ms(), x: x as f64, y: y as f64, inside, at_top: y < if self.app.notch() { 1.5 } else { GAP } && self.side() == Side::Top, window_under: under, game: self.game && !self.filming() };
        if self.aside.step(g) != was { self.fade.to(if was { 1.0 } else { 0.12 }); self.dirty = true; }
        let away = |r: Rect, p: (f32, f32)| !r.inset(-NEAR).contains(p.0, p.1);
        if matches!(self.mode, Mode::Open(_)) && self.room.w > 0.0 && !self.over && !self.called && away(self.room, (x, y)) && self.fold_at.is_none() { self.fold_at = Some(Instant::now() + self.fold_after()); }
        self.mouse = (x, y);
        // his eyes follow: a picture only when they really turn, and no more than he needs
        if self.mode == Mode::Folded && !self.hidden && self.mood() == Mood::Awake && !self.out.away() && let Some(t) = self.slot.next(self.look(self.who(self.shape()))) {
            let at = Instant::now() + Duration::from_secs_f64(t);
            self.next_frame = Some(self.next_frame.map_or(at, |n| n.min(at)));
        }
    }
    fn full_screen(&mut self, on: bool) { self.widgets.covered(on); self.game = on; self.hide(on); }
    fn redraw(&mut self) { self.slide = None; self.dirty = true; }
    fn outside(&mut self) { if self.pinned || std::mem::take(&mut self.called) && matches!(self.mode, Mode::Open(_)) { self.pinned = false; self.go(Mode::Folded); } }
    fn test_page(&mut self, n: usize) { match n { 100 => self.go(Mode::Open(View::Settings)), 101 => self.go(Mode::Open(View::Command)), 102 => self.go(Mode::Open(View::Quick)), 103 => self.go(Mode::Open(View::Widgets)), n => self.open(Name::ALL.get(n).copied()) } self.over = true; self.fold_at = None; }
    fn test_fold(&mut self) { self.go(Mode::Folded); }
    fn test_break(&mut self, part: usize) { if part == 0 { panic!("asked to"); } if part == 20 || part == 21 { self.app.ask(|s| s.audio.set_mic_muted(part == 20)); return; } self.app.ask(|s| match part { 1 => s.media.break_down(), 2 => s.audio.break_down(), 3 => s.control.break_down(), _ => s.notify.break_down() }); }
    fn test_trip(&mut self, n: usize) { self.trip.extend([Trip::Music(true), Trip::Music(false), Trip::Ticked, Trip::TimerDone, Trip::Message, Trip::Prayer, Trip::Rain(true), Trip::Low(true), Trip::Night(true), Trip::Night(false), Trip::Idle, Trip::Click].get(n).cloned()); }
    fn state(&self) -> String {
        let a = &self.app;
        let r = self.shape();
        serde_json::json!({
            "mode": format!("{:?}", self.mode), "pop": self.pop.as_ref().map(|p| format!("{p:?}").split(['(', ' ']).next().unwrap_or("").to_string()), "queue": self.queue.len(), "mood": format!("{:?}", self.moods.mood()), "hidden": self.hidden, "faded": self.aside.yielding(),
            "shape": [r.x, r.y, r.w, r.h], "side": format!("{:?}", self.side()), "arabic": a.arabic, "keyboard": self.keyboard, "listening": self.listening, "frames": self.frames,
            "track": a.media.current.as_ref().map(|t| serde_json::json!({"playing": t.playing, "video": t.video, "cover": t.cover.is_some(), "duration": t.duration, "position": a.position(), "seek": t.can_seek, "title_known": !t.title.is_empty()})), "players": a.media.players.len(), "lyrics": a.lyrics.lines.len(),
            "wave": a.wave.bars, "volume": a.audio.volume, "muted": a.audio.muted, "apps_with_sound": a.audio.apps.len(), "outputs": a.audio.outputs.len(), "mic_muted": a.audio.mic_muted, "mic_users": a.audio.mic_in_use.len(), "camera_users": a.audio.camera_in_use.len(),
            "control": {"wifi": a.control.wifi, "bluetooth": a.control.bluetooth, "airplane": a.control.airplane, "night": a.control.night_light, "dark": a.control.dark_mode, "network": a.control.network.is_some(), "power": a.control.power_mode.map(|p| format!("{p:?}")), "brightness": a.control.brightness, "battery": a.control.battery.map(|b| b.0), "language": a.control.language, "vpns": a.control.vpns.len()},
            "access": a.ask(|s| format!("{:?}", s.notify.access())), "popups": crate::sys::notify::popup_state(), "notices": a.notices.len(), "test_notices": a.notices.iter().filter(|n| n.body == "Tuck test, ignore").count(),
            "tuck": self.out.told(), "places": self.world.places.iter().map(|p| (format!("{:?}", p.id), [p.l, p.t, p.r, p.b])).collect::<Vec<_>>(), "home": [self.world.home.x, self.world.home.y], "covered_places": self.world.over.len(),
            "countdown": a.timers.countdown.as_ref().map(|c| (c.run.left_ms(a.tick()), c.run.paused())), "pomodoro": a.timers.pomodoro.is_some(), "stopwatch": a.timers.stopwatch.since.is_some(), "alarms": a.timers.alarms.len(), "reminders": a.timers.reminders.len(),
            "events": a.calendar.events.len(), "weather": a.weather.report.is_some(), "downloads": a.downloads.active.len(), "clips": a.clip.len(), "notes": a.notes.len(), "todo": a.todo.len(), "done": a.todo.iter().filter(|t| t.done).count(), "shelf": a.shelf.len(), "icons": a.icons.len(), "claude": a.claude.len(), "voice": a.audio.voice.is_some(), "pinned": self.pinned, "away_ms": window::longest_away(), "spots": self.mem.spots.iter().map(|(i, r)| (format!("{i:x}"), [r.x, r.y, r.w, r.h])).collect::<Vec<_>>(),
        }).to_string()
    }
    fn dropping(&mut self, on: bool, what: Option<window::Dropped>) {
        if on == self.dropping { return; }
        self.dropping = on; self.dirty = true; self.squash.kick(if on { 1.5 } else { -1.0 });
        if std::mem::take(&mut self.preview) { self.pop_done(); }
        // says beforehand what letting go will do
        if let (Some(d), Mode::Folded) = (what, &self.mode) {
            let named = |p: &std::path::Path| p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (glyph, title, does) = match &d {
                window::Dropped::Files(f) if programs(f) => ('\u{E710}', named(&f[0]), "Let go to add it to your apps"),
                window::Dropped::Files(f) => ('\u{E8B7}', f.first().map(|p| named(p)).unwrap_or_default(), "Let go to keep it on the shelf"),
                window::Dropped::Text(t) => ('\u{E774}', t.trim().chars().take(80).collect(), "Let go to open it in the browser"),
            };
            let does = self.word(does);
            self.preview = true;
            self.pop_now(Pop::Say(glyph, title, does));
            self.pop_until = None;
        }
    }
    fn dropped(&mut self, d: window::Dropped) {
        self.dropping = false;
        if std::mem::take(&mut self.preview) { self.pop = None; }
        match d {
            // programs and shortcuts go to the apps, everything else on the shelf
            window::Dropped::Files(f) if programs(&f) => {
                let paths: Vec<String> = f.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                self.app.ask(|s| s.data.change(|c| for p in paths { if !c.favourites.iter().any(|o| o.eq_ignore_ascii_case(&p)) { c.favourites.push(p); } }));
                let t = self.word("Added to your apps"); let n = f[0].file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.show(Pop::Say('\u{E73E}', t, n));
            }
            window::Dropped::Files(f) => { self.app.ask(|s| s.data.shelf.add(&f)); let t = self.word("Kept on the shelf"); let n = f.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); self.show(Pop::Say('\u{E8B7}', t, n)); }
            window::Dropped::Text(t) => { let url = window::web_address(&t); self.app.ask(|s| s.data.apps.open_web(&url)); let w = self.word("Opened in the browser"); self.show(Pop::Say('\u{E774}', w, t.trim().chars().take(80).collect())); }
        }
    }
    fn arabic(&self) -> bool { self.app.arabic }
    fn tuck(&self) -> Option<Mood> { self.app.settings.tuck }
    fn position(&self) -> data::settings::Position { data::settings::Position { side: self.side(), ..self.app.settings.position.clone() } }
    fn command(&mut self, c: window::Command) {
        // says only what he does, whatever else is going on
        if let window::Command::Tuck(m) = c { self.app.ask(|s| s.data.change(|c| c.tuck = m)); return; }
        if self.pop.as_ref().is_some_and(|p| p.waits()) && c != window::Command::Quit { return; }
        self.called = !self.over;
        if self.hidden { self.hidden = false; self.fade.to(1.0); }
        match c {
            window::Command::Bar => if self.mode == Mode::Open(View::Command) { self.go(Mode::Folded) } else { self.go(Mode::Open(View::Command)) },
            window::Command::Toggle => if matches!(self.mode, Mode::Open(_)) { self.go(Mode::Folded) } else { self.open(None) },
            window::Command::Settings => self.go(Mode::Open(View::Settings)),
            window::Command::Tuck(_) => {}
            window::Command::Quit => self.app.want(Want::Quit),
        }
        self.fold_at = None;
    }
    fn message(&mut self, _h: HWND, m: u32, w: WPARAM, _l: LPARAM) -> Option<LRESULT> {
        if m == crate::bus::WM_BUS { return Some(LRESULT(0)); }   // `step` empties the inbox
        // 0: the shutdown was cancelled
        if m == WM_ENDSESSION && w.0 != 0 { self.app.finish(); if let Some((_, p)) = &mut self.page { p.leaving(&mut self.app); } self.app.ask(|s| s.data.flush()); crate::sys::notify::restore(); crate::sys::taskbar::end(); return Some(LRESULT(0)); }
        // the wallpaper, transparency, 24 hours: Windows tells of all of them this way
        if m == WM_SETTINGCHANGE { self.renew_look(); self.widgets.stale(); }
        if m == WM_CLIPBOARDUPDATE { self.app.ask(|s| s.data.clip.changed()); return Some(LRESULT(0)); }
        None
    }
    fn step(&mut self, dt: f64) -> bool {
        let now = Instant::now();
        let all = self.inbox.as_ref().map(|i| i.drain()).unwrap_or_default();
        for e in all { self.event(e); }
        if window::lost_keyboard() && self.keyboard {
            if let Some((_, p)) = &mut self.page { p.leaving(&mut self.app); }
            self.mem.focus = None; self.keyboard = false; self.pinned = false; window::keyboard(self.hwnd, false);
            if self.mode == Mode::Open(View::Command) { self.go(Mode::Folded); }
            if !self.over { self.fold_at = Some(now + self.fold_after()); }
        }
        if self.aside.yielding() && !self.game { window::look_again(); }
        self.step_time(now);
        self.widgets.step(&self.app);
        self.wants();
        self.aim();
        self.trips();
        let need = self.pinned || self.mem.focus.is_some() || self.mode == Mode::Open(View::Command);
        if need != self.keyboard { self.keyboard = need; window::keyboard(self.hwnd, need); if !need && !self.over { self.fold_at = Some(now + self.fold_after()); } }
        if self.next_frame.is_some_and(|t| now >= t) { self.next_frame = None; self.dirty = true; }
        if self.mem.wake().is_some_and(|t| now >= t) { self.dirty = true; }
        if self.slide.as_ref().is_some_and(|s| s.old.is_none() && s.at() >= 1.0) { self.slide = None; self.dirty = true; }
        if self.named.is_some_and(|t| t.elapsed().as_secs_f32() >= NAMED_FOR + NAME_GOES) { self.named = None; self.dirty = true; }
        if self.n.going.as_ref().is_some_and(|n| n.old.is_none() && n.at() >= 1.0) { self.n.going = None; self.dirty = true; }
        let mut moving = self.slide.is_some() || self.n.going.is_some();
        for s in [&mut self.w, &mut self.h, &mut self.squash, &mut self.fade, &mut self.body, &mut self.n.blend] { if !s.settled() { s.step(dt); moving = true; } }
        moving | std::mem::take(&mut self.dirty)
    }
    fn extent(&self) -> Rect {
        let r = self.shape();
        if self.app.notch() {
            // the shoulders and the shadow, a swelling, and at rest his legs
            let more = r.w.max(r.h) * (self.squash.value as f32 - 1.0).max(0.0) + if r.h > notch::TAB + 0.5 { notch::SHADE + 6.0 } else { 9.0 };
            return r.inset(-more.max(if self.mode == Mode::Folded { HIS * 1.8 } else { 0.0 }));
        }
        // pressed or dropped on, it swells for a moment; the outline and its soft edge reach a little further
        let more = r.w.max(r.h) * (self.squash.value as f32 - 1.0).max(0.0) + 3.0;
        // Tuck hangs out below, or leans over the side
        let hangs = if self.mode == Mode::Folded && self.slot.outside() { r.w.min(r.h) * 1.8 } else { 0.0 };
        r.inset(-more - hangs)
    }
    fn far(&self) -> bool { self.mode == Mode::Folded && !self.over && self.drag.is_none() && !self.near(EYES) }
    fn draw(&mut self, g: &Gfx) {
        self.mem.spots.clear();
        self.frames += 1;
        let r = self.shape();
        let a = self.fade.value.clamp(0.0, 1.0) as f32;
        if a > 0.005 {
            let whole = Rect::new(0.0, 0.0, W, H);
            self.keep_old(g, r);
            let notched = self.app.notch();
            if notched { g.tinted.set(true); self.keep_going(g, r); }
            if a < 0.995 { g.clip(whole, 0.0, a); }
            let s = self.squash.value as f32;
            let anchor = match self.side() { Side::Top => (r.cx(), r.y), Side::Bottom => (r.cx(), r.bottom()), Side::Left => (r.x, r.cy()), Side::Right => (r.right(), r.cy()) };
            g.transform(s, anchor.0, anchor.1, 0.0, 0.0);
            let rad = self.radius();
            if notched { let t = self.tint(); notch::body(g, r, t); }
            else { g.rect(r, rad, BLACK); g.outline(r.inset(0.5), rad, 1.0, if self.dropping { ACCENT } else { Color::hex(0xFFFFFF).a(0.14) }); }
            let body = self.body.value.clamp(0.0, 1.0) as f32;
            // what a page has keeps clear of the round feet: its sides are clip enough, and a mask of the whole shape takes as long as the page
            if let Some(n) = &self.n.going && let Some(p) = &n.was { g.clip(r, 0.0, 1.0); g.show(p, 0.0, 0.0, 1.0 - n.at()); g.unclip(); }
            // the tab clips its own words: he sits on its edge
            let peeks = self.mode == Mode::Folded && (notched || self.slot.outside());
            // only Tuck's lamp and an island on the move reach into the round corners
            let round = if self.mode == Mode::Folded { self.mood() == Mood::Read } else { !self.w.settled() || !self.h.settled() };
            if notched && !peeks { g.clip(r, 0.0, body); }
            else if !peeks { g.clip(r, if round { rad } else { 0.0 }, if self.mode == Mode::Folded { 1.0 } else { body }); }
            match self.mode { Mode::Folded => self.draw_folded(g, r), Mode::Pop => self.draw_pop(g, r), Mode::Open(_) => self.draw_open(g, r) }
            if !peeks { g.unclip(); }
            g.tinted.set(false);
            g.transform(1.0, 0.0, 0.0, 0.0, 0.0);
            if a < 0.995 { g.unclip(); }
        }
        if self.mem.end() { self.dirty = true; }
        self.next_frame = self.frame_due().map(|d| Instant::now() + Duration::from_secs_f64(d));
    }
    fn wake(&self) -> Option<Instant> {
        let now = Instant::now();
        let mood = now + Duration::from_secs_f64(self.moods.next_look(self.signals(), self.app.secs()));
        use chrono::Timelike;
        let minute = now + Duration::from_secs(60 - self.app.now().second().min(59) as u64);
        // a mouse resting on the faded island brings it back
        let duck = self.duck.wake().map(|t| now + Duration::from_secs_f64((t - self.app.secs()).max(0.0) + 0.01));
        let rest = (self.aside.yielding() && !self.game).then(|| now + ms(80));
        let gone = self.heard.filter(|_| self.lingers).map(|t| t + LINGERS);
        [self.widgets.wake(), self.busy_until.filter(|_| self.mode == Mode::Folded), gone, duck, rest, self.open_at, self.fold_at, self.pop_until, self.ring_again, self.next_frame, self.mem.wake(), Some(mood), Some(minute)].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::{settings::Settings, timer::Alarm, Update}, sys::notify::Notice};
    use std::sync::Arc;
    fn island() -> Island { shaped(Shape::Notch) }
    fn shaped(shape: Shape) -> Island { let mut i = Island::new(App::new(Arc::new(Settings { shape, ..Default::default() }), false), None, HWND::default()); tick(&mut i); i }
    fn tick(i: &mut Island) { for _ in 0..5 { i.step(1.0 / 60.0); } }
    fn ring(i: &mut Island, id: u64) { i.event(Event::Data(Update::Rang(Ring::Alarm(Alarm { id, ..Default::default() })))); tick(i); }
    fn notice(i: &mut Island, id: u32) { i.event(Event::Notice(Notice { id, app_id: "a".into(), app: "A".into(), title: "t".into(), body: "b".into(), icon: None, at: chrono::Local::now(), old: false })); tick(i); }
    fn asks(i: &mut Island, id: u64) { i.event(Event::Data(Update::Claude(claude::Event::Asks(claude::Request { id, tool: "Bash".into(), what: "x".into(), description: "".into(), input: "".into(), cut: false, project: "p".into(), folder: "".into() })))); tick(i); }
    fn ringing(i: &Island) -> Option<u64> { match (&i.mode, &i.pop) { (Mode::Pop, Some(Pop::Ring(Ring::Alarm(a)))) => Some(a.id), _ => None } }
    const CLAUDE: Mode = Mode::Open(View::Page(Name::Claude));

    #[test] fn the_picker_called_from_a_widget_waits_for_the_mouse() {
        use crate::widgets::{board::News, draw::Action, host::Event as Did};
        for (did, view) in [(Did::Choose, View::Widgets), (Did::Click(Action::Setup), View::Widgets), (Did::Click(Action::Open(Name::Notes)), View::Page(Name::Notes))] {
            let mut i = Island::new(App::new(Arc::default(), false), None, HWND::default());
            i.event(Event::Widgets(News::Did(did))); i.room = Rect::new(200.0, 0.0, 360.0, 400.0);
            i.passing(-900.0, 900.0, false);
            assert!(i.mode == Mode::Open(view) && i.fold_at.is_none());
            i.outside(); assert!(i.mode == Mode::Folded);
        }
    }
    #[test] fn a_private_app_says_only_that_something_came() {
        let mut i = island();
        let show = |i: &mut Island, how| { let mut s = (*i.app.settings).clone(); s.notices.set("a", how); i.app.settings = Arc::new(s); notice(i, 1); let t = match &i.pop { Some(Pop::Notice { title, body, .. }) => Some((title.clone(), body.clone())), _ => None }; if i.pop.is_some() { i.pop_done(); tick(i); } t };
        assert_eq!(show(&mut i, Shows::All), Some(("t".into(), "b".into())));
        assert_eq!(show(&mut i, Shows::Private), Some(("A".into(), "New notification".into())));
        assert_eq!(show(&mut i, Shows::Nothing), None);
    }
    #[test] fn a_long_message_makes_room_for_more() {
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        for (shape, low, tall) in [(Shape::Island, 72.0, 98.0), (Shape::Notch, 70.0, 102.0)] {
        let mut i = shaped(shape);
        for (n, body, high) in [(1, "short".to_string(), low), (2, "a longer message ".repeat(30), tall), (3, "short again".into(), low)] {
            i.event(Event::Notice(Notice { id: n, app_id: "a".into(), app: "A".into(), title: "t".into(), body, icon: None, at: chrono::Local::now(), old: false }));
            for _ in 0..5 { i.step(1.0 / 60.0); g.begin(); i.draw(&g); g.present().unwrap(); }
            assert_eq!(i.goal().1, high); i.pop_done(); tick(&mut i);
        } }
    }
    #[test] fn a_drop_is_announced_before_it_happens() {
        let mut i = island();
        let says = |i: &Island| match &i.pop { Some(Pop::Say(_, _, b)) => Some(b.clone()), _ => None };
        for (what, does) in [(window::Dropped::Files(vec!["C:/a/b.lnk".into()]), "Let go to add it to your apps"), (window::Dropped::Files(vec!["C:/a/b.png".into()]), "Let go to keep it on the shelf"), (window::Dropped::Text("x.com".into()), "Let go to open it in the browser")] {
            i.dropping(true, Some(what)); for _ in 0..20 { tick(&mut i); }
            assert_eq!(says(&i).as_deref(), Some(does));
            i.dropping(false, None); tick(&mut i); assert!(i.pop.is_none() && i.mode == Mode::Folded);
        }
        i.dropping(true, Some(window::Dropped::Files(vec!["C:/a/b.png".into()]))); tick(&mut i);
        i.dropped(window::Dropped::Files(vec!["C:/a/b.png".into()])); tick(&mut i);
        assert!(says(&i).is_some_and(|s| s == "b.png") && i.pop_until.is_some());
        ring(&mut i, 1); i.dropping(true, Some(window::Dropped::Text("x".into()))); tick(&mut i); assert_eq!(Some(1), ringing(&i));
    }
    #[test] fn what_a_command_opens_waits_for_the_mouse() {
        let mut i = island();
        i.command(window::Command::Settings); for _ in 0..40 { tick(&mut i); }
        i.passing(5000.0, 900.0, false); assert!(i.fold_at.is_none() && i.mode == Mode::Open(View::Settings));
        i.input(Input::Move, W / 2.0, 60.0); i.input(Input::Leave, 0.0, 0.0); assert!(i.fold_at.is_some());
        let mut i = island();
        i.command(window::Command::Settings); tick(&mut i); i.outside(); assert_eq!(Mode::Folded, i.mode);
    }
    #[test] fn two_alarms_are_both_answered() {
        let mut i = island();
        ring(&mut i, 1); ring(&mut i, 2); notice(&mut i, 9);
        assert_eq!(Some(1), ringing(&i)); i.pop_done(); tick(&mut i);
        assert_eq!(Some(2), ringing(&i)); i.pop_done(); tick(&mut i);
        assert!(matches!(i.pop, Some(Pop::Notice { .. }))); i.pop_done(); tick(&mut i);
        assert_eq!(Mode::Folded, i.mode);
    }
    #[test] fn nothing_hides_a_ringing_alarm() {
        let mut i = island();
        ring(&mut i, 1);
        i.command(window::Command::Toggle); tick(&mut i); assert_eq!(Some(1), ringing(&i));
        i.full_screen(true); tick(&mut i); assert!(ringing(&i) == Some(1) && !i.hidden);
        i.pop_done(); tick(&mut i); assert!(i.hidden && i.mode == Mode::Folded);
        i.full_screen(false); tick(&mut i); assert!(!i.hidden);
    }
    #[test] fn an_alarm_rings_over_a_film() { let mut i = island(); i.full_screen(true); tick(&mut i); ring(&mut i, 1); assert!(ringing(&i) == Some(1) && !i.hidden); }
    #[test] fn the_page_comes_back_after_a_ring() {
        let mut i = island();
        i.open(Some(Name::Notes)); tick(&mut i);
        ring(&mut i, 1); assert_eq!(Some(1), ringing(&i));
        i.pop_done(); assert_eq!(Mode::Open(View::Page(Name::Notes)), i.mode); assert!(i.page.is_some());
    }
    #[test] fn claude_waits_for_the_alarm_and_leaves_when_answered() {
        let mut i = island();
        ring(&mut i, 1); asks(&mut i, 7); assert_eq!(Some(1), ringing(&i));
        i.pop_done(); tick(&mut i); assert_eq!(CLAUDE, i.mode);
        i.event(Event::Data(Update::Claude(claude::Event::Gone(7)))); tick(&mut i);
        std::thread::sleep(FOLD_AFTER + ms(30)); tick(&mut i); assert_eq!(Mode::Folded, i.mode);
    }
    #[test] fn claude_does_not_interrupt_typing_or_a_film() {
        let mut i = island();
        i.open(Some(Name::Notes)); i.mem.focus = Some(1); asks(&mut i, 7); assert_eq!(Mode::Open(View::Page(Name::Notes)), i.mode);
        i.mem.focus = None; tick(&mut i); assert_eq!(CLAUDE, i.mode);
        let mut i = island();
        i.full_screen(true); asks(&mut i, 7); assert!(i.mode == Mode::Folded && i.app.claude.is_empty());
    }
    #[test] fn notices_wait_for_the_film_to_end() { let mut i = island(); i.full_screen(true); notice(&mut i, 1); assert!(i.pop.is_none()); i.full_screen(false); tick(&mut i); assert!(i.pop.is_some()); }
    #[test] fn a_mouse_at_work_elsewhere_costs_no_pictures() {
        let mut i = island();
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let mut run = |i: &mut Island, secs: f32| { let (t, mut n) = (Instant::now(), 0); while t.elapsed().as_secs_f32() < secs { let x = 900.0 + (t.elapsed().as_secs_f32() * 9.0).sin() * 200.0; i.passing(x, 700.0, true); if i.step(1.0 / 60.0) { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); n += 1; } std::thread::sleep(ms(6)); } n };
        run(&mut i, 7.5);
        let n = run(&mut i, 2.0);
        // a blink or two; following the mouse all the time would be sixty
        assert!(n <= 32, "{n} pictures in two seconds");
    }
    #[test] fn a_pointer_on_its_way_past_does_not_open_it() {
        // 500 pixels a second: aiming at a browser's tab, not at the pill
        let mut i = island();
        let (from, t) = (W / 2.0 - 60.0, Instant::now());
        loop {
            let x = from + t.elapsed().as_secs_f32() * 500.0;
            if x > W / 2.0 + 60.0 { break; }
            i.passing(x, 30.0, true); i.input(Input::Move, x, 30.0); i.step(1.0 / 60.0);
            std::thread::sleep(ms(8));
        }
        assert_eq!(Mode::Folded, i.mode);
        // and there it stops
        let t = Instant::now(); while matches!(i.mode, Mode::Folded) && t.elapsed() < ms(400) { i.step(1.0 / 60.0); std::thread::sleep(ms(8)); }
        assert!(matches!(i.mode, Mode::Open(_)) && t.elapsed() < ms(250), "{:?}", t.elapsed());
    }
    #[test] fn a_click_aimed_at_the_pill_does_not_hit_the_page() {
        let mut i = island();
        i.input(Input::Move, W / 2.0, 10.0); std::thread::sleep(i.open_after() + ms(20)); tick(&mut i);
        assert!(matches!(i.mode, Mode::Open(_)));
        i.input(Input::Down, W / 2.0, 10.0); assert!(!i.mem.down);
    }
    #[test] fn a_drag_ends_when_the_mouse_is_taken_away() { let mut i = island(); i.input(Input::Down, W / 2.0, 10.0); assert!(i.drag.is_some()); i.input(Input::Leave, 0.0, 0.0); assert!(i.drag.is_none()); }
    fn heard(i: &mut Island, volume: f32) { let a = crate::sys::audio::State { volume, outputs: vec![crate::sys::audio::Output { id: "a".into(), name: "A".into(), current: true }], ..Default::default() }; i.event(Event::Audio(a)); tick(i); }
    #[test] fn a_new_volume_shows_and_the_first_reading_does_not() {
        let mut i = island();
        heard(&mut i, 0.5); assert_eq!(Mode::Folded, i.mode);
        heard(&mut i, 0.6); assert!(matches!(i.pop, Some(Pop::Level(_, v)) if v == 0.6));
        heard(&mut i, 0.7); assert!(matches!(i.pop, Some(Pop::Level(_, v)) if v == 0.7));
        ring(&mut i, 1); assert_eq!(Some(1), ringing(&i));
        heard(&mut i, 0.9); assert_eq!(Some(1), ringing(&i));   // an alarm is not pushed aside
    }
    #[test] fn a_bluetooth_device_shows_when_it_comes_and_the_first_list_does_not() {
        use crate::sys::control::{Device, State};
        let mut i = island();
        let list = |on: bool, connected: bool| Event::Control(State { bluetooth: Some(on), devices: vec![Device { id: "h".into(), name: "WH-1000XM5".into(), connected, battery: Some(80), ..Default::default() }], ..Default::default() });
        i.event(list(true, true)); tick(&mut i); assert!(i.pop.is_none());
        i.event(list(true, false)); tick(&mut i); assert!(matches!(&i.pop, Some(Pop::Status(_, _, n, v)) if n == "WH-1000XM5" && v == "Disconnected"));
        i.pop_done(); i.event(list(true, true)); tick(&mut i); assert!(matches!(&i.pop, Some(Pop::Status(_, _, _, v)) if v == "80%"));
        i.pop_done(); i.event(list(false, false)); tick(&mut i); assert!(i.pop.is_none(), "Bluetooth was turned off");
    }
    #[test] fn it_opens_on_the_clock_and_rests_there() {
        let mut i = island();
        i.open(Some(Name::Notes)); i.go(Mode::Folded); i.open(None);
        assert_eq!(Mode::Open(View::Page(Name::Home)), i.mode);
        i.over = true;
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let mut run = |i: &mut Island, n: usize| (0..n).filter(|_| { let d = i.step(1.0 / 60.0); if d { g.begin(); i.draw(&g); g.present().unwrap(); } d }).count();
        run(&mut i, 240);
        // the minute may turn while we look
        assert!(run(&mut i, 240) <= 1);
    }
    #[test] fn a_turned_page_slides_says_its_name_and_comes_to_rest() {
        let mut i = shaped(Shape::Island);
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let mut run = |i: &mut Island, s: f32| { let (t, mut n) = (Instant::now(), 0); while t.elapsed().as_secs_f32() < s { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); n += 1; } std::thread::sleep(ms(4)); } n };
        i.open(Some(Name::Notes)); i.over = true; run(&mut i, 1.0);
        i.input(Input::Key(0x28), 0.0, 0.0);
        assert_eq!(Mode::Open(View::Page(Name::Clipboard)), i.mode);
        assert!(i.named.is_some() && i.slide.is_some() == lively());
        run(&mut i, 1.3);
        assert!(i.named.is_none() && i.slide.is_none());
        assert!(run(&mut i, 0.5) <= 1, "still drawing");
    }
    #[test] fn a_pinned_page_stays_until_a_click_elsewhere() {
        let mut i = island();
        i.open(Some(Name::Todo)); i.pinned = true; tick(&mut i);
        i.input(Input::Leave, 0.0, 0.0); std::thread::sleep(FOLD_AFTER + ms(30)); tick(&mut i); assert!(matches!(i.mode, Mode::Open(_)));
        i.outside(); assert_eq!(Mode::Folded, i.mode); assert!(!i.pinned);
    }
    #[test] fn a_smaller_page_does_not_slip_away() {
        let mut i = island();
        i.go(Mode::Open(View::Settings)); i.input(Input::Move, W / 2.0, 100.0);
        for _ in 0..240 { i.step(1.0 / 60.0); }
        let low = i.shape().bottom() - 10.0;
        i.input(Input::Move, W / 2.0, low); i.passing(W / 2.0, low, true);
        i.go(Mode::Open(View::Page(Name::Todo)));
        for _ in 0..240 { i.step(1.0 / 60.0); }
        assert!(i.shape().bottom() < low, "the new page is smaller");
        i.input(Input::Leave, W / 2.0, low); std::thread::sleep(FOLD_AFTER + ms(30)); tick(&mut i);
        assert!(matches!(i.mode, Mode::Open(_)), "the mouse did not move: it stays");
        i.passing(W / 2.0, 590.0, true); std::thread::sleep(FOLD_AFTER + ms(30)); tick(&mut i);
        assert_eq!(Mode::Folded, i.mode);
    }
    // ---- the notch
    /// The mouse as `window::track` tells of it: on the outline the notch hears it, anywhere else only that it passes.
    fn mouse(i: &mut Island, x: f32, y: f32) { i.passing(x, y, true); if i.hit(x, y) { i.input(Input::Move, x, y); } else if i.over { i.input(Input::Leave, x, y); } i.step(1.0 / 60.0); }
    fn drawn() -> Island { let mut i = island(); let g = Gfx::offscreen(W, H, 1.0).unwrap(); for _ in 0..200 { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } } i }
    /// Goes from one place to the other at so many pixels a second. Was it ever anything but folded?
    fn travels(i: &mut Island, a: (f32, f32), b: (f32, f32), speed: f32) -> bool {
        let (t, long) = (Instant::now(), (b.0 - a.0).hypot(b.1 - a.1));
        let mut opened = false;
        loop {
            let k = (t.elapsed().as_secs_f32() * speed / long).min(1.0);
            mouse(i, a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            opened |= i.mode != Mode::Folded;
            if k >= 1.0 { return opened; }
            std::thread::sleep(ms(7));
        }
    }
    #[test] fn a_mouse_on_its_way_to_a_tab_or_title_bar_does_not_open_the_notch() {
        let c = W / 2.0;
        // along the top through the tab, from slow to a flick; across it from below; down out of the screen's edge
        for speed in [150.0, 320.0, 700.0, 2500.0] { for (a, b) in [((c - 130.0, 12.0), (c + 130.0, 12.0)), ((c + 130.0, 2.0), (c - 130.0, 2.0)), ((c - 90.0, 160.0), (c + 100.0, 8.0)), ((c, 0.0), (c - 60.0, 90.0))] {
            let mut i = drawn();
            assert!(!travels(&mut i, a, b, speed), "{a:?} to {b:?} at {speed}");
            // and having arrived beside or below it, it stays folded
            let t = Instant::now(); while t.elapsed() < ms(350) { mouse(&mut i, b.0, b.1); std::thread::sleep(ms(15)); }
            assert_eq!(Mode::Folded, i.mode, "after {a:?} to {b:?} at {speed}");
        } }
    }
    #[test] fn a_click_on_him_is_his_and_the_rest_of_the_tab_still_opens() {
        let mut i = drawn(); let r = i.shape(); let (fx, fy, k) = i.feet(r);
        let him = (fx, fy - 9.0 * k);
        assert!(i.on_him(him.0, him.1) && !i.on_him(r.x + 20.0, 10.0) && !i.on_him(r.cx(), 10.0));
        mouse(&mut i, him.0, him.1); std::thread::sleep(ms(500)); tick(&mut i);
        assert!(i.mode == Mode::Folded, "the mouse may rest on him");
        for e in [Input::Down, Input::Up] { i.input(e, him.0, him.1); }
        assert!(i.mode == Mode::Folded && matches!(i.trip[..], [Trip::Click]));
        // Do Not Disturb: he is part of the notch again
        let mut s = (*i.app.settings).clone(); s.notices.quiet = true; i.app.settings = s.into();
        assert!(!i.on_him(him.0, him.1));
        i.input(Input::Down, r.cx(), 10.0); i.input(Input::Up, r.cx(), 10.0); assert!(matches!(i.mode, Mode::Open(_)));
    }
    #[test] fn a_mouse_that_comes_to_rest_on_it_opens_it() {
        let mut i = drawn(); let c = W / 2.0;
        travels(&mut i, (c - 20.0, 200.0), (c - 20.0, 9.0), 700.0);
        let t = Instant::now(); while i.mode == Mode::Folded && t.elapsed() < ms(900) { i.step(1.0 / 60.0); std::thread::sleep(ms(7)); }
        assert!(matches!(i.mode, Mode::Open(_)) && t.elapsed() < ms(420), "{:?}", t.elapsed());
    }
    #[test] fn clicks_beside_the_tab_belong_to_the_window_below() {
        let i = drawn(); let r = i.shape();
        assert!(r.y == 0.0 && r.h == notch::TAB && i.hit(r.cx(), 0.0));
        // `hit` false: the window is see-through for the mouse there. Everywhere around, shoulders and his legs too.
        for x in 0..W as i32 { for y in 0..60 { let (x, y) = (x as f32 + 0.5, y as f32 + 0.5); assert!(!i.hit(x, y) || r.contains(x, y), "{x},{y}"); } }
        assert!(!i.hit(r.x - 3.0, 1.0) && !i.hit(r.right() + 3.0, 1.0) && !i.hit(r.cx(), 23.0) && !i.hit(i.who(r).cx(), 30.0));
    }
    #[test] fn his_whole_head_is_on_the_screen() {
        let mut i = drawn();
        let who = i.who(i.shape());
        // drawn alone, lower down, he must not reach higher than the screen's edge would be
        let g = Gfx::offscreen(120.0, 120.0, 4.0).unwrap();
        let down = 40.0;
        let r = Rect::new(60.0 - who.w / 2.0, who.y + down, who.w, who.h);
        let l = Look { pill: Rect::new(-900.0, -900.0, 1.0, 1.0), free: 0.0, ..i.look(who) };
        g.begin(); i.slot.draw(&g, r, l); g.present().unwrap();
        let (w, _, p) = g.pixels().unwrap();
        let top = p.chunks_exact(4).position(|p| p[3] > 40).unwrap() as u32 / w;
        assert!(top as f32 / 4.0 >= down - 0.3, "{} above the edge", down - top as f32 / 4.0);
    }
    #[test] fn a_call_has_an_icon_and_a_page_only_while_it_lasts() {
        let mut i = drawn(); let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let state = crate::sys::call::State { exe: "a.exe".into(), path: "".into(), name: "A".into(), since: Instant::now(), mic_muted: Some(false), deafened: false, browser: false };
        let quiet = i.n.wide;
        i.event(Event::Call(Some(state)));
        for _ in 0..90 { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } }
        assert!(i.mode == Mode::Folded && i.n.wide > quiet);
        i.open(None); assert_eq!(Mode::Open(View::Call), i.mode); tick(&mut i);
        i.event(Event::Call(None)); tick(&mut i); assert_eq!(Mode::Folded, i.mode);
        i.open(None); assert_eq!(Mode::Open(View::Page(Name::Home)), i.mode);
    }
    #[test] fn a_recording_is_seen_over_a_film_and_ends_with_a_click() {
        let mut i = drawn(); let g = Gfx::offscreen(W, H, 1.0).unwrap();
        i.app.quick.pretend = Some(5.0); i.dirty = true;
        for _ in 0..90 { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } }
        i.full_screen(true); tick(&mut i); assert!(!i.hidden);
        let s = i.stop_at(i.shape()).unwrap();
        mouse(&mut i, s.cx(), 11.0); std::thread::sleep(i.open_after() + ms(30)); tick(&mut i); assert_eq!(Mode::Folded, i.mode);
        i.input(Input::Down, s.cx(), 11.0); i.input(Input::Up, s.cx(), 11.0);
        assert!(i.app.quick.seconds().is_none()); tick(&mut i); assert!(i.hidden && i.mode == Mode::Folded);
    }
    #[test] fn it_opens_and_closes_in_a_third_of_a_second() {
        let mut i = island();
        let run = |i: &mut Island| { let mut n = 0; while { i.step(1.0 / 60.0); (i.h.value - i.h.target()).abs() > i.h.target() * 0.03 } { n += 1; assert!(n < 60); } n };
        i.open(Some(Name::Todo)); let up = run(&mut i); for _ in 0..90 { i.step(1.0 / 60.0); }
        i.go(Mode::Folded); let down = run(&mut i);
        assert!(!lively() || (8..=24).contains(&up) && (8..=30).contains(&down), "{up} and {down} pictures");
    }
    #[test] fn the_notch_rests_when_nothing_happens() {
        let mut i = island(); i.app.control.battery = Some((70, false)); i.app.control.language = "EN".into();
        let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let mut run = |i: &mut Island, secs: f32| { let (t, mut n) = (Instant::now(), 0); while t.elapsed().as_secs_f32() < secs { if i.step(1.0 / 60.0) { g.begin_in(i.extent()); i.draw(&g); g.present().unwrap(); n += 1; } std::thread::sleep(ms(6)); } n };
        run(&mut i, 7.5);
        let n = run(&mut i, 2.0); assert!(n <= 32, "{n} pictures in two seconds");
        // and an open page that does not move
        i.open(Some(Name::Todo)); i.over = true; for _ in 0..240 { i.step(1.0 / 60.0); } run(&mut i, 0.3);
        let n = run(&mut i, 1.0); assert!(n <= 1, "{n}");
    }
    #[test] fn nothing_is_drawn_outside_the_part_that_is_handed_over() {
        let mut i = island(); let (all, part) = (Gfx::offscreen(W, H, 1.25).unwrap(), Gfx::offscreen(W, H, 1.25).unwrap());
        all.begin(); all.present().unwrap(); part.begin(); part.present().unwrap();
        for k in 0..120 {
            if k == 30 { i.open(Some(Name::Todo)); } if k == 80 { i.go(Mode::Folded); }
            if !i.step(1.0 / 60.0) { continue; }
            let e = i.extent();
            part.begin(); i.draw(&part); part.present().unwrap();
            let (w, _, p) = part.pixels().unwrap();
            for (n, p) in p.chunks_exact(4).enumerate() { if p[3] > 0 { let (x, y) = ((n as u32 % w) as f32 / 1.25, (n as u32 / w) as f32 / 1.25); assert!(e.inset(-1.0).contains(x, y), "{x},{y} at picture {k}"); } }
        }
    }
    #[test] fn the_tab_is_as_wide_as_its_line() {
        let mut i = island(); let g = Gfx::offscreen(W, H, 1.0).unwrap();
        let mut wide = |i: &mut Island, line: &str| {
            i.app.media.current = Some(crate::sys::media::Track { title: "t".into(), playing: true, duration: 100.0, ..Default::default() });
            i.app.lyrics.lines = vec![(0.0, line.into())];
            i.dirty = true;
            for _ in 0..200 { if i.step(1.0 / 60.0) { g.begin(); i.draw(&g); g.present().unwrap(); } }
            i.shape().w
        };
        let (a, b, c) = (wide(&mut i, "short"), wide(&mut i, "a line that is a good deal longer"), wide(&mut i, &"far too long ".repeat(20)));
        assert!(a < b && b < c && c < notch::LINE_MOST + 160.0, "{a} {b} {c}");
    }
}
