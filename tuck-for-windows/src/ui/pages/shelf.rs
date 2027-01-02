//! Files parked on the island.
use super::prelude::*;
use crate::data::shelf::Item;

const ROW: f32 = 24.0;

#[derive(Default)]
pub struct Shelf {}

/// A path or file name reads left to right in Arabic too.
fn ltr(s: &str) -> String { format!("\u{202A}{s}\u{202C}") }
fn folder(i: &Item) -> String { i.path.parent().map(|p| p.display().to_string().replace('/', "\\")).unwrap_or_default() }
/// What stays of a folder that does not fit: its own name.
fn leaf(folder: &str) -> String { match folder.trim_end_matches('\\').rsplit_once('\\') { Some((_, l)) => format!("…\\{l}"), None => folder.to_string() } }

/// The 24 high button under a list.
fn small_button(ui: &mut Ui, r: Rect, english: &str) -> bool {
    let w = ui.g.measure(ui.t(english), BODY.bold()) + 24.0;
    let b = Rect::new(r.right() - w, r.bottom() - 24.0, w, 24.0);
    let hit = ui.click(id("clear", 0), b);
    ui.rect(b, 8.0, if ui.hot(b) { TILE_HOT } else { TILE });
    ui.label(english, b, BODY.bold().center());
    hit
}

impl Page for Shelf {
    fn height(&self, _app: &App) -> f32 { CARD }
    /// As many rows as there are, up to ten, and the button under them.
    fn notch_height(&self, app: &App) -> f32 { if app.shelf.is_empty() { 80.0 } else { (app.shelf.len() as f32).clamp(1.0, 10.0) * ROW + 32.0 } }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.shelf.is_empty() { ui.empty(r, "Drop files on the island to keep them here"); return; }
        let list = Rect::new(r.x, r.y, r.w, r.h - 32.0);
        let total = app.shelf.len() as f32 * ROW;
        let w = if total > list.h { list.w - 8.0 } else { list.w };
        let mut opened = false;
        ui.scroll(id("list", 0), list, total, |ui, top| {
            for (n, it) in app.shelf.iter().enumerate() {
                let row = Rect::new(list.x, top + n as f32 * ROW, w, ROW);
                if row.bottom() < list.y || row.y > list.bottom() { continue; }
                let key = it.id as usize;
                let hot = ui.hot(row);
                if hot { ui.rect(row, 6.0, TILE_HOT); }
                let path = it.path.to_string_lossy();
                let mut end = row.right() - 8.0;
                if hot {
                    let x = Rect::new(row.right() - 24.0, row.y, 24.0, ROW);
                    if ui.icon_button(id("del", key), x, '\u{E711}', 9.0) { app.ask(|s| s.data.shelf.remove(it.id)); }
                    end = x.x - 4.0;
                }
                if ui.click(id("open", key), Rect { w: row.w - if hot { 28.0 } else { 0.0 }, ..row }) { app.ask(|s| s.data.apps.launch(&path)); opened = true; }
                let pic = Rect::new(row.x + 8.0, row.cy() - 8.0, 16.0, 16.0);
                match app.icon(&path) { Some(i) => ui.image(&i, pic, 2.0), None => ui.icon('\u{E8A5}', pic, 13.0, SOFT) }
                let x = pic.right() + 8.0;
                let name = it.name();
                let mut place = folder(it);
                let room = end - x;
                // the name first, the folder in what it leaves
                let most = (room - ui.g.measure(&name, BODY) - 12.0).max(room * 0.3).min(room * 0.6);
                if ui.g.measure(&place, SMALL) > most { place = leaf(&place); }
                let pw = (ui.g.measure(&place, SMALL) + 2.0).min(most);
                ui.text(&ltr(&name), Rect::new(x, row.y, room - pw - 12.0, ROW), BODY);
                ui.text(&ltr(&place), Rect::new(end - pw, row.y, pw, ROW), SMALL.end());
            }
        });
        if opened { app.want(Want::Fold); }
        if small_button(ui, r, "Clear") { app.ask(|s| s.data.shelf.clear()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_long_folder_keeps_its_name() {
        assert_eq!((leaf(r"C:\Users\me\Desktop"), leaf(r"C:\"), leaf("")), (r"…\Desktop".to_string(), r"C:\".to_string(), String::new()));
    }
}
