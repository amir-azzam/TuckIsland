//! Volume, brightness, switches, battery, power. The way to the settings.
//! Wi-Fi, Bluetooth and sound output open a list of their own, on this same page.
use super::prelude::*;
use crate::sys::control::{Device, DeviceKind, Network, PowerMode, Session, Switch, Trouble};
use std::sync::Arc;

const BAR: f32 = 32.0;
const SLIDER: f32 = 28.0;
/// Between the two sliders.
const BETWEEN: f32 = 4.0;
const TILE_H: f32 = 72.0;
const GAP: f32 = 8.0;
const NOTE: f32 = 20.0;
/// The corner of a split tile that opens its list.
const CORNER: f32 = 30.0;
const HEAD: f32 = 32.0;
const UNDER: f32 = 4.0;
const ROW: f32 = 32.0;
const FIELD: f32 = 40.0;
const FOOT: f32 = 40.0;
const EMPTY: f32 = 64.0;
const MASK: char = '\u{2022}';
/// WPA allows 63 characters, or 64 as hex.
const LONGEST: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum View { #[default] Main, Wifi, Bluetooth, Output }

/// A password being typed. It never moves in memory, and is overwritten when it goes.
struct Secret(String);
impl Default for Secret { fn default() -> Self { Self(String::with_capacity(LONGEST * 4)) } }
impl Secret {
    fn cut(&mut self, at: usize) {
        // zeroes are valid UTF-8
        for b in unsafe { self.0.as_bytes_mut() }.iter_mut().skip(at) { unsafe { std::ptr::write_volatile(b, 0) } }
        self.0.truncate(at);
    }
    fn wipe(&mut self) { self.cut(0); }
    fn long(&self) -> usize { self.0.chars().count() }
    /// Takes over what a field did to a row of dots: it only cuts from the end and adds at the end.
    fn follow(&mut self, dots: &str) {
        let kept = dots.chars().take(self.long()).take_while(|&c| c == MASK).count();
        let at = self.0.char_indices().nth(kept).map_or(self.0.len(), |c| c.0);
        self.cut(at);
        for c in dots.chars().skip(kept).take(LONGEST - kept.min(LONGEST)) { self.0.push(c); }
    }
}
impl Drop for Secret { fn drop(&mut self) { self.wipe(); } }

#[derive(Default)]
pub struct Control {
    view: View,
    /// The network whose password row is open.
    open: Option<String>,
    password: Secret,
    show: bool,
    /// The network last asked for.
    tried: Option<String>,
    /// `look_around` is on.
    looking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What { Flip(Switch), Power, Quiet, Vpn(usize), Output, Mic }

fn tiles(app: &App) -> Vec<What> {
    let c = &app.control;
    let mut v = vec![];
    if c.wifi.is_some() { v.push(What::Flip(Switch::Wifi)); }
    if c.bluetooth.is_some() { v.push(What::Flip(Switch::Bluetooth)); }
    if c.power_mode.is_some() { v.push(What::Power); }
    if c.night_light.is_some() { v.push(What::Flip(Switch::NightLight)); }
    v.push(What::Flip(Switch::DarkMode));
    v.push(What::Quiet);
    if c.airplane.is_some() { v.push(What::Flip(Switch::Airplane)); }
    v.extend((0..c.vpns.len().min(3)).map(What::Vpn));
    if !app.audio.outputs.is_empty() { v.push(What::Output); }
    if app.audio.mic_muted.is_some() { v.push(What::Mic); }
    v
}

/// The bar and the sliders.
fn above(app: &App) -> f32 {
    let sliders = if app.control.brightness.is_some() { 2.0 * SLIDER + BETWEEN } else { SLIDER };
    BAR + GAP + sliders + GAP
}

fn note_height(app: &App) -> f32 { if app.audio.mic_in_use.is_empty() && app.audio.camera_in_use.is_empty() { 0.0 } else { NOTE } }

/// A tile's height and the gap under it: a little tighter when four rows and the line under them would not fit.
fn tile_size(app: &App) -> (f32, f32) {
    let rows = tiles(app).len().div_ceil(3) as f32;
    if above(app) + rows * (TILE_H + GAP) - GAP + note_height(app) <= MAX_HEIGHT { (TILE_H, GAP) } else { (68.0, 6.0) }
}

fn next_mode(m: PowerMode) -> PowerMode {
    match m { PowerMode::Saver => PowerMode::Balanced, PowerMode::Balanced => PowerMode::Performance, PowerMode::Performance => PowerMode::Saver }
}

/// Windows' battery glyphs come in tenths, and the charging ones are not in one run.
fn battery_glyph(percent: u8, charging: bool) -> char {
    let tenth = (percent.min(100) as u32 + 5) / 10;
    let code = match (charging, tenth) { (false, 10) => 0xE83F, (false, n) => 0xE850 + n, (true, 10) => 0xEA93, (true, 9) => 0xE83E, (true, n) => 0xE85A + n };
    char::from_u32(code).unwrap_or('\u{E83F}')
}

/// Who is listening or watching, or nothing.
fn in_use(ui: &Ui, mic: &[String], camera: &[String]) -> Option<String> {
    let names = |a: &[String], b: &[String]| { let mut v: Vec<&str> = vec![]; for n in a.iter().chain(b) { if !n.is_empty() && !v.contains(&n.as_str()) { v.push(n); } } v.join(", ") };
    let (words, who) = match (!mic.is_empty(), !camera.is_empty()) {
        (true, true) => ("Camera and microphone in use", names(camera, mic)),
        (true, false) => ("Microphone in use", names(mic, &[])),
        (false, true) => ("Camera in use", names(camera, &[])),
        _ => return None,
    };
    Some(if who.is_empty() { ui.t(words).to_string() } else { format!("{}: {who}", ui.t(words)) })
}

impl Control {
    fn main_height(&self, app: &App) -> f32 {
        let rows = tiles(app).len().div_ceil(3) as f32;
        let (high, gap) = tile_size(app);
        above(app) + rows * (high + gap) - gap + note_height(app)
    }

    fn main(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        bar(ui, Rect::new(r.x, r.y, r.w, BAR), app);
        let mut y = r.y + BAR + GAP;

        let (volume, muted) = (app.audio.volume, app.audio.muted);
        if ui.icon_button(id("mute", 0), Rect::new(r.x, y, SLIDER, SLIDER), if muted { '\u{E74F}' } else { '\u{E767}' }, 16.0) {
            app.audio.muted = !muted;
            app.ask(|s| s.audio.set_muted(!muted));
        }
        let track = Rect::new(r.x + 36.0, y, r.w - 36.0, SLIDER);
        if let Some(v) = ui.slider(id("volume", 0), track, volume) {
            app.audio.volume = v;
            app.ask(|s| s.audio.set_volume(v));
        }
        y += SLIDER;
        if let Some(b) = app.control.brightness {
            y += BETWEEN;
            ui.icon('\u{E706}', Rect::new(r.x, y, SLIDER, SLIDER), 16.0, TEXT);
            if let Some(v) = ui.slider(id("brightness", 0), Rect { y, ..track }, b) {
                app.control.brightness = Some(v);
                app.ask(|s| s.control.set_brightness(v));
            }
            y += SLIDER;
        }
        y += GAP;

        let line = in_use(ui, &app.audio.mic_in_use, &app.audio.camera_in_use);
        let list = tiles(app);
        let w = (r.w - 2.0 * GAP) / 3.0;
        let (high, gap) = tile_size(app);
        for (n, what) in list.iter().enumerate() {
            let cell = Rect::new(r.x + (w + GAP) * (n % 3) as f32, y + (high + gap) * (n / 3) as f32, w, high);
            if let Some(to) = tile(ui, cell, *what, app) { self.go(to); ui.again(); }
        }
        if let Some(line) = line {
            ui.text(&line, Rect::new(r.x, r.bottom() - 16.0, r.w, 16.0), SMALL.center());
        }
    }

    fn go(&mut self, to: View) {
        self.view = to;
        self.open = None;
        self.password.wipe();
        self.show = false;
    }

    /// Scanning runs only while the Wi-Fi or Bluetooth list is on screen.
    fn look(&mut self, app: &App) {
        let on = matches!(self.view, View::Wifi | View::Bluetooth);
        if on != self.looking { self.looking = on; app.ask(|s| s.control.look_around(on)); }
    }

    fn list_height(&self, app: &App) -> f32 {
        let c = &app.control;
        let trouble = trouble_words(self.view, c.trouble).map_or(0.0, |_| NOTE);
        let body = match self.view {
            View::Main => 0.0,
            View::Wifi if c.wifi != Some(true) => EMPTY,
            View::Wifi if c.trouble == Some(Trouble::NeedsLocation) => EMPTY + FOOT,
            View::Wifi => trouble + if c.networks.is_empty() { EMPTY } else { c.networks.len() as f32 * ROW + if self.open.as_ref().is_some_and(|o| c.networks.iter().any(|n| n.name == *o && !n.connected)) { FIELD } else { 0.0 } },
            View::Bluetooth => FOOT + trouble + if c.bluetooth != Some(true) || c.devices.is_empty() { EMPTY } else { c.devices.len() as f32 * ROW },
            View::Output => app.audio.outputs.len() as f32 * ROW,
        };
        HEAD + UNDER + body
    }

    /// Back, the list's name, and its switch.
    fn head(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let back = Rect::new(r.x, r.y + 2.0, 28.0, 28.0);
        ui.tip(id("back", 0), back, "Back");
        if ui.icon_button(id("back", 0), back, if ui.arabic { '\u{E72A}' } else { '\u{E72B}' }, 14.0) { self.go(View::Main); ui.again(); }
        let (name, switch) = match self.view {
            View::Wifi => ("Wi-Fi", app.control.wifi.map(|on| (Switch::Wifi, on))),
            View::Bluetooth => ("Bluetooth", app.control.bluetooth.map(|on| (Switch::Bluetooth, on))),
            _ => ("Sound output", None),
        };
        ui.label(name, Rect::new(r.x + 36.0, r.y, r.w - 80.0, HEAD), TITLE);
        if let Some((which, on)) = switch {
            if ui.toggle(id("list switch", which as usize), Rect::new(r.right() - 38.0, r.y, 38.0, HEAD), on) { flip(app, which, on); ui.again(); }
        }
    }

    fn wifi(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        if app.control.wifi != Some(true) { ui.empty(r, "Wi-Fi is off."); return; }
        if app.control.trouble == Some(Trouble::NeedsLocation) {
            ui.label("Windows shows network names only to apps that may use your location.", Rect::new(r.x + 20.0, r.y + 10.0, r.w - 40.0, 40.0), Text { color: SOFT, ..BODY.center().lines(2) });
            if ui.button(id("location", 0), Rect::new(r.cx() - 90.0, r.y + EMPTY, 180.0, 32.0), "Location settings", true) { open_settings(app, "ms-settings:privacy-location"); }
            return;
        }
        let r = trouble_line(ui, r, self.view, app.control.trouble);
        if app.control.networks.is_empty() { ui.empty(r, "Looking for networks..."); return; }

        let networks = app.control.networks.clone();
        let open = self.open.clone().filter(|o| networks.iter().any(|n| n.name == *o && !n.connected));
        if open.is_none() { self.password.wipe(); }
        let total = networks.len() as f32 * ROW + if open.is_some() { FIELD } else { 0.0 };
        ui.scroll(id("networks", 0), r, total, |ui, top| {
            let w = if total > r.h { r.w - 8.0 } else { r.w };
            // a password row near the bottom is brought up into sight
            let under = open.as_ref().and_then(|o| networks.iter().position(|n| n.name == *o)).map_or(0.0, |k| (top + (k + 1) as f32 * ROW + FIELD - r.bottom()).max(0.0));
            let mut y = top - under;
            for n in &networks {
                let row = Rect::new(r.x, y, w, ROW);
                let mine = self.open.as_deref() == Some(n.name.as_str()) && !n.connected;
                y += ROW + if open.as_deref() == Some(n.name.as_str()) { FIELD } else { 0.0 };
                if !mine && (row.bottom() < r.y || row.y > r.bottom()) { continue; }
                self.network(ui, row, n, app);
                if self.open.as_deref() == Some(n.name.as_str()) && !n.connected { self.join_row(ui, Rect::new(row.x, row.bottom(), row.w, FIELD), n, app); }
            }
        });
    }

    fn network(&mut self, ui: &mut Ui, row: Rect, n: &Network, app: &mut App) {
        let key = id(&n.name, 0) as usize;
        let joining = !n.connected && app.control.joining.as_deref() == Some(n.name.as_str());
        let end = if n.connected { 92.0 } else { 0.0 };
        let main = Rect::new(row.x, row.y, row.w - end, row.h);
        let pressed = ui.click(id("network", key), main);
        if ui.hot(main) && !n.connected { ui.rect(main, 6.0, TILE_HOT); }
        bars(ui, Rect::new(row.x + 6.0, row.cy() - 7.0, 18.0, 14.0), n.bars);
        let mut right = main.right() - 4.0;
        if n.locked {
            right -= 18.0;
            ui.icon('\u{E72E}', Rect::new(right, row.y, 18.0, row.h), 12.0, SOFT);
        }
        if let Some(state) = if n.connected { Some("Connected") } else if joining { Some("Connecting...") } else { None } {
            let w = ui.g.measure(ui.t(state), SMALL) + 4.0;
            right -= w + 4.0;
            ui.label(state, Rect::new(right, row.y, w, row.h), Text { color: ACCENT, ..SMALL });
        }
        ui.text(&n.name, Rect::new(row.x + 34.0, row.y, right - row.x - 34.0 - 6.0, row.h), BODY);
        if n.connected {
            if small(ui, id("leave", key), Rect::new(row.right() - 88.0, row.cy() - 12.0, 88.0, 24.0), "Disconnect", false) { app.ask(|s| s.control.leave()); }
        } else if pressed && !joining {
            let wrong = app.control.trouble == Some(Trouble::WrongPassword) && self.tried.as_deref() == Some(n.name.as_str());
            self.password.wipe();
            self.show = false;
            if (n.known && !(wrong && n.simple)) || !n.locked {
                self.open = None;
                self.join(app, &n.name, false);
            } else {
                self.open = Some(n.name.clone());
                if n.simple { ui.m.focus = Some(id("password", key)); }
            }
            ui.again();
        }
    }

    fn join_row(&mut self, ui: &mut Ui, r: Rect, n: &Network, app: &mut App) {
        let key = id(&n.name, 0) as usize;
        if !n.simple {
            if ui.button(id("setup", key), Rect::new(r.x + 34.0, r.y + 4.0, 220.0, 32.0), "Set up in Windows settings", false) { open_settings(app, "ms-settings:network-wifi"); }
            return;
        }
        let field = Rect::new(r.x + 34.0, r.y + 4.0, r.w - 34.0 - 36.0 - 68.0, 32.0);
        // before the field: it gives the keyboard back to a field that is still to be drawn
        let eye = Rect::new(field.right() + 4.0, field.y + 2.0, 28.0, 28.0);
        ui.tip(id("eye", key), eye, if self.show { "Hide password" } else { "Show password" });
        if ui.icon_button(id("eye", key), eye, if self.show { '\u{ED1A}' } else { '\u{E7B3}' }, 14.0) {
            self.show = !self.show;
            ui.m.focus = Some(id("password", key));
            ui.again();
        }
        let enter = if self.show {
            let enter = ui.field(id("password", key), field, &mut self.password.0, "Password");
            if self.password.long() > LONGEST { let at = self.password.0.char_indices().nth(LONGEST).map_or(self.password.0.len(), |c| c.0); self.password.cut(at); }
            enter
        } else {
            // the field only ever sees dots and the keys just typed
            let mut dots = Secret::default();
            dots.0.extend(std::iter::repeat_n(MASK, self.password.long()));
            let enter = ui.field(id("password", key), field, &mut dots.0, "Password");
            self.password.follow(&dots.0);
            enter
        };
        // Escape dropped the typing
        if ui.m.escaped { self.open = None; self.password.wipe(); ui.again(); return; }
        let enough = self.password.long() >= 8;
        let go = ui.button(id("join", key), Rect::new(r.right() - 64.0, field.y, 64.0, 32.0), "Join", enough);
        if (go || enter) && enough {
            self.join(app, &n.name, true);
            self.open = None;
            ui.again();
        }
    }

    fn join(&mut self, app: &mut App, name: &str, with_password: bool) {
        let password = with_password.then_some(self.password.0.as_str());
        app.ask(|s| s.control.join(name, password));
        self.password.wipe();
        self.show = false;
        self.tried = Some(name.to_string());
        app.control.joining = Some(name.to_string());
        app.control.trouble = None;
    }

    fn bluetooth(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let add = Rect::new(r.x, r.bottom() - 32.0, r.w, 32.0);
        if ui.button(id("add device", 0), add, "Add a device", false) { open_settings(app, "ms-settings:bluetooth"); }
        let r = Rect { h: r.h - FOOT, ..r };
        let r = trouble_line(ui, r, self.view, app.control.trouble);
        if app.control.bluetooth != Some(true) { ui.empty(r, "Bluetooth is off."); return; }
        if app.control.devices.is_empty() { ui.empty(r, "No paired devices yet."); return; }
        let devices = app.control.devices.clone();
        let total = devices.len() as f32 * ROW;
        // drawn after the list, so that it is not cut by it
        let mut why = None;
        ui.scroll(id("devices", 0), r, total, |ui, top| {
            let w = if total > r.h { r.w - 8.0 } else { r.w };
            for (k, d) in devices.iter().enumerate() {
                let row = Rect::new(r.x, top + k as f32 * ROW, w, ROW);
                if row.bottom() < r.y || row.y > r.bottom() { continue; }
                if device(ui, row, d, app) { why = Some((id("why", id(&d.id, 0) as usize), row)); }
            }
        });
        if let Some((i, row)) = why { ui.tip(i, row, "It connects by itself. Tuck switches sound devices only."); }
    }

    fn output(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        let total = app.audio.outputs.len() as f32 * ROW;
        let mut pick = None;
        ui.scroll(id("outputs", 0), r, total, |ui, top| {
            let w = if total > r.h { r.w - 8.0 } else { r.w };
            for (k, o) in app.audio.outputs.iter().enumerate() {
                let c = Rect::new(r.x, top + k as f32 * ROW, w, ROW);
                if c.bottom() < r.y || c.y > r.bottom() { continue; }
                if ui.click(id("out", id(&o.id, 0) as usize), c) && !o.current { pick = Some(o.id.clone()); }
                if ui.hot(c) { ui.rect(c, 6.0, TILE_HOT); }
                ui.icon('\u{E7F5}', Rect::new(c.x + 4.0, c.y, 22.0, c.h), 15.0, if o.current { ACCENT } else { SOFT });
                ui.text(&o.name, Rect::new(c.x + 34.0, c.y, c.w - 66.0, c.h), Text { color: if o.current { ACCENT } else { TEXT }, ..BODY });
                if o.current { ui.icon('\u{E73E}', Rect::new(c.right() - 32.0, c.y, 32.0, c.h), 14.0, ACCENT); }
            }
        });
        if let Some(to) = pick {
            for o in &mut app.audio.outputs { o.current = o.id == to; }
            app.ask(|s| s.audio.set_output(&to));
            ui.again();
        }
    }
}

impl Page for Control {
    fn height(&self, app: &App) -> f32 {
        if self.view == View::Main { self.main_height(app) } else { self.list_height(app).min(MAX_HEIGHT) }
    }

    fn shown(&mut self, _app: &mut App) { let looking = self.looking; *self = Self { looking, ..Default::default() }; }

    fn leaving(&mut self, app: &mut App) {
        if std::mem::take(&mut self.looking) { app.ask(|s| s.control.look_around(false)); }
        self.password.wipe();
        self.show = false;
    }

    fn draw(&mut self, ui: &mut Ui, r: Rect, app: &mut App) {
        // what the list was about is gone
        let gone = match self.view { View::Main => false, View::Wifi => app.control.wifi.is_none(), View::Bluetooth => app.control.bluetooth.is_none(), View::Output => app.audio.outputs.is_empty() };
        if gone { self.go(View::Main); ui.again(); }
        if self.view == View::Main {
            self.main(ui, r, app);
        } else {
            self.head(ui, Rect::new(r.x, r.y, r.w, HEAD), app);
            let body = Rect::new(r.x, r.y + HEAD + UNDER, r.w, r.h - HEAD - UNDER);
            match self.view { View::Wifi => self.wifi(ui, body, app), View::Bluetooth => self.bluetooth(ui, body, app), View::Output => self.output(ui, body, app), View::Main => {} }
        }
        self.look(app);
    }
}

fn open_settings(app: &mut App, page: &str) {
    app.ask(|s| s.data.apps.open_settings(page));
    app.want(Want::Fold);
}

/// Switches, and shows it at once.
fn flip(app: &mut App, s: Switch, on: bool) {
    let c = &mut app.control;
    match s {
        Switch::Wifi => c.wifi = Some(!on),
        Switch::Bluetooth => c.bluetooth = Some(!on),
        Switch::NightLight => c.night_light = Some(!on),
        Switch::DarkMode => c.dark_mode = !on,
        Switch::Airplane => c.airplane = Some(!on),
    }
    app.ask(|v| v.control.set(s, !on));
}

fn trouble_words(view: View, t: Option<Trouble>) -> Option<&'static str> {
    Some(match (view, t?) {
        (View::Wifi, Trouble::WrongPassword) => "Wrong password. Press the network to try again.",
        (View::Wifi, Trouble::OutOfReach) => "That network is out of reach.",
        (View::Bluetooth, Trouble::OutOfReach) => "That device is out of reach. Is it on?",
        (View::Wifi | View::Bluetooth, Trouble::Failed) => "That did not work. Try again.",
        _ => return None,
    })
}

/// Says what went wrong above the list, and gives back the room under it.
fn trouble_line(ui: &Ui, r: Rect, view: View, t: Option<Trouble>) -> Rect {
    let Some(words) = trouble_words(view, t) else { return r };
    ui.label(words, Rect::new(r.x + 4.0, r.y, r.w - 8.0, 18.0), Text { color: WARN, ..SMALL });
    Rect { y: r.y + NOTE, h: r.h - NOTE, ..r }
}

fn bars(ui: &Ui, r: Rect, strength: u8) {
    for n in 0..4u8 {
        let h = 5.0 + 3.0 * n as f32;
        ui.rect(Rect::new(r.x + 5.0 * n as f32, r.bottom() - h, 3.0, h), 1.0, if n < strength { TEXT } else { LINE });
    }
}

fn kind_glyph(k: DeviceKind) -> char {
    match k {
        DeviceKind::Headphones => '\u{E7F6}', DeviceKind::Speaker => '\u{E7F5}', DeviceKind::Mouse => '\u{E962}', DeviceKind::Keyboard => '\u{E765}',
        DeviceKind::Phone => '\u{E8EA}', DeviceKind::Gamepad => '\u{E7FC}', DeviceKind::Other => '\u{E702}',
    }
}

/// One Bluetooth device. True: the mouse is on one that can't be switched from here.
fn device(ui: &mut Ui, row: Rect, d: &Device, app: &mut App) -> bool {
    let joining = app.control.joining.as_ref().is_some_and(|j| *j == d.id || *j == d.name);
    let pressed = ui.click(id("device", id(&d.id, 0) as usize), row);
    let hot = ui.hot(row);
    if hot && d.switchable { ui.rect(row, 6.0, TILE_HOT); }
    ui.icon(kind_glyph(d.kind), Rect::new(row.x + 4.0, row.y, 22.0, row.h), 15.0, if d.connected { ACCENT } else { SOFT });
    let battery = d.battery.map(|b| format!("\u{200E}{}%", b.min(100)));
    let mut right = row.right() - 4.0;
    if let Some(b) = battery {
        right -= 40.0;
        ui.text(&b, Rect::new(right, row.y, 40.0, row.h), SMALL.end());
    }
    if let Some(state) = if joining { Some("Connecting...") } else if d.connected { Some("Connected") } else { None } {
        let w = ui.g.measure(ui.t(state), SMALL) + 4.0;
        right -= w + 6.0;
        ui.label(state, Rect::new(right, row.y, w, row.h), Text { color: ACCENT, ..SMALL });
    }
    ui.text(&d.name, Rect::new(row.x + 34.0, row.y, right - row.x - 34.0 - 6.0, row.h), BODY);
    if pressed && d.switchable && !joining {
        let (to, on) = (d.id.clone(), !d.connected);
        app.ask(|s| s.control.device(&to, on));
        app.control.joining = Some(to);
        app.control.trouble = None;
        ui.again();
    }
    hot && !d.switchable
}

fn bar(ui: &mut Ui, r: Rect, app: &mut App) {
    const B: f32 = 28.0;
    let y = r.cy() - B / 2.0;
    let mut x = r.x;
    if let Some((percent, charging)) = app.control.battery {
        ui.icon(battery_glyph(percent, charging), Rect::new(x, r.y, 18.0, r.h), 16.0, if charging { GOOD } else if percent <= 15 { BAD } else { TEXT });
        // Left to right mark: keeps the percent sign on its side of the number in Arabic.
        let s = format!("\u{200E}{percent}%");
        let t = Text { weight: 500, ..BODY };
        let w = ui.g.measure(&s, t) + 2.0;
        ui.text(&s, Rect::new(x + 22.0, r.y, w, r.h), t);
        x += 22.0 + w + 4.0;
    }
    if !app.control.language.is_empty() {
        let c = Rect::new(x, y, 32.0, B);
        if ui.click(id("language", 0), c) { app.ask(|s| s.control.next_language()); }
        ui.tip(id("language", 0), c, "Keyboard language");
        if ui.hot(c) { ui.rect(c, 8.0, TILE_HOT); }
        // Tuck Island writes it small
        ui.text(&app.control.language.to_lowercase(), c, Text { weight: 500, ..BODY.center() });
    }

    let power = [('\u{E72E}', Session::Lock, "Lock"), ('\u{EC46}', Session::Sleep, "Sleep"), ('\u{F3B1}', Session::SignOut, "Sign out"), ('\u{E72C}', Session::Restart, "Restart"), ('\u{E7E8}', Session::ShutDown, "Shut down")];
    let start = r.right() - 5.0 * B - 4.0 * 2.0;
    for (n, (glyph, session, name)) in power.into_iter().enumerate() {
        let c = Rect::new(start + (B + 2.0) * n as f32, y, B, B);
        ui.tip(id("session", n), c, name);
        if ui.icon_button(id("session", n), c, glyph, 15.0) { app.want(Want::Session(session)); }
    }
    let (shot, cog) = (Rect::new(start - 76.0, y, B, B), Rect::new(start - 46.0, y, B, B));
    ui.tip(id("screenshot", 0), shot, "Screenshot");
    ui.tip(id("settings", 0), cog, "Settings");
    if ui.icon_button(id("screenshot", 0), shot, '\u{F406}', 16.0) {
        app.want(Want::Fold);
        app.ask(|s| s.control.screenshot());
    }
    if ui.icon_button(id("settings", 0), cog, '\u{E713}', 16.0) { app.want(Want::Settings); }
}

/// Named by what it does, not by where it sits: tiles move when one comes or goes.
fn tile_id(what: What, app: &App) -> Id {
    match what {
        What::Flip(s) => id("switch", s as usize),
        What::Vpn(k) => id("vpn", app.control.vpns.get(k).map_or(0, |v| id(&v.0, 0) as usize)),
        What::Power => id("power", 0),
        What::Quiet => id("quiet", 0),
        What::Output => id("output", 0),
        What::Mic => id("mic", 0),
    }
}

/// A tile of the control centre: icon over a name and its state.
fn face(ui: &mut Ui, r: Rect, hot: bool, glyph: char, english: &str, state: &str, on: bool) {
    let base = match (on, hot) { (true, true) => ACCENT_HOT, (true, false) => ACCENT, (false, true) => TILE_HOT, (false, false) => TILE };
    ui.rect(r, 12.0, base);
    let ink = if on { ON_ACCENT } else { TEXT };
    ui.icon(glyph, Rect::new(r.x, r.y + 10.0, r.w, 18.0), 16.0, ink);
    ui.label(english, Rect::new(r.x + 4.0, r.y + 31.0, r.w - 8.0, 18.0), Text { size: 12.0, color: ink, ..BODY.bold().center() });
    ui.label(state, Rect::new(r.x + 4.0, r.y + 48.0, r.w - 8.0, 17.0), Text { size: 11.0, color: if on { ink } else { SOFT }, ..SMALL.center() });
}

fn plain(ui: &mut Ui, i: Id, r: Rect, glyph: char, english: &str, state: &str, on: bool) -> bool {
    let hit = ui.click(i, r);
    let hot = ui.hot(r);
    face(ui, r, hot, glyph, english, state, on);
    hit
}

/// A tile with an arrow in its corner that opens a list; the rest of it presses. Says which was pressed.
fn split(ui: &mut Ui, i: Id, r: Rect, glyph: char, english: &str, state: &str, on: bool) -> (bool, bool) {
    let corner = Rect::new(r.right() - CORNER, r.y, CORNER, CORNER);
    let arrow = i.wrapping_add(1);
    let over = ui.hot(corner);
    let open = ui.click(arrow, corner);
    let press = !over && ui.click(i, r);
    let hot = !over && ui.hot(r);
    face(ui, r, hot, glyph, english, state, on);
    if over { ui.rect(corner.inset(4.0), 8.0, if on { ACCENT_HOT } else { LINE }); }
    ui.icon(if ui.arabic { '\u{E76B}' } else { '\u{E76C}' }, corner, 10.0, if on { ON_ACCENT } else { SOFT });
    ui.tip(arrow, corner, "Show the list");
    (press, open)
}

/// The connected device's name, or how many there are.
fn connected_words(ui: &Ui, devices: &[Device]) -> Option<String> {
    let mut on = devices.iter().filter(|d| d.connected);
    let first = on.next()?;
    Some(match on.count() {
        0 => first.name.clone(),
        // Arabic has its own word for two
        1 => ui.t("2 devices").into(),
        more => ui.t("{} devices").replace("{}", &(more + 1).to_string()),
    })
}

/// Gives the list to open, if its arrow was pressed.
fn tile(ui: &mut Ui, r: Rect, what: What, app: &mut App) -> Option<View> {
    let i = tile_id(what, app);
    let on_off = |on: bool| if on { "On" } else { "Off" };
    match what {
        What::Flip(s) => {
            let c = &app.control;
            let (glyph, name, on) = match s {
                Switch::Wifi => ('\u{E701}', "Wi-Fi", c.wifi == Some(true)),
                Switch::Bluetooth => ('\u{E702}', "Bluetooth", c.bluetooth == Some(true)),
                Switch::NightLight => ('\u{F08C}', "Night Light", c.night_light == Some(true)),
                Switch::DarkMode => ('\u{E793}', "Dark mode", c.dark_mode),
                Switch::Airplane => ('\u{E709}', "Airplane mode", c.airplane == Some(true)),
            };
            let second = match s {
                Switch::Wifi if on => c.network.clone().filter(|n| !n.is_empty()),
                Switch::Bluetooth if on => connected_words(ui, &c.devices),
                _ => None,
            };
            let second = second.as_deref().unwrap_or(on_off(on));
            let (press, open) = match s {
                Switch::Wifi => split(ui, i, r, glyph, name, second, on),
                Switch::Bluetooth => split(ui, i, r, glyph, name, second, on),
                _ => (plain(ui, i, r, glyph, name, second, on), false),
            };
            if press { flip(app, s, on); ui.again(); }
            if open { return Some(if s == Switch::Wifi { View::Wifi } else { View::Bluetooth }); }
        }
        What::Power => {
            let mode = app.control.power_mode.unwrap_or_default();
            let state = match mode { PowerMode::Saver => "Power saver", PowerMode::Balanced => "Balanced", PowerMode::Performance => "Performance" };
            if plain(ui, i, r, '\u{EC4A}', "Power mode", state, false) {
                let next = next_mode(mode);
                app.control.power_mode = Some(next);
                app.ask(|s| s.control.set_power_mode(next));
                ui.again();
            }
        }
        What::Quiet => {
            let on = app.settings.notices.quiet;
            if plain(ui, i, r, '\u{E708}', "Do Not Disturb", on_off(on), on) {
                Arc::make_mut(&mut app.settings).notices.quiet = !on;
                app.ask(|s| s.data.change(|x| x.notices.quiet = !on));
                ui.again();
            }
        }
        What::Vpn(k) => {
            let (name, on) = app.control.vpns.get(k).cloned()?;
            let state = if name.is_empty() { on_off(on) } else { &name };
            if plain(ui, i, r, '\u{E705}', "VPN", state, on) {
                app.control.vpns[k].1 = !on;
                app.ask(|s| s.control.vpn(&name, !on));
                ui.again();
            }
        }
        What::Output => {
            let outputs = &app.audio.outputs;
            let now = outputs.iter().position(|o| o.current);
            // the list says the whole name
            let name = now.map_or(String::new(), |k| outputs[k].name.split(" (").next().unwrap_or_default().to_string());
            let (press, open) = split(ui, i, r, '\u{E7F5}', "Sound output", &name, false);
            if open { return Some(View::Output); }
            if press && !outputs.is_empty() {
                let next = now.map_or(0, |k| (k + 1) % outputs.len());
                for (k, o) in app.audio.outputs.iter_mut().enumerate() { o.current = k == next; }
                let to = app.audio.outputs[next].id.clone();
                app.ask(|s| s.audio.set_output(&to));
                ui.again();
            }
        }
        What::Mic => {
            let muted = app.audio.mic_muted == Some(true);
            if plain(ui, i, r, if muted { '\u{F781}' } else { '\u{E720}' }, "Microphone", if muted { "Muted" } else { "On" }, !muted) {
                app.audio.mic_muted = Some(!muted);
                app.ask(|s| s.audio.set_mic_muted(!muted));
                ui.again();
            }
        }
    }
    None
}

/// Tuck Island's small button: 24 high.
fn small(ui: &mut Ui, i: Id, r: Rect, english: &str, strong: bool) -> bool {
    let hit = ui.click(i, r);
    let hot = ui.hot(r);
    ui.rect(r, 8.0, match (strong, hot) { (true, true) => ACCENT_HOT, (true, false) => ACCENT, (false, true) => TILE_HOT, (false, false) => TILE });
    ui.label(english, Rect::new(r.x + 4.0, r.y, r.w - 8.0, r.h), Text { color: if strong { ON_ACCENT } else { TEXT }, weight: 500, ..BODY.center() });
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn empty_things_leave_no_tile() {
        let app = App::new(Default::default(), false);
        assert_eq!(vec![What::Flip(Switch::DarkMode), What::Quiet], tiles(&app));
    }

    #[test] fn the_fullest_page_fits() {
        let mut app = App::new(Default::default(), false);
        let c = &mut app.control;
        (c.wifi, c.bluetooth, c.airplane, c.night_light, c.brightness, c.power_mode) = (Some(true), Some(true), Some(false), Some(false), Some(0.5), Some(PowerMode::Balanced));
        c.vpns = (0..200).map(|i| (format!("v{i}"), false)).collect();
        app.audio.outputs = vec![Default::default()];
        app.audio.mic_muted = Some(false);
        app.audio.mic_in_use = vec!["x".into()];
        assert_eq!(12, tiles(&app).len());
        assert!(Control::default().height(&app) <= MAX_HEIGHT);
    }

    #[test] fn the_dots_stand_for_what_was_typed() {
        let mut p = Secret::default();
        let dots = |p: &Secret| MASK.to_string().repeat(p.long());
        for c in ["a", "é", "\u{2022}", "z"] { p.follow(&(dots(&p) + c)); }
        assert_eq!("aé\u{2022}z", p.0);
        p.follow(&MASK.to_string().repeat(2));
        assert_eq!("aé", p.0);
        p.follow(&(dots(&p) + &"x".repeat(200)));
        assert_eq!(LONGEST, p.long());
        assert_eq!(LONGEST * 4, p.0.capacity());
        p.follow("");
        assert_eq!("", p.0);
    }

    #[test] fn a_list_follows_its_content_up_to_the_limit() {
        let mut app = App::new(Default::default(), false);
        app.control.wifi = Some(true);
        app.control.networks = vec![Network { name: "a".into(), ..Default::default() }];
        let mut page = Control { view: View::Wifi, ..Default::default() };
        assert_eq!(HEAD + UNDER + ROW, page.height(&app));
        page.open = Some("a".into());
        assert_eq!(HEAD + UNDER + ROW + FIELD, page.height(&app));
        app.control.networks = (0..300).map(|n| Network { name: n.to_string(), ..Default::default() }).collect();
        assert_eq!(MAX_HEIGHT, page.height(&app));
    }

    #[test] fn battery_and_power() {
        assert_eq!(('\u{E850}', '\u{E858}', '\u{E83F}', '\u{E83E}', '\u{EA93}'), (battery_glyph(0, false), battery_glyph(78, false), battery_glyph(255, false), battery_glyph(90, true), battery_glyph(100, true)));
        assert_eq!(PowerMode::Saver, next_mode(PowerMode::Performance));
    }
}
