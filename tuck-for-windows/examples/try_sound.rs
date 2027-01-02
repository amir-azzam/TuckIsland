//! Tries the sound side on this computer. `cargo run --example try_sound`: starts everything, prints what comes for
//! 20 s and exercises the methods; whatever it changes it puts back within a second. The user's music is never touched.
//!   `lyrics`  looks a few songs up      `leak [seconds] [audio|media]`  reopens everything many times and counts handles and memory
//!   `steady [seconds] [audio|media]`  one long-lived pair of services, many changes a second, counted the same way
//!   `tone SECONDS`  (used by the others) a quiet tone from a process of its own, for the wave and the volume per app
//!   `voice`  a program that counts as a messaging app dings, speaks with pauses and falls silent (its exe name: the
//!   environment variable TUCK_TEST_VOICE, else tuck_voice_test.exe; the exe is this one, copied to a temp folder)
//!   `watch [seconds]`  prints voice notes of the real messaging apps as they come   `speak ON OFF ON ... `  (used by `voice`) ms
//!   `outputs` also switches to another output and back   `players`  two silent players of our own, driven through
//!   Media: choosing, pause, next, seek, late covers, empty timelines   `player ID`  (used by it) one of them
use std::{f32::consts::TAU, io::{BufRead, Write}, process::{Child, Command, Stdio}, sync::mpsc, thread::sleep, time::{Duration, Instant}};
use tuck::{bus::{self, Event, Inbox}, sys::{audio::{self, Audio}, lyrics, media::{self, Media}}};
use windows::{core::{HSTRING, factory, w}, Foundation::{TimeSpan, TypedEventHandler}, Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference},
    Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsTimelineProperties},
    Win32::{Media::Audio::*, System::{Com::*, ProcessStatus::*, Threading::*, WinRT::ISystemMediaTransportControlsInterop}, UI::{Shell::SetCurrentProcessExplicitAppUserModelID, WindowsAndMessaging::*}}};

fn ms(n: u64) { sleep(Duration::from_millis(n)); }
struct Tone(Child);
impl Tone { fn new(s: u32) -> Self { Self(Command::new(std::env::current_exe().unwrap()).args(["tone", &s.to_string()]).spawn().unwrap()) } }
impl Drop for Tone { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }

/// 100 Hz in beats of half a second, at 2 % loudness.
fn tone(seconds: u32) -> windows::core::Result<()> { hum(seconds as f32, |t| 0.02 * (1.0 - t % 0.5 / 0.2).max(0.0)) }
/// Sound and silence by turns, in one open stream.
fn speak(turns: &[u32]) -> windows::core::Result<()> {
    hum(turns.iter().sum::<u32>() as f32 / 1000.0, |t| { let mut at = 0.0; for (i, d) in turns.iter().enumerate() { at += *d as f32 / 1000.0; if t < at { return if i % 2 == 0 { 0.015 } else { 0.0 } } } 0.0 })
}
fn hum(seconds: f32, loud: impl Fn(f32) -> f32) -> windows::core::Result<()> { unsafe {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let c: IAudioClient = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, wBitsPerSample: 32, nBlockAlign: 8, nAvgBytesPerSec: 384000, cbSize: 0 };
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &f, None)?;
    let (r, size): (IAudioRenderClient, u32) = (c.GetService()?, c.GetBufferSize()?);
    c.Start()?;
    let (mut n, end) = (0u64, Instant::now() + Duration::from_secs_f32(seconds));
    while Instant::now() < end {
        let free = size - c.GetCurrentPadding()?;
        if free > 0 {
            let out = std::slice::from_raw_parts_mut(r.GetBuffer(free)? as *mut f32, free as usize * 2);
            for p in out.chunks_exact_mut(2) {
                p.fill(loud((n as f64 / 48000.0) as f32) * (TAU * 100.0 * (n % 48000) as f32 / 48000.0).sin()); n += 1;
            }
            r.ReleaseBuffer(free, 0)?;
        }
        ms(20);
    }
    c.Stop()
} }

