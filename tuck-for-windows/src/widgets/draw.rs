//! How each widget looks. Everything is drawn here with our own shapes; the card fills its window exactly, so what is
//! see-through outside the round corners also lets clicks through.
use super::{Config, Feed, Kind, Sky, look::Theme, monday, next_prayer, prayer::NAMES};
use super::{lines, moon};
use crate::{bus::Image, data::settings::Page, ui::gfx::{Color, Gfx, Rect, Text}};
use chrono::{NaiveDateTime, TimeDelta, Timelike};

pub use crate::ui::material::RADIUS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { Previous, Toggle, Next, Todo(u64, bool), Habit(usize), /** one more, or one back */ Cup(bool), Turn(i32), /** it needs something first: the picker, where that is asked for */ Setup, Open(Page) }
/// Where a click does something.
pub type Hits = Vec<(Rect, Action)>;

/// The same material as the dock.
pub fn card(g: &Gfx, r: Rect, radius: f32, t: &Theme) { crate::ui::material::panel(g, r, radius, t); }

/// 5 by 7 dots; a bit for each, the leftmost highest.
const DIGITS: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [30, 1, 1, 14, 1, 1, 30], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12],
];
/// Digits and ':' in dots `p` apart. Gives the width taken.
pub fn dots(g: &Gfx, s: &str, x: f32, y: f32, p: f32, c: Color) -> f32 {
    let mut at = x;
    for ch in s.chars() {
        if ch == ':' {
            for row in [2.0, 4.0] { g.circle(at + p * 0.5, y + p * (row + 0.5), p * 0.42, c); }
            at += p * 2.0;
            continue;
        }
        let Some(d) = ch.to_digit(10) else { continue };
        for (row, bits) in DIGITS[d as usize].iter().enumerate() {
            for col in 0..5 { if bits & (16 >> col) != 0 { g.circle(at + p * (col as f32 + 0.5), y + p * (row as f32 + 0.5), p * 0.42, c); } }
        }
        at += p * 6.0;
    }
    (at - x - p).max(0.0)
}
pub fn dots_width(s: &str, p: f32) -> f32 { s.chars().map(|c| if c == ':' { 2.0 } else { 6.0 }).sum::<f32>() * p - p }

/// A small shape and a colour for each habit's row.
const SHAPES: [(&str, u32); 4] = [
    ("M12 1.6L15.1 8.5L22.6 9.3L17 14.4L18.6 21.8L12 18L5.4 21.8L7 14.4L1.4 9.3L8.9 8.5Z", 0xFFC46B),
    ("M12 1.2C16 6.4 19.8 10.4 19.8 14.8A7.8 7.8 0 0 1 4.2 14.8C4.2 10.4 8 6.4 12 1.2Z", 0x86C8FF),
    ("M12 21.6C5.4 16.8 1.8 12.8 1.8 8.4C1.8 5.2 4.2 2.8 7.2 2.8C9.2 2.8 11 3.8 12 5.6C13 3.8 14.8 2.8 16.8 2.8C19.8 2.8 22.2 5.2 22.2 8.4C22.2 12.8 18.6 16.8 12 21.6Z", 0xFF8FA8),
    ("M3.4 20.6C0.8 10.4 8 2.4 21.6 2.4C21.6 16 13.6 23.2 3.4 20.6Z", 0x93E0A6),
];
const WATER: u32 = 0x7CCBFF;

