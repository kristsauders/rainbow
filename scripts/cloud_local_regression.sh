#!/usr/bin/env bash
# C22: Local-profile non-regression verification (cloud-work.md card C22).
#
# The cloud track (C01-C21) built a second product around the local one;
# this script proves the local product is still itself. In a throwaway home
# (the live data dir is never touched) it checks:
#
#   - the full local route/menu inventory: Feed, Topics, Saved, Sources,
#     Search, Changes, Settings (the nav order pinned), plus the story
#     page, /stats, the local APIs and every static asset;
#   - the images media route: a licensed asset serves with byte-exact body
#     and Range support; unlicensed and unknown assets 404; the story page
#     carries the picture;
#   - the ask/research controls and their APIs (extractive, no model);
#   - the pairing page and the one-time-code pairing flow;
#   - preferences (topic-weight round-trip) and the diary;
#   - the feature-flag list: the original twelve flags, all off by
#     default on a fresh home, read live from the config;
#   - local config behavior: the init template, validate, the profile
#     default, and the refusals (invalid profile value, unknown key); the
#     local build stays permissive about profile = "cloud" (C01);
#   - local headers and sealed-page semantics: the local header block is
#     present, no cloud-only header leaks (HSTS, COOP/CORP, form-action,
#     X-Rainbow-Cache, ETag, public Cache-Control), repeat pages are
#     byte-identical under no-cache, and the cloud-only routes (About,
#     Privacy, robots.txt) stay 404 locally;
#   - the local binary size against the C01 baseline (4,433,400 B) and
#     the 4.5 MB CI budget (C14/C21).
#
# Wired into scripts/check_packet.sh as the C22 case. Fails loudly on any
# missing check; the temp home is removed on exit.
#
# Usage: bash scripts/cloud_local_regression.sh
# Env:   RAINBOW_BIN (default target/release/rainbow, built if absent)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

fail=0
ok() { echo "c22_local: ok: $1"; }
bad() { echo "c22_local: FAIL: $1"; fail=1; }

# ---- binary (the size comparison needs a release build) ----
if [ ! -x target/release/rainbow ]; then
  echo "c22_local: building target/release/rainbow"
  cargo build --release -p rainbow-cli --bin rainbow
fi
BIN="${RAINBOW_BIN:-target/release/rainbow}"
if [ ! -x "$BIN" ]; then
  echo "c22_local: FAIL: binary not found: $BIN"
  exit 1
fi

# ---- size: C01 baseline and the CI budget ----
# C01 recorded the release size at 4,433,400 B; the CI size gate (C14,
# carried by C21) budgets 4,500,000 B. The comparison is recorded; the
# budget is asserted. Growth past the baseline is expected only from
# shared-asset evolution (JS/CSS bundles are shared by both builds), not
# from cloud-only code - the header/route checks below are the guard for
# that.
BASELINE_SIZE=4433400
BUDGET_SIZE=4500000
SIZE=$(stat -c %s target/release/rainbow)
DELTA=$((SIZE - BASELINE_SIZE))
if [ "$SIZE" -le "$BUDGET_SIZE" ]; then
  ok "binary size ${SIZE} B (C01 baseline ${BASELINE_SIZE} B, delta ${DELTA} B; budget ${BUDGET_SIZE} B)"
else
  bad "binary size ${SIZE} B exceeds the ${BUDGET_SIZE} B budget (C01 baseline ${BASELINE_SIZE} B)"
fi

# ---- throwaway home (never the live data dir) ----
TMPROOT=/tmp
[ -d /tmp/opencode ] && TMPROOT=/tmp/opencode
HOME_DIR=$(mktemp -d "$TMPROOT/rainbow-c22-local.XXXXXX")
BODY="$HOME_DIR/.body"
srv=""
cleanup() {
  if [ -n "$srv" ]; then kill "$srv" 2>/dev/null || true; fi
  rm -rf "$HOME_DIR"
}
trap cleanup EXIT INT TERM

export RAINBOW_HOME="$HOME_DIR"
export RAINBOW_SCHEDULER_ENABLED=false

# ---- local config behavior ----
step_init() {
  local out
  out=$("$BIN" init) || { bad "init failed"; return; }
  case "$out" in
    *Initialized*) ok "init seeds the fixture home" ;;
    *) bad "init output unexpected: $out" ;;
  esac
  if [ -f "$HOME_DIR/config.toml" ] && grep -q '^\[ui\]' "$HOME_DIR/config.toml"; then
    ok "init writes the default config template"
  else
    bad "init did not write the default config template"
  fi
}
step_init

