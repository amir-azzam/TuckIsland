import QtQuick
import "../code/tokens.mjs" as Tokens
import "cards"

Rectangle {
    id: card

    property string activePage: "home"
    property int homeFloor: 0
    property double nowTimestamp: Date.now()
    property double todayTimestamp: Date.now()
    property bool clock24h: false
    property bool weekStartsMonday: false
    property bool animationsEnabled: true
    property string utilityWidget: "timer"
    property var batteryInfo: null
    property var layoutInfo: ({ available: false, label: "", name: "" })
    property var sessionInfo: ({ lock: true, suspend: true, logout: true, restart: true, powerOff: true })
    property real volumeValue: 0.5
    property bool volumeMuted: false
    property real brightnessValue: 0.7
    property bool brightnessAvailable: true
    property var toggleTiles: []
    property var media: null
    property real mediaPositionUs: 0
    property real mediaLengthUs: 0
    property var pinnedApps: []
    property var notifications: []
    property bool timerRunning: false
    property real timerRemainingMs: 0
    property var todos: []
    property var clips: []

    signal pageSelected(string pageName)
    signal floorSelected(int floor)
    signal nextLayoutRequested()
    signal sessionActionRequested(string action)
    signal volumeChanged(real value)
    signal volumeMuteToggled()
    signal brightnessChanged(real value)
    signal togglePressed(string tileId)
    signal mediaAction(string action)
    signal skipRequested(int seconds)
    signal seekRequested(real positionUs)
    signal launchAppRequested(string desktopId)
    signal removeAppRequested(string desktopId)
    signal activateNotificationRequested(string noticeId)
    signal dismissNotificationRequested(string noticeId)
    signal clearNotificationsRequested()
    signal timerAction(string action, int minutes)
    signal todoAdded(string text)
    signal todoToggled(string id)
    signal todoCleared()
    signal clipCopied(string id)
    signal clipsCleared()
    signal utilityWidgetSelected(string widget)
    signal openAllSettingsRequested()
    signal keyboardRequested()
    signal holdChanged(bool active)
    signal wheelNavigated(int deltaX, int deltaY)

    property bool open: true
    property real restWidth: 128
    property real restHeight: 28
    property real restRadius: 14
    property real openness: open ? 1 : 0
    property real faceHeight: fullHeight
    readonly property alias hovered: hover.hovered
    readonly property int fullWidth: 360
    readonly property int fullHeight: bodyHeight + 20
    readonly property real stageHeight: Math.max(fullHeight, heightMotion.running ? heightMotion.from : 0)
    readonly property int bodyHeight: activePage === "home" && homeFloor === 1
        ? (brightnessAvailable ? 276 : 244)
        : 212

    readonly property real contentOpacity: Math.max(0, openness * 2 - 1)

    implicitWidth: fullWidth
    implicitHeight: fullHeight
    width: restWidth + (fullWidth - restWidth) * openness
    height: restHeight + (faceHeight - restHeight) * openness
    radius: restRadius + (24 - restRadius) * openness
    color: "#000000"
    border.width: 1
    border.color: "#242424"
    clip: true

    Behavior on openness {
        enabled: card.animationsEnabled
        NumberAnimation {
            duration: card.open ? 260 : 200
            easing.type: Easing.OutCubic
        }
    }

    Behavior on faceHeight {
        enabled: card.animationsEnabled && card.openness > 0
        NumberAnimation {
            id: heightMotion
            duration: 220
            easing.type: Easing.OutCubic
        }
    }

    HoverHandler {
        id: hover
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: wheel => {
            card.wheelNavigated(wheel.angleDelta.x, wheel.angleDelta.y);
            wheel.accepted = true;
        }
    }

    Item {
        id: pageStack
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: card.fullWidth
        opacity: card.contentOpacity
        height: card.bodyHeight

        MonthCard {
            anchors.fill: parent
            visible: card.activePage === "calendar"
            todayTimestamp: card.todayTimestamp
            weekStartsMonday: card.weekStartsMonday
            animationsEnabled: card.animationsEnabled
        }

        AppsCard {
            anchors.fill: parent
            visible: card.activePage === "apps"
            apps: card.pinnedApps
            animationsEnabled: card.animationsEnabled
            onLaunchRequested: desktopId => card.launchAppRequested(desktopId)
            onRemoveRequested: desktopId => card.removeAppRequested(desktopId)
            onOpenSettingsRequested: card.openAllSettingsRequested()
        }

        HomeCard {
            anchors.fill: parent
            visible: card.activePage === "home"
            floor: card.homeFloor
            minuteTimestamp: card.nowTimestamp
            clock24h: card.clock24h
            animationsEnabled: card.animationsEnabled
            batteryInfo: card.batteryInfo
            layoutInfo: card.layoutInfo
            sessionInfo: card.sessionInfo
            volumeValue: card.volumeValue
            volumeMuted: card.volumeMuted
            brightnessValue: card.brightnessValue
            brightnessAvailable: card.brightnessAvailable
            toggleTiles: card.toggleTiles
            onFloorSelected: nextFloor => card.floorSelected(nextFloor)
            onNextLayoutRequested: card.nextLayoutRequested()
            onSessionActionRequested: action => card.sessionActionRequested(action)
            onVolumeChanged: value => card.volumeChanged(value)
            onVolumeMuteToggled: card.volumeMuteToggled()
            onBrightnessChanged: value => card.brightnessChanged(value)
            onTogglePressed: tileId => card.togglePressed(tileId)
            onHoldChanged: active => card.holdChanged(active)
        }

        MediaCard {
            anchors.fill: parent
            visible: card.activePage === "media"
            media: card.media
            positionUs: card.mediaPositionUs
            lengthUs: card.mediaLengthUs
            volumeValue: card.volumeValue
            volumeMuted: card.volumeMuted
            animationsEnabled: card.animationsEnabled
            onMediaAction: action => card.mediaAction(action)
            onSkipRequested: seconds => card.skipRequested(seconds)
            onSeekRequested: pos => card.seekRequested(pos)
            onVolumeChanged: value => card.volumeChanged(value)
            onVolumeMuteToggled: card.volumeMuteToggled()
            onHoldChanged: active => card.holdChanged(active)
        }

        NotificationsCard {
            anchors.fill: parent
            visible: card.activePage === "notifications"
            items: card.notifications
            nowTimestamp: card.nowTimestamp
            animationsEnabled: card.animationsEnabled
            onActivateRequested: id => card.activateNotificationRequested(id)
            onDismissRequested: id => card.dismissNotificationRequested(id)
            onClearAllRequested: card.clearNotificationsRequested()
        }

        UtilityCard {
            anchors.fill: parent
            visible: card.activePage === "utility"
            widget: card.utilityWidget
            timerRunning: card.timerRunning
            timerRemainingMs: card.timerRemainingMs
            todos: card.todos
            clips: card.clips
            animationsEnabled: card.animationsEnabled
            onTimerAction: (action, minutes) => card.timerAction(action, minutes)
            onKeyboardRequested: card.keyboardRequested()
            onTodoAdded: text => card.todoAdded(text)
            onTodoToggled: id => card.todoToggled(id)
            onTodoCleared: card.todoCleared()
            onClipCopied: id => card.clipCopied(id)
            onClipsCleared: card.clipsCleared()
        }

        SettingsCard {
            anchors.fill: parent
            visible: card.activePage === "settings"
            selectedWidget: card.utilityWidget
            animationsEnabled: card.animationsEnabled
            onWidgetSelected: widget => card.utilityWidgetSelected(widget)
            onOpenAllSettingsRequested: card.openAllSettingsRequested()
        }
    }

    Row {
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        opacity: card.contentOpacity
        height: 20
        spacing: 0

        Repeater {
            model: Tokens.PAGES
            delegate: Item {
                required property string modelData
                width: 12
                height: 20

                Rectangle {
                    anchors.centerIn: parent
                    width: 4
                    height: 4
                    radius: 2
                    color: card.activePage === modelData ? "#98989D" : "#3A3D42"
                }

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: card.pageSelected(modelData)
                }
            }
        }
    }
}
