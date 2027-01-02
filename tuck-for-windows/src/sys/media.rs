//! What is playing, from any player that reports to Windows.
//! Following players, odd timelines and late covers translated from Atoll (MIT), see THIRD-PARTY-NOTICES.md.
use crate::{bus::{Bus, Event, Image}, core::clock::PlaybackClock, sys::helpers::{log, log_once, plain_name, wide}};
use std::{collections::HashMap, hash::{DefaultHasher, Hash, Hasher}, sync::{Arc, mpsc::{self, RecvTimeoutError}}, time::{Duration, Instant}};
use windows::{core::{HSTRING, PCWSTR, Result}, Foundation::TypedEventHandler,
    Media::{Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status}, MediaPlaybackType},
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{Graphics::Imaging::*, System::Com::*,
        UI::{Input::KeyboardAndMouse::*, Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY}}}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player { pub id: String, pub name: String, pub playing: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// None: nothing reports to Windows.
    pub current: Option<Track>, pub players: Vec<Player>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// `title` is empty when the player does not tell it (a private browser window).
    pub player_id: String, pub player: String, pub title: String, pub artist: String, pub album: String,
    pub cover: Option<Image>, pub playing: bool,
    /// Windows says video (or a browser tab with no album and a video shape): Tuck reads instead of dancing.
    /// Browsers call everything music, so for them: no album, and a cover wider than tall or none at all.
    pub video: bool,
    /// Seconds. `position` was true at `at` (std Instant); the island runs `core::clock` from it.
    pub position: f64, pub duration: f64, pub at: Option<std::time::Instant>, pub can_seek: bool,
    /** the player offers these now: YouTube does only inside a playlist */ pub can_next: bool, pub can_previous: bool,
}
pub struct Media { tx: mpsc::Sender<Msg> }
impl Media {
    pub fn start(bus: Bus) -> Self {
        let (tx, rx) = mpsc::channel();
        let own = tx.clone();
        let mut again = false;
        crate::keep::keep("tuck-media", move || unsafe {
            // buttons pressed while it was away are not all obeyed now
            if std::mem::replace(&mut again, true) { while let Ok(m) = rx.try_recv() { if matches!(m, Msg::Quit) { return; } } }
            let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            Service::new(bus.clone(), own.clone()).run(&rx);
            if ok { CoUninitialize(); }
        });
        Self { tx }
    }
    /// For the live test.
    #[doc(hidden)]
    pub fn break_down(&self) { self.send(Msg::Break) }
    pub fn toggle(&self) { self.send(Msg::Toggle) }
    /// Look for players now: something started to make sound, and Windows does not always tell of a new player.
    pub fn look(&self) { self.send(Msg::Sessions) }
    /// This player plays or pauses, whichever one is shown.
    pub fn set_playing(&self, player_id: &str, on: bool) { self.send(Msg::Play(player_id.into(), on)) }
    pub fn next(&self) { self.send(Msg::Next) }
    pub fn previous(&self) { self.send(Msg::Previous) }
    pub fn seek(&self, seconds: f64) { self.send(Msg::Seek(seconds)) }
    /// Follow this player until it goes away, or has been quiet for half a minute while another one plays.
    pub fn choose(&self, player_id: &str) { self.send(Msg::Choose(player_id.into())) }
    fn send(&self, m: Msg) { let _ = self.tx.send(m); }
}
impl Drop for Media { fn drop(&mut self) { self.send(Msg::Quit); } }

enum Msg { Sessions, Playback, Timeline, Song, Toggle, Next, Previous, Seek(f64), Choose(String), Play(String, bool), Break, Quit }

