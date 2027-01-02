//! Tuck out on the desktop: the same shapes in the same order, plus what he brings along there (umbrella, hand bell,
//! dizzy stars, dust, confetti). Drawn around his feet at (HOME, FLOOR).
use super::*;
use crate::core::tuck::Act;

/// He stands behind an edge: nothing of him shows on the far side of it, except his hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behind { /** a side; he looks out to the right (1) or left (-1) */ Side(f64), /** an upper edge */ Top }

const BITS: [Color; 5] = [HAT, BELL, WHITE, COVER_LIT, RIDGE];

fn umbrella(p: &mut Pen, r: &Tuck, a: &Arm) {
    let up = r.v(K::prop).clamp(0.0, 1.1);
    if up < 0.05 { return; }
    p.save();
    p.translate(a.wrist.0, a.wrist.1); p.rotate(-0.2 + 0.03 * (r.t * 1.3).sin());
    let top = -mix(8.0, 21.5, up);
    p.bar(2.9, INK, &[(0.0, 4.0), (0.0, top - 2.6)]);
    p.bar(1.1, SILVER, &[(0.0, 4.0), (0.0, top - 2.4)]);
    p.begin().arc(-1.5, 4.0, 1.5, 0.0, PI).stroke(INK, 2.7).stroke(BELL, 1.2);
    // the canopy opens
    let (w, h) = (16.0 * up, 10.5 * (0.7 + 0.3 * up));
    let rim = top + h - 1.5;
    let cover = |p: &mut Pen| {
        p.begin().go(-w, rim).curve(-w * 0.95, top - 1.5, -w * 0.45, top - 2.0, 0.0, top - 2.0).curve(w * 0.45, top - 2.0, w * 0.95, top - 1.5, w, rim);
        for i in 0..4 { let from = w - i as f64 * w / 2.0; p.quad((from - w / 4.0, rim - 2.6), (from - w / 2.0, rim)); }
        p.close();
    };
    cover(p); p.stroke(INK, 2.2).fill(HAT);
    p.save(); cover(p); p.clip();
    p.begin().go(0.0, top - 2.0).curve(-w * 0.35, top, -w * 0.5, rim - 3.0, -w * 0.5, rim).line(0.0, rim).close().fill(FACE);
    p.begin().go(0.0, top - 2.0).curve(w * 0.35, top, w * 0.5, rim - 3.0, w * 0.5, rim).line(w, rim).line(w, top - 2.0).close().fill(FACE);
    p.begin().go(-w * 0.86, rim - 4.2).quad((-w * 0.7, top + 0.4), (-w * 0.3, top - 0.8)).stroke(RIDGE, 0.9);
    p.restore();
    p.restore();
}
fn rain(p: &mut Pen, r: &Tuck, a: &Arm) {
    let up = r.v(K::prop).clamp(0.0, 1.0);
    for i in 0..9 {
        let n = i as f64;
        let k = (r.t * 1.9 + n * 0.37).fract();
        let x = a.wrist.0 - 5.0 + (n - 4.0) * 4.6;
        // over him it ends on the canopy
        let end = if (n - 4.0).abs() < 3.6 { a.wrist.1 - 23.0 + (n - 4.0).powi(2) * 0.55 } else { FLOOR };
        let y = mix(end - 24.0, end, k);
        p.begin().go(x + 0.7, y - 2.6).line(x, y).stroke(faint(INK, 0.35 * up), 1.9).stroke(faint(RIDGE, up * smooth(k, 0.0, 0.2)), 1.05);
        if k > 0.86 { let s = (k - 0.86) * 16.0; p.begin().go(x - 0.6, end - 0.4).line(x - 0.9 - s, end - 1.0 - s * 0.6).go(x + 0.6, end - 0.4).line(x + 0.9 + s, end - 1.0 - s * 0.6).stroke(faint(RIDGE, up), 0.8); }
    }
}
fn hand_bell(p: &mut Pen, r: &Tuck, a: &Arm) {
    let up = r.v(K::prop).clamp(0.0, 1.0);
    if up < 0.05 { return; }
    p.save();
    p.translate(a.wrist.0, a.wrist.1); p.rotate(0.35 + 0.55 * (r.t * 27.0).sin()); p.scale(up, up);
    p.bar(3.0, INK, &[(0.0, 0.5), (0.0, -4.6)]);
    p.bar(1.4, POLE_WARM, &[(0.0, 0.5), (0.0, -4.6)]);
    p.begin().circle(1.4 * (r.t * 27.0).cos(), -13.0, 1.5).stroke(INK, 1.4).fill(BELL_LOW);
    let shape = |p: &mut Pen| { p.begin().go(-1.6, -4.4).curve(-3.6, -5.4, -3.0, -9.2, -5.0, -11.6).line(5.0, -11.6).curve(3.0, -9.2, 3.6, -5.4, 1.6, -4.4).close(); };
    shape(p); p.stroke(INK, 2.2).fill(BELL);
    p.save(); shape(p); p.clip(); p.begin().rect(1.2, -12.0, 5.0, 8.0).fill(BELL_LOW); p.restore();
    p.bar(1.5, BELL_LOW, &[(-4.8, -11.5), (4.8, -11.5)]);
    p.begin().go(-1.5, -6.2).quad((-2.0, -8.4), (-2.6, -9.8)).stroke(BELL_HOT, 0.9);
    p.restore();
}
fn finger(p: &mut Pen, a: &Arm) {
    let (dx, dy) = (a.wrist.0 - a.elbow.0, a.wrist.1 - a.elbow.1);
    let l = dx.hypot(dy).max(0.01);
    let tip = (a.wrist.0 + dx / l * 4.4, a.wrist.1 + dy / l * 4.4);
    p.bar(3.2, INK, &[a.wrist, tip]);
    p.bar(1.5, HAT, &[a.wrist, tip]);
}
fn star(p: &mut Pen, x: f64, y: f64, size: f64, turn: f64, c: Color) {
    p.begin();
    for i in 0..10 { let a = turn + i as f64 * PI / 5.0 - QUARTER; let q = if i % 2 == 0 { size } else { size * 0.45 }; let (px, py) = (x + a.cos() * q, y + a.sin() * q); if i == 0 { p.go(px, py); } else { p.line(px, py); } }
    p.close().stroke(INK, 1.3).fill(c);
}
fn stars(p: &mut Pen, r: &Tuck, front: bool) {
    if r.t > 1.1 || r.t < 0.1 { return; }
    let (cx, cy) = r.at(0.0, -19.0);
    let show = smooth(r.t, 0.1, 0.3) * (1.0 - smooth(r.t, 0.8, 1.1));
    for i in 0..3 {
        let a = r.t * 6.5 + i as f64 * PI * 2.0 / 3.0;
        if (a.sin() > 0.0) == front { star(p, cx + a.cos() * 11.5, cy + a.sin() * 3.0, 2.3 * show, a, BELL_HOT); }
    }
}
/// Rises from him and fades, with an ink edge: it has to show on any wallpaper.
fn riser(p: &mut Pen, e: &Effect) {
    let k = e.age / e.life;
    let show = smooth(k, 0.0, 0.12) * (1.0 - smooth(k, 0.65, 1.0));
    match e.kind {
        Kind::Tune => {
            let side = if e.n % 2 == 0 { -1.0 } else { 1.0 };
            let c = if e.n % 3 == 0 { RIDGE } else { FACE };
            p.save(); p.translate(e.x + side * 9.0 * k + (e.age * 5.0).sin() * 1.2, e.y - 15.0 * k); p.rotate(0.2 * (e.age * 4.0).sin()); p.scale(1.05, 1.05);
            for (c, w) in [(faint(INK, 0.8 * show), 2.0f64), (faint(c, show), 0.0)] {
                p.begin().ellipse(-1.0, 2.6, 1.7, 1.3, -0.35).stroke(c, w.max(0.01)).fill(c);
                p.begin().go(0.3, 2.4).line(0.3, -3.4).quad((0.7, -1.7), (2.8, -0.9)).stroke(c, 1.0 + w);
            }
            p.restore();
        }
        Kind::Zz => {
            let z = 1.5 + 1.7 * k;
            p.save(); p.translate(e.x + 3.0 * k + (e.age * 2.4).sin() * 1.4, e.y - 14.0 * k); p.rotate(-0.12);
            p.begin().go(-z, -z * 1.1).line(z, -z * 1.1).line(-z, z * 1.1).line(z, z * 1.1).stroke(faint(INK, 0.8 * show), 2.9).stroke(faint(WHITE, show), 1.25);
            p.restore();
        }
        Kind::Puff => {
            let side = if e.n % 2 == 0 { -1.0 } else { 1.0 };
            p.begin().circle(e.x + side * 5.5 * k, e.y - 2.4 * k, 0.8 + 1.5 * k).fill(faint(FACE, 0.75 * (1.0 - k)));
        }
        Kind::Bit => {
            let a = -QUARTER + (((e.n * 5) % 7) as f64 - 3.0) * 0.36;
            let push = 1.0 - (1.0 - k).powi(2);
            let far = 15.0 + ((e.n * 3) % 5) as f64 * 2.0;
            p.save(); p.translate(e.x + a.cos() * far * push, e.y + a.sin() * far * 0.8 * push + 20.0 * k * k); p.rotate(e.age * 9.0 + e.n as f64);
            let c = 1.0 - smooth(k, 0.7, 1.0);
            p.begin().rect(-1.1, -0.7, 2.2, 1.4).stroke(faint(INK, 0.7 * c), 0.9).fill(faint(BITS[e.n % BITS.len()], c));
            p.restore();
        }
        _ => {}
    }
}

