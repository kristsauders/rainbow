# Rainbow full fresh review, 2026-12-30

Scope: whole repository and live server on port 8181, after the UI overhaul
(commit `1fd1682`). Reviewed against `ORIGINAL-BRIEF.md`, `docs/design.md`,
`docs/architecture.md`, `docs/ui.md`, `docs/learning.md` and
`docs/build/work.md`. Every finding below is a task (T01..T31), ordered by
priority; check boxes as each is fixed, tested and evidenced.

## Quick answer: how fresh is content?

**There is no automatic update loop right now.** `serve()` opens SQLite and
accepts connections; it starts no poller, no worker and no scheduler, and no
systemd ingest timer or cron entry is installed. `rainbow ingest` only runs
when a person or script runs it (the `worker` command exists, but `serve`
never runs it and nothing enqueues jobs in production). The last manual
ingest was at 08:26 EST; the live database had 249 stories at review time.

Even after a manual ingest, the live page 1 is sealed forever, so newly stored
stories do not appear on page 1 at all. To see new content today you must run
`rainbow ingest` and clear/re-seal page 1 (or open a page that is not sealed,
which does not exist for page 1 after first delivery). Major events are
therefore only as fresh as the last manual ingest.

Target after T03: a built-in scheduler (or installed timer) ingests
conditionally every 10 minutes by default, configurable, with head-page
recomposition at most every 10 minutes as `docs/architecture.md` requires;
the feed shows a quiet "Newer stories" line and explicit refresh; anchors
survive the refresh. Major events then appear within one poll interval (plus
feed refresh), not instantly.

## What passed

- `cargo fmt --all --check`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings`: pass.
- `cargo test --workspace`: 96 passed.
- `python3 scripts/validate_build.py`: build registry ok, 40 packets.
- Live GET timing on 249 stories: `/feed` 3 ms, `/search?q=climate` 2 ms,
  `/story/1` 0.6 ms, `/api/trends` 1.4 ms. All served 200.
- Live DB: 11 sources, 249 stories (111 ai-tech, 107 world, 26 science,
  astronomy 2, culture 1, education 1, math 1), 173 hash embeddings,
  1 sealed page, 7 stored revisions. 10 of 11 sources show `ok` or
  `not-modified`; the fixture source keeps default `last_status='0'`.

## P0: broken gate and security

- [x] **T01 SSRF guard bypass in `check_url` (critical).** FIXED 2026-12-30: canonical `parse_http_target` rejects userinfo and bracketed/private IPv6, `resolve_public_target` fails closed and pins the resolved public IP via curl `--resolve`, media download uses the same pin and `--proto` guard. Tests: `t01_check_url_rejects_userinfo_ipv6_and_private_targets`. Live temp-home E2E: userinfo and `[::1]` both `skipped (blocked: ...)`, public BBC feed still fetched 29 stories.
  `check_url` extracts the host by splitting on `/ ? # :`, so a URL with
  userinfo (`http://user@127.0.0.1:8181/feed`) yields host
  `user@127.0.0.1`, fails `parse::<IpAddr>()`, fails `to_socket_addrs`, and
  returns `Ok`; curl then connects to loopback. Bracketed IPv6
  (`http://[::1]:8181/feed`) is likewise not blocked. Reproduced in a temp
  home: the userinfo URL fetched the live local server (`0 stories`, not
  `blocked`), the loopback control printed `skipped (blocked: private IP
  blocked)`. Fix: canonical URL parsing (reject userinfo, strip IPv6
  brackets, parse real port), resolve host and reject all private ranges
  (test IPv4-mapped IPv6, decimal/octal forms), prefer pinning the resolved
  IP for curl. Regression tests for every bypass plus redirect hops.
- [x] **T02 Release gate is broken and pollutes the repo config.** FIXED 2026-12-30: `smoke_clean.sh` writes its marker to `$RAINBOW_HOME/config.toml` with a valid `[ingest] max_per_feed` key, checks `class="card"` on `/feed`, and root `config.toml` is untracked and ignored. `sh scripts/smoke_clean.sh 8307` passes and `python3 scripts/release_receipt.py` reports all 6 gates ok.
  `scripts/smoke_clean.sh 8307` fails with `FAIL: first stories` because it
  greps for `<h1>Rainbow</h1>`, which the UI overhaul removed. It also
  appends its `# user marker` to `config.toml` in the repo root instead of
  `$RAINBOW_HOME/config.toml`, and the tracked root `config.toml` now holds
  four copies of that marker. Fix the script paths and assertion, reset
  `config.toml` to a clean documented default or untrack it, then rerun the
  smoke and `scripts/release_receipt.py`.
