import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid

import "../code/calendar.mjs" as Calendar
import "../code/clips.mjs" as Clips
import "../code/conductor.mjs" as Conductor
import "../code/island.mjs" as Island
import "../code/pins.mjs" as Pins
import "../code/plasmaHelpers.mjs" as Helpers
import "../code/scrollAxis.mjs" as ScrollAxis
import "../code/todos.mjs" as Todos
import "../code/tokens.mjs" as Tokens

PlasmoidItem {
    id: root

    property var conductor: null
    property var currentFace: ({ tag: "idle" })
    property var currentState: Island.createInitialState()
    property double nowTimestamp: Date.now()
    property var dropPreview: null
    property var pinnedAppItems: []
    property var todoItems: []
    property var clipItems: []
    property double wakeTargetMs: 0
    property var wakeCallback: null
    property var scrollAxis: ScrollAxis.createScrollAxis()

    readonly property bool animationsEnabled: Kirigami.Units.longDuration > 0
    readonly property string activePageName: cardFace.tag
    readonly property int activeHomeFloor: cardFace.tag === "home" ? (cardFace.floor || 0) : 0
    readonly property string overlayKind: Helpers.overlayKind(currentFace)
    readonly property bool inPanel: Plasmoid.formFactor === PlasmaCore.Types.Horizontal
        || Plasmoid.formFactor === PlasmaCore.Types.Vertical
    readonly property bool vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
    readonly property string panelEdge: {
        if (Plasmoid.location === PlasmaCore.Types.BottomEdge)
            return "bottom";
        if (Plasmoid.location === PlasmaCore.Types.LeftEdge)
            return "left";
        return Plasmoid.location === PlasmaCore.Types.RightEdge ? "right" : "top";
    }
    readonly property bool sidePanel: panelEdge === "left" || panelEdge === "right"
    readonly property bool ownsPanel: {
        const host = Plasmoid.containment;
        return inPanel && Boolean(host) && host.applets.length === 1 && host.applets[0] === Plasmoid;
    }
    readonly property bool panelEditing: Boolean(Plasmoid.containment && Plasmoid.containment.corona
        && Plasmoid.containment.corona.editMode)
    readonly property bool pointerInside: pillView.hovered
        || (cardOverlay.visible && cardView.hovered)
        || (bannerOverlay.visible && bannerView.hovered)
    readonly property real slotWidth: ownsPanel ? 280 : pillView.implicitWidth
    readonly property real slotHeight: pillView.implicitHeight + 8
    property string shownOverlayKind: ""
    property var pillFace: ({ tag: "idle" })
    property var cardFace: ({ tag: "home", floor: 0 })
    property bool pointerReported: false

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    Plasmoid.constraintHints: Plasmoid.CanFillArea

    implicitWidth: vertical ? 32 : slotWidth
    implicitHeight: vertical ? slotHeight : 32
    Layout.minimumWidth: vertical ? 22 : slotWidth
    Layout.preferredWidth: vertical ? -1 : slotWidth
    Layout.maximumWidth: vertical ? -1 : slotWidth
    Layout.minimumHeight: vertical ? slotHeight : 28
    Layout.preferredHeight: vertical ? slotHeight : 32
    Layout.maximumHeight: vertical ? slotHeight : -1
    Layout.fillWidth: false
    Layout.fillHeight: false

    PanelSettle {
        id: panelSettle
        hostWidth: root.Window.width
        hostHeight: root.Window.height
    }

    Binding {
        target: Plasmoid.containment
        property: "backgroundHints"
        value: PlasmaCore.Types.NoBackground
        when: root.ownsPanel && !root.panelEditing && panelSettle.settled
        restoreMode: Binding.RestoreBindingOrValue
    }

    onPointerInsideChanged: {
        if (pointerInside) {
            leaveTimer.stop();
            if (!pointerReported) {
                pointerReported = true;
                sendGesture({ tag: "enter" });
            }
        } else {
            leaveTimer.restart();
        }
    }

    Timer {
        id: leaveTimer
        interval: 90
        onTriggered: {
            root.pointerReported = false;
            root.sendGesture({ tag: "leave" });
        }
    }

    Connections {
        target: Plasmoid
        function onActivated() {
            root.sendGesture({ tag: "toggle" });
        }
    }

    function dispatchEvent(event) {
        if (conductor)
            conductor.dispatch(event);
    }

    function sendGesture(gesture) {
        dispatchEvent({ type: "touch", at: Date.now(), gesture: gesture });
    }

    function sendSignal(signal) {
        dispatchEvent({ type: "sense", at: Date.now(), signal: signal });
    }

    function syncPinnedApps() {
        const raw = Plasmoid.configuration.pinnedApps || [];
        const normalized = Pins.normalizePins(raw);
        pinnedAppItems = normalized.map(id => ({
            id: id,
            name: Helpers.appDisplayName(id),
            icon: "application-x-executable",
        }));
        sendSignal({ tag: "pins", ids: normalized });
    }

    function syncTodos() {
        const items = Todos.parseTodos(Plasmoid.configuration.todosJson || "[]");
        todoItems = items;
        sendSignal({ tag: "todos", items: items });
    }

    function syncClips() {
        const raw = Helpers.parseJsonArray(Plasmoid.configuration.clipsJson);
        const items = raw.map((item, idx) => ({
            id: String(item.id ?? idx + 1),
            text: String(item.text ?? ""),
            preview: Clips.previewClip(item.text ?? ""),
        })).filter(item => item.text.length > 0).slice(0, Tokens.MAX_CLIPS);
        clipItems = items;
        sendSignal({ tag: "clips", ids: items.map(item => item.id) });
    }

    function editPinnedApps(action, id) {
        const next = Pins.editPins(Plasmoid.configuration.pinnedApps || [], action, id);
        Plasmoid.configuration.pinnedApps = next;
        syncPinnedApps();
    }

    function editTodo(action, payload) {
        const next = Todos.editTodos(todoItems, action, payload);
        Plasmoid.configuration.todosJson = JSON.stringify(next);
        syncTodos();
    }

    function handleWheel(deltaX, deltaY) {
        const at = Date.now();
        if (Math.abs(deltaX) > Math.abs(deltaY) && deltaX !== 0) {
            const step = scrollAxis.tick("x", deltaX > 0 ? -1 : 1, at);
            if (step !== 0)
                sendGesture({ tag: "swipe", step: step });
            return;
        }
        if (deltaY !== 0) {
            const step = scrollAxis.tick("y", deltaY > 0 ? -1 : 1, at);
            if (step !== 0 && activePageName === "home")
                sendGesture({ tag: "floor", floor: Math.max(0, Math.min(1, activeHomeFloor + step)) });
        }
    }

    function handleDrop(urls, text) {
        const classified = Helpers.classifyDrop(urls, text);
        if (!classified)
            return;
        if (classified.kind === "app") {
            editPinnedApps("add", classified.id);
            sendGesture({ tag: "open", kind: "apps" });
            return;
        }
        if (classified.kind === "web" && classified.uri)
            sources.openUri(classified.uri);
    }

    function describeDropPreview(parsed) {
        if (!parsed)
            return null;
        if (parsed.kind === "app") {
            const current = Pins.normalizePins(Plasmoid.configuration.pinnedApps || []);
            const status = Pins.inspectPin(current, parsed.id);
            const title = status === "duplicate"
                ? "Already pinned"
                : (status === "full" ? "Shelf full" : `Pin ${Helpers.appDisplayName(parsed.id)}`);
            return { kind: "app", title: title, detail: "" };
        }
        return {
            kind: "web",
            action: parsed.action,
            title: parsed.label,
            detail: parsed.action === "open" ? "Open link" : "Search Google",
        };
    }

    Timer {
        id: wakeTimer
        repeat: false
        onTriggered: {
            const fn = root.wakeCallback;
            root.wakeCallback = null;
            root.wakeTargetMs = 0;
            if (typeof fn === "function")
                fn();
        }
    }

    PlasmaSources {
        id: sources
        enableMedia: Plasmoid.configuration.enableMedia
        enableNotifications: Plasmoid.configuration.enableNotifications
        enableOsd: Plasmoid.configuration.enableOsd
        enablePower: Plasmoid.configuration.enablePower
        enableBluetooth: Plasmoid.configuration.enableBluetooth
        onMediaUpdated: media => {
            if (Helpers.relaysMedia(root.currentState.media, media))
                root.sendSignal({ tag: "media", media: media });
        }
        onLevelObserved: (icon, label, value, percent) => {
            root.sendSignal({ tag: "level", icon: icon, label: label, value: value, percent: percent });
        }
        onStatusObserved: (icon, label, detail, tone) => {
            root.sendSignal({ tag: "status", icon: icon, label: label, detail: detail, tone: tone });
        }
        onNotificationArrived: item => {
            root.sendSignal({
                tag: "notice",
                id: item.id,
                app: item.app,
                title: item.title,
                body: item.body,
                icon: item.icon,
                systemIcon: item.systemIcon,
            });
        }
    }

    Component.onCompleted: {
        const clock = {
            now: () => Date.now(),
            wakeAt: (at, fn) => {
                wakeTimer.stop();
                root.wakeTargetMs = at;
                root.wakeCallback = fn;
                wakeTimer.interval = Math.max(16, Math.min(30000, Math.ceil(at - Date.now())));
                wakeTimer.start();
                return () => {
                    wakeTimer.stop();
                    root.wakeCallback = null;
                };
            },
        };
        const desk = emit => {
            return {
                perform: command => {
                    if (!command)
                        return;
                    if (command.to === "media") {
                        if (command.action === "skip")
                            sources.performSkip(command.seconds);
                        else if (command.action === "seek")
                            sources.performSeek(command.positionUs);
                        else
                            sources.performMediaAction(command.action);
                    } else if (command.to === "timer" && command.action === "persist") {
                        const cd = command.countdown;
                        Plasmoid.configuration.timerEndsAt = cd && cd.tag === "running" ? cd.endsAt : 0;
                        Plasmoid.configuration.timerPausedMs = cd && cd.tag === "paused" ? cd.remainingMs : 0;
                    }
                },
                detach: () => {},
            };
        };
        const surface = {
            render: (face, state) => {
                root.currentFace = face;
                root.currentState = state;
                root.nowTimestamp = Date.now();
                const shown = Helpers.routeFace({ pill: root.pillFace, card: root.cardFace }, face);
                root.pillFace = shown.pill;
                root.cardFace = shown.card;
            },
            unmount: () => {},
        };

        conductor = Conductor.createConductor({
            desk: desk,
            surface: surface,
            clock: clock,
            initialState: Island.createInitialState(),
        });

        sendSignal({ tag: "utility", widget: Plasmoid.configuration.utilityWidget || "timer" });
        const savedEnds = Number(Plasmoid.configuration.timerEndsAt || 0);
        const savedPaused = Number(Plasmoid.configuration.timerPausedMs || 0);
        if (savedEnds > Date.now())
            sendSignal({ tag: "countdown", countdown: { tag: "running", endsAt: savedEnds } });
        else if (savedPaused > 0)
            sendSignal({ tag: "countdown", countdown: { tag: "paused", remainingMs: savedPaused } });
        syncPinnedApps();
        syncTodos();
        syncClips();
    }

    Component.onDestruction: {
        if (conductor) {
            conductor.stop();
            conductor = null;
        }
    }

    component IslandPill: CompactPill {
        animationsEnabled: root.animationsEnabled
        onClicked: root.sendGesture({ tag: "toggle" })
        onDismissRequested: root.sendGesture({ tag: "dismiss" })
        onNoticeClicked: id => {
            sources.activateNotification(id);
            root.sendGesture({ tag: "activate-notice", id: id });
        }
        onScrollStep: (dx, dy) => root.handleWheel(dx, dy)
    }

    IslandPill {
        id: pillView
        anchors.centerIn: parent
        face: root.pillFace
        vertical: root.vertical
        maxWidth: root.width
        maxHeight: root.inPanel && !root.vertical ? root.height : 72
        enableTuck: Plasmoid.configuration.enableTuck
        allowPeek: !root.inPanel
        tuckOverride: Plasmoid.configuration.tuckAnimation || "auto"
        dropHighlight: root.dropPreview !== null
        dropPreview: root.dropPreview
        onDragPreviewChanged: parsed => {
            root.dropPreview = root.describeDropPreview(parsed);
        }
        onDroppedData: (urls, text) => root.handleDrop(urls, text)
    }

    Item {
        id: overlayAnchor
        readonly property var point: Helpers.overlayAnchorPoint(root.panelEdge, {
            x: pillView.x + pillView.bodyX,
            y: pillView.y + pillView.bodyY,
            width: pillView.pillWidth,
            height: pillView.pillHeight,
        })
        x: point.x
        y: point.y
        width: 1
        height: 1
    }

    PlasmaCore.Dialog {
        id: cardOverlay
        type: PlasmaCore.Dialog.Notification
        location: root.sidePanel ? Plasmoid.location : PlasmaCore.Types.Floating
        backgroundHints: PlasmaCore.Dialog.NoBackground
        flags: root.currentState.pinned ? Qt.Dialog : Qt.Dialog | Qt.WindowDoesNotAcceptFocus
        hideOnWindowDeactivate: true
        visualParent: overlayAnchor
        visible: root.overlayKind === "card" || cardView.openness > 0
        onWindowDeactivated: root.sendGesture({ tag: "close" })

        mainItem: Item {
            width: cardView.fullWidth
            height: cardView.stageHeight
            focus: true
            Keys.onEscapePressed: root.sendGesture({ tag: "close" })

            ExpandedCard {
                id: cardView
                readonly property var spot: Helpers.overlayPlacement(root.panelEdge, parent, cardView)
                x: spot.x
                y: spot.y
                open: root.overlayKind === "card"
                restWidth: pillView.pillWidth
                restHeight: pillView.pillHeight
                restRadius: pillView.pillRadius
                activePage: root.activePageName
                homeFloor: root.activeHomeFloor
                nowTimestamp: root.nowTimestamp
                todayTimestamp: Calendar.startOfDay(root.nowTimestamp)
                clock24h: Plasmoid.configuration.clock24h
                weekStartsMonday: Plasmoid.configuration.weekStartsMonday
                animationsEnabled: root.animationsEnabled
                utilityWidget: Plasmoid.configuration.utilityWidget || "timer"
                batteryInfo: sources.batteryInfo
                layoutInfo: sources.layoutInfo
                sessionInfo: sources.sessionInfo
                volumeValue: sources.volumeValue
                volumeMuted: sources.volumeMuted
                brightnessValue: sources.brightnessValue
                brightnessAvailable: sources.brightnessAvailable
                toggleTiles: sources.toggleTiles
                media: sources.mediaState
                mediaPositionUs: sources.mediaPositionUs
                mediaLengthUs: sources.mediaLengthUs
                pinnedApps: root.pinnedAppItems
                notifications: sources.notificationsList
                timerRunning: Boolean(root.cardFace.running)
                timerRemainingMs: Number(root.cardFace.remainingMs || 0)
                todos: root.todoItems
                clips: root.clipItems
                onPageSelected: pageName => root.sendGesture({ tag: "go", page: pageName })
                onFloorSelected: floor => root.sendGesture({ tag: "floor", floor: floor })
                onNextLayoutRequested: sources.nextKeyboardLayout()
                onSessionActionRequested: action => {
                    root.sendGesture({ tag: "close" });
                    sources.performSessionAction(action);
                }
                onVolumeChanged: value => sources.setVolume(value)
                onVolumeMuteToggled: sources.toggleMute()
                onBrightnessChanged: value => sources.setBrightness(value)
                onTogglePressed: tileId => sources.pressToggle(tileId)
                onMediaAction: action => root.sendGesture({ tag: "media", action: action })
                onSkipRequested: seconds => root.sendGesture({ tag: "skip", seconds: seconds })
                onSeekRequested: pos => root.sendGesture({ tag: "seek", positionUs: pos })
                onLaunchAppRequested: desktopId => {
                    root.sendGesture({ tag: "close" });
                    sources.launchApp(desktopId);
                }
                onRemoveAppRequested: desktopId => root.editPinnedApps("remove", desktopId)
                onActivateNotificationRequested: id => {
                    root.sendGesture({ tag: "close" });
                    sources.activateNotification(id);
                }
                onDismissNotificationRequested: id => sources.dismissNotification(id)
                onClearNotificationsRequested: sources.clearNotifications()
                onTimerAction: (action, minutes) => root.sendGesture({ tag: "timer", action: action, minutes: minutes })
                onTodoAdded: text => root.editTodo("add", text)
                onTodoToggled: id => root.editTodo("toggle", id)
                onTodoCleared: root.editTodo("clear", "")
                onClipCopied: id => {
                    const clip = root.clipItems.find(item => String(item.id) === String(id));
                    if (clip)
                        sources.copyToClipboard(clip.text);
                }
                onClipsCleared: {
                    Plasmoid.configuration.clipsJson = "[]";
                    root.syncClips();
                }
                onUtilityWidgetSelected: widget => {
                    Plasmoid.configuration.utilityWidget = widget;
                    root.sendSignal({ tag: "utility", widget: widget });
                }
                onOpenAllSettingsRequested: {
                    root.sendGesture({ tag: "close" });
                    const cfg = Plasmoid.internalAction("configure");
                    if (cfg)
                        cfg.trigger();
                }
                onPinRequested: {
                    root.sendGesture({ tag: "press", target: "card" });
                    cardOverlay.requestActivate();
                }
                onHoldChanged: active => root.sendGesture({ tag: "hold", active: active })
                onWheelNavigated: (dx, dy) => root.handleWheel(dx, dy)
            }
        }
    }

    PlasmaCore.Dialog {
        id: bannerOverlay
        type: PlasmaCore.Dialog.Notification
        location: root.sidePanel ? Plasmoid.location : PlasmaCore.Types.Floating
        backgroundHints: PlasmaCore.Dialog.NoBackground
        flags: Qt.WindowDoesNotAcceptFocus
        visualParent: overlayAnchor
        visible: root.overlayKind === "banner" || bannerSettle.running

        mainItem: Item {
            width: 360
            height: 76

            IslandPill {
                id: bannerView
                width: root.sidePanel ? pillWidth : implicitWidth
                readonly property var spot: Helpers.overlayPlacement(root.panelEdge, parent, bannerView)
                x: spot.x
                y: spot.y
                enableTuck: false
                face: root.overlayKind === "banner" ? root.currentFace : root.pillFace
            }
        }
    }

    Timer {
        id: bannerSettle
        interval: 300
    }

    onOverlayKindChanged: {
        if (Helpers.bannerLingers(shownOverlayKind, overlayKind))
            bannerSettle.restart();
        else
            bannerSettle.stop();
        shownOverlayKind = overlayKind;
    }
}