/// A print with a white edge, a little crooked. Without a picture: an empty one.
fn polaroid(g: &Gfx, i: Option<&Image>, cx: f32, cy: f32, degrees: f32, t: &Theme) {
    let r = Rect::new(cx - 56.0, cy - 68.0, 112.0, 136.0);
    let was = g.tilted(degrees, cx, cy);
    for n in 1..=5 { let n = n as f32; let s = r.inset(-n); g.rect(Rect { y: s.y + 2.0, ..s }, 3.0 + n, Color::hex(0).a(0.07)); }
    g.rect_fade(r, 3.0, Color::hex(0xFBF8F1), Color::hex(0xECE6DA), 1.0);
    let p = Rect::new(r.x + 7.0, r.y + 7.0, 98.0, 104.0);
    match i {
        Some(i) => g.image(i, p, 1.0, 1.0),
        None => g.rect_fade(p, 1.0, t.foot.mix(t.accent, 0.25), t.top.mix(t.accent, 0.10), 1.0),
    }
    g.outline(p, 1.0, 0.75, Color::hex(0).a(0.18));
    g.back(was);
}
/// A glass, `full` 0..1.
fn glass(g: &Gfx, cx: f32, top: f32, full: f32, t: &Theme) {
    let (h, wide, slim) = (64.0, 25.0, 18.0);
    // half its width at a height, 0 at the top
    let half = |y: f32, less: f32| wide + (slim - wide) * y / h - less;
    let side = |y: f32, less: f32| [(cx - half(y, less), top + y), (cx + half(y, less), top + y)];
    let body = |from: f32, to: f32, less: f32| { let (a, b) = (side(from, less), side(to, less)); [a[0], a[1], b[1], b[0]] };
    g.corners(&body(0.0, h, 0.0), t.ink.a(0.10));
    if full > 0.0 {
        let from = 6.0 + (h - 10.0) * (1.0 - full.min(1.0));
        let c = Color::hex(WATER);
        g.corners(&body(from, h - 3.5, 3.5), c.a(0.88));
        // lighter where the light comes in, and its surface
        g.corners(&[(cx - half(from, 3.5), top + from), (cx - half(from, 11.0), top + from), (cx - half(h - 3.5, 9.0), top + h - 3.5), (cx - half(h - 3.5, 3.5), top + h - 3.5)], Color::hex(0xFFFFFF).a(0.20));
        let w = half(from, 3.5); g.line((cx - w, top + from), (cx + w, top + from), 1.6, Color::hex(0xFFFFFF).a(0.75));
    }
    let edge = t.ink.a(0.62);
    let (a, b) = (side(0.0, 0.0), side(h, 0.0));
    for (p, q) in [(a[0], b[0]), (a[1], b[1]), (b[0], b[1])] { g.line(p, q, 1.6, edge); }
    for p in [a[0], a[1], b[0], b[1]] { g.circle(p.0, p.1, 0.8, edge); }
}
/// A round button with minus or plus.
fn step(g: &Gfx, x: f32, y: f32, more: bool, t: &Theme) {
    g.circle(x, y, 9.0, t.ink.a(0.14));
    g.line((x - 3.6, y), (x + 3.6, y), 1.5, t.ink); if more { g.line((x, y - 3.6), (x, y + 3.6), 1.5, t.ink); }
}
fn bar(g: &Gfx, r: Rect, at: f32, t: &Theme) { g.rect(r, r.h / 2.0, t.ink.a(0.22)); if at > 0.0 { g.rect(Rect { w: (r.w * at.min(1.0)).max(r.h), ..r }, r.h / 2.0, t.ink); } }

fn head(g: &Gfx, r: Rect, s: &str, t: &Theme) { g.text(s, Rect::new(r.x + 14.0, r.y + 8.0, r.w - 28.0, 20.0), Text::new(12.0, t.dim).medium()); }

