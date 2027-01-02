//! The list of notifications.
use super::prelude::*;
use crate::sys::notify::Access;
use chrono::NaiveDateTime;
use std::sync::Arc;

#[derive(Default)]
pub struct Notices {}

const HEAD: f32 = 24.0;
const GAP: f32 = 8.0;
const BANNER: f32 = 32.0;
const NOTE: f32 = 68.0;

enum Banner { Denied, Quiet }
fn banner(app: &App) -> Option<Banner> {
    if app.ask(|s| s.notify.access()) == Some(Access::Denied) { return Some(Banner::Denied); }
    app.settings.notices.quiet.then_some(Banner::Quiet)
}

/// Windows bodies carry line breaks; a card has one line for them.
fn flat(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

/// How long ago, as (the pattern, the number for it).
pub(super) fn ago(at: NaiveDateTime, now: NaiveDateTime) -> (&'static str, i64) {
    let minutes = (now - at).num_minutes();
    let days = (now.date() - at.date()).num_days();
    if minutes < 1 { ("Now", 0) }
    else if minutes < 60 { ("{}m", minutes) }
    else if days <= 0 { ("{}h", minutes / 60) }
    else if days == 1 { ("Yesterday", 1) }
    else { ("{}d", days) }
}

enum Act { Open(String, u32, chrono::DateTime<chrono::Local>), Dismiss(u32), Mute(String) }

/// Mutes the app, or lets it pop again.
fn flip(muted: &mut Vec<String>, app: &str) {
    let had = muted.len();
    muted.retain(|m| m != app);
    if muted.len() == had { muted.push(app.to_string()); }
}

impl Page for Notices {
    /// One card whatever is in it: the list scrolls.
    fn height(&self, _app: &App) -> f32 { CARD }
    /// Three of them, and the beginning of a fourth to say that there are more.
    fn notch_height(&self, app: &App) -> f32 { (HEAD + GAP + if banner(app).is_some() { BANNER + GAP } else { 0.0 } + if app.notices.is_empty() { 64.0 } else { app.notices.len() as f32 * (NOTE + GAP) - GAP }).min(284.0) }

    fn beat(&self, app: &App) -> Option<f64> { (!app.notices.is_empty()).then_some(30.0) }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let title = ui.t("Notifications");
        ui.text(title, Rect::new(r.x, r.y, 220.0, HEAD), TITLE);
        if !app.notices.is_empty() {
            let w = ui.g.measure(title, TITLE);
            ui.text(&app.notices.len().to_string(), Rect::new(r.x + w + 8.0, r.y, 40.0, HEAD), Text { size: 13.0, ..SMALL });
            let w = ui.g.measure(ui.t("Clear all"), Text { weight: 500, ..BODY }) + 24.0;
            if small(ui, id("clear", 0), Rect::new(r.right() - w, r.y, w, HEAD), "Clear all") { app.ask(|s| s.notify.clear()); }
        }
        let mut y = r.y + HEAD + GAP;
        if let Some(b) = banner(app) {
            let (words, button) = match b {
                Banner::Denied => ("Windows doesn't let Tuck read notifications. Allow it in Windows settings.", "Open settings"),
                Banner::Quiet => ("Quiet is on: notices are listed here but nothing pops up.", "Turn off"),
            };
            let bw = ui.g.measure(ui.t(button), Text { weight: 500, ..BODY }) + 24.0;
            let line = Rect::new(r.x, y, r.w - bw - 8.0, BANNER);
            let words = ui.t(words);
            let two = ui.g.measure(words, SMALL) > line.w;
            ui.text(words, if two { Rect::new(line.x, y, line.w, BANNER) } else { line }, Text { color: WARN, ..SMALL.lines(if two { 2 } else { 1 }) });
            if small(ui, id("banner", 0), Rect::new(r.right() - bw, y + 4.0, bw, 24.0), button) {
                match b {
                    Banner::Denied => { app.ask(|s| s.data.apps.open_settings("ms-settings:privacy-notifications")); app.want(Want::Fold); }
                    Banner::Quiet => { app.ask(|s| s.data.change(|x| x.notices.quiet = false)); }
                }
            }
            y += BANNER + GAP;
        }
        let list = Rect::new(r.x, y, r.w, r.bottom() - y);
        if app.notices.is_empty() { ui.empty(list, "No notifications. New ones land here."); return; }

        let now = app.now();
        let content = app.notices.len() as f32 * (NOTE + GAP) - GAP;
        let icons: Vec<_> = app.notices.iter().map(|n| n.icon.clone().or_else(|| app.icon(&n.app_id))).collect();
        let mut act = None;
        let muted = &app.settings.notices.muted;
        ui.scroll(id("list", 0), list, content, |ui, top| {
            let w = if content > list.h { r.w - 8.0 } else { r.w };
            let mut y = top;
            for (n, icon) in app.notices.iter().zip(&icons) {
                let card = Rect::new(r.x, y, w, NOTE);
                y += NOTE + GAP;
                if card.bottom() < list.y || card.y > list.bottom() { continue; }
                let key = n.id as usize;
                let x = Rect::new(card.right() - 32.0, card.cy() - 12.0, 24.0, 24.0);
                let bell = Rect { x: x.x - 24.0, ..x };
                let off = muted.contains(&n.app_id);
                // the bell waits for the mouse, and stays where it says something
                let can_mute = !n.app_id.is_empty() && (off || ui.hot(card));
                let (on_x, on_bell) = (ui.hot(x), can_mute && ui.hot(bell));
                ui.rect(card, 12.0, if ui.hot(card) && !on_x && !on_bell { TILE_HOT } else { TILE });
                let pic = Rect::new(card.x + 12.0, card.cy() - 12.0, 24.0, 24.0);
                match icon { Some(i) => ui.image(i, pic, 6.0), None => ui.icon('\u{EA8F}', pic, 20.0, TEXT) }

                let tx = card.x + 48.0;
                let tw = if can_mute { bell.x } else { x.x } - 8.0 - tx;
                let (pattern, many) = ago(n.at.naive_local(), now);
                let when = ui.t(pattern).replace("{}", &many.to_string());
                let ww = ui.g.measure(&when, SMALL) + 2.0;
                ui.text(&when, Rect::new(tx + tw - ww, card.y + 8.0, ww, 16.0), SMALL.end());
                ui.text(&n.app, Rect::new(tx, card.y + 8.0, tw - ww - 8.0, 16.0), SMALL);
                let title = flat(&n.title);
                ui.text(if title.is_empty() { &n.app } else { &title }, Rect::new(tx, card.y + 24.0, tw, 18.0), BODY.bold());
                ui.text(&flat(&n.body), Rect::new(tx, card.y + 43.0, tw, 18.0), Text { color: SOFT, ..BODY });

                if can_mute {
                    if on_bell { ui.rect(bell, 8.0, LINE); }
                    ui.icon('\u{E7ED}', bell, 12.0, if off { ACCENT } else { SOFT });
                    ui.tip(id("bell", key), bell, if off { "Unmute" } else { "Mute this app" });
                    if ui.click(id("bell", key), bell) { act = Some(Act::Mute(n.app_id.clone())); }
                }
                if on_x { ui.rect(x, 8.0, LINE); }
                ui.icon('\u{E711}', x, 11.0, TEXT);
                if ui.click(id("x", key), x) { act = Some(Act::Dismiss(n.id)); }
                if !on_x && !on_bell && ui.click(id("card", key), card) { act = Some(Act::Open(n.app_id.clone(), n.id, n.at)); }
            }
        });
        match act {
            Some(Act::Open(a, i, at)) => { app.ask(|s| s.notify.open_from(&a, i, at)); app.want(Want::Fold); }
            Some(Act::Dismiss(i)) => { app.ask(|s| s.notify.dismiss(i)); }
            Some(Act::Mute(a)) => {
                flip(&mut Arc::make_mut(&mut app.settings).notices.muted, &a);
                let now = app.settings.notices.muted.contains(&a);
                app.ask(|s| s.data.change(|c| if c.notices.muted.contains(&a) != now { flip(&mut c.notices.muted, &a) }));
                ui.again();
            }
            None => {}
        }
    }
}