/// The answer of something Windows does in its own time, but never waits longer than this for a player that hangs.
fn wait<T: 'static>(ms: u64, start: impl FnOnce(Box<dyn FnOnce(Result<T>) + Send>) -> Result<()>) -> Option<T> {
    /// WinRT's objects here are free of threads, only their types do not say so.
    struct Carry<T>(T);
    unsafe impl<T> Send for Carry<T> {}
    let (tx, rx) = mpsc::channel();
    start(Box::new(move |r| { let _ = tx.send(Carry(r)); })).ok()?;
    rx.recv_timeout(Duration::from_millis(ms)).ok()?.0.ok()
}
/// What a player does not answer in time is called off, or it piles up for as long as the player hangs.
macro_rules! ask { ($ms:expr, $op:expr) => { $op.ok().and_then(|op| { let same = op.clone(); let r = wait($ms, |done| op.when(done)); if r.is_none() { let _ = same.Cancel(); } r }) } }

/// A session with its events; unregistered when dropped.
struct Watched { id: String, session: Session, tokens: [Option<i64>; 3] }
impl Watched {
    fn new(session: Session, tx: &mpsc::Sender<Msg>) -> Option<Self> {
        let id = session.SourceAppUserModelId().ok()?.to_string_lossy();
        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
        let tokens = [
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Msg::Playback); Ok(()) })).ok(),
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Msg::Timeline); Ok(()) })).ok(),
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = c.send(Msg::Song); Ok(()) })).ok(),
        ];
        Some(Self { id, session, tokens })
    }
    fn status(&self) -> Option<Status> { self.session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).ok() }
}
impl Drop for Watched {
    fn drop(&mut self) {
        let s = &self.session;
        if let Some(t) = self.tokens[0] { let _ = s.RemovePlaybackInfoChanged(t); }
        if let Some(t) = self.tokens[1] { let _ = s.RemoveTimelinePropertiesChanged(t); }
        if let Some(t) = self.tokens[2] { let _ = s.RemoveMediaPropertiesChanged(t); }
    }
}

struct Service {
    bus: Bus, tx: mpsc::Sender<Msg>, manager: Option<(Manager, Option<i64>, Option<i64>)>, watched: Vec<Watched>,
    /// The player shown, and one the user picked (since when it has been quiet).
    shown: String, chosen: Option<(String, Option<Instant>)>,
    /// Just commanded: stays shown a moment even if another one plays.
    held: Option<Instant>,
    track: Track, art: u64, empty_since: Option<Instant>, look_again: Vec<Instant>, /** the cover, last read */ looked: Option<Instant>, /** questions in a row the player left open, and the last */ deaf: (u8, Option<Instant>),
    clock: PlaybackClock, epoch: Instant, /** the last timeline and state the clock was told */ raw: (i64, i64), told: (String, bool), sent: Option<State>, names: HashMap<String, String>,
}

impl Service {
    fn new(bus: Bus, tx: mpsc::Sender<Msg>) -> Self {
        let now = Instant::now();
        Self { bus, tx, manager: None, watched: vec![], shown: String::new(), chosen: None, held: None, track: Track::default(), art: 0, empty_since: None,
            look_again: vec![], looked: None, deaf: (0, None), clock: PlaybackClock::default(), epoch: now, raw: (0, 0), told: Default::default(), sent: None, names: HashMap::new() }
    }

