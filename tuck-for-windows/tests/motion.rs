use tuck::core::{dock::*, motion::{Event::{self, *}, *}};

const IDS: [&str; 5] = ["a", "b", "c", "d", "e"];

struct Sim { m: Motion, t: f64, hz: f64 }
impl Sim {
    fn at(hz: f64) -> Self {
        let mut s = Self { m: Motion::new(Stand::Rest), t: 100.0, hz };
        s.send(&[Pins(&IDS)]);
        s.settle();
        s
    }
    fn new() -> Self { Self::at(60.0) }
    fn send(&mut self, e: &[Event]) -> Frame { self.m.step(self.t, true, e).clone() }
    fn tick(&mut self) -> Frame { self.t += 1.0 / self.hz; self.m.step(self.t, true, &[]).clone() }
    fn run(&mut self, secs: f64) -> Frame { for _ in 0..(secs * self.hz).round() as usize { self.tick(); } self.m.frame().clone() }
    fn settle(&mut self) -> Frame { for _ in 0..2000 { if !self.tick().again { return self.m.frame().clone(); } } panic!("never rests") }
    fn icon(&self, id: &str) -> Icon { icon(self.m.frame(), id) }
}
fn icon(f: &Frame, id: &str) -> Icon { f.icons.iter().find(|i| i.id == id).unwrap().clone() }
fn home(n: usize, pins: usize) -> f32 { icon_x(n) + ICON / 2.0 - wide(pins) / 2.0 }
fn near(a: f32, b: f32) -> bool { (a - b).abs() < 0.05 }
/// The wave's middle on this icon, as the window would give it.
fn over(n: usize) -> Event<'static> { Wave(Some(icon_x(n) + ICON / 2.0)) }

/// The largest change between two pictures, of anything that is drawn.
fn jump(a: &Frame, b: &Frame) -> f32 {
    let mut most = [a.up - b.up, a.left - b.left, a.right - b.right, (a.opacity - b.opacity) * 50.0, (a.start_scale - b.start_scale) * 56.0].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    for i in &a.icons {
        if let Some(j) = b.icons.iter().find(|j| j.id == i.id) {
            for v in [i.x - j.x, i.lift - j.lift, (i.scale - j.scale) * ICON, (i.opacity - j.opacity) * 50.0, (i.dot - j.dot) * 6.0] { most = most.max(v.abs()); }
        }
    }
    most
}
/// Sends the events and looks at the picture drawn a millisecond later: it must be where the last one was.
fn smooth(s: &mut Sim, e: &[Event], what: &str) {
    let before = s.m.frame().clone();
    s.t += 0.001;
    let after = s.send(e);
    assert!(jump(&before, &after) < 2.5, "{what}: jumps {}", jump(&before, &after));
}

#[test] fn at_rest_there_is_nothing_to_draw() {
    let mut s = Sim::new();
    let f = s.tick();
    assert!(!f.draw && !f.again && !f.unseen);
    for (n, id) in IDS.iter().enumerate() { let i = s.icon(id); assert!(near(i.x, home(n, 5)) && i.scale == 1.0 && i.lift == 0.0 && i.opacity == 1.0 && i.dot == 0.0); }
    assert!(near(f.right - f.left, wide(5)) && f.up == GAP);
}

#[test] fn an_app_being_started_hops_until_its_window() {
    let mut s = Sim::new();
    s.send(&[Launch("b")]);
    let f = s.run(HOP / 2.0);
    assert!((icon(&f, "b").lift - HOP_HIGH).abs() < 0.5 && f.draw && f.again && icon(&f, "a").lift == 0.0);
    s.run(HOP * 2.0);
    // the window comes in the middle of a hop: the hop is finished, not cut
    let top = s.icon("b").lift;
    smooth(&mut s, &[Running("b", true)], "window appears");
    assert!(top > 20.0 && s.icon("b").lift > 20.0);
    let f = s.run(HOP);
    assert!(icon(&f, "b").lift == 0.0);
    s.settle();
    assert_eq!(s.icon("b").dot, 1.0);
}

