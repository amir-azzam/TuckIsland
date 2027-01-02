//! Every pose, large, drawn in memory: `poses <out.png>`, or `poses <out.png> <Act>` for one act over time.
use tuck::{core::{mood::Mood, tuck::{Act, Body, Tuck, FLOOR, HOME}}, ui::{gfx::*, paint::Pen, tuck::art::{self, desk::Behind}}};

#[derive(Clone, Copy, PartialEq)]
enum Under { Nothing, Ledge, /** a side on his right */ Wall, /** he hangs from it */ Above, /** its right side, he leans out */ Edge, /** he looks over it */ Before, Icon }

const DT: f64 = 1.0 / 60.0;
/// Runs one act for `t` seconds the way `core::life` would.
fn him(act: Act, t: f64, face: f64) -> Tuck {
    let mut tuck = Tuck::new();
    if act == Act::None { tuck.follow(Mood::Awake); for _ in 0..(t * 60.0) as usize { tuck.advance(DT, 0.0, (0.0, 0.0)); } return tuck; }
    let before = Body { act: Act::Stand, face, ..Default::default() };
    for _ in 0..40 { tuck.go(&before); tuck.advance(DT, 0.0, (0.0, 0.0)); }
    for n in 0..=(t * 60.0) as usize {
        let t = n as f64 * DT;
        let mut b = Body { act, face, ..Default::default() };
        match act {
            Act::Walk => { b.travel = t * 43.0; b.moved.0 = face * 43.0 * DT; }
            Act::Run => { b.travel = t * 115.0; b.moved.0 = face * 115.0 * DT; }
            Act::Leap => { b.v = (face * 420.0, -260.0); b.moved = (b.v.0 * DT, b.v.1 * DT); }
            Act::Fall => { b.v = (face * 420.0, 320.0); b.moved = (b.v.0 * DT, b.v.1 * DT); }
            Act::Tumble => { b.v = (0.0, 500.0); b.moved = (0.0, 500.0 * DT); }
            Act::Hang => { b.angle = 0.3 * (t * 6.0).sin(); b.hold = [Some((-9.0, -16.6)), Some((9.0, -16.6))]; }
            Act::Haul => { b.k = (t / 0.42).min(1.0); let y = -16.6 * (1.0 - b.k); b.hold = [Some((-9.0, y)), Some((9.0, y))]; }
            Act::Wall => { b.k = (t / 0.3).fract(); let s = |a: f64, b: f64, u: f64| { let k = ((u - a) / (b - a)).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }; let h = if b.k < 0.38 { -4.0 - 9.0 * s(0.0, 0.38, b.k) } else { -13.0 + 9.0 * s(0.38, 1.0, b.k) }; b.hold[(face > 0.0) as usize] = Some((face * 9.8, h)); b.moved.1 = -0.5; }
            Act::Slide => { b.hold[(face > 0.0) as usize] = Some((face * 9.8, -11.5)); b.moved.1 = 160.0 * DT; }
            Act::Carried => b.angle = 0.25 * (t * 5.0).sin(),
            Act::Lean => { if t > 0.25 { b.hold[(face < 0.0) as usize] = Some((face * 0.6, 1.0)); } }
            Act::Peek => { if t > 0.1 { b.hold = [Some((-9.4, 0.3)), Some((9.4, 0.3))]; } }
            _ => {}
        }
        if act == Act::Leap && face < 0.0 { b.k = (t / 0.95).max(0.001); }
        tuck.go(&b);
        tuck.advance(DT, 0.0, (0.0, 0.0));
    }
    tuck
}

fn cell(g: &Gfx, r: Rect, name: &str, act: Act, t: f64, face: f64, under: Under) {
    let k = r.w as f64 / 60.0;
    let (fx, fy) = (r.cx() as f64, r.y as f64 + r.h as f64 * if under == Under::Above { 0.74 } else { 0.72 });
    g.clip(r, 14.0, 1.0);
    g.rect_fade(r, 14.0, Color::hex(0xE88414), Color::hex(0x8A4212), 1.0);
    let u = |v: f64| (v * k) as f32;
    let card = Color::hex(0x3A2413).a(0.92);
    let line = Color(1.0, 0.85, 0.7, 0.35);
    let slab = |q: Rect| { g.rect(q, 10.0, card); g.outline(q, 10.0, 1.0, line); };
    let ledge = Rect::new(r.x - 20.0, fy as f32, r.w + 40.0, r.h);
    match under {
        Under::Ledge => slab(ledge),
        Under::Icon => { slab(ledge); g.rect(Rect::new(fx as f32 + u(11.0), fy as f32 + u(5.0), u(20.0), u(20.0)), u(4.5), Color::hex(0xF4F4F6)); g.circle(fx as f32 + u(21.0), fy as f32 + u(15.0), u(6.0), Color::hex(0x2B78E4)); }
        Under::Wall => slab(Rect::new(fx as f32 + u(9.8), r.y + u(6.0), r.w, r.h)),
        Under::Above => { g.rect(Rect::new(r.x - 20.0, r.y - 20.0, r.w + 40.0, fy as f32 - u(if act == Act::Haul { 16.6 * (1.0 - t / 0.42) } else { 16.6 }) - r.y + 20.0), 0.0, Color::hex(0)); }
        _ => {}
    }
    let tuck = him(act, t, face);
    let behind = match under { Under::Edge => Some(Behind::Side(face)), Under::Before => Some(Behind::Top), _ => None };
    if under == Under::Edge { slab(Rect::new(r.x - 20.0, r.y + u(6.0), fx as f32 - r.x + 20.0, u(37.5))); }
    if under == Under::Before { slab(ledge); }
    let mut p = Pen::new(g);
    p.translate(fx - HOME * k, fy - FLOOR * k); p.scale(k, k);
    if act == Act::None { art::paint(&mut p, &tuck, [-200.0, -200.0, 600.0, 400.0], 0.0); } else { art::paint_free(&mut p, &tuck, behind); }
    drop(p);
    g.text(name, Rect::new(r.x, r.y + 10.0, r.w, 22.0), Text::new(15.0, Color::hex(0xFFFFFF)).medium().center());
    g.unclip();
}

