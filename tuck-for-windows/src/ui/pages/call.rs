//! A call that is going on: which program, how long, how loud his microphone is; mute, deafen, bring it forward. Its icon
//! is in the notch's row only while there is a call. What it knows and does is `sys::call` (the part `notch-parts/call`);
//! the layout follows that part's own drawing, here with the kit, so it is mirrored in Arabic.
use super::prelude::*;

pub const GREEN: Color = Color::hex(0x4ADE94);
pub const RED: Color = Color::hex(0xE5484D);
const LIT: usize = 14;

/// "00:07", "12:40", "1:02:03".
pub fn time(app: &App) -> String {
    let s = app.call.as_ref().map_or(0, |c| c.since.elapsed().as_secs());
    if s >= 3600 { clock(s as f64) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// What a press on Mute or Deafen did, where it is easily misunderstood.
fn note(ui: &Ui, app: &App) -> String {
    let Some(c) = &app.call else { return String::new() };
    let named = |s: &str| ui.t(s).replace("{}", &c.name);
    match (c.mic_muted, c.deafened) {
        (Some(true), true) => named("Mic muted in Windows · {} is silent"),
        (Some(true), false) => named("Muted in Windows. The call app has its own mute too."),
        (_, true) if c.browser => named("All of this browser's sound is off. Your mic is on."),
        (_, true) => named("{} is silent. Your mic is still on."),
        (None, _) => named("Cannot read the microphone"),
        _ => String::new(),
    }
}

#[derive(Default)]
pub struct Call;
impl Page for Call {
    fn height(&self, _: &App) -> f32 { 130.0 }
    /// The level moves while somebody looks at it.
    fn beat(&self, app: &App) -> Option<f64> { app.call.as_ref().map(|_| 0.1) }
    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let Some(c) = app.call.clone() else { return };
        let muted = c.mic_muted == Some(true);
        let at = Rect::new(r.x, r.y, 48.0, 48.0);
        match app.icon(&c.path) { Some(i) => ui.image(&i, at.inset(2.0), 10.0), None => { ui.circle(at, LINE); ui.icon('\u{E019}', at, 22.0, TEXT); } }
        let long = time(app);
        let w = if long.len() > 5 { 128.0 } else { 100.0 };
        ui.dots(&long, Rect::new(r.right() - w, r.y + 8.0, w, 28.0), TEXT);
        let x = at.right() + 14.0;
        ui.text(&c.name, Rect::new(x, r.y + 2.0, r.right() - w - 10.0 - x, 23.0), TITLE);
        // how loud he is: a number drawn, nothing kept
        ui.icon(if muted { '\u{F781}' } else { '\u{E720}' }, Rect::new(x, r.y + 29.0, 14.0, 14.0), 13.0, if muted { RED } else { SOFT });
        let lit = if muted { 0 } else { (app.call_level().clamp(0.0, 1.0).sqrt() * LIT as f32).round() as usize };
        for n in 0..LIT { ui.rect(Rect::new(x + 20.0 + n as f32 * 7.5, r.y + 32.0, 4.5, 8.0), 2.25, if n < lit { GREEN } else { LINE }); }
        let s = note(ui, app);
        ui.text(&s, Rect::new(r.x, r.y + 58.0, r.w, 18.0), Text::new(11.5, SOFT).center());

        let w = (r.w - 16.0) / 3.0;
        let all = [
            (if muted { '\u{F781}' } else { '\u{E720}' }, if muted { "Unmute" } else { "Mute" }, if muted { RED } else { TILE_HOT }, TEXT),
            ('\u{E7F6}', if c.deafened { "Hear" } else { "Deafen" }, if c.deafened { TEXT } else { TILE_HOT }, if c.deafened { ON_ACCENT } else { TEXT }),
            ('\u{E8A7}', "Open", TILE_HOT, TEXT),
        ];
        for (n, (glyph, words, fill, ink)) in all.into_iter().enumerate() {
            let b = Rect::new(r.x + (w + 8.0) * n as f32, r.bottom() - 46.0, w, 46.0);
            let i = id("call", n);
            let hit = ui.click(i, b);
            let was = ui.press(i, b);
            ui.rect(b, 23.0, if ui.hot(b) && fill == TILE_HOT { LINE } else { fill });
            let t = Text::new(14.0, ink).medium();
            let long = ui.g.measure(ui.t(words), t).ceil();
            let left = b.cx() - (long + 24.0) / 2.0;
            ui.icon(glyph, Rect::new(left, b.cy() - 8.0, 16.0, 16.0), 16.0, ink);
            ui.label(words, Rect::new(left + 24.0, b.y, long + 2.0, b.h), t);
            ui.let_go(was);
            if hit { app.calls(|s| match n { 0 => s.mute(c.mic_muted != Some(true)), 1 => s.deafen(!c.deafened), _ => s.open() }); }
        }
    }
}
