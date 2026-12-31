# Whole-system review — 2026-12-31

Read-only review of Rainbow at HEAD `365876d5bf0c889e5a0f5797a8b19b47e1466fe6`.
This note is a working record, not an approval and not a claim that any packet is closed.

## Scope and method

- Reviewed code, tests, build registry, architecture/product/decision docs, and the
  live service/data read-only. No application code, service, deployment, push,
  live-data, or Git-history changes were made; only this untracked note was written.
- Fresh baseline at HEAD: `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo test --workspace` (408 tests: 290 CLI unit,
  88 HTTP e2e, 30 crate tests), and `python3 scripts/validate_build.py`
  (`build registry ok: 46 packets`) all passed.
- Live read-only snapshot: `rainbow` user service active on `0.0.0.0:8181`, binary
  built at HEAD; `healthz` returned 200 in about 5.6 ms; backup timer active (last
  backup 03:15 local); 65 sources (41 ok, 23 not-modified, 1 never fetched), 3,017
  stories, 1,456 revisions, 510 cluster judgments, 808 summaries, 62 comparisons,
  322 fetched articles, 1,877 jobs (1,839 done, 38 failed).
- Product intent checked against `ORIGINAL-BRIEF.md`, `docs/philosophy.md`,
  `docs/architecture.md`, `docs/ui.md`, `docs/synthesis.md`, `docs/decisions.md`,
  and the current build registry. Historical `docs/review-*.md` files were not used
  as evidence.

## Review classification

- **Confirmed defect:** reproducible behavior that violates a documented contract or
  creates a concrete correctness, security, reliability, or privacy problem.
- **Improvement:** supported maintainability, performance, test, accessibility, or
  operational opportunity; not automatically a defect.
- **Feature proposal:** requires an owner/product decision and, where relevant, an
  evaluation.
- **Owner-gated:** remains undecided; no implementation is implied by this review.

## Verdict by dimension

| Dimension | Verdict | Summary |
|---|---|---|
| Code quality | pass with notes | Formatting, clippy, `unsafe` ban, typed seams and test structure are strong. Remaining large files (`main.rs`, `router.rs`) and pervasive ignored write errors remain maintenance risk. |
| Security | needs work | SSRF guards, CSP, Host/Origin gate, hashing, and escaping are solid, but the model-endpoint "local" check has a hostname-prefix bypass and contradicts the loopback-only architecture. LAN mutation auth is the known owner-gated gap. |
| Performance | pass with notes | 408-test suite and prior measured feed latency are healthy at the 3k-story operating point; 20k-story recompose is documented as over the 10 ms budget. A latent read-path model call and some whole-store scans remain. |
| Correctness / storage | needs work | Re-ingest metadata does not fully refresh FTS/significance; search and Ask miss fetched full-article text; pre-migration backup is a raw WAL-unsafe copy; one feed-diversity case is unimplemented. |
| Maintainability | pass with notes | Clear modules, decision log, and packet discipline; T34 seam is paused at a safe point. Docs contain a few stale/contradictory claims. |
| Tests | pass with notes | 408 tests pass and security pins are mutation-proven. Missing tests for the defects below and no automated browser-JS CI test. |
| Operability | pass with notes | Service and backup timer healthy; health diagnostics are useful. Retention after ingest, misleading ingest counts, and budget-warning wording need polish. |
| Observability | pass with notes | Health checks, nightly report, and job `last_error` are real. No request IDs/metrics; some failures are swallowed with `let _ =`. |
| Scaling | pass with notes | Live scale is well inside measured bounds; triggers for >10k stories are recorded. Full-article indexing and O(n) dedupe checks are the main scale work. |
| UI design | pass | Strong adherence to the product/UI docs: strict CSP, external assets, light/dark contrast checks, 44px targets, reduced motion, focus return/trap, two layouts. Minor infinite-scroll day-marker loss. |
| System design | pass with notes | Single binary + SQLite + guarded subprocess fetches is coherent and well matched to one reader. Keep the read path model-free; fix the boundary mismatches above. |

## Confirmed defects (ranked)

### 1. High (robustness) — Untrusted text can panic on Unicode case-folding offsets

- `crates/rainbow-extract/src/lib.rs:112-131` (`strip_submitted_by_lead_in`):
  it lowercases the body with Unicode `to_lowercase()`, finds `" comments"` in the
  lowered string, then slices the original `trimmed[i + 9..]`. Lowercasing can
  change byte length (for example `İ` -> `i` + combining dot), so `i + 9` can land
  inside a UTF-8 character and panic.
- Concrete input reproduced with the same function:
  `submitted by İ to c 1 points | 2 commentsé rest` panics with
  `start byte index 43 is not a char boundary; it is inside 'é'`.
  This text is feed-controlled and reaches `parse_feed` through
  `normalize_feed_text`, so a hostile or unusual Lemmy/Reddit post can kill the
  ingest/scheduler thread or a CLI ingest.
- Same class: `crates/rainbow-cli/src/main.rs:5020-5038` (`tag_attr`) lowercases
  an HTML tag and then uses byte offsets into the original tag to slice attributes;
  external HTML via source discovery can hit this path.
- Follow-up: use ASCII-only lowering for ASCII markers or scan char boundaries;
  add a Unicode fuzz/property regression covering these parsers.

### 2. Medium-high — Pre-migration backup is a raw file copy under WAL

- `crates/rainbow-cli/src/main.rs:183-185` opens every DB in WAL mode.
- `crates/rainbow-store/src/lib.rs:191-195` makes the `.pre-migration` safety
  copy with `std::fs::copy(path, backup)`. A WAL database can have committed frames
  only in `rainbow.sqlite3-wal`; copying only the main file loses them.
- Verified with a temporary WAL database: while a writer connection held
  non-checkpointed WAL frames, a raw copy of the main file had no table at all;
  the copy was unusable.
