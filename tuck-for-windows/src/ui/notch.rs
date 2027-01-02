//! The notch: a black tab that grows out of the screen's top edge. Its shape, its shadow and tint, the row of icons and
//! the figures made of dots. What it does is in `island`, which draws either this or the floating island.
//! The outline (a concave shoulder, a round foot) is the idea of `NotchShape` in DynamicNotchKit (MIT), see
//! THIRD-PARTY-NOTICES.md; drawn here with our own curves.
use super::{gfx::*, kit::color::*};
use crate::{bus::Image, data::settings::{Page, Settings}};
use tiny_skia::{Path, PathBuilder};

/// At rest.
pub const TAB: f32 = 22.0;
/// Narrower it never is; with both shoulders 128.
pub const NARROW: f32 = 116.0;
pub const WIDE: f32 = 380.0;
/// The row of icons, and what is left free at the sides and under a page.
pub const HEAD: f32 = 44.0;
pub const SIDE: f32 = 18.0;
pub const FOOT: f32 = 16.0;
/// One icon in the row.
pub const SLOT: f32 = 30.0;
/// So many pages have an icon of their own; the last place is the four dots'.
pub const PLACES: usize = 9;
/// The shadow reaches this far.
pub const SHADE: f32 = 30.0;
/// The line of a song takes at most this much of the tab.
pub const LINE_MOST: f32 = 280.0;
/// Where nothing gives it a colour.
pub const QUIET: Color = Color::hex(0x24252E);

/// 0 at rest, 1 when it is as high as a page.
fn open(h: f32) -> f32 { ((h - TAB) / 60.0).clamp(0.0, 1.0) }
/// How round the foot is, and how wide a shoulder.
pub fn round(h: f32) -> f32 { (8.0 + 16.0 * open(h)).min(h / 2.0) }
pub fn shoulder(h: f32) -> f32 { (6.0 + 6.0 * open(h)).min(h / 2.0) }

fn outline(r: Rect) -> Option<Path> {
    if !(r.w > 1.0 && r.h > 1.0) { return None; }
    let (s, q) = (shoulder(r.h), round(r.h).min(r.w / 2.0));
    const K: f32 = 0.5523;
    let (x, y, x1, y1) = (r.x, r.y, r.right(), r.bottom());
    let mut p = PathBuilder::new();
    p.move_to(x - s, y);
    p.line_to(x1 + s, y);
    p.cubic_to(x1 + s - K * s, y, x1, y + s - K * s, x1, y + s);
    p.line_to(x1, y1 - q);
    p.cubic_to(x1, y1 - q + K * q, x1 - q + K * q, y1, x1 - q, y1);
    p.line_to(x + q, y1);
    p.cubic_to(x + q - K * q, y1, x, y1 - q + K * q, x, y1 - q);
    p.line_to(x, y + s);
    p.cubic_to(x, y + s - K * s, x - s + K * s, y, x - s, y);
    p.close();
    p.finish()
}
/// Is the mouse on it? Beside the tab, on the shoulders too, a click belongs to what is below.
pub fn on(r: Rect, x: f32, y: f32) -> bool {
    if !r.contains(x, y) { return false; }
    let q = round(r.h).min(r.w / 2.0);
    let dx = (r.x + q - x).max(x - (r.right() - q)).max(0.0);
    let dy = (y - (r.bottom() - q)).max(0.0);
    dx * dx + dy * dy <= q * q
}

const LAYERS: usize = 18;
const REACH: f32 = LAYERS as f32 * 1.5;
/// How dark the shadow is at this distance: every layer that reaches so far, one over the other.
fn shadow(d: f32, k: f32) -> f32 {
    1.0 - (0..LAYERS).map(|n| { let far = 1.0 - n as f32 / LAYERS as f32; 1.0 - 0.045 * far * far * k * (n as f32 * 1.5 - d + 0.5).clamp(0.0, 1.0) }).product::<f32>()
}
/// The body: black at the edge, the tint at its foot, a soft shadow around it. The tab at rest is only black.
pub fn body(g: &Gfx, r: Rect, tint: Color) {
    let k = open(r.h);
    if k > 0.02 {
        // as eighteen faint layers, each a little wider, would add up; painted one by one they took most of the time of a picture
        let q = round(r.h).min(r.w / 2.0);
        g.halo(Rect::new(r.x, r.y - 60.0, r.w, r.h + 64.0), q, REACH, Rect::new(r.x, r.y - 60.0, r.w, r.h + 60.0 - q), |d| shadow(d, k));
    }
    let Some(p) = outline(r) else { return };
    let q = round(r.h).min(r.w / 2.0);
    if k > 0.02 { g.shade_wide(&p, r, BLACK, BLACK.mix(tint, k), 0.3, (r.x + q, r.right() - q)); } else { g.shape(&p, BLACK); }
}
/// Everything until `unclip` stays inside it.
pub fn clip(g: &Gfx, r: Rect) { if let Some(p) = outline(r) { g.push(p, tiny_skia::FillRule::Winding); } else { g.clip(r, 0.0, 1.0); } }

