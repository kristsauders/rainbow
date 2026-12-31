# Overnight task queue and keep-going guide (2026-12-30)

A prioritized, self-contained queue for local agents working on Rainbow without
the owner present. The goal is continuous, evidence-backed improvement: leave
the system visibly better every run, and never leave the queue empty.

## How to work this queue

1. Read `docs/build/README.md`, `docs/build/status.tsv`,
   `docs/build/handoff.md`, and the latest entries of `docs/decisions.md`
   before changing anything. `AGENTS.md` is binding.
2. Pick the first unchecked task in this file whose prerequisites are met.
   Small tasks are intentionally interleaved with medium ones so quick wins
   land while larger items are in progress. If a task is blocked, write why
   under "Blocked / owner decisions", add what you learned to its note, and
   move to the next task. Do not idle.
3. Read the code and tests around the change first. Prefer deleting or
   simplifying code over adding new machinery. Keep it small, fast, tasteful.
4. Make one focused change per commit. The repo is public: no personal
   details, reading data, learned preferences, private hostnames, secrets, or
   copyrighted articles. Check `git diff --staged` before every commit.
5. Run the full gates after every change and fix what they report:

   ```sh
   export PATH="$HOME/.cargo/bin:$PATH"
   node --check crates/rainbow-ui/src/ui.js   # when ui.js changed
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   python3 scripts/validate_build.py
   scripts/check_packet.sh
   ```

6. Do a fresh self-review of your own diff: re-read the task acceptance,
   check edge cases, error paths, escaping, guards, and whether a new test
   would have caught a bug you almost made. Fix what you find before claiming
   done.
7. Verify end to end in a temp home (`RAINBOW_HOME=/tmp/opencode/rb-...`)
   whenever behavior is user-visible or touches ingest/store/backup/serve.
   Test data must be fixtures or temp copies, never the live DB.
8. When done, tick `[x]` here with a one-line evidence note, add a dated entry
   to `docs/build/improvements.md` under `## Done`, and update
   `docs/build/handoff.md` with what changed, how it was checked, and what is
   left. Mark work done only with fresh complete evidence.
9. If the change affects the running service, deploy with
   `cargo build --release && systemctl --user restart rainbow`, then verify
   `systemctl --user is-active rainbow` and `curl -sS
   http://127.0.0.1:8181/feed` returns 200. Restart only `rainbow`.

## Hard rules (do not bend)

- Never weaken the fetch guard (SSRF checks, redirect re-checks, size caps),
  access rules, grounding checks, or privacy limits to pass a test.
- Never touch `~/factory/private`. Never restart `llama-swap` or
  `factory-agents`. Never restart the model service or evict models.
- Ranking, prompt, and threshold changes need an evaluation result saved in
  `docs/` plus an entry in `docs/decisions.md`. Enqueue/plumbing bug fixes do
  not count as ranking changes.
- Do not install system packages or download large files without a clear,
  recorded reason. TTS (`E03`) stays deferred until the owner decides.
- Do not `git push` unless the owner asks in that session. Do not rewrite
  history. Do not delete data, models, backups, or the live DB.
- Live DB reads: use `sqlite3 -cmd '.timeout 5000' "$HOME/rainbow/data/rainbow.sqlite3"`.
  Back up before any migration or destructive operation. Never point a test
  or temp-home command at the live DB.

## Keep going after the queue runs low

When fewer than five tasks are unchecked, do not stop. Run the rotating audit
below (one area per pass), find concrete gaps, and append three to five new
tasks here at the top of the appropriate phase with file pointers, acceptance,
and verification steps. Keep each new task small enough for one session.

Rotating audit checklist:

1. **Security**: state-changing routes and Host/Origin checks; cookie flags;
   redaction in validate/health/errors; pairing expiry/reuse; SSRF and media
   caps; CSRF on GET; escaping in HTML/JSON/JS; log/DB privacy.
2. **Product/UX**: open `/feed`, `/story/<id>`, `/saved`, `/search`, `/topics`,
   `/sources`, `/settings` in a temp home; check empty states, keyboard flow,
   focus restore, mobile width, dark/light contrast, loading and error states.
   Check the reading flow: reload freshness, gist and coverage placement,
   figures, infinite scroll, seen ranking, corrections.
3. **Operations**: `rainbow health`, failed/queued job counts, disk guard,
   backup/drill/vacuum script, retention cascade, scheduler ticks, model budget
   accounting, log noise, migration idempotence.
4. **Performance**: measure before and after with a fixture store (5k stories
   is the target scale): feed composition, page 2, search, story render, topic
   pages, scheduler ticks. Optimize only with numbers.
5. **Code health**: grep for `unwrap`, `expect`, `panic!`, `TODO`, dead code,
   oversized functions in non-test paths; look for duplicated logic that can
   move to `rainbow-store`/`rainbow-enrich` with tests; prefer removing code.
6. **Tests**: cover every fixed bug with a regression test; add HTTP e2e in
   `crates/rainbow-cli/tests/http.rs` for user-visible flows; verify existing
   tests still assert the intended behavior, not an old accident.
7. **Docs and truth**: compare README, `docs/philosophy.md`, `docs/ui.md`,
   `docs/synthesis.md`, and `docs/build/handoff.md` with what the code does.
   Fix overclaims and stale counts; never invent evidence.

If every unchecked task is blocked on an owner decision, write a short
decision brief for the owner in the blocked section, then pick an audit area
and add safe tests, docs, or read-only analysis. Only pause for a genuine hard
blocker (sudo, missing hardware, owner-only decision, irreversible change).

## Phase A: quick wins (small, low risk)

- [x] **A1. Timeline/figure dedupe.** Done `95ea6bd`: `figures_html_for_story`
  drops any figure sentence already shown in the story timeline (extraction
  stays pure); unit test covers overlap, non-timeline body figure, and summary
  figure. Live story 906 now shows 0 duplicate figures; story 208 shows 5
  timeline entries + 4 figures with 0 overlap. Gates green (185 unit + 37
  e2e).
- [x] **A2. Gist and comparison coverage diagnostic.** Done `527e6cf`:
  live check found 13 token-eligible visit stories without comparisons
  because `enqueue_visit_comparisons` stopped at the first 60 visit ids;
  live top-20 gist coverage is 20/20 (94 -> 114 gists, 139 summary jobs
  done). Enqueue now scans the whole active visit (cap still bounds each
  run; unit test `s03_visit_comparisons_cover_whole_visit_beyond_first_pages`).
  Live after deploy: refresh queued 10 comparison jobs beyond the old cutoff.
  Failed jobs observed: 20 cluster + 1 comparison, attempts 3, done_at NULL
  (followed up in A3/A7). Gates green (186 unit + 37 e2e).
- [x] **A3. Job failure triage.** Done `c9bf5cc`: 20 cluster failures were
  created 13:41-14:20 before the enqueue budget guard existed (daily cluster
  budget was 10 then; now enqueue peeks the 500/day budget and skips spent
  budgets). Comparison failures are thin sources without two >=160-char
  texts (stories 12/155 chars, 282/155 chars, 995) after the bounded article
  fetch; they are honest abstentions and cool down for the day. Safe bug
  fixed: `fail_job` now sets `done_at` when a job exhausts attempts (was
  NULL), so health/prune use the real failure time; test updated. Gates
  green (186 unit + 37 e2e).
- [x] **A4. Seen API and ranking e2e.** Existing tests already covered the
  fresh-visit downgrade and reading reset; added
  `http_seen_api_validates_input_and_ignores_unknown_ids` for malformed JSON
  (400), unknown ids (200 marked 0, nothing stored), and mixed known/unknown
  ids (only existing story stored). Gates green (186 unit + 38 e2e).
- [x] **A5. Security regression tests.** Already covered by committed tests:
  endpoint credential redaction (`config_example_uses_only_known_keys` plus
  `redact_secret` unit assertions), one-time pairing reuse rejection
  (`http_pairing...`, 403 on second use), cross-site `GET /feed?refresh=1`
  rejection and POST-only `/api/listen/<id>` plus cross-site listen refusal
  (`http_listen_cache_is_post_only_and_refresh_rejects_cross_site`). No gaps
  found; no code change.
- [x] **A6. Backup archive drill e2e.** Added
  `cli_backup_script_real_archive_keeps_sidecar_pairs_and_drills` in
  `crates/rainbow-cli/tests/http.rs`: runs the scheduled script with the real
  binary in a temp home with 14 old archive/sidecar pairs plus one referenced
  asset; asserts `drill ok:`, 14 archives + 14 matching sidecars survive,
  the new archive is kept with `1-still.jpg` in its sidecar, and `rainbow
  drill <archive>` reports 1 asset. Gates green (186 unit + 39 e2e).
- [x] **A7. Jobs-table pruning verification.** Verified: the scheduler tick
  calls `prune_finished_jobs` every tick (`main.rs` scheduler tick), and
  `prune_finished_jobs_bounds_the_table_and_keeps_recent_and_open` covers old
  done + old failed with NULL done_at deleted, recent done and queued/leased
  kept. Failed jobs now get real `done_at` (A3). No code change needed beyond
  A3; live scheduler logs show `jobs_pruned=0` because no finished job is
  older than a week yet.
- [x] **A8. Figure quality sweep on stored text.** Swept 10 live story pages
  (34 figure rows) and found function-word units (`2025 their`, `19% while`,
  `49% both`, `41% said`, `2020 bid`, `2026 list`). Added those to the weak
  unit list and regression test
  `sweeping_stored_figure_sentences_filters_common_junk_units`; live sample
  dropped 34 -> 31 figure rows with none of the junk units. Remaining odd
  shapes (e.g. `2028 ''`, `2 diabetes`) still show the full sentence and are
  harmless; not overfit. Deployed release; gates green (187 unit + 39 e2e).

## Phase B: product and UX (medium)

- [x] **B1. Sheet gestures.** Done `ac8bebc`: `attachSheetGestures` in
  `ui.js` handles swipe down at scroll top (with finger-follow transform up to
  160px, reduced-motion respected) to close, tap on the #sheet gutter outside
  `.reader` to close, and horizontal swipe to previous/next feed card using
  `history.replaceState` so history does not stack. Also fixed a real bug:
  Escape returned early when the sheet was open (dead branch) and now closes
  the sheet before modal shortcut blocking. Unit JS/CSS assertions
  (`u01_sheet_gestures_and_escape_are_wired`) plus a live headless-Chrome CDP
  check in a temp home verified Escape, outside tap, swipe-down, swipe
  next/previous and close back to `/feed`. Deployed release and restarted
  rainbow; live ui.js carries gestures. Gates green (188 unit + 39 e2e).
- [x] **B2. Accessibility and alt text.** Done `fe42499`: `assets` gained an
  `alt` column (SCHEMA updated, idempotent `add_asset_columns` migration on
  old DBs with test), `rainbow media import <story_id> <url> [credit] [alt]`
  stores optional alt (300-char cap), `assets_html` renders it on `<img>` and
  uses `aria-label` for video, omitted alt renders decorative `alt=""` instead
  of generic "Story image"; unit + x02 e2e updated. `contrast_check.py`
  passes all four themes; headless-Chrome check in a temp home verified no
  horizontal overflow and all buttons/inputs/selects/nav links >=44px at
  200%-zoom desktop width and 390px mobile on /feed, /story/1, /settings,
  /sources; Tab order starts brand, Feed, Topics, Saved, Sources, Search.
  Deployed release; live DB has `assets.alt`. Gates green (189 unit + 39
  e2e).
- [x] **B3. Browser e2e script for the reading flow.** Added
  `scripts/reading_flow_check.py` (Python + websockets + headless Chrome
  CDP; skips cleanly if either is absent, uses a temp home with 55 unique
  seeded stories, never touches live data). Verified output: `cards 20 -> 40
  after scroll, seen=20, dups=0, reload old_head_seen=yes, new_head_unseen=yes`
  and five screenshots in `/tmp/opencode/reading-flow/` (desktop-light,
  desktop-light-reloaded, desktop-dark, mobile-dark, mobile-light). Usage:
  `python3 scripts/reading_flow_check.py` (optional `RAINBOW_BIN`,
  `RAINBOW_CHECK_OUT`). Gates green (189 unit + 39 e2e).
- [x] **B4. Search, saved, and caught-up UX pass.** Done `bfc88ef`: found two
  real bugs. (1) `/search?q=<nonsense>` on a store with embeddings returned
  20 junk stories because hashed embeddings shared a random bucket; embedding
  fallback hits now require the story to contain a query term, so a no-match
  query returns `0 result(s)` (`http_search_zero_state_survives_embedding_fallback_collisions`;
  live verified 0 for nonsense, 11 for "quantum"). (2) `/saved` used
  `load_stories()` which drops significance-0 filler, hiding saved stories
  and undercounting; now loads by saved ids in saved order
  (`http_saved_page_keeps_low_significance_stories`, includes unsave/empty
  state). Caught-up reset button and reading reset e2e already covered.
  Deployed release; gates green (189 unit + 41 e2e).
- [x] **B5. Source pages and health UX.** Reviewed `/sources` (there is no
  `/source/<id>` route; source rows show topic, health + relative check time,
  toggle/delete, OPML export/import). Fixed the add-source form swallowing
  server refusals (it only toasted "Could not add source" even when the API
  said "private IP blocked") and OPML import ignoring the added count: both
  now parse the JSON response and show the real error / "Imported N source(s)"
  / "No new sources found in that file", clearing the file input. Tests:
  `b5_source_forms_surface_server_errors_and_import_counts` plus stronger
  `http_sources_add_guard_rejects_private_and_empty` (asserts body names the
  private-IP guard; /sources renders add form, OPML controls, health spans).
  Deployed release; live ui.js serves the new code. Gates green (190 unit +
  41 e2e).
- [x] **B6. Mobile reading audit.** Done `4b6cf95`: headless-Chrome audit at
  390 px against a temp backup of the live store found no horizontal
  overflow, clipped text, or sub-43px controls on `/feed`, `/story/598`
  (gist + comparison + correction + figures) or the story sheet — but the
  reading of the listen-panel screenshot showed wrapped sentence buttons
  overlapping each other because flex items could shrink. `.listen-seg` now
  has `flex:0 0 auto; align-items:flex-start; white-space:normal;
  overflow-wrap:anywhere; height:auto`, so wrapped sentences stack cleanly
  and scroll inside the panel. CSS assertion added; post-fix screenshot in
  `/tmp/opencode/b6-listen-before.png` shows clean stacked sentences.
  Deployed release; gates green (190 unit + 41 e2e).
- [x] **B7. Sentence-level citation prototype (design + plan only).** Wrote
  `docs/proposals-sentence-citations-2026-12-30.md`: additive
  `sentence_citations TEXT DEFAULT '[]'` columns on summaries/comparisons,
  parallel `{sentence, citation_ids}` JSON, conservative write-path mapping
  (extractive exact; model only with quote/number/term overlap else `[]`),
  server-side rendering for page + sheet with old-row aggregate fallback,
  migration/test plan, rollout steps and open interaction questions. Not
  implemented (docs only, awaiting review).
- [x] **B8. Reader JS resilience.** Fixed three real gaps in `ui.js`:
  (1) infinite scroll stopped permanently after a failed page fetch and could
  append duplicates on a replayed page — it now guards by story id, retries
  twice with 1.5s/3s backoff, then shows a keyboard-focusable "Retry loading
  more" button and clears it on success; (2) failed `/api/seen` POSTs were
  never retried — failed cards now reset their sent flag and are re-observed
  after 2s, up to 2 tries, without breaking reading; (3) `speechSynthesis`
  utterance errors left the listen panel stuck — `onerror` now stops the
  panel. Existing sheet fetch fallback to `/story/<id>` verified. Unit test
  `b8_reader_resilience_handles_scroll_seen_and_speech_failures`; headless
  Chrome test with page 2 blocked then unblocked recovered 20 -> 40 cards
  with 0 duplicates. Deployed release; gates green (191 unit + 41 e2e).

