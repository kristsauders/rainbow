# Task queue — post-review implementation plan (2026-12-31)

**Source of truth for the next wave of work.** This queue turns every confirmed
finding, improvement, and feature proposal from
`docs/reviews/whole-system-review-2026-12-31.md` (Part I + Part II) into a
self-contained task card that a small local model can pick up without asking
questions. It supersedes the informal backlog order in `docs/build/improvements.md`
for these items; keep that file as the historical ledger.

- **Notes and progress:** `docs/build/worker-notes.md`
- **Nudge prompt:** `docs/build/nudge-prompt.md`
- **A/B workbench:** `docs/build/experiments.md` and `scripts/experiment_run.py`
- **Review evidence:** `docs/reviews/whole-system-review-2026-12-31.md`
- **Standing gate:** `docs/build/quality-gates.md`

## How a worker uses this file

1. Read `docs/build/worker-notes.md` first, then claim the **lowest-ID eligible**
   task whose dependencies are `done`. Never claim more than two tasks at once.
2. Write your claim in the claim table in `worker-notes.md` before starting.
3. Implement only the task's scope. Do not change ranking, prompts, or
   thresholds unless the card says so and an evaluation/decision entry exists.
   Never weaken the fetch guard, access rules, grounding checks, or privacy limits.
4. Run the full gate after the last edit:
   `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, `python3 scripts/validate_build.py`,
   `scripts/check_packet.sh` (full suite when no packet ID applies).
   Add a temp-home end-to-end check for every ingest, UI, or model task.
5. Append a short evidence block to `worker-notes.md` and mark the task `done`
   in the table below **only** after the gate is green. If blocked, mark
   `blocked` with the exact reason; do not guess an owner decision.
6. Commit locally with a clear message. Never push. Never restart llama-swap or
   factory-agents. Never touch `~/factory/private` or live data.
7. This is a public repo: no personal details, reading data, learned
   preferences, private hostnames, or secrets in code, tests, notes, or commits.
   Check `git diff --staged` before committing.

## Decisions made for this queue

These are reversible implementation decisions so small models do not have to
ask. Anything genuinely taste-dependent or ranking-changing is shipped behind
a `feature.<name>` flag (default **off**) and tested with
`scripts/experiment_run.py`; the owner picks the winner in
`docs/build/experiments.md`.

| Area | Decision |
|---|---|
| Bug/security/privacy fixes (T45–T62, T64–T76) | Fix directly, no feature flag. These restore documented behavior. |
| Speculative features (T77–T93) | Implement behind `feature.<name> = "off"`; add an experiment to `scripts/experiment_run.py`; do **not** flip any default. |
| Model endpoint policy (T50) | Tighten to loopback-only per `docs/architecture.md` §8. If the owner wants LAN model servers, that is a separate decision with doc/test updates. |
| Budget accounting (T61, T68) | Measure retry spend first; do not change claim semantics without a decision entry. |
| Fonts (T82/T83) | Keep fast system fonts. Self-hosted fonts are a later, optional experiment; do not download font files without asking. |
| Entity pages (P7) | **Deferred**, not in the active queue. Needs entity extraction plus a private-person/child privacy guard; low value at 3k stories. |
| Figures (T84/T85) | Code-drawn SVG bars and timeline only, from structured `figure_spec` JSON whose every value is verbatim-checked against stored text. Model never writes SVG. |
| Ask streaming (T87) | Optional SSE branch behind `feature.ask_stream`; non-streaming stays the default. |
| Seasonal publisher list (T88) | Private `0600` report in `data/` only; no public page unless the owner asks. |
| Client speed (T89–T91) | Measure first, then `content-visibility` and prefetch as separate flags. |

## Queue status

Legend: `queued` (ready), `doing`, `done`, `blocked` (owner/hardware), `deferred`.

| ID | Priority | Phase | Title | Experiment | Depends | Status |
|---|---|---|---|---|---|---|
| T63 | P0 | 0 | Feature flag foundation | — | — | done |
| T45 | P0 | 1 | Unicode-safe offsets in feed and HTML parsers | — | — | done |
| T46 | P0 | 1 | WAL-safe pre-migration backup | — | — | done |
| T47 | P0 | 1 | Refresh FTS and significance on re-ingest | — | — | done |
| T50 | P1 | 2 | Canonical loopback-only model endpoint check | — | T63 | done |
| T53 | P1 | 2 | Private file permissions (0700/0600) + repair | — | — | done |
| T54 | P1 | 2 | Security headers on 503 overload response | — | — | done |
| T55 | P2 | 4 | Fast-path health/assets and once-per-process migrate | — | T54 | done |
| T48 | P1 | 3 | Search and Ask over fetched article text | — | T47 | done |
| T49 | P1 | 3 | Move figures enrichment off the read path | — | T63 | done |
| T51 | P1 | 3 | Job leases cover composite worst cases | — | — | done |
| T52 | P1 | 3 | Diversity loop guarantees three topics | — | — | done |
| T61 | P2 | 3 | Budget retry telemetry and honest health wording | — | — | queued |
| T56 | P2 | 4 | Semantic `<time>` matches local day dividers | — | — | done |
| T57 | P2 | 4 | Infinite-scroll day markers, research errors, popstate abort | — | — | queued |
| T58 | P2 | 4 | Content-version `boot.js` | — | — | queued |
| T59 | P2 | 4 | Reject duplicate Host/Origin and bad HTTP version | — | — | queued |
| T60 | P2 | 5 | Correct doc drift and wire hermetic checks into CI | — | T45–T59 | queued |
| T62 | P2 | 5 | Verify the lower-severity fix bundle | — | T64–T71 | queued |
| T64 | P2 | 5 | Validate `story_id` in `/api/feedback` | — | — | queued |
| T65 | P2 | 5 | ASCII-safe error truncation in Sources page | — | — | queued |
| T66 | P2 | 5 | Decode entities in JSON Feed `content_html` | — | — | queued |
| T67 | P2 | 5 | Timezone-aware feed date parsing | — | — | queued |
| T68 | P2 | 5 | Budget accounting dedupe (evaluation + decision first) | — | T61 | blocked |
| T69 | P2 | 5 | Avoid article-body reads in summary enqueue | — | — | queued |
| T70 | P2 | 5 | Per-peer rate limits | — | — | queued |
| T71 | P2 | 5 | CSPRNG pairing codes and checked session insert | — | — | queued |
| T72 | P2 | 5 | Prune after ingest; honest new/revised/unchanged counts | — | — | queued |
| T73 | P3 | 5 | Deduplicate budget claims by (task, payload, day) | — | T68 | blocked |
| T74 | P2 | 5 | Expand browser-JS e2e coverage | — | T60 | queued |
| T75 | P2 | 5 | Backup/drill test with uncheckpointed WAL writer | — | T46 | queued |
| T76 | P3 | 5 | Structured scheduler metrics / request IDs | — | — | queued |
| T77 | P1 | 6 | Gravity classifier (grave/serious/neutral/light) | `gravity` | T63 | queued |
| T78 | P1 | 6 | Adjacency ordering pass and Why reason | `gravity` | T77 | queued |
| T79 | P2 | 6 | Feed form selection (Brief/Long read/Lead) | `forms` | T63 | queued |
| T80 | P2 | 6 | Form CSS and two-picture rhythm | `forms` | T79 | queued |
| T81 | P2 | 6 | "Earlier than this morning" quiet marker | `quiet_marker` | T63 | queued |
| T82 | P2 | 6 | Two-voices metadata in API and HTML | `voices` | T63 | queued |
| T83 | P2 | 6 | Computed-font e2e check for two voices | `voices` | T82, T74 | queued |
| T84 | P2 | 6 | Structured figure_spec extraction + verbatim check | `charts` | T49 | queued |
| T85 | P2 | 6 | Code-drawn SVG bars and timeline | `charts` | T84 | queued |
| T86 | P2 | 6 | Suggested Ask questions from story gaps | `ask_questions` | T63 | queued |
| T87 | P3 | 6 | Streamed Ask answers (SSE) | `ask_stream` | T86 | queued |
| T88 | P3 | 6 | Seasonal publisher support list in private report | — | — | queued |
| T89 | P2 | 6 | Client-side speed measurement in reading_flow_check | — | T60 | queued |
| T90 | P2 | 6 | `content-visibility: auto` on offscreen cards | `content_visibility` | T89 | queued |
| T91 | P2 | 6 | Next-page prefetch | `prefetch` | T89 | queued |
| T92 | P3 | 6 | Header auto-hide on scroll | `header_autohide` | T63 | queued |
| T93 | P2 | 6 | Structured "Why this?" view | `why_view` | T63, T78 | queued |
| T96 | P2 | 6 | Mobile feed headline width optimization | `mobile_headlines` | T63 | queued |
| T94 | P3 | 7 | Owner decision integration and default flips | — | owner picks | queued |
| T95 | P3 | 7 | Final whole-system re-review | — | T45–T93 | queued |

---

# Phase 0 — Foundation

## T63 — Feature flag foundation (P0)

**Purpose:** make every speculative feature switchable without code edits, so
the owner can A/B test with `scripts/experiment_run.py`.

**Files:** `crates/rainbow-config/src/lib.rs`, `scripts/experiment_run.py`,
`docs/build/experiments.md`.

**Implementation:**
1. Add a helper `pub fn feature_enabled(entries: &[(String, String)], name: &str) -> bool`
   returning `true` only when `feature.<name>` is `"true"`, `"1"`, or `"on"`
   (case-insensitive); absent/unknown/invalid means `false`.
2. In `parse_config`, accept any key matching `feature.<simple-token>` where the
   token is ASCII alphanumeric/`_`/`-` and ≤40 chars; reject other `feature.*`
   shapes as unknown keys so a typo is surfaced by `rainbow validate`.
3. Re-export or call `feature_enabled` from `rainbow-cli` via `rainbow_config`.
   Add `feature.*` to the example config as commented documentation, not enabled.
4. Confirm every experiment in `docs/build/experiments.md` has an entry in
   `EXPERIMENTS` in `scripts/experiment_run.py` (already present).

**Acceptance:** `rainbow validate` accepts `feature.gravity = "on"` and rejects
`feature. = "on"`; `feature_enabled` is pure and unit-tested; unknown feature
keys produce a non-fatal startup warning, not a crash.

**Tests:** `crates/rainbow-config/src/lib.rs` unit tests for `feature_enabled`
and `parse_config` feature-key validation.

**Verification:** `python3 scripts/experiment_run.py gravity --seed-db
~/rainbow/data/rainbow.sqlite3 --no-screenshots` produces a report; A and B
are identical until T78 is implemented.

---

# Phase 1 — Correctness and data safety

## T45 — Unicode-safe offsets in feed and HTML parsers (P0, Part I F1)

**Files:** `crates/rainbow-extract/src/lib.rs` (`strip_submitted_by_lead_in`),
`crates/rainbow-cli/src/main.rs` (`tag_attr`), `crates/rainbow-cli/src/tests/fuzz.rs`,
`crates/rainbow-cli/src/tests/ingest.rs`.

**Problem:** `strip_submitted_by_lead_in` lowercases with Unicode `to_lowercase()`
then slices `trimmed[i + 9..]` using the lowered byte offset. `İ` (2 bytes) →
`i` + combining dot (3 bytes) shifts offsets, causing a char-boundary panic on
feed-controlled text. Repro: `submitted by İ to c 1 points | 2 commentsé rest`.
`tag_attr` (`main.rs:5020-5038`) has the same pattern over discovered HTML.

**Implementation:**
1. Use an ASCII-only lowercasing helper for ASCII markers (e.g.
   `to_ascii_lowercase()` on bytes or `char::to_ascii_lowercase`), so byte
   offsets in the folded string stay identical to the original. Search for
   `" comments"` in the ASCII-folded string and slice the original at `i + 9`.
   Keep the existing 250-char and `"submitted by"` checks.
2. Apply the same ASCII-only folding in `tag_attr` before searching for
   `format!("{name}=")`.
3. Audit other `to_lowercase()` + original-slice sites found in the review:
   `crates/rainbow-cli/src/render.rs:387` already clamps to char boundaries
   (`floor_char_boundary`/`ceil_char_boundary`) — keep it. `main.rs:3217`
   (`strip_trailing_placeholder`) uses `low.ends_with(run)` and computes
   `b.len() - run.len()`; with ASCII-only runs this is safe, but switch to
   `to_ascii_lowercase()` for byte-exact offsets.

**Acceptance:** no parser panics on any Unicode input; the exact repro input
returns `"rest"` without panicking; all existing ASCII fixtures unchanged.

**Tests:** add both hostile inputs to `g27_unicode_fuzz_stays_panic_free_and_bounded`
and a dedicated `f17_unicode_lead_in_does_not_panic` in `tests/ingest.rs` feeding
a full RSS item through `parse_feed`; add `g25_discover_feeds_unicode_attr_does_not_panic`.

## T46 — WAL-safe pre-migration backup (P0, Part I F2)

**Files:** `crates/rainbow-store/src/lib.rs:191-195`, `crates/rainbow-cli/src/tests/misc.rs`.

**Problem:** `migrate()` copies the main DB file with `std::fs::copy` for the
`.pre-migration` safety copy. Under WAL, committed frames can live only in the
`-wal` file; a raw copy loses them. Verified with a temporary SQLite DB whose
raw copy had no table at all.

**Implementation:**
1. Replace `std::fs::copy` with `Connection::open(&backup)` +
   `rusqlite::backup::Backup::new(conn, &mut dest)` +
   `run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)` +
   `verify_db(&backup)` (reuse constants/helper from `main.rs`).
2. Remove the temp file on any error and return a descriptive `Err`.
3. Apply `0600` permissions on Unix (T53 will centralize this).

**Acceptance:** a DB with `PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0`
and an open writer holding uncheckpointed commits produces a `.pre-migration`
copy that contains those commits and passes `quick_check`.

**Tests:** `tests/misc.rs::migration_backup_includes_wal_commits`.

## T47 — Refresh FTS and significance on re-ingest (P0, Part I F3)

**Files:** `crates/rainbow-store/src/lib.rs:427-550`, `crates/rainbow-cli/src/tests/misc.rs`.

**Problem:** `ON CONFLICT(url) DO UPDATE` updates title/summary/body but never
`significance` or `independent`; FTS is refreshed only when `!existed ||
body_changed`. Title-only re-ingest leaves stale FTS terms and ranking.

**Implementation:**
1. Compute `independent` as today (duplicate-body scan) and pass it in the
   conflict update; recompute `significance` using
   `rainbow_extract::score_significance(&s.title, &final_body)` and write it
   in the conflict update. Do not import ranking taste: this is the existing
   deterministic baseline score, kept in sync with the stored text.
2. Track `indexed_changed` = `!existed || body_changed || old_title != s.title
   || old_summary != final_summary`. Delete + insert `stories_fts` when
   `indexed_changed` (keeping the existing "delete before upsert" rule for
   external-content FTS).
3. Decide metadata-only revision semantics: **keep current behavior**
   (no revision bump for title/summary-only changes, as pinned by
   `i04_same_url_revises_and_distinct_urls_stay_separate`); record the decision
   in `docs/decisions.md` so it is explicit.

**Acceptance:** after re-ingesting a URL with a new title, `stories_fts MATCH`
finds the new title and no longer finds the old title; significance reflects
the new text; revision/snapshot counts are unchanged for metadata-only refresh.

**Tests:** extend `i04_same_url_revises_and_distinct_urls_stay_separate` and
`i04_fts_matches_after_insert_and_revision`.

---

# Phase 2 — Security and privacy

## T50 — Canonical loopback-only model endpoint check (P1, Part I F6)

**Files:** `crates/rainbow-llm/src/lib.rs`, `crates/rainbow-cli/src/tests/misc.rs`,
`docs/architecture.md` §8.

**Decision:** loopback-only per architecture. LAN model endpoints are a
separate owner decision, not part of this task.

**Implementation:** replace the string prefixes in `is_local_endpoint` with a
canonical parse (reuse `rainbow_fetch::parse_http_target` if cycle-free, or a
small local parser): require `http://`, reject userinfo/whitespace/control chars,
parse host as `IpAddr` and allow only `127.0.0.0/8`, `::1`, or `localhost`
(case-insensitive), with a valid port 1–65535 (default 80 when omitted).
Update `docs/architecture.md` §8 and the test that currently asserts
`is_local_endpoint("http://192.168.1.50:9292")`.