fn show(e: &Event, t: Instant) {
    let s = t.elapsed().as_secs_f32();
    match e {
        Event::Media(m) => {
            println!("{s:6.2} media: players {:?}", m.players.iter().map(|p| (&p.id, &p.name, p.playing)).collect::<Vec<_>>());
            if let Some(c) = &m.current {   // the words themselves are the user's: only their length
                println!("       {} | title {} artist {} album {} letters | playing {} video {} | {:.1}/{:.1} s, seek {} | cover {:?}", c.player, c.title.chars().count(), c.artist.chars().count(),
                    c.album.chars().count(), c.playing, c.video, c.position, c.duration, c.can_seek, c.cover.as_ref().map(|i| (i.w, i.h, i.bgra.len() == (i.w * i.h * 4) as usize)));
            }
        }
        Event::Audio(a) => println!("{s:6.2} audio: {:.2} muted {} | apps {:?} | outputs {:?} | mic muted {:?} used by {:?}, camera {:?}", a.volume, a.muted,
            a.apps.iter().map(|x| (&x.id, &x.name, x.volume, x.muted)).collect::<Vec<_>>(), a.outputs.iter().map(|o| (&o.name, o.current)).collect::<Vec<_>>(), a.mic_muted, a.mic_in_use, a.camera_in_use),
        Event::Lyrics(l) => println!("{s:6.2} lyrics: {} lines for a title of {} letters, first at {:?} s", l.lines.len(), l.title.chars().count(), l.lines.first().map(|x| x.0)),
        _ => {}
    }
}

struct Seen { audio: audio::State, media: media::State, t: Instant }
impl Seen {
    fn take(&mut self, i: &Inbox) { for e in i.drain() { show(&e, self.t); match e { Event::Audio(a) => self.audio = a, Event::Media(m) => self.media = m, _ => {} } } }
    fn wait(&mut self, i: &Inbox, what: &str, f: impl Fn(&Self) -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(1500) { self.take(i); if f(self) { println!("  OK   {what} ({} ms)", t.elapsed().as_millis()); return true } ms(5); }
        println!("  FAIL {what}"); false
    }
}
fn near(a: f32, b: f32) -> bool { (a - b).abs() < 0.015 }

