//! Window previews: resting on a dock icon shows a panel above it with a live picture and the title of each window. The
//! pictures are DWM's own thumbnails: Windows draws them, we never see their pixels, and they are given back when the panel
//! closes. No thread and no timer of its own: it lives on the dock's thread, which asks `wake` and calls `tick`. Closed, it
//! holds no window and no memory of any title.
use super::gfx::*;
use crate::{bus::Image, widgets::look::Theme};
use std::{cell::RefCell, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Dwm::*, System::LibraryLoader::GetModuleHandleW, UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

// ---------------------------------------------------------------- when

/// The mouse rests this long on an icon before the panel opens.
pub const OPEN_AFTER: Duration = Duration::from_millis(400);
/// Over another icon with the panel open: long enough to cross one on the way up to the panel.
pub const SWITCH_AFTER: Duration = Duration::from_millis(120);
/// The mouse has left the icon and the panel.
pub const CLOSE_AFTER: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq)]
pub enum Step { Open(String), Close }

/// Which panel should be open, and from when. Plain sums: the time is handed in.
#[derive(Default)]
pub struct Timing { over: Option<String>, inside: bool, open: Option<String>, /** closed by a click: not again until the mouse has been elsewhere */ spent: Option<String>, next: Option<(Instant, Step)> }
impl Timing {
    /// The icon with windows under the mouse.
    pub fn over(&mut self, key: Option<&str>, now: Instant) {
        if self.over.as_deref() == key { return; }
        self.over = key.map(Into::into);
        if self.spent != self.over { self.spent = None; }
        self.settle(now);
    }
    pub fn inside(&mut self, inside: bool, now: Instant) { if self.inside != inside { self.inside = inside; self.settle(now); } }
    fn settle(&mut self, now: Instant) {
        let want = if self.inside && self.open.is_some() { None } else {
            match (&self.over, &self.open) {
                (Some(o), _) if self.spent.as_ref() == Some(o) => self.open.as_ref().map(|_| (CLOSE_AFTER, Step::Close)),
                (Some(o), Some(p)) if o == p => None,
                (Some(o), Some(_)) => Some((SWITCH_AFTER, Step::Open(o.clone()))),
                (Some(o), None) => Some((OPEN_AFTER, Step::Open(o.clone()))),
                (None, Some(_)) => Some((CLOSE_AFTER, Step::Close)),
                (None, None) => None,
            }
        };
        self.next = match (want, self.next.take()) {
            (Some((_, s)), Some((t, old))) if s == old => Some((t, old)),
            (Some((d, s)), _) => Some((now + d, s)),
            (None, _) => None,
        };
    }
    pub fn wake(&self) -> Option<Instant> { self.next.as_ref().map(|n| n.0) }
    pub fn fire(&mut self, now: Instant) -> Option<Step> {
        if self.next.as_ref().is_none_or(|n| n.0 > now) { return None; }
        let step = self.next.take()?.1;
        self.open = match &step { Step::Open(k) => Some(k.clone()), Step::Close => None };
        if self.open.is_none() { self.inside = false; }
        Some(step)
    }
    /// Closed at once, by a click or by the dock.
    pub fn shut(&mut self) { self.open = None; self.next = None; self.inside = false; self.spent = self.over.clone(); }
    pub fn open(&self) -> Option<&str> { self.open.as_deref() }
}

// ---------------------------------------------------------------- where

pub const MOST: usize = 6;
const PAD: f32 = 8.0;
const CARD: f32 = 208.0;
const HEAD: f32 = 30.0;
const VIEW_HIGH: f32 = 120.0;
const INNER: f32 = 6.0;
const MORE: f32 = 24.0;
/// From the panel to the sides of the screen.
const EDGE: f32 = 8.0;
/// Around the panel in its window: the shadow.
const SOFT: f32 = 18.0;
const ROUND: f32 = super::material::RADIUS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card { pub frame: Rect, pub title: Rect, pub cross: Rect, pub view: Rect }
#[derive(Clone, Debug, PartialEq)]
pub struct Layout { pub w: f32, pub h: f32, pub cards: Vec<Card>, /** the line and how many it stands for */ pub more: Option<(Rect, usize)> }