**Acceptance:** `localhost.attacker.example`, `127.attacker.example`,
`10.evil.example`, `https://127.0.0.1`, `http://user@127.0.0.1` all return
`false`; `http://127.0.0.1:9292/v1`, `http://localhost/v1`,
`http://[::1]:9292/v1` return `true`.

**Tests:** `e04_providers_local_only_and_versioned_prompts` extended with the
bypass hosts; `rainbow validate` shows remote/refused for a spoofed host.

## T53 — Private file permissions + repair command (P1, Part II F21)

**Files:** `crates/rainbow-cli/src/main.rs` (`open_db`, `init`), `commands.rs`
(`cmd_backup`, `cmd_restore`, `cmd_maintain`), `crates/rainbow-store/src/lib.rs`,
`tests/backup.rs`.

**Problem:** live `rainbow.sqlite3` and backups are `0644` under `0775` dirs,
exposing reading history, saved stories, preferences, diary, and pairing hashes
to other local accounts; `private-report.md` is already `0600`.

**Implementation:**
1. On Unix (`#[cfg(unix)]`), set `0700` on `data_dir()` and `data_dir()/backups`,
   and `0600` on `rainbow.sqlite3`, `backup.sqlite3`, `.pre-migration`,
   `.pre-restore`, and `backups/rainbow-*.sqlite3` right after creation/rename.
   Apply in `init`, `open_db` (if newly created), `cmd_backup`, `cmd_restore`,
   and `migrate`.
