#!/usr/bin/env bash
# C13: build the rainbow-cloud release artifact - one tarball with the
# binary, the config template, the hardened systemd unit, the backup
# timer, the install/upgrade script and the cloud-init template - and
# verify it from a clean extraction. No secret is ever staged: the config
# template is the tracked secret-free one, the secrets file is created
# (comment-only) by the installer on the target host.
#
# Usage: scripts/cloud_package.sh
# Output: rainbow-cloud-<version>-linux-<arch>.tar.gz (gitignored)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

VERSION=$(python3 - <<'PY'
import json, subprocess
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"],
    capture_output=True, text=True, check=True).stdout)
print(next(p["version"] for p in meta["packages"] if p["name"] == "rainbow-cli"))
PY
)
ARCH=$(uname -m)
TARBALL="rainbow-cloud-${VERSION}-linux-${ARCH}.tar.gz"

echo "cloud_package: building rainbow-cloud ${VERSION} (release, locked, cloud feature)"
cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud
BIN=target/release/rainbow-cloud
[ -x "$BIN" ] || { echo "cloud_package: no binary at $BIN" >&2; exit 1; }

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
PKG="$STAGE/rainbow-cloud"
mkdir -p "$PKG/bin" "$PKG/config" "$PKG/systemd" "$PKG/scripts" "$PKG/cloud-init" "$PKG/ssh"

install -m 755 "$BIN" "$PKG/bin/rainbow-cloud"
install -m 644 data/config.cloud.toml "$PKG/config/config.cloud.toml"
install -m 644 deploy/cloud/rainbow-cloud.service \
                deploy/cloud/rainbow-cloud-backup.service \
                deploy/cloud/rainbow-cloud-backup.timer "$PKG/systemd/"
install -m 755 deploy/cloud/cloud-install.sh \
               deploy/cloud/cloud-backup.sh \
               deploy/cloud/cloud-backup-offsite.sh \
               scripts/cloud_deploy.sh "$PKG/scripts/"
install -m 644 deploy/cloud/user-data.yaml "$PKG/cloud-init/user-data.yaml"
# C15: the forced-command wrapper travels with the release so a host can
# refresh /usr/local/bin/rainbow-deploy from its own releases.
install -m 755 deploy/cloud/ssh/rainbow-deploy "$PKG/ssh/rainbow-deploy"

# Checksums of everything staged, relative to the extraction root.
(
  cd "$STAGE"
  find rainbow-cloud -type f ! -name SHA256SUMS -print0 \
    | sort -z | xargs -0 sha256sum > rainbow-cloud/SHA256SUMS
)

tar -czf "$TARBALL" -C "$STAGE" rainbow-cloud
rm -rf "$STAGE"
STAGE=""

# --- verify from a clean extraction -------------------------------------

VERIFY=$(mktemp -d)
SANDBOX=""
cleanup() { rm -rf "$VERIFY" ${SANDBOX:+"$SANDBOX"}; }
trap cleanup EXIT
tar -xzf "$TARBALL" -C "$VERIFY"
(cd "$VERIFY" && sha256sum -c rainbow-cloud/SHA256SUMS >/dev/null) \
  || { echo "cloud_package: FAIL checksum verification" >&2; exit 1; }

# The packaged binary must run the packaged template under the cloud
# profile (this is the exact validate the service runs at startup).
mkdir -p "$VERIFY/fresh-home"
cp "$VERIFY/rainbow-cloud/config/config.cloud.toml" "$VERIFY/fresh-home/config.toml"
RAINBOW_HOME="$VERIFY/fresh-home" "$VERIFY/rainbow-cloud/bin/rainbow-cloud" validate \
  || { echo "cloud_package: FAIL packaged binary validate" >&2; exit 1; }

# Hardened unit lint, when systemd-analyze is available (the C13 card).
# The release paths (/opt/rainbow/...) do not exist on a build host, and
# verify checks ExecStart targets, so the unit text is remapped into a
# staging sandbox that carries the packaged binary and scripts; on the
# target host the runbook's plain `systemd-analyze verify` runs against
# the installed paths.
if command -v systemd-analyze >/dev/null 2>&1; then
  echo "cloud_package: systemd-analyze verify (unit files, release paths remapped to a sandbox)"
  SANDBOX=$(mktemp -d)
  mkdir -p "$SANDBOX/opt/rainbow/current/scripts"
  cp "$VERIFY/rainbow-cloud/bin/rainbow-cloud" "$SANDBOX/opt/rainbow/current/rainbow-cloud"
  cp "$VERIFY/rainbow-cloud/scripts/cloud-backup.sh" "$SANDBOX/opt/rainbow/current/scripts/"
  for unit in deploy/cloud/rainbow-cloud.service \
              deploy/cloud/rainbow-cloud-backup.service \
              deploy/cloud/rainbow-cloud-backup.timer; do
    remapped="$SANDBOX/$(basename "$unit")"
    sed "s|/opt/rainbow/current|$SANDBOX/opt/rainbow/current|g" "$unit" > "$remapped"
    if ! systemd-analyze verify "$remapped" 2>&1; then
      echo "cloud_package: FAIL systemd-analyze verify $unit" >&2
      exit 1
    fi
  done
else
  echo "cloud_package: systemd-analyze not available; unit lint skipped"
fi

# Permissions + size record (C13 acceptance evidence).
echo "cloud_package: permissions"
ls -l "$VERIFY/rainbow-cloud/bin/rainbow-cloud" "$VERIFY/rainbow-cloud/scripts/"*.sh
BIN_SIZE=$(stat -c %s "$VERIFY/rainbow-cloud/bin/rainbow-cloud")
TAR_SIZE=$(stat -c %s "$TARBALL")
echo "cloud_package: ok"
echo "  tarball:   $TARBALL ($TAR_SIZE bytes)"
echo "  binary:    $BIN_SIZE bytes (stripped release build; cloud-plan budget <= 4.5 MB)"
echo "  version:   $VERSION"