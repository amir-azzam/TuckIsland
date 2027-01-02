//! The dock: pinned apps at the bottom of the main screen. Two threads of its own, none when it is off. One has the window
//! and draws; the other asks Windows and Explorer (which may take a second to answer) whose windows are open and what lies
//! over the dock's place. Both sleep until something happens.
use super::{gfx::*, kit::{self, color::*}, lang, material::{self, RADIUS}, previews::{Did as Chose, Previews, Target}, window::{self, WM_MENU}};
use crate::{bus::Image, core::{attention, dock::*, motion::{Event, Frame, Icon, Motion, START_ID}}, data::{apps, settings::{Settings, Shared}, util::lock}, sys::{notify, running, shell, taskbar}};
use std::{cell::{Cell, RefCell}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering::*}}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Dwm::*, System::LibraryLoader::GetModuleHandleW, UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

// ---------------------------------------------------------------- between the threads

enum Ask { StartAway, Click(Pin), Open(Pin), Close(Pin), Bring(isize), Shut(isize), Start, Front, /** call Windows' taskbar, or send it away */ Taskbar, Icons(u32), /** the panel with the windows is open: tell when a title changes */ Titles(bool) }
enum News { Running(Vec<(String, bool)>, Vec<Pin>), /** the windows of an app, or their titles, changed */ Windows(String, Vec<isize>), Over { full: bool, crowded: bool }, Icon(String, Option<Image>), Front(Option<Pin>), /** it asks for attention, or no longer does */ Asks(String, bool), /** Windows' taskbar is hidden altogether */ Alone(bool), /** another look or wallpaper */ Look }
/// One time the dock is on, from the switch to the switch.
struct Link {
    turn: u64, quit: AtomicBool, /** the two windows */ ui: AtomicIsize, watch: AtomicIsize, island: isize, arabic: AtomicBool,
    pins: Mutex<Option<Vec<Pin>>>, asks: Mutex<Vec<Ask>>, news: Mutex<Vec<News>>, /** where the bar rests, in pixels of the screen */ place: Mutex<RECT>, settings: Shared,
}
const WM_NEWS: u32 = WM_APP + 20;
const WM_PINS: u32 = WM_APP + 21;
/// wParam: 0 the mouse is away, 1 near, 2 at the edge; 4 more: on the bar or its menu, not on the shadow.
const WM_NEAR: u32 = WM_APP + 22;
const WM_PRESSED: u32 = WM_APP + 23;
const WM_MOVED: u32 = WM_APP + 24;
/// For tests, see `window::testing`.
const WM_TELL: u32 = WM_APP + 25;
fn post(to: &AtomicIsize, m: u32, w: usize) { let h = to.load(Acquire); if h != 0 { unsafe { let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(w), LPARAM(0)); } } }
impl Link {
    fn ask(&self, a: Ask) { lock(&self.asks).push(a); post(&self.watch, WM_NEWS, 0); }
    fn tell(&self, n: News) { lock(&self.news).push(n); post(&self.ui, WM_NEWS, 0); }
    fn over(&self) -> bool { self.quit.load(Acquire) }
}

pub struct Dock { settings: Shared, island: isize, now: Mutex<Option<Arc<Link>>> }
/// Goes up at every start and stop: only the last one may touch the taskbar.
static TURN: AtomicU64 = AtomicU64::new(0);
impl Dock {
    /// `material::now` is another one.
    pub fn look(&self) { if let Some(l) = &*lock(&self.now) { l.tell(News::Look); } }
    pub fn new(settings: Shared, island: HWND) -> Self { Self { settings, island: island.0 as isize, now: Mutex::default() } }
    /// Calls Windows' taskbar, or sends it away; for when it is hidden altogether.
    pub fn taskbar(&self) { if let Some(l) = &*lock(&self.now) { l.ask(Ask::Taskbar); } }
    /// The settings changed. Returns at once.
    pub fn follow(&self, s: &Settings) {
        let mut now = lock(&self.now);
        if !s.dock.on { if let Some(l) = now.take() { stop(&l); } return; }
        if let Some(l) = &*now {
            l.arabic.store(s.arabic(), Release);
            *lock(&l.pins) = s.dock.pins.clone();
            post(&l.ui, WM_PINS, 0); post(&l.watch, WM_PINS, 0);
            return;
        }
        let l = Arc::new(Link { turn: TURN.fetch_add(1, SeqCst) + 1, quit: false.into(), ui: 0.into(), watch: 0.into(), island: self.island, arabic: s.arabic().into(), pins: Mutex::new(s.dock.pins.clone()),
            asks: Mutex::default(), news: Mutex::default(), place: Mutex::default(), settings: self.settings.clone() });
        let (a, b) = (l.clone(), l.clone());
        crate::keep::keep_trying("dock", move || show(&a).is_ok());
        crate::keep::keep_trying("dock-watch", move || watch(&b).is_ok());
        *now = Some(l);
    }
}
impl Drop for Dock { fn drop(&mut self) { if let Some(l) = lock(&self.now).take() { stop(&l); } } }
fn stop(l: &Link) { TURN.fetch_add(1, SeqCst); l.quit.store(true, Release); post(&l.ui, WM_CLOSE, 0); post(&l.watch, WM_CLOSE, 0); }

/// A window that goes with the thread that made it, also when that breaks. `named`: where the others find it.
struct Own<'a>(HWND, &'a AtomicIsize);
impl Drop for Own<'_> { fn drop(&mut self) { self.1.store(0, Release); unsafe { let _ = DestroyWindow(self.0); } } }

// ---------------------------------------------------------------- the mouse, told by the island's thread

/// Where the mouse matters: the main screen's left, right and bottom; from here down it is near; the lifted bar.
struct Zone { to: AtomicIsize, last: AtomicU32, menu: AtomicBool, at: [AtomicI32; 7], /** the bar and its menu as drawn: left, top, right, bottom */ solid: [AtomicI32; 8] }
static ZONE: Zone = Zone { to: AtomicIsize::new(0), last: AtomicU32::new(0), menu: AtomicBool::new(false), at: [const { AtomicI32::new(0) }; 7], solid: [const { AtomicI32::new(0) }; 8] };
fn on_solid(x: i32, y: i32) -> bool { let s = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| ZONE.solid[i].load(Relaxed)); s.chunks(4).any(|s| x >= s[0] && y >= s[1] && x < s[2] && y < s[3]) }
fn near(z: [i32; 7], x: i32, y: i32) -> u32 {
    let [left, right, bottom, low, a, b, top] = z;
    if x < left || x >= right || y >= bottom || y < top { 0 } else if y == bottom - 1 { 2 } else { (y >= low || x >= a && x < b) as u32 }
}
/// The mouse moved. Costs a look at a few numbers; the dock hears only when it comes or goes.
pub(super) fn mouse() {
    if ZONE.to.load(Acquire) == 0 { return; }
    let mut p = POINT::default(); if unsafe { GetCursorPos(&mut p) }.is_err() { return; }
    let n = near([0, 1, 2, 3, 4, 5, 6].map(|i| ZONE.at[i].load(Relaxed)), p.x, p.y);
    let more = on_solid(p.x, p.y) as u32 * 4;
    if ZONE.last.swap(n + more, Relaxed) == n + more { return; }
    // a window being dragged to the edge does not call the dock
    let dragging = n == 2 && unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
    post(&ZONE.to, WM_NEAR, if dragging { 1 } else { n } as usize + more as usize);
}
/// A button went down somewhere: an open menu closes.
pub(super) fn pressed() { if ZONE.menu.load(Acquire) { post(&ZONE.to, WM_PRESSED, 0); } }
/// The guard is lost, or there again.
const WM_GUARD: u32 = WM_APP + 26;
/// This long without one, and what only it could undo is undone.
const UNGUARDED: Duration = Duration::from_secs(10);
fn guard_changed() { post(&WATCH, WM_GUARD, 0); }
static WATCH: AtomicIsize = AtomicIsize::new(0);
/// For Tuck on his way: the bar where it stands or goes to, in pixels of the screen, and its scale. None: gone, off, or its
/// panel or menu is open where he would stand.
static LEDGE: Mutex<Option<(RECT, f32)>> = Mutex::new(None);
pub(super) fn ledge() -> Option<(RECT, f32)> { *lock(&LEDGE) }
/// The middle of the icons of apps that start.
static STARTED: Mutex<Vec<f32>> = Mutex::new(vec![]);
pub(super) fn started() -> Vec<f32> { std::mem::take(&mut lock(&STARTED)) }
/// Another window is in front, or that one moved.
pub(super) fn windows_moved() { post(&WATCH, WM_MOVED, 0); }

// ---------------------------------------------------------------- what is drawn

struct Shown { pin: Pin, running: bool, icon: Option<Image>, windows: Vec<isize>, /** wants attention: its dot is blue until it is opened */ asks: bool }
#[derive(Clone, Debug, PartialEq)]
enum Row { Open, Keep, Unpin, Close, Pin(Pin), Taskbar, Settings }
struct Menu { of: Spot, rows: Vec<Row>, hot: Option<usize> }
/// What the user asked for.
#[derive(Debug, PartialEq)]
enum Did { Click(Pin), Row(Row, Option<Pin>), Start, StartAway, Front, Order(Vec<Pin>), Menu }

