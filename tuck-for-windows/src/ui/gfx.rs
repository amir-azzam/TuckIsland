//! Drawing: into plain memory, handed to Windows as a see-through window. Everything is in DIPs. Shapes are ours (with
//! tiny-skia), letters are Windows' own (DirectWrite), so every script and emoji looks as it does elsewhere. Direct2D did
//! this before: it kept 35 MB and copied the whole canvas for every picture. When `present` fails the window builds a
//! new `Gfx`.
use crate::bus::Image;
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc, sync::{Arc, Mutex}};
use tiny_skia::{FillRule, FilterQuality, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Shader, SpreadMode, Stroke, Transform};
use windows::{core::*, Win32::{Foundation::*, Graphics::{DirectWrite::*, Gdi::*}, UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindowIndirect, UPDATELAYEREDWINDOWINFO}}};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn inset(&self, d: f32) -> Self { Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d) }
    /// The smallest rectangle with both in it; an empty one does not count.
    pub fn around(&self, o: Self) -> Self {
        if self.w <= 0.0 { return o; }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool { x >= self.x && x < self.right() && y >= self.y && y < self.bottom() }
}

/// Is the point inside a rounded rectangle?
pub fn in_rounded(r: Rect, radius: f32, x: f32, y: f32) -> bool {
    if !r.contains(x, y) { return false; }
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0);
    let dx = (r.x + rad - x).max(x - (r.right() - rad)).max(0.0);
    let dy = (r.y + rad - y).max(y - (r.bottom() - rad)).max(0.0);
    dx * dx + dy * dy <= rad * rad
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);
impl Color {
    pub const fn hex(v: u32) -> Self { Self((v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0) }
    pub const fn a(self, a: f32) -> Self { Self(self.0, self.1, self.2, self.3 * a) }
    pub fn mix(self, o: Self, t: f32) -> Self { let f = |a: f32, b: f32| a + (b - a) * t; Self(f(self.0, o.0), f(self.1, o.1), f(self.2, o.2), f(self.3, o.3)) }
    /// The canvas has Windows' order, blue first: red and blue change places here, once, instead of in every picture.
    fn swapped(self) -> tiny_skia::Color { let c = |v: f32| v.clamp(0.0, 1.0); tiny_skia::Color::from_rgba(c(self.2), c(self.1), c(self.0), c(self.3)).unwrap_or(tiny_skia::Color::TRANSPARENT) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align { Start, Center, End }
#[derive(Clone, Copy, Debug)]
pub struct Text { pub size: f32, pub weight: i32, pub color: Color, pub align: Align, pub lines: u32, pub icons: bool }
impl Text {
    pub const fn new(size: f32, color: Color) -> Self { Self { size, weight: 400, color, align: Align::Start, lines: 1, icons: false } }
    pub const fn bold(mut self) -> Self { self.weight = 600; self }
    /// Between plain and bold: figures, buttons.
    pub const fn medium(mut self) -> Self { self.weight = 500; self }
    pub const fn center(mut self) -> Self { self.align = Align::Center; self }
    pub const fn end(mut self) -> Self { self.align = Align::End; self }
    pub const fn lines(mut self, n: u32) -> Self { self.lines = n; self }
}

/// Which way a text runs, by its first letter: an English message in the Arabic island still reads left to right.
pub fn runs_left(s: &str, otherwise: bool) -> bool {
    s.chars().find_map(|c| match c as u32 { 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x202B | 0x2067 => Some(true), _ if c.is_alphabetic() || matches!(c as u32, 0x202A | 0x2066) => Some(false), _ => None }).unwrap_or(otherwise)
}

/// Inter, carried inside the program, and what Windows has for the letters it lacks. Made once for a thread, and given back
/// with the last canvas there that writes.
struct Fonts { write: IDWriteFactory5, loader: IDWriteInMemoryFontFileLoader, inter: IDWriteFontCollection1, rest: IDWriteFontFallback, /** figures of one width */ tabular: IDWriteTypography }
impl Fonts {
    fn get() -> Result<std::rc::Rc<Self>> {
        thread_local! { static ONE: RefCell<std::rc::Weak<Fonts>> = const { RefCell::new(std::rc::Weak::new()) }; }
        ONE.with_borrow_mut(|o| if let Some(f) = o.upgrade() { Ok(f) } else { let f = Rc::new(Self::load()?); *o = Rc::downgrade(&f); Ok(f) })
    }
    fn load() -> Result<Self> { unsafe {
        let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
        let loader = write.CreateInMemoryFontFileLoader()?;
        write.RegisterFontFileLoader(&loader)?;
        let set = write.CreateFontSetBuilder()?;
        for f in [&include_bytes!("../../assets/fonts/inter-regular.ttf")[..], include_bytes!("../../assets/fonts/inter-medium.ttf"), include_bytes!("../../assets/fonts/inter-semibold.ttf")] {
            set.AddFontFile(&loader.CreateInMemoryFontFileReference(&write, f.as_ptr() as _, f.len() as u32, None)?)?;
        }
        let inter = write.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
        let maps = write.CreateFontFallbackBuilder()?;
        let range = |a, b| DWRITE_UNICODE_RANGE { first: a, last: b };
        let to = |ranges: &[DWRITE_UNICODE_RANGE], name: PCWSTR| maps.AddMapping(ranges, &[name.as_ptr()], None, None, None, 1.0);
        to(&[range(0x590, 0x8FF), range(0xFB1D, 0xFDFF), range(0xFE70, 0xFEFF)], w!("Segoe UI"))?;
        to(&[range(0x100, 0x58F), range(0x1E00, 0x1FFF), range(0x2000, 0x218F)], w!("Segoe UI Variable Text"))?;
        maps.AddMappings(&write.GetSystemFontFallback()?)?;
        let tabular = write.CreateTypography()?;
        tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
        Ok(Self { inter, rest: maps.CreateFontFallback()?, tabular, loader, write })
    } }
}
// the factory and the loader hold each other: without this neither is ever given back
impl Drop for Fonts { fn drop(&mut self) { unsafe { let _ = self.write.UnregisterFontFileLoader(&self.loader); } } }
/// A clock, a time left, a percentage: its figures must not move as they change.
fn figures(s: &str) -> bool { s.chars().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || " :.,-+%/\u{2212}".contains(c)) }

type FormatKey = (u32, i32, Align, bool, bool, bool);

/// Waits for the screen's next picture on a thread of its own. Windows sometimes takes seconds over that (a screen that
/// wakes, a graphics driver starting anew), and the island must go on hearing its user meanwhile.
struct Beat(std::sync::mpsc::SyncSender<()>, std::sync::mpsc::Receiver<()>);
impl Beat {
    fn new() -> Option<Self> {
        let (ask, asked) = std::sync::mpsc::sync_channel::<()>(1); let (done, over) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new().name("tuck-beat".into()).spawn(move || { super::window::draws(); while asked.recv().is_ok() {
            // refused: no composition right now. Without a pause we would draw as fast as we can
            if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() { std::thread::sleep(std::time::Duration::from_millis(16)); }
            let _ = done.try_send(());
        } }).ok()?;
        Some(Self(ask, over))
    }
    fn wait(&self) { let _ = self.1.try_recv(); let _ = self.0.try_send(()); let _ = self.1.recv_timeout(std::time::Duration::from_millis(50)); }
}

/// The memory Windows takes the island from.
struct Paper { waited: Cell<f64>, hwnd: Option<HWND>, beat: Option<Beat>, dc: HDC, map: HBITMAP, was: HGDIOBJ, bits: *mut u8, w: i32, h: i32 }
impl Paper {
    fn new(hwnd: Option<HWND>, w: i32, h: i32) -> Result<Self> { unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() { return Err(Error::from_thread()); }
        let look = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let map = CreateDIBSection(Some(dc), &look, DIB_RGB_COLORS, &mut bits, None, 0).inspect_err(|_| { let _ = DeleteDC(dc); })?;
        let was = SelectObject(dc, map.into());
        Ok(Self { hwnd, beat: hwnd.and_then(|_| Beat::new()), waited: Cell::new(0.0), dc, map, was, bits: bits as _, w, h })
    } }
    /// The picture goes to its place at `x`, `y`, which it must fit.
    fn put(&self, p: &Pixmap, x: i32, y: i32) {
        let row = p.width() as usize * 4;
        assert!(x >= 0 && y >= 0 && x + p.width() as i32 <= self.w && y + p.height() as i32 <= self.h);
        unsafe { let _ = GdiFlush(); }
        for (n, line) in p.data().chunks_exact(row).enumerate() {
            unsafe { std::ptr::copy_nonoverlapping(line.as_ptr(), self.bits.add(((y as usize + n) * self.w as usize + x as usize) * 4), row); }
        }
    }
    /// Only the pixels in `changed` are new.
    fn show(&self, changed: RECT) -> Result<()> { unsafe {
        let Some(h) = self.hwnd else { return Ok(()) };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (size, from) = (SIZE { cx: self.w, cy: self.h }, POINT::default());
        let i = UPDATELAYEREDWINDOWINFO { cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, psize: &size, hdcSrc: self.dc, pptSrc: &from, pblend: &blend, dwFlags: ULW_ALPHA, prcDirty: &changed, ..Default::default() };
        UpdateLayeredWindowIndirect(h, &i).ok()?;
        super::window::step("hand over");
        // one frame for each picture of the screen
        if let Some(b) = &self.beat { let t = std::time::Instant::now(); b.wait(); self.waited.set(t.elapsed().as_secs_f64() * 1e3); }
        super::window::step("screen");
        Ok(())
    } }
}
impl Drop for Paper { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.was); let _ = DeleteObject(self.map.into()); let _ = DeleteDC(self.dc); } } }

