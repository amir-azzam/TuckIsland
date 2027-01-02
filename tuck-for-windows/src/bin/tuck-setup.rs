#![windows_subsystem = "windows"]
//! The installer: one file with Tuck inside. `--quiet` asks nothing and does not start Tuck.
use tuck::install::{ask, install};
/// scripts/release.ps1 builds tuck.exe first and points here.
const PROGRAM: &[u8] = include_bytes!(env!("TUCK_EXE"));

fn main() {
    let quiet = std::env::args().any(|a| a == "--quiet");
    let start = if quiet { Some(false) } else { ask("Install Tuck", "A small island at the top of your screen. It is installed for you only and needs no administrator rights.", "Install", Some(("Start Tuck with Windows", true))) };
    let Some(start) = start else { return };
    match install(PROGRAM, start) {
        Ok(exe) => if !quiet { let _ = std::process::Command::new(exe).spawn(); },
        Err(e) => { if !quiet { ask("Tuck could not be installed", &e, "OK", None); } std::process::exit(1); }
    }
}
