//! A damped spring moved by the exact solution of its equation: the same path at any frame rate, and a new target
//! keeps the speed it has. Ported from Atoll (MIT), see THIRD-PARTY-NOTICES.md.

pub const MAX_STEP: f64 = 1.0 / 30.0;
pub const PX: f64 = 0.15;
pub const SCALE: f64 = 0.0006;
pub const FRACTION: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset { pub stiffness: f64, pub damping: f64 }

impl Preset {
    pub const fn new(stiffness: f64, damping: f64) -> Self { Self { stiffness, damping } }
    /// `response`: seconds one swing takes. `ratio`: 1 arrives without overshoot, less bounces.
    pub fn of(response: f64, ratio: f64) -> Self {
        let w = std::f64::consts::TAU / response;
        Self { stiffness: w * w, damping: 2.0 * ratio * w }
    }
    pub fn calm(self) -> Self { Self { damping: 2.0 * self.stiffness.sqrt(), ..self } }
}

// Tuck Island's own springs: opening (24 rad/s, damping 0.62), folding (31, 0.78), from one page to the next (26, 0.86)
pub const WIDTH: Preset = Preset::new(576.0, 29.76);
pub const HEIGHT: Preset = Preset::new(576.0, 29.76);
pub const HEIGHT_FOLDING: Preset = Preset::new(961.0, 48.36);
pub const TURN: Preset = Preset::new(676.0, 44.72);
pub const PRESS: Preset = Preset::new(520.0, 18.0);
pub const JELLY: Preset = Preset::new(420.0, 12.0);
pub const HAND: Preset = Preset::new(1500.0, 72.0);
pub const GLIDE: Preset = Preset::new(560.0, 38.0);

#[derive(Clone, Debug)]
pub struct Spring {
    pub value: f64, pub velocity: f64, target: f64, pub preset: Preset, precision: f64,
    hold: f64, held_target: f64,
}

