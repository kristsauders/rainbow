#!/usr/bin/env bash
# Host-side installer/upgrader for rainbow-cloud (C13). C15 drives this
# over SSH; on a fresh VM the cloud-init template calls it too. It runs
# as root (it owns /opt, /etc/rainbow and systemd) while the service
# itself runs as the unprivileged `rainbow` user - the app never gets
# root, and no secret is ever an argument or an environment default
# here (the key lives in /etc/rainbow/cloud.env, supplied separately).
#
# Layout:
#   /opt/rainbow/releases/<version>/   immutable release payload
#   /opt/rainbow/current               symlink -> releases/<version>
#   /var/lib/rainbow/                  RAINBOW_HOME: DB, config, backups
#   /etc/rainbow/cloud.env             secrets file (mode 600)
#
# Usage:
#   cloud-install.sh <tarball>              install/upgrade a version
#   cloud-install.sh --rollback [N]         flip back N versions (default 1)
#   cloud-install.sh --rollback --restore-db <backup> [N]
#                                           ... and restore that DB snapshot
#
# Upgrade flow: verify the tarball (SHA256SUMS inside the package, and
# $EXPECTED_SHA256 when provided), extract to a staging dir, copy into
# releases/<version>, back up the live DB with the OLD binary, flip the
# current symlink atomically, install the systemd units, daemon-reload,
# restart, wait for /healthz - and flip back + restart on failure. The
# DB backup is kept for manual restore (migrations may not need it);
# --restore-db is the only path that restores it.
#
# Development hosts exercise the file operations only: set
# RAINBOW_SKIP_SYSTEMD=1 (plus RAINBOW_INSTALL_PREFIX/RAINBOW_DATA_HOME
# overrides) and the systemd/health steps are skipped with a notice,
# never faked. On a real VM systemd is present and the full sequence
# runs.
set -euo pipefail

PREFIX="${RAINBOW_INSTALL_PREFIX:-/opt/rainbow}"
DATA_HOME="${RAINBOW_DATA_HOME:-/var/lib/rainbow}"
ENV_FILE="${RAINBOW_ENV_FILE:-/etc/rainbow/cloud.env}"
APP_USER="${RAINBOW_APP_USER:-rainbow}"
HEALTH_URL="${RAINBOW_HEALTH_URL:-http://127.0.0.1:443/healthz}"
HEALTH_TIMEOUT_SECS="${RAINBOW_HEALTH_TIMEOUT_SECS:-30}"
KEEP_RELEASES="${RAINBOW_KEEP_RELEASES:-5}"
STAGE=""

log() { printf 'cloud-install: %s\n' "$*"; }
die() { printf 'cloud-install: %s\n' "$*" >&2; exit 1; }
# An EXIT trap whose last command fails would overwrite the script's exit
# status, so the empty-STAGE case must stay status-0 (C15 dry run caught
# this: --rollback exits non-zero despite a successful flip).
cleanup_stage() { [ -z "$STAGE" ] || rm -rf "$STAGE"; }
trap cleanup_stage EXIT

have_systemd() {
  [ "${RAINBOW_SKIP_SYSTEMD:-0}" != 1 ] || return 1
  [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1
}

# Run a command as the unprivileged app user when running as root with
# that user present; otherwise run it directly (dev hosts).
as_app() {
  if [ "$(id -u)" -eq 0 ] && id "$APP_USER" >/dev/null 2>&1; then
    runuser -u "$APP_USER" -- "$@"
  else
    "$@"
  fi
}

# chown only when root; dev hosts keep their own ownership.
app_chown() {
  if [ "$(id -u)" -eq 0 ] && id "$APP_USER" >/dev/null 2>&1; then
    chown "$APP_USER:$APP_USER" "$@"
  fi
}

service_ctl() {
  if have_systemd; then
    systemctl "$@"
  else
    log "systemd unavailable: skipped 'systemctl $*'"
  fi
}

# Atomic symlink flip: write the new link under a temp name, then mv -T it
# over current. Readers never see a half-updated symlink.
flip_current() { # $1 = release dir (absolute)
  ln -sn "$1" "$PREFIX/current.new"
  mv -T "$PREFIX/current.new" "$PREFIX/current"
}

current_release() {
  readlink -f "$PREFIX/current" 2>/dev/null || true
}

wait_health() {
  command -v curl >/dev/null 2>&1 || { log "curl missing: health not checked"; return 0; }
  local deadline=$((SECONDS + HEALTH_TIMEOUT_SECS)) body=""
  while [ "$SECONDS" -lt "$deadline" ]; do
    body=$(curl -fsS --max-time 5 "$HEALTH_URL" 2>/dev/null || true)
    case "$body" in
      *'"ok":true'*) return 0 ;;
    esac
    sleep 1
  done
  log "health check failed: $HEALTH_URL did not answer ok within ${HEALTH_TIMEOUT_SECS}s"
  return 1
}