#[test] fn without_a_window_it_stops_after_eight_seconds() {
    let mut s = Sim::new();
    s.send(&[Launch("a")]);
    assert!(s.run(7.6).again && s.icon("a").lift > 0.0);
    let f = s.run(0.5);
    assert!(!f.again && icon(&f, "a").lift == 0.0);
}

#[test] fn a_second_start_keeps_the_beat() {
    let mut s = Sim::new();
    s.send(&[Launch("a")]);
    s.run(3.0 + HOP / 3.0);
    smooth(&mut s, &[Launch("a")], "started again");
    assert!(s.run(7.0).again);
    assert!(!s.run(1.8).again);
}

#[test] fn the_bar_slides_with_a_soft_settle() {
    let mut s = Sim::new();
    s.send(&[Stands(Stand::Gone)]);
    let mut lowest = GAP;
    for _ in 0..90 { let f = s.tick(); assert!(f.up <= lowest + 1e-3, "straight out"); lowest = f.up; }
    let f = s.tick();
    assert!(f.unseen && !f.again && !f.draw && f.up == GONE);
    s.send(&[Stands(Stand::Rest)]);
    let (mut high, mut frames) = (GONE, 0);
    while s.tick().again { high = high.max(s.m.frame().up); frames += 1; assert!(frames < 200); }
    assert!(high > GAP + 1.0 && high < GAP + 5.0, "a little past: {high}");
    assert!(s.m.frame().up == GAP && s.m.frame().opacity == 1.0);
}

#[test] fn turned_back_halfway_it_does_not_jump() {
    let mut s = Sim::new();
    for stand in [Stand::Gone, Stand::Rest, Stand::Gone, Stand::Lifted] {
        smooth(&mut s, &[Stands(stand)], "bar turns");
        let mut last = s.m.frame().clone();
        for _ in 0..5 { let f = s.tick(); assert!(jump(&last, &f) < 30.0); last = f; }
    }
    assert_eq!(s.settle().up, LIFT);
}

#[test] fn the_wave_comes_and_goes() {
    let mut s = Sim::new();
    smooth(&mut s, &[over(2)], "mouse enters");
    let early = s.run(0.05);
    let full = s.settle();
    assert!(icon(&early, "c").scale > 1.0 && icon(&early, "c").scale < 1.0 + GROW);
    assert!(near(icon(&full, "c").scale, 1.0 + GROW) && icon(&full, "b").scale > 1.05 && full.right - full.left > wide(5) + 20.0);
    smooth(&mut s, &[Wave(None)], "mouse leaves");
    s.run(0.04);
    // back at the other end before the wave was gone
    smooth(&mut s, &[over(0)], "mouse returns elsewhere");
    let mut last = s.m.frame().clone();
    for _ in 0..40 { let f = s.tick(); assert!(jump(&last, &f) < 20.0, "{}", jump(&last, &f)); last = f; }
    s.settle();
    assert!(near(s.icon("a").scale, 1.0 + GROW));
    s.send(&[Wave(None)]);
    let f = s.settle();
    assert!(f.icons.iter().all(|i| i.scale == 1.0) && near(f.right - f.left, wide(5)));
}

#[test] fn a_dragged_icon_springs_into_place() {
    let mut s = Sim::new();
    s.send(&[over(0), Press("a")]);
    s.settle();
    // picked up where it is, 8 right of its middle
    let from = icon_x(0) + ICON / 2.0 + 8.0;
    smooth(&mut s, &[Drag("a", from)], "picked up");
    for step in 1..=40 { s.t += 1.0 / 60.0; s.send(&[Drag("a", from + step as f32 * 6.0)]); }
    let f = s.settle();
    assert!(f.icons.last().unwrap().held && near(icon(&f, "a").lift, HELD_UP));
    let at = from + 240.0 - wide(5) / 2.0;
    assert!(near(icon(&f, "a").x, at), "under the pointer: {} {at}", icon(&f, "a").x);
    assert!(near(icon(&f, "d").x, home(2, 5)) && near(icon(&f, "e").x, home(4, 5)), "the others made room");
    smooth(&mut s, &[Drop], "let go");
    // it comes from one side of its place and goes a little over to the other
    let side = (at - home(3, 5)).signum();
    let mut past = 0.0f32;
    while s.tick().again { past = past.max(-side * (s.icon("a").x - home(3, 5))); }
    let i = s.icon("a");
    assert!(near(i.x, home(3, 5)) && i.lift == 0.0 && !i.held && past > 0.3, "a little past its place: {past}");
    // the window then tells of the same order
    s.send(&[Pins(&["b", "c", "d", "a", "e"])]);
    assert!(!s.tick().draw);
}