fn sky(g: &Gfx, x: f32, y: f32, s: Sky, day: bool, t: &Theme) {
    let white = Color::hex(0xFFFFFF);
    let cloud = |x: f32, y: f32| { let c = white.mix(t.foot, 0.12); g.circle(x - 7.0, y + 3.0, 6.0, c); g.circle(x + 1.0, y - 1.0, 9.0, c); g.circle(x + 9.0, y + 3.0, 6.0, c); g.rect(Rect::new(x - 7.0, y + 3.0, 16.0, 6.0), 0.0, c); };
    let orb = |x: f32, y: f32, r: f32| {
        g.circle(x, y, r, if day { Color::hex(0xFFCF4D) } else { Color::hex(0xD9DEFF) });
        if !day { g.circle(x + r * 0.45, y - r * 0.3, r * 0.8, t.top); }
    };
    match s {
        Sky::Clear => orb(x, y, 10.0),
        Sky::Partly => { orb(x + 6.0, y - 6.0, 8.0); cloud(x - 2.0, y + 2.0); }
        Sky::Cloudy => cloud(x, y),
        Sky::Fog => for n in 0..3 { g.line((x - 12.0 + n as f32 * 2.0, y - 6.0 + n as f32 * 6.0), (x + 10.0 + n as f32 * 2.0, y - 6.0 + n as f32 * 6.0), 2.5, t.dim); },
        Sky::Rain | Sky::Storm | Sky::Snow => {
            cloud(x, y - 4.0);
            for n in -1..=1 {
                let at = x + n as f32 * 7.0;
                match s { Sky::Snow => g.circle(at, y + 11.0, 1.8, white), Sky::Storm => g.line((at + 2.0, y + 8.0), (at - 2.0, y + 14.0), 2.0, Color::hex(0xFFCF4D)), _ => g.line((at + 1.0, y + 8.0), (at - 2.0, y + 13.0), 2.0, t.accent) }
            }
        }
    }
}

