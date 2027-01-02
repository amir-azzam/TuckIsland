//! The command bar: text in, ranked answers out. The words around an answer ("Start timer") are the UI's, in its language.
use super::{apps::{self, App}, remind, util::{fold, percent}};
use chrono::NaiveDateTime;
use std::time::Duration;
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenApp { id: String, name: String },
    Timer { length: Duration, label: String },
    Pomodoro, Stopwatch,
    Reminder { text: String, at: NaiveDateTime },
    /// `answer` is ready to show and copy.
    Calculate { sum: String, answer: String },
    Todo(String), Note(String),
    Web { text: String, url: String },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit { pub action: Action, /** higher is better; the list is sorted already */ pub score: u32 }

/// The rest of the text when it begins with one of these words.
fn after<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    words.contains(&fold(first).trim_end_matches(':')).then(|| rest.trim())
}
/// Pure: `favourites` go first among equals. The web search is always last. Empty text: nothing.
pub fn find(text: &str, apps: &[App], favourites: &[String], now: NaiveDateTime) -> Vec<Hit> {
    let text = text.trim();
    if text.is_empty() || text.len() > 2000 { return vec![]; }
    let mut hits = vec![];
    let mut hit = |score, action| hits.push(Hit { action, score });
    if let Some(n) = calculate(text) { hit(200, Action::Calculate { sum: text.into(), answer: show(n) }); }
    const TIMER: [&str; 6] = ["timer", "countdown", "تايمر", "موقت", "مؤقت", "عداد"];
    if let Some(rest) = after(text, &TIMER) {
        if let Some((s, label)) = remind::timer_length(rest) { hit(190, Action::Timer { length: Duration::from_secs(s), label }); }
    } else if let Some((s, label)) = remind::timer_length(text).filter(|(_, l)| l.is_empty() && text.contains(char::is_alphabetic)) {
        hit(55, Action::Timer { length: Duration::from_secs(s), label });   // "25 min"
    }
    let low = fold(text);
    let begins = |words: &[&str]| low.chars().count() >= 3 && words.iter().any(|w| w.starts_with(&low));
    if begins(&["pomodoro", "بومودورو"]) { hit(90, Action::Pomodoro); }
    if begins(&["stopwatch", "ساعه ايقاف", "ستوب واتش"]) { hit(90, Action::Stopwatch); }
    for (words, make) in [(&["todo", "task", "مهمه"][..], Action::Todo as fn(String) -> Action), (&["note", "ملاحظه", "ملحوظه"], Action::Note)] {
        if let Some(rest) = after(text, words).filter(|r| !r.is_empty()) { hit(180, make(rest.into())); }
    }
    if let Some(w) = remind::parse(text, now).filter(|w| !w.past && !w.text.is_empty()) {
        // asked for by name, or only a time among other words
        let asked = after(text, &["remind", "reminder", "ذكرني", "فكرني", "تذكير", "ذكريني", "فكريني"]).is_some();
        hit(if asked { 195 } else { 85 }, Action::Reminder { text: w.text, at: w.at });
    }
    for (a, s) in apps::ranked(apps, text, 6) {
        hit(s + if favourites.contains(&a.id) { 5 } else { 0 }, Action::OpenApp { id: a.id.clone(), name: a.name.clone() });
    }
    let typed = (low.starts_with("https://") || low.starts_with("http://")) && !text.contains(char::is_whitespace);
    let url = if typed { text.to_string() } else { format!("https://www.google.com/search?q={}", percent(text)) };
    hit(if typed { 170 } else { 1 }, Action::Web { text: text.into(), url });
    hits.sort_by_key(|h| std::cmp::Reverse(h.score));
    hits
}

