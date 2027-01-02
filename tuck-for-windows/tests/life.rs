//! The trips without a screen: paths, places that change under him, interruptions, manners.
use tuck::{core::{life::{Event::{self, *}, *}, tuck::{Act, Tuck}}, ui::out};

const DT: f64 = 1.0 / 60.0;
fn at(id: Id, l: f32, t: f32, w: f32, h: f32, scale: f32) -> Place { Place { id, l, t, r: l + w, b: t + h, scale } }
const MUSIC: Id = Id::Widget(Widget::Music);
const TODO: Id = Id::Widget(Widget::Todo);
const PRAYER: Id = Id::Widget(Widget::Prayer);
const WEATHER: Id = Id::Widget(Widget::Weather);
/// He sits a little lower than the notch's edge.
const SEAT: Home = Home { x: 1110.0, y: 28.0, edge: 22.0, k: 32.0 / 28.0, scale: 1.0, shut: false };
/// His desktop as in desktop-all.png.
fn desktop() -> World {
    World { home: SEAT, over: vec![], screens: vec![([0.0, 0.0, 1920.0, 1080.0], 1.0)], places: vec![
        at(Id::Notch, 784.0, 0.0, 352.0, 22.0, 1.0), at(Id::Dock, 727.0, 977.0, 466.0, 83.0, 1.0),
        at(Id::Widget(Widget::Other(0)), 24.0, 24.0, 228.0, 108.0, 1.0), at(MUSIC, 24.0, 144.0, 228.0, 148.0, 1.0), at(TODO, 24.0, 304.0, 228.0, 168.0, 1.0), at(Id::Widget(Widget::Other(3)), 24.0, 484.0, 228.0, 128.0, 1.0),
        at(PRAYER, 1724.0, 24.0, 168.0, 168.0, 1.0), at(WEATHER, 1664.0, 204.0, 108.0, 128.0, 1.0)] }
}
struct Sim { life: Life, him: Tuck, t: f64, path: Vec<Frame>, lively: bool }
impl Sim {
    fn new() -> Self { let mut s = Sim { life: Life::new(), him: Tuck::new(), t: 100.0, path: vec![], lively: true }; s.tell(Places(desktop())); s }
    fn tell(&mut self, e: Event) -> Frame { let f = self.life.step(self.t, self.lively, &[e]); self.path.push(f); f }
    fn run(&mut self, secs: f64) -> Frame {
        let mut f = self.life.step(self.t, self.lively, &[]);
        for _ in 0..(secs / DT).round() as usize {
            self.t += DT; f = self.life.step(self.t, self.lively, &[]);
            out::pose(&mut self.him, &f, DT, self.lively);
            assert!(f.x.is_finite() && f.y.is_finite() && self.him.hat.iter().all(|b| b.x.is_finite() && b.y.is_finite() && b.x.abs() < 2000.0), "{f:?}");
            self.path.push(f);
        }
        f
    }
    /// Until he does this; how long it took.
    fn until(&mut self, act: Act) -> f64 { let from = self.t; while self.run(DT).body.act != act { assert!(self.t - from < 20.0, "never {act:?}, is {:?} at {:?}", self.path.last().unwrap().body.act, self.life.on()); } self.t - from }
    fn home(&mut self) -> f64 { self.until(Act::None) }
    /// No two pictures in a row further apart than half of him, unless he faded.
    fn no_leaps(&self, from: usize) { for w in self.path[from..].windows(2) { if w[1].alpha < 1.0 || w[0].alpha < 1.0 { continue; } let d = (w[1].x - w[0].x).hypot(w[1].y - w[0].y); assert!(d < 46.0 * w[1].k / UNIT, "leapt {d}: {:?} -> {:?}", w[0], w[1]); } }
}
fn moved(change: impl Fn(&mut Vec<Place>)) -> Event { let mut w = desktop(); change(&mut w.places); Places(w) }