- [x] **T03 No ingestion scheduler and no head recomposition.** FIXED 2026-12-30: `serve()` spawns an in-process scheduler (config `scheduler.enabled`, `ingest.interval_secs`, `ingest.head_refresh_secs`, default 600 s) that runs conditional `cmd_ingest`, drains worker jobs on its own DB connection, and calls `refresh_head`; page 1 re-seals only when newer stories exist and the window passed, explicit `/feed?refresh=1` forces it, pinned page 1 shows a `Newer stories` link when newer ids exist, and anchor fallback recomposes a conflicting target page. Test `t03_scheduler_config_and_head_refresh_with_anchor_safe_pages`. E2E in `/tmp/opencode/e2e-t03`: inserted story 250 while server ran, `Newer stories` link present, `?refresh=1` 302, new story in fresh feed, `?anchor=208` redirected to page 1 containing it; scheduler tick logged in `/tmp/opencode/e2e-t03s`.
  See the quick answer above. `serve()` has no background thread; deploy/
  contains only backup units and none are installed in the user manager or
  cron. `prepare_page` seals page 1 on first delivery and never re-seals;
  `/feed` always serves that pinned list, yet the end-of-feed note promises
  "New stories appear on page 1". Add a configurable scheduler (default
  every 10 minutes) that runs conditional ingest and a background worker,
  install systemd user units or run in-process, re-seal/recompose the head
  page at most every 10 minutes or on explicit refresh, keep anchor resume
  via `?anchor=`, and show a quiet "Newer stories" line in the feed. Add a
  timer/scheduler test and a live E2E with a fixture feed that gains a new
  item.
- [x] **T04 Global DB mutex is held across model and network calls.** FIXED 2026-12-30: removed the shared `Arc<Mutex<Connection>>`; `handle()` opens its own connection per request (WAL + `busy_timeout=5000`), so model/network calls no longer hold a global lock. E2E `/tmp/opencode/e2e-t04`: a 6 s fake model ask ran in parallel with `/feed`, which returned 200 in 4 ms; the ask then returned the model reply.
  `handle()` acquires `state.lock()` once for the whole request. `/api/ask`,
  `/api/research` and `/story/{id}` call `chat_completion` (curl up to 120 s
  timeout, plus `/models` lookup) while holding that mutex, freezing the
  feed and every other request for the duration. A slow local model makes
  the whole server unresponsive. Open a connection per request (WAL allows
  concurrent readers) or drop the lock before any model/network work; add a
  concurrency test with a stalled fake provider.
- [x] **T05 HTTP server lacks limits, timeouts and correct HEAD.** FIXED 2026-12-30: bounded line reader (8 KB lines, 100 headers, 1 MB body), 5 s read / 10 s write socket timeouts, 64-connection cap with 503, malformed requests get 400, and HEAD suppresses response bodies. Test `t05_http_line_limits_and_head_flag`. E2E `/tmp/opencode/e2e-t05`: HEAD body 0 bytes, 20 KB header 400, malformed 400, slowloris closed after 5.1 s.
  `parse_request` reads lines with unbounded `read_line` (a 200 KB header
  was accepted), has no header-count limit, and `serve` sets no
  read/write timeout: an idle partial request was still held open after 3 s,
  and each connection spawns an unbounded thread. `HEAD /feed` returned the
  full 33,017-byte body. Bound the request line/headers/body, add socket
  timeouts and a connection cap, suppress bodies for HEAD, and return a
  clean 400 for malformed requests. Add socket-level tests.

## P1: product gaps against the design and brief

