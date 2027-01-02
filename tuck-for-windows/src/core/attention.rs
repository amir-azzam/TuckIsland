//! A program asks for attention (its taskbar button would flash): one short hop of its dock icon, and a dot that stays
//! until it is opened. The word comes through the shell hook the dock already has (`RegisterShellHookWindow`): wParam is
//! `HSHELL_FLASH`, lParam the window.
use std::collections::HashSet;

/// `HSHELL_REDRAW` with the high bit. The dock masks that bit away today and reads it as a new title.
pub const HSHELL_FLASH: usize = 0x8006;
pub fn is_flash(wparam: usize) -> bool { wparam == HSHELL_FLASH }

#[derive(Default)]
pub struct Marks(HashSet<String>);
impl Marks {
    /// True: hop now. A window that goes on flashing hops no more.
    pub fn flashed(&mut self, pin: &str, in_front: bool) -> bool { !in_front && self.0.insert(pin.to_string()) }
    /// It came to the front, was clicked or has no window left. True: draw again.
    pub fn opened(&mut self, pin: &str) -> bool { self.0.remove(pin) }
    pub fn marked(&self, pin: &str) -> bool { self.0.contains(pin) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn one_hop_until_opened() {
        let mut m = Marks::default();
        assert!(m.flashed("a", false) && !m.flashed("a", false) && m.marked("a"));
        assert!(!m.flashed("b", true) && !m.marked("b"), "in front already");
        assert!(m.opened("a") && !m.opened("a") && m.flashed("a", false));
    }
    #[test] fn a_flash_is_not_a_title() { assert!(is_flash(0x8006) && !is_flash(6) && !is_flash(0x8004)); }
}
