import QtQuick
import "../../code/format.mjs" as Format
import "../../code/plasmaHelpers.mjs" as Helpers
import ".."

Item {
    id: homeCard

    property int floor: 0
    property double minuteTimestamp: Date.now()
    property bool clock24h: false
    property bool animationsEnabled: true
    property var batteryInfo: null
    property var layoutInfo: ({ available: false, label: "", name: "" })
    property var sessionInfo: ({ lock: true, suspend: true, logout: true, restart: true, powerOff: true })
    property real volumeValue: 0.5
    property bool volumeMuted: false
    property real brightnessValue: 0.7
    property bool brightnessAvailable: true
    property var toggleTiles: []

    signal floorSelected(int nextFloor)
    signal nextLayoutRequested()
    signal sessionActionRequested(string action)
    signal volumeChanged(real value)
    signal volumeMuteToggled()
    signal brightnessChanged(real value)
    signal togglePressed(string tileId)
    signal holdChanged(bool active)

    readonly property bool layoutAvailable: Boolean(layoutInfo && layoutInfo.available)
    readonly property var timeParts: Helpers.formatTimeParts(minuteTimestamp, clock24h)
    readonly property int cardHeight: floor === 1 ? (brightnessAvailable ? 276 : 244) : 212

    implicitWidth: 360
    implicitHeight: cardHeight

    Item {
        id: clockFloor
        anchors.fill: parent
        visible: homeCard.floor === 0
        opacity: homeCard.floor === 0 ? 1 : 0

        Column {
            anchors.centerIn: parent
            spacing: 4

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 4

                Text {
                    text: homeCard.timeParts.time
                    color: "#F5F5F7"
                    font.pixelSize: 56
                    font.weight: Font.Medium
                    font.letterSpacing: -1.1
                    font.features: ({ "tnum": 1 })
                }

                Text {
                    visible: homeCard.timeParts.period !== ""
                    text: homeCard.timeParts.period
                    color: "#98989D"
                    font.pixelSize: 15
                    font.weight: Font.Medium
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 12
                }
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: homeCard.timeParts.date
                color: "#98989D"
                font.pixelSize: 15
                font.features: ({ "tnum": 1 })
            }
        }
    }

    Column {
        id: controlFloor
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 16
        anchors.bottomMargin: 16
        spacing: 8
        visible: homeCard.floor === 1

        Item {
            width: parent.width
            height: 32

            Row {
                id: identityGroup
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4
                visible: homeCard.batteryInfo !== null || homeCard.layoutAvailable

                Row {
                    spacing: 4
                    anchors.verticalCenter: parent.verticalCenter
                    visible: homeCard.batteryInfo !== null

                    GlyphIcon {
                        glyph: homeCard.batteryInfo ? homeCard.batteryInfo.icon : "battery-100"
                        size: 18
                        anchors.verticalCenter: parent.verticalCenter
                    }

                    Text {
                        text: homeCard.batteryInfo ? homeCard.batteryInfo.text : ""
                        color: "#F5F5F7"
                        font.pixelSize: 13
                        font.weight: Font.Medium
                        font.features: ({ "tnum": 1 })
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }

                IslandButton {
                    visible: homeCard.layoutAvailable
                    text: homeCard.layoutInfo ? homeCard.layoutInfo.label : ""
                    compact: true
                    iconOnly: false
                    implicitWidth: 32
                    implicitHeight: 28
                    accessibleLabel: homeCard.layoutInfo ? `Input language ${homeCard.layoutInfo.name}` : "Input language"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.nextLayoutRequested()
                }
            }

            Row {
                id: utilityGroup
                x: identityGroup.visible
                    ? Math.round((identityGroup.width + sessionGroup.x - width) / 2)
                    : 0
                anchors.verticalCenter: parent.verticalCenter
                spacing: 2

                IslandButton {
                    glyph: "screenshot"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Take screenshot"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("screenshot")
                }

                IslandButton {
                    glyph: "settings"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "System settings"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("settings")
                }
            }

            Row {
                id: sessionGroup
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 2

                IslandButton {
                    visible: Boolean(homeCard.sessionInfo.lock)
                    glyph: "lock"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Lock"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("lock")
                }

                IslandButton {
                    visible: Boolean(homeCard.sessionInfo.suspend)
                    glyph: "sleep"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Sleep"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("suspend")
                }

                IslandButton {
                    visible: Boolean(homeCard.sessionInfo.logout)
                    glyph: "logout"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Log out"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("logout")
                }

                IslandButton {
                    visible: Boolean(homeCard.sessionInfo.restart)
                    glyph: "restart"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Restart"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("restart")
                }

                IslandButton {
                    visible: Boolean(homeCard.sessionInfo.powerOff)
                    glyph: "power"
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Power off"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.sessionActionRequested("powerOff")
                }
            }
        }

        Column {
            width: parent.width
            spacing: 4

            Row {
                width: parent.width
                height: 28
                spacing: 8

                IslandButton {
                    glyph: homeCard.volumeMuted || homeCard.volumeValue <= 0
                        ? "volume-muted"
                        : (homeCard.volumeValue > 0.66 ? "volume-high" : (homeCard.volumeValue > 0.33 ? "volume-medium" : "volume-low"))
                    iconOnly: true
                    implicitWidth: 28
                    implicitHeight: 28
                    accessibleLabel: "Mute volume"
                    animationsEnabled: homeCard.animationsEnabled
                    onClicked: homeCard.volumeMuteToggled()
                }

                IslandSlider {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 80
                    value: homeCard.volumeMuted ? 0 : homeCard.volumeValue
                    maxValue: 1
                    warningTone: homeCard.volumeValue > 1
                    accessibleLabel: "Volume"
                    onHoldChanged: active => homeCard.holdChanged(active)
                    onMoved: nextValue => homeCard.volumeChanged(nextValue)
                    onCommitted: nextValue => homeCard.volumeChanged(nextValue)
                }

                Text {
                    width: 36
                    horizontalAlignment: Text.AlignRight
                    anchors.verticalCenter: parent.verticalCenter
                    text: Format.formatPercent(homeCard.volumeMuted ? 0 : homeCard.volumeValue)
                    color: "#98989D"
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    font.features: ({ "tnum": 1 })
                }
            }

            Row {
                width: parent.width
                height: 28
                spacing: 8
                visible: homeCard.brightnessAvailable

                Item {
                    width: 28
                    height: 28

                    GlyphIcon {
                        anchors.centerIn: parent
                        glyph: "brightness"
                        size: 18
                    }
                }

                IslandSlider {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 80
                    value: homeCard.brightnessValue
                    maxValue: 1
                    accessibleLabel: "Brightness"
                    onHoldChanged: active => homeCard.holdChanged(active)
                    onMoved: nextValue => homeCard.brightnessChanged(nextValue)
                    onCommitted: nextValue => homeCard.brightnessChanged(nextValue)
                }

                Text {
                    width: 36
                    horizontalAlignment: Text.AlignRight
                    anchors.verticalCenter: parent.verticalCenter
                    text: Format.formatPercent(homeCard.brightnessValue)
                    color: "#98989D"
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    font.features: ({ "tnum": 1 })
                }
            }
        }

        Grid {
            width: parent.width
            columns: 3
            spacing: 8

            Repeater {
                model: homeCard.toggleTiles
                delegate: Rectangle {
                    required property var modelData
                    width: Math.floor((controlFloor.width - 16) / 3)
                    height: 72
                    radius: 12
                    opacity: modelData.available ? 1.0 : 0.45
                    color: {
                        if (modelData.active)
                            return tileMouse.containsMouse ? "#71B6E4" : "#51A2DA";
                        if (tileMouse.pressed)
                            return "#26292E";
                        if (tileMouse.containsMouse)
                            return "#1D1F23";
                        return "#141517";
                    }
                    scale: tileMouse.pressed ? 0.97 : 1.0

                    Behavior on scale {
                        enabled: homeCard.animationsEnabled
                        NumberAnimation {
                            duration: 100
                            easing.type: Easing.OutQuad
                        }
                    }

                    Column {
                        anchors.centerIn: parent
                        width: parent.width - 8
                        spacing: 4

                        GlyphIcon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            glyph: modelData.icon || "settings"
                            size: 18
                            tint: modelData.active ? "#0B0C0D" : "#F5F5F7"
                        }

                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: modelData.title || ""
                            color: modelData.active ? "#0B0C0D" : "#F5F5F7"
                            font.pixelSize: 12
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: modelData.detail || ""
                            color: modelData.active ? "#0B0C0D" : "#98989D"
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                    }

                    MouseArea {
                        id: tileMouse
                        anchors.fill: parent
                        enabled: Boolean(modelData.available)
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: homeCard.togglePressed(modelData.id)
                    }
                }
            }
        }
    }

    Column {
        anchors.right: parent.right
        anchors.rightMargin: 4
        anchors.verticalCenter: parent.verticalCenter
        spacing: 4

        Repeater {
            model: 2
            delegate: Item {
                required property int index
                width: 12
                height: 12

                Rectangle {
                    anchors.centerIn: parent
                    width: 4
                    height: 4
                    radius: 2
                    color: homeCard.floor === index ? "#98989D" : "#3A3D42"
                }

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: homeCard.floorSelected(index)
                }
            }
        }
    }
}