2. Add `rainbow maintain permissions` that walks `data_dir()` and tightens
   those modes (never loosens, never deletes). Document in `docs/architecture.md` §9.
3. Run the repair command once on the live data folder as a separate, explicitly
   authorized ops step after merge (do not do it in this review).

**Acceptance:** newly created homes have `0700` dirs and `0600` DB/backup files;
the repair command fixes a deliberately loosened temp home.

**Tests:** Unix mode assertions in `tests/backup.rs` for init/backup/restore/repair.

## T54 — Security headers on 503 overload response (P1, Part II F22)

**Files:** `crates/rainbow-cli/src/main.rs:4252-4257`, `tests/http.rs`.

**Problem:** the `MAX_CONNECTIONS` overflow response writes a bare
`HTTP/1.1 503` without `SECURITY_HEADERS`.

**Implementation:** emit `SECURITY_HEADERS` on that response (or route it
through a small `respond_status` helper). Do not change the status or body.

**Acceptance:** the 503 carries CSP (`default-src 'self'`), `nosniff`,
`no-referrer`, and `frame-ancestors 'none'`.

**Tests:** `http_overload_503_carries_security_headers` holding 64 sockets and
reading the 503 response headers; assert all four.

---

# Phase 3 — Model, search, and reliability

## T48 — Search and Ask over fetched article text (P1, Part I F4)

**Files:** `crates/rainbow-cli/src/main.rs` (`ask`, `search_fts`, `write_article_success`),
`router.rs:560-693`, `crates/rainbow-store/src/lib.rs` (`SCHEMA`, `try_prune_old_at`).

**Decision:** full article text should be searchable because story pages already
display it. Minimum viable implementation: an auxiliary FTS5 table
`article_fts USING fts5(body, content='', contentless_delete=1)` keyed by
`rowid=story_id`, maintained whenever `write_article_success` stores text and
deleted on `try_prune_old_at`. Do not make `stories_fts` external-content over
`article_texts` (it would break the existing external-content delete order).

**Implementation:**
1. Add `article_fts` to `SCHEMA` and `add_article_fts` idempotent migration.
2. In `write_article_success`, `DELETE FROM article_fts WHERE rowid=?1` then
   `INSERT INTO article_fts(rowid, body) VALUES(?1, ?2)` (contentless table
   delete is safe even when absent — verify in a test).
3. Add `search_article_fts(conn, query, limit)` mirroring `search_fts`.
4. In `/search` (`router.rs:573-608`), union `search_fts` and
   `search_article_fts` ranked IDs (dedupe, preserve BM25 order); when both are
   empty, use `load_stories_sorted(conn)` instead of `load_stories(conn)` so
   significance-0 hits survive the fallback. Keep `safe_snippet` over the
   displayed body.
5. In `ask()` (`main.rs:2774-2783`), build the haystack from
   `display_body(conn, &s)` instead of `s.body` so Ask can quote article-only
   passages; `find_evidence`/`validate_evidence` already validate against the
   same body.
6. Delete orphan `article_fts` rows in `try_prune_old_at`.

**Acceptance:** a story with a 119-char feed body and 5,914-char article text
is found by `/search` and `ask` on an article-only term with a checked citation;
significance-0 story survives the lexical fallback.

**Tests:** `tests/jobs.rs::search_and_ask_find_article_only_terms` and
`tests/router.rs::search_fallback_keeps_significance_zero_hits`.

## T49 — Move figures enrichment off the read path (P1, Part I F5)

**Files:** `crates/rainbow-cli/src/main.rs` (`figures_for_story`, `figures_source`,
`generate_*`), `jobs.rs`, `render.rs:662-673`, `router.rs:421,507`, `health.rs`,
`crates/rainbow-store/src/lib.rs`.

**Problem:** `figures_for_story` claims a budget unit and calls
`chat_completion` synchronously inside `/story/{id}` and `/api/story/{id}`,
violating "no model on the read path" and lacking a cache.

**Implementation:**
1. Add `story_figures(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL,
   figures TEXT NOT NULL, model TEXT NOT NULL, created INTEGER NOT NULL)` to
   `SCHEMA` + idempotent add-column/table migration and retention cascade.
