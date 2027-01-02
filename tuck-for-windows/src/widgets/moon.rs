//! The moon, worked out here: how far it stands from the sun (Meeus, Astronomical Algorithms, chapter 48; good to a fraction
//! of a degree), what that is called, and a drawing of it made of our own numbers.
use crate::bus::Image;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Utc};

const MONTH: f64 = 29.530_589 * 86400.0;

/// Degrees from the sun: 0 new, 90 first quarter, 180 full, 270 last quarter.
pub fn angle(at: DateTime<Utc>) -> f64 {
    let t = (at.timestamp() as f64 / 86400.0 + 2_440_587.5 - 2_451_545.0) / 36525.0;
    let d = 297.850_192 + 445_267.111_403 * t;
    let (sun, moon) = (357.529_109 + 35_999.050_29 * t, 134.963_396 + 477_198.867_505 * t);
    let s = |a: f64| a.to_radians().sin();
    (d + 6.289 * s(moon) - 2.1 * s(sun) + 1.274 * s(2.0 * d - moon) + 0.658 * s(2.0 * d) + 0.214 * s(2.0 * moon) + 0.11 * s(d)).rem_euclid(360.0)
}
fn utc(at: NaiveDateTime) -> DateTime<Utc> { Local.from_local_datetime(&at).earliest().map_or_else(|| Utc.from_utc_datetime(&at), |t| t.with_timezone(&Utc)) }

