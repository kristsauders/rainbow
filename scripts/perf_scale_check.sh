#!/bin/sh
# 5,000-story scale benchmark: in-process feed composition functions and
# real HTTP first-visit composition / page-1 / page-2 timings.
# Seeds a throwaway temp home (never commits fixtures or touches live data).
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
BIN="${RAINBOW_BIN:-./target/release/rainbow}"
[ -x "$BIN" ] || BIN=./target/debug/rainbow
N="${PERF_STORIES:-5000}"
HOME_DIR="${TMPDIR:-/tmp}/rainbow-perf-scale-$$"
PORT="${PERF_PORT:-8392}"
mkdir -p "$HOME_DIR"
cleanup() {
  # G13 drains on SIGTERM (up to ~1 s) and SQLite rewrites its WAL on the
  # way out, so removing the home immediately raced the still-shutting-down
  # server ("rm: cannot remove ...: Directory not empty"). Wait for the
  # process to exit, then force-kill as a backstop, then remove.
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
python3 - "$HOME_DIR/rainbow.sqlite3" "$N" <<'PY'
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); n = int(sys.argv[2]); now = int(time.time())
rows = []
for i in range(n):
    # Unique tokens avoid synthetic duplicate collapsing; 10% are same-event
    # pairs across different sources so dedupe/index work is exercised.
    if i % 10 == 0 and i + 1 < n:
        title = f"Shared{i}alpha Shared{i}beta Shared{i}gamma Shared{i}delta"
    else:
        title = f"Unique{i}alpha Unique{i}beta Unique{i}gamma Unique{i}delta"
    rows.append((
        f"https://fixture.rainbow.local/scale-{i}",
        title,
        f"Summary for scale story {i}.",
        ("A fictional perf-scale fixture body sentence with a number 42. " * 8),
        f"PerfScale Wire {i % 25}", ["world", "science", "ai-tech", "health"][i % 4],
        now - i * 30, 5, now))
db.executemany(
    "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created)"
    " VALUES(?,?,?,?,?,?,?,?,?)", rows)
db.commit()
print("seeded", db.execute("SELECT COUNT(*) FROM stories").fetchone()[0], "stories")
PY

RAINBOW_HOME="$HOME_DIR" RAINBOW_SCHEDULER_ENABLED=false setsid "$BIN" serve "127.0.0.1:$PORT" >/dev/null 2>&1 &
SRV_PID=$!
for _ in $(seq 1 100); do
  curl -sf "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && break
  sleep 0.1
done

echo "== HTTP (ms) =="
first_t=$(curl -s -o /dev/null -w '%{time_total}' "http://127.0.0.1:$PORT/feed")
awk -v t="$first_t" 'BEGIN { printf "first clean /feed composition: %.1f ms\n", t*1000 }'

echo "== in-process bench (with active visit) =="
RAINBOW_HOME="$HOME_DIR" "$BIN" bench "${PERF_ITERS:-10}"
# Steady-state read paths carry the ui.md §9 10 ms server-produced-feed
# budget (same bar perf_check.sh pins at 500 stories). The one-time first
# composition above is informational and deliberately not held to it.
BUDGET_MS="${PERF_BUDGET_MS:-10}"
for path in "/feed" "/feed?page=2" "/story/1" "/api/story/1"; do
  label=$(printf '%s' "$path")
  vals=$(for _ in 1 2 3 4 5; do curl -s -o /dev/null -w '%{time_total}\n' "http://127.0.0.1:$PORT$path"; done | sort -n)
  median=$(printf '%s\n' "$vals" | sed -n '3p')
  awk -v l="$label" -v m="$median" -v b="$BUDGET_MS" 'BEGIN { printf "%s median %.1f ms", l, m*1000;
    if (m*1000 > b) printf "  <-- BREACH of %s ms budget", b; print "" }'
done
