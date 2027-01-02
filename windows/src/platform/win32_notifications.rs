use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use windows::Foundation::Collections::IVectorView;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, ToastNotificationManager, ToastNotificationMode,
    UserNotification,
};

use crate::core::island::NotificationItem;

const POLL_EVERY: Duration = Duration::from_secs(1);
const TICKS_1601_TO_1970: i64 = 116_444_736_000_000_000;

pub enum FeedEvent {
    Arrived { item: NotificationItem, fresh: bool },
    Gone(String),
}

enum FeedCommand {
    Dismiss(u32),
    Clear(Vec<u32>),
}

pub struct NotificationFeed {
    events: Receiver<FeedEvent>,
    commands: Sender<FeedCommand>,
    paused: Arc<AtomicBool>,
}

impl NotificationFeed {
    pub fn start() -> Self {
        let (event_tx, events) = channel();
        let (commands, command_rx) = channel();
        let paused = Arc::new(AtomicBool::new(false));
        let pause = Arc::clone(&paused);
        thread::spawn(move || {
            let _ = listen(&event_tx, &command_rx, &pause);
        });
        Self { events, commands, paused }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn drain(&self) -> Vec<FeedEvent> {
        self.events.try_iter().collect()
    }

    pub fn dismiss(&self, id: &str) {
        if let Ok(id) = id.parse() {
            let _ = self.commands.send(FeedCommand::Dismiss(id));
        }
    }

    pub fn clear(&self, listed: &[NotificationItem]) {
        let _ = self.commands.send(FeedCommand::Clear(toast_ids(listed)));
    }
}

pub fn toast_ids(listed: &[NotificationItem]) -> Vec<u32> {
    listed.iter().filter_map(|item| item.id.parse().ok()).collect()
}

pub fn may_read(paused: bool, first: &mut bool) -> bool {
    *first |= paused;
    !paused
}

fn listen(
    events: &Sender<FeedEvent>,
    commands: &Receiver<FeedCommand>,
    paused: &AtomicBool,
) -> windows::core::Result<()> {
    let listener = UserNotificationListener::Current()?;
    let mut allowed =
        listener.RequestAccessAsync()?.get()? == UserNotificationListenerAccessStatus::Allowed;
    let mut known: HashSet<u32> = HashSet::new();
    let mut first = true;
    loop {
        if !allowed {
            allowed = listener.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed;
        }
        if may_read(paused.load(Ordering::Relaxed), &mut first) && allowed {
            let read = listener
                .GetNotificationsAsync(NotificationKinds::Toast)
                .and_then(|pending| pending.get());
            if let Ok(list) = read {
                if !publish(&list, &mut known, first, events) {
                    return Ok(());
                }
                first = false;
            }
        }
        match commands.recv_timeout(POLL_EVERY) {
            Ok(FeedCommand::Dismiss(id)) => {
                let _ = listener.RemoveNotification(id);
            }
            Ok(FeedCommand::Clear(ids)) => {
                for id in ids {
                    let _ = listener.RemoveNotification(id);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

fn publish(
    list: &IVectorView<UserNotification>,
    known: &mut HashSet<u32>,
    first: bool,
    events: &Sender<FeedEvent>,
) -> bool {
    let mut present = HashSet::new();
    let mut arrived = Vec::new();
    for entry in list {
        let Ok(id) = entry.Id() else { continue };
        present.insert(id);
        if !known.contains(&id) {
            if let Some(item) = read_item(id, &entry) {
                arrived.push(item);
            }
        }
    }
    arrived.sort_by_key(|item| item.at_ms);
    let fresh = !arrived.is_empty() && pops_up(first, notification_mode());
    for id in known.difference(&present) {
        if events.send(FeedEvent::Gone(id.to_string())).is_err() {
            return false;
        }
    }
    for item in arrived {
        if events.send(FeedEvent::Arrived { item, fresh }).is_err() {
            return false;
        }
    }
    *known = present;
    true
}

fn notification_mode() -> ToastNotificationMode {
    ToastNotificationManager::GetDefault()
        .and_then(|manager| manager.NotificationMode())
        .unwrap_or(ToastNotificationMode::Unrestricted)
}

pub fn pops_up(first: bool, mode: ToastNotificationMode) -> bool {
    !first && mode == ToastNotificationMode::Unrestricted
}

fn read_item(id: u32, entry: &UserNotification) -> Option<NotificationItem> {
    let app = entry
        .AppInfo()
        .and_then(|info| info.DisplayInfo())
        .and_then(|info| info.DisplayName())
        .map(|name| name.to_string())
        .unwrap_or_default();
    let texts = entry
        .Notification()
        .and_then(|n| n.Visual())
        .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
        .and_then(|b| b.GetTextElements())
        .ok()?;
    let mut lines = texts
        .into_iter()
        .filter_map(|line| line.Text().ok())
        .map(|line| line.to_string().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty());
    let title = lines.next().unwrap_or_else(|| app.clone());
    let body = lines.collect::<Vec<_>>().join(" ");
    let at_ms = entry
        .CreationTime()
        .map(|t| (t.UniversalTime - TICKS_1601_TO_1970) / 10_000)
        .unwrap_or(0);
    Some(NotificationItem { id: id.to_string(), app, title, body, icon: "bell".into(), at_ms })
}
