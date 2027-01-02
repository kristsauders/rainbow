#!/usr/bin/env bash
# Packet gate: full static/test suite plus packet-specific live checks.
# Usage: scripts/check_packet.sh [PACKET_ID]
# A packet with no case below still runs the full suite. Add a case when
# the packet is built; do not mark a packet done on the suite alone for
# ingest/UI/model packets (see docs/build/quality-gates.md).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/validate_build.py
bash scripts/check_public.sh

case "${1:-}" in
  I01)
    cargo test --workspace i01_ -- --nocapture
    cargo test --workspace t01_ -- --nocapture
    ;;
  T03)
    cargo test --workspace t03_ -- --nocapture
    ;;
  T05)
    cargo test --workspace t05_ -- --nocapture
    ;;
  T18)
    cargo test --workspace t18_ -- --nocapture
    ;;
  T17)
    cargo test --workspace t17_ -- --nocapture
    ;;
  T11)
    cargo test --workspace t11_ -- --nocapture
    ;;
  T07)
    cargo test --workspace t07_ -- --nocapture
    ;;
  T08)
    cargo test --workspace t08_ -- --nocapture
    ;;
  T09)
    cargo test --workspace t09_ -- --nocapture
    ;;
  T10)
    cargo test --workspace t10_ -- --nocapture
    ;;
  T12)
    cargo test --workspace t12_ -- --nocapture
    ;;
  T13)
    cargo test --workspace opml_roundtrip -- --nocapture
    ;;
  T14)
    cargo test --workspace t14_ -- --nocapture
    ;;
  T15)
    cargo test --workspace t15_ -- --nocapture
    ;;
  T16)
    cargo test --workspace t16_ -- --nocapture
    ;;
  T22)
    cargo test --workspace t22_ -- --nocapture
    ;;
  T27)
    cargo test --workspace t27_ -- --nocapture
    ;;
  T31)
    cargo test --workspace t31_ -- --nocapture
    ;;
  T21)
    cargo test --workspace t21_ -- --nocapture
    ;;
  T20)
    cargo test --workspace t20_ -- --nocapture
    ;;
  T19)
    cargo test --workspace t22_ -- --nocapture
    ;;
  I03)
    # Conditional-fetch decision and OPML escape roundtrip are unit tests;
    # the 304 gate itself was verified by double-ingesting the starter
    # pack in a temp home (see status.tsv evidence).
    cargo test --workspace i03_ -- --nocapture
    ;;
  I07)
    cargo test --workspace i07_ -- --nocapture
    ;;
  I05)
    cargo test --workspace i05_ -- --nocapture
    ;;
  I06)
    cargo test --workspace i06_ -- --nocapture
    ;;
  E02)
    cargo test --workspace e02_ -- --nocapture
    ;;
  R00)
    python3 scripts/release_receipt.py
    ;;
  E05)
    cargo test --workspace e05_ -- --nocapture
    ;;
  X04)
    sh scripts/smoke_clean.sh 8303
    ;;
  C13)
    # Cloud packaging: build the tarball (with systemd-analyze unit lint
    # and a clean-extraction validate), then run the package smoke - in a
    # clean container when a runtime and local image allow it, otherwise
    # in a temp home. Both scripts fail loudly on any missing check.
    bash scripts/cloud_package.sh
    bash scripts/cloud_smoke_container.sh
    ;;
  C15)
    # CD dry run: the forced-command wrapper's strict verb surface, the
    # stdin install CI sends, atomic flips across versions, single and
    # multi rollback, the stats verb and the driver's direct path - all
    # in a temp home (no systemd, no network, no root).
    bash scripts/cloud_deploy_dryrun.sh
    ;;
  C16)
    # Hosting IaC artifacts. The cloud-init templates must parse as YAML:
    # cloud-init is PyYAML and a plain scalar carrying a colon-space
    # silently kills first boot (this check caught a real C13 bug during
    # C16). The deploy/destroy scripts pass bash -n (shellcheck is not
    # installed on the build hosts, so bash -n is the floor). Where az is
    # present, main.bicep must build - API versions drift, and that drift
    # is exactly what the repo's check-the-outside-world rule wants caught.
    python3 - <<'PY'
import yaml
for f in ("deploy/cloud/user-data.yaml", "deploy/cloud/hetzner/user-data.yaml"):
    yaml.safe_load(open(f))
