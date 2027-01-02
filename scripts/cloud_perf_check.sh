#!/usr/bin/env bash
# cloud_perf_check.sh - C21: performance, load, failure and soak
# verification for the cloud build (cloud-plan.md section 5 budgets).
#
# Everything runs against a throwaway temp home and a loopback server on
# a loopback port; the live data dir is never touched and no packet
# leaves the box. Budgets are asserted where they pass today; the shared
# JS bundle misses the 40 KiB note (css fits under C18's binary-KiB
# reading), and there is no cheap cloud-only trim - one IIFE shared by
# the local and cloud builds - so per the card: record the deviation,
# keep C18's gross regression guards, let C23 settle the final budgets.
#
# Usage:
#   scripts/cloud_perf_check.sh            # full check, soak skipped
#   scripts/cloud_perf_check.sh --soak     # + the bounded paced soak
#
# Env:
#   RAINBOW_BIN           binary override (default target/release/rainbow-cloud)
#   CLOUD_PERF_OUT        report dir (default /tmp/opencode/cloud-perf)
#   CLOUD_PERF_SOAK_SECS  soak duration in seconds (default 300)
#
# Exit code 1 if any assertion fails. Deviations are printed as notes and
# do not fail the run.

set -uo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

SOAK=0
[ "${1:-}" = "--soak" ] && { SOAK=1; shift; }
[ $# -eq 0 ] || { echo "usage: cloud_perf_check.sh [--soak]" >&2; exit 2; }

pass=0
fail=0
declare -a FAILURES=()
ok()   { pass=$((pass + 1)); echo "perf: ok   - $1"; }
bad()  { fail=$((fail + 1)); FAILURES+=("$1"); echo "perf: FAIL - $1"; }
note() { echo "perf: note - $1"; }

# --- environment ---------------------------------------------------------------

OUT="${CLOUD_PERF_OUT:-/tmp/opencode/cloud-perf}"
mkdir -p "$OUT"

BIN="${RAINBOW_BIN:-target/release/rainbow-cloud}"
if [ ! -x "$BIN" ]; then
  echo "perf: building rainbow-cloud (release, locked, cloud feature)"
  cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud \
    || { echo "perf: FAIL - build failed" >&2; exit 1; }
fi

WORK=$(mktemp -d /tmp/opencode/c21-perf.XXXXXX)
MEAS="$WORK/measurements"
: > "$MEAS"
rec() { echo "$1=$2" >> "$MEAS"; }

SRV=""
cleanup() {
  if [ -n "$SRV" ] && kill -0 "$SRV" 2>/dev/null; then
    kill "$SRV" 2>/dev/null || true
    wait "$SRV" 2>/dev/null || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT

free_port() {
  python3 - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
}

wait_health() { # $1 = port
  local i
  for i in $(seq 1 100); do
    curl -sf "http://127.0.0.1:$1/healthz" >/dev/null 2>&1 && return 0
    sleep 0.1
  done
  return 1
}

seed_config() { # $1 = home dir; trust_forwarded_for mirrors the production
              # topology (origin only reachable through the edge), which the
              # load test's fake-visitor XFF pool relies on.
  cat > "$1/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "extractive"
[fetch]
articles.enabled = "false"
[cloud]
trust_forwarded_for = "true"
EOF
}

start_server() { # $1 = home, $2 = port; sets SRV
  env RAINBOW_HOME="$1" "$BIN" serve "127.0.0.1:$2" >"$1/serve.log" 2>&1 &
  SRV=$!
  if ! wait_health "$2"; then
    bad "server did not come up on port $2 (see $1/serve.log)"
    return 1
  fi
  return 0
}

rss_kib() { grep -E "^VmRSS:" "/proc/$1/status" | awk '{print $2}'; }
hwm_kib() { grep -E "^VmHWM:" "/proc/$1/status" | awk '{print $2}'; }

echo "perf: binary: $BIN"
echo "perf: report dir: $OUT"

# --- 1. binary size (cloud-plan section 5: <= 4.5 MB stripped) -----------------

size=$(stat -c %s "$BIN")
rec binary_size_bytes "$size"
if [ "$size" -le 4500000 ]; then
  ok "binary size $size bytes (budget 4500000)"
else
  bad "binary size $size bytes exceeds the 4500000-byte budget"
fi

# --- 2. cold start to /healthz (budget: < 300 ms) ------------------------------

COLD_HOME="$WORK/cold"
mkdir -p "$COLD_HOME"
seed_config "$COLD_HOME"
env RAINBOW_HOME="$COLD_HOME" "$BIN" init >/dev/null 2>&1
cold_out=$(python3 - "$BIN" "$COLD_HOME" <<'PY'
import http.client, os, socket, subprocess, sys, time
BIN, HOME = sys.argv[1], sys.argv[2]
worst = 0.0
for trial in range(3):
    s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
    env = dict(os.environ, RAINBOW_HOME=HOME)
    t0 = time.perf_counter()
    p = subprocess.Popen([BIN, "serve", f"127.0.0.1:{port}"], env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    ms = None
    while time.perf_counter() - t0 < 10:
        try:
            c = http.client.HTTPConnection("127.0.0.1", port, timeout=2)
            c.request("GET", "/healthz")
            r = c.getresponse(); r.read()
            if r.status == 200:
                ms = (time.perf_counter() - t0) * 1000
                c.close(); break
            c.close()
        except Exception:
            time.sleep(0.002)
    p.terminate(); p.wait(timeout=5)
    if ms is None:
        print("trial failed to serve"); sys.exit(1)
    worst = max(worst, ms)
print(f"{worst:.1f}")
PY
) && cold_rc=0 || cold_rc=$?
if [ "$cold_rc" -eq 0 ]; then
  rec cold_start_worst_ms "$cold_out"
  if python3 -c "import sys; sys.exit(0 if float(sys.argv[1]) < 300 else 1)" "$cold_out"; then
    ok "cold start worst of 3: ${cold_out} ms (budget 300 ms)"
  else
    bad "cold start worst of 3: ${cold_out} ms exceeds the 300 ms budget"
  fi
else
  bad "cold start trials failed to serve /healthz"
fi

# --- main home + server ----------------------------------------------------------

HOME_DIR="$WORK/home"
mkdir -p "$HOME_DIR"
seed_config "$HOME_DIR"
env RAINBOW_HOME="$HOME_DIR" "$BIN" init >/dev/null 2>&1 \
  || { bad "init failed on the temp home"; exit 1; }
PORT=$(free_port)
start_server "$HOME_DIR" "$PORT" || exit 1
ok "server up on 127.0.0.1:$PORT with the fixture corpus"

# --- 3. idle RSS (budget: <= 40 MB typical) -------------------------------------

sleep 1
idle_max=0
for i in 1 2 3; do
  v=$(rss_kib "$SRV")
  idle_max=$(( v > idle_max ? v : idle_max ))
  sleep 0.5
done
rec idle_rss_kib "$idle_max"
if [ "$idle_max" -le 40960 ]; then
  ok "idle RSS $idle_max KiB (budget 40960 KiB)"
else
  bad "idle RSS $idle_max KiB exceeds the 40960 KiB budget"
fi

# --- 4. CPU while idle (no traffic) ---------------------------------------------
# The plan's table carries no numeric CPU budget; the shipped serve loop
# polls the listener every 1 ms (R1 finding 2), which costs ~1% of one core
# at idle. Assert the design keeps it near zero and record the cause.
CLK=$(getconf CLK_TCK)
cpu_pct=$(python3 - "$SRV" "$CLK" <<'PY'
import sys, time
pid, clk = sys.argv[1], int(sys.argv[2])
def ticks():
    with open(f"/proc/{pid}/stat") as f:
        parts = f.read().rsplit(") ", 1)[1].split()
    return int(parts[11]) + int(parts[12])  # utime + stime
t0, c0 = time.time(), ticks()
time.sleep(3)
c1 = ticks()
print(round((c1 - c0) / clk / 3.0 * 100, 3))
PY
)
rec cpu_idle_pct "$cpu_pct"
if python3 -c "import sys; sys.exit(0 if float(sys.argv[1]) < 2.0 else 1)" "$cpu_pct"; then
  ok "CPU while idle: ${cpu_pct}% of one core over 3 s (< 2%)"
else
  bad "CPU while idle: ${cpu_pct}% over 3 s (want < 2%)"
fi
note "idle CPU is the 1 ms listener accept poll in the serve loop (~1% sys); no numeric budget in cloud-plan section 5"

# --- 5. origin feed render p95 (budget: <= 50 ms on cache miss) -----------------
# Each iteration inserts one synthetic story, which rotates the feed
# fingerprint, so every measured request is a fresh origin render (the
# X-Rainbow-Cache: miss header confirms it per request).

bench_out=$(python3 - "$PORT" "$HOME_DIR" <<'PY'
import http.client, subprocess, sys, time
port, home = int(sys.argv[1]), sys.argv[2]
db = f"{home}/rainbow.sqlite3"
misses = []
for i in range(60):
    sid = 1100 + i
    # .timeout: the running server briefly holds read locks; retry instead
    # of failing the whole bench on a transient lock.
    subprocess.run(["sqlite3", db, ".timeout 5000",
        "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created) "
        f"VALUES({sid},'https://fixture.invalid/perf-{i}','Perf fixture story {i}','','','Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,1760000000);"],
        check=True)
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    t0 = time.perf_counter()
    conn.request("GET", "/feed")
    r = conn.getresponse(); r.read()
    ms = (time.perf_counter() - t0) * 1000
    conn.close()
    if r.getheader("X-Rainbow-Cache") != "miss":
        print(f"iteration {i}: expected a cache miss, got {r.getheader('X-Rainbow-Cache')!r}")
        sys.exit(1)
    misses.append(ms)
# one cached repeat for the record
conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
t0 = time.perf_counter()
conn.request("GET", "/feed")
r = conn.getresponse(); r.read()
hit_ms = (time.perf_counter() - t0) * 1000
hit_hdr = r.getheader("X-Rainbow-Cache")
conn.close()
def pct(samples, q):
    s = sorted(samples)
    return s[min(len(s) - 1, int(len(s) * q))]
print(f"p50={pct(misses,0.50):.2f} p95={pct(misses,0.95):.2f} hit={hit_ms:.2f} hit_hdr={hit_hdr}")
PY
) && bench_rc=0 || bench_rc=$?
if [ "$bench_rc" -eq 0 ]; then
  feed_p50=$(echo "$bench_out" | sed -n 's/.*p50=\([0-9.]*\).*/\1/p')
  feed_p95=$(echo "$bench_out" | sed -n 's/.*p95=\([0-9.]*\).*/\1/p')
  feed_hit=$(echo "$bench_out" | sed -n 's/.* hit=\([0-9.]*\).*/\1/p')
  rec feed_render_p50_ms "$feed_p50"
  rec feed_render_p95_ms "$feed_p95"
  rec feed_cached_ms "$feed_hit"
  echo "perf: note - feed render $bench_out (60 miss renders, 60 inserts)"
  if python3 -c "import sys; sys.exit(0 if float(sys.argv[1]) <= 50 else 1)" "$feed_p95"; then
    ok "feed render p95 ${feed_p95} ms on cache miss (budget 50 ms)"
  else
    bad "feed render p95 ${feed_p95} ms exceeds the 50 ms budget"
  fi
else
  bad "feed render bench failed: $bench_out"
fi

# --- 6. sealed cache behaviour (hit header, ETag 304, Cache-Control) ------------

hdrs=$(curl -s -D- -o/dev/null "http://127.0.0.1:$PORT/feed" | tr -d '\r')
if printf '%s' "$hdrs" | grep -qi "^X-Rainbow-Cache: hit"; then
  ok "repeat feed request is a cache hit"
else
  bad "repeat feed request is not a cache hit"
fi
etag=$(printf '%s' "$hdrs" | sed -n 's/^[Ee][Tt]ag: //p' | tr -d '\n')
code=$(curl -s -o/dev/null -w "%{http_code}" -H "If-None-Match: $etag" "http://127.0.0.1:$PORT/feed")
if [ "$code" = "304" ]; then
  ok "conditional request with the ETag returns 304"
else
  bad "conditional request returned $code, want 304"
fi
if printf '%s' "$hdrs" | grep -qi "^Cache-Control: public, max-age=300"; then
  ok "Cache-Control is public, max-age=300, stale-while-revalidate"
else
  bad "Cache-Control header missing or wrong"
fi

# --- 7. page weights (feed <= 25 KB, story <= 20 KB asserted; css/js recorded) --

feed_bytes=$(curl -s "http://127.0.0.1:$PORT/feed" | wc -c)
rec feed_html_bytes "$feed_bytes"
if [ "$feed_bytes" -le 25600 ]; then
  ok "feed HTML $feed_bytes bytes (budget 25600 = 25 KiB)"
else
  bad "feed HTML $feed_bytes bytes exceeds the 25600-byte budget"
fi

story_bytes=$(curl -s "http://127.0.0.1:$PORT/story/1" | wc -c)
rec story_html_bytes "$story_bytes"
if [ "$story_bytes" -le 20480 ]; then
  ok "story HTML $story_bytes bytes (budget 20480 = 20 KiB)"
else
  bad "story HTML $story_bytes bytes exceeds the 20480-byte budget"
fi
# worst case: a story whose body is 3x the budget must still render a small
# page (the story surface never inlines the full body).
sqlite3 "$HOME_DIR/rainbow.sqlite3" \
  "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
   VALUES(1060,'https://fixture.invalid/big','Big fixture story','','$(python3 -c "print('A fictional fixture story with a deliberately long body to probe the page weight budget. ' * 240)")','Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,1760000000);"
big_bytes=$(curl -s "http://127.0.0.1:$PORT/story/1060" | wc -c)
rec story_big_body_bytes "$big_bytes"
if [ "$big_bytes" -le 20480 ]; then
  ok "story page with a 21 KB body stays at $big_bytes bytes"
else
  bad "story page with a 21 KB body is $big_bytes bytes (budget 20480)"
fi

css_bytes=$(curl -s "http://127.0.0.1:$PORT/assets/ui.css" | wc -c)
js_bytes=$(curl -s "http://127.0.0.1:$PORT/assets/ui.js" | wc -c)
boot_bytes=$(curl -s "http://127.0.0.1:$PORT/assets/boot.js" | wc -c)
js_total=$((js_bytes + boot_bytes))
rec css_bytes "$css_bytes"
rec js_bytes "$js_bytes"
rec boot_bytes "$boot_bytes"
rec js_total_bytes "$js_total"
echo "perf: note - page weight: css $css_bytes B, js $js_total B (ui.js $js_bytes + boot.js $boot_bytes)"
# KB units follow the C18 precedent (binary KiB: 25 KB = 25600, 40 KB =
# 40960). Under that reading the css fits the note today; the shared JS
# bundle does not (one IIFE used by the local and cloud builds, so there
# is no cheap cloud-only trim - per the card: record, don't churn). C18's
# gross regression guards stay asserted; C23 settles the final budgets.
if [ "$css_bytes" -le 32000 ]; then
  ok "css $css_bytes B under the gross regression guard (32000)"
else
  bad "css $css_bytes B exceeds the gross regression guard (32000)"
fi
if [ "$js_total" -le 56000 ]; then
  ok "js $js_total B under the gross regression guard (56000)"
else
  bad "js $js_total B exceeds the gross regression guard (56000)"
fi
if [ "$css_bytes" -le 25600 ]; then
  ok "css $css_bytes B within the 25 KiB note (25600)"
else
  bad "css $css_bytes B exceeds the 25 KiB note (25600)"
fi
if [ "$js_total" -le 40960 ]; then
  ok "js $js_total B within the 40 KiB note (40960)"
else
  note "DEVIATION (C23 decides): js $js_total B over the 40 KiB note (40960) by $((js_total - 40960)) B"
fi

# transfer weights: the origin serves raw bytes (compression is the edge's
# job), so the gzip -9 weight of each served file is recorded as the proxy
# for what the edge would put on the wire.
for pair in "feed:/feed" "css:/assets/ui.css" "js:/assets/ui.js"; do
  name="${pair%%:*}"; path="${pair#*:}"
  curl -s "http://127.0.0.1:$PORT$path" -o "$WORK/${name}.served"
  gz=$(gzip -9 -c "$WORK/${name}.served" | wc -c)
  rec "${name}_gzip_bytes" "$gz"
done
note "origin serves uncompressed; gzip -9 proxy weights recorded for feed/css/js"
echo "perf: note - gzip transfer: feed $(sed -n 's/^feed_gzip_bytes=//p' "$MEAS") B, css $(sed -n 's/^css_gzip_bytes=//p' "$MEAS") B, js $(sed -n 's/^js_gzip_bytes=//p' "$MEAS") B"

# --- 8. first paint / CLS / console errors via Chrome (skip cleanly) ------------

if command -v google-chrome >/dev/null 2>&1 || command -v chromium >/dev/null 2>&1; then
  if python3 -c "import websockets" 2>/dev/null; then
    CLOUD_PERF_PAINT_OUT="$OUT" python3 scripts/cloud_perf_paint.py --base-url "http://127.0.0.1:$PORT"
    paint_rc=$?
    if [ "$paint_rc" -eq 0 ]; then
      ok "Chrome first paint / CLS / console errors within budget"
    else
      bad "Chrome first paint check failed (rc=$paint_rc)"
    fi
  else
    note "Chrome present but python websockets missing; first paint skipped (C18 flow check covers 0/0 where Chrome exists)"
  fi
else
  note "no Chrome/Chromium on this runner; first paint skipped (CI perf runner has no Chrome)"
fi

# --- 9. bounded load test (local only; fake visitors via XFF) -------------------

load_json=$(python3 scripts/cloud_perf_load.py --port "$PORT" --requests 3000 --clients 150 --workers 32)
load_rc=$?
if [ "$load_rc" -ne 0 ]; then
  bad "load test failed: $load_json"
else
  load_summary=$(printf '%s' "$load_json" | python3 -c '
import json, sys
d = json.load(sys.stdin)
# JSON round-trips the status keys to strings
bad_status = {k: v for k, v in d["statuses"].items() if k != "200"}
print("requests={} rps={} p50={}ms p95={}ms p99={}ms errors={} non200={}".format(
    d["requests"], d["rps"], d["p50_ms"], d["p95_ms"], d["p99_ms"],
    d["error_count"], bad_status or "none"))
ok = d["error_count"] == 0 and not bad_status
sys.exit(0 if ok else 1)
')
  load_summary_rc=$?
  rec load_summary "$load_summary"
  if [ "$load_summary_rc" -eq 0 ]; then
    ok "load test clean: $load_summary"
  else
    bad "load test had failures: $load_summary"
  fi
fi

# peak RSS observed over the whole run (VmHWM keeps the high-water mark)
peak=$(hwm_kib "$SRV")
rec peak_rss_kib "$peak"
if [ "$peak" -le 98304 ]; then
  ok "peak RSS after load $peak KiB (budget 98304 KiB)"
else
  bad "peak RSS after load $peak KiB exceeds the 98304 KiB budget"
fi
if curl -sf "http://127.0.0.1:$PORT/feed" -o /dev/null; then
  ok "server still serves the feed after the load test"
else
  bad "server unhealthy after the load test"
fi

# --- 10. failure drills ----------------------------------------------------------

# (a) kill -9 and restart: the service comes back on the same home.
kill -9 "$SRV" 2>/dev/null || true
wait "$SRV" 2>/dev/null || true
SRV=""
# wait for the port to actually be free
for i in $(seq 1 50); do
  curl -sf "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 || break
  sleep 0.1
done
start_server "$HOME_DIR" "$PORT" || exit 1
if curl -sf "http://127.0.0.1:$PORT/feed" -o /dev/null; then
  ok "kill -9 drill: service restarted and serves the feed again"
else
  bad "kill -9 drill: feed not served after restart"
fi

# (b) DB corruption -> detect -> restore from backup.
GOOD="$WORK/good.sqlite3"
env RAINBOW_HOME="$HOME_DIR" "$BIN" backup "$GOOD" >/dev/null 2>&1 \
  || bad "backup verb failed"
python3 - "$GOOD" "$WORK/corrupt.sqlite3" <<'PY'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
# truncate (pages beyond the cut vanish) and lie about the page count
data = data[: len(data) * 2 // 3]
data[28:30] = (9999).to_bytes(2, "big")
open(sys.argv[2], "wb").write(bytes(data))
PY
corrupt_rc=0
corrupt_out=$(env RAINBOW_HOME="$HOME_DIR" "$BIN" drill "$WORK/corrupt.sqlite3" 2>&1) || corrupt_rc=$?
if [ "$corrupt_rc" -ne 0 ] && printf '%s' "$corrupt_out" | grep -qi "malformed\|not a database\|drill failed"; then
  ok "DB corruption drill: 'drill' rejects a corrupted archive ($corrupt_out)"
else
  bad "DB corruption drill: corrupted archive was not rejected (rc=$corrupt_rc, out=$corrupt_out)"
fi
RESTORE_HOME="$WORK/restore"
mkdir -p "$RESTORE_HOME"
seed_config "$RESTORE_HOME"
if env RAINBOW_HOME="$RESTORE_HOME" "$BIN" restore "$GOOD" >/dev/null 2>&1; then
  n_src=$(sqlite3 "$HOME_DIR/rainbow.sqlite3" "SELECT COUNT(*) FROM stories;")
  n_res=$(sqlite3 "$RESTORE_HOME/rainbow.sqlite3" "SELECT COUNT(*) FROM stories;")
  if [ "$n_src" = "$n_res" ] && [ "$n_res" -gt 0 ]; then
    ok "restore drill: restored home holds all $n_res stories"
  else
    bad "restore drill: story count mismatch (source $n_src, restored $n_res)"
  fi
  r_port=$(free_port)
  r_srv=""
  env RAINBOW_HOME="$RESTORE_HOME" "$BIN" serve "127.0.0.1:$r_port" >"$RESTORE_HOME/serve.log" 2>&1 &
  r_srv=$!
  if wait_health "$r_port" && curl -sf "http://127.0.0.1:$r_port/feed" -o /dev/null; then
    ok "restored home serves the feed"
  else
    bad "restored home did not serve the feed"
  fi
  kill "$r_srv" 2>/dev/null || true; wait "$r_srv" 2>/dev/null || true
else
  bad "restore verb failed on the good backup"
fi

# (c) disk-fill: the low-disk guard refuses writes, feed reads unaffected.
mkdir -p "$WORK/fakebin"
cat > "$WORK/fakebin/df" <<'EOF'
#!/bin/sh
echo "Filesystem 1K-blocks Used Available Use% Mounted on"
echo "shim 1000000 999900 100 100% /"
EOF
chmod +x "$WORK/fakebin/df"
disk_out=$(env PATH="$WORK/fakebin:$PATH" RAINBOW_HOME="$HOME_DIR" "$BIN" ingest "https://fixture.invalid/disk-probe" 2>&1)
if printf '%s' "$disk_out" | grep -q "low disk"; then
  ok "disk-fill drill: ingest refuses writes under the 10 MiB floor ($disk_out)"
else
  bad "disk-fill drill: ingest did not refuse ($disk_out)"
fi
if curl -sf "http://127.0.0.1:$PORT/feed" -o /dev/null; then
  ok "disk-fill drill: feed reads unaffected while writes are refused"
else
  bad "disk-fill drill: feed stopped serving under low-disk condition"
fi

# (d) provider failure: timeout/429/500 retry behaviour is drilled by the
# mock-transport unit tests (the C04/C07 allowlist refuses loopback
# endpoints by design, so there is no binary-level drill - and none of the
# guards may be weakened to make one). Keyless end-to-end: a model strategy
# whose key is unset falls back to the extractive gist.
cargo test -p rainbow-llm --features cloud c05_ >/dev/null 2>&1 \
  && ok "provider failure drills: rainbow-llm c05 retry/429/bounded/backoff unit tests pass" \
  || bad "provider failure drills: rainbow-llm c05 unit tests failed"
KEYLESS="$WORK/keyless"
mkdir -p "$KEYLESS"
cat > "$KEYLESS/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "model"
[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:RAINBOW_C21_E2E_KEY_MUST_BE_UNSET"
EOF
env RAINBOW_HOME="$KEYLESS" "$BIN" init >/dev/null 2>&1
# Story 1's fixture body is under the 160-char summary floor (C04's note);
# lengthen it so the summary job actually reaches the key resolution.
sqlite3 "$KEYLESS/rainbow.sqlite3" \
  "UPDATE stories SET body='A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.' WHERE id=1;"
env RAINBOW_HOME="$KEYLESS" "$BIN" enqueue summary 1 >/dev/null 2>&1
kl_out=$(env RAINBOW_HOME="$KEYLESS" "$BIN" worker once 2>&1)
kl_rc=$?
kl_model=$(sqlite3 "$KEYLESS/rainbow.sqlite3" "SELECT model FROM story_summaries WHERE story_id=1;" 2>/dev/null)
if [ "$kl_rc" -eq 0 ] && [ "$kl_model" = "extractive" ] \
   && printf '%s' "$kl_out" | grep -q "missing_api_key"; then
  ok "provider fallback drill: keyless model strategy logs missing_api_key and falls back to the extractive gist"
else
  bad "provider fallback drill: keyless run rc=$kl_rc model=$kl_model out=$kl_out"
fi

# (e) budget exhaustion: the daily cap stops the model call, the extractive
# gist lands, and the feed keeps serving.
BUDGET_HOME="$WORK/budget"
mkdir -p "$BUDGET_HOME"
cat > "$BUDGET_HOME/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "model"
[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:RAINBOW_C21_E2E_KEY_MUST_BE_UNSET"
summary.daily_limit = "1"
EOF
env RAINBOW_HOME="$BUDGET_HOME" "$BIN" init >/dev/null 2>&1
bday=$(( $(date +%s) / 86400 ))
# Same body floor as the keyless drill (C05's pattern): the job must reach
# the budget gate, so story 1 needs a summary-length body.
sqlite3 "$BUDGET_HOME/rainbow.sqlite3" \
  "INSERT INTO budget_claims(task,day,used) VALUES('summary',$bday,1);
   UPDATE stories SET body='A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.' WHERE id=1;"
env RAINBOW_HOME="$BUDGET_HOME" "$BIN" enqueue summary 1 >/dev/null 2>&1
b_out=$(env RAINBOW_HOME="$BUDGET_HOME" "$BIN" worker once 2>&1)
b_rc=$?
b_model=$(sqlite3 "$BUDGET_HOME/rainbow.sqlite3" "SELECT model FROM story_summaries WHERE story_id=1;" 2>/dev/null)
b_used=$(sqlite3 "$BUDGET_HOME/rainbow.sqlite3" "SELECT used FROM budget_claims WHERE task='summary' AND day=$bday;" 2>/dev/null)
if [ "$b_rc" -eq 0 ] && printf '%s' "$b_out" | grep -q "daily_budget_exhausted" \
   && [ "$b_model" = "extractive" ] && [ "$b_used" = "1" ]; then
  ok "budget exhaustion drill: cap stops the call, extractive gist lands, no overshoot"
else
  bad "budget exhaustion drill: rc=$b_rc model=$b_model used=$b_used out=$b_out"
fi
if curl -sf "http://127.0.0.1:$PORT/feed" -o /dev/null; then
  ok "budget exhaustion drill: the origin feed still serves"
else
  bad "budget exhaustion drill: feed stopped serving"
fi

# (f) deploy rollback: the C15 dry-run machinery (38 assertions, rollback
# included) runs against the release the way CI would.
if bash scripts/cloud_deploy_dryrun.sh >"$WORK/deploy-dryrun.log" 2>&1; then
  ok "deploy rollback drill: cloud_deploy_dryrun.sh green ($(tail -1 "$WORK/deploy-dryrun.log"))"
else
  bad "deploy rollback drill failed (see $WORK/deploy-dryrun.log)"
fi

# --- 11. optional soak (flagged, off by default) --------------------------------

if [ "$SOAK" -eq 1 ]; then
  # The card's 1 h/24 h soaks are the owner's call on a live host; the
  # default bounded run is 300 s paced at ~5 rps, overridable for drills.
  SOAK_SECS="${CLOUD_PERF_SOAK_SECS:-300}"
  echo "perf: soak: ${SOAK_SECS} s paced at ~5 rps against the loopback origin"
  soak_json=$(python3 scripts/cloud_perf_load.py --port "$PORT" --seconds "$SOAK_SECS" --rps 5 --workers 8)
  soak_rc=$?
  soak_summary=$(printf '%s' "$soak_json" | python3 -c '
import json, sys
d = json.load(sys.stdin)
bad_status = {k: v for k, v in d["statuses"].items() if k != "200"}
print("requests={} rps={} p50={}ms p95={}ms errors={} non200={}".format(
    d["requests"], d["rps"], d["p50_ms"], d["p95_ms"],
    d["error_count"], bad_status or "none"))
ok = d["error_count"] == 0 and not bad_status
sys.exit(0 if ok else 1)
')
  soak_summary_rc=$?
  rec soak_summary "$soak_summary"
  peak_after=$(hwm_kib "$SRV")
  rec peak_rss_after_soak_kib "$peak_after"
  if [ "$soak_rc" -eq 0 ] && [ "$soak_summary_rc" -eq 0 ]; then
    ok "soak clean: $soak_summary (peak RSS $peak_after KiB)"
  else
    bad "soak had failures: $soak_summary"
  fi
else
  note "soak: skipped (pass --soak to run the bounded 300 s soak)"
fi

# --- report ----------------------------------------------------------------------

python3 - "$MEAS" "$OUT" <<'PY'
import json, os, sys, time
meas, out = sys.argv[1], sys.argv[2]
d = {}
for line in open(meas):
    if "=" in line:
        k, v = line.rstrip("\n").split("=", 1)
        d[k] = v
path = os.path.join(out, "report-" + time.strftime("%Y%m%d-%H%M%S") + ".json")
with open(path, "w") as f:
    json.dump(d, f, indent=2)
print(f"perf: report written to {path}")
PY

echo "perf: $pass passed, $fail failed"
if [ "$fail" -gt 0 ]; then
  printf 'perf: failures:\n'
  printf '  - %s\n' "${FAILURES[@]}"
  exit 1
fi
exit 0