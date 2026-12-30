#!/bin/sh
# X04 release packaging: build one artifact with local assets and
# built-in prompts, then verify it runs from a clean extraction.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

echo "Building release binary..."
cargo build --release -p rainbow-cli

BIN="./target/release/rainbow"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

echo "Staging release artifact..."
mkdir -p "$STAGE/rainbow"
cp "$BIN" "$STAGE/rainbow/"
cp README.md "$STAGE/rainbow/" 2>/dev/null || true
cp scripts/smoke_clean.sh "$STAGE/rainbow/"
chmod +x "$STAGE/rainbow/smoke_clean.sh"

echo "Creating tarball..."
tar -czf rainbow-release.tar.gz -C "$STAGE" rainbow

echo "Verifying extraction and run..."
VERIFY="$(mktemp -d)"
trap 'rm -rf "$VERIFY"' EXIT
tar -xzf rainbow-release.tar.gz -C "$VERIFY"
cd "$VERIFY/rainbow"
RAINBOW_HOME="$(mktemp -d)" ./rainbow init >/dev/null
RAINBOW_HOME="$(mktemp -d)" ./rainbow doctor | grep -q 'stories=' || { echo "FAIL: extracted binary doctor"; exit 1; }
cd - >/dev/null

echo "release ok: rainbow-release.tar.gz ($(du -h rainbow-release.tar.gz | cut -f1))"
