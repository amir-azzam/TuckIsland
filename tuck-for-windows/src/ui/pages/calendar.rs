//! A month on one side, what is coming on the other, and a field for reminders.
use super::prelude::*;
use crate::data::{calendar::{self, Day, Event, Problem}, remind, timer::Reminder};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike, Weekday};

pub(super) const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Tuck Island's month card: a 24 header, the weekday names, six weeks of 28x20.
const HEAD: f32 = 24.0;
const WEEK_H: f32 = 24.0;
const EVENT_H: f32 = 28.0;

#[derive(Default)]
pub struct Calendar {
    /// Months from this one.
    away: i32,
    /// The day whose list is open.
    picked: Option<NaiveDate>,
    /// The list of what comes next is open.
    next: bool,
    words: String,
}

/// The day Windows starts the week on.
pub(super) fn week_start(app: &App) -> Weekday { if app.svc.is_some() { calendar::first_weekday() } else { Weekday::Sun } }

fn month_of(today: NaiveDate, away: i32) -> (i32, u32) {
    let m = today.year() * 12 + today.month0() as i32 + away;
    (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
}

fn grid(app: &App, year: i32, month: u32, first: Weekday) -> [[Day; 7]; 6] {
    if app.svc.is_some() { return calendar::month_grid(year, month, first); }
    let one = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default();
    let back = (one.weekday().num_days_from_monday() + 7 - first.num_days_from_monday()) % 7;
    let start = one - Duration::days(back as i64);
    std::array::from_fn(|w| std::array::from_fn(|d| { let date = start + Duration::days((w * 7 + d) as i64); Day { date, in_month: date.month() == month } }))
}

fn last_day(e: &Event) -> NaiveDate {
    match e.end { Some(end) if end > e.start => (end - Duration::seconds(1)).date(), _ => e.start.date() }
}
fn on_day(app: &App, day: NaiveDate) -> Vec<&Event> {
    if app.svc.is_some() { return app.calendar.on(day).collect(); }
    app.calendar.events.iter().filter(|e| e.start.date() <= day && day <= last_day(e)).collect()
}
fn coming(app: &App, now: NaiveDateTime) -> Vec<&Event> {
    if app.svc.is_some() { return app.calendar.upcoming(now).take(20).collect(); }
    app.calendar.events.iter().filter(|e| if e.all_day { last_day(e) >= now.date() } else { e.end.unwrap_or(e.start) >= now }).take(20).collect()
}

/// "Today", "Tomorrow" or "Wed 6 January".
pub(super) fn day_words(ui: &Ui, day: NaiveDate, today: NaiveDate) -> String {
    match (day - today).num_days() {
        0 => ui.t("Today").into(),
        1 => ui.t("Tomorrow").into(),
        _ => format!("{} {} {}", ui.t(DAYS[day.weekday().num_days_from_monday() as usize]), day.day(), ui.t(MONTHS[day.month0() as usize])),
    }
}
fn clock_words(at: NaiveDateTime) -> String { format!("{}:{:02}", at.hour(), at.minute()) }

fn problem_words(p: Problem) -> &'static str {
    match p {
        Problem::BadLink => "the link is not a web address",
        Problem::Offline => "offline, showing the last read",
        Problem::Refused => "the link was refused",
        Problem::NotACalendar => "the link is not a calendar",
    }
}

impl Calendar {
    fn understood(&self, app: &App) -> Option<remind::When> { if app.svc.is_some() { remind::parse(&self.words, app.now()) } else { None } }
}

enum Act { Join(String), Remove(u64) }
enum Row<'a> { Event(&'a Event), Reminder(&'a Reminder) }

/// The kit's button trims its label by 6 all round, which cuts the tails of letters in one this low.
fn small(ui: &mut Ui, i: Id, r: Rect, english: &str, strong: bool) -> bool {
    let hit = ui.click(i, r);
    let hot = ui.hot(r);
    ui.rect(r, 8.0, match (strong, hot) { (true, false) => ACCENT, (true, true) => ACCENT_HOT, (false, false) => TILE, (false, true) => TILE_HOT });
    ui.label(english, r, Text { color: if strong { ON_ACCENT } else { TEXT }, ..BODY.bold().center() });
    hit
}
fn small_w(ui: &Ui, words: &str) -> f32 { (ui.g.measure(ui.t(words), BODY.bold()) + 20.0).ceil() }

impl Page for Calendar {
    fn height(&self, _app: &App) -> f32 { CARD }

    /// Events end, and "today" turns over.
    fn beat(&self, app: &App) -> Option<f64> { Some(f64::from(60 - app.now().second().min(59))) }

    fn shown(&mut self, _app: &mut App) { self.away = 0; self.picked = None; self.next = false; }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if self.next || self.picked.is_some() { self.list(ui, r, app) } else { self.month(ui, r, app) }
    }
}