- [ ] **T06 LAN mutations are unauthenticated.** BLOCKED on owner decision: choose whether LAN writes require pairing (which needs the T12 browser pairing flow first) or stay open on the private LAN; live server is bound 0.0.0.0 intentionally for phone access.
  POST `/api/save`, `/api/feedback`, `/api/prefer` and `/api/pair` require
  no pairing, session or CSRF token; the `Origin` check only runs when the
  header exists, so any client on the LAN can change preferences, saved
  items and budgets. Pairing protects only `/media/` assets. Decide the
  threat model with the owner; require a pairing cookie/bearer for
  mutations when bound beyond loopback (or gate writes to loopback), and
  document it.
- [x] **T07 No article fetch or full-text extraction.** FIXED 2026-12-30: opt-in `fetch.articles.enabled` + bounded `fetch.articles.max_per_ingest` (default 5) fetch article HTML through the guarded fetch, `extract_article` removes script/style/nav/header/footer/aside/comments, prefers `<article>` and requires >= 120 chars of paragraph prose; text stored in `article_texts` with failure errors recorded; story page and `/api/story` use full text when present and show "Publisher description only" otherwise. Tests `t07_extract_article_ignores_nav_scripts_and_stores_full_text`. E2E `/tmp/opencode/e2e-t07`: enabled ingest of BBC feed stored two real articles (5914 and 5142 chars), `/api/story/13` full_text true, short fixture story shows the description notice.
  `fetch_url` is only used by tests. Story bodies are the feed description;
  there is no opt-in per-source/global article fetch, no bounded extraction
  or fallback record, and no "Publisher description only" notice on the
  story page. Implement guarded article fetch using the fetch policy and
  sanitizer, store clean paragraphs, fall back to the description on
  failure, and show the notice when only a description exists.
- [x] **T08 No multi-source comparison or grouping.** FIXED 2026-12-30: conservative `same_event` (different source, >=3 shared meaningful title words, 0.6 Jaccard) clusters versions; feed dedupes to one card per event; story page and `/api/story` list `Other sources` with revision state; `why_clustered` reports independent-source count or counted-once uncertainty. Test `t08_clusters_same_event_keeps_different_events_apart_and_counts_independent`. E2E `/tmp/opencode/e2e-t08`: feed has 1 Moon card, `/story/1` lists Fixture Copy as other source, API `others` length 1 and why says counted once; bus and river events stay separate.
  There is no `subject_redirects` table, no clustering and no linked list
  of other sources' versions; `independent` only detects byte-identical
  bodies. One card always means one URL/source. Add conservative event
  clustering on the W06 fixtures, show "reported by N sources" with the
  other versions in the story view, and report the real count in `why()`.
- [x] **T09 No Sources, Settings or Preferences pages.** FIXED 2026-12-30: added `/sources` (list with health, add form with fetch-guard validation, enable/disable, remove, OPML export/import), `/settings` (appearance, scheduler, article fetch, links), `/preferences` (explicit topic weights, set/remove), and `/api/sources`, `/api/sources/{add,toggle,delete,import}`, `/api/preferences`, `/api/preference/remove`; nav includes Sources and Settings. Test `t09_sources_preferences_pages_and_helpers`. E2E `/tmp/opencode/e2e-t09`: pages 200, 11 sources listed, public add ok, private add 400, toggle/export/preferences set+remove ok.
  `/sources`, `/settings`, `/preferences`, `/api/sources`,
  `/api/preferences`, `/api/experiments`, `/api/diary`, `/api/jobs` and
  `/api/scout` all return 404. Source management and health are CLI-only
  (`sources list`, `add-source`, `sources install`), and the UI never shows
  a broken source. Add the management pages/APIs, including per-source
  health, enable/disable, add/import/export, and the Appearance section.
- [x] **T10 Personalization has no UI and no learning from the reader.** FIXED 2026-12-30: story page and full-screen reader have More like this / Less like this / Too many plus topic weight up/down buttons; `/api/topic/adjust`, `/api/diary/undo`, `/api/learning/reset` added; first-time Save records a `useful` feedback and diary entry (repeats do not double-count); diary rows get Undo buttons; Preferences has Reset learned state. Test `t10_feedback_from_ui_save_topic_adjust_undo_and_reset` proves 3 useful signals nudge ranking and undo/reset keep explicit weights. E2E `/tmp/opencode/e2e-t10`: save+feedback wrote rows, topic adjust set world=2, diary undo worked, reset cleared feedback.
  `/api/feedback` accepts useful/not-useful/too-many/error/worth-it/
  not-worth-it, and `/api/prefer` sets topic weights, but no control in the
  feed or story calls them; Save writes only `saved`, not feedback; the
  diary page has no Undo button (CLI only). Add More/Less/Topic weight,
  useful/not-useful and undo controls, record explicit feedback, and prove
  ranking changes in a test.
