//! How Tuck looks. Translated shape by shape from Tuck Island by amir-azzam, `extension/shell/tuckArt.js`
//! (https://github.com/amir-azzam/TuckIsland, GPL-3.0-or-later): same numbers, colours and layers, Cairo to Direct2D.
//! Everything is in stage units: the pill is 28 high and ends at 148.
use crate::{core::tuck::{mix, smooth, Effect, Kind, Tuck, CHAIR, FLOOR, HOME, K, KNOB, LAMP, RIM, RUNNER, STAGE}, ui::{gfx::Color, paint::Pen}};
pub mod desk;
pub use desk::paint as paint_free;
use std::f64::consts::{FRAC_PI_2 as QUARTER, PI};

const UPPER_ARM: f64 = 3.6;
const FOREARM: f64 = 4.2;
const REACH: f64 = 7.45;
const ARM_STEPS: usize = 18;
const TAIL_STEPS: usize = 8;
const TAIL_RADII: [f64; 4] = [4.2, 3.6, 2.5, 1.4];
const CHAIR_GONE: f64 = 52.0;
const LIGHT_LAYERS: usize = 6;
const COVER_PANELS: usize = 4;

type P = (f64, f64);
const fn hex(v: u32) -> Color { Color::hex(v) }
const INK: Color = hex(0x000000); const WHITE: Color = hex(0xFFFFFF); const FACE: Color = hex(0xF5F5F7); const FACE_WARM: Color = hex(0xFFF6E4); const SHADE: Color = hex(0xDCE1E8); const SHADE_WARM: Color = hex(0xF0C987);
const BROW_WARM: Color = hex(0xEBD3A8); const CHEEK: Color = hex(0xF0B4AE); const TONGUE: Color = hex(0xE0645C);
const HAT: Color = hex(0x51A2DA); const RIDGE: Color = hex(0x86C4EC); const FOLD: Color = hex(0x3A82B5); const LIP: Color = hex(0x6DB2E0); const KNUCKLE: Color = hex(0x20587F);
const BOOT: Color = hex(0x3A82B5); const SOLE: Color = hex(0x27608A); const RIM_LINE: Color = hex(0x2E2F33); const SNORE: Color = hex(0xC4C4CA);
const BELL: Color = hex(0xD9A35B); const BELL_LOW: Color = hex(0xA8743A); const BELL_HOT: Color = hex(0xFFF0CF); const BELL_SLIT: Color = hex(0x4A2E10); const MOON_LIT: Color = hex(0xFFDD9A);
const FRAME: Color = hex(0x5C616D); const FRAME_LIGHT: Color = hex(0x9298A5);
const PLUSH: Color = hex(0xE4CEAC); const PLUSH_WARM: Color = hex(0xFBDDA2); const PLUSH_LOW: Color = hex(0xBFA27A); const PLUSH_LOW_WARM: Color = hex(0xC9984F); const PLUSH_LIGHT: Color = hex(0xF6E9D0); const PLUSH_LIGHT_WARM: Color = hex(0xFFF2CC);
const POLE: Color = hex(0x94603F); const POLE_WARM: Color = hex(0xC98A55); const LAMP_SHADE: Color = hex(0xA99B84); const LAMP_SHADE_WARM: Color = hex(0xFFE6AE); const LAMP_BAND_WARM: Color = hex(0xFFF6DC);
const LAMP_HEM: Color = hex(0x8A7D68); const LAMP_HEM_WARM: Color = hex(0xF0BE6A); const LAMP_TOP: Color = hex(0xC6B99F); const LAMP_TOP_WARM: Color = hex(0xFFF1CC); const GLOW: Color = hex(0xF6CE80);
const COVER: Color = hex(0xC9643C); const COVER_LOW: Color = hex(0x8F4022); const COVER_DIM: Color = hex(0xA94E2C); const COVER_LIT: Color = hex(0xE08453);
const COVER_EDGE: Color = hex(0xD97B50); const COVER_EDGE_LIT: Color = hex(0xFFC08C); const SPINE_LIT: Color = hex(0xFFB37E);
const PAGE: Color = hex(0xFFF3DC); const PAGE_DIM: Color = hex(0xEFE0C2); const PAGE_LOW: Color = hex(0xD8C096); const LEAF: Color = hex(0xFFFDF6);
const SILVER: Color = hex(0xCBD2DC); const BAND: Color = hex(0x4A4F5B); const BAND_LIGHT: Color = hex(0xA3ABB9);
const SIDES: [f64; 2] = [-1.0, 1.0];

fn tone(a: Color, b: Color, t: f64) -> Color { a.mix(b, t as f32) }
fn faint(c: Color, a: f64) -> Color { c.a(a as f32) }
fn mid(a: P, b: P, t: f64) -> P { (mix(a.0, b.0, t), mix(a.1, b.1, t)) }
fn warmth(r: &Tuck) -> f64 { r.v(K::lit).clamp(0.0, 1.0) }
fn glow_on_body(r: &Tuck) -> f64 { (r.v(K::lit) * r.v(K::sit)).clamp(0.0, 1.0) }
fn heading(r: &Tuck) -> f64 { r.v(K::tilt) + r.v(K::rock) * r.v(K::sit) }

