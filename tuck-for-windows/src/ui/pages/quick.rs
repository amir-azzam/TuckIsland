//! Behind the notch's four dots: things done with one click, recording the screen above all, and the pages without an
//! icon of their own. The actions and the recorder are the part `notch-parts/quick`; here they are laid out and pressed.
use super::{prelude::*, title};
use crate::{data::{quick::{Awake, Focus, FOCUS, LABEL}, settings::{Page as Name, Settings}}, sys::{control::Session, record::*}, ui::notch, widgets::look::Look};
use std::{path::PathBuf, sync::Arc, time::Duration};

const COLS: usize = 5;
const GAP: f32 = 8.0;
const HIGH: f32 = 56.0;
const FOOT: f32 = 24.0;
const HEAD: f32 = 28.0;
const ITEM: f32 = 30.0;
pub const RED: Color = Color::hex(0xFF453A);

/// Beside the pages, in `App`: a recording goes on when the page is gone.
#[derive(Default)]
pub struct State {
    recorder: Option<Recorder>,
    /// The list of screens and windows, while it is open.
    picking: Option<Vec<(Source, String)>>,
    /// None: the screen the mouse is on.
    source: Option<(Source, String)>,
    /// Never remembered: off at every start of Tuck.
    microphone: bool, sixty: bool,
    awake: Option<Awake>, pub focus: Focus,
    /// The last thing to tell, and the film it is about.
    note: Option<(&'static str, Option<PathBuf>)>,
    /// A film just closed, for the island to announce.
    pub done: Option<(&'static str, PathBuf)>,
    /// Called from the recording's thread when a film is closed: wakes the island.
    pub wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// For pictures and tests: as if recording for so many seconds.
    pub pretend: Option<f64>,
}
impl State {
    /// How long it has been recording.
    pub fn seconds(&self) -> Option<f64> { self.pretend.or_else(|| self.recorder.as_ref().map(Recorder::seconds)) }
    pub fn stop(&mut self) {
        self.pretend = None;
        if let Some(e) = self.recorder.take().and_then(Recorder::stop) { self.over(e); }
    }
    fn over(&mut self, e: Ended) { self.note = Some((e.why.words(), Some(e.path.clone()))); self.done = Some((e.why.words(), e.path)); }
    fn record(&mut self) {
        let wake = self.wake.clone();
        let o = Options { fps: if self.sixty { 60 } else { 30 }, microphone: self.microphone, ..Default::default() };
        match Recorder::start(self.source.as_ref().map_or_else(screen_here, |s| s.0), o, move |_| if let Some(w) = wake { w() }) {
            Ok(r) => { self.recorder = Some(r); self.note = None; }
            Err(e) => { self.note = Some((e.words(), None)); self.source = None; }
        }
    }
}
/// On every step of the island: takes in a recording that ended by itself, and gives Do Not Disturb back after Focus.
pub fn tick(app: &mut App) {
    if let Some(e) = app.quick.recorder.as_ref().and_then(Recorder::over) { app.quick.recorder = None; app.quick.over(e); }
    if app.quick.focus.on() { let t = app.timers.clone(); if let Some(was) = app.quick.focus.follow(&t) { quiet(app, was); } }
}
fn quiet(app: &mut App, on: bool) {
    Arc::make_mut(&mut app.settings).notices.quiet = on;
    app.ask(|s| s.data.change(|c| c.notices.quiet = on));
}
/// The next look. Never through `wallpaper::choose`: his wallpaper stays.
fn next_look(app: &mut App) {
    let turn = |s: &mut Settings| { let n = Look::ALL.iter().position(|l| *l == s.looks.look).map_or(0, |n| (n + 1) % Look::ALL.len()); s.looks.look = Look::ALL[n]; };
    turn(Arc::make_mut(&mut app.settings));
    let to = app.settings.looks.look;
    app.ask(|s| s.data.change(|c| c.looks.look = to));
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What { Record, Screenshot, Awake, Mic, Quiet, Look, Focus, Taskbar, Search, Lock, Page(Name), Settings }

fn all(app: &App) -> Vec<What> {
    let mut v = vec![What::Record, What::Screenshot, What::Awake];
    if app.audio.mic_muted.is_some() { v.push(What::Mic); }
    v.extend([What::Quiet, What::Look, What::Focus]);
    // with the taskbar only hiding itself, the screen's edge calls it
    if app.settings.dock.on && app.settings.dock.hide_taskbar { v.push(What::Taskbar); }
    v.extend([What::Search, What::Lock]);
    v.extend(notch::split(&app.settings, app.call.is_some()).1.into_iter().map(What::Page));
    v.push(What::Settings);
    v
}

#[derive(Default)]
pub struct Quick;
impl Page for Quick {
    fn height(&self, app: &App) -> f32 {
        if let Some(l) = &app.quick.picking { return (HEAD + 4.0 + l.len() as f32 * ITEM).min(300.0); }
        all(app).len().div_ceil(COLS) as f32 * (HIGH + GAP) + FOOT
    }
    fn beat(&self, app: &App) -> Option<f64> { app.quick.seconds().map(|_| 0.5) }
    fn leaving(&mut self, app: &mut App) { app.quick.picking = None; }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.quick.picking.is_some() { return pick(ui, r, &mut app.quick); }
        let (w, recording) = ((r.w - GAP * (COLS as f32 - 1.0)) / COLS as f32, app.quick.seconds().is_some());
        for (n, what) in all(app).into_iter().enumerate() {
            let c = Rect::new(r.x + (w + GAP) * (n % COLS) as f32, r.y + (HIGH + GAP) * (n / COLS) as f32, w, HIGH);
            let muted = app.audio.mic_muted == Some(true);
            let (glyph, words, on) = match what {
                What::Record => (' ', if recording { "Stop" } else { "Record" }, recording),
                What::Screenshot => ('\u{E015}', if app.arabic { "لقطة" } else { "Screenshot" }, false),
                What::Awake => ('\u{E016}', "Awake", app.quick.awake.is_some()),
                What::Mic => ('\u{E012}', if muted { "Mic off" } else { "Mic" }, muted),
                What::Quiet => ('\u{E010}', "Quiet", app.settings.notices.quiet),
                What::Look => ('\u{E017}', "Next look", false),
                What::Focus => ('\u{E007}', "Focus", app.quick.focus.on()),
                What::Taskbar => ('\u{E018}', "Taskbar", false),
                What::Search => ('\u{E00F}', "Search", false),
                What::Lock => ('\u{E013}', "Lock", false),
                What::Page(p) => (notch::glyph(p), if p == Name::Claude { "Claude" } else if p == Name::Notices { "Alerts" } else { title(p) }, false),
                What::Settings => ('\u{E014}', "Settings", false),
            };
            let i = id("quick", n);
            let hit = ui.click(i, c);
            let was = ui.press(i, c);
            // what is on is white, as the button that matters is everywhere in the notch
            ui.rect(c, 14.0, if on { TEXT } else if ui.hot(c) { TILE_HOT } else { TILE });
            let ink = if on { ON_ACCENT } else { TEXT };
            let sign = Rect::new(c.x, c.y + 8.0, c.w, 20.0);
            if what == What::Record {
                let (x, y) = (sign.cx(), sign.cy());
                if recording { ui.rect(Rect::new(x - 6.0, y - 6.0, 12.0, 12.0), 3.0, RED); }
                else { ui.hoop(Rect::new(x - 8.5, y - 8.5, 17.0, 17.0), 1.5, TEXT); ui.circle(Rect::new(x - 5.0, y - 5.0, 10.0, 10.0), RED); }
            } else { ui.icon(glyph, sign, 19.0, ink); }
            ui.label(words, Rect::new(c.x + 1.0, c.y + 32.0, c.w - 2.0, 16.0), Text { color: ink, weight: 500, ..Text::new(11.0, TEXT).center() });
            ui.let_go(was);
            if hit { act(what, app); ui.again(); }
        }
        foot(ui, Rect::new(r.x, r.bottom() - FOOT, r.w, FOOT), &mut app.quick);
    }
}

fn act(what: What, app: &mut App) {
    match what {
        What::Record => if app.quick.seconds().is_some() { app.quick.stop(); } else { app.want(Want::Fold); app.quick.record(); },
        What::Screenshot => { app.want(Want::Fold); app.ask(|s| s.control.screenshot()); }
        What::Awake => app.quick.awake = if app.quick.awake.is_some() { None } else { Awake::new() },
        What::Mic => if let Some(m) = app.audio.mic_muted { app.audio.mic_muted = Some(!m); app.ask(|s| s.audio.set_mic_muted(!m)); },
        What::Quiet => { let on = !app.settings.notices.quiet; quiet(app, on); }
        What::Look => next_look(app),
        What::Focus => if app.quick.focus.on() {
            if app.timers.countdown.as_ref().is_some_and(|c| c.label == LABEL) { app.ask(|s| s.data.timers.stop_countdown()); }
            if let Some(was) = app.quick.focus.end() { quiet(app, was); }
        } else if app.timers.countdown.is_some() { app.quick.note = Some(("A timer is already running", None)); } else {
            app.quick.focus.begin(app.settings.notices.quiet);
            quiet(app, true);
            app.ask(|s| s.data.timers.countdown(FOCUS, LABEL));
        },
        What::Taskbar => { app.want(Want::Fold); app.ask(|s| s.dock.taskbar()); }
        What::Search => app.want(Want::Command),
        What::Lock => app.want(Want::Session(Session::Lock)),
        What::Page(p) => app.want(Want::Page(p)),
        What::Settings => app.want(Want::Settings),
    }
}

/// A small word to press, lit when on.
fn chip(ui: &mut Ui, i: Id, r: Rect, words: &str, on: bool) -> bool {
    let hit = ui.click(i, r);
    ui.rect(r, r.h / 2.0, if on { LINE } else if ui.hot(r) { TILE_HOT } else { TILE });
    ui.text(words, r.inset(2.0), Text { color: if on { TEXT } else { SOFT }, ..Text::new(11.5, SOFT).medium().center() });
    hit
}
/// Under the tiles: what a recording takes and how, or how long it has been; what became of the last one.
fn foot(ui: &mut Ui, r: Rect, q: &mut State) {
    let mic = Rect::new(r.right() - 96.0, r.y, 96.0, r.h);
    let words = ui.t(if q.microphone { "With my voice" } else { "Without voice" }).to_string();
    if chip(ui, id("rec-mic", 0), mic, &words, q.microphone) { q.microphone = !q.microphone; if let Some(r) = &q.recorder { r.microphone(q.microphone); } ui.again(); }
    if let Some(s) = q.seconds() {
        ui.circle(Rect::new(r.x + 4.0, r.cy() - 4.0, 8.0, 8.0), RED);
        ui.text(&clock(s), Rect::new(r.x + 20.0, r.y, 90.0, r.h), BODY.medium());
        ui.wake_in(Duration::from_millis(500));
        return;
    }
    let fps = Rect::new(mic.x - 62.0, r.y, 56.0, r.h);
    if chip(ui, id("rec-fps", 0), fps, if q.sixty { "60 fps" } else { "30 fps" }, false) { q.sixty = !q.sixty; ui.again(); }
    let from = Rect::new(r.x, r.y, fps.x - r.x - 6.0, r.h);
    if let Some((words, path)) = q.note.clone() {
        // a press shows the film in its folder
        if ui.click(id("rec-note", 0), from) {
            if let Some(d) = path.as_ref().and_then(|p| p.parent()) { crate::data::apps::open(d.to_string_lossy().into_owned()); }
            q.note = None; ui.again();
        }
        ui.label(words, from, Text { color: SOFT, ..SMALL });
        return;
    }
    let name = q.source.as_ref().map_or_else(|| ui.t("This screen").to_string(), |s| s.1.clone());
    if chip(ui, id("rec-from", 0), from, &name, false) { q.picking = Some(sources()); ui.again(); }
    ui.tip(id("rec-from", 0), from, "What to record");
}
fn pick(ui: &mut Ui, r: Rect, q: &mut State) {
    let list = q.picking.clone().unwrap_or_default();
    if ui.icon_button(id("rec-back", 0), Rect::new(r.x, r.y, HEAD, HEAD), if ui.arabic { '\u{E72A}' } else { '\u{E72B}' }, 14.0) { q.picking = None; ui.again(); return; }
    ui.label("What to record", Rect::new(r.x + 36.0, r.y, r.w - 36.0, HEAD), TITLE);
    let body = Rect::new(r.x, r.y + HEAD + 4.0, r.w, r.h - HEAD - 4.0);
    let mut picked = None;
    ui.scroll(id("rec-list", 0), body, list.len() as f32 * ITEM, |ui, top| for (n, (s, name)) in list.iter().enumerate() {
        let c = Rect::new(body.x, top + n as f32 * ITEM, body.w - 8.0, ITEM);
        if c.bottom() < body.y || c.y > body.bottom() { continue; }
        if ui.click(id("rec-item", n), c) { picked = Some((*s, name.clone())); }
        if ui.hot(c) { ui.rect(c, 8.0, TILE_HOT); }
        ui.icon(if matches!(s, Source::Screen(_)) { '\u{E018}' } else { '\u{E00D}' }, Rect::new(c.x + 6.0, c.y, 18.0, c.h), 16.0, SOFT);
        ui.text(name, Rect::new(c.x + 34.0, c.y, c.w - 40.0, c.h), BODY);
    });
    if picked.is_some() { q.source = picked; q.picking = None; ui.again(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App { App::new(Default::default(), false) }
    #[test] fn all_eight_actions_and_every_hidden_page_are_there() {
        let mut a = app();
        a.audio.mic_muted = Some(false);
        let s = Arc::make_mut(&mut a.settings); (s.dock.on, s.dock.hide_taskbar) = (true, true);
        let v = all(&a);
        assert_eq!(v[..8], [What::Record, What::Screenshot, What::Awake, What::Mic, What::Quiet, What::Look, What::Focus, What::Taskbar]);
        for p in notch::split(&a.settings, false).1 { assert!(v.contains(&What::Page(p))); }
        assert!(v.contains(&What::Settings) && v.contains(&What::Search) && v.len() == 15);
        assert!(Quick.height(&a) <= MAX_HEIGHT);
        a.quick.picking = Some(vec![(Source::Screen(0), "x".into()); 80]); assert_eq!(300.0, Quick.height(&a));
        act(What::Page(Name::Weather), &mut a); assert_eq!(a.wants, [Want::Page(Name::Weather)]);
    }
    #[test] fn a_look_goes_round_and_never_names_a_wallpaper() {
        let mut a = app();
        for _ in Look::ALL { next_look(&mut a); assert!(a.settings.looks.walls.is_empty() && a.settings.looks.before.is_none()); }
        assert_eq!(a.settings.looks.look, Look::Wallpaper);
    }
    #[test] fn focus_gives_quiet_back() {
        let mut a = app();
        act(What::Focus, &mut a); assert!(a.settings.notices.quiet && a.quick.focus.on());
        act(What::Focus, &mut a); assert!(!a.settings.notices.quiet && !a.quick.focus.on());
    }
    #[test] fn nothing_records_by_itself() { let a = app(); assert!(a.quick.seconds().is_none() && !a.quick.microphone && Quick.beat(&a).is_none()); }
}
