# Spec: Tuck for Windows, delivery 1
List locked 30 Dec 2026, 18:23 Cairo.

## What must be true (first principles)
1. It never gets in the way: no stolen clicks, no stolen focus, never over a full-screen game.
2. Nothing changed means nothing runs: no drawing and no polling where Windows can tell us.
3. One failing part never takes the island down.
4. The user's things are never lost and never leave the PC unless the user turned that feature on.
5. Whatever we change in Windows (popups, Night Light) is put back, even after a crash.
6. Tuck is the product. Every page can be swapped or cut; the mood signals and the slot cannot.

## Done means (each line needs a result in `results.json`: pass, fail or untested, with evidence)
| id | Check |
|---|---|
| open | Opens and folds on hover and click, smooth when interrupted; 55+ frames a second |
| clicks | A click just outside the outline lands on the window under it |
| aside | Fades for a fast passing mouse; hidden over a full-screen window |
| live | Folded pill shows cover and bars with music, and the countdown with a timer |
| dock | Drags to another place, side and screen, and is there after a restart |
| player | Title, cover, seek, next, pause for a real player |
| wave | Bars follow the sound playing; capture is off when silent |
| mixer | Main and per-app volume change in Windows |
| switch | Two players: the chosen one is followed |
| lyrics | The right line lights up; off by default |
| notice | A test notification pops out, is listed, can be cleared |
| popups | Windows' popup unseen; back after quit and after a kill |
| dnd | Do Not Disturb: no pop-outs, still listed |
| timer | Pause, +5, stop, rings; pomodoro, stopwatch, alarm with snooze |
| month | Month grid right for the user's first weekday |
| agenda | A calendar link shows its next events; reminders in plain English and Arabic |
| download | A browser download shows progress and done |
| toggles | Bluetooth, dark mode, power mode change in Windows; Wi-Fi read and switch |
| night | Night Light really changes the screen |
| levels | Volume and brightness sliders |
| session | Battery, language, lock, sleep, restart, shut down (asks first) |
| shot | Screenshot button opens Windows' tool |
| extras | VPN, airplane mode, sound output |
| dots | Mic and camera dots; microphone mute |
| todo | To-do survives a restart |
| apps | Favourite apps open |
| drop | A dropped link or text opens in the browser |
| clip | Clipboard history (off by default), notes, shelf |
| weather | Weather for a chosen city |
| claude | A Claude Code permission request answered from the island; no answer means the terminal asks |
| command | Command bar opens an app, starts a timer |
| moods | Awake, knock, peek, dance, read, nap each fire from the real event |
| install | Installs, starts with Windows, tray menu, uninstalls clean |
| arabic | Every page in Arabic, right to left, nothing cut off |
| settings | Every setting works and survives a restart |
| update | Finds a newer version on a test address and refuses a wrong checksum |
| rest | At rest: under 0.5% of the CPU, no frames drawn, under 30 MB of private memory (the owner, 30 Dec 19:34) |
| soak | 8 hours with music: no crash, no growth in memory or handles |

## Not in this delivery
Tuck's drawing. Glass, themes, seasons, snow. Store listing. FPS, AI chat, widgets, wallpapers, equaliser, layout fixer, radio, screenshot editor.