#[test] fn caught_again_or_given_up_halfway() {
    let mut s = Sim::new();
    s.send(&[Drag("b", icon_x(3))]);
    s.run(0.1);
    smooth(&mut s, &[Drop], "let go");
    s.run(0.05);
    smooth(&mut s, &[Drag("b", icon_x(0))], "caught again");
    s.run(0.05);
    smooth(&mut s, &[Cancel], "given up");
    let f = s.settle();
    assert!(f.icons.iter().all(|i| !i.held && i.lift == 0.0));
}

#[test] fn an_unpinned_icon_shrinks_away() {
    let mut s = Sim::new();
    s.send(&[Running("c", true)]);
    s.settle();
    smooth(&mut s, &[Pins(&["a", "b", "d", "e"])], "unpinned");
    let f = s.run(0.1);
    let c = icon(&f, "c");
    assert!(c.leaving && c.scale < 0.9 && c.scale > 0.0 && c.opacity == c.scale && c.dot < 1.0);
    assert!(f.right - f.left < wide(5) && f.right - f.left > wide(4));
    let f = s.settle();
    assert!(f.icons.len() == 4 && near(f.right - f.left, wide(4)) && near(icon(&f, "d").x, home(2, 4)));
    // pinned: grows from nothing; unpinned and back halfway: from where it is
    s.send(&[Pins(&["a", "b", "d", "e", "c"])]);
    assert!(s.icon("c").scale < 0.3);
    s.run(0.1);
    smooth(&mut s, &[Pins(&["a", "b", "d", "e"])], "away again");
    s.run(0.04);
    smooth(&mut s, &[Pins(&["a", "b", "d", "e", "c"])], "and back");
    assert!(icon(&s.settle(), "c").scale == 1.0);
}

#[test] fn the_dot_fades() {
    let mut s = Sim::new();
    s.send(&[Running("d", true)]);
    let on = s.run(0.08);
    assert!(icon(&on, "d").dot > 0.1 && icon(&on, "d").dot < 0.95);
    smooth(&mut s, &[Running("d", false)], "gone halfway");
    s.settle();
    assert_eq!(s.icon("d").dot, 0.0);
}

#[test] fn a_press_gives_and_comes_back() {
    let mut s = Sim::new();
    smooth(&mut s, &[Press("e")], "pressed");
    assert!(s.run(0.15).icons[4].scale < 1.0 - PRESSED * 0.9);
    smooth(&mut s, &[Release], "released");
    assert_eq!(s.settle().icons[4].scale, 1.0);
    // a click too quick to see still shows
    s.send(&[Press("e"), Press(START_ID)]);
    s.send(&[Release]);
    let f = s.run(0.05);
    assert!(f.icons[4].scale < 0.97 && f.start_scale < 0.97, "{} {}", f.icons[4].scale, f.start_scale);
    let f = s.settle();
    assert!(f.icons[4].scale == 1.0 && f.start_scale == 1.0);
}

/// Everything at once; where it all is after `secs`.
fn busy(hz: f64, secs: f64) -> Frame {
    let mut s = Sim::at(hz);
    s.send(&[Stands(Stand::Lifted), over(2), Launch("a"), Running("b", true), Pins(&["a", "b", "c", "e"])]);
    s.run(secs)
}
#[test] fn the_same_at_60_and_144_and_after_a_dropped_frame() {
    for secs in [0.0625, 0.125, 0.25, 0.5] {
        // a whole number of frames at both
        let (a, b) = (busy(48.0, secs), busy(144.0, secs));
        assert!(jump(&a, &b) < 0.02, "{secs}: {}", jump(&a, &b));
    }
    for secs in [0.25, 0.5] {
        let want = busy(60.0, secs);
        assert!(jump(&want, &busy(144.0, secs)) < 0.02);
        // one frame, the whole time late
        let late = busy(1.0 / secs, secs);
        assert!(jump(&want, &late) < 0.02, "{secs}: {}", jump(&want, &late));
    }
}

