use std::cell::Cell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

use tiny_skia::Pixmap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_WIN,
    TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, KillTimer,
    LoadCursorW, LoadIconW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    UpdateLayeredWindow, CW_USEDEFAULT, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, ULW_ALPHA, WM_APP,
    WM_CHAR, WM_DESTROY, WM_DPICHANGED, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::core::calendar::{shift_month, DateTimeParts, YearMonth};
use crate::core::collections::DropAction;
use crate::core::island::{Face, IslandState, PassingItem};
use crate::core::tokens::{Page, UtilityWidget};
use crate::core::tuck::{is_video_app, Tuck, TuckAnim, TuckCue};
use crate::platform::config::AppConfig;
use crate::platform::win32_drop::{DropEvent, IslandDropTarget};
use crate::platform::win32_notifications::{FeedEvent, NotificationFeed};
use crate::platform::win32_probe::SystemProbe;
use crate::platform::win32_system::{
    control_media, is_autostart_enabled, is_dark_theme, is_fullscreen_active, local_time_parts, now_unix_ms,
    open_shell_target, perform_session_action, poll_battery, poll_keyboard_label, poll_media,
    poll_volume, press_toggle, read_clipboard_text, seek_media_us, set_brightness_percent,
    set_volume, switch_keyboard_layout, toggle_autostart, toggle_mute, write_clipboard_text,
    AudioWaveCapture,
};
use crate::platform::win32_updater::{cleanup_previous_binary, relaunch_current_exe, AutoUpdater};
use crate::render::ui::{FrameContext, HitAction, HitZone, Renderer};

const TIMER_TUCK: usize = 1;
const TIMER_POLL: usize = 2;
const TIMER_WAKE: usize = 3;
const HOTKEY_TOGGLE: i32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_DROP: u32 = WM_APP + 2;
const WM_UPDATE_READY: u32 = WM_APP + 3;
const WAVE_TIMER_MS: u32 = 33;
const PROBE_EVERY_MS: i64 = 4_000;
const SEEK_SETTLE_MS: i64 = 1_500;
const UPDATE_FIRST_DELAY_MS: i64 = 15_000;
const UPDATE_INTERVAL_MS: i64 = 86_400_000;

const MENU_TOGGLE: usize = 1001;
const MENU_AUTOSTART: usize = 1002;
const MENU_AUTO_UPDATE: usize = 1003;
const MENU_CHECK_UPDATE: usize = 1004;
const MENU_TUCK_AUTO: usize = 1010;
const MENU_TUCK_BASE: usize = 1011;
const MENU_EXIT: usize = 1099;

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

struct AppRuntime {
    hwnd: HWND,
    state: IslandState,
    tuck: Tuck,
    tuck_override: Option<TuckAnim>,
    renderer: Renderer,
    hits: Vec<HitZone>,
    shown_month: YearMonth,
    audio_wave: AudioWaveCapture,
    tuck_timer_ms: u32,
    last_tuck_tick: Instant,
    last_volume: f32,
    last_muted: bool,
    tracking_leave: bool,
    scale: f32,
    dirty: bool,
    feed: NotificationFeed,
    probe: SystemProbe,
    controls_shown: bool,
    probed_at_ms: i64,
    seeked_at_ms: i64,
    drawn_minute: Option<DateTimeParts>,
    paused_media_expired: bool,
    drops: Receiver<DropEvent>,
    typing_over: Option<HWND>,
    auto_update: bool,
    updater: AutoUpdater,
    next_update_check_ms: i64,
    relaunch_after_update: bool,
}