2. New job kind `figures` with payload `story_id`, claimed/committed like
   `summary`, enqueued by `scheduler_pass` for head/visible stories that lack a
   current-revision `story_figures` row and are not placeholder-only.
3. Move `figures_source` + `chat_completion` + verbatim line check into
   `generate_figures(conn, &story)`; store the resulting `Vec<Figure>` JSON
   with `write_figures` in `commit_with_result`.
4. Replace `figures_for_story` body with a pure lookup of the current-revision
   stored row (falling back to extractive `enrich_figures` if no row exists,
   with **no model call**).
5. Add `figures` to `health_budget_issues` list in `health.rs:399`.
6. Keep `figures_html_for_story` filtering sentences already in the timeline.

**Acceptance:** with `agent.figures.strategy=model` and a local provider
configured, `/story/{id}` and `/api/story/{id}` never call `provider_for` or
`chat_completion`; the worker produces a revision-pinned `story_figures` row;
retention deletes it; health warns when the figures budget is exhausted.

**Tests:** `tests/jobs.rs::figures_job_is_revision_pinned_and_read_path_is_model_free`,
`tests/jobs.rs::health_budget_issues_includes_figures`.

## T51 — Job leases cover composite worst cases (P1, Part I F7)

**Files:** `crates/rainbow-cli/src/jobs.rs:306-328`, `main.rs` (`article_fetch_config`,
`ingest_limits`, `STARTER_OPML`), `tests/jobs.rs`.

**Problem:** comparison jobs get a 150 s lease but can perform two thin-article
fetches (robots 10 s + article ≤60 s each) before a 120 s model call; ingest
gets 900 s but 65 feeds at 60 s with 3 workers can exceed 1,300 s.

**Implementation:**
1. Extract `pub(crate) fn lease_secs_for(kind: &str, feed_count: usize,
   article_timeout: u64) -> i64` (pure):
   - model kinds (`research`, `summary`, `cluster`): `150`;
   - `comparison`: `2 * (10 + article_timeout) + 150` (clamped ≥150, ≤450);
   - `article`: `10 + article_timeout` (clamped ≥90);
   - `ingest`: `(feed_count.div_ceil(3) as i64) * article_timeout + 60`;
   - else `60`.
2. Use `lease_secs_for` in `claim_job`; compute `feed_count` from
   `config_entries()` or a safe default of 65 and `article_timeout` from
   `ingest_limits().0`.
3. Keep the lease-owner/requeue logic unchanged.

**Acceptance:** no handler can outlive its lease under allowed config values;
pure function tests cover the comparison and ingest worst cases.

**Tests:** extend `tests/jobs.rs::w05_lease_covers_the_kind_worst_case`.

## T52 — Diversity loop guarantees three topics (P1, Part I F8)

**Files:** `crates/rainbow-cli/src/main.rs:527-563`, `tests/misc.rs`.

**Problem:** `feed_order_with` breaks after one swap and never updates its
`topics` snapshot, so it can return only two topics in the first ten even when
three exist later.

**Implementation:** track a mutable `HashSet<&str>` of topics in the first
`head = stories.len().min(10)` entries; iterate `stories.iter().enumerate().skip(head)`,
and for each story whose topic is not in the set, `stories.swap(i, head - 1)`,
insert the topic, and continue until the set has 3 distinct topics or candidates
run out. Preserve determinism and the existing major-event sort.

**Acceptance:** with 10 "world" stories in the top slots plus later "science"
and "math" stories, the first ten contain 3 distinct topics.

**Tests:** `tests/misc.rs::i05_diversity_swaps_enough_stories_for_three_topics`.

## T61 — Budget retry telemetry and honest health wording (P2, Part II F30/F32)

**Files:** `crates/rainbow-cli/src/health.rs:236-255,393-415`, `tests/jobs.rs`.

**Implementation:**
1. Change `health_budget_issues` so `cluster` says "cluster daily budget
   exhausted; candidate pairs are skipped or fail until the UTC day boundary"
   instead of claiming an extractive fallback that does not exist.
2. In `health_job_issues`, append the newest `last_error` (truncated to 80
   chars, escaped only if ever rendered in HTML — here it is plain text) to
   each of the three newest failure lines.
3. Add an informational count of failed-job attempts in the last 24h
   (`SUM(attempts) WHERE status='failed' AND done_at > now-86400`) to
   `cmd_health` output as `failed_attempts_24h=N`, so retry budget spend is
   visible without changing accounting.

**Acceptance:** scheduler health log and `rainbow health` both show error
reasons and the honest cluster message; no ranking/budget semantics changed.

**Tests:** update `h8_failed_job_warning_breaks_down_by_kind_and_names_newest`
and `health_checks_*`.

---

# Phase 4 — Performance and UI consistency

## T55 — Fast-path health/assets and once-per-process migrate (P2, Part II F23)

**Files:** `crates/rainbow-cli/src/router.rs:42-137`, `main.rs:176-190`,
`tests/http.rs`.

**Implementation:**
1. Move the `/assets/*` and `/healthz` GET/HEAD branches **before** `let conn =
   open_db();` in `router::handle`.
2. Introduce `static MIGRATED: OnceLock<()>` in `open_db()`; run `migrate(&p,
   &conn)` only when `MIGRATED` is unset, then set it. CLI commands that need
   an explicit migration (init, maintain) call `migrate` directly. On error,
   do not set the flag.
3. Keep `PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000`
   on every open.

**Acceptance:** `/healthz` and `/assets/ui.css` do not open/migrate the DB on
warm requests; `scripts/stress_check.py` 960 requests still all 200 with no
errors; fresh DB migration still runs on first open.

**Tests:** `tests/http.rs::health_and_assets_do_not_require_migration` using a
read-only DB directory or a pure seam; re-run `scripts/perf_check.sh`.

## T56 — Semantic `<time>` matches local day dividers (P2, Part II F24)

**Files:** `crates/rainbow-cli/src/render.rs:326-362`, `tests/render.rs`.

**Implementation:** `iso_day` calls `unix_day_local(ts)`; `relative_time` uses
`civil_from_days(unix_day_local(now_ts)).0` for `this_year`. Keep empty string
for `ts <= 0`.

**Acceptance:** under `TZ=America/New_York`, a story published at
`2026-12-31T04:00:00Z` (Dec 30 23:00 EST) gets `<time datetime="2026-12-30">`
and a "Yesterday" divider, matching the visible date.

**Tests:** `tests/render.rs::iso_day_matches_local_divider_day` with `TZ` set
in a subprocess or via a pure helper taking `offset_secs`.

## T57 — Infinite-scroll markers, research errors, popstate abort (P2, Part II F25)

**Files:** `crates/rainbow-ui/src/js/40-feed.js`, `50-actions.js`, `35-sheet.js`,
`scripts/reading_flow_check.py`.

**Implementation:**
1. `loadMore()`: select `'main .card, main .day-marker'` instead of only
   `main .card`, dedupe cards by `data-id` as today, and insert every selected
   node in document order before the sentinel. Keep `.day-marker` nodes even if
   their adjacent cards are already present.
2. `researchPage()`: check `pr.ok`; on failure parse JSON and show
   `pd.error || 'Could not start research.'`, then return. Mirror `researchSheet()`.
3. `popstate` handler: call `rbAbortAsk(); rbAbortRes();` before removing the sheet.

**Acceptance:** pages 2+ show day dividers during infinite scroll; a 429 from
`/api/research` shows the error immediately; back navigation aborts pending
Ask/Research fetches.

