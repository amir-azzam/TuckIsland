use tiny_skia::Pixmap;
use tuck_island::core::calendar::{month_grid, month_heading, shift_month, YearMonth};
use tuck_island::core::collections::{classify_drop, DropAction};
use tuck_island::core::format::{format_clock_duration, relative_time};
use tuck_island::core::island::{Face, IslandState, MediaInfo, NotificationItem, PassingItem};
use tuck_island::core::spectrum::Spectrum;
use tuck_island::core::tokens::{Page, UtilityWidget};
use tuck_island::core::tuck::{is_video_app, Chan, FxKind, Tuck, TuckAnim, TuckCue};
use tuck_island::render::tuck_art::paint_tuck;
use tuck_island::render::ui::{FrameContext, Renderer};

#[test]
fn island_state_machine_transitions() {
    let mut s = IslandState::default();
    assert_eq!(s.face(), Face::Idle);

    s.toggle();
    assert_eq!(s.face(), Face::Page { page: Page::Home, floor: 0 });

    s.set_floor(1);
    assert_eq!(s.face(), Face::Page { page: Page::Home, floor: 1 });

    s.step_page(1);
    assert_eq!(s.face(), Face::Page { page: Page::Media, floor: 0 });

    s.close();
    assert_eq!(s.face(), Face::Idle);

    s.admit(
        PassingItem::Notice {
            id: "n1".into(),
            app: "Mail".into(),
            icon: "bell".into(),
            title: "Hello".into(),
            body: "World".into(),
        },
        1000,
    );
    assert!(matches!(s.face(), Face::Notice { .. }));

    s.settle(6000);
    assert_eq!(s.face(), Face::Idle);
}

#[test]
fn tuck_all_eleven_animations_stay_finite_and_sneak_peeks() {
    let mut tuck = Tuck::new();
    for anim in TuckAnim::ALL {
        tuck.reset();
        tuck.follow(Some(TuckCue::Fixed(anim)), false, true);
        tuck.advance_total(if anim == TuckAnim::Read { 5.8 } else { 2.0 });
        assert!(tuck.v(Chan::X).is_finite());
        assert!(tuck.v(Chan::Y).is_finite());
        assert!(tuck.hat[2].x.is_finite());
        assert!(tuck.hat[2].y.is_finite());
    }
    tuck.reset();
    tuck.follow(Some(TuckCue::Fixed(TuckAnim::Sneak)), false, true);
    tuck.advance_total(1.9);
    assert!(tuck.is_peeking());
    assert!(is_video_app("vlc.exe", "Movie.mkv", 0));
    assert!(!is_video_app("Spotify.exe", "Song.mp3", 180_000_000));
}

#[test]
fn tuck_new_year_clips_stay_in_the_pill_and_put_props_away() {
    for (anim, seconds, kind) in [
        (TuckAnim::Popper, 7.0, FxKind::Confetti),
        (TuckAnim::Sparkler, 7.6, FxKind::Ember),
        (TuckAnim::Firework, 7.4, FxKind::Bloom),
    ] {
        assert_eq!(TuckAnim::from_name(anim.name()), Some(anim));
        assert!(TuckAnim::ALL.contains(&anim));
        let mut tuck = Tuck::new();
        tuck.follow(Some(TuckCue::Fixed(anim)), false, true);
        let mut launched = false;
        for _ in 0..((seconds - 0.1) * 60.0) as usize {
            tuck.advance(1.0 / 60.0);
            launched |= tuck.fx.iter().any(|fx| fx.kind == kind);
            assert!(!tuck.is_peeking(), "{} left the pill at {}", anim.name(), tuck.t);
            assert!(tuck.fx.len() <= 16);
            for channel in [Chan::X, Chan::Y, Chan::S, Chan::Aim, Chan::Popper, Chan::Wand, Chan::Blaze] {
                assert!(tuck.v(channel).is_finite() && tuck.v(channel).abs() < 60.0);
            }
        }
        assert!(launched, "{} launched nothing", anim.name());
        for channel in [Chan::Popper, Chan::Wand, Chan::Blaze] {
            assert!(tuck.v(channel).abs() < 0.02, "{} kept a prop", anim.name());
        }
    }
}