// ---------------------------------------------------------------- its colour

fn light(c: Color) -> f32 { let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }; 0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2) }
/// The picture's own colour, dark enough for white and grey letters on it. A grey picture stays grey.
pub fn tint(i: &Image) -> Color {
    let mut sum = [0.0f32; 4];
    let step = ((i.w * i.h) as usize / 1500).max(1);
    for p in i.bgra.chunks_exact(4).step_by(step) {
        if p[3] < 128 { continue; }
        let (r, g, b) = (p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        // a colourful spot says more than a large grey wall
        let w = 0.02 + (most - least) * (most - least);
        sum[0] += r * w; sum[1] += g * w; sum[2] += b * w; sum[3] += w;
    }
    if sum[3] <= 0.0 { return QUIET; }
    dark(Color(sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], 1.0))
}
/// The same colour at the depth all tints have.
pub fn dark(c: Color) -> Color {
    let mean = (c.0 + c.1 + c.2) / 3.0;
    // a little more of the colour than of its grey, or the dark version is mud
    let more = |v: f32| (mean + (v - mean) * 1.25).clamp(0.0, 1.0);
    let c = Color(more(c.0), more(c.1), more(c.2), 1.0);
    let (mut a, mut b) = (0.0, 1.0);
    for _ in 0..12 { let m = (a + b) / 2.0; if light(Color(c.0 * m, c.1 * m, c.2 * m, 1.0)) > 0.042 { b = m } else { a = m } }
    Color(c.0 * a, c.1 * a, c.2 * a, 1.0)
}
/// A colour for a name: the same every time, for a sender without a picture.
pub fn of_name(s: &str) -> Color {
    const ALL: [u32; 7] = [0x4F7BD9, 0x2F9E77, 0xC9563C, 0x8B5BD1, 0xC98A2B, 0xC44F86, 0x2C93A8];
    Color::hex(ALL[s.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % ALL.len()])
}
/// The first letter of a name.
pub fn letter(s: &str) -> String { s.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default() }

// ---------------------------------------------------------------- the row of icons

/// The pages with an icon in the row, and those behind the four dots. A call's icon takes one place.
pub fn split(s: &Settings, call: bool) -> (Vec<Page>, Vec<Page>) {
    let mut all: Vec<Page> = s.shown().collect();
    let rest = all.split_off(all.len().min(PLACES - call as usize));
    (all, rest)
}
/// The page's line icon; `DOTS` is the last one.
pub fn glyph(p: Page) -> char {
    match p {
        Page::Home => '\u{E001}', Page::Media => '\u{E002}', Page::Notices => '\u{E003}', Page::Control => '\u{E004}', Page::Calendar => '\u{E005}', Page::Weather => '\u{E006}', Page::Timers => '\u{E007}',
        Page::Todo => '\u{E008}', Page::Notes => '\u{E009}', Page::Clipboard => '\u{E00A}', Page::Shelf => '\u{E00B}', Page::Apps => '\u{E00C}', Page::Claude => '\u{E00D}',
    }
}
pub const DOTS: char = '\u{E00E}';
pub const CALL: char = '\u{E019}';

// ---------------------------------------------------------------- figures made of dots

/// Five wide and seven high, a row to a number, the left dot is 16.
const FIGURES: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14], [30, 1, 1, 14, 16, 16, 31], [30, 1, 1, 14, 1, 1, 30], [17, 17, 17, 31, 1, 1, 1],
    [31, 16, 16, 30, 1, 1, 30], [14, 16, 16, 30, 17, 17, 14], [31, 1, 1, 2, 4, 4, 4], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 1, 14],
];
fn figure(c: char) -> Option<(usize, [u8; 7])> {
    match c { '0'..='9' => Some((5, FIGURES[c as usize - '0' as usize])), ':' => Some((1, [0, 0, 1, 0, 1, 0, 0])), '.' => Some((1, [0, 0, 0, 0, 0, 0, 1])), _ => None }
}
/// A time in dots, in the middle of `r`; the dots that are not lit are only just there.
pub fn dots(g: &Gfx, s: &str, r: Rect, c: Color) {
    let all: Vec<_> = s.chars().filter_map(figure).collect();
    let wide = all.iter().map(|f| f.0 + 1).sum::<usize>().saturating_sub(1);
    if wide == 0 { return; }
    // whole pixels from dot to dot, or some are sharp and some are not
    let k = g.scale;
    let step = ((r.h / 7.0).min(r.w / wide as f32) * k).floor().max(2.0) / k;
    let (mut x, y) = (((r.cx() - step * wide as f32 / 2.0) * k).round() / k, ((r.cy() - step * 3.5) * k).round() / k);
    for (n, rows) in all {
        for col in 0..n { for (row, bits) in rows.iter().enumerate() {
            let on = bits >> (n - 1 - col) & 1 == 1;
            // the colon stands free
            if !on && n == 1 { continue; }
            g.circle(x + step * (col as f32 + 0.5), y + step * (row as f32 + 0.5), step * if on { 0.41 } else { 0.27 }, if on { c } else { c.a(0.10) });
        } }
        x += step * (n as f32 + 1.0);
    }
}