#[test] fn every_way_between_all_places_arrives_and_is_smooth() {
    let reasons = [(Music(true), Act::Dance, MUSIC), (Ticked, Act::Joy, TODO), (Rain(true), Act::Rain, WEATHER), (Night(true), Act::Sleep, Id::Dock), (App(933.0), Act::Point, Id::Dock)];
    for (a, act_a, place_a) in &reasons { for (b, act_b, place_b) in &reasons {
        let mut s = Sim::new();
        s.tell(a.clone());
        let took = s.until(*act_a);
        assert!(took < 6.0, "{a:?} took {took}");
        assert_eq!(s.life.on(), On::Top(*place_a));
        // what he does ends first, so that the next reason is taken up whatever its rank
        s.run(0.5);
        match a { Music(_) => { s.tell(Music(false)); } Rain(_) => { s.tell(Rain(false)); } Night(_) => { s.tell(Night(false)); } _ => {} }
        s.tell(b.clone());
        if act_a != act_b { let took = s.until(*act_b); assert!(took < 16.0, "{a:?} to {b:?} took {took}"); assert_eq!(s.life.on(), On::Top(*place_b)); }
        let y = desktop().get(*place_b).unwrap().t;
        assert_eq!(s.run(0.0).y, y);
        match b { Music(_) => { s.tell(Music(false)); } Rain(_) => { s.tell(Rain(false)); } Night(_) => { s.tell(Night(false)); } _ => {} }
        s.home();
        s.no_leaps(0);
        assert!(s.path.iter().all(|f| f.x > 0.0 && f.x < 1920.0 && f.y > 0.0 && f.y <= 1080.0));
    } }
}
#[test] fn climbs_up_and_slides_down_the_same_side() {
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    s.tell(Ticked); s.until(Act::Slide); s.until(Act::Joy);
    let mut s = Sim::new();
    s.tell(Ticked); s.until(Act::Joy); s.run(3.0);
    s.tell(Music(true)); s.until(Act::Wall); s.until(Act::Haul); s.until(Act::Dance);
    s.no_leaps(0);
}
#[test] fn interrupted_at_any_moment_without_a_jolt() {
    let mut s = Sim::new();
    s.tell(Music(true));
    let whole = s.until(Act::Dance) + 0.6;
    for n in 0..(whole / 0.05) as usize {
        for other in [Ticked, App(1000.0), Setting(Energy::Still), Music(false), Prayer] {
            let mut s = Sim::new();
            s.tell(Music(true)); s.run(n as f64 * 0.05);
            s.tell(other.clone());
            match other { Ticked => { s.until(Act::Joy); } App(_) => { s.until(Act::Point); } Prayer => { s.until(Act::Calm); } _ => { if s.life.away() { s.home(); } } }
            s.no_leaps(0);
        }
    }
}
#[test] fn a_widget_dragged_under_his_feet_takes_him_along() {
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    for d in 1..60 { let d = d as f32 * 5.0; let f = s.tell(moved(|p| { p[3].l += d; p[3].r += d; p[3].t += d; p[3].b += d; })); assert_eq!((f.y, f.body.act), (144.0 + d, Act::Dance)); s.run(DT); }
}
#[test] fn a_widget_switched_off_lets_him_fall_and_he_shakes_it_off() {
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    s.tell(moved(|p| { p.remove(3); }));
    assert_eq!(s.run(DT).body.act, Act::Tumble);
    s.run(1.0);
    assert_eq!(s.life.on(), On::Top(TODO), "onto what is below");
    // nothing below: the lower edge of the screen, hard
    s.tell(moved(|p| p.retain(|p| p.t > 900.0 || p.id == Id::Notch)));
    s.until(Act::Dizzy); assert_eq!(s.life.on(), On::Floor);
    s.home(); s.no_leaps(0);
    // on the way there: he turns back, wherever he is
    for after in [0.2, 0.7, 1.3, 1.7] {
        let mut s = Sim::new();
        s.tell(Music(true)); s.run(after);
        s.tell(moved(|p| { p.remove(3); }));
        s.home(); s.no_leaps(0);
    }
}
#[test] fn the_dock_hides_under_him() {
    let hidden = || moved(|p| p.retain(|p| p.id != Id::Dock));
    let mut s = Sim::new();
    s.tell(Night(true)); s.until(Act::Sleep);
    assert!(!s.tell(hidden()).away, "a window came there: nothing moves over it");
    assert!(!s.tell(App(900.0)).away);
    let mut s = Sim::new();
    s.tell(Night(true)); s.run(1.6);
    s.tell(hidden()); s.home(); s.no_leaps(0);
}
#[test] fn two_screens_and_scaling() {
    let mut w = desktop();
    w.screens.push(([-2880.0, 0.0, 0.0, 1620.0], 1.5));
    w.places.retain(|p| p.id != Id::Dock);
    w.places.push(at(Id::Dock, -1800.0, 1470.0, 700.0, 125.0, 1.5));
    let mut s = Sim::new();
    s.tell(Places(w.clone()));
    s.tell(App(-1500.0)); s.until(Act::Point);
    let f = s.run(0.0);
    assert!(f.y == 1470.0 && f.x < -1000.0 && (f.k - UNIT * 1.5).abs() < 0.01, "{f:?}");
    // that screen goes while he is there
    s.tell(Places(desktop()));
    let f = s.run(DT);
    assert!(f.y == 977.0 && f.x > 727.0 && (f.k - UNIT).abs() < 0.01, "{f:?}");
    s.home();
}
#[test] fn picked_up_and_dropped() {
    let mut s = Sim::new();
    s.tell(Grab(1110.0, 10.0));
    for n in 0..40 { s.tell(Drag(1110.0 - n as f32 * 12.0, 10.0 + n as f32 * 5.0)); let f = s.run(DT); assert_eq!(f.body.act, Act::Carried); }
    assert!(s.path.iter().any(|f| f.body.angle.abs() > 0.1), "he swings");
    s.tell(Drop);
    s.until(Act::Sit); assert_eq!(s.life.on(), On::Floor);
    s.home();
    // onto the dock
    s.tell(Grab(1110.0, 10.0)); s.tell(Drag(900.0, 700.0)); s.run(0.5); s.tell(Drop);
    s.until(Act::Sit); assert_eq!(s.life.on(), On::Top(Id::Dock));
    // nobody takes him out of the hand
    s.tell(Grab(900.0, 960.0)); s.tell(Music(true)); s.tell(Prayer);
    assert_eq!(s.run(0.2).body.act, Act::Carried);
}
#[test] fn quiet_films_calls_and_what_is_typed() {
    for on in [Dnd(true), Covered(true)] {
        let mut s = Sim::new();
        s.tell(on.clone());
        for e in [Music(true), Ticked, TimerDone, Message, Prayer, App(900.0), Idle, Click] { assert!(!s.tell(e).away); }
        for after in [0.3, 1.5, 4.0] { let mut s = Sim::new(); s.tell(Music(true)); s.run(after); assert!(!s.tell(on.clone()).away); }
    }
    let mut s = Sim::new();
    s.tell(Field(Some([150.0, 110.0, 400.0, 150.0])));
    assert!(!s.tell(Music(true)).away);
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    s.tell(Field(Some([150.0, 110.0, 400.0, 150.0]))); s.home();
}
#[test] fn prayer_without_a_joke_or_a_jump() {
    let mut s = Sim::new();
    s.tell(Prayer); s.until(Act::Calm); s.run(1.0);
    assert!(s.path.iter().all(|f| matches!(f.body.act, Act::Sit | Act::Calm | Act::None)), "he is simply there");
    // beside the times, on the weather that stands out under them
    assert_eq!(s.life.on(), On::Top(WEATHER));
    for e in [Click, Ticked, Music(true), TimerDone, App(900.0)] { s.tell(e); assert_eq!(s.run(0.1).body.act, Act::Calm); }
}
#[test] fn he_fades_where_nobody_would_see_him_leave() {
    let shut = |on| { let mut w = desktop(); w.home.shut = on; Places(w) };
    // a ring opened the notch: he is at the to-do list at once, without a climb out of the card
    let mut s = Sim::new();
    s.tell(shut(true)); s.tell(TimerDone);
    assert!(s.until(Act::Ring) < 0.5);
    assert!(s.path.iter().all(|f| !matches!(f.body.act, Act::Haul | Act::Hang)));
    // and home while a page is open: he fades there
    s.run(9.0); s.home();
    assert!(s.path.iter().any(|f| f.alpha < 0.5) && s.path.iter().all(|f| !matches!(f.body.act, Act::Haul | Act::Hang)));
    // it opens while he jumps at it
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance); s.tell(Music(false)); s.run(0.6);
    s.tell(shut(true));
    assert!(s.home() < 0.6);
}
#[test] fn after_the_prayer_he_is_home_without_a_jump() {
    let mut s = Sim::new();
    s.tell(Prayer); s.run(610.0);
    assert!(!s.life.away() && s.path.iter().all(|f| matches!(f.body.act, Act::Calm | Act::Sit | Act::None)));
}
#[test] fn a_window_over_his_widget_sends_him_home_at_once() {
    let over = |ids: &[Id]| { let mut w = desktop(); w.places.retain(|p| !ids.contains(&p.id)); w.over = ids.to_vec(); Places(w) };
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    assert!(!s.tell(over(&[MUSIC])).away, "no tumbling over what somebody works in");
    s.run(61.0);
    assert!(!s.tell(Music(true)).away, "nor does he go there while it lies there");
    // another one covered is nothing to him
    let mut s = Sim::new();
    s.tell(Music(true)); s.until(Act::Dance);
    assert_eq!(s.tell(over(&[TODO])).body.act, Act::Dance);
}
#[test] fn picked_up_on_the_notch_and_clicked_there() {
    let mut s = Sim::new();
    let f = s.tell(Click);
    assert!(f.body.act == Act::Poke && f.y == SEAT.y && f.k == SEAT.k);
    assert!(s.home() < 1.2);
    s.tell(Grab(1110.0, 12.0)); s.run(0.2); s.tell(Drop);
    s.until(Act::Sit); s.home();
}
#[test] fn bed_waits_for_the_film_to_end() {
    let mut s = Sim::new();
    s.tell(Covered(true)); s.tell(Night(true)); s.tell(Covered(false));
    assert!(!s.life.away());
    s.run(61.0); s.tell(Idle); s.until(Act::Sleep);
}
#[test] fn mostly_still() {
    let mut s = Sim::new();
    let mut trips = 0;
    // two hours in which the app offers a walk every half minute
    for _ in 0..240 { let was = s.life.away(); s.tell(Idle); if !was && s.life.away() { trips += 1; } for _ in 0..30 { s.t += 1.0; s.life.step(s.t, true, &[]); } }
    assert_eq!(trips, 7);
    // and none on the heels of an errand
    let mut s = Sim::new();
    s.run(890.0); s.tell(Ticked); s.home(); s.run(20.0);
    assert!(!s.tell(Idle).away);
    s.tell(Setting(Energy::Still));
    s.t += 5000.0;
    assert!(!s.tell(Idle).away && !s.tell(Music(true)).away && s.tell(Click).away, "a click is still answered");
}
#[test] fn at_rest_nothing_is_drawn() {
    // sitting or asleep, a blink now and then aside
    for (e, act) in [(Night(true), Act::Sleep), (Prayer, Act::Calm)] {
        let mut s = Sim::new();
        s.tell(e); s.until(act); s.run(22.0);
        let f = s.run(0.0);
        assert!(!f.again && !s.him.moves((0.0, 0.0)) && s.him.next((0.0, 0.0)).is_none(), "{act:?}");
    }
    assert!(!Sim::new().run(1.0).again);
}
#[test] fn without_animations_he_is_just_there() {
    let mut s = Sim::new();
    s.lively = false;
    let f = s.tell(Music(true));
    assert!(f.body.act == Act::Dance && f.y == 144.0 && !f.again);
    assert!(!s.tell(Music(false)).away);
}
#[test] fn looks_out_from_behind_the_banner_and_goes() {
    let mut s = Sim::new();
    let w = moved(|p| p.push(at(Id::Banner, 760.0, 0.0, 400.0, 90.0, 1.0)));
    s.tell(w); s.tell(Message);
    let f = s.run(1.0);
    assert!(f.body.act == Act::Lean && f.behind == Some(1.0) && f.x == 1160.0);
    assert!(s.home() < 3.0);
}
#[test] fn the_picture_holds_all_of_him() {
    for (e, act, secs) in [(Music(true), Act::Dance, 4.0), (Ticked, Act::Joy, 1.8), (Rain(true), Act::Rain, 3.0), (TimerDone, Act::Ring, 2.0), (Night(true), Act::Sleep, 6.0)] {
        let mut s = Sim::new();
        s.tell(e); s.until(act);
        for _ in 0..(secs / 0.1) as usize {
            let f = s.run(0.1);
            let (w, h, px) = out::Easel::new(f.k as f64).unwrap().draw(&s.him, (0.0, 0.0), None).unwrap();
            let clear = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] == 0;
            assert!((0..w).all(|x| clear(x, h - 1) && clear(x, 0)) && (0..h).all(|y| clear(0, y) && clear(w - 1, y)), "{act:?} is cut off");
        }
    }
}
