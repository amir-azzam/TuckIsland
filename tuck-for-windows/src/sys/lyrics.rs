//! Timed lyrics from LRCLIB (free, no key). Off unless the user turns it on: it sends song titles to a website.
//! Searching, title cleaning and LRC reading translated from Atoll (MIT), see THIRD-PARTY-NOTICES.md.
use crate::{bus::{Bus, Event}, sys::helpers::log};
use serde::Deserialize;
use std::{collections::VecDeque, sync::{Mutex, OnceLock, mpsc}, time::{Duration, Instant}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics { pub title: String, pub artist: String, /** (seconds, line), rising; empty: none found */ pub lines: Vec<(f64, String)> }

struct Ask { bus: Bus, title: String, artist: String, album: String, duration: f64 }

/// Looks up in the background and sends `Event::Lyrics`. Keeps the last few songs.
/// `title` and `artist` come back exactly as given, to tell whose words they are. Only the newest question is answered
/// when several wait. Words without times count as none found.
pub fn find(bus: &Bus, title: &str, artist: &str, album: &str, duration: f64) {
    static ASK: OnceLock<Mutex<Option<mpsc::Sender<Ask>>>> = OnceLock::new();
    let ask = Ask { bus: bus.clone(), title: title.into(), artist: artist.into(), album: album.into(), duration };
    let tx = ASK.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let ok = crate::keep::keep("tuck-lyrics", move || work(&rx)).is_some();
        Mutex::new(ok.then_some(tx))
    });
    if let Some(tx) = &*tx.lock().unwrap_or_else(|p| p.into_inner()) { let _ = tx.send(ask); }
}

/// The line at this second.
pub fn line_at(l: &Lyrics, seconds: f64) -> Option<usize> { l.lines.partition_point(|x| x.0 <= seconds).checked_sub(1) }

const KEEP: usize = 20;
type Key = (String, String, i64);

fn work(rx: &mpsc::Receiver<Ask>) {
    let mut kept: VecDeque<(Key, Vec<(f64, String)>)> = VecDeque::new();
    let mut web = Web::new();
    while let Ok(mut a) = rx.recv() {
        while let Ok(newer) = rx.try_recv() { a = newer; }
        let key = (a.title.to_lowercase(), a.artist.to_lowercase(), (seconds(a.duration) / 2.0).round() as i64);
        let lines = match kept.iter().position(|k| k.0 == key) {
            Some(i) => kept[i].1.clone(),
            None => match web.look(&a) {
                Ok(l) => { kept.push_back((key, l.clone())); if kept.len() > KEEP { kept.pop_front(); } l }
                Err(e) => { log("lyrics: no answer from the website", format_args!("{e}")); vec![] }   // not kept: asked again next time
            },
        };
        a.bus.send(Event::Lyrics(Lyrics { title: a.title, artist: a.artist, lines }));
    }
}
fn seconds(d: f64) -> f64 { if d.is_finite() && d > 0.0 { d.min(86400.0) } else { 0.0 } }

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Record { duration: Option<f64>, synced_lyrics: Option<String>, artist_name: Option<String> }

