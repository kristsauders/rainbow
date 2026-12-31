#!/bin/sh
# F12: story-page screenshot pack.
#
# Seeds a temp home with the http_story_page_regression_pack fixture (a
# story with gist, comparison, quotes, timeline, other sources and
# background), serves it with the release binary and captures headless
# Chrome screenshots:
#
#   docs/img/story-light.png  docs/img/story-dark.png        (README)
#   docs/shots/story-page/light-desktop.png   dark-desktop.png
#   docs/shots/story-page/light-mobile-390.png  dark-mobile-390.png
#
# Usage: scripts/story_shots.sh [base-port]
# Requires: sqlite3, a release build (built if missing), google-chrome or
# chromium (override with CHROME=...).
set -eu
cd "$(dirname "$0")/.."

BASE_PORT=${1:-8197}
BIN=./target/release/rainbow
CHROME=${CHROME:-}
[ -x "$BIN" ] || cargo build --release
if [ -z "$CHROME" ]; then
    for c in google-chrome chromium chromium-browser; do
        command -v "$c" >/dev/null 2>&1 && CHROME=$c && break
    done
fi
[ -n "$CHROME" ] || { echo "no chrome/chromium found; set CHROME=..." >&2; exit 1; }
mkdir -p docs/shots/story-page

seed_home() {
    theme=$1; dir=$2
    rm -rf "$dir"; mkdir -p "$dir"
    RAINBOW_HOME="$dir" "$BIN" init >/dev/null
    # The pre-paint script reads the theme from config into __rbConfig.
    sed -i "s/^theme = .*/theme = \"$theme\"/" "$dir/config.toml"
    sqlite3 "$dir/rainbow.sqlite3" <<'SQL'
INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created) VALUES
('https://example.com/f12-main','Bridge opens after long debate','The bridge opened after a long debate over the crossing.','The bridge opened after a long debate over the crossing. The plan was filed in January 2026 after years of negotiation. Officials said "the new span will cut travel times in half for the whole region" during the ceremony. The council approved the crossing in December 2026.','Alpha','world','en',100,10,1,1,0,1),
('https://example.com/f12-rel','Bridge opens after long debate ends','','The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.','Beta','world','en',99,9,1,1,0,1),
('https://example.com/f12-bg1','City bridge inspection draws fresh critics','','An inspection of the bridge drew fresh critics this month.','Gamma','world','en',50,8,1,1,0,1),
('https://example.com/f12-bg2','Debate over the bridge funding ends','','Funding for the bridge ended the debate over it.','Delta','world','en',40,7,1,1,0,1);
INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,created)
SELECT id,1,'The bridge opened after a long debate over the crossing.','extractive','[]','[]',1
FROM stories WHERE url='https://example.com/f12-main';
INSERT INTO story_comparisons(story_id,revision,body,model,citations,created)
SELECT m.id,1,
  'Alpha: The bridge opened after a long debate over the crossing.' || char(10) ||
  'Beta: The bridge finally opened, ending a debate that lasted many months.',
  'extractive',
  '[{"story_id":' || (SELECT id FROM stories WHERE url='https://example.com/f12-rel') ||
  ',"revision":1,"start":0,"end":66,"excerpt":"The bridge finally opened, ending a debate that lasted many months","checked":true}]',
  1
FROM stories m WHERE m.url='https://example.com/f12-main';
SQL
    sqlite3 "$dir/rainbow.sqlite3" \
        "SELECT id FROM stories WHERE url='https://example.com/f12-main'"
}

shoot() { # theme port id out w h
    "$CHROME" --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
        --window-size="$5,$6" --screenshot="$4" \
        "http://127.0.0.1:$2/story/$3" >/dev/null 2>&1
    echo "shot: $4"
}

port=$BASE_PORT
for theme in light dark; do
    dir=/tmp/opencode/story-shots-$theme
    id=$(seed_home "$theme" "$dir")
    RAINBOW_HOME="$dir" "$BIN" serve "127.0.0.1:$port" >/dev/null 2>&1 &
    srv=$!
    sleep 2
    shoot "$theme" "$port" "$id" "docs/shots/story-page/$theme-desktop.png" 1280 800
    shoot "$theme" "$port" "$id" "docs/shots/story-page/$theme-full.png" 1280 2000
    shoot "$theme" "$port" "$id" "docs/shots/story-page/$theme-mobile-390.png" 390 844
    case $theme in
        light) cp docs/shots/story-page/light-desktop.png docs/img/story-light.png ;;
        dark)  cp docs/shots/story-page/dark-desktop.png docs/img/story-dark.png ;;
    esac
    kill "$srv" 2>/dev/null || true
    wait "$srv" 2>/dev/null || true
    port=$((port + 1))
done
echo "story shots done"