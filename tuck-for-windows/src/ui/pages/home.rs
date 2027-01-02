//! The clock, as on Tuck Island's home page: a big time, the date under it, nothing else.
use super::prelude::*;
use crate::{data::settings::Dots, ui::window::clock_24h};
use chrono::{Datelike, NaiveDateTime, Timelike};

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const CLOCK: Text = Text::new(56.0, TEXT).medium();
const PERIOD: Text = Text::new(15.0, SOFT).medium();
const DATE: Text = Text::new(15.0, SOFT);

/// The time, and AM or PM when Windows shows twelve hours.
fn time(t: NaiveDateTime, all_day: bool) -> (String, Option<&'static str>) {
    if all_day { (t.format("%H:%M").to_string(), None) } else { (t.format("%-I:%M").to_string(), Some(if t.hour() < 12 { "AM" } else { "PM" })) }
}

#[derive(Default)]
pub struct Home;
impl Page for Home {
    fn height(&self, _: &App) -> f32 { CARD }
    fn notch_height(&self, _: &App) -> f32 { 104.0 }
    // the island draws it again when the minute changes
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.notch() {
            let now = app.now();
            ui.dots(&time(now, clock_24h()).0, Rect::new(r.x, r.y + 2.0, r.w, 63.0), TEXT);
            date(ui, Rect::new(r.x, r.y + 78.0, r.w, 22.0), now);
            return;
        }
        // the middle of the whole island, not of the part beside the rail
        let r = if app.settings.dots == Dots::Right { Rect { w: r.w + super::RAIL - 16.0, ..r } } else { r };
        let now = app.now();
        let (clock, half) = time(now, clock_24h());
        let half = half.map(|h| ui.t(h).to_string());
        let (w, p) = (ui.g.measure(&clock, CLOCK) + 1.0, half.as_ref().map_or(0.0, |h| ui.g.measure(h, PERIOD) + 1.0));
        let all = w + if half.is_some() { 4.0 + p } else { 0.0 };
        // 68 and 18 are the heights of their lines, 4 is between them
        let (x, y) = (r.cx() - all / 2.0, r.cy() - 45.0);
        ui.text(&clock, Rect::new(x, y, w, 68.0), CLOCK);
        if let Some(h) = half { ui.text(&h, Rect::new(x + w + 4.0, y + 68.0 - 12.0 - 22.0, p, 26.0), PERIOD); }
        date(ui, Rect::new(r.x, y + 68.0, r.w, 26.0), now);
    }
}
fn date(ui: &Ui, r: Rect, now: NaiveDateTime) {
        let (day, month) = (ui.t(DAYS[now.weekday().num_days_from_monday() as usize]), ui.t(MONTHS[now.month0() as usize]));
        let date = if ui.arabic { format!("{day}، {} {month}", now.day()) } else { format!("{day}, {month} {}", now.day()) };
        ui.text(&date, r, DATE.center());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn twelve_and_twenty_four_hours() {
        let at = |h, m| chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap().and_hms_opt(h, m, 0).unwrap();
        assert_eq!(("1:25".into(), Some("AM")), time(at(1, 25), false)); assert_eq!(("01:25".into(), None), time(at(1, 25), true));
        assert_eq!(("12:05".into(), Some("PM")), time(at(12, 5), false)); assert_eq!(("12:05".into(), Some("AM")), time(at(0, 5), false));
        assert_eq!(("00:05".into(), None), time(at(0, 5), true));
    }
}