fn save(g: &Gfx, path: &str) {
    let (w, h, mut p) = g.pixels().unwrap();
    for p in p.chunks_exact_mut(4) { p.swap(0, 2); p[3] = 255; }
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&p).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    use Under::*;
    let all: Vec<(&str, Act, f64, f64, Under)> = vec![
        ("As he is today", Act::None, 9.0, 1.0, Ledge), ("Walks", Act::Walk, 0.56, 1.0, Ledge), ("Runs", Act::Run, 0.41, 1.0, Ledge), ("Crouches to jump", Act::Crouch, 0.19, 1.0, Ledge), ("Leaps", Act::Leap, 0.3, 1.0, Nothing), ("Somersault", Act::Leap, 0.36, -1.0, Nothing), ("Comes down", Act::Fall, 0.3, 1.0, Nothing), ("Lands", Act::Land, 0.1, 1.0, Ledge),
        ("Hangs from the notch", Act::Hang, 0.28, 1.0, Above), ("Pulls himself up", Act::Haul, 0.2, 1.0, Above), ("Climbs: reaches", Act::Wall, 0.7, 1.0, Wall), ("Climbs: pulls", Act::Wall, 0.8, 1.0, Wall), ("Slides down", Act::Slide, 0.5, 1.0, Wall), ("Falls", Act::Tumble, 0.42, 1.0, Nothing), ("Sat down hard", Act::Dizzy, 0.55, 1.0, Ledge), ("Shakes it off", Act::Dizzy, 1.12, 1.0, Ledge),
        ("Sits, legs swinging", Act::Sit, 1.4, 1.0, Ledge), ("Music: dances", Act::Dance, 1.35, 1.0, Ledge), ("Music: turns round", Act::Dance, 4.65, 1.0, Ledge), ("Task done: hops for joy", Act::Joy, 0.72, 1.0, Ledge), ("Timer over: rings", Act::Ring, 0.9, 1.0, Ledge), ("Rain", Act::Rain, 1.6, 1.0, Ledge), ("Battery low", Act::Tired, 1.0, 1.0, Ledge), ("Battery low: yawns", Act::Tired, 2.5, 1.0, Ledge),
        ("Night: stretches", Act::Sleep, 0.8, -1.0, Ledge), ("Night: sleeps", Act::Sleep, 5.4, -1.0, Ledge), ("Prayer: sits calmly", Act::Calm, 2.0, 1.0, Ledge), ("Program starts: points", Act::Point, 0.9, 1.0, Icon), ("Message: looks out", Act::Lean, 1.1, 1.0, Edge), ("Peeks over an edge", Act::Peek, 0.8, 1.0, Before), ("Clicked: giggles", Act::Poke, 0.3, 1.0, Ledge), ("Picked up", Act::Carried, 0.5, 1.0, Nothing),
    ];
    if let Some(one) = a.get(2) {
        let shots: Vec<_> = all.iter().filter(|p| format!("{:?}", p.1) == *one).collect();
        let (from, by): (f64, f64) = (a.get(3).map_or(0.0, |s| s.parse().unwrap()), a.get(4).map_or(0.1, |s| s.parse().unwrap()));
        let g = Gfx::offscreen(300.0 * 6.0, 290.0 * 4.0, 1.0).unwrap();
        g.begin();
        for n in 0..24 { let t = from + n as f64 * by; cell(&g, Rect::new((n % 6) as f32 * 300.0 + 3.0, (n / 6) as f32 * 290.0 + 3.0, 294.0, 284.0), &format!("{t:.2}"), shots[0].1, t, shots[0].3, shots[0].4); }
        g.present().unwrap();
        return save(&g, &a[1]);
    }
    let (n, c, gap) = (8, 330.0, 10.0);
    let rows = all.len().div_ceil(n);
    let g = Gfx::offscreen(n as f32 * (c + gap) + gap, rows as f32 * (c + gap) + gap, 1.0).unwrap();
    g.begin();
    g.rect(Rect::new(0.0, 0.0, 4000.0, 4000.0), 0.0, Color::hex(0x1A100A));
    for (i, (name, act, t, face, under)) in all.iter().enumerate() { cell(&g, Rect::new(gap + (i % n) as f32 * (c + gap), gap + (i / n) as f32 * (c + gap), c, c), name, *act, *t, *face, *under); }
    g.present().unwrap();
    save(&g, &a[1]);
}
