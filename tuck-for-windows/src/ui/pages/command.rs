//! The command bar: type, see what would happen, Enter.
use super::prelude::*;
use crate::data::command::{Action, Hit};
use chrono::{NaiveDate, NaiveDateTime};
use std::time::Duration;

const ROW: f32 = 24.0;
const HEAD: f32 = 36.0;
const SHOWN: usize = 7;
/// Rows that fit under the field.
const FIT: usize = 6;

#[derive(Default)]
pub struct Command { text: String, asked: String, hits: Vec<Hit>, chosen: usize, /** how many apps were known when it last looked */ apps: usize }

/// The chosen answer after up (-1) or down (+1), round the ends.
fn step(chosen: usize, by: isize, count: usize) -> usize { if count == 0 { 0 } else { (chosen as isize + by).rem_euclid(count as isize) as usize } }

/// Up and down, by key or wheel.
fn arrows(ui: &mut Ui) -> isize {
    let wheel = ui.wheel_left();
    ui.m.take_key(0x28) as isize - ui.m.take_key(0x26) as isize - (wheel > 0.0) as isize + (wheel < 0.0) as isize
}

fn length(d: Duration, t: impl Fn(&'static str) -> &'static str) -> String {
    let s = d.as_secs();
    let parts = [(s / 3600, "{} h"), (s / 60 % 60, "{} min"), (s % 60, "{} sec")];
    let said: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|p| t(p.1).replace("{}", &p.0.to_string())).collect();
    if said.is_empty() { t("{} sec").replace("{}", "0") } else { said.join(" ") }
}

fn day(at: NaiveDateTime, today: NaiveDate) -> (&'static str, String) {
    let time = at.format("%H:%M").to_string();
    match (at.date() - today).num_days() { 0 => ("Today", time), 1 => ("Tomorrow", time), _ => ("", format!("{} {time}", at.format("%-d/%-m"))) }
}

