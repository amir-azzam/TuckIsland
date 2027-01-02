//! Quick notes: add, read, edit on press, copy, remove.
use super::prelude::*;
use crate::data::notes::Note;
use chrono::NaiveDateTime;
use std::{collections::HashMap, time::{Duration, Instant}};

const LINE_H: f32 = 17.0;
/// A card is this high, more only for a third line.
const NOTE: f32 = 68.0;
const GAP: f32 = 8.0;
const COPIED: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Notes { new: String, edit: Option<(u64, String, String)>, lines: HashMap<u64, Measured>, copied: Option<(u64, Instant)> }

/// A note's lines, and what they were measured for: its last change and the width.
struct Measured { changed: chrono::DateTime<chrono::Local>, width: f32, lines: usize }

fn flat(s: &str) -> String { s.replace(['\r', '\n', '\t'], " ") }

/// Lines the text takes when wrapped by words, at most 3.
fn wrapped(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> usize {
    let text: String = text.chars().take(600).collect();
    let space = measure("a a") - measure("aa");
    let mut lines = 0;
    for part in text.trim_end().split('\n') {
        lines += 1;
        let mut x = 0.0;
        for word in part.split_whitespace() {
            if lines >= 3 { return 3; }
            let w = measure(word);
            if x > 0.0 && x + space + w > width { lines += 1; x = 0.0; }
            if x > 0.0 { x += space; }
            // a word wider than the line breaks by letters
            if x == 0.0 && w > width { let extra = (w / width).ceil() as usize - 1; lines += extra; x = w - extra as f32 * width; } else { x += w; }
        }
        if lines >= 3 { return 3; }
    }
    lines.max(1)
}

/// "Now", the time today, "Yesterday", else the date. The first part is a word to translate.
fn when(at: NaiveDateTime, now: NaiveDateTime) -> (&'static str, String) {
    let days = (now.date() - at.date()).num_days();
    if (now - at).num_seconds().abs() < 60 { ("Now", String::new()) }
    else if days == 0 { ("", at.format("%H:%M").to_string()) }
    else if days == 1 { ("Yesterday", String::new()) }
    else { ("", at.format("%-d/%-m/%Y").to_string()) }
}

impl Notes {
    fn lines_of(&self, n: &Note) -> f32 { self.lines.get(&n.id).map_or(1, |m| m.lines) as f32 }
    fn card(&self, n: &Note) -> f32 { (self.lines_of(n) * LINE_H + 36.0).max(NOTE) }
}

impl Page for Notes {
    fn height(&self, _app: &App) -> f32 { CARD }
    fn notch_height(&self, app: &App) -> f32 { if app.notes.is_empty() { 110.0 } else { (app.notes.iter().map(|n| self.card(n) + GAP).sum::<f32>() - GAP + 40.0).min(300.0) } }
    fn beat(&self, app: &App) -> Option<f64> { if app.notes.is_empty() { None } else { Some(60.0) } }
    fn shown(&mut self, app: &mut App) { self.edit = None; self.new = app.drafts.remove("notes").unwrap_or_default(); }
    fn leaving(&mut self, app: &mut App) {
        if let Some((n, buf, was)) = self.edit.take() { if buf != was && !buf.trim().is_empty() { app.ask(|s| s.data.notes.edit(n, buf.trim())); } }
        if self.new.trim().is_empty() { app.drafts.remove("notes"); } else { app.drafts.insert("notes", self.new.clone()); }
    }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if ui.field(id("new", 0), Rect::new(r.x, r.bottom() - 32.0, r.w, 32.0), &mut self.new, "Add a note") && !self.new.trim().is_empty() {
            app.ask(|s| s.data.notes.add(self.new.trim()));
            self.new.clear();
        }
        if self.edit.as_ref().is_some_and(|e| !app.notes.iter().any(|n| n.id == e.0)) { self.edit = None; }
        let list = Rect::new(r.x, r.y, r.w, r.h - if app.notch() { 40.0 } else { 36.0 });
        if app.notes.is_empty() { ui.empty(list, "No notes yet. Type one below."); return; }

        // measured for the narrower card, the one beside a scroll thumb
        let width = list.w - 8.0 - 24.0;
        let mut changed = false;
        for n in &app.notes {
            let old = self.lines.get(&n.id);
            if old.is_some_and(|m| m.changed == n.changed && m.width == width) { continue; }
            let lines = wrapped(&n.text, width - 4.0, |s| ui.g.measure(s, BODY));
            changed |= old.map_or(1, |m| m.lines) != lines;
            self.lines.insert(n.id, Measured { changed: n.changed, width, lines });
        }
        if changed { ui.again(); }
        if let Some((_, at)) = self.copied { match COPIED.checked_sub(at.elapsed()) { Some(left) => ui.wake_in(left), None => self.copied = None } }

        let total: f32 = app.notes.iter().map(|n| self.card(n) + GAP).sum::<f32>() - GAP;
        let w = if total > list.h { list.w - 8.0 } else { list.w };
        let now = app.now();
        ui.scroll(id("list", 0), list, total, |ui, top| {
            let mut y = top;
            for n in &app.notes {
                let card = Rect::new(list.x, y, w, self.card(n));
                y += card.h + GAP;
                let editing = self.edit.as_ref().is_some_and(|e| e.0 == n.id);
                if !editing && (card.bottom() < list.y || card.y > list.bottom()) { continue; }
                let key = n.id as usize;
                let hot = ui.hot(card);
                ui.rect(card, 12.0, if hot && !editing { TILE_HOT } else { TILE });
                if editing {
                    let eid = id("edit", 0);
                    let (_, buf, was) = self.edit.as_mut().unwrap();
                    let enter = ui.field(eid, Rect::new(card.x + 2.0, card.cy() - 16.0, card.w - 4.0, 32.0), buf, "Note");
                    let left = ui.m.focus != Some(eid);
                    // only Escape drops what was typed
                    if enter || left {
                        if !ui.m.escaped && buf != was && !buf.trim().is_empty() { app.ask(|s| s.data.notes.edit(n.id, buf.trim())); }
                        if enter { ui.m.focus = None; }
                        self.edit = None;
                        ui.again();
                    }
                    continue;
                }
                let text_h = self.lines_of(n) * LINE_H;
                let top = card.y + (card.h - text_h - 18.0) / 2.0;
                let foot = Rect::new(card.x + 12.0, top + text_h + 2.0, card.w - 24.0, 16.0);
                let short: String = n.text.trim_end().chars().take(600).collect();
                ui.text(&short, Rect::new(foot.x, top, foot.w, text_h + 1.0), BODY.lines(3));
                let (word, rest) = when(n.changed.naive_local(), now);
                let stamp = if word.is_empty() { rest } else { ui.t(word).to_string() };
                ui.text(&stamp, Rect { w: foot.w - 60.0, ..foot }, SMALL);

                let done = self.copied.is_some_and(|(c, _)| c == n.id);
                let at = |k: f32| Rect::new(card.right() - 8.0 - (k + 1.0) * 26.0, foot.cy() - 11.0, 26.0, 22.0);
                let mut taken = false;
                if hot || done {
                    if ui.icon_button(id("copy", key), at(1.0), if done { '\u{E73E}' } else { '\u{E8C8}' }, 12.0) {
                        app.ask(|s| s.data.clip.copy_text(&n.text));
                        self.copied = Some((n.id, Instant::now()));
                        ui.again();
                    }
                    taken = ui.hot(at(1.0));
                }
                if hot {
                    if ui.icon_button(id("del", key), at(0.0), '\u{E711}', 9.0) { app.ask(|s| s.data.notes.remove(n.id)); }
                    taken |= ui.hot(at(0.0));
                }
                if !taken && ui.click(id("text", key), card) {
                    let s = flat(&n.text);
                    self.edit = Some((n.id, s.clone(), s));
                    ui.m.focus = Some(id("edit", 0));
                    ui.again();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    #[test] fn lines() {
        let m = |s: &str| s.chars().count() as f32;
        assert_eq!((1, 2, 3, 3, 2), (wrapped("", 10.0, m), wrapped("hello there you", 10.0, m), wrapped(&"word ".repeat(100), 10.0, m), wrapped("a\n\nb\nc\nd", 10.0, m), wrapped(&"x".repeat(15), 10.0, m)));
    }
    #[test] fn stamps() {
        let now = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 30, 0).unwrap();
        let ago = |m| when(now - chrono::Duration::minutes(m), now);
        assert_eq!(ago(0).0, "Now");
        assert_eq!(ago(20).1, "00:10");
        assert_eq!(ago(60).0, "Yesterday");
        assert_eq!(ago(3000).1, "29/12/2026");
    }
}