pub fn widget(g: &Gfx, k: Kind, r: Rect, t: &Theme, f: &Feed, c: &Config, now: NaiveDateTime, clock24: bool) -> Hits {
    let mut hits = Hits::new();
    // prints lie on the wallpaper itself
    if k != Kind::Photos { card(g, r, RADIUS, t); }
    let (x, y) = (r.x + 14.0, r.y);
    let wide = r.w - 28.0;
    let today = now.date();
    match k {
        Kind::Clock => {
            let h = if clock24 { now.hour() } else { (now.hour() + 11) % 12 + 1 };
            let s = if clock24 { format!("{h:02}:{:02}", now.minute()) } else { format!("{h}:{:02}", now.minute()) };
            dots(g, &s, r.cx() - dots_width(&s, 7.0) / 2.0, y + 17.0, 7.0, t.ink);
            g.text(&now.format("%A %-d %B").to_string(), Rect::new(x, y + 74.0, wide, 22.0), Text::new(13.0, t.dim).center());
        }
        Kind::Playing => match &f.song {
            None => {
                head(g, r, "Now playing", t);
                g.text("Nothing is playing", Rect::new(x, y + 48.0, wide, 24.0), Text::new(14.0, t.dim).center());
            }
            Some(s) => {
                let art = Rect::new(x, y + 12.0, 44.0, 44.0);
                g.rect(art, 9.0, t.accent.a(0.35));
                match &s.cover { Some(i) => g.image(i, art, 9.0, 1.0), None => { g.circle(art.cx(), art.cy(), 9.0, t.ink.a(0.8)); g.circle(art.cx(), art.cy(), 3.0, t.foot); } }
                let tx = x + 54.0;
                g.text(&s.title, Rect::new(tx, y + 15.0, wide - 54.0, 20.0), Text::new(13.0, t.ink).bold());
                g.text(&s.artist, Rect::new(tx, y + 34.0, wide - 54.0, 18.0), Text::new(12.0, t.dim));
                if let Some(l) = &s.line { let two = g.lines(l, wide, Text::new(13.0, t.accent).medium()) > 1; g.text(l, Rect::new(x, y + if two { 62.0 } else { 70.0 }, wide, if two { 36.0 } else { 20.0 }), Text::new(13.0, t.accent).medium().center().lines(if two { 2 } else { 1 })); }
                if let Some(at) = s.at { bar(g, Rect::new(x, y + 113.0, wide, 3.0), at, t); }
                for (n, a) in [Action::Previous, Action::Toggle, Action::Next].into_iter().enumerate() {
                    let at = Rect::new(r.cx() - 62.0 + n as f32 * 44.0, y + 128.0, 36.0, 28.0);
                    buttons(g, a, at.cx(), at.cy(), s.playing, t.ink);
                    hits.push((at, a));
                }
            }
        },
        Kind::Todo => {
            let left = f.todo.iter().filter(|i| !i.2).count();
            head(g, r, &if left == 0 { "To-do".into() } else { format!("To-do · {left} left") }, t);
            if f.todo.is_empty() { g.text("Nothing on the list", Rect::new(x, y + 70.0, wide, 22.0), Text::new(14.0, t.dim).center()); hits.push((r, Action::Open(Page::Todo))); }
            // open ones first, in his order
            let mut items: Vec<_> = f.todo.iter().collect();
            items.sort_by_key(|i| i.2);
            for (n, (id, text, done)) in items.into_iter().take(5).enumerate() {
                let at = y + 34.0 + n as f32 * 25.0;
                let (cx, cy) = (x + 7.0, at + 11.0);
                if *done { g.circle(cx, cy, 7.0, t.accent); g.line((cx - 3.2, cy), (cx - 0.8, cy + 2.6), 1.6, t.top); g.line((cx - 0.8, cy + 2.6), (cx + 3.4, cy - 2.4), 1.6, t.top); }
                else { g.ring(cx, cy, 6.3, 1.4, 1.0, t.dim); }
                g.text(text, Rect::new(x + 22.0, at, wide - 22.0, 22.0), Text::new(13.0, if *done { t.dim.a(0.7) } else { t.ink }));
                hits.push((Rect::new(x - 4.0, at, 24.0, 23.0), Action::Todo(*id, !*done)));
            }
        }
        Kind::Habits => {
            head(g, r, "This week", t);
            let first = x + 86.0;
            let step = (wide - 86.0 - 10.0) / 6.0;
            let day0 = monday(today);
            for d in 0..7 {
                let day = day0 + TimeDelta::days(d);
                let letter = &"MTWTFSS"[d as usize..d as usize + 1];
                g.text(letter, Rect::new(first + d as f32 * step - 6.0, y + 8.0, 22.0, 20.0), Text::new(11.0, if day == today { t.ink } else { t.dim.a(0.6) }).bold().center());
            }
            if c.habits.is_empty() { g.text("Add a habit", Rect::new(x, y + 58.0, wide, 22.0), Text::new(13.0, t.dim).center()); hits.push((r, Action::Setup)); }
            for (n, h) in c.habits.iter().take(4).enumerate() {
                let at = y + 34.0 + n as f32 * 22.0;
                g.text(&h.name, Rect::new(x, at, 82.0, 20.0), Text::new(12.0, t.ink));
                for d in 0..7 {
                    let day = day0 + TimeDelta::days(d);
                    let cx = first + d as f32 * step + 5.0;
                    let dot = Rect::new(cx - 5.5, at + 4.5, 11.0, 11.0);
                    let (shape, own) = SHAPES[n % SHAPES.len()];
                    let c = if h.done.contains(&day) { Color::hex(own) } else { t.ink.a(if day > today { 0.09 } else if day == today { 0.34 } else { 0.18 }) };
                    g.svg(shape, cx, dot.cy(), 13.0, c);
                    if day == today { hits.push((dot.inset(-4.0), Action::Habit(n))); }
                }
            }
        }
        Kind::Prayer => {
            let next = next_prayer(&f.prayers, now);
            // after Isha the card turns to tomorrow
            let shown = next.map_or(today, |p| p.1.date());
            head(g, r, if shown == today { "Prayers" } else { "Prayers · tomorrow" }, t);
            match f.prayers.iter().find(|d| d.0 == shown) {
                None => { g.text(if f.somewhere { "No times yet" } else { "Choose your city" }, Rect::new(x, y + 72.0, wide, 22.0), Text::new(13.0, t.dim).center()); if !f.somewhere { hits.push((r, Action::Open(Page::Weather))); } }
                Some((_, times)) => for (n, at) in times.iter().enumerate() {
                    let row = Rect::new(r.x + 7.0, y + 32.0 + n as f32 * 26.0, r.w - 14.0, 24.0);
                    let is_next = next.is_some_and(|p| p.0 == n && p.1.date() == shown);
                    if is_next { g.rect(row, 8.0, t.accent.a(0.28)); }
                    let past = shown.and_time(*at) <= now;
                    let ink = if past { t.dim.a(0.85) } else { t.ink };
                    g.text(NAMES[n], Rect::new(x, row.y, wide, row.h), Text::new(13.0, ink));
                    let h = if clock24 { at.hour() } else { (at.hour() + 11) % 12 + 1 };
                    g.text(&format!("{h}:{:02}", at.minute()), Rect::new(x, row.y, wide, row.h), Text::new(13.0, ink).medium().end());
                },
            }
        }
        Kind::Countdown => match &c.countdown {
            None => { g.text("Count down to a day", Rect::new(x, y + 50.0, wide, 48.0), Text::new(12.0, t.dim).lines(3).center()); hits.push((r, Action::Setup)); }
            Some(cd) => {
                let days = (cd.date - today).num_days();
                let s = days.unsigned_abs().to_string();
                let p = (wide / dots_width(&s, 1.0)).min(6.0);
                dots(g, &s, r.cx() - dots_width(&s, p) / 2.0, y + 28.0 + (6.0 - p) * 3.5, p, t.ink);
                let unit = match days { 0 => "today", 1 => "day", -1 => "day ago", d if d > 0 => "days", _ => "days ago" };
                g.text(unit, Rect::new(x, y + 80.0, wide, 18.0), Text::new(11.0, t.dim).center());
                g.text(&cd.name, Rect::new(r.x + 8.0, y + 106.0, r.w - 16.0, 24.0), Text::new(13.0, t.accent).medium().center());
            }
        },
        Kind::Photos => {
            if let [one] = &f.photos[..] { polaroid(g, Some(one), r.cx(), y + 90.0, -5.0, t); }
            else { polaroid(g, f.photos.first(), r.x + 74.0, y + 84.0, -8.0, t); polaroid(g, f.photos.get(1), r.x + 153.0, y + 103.0, 6.0, t); }
            if f.photos.is_empty() {
                let s = if c.photos.is_none() { "Add photos" } else { "No pictures there" };
                let w = g.measure(s, Text::new(12.0, t.ink).medium()) + 22.0;
                let p = Rect::new(r.cx() - w / 2.0, y + 82.0, w, 24.0);
                g.rect(p, 12.0, t.top.mix(t.foot, 0.4)); g.text(s, p, Text::new(12.0, t.ink).medium().center());
                hits.push((r, Action::Setup));
            }
        }
        Kind::Pictures => {
            if f.newest.is_empty() { g.text(if c.photos.is_none() { "Choose a folder" } else { "No pictures there" }, Rect::new(x, y + 62.0, wide, 22.0), Text::new(13.0, t.dim).center()); hits.push((r, Action::Setup)); }
            // a large one, and two beside it
            let a = r.inset(8.0);
            let (big, small) = if f.newest.len() > 1 { (Rect { w: a.w * 0.58, ..a }, Rect::new(a.x + a.w * 0.58 + 6.0, a.y, a.w * 0.42 - 6.0, a.h)) } else { (a, a) };
            if let Some(p) = f.newest.first() { g.image(p, big, RADIUS - 8.0, 1.0); }
            let h = if f.newest.len() > 2 { (small.h - 6.0) / 2.0 } else { small.h };
            for (n, p) in f.newest.iter().skip(1).take(2).enumerate() { g.image(p, Rect::new(small.x, small.y + n as f32 * (h + 6.0), small.w, h), RADIUS - 8.0, 1.0); }
        }
        Kind::Moon => {
            let m = moon::moon(now);
            let d = Rect::new(r.cx() - 37.0, y + 14.0, 74.0, 74.0);
            g.image(&moon::drawn((d.w * g.scale).round() as u32, m.angle), d, 37.0, 1.0);
            g.text(m.name, Rect::new(r.x + 4.0, y + 98.0, r.w - 8.0, 18.0), Text::new(11.5, t.ink).medium().center());
            let s = match m.full_in { 0 => "Tonight".into(), 1 => "Full tomorrow".into(), n => format!("Full in {n} days") };
            g.text(&s, Rect::new(r.x + 4.0, y + 116.0, r.w - 8.0, 16.0), Text::new(11.0, t.dim).center());
        }
        Kind::Water => {
            let (n, goal) = (c.water.on(today), c.water.goal.max(1));
            glass(g, r.cx(), y + 20.0, n as f32 / goal as f32, t);
            g.text(&format!("{n} of {goal} cups"), Rect::new(r.x + 4.0, y + 98.0, r.w - 8.0, 18.0), Text::new(12.0, t.ink).medium().center());
            g.text(if n >= goal { "Enough for today" } else { "Water today" }, Rect::new(r.x + 4.0, y + 116.0, r.w - 8.0, 16.0), Text::new(11.0, t.dim).center());
            // one too many can be taken back
            if n > 0 { let b = (r.x + 18.0, y + 18.0); step(g, b.0, b.1, false, t); hits.push((Rect::new(b.0 - 12.0, b.1 - 12.0, 24.0, 24.0), Action::Cup(false))); }
            hits.push((Rect::new(r.x + 20.0, y + 14.0, r.w - 40.0, 78.0), Action::Cup(true)));
        }
        Kind::Note => {
            head(g, r, "Note", t);
            match f.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                None => g.text("Write a note", Rect::new(x, y + 54.0, wide, 22.0), Text::new(13.0, t.dim).center()),
                // each line of his on its own, as many as there is room for
                Some(n) => {
                    let mut left = 4;
                    for l in n.lines().map(str::trim).filter(|l| !l.is_empty()) {
                        if left == 0 { break; }
                        let k = g.lines(l, wide, Text::new(13.0, t.ink)).clamp(1, left);
                        g.text(l, Rect::new(x, y + 32.0 + (4 - left) as f32 * 21.0, wide, k as f32 * 21.0), Text::new(13.0, t.ink).lines(k));
                        left -= k;
                    }
                }
            }
            hits.push((r, Action::Open(Page::Notes)));
        }
        Kind::Reading => match &c.book {
            None => { head(g, r, "Reading", t); g.text("Add your book", Rect::new(x, y + 46.0, wide, 22.0), Text::new(13.0, t.dim).center()); hits.push((r, Action::Setup)); }
            Some(b) => {
                let k = Rect::new(x, y + 14.0, 56.0, 80.0);
                g.rect_fade(k, 5.0, t.accent.mix(t.foot, 0.25), t.accent.mix(t.top, 0.62), 1.0);
                g.rect(Rect::new(k.x + 4.0, k.y, 1.0, k.h), 0.0, Color::hex(0).a(0.25));
                g.text(&b.name, Rect::new(k.x + 9.0, k.y + 6.0, k.w - 13.0, 44.0), Text::new(9.0, Color::hex(0xFFFFFF)).bold().lines(4));
                let tx = k.right() + 14.0; let w = r.right() - 14.0 - tx;
                g.text(&b.name, Rect::new(tx, y + 14.0, w, 20.0), Text::new(13.0, t.ink).bold());
                bar(g, Rect::new(tx, y + 48.0, w, 3.0), if b.pages > 0 { b.page as f32 / b.pages as f32 } else { 0.0 }, t);
                g.text(&if b.pages > 0 && b.page >= b.pages { "Finished".to_string() } else { format!("Page {} of {}", b.page, b.pages) }, Rect::new(tx, y + 66.0, w - 48.0, 20.0), Text::new(11.0, t.dim));
                for (n, more) in [(0.0, false), (1.0, true)] { let b = (r.right() - 47.0 + n * 24.0, y + 76.0); step(g, b.0, b.1, more, t); hits.push((Rect::new(b.0 - 12.0, b.1 - 12.0, 24.0, 24.0), Action::Turn(if more { 1 } else { -1 }))); }
            }
        },
        Kind::Line => { let s = Text::new(15.0, t.ink).medium().center(); let two = g.lines(lines::of(today), wide, s) > 1; g.text(lines::of(today), Rect::new(x, r.cy() - if two { 22.0 } else { 12.0 }, wide, if two { 44.0 } else { 24.0 }), s.lines(if two { 2 } else { 1 })); }
        Kind::Weather => match &f.weather {
            None => { g.text("Choose your city", Rect::new(x, y + 50.0, wide, 48.0), Text::new(12.0, t.dim).lines(3).center()); hits.push((r, Action::Open(Page::Weather))); }
            Some(w) => {
                sky(g, r.cx(), y + 36.0, w.sky, w.day, t);
                g.text(&format!("{:.0}°", w.temp), Rect::new(r.x, y + 58.0, r.w, 34.0), Text::new(28.0, t.ink).medium().center());
                g.text(&format!("{:.0}° / {:.0}°", w.max, w.min), Rect::new(r.x, y + 96.0, r.w, 18.0), Text::new(11.0, t.dim).center());
                g.text(&w.city, Rect::new(r.x + 8.0, y + 116.0, r.w - 16.0, 18.0), Text::new(12.0, t.accent).center());
            }
        },
    }
    hits
}