## Phase C: engineering, performance, code health (medium)

- [x] **C1. Extract visit/read/seen composition.** Moved `read_map`,
  `mark_read`, `is_read`, `changed_since_read`, `seen_map`, `is_seen`,
  `mark_seen`, `unseen_stories`, `unseen_ids`, `active_visit`,
  `visit_page_ids`, `start_visit`, `ensure_visit`, `anchor_page`,
  `visit_head_ids` into `crates/rainbow-cli/src/visit.rs` (public within the
  crate, imported explicitly; no behavior change). `main.rs` 14889 -> 14760
  lines (-129); `visit.rs` 143 lines. All existing S06/T03/I06/anchor tests
  pass unchanged; full gates green (191 unit + 41 e2e).
- [x] **C2. 5,000-story performance benchmark.** Added `rainbow bench [n]`
  (read-only timings of `load_stories_learned_lite`, `unseen_stories`+dedupe,
  active-visit page-2 load) and `scripts/perf_scale_check.sh` (temp-home
  5,012-story fixture with 10% same-event pairs, HTTP first clean /feed,
  steady page 1, page 2, story, API story). Baseline at 5,012 stories:
  `load_stories_learned_lite 16.3 ms`, `unseen_stories+dedupe 24.0 ms`,
  `visit page-2 load 0.32 ms`, `first clean /feed 100.0 ms`, `/feed 29.8 ms`,
  `/feed?page=2 1.3 ms`, `/story/1 43.5 ms`. No regression; no cache added.
  Gates green (191 unit + 41 e2e).
- [x] **C3. Query-plan and index audit.** `EXPLAIN QUERY PLAN` on feed,
  story, FTS, jobs, assets, saved and retention queries showed full scans for
  assets (story render), saved ordering and job-active checks. Synthetic
  benchmark (5k stories / 2 assets each / 20k jobs / 200 saved, median of
  100): assets story lookup 0.253 ms -> 0.005 ms, job-active check 2.651 ms
  -> 0.003 ms, saved list 0.064 ms -> 0.048 ms. Added
  `idx_assets_story(story_id,licensed)`, `idx_jobs_kind_payload(kind,payload,status)`
  and `idx_saved_at(saved_at DESC)` in `ensure_indexes`; test creates/migrates
  an old DB, drops them, re-migrates twice and asserts plans use the new
  index. Live DB verified all three indexes after deploy. Gates green (192
  unit + 41 e2e).
- [x] **C4. Worker lease/retry contract cleanup.** Audited the contract and
  documented it in handoff: atomic `UPDATE ... RETURNING` claim, fixed 60 s
  lease (owner string = worker role), `MAX_JOB_ATTEMPTS=3` with immediate
  requeue then `failed` + `done_at=now` (A3), owner-checked `commit_job`,
  `commit_with_result` and `fail_job`; a stale owner can neither commit nor
  requeue/fail a reclaimed job. Added
  `c4_stale_owner_cannot_fail_or_commit_a_reclaimed_job` covering reclaim,
  stale fail rejection, attempt exhaustion and failed `done_at`; existing
  `w05_*` tests cover atomic claim, stale lease, retry exhaustion and
  done_at. No prompt/ranking semantics changed; no decision entry needed.
  Gates green (193 unit + 41 e2e).
- [x] **C5. Config and example truth pass.** Fixed stale example/template
  values and docs: `ingest.head_refresh_secs` 600 -> 0 (matching the code
  default), explained 0 vs positive; documented the six model tasks including
  the missing `figures.strategy`/`[model.figures]` in the init template;
  documented the 500/day local Qwen4 budget vs code default 10; recorded that
  seen ranking, gists, comparisons and clustering need no extra keys and are
  bounded by `retention.story_days` and `ingest.head_refresh_secs`. Updated
  config crate comments. Test `config_example_uses_only_known_keys` now
  checks example/template parse cleanly, reload default 0 matches
  `scheduler_config`, retention 30, all six strategies, 500 budget mention,
  and figures key in the template. Gates green (194 unit + 41 e2e).
- [x] **C6. Error-path sweep in non-test code.** Scanned all non-test
  production code: no `.unwrap()`/`.expect()`/`panic!` in request, ingest,
  job, storage or render paths. Found one real panic in
  `rainbow-core::parse_date`: a malformed date starting with a month and fewer
  than 3 tokens (`May`, `Dec 2026`, `Mar,`) indexed `tokens[1]`/`tokens[2]`
  and would crash the ingest thread; now returns `None`, with regression test
  `parse_date_short_month_inputs_return_none_without_panicking`. Justified
  invariant `rainbow-llm` retry `unreachable!` now carries an explanatory
  message. Gates green (195 unit + 41 e2e); Phase C complete.

## Phase D: analysis, evaluations, read-only research

- [x] **D1. Clustering audit with the 500/day budget.** Wrote
  `docs/analysis-clustering-2026-12-30.md`: 40 cached verdicts (20 SAME /
  20 diff), all SAME URLs stored, model called only from the job worker;
  top-250 loose-floor pairs = 245 total, 37 judged, 208 unjudged; 20/20
  sampled unjudged pairs were same-event (Cuba strikes, Russia-Ukraine
  ceasefire/POW exchange). Recommendation: evaluate raising the 10/tick
  cluster enqueue cap under the 500/day budget (needs eval + decision before
  wiring). Representative stories 598/405/505/259/1842/1598 show gist +
  comparison above prose; 608/714 are still in the scheduler backlog. No
  safe plumbing bug; no threshold change.
- [x] **D2. Model output quality spot-check.** Wrote
  `docs/analysis-synthesis-quality-2026-12-30.md`: 20/20 sampled model gists
  grounded (numbers/quotes in stored text, citations valid, labels honest);
  20/20 model comparisons had valid citations; found two issues: stale
  cluster-member evidence after a member revision (comparison 598 citing 505
  rev1 article text no longer stored) and abbreviation splitting (`Jan. 24`
  becomes dangling `(Jan.` in comparison 812). Follow-ups added as F10/F11
  below; no prompt change.
- [x] **D3. Source expansion research for thin topics.** Probed 18 candidate
  feeds and ran a temp-home ingest of 9 promising ones; added 6 verified feeds
  to STARTER_OPML (45 -> 51) and the live roster (58 -> 64): BBC Health
  (49 stories, 10 sig>0), KFF Health News (10/5), Math with Bad Drawings
  (10/3), Guardian Science (26/8), The Marginalian (20/12), Literary Hub
  (10/8). Rejected with evidence: Nature Medicine (8 stories, 0 sig>0),
  CDC Newsroom (26/2), Science News (20/2); HTML/403/404/redirect probes
  (Guardian Health/Books, MAA, plus.maths, AMS, MedicalXpress, LiveScience,
  EurekAlert, Public Domain Review) and MathOverflow etc. remain listed in
  improvements.md. Tests updated (`opml_roundtrip`, 51 sources). Gates green
  (195 unit + 41 e2e).
- [x] **D4. Owner decision briefs.** Wrote
  `docs/owner-decisions-2026-12-30.md` with decision, options, cost,
  recommendation and blocked work for significance scorer direction, LAN
  mutation auth (T06, including the 0.0.0.0 phone tradeoff), TTS (E03),
  EarthSky digest splitting, and the optional Secure cookie behind the TLS
  proxy. Linked from handoff; no implementation without owner choice.

## Phase E: operations, docs, release health

- [x] **E1. README and demo refresh.** Done: README counts 45 -> 51
  verified feeds, feed description now states frozen visits, fresh-head
  reload, read-memory skipping and seen ranking; checked no personal data.
  Screenshot refresh remains optional visual work in F12.
- [x] **E2. Release receipt and smoke refresh.** Ran `scripts/smoke_clean.sh`
  (ok: init x2, sources, doctor, serve 200, backup/restore) and
  `python3 scripts/release_receipt.py` (fmt, clippy, tests, build-registry,
  clean-smoke, release-package all ok; `docs/build/release-receipt.{md,json}`
  refreshed). Note: `rainbow doctor | grep -q` can show a broken-pipe panic
  line from println when the pipe closes early (smoke still passes); queued
  as H7.
- [x] **E3. Live health and observability review.** Checked live
  `rainbow health` (2,084 stories, 63/63 healthy sources, 0 queued/0 leased
  jobs, 83 GB free, 1 warning: 25 failed jobs in last 24h) and `doctor`
  (schema v6, scheduler on, interval 600, refresh 0, 5 model tasks). The 25
  failures are the 20 historical cluster failures + 4 thin comparison
  abstentions + 1 summary failure, all already triaged; they stay in the
  24h count until pruned. Budget/source/disk checks are stable. Follow-up
  H8: health warning should break failures down by kind and mark historical
  failed payloads. No logic bug found.

## Phase F: owner story-page direction (2026-12-30)

Owner feedback: the story page felt like an aggregator with the original
content. Remove the redundant correction explanation card and the obvious
"publisher description only" notice; make the timeline consistent and maybe
model-written when the story is an event (not for opinion/roundup pieces);
rethink "Passages it rests on" (confusing; maybe direct quotes instead or
nothing); and make the reading page feel like Rainbow's own cleaned, efficient
brief with useful background, related stories, or other ideas. Keep the
grounding rules and never invent facts. Prompt/ranking changes still need an
evaluation result plus a `docs/decisions.md` entry.

- [x] **F1. Remove redundant story-page notices.** Done in this session:
  the `<p class="correction">` explanation card is removed (the byline's
  minimal `Corrected` badge stays, along with the changed-since-read hint and
  the collapsed "Previous version(s) preserved" details); the "Publisher
  description only..." desc-note is removed from the story page, the story
  sheet (`ui.js`) and the API/page markup; `.desc-note` CSS removed.
  Tests updated (`http_corrected_story_shows_notice_and_preserved_prior_version`,
  `e01_correction_notice_warns_and_lists_prior_revisions`); full gates green.
- [x] **F2. Model-written timeline when an event has one (eval + decision
  first).** Today's timeline is dated-sentence extraction, so it appears on
  some stories and not others and reads oddly on essays. Prototype: when the
  summary job runs, the model may return 2–5 short timeline entries (date +
  factual line) OR explicit `NONE` when the piece is not an event (opinions,
  book lists, essays). Every date/number/name in a model entry must pass a
  verbatim grounding check against the stored text; if `NONE` or the model is
  unavailable, fall back to extractive timeline only when >=2 distinct dated
  sentences exist. Steps: (1) write `docs/eval-timeline-2026-12-30.md` with
  ~10 representative live stories (event, opinion/roundup, science, sports)
  and compare extractive vs proposed output; (2) add a `docs/decisions.md`
  entry; (3) bump the versioned summary prompt (e.g. `summary@2`), store the
  timeline pinned to the story revision (new column or table, idempotent
  migration), render it in the gist panel above prose; (4) unit + e2e tests
  including a corrected revision and an essay that gets no timeline. Never
  call the model on the read path. Acceptance: eval + decision + tests.
- [x] **F3. Rethink "Passages it rests on" (direct quotes or quiet
  verification).** The owner finds the aggregate citations list confusing and
  often just opens the original. Prototype options on 10 live stories:
  (A) remove the aggregate `<details>` from gist and comparison and show
  "Direct quotes from the original" (0–3 short verbatim quote sentences with
  attribution, hidden when none), keeping citations internally for audit;
  (B) keep only a single quiet line "Checked against the original text" with
  the detailed list behind a less prominent disclosure; or (C) hybrid: direct
  quotes when the gist/comparison contains a quoted span, otherwise quiet
  line. Pick with light/dark screenshots, keep exact-offset validation and
  escaping, add tests for empty/escaped/old rows, and note the choice in
  `docs/decisions.md`. No prompt change needed for option A/B. Acceptance:
  proposal + implementation with tests.
- [x] **F4. Story brief structure proposal (our own readable product, not the
  original repackaged).** Write `docs/proposals-story-brief-2026-12-30.md`
  for a cleaner story page: headline/deck; "The short version" (3 concise
  points or a tight gist); "What happened" (cleaned summary of the stored
  text, not a wall of publisher prose); conditional sections only when they
  add value: "Why it matters / Background", "Key numbers", "Quotes",
  "Timeline", "How coverage differs", "Other sources", "Earlier coverage",
  "What's still unknown". Include what to remove or tuck into a footer
  (feedback, Why this story, Ask, Go deeper) and how each section stays
  grounded. Explore ideas like one-line TL;DR, reading time, "what changed
  since you last read", questions the story leaves open, and links to earlier
  stories in the feed. Do not implement until the proposal is reviewed; keep
  it concrete enough for small agents to split into follow-up tasks.
- [x] **F5. Earlier coverage / background from the stored feed (deterministic,
  low risk).** Beyond "Other sources" (same-event duplicates), suggest up to 3
  older stored stories that give background: same topic, significance > 0,
  published before the story, different source, not a duplicate/related
  version, ranked by meaningful title/entity keyword overlap (and optionally
  embedding similarity). Render as a compact "Background from your feed"
  section when >=2 exist, with title/source/time; no model call, no ranking
  change. Add unit tests (no unrelated filler, no duplicates, empty when none)
  and e2e on `/story/<id>` + `/api/story`. Acceptance: tests + temp-home check.
- [x] **F6. Verbatim direct-quote extraction.** Add a small deterministic
  helper that finds up to 3 strong quotes already present verbatim in the
  stored text (quoted spans 40–220 chars, skip boilerplate/HTML residue/URLs,
  skip duplicates and text already in the gist). Render as a compact "Quotes"
  block with attribution or fold into the brief; escape everything and keep
  start/end offsets so every quote is verifiable. Unit tests for curly/straight
  quotes, truncation boundaries, escaping, no-quote stories; e2e with a seeded
  story. Coordinates with F3 (quotes may replace aggregate passages).
  Acceptance: tests green, no invented text.
- [x] **F7. Extractive timeline quality (interim until F2).** Done
  `cc220f2`: the timeline shows only when at least two distinct dated
  sentences exist (`main.rs` timeline_html rule); full dated sentences kept,
  capped, deduped; tests updated and live sample checked (Best Books piece
  has no timeline). No ranking change. If F2 lands first, this becomes the
  fallback rule. Acceptance met: unit + live sample check.
- [x] **F8. Declutter the story page footer.** Move the feedback row, "Why
  this story?", Ask and Go deeper into a compact footer or collapsible panels
  so the top of the story reads as our brief rather than a dashboard. Keep
  controls keyboard-accessible and working without JS where possible; keep
  page order tests and add an order assertion (gist/brief -> timeline/figures
  -> prose -> other sources/background -> actions -> footer). Add light/dark
  screenshots for desktop and 390px mobile. Acceptance: tests + screenshots.
