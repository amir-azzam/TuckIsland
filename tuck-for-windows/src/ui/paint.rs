//! A pen for drawings made of many curves: paths, round strokes, and transforms and clips that nest. It draws through
//! `Gfx`, inside whatever transform is set there.
use super::gfx::{Color, Gfx, Turn, arc_to};
use std::f64::consts::PI;
use tiny_skia::{FillRule, Path, PathBuilder, Transform};

pub struct Pen<'a> {
    g: &'a Gfx, base: Turn, now: Turn, saved: Vec<(Turn, usize)>, clips: usize, path: PathBuilder, at: (f64, f64), /** the path, once it is drawn */ made: Option<Path>,
    /** ends of strokes are cut flat */ pub flat: bool, /** overlaps are holes */ pub holes: bool,
}

impl<'a> Pen<'a> {
    pub fn new(g: &'a Gfx) -> Self { let base = g.turn(); Self { g, base, now: base, saved: vec![], clips: 0, path: PathBuilder::new(), at: (0.0, 0.0), made: None, flat: false, holes: false } }

    // ---- where
    fn turn(&mut self, m: Transform) { self.now = self.now.pre_concat(m); self.g.set_turn(self.now); }
    pub fn translate(&mut self, x: f64, y: f64) { self.turn(Transform::from_translate(x as f32, y as f32)); }
    pub fn scale(&mut self, x: f64, y: f64) { self.turn(Transform::from_scale(x as f32, y as f32)); }
    pub fn rotate(&mut self, a: f64) { let (s, c) = a.sin_cos(); self.turn(Transform::from_row(c as f32, s as f32, -s as f32, c as f32, 0.0, 0.0)); }
    pub fn save(&mut self) { self.saved.push((self.now, self.clips)); }
    /// Undoes every transform and clip since `save`.
    pub fn restore(&mut self) {
        let Some((m, clips)) = self.saved.pop() else { return };
        while self.clips > clips { self.g.unclip(); self.clips -= 1; }
        self.now = m;
        self.g.set_turn(m);
    }

    // ---- the path
    pub fn begin(&mut self) -> &mut Self { self.path.clear(); self.made = None; self }
    fn to(&mut self, x: f64, y: f64) -> &mut Self { self.at = (x, y); self.made = None; self }
    pub fn go(&mut self, x: f64, y: f64) -> &mut Self { self.path.move_to(x as f32, y as f32); self.to(x, y) }
    pub fn line(&mut self, x: f64, y: f64) -> &mut Self { self.path.line_to(x as f32, y as f32); self.to(x, y) }
    pub fn curve(&mut self, ax: f64, ay: f64, bx: f64, by: f64, x: f64, y: f64) -> &mut Self { self.path.cubic_to(ax as f32, ay as f32, bx as f32, by as f32, x as f32, y as f32); self.to(x, y) }
    /// A curve with one handle.
    pub fn quad(&mut self, c: (f64, f64), to: (f64, f64)) -> &mut Self {
        let a = self.at; let k = 2.0 / 3.0;
        self.curve(a.0 + (c.0 - a.0) * k, a.1 + (c.1 - a.1) * k, to.0 + (c.0 - to.0) * k, to.1 + (c.1 - to.1) * k, to.0, to.1)
    }
    pub fn close(&mut self) -> &mut Self { self.path.close(); self.made = None; self }
    /// Clockwise to the point along an ellipse.
    pub fn arc_to(&mut self, x: f64, y: f64, rx: f64, ry: f64, angle: f64, large: bool) { arc_to(&mut self.path, self.at, (x, y), rx, ry, angle.to_degrees(), large, true); self.to(x, y); }
    /// Part of a circle, clockwise, as a line of its own.
    pub fn arc(&mut self, x: f64, y: f64, r: f64, from: f64, to: f64) -> &mut Self {
        self.go(x + r * from.cos(), y + r * from.sin());
        self.arc_to(x + r * to.cos(), y + r * to.sin(), r, r, 0.0, to - from > PI);
        self
    }
    pub fn circle(&mut self, x: f64, y: f64, r: f64) -> &mut Self { self.ellipse(x, y, r, r, 0.0) }
    pub fn ellipse(&mut self, x: f64, y: f64, rx: f64, ry: f64, angle: f64) -> &mut Self {
        if rx <= 0.0 || ry <= 0.0 { return self; }
        let (dx, dy) = (rx * angle.cos(), rx * angle.sin());
        self.go(x + dx, y + dy);
        self.arc_to(x - dx, y - dy, rx, ry, angle, false);
        self.arc_to(x + dx, y + dy, rx, ry, angle, false);
        self.close()
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> &mut Self { self.go(x, y).line(x + w, y).line(x + w, y + h).line(x, y + h).close() }
    /// A rectangle with its own radius for the upper and the lower corners.
    pub fn round(&mut self, x: f64, y: f64, w: f64, h: f64, top: f64, low: f64) -> &mut Self {
        let (r, b) = (x + w, y + h);
        self.go(x + top, y).line(r - top, y).arc_to(r, y + top, top, top, 0.0, false);
        self.line(r, b - low).arc_to(r - low, b, low, low, 0.0, false);
        self.line(x + low, b).arc_to(x, b - low, low, low, 0.0, false);
        self.line(x, y + top).arc_to(x + top, y, top, top, 0.0, false);
        self.close()
    }

    fn shape(&mut self) -> Option<Path> { if self.made.is_none() { self.made = self.path.clone().finish(); } self.made.clone() }
    fn rule(&self) -> FillRule { if self.holes { FillRule::EvenOdd } else { FillRule::Winding } }

    // ---- ink. The path stays, so it can be filled and then drawn around.
    pub fn fill(&mut self, c: Color) -> &mut Self { if let Some(p) = self.shape() { self.g.fill(&p, self.rule(), c, Transform::identity()); } self }
    pub fn stroke(&mut self, c: Color, width: f64) -> &mut Self { if let Some(p) = self.shape() { self.g.stroke(&p, c, width as f32, !self.flat); } self }
    /// A straight or bent line through the points.
    pub fn bar(&mut self, width: f64, c: Color, points: &[(f64, f64)]) {
        self.begin().go(points[0].0, points[0].1);
        for p in &points[1..] { self.line(p.0, p.1); }
        self.stroke(c, width);
    }
    /// Fills the path moved a little, but only inside the path: light on one side.
    pub fn fill_moved(&mut self, x: f64, y: f64, c: Color) -> &mut Self {
        if let Some(p) = self.shape() { self.g.push(p.clone(), self.rule()); self.g.fill(&p, self.rule(), c, Transform::from_translate(x as f32, y as f32)); self.g.unclip(); }
        self
    }
    /// Until `restore`, nothing is drawn outside the path.
    pub fn clip(&mut self) -> &mut Self { if let Some(p) = self.shape() { self.g.push(p, self.rule()); self.clips += 1; } self }
}

impl Drop for Pen<'_> { fn drop(&mut self) { for _ in 0..self.clips { self.g.unclip(); } self.g.set_turn(self.base); } }

#[cfg(test)]
mod tests {
    use super::*;
    const RED: Color = Color(1.0, 0.0, 0.0, 1.0);
    fn dot(g: &Gfx, x: u32, y: u32) -> [u8; 4] { let (w, _, p) = g.pixels().unwrap(); let i = ((y * w + x) * 4) as usize; p[i..i + 4].try_into().unwrap() }
    #[test] fn transforms_and_clips_nest_and_leave_nothing_behind() {
        let g = Gfx::offscreen(40.0, 40.0, 1.0).unwrap();
        g.begin();
        { let mut p = Pen::new(&g);
          p.save(); p.translate(20.0, 20.0); p.begin().rect(-5.0, -5.0, 10.0, 10.0).clip(); p.rotate(1.0); p.begin().circle(0.0, 0.0, 30.0).fill(RED); p.restore();
          p.begin().rect(0.0, 0.0, 3.0, 3.0).fill(RED); }
        g.rect(super::super::gfx::Rect::new(36.0, 36.0, 4.0, 4.0), 0.0, RED);
        g.present().unwrap();
        assert_eq!([0, 0, 255, 255], dot(&g, 20, 20)); assert_eq!([0; 4], dot(&g, 28, 20));
        assert_eq!([0, 0, 255, 255], dot(&g, 1, 1)); assert_eq!([0, 0, 255, 255], dot(&g, 38, 38));
    }
    #[test] fn holes_stay_empty() {
        let g = Gfx::offscreen(40.0, 40.0, 1.0).unwrap();
        g.begin(); { let mut p = Pen::new(&g); p.holes = true; p.begin().rect(0.0, 0.0, 40.0, 40.0).circle(20.0, 20.0, 8.0).fill(RED); } g.present().unwrap();
        assert_eq!([0; 4], dot(&g, 20, 20)); assert_eq!([0, 0, 255, 255], dot(&g, 3, 3));
    }
}
