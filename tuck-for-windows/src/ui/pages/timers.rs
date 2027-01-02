//! Countdown, pomodoro, stopwatch and alarms, one at a time.
use super::{calendar::{day_words, week_start, DAYS}, prelude::*};
use crate::data::timer::{Alarm, Phase, Run, Stopwatch, EVERY_DAY};
use chrono::{Datelike, Duration as Days, NaiveDateTime, Timelike};
use std::time::Duration;

const TABS: [&str; 4] = ["Timer", "Pomodoro", "Stopwatch", "Alarms"];
const QUICK: [u64; 5] = [5, 10, 15, 25, 45];
const ALARM_H: f32 = 38.0;
const LAP_H: f32 = 24.0;
const FIGURE: Text = Text::new(40.0, TEXT).bold().center();

#[derive(Default)]
pub struct Timers {
    /// None: whatever is running.
    tab: Option<usize>,
    length: String,
    /// The alarm being added or changed.
    editing: Option<Alarm>,
}

// The service's own sums, stood in for while there is no service.
fn left(app: &App, run: Run) -> u64 {
    if app.svc.is_some() { return run.left_ms(app.tick()); }
    match run { Run::Going(end) => end.saturating_sub(app.tick()), Run::Paused(ms) => ms }
}
fn elapsed(app: &App, w: &Stopwatch) -> u64 {
    if app.svc.is_some() { return w.elapsed_ms(app.tick()); }
    w.before_ms + w.since.map_or(0, |s| app.tick().saturating_sub(s))
}
fn next_ring(app: &App, a: &Alarm) -> Option<NaiveDateTime> {
    if app.svc.is_some() { return a.next(app.now()); }
    if !a.on { return None; }
    let now = app.now();
    (0..8).map(|d| now.date() + Days::days(d))
        .filter(|d| a.days == 0 || a.days & (1 << d.weekday().num_days_from_monday()) != 0)
        .filter_map(|d| d.and_hms_opt(a.hour as u32, a.minute as u32, 0))
        .find(|t| *t > now)
}