/// The panel for this many windows on a screen this wide, in DIPs from its own corner. Cards shrink before they leave it.
pub fn layout(windows: usize, screen: f32) -> Layout {
    let n = windows.min(MOST);
    let card = CARD.min((screen - 2.0 * EDGE - 2.0 * PAD) / n.max(1) as f32).floor();
    let high = HEAD + ((VIEW_HIGH * card / CARD).round()) + INNER;
    let cards = (0..n).map(|i| {
        let frame = Rect::new(PAD + i as f32 * card, PAD, card, high);
        let cross = Rect::new(frame.right() - 28.0, frame.y + 4.0, 22.0, 22.0);
        Card { frame, cross, title: Rect::new(frame.x + 8.0, frame.y + 4.0, card - 40.0, 22.0), view: Rect::new(frame.x + INNER, frame.y + HEAD, card - 2.0 * INNER, high - HEAD - INNER) }
    }).collect();
    let w = 2.0 * PAD + n as f32 * card;
    let more = (windows > MOST).then(|| (Rect::new(PAD, PAD + high, w - 2.0 * PAD, MORE), windows - MOST));
    Layout { w, h: 2.0 * PAD + high + if more.is_some() { MORE } else { 0.0 }, cards, more }
}

/// The panel on the screen, in pixels: its middle over `anchor.0`, its bottom at `anchor.1`, never past an edge.
pub fn place(l: &Layout, anchor: (i32, i32), screen: RECT, k: f32) -> RECT {
    let (w, h, edge) = ((l.w * k).ceil() as i32, (l.h * k).ceil() as i32, (EDGE * k).floor() as i32);
    let x = (anchor.0 - w / 2).min(screen.right - edge - w).max(screen.left + edge);
    let y = (anchor.1 - h).max(screen.top);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// A picture of this size in this room of pixels: its shape kept, never enlarged, in the middle.
pub fn fitted(room: RECT, size: (i32, i32)) -> RECT {
    let (rw, rh) = ((room.right - room.left) as f32, (room.bottom - room.top) as f32);
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let k = (rw / w).min(rh / h).min(1.0);
    let (w, h) = ((w * k).round() as i32, (h * k).round() as i32);
    let (x, y) = (room.left + (rw as i32 - w) / 2, room.top + (rh as i32 - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit { Window(usize), Cross(usize) }
pub fn hit(l: &Layout, x: f32, y: f32) -> Option<Hit> {
    l.cards.iter().enumerate().find_map(|(n, c)| if c.cross.contains(x, y) { Some(Hit::Cross(n)) } else { c.frame.contains(x, y).then_some(Hit::Window(n)) })
}

// ---------------------------------------------------------------- the panel

/// What the dock knows of the app under the mouse.
pub struct Target {
    /// What the dock is made of now.
    pub theme: Theme,
    pub key: String,
    /// The app's icon, shown for a window that is minimised.
    pub icon: Option<Image>,
    /// Its windows, the uppermost first.
    pub windows: Vec<isize>,
    /// In pixels of the screen: the middle of the icon, and where the panel ends.
    pub anchor: (i32, i32),
    /// The whole screen the dock is on.
    pub screen: RECT,
    pub scale: f32,
    pub arabic: bool,
}
/// What the user asked for. Do it on a thread that does not draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did { Bring(isize), Close(isize) }

/// A DWM thumbnail, given back when dropped.
struct Thumb(isize);
impl Drop for Thumb { fn drop(&mut self) { unsafe { let _ = DwmUnregisterThumbnail(self.0); } } }

struct Shown { handle: isize, title: String, thumb: Option<Thumb> }
struct Panel { h: HWND, shown: Vec<Shown>, total: usize, lay: Layout, at: RECT, icon: Option<Image>, scale: f32, arabic: bool, gfx: Option<Gfx>, hot: Option<Hit>, press: Option<Hit>, inside: bool, did: Vec<Did>, theme: Theme }
thread_local! { static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) }; }
fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> { PANEL.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.as_mut().map(f))) }

fn title(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { GetWindowTextW(h, &mut b) }.max(0) as usize; String::from_utf16_lossy(&b[..n]) }

