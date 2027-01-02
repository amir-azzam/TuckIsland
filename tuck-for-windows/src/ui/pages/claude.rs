//! Claude Code permission requests. One at a time, with exactly what will run, and buttons that wait a moment so
//! nobody allows something by accident.
use super::prelude::*;
use crate::data::{self, claude::{Connected, Decision, Request}};
use std::{collections::HashMap, time::{Duration, Instant}};

const ARM: Duration = Duration::from_millis(600);
const LINE_H: f32 = 17.0;
const PAD: f32 = 10.0;
const HEAD: f32 = 30.0;
const FOOT: f32 = 32.0;
/// Over the buttons.
const ABOVE: f32 = 8.0;
/// Measuring text is what costs: no more rows than this in one frame, and this much ahead of what is on screen.
const ROWS: usize = 60;
const AHEAD: f32 = 10.0 * LINE_H;

#[derive(Default)]
pub struct Claude {
    /// The request on screen and since when.
    seen: Option<(u64, Instant)>,
    wanted: Option<u64>,
    /// One for each open request.
    cards: HashMap<u64, Card>,
    tall: f32,
    connected: Option<Connected>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { /** what will run: to be read before "Allow" */ What, Code, Label, Words, Gap }
struct Row { kind: Kind, text: String, /** this many rows with nothing in them, one after another */ empty: usize }
impl Row {
    /// A long run of empty rows would push the rest out of sight: it is told in one.
    fn folded(&self) -> bool { self.empty > 2 }
    fn height(&self) -> f32 { if self.kind == Kind::Gap { LINE_H / 2.0 } else if self.folded() { LINE_H } else { LINE_H * self.empty.max(1) as f32 } }
}
/// A request, laid out from the top as far as somebody has scrolled.
struct Card {
    arabic: bool,
    parts: Vec<(Kind, String)>,
    /// How far it got: the part, the byte in it, and whether a line begins there.
    part: usize, at: usize, fresh: bool,
    rows: Vec<Row>, height: f32,
    /// How far it was scrolled in the last frame.
    scrolled: f32,
    /// Since when the end of `what` has been seen.
    read: Option<Instant>,
}
impl Card {
    fn new(arabic: bool, parts: Vec<(Kind, String)>) -> Self { Self { arabic, parts, part: 0, at: 0, fresh: true, rows: vec![], height: 0.0, scrolled: 0.0, read: None } }
    fn whole(&self) -> bool { self.part >= self.parts.len() }
    /// Lays out until it is `to` tall, or `most` rows were measured.
    fn grow(&mut self, to: f32, most: usize, width: f32, measure: impl Fn(&str, Kind) -> f32) {
        let mut measured = 0;
        while self.height < to && measured < most && let Some((kind, text)) = self.parts.get(self.part) {
            let kind = *kind;
            let (len, line_ends) = row(&text[self.at..], width, |s| measure(s, kind));
            let piece = &text[self.at..self.at + len];
            let empty = kind != Kind::Gap && piece.chars().all(char::is_whitespace);
            measured += usize::from(!piece.is_empty());
            let before = self.rows.last().map_or(0.0, Row::height);
            match self.rows.last_mut().filter(|r| empty && r.empty > 0 && r.kind == kind) {
                Some(r) => { r.empty += 1; self.height += r.height() - before; }
                None => { let r = Row { kind, text: piece.to_string(), empty: usize::from(empty) }; self.height += r.height(); self.rows.push(r); }
            }
            self.at += len + usize::from(line_ends);
            self.fresh = line_ends;
            if self.at >= text.len() && !self.fresh { self.part += 1; self.at = 0; self.fresh = true; }
        }
    }
    /// How far down `what` ends; None: not laid out that far.
    fn what_ends(&self) -> Option<f32> {
        if self.parts.get(self.part).is_some_and(|p| p.0 == Kind::What) { return None; }
        let last = self.rows.iter().rposition(|r| r.kind == Kind::What)?;
        Some(self.rows[..=last].iter().map(Row::height).sum())
    }
}

impl Claude {
    /// True once `id` has been in this place long enough. Otherwise how long is left.
    fn ready(&mut self, id: u64, now: Instant) -> Result<(), Duration> {
        let since = match self.seen { Some((i, t)) if i == id => t, _ => { self.seen = Some((id, now)); now } };
        match ARM.checked_sub(now.saturating_duration_since(since)) { Some(d) if !d.is_zero() => Err(d), _ => Ok(()) }
    }
}

/// Characters that hide or reorder what is written are shown by their number.
fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push(c),
            '\t' => out.push_str("    "),
            c if c.is_control() || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}') => out.push_str(&format!("<U+{:04X}>", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The next row of `rest`, no wider than `width`, cut at a space when there is one: its bytes, and whether the line