- The restore pre-copy (`commands.rs:110-124`) already fixed this with SQLite's
  online backup API. The migration copy should use the same API and add a test with
  an open WAL connection. Until then, a version-bump migration's safety copy can be
  stale, contradicting the documented fail-closed backup promise.

### 3. Medium — Re-ingest leaves derived search and ranking data stale

- `crates/rainbow-store/src/lib.rs:519-541`: the `ON CONFLICT(url) DO UPDATE`
  updates `title`, `summary`, `body`, `revision`, and `corrected`, but never updates
  `significance` or `independent`. A revised story keeps the old ranking score.
- FTS refresh at `lib.rs:531` runs only when `!existed || body_changed`. A
  title-only (or summary-only) re-ingest updates `stories.title` and refreshes
  `story_tokens` at `lib.rs:546-548`, but leaves `stories_fts` holding the old
  title/summary. Search therefore misses new title terms and can return the story
  for removed old terms. `visit.rs:180-182` also documents title-only changes as a
  fingerprint blind spot.
- Existing test `tests/misc.rs:1418-1438` exercises a title-only re-ingest but only
  checks revision and snapshot count, not FTS or significance.
- Follow-up: decide whether metadata-only changes are a revision; whichever way,
  refresh the FTS row when any indexed field changes and recompute/update
  significance on body/title changes.

### 4. Medium — Search and Ask ignore fetched full article text; search fallback drops low-significance stories

- Fetched article bodies live in `article_texts` (`main.rs:4011-4023`;
  `display_body` at `main.rs:4067-4069` prefers them for story pages), but the FTS
  table indexes only the `stories` row (`rainbow-store/src/lib.rs:401`) and Ask
  scans `load_stories_sorted` bodies only (`main.rs:2767-2783`).
- Live evidence: story 9 has a 5,914-character fetched article while its stored feed
  body is 119 characters; the word `constituted` appears in the article but not in
  `stories`, and `stories_fts MATCH 'constituted'` returns zero rows. There are 211
  non-empty fetched article rows in the live DB. Story pages show the text; `/search`
  and Ask cannot find passages that exist only there.
- Related fallback defect: when FTS and embeddings both miss, the search fallback
  uses `load_stories()` (`router.rs:592-601`), which applies `feed_order` and drops
  significance-0 stories once at least five substantive stories exist
  (`main.rs:536-539`). The comment at `router.rs:877-880` explicitly says ranked
  searches must never lose significance-0 truths; the fallback path violates it.
- Follow-up: include `article_texts` in a searchable index (or maintain a combined
  FTS row when article text arrives), and use a non-filtering loader for fallback
  matches.

### 5. Medium (latent in live config) — Figures generation calls the model on the read path

- `main.rs:1058-1129` (`figures_source` / `figures_for_story`) claims a daily
  `figures` budget unit and calls `chat_completion` synchronously.
  `render.rs:662-673` calls it from `figures_html_for_story`; `router.rs:421`
  (`/api/story/{id}`) and `router.rs:507` (`/story/{id}`) call that on every story
  page/sheet load.
