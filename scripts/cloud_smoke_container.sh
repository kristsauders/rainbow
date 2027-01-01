#!/usr/bin/env bash
# C13: run the packaged rainbow-cloud tarball in a clean environment and
# hit the public surface (/healthz, /feed, /about) plus the loopback
# admin port.
#
#   scripts/cloud_smoke_container.sh [tarball]
#
# Paths, in order of preference:
#   1. A clean container (podman/docker) when a runtime AND a local base
#      image are both available (RAINBOW_SMOKE_IMAGE, default
#      ubuntu:24.04; never pulled - no network fetches here). The app
#      then also runs as a non-root uid inside the container, proving the
#      package needs no root.
#   2. Otherwise a local temp-home fallback on the host (same checks with
#      curl, plus the RSS measurement for the unit's MemoryMax).
# Either way the tarball is extracted fresh, seeded with `init`, served
# from a temp RAINBOW_HOME, and every check must pass.
set -euo pipefail
cd "$(dirname "$0")/.."

# --- locate the tarball ---------------------------------------------------

TARBALL="${1:-}"
if [ -z "$TARBALL" ]; then
  TARBALL=$(ls -t rainbow-cloud-*-linux-*.tar.gz 2>/dev/null | head -1 || true)
fi
if [ -z "$TARBALL" ]; then
  echo "smoke: no tarball found; building one"
  bash scripts/cloud_package.sh
  TARBALL=$(ls -t rainbow-cloud-*-linux-*.tar.gz 2>/dev/null | head -1)
fi
[ -f "$TARBALL" ] || { echo "smoke: tarball not found: ${1:-}" >&2; exit 1; }
TARBALL=$(readlink -f "$TARBALL")
echo "smoke: tarball $TARBALL"

# --- container runtime detection (local images only, never pulled) -------

RUNTIME=""
for rt in podman docker; do
  if command -v "$rt" >/dev/null 2>&1 && "$rt" info >/dev/null 2>&1; then
    RUNTIME="$rt"
    break
  fi
done
IMAGE="${RAINBOW_SMOKE_IMAGE:-ubuntu:24.04}"
IMAGE_LOCAL=0
if [ -n "$RUNTIME" ]; then
  if [ "$RUNTIME" = podman ]; then
    "$RUNTIME" image exists "$IMAGE" 2>/dev/null && IMAGE_LOCAL=1
  else
    "$RUNTIME" image inspect "$IMAGE" >/dev/null 2>&1 && IMAGE_LOCAL=1
  fi
fi

# --- shared check script (runs inside the container or the temp home) ----

# The checks speak raw HTTP so they work without curl in a bare base
# image. $1 = main port, $2 = admin port.
read -r -d '' SMOKE_SCRIPT <<'EOS' || true
set -eu
PKG="$1"; MAIN="$2"; ADMIN="$3"
work=$(mktemp -d)
tar -xzf "$PKG" -C "$work"
BIN="$work/rainbow-cloud/bin/rainbow-cloud"
[ -x "$BIN" ] || { echo "FAIL: no binary in package"; exit 1; }

# Hardening lines the package must carry (C13 card).
unit="$work/rainbow-cloud/systemd/rainbow-cloud.service"
for needle in 'User=rainbow' 'NoNewPrivileges=true' 'ProtectSystem=strict' \
  'ProtectHome=true' 'PrivateTmp=true' 'PrivateDevices=true' \
  'ProtectKernelTunables=true' 'ProtectKernelModules=true' \
  'ProtectKernelLogs=true' 'RestrictAddressFamilies=' \
  'CapabilityBoundingSet=' 'MemoryMax=' 'TasksMax=' \
  'ReadWritePaths=/var/lib/rainbow' 'EnvironmentFile=/etc/rainbow/cloud.env'; do
  grep -qF "$needle" "$unit" || { echo "FAIL: unit missing $needle"; exit 1; }
done
# No secret material in the package (the template only references the
# env var name; a raw key value would look like this).
if grep -rniE 'sk-[A-Za-z0-9_-]{16,}|OPENROUTER_API_KEY *= *[A-Za-z0-9]' \
    "$work/rainbow-cloud" >/dev/null 2>&1; then
  echo "FAIL: package carries something that looks like a secret"
  exit 1
fi

