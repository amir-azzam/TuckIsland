//! A line for the day: our own words, a new one every morning, the same all day.
use chrono::{Datelike, NaiveDate};

const LINES: [&str; 42] = [
    "Start with the smallest piece", "Finish one thing before lunch", "Ask the question early", "Leave room for a walk", "Slow is still moving", "Write it down, then let it go",
    "The first draft may be bad", "Call someone you miss", "Tidy the desk, then begin", "One honest hour beats four busy ones", "Say no once today", "Drink some water first",
    "Do the hard one now", "Rest is part of the work", "Good enough, then better", "Notice what went well", "Keep the promise you made yourself", "Close three tabs",
    "Look out of the window", "Be easy on the people near you", "A short list is a kind list", "Try it the simple way", "Thank somebody by name", "Read a page before the phone",
    "Let one thing wait", "Begin again, it still counts", "Make it clear, not clever", "Stretch your back", "Send the message you keep putting off", "Less noise, more care",
    "Today only needs today", "Check it once more, then ship it", "Go to bed on time", "Learn one small thing", "Put the phone in another room", "Small steps, every day",
    "Listen to the end of the sentence", "Fix what you walk past", "Eat something good", "Give it ten quiet minutes", "Praise the effort you see", "End the day a little early",
];
pub fn of(day: NaiveDate) -> &'static str { LINES[day.num_days_from_ce().rem_euclid(LINES.len() as i32) as usize] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn another_one_every_day_and_none_twice() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let all: std::collections::HashSet<_> = (0..42).map(|n| of(d + chrono::TimeDelta::days(n))).collect();
        assert_eq!(all.len(), LINES.len());
        assert!(LINES.iter().all(|l| l.chars().count() <= 38));
    }
}
