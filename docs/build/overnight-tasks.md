# Overnight task queue (2026-12-30)

Clear, safe tasks for small local agents. Work top to bottom. After each
change run:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/validate_build.py
scripts/check_packet.sh
```

Rules: never push unless the owner asks in that session; never weaken the
fetch guard, access rules, grounding checks or privacy limits; never touch
`~/factory/private`; never restart `llama-swap` or `factory-agents`; ranking,
prompt and threshold changes need an evaluation plus a `docs/decisions.md`
entry. Record every finished item in `docs/build/improvements.md` and
`docs/build/handoff.md` with fresh test/e2e evidence.

## 1. Figure noise and timeline duplication (high value, small)

Story pages currently show up to four verbatim "figure" sentences, but
`extract_figures` accepts junk units (`17 anniversary`, `0 December`,
`2025 and`, `9 drone`) and repeats sentences that also appear in the
timeline. In `crates/rainbow-enrich/src/lib.rs`:
- Reject a figure when the following token is a stopword, month/weekday
  name, or pure punctuation (keep real units like `%`, `million`, `days`,
  `kg`, `billion`, `km`).
- Add tests for the bad examples and for real figures still surviving.
- Optionally pass timeline sentence set into the story render and drop
  figure sentences already shown in the timeline.
Acceptance: new unit tests, no broken number rows on story 906 in a
temp-home/live snapshot, full gates green.

## 2. Infinite-scroll and seen-tracking e2e (high value)

Add a committed browser e2e (headless Chrome or documented script) that:
- opens `/feed` in a temp home with >40 stories,
- scrolls to the bottom, verifies page-2 cards append without page
  navigation and no duplicate story ids,
- verifies visible cards POST `/api/seen` (check the `seen` table),
- reloads and verifies seen stories are ranked below unseen ones,
- takes light/dark desktop/mobile screenshots for the changed reading flow.
Put any reusable script under `scripts/` and document it in handoff.

## 3. Clustering audit with the new model budget (high value, read-only first)

With the 500/day budget, run read-only analysis of the live store:
- list title-similar pairs (>=2 shared meaningful tokens, different
  sources) that are not merged, sample 20 and label same/different,
- check whether cluster judgments are being produced, cached, and merged
  (only cached SAME may merge; no model call on the read path),
- verify multi-source events show both the gist and "How coverage differs"
  near the top on representative stories (e.g. 598/505, 608/714).
Do not change thresholds without writing an eval result in `docs/` and a
`docs/decisions.md` entry. Record findings and any safe bug fixes.

## 4. Gist/comparison coverage report (small)

Measure current-revision gist coverage on visible stories (`significance > 0`)
and comparison coverage for multi-source clusters after the scheduler runs.
Report counts, failed jobs, and any thin/stale cases. Fix enqueue bugs only;
prompt/threshold changes need an eval and decision entry.

## 5. Sheet gestures (medium)

Implement the specified sheet gestures in `crates/rainbow-ui/src/ui.js`:
swipe down at scroll top closes, tap outside the reader closes, horizontal
swipe moves to next/previous feed card when available. Scope handlers to
the sheet only; keep Escape/back/focus behavior. Add JS/CSS assertions and
a browser check.

## 6. Accessibility and alt text (medium)

- Add an optional alt argument to `rainbow media import` and carry it in
  asset metadata (schema migration + render), falling back to empty alt
  only for decorative media; update `assets_html` and tests.
- Verify keyboard focus order, 200% zoom, 44 px targets, and contrast on
  changed pages; run `python3 scripts/contrast_check.py`.

## 7. Code simplification seam (medium/large)

Move feed visit/read/seen composition (`active_visit`, `ensure_visit`,
`unseen_stories`, read/seen maps, anchor resolution) out of `main.rs` into
a small module or `rainbow-engine`/`rainbow-store` seam with tests. Keep the
single binary, routes and behaviors identical. Record the line-count
reduction in handoff. Prefer moving pure functions with no behavior change.

## 8. Scale and performance check (medium)

Build a 5,000-story fixture and measure: first clean feed composition,
`load_stories_learned_lite`, `unseen_stories`+dedupe, and page-2 fetch.
Extend `scripts/perf_check.sh` or add a repeatable bench. Only optimize
with before/after numbers; if a ranked id cache is added, invalidate it on
ingest/read/seen/preference changes and test that.

## 9. Backup script archive drill (small)

Add an e2e that runs `scripts/rainbow-scheduled-backup.sh` with the real
release/debug binary in a temp home containing a story and an asset, then
asserts the archive sidecar exists, retention keeps 14 pairs, and
`rainbow drill <archive>` passes. No live-data restore.

## 10. README and demo refresh (small)

Update README screenshots after the UI changes (gist/comparison near top,
sentence figures, infinite scroll), keep the product-page tone, and add a
small documented `scripts/demo_feed.sh` if it can regenerate the fixture
screenshots safely in a temp home. Verify no personal details enter the
repo.

## 11. Security/docs follow-ups (small, do not overreach)

- Add tests for provider endpoint redaction and one-time pairing reuse if
  not already covered.
- Optional `Secure` cookie setting when behind the local TLS proxy; keep
  plain loopback pairing working.
- LAN mutation auth remains an owner decision (T06); document only, do not
  silently break phone read/write behavior.