**Tests:** extend `scripts/reading_flow_check.py` to assert `.day-marker` count
grows after scroll, and add a bundle assertion in `tests/render.rs` for
`researchPage` status handling and popstate abort.

## T58 — Content-version `boot.js` (P2, Part II F26)

**Files:** `crates/rainbow-cli/src/render.rs:203-220`, `router.rs:128-136`,
`tests/media.rs`.

**Implementation:** compute `boot_version()` with `OnceLock` over
`asset_version(&layout_script())`, append `?v={boot_version()}` to
`/assets/boot.js` in `page()`, and serve `/assets/boot.js` with
`max-age=31536000, immutable`.

**Acceptance:** the boot script URL changes when the generated script changes;
a deploy cannot leave phones on an old pre-paint theme script for 5 minutes.

**Tests:** extend `ui_assets_are_content_versioned_and_favicon_inlined`.

## T59 — Reject duplicate Host/Origin and bad HTTP version (P2, Part II F27)

**Files:** `crates/rainbow-cli/src/main.rs:3860-3912`, `tests/misc.rs`.

**Implementation:** in `parse_request_from`, require a 3-token request line
with `HTTP/1.0` or `HTTP/1.1` as the third token; detect duplicate `host` or
`origin` header names case-insensitively and return `Err(())` (400). Reject
duplicate `content-length` with differing values.

**Acceptance:** `GET / HTTP/1.1` with two `Host:` lines returns 400; normal
requests unchanged.

**Tests:** `t05_http_line_limits_and_head_flag` extended with duplicate-header
and bad-version fixtures.

---

# Phase 5 — Ops, tests, and lower-severity fixes

## T60 — Correct doc drift and wire hermetic checks into CI (P2, Part II F28/F29)

**Files:** `docs/architecture.md`, `docs/ui.md`, `.github/workflows/ci.yml`,
`docs/decisions.md`.

**Implementation:**
1. Architecture §3: `story_tokens` is a title-token index for clustering,
   not the search index (search = `stories_fts` + `embeddings`).
2. Architecture §10: remove "None of those exist yet" and accurately list
   `tests/fuzz.rs`, `scripts/contrast_check.py`, `scripts/stress_check.py`,
   `scripts/reading_flow_check.py`, and `l04_simulated_month_ages_out_unsaved_keeps_saved`.
3. UI §3: mark the `voice: source | system` field and computed-font test as
   owner-gated proposals (T82/T83), not shipped promises. UI §4: reconcile the
   "no brand accent" and "avoid cream paper with serif and terracotta accent"
   statements with the shipped Reading palette, or record a design decision to
   change the palette (owner-gated; do not change colors here).
4. CI: add a `checks` job running `python3 scripts/contrast_check.py`,
   `python3 scripts/reading_flow_check.py`, and `bash scripts/check_packet.sh`.
   Both Python checks skip cleanly when Chrome is absent; keep `perf_check.sh`,
   `perf_scale_check.sh`, and `stress_check.py` as manual/nightly and say so.

**Acceptance:** no factual contradictions in architecture/ui docs; CI runs the
hermetic browser/contrast checks; full gate green.

## T62 — Verify the lower-severity fix bundle (P2, Part I §9)

**Status:** umbrella card. Close only when T64–T71 are all `done`, their tests
pass, and a combined temp-home check runs cleanly.

## T64 — Validate `story_id` in `/api/feedback` (P2)

**Files:** `crates/rainbow-cli/src/router.rs:1149-1172`, `tests/http.rs`.
**Work:** return 404 (or 400) with `{"error":"story not found"}` when a
positive `story_id` is absent from `stories`; keep the existing valid-kind
check. Do not write a diary row for an invalid ID.
**Tests:** extend `http_feedback_api_records_and_validates_kind` with
`story_id: -1`, `999999`, and missing `story_id`.

## T65 — ASCII-safe error truncation in Sources page (P2)

**Files:** `crates/rainbow-cli/src/render.rs:908-916`, `tests/render.rs`.
**Work:** replace `&reason.trim()[..90]` with a char-boundary-safe truncation
(`chars().take(90).collect::<String>()`), matching the pattern used elsewhere.
**Tests:** `sources_html_renders_multibyte_error_reason_without_panic`.

## T66 — Decode entities in JSON Feed `content_html` (P2)

**Files:** `crates/rainbow-extract/src/lib.rs:168-176`, `tests/ingest.rs`.
**Work:** wrap `strip_tags(&strip_read_more_anchors(&strip_non_text_blocks(h)))`
in `decode(&...)` (same as RSS branch) before `normalize_feed_text` and
`truncate_lead`.
**Tests:** JSON Feed fixture with `content_html` containing `&amp;` and `&#8217;`.

## T67 — Timezone-aware feed date parsing (P2)

**Files:** `crates/rainbow-core/src/lib.rs:248-306`, `tests/misc.rs`, `tests/ingest.rs`.
**Work:** parse trailing `Z` or `+hhmm`/`-hhmm` offsets in ISO timestamps and
RFC 1123 zone abbreviations (`GMT`, `UTC`, `EST`, `EDT`, `CST`, `CDT`, `MST`,
`MDT`, `PST`, `PDT`) and subtract the offset to UTC epoch seconds; ignore
unrecognised zones safely (fall back to treating as UTC as today). Guard
offset ranges (-14:00..+14:00) against overflow.
**Tests:** `parse_date("2026-12-31T04:00:00+02:00") == parse_date("2026-12-31T02:00:00Z")`;
RFC 1123 `EST`/`PDT` cases; existing `parse_date` tests unchanged.

## T68 — Budget accounting evaluation and decision (P2, blocked on owner)

**Files:** `docs/eval-budget-retries-2026-12-31.md`, `docs/decisions.md`.
**Work:** measure how many of today's 500 summary/cluster claims were retries
after llama-swap 429s (from `jobs.attempts` and `last_error`), compare
per-attempt vs per-payload-day accounting, and write an evaluation recommending
one. **Do not change `claim_budget` semantics** until the owner records a
decision. When unblocked, this opens T73.

## T69 — Avoid article-body reads in summary enqueue (P2)

**Files:** `crates/rainbow-cli/src/jobs.rs:41-134`, `tests/jobs.rs`.
**Work:** add `AND LENGTH(body) >= 160` to the SQL candidate queries where
appropriate, and in the per-candidate check inspect `stories.body` first;
only call `display_body(conn, &story)` when the stored feed body is thin.
Preserve exact enqueue decisions and caps.
**Tests:** `enqueue_visible_summaries_uses_article_only_when_feed_body_thin`.

## T70 — Per-peer rate limits (P2)

**Files:** `crates/rainbow-cli/src/main.rs:5742-5752`, `router.rs` (four call sites),
`auth.rs:100-118`, `tests/http.rs`.
**Work:** key rate-limit windows by `stream.peer_addr().ip().to_string()` in a
bounded `HashMap<IpAddr, (i64, u32)>` (cap at 256 entries, evict oldest window),
keeping the same limits (10/min pair, 20/min ask/research, 6/min discover).
Preserve the pure `window_rate_allowed` unit test by adding a `RateLimiter`
struct around it.
**Tests:** two different loopback-bound client IPs (or injected peer keys) do
not share a quota; one client still hits 429.

## T71 — CSPRNG pairing codes and checked session insert (P2)

