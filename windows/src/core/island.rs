use crate::core::collections::{
    add_pin, add_todo, clear_done_todos, remember_clip, remove_pin, toggle_todo, ClipEntry,
    DropAction, PinnedApp, TodoItem,
};
use crate::core::format::percent_of;
use crate::core::tokens::{
    FaceMetrics, Page, UtilityWidget, ELAPSED_DWELL_MS, HOVER_CLOSE_GRACE_MS, HOVER_OPEN_MS,
    LEVEL_DWELL_MS, MAX_NOTIFICATIONS, MAX_QUEUE_LENGTH, MEDIA_PAUSE_EXPIRY_MS, NOTICE_DWELL_MS,
    STATUS_DWELL_MS,
};

const MS_PER_MINUTE: i64 = 60_000;
const MAX_COUNTDOWN_MS: i64 = 24 * 60 * MS_PER_MINUTE;

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub id: String,
    pub identity: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub position_us: i64,
    pub length_us: i64,
    pub sampled_at_ms: i64,
}

impl MediaInfo {
    pub fn skipped_position_us(&self, now_ms: i64, secs: i32) -> i64 {
        let target = (self.current_position_us(now_ms) + secs as i64 * 1_000_000).max(0);
        if self.length_us > 0 {
            target.min(self.length_us)
        } else {
            target
        }
    }

