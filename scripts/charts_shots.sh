#!/bin/sh
# T85: code-drawn chart screenshot pack (docs/shots/charts).
#
# Seeds a temp home with one synthetic story whose current-revision
# story_figures row carries a validated chart spec (two bars rows and a
# timeline row, every value grounded in a sentence in the body), serves it
# with the release binary and feature.charts on, and captures headless
# Chrome screenshots of the story page in light and dark at desktop (1280)
# and mobile (390) widths:
#
#   docs/shots/charts/reading-light-desktop.png    reading-light-mobile-390.png
#   docs/shots/charts/reading-dark-desktop.png     reading-dark-mobile-390.png
#
# The spec is written by hand here exactly as the figures job would store
# it after grounding: {type, label, value, unit, sentence} rows whose
# sentence appears verbatim in the body. No real article content.
#
# Usage: scripts/charts_shots.sh [base-port]
# Requires: sqlite3, a release build (built if missing), google-chrome or
# chromium (override with CHROME=...).
set -eu
cd "$(dirname "$0")/.."

BASE_PORT=${1:-8220}
BIN=./target/release/rainbow
CHROME=${CHROME:-}
[ -x "$BIN" ] || cargo build --release
if [ -z "$CHROME" ]; then
    for c in google-chrome chromium chromium-browser; do
        command -v "$c" >/dev/null 2>&1 && CHROME=$c && break
    done
fi
[ -n "$CHROME" ] || { echo "no chrome/chromium found; set CHROME=..." >&2; exit 1; }
mkdir -p docs/shots/charts

NOW=$(date +%s)

seed_home() { # theme dir
    theme=$1; dir=$2
    rm -rf "$dir"; mkdir -p "$dir"
    RAINBOW_HOME="$dir" "$BIN" init >/dev/null
    # Theme for the pre-paint boot script; charts on for the shot.
    sed -i "s/^theme = .*/theme = \"$theme\"/" "$dir/config.toml"
    printf '\n[feature]\ncharts = "on"\n' >> "$dir/config.toml"
    # One real-looking source so the first-run welcome panel stays hidden.
    sqlite3 "$dir/rainbow.sqlite3" \
        "INSERT INTO sources(name,url,topic,enabled) VALUES('Example Daily','https://example.com/feed.xml','world',1);"
    # One story with grounded sentences in the body, plus a current-
    # revision figures row whose spec holds the chart rows.
    sqlite3 "$dir/rainbow.sqlite3" <<SQL
DELETE FROM stories;
INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) VALUES
(9001,'https://example.com/charts','Harvest report: grain yields above forecast across the region','A stored summary for the chart story.','Harvest yields rose 12 percent to 4.5 million tons, the ministry said. Festival crowds reached 4.5 million in the valley. The ceasefire began on March 3 in the valley. Talks resumed on April 18 in the capital.','Example Daily','world','en',$NOW,10,1,1,0);
INSERT INTO story_figures(story_id,revision,figures,spec,model,created) VALUES
(9001,1,'[]','[{"type":"bars","label":"Harvest yields","value":"12","unit":"percent","sentence":"Harvest yields rose 12 percent to 4.5 million tons, the ministry said."},{"type":"bars","label":"Festival crowds","value":"4.5","unit":"million","sentence":"Festival crowds reached 4.5 million in the valley."},{"type":"timeline","label":"ceasefire began","value":"March 3","unit":"","sentence":"The ceasefire began on March 3 in the valley."},{"type":"timeline","label":"talks resumed","value":"April 18","unit":"","sentence":"Talks resumed on April 18 in the capital."}]','test-model',$NOW);
SQL
}

shoot() { # port path out w h
    "$CHROME" --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
        --window-size="$4,$5" --screenshot="$3" \
        "http://127.0.0.1:$1$2" >/dev/null 2>&1
    echo "shot: $3"
}

port=$BASE_PORT
for theme in light dark; do
    dir=/tmp/opencode/charts-shots-$theme
    seed_home "$theme" "$dir"
    RAINBOW_HOME="$dir" "$BIN" serve "127.0.0.1:$port" >/dev/null 2>&1 &
    srv=$!
    sleep 2
    shoot "$port" "/story/9001" "docs/shots/charts/reading-$theme-desktop.png" 1280 900
    shoot "$port" "/story/9001" "docs/shots/charts/reading-$theme-mobile-390.png" 390 844
    kill "$srv" 2>/dev/null || true
    wait "$srv" 2>/dev/null || true
    port=$((port + 1))
done
echo "charts shots done"