**Files:** `crates/rainbow-cli/src/main.rs:5754-5769`, `auth.rs:134-142`,
`tests/auth.rs`.
**Work:** `issue_pairing` reads 8 bytes from `/dev/urandom` via the existing
fail-closed `session_token_from`-style reader (hex 16 chars); return
`Result<(i64, String), String>` or fail closed without minting a code if
entropy is unavailable. In `issue_session`, check the `INSERT` result and
return `None` on failure. Keep one-time redemption, 15-minute expiry, and
SHA-256-only storage.
**Tests:** `t12_pair_issues_session_cookie_and_session_validates` plus a
`Failing` reader test for `issue_pairing`.

## T72 — Prune after ingest; honest ingest counts (P2)

**Files:** `crates/rainbow-cli/src/ingest.rs:154-319`, `main.rs` (`auto_prune_if_due`),
`tests/ingest.rs`, `tests/http.rs`.
**Work:** (1) call `auto_prune_if_due` at the end of a scheduled `cmd_ingest`
tick (not manual `rainbow ingest <url>`) so newly ingested old-dated items
respect the 30-day window; (2) have `insert_story` return whether it inserted
or revised (`Result<bool, String>` or a small enum) and report
`Ingest complete: N new, M revised, K unchanged` instead of counting every
successful call as "stored".
**Tests:** temp-home ingest with an old-dated feed item asserts it is pruned on
a due tick; double-ingest asserts second run prints 0 new / N unchanged.

## T73 — Deduplicate budget claims by payload/day (P2, blocked on T68)

**Files:** `crates/rainbow-cli/src/main.rs` (`claim_budget`, `resolve_strategy`),
`rainbow-store/src/lib.rs`, `docs/decisions.md`.
**Work:** only after T68's owner decision: add `payload TEXT DEFAULT ''` to
`budget_claims` (or a `budget_claim_keys` table) so retries of the same
`(task, payload, UTC day)` share one claim. Keep atomic upsert, daily limit,
and `task_budget_used` semantics consistent; update health wording.
**Tests:** three attempts on one story/pair consume one budget unit; distinct
payloads still consume one each.

## T74 — Expand browser-JS e2e coverage (P2)

**Files:** `scripts/reading_flow_check.py`, `crates/rainbow-cli/src/tests/render.rs`.
**Work:** extend the CDP browser check to cover: opening and closing the sheet
with Escape and focus return, `j`/`k`/`s`/`l`/`x`/`/`/`?` shortcuts, Ask
abort on close, Listen panel render/stop, theme/layout switch preserving
scroll position, and zero console errors. Keep skip-when-Chrome-absent behavior.
**Tests:** `python3 scripts/reading_flow_check.py` prints an expanded
`ok:` line with each assertion.

## T75 — Backup/drill with uncheckpointed WAL writer (P2)

**Files:** `crates/rainbow-cli/tests/http.rs`.
**Work:** companion to T46: temp-home DB with `PRAGMA wal_autocheckpoint=0`,
open writer connection holding WAL-only commits, run
`rainbow backup` then `rainbow drill <archive>`; assert the story count
includes the WAL-only row and assets are paired.
**Tests:** `cli_backup_drill_includes_uncheckpointed_wal_commits`.

## T76 — Structured scheduler metrics / request IDs (P3)

**Files:** `crates/rainbow-cli/src/main.rs`, `router.rs`, `commands.rs`.
**Work:** low priority observability: emit one structured `scheduler:` line with
machine-readable `key=value` fields (already mostly true), add a per-response
`X-Rainbow-Route` header only for `/api/` routes, and add
`rainbow doctor --json` (or `rainbow status --json`) for health scripts. Do
not log reading data, titles, or personal details.
**Tests:** `tests/http.rs::api_routes_carry_route_header`; `check_public.sh` clean.

---

# Phase 6 — Feature proposals (all behind `feature.*` flags, default off)

Every task in this phase requires T63 first, adds its flag to
`docs/build/experiments.md` and `EXPERIMENTS` in `scripts/experiment_run.py`,
and **does not change any default**. Both options stay available until the
owner records a decision (T94).

## T77 — Gravity classifier (P1, proposal P1)

**Files:** `crates/rainbow-cli/src/main.rs` or new `src/gravity.rs`,
`crates/rainbow-core/src/lib.rs` if pure.
**Decision:** start with a small, transparent, deterministic lexical classifier
plus a curated exception list in code, not a model call on the read path:
- `grave`: death, killed, earthquake, war, massacre, suicide, funeral, crash,
  disaster, flood, wildfire, ceasefire (when paired with casualties), missing.
- `light`: sports, game, festival, recipe, cute, pet, comedy, trailer, album,
  celebrity, meme.
- everything else `serious`/`neutral` (keep two middle buckets or one; choose
  `neutral` for v1 to stay small).
Order: grave > light > neutral. Expose `pub fn gravity(title: &str, topic:
&str) -> Gravity` with unit fixtures from the real starter corpus (at least 20
headlines hand-checked). Do not use gravity to remove stories or change
significance. Flag: `feature.gravity`.
**Acceptance:** deterministic classification, no false `grave` on "game" or
"death toll" nuance handled by curated exceptions; documented in
`docs/eval-gravity-2026-12-31.md`.

## T78 — Adjacency ordering pass and Why reason (P1, proposal P1)

**Files:** `crates/rainbow-cli/src/main.rs` (`feed_order_with`, `why`),
`tests/misc.rs`, `scripts/experiment_run.py` (`gravity`).
**Implementation:** when `feature_enabled(entries, "gravity")`, apply adjacency
after the existing sort and diversity pass on the first 40 stories only:
no `grave` immediately adjacent to `light`; at most two `grave` in a row.
When a story is moved, record `(story_id, moved_by)` in a small local map and
append a plain sentence to `why()`: "Moved down one place so it would not
follow a report of deaths." (or "so grave news would not sit beside light
news"). Never remove or reorder beyond the minimal adjacent swap. Keep
determinism.
**Acceptance:** frozen-day evaluation on a 40-story fixture proves both rules;
a `why()` test checks the explanation appears only when a move occurred.
**Experiment:** `python3 scripts/experiment_run.py gravity`.

## T79 — Feed form selection (P2, proposal P2)

**Files:** `crates/rainbow-cli/src/render.rs` (`card_inner`, `render_feed_cards`),
`tests/render.rs`, `scripts/experiment_run.py` (`forms`).
**Decision:** implement three forms, no automatic images:
- `Lead`: `i == 0` (already exists),
- `Brief`: `body.chars().count() < 160` and `significance < 20` (headline +
  meta + actions, no lede),
- `Long read`: `reading_time(body) >= 8` (add a quiet "N min" meta item),
- `Standard`: everything else.
Emit `data-form="<lead|brief|long|standard>"` on `<article class="card">` so
CSS can style each. Skip Picture/Conversation/Plate/Figure forms for now:
they need automatic licensed media or structured figures (T85).
**Acceptance:** form is deterministic from stored fields, unchanged when flag
is off, and covered by unit tests for all four branches.
**Experiment:** `forms`.

## T80 — Form CSS and two-picture rhythm (P2, proposal P2)

