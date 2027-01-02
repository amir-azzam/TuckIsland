//! Arabic. One file per page, so pages can be written side by side. English is the key.
use std::{collections::HashMap, sync::OnceLock};
type Words = &'static [(&'static str, &'static str)];
mod common;
mod island;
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
mod dock;
mod widgets;
const ALL: &[Words] = &[common::WORDS, island::WORDS, home::WORDS, media::WORDS, notices::WORDS, control::WORDS, calendar::WORDS, weather::WORDS, timers::WORDS, todo::WORDS, notes::WORDS, clipboard::WORDS, shelf::WORDS, apps::WORDS, claude::WORDS, settings::WORDS, command::WORDS, dock::WORDS, widgets::WORDS];
pub fn arabic(english: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    MAP.get_or_init(|| ALL.iter().flat_map(|w| w.iter().copied()).collect()).get(english).copied()
}
#[cfg(test)]
mod tests {
    #[test] fn no_word_has_two_meanings() {
        let mut seen = std::collections::HashMap::new();
        for (e, a) in super::ALL.iter().flat_map(|w| w.iter()) { if let Some(b) = seen.insert(e, a) { assert_eq!(a, b, "{e}"); } }
    }
}
