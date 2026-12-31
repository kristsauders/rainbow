# Continuous-improvement backlog

Living backlog of improvements beyond the formal release registry
(`work.md` / `status.tsv`). Newest intent at the top of each section. Each
item is only "done" with the same closure evidence a packet needs: a fresh
self-review, the workspace gates, and an end-to-end check. Ranking, prompts
and thresholds are never changed here without an evaluation result and a
decision entry.

- 2026-12-31: the active implementation queue for all post-review findings,
  improvements, and feature proposals is
  `docs/build/task-queue-2026-12-31.md`. Worker progress goes in
  `docs/build/worker-notes.md`; A/B feature experiments use
  `docs/build/experiments.md` and `scripts/experiment_run.py`; the nudge
  prompt is in `docs/build/nudge-prompt.md`.

## Done

- 2026-12-30 Release/ops: `scripts/smoke_clean.sh` and
  `scripts/release_receipt.py` rerun clean (fmt, clippy, test,
  build-registry, clean-smoke, release-package all ok; receipt refreshed).
  Live health reviewed: 2,084 stories, 63/63 sources healthy, 0 queued/0
  leased jobs, 83 GB free; the one warning (25 failed jobs in 24h) is the
  already-triaged historical cluster/comparison failures. Follow-ups H7
  (broken-pipe-safe CLI output) and H8 (failed-job breakdown) queued.
- 2026-12-30 Docs: README source counts updated (45 -> 51 verified feeds)
  and the feed description now explains frozen visit pages, fresh-head
  reload, read-memory skipping and seen ranking. Open owner decisions
  collected in `docs/owner-decisions-2026-12-30.md` (significance scorer,
  LAN mutation auth T06, TTS, EarthSky splitting, Secure cookie option).
- 2026-12-30 Reliability/security: fixed `url_decode` panic when a `%`
  is followed by a multibyte UTF-8 character (str slicing at non-char
  boundaries); decodes bytes with an ASCII hex helper and adds test
  `url_decode_handles_multibyte_percent_without_panicking`. Follow-up review
  in `docs/reviews/followup-review-2026-12-30.md`; Phase H tasks H1-H6 added.
- 2026-12-30 Ingest: `collapse_feed_items` now keeps one story per link
  per feed pass and skips items without an http(s) link, logging a warning
  when a feed repeats or omits links; RSS empty-link test added. Gates
  green (193 unit + 41 e2e).
- 2026-12-30 Ingest (critical fix): story identity for Atom feeds came
  from the first `href` in the entry when `<link>` had no text. Chalkbeat's
  banner link keyed every article under two Google URLs: one story reached
  revision 1,376 and 8 MB of duplicated bodies were stored as revisions.
  `atom_entry_link` now reads real `<link>` elements only; content hrefs are
  never a story URL. Temp-home check against the live feed: 100 stories, 0
  Google rows. Live repair after a verified backup removed the two bogus
  rows (revisions 2,000 -> 562) and the next ingest stored 55 real Chalkbeat
  stories. Full review in `docs/reviews/full-review-2026-12-30.md`; 34 new
  tasks in Phase G.
- 2026-12-30 Sources: starter pack 45 -> 51 and live roster 58 -> 64.
  Six curl-probed and temp-home-ingested feeds added: BBC Health (49
  stories, 10 sig>0), KFF Health News (10/5), Math with Bad Drawings
  (10/3), Guardian Science (26/8), The Marginalian (20/12), Literary Hub
  (10/8). Rejected with evidence: Nature Medicine (8/0 sig>0), CDC
  Newsroom (26/2), Science News (20/2); probe rejects Guardian Health/Books
  (HTML), MAA/AMS (403), plus.maths/LiveScience/Public Domain Review
  (redirect), MedicalXpress (400), Eurekalert (404). Tests updated
  (`opml_roundtrip` 51 sources). Gates green (195 unit + 41 e2e).
- 2026-12-30 Process: added Phase R (R1-R11) standing review tasks to
  `docs/build/overnight-tasks.md`: whole-system, security, UI/UX, code
  quality, story-page product, operations/performance, test coverage,
  privacy/trust, content quality, release/docs, and an idea sweep. Each
  review leaves a dated note under `docs/reviews/` and opens concrete
  follow-up tasks.
- 2026-12-30 Owner story-page cleanup: removed the redundant
  "Correction: this story has been updated..." explanation card (the
  minimal `Corrected` badge, changed-since-read hint and collapsed
  "Previous version(s) preserved" details stay), and removed the obvious
  "Publisher description only..." notice from the story page, story sheet,
  API/page markup and CSS. Tests updated; full gates green (195 unit + 41
  e2e).
- 2026-12-30 Analysis: clustering audit (`docs/analysis-clustering-2026-12-30.md`)
  found 208 unjudged same-event loose-floor pairs in the top 250 (20/20
  sampled were same event) while the scheduler cap is 10/tick vs a 500/day
  budget - an evaluation + decision is queued before changing the cap.
  Synthesis quality spot-check (`docs/analysis-synthesis-quality-2026-12-30.md`)
  passed 20/20 gists and 20/20 comparison citations; queued two follow-ups
  (stale member evidence after a revision; Jan. abbreviation splitting).
- 2026-12-30 Reliability: non-test production code sweep found no
  unwrap/expect/panic in request, ingest, job, storage or render paths, but
  fixed a real panic in `rainbow-core::parse_date` for month-leading dates
  with fewer than 3 tokens (`May`, `Dec 2026`, `Mar,`), which could crash
  ingest on a malformed feed date. Regression test added; the retry-loop
  unreachable invariant now explains itself. Gates green (195 unit + 41
  e2e). Phase C queue complete.
- 2026-12-30 Config/docs: example and init template told new users
  `head_refresh_secs = 600` after the default changed to 0, omitted the
  figures model task, and didn't explain the local 500/day budget. Example
  now shows 0 with the reload semantics, documents all six tasks
  (ask/research/figures/summary/comparison/cluster) and 500/day vs code
  default 10, and notes that seen/gists/comparisons/clustering need no
  extra keys. Test checks example + template parse, defaults match,
  `scheduler_config` gives refresh 0 and all tasks are documented. Gates
  green (194 unit + 41 e2e).
- 2026-12-30 Performance/storage: added hot-query indexes
  `idx_assets_story(story_id,licensed)` (asset lookup 0.253 -> 0.005 ms on
  a synthetic 10k-asset store), `idx_jobs_kind_payload(kind,payload,status)`
  (job-active check 2.651 -> 0.003 ms on 20k jobs) and
  `idx_saved_at(saved_at DESC)` (saved list 0.064 -> 0.048 ms); migration
  test recreates them on an old DB and verifies the query plan. Live DB
  confirmed after deploy. Gates green (193 unit + 41 e2e).
- 2026-12-30 Operations/tests: worker lease/retry contract audited and
  documented (60s lease, atomic claim, 3 attempts, owner-checked commit and
  fail, failed job records done_at). New test
  `c4_stale_owner_cannot_fail_or_commit_a_reclaimed_job` covers reclaim,
  stale fail rejection and attempt exhaustion. Gates green (193 unit + 41
  e2e).
- 2026-12-30 Performance: added `rainbow bench [n]` and
  `scripts/perf_scale_check.sh` for a repeatable 5,000-story scale check.
  Baseline (5,012 stories, 10% same-event pairs): load_stories_learned_lite
  16.3 ms, unseen_stories+dedupe 24.0 ms, visit page-2 load 0.32 ms, first
  clean /feed 100.0 ms, steady /feed 29.8 ms, /feed?page=2 1.3 ms, /story/1
  43.5 ms. No optimization claimed. Gates green (191 unit + 41 e2e).
- 2026-12-30 Code health: visit/read/seen composition (read/seen maps,
  unseen ranking, active visit, page slicing, ensure_visit, anchor
  resolution) moved out of `main.rs` into `crates/rainbow-cli/src/visit.rs`
  with explicit imports; `main.rs` shrank 14889 -> 14760 lines (-129,
  visit.rs 143 lines). No behavior change; all existing S06/T03/e2e anchor
  and visit tests pass. Gates green (191 unit + 41 e2e).
- 2026-12-30 Reader resilience: infinite scroll now dedupes by story id,
  retries failed page fetches twice with backoff, then shows a focusable
  "Retry loading more" control; failed `/api/seen` posts are retried up to
  twice without blocking reading; `speechSynthesis` errors stop the listen
  panel. Test `b8_reader_resilience_handles_scroll_seen_and_speech_failures`;
  headless-Chrome fetch-block test recovered 20 -> 40 cards with 0
  duplicates. Gates green (191 unit + 41 e2e).
- 2026-12-30 Docs: sentence-level citation proposal written in
  `docs/proposals-sentence-citations-2026-12-30.md` (additive columns,
  parallel JSON mapping, conservative write mapping, fallback rendering,
  migration/test/rollout plan; not implemented). Phase B queue complete.
- 2026-12-30 Mobile UX: fixed the listening panel where wrapped sentence
  buttons overlapped because flex items could shrink; `.listen-seg` now
  uses `flex:0 0 auto`, top-aligned wrapping, `overflow-wrap:anywhere` and
  `height:auto`. Found by a 390px headless-Chrome audit on a temp copy of
  the live store (feed, story 598 with gist/comparison/figures, story
  sheet, listen panel): zero horizontal overflow, zero clipped text, no
  controls under 43px after the fix. CSS assertion added; screenshot in
  `/tmp/opencode/b6-listen-before.png`. Gates green (190 unit + 41 e2e).
- 2026-12-30 Sources UX: the add-source form now shows the server's real
  refusal reason (for example "private IP blocked") instead of a generic
  toast, and OPML import reports "Imported N source(s)" or "No new sources
  found in that file" and clears the file input. Tests:
  `b5_source_forms_surface_server_errors_and_import_counts` plus an expanded
  `/sources` guard e2e (body names the private-IP guard; page renders add
  form, OPML controls and health spans). Gates green (190 unit + 41 e2e).
- 2026-12-30 Search/saved fixes: a no-match query on a store with
  embeddings returned 20 junk stories from hashed-bucket collisions; the
  embedding fallback now keeps a hit only when the story actually contains
  a query term (live: nonsense -> 0 result(s), "quantum" -> 11). `/saved`
  no longer uses `load_stories()` (which drops significance-0 filler), so
  saved low-significance stories stay listed and counted in saved order.
  Tests: `http_search_zero_state_survives_embedding_fallback_collisions`,
  `http_saved_page_keeps_low_significance_stories`. Gates green (189 unit +
  41 e2e).
- 2026-12-30 Testing: committed `scripts/reading_flow_check.py`, a
  headless-Chrome CDP check for the reading flow. In a temp home with 55
  unique stories it verifies infinite scroll appends page 2 without
  navigation or duplicate ids, visible cards POST `/api/seen`, reload
  rotates a seen head below unseen stories, and saves desktop/mobile
  light/dark screenshots to `/tmp/opencode/reading-flow/`. Skips cleanly
  without Chrome or websockets. Run: `python3 scripts/reading_flow_check.py`.
  Observed: `cards 20 -> 40 after scroll, seen=20, dups=0, reload
  old_head_seen=yes, new_head_unseen=yes`. Gates green (189 unit + 39
  e2e).
- 2026-12-30 Accessibility/media: media assets now carry optional alt text
  (`rainbow media import <story_id> <url> [credit] [alt]`), stored in a new
  `assets.alt` column (idempotent migration for old DBs), rendered on images
  and as `aria-label` on video; omitted alt renders decorative `alt=""`
  instead of the generic "Story image". Contrast script passes all four
  themes; headless-Chrome check found no horizontal overflow and all
  controls >=44px at 200%-zoom width and 390px mobile across feed, story,
  settings and sources, with sensible Tab order. Gates green (189 unit +
  39 e2e).
- 2026-12-30 UX: story-sheet gestures now match the spec: swipe down at
  scroll top closes (with finger-follow feedback and reduced-motion
  respect), tapping the gutter outside the reader closes, and horizontal
  swipe moves to the previous/next feed card with history.replaceState.
  Fixed a real keyboard bug: Escape previously returned early whenever the
  sheet was open; it now closes the sheet before shortcut blocking. Unit
  assertions plus a headless-Chrome CDP check in a temp home covered
  Escape, outside tap, swipe-down, swipe next/previous and close back to
  /feed. Gates green (188 unit + 39 e2e).
- 2026-12-30 Processing: figure extraction now also rejects function-word
  units seen in a live sweep (`their`, `they`, `while`, `both`, `said`,
  `he'll`, `she'll`, `moves`, `bid`, `list`), with regression test
  `sweeping_stored_figure_sentences_filters_common_junk_units`. Live sample
  of 10 story pages dropped 34 -> 31 figure rows and no junk units remain.
  Phase A of the overnight queue is complete. Gates green (187 unit + 39
  e2e).
- 2026-12-30 Testing: real scheduled-backup e2e added
  (`cli_backup_script_real_archive_keeps_sidecar_pairs_and_drills`): runs
  `scripts/rainbow-scheduled-backup.sh` with the real binary in a temp home
  holding 14 old archive/sidecar pairs and a referenced asset, checks the
  new archive sidecar, 14/14 pair retention and `rainbow drill` output.
  Security regression coverage was audited and already present (endpoint
  redaction, one-time pairing reuse, cross-site refresh rejection, POST-only
  listen). Gates green (186 unit + 39 e2e).
- 2026-12-30 Testing: added HTTP e2e for `/api/seen` input handling:
  malformed JSON returns 400, unknown ids return 200 with `marked: 0` and
  store nothing, and mixed known/unknown ids store only existing stories
  (`http_seen_api_validates_input_and_ignores_unknown_ids`). Existing tests
  cover fresh-visit downgrade and reading-reset clearing. Gates green (186
  unit + 38 e2e).
- 2026-12-30 Operations/jobs: `fail_job` now records `done_at` when a job
  exhausts its attempts (it stayed NULL before), so health counts and job
  pruning use the real failure time. Triage of live failed jobs: the 20
  cluster failures predate the enqueue budget guard (they hit the old
  10/day cluster budget); comparison failures are thin-source abstentions
  (fewer than two >=160-char texts after the bounded article fetch). Live
  comparison queue progressed to 17 done / 13 stored comparisons after the
  whole-visit enqueue. Gates green (186 unit + 37 e2e).
- 2026-12-30 Coverage: comparison enqueue now scans the whole active visit
  instead of stopping at the first three pages, so clustered events lower
  in the feed get their "How coverage differs" note. Live check found 13
  token-eligible visit stories without comparisons; after deploy a refresh
  queued 10 jobs (previously 3). Unit test
  `s03_visit_comparisons_cover_whole_visit_beyond_first_pages`. Full gates
  green (186 unit + 37 e2e).
- 2026-12-30 Reading surface: story pages and the story sheet no longer
  repeat a timeline sentence as a figure. Figure extraction stays pure;
  the render helper drops any figure whose sentence is already shown in
  the timeline. Verified live on stories 906 (0 duplicate figures) and 208
  (5 timeline entries, 4 figures, 0 overlap). Test:
  `figures_do_not_repeat_timeline_sentences`. Gates green (185 unit + 37
  e2e).
- 2026-12-30 Reading flow: reload now gives a fresh head by default
  (`ingest.head_refresh_secs` default 0; any positive value restores a
  window), infinite scroll appends frozen-visit pages via an
  IntersectionObserver sentinel with the pager as no-JS fallback, visible
  cards (>=50% viewport) POST `/api/seen`, seen-but-unread stories rank
  below unseen stories while read revisions leave the head, and reading
  reset clears seen too. Story page/sheet order now puts gist, coverage
  comparison and timeline above the prose; gists also lead feed cards (320
  chars) and scheduler enqueues visible-story gists (30/tick) plus
  three-page comparison jobs (20/tick). Figures show their full verbatim
  source sentence (max 4) instead of bare number rows; weak units (months,
  weekdays, articles, ordinals) and letter-attached tokens (17th, MQ-9) are
  filtered from figures. Fresh-head dedupe and comparison enqueue now use
  title-token inverted indexes instead of repeated pair scans, keeping
  reloads fast at ~1.9k stories (live refresh 0.70s -> 0.06s). Audit in
  `docs/ui-audit-2026-12-30.md`; expanded overnight queue and keep-going
  guide in `docs/build/overnight-tasks.md`. Full gates green (184 unit +
  37 e2e).
