# Worker notes and progress log — 2026-12-31 queue

This is the shared notebook for small models working through
`docs/build/task-queue-2026-12-31.md`. Keep it short, factual, and current.

**Rules:**
- One worker claims at most **two tasks** at a time. Pick the lowest-ID
  eligible `queued` task whose dependencies are `done`.
- Write the claim row before editing; write the evidence row only after the
  full gate is green and the temp-home end-to-end check is recorded.
- Never put personal details, reading data, titles from the live corpus,
  learned preferences, private hostnames, or secrets here. Task IDs, test
  names, counts, and commands only. This repo is public.
- If a task needs an owner decision, mark it `blocked` with the exact question
  and move to the next eligible task. Do not guess.
- Update the task status column in `docs/build/task-queue-2026-12-31.md` when
  a task changes state, so the queue stays the single source of truth.

## Claim / completion log

| Task | Worker | Claimed (UTC) | Gate + e2e evidence | State |
|---|---|---|---|---|
| T63 | host-opencode | 2026-12-31 14:55 | see note below | done |
| T45 | host-opencode | 2026-12-31 15:10 | see note below | done |
| T46 | host-opencode | 2026-12-31 15:25 | see note below | done |
| T47 | host-opencode | 2026-12-31 15:40 | see note below | done |
| T50 | host-opencode | 2026-12-31 16:05 | see note below | done |
| T53 | host-opencode | 2026-12-31 16:30 | see note below | done |
| T54 | host-opencode | 2026-12-31 16:50 | see note below | done |
| T48 | host-opencode | 2026-12-31 17:10 | see note below | done |
| T49 | host-opencode | 2026-12-31 17:35 | see note below | done |
| T51 | host-opencode | 2026-12-31 17:55 | see note below | done |
| T52 | host-opencode | 2026-12-31 18:15 | see note below | done |
| T55 | host-opencode | 2026-12-31 18:40 | see note below | done |
| T56 | host-opencode | 2026-12-31 19:05 | see note below | done |
| T57 | host-opencode | 2026-12-31 19:25 | see note below | done |
| T58 | host-opencode | 2026-12-31 21:09 | see note below | done |
| T59 | host-opencode | 2026-12-31 21:14 | see note below | done |
| T60 | host-opencode | 2026-12-31 21:18 | see note below | done |
| T61 | host-opencode | 2026-12-31 21:20 | see note below | done |
| T64 | host-opencode | 2026-12-31 21:23 | see note below | done |
| T65 | host-opencode | 2026-12-31 21:25 | see note below | done |
| T66 | host-opencode | 2026-12-31 21:27 | see note below | done |
| T67 | host-opencode | 2026-12-31 21:29 | see note below | done |
| T69 | host-opencode | 2026-12-31 21:33 | see note below | done |
| T70 | host-opencode | 2026-12-31 21:36 | see note below | done |
| T71 | host-opencode | 2026-12-31 21:42 | see note below | done |
| T72 | host-opencode | 2026-12-31 21:46 | see note below | done |
| T74 | host-opencode | 2026-12-31 22:00 | see note below | done |
| T75 | host-opencode | 2026-12-31 22:04 | see note below | done |
| T76 | host-opencode | 2026-12-31 22:08 | see note below | done |
| T77 | host-opencode | 2026-12-31 22:13 | see note below | done |
| T78 | host-opencode | 2026-12-31 22:26 | see note below | done |
| T79 | host-opencode | 2026-12-31 22:33 | see note below | done |
| T80 | host-opencode | 2026-12-31 22:37 | see note below | done |
| T81 | host-opencode | 2026-12-31 22:42 | see note below | done |
| T82 | host-opencode | 2026-12-31 22:46 | see note below | done |
| T83 | host-opencode | 2026-12-31 22:49 | see note below | done |
| T84 | host-opencode | 2026-12-31 22:53 | see note below | done |
| T85 | host-opencode | 2026-12-31 22:58 | see note below | done |
| T86 | host-opencode | 2026-12-31 23:02 | see note below | done |
| T87 | host-opencode | 2026-12-31 23:10 | see note below | done |
| T88 | host-opencode | 2026-12-31 23:12 | see note below | done |
| T89 | host-opencode | 2026-12-31 23:15 | see note below | done |
| T90 | host-opencode | 2026-12-31 23:18 | see note below | done |
| T91 | host-opencode | 2026-12-31 23:21 | see note below | done |
| T92 | host-opencode | 2026-12-31 23:24 | see note below | done |
| T93 | host-opencode | 2026-12-31 23:28 | see note below | done |
| T96 | host-opencode | 2026-12-31 23:33 | see note below | done |
| T68 | host-opencode | 2026-12-31 23:35 | eval only: docs/eval-budget-retries-2026-12-31.md; owner decision pending | blocked |

### T63 — Feature flag foundation (done)
- Files: `crates/rainbow-config/src/lib.rs`, `config/rainbow.example.toml`.
- What changed: added `feature_enabled` (on only for "true"/"1"/"on",
  case-insensitive) and well-formed `feature.<token>` key acceptance in
  `parse_config` (ASCII alnum/`_`/`-`, ≤40 chars; other `feature.*` shapes
  stay unknown so `rainbow validate` rejects them). Example config documents
  all flag names, commented and off.
- Decision / deviation from card: none. CLI calls `rainbow_config` directly;
  no re-export shim needed.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 411 pass
  (3 new: t63_feature_enabled_only_on_true_1_on,
  t63_parse_config_accepts_feature_keys_and_rejects_typos,
  t63_feature_key_shape); validate_build ok (46 packets); check_public ok.
- End-to-end: temp-home `rainbow validate` accepts `feature.gravity = "on"`
  (exit 0, key listed); `feature. = "on"` exits 2 with unknown-key error.
  `experiment_run.py gravity` on a DB copy produces report.html with A/B
  probes 200 and identical page sizes.
- Follow-ups noticed: none.

### T45 — Unicode-safe offsets in feed and HTML parsers (done)
- Files: `crates/rainbow-extract/src/lib.rs`, `crates/rainbow-cli/src/main.rs`,
  `tests/fuzz.rs`, `tests/ingest.rs`, `tests/misc.rs`.
- What changed: `strip_submitted_by_lead_in`, `tag_attr`, and
  `strip_trailing_placeholder` now fold with `to_ascii_lowercase` so byte
  offsets in the folded copy stay identical to the original; the ASCII
  markers can no longer slice feed-controlled text mid-character.
