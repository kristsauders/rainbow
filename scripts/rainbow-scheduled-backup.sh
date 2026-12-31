#!/usr/bin/env bash
# Scheduled Rainbow backup + drill. Install as a user systemd timer
# (see deploy/rainbow-backup.{service,timer}); RAINBOW_HOME is set
# in the service unit. Writes a timestamped backup, then proves it
# restores with `rainbow drill`, and keeps the 14 newest by filename
# timestamp (even if an earlier step fails).
set -euo pipefail
RAINBOW_HOME="${RAINBOW_HOME:?RAINBOW_HOME must be set}"
prune_backups() {
  local keep=14
  local files=()
  shopt -s nullglob
  files=("$RAINBOW_HOME"/backups/rainbow-*.sqlite3)
  shopt -u nullglob
  if [ "${#files[@]}" -le "$keep" ]; then
    return 0
  fi
  printf '%s\n' "${files[@]}" | sort -r | tail -n +$((keep + 1)) | while IFS= read -r old; do
    rm -f -- "$old"
    rm -rf -- "${old%.sqlite3}.assets"
  done
}
trap prune_backups EXIT
stamp=$(date +%Y%m%d-%H%M%S)
dest="${RAINBOW_HOME}/backups/rainbow-$stamp.sqlite3"
mkdir -p "$(dirname "$dest")"
BIN="${RAINBOW_BIN:-$HOME/rainbow/target/release/rainbow}"
[ -x "$BIN" ] || BIN="$HOME/rainbow/target/debug/rainbow"
"$BIN" backup "$dest"
"$BIN" maintain vacuum
"$BIN" drill "$dest"