impl Spring {
    pub fn new(value: f64, preset: Preset, precision: f64) -> Self {
        Self { value, velocity: 0.0, target: value, preset, precision, hold: 0.0, held_target: value }
    }
    pub fn target(&self) -> f64 { self.target }
    pub fn to(&mut self, target: f64) { self.hold = 0.0; self.target = target; }
    /// Sets off for the new target only `delay` seconds from now.
    pub fn to_after(&mut self, target: f64, delay: f64) {
        if delay <= 0.0 { return self.to(target); }
        if target == self.target { return; }
        if self.hold <= 0.0 { self.held_target = self.target; }
        self.hold = delay;
        self.target = target;
    }
    pub fn snap(&mut self, value: f64) { self.value = value; self.target = value; self.velocity = 0.0; self.hold = 0.0; }
    pub fn kick(&mut self, v: f64) { self.velocity += v; }
    pub fn settled(&self) -> bool {
        if self.hold > 0.0 { return false; }
        let x = self.value - self.target;
        let v = self.velocity / self.preset.stiffness.sqrt();
        x * x + v * v < self.precision * self.precision
    }
    pub fn step(&mut self, dt: f64) {
        if !(dt > 0.0) { return; }
        let mut dt = dt.min(MAX_STEP);
        if self.hold > 0.0 {
            let first = dt.min(self.hold);
            self.advance(first, self.held_target);
            self.hold -= first;
            dt -= first;
            if self.hold > 0.0 { return; }
        }
        self.advance(dt, self.target);
        if self.settled() { self.value = self.target; self.velocity = 0.0; }
    }
    fn advance(&mut self, dt: f64, target: f64) {
        if dt <= 0.0 { return; }
        let (k, c) = (self.preset.stiffness, self.preset.damping);
        let (x0, v0) = (self.value - target, self.velocity);
        let w0 = k.sqrt();
        let z = c / (2.0 * w0);
        let (x, v);
        if z < 0.999 {
            let (a, wd) = (z * w0, w0 * (1.0 - z * z).sqrt());
            let e = (-a * dt).exp();
            let (sin, cos) = (wd * dt).sin_cos();
            x = e * (x0 * cos + (v0 + a * x0) / wd * sin);
            v = e * (v0 * cos - (a * v0 + w0 * w0 * x0) / wd * sin);
        } else if z <= 1.001 {
            let (e, b) = ((-w0 * dt).exp(), v0 + w0 * x0);
            x = (x0 + b * dt) * e;
            v = (v0 - w0 * b * dt) * e;
        } else {
            let s = w0 * (z * z - 1.0).sqrt();
            let (r1, r2) = (-z * w0 + s, -z * w0 - s);
            let c2 = (v0 - r1 * x0) / (r2 - r1);
            let c1 = x0 - c2;
            let (e1, e2) = ((r1 * dt).exp(), (r2 * dt).exp());
            x = c1 * e1 + c2 * e2;
            v = r1 * c1 * e1 + r2 * c2 * e2;
        }
        self.value = target + x;
        self.velocity = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(p: Preset, hz: f64, secs: f64) -> Spring {
        let mut s = Spring::new(0.0, p, PX);
        s.to(100.0);
        for _ in 0..(secs * hz).round() as usize { s.step(1.0 / hz); }
        s
    }
    #[test] fn same_path_at_any_refresh_rate() {
        for hz in [120.0, 144.0, 165.0, 30.0] { for p in [WIDTH, JELLY, Preset::of(0.35, 1.0), Preset::of(0.4, 1.6)] {
            let (a, b) = (run(p, 60.0, 1.0 / 3.0), run(p, hz, 1.0 / 3.0));
            assert!(!a.settled());
            assert!((a.value - b.value).abs() < 1e-6 && (a.velocity - b.velocity).abs() < 1e-5);
        } }
    }
    #[test] fn new_target_keeps_the_speed() {
        let mut s = run(WIDTH, 60.0, 0.1);
        let (v, x) = (s.velocity, s.value);
        assert!(v > 100.0);
        s.to(0.0);
        assert_eq!(v, s.velocity);
        s.step(0.0001);
        assert!(s.value > x && (s.value - x - v * 0.0001).abs() < 0.01);
    }
    #[test] fn arrives_exactly_and_stops() {
        let s = run(WIDTH, 60.0, 3.0);
        assert!(s.settled() && s.value == 100.0 && s.velocity == 0.0);
    }
    #[test] fn small_scale_change_is_animated() {
        let mut s = Spring::new(1.0, JELLY, SCALE);
        s.to(1.05);
        s.step(1.0 / 60.0);
        assert!(!s.settled() && s.value > 1.0001 && s.value < 1.03);
    }
    #[test] fn delayed_target_waits_then_goes() {
        let mut s = Spring::new(10.0, HEIGHT, PX);
        s.to_after(50.0, 0.05);
        assert!(!s.settled());
        s.step(0.03); assert_eq!(10.0, s.value);
        s.step(0.03); assert!(s.value > 10.0);
        s.to_after(80.0, 0.05);
        let before = s.value;
        s.step(0.01); assert!(s.value > before);
    }
    #[test] fn long_frame_is_cut() {
        let (mut a, mut b) = (Spring::new(0.0, WIDTH, PX), Spring::new(0.0, WIDTH, PX));
        a.to(100.0); b.to(100.0);
        a.step(0.5); b.step(MAX_STEP);
        assert!((a.value - b.value).abs() < 1e-9);
    }
    #[test] fn calm_spring_never_overshoots() {
        for r in [1.0, 2.0] {
            let mut s = Spring::new(0.0, Preset::of(0.35, r), PX);
            s.to(100.0);
            for _ in 0..300 { s.step(1.0 / 144.0); assert!(s.value <= 100.0 + 1e-9); }
            assert!(s.settled());
        }
    }
}