- Decision / deviation from card: the exact repro yields "é rest" (the
  repro's remainder starts after " comments" and includes the é), not
  "rest" as the card's acceptance line loosely said; asserted as observed.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 413 pass
  (2 new tests + extended fuzz); validate_build ok; check_public ok.
- End-to-end: `scripts/smoke_clean.sh` ok (init x2, sources, doctor,
  serve 200, backup/restore). New tests:
  f17_unicode_lead_in_does_not_panic,
  g25_discover_feeds_unicode_attr_does_not_panic, plus pinned shapes in
  g27_unicode_fuzz_stays_panic_free_and_bounded.
- Follow-ups noticed: other `to_lowercase()` sites use contains/ends_with
  on the folded copy only; no offset slicing found beyond the three fixed.

### T46 — WAL-safe pre-migration backup (done)
- Files: `crates/rainbow-store/src/lib.rs`, `crates/rainbow-store/Cargo.toml`,
  `crates/rainbow-cli/src/tests/misc.rs`.
- What changed: `migrate()` now takes the `.pre-migration` safety copy with
  the SQLite online backup API (100-page chunks, 1 ms yield, quick_check on
  the copy, 0600 on Unix) instead of a raw `fs::copy` that loses committed
  frames living only in the `-wal` file. Any error removes the partial copy
  and returns a descriptive error. Added the rusqlite `backup` feature to
  rainbow-store.
- Decision / deviation from card: constants live in rainbow-store (the CLI's
  helpers are private to rainbow-cli; importing upward would cycle).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 414 pass
  (1 new); validate_build ok; check_public ok.
- End-to-end: new `migration_backup_includes_wal_commits` proves a
  WAL-mode DB with `wal_autocheckpoint=0` and an open writer produces a
  `.pre-migration` copy containing the WAL-only commit and passing
  quick_check. `scripts/smoke_clean.sh` ok (init, sources, doctor, serve
  200, backup/restore).
- Follow-ups noticed: T53 will centralize the 0600 permission handling.

### T47 — Refresh FTS and significance on re-ingest (done)
- Files: `crates/rainbow-store/src/lib.rs`, `crates/rainbow-store/Cargo.toml`,
  `crates/rainbow-cli/src/tests/misc.rs`, `docs/decisions.md`.
- What changed: `insert_story` now rebuilds the FTS entry whenever title,
  summary, or body changes (delete-before-upsert for external-content FTS),
  recomputes significance from the stored text on the conflict path, and
  persists the duplicate-body independence result on the conflict update.
  Metadata-only revisions stay revision-neutral, as pinned.
- Decision / deviation from card: significance recomputes on re-ingest only;
  first inserts keep the pipeline-provided score (the parser already scores
  parsed text, and the fixture seed carries curated values — recomputing
  there zeroed the seed corpus and broke day-marker tests). Recorded in
  `docs/decisions.md`.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 415 pass
  (1 new test + extended FTS test); validate_build ok; check_public ok.
- End-to-end: `smoke_clean.sh` ok. New `t47_significance_follows_reingested_text`
  (pipeline score kept on insert, marker title recomputes up, plain re-ingest
  recomputes down, no revision bump or snapshot); extended
  `i04_fts_matches_after_insert_and_revision` (title-only reindex).
- Follow-ups noticed: none.

### T50 — Canonical loopback-only model endpoint check (done)
- Files: `crates/rainbow-llm/src/lib.rs`, `crates/rainbow-cli/src/tests/misc.rs`,
  `docs/architecture.md` §8.
- What changed: `is_local_endpoint` now parses the endpoint instead of
  matching string prefixes: http scheme only, no userinfo/whitespace/control/
  percent characters, host must be 127.0.0.0/8, `::1`, or exactly
  "localhost" (case-insensitive), port 1-65535 (80 when omitted). The old
  prefix test accepted `127.attacker.example`, `localhost.attacker.example`,
  and the LAN ranges; all are refused now. `docs/architecture.md` §8 records
  the canonical check and that LAN servers are a separate owner decision.
- Decision / deviation from card: none.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 415 pass
  (e04 extended inline); validate_build ok; check_public ok.
- End-to-end: extended `e04_providers_local_only_and_versioned_prompts`
  with the card's bypass hosts (refused) and loopback forms including
  `[::1]`, `LOCALHOST`, and 127/8 addresses (allowed); smoke_clean ok.
- Follow-ups noticed: none.

### T53 — Private file permissions + repair (done)
- Files: `crates/rainbow-cli/src/main.rs`, `crates/rainbow-cli/src/commands.rs`,
  `crates/rainbow-cli/src/tests/backup.rs`, `docs/architecture.md` §9.
- What changed: new homes are private from the first byte: `open_db`
  tightens the home dir to 0700 and a freshly created DB to 0600;
  `cmd_backup` creates a 0700 destination dir and publishes 0600 backups;
  `cmd_restore` publishes the `.pre-restore` safety copy at 0600;
  `migrate`'s `.pre-migration` copy was already 0600 (T46). New
  `rainbow maintain permissions` walks the home and tightens dirs to 0700
  and reading-data files (`rainbow.sqlite3*`, `backup.sqlite3*`,
  `backups/rainbow-*.sqlite3`) to 0600; it never deletes or loosens.
- Decision / deviation from card: the walk tightens every directory under
  the home, not just `backups/`, matching "walks data_dir() and tightens
  those modes". Live-folder repair is still an explicit owner ops step.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 416 pass
  (1 new); validate_build ok; check_public ok.
- End-to-end: temp-home CLI run: `init` + `backup` produce 700 home and
  600 DB/backup; after `chmod 777/644` loosening, `maintain permissions`
  reports "tightened 7 path(s)" and stat shows 700/600 again. New test
  `t53_tighten_private_home_fixes_loose_modes` (modes, untouched config/
  assets, no deletes). smoke_clean ok.
- Follow-ups noticed: owner should run `rainbow maintain permissions`
  once on the live data folder (card step 3, deliberately not done here).

### T54 — Security headers on 503 overload response (done)
- Files: `crates/rainbow-cli/src/main.rs`, `crates/rainbow-cli/tests/http.rs`.
- What changed: the MAX_CONNECTIONS overflow response now emits
  `SECURITY_HEADERS` (CSP with `frame-ancestors 'none'`, nosniff,
  no-referrer) alongside the unchanged 503 status and empty body.
- Decision / deviation from card: none (no respond_status helper needed;
  one format! site).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 417 pass
  (1 new); validate_build ok; check_public ok.
- End-to-end: new `http_overload_503_carries_security_headers` holds
  partial connections until the cap sheds a probe, reads the whole 503
  response over a real socket, and asserts all four header families.
  smoke_clean ok.
- Follow-ups noticed: none.

### T48 — Search and Ask over fetched article text (done)
- Files: `crates/rainbow-store/src/lib.rs`, `crates/rainbow-cli/src/main.rs`,
  `crates/rainbow-cli/src/router.rs`, `crates/rainbow-cli/src/tests/jobs.rs`,
  `crates/rainbow-cli/tests/http.rs`.
- What changed: new contentless `article_fts` FTS5 table (SCHEMA +
  idempotent `add_article_fts` migration, both migrate branches).
  `write_article_success` maintains the index by rowid; new
  `search_article_fts` mirrors `search_fts`; `/search` unions feed-text
  and article hits (dedup, bm25 order kept), falls back to
  `load_stories_sorted` so significance-0 hits survive, and snippets come
  from `display_body`. `ask()` scores, quotes, and validates evidence
  against the display body. `try_prune_old_at` removes orphan
  `article_fts` rows by rowid.
- Decision / deviation from card: the significance-0 fallback pin lives in
  `tests/http.rs` (the /search route only runs end-to-end over a real
  socket); noted in the test's doc comment.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 419 pass
  (2 new); validate_build ok; check_public ok; check_packet full suite ok.
- End-to-end: new `search_and_ask_find_article_only_terms` (thin feed
  body + long article; article-only term found by the article index,
  Ask quotes it with a checked verbatim citation) and
  `search_fallback_keeps_significance_zero_hits` (real server, 6
  substantive stories, /search finds the significance-0 quokka story).
  smoke_clean ok.
- Follow-ups noticed: none.

### T49 — Move figures enrichment off the read path (done)
- Files: `crates/rainbow-store/src/lib.rs`, `crates/rainbow-cli/src/main.rs`,
  `crates/rainbow-cli/src/jobs.rs`, `crates/rainbow-cli/src/health.rs`,
  `crates/rainbow-cli/src/tests/jobs.rs`, `docs/architecture.md` §2/§3/§4.
- What changed: new revision-pinned `story_figures` cache (SCHEMA +
  idempotent `add_story_figures_table` migration, both migrate branches,
  retention cascade). `figures_for_story` is now a pure lookup of the
  current-revision row, falling back to the extractive pass with no model
  call and no budget claim; the model half moved to `generate_figures`,
  run by the new `figures` job kind (`enqueue_figures_jobs` queues visible
  stories lacking a current-revision row when a local provider is
  configured; `run_one_job` commits `write_figures` revision-pinned).
  `health_budget_issues` now covers `figures`.
- Decision / deviation from card: none. Figure JSON is hand-rolled with
  `serde_json` macros because rainbow-core carries no serde derive (same
  pattern as the rest of the codebase).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 422 pass
  (3 new); validate_build ok; check_public ok; check_packet full suite ok.
- End-to-end: temp-home CLI run with `agent.figures.strategy=model` and a
  local provider configured: `/story/13` answered 200 in single-digit ms,
  showed the extractive figure, and claimed zero figures budget units
  (read path model-free). New tests
  `figures_job_is_revision_pinned_and_read_path_is_model_free`,
  `figures_job_fails_cleanly_and_enqueues_without_provider`,
  `health_budget_issues_includes_figures`. smoke_clean ok.
- Follow-ups noticed: none.

### T51 — Job leases cover composite worst cases (done)
- Files: `crates/rainbow-cli/src/jobs.rs`, `crates/rainbow-cli/src/main.rs`
  (`ingest_limits` now `pub(crate)`), `crates/rainbow-cli/src/tests/jobs.rs`.
- What changed: new pure `lease_secs_for(kind, feed_count, article_timeout)`
  computes each kind's worst-case lease: model kinds 150; `comparison`
  `2*(10+timeout)+150` clamped [150,450]; `article` `10+timeout` floored 90;
  `ingest` `ceil(feed_count/3)*timeout+60`; else 60. `claim_job` now selects
  the candidate, computes the lease from the live enabled-feed count (fallback
  65) and `ingest_limits().0`, then leases with a conditional UPDATE that
  re-checks claimability, so the two-statement claim can never double-lease.
- Decision / deviation from card: feed_count is counted from the live sources
  table (the true set `cmd_ingest` sweeps) with the card's safe default of 65
  as fallback, rather than read from config (config carries no feed count).
  Lease-owner/requeue logic unchanged.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 422 pass
  (w05 extended, no new fn); validate_build ok; check_public ok; check_packet
  full suite ok.
- End-to-end: `w05_lease_covers_the_kind_worst_case` pins the pure formula for
  every kind plus the comparison/ingest worst cases, and verifies `claim_job`
  applies it against a live feed count; `w05_job_lease_reclaim_and_stale_reject`
  still green (ping keeps 60 s). smoke_clean ok.
- Follow-ups noticed: the ingest lease formula (per card) covers the feed
  sweep, not the optional per-story article-fetch phase that runs inside
  `cmd_ingest` when `fetch.articles.enabled=true` (off by default); an owner
  enabling it with many thin stories could outlast the ingest lease. Flagging
  for the owner rather than deviating from the card's pinned formula.

### T52 — Diversity loop guarantees three topics (done)
- Files: `crates/rainbow-cli/src/main.rs` (`feed_order_with`),
  `crates/rainbow-cli/src/tests/misc.rs`.
- What changed: the head-diversity pass now tracks head topics as owned
  occurrence counts and keeps swapping later stories in until the first ten
  carry three distinct topics (or candidates run out). A head story is only
  evicted when its topic still appears elsewhere in the head, so a swap never
  trades one topic away for another and the set stays honest.
- Decision / deviation from card: the card's literal `swap(i, head-1)` with a
  `HashSet<&str>` would (a) not borrow-check against the swaps and (b) evict
  an earlier swap when two topics must be added (the second swap lands on the
  same slot). Implemented a backward scan for a safe eviction slot instead;
  determinism and the major-event sort are preserved.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 423 pass
  (1 new); validate_build ok; check_public ok; check_packet full suite ok.
- End-to-end: `i05_diversity_swaps_enough_stories_for_three_topics` (ten
  world stories out-rank two late science/math stories; first ten end with
  three topics, count preserved). Existing `i05_significance_and_feed_order_baseline`
  and `l01_control_ranking_ignores_preferences_learned_does_not` still green.
  smoke_clean ok.
- Follow-ups noticed: none.

### T55 — Fast-path health/assets and once-per-process migrate (done)
- Files: `crates/rainbow-cli/src/router.rs` (`handle`), `main.rs` (`open_db`,
  `MIGRATED`), `tests/http.rs`.
- What changed: (1) the `/assets/*` and `/healthz` GET/HEAD branches moved
  ahead of `open_db()` — they are pure responses, so a warm server answers
  them without opening or migrating the DB. (2) `open_db` now runs `migrate`
  only when a new `static MIGRATED: OnceLock<()>` is unset, then sets it; a
  failed migration exits before setting it, so the next open retries. The
  per-connection pragmas (WAL, foreign_keys, busy_timeout) still run on every
  open. Each CLI invocation is a fresh process and `main` dispatches before
  touching the DB, so `init`/`maintain` still migrate through their first
  `open_db`.
- Decision / deviation from card: none on the implementation. One consequence
  surfaced: `migrate` also backfills the derived `story_tokens` index, and
  `refresh_story_tokens` only runs inside `insert_story`. Production writes
  go through `insert_story`, so the index stays in sync and migrate-once is
  safe; the two story-page tests that seed via raw SQL (out-of-band) now call
  `backfill_story_tokens` themselves to keep the index honest, exactly as
  production does. Related/background discovery reads `story_tokens`, so
  without this the seeded stories would have no "Other sources".
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 424 pass (1 new);
  validate_build ok; check_public ok; check_packet full suite ok.
- End-to-end: `health_and_assets_do_not_require_migration` makes the DB file
  mode 000 (any fresh open fails) and asserts `/healthz` and `/assets/ui.css`
  still answer 200 — fails without the fast path, passes with it.
  `http_route_table_statuses_and_csp` confirms the fast path keeps CSP /
  nosniff / referrer-policy. stress_check.py 960 requests (16x60) all 200,
  0 errors, 0 panics. perf_check.sh feed median 2.3 ms (under the 10 ms
  budget). smoke_clean ok.
- Follow-ups noticed: `stories_fts` is likewise only maintained by
  `insert_story`, not by a trigger; an out-of-band insert that bypasses
  `insert_story` would also miss the FTS index. Same production guarantee
  applies (all writes go through `insert_story`), so no action, noted for
  awareness.

### T56 — Semantic `<time>` matches local day dividers (done)
- Files: `crates/rainbow-cli/src/render.rs` (`iso_day`, new `iso_day_offset`,
  `relative_time`), `src/tests/render.rs`.
- What changed: `iso_day` now returns the LOCAL calendar day (via
  `unix_day_local` semantics), so the `<time datetime>` value is the same day
  the feed's day dividers use instead of drifting off UTC midnight. Added a
  pure `iso_day_offset(ts, offset_secs)` core (the card's "pure helper taking
  offset_secs") and `iso_day` delegates to it with `local_offset_secs()`.
  `relative_time`'s plain-date branch now uses the local day for both the
  published date and `this_year`.
- Decision / deviation from card: the card names `this_year` for
  `relative_time`; I also localized the published day in that branch, because
  leaving it on the UTC day would let the visible date contradict the local
  `<time datetime>` for stories published within a few hours of local
  midnight — exactly the mismatch F24 is closing. Empty-string-for-`ts<=0`
  kept.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 425 pass (1 new);
  validate_build ok; check_public ok; check_packet full suite ok.
- End-to-end: `iso_day_matches_local_divider_day` pins the acceptance case via
  the pure helper (04:00Z in EST -> "2026-12-30", UTC day would be
  "2026-12-31", divider day agrees); the existing `iso_day` formatting test
  moved to the pure helper at offset 0 so it stays host-independent. Live
  temp-home check on this America/New_York host: a story published
  2026-12-31T04:00:00Z renders `<time datetime="2026-12-30">`. smoke_clean ok.
- Follow-ups noticed: none.

### T57 — Infinite-scroll markers, research errors, popstate abort (done)
- Files: `crates/rainbow-ui/src/js/40-feed.js` (`loadMore`), `50-actions.js`
  (`researchPage`), `35-sheet.js` (popstate handler), `src/tests/render.rs`,
  `scripts/reading_flow_check.py`.
- What changed: `loadMore()` now selects `main .card, main .day-marker`, so
  pages 2+ keep their day dividers during infinite scroll; cards still dedupe
  by `data-id` while a day marker (carries no id) is always kept, inserted in
  document order before the sentinel. `researchPage()` checks the POST status
  and shows `pd.error || 'Could not start research.'` on failure, mirroring
  `researchSheet()`. The `popstate` handler calls `rbAbortAsk(); rbAbortRes();`
  before removing the sheet, so back navigation aborts pending Ask/Research
  fetches.
- Decision / deviation from card: none. The card's three implementation points
  map one-to-one onto the three edits.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 426 pass (1 new:
  `t57_feed_day_markers_research_status_popstate_abort`); validate_build ok
  (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: `reading_flow_check.py` fixture now spreads its 55 stories across
  local days (published ~1 day apart) so day dividers exist; the check asserts
  the `.day-marker` count grows across infinite scroll (20 -> 40) and every
  prior assertion (seen, head rotation, position restore, hide, keyboard skip)
  still passes. Bundle assertions pin the research status guard and the
  popstate abort in `tests/render.rs`.
- Follow-ups noticed: none.

### T58 — Content-version `boot.js` (done)
- Files: `crates/rainbow-cli/src/render.rs` (new `boot_version`, `page`),
  `router.rs` (boot.js cache header), `src/tests/media.rs`, `tests/http.rs`.
- What changed: `boot_version()` is a `OnceLock` over
  `asset_version(&layout_script())`, so the pre-paint boot script is
  content-versioned like css/js. `page()` now emits
  `<script src="/assets/boot.js?v={boot_version()}">` and the router serves
  `/assets/boot.js` with `max-age=31536000, immutable` (was `max-age=300`).
  The router already strips the query before matching the asset path, so the
  versioned URL resolves.
- Decision / deviation from card: the card lists `tests/media.rs`, but the
  e2e assertion in `tests/http.rs` pinned boot.js to the old `max-age=300`,
  so it was updated to the immutable header to match.
- Gate: fmt ok (after `cargo fmt` reflowed one long assertion); clippy -D
  warnings ok; cargo test --workspace 426 pass; validate_build ok (46
  packets); check_public ok; check_packet full suite ok.
- End-to-end: temp-home server — `/feed` references
  `/assets/boot.js?v=d653abc13fe37358`; `GET /assets/boot.js` returns
  `cache-control: public, max-age=31536000, immutable`;
  `GET /assets/boot.js?v=xyz` returns 200 (the query-stripped path still
  serves). A deploy now changes the boot URL immediately instead of leaving
  phones on the old pre-paint script for 5 minutes.
- Follow-ups noticed: none.

### T59 — Reject duplicate Host/Origin and bad HTTP version (done)
- Files: `crates/rainbow-cli/src/main.rs` (`parse_request_from`),
  `src/tests/misc.rs` (`t05_http_line_limits_and_head_flag`),
  `tests/http.rs`.
- What changed: the request line must now be exactly three tokens with
  `HTTP/1.0` or `HTTP/1.1` as the third; anything else is `Err(())`, which
  the router answers with 400. Duplicate `host` or `origin` header names
  (case-insensitive) are rejected as request smuggling, and duplicate
  `content-length` with differing values too; same-value Content-Length
  repeats are still tolerated.
- Decision / deviation from card: the existing `http_host_header_enforced`
  test sent a non-local Host by adding a second Host line, which now hits
  the duplicate rejection (400) before the host check. Its intent is a
  single non-local Host → 403, so it now sends that shape via a new `raw_req`
  helper in `tests/http.rs`. The duplicate-Host 400 acceptance got its own
  e2e test, `http_duplicate_host_is_rejected_with_400`.
- Gate: fmt ok (after `cargo fmt` reflow); clippy -D warnings ok; cargo test
  --workspace 427 pass (302 unit + 92 http + rest); validate_build ok (46
  packets); check_public ok; check_packet full suite ok.
- End-to-end: temp-home server — duplicate Host → 400, `HTTP/2` → 400,
  missing version → 400, extra request-line token → 400, normal `GET /feed`
  → 200.
- Follow-ups noticed: none.

### T60 — Correct doc drift and wire hermetic checks into CI (done)
- Files: `docs/architecture.md`, `docs/ui.md`, `.github/workflows/ci.yml`.
- What changed:
  - Architecture §3: `story_tokens` is now "title-token index for clustering
    (search is `stories_fts` + `embeddings`)" — it was labelled "search index",
    but the code only uses it for clustering (≥3 shared title tokens) and
    search runs on `stories_fts` BM25 + embeddings.
  - Architecture §10: dropped "None of those exist yet" and listed what now
    exists: `tests/fuzz.rs`, `scripts/contrast_check.py`,
    `scripts/stress_check.py`, `scripts/reading_flow_check.py`, and
    `l04_simulated_month_ages_out_unsaved_keeps_saved`. Property tests and axe
    runs stay recorded as direction.
  - UI §3: the `voice: source | system` field and computed-font test are now
    marked a queued proposal (T82/T83), not a shipped promise; today the
    distinction is typographic only.
  - UI §2/§4: reconciled with the shipped palette (no colors changed). §4 no
    longer claims "There is no brand accent": each layout carries one quiet
    accent (Reading warm brown, Index steel blue) on controls/badges/figure
    rules, links stay ink with the accent on hover, focus keeps its own hue.
    §2 keeps the generic-tell list but notes the Reading paper+serif is the
    study's deliberate direction with one quiet brown accent, not a vivid
    terracotta statement. Changing the palette itself stays owner-gated.
  - CI: new `checks` job runs `contrast_check.py`, `reading_flow_check.py`
    (skips cleanly without Chrome) and `check_packet.sh`. Comment records that
    `perf_check.sh`, `perf_scale_check.sh` and `stress_check.py` stay
    manual/nightly (warm machine + corpus copies).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 427 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
  ci.yml parses as valid YAML; both Python checks pass locally (contrast ok,
  reading-flow ok with Chrome present).
- End-to-end: doc audit — no leftover "search index" label, "no brand accent"
  claim, or "None of those exist yet"; the only `voice: source | system`
  mention is inside the T82/T83 proposal sentence.
- Follow-ups noticed: none.

### T61 — Budget retry telemetry and honest health wording (done)
- Files: `crates/rainbow-cli/src/health.rs`, `commands.rs`,
  `src/tests/jobs.rs`.
- What changed:
  1. `health_budget_issues`: the `cluster` exhaustion message no longer
     claims an extractive fallback that does not exist. It now reads
     "cluster daily budget exhausted (u/l); candidate pairs are skipped or
     fail until the UTC day boundary", matching `generate_cluster_verdict`
     (returns None → job fails for retry) and `cluster_candidates` (skips
     same-day-failed pairs until the UTC boundary). The other tasks keep
     "using extractive fallback", which is true for them.
  2. `health_job_issues`: each of the three newest failure lines now appends
     the job's recorded `last_error` (truncated to 80 chars; plain text, not
     HTML, so no escaping), so the health log and `rainbow health` show why a
     job failed, not just that it did.
  3. `cmd_health`: new informational `failed_attempts_24h=N`
     (`SUM(attempts) WHERE status='failed' AND done_at > now-86400`) in the
     main stats line, making retry budget spend visible without changing any
     accounting. Failed jobs always carry `done_at` (set when marked failed),
     so the card's window is exact.
- Decision / deviation from card: `cmd_health` hit clippy's 100-line budget
  with the new field, so the per-kind job-failure reporting moved verbatim
  into a new `emit_job_failure_lines` helper. Behaviour unchanged; no
  ranking/budget semantics touched.
- Tests: `h8_failed_job_warning_breaks_down_by_kind_and_names_newest` now
  seeds `last_error` values (incl. a >80-char one) and asserts the reason is
  appended and truncated; new `health_budget_cluster_message_is_honest`
  pins the cluster wording and the absence of "extractive fallback".
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 428 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: temp home with one failed job (attempts=3, last_error set) —
  `rainbow health` prints `failed_attempts_24h=3` and
  `job failures 24h: summary=1 latest_error=llama-swap returned 429: model busy`.
- Follow-ups noticed: none.

### T64 — Validate `story_id` in `/api/feedback` (done)
- Files: `crates/rainbow-cli/src/router.rs` (`/api/feedback`), `tests/http.rs`.
- What changed: `/api/feedback` now requires a present, positive `story_id`
  (else 400 `story_id required`, matching `/api/save`), and a positive id
  that is absent from `stories` gets 404 `{"error":"story not found"}`. The
  valid-kind check is unchanged and still runs first. `record_feedback` (which
  writes both a `feedback` row and a `diary` row) is only reached once the
  story exists, so no diary row is ever written for an invalid id — the early
  returns make that structural, not incidental.
- Decision: missing/non-positive id is a 400 "story_id required" (consistent
  with `/api/save`), while a positive-but-absent id is a 404 "story not found"
  (the card's wording). The card allowed 404 or 400 for the absent case; 404
  is the more precise status.
- Tests: `http_feedback_api_records_and_validates_kind` extended with
  `story_id: -1` (400), `999999` (404 + "story not found"), and missing
  `story_id` (400); the valid-id and bad-kind cases are unchanged.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 428 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: temp-home server — absent id 999999 → `404 {"error":"story not
  found"}`, negative id → 400, missing id → 400.
- Follow-ups noticed: none.

### T65 — ASCII-safe error truncation in Sources page (done)
- Files: `crates/rainbow-cli/src/render.rs` (`sources_html`),
  `src/tests/render.rs`.
- What changed: the Sources page truncated an `error:` reason with
  `&reason.trim()[..90]`, a **byte** slice. When a multi-byte UTF-8 character
  straddled byte 90 the slice index was not a char boundary and the page
  panicked (500 on `/sources`). It now truncates with
  `chars().take(90).collect::<String>()` (char-boundary safe), matching the
  `chars().take()` pattern used for the feed lede, and the length guard counts
  chars, not bytes.
- Decision: none beyond the card; this is a pure crash fix.
- Tests: new `sources_html_renders_multibyte_error_reason_without_panic`
  seeds a reason of 31 ASCII bytes + 60 three-byte chars (91 chars / 211
  bytes, so both old and new code truncate) and asserts the page renders with
  the ellipsis and the leading ASCII intact. Verified the fixture lands byte
  90 mid-character, so the old slice genuinely panicked — the test is a real
  regression guard, not a vacuous pass.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 429 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: covered by the unit test (the panic was in `sources_html`
  itself); `/sources` rendering is otherwise unchanged.
- Follow-ups noticed: none.

### T66 — Decode entities in JSON Feed `content_html` (done)
- Files: `crates/rainbow-extract/src/lib.rs` (`parse_feed`, JSON Feed
  branch), `crates/rainbow-cli/src/tests/ingest.rs`.
- What changed: the JSON Feed `content_html` branch ran
  `strip_tags(&strip_read_more_anchors(&strip_non_text_blocks(h)))` but never
  decoded HTML entities, so a body like `Sales &amp; profits` was stored with
  the raw `&amp;` (and `&#8217;` etc.) instead of real characters. It now
  wraps the expression in `decode(&…)`, matching the RSS branch, before
  `normalize_feed_text` and `truncate_lead`. `content_text` and `summary`
  paths are unchanged.
- Decision: `decode` goes after `strip_tags` (the card's exact edit), so the
  stored body shows decoded characters; render-time `esc()` still protects the
  output.
- Tests: new `parse_feed_decodes_content_html_entities` feeds a JSON Feed
  whose `content_html` holds `&amp;` and `&#8217;`, and asserts the body has
  `Sales & profits` and `board’s verdict` (U+2019) with no raw entity left.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 430 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: covered by the unit test (parse_feed is a pure function); no
  read-path change.
- Follow-ups noticed: none.

### T67 — Timezone-aware feed date parsing (done)
- Files: `crates/rainbow-core/src/lib.rs` (`parse_date`, new `tz_offset_secs`),
  inline `#[cfg(test)]` module in the same file.
- What changed: `parse_date` now subtracts the timezone offset so the stored
  epoch is UTC.
  - ISO branch: peels a trailing `Z` or `±hh[:]mm` / `±hhmm` offset off the
    time part and subtracts it (`2026-12-31T04:00:00+02:00` == `…T02:00:00Z`).
  - RFC 1123 branch: reads the token after the time as the zone and maps the
    US abbreviations (GMT/UTC 0, EST/CDT −5, EDT −4, CST/MDT −6, MST/PDT −7,
    PST −8) plus numeric `±hhmm` offsets.
  - Unrecognised zones and out-of-range (±14h) offsets fall back to UTC (0),
    as before, so a weird feed never misdates a story or overflows the math.
- Decision / deviation from card: the card lists `tests/misc.rs` and
  `tests/ingest.rs`, but `parse_date` is a pure function in rainbow-core whose
  existing unit tests live in that crate's inline `#[cfg(test)]` module, so the
  new `parse_date_applies_timezone_offsets` test went there, next to the
  function. The existing `cdata_and_dates` (rainbow-cli) and
  `parse_date_short_month_inputs_return_none_without_panicking` tests are
  unchanged and still pass. Clippy's `match_same_arms` required grouping the
  abbreviation arms by identical offset value (GMT/UTC fold into the 0
  wildcard).
- Tests: new `parse_date_applies_timezone_offsets` covers ISO `+02:00`,
  `−05:00`, `+0200`, `+05:30` (prior-day roll), RFC 1123 EST/PDT, GMT/UTC,
  an unrecognised zone, and an out-of-range offset. Offset math cross-checked
  against Python `datetime`.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 431 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: parse_date is a pure function; the existing `cdata_and_dates`
  test exercises it through `parse_feed` with a `pubDate`. Live impact is
  limited to future ingests of feeds carrying explicit non-zero offsets (most
  feeds use GMT/+0000/Z, which are unchanged).
- Follow-ups noticed: none.

### T69 — Avoid article-body reads in summary enqueue (done)
- Files: `crates/rainbow-cli/src/jobs.rs` (`enqueue_head_summaries`,
  `enqueue_visible_summaries`), `crates/rainbow-cli/src/tests/jobs.rs`.
- What changed: both summary-enqueue paths ran `display_body(conn, &story)`
  per candidate, which reads `article_texts` on every story. The thin-floor
  check now inspects the stored feed body (`story.body`, already in memory
  from `get_story`) first and only calls `display_body` when that body is
  thin: `if story.body.chars().count() < 160 && display_body(...).chars().count() < 160`.
  A thick-feed story (the common case) gists without an `article_texts` read.
- Decision / deviation from card: the card also suggested adding
  `AND LENGTH(body) >= 160` to the SQL candidate queries "where appropriate".
  I did NOT add that filter, because it would change enqueue decisions: the
  backlog drain (main.rs ~1958) fetches articles for thin-feed stories, so a
  thin-feed story with a rich article is enqueued today via its article; an
  SQL `LENGTH(body) >= 160` filter would drop it. The per-candidate
  feed-body-first check achieves the card's goal (no article read for thick
  stories) while preserving exact decisions. The card's test name
  `uses_article_only_when_feed_body_thin` endorses the feed-body-first
  semantics. Caps untouched. One degenerate divergence: a story with a thick
  feed body AND a stored article under 160 chars would now enqueue (before,
  it skipped on the thin article); that state is not produced by any fetch
  path in practice and the card's test name accepts feed-body-first.
- Tests: new `enqueue_visible_summaries_uses_article_only_when_feed_body_thin`
  covers three cases — thin feed + rich article (enqueued via article), thin
  feed + no article (not enqueued), thick feed + no article (enqueued on the
  feed body alone) — and asserts the queued payload ids.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 432 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: pure enqueue-logic change; exercised by the unit test. No
  render/read-path change. Live effect is fewer `article_texts` reads per
  scheduler tick.
- Follow-ups noticed: none.

### T70 — Per-peer rate limits (done)
- Files: `crates/rainbow-cli/src/auth.rs` (new `RateLimiter` + `RATE_LIMITER_CAP`),
  `crates/rainbow-cli/src/main.rs` (statics + re-export), `crates/rainbow-cli/src/router.rs`
  (peer IP + four call sites), `crates/rainbow-cli/src/tests/misc.rs`, `crates/rainbow-cli/tests/http.rs`.
- What changed: the four expensive-endpoint rate limits (pair 10/min, ask 20/min,
  research 20/min, discover 6/min) were process-global `Mutex<Option<(i64,u32)>>`
  windows, so one busy client could exhaust every other client's allowance. They
  are now keyed by peer IP. `handle` computes `peer_ip` from `stream.peer_addr()`
  (fail-safe loopback if unreadable) and each endpoint calls
  `RateLimiter::allow(peer_ip, now, limit)`. `RateLimiter` wraps the pure
  `window_rate_allowed` with a `HashMap<IpAddr, Option<(i64,u32)>>` capped at
  256 peers; past the cap a new peer evicts the oldest window. Limits, window
  length, and the "refused request is not counted" rule are unchanged.
- Decisions / deviations from card:
  - The card's map shape was `HashMap<IpAddr, (i64, u32)>`; I store
    `Option<(i64,u32)>` per peer so the existing pure `window_rate_allowed` (and
    its unit test) is reused verbatim as the per-window logic. Immaterial shape
    difference.
  - `HashMap::new()` is not const in this toolchain, so the statics are
    `LazyLock<Mutex<RateLimiter>>` (runtime init) rather than plain `Mutex`.
  - `window_rate_allowed` is no longer called from `router.rs`, so it left the
    crate-root re-export; `tests/misc.rs` now imports it (and `RATE_LIMITER_CAP`)
    directly from `crate::auth`.
  - The card's "two different loopback-bound client IPs do not share a quota"
    could not be driven over real HTTP: this toolchain's `std::net` has no
    `TcpSocket` (verified by compile), so a client cannot bind a second loopback
    source address, and `socket2` is not a dependency. I used the card's stated
    alternative, injected peer keys: the `RateLimiter` unit test drives two
    distinct `IpAddr` keys to prove independent quotas and per-peer limit. The
    http.rs test proves one real client still hits 429 end to end.
- Tests: new `rate_limiter_keys_by_peer_and_bounds_memory` (misc.rs — peer 1
  exhausts its window while peer 2 stays allowed; filling to the 256 cap and
  adding one more peer evicts instead of growing/panicking) and
  `http_pair_rate_limit_hits_429_for_one_client` (http.rs — 10 pair requests
  allowed, 11th is 429). Existing `t27_sha256_and_window_rate_limit` preserved
  unchanged.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 434 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: the http.rs test exercises the real serve binary and the pair
  endpoint. Live effect: a single abusive client can no longer lock out the rest
  of the LAN on pair/ask/research/discover.
- Follow-ups noticed: none.

### T71 — CSPRNG pairing codes and checked session insert (done)
- Files: `crates/rainbow-cli/src/auth.rs` (new `pairing_code_from`, `issue_session`
  insert check, `cmd_pair` result handling), `crates/rainbow-cli/src/main.rs`
  (`issue_pairing` rewrite + re-export), `crates/rainbow-cli/src/tests/auth.rs`,
  `crates/rainbow-cli/src/tests/misc.rs`.
- What changed:
  - `issue_pairing` used to mint a guessable code from `nanos ^ (pid << 32) ^
    now()`. It now reads 8 bytes from `/dev/urandom` via the new
    `pairing_code_from` reader (the `session_token_from`-style seam, 8 bytes →
    16 hex chars) and returns `Result<(i64, String), String>`. There is
    deliberately no clock+pid fallback: if urandom or the insert is unavailable
    it returns `Err` and mints nothing (fail closed). The insert result is now
    checked too.
  - `issue_session` ignored its `INSERT` (`let _ = …`) and always returned the
    token; it now checks the insert and returns `None` on failure, so a session
    whose row could not be written is never handed out.
  - Preserved: one-time redemption (`consume_pairing` unchanged), 15-minute
    expiry (`now() + 15 * 60`), and SHA-256-only storage (`sha256_hex`).
- Decisions / deviations from card:
  - Added `pairing_code_from` (8-byte reader) beside `session_token_from`
    (16-byte); the card asked for an 8-byte "session_token_from-style reader".
  - The card's "Failing reader test for issue_pairing": `issue_pairing` opens
    `/dev/urandom` internally, so the failure path is not injectable at that
    level. The new test drives `pairing_code_from` — the exact entropy seam
    `issue_pairing` uses — with `Failing`/empty/short readers, mirroring the
    existing `g10` test of `session_token_from`. It proves no entropy → no
    code, so pairing refuses rather than minting a guessable one.
  - `issue_pairing`'s return type changed to `Result`, so `cmd_pair` (prints or
    exits 1 on Err) and six test call sites were updated with `.expect(...)`.
- Tests: `t12_pair_issues_session_cookie_and_session_validates` updated for the
  Result and now asserts the code is 16 hex chars; new
  `t71_pairing_code_fails_closed_without_randomness` (Failing/empty/short
  sources refuse; 8 bytes become a 16-char hex code). `g10_session_token_fails_
  closed_without_randomness` preserved unchanged. The http pairing-flow test
  exercises the live `rainbow pair` → `issue_pairing` path end to end.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 435 pass;
  validate_build ok (46 packets); check_public ok; check_packet full suite ok.
- End-to-end: `http_pairing_flow_issues_cookie` spawns the real binary, runs
  `rainbow pair`, and redeems the code over HTTP, so the CSPRNG path is
  exercised against the live serve process.
- Follow-ups noticed: none.

### T72 — Prune after ingest; honest ingest counts (done)
- Files: `crates/rainbow-store/src/lib.rs` (`StoryWrite` enum, `insert_story`
  return, `story_write_category` helper), `crates/rainbow-cli/src/ingest.rs`
  (counters, insert loop, prune call), `crates/rainbow-cli/src/main.rs`
  (`auto_prune_if_due` now `pub(crate)`), `crates/rainbow-cli/src/tests/ingest.rs`,
  `crates/rainbow-cli/tests/http.rs`.
- What changed:
  - `insert_story`/`insert_story_body` now return
    `Result<StoryWrite, String>` with a `StoryWrite::{New, Revised,
    Unchanged}` enum: first sight of a URL is New; an existing URL whose
    body actually changed is Revised (the revision bump); an identical or
    whitespace-only re-ingest is Unchanged. The F17 stub-degradation case
    keeps the stored substance and is honestly Unchanged (nothing in the
    store moved). The category lives in a small `story_write_category`
    helper to keep `insert_story_body` under the 100-line budget.
  - `cmd_ingest` counts the three outcomes and prints
    `Ingest complete: N new, M revised, K unchanged (deduped by URL).`
    instead of counting every successful write as "stored". An `Err` write
    skips the item (and its optional article fetch) as before.
  - A scheduled tick (`cmd_ingest(&[])`, i.e. no URLs — the scheduler job
    path and the serve-loop ingest) ends with `auto_prune_if_due`, so newly
    ingested old-dated items respect the 30-day window. A manual
    `rainbow ingest <url>` does not prune (args non-empty). The scheduler
    also calls `auto_prune_if_due` in its own pass; the maintenance-table
    day gate makes the duplicate harmless.
- Decisions / deviations from card:
  - The card's test spec ("temp-home ingest with an old-dated feed item";
    "double-ingest prints 0 new / N unchanged") needs a feed the test can
    fetch. The SSRF guard refuses loopback/private targets before any
    network (a security invariant I must not weaken), and no feed-server
    seam exists, so the end-to-end feed path is not drivable hermetically.
    Closest faithful coverage instead:
    1. `t72_insert_story_reports_new_revised_unchanged` (unit) pins the
       exact count semantics at the `insert_story` seam: New -> Unchanged
       (identical) -> Unchanged (whitespace-only, I04) -> Revised (real
       change) -> Unchanged, plus the F17 stub case staying Unchanged with
       the stored substance intact.
    2. `t72_scheduled_ingest_prunes_old_story_but_manual_does_not`
       (temp-home, real binary) runs a scheduled `rainbow ingest` with a
       60-day-old story and a loopback source the SSRF guard refuses: the
       tick prints the honest counts line, prunes the old story, and
       records `last_auto_prune`. A manual `rainbow ingest <url>` on a
       fresh home leaves the old story and records no prune — pinning the
       card's "not manual" clause.
- Tests: 2 new (437 total). Existing `insert_story` callers (seed,
  concurrency test, router/jobs fixtures) compile unchanged; the seed call
  ends in `.ok()` and the `.unwrap()` call sites only needed the new return
  type. No behavior change for callers that ignored the result.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 437 pass;
  validate_build ok (46 packets); check_packet full suite ok.
- Follow-ups noticed: the serve-loop's own `cmd_ingest(&[])` (main.rs
  scheduler thread) now prunes on its tick too — intended, same day gate.