    pub fn current_position_us(&self, now_ms: i64) -> i64 {
        let elapsed = if self.playing {
            (now_ms - self.sampled_at_ms).max(0) * 1000
        } else {
            0
        };
        if self.length_us > 0 {
            (self.position_us + elapsed).clamp(0, self.length_us)
        } else {
            (self.position_us + elapsed).max(0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Countdown {
    Running { ends_at_ms: i64 },
    Paused { remaining_ms: i64 },
}

impl Countdown {
    pub fn remaining_ms(self, now_ms: i64) -> i64 {
        match self {
            Countdown::Running { ends_at_ms } => (ends_at_ms - now_ms).max(0),
            Countdown::Paused { remaining_ms } => remaining_ms.max(0),
        }
    }

    pub fn is_running(self) -> bool {
        matches!(self, Countdown::Running { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub icon: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Positive,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PassingItem {
    Level {
        icon: String,
        label: String,
        value: f32,
        max_level: f32,
    },
    Status {
        icon: String,
        label: String,
        figure: String,
        tone: Tone,
    },
    Notice {
        id: String,
        app: String,
        icon: String,
        title: String,
        body: String,
    },
    Elapsed {
        title: String,
        detail: String,
    },
}

impl PassingItem {
    fn rank(&self) -> u8 {
        match self {
            PassingItem::Status { .. } => 0,
            PassingItem::Notice { .. } => 1,
            PassingItem::Elapsed { .. } => 2,
            PassingItem::Level { .. } => 3,
        }
    }

    fn dwell_ms(&self) -> i64 {
        match self {
            PassingItem::Level { .. } => LEVEL_DWELL_MS,
            PassingItem::Status { .. } => STATUS_DWELL_MS,
            PassingItem::Notice { .. } => NOTICE_DWELL_MS,
            PassingItem::Elapsed { .. } => ELAPSED_DWELL_MS,
        }
    }

    fn can_wait(&self) -> bool {
        matches!(self, PassingItem::Notice { .. } | PassingItem::Elapsed { .. })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Passing {
    item: PassingItem,
    remaining_ms: i64,
    until_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    Idle,
    CompactMedia,
    CompactTimer,
    Split,
    Page { page: Page, floor: u8 },
    Drop(DropAction),
    Level { icon: String, label: String, value: f32, percent: i32 },
    Status { icon: String, label: String, figure: String, tone: Tone },
    Notice { id: String, icon: String, title: String, body: String },
    Elapsed { title: String, detail: String },
}

impl Face {
    pub fn metrics(&self, brightness_available: bool) -> FaceMetrics {
        match self {
            Face::Idle => FaceMetrics::IDLE,
            Face::CompactMedia => FaceMetrics::COMPACT_MEDIA,
            Face::CompactTimer => FaceMetrics::COMPACT_TIMER,
            Face::Split => FaceMetrics::SPLIT,
            Face::Page { page: Page::Home, floor: 1 } => {
                if brightness_available {
                    FaceMetrics::ACTIONS
                } else {
                    FaceMetrics::ACTIONS_COMPACT
                }
            }
            Face::Page { .. } => FaceMetrics::CARD,
            Face::Drop(_) => FaceMetrics::DROP,
            Face::Level { .. } => FaceMetrics::LEVEL,
            Face::Status { .. } => FaceMetrics::STATUS,
            Face::Notice { .. } => FaceMetrics::NOTICE,
            Face::Elapsed { .. } => FaceMetrics::ELAPSED,
        }
    }

    pub fn is_tuck_host(&self) -> bool {
        matches!(self, Face::Idle | Face::CompactMedia)
    }

    pub fn is_expanded(&self) -> bool {
        matches!(self, Face::Page { .. })
    }
}

#[derive(Debug, Clone)]
pub struct ToggleTile {
    pub id: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub detail: String,
    pub active: bool,
    pub available: bool,
}

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
    pub keyboard_layout: String,
    pub volume: f32,
    pub volume_muted: bool,
    pub brightness: f32,
    pub brightness_available: bool,
    pub tiles: Vec<ToggleTile>,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            battery_percent: None,
            battery_charging: false,
            keyboard_layout: "EN".to_string(),
            volume: 0.5,
            volume_muted: false,
            brightness: 0.75,
            brightness_available: true,
            tiles: vec![
                ToggleTile { id: "wifi", icon: "wifi", title: "Wi-Fi", detail: "Connected".into(), active: true, available: true },
                ToggleTile { id: "bluetooth", icon: "bluetooth", title: "Bluetooth", detail: "On".into(), active: true, available: true },
                ToggleTile { id: "dnd", icon: "dnd", title: "Focus Assist", detail: "Settings".into(), active: false, available: true },
                ToggleTile { id: "night", icon: "night-light", title: "Night Light", detail: "Off".into(), active: false, available: true },
                ToggleTile { id: "power", icon: "power-mode", title: "Power Mode", detail: "Balanced".into(), active: false, available: true },
                ToggleTile { id: "dark", icon: "dark-style", title: "Dark Style", detail: "Dark".into(), active: true, available: true },
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct IslandState {
    pub media: Option<MediaInfo>,
    pub media_paused_at_ms: Option<i64>,
    pub countdown: Option<Countdown>,
    pub pinned_apps: Vec<PinnedApp>,
    pub todos: Vec<TodoItem>,
    pub clips: Vec<ClipEntry>,
    pub notifications: Vec<NotificationItem>,
    pub utility: UtilityWidget,
    pub open_page: Option<Page>,
    pub floor: u8,
    pub pinned: bool,
    typing_hold: bool,
    pub hovered: bool,
    pub fullscreen: bool,
    pub open_at_ms: Option<i64>,
    pub close_at_ms: Option<i64>,
    pub drag: Option<DropAction>,
    pub todo_input: String,
    pub clock_24h: bool,
    pub week_starts_monday: bool,
    pub enable_tuck: bool,
    pub system: SystemSnapshot,
    passing: Option<Passing>,
    queue: Vec<Passing>,
}

impl Default for IslandState {
    fn default() -> Self {
        Self {
            media: None,
            media_paused_at_ms: None,
            countdown: None,
            pinned_apps: Vec::new(),
            todos: Vec::new(),
            clips: Vec::new(),
            notifications: Vec::new(),
            utility: UtilityWidget::Timer,
            open_page: None,
            floor: 0,
            pinned: false,
            typing_hold: false,
            hovered: false,
            fullscreen: false,
            open_at_ms: None,
            close_at_ms: None,
            drag: None,
            todo_input: String::new(),
            clock_24h: false,
            week_starts_monday: false,
            enable_tuck: true,
            system: SystemSnapshot::default(),
            passing: None,
            queue: Vec::new(),
        }
    }
}

impl IslandState {
    pub fn face(&self) -> Face {
        if let Some(drag) = &self.drag {
            return Face::Drop(drag.clone());
        }
        if let Some(passing) = &self.passing {
            return match &passing.item {
                PassingItem::Level { icon, label, value, max_level } => Face::Level {
                    icon: icon.clone(),
                    label: label.clone(),
                    value: *value,
                    percent: percent_of(*value, *max_level),
                },
                PassingItem::Status { icon, label, figure, tone } => Face::Status {
                    icon: icon.clone(),
                    label: label.clone(),
                    figure: figure.clone(),
                    tone: *tone,
                },
                PassingItem::Notice { id, icon, title, body, .. } => Face::Notice {
                    id: id.clone(),
                    icon: icon.clone(),
                    title: title.clone(),
                    body: body.clone(),
                },
                PassingItem::Elapsed { title, detail } => Face::Elapsed {
                    title: title.clone(),
                    detail: detail.clone(),
                },
            };
        }
        if let Some(page) = self.open_page {
            return Face::Page {
                page,
                floor: if page == Page::Home { self.floor } else { 0 },
            };
        }
        match (&self.media, &self.countdown) {
            (Some(_), Some(_)) => Face::Split,
            (Some(_), None) => Face::CompactMedia,
            (None, Some(_)) => Face::CompactTimer,
            (None, None) => Face::Idle,
        }
    }

    pub fn settle(&mut self, now_ms: i64) {
        if let Some(passing) = &self.passing {
            if passing.until_ms.is_some_and(|until| until <= now_ms) {
                self.passing = None;
            }
        }
        if let Some(cd) = self.countdown {
            if cd.remaining_ms(now_ms) == 0 && cd.is_running() {
                self.countdown = None;
                self.close();
                self.admit(
                    PassingItem::Elapsed {
                        title: "Time is up".into(),
                        detail: "Focus countdown finished".into(),
                    },
                    now_ms,
                );
            }
        }
        if let (Some(_), Some(paused_at)) = (&self.media, self.media_paused_at_ms) {
            if self.open_page != Some(Page::Media) && now_ms >= paused_at + MEDIA_PAUSE_EXPIRY_MS {
                self.media = None;
                self.media_paused_at_ms = None;
            }
        }
        if self.passing.is_none() && self.open_page.is_none() && !self.queue.is_empty() {
            let best_idx = self
                .queue
                .iter()
                .enumerate()
                .max_by_key(|(_, p)| p.item.rank())
                .map(|(i, _)| i)
                .unwrap_or(0);
            let next = self.queue.remove(best_idx);
            self.present(next, now_ms);
        }
        if self.close_at_ms.is_some_and(|at| at <= now_ms) {
            self.close();
        }
        if self.open_at_ms.is_some_and(|at| at <= now_ms) {
            self.open_at_ms = None;
            if self.hovered && !self.fullscreen && self.open_page.is_none() && self.passing.is_none() {
                self.open_preferred(false);
            }
        }
    }

    pub fn next_wake_ms(&self, now_ms: i64) -> Option<i64> {
        let mut best: Option<i64> = None;
        let mut consider = |candidate: Option<i64>| {
            if let Some(t) = candidate {
                best = Some(match best {
                    Some(cur) => cur.min(t),
                    None => t,
                });
            }
        };
        if let Some(p) = &self.passing {
            consider(p.until_ms);
        }
        consider(self.open_at_ms);
        consider(self.close_at_ms);
        if let Some(Countdown::Running { ends_at_ms }) = self.countdown {
            consider(Some(ends_at_ms));
            consider(Some(now_ms + 1000));
        }
        if let Some(paused_at) = self.media_paused_at_ms {
            consider(Some(paused_at + MEDIA_PAUSE_EXPIRY_MS));
        }
        best
    }

    fn present(&mut self, mut passing: Passing, now_ms: i64) {
        let held = self.hovered && !self.fullscreen && passing.item.can_wait();
        passing.until_ms = if held {
            None
        } else {
            Some(now_ms + passing.remaining_ms)
        };
        self.open_at_ms = None;
        self.passing = Some(passing);
    }

    pub fn admit(&mut self, item: PassingItem, now_ms: i64) {
        let incoming = Passing {
            remaining_ms: item.dwell_ms(),
            until_ms: None,
            item,
        };
        if self.open_page.is_some() {
            if incoming.item.can_wait() {
                self.enqueue(incoming);
            }
            return;
        }
        match &self.passing {
            None => self.present(incoming, now_ms),
            Some(front) if incoming.item.rank() >= front.item.rank() => {
                if front.item.can_wait() && incoming.item.rank() > front.item.rank() {
                    let mut saved = front.clone();
                    if let Some(until) = saved.until_ms {
                        saved.remaining_ms = (until - now_ms).max(0);
                    }
                    saved.until_ms = None;
                    if saved.remaining_ms > 0 {
                        self.enqueue(saved);
                    }
                }
                self.present(incoming, now_ms);
            }
            Some(_) => {
                if incoming.item.can_wait() {
                    self.enqueue(incoming);
                }
            }
        }
    }

    fn enqueue(&mut self, passing: Passing) {
        self.queue.push(passing);
        while self.queue.len() > MAX_QUEUE_LENGTH {
            self.queue.remove(0);
        }
    }

    pub fn list_notification(&mut self, item: NotificationItem) {
        self.notifications.retain(|n| n.id != item.id);
        self.notifications.insert(0, item);
        self.notifications.truncate(MAX_NOTIFICATIONS);
    }

    pub fn push_notification(&mut self, item: NotificationItem, now_ms: i64) {
        self.list_notification(item.clone());
        self.admit(
            PassingItem::Notice {
                id: item.id,
                app: item.app,
                icon: item.icon,
                title: item.title,
                body: item.body,
            },
            now_ms,
        );
    }

    pub fn dismiss_notification(&mut self, id: &str) {
        self.notifications.retain(|n| n.id != id);
    }

    pub fn clear_notifications(&mut self) {
        self.notifications.clear();
    }

    pub fn set_media(&mut self, media: Option<MediaInfo>, now_ms: i64) {
        match media {
            None => {
                self.media = None;
                self.media_paused_at_ms = None;
            }
            Some(info) => {
                if info.playing {
                    self.media_paused_at_ms = None;
                } else if self.media_paused_at_ms.is_none() {
                    self.media_paused_at_ms = Some(now_ms);
                }
                self.media = Some(info);
            }
        }
    }

    pub fn open_preferred(&mut self, pinned: bool) {
        if self.fullscreen {
            return;
        }
        self.passing = None;
        self.open_at_ms = None;
        self.close_at_ms = None;
        self.pinned = pinned;
        self.typing_hold = false;
        self.floor = 0;
        self.open_page = if self.media.is_some() {
            Some(Page::Media)
        } else if self.countdown.is_some() {
            Some(Page::Utility)
        } else {
            Some(Page::Home)
        };
    }

    pub fn open_page(&mut self, page: Page, floor: u8, pinned: bool) {
        if self.fullscreen {
            return;
        }
        self.passing = None;
        self.open_at_ms = None;
        self.close_at_ms = None;
        self.pinned = pinned;
        self.typing_hold = false;
        self.open_page = Some(page);
        self.floor = if page == Page::Home { floor.min(1) } else { 0 };
    }

    pub fn toggle(&mut self) {
        if self.open_page.is_some() {
            self.close();
        } else {
            self.open_preferred(true);
        }
    }

    pub fn close(&mut self) {
        self.open_page = None;
        self.floor = 0;
        self.pinned = false;
        self.typing_hold = false;
        self.open_at_ms = None;
        self.close_at_ms = None;
    }

    pub fn dismiss_passing(&mut self) {
        self.passing = None;
    }

    pub fn hover_enter(&mut self, now_ms: i64) {
        self.hovered = true;
        self.close_at_ms = None;
        if let Some(p) = &mut self.passing {
            if p.item.can_wait() {
                if let Some(until) = p.until_ms {
                    p.remaining_ms = (until - now_ms).max(0);
                }
                p.until_ms = None;
            }
            return;
        }
        if self.open_page.is_none() && !self.fullscreen {
            self.open_at_ms = Some(now_ms + HOVER_OPEN_MS);
        }
    }

    pub fn hover_leave(&mut self, now_ms: i64) {
        self.hovered = false;
        self.open_at_ms = None;
        if let Some(p) = &mut self.passing {
            if p.item.can_wait() && p.until_ms.is_none() {
                let remain = p.remaining_ms.max(HOVER_CLOSE_GRACE_MS);
                p.until_ms = Some(now_ms + remain);
            }
            return;
        }
        if self.open_page.is_some() && !self.pinned {
            self.close_at_ms = Some(now_ms + HOVER_CLOSE_GRACE_MS);
        }
    }

    pub fn step_page(&mut self, delta: i32) {
        if let Some(page) = self.open_page {
            self.open_page = Some(page.step(delta));
            self.floor = 0;
        }
    }

    pub fn set_floor(&mut self, floor: u8) {
        if self.open_page == Some(Page::Home) {
            self.floor = floor.min(1);
        }
    }

    pub fn start_timer(&mut self, minutes: i64, now_ms: i64) {
        if minutes <= 0 {
            return;
        }
        let duration = (minutes * MS_PER_MINUTE).min(MAX_COUNTDOWN_MS);
        self.countdown = Some(Countdown::Running {
            ends_at_ms: now_ms + duration,
        });
        if matches!(self.passing.as_ref().map(|p| &p.item), Some(PassingItem::Elapsed { .. })) {
            self.passing = None;
        }
    }

    pub fn pause_or_resume_timer(&mut self, now_ms: i64) {
        if let Some(cd) = self.countdown {
            self.countdown = Some(match cd {
                Countdown::Running { ends_at_ms } => Countdown::Paused {
                    remaining_ms: (ends_at_ms - now_ms).max(0),
                },
                Countdown::Paused { remaining_ms } => Countdown::Running {
                    ends_at_ms: now_ms + remaining_ms,
                },
            });
        }
    }

    pub fn add_timer_minutes(&mut self, minutes: i64, now_ms: i64) {
        if let Some(cd) = self.countdown {
            let next = (cd.remaining_ms(now_ms) + minutes * MS_PER_MINUTE).clamp(0, MAX_COUNTDOWN_MS);
            if next <= 0 {
                self.countdown = None;
            } else if cd.is_running() {
                self.countdown = Some(Countdown::Running {
                    ends_at_ms: now_ms + next,
                });
            } else {
                self.countdown = Some(Countdown::Paused { remaining_ms: next });
            }
        }
    }

    pub fn stop_timer(&mut self) {
        self.countdown = None;
    }

    pub fn pin_app(&mut self, path: &str) -> bool {
        add_pin(&mut self.pinned_apps, path)
    }

    pub fn unpin_app(&mut self, path: &str) -> bool {
        remove_pin(&mut self.pinned_apps, path)
    }

    pub fn add_todo(&mut self, raw: &str) -> bool {
        add_todo(&mut self.todos, raw)
    }

    pub fn type_todo(&mut self, ch: char) {
        if !self.pinned {
            self.pinned = true;
            self.typing_hold = true;
        }
        self.todo_input.push(ch);
    }

    pub fn submit_todo(&mut self, now_ms: i64) -> bool {
        let text = std::mem::take(&mut self.todo_input);
        if std::mem::take(&mut self.typing_hold) {
            self.pinned = false;
            if !self.hovered && self.open_page.is_some() {
                self.close_at_ms = Some(now_ms + HOVER_CLOSE_GRACE_MS);
            }
        }
        self.add_todo(&text)
    }

    pub fn toggle_todo(&mut self, id: &str) -> bool {
        toggle_todo(&mut self.todos, id)
    }

    pub fn clear_done_todos(&mut self) -> bool {
        clear_done_todos(&mut self.todos)
    }

    pub fn record_clip(&mut self, text: &str) -> bool {
        remember_clip(&mut self.clips, text)
    }
}
