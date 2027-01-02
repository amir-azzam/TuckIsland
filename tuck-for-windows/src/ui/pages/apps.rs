//! Favourite apps as big icons, and the mode that chooses them.
use super::prelude::*;
use crate::data::apps::{search, App as Program};

const COLS: usize = 4;
const TILE_W: f32 = 76.0;
const TILE_H: f32 = 96.0;
const ROW_GAP: f32 = 8.0;
const ROW: f32 = 24.0;
const FOUND: usize = 30;

#[derive(Default)]
pub struct Apps { editing: bool, query: String, asked: String, found: Vec<Program> }

enum Change { Add(String), Remove(String), Move(String, isize) }

fn apply(list: &mut Vec<String>, c: Change) {
    match c {
        Change::Add(id) => if !list.contains(&id) { list.push(id) },
        Change::Remove(id) => list.retain(|f| *f != id),
        Change::Move(id, by) => if let Some(i) = list.iter().position(|f| *f == id) {
            let to = i.saturating_add_signed(by).min(list.len() - 1);
            let f = list.remove(i);
            list.insert(to, f);
        },
    }
}
/// The app's name, or something readable while the list of apps is not there yet.
fn name(all: &[Program], app_id: &str) -> String {
    if let Some(a) = all.iter().find(|a| a.id == app_id) { return a.name.clone(); }
    let tail = app_id.rsplit('\\').next().unwrap_or(app_id);
    let tail = tail.split(['_', '!']).next().unwrap_or(tail);
    let tail = tail.strip_suffix(".exe").or(tail.strip_suffix(".lnk")).unwrap_or(tail);
    let mut c = tail.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn picture(ui: &Ui, app: &App, app_id: &str, r: Rect) {
    match app.icon(app_id) { Some(i) => ui.image(&i, r, r.w / 5.0), None => { ui.rect(r, r.w / 5.0, TILE); ui.icon('\u{E8A7}', r, r.w * 0.5, SOFT); } }
}

impl Apps {
    fn rows(&self, app: &App) -> usize { if self.query.trim().is_empty() { app.settings.favourites.len() } else { self.found.len() } }

    fn open_editor(&mut self, ui: &mut Ui) { self.editing = true; ui.m.focus = Some(id("search", 0)); ui.again(); }

    fn choose(&mut self, ui: &mut Ui, r: Rect, app: &mut App, all: &[Program]) {
        let w = ui.g.measure(ui.t("Done"), BODY.bold()) + 24.0;
        ui.field(id("search", 0), Rect::new(r.x, r.y, r.w - w - 8.0, 32.0), &mut self.query, "Search apps");
        if ui.button(id("done", 0), Rect::new(r.right() - w, r.y, w, 32.0), "Done", true) { self.editing = false; self.query.clear(); ui.m.focus = None; ui.again(); return; }

        let text = self.query.trim().to_string();
        if app.svc.is_none() {
            // sample answers for the photo tool
            self.found = ["Spotify", "Sticky Notes", "Snipping Tool"].iter().filter(|_| !text.is_empty()).map(|n| Program { id: if *n == "Spotify" { "spotify".into() } else { n.to_string() }, name: n.to_string() }).collect();
            if text != self.asked { self.asked = text.clone(); ui.again(); }
        } else if text != self.asked || (self.found.is_empty() && !text.is_empty()) {
            let found: Vec<Program> = search(all, &text, FOUND).into_iter().cloned().collect();
            if found != self.found || text != self.asked { ui.again(); }
            self.found = found;
            self.asked = text.clone();
        }

        let list = Rect::new(r.x, r.y + 36.0, r.w, r.h - 36.0);
        if self.rows(app) == 0 {
            ui.empty(list, if text.is_empty() { "Search above to add your favourite apps" } else { "No app by that name" });
            return;
        }
        let favourites = app.settings.favourites.clone();
        let mut change = None;
        let total = self.rows(app) as f32 * ROW;
        let w = if total > list.h { list.w - 8.0 } else { list.w };
        ui.scroll(id("choose", 0), list, total, |ui, top| {
            for n in 0..self.rows(app) {
                let row = Rect::new(list.x, top + n as f32 * ROW, w, ROW);
                if row.bottom() < list.y || row.y > list.bottom() { continue; }
                let (app_id, label) = if text.is_empty() { (favourites[n].clone(), name(all, &favourites[n])) } else { (self.found[n].id.clone(), self.found[n].name.clone()) };
                let hot = ui.hot(row);
                if hot { ui.rect(row, 6.0, TILE_HOT); }
                picture(ui, app, &app_id, Rect::new(row.x + 8.0, row.cy() - 8.0, 16.0, 16.0));
                let buttons = if !hot { 24.0 } else if text.is_empty() { 80.0 } else { 28.0 };
                ui.text(&label, Rect::new(row.x + 32.0, row.y, row.w - 40.0 - buttons, ROW), BODY);
                let at = |k: f32| Rect::new(row.right() - (k + 1.0) * 26.0, row.y, 26.0, ROW);
                if text.is_empty() {
                    if !hot { continue; }
                    if n > 0 && ui.icon_button(id("up", n), at(2.0), '\u{E70E}', 10.0) { change = Some(Change::Move(app_id.clone(), -1)); }
                    if n + 1 < favourites.len() && ui.icon_button(id("down", n), at(1.0), '\u{E70D}', 10.0) { change = Some(Change::Move(app_id.clone(), 1)); }
                    if ui.icon_button(id("del", n), at(0.0), '\u{E711}', 9.0) { change = Some(Change::Remove(app_id.clone())); }
                } else {
                    // the whole row adds or takes away
                    let has = favourites.contains(&app_id);
                    if ui.click(id("add", n), row) { change = Some(if has { Change::Remove(app_id.clone()) } else { Change::Add(app_id.clone()) }); }
                    if has { ui.icon('\u{E73E}', at(0.0), 11.0, GOOD); } else if hot { ui.icon('\u{E710}', at(0.0), 11.0, TEXT); }
                }
            }
        });
        if let Some(c) = change { app.ask(|s| s.data.change(|set| apply(&mut set.favourites, c))); }
    }
}

impl Page for Apps {
    fn height(&self, _app: &App) -> f32 { CARD }
    /// In the notch five stand in a row, and it is as high as its rows.
    fn notch_height(&self, app: &App) -> f32 {
        let n = app.settings.favourites.len();
        if self.editing { CARD } else if n == 0 { 110.0 } else { (n.div_ceil(5) as f32 * 88.0 - 8.0 + if n % 5 == 0 { 32.0 } else { 0.0 }).min(256.0) }
    }
    fn shown(&mut self, _app: &mut App) { *self = Self::default(); }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let all = app.ask(|s| s.data.apps.all()).unwrap_or_default();
        if self.editing { return self.choose(ui, r, app, &all); }
        let favourites = app.settings.favourites.clone();
        if favourites.is_empty() {
            ui.label("Your favourite apps will be here", Rect::new(r.x, r.cy() - 32.0, r.w, 20.0), Text { color: SOFT, ..BODY.center() });
            let w = ui.g.measure(ui.t("Add apps"), BODY.bold()) + 24.0;
            if ui.button(id("edit", 0), Rect::new(r.cx() - w / 2.0, r.cy() - 4.0, w, 32.0), "Add apps", true) { self.open_editor(ui); }
            return;
        }
        let notched = app.notch();
        let (cols, wide, high) = if notched { (5, 64.0, 80.0) } else { (COLS, TILE_W, TILE_H) };
        let n = favourites.len();
        let rows = n.div_ceil(cols);
        let gap = (r.w - cols as f32 * wide) / (cols - 1) as f32;
        // one row stands in the middle of the card
        let (left, down) = if rows == 1 && !notched { ((cols - n) as f32 * (wide + gap) / 2.0, (r.h - high) / 2.0) } else { (0.0, 0.0) };
        let tile = |top: f32, i: usize| Rect::new(r.x + left + (i % cols) as f32 * (wide + gap), top + down + (i / cols) as f32 * (high + ROW_GAP), wide, high);
        // the pencil shows while the mouse is on the card: in a free place, or under full rows
        let below = (rows > 1 || notched) && n % cols == 0;
        let total = down + rows as f32 * (high + ROW_GAP) - ROW_GAP + if below { 32.0 } else { 0.0 };
        let on_card = ui.hot(r);
        let (mut opened, mut edit) = (false, false);
        ui.scroll(id("grid", 0), r, total, |ui, top| {
            for (i, f) in favourites.iter().enumerate() {
                let t = tile(top, i);
                if t.bottom() < r.y || t.y > r.bottom() { continue; }
                if ui.click(id("app", i), t) { app.ask(|s| s.data.apps.launch(f)); opened = true; }
                if ui.hot(t) { ui.rect(t, 12.0, TILE_HOT); }
                picture(ui, app, f, Rect::new(t.cx() - 20.0, t.y + if notched { 9.0 } else { 16.0 }, 40.0, 40.0));
                ui.text(&name(&all, f), Rect::new(t.x + 2.0, t.y + if notched { 55.0 } else { 64.0 }, t.w - 4.0, 16.0), SMALL.center());
            }
            if on_card {
                let at = if rows == 1 && !notched { Rect::new(r.right() - 32.0, r.bottom() - 32.0, 32.0, 32.0) }
                    else if below { Rect::new(r.right() - 32.0, top + total - 32.0, 32.0, 32.0) }
                    else { let t = tile(top, n); Rect::new(t.cx() - 16.0, t.y + 16.0, 32.0, 32.0) };
                edit = ui.icon_button(id("edit", 0), at, '\u{E70F}', 13.0);
            }
        });
        if opened { app.want(Want::Fold); }
        if edit { self.open_editor(ui); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn favourites_change() {
        let mut l: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        apply(&mut l, Change::Move("a".into(), -1));
        apply(&mut l, Change::Move("a".into(), 1));
        apply(&mut l, Change::Move("c".into(), 1));
        apply(&mut l, Change::Add("a".into()));
        apply(&mut l, Change::Add("d".into()));
        apply(&mut l, Change::Remove("c".into()));
        apply(&mut l, Change::Move("gone".into(), 1));
        assert_eq!(l, ["b", "a", "d"]);
    }
    #[test] fn names_without_the_list() {
        assert_eq!(name(&[], r"shell:AppsFolder\Microsoft.Calc_8wekyb!App"), "Microsoft.Calc");
        assert_eq!(name(&[], "files"), "Files");
        assert_eq!(name(&[], ""), "");
        assert_eq!(name(&[Program { id: "x".into(), name: "Paint".into() }], "x"), "Paint");
    }
}
