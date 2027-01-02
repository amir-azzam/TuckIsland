//! Player, seek, volume, players, lyrics, and the mixer.
use super::prelude::*;
use crate::sys::media::Track;

const ART: f32 = 64.0;
/// Where what is under the song begins.
const LOWER: f32 = 78.0;
/// Rows: the transport, the volume.
const KEYS: f32 = 116.0;
const VOLUME: f32 = 168.0;
const ROW: f32 = 28.0;
const HEAD: f32 = 22.0;

/// What the lower part shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Lower { #[default] Controls, Lyrics, Players, Mixer }

#[derive(Default)]
pub struct Media {
    lower: Lower,
    /// The track being dragged and where to, 0..1.
    drag: Option<(String, f32)>,
}

/// The line being sung; None before the first.
fn line_now(lines: &[(f64, String)], seconds: f64) -> Option<usize> { lines.partition_point(|l| l.0 <= seconds).checked_sub(1) }

fn seekable(t: &Track) -> bool { t.can_seek && t.duration > 0.0 }

fn mixer_content(app: &App) -> f32 {
    let a = &app.audio;
    let apps = HEAD + if a.apps.is_empty() { ROW } else { a.apps.len() as f32 * ROW };
    let outputs = if a.outputs.is_empty() { 0.0 } else { HEAD + a.outputs.len() as f32 * ROW };
    let mic = if a.mic_muted.is_some() { ROW } else { 0.0 };
    ROW + apps + outputs + mic
}

impl Media {
    /// What can really be shown of what was asked for.
    fn lower(&self, app: &App) -> Lower {
        match self.lower {
            Lower::Lyrics if app.media.current.is_none() || app.lyrics.lines.is_empty() => Lower::Controls,
            Lower::Players if app.media.players.len() < 2 => Lower::Controls,
            other => other,
        }
    }
}

impl Page for Media {
    /// One card whatever is in it: lists scroll.
    fn height(&self, _app: &App) -> f32 { CARD }
    fn notch_height(&self, app: &App) -> f32 {
        let t = app.media.current.as_ref();
        match self.lower(app) {
            Lower::Mixer | Lower::Players => 176.0,
            _ => 54.0 + 10.0 + t.filter(|t| seekable(t)).map_or(0.0, |_| 26.0) + if t.is_some() && !app.lyrics.lines.is_empty() { 48.0 } else { 0.0 } + 28.0,
        }
    }

    fn beat(&self, app: &App) -> Option<f64> {
        if !app.playing() { return None; }
        match self.lower(app) {
            Lower::Lyrics => Some(0.25),
            // the line changes with the song, the bar twice a second
            Lower::Controls => {
                let next = if app.notch() { let at = app.position(); app.lyrics.lines.iter().find(|l| l.0 > at).map(|l| l.0 - at + 0.02) } else { None };
                app.media.current.as_ref().filter(|t| seekable(t)).map(|_| 0.5).into_iter().chain(next).reduce(f64::min)
            }
            Lower::Players | Lower::Mixer => None,
        }
    }

    fn shown(&mut self, _app: &mut App) { self.drag = None; }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.notch() { return self.draw_notch(ui, r, app); }
        let lower = self.lower(app);
        let track = app.media.current.clone();

        // the icons that change the lower part, from the end of the title's row
        let icons = [
            (Lower::Mixer, '\u{E9E9}', "Mixer", true),
            (Lower::Players, '\u{E8AB}', "Players", app.media.players.len() > 1),
            (Lower::Lyrics, '\u{E8FD}', "Lyrics", track.is_some() && !app.lyrics.lines.is_empty()),
        ];
        let mut x = r.right();
        for (to, glyph, name, there) in icons {
            if !there { continue; }
            x -= 28.0;
            let b = Rect::new(x, r.y + 4.0, 28.0, 28.0);
            let i = id("lower", to as usize);
            ui.tip(i, b, name);
            if ui.click(i, b) {
                self.lower = if lower == to { Lower::Controls } else { to };
                self.drag = None;
                ui.again();
            }
            if lower == to { ui.rect(b, 8.0, LINE); } else if ui.hot(b) { ui.rect(b, 8.0, TILE_HOT); }
            ui.icon(glyph, b, 14.0, if lower == to { ACCENT } else { SOFT });
        }

