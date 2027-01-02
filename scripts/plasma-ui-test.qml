import QtQuick
import QtTest
import "../plasma/package/contents/code/island.mjs" as Island
import "../plasma/package/contents/ui" as IslandUI
import "../plasma/package/contents/ui/cards" as Cards

Item {
    id: stage
    width: 480
    height: 420

    Component {
        id: pillFactory
        IslandUI.CompactPill {
            animationsEnabled: false
        }
    }

    Component {
        id: cardFactory
        IslandUI.ExpandedCard {
            x: 40
            y: 20
            animationsEnabled: false
            volumeValue: 0.5
            brightnessValue: 0.5
            toggleTiles: [
                { id: "wifi", icon: "wifi-off", title: "Wi-Fi", detail: "Unavailable", active: false, available: false },
                { id: "bluetooth", icon: "bluetooth", title: "Bluetooth", detail: "On", active: true, available: true },
                { id: "dnd", icon: "dnd", title: "Do Not Disturb", detail: "Off", active: false, available: true },
            ]
        }
    }

    Component {
        id: homeFactory
        Cards.HomeCard {
            width: 360
            height: 276
            floor: 1
            animationsEnabled: false
        }
    }

    Component {
        id: sliderFactory
        IslandUI.IslandSlider {
            width: 200
        }
    }

    Component {
        id: tuckFactory
        IslandUI.TuckStage {
            animationsEnabled: false
        }
    }

    Component {
        id: settleFactory
        IslandUI.PanelSettle {
            delay: 60
        }
    }

    Component {
        id: sourcesFactory
        IslandUI.PlasmaSources {}
    }

    SignalSpy {
        id: mediaSpy
        signalName: "mediaUpdated"
    }

    SignalSpy {
        id: pinSpy
        signalName: "pinRequested"
    }

    SignalSpy {
        id: hoverSpy
        signalName: "hoveredChanged"
    }

    SignalSpy {
        id: holdSpy
        signalName: "holdChanged"
    }

    TestCase {
        name: "PlasmaWidgets"
        when: windowShown

        function findByLabel(item, label) {
            if (item.accessibleLabel === label && item.visible)
                return item;
            for (let i = 0; i < item.children.length; i++) {
                const found = findByLabel(item.children[i], label);
                if (found)
                    return found;
            }
            return null;
        }

        function test_compactPillStaysCompact() {
            const pill = createTemporaryObject(pillFactory, stage);
            const faces = [
                { face: { tag: "idle" }, width: 128 },
                { face: { tag: "peek", base: "idle" }, width: 128 },
                { face: { tag: "peek", base: "compact-media", media: { playing: true } }, width: 160 },
                { face: { tag: "peek", base: "compact-timer" }, width: 144 },
            ];
            for (const entry of faces) {
                pill.face = entry.face;
                compare(pill.pillWidth, entry.width);
                compare(pill.pillHeight, 28);
                compare(pill.implicitHeight, 28);
            }
        }

        function test_hoverHoldsAcrossEveryControl_data() {
            return [
                { tag: "control center", page: "home", floor: 1 },
                { tag: "media", page: "media", floor: 0 },
                { tag: "utility", page: "utility", floor: 0 },
                { tag: "settings", page: "settings", floor: 0 },
            ];
        }

        function test_hoverHoldsAcrossEveryControl(data) {
            const card = createTemporaryObject(cardFactory, stage, { activePage: data.page, homeFloor: data.floor });
            waitForRendering(card);
            mouseMove(card, card.width / 2, card.height / 2);
            tryCompare(card, "hovered", true);
            hoverSpy.target = card;
            hoverSpy.clear();
            for (let y = 4; y < card.height - 2; y += 8) {
                for (let x = 4; x < card.width - 2; x += 12) {
                    mouseMove(card, x, y);
                    verify(card.hovered, `hover lost at ${x},${y}`);
                }
            }
            compare(hoverSpy.count, 0);
            mouseMove(stage, 2, 2);
            tryCompare(card, "hovered", false);
            hoverSpy.target = null;
        }

        function test_sliderDragReportsHold_data() {
            return [
                { tag: "volume", page: "home", floor: 1, label: "Volume" },
                { tag: "brightness", page: "home", floor: 1, label: "Brightness" },
                { tag: "media volume", page: "media", floor: 0, label: "Volume" },
            ];
        }

        function test_sliderDragReportsHold(data) {
            const card = createTemporaryObject(cardFactory, stage, { activePage: data.page, homeFloor: data.floor });
            waitForRendering(card);
            const slider = findByLabel(card, data.label);
            verify(slider);
            holdSpy.target = card;
            holdSpy.clear();
            mousePress(slider, slider.width / 2, slider.height / 2);
            compare(holdSpy.count, 1);
            compare(holdSpy.signalArguments[0][0], true);
            mouseMove(slider, slider.width + 200, slider.height + 300);
            compare(holdSpy.count, 1);
            mouseRelease(slider, slider.width + 200, slider.height + 300);
            compare(holdSpy.count, 2);
            compare(holdSpy.signalArguments[1][0], false);
            holdSpy.target = null;
        }

        function test_sliderDestroyedMidDragReleasesHold() {
            const slider = sliderFactory.createObject(stage);
            waitForRendering(slider);
            holdSpy.target = slider;
            holdSpy.clear();
            mousePress(slider, 100, slider.height / 2);
            compare(holdSpy.count, 1);
            slider.destroy();
            tryCompare(holdSpy, "count", 2);
            compare(holdSpy.signalArguments[1][0], false);
            mouseRelease(stage, 100, 12);
            holdSpy.target = null;
        }

        function test_backgroundClickAsksToPin() {
            const card = createTemporaryObject(cardFactory, stage, { activePage: "home", homeFloor: 0 });
            waitForRendering(card);
            pinSpy.target = card;
            pinSpy.clear();
            mouseClick(card, 30, 30);
            compare(pinSpy.count, 1);
            card.homeFloor = 1;
            waitForRendering(card);
            mouseClick(findByLabel(card, "Mute volume"));
            mouseClick(findByLabel(card, "Volume"));
            compare(pinSpy.count, 1);
            pinSpy.target = null;
        }

        function test_shrinkingCardIsNeverCutOff() {
            const card = createTemporaryObject(cardFactory, stage, { activePage: "home", homeFloor: 1, animationsEnabled: true });
            tryCompare(card, "height", 296);
            card.homeFloor = 0;
            let samples = 0;
            while (card.height > 232 && samples < 100) {
                verify(card.stageHeight >= card.height, `stage ${card.stageHeight} below card ${card.height}`);
                samples++;
                wait(10);
            }
            verify(samples > 3, `only ${samples} samples`);
            tryCompare(card, "height", 232);
            compare(card.stageHeight, 232);
        }

        function test_verticalPanelPillFitsItsWidth_data() {
            return [
                { tag: "idle", face: { tag: "idle" }, height: 28 },
                { tag: "media", face: { tag: "compact-media", media: { playing: true } }, height: 28 },
                { tag: "timer", face: { tag: "compact-timer", countdown: { running: true, remainingMs: 60000 } }, height: 28 },
                { tag: "split", face: { tag: "split", media: { playing: true }, countdown: { running: true, remainingMs: 60000 } }, height: 52 },
                { tag: "level", face: { tag: "level", icon: "audio-volume-high-symbolic", value: 0.5, percent: 50 }, height: 28 },
            ];
        }

        function test_verticalPanelPillFitsItsWidth(data) {
            for (const width of [32, 48]) {
                const pill = createTemporaryObject(pillFactory, stage, { vertical: true, maxWidth: width, face: data.face });
                verify(pill.implicitWidth <= width, `${pill.implicitWidth} wider than ${width}`);
                verify(pill.pillWidth <= width, `${pill.pillWidth} wider than ${width}`);
                compare(pill.pillHeight, data.height);
            }
        }

        function test_panelBackgroundWaitsForAStableSize() {
            const settle = createTemporaryObject(settleFactory, stage, { hostWidth: 48, hostHeight: 48 });
            compare(settle.settled, false);
            tryCompare(settle, "settled", true);
            settle.hostWidth = 310;
            compare(settle.settled, false);
            tryCompare(settle, "settled", true);
        }

        function test_notificationRolesComeFromPlasma() {
            const sources = createTemporaryObject(sourcesFactory, stage);
            if (!sources.notifyBridge)
                skip("org.kde.notificationmanager is not installed");
            compare(sources.notifyBridge.roles.summary, 0);
            compare(sources.notifyBridge.roles.body, 266);
            compare(sources.notifyBridge.roles.app, 270);
        }

        function wireIsland(sources) {
            const island = { state: Island.createInitialState(), face: null };
            island.drive = (event, at) => {
                const result = Island.step(island.state, Object.assign({ at: at === undefined ? Date.now() : at }, event));
                island.state = result.state;
                island.face = result.face;
                for (const command of result.commands) {
                    if (command.to === "media")
                        sources.performMediaAction(command.action);
                }
                return result.face;
            };
            sources.mediaUpdated.connect(media => island.drive({ type: "sense", signal: { tag: "media", media: media } }));
            return island;
        }

        function test_sliderHoldSurvivesPollsWithoutPlayer() {
            const sources = createTemporaryObject(sourcesFactory, stage);
            let polls = 0;
            sources.mprisBridge = { get currentPlayer() { polls++; return null; } };
            sources.syncMpris();
            const island = wireIsland(sources);
            island.drive({ type: "touch", gesture: { tag: "enter" } });
            island.drive({ type: "wake" }, Date.now() + 1000);
            island.drive({ type: "touch", gesture: { tag: "hold", active: true } });
            island.drive({ type: "touch", gesture: { tag: "leave" } });
            mediaSpy.target = sources;
            mediaSpy.clear();
            polls = 0;
            wait(2200);
            verify(polls >= 2, `only ${polls} polls`);
            compare(mediaSpy.count, 0);
            compare(island.state.held, true);
            compare(island.drive({ type: "wake" }, Date.now() + 9000).tag, "home");
            mediaSpy.target = null;
        }

        function test_pausedPlayerReturnsAfterExpiry() {
            const sources = createTemporaryObject(sourcesFactory, stage);
            let plays = 0;
            const player = title => ({
                dbusName: "org.mpris.MediaPlayer2.demo",
                identity: "Demo",
                track: title,
                playbackStatus: 1,
                canPlay: true,
                canPause: true,
                playPause: () => plays++,
            });
            const bridge = { currentPlayer: null };
            sources.mprisBridge = bridge;
            sources.syncMpris();
            const island = wireIsland(sources);
            mediaSpy.target = sources;
            mediaSpy.clear();

            bridge.currentPlayer = player("Track A");
            sources.syncMpris();
            compare(island.drive({ type: "wake" }, Date.now() + 46000).tag, "idle");
            bridge.currentPlayer = null;
            sources.syncMpris();
            sources.syncMpris();
            compare(mediaSpy.count, 2);

            bridge.currentPlayer = player("Track B");
            sources.syncMpris();
            compare(island.face.tag, "compact-media");
            compare(island.face.media.title, "Track B");
            const pill = createTemporaryObject(pillFactory, stage, { face: island.face });
            compare(pill.pillWidth, 160);

            island.drive({ type: "touch", gesture: { tag: "enter" } });
            compare(island.drive({ type: "wake" }, Date.now() + 1000).tag, "media");
            const card = createTemporaryObject(cardFactory, stage, { activePage: "media", media: sources.mediaState });
            card.mediaAction.connect(action => island.drive({ type: "touch", gesture: { tag: "media", action: action } }));
            waitForRendering(card);
            mouseClick(findByLabel(card, "Play"));
            compare(plays, 1);
            mediaSpy.target = null;
        }

        function test_headerWithoutBatteryOrKeyboardAlignsLeft() {
            const home = createTemporaryObject(homeFactory, stage);
            waitForRendering(home);
            const shot = findByLabel(home, "Take screenshot");
            tryCompare(shot.parent, "x", 0);
            compare(shot.mapToItem(home, 0, 0).x, 16);
        }

        function test_headerWithBatteryAndKeyboardIsBalanced() {
            const home = createTemporaryObject(homeFactory, stage, {
                batteryInfo: { icon: "battery-75", text: "84%" },
                layoutInfo: { available: true, label: "EN", name: "English" },
            });
            waitForRendering(home);
            const language = findByLabel(home, "Input language English");
            const shot = findByLabel(home, "Take screenshot");
            const settings = findByLabel(home, "System settings");
            const lock = findByLabel(home, "Lock");
            const power = findByLabel(home, "Power off");
            const left = shot.mapToItem(home, 0, 0).x - language.mapToItem(home, language.width, 0).x;
            const right = lock.mapToItem(home, 0, 0).x - settings.mapToItem(home, settings.width, 0).x;
            verify(left > 0 && right > 0, `gaps ${left} ${right}`);
            verify(Math.abs(left - right) <= 1, `gaps ${left} ${right}`);
            compare(power.mapToItem(home, power.width, 0).x, 344);
        }

        function test_clippedPanelNeverSneaks() {
            const stageItem = createTemporaryObject(tuckFactory, stage, { allowPeek: false });
            stageItem.snapPose("sneak", 1.9);
            compare(stageItem.engine.name, "smile");
            compare(stageItem.peeking, false);
            stageItem.overrideAnimation = "sneak";
            compare(stageItem.engine.name, "smile");
            stageItem.overrideAnimation = "auto";
            stageItem.cue = "idle";
            for (let i = 0; i < 1200; i++) {
                stageItem.advanceBy(0.1);
                verify(stageItem.engine.name !== "sneak");
                verify(!stageItem.peeking, `peeking during ${stageItem.engine.name}`);
            }
        }

        function test_openStageStillSneaks() {
            const stageItem = createTemporaryObject(tuckFactory, stage);
            stageItem.snapPose("sneak", 1.9);
            compare(stageItem.engine.name, "sneak");
            compare(stageItem.peeking, true);
            stageItem.allowPeek = false;
            compare(stageItem.engine.name, "smile");
        }
    }
}
