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

# Cleanup grows with each task's temp homes (C04 adds C04_HOME, C05 adds
# C05_HOME below).
C04_HOME=""
C05_HOME=""
C06_HOME=""
C07_HOME=""
C08_HOME=""
C09_HOME=""
C10_HOME=""
C10_HOME2=""
C11_HOME=""
C11_HOME2=""
C12_HOME=""
C12_HOME2=""

# Build the cloud binary locked (no manifest drift), with the cloud
# feature: that is the only build the rainbow-cloud target means (C01).
step "cloud build" cargo build --release --locked -p rainbow-cli --features cloud --bin rainbow-cloud

# ---- C01: the cloud binary's profile lock and the gated route surface ----

CLOUD_BIN=target/release/rainbow-cloud
C01_HOME=$(mktemp -d)
cleanup() {
  if [ -n "${srv:-}" ]; then kill "$srv" 2>/dev/null || true; fi
  if [ -n "${c06_srv:-}" ]; then kill "$c06_srv" 2>/dev/null || true; fi
  if [ -n "${c08_srv:-}" ]; then kill "$c08_srv" 2>/dev/null || true; fi
  if [ -n "${c09_srv:-}" ]; then kill "$c09_srv" 2>/dev/null || true; fi
  if [ -n "${c10_srv:-}" ]; then kill "$c10_srv" 2>/dev/null || true; fi
  if [ -n "${c10_srv2:-}" ]; then kill "$c10_srv2" 2>/dev/null || true; fi
  if [ -n "${c11_srv:-}" ]; then kill "$c11_srv" 2>/dev/null || true; fi
  if [ -n "${c12_srv:-}" ]; then kill "$c12_srv" 2>/dev/null || true; fi
  if [ -n "${c12_srv2:-}" ]; then kill "$c12_srv2" 2>/dev/null || true; fi
  # The killed servers may still be flushing WAL files into their temp
  # home when the rm starts; a retried, never-failing rm keeps a cleanup
  # race from overriding the script's real exit status (seen once in CI:
  # "rm: cannot remove '...': Directory not empty" after the final step).
  sleep 0.2
  rm -rf "$C01_HOME" ${C04_HOME:+"$C04_HOME"} ${C05_HOME:+"$C05_HOME"} ${C06_HOME:+"$C06_HOME"} ${C07_HOME:+"$C07_HOME"} ${C08_HOME:+"$C08_HOME"} ${C09_HOME:+"$C09_HOME"} ${C10_HOME:+"$C10_HOME"} ${C10_HOME2:+"$C10_HOME2"} ${C11_HOME:+"$C11_HOME"} ${C11_HOME2:+"$C11_HOME2"} ${C12_HOME:+"$C12_HOME"} ${C12_HOME2:+"$C12_HOME2"} 2>/dev/null || rm -rf "$C01_HOME" ${C04_HOME:+"$C04_HOME"} ${C05_HOME:+"$C05_HOME"} ${C06_HOME:+"$C06_HOME"} ${C07_HOME:+"$C07_HOME"} ${C08_HOME:+"$C08_HOME"} ${C09_HOME:+"$C09_HOME"} ${C10_HOME:+"$C10_HOME"} ${C10_HOME2:+"$C10_HOME2"} ${C11_HOME:+"$C11_HOME"} ${C11_HOME2:+"$C11_HOME2"} ${C12_HOME:+"$C12_HOME"} ${C12_HOME2:+"$C12_HOME2"} 2>/dev/null || true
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
# C02: seed the fixture corpus (idempotent) so /story/1 has a page to
# serve and the card checks have a story to look at.
step "cloud init (fixture corpus)" env RAINBOW_HOME="$C01_HOME" "$CLOUD_BIN" init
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
expect_status "cloud POST /api/save 405" 405 POST /api/save

# ---- C02: the full route matrix, the nav and the cloud page variants ----

# Body helpers: the page must (or must not) carry a literal string.
expect_body() {
  local name="$1" needle="$2" path="$3"
  if curl -fsS "http://127.0.0.1:$port$path" | grep -qF "$needle"; then
    echo "cloud_check: $name"
  else
    echo "FAIL: $name (missing \"$needle\" at $path)"
    fail=1
  fi
}
expect_body_absent() {
  local name="$1" needle="$2" path="$3"
  if curl -fsS "http://127.0.0.1:$port$path" | grep -qF "$needle"; then
    echo "FAIL: $name (found \"$needle\" at $path)"
    fail=1
  else
    echo "cloud_check: $name"
  fi
}

# The registered cloud surface answers 200 (cloud-plan.md section 2).
expect_status "cloud /" 200 GET /
expect_status "cloud /feed?page=1" 200 GET "/feed?page=1"
expect_status "cloud /feed?topic=science" 200 GET "/feed?topic=science"
expect_status "cloud /story/1" 200 GET /story/1
expect_status "cloud /topics" 200 GET /topics
expect_status "cloud /search" 200 GET /search
expect_status "cloud /search?q=moon" 200 GET "/search?q=moon"
expect_status "cloud /about" 200 GET /about
expect_status "cloud /assets/ui.css" 200 GET /assets/ui.css
expect_status "cloud /assets/ui.js" 200 GET /assets/ui.js
expect_status "cloud /assets/boot.js" 200 GET /assets/boot.js
expect_status "cloud /assets/manifest.webmanifest" 200 GET /assets/manifest.webmanifest
expect_status "cloud /assets/icon.svg" 200 GET /assets/icon.svg

# The rest of the removed surface 404s (not 403, not a redirect leak).
expect_status "cloud /sources/export 404" 404 GET /sources/export
expect_status "cloud /api/story/1 404" 404 GET /api/story/1
expect_status "cloud /api/trends 404" 404 GET /api/trends
expect_status "cloud /api/saved 404" 404 GET /api/saved
expect_status "cloud /api/preferences 404" 404 GET /api/preferences
expect_status "cloud /api/sources 404" 404 GET /api/sources
expect_status "cloud /api/listen/1 404" 404 GET /api/listen/1
expect_status "cloud POST /api/ask 405" 405 POST /api/ask
expect_status "cloud POST /api/feedback 405" 405 POST /api/feedback
expect_status "cloud POST /api/seen 405" 405 POST /api/seen
expect_status "cloud /story/999999 404" 404 GET /story/999999

# The cloud nav is exactly Feed, Topics, Search, About.
nav=$(curl -fsS "http://127.0.0.1:$port/feed" | grep -o '<nav aria-label="Main">.*</nav>')
want='<nav aria-label="Main"><a href="/feed">Feed</a><a href="/topics">Topics</a><a href="/search">Search</a><a href="/about">About</a></nav>'
if [ "$nav" = "$want" ]; then
  echo "cloud_check: cloud nav is exactly Feed/Topics/Search/About"
else
  echo "FAIL: cloud nav mismatch: $nav"
  fail=1
fi

# Cloud feed cards: story link, topic link, whole-card tap target
# (owner 2027-01-01), no reader actions, no body.
expect_body "cloud feed card links the story" 'href="/story/1"' /feed
expect_body "cloud feed card links the topic" '<a href="/feed?topic=science">science</a>' /feed
expect_body "cloud feed card is a whole-card tap target" 'data-action="open-story"' /feed
expect_body_absent "cloud feed has no save action" 'data-action="save"' /feed
expect_body_absent "cloud feed has no listen action" 'data-action="listen"' /feed
expect_body_absent "cloud feed has no hide action" 'data-action="hide"' /feed
expect_body_absent "cloud feed has no article body" 'fresh analysis of archived lunar material' /feed
expect_body_absent "cloud feed has no images" '/media/' /feed

# Cloud story variant: title, source, gist link out, no body or tools.
expect_body "cloud story shows the title" 'Moon landing anniversary' /story/1
expect_body "cloud story shows the source" 'Fixture Wire (synthetic)' /story/1
expect_body "cloud story links the original" 'Read at source' /story/1
expect_body "cloud story links the topic" '<a href="/feed?topic=science">science</a>' /story/1
expect_body_absent "cloud story has no article body" 'fresh analysis of archived lunar material' /story/1
expect_body_absent "cloud story has no reader tools" 'data-action' /story/1
expect_body_absent "cloud story has no buttons" '<button' /story/1
expect_body_absent "cloud story has no images" '/media/' /story/1

# Cloud search serves gist cards, not article text.
expect_body "cloud search matches a title" 'href="/story/1"' "/search?q=moon"
expect_body_absent "cloud search has no article text" 'fresh analysis of archived lunar material' "/search?q=moon"

# ---- C03: the client-side topic filter stays in the browser ----

# The picker, the chip and the data-topic cards are server-rendered;
# the selection itself lives only in localStorage and never reaches the
# server (cloud-plan.md §3.4).
expect_body "cloud /topics renders the picker" 'id="topic-picker"' /topics
expect_body "cloud /topics renders the chip" 'id="topic-chip"' /topics
expect_body "cloud /topics chip starts unfiltered" 'Showing all stories' /topics
expect_body "cloud /topics picker lists topics" 'value="science"' /topics
expect_body "cloud /topics rows carry a description" 'World and national news' /topics
expect_body "cloud /topics cards carry data-topic" 'data-topic="science"' /topics
expect_body "cloud /topics keeps ?topic= links" 'href="/feed?topic=science"' /topics
expect_body "cloud /topics states the no-JS fallback" 'JavaScript is off' /topics
expect_body "cloud ui.js carries the filter key" 'rainbow-topics' /assets/ui.js
expect_body_absent "cloud /topics has no inline click handlers" 'onclick=' /topics
expect_body_absent "cloud /topics has no inline change handlers" 'onchange=' /topics
expect_body_absent "cloud /topics has no inline load handlers" 'onload=' /topics

# Byte-identical output regardless of client state: a visitor presenting
# a (server-ignored) topic cookie gets the exact same bytes, and no
# public route sets a cookie.
topics_a=$(curl -sS -H 'Cookie: rainbow-topics=["world"]; rainbow-theme=dark' "http://127.0.0.1:$port/topics" | sha256sum)
topics_b=$(curl -sS "http://127.0.0.1:$port/topics" | sha256sum)
if [ "$topics_a" = "$topics_b" ]; then
  echo "cloud_check: cloud /topics is byte-identical across client states"
else
  echo "FAIL: cloud /topics differs between client states"
  fail=1
fi
for c03_path in / /feed /topics /story/1 /search /about /healthz; do
  if curl -sS -o /dev/null -D - "http://127.0.0.1:$port$c03_path" | grep -qi '^set-cookie:'; then
    echo "FAIL: cloud $c03_path sets a cookie"
    fail=1
  else
    echo "cloud_check: cloud $c03_path sets no cookie"
  fi
done

kill "$srv" 2>/dev/null || true
wait "$srv" 2>/dev/null || true

# The same matrix runs as HTTP tests in both build profiles: the cloud
# half under the feature (plus the nav contract unit test), the local
# non-regression half via the workspace gate.
step "c02 cloud HTTP tests" cargo test -p rainbow-cli --features cloud c02_
step "c03 cloud HTTP tests" cargo test -p rainbow-cli --features cloud c03_

# The filter's DOM/logic contract runs headless against a fake DOM; the
# real-browser half lands with C18 (cloud_flow_check.py).
step "c03 topic filter JS logic tests" node scripts/topics_filter_check.mjs

# ---- C04: the remote provider adapter (mock-only; never the internet) ----

# The adapter's security contract is unit-tested with an injected mock
# transport (rainbow-llm) and the pipeline fallback with an explicit
# config (rainbow-cli); both run only under the cloud feature, and the
# test key names are deliberately absurd so no environment can satisfy
# them. The live OpenRouter API is never called from here (C19 does the
# bounded live eval with the owner's token).
step "c04 adapter unit tests" cargo test -p rainbow-llm --features cloud c04_
step "c04 pipeline unit tests" cargo test -p rainbow-cli --features cloud c04_

# The cloud feature must lint as clean as the default build.
step "clippy rainbow-llm cloud feature" \
  cargo clippy -p rainbow-llm --features cloud --all-targets -- -D warnings
step "clippy rainbow-cli cloud feature" \
  cargo clippy -p rainbow-cli --features cloud --all-targets -- -D warnings

# Temp-home end-to-end: the cloud build with the allowlisted remote
# provider selected for the summary task and no key available falls back
# to the extractive gist with a reason code. Key resolution fails before
# curl runs, so nothing leaves the box. The model slug is a placeholder;
# C19 pins the exact OpenRouter slug after the live eval.
C04_HOME=$(mktemp -d)
cat >"$C04_HOME/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "model"
[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:RAINBOW_C04_E2E_KEY_MUST_BE_UNSET"
EOF
step "c04 init (fixture corpus)" env RAINBOW_HOME="$C04_HOME" "$CLOUD_BIN" init
# Story 1's fixture body is under the 160-char summary floor; give it a
# synthetic long body so the summary job has something to work on.
step "c04 lengthen fixture body" sqlite3 "$C04_HOME/rainbow.sqlite3" \
  "UPDATE stories SET body='A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.' WHERE id=1;"
step "c04 enqueue summary" env RAINBOW_HOME="$C04_HOME" "$CLOUD_BIN" enqueue summary 1
c04_rc=0
c04_out=$(env RAINBOW_HOME="$C04_HOME" "$CLOUD_BIN" worker once 2>&1) || c04_rc=$?
if [ "$c04_rc" -ne 0 ]; then
  echo "FAIL: c04 worker run exited $c04_rc: $c04_out"
  fail=1
fi
if printf '%s' "$c04_out" | grep -q "missing_api_key"; then
  echo "cloud_check: c04 worker logged the missing-key reason code"
else
  echo "FAIL: c04 worker output lacks the reason code: $c04_out"
  fail=1
fi
c04_model=$(sqlite3 "$C04_HOME/rainbow.sqlite3" \
  "SELECT model FROM story_summaries WHERE story_id=1;")
if [ "$c04_model" = "extractive" ]; then
  echo "cloud_check: c04 summary fell back to extractive"
else
  echo "FAIL: c04 summary model is \"$c04_model\", want extractive"
  fail=1
fi
c04_body=$(sqlite3 "$C04_HOME/rainbow.sqlite3" \
  "SELECT length(body) FROM story_summaries WHERE story_id=1;")
if [ "${c04_body:-0}" -gt 0 ] 2>/dev/null; then
  echo "cloud_check: c04 fallback gist is stored and non-empty"
else
  echo "FAIL: c04 fallback gist missing or empty (length \"$c04_body\")"
  fail=1
fi

# ---- C05: efficiency, budgets, retries, usage (mock-only; never the internet) ----

# The C05 contract is unit-tested with an injected mock transport
# (rainbow-llm: settings, retries, payload shape), the budget telemetry
# and the pipeline fallback with in-memory stores (rainbow-cli), and the
# config keys in rainbow-config. All run only under the cloud feature
# (or are build-independent), and every key name here is deliberately
# absurd so no environment can satisfy it.
step "c05 config key tests" cargo test -p rainbow-config c05_
step "c05 adapter unit tests" cargo test -p rainbow-llm --features cloud c05_
step "c05 pipeline unit tests" cargo test -p rainbow-cli --features cloud c05_

# Temp-home end-to-end: the budget gates and the cap telemetry, with no
# key available so nothing can leave the box. Three scenarios on one
# home: (A) a full daily claim stops the model call before key
# resolution, (B) month spend at 84% of the $25 cap logs
# budget_near_limit, (C) spend past the cap logs budget_exhausted.
C05_HOME=$(mktemp -d)
cat >"$C05_HOME/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "model"
[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:RAINBOW_C05_E2E_KEY_MUST_BE_UNSET"
summary.daily_limit = "1"
EOF
step "c05 init (fixture corpus)" env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" init
c05_day=$(( $(date +%s) / 86400 ))
# (A) the daily claim is already full: the model call never runs.
sqlite3 "$C05_HOME/rainbow.sqlite3" \
  "INSERT INTO budget_claims(task,day,used) VALUES('summary',$c05_day,1);
   UPDATE stories SET body='A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.' WHERE id=1;"
step "c05 enqueue summary (full budget)" env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" enqueue summary 1
c05_a_rc=0
c05_a_out=$(env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" worker once 2>&1) || c05_a_rc=$?
if [ "$c05_a_rc" -ne 0 ]; then
  echo "FAIL: c05 budget-stop worker run exited $c05_a_rc: $c05_a_out"
  fail=1
fi
# C11: the fallback line is a JSON event whose reason is the stable code
# (the fixed phrase maps to daily_budget_exhausted).
if printf '%s' "$c05_a_out" | grep -q "daily_budget_exhausted"; then
  echo "cloud_check: c05 full daily budget stops the model call"
else
  echo "FAIL: c05 budget-stop output lacks the reason: $c05_a_out"
  fail=1
fi
c05_a_model=$(sqlite3 "$C05_HOME/rainbow.sqlite3" \
  "SELECT model FROM story_summaries WHERE story_id=1;")
if [ "$c05_a_model" = "extractive" ]; then
  echo "cloud_check: c05 budget stop falls back to extractive"
else
  echo "FAIL: c05 budget-stop summary model is \"$c05_a_model\", want extractive"
  fail=1
fi
c05_a_used=$(sqlite3 "$C05_HOME/rainbow.sqlite3" \
  "SELECT used FROM budget_claims WHERE task='summary' AND day=$c05_day;")
if [ "$c05_a_used" = "1" ]; then
  echo "cloud_check: c05 the hard daily cap never overshoots"
else
  echo "FAIL: c05 daily budget used is \"$c05_a_used\", want 1"
  fail=1
fi

# (B) month spend at 84% of the cap: budget_near_limit, then the
# key-less remote attempt still falls back to extractive.
sed -i 's/summary.daily_limit = "1"/summary.daily_limit = "5"/' "$C05_HOME/config.toml"
sqlite3 "$C05_HOME/rainbow.sqlite3" \
  "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',100,10,21.0,strftime('%s','now'));
   UPDATE stories SET body='A fictional fixture story about the river restoration. Volunteers report the first salmon return in a decade, and what the cleaned waterway could mean for the estuary. The survey of the restored reaches continues through the season.' WHERE id=2;"
step "c05 enqueue summary (near limit)" env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" enqueue summary 2
c05_b_rc=0
c05_b_out=$(env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" worker once 2>&1) || c05_b_rc=$?
if [ "$c05_b_rc" -ne 0 ]; then
  echo "FAIL: c05 near-limit worker run exited $c05_b_rc: $c05_b_out"
  fail=1
fi
if printf '%s' "$c05_b_out" | grep -q "budget_near_limit"; then
  echo "cloud_check: c05 near-limit spend logs budget_near_limit"
else
  echo "FAIL: c05 near-limit output lacks the event: $c05_b_out"
  fail=1
fi
if printf '%s' "$c05_b_out" | grep -q "missing_api_key"; then
  echo "cloud_check: c05 the key-less remote attempt falls back by reason code"
else
  echo "FAIL: c05 near-limit output lacks the key reason: $c05_b_out"
  fail=1
fi

# (C) spend past the cap: budget_exhausted.
sqlite3 "$C05_HOME/rainbow.sqlite3" \
  "UPDATE model_usage SET cost=26.0 WHERE task='summary';
   UPDATE stories SET body='A fictional fixture story about the night train service. The operator confirms the winter schedule keeps the sleeper connection, and what the restored route could mean for regional travel. The timetable review closes at the end of the month.' WHERE id=3;"
step "c05 enqueue summary (cap reached)" env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" enqueue summary 3
c05_c_rc=0
c05_c_out=$(env RAINBOW_HOME="$C05_HOME" "$CLOUD_BIN" worker once 2>&1) || c05_c_rc=$?
if [ "$c05_c_rc" -ne 0 ]; then
  echo "FAIL: c05 exhausted worker run exited $c05_c_rc: $c05_c_out"
  fail=1
fi
if printf '%s' "$c05_c_out" | grep -q "budget_exhausted"; then
  echo "cloud_check: c05 spend past the cap logs budget_exhausted"
else
  echo "FAIL: c05 exhausted output lacks the event: $c05_c_out"
  fail=1
fi

# The C05 eval script runs offline by default (fixture corpus, no API);
# its --live half is C19's bounded live eval with the owner's token.
step "c05 eval script (fixture mode)" python3 scripts/eval_cloud_gist.py

# ---- C07: the cloud config template and the enforced posture ----

# The tracked template (data/config.cloud.toml) is the contract's
# artifact: a known-keys, secret-free cloud config that validates as-is,
# with the model key by env reference only. Unit tests pin it in
# rainbow-config (include_str); here the real binary accepts it.
C07_HOME=$(mktemp -d)
cp data/config.cloud.toml "$C07_HOME/config.toml"
c07_out=$(env RAINBOW_HOME="$C07_HOME" "$CLOUD_BIN" validate) || {
  echo "FAIL: c07 template does not validate: $c07_out"
  fail=1
}
if printf '%s' "$c07_out" | grep -q "allowlisted cloud provider"; then
  echo "cloud_check: c07 template validates and labels the allowlisted provider"
else
  echo "FAIL: c07 validate output lacks the allowlisted provider label: $c07_out"
  fail=1
fi

# The posture refusals name the offending key plainly. Same mutations the
# rainbow-config unit tests cover, on the real binary.
sed 's/summary.strategy = "model"/ask.strategy = "model"/' data/config.cloud.toml \
  > "$C07_HOME/config.toml"
expect_refusal "c07 refuses ask on a model strategy" 'agent.ask.strategy' \
  env RAINBOW_HOME="$C07_HOME" "$CLOUD_BIN" validate
sed 's#https://openrouter.ai/api/v1#https://openrouter.ai.attacker.example/api/v1#' \
  data/config.cloud.toml > "$C07_HOME/config.toml"
expect_refusal "c07 refuses an off-allowlist endpoint" 'model.summary.endpoint' \
  env RAINBOW_HOME="$C07_HOME" "$CLOUD_BIN" validate
printf 'profile = "cloud"\n[feature]\nimages = "on"\n' > "$C07_HOME/config.toml"
expect_refusal "c07 refuses images on" 'feature.images' \
  env RAINBOW_HOME="$C07_HOME" "$CLOUD_BIN" validate

# The unit tests: template validity and the refusal matrix, in both
# builds (the posture check is pure config).
step "c07 config tests" cargo test -p rainbow-config c07_

# ---- C06: the gist pipeline - fetch, summarize, discard, opt-outs ----

# The TDM policy is pure (rainbow-fetch::tdm) and the pipeline is driven
# through an injected fetch seam (rainbow-cli), so both halves run offline;
# the production fetch closure is the guarded fetch_gist_article. The
# key env names are deliberately absurd so nothing can leave the box.
step "c06 tdm unit tests" cargo test -p rainbow-fetch c06_
step "c06 pipeline unit tests" cargo test -p rainbow-cli --features cloud --lib c06_

# Temp-home end-to-end. (A) a fixture story gets its gist and the full
# body is cleared from stories.body and article_texts; (B) an
# ai_optout_domains source is never fetched for gist text (extractive
# only); (C) the guarded fetcher never touches a loopback fixture HTTP
# server - the SSRF guard is not weakened for the pipeline. The fixture
# corpus URLs (fixture.rainbow.local) do not resolve, so the pipeline
# logs its fallback reason and grounds the gist on the feed body; that
# is the documented extractive fallback path, with the model unavailable.
C06_HOME=$(mktemp -d)
cat >"$C06_HOME/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[agent]
summary.strategy = "model"
[fetch]
articles.enabled = "true"
[model]
summary.endpoint = "https://openrouter.ai/api/v1"
summary.model = "deepseek/deepseek-v4.1-flash"
summary.api_key = "env:RAINBOW_C06_E2E_KEY_MUST_BE_UNSET"
[cloud]
ai_optout_domains = "optout.example"
EOF
step "c06 init (fixture corpus)" env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" init

# (A) c06_cloud_discards_full_text
step "c06 lengthen fixture body" sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "UPDATE stories SET body='A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.' WHERE id=1;"
step "c06 enqueue summary" env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" enqueue summary 1
c06_a_rc=0
c06_a_out=$(env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" worker once 2>&1) || c06_a_rc=$?
if [ "$c06_a_rc" -ne 0 ]; then
  echo "FAIL: c06 discard worker run exited $c06_a_rc: $c06_a_out"
  fail=1
fi
# C11: the reason line is a JSON event (no story id; free-text fetch
# errors sanitize to `other`, stable codes survive).
if printf '%s' "$c06_a_out" | grep -q '"event":"gist_grounding_fallback"'; then
  echo "cloud_check: c06 worker logged the gist pipeline fallback reason"
else
  echo "FAIL: c06 worker output lacks the pipeline reason: $c06_a_out"
  fail=1
fi
c06_a_model=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT model FROM story_summaries WHERE story_id=1;")
if [ "$c06_a_model" = "extractive" ]; then
  echo "cloud_check: c06 gist stored (extractive, model unavailable)"
else
  echo "FAIL: c06 summary model is \"$c06_a_model\", want extractive"
  fail=1
fi
c06_a_gist=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT length(body) FROM story_summaries WHERE story_id=1;")
if [ "${c06_a_gist:-0}" -gt 0 ] 2>/dev/null; then
  echo "cloud_check: c06 the gist is stored and non-empty"
else
  echo "FAIL: c06 gist missing or empty (length \"$c06_a_gist\")"
  fail=1
fi
c06_a_timeline=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT timeline FROM story_summaries WHERE story_id=1;")
if [ "$c06_a_timeline" = "[]" ]; then
  echo "cloud_check: c06 the cloud gist is plain (timeline dropped)"
else
  echo "FAIL: c06 timeline is \"$c06_a_timeline\", want []"
  fail=1
fi
c06_a_body=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT length(body) FROM stories WHERE id=1;")
if [ "${c06_a_body:-1}" = "0" ] 2>/dev/null; then
  echo "cloud_check: c06 stories.body is emptied after the gist"
else
  echo "FAIL: c06 stories.body length is \"$c06_a_body\", want 0"
  fail=1
fi
c06_a_articles=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT COUNT(*) FROM article_texts WHERE story_id=1 AND body<>'';")
if [ "$c06_a_articles" = "0" ]; then
  echo "cloud_check: c06 no full article text is retained"
else
  echo "FAIL: c06 retained $c06_a_articles full-text article row(s)"
  fail=1
fi

# (B) c06_optout_source_not_processed: the configured opt-out domain is
# refused before any fetch; the reason is logged and the gist is
# extractive-only from the feed body, which is then cleared.
sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
   VALUES('https://optout.example/story-1','Opt-out fixture story','','A fictional fixture story about the opt-out source. The publisher signals that its full articles are not for AI or text-and-data-mining use, and the pipeline must respect that signal: no full text is fetched for this story, and the gist stays extractive from the feed body the publisher already delivered.','OptOut Fixture (synthetic)','world','en',strftime('%s','now'),3,1,1,0,strftime('%s','now'));"
c06_b_id=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT id FROM stories WHERE url='https://optout.example/story-1';")
step "c06 enqueue summary (opt-out source)" env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" enqueue summary "$c06_b_id"
c06_b_rc=0
c06_b_out=$(env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" worker once 2>&1) || c06_b_rc=$?
if [ "$c06_b_rc" -ne 0 ]; then
  echo "FAIL: c06 opt-out worker run exited $c06_b_rc: $c06_b_out"
  fail=1
fi
if printf '%s' "$c06_b_out" | grep -q "ai_optout_domain"; then
  echo "cloud_check: c06 opt-out source blocked by reason code before any fetch"
else
  echo "FAIL: c06 opt-out worker output lacks the reason: $c06_b_out"
  fail=1
fi
c06_b_model=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT model FROM story_summaries WHERE story_id=$c06_b_id;")
if [ "$c06_b_model" = "extractive" ]; then
  echo "cloud_check: c06 opt-out source gets an extractive-only gist"
else
  echo "FAIL: c06 opt-out summary model is \"$c06_b_model\", want extractive"
  fail=1
fi
c06_b_body=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT length(body) FROM stories WHERE id=$c06_b_id;")
if [ "${c06_b_body:-1}" = "0" ] 2>/dev/null; then
  echo "cloud_check: c06 opt-out story body is cleared too"
else
  echo "FAIL: c06 opt-out story body length is \"$c06_b_body\", want 0"
  fail=1
fi

# (C) the fixture HTTP server the guard must never touch.
mkdir -p "$C06_HOME/fixture-site"
cat >"$C06_HOME/fixture-site/article.html" <<'EOF'
<!doctype html>
<html><head><title>Fictional fixture article</title></head>
<body><article><p>A fictional fixture article about the harbour cleanup.
Volunteers report the first return of the otter to the restored docks in
a decade, and what the cleaned water could mean for the bay. The survey
of the restored berths continues through the season.</p></article></body></html>
EOF
c06_fx_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
python3 -m http.server --directory "$C06_HOME/fixture-site" "$c06_fx_port" \
  >"$C06_HOME/fixture.log" 2>&1 &
c06_fx=$!
sleep 1
sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
   VALUES('http://127.0.0.1:$c06_fx_port/article.html','Loopback fixture story','','A fictional fixture story pointing at the loopback fixture server. The guarded fetcher must refuse it: the SSRF guard fails closed on private and loopback hosts, and the pipeline must not weaken that guard to fetch article text, so the story grounds on its feed body instead.','Fixture Wire (synthetic)','world','en',strftime('%s','now'),3,1,1,0,strftime('%s','now'));"
c06_c_id=$(sqlite3 "$C06_HOME/rainbow.sqlite3" \
  "SELECT id FROM stories WHERE url LIKE 'http://127.0.0.1:%';")
step "c06 enqueue summary (loopback fixture server)" env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" enqueue summary "$c06_c_id"
c06_c_rc=0
c06_c_out=$(env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" worker once 2>&1) || c06_c_rc=$?
if [ "$c06_c_rc" -ne 0 ]; then
  echo "FAIL: c06 loopback worker run exited $c06_c_rc: $c06_c_out"
  fail=1
fi
# C11: the guard's refusal reaches the journal as the JSON fallback event
# (the raw fetch error is free text, so the reason sanitizes to `other`;
# the guard itself is proven by the fixture server staying untouched
# below).
if printf '%s' "$c06_c_out" | grep -q '"event":"gist_grounding_fallback"'; then
  echo "cloud_check: c06 the guard refuses the loopback fixture server"
else
  echo "FAIL: c06 loopback worker output lacks the refusal: $c06_c_out"
  fail=1
fi
if grep -q "GET" "$C06_HOME/fixture.log"; then
  echo "FAIL: c06 the fixture server saw a request (see $C06_HOME/fixture.log)"
  fail=1
else
  echo "cloud_check: c06 the fixture server saw zero requests"
fi
kill "$c06_fx" 2>/dev/null || true
wait "$c06_fx" 2>/dev/null || true

# The cloud story page still serves the gist (and never the body); the
# serve half runs last so its background job worker can never race the
# `worker once` runs above for the enqueued jobs. (The C02 expect_body
# helper is bound to the C02 server's $port, so these two checks curl
# $c06_port directly.)
c06_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
env RAINBOW_HOME="$C06_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c06_port" >"$C06_HOME/serve.log" 2>&1 &
c06_srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c06_port/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: c06 serve did not start (see $C06_HOME/serve.log)"
  fail=1
else
  for c06_needle in 'The gist' 'Moon landing anniversary'; do
    if curl -fsS "http://127.0.0.1:$c06_port/story/1" | grep -qF "$c06_needle"; then
      echo "cloud_check: c06 story page carries \"$c06_needle\""
    else
      echo "FAIL: c06 story page missing \"$c06_needle\""
      fail=1
    fi
  done
fi
kill "$c06_srv" 2>/dev/null || true
wait "$c06_srv" 2>/dev/null || true

# ---- C08: the sealed render cache and the CDN cache headers ----

# The sealed cache (cloud build only) renders each public page once per
# window and serves byte-identical bytes with a strong ETag and the
# window contract (cloud-plan.md §3.2). The checks run against a fresh
# home: the fixture story starts unsealed (body stored, no gist - the
# pre-pipeline state) and is then sealed the way the C06 pipeline leaves
# it (gist stored, body cleared in the same transaction), which is the
# only state a story page may be cached in.
C08_HOME=$(mktemp -d)
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n' > "$C08_HOME/config.toml"
step "c08 init (fixture corpus)" env RAINBOW_HOME="$C08_HOME" "$CLOUD_BIN" init
c08_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
env RAINBOW_HOME="$C08_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c08_port" >"$C08_HOME/serve.log" 2>&1 &
c08_srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c08_port/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: c08 serve did not start (see $C08_HOME/serve.log)"
  fail=1
fi

# Header/body helpers bound to the C08 server (the C02 helpers are bound
# to the C02 server's $port). Extra curl arguments pass through.
# One retry when curl returns nothing (a transient runner hiccup once
# failed the /topics window-contract check in CI while the same binary
# passed every other /topics assertion and locally repeated cleanly).
c08_headers() {
  local out
  out=$(curl -sS -o /dev/null -D - "http://127.0.0.1:$c08_port$1" "${@:2}" 2>/dev/null)
  if [ -z "$out" ]; then
    out=$(curl -sS -o /dev/null -D - "http://127.0.0.1:$c08_port$1" "${@:2}" 2>/dev/null)
  fi
  printf '%s' "$out"
}
c08_hash() { curl -sS "http://127.0.0.1:$c08_port$1" | sha256sum | cut -d' ' -f1; }

# 1. The unsealed story page is never cached: the fixture story still
# carries its body and has no gist (the pre-pipeline state), so it
# renders fresh under the default no-cache with no validator (C08 card:
# story pages are cached only after the gist is stored and the body
# cleared; sealed bytes must never carry a pre-gist body snapshot).
if c08_headers /story/1 | grep -qi '^cache-control: no-cache' \
  && ! c08_headers /story/1 | grep -qi '^etag:'; then
  echo "cloud_check: c08 unsealed story page is not cached"
else
  echo "FAIL: c08 unsealed story page must stay no-cache without an ETag"
  fail=1
fi

# 2. Seal story 1 the way the C06 pipeline leaves it (gist stored, body
# cleared in the same transaction).
sqlite3 "$C08_HOME/rainbow.sqlite3" \
  "INSERT OR REPLACE INTO story_summaries
     (story_id, revision, body, model, citations, timeline, sentence_citations, created)
   VALUES (1, 1, 'Fixture gist: researchers revisit archived lunar samples.',
           'extractive', '[]', '[]', '[]', 0);
   UPDATE stories SET body='' WHERE id=1;"

# 3. The cache is observable: the first sealed request renders (miss),
# the next is served from the cache (hit). The diagnostic header never
# carries content.
c08_first=$(c08_headers /feed | tr -d '\r' | awk -F': ' 'tolower($1)=="x-rainbow-cache" {print $2; exit}')
c08_second=$(c08_headers /feed | tr -d '\r' | awk -F': ' 'tolower($1)=="x-rainbow-cache" {print $2; exit}')
if [ "$c08_first" = "miss" ] && [ "$c08_second" = "hit" ]; then
  echo "cloud_check: c08 the feed goes miss -> hit within the window"
else
  echo "FAIL: c08 feed cache states were \"$c08_first\" then \"$c08_second\", want miss then hit"
  fail=1
fi

# 4. Same window, same bytes: two requests to each cacheable page are
# byte-identical (the miss-rendered page and the cached page included).
c08_ok=1
for c08_path in / /feed "/feed?topic=science" /story/1 /topics /about /privacy; do
  a=$(c08_hash "$c08_path")
  b=$(c08_hash "$c08_path")
  if [ "$a" != "$b" ]; then
    echo "FAIL: c08 $c08_path differs between requests in the same window"
    fail=1
    c08_ok=0
  fi
done
if [ "$c08_ok" -eq 1 ]; then
  echo "cloud_check: c08 same window, byte-identical pages (/ /feed ?topic= /story/1 /topics /about /privacy)"
fi

# 5. The window contract on the wire: public, max-age=window,
# stale-while-revalidate=2*window (default window 300 s).
for c08_path in /feed /story/1 /topics /about /privacy; do
  if c08_headers "$c08_path" | tr -d '\r' | grep -qi '^cache-control: public, max-age=300, stale-while-revalidate=600$'; then
    echo "cloud_check: c08 $c08_path carries the window contract"
  else
    echo "FAIL: c08 $c08_path missing the window Cache-Control"
    fail=1
  fi
done

# 6. The ETag is a strong hash of the bytes and validates: a matching
# If-None-Match is a 304 with no body, a mismatching one a full 200.
c08_etag=$(c08_headers /feed | tr -d '\r' | awk -F': ' 'tolower($1)=="etag" {print $2; exit}')
if [ -n "$c08_etag" ] && printf '%s' "$c08_etag" | grep -Eq '^"[0-9a-f]{64}"$'; then
  echo "cloud_check: c08 the ETag is a quoted SHA-256 of the bytes"
else
  echo "FAIL: c08 ETag is not a strong SHA-256 hash: \"$c08_etag\""
  fail=1
fi
c08_code=$(curl -sS -o /dev/null -w '%{http_code}' -H "If-None-Match: $c08_etag" "http://127.0.0.1:$c08_port/feed")
if [ "$c08_code" = "304" ]; then
  echo "cloud_check: c08 If-None-Match is a 304"
else
  echo "FAIL: c08 If-None-Match returned $c08_code, want 304"
  fail=1
fi
c08_code=$(curl -sS -o /dev/null -w '%{http_code}' -H 'If-None-Match: "deadbeef"' "http://127.0.0.1:$c08_port/feed")
if [ "$c08_code" = "200" ]; then
  echo "cloud_check: c08 a mismatching validator is a full 200"
else
  echo "FAIL: c08 mismatching validator returned $c08_code, want 200"
  fail=1
fi

# 7. Search and health are never cached; the hashed asset keeps its
# immutable headers; the origin never compresses (the edge does).
c08_uncached=1
for c08_path in /search "/search?q=moon" /healthz; do
  if c08_headers "$c08_path" | grep -qi '^cache-control: public' \
    || c08_headers "$c08_path" | grep -qi '^etag:'; then
    echo "FAIL: c08 $c08_path must not be cached"
    fail=1
    c08_uncached=0
  fi
done
if [ "$c08_uncached" -eq 1 ]; then
  echo "cloud_check: c08 search and health stay uncached"
fi
if c08_headers /assets/ui.css | tr -d '\r' | grep -qi '^cache-control: public, max-age=31536000, immutable$'; then
  echo "cloud_check: c08 the hashed asset keeps its immutable headers"
else
  echo "FAIL: c08 /assets/ui.css lost its immutable headers"
  fail=1
fi
if c08_headers /feed -H 'Accept-Encoding: gzip' | grep -qi '^content-encoding:'; then
  echo "FAIL: c08 the origin compressed a response (the edge does it)"
  fail=1
else
  echo "cloud_check: c08 the origin never compresses"
fi

# 8. No cookie on any cached page (plan invariant: no cookies ever).
c08_cookie=1
for c08_path in /feed /story/1 /topics /about; do
  if c08_headers "$c08_path" | grep -qi '^set-cookie:'; then
    echo "FAIL: c08 $c08_path sets a cookie"
    fail=1
    c08_cookie=0
  fi
done
if [ "$c08_cookie" -eq 1 ]; then
  echo "cloud_check: c08 no cached page sets a cookie"
fi

# 9. The unit and HTTP test halves of the C08 contract.
step "c08 cache unit tests" cargo test -p rainbow-cli --features cloud --lib c08_
step "c08 HTTP tests" cargo test -p rainbow-cli --features cloud --test cloud_http c08_

# 10. Benchmark (recorded, not asserted - C21 owns the budgets): p95 of
# the origin render (cache miss) and of the cached hit. 60 distinct
# sealed story pages are seeded first; each first request renders, each
# repeat is served from the bounded cache.
sqlite3 "$C08_HOME/rainbow.sqlite3" <<'SQL'
DELETE FROM stories WHERE id BETWEEN 1000 AND 1059;
DELETE FROM story_summaries WHERE story_id BETWEEN 1000 AND 1059;
SQL
for i in $(seq 0 59); do
  id=$((1000 + i))
  sqlite3 "$C08_HOME/rainbow.sqlite3" \
    "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
     VALUES($id,'https://fixture.invalid/bench-$i','Bench fixture story $i','','','Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,1760000000);
     INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,sentence_citations,created)
     VALUES($id,1,'Bench fixture gist: the sealed cache stays bounded.','extractive','[]','[]','[]',1760000000);"
done
c08_bench=$(python3 - "$c08_port" <<'PYEOF'
import http.client
import sys
import time

port = int(sys.argv[1])


def req(path):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    start = time.perf_counter()
    conn.request("GET", path)
    resp = conn.getresponse()
    resp.read()
    ms = (time.perf_counter() - start) * 1000
    conn.close()
    return ms


def p95(samples):
    samples = sorted(samples)
    return samples[min(len(samples) - 1, int(len(samples) * 0.95))]


paths = [f"/story/{1000 + i}" for i in range(60)]
misses = [req(p) for p in paths]  # each first request renders
hits = [req(p) for p in paths]  # each repeat is a cache hit
print(f"render_p95={p95(misses):.2f}ms hit_p95={p95(hits):.2f}ms")
PYEOF
)
echo "cloud_check: c08 benchmark $c08_bench"

kill "$c08_srv" 2>/dev/null || true
wait "$c08_srv" 2>/dev/null || true

# ---- C09: the read-only HTTP boundary, the security headers, the rate
# limits and the custom error pages (cloud-plan.md §4) ----

# A fresh server for the whole section (fresh rate buckets, and the C02
# server long gone by here).
C09_HOME=$(mktemp -d)
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n' > "$C09_HOME/config.toml"
step "c09 init (fixture corpus)" env RAINBOW_HOME="$C09_HOME" "$CLOUD_BIN" init
c09_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
env RAINBOW_HOME="$C09_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c09_port" >"$C09_HOME/serve.log" 2>&1 &
c09_srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c09_port/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: c09 serve did not start (see $C09_HOME/serve.log)"
  fail=1
fi

# 1. The method gate: every method that is not GET/HEAD is a 405 with the
# Allow list, on live routes and removed mutation routes alike - never
# silently allowed, no plain-text refusal.
for c09_meth in POST OPTIONS PUT DELETE PATCH TRACE; do
  c09_hdr=$(curl -sS -o /dev/null -D - -X "$c09_meth" "http://127.0.0.1:$c09_port/feed" | tr -d '\r')
  c09_code=$(printf '%s' "$c09_hdr" | head -1 | awk '{print $2}')
  c09_allow=$(printf '%s' "$c09_hdr" | grep -i '^allow: ' | cut -d' ' -f2-)
  if [ "$c09_code" = "405" ] && [ "$c09_allow" = "GET, HEAD" ]; then
    echo "cloud_check: c09 $c09_meth /feed is a 405 with Allow: GET, HEAD"
  else
    echo "FAIL: c09 $c09_meth /feed -> $c09_code (allow \"$c09_allow\"), want 405 with Allow: GET, HEAD"
    fail=1
  fi
done
# A request body is refused, never parsed (curl sends the body with
# Content-Length via --data; -X GET keeps the verb).
c09_code=$(curl -sS -o /dev/null -w '%{http_code}' -X GET --data 'hello' "http://127.0.0.1:$c09_port/feed")
if [ "$c09_code" = "400" ]; then
  echo "cloud_check: c09 a GET with a body is refused"
else
  echo "FAIL: c09 GET with a body -> $c09_code, want 400"
  fail=1
fi

# 2. The security headers on every response class: pages, assets, 404s
# and 405s. Static constants (the sealed pages keep their byte-identity,
# C08) and no Server or version header anywhere. /search stays out of
# this list: its bucket is the burst subject of check 3 (the HTTP tests
# cover its headers).
c09_headers_ok() {
  local path="$1" hdr
  hdr=$(curl -sS -o /dev/null -D - "http://127.0.0.1:$c09_port$path" | tr -d '\r')
  printf '%s' "$hdr" | grep -qi "^content-security-policy: default-src 'self'; script-src 'self'" || return 1
  printf '%s' "$hdr" | grep -qi "^content-security-policy:.*frame-ancestors 'none'" || return 1
  printf '%s' "$hdr" | grep -qi "^content-security-policy:.*unsafe-inline" && return 1
  printf '%s' "$hdr" | grep -qi "^strict-transport-security: max-age=31536000; includeSubDomains" || return 1
  printf '%s' "$hdr" | grep -qi "^x-content-type-options: nosniff" || return 1
  printf '%s' "$hdr" | grep -qi "^referrer-policy: no-referrer" || return 1
  printf '%s' "$hdr" | grep -qi "^permissions-policy: camera=(), microphone=(), geolocation=()" || return 1
  printf '%s' "$hdr" | grep -qi "^cross-origin-opener-policy: same-origin" || return 1
  printf '%s' "$hdr" | grep -qi "^cross-origin-resource-policy: same-origin" || return 1
  printf '%s' "$hdr" | grep -qi '^server: ' && return 1
  return 0
}
for c09_path in / /feed /story/1 /topics /about /assets/ui.css /assets/boot.js /nope; do
  if c09_headers_ok "$c09_path"; then
    echo "cloud_check: c09 $c09_path carries the full security header set"
  else
    echo "FAIL: c09 $c09_path missing a security header (or leaks Server)"
    fail=1
  fi
done
c09_hdr=$(curl -sS -o /dev/null -D - -X POST "http://127.0.0.1:$c09_port/feed" | tr -d '\r')
if printf '%s' "$c09_hdr" | grep -qi "^content-security-policy:" \
  && printf '%s' "$c09_hdr" | grep -qi "^strict-transport-security:" \
  && ! printf '%s' "$c09_hdr" | grep -qi '^server: '; then
  echo "cloud_check: c09 the 405 page carries the security headers"
else
  echo "FAIL: c09 the 405 page is missing security headers"
  fail=1
fi

# 3. The token-bucket rate limits: the default /search allowance is 30
# requests per minute per client, the catch-all is 600. Nothing has
# touched the search bucket yet, so 40 /search requests in one burst:
# the first 30 are 200, the burst ends refused, and other routes keep
# answering.
c09_args=""
for _ in $(seq 1 40); do
  c09_args="$c09_args -o /dev/null http://127.0.0.1:$c09_port/search?q=moon"
done
# One curl process, 40 sequential requests (each with its own /dev/null
# sink so only the codes reach stdout): the burst stays well inside one
# refill tick (0.5 tokens/s), so the boundary is exact.
c09_codes=$(curl -sS -w '%{http_code}\n' $c09_args)
c09_first30=$(printf '%s\n' "$c09_codes" | head -30 | sort -u)
c09_last=$(printf '%s\n' "$c09_codes" | tail -1)
c09_429s=$(printf '%s\n' "$c09_codes" | grep -c '^429$' || true)
if [ "$c09_first30" = "200" ] && [ "$c09_last" = "429" ] && [ "$c09_429s" -ge 5 ]; then
  echo "cloud_check: c09 the /search bucket allows 30, then refuses ($c09_429s x 429)"
else
  echo "FAIL: c09 /search burst: first30=\"$c09_first30\" last=$c09_last 429s=$c09_429s, want 30x200 then 429s"
  fail=1
fi
# The refused request is the custom page: Retry-After, no trace, and the
# security headers; other routes answer from untouched buckets.
c09_429_hdr=$(curl -sS -o "$C09_HOME/429.html" -D - "http://127.0.0.1:$c09_port/search?q=moon" | tr -d '\r')
if printf '%s' "$c09_429_hdr" | grep -qi '^retry-after: ' \
  && grep -q 'Too many requests' "$C09_HOME/429.html" \
  && ! grep -q -e '\.rs' -e '/home' -e 'stack' -e 'panic' "$C09_HOME/429.html"; then
  echo "cloud_check: c09 the 429 is the custom page with Retry-After and no trace"
else
  echo "FAIL: c09 the 429 page is wrong or carries a trace"
  fail=1
fi
c09_code=$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$c09_port/feed")
if [ "$c09_code" = "200" ]; then
  echo "cloud_check: c09 the catch-all bucket leaves other routes answering"
else
  echo "FAIL: c09 /feed after the search burst -> $c09_code, want 200"
  fail=1
fi

# 4. The custom error pages: 404 and 405 carry no stack trace, no path
# and no internals - just the heading, one plain sentence, the way back.
c09_err_ok=1
c09_code=$(curl -sS -o "$C09_HOME/404.html" -w '%{http_code}' "http://127.0.0.1:$c09_port/nope")
if [ "$c09_code" != "404" ]; then
  echo "FAIL: c09 /nope -> $c09_code, want 404"
  fail=1
  c09_err_ok=0
fi
for c09_needle in 'Back to the feed' 'Not found'; do
  grep -qF "$c09_needle" "$C09_HOME/404.html" || { echo "FAIL: c09 404 page missing \"$c09_needle\""; fail=1; c09_err_ok=0; }
done
if grep -q -e '\.rs' -e '/home' -e 'stack' -e 'panic' -e 'RUST_BACKTRACE' "$C09_HOME/404.html"; then
  echo "FAIL: c09 the 404 page carries a trace or a path"
  fail=1
  c09_err_ok=0
fi
c09_code=$(curl -sS -o "$C09_HOME/405.html" -w '%{http_code}' -X POST "http://127.0.0.1:$c09_port/feed")
if [ "$c09_code" != "405" ]; then
  echo "FAIL: c09 POST /feed -> $c09_code, want 405"
  fail=1
  c09_err_ok=0
fi
for c09_needle in 'Back to the feed' 'Method not allowed'; do
  grep -qF "$c09_needle" "$C09_HOME/405.html" || { echo "FAIL: c09 405 page missing \"$c09_needle\""; fail=1; c09_err_ok=0; }
done
if grep -q -e '\.rs' -e '/home' -e 'stack' -e 'panic' -e 'RUST_BACKTRACE' "$C09_HOME/405.html"; then
  echo "FAIL: c09 the 405 page carries a trace or a path"
  fail=1
  c09_err_ok=0
fi
if [ "$c09_err_ok" -eq 1 ]; then
  echo "cloud_check: c09 the 404/405 pages are custom, trace-free"
fi

# 5. The sealed cache keeps its byte-identity under the new headers: the
# security header set is identical on the miss-render and the cached hit
# (the headers are static constants, nothing per-request). /about is
# cached under other keys by check 2, but the query is part of the cache
# key, so ?x=c09 is a fresh miss first, then the hit.
c09_sec_lines() {
  curl -sS -o /dev/null -D - "http://127.0.0.1:$c09_port$1" | tr -d '\r' \
    | grep -iE '^(content-security-policy|strict-transport-security|x-content-type-options|referrer-policy|permissions-policy|cross-origin-opener-policy|cross-origin-resource-policy):' | sort
}
if [ "$(c09_sec_lines '/about?x=c09')" = "$(c09_sec_lines '/about?x=c09')" ]; then
  echo "cloud_check: c09 the security headers are identical on the miss and the cached hit"
else
  echo "FAIL: c09 the security headers vary between the miss and the cached hit"
  fail=1
fi

# 6. The unit and HTTP test halves of the C09 contract, and the real
# Chrome CSP check (skips cleanly only where Chrome/websockets are
# absent; here the cloud binary is built, so it runs).
step "c09 config tests" cargo test -p rainbow-config c09_
step "c09 cli unit tests" cargo test -p rainbow-cli --features cloud --lib c09_
step "c09 HTTP tests" cargo test -p rainbow-cli --features cloud --test cloud_http c09_
step "c09 CSP browser check (real Chrome)" python3 scripts/csp_browser_check.py

kill "$c09_srv" 2>/dev/null || true
wait "$c09_srv" 2>/dev/null || true

# ---- C10: the admin plane (loopback-only listener), the minimal public
# health probe, the owner's numbers on the admin stats and the admin CLI
# (cloud-plan.md §3.5, §9) ----

C10_HOME=$(mktemp -d)
C10_HOME2=$(mktemp -d)
free_port() {
  python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()'
}
c10_port=$(free_port)
c10_admin_port=$(free_port)
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n[cloud]\nadmin_port = "%s"\n' "$c10_admin_port" > "$C10_HOME/config.toml"
step "c10 init (fixture corpus)" env RAINBOW_HOME="$C10_HOME" "$CLOUD_BIN" init
# Seed the numbers the admin stats must show: month-to-date spend at 84%
# of the $25/month cap (owner decision 2027-01-01) and one story awaiting
# a model gist (the backlog the cap would block).
python3 - "$C10_HOME/rainbow.sqlite3" <<'PYEOF'
import sqlite3, sys, time
conn = sqlite3.connect(sys.argv[1])
now = int(time.time())
conn.execute(
    "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',1200,80,21.0,?)",
    (now,),
)
conn.execute(
    "INSERT INTO stories(url,title,source,topic,body,significance,revision,published,created) VALUES('https://example.invalid/c10','C10 seed','C10 Test Wire','world',?,5,1,?,?)",
    ("x" * 200, now, now),
)
conn.commit()
PYEOF
env RAINBOW_HOME="$C10_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c10_port" >"$C10_HOME/serve.log" 2>&1 &
c10_srv=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c10_port/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: c10 serve did not start (see $C10_HOME/serve.log)"
  fail=1
fi

# 1. The public health probe is minimal: exactly {"ok":true,"version":...}
# as JSON, no DB/budget/path details (cloud-plan.md §3.5).
c10_hz=$(curl -sS "http://127.0.0.1:$c10_port/healthz")
c10_hz_ct=$(curl -sS -o /dev/null -w '%{content_type}' "http://127.0.0.1:$c10_port/healthz")
if printf '%s' "$c10_hz" | python3 -c '
import json, sys
v = json.loads(sys.stdin.read())
assert set(v) == {"ok", "version"}, v
assert v["ok"] is True, v
assert isinstance(v["version"], str) and v["version"], v
blob = json.dumps(v)
for banned in ("sqlite", "budget", "db", "/", "127.0.0.1", "home"):
    assert banned not in blob, f"healthz carries {banned}: {blob}"
'; then
  echo "cloud_check: c10 /healthz is the minimal ok+version JSON"
else
  echo "FAIL: c10 /healthz is not the minimal JSON ($c10_hz)"
  fail=1
fi
case "$c10_hz_ct" in
  application/json*) echo "cloud_check: c10 /healthz answers application/json" ;;
  *) echo "FAIL: c10 /healthz content-type is \"$c10_hz_ct\""; fail=1 ;;
esac

# 2. The public port keeps /stats removed and never registers the admin
# surface (C01/C02 compiled it out; C10 keeps it that way). (expect_status
# targets the C01 server's $port, so this section checks with curl.)
c10_public_ok=1
for c10_path in /stats /admin/stats /admin/readyz /admin/metrics; do
  c10_code=$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$c10_port$c10_path")
  if [ "$c10_code" != "404" ]; then
    echo "FAIL: c10 public $c10_path -> $c10_code, want 404"
    fail=1; c10_public_ok=0
  fi
done
if [ "$c10_public_ok" -eq 1 ]; then
  echo "cloud_check: c10 the public port keeps /stats and the admin paths 404"
fi

# 3. The admin plane answers on its own loopback port, with the owner's
# numbers: month spend vs the $25 cap, percent used, the backlog, and no
# reader data anywhere.
c10_stats=$(curl -sS "http://127.0.0.1:$c10_admin_port/admin/stats")
printf '%s' "$c10_stats" | python3 -c '
import json, sys
v = json.loads(sys.stdin.read())
b = v["budget"]
assert b["month_spend_usd"] == 21.0, b
assert b["monthly_cap_usd"] == 25.0, b
assert b["percent_used"] == 84.0, b
assert b["state"] == "near_limit", b
assert b["gist_backlog"] == 1, b
assert v["assets"] == 0, "the cloud has no images"
assert v["db_bytes"] > 0
assert isinstance(v["uptime_secs"], int)
assert isinstance(v["version"], str) and v["version"]
assert isinstance(v["routes"], list)
assert isinstance(v["cache"]["hit_ratio_percent"], int)
assert isinstance(v["jobs"]["queued"], int)
assert isinstance(v["provider"]["month_calls"], int)
assert isinstance(v["recent_errors"], list)
assert v["last_ingest"] is not None
blob = json.dumps(v)
for banned in ("127.0.0.1", "0.0.0.0", "sqlite", "/home", "example.invalid"):
    assert banned not in blob, f"stats carry {banned}"
' && echo "cloud_check: c10 /admin/stats carries the owner numbers and no reader data" \
  || { echo "FAIL: c10 /admin/stats ($c10_stats)"; fail=1; }

# 4. Readiness and the Prometheus scrape answer on the admin port.
c10_ready=$(curl -sS "http://127.0.0.1:$c10_admin_port/admin/readyz")
if printf '%s' "$c10_ready" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["ok"] is True, v'; then
  echo "cloud_check: c10 /admin/readyz reports ok"
else
  echo "FAIL: c10 /admin/readyz ($c10_ready)"; fail=1
fi
c10_metrics=$(curl -sS "http://127.0.0.1:$c10_admin_port/admin/metrics")
c10_metrics_ct=$(curl -sS -o /dev/null -w '%{content_type}' "http://127.0.0.1:$c10_admin_port/admin/metrics")
if printf '%s' "$c10_metrics" | grep -qF 'rainbow_budget_month_spend_usd 21' \
  && printf '%s' "$c10_metrics" | grep -qF 'rainbow_gist_backlog 1' \
  && printf '%s' "$c10_metrics" | grep -qF 'rainbow_uptime_seconds'; then
  echo "cloud_check: c10 /admin/metrics is Prometheus text with the numbers"
else
  echo "FAIL: c10 /admin/metrics ($c10_metrics)"; fail=1
fi
case "$c10_metrics_ct" in
  text/plain*) echo "cloud_check: c10 /admin/metrics answers text/plain" ;;
  *) echo "FAIL: c10 /admin/metrics content-type is \"$c10_metrics_ct\""; fail=1 ;;
esac

# 5. The admin listener is bound to loopback only: the LISTEN entry for
# the admin port is 0100007F (127.0.0.1) in /proc/net/tcp, never 0.0.0.0.
if [ -r /proc/net/tcp ]; then
  if python3 - "$c10_admin_port" <<'PYEOF'
import sys
port = int(sys.argv[1])
found = []
for line in open("/proc/net/tcp").read().splitlines()[1:]:
    f = line.split()
    if len(f) >= 4 and f[3] == "0A" and f[1].endswith(":%04X" % port):
        found.append(f[1])
assert found, "the admin port is not listening"
assert all(a.startswith("0100007F:") for a in found), f"not loopback: {found}"
PYEOF
  then
    echo "cloud_check: c10 the admin port listens on 127.0.0.1 only"
  else
    echo "FAIL: c10 the admin port is not loopback-bound"
    fail=1
  fi
else
  echo "cloud_check: c10 /proc/net/tcp unavailable; the loopback pin runs in the Rust tests"
fi

kill "$c10_srv" 2>/dev/null || true
wait "$c10_srv" 2>/dev/null || true

# 6. With RAINBOW_ADMIN_TOKEN set, every admin endpoint demands it, and
# the token never reaches the log.
c10_port2=$(free_port)
c10_admin_port2=$(free_port)
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n[cloud]\nadmin_port = "%s"\n' "$c10_admin_port2" > "$C10_HOME2/config.toml"
step "c10 init (token home)" env RAINBOW_HOME="$C10_HOME2" "$CLOUD_BIN" init
# A synthetic value for the check; never a real secret anywhere.
c10_token="c10-check-token-not-a-secret"
env RAINBOW_HOME="$C10_HOME2" RAINBOW_ADMIN_TOKEN="$c10_token" "$CLOUD_BIN" serve "127.0.0.1:$c10_port2" >"$C10_HOME2/serve.log" 2>&1 &
c10_srv2=$!
up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c10_port2/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  echo "FAIL: c10 token serve did not start (see $C10_HOME2/serve.log)"
  fail=1
fi
c10_token_ok=1
for c10_path in /admin/stats /admin/readyz /admin/metrics; do
  c10_code=$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$c10_admin_port2$c10_path")
  if [ "$c10_code" != "401" ]; then
    echo "FAIL: c10 $c10_path without a token -> $c10_code, want 401"; fail=1; c10_token_ok=0
  fi
  c10_code=$(curl -sS -o /dev/null -w '%{http_code}' -H "x-rainbow-admin-token: wrong-token" "http://127.0.0.1:$c10_admin_port2$c10_path")
  if [ "$c10_code" != "401" ]; then
    echo "FAIL: c10 $c10_path with a wrong token -> $c10_code, want 401"; fail=1; c10_token_ok=0
  fi
  c10_code=$(curl -sS -o /dev/null -w '%{http_code}' -H "x-rainbow-admin-token: $c10_token" "http://127.0.0.1:$c10_admin_port2$c10_path")
  if [ "$c10_code" != "200" ]; then
    echo "FAIL: c10 $c10_path with the token -> $c10_code, want 200"; fail=1; c10_token_ok=0
  fi
done
if grep -qF "$c10_token" "$C10_HOME2/serve.log"; then
  echo "FAIL: c10 the admin token reached the serve log"
  fail=1; c10_token_ok=0
fi
if [ "$c10_token_ok" -eq 1 ]; then
  echo "cloud_check: c10 the admin token gates every endpoint and never reaches the log"
fi

kill "$c10_srv2" 2>/dev/null || true
wait "$c10_srv2" 2>/dev/null || true

# 7. The CLI prints the human summary from the local DB (works over SSH),
# and an unknown subcommand is a usage error.
c10_cli=$(env RAINBOW_HOME="$C10_HOME" "$CLOUD_BIN" admin stats)
c10_cli_ok=1
for c10_needle in 'month spend $21.00 of $25.00 cap (84.0% used)' 'state near_limit' 'backlog awaiting a model gist: 1' 'assets: 0' 'last ingest:' 'admin port'; do
  if ! printf '%s' "$c10_cli" | grep -qF "$c10_needle"; then
    echo "FAIL: c10 admin stats CLI missing \"$c10_needle\": $c10_cli"
    fail=1; c10_cli_ok=0
  fi
done
c10_rc=0
env RAINBOW_HOME="$C10_HOME" "$CLOUD_BIN" admin nope >/dev/null 2>&1 || c10_rc=$?
if [ "$c10_rc" -eq 0 ]; then
  echo "FAIL: c10 admin with an unknown subcommand exits 0"
  fail=1; c10_cli_ok=0
fi
if [ "$c10_cli_ok" -eq 1 ]; then
  echo "cloud_check: c10 the admin stats CLI prints the summary and refuses unknown subcommands"
fi

# 8. The unit and HTTP test halves of the C10 contract.
step "c10 admin unit tests" cargo test -p rainbow-cli --features cloud --lib c10_
step "c10 HTTP tests" cargo test -p rainbow-cli --features cloud --test cloud_http c10_

# ---- C11: the privacy-safe log posture and the bounded metrics rollups
# (cloud-plan.md §9) ----

C11_HOME=$(mktemp -d)
C11_HOME2=$(mktemp -d)
c11_port=$(free_port)
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n[cloud]\nlog_level = "debug"\n' > "$C11_HOME/config.toml"
step "c11 init (fixture corpus)" env RAINBOW_HOME="$C11_HOME" "$CLOUD_BIN" init
# The log stream is stderr; stdout keeps the local-style plain lines (the
# scheduler and the shutdown drain), so capture them apart.
env RAINBOW_HOME="$C11_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c11_port" >"$C11_HOME/serve.out" 2>"$C11_HOME/serve.log" &
c11_srv=$!
c11_up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c11_port/healthz"; then c11_up=1; break; fi
  sleep 0.1
done
if [ "$c11_up" -ne 1 ]; then
  echo "FAIL: c11 serve did not start (see $C11_HOME/serve.log)"
  fail=1
fi

# A spread of the surfaces where a careless access log would leak: a page,
# a sealed story, the first static asset (sampled 1-in-100, position 1
# logs), a query with a custom user agent, a 404 and a 405.
curl -fsS -o /dev/null "http://127.0.0.1:$c11_port/feed" || fail=1
curl -fsS -o /dev/null "http://127.0.0.1:$c11_port/story/1" || fail=1
curl -fsS -o /dev/null "http://127.0.0.1:$c11_port/assets/ui.css" || fail=1
curl -fsS -o /dev/null -H 'User-Agent: c11-secret-agent/1.0' "http://127.0.0.1:$c11_port/search?q=moon&x=1" || fail=1
curl -fsS -o /dev/null "http://127.0.0.1:$c11_port/definitely-not-here" || true
curl -fsS -o /dev/null -X POST "http://127.0.0.1:$c11_port/feed" || true

# 1. Every stderr line is one JSON object from the closed field allowlist,
# carrying ts/level/event; request lines carry route+status; and nothing
# reader-side (query, user agent, header, IP) reaches the journal.
c11_log_ok=1
if ! python3 - "$C11_HOME/serve.log" <<'PYEOF'
import json, re, sys
text = open(sys.argv[1]).read()
lines = [l for l in text.splitlines() if l.strip()]
assert lines, "the log stream is silent"
keys = {"ts","level","event","route","status","duration_ms","bytes","cache",
        "reason","month_spend_usd","monthly_cap_usd","percent_used","port"}
requests = 0
for line in lines:
    v = json.loads(line)
    assert isinstance(v, dict), f"not an object: {line}"
    extra = set(v) - keys
    assert not extra, f"keys outside the allowlist: {extra}: {line}"
    assert {"ts","level","event"} <= set(v), f"missing ts/level/event: {line}"
    if v["event"] == "request":
        requests += 1
        assert isinstance(v.get("route"), str), f"request without route: {line}"
        assert isinstance(v.get("status"), int), f"request without status: {line}"
assert requests >= 5, f"the served requests did not log ({requests} lines)"
# No reader-side echo: query text, user agent, dotted-quad address.
for banned in ("q=moon", "x=1", "c11-secret-agent", "User-Agent", "127.0.0.1"):
    assert banned not in text, f"the log leaks {banned}"
assert not re.search(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b", text), "an IP-like address in the log"
PYEOF
then
  echo "FAIL: c11 the log stream is not JSON-allowlisted and redacted"
  fail=1; c11_log_ok=0
fi
if [ "$c11_log_ok" -eq 1 ]; then
  echo "cloud_check: c11 every log line is JSON from the closed allowlist, with no query, user agent or IP"
fi

# 2. The startup event carries the port only - never the bind address.
c11_start=$(grep -c '"event":"serve_start"' "$C11_HOME/serve.log" || true)
if [ "$c11_start" -eq 1 ] && grep '"event":"serve_start"' "$C11_HOME/serve.log" | grep -q '"port"'; then
  echo "cloud_check: c11 serve_start carries the port and no address"
else
  echo "FAIL: c11 serve_start missing or wrong ($c11_start)"; fail=1
fi

# 3. Graceful shutdown rolls the day's metrics into ops_metrics, bounded
# and aggregate-only; admin stats then shows them from the local DB.
kill -TERM "$c11_srv" 2>/dev/null || true
wait "$c11_srv" 2>/dev/null || true
c11_db_ok=1
if ! python3 - "$C11_HOME/rainbow.sqlite3" <<'PYEOF'
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
feed = conn.execute("SELECT SUM(requests) FROM ops_metrics WHERE route='/feed'").fetchone()[0]
assert feed and feed >= 2, f"the feed did not roll up ({feed})"
story = conn.execute("SELECT requests FROM ops_metrics WHERE route='/story/{id}'").fetchone()
assert story and story[0] >= 1, f"the sealed story did not roll up under its collapsed label ({story})"
nope = conn.execute("SELECT requests FROM ops_metrics WHERE route='/definitely-not-here'").fetchone()
assert nope and nope[0] >= 1, f"the 404 did not roll up ({nope})"
for (route,) in conn.execute("SELECT route FROM ops_metrics"):
    assert "?" not in route and "moon" not in route, f"a rollup row carries reader data: {route}"
    assert not __import__("re").search(r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}", route), f"an IP-like label: {route}"
PYEOF
then
  echo "FAIL: c11 the ops_metrics rollup is missing, unbounded or leaky"
  fail=1; c11_db_ok=0
fi
if [ "$c11_db_ok" -eq 1 ]; then
  c11_stats=$(env RAINBOW_HOME="$C11_HOME" "$CLOUD_BIN" admin stats)
  if printf '%s' "$c11_stats" | grep -qF 'route rollups' && printf '%s' "$c11_stats" | grep -qF '/feed'; then
    echo "cloud_check: c11 the graceful stop rolled metrics up and admin stats shows them"
  else
    echo "FAIL: c11 admin stats does not show the rollups: $c11_stats"; fail=1
  fi
fi

# 4. `admin logs` is the journald wrapper: it runs and says something
# useful either way (the journal, or the plain fallback hint), and a bad
# count is a usage error.
c11_logs_out=$(env RAINBOW_HOME="$C11_HOME" "$CLOUD_BIN" admin logs 5 2>&1) || true
if printf '%s' "$c11_logs_out" | grep -qiE 'journal|stderr|serve|no entries'; then
  echo "cloud_check: c11 admin logs runs and points at the log stream"
else
  echo "FAIL: c11 admin logs said nothing useful: $c11_logs_out"; fail=1
fi
c11_rc=0
env RAINBOW_HOME="$C11_HOME" "$CLOUD_BIN" admin logs abc >/dev/null 2>&1 || c11_rc=$?
if [ "$c11_rc" -eq 0 ]; then
  echo "FAIL: c11 admin logs accepts a non-numeric count"; fail=1
fi

# 5. The log level knob: malformed values are refused by name at validate.
printf 'profile = "cloud"\n[cloud]\nlog_level = "verbose"\n' > "$C11_HOME2/config.toml"
expect_refusal "c11 a malformed log_level is refused" 'cloud.log_level' \
  env RAINBOW_HOME="$C11_HOME2" "$CLOUD_BIN" validate

# 6. The unit and HTTP test halves of the C11 contract.
step "c11 unit tests" cargo test -p rainbow-cli --features cloud --lib c11_
step "c11 config knob tests" cargo test -p rainbow-config c11_
step "c11 HTTP tests" cargo test -p rainbow-cli --features cloud --test cloud_http c11_

# ---- C12: the About/Privacy pages, robots.txt, footer and brand ----
# (cloud-plan.md §2 /about row and §4 privacy page; the card in
# cloud-work.md). The pages carry no third-party URLs, the links come
# from the [cloud] config knobs, and unset knobs render placeholders.

C12_HOME=$(mktemp -d)
C12_HOME2=$(mktemp -d)
c12_port=$(free_port)
c12_port2=$(free_port)
cat >"$C12_HOME/config.toml" <<'EOF'
profile = "cloud"
[scheduler]
enabled = "false"
[cloud]
base_url = "https://base.invalid"
contact_url = "https://contact.invalid/opt-out"
download_url = "https://download.invalid/releases"
EOF
# The placeholder home: a cloud config with no [cloud] URL knobs at all.
printf 'profile = "cloud"\n[scheduler]\nenabled = "false"\n' > "$C12_HOME2/config.toml"
step "c12 init (fixture corpus)" env RAINBOW_HOME="$C12_HOME" "$CLOUD_BIN" init
env RAINBOW_HOME="$C12_HOME" "$CLOUD_BIN" serve "127.0.0.1:$c12_port" >"$C12_HOME/serve.log" 2>&1 &
c12_srv=$!
c12_up=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c12_port/healthz"; then c12_up=1; break; fi
  sleep 0.1
done
if [ "$c12_up" -ne 1 ]; then
  echo "FAIL: c12 serve did not start (see $C12_HOME/serve.log)"
  fail=1
fi

c12_headers() { curl -sS -o /dev/null -D - "http://127.0.0.1:$c12_port$1"; }

# 1. /about carries every section the card names (philosophy, gist
# method, privacy promises, download link, contact link) and the
# canonical from base_url - over a real socket, as a browser sees it.
c12_about=$(curl -fsS "http://127.0.0.1:$c12_port/about")
c12_about_ok=1
for c12_needle in \
  "About Meadow News" \
  "What this is" \
  "understand the world somewhat better" \
  "How a gist is made" \
  "grounded in that text" \
  "full article text is discarded" \
  "opts out of text and data mining" \
  "What we never do" \
  "No accounts, no cookies, no tracking and no analytics scripts." \
  "No article images and no full article text, ever." \
  "No ads, no paid tier and no sponsored placement." \
  "Sources and attribution" \
  "href=\"/privacy\"" \
  "href=\"https://download.invalid/releases\"" \
  "href=\"https://contact.invalid/opt-out\"" \
  "Opt-out and takedown" \
  "<link rel=\"canonical\" href=\"https://base.invalid/about\">" \
  "<title>About · Meadow News</title>" \
; do
  if ! printf '%s' "$c12_about" | grep -qF "$c12_needle"; then
    echo "FAIL: c12 /about is missing \"$c12_needle\""
    fail=1; c12_about_ok=0
  fi
done
if [ "$c12_about_ok" -eq 1 ]; then
  echo "cloud_check: c12 /about carries the philosophy, gist method, privacy promises, download and contact"
fi
# No cookie on the static pages, and the method gate covers them too.
if c12_headers /about | grep -qi '^set-cookie:'; then
  echo "FAIL: c12 /about sets a cookie"; fail=1
else
  echo "cloud_check: c12 /about sets no cookie"
fi
c12_code=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:$c12_port/about")
if [ "$c12_code" = "405" ]; then
  echo "cloud_check: c12 POST /about is 405 (the read-only gate covers the new routes)"
else
  echo "FAIL: c12 POST /about returned $c12_code, want 405"; fail=1
fi

# 2. No third-party URLs: every absolute URL on /about is one the
# operator configured (base/contact/download), and no images or external
# scripts ride along.
curl -fsS -o "$C12_HOME/about.html" "http://127.0.0.1:$c12_port/about" || fail=1
if ! python3 - "$C12_HOME/about.html" <<'PYEOF'
import sys
html = open(sys.argv[1]).read()
allowed = {
    "https://base.invalid/about",
    "https://contact.invalid/opt-out",
    "https://download.invalid/releases",
}
urls = []
for attr in ('href="', 'src="'):
    rest = html
    while True:
        i = rest.find(attr)
        if i < 0:
            break
        rest = rest[i + len(attr):]
        j = rest.find('"')
        if j < 0:
            break
        v = rest[:j]
        rest = rest[j:]
        if v.startswith("http://") or v.startswith("https://"):
            urls.append(v)
bad = [u for u in urls if u not in allowed]
assert not bad, f"unconfigured external URLs: {bad}"
assert "<img" not in html, "the page carries an image"
assert '<script src="http' not in html, "the page carries an external script"
PYEOF
then
  echo "FAIL: c12 /about carries a URL outside the configured set"
  fail=1
else
  echo "cloud_check: c12 /about carries no third-party URL, image or external script"
fi

# 3. /privacy states the collection posture; /robots.txt is plain text
# with the allow-all directive; both seal like the rest of the surface.
c12_privacy=$(curl -fsS "http://127.0.0.1:$c12_port/privacy")
c12_privacy_ok=1
for c12_needle in \
  "collects no personal data" \
  "about 14 days" \
  "No IP addresses are logged" \
  "fetched only to write a gist" \
  "GET and HEAD requests" \
  "href=\"https://contact.invalid/opt-out\"" \
  "<link rel=\"canonical\" href=\"https://base.invalid/privacy\">" \
; do
  if ! printf '%s' "$c12_privacy" | grep -qF "$c12_needle"; then
    echo "FAIL: c12 /privacy is missing \"$c12_needle\""
    fail=1; c12_privacy_ok=0
  fi
done
if [ "$c12_privacy_ok" -eq 1 ]; then
  echo "cloud_check: c12 /privacy states the collection posture and seals"
fi
c12_robots=$(curl -fsS "http://127.0.0.1:$c12_port/robots.txt")
if printf '%s' "$c12_robots" | grep -qF "User-agent: *" \
  && printf '%s' "$c12_robots" | grep -qF "Allow: /" \
  && c12_headers /robots.txt | tr -d '\r' | grep -qi '^content-type: text/plain' \
  && c12_headers /robots.txt | tr -d '\r' | grep -qi '^cache-control: public, max-age=3600'; then
  echo "cloud_check: c12 /robots.txt is plain text, allow-all and cacheable"
else
  echo "FAIL: c12 /robots.txt wrong shape or headers"; fail=1
fi
# The static pages seal: same window, same bytes, window contract.
c12_seal_ok=1
for c12_path in /about /privacy; do
  a=$(curl -fsS "http://127.0.0.1:$c12_port$c12_path" | sha256sum | cut -d' ' -f1)
  b=$(curl -fsS "http://127.0.0.1:$c12_port$c12_path" | sha256sum | cut -d' ' -f1)
  if [ "$a" != "$b" ]; then
    echo "FAIL: c12 $c12_path differs between requests in the same window"
    fail=1; c12_seal_ok=0
  fi
  if ! c12_headers "$c12_path" | tr -d '\r' | grep -qi '^cache-control: public, max-age=300, stale-while-revalidate=600$'; then
    echo "FAIL: c12 $c12_path missing the window contract"
    fail=1; c12_seal_ok=0
  fi
done
if [ "$c12_seal_ok" -eq 1 ]; then
  echo "cloud_check: c12 /about and /privacy seal (same window, same bytes, window contract)"
fi

# 4. The footer links the static pages on the feed, and the cloud brand
# renders in the page title and header.
c12_foot_ok=1
for c12_path in /feed /about /privacy; do
  c12_page=$(curl -fsS "http://127.0.0.1:$c12_port$c12_path")
  for c12_needle in '<footer class="site-foot">' 'href="/about"' 'href="/privacy"' "· Meadow News</title>" '>Meadow News</a>'; do
    if ! printf '%s' "$c12_page" | grep -qF "$c12_needle"; then
      echo "FAIL: c12 $c12_path is missing \"$c12_needle\""
      fail=1; c12_foot_ok=0
    fi
  done
done
if [ "$c12_foot_ok" -eq 1 ]; then
  echo "cloud_check: c12 the footer and the Meadow News brand render on the cloud pages"
fi

# 5. The placeholder branch: a cloud config with no [cloud] URL knobs
# renders plainly-marked placeholders, never a dead link.
env RAINBOW_HOME="$C12_HOME2" "$CLOUD_BIN" serve "127.0.0.1:$c12_port2" >"$C12_HOME2/serve.log" 2>&1 &
c12_srv2=$!
c12_up2=0
for _ in $(seq 1 100); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$c12_port2/healthz"; then c12_up2=1; break; fi
  sleep 0.1
done
if [ "$c12_up2" -ne 1 ]; then
  echo "FAIL: c12 placeholder serve did not start (see $C12_HOME2/serve.log)"
  fail=1
fi
c12_ph_about=$(curl -fsS "http://127.0.0.1:$c12_port2/about")
if printf '%s' "$c12_ph_about" | grep -qF "the first release is not out yet" \
  && printf '%s' "$c12_ph_about" | grep -qF "the opt-out and takedown contact address is being set up" \
  && ! printf '%s' "$c12_ph_about" | grep -qF "https://"; then
  echo "cloud_check: c12 unset config links render placeholders, no dead links"
else
  echo "FAIL: c12 placeholder branch wrong"; fail=1
fi

# 6. The unit, HTTP and config-knob halves of the C12 contract.
step "c12 unit tests" cargo test -p rainbow-cli --features cloud --lib c12_
step "c12 config knob tests" cargo test -p rainbow-config c12_
step "c12 HTTP tests" cargo test -p rainbow-cli --features cloud --test cloud_http c12_

# ---- C18: the local demo harness and the Chrome flow check ----
# The demo runs in its non-interactive check mode from a throwaway home:
# it starts the cloud binary and the loopback mock provider, curls the
# whole surface (gists, links, no images, no cookies), then stops
# everything - no server is left running and the live data dir is never
# touched. The flow check is the real-Chrome CDP walk of the same
# surface; it skips cleanly (exit 0) when Chrome or the websockets
# package is absent, the same shape as the c09 CSP browser check above.
step "c18 demo check mode (throwaway home)" env CLOUD_DEMO_CHECK=1 bash scripts/cloud_demo.sh
step "c18 cloud flow check (real Chrome)" python3 scripts/cloud_flow_check.py

exit "$fail"