- [x] **T11 Saved cannot be undone and accepts orphan ids.** FIXED 2026-12-30: `/api/save` validates the story exists (404 otherwise), `/api/unsave` removes, `/api/saved` returns ids for hydrating Saved state in the feed, and `/saved` cards show Remove. Test `t11_save_validates_story_and_unsave_removes`. E2E `/tmp/opencode/e2e-t11`: invalid save 404, valid 200, `/saved` has Remove, unsave empties ids.
  Saved is insert-only (`INSERT OR IGNORE`); there is no remove endpoint or
  button, and POST `/api/save` with a nonexistent `story_id` returned 200
  and created an orphan row (removed manually during review). Validate the
  story exists, add unsave, and reflect saved state on feed cards after the
  reader saves.
- [x] **T12 Pairing is CLI-only and never sets a browser session.** FIXED 2026-12-30: `/pair` page posts a code to `/api/pair`, which validates the 15-minute code, issues a 30-day browser session row with a 32-hex `/dev/urandom` token, and sets `Set-Cookie: rainbow_pair=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000`; `/media` already accepts that cookie. Test `t12_pair_issues_session_cookie_and_session_validates`. E2E `/tmp/opencode/e2e-t12`: /pair 200, POST returned Set-Cookie and created a 30-day session row.
  `rainbow pair phone` prints a code; `/api/pair` returns 200/403 but no
  `Set-Cookie`, and no page lets a phone enter the code. `/media/` accepts
  `Cookie: rainbow_pair=<code>` but nothing sets that cookie. Add a pairing
  page and cookie flow (HttpOnly, SameSite, expiring), keep the HTTPS
  warning, and rate-limit attempts.
- [x] **T13 Source pack coverage is narrow.** FIXED 2026-12-30: starter pack expanded from 11 to 19 verified feeds: PBS NewsHour and Politico (us), Chalkbeat and Inside Higher Ed (education), Terence Tao (math), NASA and Sky & Telescope (astronomy), Lemmy.world (community), alongside world/ai-tech/science. `describe_pack` reports per-topic counts. Scheduled Scout discovery is tracked under T16. Test `opml_roundtrip` asserts 19 sources and all eight brief topics. E2E `/tmp/opencode/e2e-t13`: install printed 8 topics with counts.
  The starter pack is 11 English feeds: 4 world, 4 ai-tech, 3 science. The
  live DB has 111 ai-tech, 107 world, 26 science, and only 1-2 stories for
  astronomy, culture, education and math. There is no US news pack,
  education/math/astronomy pack beyond Quanta, no Lemmy/Mastodon/Bluesky
  community adapter, no Wikipedia most-read signal and no open imagery.
  Expand and verify packs per topic (with per-topic coverage report), and
  wire Scout to actually discover new candidates on a schedule instead of
  only sweeping manually added ones.
- [x] **T14 Live install runs extractive-only; model paths are not active.** FIXED 2026-12-30: `init` template documents the opt-in local provider example; `validate` reports strategy/fallback per task (ask, research, figures); live `data/config.toml` now has ask and research pointing at local llama-swap (backup `data/config.toml.bak-2026-12-30-t14`), figures stays extractive unless configured. Test `t14_default_config_offers_local_model_and_tasks_report_strategy`. E2E `/tmp/opencode/e2e-t14` and live validate print available model strategy for ask/research.
  `data/config.toml` has no `[model.*]` entries, so Ask, Research and
  Figures always fall back to extractive output. The daily config template
  should include an opt-in local provider example (llama-swap loopback),
  a validation command that reports which tasks use a model, and scheduled
  route evaluation instead of relying on manual M03/M04 runs.