fn ride(p: &mut Pen, r: &Tuck, share: f64) {
    let angle = r.v(K::rock) * share;
    let (cx, cy) = (CHAIR + r.v(K::chair), FLOOR - RUNNER);
    p.translate(cx + RUNNER * angle, cy); p.rotate(angle); p.translate(-cx, -cy);
}
fn enter_body(p: &mut Pen, r: &Tuck) {
    let (lean, squash) = (r.v(K::lean), r.v(K::s));
    ride(p, r, r.v(K::sit));
    p.translate(HOME + r.v(K::x), FLOOR + r.v(K::y) - 8.0);
    p.rotate(r.v(K::rot)); p.translate(0.0, 8.0); p.rotate(r.v(K::tilt));
    p.scale(lean / squash.powf(0.75), squash * lean);
}
fn body_path<'p, 'a>(p: &'p mut Pen<'a>, x: f64, y: f64) -> &'p mut Pen<'a> {
    p.begin().go(-8.6 + x, -6.6 + y)
        .curve(-8.6 + x, -2.7 + y, -5.7 + x, -1.5 + y, x, -1.5 + y).curve(5.7 + x, -1.5 + y, 8.6 + x, -2.7 + y, 8.6 + x, -6.6 + y)
        .curve(8.6 + x, -12.4 + y, 7.2 + x, -14.8 + y, x, -14.8 + y).curve(-7.2 + x, -14.8 + y, -8.6 + x, -12.4 + y, -8.6 + x, -6.6 + y).close()
}
fn boots(p: &mut Pen, r: &Tuck, outline: bool) {
    let (legs, kick) = (r.v(K::legs), r.kick);
    let upright = if r.v(K::rot).cos() < 0.0 { -1.0 } else { 1.0 };
    for side in SIDES {
        let dangling = legs > 0.3;
        let lift = if dangling { side * kick * 0.9 } else { -(side * kick).max(0.0) };
        let y = -0.7 + 4.2 * legs + lift;
        let x = side * (3.7 - 0.5 * legs) + if dangling { kick * 0.5 } else { 0.0 };
        let (hx, hy, held) = r.feet[if side < 0.0 { 0 } else { 1 }];
        let (x, y) = if held > 0.01 { mid((x, y), r.local(HOME + hx, FLOOR + hy), held) } else { (x, y) };
        let cx = x + side * 0.5 * (1.0 - held);
        if legs > 0.06 || held > 0.01 { p.begin().go(side * 3.0, -2.0).line(x, y).stroke(if outline { INK } else { FACE }, if outline { 4.2 } else { 2.4 }); }
        p.begin().round(cx - 3.0, y - 2.05, 6.0, 3.65, 1.9, 1.1);
        if outline { p.stroke(INK, 2.0); continue; }
        p.fill(BOOT);
        // the lowest strip of the boot, between its round corners
        p.begin().go(cx - 2.97, y + 0.75).line(cx + 2.97, y + 0.75).arc_to(cx + 1.9, y + 1.6, 1.1, 1.1, 0.0, false);
        p.line(cx - 1.9, y + 1.6).arc_to(cx - 2.97, y + 0.75, 1.1, 1.1, 0.0, false);
        p.close().fill(SOLE);
        p.begin().go(cx - 1.3, y - 1.05 * upright).line(cx + 0.5, y - 1.05 * upright).stroke(LIP, 0.7);
    }
}
fn eye(p: &mut Pen, r: &Tuck, side: f64, x: f64, y: f64, squeeze: f64) {
    let openness = r.v(if side < 0.0 { K::eL } else { K::eR }).max(0.0);
    if openness <= 0.3 {
        let arc = r.v(if side < 0.0 { K::cL } else { K::cR });
        p.begin().go(x - 1.95 * squeeze, y + arc * 0.8).quad((x, y - arc * 1.7), (x + 1.95 * squeeze, y + arc * 0.8)).stroke(INK, 1.4);
        return;
    }
    let width = 1.55 * (0.55 + 0.45 * openness.min(1.35)) * squeeze;
    p.begin().ellipse(x, y, width, 2.1 * openness.min(1.28), 0.0).fill(INK);
    if openness > 0.75 { let up = r.v(K::rot).cos(); p.begin().circle(x + 0.5 * up * squeeze, y - 0.8 * up * openness, 0.58).fill(WHITE); }
    let heavy = r.v(K::lid);
    if heavy > 0.05 {
        let low = y - 2.4 + 2.9 * heavy;
        p.begin().rect(x - 2.4 * squeeze, y - 3.2, 4.8 * squeeze, low - y + 3.2).fill(FACE);
        p.begin().go(x - 1.9 * squeeze, low).line(x + 1.9 * squeeze, low).stroke(INK, 1.0);
    }
}
fn mouth(p: &mut Pen, r: &Tuck, x: f64, y: f64, squeeze: f64) {
    let (open, breadth, curl) = (r.v(K::mo), r.v(K::mw), r.v(K::mc));
    let width = 2.3 * breadth * squeeze;
    let smirk = r.v(K::mx) * 0.7;
    if open > 0.08 && breadth < 0.6 { p.begin().ellipse(x, y + 0.2, 0.85 + open * 0.95, 0.7 + open * 1.75, 0.0).fill(INK); }
    else if open > 0.12 {
        p.save();
        p.begin().go(x - width, y - 0.7).quad((x, y - 0.2), (x + width, y - 0.7)).curve(x + width, y + open * 3.3, x - width, y + open * 3.3, x - width, y - 0.7).close().fill(INK).stroke(INK, 1.0).clip();
        p.begin().ellipse(x + 0.2, y + open * 2.25, 1.6 * breadth, open * 1.3, 0.0).fill(TONGUE);
        p.restore();
    } else { p.begin().go(x - width, y - curl * 0.55 + smirk * 0.4).quad((x + smirk * 0.5, y + curl * 1.75), (x + width, y - curl * 0.55 - smirk)).stroke(INK, 1.3); }
}
fn face(p: &mut Pen, r: &Tuck) {
    let yaw = r.yaw + r.v(K::side_on);
    let squeeze = yaw.cos();
    if squeeze < 0.12 { return; }
    let (sin, cos) = (-(r.v(K::rot) + r.v(K::tilt))).sin_cos();
    let (gx, gy) = (r.v(K::gx), r.v(K::gy));
    let x = (gx * cos - gy * sin) * 2.2 + yaw.sin() * 7.6;
    let y = (gx * sin + gy * cos) * 1.15;
    for side in SIDES { p.begin().ellipse(x * 0.75 + side * 5.7 * squeeze, -5.5 + y * 0.6, 1.75 * squeeze, 1.15, 0.0).fill(faint(CHEEK, r.v(K::blush).clamp(0.0, 1.0))); }
    for side in SIDES { eye(p, r, side, x + side * 3.45 * squeeze, -8.5 + y, squeeze); }
    mouth(p, r, x * 1.05 + r.v(K::mx) * 1.1, -4.6 + y * 0.9, squeeze);
}