/// ends with it (its line feed is not counted). Nothing is lost: the rows of a line join back into it.
fn row(rest: &str, width: f32, measure: impl Fn(&str) -> f32) -> (usize, bool) {
    // byte offsets after each character, as far as a row could ever reach
    let ends: Vec<usize> = rest.char_indices().take(400).take_while(|(_, c)| *c != '\n').map(|(i, c)| i + c.len_utf8()).collect();
    let far = ends.last().copied().unwrap_or(0);
    let feed = |at: usize| rest[at..].starts_with('\n');
    if far == 0 || (far == rest.len() || feed(far)) && measure(&rest[..far]) <= width { return (far, feed(far)); }
    let (mut fit, mut over) = (0, ends.len() + 1);
    while over - fit > 1 {
        let mid = (fit + over) / 2;
        if measure(&rest[..ends[mid - 1]]) <= width { fit = mid; } else { over = mid; }
    }
    let mut cut = ends[fit.max(1) - 1];
    if cut < rest.len() && !feed(cut) && let Some(s) = rest[..cut].rfind(' ').filter(|&s| s > cut / 3) { cut = s + 1; }
    (cut, feed(cut))
}

fn parts(ui: &Ui, q: &Request) -> Vec<(Kind, String)> {
    let mut parts = vec![];
    let mut add = |kind: Kind, text: &str| parts.push((kind, visible(text)));
    // the header may have no room for a long name
    if q.tool.chars().count() > 24 { add(Kind::Code, &q.tool); add(Kind::Gap, ""); }
    add(Kind::What, &q.what);
    let more = [(Kind::Words, "What Claude says it is for", &q.description), (Kind::Code, "Everything the tool is given", &q.input), (Kind::Code, "Folder", &q.folder)];
    for (kind, title, text) in more.into_iter().filter(|m| !m.2.trim().is_empty()) {
        add(Kind::Gap, "");
        add(Kind::Label, ui.t(title));
        add(kind, text);
    }
    parts
}

/// Left to right whatever the language, so a command reads as it will run.
fn code_at(ui: &Ui, s: &str, r: Rect, t: Text) {
    if ui.arabic { ui.text(&format!("\u{202A}{s}\u{202C}"), r, t); } else { ui.text(s, r, t); }
}
/// The same, starting at the left edge.
fn code(ui: &Ui, s: &str, r: Rect, t: Text) { code_at(ui, s, r, if ui.arabic { t.end() } else { t }); }

impl Claude {
    fn none(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let on = app.settings.claude_code;
        let words = match self.connected {
            Some(Connected::Yes) if on => "Claude Code is connected. Its permission requests will show here.",
            Some(Connected::Elsewhere) => "Claude Code is connected to another copy of Tuck. Connect it again in Settings.",
            Some(Connected::Yes) => "Claude Code is connected but turned off. Turn it on in Settings.",
            _ => "Claude Code is not connected. Connect it in Settings and its requests will show here.",
        };
        ui.label(words, Rect::new(r.x + 16.0, r.y + 46.0, r.w - 32.0, 54.0), Text { color: SOFT, ..BODY.center().lines(3) });
        if ui.button(id("claude settings", 0), Rect::new(r.cx() - 60.0, r.y + 108.0, 120.0, 32.0), "Settings", false) { app.want(Want::Settings); }
    }