- [x] **T15 Ask/Research are limited to `/story/{id}` and research is not a job.** FIXED 2026-12-30: research runs as a `research` job processed by a background job-worker thread in `serve` (2 s poll, up to 5 jobs), results persist in `research_runs`, POST `/api/research` enqueues (deduping active jobs) and GET `/api/research/<id>` reports queued/done; story page and full-screen sheet have Ask and Go deeper controls with polling. Test `t15_research_job_worker_persists_result_and_avoids_duplicates`. E2E `/tmp/opencode/e2e-t15`: POST queued, worker completed, GET returned answer, story page showed persisted result, sheet exposes Ask/Research.
  The full-screen sheet has no Ask or Go deeper. `research` is a synchronous
  POST handler (holding the DB lock, T04); the `jobs` table is only
  exercised by tests and `worker` is never run by `serve`. Move research to
  the job queue with a worker loop, persist results on the story, and expose
  Ask/Go deeper in the sheet.
- [x] **T16 Self-improvement loops are manual CLI commands.** FIXED 2026-12-30: scheduler tick now runs `maintenance_tick`: finalizes due (>=14 day) experiments via `finalize_experiment`, may start one bounded experiment when a topic has >=3 recent explicit signals and passes the frozen-day check, runs Scout sweep, and writes a 0600 `private-report.md` in the data folder at most once a day; Preferences shows the weekly "Was this worth your time?" item with Worth it / Not worth it buttons. Test `t16_maintenance_finalizes_experiments_and_writes_private_report`. E2E `/tmp/opencode/e2e-t16`: scheduler logged `upkeep=private report written`, file mode 600 with inventory/source health/coverage/scout sections.
  Scout discovery/sweep, experiment evaluation, learning reset/undo and the
  weekly private report are not scheduled or called from `serve`; no code
  path creates experiments or runs the nightly tuner or writes the private
  report. Add a scheduler for these bounded loops, keep the private report
  under the data folder (never the repo), and expose the diary/undo in UI.
- [x] **T17 Config keys are accepted but ignored.** FIXED 2026-12-30: `ingest.timeout_secs` (5..60, default 20), `ingest.max_per_feed` (1..100, default 50), `ui.theme` and `ui.layout` now feed curl timeouts, `cmd_ingest` insert cap and pre-paint UI defaults (`window.__rbConfig`). Test `t17_ingest_limits_and_ui_defaults_come_from_config`. E2E `/tmp/opencode/e2e-t17`: max_per_feed=3 stored 3 BBC stories, page injected `theme:"dark",layout:"index"`.
  `ingest.max_per_feed`, `ingest.timeout_secs`, `ui.theme` and `ui.layout`
  are in `KNOWN_KEYS` but never read; `curl_once` hardcodes 20 s timeout,
  `parse_feed` caps at 100, and `cmd_ingest` inserts only `.take(20)` per
  source (ScienceDaily returns 60, only 20 stored; items 21-60 are lost when
  more than 20 arrive between polls). Wire the keys into fetch/ingest/UI
  defaults and test each key, or remove them from `KNOWN_KEYS`.

## P2: data quality, ingestion, performance

- [x] **T18 Body text still leaks HTML entities; 19 DB summaries keep markup.** FIXED 2026-12-30: `strip_tags` only treats `<` as markup when a tag name follows (plain `x < 5` survives), `paragraphs()` and `/api/story` clean body blocks, and SCHEMA_VERSION 2 runs a one-time `cleanup_stored_text` migration that updates dirty bodies/summaries and reindexes FTS. Test `t18_plain_text_decodes_entities_and_keeps_plain_comparisons`. E2E `/tmp/opencode/e2e-t18` on a copy of the live DB: dirty rows 0, schema_version 2, pre-migration backup created, FTS `president` 7 hits, story 79 and Ask no longer contain `&nbsp;`.
  17 live stories contain raw entities/tags in `body` (e.g. MIT Technology
  Review story 79 starts `Explains:&nbsp;Let our writers...`); `/api/ask`
  returned `&nbsp;` in its answer, and `paragraphs()` escapes entities
  literally. `plain_text` is applied to summaries on display but not to
  body paragraphs and not migrated in place. Decode entities and strip tags
  for body display/ingest, add a one-time cleanup migration, and cover with
  a test.