impl AppRuntime {
    fn new(hwnd: HWND, drops: Receiver<DropEvent>) -> Self {
        let cfg = AppConfig::load();
        let dt = local_time_parts();
        let mut state = IslandState::default();
        state.enable_tuck = cfg.enable_tuck;
        state.clock_24h = cfg.clock_24h;
        state.week_starts_monday = cfg.week_starts_monday;
        state.utility = cfg.utility;
        state.pinned_apps = cfg.pinned_apps;
        state.todos = cfg.todos;
        let dark = is_dark_theme();
        if let Some(t) = state.system.tiles.iter_mut().find(|t| t.id == "dark") {
            t.active = dark;
            t.detail = if dark { "Dark".into() } else { "Light".into() };
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let mut tuck = Tuck::new();
        tuck.set_today(dt.month, dt.day);
        if let Some(anim) = cfg.tuck_override {
            tuck.follow(Some(TuckCue::Fixed(anim)), false, true);
        } else {
            tuck.follow(Some(TuckCue::Idle), true, true);
        }
        Self {
            hwnd,
            state,
            tuck,
            tuck_override: cfg.tuck_override,
            renderer: Renderer::new(),
            hits: Vec::new(),
            shown_month: YearMonth { year: dt.year, month: dt.month },
            audio_wave: AudioWaveCapture::new(),
            tuck_timer_ms: 0,
            last_tuck_tick: Instant::now(),
            last_volume: -1.0,
            last_muted: false,
            tracking_leave: false,
            scale,
            dirty: true,
            feed: NotificationFeed::start(),
            probe: SystemProbe::default(),
            controls_shown: false,
            probed_at_ms: 0,
            seeked_at_ms: 0,
            drawn_minute: None,
            paused_media_expired: false,
            drops,
            typing_over: None,
            auto_update: cfg.auto_update,
            updater: AutoUpdater::default(),
            next_update_check_ms: now_unix_ms() + UPDATE_FIRST_DELAY_MS,
            relaunch_after_update: false,
        }
    }

    fn face_shows_controls(&self) -> bool {
        matches!(self.state.face(), Face::Page { page: Page::Home, floor: 1 })
    }

    fn wants_typing(&self) -> bool {
        self.state.open_page == Some(Page::Utility) && self.state.utility == UtilityWidget::Todo
    }

    fn take_keyboard(&mut self) {
        unsafe {
            if self.wants_typing() {
                let front = GetForegroundWindow();
                if front != self.hwnd {
                    if self.typing_over.is_none() {
                        self.typing_over = Some(front);
                    }
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
        }
    }

    fn give_keyboard_back(&mut self) {
        if self.wants_typing() {
            return;
        }
        if let Some(previous) = self.typing_over.take() {
            unsafe {
                if GetForegroundWindow() == self.hwnd {
                    let _ = SetForegroundWindow(previous);
                }
            }
        }
    }

    fn sync_probe(&mut self, now_ms: i64) {
        let shown = self.face_shows_controls();
        let opened = shown && !self.controls_shown;
        self.controls_shown = shown;
        if opened || (shown && now_ms - self.probed_at_ms >= PROBE_EVERY_MS) {
            self.probed_at_ms = now_ms;
            self.probe.request(opened);
        }
        if let Some(found) = self.probe.take() {
            found.apply(&mut self.state.system);
            self.dirty = true;
        }
    }

    fn read_feed(&mut self, now_ms: i64) {
        for event in self.feed.drain() {
            match event {
                FeedEvent::Arrived { item, fresh } if fresh && !self.state.fullscreen => {
                    self.state.push_notification(item, now_ms)
                }
                FeedEvent::Arrived { item, .. } => self.state.list_notification(item),
                FeedEvent::Gone(id) => self.state.dismiss_notification(&id),
            }
            self.dirty = true;
        }
    }

    fn read_drops(&mut self) {
        while let Ok(event) = self.drops.try_recv() {
            match event {
                DropEvent::Over(action) => self.state.drag = action,
                DropEvent::Dropped(action) => {
                    self.state.drag = None;
                    match action {
                        DropAction::PinApp { path, .. } => {
                            self.state.pin_app(&path);
                            self.save_config();
                            self.state.open_page(Page::Apps, 0, true);
                        }
                        DropAction::OpenLink { uri, .. } | DropAction::SearchWeb { uri, .. } => {
                            open_shell_target(&uri)
                        }
                    }
                }
            }
        }
        self.sync_timers(now_unix_ms());
        self.render();
    }

    fn save_config(&self) {
        let cfg = AppConfig {
            enable_tuck: self.state.enable_tuck,
            clock_24h: self.state.clock_24h,
            week_starts_monday: self.state.week_starts_monday,
            utility: self.state.utility,
            tuck_override: self.tuck_override,
            pinned_apps: self.state.pinned_apps.clone(),
            todos: self.state.todos.clone(),
            auto_update: self.auto_update,
        };
        cfg.save();
    }

    fn sync_tuck_cue(&mut self) {
        let today = local_time_parts();
        self.tuck.set_today(today.month, today.day);
        let face = self.state.face();
        let cue = if let Some(anim) = self.tuck_override {
            Some(TuckCue::Fixed(anim))
        } else if face == Face::CompactMedia {
            if let Some(media) = &self.state.media {
                if !media.playing {
                    Some(TuckCue::Fixed(TuckAnim::Sleep))
                } else if is_video_app(&media.identity, &media.title, media.length_us) {
                    Some(TuckCue::Fixed(TuckAnim::Read))
                } else {
                    Some(TuckCue::Fixed(TuckAnim::Listen))
                }
            } else {
                Some(TuckCue::Idle)
            }
        } else {
            Some(TuckCue::Idle)
        };
        self.tuck.follow(cue, self.tuck_override.is_none(), false);
    }

    fn sync_timers(&mut self, now_ms: i64) {
        let face = self.state.face();
        let tuck_active = self.state.enable_tuck && !self.state.fullscreen && face.is_tuck_host();
        let wave_needed = !self.state.fullscreen
            && matches!(face, Face::CompactMedia | Face::Split)
            && self.state.media.as_ref().is_some_and(|m| m.playing);
        let wanted_tuck_ms = if wave_needed {
            WAVE_TIMER_MS
        } else if !tuck_active {
            0
        } else if self.tuck.is_calm() {
            66
        } else {
            33
        };
        if wanted_tuck_ms != self.tuck_timer_ms {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TUCK);
                if wanted_tuck_ms > 0 {
                    self.last_tuck_tick = Instant::now();
                    let _ = SetTimer(self.hwnd, TIMER_TUCK, wanted_tuck_ms, None);
                }
            }
            self.tuck_timer_ms = wanted_tuck_ms;
        }

        self.audio_wave.set_running(wave_needed);

        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_WAKE);
            if let Some(wake_at) = self.state.next_wake_ms(now_ms) {
                let delay = (wake_at - now_ms).clamp(16, 30_000) as u32;
                let _ = SetTimer(self.hwnd, TIMER_WAKE, delay, None);
            }
        }
    }

    fn poll_system(&mut self) {
        let now_ms = now_unix_ms();
        if self.auto_update && now_ms >= self.next_update_check_ms {
            self.next_update_check_ms = now_ms + UPDATE_INTERVAL_MS;
            self.updater.trigger(self.hwnd, WM_UPDATE_READY);
        }
        self.read_feed(now_ms);
        let fs_now = is_fullscreen_active(self.hwnd);
        if fs_now != self.state.fullscreen {
            self.state.fullscreen = fs_now;
            self.feed.set_paused(fs_now);
            if fs_now {
                self.state.close();
                unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
            } else {
                unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
            }
            self.dirty = true;
        }
        if self.state.fullscreen {
            self.sync_timers(now_ms);
            return;
        }

        let (bat, chg) = poll_battery();
        if self.state.system.battery_percent != bat || self.state.system.battery_charging != chg {
            self.state.system.battery_percent = bat;
            self.state.system.battery_charging = chg;
            self.dirty = true;
        }
        let kb = poll_keyboard_label();
        if self.state.system.keyboard_layout != kb {
            self.state.system.keyboard_layout = kb;
            self.dirty = true;
        }
        if let Some((vol, muted)) = poll_volume() {
            let changed = self.last_volume >= 0.0
                && ((vol - self.last_volume).abs() >= 0.015 || muted != self.last_muted);
            self.state.system.volume = vol;
            self.state.system.volume_muted = muted;
            self.last_volume = vol;
            self.last_muted = muted;
            if changed {
                let icon = if muted || vol <= 0.01 { "volume-muted" } else { "volume-high" };
                self.state.admit(
                    PassingItem::Level {
                        icon: icon.into(),
                        label: "Volume".into(),
                        value: if muted { 0.0 } else { vol },
                        max_level: 1.0,
                    },
                    now_ms,
                );
                self.dirty = true;
            }
        }
        let media = poll_media(now_ms);
        let same_song = self.state.media.as_ref().map(|m| (&m.title, m.playing))
            == media.as_ref().map(|m| (&m.title, m.playing));
        let expired = self.state.media.is_none() && media.as_ref().is_some_and(|m| !m.playing);
        if !same_song && !(expired && self.paused_media_expired) {
            self.state.set_media(media, now_ms);
            self.dirty = true;
        } else if let (Some(shown), Some(found)) = (&mut self.state.media, media) {
            if now_ms - self.seeked_at_ms >= SEEK_SETTLE_MS {
                *shown = found;
            }
            self.dirty |= shown.playing && self.state.open_page == Some(Page::Media);
        }
        let had_media = self.state.media.is_some();
        if self.state.open_page == Some(Page::Utility) && self.state.utility == crate::core::tokens::UtilityWidget::Clipboard {
            if let Some(clip) = read_clipboard_text() {
                if self.state.record_clip(&clip) {
                    self.dirty = true;
                }
            }
        }
        self.state.settle(now_ms);
        self.paused_media_expired = self.state.media.is_none() && (had_media || self.paused_media_expired);
        self.sync_probe(now_ms);
        self.dirty |= self.state.open_page.is_some() && self.drawn_minute != Some(local_time_parts());
        self.sync_tuck_cue();
        self.sync_timers(now_ms);
        if self.dirty {
            self.render();
        }
    }

    fn render(&mut self) {
        if self.state.fullscreen {
            return;
        }
        self.dirty = false;
        let now_ms = now_unix_ms();
        let dt = local_time_parts();
        self.drawn_minute = Some(dt);
        self.give_keyboard_back();
        let (log_w, log_h) = Renderer::surface_logical_size(&self.state);
        let pw = (log_w * self.scale).ceil().max(1.0) as u32;
        let ph = (log_h * self.scale).ceil().max(1.0) as u32;
        let Some(mut pm) = Pixmap::new(pw, ph) else { return };

        let ctx = FrameContext {
            now_ms,
            dt,
            shown_month: self.shown_month,
            wave_levels: self.audio_wave.levels(),
            scale: self.scale,
            pad_x: 4.0,
            pad_y: 4.0,
        };
        self.hits = self.renderer.render_into(&mut pm, &self.state, &self.tuck, &ctx);

        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let win_x = (screen_w - pw as i32) / 2;
        let win_y = (2.0 * self.scale).round() as i32;
        present_layered(self.hwnd, &pm, win_x, win_y);
    }

    fn handle_click(&mut self, lx: f32, ly: f32) {
        let now_ms = now_unix_ms();
        let matched = self.hits.iter().rev().find(|z| z.rect.contains(lx, ly)).cloned();
        let Some(zone) = matched else {
            self.take_keyboard();
            return;
        };
        match zone.action {
            HitAction::TogglePill => self.state.toggle(),
            HitAction::DismissPassing => self.state.dismiss_passing(),
            HitAction::SelectPage(page) => self.state.open_page(page, 0, true),
            HitAction::SelectFloor(floor) => self.state.set_floor(floor),
            HitAction::PrevMonth => self.shown_month = shift_month(self.shown_month, -1),
            HitAction::NextMonth => self.shown_month = shift_month(self.shown_month, 1),
            HitAction::TodayMonth => {
                let dt = local_time_parts();
                self.shown_month = YearMonth { year: dt.year, month: dt.month };
            }
            HitAction::LaunchApp(path) => {
                self.state.close();
                open_shell_target(&path);
            }
            HitAction::RemoveApp(path) => {
                self.state.unpin_app(&path);
                self.save_config();
            }
            HitAction::SessionAction(act) => {
                self.state.close();
                perform_session_action(act);
            }
            HitAction::NextLayout => switch_keyboard_layout(),
            HitAction::ToggleMute => {
                toggle_mute();
                if let Some((v, m)) = poll_volume() {
                    self.state.system.volume = v;
                    self.state.system.volume_muted = m;
                }
            }
            HitAction::SetVolume(_) => {
                let frac = ((lx - zone.rect.x) / zone.rect.w.max(1.0)).clamp(0.0, 1.0);
                set_volume(frac);
                self.state.system.volume = frac;
                self.state.system.volume_muted = false;
            }
            HitAction::SetBrightness(_) => {
                let frac = ((lx - zone.rect.x) / zone.rect.w.max(1.0)).clamp(0.05, 1.0);
                set_brightness_percent(frac);
                self.state.system.brightness = frac;
            }
            HitAction::PressToggle(id) => {
                press_toggle(&mut self.state.system, id);
                self.probed_at_ms = now_ms;
            }
            HitAction::MediaPrev => control_media("previous"),
            HitAction::MediaToggle => control_media("toggle"),
            HitAction::MediaNext => control_media("next"),
            HitAction::MediaSkip(secs) => {
                if let Some(m) = &mut self.state.media {
                    let next = m.skipped_position_us(now_ms, secs);
                    seek_media_us(next);
                    m.position_us = next;
                    m.sampled_at_ms = now_ms;
                    self.seeked_at_ms = now_ms;
                }
            }
            HitAction::MediaSeek(_) => {
                if let Some(m) = &mut self.state.media {
                    let frac = ((lx - zone.rect.x) / zone.rect.w.max(1.0)).clamp(0.0, 1.0);
                    let next = (m.length_us as f64 * frac as f64) as i64;
                    seek_media_us(next);
                    m.position_us = next;
                    m.sampled_at_ms = now_ms;
                    self.seeked_at_ms = now_ms;
                }
            }
            HitAction::DismissNotification(id) => {
                self.feed.dismiss(&id);
                self.state.dismiss_notification(&id);
            }
            HitAction::ClearNotifications => {
                self.feed.clear(&self.state.notifications);
                self.state.clear_notifications();
            }
            HitAction::TimerStart(mins) => self.state.start_timer(mins, now_ms),
            HitAction::TimerPauseResume => self.state.pause_or_resume_timer(now_ms),
            HitAction::TimerAdd(mins) => self.state.add_timer_minutes(mins, now_ms),
            HitAction::TimerStop => self.state.stop_timer(),
            HitAction::TodoToggle(id) => {
                self.state.toggle_todo(&id);
                self.save_config();
            }
            HitAction::TodoClearDone => {
                self.state.clear_done_todos();
                self.save_config();
            }
            HitAction::ClipCopy(id) => {
                if let Some(c) = self.state.clips.iter().find(|c| c.id == id) {
                    write_clipboard_text(&c.text);
                }
            }
            HitAction::ClipClear => self.state.clips.clear(),
            HitAction::SelectUtility(w) => {
                self.state.utility = w;
                self.save_config();
            }
            HitAction::ToggleTuck => {
                self.state.enable_tuck = !self.state.enable_tuck;
                self.save_config();
            }
            HitAction::ToggleClock24h => {
                self.state.clock_24h = !self.state.clock_24h;
                self.save_config();
            }
        }
        self.take_keyboard();
        self.sync_probe(now_ms);
        self.sync_tuck_cue();
        self.sync_timers(now_ms);
        self.render();
    }

    fn show_tray_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let add_item = |id: usize, label: &str, checked: bool| {
                let w = wide_null(label);
                let flags = MF_STRING | if checked { MF_CHECKED } else { Default::default() };
                let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
            };
            add_item(MENU_TOGGLE, "Toggle Tuck Island (Win+Alt+I)", false);
            add_item(MENU_AUTOSTART, "Start with Windows", is_autostart_enabled());
            add_item(MENU_AUTO_UPDATE, "Auto-update", self.auto_update);
            add_item(MENU_CHECK_UPDATE, "Check for updates now", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(MENU_TUCK_AUTO, "Tuck: Auto", self.tuck_override.is_none());
            for (i, &anim) in TuckAnim::ALL.iter().enumerate() {
                add_item(MENU_TUCK_BASE + i, &format!("Tuck: {}", anim.name()), self.tuck_override == Some(anim));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(MENU_EXIT, "Exit Tuck Island", false);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN | windows::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD, pt.x, pt.y, 0, self.hwnd, None);
            let _ = DestroyMenu(menu);
            let id = cmd.0 as usize;
            let now_ms = now_unix_ms();
            if id == MENU_TOGGLE {
                self.state.toggle();
            } else if id == MENU_AUTOSTART {
                let _ = toggle_autostart();
            } else if id == MENU_AUTO_UPDATE {
                self.auto_update = !self.auto_update;
                if self.auto_update {
                    self.next_update_check_ms = now_ms + UPDATE_FIRST_DELAY_MS;
                }
                self.save_config();
            } else if id == MENU_CHECK_UPDATE {
                self.next_update_check_ms = now_ms + UPDATE_INTERVAL_MS;
                self.updater.trigger(self.hwnd, WM_UPDATE_READY);
            } else if id == MENU_TUCK_AUTO {
                self.tuck_override = None;
                self.save_config();
            } else if id >= MENU_TUCK_BASE && id < MENU_TUCK_BASE + TuckAnim::ALL.len() {
                let anim = TuckAnim::ALL[id - MENU_TUCK_BASE];
                self.tuck_override = Some(anim);
                self.tuck.follow(Some(TuckCue::Fixed(anim)), false, true);
                self.save_config();
            } else if id == MENU_EXIT {
                let _ = DestroyWindow(self.hwnd);
                return;
            }
            self.sync_tuck_cue();
            self.sync_timers(now_ms);
            self.render();
        }
    }
}

