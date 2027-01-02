# Tuck Island

A Dynamic Island for **GNOME Shell 46–49**, **KDE Plasma 6**, and **Windows 11/10 (Pure Native Rust)** that puts Tuck the gnome companion, live notification popups, media controls, quick settings, and a focus timer in a pure black pill at the top center of your screen.

GNOME Shell 46–49 (Wayland), KDE Plasma 6 (Wayland & X11), and Windows 11/10 (pure Win32 + `tiny-skia`, zero WebView2, 0% GPU). [GPL-3.0-or-later](LICENSE)

https://github.com/user-attachments/assets/f50bbdcd-cf1a-4ef3-8497-1587671ba27c

[![Watch Tuck Island in GNOME Shell](artifacts/demo/poster.png)](artifacts/demo/tuck-island-launch.mp4)

[Watch the demo (MP4)](artifacts/demo/tuck-island-launch.mp4) or [browse screenshots](#screenshots).

## Install on Linux (GNOME 46–49)

**Minimal top bar hides GNOME's screen recording and screen sharing indicators by default.** Turn it off in [Preferences](#preferences) to keep them visible.

Run the installer as your desktop user. It needs GJS and `glib-compile-schemas`. The optional `pulseaudio-utils` package provides `parec` for the live PipeWire wave. Without it, the bars stay still.

**Red Hat family (Fedora, RHEL 10, CentOS Stream 10, Rocky / AlmaLinux 10, Nobara, Bazzite):**

```bash
sudo dnf install git gjs glib2 pulseaudio-utils
git clone https://github.com/amir-azzam/TuckIsland.git && cd TuckIsland && bash scripts/install.sh
```

**Debian family (Ubuntu 24.04+, Debian 13 Trixie):**

```bash
sudo apt install git gjs libglib2.0-bin pulseaudio-utils
git clone https://github.com/amir-azzam/TuckIsland.git && cd TuckIsland && bash scripts/install.sh
```

**Log out and back in** after installing or updating on Wayland. The island stays visible except in fullscreen. Hover over it for 200 ms to open a card.

<details>
<summary>What the installer changes and how to uninstall</summary>

The installer compiles the GSettings schema and replaces the installed copy at `${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/tuck-island@amir-azzam.github.io`.

GNOME Shell loads the extension at login. The installer sets `org.gnome.shell disable-user-extensions` to `false`, removes the island from `disabled-extensions`, and adds it to `enabled-extensions`. It preserves the other entries in both lists.

To disable the extension, remove its installed files, and reset its settings with `dconf`, run the uninstaller from the checkout.

```bash
bash scripts/uninstall.sh
```

</details>

## Install on Linux (KDE Plasma 6)

Tuck Island ships as a native **Plasma 6 Plasmoid** (`io.github.amir_azzam.tuckisland`) sharing the exact same pure-JavaScript state machine and Tuck physics engine with the GNOME extension — zero compilation required.

**Fedora KDE, Kubuntu 24.10+, Arch / EndeavourOS / CachyOS, openSUSE Tumbleweed, Bazzite KDE:**

```bash
git clone https://github.com/amir-azzam/TuckIsland.git && cd TuckIsland && bash scripts/install-plasma.sh --add-panel
```

Omit `--add-panel` if you prefer to add **Tuck Island (Dynamic Island)** to an existing top panel via **Edit Mode -> Add Widgets**. Running `--add-panel` again does not add a second panel.

After you update, restart Plasma so it loads the new version:

```bash
systemctl --user restart plasma-plasmashell.service
```

<details>
<summary>Manual .plasmoid install and uninstall</summary>

Build a KDE Store / `kpackagetool6` `.plasmoid` package:

```bash
bash scripts/package-plasma.sh
kpackagetool6 -t Plasma/Applet -i dist/io.github.amir_azzam.tuckisland.plasmoid
```

Uninstall the Plasma 6 widget:

```bash
bash scripts/uninstall-plasma.sh
```

</details>

## Install on Windows 11 / 10 (Pure Native Rust)

Tuck Island for Windows is a standalone native Rust binary (`windows/`) built directly on Win32, WinRT, and `tiny-skia` — **no WebView2, no Electron, 0% GPU usage, and ~5 MB RAM**. It is not 0% CPU: reading Windows notifications once a second took about 5 to 7% of one core with 40 to 45 of them waiting, and drawing Tuck on the idle pill about 3% more. Both stop in full screen.

- **Zero GPU process**: software-rasterized `tiny-skia` bitmaps pushed via `UpdateLayeredWindow` only when pixels change.
- **Native integrations**: SMTC media controls, WASAPI output loopback audio wave (never touches the microphone), master volume & brightness sliders, fullscreen auto-hide (`0%` CPU in games/videos), drag-and-drop apps & links, system tray menu, `Win + Alt + I` global hotkey, and optional **Start with Windows**.

Build from source on Windows (requires Rust):

```powershell
git clone https://github.com/amir-azzam/TuckIsland.git
cd TuckIsland\windows
cargo build --release
.\target\release\tuck-island.exe
```

GitHub Actions (`windows-latest`) also compiles `tuck-island.exe` automatically on every push to `main` as a downloadable artifact (`tuck-island-windows-x86_64`), and GitHub Releases publish versioned packages with `SHA256SUMS.txt`.

## Automatic Updates

All three platforms check GitHub Releases for newer stable versions and verify every download against `SHA256SUMS.txt` before applying:

- **Windows (`tuck-island.exe`):** Checks GitHub Releases in the background on startup and every 24 hours via WinHTTP, verifies SHA-256, atomically replaces the executable, and relaunches cleanly. Toggle **Auto-update** or trigger **Check for updates now** from the system tray menu.
- **Linux (GNOME Shell & KDE Plasma 6):** `scripts/install.sh` and `scripts/install-plasma.sh` install a lightweight daily `systemd --user` timer (`tuck-island-update.timer`) outside the extension/plasmoid packages (keeping E.G.O. and KDE Store bundles clean). Pass `--no-autoupdate` during install to opt out, run `bash scripts/update.sh` manually at any time, or disable the timer with `bash scripts/update.sh --disable-timer`.
- **Publishing a release:** Push a version tag (for example `git tag v1.1.0 && git push origin v1.1.0`). `.github/workflows/release.yml` automatically builds and publishes the GNOME `.zip`, KDE `.plasmoid`, Windows `.exe`, and `SHA256SUMS.txt`.

## Using the island

The island opens **Home** by default, **Now Playing** when media is loaded, or **Timer** when only a timer is active. When both are active, hover over the left half for media or the right half for the timer.

![Split island with album art and a running focus timer](artifacts/screenshots/04-split-media-timer.png)

### Gestures and shortcuts

| Action | Gesture or key |
| --- | --- |
| Pin a card open | Click the black background of the island |
| Toggle the card | <kbd>Super</kbd> + <kbd>Alt</kbd> + <kbd>I</kbd> |
| Close the card | Press <kbd>Esc</kbd> or click outside |
| Change pages | Swipe sideways with two fingers, tilt the mouse wheel, or press <kbd>Left</kbd> or <kbd>Right</kbd> on a pinned card |
| Jump to a page | Click its dot along the bottom edge |
| Switch between the clock and Action Panel | On Home, scroll vertically, press <kbd>Up</kbd> or <kbd>Down</kbd>, or click a dot on the right |
| Scroll notifications or tasks | Scroll vertically on Notifications or To-Do |
| Adjust a running timer | Scroll up or down on Timer to add or subtract one minute per step |
| Open GNOME's calendar and notifications | Right-click the island or press <kbd>Super</kbd> + <kbd>V</kbd> |
| Open Quick Settings | <kbd>Super</kbd> + <kbd>S</kbd> |
| Focus the island | Press <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Tab</kbd> and choose **Tuck Island** |

One flick moves one page. Touchpad gestures follow GNOME's natural scrolling setting.

### Seven pages

1. **Calendar** shows one month. Use the arrows to change months or **Today** to return to the current month.
2. **Apps** holds up to four shortcuts. In Overview, drag an app from the Dash or App Grid onto the highlighted island. You can also choose **Add apps** on the empty page. Right-click a tile or press <kbd>Menu</kbd> on it, then choose **Remove**.
3. **Home** shows the time and date. Scroll down for the Action Panel.
4. **Now Playing** shows artwork and playback controls for MPRIS players. Switch tracks, play or pause, seek, or skip 10 seconds in either direction when supported. Mute, volume buttons, and the volume slider work even when nothing is playing.
5. **Notifications** lists up to 20 notifications, newest first. Click one to open it or dismiss it on the right. After 600 ms on the page, the island marks the entries as read so GNOME won't repeat their banners.
6. **Utility slot** shows the focus timer, a to-do list, or clipboard history.
7. **Settings** lets you switch widgets or open **All settings**.

### Action Panel

Check the battery, switch to the next input language, or adjust volume and brightness. The panel mirrors Wi-Fi, Bluetooth, Power Mode, Night Light, Dark Style, and Do Not Disturb in Quick Settings.

The top row includes **Screenshot**, **System settings**, **Lock**, **Sleep**, and **Power off**. GNOME asks for confirmation before powering off. Unsupported controls are hidden or dimmed.

### Utility widgets

- **Timer** offers presets of 5, 25, and 50 minutes and a Quick Settings control. A running timer stays accessible from its pill even if you choose another widget. When time runs out while the island is hidden or locked, GNOME posts a critical notification even in fullscreen.
- **To-Do** saves up to 20 tasks in GSettings. Click a task to check or uncheck it.
- **Clipboard** keeps the last five distinct text entries. Click one to copy it back.

### Drag links and text

Drag a link or text from another window to preview the site or search terms. Drop to open an HTTP or HTTPS link or send other text to Google Search. The island tries Chrome, then Chromium, then your default browser. Press <kbd>Esc</kbd> or move away to cancel.

## Screenshots

| Home | Now Playing |
| --- | --- |
| ![Clock and date with the two Home navigation dots](artifacts/screenshots/16-time-home.png) | ![Artwork, seek bar, playback controls, and volume](artifacts/screenshots/22-media-mixer.png) |
| **Pinned apps** | **Focus timer** |
| ![Four app shortcuts](artifacts/screenshots/01h-shelf-four.png) | ![Running timer with pause, add time, and stop controls](artifacts/screenshots/09-expanded-timer.png) |

[Action Panel](artifacts/screenshots/21-home-actions.png), [notifications](artifacts/screenshots/24b-notifications.png), [Preferences](artifacts/screenshots/12-preferences.png), [Blur my Shell](artifacts/screenshots/13-blur-my-shell-coexistence.png), and [HiDPI at 2×](artifacts/screenshots/14-hidpi-2560x1600.png) are in the [full gallery and motion samples](artifacts/screenshots/README.md).

## Preferences

Choose **Settings** and then **All settings** in the island, or open Preferences from a terminal.

```bash
gnome-extensions prefs tuck-island@amir-azzam.github.io
```

Use **Pinned apps** to find installed applications, reorder shortcuts, or remove unavailable entries. **Utility slot** selects a widget. You can also change the keyboard shortcut and clear a saved countdown.

Under **Activities**, turn media controls, volume and brightness feedback, power status, and Bluetooth alerts on or off. The island shows volume, microphone, and brightness levels, power changes, and Bluetooth connections and disconnections.

GNOME handles the on-screen display in fullscreen or while a card or panel menu is open. If the card already shows a slider for that level, the island suppresses the duplicate display.

### Minimal top bar and Blur my Shell

**Minimal top bar** makes the bar transparent and hides all indicators except the workspace switcher and island. It also hides the panel blur from Blur my Shell. Turn off **Minimal top bar** or set `minimal-top-bar` to `false` to restore the indicators and blur. The native clock stays hidden until you disable Tuck Island.

### Icons and fonts

The [rounded monochrome controls](extension/icons/) are original drawings released with the project. They contain no Apple artwork. Pinned apps, media sources, and notifications keep their own icons.

The island tries SF Pro Display, SF Pro Text, Inter, then Adwaita Sans. Modern GNOME distributions include Adwaita Sans or Inter. No font installation is required.

SF Pro is optional and isn't bundled. If your license permits, download it from [Apple](https://developer.apple.com/fonts/), put the files in `~/.local/share/fonts`, and run `fc-cache -f`. Log out and back in for the island to pick up the font.

## Privacy

- The live wave shows bass, midrange, and treble across **all sound on the default output**. It reads the PipeWire output monitor through `parec`. It never uses the microphone, triggers its indicator, or saves audio.
- The island watches the clipboard only while **Clipboard** is selected. History stays in memory and clears on screen lock or when the extension stops.
- Clipboard history and drag previews skip text marked secret by a password manager. The island ignores dropped files and images. Dropping ordinary search text sends it to Google through your browser.

## Performance

Tuck redraws his small area up to 30 times a second while he is on the idle or music pill, and about 15 times a second while he sleeps or rests. The timer stops when a card, popup, menu, the overview or a fullscreen window takes over, when the screen locks, and when animations are off. From December 29 to January 5 his idle routine also plays a party popper, a sparkler and fireworks. Turn off **Tuck companion** in Preferences and the idle island has no periodic timer at all. Desktop events and visible time changes drive every other update. One `parec` process runs while media plays and the wave is visible. It stops when you pause, open a card, enter fullscreen, lock the screen, disable animations, or disable the extension.

## D-Bus control

[islandctl.sh](scripts/islandctl.sh) controls the current session. Pin edits persist. The interface excludes system actions and notification text.

```bash
bash scripts/islandctl.sh state
bash scripts/islandctl.sh open home
bash scripts/islandctl.sh floor actions
```

<details>
<summary>More commands for apps, navigation, media, and timers</summary>

Move indexes start at zero. Run `drag` without an ID to end a drag preview. The `reset` command clears simulated activities and the timer, and preserves pins.

```bash
bash scripts/islandctl.sh pin add org.gnome.Nautilus.desktop
bash scripts/islandctl.sh pin move org.gnome.Nautilus.desktop 0
bash scripts/islandctl.sh drag org.gnome.Nautilus.desktop
bash scripts/islandctl.sh drag
bash scripts/islandctl.sh hover enter
bash scripts/islandctl.sh hover leave
bash scripts/islandctl.sh go notifications
bash scripts/islandctl.sh skip -10
bash scripts/islandctl.sh swipe right
bash scripts/islandctl.sh pin remove org.gnome.Nautilus.desktop
bash scripts/islandctl.sh timer start 25
bash scripts/islandctl.sh timer stop
bash scripts/islandctl.sh tuck sneak
bash scripts/islandctl.sh tuck popper
bash scripts/islandctl.sh tuck sparkler
bash scripts/islandctl.sh tuck firework
bash scripts/islandctl.sh tuck auto
bash scripts/islandctl.sh signal '{"tag":"level","icon":"audio-volume-high-symbolic","label":"Volume","value":0.5,"maxLevel":1}'
bash scripts/islandctl.sh gesture '{"tag":"toggle"}'
bash scripts/islandctl.sh reset
```

</details>

## Packaging

```bash
bash scripts/package.sh
bash scripts/package-plasma.sh
```

`package.sh` compiles the GSettings schema, packs `extension/` into `dist/tuck-island@amir-azzam.github.io.shell-extension.zip`, and checks archive contents. `package-plasma.sh` verifies core sync and packs `plasma/package/` into `dist/io.github.amir_azzam.tuckisland.plasmoid` for KDE Store or `kpackagetool6`.

## Verification

The fast check covers comments, visual rules, syntax, core sync, tests under Node and GJS, and package contents.

```bash
bash scripts/verify.sh --skip-screenshots
```

The full GNOME run adds headless GNOME Shell screenshots and checks coexistence with Blur my Shell when installed. The Plasma 6 check runs `kpackagetool6` install tests, Qt 6 `QJSEngine` core tests, and offscreen Qt 6 screenshots inside a rootless Podman container.

```bash
bash scripts/verify.sh
bash scripts/screenshot-prefs.sh
bash scripts/plasma-verify.sh
```

See [how to run individual screenshot suites](CONTRIBUTING.md#verify-a-change).

## Contributing

[Report a bug, propose a feature, or prepare a pull request](CONTRIBUTING.md). The [architecture guide](docs/ARCHITECTURE.md) describes how the island handles events, rendering, and desktop integration.

## License

Tuck Island is free software under the [GNU General Public License](LICENSE), version 3 or any later version.

Created in [T3 Code](https://t3.codes).