PY
    bash -n deploy/cloud/azure/deploy-cloud-azure.sh
    bash -n deploy/cloud/azure/destroy-cloud-azure.sh
    if command -v az >/dev/null 2>&1; then
      BICEP_OUT="$(mktemp "${TMPDIR:-/tmp}/rainbow-c16-bicep.XXXXXX.json")"
      az bicep build --file deploy/cloud/azure/main.bicep --outfile "$BICEP_OUT"
      rm -f "$BICEP_OUT"
    else
      echo "check_packet C16: az not found; skipping bicep build (run it where az is available)"
    fi
    ;;
  C17)
    # Production hardening + backup/restore drill. The syntax floor is
    # bash -n (shellcheck where available, noted when not); the temp-home
    # backup/restore drill must pass for real (binary + DB round-trip).
    # The host tools then run in report mode: their findings on a dev
    # host are printed, not gated - convergence is an origin-VM property
    # (the runbook says when each must pass clean).
    bash -n deploy/cloud/hardening.sh
    bash -n deploy/cloud/security_check.sh
    bash -n deploy/cloud/cloud-backup-offsite.sh
    bash -n scripts/cloud_backup_drill.sh
    if command -v shellcheck >/dev/null 2>&1; then
      shellcheck deploy/cloud/hardening.sh deploy/cloud/security_check.sh \
                 deploy/cloud/cloud-backup-offsite.sh deploy/cloud/cloud-backup.sh \
                 scripts/cloud_backup_drill.sh
    else
      echo "check_packet C17: shellcheck not installed; bash -n is the floor"
    fi
    bash scripts/cloud_backup_drill.sh
    echo "check_packet C17: hardening --check (report mode on this host)"
    bash deploy/cloud/hardening.sh --check \
      || echo "check_packet C17: dev-host drift above (expected off the origin VM)"
    echo "check_packet C17: security checklist (report mode on this host)"
    bash deploy/cloud/security_check.sh \
      || echo "check_packet C17: dev-host findings above (expected off the origin VM)"
    ;;
  C18)
    # Local cloud demo harness + Chrome flow check. The demo runs in its
    # non-interactive check mode from a temp home (start, curl the surface,
    # stop - nothing is left running); the flow check needs Chrome and the
    # Python websockets package and skips cleanly (exit 0) without them.
    CLOUD_DEMO_CHECK=1 bash scripts/cloud_demo.sh
    python3 scripts/cloud_flow_check.py
    ;;
  C21)
    # Performance, load and failure verification. The syntax floor is
    # bash -n (shellcheck where available, noted when not) plus a parse of
    # the two helper scripts; the live run then asserts the cloud-plan
    # section 5 budgets in a temp home (loopback only; the soak is off
    # unless --soak is passed, and Chrome/brotli skip cleanly).
    bash -n scripts/cloud_perf_check.sh
    if command -v shellcheck >/dev/null 2>&1; then
      shellcheck scripts/cloud_perf_check.sh
    else
      echo "check_packet C21: shellcheck not installed; bash -n is the floor"
    fi
    python3 -c "import ast; ast.parse(open('scripts/cloud_perf_load.py').read())"
    python3 -c "import ast; ast.parse(open('scripts/cloud_perf_paint.py').read())"
    bash scripts/cloud_perf_check.sh
    ;;
  C22)
    # Local-profile non-regression: the temp-home E2E re-proves the full
    # local surface after the cloud work (route/menu inventory, media
    # route, ask/research, pairing, preferences/diary, the feature-flag
    # list and defaults, local config behavior, local headers and binary
    # size). The real-Chrome reading flow (reading_flow_check.py) runs
    # separately in the gate (G17 case); this case adds the local
    # inventory. The script fails loudly on any missing check.
    bash scripts/cloud_local_regression.sh
    ;;
  X03)
    cargo test --workspace x03_ -- --nocapture
    ;;
  M04)
    cargo test --workspace m04_ -- --nocapture
    ;;
  M03)
    cargo test --workspace m03_ -- --nocapture
    ;;
  L04)
    cargo test --workspace l04_ -- --nocapture
    ;;
  L03)
    cargo test --workspace l03_ -- --nocapture
    ;;
  L02)
    cargo test --workspace l02_ -- --nocapture
    ;;
  L01)
    cargo test --workspace l01_ -- --nocapture
    ;;
  U03)
    cargo test --workspace u03_ -- --nocapture
    ;;
  U01)
    cargo test --workspace u01_ -- --nocapture
    ;;
  U02)
    cargo test --workspace u02_ -- --nocapture
    ;;
  X01)
    cargo test --workspace x01_ -- --nocapture
    ;;
  G17)
    # UI packet: browser check of the reading flow incl. position restore.
    # Skips cleanly (exit 0) when Chrome or websockets is absent.
    python3 scripts/reading_flow_check.py
    ;;
  G18)
    # Live health lines and the drill quick_check gate on a temp home.
    # health exits 1 on a fresh fixture home (feed-error issue), so the
    # output is captured first and grepped separately.
    BIN=target/release/rainbow
    [ -x "$BIN" ] || BIN=target/debug/rainbow
    TMP="$(mktemp -d)"
    RAINBOW_HOME="$TMP" "$BIN" init >/dev/null
    OUT="$(RAINBOW_HOME="$TMP" "$BIN" health || true)"
    echo "$OUT" | grep -q "db_mb="
    echo "$OUT" | grep -q "model_endpoint="
    echo "$OUT" | grep -q "newest_backup=never"
    RAINBOW_HOME="$TMP" "$BIN" drill | grep -q "drill ok"
    rm -rf "$TMP"
    ;;
  *)
    echo "check_packet: no packet-specific live check for '${1:-none}' yet; full suite passed"
    ;;
esac
