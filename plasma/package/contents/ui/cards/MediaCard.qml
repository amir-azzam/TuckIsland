import QtQuick
import "../../code/format.mjs" as Format
import "../../code/tokens.mjs" as Tokens
import ".."

Item {
    id: mediaCard

    property var media: null
    property real positionUs: 0
    property real lengthUs: 0
    property real volumeValue: 0.5
    property bool volumeMuted: false
    property bool animationsEnabled: true

    signal mediaAction(string action)
    signal skipRequested(int seconds)
    signal seekRequested(real nextPositionUs)
    signal volumeChanged(real value)
    signal volumeMuteToggled()
    signal holdChanged(bool active)

    readonly property bool hasMedia: Boolean(media && (media.title || media.artist || media.playing))
    readonly property bool seekable: Boolean(media && media.canSeek && lengthUs > 0)

    implicitWidth: 360
    implicitHeight: 212

    Column {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        anchors.topMargin: 16
        anchors.bottomMargin: 20
        spacing: 8

        Item {
            width: parent.width
            height: parent.height - 36

            Text {
                anchors.centerIn: parent
                text: "Nothing playing"
                color: "#98989D"
                font.pixelSize: 13
                visible: !mediaCard.hasMedia
            }

            Column {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                spacing: 8
                visible: mediaCard.hasMedia

                Row {
                    width: parent.width
                    spacing: 12

                    Rectangle {
                        width: 64
                        height: 64
                        radius: 12
                        color: "#141517"
                        clip: true

                        Image {
                            anchors.fill: parent
                            source: mediaCard.media && mediaCard.media.artUrl ? mediaCard.media.artUrl : ""
                            fillMode: Image.PreserveAspectCrop
                            visible: status === Image.Ready
                        }

                        GlyphIcon {
                            anchors.centerIn: parent
                            glyph: "music"
                            size: 24
                            tint: "#98989D"
                            visible: !(mediaCard.media && mediaCard.media.artUrl)
                        }
                    }

                    Column {
                        width: parent.width - 76
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 4

                        Text {
                            width: parent.width
                            text: Format.clampText((mediaCard.media && mediaCard.media.title) || "Unknown track", 160)
                            color: "#F5F5F7"
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            width: parent.width
                            text: Format.clampText((mediaCard.media && mediaCard.media.artist) || "", 160)
                            color: "#98989D"
                            font.pixelSize: 13
                            elide: Text.ElideRight
                            visible: text.length > 0
                        }
                    }
                }

                Row {
                    width: parent.width
                    height: 24
                    spacing: 8
                    visible: mediaCard.seekable

                    Text {
                        width: 36
                        anchors.verticalCenter: parent.verticalCenter
                        text: Format.formatClockDuration(Math.floor(mediaCard.positionUs / 1000000) * 1000)
                        color: "#98989D"
                        font.pixelSize: 13
                        font.weight: Font.Medium
                        font.features: ({ "tnum": 1 })
                    }

                    IslandSlider {
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 96
                        value: mediaCard.lengthUs > 0 ? mediaCard.positionUs / mediaCard.lengthUs : 0
                        maxValue: 1
                        accessibleLabel: "Seek"
                        onHoldChanged: active => mediaCard.holdChanged(active)
                        onCommitted: fraction => mediaCard.seekRequested(Math.round(fraction * mediaCard.lengthUs))
                    }

                    Text {
                        width: 44
                        horizontalAlignment: Text.AlignRight
                        anchors.verticalCenter: parent.verticalCenter
                        text: Format.formatSignedRemaining(Math.max(0, Math.floor((mediaCard.lengthUs - mediaCard.positionUs) / 1000000)) * 1000)
                        color: "#98989D"
                        font.pixelSize: 13
                        font.weight: Font.Medium
                        font.features: ({ "tnum": 1 })
                    }
                }

                Row {
                    anchors.horizontalCenter: parent.horizontalCenter
                    spacing: 8

                    IslandButton {
                        visible: Boolean(mediaCard.media && mediaCard.media.canPrev)
                        glyph: "media-prev"
                        iconOnly: true
                        accessibleLabel: "Previous"
                        animationsEnabled: mediaCard.animationsEnabled
                        onClicked: mediaCard.mediaAction("previous")
                    }

                    IslandButton {
                        visible: Boolean(mediaCard.media && mediaCard.media.canSeek)
                        text: `\u2212${Tokens.SKIP_SECONDS}`
                        compact: true
                        implicitWidth: 40
                        implicitHeight: 32
                        accessibleLabel: `Back ${Tokens.SKIP_SECONDS} seconds`
                        animationsEnabled: mediaCard.animationsEnabled
                        onClicked: mediaCard.skipRequested(-Tokens.SKIP_SECONDS)
                    }

                    IslandButton {
                        glyph: mediaCard.media && mediaCard.media.playing ? "media-pause" : "media-play"
                        iconOnly: true
                        primary: true
                        accessibleLabel: mediaCard.media && mediaCard.media.playing ? "Pause" : "Play"
                        animationsEnabled: mediaCard.animationsEnabled
                        onClicked: mediaCard.mediaAction("toggle")
                    }

                    IslandButton {
                        visible: Boolean(mediaCard.media && mediaCard.media.canSeek)
                        text: `+${Tokens.SKIP_SECONDS}`
                        compact: true
                        implicitWidth: 40
                        implicitHeight: 32
                        accessibleLabel: `Forward ${Tokens.SKIP_SECONDS} seconds`
                        animationsEnabled: mediaCard.animationsEnabled
                        onClicked: mediaCard.skipRequested(Tokens.SKIP_SECONDS)
                    }

                    IslandButton {
                        visible: Boolean(mediaCard.media && mediaCard.media.canNext)
                        glyph: "media-next"
                        iconOnly: true
                        accessibleLabel: "Next"
                        animationsEnabled: mediaCard.animationsEnabled
                        onClicked: mediaCard.mediaAction("next")
                    }
                }
            }
        }

        Row {
            width: parent.width
            height: 28
            spacing: 8

            IslandButton {
                glyph: mediaCard.volumeMuted || mediaCard.volumeValue <= 0
                    ? "volume-muted"
                    : (mediaCard.volumeValue > 0.66 ? "volume-high" : (mediaCard.volumeValue > 0.33 ? "volume-medium" : "volume-low"))
                iconOnly: true
                implicitWidth: 28
                implicitHeight: 28
                accessibleLabel: "Mute volume"
                animationsEnabled: mediaCard.animationsEnabled
                onClicked: mediaCard.volumeMuteToggled()
            }

            IslandSlider {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 80
                value: mediaCard.volumeMuted ? 0 : mediaCard.volumeValue
                maxValue: 1
                warningTone: mediaCard.volumeValue > 1
                accessibleLabel: "Volume"
                onHoldChanged: active => mediaCard.holdChanged(active)
                onMoved: nextValue => mediaCard.volumeChanged(nextValue)
                onCommitted: nextValue => mediaCard.volumeChanged(nextValue)
            }

            Text {
                width: 36
                horizontalAlignment: Text.AlignRight
                anchors.verticalCenter: parent.verticalCenter
                text: Format.formatPercent(mediaCard.volumeMuted ? 0 : mediaCard.volumeValue)
                color: "#98989D"
                font.pixelSize: 13
                font.weight: Font.Medium
                font.features: ({ "tnum": 1 })
            }
        }
    }
}
