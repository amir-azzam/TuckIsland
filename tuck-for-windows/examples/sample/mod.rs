//! Made-up data for pictures.
use std::sync::Arc;
use chrono::{Duration, Local, NaiveDate, TimeZone};
use tuck::{bus::Image, core::clock::PlaybackClock, data::{self, *}, sys::{audio, control, lyrics, media, notify}, ui::app::*};

pub fn blot(a: (u8, u8, u8), b: (u8, u8, u8)) -> Image {
    let n = 96u32;
    let v = (0..n * n).flat_map(|i| { let t = ((i % n + i / n) as f32 / (2 * n) as f32).min(1.0); let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8; [m(a.2, b.2), m(a.1, b.1), m(a.0, b.0), 255] }).collect();
    Image { w: n, h: n, bgra: Arc::new(v) }
}

pub fn sample(app: &mut App) {
    let day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let now = day.and_hms_opt(18, 40, 0).unwrap();
    let local = |m: i64| Local.from_local_datetime(&(now - Duration::minutes(m))).unwrap();
    app.fixed = Some((now, 1_000_000));
    app.media = media::State { current: Some(media::Track { player_id: "Spotify.exe".into(), player: "Spotify".into(), title: "Northern Line".into(), artist: "Hollow Coast".into(), album: "Low Tide".into(),
        cover: Some(blot((240, 120, 60), (40, 50, 110))), playing: true, video: false, position: 101.0, duration: 254.0, at: None, can_seek: true, can_next: true, can_previous: true }),
        players: vec![media::Player { id: "Spotify.exe".into(), name: "Spotify".into(), playing: true }, media::Player { id: "Chrome".into(), name: "Chrome".into(), playing: false }] };
    app.play = PlaybackClock::default(); app.play.report("x", 101.0, false, 0.0);
    app.lyrics = lyrics::Lyrics { title: "Northern Line".into(), artist: "Hollow Coast".into(), lines: vec![(90.0, "A made-up line about the sea".into()), (100.0, "Another made-up line for the picture".into()), (110.0, "And the one that comes after".into())] };
    app.audio = audio::State { volume: 0.72, muted: false, apps: vec![audio::App { id: "1".into(), name: "Spotify".into(), volume: 0.8, muted: false }, audio::App { id: "2".into(), name: "Chrome".into(), volume: 0.45, muted: false }, audio::App { id: "3".into(), name: "Discord".into(), volume: 1.0, muted: true }],
        outputs: vec![audio::Output { id: "a".into(), name: "Speakers (Realtek Audio)".into(), current: true }, audio::Output { id: "b".into(), name: "Headphones".into(), current: false }], mic_muted: Some(false), mic_in_use: vec!["Discord".into()], camera_in_use: vec![], voice: None };
    app.wave = audio::Wave { bars: [0.9, 0.5, 0.7, 0.3], bass: 0.6 };
    app.control = control::State { wifi: Some(true), bluetooth: Some(true), airplane: Some(false), night_light: Some(false), dark_mode: true, network: Some("Home 5G".into()), power_mode: Some(control::PowerMode::Balanced), brightness: Some(0.55), battery: Some((78, false)), language: "EN".into(), vpns: vec![("Work".into(), false)], on_battery_saver: false, ..Default::default() };
    let net = |name: &str, bars, locked, known, connected, simple| control::Network { name: name.into(), bars, locked, known, connected, simple };
    app.control.networks = vec![net("Home 5G", 4, true, true, true, true), net("Joes-Router", 4, true, false, false, true), net("Cafe Nile", 3, false, false, false, true), net("Office", 2, true, true, false, true), net("University", 2, true, false, false, false), net("شبكة الجيران", 1, true, false, false, true)];
    let dev = |id: &str, name: &str, kind, connected, battery, switchable| control::Device { id: id.into(), name: name.into(), kind, connected, battery, switchable };
    app.control.devices = vec![dev("1", "soundcore Q20i", control::DeviceKind::Headphones, true, Some(80), true), dev("2", "JBL Flip 6", control::DeviceKind::Speaker, false, None, true), dev("3", "MX Master 3", control::DeviceKind::Mouse, false, Some(45), false), dev("4", "Galaxy S24", control::DeviceKind::Phone, false, None, false), dev("5", "Xbox Wireless Controller", control::DeviceKind::Gamepad, false, None, false)];
    let notice = |id, app: &str, title: &str, body: &str, m| notify::Notice { id, app_id: app.into(), app: app.into(), title: title.into(), body: body.into(), icon: Some(blot((90, 60, 200), (220, 90, 160))), at: local(m), old: false };
    app.notices = vec![notice(1, "Calendar", "Design review", "Starts in 10 minutes", 2), notice(2, "Slack", "Sara", "Can you send me the latest version when you have a moment? I want to show it in the call this evening.", 12), notice(3, "Firefox", "Download complete", "fedora-43-wallpapers.zip", 41), notice(4, "WhatsApp", "أحمد", "هتيجي النهارده؟", 65)];
    app.timers = Arc::new(timer::State { countdown: Some(timer::Countdown { label: "Tea".into(), total_ms: 1_800_000, run: timer::Run::Going(1_000_000 + 1_494_000) }),
        alarms: vec![timer::Alarm { id: 1, hour: 7, minute: 30, days: 0b0011111, on: true, label: "Work".into(), ..Default::default() }, timer::Alarm { id: 2, hour: 9, minute: 0, days: 0, on: false, label: "".into(), ..Default::default() }],
        reminders: vec![timer::Reminder { id: 1, text: "Call the bank".into(), at: now + Duration::minutes(80), rang: false }, timer::Reminder { id: 2, text: "اشتري لبن".into(), at: now + Duration::hours(15), rang: false }], ..Default::default() });
    let ev = |t: &str, h, len, link: Option<&str>| calendar::Event { title: t.into(), start: now + Duration::hours(h), end: Some(now + Duration::hours(h + len)), all_day: false, location: String::new(), link: link.map(Into::into), calendar: "Work".into() };
    app.calendar = calendar::State { events: Arc::new(vec![ev("Team call", 1, 1, Some("https://example.com/call")), ev("Dentist", 17, 1, None), ev("Project demo with the client", 44, 2, None)]), problems: vec![], loaded: Some(local(5)) };
    let sky = [weather::Sky::Clear, weather::Sky::PartlyCloudy, weather::Sky::Cloudy, weather::Sky::Rain, weather::Sky::Fog, weather::Sky::Storm, weather::Sky::Drizzle];
    app.weather = weather::State { offline: false, report: Some(weather::Report { place: weather::Place { name: "Cairo".into(), region: "Egypt".into(), lat: 30.0, lon: 31.2 }, now: weather::Current { temp: 17.4, feels: 16.2, sky: weather::Sky::PartlyCloudy, day: false, humidity: 58.0, wind: 14.0 },
        hours: (0..24).map(|i| weather::Hour { at: now + Duration::hours(i), temp: 17.0 - (i % 9) as f32 * 0.8, sky: sky[i as usize / 4 % 7], day: (12..23).contains(&i), rain_chance: (i * 7 % 60) as f32 }).collect(),
        days: (0..7).map(|i| weather::Day { date: day + Duration::days(i), min: 9.0 + i as f32 * 0.4, max: 18.0 + i as f32 * 0.7, sky: sky[i as usize], rain_chance: (i * 13 % 70) as f32, sunrise: None, sunset: None }).collect(), fetched: local(10) }) };
    app.downloads = data::downloads::State { active: vec![data::downloads::Download { name: "ubuntu-26.10.iso".into(), path: "C:/x.crdownload".into(), bytes: 1_450_000_000, bytes_per_second: 8_400_000.0, stalled: false }] };
    app.clip = vec![clip::Item { id: 3, content: clip::Content::Text("https://example.com/a/rather/long/address/that/does/not/fit/on/one/line".into()), at: local(1) }, clip::Item { id: 2, content: clip::Content::Image(blot((20, 160, 140), (10, 40, 90))), at: local(8) }, clip::Item { id: 1, content: clip::Content::Files(vec!["C:/Users/me/report.pdf".into(), "C:/Users/me/photo.jpg".into()]), at: local(30) }];
    app.notes = vec![notes::Note { id: 1, text: "Idea: Tuck waves when a download finishes".into(), created: local(100), changed: local(90) }, notes::Note { id: 2, text: "رقم العداد 48213".into(), created: local(3000), changed: local(2900) }];
    app.todo = vec![todo::Task { id: 1, text: "Pick a wallpaper".into(), done: true, created: local(400) }, todo::Task { id: 2, text: "Water the plants".into(), done: false, created: local(300) }, todo::Task { id: 3, text: "Write the release notes".into(), done: false, created: local(200) }, todo::Task { id: 4, text: "كلم المطبعة".into(), done: false, created: local(100) }];
    app.shelf = vec![shelf::Item { id: 1, path: "C:/Users/me/Desktop/contract-final.pdf".into() }, shelf::Item { id: 2, path: "C:/Users/me/Pictures/holiday.jpg".into() }];
    app.claude = vec![claude::Request { id: 1, tool: "Bash".into(), what: "cargo test --release".into(), description: "Run the test suite".into(), input: "{\n  \"command\": \"cargo test --release\"\n}".into(), cut: false, project: "tuck".into(), folder: "D:/code/tuck".into() }];
    for (i, n) in ["files", "chrome", "calendar", "editor", "spotify"].iter().enumerate() { app.icons.insert(n.to_string(), blot((60 + i as u8 * 40, 140, 220), (30, 60 + i as u8 * 30, 90))); }
}


/// A picture on grey, so the outline shows.
pub fn save(path: &str, (w, h, px): (u32, u32, Vec<u8>)) {
    let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| { let k = 255 - p[3] as u32; let f = |c: u8| (c as u32 + 90 * k / 255).min(255) as u8; [f(p[2]), f(p[1]), f(p[0])] }).collect();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}