    fn run(mut self, rx: &mpsc::Receiver<Msg>) {
        self.sessions();
        self.follow();
        self.tell();
        let mut poll = Instant::now();
        loop {
            // events bring the news; some players' events sometimes stop, so the shown one is read again now and then
            poll = poll.min(Instant::now() + self.pace());
            let next = self.look_again.iter().copied().chain(self.held).fold(poll, Instant::min);
            let (mut sessions, mut song, mut any) = (false, false, false);
            let mut take = |s: &mut Self, m: Msg| { any = true; match m {
                Msg::Quit => return false,
                Msg::Break => panic!("asked to"),
                Msg::Sessions => sessions = true,
                Msg::Song => song = true,
                Msg::Playback | Msg::Timeline => {}
                m => s.obey(m),
            } true };
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(m) => {
                    if !take(&mut self, m) { return }
                    std::thread::sleep(Duration::from_millis(15));   // one change comes as several events
                    while let Ok(m) = rx.try_recv() { if !take(&mut self, m) { return } }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            if now >= poll { sessions = true; song = true; poll = now + self.pace(); }
            if self.look_again.iter().any(|t| *t <= now) { self.look_again.retain(|t| *t > now); song = true; self.looked = None; }
            if sessions { self.sessions(); }
            if !self.follow() { self.playback(); if song { self.song(any); } }
            self.tell();
        }
    }
    fn pace(&self) -> Duration { Duration::from_secs(if self.track.playing { 2 } else if self.watched.is_empty() { 30 } else { 10 }) }

    /// Windows' list of players now. Kept as it is while nothing in it changed.
    fn sessions(&mut self) {
        if self.manager.is_none() {
            let Some(m) = ask!(5000, Manager::RequestAsync()) else { log("media: Windows' media controls", format_args!("not available")); return };
            let (a, b) = (self.tx.clone(), self.tx.clone());
            let t = m.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Msg::Sessions); Ok(()) })).ok();
            let u = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Msg::Sessions); Ok(()) })).ok();
            self.manager = Some((m, t, u));
        }
        let Some((m, ..)) = &self.manager else { return };
        let list = match m.GetSessions() {
            Ok(l) => l.into_iter().collect::<Vec<_>>(),
            Err(e) => { log_once("media: list of players", &e); self.forget_manager(); self.watched.clear(); return }
        };
        if list.len() == self.watched.len() && list.iter().zip(&self.watched).all(|(a, b)| *a == b.session) { return }
        let mut old = std::mem::take(&mut self.watched);
        for s in list {
            let known = old.iter().position(|w| w.session == s).map(|i| old.swap_remove(i));
            if let Some(w) = known.or_else(|| Watched::new(s, &self.tx)) { self.watched.push(w); }
        }
    }
    fn forget_manager(&mut self) {
        if let Some((m, a, b)) = self.manager.take() {
            if let Some(t) = a { let _ = m.RemoveSessionsChanged(t); }
            if let Some(t) = b { let _ = m.RemoveCurrentSessionChanged(t); }
        }
    }

    fn at(&self) -> Option<&Watched> {
        // a player restarted under the same name may leave its dead session beside the new one
        let mut same = self.watched.iter().filter(|w| w.id == self.shown);
        let first = same.next()?;
        if first.status() == Some(Status::Playing) { return Some(first) }
        Some(same.find(|w| w.status() == Some(Status::Playing)).unwrap_or(first))
    }

    /// Settles which player is shown. True: another one than before, and it was read.
    fn follow(&mut self) -> bool {
        let now = Instant::now();
        let current = self.manager.as_ref().and_then(|m| m.0.GetCurrentSession().ok()).and_then(|s| s.SourceAppUserModelId().ok()).map(|s| s.to_string_lossy());
        let list: Vec<(&str, bool)> = self.watched.iter().map(|w| (w.id.as_str(), w.status() == Some(Status::Playing))).collect();
        if let Some((id, quiet)) = &mut self.chosen {
            let playing = list.iter().any(|p| p.0 == id && p.1);
            if playing || !list.iter().any(|p| p.0 != id && p.1) { *quiet = None } else { quiet.get_or_insert(now); }
            if list.iter().all(|p| p.0 != id) || quiet.is_some_and(|q| now - q > Duration::from_secs(30)) { self.chosen = None; }
        }
        if self.held.is_some_and(|h| now >= h) { self.held = None; }
        let next = pick(&list, &self.shown, self.chosen.as_ref().map(|c| c.0.as_str()), current.as_deref(), self.held.is_some()).unwrap_or("").to_string();
        if next == self.shown { return false }
        self.shown = next;
        self.track = Track::default();
        (self.art, self.empty_since, self.raw, self.told, self.clock) = (0, None, (0, 0), Default::default(), PlaybackClock::default());
        self.look_again.clear();
        if self.shown.is_empty() { return true }
        self.track.player_id = self.shown.clone();
        self.track.player = self.name(&self.shown.clone());
        self.playback();
        self.song(true);
        true
    }

    fn seconds(&self) -> f64 { self.epoch.elapsed().as_secs_f64() }

    /// Playing or not, and where.
    fn playback(&mut self) {
        let Some(s) = self.at().map(|w| w.session.clone()) else { return };
        let mut can_seek = false;
        if let Ok(i) = s.GetPlaybackInfo() {
            match i.PlaybackStatus() {
                Ok(Status::Changing) => {}   // between two songs: as it was
                Ok(p) => self.track.playing = p == Status::Playing,
                Err(_) => {}
            }
            if let Ok(c) = i.Controls() {
                can_seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
                self.track.can_next = c.IsNextEnabled().unwrap_or(false);
                self.track.can_previous = c.IsPreviousEnabled().unwrap_or(false);
            }
        }
        self.timeline(&s, false);
        self.track.can_seek = can_seek && self.track.duration > 0.0;
    }

    /// `new_song`: its own timeline counts even when empty, not the length kept from the song before.
    fn timeline(&mut self, s: &Session, new_song: bool) {
        let now = self.seconds();
        let key = format!("{}\n{}", self.track.title, self.track.artist);
        let playing = self.track.playing;
        let (mut at, mut news) = (self.clock.position(now), false);
        if let Ok(t) = s.GetTimelineProperties()
            && let (Ok(p), Ok(from), Ok(to), Ok(u)) = (t.Position(), t.StartTime(), t.EndTime(), t.LastUpdatedTime()) {
            let (p, from, to, u) = (p.ticks(), from.ticks(), to.ticks(), u.ticks());
            let duration = secs(to.saturating_sub(from)).max(0.0);
            let position = secs(p.saturating_sub(from)).max(0.0);
            let known = self.clock.position(now);
            if self.raw != (p, u) && (new_song || !ignore_empty(position, duration, known, self.track.duration, playing)) {
                self.raw = (p, u);
                self.track.duration = duration;
                (at, news) = (place(position, duration, playing, age(u, unix_now())), true);
            }
        }
        // only real news: the clock's own position told back to it would end its hold after a seek
        let state = (key, playing);
        if news || state != self.told { self.clock.report(&state.0, at, playing, now); self.told = state; }
    }

    /// The song's name and cover. `told`: the player said something changed (else it is only a look now and then).
    fn song(&mut self, told: bool) {
        let Some(s) = self.at().map(|w| w.session.clone()) else { return };
        if self.deaf.0 >= 2 && !told && self.deaf.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { return }
        let Some(p) = ask!(2000, s.TryGetMediaPropertiesAsync()) else { self.deaf = (self.deaf.0.saturating_add(1), Some(Instant::now())); return };
        self.deaf = (0, None);
        let text = |r: Result<HSTRING>| r.map(|s| s.to_string_lossy().trim().to_string()).unwrap_or_default();
        let (title, artist, album) = (text(p.Title()), text(p.Artist()), text(p.AlbumTitle()));
        // between two songs some players say nothing for a moment: the old one stays till then
        if title.is_empty() && !self.track.title.is_empty() {
            let since = *self.empty_since.get_or_insert_with(Instant::now);
            if since.elapsed() < Duration::from_secs(3) { self.look_again.push(Instant::now() + Duration::from_millis(1000)); return }
        }
        self.empty_since = None;
        let changed = title != self.track.title || artist != self.track.artist || album != self.track.album;
        let first = self.track.title.is_empty() && self.art == 0;
        if changed {
            (self.track.title, self.track.artist, self.track.album) = (title, artist, album);
            if !first { self.timeline(&s, true); }
        }
        if !changed && !told && self.looked.is_some_and(|t| t.elapsed() < if self.track.playing { LOOK } else { LOOK * 12 }) { return }
        self.looked = Some(Instant::now());
        let bytes = p.Thumbnail().ok().and_then(|t| read_cover(&t));
        let art = bytes.as_ref().map_or(0, |b| { let mut h = DefaultHasher::new(); b.hash(&mut h); h.finish().max(1) });
        if art != self.art {
            self.art = art;
            self.track.cover = bytes.and_then(|b| decode(&b));
        } else if changed && !first { // the old song's cover still: many players send the new one a moment later
            let now = Instant::now();
            self.look_again = vec![now + Duration::from_millis(1200), now + Duration::from_millis(3500)];
        }
        let kind = |t: Result<windows::Foundation::IReference<MediaPlaybackType>>| t.and_then(|t| t.Value()).ok();
        let kind = kind(p.PlaybackType()).or_else(|| kind(s.GetPlaybackInfo().and_then(|i| i.PlaybackType())));
        self.track.video = is_video(kind, is_browser(&self.track.player_id, &self.track.player), !self.track.album.is_empty(), self.track.cover.as_ref().map(|c| (c.w, c.h)));
    }

    fn tell(&mut self) {
        let mut players: Vec<Player> = vec![];
        for (id, playing) in self.watched.iter().map(|w| (w.id.clone(), w.status() == Some(Status::Playing))).collect::<Vec<_>>() {
            match players.iter_mut().find(|p| p.id == id) {
                Some(p) => p.playing |= playing,
                None => { let name = self.name(&id); players.push(Player { id, name, playing }) }
            }
        }
        let (now, at) = (self.seconds(), Instant::now());
        let current = (!self.shown.is_empty()).then(|| {
            let mut position = self.clock.position(now).max(0.0);
            if self.track.duration > 0.0 { position = position.min(self.track.duration); }
            Track { position, at: Some(at), ..self.track.clone() }
        });
        let state = State { current, players };
        if self.sent.as_ref().is_some_and(|s| same(s, &state, at)) { return }
        self.sent = Some(state.clone());
        self.bus.send(Event::Media(state));
    }

    fn obey(&mut self, m: Msg) {
        if let Msg::Choose(id) = m {
            if self.watched.iter().any(|w| w.id == id) { self.chosen = Some((id, None)); self.held = None; }
            return;
        }
        if let Msg::Play(id, on) = m {
            let Some(s) = self.watched.iter().find(|w| w.id == id).map(|w| w.session.clone()) else { return };
            let _ = if on { ask!(2000, s.TryPlayAsync()) } else { ask!(2000, s.TryPauseAsync()) };
            self.look_again.push(Instant::now() + Duration::from_millis(400));
            return;
        }
        let Some(s) = self.at().map(|w| w.session.clone()) else { return };
        self.held = Some(Instant::now() + Duration::from_secs(4));
        self.look_again.push(Instant::now() + Duration::from_millis(400));   // the player's own report can take seconds
        // refused, or the session is dead: the keyboard's media key goes to the player Windows thinks is current
        let or_key = |ok: Option<bool>, key| if ok == Some(false) { press(key) };
        match m {
            Msg::Toggle => or_key(ask!(2000, s.TryTogglePlayPauseAsync()), VK_MEDIA_PLAY_PAUSE),
            Msg::Next => or_key(ask!(2000, s.TrySkipNextAsync()), VK_MEDIA_NEXT_TRACK),
            Msg::Previous => or_key(ask!(2000, s.TrySkipPreviousAsync()), VK_MEDIA_PREV_TRACK),
            Msg::Seek(to) if to.is_finite() && self.track.duration > 0.0 => {
                let to = to.clamp(0.0, self.track.duration);
                let from = s.GetTimelineProperties().and_then(|t| t.StartTime()).map(|t| t.ticks()).unwrap_or(0);
                if ask!(2000, s.TryChangePlaybackPositionAsync(from + (to * 1e7) as i64)) == Some(true) { let now = self.seconds(); self.clock.seeked(to, now); }
            }
            _ => {}
        }
    }

    fn name(&mut self, id: &str) -> String {
        if let Some(n) = self.names.get(id) { return n.clone() }
        let n = shell_name(id).unwrap_or_else(|| pretty(id));
        if self.names.len() > 100 { self.names.clear(); }
        self.names.insert(id.into(), n.clone());
        n
    }
}
impl Drop for Service { fn drop(&mut self) { self.watched.clear(); self.forget_manager(); } }

