//! The wallpaper: read at will, changed only from `choose`, which is called only for his own click.
use super::look::{Choice, Look};
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::*;

pub trait Desk { fn now(&self) -> Option<PathBuf>; fn set(&mut self, p: &Path) -> bool; }

pub struct Windows;
impl Desk for Windows {
    fn now(&self) -> Option<PathBuf> { unsafe {
        let mut b = [0u16; 1024];
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
        let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
        (!s.is_empty()).then(|| s.into())
    } }
    fn set(&mut self, p: &Path) -> bool { unsafe {
        use std::os::windows::ffi::OsStrExt;
        if !p.is_file() { return false; }
        let mut b: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(b.as_mut_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok()
    } }
}

/// He clicked this look. Its own picture goes up if it has one; a look without one puts back what was there before any
/// look changed it. The old picture is noted before anything changes. False: Windows refused.
pub fn choose(c: &mut Choice, look: Look, desk: &mut impl Desk) -> bool {
    c.look = look;
    match c.wall(look).cloned() {
        Some(p) => {
            let was = desk.now();
            // without a way back nothing is changed
            if c.before.is_none() && was.is_none() { return false; }
            if !desk.set(&p) { return false; }
            if c.before.is_none() { c.before = was.filter(|w| *w != p); }
            true
        }
        None => match c.before.clone() {
            Some(p) => { let done = desk.set(&p); if done { c.before = None; } done }
            None => true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake(Option<PathBuf>, u32);
    impl Desk for Fake { fn now(&self) -> Option<PathBuf> { self.0.clone() } fn set(&mut self, p: &Path) -> bool { self.0 = Some(p.into()); self.1 += 1; true } }
    #[test] fn untouched_unless_the_look_has_a_picture_and_the_old_one_comes_back() {
        let (mut c, mut d) = (Choice::default(), Fake(Some("mine.jpg".into()), 0));
        assert!(choose(&mut c, Look::Night, &mut d));
        assert_eq!(d.1, 0);
        c.set_wall(Look::Forest, Some("trees.jpg".into()));
        c.set_wall(Look::Sunset, Some("sun.jpg".into()));
        choose(&mut c, Look::Forest, &mut d);
        choose(&mut c, Look::Sunset, &mut d);
        assert_eq!(c.before, Some("mine.jpg".into()));
        choose(&mut c, Look::Black, &mut d);
        assert_eq!((d.0, c.before), (Some("mine.jpg".into()), None));
    }
    #[test] fn nothing_changes_when_the_old_picture_cannot_be_named() {
        let (mut c, mut d) = (Choice::default(), Fake(None, 0));
        c.set_wall(Look::Night, Some("n.jpg".into()));
        assert!(!choose(&mut c, Look::Night, &mut d));
        assert_eq!(d.1, 0);
    }
}