        if let Some(t) = &track {
            let cover = Rect::new(r.x, r.y, ART, ART);
            match &t.cover {
                Some(c) => ui.image(c, cover, 12.0),
                None => { ui.rect(cover, 12.0, TILE); ui.icon('\u{E8D6}', cover, 24.0, SOFT); }
            }
            let tx = r.x + ART + 12.0;
            let title = if t.title.is_empty() { ui.t("Unknown title") } else { &t.title };
            ui.text(title, Rect::new(tx, r.y + 8.0, x - tx - 4.0, 22.0), TITLE);
            let by = [t.artist.as_str(), t.player.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            ui.text(&by, Rect::new(tx, r.y + 34.0, r.right() - tx, 18.0), Text { color: SOFT, ..BODY });
        }

        let top = if track.is_some() { LOWER } else { 36.0 };
        let below = Rect::new(r.x, r.y + top, r.w, r.h - top);
        match lower {
            Lower::Mixer => mixer(ui, below, app),
            Lower::Players => if players(ui, below, app) { self.lower = Lower::Controls; },
            Lower::Lyrics => {
                lyrics(ui, Rect::new(r.x, r.y + LOWER, r.w, 80.0), app);
                volume(ui, Rect::new(r.x, r.y + VOLUME, r.w, ROW), app);
            }
            Lower::Controls => {
                match &track {
                    None => {
                        self.drag = None;
                        ui.label("Nothing playing. Start music or a video in any app.", Rect::new(r.x + 20.0, r.y + 60.0, r.w - 40.0, 40.0), Text { color: SOFT, ..BODY.center().lines(2) });
                    }
                    Some(t) => {
                        let mut y = r.y + KEYS;
                        if seekable(t) {
                            let position = app.position();
                            self.seek(ui, Rect::new(r.x, r.y + LOWER, r.w, 24.0), app, t, position);
                        } else {
                            self.drag = None;
                            y -= 16.0;
                        }
                        keys(ui, Rect::new(r.x, y, r.w, 32.0), app, t);
                    }
                }
                volume(ui, Rect::new(r.x, r.y + VOLUME, r.w, ROW), app);
            }
        }
    }
}

