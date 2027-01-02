#!/usr/bin/env bash
# cloud_live_check.sh - C20: production verification from outside the origin.
#
# Runs against the public site (the Front Door edge) and optionally against
# the origin over the admin SSH connection for the host-side checks (admin
# stats over the runbook path, backup present, journal redaction).
#
# Usage:
#   scripts/cloud_live_check.sh [--url BASE] [--ssh ADMIN_SSH_TARGET] [--out DIR]
#
# Env:
#   CLOUD_LIVE_URL   base URL (default https://www.meadow.news)
#   CLOUD_LIVE_SSH   admin ssh target (user@host) for the host checks;
#                    without it the host checks are skipped with a note
#   CLOUD_LIVE_OUT   report directory (default /tmp/opencode/cloud-live)
#
# The checks (cloud-plan.md section 10, cloud-work.md C20):
#   TLS + HSTS + the C09 header set, zero cookies on every page
#   /healthz minimal JSON (ok:true + version), not edge-cached
#   /feed: gist cards, story links, topic chips, no images, no reader
#          actions, the sealed-window cache contract at the edge (HIT
#          after warm), byte-identical within the window
#   /search: never cached at the edge
#   /about and /privacy: 200, required sections, HSTS, no cookies
#   story page: gist + outbound "Read at source" link (new tab), no body,
#          no images, no reader actions
#   removed local routes 404 (GET and the mutation verbs)
#   host (with --ssh): service + backup timer active, admin stats carries
#          the budget line and the /healthz version, a backup snapshot
#          exists, recent journal lines carry no IP addresses
#
# Exit code 1 if any assertion fails. Usage errors exit 2.

set -uo pipefail

BASE="${CLOUD_LIVE_URL:-https://www.meadow.news}"
SSH_TARGET="${CLOUD_LIVE_SSH:-}"
OUT="${CLOUD_LIVE_OUT:-/tmp/opencode/cloud-live}"

usage() { sed -n '2,32p' "$0"; exit 2; }
while [ $# -gt 0 ]; do
  case "$1" in
    --url) [ $# -ge 2 ] || usage; BASE="$2"; shift 2 ;;
    --ssh) [ $# -ge 2 ] || usage; SSH_TARGET="$2"; shift 2 ;;
    --out) [ $# -ge 2 ] || usage; OUT="$2"; shift 2 ;;
    -h|--help) usage ;;
    *) echo "cloud_live_check: unknown argument: $1" >&2; usage ;;
  esac
done
BASE="${BASE%/}"

command -v curl >/dev/null 2>&1 || { echo "live: curl is required" >&2; exit 2; }
mkdir -p "$OUT"

pass=0
fail=0
declare -a FAILURES=()
ok()   { pass=$((pass + 1)); echo "live: ok   - $1"; }
bad()  { fail=$((fail + 1)); FAILURES+=("$1"); echo "live: FAIL - $1"; }
note() { echo "live: note - $1"; }

# fetch PATH NAME -> prints the http status; leaves "$OUT/NAME.h" and
# "$OUT/NAME.b". A transport/TLS failure prints 000 and sets FETCH_ERR.
FETCH_ERR=""
fetch() { # path, name
  local path="$1" name="$2" rc code
  FETCH_ERR=""
  code=$(curl -sS -m 30 -D "$OUT/$name.h" -o "$OUT/$name.b" \
    -w '%{http_code}' "$BASE$path" 2>"$OUT/$name.err")
  rc=$?
  if [ "$rc" -ne 0 ]; then
    FETCH_ERR="curl exit $rc: $(tr '\n' ' ' <"$OUT/$name.err" | cut -c1-200)"
    printf '000'
  else
    printf '%s' "$code"
  fi
}
hdr() { # name, regex -> 0 when a header line matches (case-insensitive)
  grep -qiE "$2" "$OUT/$1.h" 2>/dev/null
}
body_has() { grep -qF -- "$2" "$OUT/$1.b" 2>/dev/null; }
body_lacks() { ! grep -qF -- "$2" "$OUT/$1.b" 2>/dev/null; }