// ---------------------------------------------------------------- the canvas

/// Left, top, right, bottom, in the canvas's pixels.
type Edges = [f32; 4];
fn holds(a: &Edges, b: &Edges) -> bool { a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3] }
fn meet(a: &Edges, b: &Edges) -> Edges { [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])] }
fn edges(r: tiny_skia::Rect, t: Transform) -> Edges { r.transform(t).map_or([0.0; 4], |r| [r.left(), r.top(), r.right(), r.bottom()]) }

/// A shape nothing is drawn outside of. Most of what is drawn lies well inside (`inner`) and needs no `mask`; that is made
/// for the first thing that does. `under`: this level is drawn apart, then laid over what was there, at that opacity.
struct Clip { rect: Edges, /** of its own shape, whatever is around it */ own: Edges, inner: Edges, path: Path, rule: FillRule, turn: Transform, mask: Option<Rc<Mask>>, under: Option<(Pixmap, f32)> }

/// The part of the window being drawn. `at`: its corner there, in pixels. `turn`: from what the callers say to its pixels.
struct Canvas { sheet: Pixmap, at: (i32, i32), turn: Transform, clips: Vec<Clip>, /** clean, for the next fade */ spare: Vec<Pixmap> }
impl Canvas {
    fn new(r: RECT, scale: f32) -> Option<Self> {
        let sheet = Pixmap::new((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)?;
        Some(Self { sheet, at: (r.left, r.top), turn: Transform::from_row(scale, 0.0, 0.0, scale, -r.left as f32, -r.top as f32), clips: vec![], spare: vec![] })
    }
    fn whole(&self) -> Edges { [0.0, 0.0, self.sheet.width() as f32, self.sheet.height() as f32] }
    fn rect(&self) -> Edges { self.clips.last().map_or_else(|| self.whole(), |c| c.rect) }
    fn mask_of(&mut self, n: usize) -> Option<Rc<Mask>> {
        if let Some(m) = &self.clips[n].mask { return Some(m.clone()); }
        let outer = if n > 0 && !holds(&self.clips[n - 1].inner, &self.clips[n].own) { Some(self.mask_of(n - 1)?) } else { None };
        let c = &self.clips[n];
        let m = match outer {
            Some(o) => { let mut m = (*o).clone(); m.intersect_path(&c.path, c.rule, true, c.turn); m }
            None => { let mut m = Mask::new(self.sheet.width(), self.sheet.height())?; m.fill_path(&c.path, c.rule, true, c.turn); m }
        };
        let m = Rc::new(m);
        self.clips[n].mask = Some(m.clone());
        Some(m)
    }
    /// Nothing drawn there would be seen.
    fn hides(&self, b: &Edges) -> bool { if !b.iter().all(|v| v.abs() < 1e6) { return true; } let m = meet(b, &meet(&self.rect(), &self.whole())); m[0] >= m[2] || m[1] >= m[3] }
    /// `None`: all of it lies outside. Else the mask it needs, if any.
    fn may(&mut self, b: &Edges) -> Option<Option<Rc<Mask>>> {
        if self.hides(b) { return None; }
        let m = meet(b, &meet(&self.rect(), &self.whole()));
        match self.clips.last() { Some(c) if !holds(&c.inner, &m) || !holds(&c.rect, b) => self.mask_of(self.clips.len() - 1).map(Some), _ => Some(None) }
    }
    fn fill(&mut self, p: &Path, rule: FillRule, c: Color, turn: Transform) {
        let b = edges(p.bounds(), turn);
        if self.hides(&b) { return; }
        if rule == FillRule::Winding && let Some(s) = cover(p, turn, b) { return self.stamp(&s, 0, 0, c, None); }
        let Some(mask) = self.may(&b) else { return };
        let paint = Paint { shader: Shader::SolidColor(c.swapped()), ..Default::default() };
        self.sheet.fill_path(p, &paint, rule, turn, mask.as_deref());
    }
    fn stroke(&mut self, p: &Path, c: Color, s: &Stroke) {
        let (b, more) = (edges(p.bounds(), self.turn), s.width * self.turn.get_scale().0.max(self.turn.get_scale().1) + 1.0);
        let b = [b[0] - more, b[1] - more, b[2] + more, b[3] + more];
        if self.may(&b).is_none() { return; }
        if let Some(line) = p.stroke(s, self.turn.get_scale().0) {
            let t = self.turn;
            if let Some(s) = cover(&line, t, edges(line.bounds(), t)) { return self.stamp(&s, 0, 0, c, None); }
        }
        let Some(mask) = self.may(&b) else { return };
        let paint = Paint { shader: Shader::SolidColor(c.swapped()), ..Default::default() };
        self.sheet.stroke_path(p, &paint, s, self.turn, mask.as_deref());
    }
    fn push(&mut self, path: Path, rule: FillRule, rounds: f32, opacity: f32) {
        let own = edges(path.bounds(), self.turn);
        let rect = meet(&own, &self.rect());
        let d = rounds * self.turn.sx.abs() * 0.3;
        let mut inner = [own[0] + d, own[1] + d, own[2] - d, own[3] - d];
        if let Some(c) = self.clips.last() { inner = meet(&inner, &c.inner); }
        let under = (opacity < 0.995).then(|| self.spare.pop().or_else(|| Pixmap::new(self.sheet.width(), self.sheet.height()))).flatten().map(|new| (std::mem::replace(&mut self.sheet, new), opacity));
        self.clips.push(Clip { rect, own, inner, path, rule, turn: self.turn, mask: None, under });
    }
    fn pop(&mut self) {
        if let Some(Clip { under: Some((under, opacity)), rect, .. }) = self.clips.pop() {
            let mut level = std::mem::replace(&mut self.sheet, under);
            // nothing was drawn outside the clip; what is taken over is wiped, so the paper is clean for the next one
            let r = meet(&rect, &self.whole());
            let (w, o) = (self.sheet.width() as usize * 4, (opacity.clamp(0.0, 1.0) * 256.0 + 0.5) as u32);
            let (x0, y0, x1, y1) = (r[0].floor() as usize, r[1].floor() as usize, r[2].ceil() as usize, r[3].ceil() as usize);
            if x1 > x0 { for y in y0..y1 {
                let (from, to) = (&mut level.data_mut()[y * w + x0 * 4..y * w + x1 * 4], &mut self.sheet.data_mut()[y * w + x0 * 4..y * w + x1 * 4]);
                for (f, t) in from.chunks_exact_mut(4).zip(to.chunks_exact_mut(4)) {
                    if f[3] == 0 { continue; }
                    let keep = 255 - (f[3] as u32 * o >> 8);
                    for n in 0..4 { t[n] = ((f[n] as u32 * o >> 8) + (t[n] as u32 * keep + 127) / 255).min(255) as u8; }
                    f.fill(0);
                }
            } }
            self.spare.push(level);
        }
    }
    /// Lays colour down through a stencil, whose corner goes to the pixel `x`, `y`; nothing outside `within`.
    fn stamp(&mut self, s: &Stencil, x: i32, y: i32, c: Color, within: Option<Edges>) {
        let (x, y) = (x.saturating_add(s.x), y.saturating_add(s.y));
        let b = [x as f32, y as f32, x.saturating_add(s.w) as f32, y.saturating_add(s.h) as f32];
        let Some(mask) = self.may(&b) else { return };
        let r = meet(&b, &meet(&self.rect(), &self.whole()));
        let r = within.map_or(r, |w| meet(&r, &w));
        let (x0, y0, x1, y1) = (r[0].floor() as i32, r[1].floor() as i32, r[2].ceil() as i32, r[3].ceil() as i32);
        let wide = self.sheet.width() as i32;
        let ink = [c.2, c.1, c.0, 1.0].map(|v| (v.clamp(0.0, 1.0) * c.3.clamp(0.0, 1.0) * 255.0 + 0.5) as u32);
        let to = self.sheet.data_mut();
        for py in y0..y1 {
            for px in x0..x1 {
                let mut a = s.cover[((py - y) * s.w + px - x) as usize] as u32;
                if a == 0 { continue; }
                let i = (py * wide + px) as usize;
                if let Some(m) = &mask { a = a * m.data()[i] as u32 / 255; }
                let under = 255 - ink[3] * a / 255;
                for (n, v) in ink.iter().enumerate() { let o = &mut to[i * 4 + n]; *o = ((v * a + *o as u32 * under + 127) / 255).min(255) as u8; }
            }
        }
    }
    /// The nearest whole pixel for a point, and how far past it the point is, in quarters.
    fn spot(&self, x: f32, y: f32) -> ((i32, i32), (f32, f32)) {
        let (x, y) = (self.turn.sx * x + self.turn.tx, self.turn.sy * y + self.turn.ty);
        let q = |v: f32| { let v = (v * 4.0).round() / 4.0; (v.floor() as i32, v - v.floor()) };
        let ((a, b), (c, d)) = (q(x), q(y));
        ((a, c), (b, d))
    }
}

/// How much of each pixel is covered; the corner is where it goes, seen from the point it is drawn at. `own`: an emoji's.
struct Stencil { x: i32, y: i32, w: i32, h: i32, cover: Vec<u8>, own: Option<Color> }

/// Larger shapes than this (in pixels) go to tiny-skia, which is quicker with wide stretches of one colour.
const SMALL: i32 = 24_000;
/// The exact area of every pixel the shape covers. tiny-skia takes ten times as long for shapes of a few pixels, and Tuck
/// is fifty of them. Where a shape lies over itself it must wind the same way round.
fn cover(p: &Path, t: Transform, b: Edges) -> Option<Stencil> {
    let (x0, y0) = (b[0].floor() as i32, b[1].floor() as i32);
    let (w, h) = (b[2].ceil() as i32 - x0, b[3].ceil() as i32 - y0);
    if w <= 0 || h <= 0 || w > 4096 || h > 4096 || w * h > SMALL { return None; }
    let row = w as usize + 2;
    thread_local! { static AREA: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) }; }
    AREA.with_borrow_mut(|a| {
        a.clear(); a.resize(row * h as usize, 0.0);
        let to = |p: tiny_skia::Point| { let mut p = p; t.map_point(&mut p); (p.x - x0 as f32, p.y - y0 as f32) };
        let mut line = |a0: (f32, f32), a1: (f32, f32)| edge(a, row, w as f32, h as usize, a0, a1);
        let (mut at, mut from) = ((0.0, 0.0), (0.0, 0.0));
        // so many straight pieces that none is further than a fortieth of a pixel from the curve
        let pieces = |d: f32| ((d * 30.0).sqrt().ceil() as usize).clamp(1, 40);
        let bend = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1);
        for s in p.segments() {
            use tiny_skia::PathSegment::*;
            match s {
                MoveTo(p) => { line(at, from); at = to(p); from = at; }
                LineTo(p) => { let p = to(p); line(at, p); at = p; }
                QuadTo(b, c) => {
                    let (a, b, c) = (at, to(b), to(c)); let n = pieces(bend(a, b, c) / 3.0);
                    for i in 1..=n { let t = i as f32 / n as f32; let u = 1.0 - t; let q = (u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0, u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1); line(at, q); at = q; }
                }
                CubicTo(b, c, d) => {
                    let (a, b, c, d) = (at, to(b), to(c), to(d)); let n = pieces(bend(a, b, c).max(bend(b, c, d)));
                    for i in 1..=n { let t = i as f32 / n as f32; let u = 1.0 - t; let (e, f, g, k) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        let q = if i == n { d } else { (e * a.0 + f * b.0 + g * c.0 + k * d.0, e * a.1 + f * b.1 + g * c.1 + k * d.1) }; line(at, q); at = q; }
                }
                Close => { line(at, from); at = from; }
            }
        }
        line(at, from);
        let mut cover = vec![0u8; (w * h) as usize];
        for (to, from) in cover.chunks_exact_mut(w as usize).zip(a.chunks_exact(row)) { let mut sum = 0.0; for (o, v) in to.iter_mut().zip(from) { sum += v; *o = (sum.abs().min(1.0) * 255.0 + 0.5) as u8; } }
        Some(Stencil { x: x0, y: y0, w, h, cover, own: None })
    })
}
/// Notes what one side of a shape does to the pixels right of it: the change at each, added up along the row afterwards.
/// (The way of Raph Levien's font-rs.)
fn edge(area: &mut [f32], row: usize, wide: f32, h: usize, a: (f32, f32), b: (f32, f32)) {
    if a.1 == b.1 { return; }
    let (dir, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
    let lean = (b.0 - a.0) / (b.1 - a.1);
    let mut x = if a.1 < 0.0 { a.0 - a.1 * lean } else { a.0 };
    for y in a.1.max(0.0) as usize..(b.1.ceil().max(0.0) as usize).min(h) {
        let line = &mut area[y * row..][..row];
        let dy = (y as f32 + 1.0).min(b.1) - (y as f32).max(a.1);
        let next = x + lean * dy;
        let d = dy * dir;
        // rounding may put a point a hair outside
        let (x0, x1) = { let c = |v: f32| v.clamp(0.0, wide); if x < next { (c(x), c(next)) } else { (c(next), c(x)) } };
        let (first, last) = (x0.floor(), x1.ceil());
        let (i0, i1) = (first as usize, last as usize);
        if i1 <= i0 + 1 { let m = 0.5 * (x0 + x1) - first; line[i0] += d - d * m; line[i0 + 1] += d * m; }
        else {
            let s = 1.0 / (x1 - x0);
            let (f0, f1) = (x0 - first, x1 - last + 1.0);
            let (a0, am) = (0.5 * s * (1.0 - f0) * (1.0 - f0), 0.5 * s * f1 * f1);
            line[i0] += d * a0;
            if i1 == i0 + 2 { line[i0 + 1] += d * (1.0 - a0 - am); }
            else {
                let a1 = s * (1.5 - f0);
                line[i0 + 1] += d * (a1 - a0);
                for v in &mut line[i0 + 2..i1 - 1] { *v += d * s; }
                line[i1 - 1] += d * (1.0 - (a1 + (i1 - i0 - 3) as f32 * s) - am);
            }
            line[i1] += d * am;
        }
        x = next;
    }
}

fn path(f: impl FnOnce(&mut PathBuilder)) -> Option<Path> { let mut p = PathBuilder::new(); f(&mut p); p.finish() }
fn rounded(r: Rect, radius: f32) -> Option<Path> {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    if radius <= 0.0 { return tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h).map(PathBuilder::from_rect); }
    let (x, y, x1, y1, k) = (r.x, r.y, r.right(), r.bottom(), radius * 0.447_715);
    path(|p| {
        p.move_to(x + radius, y);
        p.line_to(x1 - radius, y); p.cubic_to(x1 - k, y, x1, y + k, x1, y + radius);
        p.line_to(x1, y1 - radius); p.cubic_to(x1, y1 - k, x1 - k, y1, x1 - radius, y1);
        p.line_to(x + radius, y1); p.cubic_to(x + k, y1, x, y1 - k, x, y1 - radius);
        p.line_to(x, y + radius); p.cubic_to(x, y + k, x + k, y, x + radius, y);
        p.close();
    })
}
/// An arc of an ellipse to a point, the way SVG says it; `angle` in degrees.
pub(super) fn arc_to(p: &mut PathBuilder, (x0, y0): (f64, f64), (x, y): (f64, f64), rx: f64, ry: f64, angle: f64, large: bool, clockwise: bool) {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if (x0 - x).hypot(y0 - y) < 1e-9 { return; }
    if rx < 1e-9 || ry < 1e-9 { return p.line_to(x as f32, y as f32); }
    let (sin, cos) = angle.to_radians().sin_cos();
    let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
    let (ax, ay) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let far = (ax / rx).powi(2) + (ay / ry).powi(2);
    if far > 1.0 { rx *= far.sqrt(); ry *= far.sqrt(); }
    let below = (rx * ay).powi(2) + (ry * ax).powi(2);
    let k = (((rx * ry).powi(2) - below).max(0.0) / below).sqrt() * if large == clockwise { -1.0 } else { 1.0 };
    let (mx, my) = (k * rx * ay / ry, -k * ry * ax / rx);
    let (cx, cy) = (cos * mx - sin * my + (x0 + x) / 2.0, sin * mx + cos * my + (y0 + y) / 2.0);
    let from = ((ay - my) / ry).atan2((ax - mx) / rx);
    let mut turn = ((-ay - my) / ry).atan2((-ax - mx) / rx) - from;
    if clockwise && turn < 0.0 { turn += TAU; } else if !clockwise && turn > 0.0 { turn -= TAU; }
    let n = (turn.abs() / FRAC_PI_2 - 1e-6).ceil().max(1.0);
    let step = turn / n;
    let h = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f64, b: f64| ((cx + cos * rx * a - sin * ry * b) as f32, (cy + sin * rx * a + cos * ry * b) as f32);
    for i in 0..n as usize {
        let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let (one, two) = (at(ca - h * sa, sa + h * ca), at(cb + h * sb, sb - h * cb));
        let end = if i + 1 == n as usize { (x as f32, y as f32) } else { at(cb, sb) };
        p.cubic_to(one.0, one.1, two.0, two.1, end.0, end.1);
    }
}