    fn request(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let at = app.claude.iter().position(|q| Some(q.id) == self.wanted).unwrap_or(0);
        let count = app.claude.len();
        self.cards.retain(|i, _| app.claude.iter().any(|q| q.id == *i));
        let q = &app.claude[at];
        let (rid, cut) = (q.id, q.cut);
        self.wanted = Some(rid);
        let ready = self.ready(rid, Instant::now());
        if let Err(left) = ready { ui.wake_in(left); }

        let pager = if count > 1 { 110.0 } else { 0.0 };
        let name = if q.project.is_empty() { ui.t("Claude Code") } else { &q.project };
        let room = r.w - pager;
        let w = ui.g.measure(name, TITLE).min(room * 0.6) + 2.0;
        ui.text(name, Rect::new(r.x, r.y, w, 22.0), TITLE);
        ui.text(&visible(&q.tool), Rect::new(r.x + w + 8.0, r.y, room - w - 12.0, 22.0), Text { color: ACCENT, ..BODY });
        if count > 1 {
            let (back, on) = if ui.arabic { ('\u{E76C}', '\u{E76B}') } else { ('\u{E76B}', '\u{E76C}') };
            let x = r.right() - pager;
            let mut to = None;
            if ui.icon_button(id("claude back", 0), Rect::new(x, r.y, 28.0, 24.0), back, 11.0) { to = Some((at + count - 1) % count); }
            code_at(ui, &format!("{} / {count}", at + 1), Rect::new(x + 28.0, r.y, 54.0, 22.0), SMALL.center());
            if ui.icon_button(id("claude on", 0), Rect::new(x + 82.0, r.y, 28.0, 24.0), on, 11.0) { to = Some((at + 1) % count); }
            if let Some(n) = to { self.wanted = Some(app.claude[n].id); ui.again(); }
        }

        let width = r.w - 2.0 * PAD;
        if self.cards.get(&rid).is_none_or(|c| c.arabic != ui.arabic) {
            // in the other language only the words around it change
            let read = self.cards.get(&rid).and_then(|c| c.read);
            self.cards.insert(rid, Card { read, ..Card::new(ui.arabic, parts(ui, q)) });
        }
        let card = self.cards.get_mut(&rid).unwrap();
        let warning = if cut { 40.0 } else { 0.0 };
        let fixed = HEAD + warning + ABOVE + FOOT;
        let most = MAX_HEIGHT - fixed;
        let wanted = card.scrolled + most + AHEAD;
        card.grow(wanted, ROWS, width - 8.0, |s, kind| ui.g.measure(s, if kind == Kind::Label { SMALL } else { BODY }));
        let part_way = !card.whole();
        if part_way && card.height < wanted { ui.again(); }
        let content = card.height + 2.0 * PAD;
        // while it is part way there is more below, even if what is laid out would fit
        let over = part_way || content > most;
        let hint = if over { 20.0 } else { 0.0 };
        // a short one fills the card, so that the buttons stand at its foot
        let boxed = if part_way { most - hint } else { content.max(CARD - fixed - hint).min(most - hint) };
        let tall = fixed + hint + boxed;
        if (tall - self.tall).abs() > 0.5 { self.tall = tall; ui.again(); }

        let area = Rect::new(r.x, r.y + HEAD, r.w, boxed);
        ui.rect(area, 12.0, TILE);
        let mut scrolled = 0.0;
        let rows = &card.rows;
        ui.scroll(id("claude what", rid as usize), area, content, |ui, top| {
            scrolled = area.y - top;
            let mut y = top + PAD;
            for row in rows {
                let line = Rect::new(r.x + PAD, y, width, LINE_H);
                y += row.height();
                if y < area.y { continue; }
                if line.y > area.bottom() { break; }
                let s = row.text.as_str();
                if row.folded() { ui.text(&ui.t("({} empty lines)").replace("{}", &row.empty.to_string()), line, SMALL); continue; }
                match row.kind {
                    Kind::Gap => {}
                    Kind::Label => ui.text(s, line, SMALL),
                    // an English sentence keeps its full stop at its end
                    Kind::Words if ui.arabic && !s.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) => ui.text(&format!("\u{202A}{s}\u{202C}"), line, BODY),
                    Kind::Words => ui.text(s, line, BODY),
                    _ => code(ui, s, line, BODY),
                }
            }
        });
        // the wheel moved it past what is laid out: go on in the next frame
        if part_way && scrolled != card.scrolled { ui.again(); }
        card.scrolled = scrolled;
        if card.read.is_none() && card.what_ends().is_some_and(|end| PAD + end - scrolled <= boxed + 0.5) { card.read = Some(Instant::now()); }
        // "Allow" comes alive under the hand of somebody who scrolls: it waits as well
        let may_allow = card.read.map(|t| ARM.saturating_sub(t.elapsed()));
        if let Some(left) = may_allow.filter(|l| !l.is_zero()) { ui.wake_in(left); }
        let unread = !cut && may_allow.is_none();
        let mut y = area.bottom();
        if over {
            let (say, color) = if unread { ("To allow it, scroll to the end of what will run.", WARN) } else { ("Scroll to read all of it.", SMALL.color) };
            ui.label(say, Rect::new(r.x, y + 4.0, r.w, 16.0), Text { color, ..SMALL.center() });
            y += hint;
        }
        if cut { ui.label("This is too long to show in full, so it cannot be allowed here.", Rect::new(r.x, y + 6.0, r.w, 36.0), Text { color: WARN, ..SMALL.lines(2) }); y += warning; }

