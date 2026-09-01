#!/usr/bin/env bash
# PI Link daemon installer.
#
# Builds the TypeScript relay (_stage/relay-ts) into a single self-contained
# binary (`bun build --compile`) and registers it as a launchd LaunchAgent
# (`com.pilink.daemon`). The daemon listens on port 9900 and waits for commands
# from the Rust app (PI Link) — no manual `pi-relay-up` needed after login.
#
# Usage:
#   ./install_daemon.sh [COMMAND]
#
# Commands:
#   install     build + install + start LaunchAgent        (default)
#   uninstall   stop + remove LaunchAgent (binary kept)
#   status      show launchd state of the daemon
#   restart     stop + start the LaunchAgent
#   logs        tail the daemon log        (optional arg: N lines, default 50)
#   build       compile the binary only
#
# Overrides (env):
#   PI_LINK_DAEMON_PORT  dispatcher port (default 9900)
#   PI_LINK_DAEMON_BIND  bind address    (default 0.0.0.0)

set -euo pipefail

LABEL="com.pilink.daemon"
RELAY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_BUILD="$RELAY_DIR/bin/pi-link-daemon"
INSTALL_BIN="$HOME/.pi-link/daemon/pi-link-daemon"
PLIST_TEMPLATE="$RELAY_DIR/com.pilink.daemon.plist"
PLIST_DST="$HOME/Library/LaunchAgents/$LABEL.plist"
LOG_DIR="$HOME/.pi-link/logs"
OUT_LOG="$LOG_DIR/pi-link-daemon.out.log"
ERR_LOG="$LOG_DIR/pi-link-daemon.err.log"
PORT="${PI_LINK_DAEMON_PORT:-9900}"
BIND="${PI_LINK_DAEMON_BIND:-0.0.0.0}"

log() { echo "[$1] $2"; }

require_bun() {
  if ! command -v bun >/dev/null 2>&1; then
    echo "error: 'bun' not found in PATH. Install it first: https://bun.sh" >&2
    exit 1
  fi
}

build() {
  require_bun
  mkdir -p "$(dirname "$BIN_BUILD")"
  log build "compiling $BIN_BUILD (bun build --compile)..."
  (cd "$RELAY_DIR" && bun build --compile ./src/index.ts --outfile "$BIN_BUILD")
  log build "done: $BIN_BUILD"
}

write_plist() {
  mkdir -p "$HOME/Library/LaunchAgents"
  # __HOME__/__BIN__/__PORT__/__BIND__ contain no '@'; safe delimiter.
  sed -e "s@__HOME__@$HOME@g" \
      -e "s@__BIN__@$INSTALL_BIN@g" \
      -e "s@__PORT__@$PORT@g" \
      -e "s@__BIND__@$BIND@g" \
      "$PLIST_TEMPLATE" > "$PLIST_DST"
  log install "wrote $PLIST_DST (port=$PORT bind=$BIND)"
}

bootstrap() {
  # Remove any previous instance, ignore if not loaded.
  launchctl bootout "gui/$(id -u)" "$PLIST_DST" 2>/dev/null || true
  launchctl bootstrap "gui/$(id -u)" "$PLIST_DST"
}

install() {
  build
  mkdir -p "$(dirname "$INSTALL_BIN")" "$LOG_DIR"
  cp -f "$BIN_BUILD" "$INSTALL_BIN"
  chmod +x "$INSTALL_BIN"
  log install "installed binary -> $INSTALL_BIN"

  write_plist
  bootstrap
  log install "LaunchAgent '$LABEL' installed + started."
  echo "  logs:  tail -f $OUT_LOG"
  echo "  state: launchctl print gui/$(id -u)/$LABEL"
}

uninstall() {
  launchctl bootout "gui/$(id -u)" "$PLIST_DST" 2>/dev/null || true
  rm -f "$PLIST_DST"
  log uninstall "removed LaunchAgent '$LABEL' (binary kept at $INSTALL_BIN)"
}

status() {
  if launchctl print "gui/$(id -u)/$LABEL" >/dev/null 2>&1; then
    echo "loaded. State:"
    launchctl print "gui/$(id -u)/$LABEL" | grep -E "state =|pid =|program =" || true
  else
    echo "not loaded (LaunchAgent $LABEL is not running)."
  fi
}

restart() {
  write_plist
  bootstrap
  log restart "restarted '$LABEL'."
}

logs() {
  local n="${1:-50}"
  if [[ ! -f "$OUT_LOG" ]]; then
    echo "no log yet at $OUT_LOG"
    return 0
  fi
  tail -n "$n" "$OUT_LOG"
}

cmd="${1:-install}"
case "$cmd" in
  build)      build ;;
  install)    install ;;
  uninstall)  uninstall ;;
  status)     status ;;
  restart)    restart ;;
  logs)       logs "${2:-50}" ;;
  help|-h|--help)
    sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
    ;;
  *)
    echo "unknown command: $cmd" >&2
    echo "usage: $0 {install|uninstall|status|restart|logs [N]|build}" >&2
    exit 1
    ;;
esac