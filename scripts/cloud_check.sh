#!/usr/bin/env bash
# Cloud build E2E checks. Grows with each cloud task (see
# docs/build/cloud-work.md). Until the cloud binary target exists (C01),
# this skips cleanly with exit 0. Once C01+ lands, skips are failures and
# every check must run.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! grep -q 'name = "rainbow-cloud"' crates/rainbow-cli/Cargo.toml 2>/dev/null; then
  echo "cloud_check: skip (no rainbow-cloud target yet; C01 not landed)"
  exit 0
fi

fail=0
step() {
  local name="$1"; shift
  echo "cloud_check: $name"
  if ! "$@"; then
    echo "FAIL: $name"
    fail=1
  fi
}

# Build the cloud binary locked (no manifest drift).
step "cloud build" cargo build --release --locked -p rainbow-cli --bin rainbow-cloud

# Placeholder checks land with C02 (route matrix), C06 (gist pipeline),
# C08 (sealed cache), C09 (headers), C10 (admin), C11 (logs). Keep this
# list in sync with docs/build/cloud-work.md.

exit "$fail"