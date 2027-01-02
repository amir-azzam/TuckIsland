import QtQuick
import "../../code/format.mjs" as Format
import "../../code/tokens.mjs" as Tokens
import ".."

Item {
    id: utilityCard

    property string widget: "timer"
    property bool timerRunning: false
    property real timerRemainingMs: 0
    property var todos: []
    property var clips: []
    property bool animationsEnabled: true

    signal timerAction(string action, int minutes)
    signal keyboardRequested()
    signal todoAdded(string text)
    signal todoToggled(string id)
    signal todoCleared()
    signal clipCopied(string id)
    signal clipsCleared()

    readonly property bool timerIdle: !(timerRemainingMs > 0)
    readonly property bool hasDoneTodos: todos.some(item => Boolean(item.done))

    implicitWidth: 360
    implicitHeight: 212

    Column {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 16
        anchors.bottomMargin: 20
        spacing: 12
        visible: utilityCard.widget === "timer"

        Item {
            width: parent.width
            height: parent.height - 44

            Text {
                anchors.centerIn: parent
                text: utilityCard.timerIdle ? "00:00" : Format.formatClockDuration(utilityCard.timerRemainingMs)
                color: "#F5F5F7"
                font.pixelSize: 40
                font.weight: Font.DemiBold
                font.letterSpacing: -0.8
                font.features: ({ "tnum": 1 })
            }
        }

        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 8
            visible: !utilityCard.timerIdle

            IslandButton {
                text: utilityCard.timerRunning ? "Pause" : "Resume"
                primary: true
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction(utilityCard.timerRunning ? "pause" : "resume", 0)
            }

            IslandButton {
                text: "+5 min"
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction("add", 5)
            }

            IslandButton {
                text: "Stop"
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction("stop", 0)
            }
        }

        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 8
            visible: utilityCard.timerIdle

            IslandButton {
                text: "5 min"
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction("start", 5)
            }

            IslandButton {
                text: "25 min"
                primary: true
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction("start", 25)
            }

            IslandButton {
                text: "50 min"
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.timerAction("start", 50)
            }
        }
    }

    Column {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 16
        anchors.bottomMargin: 16
        spacing: 8
        visible: utilityCard.widget === "todo"

        Item {
            width: parent.width
            height: parent.height - 40

            Text {
                anchors.centerIn: parent
                text: "No tasks yet"
                color: "#98989D"
                font.pixelSize: 13
                visible: utilityCard.todos.length === 0
            }

            ListView {
                anchors.fill: parent
                clip: true
                visible: utilityCard.todos.length > 0
                model: utilityCard.todos
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 24
                    radius: 6
                    color: todoMouse.pressed ? "#26292E" : (todoMouse.containsMouse ? "#1D1F23" : "transparent")

                    Row {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 8

                        Rectangle {
                            width: 16
                            height: 16
                            radius: 8
                            color: "#26292E"
                            anchors.verticalCenter: parent.verticalCenter

                            GlyphIcon {
                                anchors.centerIn: parent
                                glyph: "check"
                                size: 12
                                tint: "#57B87A"
                                visible: Boolean(modelData.done)
                            }
                        }

                        Text {
                            width: parent.width - 24
                            anchors.verticalCenter: parent.verticalCenter
                            text: modelData.text || ""
                            color: modelData.done ? "#98989D" : "#F5F5F7"
                            font.pixelSize: 13
                            font.strikeout: Boolean(modelData.done)
                            elide: Text.ElideRight
                        }
                    }

                    MouseArea {
                        id: todoMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: utilityCard.todoToggled(String(modelData.id))
                    }
                }
            }
        }

        Row {
            width: parent.width
            height: 32
            spacing: 8

            Rectangle {
                width: parent.width - (clearDoneBtn.visible ? clearDoneBtn.implicitWidth + 8 : 0)
                height: 32
                radius: 8
                color: taskInput.activeFocus ? "#1D1F23" : "#141517"

                TextInput {
                    id: taskInput
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    verticalAlignment: TextInput.AlignVCenter
                    color: "#F5F5F7"
                    selectionColor: "#51A2DA"
                    selectedTextColor: "#0B0C0D"
                    font.pixelSize: 13
                    clip: true

                    TapHandler {
                        onPressedChanged: {
                            if (pressed)
                                utilityCard.keyboardRequested();
                        }
                    }

                    onAccepted: {
                        const cleaned = text.trim();
                        if (cleaned.length > 0) {
                            utilityCard.todoAdded(cleaned);
                            text = "";
                        }
                    }
                }

                Text {
                    anchors.left: parent.left
                    anchors.leftMargin: 12
                    anchors.verticalCenter: parent.verticalCenter
                    text: utilityCard.todos.length < Tokens.MAX_TODOS ? "Add task" : "List is full"
                    color: "#98989D"
                    font.pixelSize: 13
                    visible: taskInput.text.length === 0
                }
            }

            IslandButton {
                id: clearDoneBtn
                text: "Clear done"
                visible: utilityCard.hasDoneTodos
                animationsEnabled: utilityCard.animationsEnabled
                onClicked: utilityCard.todoCleared()
            }
        }
    }

    Column {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 16
        anchors.bottomMargin: 16
        spacing: 8
        visible: utilityCard.widget === "clipboard"

        Item {
            width: parent.width
            height: parent.height - 32

            Text {
                anchors.centerIn: parent
                text: "Clipboard is empty"
                color: "#98989D"
                font.pixelSize: 13
                visible: utilityCard.clips.length === 0
            }

            Column {
                anchors.fill: parent
                visible: utilityCard.clips.length > 0

                Repeater {
                    model: utilityCard.clips
                    delegate: Rectangle {
                        required property var modelData
                        width: parent.width
                        height: 24
                        radius: 6
                        color: clipMouse.pressed ? "#26292E" : (clipMouse.containsMouse ? "#1D1F23" : "transparent")

                        Text {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            verticalAlignment: Text.AlignVCenter
                            text: modelData.preview || ""
                            color: "#F5F5F7"
                            font.pixelSize: 13
                            elide: Text.ElideRight
                        }

                        MouseArea {
                            id: clipMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: utilityCard.clipCopied(String(modelData.id))
                        }
                    }
                }
            }
        }

        IslandButton {
            anchors.right: parent.right
            text: "Clear"
            compact: true
            visible: utilityCard.clips.length > 0
            animationsEnabled: utilityCard.animationsEnabled
            onClicked: utilityCard.clipsCleared()
        }
    }
}
