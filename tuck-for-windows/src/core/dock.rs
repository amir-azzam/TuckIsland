//! The dock's sums and decisions, without Windows: where things are, which window belongs to which pin, what a click does.
use serde::{Deserialize, Serialize};

/// An app in the dock. `id`: a Start menu entry (`shell:AppsFolder\...`), a program's path or a web address. `exe`: the
/// program behind a Start menu entry, for windows that do not say whose they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin { pub id: String, pub name: String, #[serde(default)] pub exe: String }
impl Pin {
    pub fn web(&self) -> bool { self.id.starts_with("https://") }
    /// The app's own name for itself, as its windows carry it.
    fn own(&self) -> &str { self.id.strip_prefix(APPS).unwrap_or(&self.id) }
}
pub const APPS: &str = "shell:AppsFolder\\";

/// Whose a window is. `app`: what it calls its app, if it does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Whose { pub app: Option<String>, pub exe: String, pub title: String }

fn same(a: &str, b: &str) -> bool { a.eq_ignore_ascii_case(b) }
fn split(p: &str) -> (&str, &str) { p.rsplit_once('\\').unwrap_or(("", p)) }
/// The same program, or one in a folder below the entry's (Slack keeps every version in a folder of its own).
fn same_program(pin: &str, exe: &str) -> bool {
    if pin.is_empty() || exe.is_empty() { return false; }
    let ((dir, name), (at, run)) = (split(pin), split(exe));
    same(pin, exe) || same(name, run) && !dir.is_empty() && at.to_lowercase().starts_with(&format!("{}\\", dir.to_lowercase()))
}
const BROWSERS: [&str; 6] = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"];
/// How browsers mark the windows of a website that was installed as an app.
const SITE: &str = "_crx_";

