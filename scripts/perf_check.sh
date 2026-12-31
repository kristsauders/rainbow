#!/bin/sh
# T37: measure the ui.md §9 server-side budgets against a 500-story fixture.
# Seeds a temp home, inserts 500 synthetic stories, serves, and times
# /feed, /story/{id} and /api/story/{id} over real HTTP. Prints medians
# and flags any breach of the 10 ms server-produced-feed budget.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
BIN="${RAINBOW_BIN:-./target/release/rainbow}"
[ -x "$BIN" ] || BIN=./target/debug/rainbow
HOME_DIR="${TMPDIR:-/tmp}/rainbow-perf-$$"
PORT="${PERF_PORT:-8391}"
mkdir -p "$HOME_DIR"
cleanup() {
  # Wait for the G13 drain to finish before removing the home, or the
  # shutting-down server rewrites its WAL mid-rm (see perf_scale_check.sh).
  if [ -n "${SRV_PID:-}" ]; then
    kill "$SRV_PID" 2>/dev/null || true
    i=0
    while kill -0 "$SRV_PID" 2>/dev/null && [ "$i" -lt 40 ]; do
      sleep 0.1
      i=$((i + 1))
    done
    kill -9 "$SRV_PID" 2>/dev/null || true
  fi
  rm -rf "$HOME_DIR"
}
trap cleanup EXIT INT TERM

RAINBOW_HOME="$HOME_DIR" "$BIN" init >/dev/null
RAINBOW_HOME="$HOME_DIR" "$BIN" seed >/dev/null
python3 - "$HOME_DIR/rainbow.sqlite3" <<'PY'
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time())
for i in range(1, 501):
    db.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created)"
        " VALUES(?,?,?,?,?,?,?,?,?)",
        (f"https://fixture.rainbow.local/perf-{i}",
         f"Perf fixture story number {i} about topic {i % 8}",
         f"Summary for perf story {i}.",
         ("A fictional perf fixture body. " * 8),
         "Perf Fixture (synthetic)", "world", now - i * 60, 3, now))
db.commit()
print("seeded", db.execute("SELECT COUNT(*) FROM stories").fetchone()[0], "stories")
PY

RAINBOW_HOME="$HOME_DIR" setsid "$BIN" serve "127.0.0.1:$PORT" >/dev/null 2>&1 &
SRV_PID=$!
for _ in $(seq 1 50); do
  curl -sf "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && break
  sleep 0.1
done

time_url() {
  path=$1; label=$2; budget_ms=${3:-}
  printf '%s ' "$label"
  for _ in 1 2 3 4 5; do
    curl -s -o /dev/null -w '%{time_total}\n' "http://127.0.0.1:$PORT$path"
  done | sort -n | awk -v b="${budget_ms:-}" 'NR==3 { printf "median %.1f ms", $1*1000;
    if (b != "" && $1*1000 > b) printf "  <-- BREACH of %s ms budget", b; print "" }'
}

time_url "/feed" "feed" 10
time_url "/story/1" "story/1" 10
time_url "/api/story/1" "api/story/1" 10
