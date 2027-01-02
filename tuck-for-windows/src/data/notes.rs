//! Quick notes.
use super::store::Store;
use super::{Update, util::{List, next_id}};
use crate::bus::Bus;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note { pub id: u64, pub text: String, pub created: DateTime<Local>, pub changed: DateTime<Local> }
pub struct Notes(List<Note>);
impl Notes {
    pub fn start(bus: Bus, store: Store) -> Self { Self(List::start(bus, store, "notes", Update::Notes)) }
    /// Newest first.
    pub fn all(&self) -> Vec<Note> { self.0.all() }
    pub fn add(&self, text: &str) -> u64 {
        self.0.change(|l| {
            let (id, now) = (next_id(l.iter().map(|n| n.id)), Local::now());
            l.insert(0, Note { id, text: text.into(), created: now, changed: now });
            id
        })
    }
    pub fn edit(&self, id: u64, text: &str) {
        self.0.change(|l| if let Some(n) = l.iter_mut().find(|n| n.id == id && n.text != text) { n.text = text.into(); n.changed = Local::now(); })
    }
    pub fn remove(&self, id: u64) { self.0.change(|l| l.retain(|n| n.id != id)) }
}