#[test]
fn tuck_idle_adds_the_new_year_clips_from_dec_29_to_jan_5() {
    for (month, day) in [(12, 29), (12, 31), (1, 1), (1, 5)] {
        assert_eq!(TuckAnim::idle_cycle(month, day), &TuckAnim::NEW_YEAR_CYCLE);
    }
    for (month, day) in [(12, 28), (1, 6), (1, 29), (11, 30), (7, 1)] {
        assert_eq!(TuckAnim::idle_cycle(month, day), &TuckAnim::IDLE_CYCLE);
    }
    for (month, day, cycle) in [(6, 15, &TuckAnim::IDLE_CYCLE[..]), (12, 31, &TuckAnim::NEW_YEAR_CYCLE[..])] {
        let mut tuck = Tuck::new();
        tuck.set_today(month, day);
        tuck.follow(Some(TuckCue::Idle), true, true);
        let mut order = vec![tuck.anim];
        for _ in 0..125 * 60 {
            tuck.advance(1.0 / 60.0);
            if order.last() != Some(&tuck.anim) {
                order.push(tuck.anim);
            }
        }
        let played: Vec<TuckAnim> = order.into_iter().filter(|anim| *anim != TuckAnim::Breathe).collect();
        assert_eq!(&played[..cycle.len()], cycle);
    }
}

#[test]
fn tuck_new_year_effects_paint_only_inside_the_pill() {
    for (anim, key) in [(TuckAnim::Popper, 2.4), (TuckAnim::Sparkler, 2.5), (TuckAnim::Firework, 4.7)] {
        let mut tuck = Tuck::new();
        tuck.follow(Some(TuckCue::Fixed(anim)), false, true);
        tuck.advance_total(key);
        let mut pm = Pixmap::new(280, 100).unwrap();
        paint_tuck(&mut pm, &tuck, 6.0, 6.0, 128.0, 2.0);
        let mut sky = 0;
        for (i, pixel) in pm.pixels().iter().enumerate() {
            let (x, y) = (i % 280, i / 280);
            if !(12..268).contains(&x) || !(12..68).contains(&y) {
                assert_eq!(pixel.alpha(), 0, "{} painted outside at {x},{y}", anim.name());
            } else if x < 180 && pixel.alpha() > 0 {
                sky += 1;
            }
        }
        assert!(sky > 100, "{} painted {sky} pixels beside Tuck", anim.name());
    }
}

#[test]
fn collections_calendar_and_spectrum_work() {
    assert_eq!(format_clock_duration(1_500_000), "25:00");
    assert_eq!(relative_time(1000, 61_000), "1m ago");

    let ym = YearMonth { year: 2026, month: 12 };
    assert_eq!(month_heading(ym), "December 2026");
    assert_eq!(shift_month(ym, 1), YearMonth { year: 2027, month: 1 });
    assert_eq!(month_grid(ym, false, (2026, 12, 30)).len(), 42);

    assert!(matches!(
        classify_drop(&["C:\\Windows\\notepad.exe".into()], ""),
        Some(DropAction::PinApp { .. })
    ));
    assert!(matches!(
        classify_drop(&[], "https://github.com/amir-azzam/TuckIsland"),
        Some(DropAction::OpenLink { .. })
    ));
    assert!(matches!(
        classify_drop(&[], "rust tiny-skia"),
        Some(DropAction::SearchWeb { .. })
    ));
    assert!(classify_drop(&[], "javascript:alert(1)").is_none());

    let mut spec = Spectrum::new(48_000.0);
    let sine: Vec<f32> = (0..1024).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    let levels = spec.push_mono(&sine);
    assert!(levels.iter().all(|v| v.is_finite() && *v >= 0.25 && *v <= 1.0));
}