/// Where the hat sits on the head, and its axis.
struct Hat { crown: P, up: P, d: P, length: f64, n: P, u: P, brim: [P; 2], sag: P, base: [P; 2], beads: [P; 4] }
fn hat_frame(r: &Tuck) -> Hat {
    let (left, right) = (r.v(K::bL), r.v(K::bR));
    let (crown, up) = (r.crown, r.at(0.0, -12.0));
    let d = (crown.0 - up.0, crown.1 - up.1);
    let length = match d.0.hypot(d.1) { 0.0 => 1.0, l => l };
    let h = r.hat;
    Hat { crown, up, d, length, n: (-d.1 / length, d.0 / length), u: (d.0 / length * 4.6, d.1 / length * 4.6), brim: [r.at(-8.3, -13.1 + left), r.at(8.3, -13.1 + right)], sag: r.at(0.0, -15.4 + (left + right) / 2.0),
        base: [r.at(-8.2, -14.2 + left * 0.8), r.at(8.2, -14.2 + right * 0.8)], beads: [crown, (h[0].x, h[0].y), (h[1].x, h[1].y), (h[2].x, h[2].y)] }
}
fn cuff<'p, 'a>(p: &'p mut Pen<'a>, r: &Tuck, lift: f64) -> &'p mut Pen<'a> {
    let (left, right) = (r.v(K::bL), r.v(K::bR));
    let from = r.at(-8.0, -12.9 + left + lift);
    p.begin().go(from.0, from.1).quad(r.at(0.0, -15.0 + (left + right) / 2.0 + lift), r.at(8.0, -12.9 + right + lift))
}
fn cone(p: &mut Pen, f: &Hat, c: Color, grow: f64) {
    let (s, (nx, ny), (ux, uy), [l, q]) = (f.crown, f.n, f.u, f.base);
    let (a, b) = (mid(l, s, 0.45), mid(q, s, 0.45));
    p.begin().go(f.brim[0].0, f.brim[0].1).line(l.0, l.1).quad((a.0 - nx * 3.6, a.1 - ny * 3.6), (s.0 - nx * 4.9, s.1 - ny * 4.9))
        .curve(s.0 - nx * 4.0 + ux, s.1 - ny * 4.0 + uy, s.0 + nx * 4.0 + ux, s.1 + ny * 4.0 + uy, s.0 + nx * 4.9, s.1 + ny * 4.9)
        .quad((b.0 + nx * 3.6, b.1 + ny * 3.6), q).line(f.brim[1].0, f.brim[1].1).quad(f.sag, f.brim[0]).close();
    if grow > 0.0 { p.stroke(c, grow * 2.0); }
    p.fill(c);
}
fn spline(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 { 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t) }
fn tail(p: &mut Pen, f: &Hat, color: Color, grow: f64) {
    p.begin();
    for i in 0..3 {
        let (b, c) = (f.beads[i], f.beads[i + 1]);
        let a = if i > 0 { f.beads[i - 1] } else { b };
        let d = if i < 2 { f.beads[i + 2] } else { c };
        for n in if i > 0 { 0 } else { 2 }..=TAIL_STEPS {
            let t = n as f64 / TAIL_STEPS as f64;
            let (x, y) = (spline(a.0, b.0, c.0, d.0, t), spline(a.1, b.1, c.1, d.1, t));
            let aside = ((x - f.up.0) * f.n.0 + (y - f.up.1) * f.n.1).abs();
            let room = (((x - f.up.0) * f.d.0 + (y - f.up.1) * f.d.1) / f.length - if i > 0 { 1.3 } else { 2.6 }).max(1.2);
            let taper = mix(TAIL_RADII[i], TAIL_RADII[i + 1], t);
            let limit = if i > 0 { mix(room, taper, smooth(aside, 4.0, 6.5)) } else { room };
            p.circle(x, y, taper.min(limit) + grow);
        }
    }
    p.fill(color);
}
fn hat(p: &mut Pen, r: &Tuck, f: &Hat) {
    let (s, (nx, ny), (ux, uy)) = (f.crown, f.n, f.u);
    cone(p, f, HAT, 0.0);
    tail(p, f, HAT, 0.0);
    let m = mid(f.base[0], s, 0.5);
    p.begin().go(m.0 - nx * 0.9, m.1 - ny * 0.9).quad((s.0 - nx * 3.4, s.1 - ny * 3.4), (s.0 - nx * 2.3 + ux * 0.36, s.1 - ny * 2.3 + uy * 0.36)).stroke(RIDGE, 0.95);
    cuff(p, r, 0.0).stroke(FOLD, 2.9);
    cuff(p, r, -0.85).stroke(LIP, 0.65);
}
fn bell(p: &mut Pen, from: P, (x, y): P) {
    p.begin().circle(x, y, 2.15).stroke(INK, 1.6).fill(BELL_LOW);
    p.save();
    p.clip().begin().circle(x - 0.35, y - 0.5, 2.05).fill(BELL);
    p.translate(x, y); p.rotate((y - from.1).atan2(x - from.0));
    p.begin().go(0.75, 0.0).line(2.3, 0.0).stroke(BELL_SLIT, 0.6);
    p.restore();
    p.begin().circle(x - 0.7, y - 0.8, 0.6).fill(BELL_HOT);
}
fn headphones(p: &mut Pen, r: &Tuck) {
    let worn = r.v(K::phones);
    if worn < 0.03 { return; }
    let lift = -30.0 * (1.0 - worn);
    let ear = |side: f64| { let e = r.at(side * 9.3, -8.7); (e.0, e.1 + lift) };
    let top = |side: f64| { let e = r.at(side * 9.4, -18.7); (e.0, if r.free() { e.1 } else { e.1.max(3.4) } + lift) };
    let (left, right, a, b) = (ear(-1.0), ear(1.0), top(-1.0), top(1.0));
    p.begin().go(left.0, left.1).curve(a.0, a.1, b.0, b.1, right.0, right.1).stroke(INK, 3.9).stroke(BAND, 2.1).stroke(BAND_LIGHT, 0.7);
    for (side, e) in [(-1.0, left), (1.0, right)] {
        let l = side < 0.0;
        p.save(); p.translate(e.0, e.1); p.rotate(heading(r));
        p.begin().round(-2.2, -3.6, 4.4, 7.2, 2.1, 2.1).stroke(INK, 1.8).fill(SILVER);
        p.begin().round(if l { 0.3 } else { -2.1 }, -3.4, 1.8, 6.8, 0.9, 0.9).fill(BAND);
        p.begin().round(if l { -1.55 } else { 0.25 }, -2.0, 1.3, 4.0, 0.65, 0.65).fill(FOLD);
        p.restore();
    }
}
fn character(p: &mut Pen, r: &Tuck) {
    let warm = glow_on_body(r);
    let upright = r.v(K::rot).cos();
    let f = hat_frame(r);
    p.save(); enter_body(p, r); boots(p, r, true); body_path(p, 0.0, 0.0).stroke(INK, 2.2); p.restore();
    cone(p, &f, INK, 1.1);
    tail(p, &f, INK, 1.1);
    cuff(p, r, 0.0).stroke(INK, 5.0);
    p.save();
    enter_body(p, r);
    boots(p, r, false);
    body_path(p, 0.0, 0.0).fill(tone(SHADE, SHADE_WARM, warm)).clip();
    body_path(p, -1.25, -upright).fill(tone(FACE, FACE_WARM, warm));
    let (left, right) = (r.v(K::bL), r.v(K::bR));
    p.begin().go(-9.0, -11.2 + left).quad((0.0, -13.0 + (left + right) / 2.0), (9.0, -11.2 + right)).stroke(tone(SHADE, BROW_WARM, warm), 1.3);
    face(p, r);
    p.restore();
    hat(p, r, &f);
    bell(p, f.beads[2], f.beads[3]);
    headphones(p, r);
}

