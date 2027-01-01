#!/usr/bin/env bash
# C15 dry run: the host-side deploy/rollback proof, in a temp home, with
# no systemd, no network and no root. It drives the exact production
# chain minus the SSH hop:
#
#   cloud_package.sh (tarball) -> rainbow-deploy (forced-command wrapper,
#   incl. the SSH_ORIGINAL_COMMAND shape CI sends) -> cloud_deploy.sh
#   (driver) -> cloud-install.sh (C13 installer: checksum pin, staged
#   release dir, atomic symlink flip, rollback).
#
# Proven here: the wrapper's strict verb surface (bad verbs, arg counts,
# checksums, paths all refused with nothing installed), the stdin install
# CI uses, the atomic flip across versions, retention of the previous
# release, rollback (single and multi), the stats verb over a seeded DB,
# and the driver's own direct owner path. The container path needs a
# glibc-2.39-compatible image, which this host does not have (C13/C14
# precedent); the temp-home path is the proven one and is what
# check_packet.sh C15 runs.
#
# Usage: scripts/cloud_deploy_dryrun.sh
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

pass=0
fail=0
ok() { pass=$((pass + 1)); echo "dryrun: ok   - $1"; }
bad() { fail=$((fail + 1)); echo "dryrun: FAIL - $1"; }
check() { # name; command that must succeed
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi
}
rejects() { # name; command that must be refused
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then bad "$name (accepted; expected refusal)"; else ok "$name refused"; fi
}
current_ver() { basename "$(readlink -f "$RAINBOW_INSTALL_PREFIX/current")" 2>/dev/null || echo "?"; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# Everything lives under the temp home; nothing touches /opt, /etc or
# systemd. RAINBOW_DEPLOY_DIRECT stands in for the host's sudo (this dev
# user has no passwordless sudo); the sudoers template pins the real hop.
export RAINBOW_INSTALL_PREFIX="$TMP/opt/rainbow"
export RAINBOW_DATA_HOME="$TMP/var/lib/rainbow"
export RAINBOW_ENV_FILE="$TMP/etc/rainbow/cloud.env"
export RAINBOW_DEPLOY_INCOMING="$TMP/incoming"
export RAINBOW_DEPLOY_DIRECT=1
export RAINBOW_SKIP_SYSTEMD=1

# --- 1. the package -------------------------------------------------------

bash scripts/cloud_package.sh >/dev/null
TARBALL=$(find . -maxdepth 1 -name 'rainbow-cloud-*-linux-*.tar.gz' -print -quit)
[ -n "$TARBALL" ] || { echo "dryrun: no tarball produced"; exit 1; }
VERSION=$(basename "$TARBALL" | sed -nE 's/^rainbow-cloud-([0-9][^-]*)-linux-.*\.tar\.gz$/\1/p')
[ -n "$VERSION" ] || { echo "dryrun: cannot read a version from $TARBALL"; exit 1; }
TARBALL="$PWD/$TARBALL"
tar -xzf "$TARBALL" -C "$TMP"
ok "package built and extracted (version $VERSION)"

# --- 2. bootstrap: the C13 first-install path (what cloud-init runs) ----

check "bootstrap first install via the packaged cloud-install.sh" \
  bash "$TMP/rainbow-cloud/scripts/cloud-install.sh" "$TARBALL"
[ "$(current_ver)" = "$VERSION" ] && ok "current -> releases/$VERSION after bootstrap" \
  || bad "current -> releases/$VERSION after bootstrap"
[ -f "$RAINBOW_INSTALL_PREFIX/releases/$VERSION/ssh/rainbow-deploy" ] \
  && ok "release carries the forced-command wrapper (ssh/)" \
  || bad "release carries the forced-command wrapper (ssh/)"
[ -f "$RAINBOW_DATA_HOME/config.toml" ] && ok "config template installed" || bad "config template installed"
[ -f "$RAINBOW_ENV_FILE" ] && ok "secrets placeholder created (no secret inside)" || bad "secrets placeholder created"

# --- 3. the wrapper, as CI's forced command sees it ----------------------

install -m 755 deploy/cloud/ssh/rainbow-deploy "$TMP/bin-rainbow-deploy"
WRAP="$TMP/bin-rainbow-deploy"
BEFORE=$(find "$RAINBOW_INSTALL_PREFIX/releases" -mindepth 1 -maxdepth 1 -type d | wc -l)

rejects "unknown verb" "$WRAP" nope
rejects "install with one argument" "$WRAP" install "$VERSION"
rejects "install with a short (non-hex64) checksum" "$WRAP" install "$VERSION" deadbeef
rejects "install with a relative path" "$WRAP" install rel/tarball.tar.gz 0000000000000000000000000000000000000000000000000000000000000000
rejects "install with a traversal path" "$WRAP" install ../etc/passwd 0000000000000000000000000000000000000000000000000000000000000000
rejects "install of a nonexistent absolute path" "$WRAP" install "$TMP/nope.tar.gz" 0000000000000000000000000000000000000000000000000000000000000000
rejects "rollback with a non-numeric count" "$WRAP" rollback abc
rejects "rollback with a zero count" "$WRAP" rollback 0
rejects "rollback with extra arguments" "$WRAP" rollback 1 2
rejects "stats with extra arguments" "$WRAP" stats extra
rejects "forced-command string with an unknown verb" env SSH_ORIGINAL_COMMAND="rainbow-deploy nope" "$WRAP"
AFTER=$(find "$RAINBOW_INSTALL_PREFIX/releases" -mindepth 1 -maxdepth 1 -type d | wc -l)
[ "$BEFORE" = "$AFTER" ] && ok "every refusal left the release tree untouched" || bad "every refusal left the release tree untouched"

# --- 4. the stdin install CI sends (second version) ----------------------

cp "$TARBALL" "$TMP/rainbow-cloud-0.2.0-linux-x86_64.tar.gz"
SHA2=$(sha256sum "$TMP/rainbow-cloud-0.2.0-linux-x86_64.tar.gz" | awk '{print $1}')
check "stdin install of version 0.2.0 through the wrapper" \
  "$WRAP" install 0.2.0 "$SHA2" <"$TMP/rainbow-cloud-0.2.0-linux-x86_64.tar.gz"
[ "$(current_ver)" = "0.2.0" ] && ok "atomic flip: current -> 0.2.0" || bad "atomic flip: current -> 0.2.0"
[ -d "$RAINBOW_INSTALL_PREFIX/releases/$VERSION" ] && ok "previous release $VERSION kept for rollback" || bad "previous release $VERSION kept for rollback"
[ -z "$(ls -A "$RAINBOW_DEPLOY_INCOMING" 2>/dev/null)" ] && ok "staged tarball cleaned up after install" || bad "staged tarball cleaned up after install"

rejects "stdin install with a wrong checksum" \
  "$WRAP" install 0.3.0 0000000000000000000000000000000000000000000000000000000000000000 \
  <"$TMP/rainbow-cloud-0.2.0-linux-x86_64.tar.gz"
[ -z "$(ls -A "$RAINBOW_DEPLOY_INCOMING" 2>/dev/null)" ] && ok "wrong checksum staged nothing behind" || bad "wrong checksum staged nothing behind"

# --- 5. rollback (the wrapper path) --------------------------------------

check "rollback one release through the wrapper" "$WRAP" rollback
[ "$(current_ver)" = "$VERSION" ] && ok "rollback: current -> $VERSION" || bad "rollback: current -> $VERSION"

# --- 6. the stats verb over a seeded DB ----------------------------------

check "seed the fixture corpus (rainbow-cloud init)" \
  env RAINBOW_HOME="$RAINBOW_DATA_HOME" "$RAINBOW_INSTALL_PREFIX/releases/$VERSION/rainbow-cloud" init
STATS=$("$WRAP" stats 2>&1) || STATS=""
printf '%s\n' "$STATS" | grep -q "^version: $VERSION$" \
  && ok "stats verb prints the version line" || bad "stats verb prints the version line"
printf '%s\n' "$STATS" | grep -q "budget (summary)" \
  && ok "stats verb prints the budget block" || bad "stats verb prints the budget block"

# --- 7. the driver's direct owner path -----------------------------------

DRIVER="$RAINBOW_INSTALL_PREFIX/current/scripts/cloud_deploy.sh"
rejects "driver with no arguments" "$DRIVER"
cp "$TARBALL" "$TMP/rainbow-cloud-0.3.0-linux-x86_64.tar.gz"
SHA3=$(sha256sum "$TMP/rainbow-cloud-0.3.0-linux-x86_64.tar.gz" | awk '{print $1}')
check "driver install of 0.3.0 (path form)" "$DRIVER" install "$TMP/rainbow-cloud-0.3.0-linux-x86_64.tar.gz" "$SHA3"
[ "$(current_ver)" = "0.3.0" ] && ok "driver install: current -> 0.3.0" || bad "driver install: current -> 0.3.0"
rejects "driver install with a wrong checksum" "$DRIVER" install "$TMP/rainbow-cloud-0.3.0-linux-x86_64.tar.gz" 1111111111111111111111111111111111111111111111111111111111111111
check "driver --rollback 1" "$DRIVER" --rollback 1
[ "$(current_ver)" = "0.2.0" ] && ok "driver rollback: current -> 0.2.0" || bad "driver rollback: current -> 0.2.0"

# --- 8. the exact CI invocation shape (SSH_ORIGINAL_COMMAND) ------------

SSH_ORIGINAL_COMMAND="rainbow-deploy install 0.4.0 $SHA2" "$WRAP" \
  <"$TMP/rainbow-cloud-0.2.0-linux-x86_64.tar.gz" >/dev/null 2>&1 \
  && [ "$(current_ver)" = "0.4.0" ] \
  && ok "SSH_ORIGINAL_COMMAND install (the CI shape) deploys and flips" \
  || bad "SSH_ORIGINAL_COMMAND install (the CI shape) deploys and flips"
check "wrapper rollback 2 (multi-release flip)" "$WRAP" rollback 2
[ "$(current_ver)" = "0.2.0" ] && ok "rollback 2: current -> 0.2.0" || bad "rollback 2: current -> 0.2.0"

# --- verdict --------------------------------------------------------------

echo "dryrun: $pass passed, $fail failed"
[ "$fail" -eq 0 ] || exit 1
echo "dryrun: host-side deploy/rollback dry-run green"