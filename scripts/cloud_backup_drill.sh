#!/usr/bin/env bash
# cloud_backup_drill.sh - C17 backup/restore drill. Two jobs:
#
#   1. default mode: prove the backup -> drill -> restore chain end to
#      end in a temp home (never the live data dir): back up a home's DB
#      (copied from the live home when there is one, otherwise seeded
#      with `init`), verify it with `rainbow-cloud drill`, then restore
#      it into a second temp home and compare story counts. This is the
#      repo-side proof; it needs no root, no network and no systemd.
#
#   2. --offsite mode: run the offsite copy step
#      (deploy/cloud/cloud-backup-offsite.sh): encrypted copy of the
#      newest snapshot to the owner's target + decrypt-and-drill
#      verification. Unconfigured, that step prints setup instructions
#      and exits 0 (an offsite target is never required).
#
# The live-host instruction block is printed at the end of the default
# run: the same chain on the origin, where the snapshots and the daily
# timer live.
#
# Usage:
#   scripts/cloud_backup_drill.sh            # temp-home drill + live instructions
#   scripts/cloud_backup_drill.sh --offsite  # encrypted offsite copy step
#
# Env: RAINBOW_BIN (binary override), RAINBOW_HOME (source home;
# default /var/lib/rainbow when it exists).
set -euo pipefail
cd "$(dirname "$0")/.."

MODE="drill"
[ "${1:-}" = "--offsite" ] && { MODE="offsite"; shift; }
[ $# -eq 0 ] || { echo "usage: cloud_backup_drill.sh [--offsite]" >&2; exit 2; }

pass=0
fail=0
ok()  { pass=$((pass + 1)); echo "drill: ok   - $1"; }
bad() { fail=$((fail + 1)); echo "drill: FAIL - $1"; }

# --- offsite mode -------------------------------------------------------------

if [ "$MODE" = offsite ]; then
  here="$(cd "$(dirname "$0")/.." && pwd)"
  script="$here/deploy/cloud/cloud-backup-offsite.sh"
  [ -x "$script" ] || script="/opt/rainbow/current/scripts/cloud-backup-offsite.sh"
  [ -x "$script" ] || { echo "drill: no cloud-backup-offsite.sh found (repo or installed release)" >&2; exit 1; }
  exec "$script"
fi

# --- binary resolution ----------------------------------------------------------

BIN="${RAINBOW_BIN:-}"
if [ -z "$BIN" ]; then
  for cand in /opt/rainbow/current/rainbow-cloud \
              "$(pwd)/target/release/rainbow-cloud" \
              "$(pwd)/target/release/rainbow"; do
    if [ -x "$cand" ]; then BIN="$cand"; break; fi
  done
fi
[ -n "$BIN" ] || { echo "drill: no rainbow-cloud binary (build it, or set RAINBOW_BIN)" >&2; exit 1; }
case "$BIN" in
  *rainbow-cloud) cloud_build=1 ;;
  *) cloud_build=0 ;;
esac
echo "drill: binary: $BIN"

# --- source home ------------------------------------------------------------------

SRC="${RAINBOW_HOME:-}"
if [ -z "$SRC" ]; then
  [ -d /var/lib/rainbow ] && SRC=/var/lib/rainbow
fi
if [ -n "$SRC" ] && [ -f "$SRC/rainbow.sqlite3" ]; then
  echo "drill: source home: $SRC (live DB will be copied)"
  have_live_db=1
else
  echo "drill: no live DB found; the drill seeds a fixture corpus with 'init'"
  have_live_db=0
fi

# --- temp homes --------------------------------------------------------------------

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
SRC_HOME="$TMP/src"
RESTORE_HOME="$TMP/restore"
mkdir -p "$SRC_HOME" "$RESTORE_HOME"

# Config: the cloud binary refuses every command without profile = "cloud"
# (C01), so both temp homes carry one - the live home's config when there
# is a live home, else the tracked secret-free template.
seed_config() { # $1 = home
  local home="$1"
  if [ "$have_live_db" -eq 1 ] && [ -f "$SRC/config.toml" ]; then
    cp "$SRC/config.toml" "$home/config.toml"
  elif [ -f data/config.cloud.toml ]; then
    cp data/config.cloud.toml "$home/config.toml"
  elif [ "$cloud_build" -eq 1 ]; then
    bad "no config.toml to seed $home (live home has none and the repo template is missing)"
    exit 1
  fi
}
seed_config "$SRC_HOME"
seed_config "$RESTORE_HOME"