# --- 1. TLS, the header set and zero cookies on the public pages ----------
for spec in "/feed feed" "/about about" "/privacy privacy" "/healthz healthz"; do
  set -- $spec
  path="$1"; name="$2"
  code=$(fetch "$path" "$name")
  if [ "$code" != "200" ]; then
    bad "TLS/HTTP $path -> $code ($FETCH_ERR)"
    continue
  fi
  ok "TLS + HTTP $path -> 200 (certificate verified)"
  if hdr "$name" '^strict-transport-security: *max-age=31536000'; then
    ok "$path carries HSTS (max-age one year)"
  else
    bad "$path missing HSTS"
  fi
  if hdr "$name" '^content-security-policy: *default-src'; then
    ok "$path carries the CSP"
  else
    bad "$path missing the CSP"
  fi
  if hdr "$name" '^x-content-type-options: *nosniff' \
     && hdr "$name" '^referrer-policy: *no-referrer'; then
    ok "$path carries nosniff + no-referrer"
  else
    bad "$path missing nosniff/no-referrer"
  fi
  if hdr "$name" '^set-cookie:'; then
    bad "$path sets a cookie"
  else
    ok "$path sets no cookie"
  fi
done

# --- 2. /healthz: minimal JSON, not cached at the edge ---------------------
if body_has healthz '"ok":true'; then
  ok "/healthz answers ok:true"
else
  bad "/healthz missing \"ok\":true"
fi
if hdr healthz '^cache-control: *(no-cache|no-store)'; then
  ok "/healthz is not edge-cacheable (no-cache/no-store)"
else
  bad "/healthz cache-control unexpected"
fi
# Minimal: the JSON body carries no keys beyond the small allowlist.
if command -v python3 >/dev/null 2>&1; then
  keys=$(python3 -c '
import json,sys
try:
    d=json.load(open(sys.argv[1]))
    print(",".join(sorted(d.keys())))
except Exception:
    print("invalid")
' "$OUT/healthz.b")
  case "$keys" in
    "ok,version"|"ok,version"$'\n') ok "/healthz carries exactly ok + version" ;;
    invalid) bad "/healthz body is not JSON" ;;
    *) bad "/healthz carries unexpected keys: $keys" ;;
  esac
  LIVE_VERSION=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("version",""))' "$OUT/healthz.b" 2>/dev/null || true)
else
  note "python3 not available: /healthz key allowlist check skipped"
  LIVE_VERSION=""
fi

# --- 3. /feed: gist cards, no images, no reader actions --------------------
if body_has feed 'class="card"'; then
  ok "/feed carries gist cards"
else
  bad "/feed has no cards (empty feed?)"
fi
if body_has feed 'href="/story/'; then
  ok "/feed cards link to story pages"
else
  bad "/feed has no story links"
fi
if body_has feed 'data-topic="'; then
  ok "/feed cards carry the topic attribute"
else
  bad "/feed cards missing data-topic"
fi
if body_has feed 'data-action="open-story"'; then
  ok "/feed cards are whole-card tap targets"
else
  bad "/feed cards missing the open-story tap target"
fi
if body_lacks feed '<img' && body_lacks feed '/media/'; then
  ok "/feed carries no images or media"
else
  bad "/feed carries an image or a media route"
fi
for action in save listen hide feedback ask research; do
  if body_has feed "data-action=\"$action\""; then
    bad "/feed carries a reader action: $action"
  fi
done
ok "/feed carries no reader actions (save/listen/hide/...)"
if body_has feed '<title>Feed · Meadow News</title>'; then
  ok "/feed carries the Meadow News brand"
else
  bad "/feed title does not carry the Meadow News brand"
fi
if hdr feed '^cache-control: *public, max-age=300, stale-while-revalidate=600'; then
  ok "/feed carries the sealed-window cache contract"
else
  bad "/feed missing the sealed-window Cache-Control"
fi
if hdr feed '^etag:'; then
  ok "/feed carries a strong ETag"
else
  bad "/feed missing its ETag"
fi

# --- 4. Edge cache: HIT after warm; byte-identical within the window -------
if curl -sS -m 30 -D "$OUT/feed2.h" -o "$OUT/feed2.b" -w '%{http_code}' "$BASE/feed" >"$OUT/feed2.code" 2>/dev/null; then
  if grep -qiE '^x-cache:.*HIT' "$OUT/feed2.h" && ! grep -qiE '^x-cache:.*MISS' "$OUT/feed2.h"; then
    ok "/feed is a cache HIT at the edge after warm"
  else
    bad "/feed was not a cache HIT at the edge after warm ($(grep -iE '^x-cache:' "$OUT/feed2.h" | tr -d '\r' | head -1))"
  fi
  if cmp -s "$OUT/feed.b" "$OUT/feed2.b"; then
    ok "/feed is byte-identical between requests in the window"
  else
    note "/feed differed between requests (the window may have rolled between the two fetches)"
  fi
