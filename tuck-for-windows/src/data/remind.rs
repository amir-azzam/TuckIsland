//! Reminders in plain words, English and Arabic: "call mum tomorrow 9:00", "in 20 min", "بكرة 9:00", "بعد 20 دقيقة".
//! The cases come in part from Atoll's CalendarService.ParseWhen (MIT).
use super::util::fold;
use chrono::{Timelike, Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Weekday};
#[derive(Clone, Debug, PartialEq)]
pub struct When {
    pub at: NaiveDateTime,
    /// The words without the time.
    pub text: String,
    /// The time asked for has passed ("today 14:00" at 15:00): tell the user, don't add it.
    pub past: bool,
}

/// A piece of a word: letters, or a number with its `:` `.` `/` `-`. "9:00am" is two, "الساعة9" too.
struct Atom { s: String, word: usize, used: bool }
struct Words<'a> { words: Vec<&'a str>, atoms: Vec<Atom> }
impl<'a> Words<'a> {
    fn new(text: &'a str) -> Self {
        let words: Vec<&str> = text.split_whitespace().take(200).collect();
        let mut atoms: Vec<Atom> = vec![];
        for (word, w) in words.iter().enumerate() {
            let mut kind = None;
            for c in fold(w).trim_matches(|c: char| !c.is_alphanumeric()).replace("p.m", "pm").replace("a.m", "am").chars() {
                let k = if c.is_ascii_digit() || kind == Some(1) && ":./-".contains(c) { 1 } else if c.is_alphabetic() || c == '\'' { 2 } else { 3 };
                if k == 3 { kind = None; continue; }
                if kind == Some(k) { atoms.last_mut().unwrap().s.push(c); } else { atoms.push(Atom { s: c.into(), word, used: false }); }
                kind = Some(k);
            }
        }
        for a in &mut atoms { a.s.truncate(a.s.trim_end_matches([':', '.', '/', '-']).len()); }
        atoms.retain(|a| !a.s.is_empty());
        Self { words, atoms }
    }
    fn s(&self, i: usize) -> &str { self.atoms.get(i).map_or("", |a| &a.s) }
    fn is(&self, i: usize, any: &[&str]) -> bool { any.contains(&self.s(i)) }
    fn take(&mut self, from: usize, to: usize) { for a in &mut self.atoms[from..to] { a.used = true; } }
    fn free(&self, i: usize) -> bool { self.atoms.get(i).is_some_and(|a| !a.used) }
    /// The words no time was read from, as they were typed.
    fn rest(&self) -> String {
        let kept: Vec<&str> = self.words.iter().enumerate()
            .filter(|(i, _)| { let mut a = self.atoms.iter().filter(|a| a.word == *i).peekable(); a.peek().is_none() || a.any(|a| !a.used) })
            .map(|(_, w)| *w).collect();
        kept.join(" ").trim_matches([' ', ',', '.', '-', '،', ':']).to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit { Minutes(i64), Days(u64), Months(u32) }
/// (one of it, is it two of them by itself)
fn unit(s: &str) -> Option<(Unit, i64)> {
    use Unit::*;
    Some(match s {
        "m" | "min" | "mins" | "minute" | "minutes" | "دقيقه" | "دقايق" | "دقائق" | "د" => (Minutes(1), 1),
        "h" | "hr" | "hrs" | "hour" | "hours" | "ساعه" | "ساعات" | "س" => (Minutes(60), 1),
        "day" | "days" | "يوم" | "ايام" | "يوما" => (Days(1), 1),
        "week" | "weeks" | "اسبوع" | "اسابيع" => (Days(7), 1),
        "month" | "months" | "شهر" | "شهور" | "اشهر" => (Months(1), 1),
        "year" | "years" | "سنه" | "سنين" | "سنوات" => (Months(12), 1),
        "دقيقتين" => (Minutes(1), 2), "ساعتين" => (Minutes(60), 2), "يومين" => (Days(1), 2),
        "اسبوعين" => (Days(7), 2), "شهرين" => (Months(1), 2), "سنتين" => (Months(12), 2),
        _ => return None,
    })
}
fn number(s: &str) -> Option<f64> {
    if s.starts_with(|c: char| c.is_ascii_digit()) { return s.parse().ok().filter(|n| *n < 100_000.0); }
    Some(match s {
        "a" | "an" | "one" | "واحد" | "واحده" => 1.0, "two" | "اتنين" | "اثنين" => 2.0, "three" | "تلاته" | "ثلاثه" | "تلات" | "ثلاث" => 3.0,
        "four" | "اربعه" | "اربع" => 4.0, "five" | "خمسه" | "خمس" => 5.0, "six" | "سته" | "ست" => 6.0, "seven" | "سبعه" | "سبع" => 7.0,
        "eight" | "تمانيه" | "ثمانيه" | "تمن" | "ثماني" => 8.0, "nine" | "تسعه" | "تسع" => 9.0, "ten" | "عشره" | "عشر" => 10.0,
        "fifteen" => 15.0, "twenty" | "عشرين" => 20.0, "thirty" | "تلاتين" | "ثلاثين" => 30.0,
        _ => return None,
    })
}
/// Minutes in a part of an hour, by its word.
fn part(s: &str) -> Option<i64> { Some(match s { "half" | "نص" | "نصف" => 30, "quarter" | "ربع" => 15, "تلت" | "ثلث" => 20, _ => return None }) }

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Length { minutes: i64, seconds: i64, days: u64, months: u32 }
/// A length of time that begins at atom `i`: (it, the atom after it). "2 hours and 30 min", "نص ساعة", "ساعتين", "1h30".
fn length(w: &Words, mut i: usize) -> Option<(Length, usize)> {
    let mut l = Length::default();
    let mut end = None;
    loop {
        let start = i;
        if end.is_some() {
            if w.is(i, &["and", "و"]) { i += 1; }
            let s = w.s(i);
            // "an hour and a half", "ساعة ونص", "ساعة إلا ربع": only with an "and"
            let j = i + usize::from(s == "a");
            let joined = if i > start { Some(w.s(j)) } else { s.strip_prefix('و') };
            if let Some(m) = joined.and_then(part) { l.minutes += m; end = Some(j + 1); break; }
            if s == "الا" && let Some(m) = part(w.s(i + 1)) { l.minutes -= m; end = Some(i + 2); break; }
        } else if let Some(m) = part(w.s(i)) {
            // "half an hour", "a quarter of an hour", "نص ساعة"
            let mut j = i + 1;
            while w.is(j, &["of", "a", "an"]) { j += 1; }
            if matches!(unit(w.s(j)), Some((Unit::Minutes(60), 1))) { l.minutes += m; end = Some(j + 1); break; }
            return None;
        } else if w.is(i, &["a", "an"]) && part(w.s(i + 1)).is_some() { i += 1; continue; }
        let (n, u) = match number(w.s(i)) { Some(n) => (n, i + 1), None => (1.0, i) };
        let s = w.s(u);
        let s = if end.is_some() && u == i { s.strip_prefix('و').unwrap_or(s) } else { s };
        if matches!(s, "s" | "sec" | "secs" | "second" | "seconds" | "ثانيه" | "ثواني" | "ثوان") { l.seconds += n as i64; }
        else if let Some((unit, times)) = unit(s) {
            let whole = n.fract() == 0.0;
            match unit {
                Unit::Minutes(m) => l.seconds += (n * (m * times * 60) as f64).round() as i64,
                Unit::Days(d) if whole => l.days += n as u64 * d * times as u64,
                Unit::Months(m) if whole => l.months += n as u32 * m * times as u32,
                _ => return None,
            }
        } else if end.is_some() && u > i && l.seconds >= 3600 && l.seconds % 3600 == 0 && n < 60.0 && w.atoms[i].word == w.atoms[i - 1].word {
            l.minutes += n as i64;   // "1h30"
            end = Some(u);
            break;
        } else { break; }
        i = u + 1;
        end = Some(i);
    }
    l.seconds += l.minutes * 60;
    l.minutes = 0;
    end.filter(|_| l != Length::default() && l.seconds >= 0).map(|e| (l, e))
}
/// A length anywhere in the text, or a plain number of minutes: for "timer 25", "tea 1h 30m". (seconds, other words)
pub(super) fn timer_length(text: &str) -> Option<(u64, String)> {
    let mut w = Words::new(text);
    for i in 0..w.atoms.len() {
        if let Some((l, end)) = length(&w, i) && l.months == 0 && (number(w.s(i)).is_some() || part(w.s(i)).is_some() || i == 0) {
            let s = l.seconds as u64 + l.days * 86_400;
            if s == 0 { return None; }
            w.take(i, end);
            return Some((s, w.rest()));
        }
    }
    let i = (0..w.atoms.len()).find(|&i| w.s(i).starts_with(|c: char| c.is_ascii_digit()))?;
    let s = match w.s(i).split_once(':') {
        Some((m, s)) => m.parse::<u64>().ok()?.checked_mul(60)?.checked_add(s.parse().ok().filter(|s| *s < 60)?)?,
        None => (number(w.s(i))? * 60.0) as u64,
    };
    if s == 0 || s > 366 * 86_400 { return None; }
    w.take(i, i + 1);
    Some((s, w.rest()))
}

fn weekday(s: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match s {
        "monday" | "الاتنين" | "الاثنين" => Mon, "tuesday" | "التلات" | "الثلاثاء" | "الثلاثا" | "التلاتاء" => Tue, "wednesday" | "الاربع" | "الاربعاء" | "الاربعا" => Wed,
        "thursday" | "الخميس" => Thu, "friday" | "الجمعه" => Fri, "saturday" | "السبت" => Sat, "sunday" | "الاحد" | "الحد" => Sun,
        _ => return None,
    })
}
fn short_weekday(s: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match s { "mon" => Mon, "tue" | "tues" => Tue, "wed" => Wed, "thu" | "thur" | "thurs" => Thu, "fri" => Fri, "sat" => Sat, "sun" => Sun, _ => return None })
}
fn month(s: &str) -> Option<u32> {
    const EN: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    const AR: [&str; 12] = ["يناير", "فبراير", "مارس", "ابريل", "مايو", "يونيو", "يوليو", "اغسطس", "سبتمبر", "اكتوبر", "نوفمبر", "ديسمبر"];
    let i = EN.iter().position(|m| *m == s || s.len() == 3 && m.starts_with(s) || s == "sept" && *m == "september").or_else(|| AR.iter().position(|m| *m == s))?;
    Some(i as u32 + 1)
}
#[derive(Clone, Copy, PartialEq)]
enum Half { Am, Pm, /** "بالليل": evening, but 12 and the small hours are after midnight */ Night }
/// "am", "in the evening", "الصبح" at atom `i`: (which, how many atoms, the hour it means by itself).
fn half(w: &Words, i: usize) -> Option<(Half, usize, u32)> {
    let the = |i: usize| if w.is(i, &["in"]) && w.is(i + 1, &["the"]) { 2 } else if w.is(i, &["at", "this", "في"]) { 1 } else { 0 };
    if w.is(i, &["بعد"]) && w.is(i + 1, &["الظهر", "الضهر"]) { return Some((Half::Pm, 2, 15)); }
    let k = the(i);
    let one = match w.s(i + k) {
        "am" | "ص" if k == 0 => (Half::Am, 9),
        "pm" | "م" if k == 0 => (Half::Pm, 20),
        "morning" | "الصبح" | "صباحا" | "بالصبح" | "الصباح" => (Half::Am, 9),
        "afternoon" => (Half::Pm, 15), "evening" | "مساء" | "المسا" | "المساء" => (Half::Pm, 20),
        "الظهر" | "الضهر" | "ظهرا" => (Half::Pm, 12), "العصر" | "عصرا" => (Half::Pm, 16), "المغرب" => (Half::Pm, 18), "العشا" | "العشاء" => (Half::Pm, 20),
        "night" if k == 1 => (Half::Night, 21),
        "بالليل" | "بليل" | "ليلا" | "الليل" => (Half::Night, 21),
        _ => return None,
    };
    Some((one.0, k + 1, one.1))
}
fn on_half(h: u32, half: Half) -> Option<(u32, u64)> {
    Some(match half {
        _ if h > 23 || h == 0 || h > 12 && half == Half::Am => return None,
        _ if h > 12 => (h, 0),
        Half::Am => (h % 12, 0),
        Half::Pm => (h % 12 + 12, 0),
        Half::Night if h == 12 || h < 5 => (h % 12, 1),   // "12 بالليل": the midnight that ends the day
        Half::Night => (h + 12, 0),
    })
}
fn clock(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse().ok()?, if m.len() == 2 { m.parse().ok()? } else { return None });
    (h < 24 && m < 60).then_some((h, m))
}