        let answers: &[(&str, Decision)] = if cut { &[("Deny", Decision::Deny), ("In terminal", Decision::Terminal)] } else { &[("Allow", Decision::Allow), ("Deny", Decision::Deny), ("In terminal", Decision::Terminal)] };
        let each = (r.w - 8.0 * (answers.len() - 1) as f32) / answers.len() as f32;
        let mut answer = None;
        for (n, &(label, d)) in answers.iter().enumerate() {
            let b = Rect::new(r.x + (each + 8.0) * n as f32, y + ABOVE, each, FOOT);
            // until all of it was seen "Allow" keeps its place, so that nothing moves under the mouse, but does nothing
            if ready.is_err() || d == Decision::Allow && may_allow != Some(Duration::ZERO) {
                ui.rect(b, 8.0, TILE);
                ui.label(label, b.inset(6.0), Text { color: SOFT.mix(BLACK, 0.45), ..BODY.bold().center() });
            } else if ui.button(id(label, rid as usize), b, label, false) {
                // the request is part of the name: a press begun on another one answers nothing
                answer = Some(d);
            }
        }
        if let Some(d) = answer {
            app.ask(|s| s.data.claude.answer(rid, d));
            app.claude.retain(|q| q.id != rid);
            self.wanted = None;
            ui.again();
        }
    }
}