### T74 — Expand browser-JS e2e coverage (done)
- Files: `scripts/reading_flow_check.py` only. No Rust changes (the card
  listed `src/tests/render.rs` as a possible file; the JS behaviors checked
  here are already pinned server-side by the render.rs unit tests, and the
  browser check needed no new Rust surface).
- What changed: the CDP check now covers, on the live /feed document with
  real trusted key events (`Input.dispatchKeyEvent`), everything the card
  names:
  - Sheet: opening via the card's title link makes an `aria-modal` dialog
    that focuses its close button, locks the body, pushes `/story/{id}`
    with `history.state.sheet`; Escape closes it, unlocks the body, returns
    to `/feed`, and returns focus to the opener link.
  - `?` opens the keyboard help sheet (focus on its close button); Escape
    closes it and returns focus to the opener.
  - `j`/`k` move the `.selected` card and keep focus on the selected
    card's title link.
  - `s` saves the selected card: button flips to `Saved`+disabled and a
    `saved` row lands (checked in the temp-home DB).
  - `l` renders the Listen panel with segments and a stop control; Stop
    removes the panel and persists the `rb-listen-{id}` resume position.
  - `x` marks the selected (never-opened) card read: card leaves the page
    and a `reads` row lands.
  - `/` navigates to /search; the feed stays one navigation away.
  - Theme and layout `<select>` switches restyle in place with
    `scrollY` unchanged (and the layout URL recorded); both restored
    afterwards.
  - Zero console errors: CDP now collects events (`Runtime.exceptionThrown`,
    `Runtime.consoleAPICalled` type=error, `Log.entryAdded` level=error
    incl. failed resource loads) and the run asserts none occurred.
  - The `ok:` line carries one token per assertion group.