- 2026-12-30 UX: Listen now shows the sentence script in a compact panel:
  the current sentence is marked with `aria-current` and accent styling,
  tapping a sentence jumps there, Stop cancels and saves the resume point,
  and the panel scrolls the active sentence into view. `speechSynthesis`
  remains the browser path (TTS install still deferred). Tests: extended
  e03 listen assertions and CSS checks; contrast script passes; full gates
  green (183 unit + 36 e2e).
- 2026-12-30 Security: Listen cache is POST-only now (GET /api/listen/<id>
  is 404; the client posts JSON with Origin enforcement and the cache write
  uses the same handler), and explicit GET /feed?refresh=1 rejects browsers
  sending Sec-Fetch-Site: cross-site while ordinary/missing headers still
  work. E2E covers same-origin POST, GET 404, cross-site POST, cross-site
  refresh 403 and normal refresh 302. Full gates green (183 unit + 36 e2e).
- 2026-12-30 Operations/jobs: job result writes and lease-checked
  completion are now one transaction per job kind (research, summary,
  comparison, cluster, article). A stale owner cannot overwrite results
  after another worker reclaims the lease; a failed write rolls back and
  leaves the job leased for retry. Article fetching was split into
  `fetch_article_text` + transactional result write. Test:
  `w05_stale_owner_result_write_is_rejected_and_error_rolls_back`. Full
  gates green (183 unit + 35 e2e).
- 2026-12-30 Product/UX: owner control over read memory. Settings now has a
  "Reading memory" row with Reset reading history, and the caught-up feed
  note offers "Show all stories again". POST /api/reading/reset clears
  `reads` and restarts the visit so every story is available again; e2e
  `http_reading_reset_clears_memory_and_restarts_fresh_head` covers mark,
  rotation, reset and return. Full gates green (182 unit + 35 e2e).
- 2026-12-30 Operations/backup: backups now include referenced media. `backup`
  publishes a verified SQLite snapshot plus a `<backup>.assets/` sidecar
  containing every referenced asset file, failing closed if one is missing;
  `restore` verifies the sidecar before touching live data and restores asset
  files with the DB; `drill <archive>` verifies the actual scheduled archive
  and compares restored story counts; the scheduled script drills the new
  archive and prunes old asset sidecars with their backups. Tests:
  `cli_backup_restore_and_drill_include_referenced_assets`, extended backup
  script retention test; full gates green (182 unit + 34 e2e).
- 2026-12-30 Product/UX: corrected stories a reader had opened now show
  "Changed since you read it" on the card meta line and story page (reads
  revision < current revision), while unread corrected stories keep the
  corrected marker; feeds, topics, search and saved pages pass the read
  state through `card_inner`. Touch targets raised to the documented 44 px
  minimum for inputs/selects/header selects, nav links, Index ghost actions,
  sheet close, citation/details summaries, other-source links and mobile
  controls. Tests: s06 read-memory assertions plus full gates; contrast
  script still passes.
- 2026-12-30 Security/ops: pairing codes are now one-time (redeeming
  revokes the code; reuse returns 403, e2e covered), session cookie is
  `SameSite=Strict`, and the urandom-failure token fallback hashes clock,
  pid and time through SHA-256 instead of zeroing half the buffer.
  Provider endpoint printing redacts userinfo credentials. Restore's
  pre-restore safety copy now uses SQLite's online backup API so WAL-only
  commits are included (e2e `cli_restore_pre_restore_copy_includes_wal_commits`).
  Full gates green (182 unit + 33 e2e).
- 2026-12-30 Feature S06: fresh head and read-aware visits. Opening a story
  records its revision in `reads`; `feed_visit` freezes one visit ordering;
  clean page-1 visits after the refresh window recompose excluding read
  current revisions (corrected revisions re-enter), later pages slice the same
  frozen ordering and never overlap, explicit refresh forces a new visit,
  scheduler no longer changes the head, anchors resolve in-visit or open the
  story page, and read memory cascades with retention. Also raised the live
  owner config daily model budget to 500/task (Qwen4 local). Tests: unit
  S06/t03/i06/x01 plus e2e http_read_memory_rotates_head_and_visit_pages_stay_frozen
  and head refresh; full gates green (182 unit + 32 e2e).
- 2026-12-30 Operations/docs: scheduled backup script now prunes on an
  EXIT trap (even after a failed backup/vacuum/drill, preserving the
  failure exit) and sorts by backup timestamp filename instead of mtime;
  e2e test `cli_backup_script_prunes_by_timestamp_and_runs_on_failure`
  proves 14-newest retention and retention-on-failure. Rewrote
  `config/rainbow.example.toml` to the real loader keys (no more draft
  storage/sqlite-unrelated keys); test `config_example_uses_only_known_keys`
  keeps it validating. Full gates green (181 unit + 31 e2e).
- 2026-12-30 Security: exact local-host parsing replaces prefix checks
  (`127.attacker.example`, `10.evil.com` etc. now 403; Host port and
  `[IPv6]` handled); POST Origin must match the full Host authority
  including port (cross-port origins rejected). Media CLI download now
  has `--max-filesize 20971520`; `/media/` streams re-encoded files in
  64 KiB chunks instead of reading the whole asset into memory. Tests:
  `i07_local_host_policy`, `http_host_header_enforced` (prefix host and
  cross-port Origin), existing X02 media e2e. Remaining security audit
  items (LAN API auth T06 owner decision, GET state mutations, pairing
  hardening, provider endpoint redaction) are recorded Open.
- 2026-12-30 Operations: hardened job claiming, disk guard and retention
  after the ops audit. `claim_job` now does one atomic
  `UPDATE ... RETURNING` so two workers cannot both claim the same job;
  new concurrent-claim test. Low-disk guard fails closed when `df` is
  unavailable; health reports unknown disk as an error and `maintain
  disk` says writes blocked; a low-disk ingest job is requeued instead of
  committed done (`cmd_ingest` returns whether it ran). Retention prune
  runs in one transaction, propagates errors (no more `last_auto_prune`
  timestamp on failure), cascades orphan `assets` rows and removes their
  re-encoded files after commit; tests force a failed prune to prove
  rollback and asset cascade. Full gates green (180 unit + 30 e2e).
- 2026-12-30 UI/trust: the story sheet now renders the same trust panels
  as the full story page. `/api/story` gained `notice`, `assets`,
  `gist_html` and `comparison_html` (the same server-rendered fragments
  the full page uses), so opening a story from the feed no longer hides
  correction warnings, media, "How coverage differs" or "The gist" behind
  the Full page link. Also fixed focus handling: Close/Escape/popstate
  restore the opener even after the sheet is removed; the help dialog
  traps Tab and restores its opener; background shortcuts are suppressed
  while a modal is open; nested sheet opens keep the original opener;
  removing a saved story updates the live saved count and empty state.
  Tests: extended `http_corrected_story_shows_notice_and_preserved_prior_version`,
  `http_comparison_panel_renders_with_linked_citations`,
  `http_thin_fixtures_get_no_gist_panel`, `http_saved_and_trends_api` and
  `u01_paragraphs_and_sheet_wiring`; node --check on ui.js; full gates
  green (178 unit + 30 e2e).
- 2026-12-30 Testing: committed e2e for the head refresh owner flow
  (http_head_refreshes_on_clean_visit_and_explicit_refresh). Drives the
  real HTTP server: a delivered head stays pinned while the refresh window
  is open, a clean visit after the window (backdated seal) picks up a
  newer story and re-seals byte-identically, and `/feed?refresh=1` forces
  an immediate recomposition with a 302 to `/feed`. Offline and
  deterministic. e2e 29 -> 30, workspace 178 unit unchanged.
- 2026-12-30 Backup: cut the online-copy chunk pause from 10 s to 1 ms.
  `cmd_backup`/`cmd_restore`/`run_drill` copied via rusqlite's backup API
  in 100-page chunks but slept 10 s between chunks, so a 12 MB database
  (2942 pages) took ~5 minutes of pure sleeping per copy and the drill
  (two copies) was killed after 5+ minutes mid-run. WAL lets the source
  keep serving during a copy, so a 1 ms yield is plenty. After: `drill`
  0.22 s keeping 1773 stories, `backup` 0.09 s with integrity_check ok.
  The first automatic backup (03:15 tonight) uses this binary. Decision
  entry in docs/decisions.md. Gates green (213 tests).
- 2026-12-30 Search: the semantic fallback scores the whole partition.
  `search_ranked` (used only when FTS returns nothing) took the first
  `cap*4` = 200 rows in index order, so once the embedding partition
  grew past 200 vectors it silently ignored the rest. The live store
  passed that point (561 visible-story vectors after a reindex refresh,
  up from a stale 173), so the fallback would have scored ~36% of the
  partition. Fixed to score the whole partition; a 20,000-row cap remains
  only as a pathological safety valve (newest story_ids win if it ever
  trips). Primary path untouched: eval_search still 14/14. New unit test
  pins the fix (match past the old slice found). Decision entry in
  docs/decisions.md. Deployed; /search and /feed 200. Gates green (213).
- 2026-12-30 Testing: committed e2e for the correction/revision trust
  path (http_corrected_story_shows_notice_and_preserved_prior_version):
  a revised story must show the "Correction:" notice and preserve the
  prior version's headline, never present old text as current. Complements
  the revision-creation unit tests by driving the real HTTP story page.
  Offline and deterministic. e2e 28 -> 29, workspace 211 -> 212.
- 2026-12-30 Processing: cleared one comment-junk article (story 494).
  Whole-system quality review of the 56 fetched article texts found
  exactly one real case: a Lemmy.world link post whose fetched "article"
  was the comment tree (people debating a Wikipedia typo), not the post.
  The extract min-quality gate (120 chars / 20 words) catches most
  community-page fetches (3 of 6 Lemmy attempts already failed honestly
  with "no clean article text found"), but comment prose passes it.
  Cleared story 494's cache to an honest failure row so the story page
  falls back to its publisher description and the drain skips it; the
  junk was not re-fetched. A keyword scan of all 56 articles flagged
  three more (BBC/BBC/CBS) but those are false positives ("gonna"/"damn"
  inside real news quotes, "op-ed" matching the OP marker). A general
  comment-detection guard was judged fragile and source-specific, and
  disproportionate for a single story with one Lemmy item left in the
  backlog; recorded as a watch item instead. No code changed.
- 2026-12-30 Testing: committed e2e for the `rainbow fetch-article`
  CLI (cli_fetch_article_refuses_guarded_idempotent_and_unknown):
  guarded refusal with recorded reason, idempotent short-circuit when a
  full article exists, unknown-story error. Offline and deterministic.
  e2e 27 -> 28, workspace 210 -> 211.
- 2026-12-30 Testing: committed e2e for the OPML export/import
  round-trip (cli_sources_opml_export_import_roundtrip). Guards source-
  list portability: export from one home, import into a fresh home,
  assert identical source lists. Deterministic and offline. e2e 26 ->
  27, workspace 209 -> 210.
- 2026-12-30 Testing: committed e2e for the retention CLI
  (cli_maintain_prune_removes_old_keeps_saved). Drives the real
  `rainbow maintain prune` through three cases: a saved old story
  (survives), an unsaved old story (pruned), a fresh story (survives).
  The unit tests covered the cascade function; this guards the command
  wiring. e2e 25 -> 26, workspace 208 -> 209.
- 2026-12-30 Testing: committed e2e for the backup/restore round-trip
  (cli_backup_restore_roundtrip_keeps_stories). Covers the real
  `rainbow backup` / `rainbow restore` CLI the scheduled script and
  disaster recovery use (the unit tests only covered the scratch drill):
  backup the seeded corpus, wipe the live stories, restore, assert every
  story returns. e2e 24 -> 25, workspace 207 -> 208.
- 2026-12-30 Testing: committed e2e for the article backlog drain
  (http_article_job_fetch_is_guarded_and_records_failure). The suite
  already covered research/summary/comparison/cluster jobs but not the
  new article kind. The test seeds a thin visible story with a loopback
  URL, enqueues the job via the CLI, drains it with `rainbow worker run`,
  and asserts the SSRF guard refused the fetch (empty body, failure
  reason) and the job committed. e2e 23 -> 24, workspace 206 -> 207.
- 2026-12-30 Processing: the article backlog drain excludes the synthetic
  Fixture Wire source. The first live drain queued 8 fixture stories with
  non-resolvable fixture.rainbow.local URLs that could only fail; the
  drain query now filters them out (same source-name filter the
  learning-yardstick comparison uses). Test updated so a fixture story
  outranking the real candidate is skipped. Gates: fmt/clippy clean, 206
  tests, validate_build ok, check_packet pass.
- 2026-12-30 Processing: article backlog drain for visible thin stories.
  Measured 711 thin stories, 678 never fetched (the per-ingest budget is
  first-come first-served per run); 125 visible (sig > 0) stories had no
  article and no retry path. The scheduler now enqueues up to
  `fetch.articles.backlog_per_tick` (default 5, 0 disables, gated by
  `fetch.articles.enabled`) article jobs per tick for thin visible
  untried stories, one guarded attempt each (failure rows record and
  exclude). Unit tests + temp-home e2e verify selection, budget,
  config, and the guarded-failure path. Decision entry in
  docs/decisions.md. Gates: fmt/clippy clean, 206 tests, validate_build
  ok, check_packet pass.
- 2026-12-30 Processing: extractive gists no longer open with glued
  feed furniture. Story 1578's gist started "Willis Student performance
  No year in education ..." (a period inside "Daniel J. Willis" split
  the sentence; the next segment began with the author surname plus a
  section heading). `opens_with_name_pile` demotes segments opening with
  two or more consecutive capitalised words; clean sentences lead, and
  the all-flagged fallback keeps the guard from ever emptying a gist.
  Regression test covers demotion, fallback, citation validation;
  story 1578 regenerated through the job path. Decision entry in
  docs/decisions.md. Gates: fmt/clippy clean, 203 tests, validate_build
  ok, check_packet pass.
- 2026-12-30 Sources: starter pack 43 -> 45 and live roster 55 -> 57
  real sources. Universe Today (astronomy: 200/29.7KB/20 fresh items,
  temp-home re-fetch stored 20, sig>0 5) and Healthcare Dive (health:
  200/9.9KB/10 items, escaped-HTML descriptions decode+strip to real
  teasers, temp-home re-fetch stored 10, sig>0 2). Both curl-probed
  and temp-home re-fetched per the acceptance rule, then added live
  (sources 57-58) and to the starter pack (general feeds). Rejected:
  Chalkbeat /rss/ (404), The 74 (dead host). Gates: fmt/clippy clean,
  202 tests, validate_build ok, check_packet pass.
- 2026-12-30 Sources: starter pack 37 -> 43, syncing the six general
  thin-topic feeds verified earlier the same day (London Math Society
  and Gödel's Lost Letter for math, STAT News and MedPage Today for
  health, EdSource for education, BBC Sport for sports). New installs
  get the same coverage the live feed has; owner-requested feeds (ny,
  sports-team, ham-radio, music) stay out of the public pack per the
  recorded decision. Test updated (count, per-feed presence, new
  topics); temp-home install + targeted re-fetch of the six stored 125
  stories matching live counts. Gates: fmt/clippy clean, 202 tests,
  validate_build ok, check_packet pass.
- 2026-12-30 Performance: feed first-delivery pages 388ms -> 129ms.
  `dedupe_versions`' O(n^2) pair loop re-tokenized both titles per
  comparison and built two HashSets per pair. `EventKeys` precomputes
  tokens + normalized source once per story; `same_event_keys` applies
  the identical rule and `same_event` delegates to it (one rule);
  dedupe semantics unchanged (kept-set + cached model verdicts). All
  202 tests pass. Sealed pages stay at 1.5ms; the remaining one-time
  cost is per-pair set intersections, acceptable on the threaded
  server. Gates: fmt/clippy clean, 202 tests, validate_build ok,
  check_packet pass.