/// How often an unchanged song's cover is read again unasked: some players never tell of a new one.
const LOOK: Duration = Duration::from_secs(10);

// ---- rules

/// Which player to show, of (id, playing): the picked one, the one just commanded, the shown one while it plays,
/// Windows' own choice if that plays, any that plays; with all quiet the shown one stays.
fn pick<'a>(list: &[(&'a str, bool)], shown: &str, chosen: Option<&str>, current: Option<&str>, held: bool) -> Option<&'a str> {
    let find = |id: &str, must_play: bool| list.iter().find(|p| p.0 == id && (p.1 || !must_play)).map(|p| p.0);
    chosen.and_then(|c| find(c, false)).or_else(|| find(shown, !held)).or_else(|| current.and_then(|c| find(c, true)))
        .or_else(|| list.iter().find(|p| p.1).map(|p| p.0)).or_else(|| find(shown, false)).or_else(|| current.and_then(|c| find(c, false)))
        .or_else(|| list.first().map(|p| p.0))
}

/// Firefox and YouTube Music now and then send an empty timeline (0 of 0) for the song they play: what is known stays.
fn ignore_empty(position: f64, duration: f64, known_position: f64, known_duration: f64, playing: bool) -> bool {
    duration <= 0.0 && (known_duration > 0.0 || playing && position <= 0.0 && known_position > 0.0)
}