impl Calendar {
    fn month(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let today = app.now().date();
        let first = week_start(app);
        let (year, month) = month_of(today, self.away);
        let (back, on) = if ui.arabic { ('\u{E76C}', '\u{E76B}') } else { ('\u{E76B}', '\u{E76C}') };
        let next_w = small_w(ui, "Next");
        let today_w = small_w(ui, "Today");
        // the two words at the end leave the name what is left
        let name_w = (r.w - 48.0 - next_w - if self.away != 0 { today_w + 4.0 } else { 0.0 } - 8.0).min(144.0);
        if ui.icon_button(id("month", 0), Rect::new(r.x, r.y, 24.0, HEAD), back, 11.0) { self.away -= 1; ui.again(); }
        let name = format!("{} {}", ui.t(MONTHS[month as usize - 1]), year);
        ui.text(&name, Rect::new(r.x + 24.0, r.y, name_w, HEAD), Text::new(14.0, TEXT).bold().center());
        if ui.icon_button(id("month", 1), Rect::new(r.x + 24.0 + name_w, r.y, 24.0, HEAD), on, 11.0) { self.away += 1; ui.again(); }
        let next = Rect::new(r.right() - next_w, r.y, next_w, HEAD);
        if small(ui, id("next", 0), next, "Next", false) { self.next = true; ui.again(); }
        // a calendar that cannot be read says why in the list
        if !app.calendar.problems.is_empty() { ui.circle(Rect::new(next.right() - 5.0, next.y - 1.0, 6.0, 6.0), WARN); }
        if self.away != 0 && small(ui, id("today", 0), Rect::new(next.x - today_w - 4.0, r.y, today_w, HEAD), "Today", false) { self.away = 0; ui.again(); }

        let col = r.w / 7.0;
        let mut day = first;
        for c in 0..7 {
            ui.label(DAYS[day.num_days_from_monday() as usize], Rect::new(r.x + col * c as f32, r.y + HEAD + 6.0, col, 17.0), Text { size: 11.5, ..SMALL.center() });
            day = day.succ();
        }
        for (w, week) in grid(app, year, month, first).iter().enumerate() {
            for (c, d) in week.iter().enumerate() {
                let cell = Rect::new(r.x + col * c as f32, r.y + 54.0 + WEEK_H * w as f32, col, WEEK_H);
                let pill = Rect::new(cell.cx() - 14.0, cell.y + (WEEK_H - 20.0) / 2.0, 28.0, 20.0);
                let is_today = d.date == today;
                if ui.click(id("day", w * 7 + c), cell) {
                    self.picked = Some(d.date);
                    if !d.in_month { self.away += if d.date < NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default() { -1 } else { 1 }; }
                    ui.again();
                }
                if is_today { ui.rect(pill, 10.0, ACCENT); } else if ui.hot(cell) { ui.rect(pill, 10.0, TILE_HOT); }
                let ink = if is_today { ON_ACCENT } else if d.in_month { TEXT } else { FAINT };
                ui.text(&d.date.day().to_string(), pill, Text { color: ink, weight: if is_today { 600 } else { 400 }, ..BODY.center() });
                let marked = !on_day(app, d.date).is_empty() || app.timers.reminders.iter().any(|x| x.at.date() == d.date);
                if marked { ui.circle(Rect::new(pill.cx() - 1.5, pill.bottom() - 4.0, 3.0, 3.0), if is_today { ON_ACCENT } else { ACCENT }); }
            }
        }
    }

