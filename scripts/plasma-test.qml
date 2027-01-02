import QtQuick
import "../plasma/package/contents/code/calendar.mjs" as Calendar
import "../plasma/package/contents/code/clips.mjs" as Clips
import "../plasma/package/contents/code/conductor.mjs" as Conductor
import "../plasma/package/contents/code/controls.mjs" as Controls
import "../plasma/package/contents/code/feed.mjs" as Feed
import "../plasma/package/contents/code/format.mjs" as Format
import "../plasma/package/contents/code/geometry.mjs" as Geometry
import "../plasma/package/contents/code/island.mjs" as Island
import "../plasma/package/contents/code/pins.mjs" as Pins
import "../plasma/package/contents/code/plasmaHelpers.mjs" as Helpers
import "../plasma/package/contents/code/scrollAxis.mjs" as ScrollAxis
import "../plasma/package/contents/code/todos.mjs" as Todos
import "../plasma/package/contents/code/tuck.mjs" as TuckEngine
import "../plasma/package/contents/code/tuckCanvas.mjs" as TuckCanvas

QtObject {
    id: harness

    function assert(condition, message) {
        if (!condition) {
            console.error(`FAIL: ${message}`);
            Qt.exit(1);
        }
    }

    Component.onCompleted: {
        let passed = 0;
        let failed = 0;
        const check = (condition, label) => {
            if (condition) {
                passed++;
            } else {
                failed++;
                console.error(`FAIL: ${label}`);
            }
        };

        const initial = Island.createInitialState();
        const opened = Island.step(initial, { type: "touch", at: 1000, gesture: { tag: "toggle" } });
        check(opened.face.tag === "home" && opened.face.floor === 0, "island opens on home clock");

        const down = Island.step(opened.state, { type: "touch", at: 1500, gesture: { tag: "floor", floor: 1 } });
        check(down.face.tag === "home" && down.face.floor === 1, "island steps to Control Center");

        const noticed = Island.step(initial, {
            type: "sense",
            at: 2000,
            signal: { tag: "notice", id: "n1", app: "Messages", title: "Hello", body: "From KDE" },
        });
        check(noticed.face.tag === "notice" && noticed.face.title === "Hello", "island shows live notice");

        const tuck = TuckEngine.createTuck();
        const runSeconds = sec => {
            const steps = Math.ceil(sec / 0.05);
            const dt = sec / steps;
            for (let i = 0; i < steps; i++)
                tuck.advance(dt);
        };
        for (const anim of TuckEngine.TUCK_ANIMS) {
            tuck.follow(anim, { held: false, restart: true });
            runSeconds(anim === "read" ? 5.5 : 2.2);
            check(Number.isFinite(tuck.v("x")) && Number.isFinite(tuck.v("y")), `tuck ${anim} finite`);
        }
        tuck.follow("sneak", { held: false, restart: true });
        runSeconds(1.9);
        check(tuck.isPeeking(), "tuck sneak reports peeking");
        check(TuckEngine.TUCK_ANIMS.length === 11, "tuck knows eleven animations");
        for (const [anim, kind] of [["popper", "confetti"], ["sparkler", "ember"], ["firework", "bloom"]]) {
            tuck.follow(anim, { held: false, restart: true });
            tuck.snap(anim);
            check(tuck.fx.some(effect => effect.kind === kind) && !tuck.isPeeking(), `tuck ${anim} launches ${kind}`);
        }
        const countFills = engine => {
            let fills = 0;
            const ctx = {};
            for (const name of ["beginPath", "moveTo", "lineTo", "bezierCurveTo", "quadraticCurveTo", "closePath", "arc",
                "rect", "clip", "save", "restore", "translate", "rotate", "scale"])
                ctx[name] = () => {};
            ctx.fill = () => { fills++; };
            ctx.stroke = () => { fills++; };
            TuckCanvas.paintTuck(ctx, engine, 128);
            return fills;
        };
        for (const anim of ["listen", "sleep", "knock", "popper", "sparkler", "firework"]) {
            tuck.snap(anim);
            const withEffects = countFills(tuck);
            const launched = tuck.fx.length;
            tuck.fx = [];
            check(launched > 0 && withEffects > countFills(tuck), `tuck ${anim} paints its effects in Qt`);
        }
        const seasonal = TuckEngine.createTuck({ today: () => new Date(2026, 11, 31) });
        seasonal.follow("idle");
        for (let i = 0; i < 260; i++)
            seasonal.advance(0.05);
        check(seasonal.name === "popper", "New Year idle plays the popper");
        check(TuckEngine.tuckIdleCycle(new Date(2026, 5, 15)) === TuckEngine.TUCK_IDLE_CYCLE, "summer idle stays plain");

        const pins = Pins.editPins(Pins.editPins([], "add", "org.kde.dolphin.desktop"), "add", "org.kde.konsole.desktop");
        check(pins.length === 2, "pins editPins works");

        const addedTodo = Todos.editTodos([], "add", "Ship Plasma");
        const todos = Todos.editTodos(addedTodo, "toggle", addedTodo[0].id);
        check(todos.length === 1 && todos[0].done === true, "todos add and toggle work");

        const clips = Clips.rememberClip([], "hello plasma");
        check(clips.length === 1 && Clips.previewClip(clips[0].text) === "hello plasma", "clips rememberClip works");

        const grid = Calendar.monthGrid(Calendar.monthOf(Date.UTC(2026, 11, 30)), 1, Calendar.startOfDay(Date.UTC(2026, 11, 30)));
        check(grid.length === 42, "calendar produces 42 cells");

        const dropApp = Helpers.classifyDrop(["file:///usr/share/applications/org.kde.dolphin.desktop"], "");
        check(dropApp && dropApp.kind === "app" && dropApp.id === "org.kde.dolphin.desktop", "drop detects desktop app");

        const dropLink = Helpers.classifyDrop([], "https://kde.org/plasma-desktop");
        check(dropLink && dropLink.kind === "web" && dropLink.action === "open" && dropLink.label === "kde.org", "drop detects url");

        const dropSearch = Helpers.classifyDrop([], "KDE Plasma 6 widgets");
        check(dropSearch && dropSearch.kind === "web" && dropSearch.action === "search", "drop detects search");

        check(Helpers.isVideoPlayer("Haruna Media Player", "org.kde.haruna") === true, "detects KDE Haruna video player");
        check(Helpers.glyphName("audio-volume-high-symbolic") === "volume-high", "maps symbolic audio glyph");
        check(Format.formatClockDuration(1500000) === "25:00", "formats 25:00 timer");
        check(Controls.nextProfile(["power-saver", "balanced", "performance"], "balanced") === "performance", "cycles power profile");
        check(Feed.relativeTime(1000, 61000) === "1m ago", "formats relative time");

        let renderedTag = "";
        const cond = Conductor.createConductor({
            desk: () => ({ perform: () => {}, detach: () => {} }),
            surface: { render: face => { renderedTag = face.tag; }, unmount: () => {} },
            clock: { now: () => 5000, wakeAt: () => () => {} },
        });
        cond.dispatch({ type: "touch", at: 5001, gesture: { tag: "toggle" } });
        check(renderedTag === "home", "conductor runs inside QJSEngine");
        cond.stop();

        const axis = ScrollAxis.createScrollAxis();
        check(axis.tick("x", 1, 100) === 1, "scrollAxis works inside QJSEngine");

        const layout = Geometry.computeLayout({ tag: "idle" }, { monitorX: 0, monitorY: 0, monitorWidth: 1920, scaleFactor: 1 });
        check(layout.width === 128 && layout.height === 28, "geometry computes idle layout");

        let held = Island.createInitialState();
        const drive = (at, event) => {
            const result = Island.step(held, Object.assign({ at: at }, event));
            held = result.state;
            return result.face;
        };
        const gesture = (at, value) => drive(at, { type: "touch", gesture: value });
        gesture(1000, { tag: "enter" });
        check(drive(1300, { type: "wake" }).tag === "home", "hover opens the card");
        gesture(1400, { tag: "hold", active: true });
        gesture(1500, { tag: "leave" });
        check(drive(9000, { type: "wake" }).tag === "home", "slider drag hold keeps the card open outside it");
        gesture(9100, { tag: "hold", active: false });
        check(drive(9600, { type: "wake" }).tag === "idle", "card closes after the drag ends outside it");

        let shown = { pill: { tag: "idle" }, card: { tag: "home", floor: 0 } };
        let state = Island.createInitialState();
        const peek = Island.step(state, { type: "touch", at: 100, gesture: { tag: "enter" } });
        shown = Helpers.routeFace(shown, peek.face);
        check(shown.pill.tag === "peek" && Helpers.overlayKind(peek.face) === "", "peek stays on the compact pill");
        state = Island.step(peek.state, { type: "touch", at: 200, gesture: { tag: "toggle" } }).state;
        for (const page of ["calendar", "apps", "home", "media", "notifications", "utility", "settings"]) {
            const turned = Island.step(state, { type: "touch", at: 300, gesture: { tag: "open", kind: page } });
            state = turned.state;
            shown = Helpers.routeFace(shown, turned.face);
            check(shown.card.tag === page && shown.pill.tag === "peek", `${page} routes to the popup, not the pill`);
        }
        check(Helpers.overlayKind({ tag: "notice" }) === "banner" && Helpers.overlayKind({ tag: "elapsed" }) === "banner",
            "tall faces route to the banner");

        const playerless = Island.step(Island.step(initial,
            { type: "touch", at: 1000, gesture: { tag: "toggle" } }).state,
            { type: "touch", at: 1100, gesture: { tag: "hold", active: true } }).state;
        const dropped = Island.step(playerless, { type: "sense", at: 2000, signal: { tag: "media", media: null } });
        check(playerless.held && !dropped.state.held, "an empty media signal would drop the slider hold");

        let player = Island.createInitialState();
        const feed = (at, event) => {
            const result = Island.step(player, Object.assign({ at: at }, event));
            player = result.state;
            return result;
        };
        const paused = title => ({ id: "org.mpris.MediaPlayer2.demo", title: title, playing: false, canPlay: true, canPause: true });
        feed(1000, { type: "sense", signal: { tag: "media", media: paused("Track A") } });
        check(feed(46000, { type: "wake" }).state.media === null, "a paused track expires");
        feed(47000, { type: "sense", signal: { tag: "media", media: null } });
        const returned = feed(48000, { type: "sense", signal: { tag: "media", media: paused("Track B") } });
        check(returned.face.tag === "compact-media" && returned.face.media.title === "Track B",
            "a player that returns paused shows on the pill");
        feed(49000, { type: "touch", gesture: { tag: "enter" } });
        check(feed(49300, { type: "wake" }).face.tag === "media", "hover opens Now Playing for the returned player");
        const played = feed(49800, { type: "touch", gesture: { tag: "media", action: "toggle" } });
        check(played.commands.some(command => command.to === "media" && command.action === "toggle"),
            "Play commands the returned player");

        let pin = Island.createInitialState();
        pin = Island.step(pin, { type: "touch", at: 1000, gesture: { tag: "enter" } }).state;
        pin = Island.step(pin, { type: "wake", at: 1300 }).state;
        check(pin.open === "home" && !pin.pinned, "hover opens an unpinned card");
        pin = Island.step(pin, { type: "touch", at: 1400, gesture: { tag: "press", target: "card" } }).state;
        pin = Island.step(pin, { type: "touch", at: 1600, gesture: { tag: "leave" } }).state;
        const stays = Island.step(pin, { type: "wake", at: 9000 });
        check(stays.state.pinned && stays.face.tag === "home", "a card press pins the card past pointer exit");
        const escaped = Island.step(stays.state, { type: "touch", at: 9100, gesture: { tag: "close" } });
        check(escaped.face.tag === "idle", "Escape and outside click close a pinned card");

        check(Helpers.bannerLingers("banner", ""), "a leaving banner lingers to animate out");
        check(!Helpers.bannerLingers("card", "") && !Helpers.bannerLingers("", "") && !Helpers.bannerLingers("banner", "card"),
            "closing a card never shows the banner window");

        const body = { x: 10, y: 2, width: 128, height: 28 };
        const anchor = edge => Helpers.overlayAnchorPoint(edge, body);
        check(anchor("top").y === 2, "top panel popup starts at the pill top");
        check(anchor("bottom").y === 30, "bottom panel popup ends flush with the pill bottom");
        check(anchor("left").x === 9 && anchor("left").y === 15.5, "left panel popup opens inward");
        check(anchor("right").x === 138 && anchor("right").y === 15.5, "right panel popup opens inward");

        const stage = { width: 360, height: 232 };
        const small = { width: 128, height: 28 };
        const place = edge => Helpers.overlayPlacement(edge, stage, small);
        check(place("top").x === 116 && place("top").y === 0, "top popup hangs from the stage top");
        check(place("bottom").y === 204, "bottom popup sits on the stage bottom");
        check(place("left").x === 0 && place("left").y === 102, "left popup starts at the panel side");
        check(place("right").x === 232 && place("right").y === 102, "right popup ends at the panel side");

        const values = { 0: "Build complete", 266: "All checks passed", 270: "CI" };
        const model = { index: () => 0, data: (_index, role) => values[role] ?? "" };
        const notice = Helpers.readNotice(model, { app: 270, summary: 0, body: 266 });
        check(notice.app === "CI" && notice.title === "Build complete" && notice.body === "All checks passed",
            "notices are read through the given roles");
        check(Helpers.readNotice({ index: () => 0, data: () => "" }, { app: 270, summary: 0, body: 266 }) === null,
            "an empty notice is skipped");

        console.log(`qt6-qml-core: ${passed}/${passed + failed} passed`);
        Qt.exit(failed > 0 ? 1 : 0);
    }
}
