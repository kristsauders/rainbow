#!/usr/bin/env bash
# Scheduled Rainbow backup + drill. Install as a user systemd timer
# (see deploy/rainbow-backup.{service,timer}); RAINBOW_HOME is set
# in the service unit. Writes a timestamped backup, then proves it
# restores with `rainbow drill`.
set -euo pipefail
stamp=$(date +%Y%m%d-%H%M%S)
dest="${RAINBOW_HOME:?RAINBOW_HOME must be set}/backups/rainbow-$stamp.sqlite3"
mkdir -p "$(dirname "$dest")"
BIN="${RAINBOW_BIN:-$HOME/rainbow/target/release/rainbow}"
[ -x "$BIN" ] || BIN="$HOME/rainbow/target/debug/rainbow"
"$BIN" backup "$dest"
"$BIN" maintain vacuum
"$BIN" drill
# Retention: keep the 14 newest backups.
ls -1t "$RAINBOW_HOME/backups"/rainbow-*.sqlite3 2>/dev/null | tail -n +15 | xargs -r rm -f
