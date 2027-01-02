//! Which part of the folded pill costs what: wall milliseconds, drawn in memory.
use std::time::Instant;
use tuck::{core::mood::Mood, ui::{gfx::*, slot::{character, Look}, window::{H, W}}};
fn main() {
    let r = Rect::new(280.0, 14.0, 190.0, 32.0);
    let white = Color::hex(0xffffff);
    let run = |n: &str, f: &mut dyn FnMut(&Gfx, usize)| { let g = Gfx::offscreen(W, H, 1.0).unwrap(); let mut t = Instant::now(); for k in 0..450 { if k == 50 { t = Instant::now(); } g.begin_in(r.inset(-3.0)); f(&g, k); g.present().unwrap(); } println!("{n:34} {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / 400.0); };
    run("nothing", &mut |_, _| {});
    run("a rounded rectangle", &mut |g, _| g.rect(r, 16.0, white));
    run("and its outline", &mut |g, _| { g.rect(r, 16.0, white); g.outline(r, 16.0, 1.0, white); });
    run("a line of text", &mut |g, _| g.text("12:45", r, Text::new(14.0, white)));
    run("a plain rectangle", &mut |g, _| g.rect(r, 0.0, white));
    run("three thin bars", &mut |g, k| for i in 0..3 { g.rect(Rect::new(300.0 + i as f32 * 4.0, 20.0, 2.0, 8.0 + (k % 5) as f32), 1.0, white); });
    run("ten circles", &mut |g, k| for i in 0..10 { g.circle(300.0 + i as f32 * 9.0 + (k % 7) as f32 * 0.1, 30.0, 3.0, white); });
    run("an icon", &mut |g, _| g.icon('\u{E769}', r, 18.0, white));
    for m in [Mood::Awake, Mood::Dance, Mood::Read, Mood::Nap] {
        let mut c = character(); c.settle(m);
        let mut age = 8.0; let who = Rect::new(430.0, 14.0, 40.0, 32.0);
        run(&format!("Tuck, {m:?}"), &mut |g, k| { age += 1.0 / 30.0; c.draw(g, who, Look { mood: m, age, beat: (k as f32 * 0.4).sin().abs(), look: (0.2, 0.1), pill: r, free: 330.0, seated: None }); });
    }
}
