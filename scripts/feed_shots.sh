#!/bin/sh
# Feed screenshot pack (README + docs/shots).
#
# Seeds a temp home with the built-in fixture corpus (synthetic, no real
# article content), serves it with the release binary and captures headless
# Chrome screenshots:
#
#   docs/img/feed-light.png  docs/img/feed-dark.png        (README)
#   docs/shots/feed/light-desktop.png   dark-desktop.png
#   docs/shots/feed/light-mobile-390.png  dark-mobile-390.png
#
# Usage: scripts/feed_shots.sh [base-port]
# Requires: sqlite3, a release build (built if missing), google-chrome or
# chromium (override with CHROME=...).
set -eu
cd "$(dirname "$0")/.."

BASE_PORT=${1:-8199}
BIN=./target/release/rainbow
CHROME=${CHROME:-}
[ -x "$BIN" ] || cargo build --release
if [ -z "$CHROME" ]; then
    for c in google-chrome chromium chromium-browser; do
        command -v "$c" >/dev/null 2>&1 && CHROME=$c && break
    done
fi
[ -n "$CHROME" ] || { echo "no chrome/chromium found; set CHROME=..." >&2; exit 1; }
mkdir -p docs/shots/feed

seed_home() {
    theme=$1; dir=$2
    rm -rf "$dir"; mkdir -p "$dir"
    RAINBOW_HOME="$dir" "$BIN" init >/dev/null
    # The pre-paint script reads the theme from config into __rbConfig.
    sed -i "s/^theme = .*/theme = \"$theme\"/" "$dir/config.toml"
    # One real-looking source so the G26 first-run welcome panel (which the
    # /feed route shows when only the synthetic fixture source exists) stays
    # hidden and the shot captures the cards. The scheduler's first tick is a
    # full interval away, so this URL is never fetched during the shot.
    sqlite3 "$dir/rainbow.sqlite3" \
        "INSERT INTO sources(name,url,topic,enabled) VALUES('Example Daily','https://example.com/feed.xml','world',1);"
}

shoot() { # port path out w h
    "$CHROME" --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
        --window-size="$4,$5" --screenshot="$3" \
        "http://127.0.0.1:$1$2" >/dev/null 2>&1
    echo "shot: $3"
}

port=$BASE_PORT
for theme in light dark; do
    dir=/tmp/opencode/feed-shots-$theme
    seed_home "$theme" "$dir"
    RAINBOW_HOME="$dir" "$BIN" serve "127.0.0.1:$port" >/dev/null 2>&1 &
    srv=$!
    sleep 2
    shoot "$port" "/feed" "docs/shots/feed/$theme-desktop.png" 1280 800
    shoot "$port" "/feed" "docs/shots/feed/$theme-mobile-390.png" 390 844
    case $theme in
        light) cp docs/shots/feed/light-desktop.png docs/img/feed-light.png ;;
        dark)  cp docs/shots/feed/dark-desktop.png docs/img/feed-dark.png ;;
    esac
    kill "$srv" 2>/dev/null || true
    wait "$srv" 2>/dev/null || true
    port=$((port + 1))
done
echo "feed shots done"
