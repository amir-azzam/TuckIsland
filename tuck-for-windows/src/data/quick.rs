//! Keep awake, and Focus: 25 minutes with Do Not Disturb, given back afterwards as it was.
use std::{path::PathBuf, time::Duration};
use super::timer;
use windows::{core::*, Win32::{Foundation::*, System::{Power::*, Threading::*}}};

pub const FOCUS: Duration = Duration::from_secs(25 * 60);
/// The countdown's label: how we know it is ours, also after a restart.
pub const LABEL: &str = "Focus";

/// While it lives the PC and its screen do not doze. `powercfg /requests` shows why. Nothing runs for it.
pub struct Awake(HANDLE);
impl Awake {
    pub fn new() -> Option<Self> { unsafe {
        let mut why: Vec<u16> = "Tuck: Keep awake is on\0".encode_utf16().collect();
        let c = REASON_CONTEXT { Version: 0, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(why.as_mut_ptr()) } };
        let me = Self(PowerCreateRequest(&c).ok()?);
        PowerSetRequest(me.0, PowerRequestDisplayRequired).ok()?;
        PowerSetRequest(me.0, PowerRequestSystemRequired).ok()?;
        Some(me)
    } }
}
impl Drop for Awake { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// What Do Not Disturb was before Focus switched it on. On disk, so a restart in the middle still gives it back.
#[derive(Default)]
pub struct Focus { file: Option<PathBuf>, was: Option<bool>, /** the countdown has been seen running */ seen: bool }
impl Focus {
    pub fn load(file: PathBuf) -> Self {
        let was = std::fs::read_to_string(&file).ok().map(|s| s.trim() == "quiet");
        Self { file: Some(file), was, seen: was.is_some() }
    }
    pub fn on(&self) -> bool { self.was.is_some() }
    /// `quiet`: how it is now. The caller then switches it on and starts the countdown.
    pub fn begin(&mut self, quiet: bool) {
        if self.was.is_some() { return; }
        (self.was, self.seen) = (Some(quiet), false);
        if let Some(f) = &self.file { let _ = std::fs::write(f, if quiet { "quiet" } else { "loud" }); }
    }
    /// Stopped by him. Gives what Do Not Disturb should be again.
    pub fn end(&mut self) -> Option<bool> {
        let was = self.was.take()?;
        if let Some(f) = &self.file { let _ = std::fs::remove_file(f); }
        Some(was)
    }
    /// Call whenever the timers change. Some: our countdown is over (rung, stopped or replaced).
    pub fn follow(&mut self, t: &timer::State) -> Option<bool> {
        self.was?;
        if t.countdown.as_ref().is_some_and(|c| c.label == LABEL) { self.seen = true; return None; }
        if self.seen { self.end() } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn timers(label: Option<&str>) -> timer::State {
        timer::State { countdown: label.map(|l| timer::Countdown { label: l.into(), total_ms: 1, run: timer::Run::Paused(1) }), ..Default::default() }
    }
    #[test] fn quiet_comes_back_as_it_was() {
        for before in [false, true] {
            let mut f = Focus::default();
            f.begin(before);
            // the countdown has not arrived yet
            assert_eq!(None, f.follow(&timers(None)));
            assert_eq!(None, f.follow(&timers(Some(LABEL))));
            f.begin(true);
            assert_eq!(Some(before), f.follow(&timers(None)));
            assert!(!f.on());
            assert_eq!(None, f.follow(&timers(None)));
        }
    }
    #[test] fn another_countdown_ends_it_and_a_restart_remembers() {
        let file = std::env::temp_dir().join(format!("tuck-quick-focus-{}", std::process::id()));
        Focus::load(file.clone()).begin(false);
        let mut f = Focus::load(file.clone());
        assert!(f.on());
        assert_eq!(Some(false), f.follow(&timers(Some("tea"))));
        assert!(!file.exists() && !Focus::load(file).on());
    }
}