/// "90" is minutes, "1:30" minutes and seconds, "1:30:00" hours too. Arabic digits count.
fn parse_length(text: &str) -> Option<Duration> {
    let plain: String = text.trim().chars().map(|c| match c { '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8), _ => c }).collect();
    let parts: Vec<u64> = plain.split(':').map(|p| if p.is_empty() || p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit()) { None } else { p.parse().ok() }).collect::<Option<_>>()?;
    let secs = match parts[..] { [m] => m * 60, [m, s] if s < 60 => m * 60 + s, [h, m, s] if m < 60 && s < 60 => h * 3600 + m * 60 + s, _ => return None };
    (secs > 0 && secs < 100 * 3600).then(|| Duration::from_secs(secs))
}

/// "1:30" could be read two ways, so what was understood is said in words.
fn length_words(ui: &Ui, secs: u64) -> String {
    [(secs / 3600, "{} h"), (secs / 60 % 60, "{} min"), (secs % 60, "{} sec")].into_iter().filter(|p| p.0 > 0)
        .map(|(n, words)| ui.t(words).replace("{}", &n.to_string())).collect::<Vec<_>>().join(" ")
}
/// Shown rounded up: 0.4 s left is still 0:01.
fn count(ms: u64) -> String { clock(ms.div_ceil(1000) as f64) }
fn tenths(ms: u64) -> String { format!("{}.{}", clock((ms / 1000) as f64), ms / 100 % 10) }

/// Step a value round a dial of `size`, in steps of `by`, landing on a multiple of it.
fn step(v: u8, up: bool, by: u8, size: u8) -> u8 {
    let n = if up { (v / by + 1) * by } else if v % by != 0 { v / by * by } else { (v + size - by) % size };
    n % size
}

/// The card's row of buttons, in the middle of its foot; gives the one pressed.
fn buttons(ui: &mut Ui, r: Rect, name: &str, all: &[(&str, bool)]) -> Option<usize> {
    let wide: Vec<f32> = all.iter().map(|b| (ui.g.measure(ui.t(b.0), BODY.bold()) + 26.0).ceil().max(60.0)).collect();
    let mut x = r.cx() - (wide.iter().sum::<f32>() + 8.0 * (all.len() as f32 - 1.0)) / 2.0;
    let mut hit = None;
    for (n, (&(words, strong), w)) in all.iter().zip(wide).enumerate() {
        if ui.button(id(name, n), Rect::new(x, r.bottom() - 32.0, w, 32.0), words, strong) { hit = Some(n); }
        x += w + 8.0;
    }
    hit
}

/// The time itself: in the notch it is made of dots, which stand a little lower than letters do.
fn show(ui: &Ui, app: &App, s: &str, r: Rect, color: Color) {
    if app.notch() { ui.dots(s, Rect::new(r.x, r.y + 3.0, r.w, 42.0), color); } else { ui.text(s, r, Text { color, ..FIGURE }); }
}

impl Timers {
    fn tab(&self, app: &App) -> usize {
        self.tab.unwrap_or_else(|| {
            let t = &app.timers;
            if t.countdown.is_some() { 0 } else if t.pomodoro.is_some() { 1 } else if t.stopwatch.since.is_some() { 2 } else { 0 }
        })
    }

    /// The four kinds as quiet words at the top; gives the one picked.
    fn tabs(ui: &mut Ui, r: Rect, chosen: usize) -> Option<usize> {
        let wide: Vec<f32> = TABS.iter().map(|w| (ui.g.measure(ui.t(w), SMALL.bold()) + 20.0).ceil()).collect();
        let mut x = r.cx() - (wide.iter().sum::<f32>() + 4.0 * 3.0) / 2.0;
        let mut new = None;
        for (n, (words, w)) in TABS.iter().zip(wide).enumerate() {
            let c = Rect::new(x, r.y, w, 22.0);
            if ui.click(id("tab", n), c) && n != chosen { new = Some(n); }
            if n == chosen { ui.rect(c, 8.0, TILE); } else if ui.hot(c) { ui.rect(c, 8.0, TILE_HOT); }
            ui.label(words, c, Text { color: if n == chosen { TEXT } else { SOFT }, ..SMALL.bold().center() });
            x += w + 4.0;
        }
        new
    }

    fn timer(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if let Some(c) = &app.timers.countdown {
            let ms = left(app, c.run);
            let paused = c.run.paused();
            ui.text(&c.label, Rect::new(r.x + 20.0, r.y + 36.0, r.w - 40.0, 16.0), SMALL.center());
            show(ui, app, &count(ms), Rect::new(r.x, r.y + 58.0, r.w, 52.0), if paused { SOFT } else { TEXT });
            match buttons(ui, r, "countdown", &[(if paused { "Resume" } else { "Pause" }, true), ("+5 min", false), ("Stop", false)]) {
                Some(0) => { app.ask(|s| s.data.timers.pause_countdown(!paused)); }
                Some(1) => { app.ask(|s| s.data.timers.add(Duration::from_secs(300))); }
                Some(_) => { app.ask(|s| s.data.timers.stop_countdown()); }
                None => {}
            }
            return;
        }
        let other = parse_length(&self.length);
        let typing = !self.length.trim().is_empty();
        // the figure says what will start; under it, the same in words ("1:30" could be read two ways)
        let shown = other.map_or_else(|| "00:00".into(), |d| clock(d.as_secs_f64()));
        show(ui, app, &shown, Rect::new(r.x, r.y + 30.0, r.w, 50.0), if other.is_some() { TEXT } else { SOFT });
        if typing {
            let (words, colour) = match other { Some(d) => (length_words(ui, d.as_secs()), SOFT), None => (ui.t("Type minutes, like 90, or 1:30:00.").into(), WARN) };
            ui.text(&words, Rect::new(r.x, r.y + 82.0, r.w, 16.0), Text { color: colour, ..SMALL.center() });
        }
        let mut start = None;
        let go = ui.t("Start");
        let go_w = (ui.g.measure(go, BODY.bold()) + 26.0).ceil().max(60.0);
        let field = Rect::new(r.cx() - 114.0, r.y + 104.0, if typing { 228.0 - go_w - 8.0 } else { 228.0 }, 32.0);
        let typed = ui.field(id("length", 0), field, &mut self.length, "Minutes, or 1:30:00");
        let pressed = typing && ui.button(id("start", 0), Rect::new(r.cx() + 114.0 - go_w, field.y, go_w, 32.0), "Start", other.is_some());
        if typed || pressed {
            if let Some(d) = parse_length(&self.length) { start = Some(d); self.length.clear(); ui.again(); }
        }
        let w = (r.w - 6.0 * 4.0) / 5.0;
        for (n, m) in QUICK.iter().enumerate() {
            let words = ui.t("{} min").replace("{}", &m.to_string());
            // not the kit's button: its 6 of padding cuts the Arabic words short
            let c = Rect::new(r.x + n as f32 * (w + 6.0), r.bottom() - 32.0, w, 32.0);
            if ui.click(id("quick", n), c) { start = Some(Duration::from_secs(m * 60)); }
            let strong = *m == 25 && !typing;
            ui.rect(c, 8.0, match (strong, ui.hot(c)) { (true, false) => ACCENT, (true, true) => ACCENT_HOT, (false, false) => TILE, (false, true) => TILE_HOT });
            ui.text(&words, c, Text { color: if strong { ON_ACCENT } else { TEXT }, ..BODY.bold().center() });
        }
        if let Some(d) = start { app.ask(|s| s.data.timers.countdown(d, "")); }
    }

    fn pomodoro(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let lengths = app.settings.pomodoro;
        let today = app.now().date();
        let done = if app.timers.counted_on == Some(today) { app.timers.pomodoros } else { 0 };
        let p = app.timers.pomodoro.as_ref();
        let (ms, phase) = match p { Some(p) => (left(app, p.run), p.phase), None => (u64::from(lengths.work) * 60_000, Phase::Work) };
        let colour = if phase == Phase::Work { ACCENT } else { GOOD };
        let name = match phase { Phase::Work => "Focus", Phase::ShortBreak => "Short break", Phase::LongBreak => "Long break" };
        let paused = p.is_some_and(|p| p.run.paused());
        ui.label(name, Rect::new(r.x, r.y + 30.0, r.w, 18.0), Text { color: colour, ..BODY.bold().center() });
        show(ui, app, &count(ms), Rect::new(r.x, r.y + 50.0, r.w, 52.0), if paused { SOFT } else { TEXT });
        if let Some(p) = p {
            let b = Rect::new(r.cx() - 80.0, r.y + 108.0, 160.0, 4.0);
            ui.rect(b, 2.0, LINE);
            let gone = 1.0 - (ms as f32 / p.total_ms.max(1) as f32).clamp(0.0, 1.0);
            if gone > 0.005 { ui.rect(Rect { w: (b.w * gone).max(4.0), ..b }, 2.0, colour); }
        }
        let round = p.map_or(0, |p| p.round.clamp(1, 4));
        let mut words = if round > 0 { ui.t("Round {} of 4").replace("{}", &round.to_string()) } else {
            ui.t("{w} min focus, {s} min break, {l} min long break").replace("{w}", &lengths.work.to_string()).replace("{s}", &lengths.short_break.to_string()).replace("{l}", &lengths.long_break.to_string())
        };
        if done > 0 { words = format!("{words} · {}", ui.t("{} done today").replace("{}", &done.to_string())); }
        ui.text(&words, Rect::new(r.x, r.y + 120.0, r.w, 18.0), SMALL.center());

        if p.is_none() {
            if buttons(ui, r, "pomo-start", &[("Start", true)]).is_some() { app.ask(|s| s.data.timers.pomodoro(lengths)); }
            return;
        }
        match buttons(ui, r, "pomo", &[(if paused { "Resume" } else { "Pause" }, true), ("Skip", false), ("Stop", false)]) {
            Some(0) => { app.ask(|s| s.data.timers.pause_pomodoro(!paused)); }
            Some(1) => { app.ask(|s| s.data.timers.skip_phase()); }
            Some(_) => { app.ask(|s| s.data.timers.stop_pomodoro()); }
            None => {}
        }
    }

    fn stopwatch(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let w = &app.timers.stopwatch;
        let ms = elapsed(app, w);
        let running = w.since.is_some();
        let laps = w.laps.clone();
        // the figure makes room for the laps
        let at = if laps.is_empty() { 58.0 } else { 21.0 };
        show(ui, app, &tenths(ms), Rect::new(r.x, r.y + at, r.w, 50.0), TEXT);
        let what = if running {
            buttons(ui, r, "watch-on", &[("Pause", true), ("Lap", false)])
        } else if ms > 0 {
            buttons(ui, r, "watch-held", &[("Resume", true), ("Reset", false)]).map(|n| n + 2)
        } else {
            buttons(ui, r, "watch-new", &[("Start", true)]).map(|_| 2)
        };
        match what {
            Some(0) => { app.ask(|s| s.data.timers.stopwatch(false)); }
            Some(1) => { app.ask(|s| s.data.timers.lap()); }
            Some(2) => { app.ask(|s| s.data.timers.stopwatch(true)); }
            Some(3) => { app.ask(|s| s.data.timers.reset_stopwatch()); }
            _ => {}
        }
        if laps.is_empty() { return; }
        let list = Rect::new(r.x + 24.0, r.y + 70.0, r.w - 48.0, 3.0 * LAP_H);
        let tall = laps.len() as f32 * LAP_H;
        let bar = if tall > list.h { 8.0 } else { 0.0 };
        ui.scroll(id("laps", 0), list, tall, |ui, top| {
            for (i, n) in (0..laps.len()).rev().enumerate() {
                let c = Rect::new(list.x, top + i as f32 * LAP_H, list.w - bar, LAP_H);
                if c.bottom() < list.y || c.y > list.bottom() { continue; }
                let lap = laps[n].saturating_sub(if n == 0 { 0 } else { laps[n - 1] });
                let name = ui.t("Lap {}").replace("{}", &(n + 1).to_string());
                ui.text(&name, Rect::new(c.x + 8.0, c.y, 90.0, c.h), SMALL);
                ui.text(&tenths(lap), Rect::new(c.cx() - 60.0, c.y, 120.0, c.h), BODY.center());
                ui.text(&tenths(laps[n]), Rect::new(c.right() - 98.0, c.y, 90.0, c.h), SMALL.end());
            }
        });
    }

    fn days_words(ui: &Ui, days: u8, app: &App) -> String {
        match days & EVERY_DAY {
            0 => ui.t("Once").into(),
            EVERY_DAY => ui.t("Every day").into(),
            d => {
                let mut day = week_start(app);
                let mut out = vec![];
                for _ in 0..7 {
                    if d & (1 << day.num_days_from_monday()) != 0 { out.push(ui.t(DAYS[day.num_days_from_monday() as usize])); }
                    day = day.succ();
                }
                out.join(" ")
            }
        }
    }

    fn alarms(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if buttons(ui, r, "alarm-add", &[("Add alarm", true)]).is_some() { self.editing = Some(Alarm::default()); ui.again(); }
        let list = Rect::new(r.x, r.y + 28.0, r.w, 3.0 * ALARM_H);
        if app.timers.alarms.is_empty() { ui.empty(list, "No alarms yet. Add one below."); return; }
        let now = app.now();
        let alarms = &app.timers.alarms;
        let mut flip = None;
        let mut open = None;
        let tall = alarms.len() as f32 * ALARM_H;
        // room for the bar only when there is one
        let bar = if tall > list.h { 8.0 } else { 0.0 };
        ui.scroll(id("alarms", 0), list, tall, |ui, top| {
            for (i, a) in alarms.iter().enumerate() {
                let c = Rect::new(list.x, top + i as f32 * ALARM_H, list.w - bar, ALARM_H);
                if c.bottom() < list.y || c.y > list.bottom() { continue; }
                let key = a.id as usize;
                let switch = Rect::new(c.right() - 46.0, c.y + 4.0, 38.0, 30.0);
                let on_switch = ui.hot(switch);
                if ui.hot(c) && !on_switch { ui.rect(c, 8.0, TILE_HOT); }
                ui.text(&format!("{:02}:{:02}", a.hour, a.minute), Rect::new(c.x + 8.0, c.y, 66.0, c.h), Text::new(20.0, if a.on { TEXT } else { SOFT }).bold());
                let days = Self::days_words(ui, a.days, app);
                let top_line = if a.label.is_empty() { days.clone() } else { a.label.clone() };
                let next = match next_ring(app, a) {
                    // the time stands beside it already; only a snooze rings at another
                    Some(t) if (t.hour(), t.minute()) == (a.hour.into(), a.minute.into()) => day_words(ui, t.date(), now.date()),
                    Some(t) => format!("{} {:02}:{:02}", day_words(ui, t.date(), now.date()), t.hour(), t.minute()),
                    None => ui.t("Off").into(),
                };
                let under = if a.label.is_empty() { next } else { format!("{days} · {next}") };
                let room = c.w - 78.0 - 50.0;
                ui.text(&top_line, Rect::new(c.x + 78.0, c.y + 2.0, room, 18.0), BODY);
                ui.text(&under, Rect::new(c.x + 78.0, c.y + 20.0, room, 16.0), Text { size: 11.0, ..SMALL });
                if on_switch {
                    if ui.toggle(id("alarm-on", key), switch, a.on) { flip = Some(Alarm { on: !a.on, ..a.clone() }); }
                } else {
                    // drawn only: asking it for a click here would take the row's press
                    ui.toggle(id("alarm-on", key), switch, a.on);
                    if ui.click(id("alarm", key), c) { open = Some(a.clone()); }
                }
            }
        });
        if let Some(a) = flip { app.ask(|s| s.data.timers.set_alarm(a)); }
        if let Some(a) = open { self.editing = Some(a); ui.again(); }
    }

    /// Takes the whole card: Cancel is the way back.
    fn edit(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let Some(a) = self.editing.as_mut() else { return };
        for (n, (value, by, size)) in [(&mut a.hour, 1u8, 24u8), (&mut a.minute, 5, 60)].into_iter().enumerate() {
            // hours stay left of minutes in Arabic too: a time is read left to right
            let slot = if ui.arabic { 1 - n } else { n };
            let c = Rect::new(r.cx() - 76.0 + slot as f32 * 88.0, r.y, 64.0, 78.0);
            if ui.icon_button(id("up", n), Rect::new(c.x + 12.0, c.y, 40.0, 16.0), '\u{E70E}', 10.0) { *value = step(*value, true, by, size); ui.again(); }
            if ui.icon_button(id("down", n), Rect::new(c.x + 12.0, c.y + 62.0, 40.0, 16.0), '\u{E70D}', 10.0) { *value = step(*value, false, by, size); ui.again(); }
            if ui.hot(c) {
                let turn = ui.wheel_left();
                if turn != 0.0 { *value = step(*value, turn > 0.0, 1, size); ui.again(); }
            }
            ui.text(&format!("{:02}", value), Rect::new(c.x, c.y + 15.0, c.w, 48.0), FIGURE);
        }
        ui.text(":", Rect::new(r.cx() - 10.0, r.y + 14.0, 20.0, 46.0), Text { color: SOFT, ..FIGURE });
        if matches!(a.days & EVERY_DAY, 0 | EVERY_DAY) {
            let how = Self::days_words(ui, a.days, app);
            ui.text(&how, Rect::new(r.x, r.y + 30.0, r.cx() - 82.0 - r.x, 18.0), SMALL);
        }

        let w = (r.w - 4.0 * 6.0) / 7.0;
        let mut day = week_start(app);
        for n in 0..7 {
            let bit = 1u8 << day.num_days_from_monday();
            let c = Rect::new(r.x + n as f32 * (w + 4.0), r.y + 82.0, w, 26.0);
            if ui.click(id("day", n), c) { a.days ^= bit; ui.again(); }
            let on = a.days & bit != 0;
            ui.rect(c, 8.0, if on { ACCENT } else if ui.hot(c) { TILE_HOT } else { TILE });
            ui.label(DAYS[day.num_days_from_monday() as usize], c.inset(1.0), Text { color: if on { ON_ACCENT } else { TEXT }, size: 11.0, ..SMALL.bold().center() });
            day = day.succ();
        }
        let entered = ui.field(id("alarm-label", 0), Rect::new(r.x, r.y + 114.0, r.w, 28.0), &mut a.label, "Label");

        let all: &[(&str, bool)] = if a.id == 0 { &[("Save", true), ("Cancel", false)] } else { &[("Save", true), ("Cancel", false), ("Remove", false)] };
        let pressed = buttons(ui, r, "alarm-edit", all).or(entered.then_some(0));
        let Some(what) = pressed else { return };
        if let Some(mut a) = self.editing.take() {
            match what {
                0 => { a.on = true; a.label = a.label.trim().into(); app.ask(|s| s.data.timers.set_alarm(a)); }
                2 => { app.ask(|s| s.data.timers.remove_alarm(a.id)); }
                _ => {}
            }
        }
        ui.again();
    }
}

impl Page for Timers {
    fn height(&self, _app: &App) -> f32 { CARD }
    fn notch_height(&self, app: &App) -> f32 {
        match self.tab(app) { 0 => if app.timers.countdown.is_some() { 152.0 } else { 178.0 }, 1 => 178.0, 2 if app.timers.stopwatch.laps.is_empty() => 148.0, _ => CARD }
    }

    fn beat(&self, app: &App) -> Option<f64> {
        let t = &app.timers;
        // wake just as the shown second changes
        // (nothing left: the service is about to say so, and there is nothing to wake for)
        let second = |run: Run| { let ms = left(app, run); (!run.paused() && ms > 0).then(|| ((ms - 1) % 1000 + 1) as f64 / 1000.0) };
        match self.tab(app) {
            0 => t.countdown.as_ref().and_then(|c| second(c.run)),
            1 => t.pomodoro.as_ref().and_then(|p| second(p.run)),
            2 => t.stopwatch.since.map(|_| 0.1),
            _ => (self.editing.is_none() && t.alarms.iter().any(|a| a.on)).then(|| f64::from(60 - app.now().second().min(59))),
        }
    }

    fn shown(&mut self, _app: &mut App) { self.tab = None; self.editing = None; }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if self.editing.is_some() { return self.edit(ui, r, app); }
        let tab = self.tab(app);
        if let Some(n) = Self::tabs(ui, r, tab) { self.tab = Some(n); ui.again(); return; }
        // what is running picked the tab; it must not move under the pointer when that stops
        self.tab = Some(tab);
        match tab { 0 => self.timer(ui, r, app), 1 => self.pomodoro(ui, r, app), 2 => self.stopwatch(ui, r, app), _ => self.alarms(ui, r, app) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn typed_lengths() {
        let s = |t| parse_length(t).map(|d| d.as_secs());
        assert_eq!((s("90"), s(" 1:30 "), s("1:30:00"), s("٩٠")), (Some(5400), Some(90), Some(5400), Some(5400)));
        for bad in ["", "0", "0:00", "abc", "1:", ":30", "1:75", "1:2:3:4", "-5", "+5", "99999", "9999:00:00"] { assert_eq!(s(bad), None, "{bad}"); }
    }
    #[test] fn dials_wrap() {
        assert_eq!((step(23, true, 1, 24), step(0, false, 1, 24), step(58, true, 5, 60), step(0, false, 5, 60), step(32, false, 5, 60), step(32, true, 5, 60)), (0, 23, 0, 55, 30, 35));
    }
    #[test] fn shown_time() { assert_eq!((count(400), count(1_494_000), tenths(61_250)), ("0:01".into(), "24:54".into(), "1:01.2".into())); }
}
