//! Widgets for the pages. A page is written once, left to right, in plain rectangles; in Arabic the kit mirrors
//! everything inside `area`, both what is drawn and what is clicked. A page is drawn again after every input, and the
//! widgets answer right there: `if ui.button(..) { .. }`.
use super::{gfx::*, lang};
use crate::bus::Image;
use std::{collections::HashMap, time::{Duration, Instant}};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Tuck Island's own colours (its stylesheet).
pub mod color {
    use super::Color;
    pub const BLACK: Color = Color::hex(0x000000);
    pub const TEXT: Color = Color::hex(0xF5F5F7);
    pub const SOFT: Color = Color::hex(0x98989D);
    /// Things that cannot be used, days of another month, resting dots.
    pub const FAINT: Color = Color::hex(0x3A3D42);
    pub const TILE: Color = Color::hex(0x141517);
    pub const TILE_HOT: Color = Color::hex(0x1D1F23);
    pub const LINE: Color = Color::hex(0x26292E);
    pub const ACCENT: Color = Color::hex(0x51A2DA);
    pub const ACCENT_HOT: Color = Color::hex(0x71B6E4);
    pub const ON_ACCENT: Color = Color::hex(0x0B0C0D);
    pub const GOOD: Color = Color::hex(0x57B87A);
    pub const WARN: Color = Color::hex(0xD9A35B);
    pub const BAD: Color = Color::hex(0xE0645C);
}
use color::*;

pub const TITLE: Text = Text::new(15.0, TEXT).bold();
pub const BODY: Text = Text::new(13.0, TEXT);
pub const SMALL: Text = Text::new(12.0, SOFT);