/// When it is next at this angle, to the minute.
fn next(from: DateTime<Utc>, to: f64) -> DateTime<Utc> {
    let near = |mut t: DateTime<Utc>| {
        // it runs up to 7 degrees ahead of its mean or behind: closer step by step
        for _ in 0..8 { let off = (to - angle(t) + 180.0).rem_euclid(360.0) - 180.0; t += TimeDelta::seconds((off / 360.0 * MONTH) as i64); }
        t
    };
    let t = near(from + TimeDelta::seconds(((to - angle(from)).rem_euclid(360.0) / 360.0 * MONTH) as i64));
    // asked a moment after one, that one may be the nearest
    if t < from { near(t + TimeDelta::seconds(MONTH as i64)) } else { t }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon { pub angle: f64, pub name: &'static str, /** until the day it is full; 0: today */ pub full_in: i64 }
/// By his calendar: the four that are a moment are called so all of their day.
pub fn moon(now: NaiveDateTime) -> Moon {
    let start = utc(now.date().and_hms_opt(0, 0, 0).unwrap_or(now));
    let end = start + TimeDelta::days(1);
    let has = |a: f64| next(start, a) < end;
    let a = angle(utc(now));
    let name = if has(0.0) { "New moon" } else if has(90.0) { "First quarter" } else if has(180.0) { "Full moon" } else if has(270.0) { "Last quarter" }
        else { match a { a if a < 90.0 => "Waxing crescent", a if a < 180.0 => "Waxing gibbous", a if a < 270.0 => "Waning gibbous", _ => "Waning crescent" } };
    let full: NaiveDate = next(start, 180.0).with_timezone(&Local).date_naive();
    Moon { angle: a, name, full_in: (full - now.date()).num_days().max(0) }
}

/// Dark plains and craters: where, how wide, how strong. Placed by eye, not taken from anybody's picture.
const PLAINS: [(f32, f32, f32, f32); 9] = [(-0.34, -0.42, 0.34, 0.30), (0.24, -0.40, 0.24, 0.30), (0.38, -0.08, 0.25, 0.28), (-0.52, 0.02, 0.36, 0.26), (-0.18, 0.34, 0.22, 0.20), (0.58, 0.16, 0.16, 0.22), (0.64, -0.34, 0.11, 0.26), (-0.05, -0.12, 0.16, 0.14), (0.40, 0.26, 0.13, 0.16)];
const CRATERS: [(f32, f32, f32); 14] = [(-0.10, 0.70, 0.085), (-0.32, -0.06, 0.07), (-0.60, -0.14, 0.045), (0.16, 0.44, 0.05), (0.30, 0.60, 0.06), (-0.40, 0.58, 0.05), (0.05, 0.22, 0.035), (0.62, 0.50, 0.05), (-0.05, -0.76, 0.05), (0.22, 0.80, 0.045), (-0.62, 0.42, 0.045), (0.45, -0.66, 0.04), (0.02, 0.52, 0.03), (-0.22, 0.82, 0.04)];

/// `px` wide, round, clear around it. As it stands over the northern half of the earth: growing, its right side is lit.
fn disk(px: u32, degrees: f64) -> Image {
    let (sin, cos) = (degrees.to_radians().sin() as f32, degrees.to_radians().cos() as f32);
    let r = px as f32 / 2.0;
    // a cheap grain that is the same every time
    let grain = |x: i32, y: i32| { let n = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u32; let n = (n ^ n >> 13).wrapping_mul(1_274_126_177); (n >> 24) as f32 / 255.0 - 0.5 };
    let soft = |x: f32, y: f32, f: f32| {
        let (x, y) = (x * f + 40.0, y * f + 40.0);
        let (i, j) = (x.floor(), y.floor());
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (a, b) = (ease(x - i), ease(y - j));
        let g = |u: i32, v: i32| grain(i as i32 + u, j as i32 + v);
        (g(0, 0) * (1.0 - a) + g(1, 0) * a) * (1.0 - b) + (g(0, 1) * (1.0 - a) + g(1, 1) * a) * b
    };
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    for j in 0..px { for i in 0..px {
        let (x, y) = ((i as f32 + 0.5 - r) / (r - 0.5), (j as f32 + 0.5 - r) / (r - 0.5));
        let far = x.hypot(y);
        let edge = ((1.0 - far) * (r - 0.5) + 0.5).clamp(0.0, 1.0);
        if edge <= 0.0 { out.extend_from_slice(&[0; 4]); continue; }
        let z = (1.0 - far * far).max(0.0).sqrt();
        let mut ground = 0.90 + 0.16 * soft(x, y, 5.0) + 0.12 * soft(x, y, 13.0) + 0.07 * soft(x, y, 31.0);
        for (cx, cy, w, k) in PLAINS { let d = (x - cx).hypot(y - cy) / w + 0.5 * soft(x, y, 7.0); ground -= k * (1.0 - ((d - 0.55) / 0.5).clamp(0.0, 1.0)); }
        // a crater turns one wall to the light
        let mut lean = 0.0;
        for (cx, cy, w) in CRATERS { let (dx, dy) = (x - cx, y - cy); let d = dx.hypot(dy) / w; if d < 1.25 { let wall = (1.0 - (d - 0.85).abs() / 0.4).max(0.0); lean -= dx / w * wall * 0.55 * sin.signum(); ground += 0.08 * wall; } }
        let light = x * sin - z * cos;
        let lit = ((light + 0.03) / 0.22).clamp(0.0, 1.0);
        let lit = lit * lit * (3.0 - 2.0 * lit) * (0.74 + 0.26 * light.max(0.0)) * (1.0 + lean * (1.0 - light.max(0.0) * 0.6));
        // the night side has a little light from the earth
        let v = (ground * (0.085 + 0.95 * lit)).clamp(0.0, 1.0);
        let p = |k: f32| (v * k * edge * 255.0) as u8;
        out.extend_from_slice(&[p(0.97), p(0.985), p(1.0), (edge * 255.0) as u8]);
    } }
    Image { w: px, h: px, bgra: std::sync::Arc::new(out) }
}
/// The picture of it, kept while neither its size nor its light changes.
pub fn drawn(px: u32, degrees: f64) -> Image {
    thread_local! { static LAST: std::cell::RefCell<Vec<((u32, i32), Image)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    let key = (px.clamp(8, 512), degrees.round() as i32);
    LAST.with_borrow_mut(|l| {
        if let Some(i) = l.iter().find(|i| i.0 == key) { return i.1.clone(); }
        // one for the desktop, one for the picker
        if l.len() > 1 { l.remove(0); }
        let i = disk(key.0, key.1 as f64);
        l.push((key, i.clone()));
        i
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str) -> DateTime<Utc> { Utc.from_utc_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()) }
    #[test] fn known_moons_come_when_the_almanac_says() {
        // published times, in UTC
        for (from, to, when) in [("2023-01-01 00:00", 180.0, "2023-01-06 23:08"), ("2026-02-10 00:00", 0.0, "2026-02-17 12:01"), ("2026-02-20 00:00", 180.0, "2026-03-03 11:38"), ("2026-12-12 00:00", 180.0, "2026-12-24 01:28")] {
            let off = (next(at(from), to) - at(when)).num_minutes().abs();
            assert!(off < 60, "{when}: {off} minutes off");
        }
    }
    #[test] fn the_next_one_is_never_behind_and_never_skipped() {
        let mut t = at("2026-01-01 00:00");
        for _ in 0..800 { for a in [0.0, 90.0, 180.0, 270.0] { let n = next(t, a); assert!(n >= t && n - t < TimeDelta::days(31), "{t} {a} {n}"); } t += TimeDelta::hours(11); }
    }
    #[test] fn a_month_has_every_name_and_counts_down_to_the_full_one() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let all: Vec<Moon> = (0..31).map(|n| moon((d + TimeDelta::days(n)).and_hms_opt(20, 0, 0).unwrap())).collect();
        for n in ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"] { assert!(all.iter().any(|m| m.name == n), "{n}"); }
        for m in all.windows(2) { assert!(m[0].full_in == 0 || m[1].full_in == m[0].full_in - 1, "{m:?}"); }
        assert!(all.iter().all(|m| (m.name == "Full moon") == (m.full_in == 0)));
    }
    #[test] fn the_right_side_is_lit_while_it_grows() {
        let sum = |a| { let i = disk(64, a); let side = |left: bool| (0..64 * 64).filter(|n| (n % 64 < 32) == left).map(|n| i.bgra[n * 4] as u32).sum::<u32>(); (side(true), side(false)) };
        let (l, r) = sum(90.0); assert!(r > 4 * l, "{l} {r}");
        let (l, r) = sum(270.0); assert!(l > 4 * r, "{l} {r}");
        let (l, r) = sum(180.0); assert!(l > 100_000 && r > 100_000, "{l} {r}");
        assert_eq!(disk(64, 40.0).bgra[3], 0);
    }
}
