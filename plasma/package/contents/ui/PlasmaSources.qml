import QtQuick
import "../code/controls.mjs" as Controls
import "../code/plasmaHelpers.mjs" as Helpers

Item {
    id: sources

    property bool enableMedia: true
    property bool enableNotifications: true
    property bool enableOsd: true
    property bool enablePower: true
    property bool enableBluetooth: true

    property var mediaState: null
    property real mediaPositionUs: 0
    property real mediaLengthUs: 0
    property real volumeValue: 0.5
    property bool volumeMuted: false
    property real brightnessValue: 0.7
    property bool brightnessAvailable: false
    property var batteryInfo: null
    property var layoutInfo: ({ available: false, label: "", name: "" })
    property var sessionInfo: ({ lock: true, suspend: true, logout: true, restart: true, powerOff: true })
    property var notificationsList: []
    property bool wifiEnabled: true
    property bool wifiAvailable: false
    property string wifiDetail: "Off"
    property bool bluetoothEnabled: false
    property bool bluetoothAvailable: false
    property string bluetoothDetail: "Off"
    property bool dndActive: false
    property bool nightLightActive: false
    property string powerProfile: "balanced"
    property var powerProfiles: ["power-saver", "balanced", "performance"]
    property bool darkStyleActive: true
    property var toggleTiles: []

    property var mprisBridge: null
    property var volumeBridge: null
    property var sessionBridge: null
    property var notifyBridge: null
    property var networkBridge: null
    property var bluetoothBridge: null
    property var execBridge: null
    property var powerBridge: null
    property real lastObservedVolume: -1
    property bool lastObservedMuted: false
    property int seenNoticeCount: 0

    signal mediaUpdated(var media)
    signal levelObserved(string icon, string label, real value, int percent)
    signal statusObserved(string icon, string label, string detail, string tone)
    signal notificationArrived(var item)
    signal clipboardObserved(string text)

    function tryCreate(qmlSource) {
        try {
            return Qt.createQmlObject(qmlSource, sources);
        } catch (_error) {
            return null;
        }
    }

    function runCommand(command) {
        if (execBridge && typeof execBridge.connectSource === "function")
            execBridge.connectSource(command);
    }

    function rebuildTiles() {
        const profileLabel = powerProfile === "performance"
            ? "Performance"
            : (powerProfile === "power-saver" ? "Power Saver" : "Balanced");
        const profileIcon = powerProfile === "performance"
            ? "power-performance"
            : (powerProfile === "power-saver" ? "power-saver" : "power-balanced");
        toggleTiles = [
            {
                id: "wifi",
                icon: wifiEnabled ? "wifi" : "wifi-off",
                title: "Wi-Fi",
                detail: wifiAvailable ? (wifiEnabled ? wifiDetail : "Off") : "Unavailable",
                active: wifiAvailable && wifiEnabled,
                available: wifiAvailable,
            },
            {
                id: "bluetooth",
                icon: bluetoothEnabled ? "bluetooth" : "bluetooth-off",
                title: "Bluetooth",
                detail: bluetoothAvailable ? (bluetoothEnabled ? bluetoothDetail : "Off") : "Unavailable",
                active: bluetoothAvailable && bluetoothEnabled,
                available: bluetoothAvailable,
            },
            {
                id: "dnd",
                icon: "dnd",
                title: "Do Not Disturb",
                detail: dndActive ? "On" : "Off",
                active: dndActive,
                available: true,
            },
            {
                id: "night",
                icon: "night",
                title: "Night Light",
                detail: nightLightActive ? "On" : "Off",
                active: nightLightActive,
                available: true,
            },
            {
                id: "power",
                icon: profileIcon,
                title: "Power Mode",
                detail: profileLabel,
                active: powerProfile === "performance",
                available: true,
            },
            {
                id: "dark",
                icon: "dark",
                title: "Dark Style",
                detail: darkStyleActive ? "Dark" : "Light",
                active: darkStyleActive,
                available: true,
            },
        ];
    }

    function syncMpris() {
        if (!enableMedia || !mprisBridge) {
            mediaState = null;
            mediaPositionUs = 0;
            mediaLengthUs = 0;
            mediaUpdated(null);
            return;
        }
        const player = mprisBridge.currentPlayer;
        if (!player || (!player.track && !player.artist && player.playbackStatus !== 2)) {
            mediaState = null;
            mediaPositionUs = 0;
            mediaLengthUs = 0;
            mediaUpdated(null);
            return;
        }
        const playing = player.playbackStatus === 2;
        const next = {
            id: String(player.dbusName || player.identity || "player"),
            identity: String(player.identity || ""),
            desktopId: String(player.desktopEntry || ""),
            title: String(player.track || player.identity || "Unknown track"),
            artist: String(player.artist || ""),
            artUrl: String(player.artUrl || ""),
            playing: playing,
            canPlay: Boolean(player.canPlay),
            canPause: Boolean(player.canPause),
            canNext: Boolean(player.canGoNext),
            canPrev: Boolean(player.canGoPrevious),
            canSeek: Boolean(player.canSeek),
            positionUs: Number(player.position || 0),
            lengthUs: Number(player.length || 0),
            updatedAt: Date.now(),
        };
        mediaState = next;
        mediaPositionUs = next.positionUs;
        mediaLengthUs = next.lengthUs;
        mediaUpdated(next);
    }

    function syncVolume(emitOsd) {
        if (!volumeBridge || !volumeBridge.defaultSink)
            return;
        const sink = volumeBridge.defaultSink;
        const normal = volumeBridge.normalVolume > 0 ? volumeBridge.normalVolume : 65536;
        const ratio = Math.max(0, Math.min(1.5, Number(sink.volume || 0) / normal));
        const muted = Boolean(sink.muted);
        const changed = lastObservedVolume >= 0
            && (Math.abs(ratio - lastObservedVolume) >= 0.01 || muted !== lastObservedMuted);
        volumeValue = ratio;
        volumeMuted = muted;
        lastObservedVolume = ratio;
        lastObservedMuted = muted;
        if (emitOsd && enableOsd && changed) {
            const pct = muted ? 0 : Math.round(Math.min(1, ratio) * 100);
            levelObserved(Controls.volumeIcon(ratio, muted), "Volume", muted ? 0 : ratio, pct);
        }
    }

    function syncSession() {
        if (!sessionBridge)
            return;
        sessionInfo = {
            lock: Boolean(sessionBridge.canLock),
            suspend: Boolean(sessionBridge.canSuspend),
            logout: Boolean(sessionBridge.canLogout),
            restart: Boolean(sessionBridge.canReboot),
            powerOff: Boolean(sessionBridge.canShutdown),
        };
    }

    function setVolume(nextRatio) {
        const clamped = Math.max(0, Math.min(1.5, nextRatio));
        volumeValue = clamped;
        volumeMuted = false;
        if (volumeBridge && volumeBridge.defaultSink) {
            const normal = volumeBridge.normalVolume > 0 ? volumeBridge.normalVolume : 65536;
            volumeBridge.defaultSink.muted = false;
            volumeBridge.defaultSink.volume = Math.round(clamped * normal);
        }
    }

    function toggleMute() {
        volumeMuted = !volumeMuted;
        if (volumeBridge && volumeBridge.defaultSink)
            volumeBridge.defaultSink.muted = volumeMuted;
    }

    function setBrightness(nextRatio) {
        const clamped = Math.max(0.05, Math.min(1, nextRatio));
        brightnessValue = clamped;
        const percent = Math.round(clamped * 100);
        runCommand(`qdbus6 org.kde.Solid.PowerManagement /org/kde/Solid/PowerManagement/Actions/BrightnessControl setBrightness $(($(qdbus6 org.kde.Solid.PowerManagement /org/kde/Solid/PowerManagement/Actions/BrightnessControl brightnessMax) * ${percent} / 100))`);
    }

    function performMediaAction(action) {
        if (!mprisBridge || !mprisBridge.currentPlayer)
            return;
        const player = mprisBridge.currentPlayer;
        if (action === "toggle" && typeof player.PlayPause === "function")
            player.PlayPause();
        else if (action === "toggle" && typeof player.playPause === "function")
            player.playPause();
        else if (action === "next" && typeof player.Next === "function")
            player.Next();
        else if (action === "next" && typeof player.next === "function")
            player.next();
        else if (action === "previous" && typeof player.Previous === "function")
            player.Previous();
        else if (action === "previous" && typeof player.previous === "function")
            player.previous();
    }

    function performSkip(seconds) {
        if (!mprisBridge || !mprisBridge.currentPlayer)
            return;
        const player = mprisBridge.currentPlayer;
        const deltaUs = seconds * 1000000;
        if (typeof player.Seek === "function")
            player.Seek(deltaUs);
        else if (typeof player.seek === "function")
            player.seek(deltaUs);
    }

    function performSeek(positionUs) {
        if (!mprisBridge || !mprisBridge.currentPlayer)
            return;
        const player = mprisBridge.currentPlayer;
        if (typeof player.SetPosition === "function")
            player.SetPosition(positionUs);
        else if (typeof player.changePosition === "function")
            player.changePosition(positionUs);
    }

    function performSessionAction(action) {
        if (action === "screenshot") {
            runCommand("spectacle");
            return;
        }
        if (action === "settings") {
            runCommand("systemsettings");
            return;
        }
        if (sessionBridge) {
            if (action === "lock" && typeof sessionBridge.lock === "function") {
                sessionBridge.lock();
                return;
            }
            if (action === "suspend" && typeof sessionBridge.suspend === "function") {
                sessionBridge.suspend();
                return;
            }
            if (action === "logout" && typeof sessionBridge.requestLogout === "function") {
                sessionBridge.requestLogout();
                return;
            }
            if (action === "restart" && typeof sessionBridge.requestReboot === "function") {
                sessionBridge.requestReboot();
                return;
            }
            if (action === "powerOff" && typeof sessionBridge.requestShutdown === "function") {
                sessionBridge.requestShutdown();
                return;
            }
        }
        const fallbacks = {
            lock: "loginctl lock-session",
            suspend: "systemctl suspend",
            logout: "qdbus6 org.kde.Shutdown /Shutdown logout",
            restart: "qdbus6 org.kde.Shutdown /Shutdown logoutAndReboot",
            powerOff: "qdbus6 org.kde.Shutdown /Shutdown logoutAndShutdown",
        };
        if (fallbacks[action])
            runCommand(fallbacks[action]);
    }

    function pressToggle(tileId) {
        if (tileId === "wifi") {
            wifiEnabled = !wifiEnabled;
            if (networkBridge && networkBridge.handler)
                networkBridge.handler.enableWireless(wifiEnabled);
            else
                runCommand(`nmcli radio wifi ${wifiEnabled ? "on" : "off"}`);
        } else if (tileId === "bluetooth") {
            bluetoothEnabled = !bluetoothEnabled;
            if (bluetoothBridge && bluetoothBridge.manager)
                bluetoothBridge.manager.bluetoothBlocked = !bluetoothEnabled;
            else
                runCommand(`rfkill ${bluetoothEnabled ? "unblock" : "block"} bluetooth`);
            if (enableBluetooth) {
                statusObserved(
                    bluetoothEnabled ? "bluetooth" : "bluetooth-off",
                    "Bluetooth",
                    bluetoothEnabled ? "On" : "Off",
                    bluetoothEnabled ? "positive" : ""
                );
            }
        } else if (tileId === "dnd") {
            dndActive = !dndActive;
            if (notifyBridge && notifyBridge.settings) {
                const until = dndActive ? new Date(Date.now() + 86400000) : new Date(0);
                notifyBridge.settings.notificationsInhibitedUntil = until;
                notifyBridge.settings.save();
            }
        } else if (tileId === "night") {
            nightLightActive = !nightLightActive;
            runCommand("qdbus6 org.kde.KWin /org/kde/KWin/NightLight org.kde.KWin.NightLight.toggle");
        } else if (tileId === "power") {
            const next = Controls.nextProfile(powerProfiles, powerProfile);
            if (next) {
                powerProfile = next;
                runCommand(`powerprofilesctl set ${next}`);
            }
        } else if (tileId === "dark") {
            darkStyleActive = !darkStyleActive;
            runCommand(`plasma-apply-colorscheme ${darkStyleActive ? "BreezeDark" : "BreezeLight"}`);
        }
        rebuildTiles();
    }

    function nextKeyboardLayout() {
        runCommand("qdbus6 org.kde.keyboard /Layouts switchToNextLayout");
    }

    function launchApp(desktopId) {
        const clean = String(desktopId || "").replace(/[^A-Za-z0-9._-]/g, "");
        if (!clean)
            return;
        runCommand(`gtk-launch ${clean} || kioclient exec /usr/share/applications/${clean}`);
    }

    function openUri(uri) {
        if (!uri)
            return;
        Qt.openUrlExternally(uri);
    }

    function copyToClipboard(text) {
        if (!text)
            return;
        const encoded = String(text).replace(/'/g, "'\\''");
        runCommand(`qdbus6 org.kde.klipper /klipper setClipboardContents '${encoded}'`);
    }

    function dismissNotification(noticeId) {
        notificationsList = notificationsList.filter(item => String(item.id) !== String(noticeId));
    }

    function clearNotifications() {
        notificationsList = [];
    }

    function activateNotification(noticeId) {
        const found = notificationsList.find(item => String(item.id) === String(noticeId));
        if (found && found.desktopEntry)
            launchApp(`${found.desktopEntry}.desktop`);
    }

    function injectNotification(item) {
        const normalized = {
            id: String(item.id || Date.now()),
            app: String(item.app || "System"),
            title: String(item.title || ""),
            body: String(item.body || ""),
            icon: String(item.icon || "bell"),
            systemIcon: String(item.systemIcon || ""),
            desktopEntry: String(item.desktopEntry || ""),
            at: Number(item.at || Date.now()),
        };
        notificationsList = [normalized, ...notificationsList.filter(n => n.id !== normalized.id)].slice(0, 20);
        if (enableNotifications && !dndActive)
            notificationArrived(normalized);
    }

    Component.onCompleted: {
        execBridge = tryCreate(`
            import QtQuick
            import org.kde.plasma.plasma5support as Plasma5Support
            Plasma5Support.DataSource {
                engine: "executable"
                onNewData: (sourceName, data) => {
                    disconnectSource(sourceName);
                }
            }
        `);

        mprisBridge = tryCreate(`
            import QtQuick
            import org.kde.plasma.private.mpris as Mpris
            Item {
                property alias currentPlayer: mprisModel.currentPlayer
                Mpris.Mpris2Model {
                    id: mprisModel
                }
            }
        `);

        volumeBridge = tryCreate(`
            import QtQuick
            import org.kde.plasma.private.volume as Volume
            Item {
                property alias defaultSink: preferred.defaultSink
                readonly property real normalVolume: Volume.PulseAudio.NormalVolume
                Volume.PreferredDevice {
                    id: preferred
                }
            }
        `);

        sessionBridge = tryCreate(`
            import QtQuick
            import org.kde.plasma.private.sessions as Sessions
            Sessions.SessionManagement {
            }
        `);

        networkBridge = tryCreate(`
            import QtQuick
            import org.kde.plasma.networkmanagement as PlasmaNM
            Item {
                property alias handler: nmHandler
                property alias enabled: nmEnabled
                PlasmaNM.Handler {
                    id: nmHandler
                }
                PlasmaNM.EnabledConnections {
                    id: nmEnabled
                }
            }
        `);

        bluetoothBridge = tryCreate(`
            import QtQuick
            import org.kde.bluezqt as BluezQt
            Item {
                readonly property var manager: BluezQt.Manager
            }
        `);

        notifyBridge = tryCreate(`
            import QtQuick
            import org.kde.notificationmanager as NotificationManager
            Item {
                property alias settings: notifSettings
                property alias model: notifModel
                readonly property var roles: ({
                    app: NotificationManager.Notifications.ApplicationNameRole,
                    summary: NotificationManager.Notifications.SummaryRole,
                    body: NotificationManager.Notifications.BodyRole,
                })
                NotificationManager.Settings {
                    id: notifSettings
                }
                NotificationManager.Notifications {
                    id: notifModel
                    showExpired: false
                    showDismissed: false
                    limit: 20
                }
            }
        `);

        if (networkBridge && networkBridge.enabled) {
            wifiAvailable = Boolean(networkBridge.enabled.wirelessHwEnabled);
            wifiEnabled = Boolean(networkBridge.enabled.wirelessEnabled);
            wifiDetail = wifiEnabled ? "Connected" : "Off";
        }
        if (bluetoothBridge && bluetoothBridge.manager) {
            bluetoothAvailable = Boolean(bluetoothBridge.manager.usableAdapter);
            bluetoothEnabled = !Boolean(bluetoothBridge.manager.bluetoothBlocked);
            bluetoothDetail = bluetoothEnabled ? "On" : "Off";
        }
        syncSession();
        syncVolume(false);
        syncMpris();
        rebuildTiles();
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: {
            sources.syncMpris();
            sources.syncVolume(true);
            sources.syncSession();
            if (sources.networkBridge && sources.networkBridge.enabled) {
                sources.wifiAvailable = Boolean(sources.networkBridge.enabled.wirelessHwEnabled);
                sources.wifiEnabled = Boolean(sources.networkBridge.enabled.wirelessEnabled);
                sources.wifiDetail = sources.wifiEnabled ? "Connected" : "Off";
            }
            if (sources.bluetoothBridge && sources.bluetoothBridge.manager) {
                sources.bluetoothAvailable = Boolean(sources.bluetoothBridge.manager.usableAdapter);
                sources.bluetoothEnabled = !Boolean(sources.bluetoothBridge.manager.bluetoothBlocked);
                sources.bluetoothDetail = sources.bluetoothEnabled ? "On" : "Off";
            }
            if (sources.notifyBridge && sources.notifyBridge.model) {
                const count = sources.notifyBridge.model.count || 0;
                if (count > sources.seenNoticeCount && count > 0) {
                    const notice = Helpers.readNotice(sources.notifyBridge.model, sources.notifyBridge.roles);
                    if (notice) {
                        sources.injectNotification({
                            id: `plasma-${Date.now()}`,
                            app: notice.app,
                            title: notice.title,
                            body: notice.body,
                            at: Date.now(),
                        });
                    }
                }
                sources.seenNoticeCount = count;
            }
            sources.rebuildTiles();
        }
    }
}
