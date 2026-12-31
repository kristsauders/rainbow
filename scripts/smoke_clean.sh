#!/bin/sh
# X04 clean-machine smoke: build one artifact, then from a fresh temp
# home follow the README flow end to end. No llama-swap, browser or
# pre-existing voice is assumed. Usage: scripts/smoke_clean.sh [port]
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
PORT="${1:-8282}"
BIN="${BIN:-./target/release/rainbow}"
cargo build --release -p rainbow-cli >/dev/null
HOME_DIR="$(mktemp -d)"
trap 'kill "${PID:-}" 2>/dev/null || true; rm -rf "$HOME_DIR"' EXIT
export RAINBOW_HOME="$HOME_DIR"

"$BIN" init
# Repeat init must not overwrite a user setting.
printf '\n# user marker\n[ingest]\nmax_per_feed = "42"\n' >> "$RAINBOW_HOME/config.toml"
"$BIN" init
grep -q 'user marker' "$RAINBOW_HOME/config.toml" || { echo "FAIL: init overwrote config"; exit 1; }
"$BIN" sources install >/dev/null
"$BIN" doctor | grep -q 'stories=' || { echo "FAIL: doctor"; exit 1; }
"$BIN" validate >/dev/null

"$BIN" serve "127.0.0.1:$PORT" >/dev/null 2>&1 &
PID=$!
sleep 1
code=$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/")
[ "$code" = 200 ] || { echo "FAIL: home $code"; exit 1; }
curl -s "http://127.0.0.1:$PORT/feed" | grep -q 'class="card' || { echo "FAIL: first stories"; exit 1; }

# Rate limits: the expensive endpoints refuse past their 60 s window (ask
# 20/min, research 20/min, discover 6/min). A fresh serve process means
# fresh windows. The first request must pass (the gate must not overfire)
# and request limit+1 must get 429. ask/research use fast paths on a fresh
# home: extractive ask over the fixture corpus, research with story_id 0
# (refused 404 after the gate), discover against a loopback URL the SSRF
# guard rejects without any network.
post() { curl -s -o /dev/null -w '%{http_code}' -X POST -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:$PORT$1"; }
first=$(post /api/ask '{"question":"rate smoke"}')
[ "$first" = 200 ] || { echo "FAIL: ask first $first"; exit 1; }
i=2
while [ "$i" -le 21 ]; do post /api/ask '{"question":"rate smoke"}' >/dev/null; i=$((i + 1)); done
code=$(post /api/ask '{"question":"rate smoke"}')
[ "$code" = 429 ] || { echo "FAIL: ask rate limit $code"; exit 1; }
first=$(post /api/research '{"story_id":0}')
[ "$first" != 429 ] || { echo "FAIL: research gated too early"; exit 1; }
i=2
while [ "$i" -le 21 ]; do post /api/research '{"story_id":0}' >/dev/null; i=$((i + 1)); done
code=$(post /api/research '{"story_id":0}')
[ "$code" = 429 ] || { echo "FAIL: research rate limit $code"; exit 1; }
first=$(post /api/sources/discover '{"url":"http://127.0.0.1:1/"}')
[ "$first" != 429 ] || { echo "FAIL: discover gated too early"; exit 1; }
i=2
while [ "$i" -le 7 ]; do post /api/sources/discover '{"url":"http://127.0.0.1:1/"}' >/dev/null; i=$((i + 1)); done
code=$(post /api/sources/discover '{"url":"http://127.0.0.1:1/"}')
[ "$code" = 429 ] || { echo "FAIL: discover rate limit $code"; exit 1; }

kill "$PID"; wait "$PID" 2>/dev/null || true; PID=
# Portable: back up, move to a second home, restore, re-serve.
"$BIN" backup "$HOME_DIR/backup.sqlite3" >/dev/null
mkdir -p "$HOME_DIR/moved"
RAINBOW_HOME="$HOME_DIR/moved" "$BIN" restore "$HOME_DIR/backup.sqlite3" >/dev/null
RAINBOW_HOME="$HOME_DIR/moved" "$BIN" doctor | grep -q 'stories=' || { echo "FAIL: moved doctor"; exit 1; }
echo "smoke_clean ok: init x2, sources, doctor, serve 200, backup/restore to $HOME_DIR/moved"