- 2026-12-30 Performance: topic pages 1.9s -> 13ms. The learned-order
  sort comparators called `topic_delta_live` per comparison (a few DB
  queries each), so a 1.6k-story store paid ~34k queries per
  `/feed?topic=` page. `topic_deltas()` computes the delta per distinct
  topic once; `load_stories_learned`, `load_stories_learned_lite`
  (5+ callers incl. head-refresh paths) and `topic_feed_html` read the
  map. Ordering unchanged; unit test pins delta-map equivalence and
  that learned order honours explicit preferences. Measured after
  deploy: topic pages 13-16ms (was ~1.9s). Gates: fmt/clippy clean,
  202 tests, validate_build ok, check_packet pass.
- 2026-12-30 Processing: feed titles decoded at ingest. Three stored
  titles carried raw HTML entities (MIT-TR's `&#8217;`) and rendered as
  literal "&#8217;" through esc(): the RSS path decoded body and
  summary but took the title raw. The RSS title now goes through
  `plain_text` (decode + strip markup); JSON-feed titles stay raw
  (plain text by spec). Unit test covers decode, markup strip, JSON
  control. Live repair: titles decoded + full `stories_fts` rebuild
  (1597 = 1597), MATCH integrity and the known eval query verified.
  URLs with `&amp;`: zero live exposure, no change. Gates: fmt/clippy
  clean, 201 tests, validate_build ok, check_packet pass.
- 2026-12-30 Ingest: explicit `rainbow ingest <url>` now attributes
  stories to the registered source. The explicit-URL path hardcoded
  source=URL and topic="world", bypassing the sources lookup the
  scheduler path uses; Gödel's Lost Letter stories landed under the
  feed URL in topic world (found while verifying the new source).
  `source_identity` resolves name/topic from the sources table, with
  the bare-URL/world fallback kept for unregistered URLs; unit test
  covers both paths. Live data repaired (10 stories, source/topic not
  in FTS so no reindex); zero URL-as-source stories remain. Gates:
  fmt/clippy clean, 200 tests, validate_build ok, check_packet pass.
- 2026-12-30 Processing: figure extraction skips labeled DOI citations.
  The last figures-quality remainder (improvements.md ## Open): a clean
  "10.1095" DOI prefix passes the value-shape check, so labeled citations
  ("doi:10.1095/bmj", "https://doi.org/10.1038/...") would render as junk
  figures with citation fragments as units. `is_doi_citation` in
  rainbow-enrich skips any sentence with an explicit DOI marker (bare
  "doi"/"dois", "doi:" prefix, "doi.org" in a word); surnames ("Doig")
  and bare DOI-looking measurements keep their figures. Measured the same
  day: zero DOI-ish text in the live store, so this is a preemptive guard
  for science full-text sources. Regression test covers all three shapes;
  decision entry in docs/decisions.md. Gates: fmt/clippy clean, 199 tests,
  validate_build ok, check_packet pass.
- 2026-12-30 Processing: article extraction drops publisher-furniture
  paragraphs. Model-vs-cleaner evaluation (docs/eval-boilerplate-2026-12-30.md,
  scripts/eval_boilerplate_model.py) measured the already-loaded model
  against the deterministic cleaner on 378 paragraphs from 15 fetched
  articles: 48 model flags the cleaner kept. A scan of all 38 fetched
  articles confirmed six furniture shapes hit only boilerplate (20
  paragraphs, 8 articles, zero prose hits): social-follow prompts,
  "video, <timecode>" player captions, ", external for more news"
  site-nav lines, content warnings, "additional reporting:" credits,
  and "latest ... news & headlines" local blocks. All six wired into
  `is_boilerplate_paragraph` with prose controls (unit test
  t07_article_extraction_drops_publisher_furniture_paragraphs); eval
  re-run moved 16 paragraphs from new-flag to agree (agree 325 -> 341,
  new-flag 48 -> 34, false-pos 5 -> 3, the two former false-positives
  being site-nav/social lines the cleaner now catches). The remaining
  34 flags are caption/headline shapes with no safe deterministic rule;
  the model also over-flagged 3 prose-like paragraphs, so a model pass
  stays a guarded candidate (decision entry in docs/decisions.md).
  Live remediation: article caches for 11/13/177/178/256/522/523/812
  cleared and re-fetched through the new cleaner; seven came back with
  the furniture gone (522's photo caption remains, the class-2 limit).
  812's CBS video page yields only the nav block the cleaner now drops,
  so its full-text fetch honestly fails and the story falls back to its
  clean feed body (failure recorded in article_texts, display unaffected
  because `article_body` filters empty rows). Gates: fmt/clippy
  clean, 198 tests, validate_build ok, check_packet pass.
- 2026-12-30 Processing: article extraction drops credit boilerplate
  paragraphs. Full-text fetches leaked page chrome into stored article
  text and gists: a doubled AP byline (story 505's gist opened "Yana
  Bzot, Associated Press Yana Bzot, Associated Press" — PBS renders the
  author link's unhyphenated and hyphenated variants in one <p>), five
  identical "A daily update by email..." signup lines (EarthSky
  741-745), and a "(file photo)" caption (523). `is_boilerplate_paragraph`
  in rainbow-extract drops: signup tokens (+ "update by email"),
  "(file photo)" captions, and paragraphs that are the same >= 3-word
  phrase back-to-back. Prose stays: single agency mentions in leads and
  ordinary repetition never trip the checks (tested). 1 new unit test
  covering all three shapes + controls; gates green (197, fmt/clippy
  -D warnings clean, validate_build ok, check_packet pass). Live
  remediation: affected stories' article caches cleared and re-fetched
  through the new cleaner; gist regenerated.
- 2026-12-30 Processing: capped bodies end at sentence boundaries. The
  8000-char ingest cap was a bare char cut, so every capped story ended
  mid-clause (29 live stories, e.g. EarthSky 742 ended "...the 3rd of 4
  supermoon"; EdSource long-form ended mid-word). Both extract cap paths
  (RSS body_text, JSON content) now use the existing sentence-aware
  `truncate_lead`: cut at the last sentence boundary at or below the cap,
  word-boundary fallback with a truncation mark when no boundary exists.
  Cap unchanged; bodies under the cap untouched. Verified through the
  real ingest path in a temp home (EdSource re-fetch: three capped bodies
  now end "...she said.", "...public schools.", "...through November.").
  i02 cap test updated (no-boundary run keeps cap + mark) and extended
  with a whole-sentence case. Gates green (196, fmt/clippy -D warnings
  clean, validate_build ok, check_packet pass). Existing live bodies
  refresh when their feeds next change (revision bump).
- 2026-12-30 Search: /search ranks FTS matches with bm25. A live search
  for "google ai code theft" returned the twenty oldest stories matching
  any single word ("Four predictions for cybersecurity in 2027" first);
  the Gemini breach stories — the actual answers — never appeared.
  `search_fts` joined terms with OR and issued no ORDER BY, so LIMIT 20
  kept the first twenty index hits in scan order, not the best twenty.
  Measured with a pinned 14-question set (scripts/eval_search.py,
  docs/eval-search-2026-12-30.md): current 0/14 top-1/3/5 (no legitimate
  answer in the top five for any question); bm25-ranked OR 14/14; the
  AND-first variant tied it, so the minimal one-clause change shipped
  (decision entry in docs/decisions.md). Terms unchanged (bm25's idf
  weighting suppresses stopwords, verified). 1 new unit test pins
  multi-term ranking (all-terms story outranks a common-word story
  inserted first); the two existing single-term tests keep passing.
  Gates green (167 unit + 23 e2e + 3 core + 2 = 195, fmt/clippy
  -D warnings clean, validate_build ok, check_packet pass).
  Addendum (same day): live check after deploy found the handler's
  id-to-story map still built from the feed-display pool (`load_stories`
  drops significance-0 filler), so bm25-ranked truth was deleted before
  rendering — live output matched the modelled "D" variant (7/14). Fixed
  with `stories_for_ranked_ids` (full pool, `load_stories_sorted`),
  measured E variant 14/14 (second decision entry). 1 new unit test;
  gates green (168 unit + 23 e2e + 3 core + 2 = 196).
- 2026-12-30 Ask: searches the full story pool, ranks on content
  keywords. `ask()` answered "what happened with the Google AI model
  theft" with an unrelated AI book review: it inherited the feed-display
  pool (`feed_order_with` drops significance-0 stories once >= 5
  substantive ones exist — the Gemini breach stories score 0 and were
  never candidates) and ranked with stopwords ("with" matches nearly
  every story, letting high-significance distractors win). Measured with
  a pinned 14-question set (scripts/eval_ask.py,
  docs/eval-ask-2026-12-30.md): current 7/14 top-1, full pool 14/14,
  full pool + stopword filter 14/14. Shipped the latter (decision entry
  in docs/decisions.md): `content_keywords()` added in rainbow-core
  (keywords minus a 77-word English stopword list, mirroring the eval
  script), `ask()` uses it with `load_stories_sorted`. Search,
  embeddings and feed ordering keep their behaviour (they would need
  their own evaluation). Significance still breaks equal-score ties.
  2 new unit tests (stopword filter incl. keywords() unchanged,
  full-pool regression with a significance-0 true answer among 6
  substantive distractors); gates green (166 unit + 23 e2e + 3 core + 2
  = 194, fmt/clippy -D warnings clean, validate_build ok, check_packet
  pass). Live-verified: the question now answers with the breach story
  (640) and related citations (997, 519).
- 2026-12-30 Ingest: navigational "Read more" labels drop at parse time.
  EarthSky digest items carry related-link labels two ways: anchor text
  ("…<a>Read more: Spica, the bright beacon of Virgo</a>…", the
  "Visible planets" item had 15) and a label paragraph followed by a
  lone-anchor headline paragraph ("<p>Read more:</p><p><a>Why is
  Venus so bright?</a></p>"). Both rendered literally in stored bodies.
  `strip_read_more_anchors` removes `<a>` elements whose anchor text
  starts with "read more" (whole elements only; prose containing the
  words, ordinary links and unclosed anchors stay);
  `strip_read_more_label_blocks` removes "Read more:" label paragraphs
  and the lone-anchor paragraph after them (a lone-anchor paragraph
  without a label stays). Both run in `parse_feed` before field
  extraction (RSS + JSON Feed, body and summary) and in
  `extract_article` before paragraph extraction. Verified with the real
  EarthSky feed through the ingest path in a temp home: both digest
  stories store clean, prose intact. 1 new unit test (inline anchor,
  summary, ordinary link, unclosed anchor, label+headline shape,
  unlabelled lone-anchor control); gates green (165 unit + 23 e2e + 2
  core = 192, fmt/clippy -D warnings clean, validate_build ok,
  check_packet pass). Existing live bodies refresh when the scheduler
  next ingests the feed (revision bump).
- 2026-12-30 Display: trailing link labels drop from the end of bodies.
  A whole-store scan for uncovered trailer shapes found Chalkbeat's
  "Click here to continue reading." (437), Spin's "To see our running
  list ..., click here." pointers (7) and EarthSky's "Read more:
  <headline>" related-link labels (742's chain merges into its "Source:"
  sentence and already dropped with it). After the provenance loop,
  `readable_body` now pops trailing sentences from the end that start
  with "Read more:" or end with "click here"; a label mid-body is real
  instruction and stays. Whole-store simulation: exactly the 9 label-
  carrying stories change; deployed and live-verified (437/1312/1321
  clean). 1 new unit test (chalkbeat, spin, label chain, mid-body kept,
  prose control); gates green (164 unit + 23 e2e + 2 core = 191,
  fmt/clippy -D warnings clean, validate_build ok, check_packet pass).
- 2026-12-30 Display: HTML attribute dumps no longer leak into prose,
  figures or timeline. The body cleaner only knew `data-<name>="…"` runs;
  Hechinger Report leaks whole `<img>` tag dumps between caption text and
  the next paragraph (`data-large-file="…" src="…" alt="" class="…"
  srcset="…"`, 8 stories, two truncated mid-value by the 8000-char fetch
  cap), which rendered as literal `srcset=&quot;https://…` junk and fed
  two garbage figures ("119670" from a wp-image class, a "srcset=…"
  unit). `strip_attr_residue` is now fragment-based: an optional opening
  quote, one or more `name="value"` runs (19 known media attributes or
  any `data-*`), an optional `/>`, replaced by one separating space; a
  `name="` with no closing quote is truncated and drops to end of
  string; quote-only `" />` drops too. Prose quotes, bare "srcset"
  mentions and angle brackets are untouched (the `="` check after each
  name prevents prefix collisions; srcset is ordered before src).
  Whole-store simulation: exactly the 10 dump-carrying stories change
  (8 Hechinger + 2 MIT TR data- runs already covered), all clean, no
  residue, no over-strip; deployed and live-verified (754/757/760/751/
  752/756/758/759 clean, prose intact, 754's "119670" figure gone, home
  200). 1 new unit test (dump, multi-attribute, truncated, quote-only,
  prose controls); gates green (163 unit + 23 e2e + 2 core = 190,
  fmt/clippy -D warnings clean, validate_build ok, check_packet pass).
  Display-only: stored bodies, grounding and thresholds untouched.
- 2026-12-30 Display: trailing feed boilerplate drops from prose,
  figures and timeline. A fresh render-quality scan of the newest 120
  stories (plus a whole-store sweep) found three residue patterns that
  rendered literally: the WordPress/Feedburner publisher credit "The
  post <title> appeared first on <site>." (104 stories, all at the body
  end; 95 "The post", 9 "The article", 31 behind an HN-style "— Read the
  rest" label), Slashdot's "Read more of this story at <site>." trailer
  (15 stories), and the credit leaking into derived surfaces: a figure
  whose source sentence was the credit (value "2027", label "appeared")
  and a timeline entry mined from the credit's repeated title year.
  Fix: `strip_trailing_publisher_credit` and `strip_trailing_read_more_at`
  drop the trailing region whole (lead-in, label, separator) only when it
  truly ends the body and the site part is a plain name (no sentence
  terminator, <= 60 chars), so mid-body mentions stay; both also run
  before figure and timeline extraction. `split_sentences` now keeps a
  closing quote glued to a terminator with its sentence ("...battleship.'")
  instead of orphaning it. Verified against the live store before wiring:
  104/104 credits and 15/15 trailers strip cleanly with zero control
  false-positives, no story empties out; deployed and live-checked (471/
  821/120/822/1082 clean, 986/987/991 clean, prose intact, 471's bogus
  "2027" timeline gone). 4 new unit tests (drop variants, case
  insensitivity, mid-body kept, non-trailing kept, timeline credit
  regression); gates green (162 unit + 23 e2e + 2 core = 189, fmt/clippy
  -D warnings clean, validate_build ok, check_packet pass). Display-only:
  stored bodies, grounding checks and the thin-body gates are untouched.
- 2026-12-30 Scheduler: the cluster-enqueue path no longer queues jobs
  that could only fail. `enqueue_cluster_judgments` checked the cluster
  strategy but not the remaining daily budget; a cluster verdict has no
  extractive fallback, so every job run with a spent budget failed after
  MAX_JOB_ATTEMPTS. Live damage: the 18:16 UTC tick spent the 10/10
  cluster budget, then the 18:41 and 19:20 ticks each queued 10 more
  doomed jobs — 20 failed cluster jobs and a misleading "21 job(s) failed
  in the last 24h" health warning. The enqueue now peeks at the remaining
  budget (new read-only `task_budget_remaining`, charges nothing) and
  skips the batch when it is spent or shrinks it to what the budget can
  serve. Skipped pairs are not marked failed: they stay candidates and
  are picked up when the budget refreshes at the UTC day boundary. The
  core moved to `enqueue_cluster_judgments_with(conn, cap, entries,
  now_ts)` for testability; the wrapper keeps the scheduler call site and
  stamps one `now_ts` for candidate scan and job rows. Verified live: the
  14:52:22 tick with the budget spent logged `cluster_jobs=0` and created
  no new failed jobs (the 20 pre-fix failures age out of the 24h window
  on their own). 1 new unit test (fresh enqueues all, spent enqueues none
  and leaves pairs as candidates, partial caps at the remaining units);
  gates green (160 unit + 23 e2e + 2 core, fmt/clippy clean, validate_build
  ok). Not a ranking/threshold/prompt change: the budget limit is
  unchanged, the scheduler now just respects it at enqueue time.
- 2026-12-30 Figures: figure values must have a number shape. The digit
  extractor yielded figures from DOI fragments (".1095"), joined decimals
  ("1.553.09"), URL-encoded blobs and scraped currency noise ("$222$",
  "$1$", "1.40$$") — 32 of 2440 live values were odd shapes.
  `extract_figures` now requires a number shape (optional `$` prefix, `%`
  suffix, digits with at most one interior dot, never leading/trailing)
  and keeps scanning the sentence past a malformed token, so a real figure
  later in the sentence still renders. Verified live: 0 odd-shape values
  remain, figure count 2440 -> 2420 (only junk sentences with no valid
  figure dropped; story 486's URL blob replaced by its real "14 feet"
  figure), legitimate shapes ("$1.2", "40", "0.4%", "2026") untouched.
  1 new unit test; gates green (159 unit + 23 e2e + 2 core, fmt/clippy
  clean, validate_build ok).
- 2026-12-30 Figures: provenance/citation sentences no longer yield
  figures, and sentence periods no longer stick to figure values.
  `figures_for_story` extracts from the raw stored body, so an EarthSky
  "Source: Detection of CH 2 NH …" citation line both became a bogus
  "2 NH" figure and had its whole citation quoted in the figure's
  screen-reader source sentence. `is_boilerplate` in rainbow-enrich now
  also skips sentences starting with "source:" or "from … via" (the same
  provenance rule the display filter uses, so figures and prose stay
  consistent; sentences stay verbatim substrings, so the e05 guard
  holds). And a sentence period after a number is punctuation, not part
  of the value ("met in 2024." yields 2024, not "2024." — live examples
  "11.", "2027.", "30." existed). Verified live: 741/748 citation-source
  figures gone, whole-store figure values 0 trailing-dot, total figure
  count 2442 -> 2440 (only the two citation figures dropped, legitimate
  figures kept). 1 new unit test; gates green (158 unit + 23 e2e + 2
  core, fmt/clippy clean, validate_build ok).
- 2026-12-30 Processing: the trailing feed-placeholder variants are gone
  (the cousins of the bare-"Comments" fix, each with its own false-positive
  review). `readable_body` now: (a) drops a Politico video item's whole
  "<title> lead image" body/summary (the item title plus an image caption,
  no article text) by exact title match, so the 11 affected stories render
  the clean link-only state and their bogus "2028"/G20 figures and timeline
  entries stop (a new `placeholder_only` gate keeps figures/timeline off
  placeholder-only stories); (b) strips a trailing standalone "Disqus
  comments" (4 Lemmy image posts) or "Read full article Comments" (20 Ars
  Technica) link label, keeping the real content; a run preceded by an
  attached word ("...about the Disqus comments") or a bare "Comments" not
  after a complete sentence is kept; (c) drops the www.-form boilerplate URL
  after the submitted-by lead-in like the http form (4 Lemmy image posts),
  captions survive. The Lobsters text post that ended in a bare "Comments"
  (story 376) keeps its post. Live: all 36 affected pages render 0 junk
  signals, whole-store sweep 1378 stories 0 junk anywhere, the only newly
  empty prose is the expected placeholder set, legitimate "comments" prose
  untouched. 4 new unit tests; gates green (156 unit + 23 e2e + 2 core,
  fmt/clippy clean, validate_build ok).
- 2026-12-30 Processing: content after a link-style "Source: <url>" credit
  is no longer lost. `split_sentences` only breaks on . ! ?, so a Lemmy body
  of "Source: archive.org/… For those unfamiliar …" (no terminator after the
  URL) was one "sentence" starting with "Source:" and the provenance filter
  dropped it whole, emptying the story (953). The filter now drops only the
  credit prefix when a URL-like token follows "Source:" and a substantial
  clause (>=20 chars) follows it; a prose citation ("Source: Paper Title Via
  Journal") still drops whole. Live: 953 renders its commentary, the three
  prose-citation stories (741/748/906) still drop their citations from the
  prose. 1 new unit test; gates green (157 unit + 23 e2e + 2 core).
- 2026-12-30 Processing: the bare "Comments" feed placeholder no longer
  renders as junk prose. Hacker News and Lobsters describe a link submission
  with a placeholder description (`<a href="…discussion">Comments</a>`);
  strip_tags reduced it to the lone word "Comments", which the story page
  showed as body text right above the "Open original" button (and the card
  used as its lede). 80 live stories were affected (59 HN + 21 Lobsters).
  Fix: `readable_body` now treats a body that is exactly "Comments"
  (case-insensitive, trimmed) as empty, so those stories render the clean
  link-only state (description note + "Open original"). Display-time and
  exact-match, so it fixes every existing story without a re-ingest, and
  legitimate prose that merely contains the word is untouched (regression
  test covers the false-positive guard). Verified live: all 80 affected story
  pages render clean, 0 feed cards show a "Comments" lede, and stories whose
  bodies legitimately contain "comments" still render. Trailing-placeholder
  variants (a real body ending in "… Comments", Politico's "… lead image"
  video captions) are separate, riskier patterns left in ## Open. Gates:
  fmt/clippy clean, 152 unit + 23 e2e + 2 core, validate_build ok.
  check_packet.sh not applicable (processing item, not a work.md packet).
- 2026-12-30 Telemetry: fetch failures now say what actually failed.
  `FetchError::Http` displayed as "curl exit {code}", so a server answering
  HTTP 503 was logged as the impossible "curl exit 503" (seen live on
  Lemmy.world, which rate-limits with intermittent 503s), and genuine curl
  process exits were indistinguishable from HTTP statuses. Split the variant:
  `CurlExit(code)` for process failures (DNS, TLS, size cap), `Http(status)`
  for server statuses, which now reads "HTTP {code}". Display-only change;
  health checks compare last_status against ok/not-modified and never parse
  the message, and no code pattern-matched the old string. Unit test asserts
  both renderings. Gates: fmt/clippy clean, 151 unit + 23 e2e + 2 core,
  validate_build ok. check_packet.sh not applicable (telemetry item, not a
  work.md packet).
- 2026-12-30 Processing: feed items with embedded inline `<script>`/`<style>`
  (chart widgets, trackers) no longer leak JavaScript into stored bodies.
  Root cause: `parse_feed` ran `strip_tags`, which removes tag brackets but
  keeps the text between them, so a feed body embedding a full page or a
  Datawrapper-style chart widget stored the JS as prose (live story 753,
  Hechinger "College Closure Tracker", carried ~1.7 KB of chart code after
  the article text). Fix: strip `script`/`style`/`noscript`/`svg` blocks from
  each feed item before any field extraction — a new `strip_non_text_blocks`
  helper in rainbow-extract, shared with `extract_article`, which already did
  this for fetched pages. Covers content:encoded, content, description,
  summary and the JSON Feed `content_html` path. Verified: unit test (RSS
  CDATA, description fallback, JSON content_html); temp-home e2e ingesting
  the real Hechinger feed stored 0 JS signals with prose intact; deployed and
  the live 753 re-ingested clean (6628 -> 4669 chars, corrected, revision 2),
  whole-store rescan 0 JS-contaminated bodies, live /story/753 renders clean.
  Gates: fmt/clippy clean, 151 unit + 23 e2e, validate_build ok.
- 2026-12-30 Link-only posts: evaluated ingest-time fetch of their embedded
  links; decided NOT to wire it. A fresh count of the live store (100
  Lemmy.world stories) shows only 22 are pure links (boilerplate + URL, no
  prose) and all 22 sit in the `community` topic; 27 more are image/meme posts
  with no URL at all. A probe with Rainbow's own UA and guards returned
  article text for only ~40% of a representative sample (AP, NYT and Techspot
  403 the non-browser UA, Wikipedia is over the 1 MB cap, a Lemmy-to-Lemmy
  link returns Lemmy boilerplate, and the successes include satire and a
  personal blog), and 5 of the 22 point at hosts that are already sources
  (duplicate or blocked). The readability fix (43085ed) already renders a
  link-only post as clean prose plus an "Open original" button, which is the
  honest zero-fetch behaviour. Evaluation: docs/eval-link-fetch-2026-12-30.md;
  decision entry in docs/decisions.md. No code change; gates re-run green.
- 2026-12-30 Job queue: stop re-enqueueing failed payloads (cooldown). The
  scheduler's enqueue paths (head/saved summaries, comparisons, cluster
  judgments) skipped a payload only when it already had a queued/leased job,
  so a payload whose job had failed (for example the daily model budget spent)
  became a candidate again next tick and cycled: re-enqueue, three attempts,
  fail again. Live evidence 2026-12-30: ten cluster jobs failed on budget
  exhaustion and the same pair keys came back every tick. Fix: a shared
  `job_active_or_failed_today` check (and the cluster candidate set) now also
  skips a payload whose job failed within the current budget day, mirroring
  `claim_budget`'s UTC day boundary, so a failed payload waits until the
  budget refreshes instead of churning. With the earlier jobs prune (fabad18)
  the table stays bounded and quiet. 2 unit tests; gates green (150 unit + 23
  e2e, fmt/clippy clean, validate ok).
- 2026-12-30 Reading surface: HTML attribute residue stripped from display.
  A few content streams leak `data-<name>="..."` runs as plain text between
  sentences (MIT Tech Review `data-chronoton-*`, image `data-large-file`),
  which rendered as junk in ~10 stories' prose and, worse, as bogus figure
  values. `strip_attr_residue` now cleans the body in `readable_body`
  (prose + deck), `figures_for_story` (extractive + model grounding) and
  `timeline_html`. The pattern (a `data-` run at a word boundary with a
  quoted value) never occurs in legitimate prose, so it is safe; unquoted
  values are left alone. `display_body` untouched (grounding/thin checks rely
  on its exact text). Verified live: stories 85/208/751/753 render 0 junk
  fragments and keep their legitimate figures (80%, 2%, 2050, 0.4%, 2 deg C).
  One Hechinger story whose extraction produced raw JavaScript remains (see
  Open). 2 unit tests; gates green (148 unit + 23 e2e).
- 2026-12-30 UI: topics page redesigned. /topics was a bare one-line-per-topic
  list; it is now a responsive grid of tiles, each with the topic name (link
  to its feed), a live-count pill, and the newest headline as a preview linking
  to that story. `topic_tiles` pulls count + latest id/title per topic; the
  grid collapses to one column on narrow screens. Verified live (world 254,
  ai-tech 210, ...) and by the existing e2e. `topic_counts` removed (was
  test-only). 1 new unit test; gates green.
- 2026-12-30 Maintenance: health telemetry (owner request: clean, useful
  telemetry/logs so the system's state can be checked regularly and problems
  spotted). One deterministic detection pass (`health_checks`, split into
  per-area helpers for sources/feed/jobs/budget/disk) shared by a new
  `rainbow health` command and the scheduler tick, so on-demand and automatic
  checks agree. `rainbow health` prints counts + issues and exits 1 on any
  error (scriptable); the tick logs each finding as `scheduler: health [...]`.
  Covers failing/never-fetched/stale sources, a stalled feed (no story in
  24h), job backlog/stuck leases/failed bursts, exhausted model budgets, and
  disk headroom. 2 unit tests + temp-home e2e; gates green (145 unit + 23
  e2e, fmt/clippy clean, validate ok).
- 2026-12-30 Storage: bound the jobs table. Jobs are payload-keyed, so the
  story retention cascade misses them and every enqueue path only excludes
  queued/leased, letting a permanently-failed payload re-enqueue forever.
  `prune_finished_jobs` now drops done/failed jobs older than 7 days each
  tick (recent finished + all open jobs survive); unit test covers the cases.
  The underlying failed-payload churn is still recorded under ## Open.
- 2026-12-30 UI/processing: reading surface cleanup (owner feedback: cards
  were clipped with ellipses mid-phrase and the read view was a dense block
  with raw links). Cards now lead with whole sentences (sentence-aware
  truncate_lead in rainbow-core: sentence-boundary cut when one fits, else
  word cut with ellipsis; gist 220 chars, summary 320). Story bodies and
  summaries go through readable_body: feed boilerplate dropped (submitted-by
  lead-ins, trailing source/provenance sentences, boilerplate article link),
  single-line blobs regrouped into paragraphs, bare URLs linkified on both
  the server and the sheet's JS. Figure extraction skips boilerplate
  sentences so "5 points | 0 comments" no longer becomes a figure. Owner
  principle recorded in README: one clean reading surface, consistent
  formatting, good readability. Evidence: live /feed and /story/906 checked
  after deploy (no "submitted by" left, paragraphs present, cards lead with
  full sentences); 139 unit + 22 e2e pass; fmt/clippy clean; validate ok.
- 2026-12-30 Features: topic browse. /topics lists every topic with live
  story counts; /feed?topic=<t> shows that topic's stories in the same
  learned order as the main feed, paginated. A browse list like search,
  explicitly not sealed (the pinning invariant stays with the main feed).
  Topics join the global nav. Unit test covers counts, filtering, learned
  order, singular/plural and the empty state; e2e covers /topics, the
  topic feed, an unknown topic and the nav link. Screenshots of both
  pages archived in docs/shots/topics/. Gates: fmt/clippy clean, 138 unit
  + 22 e2e, validate ok.
- 2026-12-30 UI: design study fixed and the two shipped directions made
  truly distinct. Owner reported /design broken: the app's strict CSP
  (style-src 'self') silently blocked the study's inline <style>, so it
  rendered unstyled with all three panels stacked. Styles moved to a
  same-origin /assets/design.css (external-asset pattern already used for
  ui.css/design.js); tabs deep-link via #a/#b/#c. Directions: A Broadsheet
  keeps warm paper + serif; B Wire (Index) is now its own surface — cool
  paper, steel accent, sans display, tabular meta — in both the study and
  the shipped ui.css, with light and dark palettes; C Night desk unchanged
  as the explored warm-dark alternative. contrast_check.py now measures
  all four palettes (first run caught two muted-text failures; tokens
  adjusted to pass 7:1). Docs ui.md §4/§13/§14 and design-study.md
  rewritten to match. Evidence: screenshots of /design (all tabs), shipped
  Index feed; 137 unit + 21 e2e pass; contrast script exits 0.
- 2026-12-30 Processing: saved stories now get a gist too. The scheduler
  enqueues summaries for newest-saved stories without a current-revision
  gist (cap 5/tick, skipping summarized/pending/thin), and both enqueue
  paths (head and saved) now skip thin stories so a story below the 160-char
  floor no longer cycles through failed summary jobs every tick. Unit tests
  for the backfill (bounded, newest-first, skips done/pending/thin) updated;
  temp-home e2e with a 2s scheduler: tick enqueued the saved story, worker
  stored its gist, next tick skipped it. Gates: fmt/clippy clean, 136 unit +
  18 e2e pass, validate_build ok.
- 2026-12-30 Sources: starter pack 34 -> 37, filling the two thin topics.
  math: arXiv math.HO (history/overview papers; the narrow Atom query is
  27-31 KB, well inside the 1 MB guard — the old full arXiv math listing was
  1.6 MB and stays excluded; the guard was not weakened). community: Slashdot
  (bodies 1-4 KB) and Kottke (mostly real text). Each verified through the
  real ingest path in a temp home (15 + 15 + 50 stories stored) and added to
  the live DB. Rejected after checking: MathOverflow 403 (Cloudflare, no
  bypass), AMS Notices 403, MetaFilter 403, Hacker News 200 but its RSS
  descriptions are just "Comments" (no body), arXiv full math listing 1.6 MB
  over the guard. Quanta math tag feed works but would double-count Quanta
  stories already in the science feed. Gates: fmt/clippy clean, 135 unit +
  18 e2e pass (pack count test updated to 37), validate_build ok.
- 2026-12-30 E2E: durable HTTP test for the comparison panel's positive path
  (`http_comparison_panel_renders_with_linked_citations`): seeds a
  two-source cluster in a temp home, runs the real worker, then asserts the
  page shows one grounded line per source and citations linking to the
  cluster members' story pages, and the API reports the extractive model.
  The S03 positive path was previously only a manual temp-home check.
  Gates: fmt/clippy -D warnings clean, 135 unit + 18 e2e pass,
  validate_build ok.
- 2026-12-30 Processing: thin feed descriptions no longer block a coverage
  comparison forever. When article fetch is opt-in on, the comparison path
  fills a thin cluster member's full text first through the same guarded path
  ingest uses (SSRF check, size cap, no sessions, no bypassing refusals),
  bounded to 2 fetches per call and tried once per story (a stored failure is
  not retried). Unit test covers the guarded failure path (blocked URL
  records the refusal, no retry); temp-home e2e: worker fetched the thin
  member once, recorded the DNS failure, and the comparison still abstained
  honestly. Gates: fmt/clippy -D warnings clean, 135 unit + 17 e2e pass,
  validate_build ok.
- 2026-12-30 README polish (owner 2026-12-30): the README is now a
  self-contained product page: value proposition up front, four screenshots
  (feed + story, light and dark, from the synthetic fixture corpus — no
  real article content), what-you-get bullets, the pipeline diagram, a
  grounded-by-design section, quick start, honest status, and the doc links
  demoted to a short "Going deeper" list. Brief references reduced to one
  line at the end. Demo assets live in `docs/img/` (project's own, captured
  from the fixture server with headless Chrome). Gates: workspace suite green
  (134 unit + 17 e2e), validate_build ok; screenshots verified by reading
  them back (both themes, panels render).
- 2026-12-30 UI: model-generated gist/comparison text renders its `**bold**`
  instead of showing literal asterisks (found while verifying the S04
  comparison sample on the live page). New `esc_md` in rainbow-core escapes
  first, then converts paired `**` to `<strong>`; unpaired markers stay
  literal and no other markup can emerge (unit-tested, including injection
  cases). Applied to the gist body and the comparison lines; live page
  verified (`<strong>BBC World News:</strong>` etc., feed 200). Gates:
  fmt/clippy -D warnings clean, 134 unit + 17 e2e pass.
- 2026-12-30 S04 live rollout with the model (synthesis §7): article fetch
  enabled in the live config (guards unchanged, cap 5/ingest), summary and
  comparison strategies on, all four model tasks pinned to the already-loaded
  `strata-qwen4` at the llama-swap loopback endpoint (llama-swap runs each big
  model alone on the 3090, so pinning avoids evicting the loaded model).
  Hand-checked live samples: story 906 (Lemmy.world, Iranian army statement)
  got a `strata-qwen4` gist whose every fact traces to offset-validated
  citations in the stored body; story 208 (MIT Technology Review) likewise.
  Scheduler batch: 10 head summaries in one run, model budget bounded
  (budget_claims). Comparison on a real cluster: story 12 (BBC World News,
  "Google says cutting-edge AI code stolen in Christmas hack") against its
  Lemmy.world version — the model's note separates what the sources agree
  on, what only one reports, and names the forum post as a non-original
  repost; every entity checked by hand against the stored texts (Paul Spain
  / Gorilla Cyber Security, Artex, Jake Moore, MicroWave, Gemini 4
  Hydrogen/Carbon, DeepSeek, MoonShot all present in the cluster). The thin
  BBC body initially blocked this (honest abstention, no budget wasted);
  full-article fetch filled it (4969 chars). Also added during rollout:
  `rainbow fetch-article <id>` (guarded per-story fetch, same path as
  ingest) and a `split_sentences` fix — dots inside words ("Lemmy.world")
  no longer break a model line into fragments; regression test added.
- 2026-12-30 Sources: added 9 verified RSS feeds to the starter pack (world,
  ai-tech, science, us, astronomy) and synced them into the live DB. Each was
  confirmed through the real ingest path, not just curl. Dropped arXiv math
  (1.6 MB body trips the 1 MB fetch guard). Starter pack is 28 sources.
  Commits 24a1071, 8f8be49, f54587b.
- 2026-12-30 E2E: 4 new real-socket HTTP tests (story view + 404, search
  matches/zero, Host enforcement, feedback API), then 3 more (topic-weight
  round-trip, sources/add SSRF guard, saved+trends). 11 e2e tests total.
  Commits cbe7793, 5e18bd0.
- 2026-12-30 Reliability: the live feed was down; restored it and made it
  persistent as a systemd user service (deploy/rainbow.service, Restart=always,
  enabled at boot) so it stays up except during deploys. Commit aa4fa33.
- 2026-12-30 UI fixes (owner-reported): story clicks did not open the read view
  at all — ui.js's click/save/listen/feedback handlers sat outside the IIFE that
  defines them, so every action threw ReferenceError. Wrapped the whole file in
  one scope. Also made the entire card tappable (the article carries
  open-sheet; inner buttons still win), so tapping a card body on a phone opens
  the story. Verified with headless Chrome CDP: title and body taps open the
  sheet, zero JS errors.
- 2026-12-30 UI: removed the "Newer stories" button (owner: out of place, ate
  first-screen space). A clean visit to /feed now recomposes the head once the
  refresh window passed and newer stories exist, so a plain reload picks up new
  content. Owner decision in decisions.md; architecture.md updated.
- 2026-12-30 Perf: static assets are content-versioned (?v=hash) and cached
  immutable, so repeat loads hit the browser cache and deploys land immediately.
  Favicon inlined as a data URI (no extra request, no 404). layout_script() read
  config twice per request; now once. /feed is ~1.9ms server-side.
- 2026-12-30 Tests: +3 (visit-refresh gating, asset versioning/favicon, e2e
  whole-card + cache headers). 132 total (120 unit + 12 e2e).
- 2026-12-30 E2E: +3 real-socket tests for the on-demand paths that had no
  HTTP coverage: ask (grounded extractive answer with validated citations,
  plus E02 abstain on weak multi-word matches), research (404 for unknown
  story, job queued, worker completes it, result served, "none" when never
  queued), and anchor resume (302 to the sealed page, page still holds the
  story, unknown anchor falls through). 135 total (120 unit + 15 e2e).
- 2026-12-30 Sources: added 4 verified culture feeds (Boing Boing, Longreads,
  Aeon, Colossal) after probing with the same guards the fetch layer uses
  (UA, 1 MB cap). Culture went from 1 story to 85; all four verified through
  the real ingest path (85 items in one run), each source reports ok. Reddit
  .rss is 404/blocked and Atlas Obscura 403s, so neither is included. Starter
  pack is now 34 sources; opml_roundtrip asserts the count and the culture
  topic.
- 2026-12-31 Schema-cleanup pass: the dead `stories.full_text` column is
  gone (SCHEMA_VERSION 7). Nothing ever read or wrote it — `Story` has no
  such field, full-text presence rides the `article_texts` lookup
  (`has_full_article`), fetched text displays via `display_body` — yet
  `add_story_columns` re-added it to every database on every open. It is
  dropped from that list and a new `drop_dead_story_columns` runs on every
  migrate (both branches), so old databases converge and a column
  re-added by an older binary after a rollback converges away too; the
  version bump gives the drop the standard pre-migration backup. Live copy
  proven end-to-end: a `.backup` snapshot of the live 2,341-story DB
  migrated to v7 with the column dropped, data intact, backup created, and
  `/feed` + `/story/1` serving 200 from the migrated copy; a fresh DB never
  grows the column (new test `migrate_drops_the_dead_full_text_column`,
  including the post-drop `insert_story` write path). Gates: fmt, clippy
  -D warnings, 354 tests 0 fail, validate_build ok.
- 2026-12-31 Deploy dry-run for the pending release: the live DB is now on
  the steady-state migrate branch (schema_version already 7 from the v7
  pass), but an older binary re-added `stories.full_text` on its per-request
  open and `stories_fts` is populated — so the deploy will run the
  else-branch drop against a live FTS index, a path no test covered (the
  plain drop test uses a bare table). Proven on a `.backup` copy of the
  live 2,378-story DB with the current release binary: the drop succeeds
  with the FTS index present, MATCH still answers (1,827 hits before and
  after), all stories intact, story_tokens backfilled 17,680 -> 17,749 (69
  stories had no token rows; the backfill re-derived them with the current
  tokenizer), and `/`, `/feed`, `/story/1`, `/api/story/1` all serve 200
  from the migrated copy. New test
  `migrate_drops_full_text_with_populated_fts_index` pins the exact live
  shape (version 7 + re-added column + populated FTS), proven red -> green
  by removing the steady-state drop. The copy (live personal state) was
  deleted after the check. Gates: fmt, clippy -D warnings, 364 tests 0
  fail, validate_build ok, check_packet full suite.
- 2026-12-31 Observability: `rainbow health` (and the scheduler tick that
  shares `health_checks`) now flags a retention backlog — the one degradation
  the live audit had to find by hand. Auto-prune runs at most once a day, so
  the oldest unsaved story on a healthy DB stays within about window+1d; the
  check warns when an unsaved story is past window+2d (predicate identical to
  `try_prune_old_at`, so the count is what a prune now would remove; saved
  stories excluded; disabled retention skipped). On the live shape it would
  have caught the 60-story backlog (oldest 5,224d) automatically. New test
  `health_flags_retention_backlog_only_when_prune_is_behind` covers flag,
  healthy-transient silence, saved exclusion, disabled skip and the
  health_checks wiring, proven red -> green by tightening the grace. Gates:
  fmt, clippy -D warnings, 365 tests 0 fail, validate_build ok, check_packet
  full suite.
- 2026-12-31 Docs: refreshed the four README screenshots, which had gone
  stale as the UI evolved. The feed shot (Dec 30 12:20) predated day dividers
  G15, per-card Read controls G30 and the catch-up digest G16; the story shot
  (Dec 31 00:24) predated the what-changed-since-last-read section F14. Added
  `scripts/feed_shots.sh` (mirrors `story_shots.sh`: seeds a fixture home,
  serves the release binary, captures headless Chrome at desktop and mobile
  widths in both themes, copies the desktop pair to `docs/img/`). It inserts
  one real-looking source so the G26 first-run welcome panel — shown on /feed
  when only the synthetic fixture source exists — stays hidden and the shot
  captures the cards. Verified all eight shots by reading them back (feed
  light/dark desktop + mobile show dividers and controls; story light/dark
  show gist, coverage comparison and quotes). No Rust changed; gates green
  (fmt, clippy -D warnings, 365 tests, validate_build, check_packet).
- 2026-12-31 Tests: `/sources/export` — the source-list portability route,
  the owner's most valuable data — had zero end-to-end coverage (export was
  only tested at CLI level and import in isolation). Added
  `http_sources_export_round_trips_back_through_import`: add two hermetic
  sources, GET the route (200, `text/x-opml`, OPML 2.0, carries both),
  delete them, then feed the served document back into `/api/sources/import`
  and assert both restore (added=2, rejected=0, listed again) — a backup /
  restore cycle over the wire. The synthetic fixture source is dropped first
  so the export carries only IP literals and the import never resolves a
  hostname (matching the hermetic pattern the other source tests use).
  Proven red -> green by making the route serve an empty OPML. Test-only;
  gates green (fmt, clippy -D warnings, 366 tests, validate_build,
  check_packet).
- 2026-12-31 Tests: strengthened the G27 fuzz. `parse_opml` — the
  untrusted owner-import parser — and `split_sentences` had no fuzz
  coverage, and there was no coherent multi-byte Unicode stress even
  though every historical str-boundary panic was a Unicode case-fold
  (ẞ/İ length changes). The ASCII loop now also feeds both through; a new
  `g27_unicode_fuzz_stays_panic_free_and_bounded` builds strings from
  case-folding, CJK and fullwidth characters and runs them through
  strip_tags, parse_date, split_sentences, parse_opml, safe_snippet and
  parse_feed, asserting panic-freedom and output bounds (esc's 6x worst
  case plus the mark tags). Random pools alone rarely line up a term that
  matches in the lowercased copy mid-character, so the test also pins the
  known hostile shapes ("grüße ẞẞx straße" / "ßx", "İstanbul Ankara" /
  "istanbul"). Proven to have teeth: removing safe_snippet's
  char-boundary clamp makes it panic (as it does the dedicated regression
  test); restoring the clamp is green. Test-only; gates green (fmt, clippy
  -D warnings, 367 tests, validate_build, check_packet).
- 2026-12-31 Security: `data-topic` attributes used the wrong escape.
  The story page and the preferences page embed owner-supplied topic
  strings (length-validated only, so quotes/angle brackets/ampersands
  reach the page) into double-quoted HTML attributes via `esc_js`, which
  escapes `\ ' \n` but not `"` — a topic containing `"` broke out of the
  attribute (the 2026-12-30 pass-2 review called this "escaped"; that
  verdict was too lenient). A `'` also reached the JS with a stray
  backslash, corrupting the topic sent back to /api/topic/adjust. Fixed
  by using `esc()` (the attribute escape) at both sites and deleting
  `esc_js` from rainbow-core, which no caller needs; the format arg is
  renamed topic_js -> topic_attr. Sweep confirmed data-id/data-ids are
  numeric-only, so data-topic was the one attribute needing the fix. New
  e2e test proves it: red before the fix (attribute value ended at the
  raw quote, `Some("q")`), green after, on both pages. Gates: fmt, clippy
  -D warnings, 368 tests, validate_build, check_packet.
- 2026-12-31 Correctness: the search pager built its Next/Previous links
  with `esc(&q)` inside `href="/search?q={}"`. esc turns `&` into
  `&amp;`, which the browser decodes back to `&` before our server sees
  the request, so a query containing `&` was split into separate params
  and page 2 searched a truncated query (a `#` truncated it too). Fixed
  by using `url_encode(&q)` (percent-encoding), matching the topic links
  which already do this; the server's query_params url-decodes, so the
  round-trip is exact. Sweep confirmed the other hrefs are numeric,
  url_encoded, or esc for external article URLs (correct, since those are
  not re-parsed by our server). New e2e test seeds 25 matching stories
  (2 pages) and asserts the Next link percent-encodes the query; red
  before, green after. Gates: fmt, clippy -D warnings, 369 tests,
  validate_build, check_packet.
- 2026-12-31 Security: story URLs are rendered as links without a scheme
  check. Feed item URLs (RSS `<link>`, JSON `url`) are publisher-supplied
  and only the Atom path gated on http(s); a `javascript:`/`data:` URL
  would render as a clickable href on the story page ("Open original")
  and in the gist citation list. CSP `script-src 'self'` blocks execution,
  but a non-http URL should not be a link at all. The stored URL is the
  story's identity key (UNIQUE index), so blanking/skipping at ingest
  would collide or drop items — the fix is render-side: new
  `is_linkable_url` (http(s) allowlist, case-insensitive) gates both the
  "Open original" button (`open_original_button`, omitted otherwise) and
  the citation link (unlinked quote otherwise). http(s) stories render
  byte-identically. Two e2e tests (button + citation), both proven red by
  mutating `is_linkable_url` to always-true, green after restore. Gates:
  fmt, clippy -D warnings, 371 tests, validate_build, check_packet.
- 2026-12-31 Security: the mobile sheet had the same un-gated story-URL
  link the server-side fix just closed. `readerHtml` (35-sheet.js) built
  "Open original" as `href="'+esc(d.url)+'"` — esc stops attribute
  breakout but not the scheme, so a `javascript:` URL was a live link in
  the sheet. Added a JS `isLinkableUrl` (http(s) allowlist, mirrors the
  Rust helper) and gated the anchor; non-http stories keep Save/Listen/
  Full page but lose the external link. Ask/research answers were checked
  in the same pass and already render via textContent (safe), and
  `linkify` is only ever called as `linkify(esc(p))` (escaped first, so a
  URL quote cannot break its href). Bundle syntax verified with
  `node --check`; a bundle test pins the helper and the gate. Gates: fmt,
  clippy -D warnings, 372 tests, validate_build, check_packet.
- 2026-12-31 UX/correctness: paginating a topic-filtered feed dropped the
  topic. `/feed?topic=X` renders via `topic_feed_html`, whose pager was
  the shared `pager_html` building bare `/feed?page={n}` — so page 2 of a
  topic jumped to the unfiltered full feed. `pager_html` now takes the
  topic and carries it percent-encoded through both links (`/feed?topic=
  X&page={n}`); the unfiltered feed passes empty and its links are
  unchanged. Topic feed passes its topic; e2e test seeds 25 substantive
  stories in one topic (sig>0 so feed_order_with's filler drop keeps them)
  and asserts both pager links keep the topic — proven red by mutating the
  pager to ignore the topic. Unit test extended with a topic case. Gates:
  fmt, clippy -D warnings, 373 tests, validate_build, check_packet.
- 2026-12-31 Robustness (request-path audit): two panic-path fixes.
  (1) The serve loop decremented the in-flight connection counter only
  after `handle()` returned, so a panicking handler leaked its slot
  forever; after `MAX_CONNECTIONS` (64) panics the server 503s every
  request — a slow-burn DoS on the LAN bind. A new `ActiveGuard` (Drop
  decrements) reclaims the slot on normal return and during unwinding;
  the closure references it explicitly so the move-capture is forced.
  Unit test covers both paths including a panicking spawned thread;
  proven red by no-oping the Drop. (2) `/api/topic/adjust` computed
  `cur + delta` on a client-supplied i64: debug builds panicked on
  overflow (killing the request thread, dropping the connection),
  release wrapped. Now `cur.saturating_add(delta)` before the -5..5
  clamp. E2e seeds weight 5 then adds `i64::MAX` (the sum genuinely
  overflows only when cur>0); proven red against `cur + delta`. Gates:
  fmt, clippy -D warnings, 374 tests, validate_build, check_packet.
- 2026-12-31 Security/robustness: preference topics are bounded at the
  API. `/api/prefer`, `/api/topic/adjust` and `/api/preference/remove`
  took unbounded client strings: the ~1 MB body cap is repeatable, so a
  client could store arbitrarily large topics in preferences/diary (and
  the preferences page renders them). New `MAX_PREFERENCE_TOPIC` (200
  chars, more generous than the 60-char source-topic cap because story
  topics come from feeds) with trim-then-validate on all three endpoints;
  overlong and empty topics get a 400. The preferences form input carries
  the same bound as `maxlength="200"`. E2e covers overlong/empty on all
  three endpoints, the bound-length accept, whitespace trimming, and the
  input pin; proven red by disabling the bound. Gates: fmt, clippy
  -D warnings, 375 tests, validate_build, check_packet.
- 2026-12-31 Robustness: pagination offsets no longer overflow. A page
  value that parses as usize but whose offset math overflows
  (`/feed?page=1e18`: `(pg-1)*PAGE_SIZE > usize::MAX`) panicked the
  request thread in debug builds and wrapped in release. Five raw
  multiplies/adds became saturating: the visit-feed slice (visit.rs),
  the topic-feed slice and its has_next (render.rs), the main-feed
  has_next and the search slice end (router.rs; the search start was
  already saturating). Huge pages now serve the honest empty page;
  `pager_html`'s `pg+1` is unreachable at overflow because both callers
  compute has_next with saturating math. E2e hits /feed, the topic feed
  and /search with a huge page and asserts 200 plus a normal page after;
  proven red by reverting the visit.rs fix. Gates: fmt, clippy
  -D warnings, 376 tests, validate_build, check_packet.
- 2026-12-31 Security: browser harvesting now goes through a rules-enforcing
  loopback proxy (R01 child). Architecture §6 requires the browser adapter to
  use a proxy applying the same fetch rules, since headless chromium does its
  own lookups and follows redirects; before, the allow-list and SSRF guard were
  checked once against the target URL and a redirect or subresource could
  cascade off-list or to a private address. New `proxy.rs`: `browser_request_ok`
  (allow-list before DNS, then the shared SSRF guard, pinning the public IP)
  and a 127.0.0.1-only `BrowserProxy` that tunnels `CONNECT` and forwards
  absolute-form `GET`/`HEAD`, refusing everything else (read-only, bounded
  reads/timeouts, panic-safe pump). `browser_fetch` starts it and points
  chromium at it; the unverifiable external `fetch.browser.proxy` key is
  removed; `browser_log` joined the retention prune; architecture §6 rewritten.
  Tests: rewritten R01 policy test + a new live-proxy enforcement test, both
  mutation-proven (allow-list and SSRF); live temp-home e2e (example.com
  renders through the proxy and logs ok=1; a non-allow-listed host is refused
  with no browser launched). Gates: fmt, clippy -D warnings, 377 tests,
  validate_build, check_packet.
- 2026-12-31 Security: proxy denials are audited (R01 child follow-up). The
  built-in proxy records every refusal (off-list or private target, mutating
  method) in a bounded in-memory sink (MAX_DENIALS = 32) and `browser_fetch`
  drains it into `browser_log` as ok=0 rows when the navigation ends, under
  the same retention prune. The proxy itself stays database-free; policy-level
  refusals (before the proxy starts) remain unlogged by design. Tests: the
  enforcement test now asserts the recorded targets and the drain; a new cap
  test (MAX_DENIALS+8 attempts -> exactly MAX_DENIALS recorded) and a hermetic
  log test. Mutation-proven: disabling the tunnel's record reddens the
  enforcement test. Live temp-home e2e: a clean example.com navigation logged
  ok=1 plus 8 real denials — the chromium binary's own background calls
  (update/accounts/www.google.com) refused and audited; an off-list navigation
  still exits 1 with no browser launched and no log row. Gates: fmt, clippy
  -D warnings, 379 tests, validate_build, check_packet.
- 2026-12-31 Testing: concurrent intake is covered (self-found). The server
  is thread-per-connection with a 64-connection cap (503 when full) and
  per-request SQLite connections, but nothing exercised it. New e2e
  `http_concurrent_requests_are_served_and_intake_is_capped`: 8 concurrent
  reads plus 4 concurrent idempotent saves all return 200, then connections
  holding partial request lines exhaust the slots and a probe request is
  shed with 503 (the loop finds the cap whatever its size). Mutation-proven:
  raising the cap threshold reddens the 503 assertion. Gates: fmt, clippy
  -D warnings, 380 tests, validate_build, check_packet.
- 2026-12-31 Testing: HEAD semantics are covered (self-found). The server
  answers HEAD with the same status and Content-Length as GET but no body
  (respond_with_extra skips the body on head_only()), yet nothing tested it.
  New e2e `http_head_requests_answer_headers_without_a_body`: HEAD on /feed,
  /story/{id} and an asset returns 200, an empty body and a Content-Length,
  with a GET sanity check that the routes really do carry bodies.
  Mutation-proven: making HEAD carry a body reddens the empty-body assertion.
  Gates: fmt, clippy -D warnings, 381 tests, validate_build, check_packet.
- 2026-12-31 Testing: error paths are covered (self-found). The router's
  contract — unknown GET route 404 page, unknown API route 404 JSON, other
  methods 405, garbage TCP input 400 — was untested. New e2e
  `http_error_paths_are_honest` asserts all four over real sockets.
  Mutation-proven: flipping the 405 to 200 reddens the PUT assertion.
  Gates: fmt, clippy -D warnings, 382 tests, validate_build, check_packet.
- 2026-12-31 Testing: the LAN pairing gate is covered (self-found). Every
  HTTP test connected over loopback, where the /media/ peer check is bypassed
  by design, so the phone scenario — off-loopback peer refused without a
  session cookie, served with one — was untested. New e2e
  `http_media_requires_pairing_from_a_non_local_peer` binds the server to a
  private non-loopback IPv4 (skips cleanly when there is none or ffmpeg is
  absent), imports a licensed fixture still, then asserts 403 without a
  cookie and 200 after redeeming a one-time pairing code. Mutation-proven:
  disabling the pairing gate reddens the 403 assertion (the unpaired peer
  gets the image body). Gates: fmt, clippy -D warnings, 383 tests,
  validate_build, check_packet.
- 2026-12-31 Testing: the proxy's URL/allow-list parsers are fuzz-covered
  (self-found). `parse_http_target` guards the proxy's security-critical
  allow-list/SSRF path but was not in the deterministic fuzz suite. New
  `g27_url_and_proxy_policy_survive_deterministic_fuzz`: 400 hostile targets
  (brackets, userinfo, bad ports, control bytes, invalid UTF-8) through
  `parse_http_target`, `host_allowed` and `browser_request_ok` — no panic,
  parsed host/port invariants hold, and a non-matching target is always
  refused before any DNS (the allow entry uses letters the fuzz pool cannot
  spell, so the loop is hermetic). Gates: fmt, clippy -D warnings, 384 tests,
  validate_build, check_packet.
- 2026-12-31 Testing: attr-residue stripping is fuzz-covered (self-found).
  `strip_attr_residue` runs over untrusted story bodies and slices at
  computed byte offsets; the chain was untested against multibyte junk. New
  `g27_attr_residue_stripping_is_panic_free_on_multibyte_junk`: 400 inputs
  mixing attribute punctuation with 2/3/4-byte UTF-8 sequences through
  `strip_attr_residue` and the chained `readable_body` — no panic, output
  never grows. Gates: fmt, clippy -D warnings, 385 tests, validate_build,
  check_packet.
- 2026-12-31 Simplify+testing: the scheduler tick is now a testable unit
  (self-found). The tick body was inline in the `spawn_scheduler` thread
  loop, so its wiring — run due jobs, upkeep, retention, derived bounding,
  queue top-ups, telemetry — had no direct coverage; a reorder or a dropped
  call would have stayed green. Extracted `scheduler_pass(conn, now_ts) ->
  String` (article-drain config now read per pass, so an owner config edit
  takes effect next tick) and added
  `g28_scheduler_pass_wires_jobs_retention_and_telemetry`: in-memory DB, no
  config (defaults), no model; queues two gist jobs, seeds a 40-day-old
  story, runs one pass, and asserts both gists were written, the old story
  was pruned, the third story was queued by the pass's own top-up, and the
  telemetry line reports jobs=2/auto_pruned=1/gist_jobs=1. Mutation-proven
  three ways: disabling the job drain, the retention call and the gist
  top-up each redden a distinct assertion. Gates: fmt, clippy -D warnings,
  386 tests, validate_build, check_packet.
- 2026-12-31 Testing: the operator commands are covered (self-found).
  `rainbow doctor`, `rainbow health` and `rainbow validate` are the
  first-response commands but had no binary-level coverage. New e2e
  `cli_operator_commands_report_honestly`: on a temp home, doctor reports
  the honest shape (counts, schema version, default scheduler line,
  `model_tasks=none (extractive)` with no model, free disk, ok line);
  health reports its telemetry lines (stories, sources_healthy, jobs,
  disk, `newest_backup=never`, `model_endpoint=not-configured`, and its
  issue verdict) and the exit convention is pinned by invariant — an
  `[error]` line means a non-zero exit; validate accepts the config init
  writes, and an unknown key makes validate exit 2 naming the key while
  doctor keeps answering and just flags `config_unknown=`. Mutation-proven
  twice: dropping validate's exit(2) and swallowing health's error exit
  each redden the test. Gates: fmt, clippy -D warnings, 387 tests,
  validate_build, check_packet.
- 2026-12-31 Fix+testing: `rainbow media import` matches its own usage
  (self-found while testing the SSRF guard). The usage line documents
  `[credit] [alt]` as optional and the code reads them with `args.get(3/4)`,
  but the arg-count gate required 4 args, so `media import <id> <url>` died
  on the usage error. Gate relaxed to `< 3`. New e2e
  `cli_media_import_refuses_private_and_metadata_urls`: loopback, private,
  link-local (cloud metadata) and CGNAT URLs are refused with "media URL
  refused" before any download (literal IPs, hermetic), and a three-arg
  local fixture import succeeds (re-encodes to 800x450; skips without
  ffmpeg). Mutation-proven both ways: restoring the `< 4` gate reddens the
  three-arg case, dropping the guard reddens the refusal loop. Gates: fmt,
  clippy -D warnings, 388 tests, validate_build, check_packet.
- 2026-12-31 Testing: HEAD on media is pinned (self-found). The HEAD test
  covered /feed, /story and /assets but not /media/, where the body-skip
  is a per-connection `head_only()` check inside the streaming branch.
  x02 (which already imports the fixtures) now asserts HEAD /media/2 keeps
  status, content type and Content-Length with an empty body.
  Mutation-proven: making the media handler ignore `head_only()` reddens
  the empty-body assertion. Gates: fmt, clippy -D warnings, 388 tests,
  validate_build, check_packet.
- 2026-12-31 Feature (G39): media byte ranges, so browsers can seek video.
  `/media/` served the whole file for every GET; seeking in a `<video>`
  element had to re-download from the start. Now one RFC 9110 byte range is
  honoured with 206 + `Content-Range` (plain, open-ended, suffix, clamped
  end), an unsatisfiable one gets 416 + `bytes */len` and no body, and
  anything else (malformed, multipart) is ignored per the RFC and serves the
  whole file. The pure parser `parse_byte_range` is unit-pinned for every
  shape; x02 adds byte-exact e2e assertions over the fixture clip via a raw
  socket helper (`req()` is lossy for binary bodies). Pairing, the path
  guard and bounded streaming are untouched; `Accept-Ranges: bytes` is
  advertised. Mutation-proven twice: ignoring the Range header reddens the
  206 assertion, an off-by-one in the span length reddens the byte-exact
  assertion. Gates: fmt, clippy -D warnings, 389 tests, validate_build,
  check_packet.
- 2026-12-31 Ops: serve names unknown config keys at startup (self-found).
  `validate` and `doctor` report unknown keys, but `serve` ignored them
  silently, so a typo (`retention.story_dayz`) silently disabled the
  owner's intent on the running feed. serve now warns each unknown key in
  the journal (same keys validate/doctor report) without failing: a typo
  must not take a feed down. New e2e
  `serve_warns_about_unknown_config_keys_at_startup` spawns serve with a
  typo'd config (healthz still answers, the journal names the key) and with
  a clean config (nothing warned). Mutation-proven: dropping the warning
  loop reddens the test. Gates: fmt, clippy -D warnings, 390 tests,
  validate_build, check_packet.

- 2026-12-31 Etiquette (self-found, architecture-doc audit): robots.txt is
  now honoured where Rainbow crawls a page the owner was not explicitly
  offered. New `rainbow-fetch::robots` (RFC 9309): parse the `*`/rainbow
  user-agent groups, match Disallow/Allow with `*` and `$` wildcards (longest
  match wins, Allow wins ties), and gate opt-in article fetch and source
  discovery before any request, so a disallowed path is refused and the
  refusal is recorded. Deliberate choices, documented in the module: fail
  open (an unreachable/missing robots.txt allows, like every reputable
  crawler - robots is publisher preference, not a security boundary; the SSRF
  guard is the boundary and still fails closed), one cached fetch per host per
  day, malformed lines skipped. Subscribed feeds are an explicit offer and
  skip the check. Pinned by 12 unit tests (parser, wildcard matching,
  fail-open, seeded disallow) plus an e2e that seeds the cache for a TEST-NET-3
  host and proves `fetch_article_text` and `discover_source_feeds` refuse a
  disallowed path before fetching. The Open task proposed fail-closed parsing
  and a hostile-server e2e; both were revised - fail-open is the RFC-aligned
  behaviour, and the SSRF guard means a local hostile server can never serve
  robots.txt, so the seeded-cache test is the honest offline proof.
  Mutation-proven three ways (no-match-allows, fail-open, integration gate).
  Gates: fmt, clippy -D warnings, 403 tests, validate_build, check_packet.

- 2026-12-31 Security (supply chain, self-found while building the
  cargo-audit CI step): the audit immediately caught a live vulnerability -
  `cargo audit` flagged libsqlite3-sys 0.30.1 (RUSTSEC-2026-0459 /
  CVE-2026-119375, medium): uninitialized WAL page-cache memory could be
  disclosed to readers, and Rainbow bundles SQLite and runs WAL, exactly
  the affected configuration. Upgraded rusqlite 0.32 -> 0.41 (bundled
  SQLite now 3.54.1); zero API breakage, dependency tree shrank 62 -> 49,
  and `cargo audit` now exits 0. Added a "Supply-chain audit" step to CI
  (install cargo-audit --locked, then audit) so the class cannot regress
  silently. ADR in docs/decisions.md. Evidence: audit exit 0, fmt, clippy
  -D warnings, 403 tests 0 fail, validate_build, check_packet, and a
  temp-home smoke (init/health/backup/drill round-trip 12 stories, WAL
  confirmed).

- 2026-12-31 Security (self-found, post-robots/audit review): the
  expensive endpoints are rate-limited. The live bind is 0.0.0.0 for phone
  access, but `/api/ask` (corpus scan, may call the model), `/api/research`
  (enqueues a model job) and `/api/sources/discover` (outbound fetch per
  request) were unthrottled - a hammering client could degrade feed latency
  or exhaust the shared daily model budget. The pairing limiter generalised
  to `window_rate_allowed(state, now, limit)` and now gates ask (20/min),
  research (20/min) and discover (6/min) with a 429 over the window; pair
  keeps its 10/min. researchSheet shows the refusal immediately instead of
  polling 25 s and claiming "no research result". Pinned by unit tests
  (boundary, independence, limit-0), a bundle test, and smoke_clean.sh over
  HTTP on a temp home; mutation-proven twice (boundary flip, gate removal).
  ADR in docs/decisions.md. Gates: fmt, clippy -D warnings, 404 tests 0
  fail, validate_build, check_packet, smoke_clean ok.

- 2026-12-31 Tests (self-found, robots follow-up): the robots.txt parser
  is fuzz-covered. It reads publisher-controlled text and its matcher slices
  on find/split offsets, so it joined the G27 deterministic fuzz: one rule
  at most per line, panic-free on markup-punctuation/invalid-UTF-8 junk
  (pool extended with the `*`, `$`, `.` robots syntax), plus hostile
  fixtures (glob anchors, unicode patterns, 500-line floods, empty values,
  typos, colon-less lines) decided against multibyte paths, and the unicode
  fuzz stresses the same paths with CJK/case-fold characters. Mutation-
  proven: shifting the glob slice two bytes short reddens the fuzz with
  "start byte index 6 is not a char boundary; it is inside 開"; restored,
  zero residue. Gates: fmt, clippy -D warnings, 404 tests 0 fail,
  validate_build, check_packet.

- 2026-12-31 Dependency hygiene (self-found, "tiny" direction): rusqlite
  0.41 ships `default = ["cache", "ffi-sqlite-wasm-rs"]`; the wasm FFI
  backend is dead weight on a Linux server. Both manifests now pin
  `default-features = false` with the features actually used (`bundled`,
  `backup` where the backup API is used, and `cache` kept - the statement
  cache earns its place on repeated queries). The lock tree shrank 49 -> 45
  crates (sqlite-wasm-rs, rsqlite-vfs and thiserror left), `cargo audit`
  stays exit 0, and the audit surface shrank with it. No code change.
  Gates: fmt, clippy -D warnings, 404 tests 0 fail, validate_build,
  check_packet, temp-home smoke (init/backup/drill/health).

- 2026-12-31 Tests (self-found, parser-audit follow-up): the request
  parser - the first code that touches network bytes - is fuzz-covered.
  `parse_request` split into a thin socket wrapper and a `parse_request_from`
  seam over any `BufRead`, so the G27 suite feeds it arbitrary bytes without
  a socket: 400 random mixes of terminators/colons/digits/NUL/high bytes
  with property asserts (method+target present, header cap, 1 MB body cap),
  plus deterministic shapes pinning each boundary (empty input, minimal
  request, missing target, colon-less header, header flood at and past the
  cap, over-long request line, over-cap Content-Length with a real body,
  garbage Content-Length, Transfer-Encoding refusal, EOF mid-header and
  mid-body). Mutation-proven twice: header cap and body cap removals each
  redden; restored, zero residue. No behaviour change (the refactor is
  mechanical; the router path is unchanged). Gates: fmt, clippy -D warnings,
  405 tests 0 fail, validate_build, check_packet.

- 2026-12-31 Privacy (self-found, audit sweep): the owner's home LAN IP
  appeared in three test lines and four handoff lines, and - worse - in
  already-pushed public history. The tree is now clean (tests use a generic
  RFC1918 literal; handoff lines redacted) and `scripts/check_public.sh`
  blocks recurrence: generic patterns (home paths, private keys, token
  shapes) built in, site-specific patterns in a gitignored `public-scan-deny`
  file; wired into the packet gate and CI. The scan was proven by planting
  the IP and watching it fail. The pushed history itself needs an owner
  decision (item 7 in `docs/owner-decisions-2026-12-30.md`): rewrite (force
  -push, destructive) or accept. Gates: fmt, clippy -D warnings, 405 tests 0
  fail, validate_build, check_packet (which now runs the scan).

- Owner decision 7 (privacy, 2026-12-31): the home LAN IP is in already-
  pushed public history (`origin/main`); the tree is clean and the new
  `scripts/check_public.sh` prevents recurrence, but removing it from
  history means a destructive filter-repo + force-push. Awaiting the owner
  (see `docs/owner-decisions-2026-12-30.md` item 7); agents will not rewrite
  history or push without an explicit instruction.
- 2026-12-31 Performance (self-found, "insanely fast" direction): the
  trend endpoint and the ranking-compare CLI no longer load full article
  bodies. `/api/trends` called `load_stories` (every body, ~2500 rows on
  the live DB) but `detect_trends` reads only topic and source; same for
  `rainbow ranking compare`, which only extracts ids. Both now use the T20
  lite loader (identical ranking inputs: significance, published, id,
  topic); `load_stories_control` keeps the full `feed_order` pass on the
  lite rows, and the now-dead full-body `load_stories_learned` wrapper was
  removed. The search fallback and reindex still load bodies, as they must.
  Gates: fmt, clippy -D warnings, 405 tests 0 fail, validate_build,
  check_packet, temp-home /api/trends smoke.

- 2026-12-31 T34 step (self-found, "simplify" direction): all 30
  operator-facing CLI commands moved out of main.rs into
  `crates/rainbow-cli/src/commands.rs` (backup family first, then the
  ops/eval family, then the rest), one module per area like the G19 test
  split. Pure moves: set-compare proof shows 287 functions before and
  257 + 30 after, none lost, none duplicated; `out_line` gained
  `#[macro_export]` so modules can import it. main.rs: 8563 -> 7341
  lines and now holds only the dispatch, the serve loop, scheduler/worker
  threads and the helpers the HTTP layer shares. Gates per batch: fmt,
  clippy -D warnings, 405 tests 0 fail, validate_build, check_packet,
  temp-home CLI smokes.

- 2026-12-31 T34 step (self-found, "simplify" direction): the page
  rendering layer moved out of main.rs into the existing render.rs seam:
  the 16 `*_html` builders (gist, comparison, sources, settings,
  preferences, diary, welcome, what-changed, worth-it, timelines, ...)
  plus the cfg(test) timeline_html. Pure moves: set-compare shows 280
  functions before and 241 + 39 after, none lost or duplicated; the root
  re-export list grew so router and tests keep resolving the same names,
  and `EvidencePassage` became pub(crate). main.rs is now ~6800 lines:
  dispatch, serve loop, scheduler/worker threads, the data/analysis
  helpers the render layer calls. Gates: fmt, clippy -D warnings, 405
  tests 0 fail, validate_build, check_packet, temp-home page smoke
  (/, /feed, /story/1, /sources, /settings, /preferences all 200).

- 2026-12-31 T34 step (self-found, "simplify" direction): the health
  diagnostics family moved out of main.rs into a new `src/health.rs`:
  `health_checks` plus the ten `health_*_issues`/`health_budget_line`
  detectors and the `HealthIssue` type (now pub(crate), fields
  pub(crate) for the tests). Pure moves: set-compare shows 310 functions
  across the four CLI modules before and after, none lost or duplicated;
  the scheduler and tests keep resolving `health_checks` through a root
  re-export, and the two test-only names are imported from where they
  live. main.rs is ~6400 lines. Gates: fmt, clippy -D warnings, 405 tests
  0 fail, validate_build, check_packet, temp-home `rainbow health` smoke.

- 2026-12-31 Performance (self-found, follow-up to the trends fix):
  `cluster_candidates` and `frozen_day_check` loaded every full body but
  read only title/published (cluster pairs compare title tokens; the
  frozen-day yardstick runs feed_order over significance/published/id/
  topic). Both now use the lite loader, proven by field-usage scan (zero
  body references). The remaining full-body loads genuinely need bodies:
  ask (keyword haystack), reindex (embeddings), the search fallback.
  Measured while checking: live bodies total 2.2 MB, so this is tidy-up
  rather than a latency fix. Gates: fmt, clippy -D warnings, 405 tests 0
  fail, validate_build, check_packet.

- T34 optional follow-up (low priority, 2026-12-31): the pure text-
  analysis helpers still in main.rs (extract_quotes, extract_timeline,
  timeline_entry_grounded, collapse_feed_items, readable_body,
  strip_trailing_publisher_credit, dedupe_versions,
  related_versions_same, model_same_set, figures_for_story,
  cluster_candidates; ~700 lines) could move to the rainbow-extract /
  rainbow-intel library crates, which the architecture doc says hold the
  library parts. Deliberately NOT started: the 2026-12-31 seam judgment
  keeps the coupled core in rainbow-cli, and these helpers are called
  from exactly one place each, so the move is churn unless a second
  consumer appears. Revisit only with a concrete need.
- 2026-12-31 UI/a11y (self-found, design pass on rendered pages):
  story bylines and feed card dates were plain text; machines (and
  screen readers with date access) could not tell when a story was
  published. Both now render `<time datetime="YYYY-MM-DD">` with the
  friendly visible text unchanged (new `iso_day` helper in render.rs,
  UTC calendar day consistent with `relative_time`; empty for a
  non-positive timestamp so the plain span fallback stays). No visual
  change. Pinned by a unit test on `iso_day` and an HTTP integration
  test that checks both surfaces and the ISO shape. Gates: fmt, clippy
  -D warnings, 407 tests 0 fail, validate_build, check_packet,
  check_public, temp-home serve smoke.

- 2026-12-31 UI/a11y (same pass, second surface): the catch-up digest
  strip and the "Background from your feed" panel rendered story dates
  as plain text too; both now use the same `<time datetime>` wrapper
  (catch-up markup pinned in the existing g16 render test). Gates: fmt,
  clippy -D warnings, 407 tests 0 fail, validate_build, check_packet,
  check_public.

- 2026-12-31 Seam stress-test (roadmap §8: post-release work stresses
  the seams before new domains): new `scripts/stress_check.py` serves a
  temp home on a read-only backup copy of the live corpus (2546 stories,
  old schema; the HEAD binary migrates it at startup, which is exactly
  the deploy path) while 12-16 workers hammer the routes the UI really
  uses (feed pages, story pages, /api/story, search, trends, topics,
  saved, what-changed). Result: 960 requests, all 200, zero errors,
  zero server panics, p50 28-37 ms, p95 53-62 ms on the debug build
  (366 req/s). The first run's only non-200s were probes of a
  nonexistent /api/feed: there is no feed JSON endpoint by design (the
  pages are the API; infinite scroll lifts cards from /feed?page=N), so
  the script documents that and does not probe it. Exit 1 on any 5xx,
  connection error or panic line. Gates: syntax check, live run, fmt /
  clippy / 407 tests unchanged (no Rust touched).

- 2026-12-31 Ops (self-found while auditing source health): a source
  whose feed keeps answering 200 but whose publisher stopped writing was
  invisible to every detector. `health_source_issues` only sees fetch-level
  problems (fails, never-fetched, not-fetched-recently, bad status), and
  `source_anomalies` only flags a source active in the prior 7 days that
  went silent in the last 24h (`prior >= 5`), so a months-silent source has
  `prior = 0` and slips through both. Added a dormancy branch to
  `health_source_issues`: an enabled, non-fixture source whose newest stored
  story is older than 60 days is reported as a dormant-source warning. 60
  days is 4x beyond the stalest living source in the roster (~2 weeks), so
  it catches genuine zombies with headroom and no false positives. Verified
  on a copy of the live DB: flags Gödel's Lost Letter (241d silent) and
  Math with Bad Drawings (294d silent), leaves London Math Society (15d),
  Terence Tao (9d) and everything fresher alone. Test
  `health_checks_flags_dormant_sources_but_not_low_frequency_ones`. The two
  zombies stay on the roster (removal is the owner's call; the warning keeps
  surfacing them). Gates: fmt, clippy -D warnings, 408 tests 0 fail,
  validate_build, check_packet, check_public, live-DB-copy health run.

- 2026-12-31 Data quality (self-found while reading the churn health
  warning): the live revision storm (14 stories revised >10x in 24h,
  dominated by Lemmy.world and Hacker News) is version skew, not a code
  bug. The churned bodies carry the volatile Reddit/Lemmy lead-in
  "submitted by <user> to <community> N points | M comments" whose counts
  change on every fetch, so the pre-F17 binary snapshotted a new revision
  each time. F17 (`980fce3`, already in HEAD) normalizes that lead-in away
  at parse time and guards thin stubs; the live service (started
  2026-12-30 22:46) predates F17 (2026-12-31 01:06), which is why the
  storm is still live. Verified HEAD's `strip_submitted_by_lead_in` drops
  the exact live shape (space-separated trailing URL) and keeps real post
  text after it; added those two cases to the F17 test so the shape that
  caused the storm stays pinned. The churn warning will clear once the
  owner deploys HEAD. Gates: fmt, clippy -D warnings, 408 tests 0 fail,
  validate_build, check_packet, check_public.

## Open
- Dormant sources on the live roster (2026-12-31, found by the new
  dormancy health check): Gödel's Lost Letter (last story 2026-05-03, 241d
  silent) and Math with Bad Drawings (last story 2026-03-11, 294d silent).
  Both feeds still answer 200, so the publishers simply stopped writing;
  they cost a fetch each tick and deliver nothing new. The health check now
  warns about them every run. Awaiting the owner: remove them (`rainbow
  sources` disable/delete) or keep them. London Math Society (15d) and
  Terence Tao (9d) are sparse but alive, not flagged.

- Ask scope (product question, 2026-12-31, found during the input-validation
  audit): `/api/ask` ignores the `story_id` the sheet and story page send;
  `ask()` is global by design. Evaluated 2026-12-31
  (`docs/eval-ask-scope-2026-12-31.md`, read-only on a corpus copy): for
  title-derived questions the global ask picks the source story 93-98% of
  the time, and among the misses the source story still appears as a
  related citation 3 of 4 times. Recommendation: keep the global ask; a
  story-scoped ask is a ranking change and the evidence does not show a
  problem big enough to pay for it. Awaiting the owner to confirm; the
  unused `story_id` in the sheet payload stays recorded as a cleanup
  candidate only if scoping is ever decided.
- Product/UX audit remaining items (static review 2026-12-30, recorded
  for follow-up; sheet parity/focus/saved-count fixed above):
  - Sentence-level grounding: the schema/generation half is done
    (2026-12-31: `sentence_citations` column on both gist and comparison
    rows, exact 1:1 for extractive text, conservative quote/number/term
    binding for model text; see
    `docs/proposals-sentence-citations-2026-12-30.md` tasks 1-4). What
    remains is the pressable rendering (task 5), which awaits owner input
    on interaction taste; the columns stay dormant until then.
  - Image alt text: verified resolved (2026-12-31). The generic
    `alt="Story image"` is gone — omitted alt renders decorative `alt=""`,
    imported alt renders verbatim, and video carries it as `aria-label`
    (media.rs; tested in tests/media.rs). Publisher alt/caption flow through
    `rainbow media import <story_id> <url> [credit] [alt]`; automatic image
    import stays out of scope by design (authorized media only, manual,
    license-gated), so no schema/import gap remains.
  - Sheet gestures: verified present (2026-12-31) — the static review
    listed them as absent, but swipe down, outside tap, left/right story,
    Escape and the back button are all wired per ui.md §6 (35-sheet.js,
    60-listeners.js); a bundle test (`ui_sheet_getting_back_gestures_are_in_the_bundle`)
    now pins the wiring.
  - Feed pagination: verified resolved (2026-12-31). The static review
    saw the Previous/Next links and missed that `initInfiniteFeed`
    (40-feed.js, wired in 70-init.js) turns the feed into the endless
    scroll ui.md §5 promises: an IntersectionObserver sentinel fetches
    the next sealed page and appends its cards (dedupe, bounded retry
    with a retry control, seen-marking via /api/seen, reading-position
    restore that appends pages until the saved story is back). The
    Previous/Next links remain the no-JS fallback. Verified server-side
    on a temp home (page 1 renders the `a.next` hook the JS consumes;
    the last page has none) and pinned by bundle tests
    (`e03_feed_cards_have_per_story_listen_with_resume`,
    `b8_reader_resilience_handles_scroll_seen_and_speech_failures`).
    No ranking change was involved.
  - Extractive gists are terminal for their revision: when the daily model
    budget runs out late in the day, affected stories keep extractive gists
    (2026-12-31 live data: 193 of 657 gists that day). An upgrade path is
    an owner decision; recorded as item 6 in
    `docs/owner-decisions-2026-12-30.md`. The follow-up eval
    (`docs/eval-gist-budget-2026-12-31.md`, read-only) shows the
    exhaustion was expansion-driven: eligible intake is ~60-150/day vs the
    500 cap, significance ordering put 95% of the casualties on
    low-significance stories, and eligible coverage is 99.5%; its
    recommendation is to keep the cap (option A) unless intake sustainably
    passes ~400/day.
- Security audit remaining items (fixed above: exact host parsing, full
  authority Origin check, media download cap and streaming, one-time pairing
  codes, SameSite=Strict cookie, stronger token fallback, endpoint redaction;
  rendering pipeline audited 2026-12-31):
  - High when bound to LAN: state-changing APIs (`/api/save`, `/api/feedback`,
    `/api/prefer`, `/api/pair`, ...) require no auth; only `/media/` checks
    pairing. T06 owner decision still open (live bind is 0.0.0.0 for phone).
  - Medium: clean-visit head refresh is a normal GET navigation by design
    (a visit); visited pages stay frozen inside the window.
  - Hardening: session cookie still lacks Secure for plain HTTP (HTTPS is
    via an optional local TLS proxy).
  - Rendering pipeline (audited 2026-12-31, no XSS found): story bodies go
    through `plain_text` (strip tags, decode entities) then `esc` before
    insertion; model output (gists, comparisons, timelines, quotes, what-
    changed, background, ask/research answers) escapes via `esc` or `esc_md`
    (which escapes first, then renders only `**bold**`); client JS uses
    `textContent` for ask/research and `esc()` for all interpolated fields.
    Server `esc()` escapes `& < > "` but not `'`; verified safe because no
    single-quoted attribute contexts interpolate escaped values (client `esc()`
    does escape `'` for JSON-driven content). All renderers consistently
    escape; no raw interpolation of untrusted data found.
- Operations/retention audit remaining items (fixed above: atomic claim,
  fail-closed disk guard + ingest job, transactional retention with asset
  cascade):
  - Worker lease/retry contract: partially hardened (2026-12-31). The
    flat 60 s lease was shorter than a legitimate model run (one call
    allows 120 s plus a 10 s model-name lookup), so slow runs were
    reclaimed mid-flight, re-run (spending the budget twice) and then
    failed their stale commit. Leases are now per kind, covering the
    worst-case handler duration (model kinds 150 s, article 90 s,
    ingest 15 min, else 60 s), and the architecture.md lease sentence
    was rewritten to match the implemented design instead of claiming
    renewal that does not exist. Earlier done: failed jobs record
    done_at and last_error, and retries now back off (60 s, doubling
    per attempt, capped at 10 min, `jobs.retry_after`) so a transient
    fault like a model eviction no longer burns all attempts within
    seconds and then sits failed for the day; a graceful shutdown
    re-queues with retry_after=0 so work resumes immediately. Still
    open against the architecture doc's ideal: no dedupe key, no
    priority, no dead state (deliberate: payload dedupe at enqueue and
    attempts exhaustion cover the real cases). Shutdown-killed jobs with
    attempts exhausted now record a reason ("process shut down with
    attempts exhausted") instead of failing reasonless, so doctor can
    tell a deploy kill from a handler fault (2026-12-31; the live DB's
    29 reasonless failures predate the fix and age out with retention).
  - Architecture doc drift: fixed (2026-12-31). The nightly bullet said
    "once a week" the backup is restored; the supplied timer and
    `rainbow-scheduled-backup.sh` run the drill on every (daily) run, and
    the text now says so. The repo-safety paragraph claimed a secret
    scanner in commit and CI that does not exist; it now states the real
    practice (staged-diff check before each commit, data-folder locality).
- Embedding partition drifts between manual reindexes (observed
  2026-12-30, deliberately deferred, do not build without a new reason):
  new stories carry no vector and revised stories keep their old-revision
  vector until someone runs `rainbow reindex` (the partition is only
  refreshed manually; `insert_story` drops the stale FTS entry and
  listen_cache on a body revision but not the embedding). `search_ranked`
  is the FTS-empty fallback only, hashed keyword co-occurrence is not a
  semantic signal (T43 decision), and FTS is the primary path and stays
  in sync, so the drift is low-impact. Reindex run 2026-12-30 refreshed
  the live partition 173 -> 561 visible-story vectors. Revisit only if
  the embedding path ever becomes primary or the owner wants semantic
  search to work well; then the right fix is an incremental per-story
  refresh in the ingest/revision path, not a full reindex per ingest.

- Significance scorer is too narrow (evaluation 2026-12-30,
  docs/eval-significance-2026-12-30.md, owner decision needed): the
  major-event marker list (ceasefire/war/election/president/pandemic/...)
  scores everything else 0, and feed_order drops sig-0 once >= 5
  substantive stories exist, so 1150 of 1700 stories are hidden, including
  230 substantial (500+ char) real articles (NSO zero-click exploit
  analysis, drummer-death-risk medical study, NASA climate program) and
  whole topic feeds going sparse (sports 23 visible of 115, health 13 of
  60). The evaluation lays out the options and, corrected 2026-12-30,
  finds the per-topic filler drop is a measured no-op (every topic already
  holds >= 5 substantive stories, so the drop still fires inside each);
  the binding constraint is the marker list, so broadening markers (option
  2) is the only change that actually increases visible stories, with a
  "no drop on topic pages" variant as the bigger alternative. Any change
  is a ranking change: needs the owner to pick a direction, then an
  eval-verified implementation plus a decision entry. Nothing wired.
- EarthSky digest bodies (seen 2026-12-30, story 742): the "Read more"
  label half is fixed at ingest (## Done, 2026-12-30). Content-shape
  review 2026-12-30: the feed item carries 31 `<h2>` headings that mark
  the roundup entries; flattening to text drops them, so the stored body
  is one concatenated digest (reads as an intentional newsletter, not
  garbled). The mid-item truncation rough edge is softened by the
  sentence-aware cap (## Done). A full split into separate stories would
  need heading-aware splitting with URL/dedupe implications (one feed
  item -> many stories) — a product decision for the owner, not a safe
  default. Leave as-is unless the owner reports it reads badly.
- Local-agent stages (owner 2026-12-30, decisions.md): local LLM agents are
  okay at crawling/ingestion/processing; be efficient and performant.
  LLM-assisted event clustering is WIRED (S05, 2026-12-30): conservative seam
  per docs/eval-clustering-2026-12-30.md and the S05 decision entry (token
  rule stays the floor, loose-floor pairs judged, cached verdicts merge only
  on "same", daily budget, no model on the read path). First live judgments
  reviewed 2026-12-30 (10 verdicts, 7 SAME / 3 diff): all 7 SAME are genuine
  duplicates, including a near-miss ("2028 presidential candidates respond to
  Cuba strikes" vs "2028 Democrats seize on Cuba strikes") the token rule
  misses, and there are no hallucinated merges — quality is good; keep watching
  as volume grows. LLM boilerplate extraction at ingest was evaluated
  2026-12-30 (docs/eval-boilerplate-2026-12-30.md, decision entry in
  docs/decisions.md): the safe publisher-furniture shapes are wired
  deterministically (## Done). The model pass for caption/headline
  paragraphs stays deferred, and the guard design was assessed the same
  day: "model flag + no terminal punctuation" is not safe, because real
  quote paragraphs end in a closing quote (522 p7-8, 11 p6/p18, 13
  p26/p40, 248 p5/p9) and BBC leads genuinely lack a final period (177
  p0 is caption-shaped and may be prose). Even "no terminal punctuation
  AND no closing quote" leaves ambiguous cases; a trailing-block-only
  variant would catch the related-headline noise but miss inline
  captions. The residual noise is low-frequency and low-damage (a few
  paragraphs on ~6 of 38 fetched articles); revisit only if the owner
  reports reading damage. Title/summary cleaning was evaluated
  2026-12-30 and has no actionable remainder: the 69 HN "Comments"
  stubs are already handled (readable_body strips them, placeholder
  handling keeps them out of figures/timelines), the 129 Quanta "The
  post X first appeared on Quanta Magazine" credits and the Slashdot
  "Read more of this story at X" trailers are stripped by the existing
  render-path cleaners (verified: none visible on story pages or the
  home), and leading-CTA summaries are a one-off (story 79's MIT-TR
  "Explains:" series branding; "Listen to jazz trio..." is content).
  Prefer the already-loaded
  model; ranking/threshold changes still need an evaluation result plus a
  decision entry.
- Thin topics: the feed roster is 64 real sources (65 with the synthetic
  fixture) as of 2026-12-31; math carries 5, music 4, astronomy 4. The 2026-12-30 round added London
  Math Society for math; Quanta main feed already covers a lot of math;
  STAT News for health — curl probe 200/53KB RSS, temp-home re-fetch
  stored 20 stories with real excerpts, live add as source 52; BBC Sport
  50 stories/teaser text, MedPage Today 20 stories, EdSource 15 stories
  with full text — all curl-probed and temp-home re-fetched the same
  day, live adds 53-55; Gödel's Lost Letter for math — curl probe 200
  after redirect, temp-home re-fetch stored 10 stories, 7 of 10
  significance > 0 (blog commentary fits the news-marker scorer), live
  add as source 56). 2026-12-31 round (thinnest topics: astronomy 4, music 3 sources):
  probed five candidates with curl, then re-fetched the passers through
  the real ingest path in a temp home. Added: NME (music) - 10 stories
  stored, 7 significance > 0 with real article bodies (the same visible
  ratio Gödel's Lost Letter passed on), full text ~2.8 KB average, live
  add as source 65. Rejected: SpaceNews (9 stories, 1 significance > 0,
  trade-press releases carry no news markers), Astronomy Magazine (10
  stories, 1 significance > 0, sky-guide columns), space.com/feeds.xml
  (1.18 MB, over the 1 MB fetch guard), Pitchfork /rss (returns HTML,
  not a feed), Sky & Telescope .com (403; the .org feed is already in
  the roster). Stereogum re-probed: already in the roster. arXiv
  math.GM was evaluated the same day (curl probe 200, 22KB, temp-home
  re-fetch stored 13 stories) but NOT added: paper abstracts carry no
  news markers, so 12 of 13 score significance 0 and the filler drop
  hides them from the feed and topic pages (same content-fit rule that
  rejected the arXiv listings). Revisit only if the significance model
  gains a research-content path. More verified
  feeds still welcome where they stay under the 1 MB fetch guard and fit
  the news model.
  Acceptance: each candidate probed with curl AND re-fetched through the
  real ingest path in a temp home; only then added. Rejected so far:
  Reddit .rss (404), Atlas Obscura (403), MathOverflow/AMS/MetaFilter
  (403), Hacker News (RSS descriptions are just "Comments"), full arXiv
  math listing (1.6 MB, over the guard), Quanta math category feed
  (single stub item), Tildes RSS (returns HTML, not a feed), WHO news RSS
  (both old and new URL shapes 404 — WHO dropped RSS, 2026-12-30), Chalkbeat /rss/ (404), The 74 (connection-refused), Smithsonian_mag.com (/rss/ and /feed/ both 403, 2026-12-30), and Nautilus (/feed 200 with 10 fresh items and substantive summaries, but 10/10 score significance 0 under the news-marker scorer — evergreen essay content the filler drop hides, the same content-fit rule that rejected arXiv math.GM; revisit only with a research/essay-content path in the scorer), LMS is
  low-frequency society news (kept anyway as the only verified live math
  feed besides Tao/arXiv), plus dead candidate feeds (scott-aaronson,
  Quanta API host, mrob, plus.maths, 3blue1brown, aofa.princeton,
  numberworld, newton.ac.uk). Astronomy re-checked 2026-12-30: Space.com
  all-feed is 1.16 MB (over the guard); NASA news-release/feed and Sky &
  Telescope were probed but rejected as duplicates of existing sources 18
  and 19 (same publisher/same URL). Do not retry these without a new
  reason. Source round 2026-12-31 (thin-topic re-probe, math/ham):
  Aperiodical is alive (200, 88 KB RSS) and passed the temp-home
  re-fetch (10 stories, 5 significance>0) but was NOT added: the items
  are recurring columns ("Double Maths First Thing: Issue N" weekly,
  Carnival of Maths linkfests, MathsJam talks) - evergreen math
  communication, not news events, the same content-fit rule that
  rejected Nautilus and arXiv. RSGB's feed is alive (200 RSS) but a
  dead archive (newest item 2020, most 2014-2016, empty titles). Also
  dead/fit-failing: ScienceDaily maths sub-feed 404, Nature mathei 303
  (bot gate), QST connect-refused, Practical Wireless returns 114 B of
  HTML not a feed, eHam 404, cnabcnews dead; New Scientist and
  ScienceDaily are already in the roster. No new source passes; the
  roster is complete for the news model as it stands.
- T34 seam: the remaining main.rs bulk (HTTP handler, job queue, maintenance,
  rendering) needs a store/context seam before it can move into
  rainbow-server/rainbow-engine cleanly. Paused at a safe committed state
  (8 domain crates extracted, main.rs ~9.0k lines). See handoff.
- More e2e: ask, research job lifecycle and anchor resume were added
  2026-12-30 (15 e2e tests). Two route-table cross-checks on 2026-12-31
  found seven state-changing endpoints with no behavioral coverage and they
  are now covered (suite 64 -> 70): `/api/sources/toggle`,
  `/api/sources/delete`, `/api/sources/import`
  (empty/private/duplicate/cross-site), `/api/preference/remove`
  (round-trip, idempotent unknown, cross-site), `/api/prefer` +
  `/api/diary/undo` (undo restores the previous weight, not the newest;
  double/unknown/missing/wrong-kind ids 404) and `/api/learning/reset`
  (clears feedback + non-preference diary, keeps explicit preferences).
  A further robustness test pins the case-folded search-highlight fix
  (suite file now 72 tests with the ask input-validation test). Every
  state-changing endpoint has an e2e
  test; Settings still has no POST API (theme/layout live in the client),
  so there is nothing left to cover there - revisit if a settings endpoint
  is ever added.
- Scale bound measured at 20k stories (2026-12-31, perf_scale_check.sh,
  current release binary): the pinned 5k budget holds with margin
  (/feed median 5.4 ms), but at 20k stories the /feed recompose path
  (default head_refresh_secs=0 recomposes every clean visit) reaches a
  15.8 ms median, over the 10 ms budget; page 2+ (9.7 ms), story pages
  (8.9 ms) and /api/story (8.6 ms) all hold. First-visit composition is
  256 ms (one-time, informational). In-process the cost concentrates in
  unseen_stories+dedupe (64 ms at 20k). The realistic operating point is
  fine: the live DB holds ~1700 stories and 30-day retention at ~100
  stories/day steadies near ~3000. No code change: the dedupe/recompose
  path is quality-critical and the owner does not operate near 20k.
  Revisit triggers: retention extended or intake growth pushing the
  corpus past ~10k stories; then the options are (a) head_refresh_secs > 0
  (a config choice for the owner) or (b) bounding the unseen+dedupe scan
  (needs an eval proving merge behaviour is unchanged).
- UI polish: header grouping and spacing are taste-sensitive; the card already
  dedupes metadata and the design study ships (fixed 2026-12-30, Index given
  its own cool wire direction). Any further change needs light/dark screenshots
  and owner taste feedback before it is called an improvement.
