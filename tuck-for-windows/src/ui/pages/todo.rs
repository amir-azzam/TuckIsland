//! To-do list: add, tick, edit on press, remove, clear what is done.
use super::prelude::*;
use crate::data::todo::Task;

const ROW: f32 = 24.0;
/// In the notch.
const NOTCH_ROW: f32 = 28.0;
const EDIT: &str = "edit";

#[derive(Default)]
pub struct Todo { new: String, edit: Option<(u64, String, String)> }

/// Open ones in the user's order, then the done ones.
fn ordered(all: &[Task]) -> Vec<&Task> { let mut v: Vec<&Task> = all.iter().collect(); v.sort_by_key(|t| t.done); v }
fn flat(s: &str) -> String { s.replace(['\r', '\n', '\t'], " ") }

impl Page for Todo {
    fn height(&self, _app: &App) -> f32 { CARD }
    /// As many rows as there are tasks, up to six.
    fn notch_height(&self, app: &App) -> f32 { 40.0 + (app.todo.len() as f32).clamp(2.0, 6.0) * NOTCH_ROW }
    fn shown(&mut self, app: &mut App) { self.edit = None; self.new = app.drafts.remove("todo").unwrap_or_default(); }
    fn leaving(&mut self, app: &mut App) {
        if let Some((n, buf, was)) = self.edit.take() { if buf != was && !buf.trim().is_empty() { app.ask(|s| s.data.todo.edit(n, buf.trim())); } }
        if self.new.trim().is_empty() { app.drafts.remove("todo"); } else { app.drafts.insert("todo", self.new.clone()); }
    }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let done = app.todo.iter().any(|t| t.done);
        let clear = if done { ui.g.measure(ui.t("Clear done"), BODY.bold()) + 24.0 } else { 0.0 };
        let foot = Rect::new(r.x, r.bottom() - 32.0, if done { r.w - clear - 8.0 } else { r.w }, 32.0);
        if ui.field(id("new", 0), foot, &mut self.new, "Add a task") && !self.new.trim().is_empty() {
            app.ask(|s| s.data.todo.add(self.new.trim()));
            self.new.clear();
        }
        if done && ui.button(id("clear", 0), Rect::new(r.right() - clear, foot.y, clear, 32.0), "Clear done", false) { app.ask(|s| s.data.todo.clear_done()); }
        if self.edit.as_ref().is_some_and(|e| !app.todo.iter().any(|t| t.id == e.0)) { self.edit = None; }
        let list = Rect::new(r.x, r.y, r.w, r.h - 36.0);
        if app.todo.is_empty() { ui.empty(list, "Nothing to do. Type a task below."); return; }

        let notched = app.notch();
        let high = if notched { NOTCH_ROW } else { ROW };
        let list = if notched { Rect { h: r.h - 40.0, ..list } } else { list };
        let rows = ordered(&app.todo);
        let total = rows.len() as f32 * high;
        let w = if total > list.h { list.w - 8.0 } else { list.w };
        ui.scroll(id("list", 0), list, total, |ui, top| {
            for (n, t) in rows.iter().enumerate() {
                let row = Rect::new(list.x, top + n as f32 * high, w, high);
                let editing = self.edit.as_ref().is_some_and(|e| e.0 == t.id);
                if !editing && (row.bottom() < list.y || row.y > list.bottom()) { continue; }
                let key = t.id as usize;
                let hot = ui.hot(row);
                if hot && !editing { ui.rect(row, 6.0, TILE_HOT); }
                let check = Rect::new(row.x, row.y, 30.0, high);
                if ui.click(id("check", key), check) { app.ask(|s| s.data.todo.set_done(t.id, !t.done)); }
                let dot = Rect::new(row.x + 8.0, row.cy() - 8.0, 16.0, 16.0);
                if notched {
                    if t.done { ui.circle(dot, TEXT); ui.icon('\u{E73E}', dot, 10.0, ON_ACCENT); } else { ui.hoop(dot.inset(0.75), 1.5, if ui.hot(check) { TEXT } else { SOFT }); }
                } else {
                    ui.circle(dot, if ui.hot(check) { FAINT } else { LINE });
                    if t.done { ui.icon('\u{E73E}', dot, 10.0, GOOD); }
                }

                let body = Rect::new(row.x + 32.0, row.y, row.w - 40.0 - if hot { 20.0 } else { 0.0 }, high);
                if editing {
                    let eid = id(EDIT, 0);
                    let (_, buf, was) = self.edit.as_mut().unwrap();
                    let enter = ui.field(eid, Rect::new(body.x - 4.0, row.y, row.right() - body.x + 4.0 - if hot { 28.0 } else { 0.0 }, high), buf, "Task");
                    let left = ui.m.focus != Some(eid);
                    // only Escape drops what was typed
                    if enter || left {
                        if !ui.m.escaped && buf != was && !buf.trim().is_empty() { app.ask(|s| s.data.todo.edit(t.id, buf.trim())); }
                        if enter { ui.m.focus = None; }
                        self.edit = None;
                        ui.again();
                    }
                } else {
                    if ui.click(id("text", key), body) {
                        let s = flat(&t.text);
                        self.edit = Some((t.id, s.clone(), s));
                        ui.m.focus = Some(id(EDIT, 0));
                        ui.again();
                    }
                    let style = Text { color: if t.done { SOFT } else { TEXT }, ..BODY };
                    let text = flat(&t.text);
                    ui.text(&text, body, style);
                    if t.done { let w = ui.g.measure(&text, style).min(body.w); ui.rect(Rect::new(body.x, row.cy() + 0.5, w, 1.0), 0.0, SOFT); }
                }
                if hot && ui.icon_button(id("del", key), Rect::new(row.right() - 24.0, row.y, 24.0, high), '\u{E711}', 9.0) { app.ask(|s| s.data.todo.remove(t.id)); }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn done_go_last_in_order() {
        let t = |id, done| Task { id, text: String::new(), done, created: chrono::Local::now() };
        let all = [t(1, true), t(2, false), t(3, true), t(4, false)];
        assert_eq!(ordered(&all).iter().map(|t| t.id).collect::<Vec<_>>(), [2, 4, 1, 3]);
    }
}