# --- step 1: get a DB into the source temp home -----------------------------------

if [ "$have_live_db" -eq 1 ]; then
  cp "$SRC/rainbow.sqlite3" "$SRC_HOME/rainbow.sqlite3"
  # WAL sidecars belong to the same database; carry them so the copy is
  # the live state, not a stale checkpoint.
  for side in "$SRC"/rainbow.sqlite3-wal "$SRC"/rainbow.sqlite3-shm; do
    if [ -f "$side" ]; then
      cp "$side" "$SRC_HOME/$(basename "$side")"
    fi
  done
  ok "copied the live DB into the temp home"
else
  if env RAINBOW_HOME="$SRC_HOME" "$BIN" init >/dev/null 2>&1; then
    ok "'init' seeded the fixture corpus"
  else
    bad "'init' failed on the temp home"
    exit 1
  fi
fi

src_count=$(python3 - "$SRC_HOME/rainbow.sqlite3" <<'PY'
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
print(conn.execute("SELECT COUNT(*) FROM stories").fetchone()[0])
PY
)
echo "drill: source home holds $src_count stories"

# --- step 2: backup -----------------------------------------------------------------

BACKUP="$TMP/drill-backup.sqlite3"
if env RAINBOW_HOME="$SRC_HOME" "$BIN" backup "$BACKUP"; then
  [ -s "$BACKUP" ] && ok "'backup' wrote a non-empty snapshot" || bad "'backup' produced an empty file"
else
  bad "'backup' failed"
fi

# --- step 3: drill (verify + restore round-trip) -----------------------------------

drill_out=$(env RAINBOW_HOME="$SRC_HOME" "$BIN" drill "$BACKUP" 2>&1) && rc=0 || rc=$?
if [ "$rc" -eq 0 ] && printf '%s' "$drill_out" | grep -q "drill ok"; then
  ok "'drill' verified the archive and restored it: $drill_out"
else
  bad "'drill' failed (rc=$rc): $drill_out"
fi

# --- step 4: full restore into a second temp home ------------------------------------

if env RAINBOW_HOME="$RESTORE_HOME" "$BIN" restore "$BACKUP" >/dev/null 2>&1; then
  restored_count=$(python3 - "$RESTORE_HOME/rainbow.sqlite3" <<'PY'
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
print(conn.execute("SELECT COUNT(*) FROM stories").fetchone()[0])
PY
)
  if [ "$restored_count" = "$src_count" ]; then
    ok "'restore' into a fresh home kept all $restored_count stories"
  else
    bad "story count mismatch after restore: $restored_count vs $src_count"
  fi
else
  bad "'restore' failed on the backup file"
fi

# --- verdict + live instructions -------------------------------------------------------

echo
if [ "$fail" -gt 0 ]; then
  echo "drill: $pass ok, $fail FAIL - the backup chain is NOT proven"
  exit 1
fi
echo "drill: $pass ok, 0 FAIL - backup, drill and restore all proven in the temp home"
echo
echo "Live drill on the origin (as root; the daily timer runs this chain at 03:45):"
cat <<'EOF'
  # The full timer path: backup + drill + offsite copy (when configured):
  sudo systemctl start rainbow-cloud-backup.service
  journalctl -u rainbow-cloud-backup.service -n 20 --no-pager

  # Manual snapshot + restore round-trip:
  sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
    /opt/rainbow/current/rainbow-cloud backup /var/lib/rainbow/backups/manual.sqlite3
  sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
    /opt/rainbow/current/rainbow-cloud drill /var/lib/rainbow/backups/manual.sqlite3

  # Offsite copy step (encrypted copy + decrypt-and-drill verification):
  scripts/cloud_backup_drill.sh --offsite   (from the repo)
  # or, unconfigured, it prints the owner setup instructions.
EOF
