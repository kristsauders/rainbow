#!/usr/bin/env bash
# Cloud DB backup + restore drill (C13; C17 added the offsite step).
# Installed by the package and run by rainbow-cloud-backup.{service,timer};
# RAINBOW_HOME comes from the unit. Writes a timestamped snapshot with
# `rainbow-cloud backup`, proves it restores with `rainbow-cloud drill`
# (restore round-trip in a temp area), keeps the 14 newest snapshots by
# filename timestamp - even if an earlier step fails - and then runs the
# C17 offsite copy step, which makes an encrypted copy to the owner's
# target when one is configured (/etc/rainbow/backup.env or the unit env)
# and prints setup instructions otherwise. The DB is public data (no
# reader data by design), but it is still backed up and drilled.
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

# C17: the offsite copy step (encrypted copy to the owner's target when
# one is configured; setup instructions otherwise, exit 0). A configured
# but failing copy fails this unit loudly - the timer journal must show
# it, never swallow it.
here=$(cd "$(dirname "$0")" && pwd)
if [ -x "$here/cloud-backup-offsite.sh" ]; then
  "$here/cloud-backup-offsite.sh" || {
    echo "cloud-backup: OFFSITE COPY FAILED (see the lines above)" >&2
    exit 1
  }
fi