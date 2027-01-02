//! What every panel of Tuck's is made of: the dock, its names, menus and previews, and the widgets. One definition, so that
//! they cannot drift apart; a look (`widgets::look`) changes them all together.
use super::gfx::{Color, Gfx, Rect};
use crate::{data::settings::Settings, widgets::{image, look::{self, Theme}, wallpaper::{Desk, Windows}}};
use std::sync::RwLock;
use windows::{UI::ViewManagement::UISettings, Win32::UI::{Accessibility::*, WindowsAndMessaging::*}};

/// The corners of a large panel; smaller things on it are a little sharper.
pub const RADIUS: f32 = 18.0;

pub fn panel(g: &Gfx, r: Rect, radius: f32, t: &Theme) {
    let line = 1.0 / g.scale.max(1.0);
    let white = Color::hex(0xFFFFFF);
    g.rect_fade(r, radius, t.top.a(t.strength), t.foot.a(t.strength), 1.0);
    g.rect_fade(r, radius, white.a(0.09), white.a(0.0), 0.45);
    if t.strength < 1.0 { g.outline(r.inset(line / 2.0), radius - line / 2.0, line, white.a(0.14)); }
}

static NOW: RwLock<Option<Theme>> = RwLock::new(None);
/// The one in use; neutral until `renew` has looked.
pub fn now() -> Theme { NOW.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(|| look::of(Default::default(), None)) }
/// Works it out again: at the start, after another look, wallpaper or Windows setting. Reads the wallpaper, never changes it. It
/// takes a moment: not on a thread that draws. True: it is another one now.
pub fn renew(s: &Settings) -> bool {
    let wall = (s.looks.look == look::Look::Wallpaper).then(|| Windows.now().and_then(|p| image::load(&p, 64, 36))).flatten();
    let mut t = look::of(s.looks.look, wall.as_ref());
    if solid() { t.strength = 1.0; }
    NOW.write().unwrap_or_else(|e| e.into_inner()).replace(t) != Some(t)
}
/// The same on a thread of its own, and word to everybody when it is another one.
pub fn renew_soon(s: std::sync::Arc<Settings>, bus: crate::bus::Bus) { let _ = std::thread::Builder::new().name("look".into()).spawn(move || if renew(&s) { bus.send(crate::bus::Event::Look); }); }
/// Windows' transparency effects are off, or its high contrast is on.
fn solid() -> bool { unsafe {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    if SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as _), Default::default()).is_ok() && (hc.dwFlags & HCF_HIGHCONTRASTON).0 != 0 { return true; }
    UISettings::new().and_then(|s| s.AdvancedEffectsEnabled()).is_ok_and(|on| !on)
} }
