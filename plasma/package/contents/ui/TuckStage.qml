import QtQuick
import "../code/tuck.mjs" as TuckEngine
import "../code/tuckCanvas.mjs" as TuckCanvas

Item {
    id: stage

    property bool active: true
    property bool animationsEnabled: true
    property string cue: "auto"
    property string overrideAnimation: "auto"
    property real pillWidth: 128
    property bool peeking: false
    property bool allowPeek: true

    property var engine: null
    property real lastTickMs: 0
    property string stillPose: ""

    width: pillWidth
    height: TuckEngine.TUCK_STAGE.height + TuckEngine.TUCK_STAGE.drop
    visible: active
    clip: false

    function ensureEngine() {
        if (!engine)
            engine = TuckEngine.createTuck();
        return engine;
    }

    function peekSafe(animation) {
        return !allowPeek && animation === "sneak" ? "smile" : animation;
    }

    function settlePeek(tuck) {
        if (!allowPeek && tuck.name === "sneak")
            tuck.play("smile");
    }

    function applyCue(restart) {
        const tuck = ensureEngine();
        const wanted = overrideAnimation !== "auto" && TuckEngine.TUCK_ANIMS.includes(overrideAnimation)
            ? overrideAnimation
            : (cue === "auto" ? null : cue);
        tuck.follow(peekSafe(wanted), {
            held: overrideAnimation === "auto",
            restart: Boolean(restart),
        });
        settlePeek(tuck);
        if (!animationsEnabled) {
            if (stillPose !== tuck.cue || restart) {
                stillPose = tuck.cue;
                tuck.snap();
            }
        } else {
            stillPose = "";
        }
        peeking = tuck.isPeeking();
        canvas.requestPaint();
    }

    function advanceBy(seconds) {
        const tuck = ensureEngine();
        tuck.advance(seconds);
        settlePeek(tuck);
        peeking = tuck.isPeeking();
        canvas.requestPaint();
    }

    function snapPose(animation, seconds) {
        const tuck = ensureEngine();
        const wanted = animation === "auto" ? null : animation;
        tuck.follow(peekSafe(wanted), { held: false, restart: true });
        settlePeek(tuck);
        if (seconds > 0) {
            const steps = Math.ceil(seconds / 0.05);
            const dt = seconds / steps;
            for (let i = 0; i < steps; i++) {
                tuck.advance(dt);
                settlePeek(tuck);
            }
        } else {
            tuck.snap();
        }
        peeking = tuck.isPeeking();
        canvas.requestPaint();
    }

    Component.onCompleted: {
        ensureEngine();
        lastTickMs = Date.now();
        applyCue(false);
    }

    onActiveChanged: {
        if (active) {
            lastTickMs = Date.now();
            applyCue(false);
        }
    }

    onCueChanged: applyCue(false)
    onOverrideAnimationChanged: applyCue(true)
    onAnimationsEnabledChanged: applyCue(false)
    onAllowPeekChanged: applyCue(true)
    onPillWidthChanged: canvas.requestPaint()

    Timer {
        id: frameTimer
        interval: stage.engine && stage.engine.isCalm() ? 66 : 33
        running: stage.active && stage.visible && stage.animationsEnabled
        repeat: true
        onTriggered: {
            const now = Date.now();
            const dt = Math.max(0.001, Math.min(0.1, (now - stage.lastTickMs) / 1000));
            stage.lastTickMs = now;
            stage.advanceBy(dt);
        }
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        renderStrategy: Canvas.Cooperative
        onPaint: {
            if (!stage.engine)
                return;
            const ctx = getContext("2d");
            if (!ctx)
                return;
            ctx.reset();
            ctx.clearRect(0, 0, width, height);
            TuckCanvas.paintTuck(ctx, stage.engine, stage.pillWidth);
        }
    }
}
