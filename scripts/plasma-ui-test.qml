import QtQuick
import QtTest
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