    /// One day, or what comes next; the reminder field stands at the foot of both.
    fn list(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let now = app.now();
        let today = now.date();
        let typing = !self.words.trim().is_empty();

        let back = if ui.arabic { '\u{E76C}' } else { '\u{E76B}' };
        if ui.icon_button(id("back", 0), Rect::new(r.x, r.y, 24.0, HEAD), back, 11.0) { self.next = false; self.picked = None; ui.again(); return; }
        let head = match self.picked { Some(d) => format!("{} {}", d.day(), ui.t(MONTHS[d.month0() as usize])), None => ui.t("Next").into() };
        ui.text(&head, Rect::new(r.x + 30.0, r.y, r.w - 30.0, HEAD), TITLE);

        let mut rows: Vec<Row> = match self.picked {
            Some(d) => on_day(app, d).into_iter().map(Row::Event).chain(app.timers.reminders.iter().filter(|x| x.at.date() == d).map(Row::Reminder)).collect(),
            None => coming(app, now).into_iter().map(Row::Event).chain(app.timers.reminders.iter().map(Row::Reminder)).collect(),
        };
        rows.sort_by_key(|x| match x { Row::Event(e) => e.start, Row::Reminder(m) => m.at });

        let mut top = r.y + HEAD + 4.0;
        // the foot: the field, and over it what it understood
        let field = Rect::new(r.x, r.bottom() - 32.0, r.w, 32.0);
        let mut bottom = field.y - if typing { 24.0 } else { 4.0 };
        if let Some((name, p)) = app.calendar.problems.first() {
            let more = app.calendar.problems.len() - 1;
            let words = format!("{name}: {}{}", ui.t(problem_words(*p)), if more > 0 { format!(" (+{more})") } else { String::new() });
            ui.text(&words, Rect::new(r.x + 8.0, top, r.w - 16.0, 18.0), Text { color: WARN, ..SMALL });
            top += 20.0;
        }
        // whole rows only, so none is cut before the list is moved
        bottom = top + ((bottom - top) / EVENT_H).floor().max(1.0) * EVENT_H;
        let list = Rect::new(r.x, top, r.w, bottom - top);
        let linked = app.settings.calendars.iter().any(|c| c.on);
        let mut act = None;
        if rows.is_empty() {
            let words = if self.picked.is_some() { "Nothing on this day." } else if linked { "Nothing coming up." } else { "Add a calendar link in Settings to see your events." };
            ui.label(words, Rect::new(list.x + 8.0, list.y + 6.0, list.w - 16.0, 36.0), Text { color: SOFT, ..BODY.lines(2) });
            let w = small_w(ui, "Settings");
            if !linked && self.picked.is_none() && !typing && small(ui, id("settings", 0), Rect::new(list.x + 8.0, list.y + 48.0, w, 24.0), "Settings", false) { app.want(Want::Settings); }
        } else {
            // the day is said only where the list runs over several
            let whens: Vec<String> = rows.iter().map(|row| {
                let (at, all_day) = match row { Row::Event(e) => (e.start.date().max(today.min(last_day(e))).and_time(e.start.time()), e.all_day), Row::Reminder(m) => (m.at, false) };
                let time = if all_day { ui.t("All day").to_string() } else { clock_words(at) };
                if self.picked.is_some() { return time; }
                let day = match (at.date() - today).num_days() {
                    2..=6 => ui.t(DAYS[at.weekday().num_days_from_monday() as usize]).to_string(),
                    0 | 1 => day_words(ui, at.date(), today),
                    _ => format!("{} {}", at.day(), ui.t(MONTHS[at.month0() as usize])),
                };
                format!("{day} {time}")
            }).collect();
            let col = whens.iter().map(|w| ui.g.measure(w, SMALL)).fold(0.0, f32::max).ceil().min(120.0);
            let tall = rows.len() as f32 * EVENT_H;
            let bar = if tall > list.h { 8.0 } else { 0.0 };
            ui.scroll(id("agenda", 0), list, tall, |ui, top| {
                for (i, (row, when)) in rows.iter().zip(&whens).enumerate() {
                    let c = Rect::new(list.x, top + i as f32 * EVENT_H, list.w - bar, EVENT_H);
                    if c.bottom() < list.y || c.y > list.bottom() { continue; }
                    let tx = c.x + 8.0 + col + 10.0;
                    let due = matches!(row, Row::Reminder(m) if m.rang || m.at < now);
                    ui.text(when, Rect::new(c.x + 8.0, c.y, col + 2.0, c.h), Text { color: if due { WARN } else { SOFT }, ..SMALL });
                    match row {
                        Row::Event(e) => {
                            let join = e.link.as_ref().filter(|l| !l.is_empty());
                            let w = join.map_or(0.0, |_| small_w(ui, "Join"));
                            let title = if e.location.is_empty() || join.is_some() { e.title.clone() } else { format!("{} · {}", e.title, e.location) };
                            ui.text(&title, Rect::new(tx, c.y, c.right() - tx - w - 8.0, c.h), BODY);
                            if let Some(link) = join {
                                if small(ui, id("join", id(link, e.start.and_utc().timestamp() as usize) as usize), Rect::new(c.right() - w, c.y + 2.0, w, 24.0), "Join", true) { act = Some(Act::Join(link.clone())); }
                            }
                        }
                        Row::Reminder(m) => {
                            let bin = Rect::new(c.right() - 24.0, c.y + 2.0, 24.0, 24.0);
                            let hot = ui.hot(bin);
                            if hot { ui.rect(bin, 8.0, TILE_HOT); }
                            ui.text(&m.text, Rect::new(tx, c.y, bin.x - tx - 6.0, c.h), BODY);
                            ui.icon('\u{E74D}', bin, 12.0, if hot { BAD } else { SOFT });
                            ui.tip(id("reminder", m.id as usize), bin, "Remove");
                            if ui.click(id("reminder", m.id as usize), bin) { act = Some(Act::Remove(m.id)); }
                        }
                    }
                }
            });
        }
        match act {
            Some(Act::Join(l)) => { app.ask(|s| s.data.apps.open_web(&l)); app.want(Want::Fold); }
            Some(Act::Remove(i)) => { app.ask(|s| s.data.timers.remove_reminder(i)); }
            None => {}
        }

        let typed = ui.field(id("remind", 0), field, &mut self.words, "Remind me...");
        if self.words.trim().is_empty() { return; }
        let when = self.understood(app);
        let (words, colour) = match &when {
            Some(w) if w.past => (ui.t("That time has passed.").to_string(), WARN),
            Some(w) => {
                let text = if w.text.trim().is_empty() { ui.t("Reminder") } else { w.text.trim() };
                (format!("{} · {} · {text}", day_words(ui, w.at.date(), today), clock_words(w.at)), ACCENT)
            }
            None => (ui.t("Add a time, like \"in 20 min\" or \"tomorrow 9:00\".").to_string(), SOFT),
        };
        ui.text(&words, Rect::new(r.x + 8.0, field.y - 22.0, r.w - 16.0, 18.0), Text { color: colour, ..SMALL });
        if let (true, Some(w)) = (typed, when.filter(|w| !w.past)) {
            let text = if w.text.trim().is_empty() { ui.t("Reminder").to_string() } else { w.text.trim().to_string() };
            app.ask(|s| s.data.timers.remind(&text, w.at));
            self.words.clear();
            ui.again();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u32, day: u32) -> NaiveDate { NaiveDate::from_ymd_opt(y, m, day).unwrap() }

    #[test] fn months_wrap_the_year() {
        let t = d(2026, 12, 30);
        assert_eq!((month_of(t, 0), month_of(t, 1), month_of(t, -12)), ((2026, 12), (2027, 1), (2025, 12)));
    }
    #[test] fn fallback_grid_starts_on_the_first_weekday() {
        let app = App::new(Default::default(), false);
        for first in [Weekday::Sat, Weekday::Sun, Weekday::Mon] {
            let g = grid(&app, 2026, 12, first);
            assert!(g.iter().all(|w| w[0].date.weekday() == first));
            assert_eq!(g.iter().flatten().filter(|x| x.in_month).count(), 31);
        }
    }
    #[test] fn an_end_at_midnight_is_not_the_next_day() {
        let e = Event { title: String::new(), start: d(2026, 12, 30).and_hms_opt(0, 0, 0).unwrap(), end: Some(d(2026, 12, 31).and_hms_opt(0, 0, 0).unwrap()), all_day: true, location: String::new(), link: None, calendar: String::new() };
        assert_eq!(last_day(&e), d(2026, 12, 30));
    }
}