# The template as written is the baseline every mutation below restores.
cp "$HOME_DIR/config.toml" "$HOME_DIR/config.toml.c22-orig"
restore_config() { cp "$HOME_DIR/config.toml.c22-orig" "$HOME_DIR/config.toml"; }

validate_out=$("$BIN" validate) || { bad "validate failed on the fresh template"; restore_config; }
case "$validate_out" in
  *"profile: local"*) ok "validate reports the default profile local" ;;
  *) bad "validate did not report profile: local: $validate_out" ;;
esac
case "$validate_out" in
  *"ok: config valid"*) ok "validate accepts the fresh template" ;;
  *) bad "validate did not accept the fresh template: $validate_out" ;;
esac

# C01: an invalid profile value is a config error (exit 2, plain message).
printf 'profile = "banana"\n[ui]\ntheme = "auto"\n' > "$HOME_DIR/config.toml"
rc=0
val_err=$("$BIN" validate 2>&1) || rc=$?
if [ "$rc" -eq 2 ] && printf '%s' "$val_err" | grep -qF 'profile must be'; then
  ok "validate refuses profile = \"banana\" (exit 2, names the key)"
else
  bad "validate did not refuse profile = \"banana\" (rc=$rc, out=$val_err)"
fi
restore_config

# C01: the local build stays permissive - profile = "cloud" validates.
printf 'profile = "cloud"\n[ui]\ntheme = "auto"\n' > "$HOME_DIR/config.toml"
rc=0
val_out=$("$BIN" validate 2>&1) || rc=$?
if [ "$rc" -eq 0 ] && printf '%s' "$val_out" | grep -qF 'profile: cloud'; then
  ok "local validate stays permissive about profile = \"cloud\""
else
  bad "local validate rejected profile = \"cloud\" (rc=$rc, out=$val_out)"
fi
restore_config

# An unknown key is refused by name (exit 2).
printf 'c22_unknown_key = "x"\n[ui]\ntheme = "auto"\n' > "$HOME_DIR/config.toml"
rc=0
val_err=$("$BIN" validate 2>&1) || rc=$?
if [ "$rc" -eq 2 ] && printf '%s' "$val_err" | grep -qF 'unknown config key: c22_unknown_key'; then
  ok "validate refuses an unknown key by name"
else
  bad "validate did not refuse the unknown key (rc=$rc, out=$val_err)"
fi
restore_config

# ---- serve ----
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
"$BIN" serve "127.0.0.1:$port" >"$HOME_DIR/serve.log" 2>&1 &
srv=$!
BASE="http://127.0.0.1:$port"
up=0
for _ in $(seq 1 150); do
  if curl -fsS -o /dev/null "$BASE/healthz"; then up=1; break; fi
  sleep 0.1
done
if [ "$up" -ne 1 ]; then
  bad "server did not start (see serve.log in the temp home)"
  exit 1
fi
ok "server started"

# get_check name path needle [want_status]  (needle "-" = no body check)
get_check() {
  local name="$1" path="$2" needle="$3" want="${4:-200}" code
  code=$(curl -s -o "$BODY" -w '%{http_code}' "$BASE$path") || { bad "$name (curl failed)"; return; }
  if [ "$code" != "$want" ]; then bad "$name ($path -> $code, want $want)"; return; fi
  if [ "$needle" != "-" ] && ! grep -qF -- "$needle" "$BODY"; then
    bad "$name ($path missing \"$needle\")"; return
  fi
  ok "$name"
}
# post_check name path json needle [want_status]
post_check() {
  local name="$1" path="$2" json="$3" needle="$4" want="${5:-200}" code
  code=$(curl -s -o "$BODY" -w '%{http_code}' -X POST -H 'Content-Type: application/json' \
    -d "$json" "$BASE$path") || { bad "$name (curl failed)"; return; }
  if [ "$code" != "$want" ]; then bad "$name ($path -> $code, want $want)"; return; fi
  if [ "$needle" != "-" ] && ! grep -qF -- "$needle" "$BODY"; then
    bad "$name ($path missing \"$needle\")"; return
  fi
  ok "$name"
}

