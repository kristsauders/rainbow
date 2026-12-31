#!/bin/sh
# T80: feed-form screenshot pack (docs/shots/forms).
#
# Seeds a temp home with a controlled synthetic deck (no real article
# content), serves it with the release binary and feature.forms on, and
# captures headless Chrome screenshots of the Reading and Index layouts in
# light and dark, at desktop (1280) and mobile (390) widths:
#
#   docs/shots/forms/reading-light-desktop.png    reading-light-mobile-390.png
#   docs/shots/forms/reading-dark-desktop.png     reading-dark-mobile-390.png
#   docs/shots/forms/index-light-desktop.png      index-light-mobile-390.png
#   docs/shots/forms/index-dark-desktop.png       index-dark-mobile-390.png
#
# The deck is ordered by significance DESC, published DESC, id DESC; every
# story carries significance 10 and the same published day, so id DESC puts
# the lead first and the brief/long/standard cards follow in a known order.
#
# Usage: scripts/forms_shots.sh [base-port]
# Requires: sqlite3, a release build (built if missing), google-chrome or
# chromium (override with CHROME=...).
set -eu
cd "$(dirname "$0")/.."

BASE_PORT=${1:-8210}
BIN=./target/release/rainbow
CHROME=${CHROME:-}
[ -x "$BIN" ] || cargo build --release
if [ -z "$CHROME" ]; then
    for c in google-chrome chromium chromium-browser; do
        command -v "$c" >/dev/null 2>&1 && CHROME=$c && break
    done
fi
[ -n "$CHROME" ] || { echo "no chrome/chromium found; set CHROME=..." >&2; exit 1; }
mkdir -p docs/shots/forms

NOW=$(date +%s)
PUB=$NOW

seed_home() { # layout theme dir
    layout=$1; theme=$2; dir=$3
    rm -rf "$dir"; mkdir -p "$dir"
    RAINBOW_HOME="$dir" "$BIN" init >/dev/null
    # Theme and layout for the pre-paint boot script; forms on for the shot.
    sed -i "s/^theme = .*/theme = \"$theme\"/" "$dir/config.toml"
    sed -i "s/^layout = .*/layout = \"$layout\"/" "$dir/config.toml"
    printf '\n[feature]\nforms = "on"\n' >> "$dir/config.toml"
    # One real-looking source so the first-run welcome panel stays hidden
    # and the shot captures the cards (the URL is never fetched: the
    # scheduler's first tick is a full interval away).
    sqlite3 "$dir/rainbow.sqlite3" \
        "INSERT INTO sources(name,url,topic,enabled) VALUES('Example Daily','https://example.com/feed.xml','world',1);"
    # A controlled deck: lead, brief, standard, long, then a repeat rhythm.
    # All significance 10 and the same published day -> id DESC order.
    sqlite3 "$dir/rainbow.sqlite3" <<SQL
DELETE FROM stories;
INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) VALUES
(9008,'https://example.com/lead','Harvest report: grain yields above forecast across the region','A stored summary for the lede of the lead story.','$(printf 'x%.0s' $(seq 1 800))','Example Daily','world','en',$PUB,10,1,1,0),
(9007,'https://example.com/brief','Council delays the bus depot vote','Short brief summary.','tiny','Example Daily','world','en',$PUB,10,1,1,0),
(9006,'https://example.com/std1','River festival draws record crowds to the valley','A stored summary for the lede.','$(printf 'y%.0s' $(seq 1 500))','Example Daily','world','en',$PUB,10,1,1,0),
(9005,'https://example.com/long','The long read: how the grid held through the heat wave','A stored summary for the lede of the long read.','$(for i in $(seq 1 1600); do printf 'word '; done)','Example Daily','world','en',$PUB,10,1,1,0),
(9004,'https://example.com/brief2','Library opens a late reading room','Another brief summary.','shorter','Example Daily','world','en',$PUB,10,1,1,0),
(9003,'https://example.com/std2','Transit authority tests a night bus pilot','A stored summary for the lede.','$(printf 'z%.0s' $(seq 1 400))','Example Daily','world','en',$PUB,10,1,1,0),
(9002,'https://example.com/long2','The second long read: inside the repair yard','A stored summary for the lede.','$(for i in $(seq 1 1550); do printf 'word '; done)','Example Daily','world','en',$PUB,10,1,1,0),
(9001,'https://example.com/std3','Community garden posts spring planting dates','A stored summary for the lede.','$(printf 'w%.0s' $(seq 1 300))','Example Daily','world','en',$PUB,10,1,1,0);
SQL
}

shoot() { # port path out w h
    "$CHROME" --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
        --window-size="$4,$5" --screenshot="$3" \
        "http://127.0.0.1:$1$2" >/dev/null 2>&1
    echo "shot: $3"
}

port=$BASE_PORT
for layout in reading index; do
    for theme in light dark; do
        dir=/tmp/opencode/forms-shots-$layout-$theme
        seed_home "$layout" "$theme" "$dir"
        RAINBOW_HOME="$dir" "$BIN" serve "127.0.0.1:$port" >/dev/null 2>&1 &
        srv=$!
        sleep 2
        shoot "$port" "/feed" "docs/shots/forms/$layout-$theme-desktop.png" 1280 800
        shoot "$port" "/feed" "docs/shots/forms/$layout-$theme-mobile-390.png" 390 844
        kill "$srv" 2>/dev/null || true
        wait "$srv" 2>/dev/null || true
        port=$((port + 1))
    done
done
echo "forms shots done"