fn pillow_path<'p, 'a>(p: &'p mut Pen<'a>, corners: &[P; 4], bulges: &[f64; 4]) -> &'p mut Pen<'a> {
    p.begin().go(corners[0].0, corners[0].1);
    for (i, (x, y)) in corners.iter().enumerate() {
        let next = corners[(i + 1) % 4];
        let (dx, dy) = (next.0 - x, next.1 - y);
        let length = dx.hypot(dy);
        let (nx, ny) = (dy / length * bulges[i], -dx / length * bulges[i]);
        p.curve(x + dx * 0.2 + nx, y + dy * 0.2 + ny, x + dx * 0.8 + nx, y + dy * 0.8 + ny, next.0, next.1);
    }
    p.close()
}
fn pillow(p: &mut Pen, r: &Tuck, corners: [P; 4], bulges: [f64; 4], light: P) {
    let warm = warmth(r);
    let low = tone(PLUSH_LOW, PLUSH_LOW_WARM, warm);
    pillow_path(p, &corners, &bulges).stroke(INK, 2.0).fill(low).stroke(low, 0.7).fill_moved(light.0, light.1, tone(PLUSH, PLUSH_WARM, warm));
}
fn seam(p: &mut Pen, r: &Tuck, width: f64, from: P, by: P, to: P) { p.begin().go(from.0, from.1).quad(by, to).stroke(tone(PLUSH_LIGHT, PLUSH_LIGHT_WARM, warmth(r)), width); }
fn on_chair(p: &mut Pen, r: &Tuck, draw: impl FnOnce(&mut Pen)) {
    if r.v(K::chair) > CHAIR_GONE { return; }
    p.save(); ride(p, r, 1.0); p.translate(CHAIR + r.v(K::chair), FLOOR); draw(p); p.restore();
}
fn chair(p: &mut Pen, r: &Tuck) {
    on_chair(p, r, |p| {
        p.bar(1.7, FRAME, &[(9.4, -2.2), (10.6, -8.0), (16.6, -20.4)]);
        pillow(p, r, [(-3.0, -19.8), (15.2, -22.0), (12.8, -6.0), (-3.0, -6.0)], [1.0, 1.0, 0.3, 0.3], (-1.1, -0.5));
        seam(p, r, 0.7, (9.4, -20.2), (12.2, -20.6), (12.6, -18.4));
        pillow(p, r, [(-14.0, -11.6), (-5.0, -13.0), (-4.0, -8.0), (-13.4, -7.4)], [0.9, 0.3, 0.4, 0.8], (-0.4, -0.9));
        pillow(p, r, [(-15.0, -7.9), (8.0, -8.2), (9.0, -3.8), (-14.0, -3.6)], [1.2, 0.3, 0.7, 0.7], (-0.3, -1.1));
        seam(p, r, 0.6, (-12.4, -7.2), (-10.0, -8.0), (-7.0, -7.9));
        p.bar(1.7, FRAME, &[(-10.2, -3.4), (-8.8, -5.0)]);
        p.bar(1.5, FRAME, &[(-9.4, -3.9), (9.6, -3.9)]);
        p.bar(1.7, FRAME, &[(9.4, -3.1), (8.8, -6.0)]);
        p.begin().arc(0.0, -RUNNER, RUNNER - 0.6, QUARTER - 0.66, QUARTER + 0.66).stroke(INK, 3.2).stroke(FRAME, 1.7);
        p.begin().arc(0.0, -RUNNER, RUNNER - 1.0, QUARTER + 0.12, QUARTER + 0.62).stroke(FRAME_LIGHT, 0.55);
    });
}
fn armrest(p: &mut Pen, r: &Tuck) {
    on_chair(p, r, |p| {
        let sink = 3.4 * r.v(K::reach).clamp(0.0, 1.0);
        pillow(p, r, [(7.8, -9.8 + sink), (14.6, -11.0 + sink), (18.0, -7.4 + sink * 0.55), (8.0, -5.4 + sink * 0.2)], [0.9, 0.6, 0.9, 0.5], (-0.4, -1.2));
        seam(p, r, 0.7, (9.4, -9.9 + sink), (11.4, -11.0 + sink), (13.8, -10.4 + sink));
    });
}
fn lamp_light(p: &mut Pen, r: &Tuck) {
    let (lit, raised) = (r.v(K::lit).clamp(0.0, 1.1), r.v(K::lamp));
    if lit < 0.02 || raised < 0.4 { return; }
    let top = FLOOR - 14.6 * raised;
    for (left, right, strength) in [(54.0, 30.0, 0.17), (33.0, 20.0, 0.16)] {
        for layer in 0..=LIGHT_LAYERS {
            let depth = 1.0 - layer as f64 / (LIGHT_LAYERS + 1) as f64;
            let low = mix(top, STAGE.1, depth);
            p.begin().go(LAMP - 5.4, top).line(LAMP + 5.4, top).line(LAMP + mix(5.4, right, depth), low).line(LAMP - mix(5.4, left, depth), low).close()
                .fill(faint(GLOW, strength * lit * if layer > 0 { 0.9 / LIGHT_LAYERS as f64 } else { 1.0 }));
        }
    }
    p.begin().go(LAMP - 4.0, top - 7.6).line(LAMP + 4.0, top - 7.6).line(LAMP + 9.0, 0.0).line(LAMP - 9.0, 0.0).close().fill(faint(GLOW, 0.2 * lit));
    p.begin().ellipse(LAMP - 20.0, FLOOR + 1.0, 33.0, 1.1, 0.0).fill(faint(GLOW, 0.34 * lit));
}
fn lamp(p: &mut Pen, r: &Tuck) {
    let (raised, lit) = (r.v(K::lamp), warmth(r));
    if raised < 0.04 { return; }
    p.save();
    let shade = tone(LAMP_SHADE, LAMP_SHADE_WARM, lit);
    p.translate(LAMP, FLOOR); p.scale((0.35 + raised * 0.65).min(1.06), raised);
    p.begin().round(-3.3, -1.0, 6.6, 1.5, 0.75, 0.75).fill(POLE);
    p.bar(1.25, tone(POLE, POLE_WARM, lit), &[(0.0, -1.0), (0.0, -15.0)]);
    p.begin().go(-5.0, -21.9).line(5.0, -21.9).line(5.6, -14.4).line(-5.6, -14.4).close().stroke(INK, 2.0).fill(shade).stroke(shade, 0.9);
    p.begin().rect(-5.6, -16.8, 11.2, 2.4).fill(tone(LAMP_SHADE, LAMP_BAND_WARM, lit));
    p.bar(0.8, tone(LAMP_HEM, LAMP_HEM_WARM, lit), &[(-5.5, -14.3), (5.5, -14.3)]);
    p.bar(0.7, tone(LAMP_TOP, LAMP_TOP_WARM, lit), &[(-4.8, -21.7), (4.8, -21.7)]);
    p.restore();
    let chain = ((raised - 0.75) * 4.0).clamp(0.0, 1.0);
    if chain == 0.0 { return; }
    let (x, y) = (KNOB.0, KNOB.1 - (1.0 - chain) * 2.0 + r.v(K::pull) * 2.6);
    p.bar(0.65, BELL, &[(x, FLOOR - 14.2 * raised), (x, y)]);
    p.begin().circle(x, y, 0.95).fill(BELL_HOT);
}
fn turning_page(p: &mut Pen, flip: f64, top: f64, rise: f64) {
    let (lift, across) = (PI * (1.0 - flip)).sin_cos();
    let x = 5.5 * across;
    let y = top - 0.8 - rise * across.abs() - 3.9 * lift;
    p.begin().go(0.0, top + 0.4).quad((x * 0.42 - 1.5 * lift * (1.0 - flip * 0.6), top - 1.2 - 3.0 * lift), (x, y)).line(x * 0.96, top + 1.5).line(0.0, top + 2.5).close()
        .stroke(INK, 1.5).fill(LEAF).stroke(PAGE_LOW, 0.45);
}
fn moon(p: &mut Pen, x: f64, y: f64, c: Color) {
    p.save();
    p.begin().circle(x, y, 1.3).clip().begin().rect(x - 2.0, y - 2.0, 4.0, 4.0).circle(x + 0.62, y - 0.42, 1.02);
    p.holes = true; p.fill(c); p.holes = false;
    p.restore();
}
fn book(p: &mut Pen, r: &Tuck) {
    let shown = r.v(K::book);
    if shown < 0.05 { return; }
    let at = r.at(r.v(K::bx), r.v(K::by));
    let open = r.v(K::open).clamp(0.0, 1.06);
    let size = shown.clamp(0.0, 1.05);
    let warm = warmth(r);
    let (right, left, rise) = (mix(4.6, 6.1, open), -mix(0.5, 6.1, open), mix(0.35, 1.25, open));
    let (top, bottom) = (-2.1, 3.3);
    let spread = open > 0.12;
    let sides = &[right, left][..if spread { 2 } else { 1 }];
    let board = |p: &mut Pen, edge: f64, from: f64| { p.begin().go(edge * from, top - rise * from).line(edge, top - rise).line(edge, bottom - rise * 0.75).line(edge * from, bottom - rise * 0.75 * from).close(); };
    let pages = |p: &mut Pen, edge: f64| {
        let end = edge - edge.signum() * 0.55;
        p.begin().go(0.0, top + 0.5).line(0.0, top - 0.35).curve(end * 0.22, top - 1.25 - rise * 0.3, end * 0.6, top - 0.95 - rise * 0.75, end, top - 0.7 - rise).line(end, top + 1.0).close();
    };
    let cover = |p: &mut Pen, edge: f64, inner: Color, outer: Color| for panel in 0..COVER_PANELS { board(p, edge, panel as f64 / COVER_PANELS as f64); p.fill(tone(inner, outer, (panel as f64 + 0.5) / COVER_PANELS as f64)); };
    p.save();
    p.translate(at.0, at.1); p.rotate(heading(r)); p.scale(size, size); p.translate(-2.1 * (1.0 - open), 0.0);
    for e in sides { board(p, *e, 0.0); p.stroke(INK, 2.0); }
    for e in sides { pages(p, *e); p.stroke(INK, 2.0); }
    if r.flip > 0.0 && r.flip < 1.0 { turning_page(p, r.flip, top, rise); }
    for e in sides { pages(p, *e); p.fill(tone(PAGE_DIM, PAGE, warm)).stroke(PAGE_LOW, 0.4); }
    cover(p, right, COVER, tone(COVER, COVER_LIT, 0.35 + 0.65 * warm));
    if spread { cover(p, left, COVER_DIM, COVER_LOW); }
    let (edge_y, tip_y) = (top + 0.2 - rise * 0.1, top + 0.25 - rise * 0.95);
    p.bar(0.5, tone(COVER_EDGE, COVER_EDGE_LIT, warm), &[(0.6, edge_y), (right - 0.3, tip_y)]);
    if spread { p.bar(0.45, COVER, &[(-0.6, edge_y), (left + 0.3, tip_y)]); }
    p.bar(1.5, COVER_DIM, &[(0.0, top + 0.75), (0.0, bottom - 0.75)]);
    p.bar(0.5, tone(COVER_EDGE, SPINE_LIT, warm), &[(0.35, top + 0.8), (0.35, bottom - 0.9)]);
    p.bar(0.45, BELL, &[(-0.6, top + 1.7), (0.6, top + 1.7)]);
    p.bar(0.45, BELL, &[(-0.6, bottom - 1.6), (0.6, bottom - 1.6)]);
    moon(p, right * 0.36, 0.1 - rise * 0.4, tone(BELL, MOON_LIT, warm));
    p.restore();
}

