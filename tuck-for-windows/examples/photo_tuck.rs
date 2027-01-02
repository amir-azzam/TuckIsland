//! Pictures of Tuck in every mood, drawn in memory: nothing appears on the screen. `photo_tuck <folder>` writes
//! `tuck-<scale>.png`, one row a mood, one column an age. `photo_tuck cost [frames]` prints what a frame costs instead.
mod sample;
use tuck::{core::mood::Mood, ui::{gfx::*, slot::{character, Character, Look}}};
use windows::Win32::{Foundation::FILETIME, System::{ProcessStatus::*, Threading::*}};

const PILL: Rect = Rect::new(4.0, 4.0, 160.0 * 36.0 / 28.0, 36.0);
const TILE: (f32, f32) = (214.0, 92.0);
/// The ages; the original's `key` moments are among them.
const SHOTS: [(&str, Mood, [f64; 6]); 7] = [
    ("awake", Mood::Awake, [0.3, 1.4, 2.25, 4.0, 5.2, 9.0]), ("later", Mood::Awake, [60.7, 61.32, 241.3, 243.15, 243.5, 246.2]), ("knock", Mood::Knock, [0.6, 0.98, 1.1, 2.0, 4.2, 5.8]), ("peek", Mood::Peek, [0.6, 1.4, 2.0, 4.1, 5.8, 7.0]),
    ("dance", Mood::Dance, [0.35, 1.2, 3.06, 4.4, 6.0, 7.2]), ("read", Mood::Read, [1.3, 2.4, 3.5, 4.75, 6.3, 7.8]), ("nap", Mood::Nap, [0.4, 2.0, 4.2, 6.4, 7.6, 20.0])];

fn main() {
    let to = std::env::args().nth(1).expect("folder");
    if to == "cost" { return cost(std::env::args().nth(2).and_then(|n| n.parse().ok()).unwrap_or(600)); }
    for scale in [1.0, 1.5, 4.0] {
        let (tw, th) = ((TILE.0 * scale) as usize, (TILE.1 * scale) as usize);
        let (w, h) = (tw * 6, th * SHOTS.len());
        let mut sheet = vec![0u8; w * h * 4];
        let g = Gfx::offscreen(TILE.0, TILE.1, scale).unwrap();
        for (row, (name, mood, ages)) in SHOTS.iter().enumerate() {
            let mut him = character();
            let mut shot = 0;
            for i in 0.. {
                frame(&g, him.as_mut(), *mood, i as f64 / 60.0);
                // the renderer works behind our back: let it catch up, or the waiting frames fill the memory
                if i % 30 == 0 { g.pixels().unwrap(); }
                if (i as f64 / 60.0 - ages[shot]).abs() < 0.005 || i as f64 / 60.0 > ages[shot] {
                    let (pw, ph, px) = g.pixels().unwrap();
                    for y in 0..(ph as usize).min(th) { let at = ((row * th + y) * w + shot * tw) * 4; let n = (pw as usize).min(tw) * 4; sheet[at..at + n].copy_from_slice(&px[y * pw as usize * 4..][..n]); }
                    shot += 1;
                    if shot == ages.len() { break; }
                }
            }
        }
        sample::save(&format!("{to}/tuck-{scale}.png"), (w as u32, h as u32, sheet));
    }
}

fn frame(g: &Gfx, him: &mut dyn Character, mood: Mood, age: f64) {
    g.begin();
    g.rect(PILL, 18.0, Color::hex(0));
    g.outline(PILL.inset(0.5), 18.0, 1.0, Color(1.0, 1.0, 1.0, 0.07));
    let (out, wide) = (him.outside(), him.width(mood));
    if !out { g.clip(PILL, 18.0, 1.0); }
    him.draw(g, Rect::new(PILL.right() - wide, PILL.y, wide, PILL.h), Look { mood, age, beat: 0.0, look: (0.0, 0.0), pill: PILL, free: PILL.x, seated: None });
    if !out { g.unclip(); }
    g.present().unwrap();
}

/// Processor time of all threads, in milliseconds, and private memory in MB.
fn used() -> (f64, f64) { unsafe {
    let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap();
    let ms = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0;
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).unwrap();
    (ms(k) + ms(u), m.PagefileUsage as f64 / 1048576.0)
} }

/// Every frame is waited for, like on the screen. `empty` is the same without him.
fn cost(frames: usize) {
    struct Nobody;
    impl Character for Nobody { fn draw(&mut self, _: &Gfx, _: Rect, _: Look) {} fn moves(&self, _: Look) -> bool { false } }
    let g = Gfx::offscreen(TILE.0, TILE.1, 1.5).unwrap();
    for (name, mood) in [("empty", Mood::Awake), ("awake", Mood::Awake), ("dance", Mood::Dance), ("read", Mood::Read), ("nap", Mood::Nap), ("peek", Mood::Peek), ("read", Mood::Read)] {
        let mut him: Box<dyn Character> = if name == "empty" { Box::new(Nobody) } else { character() };
        let from = used();
        for i in 0..frames { frame(&g, him.as_mut(), mood, i as f64 / 30.0); g.pixels().unwrap(); }
        let to = used();
        println!("{name}: {:.2} ms of processor time a frame, memory {:.1} MB", (to.0 - from.0) / frames as f64, to.1);
    }
}
