#!/usr/bin/env bash
# Public-repo safety scan: the repo is public, so tracked files must not
# carry personal details. Generic patterns (home paths, key material, token
# shapes) live here and are safe to publish - they describe shapes, not
# secrets. Site-specific patterns (e.g. the owner's home LAN IP, redacted
# from the tree on 2026-12-31) live in the gitignored `public-scan-deny`
# file, one extended regex per line, so CI (without that file) still runs
# the generic half and the local gate runs both.
# Usage: scripts/check_public.sh
set -euo pipefail
cd "$(dirname "$0")/.."

fail=0
scan() {
  # $1: description, $2: extended regex; scans tracked working-tree files.
  local hits
  hits="$(git grep -nE "$2" -- . ':(exclude)scripts/check_public.sh' 2>/dev/null || true)"
  if [ -n "$hits" ]; then
    echo "FAIL: $1"
    echo "$hits" | head -5
    fail=1
  fi
}

scan "home directory path" '/home/[a-z]'
scan "private key material" 'BEGIN [A-Z ]*PRIVATE KEY'
scan "github token shape" 'ghp_[A-Za-z0-9]{20,}'
scan "generic secret token shape" 'sk-[A-Za-z0-9]{20,}'

if [ -f public-scan-deny ]; then
  while IFS= read -r pattern || [ -n "$pattern" ]; do
    case "$pattern" in ''|\#*) continue ;; esac
    scan "site-specific deny ($pattern)" "$pattern"
  done < public-scan-deny
fi

if [ "$fail" -ne 0 ]; then
  echo "check_public: forbidden content found - the repo is public, remove it"
  exit 1
fi
echo "check_public: no forbidden content in tracked files"