//! The user's things: kept as JSON in %APPDATA%\Tuck, written to a temp file then renamed, never lost to a bad read.
//!
//! The UI makes one `Data` (`Data::start`), calls its parts, and gets every change as `bus::Event::Data(Update)`.
//! Every method returns at once. Lists in an `Update` are always the whole new list. Times without a zone
//! (`NaiveDateTime`) are this PC's wall clock, except the weather's, which are the city's.
pub mod apps;
pub mod autostart;
pub mod calendar;
pub mod google;
pub mod claude;
pub mod clip;
pub mod command;
pub mod downloads;
pub mod notes;
pub mod quick;
pub mod remind;
pub mod settings;
pub mod shelf;
pub mod store;
pub mod timer;
pub mod todo;
pub mod update;
pub mod weather;
mod ics;
pub(crate) mod util;

use crate::bus::{Bus, Image};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug)]
pub enum Update {
    /// The settings changed (by `Data::change`).
    Settings(Arc<settings::Settings>),
    /// Countdown, pomodoro, stopwatch, alarms or reminders changed. Not sent every second: the UI works out what is
    /// left from the state and `timer::tick()`.
    Timer(Arc<timer::State>),
    /// Something is due now: show it and make a sound.
    Rang(timer::Ring),
    Calendar(calendar::State),
    /// How signing in to Google goes.
    SignIn(google::SignIn),
    Weather(weather::State),
    /// Answer to `Weather::search`: what was typed, the cities.
    Places(String, Vec<weather::Place>),
    Downloads(downloads::State),
    /// A download finished: the file.
    Downloaded(PathBuf),
    Clip(Vec<clip::Item>),
    Notes(Vec<notes::Note>),
    Todo(Vec<todo::Task>),
    Shelf(Vec<shelf::Item>),
    /// The list of apps is ready (`Apps::all`, `Apps::search`).
    Apps,
    /// The icon asked for with `Apps::icon` (app id or file path).
    Icon(String, Image),
    Claude(claude::Event),
    Update(update::State),
    /// True: what the user has can't be written to disk (it is tried again and again); false: it can again.
    Unsaved(bool),
}

/// Everything in `data`, started together and following the settings.
pub struct Data {
    pub settings: settings::Shared,
    pub timers: timer::Timers,
    pub calendar: calendar::Calendar,
    pub weather: weather::Weather,
    pub downloads: downloads::Downloads,
    pub clip: clip::Clip,
    pub notes: notes::Notes,
    pub todo: todo::Todo,
    pub shelf: shelf::Shelf,
    pub apps: apps::Apps,
    pub claude: claude::Bridge,
    pub update: update::Updater,
    store: store::Store,
}
impl Data {
    /// `dir`: normally `default_dir()`. Settings, timers and the lists are sent to the bus at once; the
    /// calendar, weather, downloads and the rest when they first have something to say.
    pub fn start(bus: Bus, dir: PathBuf) -> Self {
        let store = store::Store::new(&dir);
        store.tell(bus.clone());
        let d = Self {
            settings: settings::Shared::load(bus.clone(), store.clone()),
            timers: timer::Timers::start(bus.clone(), store.clone()),
            calendar: calendar::Calendar::start(bus.clone(), &dir),
            weather: weather::Weather::start(bus.clone()),
            // no such folder: one that never exists is watched, at no cost
            downloads: downloads::Downloads::start(bus.clone(), downloads::downloads_folder().unwrap_or_else(|| dir.join("Downloads"))),
            clip: clip::Clip::start(bus.clone()),
            notes: notes::Notes::start(bus.clone(), store.clone()),
            todo: todo::Todo::start(bus.clone(), store.clone()),
            shelf: shelf::Shelf::start(bus.clone(), store.clone()),
            apps: apps::Apps::start(bus.clone()),
            claude: claude::Bridge::start(bus.clone(), dir.clone()),
            update: update::Updater::start(bus, update::REPO, env!("CARGO_PKG_VERSION"), dir.join("update")),
            store,
        };
        d.apply(&d.settings.get());
        d
    }
    fn apply(&self, s: &settings::Settings) {
        self.calendar.set_links(s.calendars.clone());
        self.weather.set_place(s.weather_city.clone());
        self.clip.set_on(s.clipboard_history);
        self.claude.set_on(s.claude_code);
    }
    /// The folder of his things.
    pub fn dir(&self) -> PathBuf { self.store.dir().to_path_buf() }
    /// Waits until everything is on disk. Call before `std::process::exit` or when Windows is closing; dropping `Data`
    /// does it too.
    pub fn flush(&self) { self.store.flush() }
    /// Change settings: saves, sends `Update::Settings`, and turns the parts on or off to match.
    /// "Start with Windows" and "connect Claude Code" are separate acts: see `autostart::set`, `claude::connect`.
    pub fn change(&self, f: impl FnOnce(&mut settings::Settings)) { self.apply(&self.settings.change(f)) }
    /// Ranked answers for the command bar.
    pub fn command(&self, text: &str) -> Vec<command::Hit> { command::find(text, &self.apps.all(), &self.settings.get().favourites, chrono::Local::now().naive_local()) }
    /// Do what a command bar answer says.
    pub fn run(&self, action: &command::Action) {
        use command::Action::*;
        match action {
            OpenApp { id, .. } => self.apps.launch(id),
            Timer { length, label } => self.timers.countdown(*length, label),
            Pomodoro => self.timers.pomodoro(self.settings.get().pomodoro),
            Stopwatch => self.timers.stopwatch(true),
            Reminder { text, at } => self.timers.remind(text, *at),
            Calculate { answer, .. } => self.clip.copy_text(answer),
            Todo(t) => { self.todo.add(t); }
            Note(t) => { self.notes.add(t); }
            Web { url, .. } => self.apps.open_web(url),
        }
    }
}
/// Where this run keeps his things: `TUCK_DATA`, for a copy to try, or the usual place.
/// An empty or half path is none: it would mean whatever folder it was started in. A copy that is only tried out never falls back on his.
pub fn dir() -> PathBuf { chosen(std::env::var_os("TUCK_DATA"), crate::ui::window::beside()) }
fn chosen(said: Option<std::ffi::OsString>, beside: bool) -> PathBuf {
    let whole = said.map(PathBuf::from).filter(|p| p.is_absolute());
    whole.unwrap_or_else(|| if beside { std::env::temp_dir().join("tuck-beside-data") } else { default_dir() })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn an_empty_folder_name_is_none_and_a_copy_never_takes_his() {
        assert_eq!(chosen(None, false), default_dir());
        for bad in ["", "data", "..\\x"] {
            assert_eq!(chosen(Some(bad.into()), false), default_dir(), "{bad:?}");
            let p = chosen(Some(bad.into()), true); assert!(p.is_absolute() && p != default_dir(), "{bad:?}");
        }
        assert_eq!(chosen(Some("C:\\x\\y".into()), true), PathBuf::from("C:\\x\\y"));
    }
}
/// %APPDATA%\Tuck
pub fn default_dir() -> PathBuf {
    use windows::Win32::UI::Shell::FOLDERID_RoamingAppData;
    util::known_folder(&FOLDERID_RoamingAppData).or_else(|| std::env::var_os("APPDATA").map(PathBuf::from)).unwrap_or_else(std::env::temp_dir).join("Tuck")
}