impl Media {
    /// The song and its keys, the bar, two lines of what is sung, the volume. Mixer and players take the place under the song.
    fn draw_notch(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        const COVER: f32 = 54.0;
        let lower = self.lower(app);
        let track = app.media.current.clone();
        let cover = Rect::new(r.x, r.y, COVER, COVER);
        match track.as_ref().and_then(|t| t.cover.as_ref()) {
            Some(c) => ui.image(c, cover, 12.0),
            None => { ui.rect(cover, 12.0, TILE); ui.icon('\u{E002}', cover, 24.0, SOFT); }
        }
        let tx = cover.right() + 13.0;
        if let Some(t) = &track {
            let (back, forward) = if ui.arabic { ('\u{E893}', '\u{E892}') } else { ('\u{E892}', '\u{E893}') };
            let key = |n: f32| Rect::new(r.right() - 34.0 * (3.0 - n) + 2.0, cover.cy() - 16.0, 32.0, 32.0);
            if skip_track(ui, id("previous", 0), key(0.0), back, t.can_previous, "This player has no previous song here") { app.ask(|s| s.media.previous()); }
            if ui.icon_button(id("toggle", 0), key(1.0), if t.playing { '\u{E769}' } else { '\u{E768}' }, 19.0) { app.ask(|s| s.media.toggle()); }
            if skip_track(ui, id("next", 0), key(2.0), forward, t.can_next, "This player has no next song here") { app.ask(|s| s.media.next()); }
            let w = key(0.0).x - tx - 6.0;
            let title = if t.title.is_empty() { ui.t("Unknown title") } else { &t.title };
            ui.text(title, Rect::new(tx, r.y + 7.0, w, 21.0), TITLE);
            let by = if t.artist.is_empty() { &t.player } else { &t.artist };
            ui.text(by, Rect::new(tx, r.y + 28.0, w, 18.0), Text { color: SOFT, ..BODY });
        } else {
            self.drag = None;
            ui.label("Nothing playing. Start music or a video in any app.", Rect::new(tx, r.y + 9.0, r.right() - tx, 38.0), Text { color: SOFT, ..BODY.lines(2) });
        }
        let mut y = cover.bottom() + 8.0;
        let foot = Rect::new(r.x, r.bottom() - 28.0, r.w, 28.0);
        match lower {
            Lower::Mixer => mixer(ui, Rect::new(r.x, y, r.w, foot.y - y - 4.0), app),
            Lower::Players => if players(ui, Rect::new(r.x, y, r.w, foot.y - y - 4.0), app) { self.lower = Lower::Controls; },
            _ => if let Some(t) = &track {
                if seekable(t) { let p = app.position(); self.seek(ui, Rect::new(r.x, y, r.w, 24.0), app, t, p); y += 26.0; } else { self.drag = None; }
                let l = &app.lyrics.lines;
                if !l.is_empty() {
                    let now = line_now(l, app.position());
                    let line = |n: Option<usize>| n.and_then(|n| l.get(n)).map_or("", |l| l.1.as_str());
                    ui.text(line(now), Rect::new(r.x, y + 1.0, r.w, 22.0), Text::new(15.0, TEXT).bold());
                    ui.text(line(Some(now.map_or(0, |n| n + 1))), Rect::new(r.x, y + 23.0, r.w, 19.0), Text { color: SOFT, ..BODY });
                }
            }
        }
        // ---- the foot: volume, ten seconds back and on, and the two lists
        let mut x = foot.right();
        for (to, glyph, name, there) in [(Lower::Mixer, '\u{E9E9}', "Mixer", true), (Lower::Players, '\u{E8AB}', "Players", app.media.players.len() > 1)] {
            if !there { continue; }
            x -= 30.0;
            let (b, i) = (Rect::new(x, foot.y, 28.0, 28.0), id("lower", to as usize));
            ui.tip(i, b, name);
            if ui.click(i, b) { self.lower = if lower == to { Lower::Controls } else { to }; self.drag = None; ui.again(); }
            if lower == to { ui.rect(b, 14.0, LINE); } else if ui.hot(b) { ui.rect(b, 14.0, TILE_HOT); }
            ui.icon(glyph, b, 15.0, if lower == to { TEXT } else { SOFT });
        }
        if let Some(t) = track.as_ref().filter(|t| seekable(t)) {
            for (n, words, by) in [(1, "\u{200E}+10", 10.0), (0, "\u{200E}\u{2212}10", -10.0)] {
                x -= 34.0;
                let b = Rect::new(x, foot.y, 32.0, 28.0);
                if ui.click(id("skip", n), b) { let to = (app.position() + by).clamp(0.0, t.duration); app.seek(to); ui.again(); }
                if ui.hot(b) { ui.rect(b, 14.0, TILE_HOT); }
                ui.text(words, b, Text { color: SOFT, ..Text::new(12.0, SOFT).medium().center() });
            }
        }
        let (now, muted) = (app.audio.volume, app.audio.muted);
        if ui.icon_button(id("mute", 0), Rect::new(foot.x - 5.0, foot.y, 28.0, 28.0), if muted { '\u{E74F}' } else { '\u{E767}' }, 16.0) { app.audio.muted = !muted; app.ask(|s| s.audio.set_muted(!muted)); ui.again(); }
        if let Some(v) = ui.slider(id("volume", 0), Rect::new(foot.x + 31.0, foot.y, x - foot.x - 31.0 - 12.0, 28.0), now) { app.audio.volume = v; app.ask(|s| s.audio.set_volume(v)); ui.again(); }
    }
    fn seek(&mut self, ui: &mut Ui, r: Rect, app: &mut App, t: &Track, position: f64) {
        let key = format!("{}\n{}\n{}", t.player_id, t.title, t.artist);
        if self.drag.as_ref().is_some_and(|d| d.0 != key) { self.drag = None; }
        let style = Text { weight: 500, ..BODY };
        let style = Text { color: SOFT, ..style };
        // room for the longer of the two times
        let side = ui.g.measure(&format!("-{}", clock(t.duration)), style) + 2.0;
        let track = Rect::new(r.x + side + 8.0, r.y, r.w - 2.0 * (side + 8.0), r.h);
        if let Some(v) = ui.slider(id("seek", 0), track, (position / t.duration) as f32) { self.drag = Some((key, v)); }
        let at = self.drag.as_ref().map_or(position, |d| d.1 as f64 * t.duration);
        if !ui.m.down && self.drag.take().is_some() {
            app.seek(at);
            ui.again();
        }
        // Left to right mark: keeps the minus in front of the digits in Arabic.
        ui.text(&format!("\u{200E}{}", clock(at)), Rect::new(r.x, r.y, side, r.h), style);
        ui.text(&format!("\u{200E}-{}", clock(t.duration - at)), Rect::new(r.right() - side, r.y, side, r.h), style.end());
    }
}

fn lyrics(ui: &mut Ui, r: Rect, app: &App) {
    let now = line_now(&app.lyrics.lines, app.position());
    for row in 0..3usize {
        let k = match now { Some(n) => (n + row).checked_sub(1), None => row.checked_sub(1) };
        let Some((_, line)) = k.and_then(|k| app.lyrics.lines.get(k)) else { continue };
        let style = if row == 1 && now.is_some() { Text { color: ACCENT, size: 15.0, ..BODY.bold().center() } } else { Text { color: SOFT, ..BODY.center() } };
        ui.text(line, Rect::new(r.x, r.y + r.h / 3.0 * row as f32, r.w, r.h / 3.0), style);
    }
}