- [ ] **F9. Structured "our brief" model evaluation (after F4).** Evaluate a
  structured brief prompt (e.g. What happened / Why it matters / Background /
  Key numbers / What's unknown / What to watch) on ~12 representative stories
  with the local Qwen4 model, comparing faithfulness and usefulness against
  the current gist. Save `docs/eval-brief-2026-12-30.md`; only promote via a
  `docs/decisions.md` entry and versioned prompt. Keep every numeric/quote
  guard; fall back to the current gist when the brief is insufficient.
  Acceptance: evaluation + decision (implementation only if approved).
- [x] **F10. Comparison evidence pinning when a cluster member revises.**
  From D2: comparison 598 (story revision 1) cites story 505 revision 1
  fetched article text that was later overwritten by 505 rev2's article
  fetch; the excerpt can no longer be re-verified from the store. Decide
  (decision entry): snapshot cited evidence text with the citation row, or
  hide/re-queue a comparison when any cited member's current revision moves.
  Add tests with a cluster member revision bump and corrected story; keep
  the grounding guard. Acceptance: decision + tests.
- [x] **F11. Abbreviation-safe sentence splitting in the model guard.** From
  D2: `split_sentences` splits `Jan. 24` into `Jan.` and a short remainder
  that the guard drops, leaving a dangling `(Jan.` line in comparison 812.
  Fix only sentence-boundary detection (protect month abbreviations, initials
  like `U.S.`/`J.`, decimal points, URLs) without weakening
  `sentence_grounded`; add unit cases (`Jan. 24`, `U.S. officials`,
  `$1.2 million`, `Dr. Smith`, `e.g.`) and a regression case for the dangling
  line. Re-check model gists/comparisons after the change. Acceptance: tests
  green, guard unchanged.
- [x] **F12. Story-page regression + screenshot pack.** Add a browser/e2e check
  that a corrected story shows the minimal badge + prior versions disclosure
  and no correction explanation card; a description-only story shows no
  "publisher description only" notice; a story with a model timeline/quote/
  background section renders in the intended order; save light/dark desktop +
  390px mobile screenshots. Update `docs/ui.md` and README if page structure
  changes. Acceptance: script + screenshots + docs updated.
- [x] **F13. Story-page idea backlog (explore, then split into tasks).**
  Investigate with small prototypes or notes: a one-line TL;DR above the
  title; "what changed since you last read"; "what we still don't know"
  (questions left open); "read next" from the feed; reading time; source tone
  labels (report/analysis/opinion) without pretending certainty; entity/
  topic chips linking to topic pages; a compact "key numbers" strip built
  from verified figure sentences; keeping the original link as a secondary
  action. For each, note value, risk, grounding rules and an eval or test
  plan; promote the best 2–3 into concrete tasks.
- [x] **F14. "What changed since you last read".** When `reads` holds an
  older revision than the story and `story_revisions` has the prior body,
  show a compact "What changed" section above the prose: deterministic
  sentence-level diff (added/removed sentences, each verbatim from stored
  text), capped, linking to the preserved-versions disclosure. No model.
  Hidden when unread, unrevised or prior body missing. Acceptance: unit
  (diff boundaries, hide cases) + e2e (revised-after-read shows, unrevised
  hides). See docs/story-page-backlog-2026-12-31.md.
- [x] **F15. "Read next" from the frozen visit.** On the story page, if the
  story is in the current `feed_visit`, link the next id in that frozen
  order that is not read at its current revision; one link, nothing
  recomposed (S06 rule), hidden when the visit is gone or the story is
  absent. Acceptance: unit (next-in-order, skip-read, absent hides) + e2e
  (seeded visit; page order unchanged by the read).
- [x] **F16. Reading time in the byline.** Deterministic estimate (~200
  wpm, whole minutes) from the displayed body's word count; hidden under
  ~40 words. Acceptance: unit (rounding, floor) + both-theme screenshot
  check of the byline.

## Phase R: standing review passes (run regularly, do not skip)

Reviews are tasks too. Run at least one review pass after every major feature
and at the start of each work session when the queue is quiet; each pass must
leave a dated note under `docs/reviews/` (create the folder), update
`docs/build/handoff.md`, and add three to five concrete follow-up tasks here
(with file pointers and acceptance checks). A review with findings is not
done until the findings are recorded and split into tasks or fixed with
tests. If a pass finds no issues, record what was checked and why it is
clean. Never use a review to weaken a guard or change ranking/prompts without
the eval + `docs/decisions.md` entry.

- [x] **R1. Whole-system review.** Trace one story end to end: source fetch
  -> parse/cleanup -> store/revision -> clustering -> job enqueue/worker ->
  gist/comparison/timeline/figures -> feed/visit/seen/read memory -> story
  page/sheet/API -> saved/search/topics/sources/settings -> retention/prune/
  backup/drill. Run `rainbow health`, `rainbow doctor`, `scripts/perf_check.sh`
  and inspect live job/source/story counts read-only. Find the weakest link
  (broken flow, stale state, missing error path, misleading UI, silent
  failure, stale docs) and create concrete tasks for each. Write
  `docs/reviews/system-review-YYYY-MM-DD.md` with a simple diagram, pass/fail
  per stage, and top five risks. Acceptance: review doc + follow-up tasks.
  Done 2026-12-31: `docs/reviews/system-review-2026-12-31.md` (read-only
  live trace of one story end to end; health/doctor/perf_check run; stage
  verdicts; top five risks). Weakest link: ingest churn — HN duplicate
  submissions of one URL flip title/body (story 1741: 25 revisions between
  459-char article text and "Comments"), 131 stories carry body "Comments",
  Lemmy vote-count boilerplate churns 45 stories (readable_body cleans at
  render only). Second: G13 accept-loop regression took /feed from 1.2 ms
  (T37) to 21 ms median, breaching the 10 ms budget. Follow-ups created:
  F17 ingest hygiene, F18 accept-loop latency (improvements.md Open). No
  guard weakened, no ranking/prompt/threshold changed.
- [x] **R2. Security review.** Done 2026-12-30 (second pass):
  `docs/reviews/security-review-2026-12-30-pass2.md`. Fresh-eyes review of
  the day's diffs (badge escaping, G1 static SQL, J1 text filters, J2 host
  parsing fail-open analysis, J3 escaped markup): no new attack surface, no
  new findings. Regression sweep green: redaction/pairing/cross-site/
  POST-only/private-IP/URL-guard tests, FTS query handling re-checked
  (keywords strip punctuation, parameterized MATCH), live CSP/referrer/
  permissions/nosniff headers and the 403 Host gate verified, smoke_clean ok.
  Known open issue re-observed: H7 broken-pipe panic in `doctor | grep -q`
  (cosmetic, exit codes correct). No code changes needed.
- [ ] **R3. UI/UX review.** Open every page (`/feed`, `/feed?page=2`,
  `/story/<id>`, `/topics`, `/topic/<t>`, `/saved`, `/search`, `/sources`,
  `/preferences`, `/settings`, `/what-changed`, `/pair`, `/design`) in a temp
  home at desktop and 390px mobile, light and dark, plus 200% zoom and
  keyboard-only tab order. Check reading flow, visual hierarchy, redundant
  notices, empty/error/loading states, focus restore, escape/back gestures,
  tap targets >=44px, contrast (`python3 scripts/contrast_check.py`), and
  `scripts/reading_flow_check.py`. Follow `docs/ui.md` philosophy: calm,
  efficient, no gimmicks, no aggregator wall. Record before/after screenshots
  in `/tmp/opencode/ui-review-.../`; write `docs/reviews/ui-review-YYYY-MM-DD.md`
  and open tasks for taste-sensitive items instead of unilateral restyling.
  Acceptance: doc + screenshots + tasks/fixes.
- [ ] **R4. Code quality review.** Run fmt/clippy/test, then read main.rs and
  crates for: `.unwrap`/`.expect`/`panic!` in production, oversized functions
  (`#[allow(clippy::too_many_lines)]`), duplicated logic, dead code, unclear
  names, stringly-typed seams, missing error context, and tests that assert
  old accidents. Look for a simplification that removes code rather than adds
  it (e.g. more seams out of `main.rs`, a helper with tests, clearer config).
  Prefer small refactors with behavior tests, record before/after line counts,
  and keep single-binary routes unchanged. Write
  `docs/reviews/code-quality-review-YYYY-MM-DD.md` with the top five
  simplifications/risks and create tasks. Acceptance: doc + any safe refactor
  with full gates.
- [ ] **R5. Story-page product review (owner direction).** After any F-phase
  story-page change, review 10 representative live stories (event,
  multi-source, opinion/essay, science, sports, corrected, thin, photo/media,
  non-English, long) at desktop + mobile, light + dark. Judge against the
  owner's goal: less aggregator, more Rainbow's own cleaned efficient brief
  with useful background/quotes/timeline; no redundant notices; timeline only
  when it helps; grounding honest. Check for stale gists/comparisons, broken
  or noisy figures, bad timelines, confusing citation UI, empty sections.
  Write `docs/reviews/story-page-review-YYYY-MM-DD.md` with screenshots and
  ranked follow-up tasks. Acceptance: doc + tasks/fixes.
- [ ] **R6. Operations, performance and reliability review.** Inspect live or
  temp-home operations: scheduler ticks/logs, job queue/failed/stuck leases,
  daily model budget accounting, disk guard, backup/vacuum/drill script and
  14-pair retention, retention cascade and saved preservation, SQLite WAL
  integrity, index usage with `EXPLAIN QUERY PLAN`, and scale via
  `scripts/perf_scale_check.sh`. Try restart, low-disk refusal, corrupt input,
  and a killed worker (stale lease). Check no personal data leaks into
  logs/backups/repo. Write `docs/reviews/ops-review-YYYY-MM-DD.md` with
  numbers and tasks. Acceptance: doc + evidence.
- [ ] **R7. Test coverage review.** Map critical user flows to tests: ingest +
  conditional fetch, revision/correction, clustering merge, gist/comparison
  jobs, seen/read visit rotation, infinite scroll/seen browser check,
  search/saved, backup/restore/drill, pairing/auth headers, retention prune,
  UI keyboard/gestures. Find untested flows and add real HTTP e2e tests in
  `crates/rainbow-cli/tests/http.rs` (temp home, deterministic, offline) or
  browser checks. Flag flaky/skipped tests with reasons; never claim skipped
  tests as passed. Write `docs/reviews/test-review-YYYY-MM-DD.md` with gaps
  and new tests. Acceptance: doc + passing tests/gates.
- [ ] **R8. Privacy and trust review.** Audit what is stored and leaves the
  machine: reads/seen/navigation, saved, feedback, preferences, search, diary,
  model prompts (what text is sent to local model), article fetch (what is
  downloaded), backups/export-data/OPML, logs, and the public repo. Verify
  export sanitization, retention cascade, reset controls, local-only model
  refusal, no credentials in output, no personal details in commits, and that
  docs are honest about limits. Write `docs/reviews/privacy-review-YYYY-MM-DD.md`
  and add concrete tasks/fixes with tests. Acceptance: doc + verification.
- [ ] **R9. Product/content quality review.** Sample 20 current live stories
  across topics and judge the reader experience: gist faithfulness/length,
  comparison precision (no false balance, no over-merge), timeline/figures
  noise, duplicate/wire-copy handling, title/body garbage, thin or stale
  items, source diversity. Record counts and examples in
  `docs/reviews/content-review-YYYY-MM-DD.md`. Propose safe plumbing fixes;
  any ranking/threshold/prompt change needs an evaluation + decision entry.
  Acceptance: doc + tasks/fixes.
- [ ] **R10. Release, docs and tooling review.** Check README/docs truth
  against code (schema v6, refresh 0, seen ranking, 500/day budget, example
  config, counts), `config/rainbow.example.toml` vs `DEFAULT_CONFIG_TEMPLATE`
  vs `validate`, release smoke/package/receipt scripts, and dependency/build
  warnings. Fix stale docs or broken tooling; do not invent evidence or
  re-open closed packets unless a gate actually fails. Write
  `docs/reviews/release-review-YYYY-MM-DD.md`. Acceptance: doc + fixes +
  fresh receipt/smoke output.
- [ ] **R11. Anything-else idea sweep (owner invitation).** Spend a short
  pass deliberately outside the checklist: ask what would make Rainbow feel
  distinctly ours, not just a clean RSS reader (e.g. background briefs,
  "what changed since last read", "what we still don't know", one-line TL;DR,
  source tone labels, entity/topic chips, reading time, quotes, "read next",
  follow-up questions, weekly worth-it view, offline phone behavior, keyboard
  shortcuts, source discovery, better onboarding). Pick the three highest
  value/lowest risk ideas, write one-paragraph proposals with grounding,
  privacy, performance and test notes in `docs/proposals-...`, add concrete
  tasks, and prototype only the smallest safe piece. Acceptance: proposals +
  tasks (or a small tested prototype).

## Phase G: findings from the full review (2026-12-30)

Source: `docs/reviews/full-review-2026-12-30.md`. Work top to bottom; G1-G5
come from the Atom-link bug that corrupted story identity (`e413aa5`), the
rest from the security, performance, product, code, ops and test passes.
Finish each with the usual gates, a regression test where code changed, and a
dated line in the progress log.

- [x] **G1. Bound `story_revisions` growth (decision first).** Done:
  decision entry "Bound `story_revisions` growth (G1)" in
  `docs/decisions.md`; `bound_story_revisions(conn, now, keep_full=5,
  orphan_days=30)` in `rainbow-store` (newest 5 full, older stubbed to
  title/revision/date, saved stories untouched, orphans older than 30 days
  dropped); daily scheduler gate `last_revision_bound` (runs even when
  retention is disabled) + `rainbow maintain revisions`; `rainbow health`
  gains `revisions=` and `rev_body_bytes=`. Tests:
  `g1_bound_revisions_keeps_newest_five_and_stubs_older`,
  `g1_bound_revisions_keeps_saved_stories_full`,
  `g1_bound_revisions_drops_orphans_older_than_thirty_days`,
  `g1_revision_bound_gate_runs_once_a_day`. Temp-home e2e: seeded 6+6
  revisions, a saved story and two orphans; first pass `stubbed=1
  orphan_dropped=1` with exactly the right rows stubbed/dropped, second pass
  idempotent, health shows the new line. Full gates green (198 unit + 41
  e2e).
- [x] **G2. Detect URL collapse inside one feed pass.** Done: `collapse_feed_items`
  (called in `cmd_ingest` before `insert_story`) keeps the first item per
  link, skips items without an http(s) link, and logs a per-feed warning with
  the duplicate/unkeyed counts. Test
  `g2_collapse_feed_items_keeps_one_story_per_link_and_skips_unkeyed`.
  Full gates green (193 unit + 41 e2e).
- [x] **G3. Corrected stories get fresh gists and comparisons.** Verified, no
  gap found. `summary_for` is keyed by `(story_id, revision)`, so a revision
  bump invalidates the pinned summary and `enqueue_head_summaries`/
  `enqueue_visible_summaries` requeue the story (blocked only by an active or
  same-day-failed job, the documented cooldown). New unit test
  `g3_revised_story_requeues_summary_and_never_shows_a_stale_gist` and e2e
  `http_corrected_story_requeues_and_rerenders_fresh_gist` (stale gist never
  renders, CLI enqueue + worker produce a fresh extractive gist grounded in
  the corrected text). Comparison pinning was already covered by
  `s03_comparison_job_runs_and_pins_revision`. Full gates green (200 unit +
  43 e2e).
- [x] **G4. RSS identity guard.** Done: test
  `g4_rss_item_without_link_never_takes_a_content_href` confirms an RSS item
  with an empty `<link>` gets no URL (never a content anchor) and is counted
  as unkeyed by G2; a normal item keeps its link. `guid isPermaLink` fallback
  is still optional future work if a real feed needs it.
- [x] **G5. Revision-churn health signal.** Done: `health_revision_churn_issues`
  in `rainbow health` warns when any story exceeds 10 revisions in 24h
  (snapshot time = `story_revisions.saved_at`, kept even when G1 stubs
  older bodies) and names the top 3 churners (`#id title xN`, title capped
  at 40 chars). Row/byte counts already shipped with G1. Test
  `g5_revision_churn_warning_names_top_churners` (churning/steady/old-churn
  stories; exactly-10 does not warn). Live output recorded: "8 stories
  revised >10 times in 24h; top churn: #1741 … x24; #1742 … x14; #1760 …
  x13" — the G1 churning story leads, exactly the signal this task wanted.
  Full gates green (202 unit + 44 e2e), deployed.
- [x] **G6. `related_versions` without full bodies.** Done. `related_versions_same`
  matches from `load_stories_lite` (no bodies); the token rule and cached
  model verdicts only need title tokens and URLs. The SAME set (`model_same_set`)
  and the related list are now computed **once per request** and shared by
  `related_html`, `comparison_html` and `why_clustered` (signatures take the
  precomputed `&[Story]`), removing the 3-4x full-body store reload per story
  page. `comparison_cluster` (worker path) resolves each member's stored body
  by id so `generate_comparison` grounding is unchanged. Timings
  (`scripts/perf_scale_check.sh`, 5k stories): `/story/1` 41.8 -> 13.6 ms,
  `/api/story/1` 41.2 -> 13.7 ms (3x). s03/s05/related unit tests and all 44
  e2e green; live feed/story/api 200, health unchanged. Full gates green
  (202 unit + 44 e2e), deployed.