struct Web { agent: ureq::Agent, wait_until: Option<Instant> }
impl Web {
    fn new() -> Self {
        let c = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).https_only(true).tls_config(crate::data::util::tls())
            .http_status_as_error(false).user_agent("Tuck").build();
        Self { agent: c.into(), wait_until: None }
    }

    fn look(&mut self, a: &Ask) -> Result<Vec<(f64, String)>, &'static str> {
        let duration = seconds(a.duration);
        // a song with an album comes from a music player: its " - " is part of the name, not "Artist - Song"
        let mut names = vec![clean(&a.artist, &a.title, a.album.trim().is_empty())];
        let whole = clean(&a.artist, &a.title, false);
        if whole != names[0] { names.push(whole); }
        for (artist, title) in &names {
            if title.is_empty() { continue }
            if !artist.is_empty() && duration > 0.0 {
                let d = duration.round().to_string();
                let mut q = vec![("track_name", title.as_str()), ("artist_name", artist), ("duration", &d)];
                if !a.album.trim().is_empty() { q.push(("album_name", a.album.trim())); }
                if let Some(r) = self.get::<Record>("https://lrclib.net/api/get", &q)? && let Some(l) = lines_of(&r) { return Ok(l) }
            }
            let main = main_artist(artist);
            let free = format!("{main} {title}");
            let mut searches = vec![];
            if !main.is_empty() { searches.push((vec![("track_name", title.as_str()), ("artist_name", main)], None)); }
            searches.push((vec![("q", free.trim())], (!main.is_empty()).then_some(main)));
            // by the title alone: players spell an artist differently from LRCLIB; the length and the artist must still fit
            if !main.is_empty() && duration > 0.0 { searches.push((vec![("track_name", title)], Some(main))); }
            for (q, artist) in searches {
                let Some(found) = self.get::<Vec<Record>>("https://lrclib.net/api/search", &q)? else { continue };
                if let Some(l) = pick_best(&found, duration, artist).and_then(|i| lines_of(&found[i])) { return Ok(l) }
            }
        }
        Ok(vec![])
    }

    /// None: the website has nothing for it.
    fn get<T: serde::de::DeserializeOwned>(&mut self, url: &str, q: &[(&str, &str)]) -> Result<Option<T>, &'static str> {
        if self.wait_until.is_some_and(|t| Instant::now() < t) { return Err("asked to wait") }
        let mut r = self.agent.get(url).query_pairs(q.iter().copied()).call().map_err(|_| "network")?;
        match r.status().as_u16() {
            200 => r.body_mut().with_config().limit(4 << 20).read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).map(Some).ok_or("unreadable"),
            429 => {
                let s = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(60u64);
                self.wait_until = Instant::now().checked_add(Duration::from_secs(s.clamp(5, 3600)));
                Err("asked to wait")
            }
            500.. => Err("server"),
            _ => Ok(None),
        }
    }
}

fn lines_of(r: &Record) -> Option<Vec<(f64, String)>> { r.synced_lyrics.as_deref().map(parse_lrc).filter(|l| !l.is_empty()) }

/// The first result with timed words, within 2 s of this length when it is known, by this artist when one is asked for.
fn pick_best(found: &[Record], duration: f64, artist: Option<&str>) -> Option<usize> {
    found.iter().position(|r| {
        let d = r.duration.unwrap_or(0.0);
        r.synced_lyrics.as_ref().is_some_and(|s| !s.is_empty())
            && !(duration > 0.0 && d > 0.0 && (d - duration).abs() > 2.0)
            && artist.is_none_or(|a| same_artist(r.artist_name.as_deref().unwrap_or(""), a))
    })
}

/// "[mm:ss.xx]text" (also [mm:ss:xx] and [mm:ss]), several stamps on one line, tags like [ar:…] skipped;
/// [offset:+250] moves every line earlier by 250 ms.
fn parse_lrc(lrc: &str) -> Vec<(f64, String)> {
    let (mut out, mut offset) = (vec![], 0.0);
    for raw in lrc.lines() {
        let (mut rest, mut text, mut stamps) = (raw, String::new(), vec![]);
        while let Some(i) = rest.find('[') {
            text.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            let Some(j) = after.find(']') else { rest = &rest[i..]; break };
            let tag = after[..j].trim();
            if let Some(t) = stamp(tag) { stamps.push(t); rest = &after[j + 1..]; }
            else {
                if let Some((k, v)) = tag.split_once(':') && k.trim().eq_ignore_ascii_case("offset") { offset = v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0) / 1000.0; }
                text.push('['); rest = after;
            }
        }
        text.push_str(rest);
        let text = text.trim();
        out.extend(stamps.into_iter().map(|t| (t, text.to_string())));
    }
    if offset != 0.0 { for l in &mut out { l.0 = (l.0 - offset).max(0.0); } }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}
fn stamp(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    if m.is_empty() || !m.bytes().all(|c| c.is_ascii_digit()) || !s.starts_with(|c: char| c.is_ascii_digit()) { return None }
    if !s.bytes().all(|c| c.is_ascii_digit() || c == b'.' || c == b':') { return None }
    Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.replacen(':', ".", 1).parse::<f64>().ok()?)
}