pub fn belongs(p: &Pin, w: &Whose) -> bool {
    if p.web() { return BROWSERS.iter().any(|b| same(b, split(&w.exe).1)) && w.title.contains(&p.name); }
    if let Some(a) = &w.app {
        if same(a, p.own()) { return true; }
        // the same app under another profile of the browser
        if a.contains(SITE) || p.own().contains(SITE) { return p.own().contains(SITE) && a.to_lowercase().starts_with(&p.own().to_lowercase()); }
    }
    same_program(if p.exe.is_empty() { p.own() } else { &p.exe }, &w.exe)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window { pub handle: isize, pub small: bool, pub front: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum Act { Open, Front(isize), Minimise(Vec<isize>) }
/// What a click on an app does; its windows, the uppermost first.
pub fn click(w: &[Window]) -> Act {
    if w.iter().any(|w| w.front) { return Act::Minimise(w.iter().filter(|w| !w.small).map(|w| w.handle).collect()); }
    w.iter().find(|w| !w.small).or(w.first()).map_or(Act::Open, |w| Act::Front(w.handle))
}

/// How large he wants it. Everything in proportion: icons of 38, 46 or 56.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size { Small, #[default] Medium, Large }
impl Size { pub fn by(self) -> f32 { match self { Self::Small => 38.0 / ICON, Self::Medium => 46.0 / ICON, Self::Large => 1.0 } } }

/// Where the bar stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand { #[default] Rest, /** above Windows' taskbar, which slides in at the same touch of the edge */ Lifted, Gone }
/// `full`: a film or a game has the screen. `crowded`: a window lies over the dock's place. `called`: the mouse touched the
/// edge and is still near. `held`: a menu is open or an icon is in the hand.
pub fn stand(now: Stand, full: bool, crowded: bool, called: bool, held: bool) -> Stand {
    if full { Stand::Gone } else if held { now } else if called { Stand::Lifted } else if crowded { Stand::Gone } else { Stand::Rest }
}

// ---------------------------------------------------------------- places, in DIPs from the bar's own corner
pub const ICON: f32 = 56.0;
pub const STEP: f32 = 72.0;
pub const FIRST: f32 = 108.0;
pub const TOP: f32 = 11.0;
pub const BAR: f32 = 84.0;
pub const END: f32 = 18.0;
/// The middle of the launcher, the line after it.
pub const START: f32 = 46.0;
pub const LINE: f32 = 91.0;
/// From the bottom of the screen to the bar.
pub const GAP: f32 = 20.0;
/// High enough over the taskbar (48) also when the dock is small.
pub const LIFT: f32 = 72.0;

pub fn wide(pins: usize) -> f32 { if pins == 0 { LINE } else { FIRST + pins as f32 * STEP - (STEP - ICON) + END } }
pub fn icon_x(n: usize) -> f32 { FIRST + n as f32 * STEP }
/// Between the pins and the apps that only run: a second line, when there are both.
pub const SPLIT: f32 = 18.0;
fn split_at(kept: usize, all: usize) -> bool { kept > 0 && all > kept }
/// Of `all` icons the first `kept` are pinned.
pub fn x_of(n: usize, kept: usize, all: usize) -> f32 { icon_x(n) + if split_at(kept, all) && n >= kept { SPLIT } else { 0.0 } }
pub fn wide_of(kept: usize, all: usize) -> f32 { wide(all) + if split_at(kept, all) { SPLIT } else { 0.0 } }
pub fn at_of(kept: usize, all: usize, x: f32, y: f32) -> Option<Spot> {
    if !split_at(kept, all) { return at(all, x, y); }
    if x >= wide_of(kept, all) { return None; }
    let line = x_of(kept, kept, all) - (STEP - ICON + SPLIT) / 2.0;
    at(all, if x < line { x.min(line - SPLIT / 2.0) } else { (x - SPLIT).max(line - SPLIT / 2.0) }, y)
}
pub fn fit_of(kept: usize, all: usize, screen: f32) -> f32 { ((screen - 2.0 * GAP) / wide_of(kept, all)).clamp(0.3, 1.0) }
/// How much smaller everything must be to fit a screen of this width; 1: as it is.
pub fn fit(pins: usize, screen: f32) -> f32 { ((screen - 2.0 * GAP) / wide(pins)).clamp(0.3, 1.0) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot { Start, Pin(usize) }
/// What is at this point of the bar. No gaps between the icons: a near miss counts.
pub fn at(pins: usize, x: f32, y: f32) -> Option<Spot> {
    if !(0.0..BAR).contains(&y) || x < 0.0 || x >= wide(pins) { return None; }
    if x < LINE { return Some(Spot::Start); }
    let n = ((x - (FIRST - (STEP - ICON) / 2.0)) / STEP).floor();
    (n >= 0.0 && (n as usize) < pins).then_some(Spot::Pin(n as usize))
}
// ---------------------------------------------------------------- the wave under the mouse
// The bar behaves like a rubber band stretched around the mouse, so icons glide apart and never touch. The two curves are
// taken from Muelle (https://github.com/crafter-station/Muelle, crates/muelle-core/src/magnify.rs, MIT), see THIRD-PARTY-NOTICES.md.

/// The icon under the mouse grows by this much, its neighbours by less.
pub const GROW: f32 = 0.38;
/// How far from the mouse icons still grow.
pub const REACH: f32 = 2.0 * STEP;
/// `much`: 0 at rest, 1 with the mouse on the bar. `far`: from the mouse to the middle of the icon.
pub fn grown(far: f32, much: f32) -> f32 { let d = (far / REACH).abs().min(1.0); 1.0 + GROW * much * (1.0 - 3.0 * d * d + 2.0 * d * d * d) }
/// How far a point this far from the mouse is pushed away. What is under the mouse stays there.
pub fn pushed(far: f32, much: f32) -> f32 { let d = (far / REACH).abs().min(1.0); GROW * much * REACH * (d - d * d * d + d * d * d * d / 2.0).copysign(far) }

/// The place an icon goes to when it is let go with its middle at `x`.
pub fn drop_at(pins: usize, x: f32) -> usize { (((x - ICON / 2.0 - FIRST) / STEP).round().max(0.0) as usize).min(pins.saturating_sub(1)) }
pub fn moved<T>(l: &mut Vec<T>, from: usize, to: usize) { if from < l.len() { let x = l.remove(from); l.insert(to.min(l.len()), x); } }

#[cfg(test)]
mod tests {
    use super::*;
    fn pin(id: &str, exe: &str) -> Pin { Pin { id: format!("{APPS}{id}"), name: id.into(), exe: exe.into() } }
    fn whose(app: Option<&str>, exe: &str) -> Whose { Whose { app: app.map(Into::into), exe: exe.into(), title: String::new() } }
    #[test] fn a_window_belongs_to_one_app() {
        const C: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let chrome = pin("Chrome", C);
        let site = pin("Chrome._crx_abc", r"C:\Program Files\Google\Chrome\Application\chrome_proxy.exe");
        assert!(belongs(&chrome, &whose(Some("Chrome"), C)) && belongs(&chrome, &whose(None, C)) && belongs(&chrome, &whose(Some("Chrome.UserData.Profile1"), C)));
        assert!(!belongs(&chrome, &whose(Some("Chrome._crx_abc"), C)) && belongs(&site, &whose(Some("Chrome._crx_abc.Profile1"), C)) && !belongs(&site, &whose(Some("Chrome"), C)));
        assert!(!belongs(&chrome, &whose(None, r"C:\other\notepad.exe")) && !belongs(&chrome, &whose(None, "")));
        // Slack: the entry points at a starter, each version runs from a folder below
        let slack = pin("com.squirrel.slack.slack", r"C:\U\AppData\Local\slack\slack.exe");
        assert!(belongs(&slack, &whose(None, r"C:\U\AppData\Local\slack\app-4.53.304\slack.exe")) && !belongs(&slack, &whose(None, r"C:\U\AppData\Local\slack2\slack.exe")));
    }
    #[test] fn a_website_is_found_in_the_browsers_title() {
        let p = Pin { id: "https://mail.zoho.com/".into(), name: "Zoho Mail".into(), exe: String::new() };
        let w = |exe: &str, t: &str| Whose { app: None, exe: exe.into(), title: t.into() };
        assert!(belongs(&p, &w(r"C:\x\chrome.exe", "Inbox - Zoho Mail - Google Chrome")) && !belongs(&p, &w(r"C:\x\chrome.exe", "News")) && !belongs(&p, &w(r"C:\x\notepad.exe", "Zoho Mail.txt")));
    }
    #[test] fn a_click_opens_brings_or_puts_away() {
        let w = |handle, small, front| Window { handle, small, front };
        assert_eq!(click(&[]), Act::Open);
        assert_eq!(click(&[w(1, false, false), w(2, false, false)]), Act::Front(1));
        assert_eq!(click(&[w(1, true, false), w(2, false, false)]), Act::Front(2));
        assert_eq!(click(&[w(1, true, false)]), Act::Front(1));
        assert_eq!(click(&[w(1, false, true), w(2, true, false), w(3, false, false)]), Act::Minimise(vec![1, 3]));
    }
    #[test] fn it_steps_aside() {
        use Stand::*;
        assert_eq!(stand(Rest, false, false, false, false), Rest);
        assert_eq!(stand(Rest, false, true, false, false), Gone);
        assert_eq!(stand(Gone, false, true, true, false), Lifted);
        assert_eq!(stand(Rest, false, true, false, true), Rest, "not from under an open menu");
        for now in [Rest, Lifted, Gone] { for n in 0..8 { assert_eq!(stand(now, true, n & 1 > 0, n & 2 > 0, n & 4 > 0), Gone, "never over a film"); } }
    }
    #[test] fn three_sizes() {
        assert_eq!([Size::Small, Size::default(), Size::Large].map(|s| (ICON * s.by()).round()), [38.0, 46.0, 56.0]);
        assert_eq!((ICON * Size::Medium.by() * (1.0 + GROW)).round(), 63.0, "under the mouse");
        for s in [Size::Small, Size::Medium, Size::Large] { assert!(LIFT * s.by() >= 48.0, "over the taskbar"); }
    }
    #[test] fn every_place_is_found() {
        assert_eq!(wide(5), 470.0);
        for n in 0..5 { assert_eq!(at(5, icon_x(n) + ICON / 2.0, 40.0), Some(Spot::Pin(n))); assert_eq!(drop_at(5, icon_x(n) + ICON / 2.0), n); assert!(icon_x(n) + ICON <= wide(5)); }
        assert_eq!((at(5, START, 40.0), at(5, -1.0, 40.0), at(5, 40.0, 85.0), at(0, 40.0, 40.0)), (Some(Spot::Start), None, None, Some(Spot::Start)));
        assert_eq!((drop_at(5, -50.0), drop_at(5, 9e3), drop_at(0, 5.0)), (0, 4, 0));
        assert!(fit(5, 1920.0) == 1.0 && wide(40) * fit(40, 1920.0) <= 1880.1);
    }
    #[test] fn running_apps_stand_after_a_second_line() {
        assert_eq!((wide_of(5, 5), wide_of(0, 2), wide_of(5, 7)), (wide(5), wide(2), wide(7) + SPLIT));
        for n in 0..7 { assert_eq!(at_of(5, 7, x_of(n, 5, 7) + ICON / 2.0, 40.0), Some(Spot::Pin(n))); }
        assert!(x_of(5, 5, 7) - x_of(4, 5, 7) == STEP + SPLIT && x_of(6, 5, 7) + ICON <= wide_of(5, 7));
        assert_eq!(at_of(5, 7, wide_of(5, 7), 40.0), None);
    }
    #[test] fn grown_icons_never_touch() {
        for m in 0..470 {
            let m = m as f32;
            let side = |n: usize| { let c = icon_x(n) + ICON / 2.0; let (at, w) = (c + pushed(c - m, 1.0), ICON * grown(c - m, 1.0)); (at - w / 2.0, at + w / 2.0) };
            for n in 0..4 { assert!(side(n).1 < side(n + 1).0, "mouse at {m}"); }
            // the one under the mouse is the one that is hit
            if let Some(Spot::Pin(n)) = at(5, m, 40.0) && m >= icon_x(n) && m < icon_x(n) + ICON { let s = side(n); assert!(s.0 <= m + 2.0 && m <= s.1 + 2.0); }
        }
        assert_eq!((grown(9.0, 0.0), pushed(9.0, 0.0), pushed(0.0, 1.0)), (1.0, 0.0, 0.0));
    }
    #[test] fn dragging_changes_the_order_only() {
        let mut l = vec!['a', 'b', 'c', 'd'];
        moved(&mut l, 0, 2); assert_eq!(l, ['b', 'c', 'a', 'd']);
        moved(&mut l, 3, 0); assert_eq!(l, ['d', 'b', 'c', 'a']);
        moved(&mut l, 9, 0); moved(&mut l, 0, 99); assert_eq!(l, ['b', 'c', 'a', 'd']);
    }
}