- [x] **G7. Search maps ids without loading the whole store.** Done:
  `stories_for_ranked_ids` now selects only the ranked rows by primary key
  (`WHERE id IN (...)`, parameterized) and restores rank order by walking the
  ranked id list, instead of mapping every story (with bodies) into a HashMap.
  Significance-0 hits still survive (bounded by result size, not the pool);
  `u02_search_maps_ranked_ids_through_the_full_pool` green. Live timings:
  `/search?q=climate` 7.7 -> 1.4 ms, `?election` 7.6 -> 1.6 ms, `?the` 8.6 ->
  2.7 ms; 20 results for "climate", honest count line, 200. Full gates green
  (202 unit + 44 e2e), deployed.
- [x] **G8. Cache `config_entries()` by mtime.** Done: parsed config is
  cached in a `Mutex<Option<CachedConfig>>` keyed by (path, mtime, len); an
  unchanged file is served from the cache (no re-read/parse), any change is
  picked up on the next call. Pure `cached_config_load` helper is unit-tested
  with a counting loader: first call reads once, unchanged file is not
  re-read, changed file is re-read and the change is visible
  (`g8_config_cache_reuses_unchanged_file_and_picks_up_changes`). Config is
  only written at init, so no in-process write-then-read path can go stale.
  No behavior change: all 203 unit + 44 e2e green, live feed/story 200,
  health unchanged. Full gates green, deployed.