// ---------------------------------------------------------------- letters

/// Takes the letters DirectWrite lays out and keeps them as stencils.
#[implement(IDWriteTextRenderer)]
struct Scribe { write: IDWriteFactory5, scale: f32, out: Arc<Mutex<Vec<Stencil>>> }
type Ctx = *const core::ffi::c_void;
impl Scribe {
    fn run(&self, x: f32, y: f32, mode: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, own: Option<Color>) -> Result<()> { unsafe {
        let m = DWRITE_MATRIX { m11: self.scale, m22: self.scale, ..Default::default() };
        // the line stands on a whole pixel, or every letter's foot is blurred
        let y = (y * self.scale).round() / self.scale;
        let write: IDWriteFactory3 = self.write.cast()?;
        let a = write.CreateGlyphRunAnalysis(run, Some(&m), DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, mode, DWRITE_GRID_FIT_MODE_DEFAULT, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, x, y)?;
        let r = a.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 { return Ok(()); }
        let mut cover = vec![0u8; (w * h) as usize];
        a.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &r, &mut cover)?;
        self.out.lock().unwrap_or_else(|e| e.into_inner()).push(Stencil { x: r.left, y: r.top, w, h, cover, own });
        Ok(())
    } }
}
impl IDWritePixelSnapping_Impl for Scribe_Impl {
    fn IsPixelSnappingDisabled(&self, _: Ctx) -> Result<BOOL> { Ok(false.into()) }
    fn GetCurrentTransform(&self, _: Ctx, m: *mut DWRITE_MATRIX) -> Result<()> { unsafe { *m = DWRITE_MATRIX { m11: self.scale, m22: self.scale, ..Default::default() }; } Ok(()) }
    fn GetPixelsPerDip(&self, _: Ctx) -> Result<f32> { Ok(1.0) }
}
impl IDWriteTextRenderer_Impl for Scribe_Impl {
    fn DrawGlyphRun(&self, _: Ctx, x: f32, y: f32, mode: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, about: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> { unsafe {
        let write: IDWriteFactory4 = self.write.cast()?;
        let layers = DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE | DWRITE_GLYPH_IMAGE_FORMATS_CFF | DWRITE_GLYPH_IMAGE_FORMATS_COLR;
        // an emoji is several runs, each in a colour of its own; anything else has none and says so with an error
        if let Ok(all) = write.TranslateColorGlyphRun(Vector2 { x, y }, run, Some(about), layers, mode, None, 0) {
            while all.MoveNext()?.as_bool() {
                let c = &(*all.GetCurrentRun()?).Base;
                let own = (c.paletteIndex != 0xffff).then_some(Color(c.runColor.r, c.runColor.g, c.runColor.b, c.runColor.a));
                self.run(c.baselineOriginX, c.baselineOriginY, mode, &c.glyphRun, own)?;
            }
            return Ok(());
        }
        self.run(x, y, mode, run, None)
    } }
    fn DrawUnderline(&self, _: Ctx, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> { Ok(()) }
    fn DrawStrikethrough(&self, _: Ctx, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> { Ok(()) }
    /// The "…" of a line that was too long.
    fn DrawInlineObject(&self, _: Ctx, x: f32, y: f32, what: Ref<IDWriteInlineObject>, sideways: BOOL, left: BOOL, _: Ref<IUnknown>) -> Result<()> {
        let me: IDWriteTextRenderer = self.to_interface();
        unsafe { what.ok()?.Draw(None, &me, x, y, sideways.as_bool(), left.as_bool(), None) }
    }
}

// ---------------------------------------------------------------- what the island draws with

pub type Turn = Transform;
pub struct Picture { map: Pixmap, at: (i32, i32) }

/// Things worked out once and kept while they are drawn: by what they are, with the frame they were last used in.
struct Kept<K, V>(RefCell<HashMap<K, (Rc<V>, u32)>>);
impl<K: std::hash::Hash + Eq, V> Kept<K, V> {
    fn new() -> Self { Self(RefCell::new(HashMap::new())) }
    fn get(&self, k: K, frame: u32, make: impl FnOnce() -> Option<V>) -> Option<Rc<V>> {
        if let Some(v) = self.0.borrow_mut().get_mut(&k) { v.1 = frame; return Some(v.0.clone()); }
        let v = Rc::new(make()?);
        self.0.borrow_mut().insert(k, (v.clone(), frame));
        Some(v)
    }
    fn tidy(&self, frame: u32, most: u32) { self.0.borrow_mut().retain(|_, v| frame.wrapping_sub(v.1) < most); }
}

pub struct Gfx {
    paper: Paper, canvas: RefCell<Canvas>, /** loaded for the first letter: the dock hardly writes */ fonts: std::cell::OnceCell<Option<Rc<Fonts>>>, formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    laid: Kept<u64, IDWriteTextLayout>, letters: Kept<(u64, u32, u8, u8), Vec<Stencil>>, icons: Kept<(char, u32, u8, u8), Option<Stencil>>, images: Kept<(usize, u32, u32), (Pixmap, Arc<Vec<u8>>)>,
    /** the pixels of this picture */ region: Cell<RECT>, /** where the last one drew; `None`: anywhere */ drawn: Cell<Option<Rect>>,
    frame: Cell<u32>, pub scale: f32, pub rtl: bool, /** the kit draws see-through white instead of its dark greys: what is under it has a colour */ pub tinted: Cell<bool>,
}

impl Gfx {
    /// Draws for this window.
    pub fn new(hwnd: HWND, w: f32, h: f32, scale: f32) -> Result<Self> { Self::make(Some(hwnd), w, h, scale) }
    /// Draws into memory instead of a window, for tests and pictures.
    pub fn offscreen(w: f32, h: f32, scale: f32) -> Result<Self> { Self::make(None, w, h, scale) }
    fn make(hwnd: Option<HWND>, w: f32, h: f32, scale: f32) -> Result<Self> {
        let paper = Paper::new(hwnd, (w * scale).ceil() as i32, (h * scale).ceil() as i32)?;
        let small = Canvas::new(RECT::default(), scale).ok_or_else(|| Error::from_hresult(E_OUTOFMEMORY))?;
        Ok(Self { paper, canvas: RefCell::new(small), fonts: Default::default(), formats: Default::default(), laid: Kept::new(), letters: Kept::new(), icons: Kept::new(), images: Kept::new(), region: Default::default(), drawn: Default::default(), frame: Default::default(), scale, rtl: false, tinted: Cell::new(false) })
    }
    /// The picture as it is now: width, height, premultiplied BGRA.
    pub fn pixels(&self) -> Result<(u32, u32, Vec<u8>)> { let p = &self.paper; Ok((p.w as u32, p.h as u32, unsafe { std::slice::from_raw_parts(p.bits, (p.w * p.h * 4) as usize) }.to_vec())) }

    pub fn begin(&self) { self.drawn.set(None); self.start(RECT { left: 0, top: 0, right: self.paper.w, bottom: self.paper.h }); }
    /// The next picture lies inside `now`. Only that, and what the last one left behind, is drawn and handed to Windows:
    /// the folded pill is a hundredth of the window.
    pub fn begin_in(&self, now: Rect) {
        // the first picture of a new engine covers everything
        let Some(before) = self.drawn.replace(Some(now)) else { return self.start(RECT { left: 0, top: 0, right: self.paper.w, bottom: self.paper.h }) };
        let (r, s, w, h) = (now.around(before), self.scale, self.paper.w, self.paper.h);
        let px = |v: f32, most: i32| (v as i32).clamp(0, most);
        let r = RECT { left: px((r.x * s).floor(), w), top: px((r.y * s).floor(), h), right: px((r.right() * s).ceil(), w), bottom: px((r.bottom() * s).ceil(), h) };
        self.start(if r.right > r.left && r.bottom > r.top { r } else { RECT { left: 0, top: 0, right: 1, bottom: 1 } });
    }
    fn start(&self, r: RECT) {
        self.region.set(r);
        let mut c = self.canvas.borrow_mut();
        let same = c.sheet.width() as i32 == r.right - r.left && c.sheet.height() as i32 == r.bottom - r.top;
        if same { c.sheet.data_mut().fill(0); c.at = (r.left, r.top); c.clips.clear(); drop(c); self.transform(1.0, 0.0, 0.0, 0.0, 0.0); }
        else if let Some(new) = Canvas::new(r, self.scale) { *c = new; }
    }
    /// How long the last picture waited for the screen, in ms.
    pub fn waited(&self) -> f64 { self.paper.waited.get() }
    pub fn present(&self) -> Result<()> {
        let r = self.region.get();
        self.paper.put(&self.canvas.borrow().sheet, r.left, r.top);
        self.paper.show(r)?;
        let f = self.frame.get().wrapping_add(1); self.frame.set(f);
        self.laid.tidy(f, 8); self.letters.tidy(f, 8); self.icons.tidy(f, 60); self.images.tidy(f, 240);
        Ok(())
    }

    /// For `paint`.
    pub(super) fn turn(&self) -> Turn { self.canvas.borrow().turn }
    pub(super) fn set_turn(&self, t: Turn) { self.canvas.borrow_mut().turn = t; }
    pub(super) fn fill(&self, p: &Path, rule: FillRule, c: Color, moved: Turn) { let mut v = self.canvas.borrow_mut(); let t = v.turn.pre_concat(moved); v.fill(p, rule, c, t); }
    pub(super) fn stroke(&self, p: &Path, c: Color, width: f32, round: bool) {
        self.canvas.borrow_mut().stroke(p, c, &Stroke { width, line_cap: if round { LineCap::Round } else { LineCap::Butt }, line_join: if round { LineJoin::Round } else { LineJoin::Miter }, miter_limit: 10.0, dash: None });
    }
    pub(super) fn push(&self, p: Path, rule: FillRule) { self.canvas.borrow_mut().push(p, rule, f32::MAX, 1.0); }

    /// Scale around a point, then move; everything after is drawn through it. `(1.0, 0,0, 0,0)` resets.
    pub fn transform(&self, s: f32, cx: f32, cy: f32, dx: f32, dy: f32) {
        let mut c = self.canvas.borrow_mut();
        let base = Transform::from_row(self.scale, 0.0, 0.0, self.scale, -c.at.0 as f32, -c.at.1 as f32);
        c.turn = base.pre_concat(Transform::from_row(s, 0.0, 0.0, s, cx - s * cx + dx, cy - s * cy + dy));
    }
    /// Smaller or larger around a point, then moved, on top of what is set. Give the result to `back`.
    pub fn moved(&self, s: f32, cx: f32, cy: f32, dx: f32, dy: f32) -> Turn {
        let was = self.turn();
        self.set_turn(was.pre_concat(Transform::from_row(s, 0.0, 0.0, s, cx - s * cx + dx, cy - s * cy + dy)));
        was
    }
    pub fn back(&self, was: Turn) { self.set_turn(was); }
    /// What `draw` draws inside the rectangle, kept as a picture.
    pub fn picture(&self, r: Rect, draw: impl FnOnce()) -> Option<Picture> {
        let s = self.scale;
        let r = RECT { left: (r.x * s).floor() as i32, top: (r.y * s).floor() as i32, right: (r.right() * s).ceil() as i32 + 1, bottom: (r.bottom() * s).ceil() as i32 + 1 };
        let was = self.canvas.replace(Canvas::new(r, s)?);
        draw();
        Some(Picture { map: self.canvas.replace(was).sheet, at: (r.left, r.top) })
    }
    /// The picture where it was taken, moved.
    pub fn show(&self, p: &Picture, dx: f32, dy: f32, opacity: f32) {
        let mut c = self.canvas.borrow_mut();
        let k = c.turn.sx / self.scale;
        let t = Transform::from_row(k, 0.0, 0.0, k, c.turn.sx * (p.at.0 as f32 / self.scale + dx) + c.turn.tx, c.turn.sy * (p.at.1 as f32 / self.scale + dy) + c.turn.ty);
        let b = edges(tiny_skia::Rect::from_xywh(0.0, 0.0, p.map.width() as f32, p.map.height() as f32).unwrap(), t);
        let Some(mask) = c.may(&b) else { return };
        c.sheet.draw_pixmap(0, 0, p.map.as_ref(), &PixmapPaint { opacity, quality: FilterQuality::Bilinear, ..Default::default() }, t, mask.as_deref());
    }

    fn put(&self, p: Option<Path>, c: Color) { if let Some(p) = p { self.fill(&p, FillRule::Winding, c, Transform::identity()); } }
    pub fn rect(&self, r: Rect, radius: f32, c: Color) { self.put(rounded(r, radius), c); }
    /// From one colour at the top to another at `to` (0..1) of the height.
    pub fn rect_fade(&self, r: Rect, radius: f32, top: Color, low: Color, to: f32) {
        let Some(p) = rounded(r, radius) else { return };
        let stops = vec![tiny_skia::GradientStop::new(0.0, top.swapped()), tiny_skia::GradientStop::new(to, low.swapped())];
        let Some(shader) = tiny_skia::LinearGradient::new(tiny_skia::Point::from_xy(r.x, r.y), tiny_skia::Point::from_xy(r.x, r.bottom()), stops, SpreadMode::Pad, Transform::identity()) else { return };
        let mut c = self.canvas.borrow_mut();
        let turn = c.turn;
        let Some(mask) = c.may(&edges(p.bounds(), turn)) else { return };
        c.sheet.fill_path(&p, &Paint { shader, ..Default::default() }, FillRule::Winding, turn, mask.as_deref());
    }
    /// A shape in one colour.
    pub(super) fn shape(&self, p: &Path, c: Color) { self.fill(p, FillRule::Winding, c, Transform::identity()); }
    /// A shape that is `top` down to `from` (0..1 of the height of `r`) and turns to `low` at its foot.
    pub(super) fn shade(&self, p: &Path, r: Rect, top: Color, low: Color, from: f32) {
        // eased: a straight ramp shows where it begins
        let stops = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t: f32| tiny_skia::GradientStop::new(from + (1.0 - from) * t, top.mix(low, t * t * (3.0 - 2.0 * t)).swapped())).to_vec();
        let Some(shader) = tiny_skia::LinearGradient::new(tiny_skia::Point::from_xy(r.x, r.y), tiny_skia::Point::from_xy(r.x, r.bottom()), stops, SpreadMode::Pad, Transform::identity()) else { return };
        let mut c = self.canvas.borrow_mut();
        let turn = c.turn;
        let Some(mask) = c.may(&edges(p.bounds(), turn)) else { return };
        c.sheet.fill_path(p, &Paint { shader, ..Default::default() }, FillRule::Winding, turn, mask.as_deref());
    }
    /// `shade` for a shape that is wide and straight between the two `sides`: there a row has one colour, and is laid down at once.
    pub(super) fn shade_wide(&self, p: &Path, r: Rect, top: Color, low: Color, from: f32, sides: (f32, f32)) {
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (a, b, x0, x1);
        {
            let mut c = self.canvas.borrow_mut();
            let turn = c.turn;
            let (w, h) = (c.sheet.width() as i32, c.sheet.height() as i32);
            let e = edges(p.bounds(), turn);
            if turn.kx != 0.0 || turn.ky != 0.0 || !c.clips.is_empty() || !e.iter().all(|v| v.abs() < 1e6) || top.3 < 1.0 || low.3 < 1.0 { drop(c); return self.shade(p, r, top, low, from); }
            (a, b) = (((sides.0 * turn.sx + turn.tx).ceil() as i32).clamp(0, w), ((sides.1 * turn.sx + turn.tx).floor() as i32).clamp(0, w));
            if b - a < 16 { drop(c); return self.shade(p, r, top, low, from); }
            (x0, x1) = ((e[0].floor() as i32).clamp(0, a), (e[2].ceil() as i32).clamp(b, w));
            let (y0, y1) = (r.y * turn.sy + turn.ty, r.bottom() * turn.sy + turn.ty);
            let wide = w as usize * 4;
            for y in (y0.floor() as i32).clamp(0, h)..(y1.ceil() as i32).clamp(0, h) {
                let covered = ((y as f32 + 1.0).min(y1) - (y as f32).max(y0)).clamp(0.0, 1.0);
                let t = ((y as f32 + 0.5 - y0) / (y1 - y0).max(1e-3)).clamp(0.0, 1.0);
                let t = if t <= from { 0.0 } else { ease((t - from) / (1.0 - from).max(1e-3)) };
                let k = top.mix(low, t);
                let ink = [k.2, k.1, k.0, 1.0].map(|v| (v.clamp(0.0, 1.0) * covered * 255.0 + 0.5) as u8);
                let row = &mut c.sheet.data_mut()[y as usize * wide + a as usize * 4..y as usize * wide + b as usize * 4];
                if ink[3] == 255 { for o in row.chunks_exact_mut(4) { o.copy_from_slice(&ink); } }
                else { let keep = 255 - ink[3] as u32; for o in row.chunks_exact_mut(4) { for n in 0..4 { o[n] = (ink[n] as u32 + (o[n] as u32 * keep + 127) / 255).min(255) as u8; } } }
            }
        }
        // both sides, with their curves, each on a small sheet of its own
        for (l, e) in [(x0, a), (b, x1)] {
            if e <= l { continue; }
            let mut c = self.canvas.borrow_mut();
            let h = c.sheet.height();
            let Some(small) = Pixmap::new((e - l) as u32, h) else { continue };
            let whole = std::mem::replace(&mut c.sheet, small);
            let was = c.turn;
            c.turn = was.post_translate(-l as f32, 0.0);
            drop(c); self.shade(p, r, top, low, from); let mut c = self.canvas.borrow_mut();
            c.turn = was;
            let small = std::mem::replace(&mut c.sheet, whole);
            let (n, wide) = ((e - l) as usize * 4, c.sheet.width() as usize * 4);
            for y in 0..h as usize {
                let to = &mut c.sheet.data_mut()[y * wide + l as usize * 4..][..n];
                for (f, t) in small.data()[y * n..][..n].chunks_exact(4).zip(to.chunks_exact_mut(4)) {
                    match f[3] { 0 => {} 255 => t.copy_from_slice(f), v => { let keep = 255 - v as u32; for i in 0..4 { t[i] = (f[i] as u32 + (t[i] as u32 * keep + 127) / 255).min(255) as u8; } } }
                }
            }
        }
    }
    /// A black shadow around `r`, whose sides run up past the top of the picture: `dark` says how much at a distance from its edge, up to
    /// `reach`. Only what lies outside `solid` is worked out, which the caller covers with something that is not see-through. It goes
    /// under whatever comes later and knows no clip.
    pub fn halo(&self, r: Rect, radius: f32, reach: f32, solid: Rect, dark: impl Fn(f32) -> f32) {
        let mut c = self.canvas.borrow_mut();
        let (s, tx, ty) = (c.turn.sx, c.turn.tx, c.turn.ty);
        if !(s > 0.0 && r.w > 0.0 && r.h > 0.0) || ![r.x, r.y, r.w, r.h, tx, ty].iter().all(|v| v.is_finite()) { return; }
        // a quarter of a pixel is fine enough
        let table: Vec<u32> = (0..=(reach * s * 4.0) as usize + 4).map(|n| (dark(n as f32 / (s * 4.0)).clamp(0.0, 1.0) * 255.0 * 256.0) as u32).collect();
        let (left, right, foot, round) = (r.x * s + tx, r.right() * s + tx, r.bottom() * s + ty, radius.min(r.w / 2.0) * s);
        let (from, to) = (solid.x * s + tx + 1.0, solid.right() * s + tx - 1.0);
        let low = solid.bottom() * s + ty - 1.0;
        let far = reach * s;
        let (w, h) = (c.sheet.width() as i32, c.sheet.height() as i32);
        let (x0, x1, y1) = (((left - far).floor() as i32).clamp(0, w), ((right + far).ceil() as i32).clamp(0, w), ((foot + far).ceil() as i32).clamp(0, h));
        let px = c.sheet.pixels_mut();
        for y in 0..y1 {
            let v = y as f32 + 0.5;
            let row = (y * w) as usize;
            let down = v - (foot - round);
            let mut x = x0;
            while x < x1 {
                let u = x as f32 + 0.5;
                if v < low && u > from && u < to { x = to as i32 + 1; continue; }
                let side = (left + round - u).max(u - (right - round));
                let d = if side > 0.0 && down > 0.0 { side.hypot(down) } else { side.max(down) } - round;
                let i = (d.max(0.0) * 4.0) as usize;
                if let Some(a) = table.get(i) && *a > 127 {
                    let o = px[row + x as usize];
                    let a = a.div_ceil(256).min(255);
                    let keep = 255 - a;
                    let k = |v: u8| ((v as u32 * keep + 127) / 255) as u8;
                    let al = (a + (o.alpha() as u32 * keep + 127) / 255).min(255) as u8;
                    if let Some(n) = tiny_skia::PremultipliedColorU8::from_rgba(k(o.red()).min(al), k(o.green()).min(al), k(o.blue()).min(al), al) { px[row + x as usize] = n; }
                }
                x += 1;
            }
        }
    }
    /// Takes out what was drawn there: the glass must not lie on a shadow.
    pub fn punch(&self, r: Rect, radius: f32) {
        let Some(p) = rounded(r, radius) else { return };
        let mut c = self.canvas.borrow_mut();
        let turn = c.turn;
        let Some(mask) = c.may(&edges(p.bounds(), turn)) else { return };
        c.sheet.fill_path(&p, &Paint { shader: Shader::SolidColor(tiny_skia::Color::BLACK), blend_mode: tiny_skia::BlendMode::DestinationOut, ..Default::default() }, FillRule::Winding, turn, mask.as_deref());
    }
    pub fn outline(&self, r: Rect, radius: f32, width: f32, c: Color) { if let Some(p) = rounded(r, radius) { self.stroke(&p, c, width, false); } }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) { self.put(PathBuilder::from_circle(x, y, r), c); }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) { if let Some(p) = path(|p| { p.move_to(a.0, a.1); p.line_to(b.0, b.1); }) { self.stroke(&p, c, width, false); } }
    /// A drawing on a field of 24 by 24, written as the icons are; its middle at `x`, `y`.
    pub fn svg(&self, d: &str, x: f32, y: f32, size: f32, c: Color) { if let Some(p) = super::icons::build(d) { let k = size / 24.0; self.fill(&p, FillRule::Winding, c, Transform::from_row(k, 0.0, 0.0, k, x - size / 2.0, y - size / 2.0)); } }
    /// Straight from corner to corner.
    pub fn corners(&self, all: &[(f32, f32)], c: Color) { self.put(path(|p| { for (n, a) in all.iter().enumerate() { if n == 0 { p.move_to(a.0, a.1); } else { p.line_to(a.0, a.1); } } p.close(); }), c); }
    /// Turned clockwise around a point, on top of what is set. Give the result to `back`.
    pub fn tilted(&self, degrees: f32, cx: f32, cy: f32) -> Turn { let was = self.turn(); self.set_turn(was.pre_concat(Transform::from_rotate_at(degrees, cx, cy))); was }
    /// A progress ring from twelve o'clock, `t` 0..1.
    pub fn ring(&self, x: f32, y: f32, r: f32, width: f32, t: f32, c: Color) {
        let t = t.clamp(0.0, 0.9999); if t <= 0.0 { return; }
        let (sin, cos) = (t as f64 * std::f64::consts::TAU).sin_cos();
        let (x, y, r) = (x as f64, y as f64, r as f64);
        if let Some(p) = path(|p| { p.move_to(x as f32, (y - r) as f32); arc_to(p, (x, y - r), (x + r * sin, y - r * cos), r, r, 0.0, t > 0.5, true); }) { self.stroke(&p, c, width, false); }
    }