restart_and_health() { # $1 = human label
  if ! have_systemd; then
    log "no systemd: restart/health skipped (dev host)"
    return 0
  fi
  service_ctl restart rainbow-cloud.service
  if ! wait_health; then
    return 1
  fi
  log "$1: healthy"
}

rollback_to() { # $1 = release dir
  flip_current "$1"
  log "current -> $1"
  restart_and_health "rollback" || {
    log "rollback target unhealthy; inspect: journalctl -u rainbow-cloud"
    return 1
  }
}

prune_old_releases() {
  local dir="$PREFIX/releases" current ver newest
  [ -d "$dir" ] || return 0
  current=$(basename "$(current_release)" 2>/dev/null || echo "")
  # Newest first by version; drop everything past KEEP_RELEASES except the
  # release current points at (a rollback target stays reachable).
  local keep=()
  while IFS= read -r ver; do
    [ -n "$ver" ] || continue
    keep+=("$ver")
  done < <(find "$dir" -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort -Vr)
  local i=0
  for ver in "${keep[@]}"; do
    i=$((i + 1))
    if [ "$i" -le "$KEEP_RELEASES" ] || [ "$ver" = "$current" ]; then
      continue
    fi
    log "pruning old release $ver"
    rm -rf -- "$dir/$ver"
  done
}

# --- install / upgrade -------------------------------------------------

install_tarball() {
  local tarball="$1"
  [ -f "$tarball" ] || die "no such tarball: $tarball"
  local base version
  base=$(basename "$tarball")
  version=$(printf '%s\n' "$base" | sed -nE 's/^rainbow-cloud-([0-9][^-]*)-linux-[^/]*\.tar\.gz$/\1/p')
  [ -n "$version" ] || die "cannot read a version from '$base' (expected rainbow-cloud-<version>-linux-<arch>.tar.gz)"

  # Verify before anything is installed.
  local actual
  actual=$(sha256sum "$tarball" | awk '{print $1}')
  if [ -n "${EXPECTED_SHA256:-}" ] && [ "$actual" != "$EXPECTED_SHA256" ]; then
    die "tarball SHA-256 mismatch (got $actual, expected $EXPECTED_SHA256)"
  fi
  log "tarball SHA-256: $actual"

  local payload
  STAGE=$(mktemp -d)
  tar -xzf "$tarball" -C "$STAGE"
  payload="$STAGE/rainbow-cloud"
  [ -f "$payload/bin/rainbow-cloud" ] || die "tarball is missing rainbow-cloud/bin/rainbow-cloud"
  if [ -f "$payload/SHA256SUMS" ]; then
    (cd "$STAGE" && sha256sum -c rainbow-cloud/SHA256SUMS >/dev/null) \
      || die "package SHA256SUMS verification failed"
  fi

  local release_dir="$PREFIX/releases/$version"
  [ ! -e "$release_dir" ] || die "version $version is already installed at $release_dir"

  # First bootstraps (idempotent; safe on upgrades).
  mkdir -p "$PREFIX/releases" "$DATA_HOME" "$DATA_HOME/backups"
  app_chown "$DATA_HOME" "$DATA_HOME/backups" 2>/dev/null || true
  install -d -m 755 "$(dirname "$ENV_FILE")"
  if [ ! -e "$ENV_FILE" ]; then
    # Comment-only placeholder: no secret ever ships in the package. The
    # operator/deploy step writes OPENROUTER_API_KEY into it (600).
    printf '%s\n' \
      '# Rainbow cloud secrets (C13). Mode 600, owned by the app user.' \
      '# The OpenRouter key goes here as OPENROUTER_API_KEY=...; nothing' \
      '# else belongs in this file. Never commit it; never put it in argv.' \
      > "$ENV_FILE"
    chmod 600 "$ENV_FILE"
    app_chown "$ENV_FILE" 2>/dev/null || true
    log "created placeholder $ENV_FILE (no secret inside); supply OPENROUTER_API_KEY"
  fi
  if [ ! -e "$DATA_HOME/config.toml" ]; then
    [ -f "$payload/config/config.cloud.toml" ] || die "tarball is missing config/config.cloud.toml"
    cp "$payload/config/config.cloud.toml" "$DATA_HOME/config.toml"
    chmod 644 "$DATA_HOME/config.toml"
    app_chown "$DATA_HOME/config.toml" 2>/dev/null || true
    log "installed config template as $DATA_HOME/config.toml"
  fi

  # DB backup with the OLD binary before anything changes (upgrade only).
  local prev
  prev=$(current_release)
  if [ -n "$prev" ] && [ -x "$prev/rainbow-cloud" ]; then
    local stamp dest
    stamp=$(date -u +%Y%m%d-%H%M%SZ)
    dest="$DATA_HOME/backups/pre-upgrade-$stamp.sqlite3"
    if as_app env RAINBOW_HOME="$DATA_HOME" "$prev/rainbow-cloud" backup "$dest" 2>/dev/null; then
      log "pre-upgrade DB backup: $dest"
    else
      log "WARNING: pre-upgrade DB backup failed; continuing (backups dir: $DATA_HOME/backups)"
    fi
  fi

  # Stage the immutable release dir, then flip atomically.
  mkdir -p "$release_dir"
  cp -a "$payload/bin/rainbow-cloud" "$release_dir/rainbow-cloud"
  chmod 755 "$release_dir/rainbow-cloud"
  cp -a "$payload/scripts" "$release_dir/scripts"
  cp -a "$payload/config" "$release_dir/config"
  cp -a "$payload/systemd" "$release_dir/systemd"
  cp -a "$payload/cloud-init" "$release_dir/cloud-init"
  # C15: the forced-command wrapper copy (present since C15 packages).
  [ ! -d "$payload/ssh" ] || cp -a "$payload/ssh" "$release_dir/ssh"
  [ ! -f "$payload/SHA256SUMS" ] || cp -a "$payload/SHA256SUMS" "$release_dir/SHA256SUMS"

  flip_current "$release_dir"
  log "current -> $release_dir"

  # systemd units from the release itself (single source of truth).
  if have_systemd; then
    install -m 644 "$release_dir/systemd/rainbow-cloud.service" \
                   "$release_dir/systemd/rainbow-cloud-backup.service" \
                   "$release_dir/systemd/rainbow-cloud-backup.timer" \
                   /etc/systemd/system/
    systemctl daemon-reload
    if [ -z "$prev" ]; then
      systemctl enable rainbow-cloud.service rainbow-cloud-backup.timer >/dev/null 2>&1 || true
      service_ctl start rainbow-cloud.service
    else
      service_ctl restart rainbow-cloud.service || true
    fi
    if ! wait_health; then
      log "upgrade failed health check"
      if [ -n "$prev" ]; then
        rollback_to "$prev" || die "rollback also failed; manual intervention needed"
        die "upgrade to $version rolled back to $(current_release)"
      fi
      service_ctl stop rainbow-cloud.service || true
      die "fresh install failed health check; service stopped, release kept for inspection"
    fi
  else
    log "no systemd (dev host?): units not installed, service not started"
  fi

  prune_old_releases
  log "installed rainbow-cloud $version ($(du -h "$release_dir/rainbow-cloud" | cut -f1) binary)"
}