impl Panel {
    /// Brings the panel up to date with these windows: keeps the thumbnails that stay, gives back the others.
    fn fill(&mut self, windows: &[isize], anchor: (i32, i32), screen: RECT) {
        let k = self.scale;
        let same = self.shown.len() == windows.len().min(MOST) && self.shown.iter().zip(windows).all(|(s, w)| s.handle == *w) && self.total == windows.len();
        self.total = windows.len();
        self.lay = layout(windows.len(), (screen.right - screen.left) as f32 / k);
        let (at, soft) = (place(&self.lay, anchor, screen, k), (SOFT * k).round() as i32);
        let at = RECT { left: at.left - soft, top: at.top - soft, right: at.right + soft, bottom: at.bottom + soft };
        // only a title changed: what is under the mouse stays so
        if !same { self.hot = None; self.press = None; }
        if (at.right - at.left, at.bottom - at.top) != (self.at.right - self.at.left, self.at.bottom - self.at.top) { self.gfx = None; }
        self.at = at;
        let mut old = std::mem::take(&mut self.shown);
        let ours = self.h;
        self.shown = windows.iter().take(MOST).zip(&self.lay.cards).map(|(&handle, card)| {
            let w = HWND(handle as _);
            let kept = old.iter().position(|s| s.handle == handle).and_then(|n| old.swap_remove(n).thumb);
            // a minimised window has no picture to show: its icon stands for it
            let thumb = if unsafe { IsIconic(w).as_bool() } { None } else { kept.or_else(|| unsafe { DwmRegisterThumbnail(ours, w) }.ok().map(Thumb)).filter(|t| lay_in(t.0, card.view, k)) };
            Shown { handle, title: title(w), thumb }
        }).collect();
    }
    fn draw(&self, g: &Gfx) {
        const INK: Color = Color::hex(0xF5F5F7);
        let white = Color::hex(0xFFFFFF);
        let all = Rect::new(0.0, 0.0, self.lay.w, self.lay.h);
        let soft = (SOFT * self.scale).round() / self.scale;
        g.transform(1.0, 0.0, 0.0, soft, soft);
        super::material::panel(g, all, ROUND, &self.theme);
        for (n, (s, c)) in self.shown.iter().zip(&self.lay.cards).enumerate() {
            let hot = matches!(self.hot, Some(Hit::Window(i) | Hit::Cross(i)) if i == n);
            if hot { g.rect(c.frame.inset(2.0), 8.0, white.a(if self.press == Some(Hit::Window(n)) { 0.06 } else { 0.1 })); }
            g.text(&s.title, c.title, Text::new(12.0, INK));
            if hot {
                if self.hot == Some(Hit::Cross(n)) { g.rect(c.cross, 6.0, Color::hex(0xE0645C)); }
                let (x, y, d) = (c.cross.cx(), c.cross.cy(), 4.0);
                g.line((x - d, y - d), (x + d, y + d), 1.5, INK);
                g.line((x - d, y + d), (x + d, y - d), 1.5, INK);
            }
            if s.thumb.is_none() {
                g.rect(c.view, 6.0, white.a(0.04));
                let side = 48.0f32.min(c.view.h - 12.0);
                if let Some(i) = &self.icon { g.image(i, Rect::new(c.view.cx() - side / 2.0, c.view.cy() - side / 2.0, side, side), 0.0, 1.0); }
            }
        }
        if let Some((r, n)) = self.lay.more {
            let line = if self.arabic { format!("و{n} أخرى") } else { format!("and {n} more") };
            g.text(&line, r, Text::new(12.0, Color::hex(0x98989D)).center());
        }
        g.transform(1.0, 0.0, 0.0, 0.0, 0.0);
    }
    /// Draws it and hands it to Windows.
    fn show(&mut self) {
        if self.gfx.is_none() { let soft = (SOFT * self.scale).round() / self.scale; self.gfx = Gfx::new(self.h, self.lay.w + 2.0 * soft, self.lay.h + 2.0 * soft, self.scale).ok(); }
        let Some(mut g) = self.gfx.take() else { return };
        g.rtl = self.arabic;
        g.begin(); self.draw(&g);
        // refused: made anew the next time
        if g.present().is_ok() { self.gfx = Some(g); }
    }
}

/// Puts a thumbnail into its room. False: Windows will not.
fn lay_in(t: isize, view: Rect, k: f32) -> bool { unsafe {
    let px = |v: f32| (v * k).round() as i32 + (SOFT * k).round() as i32;
    let room = RECT { left: px(view.x), top: px(view.y), right: px(view.right()), bottom: px(view.bottom()) };
    let Ok(size) = DwmQueryThumbnailSourceSize(t) else { return false };
    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE, rcDestination: fitted(room, (size.cx, size.cy)), fVisible: true.into(), ..Default::default() };
    DwmUpdateThumbnailProperties(t, &p).is_ok()
} }