/// Beside the bar: the shadow, and room to stretch.
const MARGIN: f32 = GROW * REACH / 2.0 + 20.0;
const ROW: f32 = 34.0;
const MENU: f32 = 208.0;
const PAD: f32 = 6.0;
/// The canvas: room for the lifted bar and a menu of three rows above it.
const HIGH: f32 = LIFT + BAR + 8.0 + 3.0 * ROW + 2.0 * PAD + 6.0;
fn canvas((kept, all): (usize, usize)) -> f32 { wide_of(kept, all).max(MENU + 40.0) + 2.0 * MARGIN }
const NAME: Text = kit::BODY.center();
const TIP_AFTER: Duration = Duration::from_millis(450);

/// The bar itself; made without a window in tests and pictures.
pub struct Bar {
    /** the pins, then the apps that only run */ pins: Vec<Shown>, kept: usize, k: f32, /** letters shrink less than the rest */ pub how: Size, arabic: bool, full: bool, crowded: bool, called: bool, /** in the live test: as if no window lay over its place */ alone: bool, /** no taskbar comes at the edge, so nothing to stand above */ low: bool, /** Start was open when the mouse came to the launcher: the next click closes it */ start_open: bool, stand: Stand,
    /** where everything is */ motion: Motion, born: Instant, /** an app starts: the middle of its icon */ started: Option<f32>, /** in tests: the time, instead of a clock */ clock: Option<f64>, /** Windows' animations are on */ lively: bool, /** unpinned and still shrinking */ gone: Vec<Shown>, /** what it is made of */ pub theme: crate::widgets::look::Theme,
    hot: Option<Spot>, since: Instant, tip: bool, press: Option<(Spot, f32)>, drag: Option<(usize, f32)>, /** where on the bar the mouse makes its wave */ wave: Option<f32>, menu: Option<Menu>, dirty: bool, frames: u32,
    /** the user did something: the panel with the windows goes */ touched: bool, /** it is open */ peeking: bool, /** whose windows changed */ changed: Vec<String>,
}
impl Bar {
    pub fn new(pins: Vec<Pin>, k: f32) -> Self {
        let mut b = Self { kept: pins.len(), pins: pins.into_iter().map(|pin| Shown { pin, running: false, icon: None, windows: vec![], asks: false }).collect(), k, how: Size::Large, arabic: false, full: false, crowded: false, called: false, alone: false, low: false, start_open: false, stand: Stand::Rest,
            motion: Motion::new(Stand::Rest), born: Instant::now(), clock: None, lively: true, gone: vec![], theme: material::now(),
            started: None, hot: None, since: Instant::now(), tip: false, press: None, drag: None, wave: None, menu: None, dirty: true, frames: 0, touched: false, peeking: false, changed: vec![] };
        b.pins_told();
        b
    }
    /// For pictures: which ones run, and their icons.
    pub fn sample(&mut self, running: &[usize], icon: impl Fn(&Pin) -> Option<Image>, mouse: Option<usize>) {
        self.lively = false;
        for n in 0..self.pins.len() { self.pins[n].running = running.contains(&n); self.pins[n].icon = icon(&self.pins[n].pin); let id = self.pins[n].pin.id.clone(); self.tell(Event::Running(&id, running.contains(&n))); }
        if let Some(n) = mouse { self.hot = Some(Spot::Pin(n)); self.tip = true; self.tell(Event::Wave(Some(self.x(n) + ICON / 2.0))); }
    }
    fn now(&self) -> f64 { self.clock.unwrap_or_else(|| self.born.elapsed().as_secs_f64()) }
    fn tell(&mut self, e: Event) { let now = self.now(); self.motion.step(now, self.lively, &[e]); self.dirty = true; }
    fn pins_told(&mut self) { let ids: Vec<String> = self.pins.iter().map(|s| s.pin.id.clone()).collect(); let ids: Vec<&str> = ids.iter().map(String::as_str).collect(); self.tell(Event::Kept(self.kept)); self.tell(Event::Pins(&ids)); }
    /// Slid away already, for a dock that is to slide in.
    fn hidden(&mut self) { self.crowded = true; self.stand = Stand::Gone; self.motion = Motion::new(Stand::Gone); self.pins_told(); }
    pub fn size(&self) -> (f32, f32) { (canvas(self.count()), HIGH) }
    fn count(&self) -> (usize, usize) { (self.kept, self.pins.len()) }
    fn x(&self, n: usize) -> f32 { x_of(n, self.kept, self.pins.len()) }
    fn list(&self) -> Vec<Pin> { self.pins[..self.kept].iter().map(|s| s.pin.clone()).collect() }
    /// On whole pixels: straight edges and icons stay sharp at any scale.
    fn snap(&self, v: f32) -> f32 { (v * self.k).round() / self.k }
    fn bar(&self) -> Rect {
        let (w, h) = self.size();
        let wide = wide_of(self.kept, self.pins.len());
        Rect::new(self.snap((w - wide) / 2.0), self.snap((h * self.k).ceil() / self.k - BAR - self.motion.frame().up), wide, self.snap(BAR))
    }
    fn icon(&self, n: usize) -> Rect { let b = self.bar(); let s = self.snap(ICON); Rect::new(b.x + self.snap(self.x(n)), b.y + self.snap(TOP), s, s) }
    /// The middle of the bar at rest: motion counts from there.
    fn mid(&self) -> f32 { let b = self.bar(); b.x + b.w / 2.0 }
    fn moving(&self, n: usize) -> Option<&Icon> { let id = &self.pins.get(n)?.pin.id; self.motion.frame().icons.iter().find(|i| &i.id == id) }
    /// The middle of an icon where it is drawn now.
    fn icon_mid(&self, n: usize) -> f32 { self.moving(n).map_or_else(|| self.icon(n).cx(), |i| self.mid() + i.x) }
    /// The bar as it is stretched now.
    fn stretched(&self) -> Rect { let (b, f) = (self.bar(), self.motion.frame()); let mid = b.x + b.w / 2.0; Rect { x: mid + f.left, w: f.right - f.left, ..b } }
    fn menu_at(&self, m: &Menu) -> Rect {
        let b = self.bar();
        let x = match m.of { Spot::Start => b.x + START, Spot::Pin(n) => self.icon(n.min(self.pins.len().saturating_sub(1))).cx() };
        let h = m.rows.len() as f32 * ROW + 2.0 * PAD;
        Rect::new(self.snap((x - MENU / 2.0).clamp(4.0, self.size().0 - MENU - 4.0)), b.y - 8.0 - h, MENU, h)
    }
    fn row_at(&self, x: f32, y: f32) -> Option<usize> { let m = self.menu.as_ref()?; let r = self.menu_at(m).inset(PAD); r.contains(x, y).then(|| ((y - r.y) / ROW) as usize).filter(|n| *n < m.rows.len()) }
    fn spot(&self, x: f32, y: f32) -> Option<Spot> { let b = self.bar(); at_of(self.kept, self.pins.len(), x - b.x, y - b.y) }
    /// All that the next picture may touch.
    #[doc(hidden)] pub fn test_away(&mut self, away: bool) { self.full = away; self.clock = None; self.lively = true; }
    #[doc(hidden)] pub fn test_point(&mut self, x: f32) { let y = self.bar().cy(); self.point(x, y); }
    pub fn extent(&self) -> Rect {
        let b = self.bar();
        // names and a dragged icon reach over the bar
        let mut r = Rect::new(b.x - MARGIN, b.y - 48.0, b.w + 2.0 * MARGIN, b.h + 72.0);
        if let Some(m) = &self.menu { r = r.around(self.menu_at(m).inset(-2.0)); }
        r
    }
    fn word<'a>(&self, e: &'a str) -> &'a str { if self.arabic { lang::arabic(e).unwrap_or(e) } else { e } }

    fn set_pins(&mut self, new: Vec<Pin>) {
        let others: Vec<Pin> = self.pins[self.kept..].iter().map(|s| s.pin.clone()).filter(|e| !new.iter().any(|p| p.id.eq_ignore_ascii_case(&e.id))).collect();
        self.fill(new, others);
    }
    /// The pins and the apps that only run. What is known of an app stays with it when it moves.
    fn fill(&mut self, pins: Vec<Pin>, others: Vec<Pin>) {
        self.tell(Event::Cancel);
        let mut old = std::mem::take(&mut self.pins);
        self.kept = pins.len();
        self.pins = pins.into_iter().chain(others).map(|p| match old.iter().position(|s| s.pin.id.eq_ignore_ascii_case(&p.id)) { Some(n) => Shown { pin: p, ..old.swap_remove(n) }, None => Shown { pin: p, running: false, icon: None, windows: vec![], asks: false } }).collect();
        self.gone.append(&mut old);
        self.menu = None; self.drag = None; self.press = None; self.hot = None; self.tip = false; self.still();
        self.pins_told();
        for n in self.kept..self.pins.len() { self.pins[n].running = true; let id = self.pins[n].pin.id.clone(); self.tell(Event::Running(&id, true)); }
    }
    fn hears(&mut self, n: News) {
        match n {
            News::Running(l, others) => {
                if !self.pins[self.kept..].iter().map(|s| &s.pin).eq(others.iter()) { let pins = self.list(); self.fill(pins, others); }
                for (id, on) in l { if let Some(s) = self.pins[..self.kept].iter_mut().find(|s| s.pin.id == id) && s.running != on { s.running = on; self.tell(Event::Running(&id, on)); } }
            }
            News::Windows(id, w) => if let Some(s) = self.pins.iter_mut().find(|s| s.pin.id == id) { s.windows = w; self.changed.push(id); },
            News::Over { full, crowded } => { self.full = full; self.crowded = crowded; }
            News::Icon(id, i) => if let Some(s) = self.pins.iter_mut().find(|s| s.pin.id == id) { s.icon = i; self.dirty = true; },
            News::Asks(id, on) => if let Some(s) = self.pins.iter_mut().find(|s| s.pin.id == id) && s.asks != on { s.asks = on; self.dirty = true; if on { self.tell(Event::Hop(&id)); } },
            News::Alone(on) => self.low = on,
            News::Look => { self.theme = material::now(); self.dirty = true; }
            News::Front(p) => {
                let new = p.filter(|p| !self.pins[..self.kept].iter().any(|s| s.pin.id.eq_ignore_ascii_case(&p.id)));
                self.menu = Some(Menu { of: Spot::Start, rows: new.map(Row::Pin).into_iter().chain(self.low.then_some(Row::Taskbar)).chain([Row::Settings]).collect(), hot: None }); self.dirty = true;
            }
        }
    }
    fn point(&mut self, x: f32, y: f32) {
        if let Some((Spot::Pin(n), from)) = self.press && n < self.kept && (self.drag.is_some() || (x - from).abs() > 6.0) {
            self.drag = Some((n, x));
            if let Some(id) = self.pins.get(n).map(|s| s.pin.id.clone()) { let at = x - self.bar().x; self.tell(Event::Drag(&id, at)); }
            return;
        }
        let row = self.row_at(x, y);
        if let Some(m) = &mut self.menu { if m.hot != row { m.hot = row; self.dirty = true; } }
        let hot = if self.menu.is_some() { None } else { self.spot(x, y) };
        // a still mouse says the same again and again, and that must not draw
        let wave = matches!(hot, Some(Spot::Pin(_))).then(|| x - self.bar().x);
        if wave != self.wave { self.wave = wave; self.tell(Event::Wave(wave)); }
        if hot != self.hot { self.hot = hot; self.since = Instant::now(); self.tip = false; self.dirty = true; }
    }
    fn leave(&mut self) { self.still(); self.hot = None; self.tip = false; self.press = None; self.drag = None; if let Some(m) = &mut self.menu { m.hot = None; } self.dirty = true; }
    /// No wave, nothing pressed, nothing in the hand.
    fn still(&mut self) { self.wave = None; for e in [Event::Wave(None), Event::Release, Event::Cancel] { self.tell(e); } }
    fn down(&mut self, x: f32, y: f32) {
        self.touched = true;
        if self.menu.is_some() { if self.row_at(x, y).is_none() { self.menu = None; } self.dirty = true; return; }
        self.press = self.spot(x, y).map(|s| (s, x)); self.tip = false; self.dirty = true;
        let id = match self.press { Some((Spot::Start, _)) => Some(START_ID.to_string()), Some((Spot::Pin(n), _)) => self.pins.get(n).map(|s| s.pin.id.clone()), None => None };
        if let Some(id) = id { self.tell(Event::Press(&id)); }
    }
    fn up(&mut self, x: f32, y: f32) -> Option<Did> {
        self.dirty = true;
        if let Some(n) = self.row_at(x, y) {
            let m = self.menu.take()?;
            let pin = match m.of { Spot::Pin(n) => self.pins.get(n).map(|s| s.pin.clone()), Spot::Start => None };
            let row = m.rows.into_iter().nth(n)?;
            if row == Row::Open && let Some(p) = &pin { self.starting(&p.id); }
            return Some(Did::Row(row, pin));
        }
        let (spot, _) = self.press.take()?;
        self.tell(Event::Release);
        if let Some((n, x)) = self.drag.take() {
            self.tell(Event::Drop);
            let to = drop_at(self.kept, x - self.bar().x);
            if to == n { return None; }
            moved(&mut self.pins, n, to);
            return Some(Did::Order(self.list()));
        }
        if self.spot(x, y) != Some(spot) { return None; }
        match spot { Spot::Start => { self.start_open = !self.start_open; Some(if self.start_open { Did::Start } else { Did::StartAway }) } Spot::Pin(n) => { let p = self.pins.get(n)?.pin.clone(); self.starting(&p.id); Some(Did::Click(p)) } }
    }
    /// It hops until its window is there.
    fn starting(&mut self, id: &str) { if let Some(n) = self.pins.iter().position(|s| s.pin.id == id && !s.running) { self.started = Some(self.icon(n).cx()); self.tell(Event::Launch(id)); } }
    fn right(&mut self, x: f32, y: f32) -> Option<Did> {
        self.touched = true;
        self.menu = None; self.press = None; self.drag = None; self.still();
        match self.spot(x, y)? {
            Spot::Start => Some(Did::Front),
            Spot::Pin(n) => {
                let mut rows = vec![Row::Open, if n < self.kept { Row::Unpin } else { Row::Keep }]; if self.pins.get(n)?.running { rows.push(Row::Close); }
                self.menu = Some(Menu { of: Spot::Pin(n), rows, hot: None }); self.hot = None; self.tip = false;
                Some(Did::Menu)
            }
        }
    }
    /// True: draw, and come again at once.
    pub fn step(&mut self) -> bool {
        let held = self.menu.is_some() || self.drag.is_some() || self.peeking;
        let to = stand(self.stand, self.full, self.crowded && !self.alone, self.called, held);
        let to = if self.low && to == Stand::Lifted { Stand::Rest } else { to };
        if to != self.stand {
            self.stand = to; self.tell(Event::Stands(to));
            if to == Stand::Gone { self.menu = None; self.leave(); }
        }
        let now = self.now();
        if self.motion.step(now, self.lively, &[]).draw { self.dirty = true; }
        if !self.gone.is_empty() { let f = self.motion.frame(); self.gone.retain(|s| f.icons.iter().any(|i| i.id == s.pin.id && i.leaving)); }
        if !self.tip && !self.has_windows() && matches!(self.hot, Some(Spot::Pin(_))) && self.press.is_none() && self.since.elapsed() >= TIP_AFTER { self.tip = true; self.dirty = true; }
        std::mem::take(&mut self.dirty)
    }
    /// The panel with its windows comes, so no name.
    fn has_windows(&self) -> bool { matches!(self.hot, Some(Spot::Pin(n)) if self.pins.get(n).is_some_and(|s| !s.windows.is_empty())) }
    /// The app the panel is for: the one under the mouse, if it has windows. True: no panel now.
    fn peek(&mut self) -> (Option<String>, bool) {
        let block = std::mem::take(&mut self.touched) || self.menu.is_some() || self.drag.is_some() || self.stand == Stand::Gone;
        (match self.hot { Some(Spot::Pin(n)) => self.pins.get(n).filter(|s| !s.windows.is_empty()).map(|s| s.pin.id.clone()), _ => None }, block)
    }
    fn wake(&self) -> Option<Instant> { (!self.tip && !self.has_windows() && self.press.is_none() && matches!(self.hot, Some(Spot::Pin(_)))).then(|| self.since + TIP_AFTER) }
    /// Slid away: the window need not be there.
    fn unseen(&self) -> bool { self.motion.frame().unseen }

    pub fn draw(&self, g: &Gfx) {
        const INK: Color = Color::hex(0xDFE3E9);
        let (f, b, mid): (&Frame, _, _) = (self.motion.frame(), self.stretched(), self.mid());
        let white = Color::hex(0xFFFFFF);
        material::panel(g, b, RADIUS, &self.theme);
        let (start, big) = (mid + f.start, f.start_scale);
        if self.hot == Some(Spot::Start) { g.rect(Rect::new(start - 28.0 * big, b.y + TOP + 28.0 * (1.0 - big), 56.0 * big, 56.0 * big), 14.0, white.a(0.12)); }
        let nine = |n: usize| (start + ((n % 3) as f32 - 1.0) * 12.0 * big, b.y + 40.0 + ((n / 3) as f32 - 1.0) * 12.0 * big);
        for n in 0..9 { let (x, y) = nine(n); g.circle(x, y, 3.5 * big, INK); }
        if !self.pins.is_empty() { g.rect(Rect::new(self.snap(mid + f.line), b.y + 18.0, 1.5, 46.0), 0.0, white.a(0.24)); }
        if let Some(x) = f.split { g.rect(Rect::new(self.snap(mid + x), b.y + 18.0, 1.5, 46.0), 0.0, white.a(0.24)); }
        if let Some(Menu { of: Spot::Pin(n), .. }) = self.menu { g.rect(self.icon(n).inset(-5.0), 16.0, Color::hex(0xFFFFFF).a(0.09)); }
        for i in &f.icons {
            let Some(s) = self.pins.iter().chain(&self.gone).find(|s| s.pin.id == i.id) else { continue };
            if i.scale > 0.02 {
                // it stands on its foot and grows upwards; at rest on whole pixels, or it blurs
                let side = ICON * i.scale;
                let mut r = Rect::new(mid + i.x - side / 2.0, b.y + TOP + ICON - i.lift - side, side, side);
                if i.scale == 1.0 && i.lift == 0.0 { r = Rect::new(self.snap(r.x), self.snap(b.y + TOP), self.snap(ICON), self.snap(ICON)); }
                self.tile(g, s, r, if i.scale == 1.0 { 1.0 } else { (1.0 + GROW) / i.scale }, i.opacity);
            }
            if i.dot > 0.0 {
                g.circle(mid + i.x, b.y + 75.0, if s.asks { 3.4 } else { 2.7 }, if s.asks { ACCENT } else { white }.a(i.dot));
            }
        }
        if let Some(m) = &self.menu { self.draw_menu(g, m); }
        else if let Some(n) = self.named() && let Some(s) = self.pins.get(n) {
            let r = self.tag_at(n, g.measure(&s.pin.name, self.letters(NAME)));
            material::panel(g, r, 10.0, &self.theme);
            g.text(&s.pin.name, r.inset(6.0), self.letters(NAME));
        }
    }
    /// The pin whose name is shown.
    fn named(&self) -> Option<usize> { match (self.tip, self.hot, &self.menu) { (true, Some(Spot::Pin(n)), None) => Some(n), _ => None } }
    fn letters(&self, t: Text) -> Text { Text { size: t.size * (0.94 / self.how.by()).clamp(1.0, 1.3), ..t } }
    fn tag_at(&self, n: usize, long: f32) -> Rect { let w = (long + 24.0).min(220.0); Rect::new(self.snap((self.icon_mid(n) - w / 2.0).clamp(2.0, self.size().0 - w - 2.0)), self.stretched().y - 46.0, w, 30.0) }
    fn tile(&self, g: &Gfx, s: &Shown, r: Rect, most: f32, opacity: f32) {
        if let Some(i) = &s.icon { return g.image_grown(i, r, 0.0, opacity, most); }
        // no icon to be had: a website gets a letter, anything else its initial
        let k = r.w / ICON;
        g.rect(r, 14.0 * k, if s.pin.web() { Color::hex(0xC88A2A) } else { Color::hex(0x3A3D4A) }.a(opacity));
        let white = Color::hex(0xFFFFFF).a(opacity);
        if s.pin.web() {
            let e = Rect::new(r.cx() - 17.0 * k, r.cy() - 12.0 * k, 34.0 * k, 24.0 * k);
            g.outline(e, 4.0 * k, 3.2 * k, white);
            g.line((e.x + 1.5 * k, e.y + 2.0 * k), (e.cx() + 0.8 * k, e.cy() + 3.5 * k), 3.2 * k, white);
            g.line((e.right() - 1.5 * k, e.y + 2.0 * k), (e.cx() - 0.8 * k, e.cy() + 3.5 * k), 3.2 * k, white);
        } else { g.text(&s.pin.name.chars().take(1).collect::<String>().to_uppercase(), r, Text::new(24.0 * k, white).bold().center()); }
    }
    fn draw_menu(&self, g: &Gfx, m: &Menu) {
        let r = self.menu_at(m);
        // words on it, perhaps over a window: solid
        material::panel(g, r, 14.0, &crate::widgets::look::Theme { strength: 0.97, ..self.theme });
        for (n, row) in m.rows.iter().enumerate() {
            let at = Rect::new(r.x + PAD, r.y + PAD + n as f32 * ROW, r.w - 2.0 * PAD, ROW);
            if m.hot == Some(n) { g.rect(at, 9.0, Color::hex(0xFFFFFF).a(0.1)); }
            let named;
            let t = match row { Row::Open => self.word("Open app"), Row::Keep => self.word("Keep in dock"), Row::Unpin => self.word("Unpin"), Row::Close => self.word("Close windows"), Row::Settings => self.word("Dock settings"), Row::Taskbar => self.word("Show Windows taskbar"), Row::Pin(p) => { named = format!("{} {}", self.word("Pin"), p.name); &named } };
            g.text(t, Rect::new(at.x + 12.0, at.y, at.w - 24.0, at.h), self.letters(Text { color: TEXT, ..kit::BODY }));
        }
    }
}