#[cfg(test)]
mod tests {
    #[test] fn the_shadow_is_what_eighteen_layers_were() {
        for scale in [1.0, 1.5] {
            let shot = |f: &dyn Fn(&Gfx)| { let g = Gfx::offscreen(460.0, 420.0, scale).unwrap(); g.begin(); f(&g); g.present().unwrap(); g.pixels().unwrap() };
            let (r, tint) = (Rect::new(40.0, 0.0, 380.0, 340.0), Color::hex(0x24252E));
            let new = shot(&|g| body(g, r, tint));
            let old = shot(&|g| {
                for n in 0..18 { let d = n as f32 * 1.5; let far = 1.0 - n as f32 / 18.0; g.rect(Rect::new(r.x - d, r.y - 60.0, r.w + 2.0 * d, r.h + 64.0 + d), round(r.h) + d, BLACK.a(0.045 * far * far)); }
                g.shade(&outline(r).unwrap(), r, BLACK, BLACK.mix(tint, 1.0), 0.3);
            });
            let worst = new.2.iter().zip(&old.2).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 8, "scale {scale}: {worst} of 255");
        }
    }
    use super::*;
    #[test] fn clicks_beside_it_go_through() {
        let r = Rect::new(100.0, 0.0, 120.0, TAB);
        assert!(on(r, 160.0, 0.0) && on(r, 101.0, 1.0) && on(r, 219.0, 2.0), "square at the edge");
        assert!(!on(r, 98.0, 1.0) && !on(r, 223.0, 0.5), "a shoulder is not it");
        assert!(!on(r, 100.5, 21.5) && !on(r, 160.0, 22.5), "round at the foot");
    }
    #[test] fn it_touches_the_edge_and_leans_out_there() {
        let g = Gfx::offscreen(200.0, 60.0, 2.0).unwrap();
        g.begin(); body(&g, Rect::new(50.0, 0.0, 100.0, TAB), QUIET); g.present().unwrap();
        let (w, _, p) = g.pixels().unwrap();
        let a = |x: u32, y: u32| p[((y * w + x) * 4 + 3) as usize];
        assert_eq!((a(200, 0), a(100, 0), a(101, 20)), (255, 255, 255));
        assert!(a(94, 0) > 150 && a(94, 6) < 20, "the shoulder ends soon");
        assert!(a(200, 43) == 255 && a(200, 44) == 0, "no shadow at rest");
    }
    #[test] fn tints_are_dark_enough_for_words() {
        let one = |b: u8, g: u8, r: u8| Image { w: 2, h: 2, bgra: std::sync::Arc::new([b, g, r, 255].repeat(4)) };
        for i in [one(0, 0, 255), one(0, 255, 255), one(255, 255, 255), one(0, 0, 0), one(200, 40, 90)] { let l = light(tint(&i)); assert!(l <= 0.045, "{l}"); }
        let red = tint(&one(0, 0, 255)); assert!(red.0 > 0.4 && red.1 < 0.05);
        assert_eq!(tint(&Image { w: 0, h: 0, bgra: Default::default() }), QUIET);
    }
    #[test] fn every_page_is_in_the_row_or_behind_the_dots() {
        let mut s = Settings::default();
        assert_eq!(split(&s, true).0.len(), PLACES - 1);
        let (a, b) = split(&s, false);
        assert!(a.len() == PLACES && a.len() + b.len() == Page::ALL.len());
        assert!(SLOT * (PLACES + 1) as f32 <= WIDE - 2.0 * SIDE - 36.0, "and the time beside it");
        for p in s.pages.iter_mut().skip(4) { p.shown = false; }
        assert_eq!((split(&s, false).0.len(), split(&s, false).1.len()), (4, 0));
        for p in Page::ALL { assert!(super::super::icons::shape(glyph(p)).is_some()); }
        assert!(super::super::icons::shape(DOTS).is_some());
    }
    #[test] fn figures_in_dots() {
        assert!("0123456789:.".chars().all(|c| figure(c).is_some_and(|f| f.1.iter().all(|r| *r < 1 << f.0))));
        assert!(figure('a').is_none());
        assert_eq!((letter("  sara"), letter("عمر"), letter("..")), ("S".into(), "ع".into(), String::new()));
        assert_eq!(of_name("Sara"), of_name("Sara"));
    }
}
