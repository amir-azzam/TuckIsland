//! What he cleared, by Windows' number and the moment it came: whatever Windows does with it, it is not listed again, not after
//! the next reading and not after a new start. Numbers and times only; no text, no app.
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf};

/// Gone from Windows' list for so long: it does not come back.
const KEEP: i64 = 3 * 86400;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct One { id: u32, at: i64, cleared: i64 }
pub struct Cleared { file: PathBuf, all: Vec<One> }
impl Cleared {
    pub fn load(file: PathBuf) -> Self { let all = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); Self { file, all } }
    /// The same number with another moment is another notice.
    pub fn has(&self, id: u32, at: i64) -> bool { self.all.iter().any(|o| o.id == id && o.at == at) }
    pub fn add(&mut self, gone: &[(u32, i64)]) {
        let now = chrono::Utc::now().timestamp();
        for &(id, at) in gone { if !self.has(id, at) { self.all.push(One { id, at, cleared: now }); } }
        if !gone.is_empty() { self.save(); }
    }
    pub fn tidy(&mut self, there: &HashSet<(u32, i64)>) { self.tidy_at(there, chrono::Utc::now().timestamp()) }
    fn tidy_at(&mut self, there: &HashSet<(u32, i64)>, now: i64) {
        let had = self.all.len();
        self.all.retain(|o| there.contains(&(o.id, o.at)) || now - o.cleared < KEEP);
        if self.all.len() != had { self.save(); }
    }
    fn save(&self) { if let Ok(b) = serde_json::to_vec(&self.all) && let Err(e) = crate::data::util::write_whole(&self.file, &b) { crate::note!("notifications: what was cleared could not be written: {:?}", e.kind()); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn it_stays_cleared_after_a_new_start_and_a_new_one_is_seen() {
        let f = crate::data::util::test_dir("cleared").join("cleared.json");
        let mut c = Cleared::load(f.clone());
        c.add(&[(7, 100), (8, 200)]);
        let mut c2 = Cleared::load(f.clone());
        assert!(c2.has(7, 100) && c2.has(8, 200) && !c2.has(9, 300) && !c2.has(7, 999));
        // Windows let go of one: forgotten later. The other it keeps: remembered as long as it is there
        c2.tidy_at(&HashSet::from([(7, 100)]), chrono::Utc::now().timestamp() + KEEP + 1);
        let c3 = Cleared::load(f.clone());
        assert!(c3.has(7, 100) && !c3.has(8, 200));
        std::fs::write(&f, b"spoilt").unwrap();
        assert!(!Cleared::load(f).has(7, 100));
    }
}
