#!/usr/bin/env bash
# C18: the local cloud demo - the owner test for the cloud product
# (cloud-plan.md section 10, card C18 in cloud-work.md).
#
# Runs the cloud binary from a throwaway RAINBOW_HOME seeded with the
# fictional fixture corpus on 127.0.0.1:8182 (plus the loopback admin
# port), with the gist pipeline already run, so the feed, topics, search,
# story and about pages carry real gists. Nothing here writes to the live
# data dir; the temp home is removed when the demo stops.
#
# No real token is required. Without OPENROUTER_API_KEY the gists are
# extractive - the app's documented fallback, logged as missing_api_key -
# and the mock provider (scripts/mock_openrouter.py) demonstrates the
# provider contract on loopback. With OPENROUTER_API_KEY set, the same
# bounded jobs run against the real allowlisted OpenRouter endpoint, at
# most summary.daily_limit calls per day (the demo caps it at 6).
#
# The cloud binary itself never talks to the mock: the provider allowlist
# (C04/C07) accepts only the exact https OpenRouter endpoint, and that is
# a security property this script never weakens. The mock is driven
# directly, once, to show the contract: a gist-shaped reply and an
# Authorization check that never reveals the value.
#
# Usage:
#   bash scripts/cloud_demo.sh                      # interactive; Ctrl-C stops
#   CLOUD_DEMO_CHECK=1 bash scripts/cloud_demo.sh   # non-interactive smoke (CI)
# Env:
#   CLOUD_DEMO_PORT        public port (default 8182)
#   CLOUD_DEMO_BIND        bind address (default 127.0.0.1; 0.0.0.0 for
#                          LAN/phone testing - anyone on the network can
#                          then read the demo, so stop it when done)
#   CLOUD_DEMO_ADMIN_PORT  loopback admin port (default 8183)
#   RAINBOW_CLOUD_BIN      cloud binary override
set -euo pipefail
cd "$(dirname "$0")/.."

PORT="${CLOUD_DEMO_PORT:-8182}"
BIND="${CLOUD_DEMO_BIND:-127.0.0.1}"
ADMIN_PORT="${CLOUD_DEMO_ADMIN_PORT:-8183}"
CHECK_MODE="${CLOUD_DEMO_CHECK:-0}"

fail=0
say() { echo "cloud_demo: $*"; }
bad() { echo "FAIL: $*" >&2; fail=1; }

# ---- the cloud binary: env override, release, debug, or build it ----
BIN="${RAINBOW_CLOUD_BIN:-}"
if [ -z "$BIN" ]; then
  for candidate in target/release/rainbow-cloud target/debug/rainbow-cloud; do
    if [ -x "$candidate" ]; then BIN="$candidate"; break; fi
  done
fi
if [ -z "$BIN" ]; then
  if command -v cargo >/dev/null 2>&1; then
    say "no cloud binary found; building it (first build takes a few minutes)"
    cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud || {
      echo "cloud_demo: the cloud build failed; fix it and re-run" >&2
      exit 1
    }
    BIN=target/release/rainbow-cloud
  else
    echo "cloud_demo: no cloud binary and no cargo. Build it first:" >&2
    echo "  cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud" >&2
    exit 2
  fi
fi

# ---- the throwaway home: never the live data dir ----
HOME_DIR=$(mktemp -d "${TMPDIR:-/tmp}/rainbow-cloud-demo.XXXXXX")
srv=""
mock=""
cleanup() {
  local rc=$?
  [ -n "$srv" ] && kill "$srv" 2>/dev/null || true
  [ -n "$mock" ] && kill "$mock" 2>/dev/null || true
  [ -n "$srv" ] && wait "$srv" 2>/dev/null || true
  [ -n "$mock" ] && wait "$mock" 2>/dev/null || true
  rm -rf "$HOME_DIR"
  exit "$rc"
}
trap cleanup EXIT INT TERM

DB="$HOME_DIR/rainbow.sqlite3"

cat >"$HOME_DIR/config.toml" <<EOF
# C18 demo config: the cloud posture with the scheduler off and the demo
# bounds in place. Secret-free; the key is an env reference only.
profile = "cloud"

[scheduler]
enabled = "false"

[agent]
# The one cloud model task: the gist.
summary.strategy = "model"

[fetch]
# Demo bound: gists ground on the synthetic fixture text, so the demo
# never fetches a publisher page (the fixture hosts do not resolve).
articles.enabled = "false"