# ---- route/menu inventory ----
get_check "feed" "/feed" 'class="card"'
get_check "root" "/" 'class="card"'
get_check "topics" "/topics" 'page-title">Topics'
get_check "saved (empty)" "/saved" 'Nothing saved yet'
get_check "sources" "/sources" 'page-title">Sources'
get_check "search" "/search" 'page-title">Search'
get_check "search with a query" "/search?q=fixture" 'page-title">Search'
get_check "changes" "/what-changed" 'page-title">What changed'
get_check "settings" "/settings" 'Phone pairing'
get_check "preferences" "/preferences" 'page-title">Preferences'
get_check "pair page" "/pair" 'Pair this device'
get_check "sources export" "/sources/export" '<opml version="2.0">'
get_check "stats" "/stats" '"features"'
get_check "api trends" "/api/trends" '"trends"'
get_check "api saved" "/api/saved" '"ids"'
get_check "api sources" "/api/sources" '"sources"'
get_check "api preferences" "/api/preferences" '"preferences"'
get_check "healthz" "/healthz" 'ok'
get_check "asset css" "/assets/ui.css" '-'
get_check "asset js" "/assets/ui.js" '-'
get_check "asset boot" "/assets/boot.js" '-'
get_check "asset manifest" "/assets/manifest.webmanifest" '-'
get_check "asset icon svg" "/assets/icon.svg" '-'
get_check "unknown page 404s" "/no-such-page" 'Not found' 404

# C12: the cloud-only pages stay 404 locally (no leak of the new surface).
get_check "cloud /about stays 404" "/about" '-' 404
get_check "cloud /privacy stays 404" "/privacy" '-' 404
get_check "cloud /robots.txt stays 404" "/robots.txt" '-' 404

