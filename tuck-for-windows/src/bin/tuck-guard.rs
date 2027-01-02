#![windows_subsystem = "windows"]
//! Waits for Tuck to end, however it ends, and gives Windows its notification popups back. Nothing else.
fn main() { tuck::sys::notify::guard_main(); }