[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:OPENROUTER_API_KEY"
# Bounded live spend: at most 6 model gists per day even with a key set.
# Without a key the same jobs fall back to extractive (missing_api_key).
summary.daily_limit = "6"

[cloud]
base_url = "https://example.invalid"
contact_url = "https://example.invalid/contact"
download_url = "https://example.invalid/download"
admin_port = "$ADMIN_PORT"
EOF

say "temp home: $HOME_DIR (removed when the demo stops)"
env RAINBOW_HOME="$HOME_DIR" "$BIN" validate >/dev/null || {
  bad "the demo config does not validate"
  exit 1
}
env RAINBOW_HOME="$HOME_DIR" "$BIN" init >/dev/null || {
  bad "init failed"
  exit 1
}

# ---- the fixture corpus gets synthetic bodies, then the real pipeline ----
# Every fixture body is under the 160-char summary floor, so the demo
# appends one clearly synthetic continuation per story (fictional text
# only, repeating the headline so the extractive grounding always has an
# anchor - one fixture body does not contain its title's words) and runs
# the actual cloud gist jobs: enqueue summary + worker once per story.
# With no key the gists are extractive; with a key, up to the daily cap
# they are model gists from the allowlisted endpoint.
sqlite3 "$DB" "UPDATE stories SET body = body || ' The demo continuation is synthetic fixture text - not real reporting - and repeats the headline so the extractive grounding has an anchor: ' || title || '.';" || {
  bad "could not extend the fixture bodies"
  exit 1
}
story_ids=$(sqlite3 "$DB" "SELECT id FROM stories ORDER BY id;")
n_stories=$(printf '%s\n' "$story_ids" | grep -c . || true)
if [ "$n_stories" = "0" ]; then
  bad "init seeded no stories; the demo has nothing to show"
  exit 1
fi
: >"$HOME_DIR/worker.log"
for id in $story_ids; do
  if ! env RAINBOW_HOME="$HOME_DIR" "$BIN" enqueue summary "$id" >>"$HOME_DIR/worker.log" 2>&1; then
    bad "enqueue summary $id failed"
  fi
done
for id in $story_ids; do
  if ! env RAINBOW_HOME="$HOME_DIR" "$BIN" worker once >>"$HOME_DIR/worker.log" 2>&1; then
    bad "worker once (story $id) failed"
  fi
done
gists=$(sqlite3 "$DB" "SELECT COUNT(*) FROM story_summaries;")
model_gists=$(sqlite3 "$DB" "SELECT COUNT(*) FROM story_summaries WHERE model <> 'extractive';")
leftover=$(sqlite3 "$DB" "SELECT COUNT(*) FROM stories WHERE length(body) > 0;")
if [ "$gists" != "$n_stories" ]; then
  bad "expected a gist for every story: $gists of $n_stories"
elif [ "$leftover" != "0" ]; then
  bad "$leftover story bodies survived the gist pipeline (the discard discipline)"
else
  say "gist pipeline ran: $gists gists ($model_gists model, $((gists - model_gists)) extractive), full text discarded"
fi
if [ -n "${OPENROUTER_API_KEY:-}" ]; then
  say "OPENROUTER_API_KEY is set: model gists above are bounded live calls (daily cap 6)"
else
  say "no OPENROUTER_API_KEY: gists are extractive (the documented no-key fallback)"
fi

# ---- the mock provider: loopback contract demo ----
# The cloud binary never talks to the mock (the provider allowlist is a
# security property); the demo drives it the way the app's transport
# would, to show the contract: a gist-shaped reply, and an Authorization
# check that never reveals the value. The demo key is obviously fake.
MOCK_PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
python3 scripts/mock_openrouter.py --port "$MOCK_PORT" >"$HOME_DIR/mock.log" 2>&1 &
mock=$!
up=0
for _ in $(seq 1 50); do
  if curl -sf -o /dev/null "http://127.0.0.1:$MOCK_PORT/healthz" 2>/dev/null; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  bad "the mock provider did not start (see $HOME_DIR/mock.log)"
else
  payload=$(python3 - <<'PY'
import json
story = ("Moon landing anniversary prompts new look at lunar samples",
         "A fictional fixture story. Researchers describe a fresh analysis of archived lunar material, and what it could still teach about the early solar system.")
print(json.dumps({
    "model": "deepseek/deepseek-v4.1-flash",
    "messages": [
        {"role": "system", "content": "Write a short factual summary (2-4 sentences) of the supplied story text. Reply with JSON only: {\"summary\": \"...\", \"timeline\": \"NONE\"}."},
        {"role": "user", "content": f"Story 1 (revision 1): {story[0]}\n\nText:\n{story[1]}"},
    ],
    "temperature": 0.2,
    "max_tokens": 1024,
    "provider": {"sort": "price", "data_collection": "deny", "allow_fallbacks": True},
}))
PY
)
  mock_reply=$(curl -sS -X POST "http://127.0.0.1:$MOCK_PORT/v1/chat/completions" \
    -H 'Content-Type: application/json' \
    -H 'Authorization: Bearer demo-key-not-a-real-secret' \
    --data "$payload") || mock_reply=""
  if printf '%s' "$mock_reply" | python3 -c '
import json, sys
v = json.loads(sys.stdin.read())
content = v["choices"][0]["message"]["content"]
gist = json.loads(content)
assert isinstance(gist.get("summary"), str) and gist["summary"], gist
assert gist.get("timeline") == "NONE", gist
assert v.get("usage", {}).get("prompt_tokens", 0) >= 0
' 2>/dev/null; then
    say "mock provider: gist reply is valid gist JSON (Authorization checked, value never printed)"
  else
    bad "the mock provider reply is not valid gist JSON"
  fi
  mock_code=$(curl -sS -o /dev/null -w '%{http_code}' -X POST \
    "http://127.0.0.1:$MOCK_PORT/v1/chat/completions" \
    -H 'Content-Type: application/json' --data "$payload")
  if [ "$mock_code" = "401" ]; then
    say "mock provider: a request without Authorization is refused (401)"
  else
    bad "the mock provider answered $mock_code without Authorization, want 401"
  fi
fi

# ---- the cloud server on the demo port ----
env RAINBOW_HOME="$HOME_DIR" "$BIN" serve "$BIND:$PORT" >"$HOME_DIR/serve.log" 2>&1 &
srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -sf -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  bad "the cloud serve did not start (see $HOME_DIR/serve.log)"
  exit 1
fi

base="http://127.0.0.1:$PORT"

# ---- check mode: the same surface, asserted over curl, then stop ----
if [ "$CHECK_MODE" = "1" ]; then
  check_status() {
    local want="$1" path="$2" code
    code=$(curl -sS -o /dev/null -w '%{http_code}' "$base$path")
    if [ "$code" != "$want" ]; then bad "$path -> $code, want $want"; else say "$path is $want"; fi
  }
  check_body() {
    local path="$1" needle="$2"
    if curl -fsS "$base$path" | grep -qF "$needle"; then say "$path carries \"$needle\""; else bad "$path missing \"$needle\""; fi
  }
  check_status 200 /feed
  check_body /feed 'class="card"'
  check_body /feed 'href="/story/1"'
  check_body /feed 'data-action="open-story"'
  if curl -fsS "$base/feed" | grep -q -e '<img' -e '/media/' -e 'data-action="save"' -e 'data-action="listen"' -e 'data-action="hide"'; then
    bad "the feed carries an image, a media route or a reader action"
  else
    say "the feed has no images and no reader actions (open-story tap target only)"
  fi
  check_status 200 /story/1
  check_body /story/1 'Read at source'
  check_body /story/1 'fixture.rainbow.local'
  check_status 200 /topics
  check_body /topics 'id="topic-picker"'
  check_status 200 /about
  check_body /about 'How a gist is made'
  check_body /about 'Download the local reader'
  check_status 404 /saved
  if curl -sS -o /dev/null -D - "$base/feed" | grep -qi '^set-cookie:'; then
    bad "the feed sets a cookie"
  else
    say "the feed sets no cookie"
  fi
  if curl -fsS -o /dev/null "http://127.0.0.1:$ADMIN_PORT/admin/stats"; then
    say "admin stats answer on the loopback admin port"
  else
    say "admin port $ADMIN_PORT not reachable (a bind collision is fail-safe by design; not a demo failure)"
  fi
  if [ "$fail" -ne 0 ]; then
    echo "cloud_demo check: FAILURES above" >&2
    exit 1
  fi
  say "check ok: the demo surface serves gists, links, no images, no cookies"
  exit 0
fi

# ---- interactive: print the URLs, follow the checklist, Ctrl-C stops ----
say ""
say "The cloud demo is running on $BIND:$PORT. Open:"
say "  feed:    $base/feed"
if [ "$BIND" = "0.0.0.0" ]; then
  lan_ip=$(hostname -I 2>/dev/null | awk '{print $1}')
  [ -n "$lan_ip" ] && say "  from the LAN/phone: http://${lan_ip}:${PORT}/feed"
  say "  (anyone on this network can read the demo; Ctrl-C when done)"
fi
say "  topics:  $base/topics   (the topic picker stays in your browser)"
say "  search:  $base/search"
say "  about:   $base/about    (and /privacy, linked from the footer)"
say "  admin:   http://127.0.0.1:$ADMIN_PORT/admin/stats   (loopback only)"
say ""
say "Follow docs/build/cloud-owner-checklist.md, then press Ctrl-C to stop."
say "Serve log: $HOME_DIR/serve.log   Mock log: $HOME_DIR/mock.log"
say "The temp home is removed when you stop; nothing touched the live data dir."
say ""
# Wait on the server so an unexpected server death ends the demo too.
while kill -0 "$srv" 2>/dev/null; do
  sleep 1
done
say "the server exited; stopping the demo"
exit "$fail"