fn try_all(switch: bool) {
    let (bus, inbox) = bus::channel();
    let mut s = Seen { audio: Default::default(), media: Default::default(), t: Instant::now() };
    let (audio, media) = (Audio::start(bus.clone()), Media::start(bus.clone()));
    println!("start returned after {:?}", s.t.elapsed());
    ms(1500); s.take(&inbox);

    println!("-- volume, mute, microphone (each put back)");
    let was = s.audio.clone();
    if !was.outputs.is_empty() {
        let v = if was.volume > 0.5 { was.volume - 0.04 } else { was.volume + 0.04 };
        audio.set_volume(v); s.wait(&inbox, "volume changed", |s| near(s.audio.volume, v));
        audio.set_volume(was.volume); s.wait(&inbox, "volume back", |s| near(s.audio.volume, was.volume));
        audio.set_muted(!was.muted); s.wait(&inbox, "mute changed", |s| s.audio.muted != was.muted);
        audio.set_muted(was.muted); s.wait(&inbox, "mute back", |s| s.audio.muted == was.muted);
    }
    if let Some(m) = was.mic_muted && was.mic_in_use.is_empty() {
        audio.set_mic_muted(!m); s.wait(&inbox, "microphone mute changed", |s| s.audio.mic_muted == Some(!m));
        audio.set_mic_muted(m); s.wait(&inbox, "microphone mute back", |s| s.audio.mic_muted == Some(m));
    }

    println!("-- the wave and a program's own volume, with a tone of our own");
    audio.listen(true); ms(400);
    let still = peak(&audio, 600);
    let tone = Tone::new(9);
    let id = "try_sound.exe";
    s.wait(&inbox, "the tone's program appears", |s| s.audio.apps.iter().any(|a| a.id == id));
    ms(1500);
    println!("  wave before the tone {still:.2?}, with it {:.2?} (bass, highest bar 1..4, steps a second)", peak(&audio, 2000));
    let app = |s: &Seen| s.audio.apps.iter().find(|a| a.id == id).cloned().unwrap_or_default();
    let start = app(&s);
    audio.set_app_volume(id, 0.3); s.wait(&inbox, "its volume changed", |s| near(app(s).volume, 0.3));
    audio.set_app_muted(id, true); s.wait(&inbox, "it is muted", |s| app(s).muted);
    audio.set_app_volume(id, start.volume); audio.set_app_muted(id, start.muted); s.wait(&inbox, "both back", |s| app(s) == start);
    drop(tone);
    s.wait(&inbox, "it is gone after it ended", |s| s.audio.apps.iter().all(|a| a.id != id));

    if switch {
        println!("-- another output and back");
        // choosing an output moves calls too: only where both were the same before can all be put back
        let one = unsafe { (|| { let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let id = |r| e.GetDefaultAudioEndpoint(eRender, r).and_then(|d| d.GetId()).map(|p| p.to_hstring());
            windows::core::Result::Ok(id(eMultimedia)? == id(eCommunications)? && id(eMultimedia)? == id(eConsole)?) })() }.unwrap_or(false);
        if let (true, Some(now), Some(other)) = (one, was.outputs.iter().find(|o| o.current), was.outputs.iter().find(|o| !o.current)) {
            audio.set_output(&other.id); s.wait(&inbox, "switched", |s| s.audio.outputs.iter().any(|o| o.current && o.id == other.id));
            audio.set_output(&now.id); s.wait(&inbox, "back", |s| s.audio.outputs.iter().any(|o| o.current && o.id == now.id));
            let tone = Tone::new(4); ms(1500); println!("  wave after it, with the tone: {:.2?}", peak(&audio, 1500)); drop(tone);
        } else { println!("  not tried: one output only, or calls go to another one"); }
    }
    media.choose("no such player"); audio.set_output("no such output"); audio.set_app_volume("no such program", 0.5); audio.set_app_muted("no such program", false);
    audio.listen(false); ms(300); println!("  off: {:?}", audio.wave());

    while s.t.elapsed() < Duration::from_secs(20) { s.take(&inbox); ms(50); }
    println!("volume at the end {:.2} (was {:.2}), muted {} (was {})", s.audio.volume, was.volume, s.audio.muted, was.muted);
}
/// The highest of bass and the four bars, and how often they moved.
fn peak(a: &Audio, time: u64) -> [f32; 6] {
    let (mut p, mut last, mut moved, t) = ([0f32; 6], a.wave(), 0, Instant::now());
    while t.elapsed() < Duration::from_millis(time) {
        let w = a.wave();
        if w != last { moved += 1; last = w; }
        p[0] = p[0].max(w.bass);
        for i in 0..4 { p[i + 1] = p[i + 1].max(w.bars[i]); }
        ms(4);
    }
    p[5] = moved as f32 * 1000.0 / time as f32; p
}