**Files:** `crates/rainbow-ui/src/ui.css`, `scripts/contrast_check.py` if tokens
change, `scripts/experiment_run.py` (`forms`).
**Implementation:** style `[data-form=brief]` (compact vertical rhythm, no
lede) and `[data-form=long]` (slightly larger serif headline) in both Reading
and Index, light and dark. Add a `data-picture` hook and a server-side rule
"at most two consecutive licensed media figures in the feed" for when licensed
assets exist (currently manual, so the rule is a tested helper). Re-run
`contrast_check.py`; no palette change.
**Acceptance:** all four layout/theme combinations pass contrast; screenshots
for Reading/Index light/dark at 1280/390 captured in `docs/shots/forms/`.

## T81 — "Earlier than this morning" quiet marker (P2, proposal P3)

**Files:** `crates/rainbow-cli/src/render.rs` (`render_feed_cards`, `day_label`),
`tests/render.rs`, `scripts/experiment_run.py` (`quiet_marker`).
**Implementation:** when `feature_enabled(entries, "quiet_marker")` and a card
crosses from the reader's local today into an earlier day, emit
`<div class="day-marker">Earlier than this morning</div>` instead of the bare
weekday for that first earlier-day group (subsequent days keep normal labels).
Do not pad or reorder; keep the existing "caught up" state. Include the marker
in infinite-scroll imports (T57).
**Acceptance:** unit test with today/yesterday fixtures asserts exactly one
quiet marker; end state unchanged.
**Experiment:** `quiet_marker`.

## T82 — Two-voices metadata in API and HTML (P2, proposal P4)

**Files:** `crates/rainbow-cli/src/router.rs:379-520`, `render.rs`, `35-sheet.js`,
`tests/http.rs`, `scripts/experiment_run.py` (`voices`).
**Implementation:** when `feature_enabled(entries, "voices")`:
- `/api/story/{id}` adds `"voice": "source"` on `title`, `paragraphs`, `quotes`,
  and `"voice": "system"` on `summary`, `gist`, `comparison`, `timeline`,
  `figures`, `why`, `answer` — as a structured `"voices": {field: "source"|"system"}`
  map plus a top-level `"voice": "mixed"` so the shape stays backward-compatible.
- Story page and sheet add `data-voice="source|system"` to the corresponding
  containers and set CSS `--voice-serif`/`--voice-sans` to the existing serif
  and sans tokens. Keep system fonts (no downloads).
**Acceptance:** no text content changes; clients can distinguish publisher from
generated text without a badge; existing e2e assertions still pass with flag off.

## T83 — Computed-font e2e check for two voices (P2, proposal P4)

**Files:** `scripts/reading_flow_check.py`, `crates/rainbow-cli/src/tests/render.rs`.
**Work:** extend the CDP check to compute `getComputedStyle(el).fontFamily` for
a publisher headline (`data-voice=source`) and a gist paragraph
(`data-voice=system`) and assert they differ; run with
`feature.voices = "on"` in the temp-home config. Keep skip-when-Chrome-absent.
**Acceptance:** `reading_flow_check.py` prints `voices_font_split=yes`.

## T84 — Structured `figure_spec` extraction + verbatim check (P2, proposal P5)

**Files:** `crates/rainbow-cli/src/main.rs` (`generate_figures` from T49),
`crates/rainbow-enrich/src/lib.rs`, `crates/rainbow-store/src/lib.rs`.
**Decision:** extend `story_figures` with `spec TEXT NOT NULL DEFAULT '[]'`
(idempotent migration). When `feature.charts=on` and the figures job runs with
a model, ask for JSON rows `{type: "bars"|"timeline", label, value, unit,
sentence}`; accept a row **only** if `sentence` appears verbatim in
`display_body` and `label`/`value`/`unit` appear in that sentence. Store both
the existing extractive `figures` JSON and the validated `spec` JSON.
**Acceptance:** no model-authored SVG or ungrounded values; malformed JSON falls
back to extractive sentences; retention cascades the column.
**Tests:** `tests/jobs.rs::figure_spec_rejects_ungrounded_rows`.

## T85 — Code-drawn SVG bars and timeline (P2, proposal P5)

**Files:** `crates/rainbow-cli/src/render.rs` (`figures_html_for_story`),
`crates/rainbow-ui/src/ui.css`, `tests/render.rs`, `scripts/experiment_run.py` (`charts`).
**Implementation:** when `feature.charts=on` and a current-revision `story_figures`
row has a non-empty `spec`, render small inline `<svg role="img">` bars or a
dated timeline using code-built paths only: bars start at zero, label lines
directly, state unit and source, no legend, no hue coding, and include a
`<figcaption>` / `sr-only` text version listing every value and source
sentence. CSP `img-src 'self' data:` permits inline SVG elements in HTML (no
`<script>`). Keep the typed-sentence fallback when spec is empty.
**Acceptance:** every rendered value traces to a validated sentence;
`scripts/contrast_check.py` still passes; screenshot in `docs/shots/charts/`.
**Experiment:** `charts`.

## T86 — Suggested Ask questions from story gaps (P2, proposal P6a)

**Files:** `crates/rainbow-cli/src/main.rs` (`ask`), `router.rs:1313-1394`,
`35-sheet.js`, `50-actions.js`, `tests/http.rs`, `scripts/experiment_run.py`.
**Implementation:** when `feature.ask_questions=on`, `/api/story/{id}` adds
`"suggested_questions": [q1, q2, q3]` built deterministically from the stored
text with no model call: (1) a question from the top numeric figure's sentence,
(2) a question from the first verbatim quote, (3) "What is still not known?"
only if the text contains uncertainty markers (`may`, `unclear`, `could`,
`investigating`, `not yet`). Cap each at 120 chars. The sheet and story page
render them as three quiet `data-action="ask-suggested"` buttons that fill and
submit the Ask form. Keep global Ask scope (owner-gated decision remains open).
**Acceptance:** no invented questions when the story has no figures/quotes;
clicking a suggestion produces the same validated answer as typing it.
**Experiment:** `ask_questions`.

## T87 — Streamed Ask answers (SSE) (P3, proposal P6b)

**Files:** `crates/rainbow-cli/src/router.rs`, `crates/rainbow-llm/src/lib.rs`,
`crates/rainbow-ui/src/js/35-sheet.js`, `50-actions.js`, `tests/http.rs`.
**Implementation:** when `feature.ask_stream=on`, `POST /api/ask/stream` uses
`curl -N --no-buffer` with an incremental line reader to emit
`Content-Type: text/event-stream` events (`data: {"delta": "..."}` and a final
`data: {"citations": [...], "done": true}`), still grounded only on the
validated extractive excerpts; any failure emits the extractive answer. The
non-streaming `/api/ask` remains unchanged. Client JS reads the stream with
`ReadableStream` and uses `textContent` for deltas.
**Acceptance:** first visible token within 1 s of a warm local model; citations
still exact; aborting closes the stream and stops reading; CSP unchanged.
**Experiment:** `ask_stream`.

## T88 — Seasonal publisher support list in private report (P3, proposal P8)

**Files:** `crates/rainbow-cli/src/main.rs:5933-6046`, `tests/misc.rs`.
**Implementation:** in `render_private_report` (already `0600` in `data/`),
add a "Publications relied on this season" section: top 10 sources by
`COUNT(*) FROM reads JOIN stories` over the last 90 days, with source name and
count only (no story titles or reading details). No public page, no UI nag.
**Acceptance:** report stays in `data/private-report.md` with mode `0600`;
`check_public.sh` clean; unit test checks ordering and 90-day window.

## T89 — Client-side speed measurement (P2, proposal P9)