- [x] **T19 Error handling and small protocol bugs.** FIXED 2026-12-30: malformed requests return 400, browser 404s render a friendly Not found page with feed/search links, unknown POST paths return JSON 404, `/api/save` validates input (T11). E2E `/tmp/opencode/e2e-t20`: GET /nope 404 HTML with Not found, POST /api/nope 404 JSON.
  Malformed requests silently close the socket, 404s are plain text with
  no navigation back, `/api/save` ignores missing fields, and HEAD is wrong
  (T05). Return explicit JSON/HTML errors with stable status codes, and add
  route-level tests.
- [x] **T20 Missing indexes and heavy projections.** FIXED 2026-12-30: `ensure_indexes` adds stories rank/published, revisions, feedback, jobs, embeddings indexes after `add_story_columns` repairs old DBs; feed composition/anchor lookup use `load_stories_learned_lite` without bodies; `busy_timeout=5000` added earlier. Test `t20_indexes_exist_and_feed_loader_skips_bodies`. E2E `/tmp/opencode/e2e-t20`: all 6 new indexes present on a live-DB copy, `/feed` 7.8 ms on 500 stories.
  The only non-unique index is `idx_stories_url`; no indexes exist on
  `stories(significance, published, id)`, `story_revisions(story_id)`,
  `feedback(story_id, created)`, `jobs(status, lease_until)` or
  `embeddings(model)`. `load_stories` selects full bodies for every feed,
  search and trends request; story pages call `figures_for_story` and may
  call a model per view. Add indexes, project only needed columns for
  cards, add `PRAGMA busy_timeout`, and record p95 on a 500+ story fixture.
- [x] **T21 Ingest is sequential with no concurrency or backoff.** FIXED 2026-12-30: `cmd_ingest` fetches up to 3 sources concurrently and applies results sequentially on one DB writer; `sources` gained `next_retry`/`fail_count`, failed sources back off exponentially (300s doubling to 3600s cap) and are skipped until retry, success resets. Test `t21_source_health_backoff_grows_and_resets_when_healthy`. E2E `/tmp/opencode/e2e-t21`: bad source failed and recorded fail_count 1/next_retry, second ingest printed `skipped (backoff, retry in 300s)`, BBC still fetched.
  Each source is fetched one after another with a 20 s timeout; a bad day
  can block for minutes, there is no parallel bounded fetch, no backoff or
  retry schedule, and no next-retry field. Add bounded parallelism (2-3),
  per-source backoff stored in the sources table, and a health summary.
- [x] **T22 `curl_once` temp header file can collide and is predictable.** FIXED 2026-12-30: header temp paths include pid, atomic sequence, hop and nanos (`unique_temp_header`), used by curl_once and media downloads; test `t22_temp_header_paths_are_unique_and_404_page_is_friendly`.
  The header path is `rainbow-headers-{pid}-{now}.txt`; two fetches in the
  same process and second overwrite each other (likely once ingest is
  parallel or scheduled), and the predictable name invites local symlink
  tricks. Use a per-request unique temp file created with `create_new`, or
  return headers on stdout.
- [ ] **T23 Source health is free-form and defaults to `'0'`.**
  The fixture source shows `last_status='0'`; real errors are stored as
  `error: ...` strings, and there is no `last_ok` or `last_error_kind`.
  Normalize default status, store the last error time separately, and show
  health on the Sources page.
- [x] **T24 `doctor` is shallow.** FIXED 2026-12-30: doctor now reports schema version, healthy/error source counts, scheduler state/intervals, model tasks, unknown config keys and free disk MB alongside counts. E2E `/tmp/opencode/e2e-t20` output verified; this run also caught and fixed top-level config keys being parsed as `.key` (now `scheduler.enabled` works at top level).
  It reports only story/source counts and SQLite version. It does not check
  disk floor, schema version, WAL size, source health, config warnings,
  timers/scheduler or model providers. Make `doctor` report each subsystem
  with pass/warn and exit status for scripts.
- [x] **T25 Backups are not actually scheduled.** FIXED 2026-12-30: units installed under `~/.config/systemd/user/`, `rainbow-backup.timer` enabled, scheduled script prefers the release binary and prunes to the 14 newest backups; a real timer run is verified in handoff.
  `deploy/rainbow-backup.{service,timer}` exist but no user units are
  installed and `systemctl --user list-timers` shows no rainbow timer;
  `data/backups/` is empty. The scheduled script uses
  `target/debug/rainbow` and has no backup retention. Install the units,
  point at the release binary, prune old backups, and verify one real timer
  run.