/// The players as rows. True once one was picked.
fn players(ui: &mut Ui, r: Rect, app: &mut App) -> bool {
    let current = app.media.current.as_ref().map(|t| t.player_id.clone());
    let total = app.media.players.len() as f32 * ROW;
    let mut pick = None;
    ui.scroll(id("players", 0), r, total, |ui, top| {
        let w = if total > r.h { r.w - 8.0 } else { r.w };
        for (k, p) in app.media.players.iter().enumerate() {
            let c = Rect::new(r.x, top + k as f32 * ROW, w, ROW);
            if c.bottom() < r.y || c.y > r.bottom() { continue; }
            let mine = current.as_deref() == Some(p.id.as_str());
            if ui.click(id("player", id(&p.id, 0) as usize), c) { pick = Some(p.id.clone()); }
            if ui.hot(c) { ui.rect(c, 6.0, TILE_HOT); }
            ui.text(&p.name, Rect::new(c.x + 8.0, c.y, c.w - 40.0, c.h), Text { color: if mine { ACCENT } else { TEXT }, ..BODY });
            if mine { ui.icon('\u{E73E}', Rect::new(c.right() - 28.0, c.y, 28.0, c.h), 13.0, ACCENT); }
        }
    });
    let Some(to) = pick else { return false };
    app.ask(|s| s.media.choose(&to));
    ui.again();
    true
}

fn keys(ui: &mut Ui, r: Rect, app: &mut App, t: &Track) {
    const W: f32 = 32.0;
    let slot = |n: f32| Rect::new(r.cx() + n * (W + 8.0) - W / 2.0, r.y, W, r.h);
    // The page is mirrored in Arabic, so the arrows turn round with it.
    let (back, forward) = if ui.arabic { ('\u{E893}', '\u{E892}') } else { ('\u{E892}', '\u{E893}') };
    let far = if seekable(t) { 2.0 } else { 1.0 };
    if skip_track(ui, id("previous", 0), slot(-far), back, t.can_previous, "This player has no previous song here") { app.ask(|s| s.media.previous()); }
    if ui.icon_button(id("toggle", 0), slot(0.0), if t.playing { '\u{E769}' } else { '\u{E768}' }, 18.0) { app.ask(|s| s.media.toggle()); }
    if skip_track(ui, id("next", 0), slot(far), forward, t.can_next, "This player has no next song here") { app.ask(|s| s.media.next()); }
    if !seekable(t) { return; }
    for (n, at, label, by) in [(0, -1.0, "\u{200E}−10", -10.0), (1, 1.0, "\u{200E}+10", 10.0)] {
        let c = slot(at);
        if ui.click(id("skip", n), c) {
            let to = (app.position() + by).clamp(0.0, t.duration);
            app.seek(to);
            ui.again();
        }
        if ui.hot(c) { ui.rect(c, 8.0, TILE_HOT); }
        ui.text(label, c, BODY.bold().center());
    }
}

/// Previous or next. Dimmed, with the reason on hover, when the player does not offer it.
fn skip_track(ui: &mut Ui, i: Id, r: Rect, glyph: char, can: bool, why: &str) -> bool {
    if can { return ui.icon_button(i, r, glyph, 16.0); }
    ui.icon(glyph, r, 16.0, SOFT.mix(BLACK, 0.55));
    ui.tip(i, r, why);
    false
}

/// Speaker (mute), minus, slider, plus.
fn volume(ui: &mut Ui, r: Rect, app: &mut App) {
    let (now, muted) = (app.audio.volume, app.audio.muted);
    if ui.icon_button(id("mute", 0), Rect::new(r.x, r.y, 28.0, r.h), if muted { '\u{E74F}' } else { '\u{E767}' }, 16.0) {
        app.audio.muted = !muted;
        app.ask(|s| s.audio.set_muted(!muted));
        ui.again();
    }
    let mut new = None;
    if ui.icon_button(id("quieter", 0), Rect::new(r.x + 36.0, r.y, 28.0, r.h), '\u{E738}', 13.0) { new = Some(now - 0.05); }
    if ui.icon_button(id("louder", 0), Rect::new(r.right() - 28.0, r.y, 28.0, r.h), '\u{E710}', 13.0) { new = Some(now + 0.05); }
    if let Some(v) = ui.slider(id("volume", 0), Rect::new(r.x + 72.0, r.y, r.w - 108.0, r.h), now) { new = Some(v); }
    if let Some(v) = new {
        let v = v.clamp(0.0, 1.0);
        app.audio.volume = v;
        app.ask(|s| s.audio.set_volume(v));
        ui.again();
    }
}

