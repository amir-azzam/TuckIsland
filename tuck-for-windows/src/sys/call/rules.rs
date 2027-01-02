//! What counts as a call. No Windows here: times are seconds of any rising clock.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program { pub exe: String, pub name: String, #[serde(default)] pub browser: bool }

/// Kept by the user's settings; the list is his to edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub programs: Vec<Program>,
    /// The microphone this long in use: a call.
    pub after_secs: f64,
    /// The microphone this long let go: the call is over.
    pub gone_secs: f64,
}
impl Default for Config {
    fn default() -> Self {
        let p = |exe: &str, name: &str, browser| Program { exe: exe.into(), name: name.into(), browser };
        Self { after_secs: 5.0, gone_secs: 4.0, programs: vec![
            p("slack.exe", "Slack", false), p("zoom.exe", "Zoom", false), p("ms-teams.exe", "Teams", false), p("teams.exe", "Teams", false),
            p("whatsapp.exe", "WhatsApp", false), p("whatsapp.root.exe", "WhatsApp", false), p("zapfast.exe", "ZapFast", false),
            p("discord.exe", "Discord", false), p("telegram.exe", "Telegram", false),
            p("chrome.exe", "Google Chrome", true), p("msedge.exe", "Microsoft Edge", true), p("firefox.exe", "Firefox", true), p("brave.exe", "Brave", true),
        ] }
    }
}
impl Config {
    pub fn find(&self, exe: &str) -> Option<&Program> { self.programs.iter().find(|p| p.exe.eq_ignore_ascii_case(exe)) }
}

/// Which web call a browser's window shows. Only this fixed word is ever kept: the title is not.
pub fn web_call(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    let starts = |s: &str| t.starts_with(s);
    if starts("meet - ") || starts("meet – ") || t.contains("google meet") { Some("Google Meet") }
    else if t.contains(" - slack") || t.contains("huddle") && t.contains("slack") { Some("Slack") }
    else if starts("whatsapp") || starts("(") && t.contains(") whatsapp") { Some("WhatsApp") }
    else if t.contains("| microsoft teams") { Some("Teams") }
    else if starts("zoom meeting") { Some("Zoom") }
    else if t.contains("| discord") || starts("discord |") { Some("Discord") }
    else { None }
}

/// A listed program now: does it use the microphone, does it play.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen { pub exe: String, pub mic: bool, pub sound: bool }

/// Which program is in a call, and since when.
#[derive(Default, Debug)]
pub struct Tracker { waiting: Vec<(String, f64)>, call: Option<(String, f64)>, lost: Option<f64> }
impl Tracker {
    /// A call takes both directions: a voice message or dictation records without playing anything.
    pub fn step(&mut self, seen: &[Seen], now: f64, cfg: &Config) -> Option<(&str, f64)> {
        self.waiting.retain(|w| seen.iter().any(|s| s.mic && s.exe == w.0));
        for s in seen.iter().filter(|s| s.mic) {
            if !self.waiting.iter().any(|w| w.0 == s.exe) { self.waiting.push((s.exe.clone(), now)); }
        }
        if let Some((exe, _)) = &self.call {
            if seen.iter().any(|s| s.mic && s.exe == *exe) { self.lost = None; }
            else if now - *self.lost.get_or_insert(now) >= cfg.gone_secs { (self.call, self.lost) = (None, None); }
        }
        if self.call.is_none() {
            self.call = self.waiting.iter().find(|w| now - w.1 >= cfg.after_secs && seen.iter().any(|s| s.sound && s.exe == w.0)).cloned();
        }
        self.call.as_ref().map(|c| (c.0.as_str(), c.1))
    }
    /// The next moment something may change with no news from Windows.
    pub fn due(&self, now: f64, cfg: &Config) -> Option<f64> {
        let begins = self.call.is_none().then(|| self.waiting.iter().map(|w| w.1 + cfg.after_secs).filter(|t| *t > now).reduce(f64::min)).flatten();
        let ends = self.lost.map(|l| l + cfg.gone_secs);
        [begins, ends].into_iter().flatten().reduce(f64::min)
    }
}

/// What this program muted and has not yet given back. Written to disk first, so that even a crash is undone at the
/// next start. Device ids and exe names only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo { pub mics: Vec<String>, pub sounds: Vec<String> }

#[cfg(test)]
mod tests {
    use super::*;
    fn s(exe: &str, mic: bool, sound: bool) -> Seen { Seen { exe: exe.into(), mic, sound } }
    #[test] fn five_seconds_then_a_call_timed_from_the_start() {
        let (c, mut t) = (Config::default(), Tracker::default());
        let on = [s("slack.exe", true, true)];
        assert_eq!(None, t.step(&on, 10.0, &c));
        assert_eq!(Some(15.0), t.due(10.0, &c));
        assert_eq!(None, t.step(&on, 14.9, &c));
        assert_eq!(Some(("slack.exe", 10.0)), t.step(&on, 15.0, &c));
        assert_eq!(None, t.due(15.0, &c));
    }
    #[test] fn a_voice_message_is_no_call() {
        let (c, mut t) = (Config::default(), Tracker::default());
        for n in 0..60 { assert_eq!(None, t.step(&[s("whatsapp.exe", true, false)], n as f64, &c)); }
        assert_eq!(None, t.due(60.0, &c));   // nothing planned: waits for Windows' news
    }
    #[test] fn a_short_gap_is_not_the_end() {
        let (c, mut t) = (Config::default(), Tracker::default());
        let (on, off) = ([s("zoom.exe", true, true)], [s("zoom.exe", false, true)]);
        t.step(&on, 0.0, &c);
        t.step(&on, 6.0, &c);
        assert!(t.step(&off, 7.0, &c).is_some());
        assert_eq!(Some(11.0), t.due(7.0, &c));
        assert!(t.step(&on, 9.0, &c).is_some() && t.step(&off, 20.0, &c).is_some());
        assert_eq!(None, t.step(&off, 24.0, &c));
    }
    #[test] fn titles() {
        assert_eq!(Some("Google Meet"), web_call("Meet - abc-defg-hij - Google Chrome"));
        assert_eq!(Some("WhatsApp"), web_call("(2) WhatsApp - Google Chrome"));
        assert_eq!(Some("Slack"), web_call("Huddle: general - Team - Slack"));
        assert_eq!(None, web_call("How to meet people - Google Search"));
    }
    #[test] fn the_list() {
        let c = Config::default();
        assert!(c.find("Discord.exe").is_some() && c.find("Wispr Flow.exe").is_none());
        let c: Config = serde_json::from_str(r#"{"programs":[{"exe":"a.exe","name":"A"}]}"#).unwrap();
        assert!(c.after_secs == 5.0 && c.programs.len() == 1);
    }
}