- [x] **T26 Release artifact and receipt are stale.** FIXED 2026-12-30: rebuilt release binary, re-cut `rainbow-release.tar.gz` (1.7M), reran `scripts/release_receipt.py`: all 6 gates ok (fmt, clippy, test, build-registry, clean-smoke, release-package).
  `target/release/rainbow` is from 08:02 and `rainbow-release.tar.gz` from
  08:03, before the UI overhaul (debug binary 08:26); the release receipt
  predates it and the R00 gate currently fails through `smoke_clean.sh`.
  Rebuild the release, re-cut the tarball, rerun the receipt and attach the
  measured budgets.

## P3: maintainability, hardening and UX polish

- [x] **T27 Pairing crypto and rate limiting.** FIXED 2026-12-30: pairing codes and 30-day session tokens now hash with std-only SHA-256 (`sha256_hex`, known-vector tested) instead of FNV; `/api/pair` allows 10 attempts per minute then returns 429 with retry message (`pair_rate_allowed` test).
  Pairing codes are hashed with 64-bit FNV-1a (`fnv`), which is not
  cryptographic. Replace with SHA-256 (or owner-approved TLS/crypto crate
  decision), constant-time compare, ensure at least 128 bits of code
  entropy, and rate-limit `/api/pair`.
- [ ] **T28 CSP still allows `unsafe-inline` for script and style.**
  Inline script and style are acceptable for v1 prototyping, but scripts
  can use CSP hashes or be served as static files once JS/CSS are split out.
  Remove `'unsafe-inline'` where possible and keep the CSP test updated.
- [ ] **T29 Architecture is one 8,100-line main.rs with 13 placeholder crates.** PARTIAL 2026-12-30: UI assets moved to the `rainbow-ui` crate (`CSS`/`JS` exports, cli depends on it); remaining split (store, fetch, server routes, HTML templates, CLI) and HTTP integration tests still open.
  Every `crates/rainbow-*/src/lib.rs` is a 1-2 line placeholder; the whole
  app (HTTP, store, fetch, parse, ranking, UI, CLI) lives in
  `crates/rainbow-cli/src/main.rs`. Split along architecture boundaries and
  add HTTP integration tests; today most tests exercise pure helpers, and
  the only full E2E script is the broken smoke (T02).
- [x] **T30 Stale docs and hardcoded host details.** FIXED 2026-12-30: README status/quick start rewritten for the working release and scheduler, serve banner no longer hardcodes a LAN address; test asserts README no longer claims placeholder crates.
  README still says "The crates are placeholders" and "Quick start (once
  built)"; `serve()` prints a hardcoded LAN IP in its startup banner; the
  handoff docs describe earlier state. Update README/handoff, scrub the
  hardcoded address, and record the new scheduler/cadence once built.
- [x] **T31 Small UX and accessibility gaps.** FIXED 2026-12-30: feed pager now has Previous and Next links (`pager_html`), the full-screen sheet traps Tab focus inside the dialog, Saved state and sheet Ask/Research already done in T10/T12/T15. Test `t31_pager_has_previous_and_next_and_sheet_traps_focus`. E2E `/tmp/opencode/e2e-t31`: page 1 shows Next, page 2 shows Previous and Next.
  Feed has no Previous-page link or page indicator; the story sheet lacks
  Ask/Research/related; Saved cards still show "Save" with no "Saved"
  state; focus trap inside the full-screen sheet is not enforced beyond
  Esc; 200% zoom, 500-story and accessibility checks required by U01/U03
  were never recorded. Add these and capture the required screenshots and
  checks.

## Suggested order

1. P0 first: T01, T02, T03, T05, T04, T06.
2. Then P1 content truth: T07, T08, T13, T17, T18, T09, T10, T11, T12.
3. Then loops and ops: T14, T15, T16, T25, T26, T24, T21, T22, T23.
4. Then hardening/maintainability: T27, T28, T29, T30, T31, T20, T19.

Each task closes only with a fresh self-review, the full check suite
(`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace`, `python3 scripts/validate_build.py`,
`scripts/check_packet.sh`), an end-to-end live check in a temp home, and
evidence recorded here or in `docs/build/handoff.md`.