fn buttons(g: &Gfx, a: Action, x: f32, y: f32, playing: bool, c: Color) {
    // a triangle out of lines that thin to the point
    let tri = |x: f32, dir: f32| { let mut i = 0.0; while i < 9.0 { let h = 6.0 * (1.0 - i / 9.0); g.rect(Rect::new(x + dir * i - 0.5, y - h, 1.0, 2.0 * h), 0.0, c); i += 1.0; } };
    let bar = |x: f32, w: f32| g.rect(Rect::new(x, y - 6.0, w, 12.0), 1.0, c);
    match a {
        Action::Toggle if playing => { bar(x - 5.0, 3.5); bar(x + 1.5, 3.5); }
        Action::Toggle => tri(x - 4.0, 1.0),
        Action::Next => { tri(x - 6.0, 1.0); bar(x + 4.0, 2.5); }
        Action::Previous => { tri(x + 6.0, -1.0); bar(x - 6.5, 2.5); }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Habit, Song, look::{self, Look}};
    #[test] fn every_widget_leaves_its_corners_to_the_desktop_and_takes_clicks_only_inside() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(19, 0, 0).unwrap();
        let f = Feed { song: Some(Song { title: "a".into(), line: Some("b".into()), ..Default::default() }), todo: vec![(1, "x".into(), false)], ..Default::default() };
        let c = Config { habits: vec![Habit { name: "Read".into(), done: vec![] }], ..Default::default() };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for k in Kind::ALL {
                let (w, h) = k.size();
                let g = Gfx::offscreen(w, h, scale).unwrap();
                g.begin();
                let hits = widget(&g, k, Rect::new(0.0, 0.0, w, h), &look::of(Look::Black, None), &f, &c, now, true);
                g.present().unwrap();
                let (pw, ph, p) = g.pixels().unwrap();
                for (x, y) in [(0, 0), (pw - 1, 0), (0, ph - 1), (pw - 1, ph - 1)] { assert_eq!(p[((y * pw + x) * 4 + 3) as usize], 0, "{k:?} {scale}"); }
                assert!(p[((ph / 2 * pw + pw / 2) * 4 + 3) as usize] == 255);
                for (r, _) in hits { assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= w && r.bottom() <= h, "{k:?} {r:?}"); }
            }
        }
    }
}