/// None: no time in it that it is sure about.
pub fn parse(text: &str, now: NaiveDateTime) -> Option<When> {
    let now = now.with_nanosecond(0)?;
    let mut w = Words::new(text);
    // "remind me to ...", "فكرني ..."
    let lead = if w.is(0, &["remind"]) && w.is(1, &["me"]) { 2 } else if w.is(0, &["remind", "reminder", "ذكرني", "فكرني", "تذكير", "ذكريني", "فكريني"]) { 1 } else { 0 };
    w.take(0, lead);

    // the day
    let mut day: Option<NaiveDate> = None;
    let mut hour_alone = None;   // "tonight"
    let mut named: Option<(Weekday, bool)> = None;
    let mut after = None;        // atom after a day word: "tomorrow 9"
    let mut from: Option<(NaiveDateTime, bool)> = None;   // (after a length, only days)
    let mut i = lead;
    while i < w.atoms.len() {
        let (mut n, today) = (1, now.date());
        if day.is_none() && w.is(i, &["day"]) && w.is(i + 1, &["after"]) && w.is(i + 2, &["tomorrow"]) { n = 3; day = today.checked_add_days(Days::new(2)); }
        else if day.is_none() && w.is(i, &["بعد"]) && w.is(i + 1, &["بكره", "غد", "غدا", "بكرا"]) { n = 2; day = today.checked_add_days(Days::new(2)); }
        else if day.is_none() && w.is(i, &["tomorrow", "tmrw", "بكره", "بكرا", "غدا", "غد"]) { day = today.checked_add_days(Days::new(1)); }
        else if day.is_none() && w.is(i, &["today", "النهارده", "انهارده", "اليوم"]) { day = Some(today); }
        else if day.is_none() && w.is(i, &["tonight", "الليله", "الليلادي"]) { day = Some(today); hour_alone = Some((20, Half::Night)); }
        else if from.is_none() && w.is(i, &["in", "after", "بعد", "كمان", "within"]) && half(&w, i).is_none() && let Some((l, end)) = length(&w, i + 1) {
            n = end - i;
            let days = now.date().checked_add_months(Months::new(l.months))?.checked_add_days(Days::new(l.days))?;
            from = Some((days.and_time(now.time()).checked_add_signed(TimeDelta::try_seconds(l.seconds)?)?, l.seconds == 0));
        } else {
            let next = w.is(i, &["next", "on", "this", "يوم"]);
            let k = i + usize::from(next);
            let wd = weekday(w.s(k)).or_else(|| if next { short_weekday(w.s(k)) } else { None });
            if let (None, None, Some(d)) = (day, named, wd) {
                n = k + 1 - i;
                let coming = w.is(k + 1, &["الجاي", "القادم", "الجايه", "القادمه"]);
                n += usize::from(coming);
                named = Some((d, coming || w.is(i, &["next"])));
            } else { i += 1; continue; }
        }
        w.take(i, i + n);
        i += n;
        after = Some(i);
    }
    if named.is_some() && day.is_some() { return None; }

    // a date: "15/1", "15.1.2027", "2027-01-15", "15 jan", "jan 15", "15 يناير"
    let has_clock = w.atoms.iter().any(|a| !a.used && clock(&a.s).is_some()) || (0..w.atoms.len()).any(|i| number(w.s(i)).is_some() && w.is(i + 1, &["am", "pm", "ص", "م"]));
    if day.is_none() && named.is_none() && from.is_none() {
        for i in lead..w.atoms.len() {
            let on = i > 0 && w.is(i - 1, &["on", "يوم", "by"]);
            let plain = |s: &str| s.parse::<u32>().ok().filter(|_| s.len() <= 2);
            let (d, m, y, n) = if let Some(m) = month(w.s(i)) && let Some(d) = plain(w.s(i + 1)) { (d, m, w.s(i + 2), 2) }
                else if let Some(d) = plain(w.s(i)) && let Some(m) = month(w.s(i + 1)) { (d, m, w.s(i + 2), 2) }
                else {
                    let p: Vec<&str> = w.s(i).split(['/', '-', '.']).collect();
                    let v: Option<Vec<u32>> = p.iter().map(|x| x.parse().ok()).collect();
                    match (v.as_deref(), p.len()) {
                        (Some(&[y, m, d]), _) if p[0].len() == 4 => { day = Some(NaiveDate::from_ymd_opt(y as i32, m, d)?); w.take(i - usize::from(on), i + 1); after = Some(i + 1); break; }
                        (Some(&[d, m, y]), _) => { let y = if y < 100 { y + 2000 } else { y }; day = Some(NaiveDate::from_ymd_opt(y as i32, m, d)?); w.take(i - usize::from(on), i + 1); after = Some(i + 1); break; }
                        // two numbers alone may be a fraction or a version: only with "on" or a time beside them
                        (Some(&[d, m]), _) if on || has_clock && !w.s(i).contains('-') => (d, m, "", 1),
                        _ => continue,
                    }
                };
            let (d, m) = if m > 12 && d <= 12 { (m, d) } else { (d, m) };
            let year = (n == 2 && y.len() == 4).then(|| y.parse::<i32>().ok()).flatten();
            let n = n + usize::from(year.is_some());
            day = Some(match year {
                Some(y) => NaiveDate::from_ymd_opt(y, m, d)?,
                // this year's, or the next one that has it
                None => (0..5).filter_map(|k| NaiveDate::from_ymd_opt(now.year() + k, m, d)).find(|x| *x >= now.date())?,
            });
            w.take(i - usize::from(on), i + n);
            after = Some(i + n);
            break;
        }
    }

    // the time
    let mut time: Option<(u32, u32, u64)> = None;   // hour, minute, days more
    let mut either = false;                          // "at 5": am or pm, whichever comes first
    const AT: [&str; 4] = ["at", "الساعه", "ساعه", "@"];
    for i in lead..w.atoms.len() {
        if !w.free(i) { continue; }
        let at = i > 0 && w.free(i - 1) && w.is(i - 1, &AT);
        let begin = i - usize::from(at);
        if w.is(i, &["noon", "midday"]) { time = Some((12, 0, 0)); w.take(begin, i + 1); break; }
        if w.is(i, &["midnight"]) { time = Some((0, 0, 1)); w.take(begin, i + 1); break; }
        let dotted = |s: &str| { let (a, b) = s.split_once('.')?; if b.len() == 2 { clock(&format!("{a}:{b}")) } else { None } };
        let (h, m, sure) = if let Some((h, m)) = clock(w.s(i)) { (h, m, true) }
            else if let Some((h, m)) = dotted(w.s(i)).filter(|_| at || after == Some(i)) { (h, m, true) }
            else if let Some(h) = number(w.s(i)).filter(|h| h.fract() == 0.0 && *h < 24.0 && (w.s(i).len() <= 2 || at)) { (h as u32, 0, at || after == Some(i)) }
            else { continue };
        let mut end = i + 1;
        let mut m = m as i64;
        // "9 ونص", "9 إلا ربع"
        if sure && m == 0 {
            if let Some(p) = w.s(end).strip_prefix('و').and_then(part) { m = p; end += 1; }
            else if w.is(end, &["الا"]) && let Some(p) = part(w.s(end + 1)) { m = -p; end += 2; }
        }
        let which = half(&w, end);
        let Some(which) = which else {
            if !sure { continue; }
            either = at && day.is_none() && named.is_none() && from.is_none() && !w.s(i).contains([':', '.']) && (1..=12).contains(&h);
            let night = hour_alone.filter(|_| (1..=11).contains(&h)).and_then(|(_, half)| on_half(h, half));
            let (h, more) = night.unwrap_or((h, 0));
            time = Some(shift(h, m, more));
            w.take(begin, end);
            break;
        };
        let (h, more) = on_half(h, which.0)?;
        time = Some(shift(h, m, more));
        w.take(begin, end + which.1);
        break;
    }
    if time.is_none() && (day.is_some() || named.is_some()) {
        if let Some(i) = (lead..w.atoms.len()).find(|&i| w.free(i) && half(&w, i).is_some_and(|h| !w.is(i, &["am", "pm", "ص", "م"]) && w.free(i + h.1 - 1))) {
            let (_, n, h) = half(&w, i)?;
            time = Some((h, 0, 0));
            w.take(i, i + n);
        } else if let Some((h, _)) = hour_alone { time = Some((h, 0, 0)); }
    }

    let clock_of = |d: NaiveDate, (h, m, more): (u32, u32, u64)| Some(d.checked_add_days(Days::new(more))?.and_time(NaiveTime::from_hms_opt(h, m, 0)?));
    let at = if let Some((at, only_days)) = from {
        if day.is_some() || named.is_some() { return None; }
        match time { Some(t) if only_days => clock_of(at.date(), t)?, _ => at }
    } else if let Some((wd, next)) = named {
        let ahead = (wd.num_days_from_monday() + 7 - now.weekday().num_days_from_monday()) % 7;
        let t = time.unwrap_or((9, 0, 0));
        let first = clock_of(now.date() + Days::new(ahead.into()), t)?;
        if ahead == 0 && (next || first <= now) { first + Days::new(7) } else { first }
    } else if let Some(d) = day {
        clock_of(d, time.unwrap_or((9, 0, 0)))?
    } else {
        let t = time?;
        let first = clock_of(now.date(), t)?;
        if either {
            let base = now.date().and_time(NaiveTime::from_hms_opt(t.0 % 12, t.1, 0)?);
            (0..4).map(|k| base + TimeDelta::hours(12 * k)).find(|x| *x > now)?
        } else if first - TimeDelta::days(1) > now { first - TimeDelta::days(1) }   // "12 at night", said just after midnight
        else if first <= now { first + Days::new(1) } else { first }
    };
    let mut rest = w.rest();
    if lead > 0 {
        for p in ["to ", "about ", "that ", "ان ", "أن ", "اني ", "إني "] { if let Some(r) = rest.get(..p.len()).filter(|r| r.eq_ignore_ascii_case(p)).map(|r| r.len()) { rest.drain(..r); break; } }
    }
    Some(When { at, past: at <= now, text: rest })
}
fn shift(h: u32, m: i64, more: u64) -> (u32, u32, u64) {
    let all = (i64::from(h) * 60 + m).rem_euclid(1440);
    ((all / 60) as u32, (all % 60) as u32, more)
}