struct Arm { side: f64, up: f64, size: f64, grip: f64, hold: f64, busy: f64, angle: f64, distance: f64, shoulder: P, elbow: P, wrist: P }
fn arm(r: &Tuck, side: f64) -> Arm {
    let left = side < 0.0;
    let share = |k: K| r.v(k).clamp(0.0, 1.0);
    let grip = share(K::grip);
    let angle = r.v(K::rot) + heading(r);
    let (s, c) = angle.sin_cos();
    let aside = side * 7.9 * (r.v(K::side_on) * 0.8).cos();
    let shoulder = r.at(aside, -4.9 - if left { 0.0 } else { 1.2 * share(K::reach) });
    let up = r.v(if left { K::ly } else { K::ry });
    let mut hand = r.at(r.v(if left { K::lx } else { K::rx }), up);
    if !left {
        let rock = r.v(K::rock); let (sn, cs) = rock.sin_cos();
        let (rest_x, rest_y) = (-12.6, RUNNER - 10.4);
        hand = mid(hand, (CHAIR + r.v(K::chair) + RUNNER * rock + rest_x * cs - rest_y * sn, FLOOR - RUNNER + rest_x * sn + rest_y * cs), share(K::haul));
        hand = mid(hand, (KNOB.0 + 0.2, KNOB.1 + r.v(K::pull) * 2.6), share(K::reach));
    }
    hand = mid(hand, (HOME - side * 10.8, RIM + 0.6), grip);
    let (px, py, held) = r.hands[if left { 0 } else { 1 }];
    hand = mid(hand, (HOME + px, FLOOR + py), held);
    let long = r.v(K::stretch).max(0.5);
    let (upper, fore, most) = (UPPER_ARM * long, FOREARM * long, REACH * long);
    let (mut dx, mut dy) = (hand.0 - shoulder.0, hand.1 - shoulder.1);
    let mut distance = match dx.hypot(dy) { 0.0 => 0.01, d => d };
    if distance > most { dx *= most / distance; dy *= most / distance; distance = most; }
    let (ux, uy) = (dx / distance, dy / distance);
    let span = distance.max(1.6);
    let along = ((upper * upper - fore * fore + span * span) / (2.0 * span)).clamp(0.0, upper);
    let height = (upper * upper - along * along).sqrt();
    let (out_x, out_y) = (side * mix(0.6, 1.0, grip), mix(0.8, -0.25, grip));
    let facing = ((ux * (out_x * s + out_y * c) - uy * (out_x * c - out_y * s)) * 1.7).clamp(-1.0, 1.0);
    let bend = facing * height * smooth(distance, 0.6, 2.6);
    Arm { side, up, size: r.v(if left { K::ls } else { K::rs }) * 2.2, grip, hold: share(K::hold), busy: if left { 0.0 } else { share(K::reach).max(share(K::haul)) }, angle, distance, shoulder,
        elbow: (shoulder.0 + ux * along - uy * bend, shoulder.1 + uy * along + ux * bend), wrist: (shoulder.0 + dx, shoulder.1 + dy) }
}
fn sleeve(p: &mut Pen, r: &Tuck, arm: &Arm) {
    let spine: [P; ARM_STEPS + 1] = std::array::from_fn(|i| {
        let t = i as f64 / ARM_STEPS as f64;
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t) * 1.6, t * t);
        let all = a + b + c;
        ((a * arm.shoulder.0 + b * arm.elbow.0 + c * arm.wrist.0) / all, (a * arm.shoulder.1 + b * arm.elbow.1 + c * arm.wrist.1) / all)
    });
    let warm = glow_on_body(r);
    let slim = 0.5 + 0.5 * smooth(arm.distance, 1.9, 3.3);
    let girth = |t: f64| (1.5 - 0.42 * t) * slim;
    let mut layer = |c: Color, radius: &dyn Fn(f64) -> f64, shift: P| {
        let mut back = [(0.0, 0.0); ARM_STEPS + 1];
        p.begin();
        for (i, (x, y)) in spine.iter().enumerate() {
            let (before, after) = (spine[i.saturating_sub(1)], spine[(i + 1).min(ARM_STEPS)]);
            let t = i as f64 / ARM_STEPS as f64;
            let length = match (after.0 - before.0).hypot(after.1 - before.1) { 0.0 => 1.0, l => l };
            let (nx, ny) = ((before.1 - after.1) / length * radius(t), (after.0 - before.0) / length * radius(t));
            let (cx, cy) = (x + shift.0 * t, y + shift.1 * t);
            if i > 0 { p.line(cx + nx, cy + ny); } else { p.go(cx + nx, cy + ny); }
            back[i] = (cx - nx, cy - ny);
        }
        for q in back.iter().rev() { p.line(q.0, q.1); }
        p.close().fill(c);
        p.begin().circle(arm.shoulder.0, arm.shoulder.1, radius(0.0)).fill(c);
    };
    layer(INK, &|t| girth(t) + 1.05 * smooth(t, 0.1, 0.42) - 0.5 * (1.0 - smooth(t, 0.0, 0.2)), (0.0, 0.0));
    layer(tone(SHADE, SHADE_WARM, warm), &girth, (0.0, 0.0));
    layer(tone(FACE, FACE_WARM, warm), &|t| girth(t) - 0.3 * t, (-0.3, -0.35));
}
fn mitt(p: &mut Pen, a: &Arm) {
    let (size, grip, (x, y)) = (a.size, a.grip, a.wrist);
    let thumb = smooth(a.distance, 3.4, 5.2) * smooth(-a.up, 3.0, 5.5) * (1.0 - grip) * (1.0 - a.hold) * (1.0 - a.busy);
    let (sin, cos) = (-QUARTER - a.side * 0.85 + a.angle).sin_cos();
    let reach = size * (0.62 + thumb * 0.42);
    for (c, grow) in [(INK, 0.95), (HAT, 0.0)] { p.begin().ellipse(x, y, size + grip * 0.25 + grow, size + grip * 0.5 + grow, 0.0).circle(x + cos * reach, y + sin * reach, 0.95 + grow).fill(c); }
    if grip > 0.6 {
        p.begin(); for o in [-0.8, 0.8] { p.go(x + o, y + 0.5).line(x + o, y + 2.2); } p.stroke(KNUCKLE, 0.6);
    } else { p.begin().arc(x, y, size * 0.56, -2.7, -1.5).stroke(RIDGE, 0.65); }
    if a.hold > 0.5 {
        p.begin(); for o in [-0.45, 0.75] { p.go(x - a.side * 0.7, y + o).line(x - a.side * 1.75, y + o + 0.1); } p.stroke(faint(KNUCKLE, (a.hold - 0.5) * 2.0), 0.5);
    }
}
fn cast(p: &mut Pen, r: &Tuck, peeking: bool) {
    let [left, right] = SIDES.map(|s| arm(r, s));
    let front = r.v(K::bx) < 4.0;
    lamp(p, r); chair(p, r); character(p, r);
    if !peeking { sleeve(p, r, &left); }
    if !front { book(p, r); }
    armrest(p, r);
    if !peeking { sleeve(p, r, &right); }
    if front { book(p, r); }
    if !peeking { mitt(p, &left); mitt(p, &right); }
}