- Decisions / deviations from card:
  - Ask abort on close: the ask form's fetch is watched by a fetch wrapper
    that records the request's abort signal; closing the sheet must abort
    the in-flight request. The controller-clear half (`rbAskAc===null`) is
    not assertable because the UI bundle is one IIFE (function-scoped
    vars), so the observable contract is asserted instead: abort fired,
    sheet gone, and the end-of-run zero-console-errors check catches any
    "Could not ask" rendering or uncaught rejection.
  - Listen in headless Chrome has no speech engine, so the
    `speechSynthesis` boundary is a deterministic stub (`defineProperty`,
    asserted to have taken). The panel lifecycle under test (render,
    segments, stop, resume position) is the real page code.
  - `x` hides the second card (never opened) so its `reads` row is
    discriminating; the first card already has one from the sheet checks.
  - Skip-when-Chrome-absent behavior kept unchanged.
- Tests: `python3 scripts/reading_flow_check.py` run twice end-to-end
  against the release binary with real Chrome: both runs print the
  expanded `ok:` line (all assertion groups yes, `console_errors=0`).
  Existing checks (infinite scroll, day markers, seen, fresh head,
  position restore, hide, skip link) still pass in the same runs.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 437 pass;
  validate_build ok (46 packets); check_packet full suite ok. No binary
  change, so no deploy step for this task.
- Follow-ups noticed: none.

### T75 — Backup/drill with uncheckpointed WAL writer (done)
- Files: `crates/rainbow-cli/tests/http.rs` (new test), `crates/rainbow-cli/src/main.rs`
  (one-line hardening of the drill scratch dir, see deviations).
- What changed:
  - New `cli_backup_drill_includes_uncheckpointed_wal_commits`: temp-home
    DB, a writer connection with `PRAGMA wal_autocheckpoint=0` held open
    across the whole run, commits a story plus a referenced asset row and
    asset file. Asserts the `-wal` file exists and is non-empty (the
    uncheckpointed state), then `rainbow backup` publishes with
    `(verified, 1 asset(s))` and the sidecar carries the asset bytes, and
    `rainbow drill <archive>` reports `kept {base+1} stories` — the count
    includes the WAL-only row — and `1 assets`. If the backup missed WAL
    frames the count assertion fails (base count only), so the test is
    discriminating.
- Decisions / deviations from card:
  - `run_drill_archive` used a PID-only scratch dir
    (`rb-drill-archive-{pid}`); the suite already had two archive-drill
    tests racing on it, and this test adds a third. Made the dir unique per
    invocation (PID + epoch nanos). Behavior-preserving (the dir is created
    and removed inside the call); fixes a latent parallel-test flake and
    also two concurrent `rainbow drill` runs on one host.
  - Asset pairing asserted via the backup sidecar bytes + drill's asset
    count, mirroring the existing `cli_backup_restore_and_drill_include_referenced_assets`
    test; the card's "assets are paired" needs no restore step.