/// Seconds since the player's last update; 0 when it gives none (Telegram: the year 1601) or one in the future.
fn age(updated: i64, unix_now: f64) -> f64 {
    let a = unix_now - (updated as f64 / 1e7 - 11_644_473_600.0);
    if (0.0..=86_400.0 * 2.0).contains(&a) { a } else { 0.0 }
}
/// Where a report of that age is now. One that would be past the end says nothing about the time since.
fn place(position: f64, duration: f64, playing: bool, age: f64) -> f64 {
    let now = if playing { position + age } else { position };
    if duration > 0.0 && now > duration + 1.0 { position } else { now }
}
fn secs(ticks: i64) -> f64 { ticks as f64 / 1e7 }
fn unix_now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

/// Nothing new: the same but for the time gone by.
fn same(old: &State, new: &State, now: Instant) -> bool {
    old.players == new.players && match (&old.current, &new.current) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let gone = if a.playing { a.at.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64()) } else { 0.0 };
            let mut there = a.position + gone;
            if a.duration > 0.0 { there = there.min(a.duration); }
            (there - b.position).abs() < 0.25 && *a == Track { position: a.position, at: a.at, ..b.clone() }
        }
        _ => false,
    }
}

fn is_browser(id: &str, name: &str) -> bool {
    let (id, name) = (id.to_lowercase(), name.to_lowercase());
    const NAMES: [&str; 13] = ["chrome", "msedge", "firefox", "opera", "brave", "vivaldi", "chromium", "librewolf", "waterfox", "floorp", "zen browser", "thorium", "yandex browser"];
    NAMES.iter().any(|b| id.contains(b) || name.contains(b)) || id.contains("._crx_") || name == "microsoft edge" || name == "arc" || is_hash(&id)
}
fn is_hash(id: &str) -> bool { id.len() >= 12 && id.bytes().all(|c| c.is_ascii_hexdigit()) }

