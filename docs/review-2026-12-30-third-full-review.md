# Third whole-project review and task list — 2026-12-30

Status: review only. Nothing built in this pass. Read this after
`docs/build/status.tsv` and `docs/build/handoff.md`. `ORIGINAL-BRIEF.md`
is verbatim and remains the North Star. All 40 original packets are
closed except E03, X01, X02 (evidence-blocked on owner decisions) and
R03 (blocked on hardware). CI is green (run 52768677319, after `b392dda`).

Verification done for this review: `cargo test --workspace` — 115 tests
pass. Source inspection only for the rest; no live server was run.

## What is genuinely solid

- Fetch safety (I01 hop-by-hop, no `curl -L`), conditional fetch/304,
  FTS with delete-before-upsert, body-change-only revisions, sealed
  pages, clustering with honest `why_clustered`, article fetch with
  fallback (`article_texts`, `maybe_fetch_article`), scheduler
  maintenance, pairing with SHA-256 and rate limiting, local-only
  model calls with `max_tokens: 2048`.
- The UI already has two layouts, a full-screen sheet, keyboard
  navigation, and a design study (`docs/design-study.md`,
  `docs/design-study.html`, `/design`). The earlier complaints about
  the crowded overlay and duplicated card metadata are addressed in
  the shipped CSS/JS.

## Findings, as tasks T32–T44

Order matters: T32–T34 are security/maintainability, T35–T38 are
architecture, T39–T41 are evidence gaps, T42–T44 are product gaps
found by this review. Do not skip ahead. Each task needs the full
closure gate in `docs/build/quality-gates.md` (fresh self-review,
fmt, clippy `-D warnings`, test suite, `validate_build.py`,
`check_packet.sh`, end-to-end check) before it is marked done.
T-tasks live in this file, not in `status.tsv`.

### T32 — Remove `unsafe-inline` from the CSP (carried over from T28)
`SECURITY_HEADERS` (main.rs:3122) still allows `script-src` and
`style-src` `'unsafe-inline'`. Inline handlers remain: 14
`onclick`/`onload`/`onsubmit` occurrences plus the inline
`<style>{css}</style>`, `<script>{js}</script>` and the pre-paint
theme script in `page()`. Move all handlers to `ui.js` event
delegation, serve CSS/JS as real assets (or keep inline but drop
`unsafe-inline` via nonces), and drop `'unsafe-inline'` from both
directives. Acceptance: CSP has no `unsafe-inline`; every page still
works (save, listen, feedback, ask, sheet, theme/layout switching);
a test asserts the header; E2E exercises one inline-handler action
through the new wiring.

### T33 — No remaining inline scripts in generated HTML
The pre-paint theme/layout script is still an inline `<script>` in
`page()` and in the story page. Convert it to an external asset or
a nonce'd script, and audit every other generated `<script>` and
`<style>` block. Acceptance: grep finds no inline `<script>` or
`<style>` in generated HTML except nonce'd ones; first paint still
applies theme/layout before content (test + screenshot).

### T34 — Split `main.rs` out of the 13 stub crates (rest of T29)
`crates/rainbow-cli/src/main.rs` is 10,821 lines with 381 functions.
Thirteen workspace crates (`rainbow-core`, `rainbow-store`,
`rainbow-fetch`, `rainbow-server`, `rainbow-llm`, `rainbow-extract`,
`rainbow-enrich`, `rainbow-agent`, `rainbow-intel`, `rainbow-engine`,
`rainbow-config`, `rainbow-tts`) are 1–2 line stubs, and all 115
tests live in the binary. Move code in dependency order: core types
first, then store, fetch, config, llm, extract, enrich, agent,
intel, engine, server, tts. Keep the binary as wiring only.
Acceptance: no stub crate remains under 50 lines of real code;
`main.rs` under 2,000 lines; full suite green with no test lost.

### T35 — HTTP integration tests over a real socket
There are no tests that start the server and speak HTTP. All route
behaviour (status lines, CSP, Host/Origin gates, pairing cookie,
sealed pages, `/api/*`) is covered only indirectly. Add an
integration test harness that binds an ephemeral port, seeds a temp
home, and asserts over real requests: every documented route returns
a valid status, CSP present on HTML, cross-site POST rejected,
pairing flow end to end, sealed page byte-identical on repeat.
Acceptance: the harness runs in `cargo test --workspace` and in
`check_packet.sh`; route-table test from the Phase 3 plan now exists.