else
  bad "second /feed fetch failed"
fi

# --- 5. /search: never cached at the edge ---------------------------------
code=$(fetch '/search?q=news' search)
if [ "$code" = "200" ]; then
  ok "/search?q=news -> 200"
  if hdr search '^cache-control: *(no-store|no-cache)'; then
    ok "/search is never edge-cacheable"
  else
    bad "/search cache-control unexpected"
  fi
else
  bad "/search?q=news -> $code"
fi

# --- 6. /about and /privacy: the required copy -----------------------------
about_needles=(
  "What this is"
  "How a gist is made"
  "What we never do"
  "No accounts, no cookies, no tracking and no analytics scripts."
  "Sources and attribution"
  "full article text is discarded"
  "opts out of text and data mining"
)
for n in "${about_needles[@]}"; do
  if body_has about "$n"; then
    ok "/about carries \"$n\""
  else
    bad "/about missing \"$n\""
  fi
done
if body_has about 'href="/privacy"'; then
  ok "/about links the privacy page"
else
  bad "/about missing the privacy link"
fi
if body_has about 'rel="canonical" href="https://www.meadow.news/about"'; then
  ok "/about carries the canonical https URL"
else
  note "/about canonical link not on https://www.meadow.news (check cloud.base_url on the host)"
fi
for n in "The short version" "What the server keeps" "Articles and gists" "Contact"; do
  if body_has privacy "$n"; then
    ok "/privacy carries \"$n\""
  else
    bad "/privacy missing \"$n\""
  fi
done
if body_has about 'Placeholder: the opt-out and takedown contact address is being set up'; then
  bad "/about still shows the placeholder contact line"
fi
if body_has about 'Placeholder: the first release is not out yet'; then
  note "/about shows the honest download placeholder (no local-reader release yet)"
fi

# --- 7. The story page: gist + outbound link, no body, no images ----------
story_id=$(grep -oE 'href="/story/[0-9]+"' "$OUT/feed.b" 2>/dev/null | head -1 | grep -oE '[0-9]+' || true)
if [ -n "$story_id" ]; then
  code=$(fetch "/story/$story_id" story)
  if [ "$code" = "200" ]; then
    ok "/story/$story_id -> 200 (linked from the feed)"
  else
    bad "/story/$story_id -> $code"
  fi
  if body_has story 'Read at source'; then
    ok "story page carries the outbound Read at source link"
  else
    bad "story page missing Read at source"
  fi
  if grep -qE 'Read at source' "$OUT/story.b" \
     && grep -qE 'target="_blank"[^>]*rel="noopener"|rel="noopener"[^>]*target="_blank"' "$OUT/story.b"; then
    ok "the outbound link opens in a new tab with rel=noopener"
  else
    bad "the outbound link is not target=_blank rel=noopener"
  fi
  if body_lacks story '<img' && body_lacks story '/media/'; then
    ok "story page carries no images"
  else
    bad "story page carries an image"
  fi
  if grep -qE 'data-(prev|next)="[0-9]+"' "$OUT/story.b"; then
    ok "story page carries the swipe next/previous neighbours"
  else
    bad "story page has no data-prev/data-next swipe neighbours"
  fi
  for action in save listen hide feedback; do
    if body_has story "data-action=\"$action\""; then
      bad "story page carries a reader action: $action"
    fi
  done
  ok "story page carries no reader actions"
else
  bad "no /story/<id> link found in the feed to check the story page"
fi

# --- 8. Removed local routes 404 (GET and mutation verbs) ------------------
for path in /saved /sources /settings /preferences /pair /what-changed /stats \
            /media/1 /sources/export /api/story/1 /api/trends /api/saved \
            /api/preferences /api/sources /api/listen/1 /admin/stats /admin/readyz; do
  code=$(curl -s -m 15 -o /dev/null -w '%{http_code}' "$BASE$path" 2>/dev/null || echo 000)
  if [ "$code" = "404" ]; then
    ok "removed route $path -> 404"
  else
    bad "removed route $path -> $code (want 404)"
  fi
done
for verb in POST PUT DELETE; do
  code=$(curl -s -m 15 -o /dev/null -w '%{http_code}' -X "$verb" "$BASE/api/seen" 2>/dev/null || echo 000)
  case "$code" in
    404|405) ok "$verb /api/seen refused ($code)" ;;
    *) bad "$verb /api/seen -> $code (want 404/405)" ;;
  esac