/// A player's own word is taken; a browser's only when it says video, as it calls every page music.
fn is_video(kind: Option<MediaPlaybackType>, browser: bool, album: bool, cover: Option<(u32, u32)>) -> bool {
    match kind {
        Some(MediaPlaybackType::Video) => true,
        _ if browser => !album && cover.is_none_or(|(w, h)| w as f32 > h as f32 * 1.15),
        _ => false,
    }
}

/// A name out of a player's id, for when Windows has none.
fn pretty(id: &str) -> String {
    let lower = id.to_lowercase();
    if let Some(i) = lower.find("._crx_") { return if lower.starts_with("msedge") { "Edge".into() } else { plain_name(id.get(..i).unwrap_or("Browser")) } }
    if is_hash(id) { return "Browser".into() }
    // "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Family.Name_hash!App"
    let (family, app) = id.split_once('!').map_or((None, id), |(f, a)| (Some(f), a));
    let app = app.rsplit(['\\', '/']).next().unwrap_or(app);
    match family {
        Some(f) if app.is_empty() || app.eq_ignore_ascii_case("app") => { let f = f.split('_').next().unwrap_or(f); plain_name(f.rsplit('.').next().unwrap_or(f)) }
        _ => plain_name(app),
    }
}
/// The name in the Start menu, which knows every id a player can report under.
fn shell_name(id: &str) -> Option<String> { unsafe {
    if id.is_empty() { return None }
    let p = wide(&format!(r"shell:AppsFolder\{id}"));
    let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(p.as_ptr()), None).ok()?;
    let n = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
    let s = n.to_string().ok();
    CoTaskMemFree(Some(n.0 as _));
    s.filter(|s| !s.trim().is_empty() && s != id)
} }

