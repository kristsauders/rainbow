#!/usr/bin/env bash
# cloud-backup-offsite.sh - C17 offsite copy of the rainbow-cloud DB
# snapshot: encrypt the newest local backup, copy it to the owner's
# offsite target, then decrypt-and-drill the copy back so an offsite
# backup is only ever claimed when it is proven restorable.
#
# The DB is public data (no reader data by design), but it is still
# backed up offsite: a lost VM should never mean a lost feed history.
#
# Configuration (owner's choice; nothing is required for the repo side):
#   RAINBOW_OFFSITE_TARGET            destination. Either a local/mounted
#                                     directory path, or an rclone remote
#                                     path (rclone:bucket/prefix...).
#   RAINBOW_OFFSITE_PASSPHRASE_FILE   file (mode 600, owned by the user
#                                     running the backup) holding the
#                                     encryption passphrase. Preferred
#                                     over the env form below.
#   RAINBOW_OFFSITE_PASSPHRASE        passphrase directly in the env
#                                     (works, but a 600 file is safer).
#   RAINBOW_OFFSITE_KEEP              local-target copies to keep
#                                     (default 14, matching the on-box
#                                     rotation; rclone targets rotate by
#                                     hand - the script says so).
#   RAINBOW_HOME                      data home (default /var/lib/rainbow).
#
# The config also works from /etc/rainbow/backup.env (mode 600, owned by
# the rainbow user): the daily backup unit calls this script, so putting
# the variables there enables the offsite copy on the timer path with no
# unit change. When RAINBOW_OFFSITE_TARGET is unset this script prints
# setup instructions and exits 0 - an offsite target is never required.
#
# Encryption: gpg symmetric AES256 only, and the passphrase rides stdin,
# never argv (argv is visible in ps). gpg-only is deliberate: one tested
# crypto path beats two half-tested ones. No gpg: hard failure with
# instructions - an unencrypted offsite copy is not an option.
set -euo pipefail

RAINBOW_HOME="${RAINBOW_HOME:-/var/lib/rainbow}"
BACKUP_DIR="${RAINBOW_BACKUP_DIR:-$RAINBOW_HOME/backups}"
BIN="${RAINBOW_BIN:-/opt/rainbow/current/rainbow-cloud}"
KEEP="${RAINBOW_OFFSITE_KEEP:-14}"

log() { printf 'offsite-backup: %s\n' "$*"; }
die() { printf 'offsite-backup: %s\n' "$*" >&2; exit 1; }

# Owner config file (600, rainbow-owned) when present.
if [ -f /etc/rainbow/backup.env ] && [ -r /etc/rainbow/backup.env ]; then
  # shellcheck disable=SC1091  # owner-supplied env file, sourced on purpose
  . /etc/rainbow/backup.env
fi

setup_instructions() {
  cat <<'EOF'
offsite-backup: NOT CONFIGURED - no encrypted offsite copy was made.
To enable it (owner's target, owner's passphrase; nothing goes in the repo):
  1. Pick a target the origin can reach: a mounted/offline disk directory,
     or an rclone remote (rclone:bucket/prefix...).
  2. Create the passphrase file, e.g.:
       sudo -u rainbow sh -c 'umask 077; printf "%s\n" "$(openssl rand -base64 32)" > /etc/rainbow/backup-pass'
     (store the passphrase itself somewhere only the owner knows).
  3. Write /etc/rainbow/backup.env (mode 600, owned by rainbow):
       RAINBOW_OFFSITE_TARGET=/mnt/offsite/rainbow   (or rclone:bucket/rainbow)
       RAINBOW_OFFSITE_PASSPHRASE_FILE=/etc/rainbow/backup-pass
  4. Re-run the backup once to prove it:
       sudo systemctl start rainbow-cloud-backup.service
       journalctl -u rainbow-cloud-backup.service -n 20
The daily timer then copies + verifies each snapshot automatically.
EOF
}

if [ -z "${RAINBOW_OFFSITE_TARGET:-}" ]; then
  setup_instructions
  exit 0
fi

[ -n "${RAINBOW_OFFSITE_PASSPHRASE_FILE:-}" ] || [ -n "${RAINBOW_OFFSITE_PASSPHRASE:-}" ] \
  || die "RAINBOW_OFFSITE_TARGET is set but no passphrase (RAINBOW_OFFSITE_PASSPHRASE_FILE or RAINBOW_OFFSITE_PASSPHRASE); an unencrypted offsite copy is not an option"
command -v gpg >/dev/null 2>&1 \
  || die "gpg not installed; install gnupg on the origin (an unencrypted offsite copy is not an option)"

newest=$(ls -t "$BACKUP_DIR"/rainbow-cloud-*.sqlite3 2>/dev/null | head -1 || true)
[ -n "$newest" ] || die "no snapshots in $BACKUP_DIR (run the daily backup first)"
[ -x "$BIN" ] || die "no binary at $BIN (RAINBOW_BIN override for dev hosts)"

