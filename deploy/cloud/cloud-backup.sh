#!/usr/bin/env bash
# Cloud DB backup + restore drill (C13). Installed by the package and run
# by rainbow-cloud-backup.{service,timer}; RAINBOW_HOME comes from the
# unit. Writes a timestamped snapshot with `rainbow-cloud backup`, proves
# it restores with `rainbow-cloud drill` (restore round-trip in a temp
# area), and keeps the 14 newest snapshots by filename timestamp - even
# if an earlier step fails. The DB is public data (no reader data by
# design), but it is still backed up and drilled; an offsite copy belongs
# to the deploy pipeline (C15), not this script.
set -euo pipefail
RAINBOW_HOME="${RAINBOW_HOME:?RAINBOW_HOME must be set}"
BIN="${RAINBOW_BIN:-/opt/rainbow/current/rainbow-cloud}"

prune_backups() {
  local keep=14
  local files=()
  shopt -s nullglob
  files=("$RAINBOW_HOME"/backups/rainbow-cloud-*.sqlite3)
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

[ -x "$BIN" ] || { echo "cloud-backup: no binary at $BIN" >&2; exit 1; }
stamp=$(date -u +%Y%m%d-%H%M%SZ)
dest="$RAINBOW_HOME/backups/rainbow-cloud-$stamp.sqlite3"
mkdir -p "$(dirname "$dest")"
"$BIN" backup "$dest"
"$BIN" drill "$dest"