### T36 — `subject_redirects` either exists or is removed from the design
`docs/architecture.md` line 76 still specifies a `subject_redirects`
table, but no such table or merge code exists; the store is
URL-keyed and clustering is title-similarity based. Decide: either
implement redirect/merge on clustering (with tests) or delete the
table from the architecture doc and record the decision in
`docs/decisions.md`. Acceptance: docs and code agree; no stale
schema claim remains.

### T37 — Performance budgets measured, not asserted
`docs/ui.md` §9 budgets (feed page 10 ms, first paint 100/300 ms,
story sheet 100 ms, <1% dropped frames over 500 stories) have no
recorded measurements behind them, and handoff.md line 95 still says
"500-story and screenshot acceptance not yet run" for an early
packet. Add a `scripts/perf_check.sh` that seeds 500 stories, times
`/feed`, `/story/{id}` and `/api/story/{id}`, and records numbers;
run it and record results in handoff. Acceptance: script in repo,
numbers recorded, any breach is a task, not silently ignored.

### T38 — Contrast table recorded for every pair
`docs/ui.md` §13 targets 7:1 for body text. Status evidence records
some pairs but no complete table for both themes, including
`--mut` on cards, focus ring, and button accent-text. Produce a
measured table (script or recorded values with method) for every
text/background pair in both themes; fix or reclassify any pair
below 4.5:1. Acceptance: table in `docs/ui.md` or a linked doc,
re-checked after any palette change.

### T39 — Live eval run against llama-swap (M03/M04 residual)
M03/M04 were closed with a deterministic responder because cold
loads on the shared llama-swap were forbidden. The live-model path
has never been exercised end to end. When the machine is idle and
the user asks: run one eval against `http://127.0.0.1:9292/v1`
only, `max_tokens: 2048`, no eviction of other models, warm/cold
separated, and record the result. Acceptance: recorded live run
with pins; if it fails, the route stays unchanged and the failure
is recorded.

### T40 — Real article-fetch evidence on the starter pack
Article fetch exists and is tested with fixtures, but there is no
recorded live run showing real articles fetched, stored, and
rendered (vs publisher description only). Run ingest with article
fetch enabled in a temp home, record how many stories got full
text vs description-only, and confirm the story page notice is
honest either way. Acceptance: recorded counts in handoff; a
fixture test for blocked/oversized article falling back cleanly.

### T41 — Refresh the design study against the shipped UI
`docs/design-study.md` describes a study and `/design` is served,
but the study predates the T10–T31 UI work (feedback controls,
pager, sheet focus trap). Re-check every claim in the study
against the current build, update screenshots, and confirm the
three directions still match what ships. Acceptance: updated study
with fresh screenshots for Reading and Index, light and dark,
desktop and mobile.

### T42 — Freshness path verified live with the scheduler on
Sealed pages and the "Newer stories" entry exist, but no recorded
live check shows new stories appearing via the scheduler while a
page is already sealed and delivered. Run the live server with
ingest enabled, deliver page 1, add a story, and verify the sealed
page is unchanged and the new story is reachable via the documented
freshness path. Acceptance: recorded E2E in handoff.

### T43 — Embedding provider still absent; decide the fallback story
Search falls back to a hashed CPU embedding because no real
embedding provider is configured. Either document the hashed
fallback as the permanent local default (with its limits) in
`docs/decisions.md`, or wire a local embedding endpoint behind
config with a test. Acceptance: decision recorded; no silent
pretence that embeddings are semantic.

### T44 — Dead or misleading docs audit
`docs/build/handoff.md` is over 870 lines and contains stale
claims (e.g. line 95, "500-story and screenshot acceptance not yet
run" for a closed packet; line 3323 comment "Host check is
informational for v1" in code). Audit docs and code comments for
stale statements, rewrite (not append), and keep handoff current.
Acceptance: no known-stale claim remains in docs or comments; the
audit itself is recorded in handoff.

## Blocked, unchanged

- E03 (TTS) — owner decision: `espeak-ng` or `piper`, from where,
  how big. Deferred until then.
- X01 (HTTPS) — owner decision: vendor a TLS crate or defer
  explicitly with a recorded reason.
- X02 (licensed video) — needs a licensed fixture clip and ffmpeg.
- R03 — needs a physical phone.

## Suggested build order

1. T32, T33 (CSP, one security surface).
2. T34, T35 (architecture; integration tests guard the split).
3. T36, T37, T38 (docs/evidence alignment).
4. T39–T41 (live evidence, only when the machine is idle).
5. T42–T44 (product gaps and cleanup).

When all of T32–T44 are done, do another whole-project review and
create the next task list. Do not push unless asked.
