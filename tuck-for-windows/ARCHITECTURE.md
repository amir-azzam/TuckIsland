# How Tuck is put together
- `core/` maths and state, no Windows calls, unit-tested.
- `sys/` one file per thing Windows gives us. Public types and signatures in these files are the contract; fill the bodies.
- `data/` the user's things on disk and from the web.
- `ui/` the island: window, drawing, pages, settings. The only part that draws. `gfx.rs` is the canvas: our own shapes in plain memory, Windows' letters; `paint.rs` a pen for
  curves, strokes and nested transforms; `slot.rs` where the character meets the island; `tuck/` the character.
  `out.rs` is his window while he is away from the notch, on a thread that lives as long; where he goes and why is `core/life.rs`.
- `bus.rs` services send `Event`s from their own threads; the window thread takes them. Services never touch the UI.

## Rules
- Every service's thread is started with `keep::keep`: one that breaks starts again by itself. `keep::note!` writes to `tuck.log`.
- A failed service logs once and goes quiet. It never blocks the caller, never takes the island down.
- A picture touches only `Scene::extent`: whatever a new drawing adds must lie inside it.
- Methods return at once: work happens on the service's own thread. Initialise COM/WinRT there.
- Prefer Windows' events over polling. Where polling is the only way: 1 s or slower, and slower still when nothing changes.
- Every handle, hook and COM object is freed. No growth over 8 hours.
- User data (notification text, notes, clipboard) never goes to the log.
- Atoll (https://github.com/Fuwni/dynamic-island-windows, MIT) may be translated; say so at the top of the file. TopNotify is GPL: do not read or copy its code.