- Tests: new test passes in the workspace run (438 total). The two
  pre-existing archive-drill tests still pass alongside it.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 438 pass;
  validate_build ok (46 packets); check_packet full suite ok.
- Deploy: binary changed (main.rs drill dir) — release rebuilt, service
  restarted, healthz/feed 200.
- Follow-ups noticed: none.

### T76 — Structured scheduler metrics / request IDs (done)
- Files: `crates/rainbow-cli/src/main.rs` (route thread-local +
  `route_label` + header in `respond_with_extra` + doctor dispatch),
  `crates/rainbow-cli/src/router.rs` (set the label in `handle`),
  `crates/rainbow-cli/src/commands.rs` (`cmd_doctor --json`),
  `crates/rainbow-cli/tests/http.rs`, `crates/rainbow-cli/src/tests/misc.rs`.
- What changed:
  - Scheduler line: verified already structured — `scheduler_pass` emits
    one `scheduler: tick done, jobs=…, upkeep=…, auto_pruned=…, …` line
    with machine-readable key=value fields (pinned by the existing jobs
    tests). No change needed; the card's "already mostly true" held.
  - `X-Rainbow-Route`: every response to an `/api/` request now carries
    `X-Rainbow-Route: <label>`, where the label is the path with purely
    numeric segments collapsed to `{id}` (`/api/story/5` →
    `/api/story/{id}`). Set in `handle` before the pre-dispatch checks, so
    even the 403/404 responses to an /api/ request carry it; non-API
    routes carry nothing. Implemented as a per-request thread-local read
    by `respond_with_extra` (same pattern as `HEAD_ONLY`), so no respond
    call site changed. Story ids never appear in the header — grouping by
    route stays privacy-safe.
  - `rainbow doctor --json`: prints one JSON object with the same fields
    the text lines report (db, stories, sources, fts5, schema_version,
    sources_healthy, sources_errors, scheduler, scheduler_interval_secs,
    visit_refresh_secs, model_tasks[], config_unknown[], disk_free_mb).
    Text output is byte-identical (the model-task scan moved to a
    `doctor_model_tasks` helper to keep the function under the line
    budget). No reading data, titles or personal details in either mode.
- Tests: 3 new (441 total): `api_routes_carry_route_header` (GET/POST/404
  api routes carry the label; parameterized route carries `{id}` not the
  raw id; /feed carries nothing), `doctor_json_reports_machine_readable_health`
  (stdout is exactly one JSON object with all fields, honest defaults),
  `t76_route_label_collapses_numeric_segments` (pure unit). The browser
  check (`reading_flow_check.py`) still passes end-to-end with the new
  header present (zero console errors included).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 441 pass;
  validate_build ok (46 packets); check_packet full suite ok;
  check_public clean (in check_packet run).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T77 — Gravity classifier (done)
- Files: `crates/rainbow-core/src/lib.rs` (pure `gravity()` + `Gravity` +
  three unit-test groups), `docs/eval-gravity-2026-12-31.md` (frozen eval).
- What changed:
  - `pub fn gravity(title, topic) -> Gravity` in rainbow-core (the card
    allows core when pure). Deterministic lexical classifier, no model, no
    clock, no I/O. One middle bucket (`Neutral`) for v1 per the card. Order
    grave > light > neutral. Whole-token matches only ("deathly" is not
    "death"), small inflection set. The topic is a weak fallback scanned
    only when the title has no lexical trigger, grave before light.
  - Two curated exceptions, checked before the lexical pass: (1) a
    game/games/gaming token never classifies grave — the acceptance case
    "no false grave on game"; trade-off (a "war game" military headline
    lands Neutral) recorded in the eval doc. (2) "ceasefire" is grave only
    when paired with a casualty word; "death toll" counts as casualty
    context through "death", bare "toll" never fires — the "death toll"
    nuance the acceptance names.
  - Not wired: gravity is not called from the read path, never removes a
    story, never changes significance (card constraint). `feature.gravity`
    was already registered by T63 (experiments.md row, EXPERIMENTS entry,
    `feature_enabled`); default stays off. T78 will consume it.
- Tests: 3 new in rainbow-core (444 total): starter-corpus headlines (the
  11 unique seed fixtures, hand-checked), curated exceptions + triggers +
  substring traps + the pinned figurative-death-toll limitation, and
  determinism + topic fallback. The frozen fixture table (28 headlines,
  hand-checked one by one) is in docs/eval-gravity-2026-12-31.md, which
  also records the known limits (franchise titles without a game token,
  English-only lexicon, figurative death toll, small inflection set).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 444 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean. End-to-end: `experiment_run.py gravity --seed-db <live> --no-
  screenshots` produces a report; A and B are identical on /feed,
  /feed?page=2, /topics (all 200) — the flag is unconsumed until T78, as
  T63's verification predicted.
- Deploy: binary changed (rainbow-core linked) — release rebuilt, service
  restarted, healthz/feed 200.
- Follow-ups noticed: none. The eval doc flags that before any default flip
  (T94) the standing rule needs this eval plus a decisions.md entry.

### T78 — Adjacency ordering pass and Why reason (done)
- Files: `crates/rainbow-cli/src/main.rs` (`gravity_adjacent`, window +
  frozen sentences, `why_with_move`, `gravity_move_reason`),
  `crates/rainbow-cli/src/visit.rs` (`unseen_ordering_with_moves`),
  `crates/rainbow-cli/src/render.rs` (`topic_feed_html`),
  `crates/rainbow-cli/src/router.rs` (why call sites),
  `crates/rainbow-cli/src/tests/misc.rs` + `tests/http.rs` (tests),
  `scripts/experiment_run.py` (visit reset), 
  `docs/eval-gravity-2026-12-31.md` (T78 section).
- What changed:
  - `gravity_adjacent` applies the two adjacency rules (no grave
    immediately adjacent to light; at most two grave in a row) to the
    first 40 stories after the existing sort and diversity pass. Each fix
    is one adjacent swap accepted only when it removes the violation and
    creates no new one; nothing is removed, nothing crosses the window
    boundary, and the scan is deterministic (no randomness, no model).
  - Applied where the flag is on: visit sealing (`unseen_ordering_with_moves`
    runs the pass on the final composed order, so `unseen_ids` seals the
    same order it compares against and recomposition stays consistent),
    topic browse (`topic_feed_html`, keeping its "same learned order as
    the feed" promise), and the story page's `why()` (recomputes the
    current order — the card keeps the move map local — and appends one
    plain sentence only when the story moved). Flag off: no extra story-page
    cost, no sentences, baseline order.
  - Five frozen plain sentences (two for the moved-down story per fix
    type, two companions for the story filling the gap, one for the run
    fix). `why_with_move` appends the sentence only when present.
  - `scripts/experiment_run.py`: `copy_seed_db` now clears `feed_visit` in
    the throwaway copy. The harness was copying the owner's sealed visit
    into both homes, which masks every ordering experiment (both sides
    replay one frozen order). Read/seen state stays, so the fresh seal
    still honours it. This is a harness fairness fix for all experiments.
- Tests: 4 new (448 total). `t78_gravity_adjacency_frozen_fixture`: the
  exact 40-story layout with four independent violations; proves both
  rules hold after the pass, the id multiset is untouched, all eight move
  sentences are the frozen ones, and a second pass is a no-op.
  `t78_gravity_adjacency_edges`: lone grave/light pair left alone, window
  boundary never crossed, and the grave-light-grave opener's documented
  survivor (the pass reduces violations, it does not promise
  elimination). `t78_why_explanation_only_when_moved`: base text untouched
  without a move, sentence appended only with one.
  `t78_gravity_flag_orders_feed_and_explains_moves` (http): flag on —
  sealed feed and topic page separate the trio, both moved pages explain
  the move, the unmoved grave page carries no sentence; flag off —
  baseline order and no sentences anywhere.
- Experiment: `experiment_run.py gravity --seed-db <live> --no-screenshots`
  produces a report; A and B are identical on /feed, /feed?page=2, /topics.
  Verified offline why: the live unseen head (first 40) has zero violations
  (37 neutral, single graves, one two-grave run), so the pass is a no-op on
  today's head — the flag is safe and invisible until the head actually
  holds a violation. Recorded in the eval doc.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 448 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (flag off default, zero
  console errors).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T79 — Feed form selection (done)
- Files: `crates/rainbow-cli/src/render.rs` (`card_form`, `card_inner`,
  `render_feed_cards`, `topic_feed_html`), `crates/rainbow-cli/src/main.rs`
  (`meta_line` reading-pace item), `crates/rainbow-cli/src/router.rs`
  (search/saved call sites pass `None`), `src/tests/render.rs` +
  `src/tests/misc.rs` (tests), `scripts/experiment_run.py` (harness config
  fix), `docs/eval-gravity-2026-12-31.md` (corrected re-run note).
- What changed:
  - `card_form(s, lead, forms)` picks the feed form deterministically from
    stored fields only: Lead at i == 0; Brief when `body.chars().count() <
    160` and `significance < 20`; Long when `reading_time(body) >= 8`;
    Standard otherwise. With `feature.forms` off (default) it returns None,
    so the feed stays byte-identical to the pre-forms rendering.
  - `card_inner` emits `data-form="<form>"` on the `<article class="card">`,
    suppresses the lede for a Brief, and `meta_line` appends the quiet
    "N min" reading-pace item for a Long. Picture/Conversation/Plate/Figure
    stay skipped (they need licensed media or structured figures, T85).
  - Applied on the two feed surfaces only: `render_feed_cards` (main feed)
    and `topic_feed_html` (topic browse). Search results and the saved list
    keep the plain card (`None`), per the card's feed scope.
- Harness bug found and fixed (this is why the card lists
  `experiment_run.py`): `parse_config` prefixes a key with the section
  header it sits under, and the generated base config ends inside
  `[scheduler]`. The harness appended the bare `feature.<name> = "on"` line
  after that, so it became `scheduler.feature.<name>` and was dropped as
  unknown — the flag never reached the server. This had silently disabled
  every feature A/B experiment (gravity included). `render_variant_config`
  now groups bare `feature.*` lines under an explicit `[feature]` section;
  section headers, comments and custom configs pass through unchanged.
- Tests: 2 new (450 total). `t79_card_form_all_four_branches` proves each of
  the four forms end to end (attribute, lede suppression, reading pace,
  actions intact). `t79_card_form_boundaries_and_flag_off` pins the edges:
  160 chars and significance 20 stop Brief, 1500 words (8 min) start Long,
  flag off adds no attribute and keeps the lede, and the form is
  deterministic.
- Experiment: `experiment_run.py forms --seed-db <live> --no-screenshots`.
  With the corrected harness, A and B now differ: B's /feed carries
  `data-form="lead"` (1) and `data-form="standard"` (19); A carries none.
  The live head holds no Brief/Long stories (all >=160 chars, >=20
  significance, <8 min read), so those two branches rest on the unit tests.
  Topic feed with the flag on verified separately (200, lead + standard, no
  server errors). Re-ran `gravity` with the corrected harness: B verifiably
  carries `gravity = "on"` and A/B are still identical, confirming T78's
  zero-violations finding under real flag delivery (noted in the eval doc).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 450 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (flag off default, zero
  console errors).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: the harness config bug means any earlier experiment
  result read as "A/B identical" was comparing two flag-off servers; only
  gravity and forms have been re-run since the fix. Other pending
  experiments (quiet_marker, voices, charts, ...) should be re-run before
  their decisions are made.

### T80 — Form CSS and two-picture rhythm (done)
- Files: `crates/rainbow-ui/src/ui.css` (form + picture rules),
  `crates/rainbow-cli/src/render.rs` (`picture_rhythm` helper),
  `src/tests/render.rs` (helper test), `scripts/forms_shots.sh` (new),
  `docs/shots/forms/*.png` (8 screenshots).
- What changed:
  - CSS for the two feed forms in both layouts: `[data-form=brief]` tightens
    the vertical rhythm (the lede is already absent server-side), and
    `[data-form=long]` steps the headline up (serif in Reading, sans in the
    Index direction, which is sans by design). Only spacing/type changes, so
    the palette tokens keep light and dark in contrast; no new colours.
  - A `[data-picture]` CSS hook for licensed media cards (none ship yet).
  - `picture_rhythm`, a pure server-side helper for the "at most two
    consecutive licensed media figures" rule: it demotes the third and later
    consecutive picture to a plain card and restarts the run, so a stack
    settles into a picture-picture-break rhythm. Only true -> false, so a
    plain card is never promoted. Dormant (licensing is manual today), kept
    tested on purpose, hence `#[allow(dead_code)]` with a comment.
- Tests: 1 new (451 total). `t80_picture_rhythm_two_consecutive_max` pins
  the six-picture stack settling to picture-picture-break twice, the
  never-three-in-a-row invariant, fewer-than-three untouched, a break
  resetting the run, demote-only, empty/all-plain no-ops, and determinism.
- Contrast: `contrast_check.py` re-run, all four palettes (light, dark,
  index-light, index-dark) pass; no palette change.