/// A widget's name: unique on its page. `id("mixer", i)`.
pub type Id = u64;
pub fn id(name: &str, n: usize) -> Id { name.bytes().fold(0xcbf29ce484222325u64 ^ (n as u64).wrapping_mul(0x9E3779B97F4A7C15), |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

/// What the kit remembers between frames.
#[derive(Default)]
pub struct Memory {
    /** see `Ui::spot` */ pub spots: Vec<(Id, Rect)>,
    pub mouse: Option<(f32, f32)>, pub down: bool, pressed: Option<(f32, f32)>, released: Option<(f32, f32)>, wheel: f32,
    active: Option<Id>, pub focus: Option<Id>, keys: Vec<Key>, scroll: HashMap<Id, f32>, caret_from: Option<Instant>, wake: Option<Instant>, again: bool, /** the field with the keyboard was drawn in this frame */ held: bool, /** the focus at the end of the last frame */ focused: Option<Id>, /** Escape ended the typing: drop it */ pub escaped: bool,
    /** the icon under a resting mouse, and since when */ rest: Option<(Id, Instant)>, tip: Option<(Rect, String)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Key { Vk(u16), Char(char) }

impl Memory {
    pub fn input(&mut self, i: super::window::Input, x: f32, y: f32) {
        use super::window::Input::*;
        match i {
            Move => self.mouse = Some((x, y)),
            Leave => { self.mouse = None; self.down = false; self.active = None; }
            Down => { self.mouse = Some((x, y)); self.down = true; self.pressed = Some((x, y)); }
            Up => { self.mouse = Some((x, y)); self.down = false; self.released = Some((x, y)); }
            Wheel(d) => self.wheel += d,
            Key(k) => self.keys.push(self::Key::Vk(k)),
            Char(c) => self.keys.push(self::Key::Char(c)),
            Right => {}
        }
    }
    /// The page changed or the island folded.
    pub fn forget(&mut self) { let (m, s) = (self.mouse, std::mem::take(&mut self.scroll)); *self = Self { mouse: m, scroll: s, ..Default::default() }; }
    /// The places of the lists, for a page drawn beside the one in use; and back.
    pub fn lend_scroll(&mut self, to: &mut Self) { to.scroll = std::mem::take(&mut self.scroll); }
    pub fn wake(&self) -> Option<Instant> { self.wake }
    /// After the page was drawn: a click that no widget took.
    pub fn spare_click(&self) -> bool { self.released.is_some() && self.active.is_none() }
    /// Takes a key press a field would not use (arrows). True if it was pressed.
    pub fn take_key(&mut self, vk: u16) -> bool { let n = self.keys.len(); self.keys.retain(|k| *k != Key::Vk(vk)); n != self.keys.len() }
    /// Clears what was for one frame only. True: draw once more (an input changed something already drawn).
    pub fn end(&mut self) -> bool {
        let used = self.pressed.take().is_some() | self.released.take().is_some() | !self.keys.is_empty() | (self.wheel != 0.0);
        self.keys.clear(); self.wheel = 0.0; self.escaped = false;
        // The page put something else in the field's place. A field just asked for is drawn only in the next frame.
        if std::mem::take(&mut self.held) || self.focus != self.focused { self.focused = self.focus; } else { self.focus = None; self.focused = None; }
        if !self.down { self.active = None; }
        used | std::mem::take(&mut self.again)
    }
}

pub struct Ui<'a> { pub g: &'a Gfx, pub m: &'a mut Memory, /** what is mirrored in Arabic */ pub area: Rect, pub arabic: bool, clip: Option<Rect> }

impl<'a> Ui<'a> {
    pub fn new(g: &'a Gfx, m: &'a mut Memory, area: Rect, arabic: bool) -> Self { m.wake = None; Self { g, m, area, arabic, clip: None } }
    /// The text in the user's language. Every word a person can read goes through here.
    pub fn t<'t>(&self, english: &'t str) -> &'t str { if self.arabic { lang::arabic(english).unwrap_or(english) } else { english } }
    fn at(&self, r: Rect) -> Rect { if self.arabic { Rect { x: self.area.x + self.area.right() - r.right(), ..r } } else { r } }
    fn inside(&self, r: Rect, p: Option<(f32, f32)>) -> bool { let r = self.at(r); p.is_some_and(|(x, y)| r.contains(x, y) && self.clip.is_none_or(|c| c.contains(x, y))) }
    pub fn hot(&self, r: Rect) -> bool { self.inside(r, self.m.mouse) }
    /// Draw again no later than this.
    pub fn wake_in(&mut self, d: Duration) { let t = Instant::now() + d; self.m.wake = Some(self.m.wake.map_or(t, |w| w.min(t))); }
    pub fn again(&mut self) { self.m.again = true; }

    /// Where a rectangle of the page really lies, for what draws by itself.
    pub fn place(&self, r: Rect) -> Rect { self.at(r) }

    // ---- plain drawing
    pub fn rect(&self, r: Rect, radius: f32, c: Color) { self.g.rect(self.at(r), radius, self.skin(c)); }
    pub fn text(&self, s: &str, r: Rect, t: Text) { self.g.text(s, self.at(r), Text { color: self.skin(t.color), ..t }); }
    /// On the notch, whose ground has a colour: the greys become white one can see through, and white says what is chosen.
    fn skin(&self, c: Color) -> Color {
        if !self.g.tinted.get() { return c; }
        let is = |k: Color| (c.0, c.1, c.2) == (k.0, k.1, k.2);
        let white = |a: f32| Color::hex(0xFFFFFF).a(a * c.3);
        if is(TILE) { white(0.08) } else if is(TILE_HOT) { white(0.14) } else if is(LINE) { white(0.17) } else if is(FAINT) { white(0.30) } else if is(SOFT) { white(0.64) } else if is(ACCENT) || is(ACCENT_HOT) { TEXT.a(c.3) } else { c }
    }
    /// A time in dots.
    pub fn dots(&self, s: &str, r: Rect, c: Color) { super::notch::dots(self.g, s, self.at(r), self.skin(c)); }
    /// A circle's edge.
    pub fn hoop(&self, r: Rect, width: f32, c: Color) { self.g.outline(self.at(r), r.w / 2.0, width, self.skin(c)); }
    /// Translates, then draws.
    pub fn label(&self, english: &str, r: Rect, t: Text) { self.text(self.t(english), r, t); }
    pub fn icon(&self, glyph: char, r: Rect, size: f32, c: Color) { self.g.icon(glyph, self.at(r), size, self.skin(c)); }
    pub fn image(&self, i: &Image, r: Rect, radius: f32) { self.g.image(i, self.at(r), radius, 1.0); }
    pub fn ring(&self, r: Rect, width: f32, t: f32, c: Color) { let r = self.at(r); self.g.ring(r.cx(), r.cy(), r.w / 2.0 - width / 2.0, width, t, self.skin(c)); }
    pub fn circle(&self, r: Rect, c: Color) { let r = self.at(r); self.g.circle(r.cx(), r.cy(), r.w / 2.0, self.skin(c)); }
    pub fn line(&self, x: f32, y: f32, w: f32) { self.rect(Rect::new(x, y, w, 1.0), 0.0, LINE); }

    /// For the live test: where the things to press are.
    fn spot(&mut self, i: Id, r: Rect) {
        if super::window::testing().is_none() { return; }
        let r = self.at(r);
        if self.clip.is_none_or(|c| c.contains(r.cx(), r.cy())) { self.m.spots.push((i, r)); }
    }

    // ---- things to press
    /// Pressed and let go on the rectangle.
    pub fn click(&mut self, i: Id, r: Rect) -> bool {
        self.spot(i, r);
        if self.inside(r, self.m.pressed) { self.m.active = Some(i); }
        self.m.active == Some(i) && self.inside(r, self.m.released)
    }
    fn held(&self, i: Id) -> bool { self.m.active == Some(i) && self.m.down }
    /// Held down, a button gives way a little. Draw it between this and `let_go`.
    pub fn press(&self, i: Id, r: Rect) -> Option<super::gfx::Turn> { let r = self.at(r); self.held(i).then(|| self.g.moved(0.97, r.cx(), r.cy(), 0.0, 0.0)) }
    pub fn let_go(&self, was: Option<super::gfx::Turn>) { if let Some(w) = was { self.g.back(w); } }
    pub fn button(&mut self, i: Id, r: Rect, english: &str, strong: bool) -> bool {
        let hit = self.click(i, r);
        let was = self.press(i, r);
        let c = match (strong, self.held(i), self.hot(r)) { (true, true, _) => ACCENT, (true, _, true) => ACCENT_HOT, (true, ..) => ACCENT, (_, true, _) => LINE, (_, _, true) => TILE_HOT, _ => TILE };
        self.rect(r, 8.0, c);
        self.label(english, Rect::new(r.x + 4.0, r.y, r.w - 8.0, r.h), Text { color: if strong { ON_ACCENT } else { TEXT }, ..BODY.bold().center() });
        self.let_go(was);
        hit
    }
    /// The name of a bare icon, shown under it when the mouse rests there. Call it beside the icon.
    pub fn tip(&mut self, i: Id, r: Rect, english: &str) {
        if !self.hot(r) || self.m.down { if self.m.rest.is_some_and(|t| t.0 == i) { self.m.rest = None; } return; }
        let since = match self.m.rest { Some((j, t)) if j == i => t, _ => { let t = Instant::now(); self.m.rest = Some((i, t)); t } };
        let left = Duration::from_millis(450).saturating_sub(since.elapsed());
        if left.is_zero() { self.m.tip = Some((self.at(r), self.t(english).to_string())); } else { self.wake_in(left + Duration::from_millis(5)); }
    }
    /// Once, after the page: draws the tip over it.
    pub fn finish(&mut self) {
        let Some((r, s)) = self.m.tip.take() else { return };
        let w = self.g.measure(&s, SMALL) + 18.0;
        let x = (r.cx() - w / 2.0).clamp(self.area.x, (self.area.right() - w).max(self.area.x));
        let b = Rect::new(x, r.bottom() + 4.0, w, 24.0);
        self.g.rect(b, 6.0, LINE);
        self.g.text(&s, b, Text { color: TEXT, ..SMALL.center() });
    }
    pub fn icon_button(&mut self, i: Id, r: Rect, glyph: char, size: f32) -> bool {
        let hit = self.click(i, r);
        let was = self.press(i, r);
        if self.held(i) || self.hot(r) { self.rect(r, 8.0, if self.held(i) { LINE } else { TILE_HOT }); }
        self.icon(glyph, r, size, TEXT);
        self.let_go(was);
        hit
    }
    /// A control-centre tile: icon over a name and its state.
    pub fn tile(&mut self, i: Id, r: Rect, glyph: char, english: &str, state: &str, on: bool) -> bool {
        let hit = self.click(i, r);
        let was = self.press(i, r);
        let base = if on { ACCENT } else { TILE };
        self.rect(r, 12.0, if self.hot(r) { if on { ACCENT_HOT } else if self.held(i) { LINE } else { TILE_HOT } } else { base });
        let ink = if on { ON_ACCENT } else { TEXT };
        self.icon(glyph, Rect::new(r.x, r.y + 8.0, r.w, 20.0), 17.0, ink);
        self.label(english, Rect::new(r.x + 4.0, r.y + 29.0, r.w - 8.0, 18.0), Text { color: ink, ..BODY.bold().center() });
        self.label(state, Rect::new(r.x + 4.0, r.y + 46.0, r.w - 8.0, 16.0), Text { color: if on { ink } else { SOFT }, ..SMALL.center() });
        self.let_go(was);
        hit
    }
    /// 0..1. Gives the new value while dragged or on a wheel turn over it.
    pub fn slider(&mut self, i: Id, r: Rect, value: f32) -> Option<f32> {
        self.spot(i, r);
        if self.inside(r, self.m.pressed) { self.m.active = Some(i); }
        let mut new = None;
        if self.held(i) || self.m.active == Some(i) && self.m.released.is_some() {
            if let Some((x, _)) = self.m.mouse { let a = self.at(r); let t = ((x - a.x) / a.w).clamp(0.0, 1.0); new = Some(if self.arabic { 1.0 - t } else { t }); }
        } else if self.hot(r) && self.m.wheel != 0.0 { new = Some((value + std::mem::take(&mut self.m.wheel) * 0.04).clamp(0.0, 1.0)); }
        let v = new.unwrap_or(value).clamp(0.0, 1.0);
        let thick = 4.0;
        let bar = Rect::new(r.x, r.cy() - thick / 2.0, r.w, thick);
        self.rect(bar, 2.0, LINE);
        if v > 0.0 { self.rect(Rect { w: (bar.w * v).max(thick), ..bar }, 2.0, ACCENT); }
        if self.held(i) || self.hot(r) { self.circle(Rect::new(r.x + r.w * v - 6.0, r.cy() - 6.0, 12.0, 12.0), TEXT); }
        new.filter(|n| (n - value).abs() > 0.001)
    }
    pub fn toggle(&mut self, i: Id, r: Rect, on: bool) -> bool {
        let b = Rect::new(r.right() - 38.0, r.cy() - 11.0, 38.0, 22.0);
        let hit = self.click(i, r);
        self.rect(b, 11.0, if on { ACCENT } else { LINE });
        self.circle(Rect::new(if on { b.right() - 19.0 } else { b.x + 3.0 }, b.y + 3.0, 16.0, 16.0), if on { ON_ACCENT } else { TEXT });
        hit
    }
    /// One of a few. Gives the one picked.
    pub fn choice(&mut self, i: Id, r: Rect, options: &[&str], chosen: usize) -> Option<usize> {
        self.rect(r, 12.0, TILE);
        let w = r.w / options.len() as f32;
        let mut new = None;
        for (n, o) in options.iter().enumerate() {
            let c = Rect::new(r.x + w * n as f32, r.y, w, r.h);
            if self.click(i.wrapping_add(n as u64 + 1), c) && n != chosen { new = Some(n); }
            if n == chosen { self.rect(c.inset(4.0), 8.0, LINE); } else if self.hot(c) { self.rect(c.inset(4.0), 8.0, TILE_HOT); }
            self.label(o, c.inset(4.0), Text { color: if n == chosen { TEXT } else { SOFT }, ..BODY.bold().center() });
        }
        new
    }
    /// One line of typing. True on Enter. Clicking it takes the keyboard (only then does the island take focus).
    pub fn field(&mut self, i: Id, r: Rect, value: &mut String, hint: &str) -> bool {
        self.spot(i, r);
        if self.inside(r, self.m.pressed) { self.m.focus = Some(i); self.m.caret_from = Some(Instant::now()); }
        else if self.m.pressed.is_some() && self.m.focus == Some(i) { self.m.focus = None; }
        let has = self.m.focus == Some(i);
        self.m.held |= has;
        let mut enter = false;
        if has {
            for k in std::mem::take(&mut self.m.keys) {
                self.m.caret_from = Some(Instant::now());
                match k {
                    Key::Char('\r') => enter = true,
                    Key::Char('\u{8}') => { value.pop(); }
                    Key::Char('\u{7f}') => { let t = value.trim_end().rfind(' ').map_or(0, |p| p + 1); value.truncate(t); }   // Ctrl+Backspace
                    Key::Char('\u{16}') => { if let Some(t) = super::window::paste() { value.extend(t.split(['\r', '\n', '\t']).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control())); } }
                    Key::Char(c) if !c.is_control() && value.chars().count() < 2000 => value.push(c),
                    Key::Vk(k) if k == VK_ESCAPE.0 => { self.m.focus = None; self.m.escaped = true; }
                    _ => {}
                }
            }
        }
        self.rect(r, 8.0, TILE);
        if has { self.g.outline(self.at(r), 8.0, 1.0, self.skin(ACCENT)); }
        let inner = Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h);
        if value.is_empty() { self.label(hint, if has { Rect { x: inner.x + 5.0, ..inner } } else { inner }, Text { color: SOFT, ..BODY }); }
        // the end of a long line stays in sight
        let w = self.g.measure(value, BODY);
        let shown = if w > inner.w - 4.0 { let n = value.chars().count(); let keep = (n as f32 * (inner.w - 8.0) / w) as usize; value.chars().skip(n - keep).collect() } else { value.clone() };
        self.text(&shown, inner, BODY);
        if has {
            let lit = self.m.caret_from.map_or(0, |t| t.elapsed().as_millis()) / 530 % 2 == 0;
            // text that runs against the island's direction ends where the line starts
            let end = if runs_left(&shown, self.arabic) == self.arabic { self.g.measure(&shown, BODY) + 1.0 } else { -2.0 };
            if lit { self.rect(Rect::new(inner.x + end, r.cy() - 8.0, 1.5, 16.0), 0.0, ACCENT); }
            self.wake_in(Duration::from_millis(530));
        }
        enter
    }
    /// A list taller than its place. `draw` gets the y its content starts at. `height`: the whole content.
    pub fn scroll(&mut self, i: Id, r: Rect, height: f32, draw: impl FnOnce(&mut Self, f32)) {
        let most = (height - r.h).max(0.0);
        let mut at = self.m.scroll.get(&i).copied().unwrap_or(0.0);
        if most > 0.0 && self.hot(r) && self.m.wheel != 0.0 { at -= std::mem::take(&mut self.m.wheel) * 48.0; }
        at = at.clamp(0.0, most);
        self.m.scroll.insert(i, at);
        let before = self.clip.replace(self.at(r));
        self.g.clip(self.at(r), 0.0, 1.0);
        draw(self, r.y - at);
        self.g.unclip();
        self.clip = before;
        if most > 0.0 { let h = (r.h * r.h / height).max(24.0); self.rect(Rect::new(r.right() - 3.0, r.y + (r.h - h) * at / most, 3.0, h), 1.5, LINE); }
    }
    /// The wheel, if no list or slider used it.
    pub fn wheel_left(&mut self) -> f32 { std::mem::take(&mut self.m.wheel) }
    /// For a page with nothing in it: what will be here and what to do.
    pub fn empty(&self, r: Rect, english: &str) { self.label(english, Rect::new(r.x + 30.0, r.cy() - 20.0, r.w - 60.0, 40.0), Text { color: SOFT, ..BODY.center().lines(2) }); }
}

/// 1:05 or 1:02:05.
pub fn clock(seconds: f64) -> String { let s = seconds.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn times() { assert_eq!(("0:00", "1:05", "1:02:05"), (&*clock(-3.0), &*clock(65.9), &*clock(3725.0))); }
    #[test] fn a_field_asked_for_gets_its_frame() {
        let mut m = Memory { focus: Some(7), ..Default::default() };
        m.end(); assert_eq!(Some(7), m.focus);   // asked for: drawn next time
        m.held = true; m.end(); assert_eq!(Some(7), m.focus);
        m.end(); assert_eq!(None, m.focus);      // gone from the page
    }
    #[test] fn names_differ() { assert!(id("a", 0) != id("a", 1) && id("a", 0) != id("b", 0)); }
}