// ---------------------------------------------------------------- the window

/// The press that opened the menu is told by another thread, perhaps after the menu is there: it must not close it.
const SAME_PRESS: Duration = Duration::from_millis(250);
struct Win { /** when the menu opened */ opened: Option<Instant>, bar: Bar, link: Arc<Link>, h: HWND, tracked: bool, away: Option<Instant>, replace: bool }
thread_local! { static WIN: RefCell<Option<Win>> = const { RefCell::new(None) }; }
fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> { WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f))) }

/// The main screen, and how large the dock is drawn on it.
fn screen((kept, all): (usize, usize), size: Size) -> (RECT, f32) { unsafe {
    let (m, i) = window::screen(None);
    let (mut dx, mut dy) = (96, 96); let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let (r, k) = (i.monitorInfo.rcMonitor, dx as f32 / 96.0);
    let k = k * size.by();
    (r, k * fit_of(kept, all, (r.right - r.left) as f32 / k))
} }
/// Where the canvas goes on that screen, in pixels; and the bar at rest.
fn places(r: RECT, k: f32, pins: (usize, usize)) -> (RECT, RECT) {
    let px = |v: f32| (v * k).ceil() as i32;
    let (w, h) = (px(canvas(pins)), px(HIGH));
    let x = (r.left + r.right - w) / 2;
    let (bw, mid) = (px(wide_of(pins.0, pins.1)), (r.left + r.right) / 2);
    (RECT { left: x, top: r.bottom - h, right: x + w, bottom: r.bottom }, RECT { left: mid - bw / 2, top: r.bottom - px(GAP + BAR), right: mid + bw / 2, bottom: r.bottom - px(GAP) })
}