/// At most ten decimals, no trailing zeros.
fn show(n: f64) -> String {
    if n != 0.0 && !(1e-9..1e15).contains(&n.abs()) { return format!("{n:e}"); }
    let s = format!("{n:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
/// The answer to a sum ("12*(3+4)", "15% of 200"); None: not a sum.
pub fn calculate(text: &str) -> Option<f64> {
    let t = fold(text.trim().trim_end_matches('='));
    if t.len() > 200 { return None; }
    let t = t.replace(" of ", " * ").replace(" من ", " * ");
    let t: Vec<char> = t.chars().map(|c| match c { '×' => '*', '٪' => '%', '÷' => '/', '−' => '-', '٬' => ',', _ => c }).collect();
    let mut s = Sum { t, at: 0, deep: 0, did: false };
    let n = s.sum()?;
    s.space();
    (s.at == s.t.len() && s.did && n.is_finite()).then_some(n)
}
struct Sum { t: Vec<char>, at: usize, deep: u32, /** something was worked out: a bare number is no sum */ did: bool }
impl Sum {
    fn space(&mut self) { while self.t.get(self.at) == Some(&' ') { self.at += 1; } }
    fn eat(&mut self, any: &[char]) -> Option<char> { self.space(); let c = *self.t.get(self.at)?; any.contains(&c).then(|| { self.at += 1; c }) }
    fn sum(&mut self) -> Option<f64> {
        let mut a = self.product()?.0;
        while let Some(op) = self.eat(&['+', '-']) {
            let (mut b, percent) = self.product()?;
            if percent { b *= a; }   // 200 + 10% is 220
            a = if op == '+' { a + b } else { a - b };
            self.did = true;
        }
        Some(a)
    }
    /// (value, it is a percentage by itself)
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut percent) = self.power()?;
        while let Some(op) = self.eat(&['*', '/']) { let b = self.power()?.0; a = if op == '*' { a * b } else { a / b }; percent = false; self.did = true; }
        Some((a, percent))
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        self.deep += 1;
        if self.deep > 100 { return None; }
        let r = if self.eat(&['-']).is_some() { let (a, p) = self.power()?; (-a, p) } else if self.eat(&['+']).is_some() { self.power()? } else {
            let a = if self.eat(&['(']).is_some() { let a = self.sum()?; self.eat(&[')'])?; a } else { self.number()? };
            if self.eat(&['%']).is_some() { self.did = true; (a / 100.0, true) } else if self.eat(&['^']).is_some() { self.did = true; (a.powf(self.power()?.0), false) } else { (a, false) }
        };
        self.deep -= 1;
        Some(r)
    }
    fn number(&mut self) -> Option<f64> {
        self.space();
        let from = self.at;
        while self.t.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == ',') { self.at += 1; }
        let s: String = self.t[from..self.at].iter().collect();
        let mut groups = s.split('.').next()?.split(',');
        let first = groups.next()?;
        // a comma only between thousands
        if s.contains(',') && (first.is_empty() || first.len() > 3 || !groups.all(|g| g.len() == 3) || s.split('.').nth(1).is_some_and(|d| d.contains(','))) { return None; }
        s.replace(',', "").parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> NaiveDateTime { chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(15, 0, 0).unwrap() }
    fn apps() -> Vec<App> { ["Calculator", "Calendar", "Notepad", "Task Manager", "Python 3.12"].iter().map(|n| App { id: format!("id:{n}"), name: n.to_string() }).collect() }
    fn top(s: &str) -> Action { find(s, &apps(), &[], now()).remove(0).action }
    #[test] fn sums() {
        for (s, want) in [("12*(3+4)", "84"), ("2+2*3", "8"), ("15% of 200", "30"), ("200+10%", "220"), ("200 - 10%", "180"), ("0.1+0.2", "0.3"), ("2^3^2", "512"), ("-3+5", "2"), ("1,000*2", "2000"), ("10/4=", "2.5"), ("٢+٣", "5"), ("6×7", "42"), ("9÷3", "3"), ("15٪ من 200", "30"), ("1/3", "0.3333333333"), ("2--2", "4")] {
            assert_eq!(calculate(s).map(show).as_deref(), Some(want), "{s}");
        }
        for s in ["", "42", "1/0", "2+", "(2+3", "a+b", "1,00+1", "1.2.3+1", "+", "()", "%"] { assert_eq!(calculate(s), None, "{s}"); }
        assert_eq!(calculate(&"(".repeat(199)), None);
        assert_eq!(calculate(&"-".repeat(199)), None);
    }
    #[test] fn each_kind_comes_first_when_asked_for() {
        assert_eq!(top("timer 25"), Action::Timer { length: Duration::from_secs(1500), label: String::new() });
        assert_eq!(top("timer 10 min tea"), Action::Timer { length: Duration::from_secs(600), label: "tea".into() });
        assert_eq!(top("مؤقت 5 دقائق"), Action::Timer { length: Duration::from_secs(300), label: String::new() });
        assert!(matches!(top("remind me to call mum tomorrow 9:00"), Action::Reminder { text, .. } if text == "call mum"));
        assert!(matches!(top("فكرني أكلم ماما بكرة 9:00"), Action::Reminder { text, .. } if text == "أكلم ماما"));
        assert!(matches!(top("cal"), Action::OpenApp { name, .. } if name == "Calendar"));
        assert!(matches!(top("python 3.12"), Action::OpenApp { .. }));
        assert_eq!((top("todo buy milk"), top("note idea"), top("pomo"), top("stopw")), (Action::Todo("buy milk".into()), Action::Note("idea".into()), Action::Pomodoro, Action::Stopwatch));
        assert!(matches!(top("https://a.example/x"), Action::Web { url, .. } if url == "https://a.example/x"));
        assert!(matches!(top("5*5"), Action::Calculate { answer, .. } if answer == "25"));
    }
    #[test] fn favourites_first_web_last() {
        let h = find("cal", &apps(), &["id:Calculator".into()], now());
        assert!(matches!(&h[0].action, Action::OpenApp { name, .. } if name == "Calculator"));
        assert!(matches!(&h.last().unwrap().action, Action::Web { url, .. } if url == "https://www.google.com/search?q=cal"));
        assert!(find("  ", &apps(), &[], now()).is_empty());
    }
}