pub fn paint(p: &mut Pen, r: &Tuck, behind: Option<Behind>) {
    let act = r.acting();
    let [left, right] = SIDES.map(|s| arm(r, s));
    for e in &r.fx { riser(p, e); if e.kind == Kind::Ring { let k = e.age / e.life; p.begin().circle(e.x, e.y, 5.0 + 11.0 * k).stroke(faint(INK, 0.5 * (1.0 - k)), 2.2).stroke(faint(WHITE, 0.9 * (1.0 - k)), 1.1); } }
    p.save();
    match behind {
        Some(Behind::Side(f)) => { if f > 0.0 { p.begin().rect(HOME, FLOOR - 60.0, 80.0, 120.0); } else { p.begin().rect(HOME - 80.0, FLOOR - 60.0, 80.0, 120.0); } p.clip(); }
        Some(Behind::Top) => { p.begin().rect(HOME - 80.0, FLOOR - 80.0, 160.0, 80.0).clip(); }
        None => {}
    }
    if act == Act::Dizzy { stars(p, r, false); }
    if act == Act::Rain { rain(p, r, &right); umbrella(p, r, &right); }
    if act == Act::Ring { hand_bell(p, r, &right); }
    // turned to one side, the arm on that side is behind him
    let turned = r.v(K::side_on);
    let mut arms = [&left, &right];
    if turned < 0.0 { arms.swap(0, 1); }
    let [near, far] = arms;
    // asleep they lie under his cheek, over his head they are in front of the hat
    let hidden = turned.abs() > 0.2 && !matches!(act, Act::Hang | Act::Haul | Act::Wall | Act::Slide);
    if hidden { sleeve(p, r, far); if act == Act::Point { finger(p, far); } mitt(p, far); }
    character(p, r);
    if !hidden { sleeve(p, r, far); }
    sleeve(p, r, near);
    if !hidden { if act == Act::Point { finger(p, far); } mitt(p, far); }
    mitt(p, near);
    if act == Act::Dizzy { stars(p, r, true); }
    p.restore();
    if behind.is_some() { for (a, h) in [(&left, r.hands[0]), (&right, r.hands[1])] { if h.2 > 0.5 { mitt(p, a); } } }
}