**Files:** `scripts/reading_flow_check.py`, `docs/ui.md` §9.
**Implementation:** using CDP `Performance.getMetrics` and
`Runtime.evaluate`, record: `firstPaintMs`, `domContentLoadedMs`,
`jsBundleBytes` (sum of `performance.getEntriesByType('resource')` for `.js`),
`layoutShift` (cumulative via `PerformanceObserver` injected before load if
available), and approximate memory (`performance.memory.usedJSHeapSize` when
exposed). Print values in the `ok:` line and write `metrics.json` in the check
output dir. Do not fail on missing browser APIs; mark them `n/a`.
**Acceptance:** `reading_flow_check.py` emits `metrics.json` with all available
fields; `docs/ui.md` §9 records the measured desktop/mobile numbers and sample
size.

## T90 — `content-visibility: auto` on offscreen cards (P2, proposal P9)

**Files:** `crates/rainbow-ui/src/ui.css`, `scripts/reading_flow_check.py`,
`scripts/experiment_run.py` (`content_visibility`).
**Implementation:** when `feature.content_visibility=on`, add class
`rb-cv` to `<body>` (server-rendered) and CSS
`.rb-cv .card { content-visibility: auto; contain-intrinsic-size: auto 180px; }`
so offscreen cards skip drawing while keeping scroll height stable. Verify
position restore and infinite-scroll sentinel behavior.
**Acceptance:** no layout jump in position restore; screenshots identical within
tolerance; measured paint time improves or is documented as neutral.
**Experiment:** `content_visibility`.

## T91 — Next-page prefetch (P2, proposal P9)

**Files:** `crates/rainbow-cli/src/render.rs`, `crates/rainbow-ui/src/js/40-feed.js`,
`scripts/experiment_run.py` (`prefetch`).
**Implementation:** when `feature.prefetch=on`, emit the next page URL as
`<link rel="prefetch" href="/feed?page=2">` in the page head for page 1, and
update it from `nextUrl` inside `loadMore()`. Keep `get_story`/`open_db` fast
(T55) so prefetch requests do not add noticeable load. No model calls.
**Acceptance:** browser network log shows one prefetch per page; no duplicate
cards when infinite scroll later loads the same URL (dedupe by `data-id`).
**Experiment:** `prefetch`.

## T92 — Header auto-hide on scroll (P3, proposal P10)

**Files:** `crates/rainbow-ui/src/js/40-feed.js`, `ui.css`,
`scripts/experiment_run.py` (`header_autohide`).
**Implementation:** when `feature.header_autohide=on`, add class `rb-autohide`
to `<body>` and a passive scroll listener: hide the sticky header when
`scrollY` increases past 120 px and show it when scrolling up or at the top;
respect `prefers-reduced-motion: reduce` (no transform transition). Reset on
`/story/*` and modal open. Keep header reachable by keyboard at all times
(`:focus-within` forces visible).
**Acceptance:** no focus trap, no layout shift, no motion under reduced motion.
**Experiment:** `header_autohide`.

## T93 — Structured "Why this?" view (P2, proposal P11)

**Files:** `crates/rainbow-cli/src/main.rs` (`why`, `why_clustered`), `render.rs`,
`router.rs`, `tests/render.rs`, `scripts/experiment_run.py` (`why_view`).
**Implementation:** when `feature.why_view=on`, `/story/{id}` and the sheet
gain a "Why this story?" disclosure listing plain sentences from stored
components: major-event significance (as a sentence, not a raw score unless
the owner wants it), explicit vs learned topic delta and its source (feedback
count or diary), cluster/independence status, dedupe grouping, and any
gravity/adjacency move from T78. No hidden scores or model opinions; every
line is deterministic from stored data.
**Acceptance:** identical inputs and clock produce identical text; test with
explicit preference, learned delta, and cluster move; no reading data in repo.
**Experiment:** `why_view`.

## T96 — Mobile feed headline width optimization (P2, owner feedback 2026-12-31)

**Files:** `crates/rainbow-ui/src/ui.css`, `crates/rainbow-cli/src/tests/render.rs`,
`scripts/experiment_run.py` (`mobile_headlines`), `docs/build/experiments.md`.

**Problem:** on phones (390 px), feed headlines look squished left and don't
fill the column. Cause: `.card h2` carries `text-wrap:balance` (ui.css:74), an
intentional choice (ui.md §3 "balanced wrapping") that the Index rule does not
reset, so it applies to both layouts. On a wide desktop column balance looks
polished, but the phone content column is only ~358 px (390 − 2×16 px padding).
There, `text-wrap:balance` equalizes line lengths instead of filling each line
to the edge, so a wrapping headline breaks into roughly equal lines that stop
short of the right margin — reading as a compressed block hugging the left.
Headlines that fit on one line are unaffected; the effect grows with headline
length and with the larger lead headline. Owner reports the titles feel
compressed rather than deliberate.

**Investigation needed:** capture 390 px screenshots (light/dark, Reading/Index)
on a frozen fixture day with a mix of short and long headlines. Measure line
widths, wrapping behavior, and visual rhythm. Test approaches:

1. **Baseline (current):** `text-wrap:balance` at all widths.
2. **Phone-only natural wrap:** `text-wrap:wrap` (or `auto`) inside
   `@media (max-width:700px)` so lines fill to the edge and only the last line
   is ragged; balance stays on wider screens where there is room to stretch.
3. **`text-wrap:pretty`:** the newer value that removes single-word orphans
   without forcing full equal-length balancing; a middle ground if `wrap` looks
   too ragged. Verify Chrome/Safari support before relying on it.
4. **Column-width threshold:** keep `balance` only when the headline column is
   wider than ~28ch, switch to natural wrap below. Likely over-engineered for a
   single breakpoint; test only if 2 and 3 both fall short.

Evaluate each for: visual balance, whitespace distribution, readability,
consistency across headline lengths, and whether the design study's "balanced
wrapping" goal (ui.md §3) still holds. Consider how a talented newspaper or
magazine designer would set headlines on a narrow column: do they balance, or
do they fill each line and let the ragged edge fall where it may?

**Implementation:** when `feature.mobile_headlines=on`, apply the winning
approach in a `@media` query. Off by default; the current `balance`-everywhere
behavior stays the default until the owner picks. Add CSS unit assertions to
`tests/render.rs` to pin the new rule once chosen. Capture before/after
screenshots in the experiment report.

**Acceptance:** 390 px screenshots show headlines using more of the column
width without early wrapping; no horizontal overflow; 200% zoom still readable;
desktop unaffected. Full gate green.

**Experiment:** `mobile_headlines`.

---

# Phase 7 — Decision integration and final review

## T94 — Owner decision integration and default flips (P3)

**When:** after the owner records picks in `docs/build/experiments.md`.
**Work:** for each chosen experiment, set the default to the winning value,
remove the losing branch only if the owner asks to simplify, update tests and
`docs/architecture.md` / `docs/ui.md`, record a `docs/decisions.md` entry with
date and evidence, and re-run the full gate plus the experiment report showing
the new default. Never flip a ranking threshold without an eval file.

## T95 — Final whole-system re-review (P3)

**When:** after T45–T93 are done.
**Work:** repeat the Part I/Part II review method at the new HEAD: fresh baseline
(fmt/clippy/tests/registry/check_packet), live read-only health check, browser
reading-flow and contrast checks, perf_check/perf_scale_check, privacy scan
(`check_public.sh`), doc audit against code, and a new prioritized review note
under `docs/reviews/`. Confirm no subagent swarm was launched without checking
local model capacity first.