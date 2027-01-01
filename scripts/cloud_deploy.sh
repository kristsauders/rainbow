#!/usr/bin/env bash
# cloud_deploy.sh - host-side deploy driver for rainbow-cloud (C15).
# The forced-command wrapper (deploy/cloud/ssh/rainbow-deploy) validates
# the SSH input and reaches this script through sudo; the owner can also
# run it directly as root. It is the single host-side entry point for the
# CD pipeline, and it delegates the mechanics to the C13 installer
# (cloud-install.sh): checksum pin, staging into /opt/rainbow/releases/
# <version>, pre-upgrade DB backup with the OLD binary, atomic `current`
# symlink flip, unit refresh + restart, /healthz wait and automatic
# rollback on failure. This driver adds the strict verb surface, the
# tarball-name/version check, an explicit checksum verification of its
# own, and a post-install check that `current` really moved.
#
# Usage:
#   cloud_deploy.sh install <tarball> <sha256>   deploy that exact tarball
#   cloud_deploy.sh --rollback [N]               flip back N releases (default 1)
#   cloud_deploy.sh stats                        print `rainbow-cloud admin stats`
#
# A DB snapshot restore is deliberately NOT part of this surface: the
# installer keeps the pre-upgrade backup and restores it only with
# `cloud-install.sh --rollback --restore-db <file>` when a migration
# requires it (cloud-plan.md §8).
#
# Development hosts exercise the file operations only:
# RAINBOW_SKIP_SYSTEMD=1 (plus RAINBOW_INSTALL_PREFIX / RAINBOW_DATA_HOME /
# RAINBOW_ENV_FILE / RAINBOW_DEPLOY_INSTALLER overrides) skips the systemd
# and health steps with a notice, never faked. See
# scripts/cloud_deploy_dryrun.sh for the full local proof.
set -euo pipefail

PREFIX="${RAINBOW_INSTALL_PREFIX:-/opt/rainbow}"
DATA_HOME="${RAINBOW_DATA_HOME:-/var/lib/rainbow}"
APP_USER="${RAINBOW_APP_USER:-rainbow}"
INSTALLER="${RAINBOW_DEPLOY_INSTALLER:-$PREFIX/current/scripts/cloud-install.sh}"

log() { printf 'cloud-deploy: %s\n' "$*"; }
die() { printf 'cloud-deploy: %s\n' "$*" >&2; exit 1; }
usage() { sed -n '2,28p' "$0"; exit 2; }

sha_is_hex64() {
  case "$1" in
    *[!0-9a-fA-F]*) return 1 ;;
  esac
  [ "${#1}" -eq 64 ]
}

cmd_install() {
  [ $# -eq 2 ] || usage
  local tarball="$1" want="$2"
  sha_is_hex64 "$want" || die "not a 64-char SHA-256 hex digest"
  [ -f "$tarball" ] && [ -r "$tarball" ] || die "no such readable tarball: $tarball"

  local base version actual
  base=$(basename "$tarball")
  version=$(printf '%s\n' "$base" \
    | sed -nE 's/^rainbow-cloud-([0-9][^-]*)-linux-[^/]*\.tar\.gz$/\1/p')
  [ -n "$version" ] \
    || die "cannot read a version from '$base' (expected rainbow-cloud-<version>-linux-<arch>.tar.gz)"

  # Verify before anything is installed: the driver's own check, then the
  # installer re-verifies (EXPECTED_SHA256 plus the package SHA256SUMS).
  actual=$(sha256sum "$tarball" | awk '{print $1}')
  [ "$actual" = "$(printf '%s' "$want" | tr 'A-F' 'a-f')" ] \
    || die "tarball SHA-256 mismatch (got $actual); nothing installed"
  log "tarball verified: $base ($actual)"

  [ -f "$INSTALLER" ] || die "no installer at $INSTALLER (RAINBOW_DEPLOY_INSTALLER override)"
  EXPECTED_SHA256="$want" bash "$INSTALLER" "$tarball" \
    || die "installer failed; on a health-check failure it has already rolled back"

  # Post-install check: the atomic flip really moved `current`.
  local now
  now=$(basename "$(readlink -f "$PREFIX/current")" 2>/dev/null || true)
  [ "$now" = "$version" ] \
    || die "post-install check failed: current is '$now', expected '$version'"
  log "deployed rainbow-cloud $version; current -> $PREFIX/current"
}

cmd_rollback() {
  local n="${1:-1}"
  [ $# -le 1 ] || usage
  case "$n" in
    *[!0-9]* | 0* | "") die "rollback count must be a positive integer" ;;
  esac
  [ -f "$INSTALLER" ] || die "no installer at $INSTALLER (RAINBOW_DEPLOY_INSTALLER override)"
  log "rolling back $n release(s)"
  bash "$INSTALLER" --rollback "$n"
  log "rollback done; current -> $(readlink -f "$PREFIX/current" 2>/dev/null || echo '?')"
}

cmd_stats() {
  [ $# -eq 0 ] || usage
  local bin="$PREFIX/current/rainbow-cloud"
  [ -x "$bin" ] || die "no binary at $bin"
  # Aggregate ops numbers only (C10): no IP, no reader data, no secrets.
  # As root, run as the unprivileged app user so no root-owned WAL/SHM
  # files can land in the data dir; dev hosts run it directly.
  if [ "$(id -u)" -eq 0 ] && id "$APP_USER" >/dev/null 2>&1; then
    exec runuser -u "$APP_USER" -- env RAINBOW_HOME="$DATA_HOME" "$bin" admin stats
  fi
  exec env RAINBOW_HOME="$DATA_HOME" "$bin" admin stats
}

case "${1:-}" in
  install) shift; cmd_install "$@" ;;
  --rollback | rollback) shift; cmd_rollback "$@" ;;
  stats) shift; cmd_stats "$@" ;;
  *) usage ;;
esac