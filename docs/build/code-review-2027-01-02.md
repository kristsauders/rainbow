# Repository code review — 2027-01-02

Focus: security, performance and maintainability across the Rust
workspace, the scripts and the workflows. Read-only review plus a small
safe clean-up commit; the full gate was run after it.

## What was reviewed

- All 14 crates in the workspace (metrics below) — structural scan of
  every file plus deep reads of the security-critical paths: the HTTP
  request parser and router, `cloud_rate`, `cloud_logs`, `sealed_cache`,
  `admin`, `auth`, the fetch/SSRF guard, the remote model adapter, the
  cloud pipeline and the store.
- The 41 scripts and the 4 GitHub workflows.
- Automated scans: `cargo clippy -D warnings` (local + cloud feature),
  `cargo audit`, greps for `unsafe`, `unwrap/expect/panic!`,
  `TODO/FIXME`, SQL built by string formatting, `Command::new` call
  sites, file-path handling, lint allowances, oversized functions.
- Not a literal line-by-line reading of all 27.6k source lines; the
  findings below say what was examined closely.

## Size and shape

| Metric | Value |
|---|---|
| Workspace crates | 14 (4 are 1-2 line roadmap stubs: agent, tts, engine, server) |
| Rust source (non-test) | ~27.6k lines, 51 files |
| Rust tests | ~24k lines, 510 tests, all passing |
| Scripts | 41 files, ~9.5k lines (gates, demo, deploy, eval tools) |
| Binaries | `rainbow` (local reader, unchanged) and `rainbow-cloud` (feature `cloud`) |
| Front-end | one CSS file (25.5 KB), one JS IIFE bundle (~46 KB from 11 modules), no framework |

Dependency direction is clean: `core` / `config` / `fetch` / `extract` /
`store` / `llm` / `enrich` / `intel` / `ui` are small libraries;
`rainbow-cli` composes them; the UI crate has no logic.

## Strengths (verified)

- **No `unsafe` code anywhere.** No `unwrap()` / `expect()` / `panic!` in
  non-test source (0 hits in a scripted scan of every file before its
  inline test module; a raw grep confirms). Errors are values: `Result`,
  `Option`, reason-coded errors, best-effort `.ok()`.
- **No TODO/FIXME/HACK markers** in the crate sources.
- **Security encoded in structure, not just checked:** `LogEvent` is the
  closed field allowlist for logs; `admin_bind_addr()` is the single
  constructor for the admin listener (loopback only); the SSRF guard
  resolves once, pins the IP with `--resolve` and re-checks every
  redirect hop; `cloud_posture_errors()` refuses unsafe config at
  validate/start; the cloud rate buckets are bounded and never log
  addresses; the sealed cache renders bytes once per window so the edge
  cache is honest.
- **Deterministic seams:** clock, token-bucket step, sealed window,
  request parser and OPML parser are pure functions with unit tests and
  a fuzz seam — no hidden globals behind the behaviour.
- **Two builds, one repo:** the local reader's behaviour is pinned
  byte-for-byte by tests; the cloud build is a Cargo feature plus a
  runtime profile gate; `rainbow-cloud` refuses to start without
  `profile = "cloud"`.
- **Test discipline:** ~24k lines of tests for ~27.6k lines of source,
  including real-socket HTTP tests for both binaries and scripted
  security checks (`scripts/cloud_check.sh`, `scripts/check_public.sh`).
- **Docs tie code to decisions:** nearly every function carries a
  C-number or a dated reason, and `docs/decisions.md` holds the ADRs.

## Findings

