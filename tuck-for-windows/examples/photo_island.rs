//! Pictures of the island's own states, drawn in memory. `photo_island <folder>`
mod sample;
use std::sync::Arc;
use tuck::{bus::Event, data::{settings::*, timer, Update}, sys::notify::Notice, ui::{app::App, gfx::Gfx, island::Island, window::{Input, Scene, H, W}}};
use windows::Win32::Foundation::HWND;

fn main() {
    let to = std::env::args().nth(1).expect("folder");
    for arabic in [false, true] {
        for name in ["quiet", "music", "timer", "notice", "long", "private", "paused", "alarm", "open", "left", "level", "both", "voice", "film", "film-timer", "film-left", "download", "charger", "headphones", "kept", "turn", "name", "below", "below-turn", "docked", "docked-music", "docked-timer", "docked-voice"] {
            let mut set = Settings { language: if arabic { Language::Ar } else { Language::En }, ..Default::default() };
            if name.starts_with("below") { set.dots = Dots::Bottom; }
            if name.ends_with("left") { set.position.side = Side::Left; }
            set.dock.on = name.starts_with("docked");
            let mut app = App::new(Arc::new(set), arabic);
            if name == "private" { let mut s = (*app.settings).clone(); s.notices.private = vec!["secret".into()]; app.settings = Arc::new(s); }
            sample::sample(&mut app);
            if name != "download" { app.downloads = Default::default(); }
            if !name.ends_with("timer") && name != "both" { app.timers = Default::default(); }
            if name != "paused" && !name.ends_with("music") && name != "open" && name != "both" && !name.starts_with("film") { app.media = Default::default(); app.audio.mic_in_use.clear(); }
            if name.ends_with("voice") { app.audio.voice = Some(tuck::sys::audio::Voice { id: "zapfast.exe".into(), name: "ZapFast".into() }); }
            if let (true, Some(t)) = (name.starts_with("film"), &mut app.media.current) { t.video = true; }
            let louder = tuck::sys::audio::State { volume: 0.45, ..app.audio.clone() };
            app.control.bluetooth = Some(true);
            app.control.devices = vec![tuck::sys::control::Device { id: "h".into(), name: "WH-1000XM5".into(), battery: Some(80), ..Default::default() }];
            let mut control = app.control.clone();
            let mut media = app.media.clone(); if let Some(t) = &mut media.current { t.playing = false; }
            let notice = app.notices[1].clone();
            let mut i = Island::new(app, None, HWND::default());
            let gfx = { let mut g = Gfx::offscreen(W, H, 1.5).unwrap(); g.rtl = arabic; g };
            let run = |i: &mut Island| for _ in 0..240 { if i.step(1.0 / 60.0) { gfx.begin(); i.draw(&gfx); gfx.present().unwrap(); } };
            run(&mut i);
            match name {
                "notice" => i.event(Event::Notice(Notice { old: false, app: "Slack".into(), title: "Omar Adel".into(), body: "Are we still on for tomorrow at 5?".into(), ..notice })),
                "long" => i.event(Event::Notice(Notice { old: false, app: "WhatsApp".into(), title: if arabic { "عمر عادل" } else { "Omar Adel" }.into(), body: if arabic { "يا باشا بخصوص ميعاد بكرة، أنا هتأخر شوية عشان عندي مشوار الصبح، فلو ينفع نخليها الساعة ستة بدل خمسة يبقى كده تمام أوي، وابعتلي العنوان تاني لو سمحت" } else { "Hey, about tomorrow: I will be a little late because of an errand in the morning, so if we can make it six instead of five that would be perfect. Send me the address again please." }.into(), ..notice })),
                "private" => i.event(Event::Notice(Notice { old: false, app: "WhatsApp".into(), app_id: "secret".into(), ..notice })),
                "paused" => i.event(Event::Media(media)),
                "level" => i.event(Event::Audio(louder)),
                "alarm" => i.event(Event::Data(Update::Rang(timer::Ring::Alarm(timer::Alarm { id: 1, hour: 7, minute: 30, label: "Work".into(), ..Default::default() })))),
                "charger" => { control.battery = control.battery.map(|b| (b.0, !b.1)); i.event(Event::Control(control)); }
                "headphones" => { control.devices[0].connected = true; i.event(Event::Control(control)); }
                "kept" => i.dropped(tuck::ui::window::Dropped::Files(vec!["C:/Users/me/Pictures/holiday.jpg".into()])),
                "turn" | "name" | "below" | "below-turn" => i.open(Some(Page::Notes)),
                "open" => { i.input(Input::Down, W / 2.0, 10.0); i.input(Input::Up, W / 2.0, 10.0); }
                _ => {}
            }
            run(&mut i);
            if name.ends_with("turn") || name == "name" || name == "below" {
                i.input(Input::Key(0x28), 0.0, 0.0);
                let t = std::time::Instant::now();
                while t.elapsed().as_millis() < if name.ends_with("turn") { 55 } else { 400 } { if i.step(1.0 / 60.0) { gfx.begin(); i.draw(&gfx); gfx.present().unwrap(); } }
            }
            // his chair, lamp and book take six seconds to arrive
            if name.starts_with("film") { let t = std::time::Instant::now(); while t.elapsed().as_secs_f64() < 6.5 { run(&mut i); std::thread::sleep(std::time::Duration::from_millis(25)); } }
            sample::save(&format!("{to}/{name}-{}.png", if arabic { "ar" } else { "en" }), gfx.pixels().unwrap());
        }
    }
}
