//! What the user chose. A field missing from the file, or one that can't be read, takes its default alone.
use super::{store::Store, weather::Place};
use super::{Update, util::{lenient, lock, only_good}};
use crate::{bus::{Bus, Event}, core::dock::{Pin, Size}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language { /** follow Windows */ #[default] Auto, En, Ar }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page { Home, Media, Notices, Control, Calendar, Weather, Timers, Todo, Notes, Clipboard, Shelf, Apps, Claude }
impl Page {
    /// In the order a new user gets.
    pub const ALL: [Page; 13] = [Page::Calendar, Page::Apps, Page::Home, Page::Media, Page::Notices, Page::Control, Page::Timers, Page::Todo, Page::Notes, Page::Clipboard, Page::Shelf, Page::Weather, Page::Claude];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageChoice { pub page: Page, pub shown: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side { #[default] Top, Bottom, Left, Right }
/// What Tuck looks like at the top of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape { /** joined to the top edge */ #[default] Notch, /** floats, on any edge */ Island }
/// Where the dots of the pages are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dots { #[default] Right, /** as in Tuck Island */ Bottom }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    /// The monitor's device name (`\\.\DISPLAY1`); None: the main one.
    pub monitor: Option<String>,
    pub side: Side,
    /// Where along that side, 0..1; 0.5 is the middle.
    pub offset: f32,
}

/// The private link of a calendar. It is a secret: its `Debug` hides the address.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarLink { pub name: String, pub url: String, pub on: bool }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KnownApp { pub id: String, pub name: String }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows { /** who and what */ All, /** only that something came */ Private, /** no pop-out */ Nothing }
impl NoticeRules {
    pub fn shows(&self, app: &str) -> Shows { let has = |l: &[String]| l.iter().any(|a| a == app); if has(&self.muted) { Shows::Nothing } else if self.hide_text || has(&self.private) { Shows::Private } else { Shows::All } }
    pub fn set(&mut self, app: &str, s: Shows) {
        for (l, on) in [(&mut self.muted, s == Shows::Nothing), (&mut self.private, s == Shows::Private)] { l.retain(|a| a != app); if on { l.push(app.into()); } }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoticeRules {
    /// App ids whose notices don't pop (they stay in the list).
    pub muted: Vec<String>,
    /// Nothing pops.
    pub quiet: bool,
    /// Pop with the app's name only, not the text.
    pub hide_text: bool,
    /// The same, for these apps only (their ids).
    pub private: Vec<String>,
    /// Every app that sent something, for the list in the settings.
    pub known: Vec<KnownApp>,
}

/// The dock at the bottom of the main screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock { /** off by default */ pub on: bool, pub size: Size, /** the taskbar never comes, not even at the edge; off: it hides itself */ pub hide_taskbar: bool, /** in order; None: never on yet, the first ones are looked up then */ pub pins: Option<Vec<Pin>> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// What the user asked for; `autostart::read` says what Windows really does.
    pub start_with_windows: bool,
    /// Every page once, in the user's order.
    pub pages: Vec<PageChoice>,
    pub dots: Dots,
    pub shape: Shape,
    pub hide_popups: bool,
    /// What Tuck does all the time; None: as it fits.
    pub tuck: Option<crate::core::mood::Mood>,
    /// How often he leaves the notch.
    pub trips: crate::core::life::Energy,
    /// Off by default: it sends song titles to a website.
    pub lyrics: bool,
    /// None: no weather.
    pub weather_city: Option<Place>,
    pub fahrenheit: bool,
    pub calendars: Vec<CalendarLink>,
    /// App ids (`apps::App::id`), in order.
    pub favourites: Vec<String>,
    pub notices: NoticeRules,
    pub position: Position,
    /// Off by default.
    pub clipboard_history: bool,
    /// Off by default. On: the island listens for Claude Code (`claude::connect` adds the hooks).
    pub claude_code: bool,
    /// Pomodoro lengths, minutes.
    pub pomodoro: super::timer::Lengths,
    pub dock: Dock,
    /// How dock and widgets look, together.
    pub looks: crate::widgets::look::Choice,
    pub widgets: crate::widgets::Config,
}
impl Settings {
    /// The language to show: true for Arabic (follows Windows on `Auto`).
    pub fn arabic(&self) -> bool {
        match self.language { Language::Ar => true, Language::En => false, Language::Auto => windows_is_arabic() }
    }
    /// Every page once, lengths and places within bounds.
    fn tidy(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.pages.retain(|p| seen.insert(p.page));
        // a list from before there was a home page: it goes beside the music
        if let Some(at) = self.pages.iter().position(|p| p.page == Page::Media).filter(|_| !seen.contains(&Page::Home)) {
            self.pages.insert(at, PageChoice { page: Page::Home, shown: true });
            seen.insert(Page::Home);
        }
        self.pages.extend(Page::ALL.iter().filter(|p| !seen.contains(p)).map(|&page| PageChoice { page, shown: true }));
        if let Some(p) = &mut self.dock.pins { let mut seen = std::collections::HashSet::new(); p.retain(|p| !p.id.is_empty() && seen.insert(p.id.to_lowercase())); }
        self.position.offset = if self.position.offset.is_finite() { self.position.offset.clamp(0.0, 1.0) } else { 0.5 };
        for m in [&mut self.pomodoro.work, &mut self.pomodoro.short_break, &mut self.pomodoro.long_break] { *m = (*m).clamp(1, 180); }
    }
    /// What can be understood of a saved file; true: something in it could not be.
    fn from_saved(mut saved: Value) -> (Self, bool) {
        // one page this version doesn't know must not lose the order of the others
        let list = |saved: &mut Value, key: &str, clean: fn(&mut Value) -> bool| saved.get_mut(key).is_some_and(clean);
        let lost = list(&mut saved, "pages", only_good::<PageChoice>) | list(&mut saved, "calendars", only_good::<CalendarLink>) | list(&mut saved, "favourites", only_good::<String>)
            | saved.get_mut("dock").and_then(|d| d.get_mut("pins")).is_some_and(only_good::<Pin>);
        let (mut s, more): (Self, bool) = lenient(saved);
        s.tidy();
        (s, lost || more)
    }
    /// The pages to show, in order.
    pub fn shown(&self) -> impl Iterator<Item = Page> + '_ { self.pages.iter().filter(|p| p.shown).map(|p| p.page) }
}
/// The settings in use, saved on every change.
#[derive(Clone)]
pub struct Shared { now: Arc<Mutex<Arc<Settings>>>, bus: Bus, store: Store, /** the file as it was read, for what this version doesn't know */ read: Arc<Value> }
impl Shared {
    pub fn load(bus: Bus, store: Store) -> Self {
        let read: Value = store.load(FILE);
        let (s, lost) = Settings::from_saved(read.clone());
        // saved clean at once: the next start must not make another copy
        if lost { store.keep_copy(FILE); store.save_soon(FILE, &with_unknown(&read, &s)); }
        let s = Arc::new(s);
        bus.send(Event::Data(Update::Settings(s.clone())));
        Self { now: Arc::new(Mutex::new(s)), bus, store, read: Arc::new(read) }
    }
    pub fn get(&self) -> Arc<Settings> { lock(&self.now).clone() }
    /// Prefer `Data::change`, which also applies them.
    pub fn change(&self, f: impl FnOnce(&mut Settings)) -> Arc<Settings> {
        let mut now = lock(&self.now);
        let mut s = (**now).clone();
        f(&mut s);
        s.tidy();
        if s != **now {
            *now = Arc::new(s);
            self.store.save_soon(FILE, &with_unknown(&self.read, &now));
            self.bus.send(Event::Data(Update::Settings(now.clone())));
        }
        now.clone()
    }
}
impl Default for Position { fn default() -> Self { Self { monitor: None, side: Side::Top, offset: 0.5 } } }
impl std::fmt::Debug for CalendarLink {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.debug_struct("CalendarLink").field("on", &self.on).finish_non_exhaustive() }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::Auto, start_with_windows: false, pages: Page::ALL.iter().map(|&page| PageChoice { page, shown: true }).collect(),
            dots: Dots::Right, shape: Shape::Notch, hide_popups: true, tuck: None, trips: Default::default(), lyrics: false, weather_city: None, fahrenheit: false, calendars: vec![], favourites: vec![],
            notices: NoticeRules::default(), position: Position::default(), clipboard_history: false, claude_code: false,
            pomodoro: Default::default(), dock: Dock::default(), looks: Default::default(), widgets: Default::default(),
        }
    }
}
const FILE: &str = "settings";
/// The settings to save, with the keys of the file that this version doesn't know (a newer Tuck's) left in.
fn with_unknown(read: &Value, s: &Settings) -> Value {
    fn add(to: &mut Value, from: &Value) {
        let (Some(to), Some(from)) = (to.as_object_mut(), from.as_object()) else { return };
        for (k, v) in from { match to.get_mut(k) { Some(t) => add(t, v), None => { to.insert(k.clone(), v.clone()); } } }
    }
    let mut v = serde_json::to_value(s).unwrap_or_default();
    add(&mut v, read);
    v
}
fn windows_is_arabic() -> bool { (unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }) & 0x3ff == 0x01 }

#[cfg(test)]
mod tests {
    use super::{super::util::test_dir, *};
    use serde_json::json;
    #[test] fn each_app_shows_what_it_was_told() {
        let mut r = NoticeRules::default();
        assert_eq!(r.shows("a"), Shows::All);
        r.set("a", Shows::Private); assert_eq!((r.shows("a"), r.shows("b")), (Shows::Private, Shows::All));
        r.set("a", Shows::Nothing); assert_eq!((r.shows("a"), r.private.len()), (Shows::Nothing, 0));
        r.set("a", Shows::All); assert!(r.shows("a") == Shows::All && r.muted.is_empty());
        r.hide_text = true; assert_eq!(r.shows("b"), Shows::Private);
    }
    #[test] fn missing_fields_take_their_defaults() {
        let (s, lost) = Settings::from_saved(json!({ "lyrics": true, "position": { "offset": 9.0 } }));
        assert!(s.lyrics && !lost && !s.clipboard_history && !s.claude_code);
        assert_eq!((s.position.offset, s.position.side), (1.0, Side::Top));
        assert_eq!(s.pages.len(), Page::ALL.len());
        assert!(!Settings::default().lyrics);
    }
    #[test] fn one_bad_field_loses_only_itself() {
        let (s, lost) = Settings::from_saved(json!({ "language": "klingon", "fahrenheit": true, "gone": 1,
            "pages": [{ "page": "notes", "shown": false }, { "page": "hologram", "shown": true }, { "page": "media", "shown": true }] }));
        assert!(lost && s.fahrenheit);
        assert_eq!(s.language, Language::Auto);
        assert_eq!((s.pages[0], s.pages[2].page), (PageChoice { page: Page::Notes, shown: false }, Page::Media));
        assert_eq!(s.pages.len(), Page::ALL.len());
        assert!(!s.shown().any(|p| p == Page::Notes));
    }
    #[test] fn a_saved_order_gets_the_home_page_once() {
        let (mut s, _) = Settings::from_saved(json!({ "pages": [{ "page": "notes", "shown": true }, { "page": "media", "shown": false }, { "page": "apps", "shown": true }] }));
        assert_eq!([Page::Notes, Page::Home, Page::Media, Page::Apps], [0, 1, 2, 3].map(|i| s.pages[i].page));
        assert!(s.pages[1].shown && s.pages.len() == Page::ALL.len());
        s.pages[1].shown = false; s.pages.swap(0, 1); let was = s.pages.clone();
        s.tidy(); assert_eq!(was, s.pages);   // hidden or moved, it stays so
        assert_eq!(1, Settings::from_saved(json!({ "pages": [] })).0.pages.iter().filter(|p| p.page == Page::Home).count());
    }
    #[test] fn a_newer_versions_keys_survive_a_save() {
        let d = test_dir("settings-newer");
        std::fs::write(d.join("settings.json"), json!({ "tuck_in": { "speed": 3 }, "lyrics": true, "position": { "offset": 0.2, "tilt": 9 }, "weather_city": { "name": "Giza", "zone": "x" },
            "calendars": [{ "name": "a", "url": "https://a.example/", "on": true }, 5] }).to_string()).unwrap();
        let store = Store::new(&d);
        let s = Shared::load(crate::bus::channel().0, store.clone());
        assert!(s.get().lyrics && s.get().calendars.len() == 1);
        s.change(|s| { s.fahrenheit = true; s.weather_city = None; });
        store.flush();
        let v: Value = store.load(FILE);
        assert_eq!((&v["tuck_in"]["speed"], &v["position"]["tilt"], &v["fahrenheit"], &v["weather_city"]), (&json!(3), &json!(9), &json!(true), &Value::Null));
        Shared::load(crate::bus::channel().0, store.clone());
        store.flush();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "the file and one copy");
    }
    #[test] fn the_docks_pins_are_kept_in_order() {
        let (s, lost) = Settings::from_saved(json!({ "lyrics": true }));
        assert!(!lost && s.dock == Dock::default() && !s.dock.on && s.dock.pins.is_none());
        let p = |id: &str| Pin { id: id.into(), name: id.into(), exe: String::new() };
        let (s, lost) = Settings::from_saved(json!({ "lyrics": true, "dock": { "on": true, "pins": [{ "id": "b", "name": "b" }, 7, { "id": "a", "name": "a", "exe": "" }, { "id": "B", "name": "twice" }] } }));
        assert!(lost && s.lyrics && s.dock == Dock { on: true, size: Size::Medium, hide_taskbar: false, pins: Some(vec![p("b"), p("a")]) });
        let store = Store::new(test_dir("settings-dock"));
        let again = || Shared::load(crate::bus::channel().0, store.clone());
        let s = again();
        s.change(|s| s.dock = Dock { on: true, size: Size::Medium, hide_taskbar: false, pins: Some(vec![p("a"), p("b"), p("c")]) });
        s.change(|s| { let l = s.dock.pins.as_mut().unwrap(); crate::core::dock::moved(l, 2, 0); l.retain(|x| x.id != "a"); });
        store.flush();
        assert_eq!(again().get().dock.pins, Some(vec![p("c"), p("b")]));
        // unpinned to the last one: they do not come back by themselves
        s.change(|s| s.dock.pins = Some(vec![])); store.flush();
        assert_eq!(again().get().dock.pins, Some(vec![]));
    }
    #[test] fn changes_are_kept_and_told() {
        let d = test_dir("settings");
        let (bus, inbox) = crate::bus::channel();
        let store = Store::new(&d);
        let s = Shared::load(bus.clone(), store.clone());
        s.change(|s| { s.language = Language::Ar; s.calendars.push(CalendarLink { name: "Work".into(), url: "https://example.com/secret".into(), on: true }); });
        s.change(|_| {});
        assert_eq!(inbox.drain().len(), 2);
        assert!(!format!("{:?}", s.get()).contains("secret"));
        store.flush();
        let again = Shared::load(bus, store);
        assert_eq!(*again.get(), *s.get());
        assert!(again.get().arabic());
    }
}