export RAINBOW_HOME="$work/home"
mkdir -p "$RAINBOW_HOME"
cp "$work/rainbow-cloud/config/config.cloud.toml" "$RAINBOW_HOME/config.toml"
# Offline + collision-free smoke config: scheduler off, admin port moved.
sed -i 's/^enabled = "true"/enabled = "false"/' "$RAINBOW_HOME/config.toml"
sed -i "s/^admin_port = \"8183\"/admin_port = \"$ADMIN\"/" "$RAINBOW_HOME/config.toml"
"$BIN" init >/dev/null

"$BIN" serve "127.0.0.1:$MAIN" >"$work/serve.log" 2>&1 &
srv=$!
trap 'kill "$srv" 2>/dev/null || true' EXIT

http() { # $1 = path, $2 = port; prints the whole response (status, headers, body)
  local resp
  exec 3<>/dev/tcp/127.0.0.1/"$2"
  printf 'GET %s HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n' "$1" >&3
  # Read to EOF in one go: the server always answers Connection: close.
  # (head -1 would over-read the socket and eat the body.)
  resp=$(timeout 5 cat <&3)
  exec 3<&-
  printf '%s' "$resp"
}
check() { # $1 = name, $2 = want-status, $3 = port, $4 = path, $5 = body needle
  local out status
  out=$(http "$4" "$3") || { echo "FAIL: $1 (connection)"; exit 1; }
  status=${out%%$'\r'*}
  case "$status" in
    *" $2 "*) ;;
    *) echo "FAIL: $1 ($status, want $2)"; exit 1 ;;
  esac
  if [ -n "${5:-}" ] && ! printf '%s' "$out" | grep -qF "$5"; then
    echo "FAIL: $1 (body lacks '$5')"; exit 1
  fi
  echo "ok: $1"
}

for _ in $(seq 1 100); do
  http /healthz "$MAIN" >/dev/null 2>&1 && break
  sleep 0.1
done

check "healthz" 200 "$MAIN" /healthz '"ok":true'
check "feed" 200 "$MAIN" /feed 'class="card'
check "about" 200 "$MAIN" /about
check "admin stats" 200 "$ADMIN" /admin/stats
check "saved removed (404)" 404 "$MAIN" /saved

# A short request sweep so the RSS reading below is an under-load number.
for _ in $(seq 1 10); do
  http /feed "$MAIN" >/dev/null
  http /story/1 "$MAIN" >/dev/null
  http /about "$MAIN" >/dev/null
  http '/search?q=moon' "$MAIN" >/dev/null
done

rss=$(awk '/VmRSS/{print $2}' "/proc/$srv/status" 2>/dev/null || echo 0)
hwm=$(awk '/VmHWM/{print $2}' "/proc/$srv/status" 2>/dev/null || echo 0)
echo "ok: serve RSS ${rss} kB (peak ${hwm} kB) - MemoryMax headroom recorded"
kill "$srv" 2>/dev/null || true
wait "$srv" 2>/dev/null || true
trap - EXIT
rm -rf "$work"
echo "smoke: all checks passed ($SMOKE_WAY)"
EOS

# --- path 1: clean container ----------------------------------------------

if [ "$IMAGE_LOCAL" = 1 ]; then
  SMOKE_WAY="container: $IMAGE, uid 1000"
  echo "smoke: running in a clean container ($RUNTIME, $IMAGE, non-root uid)"
  "$RUNTIME" run --rm --user 1000:1000 \
    -v "$TARBALL:/smoke/pkg.tar.gz:ro" \
    -e SMOKE_WAY="$SMOKE_WAY" \
    "$IMAGE" bash -ec "${SMOKE_SCRIPT}" bash /smoke/pkg.tar.gz 18080 18183
  echo "smoke: container path done"
  exit 0
fi

# --- path 2: local temp-home fallback --------------------------------------

SMOKE_WAY="temp-home fallback (no local container image)"
echo "smoke: no container runtime+image available; using the temp-home fallback"
WORK=$(mktemp -d)
cleanup() {
  [ -n "${SRV:-}" ] && kill "$SRV" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

MAIN=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
ADMIN=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')

# Run the shared checks in a temp home on the host.
export SMOKE_WAY
bash -ec "${SMOKE_SCRIPT}" bash "$TARBALL" "$MAIN" "$ADMIN"
echo "smoke: temp-home fallback done"