/// A silent player of our own, told what to report by lines on its input.
fn player(id: &str) -> windows::core::Result<()> { unsafe {
    SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id))?;
    let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("Tuck test player"), WS_OVERLAPPED, 0, 0, 1, 1, None, None, None, None)?;
    let c: SystemMediaTransportControls = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?.GetForWindow(h)?;
    let (tx, rx) = mpsc::channel::<String>();
    let (a, b) = (tx.clone(), tx.clone());
    c.ButtonPressed(&TypedEventHandler::<SystemMediaTransportControls, windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>::new(move |_, e| {
        let _ = a.send(match e.ok()?.Button()? { Button::Play => "play", Button::Pause => "pause", Button::Next => "song The next one|B||music", Button::Previous => "song The one before|C||music", _ => "" }.into()); Ok(()) }))?;
    c.PlaybackPositionChangeRequested(&TypedEventHandler::<SystemMediaTransportControls, windows::Media::PlaybackPositionChangeRequestedEventArgs>::new(move |_, e| {
        let _ = b.send(format!("seek {}", e.ok()?.RequestedPlaybackPosition()?.ticks() as f64 / 1e7)); Ok(()) }))?;
    std::thread::spawn(move || { for l in std::io::stdin().lock().lines().map_while(|l| l.ok()) { let _ = tx.send(l); } let _ = tx.send("quit".into()); });
    c.SetIsEnabled(true)?; c.SetIsPlayEnabled(true)?; c.SetIsPauseEnabled(true)?; c.SetIsNextEnabled(true)?; c.SetIsPreviousEnabled(true)?;
    let u = c.DisplayUpdater()?;
    let time = |p: f64, d: f64| { let t = SystemMediaTransportControlsTimelineProperties::new()?; let s = |v: f64| TimeSpan::from_ticks((v * 1e7) as i64);
        t.SetStartTime(s(0.0))?; t.SetEndTime(s(d))?; t.SetMinSeekTime(s(0.0))?; t.SetMaxSeekTime(s(d))?; t.SetPosition(s(p))?; c.UpdateTimelineProperties(&t) };
    let mut length = 0.0;
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        let Ok(l) = rx.recv_timeout(Duration::from_millis(10)) else { continue };
        let (what, rest) = l.split_once(' ').unwrap_or((&l, ""));
        let n: Vec<f64> = rest.split(' ').filter_map(|v| v.parse().ok()).collect();
        match what {
            "play" => c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?,
            "pause" => c.SetPlaybackStatus(MediaPlaybackStatus::Paused)?,
            "song" => {
                let v: Vec<&str> = rest.split('|').collect();
                if v[3] == "video" { u.SetType(MediaPlaybackType::Video)?; u.VideoProperties()?.SetTitle(&v[0].into())?; }
                else { u.SetType(MediaPlaybackType::Music)?; let m = u.MusicProperties()?; m.SetTitle(&v[0].into())?; m.SetArtist(&v[1].into())?; m.SetAlbumTitle(&v[2].into())?; }
                u.Update()?;
            }
            "cover" => {
                let (w, h) = (n[0] as u32, n[1] as u32);
                let mut b = b"BM".to_vec();
                for v in [54 + w * h * 4, 0, 54, 40, w, h, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { b.extend(v.to_le_bytes()); }
                b.extend([40u8, 80, (w % 251) as u8, 255].repeat((w * h) as usize));
                let s = InMemoryRandomAccessStream::new()?;
                let d = DataWriter::CreateDataWriter(&s.GetOutputStreamAt(0)?)?;
                d.WriteBytes(&b)?; d.StoreAsync()?.join()?; d.Close()?;
                u.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&s)?)?; u.Update()?;
            }
            "time" => { if n[1] > 0.0 { length = n[1]; } time(n[0], n[1])? }
            "seek" => time(n[0], length)?,
            "quit" => return Ok(()),
            _ => {}
        }
    }
} }
struct Player(Child);
impl Player {
    fn new(id: &str) -> Self { Self(Command::new(std::env::current_exe().unwrap()).args(["player", id]).stdin(Stdio::piped()).spawn().unwrap()) }
    fn say(&mut self, l: &str) { let _ = writeln!(self.0.stdin.as_mut().unwrap(), "{l}"); }
}
impl Drop for Player { fn drop(&mut self) { drop(self.0.stdin.take()); let _ = self.0.wait(); } }