fn small(ui: &mut Ui, i: Id, r: Rect, english: &str) -> bool {
    let hit = ui.click(i, r);
    ui.rect(r, 8.0, if ui.hot(r) { TILE_HOT } else { TILE });
    ui.label(english, Rect::new(r.x + 4.0, r.y, r.w - 8.0, r.h), Text { weight: 500, ..BODY.center() });
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap() }

    #[test] fn how_long_ago() {
        let now = at(30, 18, 40);
        assert_eq!(ago(at(30, 18, 40), now).0, "Now");
        assert_eq!(ago(at(30, 18, 38), now), ("{}m", 2));
        assert_eq!(ago(at(30, 17, 10), now), ("{}h", 1));
        assert_eq!(ago(at(29, 23, 0), now).0, "Yesterday");
        assert_eq!(ago(at(27, 9, 0), now), ("{}d", 3));
        // just after midnight, a minute ago is still minutes
        assert_eq!(ago(at(29, 23, 59), at(30, 0, 1)), ("{}m", 2));
        // the clock moved back
        assert_eq!(ago(at(30, 19, 0), now).0, "Now");
    }
    #[test] fn muting_is_undone_by_muting_again() {
        let mut m = vec!["a".to_string()];
        flip(&mut m, "b");
        assert_eq!(m, ["a", "b"]);
        flip(&mut m, "a");
        assert_eq!(m, ["b"]);
    }
    #[test] fn a_body_is_one_line() {
        assert_eq!(flat(" a\r\n\nb "), "a b");
    }
}
