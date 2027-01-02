//! The bare island: hover to open, away to fold. Prints frames and wake-ups on exit. `island <seconds>`
use std::time::{Duration, Instant};
use tuck::{core::spring::*, ui::{gfx::*, window::*}};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE}};
struct Demo { w: Spring, h: Spring, open: bool, dirty: bool, frames: u32, steps: u32, busy: f64, until: Instant, hwnd: HWND, auto: Option<Instant> }
impl Demo { fn shape(&self) -> Rect { Rect::new((W - self.w.value as f32) / 2.0, 0.0, self.w.value as f32, self.h.value as f32) } 
    fn set(&mut self, open: bool) {
        if open != self.open { self.open = open; self.dirty = true;
            if open { self.h.preset = HEIGHT; self.w.to(420.0); self.h.to_after(240.0, 0.05); } else { self.h.preset = HEIGHT_FOLDING; self.h.to(36.0); self.w.to_after(170.0, 0.05); } }
    }
    fn radius(&self) -> f32 { (self.h.value as f32 / 2.0).min(28.0) } }
impl Scene for Demo {
    fn input(&mut self, i: Input, _: f32, _: f32) {
        if self.auto.is_some() { return; }
        self.set(match i { Input::Leave => false, Input::Move => true, _ => return });
    }
    fn hit(&self, x: f32, y: f32) -> bool { in_rounded(self.shape(), self.radius(), x, y) }
    fn step(&mut self, dt: f64) -> bool {
        if let Some(t) = self.auto { if Instant::now() >= t { self.auto = Some(t + Duration::from_millis(1500)); self.set(!self.open); } }
        self.steps += 1;
        if Instant::now() > self.until { println!("frames {} wakes {} fps while moving {:.1}", self.frames, self.steps, self.frames as f64 / self.busy.max(0.001)); self.until += Duration::from_secs(999); unsafe { let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, Default::default(), Default::default()); } }
        let moving = !self.w.settled() || !self.h.settled();
        self.w.step(dt); self.h.step(dt);
        let d = moving || std::mem::take(&mut self.dirty);
        if d { self.frames += 1; self.busy += dt; }
        d
    }
    fn draw(&mut self, g: &Gfx) {
        let r = self.shape();
        g.rect(r, self.radius(), Color::hex(0));
        g.clip(r, self.radius(), 1.0);
        g.text("18:40", Rect::new(r.x + 20.0, 0.0, r.w - 40.0, 36.0), Text::new(14.0, Color::hex(0xffffff)).bold().center());
        g.text("الموسيقى", Rect::new(r.x + 20.0, 60.0, r.w - 40.0, 40.0), Text::new(24.0, Color::hex(0xffffff)).bold().center());
        g.icon('\u{E701}', Rect::new(r.x + 20.0, 110.0, r.w - 40.0, 40.0), 24.0, Color::hex(0x4aa3dd));
        g.ring(r.cx(), 190.0, 20.0, 4.0, 0.7, Color::hex(0x4aa3dd));
        g.unclip();
    }
    fn wake(&self) -> Option<Instant> { Some(self.auto.map_or(self.until, |a| a.min(self.until))) }
}
fn main() {
    let s = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    run(|hwnd| Box::new(Demo { w: Spring::new(170.0, WIDTH, PX), h: Spring::new(36.0, HEIGHT, PX), open: false, dirty: true, frames: 0, steps: 0, busy: 0.0, until: Instant::now() + Duration::from_secs(s), hwnd, auto: match std::env::args().nth(2).as_deref() { Some("auto") => Some(Instant::now() + Duration::from_millis(1500)), Some(_) => Some(Instant::now() + Duration::from_secs(99)), None => None } })).unwrap();
}