- [x] **G9. Request cap tests.** Done. One real gap found and fixed:
  `Transfer-Encoding: chunked` was silently ignored (only Content-Length is
  read), so it is now refused explicitly with 400 (also removes the
  Content-Length/Transfer-Encoding smuggling ambiguity). The other caps were
  already correct and are now covered: 1 MB+ body refused on the header before
  it is read (400), 9 KB header line refused (MAX_LINE_BYTES 8192), 101 headers
  refused (MAX_HEADERS 100), and a slow partial request is dropped by the 5 s
  read timeout without blocking a concurrent healthy request (verified B served
  < 2 s during A's stall, A dropped at ~5 s). Tests
  `g9_request_caps_refuse_oversize_body_chunked_and_big_headers` and
  `g9_slow_partial_request_times_out_without_blocking_others`. Live: chunked
  -> 400, feed -> 200. Full gates green (203 unit + 46 e2e), deployed.
- [x] **G10. Fail closed on missing randomness.** Done: the clock+pid
  fallback is gone. `random_session_token` returns `Option<String>` and is
  `None` when `/dev/urandom` is unavailable or unreadable; `issue_session`
  returns `Option`; the pairing route refuses with 503
  `{"error":"random source unavailable"}` instead of minting a guessable
  session cookie. The 16-byte read is split into `session_token_from<R: Read>`
  so the failure path is injectable. Test
  `g10_session_token_fails_closed_without_randomness` (empty source, error
  source, and a 16-byte source that yields a 32-char hex token; live path
  works). `t12_pair_issues_session_cookie_and_session_validates` updated.
  Full gates green (204 unit + 46 e2e), deployed; live feed + /pair 200.
- [x] **G11. `Cache-Control` for HTML.** Done: `respond_with_extra` now
  defaults to `Cache-Control: no-cache` unless the caller supplies its own,
  so every HTML/JSON/text response is uncacheable while asset routes keep
  their `immutable` / short `max-age`. `respond_redirect` also sends
  `no-cache` (a stale redirect would misroute a reload). Assertion added to
  `http_sealed_page_byte_identical_on_repeat`; `http_feed_whole_card_opens_
  and_assets_cached` still confirms assets keep immutable/max-age=300. Live:
  /feed and /story -> `no-cache`, /assets/ui.css -> `public, max-age=31536000,
  immutable`. Full gates green (204 unit + 46 e2e), deployed.
- [x] **G12. Validate and cap source input.** Done: new `validate_source_fields`
  (name required and <= 120 chars, topic <= 60, URL <= 2048, plus `check_url`
  public-IP guard) is shared by `add_source_row` and `install_opml`.
  `install_opml` now returns `OpmlImport { inserted, rejected, capped }`:
  every outline is validated, rejects are counted and returned with the
  reason, and one import is capped at 500 sources. The API response carries
  `added`/`rejected`/`capped`; the CLI prints a "skipped N source(s)" summary;
  the Sources-page toast shows rejects (first 3) and the cap. Tests:
  `g12_source_input_caps_and_opml_import_validation` (all caps, private URL
  refused, mixed good/bad OPML, 501-source flood capped at 500); `b5` import
  toast assertion updated. Live: /api/sources/import with a mixed OPML
  returned `{"added":1,"rejected":["priv: private IP blocked"]}` (test row
  removed after). Full gates green (205 unit + 46 e2e), deployed.
- [x] **G13. Graceful shutdown.** Done: SIGTERM/SIGINT are caught with
  `signal-hook` (flag registration, no unsafe — the workspace forbids it).
  The accept loop is non-blocking and ends on the stop flag; in-flight
  requests then drain with a bounded 5 s wait; finally `requeue_leases`
  returns every lease whose owner ends with this process's `:<pid>` to the
  queue (jobs that used their attempts are marked failed instead, so a job
  killed on every deploy eventually stops coming back). Scheduler and job
  worker now claim with pid-suffixed owners (`scheduler:<pid>`,
  `job-worker:<pid>`), so a shutdown never touches another process's leases.
  Tests: unit `g13_requeue_leases_returns_own_and_fails_exhausted` (own
  requeued, exhausted failed, CLI/other-pid untouched, second pass no-op)
  and e2e `g13_sigterm_requeues_own_leases_and_exits_cleanly` (real SIGTERM
  via kill, server exits < 8 s, unexpired own lease back to `queued` with
  owner cleared). README documents the signal behavior. Live: restart logs
  "shutdown: drained and exited", 0 leased jobs after, no stuck-lease
  warnings, feed 200. Full gates green (206 unit + 47 e2e), deployed.
- [x] **G14. Search "more results".** Done: `/search` now ranks the whole
  match set (`SEARCH_RANK_CAP` 200, safety valve) and serves it 20 ids per
  page (`page` query param, 1-based, saturating math so a huge value can't
  overflow; garbage/zero fall back to page 1). Only one page of rows is
  loaded per request (`stories_for_ranked_ids` on the page slice). The count
  line is honest: total matches plus "page X of Y" when there is more than
  one page, and "200+" when the cap is hit. Next/Previous buttons appear
  only when they go somewhere; beyond-the-last-page renders an honest empty
  page with Previous only. E2e `g14_search_paginates_with_honest_counts_and_pager`
  (45 inserted stories: page sizes 20/20/5, no overlap and full coverage,
  pager placement, garbage page values, zero-match page). Live: "climate"
  shows "29 result(s), page 1 of 2" with a Next link; no-match shows
  "0 result(s)". Full gates green (206 unit + 48 e2e), deployed.
- [x] **G15. Day markers in the feed.** Done: small `day-marker` dividers
  ("Today", "Yesterday", else "Monday, Dec 28", year added when it differs)
  sit above the first card of each day group in the feed, reading layout
  included (both layouts share the markup). `render_feed_cards` folds in the
  old `render_cards`; dividers derive from `published` only, anchored to the
  frozen visit day (`feed_visit.created`) so sealed pages stay byte-identical,
  and a page that starts mid-day compares against the previous page's last
  card day (no repeated divider on infinite scroll). Stories without a
  published date carry no day and break no chain. Day boundaries follow the
  host's local day (`date +%z`, cached, UTC fallback) because a UTC boundary
  labelled the owner's evening "Yesterday" (docs/decisions.md). Tests: unit
  `g15_day_labels_and_weekdays` (2026-12-30 = Wed, Dec 28 = Mon anchors),
  `g15_local_offset_parsing`, `g15_feed_day_dividers_track_day_changes_and_page_boundaries`;
  e2e `g15_feed_has_day_markers_and_seals_identically` and
  `g15_day_markers_stay_consistent_across_pages` (25 inserted stories over
  two local days: page 1 one "Today" divider, page 2 opens "Yesterday" above
  its first card, both pages byte-identical). Screenshots light/dark ×
  desktop/mobile in /tmp/opencode/g15-shots, dark verified #14120f and light
  #f7f4ee by pixel sample. Live: "Today / Yesterday / Monday, Dec 28 /
  Sunday, Dec 27 / Thursday, Dec 24". Full gates green (209 unit + 50 e2e),
  deployed.
- [x] **G16. "Since you were last here" (spec item).** Done: page-1 digest
  for a returning reader. `feed_visit.since` stores the previous visit's
  `created` (carried over by `start_visit`; 0 on a first visit so the digest
  is hidden until the reader has actually been away). The digest is the top
  10 stories published in `(since, visit.created]` that are neither read nor
  seen, ranked `significance DESC, published DESC, id DESC`; bounding by the
  frozen `visit.created` keeps the page sealed (mid-visit arrivals join the
  next digest). Read+seen exclusion makes the "Mark all as seen" button (the
  existing `/api/seen`) clear it consistently. No time-gap gate: it only
  appears when there is genuinely something new. Compact labelled list, not
  full cards, so feed seen-on-scroll does not auto-clear it. Tests: unit
  `g16_visit_since_anchored_to_previous_visit`,
  `g16_catchup_digest_window_rank_and_exclusions`,
  `g16_render_catchup_markup_and_empty`; e2e
  `g16_catchup_digest_shows_since_last_visit_and_marks_seen` (first visit has
  no digest; backdated visit + inserted stories show it; byte-identical
  repeat; mark-all-seen clears it). Four light/dark x desktop/mobile shots in
  /tmp/opencode/g16-shots, both modes verified by eye. decisions.md entry.
  Live: migrated (`since` column), feed 200, digest correctly empty until a
  story arrives. Full gates green (212 unit + 51 e2e), deployed.
- [x] **G17. Reading position restore.** Done with the client-side option
  (the task's second form): first-visible story id saved to `sessionStorage`
  (throttled scroll, feed pages only, numeric guard before selector use) and
  on load the feed scrolls back to it, appending pages through the exposed
  infinite-scroll loader when the story sits beyond page 1 (capped at six
  appends; absent story leaves the feed honestly at the top). Chose
  sessionStorage over `?anchor=` because `anchor` already means sealed-page
  pagination and a URL would leak scroll state; decisions.md entry.
  `scripts/reading_flow_check.py` extended (clears the saved position before
  the fresh-head reload check so the two are isolated; new block scrolls to a
  deep story, reloads, asserts the same story is visible) and wired as the G17
  case of `scripts/check_packet.sh`. Screenshot desktop-position-restored
  shows the feed mid-list after reload. Full gates green.
- [x] **G18. Health and drill additions.** Done: `rainbow health` gains a
  second line `db_mb=… wal_mb=… newest_backup=… model_endpoint=…`
  (file sizes of the DB and its WAL; age of the newest backup file across
  `backup.sqlite3` and `backups/rainbow-*.sqlite3`; one 500 ms TCP probe of
  the first configured local model endpoint — `not-configured` when none,
  `unknown` when unparseable, never an HTTP round trip). Revision churn was
  already shipped by G5 and stays. A missing or >2-day-old backup now warns
  in `health_checks` (area `backup`), so the scheduler journal and the health
  command agree; a fresh home honestly warns until its first backup. Drill
  path: `run_drill` fail-closes on `PRAGMA quick_check` of the live DB before
  backing it up, and the scheduler runs `weekly_quick_check` (maintenance-key
  gated, 7 days) so the live DB gets a periodic integrity pass between the
  daily timer's archive drills. Tests: `g18_backup_age_warning_and_storage_helpers`,
  `g18_quick_check_gates_healthy_and_rejects_garbage`,
  `g18_weekly_quick_check_runs_and_gates_on_maintenance_key`,
  `g18_endpoint_host_port_parses_hosts_and_ports` (rainbow-llm); the
  clean-home health test updated to the new contract (backup warning is the
  only issue on a fresh home). `check_packet.sh` gains a G18 case (temp-home
  health lines + drill). Live: "db_mb=15 wal_mb=0 newest_backup=0d ago
  model_endpoint=reachable"; `rainbow drill` on the live home: "drill ok:
  backup verified, restore round-trip kept 2162 stories". Full gates green
  (215 unit + 51 e2e), deployed.
- [x] **G19. Split `main.rs`.** Move the inline test module into
  `src/tests/*.rs` files (one per area) first, then extract routing
  (`router.rs`), page rendering (`render.rs`), jobs (`jobs.rs`), media
  (`media.rs`), pairing/session (`auth.rs`) and ingest CLI (`ingest.rs`)
  exactly like `visit.rs`, behavior-identical, one seam per commit with full
  gates. Record line counts before/after. Acceptance: gates green after each
  extraction.
- [x] **G20. Split `ui.js` into readable modules.** Create
  `crates/rainbow-ui/src/js/00-util.js … 40-listen.js` and concatenate them at
  build time into the single served asset (one URL, same CSP), or at least
  reformat the two 1,500-character lines. Keep `node --check` and the JS
  content assertions passing. Acceptance: no line over 200 chars; tests green.
- [x] **G21. Remove stale `#[allow(unused_imports)]`.** The import block at
  the top of `main.rs` carries blanket allows. Delete the allows, fix the
  resulting warnings by importing only what is used (or moving items with the
  G19 seams). Acceptance: clippy clean with no blanket import allows.
- [x] **G22. Backup hygiene.** Add `rainbow maintain backups-audit` that lists
  database copies outside the retention scheme (`.bak-*`,
  `.pre-migration`, manual names) with sizes and ages, and a
  `--prune-older-than <days>` action that moves them into `backups/` (dry run
  by default). Do not delete live copies without the owner. Acceptance:
  tests in a temp home.
- [x] **G23. Clean orphaned derived rows.** `cluster_judgments` keyed by URL
  pairs, `listen_cache` keys and expired `pairings` can outlive their
  stories. Add a maintenance sweep (in auto-prune) that deletes judgments
  whose URLs no longer exist, expired pairings and listen cache rows for
  missing stories; report counts in `maintain audit`. Tests with orphans.
  Acceptance: tests.
- [x] **G24. Source health UX.** On `/sources` show the last error reason
  (not just a status word), consecutive failure count, next retry time and
  a "Retry now" button (POST `/api/sources/retry` clearing `next_retry`
  and `fail_count`); add a "quiet for 7 days" marker. Tests for the API and
  page markup. Acceptance: tests + screenshot.
- [x] **G25. Feed autodiscovery for adding a source.** Given a site URL,
  fetch it with the same guarded fetch (SSRF rules, 1 MB cap) and read
  `<link rel="alternate" type="application/rss+xml">` to suggest feed URLs
  and titles in the Add form. No auto-subscribe. Tests with a fixture page;
  skip cleanly offline. Acceptance: tests + UI.
- [x] **G26. First-run welcome.** When the store has zero sources, `/feed`
  shows a welcome panel with topic packs (news, tech, science, culture,
  health) built from `STARTER_OPML`, each with a checkbox and one "Add
  selected" POST. Keep the CLI starter install. Tests for the empty state,
  adding a pack, duplicates ignored. Acceptance: e2e.
- [x] **G27. Parser and date fuzz loops.** Deterministic (fixed seed) loops
  feeding truncated XML, nested CDATA, huge attributes, bad entities, odd
  encodings and random byte strings into `parse_feed`, `parse_date`,
  `url_decode` and `strip_tags`; assert no panic, bounded output and no
  panic on malformed dates. Keep each loop under a second. Acceptance:
  tests green.
- [x] **G28. Concurrency: scheduler ingest versus manual ingest.** Test two
  ingests over the same fixture feed at once (threads sharing a temp home,
  WAL on): stories stored exactly once, no duplicate revisions, no locked
  errors surfaced. Fix with the existing job claim if a race shows.
  Acceptance: test.
- [x] **G29. Prompt-version decision check.** Add a test that every prompt
  version returned by `prompt_for(task)` (for example `summary@1`) appears
  in `docs/decisions.md` or `docs/synthesis.md`, so a prompt bump without a
  recorded decision fails the build. Acceptance: test green today; document
  the rule in AGENTS.md notes.
- [x] **G30. "Mark as read without opening" (hide).** Add a per-card
  `Read`/`Hide` control (and keyboard `x`) that posts `/api/read` for the
  current revision without opening the sheet; the story leaves the fresh head
  like an opened one. Update the shortcut help, tests for the API path (reuse
  `/api/read`), and `reading_flow_check.py`. Acceptance: e2e + script.
- [x] **G31. Skip link, landmarks and safe areas.** Add a "Skip to feed"
  link, landmark roles/labels where missing, `env(safe-area-inset-*)` padding
  for the sheet bar and listen panel on phones, and `100dvh` sizing. Verify
  keyboard-only navigation in the browser check. Acceptance: script + notes.
- [x] **G32. Docs truth after the Atom fix.** README and `docs/build/handoff.md`
  should say that story identity is the feed link (Atom `<link>`, RSS `<link>`,
  JSON Feed `url`) and that content links are never used; add the Chalkbeat
  case to `docs/decisions.md` as the reason. Acceptance: docs updated.
- [ ] **G33. Offline reading on the phone (proposal).** `docs/ui.md` wants
  "what is loaded stays readable". Evaluate a minimal service worker for the
  shell plus already-loaded pages (CSP `worker-src 'self'`, no background
  fetching, cache cleared on "reset reading history"). Write the proposal
  with privacy and storage notes; implement only after a decision entry.
- [ ] **G34. Reading-history export (proposal).** `export-data` deliberately
  omits reads/seen. Propose an opt-in `export-data --include-reading` for
  moving between machines, with a privacy note and a round-trip import
  command. Decision entry before any import path is built.

## Phase H: follow-up review additions (2026-12-30)

From `docs/reviews/followup-review-2026-12-30.md`.

- [x] **H1. Surface feed-ingest anomalies.** `collapse_feed_items` warns on
  stderr when items share a link or lack one. Record the last such event per
  source (e.g. in `sources.last_status` or a small `source_notes` row) and
  show it on `/sources` and in `rainbow health`; clear on the next clean
  fetch. Unit test with a repeated-link feed. Acceptance: visible in UI and
  health, test green.
- [x] **H2. Transitive closure for model SAME clusters (eval + decision).**
  Pairwise cached SAME verdicts are not closed: A-B and B-C same does not
  merge C with A when A-C was not judged. Write an evaluation on a snapshot
  (does union-find closure over SAME pairs improve grouping without
  over-merging?), add a `docs/decisions.md` entry, then build the closure once
  per request (`model_same_set`) and use it in `dedupe_versions`,
  `related_versions`, `comparison_cluster`; test a 3-node chain and a
  different-verdict pair. Acceptance: eval + decision + tests.
- [x] **H3. Route CLI `add-source` through the guarded insert.** Done
  `cc220f2`: `cmd_add_source` calls the guarded insert path; private URLs are
  refused from the CLI with the same error as the web path; e2e assertion in
  `crates/rainbow-cli/tests/http.rs`. Gates green.
- [x] **H4. Privacy response headers.** Done `cc220f2`: `Referrer-Policy:
  no-referrer` and `Permissions-Policy: camera=(), microphone=(),
  geolocation=()` in `SECURITY_HEADERS`; asserted in the HTTP header test and
  on redirects. Gates green.
- [x] **H5. Trim feed item URLs.** Done `cc220f2`: whitespace trimmed around
  URLs in `parse_feed` for RSS `<link>`, Atom `href` and JSON Feed `url`, plus
  a whitespace-feed regression test and an extract trim test. Gates green.
- [x] **H6. URL canonicalization proposal (identity-adjacent, evaluate
  first).** Done: `docs/proposals-url-canonicalization-2026-12-30.md` +
  decision entry (adopted, comparison-only). Live evidence: 48 of 2,193
  stories carry tracking params, canonical regrouping finds zero
  collisions today. Implementation filed as H9.
- [x] **H7. Broken-pipe-safe CLI output.** Done: `out_line!` macro (same
  syntax as `println!`) exits quietly on `ErrorKind::BrokenPipe` and reports
  any other write error; `cmd_doctor`, `cmd_health` and `cmd_validate` write
  through it (19 sites). The workspace forbids unsafe code, so the SIGPIPE
  reset variant was rejected in favour of the helper. E2e
  `h7_broken_pipe_exits_quietly` (in `tests/http.rs`, where the binary path
  is available) runs `doctor | head -1` five times and asserts no panic
  noise. Live: `doctor | grep -q` and `| head -1` produce empty stderr;
  `smoke_clean.sh` no longer prints the panic line. Full gates green (201
  unit + 44 e2e), deployed.
- [x] **H8. Actionable failed-job health summary.** Done: the `>20 failed in
  24h` warning now breaks down by kind, counts numeric payloads whose story
  no longer exists ("N reference removed stories"), and names the newest
  three failures (kind, payload truncated to 30 chars, attempts, relative
  time). Threshold unchanged. Test
  `h8_failed_job_warning_breaks_down_by_kind_and_names_newest` (mixed
  valid/orphaned payloads, cluster URL payload, below-threshold silence).
  Live output verified: "25 job(s) failed in the last 24h (cluster=20,
  comparison=4, summary=1); newest: comparison 726 (x3, 1h ago); ..."
  matches the E3 triage. Full gates green (201 unit + 43 e2e), deployed.
- [x] **H9. URL canonicalization for dedupe comparison (adopted H6).**
  Implement `docs/proposals-url-canonicalization-2026-12-30.md` as
  approved in `docs/decisions.md`: pure `canonical_compare_key` in
  rainbow-core (lowercase scheme/host, strip fragment + trailing slash,
  drop the fixed tracking-param list, keep content params); apply to
  `collapse_feed_items` keys, `dedupe_versions` kept-URL lookups and
  `model_same_set` judgment-key loading only. Never rewrite stored URLs
  or `insert_story` identity. Tests per the proposal's test list
  (pure table, collapse variant, dedupe variant, judgment canonical
  load). Acceptance: proposal tests green, full gates, no stored-URL
  writes anywhere in the diff.

## Phase J: story-content and UI audit findings (2026-12-30)

Source: `docs/reviews/content-ui-audit-2026-12-30.md` (owner-requested audit
of live read pages).

- [x] **J1. Figure quality: year units, captions and credits.** Done:
  `is_year_modifier` in rainbow-enrich skips bare 1900-2099 years followed
  by a noun ("2028 EVs", "2030 target", "2025 Republican ...") and trailing
  years in long sentences; photo-credit boilerplate (Getty Images,
  Shutterstock, AP Photo, photo credit, courtesy of, leading Reuters/photo:)
  skips caption sentences; `diabetes` and `respectively` added to weak units
  after live observation. Test `j1_year_modifiers_captions_and_credits_are_not_figures`
  uses the exact audit shapes; the junk-unit sweep test extended. Short
  year-as-point sentences ("The board met in 2024.") still yield figures.
  Live sweep: the 8 audit pages went 14 -> 13 figure rows and every shape
  flagged in the audit is gone (208: 2028/2030/caption/respectively out;
  2013: caption + Getty credit out; 680: "2 diabetes" out); remaining rows
  are real number sentences. Number-comma cosmetics ("1,000" -> "1000")
  noted for F13. Full gates green (198 unit + 6 enrich + 41 e2e), deployed,
  live pages verified.
- [x] **J2. Community-thread quality guard (eval + decision).** Done:
  evaluation `docs/eval-community-threads-2026-12-30.md` (11 of 307 community
  stories question-form, all 11 hand-checked as threads; link-only HN posts
  rejected as a rule because they are sig-0 invisible and the rule would
  retire the source; Lemmy commentary-at-sig-60 recorded for the blocked
  significance-scorer owner decision) + `docs/decisions.md` entry.
  Implemented `is_forum_thread(source_url, title)` in `cmd_ingest` (hosts
  news.ycombinator.com, lemmy.world, lobste.rs; question-form or "Ask HN:"
  titles skipped with a per-feed warning; news sites and Slashdot/Kottke
  untouched). Test `j2_forum_thread_items_are_skipped_at_ingest`. Temp-home
  e2e against the real feeds: Lemmy skipped 1 thread, HN skipped 1, 48 forum
  stories stored with zero question-form titles. Full gates green (199 unit +
  41 e2e), deployed.
- [x] **J3. Kicker/byline dedupe and feedback-note wording.** Done: the story
  page kicker is now `← Feed · topic` (the duplicated source span is gone;
  the byline keeps source · date · revision), the sheet kicker keeps only the
  topic, and the cryptic "Topic X: Weight up / Weight down" note now reads
  "Show more or less of X: More / Less" (same `topic-weight` actions). New
  e2e `http_story_kicker_has_no_source_and_feedback_note_is_plain`; live
  story 2013 verified. Full gates green (199 unit + 42 e2e), deployed.

## Blocked / owner decisions (document only; do not silently implement)

- **Significance scorer direction**: existing evaluation in
  `docs/eval-significance-2026-12-30.md`; needs owner selection before any
  marker/ranking change.
- **LAN mutation auth T06**: live bind is 0.0.0.0 for phone access; deciding
  auth for state-changing APIs is an owner decision. Do not break phone
  read/write behavior unilaterally.
- **TTS E03**: deferred until the owner decides on installing a TTS engine.
- **EarthSky digest splitting**: product decision; leave stored digest as-is.
- **Physical phone testing R03**: needs hardware.

## Progress log

Append one line per finished task: `DATE TASK_ID commit-hash evidence`.

- 2026-12-30 A1 (partial): weak units and letter-attached tokens filtered in
  `ed93a39`; timeline/figure overlap still open.
- 2026-12-30 A1: commit `95ea6bd`, timeline/figure dedupe on story page and
  sheet, unit + live story 906/208 checks, full gates green.
- 2026-12-30 A2: commit `527e6cf`, whole-visit comparison enqueue + coverage
  diagnostics; live refresh queued 10 comparisons; gates green.
- 2026-12-30 A3/A7: commit `c9bf5cc`, failed jobs record done_at; old cluster
  failures explained by pre-guard budget exhaustion; prune wiring + test
  verified; gates green.
- 2026-12-30 A4: seen API validation e2e added (malformed JSON 400, unknown
  ids ignored, mixed ids store only existing); full gates green.
- 2026-12-30 A5: existing security regression tests verified (redaction,
  pairing reuse, cross-site refresh, POST-only listen); no gaps.
- 2026-12-30 A6: real scheduled-backup e2e added (sidecar, 14 pairs, drill);
  full gates green (186 unit + 39 e2e).
- 2026-12-30 A8: commit `6157a7d`, function-word units filtered from figures
  with live sweep evidence; gates green (187 unit + 39 e2e).
- Phase A complete (A1-A8; A5 already covered).
- 2026-12-30 B1: commit `ac8bebc`, sheet gestures + Escape fix, headless
  Chrome check passed; gates green (188 unit + 39 e2e).
- 2026-12-30 B2: commit `fe42499`, media alt metadata/migration/render +
  accessibility check; contrast check passed; gates green (189 unit + 39
  e2e).
- 2026-12-30 B3: `scripts/reading_flow_check.py` added and run: infinite
  scroll 20->40 cards, 20 seen rows, no dups/navigation, fresh head rotates,
  five screenshots; gates green.
- 2026-12-30 B4: commit `bfc88ef`, fixed junk embedding-fallback search
  matches and saved page dropping low-significance stories; live verified;
  gates green (189 unit + 41 e2e).
- 2026-12-30 B5: sources UI surfaces real add errors and OPML import counts;
  tests added; deployed; gates green (190 unit + 41 e2e).
- 2026-12-30 B6: `4b6cf95`, fixed overlapping wrapped listen-panel sentence
  buttons found in mobile screenshot audit; deployed; gates green (190 unit +
  41 e2e).
- 2026-12-30 B7: wrote `docs/proposals-sentence-citations-2026-12-30.md`
  (design only, no schema change).
- 2026-12-30 B8: reader resilience — scroll retry/duplicate guard, seen
  retry, speech error stop; browser failure test 20->40 cards; gates green
  (191 unit + 41 e2e). Phase B complete (B1-B8).
- 2026-12-30 C1: visit/read/seen composition moved to `src/visit.rs`;
  main.rs -129 lines; behavior tests unchanged; gates green.
- 2026-12-30 C2: `rainbow bench` + `scripts/perf_scale_check.sh`; baseline
  at 5,012 stories recorded (16ms lite, 24ms unseen+dedupe, 0.32ms page-2
  load, 100ms first clean /feed, 29.8ms steady /feed, 1.3ms page 2).
- 2026-12-30 C3: commit `6b19e10`, added 3 hot-query indexes (assets 50x,
  job-active 880x, saved 1.3x on synthetic load); migration test; live DB
  confirmed; gates green (192 unit + 41 e2e).
- 2026-12-30 C4: worker lease/retry contract documented + stale-owner
  fail/commit test added; no production semantics change; gates green (193
  unit + 41 e2e).
- 2026-12-30 C5: example/init template config truth pass (refresh 0, figures
  task, 500/day note, defaults test); gates green (194 unit + 41 e2e).
- 2026-12-30 C6: fixed parse_date panic on short month-leading dates; sweep
  found no other panic/unwrap in production paths; gates green (195 unit +
  41 e2e). Phase C complete (C1-C6).
- 2026-12-30 D1: clustering audit written (208 unjudged same-event pairs in
  top 250; 10/tick cap vs 500/day budget recommendation; no code change).
- 2026-12-30 D2: synthesis quality audit written (20/20 gists grounded,
  20/20 comparisons citations valid; 2 follow-ups -> F10/F11).
- 2026-12-30 F1: removed correction explanation card + description-only
  notice from page/sheet/API/CSS; tests updated; deployed.
- 2026-12-30 D3: added 6 verified feeds (BBC Health, KFF Health News, Math
  with Bad Drawings, Guardian Science, The Marginalian, Literary Hub);
  starter pack 45->51, live roster 58->64; gates green (195 unit + 41 e2e).
- 2026-12-30 url_decode panic fix + follow-up review; Phase H (H1-H6)
  added.
- 2026-12-30 G2/G4: feed-pass link collapse guard + RSS empty-link test;
  gates green (193 unit + 41 e2e).
- 2026-12-30 Atom identity fix `e413aa5` (critical, see
  `docs/reviews/full-review-2026-12-30.md`); Phase G (34 tasks) added from
  the full review.
- 2026-12-30 D4/E1: owner decision brief written; README truth pass
  (51 feeds, reload/seen copy).
- 2026-12-30 E2/E3: release receipt + smoke clean, live health reviewed;
  H7/H8 follow-ups added.
- 2026-12-30 Owner request: gist/comparison attribution shrunk to a small
  heading badge (tooltip keeps the honest sentence), commit `ef5942b`,
  deployed and verified live on three gist pages; gates green (194 unit + 41
  e2e).
- 2026-12-30 H3/H4/H5/F7 marked done with `cc220f2` evidence (code shipped
  earlier; queue items were stale).
- 2026-12-30 Content/UI audit written
  (`docs/reviews/content-ui-audit-2026-12-30.md`); Phase J tasks J1-J3 added
  (figure quality, community-thread guard eval, kicker/byline + note cleanup).
- 2026-12-30 G1: decision entry + `bound_story_revisions` in rainbow-store,
  daily scheduler gate, `maintain revisions`, health line; 4 unit tests +
  temp-home e2e (stub/orphan/saved/idempotence all verified); full gates green
  (198 unit + 41 e2e). Live: 120 stale revisions stubbed, ~190 KB trimmed.
- 2026-12-30 J1: year-modifier rule + photo-credit boilerplate + diabetes/
  respectively weak units in rainbow-enrich; audit-shape regression test;
  live sweep 14 -> 13 figure rows on the 8 audit pages with every flagged
  shape gone; full gates green, deployed.
- 2026-12-30 J2: eval + decision + `is_forum_thread` ingest guard for
  question-form HN/Lemmy/Lobsters threads; unit test + temp-home e2e against
  the real feeds (2 threads skipped, 48 forum stories stored, 0 question
  titles); Lemmy commentary scoring finding added to the owner significance
  brief; full gates green (199 unit + 41 e2e), deployed.
- 2026-12-30 J3: kicker dedupe (source out of kicker on page and sheet) +
  plain feedback-note wording ("Show more or less of X: More/Less"); new e2e;
  live story 2013 verified; full gates green (199 unit + 42 e2e), deployed.
- 2026-12-30 G3: verified revision-bump re-enqueue + stale-gist suppression;
  no gap found; unit + e2e added (200 unit + 43 e2e).
- 2026-12-30 R2 (second pass): security review written
  (`docs/reviews/security-review-2026-12-30-pass2.md`); day's diffs reviewed,
  regression suite + smoke re-run; no new findings; H7 broken-pipe re-observed
  (known, open).
- 2026-12-30 H8: failed-job health warning broken down by kind with orphaned
  payload count and newest-3 detail; unit test + live output verified against
  the E3 triage; full gates green (201 unit + 43 e2e), deployed.
- 2026-12-30 H7: `out_line!` broken-pipe-safe output for doctor/health/
  validate (unsafe SIGPIPE reset rejected: workspace forbids unsafe code);
  e2e closed-pipe test; smoke_clean now panic-free; full gates green (201
  unit + 44 e2e), deployed.
- 2026-12-30 G5: revision-churn health warning (>10 revisions/24h, top 3
  churners named by id/title); unit test; live signal caught 8 churning
  stories led by #1741 x24; full gates green (202 unit + 44 e2e), deployed.
- 2026-12-30 G6: related_versions matched from body-less rows; SAME set +
  related list computed once per request and shared by all panels;
  comparison_cluster resolves bodies by id; /story 41.8->13.6 ms,
  /api/story 41.2->13.7 ms (3x); full gates green (202 unit + 44 e2e),
  deployed.
- 2026-12-30 G7: search selects only ranked rows by primary key (no
  whole-store body map), rank order preserved; live /search 3-5x faster
  (climate 7.7->1.4 ms); 20 results + honest count; full gates green
  (202 unit + 44 e2e), deployed.
- 2026-12-30 G8: config_entries cached by (path,mtime,len); counting-loader
  test proves unchanged file read once + change picked up; no behavior
  change; full gates green (203 unit + 44 e2e), deployed.
- 2026-12-30 G9: chunked Transfer-Encoding now refused (400) instead of
  silently ignored; oversize-body/big-header/many-header caps + 5s slow-request
  timeout covered by e2e; live chunked->400, feed->200; full gates green
  (203 unit + 46 e2e), deployed.
- 2026-12-30 G10: random_session_token fails closed (Option, no clock+pid
  fallback); pairing refuses 503 when urandom is unavailable; injectable
  reader tested; full gates green (204 unit + 46 e2e), deployed.
- 2026-12-30 G11: HTML/JSON/text default to Cache-Control: no-cache (assets
  keep immutable/max-age); redirect no-cache too; sealed-page e2e asserts it;
  live /feed + /story no-cache, /assets/ui.css immutable; full gates green
  (204 unit + 46 e2e), deployed.
- 2026-12-30 G12: source input validated and capped everywhere (name 120,
  topic 60, URL 2048, check_url at import, 500-source import cap); rejects
  returned to API/CLI/toast; unit test for caps + mixed OPML + flood cap;
  live import API verified; full gates green (205 unit + 46 e2e), deployed.
- 2026-12-30 G13: graceful shutdown via signal-hook (SIGTERM/SIGINT);
  non-blocking accept loop, bounded 5 s drain, pid-suffixed job owners,
  own leases requeued on exit (exhausted ones failed); unit + e2e tests;
  live restart logs "shutdown: drained and exited", 0 stuck leases; full
  gates green (206 unit + 47 e2e), deployed.
- 2026-12-30 G14: /search paginated (20/page over a 200-cap ranked id
  list), honest total + "page X of Y" count line, Next/Previous only when
  they go somewhere, garbage page falls back to 1; e2e covers page sizes,
  no-overlap coverage, beyond-end, zero state; live "climate" 29 results
  page 1 of 2; full gates green (206 unit + 48 e2e), deployed.
- 2026-12-30 G15: day dividers in the feed ("Today"/"Yesterday"/weekday
  date), frozen-visit anchor keeps sealed pages identical, mid-day page
  starts compare against the previous page's last card; local-day
  boundaries (date +%z cached, UTC fallback) after live showed UTC calling
  the owner's evening "Yesterday"; decisions.md entry; 3 unit + 2 e2e
  tests; 4 screenshots; live "Today / Yesterday / Monday, Dec 28...";
  full gates green (209 unit + 50 e2e), deployed.
- 2026-12-30 G16: "Since you were last here" catch-up digest. `feed_visit.since`
  anchors to the previous visit's `created` (carried over by `start_visit`);
  page 1 lists the top 10 read/seen-free stories published in
  `(since, visit.created]`, ranked by significance, sealed by the frozen
  visit time; "Mark all as seen" reuses `/api/seen` and clears it. No
  time-gap gate (only shows when there is genuinely something new). 3 unit +
  1 e2e tests; 4 light/dark x desktop/mobile screenshots; decisions.md
  entry; live migrated, feed 200, digest correctly empty until a story
  arrives; full gates green (212 unit + 51 e2e), deployed.
- 2026-12-30 G17: reading position restore. First-visible story id in
  sessionStorage (throttled, feed pages only, numeric guard); on load the feed
  scrolls back to it and appends pages via the exposed infinite-scroll loader
  when it sits beyond page 1 (six-append cap). sessionStorage chosen over
  ?anchor= (anchor already means sealed-page pagination; decisions.md entry).
  reading_flow_check.py extended + wired as the G17 case of check_packet.sh;
  browser check asserts the same deep story visible after reload; screenshot
  shows the feed mid-list. Full gates green (212 unit + 51 e2e), deployed.
- 2026-12-30 G18: health/drill additions. `rainbow health` line 2: db_mb,
  wal_mb, newest_backup age (scan of backup.sqlite3 + backups/rainbow-*),
  model_endpoint reachability (one 500ms TCP probe, config-only honesty).
  Backup absent or >2d old warns in health_checks (fresh home warns until
  first backup; clean-home test updated to the new contract). Drill path:
  run_drill fail-closes on PRAGMA quick_check of the live DB; scheduler runs
  weekly_quick_check (maintenance-key gated 7d) between the daily timer's
  archive drills. 4 tests; check_packet.sh G18 case (temp-home health +
  drill). Live: "db_mb=15 wal_mb=0 newest_backup=0d ago
  model_endpoint=reachable"; live drill kept 2162 stories. Full gates green
  (215 unit + 51 e2e), deployed.
- 2026-12-30 G19 step 1: inline test module moved out of main.rs into
  src/tests/{auth,ingest,jobs,media,render,router,misc}.rs + tests/common.rs
  (tmp_db helper), one file per area seam; main.rs 16833 -> 9624 lines.
  Items moved verbatim; three compile fixes (include_str paths one level
  deeper, tmp_db made pub for the glob). Found and removed the vacuous
  e02_ask_and_research_cancel_in_flight_requests test (it source-scanned
  main.rs for "AbortController" strings that existed only in its own
  assertions; no abort mechanism exists client- or server-side) — real
  client cancellation filed as a follow-up task in improvements.md. Unit
  count 215 -> 214 accordingly. Full gates green, suite + check_packet pass.
- 2026-12-30 G19 step 2: routing seam extracted. `handle` (the request
  dispatch + all route handlers, 1207 lines) moved verbatim to
  `crates/rainbow-cli/src/router.rs` as `pub(crate) fn handle`; `serve` calls
  `router::handle`. main.rs 9624 -> 8417 lines. Import surface made explicit
  (clippy denies wildcards); one unused import (BufRead) dropped. Full gates
  green (214 unit + 51 e2e), suite + check_packet pass.
- 2026-12-30 G19 step 3: presentation seam extracted. 22 items (feed cards,
  catch-up digest, day markers, relative time, page shell, topic feed,
  snippets) moved verbatim to `crates/rainbow-cli/src/render.rs` as
  `pub(crate)`; main.rs keeps a trimmed `pub(crate) use render::{...}`
  re-export for root callers and the three test files that need names the
  root does not get explicit `use crate::render::...`. main.rs 8417 -> 7993
  lines. Full gates green (214 unit + 51 e2e), suite + check_packet pass.
- 2026-12-30 G19 step 4: jobs seam extracted. 19 job-lifecycle items
  (enqueue_* for summaries/comparisons/clusters/articles/research,
  claim_job/requeue_leases/fail_job/enqueue_job/commit_with_result,
  run_one_job, spawn_job_worker, prune_finished_jobs,
  job_active_or_failed_today, MAX_JOB_ATTEMPTS) moved verbatim to
  `crates/rainbow-cli/src/jobs.rs`. main.rs 7993 -> 7481 lines. Root
  re-export trimmed to the names root code uses; tests/jobs.rs and
  tests/misc.rs got explicit `use crate::jobs::{...}` for the rest. Full
  gates green (214 unit + 51 e2e), suite + check_packet pass.
- 2026-12-30 G19 step 5: media seam extracted. media_kind_for,
  valid_dimensions, encode_args, media_content_type, register_local_asset,
  probe_dimensions, safe_asset_rel, assets_html, cmd_media moved verbatim to
  `crates/rainbow-cli/src/media.rs`. main.rs 7481 -> 7212 lines. Four names
  only tests used got explicit test imports instead of re-exports;
  probe_dimensions stayed internal. Full gates green (214 unit + 51 e2e),
  suite + check_packet pass.
- 2026-12-30 G19 step 6: pairing/session seam extracted. sha256_hex,
  pair_rate_allowed, session_token_from, issue_session, pairing_valid,
  consume_pairing, cmd_pair, pair_page_html moved verbatim to
  `crates/rainbow-cli/src/auth.rs`. main.rs 7212 -> 7032 lines. The
  multi-line `#[allow(...)]` block above sha256_hex needed manual repair:
  the mover's single-line attribute scan missed it, so clippy's pedantic
  lints fired on the moved SHA-256 table until the doc+allow block was
  reattached (and the dangling remnant removed from main.rs). Full gates
  green (214 unit + 51 e2e), suite + check_packet pass.
- 2026-12-30 G19 step 7: ingest seam extracted. browser_policy,
  browser_binary, browser_fetch, cmd_browse, source_identity, cmd_ingest
  moved verbatim to `crates/rainbow-cli/src/ingest.rs` (guards unchanged;
  the opt-in/no-credentials browser policy came along untouched).
  main.rs 7032 -> 6730 lines. Root re-export trimmed to cmd_browse/cmd_ingest;
  tests import browser_policy/browser_fetch/source_identity explicitly.
  Full gates green (214 unit + 51 e2e), suite + check_packet pass. G19 seams
  done: router, render, jobs, media, auth, ingest.
- 2026-12-30 G20: `ui.js` split into modules. `crates/rainbow-ui/src/js/`
  now holds 00-util, 10-theme, 20-save, 30-listen, 35-sheet, 40-feed,
  50-actions, 60-listeners, 70-init; `build.rs` concatenates them (name
  order, one IIFE wrapper) into the single served asset, so the page still
  loads one /assets/ui.js under the same CSP. No line over 200 chars (was
  35 lines, longest 805); every part and the concatenation pass
  `node --check`. Full gates green (214 unit + 51 e2e), suite + check_packet
  pass, browser reading-flow check re-run green (scroll, seen, position
  restore).
- 2026-12-30 G21: blanket `#[allow(unused_imports)]` removed. All eight
  allows in main.rs deleted; `cargo fix` trimmed the root import lists to
  what root code uses, and the seven test files that leaned on `super::*`
  for SCHEMA, fetch helpers, parse helpers and intel scorers now import
  those names explicitly. Acceptance met: zero `allow(unused_imports)`
  left in crates/, clippy -D warnings clean. Full gates green (214 unit +
  51 e2e), suite + check_packet pass.
- 2026-12-30 G22: backup hygiene. `rainbow maintain backups-audit` lists
  database copies outside the retention scheme (`.bak-*`, `.pre-migration`,
  `.pre-restore`, manual names in `backups/`) with size and age;
  `--prune-older-than <days>` moves older root-level copies into
  `backups/` (sidecars travel, collisions kept, nothing ever deleted; dry
  run is the default). Live audit found 6 real strays (~40 MiB) in the
  owner home, left in place for the owner to decide. New `tests/backup.rs`
  (4 tests). Full gates green (218 unit + 51 e2e), suite + check_packet
  pass.
- 2026-12-30 G23: orphaned derived rows swept. `sweep_orphaned_derived`
  deletes `cluster_judgments` whose URL pair no longer exists,
  `listen_cache` rows for missing stories and expired `pairings`; runs
  inside `auto_prune_if_due` under its own daily gate (`last_derived_sweep`)
  so it also runs when retention is disabled. `maintain audit` now reports
  the counts the sweep would delete. Unparseable keys are never deleted on
  a guess. Live audit: judgments=0 listen_cache=0 expired_pairings=0.
  New test in tests/misc.rs. Full gates green (219 unit + 51 e2e), suite +
  check_packet pass.
- 2026-12-30 G24: source health UX. `/sources` now shows the last error
  reason (the `error:` prefix stripped, full text in the title attribute),
  the consecutive failure count ("3 in a row"), the next retry time ("retry
  in 10m") and a "quiet 7d" marker for enabled feeds whose newest story is
  over a week old. Sources in backoff get a "Retry now" button (POST
  `/api/sources/retry` clears `next_retry` and `fail_count` via
  `reset_source_backoff`; unknown id 404s). New JS `retrySource` wired into
  the click delegation. Tests: page markup + backoff reset (tests/misc.rs),
  e2e API + page (tests/http.rs), headless screenshot of a temp home with a
  broken, quiet and healthy feed. Full gates green (221 unit + 52 e2e),
  suite + check_packet pass.
- 2026-12-30 G25: feed autodiscovery. `/api/sources/discover` takes a site
  URL, fetches it through the same guarded path (`check_url` SSRF rules,
  1 MB cap, 10 s timeout) and parses `<link rel="alternate">` feed
  declarations (`tag_attr` + `resolve_against` + `discover_feeds`, pure and
  fixture-tested; root-relative, protocol-relative and bare-path hrefs all
  resolve). The Add form gains a "Find feeds" button; suggestions render
  into `#discover-out` and clicking one fills the form, never subscribing.
  Tests: parser fixtures + URL resolution (tests/misc.rs), SSRF guard
  e2e (localhost/127.0.0.1/10.x refused) and a live probe against a public
  page that skips offline (tests/http.rs). Headless screenshot of the Add
  form. Full gates green (223 unit + 54 e2e), suite + check_packet pass.
- 2026-12-30 G26: first-run welcome. `/feed` page 1 shows a welcome panel
  with five topic packs (news, tech, science, culture, health) built from
  `STARTER_OPML` (`WELCOME_PACKS` maps packs to topics), each a checkbox
  with its feed count and one "Add selected" submit (POST
  `/api/sources/pack` → `add_source_packs`; unknown pack 400s; duplicates
  ignored via INSERT OR IGNORE in `add_source_row`). The gate is "no real
  sources": serve seeds only the synthetic Fixture Wire source on a fresh
  home, so zero-sources is unreachable through the web; the panel shows
  while the only source is the fixture and disappears once a real pack or
  feed is added. Panel stacks via `.welcome` CSS. CLI starter install
  untouched. Tests: panel markup + pack add idempotence (tests/misc.rs),
  e2e on a no-init home (welcome present, pack adds 10, re-add 0, bogus
  400, panel gone) (tests/http.rs); headless screenshots before/after the
  CSS stack fix. Full gates green (224 unit + 55 e2e), suite + check_packet
  pass.
- 2026-12-30 G27: parser and date fuzz loops. New tests/fuzz.rs runs a
  fixed-seed splitmix64 loop (400 random byte-pool strings through
  `url_decode`, `strip_tags`, `parse_date` and every third through
  `parse_feed`, plus nine hostile fixtures: truncated XML, nested CDATA,
  20 KB attribute, bad entities, invalid UTF-8) asserting no panic and
  bounded output. The loop exposed a real overflow: `parse_date` accepted
  18-digit years from external feeds and `days_from_civil` overflowed i64
  (debug panic, release wrap); both branches now refuse year/day/month
  outside sane ranges (1..=9999 / 1..=31 / 1..=12) and the fuzz asserts the
  malformed dates return None while real dates still parse. Full gates
  green (225 unit + 55 e2e), suite + check_packet pass.
- 2026-12-30 G28: concurrent ingest. New test runs two ingests over the
  same three-item feed at once (own connections, WAL, busy_timeout, shared
  temp home, 16 changing rounds): stories stored exactly once per URL, no
  duplicate revision snapshots, no locked errors, and every bump has
  exactly one snapshot (revision == 1 + snapshots). The race the test
  targets is real: two writers that both read the same stale revision
  would snapshot it twice and bump twice. Fixed in rainbow-store by
  serializing the read-snapshot-upsert sequence: `insert_story` now wraps
  the body in BEGIN IMMEDIATE / COMMIT (ROLLBACK on error); callers
  already inside a transaction keep the plain path (no nested BEGIN).
  Temp-home end-to-end (init + ingest + serve + /feed 200) confirms the
  normal write path is unaffected. Full gates green (226 unit + 55 e2e),
  suite + check_packet pass.
- 2026-12-30 G29: prompt-version decision check. New test
  `g29_every_prompt_version_has_a_decision_entry` scans
  rainbow-llm/src/lib.rs for every `task@N` version string (so future
  prompts and bumps are caught without editing the test) and requires each
  to appear in docs/decisions.md or docs/synthesis.md; the six known tasks
  are also checked through `prompt_for`. Added the registry entry to
  docs/decisions.md (ask@1, research@1, figures@1, summary@1,
  comparison@1 first versions; cluster@1 evaluated in
  docs/eval-clustering-2026-12-30.md) and the rule to AGENTS.md. Full
  gates green (227 unit + 55 e2e), suite + check_packet pass.
- 2026-12-30 G30: hide without opening. Cards carry a "Read" control
  (`data-action="hide"`, title "Mark as read without opening"); clicking
  it (or keyboard `x` on the selected card) POSTs `/api/read` for the
  current revision, removes the card from the page and toasts. The reads
  row makes the story leave the fresh head like an opened one (unseen
  stories exclude read current revisions). Shortcut help lists `x`.
  Tests: e2e asserts the control, the POST, and the story's absence from
  a recomposed head (exact `id="story-N"` match after fixing an ambiguous
  substring assert); the render study test's stale ">Read<" guard became
  a presence assert; reading_flow_check.py gains a hide step (click,
  card leaves, reads row written, fresh head gone) and now runs green
  against the release binary. Full gates green (227 unit + 56 e2e),
  suite + check_packet pass.
- 2026-12-30 G31: skip link, landmarks and safe areas. Page layout gains a
  "Skip to feed" link as the first tab stop (`class='skip'`, single quotes
  because the layout is an `r#""#` literal and `href="#main"` would close
  it) targeting `<main id="main" tabindex="-1">`; nav already labelled,
  listen panel already a labelled region. CSS: skip link visible on focus;
  sheet bar pads by `env(safe-area-inset-top)`, sheet sizes `100dvh` with
  bottom safe-area padding, listen panel lifts over the bottom inset and
  caps at `45dvh`. reading_flow_check.py verifies keyboard-only nav (focus
  skip link, Enter, focus lands on main) as its last step, after the
  history assertions. New render test asserts the skip link precedes the
  header and main is focusable. docs/ui.md §13 updated. Full gates green
  (228 unit + 56 e2e), suite + check_packet pass.
- 2026-12-30 G32: docs truth after the Atom fix. README and handoff now
  state the standing rule: story identity is the feed-declared link (Atom
  `<link href>`, RSS `<link>`, JSON Feed `url`); content links are never a
  story URL. The Chalkbeat case is the recorded reason in
  docs/decisions.md (banner link keyed every article under two Google URLs;
  one story at revision 1,376; 8 MB of duplicated bodies) and in the
  rainbow-extract atom_entry_link tests. Docs-only packet; suite +
  check_packet green.
- 2026-12-30 H1: feed-ingest anomalies surfaced. `sources.note` column
  (SCHEMA + idempotent ALTER with `DEFAULT ''` for text columns; the old
  `DEFAULT 0` on TEXT would have stored '0'). The ingest Fresh branch
  records "N share a link, M without one" per source via `record_feed_note`
  and clears it on the next clean fetch; `/sources` appends the note to the
  health detail and `rainbow health` prints "source note <name>: ...".
  Unit test with a repeated-link feed (collapse counts, record, show,
  clear). Verified on a temp home: old-schema DB migrates, health prints
  the note, /sources shows it. Full gates green (229 unit + 56 e2e),
  suite + check_packet pass.
- 2026-12-30 H2: guarded transitive closure for model SAME clusters.
  `model_same_set` now joins each connected component of the cached
  SAME-pair graph into all internal pairs, but only when the component
  contains no explicit DIFFERENT verdict and has at most 8 members
  (`CLOSURE_MAX_COMPONENT`); ineligible components keep the direct
  verdicts only. Evaluated on the live snapshot first
  (docs/eval-cluster-closure-2026-12-30.md): naive closure would merge
  19 pairs the model explicitly rejected (two components contain
  DIFFERENT verdicts inside), so the guard is required; with the guard,
  live data gains +1 merge (4-token title overlap) and zero
  contradictions. Decision entry in docs/decisions.md. Tests: 3-node
  chain closes (set, related list, dedupe), explicit DIFFERENT inside
  the chain blocks the merge (dedupe keeps the far member), 9-member
  chain falls back while an 8-member chain closes. Consumers
  (`dedupe_versions`, `related_versions`/`comparison_cluster`,
  story-page related list, comparison eligibility) get the closure for
  free through the one set. First attempt had a stale-root bug (members
  collected during the union pass split components across roots); fixed
  with a two-pass union-then-collect. Full gates green (232 unit + 56
  e2e), suite + check_packet pass.
- 2026-12-30 H6: URL canonicalization proposal (identity-adjacent).
  Evaluated live first: 48 of 2,193 stories carry tracking params, but
  canonical regrouping (strip tracking params + trailing slash, fold
  scheme/host case) finds zero near-duplicate groups today, so the
  exposure is real but no collision has happened. Proposal
  (`docs/proposals-url-canonicalization-2026-12-30.md`) adopts a pure
  `canonical_compare_key` for dedupe **comparison only** (collapse
  keys, dedupe lookups, judgment-key loading), never rewriting stored
  URLs or insert identity; risks (param collisions, trailing slash,
  verdict reuse, reads not transferring) and the test list are recorded.
  Decision entry added; implementation filed as H9.
- 2026-12-30 H9: URL canonicalization implemented (comparison-only).
  `canonical_compare_key` in rainbow-core (pure, no deps): lowercase
  scheme/host, drop fragment + one trailing slash, drop the fixed
  tracking-param list (utm_*, fbclid, gclid, dclid, mc_*, mkt_tok,
  igshid, twid, sgws/sgts, ncid, cmpid, itm_*, ref_src, _hsenc, _hsmi,
  __s), keep every other param verbatim in order; non-http(s) input
  passes through trimmed; idempotent. Applied to comparison only:
  `collapse_feed_items` keys, `dedupe_versions` (canonical kept-URL
  index + a pre-pass that keeps the clean twin even when a variant
  out-ranks it under the `id DESC` tie-break — the temp-home e2e caught
  exactly that), `model_same_set` (judgment keys canonicalized at load,
  writes still store exact URLs, no migration), `related_versions_same`
  and `comparison_eligible_ids` lookups. Stored URLs and insert identity
  untouched (diff scan). Tests: core param table, collapse variants,
  judgment-under-variant load + related + dedupe + canonical-preference-
  beats-rank. E2e temp home: clean story leads, variant hidden. Full
  gates green (234 unit + 5 core + 56 e2e), suite + check_packet pass.
- 2026-12-30 F2: model-written timeline (summary@2). Evaluated first on
  10 live stories (docs/eval-timeline-2026-12-30.md): extractive fires
  10/10 (incl. essays/roundups the owner says read oddly); the model
  timeline appears on the 3 true event sequences (clearly better: concise,
  ordered, dated), the essay and one sports piece, and NONE on the two
  opinion/roundups, the book list and the single announcement. Grounding:
  25/25 entries ground once apostrophe/quote/dash folding is applied (all
  strict-checker flags were curly-vs-straight apostrophes; no hallucinated
  dates/numbers/names). Decision entry records the one deviation: NONE
  suppresses with no extractive fallback (a NONE-fallback would recreate
  the essays-that-motivated-F2 noise); extractive fallback stays for model
  unreachable/INSUFFICIENT/unparseable. Implemented: summary@2 prompt
  (evaluated wording), `timeline_entry_grounded` + `parse_summary_reply`
  (ungrounded entries dropped, cap 5), `story_summaries.timeline` column
  (idempotent ALTER, migration verified on a temp home), gist panel renders
  the timeline above the prose, `story_timeline` suppresses the extractive
  timeline whenever a model summary exists, stale revisions fall back.
  Tests: grounding/parse/storage-suppression units + e2e (single timeline,
  NONE suppression, correction hides stale). Full gates green (237 unit +
  57 e2e + 5 + 6), suite + check_packet pass.
- 2026-12-30 F3: "Passages it rests on" replaced by a quiet grounding
  line + small inline disclosure (option B). Prototyped A/B/C on live
  stories 906/680/1925/405 and one comparison, light+dark screenshots:
  A redundant and surfaces URL fragments from mined excerpts; C's
  quoted-span detection false-positived; B keeps the grounding signal and
  the audit trail without the noise. Citations stay stored for audit.
  gist_html/comparison_html render `.checked-line` + `cites-quiet`;
  corrupt/old rows degrade quietly; unit test + temp-home e2e. Full gates
  green (238 unit + 57 e2e), suite + check_packet pass.
- 2026-12-30 F4: story-brief proposal written
  (docs/proposals-story-brief-2026-12-30.md): the story page as our own
  brief (short version + what happened as the primary read, publisher
  prose in a disclosure, conditional grounded sections, meta panels tucked
  into one Reader-tools details), with per-section grounding rules, ranked
  small ideas (reading time, updated-since chip, TL;DR), and a mechanical
  F4a-F4f split. Proposal-only; implementation waits on owner review.
- 2026-12-30 F5: "Background from your feed" section. Deterministic: up
  to 3 older stored stories, same topic, different source, significance >
  0, not a duplicate/related version (same_event + model cluster excluded),
  ranked by title content-keyword overlap then significance; renders at >=
  2. Page section after Other sources; sheet + API payload carry
  background_html. No model call, no ranking change. Unit tests (ranking,
  all six exclusion classes, two-or-more rule) + e2e on /story and
  /api/story + temp-home check. Full gates green (240 unit + 58 e2e).
- 2026-12-30 F6: verbatim direct-quote extraction. extract_quotes(): up
  to 3 quoted spans (straight or curly), 40-220 chars inclusive, skipping
  URL/HTML residue, mostly-non-letter spans, duplicates and spans the
  gist already says; exact byte offsets so every quote re-verifies with
  validate_evidence. "Quotes" block with source attribution renders after
  the comparison panel; the API carries quotes_html + quotes (offsets);
  the sheet mirrors. No invented text: spans are copied verbatim.
  Unit tests (boundaries, residue, curly/dedupe/exclude/cap, escaping) +
  e2e + temp-home check. Full gates green (243 unit + 59 e2e).
- 2026-12-30 F8: story-page footer decluttered. Feedback, "Why this
  story?", Ask and Go deeper now live in one collapsed "Reader tools"
  disclosure at the end (page + sheet), so the story reads as a brief:
  gist -> quotes/timeline -> prose -> other sources/background -> actions
  -> tools. details/summary keeps it keyboard-accessible and JS-free for
  the disclosure itself. E2E order assertion (brief -> prose -> sources
  -> actions -> tools); sheet tail restructured (others before actions,
  tools details last, balanced tags for empty d.why, node-checked).
  Screenshots light/dark desktop + 390px mobile in
  docs/shots/story-tools/. Full gates green (244 unit + 60 e2e).
- 2026-12-30 F10: comparison evidence pinning. A stored comparison renders
  only while every cited member still verifies (present, same revision,
  excerpt re-verifiable at exact offsets against display_body); stale
  comparisons are hidden on the read path and dropped by a scheduler sweep
  so they re-qualify for regeneration. Decision entry records the choice
  over snapshotting. Unit test covers fresh/revision-bump/same-revision-
  overwrite/sweep. Full gates green (244 unit + 60 e2e).
- 2026-12-30 F11: abbreviation-safe sentence splitting. split_sentences
  consults abbreviation_period(): a period is not a sentence end when the
  word before it is an initial (single letter), a month/title/abbreviation
  (jan..dec, mr/mrs/ms/dr/etc), or a digit follows the space after it
  ("No. 5", "Jan. 24"). Decimals and URLs were already safe.
  sentence_grounded untouched; the existing guard/summary tests pass
  unchanged as the re-check. Unit cases: Jan. 24 / Dec. 9, U.S. officials,
  $1.2 million, Dr. Smith, e.g., No. 5, and the dangling "(Jan." regression.
  Full gates green (246 unit + 60 e2e).
- 2026-12-30 Owner request: added Phase R standing review tasks R1-R11
  (whole-system, security, UI/UX, code quality, story-page product,
  ops/perf, test coverage, privacy/trust, content, release/docs, idea sweep).
  Run at least one pass per session and record dated docs under
  `docs/reviews/` plus follow-up tasks.
- 2026-12-31 F12: story-page regression + screenshot pack. New e2e
  http_story_page_regression_pack seeds one fixture (gist, clustered
  comparison with an F10-valid citation, a verbatim quote span, dated
  sentences, two unclustered older background stories, and a
  description-only story) and asserts the full brief order
  gist < comparison < quotes < timeline < prose < other sources <
  background < actions < tools, that the quote and timeline content
  actually render, and that the description-only story carries no
  "publisher description only" notice. The corrected-story contract
  (minimal badge + prior-version disclosure, no explanation card) stays
  covered by the existing e2e. scripts/story_shots.sh seeds temp homes
  with the same fixture, serves them with the release binary and captures
  headless-Chrome shots into docs/shots/story-page/
  {light,dark}-{desktop,full,mobile-390}.png, refreshing the README
  docs/img/story-{light,dark}.png. docs/ui.md section 6 rewritten to the
  shipped order, section 8 gained the correction contract; README story
  bullet rewritten. Gates: fmt OK, clippy clean, 245 unit + 61 e2e +
  rest 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 F13: story-page idea backlog explored against the shipped page
  and the stored data (reads/feed_visit/story_revisions/figures). Wrote
  docs/story-page-backlog-2026-12-31.md: nine ideas with value, risk,
  grounding rule and eval/test plan each. Rejected TL;DR (deck already
  covers it), tone labels (pretends certainty without an eval), entity
  chips (no NER), key-numbers strip (duplicates figures), demoting the
  original link (trust contract), "what we still don't know" (deferred: no
  grounded signal yet). Promoted three into packets F14 (what changed since
  you last read, deterministic sentence diff), F15 (read next from the
  frozen visit) and F16 (reading time in the byline). Gates: fmt OK,
  clippy clean, 245 unit + 61 e2e + rest 0 fail, validate_build ok,
  check_packet pass.
- 2026-12-31 F14: "What changed since you last read". what_changed() diffs
  the reader's last-read body (reads.revision + story_revisions snapshot)
  against the current stored body at sentence granularity; every line is
  verbatim stored text, escaped (self-review caught unescaped external text
  before commit). what_changed_html() renders a compact "What changed"
  section above the prose: at most three added and three removed lines
  plus a "+N more" note, hidden when the reader is absent, current or the
  prior snapshot is gone. Unit covers hide cases, diff, cap and escaping;
  e2e drives the real server (section above prose, verbatim line, unread
  hides). Temp-home screenshot checked light. Gates: fmt OK, clippy clean,
  246 unit + 62 e2e + rest 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 F15: "Read next" from the frozen visit. read_next() walks the
  active feed_visit past the current story to the next story not read at
  its current revision (unread or read-at-older both count); navigation
  only, the visit is never recomposed (the e2e asserts the frozen ids are
  untouched after opening stories). One labelled "Read next:" link after
  the actions, escaped title, hidden outside the visit or when nothing
  unread follows. Unit covers no-visit, skip-read, last-in-visit,
  outside-visit and visit-untouched; e2e drives the real server.
  docs/ui.md section 6 gained the link. Gates: fmt OK, clippy clean,
  247 unit + 63 e2e + rest 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 F16: reading time in the byline. reading_time() estimates
  ~200 words per minute in whole minutes from the displayed body's word
  count, hidden under ~40 words so thin pages stay clean; deterministic,
  an estimate and never a claim about the reader. The byline carries it as
  one span after the timestamp. Unit (39/30/40/200/240/400/1400 words) +
  e2e (400 words renders "2 min", thin story carries none). docs/ui.md
  section 6 mentions it. Gates: fmt OK, clippy clean, 248 unit + 64 e2e +
  rest 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 improvements follow-up: client-side ask/research cancellation.
  The shipped bundle now carries real AbortController wiring (rbAbortAsk /
  rbAbortRes in 00-util.js): one in-flight ask and one research poll at a
  time, aborted by a new question, a new research run or a closed sheet;
  AbortError is swallowed instead of showing a false error. The server's
  bounded work is unchanged. Test asserts the wiring against the shipped
  bundle (the vacuous E02 pattern is gone); the item was removed from
  improvements.md Open. Gates: fmt OK, clippy clean, 249 unit + 64 e2e +
  rest 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 improvements follow-up: jobs.last_error diagnosis. The jobs
  table gains a `last_error` column (SCHEMA + idempotent migration
  `add_jobs_last_error_column`, wired into both migrate branches); every
  `fail_job` call site (12) now passes an honest reason, written on both
  re-queue and final failure. `rainbow health` prints, per kind that
  failed in the last 24h, the count and the newest recorded reason. Test
  `fail_job_records_the_reason_and_migrate_adds_the_column` covers
  requeue-with-reason, exhausted-attempts failure and the migration on an
  old jobs table; three existing fail_job call sites updated. Read-only
  live diagnosis: the 27 model-backed failures of 2026-12-30 exhausted
  attempts, and the recent ones fail fast (~4s per attempt), which points
  at model eviction returning an immediate error rather than the 120s curl
  timeout being too short; the new column will confirm the cause on the
  next failure. Item removed from improvements.md Open. Gates: fmt OK,
  clippy clean, 250 unit + 64 e2e + rest 0 fail, validate_build ok,
  check_packet pass.
- 2026-12-31 R1 follow-up F18: feed latency back within budget. Two fixes,
  both measured by scripts/perf_check.sh on the 512-story fixture:
  (1) G13's non-blocking accept polled every 25 ms while idle, so requests
  arriving during a sleep window waited up to 25 ms (story page 20.9 ms);
  the idle poll is now 1 ms (story 3.3 ms). (2) With head_refresh_secs=0
  every clean page-1 visit paid the full unseen ranking scan (feed 13.6 ms;
  ~40 ms at live scale); ensure_visit now compares a conservative
  fingerprint of every ordering input (stories count/id/revision/significance/
  published, reads, seen, cluster verdicts, preferences, feedback,
  experiments) against the fingerprint stored with the visit, and only runs
  the scan when something could have changed (feed 2.3 ms). S06 semantics
  are unchanged: any candidate change falls through to the scan, force
  always recomposes, and a mid-scan change can only cost one extra scan.
  Migration adds feed_visit.fingerprint; unit tests cover fingerprint
  sensitivity to all eight input classes and the gate behaviour (stable
  skip, new-story/read recompose, force, legacy empty fingerprint rescan);
  S06 and visit e2e tests pass. Item removed from improvements.md Open.
  Gates: fmt OK, clippy clean, 252 unit + 64 e2e + rest 0 fail,
  validate_build ok, check_packet pass.
- 2026-12-31 R1 follow-up F17: ingest hygiene stops revision storms. Three
  fixes. (a) Parse-time normalization in rainbow-extract (`normalize_feed_text`,
  applied to stored bodies and summaries in both the RSS and JSON feed
  branches): the Reddit/Lemmy "submitted by <user> to <c> N points | M
  comments" lead-in drops with its changing counts plus the bare link, and a
  bare "Comments" placeholder (HN/Lobsters link-only items) becomes empty —
  so volatile feed text no longer reaches storage (the R1 churn: 45 Lemmy
  stories revision > 5, 131 stories carrying body "Comments"). The render
  path (`readable_body`) now reuses the same shared functions, so display is
  unchanged and older rows keep rendering clean. (b) A revision regression
  guard in `insert_story`: a far-thinner incoming body (under THIN_BODY_CHARS
  160 and less than half the stored length) is feed degradation, not a
  correction — the stored substance and its summary win, no revision, no
  snapshot, corrected flag untouched (story 1741's 459-char-vs-"Comments"
  flip can no longer storm). Real corrections (at least half the old length,
  or either side under the thin line) still revise. (c) FTS indexes the kept
  text, not the rejected stub. Tests: 3 in rainbow-extract (volatile feed
  normalizes to byte-identical bodies across different counts; placeholder +
  look-alikes; end-to-end feed items store clean text), 2 in misc (thin stub
  cannot overwrite substance; real corrections/thin-to-substance/mild trim
  still revise), 1 on-disk e2e in ingest (three fetches with different vote
  counts -> one revision, zero snapshots, real text stored). Binary-level
  e2e on a temp home: seed 12 stories, /feed 200 in 15 ms, /story/1 200.
  Item removed from improvements.md Open. Gates: fmt OK, clippy clean, 255
  unit + 64 e2e + rest 0 fail, validate_build ok, check_packet pass. Live
  churn stops after the next deploy (release binary rebuilt, service not
  restarted).
- 2026-12-31 Ops follow-up: job retry backoff (from the R1 eviction pattern
  and the open worker-contract item). A failing job used to re-queue
  immediately, so a transient fault (a model eviction that answers in ~4 s)
  burned all three attempts within seconds and then sat `failed` for the
  rest of the day (dedupe blocks re-enqueue). Now `fail_job` records a
  `jobs.retry_after` window (60 s after the first failure, doubling per
  attempt, capped at 10 min) and `claim_job` only re-claims a queued job
  once that window passes, so a later attempt can land after the model is
  back. A graceful shutdown (`requeue_leases`) resets retry_after=0 so work
  resumes immediately on restart. New column via `add_jobs_retry_after_column`
  (SCHEMA + both migrate branches, idempotent). Tests: backoff schedule +
  claim gating across all three attempts, migration on an old jobs table,
  and the existing unknown-kind retry test updated to advance the clock past
  each window. Gates: fmt OK, clippy clean, 338 workspace tests 0 fail,
  validate_build ok, check_packet pass. Temp-home smoke: fresh schema has
  retry_after, doctor ok. Live service not restarted (release rebuilt); the
  backoff takes effect on the next deploy.
- 2026-12-31 Ops: `rainbow health` now splits the queued-job count with
  `backing_off=N` (queued jobs whose retry_after window has not passed), so
  an operator can tell a queue deliberately spacing out recent transient
  faults from one stuck or ready to run. E2E temp home: one future-retry job
  + one ready job -> `queued=2 backing_off=1`. Gates: fmt OK, clippy clean,
  338 tests 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 Sentence-citations data layer (proposal rollout tasks 1-4):
  `story_summaries` and `story_comparisons` gain a `sentence_citations`
  column (additive migration, no version bump; old rows keep `[]`). The write
  path now fills it: extractive gists and comparison lines bind each displayed
  sentence to its own validated passage index (exact by construction);
  model-written sentences bind only on unambiguous support (verbatim quoted
  span, shared number run, or >=2 shared content terms), else honest absence.
  The grounding guard, prompts, ranking and rendering are unchanged, so the
  columns stay dormant until the pressable UI (task 5, owner-gated). Tests:
  migration on old tables (idempotent, old rows `[]`), extractive 1:1 binding,
  conservative binding rules (quote/number/terms, single digits and single
  terms do not bind), per-line comparison binding. E2E: temp-home worker
  processed a summary job and stored exact sentence-to-passage bindings;
  live 2291-story DB copy migrated cleanly (columns added, stories intact,
  integrity ok, original untouched). Gates: fmt OK, clippy clean, 341 tests
  0 fail, validate_build ok, check_packet pass.
- 2026-12-31 UI audit correction: the open item "sheet gestures absent"
  was wrong. Swipe down, outside tap, left/right story navigation, Escape
  and the back button are all wired (35-sheet.js, 60-listeners.js) per
  ui.md §6. Added bundle test `ui_sheet_getting_back_gestures_are_in_the_bundle`
  pinning the wiring in the shipped bundle, and rewrote the improvements.md
  item to the verified state. One e2e flake noted: the welcome-pack server
  start timed out once under full-suite parallel load and passed on rerun
  (and in isolation); not reproducible, no code change. Gates: fmt OK,
  clippy clean, 342 tests 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 Docs audit: two stale open items verified and rewritten.
  (a) Image alt text: the generic "Story image" alt is already gone —
  omitted alt renders decorative `alt=""`, imported alt renders verbatim,
  video carries it as aria-label (media.rs, tested); publisher alt/caption
  flow through `rainbow media import [credit] [alt]`, and automatic image
  import stays out of scope by design (authorized media only), so no
  schema/import gap remains. (b) architecture.md drift: the nightly bullet
  claimed a weekly restore drill, but the daily timer script proves the
  backup restores on every run (`rainbow drill`, 14 newest kept) — text
  fixed; the repo-safety paragraph claimed a secret scanner that does not
  exist (no hook, no CI step) — rewritten to the real practice (staged-diff
  check, data-folder locality). Gates: fmt OK, clippy clean, 342 tests
  0 fail, validate_build ok, check_packet pass.
- 2026-12-31 Ops/simplification: model budget visibility and one limit
  parser. `task_daily_limit`/`task_budget_used` are now the single source
  for the `model.{task}.daily_limit` parse (four duplicate sites replaced:
  resolve_strategy, task_budget_remaining, figures_source,
  health_budget_issues). `rainbow health` gains a `model budgets today:
  task=used/limit` line (configured-or-used tasks only) next to the
  existing exhaustion warning, so headroom is visible before gists start
  falling back. Risk-5 diagnosis on the live DB (read-only): 715 summary
  jobs / 661 stories one day, 464 model + 193 extractive gists, budget
  fully spent; extractive gists are terminal for their revision (no
  upgrade path) — recorded as owner-decision item 6 with an upgrade-path
  proposal. New test for the helpers and the health line; e2e temp home:
  `model budgets today: summary=500/500` + exhaustion warning. Gates:
  fmt OK, clippy clean, 343 tests 0 fail, validate_build ok,
  check_packet pass.
- 2026-12-31 Worker reliability: per-kind job leases. The flat 60 s
  lease was shorter than a legitimate model run (one call allows 120 s
  curl time plus a 10 s model-name lookup), so slow runs outlived their
  own lease: the job was reclaimed and re-run (spending the model budget
  twice) and the original worker's commit was then rejected as stale,
  failing a job that had actually succeeded. `claim_job` now sets the
  lease from the kind's worst-case handler duration in the same atomic
  statement (model kinds 150 s, article 90 s, ingest 15 min, else 60 s);
  crash recovery unchanged (expired-lease reclaim, health flags past
  expiry + 120 s, shutdown requeue). architecture.md's "Workers renew
  the lease" sentence was drift (no renewal exists) and now describes
  the implemented policy; decisions.md entry added. New test
  `w05_lease_covers_the_kind_worst_case` pins the per-kind lengths;
  three existing lease-timing tests re-based (ping kind keeps the 60 s
  default; summary-kind timings moved past 250). E2E temp home: summary
  job done in one attempt, extractive gist written (thin-source and
  term-overlap guards confirmed working as designed). Gates: fmt OK,
  clippy clean, 344 tests 0 fail, validate_build ok, check_packet pass.
- 2026-12-31 Product/UX verification: the feed's "Previous/Next vs
  endless feed" open item was stale. Infinite scroll is fully
  implemented (`initInfiniteFeed` in 40-feed.js, wired in 70-init.js):
  IntersectionObserver sentinel fetches the next sealed page, appends
  cards with dedupe, bounded retry + retry control, seen-marking via
  /api/seen, and reading-position restore; Previous/Next links remain
  the no-JS fallback. Verified server-side on a temp home (page 1
  renders the `a.next` hook the JS consumes; the last page has none)
  and closed the improvements.md item. Pinned the hook in
  `t31_pager_has_previous_and_next_and_sheet_traps_focus` (the pager
  class and the JS selector) so the wiring cannot silently break.
  Gates: fmt OK, clippy clean, 344 tests 0 fail, validate_build ok,
  check_packet pass.
- 2026-12-31 Eval: gist budget vs. real demand
  (`docs/eval-gist-budget-2026-12-31.md`, read-only live DB). Feeds
  owner-decision item 6: the 500/day exhaustion was expansion-driven
  (12-30 roster expansion, 1010 stories ingested), not steady-state
  (eligible intake ~60-150/day vs cap 500). Significance-ordered
  enqueue put 95% of today's 195 extractive casualties on
  low-significance stories; eligible coverage is 99.5% (the 2 gaps are
  eviction fast-fails that re-queue tomorrow). Eval recommendation:
  option A (keep 500, no upgrade path) unless intake sustainably passes
  ~400/day. Owner-decision item 6 and improvements.md updated with the
  pointer; no code changed, so the cargo gates stand from the previous
  packet (344 tests 0 fail); validate_build ok, check_packet pass.
- 2026-12-31 Perf: story-page read paths (self-found). The story page
  walked the whole store per request. `background_for` got a
  SQL-filtered candidate query (topic/significance/published/source)
  plus a new `idx_stories_topic` index; `related_versions_same` got a
  persistent title-token index (`story_tokens`) whose >= 3-shared-token
  candidate set is a proven superset of the same-event rule, with
  model-judged partners resolved separately. Tokenizer moved to
  rainbow-core so store maintenance and the read path agree; index is
  kept current on upsert, backfilled transactionally on migrate, and
  rides the retention cascade. `rainbow bench` now times each
  story-page component. 5k fixture: /story/1 20.7 -> 3.3 ms,
  /api/story/1 21.3 -> 4.8 ms (10 ms budget); live-scale copy: story
  14.3 -> 4.3 ms. Five new tests; six raw-seed tests backfilled.
  Gates: fmt OK, clippy clean, 349 tests 0 fail, validate_build ok.