# --- rollback ----------------------------------------------------------

rollback() { # $@: optional --restore-db <path>, then [N]
  local restore_db="" n=1
  while [ $# -gt 0 ]; do
    case "$1" in
      --restore-db)
        [ $# -ge 2 ] || die "--restore-db needs a backup path"
        restore_db="$2"; shift 2 ;;
      --) shift ;;
      *) n="$1"; shift ;;
    esac
  done
  case "$n" in ''|*[!0-9]*|0*) die "rollback count must be a positive integer" ;; esac

  local dir="$PREFIX/releases"
  [ -d "$dir" ] || die "no releases dir at $dir"
  local current older=() ver
  current=$(current_release)
  while IFS= read -r ver; do
    [ -n "$ver" ] || continue
    [ "$dir/$ver" = "$current" ] && continue
    older+=("$ver")
  done < <(find "$dir" -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort -Vr)
  [ "${#older[@]}" -ge "$n" ] || die "only ${#older[@]} release(s) older than current; cannot roll back $n"
  local target="$dir/${older[$((n - 1))]}"

  if [ -n "$restore_db" ]; then
    [ -f "$restore_db" ] || die "no such DB backup: $restore_db"
    service_ctl stop rainbow-cloud.service || true
    as_app env RAINBOW_HOME="$DATA_HOME" "$target/rainbow-cloud" restore "$restore_db" \
      || die "DB restore failed; current symlink untouched"
    log "restored DB from $restore_db"
  fi

  rollback_to "$target" || die "rollback failed"
  log "rolled back to $target"
}

# --- entry -------------------------------------------------------------

[ $# -ge 1 ] || { sed -n '2,30p' "$0"; exit 2; }
case "$1" in
  --rollback) shift; rollback "$@" ;;
  --*) die "unknown option: $1" ;;
  *) install_tarball "$1" ;;
esac