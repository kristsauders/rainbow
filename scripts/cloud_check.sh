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

# Build the cloud binary locked (no manifest drift), with the cloud
# feature: that is the only build the rainbow-cloud target means (C01).
step "cloud build" cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud

# ---- C01: the cloud binary's profile lock and the gated route surface ----

CLOUD_BIN=target/release/rainbow-cloud
C01_HOME=$(mktemp -d)
cleanup() {
  if [ -n "${srv:-}" ]; then kill "$srv" 2>/dev/null || true; fi
  rm -rf "$C01_HOME"
}
trap cleanup EXIT

# Refusal helper: the command must exit non-zero and name the problem.
expect_refusal() {
  local name="$1" needle="$2"; shift 2
  local out rc=0
  out="$("$@" 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "FAIL: $name (exit 0, expected refusal)"
    fail=1
  elif ! printf '%s' "$out" | grep -qF "$needle"; then
    echo "FAIL: $name (error does not name \"$needle\": $out)"
    fail=1
  else
    echo "cloud_check: $name"
  fi
}

# 1. A missing profile or a local one: refuse with a clear error.
printf '[ui]\ntheme = "auto"\n' > "$C01_HOME/config.toml"
expect_refusal "cloud refuses a config without profile" 'profile = "cloud"' \
  env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" validate
printf 'profile = "local"\n' > "$C01_HOME/config.toml"
expect_refusal "cloud refuses profile = local" 'profile = "cloud"' \
  env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" validate

# 2. The cloud posture: images on is a violation, named plainly.
printf 'profile = "cloud"\n[feature]\nimages = "on"\n' > "$C01_HOME/config.toml"
expect_refusal "cloud rejects feature.images on" 'feature.images' \
  env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" validate

# 3. A valid cloud config validates.
printf 'profile = "cloud"\n' > "$C01_HOME/config.toml"
step "cloud accepts profile = cloud" \
  env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" validate

# 4. Serve the public read surface: health and feed answer; every route
# C02 lists as removed 404s (the local handlers are compiled out).
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n' > "$C01_HOME/config.toml"
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" serve "127.0.0.1:$port" >"$C01_HOME/serve.log" 2>&1 &
srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$port/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: cloud serve did not start (see $C01_HOME/serve.log)"
  fail=1
fi
expect_status() {
  local name="$1" want="$2" method="$3" path="$4"
  local code
  code=$(curl -s -o /dev/null -w '%{http_code}' -X "$method" "http://127.0.0.1:$port$path")
  if [ "$code" != "$want" ]; then
    echo "FAIL: $name ($method $path -> $code, want $want)"
    fail=1
  else
    echo "cloud_check: $name"
  fi
}
expect_status "cloud /healthz" 200 GET /healthz
expect_status "cloud /feed" 200 GET /feed
expect_status "cloud /saved 404" 404 GET /saved
expect_status "cloud /sources 404" 404 GET /sources
expect_status "cloud /settings 404" 404 GET /settings
expect_status "cloud /preferences 404" 404 GET /preferences
expect_status "cloud /pair 404" 404 GET /pair
expect_status "cloud /what-changed 404" 404 GET /what-changed
expect_status "cloud /stats 404" 404 GET /stats
expect_status "cloud /media/1 404" 404 GET /media/1
expect_status "cloud POST /api/save 404" 404 POST /api/save
kill "$srv" 2>/dev/null || true
wait "$srv" 2>/dev/null || true

# Placeholder checks land with C02 (route matrix), C06 (gist pipeline),
# C08 (sealed cache), C09 (headers), C10 (admin), C11 (logs). Keep this
# list in sync with docs/build/cloud-work.md.

exit "$fail"