    /// Everything until `unclip` stays inside the rounded shape, at this opacity. A fade needs a picture of its own: keep
    /// those rare.
    pub fn clip(&self, r: Rect, radius: f32, opacity: f32) {
        // an empty one hides everything
        let p = rounded(r, radius).unwrap_or_else(|| PathBuilder::from_rect(tiny_skia::Rect::from_xywh(-9e3, -9e3, 1.0, 1.0).unwrap()));
        self.canvas.borrow_mut().push(p, FillRule::Winding, radius, opacity);
    }
    pub fn unclip(&self) { self.canvas.borrow_mut().pop(); }

    /// Gives back the letters, and with the last canvas of the thread the fonts: megabytes. For one that rarely writes.
    pub fn forget_letters(&mut self) { if self.fonts.take().is_some() { self.formats.borrow_mut().clear(); self.laid.0.borrow_mut().clear(); self.letters.0.borrow_mut().clear(); } }
    fn fonts(&self) -> Option<&Rc<Fonts>> { self.fonts.get_or_init(|| Fonts::get().ok()).as_ref() }
    fn format(&self, s: &str, t: &Text) -> Option<IDWriteTextFormat> {
        let left = !t.icons && runs_left(s, self.rtl);
        // "start" is the island's start side, whatever way the text itself runs
        let align = match t.align { Align::Center => Align::Center, a if left == self.rtl => a, Align::Start => Align::End, Align::End => Align::Start };
        let key = ((t.size * 10.0) as u32, t.weight, align, t.lines > 1, t.icons, left);
        if let Some(f) = self.formats.borrow().get(&key) { return Some(f.clone()); }
        let fonts = self.fonts()?;
        let f = unsafe { (|| -> Result<IDWriteTextFormat> {
            let write = &fonts.write;
            let inter: IDWriteFontCollection = fonts.inter.cast()?;
            let (name, from) = if t.icons { (w!("Segoe Fluent Icons"), None) } else { (w!("Inter"), Some(&inter)) };
            let f = write.CreateTextFormat(name, from, DWRITE_FONT_WEIGHT(t.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.size, w!("en-us"))?;
            if !t.icons { f.cast::<IDWriteTextFormat1>()?.SetFontFallback(&fonts.rest)?; }
            f.SetTextAlignment(match align { Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING })?;
            if left { f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
            f.SetWordWrapping(if t.lines > 1 { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            f.SetParagraphAlignment(if t.lines > 1 { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            if !t.icons { f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &write.CreateEllipsisTrimmingSign(&f)?)?; }
            Ok(f)
        })().ok()? };
        self.formats.borrow_mut().insert(key, f.clone());
        Some(f)
    }
    fn key(&self, s: &str, w: f32, h: f32, t: &Text) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut k = std::hash::DefaultHasher::new();
        (s, w.to_bits(), h.to_bits(), t.size.to_bits(), t.weight, t.align, t.lines, t.icons, self.rtl).hash(&mut k);
        k.finish()
    }
    /// A clock that shows the same minute is not laid out again.
    fn layout(&self, s: &str, w: f32, h: f32, t: &Text) -> Option<Rc<IDWriteTextLayout>> { self.laid.get(self.key(s, w, h, t), self.frame.get(), || self.lay_out(s, w, h, t)) }
    fn lay_out(&self, s: &str, w: f32, h: f32, t: &Text) -> Option<IDWriteTextLayout> { unsafe {
        let f = self.format(s, t)?;
        let u: Vec<u16> = s.encode_utf16().collect();
        let l = self.fonts()?.write.CreateTextLayout(&u, &f, w.max(0.0), h.max(0.0)).ok()?;
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 };
        if !t.icons && figures(s) { let _ = l.SetTypography(&self.fonts()?.tabular, all); }
        // the big clocks stand a little closer
        if t.size >= 36.0 { if let Ok(l) = l.cast::<IDWriteTextLayout1>() { let _ = l.SetCharacterSpacing(0.0, t.size * -0.02, 0.0, all); } }
        Some(l)
    } }
    /// One line sits in the middle of the rectangle's height; more lines start at its top. Too long ends in "…".
    pub fn text(&self, s: &str, r: Rect, t: Text) {
        if s.is_empty() || t.color.3 <= 0.003 { return; }
        let mut c = self.canvas.borrow_mut();
        let k = c.turn.sx;
        let ((x, y), (fx, fy)) = c.spot(r.x, r.y);
        // letters may reach a little past their own box, never past the text's
        let within = [x as f32 + fx - 1.0, y as f32 + fy, x as f32 + fx + r.w * k + 1.0, y as f32 + fy + r.h * k];
        // the rows of a long list that are scrolled away are not even laid out
        if c.hides(&within) { return; }
        let letters = self.letters.get((self.key(s, r.w, r.h, &t), k.to_bits(), (fx * 4.0) as u8, (fy * 4.0) as u8), self.frame.get(), || {
            let l = self.layout(s, r.w, r.h, &t)?;
            let out = Arc::new(Mutex::new(vec![]));
            let scribe: IDWriteTextRenderer = Scribe { write: self.fonts()?.write.clone(), scale: k, out: out.clone() }.into();
            unsafe { l.Draw(None, &scribe, fx / k, fy / k) }.ok()?;
            Some(std::mem::take(&mut *out.lock().unwrap_or_else(|e| e.into_inner())))
        });
        for l in letters.iter().flat_map(|l| l.iter()) { c.stamp(l, x, y, l.own.map_or(t.color, |o| o.a(t.color.3)), Some(within)); }
    }
    pub fn measure(&self, s: &str, t: Text) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Some(l) = self.layout(s, 4000.0, 100.0, &t) { unsafe { let _ = l.GetMetrics(&mut m); } }
        m.widthIncludingTrailingWhitespace
    }
    /// How many lines the text needs at this width.
    pub fn lines(&self, s: &str, w: f32, t: Text) -> u32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Some(l) = self.layout(s, w, 4000.0, &t.lines(99)) { unsafe { let _ = l.GetMetrics(&mut m); } }
        m.lineCount
    }
    /// An icon by its code point in Windows' icon font, in the middle of the rectangle: ours (`icons`), else Windows' own.
    pub fn icon(&self, glyph: char, r: Rect, size: f32, c: Color) {
        let mut v = self.canvas.borrow_mut();
        let k = v.turn.sx * size;
        let ((x, y), (mut fx, mut fy)) = v.spot(r.cx() - size / 2.0, r.cy() - size / 2.0);
        let (mut x, mut y) = (x, y);
        // at rest on whole pixels, or straight edges blur
        if (v.turn.sx - self.scale).abs() < 1e-4 { (x, y) = ((v.turn.sx * (r.cx() - size / 2.0) + v.turn.tx).round() as i32, (v.turn.sy * (r.cy() - size / 2.0) + v.turn.ty).round() as i32); (fx, fy) = (0.0, 0.0); }
        let ours = self.icons.get((glyph, (k * 16.0) as u32, (fx * 4.0) as u8, (fy * 4.0) as u8), self.frame.get(), || Some(icon(glyph, k, fx, fy)));
        if let Some(Some(s)) = ours.as_deref() { return v.stamp(s, x, y, c, None); }
        drop(v);
        self.text(glyph.encode_utf8(&mut [0; 4]), r, Text { icons: true, ..Text::new(size, c).center() });
    }
    /// Fills the rectangle, cutting what sticks out.
    pub fn image(&self, i: &Image, r: Rect, radius: f32, opacity: f32) { self.image_grown(i, r, radius, opacity, 1.0) }
    /// The same while it grows and shrinks: made once at `most` times the size it has now, then only stretched.
    pub fn image_grown(&self, i: &Image, r: Rect, radius: f32, opacity: f32, most: f32) {
        if i.w == 0 || i.h == 0 || i.bgra.len() < (i.w * i.h * 4) as usize { return; }
        { let c = self.canvas.borrow(); if tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h).is_none_or(|b| c.hides(&edges(b, c.turn))) { return; } }
        let k = (r.w / i.w as f32).max(r.h / i.h as f32);
        // made once at the size it is shown in
        let (w, h) = (((i.w as f32 * k * most * self.scale).round() as u32).clamp(1, i.w), ((i.h as f32 * k * most * self.scale).round() as u32).clamp(1, i.h));
        let Some(p) = self.images.get((i.bgra.as_ptr() as usize, w, h), self.frame.get(), || Some((smaller(i, w, h)?, i.bgra.clone()))) else { return };
        let (sx, sy) = (i.w as f32 * k / w as f32, i.h as f32 * k / h as f32);
        let at = Transform::from_row(sx, 0.0, 0.0, sy, r.cx() - i.w as f32 * k / 2.0, r.cy() - i.h as f32 * k / 2.0);
        let Some(shape) = rounded(r, radius) else { return };
        let mut c = self.canvas.borrow_mut();
        let turn = c.turn;
        let Some(mask) = c.may(&edges(shape.bounds(), turn)) else { return };
        let paint = Paint { shader: tiny_skia::Pattern::new(p.0.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, opacity.clamp(0.0, 1.0), at), ..Default::default() };
        c.sheet.fill_path(&shape, &paint, FillRule::Winding, turn, mask.as_deref());
    }
}

