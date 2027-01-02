//! Reads the calendars set up in Tuck and prints how many events came, never what they are.
use tuck::{bus::{self, Event}, data::{self, Update, calendar::Calendar}};
fn main() {
    let dir = data::default_dir();
    let (bus, inbox) = bus::channel();
    let set = serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("settings.json")).unwrap()).ok().and_then(|v| serde_json::from_value::<Vec<data::settings::CalendarLink>>(v["calendars"].clone()).ok()).unwrap_or_default();
    let c = Calendar::start(bus, &dir);
    println!("can sign in: {}, calendars: {}", c.can_sign_in(), set.len());
    c.set_links(set);
    let began = std::time::Instant::now();
    while began.elapsed().as_secs() < 40 {
        for e in inbox.drain() { if let Event::Data(Update::Calendar(s)) = e {
            let now = chrono::Local::now().naive_local();
            println!("answer after {:.1} s: {} events, {} still to come, {} today, {} in the next 7 days, {} with a call link; problems: {:?}", began.elapsed().as_secs_f32(), s.events.len(), s.upcoming(now).count(), s.on(now.date()).count(),
                s.upcoming(now).filter(|e| e.start < now + chrono::TimeDelta::days(7)).count(), s.events.iter().filter(|e| e.link.is_some()).count(), s.problems.iter().map(|p| p.1).collect::<Vec<_>>());
            return;
        } }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    println!("no answer in 40 s");
}