fn present_layered(hwnd: HWND, pm: &Pixmap, x: i32, y: i32) {
    let w = pm.width() as i32;
    let h = pm.height() as i32;
    unsafe {
        let screen_dc = GetDC(HWND::default());
        let mem_dc: HDC = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
                for (src_px, dst_px) in pm.data().chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = src_px[3];
                }
            }
            let old = SelectObject(mem_dc, bmp);
            let dst_pt = POINT { x, y };
            let size = SIZE { cx: w, cy: h };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, screen_dc, Some(&dst_pt), Some(&size), mem_dc, Some(&src_pt), COLORREF(0), Some(&blend), ULW_ALPHA);
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
            let _ = SelectObject(mem_dc, old);
            let _ = DeleteObject(HBITMAP(bmp.0));
        }
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND::default(), screen_dc);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppRuntime;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;
    let now_ms = now_unix_ms();

    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_TUCK {
                let dt = app.last_tuck_tick.elapsed().as_secs_f32();
                app.last_tuck_tick = Instant::now();
                app.tuck.advance(dt);
                app.sync_timers(now_ms);
                app.render();
            } else if wparam.0 == TIMER_POLL {
                app.poll_system();
            } else if wparam.0 == TIMER_WAKE {
                app.state.settle(now_ms);
                app.sync_tuck_cue();
                app.sync_timers(now_ms);
                app.render();
            }
            LRESULT(0)
        }
        WM_DROP => {
            app.read_drops();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            app.scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            app.render();
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_TOGGLE {
                app.state.toggle();
                app.sync_tuck_cue();
                app.sync_timers(now_ms);
                app.render();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !app.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                app.tracking_leave = true;
                app.state.hover_enter(now_ms);
                app.sync_timers(now_ms);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.tracking_leave = false;
            app.state.hover_leave(now_ms);
            app.sync_timers(now_ms);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px = (lparam.0 & 0xFFFF) as i16 as f32 / app.scale;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / app.scale;
            app.handle_click(px, py);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if app.state.open_page == Some(Page::Home) {
                app.state.set_floor(if delta < 0 { 1 } else { 0 });
                app.take_keyboard();
                app.sync_probe(now_ms);
                app.render();
            } else if app.state.open_page.is_some() {
                app.state.step_page(if delta < 0 { 1 } else { -1 });
                app.take_keyboard();
                app.sync_probe(now_ms);
                app.render();
            }
            LRESULT(0)
        }
        WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if app.state.open_page.is_some() {
                app.state.step_page(if delta > 0 { 1 } else { -1 });
                app.take_keyboard();
                app.sync_probe(now_ms);
                app.render();
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B && app.state.open_page.is_some() {
                app.state.close();
                app.sync_tuck_cue();
                app.sync_timers(now_ms);
                app.render();
            } else if wparam.0 == 0x25 {
                app.state.step_page(-1);
                app.render();
            } else if wparam.0 == 0x27 {
                app.state.step_page(1);
                app.render();
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if app.state.open_page == Some(Page::Utility)
                && app.state.utility == crate::core::tokens::UtilityWidget::Todo
            {
                let code = wparam.0 as u32;
                if code == 13 {
                    if app.state.submit_todo(now_ms) {
                        app.save_config();
                    }
                    app.sync_timers(now_ms);
                    app.render();
                } else if code == 8 {
                    app.state.todo_input.pop();
                    app.render();
                } else if let Some(ch) = char::from_u32(code) {
                    if !ch.is_control() && app.state.todo_input.len() < 120 {
                        app.state.type_todo(ch);
                        app.render();
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY => {
            if lparam.0 as u32 == WM_RBUTTONUP {
                app.show_tray_menu();
            } else if lparam.0 as u32 == WM_LBUTTONDOWN {
                app.state.toggle();
                app.sync_tuck_cue();
                app.sync_timers(now_ms);
                app.render();
            }
            LRESULT(0)
        }
        WM_UPDATE_READY => {
            app.relaunch_after_update = true;
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = RevokeDragDrop(hwnd);
            let _ = KillTimer(hwnd, TIMER_TUCK);
            let _ = KillTimer(hwnd, TIMER_POLL);
            let _ = KillTimer(hwnd, TIMER_WAKE);
            let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_event_loop() -> Result<(), String> {
    unsafe {
        let single = CreateMutexW(None, false, w!("Local\\TuckIslandWindow")).map_err(|e| e.to_string())?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(single);
            return Ok(());
        }
        cleanup_previous_binary();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None).map_err(|e| e.to_string())?;
        let hinst: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.to_string())?.into();
        let class_name = wide_null("TuckIslandWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            136,
            78,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| e.to_string())?;

        let (drop_tx, drops) = channel();
        let drop_target: IDropTarget = IslandDropTarget { hwnd, message: WM_DROP, events: drop_tx, accepts: Cell::new(false) }.into();
        let _ = RegisterDragDrop(hwnd, &drop_target);
        let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE, HOT_KEY_MODIFIERS(MOD_WIN.0 | MOD_ALT.0), b'I' as u32);

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
            ..Default::default()
        };
        for (i, ch) in "Tuck Island".encode_utf16().enumerate() {
            nid.szTip[i] = ch;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut runtime = Box::new(AppRuntime::new(hwnd, drops));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *runtime as *mut AppRuntime as isize);

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(hwnd, TIMER_POLL, 1000, None);
        runtime.poll_system();
        runtime.render();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        let should_relaunch = runtime.relaunch_after_update;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(runtime);
        let _ = CloseHandle(single);
        if should_relaunch {
            relaunch_current_exe();
        }
        Ok(())
    }
}
