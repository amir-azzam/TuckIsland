import QtQuick

Item {
    id: slider

    property real value: 0
    property real maxValue: 1
    property bool warningTone: false
    property string accessibleLabel: ""
    readonly property bool dragging: dragArea.pressed
    property bool holding: false

    signal holdChanged(bool active)
    signal moved(real nextValue)
    signal committed(real nextValue)

    implicitWidth: 160
    implicitHeight: 24
    Accessible.role: Accessible.Slider
    Accessible.name: accessibleLabel

    function setHolding(active) {
        if (holding === active)
            return;
        holding = active;
        holdChanged(active);
    }

    Component.onDestruction: setHolding(false)

    function fractionFromX(posX) {
        if (width <= 0)
            return 0;
        const clamped = Math.max(0, Math.min(width, posX));
        return (clamped / width) * maxValue;
    }

    Rectangle {
        id: track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        height: 4
        radius: 2
        color: "#26292E"

        Rectangle {
            height: parent.height
            width: Math.max(0, Math.min(parent.width, parent.width * (slider.maxValue > 0 ? slider.value / slider.maxValue : 0)))
            radius: 2
            color: slider.warningTone ? "#D9A35B" : "#51A2DA"
        }
    }

    MouseArea {
        id: dragArea
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        preventStealing: true
        onPressedChanged: slider.setHolding(pressed)
        onPressed: mouse => {
            const next = slider.fractionFromX(mouse.x);
            slider.moved(next);
        }
        onPositionChanged: mouse => {
            if (!pressed)
                return;
            const next = slider.fractionFromX(mouse.x);
            slider.moved(next);
        }
        onReleased: mouse => {
            const next = slider.fractionFromX(mouse.x);
            slider.committed(next);
        }
    }
}
