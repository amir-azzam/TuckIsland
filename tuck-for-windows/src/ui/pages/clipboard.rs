//! Clipboard history: press to copy again. Off until the user turns it on.
use super::prelude::*;
use crate::data::clip::{Content, Item};
use std::time::{Duration, Instant};

const ROW: f32 = 24.0;
const COPIED: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Clipboard { copied: Option<(u64, Instant)> }

/// The start of a long text on one line.
fn preview(s: &str) -> String { s.split_whitespace().flat_map(|w| [" ", w]).flat_map(str::chars).skip(1).take(200).collect() }
fn names(paths: &[std::path::PathBuf]) -> String {
    paths.iter().take(8).map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())).collect::<Vec<_>>().join(", ")
}

/// The 24 high button under a list.
fn small_button(ui: &mut Ui, r: Rect, english: &str) -> bool {
    let w = ui.g.measure(ui.t(english), BODY.bold()) + 24.0;
    let b = Rect::new(r.right() - w, r.bottom() - 24.0, w, 24.0);
    let hit = ui.click(id("clear", 0), b);
    ui.rect(b, 8.0, if ui.hot(b) { TILE_HOT } else { TILE });
    ui.label(english, b, BODY.bold().center());
    hit
}

impl Page for Clipboard {
    fn height(&self, _app: &App) -> f32 { CARD }
    /// As many rows as there are, up to ten, and the button under them.
    fn notch_height(&self, app: &App) -> f32 { if !app.settings.clipboard_history { 124.0 } else if app.clip.is_empty() { 80.0 } else { (app.clip.len() as f32).clamp(1.0, 10.0) * ROW + 32.0 } }
    fn beat(&self, _app: &App) -> Option<f64> { if self.copied.is_some_and(|c| c.1.elapsed() < COPIED) { Some(0.25) } else { None } }
    fn shown(&mut self, _app: &mut App) { self.copied = None; }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if !app.settings.clipboard_history {
            ui.label("Keeps the last 30 things you copy, in memory only and never saved. Passwords from password managers are left out.", Rect::new(r.x + 8.0, r.cy() - 56.0, r.w - 16.0, 68.0), Text { color: SOFT, ..BODY.center().lines(4) });
            let w = ui.g.measure(ui.t("Turn on clipboard history"), BODY.bold()) + 24.0;
            if ui.button(id("on", 0), Rect::new(r.cx() - w / 2.0, r.cy() + 24.0, w, 32.0), "Turn on clipboard history", true) { app.ask(|s| s.data.change(|c| c.clipboard_history = true)); }
            return;
        }
        if app.clip.is_empty() { ui.empty(r, "Nothing copied yet. What you copy shows up here."); return; }
        if let Some((_, at)) = self.copied { match COPIED.checked_sub(at.elapsed()) { Some(left) => ui.wake_in(left), None => self.copied = None } }

        let list = Rect::new(r.x, r.y, r.w, r.h - 32.0);
        let now = app.now();
        let items: &[Item] = &app.clip;
        let total = items.len() as f32 * ROW;
        let w = if total > list.h { list.w - 8.0 } else { list.w };
        ui.scroll(id("list", 0), list, total, |ui, top| {
            for (n, it) in items.iter().enumerate() {
                let row = Rect::new(list.x, top + n as f32 * ROW, w, ROW);
                if row.bottom() < list.y || row.y > list.bottom() { continue; }
                let key = it.id as usize;
                let hot = ui.hot(row);
                if hot { ui.rect(row, 6.0, TILE_HOT); }
                let copied = self.copied.is_some_and(|c| c.0 == it.id);
                // at the end of the row: what was just done, or when it was copied and the way to remove it
                let mut end = row.right() - 8.0;
                if hot {
                    let x = Rect::new(row.right() - 24.0, row.y, 24.0, ROW);
                    if ui.icon_button(id("del", key), x, '\u{E711}', 9.0) { app.ask(|s| s.data.clip.remove(it.id)); }
                    end = x.x - 4.0;
                }
                if copied || hot {
                    let at = it.at.naive_local();
                    let stamp = if copied { ui.t("Copied").to_string() }
                        else if (now - at).num_seconds() < 60 { ui.t("Now").to_string() }
                        else { at.format(if at.date() == now.date() { "%H:%M" } else { "%-d/%-m/%Y" }).to_string() };
                    let sw = ui.g.measure(&stamp, SMALL) + 2.0;
                    ui.text(&stamp, Rect::new(end - sw, row.y, sw, ROW), Text { color: if copied { ACCENT } else { SOFT }, ..SMALL.end() });
                    end -= sw + 8.0;
                }
                if ui.click(id("item", key), Rect { w: row.w - if hot { 28.0 } else { 0.0 }, ..row }) {
                    app.ask(|s| s.data.clip.copy(it.id));
                    self.copied = Some((it.id, Instant::now()));
                    ui.again();
                }
                let mut x = row.x + 8.0;
                let main = match &it.content {
                    Content::Text(s) => preview(s),
                    Content::Image(i) => { ui.image(i, Rect::new(x, row.cy() - 9.0, 28.0, 18.0), 4.0); x += 36.0; ui.t("Picture").to_string() }
                    Content::Files(f) => { ui.icon(if f.len() > 1 { '\u{E8B7}' } else { '\u{E8A5}' }, Rect::new(x, row.y, 16.0, ROW), 13.0, SOFT); x += 24.0; names(f) }
                };
                ui.text(&main, Rect::new(x, row.y, end - x, ROW), BODY);
            }
        });
        if small_button(ui, r, "Clear") { app.ask(|s| s.data.clip.clear()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn previews_are_one_short_line() {
        assert_eq!(preview("  a\n\n b\tc "), "a b c");
        assert_eq!(preview(&"é ".repeat(10_000)).chars().count(), 200);
        assert_eq!(preview(""), "");
        assert_eq!(names(&["C:/a/b.pdf".into(), "C:/c.jpg".into()]), "b.pdf, c.jpg");
    }
}