/// What the panel over this app needs to know. `canvas`: the dock's window on the screen.
fn target(b: &Bar, id: &str, screen: RECT, canvas: RECT, k: f32) -> Option<Target> {
    let n = b.pins.iter().position(|s| s.pin.id == id)?;
    let s = &b.pins[n];
    // over the icon where it stands now, clear of the grown ones
    let (x, y) = (b.icon_mid(n), b.icon(n).bottom() - ICON * (1.0 + GROW) - 8.0);
    Some(Target { theme: b.theme, key: id.into(), icon: s.icon.clone(), windows: s.windows.clone(), screen, scale: k / b.how.by(), arabic: b.arabic, anchor: (canvas.left + (x * k) as i32, canvas.top + (y * k) as i32) })
}

fn did(l: &Link, d: Did) {
    let change = |f: &dyn Fn(&mut Vec<Pin>)| { l.settings.change(|s| if let Some(p) = &mut s.dock.pins { f(p) }); };
    match d {
        Did::Click(p) => l.ask(Ask::Click(p)),
        Did::Start => l.ask(Ask::Start),
        Did::StartAway => l.ask(Ask::StartAway),
        Did::Front => l.ask(Ask::Front),
        Did::Order(p) => change(&|l| *l = p.clone()),
        Did::Row(Row::Open, Some(p)) => l.ask(Ask::Open(p)),
        Did::Row(Row::Close, Some(p)) => l.ask(Ask::Close(p)),
        Did::Row(Row::Unpin, Some(p)) => change(&|l| l.retain(|x| x.id != p.id)),
        Did::Row(Row::Pin(p), _) | Did::Row(Row::Keep, Some(p)) => change(&|l| l.push(p.clone())),
        Did::Row(Row::Taskbar, _) => l.ask(Ask::Taskbar),
        Did::Row(Row::Settings, _) => unsafe { let _ = PostMessageW(Some(HWND(l.island as _)), WM_MENU, WPARAM(2), LPARAM(0)); },
        Did::Row(..) | Did::Menu => {}
    }
}

