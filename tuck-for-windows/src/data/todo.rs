//! The to-do list.
use super::store::Store;
use super::{Update, util::{List, next_id}};
use crate::bus::Bus;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task { pub id: u64, pub text: String, pub done: bool, pub created: DateTime<Local> }
pub struct Todo(List<Task>);
impl Todo {
    pub fn start(bus: Bus, store: Store) -> Self { Self(List::start(bus, store, "todo", Update::Todo)) }
    /// In the user's order.
    pub fn all(&self) -> Vec<Task> { self.0.all() }
    pub fn add(&self, text: &str) -> u64 {
        self.0.change(|l| {
            let id = next_id(l.iter().map(|t| t.id));
            l.push(Task { id, text: text.into(), done: false, created: Local::now() });
            id
        })
    }
    pub fn edit(&self, id: u64, text: &str) { self.0.change(|l| if let Some(t) = l.iter_mut().find(|t| t.id == id) { t.text = text.into() }) }
    pub fn set_done(&self, id: u64, done: bool) { self.0.change(|l| if let Some(t) = l.iter_mut().find(|t| t.id == id) { t.done = done }) }
    /// To this place in the list.
    pub fn move_to(&self, id: u64, index: usize) {
        self.0.change(|l| if let Some(i) = l.iter().position(|t| t.id == id) { let t = l.remove(i); l.insert(index.min(l.len()), t); })
    }
    pub fn remove(&self, id: u64) { self.0.change(|l| l.retain(|t| t.id != id)) }
    pub fn clear_done(&self) { self.0.change(|l| l.retain(|t| !t.done)) }
}