#[test] fn a_long_rest_is_not_motion() {
    let mut s = Sim::new();
    s.t += 3600.0;
    let f = s.send(&[Stands(Stand::Gone)]);
    assert!(f.up > 0.0 && f.again);
}

#[test] fn animations_switched_off() {
    let mut m = Motion::new(Stand::Gone);
    let f = m.step(1.0, false, &[Pins(&IDS), Stands(Stand::Rest), over(2), Launch("a"), Running("b", true)]).clone();
    assert!(f.draw && !f.again && f.up == GAP);
    assert!(near(icon(&f, "c").scale, 1.0 + GROW) && icon(&f, "a").lift == 0.0 && icon(&f, "b").dot == 1.0);
    assert!(!m.step(1.1, false, &[]).draw);
    let f = m.step(1.2, false, &[Wave(None), Pins(&["a", "b"])]).clone();
    assert!(f.icons.len() == 2 && !f.again && near(f.right - f.left, wide(2)) && near(icon(&f, "b").x, home(1, 2)));
    let f = m.step(1.3, false, &[Drag("a", 9999.0)]).clone();
    assert!(!f.again && near(icon(&f, "a").x, (wide(2) - ICON) / 2.0) && near(icon(&f, "b").x, home(0, 2)));
    let f = m.step(1.4, false, &[Drop, Stands(Stand::Gone)]).clone();
    assert!(f.unseen && !f.again);
    // switched off while things move: they are there at once
    let mut s = Sim::new();
    s.send(&[Launch("a"), over(1), Stands(Stand::Lifted)]);
    s.run(0.05);
    let f = s.m.step(s.t + 0.016, false, &[]).clone();
    assert!(!f.again && f.up == LIFT && icon(&f, "a").lift == 0.0);
}

#[test] fn hidden_it_stops_and_the_hop_is_still_known() {
    let mut s = Sim::new();
    s.send(&[Launch("a"), Stands(Stand::Gone)]);
    let f = s.run(1.0);
    assert!(f.unseen && !f.again);
    s.t += 2.0;
    s.send(&[Stands(Stand::Rest)]);
    assert!(s.run(0.3).again && s.icon("a").lift > 0.0);
    s.send(&[Stands(Stand::Gone)]);
    s.run(1.0);
    s.t += 20.0;
    s.send(&[Stands(Stand::Rest)]);
    assert!(s.settle().icons.iter().all(|i| i.lift == 0.0));
}

#[test] fn anything_in_any_order_never_breaks() {
    let lists: [&[&str]; 4] = [&IDS, &["b", "a"], &[], &["e", "d", "c", "b", "a", "f"]];
    let mut s = Sim::new();
    let mut r = 1u32;
    for _ in 0..20000 {
        r ^= r << 13; r ^= r >> 17; r ^= r << 5;
        let id = ["a", "b", "c", "f", ""][(r >> 8) as usize % 5];
        let x = (r >> 16) as f32 % 700.0 - 100.0;
        let e = [Pins(lists[(r >> 4) as usize % 4]), Stands([Stand::Rest, Stand::Lifted, Stand::Gone][(r >> 6) as usize % 3]), Wave((r & 64 > 0).then_some(x)), Press(id), Release, Launch(id), Running(id, r & 128 > 0), Drag(id, x), Drop, Cancel][r as usize % 10];
        s.t += [0.0, 0.007, 0.016, 0.3][(r >> 24) as usize % 4];
        let f = s.send(&[e]);
        assert!(f.icons.iter().all(|i| [i.x, i.lift, i.scale, i.opacity, i.dot].iter().all(|v| v.is_finite()) && i.scale >= 0.0 && i.scale < 1.6), "{f:?}");
    }
    s.send(&[Pins(&IDS), Wave(None), Cancel, Release, Stands(Stand::Rest)]);
    s.run(9.0);
    let f = s.tick();
    assert!(!f.draw && !f.again && f.icons.len() == 5);
}