fn show(l: &Arc<Link>) -> Result<()> { unsafe {
    if l.over() { return Ok(()); }
    window::draws();
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: inst, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("TuckDock"), ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("TuckDock"), w!("Tuck dock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
    let _own = Own(h, &l.ui);
    struct Gone; impl Drop for Gone { fn drop(&mut self) { ZONE.to.store(0, Release); ZONE.menu.store(false, Release); ZONE.last.store(0, Relaxed); *lock(&LEDGE) = None; WIN.with(|w| w.borrow_mut().take()); } }
    let _gone = Gone;
    l.ui.store(h.0 as isize, Release);
    let pins = lock(&l.pins).clone().unwrap_or_default();
    let (mut at, mut k) = screen((pins.len(), pins.len()), l.settings.get().dock.size);
    let mut bar = Bar::new(pins, k); bar.arabic = l.arabic.load(Acquire);
    // it slides in, once it is known that nothing is in its place
    bar.lively = super::island::lively(); bar.hidden();
    WIN.with(|w| *w.borrow_mut() = Some(Win { opened: None, bar, link: l.clone(), h, tracked: false, away: None, replace: true }));
    let (mut g, mut size, mut seen): (Option<Gfx>, (usize, usize), bool) = (None, (usize::MAX, usize::MAX), false);
    let mut retry = Instant::now();
    let (mut previews, mut peeking) = (Previews::default(), false);
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        if l.over() { return Ok(()); }
        let now = Instant::now();
        let (pins, replace) = with(|w| (w.bar.count(), std::mem::take(&mut w.replace))).unwrap_or_default();
        if replace || pins != size {
            let how = l.settings.get().dock.size;
            with(|w| w.bar.how = how);
            let new = screen(pins, how);
            if (new.0, new.1, pins) != (at, k, size) || g.is_none() {
                (at, k) = new; size = pins; g = None;
                let (c, rest) = places(at, k, pins);
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), c.left, c.top, c.right - c.left, c.bottom - c.top, SWP_NOACTIVATE);
                let px = |v: f32| (v * k) as i32;
                for (to, v) in ZONE.at.iter().zip([at.left, at.right, at.bottom, at.bottom - px(LIFT), rest.left - px(16.0), rest.right + px(16.0), at.bottom - px(LIFT + BAR + 16.0)]) { to.store(v, Relaxed); }
                ZONE.to.store(h.0 as isize, Release);
                *lock(&l.place) = rest;
                with(|w| { w.bar.k = k; w.bar.dirty = true; });
                l.ask(Ask::Icons((ICON * k * (1.0 + GROW)).round() as u32));   // twice the size: it grows under the mouse
                post(&l.watch, WM_MOVED, 0);
            }
        }
        if g.is_none() && now >= retry { match Gfx::new(h, canvas(size), HIGH, k) { Ok(n) => { g = Some(n); with(|w| w.bar.dirty = true); } Err(_) => retry = now + Duration::from_millis(500) } }
        let (key, block, changed) = with(|w| { let (k, b) = w.bar.peek(); (k, b, std::mem::take(&mut w.bar.changed)) }).unwrap_or_default();
        if block { previews.shut(); }
        previews.over(key.as_deref());
        let canvas_at = places(at, k, size).0;
        let of = |id: &str| with(|w| target(&w.bar, id, at, canvas_at, k)).flatten();
        if let Some(id) = previews.shown().map(str::to_string) && (changed.contains(&id) || !with(|w| w.bar.pins.iter().any(|s| s.pin.id == id)).unwrap_or(false)) { match of(&id) { Some(t) => previews.update(t), None => previews.shut() } }
        for d in previews.tick(of) { l.ask(match d { Chose::Bring(h) => Ask::Bring(h), Chose::Close(h) => Ask::Shut(h) }); }
        if peeking != previews.shown().is_some() { peeking = !peeking; with(|w| w.bar.peeking = peeking); l.ask(Ask::Titles(peeking)); }
        let running = with(|w| { if w.away.is_some_and(|t| now >= t) { w.away = None; w.bar.called = false; } let r = w.bar.step(); if w.bar.menu.is_none() { w.opened = None; } else if w.opened.is_none() { w.opened = Some(Instant::now()); } ZONE.menu.store(w.bar.menu.is_some(), Release); r }).unwrap_or(false);
        let (ledge, started) = with(|w| {
            let up = match w.bar.stand { Stand::Rest => GAP, Stand::Lifted => LIFT, Stand::Gone => return (None, None) };
            if w.bar.menu.is_some() || w.bar.peeking { return (None, None); }
            let (_, rest) = places(at, k, size);
            let top = at.bottom - ((up + BAR) * k).ceil() as i32;
            (Some((RECT { top, bottom: top + rest.bottom - rest.top, ..rest }, k)), w.bar.started.take().map(|x| canvas_at.left as f32 + x * k))
        }).unwrap_or_default();
        if std::mem::replace(&mut *lock(&LEDGE), ledge) != ledge || started.is_some() { lock(&STARTED).extend(started); let _ = PostMessageW(Some(HWND(l.island as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
        if with(|w| w.bar.unseen()) == Some(true) {
            if seen { seen = false; let _ = ShowWindow(h, SW_HIDE); }
        } else if let (true, Some(d)) = (running, g.as_mut()) {
            let failed = with(|w| { d.rtl = w.bar.arabic; d.begin_in(w.bar.extent()); w.bar.draw(d); w.bar.frames += 1; d.present().is_err() }) == Some(true);
            // where it is now, for the mouse; it may have moved under a still one
            with(|w| {
                let (none, c) = (Rect::default(), places(at, k, size).0);
                let px = |r: Rect| [c.left as f32 + r.x * k, c.top as f32 + r.y * k, c.left as f32 + r.right() * k, c.top as f32 + r.bottom() * k];
                let all = [w.bar.stretched(), w.bar.menu.as_ref().map_or(none, |m| w.bar.menu_at(m))].map(px);
                for (to, v) in ZONE.solid.iter().zip(all.iter().flatten()) { to.store(*v as i32, Relaxed); }
                let mut p = POINT::default(); if GetCursorPos(&mut p).is_ok() && w.bar.press.is_none() { through(h, !on_solid(p.x, p.y)); }
            });
            if failed { g = None; retry = now + Duration::from_millis(500); }
            else if !seen { seen = true; let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
            continue;
        }
        // nothing is written now: the fonts go back
        if let Some(d) = g.as_mut() && !peeking && with(|w| !w.bar.tip && w.bar.menu.is_none() && w.bar.wave.is_none() && !w.bar.motion.frame().again) == Some(true) { d.forget_letters(); }
        let due = with(|w| [w.bar.wake(), w.away, g.is_none().then_some(retry), previews.wake()].into_iter().flatten().min()).flatten();
        let wait = due.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
        MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
} }

/// Clicks go through the window: the soft shadow must not catch what is meant for the window under it.
fn through(h: HWND, on: bool) { unsafe {
    let (ex, t) = (GetWindowLongPtrW(h, GWL_EXSTYLE), WS_EX_TRANSPARENT.0 as isize);
    let new = if on { ex | t } else { ex & !t };
    if new != ex { SetWindowLongPtrW(h, GWL_EXSTYLE, new); }
} }

unsafe extern "system" fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    let at = |w: &Win| ((lp.0 & 0xffff) as i16 as f32 / w.bar.k, (lp.0 >> 16 & 0xffff) as i16 as f32 / w.bar.k);
    // outside `with`: what it leads to may send messages back here
    let act = |f: &dyn Fn(&mut Bar, f32, f32) -> Option<Did>| { if let Some((Some(d), l)) = with(|w| { let (x, y) = at(w); (f(&mut w.bar, x, y), w.link.clone()) }) { did(&l, d); } };
    match m {
        WM_NEWS => { with(|w| { let all = std::mem::take(&mut *lock(&w.link.news)); for n in all { w.bar.hears(n); } }); }
        WM_PINS => { with(|w| { w.replace = true; w.bar.arabic = w.link.arabic.load(Acquire); w.bar.dirty = true; let p = lock(&w.link.pins).clone().unwrap_or_default(); if p != w.bar.list() { w.bar.set_pins(p); } }); }
        WM_NEAR => { through(h, wp.0 & 4 == 0); with(|w| match wp.0 & 3 { 0 => w.away = Some(Instant::now() + Duration::from_millis(400)), n => { w.away = None; if n == 2 { w.bar.called = true; } } }); }
        WM_PRESSED => { with(|w| { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); if w.bar.menu.is_some() && w.opened.is_none_or(|t| t.elapsed() > SAME_PRESS) && !on_solid(p.x, p.y) { w.bar.menu = None; w.bar.dirty = true; } }); }
        WM_MOUSEMOVE => { with(|w| {
            // in tests on an unseen desktop there is no mouse, so nobody could stay on an icon
            let made_up = wp.0 == 0x8000 && window::testing().is_some();
            if !w.tracked && !made_up { let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; w.tracked = TrackMouseEvent(&mut t).is_ok(); }
            let was = w.bar.hot; let (x, y) = at(w); w.bar.point(x, y);
            if w.bar.hot == Some(Spot::Start) && was != w.bar.hot { w.bar.start_open = running::start_is_open(); }
        }); }
        WM_MOUSELEAVE => { with(|w| { w.tracked = false; if w.bar.press.is_none() { w.bar.leave(); } }); }
        WM_LBUTTONDOWN => { SetCapture(h); act(&|b, x, y| { b.down(x, y); None }); }
        WM_LBUTTONUP => { act(&|b, x, y| b.up(x, y)); let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => { with(|w| if w.bar.press.is_some() { w.bar.leave(); }); }
        WM_RBUTTONUP => act(&|b, x, y| b.right(x, y)),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE | WM_POWERBROADCAST => { let lively = super::island::lively(); with(|w| { w.replace = true; w.bar.lively = lively; }); }
        // only the switch closes it
        WM_CLOSE => {}
        WM_TELL if let Some(f) = window::testing() => { with(|w| {
            if wp.0 > 0 { w.bar.alone = wp.0 == 1; }
            let (b, r) = (&w.bar, w.bar.bar());
            let _ = std::fs::write(f.with_extension("dock.json"), serde_json::json!({ "stand": format!("{:?}", b.stand), "settled": !b.motion.frame().again, "full": b.full, "crowded": b.crowded, "called": b.called, "menu": b.menu.as_ref().map(|m| m.rows.len()), "rows": b.menu.as_ref().map(|m| { let r = b.menu_at(m); m.rows.iter().enumerate().map(|(n, row)| (format!("{row:?}").split(['(', ' ']).next().unwrap_or("").to_string(), r.cx(), r.y + PAD + (n as f32 + 0.5) * ROW)).collect::<Vec<_>>() }), "scale": b.k, "frames": b.frames,
                "bar": [r.x, r.y, r.w, r.h], "pins": b.pins.iter().map(|s| (s.pin.name.clone(), s.running, s.icon.is_some())).collect::<Vec<_>>() }).to_string());
        }); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
} }

// ---------------------------------------------------------------- the one that asks

/// The first pins: what of these is installed. The mail also as a website.
const FIRST_ONES: [(&str, &str); 5] = [("google chrome", ""), ("t3 code", ""), ("slack", ""), ("zoho mail", "https://mail.zoho.com/"), ("obsidian", "")];
pub fn first_pins(all: &[apps::App]) -> Vec<Pin> {
    FIRST_ONES.iter().filter_map(|(name, site)| match all.iter().find(|a| a.name.to_lowercase().starts_with(name)) {
        Some(a) => Some(Pin { id: a.id.clone(), name: a.name.clone(), exe: String::new() }),
        None => (!site.is_empty()).then(|| Pin { id: site.to_string(), name: "Zoho Mail".into(), exe: String::new() }),
    }).collect()
}

/// Is a window over this place? Not counting ours, the desktop's and the small helpers other programs keep on top.
pub fn crowded(place: RECT) -> bool { unsafe {
    struct Look { place: RECT, found: bool }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
        let look = &mut *(l.0 as *mut Look);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 { return true.into(); }
        let (mut r, p) = (RECT::default(), look.place);
        // without the unseen border Windows adds around a window
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() && GetWindowRect(h, &mut r).is_err() { return true.into(); }
        if r.left >= p.right || r.right <= p.left || r.top >= p.bottom || r.bottom <= p.top { return true.into(); }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4).is_ok() && cloaked != 0 { return true.into(); }
        // on top and see-through: a badge or a dictation bar of another program
        if ex & (WS_EX_TOPMOST | WS_EX_LAYERED).0 == (WS_EX_TOPMOST | WS_EX_LAYERED).0 { return true.into(); }
        let mut b = [0u16; 64]; let n = GetClassNameW(h, &mut b).max(0) as usize;
        if matches!(&*String::from_utf16_lossy(&b[..n]), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame" | "TopLevelWindowForOverflowXamlIsland") { return true.into(); }
        look.found = true; false.into()
    } }
    let mut l = Look { place, found: false };
    let _ = EnumWindows(Some(each), LPARAM(&mut l as *mut _ as isize));
    l.found
} }

/// What the messages of the watching window leave for its loop.
#[derive(Default)]
struct Heard { guard: Cell<bool>, /** windows that ask for attention */ flash: RefCell<Vec<isize>>, list: Cell<bool>, place: Cell<bool>, pins: Cell<bool>, explorer: Cell<bool>, title: Cell<bool>, shell: Cell<u32>, started: Cell<u32> }
thread_local! { static HEARD: Heard = Heard::default(); }
unsafe extern "system" fn listens(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    HEARD.with(|f| match m {
        WM_MOVED => f.place.set(true),
        WM_GUARD => f.guard.set(true),
        WM_PINS => { f.pins.set(true); f.list.set(true); }
        _ if m != 0 && m == f.shell.get() && attention::is_flash(wp.0) => f.flash.borrow_mut().push(lp.0),
        _ if m != 0 && m == f.shell.get() => match wp.0 as u32 & 0x7fff {
            // a window came, went, or is in front
            1 | 2 | 4 => { f.list.set(true); f.place.set(true); }
            // its title changed: matters for a website only
            6 => f.title.set(true),
            // smaller, larger, away
            5 | 13 => f.place.set(true),
            _ => {}
        },
        _ if m != 0 && m == f.started.get() => f.explorer.set(true),
        _ => {}
    });
    if m == WM_CLOSE { return LRESULT(0); }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

fn watch(l: &Link) -> Result<()> { unsafe {
    if l.over() { return Ok(()); }
    let _com = apps::Com::new();
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(listens), hInstance: inst, lpszClassName: w!("TuckDockWatch"), ..Default::default() });
    // never shown; Windows tells only top-level windows of the others
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("TuckDockWatch"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
    let _own = Own(h, &l.watch);
    HEARD.with(|f| { f.shell.set(RegisterWindowMessageW(w!("SHELLHOOK"))); f.started.set(RegisterWindowMessageW(w!("TaskbarCreated"))); f.list.set(true); f.place.set(true); });
    let _ = RegisterShellHookWindow(h);
    notify::on_guard(guard_changed);
    l.watch.store(h.0 as isize, Release); WATCH.store(h.0 as isize, Release);
    struct Left<'a>(&'a Link, HWND);
    impl Drop for Left<'_> { fn drop(&mut self) {
        let _ = WATCH.compare_exchange(self.1.0 as isize, 0, AcqRel, Relaxed);
        let _ = unsafe { DeregisterShellHookWindow(self.1) };
        // switched off, and not on again since
        if self.0.over() && TURN.load(SeqCst) == self.0.turn + 1 { taskbar::give_back(); }
    } }
    let _left = Left(l, h);

    if lock(&l.pins).is_none() {
        let mut p = first_pins(&apps::list().unwrap_or_default());
        for p in &mut p { p.exe = running::target(&p.id); }
        *lock(&l.pins) = Some(p.clone());
        l.settings.change(|s| if s.dock.pins.is_none() { s.dock.pins = Some(p) });
        post(&l.ui, WM_PINS, 0);
    }
    let mut known = running::Known::default();
    let (mut px, mut have): (u32, Vec<(String, u32)>) = (0, vec![]);
    let (mut told, mut over): (Option<(Vec<(String, bool)>, Vec<Pin>)>, Option<(bool, bool)>) = (None, None);
    let mut icons = crate::core::icon::Cache::default();
    let mut others: Vec<Pin> = vec![];
    // of each app its windows, whether they are away, and while the panel is open their titles
    let (mut sets, mut named): (Vec<(String, Vec<(isize, bool, u64)>)>, bool) = (vec![], false);
    let mut alone: Option<Instant> = None;
    let mut marks = attention::Marks::default();
    // the taskbar goes when the guard is there to bring it back; hidden altogether only when he asked for it
    let (mut hider, mut refused): (Option<shell::Hider>, bool) = (None, false);
    let (mut hide, mut tries, mut titles): (Option<Instant>, u32, Option<Instant>) = (Some(Instant::now()), 0, None);
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        if l.over() { return Ok(()); }
        let pins = lock(&l.pins).clone().unwrap_or_default();
        let asks = std::mem::take(&mut *lock(&l.asks));
        let asked = !asks.is_empty();
        for a in asks {
            let of = |k: &mut running::Known, p: &Pin| k.windows(std::slice::from_ref(p)).pop().unwrap_or_default();
            match a {
                Ask::Click(p) => match click(&of(&mut known, &p)) {
                    Act::Open => apps::open(p.id),
                    Act::Front(w) => running::bring(w),
                    Act::Minimise(all) => for w in all { running::put_away(w); },
                },
                Ask::Open(p) => apps::open(p.id),
                Ask::Close(p) => for w in of(&mut known, &p) { running::close(w.handle); },
                Ask::Bring(h) => running::bring(h),
                Ask::Shut(h) => running::close(h),
                Ask::Titles(on) => named = on,
                Ask::Start => running::start_menu(),
                Ask::StartAway => running::leave_start(),
                Ask::Taskbar => if let Some(h) = &hider { h.call(); },
                Ask::Front => l.tell(News::Front(known.front())),
                Ask::Icons(n) => px = n,
            }
        }
        let now = Instant::now();
        if hide.is_some_and(|t| now >= t) { tries += 1; hide = if taskbar::hide() { tries = 0; None } else { Some(now + Duration::from_secs(if tries < 20 { 1 } else { 60 })) }; }
        let (list, place) = HEARD.with(|f| {
            if f.explorer.take() { hide = Some(now + Duration::from_secs(3)); let _ = RegisterShellHookWindow(h); }
            if f.title.take() && titles.is_none() && (named || pins.iter().any(Pin::web)) { titles = Some(now + Duration::from_secs(1)); }
            if f.pins.take() { told = None; sets.clear(); have.clear(); }
            (f.list.take(), f.place.take())
        });
        // the guard died: another is started at once. When that fails too, the taskbar comes back until there is one
        if HEARD.with(|f| f.guard.take()) { alone = if notify::guarded() { None } else { Some(now + UNGUARDED) }; }
        if alone.is_some_and(|t| now >= t) {
            alone = None;
            if !notify::guarded() { crate::note!("dock: no guard, so the taskbar is back"); hider = None; l.tell(News::Alone(false)); taskbar::give_back(); tries = 0; hide = Some(now + Duration::from_secs(60)); }
        }
        let want = hide.is_none() && l.settings.get().dock.hide_taskbar;
        if !want { refused = false; }
        if want != hider.is_some() && !refused {
            hider = None;
            if want {
                let s = l.settings.clone();
                // its key is the way out: then the setting is off too
                match shell::Hider::start(shell::Config::default(), notify::guarded(), move || { s.change(|s| s.dock.hide_taskbar = false); }) { Ok(h) => hider = Some(h), Err(e) => { refused = true; crate::note!("dock: the taskbar only hides itself ({e:?})"); } }
            }
            l.tell(News::Alone(hider.is_some()));
        }
        let late = titles.is_some_and(|t| now >= t);
        if late { titles = None; }
        if list || asked || late {
            let (all, run) = known.all_apps(&pins);
            let new = (pins.iter().zip(&all).map(|(p, w)| (p.id.clone(), !w.is_empty())).collect::<Vec<_>>(), run);
            for (p, w) in pins.iter().chain(&new.1).zip(&all) { if marks.marked(&p.id) && (w.is_empty() || w.iter().any(|w| w.front)) { marks.opened(&p.id); l.tell(News::Asks(p.id.clone(), false)); } }
            // a new app is told of before its windows
            if told.as_ref() != Some(&new) { others = new.1.clone(); l.tell(News::Running(new.0.clone(), new.1.clone())); told = Some(new); }
            sets.retain(|s| pins.iter().chain(&others).any(|p| p.id == s.0));
            for (p, w) in pins.iter().chain(&others).zip(&all) {
                let mut set: Vec<_> = w.iter().map(|w| (w.handle, w.small, if named { running::title_mark(w.handle) } else { 0 })).collect();
                set.sort_unstable();
                if sets.iter().any(|s| s.0 == p.id && s.1 == set) { continue; }
                sets.retain(|s| s.0 != p.id); sets.push((p.id.clone(), set));
                l.tell(News::Windows(p.id.clone(), w.iter().map(|w| w.handle).collect()));
            }
        }
        for w in HEARD.with(|f| std::mem::take(&mut *f.flash.borrow_mut())) {
            if let Some((id, _)) = sets.iter().find(|s| s.1.iter().any(|x| x.0 == w)) && marks.flashed(id, running::in_front(w)) { l.tell(News::Asks(id.clone(), true)); }
        }
        if px > 0 { for p in pins.iter().chain(&others).filter(|p| !p.web()) { let key = (p.id.clone(), px); if !have.contains(&key) { l.tell(News::Icon(p.id.clone(), icons.get(&p.id, px, || apps::dock_icon(&p.id, px)))); have.retain(|h| h.0 != p.id); have.push(key); } } }
        have.retain(|h| pins.iter().chain(&others).any(|p| p.id == h.0));
        let at = *lock(&l.place);
        let ui = HWND(l.ui.load(Acquire) as _);
        if (list || place) && at.right > at.left && !ui.is_invalid() {
            let new = (window::covered_too(ui, HWND(l.island as _)), crowded(at));
            if over != Some(new) { over = Some(new); l.tell(News::Over { full: new.0, crowded: new.1 }); }
        }
        if list || place {
            // a window that opens or is dragged tells of every step: they are taken together, and the last one counts
            std::thread::sleep(Duration::from_millis(80));
            continue;
        }
        let due = [hide, titles, alone].into_iter().flatten().min().map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
        MsgWaitForMultipleObjectsEx(None, due, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
} }