/// Icon, what it will do, and a short note at the end.
fn words(a: &Action, today: NaiveDate, t: impl Fn(&'static str) -> &'static str) -> (char, String, String) {
    let with = |k: &'static str, v: &str| t(k).replace("{}", v);
    match a {
        Action::OpenApp { name, .. } => ('\u{E8A7}', with("Open {}", name), String::new()),
        Action::Timer { length: l, label } => ('\u{E916}', t("Start a {} timer").replace("{}", &length(*l, &t)), label.clone()),
        Action::Pomodoro => ('\u{E823}', t("Start a pomodoro").into(), String::new()),
        Action::Stopwatch => ('\u{E916}', t("Start the stopwatch").into(), String::new()),
        Action::Reminder { text, at } => { let (d, time) = day(*at, today); ('\u{EA8F}', with("Remind me: {}", text), if d.is_empty() { time } else { format!("{} {time}", t(d)) }) }
        Action::Calculate { sum, answer } => ('\u{E8EF}', format!("\u{202A}{sum} = {answer}\u{202C}"), t("Copy").into()),
        Action::Todo(s) => ('\u{E73A}', with("Add to to-do: {}", s), String::new()),
        Action::Note(s) => ('\u{E70B}', with("Save a note: {}", s), String::new()),
        Action::Web { text, .. } => ('\u{E774}', with("Search the web for {}", text), String::new()),
    }
}

/// One of each, for the photo tool.
fn samples(text: &str, now: NaiveDateTime) -> Vec<Hit> {
    if text.trim().is_empty() { return vec![]; }
    let text = text.to_string();
    [Action::OpenApp { id: "spotify".into(), name: "Spotify".into() }, Action::Timer { length: Duration::from_secs(25 * 60), label: "Tea".into() },
        Action::Calculate { sum: "12*(3+4)".into(), answer: "84".into() }, Action::Reminder { text: "Call the bank".into(), at: now + chrono::Duration::hours(15) },
        Action::Todo(text.clone()), Action::Note(text.clone()), Action::Web { url: String::new(), text }]
        .into_iter().map(|action| Hit { action, score: 0 }).collect()
}

impl Page for Command {
    fn height(&self, _app: &App) -> f32 { CARD }
    fn notch_height(&self, _app: &App) -> f32 { HEAD + if self.hits.is_empty() { 60.0 } else { self.hits.len().min(FIT) as f32 * ROW } }
    fn shown(&mut self, _app: &mut App) { *self = Self::default(); }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let field = id("command", 0);
        // the keyboard is here from the start, and comes back after a press on an answer
        if !ui.m.down { ui.m.focus = Some(field); }
        let by = arrows(ui);
        let enter = ui.field(field, Rect::new(r.x, r.y, r.w, 32.0), &mut self.text, "Type a command");
        // the field lets go of the keyboard on Escape, or on a press outside it
        if ui.m.focus != Some(field) && !ui.m.down { app.want(Want::Fold); }

        // the list of apps is read when first asked for: look again when it is there
        let apps = app.ask(|s| s.data.apps.all().len()).unwrap_or(0);
        if self.text != self.asked || apps != self.apps {
            self.apps = apps;
            self.asked = self.text.clone();
            self.hits = app.ask(|s| s.data.command(&self.text)).unwrap_or_else(|| samples(&self.text, app.now()));
            self.hits.truncate(SHOWN);
            self.chosen = 0;
            ui.again();
        }
        self.chosen = step(self.chosen, by, self.hits.len());

        let list = Rect::new(r.x, r.y + HEAD, r.w, r.h - HEAD);
        if self.hits.is_empty() { ui.empty(list, "An app, a timer, a sum, a reminder or a web search"); return; }
        let today = app.now().date();
        let mut run = if enter { Some(self.chosen) } else { None };
        // the view follows the chosen answer
        let first = (self.chosen + 1).saturating_sub(FIT);
        let more = self.hits.len() > FIT;
        for (n, h) in self.hits.iter().enumerate().skip(first).take(FIT) {
            let row = Rect::new(r.x, list.y + (n - first) as f32 * ROW, if more { r.w - 8.0 } else { r.w }, ROW);
            if ui.click(id("hit", n), row) { run = Some(n); }
            let chosen = n == self.chosen;
            if chosen { ui.rect(row, 6.0, TILE_HOT); } else if ui.hot(row) { ui.rect(row, 6.0, TILE); }
            let (glyph, main, note) = words(&h.action, today, |k| ui.t(k));
            let picture = match &h.action { Action::OpenApp { id, .. } => app.icon(id), _ => None };
            match picture {
                Some(i) => ui.image(&i, Rect::new(row.x + 8.0, row.cy() - 8.0, 16.0, 16.0), 3.0),
                None => ui.icon(glyph, Rect::new(row.x + 8.0, row.y, 16.0, ROW), 13.0, if chosen { ACCENT } else { SOFT }),
            }
            let end = row.right() - if chosen { 28.0 } else { 8.0 };
            let note_w = if note.is_empty() { 0.0 } else { ui.g.measure(&note, SMALL).min(110.0) + 2.0 };
            let x = row.x + 32.0;
            ui.text(&main, Rect::new(x, row.y, end - x - note_w - 8.0, ROW), BODY);
            if !note.is_empty() { ui.text(&note, Rect::new(end - note_w, row.y, note_w, ROW), SMALL.end()); }
            if chosen { ui.icon('\u{E751}', Rect::new(row.right() - 24.0, row.y, 20.0, ROW), 11.0, SOFT); }
        }
        if more {
            let h = list.h * FIT as f32 / self.hits.len() as f32;
            ui.rect(Rect::new(r.right() - 3.0, list.y + (list.h - h) * first as f32 / (self.hits.len() - FIT) as f32, 3.0, h), 1.5, LINE);
        }
        if let Some(hit) = run.and_then(|n| self.hits.get(n)) {
            app.ask(|s| match &hit.action { Action::Calculate { answer, .. } => s.data.clip.copy_text(answer), a => s.data.run(a) });
            app.want(Want::Fold);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn same(s: &'static str) -> &'static str { s }
    #[test] fn arrows_go_round() { assert_eq!((6, 0, 3, 0), (step(0, -1, 7), step(6, 1, 7), step(2, 1, 7), step(0, 1, 0))); }
    #[test] fn lengths() {
        let l = |s| length(Duration::from_secs(s), same);
        assert_eq!(("25 min", "1 h 30 min", "45 sec", "0 sec"), (&*l(1500), &*l(5400), &*l(45), &*l(0)));
    }
    #[test] fn says_what_it_does() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let say = |a| words(&a, today, same);
        assert_eq!(say(Action::OpenApp { id: "x".into(), name: "Spotify".into() }).1, "Open Spotify");
        assert_eq!(say(Action::Timer { length: Duration::from_secs(1500), label: String::new() }).1, "Start a 25 min timer");
        let at = today.succ_opt().unwrap().and_hms_opt(9, 0, 0).unwrap();
        assert_eq!(say(Action::Reminder { text: "x".into(), at }).2, "Tomorrow 09:00");
    }
}