/// The previews of one dock, on the thread that owns its window.
#[derive(Default)]
pub struct Previews { timing: Timing }
impl Previews {
    /// Say at every turn which app with windows the mouse is on, or none (also: a menu is open, an icon is in the hand).
    pub fn over(&mut self, key: Option<&str>) { self.timing.over(key, Instant::now()); }
    /// The app whose panel is open: tell it with `update` when that app's windows change.
    pub fn shown(&self) -> Option<&str> { self.timing.open() }
    pub fn wake(&self) -> Option<Instant> { self.timing.wake() }
    /// Call after the messages were handled. `target` is asked when a panel is due; the result is what was clicked.
    pub fn tick(&mut self, target: impl FnOnce(&str) -> Option<Target>) -> Vec<Did> {
        let now = Instant::now();
        let (inside, did) = with(|p| (p.inside, std::mem::take(&mut p.did))).unwrap_or_default();
        self.timing.inside(inside, now);
        // a window chosen: the panel has done its work
        if did.iter().any(|d| matches!(d, Did::Bring(_))) { self.shut(); return did; }
        match self.timing.fire(now) {
            Some(Step::Close) => destroy(),
            Some(Step::Open(key)) => match target(&key).filter(|t| !t.windows.is_empty()) { Some(t) => if open(t).is_err() { self.shut(); }, None => self.shut() },
            None => {}
        }
        did
    }
    /// The windows of the open app changed; none left closes the panel.
    pub fn update(&mut self, t: Target) {
        if self.timing.open() != Some(&t.key) { return; }
        if t.windows.is_empty() { self.shut(); return; }
        let h = with(|p| { p.theme = t.theme; p.icon = t.icon; p.fill(&t.windows, t.anchor, t.screen); (p.h, p.at) });
        if let Some((h, r)) = h { unsafe { move_to(h, r); } with(Panel::show); }
    }
    /// At once: a click on the dock, its menu, a full screen, or the dock going.
    pub fn shut(&mut self) { self.timing.shut(); destroy(); }
}
impl Drop for Previews { fn drop(&mut self) { destroy(); } }

fn destroy() {
    // taken out first: destroying sends messages back here
    let p = PANEL.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.take()));
    if let Some(Panel { h, shown, .. }) = p { drop(shown); unsafe { let _ = DestroyWindow(h); } }
}
unsafe fn move_to(h: HWND, r: RECT) { unsafe { let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE); } }

/// Opens the panel, or turns the open one to another app.
fn open(t: Target) -> Result<()> { unsafe {
    let h = match with(|p| p.h) {
        Some(h) => h,
        None => {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: inst, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("TuckPreviews"), ..Default::default() });
            // DWM lays the thumbnails over what we draw
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, w!("TuckPreviews"), w!("Tuck previews"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
            PANEL.with(|p| *p.borrow_mut() = Some(Panel { h, shown: vec![], total: 0, lay: layout(0, 1920.0), at: RECT::default(), icon: None, scale: t.scale, arabic: t.arabic, gfx: None, hot: None, press: None, inside: false, did: vec![], theme: t.theme }));
            h
        }
    };
    if let Some(r) = with(|p| { p.theme = t.theme; p.scale = t.scale; p.arabic = t.arabic; p.icon = t.icon; p.fill(&t.windows, t.anchor, t.screen); p.at }) {
        move_to(h, r);
        with(Panel::show);
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    Ok(())
} }