#[cfg(test)]
mod tests {
    use super::*;
    fn pin(n: &str) -> Pin { Pin { id: format!("{APPS}{n}"), name: n.into(), exe: String::new() } }
    fn bar() -> Bar { Bar::new(["a", "b", "c", "d", "e"].map(pin).to_vec(), 1.0) }
    fn tick(b: &mut Bar) -> bool { b.clock = Some(b.now() + 1.0 / 60.0); b.step() }
    fn settle(b: &mut Bar) { for _ in 0..900 { tick(b); } }
    fn mid(b: &Bar, n: usize) -> (f32, f32) { let r = b.icon(n); (r.cx(), r.cy()) }

    #[test] fn clicks_menus_and_order() {
        let mut b = bar();
        let (x, y) = mid(&b, 2);
        b.down(x, y); assert_eq!(b.up(x, y), Some(Did::Click(pin("c"))));
        b.down(x, y); assert_eq!(b.up(x + 72.0, y), None, "let go elsewhere");
        let s = b.bar(); b.down(s.x + START, y); assert_eq!(b.up(s.x + START, y), Some(Did::Start));
        b.down(s.x + START, y); assert_eq!(b.up(s.x + START, y), Some(Did::StartAway), "a second click closes it");
        // only one with a window can be closed
        assert_eq!(b.right(x, y), Some(Did::Menu)); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Open, Row::Unpin]);
        b.hears(News::Running(vec![(pin("c").id, true), (pin("a").id, false)], vec![]));
        b.right(x, y); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Open, Row::Unpin, Row::Close]);
        let r = b.menu_at(b.menu.as_ref().unwrap()); let (mx, my) = (r.cx(), r.y + PAD + ROW * 1.5);
        b.down(mx, my); assert_eq!(b.up(mx, my), Some(Did::Row(Row::Unpin, Some(pin("c"))))); assert!(b.menu.is_none());
        // the first one is carried to the end
        let (a, e) = (mid(&b, 0), mid(&b, 4));
        b.down(a.0, a.1); b.point(e.0, e.1);
        assert_eq!(b.up(e.0, e.1), Some(Did::Order(["b", "c", "d", "e", "a"].map(pin).to_vec())));
        // what is pinned already is not offered again
        b.hears(News::Front(Some(pin("A")))); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Settings]);
        b.hears(News::Front(Some(pin("z")))); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Pin(pin("z")), Row::Settings]);
    }
    #[test] fn the_wave_under_the_mouse_ends() {
        let mut b = bar(); let (x, y) = mid(&b, 2);
        b.point(x, y); settle(&mut b);
        assert!((b.moving(2).unwrap().scale - 1.0 - GROW).abs() < 0.01 && b.moving(1).unwrap().scale > 1.05 && b.moving(1).unwrap().scale < b.moving(2).unwrap().scale && (b.icon_mid(2) - b.icon(2).cx()).abs() < 0.5);
        assert!(b.stretched().x >= 19.0 && b.stretched().right() <= b.size().0 - 19.0, "room for the shadow");
        b.tip = true; assert!((0..50).all(|_| !tick(&mut b)), "a still mouse costs nothing");
        b.leave(); settle(&mut b); assert!((0..5).all(|n| b.moving(n).unwrap().scale == 1.0 && (b.icon_mid(n) - b.icon(n).cx()).abs() < 0.01));
    }
    #[test] fn an_app_that_starts_hops_and_an_unpinned_one_shrinks() {
        let mut b = bar(); let (x, y) = mid(&b, 1);
        b.down(x, y); b.up(x, y);
        let mut high = 0.0f32; for _ in 0..60 { tick(&mut b); high = high.max(b.moving(1).unwrap().lift); }
        assert!(high > 15.0);
        b.hears(News::Running(vec![(pin("b").id, true)], vec![])); settle(&mut b); assert!(b.moving(1).unwrap().lift == 0.0 && b.moving(1).unwrap().dot == 1.0);
        b.down(x, y); b.up(x, y); tick(&mut b); assert!(b.moving(1).unwrap().lift == 0.0, "one that runs is only brought forward");
        b.set_pins(["a", "c", "d", "e"].map(pin).to_vec()); tick(&mut b);
        assert!(b.gone.len() == 1 && b.motion.frame().icons.len() == 5);
        settle(&mut b); assert!(b.gone.is_empty() && b.motion.frame().icons.len() == 4 && !tick(&mut b));
    }
    #[test] fn new_pins_keep_the_dots_and_icons_of_the_old() {
        let mut b = bar(); b.hears(News::Running(vec![(pin("c").id, true)], vec![]));
        b.set_pins(vec![pin("c"), pin("n")]);
        assert!(b.pins[0].running && !b.pins[1].running && b.pins.len() == 2);
    }
    #[test] fn a_film_or_a_window_sends_it_away() {
        let mut b = bar();
        b.hears(News::Over { full: false, crowded: true }); settle(&mut b); assert!(b.unseen());
        b.called = true; settle(&mut b); assert!(b.stand == Stand::Lifted && !b.unseen() && (b.motion.frame().up - LIFT).abs() < 0.01);
        b.hears(News::Over { full: true, crowded: true }); let (x, y) = mid(&b, 1); b.right(x, y); settle(&mut b); assert!(b.unseen() && b.menu.is_none(), "also at the edge and with a menu open");
        b.called = false; b.hears(News::Over { full: false, crowded: false }); settle(&mut b); assert_eq!((b.stand, b.motion.frame().up), (Stand::Rest, GAP));
        // at rest nothing is drawn
        assert!((0..50).all(|_| !tick(&mut b)));
    }
    #[test] fn one_that_asks_hops_once_and_keeps_its_mark() {
        let mut b = bar(); b.hears(News::Running(vec![(pin("b").id, true)], vec![])); settle(&mut b);
        b.hears(News::Asks(pin("b").id, true));
        let mut high = 0.0f32; for _ in 0..240 { tick(&mut b); high = high.max(b.moving(1).unwrap().lift); }
        assert!(high > 10.0 && b.moving(1).unwrap().lift == 0.0 && b.pins[1].asks && !tick(&mut b), "one hop, then still");
        b.hears(News::Asks(pin("b").id, false)); assert!(!b.pins[1].asks);
    }
    #[test] fn without_a_taskbar_it_need_not_stand_higher() {
        let mut b = bar(); b.hears(News::Over { full: false, crowded: true }); b.hears(News::Alone(true)); b.called = true; settle(&mut b);
        assert_eq!((b.stand, b.motion.frame().up), (Stand::Rest, GAP));
        b.hears(News::Front(None)); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Taskbar, Row::Settings]);
    }
    #[test] fn the_dock_is_made_of_what_every_panel_is() {
        use crate::widgets::look::{Look, of};
        for look in Look::ALL { for k in [1.0, 1.5] {
            let t = of(look, Some(&Image { w: 2, h: 1, bgra: Arc::new(vec![0, 110, 240, 255, 10, 30, 60, 255]) }));
            // the same wallpaper under both: a bright part and a dark one
            let wall = |g: &Gfx, w: f32, h: f32| { g.rect(Rect::new(0.0, 0.0, w / 2.0, h), 0.0, Color::hex(0xF06E00)); g.rect(Rect::new(w / 2.0, 0.0, w / 2.0, h), 0.0, Color::hex(0x1E1E14)); };
            let mut b = Bar::new(vec![], k); b.theme = t;
            let (w, h) = b.size(); let place = b.stretched();
            let shot = |draw: &dyn Fn(&Gfx)| { let g = Gfx::offscreen(w, h, k).unwrap(); g.begin(); wall(&g, w, h); draw(&g); g.present().unwrap(); g.pixels().unwrap() };
            let (dock, widget) = (shot(&|g| b.draw(g)), shot(&|g| material::panel(g, place, RADIUS, &t)));
            let mut seen = 0;
            for y in 0..dock.1 { for x in 0..dock.0 {
                // where nothing lies on the bar: left and right of the nine dots
                let (dx, dy) = ((x as f32 + 0.5) / k, (y as f32 + 0.5) / k);
                if (dx - (place.x + START)).abs() < 20.0 && dy > place.y + 15.0 && dy < place.bottom() - 15.0 { continue; }
                let at = ((y * dock.0 + x) * 4) as usize;
                seen += place.contains(dx, dy) as u32;
                for c in 0..4 { assert!(dock.2[at + c].abs_diff(widget.2[at + c]) <= 1, "{look:?} at {dx},{dy}: {:?} and {:?}", &dock.2[at..at + 4], &widget.2[at..at + 4]); }
            } }
            assert!(seen > 1000);
        } }
    }
    #[test] fn the_edge_calls_it() {
        let z = [0, 1920, 1080, 1022, 709, 1211, 922];
        assert_eq!([(960, 1079), (5, 1079), (5, 1030), (960, 950), (5, 950), (960, 500), (1920, 1079), (960, 1080)].map(|(x, y)| near(z, x, y)), [2, 2, 1, 1, 0, 0, 0, 0]);
    }
    #[test] fn sharp_and_whole_at_every_scale() {
        for k in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0] {
            for pins in [0, 1, 5, 12] {
                let r = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
                let (c, rest) = places(r, k, (pins, pins));
                assert!(c.bottom == r.bottom && ((c.left + c.right) - (r.left + r.right)).abs() <= 1, "in the middle, at the bottom");
                assert!(rest.left >= c.left && rest.right <= c.right && rest.top > c.top && rest.bottom < c.bottom);
                let mut b = Bar::new((0..pins).map(|n| pin(&n.to_string())).collect(), k);
                b.hears(News::Front(Some(pin("z")))); if pins > 0 { let (x, y) = mid(&b, pins - 1); b.pins[pins - 1].running = true; b.right(x, y); }
                for to in [Stand::Rest, Stand::Lifted] {
                    b.lively = false; b.tell(Event::Stands(to));
                    let whole = Rect::new(0.0, 0.0, b.size().0, (HIGH * k).ceil() / k);
                    let m = b.menu_at(b.menu.as_ref().unwrap());
                    for r in [b.bar(), m] { assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= whole.w && r.bottom() <= whole.h, "scale {k}: {r:?}"); }
                    for n in 0..pins { let r = b.icon(n); for v in [r.x, r.y, r.w] { assert!((v * k - (v * k).round()).abs() < 0.01, "between two pixels at scale {k}"); } assert_eq!((r.w * k).round() as u32, (ICON * k).round() as u32); }
                }
            }
        }
    }
    #[test] fn it_is_drawn_inside_what_it_says() {
        for k in [1.0, 1.5] {
            let mut b = bar(); b.k = k; b.pins[1].running = true;
            let (x, y) = mid(&b, 0); b.point(x, y); b.tip = true;
            for turn in 0..3 {
                if turn == 1 { b.right(x, y); } if turn == 2 { b.menu = None; b.down(x, y); b.point(x + 90.0, y); }
                let g = Gfx::offscreen(b.size().0, b.size().1, k).unwrap(); g.begin(); b.draw(&g); g.present().unwrap();
                let (w, _, p) = g.pixels().unwrap(); let e = b.extent();
                assert!(p.chunks_exact(4).any(|p| p[3] > 0));
                for (n, p) in p.chunks_exact(4).enumerate() { if p[3] > 0 { let (x, y) = (((n as u32 % w) as f32 + 0.5) / k, ((n as u32 / w) as f32 + 0.5) / k); assert!(e.contains(x, y), "{turn}: {x},{y} outside {e:?}"); } }
            }
        }
    }
    #[test] fn the_first_pins() {
        let app = |n: &str| apps::App { id: format!("{APPS}{n}"), name: n.into() };
        let names = |l: &[&str]| first_pins(&l.iter().map(|n| app(n)).collect::<Vec<_>>()).into_iter().map(|p| (p.name.clone(), p.web())).collect::<Vec<_>>();
        assert_eq!(names(&["Obsidian", "Paint", "Slack", "T3 Code (Beta)", "Google Chrome"]), [("Google Chrome".into(), false), ("T3 Code (Beta)".into(), false), ("Slack".into(), false), ("Zoho Mail".into(), true), ("Obsidian".into(), false)]);
        assert_eq!(names(&["Zoho Mail - Desktop"]), [("Zoho Mail - Desktop".into(), false)]);
    }
    #[test] fn running_apps_come_go_and_can_be_kept() {
        let mut b = bar();
        b.hears(News::Running(vec![], vec![pin("x"), pin("y")]));
        assert!(b.pins.len() == 7 && b.kept == 5 && b.pins[5].running && b.list().len() == 5);
        settle(&mut b);
        assert!(b.motion.frame().split.is_some() && b.motion.frame().icons.iter().all(|i| i.scale == 1.0));
        for n in 0..7 { assert!((b.icon_mid(n) - b.icon(n).cx()).abs() < 1.0, "drawn where it is hit: {n}"); }
        let (x, y) = mid(&b, 5);
        b.down(x, y); assert_eq!(b.up(x, y), Some(Did::Click(pin("x"))));
        b.right(x, y); assert_eq!(b.menu.as_ref().unwrap().rows, [Row::Open, Row::Keep, Row::Close]); b.menu = None;
        // not carried: only pins have an order
        let a = mid(&b, 0); b.down(x, y); b.point(a.0, a.1); assert!(b.drag.is_none()); b.leave();
        // kept: it is a pin now
        b.set_pins(["a", "b", "c", "d", "e", "x"].map(pin).to_vec());
        assert!(b.kept == 6 && b.pins.len() == 7 && b.pins[5].pin == pin("x"));
        b.hears(News::Running(vec![], vec![])); settle(&mut b);
        assert!(b.pins.len() == 6 && b.motion.frame().split.is_none() && b.gone.is_empty());
    }
    #[test] #[ignore] fn picture_of_what_runs_now() {
        let _com = apps::Com::new();
        let mut pins = first_pins(&apps::list().unwrap());
        for p in &mut pins { p.exe = running::target(&p.id); }
        let (w, others) = running::Known::default().all_apps(&pins);
        println!("also running {:?}", others.iter().map(|p| &p.name).collect::<Vec<_>>());
        let k = 1.5;
        let mut b = Bar::new(pins.clone(), k);
        b.lively = false;
        let others = if others.is_empty() { vec![pin("x"), pin("y")] } else { others };
        b.hears(News::Running(pins.iter().zip(&w).map(|(p, w)| (p.id.clone(), !w.is_empty())).collect(), others));
        for s in &mut b.pins { if !s.pin.web() { s.icon = apps::dock_icon(&s.pin.id, (ICON * k * (1.0 + GROW)).round() as u32); } }
        b.step();
        let (bw, bh) = b.size();
        let g = Gfx::offscreen(bw, bh, k).unwrap(); g.begin(); b.draw(&g); g.present().unwrap();
        let (w, h, mut px) = g.pixels().unwrap();
        for p in px.chunks_exact_mut(4) { let back = 90 * (255 - p[3] as u32) / 255; p.swap(0, 2); for c in &mut p[..3] { *c = (*c as u32 + back).min(255) as u8; } p[3] = 255; }
        let mut e = png::Encoder::new(std::fs::File::create(std::env::var("PICTURE").unwrap()).unwrap(), w, h); e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