#[test]
fn renderer_produces_pixels_and_hit_zones() {
    let mut renderer = Renderer::new();
    let mut state = IslandState::default();
    let mut tuck = Tuck::new();
    tuck.advance_total(0.5);
    state.set_media(
        Some(MediaInfo {
            id: "s".into(),
            identity: "Spotify.exe".into(),
            title: "Track".into(),
            artist: "Artist".into(),
            playing: true,
            can_next: true,
            can_prev: true,
            can_seek: true,
            position_us: 10_000_000,
            length_us: 100_000_000,
            sampled_at_ms: 0,
        }),
        0,
    );
    state.utility = UtilityWidget::Timer;
    state.open_page(Page::Home, 1, true);
    let (w, h) = Renderer::surface_logical_size(&state);
    let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
    let ctx = FrameContext {
        now_ms: 1000,
        dt: tuck_island::core::calendar::unix_ms_to_utc_parts(1000),
        shown_month: YearMonth { year: 2026, month: 12 },
        wave_levels: [0.5, 0.8, 0.6],
        scale: 1.0,
        pad_x: 4.0,
        pad_y: 4.0,
    };
    let hits = renderer.render_into(&mut pm, &state, &tuck, &ctx);
    assert!(hits.len() >= 15);
    assert!(pm.data().iter().any(|&b| b > 0));
}

#[test]
fn earlier_notifications_are_listed_without_popping() {
    let item = |id: &str| NotificationItem {
        id: id.into(),
        app: "Mail".into(),
        title: "Hello".into(),
        body: "World".into(),
        icon: "bell".into(),
        at_ms: 0,
    };
    let mut s = IslandState::default();
    s.list_notification(item("1"));
    assert_eq!((s.notifications.len(), s.face()), (1, Face::Idle));
    s.push_notification(item("2"), 1000);
    assert_eq!(s.notifications.len(), 2);
    assert!(matches!(s.face(), Face::Notice { .. }));
}

#[cfg(windows)]
#[test]
fn arabic_and_missing_glyphs_are_drawn() {
    use tuck_island::render::text::{Align, FontAtlas, Weight};
    let fonts = FontAtlas::load_system();
    let ink = |text: &str, width: f32| {
        let mut pm = Pixmap::new(300, 40).unwrap();
        fonts.draw(&mut pm, text, 0.0, 4.0, width, 20.0, Weight::Regular, Align::Left, [255; 4]);
        let columns: Vec<usize> = pm.data().chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 40).map(|(i, _)| i % 300).collect();
        (columns.len(), columns.into_iter().max().unwrap_or(0))
    };
    let joined = fonts.measure("\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}", 20.0, Weight::Regular);
    let apart: f32 = "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}".chars().map(|c| fonts.measure(&c.to_string(), 20.0, Weight::Regular)).sum();
    assert!(joined < apart);
    assert!(ink("\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}", 280.0).0 > 20);
    let (_, right) = ink(&"\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} ".repeat(20), 100.0);
    assert!(right <= 100);
}

#[test]
fn skipping_works_when_the_track_length_is_unknown() {
    let track = |length_us: i64| MediaInfo {
        id: "player".into(),
        identity: "player".into(),
        title: "Live".into(),
        artist: String::new(),
        playing: false,
        can_next: true,
        can_prev: true,
        can_seek: length_us > 0,
        position_us: 60_000_000,
        length_us,
        sampled_at_ms: 0,
    };
    assert_eq!(track(0).skipped_position_us(0, 10), 70_000_000);
    assert_eq!(track(0).skipped_position_us(0, -10), 50_000_000);
    assert_eq!(track(0).skipped_position_us(0, -90), 0);
    assert_eq!(track(65_000_000).skipped_position_us(0, 10), 65_000_000);
}