- This violates the stated boundary in `docs/synthesis.md` §2 ("No model work on
  the read path") and the owner decision in `docs/decisions.md` ("generation happens
  in the job worker, never on the read path"). There is no per-revision cache, so
  repeat views can each claim budget and block up to the 120 s model timeout while
  `agent.figures.strategy = model`.
- Current live config leaves `figures` extractive (not enabled), so this is latent.
  Also `health.rs:399` omits `figures` from `health_budget_issues`, unlike
  `health_budget_line` at `health.rs:22-29`, so an enabled figures budget would not
  warn when exhausted.
- Follow-up: move figure enrichment into the job worker with a revision-pinned
  table/read, or explicitly record an owner decision allowing a cached read-path
  call; add figures to budget health.

### 6. Medium — Model endpoint "local" check is a prefix match and allows LAN despite the loopback-only architecture

- `crates/rainbow-llm/src/lib.rs:123-131` uses string prefixes:
  `http://localhost`, `http://127.`, `http://[::1]`, `http://192.168.`,
  `http://10.`. Thus `http://localhost.attacker.example/v1`,
  `http://127.attacker.example/v1`, or `http://10.attacker.example/v1` pass
  `is_local_endpoint`, `provider_available`, and `provider_for`; `chat_completion`
  then sends story text and prompts to that host.
- `docs/architecture.md:114,240,253` says the endpoint must be loopback and
  loopback-only is a security property. The existing test
  `tests/misc.rs:1082` intentionally accepts `192.168.1.50`, so the code and
  architecture disagree.
- Follow-up: parse the URL/host canonically (reuse `parse_http_target` / `IpAddr`)
  and reject non-loopback hosts; if LAN model servers are wanted, record an explicit
  owner/security decision and update architecture/tests together.

### 7. Medium-low — Lease duration does not cover comparison/ingest worst cases

- `crates/rainbow-cli/src/jobs.rs:316-322` sets a 150 s lease for comparison jobs
  based on one model call (120 s) plus a 10 s model lookup.
- A comparison job also calls `fill_thin_members` (`main.rs:1747-1771`), which can
  fetch up to two thin articles through `fetch_article_text` (`main.rs:4043-4054`):
  each does a robots fetch (10 s) plus article fetch (up to `ingest.timeout_secs`,
  clamped to 60 s). Worst case is well over 150 s before the model call. An ingest
  job's 900 s lease likewise can be exceeded by 65 feeds at 60 s timeout with three
  workers (about 1,300 s) if the top config value is used.
- If a lease expires mid-run, another worker can reclaim and duplicate model/article
  work, spend budget twice, and make the original commit fail as stale.
- Follow-up: base leases on the actual worst-case composite handler, or add lease
  renewal/heartbeat for long handlers; add tests for composite comparison duration.

### 8. Low-medium — Feed diversity guarantee only swaps one story

- `main.rs:527-563` (`feed_order_with`) promises in its comment and in
  `docs/build/handoff.md:70-72` that the first ten slots keep at least three topics
  when available. The diversity loop at `main.rs:540-561` performs one swap and
  immediately `break`s, and its `topics` snapshot is not updated. If the top ten
  currently hold one topic and later stories include two other topics, the result
  has only two topics, never three.
- Existing test `tests/misc.rs:1310-1349` only starts from a top ten that already
  has three topics, so it does not cover the single-topic case.

### 9. Low-severity defects and observed rough edges

- **Infinite scroll drops day dividers:** the server emits `.day-marker` elements
  (`render.rs:123`), but `crates/rainbow-ui/src/js/40-feed.js:24-27` imports only
  `main .card` elements from later pages. Later pages lose their day separators.
- **Feedback accepts nonexistent stories:** `router.rs:1169-1171` defaults missing
  `story_id` to `-1` and returns `{"ok":true}`; `record_feedback` (`main.rs:3639-3670`)
  inserts a diary row even though `feedback` has no FK constraint (SCHEMA line 381).
  Invalid IDs should be 400/404 and should not create diary noise.
- **JSON Feed `content_html` skips entity decoding:** `rainbow-extract/src/lib.rs:168-176`
  strips tags without `decode`, unlike the RSS body path (`lib.rs:255-256`). `&amp;`
  in JSON Feed HTML is stored raw and then escaped again for display.
- **Dates ignore timezone offsets:** `rainbow-core/src/lib.rs:248-306` parses
  `T...`/RFC 1123 hours but ignores `Z`/`+hhmm` offsets, so feeds in non-UTC zones
  can be shifted in ordering, day dividers, and retention cutoffs.
- **Ingest telemetry overstates "stored":** `ingest.rs:287-289` increments `total`
  for every successful `insert_story`, including unchanged metadata refreshes. The
  live journal prints `Ingest complete: 1117 stored` every tick even when nearly all
  are updates; this obscures real new-story/rate signals.
- **Latent byte-slice panic in source status:** `render.rs:911-913` truncates an
  error reason with `&reason.trim()[..90]`; a multibyte character at byte 90 panics
  the request thread.
- **Pairing/session hardening:** `issue_pairing` (`main.rs:5754-5761`) derives a
  64-bit code from clock/pid/time instead of `/dev/urandom`; `issue_session`
  (`auth.rs:134-141`) ignores an insert error and still returns a token. Session
  tokens use urandom and fail closed, so this is lower priority, but both should be
  fixed for consistency.

## Improvements and design opportunities

- **Read path and model boundary:** Move figures generation to the job worker and
  cache by `(story_id, revision)` (extends the existing summary/comparison table
  pattern). Keep the read path strictly stored-data-only.
- **Derived-index consistency:** Build one internal helper for re-ingest side
  effects (FTS, title tokens, significance, embeddings) so metadata-only updates and
  body revisions cannot drift. Include `article_texts` in search/Ask indexing or
  record explicitly that search is feed-text only.
- **Backup/migration:** Use SQLite's online backup API for the pre-migration copy
  and exercise a version bump with an open WAL writer; keep the current verify/rollback
  behavior.
- **Untrusted-input safety:** Add Unicode-aware fuzz tests for every parser that
  slices using lowercased offsets; prefer char-boundary scans or ASCII lowering.
- **Job reliability:** Derive lease times from handler composition or add a
  heartbeat; surface stale-commit/duplicate-work counters in health.
- **Observability:** Separate `processed`, `new`, `revised`, and `skipped` counts in
  ingest logs; make health wording accurate for `cluster` (it fails, it does not
  fall back to extractive); include figures in budget warnings; consider structured
  scheduler metrics and request IDs. Several HTTP/DB write paths currently discard
  `Result` with `let _ =` and still return success.
- **Security hardening:** Make rate limits per-peer (currently process-global
  statics at `main.rs:5742-5752` can be exhausted by any one LAN client, blocking
  the owner's pair/ask/research/discover quota); use CSPRNG for pairing codes; check
  the `issue_session` insert; consider gating `/assets/*` only if the comment about
  non-loopback assets is meant to be enforced (today only `/media/` is gated).
- **Performance/scaling:** `insert_story_body` scans and normalizes every existing
  body for duplicate detection on every insert (`lib.rs:448-464`), which grows
  linearly; `ask()` scans every full body (`main.rs:2774-2783`); `open_db` reruns
  schema/index/backfill work on every request. These are fine at 3k stories but are
  the first things to bound for a larger store. The 20k-story `/feed` recompose
  budget miss is already documented; `head_refresh_secs` is the low-risk knob.
- **Testing:** Add regression tests for the eight findings above, especially the
  Unicode panic, WAL migration copy, FTS/significance refetch, fetched-article search,
  read-path figure caching, lease worst cases, and single-topic diversity. Add a
  headless-browser smoke test in CI for JS interactions; Rust HTTP tests do not
  execute the UI bundle, and a JS-scope bug has escaped into a release before.
- **Maintainability / docs:** Keep `main.rs`/`router.rs` split progressing only when
  a seam earns it (T34 is safely paused), and correct small doc drift: architecture
  says loopback-only while tests allow LAN; architecture §10 says the simulated-month
  test does not exist while `l04_simulated_month_ages_out_unsaved_keeps_saved` does;
  `cmd_validate`'s unknown-key hint lists only four keys.

## Feature proposals and owner-gated choices

These remain decisions for the owner; no implementation is implied by this review.

- **Significance scorer direction** (broaden markers vs keep narrow feed; eval
  recommends a small evaluated broadening).
- **LAN mutation authentication (T06):** require paired session cookie for writes
  from non-loopback peers, or accept open LAN writes. Live bind is `0.0.0.0` for
  phone access.
- **Secure cookie behind local TLS proxy:** optional `Secure` flag only when using
  a trusted proxy; plain loopback HTTP must keep working.
- **Global Ask scope:** evaluation recommends keeping global Ask; owner confirmation
  pending. If scoped Ask is chosen, story-scoped ranking needs an evaluation.
- **Summary budget / extractive upgrade:** evaluation recommends keeping the 500/day
  cap and no upgrade path unless intake grows; owner confirmation pending.
- **EarthSky digest splitting:** leave as one roundup story or split with stable
  synthetic URLs; product decision.
- **Sentence-citation interaction polish:** data columns exist; pressable rendering
  waits on owner taste.
- **Pushed-history LAN IP exposure:** rewrite public history or accept it; no agent
  rewrite without explicit instruction.
- **Dormant sources:** remove or keep Gödel's Lost Letter and Math with Bad Drawings;
  both answer 200 but are long silent.
- **E03 TTS:** offline engine install versus browser speech remains deferred.
- **R03 physical phone verification:** blocked by unavailable hardware.
- **Model endpoint policy:** fix the guard to loopback-only per architecture, or
  explicitly choose to support LAN model endpoints and update docs/tests.
- **Full-article search/Ask:** deciding to index fetched article text is a product
  behavior change with model/rank implications; recommend yes as a correctness fix
  because story pages already display that text.

## What is clean / pass evidence

- Fetch guards: canonical URL authority parsing, private/loopback/IPv6/CGNAT
  rejection, DNS pinning via `--resolve`, per-redirect re-checks, size/time caps,
  protocol restrictions, and browser-proxy revalidation are in place and tested.
- Security headers: strict CSP without `unsafe-inline`, `nosniff`, `no-referrer`,
  frame denial, no raw HTML response paths found; escaping is consistent and
  `esc_md` escapes before bold rendering.
- Pairing/media auth: hashed pairing/session rows, expiry/revocation, one-time
  redemption, 10/min rate limit, media pairing for non-loopback peers, path-safe
  asset serving with byte ranges.
- Storage/ops: WAL + busy timeout, idempotent migrations, transaction-checked job
  commits, retry backoff, retention cascade, backup/restore/drill API use, scheduled
  backup timer active, service healthy.
- Retrieval/ranking: significance ordering, read/seen memory, frozen visit pages,
  conservative clustering with cached verdicts, grounded-or-absent summaries and
  comparisons with citation validation, extractive fallbacks, and eval gates work
  as documented.
- UI: two layouts, light/dark contrast table passes, 44px targets, reduced motion,
  skip link, focus trap/restore, external JS/CSS under strict CSP, and design study
  assets serve correctly.
- Test/build gates: 408 tests, clean fmt/clippy, registry validation, and a broad
  HTTP integration suite all pass at HEAD. No guard was weakened and no ranking,
  prompt, threshold, or application code was changed by this review.

## Evidence status and limits

- I did not run live mutations, restarts, deployments, pushes, or full-rate load
  tests. Live data was read from a temporary copy of the SQLite files; the copy was
  deleted after inspection.
- I did not run a browser CI suite or axe audit; UI conclusions are from source,
  CSS, existing contrast evidence, and static tests.
- The live config has `figures` extractive, so finding 5 is latent rather than
  currently firing; findings 1-4, 6-8 are code-path findings with the evidence above.

---

# Part II — Fresh-perspective review (second pass, 2026-12-31)

Second full review after switching model family, with the same read-only scope for
code. One operational change was explicitly authorized and made: the local model
daily budgets. Everything else below is documented only.

## Budget change made (owner direction)

- **Evidence from the live system:** the 2026-12-31 UTC budget day hit `summary=500/500`
  and `cluster=500/500` while `comparison=87/500`, `ask=0/500`, `research=0/500`.
  That day produced 353 successful summary jobs, 5 failed (15 attempts), 390
  successful cluster jobs, 1 failed (3 attempts), and 47 successful comparisons.
  Today's 695 significant stories with bodies ≥160 chars already have 688 current
  gists, so exhaustion is mostly forcing extractive gists for new intake and
  burning attempts on transient upstream failures.
- **Evidence from llama-swap:** since 2026-12-30 the journal logged 3,579
  `<strata-qwen4>` events (vs 155 nemochonk, 8 inkling, 2 glimmer-ninfer). It also
  shows bursts of `status=429` on `/v1/chat/completions` between 11:16 and 13:57
  local while agent sessions were active; those upstream rejections make Rainbow's
  job retries fail and consume budget per attempt. The budget, not the model, was
  the bottleneck during normal operation, but shared-endpoint contention is a real
  constraint (see F30).
- **Model choice math:** `~/factory/BENCHMARKS.md` and `~/factory/configs/llama-swap.yaml`
  measure `strata-qwen4` at 190–220 tok/s decode and 2,750–3,000 tok/s prompt with
  two parallel slots; `glimmer-ninfer` is 83.2 tok/s decode / 1,661 tok/s prefill,
  `strata-glimmer` 51–85 tok/s decode, `muse-glimmer` 58–84 tok/s. Qwen4 is roughly
  2.4× faster on decode than the fastest Glimmer route. Switching Rainbow to a
  Glimmer route would also evict Qwen4 from the shared 3090 and slow both Rainbow
  and the owner's agent sessions, so **staying on `strata-qwen4` is correct**.
- **Throughput estimate:** at ~200 tok/s decode, 1,500 summary calls of 200–500
  output tokens plus 1–3k prompt each take roughly 0.5–1.5 hours of one parallel
  slot per day (<7% of 24h). 1,000 short cluster headline judgments take roughly
  10–20 minutes. Even with 2× retry/429 overhead, both fit with large margin.
- **Applied change:** in `~/rainbow/data/config.toml` (backup
  `config.toml.bak-2026-12-31-budget-review`),
  `model.summary.daily_limit` 500 → **1500** and `model.cluster.daily_limit`
  500 → **1000**. `ask`, `research`, and `comparison` stay at 500/day; `figures`
  remains extractive (do not enable it until F5 from Part I is fixed).
- **Verification:** `rainbow validate` reports `summary.daily_limit = 1500`,
  `cluster.daily_limit = 1000`, 25 known keys, no unknown keys; `rainbow health`
  shows `summary=500/1500 cluster=500/1000`; `healthz` returned 200. No service
  restart was needed because `config_entries()` caches on (path, mtime, len).
- **Limits:** raising the limit does not retroactively upgrade stories that already
  got an extractive gist (the upgrade path is owner-gated decision 6 in Part I).
  It gives headroom for new intake and for a future upgrade path.

## New confirmed findings (F21–F32, additive to Part I)

### F21. Medium privacy — live database and backups are world-readable

- `ls -l ~/rainbow/data`: `rainbow.sqlite3` and
  `backups/rainbow-20261231-031503.sqlite3` are `0644`; `data/` and `backups/`
  are `0775`. `private-report.md` is `0600`, so the intent is clear.
- The DB holds reading history (`reads`, `seen`), saved stories, preferences,
  diary, feedback, and `pairings` hashes. Other local accounts can read it.
- Fix: create `RAINBOW_HOME` with `0700` in `init`/`open_db`; set DB and backup
  files to `0600` via `std::os::unix::fs::PermissionsExt` after create/rename in
  `cmd_backup`, `cmd_restore`, and `migrate`'s pre-migration copy; add a
  `rainbow maintain permissions` repair command; one-time chmod of existing live
  files. Add Unix-only mode assertions to `tests/backup.rs`.

### F22. Medium security-header consistency — 503 overload response lacks CSP

- `crates/rainbow-cli/src/main.rs:4252-4257`: when `active >= MAX_CONNECTIONS`,
  `serve()` writes a hand-built `HTTP/1.1 503 Service Unavailable` with only
  `Content-Length` and `Connection`. It omits `SECURITY_HEADERS` (CSP, nosniff,
  Referrer-Policy, frame-ancestors), unlike every other response path.
- `http_route_table_statuses_and_csp` never reaches 64 concurrent sockets, so the
  gap is untested. Fix: use a shared header constant or `respond`-style helper;
  add an e2e test that holds 64 sockets and asserts the 503 carries
  `Content-Security-Policy` and `X-Content-Type-Options: nosniff`.

### F23. Medium performance — every request runs full migrations

- `router.rs:86` calls `open_db()` before routing anything; `main.rs:176-190`
  calls `migrate(&p, &conn)` on every open. `rainbow-store/src/lib.rs:176-243`
  executes the entire `SCHEMA` (~28 `CREATE TABLE IF NOT EXISTS` +
  `CREATE VIRTUAL TABLE`), 11 `CREATE INDEX IF NOT EXISTS`, 10 `PRAGMA
  table_info` column scans, `backfill_story_tokens`, and `cleanup_stored_text`
  on version bumps. Even `/healthz` and immutable `/assets/*` pay this and
  briefly take a write lock.
- Fix: route `/healthz` and `/assets/*` before `open_db()`; run `migrate()` once
  per process via `OnceLock<()>` for serving (CLI commands still call it
  explicitly), so request opens only set `journal_mode`, `foreign_keys`, and
  `busy_timeout`. Verify with `/healthz` p95 and `scripts/stress_check.py`.

### F24. Low-medium consistency — semantic `<time>` dates use UTC while dividers use local day

- `render.rs:356-362` (`iso_day`) uses `unix_day()` (UTC), while day dividers use
  `unix_day_local()` (`render.rs:295-297`) and `relative_time()` picks the UTC
  year (`render.rs:343-345`). On a live copy, **255 of 3,000** stories have a
  different UTC and local (EST) calendar date. An evening local story therefore
  shows a "Today" divider but `<time datetime>` for yesterday, and near New Year
  a "Yesterday" divider with a "Dec 31" meta label.
- Fix: make `iso_day` use `unix_day_local()` and use the local year in
  `relative_time`; update `tests/render.rs::iso_day_renders_calendar_days_and_empty_for_no_date`
  and add `TZ=America/New_York` tests near midnight.

### F25. Low UI/JS — infinite scroll drops day dividers; research error ignored; popstate leaks fetches

- `crates/rainbow-ui/src/js/40-feed.js:24-27` imports only `main .card` from
  `DOMParser` output, discarding `.day-marker` elements that `render.rs:123`
  emits for pages 2+. Later pages lose their day separators.
- `50-actions.js` `researchPage()` awaits `POST /api/research` without checking
  `pr.ok`; a 429 or 404 still triggers 25 seconds of polling and then shows
  "No research result for this story" instead of the server error.
  `researchSheet()` checks status correctly and is the model to copy.
- `35-sheet.js` `popstate` handler removes the sheet and clears overflow but
  does not call `rbAbortAsk()` / `rbAbortRes()`, so in-flight requests continue
  after back navigation.
- Fix: import `.card, .day-marker` in document order (or render markers
  client-side from `published`); check `pr.ok` and show `pd.error`; abort both
  controllers in popstate. Verify with `scripts/reading_flow_check.py` extended
  to assert `.day-marker` count after scroll.

### F26. Low cache consistency — `/assets/boot.js` is cached without a content hash

- `router.rs:128-136` serves `boot.js` with `max-age=300` and no version query,
  while `render.rs:214` versions `ui.css?v=` and `ui.js?v=` with FNV hashes and
  serves them immutable. After a deploy changing pre-paint theme/layout logic,
  phones can keep the old `boot.js` for five minutes and flash the wrong theme.
- Fix: append `?v={asset_version(&layout_script())}` (cached in a `OnceLock`) in
  `page()` and serve `/assets/boot.js` immutable; update
  `tests/media.rs::ui_assets_are_content_versioned_and_favicon_inlined`.

### F27. Low robustness — duplicate Host/Origin headers collapse silently

- `main.rs:3860-3912` inserts headers into a `HashMap<String, String>`, so the
  last duplicate wins. `router.rs:60-79` then checks only the surviving `host`
  and `origin`. HTTP version is ignored and an invalid/negative `Content-Length`
  is treated as no body.
- At one-request-per-connection with no request forwarding the exploit value is
  low, but a strict local server should reject conflicting duplicate `host` or
  `origin` headers with 400 and require `HTTP/1.0` or `HTTP/1.1`.
- Fix: track duplicate sensitive headers in `parse_request_from` and return
  `Err(())`; add parser unit tests.

### F28. Documentation drift and design contradictions

- `docs/architecture.md:89` calls `story_tokens` the "search index"; it is a
  title-token index for clustering/dedupe. Search uses `stories_fts` and
  `embeddings`.
- `docs/architecture.md:301-303` says property tests, axe runs, a simulated
  month, and full-rate load tests "none of those exist yet". `tests/fuzz.rs`,
  `scripts/contrast_check.py`, `scripts/stress_check.py`,
  `scripts/reading_flow_check.py`, and
  `l04_simulated_month_ages_out_unsaved_keeps_saved` all exist.
- `docs/ui.md:49-51` promises `voice: source | system` on every API text node
  and an e2e computed-font test; neither exists.
- `docs/ui.md:4,33-36,101` says "There is no brand accent", "Links are ink with
  an underline", and warns against "cream paper with a serif and a terracotta
  accent". Shipped `crates/rainbow-ui/src/ui.css` uses `--bg:#f7f4ee` (cream),
  serif headlines/prose, and `--accent:#7a4a1f` (terracotta-brown) for buttons,
  accents, and highlights. `docs/img/feed-light.png` confirms the look. This is
  taste-sensitive: reconcile the docs or adjust the palette after owner review.
- `docs/synthesis.md` §2 and `docs/decisions.md` promise "no model on the read
  path" while `figures_for_story` can call the model on story views (Part I F5).
- Fix: update architecture §3/§10 and ui.md §3/§4 to describe the shipped
  system, or promote the unimplemented promises to owner-gated proposals (below).

### F29. Test/CI gap — browser and perf checks are manual

- `.github/workflows/ci.yml` runs fmt, clippy, `validate_build.py`, cargo test,
  `check_public.sh`, and `cargo audit`, but never invokes
  `reading_flow_check.py`, `contrast_check.py`, `check_packet.sh`,
  `perf_check.sh`, or `stress_check.py`. The T32 IIFE scope bug shipped because
  Rust HTTP tests do not execute the JS bundle.
- Verified manually this pass: `python3 scripts/reading_flow_check.py` passes
  (cards 20 → 40, seen=20, dups=0, position restore, hide, keyboard skip).
- Fix: add a `checks` CI job running the hermetic Python checks (they skip
  cleanly when Chrome is absent) plus `scripts/check_packet.sh`; keep perf/stress
  as manual or nightly jobs.

### F30. Improvement — model budget is charged per attempt, not per unique item

- `resolve_strategy()` (`main.rs:4316-4330`) calls `claim_budget()` on every
  handler attempt, including retries caused by llama-swap 429s. Three attempts
  for one story or URL pair consume three budget units. This directly contributed
  to the 500/day cluster and summary exhaustion even though unique daily intake
  was far below 500.
- Fix options requiring evaluation/decision: key budget claims by
  `(task, payload, day)` so retries share one claim; or claim only on a
  successful model call; or expose "budget spent on retries" in `rainbow health`
  first and decide later. Do not change accounting semantics without a decision
  entry.

### F31. Improvement — summary enqueue paths load article bodies unnecessarily

- `enqueue_head_summaries`, `enqueue_visible_summaries`, and
  `enqueue_saved_summaries` (`jobs.rs:41-134`) call `display_body(conn, &story)`
  for every candidate, which queries `article_texts` even when `stories.body`
  already exceeds the 160-char floor. At 3k+ stories this multiplies DB reads
  each tick.
- Fix: prefilter in SQL with `LENGTH(body) >= 160` or check `stories.body` first
  and only load `article_texts` when the stored feed body is thin.

### F32. Improvement — health and job failure diagnostics omit the newest error reasons

- `health.rs:393-415` says `cluster daily budget exhausted ... using extractive
  fallback`, but cluster has no extractive fallback; exhausted budget skips or
  fails jobs.
- `health.rs:236-255` prints the three newest failed jobs as
  `{kind} {payload} (x{attempts}, {ago})` without `last_error`, whereas
  `cmd_health` (`commands.rs:334-359`) shows `latest_error` per kind. Scheduler
  journal lines therefore lack the reason an operator needs.
- Fix: fix the cluster message; include the truncated `last_error` in the
  scheduler's newest-failure lines; update
  `tests/jobs.rs::h8_failed_job_warning_breaks_down_by_kind_and_names_newest`.

## Feature proposals and design scope gaps (owner-gated)

These come from `ORIGINAL-BRIEF.md`, `docs/philosophy.md`, `docs/design.md`, and
`docs/ui.md` versus the shipped v0.5 implementation. They are **not** defects
against the current build profile. Each needs an owner decision before code;
ranking changes additionally need a frozen-day evaluation and a
`docs/decisions.md` entry.

| ID | Proposal | Current state | Owner choice |
|---|---|---|---|
| P1 | Gravity/adjacency (grave/serious/neutral/light; never grave next to light, ≤2 grave in a row; reason in Why) | No classification or adjacency pass in `feed_order_with` | Approve taxonomy + evaluation, then implement |
| P2 | Feed forms (Lead/Standard/Brief/Picture/Figure/Conversation/Long read/Plate) and "≤2 pictures in a row" rhythm | One card shape (`card_inner`); only manual licensed media | Approve which forms are worth the complexity |
| P3 | "Earlier than this morning" quiet marker and quality-floor tail | Only day dividers and "caught up" note | Approve wording and transition rule |
| P4 | Two voices (`voice: source \| system`) with computed-font e2e test and optional self-hosted fonts | System fonts, serif/sans split by CSS role only, no `voice` field | Approve fonts and the API contract |
| P5 | Code-drawn charts (timeline/line/bars/map) from structured, cited data | Typed numeric sentences (`figures_from`), no SVG | Approve scope; model never writes SVG |
| P6 | Ask suggested questions from story gaps + streamed answers | Free-text question form, non-streaming JSON | Approve interaction and streaming transport |
| P7 | Entity pages for public figures/orgs/places with strict privacy guard | Generic `SubjectRef` seam only (R04) | Defer or approve extraction and privacy rules |
| P8 | Seasonal "publications he relied on most" with support links | Not built | Approve cadence and data locality |
| P9 | Client-side speed budgets: first paint, dropped frames, memory, `content-visibility`, prefetch, page release | Server budgets measured; client budgets unmeasured | Approve target profiles |
| P10 | Header auto-hide on scroll down / return on scroll up | Sticky header always visible | Approve after taste check |
| P11 | Full "Why this?" ranking-component view and editable sentences | Formulaic `why()` string + Preferences page | Approve explanation format |

## Implementation-ready task specs for smaller models

Every task below is self-contained. Apply the standing gate from
`docs/build/quality-gates.md`: `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`python3 scripts/validate_build.py`, plus a temp-home end-to-end check. Do not
weaken fetch/access/grounding/privacy guards, do not change ranking thresholds
without an evaluation plus decision entry, and do not push.

| ID | Priority | Depends on | Files | Work and acceptance criteria | Tests |
|---|---|---|---|---|---|
| T45 | P0 | — | `crates/rainbow-extract/src/lib.rs`, `crates/rainbow-cli/src/main.rs` (`tag_attr`) | Fix Part I F1: use ASCII-only lowercasing or char-boundary scans before slicing with `find(" comments")` and `tag_attr` offsets. Accept `submitted by İ to c 1 points \| 2 commentsé rest` and Unicode HTML tags without panic, preserving existing behavior on ASCII fixtures. | Add exact hostile inputs to `tests/fuzz.rs::g27_unicode_fuzz_stays_panic_free_and_bounded` and `tests/ingest.rs`; add `<item><title>İ</title><description>submitted by İ … commentsé …</description></item>` through `parse_feed`. |
| T46 | P0 | — | `crates/rainbow-store/src/lib.rs`, `crates/rainbow-cli/src/commands.rs` | Fix Part I F2: replace `std::fs::copy` in `migrate` with SQLite online `Backup::new(&conn, &mut dest).run_to_completion(...)`, verify with `verify_db`, remove temp file on error. Acceptance: a version bump with an open WAL writer produces a complete `.pre-migration` copy including WAL-only rows. | New `tests/misc.rs::migration_backup_includes_wal_commits` using a temp DB with `PRAGMA wal_autocheckpoint=0` and an open writer connection. |
| T47 | P0 | — | `crates/rainbow-store/src/lib.rs` | Fix Part I F3: on `ON CONFLICT(url) DO UPDATE`, recompute `significance` from the incoming title/body (or pass `s.significance` explicitly after recomputing with `score_significance`), refresh `stories_fts` whenever title/summary/body changes, and keep `independent` honest for duplicate bodies. Decide and document whether metadata-only changes bump revision; keep `story_tokens` refresh. | Extend `tests/misc.rs::i04_same_url_revises_and_distinct_urls_stay_separate` and `i04_fts_matches_after_insert_and_revision` to assert FTS matches the new title and no longer matches the old title, and that significance updates. |
| T48 | P1 | — | `crates/rainbow-cli/src/main.rs` (`ask`, `search_fts`), `router.rs`, `crates/rainbow-store/src/lib.rs` | Fix Part I F4: make fetched `article_texts` searchable and stop using the filtering loader in `/search` fallback. Minimum viable: add an FTS column or auxiliary `article_fts` keyed by `story_id` updated in `write_article_success`/`prune_old_at`, union ranked IDs with `stories_fts`; replace `load_stories()` at `router.rs:593` with `load_stories_sorted()` or `stories_for_ranked_ids`. Ask should prefer the union text with citations still validated against `display_body`. | Add `tests/jobs.rs` case inserting a story with 119-char feed body and 5,914-char article text; assert `/search` and `ask` find an article-only term with validated offset; assert significance-0 hit survives search fallback. |
| T49 | P1 | — | `crates/rainbow-cli/src/main.rs` (`figures_for_story`, `figures_source`), `jobs.rs`, `health.rs`, `rainbow-store/src/lib.rs` | Fix Part I F5: move figures enrichment out of the read path into a `kind='figures'` job with a `story_figures(story_id, revision, ...)` table, enqueued by `scheduler_pass`; render only stored rows on `/story/{id}` and `/api/story/{id}`. Add `figures` to `health_budget_issues`. Keep verbatim guard. | Unit test that `/story/{id}` and `/api/story/{id}` make zero `provider_for`/`chat_completion` calls when `agent.figures.strategy=model`; job lifecycle test with revision pinning; health budget warning test. |
| T50 | P1 | — | `crates/rainbow-llm/src/lib.rs`, `tests/misc.rs` | Fix Part I F6: replace prefix matching in `is_local_endpoint` with canonical URL parse + `IpAddr` loopback check (allow `localhost`, `127.0.0.0/8`, `[::1]` only, with valid port). Reject `http://localhost.evil.example`, `http://127.evil.example`, `http://10.evil.example`, userinfo, https. Update `docs/architecture.md` §8 and `tests/misc.rs::e04_providers_local_only_and_versioned_prompts` together. | Assert the bypass hosts return `false` and real loopback endpoints return `true`; verify `rainbow validate` reports remote/refused. |
| T51 | P1 | — | `crates/rainbow-cli/src/jobs.rs`, `main.rs` (`fill_thin_members`, `fetch_article_text`, `config_entries`) | Fix Part I F7: compute lease per kind from actual worst-case composition: comparison = 2×(robots 10 s + article timeout ≤60 s) + model 130 s ≈ 270 s; ingest = ceil(feed_count / 3) × timeout + margin (default 65 feeds × 20 s / 3 ≈ 440 s; max timeout 60 s ≈ 1,300 s). Add a pure `lease_secs_for(kind, feed_count, timeout)` helper and unit-test the bounds; use it in `claim_job`. | `tests/jobs.rs::w05_lease_covers_the_kind_worst_case` extended to comparison with two thin fetches and ingest with 65 feeds at 60 s. |
| T52 | P1 | — | `crates/rainbow-cli/src/main.rs` (`feed_order_with`), `tests/misc.rs` | Fix Part I F8: loop over all remaining stories and update the `topics` set after each swap until the first ten hold ≥3 distinct topics (or no candidate exists). Keep major-event order, learned deltas, and determinism unchanged. | New `tests/misc.rs::i05_diversity_swaps_enough_stories_for_three_topics` with 10 top-slot "world" stories and later "science"/"math" stories. |
| T53 | P1 | — | `crates/rainbow-cli/src/main.rs`, `commands.rs`, `tests/backup.rs` | Fix F21: 0700 data dir and 0600 DB/backup files on Unix; repair command `rainbow maintain permissions`. | Unix `#[cfg(unix)]` mode assertions in `tests/backup.rs` for init, backup, and restore. |
| T54 | P1 | — | `crates/rainbow-cli/src/main.rs` (`serve`), `tests/http.rs` | Fix F22: include `SECURITY_HEADERS` in the 503 overload response; extract a small helper if useful. | `tests/http.rs::http_overload_503_carries_security_headers` holding `MAX_CONNECTIONS` sockets and asserting CSP/nosniff on the 503. |
| T55 | P2 | T54 | `crates/rainbow-cli/src/router.rs`, `main.rs`, `rainbow-store/src/lib.rs` | Fix F23: fast-path `/healthz` and `/assets/*` before `open_db()`; run `migrate()` once per process under `OnceLock` in serving, keeping explicit migration for CLI commands. | `/healthz` and `/assets/ui.css` do not call `migrate` (testable via a pure routing seam or no-write assertion on a read-only DB directory); re-run `scripts/stress_check.py`. |
| T56 | P2 | — | `crates/rainbow-cli/src/render.rs`, `main.rs`, `tests/render.rs` | Fix F24: `iso_day` uses `unix_day_local`, `relative_time` uses local year; add `TZ` test near midnight. | `tests/render.rs::iso_day_matches_local_divider_day` with `TZ=America/New_York`. |
| T57 | P2 | — | `crates/rainbow-ui/src/js/40-feed.js`, `50-actions.js`, `35-sheet.js`, `scripts/reading_flow_check.py` | Fix F25: import `.card, .day-marker` in order; check `pr.ok` in `researchPage`; abort ask/research in popstate. | Extend `reading_flow_check.py` to assert day markers on appended pages and run the browser check in CI (T60). |
| T58 | P2 | — | `crates/rainbow-cli/src/render.rs`, `router.rs`, `tests/media.rs` | Fix F26: content-version `boot.js` and serve immutable. | Extend `ui_assets_are_content_versioned_and_favicon_inlined` to assert `boot.js?v=`. |
| T59 | P2 | — | `crates/rainbow-cli/src/main.rs` (`parse_request_from`), `tests/misc.rs` | Fix F27: reject duplicate `host`/`origin` headers and non-`HTTP/1.x` request lines with 400; add parser tests. | `tests/misc.rs::t05_http_line_limits_and_head_flag` extended. |
| T60 | P2 | — | `.github/workflows/ci.yml`, `docs/architecture.md`, `docs/ui.md` | Fix F28/F29: correct doc drift; add a `checks` CI job running `reading_flow_check.py`, `contrast_check.py`, and `check_packet.sh` (skips cleanly without Chrome); keep perf/stress documented as manual/nightly. | CI green; `docs/architecture.md` §3/§10 and `docs/ui.md` §3/§4 match code. |
| T61 | P2 | — | `crates/rainbow-cli/src/main.rs` (`claim_budget`), `health.rs`, `docs/decisions.md` | Address F30/F32: surface `budget spent on retries` in health, fix cluster fallback wording, add `last_error` to scheduler newest-failure lines. Do **not** change budget accounting semantics without a decision entry. | `tests/jobs.rs::h8_failed_job_warning_breaks_down_by_kind_and_names_newest` and `tests/jobs.rs::health_checks_*` updated. |
| T62 | P3 | — | `crates/rainbow-cli/src/jobs.rs`, `main.rs` | Address F31 and Part I lower-severity items: SQL prefilter for summary enqueue; per-peer rate limits; validate `story_id` in `/api/feedback`; ASCII lowering for `strip_read_more_*`; timezone-aware `parse_date`; separate `new`/`revised`/`unchanged` ingest counts; CSPRNG pairing codes; check `issue_session` insert error; ASCII-safe truncate in `sources_html`. Each is a small independent commit with one test. | One focused unit or e2e test per item; `http_feedback_api_records_and_validates_kind` extended to unknown story IDs. |

**Ordering guidance for small models:** start with T45, T46, T47 (correctness/data safety), then T50, T53, T54 (security/privacy), then T48, T49, T51, T52 (model/search/reliability), then T55–T62. Each task can be closed independently with the full gate above and a temp-home end-to-end check. None of the owner-gated proposals P1–P11 should be implemented by an agent without a decision entry.

## Part II verdict

The second pass found **12 new additive items** (F21–F32) and **11 owner-gated design proposals** (P1–P11), plus the authorized budget increase. The top new risks are world-readable reading data (F21), the 503 header gap (F22), and per-request migrations on health/static routes (F23). The core system remains sound: 408 tests, clean fmt/clippy, registry validation, browser reading-flow check, and live service health all passed during this review.