fn drifter(p: &mut Pen, e: &Effect, free: f64) {
    let k = e.age / e.life;
    let clear = |x: f64| smooth(x, free, free + 7.0);
    match e.kind {
        Kind::Note => {
            let c = faint(if e.n % 2 == 1 { FACE } else { RIDGE }, smooth(k, 0.0, 0.14) * (1.0 - smooth(k, 0.68, 1.0)) * clear(e.x + 51.0 * k - 4.0));
            let sway = e.age * 4.2 + e.n as f64;
            p.save(); p.translate(e.x + 51.0 * k, e.y - 3.2 * k + sway.sin() * 1.5); p.rotate(0.16 * (sway + 1.0).sin());
            if e.n % 3 == 1 {
                p.begin().ellipse(-2.6, 2.7, 1.55, 1.2, -0.35).fill(c); p.begin().ellipse(2.0, 2.1, 1.55, 1.2, -0.35).fill(c);
                p.begin().go(-1.4, 2.5).line(-1.4, -3.0).go(3.2, 1.9).line(3.2, -3.6).stroke(c, 0.95);
                p.begin().go(-1.4, -2.6).line(3.2, -3.2).stroke(c, 1.7);
            } else {
                p.begin().ellipse(-1.0, 2.6, 1.55, 1.2, -0.35).fill(c);
                p.begin().go(0.2, 2.4).line(0.2, -3.4).quad((0.6, -1.7), (2.6, -0.9)).stroke(c, 0.95);
            }
            p.restore();
        }
        Kind::Z => {
            let z = 1.5 + 1.3 * k;
            p.save(); p.translate(e.x - 34.0 * k, e.y - 5.5 * k + (e.age * 2.4).sin() * 1.3); p.rotate(-0.14 + 0.12 * (e.age * 2.0).sin());
            p.begin().go(-z, -z * 1.1).line(z, -z * 1.1).line(-z, z * 1.1).line(z, z * 1.1).stroke(faint(SNORE, smooth(k, 0.0, 0.15) * (1.0 - smooth(k, 0.6, 1.0)) * clear(e.x - 34.0 * k - 3.0)), 1.15);
            p.restore();
        }
        Kind::Ring => for lag in [0.0, 0.13] {
            let k = (e.age - lag) / (e.life - lag);
            if k <= 0.0 { continue; }
            p.begin().circle(e.x, e.y, 3.0 + (1.0 - (1.0 - k).powf(2.1)) * 36.0).stroke(faint(FACE, if lag > 0.0 { 0.28 } else { 0.62 } * (1.0 - k).powf(1.4)), 1.3 - k * 0.6);
        },
        _ => {}
    }
}
fn spark(p: &mut Pen, r: &Tuck, e: &Effect) {
    let (angles, radius, c) = match e.kind { Kind::Tick => ([-2.35, -3.14, 2.35], 4.0, FACE), Kind::Click => ([0.35, 1.3, 2.5], 4.0, BELL_HOT), Kind::Ting => ([-2.45, -3.14, 2.45], 3.0, BELL_HOT), _ => return };
    let k = e.age / e.life;
    let from = radius + (1.0 - (1.0 - k) * (1.0 - k)) * 2.4;
    let to = from + 2.4 * (1.0 - k);
    let (cx, cy) = if e.kind == Kind::Ting { (r.hat[2].x, r.hat[2].y) } else { (e.x, e.y) };
    p.begin();
    for a in angles { let (s, cs) = f64::sin_cos(a); p.go(cx + cs * from, cy + s * from).line(cx + cs * to, cy + s * to); }
    p.stroke(c, 1.1);
}
fn jolt(p: &mut Pen, r: &Tuck) {
    let share = 1.0 - r.v(K::grip).clamp(0.0, 1.0);
    p.translate(HOME, STAGE.1 / 2.0 + r.v(K::pdy) * share); p.rotate(r.v(K::prot) * share); p.translate(-HOME, -STAGE.1 / 2.0);
}

