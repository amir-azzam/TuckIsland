import QtQuick
import "../code/format.mjs" as Format
import "../code/tokens.mjs" as Tokens
import "../code/tuck.mjs" as TuckEngine
import "../code/plasmaHelpers.mjs" as Helpers

Item {
    id: pill

    property var face: ({ tag: "idle" })
    property bool animationsEnabled: true
    property bool enableTuck: true
    property string tuckOverride: "auto"
    property var audioLevels: Tokens.WAVE.rest
    property bool dropHighlight: false
    property var dropPreview: null
    property bool fullscreenSuppressed: false
    property bool lockedSuppressed: false
    property bool allowPeek: true
    property real maxHeight: 72
    property bool vertical: false
    property real maxWidth: 36
    readonly property alias hovered: hover.hovered
    readonly property alias bodyX: background.x
    readonly property alias bodyY: background.y
    readonly property real thickness: Math.max(22, Math.min(36, maxWidth))

    signal clicked()
    signal dismissRequested()
    signal noticeClicked(string noticeId)
    signal droppedData(var urls, string text)
    signal dragPreviewChanged(var preview)
    signal scrollStep(int deltaX, int deltaY)

    readonly property string effectiveTag: {
        const tag = face && face.tag ? face.tag : "idle";
        return tag === "peek" ? (face.base || "idle") : tag;
    }
    readonly property var shapeSpec: Tokens.FACES[isDropMode ? "drop" : effectiveTag] || Tokens.FACES.idle
    readonly property real pillWidth: vertical ? thickness : shapeSpec[0]
    readonly property real pillHeight: vertical
        ? (effectiveTag === "split" ? 52 : Math.min(28, thickness))
        : Math.min(shapeSpec[1], Math.max(22, maxHeight))
    readonly property real pillRadius: Math.min(shapeSpec[2], pillHeight / 2, pillWidth / 2)
    readonly property bool singleLine: pillHeight < 48
    readonly property bool tuckHost: effectiveTag === "idle" || effectiveTag === "compact-media" && !vertical
    readonly property bool tuckShown: enableTuck && tuckHost && !fullscreenSuppressed && !lockedSuppressed
    readonly property bool tuckBesideMedia: enableTuck && effectiveTag === "compact-media" && !(face && face.countdown)
    readonly property string tuckCueName: {
        if (!face)
            return "auto";
        if (effectiveTag === "compact-media" && face.media) {
            if (Helpers.isVideoPlayer(face.media.identity, face.media.desktopId))
                return "read";
            if (face.media.playing)
                return "listen";
        }
        return "auto";
    }
    readonly property bool isCompactMode: effectiveTag === "idle" || effectiveTag === "compact-media"
        || effectiveTag === "compact-timer" || effectiveTag === "split"
    readonly property bool isFeedbackMode: effectiveTag === "level" || effectiveTag === "status"
        || effectiveTag === "elapsed" || effectiveTag === "notice"
    readonly property bool isDropMode: effectiveTag === "drop" || dropHighlight

    implicitWidth: vertical ? pillWidth : pillWidth + 16
    implicitHeight: pillHeight

    function snapTuck(animation, seconds) {
        tuckStage.snapPose(animation, seconds);
    }

    function toneColor(toneName) {
        if (toneName === "positive")
            return "#57B87A";
        if (toneName === "warning")
            return "#D9A35B";
        if (toneName === "critical")
            return "#E0645C";
        return "#F5F5F7";
    }

    Rectangle {
        id: background
        anchors.centerIn: parent
        width: pill.pillWidth
        height: pill.pillHeight
        radius: pill.pillRadius
        color: "#000000"
        border.width: 1
        border.color: pill.isDropMode ? "#51A2DA" : "#242424"

        HoverHandler {
            id: hover
        }

        Behavior on width {
            enabled: pill.animationsEnabled
            NumberAnimation {
                duration: 280
                easing.type: Easing.OutBack
                easing.overshoot: 0.7
            }
        }
        Behavior on height {
            enabled: pill.animationsEnabled
            NumberAnimation {
                duration: 280
                easing.type: Easing.OutBack
                easing.overshoot: 0.7
            }
        }
        Behavior on radius {
            enabled: pill.animationsEnabled
            NumberAnimation {
                duration: 240
                easing.type: Easing.OutQuad
            }
        }

        Item {
            id: compactRow
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            visible: pill.isCompactMode && !pill.isDropMode && !pill.vertical

            Row {
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                visible: Boolean(pill.face && pill.face.media)

                Rectangle {
                    width: 20
                    height: 20
                    radius: 6
                    color: "#141517"
                    clip: true
                    anchors.verticalCenter: parent.verticalCenter

                    Image {
                        anchors.fill: parent
                        source: pill.face && pill.face.media && pill.face.media.artUrl ? pill.face.media.artUrl : ""
                        fillMode: Image.PreserveAspectCrop
                        visible: status === Image.Ready
                    }

                    GlyphIcon {
                        anchors.centerIn: parent
                        glyph: "music"
                        size: 14
                        tint: "#98989D"
                        visible: !(pill.face && pill.face.media && pill.face.media.artUrl)
                    }
                }

                WaveBars {
                    anchors.verticalCenter: parent.verticalCenter
                    active: Boolean(pill.face && pill.face.media && pill.face.media.playing)
                    animationsEnabled: pill.animationsEnabled
                    levels: pill.audioLevels
                    visible: Boolean(pill.face && pill.face.media && pill.face.media.playing)
                }

                GlyphIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    glyph: "media-pause"
                    size: 14
                    visible: Boolean(pill.face && pill.face.media && !pill.face.media.playing)
                }
            }

            Row {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                visible: Boolean(pill.face && pill.face.countdown)

                GlyphIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    glyph: pill.face && pill.face.countdown && pill.face.countdown.running ? "timer" : "media-pause"
                    size: 16
                }

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: pill.face && pill.face.countdown ? Format.formatClockDuration(pill.face.countdown.remainingMs) : ""
                    color: "#F5F5F7"
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    font.features: ({ "tnum": 1 })
                }
            }
        }

        Row {
            id: feedbackRow
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 12
            visible: pill.isFeedbackMode && !pill.isDropMode && !pill.vertical

            GlyphIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: pill.effectiveTag === "elapsed"
                    ? "timer"
                    : (pill.face && pill.face.icon ? pill.face.icon : "bell")
                fallbackGlyph: pill.effectiveTag === "elapsed" ? "timer" : "bell"
                systemIconName: pill.effectiveTag === "notice" && pill.face && pill.face.systemIcon ? pill.face.systemIcon : ""
                size: pill.effectiveTag === "notice" ? 28 : 18
                tint: pill.toneColor(pill.effectiveTag === "elapsed" ? "warning" : (pill.face ? pill.face.tone : ""))
            }

            Column {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(40, feedbackRow.width - (pill.effectiveTag === "notice" ? 28 : 18) - (dismissBtn.visible ? 44 : 0) - (figureLabel.visible ? figureLabel.implicitWidth + 12 : 0) - 12)
                spacing: pill.effectiveTag === "elapsed" ? 0 : 4
                visible: pill.effectiveTag !== "level"

                Text {
                    width: parent.width
                    text: Format.clampText((pill.face && (pill.face.title || pill.face.label)) || "", 120)
                    color: "#F5F5F7"
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Text {
                    width: parent.width
                    text: Format.clampText((pill.face && (pill.face.body || pill.face.detail)) || "", 120)
                    color: "#98989D"
                    font.pixelSize: 13
                    elide: Text.ElideRight
                    visible: text.length > 0
                }
            }

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(40, feedbackRow.width - 18 - figureLabel.implicitWidth - 24)
                height: 4
                radius: 2
                color: "#26292E"
                visible: pill.effectiveTag === "level"

                Rectangle {
                    height: parent.height
                    width: Math.max(0, Math.min(parent.width, parent.width * ((pill.face && pill.face.percent ? pill.face.percent : 0) / 100)))
                    radius: 2
                    color: pill.face && pill.face.value > 1 ? "#D9A35B" : "#51A2DA"
                }
            }

            Text {
                id: figureLabel
                anchors.verticalCenter: parent.verticalCenter
                text: {
                    if (!pill.face)
                        return "";
                    if (pill.effectiveTag === "level") {
                        return pill.face.value > 1
                            ? `${Math.round(pill.face.value * 100)}%`
                            : Format.formatPercent(pill.face.value);
                    }
                    return String(pill.face.figure || "");
                }
                color: pill.toneColor(pill.face ? pill.face.tone : "")
                font.pixelSize: 13
                font.weight: Font.Medium
                font.features: ({ "tnum": 1 })
                visible: pill.effectiveTag === "level" || text.length > 0
            }

            IslandButton {
                id: dismissBtn
                anchors.verticalCenter: parent.verticalCenter
                glyph: "close"
                iconOnly: true
                compact: true
                accessibleLabel: "Dismiss"
                animationsEnabled: pill.animationsEnabled
                visible: pill.effectiveTag === "elapsed"
                onClicked: pill.dismissRequested()
            }
        }

        Row {
            id: dropRow
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 12
            visible: pill.isDropMode && !pill.vertical

            GlyphIcon {
                anchors.verticalCenter: parent.verticalCenter
                glyph: pill.dropPreview && pill.dropPreview.action === "search" ? "search" : "globe"
                systemIconName: pill.dropPreview && pill.dropPreview.kind === "app" ? "application-x-executable" : ""
                size: pill.singleLine ? 18 : 28
                tint: "#F5F5F7"
            }

            Column {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(40, dropRow.width - (pill.singleLine ? 30 : 40))
                spacing: 4

                Text {
                    width: parent.width
                    text: pill.dropPreview ? (pill.dropPreview.title || "") : "Drop to open"
                    color: "#F5F5F7"
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    elide: pill.dropPreview && pill.dropPreview.action === "open" ? Text.ElideLeft : Text.ElideRight
                }

                Text {
                    width: parent.width
                    text: pill.dropPreview ? (pill.dropPreview.detail || "") : ""
                    color: "#98989D"
                    font.pixelSize: 13
                    elide: Text.ElideRight
                    visible: text.length > 0 && !pill.singleLine
                }
            }
        }
    }

    Column {
        anchors.centerIn: background
        spacing: 8
        visible: pill.vertical

        GlyphIcon {
            visible: pill.isCompactMode && !pill.isDropMode && Boolean(pill.face && pill.face.media)
            glyph: pill.face && pill.face.media && !pill.face.media.playing ? "media-pause" : "music"
            size: 16
        }

        GlyphIcon {
            visible: pill.isCompactMode && !pill.isDropMode && Boolean(pill.face && pill.face.countdown)
            glyph: pill.face && pill.face.countdown && pill.face.countdown.running ? "timer" : "media-pause"
            size: 16
        }

        GlyphIcon {
            visible: pill.isFeedbackMode || pill.isDropMode
            glyph: pill.isDropMode ? "globe" : (pill.face && pill.face.icon ? pill.face.icon : "bell")
            size: 16
            tint: pill.toneColor(pill.face ? pill.face.tone : "")
        }
    }

    Item {
        anchors.left: background.left
        anchors.top: background.top
        width: background.width
        height: background.height
        clip: pill.vertical
        z: 10

        TuckStage {
            id: tuckStage
            x: pill.vertical ? 0 : (parent.width - width) / 2
            pillWidth: pill.vertical ? background.width / 2 + 27 : background.width
            allowPeek: pill.allowPeek
            active: pill.tuckShown && !pill.isDropMode
            animationsEnabled: pill.animationsEnabled
            cue: pill.tuckCueName
            overrideAnimation: pill.tuckOverride
        }
    }

    MouseArea {
        id: pointer
        anchors.fill: background
        z: -1
        acceptedButtons: Qt.LeftButton
        onClicked: {
            if (pill.effectiveTag === "notice" && pill.face && pill.face.id) {
                pill.noticeClicked(String(pill.face.id));
                return;
            }
            pill.clicked();
        }
        onWheel: wheel => {
            pill.scrollStep(wheel.angleDelta.x, wheel.angleDelta.y);
            wheel.accepted = true;
        }
    }

    DropArea {
        anchors.fill: background
        onEntered: drag => {
            const parsed = Helpers.classifyDrop(drag.urls, drag.text);
            if (!parsed) {
                drag.accepted = false;
                return;
            }
            drag.accepted = true;
            pill.dragPreviewChanged(parsed);
        }
        onExited: pill.dragPreviewChanged(null)
        onDropped: drop => {
            pill.droppedData(drop.urls || [], drop.text || "");
            pill.dragPreviewChanged(null);
            drop.acceptProposedAction();
        }
    }
}