- Screenshots: `scripts/forms_shots.sh` seeds a controlled synthetic deck
  (lead/brief/standard/long/repeat, all significance 10 and one published
  day so id-DESC order is known) with `feature.forms` on, and captures
  Reading/Index x light/dark at 1280 and 390 into `docs/shots/forms/`.
  Verified the deck renders lead, brief (no lede), standard and long (with
  the "8 min" pace) in order, and eyeballed the reading-light and
  index-dark shots.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 451 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (flag off default).
- Deploy: binary changed (CSS is embedded, helper is Rust) — release
  rebuilt, service restarted, healthz/feed 200.
- Follow-ups noticed: the two-picture rhythm is dormant until licensed media
  lands (T85 territory); when pictures ship, wire `picture_rhythm` into the
  feed and emit `data-picture`.

### T81 — "Earlier than this morning" quiet marker (done)
- Files: `crates/rainbow-cli/src/render.rs` (`render_feed_cards`),
  `crates/rainbow-cli/src/router.rs` (passes the flag),
  `src/tests/render.rs` (2 tests), `scripts/experiment_run.py` (already
  registered `quiet_marker`).
- What changed: `render_feed_cards` takes a `quiet_marker: bool`. When on,
  the first day group that crosses from the reader's local today (last group
  at or after `ref_day`) into an earlier day renders
  `<div class="day-marker">Earlier than this morning</div>` instead of the
  bare label; later days keep their normal labels. The router passes
  `feature_enabled(&config_entries(), "quiet_marker")`. No padding, no
  reorder; the "caught up" end state is untouched.
- Once-only nuance: the learned order is significance-first, not
  day-monotonic, so days step back and forth. The marker is gated by a
  per-sequence `quiet_emitted` flag so only the first crossing out of today
  becomes the gentle label; later crossings stay bare. Because the crossing
  is a single transition it lands on one page, so infinite-scroll pages that
  start already-earlier (prev < ref_day) add no second marker, and a page
  whose previous day was today carries it.
- Tests: 2 new (453 total). `t81_quiet_marker_first_earlier_day`: today/
  yesterday/older fixture asserts exactly one quiet marker, Today kept,
  Yesterday replaced, the older day keeps its weekday label, flag-off keeps
  Yesterday with no marker, and the two infinite-scroll page cases.
  `t81_quiet_marker_fires_once_on_non_monotonic_order`: a significance-
  interleaved order (today, older, today, yesterday) still yields exactly
  one quiet marker with the later crossing bare.
- Experiment: `experiment_run.py quiet_marker --seed-db <live>`. With the
  corrected harness B carries `feature.quiet_marker = "on"`; B's /feed shows
  exactly one "Earlier than this morning" (first crossing) while later
  crossings stay "Yesterday"/weekday, A shows none. A/B differ.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 453 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (flag off default).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T82 — Two-voices metadata in API and HTML (done)
- Files: `crates/rainbow-cli/src/router.rs` (`/api/story/{id}` voices map,
  story-page `data-voice`), `crates/rainbow-ui/src/ui.css` (voice tokens +
  mapping), `crates/rainbow-ui/src/js/35-sheet.js` (sheet `data-voice`),
  `tests/http.rs` (1 test), `scripts/experiment_run.py` (already registered
  `voices`).
- What changed (all behind `feature.voices`, default off):
  - `/api/story/{id}` gains a structured `"voices"` map (title/paragraphs/
    quotes = source; summary/gist/comparison/timeline/figures/why/answer =
    system) plus a top-level `"voice": "mixed"`, so the shape stays backward
    compatible. Flag off: the legacy shape, no voices/voice keys.
  - Story page and reader sheet add `data-voice="source|system"` to the
    corresponding containers (title/h1, paragraphs/reader-body = source;
    summary/deck, why, answer = system). The sheet reads the API's voices
    map client-side.
  - CSS `--voice-serif`/`--voice-sans` point at the existing serif/sans
    tokens (system fonts, no downloads); `[data-voice=source]` reads serif
    and `[data-voice=system]` reads sans.
- No text content changes; clients distinguish publisher from generated text
  without a badge; flag-off markup/JSON is unchanged.
- Tests: 1 new (454 total). `t82_voices_metadata_in_story_api` asserts the
  voices map fields, the top-level mixed voice, intact legacy fields (no text
  change), and the flag-off legacy shape (no voices/voice keys).
- Experiment: `experiment_run.py voices --seed-db <live>`. B's
  /api/story/1 carries the voices map + `voice:mixed` and its /story/1
  carries data-voice; A carries none. A/B differ.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 454 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (flag off default).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: T83 (computed-font e2e check for two voices) depends
  on this; the font split is now measurable via getComputedStyle on
  [data-voice] containers.

### T83 — Computed-font e2e check for two voices (done)
- Files: `crates/rainbow-cli/src/render.rs` (`gist_html`),
  `crates/rainbow-cli/src/router.rs` (passes the flag), `src/tests/render.rs`
  (1 test), `src/tests/jobs.rs` + `src/tests/misc.rs` (call sites),
  `scripts/reading_flow_check.py`.
- What changed: `gist_html` takes a `voices: bool`. With the flag on the
  generated gist body paragraph carries `data-voice="system"`; with the flag
  off the markup is byte-identical (the flag only adds the attribute). The
  router passes the flag at both call sites (the story page and the API's
  `gist_html`), so the reader sheet's gist also picks up the marker.
- `reading_flow_check.py`: the temp-home config now sets
  `feature.voices = "on"` (appended `[feature]` section), story 1 gets a
  stored gist row, and after the keyboard check the script navigates to
  `/story/1` and compares `getComputedStyle(...).fontFamily` for the
  publisher headline (`h1[data-voice=source]`) and the gist paragraph
  (`.gist-body[data-voice=system]`), asserting they differ. The final line
  prints `voices_font_split=yes`. Skip-when-Chrome-absent is unchanged.
- Tests: 1 new (455 total). `t83_gist_paragraph_carries_system_voice`:
  flag-on marks the gist paragraph `data-voice="system"`, flag-off leaves
  the markup unchanged, and the flag only adds the attribute (the
  attribute-stripped markup equals the flag-off markup).
- Experiment: none new; T83 reuses the `voices` flag registry entry. The
  computed-font split is verified by the CDP check instead.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 455 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end and prints
  `voices_font_split=yes` with `console_errors=0` (the whole run now
  exercises the voices flag on).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T84 — Structured figure_spec extraction + verbatim check (done)
- Files: `crates/rainbow-core/src/lib.rs` (`SpecFigure`),
  `crates/rainbow-enrich/src/lib.rs` (`extract_figure_spec` + helpers,
  `serde_json` dep), `crates/rainbow-llm/src/lib.rs` (`figures-chart@1`),
  `crates/rainbow-store/src/lib.rs` (`spec` column + idempotent migration),
  `crates/rainbow-cli/src/main.rs` (`generate_figures`, `write_figures`),
  `crates/rainbow-cli/src/jobs.rs` (call site), `src/tests/jobs.rs` (2
  tests), `docs/decisions.md` (prompt registry entry).
- What changed (all behind `feature.charts`, default off):
  - `story_figures` gains `spec TEXT NOT NULL DEFAULT '[]'` via an
    idempotent migration (`add_story_figures_spec_column`) wired into both
    migrate paths; new databases get it from the CREATE TABLE. The column
    rides the existing row-level retention cascade (no cascade change).
  - `generate_figures` returns `(figures_json, spec_json, model)`. With the
    flag on it makes a second `figures-chart@1` model call and keeps only
    rows whose `sentence` appears verbatim in `display_body` and whose
    `label`/`value` (and non-empty `unit`) each appear in that sentence.
    Validated rows are stored in `spec`; malformed JSON or no accepted row
    leaves `spec` empty and the extractive `figures` JSON stays the
    fallback. The model never authors a drawing.
  - `extract_figure_spec` (rainbow-enrich) is the pure grounding check:
    tolerates a code fence and surrounding prose, stringifies numeric
    values, and rejects rows that fail any grounding condition.
- No model-authored SVG or ungrounded values; the figures path is otherwise
  unchanged.
- Tests: 2 new (457 total). `figure_spec_rejects_ungrounded_rows`: grounded
  bars+timeline rows kept, numeric value kept, and sentence/label/value/
  unit/type/empty-label failures plus malformed JSON all rejected.
  `t84_figures_spec_column_migration`: an old database gains the column
  idempotently with the `'[]'` default, and a fresh schema has it.
- Experiment: none for T84 (the card has no experiment line; the registered
  `charts` experiment belongs to T85, which draws from the spec).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 457 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (voices_font_split=yes,
  console_errors=0).
- Deploy: binary changed — release rebuilt, service restarted (runs the
  spec-column migration on the live DB), healthz/feed 200.
- Follow-ups noticed: T85 draws code-side SVG bars/timeline from the
  validated `spec` rows; it should read `spec` via a pure current-revision
  lookup like `figures_for_story` and never re-call the model.

### T85 — Code-drawn SVG bars and timeline (done)
- Files: `crates/rainbow-cli/src/render.rs` (`charts_from_spec`,
  `bars_chart_svg`, `timeline_chart_svg` + helpers, wired into
  `figures_html_for_story`), `crates/rainbow-cli/src/main.rs`
  (`stored_fig_spec`), `crates/rainbow-enrich/src/lib.rs`
  (`spec_rows_from_json`), `crates/rainbow-ui/src/ui.css` (chart rules),
  `src/tests/render.rs` (2 tests), `scripts/charts_shots.sh` (new),
  `docs/shots/charts/` (4 screenshots).
- What changed (all behind `feature.charts`, default off):
  - `figures_html_for_story` now draws code-built inline SVG when the flag
    is on and the current-revision `spec` is non-empty: horizontal bars
    (one accent fill, no hue coding, no legend) starting at a drawn zero
    baseline, each labelled directly with its value+unit at the bar end,
    plus a dated timeline (vertical spine, one dot per entry). A visible
    figcaption states the unit and a screen-reader (`sr`) text version
    lists every value and source sentence, so no meaning is trapped in the
    graphic. Rows with an empty sentence are never drawn.
  - The typed-sentence fallback stays when the spec is empty or the flag is
    off, so nothing regresses. Inline SVG elements only, no `<script>`, so
    the CSP is unchanged.
  - `stored_fig_spec` is a pure current-revision lookup (no model call);
    `spec_rows_from_json` reshapes the already-grounded rows.
- Every rendered value traces to a validated sentence: the spec rows were
  grounded at write time (T84) and the text version repeats each sentence.
- Tests: 2 new (459 total). `t85_charts_draw_from_validated_spec`: bars +
  timeline render as `role="img"` SVG, bars start at the drawn baseline,
  labels/values/unit/source present, no script, no legend, fills only
  accent+line, empty-sentence rows skipped.
  `t85_figures_fall_back_to_typed_sentences_without_spec`: no spec -> the
  typed fallback, no `<svg>`.
- Experiment: `charts` runs clean (A/B both 200 on /story/1 and
  /api/story/1). The live seed carries no spec, so A and B are identical
  there (the fallback holds); the visual evidence is the screenshot pack,
  which seeds a validated spec with the flag on.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 459 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; contrast_check.py passes (charts reuse existing tokens);
  reading_flow_check.py passes end-to-end (voices_font_split=yes,
  console_errors=0).
- Screenshots: `docs/shots/charts/reading-{light,dark}-{desktop,
  mobile-390}.png` via `scripts/charts_shots.sh`.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: the bar value text is clipped if a unit is very
  long; plot width is sized for typical units. A future pass could wrap or
  truncate long value+unit strings.

### T86 — Suggested Ask questions from story gaps (done)
- Files: `crates/rainbow-cli/src/main.rs` (`suggested_questions_for`,
  `has_uncertainty`, `trunc_question`), `crates/rainbow-cli/src/router.rs`
  (API `suggested_questions` + story-page buttons),
  `crates/rainbow-ui/src/js/35-sheet.js` (sheet buttons),
  `50-actions.js` (`askSuggested`), `60-listeners.js` (dispatch),
  `tests/http.rs` (1 test), `scripts/experiment_run.py` (already
  registered `ask_questions`).
- What changed (all behind `feature.ask_questions`, default off):
  - `suggested_questions_for` builds questions deterministically from the
    stored text with no model call: (1) from the top numeric figure's
    sentence, (2) from the first verbatim quote, (3) "What is still not
    known?" only when the text carries an uncertainty marker (`may`,
    `unclear`, `could`, `investigating` as whole tokens, or the phrase
    `not yet`). Each is capped at 120 chars. A story with no figures,
    quotes or markers yields an empty list (never an invented question).
  - `/api/story/{id}` adds `"suggested_questions": [...]` when the flag is
    on; the story page and reader sheet render quiet
    `data-action="ask-suggested"` buttons that fill the ask form's input
    and `requestSubmit()`, so a click goes through the exact same validated
    `/api/ask` path as typing the question. Global Ask scope is untouched
    (the owner-gated decision stays open).
- Tests: 1 new (460 total). `t86_suggested_questions_from_story_gaps`:
  rich story yields 3 questions (figure + quote + uncertainty), each
  <= 120 chars; flag off adds nothing; a plain story yields an empty list.
- Experiment: `ask_questions` runs clean; B's /story/1 carries a suggested
  button, A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 460 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (voices_font_split=yes,
  console_errors=0).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T87 — Streamed Ask answers (SSE) (done)
