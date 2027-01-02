#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PLUGIN_ID="io.github.amir_azzam.tuckisland"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
PKG_DIR="$ROOT/plasma/package"
ADD_PANEL=0
AUTOUPDATE=1

for arg in "$@"; do
  if [[ "$arg" == "--add-panel" ]]; then
    ADD_PANEL=1
  elif [[ "$arg" == "--no-autoupdate" ]]; then
    AUTOUPDATE=0
  else
    echo "usage: $0 [--add-panel] [--no-autoupdate]" >&2
    exit 2
  fi
done

if ! command -v kpackagetool6 >/dev/null 2>&1; then
  echo "kpackagetool6 is required for KDE Plasma 6 installation." >&2
  exit 1
fi

if command -v node >/dev/null 2>&1; then
  node "$ROOT/scripts/sync-plasma-core.mjs"
fi

if kpackagetool6 -t Plasma/Applet --show "$PLUGIN_ID" >/dev/null 2>&1; then
  kpackagetool6 -t Plasma/Applet -u "$PKG_DIR"
  echo "Updated $PLUGIN_ID"
  echo "Restart Plasma to load the new version: systemctl --user restart plasma-plasmashell.service"
else
  kpackagetool6 -t Plasma/Applet -i "$PKG_DIR"
  echo "Installed $PLUGIN_ID"
fi

if [[ "$ADD_PANEL" -eq 1 ]]; then
  QDBUS_BIN="$(command -v qdbus6 || command -v qdbus-qt6 || command -v qdbus || true)"
  if [[ -n "$QDBUS_BIN" ]]; then
    SCRIPT='var id = "io.github.amir_azzam.tuckisland"; if (!panels().some(function (q) { return q.widgets(id).length > 0; })) { var p = new Panel; p.location = "top"; p.alignment = "center"; p.lengthMode = "fit"; p.floating = true; p.hiding = "none"; p.height = 32; p.addWidget(id); }'
    "$QDBUS_BIN" org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "$SCRIPT" >/dev/null
    echo "Tuck Island panel is ready."
  else
    echo "Warning: qdbus6, qdbus-qt6 and qdbus not found; add Tuck Island manually from Add Widgets." >&2
  fi
else
  echo "Add Tuck Island from Plasma Edit Mode -> Add Widgets, or re-run with --add-panel."
fi

if [[ "$AUTOUPDATE" -eq 1 && -f "$ROOT/scripts/update.sh" ]]; then
  mkdir -p "$DATA_HOME/tuck-island"
  cp "$ROOT/scripts/update.sh" "$DATA_HOME/tuck-island/update.sh"
  chmod 755 "$DATA_HOME/tuck-island/update.sh"
  bash "$DATA_HOME/tuck-island/update.sh" --enable-timer
fi