fn mixer(ui: &mut Ui, r: Rect, app: &mut App) {
    let height = mixer_content(app);
    ui.scroll(id("mixer", 0), r, height, |ui, top| {
        // clear of the scroll bar
        let w = if height > r.h { r.w - 10.0 } else { r.w };
        let seen = |y: f32| y + ROW > r.y && y < r.bottom();
        volume(ui, Rect::new(r.x, top, w, ROW), app);
        let mut y = top + ROW;

        ui.label("Apps", Rect::new(r.x, y, w, HEAD), SMALL);
        y += HEAD;
        if app.audio.apps.is_empty() {
            ui.label("No app is making sound.", Rect::new(r.x, y, w, ROW), BODY);
            y += ROW;
        }
        let (mut level, mut mute) = (None, None);
        for a in app.audio.apps.iter_mut() {
            if seen(y) {
                let name = if a.name.is_empty() { ui.t("Unnamed app") } else { &a.name };
                ui.text(name, Rect::new(r.x, y, 88.0, ROW), BODY);
                let key = id(&a.id, 0) as usize;
                if let Some(v) = ui.slider(id("app", key), Rect::new(r.x + 100.0, y, w - 100.0 - 40.0, ROW), a.volume) {
                    a.volume = v;
                    level = Some((a.id.clone(), v));
                }
                if ui.icon_button(id("app mute", key), Rect::new(r.x + w - 28.0, y, 28.0, ROW), if a.muted { '\u{E74F}' } else { '\u{E767}' }, 15.0) {
                    a.muted = !a.muted;
                    mute = Some((a.id.clone(), a.muted));
                    ui.again();
                }
            }
            y += ROW;
        }
        if let Some((to, v)) = level { app.ask(|s| s.audio.set_app_volume(&to, v)); }
        if let Some((to, m)) = mute { app.ask(|s| s.audio.set_app_muted(&to, m)); }

        if !app.audio.outputs.is_empty() {
            ui.label("Output", Rect::new(r.x, y, w, HEAD), SMALL);
            y += HEAD;
            let mut pick = None;
            for (n, o) in app.audio.outputs.iter().enumerate() {
                if seen(y) {
                    let c = Rect::new(r.x, y, w, ROW);
                    if ui.click(id("output", id(&o.id, 0) as usize), c) && !o.current { pick = Some(n); }
                    if ui.hot(c) { ui.rect(c, 6.0, TILE_HOT); }
                    ui.text(&o.name, Rect::new(c.x + 8.0, c.y, c.w - 48.0, c.h), Text { color: if o.current { ACCENT } else { TEXT }, ..BODY });
                    if o.current { ui.icon('\u{E73E}', Rect::new(c.right() - 32.0, c.y, 32.0, c.h), 14.0, ACCENT); }
                }
                y += ROW;
            }
            if let Some(k) = pick {
                for (n, o) in app.audio.outputs.iter_mut().enumerate() { o.current = n == k; }
                let to = app.audio.outputs[k].id.clone();
                app.ask(|s| s.audio.set_output(&to));
                ui.again();
            }
        }

        if let Some(muted) = app.audio.mic_muted {
            ui.label("Mute microphone", Rect::new(r.x, y, w - 50.0, ROW), BODY);
            if ui.toggle(id("mic", 0), Rect::new(r.x + w - 40.0, y, 40.0, ROW), muted) {
                app.audio.mic_muted = Some(!muted);
                app.ask(|s| s.audio.set_mic_muted(!muted));
                ui.again();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn the_line_being_sung() {
        let l = vec![(10.0, "a".to_string()), (20.0, "b".to_string())];
        assert_eq!((None, Some(0), Some(0), Some(1), Some(1)), (line_now(&l, 9.9), line_now(&l, 10.0), line_now(&l, 19.0), line_now(&l, 20.0), line_now(&l, 999.0)));
        assert_eq!(None, line_now(&[], 5.0));
    }

    #[test] fn one_card_and_nothing_that_is_not_there() {
        let mut app = App::new(Default::default(), false);
        app.audio.apps = (0..300).map(|_| Default::default()).collect();
        let mut p = Media { lower: Lower::Mixer, drag: None };
        assert_eq!(CARD, p.height(&app));
        p.lower = Lower::Lyrics;
        assert_eq!(Lower::Controls, p.lower(&app));
        p.lower = Lower::Players;
        assert_eq!(Lower::Controls, p.lower(&app));
        app.media.players = vec![Default::default(), Default::default()];
        assert_eq!(Lower::Players, p.lower(&app));
    }
}