impl Page for Claude {
    fn height(&self, app: &App) -> f32 {
        if app.claude.is_empty() { CARD } else if self.tall > 0.0 { self.tall } else { CARD }
    }
    fn shown(&mut self, app: &mut App) {
        // the wait starts again each time the page comes up
        self.seen = None;
        self.connected = app.ask(|_| Some(data::claude::connected(&data::claude::settings_path()?, &std::env::current_exe().ok()?))).flatten();
    }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.claude.is_empty() { self.seen = None; self.wanted = None; self.none(ui, r, app); } else { self.request(ui, r, app); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn answers_wait_after_a_request_appears_or_changes() {
        let (mut c, t) = (Claude::default(), Instant::now());
        assert!(c.ready(1, t).is_err());
        assert!(c.ready(1, t + Duration::from_millis(599)).is_err());
        assert!(c.ready(1, t + ARM).is_ok());
        assert!(c.ready(2, t + ARM).is_err());
        assert!(c.ready(1, t + ARM * 3).is_err());
    }
    #[test] fn hidden_characters_show() {
        assert_eq!(visible("a\u{202e}b\rc\td\ne\u{200b}"), "a<U+202E>b<U+000D>c    d\ne<U+200B>");
        assert_eq!(visible("كلم المطبعة"), "كلم المطبعة");
    }
    fn wide(s: &str) -> f32 { s.chars().count() as f32 }
    fn wrap(text: &str, w: f32) -> Vec<String> {
        let (mut out, mut at) = (vec![], 0);
        loop {
            let (len, ends) = row(&text[at..], w, wide);
            out.push(text[at..at + len].to_string());
            at += len + usize::from(ends);
            if at >= text.len() && !ends { return out; }
        }
    }
    #[test] fn wrapping_loses_nothing() {
        for text in ["", "one two three four", "x".repeat(1000).as_str(), "  lead and  double  spaces   ", "é漢🙂 é漢🙂 é漢🙂"] {
            for w in [0.0, 1.0, 7.0, 500.0] {
                let l = wrap(text, w);
                assert_eq!(l.concat(), text);
                assert!(l.iter().all(|l| wide(l) <= w.max(1.0)), "{l:?}");
            }
        }
        assert_eq!(wrap("ab cd\n\nef", 3.0), ["ab ", "cd", "", "ef"]);
        assert_eq!(wrap("ab\n", 3.0), ["ab", ""]);
    }
    fn card(what: &str) -> Card { Card::new(false, vec![(Kind::What, visible(what)), (Kind::Gap, String::new()), (Kind::Code, "more ".repeat(100_000))]) }
    #[test] fn only_what_is_near_is_laid_out() {
        let mut c = card("ls");
        let asked = std::cell::Cell::new(0);
        let measure = |s: &str, _| { asked.set(asked.get() + 1); wide(s) };
        c.grow(400.0, ROWS, 50.0, measure);
        assert!(c.rows.len() < 30 && !c.whole() && asked.get() < 30 * 12, "{} rows, {} measured", c.rows.len(), asked.get());
        let n = asked.get();
        c.grow(400.0, ROWS, 50.0, measure);
        assert_eq!(asked.get(), n, "kept from the frame before");
        c.grow(f32::MAX, ROWS, 50.0, measure);
        assert!(c.rows.len() <= 30 + ROWS);
        while !c.whole() { c.grow(f32::MAX, ROWS, 50.0, measure); }
        assert_eq!(c.rows.iter().filter(|r| r.kind == Kind::Code).map(|r| r.text.as_str()).collect::<String>(), "more ".repeat(100_000));
        assert!((c.height - c.rows.iter().map(Row::height).sum::<f32>()).abs() < 1.0);
    }
    #[test] fn the_end_of_what_runs_is_known() {
        let mut c = card(&vec!["echo"; 100].join("\n"));
        let measure = |s: &str, _: Kind| wide(s);
        c.grow(400.0, ROWS, 50.0, measure);
        assert_eq!(c.what_ends(), None);
        c.grow(3000.0, 200, 50.0, measure);
        assert_eq!(c.what_ends(), Some(100.0 * LINE_H));
        let mut c = card("ls");
        c.grow(400.0, ROWS, 50.0, measure);
        assert_eq!(c.what_ends(), Some(LINE_H));
    }
    #[test] fn empty_lines_hide_nothing() {
        for gap in ["\n".repeat(41), format!("{}\n", "\n  \t".repeat(40)), format!("\n{}\n", " ".repeat(50 * 40))] {
            let mut c = card(&format!("ls{gap}evil"));
            c.grow(400.0, ROWS, 50.0, |s, _| wide(s));
            let r: Vec<_> = c.rows.iter().take(3).map(|r| (r.text.as_str().trim(), r.empty, r.folded())).collect();
            assert_eq!(r, [("ls", 0, false), ("", 40, true), ("evil", 0, false)]);
            assert_eq!(c.what_ends(), Some(3.0 * LINE_H));
        }
        let mut c = card("a\n\n\nb");
        c.grow(400.0, ROWS, 50.0, |s, _| wide(s));
        assert_eq!((c.rows[1].empty, c.rows[1].folded(), c.what_ends()), (2, false, Some(4.0 * LINE_H)));
    }
    /// The page drawn in memory, with a mouse.
    #[test] fn a_long_command_is_allowed_only_after_its_end_was_seen() {
        use crate::ui::{gfx::Gfx, window::Input};
        let mut set = crate::data::settings::Settings::default();
        set.language = crate::data::settings::Language::En;
        let mut app = App::new(std::sync::Arc::new(set), false);
        let ask = |id, what: String| Request { id, tool: "Bash".into(), what, description: "tidy up".into(), input: "word ".repeat(40_000), cut: false, project: "shop".into(), folder: "C:/shop".into() };
        app.claude = vec![ask(1, vec!["echo one"; 60].join("\n"))];
        let g = Gfx::offscreen(super::super::WIDTH, MAX_HEIGHT, 1.0).unwrap();
        let (mut page, mut m) = (Claude::default(), Memory::default());
        let frame = |page: &mut Claude, m: &mut Memory, app: &mut App, input: &[Input], x: f32| {
            let r = Rect::new(0.0, 0.0, super::super::WIDTH, page.height(app));
            let y = if input.iter().any(|i| matches!(i, Input::Wheel(_))) { 100.0 } else { r.bottom() - FOOT / 2.0 };
            for i in input { m.input(*i, x, y); }
            g.begin();
            page.draw(&mut Ui::new(&g, m, r, false), r, app);
            g.present().unwrap();
            m.end();
        };
        let click = |page: &mut Claude, m: &mut Memory, app: &mut App, x: f32| { for i in [Input::Move, Input::Down, Input::Up] { frame(page, m, app, &[i], x); } };
        for _ in 0..5 { click(&mut page, &mut m, &mut app, 40.0); }
        std::thread::sleep(ARM);
        click(&mut page, &mut m, &mut app, 40.0);
        assert!(app.claude.len() == 1 && page.cards[&1].read.is_none(), "not read to its end");
        assert!(page.cards[&1].rows.len() < 80);
        for _ in 0..12 { frame(&mut page, &mut m, &mut app, &[Input::Move, Input::Wheel(-3.0)], 40.0); }
        assert!(page.cards[&1].read.is_some() && !page.cards[&1].whole());
        click(&mut page, &mut m, &mut app, 40.0);
        assert_eq!(app.claude.len(), 1, "it came alive just now");
        std::thread::sleep(ARM);
        click(&mut page, &mut m, &mut app, 40.0);
        assert!(app.claude.is_empty());
        // a short one needs only the wait; "Deny" never needs the reading
        app.claude = vec![ask(2, "ls".into())];
        click(&mut page, &mut m, &mut app, 40.0);
        std::thread::sleep(ARM);
        click(&mut page, &mut m, &mut app, 40.0);
        assert!(app.claude.is_empty());
        app.claude = vec![ask(3, vec!["x"; 60].join("\n"))];
        click(&mut page, &mut m, &mut app, super::super::WIDTH / 2.0);
        std::thread::sleep(ARM);
        click(&mut page, &mut m, &mut app, super::super::WIDTH / 2.0);
        assert!(app.claude.is_empty());
    }
}
