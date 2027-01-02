//! One file per page. A page is `WIDTH` wide and says how tall it wants to be.
use super::{app::App, gfx::Rect, kit::Ui};
use crate::data::settings::Page as Name;
mod home;
mod media;
mod notices;
mod control;
mod calendar;
mod weather;
mod timers;
mod todo;
mod notes;
mod clipboard;
mod shelf;
mod apps;
mod claude;
mod settings;
mod command;
pub mod quick;
pub mod call;

pub const WIDTH: f32 = 360.0;
/// Every page gets at least this, so the island keeps one size from page to page: with its padding Tuck Island's 232.
pub const CARD: f32 = 200.0;
/// The dots stand in a rail beside the page: the wheel goes up and down, so they do too.
pub const RAIL: f32 = 24.0;
/// The strip along the bottom, when the dots are there.
pub const STRIP: f32 = 16.0;
/// Room inside the island for a page.
pub const MAX_HEIGHT: f32 = 420.0;

pub trait Page {
    /// At most `MAX_HEIGHT`. May change with the state; the island grows on its spring.
    fn height(&self, app: &App) -> f32;
    /// How tall it is in the notch, which has no smallest size and is a little wider.
    fn notch_height(&self, app: &App) -> f32 { self.height(app) }
    /// `r` is `WIDTH` minus the island's padding, `height()` tall.
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App);
    /// Does it move without input (a playing song, a running timer)? Seconds until the next picture; None: no.
    fn beat(&self, _app: &App) -> Option<f64> { None }
    /// About to go, or to lose the keyboard to another program: keep what was typed.
    fn leaving(&mut self, _app: &mut App) {}
    /// Just came on screen.
    fn shown(&mut self, _app: &mut App) {}
}

pub fn page(n: Name) -> Box<dyn Page> {
    match n {
        Name::Home => Box::<home::Home>::default(),
        Name::Media => Box::<media::Media>::default(), Name::Notices => Box::<notices::Notices>::default(), Name::Control => Box::<control::Control>::default(),
        Name::Calendar => Box::<calendar::Calendar>::default(), Name::Weather => Box::<weather::Weather>::default(), Name::Timers => Box::<timers::Timers>::default(),
        Name::Todo => Box::<todo::Todo>::default(), Name::Notes => Box::<notes::Notes>::default(), Name::Clipboard => Box::<clipboard::Clipboard>::default(),
        Name::Shelf => Box::<shelf::Shelf>::default(), Name::Apps => Box::<apps::Apps>::default(), Name::Claude => Box::<claude::Claude>::default(),
    }
}
/// What a page is called, in English.
pub fn title(n: Name) -> &'static str {
    match n {
        Name::Home => "Home", Name::Media => "Music", Name::Notices => "Notifications", Name::Control => "Control centre", Name::Calendar => "Calendar", Name::Weather => "Weather", Name::Timers => "Timers",
        Name::Todo => "To-do", Name::Notes => "Notes", Name::Clipboard => "Clipboard", Name::Shelf => "Shelf", Name::Apps => "Apps", Name::Claude => "Claude Code",
    }
}
pub fn settings() -> Box<dyn Page> { Box::<settings::Settings>::default() }
/// The part of the settings with the widgets alone.
pub fn widgets() -> Box<dyn Page> { Box::new(settings::Settings::widgets_only()) }
pub fn command() -> Box<dyn Page> { Box::<command::Command>::default() }
/// What lies behind the notch's four dots.
pub fn quick() -> Box<dyn Page> { Box::<quick::Quick>::default() }

pub fn call() -> Box<dyn Page> { Box::<call::Call>::default() }

/// What every page file starts from.
pub mod prelude {
    pub use super::{Page, CARD, MAX_HEIGHT, WIDTH};
    pub use crate::ui::{app::*, gfx::{Align, Color, Rect, Text}, kit::{color::*, *}};
}
