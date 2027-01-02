#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE="${TUCK_PLASMA_IMAGE:-localhost/tuck-island-plasma:fedora43}"
OUT_DIR="$ROOT/artifacts/screenshots-plasma"

if ! command -v podman >/dev/null 2>&1; then
  echo "podman is required for headless Plasma 6 verification." >&2
  exit 1
fi

if ! podman image exists "$IMAGE"; then
  podman build -f "$ROOT/scripts/Containerfile.plasma" -t "$IMAGE" "$ROOT"
fi

mkdir -p "$OUT_DIR"

podman run --rm \
  -v "$ROOT:/workspace:Z" \
  -w /workspace \
  -e QT_QPA_PLATFORM=offscreen \
  -e QML_XHR_ALLOW_FILE_READ=1 \
  -e LC_ALL=C.UTF-8 \
  -e QT_FORCE_STDERR_LOGGING=1 \
  -e QT_LOGGING_RULES="qml.debug=true" \
  "$IMAGE" \
  bash -euo pipefail -c '
    QML_BIN="$(command -v qml6 || command -v qml || echo /usr/lib64/qt6/bin/qml)"
    QMLTEST_BIN="$(command -v qmltestrunner-qt6 || command -v qmltestrunner || echo /usr/lib64/qt6/bin/qmltestrunner)"
    QMLLINT_BIN="$(command -v qmllint-qt6 || command -v qmllint || echo /usr/lib64/qt6/bin/qmllint)"

    echo "[plasma 1/5] sync check"
    node scripts/sync-plasma-core.mjs --check

    echo "[plasma 2/5] kpackagetool6 install test"
    TMP_XDG="$(mktemp -d)"
    trap "rm -rf \"$TMP_XDG\"" EXIT
    XDG_DATA_HOME="$TMP_XDG" kpackagetool6 -t Plasma/Applet -i plasma/package
    XDG_DATA_HOME="$TMP_XDG" kpackagetool6 -t Plasma/Applet --show io.github.amir_azzam.tuckisland
    XDG_DATA_HOME="$TMP_XDG" kpackagetool6 -t Plasma/Applet -r io.github.amir_azzam.tuckisland

    echo "[plasma 3/5] Qt 6 QJSEngine core test suite"
    timeout 30 "$QML_BIN" scripts/plasma-test.qml

    echo "[plasma 4/5] Qt 6 widget interaction tests"
    timeout 60 "$QMLTEST_BIN" -input scripts/plasma-ui-test.qml

    echo "[plasma 5/5] Offscreen Qt 6 screenshots"
    timeout 45 "$QML_BIN" scripts/plasma-screenshot.qml

    if [[ -x "$QMLLINT_BIN" ]]; then
      echo "[plasma lint] qmllint syntax check"
      "$QMLLINT_BIN" -I /usr/lib64/qt6/qml --compiler disable --unqualified disable --missing-property disable --unused-imports disable plasma/package/contents/ui/*.qml plasma/package/contents/ui/cards/*.qml plasma/package/contents/ui/config/*.qml || true
    fi
  '