fn players() {
    let (bus, inbox) = bus::channel();
    let mut s = Seen { audio: Default::default(), media: Default::default(), t: Instant::now() };
    let media = Media::start(bus.clone());
    ms(600); s.take(&inbox);
    if s.media.players.iter().any(|p| p.playing) { println!("the user's own player plays: not now"); return }
    const ONE: &str = "Tuck.Test.One"; const TWO: &str = "Tuck.Test.chrome";   // the second passes for a browser
    let cur = |s: &Seen| s.media.current.clone().unwrap_or_default();
    let at = |s: &Seen| { let c = s.media.current.clone().unwrap_or_default(); c.position + if c.playing { c.at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 } };
    let mut one = Player::new(ONE);
    one.say("song First song|A|Album|music"); one.say("cover 800 600"); one.say("time 30 200"); one.say("play");
    s.wait(&inbox, "the player is shown, playing, cover 400x300", |s| { let c = cur(s); c.player_id == ONE && c.title == "First song" && c.album == "Album" && c.playing && !c.video && c.cover.is_some_and(|i| (i.w, i.h) == (400, 300) && i.bgra[..4] == [40, 80, 47, 255]) });
    s.wait(&inbox, "position about 30 s of 200, can seek", |s| (at(s) - 30.0).abs() < 1.6 && cur(s).duration == 200.0 && cur(s).can_seek);
    one.say("time 0 0"); ms(700); s.take(&inbox);
    println!("  {}   an empty timeline is ignored ({:.1} of {:.0})", if cur(&s).duration == 200.0 && at(&s) > 30.0 { "OK" } else { "FAIL" }, at(&s), cur(&s).duration);
    media.seek(120.0); s.wait(&inbox, "sought to 120 s", |s| (at(s) - 120.0).abs() < 1.0);
    ms(800); s.take(&inbox); println!("  {}   still there after its own report ({:.1})", if (at(&s) - 120.8).abs() < 1.0 { "OK" } else { "FAIL" }, at(&s));
    media.toggle(); s.wait(&inbox, "paused", |s| !cur(s).playing);
    let stopped = at(&s); ms(900); s.take(&inbox);
    println!("  {}   stands still while paused", if (at(&s) - stopped).abs() < 0.3 { "OK" } else { "FAIL" });
    media.toggle(); s.wait(&inbox, "plays again", |s| cur(s).playing);
    println!("  {}   from where it stood ({:.1}, was {stopped:.1})", if (at(&s) - stopped).abs() < 0.5 { "OK" } else { "FAIL" }, at(&s));
    media.next(); s.wait(&inbox, "next song", |s| cur(s).title == "The next one");
    one.say("time 0 180"); s.wait(&inbox, "with its own length", |s| cur(s).duration == 180.0 && at(s) < 1.5);
    media.previous(); s.wait(&inbox, "previous song, the clock not jumping", |s| cur(s).title == "The one before" && at(s) < 2.0);
    ms(700); one.say("cover 300 300"); s.wait(&inbox, "its late cover", |s| cur(s).cover.is_some_and(|i| i.w == 300));

    let mut two = Player::new(TWO);
    two.say("song A clip|Channel||music"); two.say("cover 640 360"); two.say("time 5 100"); two.say("play");
    s.wait(&inbox, "a second player is listed, the first stays", |s| s.media.players.iter().filter(|p| p.playing).count() == 2 && cur(s).player_id == ONE);
    ms(4000);   // a player just commanded stays shown for 4 s
    one.say("pause"); s.wait(&inbox, "the first paused by itself: the second is followed", |s| cur(s).player_id == TWO);
    s.wait(&inbox, "a browser's wide cover with no album is video", |s| cur(s).title == "A clip" && cur(s).video);
    media.choose(ONE); s.wait(&inbox, "the first chosen, though paused", |s| cur(s).player_id == ONE && !cur(s).playing);
    ms(3000); s.take(&inbox); println!("  {}   and kept", if cur(&s).player_id == ONE { "OK" } else { "FAIL" });
    drop(one); s.wait(&inbox, "it quit: back to the second", |s| cur(s).player_id == TWO);
    let n = { ms(4000); inbox.drain() }; println!("  {} events in 4 s of plain playing", n.len());
    drop(two); s.wait(&inbox, "all quit: no player of ours", |s| s.media.players.iter().all(|p| !p.id.starts_with("Tuck.Test")) && !cur(s).player_id.starts_with("Tuck.Test"));
}