/// What players put around a song's name, taken away: "(Official Video)", "(feat. X)", "[Explicit]", " - Remastered",
/// " | Label", emoji. `split`: "Artist - Song" titles (YouTube in a browser) become artist and song.
fn clean(artist: &str, title: &str, split: bool) -> (String, String) {
    let title = no_emoji(title);
    let title = match title.find(" | ") { Some(i) if i > 0 => &title[..i], _ => &title };
    let title = without_junk_brackets(title);
    let mut title = title.trim();
    if let Some((i, rest)) = last_dash(title) && VERSIONS.iter().any(|v| rest.to_lowercase().contains(v)) { title = title[..i].trim(); }
    let mut artist = no_emoji(artist);
    if let Some(a) = artist.trim().strip_suffix(" - Topic") { artist = a.to_string(); }
    if split && let Some((i, len)) = first_dash(title) {
        let (l, r) = (title[..i].trim(), title[i + len..].trim());
        if !l.is_empty() && !r.is_empty() { return (spaces(l), spaces(r)) }
    }
    (spaces(&artist), spaces(title))
}
const VERSIONS: [&str; 9] = ["remaster", "live", "version", "edit", "mix", "mono", "stereo", "acoustic", "demo"];
/// In brackets anywhere / only as the first word.
const JUNK: [&str; 15] = ["official", "video", "audio", "lyric", "clip", "клип", "visualizer", "visualiser", "remaster", "4k", "كليب", "فيديو", "كلمات", "حصري", "رسمي"];
const JUNK_WORDS: [&str; 2] = ["mv", "hd"];
const JUNK_FIRST: [&str; 9] = ["prod", "produced", "explicit", "ost", "саундтрек", "feat", "ft", "featuring", "при"];

fn without_junk_brackets(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find(['(', '[']) {
        let inner = &rest[i + 1..];
        let Some(j) = inner.find([')', ']']) else { break };
        let l = inner[..j].to_lowercase();
        let mut words = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        let junk = JUNK.iter().any(|w| l.contains(w)) || l.starts_with("из к/ф") || l.starts_with("из фильма") || l.starts_with("из сериала")
            || words.clone().next().is_some_and(|w| JUNK_FIRST.contains(&w)) || words.any(|w| JUNK_WORDS.contains(&w));
        out.push_str(if junk { rest[..i].trim_end() } else { &rest[..i + 1 + j + 1] });
        rest = &inner[j + 1..];
    }
    out + rest
}
/// A dash with spaces on both sides: where, and its length.
fn first_dash(s: &str) -> Option<(usize, usize)> { [" - ", " – ", " — "].iter().filter_map(|d| s.find(d).map(|i| (i, d.len()))).min() }
fn last_dash(s: &str) -> Option<(usize, &str)> { s.rfind(" - ").map(|i| (i, &s[i + 3..])) }
fn spaces(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }
fn no_emoji(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c as u32, 0x1F000.. | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0xA9 | 0xAE | 0x2122)).collect()
}

fn main_artist(a: &str) -> &str {
    let l = a.to_lowercase();
    if l.len() != a.len() { return a.split(',').next().unwrap_or(a).trim() }   // positions would not fit
    let cut = [",", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " x ", " & "].iter().filter_map(|s| l.find(s)).filter(|i| *i > 0 && a.is_char_boundary(*i)).min();
    a[..cut.unwrap_or(a.len())].trim()
}

