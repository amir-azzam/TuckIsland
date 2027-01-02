//! A look: one choice that gives notch, dock and widgets their tint, glass and accent.
use crate::{bus::Image, ui::gfx::Color};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look { #[default] Wallpaper, Clear, Night, Sunset, Forest, Black }
impl Look {
    pub const ALL: [Self; 6] = [Self::Wallpaper, Self::Clear, Self::Night, Self::Sunset, Self::Forest, Self::Black];
    pub fn name(self) -> &'static str { match self { Self::Wallpaper => "From wallpaper", Self::Clear => "Clear glass", Self::Night => "Night", Self::Sunset => "Sunset", Self::Forest => "Forest", Self::Black => "Plain black" } }
}

/// Which look, and what he chose for the wallpaper.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub look: Look,
    /** only the looks he gave a picture */ pub walls: Vec<(Look, PathBuf)>,
    /** what was there before a look changed it */ pub before: Option<PathBuf>,
}
impl Choice {
    pub fn wall(&self, l: Look) -> Option<&PathBuf> { self.walls.iter().find(|w| w.0 == l).map(|w| &w.1) }
    pub fn set_wall(&mut self, l: Look, p: Option<PathBuf>) { self.walls.retain(|w| w.0 != l); if let Some(p) = p { self.walls.push((l, p)); } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /** of every panel, at its top and its foot */ pub top: Color, pub foot: Color,
    /** how much the panels cover: 1 is solid */ pub strength: f32,
    pub accent: Color, pub ink: Color, pub dim: Color,
    /** app-v2's `settings.dock.glass` */ pub dock_glass: &'static str,
}

fn theme(top: u32, foot: u32, strength: f32, accent: Color, dock_glass: &'static str) -> Theme {
    Theme { top: Color::hex(top), foot: Color::hex(foot), strength, accent, ink: Color::hex(0xFFFFFF), dim: Color::hex(0xFFFFFF).a(0.66), dock_glass }
}

/// `wall`: his present wallpaper, small; only "From wallpaper" looks at it.
pub fn of(l: Look, wall: Option<&Image>) -> Theme {
    match l {
        Look::Wallpaper => from(wall),
        Look::Clear => theme(0x2C3138, 0x1C2026, 0.52, Color::hex(0x8FD3FF), "light"),
        Look::Night => theme(0x111831, 0x1D2756, 0.82, Color::hex(0x8EA2FF), "tinted-same-blur"),
        Look::Sunset => theme(0x35161F, 0x6E2A33, 0.80, Color::hex(0xFFAE6B), "medium"),
        Look::Forest => theme(0x0F231B, 0x1E4331, 0.80, Color::hex(0x8FE0A8), "medium"),
        Look::Black => theme(0x000000, 0x000000, 1.0, Color::hex(0xFFFFFF), "tinted-same-blur"),
    }
}

/// Hue 0..360, saturation and value 0..1.
fn hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d <= 0.0 { 0.0 } else if hi == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if hi == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    (h, if hi <= 0.0 { 0.0 } else { d / hi }, hi)
}
fn rgb(h: f32, s: f32, v: f32) -> Color {
    let f = |n: f32| { let k = (n + h / 60.0) % 6.0; v - v * s * k.min(4.0 - k).clamp(0.0, 1.0) };
    Color(f(5.0), f(3.0), f(1.0), 1.0)
}

/// The hue that colours most of the picture, weighted by how strong the colour is; dark panels of it, a bright accent.
fn from(wall: Option<&Image>) -> Theme {
    let mut bins = [(0.0f32, 0.0f32, 0.0f32); 24]; // weight, sum of sin and cos
    let mut sat = 0.0;
    let mut n = 0.0;
    for p in wall.map(|i| i.bgra.chunks_exact(4)).into_iter().flatten() {
        let (h, s, v) = hsv(p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0);
        let w = s * s * v;
        let b = &mut bins[(h / 15.0) as usize % 24];
        let (sin, cos) = h.to_radians().sin_cos();
        *b = (b.0 + w, b.1 + sin * w, b.2 + cos * w);
        sat += s; n += 1.0;
    }
    let best = bins.iter().max_by(|a, b| a.0.total_cmp(&b.0)).copied().unwrap_or_default();
    // no picture, or a grey one: neutral panels
    if n == 0.0 || best.0 / n < 0.004 { return theme(0x1B1D21, 0x2A2D33, 0.78, Color::hex(0xD5D9E0), "medium"); }
    let hue = best.1.atan2(best.2).to_degrees().rem_euclid(360.0);
    let s = (sat / n).clamp(0.45, 0.85);
    Theme { top: rgb(hue, s * 0.75, 0.13), foot: rgb(hue, s, 0.30), strength: 0.80, accent: rgb(hue, 0.42, 1.0), ..theme(0, 0, 0.8, Color::hex(0), "medium") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat(r: u8, g: u8, b: u8) -> Image { Image { w: 4, h: 4, bgra: std::sync::Arc::new([b, g, r, 255].repeat(16)) } }
    #[test] fn an_orange_wallpaper_gives_orange_panels_dark_enough_for_white_letters() {
        let t = of(Look::Wallpaper, Some(&flat(255, 130, 0)));
        assert!(t.foot.0 > t.foot.1 && t.foot.1 > t.foot.2);
        for l in Look::ALL { let t = of(l, Some(&flat(255, 130, 0))); assert!(0.21 * t.foot.0 + 0.72 * t.foot.1 + 0.07 * t.foot.2 < 0.3, "{l:?}"); }
    }
    #[test] fn a_grey_or_missing_wallpaper_gives_neutral_panels() {
        assert_eq!(of(Look::Wallpaper, Some(&flat(90, 90, 90))), of(Look::Wallpaper, None));
    }
}