/// Each new pixel is the average of all the old ones it stands for: a large cover stays clean at the size of a coin.
fn smaller(i: &Image, w: u32, h: u32) -> Option<Pixmap> {
    let mut to = Pixmap::new(w, h)?;
    if (w, h) == (i.w, i.h) { to.data_mut().copy_from_slice(&i.bgra[..(w * h * 4) as usize]); return Some(to); }
    // first across, then down
    let share = |from: u32, to: u32| -> Vec<Vec<(usize, f32)>> { let k = from as f32 / to as f32; (0..to).map(|n| {
        let (a, b) = (n as f32 * k, ((n + 1) as f32 * k).min(from as f32));
        (a as u32..(b.ceil() as u32).min(from)).map(|p| (p as usize, ((p as f32 + 1.0).min(b) - (p as f32).max(a)).max(0.0) / (b - a))).collect()
    }).collect() };
    let (across, down) = (share(i.w, w), share(i.h, h));
    let mut half = vec![0f32; (w * i.h * 4) as usize];
    for y in 0..i.h as usize { for (x, s) in across.iter().enumerate() { for (p, part) in s { for c in 0..4 { half[(y * w as usize + x) * 4 + c] += i.bgra[(y * i.w as usize + p) * 4 + c] as f32 * part; } } } }
    let out = to.data_mut();
    for (y, s) in down.iter().enumerate() { for x in 0..w as usize { for c in 0..4 { out[(y * w as usize + x) * 4 + c] = (s.iter().map(|(p, part)| half[(p * w as usize + x) * 4 + c] * part).sum::<f32>() + 0.5) as u8; } } }
    Some(to)
}