/// One artist is the other, ignoring case, spaces and punctuation, and Cyrillic against Latin spelling.
fn same_artist(a: &str, b: &str) -> bool {
    let n = |s: &str| s.to_lowercase().replace('ё', "е").chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let within = |x: &str, y: &str| !x.is_empty() && !y.is_empty() && (x.contains(y) || y.contains(x));
    let (x, y) = (n(a), n(b));
    within(&x, &y) || within(&latin(&x), &latin(&y))
}
fn latin(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        out.push_str(match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' | 'ґ' => "g", 'д' => "d", 'е' | 'э' => "e", 'є' => "ye", 'ж' => "zh", 'з' => "z",
            'и' | 'і' => "i", 'ї' => "yi", 'й' | 'ы' => "y", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p",
            'р' => "r", 'с' => "s", 'т' => "t", 'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "sch",
            'ъ' | 'ь' => "", 'ю' => "yu", 'я' => "ya",
            _ => { out.push(c); continue }
        });
    }
    out.replace("kh", "h").replace('j', "y").replace('x', "ks")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(v: &[(f64, &str)]) -> Vec<(f64, String)> { v.iter().map(|x| (x.0, x.1.to_string())).collect() }
    fn rec(d: f64, synced: bool, artist: &str) -> Record { Record { duration: Some(d), synced_lyrics: synced.then(|| "[00:01.00]a".into()), artist_name: Some(artist.into()) } }

    #[test] fn reads_stamps_and_text() {
        assert_eq!(l(&[(12.5, "Hello"), (62.03, "World")]), parse_lrc("[00:12.50]Hello\n[01:02.03] World  \n"));
        assert_eq!(l(&[(5.25, "a"), (7.0, "b")]), parse_lrc("[00:05:25]a\n[00:07]b"));
        assert_eq!(l(&[(10.0, "refrain"), (30.0, "chorus"), (50.0, "refrain")]), parse_lrc("[00:30.00]chorus\n[00:10.00][00:50.00]refrain\n"));
    }
    #[test] fn skips_tags_keeps_gaps() {
        assert_eq!(l(&[(1.0, ""), (2.0, "x")]), parse_lrc("[ar:Someone]\n[ti:Song]\nno stamp here\n[00:01.00]\n[00:02.00]x\r\n"));
        assert_eq!(l(&[(1.0, "[Chorus] la")]), parse_lrc("[00:01.00][Chorus] la"));
        assert!(parse_lrc("").is_empty() && parse_lrc("just words\nmore [ words").is_empty());
    }
    #[test] fn offset_moves_lines() {
        assert_eq!(9.5, parse_lrc("[offset:+500]\n[00:10.00]a")[0].0);
        assert_eq!(10.25, parse_lrc("[offset:-250]\n[00:10.00]a")[0].0);
        assert_eq!(0.0, parse_lrc("[offset:1000]\n[00:00.20]a")[0].0);
    }
    #[test] fn finds_the_line_being_sung() {
        let x = Lyrics { lines: l(&[(10.0, "a"), (20.0, "b"), (30.0, "c")]), ..Default::default() };
        assert_eq!([None, Some(0), Some(0), Some(1), Some(2)], [5.0, 10.0, 19.99, 20.0, 500.0].map(|t| line_at(&x, t)));
        assert_eq!(None, line_at(&Lyrics::default(), 5.0));
    }
    #[test] fn picks_timed_words_of_the_right_length_and_artist() {
        let r = [rec(180.0, true, "A"), rec(211.0, false, "A"), rec(213.4, true, "Би-2")];
        assert_eq!(Some(2), pick_best(&r, 212.0, None));
        assert_eq!(None, pick_best(&r, 300.0, None));
        assert_eq!(Some(0), pick_best(&r, 0.0, None));
        assert_eq!(Some(2), pick_best(&r, 212.0, Some("би 2")));
        assert_eq!(None, pick_best(&r, 212.0, Some("Сплин")));
    }
    #[test] fn cleans_what_players_add() {
        for (a, t, wa, wt) in [
            ("Баста", "Сансара (prod. by Beatz)", "Баста", "Сансара"), ("A", "Song [Explicit]", "A", "Song"),
            ("Артист", "Песня (из к/ф Брат)", "Артист", "Песня"), ("Канал", "Би-2 — Полковнику никто не пишет", "Би-2", "Полковнику никто не пишет"),
            ("Channel", "Artist – Song (Official Video)", "Artist", "Song"), ("Artist", "Song (feat. Other)", "Artist", "Song"),
            ("Artist - Topic", "Song - Remastered 2011", "Artist", "Song"), ("Artist", "Song (Prodigy Cover)", "Artist", "Song (Prodigy Cover)"),
            ("Artist", "Love (Ostrich)", "Artist", "Love (Ostrich)"), ("Artist 🔥", "🔥 Song 🔥", "Artist", "Song"),
            ("Rotana", "عمرو دياب - تملي معاك (فيديو كليب)", "عمرو دياب", "تملي معاك"), ("NCS", "X - Y | NCS Release", "X", "Y"),
        ] { assert_eq!((wa.to_string(), wt.to_string()), clean(a, t, true), "{t}"); }
        assert_eq!("Left - Right", clean("A", "Left - Right", false).1);
    }
    #[test] fn artists() {
        assert!(same_artist("Анна Асти", "ANNA ASTI") && same_artist("Ёлка", "Елка") && !same_artist("Баста", "Каста") && !same_artist("", "Баста"));
        assert_eq!(["Drake", "Drake", "AC/DC", "X"], [main_artist("Drake, Future"), main_artist("Drake feat. X"), main_artist("AC/DC"), main_artist("X")]);
    }
}