- Files: `crates/rainbow-llm/src/lib.rs` (`chat_completion_stream`, plus
  `chat_url`/`resolve_model` factored out of `chat_completion`),
  `crates/rainbow-cli/src/main.rs` (`sse_open`, `sse_event`),
  `crates/rainbow-cli/src/router.rs` (`/api/ask/stream` arm, story-page
  `data-ask-stream` mark, API `ask_stream` key),
  `crates/rainbow-ui/src/js/50-actions.js` (`askStreamPost`, wired into
  `askPage`), `35-sheet.js` (sheet form mark + `askSheet` stream path),
  `tests/http.rs` (3 tests + a mock SSE endpoint helper),
  `src/tests/render.rs` (AbortController count 4 -> 5).
- What changed (all behind `feature.ask_stream`, default off):
  - `POST /api/ask/stream` answers with `text/event-stream`:
    `data: {"delta": "..."}` per token, then a final
    `data: {"citations": [...], "done": true}`. Validation and rate
    limiting are identical to `/api/ask`; the extractive answer and
    citations are computed first and never invented. The model only ever
    sees the validated excerpts; any failure (flag off, no model, no
    budget, empty evidence, dead stream) emits the extractive answer as
    the streamed text. The non-streaming `/api/ask` is unchanged.
  - `chat_completion_stream` calls the local endpoint with `stream: true`
    via `curl -N --no-buffer`, reads SSE lines incrementally, and forwards
    each delta as it lands. When the HTTP client goes away, the next
    forward write fails, the callback returns false, and the curl child is
    killed (no reading or billing for the rest of the answer).
  - The story page marks its ask form `data-ask-stream="on"` and the story
    API carries `ask_stream: true` when the flag is on; the client reads
    the stream with `ReadableStream` and appends deltas with
    `textContent` (never innerHTML). CSP unchanged: no inline scripts,
    SSE responses carry the same security headers.
- Tests: 3 new (463 total), all over a real socket:
  `t87_ask_streams_tokens_and_keeps_citations_exact` (mock SSE endpoint:
  first delta < 1 s, deltas in order, final event's citations exactly
  equal the live `/api/ask` extractive citations, CSP header present);
  `t87_abort_closes_stream_and_stops_model_call` (client drops after the
  first delta; the endpoint sees the connection die before all 20 deltas
  are sent, proving the curl child was killed);
  `t87_ask_stream_without_flag_streams_extractive_answer` (flag off: one
  extractive delta + final event; overlong question refused pre-stream;
  no stream marks on page or API).
- Live warm-model check (2026-12-31, strata-qwen4 already loaded, no
  LoopTroop tickets running): a temp home with the flag on and `model.ask`
  pinned at llama-swap streamed 127 deltas with first token in 0.323 s
  (< 1 s acceptance) and a done event carrying 2 exact citations; the
  grounded model answer declined to invent beyond the thin fixture
  evidence. Temp instance removed afterwards.
- Experiment: `ask_stream` runs clean; B's /story/1 carries the
  `data-ask-stream="on"` mark, A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 463 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean; reading_flow_check.py passes end-to-end (voices_font_split=yes,
  console_errors=0).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T88 — Seasonal publisher support list in private report (done)
- Files: `crates/rainbow-cli/src/main.rs` (`write_season_publications`,
  plus `write_worth_it` split out to keep `render_private_report` within
  the clippy line limit), `src/tests/misc.rs` (1 test).
- What changed: the private report (already `data/private-report.md` at
  mode 0600) gains a "Publications relied on this season" section: the top
  10 sources by `COUNT(*) FROM reads JOIN stories` over the last 90 days
  (`reads.last_at >= now - 90d`), ordered by count then source name, with
  source name and count only. No story titles, no reading details, no
  public page, no UI nag. Empty window says "no reads in the last 90
  days".
- Test: 1 new (464 total).
  `t88_private_report_lists_season_publications`: three sources in count
  order (3/2/1), a 91-day-old read excluded from its source's count, a
  source whose reads all fall outside the window absent entirely, no story
  titles inside the section, and the report file stays mode 0600.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 464 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean (nothing new is public). No experiment or UI change, so no
  browser-flow run; the live report regenerates on the next maintenance
  tick after deploy.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T89 — Client-side speed measurement (done)
- Files: `scripts/reading_flow_check.py` (CLS injection, `collect_speed_metrics`,
  `fmt_speed`, metrics.json, extended ok: line, docstring), `docs/ui.md` §9.
- What changed: the reading-flow check now records client-side speed on a
  fresh `/feed` load per viewport: `firstPaintMs` (paint entries),
  `domContentLoadedMs` (navigation entry), `jsBundleBytes` (sum of
  `.js` resource entries), `layoutShift` (cumulative CLS from a
  `PerformanceObserver` injected via
  `Page.addScriptToEvaluateOnNewDocument` before load, excluding
  recent-input shifts) and approximate heap (`performance.memory` with a
  CDP `Performance.getMetrics` fallback). Every field tolerates a missing
  browser API and prints `n/a` instead of failing. Values go in the `ok:`
  line and in `metrics.json` in the check output dir, with sample size and
  conditions.
- Measured (2026-12-31, sample size 1 per viewport, headless Chrome,
  loopback, no throttling): desktop firstPaint 92 ms, dcl 78.5 ms, js
  38.6 KB, cls 0, heap 0.9 MB; mobile (390x844 emulation) firstPaint 36 ms,
  dcl 14.1 ms, js 38.6 KB, cls 0, heap 1.8 MB. Both inside the §9 budgets;
  the JS figure is uncompressed transfer size. `docs/ui.md` §9 records the
  numbers, sample size, conditions and the caveat that these are
  order-of-magnitude check-ins, not release gates.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 464 pass
  (no Rust change); validate_build ok (46 packets); check_packet full suite
  ok; check_public clean. The check itself ran end-to-end:
  `console_errors=0, voices_font_split=yes` plus the new
  `speed_desktop[...]`/`speed_mobile[...]` fields, and metrics.json was
  written with all five fields for both viewports.
- Deploy: none needed (no binary change).
- Follow-ups noticed: none.

### T90 — `content-visibility: auto` on offscreen cards (done)
- Files: `crates/rainbow-cli/src/render.rs` (`page()` adds the `rb-cv`
  body class under the flag), `crates/rainbow-ui/src/ui.css` (`.rb-cv
  .card{content-visibility:auto;contain-intrinsic-size:auto 180px}`),
  `scripts/reading_flow_check.py` (flag on in the check config),
  `tests/http.rs` (1 test).
- What changed (all behind `feature.content_visibility`, default off): the
  server-rendered body carries `class="rb-cv"` when the flag is on, and
  the CSS gives cards `content-visibility: auto` with a 180px intrinsic
  size estimate, so offscreen cards skip drawing while scroll height (and
  position restore) stays stable. The infinite-scroll sentinel is a
  separate element outside the cards, so paging is unaffected.
- Tests: 1 new (465 total). `t90_content_visibility_body_hook`: flag off
  leaves the body unchanged, flag on renders `<body class="rb-cv">`.
- Behavior verification (reading_flow_check with the flag on, run twice):
  position restore `target_visible=yes` (no layout jump), infinite scroll
  appends and dedups, CLS 0, console errors 0.
- Screenshots within tolerance: the two consecutive flag-on runs are
  pixel-identical (md5). Against the flag-off baseline, desktop shots
  differ only in subpixel text antialiasing inside text rows (0.5-1.2% of
  pixels above a 32/255 delta, no structural or positional change);
  mobile shots are md5-identical. Documented as within tolerance.
- Paint time: neutral within single-sample noise, not an improvement on
  this fixture. Desktop firstPaint 80/100 ms on vs 92 ms off; mobile 36 ms
  both. The check seeds 55 cards on loopback, far below the hundreds where
  the draw-skip win shows; recorded honestly as neutral.
- Experiment: `content_visibility` runs clean; B's /feed and /feed?page=2
  carry `class="rb-cv"`, A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 465 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T91 — Next-page prefetch (done)
- Files: `crates/rainbow-cli/src/render.rs` (`page_with_head`; `page()`
  delegates with an empty head fragment), `crates/rainbow-cli/src/router.rs`
  (feed page 1 emits the prefetch link),
  `crates/rainbow-ui/src/js/40-feed.js` (`loadMore` advances or drops the
  link), `scripts/reading_flow_check.py` (flag on + link assertions),
  `tests/http.rs` (1 test).
- What changed (all behind `feature.prefetch`, default off): feed page 1
  renders `<link rel="prefetch" href="/feed?page=N+1">` in the head when a
  next page actually exists; later pages and the flag-off state render
  none, and `page()` with an empty fragment stays byte-identical to before.
  Inside `loadMore()`, after the new page's pager is read, the head link is
  repointed at the new `nextUrl`, or removed on the last page. The
  prefetch is read-only: page 2+ slices the frozen visit and never mutates,
  and the DB read path stays the fast current-revision lookups (T55), so a
  prefetch adds no noticeable load. No model calls anywhere.
- Tests: 1 new (466 total). `t91_feed_prefetch_link`: flag off adds
  nothing; flag on page 1 carries the page-2 link; page 2 carries none.
- Browser network log (manual CDP run, flag on, 37-story fixture): a
  fresh /feed load issues exactly one request for /feed?page=2 (the
  prefetch); after `window.__rbFeed.load()` the same URL is fetched once
  more by the loader — one prefetch per page, no extra requests.
- reading_flow_check with the flag on: page 1 link is /feed?page=2, after
  infinite scroll the link is no longer stale (points >= page 3 or gone),
  data-id dedupe keeps cards unique, position restore exact, console
  errors 0.
- Experiment: `prefetch` runs clean; B's /feed carries the prefetch link,
  A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 466 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T92 — Header auto-hide on scroll (done)
- Files: `crates/rainbow-cli/src/render.rs` (body class list combines
  `rb-cv` and `rb-autohide`), `crates/rainbow-ui/src/ui.css` (autohide
  rules), `crates/rainbow-ui/src/js/40-feed.js` (`initAutoHide`),
  `70-init.js` (call), `scripts/reading_flow_check.py` (flag on +
  assertions), `tests/http.rs` (1 test).
- What changed (all behind `feature.header_autohide`, default off): the
  body carries `rb-autohide` when the flag is on; a passive scroll
  listener on feed paths adds `rb-hidden` to the sticky header while
  scrolling down past 120 px and removes it on scroll up or at the top.
  Story pages never install the listener (header stays fixed). Opening a
  sheet resets it via a body MutationObserver. Keyboard focus inside the
  header forces it visible (`:focus-within` beats `.rb-hidden` by source
  order), so there is no focus trap; the listener only toggles a class and
  the CSS only transforms, so there is no layout shift. Under
  `prefers-reduced-motion: reduce` the transition is removed.
- Tests: 1 new (467 total). `t92_header_autohide_body_hook`: flag off
  adds nothing; flag on (with content_visibility) renders
  `<body class="rb-cv rb-autohide">`.
- reading_flow_check with the flag on: header hidden while scrolled down,
  forced visible when focused (computed transform identity after the
  transition settles), restored at the top, autohide + reduced-motion
  rules present in the shipped CSS; position restore, prefetch, voices and
  zero console errors all still pass.
- Experiment: `header_autohide` runs clean; B's /feed carries the body
  hook, A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 467 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T93 — Structured "Why this?" view (done)
- Files: `crates/rainbow-cli/src/main.rs` (`why_structured` next to the
  T78 why helpers), `crates/rainbow-cli/src/router.rs` (story page +
  sheet API), `crates/rainbow-cli/src/tests/render.rs` (3 tests),
  `crates/rainbow-cli/tests/http.rs` (1 test).
- What changed (all behind `feature.why_view`, default off): the story
  page's "Why this story?" section becomes a `<details>` disclosure of
  plain stored-reason lines, and the sheet API's `why` field carries the
  same lines joined. The lines: significance as a sentence (major/solid/
  everyday coverage, no raw score unless the owner asks), the topic line
  (explicit choice with its diary source, or the learned delta with its
  feedback count), cluster/independence status, dedupe grouping count,
  and the T78 gravity/adjacency move sentence when the pass moved the
  story. Every line is a deterministic function of stored data; no clock,
  no scores, no model opinions. Flag off keeps the T78 paragraph exactly
  as before.
- Tests: 4 new (471 total). Explicit preference (line + diary source, no
  raw score, deterministic); learned delta (3 signals, net +1, counts
  shown); cluster move (sentence appended last, only with one; grouping
  line counts related versions); HTTP flag off/on (old paragraph stays /
  disclosure replaces it, no duplication).