/// One of our icons at `k` pixels, `fx`, `fy` past the corner. Drawn apart: what a step takes away shows what is behind.
fn icon(glyph: char, k: f32, fx: f32, fy: f32) -> Option<Stencil> {
    let steps = super::icons::shape(glyph)?;
    let side = k.ceil() as u32 + 3;
    let mut p = Pixmap::new(side, side)?;
    let t = Transform::from_row(k / 24.0, 0.0, 0.0, k / 24.0, fx + 1.0, fy + 1.0);
    for s in steps {
        let mut paint = Paint { shader: Shader::SolidColor(tiny_skia::Color::WHITE), ..Default::default() };
        if s.away { paint.blend_mode = tiny_skia::BlendMode::DestinationOut; }
        if s.width > 0.0 { p.stroke_path(&s.path, &paint, &Stroke { width: s.width, line_cap: LineCap::Round, line_join: LineJoin::Round, miter_limit: 10.0, dash: None }, t, None); }
        else { p.fill_path(&s.path, &paint, FillRule::Winding, t, None); }
    }
    Some(Stencil { x: -1, y: -1, w: side as i32, h: side as i32, cover: p.data().chunks_exact(4).map(|p| p[3]).collect(), own: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_shape_covers_its_own_area() {
        let sum = |p: Path| { let t = Transform::from_row(1.3, 0.2, -0.1, 1.1, 0.37, 0.61); let s = cover(&p, t, edges(p.bounds(), t)).unwrap(); s.cover.iter().map(|c| *c as f64 / 255.0).sum::<f64>() / (1.3 * 1.1 + 0.02) };
        assert!((sum(PathBuilder::from_circle(20.0, 20.0, 10.0).unwrap()) - 314.16).abs() < 1.0);
        assert!((sum(rounded(Rect::new(3.3, 4.4, 40.0, 9.0), 0.0).unwrap()) - 360.0).abs() < 1.0);
        assert!((sum(rounded(Rect::new(3.3, 4.4, 40.0, 9.0), 4.5).unwrap()) - (360.0 - 81.0 + 63.62)).abs() < 1.0);
        // a ring: what is drawn the other way round is a hole
        let ring = PathBuilder::from_circle(20.0, 20.0, 10.0).unwrap().stroke(&Stroke { width: 2.0, ..Default::default() }, 1.0).unwrap();
        assert!((sum(ring) - 125.66).abs() < 1.0);
    }
    #[test] fn nonsense_draws_nothing_and_breaks_nothing() {
        let g = Gfx::offscreen(60.0, 60.0, 1.5).unwrap();
        g.begin();
        for v in [f32::NAN, f32::INFINITY, -1e9, 1e9, 1e30] { let c = Color::hex(0xffffff); g.circle(v, 5.0, 3.0, c); g.circle(5.0, 5.0, v, c); g.rect(Rect::new(v, 0.0, 9.0, 9.0), 3.0, c); g.rect(Rect::new(0.0, 0.0, v, 9.0), 3.0, c); g.outline(Rect::new(0.0, v, 9.0, 9.0), 3.0, 1.0, c); g.icon('\u{E769}', Rect::new(v, 0.0, 9.0, 9.0), 9.0, c); g.text("a", Rect::new(v, 0.0, 9.0, 9.0), Text::new(9.0, c)); g.ring(v, 9.0, 4.0, 1.0, 0.4, c); g.clip(Rect::new(v, 0.0, 9.0, 9.0), 2.0, 0.5); g.unclip(); }
        g.present().unwrap();
    }
    #[test] fn a_clip_does_not_reach_out_of_the_one_around_it() {
        let g = Gfx::offscreen(300.0, 300.0, 1.0).unwrap();
        g.begin();
        g.clip(Rect::new(100.0, 100.0, 100.0, 100.0), 0.0, 1.0); g.clip(Rect::new(0.0, 0.0, 300.0, 150.0), 20.0, 1.0);
        g.rect(Rect::new(0.0, 0.0, 300.0, 300.0), 0.0, Color::hex(0xffffff));
        g.unclip(); g.unclip(); g.present().unwrap();
        let (_, _, p) = g.pixels().unwrap();
        for (n, p) in p.chunks_exact(4).enumerate() { let (x, y) = (n % 300, n / 300); assert_eq!(p[3] > 0, (100..200).contains(&x) && (100..150).contains(&y), "{x},{y}"); }
    }
    #[test] fn part_of_a_picture_is_the_same_as_all_of_it() {
        let scene = |g: &Gfx, r: Rect| { g.clip(r, 12.0, 0.8); g.rect(r, 12.0, Color::hex(0x336699)); g.text("Sara سارة 12:45 🙂", r.inset(6.0), Text::new(14.0, Color::hex(0xffffff))); g.icon('\u{E769}', r, 20.0, Color::hex(0xff8800)); g.unclip(); g.outline(r, 12.0, 1.0, Color::hex(0xffffff)); };
        for scale in [1.0, 1.25, 1.5] {
            let (all, part) = (Gfx::offscreen(300.0, 200.0, scale).unwrap(), Gfx::offscreen(300.0, 200.0, scale).unwrap());
            for x in [40.0, 60.0, 61.5, 20.0] {
                let r = Rect::new(x, 30.0, 180.0, 40.0);
                all.begin(); scene(&all, r); all.present().unwrap();
                part.begin_in(r.inset(-2.0)); scene(&part, r); part.present().unwrap();
                let (a, b) = (all.pixels().unwrap().2, part.pixels().unwrap().2);
                assert!(a.iter().any(|v| *v > 0));
                let worst = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(worst <= 2, "at {x}, scale {scale}: {worst}");
            }
        }
    }
    #[test] fn direction_follows_the_text() {
        assert!(runs_left("أحمد", false) && runs_left("12: أحمد", false) && !runs_left("Sara, أحمد", true));
        assert!(runs_left("18:40", true) && !runs_left("18:40", false));
    }
    #[test] fn inter_is_there_and_figures_hold_their_place() {
        let g = Gfx::offscreen(10.0, 10.0, 1.0).unwrap();
        let t = Text::new(40.0, Color::hex(0));
        assert_eq!(g.measure("11:11", t), g.measure("08:58", t));
        assert!(g.measure("a 11", t) < g.measure("a 88", t), "in a sentence they keep their own widths");
        // Segoe's are of other widths: were Inter not found, this would be too
        assert!((g.measure("Hamburg", Text::new(100.0, Color::hex(0)).bold()) - g.measure("Hamburg", Text::new(100.0, Color::hex(0)))).abs() > 5.0);
        assert!(figures("1:25") && figures("-0:07") && figures("64%") && !figures("Add 5") && !figures(":"));
        assert!(g.measure("مساء الخير", t) > 40.0);
    }
    #[test] fn corners_let_clicks_through() {
        let r = Rect::new(100.0, 0.0, 200.0, 40.0);
        assert!(in_rounded(r, 20.0, 200.0, 20.0) && in_rounded(r, 20.0, 101.0, 20.0));
        assert!(!in_rounded(r, 20.0, 101.0, 1.0) && !in_rounded(r, 20.0, 299.0, 39.0) && !in_rounded(r, 20.0, 99.0, 20.0));
    }
}