#[test]
fn updater_semver_release_and_sha256_verification() {
    use tuck_island::core::updater::{
        is_allowed_download_url, is_newer_version, parse_https_url, parse_release_json,
        parse_sha256sums, sha256_hex, verify_sha256, WINDOWS_ASSET_NAME,
    };

    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert!(verify_sha256(
        b"abc",
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
    ));
    assert!(!verify_sha256(
        b"abd",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    ));

    assert!(is_newer_version("1.0.0", "v1.0.1"));
    assert!(is_newer_version("1.0.0", "v1.1.0"));
    assert!(is_newer_version("1.0.9", "v2.0.0"));
    assert!(!is_newer_version("1.1.0", "v1.1.0"));
    assert!(!is_newer_version("1.1.0", "v1.0.9"));
    assert!(!is_newer_version("1.0.0", "v1.1.0-beta.1"));

    assert!(is_allowed_download_url("https://github.com/amir-azzam/TuckIsland/releases/download/v1.1.0/tuck-island-windows-x86_64.exe"));
    assert!(is_allowed_download_url("https://objects.githubusercontent.com/some/path"));
    assert!(!is_allowed_download_url("http://github.com/amir-azzam/TuckIsland/releases/download/v1.1.0/a.exe"));
    assert!(!is_allowed_download_url("https://evil.example.com/a.exe"));
    assert_eq!(
        parse_https_url("https://api.github.com/repos/amir-azzam/TuckIsland/releases/latest"),
        Some(("api.github.com".to_string(), 443, "/repos/amir-azzam/TuckIsland/releases/latest".to_string()))
    );

    let json = concat!(
        "{",
        "\"tag_name\":\"v1.2.0\",",
        "\"draft\":false,",
        "\"prerelease\":false,",
        "\"assets\":[",
        "{\"name\":\"tuck-island-windows-x86_64.exe\",\"browser_download_url\":\"https://github.com/amir-azzam/TuckIsland/releases/download/v1.2.0/tuck-island-windows-x86_64.exe\"},",
        "{\"name\":\"SHA256SUMS.txt\",\"browser_download_url\":\"https://github.com/amir-azzam/TuckIsland/releases/download/v1.2.0/SHA256SUMS.txt\"}",
        "]",
        "}"
    );
    let parsed = parse_release_json(json, "1.0.0").expect("should find update");
    assert_eq!(parsed.tag, "v1.2.0");
    assert!(parse_release_json(json, "1.2.0").is_none());

    let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  tuck-island@amir-azzam.github.io.shell-extension.zip\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  tuck-island-windows-x86_64.exe\n";
    assert_eq!(
        parse_sha256sums(sums, WINDOWS_ASSET_NAME).as_deref(),
        Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
}

#[test]
fn entering_a_task_after_the_mouse_left_closes_the_card() {
    let mut s = IslandState::default();
    s.hover_enter(0);
    s.settle(1_000);
    s.open_page(Page::Utility, 0, false);
    s.type_todo('a');
    s.hover_leave(2_000);
    s.settle(10_000);
    assert!(s.open_page.is_some());
    assert!(s.submit_todo(10_000));
    s.settle(20_000);
    assert_eq!(s.open_page, None);
}

#[test]
fn entering_a_task_keeps_a_clicked_card_pinned() {
    let mut s = IslandState::default();
    s.open_page(Page::Utility, 0, true);
    s.type_todo('a');
    assert!(s.submit_todo(0));
    s.hover_leave(1_000);
    s.settle(20_000);
    assert_eq!(s.open_page, Some(Page::Utility));
}

#[cfg(windows)]
#[test]
fn do_not_disturb_stops_popups() {
    use tuck_island::platform::win32_notifications::pops_up;
    use windows::UI::Notifications::ToastNotificationMode;
    assert!(pops_up(false, ToastNotificationMode::Unrestricted));
    assert!(!pops_up(false, ToastNotificationMode::PriorityOnly));
    assert!(!pops_up(false, ToastNotificationMode::AlarmsOnly));
    assert!(!pops_up(true, ToastNotificationMode::Unrestricted));
}

#[cfg(windows)]
#[test]
fn a_paused_feed_reads_nothing_and_returns_without_popups() {
    use tuck_island::platform::win32_notifications::may_read;
    let mut first = false;
    assert!(may_read(false, &mut first) && !first);
    assert!(!may_read(true, &mut first));
    assert!(may_read(false, &mut first) && first);
}

#[cfg(windows)]
#[test]
fn clear_all_removes_only_the_listed_notifications() {
    use tuck_island::platform::win32_notifications::toast_ids;
    let mut s = IslandState::default();
    for id in 0..45 {
        s.list_notification(NotificationItem {
            id: id.to_string(),
            app: "App".into(),
            title: "Title".into(),
            body: String::new(),
            icon: "bell".into(),
            at_ms: id,
        });
    }
    let ids = toast_ids(&s.notifications);
    assert_eq!(ids.len(), 20);
    assert!(ids.iter().all(|&id| id >= 25));
}