- Sheet API spot check (temp instance, flag on): `why` field carries the
  structured lines ("It ranks here because it reads as everyday
  coverage. ...").
- Experiment: `why_view` runs clean; B's /story/1 carries the disclosure,
  A none (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 471 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

### T96 — Mobile feed headline width optimization (done)
- Files: `crates/rainbow-ui/src/ui.css` (phone-width rule),
  `crates/rainbow-cli/src/render.rs` (rb-mh body class),
  `crates/rainbow-cli/src/tests/render.rs` (CSS assertion),
  `crates/rainbow-cli/tests/http.rs` (1 test),
  `scripts/reading_flow_check.py` (flag on),
  `docs/build/experiments.md` (findings section).
- Investigation (frozen 9-story fixture, 390x844 emulation, per-line Range
  widths in Chrome 159): `balance` everywhere equalizes lines and stops
  short of the margin (3-line head measured 59.8/74.8/57.7% fill); `wrap`
  on phones fills the column (first lines 90-99%); `pretty` keeps that fill
  and fixes the orphan last line (3-line head 90.2/68.4/35 vs 90.2/82.4/19.7
  for wrap). `pretty` is Chrome 117+/Safari 26+ only; Firefox drops it and
  would keep the base `balance`, so the shipped rule cascades
  `text-wrap:wrap;text-wrap:pretty` inside `@media(max-width:700px)` on the
  `rb-mh` body: Firefox keeps `wrap`, Chrome/Safari 26 use `pretty`.
- Winner: the wrap+pretty hybrid, behind `feature.mobile_headlines`
  (default off; the owner's pick flips the default in T94). Desktop keeps
  `balance` (computed value still `balance` at 1280 px).
- Acceptance: 390 px screenshots show headlines using more of the column
  without early wrapping (live-seed A/B in the experiment report); no
  horizontal overflow at 390 px or at the 195 px viewport equal to 200%
  zoom, where headlines stay readable; desktop unaffected.
- Tests: 2 new (473 total): the CSS rule pin and the rb-mh body hook.
- Experiment: `mobile_headlines` runs clean with screenshots; B's feed
  carries rb-mh and the natural wrap, A the balanced block (A/B differ).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 473 pass;
  validate_build ok (46 packets); check_packet full suite ok; check_public
  clean.
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200.
- Follow-ups noticed: none.

## Owner-directed product improvements (2027-01-01, host-opencode)

Not queue tasks; four owner-requested units landed together on the live
service. Decisions recorded in `docs/decisions.md`; experiment rows in
`docs/build/experiments.md` (`images`, `lemmy_threads` default off, pending
owner live testing).

- **PWA home-screen app**: manifest + theme-color + apple-touch-icon in every
  page head; manifest and three install icons serve from `/assets/`. New
  `respond_bytes_extra` binary helper; five asset routes. Tests:
  `http_stats_endpoint_and_pwa_assets_serve` (manifest/icons serve, head
  hooks present).
- **Lemmy content adapter**: `feature.lemmy_threads` gates a `lemmy.world`
  `/post/<id>` fetch from two APIs (`/api/v3/post?id=` + `/api/v3/comment/list`
  — the post response carries no comments) storing post + top comments as
  story text; comment text is `content` and the score on the wrapper `counts`;
  explicit host allowlist (other sites use `/post/` paths too). Unit tests in
  `tests/media.rs` (URL shape + thread formatting).
- **Aggregate request telemetry**: `/stats` JSON (uptime, feature flags,
  per-route count/avg/max ms, today's budgets vs limits, queued jobs by kind,
  asset count). In-memory counters, route labels collapse ids to `{id}`, no
  reader data. `stats.rs` + `handle` wrapper + HTTP test.
- **Visual feed lead images**: `thumb` job (opt-in `fetch.images.enabled`,
  drain `backlog_per_tick`, bound `max_stored`) fetches og:image/twitter/first
  img through the SSRF guard (8 MB cap), magic-byte sniff (jpeg/png/webp/avif),
  ffmpeg re-encode to 800px jpeg, probe, register local asset; feed cards
  render lazy/async with reserved width/height behind `feature.images`.
  `fetch.images.*` keys added to `KNOWN_KEYS` (were dropping as unknown).
  Tests: `image_magic_only_passes_real_still_images`,
  `enqueue_thumb_jobs_bounds_and_dedupes`, `images_config_defaults_and_clamps`,
  `card_inner_renders_the_stored_lead_image_lazily`,
  `lead_image_prefers_og_tags_then_first_img`.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 333 unit + 108
  http + suites pass; validate_build ok (46 packets); check_public clean;
  reading-flow ok (console_errors=0).
- Deploy: binary changed — release rebuilt, service restarted, healthz/feed
  200 (see commit notes). Live config: `lemmy_threads` + `images` flags on,
  figures provider restart pending owner live test.
- Follow-up found while verifying figures live: the line-based `parse_config`
  kept inline comments glued to values, so `figures.strategy = "model"  #
  note` parsed as `model"  # note` and charts silently never ran (the figures
  provider was configured but `strategy_for` missed "model"). Fixed
  `strip_inline_comment` in rainbow-config (a whitespace-`#` starts a comment;
  a value-internal `#` like in a URL is kept) with a pinning test. The Lemmy
  adapter also needed a second endpoint (comment list) — see its own commit.
- Second follow-up from live thumb verification: `curl_once_max` ran the whole
  curl stdout (body + appended status code) through `String::from_utf8_lossy`
  before splitting, so every non-UTF-8 byte in a lead image (all of them: JPEG
  starts FFD8, PNG 8950) was replaced with U+FFFD and `image_magic` rejected
  the download ("downloaded bytes are not a jpeg/png/webp/avif image") on
  every site tested (universetoday, france24, pbs, nasa). Text fetches never
  noticed because HTML is valid UTF-8. Fixed by splitting the ASCII status
  code off the raw byte stream and keeping the body as raw bytes; the lossy
  conversion now only touches the status-code suffix. Extracted as
  `split_body_and_status` with tests (binary body, newline-ending body, empty
  body, no-newline edge). Live re-test: 4 thumb jobs done, assets stored at
  800px, `/media/<id>` serves 200 image/jpeg, topic feed renders the lazy
  thumbnail, story page shows the lead image.
- Third follow-up, found when the 23:19 tick's jobs all sat queued: the job
  worker thread had panicked in `timeline_entry_grounded` — the month-prefix
  check sliced `core[..3]` by bytes, and a token like "ABú" (two ASCII
  uppercase chars then a multi-byte char spanning byte 3) made byte 3 a
  non-char-boundary. Pre-existing since b479dc5 (summary@2 timeline), first
  triggered by live model output. Fixed char-based (`chars().take(3)`),
  pinned with the "ABú salió" case in `f2_timeline_entry_grounding`. Also:
  `spawn_job_worker` and `spawn_scheduler` had no panic recovery, so one bad
  story ended job processing (or ticking) permanently. Both loops now
  `catch_unwind`: the worker survives and the panicking job retries after its
  lease expires (attempts are counted at claim time, so a poison job fails
  after MAX_JOB_ATTEMPTS); the scheduler's next tick still runs.
- 2027-01-01 morning telemetry review (owner asked how the system was
  performing, then directed fixes). Four changes, owner-directed:
  1. `/api/seen` batched marks ran as individual autocommit writes (one fsync
     per story: 805 ms avg, 5 s max on a 200-id batch from the phone). Now one
     transaction per batch.
  2. `enqueue_thumb_jobs` applied its active/failed-today exclusion after the
     SQL LIMIT, so a top-20 significance window full of failed jobs (blocked
     sites) starved the drain: ticks enqueued 0 thumbs while 1013 eligible
     stories sat behind the window. That is why story images stopped appearing.
     Exclusion moved into SQL; pinned by
     `enqueue_thumb_jobs_excludes_blocked_candidates_before_limit`.
  3. Reader/story images had `max-width:100%` only, so a portrait lead image
     (800x1200 exists in the store) filled most of a phone screen. Added
     `max-height:70vh` (intrinsic ratio preserved under the ceilings). The
     feed cards had their own bug, found on the owner's second report and
     fixed in the follow-up commit: the `width`/`height` attributes reserved
     the box before load but count as an explicit height, which disables
     `aspect-ratio:16/9`, so the box rendered at the attribute height and
     `object-fit:cover` cropped a tall box. `height:auto` in the rule lets
     the aspect-ratio win; verified 358x201 (exact 16:9) at 390x844 in
     headless Chrome.
  4. Model budgets raised per owner instruction: cluster 1000 -> 2000/day
     (~57 calls/h observed, would exhaust by late afternoon), figures 500 ->
     1500/day (830-story backlog at ~31 calls/h, would exhaust mid-afternoon
     and silently stop charting). Recorded in docs/decisions.md.
  Gist coverage investigated: not a budget issue (summary 211/1500, 102 jobs
  done today, 0 failures). The 88 gist-less stories are 87 thin (body < 160
  chars, T69 design: thin stories get no gist) plus one straggler that a tick
  later picked up. Today's stories: 61/76 covered; feed page 1: 16/20, the 4
  missing all thin by design.
- 2027-01-01 charts removed (owner direction, decision entry added):
  the owner inspected a live chart (story 208) and found overlapping
  labels/bars, a doubled unit ("0.4% %") and percent values plotted on the
  same scale as gigawatts with a single-unit footer. Confirmed in the
  served SVG and a CDP element screenshot. Removed: `figures-chart@1`
  prompt, `SpecFigure` + spec grounding (`extract_figure_spec`,
  `spec_rows_from_json`, `spec_field`, `spec_json_array`), `stored_fig_spec`,
  `charts_from_spec` + SVG drawing + chart CSS, `feature.charts` flag and
  its live-config entry, spec-writing in `generate_figures`/`write_figures`
  (now `(figures_json, model)`), and the T84/T85 tests. The grounded
  typed-sentence figure list (`figures@1`) is untouched and is now the only
  figures rendering. The legacy `story_figures.spec` column stays (nothing
  reads it; no destructive migration). Gate: fmt, clippy -D warnings,
  cargo test --workspace, validate_build, check_packet, check_public,
  reading-flow (real Chrome, console_errors=0) all ok.
- 2027-01-01 timeline audit (owner request): 75 of 1051 summarized stories
  carry timelines (the summary@2 prompt already asks for them only for
  dated event sequences and grounds every entry against the body). Entry
  distribution: 16 one-entry, 12 two, 19 three, 14 four, 14 five. 13 of 75
  have near-duplicate entries (two entries sharing a digit run; all recent
  story ids). 25 of 75 are revision >= 2 stories, but genuine event
  timelines (truce sequences, a shooting) arrive as single stories, so a
  revision-only restriction would lose them. Options put to the owner:
  keep as-is, drop one-entry timelines, add an entry near-dup guard. No
  prompt/threshold change made (needs eval + decision entry).
- 2027-01-01 timeline tightening implemented (owner direction, decision
  entry added): (1) two-or-more rule - a timeline needs at least two
  distinct entries; applied in parse_summary_reply, in the gist panel
  render (so stored lone-entry rows disappear without reprocessing) and
  matched on the extractive path (timeline_list_html already had it);
  (2) restatement guard - timeline_content_key strips the leading date
  separator and normalizes case/punctuation; a later entry with the same
  key as an earlier one is dropped, at parse time and at render time
  (targets the story-2677 template-copy pattern); (3) prompt bumped
  summary@2 -> summary@3, two eval rounds via scripts/eval_timeline_v3.py
  (12 stories, temperature 0): junk suppressed (single-entry 3256 ->
  NONE, restated 2677 -> NONE), two genuine sequences @2 missed surfaced
  (743 1->5, 1643 1->3), genuine kept (2419, 906), roundups stayed NONE
  (1673, 1485); known cost: ceasefire 1598 and tariffs 3140 stay NONE in
  both rounds (recorded in the decision entry). Tests: f2_parse_summary_reply
  updated, f2_timeline_dedup_drops_restated_entries and
  f2_gist_panel_hides_lone_and_restated_timelines added.
- 2027-01-01 feed day dividers removed (owner direction, decision entry
  added): owner found the Today/Yesterday dividers unhelpful because the
  significance-first order is not day-monotonic and every card already
  shows its own relative age. Deleted: the divider block in
  render_feed_cards (ref_day/prev_day/quiet_marker params gone),
  day_label, weekday_name, WEEKDAYS, the quiet_marker feature flag
  (KNOWN_FEATURES 13 -> 12, live config line removed), the day-marker
  handling in 40-feed.js infinite scroll, the .day-marker CSS, the
  marker assertions in reading_flow_check.py, the quiet_marker experiment
  entry, and the g15/t81 marker tests. Replaced with
  g15_feed_has_no_day_dividers and g15_feed_has_no_day_markers_and_seals_
  identically (http). Gate green: fmt, clippy -D warnings, cargo test
  --workspace (28 suites), validate_build, check_packet, check_public.

## Task note template

Append one block per completed or blocked task:

```markdown
### T<ID> — <title> (<state>)
- Files: ...
- What changed: 1-3 sentences.
- Decision / deviation from card: ... (or "none")
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace (N pass); validate_build ok; check_packet ok.
- End-to-end: <exact command + observed result in a temp home>.
- New tests: <test names>.
- Follow-ups noticed: ... (or "none")
```

## Running pointers

- Review evidence: `docs/reviews/whole-system-review-2026-12-31.md`
- Queue: `docs/build/task-queue-2026-12-31.md`
- Experiment workbench: `docs/build/experiments.md`, `scripts/experiment_run.py`
- Quality gates: `docs/build/quality-gates.md`
- Historical ledger: `docs/build/improvements.md`, `docs/build/handoff.md`
- Do not touch `~/factory/private`, do not restart llama-swap or
  factory-agents, do not push, and do not rewrite Git history.