#[cfg(test)]
mod tests {
    use super::*;
    // a Tuesday, 15:00
    fn now() -> NaiveDateTime { NaiveDate::from_ymd_opt(2026, 12, 1).unwrap().and_hms_opt(15, 0, 0).unwrap() }
    fn read(s: &str) -> Option<String> { parse(s, now()).map(|w| w.at.format("%Y-%m-%d %H:%M").to_string()) }
    fn all(cases: &[(&str, &str)]) { for (s, want) in cases { assert_eq!(read(s).as_deref(), Some(*want), "{s}"); } }
    #[test] fn english() { all(&[
        ("in 20 min", "2026-12-01 15:20"), ("in 45min", "2026-12-01 15:45"), ("in 2 months", "2027-02-01 15:00"), ("in 3 days", "2026-12-04 15:00"),
        ("in 2 weeks", "2026-12-15 15:00"), ("in an hour", "2026-12-01 16:00"), ("in half an hour", "2026-12-01 15:30"), ("in 1h30m", "2026-12-01 16:30"),
        ("in 1 hour and 15 min", "2026-12-01 16:15"), ("in an hour and a half", "2026-12-01 16:30"), ("in 1.5 hours", "2026-12-01 16:30"), ("in 1 year", "2027-12-01 15:00"),
        ("in 2 days at 9:30", "2026-12-03 09:30"), ("in a quarter of an hour", "2026-12-01 15:15"), ("in 30 seconds", "2026-12-01 15:00"),
        ("tomorrow 9:00", "2026-12-02 09:00"), ("tomorrow 3pm", "2026-12-02 15:00"), ("tomorrow 9:30 am", "2026-12-02 09:30"), ("tomorrow at 9", "2026-12-02 09:00"),
        ("tomorrow 9.05", "2026-12-02 09:05"), ("day after tomorrow 8:00", "2026-12-03 08:00"), ("tomorrow", "2026-12-02 09:00"), ("tomorrow evening", "2026-12-02 20:00"),
        ("11 pm", "2026-12-01 23:00"), ("12 am", "2026-12-02 00:00"), ("12pm", "2026-12-02 12:00"), ("today 14:00", "2026-12-01 14:00"), ("14:00", "2026-12-02 14:00"), ("18:30", "2026-12-01 18:30"),
        ("tonight", "2026-12-01 20:00"), ("tonight at 9", "2026-12-01 21:00"), ("at 5", "2026-12-01 17:00"), ("at 2", "2026-12-02 02:00"), ("at noon", "2026-12-02 12:00"),
        ("friday 10am", "2026-12-04 10:00"), ("tuesday 16:00", "2026-12-01 16:00"), ("tuesday 14:00", "2026-12-08 14:00"), ("next tuesday 16:00", "2026-12-08 16:00"), ("on sun at 8", "2026-12-06 08:00"),
        ("15 jan 14:00", "2027-01-15 14:00"), ("Jan 15", "2027-01-15 09:00"), ("15/12 14:00", "2026-12-15 14:00"), ("on 15/12", "2026-12-15 09:00"), ("2027-01-05 8:00", "2027-01-05 08:00"), ("5/1/2027 8:00", "2027-01-05 08:00"),
        ("pick up 2 orders tomorrow at 9", "2026-12-02 09:00"), ("7 in the evening", "2026-12-01 19:00"),
    ]); }
    #[test] fn arabic() { all(&[
        ("بعد 20 دقيقة", "2026-12-01 15:20"), ("بعد ٢٠ دقيقة", "2026-12-01 15:20"), ("بعد ساعة", "2026-12-01 16:00"), ("بعد ساعتين", "2026-12-01 17:00"), ("بعد نص ساعة", "2026-12-01 15:30"),
        ("بعد نصف ساعة", "2026-12-01 15:30"), ("بعد ربع ساعة", "2026-12-01 15:15"), ("بعد ساعة ونص", "2026-12-01 16:30"), ("بعد ساعة وربع", "2026-12-01 16:15"), ("بعد ساعة إلا ربع", "2026-12-01 15:45"),
        ("كمان 10 دقايق", "2026-12-01 15:10"), ("بعد خمس دقائق", "2026-12-01 15:05"), ("بعد 3 أيام", "2026-12-04 15:00"), ("بعد يومين", "2026-12-03 15:00"), ("بعد أسبوع", "2026-12-08 15:00"), ("بعد ساعتين و 30 دقيقة", "2026-12-01 17:30"),
        ("بكرة 9:00", "2026-12-02 09:00"), ("بكره الساعة ٩", "2026-12-02 09:00"), ("غداً 9:00", "2026-12-02 09:00"), ("بعد بكرة 8:00", "2026-12-03 08:00"), ("بعد غد", "2026-12-03 09:00"),
        ("بكرة الصبح", "2026-12-02 09:00"), ("بكرة بالليل", "2026-12-02 21:00"), ("بكرة 5 العصر", "2026-12-02 17:00"), ("بكرة الساعة 9 ونص", "2026-12-02 09:30"), ("بكرة الساعة 9 إلا ربع", "2026-12-02 08:45"),
        ("النهاردة 6 مساءً", "2026-12-01 18:00"), ("الساعة 5", "2026-12-01 17:00"), ("الساعة 7 ص", "2026-12-02 07:00"), ("8 م", "2026-12-01 20:00"), ("3 بعد الظهر", "2026-12-02 15:00"), ("12 بالليل", "2026-12-02 00:00"),
        ("يوم الجمعة الساعة 10", "2026-12-04 10:00"), ("الأحد الجاي 10:00", "2026-12-06 10:00"), ("15 يناير 14:00", "2027-01-15 14:00"), ("بكرة الظهر", "2026-12-02 12:00"),
    ]); }
    #[test] fn does_not_guess() {
        for s in ["", "in 5 parrots", "someday", "on 31/2", "python 3.12", "buy 2 eggs", "1/2 cup of sugar", "windows 11", "call mum", "بعد الصلاة", "اشتري 3 عيش", "in the morning", "24/7", "99:99", "in 99999999999 days"] {
            assert_eq!(read(s), None, "{s}");
        }
    }
    #[test] fn the_words_without_the_time() {
        for (s, want) in [
            ("call mum tomorrow 3pm", "call mum"), ("Remind me to call Dr. Ali at 5", "call Dr. Ali"), ("18:30", ""), ("in 20 min buy bread, milk", "buy bread, milk"),
            ("pick up 2 orders tomorrow at 9", "pick up 2 orders"), ("كلم ماما بكرة 9:00", "كلم ماما"), ("فكرني أكلم أحمد بعد ساعة", "أكلم أحمد"), ("Meet at the café on friday at 10", "Meet at the café"),
        ] { assert_eq!(parse(s, now()).unwrap().text, want, "{s}"); }
        assert!(parse("today 14:00", now()).unwrap().past && !parse("18:30", now()).unwrap().past);
    }
    #[test] fn timer_lengths() {
        for (s, secs, label) in [("25", 1500, ""), ("25 min", 1500, ""), ("1h 30m tea", 5400, "tea"), ("tea 90s", 90, "tea"), ("5:30", 330, ""), ("half an hour", 1800, ""), ("10 دقائق شاي", 600, "شاي"), ("ساعة ونص", 5400, ""), ("2 hours", 7200, "")] {
            assert_eq!(timer_length(s), Some((secs, label.into())), "{s}");
        }
        for s in ["", "tea", "0", "0 min", "5:99"] { assert_eq!(timer_length(s), None, "{s}"); }
    }
    #[test] fn odd_text_never_panics() {
        for s in ["بعد", "in", "at", "الا", "in in in", "و", "9 الا", "remind me", "next", "on", "jan", "15", "٫٫٫", "9:", ":9", "a a a half", "in a", "1h30", "in 1h30", "\u{202e}9:00", "99999999999999999999 min", "in 1.5 days", "in 60000 years", "بعد 1.5 يوم"] { let _ = parse(s, now()); let _ = timer_length(s); }
    }
}