| # | Area | Finding | Action |
|---|---|---|---|
| R1 | Dead code | W01 scaffolding `StoryId`, `SourceId`, `SubjectRef` in `lib.rs` was referenced only by one test; `rainbow_llm::call_with_retries` was a pre-remote "seam" exercised only by tests; `#[allow(dead_code)]` on `rainbow_fetch::fetch_url` was stale (it is used across crates). | Fixed: all three removed, with their tests; `SystemClock` stayed (it is used at `lib.rs:358`). |
| R2 | Perf / SQL | `cloud_search_rank_ids` read each story's gist with a correlated subquery. Measured 3.26 ms → 2.97 ms per query at 1.1k stories (~10%) with a `LEFT JOIN`. | Fixed: plain `LEFT JOIN ... ON story_id, revision`. |
| R3 | Maintainability | `router.rs::handle_inner` is a ~2,000-line dispatch function with all routes inline (`#[allow(clippy::too_many_lines)]`). It is readable because every route returns early, but it is the hardest file to navigate. | Recommended follow-up: split per-route handlers into small functions (`fn route_feed`, `route_story`, ...) inside a new `routes` module; the 510 tests and `cloud_check.sh` are the safety net. Mechanical, no behaviour change intended. |
| R4 | Maintainability | `lib.rs` is still ~7.9k lines after several modules moved out; it holds distinct concerns (ranking/gravity, search ranking, summaries + grounding, figures, timeline, budget claims, experiments). | Recommended follow-up: move these into named modules (`ranking.rs`, `search.rs`, `summary.rs`, `figures.rs`, `timeline.rs`, `experiments.rs`), re-exported from `lib.rs` so tests keep working. |
| R5 | Clutter | Four workspace members are 1-2 line roadmap stubs (`rainbow-agent`, `rainbow-tts`, `rainbow-engine`, `rainbow-server`), each an empty crate that still participates in builds. | Recommended: keep them documented as placeholders or drop them from `members` until real code lands. Low risk either way. |
| R6 | Maintainability | `scripts/cloud_check.sh` is a 1,677-line monolith covering C01-C22 checks. | Recommended: split by task into `scripts/checks/c*.sh` called from a thin driver. |
| R7 | Maintainability | `auth.rs` carries a hand-written SHA-256 (std-only, tested). | Acceptable as-is (no dependency, tested); if the dependency budget allows, prefer a vetted crate (`sha2`) for reviewability. |
| R8 | Maintainability | `#![cfg_attr(feature = "cloud", allow(dead_code, unused_imports))]` in `lib.rs` hides local-only helpers that are compiled but unreachable in cloud builds. | Documented in C01/C07; the clean fix is gating the remaining local-only helpers out of the cloud build (surface-trim task). Not urgent. |
| R9 | Docs drift | `cloud_rate.rs` module doc still said "first X-Forwarded-For entry" after the key moved to `X-Azure-SocketIP`. | Fixed in the 0.2.2 commit; docs/cloud-config.md and the runbook match. |
| R10 | Lint allowances | 13 `#[allow(clippy::too_many_lines | too_many_arguments)]` sites. | Mostly the big dispatch/import functions; they fall away with R3. Keep as-is otherwise (deliberate, commented). |
| R11 | Perf | `open_db()` opens a new SQLite connection (3 pragmas) per uncached request; `config_entries()` takes a mutex several times per request. | Opportunities (see `docs/build/cloud-perf-2027-01-02.md`): thread-local connection cache and an `Arc` config snapshot. Not blocking at current load. |
| R12 | Correctness | Spot checks: request parser rejects malformed lines/versions, duplicate Host/Origin, disagreeing Content-Length, oversize lines/headers/body; router escapes every dynamic string (`esc`/`esc_md`), short-link URLs only from http(s); SQL interpolation only integers/placeholder lists/fixed labels; `Command::new` call sites use fixed argv (curl, date, df, journalctl, ffprobe). | No bugs found; no change. |

## Clean-up commit

- Removed dead `StoryId`/`SourceId`/`SubjectRef`, removed the dead
  `call_with_retries` seam (and its test), dropped the stale
  `allow(dead_code)` on `fetch_url`; kept `SystemClock` (it is used).
- `cloud_search_rank_ids` uses a `LEFT JOIN` instead of the correlated
  subquery; renamed the w01 test to `w01_fetch_errors_read_as_expected`.
- Gate after: fmt, clippy (local + cloud), 510 workspace tests,
  validate_build, check_packet, validate_cloud_build, cloud_check,
  check_public, cargo audit (0 vulnerabilities).

## Suggested next passes (in order)

1. R3 + R4 (split `handle_inner` and `lib.rs` into modules) — the single
   biggest readability gain; keep behaviour identical and lean on the
   test suite.
2. R11 (connection cache + config snapshot) if uncached traffic grows.
3. R5/R6 (stub crates, check script split) — small tidy-ups.
4. Keep the conventions that make this repo pleasant to review: zero
   unwrap/panic in production paths, reason-coded errors, closed log
   fields, dated decision entries.