fn weight() -> (u32, usize, usize) { unsafe {
    let (mut h, mut m) = (0, PROCESS_MEMORY_COUNTERS_EX::default());
    let _ = GetProcessHandleCount(GetCurrentProcess(), &mut h);
    let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32);
    (h, m.PrivateUsage / 1024, processes_threads())
} }
fn processes_threads() -> usize { unsafe {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return 0 };
    let mut e = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
    let (mut n, mut more) = (0, Thread32First(s, &mut e).is_ok());
    while more { n += (e.th32OwnerProcessID == GetCurrentProcessId()) as usize; more = Thread32Next(s, &mut e).is_ok(); }
    let _ = windows::Win32::Foundation::CloseHandle(s); n
} }
fn leak(seconds: u64, only: &str) {
    let round = || { let (bus, inbox) = bus::channel(); let (a, m) = ((only != "media").then(|| Audio::start(bus.clone())), (only != "audio").then(|| Media::start(bus.clone())));
        let ear = |on| if let Some(a) = &a { a.listen(on) }; ear(true); ms(250); ear(false); ear(true); ms(50); inbox.drain().len() + { drop(a); drop(m); 0 } };
    let say = |n: u32, t: Instant| { ms(1500); let (h, k, th) = weight(); println!("{:5.1} s, {n} rounds: {h} handles, {k} KB private, {th} threads", t.elapsed().as_secs_f32()); };
    let t = Instant::now();
    let mut p = Player::new("Tuck.Test.Leak");
    p.say("song Leak test|Tuck|Album|music"); p.say("cover 600 600"); p.say("time 5 200"); p.say("play");
    say(0, t);
    let (mut n, mut events) = (0, 0);
    let mut next = 4;
    while t.elapsed() < Duration::from_secs(seconds) { p.say(&format!("song Leak test {n}|Tuck|Album|music")); events += round(); n += 1; if t.elapsed().as_secs() >= next { say(n, t); next += 10; } }
    ms(6000); say(n, t);
    println!("{events} events");
}
/// One long-lived pair of services, fed ten changes a second: songs, covers, pauses, sounds that come and go.
fn steady(seconds: u64, only: &str) {
    let (bus, inbox) = bus::channel();
    let (a, m) = ((only != "media").then(|| Audio::start(bus.clone())), (only != "audio").then(|| Media::start(bus.clone())));
    if let Some(a) = &a { a.listen(true); }
    let mut p = Player::new(&format!("Tuck.Test.Steady{only}"));
    let (t, mut n, mut events, mut next, mut least) = (Instant::now(), 0u32, 0, 5, usize::MAX);
    while t.elapsed() < Duration::from_secs(seconds) {
        n += 1;
        p.say(&format!("song Steady {n}|Tuck|Album|music")); p.say(&format!("cover {} 500", 300 + n % 200)); p.say(&format!("time {} 200", n % 200)); p.say(if n % 3 == 0 { "pause" } else { "play" });
        if n % 20 == 0 && a.is_some() { let t = Tone::new(1); ms(200); drop(t); }
        ms(40); events += inbox.drain().len(); least = least.min(weight().1);
        if t.elapsed().as_secs() >= next { let (h, _, th) = weight(); println!("{:5.1} s, {n} songs, {events} events: {h} handles, {least} KB private at the least, {th} threads", t.elapsed().as_secs_f32()); next += 20; least = usize::MAX; }
    }
    drop((a, m));
}
fn words() {
    let (bus, inbox) = bus::channel();
    let t = Instant::now();
    for (title, artist, album, d) in [("Bohemian Rhapsody", "Queen", "A Night at the Opera", 354.0), ("Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)", "RickAstleyVEVO", "", 213.0),
        ("Tamally Maak", "Amr Diab", "", 0.0), ("zzqx no such song 81723", "nobody at all 5512", "", 200.0), ("Bohemian Rhapsody", "Queen", "A Night at the Opera", 354.0)] {
        lyrics::find(&bus, title, artist, album, d);
        let a = Instant::now();
        loop {
            let e = inbox.drain();
            e.iter().for_each(|e| show(e, t));
            if let Some(Event::Lyrics(l)) = e.first() { println!("       {title}: line at 60 s is number {:?}, answered in {} ms", lyrics::line_at(l, 60.0), a.elapsed().as_millis()); break }
            if a.elapsed() > Duration::from_secs(40) { println!("       {title}: no answer"); break }
            ms(5);
        }
    }
}