# Passphrase into a variable once (file preferred over env); it rides
# gpg's stdin, never argv, and never lands in a log line.
pass=""
if [ -n "${RAINBOW_OFFSITE_PASSPHRASE_FILE:-}" ]; then
  [ -r "$RAINBOW_OFFSITE_PASSPHRASE_FILE" ] || die "passphrase file not readable: $RAINBOW_OFFSITE_PASSPHRASE_FILE"
  pass=$(cat "$RAINBOW_OFFSITE_PASSPHRASE_FILE")
else
  pass="$RAINBOW_OFFSITE_PASSPHRASE"
fi
[ -n "$pass" ] || die "empty passphrase"

stamp=$(date -u +%Y%m%d-%H%M%SZ)
out_name="rainbow-cloud-offsite-$stamp.sqlite3.gpg"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# --- encrypt ------------------------------------------------------------------

enc="$WORK/$out_name"
printf '%s' "$pass" | gpg --batch --yes --quiet \
  --symmetric --cipher-algo AES256 --passphrase-fd 0 \
  --output "$enc" "$newest" \
  || die "gpg encryption failed"
log "encrypted $(basename "$newest") -> $out_name (gpg AES256)"

# --- copy to the owner's target -----------------------------------------------

is_rclone=0
case "$RAINBOW_OFFSITE_TARGET" in
  rclone:*)
    is_rclone=1
    command -v rclone >/dev/null 2>&1 || die "target is an rclone remote but rclone is not installed"
    rclone copyto "$enc" "$RAINBOW_OFFSITE_TARGET/$out_name" \
      || die "rclone copy failed"
    log "copied to $RAINBOW_OFFSITE_TARGET/$out_name"
    ;;
  *)
    mkdir -p "$RAINBOW_OFFSITE_TARGET" \
      || die "cannot create target directory $RAINBOW_OFFSITE_TARGET"
    install -m 600 "$enc" "$RAINBOW_OFFSITE_TARGET/$out_name" \
      || die "copy to $RAINBOW_OFFSITE_TARGET failed"
    log "copied to $RAINBOW_OFFSITE_TARGET/$out_name"
    ;;
esac

# --- prove the copy restores: read it back, decrypt, drill ---------------------
# The offsite set is only as good as its newest verified copy: decrypt the
# file as it now sits at the target (read back through rclone for remote
# targets) and run the app's own drill on the result.

remote_copy="$WORK/remote-copy.gpg"
if [ "$is_rclone" -eq 1 ]; then
  rclone cat "$RAINBOW_OFFSITE_TARGET/$out_name" > "$remote_copy" 2>/dev/null \
    || die "could not read the offsite copy back ($RAINBOW_OFFSITE_TARGET)"
else
  remote_copy="$RAINBOW_OFFSITE_TARGET/$out_name"
fi
# Remove the copy we just made from the target (local dir or rclone).
# Used when verification fails: an offsite copy we cannot decrypt and
# drill is worse than none - the owner must never count it.
remove_remote_copy() {
  if [ "$is_rclone" -eq 1 ]; then
    rclone deletefile "$RAINBOW_OFFSITE_TARGET/$out_name" >/dev/null 2>&1 || true
  else
    rm -f "$RAINBOW_OFFSITE_TARGET/$out_name" 2>/dev/null || true
  fi
}

dec="$WORK/restored.sqlite3"
printf '%s' "$pass" | gpg --batch --yes --quiet --decrypt \
  --passphrase-fd 0 --output "$dec" "$remote_copy" \
  || {
    remove_remote_copy
    die "offsite copy failed to decrypt (corrupt or incomplete copy); the bad copy was removed from the target"
  }
chmod 600 "$dec"
# Drill the decrypted archive. `drill <file>` restores into its own
# scratch dir and never touches the live DB, so it runs against the real
# data home (which carries the config.toml the cloud binary requires).
if ! "$BIN" drill "$dec"; then
  remove_remote_copy
  die "offsite copy did not drill clean; the copy was removed from the target (treat the rest of the set as suspect)"
fi
log "offsite copy verified: drill ok on the decrypted copy"

# --- rotation --------------------------------------------------------------------

if [ "$is_rclone" -eq 1 ]; then
  log "rclone targets are not auto-rotated by this script; prune $RAINBOW_OFFSITE_TARGET by hand past $KEEP copies"
else
  files=()
  shopt -s nullglob
  for f in "$RAINBOW_OFFSITE_TARGET"/rainbow-cloud-offsite-*.sqlite3.gpg; do
    files+=("$f")
  done
  shopt -u nullglob
  if [ "${#files[@]}" -gt "$KEEP" ]; then
    printf '%s\n' "${files[@]}" | sort -r | tail -n +$((KEEP + 1)) | while IFS= read -r old; do
      rm -f -- "$old"
    done
    log "rotated the offsite set to $KEEP copies"
  fi
fi

log "offsite copy done ($out_name, verified restorable)"