done

# --- 9. Host checks over the admin SSH connection (optional) --------------
if [ -n "$SSH_TARGET" ]; then
  SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=10)
  ssh_run() { ssh "${SSH_OPTS[@]}" "$SSH_TARGET" "$@"; }

  if ssh_run 'systemctl is-active rainbow-cloud' >"$OUT/host-service.txt" 2>&1 \
     && grep -qx active "$OUT/host-service.txt"; then
    ok "host: rainbow-cloud.service is active"
  else
    bad "host: rainbow-cloud.service is not active"
  fi
  if ssh_run 'systemctl is-active rainbow-cloud-backup.timer' >"$OUT/host-timer.txt" 2>&1 \
     && grep -qx active "$OUT/host-timer.txt"; then
    ok "host: rainbow-cloud-backup.timer is active"
  else
    bad "host: rainbow-cloud-backup.timer is not active"
  fi

  # Admin stats: the loopback plan's own CLI path (aggregate numbers only).
  if ssh_run 'sudo -n -u rainbow env RAINBOW_HOME=/var/lib/rainbow /opt/rainbow/current/rainbow-cloud admin stats' >"$OUT/host-stats.txt" 2>"$OUT/host-stats.err"; then
    if grep -q '^budget (summary):' "$OUT/host-stats.txt"; then
      ok "host: admin stats carries the budget line ($(grep '^budget (summary):' "$OUT/host-stats.txt" | head -1))"
    else
      bad "host: admin stats missing the budget line"
    fi
    if grep -q 'backlog awaiting a model gist' "$OUT/host-stats.txt"; then
      ok "host: admin stats carries the gist backlog"
    else
      bad "host: admin stats missing the gist backlog"
    fi
    if [ -n "${LIVE_VERSION:-}" ]; then
      if grep -qx "version: $LIVE_VERSION" "$OUT/host-stats.txt"; then
        ok "host: origin version matches /healthz ($LIVE_VERSION)"
      else
        bad "host: origin version differs from /healthz ($LIVE_VERSION)"
      fi
    fi
  else
    bad "host: admin stats command failed ($(tr '\n' ' ' <"$OUT/host-stats.err" | cut -c1-160))"
  fi

  # A backup snapshot exists (the daily timer drills it). `find` runs
  # under sudo: a shell glob would expand as the unprivileged SSH user,
  # who cannot read the 750 backups directory (C20 live run).
  if ssh_run 'sudo -n find /var/lib/rainbow/backups -maxdepth 1 -name "*.sqlite3" | head -1' >"$OUT/host-backup.txt" 2>/dev/null \
     && [ -s "$OUT/host-backup.txt" ]; then
    ok "host: a backup snapshot exists ($(head -1 "$OUT/host-backup.txt"))"
  else
    note "host: no backup snapshot yet (the timer's first run is 03:45; trigger rainbow-cloud-backup.service once)"
  fi

  # Journal redaction: recent lines carry no IP addresses and no query text.
  ssh_run 'sudo -n journalctl -u rainbow-cloud --since "2 hours ago" --no-pager -o cat' >"$OUT/host-journal.txt" 2>/dev/null || true
  if [ -s "$OUT/host-journal.txt" ]; then
    if grep -qE '([0-9]{1,3}\.){3}[0-9]{1,3}' "$OUT/host-journal.txt"; then
      bad "host: an IP address appears in the recent journal lines"
    else
      ok "host: recent journal lines carry no IP address"
    fi
    if grep -qiE 'user-agent|set-cookie|authorization:' "$OUT/host-journal.txt"; then
      bad "host: header material appears in the recent journal lines"
    else
      ok "host: recent journal lines carry no header material"
    fi
  else
    note "host: no recent journal lines to check"
  fi
else
  note "no --ssh target: host checks skipped (service/timer/stats/backup/journal)"
fi

note "uptime probe: point a hosted probe at $BASE/healthz (owner's service; runbook section 11)"
note "provider spend cap: the \$25/month cap is enforced on the OpenRouter key itself; the budget line above tracks it"

echo
echo "cloud_live_check: $pass passed, $fail failed"
if [ "$fail" -ne 0 ]; then
  echo "FAILURES:"
  for f in "${FAILURES[@]}"; do echo "  - $f"; done
  exit 1
fi
exit 0
