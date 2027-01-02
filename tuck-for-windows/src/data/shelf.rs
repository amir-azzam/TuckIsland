//! Files parked on the island: their paths only, the files stay where they are.
use super::store::Store;
use super::{Update, util::{List, next_id}};
use crate::bus::Bus;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item { pub id: u64, pub path: PathBuf }
impl Item { pub fn name(&self) -> String { self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.display().to_string()) } }
pub struct Shelf(List<Item>);
impl Shelf {
    pub fn start(bus: Bus, store: Store) -> Self { Self(List::start(bus, store, "shelf", Update::Shelf)) }
    /// Newest first. Icons: `Apps::icon` with the path.
    pub fn all(&self) -> Vec<Item> { self.0.all() }
    /// One already there moves to the front.
    pub fn add(&self, paths: &[PathBuf]) {
        self.0.change(|l| for p in paths {
            let same = |a: &PathBuf| a.as_os_str().eq_ignore_ascii_case(p.as_os_str());
            let item = match l.iter().position(|i| same(&i.path)) { Some(i) => l.remove(i), None => Item { id: next_id(l.iter().map(|i| i.id)), path: p.clone() } };
            l.insert(0, item);
        })
    }
    /// Takes it off the shelf; the file is not touched.
    pub fn remove(&self, id: u64) { self.0.change(|l| l.retain(|i| i.id != id)) }
    pub fn clear(&self) { self.0.change(Vec::clear) }
}

#[cfg(test)]
mod tests {
    use super::{super::{notes::Notes, todo::Todo, util::test_dir}, *};
    #[test] fn lists_keep_their_order_and_come_back() {
        let store = Store::new(test_dir("lists"));
        let (bus, inbox) = crate::bus::channel();
        let shelf = Shelf::start(bus.clone(), store.clone());
        shelf.add(&["C:/a.txt".into(), "C:/b.txt".into()]);
        shelf.add(&["c:/A.txt".into()]);
        assert_eq!(shelf.all().iter().map(Item::name).collect::<Vec<_>>(), ["a.txt", "b.txt"]);
        let todo = Todo::start(bus.clone(), store.clone());
        let (a, b, c) = (todo.add("a"), todo.add("b"), todo.add("c"));
        todo.move_to(c, 0);
        todo.set_done(a, true);
        assert_eq!(todo.all().iter().map(|t| t.id).collect::<Vec<_>>(), [c, a, b]);
        todo.clear_done();
        let notes = Notes::start(bus.clone(), store.clone());
        let n = notes.add("one");
        notes.add("two");
        notes.edit(n, "ملاحظة");
        inbox.drain();
        notes.edit(n, "ملاحظة");
        assert!(inbox.drain().is_empty(), "no change, nothing said");
        store.flush();
        assert_eq!(Todo::start(bus.clone(), store.clone()).all().len(), 2);
        assert_eq!(Notes::start(bus.clone(), store.clone()).all()[1].text, "ملاحظة");
        assert_eq!(Shelf::start(bus, store).all().len(), 2);
    }
}
