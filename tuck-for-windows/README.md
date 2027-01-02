# Tuck for Windows

A small black notch at the top of your screen. It shows what is playing, lets notifications out, keeps your timers and
opens into pages: quick actions, music and mixer, notifications, control centre, calendar and reminders, weather, timers,
to-do, notes, clipboard, shelf, apps, and Claude Code requests. If you turn them on there are a dock, widgets on the
desktop, and Tuck himself, who leaves the notch and goes for a walk. English and Arabic (the words on the widgets are
English only so far).

Native Rust, no web view, no graphics card for what it draws: its own small canvas. At rest it draws nothing.

![Fourteen widgets on a drawn background; the entries are made up](docs/widgets.png)

## Use it
| Do this | What happens |
|---|---|
| Rest the mouse on it, or click | opens; leave and it folds |
| An icon in its row, or the wheel | another page |
| The four dots | quick actions: record the screen, focus, look, and the other pages |
| Drag it | along the top edge; the floating island (Settings, Shape) goes to any edge |
| Drop a link or text | opens in the browser |
| Drop files | kept on the shelf |
| Right click, or the tray icon | menu: what Tuck does, settings |
| Right click on a widget | the picker: a picture of each, on or off |
| Ctrl+Alt+Space | command bar |
| Ctrl+Alt+I | open or fold |

## Dock, widgets and walks
- **Dock** (Settings, off at first): your pinned apps, the running ones after a second line, live previews, a menu. It steps
  aside for a window in its place; touch the bottom edge and it comes back.
- **Widgets:** clock and now playing at first; also to-do, habits, prayer times, weather, moon, water, countdown, photos, newest
  pictures, note, book, line of the day. Drag them where you like.
- **Tuck goes out** for a reason: a song, a ticked task, a timer, rain, bedtime. Settings has Lively, Calm and Stays home; with one
  mood chosen in his menu he stays home too ("Auto" lets him go).

## What it changes in Windows, and how that comes back
| Changed | When | Back |
|---|---|---|
| Notification popups are made see-through | while Tuck shows them | off in Settings, at the end, by the guard |
| The taskbar hides itself | with the dock on | dock off, at the end, by the guard, at the next start |
| The taskbar is hidden altogether | only if you choose it with the dock | the same, and **Ctrl+Alt+B** for a moment, **Ctrl+Alt+Shift+B** for good |
| The microphone is muted | by your click | at the end, by the guard, before an uninstall |

The guard is a second, very small program. It waits for Tuck to end, however it ends, and puts these back. It also starts
Explorer again when that is gone for ten seconds. Nothing is loaded into other programs; no administrator rights.

## What leaves your PC
Nothing, unless you turn it on: lyrics send the song's title to lrclib.net, weather sends the city's position to
Open-Meteo, the prayer times send it to api.aladhan.com once a month, a calendar link is read from the address you gave,
Google Calendar is read (never written) after you sign in. Recordings stay on your PC. Clipboard history is off by default
and never saved.

## Install
There is no ready-made download yet: build it as below, then run `dist\Tuck-Setup.exe`. It installs for your user only, no
administrator needed, and adds an uninstaller. It is not signed, so Windows may warn about an unknown publisher, and Smart App
Control may refuse it. Made and tested on Windows 11, 64-bit.

## Build
You need [Rust](https://rustup.rs) (1.100 is what it was built with) and the Visual Studio C++ build tools. Then, in this folder:

`powershell -ExecutionPolicy Bypass -File scripts\release.ps1` makes `dist\Tuck-Setup.exe`.
`cargo test --lib --test life --test motion` runs the tests that need no screen.
`cargo run --example photo -- control en out.png` draws a page without opening a window.
The `*_unseen.py` scripts try the real program on a desktop nobody sees (Python with Pillow).

Signing in to Google Calendar needs a client of your own: make a "Desktop app" OAuth client in Google's console with the Calendar
API on, and save its file here as `google-client.json` before building. Git ignores that file. A program built with it holds the
client's secret: do not give that one away. Without the file everything else works, calendar links too.

## Tuck himself
Tuck was drawn and brought to life by amir-azzam for [Tuck Island](https://github.com/amir-azzam/TuckIsland), the GNOME
Shell extension. Here: what he does in [src/core/tuck.rs](src/core/tuck.rs), how he looks in [src/ui/tuck](src/ui/tuck/art.rs), his walks in
[src/core/life.rs](src/core/life.rs). His moods come from real events: [src/core/mood.rs](src/core/mood.rs).
`cargo run --example photo_tuck -- photos` draws them all.

[GPL-3.0-or-later](LICENSE), because Tuck is. Other parts are translated from Atoll (MIT): see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
