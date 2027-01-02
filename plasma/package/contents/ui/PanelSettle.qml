import QtQuick

Item {
    id: settle

    property real hostWidth: 0
    property real hostHeight: 0
    property int delay: 250
    property bool settled: false

    function restart() {
        settled = false;
        timer.restart();
    }

    onHostWidthChanged: restart()
    onHostHeightChanged: restart()

    Timer {
        id: timer
        interval: settle.delay
        running: true
        onTriggered: settle.settled = true
    }
}