# ---- nav inventory: the seven local items, in order ----
nav=$(curl -s "$BASE/feed" | python3 -c '
import re, sys
html = sys.stdin.read()
m = re.search(r"<nav aria-label=\"Main\">(.*?)</nav>", html, re.S)
if not m:
    sys.exit("no nav")
links = re.findall(r"<a href=\"([^\"]+)\">([^<]+)</a>", m.group(1))
print("|".join(f"{text}:{href}" for href, text in links))
') || nav=""
if [ "$nav" = "Feed:/feed|Topics:/topics|Saved:/saved|Sources:/sources|Search:/search|Changes:/what-changed|Settings:/settings" ]; then
  ok "nav is exactly the seven local items in order"
else
  bad "nav drifted: $nav"
fi

# ---- brand: local stays Rainbow, no cloud footer ----
curl -s "$BASE/feed" > "$BODY"
if grep -qF 'Rainbow' "$BODY" && ! grep -qF 'Meadow News' "$BODY" && ! grep -qF 'site-foot' "$BODY"; then
  ok "local brand and shell unchanged (Rainbow, no cloud footer)"
else
  bad "local brand/shell drifted (Rainbow/Meadow News/footer)"
fi

# ---- local headers: the block is present, no cloud-only header leaks ----
# (tr -d '\r': the server writes CRLF and grep's $ anchor sees the CR.)
hdrs=$(curl -s -D - -o /dev/null "$BASE/feed" | tr -d '\r')
header_fail=""
for needle in \
  'content-security-policy' \
  'x-content-type-options: nosniff' \
  'referrer-policy: no-referrer' \
  'permissions-policy: camera=(), microphone=(), geolocation=()'; do
  printf '%s' "$hdrs" | grep -qiF -- "$needle" || header_fail="$header_fail missing:$needle"
done
for banned in \
  'strict-transport-security' \
  'cross-origin-opener-policy' \
  'cross-origin-resource-policy' \
  'x-rainbow-cache' \
  'server:'; do
  printf '%s' "$hdrs" | grep -qiE -- "^$banned" && header_fail="$header_fail leaked:$banned"
done
printf '%s' "$hdrs" | grep -qiE '^etag:' && header_fail="$header_fail leaked:etag"
# form-action is a CSP directive, not a header of its own: C09 added it
# cloud-only, so the local CSP must not carry it.
printf '%s' "$hdrs" | grep -qiF 'form-action' && header_fail="$header_fail leaked:form-action"
if [ -z "$header_fail" ]; then
  ok "local header block intact; no cloud-only headers on /feed"
else
  bad "local headers on /feed:$header_fail"
fi

# Local sealed semantics (G11/F18): pages are byte-identical on repeat
# and stay no-cache (the cloud sealed cache must not leak in).
curl -s "$BASE/feed?page=1" > "$HOME_DIR/b1"
curl -s "$BASE/feed?page=1" > "$HOME_DIR/b2"
if cmp -s "$HOME_DIR/b1" "$HOME_DIR/b2"; then
  ok "repeat /feed?page=1 is byte-identical (local sealed semantics)"
else
  bad "repeat /feed?page=1 differs"
fi
printf '%s' "$hdrs" | grep -qiE '^cache-control: no-cache$' \
  && ok "pages stay Cache-Control: no-cache (no cloud public cache contract)" \
  || bad "feed lost Cache-Control: no-cache"

# ---- images media route ----
mkdir -p "$HOME_DIR/assets"
# A 2x2 solid-black JPEG (222 B), generated locally for this check.
printf '%s' '/9j/4AAQSkZJRgABAgAAAQABAAD//gAQTGF2YzYwLjMxLjEwMgD/2wBDAAgEBAQEBAUFBQUFBQYGBgYGBgYGBgYGBgYHBwcICAgHBwcGBgcHCAgICAkJCQgICAgJCQoKCgwMCwsODg4RERT/xABLAAEBAAAAAAAAAAAAAAAAAAAACAEBAAAAAAAAAAAAAAAAAAAAABABAAAAAAAAAAAAAAAAAAAAABEBAAAAAAAAAAAAAAAAAAAAAP/AABEIAAIAAgMBIgACEQADEQD/2gAMAwEAAhEDEQA/AJ/AB//Z' \
  | base64 -d > "$HOME_DIR/assets/c22-fixture.jpg"
sqlite3 "$HOME_DIR/rainbow.sqlite3" \
  "INSERT INTO assets(id,story_id,kind,path,width,height,credit,alt,origin_url,licensed,created) VALUES(1,1,'still','c22-fixture.jpg',2,2,'','','',1,0);"
sqlite3 "$HOME_DIR/rainbow.sqlite3" \
  "INSERT INTO assets(id,story_id,kind,path,width,height,credit,alt,origin_url,licensed,created) VALUES(2,1,'still','c22-fixture.jpg',2,2,'','','',0,0);"

code=$(curl -s -o "$HOME_DIR/m1" -D "$HOME_DIR/mh" -w '%{http_code}' "$BASE/media/1")
if [ "$code" = 200 ] && cmp -s "$HOME_DIR/m1" "$HOME_DIR/assets/c22-fixture.jpg" \
  && grep -qiE '^content-type: image/jpeg' "$HOME_DIR/mh"; then
  ok "media route serves the licensed asset byte-exact (image/jpeg)"
else
  bad "media route did not serve the licensed asset (code=$code)"
fi
code=$(curl -s -o "$HOME_DIR/m2" -D "$HOME_DIR/mh2" -H 'Range: bytes=0-9' -w '%{http_code}' "$BASE/media/1")
if [ "$code" = 206 ] && grep -qiE '^content-range: bytes 0-9/222' "$HOME_DIR/mh2" \
  && head -c 10 "$HOME_DIR/assets/c22-fixture.jpg" | cmp -s - "$HOME_DIR/m2"; then
  ok "media route honours a byte range (206 + Content-Range)"
else
  bad "media route range request failed (code=$code)"
fi
get_check "unlicensed asset 404s" "/media/2" '-' 404
get_check "unknown asset 404s" "/media/999" '-' 404
get_check "story page carries the picture" "/story/1" 'src="/media/1"'

# ---- saved round-trip (the Saved page with content) ----
post_check "api save" "/api/save" '{"story_id":1}' '"ok":true'
get_check "saved shows the story" "/saved" 'page-title">Saved'
curl -s "$BASE/saved" > "$BODY"
title=$(sqlite3 "$HOME_DIR/rainbow.sqlite3" "SELECT title FROM stories WHERE id=1;")
if [ -n "$title" ] && grep -qF "$title" "$BODY"; then
  ok "saved page renders the saved story's headline"
else
  bad "saved page does not render story 1"
fi

# ---- ask/research controls and APIs ----
get_check "story page reader tools" "/story/1" 'Reader tools'
for needle in \
  'data-action="ask"' \
  'data-action="research"' \
  'Ask about this story' \
  'Go deeper' \
  'Why this story?' \
  'data-action="save"' \
  'data-action="feedback"' \
  'data-action="story-listen"'; do
  curl -s "$BASE/story/1" | grep -qF -- "$needle" \
    && ok "story page keeps the $needle control" \
    || bad "story page lost the $needle control"
done
post_check "api ask answers" "/api/ask" '{"question":"What does the fixture corpus say?"}' '"answer"'
post_check "api research queues" "/api/research" '{"story_id":1}' '"queued":true'
res_done=0
for _ in $(seq 1 80); do
  code=$(curl -s -o "$BODY" -w '%{http_code}' "$BASE/api/research/1")
  if [ "$code" = 200 ] && grep -qF '"answer"' "$BODY"; then res_done=1; break; fi
  sleep 0.25
done
if [ "$res_done" = 1 ] && grep -qF 'Evidence for revision' "$BODY"; then
  ok "research job completes with the extractive evidence answer"
else
  bad "research job did not complete (done=$res_done)"
fi

# ---- pairing flow ----
pair_out=$("$BIN" pair phone) || pair_out=""
pair_code=$(printf '%s' "$pair_out" | awk '{print $4}')
if [ -n "$pair_code" ]; then
  post_check "bad pairing code refused" "/api/pair" '{"code":"0000000000000000"}' '-' 403
  code=$(curl -s -o "$BODY" -D "$HOME_DIR/ph" -w '%{http_code}' -X POST \
    -H 'Content-Type: application/json' -d "{\"code\":\"$pair_code\"}" "$BASE/api/pair")
  if [ "$code" = 200 ] && grep -qiE '^set-cookie: rainbow_pair=' "$HOME_DIR/ph" \
    && grep -qiE 'httponly' "$HOME_DIR/ph" && grep -qiE 'samesite=strict' "$HOME_DIR/ph"; then
    ok "pairing code mints the HttpOnly SameSite=Strict session cookie"
  else
    bad "pairing flow failed (code=$code)"
  fi
  post_check "pairing code is one-time" "/api/pair" "{\"code\":\"$pair_code\"}" '-' 403
else
  bad "rainbow pair produced no code: $pair_out"
fi

# ---- preferences and diary ----
post_check "topic weight adjust" "/api/topic/adjust" '{"topic":"c22check","delta":1}' '"ok":true'
curl -s "$BASE/api/preferences" > "$BODY"
if grep -qF '"topic":"c22check"' "$BODY" && grep -qF '"weight":1' "$BODY"; then
  ok "preference round-trips through the API"
else
  bad "preference API does not show the adjustment: $(cat "$BODY")"
fi
curl -s "$BASE/preferences" > "$BODY"
if grep -qF 'c22check' "$BODY"; then
  ok "preferences page renders the topic weight"
else
  bad "preferences page does not render c22check"
fi
get_check "diary page after a change" "/what-changed" 'c22check'

# ---- feature flags: the original twelve, defaults unchanged ----
curl -s "$BASE/stats" > "$BODY"
if ! flags_out=$(python3 - "$BODY" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
f = d.get("features", {})
expected = {
    "gravity", "forms", "voices", "ask_questions", "ask_stream",
    "content_visibility", "prefetch", "header_autohide", "why_view",
    "mobile_headlines", "lemmy_threads", "images",
}
if set(f) != expected:
    sys.exit("feature set drifted: " + repr(sorted(set(f) ^ expected)))
on = {k: v for k, v in f.items() if v is not False}
if on:
    sys.exit("defaults changed, not off: " + repr(on))
print("12 flags, all off")
PY
); then
  bad "feature flags on a fresh home: $flags_out"
else
  ok "feature flags: $flags_out (fresh home)"
fi
# The flags read live from the config: images on flips exactly that flag.
printf '\n[feature]\nimages = "on"\n' >> "$HOME_DIR/config.toml"
curl -s "$BASE/stats" > "$BODY"
if ! flags_out=$(python3 - "$BODY" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
f = d.get("features", {})
if f.get("images") is not True:
    sys.exit("images did not turn on from the config: " + repr(f.get("images")))
others = {k: v for k, v in f.items() if k != "images" and v is not False}
if others:
    sys.exit("other flags changed: " + repr(others))
print("images on, the other eleven still off")
PY
); then
  bad "feature flag live config read: $flags_out"
else
  ok "feature flags: $flags_out"
fi
restore_config
curl -s "$BASE/stats" > "$BODY"
if python3 -c 'import json,sys; f=json.load(open(sys.argv[1]))["features"]; sys.exit(0 if f["images"] is False else 1)' "$BODY"; then
  ok "restoring the config turns images back off"
else
  bad "config restore did not flip images back off"
fi

# ---- CLI help still answers ----
if "$BIN" --help >/dev/null 2>&1; then
  ok "--help exits 0"
else
  bad "--help failed"
fi

# ---- summary ----
if [ "$fail" -ne 0 ]; then
  echo "c22_local_regression: FAILED (see the FAIL lines above)"
  exit 1
fi
echo "c22_local_regression: all checks passed"