fn press(key: VIRTUAL_KEY) { unsafe {
    let k = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
    SendInput(&[k(KEYEVENTF_EXTENDEDKEY), k(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
} }

// ---- covers

const COVER: u32 = 400;

fn read_cover(r: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let s = ask!(2000, r.OpenReadAsync())?;
    let n = s.Size().ok().filter(|n| (1..=20 << 20).contains(n)).unwrap_or(0) as u32;
    let out = (n > 0).then(|| {
        let d = DataReader::CreateDataReader(&s).ok()?;
        let got = d.LoadAsync(n).ok().and_then(|op| wait(2000, |done| op.when(done))).filter(|g| *g > 0);
        let mut b = vec![0u8; got? as usize];
        let ok = d.ReadBytes(&mut b).is_ok();
        let _ = d.Close();
        ok.then_some(b)
    }).flatten();
    let _ = s.Close();
    out
}

/// Any picture Windows can read, no side longer than `COVER`.
fn decode(bytes: &[u8]) -> Option<Image> { unsafe {
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let s = f.CreateStream().ok()?;
    s.InitializeFromMemory(bytes).ok()?;
    let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let (mut w, mut h) = (0, 0);
    frame.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 16384 || h > 16384 { return None }
    let c = f.CreateFormatConverter().ok()?;
    c.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    let (tw, th) = fit(w, h);
    let mut px = vec![0u8; tw as usize * th as usize * 4];
    if (tw, th) == (w, h) { c.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?; }
    else {
        let z = f.CreateBitmapScaler().ok()?;
        z.Initialize(&c, tw, th, WICBitmapInterpolationModeFant).ok()?;
        z.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
    }
    Some(Image { w: tw, h: th, bgra: Arc::new(px) })
} }
fn fit(w: u32, h: u32) -> (u32, u32) {
    let k = (COVER as f64 / w.max(h) as f64).min(1.0);
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn follows_the_player_that_plays() {
        let two = [("a", false), ("b", true)];
        assert_eq!(Some("b"), pick(&two, "a", None, Some("a"), false));                   // a paused tab is "current", another one plays
        assert_eq!(Some("a"), pick(&two, "a", Some("a"), Some("b"), false));              // the user's pick wins
        assert_eq!(Some("a"), pick(&two, "a", None, Some("b"), true));                    // just paused in the island: not taken away at once
        assert_eq!(Some("a"), pick(&[("a", true), ("b", true)], "a", None, Some("b"), false));
        assert_eq!(Some("a"), pick(&[("a", false), ("b", false)], "a", None, Some("b"), false));
        assert_eq!(Some("b"), pick(&[("a", false), ("b", false)], "gone", Some("gone"), Some("b"), false));
        assert_eq!(None, pick(&[], "a", Some("a"), Some("a"), true));
    }
    #[test] fn empty_timelines() {
        assert!(ignore_empty(0.0, 0.0, 30.0, 200.0, true) && ignore_empty(0.0, 0.0, 30.0, 0.0, true));
        assert!(!ignore_empty(0.0, 0.0, 0.0, 0.0, true) && !ignore_empty(5.0, 200.0, 30.0, 200.0, true) && !ignore_empty(0.0, 0.0, 30.0, 0.0, false));
    }
    #[test] fn a_report_ages_only_while_playing() {
        let t = |unix: f64| ((unix + 11_644_473_600.0) * 1e7) as i64;
        assert!((age(t(1000.0), 1004.0) - 4.0).abs() < 1e-3);
        assert_eq!([0.0, 0.0], [age(0, 1.8e9), age(t(1010.0), 1000.0)]);
        assert_eq!([14.0, 10.0, 10.0], [place(10.0, 200.0, true, 4.0), place(10.0, 200.0, false, 4.0), place(10.0, 200.0, true, 5000.0)]);
    }
    #[test] fn names_of_players() {
        for (id, n) in [("Spotify.exe", "Spotify"), ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"), ("chrome", "Chrome"), ("MSEdge._crx_abc", "Edge"),
            ("Chrome._crx_cinhimbnkk", "Chrome"), ("308046B0AF4A39CB", "Browser"), ("Microsoft.ZuneMusic_8wekyb3d8bbwe!App", "ZuneMusic"), ("", "")] { assert_eq!(n, pretty(id), "{id}"); }
    }
    #[test] fn video_or_music() {
        let m = Some(MediaPlaybackType::Music);
        assert!(is_video(Some(MediaPlaybackType::Video), false, true, None));
        assert!(is_video(m, true, false, Some((400, 225))) && is_video(m, true, false, None));       // YouTube, a plain page
        assert!(!is_video(m, true, true, Some((400, 225))) && !is_video(m, true, false, Some((400, 400))));   // YouTube Music, SoundCloud
        assert!(!is_video(None, false, false, None));
        assert!(is_browser("Chrome", "") && is_browser("308046B0AF4A39CB", "") && !is_browser("Spotify.exe", "Spotify"));
    }
    #[test] fn time_alone_is_no_news() {
        let t = Instant::now();
        let s = |p, d: u64| State { current: Some(Track { playing: true, position: p, duration: 100.0, at: Some(t + Duration::from_secs(d)), ..Default::default() }), players: vec![] };
        assert!(same(&s(10.0, 0), &s(15.1, 5), t + Duration::from_secs(5)));
        assert!(!same(&s(10.0, 0), &s(20.0, 5), t + Duration::from_secs(5)));
        assert!(same(&s(99.0, 0), &s(100.0, 5), t + Duration::from_secs(5)));
        assert!(!same(&s(10.0, 0), &State::default(), t));
    }
    #[test] fn covers_fit() { assert_eq!([(400, 225), (300, 300), (400, 1)], [fit(1280, 720), fit(300, 300), fit(16000, 10)]); }
    #[test] fn a_picture_is_read_premultiplied() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        // 2x1 bitmap, 32 bits, with a V4 header so alpha counts: half-clear red, full green
        let mut b = vec![b'B', b'M'];
        b.extend(130u32.to_le_bytes()); b.extend([0; 4]); b.extend(122u32.to_le_bytes());
        b.extend(108u32.to_le_bytes()); b.extend(2i32.to_le_bytes()); b.extend(1i32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(32u16.to_le_bytes());
        b.extend(3u32.to_le_bytes()); b.extend(8u32.to_le_bytes()); b.extend([0; 16]);
        for m in [0x00ff0000u32, 0x0000ff00, 0xff, 0xff000000] { b.extend(m.to_le_bytes()); }
        b.extend(0x73524742u32.to_le_bytes()); b.extend([0; 48]);
        b.extend([0, 0, 255, 128, 0, 255, 0, 255]);
        let i = decode(&b).expect("decoded");
        assert_eq!((2, 1), (i.w, i.h));
        assert_eq!([0, 255, 0, 255], i.bgra[4..8]);
        assert!(i.bgra[3] == 255 || i.bgra[2] <= 129, "{:?}", i.bgra);
        assert!(decode(b"not a picture").is_none());
    }
}