unsafe extern "system" fn heard(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    let at = |p: &Panel| hit(&p.lay, (lp.0 & 0xffff) as i16 as f32 / p.scale - SOFT, (lp.0 >> 16 & 0xffff) as i16 as f32 / p.scale - SOFT);
    let again = || { with(Panel::show); };
    match m {
        WM_MOUSEMOVE => {
            if with(|p| !std::mem::replace(&mut p.inside, true)) == Some(true) {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            if with(|p| { let now = at(p); std::mem::replace(&mut p.hot, now) != now }) == Some(true) { again(); }
        }
        WM_MOUSELEAVE => { with(|p| { p.inside = false; p.hot = None; p.press = None; }); again(); }
        WM_LBUTTONDOWN => { with(|p| p.press = at(p)); again(); }
        WM_LBUTTONUP => {
            with(|p| if let Some(on) = p.press.take() && at(p) == Some(on) {
                let (Hit::Window(n) | Hit::Cross(n)) = on;
                if let Some(s) = p.shown.get(n) { p.did.push(match on { Hit::Window(_) => Did::Bring(s.handle), Hit::Cross(_) => Did::Close(s.handle) }); }
            });
            again();
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // only the dock closes it
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
} }

/// For tests and the demo: the window, how many thumbnails are held, and the middle of a card or its cross in its pixels.
pub fn probe() -> Option<(HWND, usize)> { with(|p| (p.h, p.shown.iter().filter(|s| s.thumb.is_some()).count())) }
pub fn point_of(on: Hit) -> Option<(i32, i32)> { with(|p| { let (Hit::Window(n) | Hit::Cross(n)) = on; let c = p.lay.cards.get(n)?; let r = if matches!(on, Hit::Cross(_)) { c.cross } else { c.view }; Some((((r.cx() + SOFT) * p.scale) as i32, ((r.cy() + SOFT) * p.scale) as i32)) }).flatten() }

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(t: Instant, n: u64) -> Instant { t + Duration::from_millis(n) }
    fn open_on(k: &str, t: Instant) -> Timing { let mut a = Timing::default(); a.over(Some(k), t); assert_eq!(a.fire(ms(t, 400)), Some(Step::Open(k.into()))); a }

    #[test] fn a_rest_opens_a_pass_does_not() {
        let t = Instant::now();
        let mut a = Timing::default();
        a.over(Some("a"), t); assert_eq!(a.wake(), Some(ms(t, 400)));
        assert_eq!(a.fire(ms(t, 399)), None);
        a.over(None, ms(t, 200)); assert_eq!((a.wake(), a.fire(ms(t, 900))), (None, None));
        a.over(Some("a"), t); a.over(Some("a"), ms(t, 300)); assert_eq!(a.wake(), Some(ms(t, 400)), "saying it again changes nothing");
    }
    #[test] fn it_follows_and_stays_and_goes() {
        let t = Instant::now();
        let mut a = open_on("a", t);
        assert_eq!(a.wake(), None, "open and resting costs nothing");
        a.over(Some("b"), ms(t, 1000)); assert_eq!(a.fire(ms(t, 1120)), Some(Step::Open("b".into())));
        // up into the panel, past the gap
        a.over(None, ms(t, 2000)); a.inside(true, ms(t, 2100)); assert_eq!((a.wake(), a.open()), (None, Some("b")));
        a.inside(false, ms(t, 3000)); assert_eq!(a.fire(ms(t, 3300)), Some(Step::Close));
        // over another icon on the way up, then into the panel: it keeps what it shows
        let mut a = open_on("a", t);
        a.over(Some("b"), ms(t, 1000)); a.inside(true, ms(t, 1050)); assert_eq!((a.wake(), a.open()), (None, Some("a")));
    }
    #[test] fn after_a_click_it_stays_shut_until_the_mouse_was_elsewhere() {
        let t = Instant::now();
        let mut a = open_on("a", t);
        a.shut(); assert_eq!((a.open(), a.wake()), (None, None));
        a.over(Some("a"), ms(t, 1000)); assert_eq!(a.wake(), None);
        a.over(None, ms(t, 1100)); a.over(Some("a"), ms(t, 1200)); assert_eq!(a.wake(), Some(ms(t, 1600)));
    }
    #[test] fn inside_the_screen_at_every_scale_and_both_ends() {
        for k in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for wide in [1280, 1366, 1920, 2560] {
                let screen = RECT { left: -wide, top: 0, right: 0, bottom: 1080 };
                for n in 1..=20 {
                    let l = layout(n, wide as f32 / k);
                    assert_eq!(l.cards.len(), n.min(6));
                    assert_eq!(l.more.map(|m| m.1), (n > 6).then(|| n - 6));
                    for c in &l.cards { assert!(c.frame.right() <= l.w && c.frame.bottom() <= l.h && c.cross.y + c.cross.h <= c.view.y && c.title.right() <= c.cross.x, "thumbnails cover what is under them: the cross stays above"); }
                    for x in [-wide, -wide / 2, -1] {
                        let r = place(&l, (x, 900), screen, k);
                        assert!(r.left >= screen.left && r.right <= screen.right && r.top >= screen.top && r.bottom == 900, "scale {k}, {wide} wide, {n}: {r:?}");
                    }
                }
            }
        }
        let l = layout(2, 1920.0);
        assert_eq!(place(&l, (960, 900), RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, 1.0).left, 960 - l.w as i32 / 2);
    }
    #[test] fn a_picture_keeps_its_shape() {
        let room = RECT { left: 10, top: 20, right: 210, bottom: 140 };
        let at = |w, h| { let r = fitted(room, (w, h)); (r.left, r.top, r.right, r.bottom) };
        assert_eq!(at(1920, 1080), (10, 23, 210, 136));
        assert_eq!(at(600, 1200), (80, 20, 140, 140));
        assert_eq!(at(100, 50), (60, 55, 160, 105), "never enlarged");
    }
    #[test] fn the_cross_before_the_card() {
        let l = layout(3, 1920.0);
        for (n, c) in l.cards.iter().enumerate() { assert_eq!((hit(&l, c.cross.cx(), c.cross.cy()), hit(&l, c.view.cx(), c.view.cy())), (Some(Hit::Cross(n)), Some(Hit::Window(n)))); }
        assert_eq!(hit(&l, 1.0, 1.0), None);
    }
}