fn voice() {
    let exe = std::env::var("TUCK_TEST_VOICE").unwrap_or("tuck_voice_test.exe".into()).to_lowercase();
    let dir = std::env::temp_dir().join(format!("tuck-voice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(&exe);
    std::fs::copy(std::env::current_exe().unwrap(), &path).unwrap();
    let say = |turns: &str| { Tone(Command::new(&path).arg("speak").args(turns.split(' ')).spawn().unwrap()) };
    let (bus, inbox) = bus::channel();
    let _audio = Audio::start_also(bus, Some(exe));
    // a real voice note would be told of instead of ours, and we would sound over it
    let (t, mut quiet, mut busy) = (Instant::now(), Instant::now(), false);
    while quiet.elapsed() < Duration::from_secs(3) {
        for e in inbox.drain() { if let Event::Audio(a) = e { busy = a.voice.is_some(); } }
        if busy { quiet = Instant::now(); }
        if t.elapsed() > Duration::from_secs(25) { println!("a real voice note plays: not now"); let _ = std::fs::remove_dir_all(&dir); return }
        ms(10);
    }
    // what comes in this time: seconds since the start, and whether a voice note plays
    let hear = |time: u64| { let (t, mut out, mut on) = (Instant::now(), vec![], false);
        while t.elapsed() < Duration::from_millis(time) { for e in inbox.drain() { if let Event::Audio(a) = e && a.voice.is_some() != on { on = !on; out.push((t.elapsed().as_secs_f32(), a.voice.map(|v| v.id))); } } ms(5); } out };
    let cpu = || unsafe { let (mut a, mut b, mut k, mut u) = Default::default(); let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u); (k.dwLowDateTime as u64 + u.dwLowDateTime as u64) as f64 / 1e4 };
    let p = say("150 1500"); println!("a ding of 0.15 s, the stream open 1.5 s more: {:?}", hear(2500)); drop(p);
    let p = say("1200 900 800 100"); println!("1.2 s of sound, 0.9 s pause, 0.8 s of sound (ends at 2.9 s and its start): {:?}", hear(5500)); drop(p);
    let c = cpu(); let p = say("0 5000"); println!("a silent open stream, 5 s: {:?}, {:.0} ms of processor", hear(5200), cpu() - c); drop(p);
    ms(500); let c = cpu(); let h = hear(5000); println!("nothing open, 5 s: {h:?}, {:.0} ms of processor", cpu() - c);
    let _ = std::fs::remove_dir_all(&dir);
}
fn watch(seconds: u64) {
    let (bus, inbox) = bus::channel();
    let _audio = Audio::start(bus);
    let (t, mut was) = (Instant::now(), None);
    while t.elapsed() < Duration::from_secs(seconds) { for e in inbox.drain() { if let Event::Audio(a) = e && a.voice != was { println!("{:6.2} {:?}", t.elapsed().as_secs_f32(), a.voice); was = a.voice; } } ms(10); }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = a.get(1).and_then(|n| n.parse().ok());
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    match a.first().map(String::as_str) {
        Some("tone") => if let Err(e) = tone(n.unwrap_or(5) as u32) { println!("tone: {e}") },
        Some("speak") => if let Err(e) = speak(&a[1..].iter().filter_map(|v| v.parse().ok()).collect::<Vec<_>>()) { println!("speak: {e}") },
        Some("voice") => voice(),
        Some("watch") => watch(n.unwrap_or(20)),
        Some("leak") => leak(n.unwrap_or(60), a.get(2).map_or("", |x| x)),
        Some("steady") => steady(n.unwrap_or(60), a.get(2).map_or("", |x| x)),
        Some("lyrics") => words(),
        Some("player") => if let Err(e) = player(&a[1]) { println!("player: {e}") },
        Some("players") => players(),
        x => try_all(x == Some("outputs")),
    }
}
