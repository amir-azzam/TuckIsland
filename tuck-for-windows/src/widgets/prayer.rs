//! Prayer times from api.aladhan.com for the city of the Weather page (or `widgets.prayer_place` in the settings). The service takes the
//! authority nearest to it. A month at a time, kept on disk: one request a month, no account.
use chrono::{Datelike, NaiveDate, NaiveTime};
use std::{path::Path, time::Duration};

/// Latitude and longitude.
pub type Place = (f64, f64);
pub const NAMES: [&str; 5] = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"];
pub type Days = Vec<(NaiveDate, [NaiveTime; 5])>;

pub fn read(json: &str) -> Days {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    v["data"].as_array().into_iter().flatten().filter_map(|d| {
        let date = NaiveDate::parse_from_str(d["date"]["gregorian"]["date"].as_str()?, "%d-%m-%Y").ok()?;
        let mut t = [NaiveTime::MIN; 5];
        // "05:12 (EET)"
        for (t, name) in t.iter_mut().zip(NAMES) { *t = NaiveTime::parse_from_str(d["timings"][name].as_str()?.split(' ').next()?, "%H:%M").ok()?; }
        Some((date, t))
    }).collect()
}

/// What is on disk already, for this day and the next; asks nobody.
pub fn kept(dir: &Path, today: NaiveDate, place: Option<Place>) -> Days {
    let Some(place) = place else { return vec![] };
    let of = |d: NaiveDate| std::fs::read_to_string(file(dir, place, d.year(), d.month())).map(|s| read(&s)).unwrap_or_default().into_iter().find(|p| p.0 == d);
    [Some(today), today.succ_opt()].into_iter().flatten().filter_map(of).collect()
}
/// Another place has files of its own.
fn file(dir: &Path, p: Place, year: i32, month: u32) -> std::path::PathBuf { dir.join(format!("prayers-{:.2}-{:.2}-{year}-{month:02}.json", p.0, p.1)) }
fn month(dir: &Path, p: Place, year: i32, month: u32) -> Days {
    let file = file(dir, p, year, month);
    if let Ok(s) = std::fs::read_to_string(&file) { let d = read(&s); if !d.is_empty() { return d; } }
    let url = format!("https://api.aladhan.com/v1/calendar/{year}/{month}?latitude={:.4}&longitude={:.4}", p.0, p.1);
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).tls_config(tls).build().into();
    let Some(text) = agent.get(&url).call().ok().and_then(|mut r| r.body_mut().read_to_string().ok()) else { return vec![] };
    let d = read(&text);
    if !d.is_empty() {
        let tmp = file.with_extension("tmp");
        if std::fs::write(&tmp, &text).is_ok() { let _ = std::fs::rename(&tmp, &file); }
    }
    d
}

/// This month and, on its last day, the next one too. Blocks while it asks: call it off the window's thread.
/// Empty: not on disk and no network.
pub fn around(dir: &Path, today: NaiveDate, p: Place) -> Days {
    let mut d = month(dir, p, today.year(), today.month());
    if let Some(t) = today.succ_opt() && t.month() != today.month() { d.extend(month(dir, p, t.year(), t.month())); }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_the_months_answer() {
        let j = r#"{"data":[{"date":{"gregorian":{"date":"31-12-2026"}},"timings":{"Fajr":"05:18 (EET)","Sunrise":"06:50 (EET)","Dhuhr":"11:57 (EET)","Asr":"14:46 (EET)","Maghrib":"17:05 (EET)","Isha":"18:28 (EET)"}}]}"#;
        let d = read(j);
        assert_eq!(d[0].0.to_string(), "2026-12-31");
        assert_eq!(d[0].1[4].to_string(), "18:28:00");
        assert!(read("not json").is_empty());
    }
}