/// Draws him and all he brought. `pill`: the island's outline on the stage (x, y, width, height). The caller keeps
/// everything inside that outline, except while he hangs out of it.
/// `free`: notes and Zs melt away before they reach what stands left of it.
pub fn paint(p: &mut Pen, r: &Tuck, pill: [f64; 4], free: f64) {
    let peeking = r.outside();
    let energy = r.fx.iter().filter(|e| e.kind == Kind::Ring).map(|e| 1.0 - e.age / 0.35).fold(0.0, f64::max);
    if energy > 0.0 { let [x, y, w, h] = pill; let round = w.min(h) / 2.0 - 0.5; p.begin().round(x + 0.5, y + 0.5, w - 1.0, h - 1.0, round, round).stroke(faint(WHITE, 0.18 * energy), 1.0); }
    // the chair and the light stop a little before the rim
    let inner = !peeking && r.v(K::chair) < CHAIR_GONE;
    if inner { let [x, y, w, h] = pill; let round = (w.min(h) / 2.0 - 1.0).max(0.0); p.save(); p.begin().round(x + 1.0, y + 1.0, w - 2.0, h - 2.0, round, round).clip(); }
    lamp_light(p, r);
    for e in &r.fx { drifter(p, e, free); }
    p.save(); jolt(p, r); cast(p, r, peeking); p.restore();
    if inner { p.restore(); }
    if r.v(K::y) > 3.0 {
        // the edge he holds on to, in front of his body and behind his hands
        p.flat = true;
        p.begin().go(HOME - 14.0, RIM - 1.0).line(HOME + 13.0, RIM - 1.0).stroke(INK, 1.3);
        p.begin().go(HOME - 14.0, RIM).line(HOME + 13.0, RIM).stroke(RIM_LINE, 1.0);
        p.flat = false;
    }
    p.save(); jolt(p, r);
    if peeking { for side in SIDES { let a = arm(r, side); sleeve(p, r, &a); mitt(p, &a); } }
    for e in &r.fx { spark(p, r, e); }
    p.restore();
}
