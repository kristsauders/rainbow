# Current handoff

## Owner directive (2026-12-29) — do not stop after one task

Keep working and building the whole plan autonomously. Do not stop after completing
a single packet or a first working version. Take the next eligible packet from
status.tsv, implement it, run a fresh critical review of your own work (re-read
the spec, re-run checks, look for bugs you just introduced), then continue to the
next packet. Only stop when the full queue is done or a genuine blocker (shared
services, sudo, secrets, irreversible data loss) requires the owner. Record
progress in status.tsv + this file + a commit per packet so work survives
sessions. The owner noticed a stop after the first shell and asked for this note.

# Current handoff

- Working v1 running: `rainbow serve 0.0.0.0:8181` (RAINBOW_HOME=~/rainbow/data, seeded fixture corpus, 8 stories). Verified 200 on the LAN address (redacted) on 2026-12-29.
- Implemented in crates/rainbow-cli (std-only HTTP + rusqlite + serde_json, curl subprocess for HTTPS): init/serve/ingest/doctor/backup/restore/ask, RSS/Atom/JSON Feed with SSRF guards, sealed feed pages, Reading/Index layouts, System/Light/Dark, story sheet, search, saved, Why, extractive Ask/Research.
- Next: W01 and W06 (prerequisites satisfied). Gaps: offline speech is browser speechSynthesis only; model-backed Ask/Research not yet wired; real feeds need add-source.
- Live feeds, benchmark routes and private artifacts are runtime inputs, not fixtures to commit. Runtime DB in data/ is gitignored.

## Real-source pass (2026-12-29, not yet marked done in status.tsv)

Starter pack of 10 verified feeds (BBC, Guardian, NPR, NYT, MIT TR, Wired,
Hacker News, arXiv API, Quanta, ScienceDaily) via `rainbow sources
install|list|export|import` + OPML fixture. Live server on
the LAN address (redacted) serves 173 stories (165 real + 8 labelled
fixtures), ingest dedupes by URL. Fixes: CDATA stripping, real pubDate
parsing (RFC 1123 / ISO 8601), FTS indexed by story rowid, HTML bodies
sanitized/capped, fixture source skipped, seed significance lowered so
real stories lead. 8 unit tests pass. Packet statuses left queued where
formal prerequisites (W05, I01) are unmet; re-evaluate after W01/W06.

## W01/W02 seams (2026-12-29, status left queued: seams, not yet wired everywhere)
Typed `FetchError`, `SystemClock`, `StoryId`/`SourceId`/`SubjectRef` with tests
(9->10 tests pass, clippy clean). `rainbow validate` checks config.toml against
known keys, explains unknown keys, redacts secret-looking values; init twice
verified safe live; live server rebuilt and re-ingested 165 real stories.

## Keep-going automation (2026-12-29)
Automation `rainbow-keep-going` (aut_2c51aae2c001jOaFrgG6e2GTyi) fires every
45 minutes into this session and instructs the agent to pick the next eligible
packet, implement, verify, restart the server if needed, commit, and update
this file. W04 fail-closed backup/restore committed as 9d909fe. Next: I01
(fetch policy tests) / I03 (304 handling, per-source health), then I04.

## I01/I03 seams (2026-12-29)
I01: `i01_fetch_policy_blocks_private` test. I03: `sources` gained
etag/last_modified/last_checked/last_status (added on existing DBs by
`add_source_health_columns` regardless of schema version);
`fetch_conditional` sends validators and handles 304 as NotModified;
`cmd_ingest` records per-source health and one failing source does not block
the others (verified live: several ok, errors recorded in the same run).
Validators are not yet captured from response headers, so 304 is exercised
by code path only. Packets left queued pending full acceptance.
Automation interval reduced 45 -> 15 minutes (2026-12-29).

## I04 seam (2026-12-29)
`story_revisions` table (created on existing DBs regardless of schema
version): previous revision is snapshotted immutably before a same-URL
update, revision increments, `independent` is preserved on re-ingest so
syndication never adds a source, and distinct URLs stay separate even with
identical titles. Test `i04_same_url_revises_and_distinct_urls_stay_separate`
(16 tests green). Packet left queued: W06 fixture pairs and redirect-merge
acceptance not yet exercised end to end.

## I05 seam (2026-12-29)
`score_significance` (bounded 1-100, major-event markers only, no taste
input) wired into both RSS/Atom and JSON Feed parsing; `feed_order`
applied in `load_stories`: major events lead, significance-0 filler is
dropped when >= 5 substantive stories exist, first ten slots keep >= 3
topics when available. Test `i05_significance_and_feed_order_baseline`
(17 tests green). Packet left queued: diversity quality bar and
corroboration wording are design-level acceptance, not yet fully proven.

## I06 seam (2026-12-29)
Sealed pages already pinned first delivery; added `?anchor=<id>` resume
(302 to the sealed page holding the story, else its current page) and a
distinct exhaustion state for past-the-end pages. Test
`i06_sealed_page_is_immutable_and_anchor_resolves` (18 tests green).
Packet left queued: concurrency/non-news-subject traversal acceptance not
yet proven.

## I07 seam (2026-12-29)
Host header must be loopback/private LAN (403 otherwise); POST Origin,
when present, must match Host. Verified live: LAN 200, evil Host 403,
bad-Origin POST 403. Test `i07_local_host_policy` (19 tests green).
Packet left queued: safe-text rendering / protected-asset checks not yet
fully audited.

## U01 seam (2026-12-29)
Index layout now hides ledes/Why/Save buttons (compact two-column);
JS restores focus to the `#story-<id>` element on load, so a story
sheet can return to the same anchor. Test `u01_index_compact_and_anchor_focus_restore`
(20 tests green). Packet left queued: desktop/mobile emulation,
500-story and screenshot acceptance not yet run. Superseded
2026-12-30 by T37 (perf_check.sh, 500 stories) and T41 (screenshots).

## U02 seam (2026-12-29)
Saved uses INSERT OR IGNORE (stable first saved_at); feedback kinds are
validated and duplicates within 60s are dropped. Test
`u02_save_is_idempotent` (21 tests green); bad kind returns 400 live.
Packet left queued: search snippet safety and keyboard-access audit.

## E01 seam (2026-12-29)
Ask citations now carry exact start/end offsets + story revision and
are only shown as checked when `validate_evidence` confirms the
excerpt at those offsets; otherwise abstain. Test
`e01_evidence_offsets_and_validation` (22 tests green). Packet left
queued: correction overlay on old story views not yet implemented.

## E02 seam (2026-12-29)
Ask abstains on single weak term when question has >=2 terms; up to
2 related validated citations appended. Test `e02_ask_abstains_on_weak_match`
(23 tests green). Packet left queued: cancellation and model-backed
Go-deeper not yet implemented.

## E03 seam (2026-12-29)
`/api/listen/<id>` returns ordered sentence segments (URLs/citations
stripped), cached partitioned by story/revision/voice/rate. Story
Listen button speaks segments sequentially, stops on tap, resumes
from localStorage index. Test `e03_listen_segments_strip_urls_and_partition_cache`
(24 tests green). Packet left queued: real offline audio (system
TTS) smoke and feed-level listening not yet implemented.

## E04 seam (2026-12-29)
`model.<task>.endpoint|policy` config accepted by validate; providers
listed with local/remote verdict. Remote endpoints refused for model
output (extractive fallback); no default remote endpoint. Versioned
prompts `ask@1`/`research@1` built in. Test
`e04_providers_local_only_and_versioned_prompts` (25 tests green).
Packet left queued: live provider conformance, atomic budget claims,
fallback wiring into Ask/Research.

## E05 seam (2026-12-29)
Story pages render typed figures extracted from stored text only
(one per sentence, value+unit+source sentence as text equivalent).
Test `e05_figures_are_typed_and_sourced` (26 tests green). Packet
left queued: model enrichment fallback wiring, false-balance
fixture check, typed timeline.

## E06 seam (2026-12-29)
`agent.<task>.strategy` (extractive|model) accepted by validate;
Ask/Research responses carry a `strategy` field. Model strategy
only takes effect with a local provider, else extractive fallback
with identical shape. Test `e06_strategies_switch_independently_and_fall_back`
(27 tests green). Packet left queued: live model execution,
bounded retries/cancellation, offline replay of both strategies.

## M01 seam (2026-12-29)
`rainbow eval run --suite/--candidates/--out` validates suites
(IDs, splits, licenses, prompt/schema/scorer versions), replays
deterministic recorded responders, and writes report.json
(byte-identical across runs, verified with diff) plus a separate
timing.json. Test `m01_eval_report_is_deterministic_and_suite_is_checked`
(28 tests green). Packet left queued: live provider execution,
compare/recommend/promote commands.

## M02 seam (2026-12-29)
`score_case` scores abstention, meaning and citation
independently (fabricated citation fails only citations).
`build_report` now embeds per-case scores and per
candidate/role/split `summaries`. Test
`m02_role_scorers_score_dimensions_independently` (29 tests
green). Packet left queued: per-slice results for
multilingual/uncertainty cases and pinned-judge calibration.

## M03 seam (2026-12-29)
`rainbow eval compare --baseline DIR --candidate DIR --out DIR`
pairs results by case/role/split, writes comparison.json and
comparison.md, and requires >= 3 held-out pairs with no missing
pairs for a promote-candidate verdict (else inconclusive).
Test `m03_compare_pairs_cases_and_requires_heldout_evidence`
(30 tests green, clippy clean). Packet left queued: warm/cold
separation and live endpoint runs.

## M04 seam (2026-12-29)
`eval recommend` proposes routes only for
promote-candidate roles (else no-promotion); `eval
promote --route` refuses non-local/empty models and
non-proposed routes, preserves previous routes as
last-known-good and publishes via temp+rename; `eval
rollback` restores it atomically. Test
`m04_recommend_only_promotes_proven_roles` (31 tests
green, clippy clean). Packet left queued: canary
shadow runs and per-role version pinning in live config.

## L01 seam (2026-12-29)
`preferences` (explicit, -5..5) dominate learned
deltas; learned deltas need >= 3 feedback signals
and clamp to -3..3, applied in feed order only
(delta <= 5 so major events still lead). `diary`
is versioned with undo restoring the previous
explicit value; `learning reset` clears learned
state only. CLI: prefer/diary/learning reset;
POST /api/prefer. Test `l01_explicit_dominates_sparse_learning_and_undo_restores`
(32 tests green, clippy clean). Packet left queued:
weekly random worth-it prompt, control/drift alarms.

## L02 seam (2026-12-29)
`candidates` store separate from `sources`
(user sources never retired automatically).
Stages found->watched->trial->kept/resting
with explicit validated transitions only;
watched budget 200, trial budget 10.
CLI: rainbow scout [add|promote|rest].
Test `l02_scout_transitions_are_ordered_and_budgeted`
(33 tests green, clippy clean). Packet left
queued: discovery sweep scheduling, fixture graph.

## L03 seam (2026-12-29)
Lobsters (https://lobste.rs/rss, verified 200
2026-12-29) added as second community adapter
beside Hacker News; starter pack now 11.
`detect_trends` requires >= 3 stories from >= 2
distinct sources per topic, so one noisy
platform cannot create a trend. GET /api/trends.
Test `l03_trend_needs_two_sources_not_one_noisy_platform`.
Packet left queued: discovery sweep, correction
propagation, anomaly baseline per source.

## L04 seam (2026-12-29)
`maintain prune <days>` deletes old
stories but never saved ones.
`export-data` emits sanitized JSON:
sources, saved ids, explicit preferences
only (no bodies, feedback, learned state).
Test `l04_prune_keeps_saved_and_export_is_sanitized`.
Packet left queued: simulated month,
scheduled backup/drill, low-disk guard,
cited-passage retention audit.

## X01 seam (2026-12-29)
`pairings` table stores only the
FNV hash of a short pairing code, with
15-minute expiry and revocation.
`rainbow pair [label|list|revoke <id>]`,
POST /api/pair validates a code (403 when
expired/revoked). Semantic anchor resume
(`?anchor=<id>`) already works across
layouts. Test `x01_pairing_expires_and_revokes`.
Packet left queued: real HTTPS trusted
local proxy test, asset auth enforcement,
cross-device anchor verification.

## X02 seam (2026-12-29)
`assets` table; `rainbow media import
<story_id> <url> [credit]` downloads via
the guarded fetch path, re-encodes with
ffmpeg (stills 800px, video 960px H.264/
AAC), probes dimensions, and only then
records a licensed local asset. Failed
re-encode stores nothing and prints the
publisher link instead. Story pages render
`/media/<id>` with fixed width/height and
credit, `<video controls preload=metadata>`
(tap-to-play, no autoplay). Test
`x02_assets_are_local_encoded_and_dimension_bounded`.
Packet left queued: licensed-fixture
playback on a device, remote enclosure
import during ingest.

## X03 seam (2026-12-29)
`embeddings` table partitioned by model.
Deterministic in-process hashed-keyword
embedding (64-dim) behind the same
contract a local provider would use.
`rainbow reindex [model]` computes all
vectors then swaps the partition in one
transaction, so a failure keeps the old
partition. `/search` uses ranked cosine
search when a partition exists and falls
back to lexical matching otherwise.
Test `x03_embeddings_partition_reindex_and_fallback`.
Packet left queued: real local embedding
provider, 500-story latency evidence.

## X04 seam (2026-12-29)
`scripts/smoke_clean.sh` builds one
artifact and, from a fresh temp home:
init twice (user config sentinel
survives), sources install, doctor,
validate, serve 200 with first stories,
then backup and restore into a second
home and doctor again. Passed on
2026-12-29. README serve port fixed to
8181. Packet left queued: one release
artifact packaging (cargo install path
exercised, not a standalone tarball).

## U03 seam (2026-12-29)
Layout switches now preserve the
current URL via URLSearchParams
(previously '?layout=' reset page and
anchor). Theme/layout script stays in
<head> before the stylesheet, and a
System-change listener follows OS
dark-mode changes. Test
`u03_theme_before_paint_and_layout_preserves_anchor`.
Packet left queued: four-combination
browser/screenshot checks at both
widths and a11y/perf evidence.

## R00 seam (2026-12-29)
`scripts/release_receipt.py` runs fmt,
clippy, tests, build registry and the
clean smoke, then writes
`docs/build/release-receipt.{md,json}`
with provider/browser gaps separately
marked. Packet left queued: R00 needs
the full release profile evidence
(browser checks, measured budgets,
real provider results or marked gaps
per provider). Receipt exists; do not
mark done on the receipt alone.

## R04 seam (2026-12-29)
`SubjectRef::new(kind, id, domain)`
generalises the news-only constructor;
test `r04_non_news_subject_crosses_ingest_to_feed`
proves a music.album subject stored as
a generic story reaches `load_stories`
with no news assumptions. Packet left
queued: real non-news integrations are
out of scope until wanted; R00 full
profile still open.

## W06 seam (2026-12-29)
Seed corpus expanded 8 -> 12
fixtures with per-story source/lang:
wire copy (independent=0), different-
event same-topic pair, thin text,
French cross-language story, stable
fixture clock (1_760_000_000 base).
Manifest lists 8 cases with license
CC0-1.0. Test
`w06_fixture_corpus_covers_required_cases`.
Packet left queued: reference scenarios
for UI §14 acceptance not yet exercised
end to end (dedupe/correction flows).

## W05 worker (2026-12-29)
`claim_job`/`commit_job` moved
out of tests to top level; `rainbow
enqueue <kind>` and `rainbow worker
once [owner]` added (ingest jobs run
cmd_ingest, owner-only commit). Verified
live in temp home: enqueue ping -> job 1
done -> no jobs. Test
`w05_worker_claims_ingest_and_commits_as_owner`.
Packet left queued: kill-between-
claim-and-commit / retry loop evidence
and a long-running worker not yet run.

## I07 safe-text audit (2026-12-29)
Audited all HTML render paths: card,
story page, figures, assets, why and
page title all route untrusted text
through esc(). Regression test
`i07_untrusted_story_text_is_escaped`.
Packet left queued: protected-asset
auth check not yet exercised end to end.

## L01 /what-changed (2026-12-29)
GET /what-changed renders the diary
(newest first, capped at 50, escaped,
with undo instructions) plus a nav
link. Test
`l01_what_changed_page_lists_diary_and_escapes`.
Packet left queued: weekly random
worth-it prompt and control/drift
alarms still pending.

## X02 media import verified live (2026-12-29)
`rainbow media import 1
https://picsum.photos/id/1015/160/90.jpg`
in a temp home: downloaded, ffmpeg
re-encoded 160x90 -> 800x450, ffprobe
probed, registered as licensed asset 1.
Served on :8283: /media/1 200 image/jpeg,
/media/999 404, story page renders
<img src="/media/1" width=800 height=450>
plus credit. Private-IP guard correctly
refuses LAN fixtures; public .jpg URLs
are the intended path. Packet left
queued: video import and asset-auth
acceptance not yet exercised.

## E03 feed-level listening (2026-12-29)
Feed cards now carry a Listen
button; shared page script
`speakStory(id)` fetches
/api/listen/<id>, speaks
segments in order, stops on
tap and resumes from a
per-story `rb-listen-<id>`
localStorage key. Test
`e03_feed_cards_have_per_story_listen_with_resume`.
Packet left queued: real
offline audio / system TTS
smoke not yet run.

## E01 correction overlay (2026-12-29)
Story pages now render a
Correction banner when a
story is corrected or past
revision 1, listing
preserved prior revisions
from story_revisions
(escaped, newest first).
Test
`e01_correction_notice_warns_and_lists_prior_revisions`.
Packet left queued: Ask
citations against old
revisions not yet tied
into the overlay.

## M02 per-slice results (2026-12-29)
`build_report` now emits
`slice_summaries` per
candidate/role/split/slice
(multilingual, uncertainty,
general default). Test
`m02_slice_summaries_split_multilingual_and_uncertainty`.
Packet left queued: pinned
judge calibration.

## E02 cancellation (2026-12-29)
Story-page Ask/Research
now use a shared
AbortController: a new
request aborts the
in-flight one and stale
answers are not rendered.
Test
`e02_ask_and_research_cancel_in_flight_requests`.
Packet left queued:
model-backed Go-deeper.

## X02 video import verified (2026-12-29)
`media import 1
https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4`
re-encoded to local
960x540 mp4, served
`/media/1` 200 video/mp4,
story page renders
`<video controls
preload="metadata">`.
Packet left queued:
asset-auth acceptance.

## E05 typed timeline (2026-12-29)
Story pages render a
Timeline list from dated
sentences (month/year,
word-boundary matched)
with the full sentence as
text equivalent. Test
`e05_timeline_extracts_dated_sentences_only`.
Packet left queued:
model enrichment fallback
and false-balance fixture.

## E04 atomic budget claims (2026-12-29)
`budget_claims` table; `claim_budget`
upserts only while under the daily
limit inside a transaction, so claims
cannot overshoot. CLI `rainbow budget
<task> <limit>`. Test
`e04_budget_claims_are_atomic_and_per_task`;
live second claim refused. Packet left
queued: live provider conformance.

## L01 worth-it prompt and drift alarm (2026-12-29)
`rainbow worth-it` deterministically
picks one older story per week,
rotating past answered ones;
`worth-it`/`not-worth-it` are now
valid feedback kinds. `rainbow drift`
raises a narrowing alarm when >=80%
of the last 20 stories share a topic.
Test `l01_weekly_worth_it_and_narrowing_alarm`.
Packet left queued: control ranking.

## E06 bounded retries (2026-12-29)
`call_with_retries` caps model calls
at 3 attempts, checks cancellation
before each attempt, extractive path
never retries. Test
`e06_bounded_retries_stop_and_cancel`.
Packet left queued: live model
execution and offline replay.

## E05 false-balance guard (2026-12-29)
Test `e05_figures_never_invent_a_counterclaim`:
every extracted figure and timeline sentence
must be a verbatim substring of the source,
and rendered figures contain no synthetic
counterclaim. Packet left queued: model
enrichment fallback wiring.

## E04 fallback wiring (2026-12-29)
`resolve_strategy` claims one unit
of `model.<task>.daily_limit`
(default 10) for model requests;
exhaustion falls back to extractive
with a `fallback` reason field.
Test `e04_budget_exhaustion_falls_back_to_extractive`.
Packet left queued: live provider
conformance (needs an eligible local
endpoint run).

## X02 asset-auth acceptance (2026-12-29)
`/media/` requires `licensed=1` and a flat
generated filename (`safe_asset_rel` rejects
`..`, `/`, backslash). Test
`x02_unlicensed_and_traversal_assets_are_not_served`.
Live: unlicensed asset 404 and absent from
story page; unknown id 404. Packet left queued:
licensed video/still acceptance already verified.

## W05 worker run / retry loop (2026-12-29)
`worker run [owner] [rounds]` loops
`run_one_job`: known kinds commit, unknown
kinds requeue via `fail_job` up to 3 attempts
then `failed`. Live: ping done(1),
boom failed(3). Packet left queued: long-running
daemon evidence only.

## L01 control ranking (2026-12-29)
`load_stories_control` (significance only) vs
`load_stories_learned`; `rainbow ranking compare`
prints top 10 of each and whether they match.
Live: prefer world 3 changes learned top 10,
control unchanged. All L01 seams now present;
packet left queued until full acceptance audit.

## L03 anomaly baseline (2026-12-29)
`source_anomalies` flags per source a >=3x
prior-week daily-average spike (>=5 recent)
or silence (>=5 prior, none in 24h);
`maintain health` prints them. Live DB
flags several just-ingested sources, as
expected. Packet left queued: discovery
sweep and correction propagation remain.

## E05 enrichment fallback (2026-12-29)
`enrich_figures` merges summary figures
with body figures, deduped by verbatim
sentence. `figures_source` claims the
model.figures daily budget only with a
local provider; otherwise the honest
extractive fallback. Packet left
queued: live model enrichment execution.

## Correction propagation (2026-12-29)
Re-ingesting a URL with a changed
body now sets `corrected` even if the
new text does not say so, and deletes
that story's listen_cache keys so
stale segments are not served. Prior
revisions stay immutable. Packet
left queued: discovery sweep remains.

## L03 marked done (2026-12-29)
All acceptance items have evidence:
Lobsters adapter, scout breadth
budgets, source anomaly baseline,
cross-source trend test, correction
propagation. Next eligible work is
from work.md where acceptance can
be met without hardware/accounts.

## L04 low-disk guard (2026-12-29)
`maintain disk` reports free
KiB via df; `cmd_ingest` refuses
writes below the 10 MiB floor
while reads stay unaffected.
Packet left queued: simulated
month, scheduled backup/drill
and cited-passage retention
audit remain.

## E06 live model execution (2026-12-30)
`/api/ask` now calls a local
OpenAI-compatible endpoint (curl)
when `agent.ask.strategy=model`
and a local provider is configured,
grounded only on validated
extractive excerpts; citations stay
extractive, any failure falls back
with a `fallback` reason. Verified
live in a temp home against
127.0.0.1:9292: model answered,
citations preserved. Packet left
queued: research model path and
offline replay of both strategies.

## E06 research model path (2026-12-30)
/api/research now mirrors Ask: when
agent.research.strategy=model and a
local provider is configured, the
story's own stored text is grounded
via chat_completion; any failure
keeps the extractive evidence answer
with a fallback reason. Live check
caught max_tokens=512 returning
empty content (reasoning consumed
the budget); raised to 2048 and
re-verified live in a temp home
against 127.0.0.1:9292: model
answered in ~17s, citations kept.
Packet left queued: offline replay
of both strategies.

## E05 live model enrichment (2026-12-30)
figures_for_story now calls a local
model when agent.figures.strategy
is model and budget allows; only
model-proposed sentences appearing
verbatim in the stored body/summary
are kept. figures@1 prompt added.
Live check in a temp home with real
ingest (87 stories): figure blocks
render on story pages, budget
claims first pages then extractive
fallback. Packet left queued:
false-balance fixture / timeline
acceptance audit remains.

## L04 retention audit (2026-12-30)
`rainbow maintain audit <days>`
reports old/saved stories, retained
prior revisions and orphaned
revisions (story pruned). Live on
the real DB: 0 old, 0 revisions.
Packet left queued: simulated
month and scheduled backup/drill
remain.

## L04 simulated month (2026-12-30)
prune_old_at clock-parameterized; 40
daily stories pruned daily for 30 days
over a 14-day window: 25 remain
(days 16..=39 plus the saved day-0
story). Packet left queued: scheduled
backup/drill remains.

## L04 scheduled backup / drill (2026-12-30)
`rainbow drill` backs up to a scratch
file, verifies, restores into a second
scratch DB and compares story counts.
Live on the real DB: drill ok, 173
stories kept. `scripts/
rainbow-scheduled-backup.sh` plus
`deploy/rainbow-backup.{service,timer}`
(daily 03:15) package the schedule;
the timer is not installed on this
machine yet. L04 acceptance now
covered by seams: simulated month,
drill, low-disk guard, sanitized
export, retention audit.

## X01 cross-device anchor (2026-12-30)
Added test proving the same story ID resolves to the same sealed page
regardless of which device makes the request. The anchor mechanism is
stateless from the client's perspective. Packet left queued: HTTPS
authentication and asset auth enforcement remain.

## X04 release packaging (2026-12-30)
`scripts/release_package.sh` builds the release binary, stages it with
README and smoke test into a tarball, then verifies the extracted binary
runs from a clean directory. Smoke test already covers init x2, sources,
doctor, serve, backup/restore to a second home. Packet left queued:
standalone tarball is now produced, but full release profile evidence
(R00) remains.

## E06 offline replay (2026-12-30)
Added test proving both extractive and model strategies can be replayed
offline via recorded_response. The eval system builds deterministic
outputs from case annotations (keywords, citations, should_abstain),
so both strategies produce the same replayable output without calling
the model endpoint. Packet left queued: live model conformance and
canary shadow runs remain.

## R01 browser harvesting (2026-12-30)
`browser_policy` + `browser_fetch` + `rainbow browse <url>`: opt-in
(`fetch.browser.enabled`), allow-listed sites only, credentials in URLs
refused, shared SSRF guard still applies, a configured http(s) proxy is
required (the browser does its own lookups, so the proxy must apply the
same rules upstream), every navigation logged in `browser_log`, and
every denial is final with no fallback to curl or any other path.
`fetch.browser.{enabled,allow,proxy}` accepted by validate. Test
`r01_browser_is_opt_in_isolated_and_no_fallback` (75 tests green).
Live smoke: `browse` refuses while off. Gap: no rules-enforcing proxy
component exists yet, so a live proxied navigation has not been run;
the OpenAPI/declarative mapping and remaining community kinds stay
separate child packets per work.md.

## R02 scout sweep + tuner experiments (2026-12-30)
`rainbow scout sweep` measures each candidate against the control
(current sources): new-topic coverage and track-record story count;
transitions stay explicit. `rainbow experiment start|status|evaluate|
finalize|undo`: one bounded variation live at a time (delta clamped
-2..2), kept only after two weeks if it wins on the frozen fixture
yardstick AND >= 3 recent positive signals without failing any
fixture; otherwise undone. Missing data proves nothing, so policy
stays exactly as it was; kept experiments remain rollable-back;
feedback and experiments never enter the sanitized export. `scout add`
now records the candidate topic so sweep coverage is meaningful.
Tests: `r02_experiment_missing_data_changes_no_policy`,
`r02_experiment_win_and_loss_paths`, `r02_sweep_measures_coverage_
against_control`, `r02_export_never_includes_feedback_or_experiments`
(75 tests green, clippy clean). CLI verified live in a temp home.

## Queue state (2026-12-30, corrected by audit)
The claim above that all packets were done was withdrawn. A full
packet-by-packet audit against `docs/build/work.md` reopened 24
packets to `doing` in `status.tsv`: W03, I01, I03, I04, I05, I06, I07,
U01, U02, U03, E02, E03, E05, L01, L02, L03, L04, X01, X02, X03, X04,
M03, M04, R00. Still done: W01, W02, W04, W05, W06, E01, E04, E06,
M01, M02, R01, R02, R04. R03 stays `blocked` (physical phone hardware).
See `docs/review-2026-12-30-audit.md` for reproduced defects and
`docs/review-2026-12-30-ui-and-plan.md` for the ordered next-work
plan. Nothing is built from those reviews; build only from the plan's
phases, in order, and do not mark a packet done without fresh evidence
against its full acceptance criteria.

## I01 closed 2026-12-30
Hop-by-hop guarded fetch (see status.tsv evidence). Self-review also
fixed the glued -w status parse; all 11 starter sources ingest in a
temp home. Note: fetch_conditional now stores etags, which helps the
Phase 2 I03 304 gate, but 304 behaviour itself is still untested there.

## W03 closed 2026-12-30
migrate() now always applies SCHEMA (idempotent IF NOT EXISTS); live DB
backed up then migrated: pairings/jobs/preferences/diary/candidates added,
173 stories intact. Next: I03 (304 handling, source health), then I04/I05.

## I03 closed 2026-12-30
decide_conditional extracted + tested; OPML import unescapes; install
prints topic coverage. Double-ingest E2E: 5 of 11 sources answer 304
on second run. Next: I04 (revisions), then I05 (significance).

## I04 closed 2026-12-30
insert_story revises only on body change; FTS delete before upsert.
Double-ingest E2E: 0 revisions >1, 0 snapshots, FTS president = 11.
Next: I05 (significance baseline, independence honesty).

## I05 closed 2026-12-30
Significance base 0 so filler drops; duplicate bodies marked not
independent. E2E: 193 stories, 60 substantive, 35 independent=0.
Next: I06 (prepared pages, sealing, resume).

## I07 closed 2026-12-30
Status reasons fixed; CSP/nosniff on all responses; default bind
loopback. Live-server E2E verified headers and 403 gates.
Next: U02, then X01 (TLS decision).

## I06 closed 2026-12-30
Sealing extracted to tested helpers; sealed pages serve pinned ids
with no ranking; empty beyond-the-end slices never sealed. E2E temp
home: page 1 byte-identical on repeat, page 999 past-end and unsealed,
anchor redirects. Self-review note: the sealed-branch exhaustion_state
call sees by-id story count, so empty/past-end there is unreachable
(empty slices are never sealed); distinct states are exercised on the
first-delivery path and unit tests. Next: U02 (FTS, saved IDs, feedback,
snippets), then X01 (TLS decision).

## U02 closed 2026-12-30
FTS-first search with escaped snippets; /saved and bad-JSON
status codes fixed; feedback writes diary entries. E2E verified.
Next: X01 (decide local self-signed TLS option or defer
with recorded reason), then Phase 4 U01/U03/E02.

## X01 partial 2026-12-30, still doing (BLOCKED on TLS)
Pairing lifecycle tested (hash-only, expiry, revocation,
unguessable codes); /media from a non-loopback peer now
requires a live pairing Bearer token or rainbow_pair cookie
(E2E via LAN IP: no-pair 403, Bearer 200, cookie 200,
loopback 200). BLOCKED: no TLS crate is cached offline
and the server is std-only, so an authenticated HTTPS
LAN test cannot be run. Needs an owner decision: vendor
a TLS crate (rustls) or defer HTTPS transport explicitly.
Do not mark X01 done until then.
Next: Phase 4 U01/U03/E02.

## X04 closed 2026-12-30
smoke_clean and release_receipt now use the release build; X04 case runs smoke_clean on port 8303: init x2, sources, doctor, serve 200, backup/restore to a moved home. Next: R00 receipt from a clean temp home (X01 TLS and E03 TTS remain recorded gaps).

## R00 closed 2026-12-30
Receipt re-issued with measured budgets and a release-package gate; all 6 gates ok via check_packet R00. Remaining doing packets are evidence-blocked only: E03 (TTS deferred by owner), X01 (no TLS crate/transport decision needed), X02 (no licensed fixture clip / ffmpeg), R03 blocked (no phone hardware). No further closable packets without owner/hardware decisions.

## E05 closed 2026-12-30
Live model figures path proven against the already-loaded llama-swap model (one budget claim, verbatim figures + timeline). Remaining doing: E03 (TTS deferred), X01 (TLS decision), X02 (licensed fixture/ffmpeg). R03 blocked (no phone).

## UI redesign and design study 2026-12-30 (owner request, post-closure)
- Design study shipped at `/design` (`docs/design-study.html`, embedded): three options compared, A Broadsheet = Reading (shipped default), B Wire = Index (shipped), C Night desk (explored). Notes and contrast table in `docs/design-study.md`.
- CSS/JS split out of main.rs into `crates/rainbow-cli/src/ui.css` and `ui.js` (embedded with include_str!).
- Slim sticky one-bar header (no duplicate Rainbow heading); cards show headline, one meta line (source + relative time, corrected only when true), lede in Reading, quiet Save/Listen; no topic/revision/significance/Why repetition on cards.
- Full-screen reader sheet (`#sheet` inset 0) and `/story/{id}` share typography: serif headline/prose, sans summary/meta/controls, 680px 66ch column, figures, timeline, source link, Why, Ask. `/api/story` returns summary, relative time, figures, timeline, why.
- Scraped HTML summaries/bodies cleaned at ingest and display (`plain_text`), numeric/named entities decoded, tag boundaries become spaces; whitespace-only normalization on re-ingest updates body silently (no revision/correction bump).
- Verified: 96 tests, clippy clean, screenshots in /tmp/opencode/ui2-shots (desktop/mobile feed, story, design study), /design and /feed 200.

## Full fresh review 2026-12-30 (task list)
Whole-project review written to `docs/review-2026-12-30-full.md` with 31 ordered tasks (T01..T31). Headline findings: SSRF guard bypass via userinfo/IPv6 hosts (T01); smoke_clean/release gate broken and root config.toml polluted (T02); no automatic ingest or head refresh, page 1 sealed forever (T03); DB mutex held across model calls (T04); HTTP server has no timeouts/limits and HEAD sends body (T05); no article fetch, clustering, sources/preferences UI, or automatic scout/tuner loops (T07-T16). Quick answer on freshness: content updates only on manual `rainbow ingest`; no timer or poller is running.

## Task T01 fixed 2026-12-30
SSRF guard now parses authority canonically (rejects userinfo, validates bracketed IPv6, rejects private/link-local/ULA/multicast/CGNAT ranges), fails closed on resolution and pins curl with `--resolve`; media imports use the same pin. 97 tests, clippy clean, E2E in /tmp/opencode/e2e-t01 proved userinfo and `[::1]` blocked while a public BBC fetch works.

## Task T02 fixed 2026-12-30
smoke_clean now writes its user marker into `$RAINBOW_HOME/config.toml` (valid `[ingest] max_per_feed` key) instead of the repo root, and checks the new feed card markup instead of the removed h1. Root `config.toml` removed from git and ignored. Smoke passes; release receipt all 6 gates ok.

## Task T03 fixed 2026-12-30
serve() now starts an in-process scheduler (config: scheduler.enabled, ingest.interval_secs, ingest.head_refresh_secs; default 600 s) doing conditional ingest, worker drain and head-page refresh. Page 1 re-seals only when newer stories exist and the window passed; /feed?refresh=1 forces it; pinned page 1 shows a "Newer stories" link; anchor fallback recomposes a conflicting page. 98 tests, clippy clean, E2E /tmp/opencode/e2e-t03 and /tmp/opencode/e2e-t03s.

## Task T04 fixed 2026-12-30
Open a SQLite connection per request instead of holding one global mutex; WAL + busy_timeout=5000. E2E /tmp/opencode/e2e-t04: /feed 200 in 4 ms while a 6 s fake model ask was in flight. 98 tests, clippy clean.

## Task T05 fixed 2026-12-30
HTTP intake now bounds line/header/body sizes, sets read/write timeouts, caps connections at 64 (503 when full), returns 400 for malformed requests and suppresses HEAD bodies. 99 tests, clippy clean, E2E in /tmp/opencode/e2e-t05.

## Task T18 fixed 2026-12-30
Body/summary text is cleaned at display and by schema v2 one-time migration (reindexes FTS, keeps pre-migration backup). strip_tags no longer eats plain `<` comparisons. 100 tests, clippy clean, E2E /tmp/opencode/e2e-t18 showed 0 dirty rows.

## Task T17 fixed 2026-12-30
ingest.timeout_secs, ingest.max_per_feed, ui.theme and ui.layout are wired (clamped) and tested. 101 tests, clippy clean, E2E /tmp/opencode/e2e-t17.

## Task T11 fixed 2026-12-30
Save validates story existence, unsave and saved-ids endpoints added, Saved page uses Remove and feed hydrates saved buttons. 102 tests, clippy clean, E2E /tmp/opencode/e2e-t11.

## Task T06 blocked 2026-12-30 (owner decision)
LAN mutations are unauthenticated. Fixing this needs a product decision: require pairing cookie/bearer for writes (depends on T12 browser pairing flow) or accept open writes on the private LAN. Live bind is 0.0.0.0 for phone access, so I did not guess.

## Task T07 fixed 2026-12-30
Opt-in bounded article fetch with conservative extraction, article_texts store (with failure records), full-text display and description-only notice. 103 tests, clippy clean, E2E /tmp/opencode/e2e-t07 extracted two real BBC articles.

## Task T08 fixed 2026-12-30
Conservative title clustering: one feed card per event, Other sources linked list in story page/sheet, why reports independent-source count or counted-once uncertainty. 104 tests, clippy clean, E2E /tmp/opencode/e2e-t08.

## Task T09 fixed 2026-12-30
Sources, Settings and Preferences pages plus APIs are live: health list, add/toggle/delete/import/export, explicit topic weights with diary removal. 105 tests, clippy clean, E2E /tmp/opencode/e2e-t09.

## Task T10 fixed 2026-12-30
Feedback controls in story page/sheet, topic adjust, diary undo, reset learned state; first Save records useful feedback. 106 tests, clippy clean, E2E /tmp/opencode/e2e-t10.

## Task T12 fixed 2026-12-30
/pair page plus /api/pair now issues a 30-day HttpOnly SameSite=Lax rainbow_pair session cookie (random token row); media auth accepts it. 107 tests, clippy clean, E2E /tmp/opencode/e2e-t12.

## Task T13 fixed 2026-12-30
Starter pack expanded to 19 verified feeds covering world, us, ai-tech, science, education, math, astronomy, community; per-topic counts shown on install. 107 tests, clippy clean, E2E /tmp/opencode/e2e-t13.

## Task T14 fixed 2026-12-30
Init template includes local provider example; validate reports per-task strategy; live config enables ask/research model strategy against 127.0.0.1:9292 (extractive fallback intact, figures extractive). 108 tests, clippy clean, E2E /tmp/opencode/e2e-t14.

## Task T15 fixed 2026-12-30
Research is a queued job with a background worker, persisted in research_runs; Ask and Go deeper are available in the full-screen sheet and poll for results. 109 tests, clippy clean, E2E /tmp/opencode/e2e-t15.

## Task T16 fixed 2026-12-30
Scheduler runs maintenance: experiment finalize/propose, Scout sweep, daily 0600 private-report.md in data folder; weekly worth-it prompt on Preferences. 110 tests, clippy clean, E2E /tmp/opencode/e2e-t16.

## Tasks T19, T20, T22, T24, T25, T30 fixed 2026-12-30
Friendly 404s and JSON POST 404; indexes plus lite feed loader; unique temp header paths; doctor reports schema/sources/scheduler/models/disk; README and serve banner updated; backup units installed and timer enabled. 112 tests, clippy clean.

## Tasks T25/T26 fixed 2026-12-30
Backup timer installed and enabled (next run 03:15, one manual run produced data/backups/rainbow-20261230-090954.sqlite3). Release rebuilt and re-cut (rainbow-release.tar.gz 1.7M); receipt all 6 gates ok.

## Tasks T21 and T27 fixed 2026-12-30
Ingest fetches up to 3 sources in parallel with sequential writes, source backoff 300s-3600s with skip; pairing hashes moved to SHA-256 with 10/min rate limit. 114 tests, clippy clean, E2E /tmp/opencode/e2e-t21.

## Task T31 fixed 2026-12-30
Previous/Next pager links and sheet Tab focus trap. 115 tests, clippy clean, E2E /tmp/opencode/e2e-t31.

## Task T29 partial 2026-12-30
Moved ui.css and ui.js into the rainbow-ui crate (exports CSS/JS; rainbow-cli depends on rainbow-ui). Remaining: split the rest of main.rs into the architecture crates and add HTTP integration tests. T28 CSP hardening still open.

## Phase check 2026-12-30 (post-CI-fix)
All plan phases 0-4 and 6 gates are recorded as passed in status.tsv (36 done).
First unpassed phase is Phase 5 (E03, X02), plus X01 in Phase 3 evidence and
R03: all four remaining packets are blocked on owner decisions/hardware, not
code: E03 needs a TTS install decision (espeak-ng/piper), X01 needs a TLS
decision (no TLS crate in offline cache, std-only server), X02 needs a
licensed fixture clip + ffmpeg, R03 needs a physical phone. CI is green
(run 52768677319 after b392dda). Stopping here rather than guessing.
Post-closure follow-ups still owed when unblocked or separately chosen:
T28 CSP hardening (remove unsafe-inline), T29 remainder (split main.rs,
HTTP integration tests), and the UI design study with multiple options.

## Third whole-project review 2026-12-30
Fresh review written to docs/review-2026-12-30-third-full-review.md.
Verified: cargo test --workspace 115 pass. Findings as tasks
T32-T44 (CSP unsafe-inline still present, 13 stub crates with all
code in 10,821-line main.rs, no HTTP integration tests, stale
subject_redirects in architecture.md, unmeasured perf budgets,
no complete contrast table, no live eval or live article-fetch
evidence, design study predates T10-T31). E03/X01/X02/R03 remain
blocked on owner decisions/hardware, unchanged.

## Phase re-check 2026-12-30 (second run)
Re-read plan, status.tsv, handoff. Phases 0-4 and 6 gates passed
(36 done). First unpassed phase is Phase 5 (E03, X02); X01 also
open. All four remaining packets (E03, X01, X02, R03) blocked on
owner decisions/hardware, not code. No build possible without
guessing; stopping. New buildable work is in the third review:
docs/review-2026-12-30-third-full-review.md, tasks T32-T44.

## Owner directive (2026-12-30, standing) — do not stop improving
Do not stop improving the system until the owner tells you to stop.
Keep reviewing the whole project, creating new tasks for
improvements, and building them in order, with the full closure
gate at the end of every packet. Phase-gate blockers (E03, X01,
X02, R03) do not end the work: build the next buildable task
instead (third review, docs/review-2026-12-30-third-full-review.md,
tasks T32-T44), then review again and create more tasks.
Never push unless asked. Never restart llama-swap or
factory-agents. Never touch ~/factory/private.

## T32 CSP hardening built 2026-12-30 (not a status packet; committed locally, not pushed)
SECURITY_HEADERS no longer uses 'unsafe-inline' for script-src or
style-src. CSS/JS are served as /assets/ui.css and /assets/ui.js from
rainbow-ui, the pre-paint boot script as /assets/boot.js (layout_script
now returns the config-injected JS). All generated HTML uses
data-action/data-id/data-kind delegation in ui.js (click, submit and
change handlers); story-page ask/research/speak now live there too.
Three inline style= attributes became .panel-flush. New test
t32_csp_has_no_unsafe_inline_and_assets_carry_behaviour; stale
onclick assertions updated. Evidence: E2E /tmp/opencode/e2e-t32
(release binary, seeded temp home) - CSP header strict, all three
assets 200, feed and story pages 0 inline markers, data-action
present, POST /api/save 200. Gates: fmt clean, clippy -D warnings
clean, 116 tests pass, validate_build ok.
Next buildable: T33 is subsumed by T32 (no inline scripts remain);
next is T34/T35 (crate split + HTTP integration tests) per third
review, or UI redesign. Phase 5 packets still blocked as above.

## T35 HTTP integration tests built 2026-12-30 (not a status packet; committed locally, not pushed)
crates/rainbow-cli/tests/http.rs: spawns the real binary on an ephemeral
port with a temp home, speaks raw HTTP. Four tests: route table statuses
+ CSP/nosniff on every route (and no unsafe-inline, T32 regression guard),
cross-site POST 403 vs same-origin save 200, pairing flow (bad code 403,
good code 200 + HttpOnly rainbow_pair cookie), sealed page byte-identical
on repeat + beyond-end page 200 with no story links. Self-review caught
two clippy format_push_string / items_after_statements issues, fixed.
Gates: fmt clean, clippy -D warnings clean, 120 tests total
(116 unit + 4 HTTP), validate_build ok.
Next buildable: T34 crate split (guarded by these tests), then T36-T44
per third review, or the UI redesign. Phase 5 packets still blocked.

## T36 subject_redirects removed 2026-12-30 (docs only; committed locally, not pushed)
Architecture table row deleted; decision recorded in docs/decisions.md
(clustering computed on read from URL-keyed stories, no persistent
subject rows, nothing to merge). Gates: fmt clean, tests pass,
validate_build ok. Next buildable: T37 perf_check.sh, then T38, T40-T44
(T39 needs owner go-ahead for live llama-swap run; T42 needs scheduler
live verification).

## T37 perf budgets measured 2026-12-30 (committed locally, not pushed)
scripts/perf_check.sh seeds 500 synthetic stories (512 total with
fixtures) in a temp home and times 5 runs per endpoint over real HTTP.
2026-12-30 release binary: /feed median 1.2 ms (budget 10 ms, pass),
/story/1 median 3.8 ms, /api/story/1 median 3.8 ms. Client-side
budgets (first paint, frames, memory, JS bytes) still unmeasured;
recorded here as open, not asserted. Gates: fmt/clippy clean, tests
pass, validate_build ok.

## T38 contrast table recorded 2026-12-30 (committed locally, not pushed)
scripts/contrast_check.py parses the live ui.css palettes and computes
WCAG ratios for 10 pairs x 2 themes. All 20 pass: weakest are light
muted text 7.27:1 (need 7) and light focus ring 4.50:1 (need 3).
Table recorded in docs/ui.md §13. Gates: fmt/clippy clean, tests pass,
validate_build ok.

## T41 design study refreshed 2026-12-30 (committed locally, not pushed)
Eight fresh screenshots (Reading/Index x light/dark x 1280/390) taken
from the release binary on a seeded fixture home, archived in
docs/shots/t41/. All study claims re-verified; feedback row, pager
and focus trap noted as additions. Fixed a real defect: /design's
tab buttons used inline onclick handlers blocked by the T32 CSP, so
tabs were dead. Moved tab logic to crates/rainbow-ui/src/design.js
(/assets/design.js), buttons now use data-action delegation. Live
check: /design 200, /assets/design.js 200, 0 onclick in served HTML.
Test t41_design_study_uses_external_js_no_inline_handlers. Gates:
fmt/clippy clean, 122 tests pass, validate_build ok.

## T42 freshness path verified live 2026-12-30 (committed locally, not pushed)
Release binary, temp home /tmp/opencode/e2e-t42, scheduler enabled
(interval 2s, head_refresh 1s), seeded fixture feed. Page 1 delivered
and sealed. Inserted "T42 FRESH MARKER STORY" directly; re-GET /feed
was byte-identical to the first delivery (sealed, marker absent).
After one scheduler tick (log: head_refreshed=true), /feed?refresh=1
redirected to /feed which now contained the marker (bytes 7444).
Note: the quiet "Newer stories" link only renders when page 1 is full
(20 ids); with 12 seed stories the scheduler re-seal is the path
exercised. That condition is intentional, not a defect.

## T44 docs audit 2026-12-30 (committed locally, not pushed)
Audited docs and code comments for stale claims. Fixes: handoff U01
"500-story and screenshot acceptance not yet run" marked superseded
by T37/T41; main.rs handle_request comment "Host check is
informational" corrected (I07 Host/Origin checks are enforced, 403
on mismatch). Review docs (docs/review-*) and dated seam notes are
historical records and left verbatim by design. No other stale
claims found in docs/*.md or code comments beyond those two.

## T34 crate-split progress 2026-12-30 (committed locally, not pushed)
Split monolithic main.rs into real architecture crates. Each step kept the
full gate green (fmt, clippy -D warnings, cargo test, validate_build) and
committed separately. Extracted so far: rainbow-core, rainbow-fetch,
rainbow-extract (parse_feed/significance/article), rainbow-config (pure
config helpers), rainbow-store (schema/migrations/insert_story),
rainbow-llm (provider adapters + chat_completion + strategy),
rainbow-enrich (extractive figures), rainbow-intel (M03 comparison + L03
trends). main.rs: 10,821 -> 9,047 lines. 122 tests, none lost.
Gotcha hit twice: a multi-line #[allow(...)] attribute above a moved fn
was left dangling in main.rs (backward-walk only caught single-line #[);
always re-run clippy on BOTH crates after a move and amend before moving on.
Remaining T34 bulk is tightly coupled to main's DB/orchestration: handle
(914-line HTTP entry), job queue (run_one_job->cmd_ingest/research_story),
maintenance_tick (calls experiments/scout/report), and the HTML rendering
layer. These need an architectural seam (a store/context object passed into
rainbow-server/rainbow-engine) rather than piecemeal moves; tracked as a
follow-up task, not started. T34 is paused at a safe committed state.

## Starter-pack source verification 2026-12-30 (committed locally, not pushed)
Added 9 verified RSS feeds to STARTER_OPML (BBC/Guardian/NPR/NYT + Al
Jazeera, France24 for world; MIT TR/Wired/HN/Lobsters + Ars Technica,
The Verge for ai-tech; Quanta/ScienceDaily + Phys.org, New Scientist for
science; PBS/Politico + NBC, CBS for us; NASA/Sky+Telescope + EarthSky
for astronomy). Each was probed with curl AND re-fetched through the
real Rainbow ingest path in a temp home (RAINBOW_HOME): all 9 returned
stories. Starter pack is now 28 sources; opml_roundtrip count updated.
Dropped: arXiv math (rss.arxiv.org/rss/math). It serves 200 + valid RSS
but the body is 1.6 MB, over the deliberate 1 MB --max-filesize fetch
guard, so Rainbow rejects it (curl exit 63). The guard is not weakened.
The capped export.arxiv.org API query for cat:math returns a near-empty
feed; only specific subcategories (e.g. math.NT) return data, and
arXiv is a preprint list rather than news, so math keeps Terence Tao.
Lesson: a feed that curl-200s can still fail Rainbow's size/SSRF guards;
verify through the real fetch path, not curl alone.
Live sync 2026-12-30: ran `rainbow sources install` against the live DB
(RAINBOW_HOME=~/rainbow/data) after backing it up to
rainbow.sqlite3.bak-2026-12-30-srcsync. It added exactly the 9 verified
feeds (url is UNIQUE, INSERT OR IGNORE), live total now 29. The running
server's 10-min scheduler will fetch them on its next tick; no manual
ingest forced to avoid write contention.

Continuous-improvement backlog lives in docs/build/improvements.md (done + open items).

Live sync 2026-12-30 (2): `rainbow sources install` added The Hechinger
Report and BBC Education to the live DB (backup rainbow.sqlite3.bak-2026-
12-30-edusync); live total 31. Education topic now 4 sources.

## Live feed kept running as a systemd user service 2026-12-30
The live server was found DOWN (nothing on 8181) and the 11 new sources had
never been fetched. Restored it and made it persistent so it stays up except
during deploys, per the owner's request (phone loads over the LAN):
- Added deploy/rainbow.service (systemd user unit, mirrors the backup-unit
  convention: RAINBOW_HOME=%h/rainbow/data, release binary). ExecStart
  `serve 0.0.0.0:8181`, Restart=always, RestartSec=5, enabled so it starts at
  boot (linger is already on). Installed to ~/.config/systemd/user/ and
  started. Commit aa4fa33.
- Verified: active (running), listening on 0.0.0.0:8181, /feed returns 200.
  LAN address this boot (redacted; phone loads the feed on it).
- The scheduler sleeps a full interval (10 min) before its first ingest, so an
  initial `rainbow ingest` was run once by hand to pull the new sources in
  immediately; after that the service's own scheduler keeps it fresh.
Operational note for deploys: after `cargo build --release`, run
`systemctl --user restart rainbow` to pick up the new binary. Do NOT leave a
stray `setsid ... serve` from a previous session running alongside the service.

## UI fixes + perf pass 2026-12-30 (owner-reported)
Owner reported three things from the phone: the "Newer stories" button felt out
of place and inert; clicking a story did not open the read view; and the UI
should feel near-instant. All three addressed:
- Click bug (root cause): ui.js's delegated click/save/listen/feedback/submit/
  change handlers were defined OUTSIDE the IIFE that defines openSheet, save,
  speakStory, feedback etc., so every action threw `ReferenceError: openSheet
  is not defined`. HTTP e2e tests cannot catch this (no JS execution). Fixed by
  wrapping the whole file in one IIFE scope; the keydown `l` handler now calls
  speakStory directly (it had called window.speakStory). Verified with headless
  Chrome via CDP: title click AND card-body tap open the sheet, zero JS errors.
- Whole card tappable: card_inner's <article> now carries
  data-action="open-sheet" (previously only the title <a> did). The card already
  had cursor:pointer. Inner buttons (save/listen) still win because the
  delegation uses closest('[data-action]').
- "Newer stories" button removed (owner decision, recorded in decisions.md).
  Clean visits to /feed call maybe_refresh_head_visit(): cheap window+newer
  checks first, full learned ordering computed only when a recompose will
  actually happen. The scheduler still recomposes every 10 min; the visit check
  only closes the gap between ticks. The ?refresh=1 override is kept.
- Perf: ui.css/ui.js are content-versioned (?v=FNV hash) and served immutable
  (max-age=1y) so repeat loads are cache hits and deploys land immediately.
  boot.js/design.js: max-age=300. Favicon inlined as a data-URI SVG (no request,
  no 404). layout_script() called config_entries() twice per request; now once.
  Server-side /feed ~1.9ms, assets ~0.7ms (loopback).
- Tests: +3 (ui_clean_visit_refresh_is_gated_by_window_and_new_stories,
  ui_assets_are_content_versioned_and_favicon_inlined,
  http_feed_whole_card_opens_and_assets_cached). 132 total. Gates green.
Note: the phone may have cached the OLD buggy ui.js before this deploy; the
versioned URL (?v=) forces the fixed ui.js on the next load.

## E2E coverage for on-demand paths, 2026-12-30

Three more real-socket tests (15 e2e total, 135 workspace): ask grounded
answer + E02 abstain, research job lifecycle (POST queues, the job worker
thread in serve() drains it even with the scheduler off, result served,
404 for unknown stories, "none" for never-queued), and anchor resume
(302 to the sealed page holding the story; unknown anchor falls through to
the normal feed). Facts worth keeping: research jobs run on spawn_job_worker
(2s poll, unconditional in serve), NOT the scheduler; POST endpoints need an
Origin header matching the base or they are rejected as cross-site; the
fixture corpus (12 stories) fits one sealed page, so anchors always resolve
to page 1 in tests.

## Synthesis direction + S01 retention, 2026-12-30

Owner direction (decisions.md): build grounded fact-focused story summaries and
a per-story "how coverage differs" note, download full articles where services
allow, and keep storage bounded by removing old stories. Specced in
docs/synthesis.md; packets S01-S04 in work.md (registry now 44 packets).

S01 (done): automatic retention.
- `retention.story_days` config (default 30 when unset, 0 disables; added to
  KNOWN_KEYS in rainbow-config, parse path tested).
- `prune_old_at` now cascades to article_texts, research_runs, embeddings and
  orphan feedback. story_revisions stay (citations point at them; L04 audit).
- `auto_prune_if_due` runs at most once a day (maintenance-table state key
  `last_auto_prune`), called from the scheduler loop after maintenance_tick.
- DEFAULT_CONFIG_TEMPLATE ships `[retention] story_days = 30`.
- Verified end-to-end in a temp home via the real CLI (fixture corpus uses a
  fixed past clock, so a prune 30 pass removes all unsaved fixtures; cascade
  and saved-keep confirmed).
- Live config (data/config.toml) now carries the explicit retention section.

S02-S04 next, in order: story gists (job worker + summary task), how-coverage-
differs comparison, live rollout with the model. Also open: README polish task
(improvements.md ## Open, owner 2026-12-30: product-page quality).

Deploy note: the scheduler prunes on its next tick after deploy; the live DB's
stories are all from 2026-12-29 onward, so a 30-day window removes nothing yet.

## S02 story gists closed 2026-12-30

Grounded-or-absent gists built per docs/synthesis.md §4:
- `story_summaries(story_id, revision, body, model, citations, created)`,
  SCHEMA v3 (idempotent migration, pre-migration backup), covered by the S01
  retention cascade. Pinned to the revision it was written from; a corrected
  story shows no gist until a new one exists.
- `summary@1` prompt on the same provider seam as ask/research/figures;
  `agent.summary.strategy` + `model.summary.*` + daily budget via
  resolve_strategy (exhausted budget falls back extractive).
- Generation only in the job worker (`kind='summary'` via run_one_job); the
  scheduler enqueues up to 10 head stories per tick that lack a
  current-revision summary. Read path never calls a model.
- Model path: only sentences whose numbers/quoted spans appear verbatim in
  the stored text survive the guard; INSUFFICIENT or all-guarded-out falls
  back. Extractive fallback: validated top sentences at exact offsets.
  Thin sources (<160 chars) get no gist. No matching validated passages:
  no gist, never an invention.
- Read page "The gist" panel: plainly labelled generated (model named, or
  "selected from the stored text by code, not a model"), passages cited as
  blockquotes linking to the publisher. /api/story carries `gist`.
- Tests: 6 unit (guard, extractive validation-or-none, thin source, job
  lifecycle + revision pinning, enqueue skip/cap, panel render) + 1 HTTP
  e2e (thin fixtures honestly get no gist through the real worker).
  129 unit + 16 e2e green; fmt/clippy clean; validate_build ok;
  check_packet S02 pass. Temp-home e2e rendered the panel with a
  publisher-linked citation through the real server.
- Gotcha hit: a stale test server from an earlier attempt held port 8199 and
  served the old binary; always kill the exact test PID and check the bind
  log, and never `pkill -x rainbow` (it hits the live service too).

S03 next (how-coverage-differs comparison), then S04 live rollout, then the
README polish task.

## S03 how-coverage-differs closed 2026-12-30

Grounded-or-absent coverage comparison per docs/synthesis.md §5:
- `story_comparisons(story_id, revision, body, model, citations, created)`,
  SCHEMA v4 (idempotent migration + pre-migration backup), retention cascade
  covers it. Pinned to the revision; a corrected story shows no stale panel.
- `comparison@1` prompt on the same provider seam as the other tasks; daily
  budget via resolve_strategy; `agent.comparison.strategy` / `model.comparison.*`
  accepted by the generic config rules. validate and doctor now report the
  summary and comparison tasks too.
- Gate: built only when the story has >=1 independent related version
  (same_event cluster; wire copies with independent=0 do not count). The
  single-source case renders a panel that says every stored version traces to
  one origin and stops — no manufactured balance. No related versions: no panel.
- generate_comparison: grounded only in the cluster's stored texts. Thin
  sources (<160 chars) excluded. Model path keeps only guard-passing lines
  (numbers/quotes verbatim in the combined cluster text); INSUFFICIENT or any
  failure falls back. Extractive fallback = each source's best sentence,
  validated at exact offsets; fewer than 2 validated passages means no
  comparison. Citations are offset-validated passages pointing at each
  cluster member's story.
- Job worker handles kind=comparison; the scheduler enqueues up to 10 head
  stories per tick that have an eligible cluster and no current-revision
  comparison. Read path never calls a model.
- Read page renders "How coverage differs" under "Other sources", labelled
  generated (model named, or "selected by code, not a model"); citations link
  to each cluster member's story page. /api/story carries `comparison`.
- Tests: 4 unit (cluster gate + single-source note, extractive generation with
  per-citation validation, job lifecycle + revision pinning, enqueue gating)
  + 1 HTTP e2e (the fixture wire-copy pair says single-source; an unrelated
  story gets no panel; API null). 133 unit + 17 e2e green.
- E2E temp home /tmp/opencode/rb-s03: the real worker generated the extractive
  comparison for a seeded clustered pair; the page rendered the panel with
  per-source lines and linked citations; the API returned it.
- Gates: fmt/clippy -D warnings clean, validate_build ok, check_packet S03 pass.

## Owner clarifications recorded 2026-12-30 (decisions.md)

- Color: ui.md §2 had misquoted the owner ("no color at all"). The owner's
  actual principle: not cliché and on the nose, nothing rainbow-everywhere,
  but tasteful designed color/gradients are welcome when they add value and
  keep the instant feel. ui.md §2 and the AGENTS.md rule line were rewritten
  to match (commit 70a87cf).
- README: its own contained product page, not a brief-heavy doc-link list;
  screenshot/demo and maybe diagrams (tracked in improvements.md).
- Local LLM agents: okay at ANY stage, not just crawling/ingestion/processing
  — ranking, importance, source discovery included ("if ... can be better with
  agents then let's go, and anywhere else too"). Standing rules still apply:
  grounding guards, budgets, fetch guards never weakened, ranking/threshold
  changes validated with the eval harness and recorded. Prefer the
  already-loaded model on the shared GPU.

S04 next (live rollout with the model), then the README polish task.

## S04 live rollout closed 2026-12-30

- Live config (`data/config.toml`, backup `config.toml.bak-2026-12-30-s04`):
  article fetch enabled (owner-approved 2026-12-30, guards unchanged: 1 MB cap,
  SSRF block, per-ingest limit, no sessions, no bypassing refusals; cap 5 per
  ingest), summary + comparison strategies on, all four model tasks (ask,
  research, summary, comparison) pinned to `strata-qwen4` at the llama-swap
  loopback endpoint. Pinning matters: llama-swap routing runs each big model
  alone on the 3090, so targeting a different model would evict the loaded one
  (the host session's). `validate` accepts all keys; provider available on
  every task.
- Live samples verified: story 906 (Lemmy.world, Iranian army statement) got a
  `strata-qwen4` gist whose facts all trace to offset-validated citations
  (checked by hand against the stored body); story 208 likewise. Scheduler
  enqueued 10 head summaries in one batch; budget_claims shows model use is
  bounded. Thin-source guard confirmed live: a comparison job for the thin BBC
  version of a 2-source cluster abstained honestly, no model budget wasted.
- Comparison on a real cluster: after `rainbow fetch-article 12` filled the
  thin BBC body (4969 chars, same guarded path as ingest), story 12's
  comparison against the Lemmy.world version generated on the model path.
  Hand-checked: per-source framing, agreed vs one-source-only claims, the
  forum post flagged as a non-original repost; every entity (Paul Spain /
  Gorilla Cyber Security, Artex, Jake Moore, MicroWave, Gemini 4
  Hydrogen/Carbon, DeepSeek, MoonShot) present in the stored cluster texts.
  Sample recorded in improvements.md ## Done.
- Code added during rollout (gates re-run, committed with S04):
  - `rainbow fetch-article <story_id>`: on-demand guarded fetch for one story
    (SSRF check, size cap, no sessions), reusing maybe_fetch_article.
  - `split_sentences` fix: a terminator only ends a sentence when whitespace,
    end, or a closing quote/bracket follows, so dots inside words ("Lemmy.world")
    no longer fragment model lines into "world:** ..." scraps. Found by
    hand-checking the first live comparison. Regression test added
    (split_sentences_keeps_dots_inside_words_intact).
- Gates: fmt/clippy -D warnings clean, 134 unit + 17 e2e pass, validate_build
  ok, check_packet S04 pass. Deployed: service active on the new binary, feed
  200. Storage bounded: retention story_days=30, cascade covers comparisons.

## README polish closed 2026-12-30

README rewritten as a self-contained product page per the owner's guidance:
value proposition up front, screenshots (feed + story, light and dark, from
the synthetic fixture corpus captured with headless Chrome, stored in
`docs/img/`), what-you-get bullets, pipeline diagram, grounded-by-design,
quick start, honest status; brief references reduced to one line; doc links
demoted to a short "Going deeper" list. Task moved to improvements.md ## Done
with evidence. Gates re-run green (134 unit + 17 e2e, validate_build ok);
screenshots verified by reading them back in both themes.

Next: review the whole system for more work per the standing direction
(sources, processing, e2e coverage, UI, performance).

## Thin-member auto-fill closed 2026-12-30

`fill_thin_members` (called from generate_comparison): when article fetch is
opt-in on, a thin cluster member's full text is fetched through the same
guarded path ingest uses, max 2 per call, tried once per story (stored
failures not retried). Unit test (guarded failure, no retry) + temp-home e2e
(worker fetched once, recorded DNS failure, comparison abstained honestly).
Gates green (135 unit + 17 e2e). Deployed with the next commit.

Next candidates from the system review: more verified sources for the thin
topics (math, community), gist backfill for saved stories.

## Sources 34 -> 37 closed 2026-12-30

Starter pack now 37: arXiv math.HO (math), Slashdot + Kottke (community).
Verified through the real ingest path in a temp home; rejected candidates and
reasons recorded in improvements.md (403s not bypassed, HN has no body, full
arXiv math listing over the 1 MB guard). Pack count test updated to 37;
README counts updated. Live DB has the three sources. Gates green; committed
and deployed.

Next: gist backfill for saved stories; performance review of the feed query.

## Saved-gist backfill + thin-job cycling closed 2026-12-30

enqueue_saved_summaries (newest first, cap 5/tick, skips summarized/pending/
thin) wired into the scheduler tick; both enqueue paths now skip thin stories
so below-floor stories stop cycling failed jobs. Unit + temp-home e2e with a
2s scheduler verified the wiring end to end. Gates green (136 unit + 18 e2e).
Committed and deployed.

Next: performance review of the feed query and read path.

## X01 closed 2026-12-30 (audit reopen resolved)

The audit reopened X01 (no TLS server). Closed via the architecture §7
"configured trusted local proxy" route: new e2e
`x01_https_local_test_through_a_trusted_local_proxy` (openssl self-signed
cert + socat OPENSSL-LISTEN,verify=0 proxying to the server; curl verifies
the cert and gets the feed over TLS; skips when a tool is absent). Pairing
expiry/revocation, asset auth and cross-device anchors were already covered
by unit/e2e tests; pairings table confirmed in the live DB. No serving-path
code changed, so no redeploy needed. Proxy recipe recorded in status.tsv.

Next: X02 (media pipeline) — needs a licensed fixture clip and ffmpeg; check
availability before scoping.

## X02 closed 2026-12-30

Fixture media generated with ffmpeg (project-owned; fixtures/media/ with a
provenance README). `rainbow media import` accepts local file paths (owner's
own files; URL inputs keep the pinned fetch). e2e proves import, re-encode to
fixed dimensions, accessible controls, no autoplay, credit, and serving from
our own copy. Gates green (136 unit + 20 e2e). Committed and deployed.

Next in registry order: X03 (embedding provider and search reindex) — an
in-process CPU route already exists (rainbow-hash-v1); check what the gate
still requires. Then X04 (self-setup/portable install), R00 (release profile).

## Comparison e2e closed 2026-12-30

`http_comparison_panel_renders_with_linked_citations` (tests/http.rs): seeds
a two-source cluster in a temp home, runs the real worker, asserts per-source
lines + citation links + API model. 18 e2e total. Gates green; committed and
deployed.

## esc_md rendering fix closed 2026-12-30

Model-generated gist/comparison text showed literal `**` asterisks on the
story page. `esc_md` (rainbow-core) escapes first, then pairs `**` into
`<strong>`; unpaired markers stay literal, injection-safe (unit-tested).
Applied to the gist body and comparison lines; live page verified. Gates:
fmt/clippy clean, 134 unit + 17 e2e pass. Committed with the improvements.md
record.


## Design study fixed + directions made distinct 2026-12-30

Owner reported /design broken. Cause: the app's strict CSP (style-src
'self', T32) silently blocked the study's inline <style>, so the page
rendered unstyled with all panels stacked. Fix: styles moved to a
same-origin /assets/design.css (same external-asset pattern as ui.css and
design.js), tabs deep-link via #a/#b/#c, e2e asserts the assets serve with
the right content types. Directions made truly distinct: A Broadsheet
(warm paper, serif) unchanged; B Wire (Index) now has its own surface in
both the study and the shipped ui.css — cool paper, steel accent, sans
display, tabular meta — light and dark palettes; C Night desk stays the
explored warm-dark alternative. contrast_check.py now measures all four
palettes; the first run failed two muted-text pairs and the tokens were
adjusted until all pass 7:1/4.5:1. Docs ui.md (§4, §13, §14) and
design-study.md rewritten to match. Evidence: screenshots of /design tabs
A/B/C and the shipped Index feed (temp home, port 18181); 137 unit + 21
e2e pass; fmt/clippy clean; validate_build ok; contrast script exits 0.
Committed d2cd9ab was the gist-lede UI commit; this change commits after.

Queue state: every registry packet is done except E03 (TTS, deferred by
owner) and R03 (blocked, needs a physical phone). Next improvement work
comes from docs/build/improvements.md ## Open and fresh system review.

## Topic browse shipped 2026-12-30

New /topics page (every topic with live counts) and /feed?topic=<t>
(one topic, learned feed order, offset pagination, browse list like
search — explicitly not sealed). Topics added to the global nav.
Unit + e2e coverage; screenshots in docs/shots/topics/. Committed and
deployed; live /topics and /feed?topic=world verified 200.

Remaining queue: only E03 (deferred TTS) and R03 (blocked, physical
phone) in the registry. Improvement candidates still open in
improvements.md ## Open: local-agent stages (LLM-assisted clustering
evaluation is the biggest), thin topics, T34 seam.

## Reading surface cleanup + clustering eval 2026-12-30

Owner feedback: cards clipped summaries with mid-phrase ellipses and the
read view was a dense block with raw links. Fixed and deployed:
sentence-aware card leads (truncate_lead in rainbow-core), readable_body
cleanup for bodies and summaries (boilerplate out, blobs regrouped into
paragraphs, bare URLs linkified server-side and in the sheet JS), and
figure extraction no longer turns "5 points | 0 comments" into a figure.
Live /feed and /story/906 verified after deploy. Owner principle (one
clean reading surface across sources) recorded in the README.

Clustering evaluation written: docs/eval-clustering-2026-12-30.md. The
model keeps same_event()'s 8/8 merges and recovers 26/40 near-miss
duplicates. Wiring it is a dedup-behaviour change: needs a decision entry
plus the loose-floor guard; left open in improvements.md.

Next candidates: wire the clustering seam behind a decision entry (eval
exists), more verified sources for math/community, or the T34 seam
refactor. Registry queue still only E03 (deferred) and R03 (blocked).

## S05 clustering seam + thin-topic source 2026-12-30

Model-assisted clustering is wired (S05, registry packet, decision entry in
decisions.md). Conservative seam per docs/eval-clustering-2026-12-30.md:
token rule stays the floor; only loose-floor pairs (different sources, >=2
shared title tokens, rule did not merge) are judged by strata-qwen4 via the
job worker; verdicts cached in cluster_judgments; only a cached "same"
merges (feed dedupe + related versions); no model on the read path; daily
budget 10. Live config enables cluster.strategy=model. Revert path:
agent.cluster.strategy=extractive. First live judgments not yet observed
(first scheduler tick after this deploy will enqueue them).

Thin topics: added London Math Society (verified via curl + real ingest in a
temp home). Quanta math category feed rejected (single stub item); Tildes
rejected (returns HTML). Sources now 39; Slashdot/Kottke/arXiv math.HO/LMS
await their first scheduler tick (service restarted 13:05, tick ~13:16).

Gates: fmt/clippy -D warnings clean, 142 unit + 23 e2e pass, validate_build
ok (45 packets), check_packet full suite passed. Committed after this note.

Next candidates: watch the first live cluster judgments for quality (any
bad merges -> tighten the floor or revert), LLM boilerplate extraction at
ingest, title cleaning, T34 seam. Registry queue still only E03 (deferred)
and R03 (blocked).

## S05 live evidence + jobs prune + health telemetry 2026-12-30

S05 verified live. The ~13:16 scheduler tick (service started 13:05:59) ran
on the S05 binary: all four pending sources fetched OK (Slashdot, Kottke,
arXiv math.HO, London Math Society; last_status=ok, fail_count=0) and it
enqueued 10 cluster jobs. The job worker drained all 10 (status=done) and
cached 10 cluster_judgments: 7 "same", 3 "different". Quality hand-checked:
the "same" merges form two coherent event clusters (a New Year prisoner-swap
cluster across CBS/France24/NBC/PBS and a Cuba-strikes cluster across
CBS/France24/Politico/Guardian); the "different" verdicts correctly kept a
Kyiv kindergarten strike and an unrelated BBC article out of the swap
cluster. No bad merges, so the loose floor stays as is.

Jobs prune (fabad18): the jobs table is payload-keyed so the story retention
cascade misses it, and every enqueue path only excludes queued/leased, so a
permanently-failed payload re-enqueued forever. `prune_finished_jobs` now
drops done/failed jobs older than 7 days each tick (recent finished + all
open jobs survive); unit test covers old-done/old-failed/recent-done and
queued/leased. Recorded the underlying churn as a backlog candidate.

Health telemetry (owner request 2026-12-30): clean reusable detection so
regular maintenance can spot problems without anyone asking. One
deterministic pass (`health_checks`, split into per-area helpers: sources,
feed, jobs, budget, disk) used by BOTH the new `rainbow health` command and
the scheduler tick, so on-demand and automatic checks agree. `rainbow health`
prints counts + issues and exits 1 on any error (scriptable). The tick logs
each issue as `scheduler: health [<sev>] <area>: <msg>`. Checks: enabled
sources failing (>=3 fails or bad status), never-fetched, stale (not fetched
in max(6*interval, 1h)); no story in 24h; job backlog >100 queued, leases
stuck past expiry, >20 failures in 24h; model daily budgets exhausted; disk
headroom (<100 MiB error, <500 MiB warn). 2 unit tests + temp-home e2e
(fresh home flags never-fetched + stale fixture feed, exits 1). Gates green:
fmt/clippy -D warnings clean, 145 unit + 23 e2e, validate_build ok.

Also pending deploy: the link-only readability fix (43085ed) stops Lemmy-style
link submissions rendering a raw link block. Committed; needs the release
rebuild + restart to go live.

Next: deploy everything (release rebuild + restart), confirm /story link-only
prose is clean and the tick logs health, then continue from improvements.md
## Open (LLM boilerplate extraction, attribute-junk cleanup, title cleaning,
T34 seam).

## Reading surface + topics UI + owner UI feedback 2026-12-30

Deployed and verified live this session (service active, feed 200 throughout):
- Link-only readability (43085ed): story 492 (pure Lemmy link submission) now
  renders an empty prose + "Open original" button, no raw link block.
- Jobs prune (fabad18) and health telemetry (37da311, e2edb93, f12e203): live
  `rainbow health` reads stories=1060 (24h=510), sources_healthy=38/38
  (fixtures excluded), disk 76 GB free; only warnings are the summary + cluster
  daily budgets exhausted (expected after today's 10 cluster + 9 summary jobs).
- S05 live evidence: the ~13:16 tick fetched all four pending sources OK and
  ran 10 cluster jobs -> 10 cached judgments (7 same / 3 different). Hand-check:
  the "same" merges form two coherent event clusters (New Year prisoner swap
  across CBS/France24/NBC/PBS; Cuba strikes across CBS/France24/Politico/
  Guardian); the "different" verdicts kept a Kyiv kindergarten strike and an
  unrelated BBC article out. No bad merges; loose floor stays.
- Attribute residue (777e8ae, 354f6f2): `strip_attr_residue` cleans
  `data-<name>="..."` runs in readable_body (prose+deck), figures_for_story and
  timeline_html. Stories 85/208/751/753 now render 0 junk fragments and keep
  legitimate figures. display_body deliberately untouched (grounding/thin
  checks need its exact text). One Hechinger story (753) whose extraction
  produced raw JavaScript still leaks (different pattern, risky to strip);
  recorded in improvements.md ## Open.
- Topics redesign (777e8ae): /topics is now a tile grid (name link + count pill
  + newest-headline preview), one column on narrow screens. Live: world 254,
  ai-tech 210, ...

Owner UI feedback this session (answered, not all actioned):
- "Night desk" (design-study option C) uses the IDENTICAL palette the shipped
  dark theme already adopted (#14120f bg, #ece6dc text, #e0a85e accent). The
  only Night desk extra is its metadata rail (sidebar). So the warm dark
  elements the owner likes ARE the shipped Dark mode.
- Sidebar "definitely a no on mobile": the rail exists only in the /design
  study mockup, never in the shipped app; the shipped app is single-column on
  mobile (Index collapses 2col->1col at 700px, Reading is 1col). Nothing to
  remove; if a night-desk mode is ever added, skip the rail (esp. on mobile).
- "Back to feed + close seem the same": in the reader sheet the top bar has the
  Rainbow logo (jumps to feed top) and Close (returns to your spot; Esc and
  outside-tap also close). They both leave the story but differ (home vs
  resume). Offered to simplify (drop the sheet's logo link) if the owner wants;
  not changed yet.

Resolved 2026-12-30: the ~13:41 tick fired and tick-level health logging is
confirmed live. It logged the two expected budget warnings (summary and cluster
daily budgets exhausted, extractive fallback) plus `scheduler: tick done`. The
same tick fetched all 12 owner-requested sources; `rainbow health` now reads
sources_healthy=50/50, stories=1371, only those two budget warns, exit 0, and
/topics renders the new topic tiles. Next: continue improvements.md ## Open.

## Owner source additions 2026-12-30

Added 12 feeds the owner asked for directly to the sources table (not the
public starter pack), across new topics: ny, health, sports, ham-radio, music.
Each was probed with curl and re-fetched through the real ingest path in a temp
home before adding (the improvements.md acceptance rule); the final 12-source
OPML ingested 289 stories in a clean temp home with correct topic assignment.
The rows live in the private DB (data/ is gitignored); `rainbow sources list`
shows them. The scheduler picks them up on its next tick; no restart needed.

The set includes hyperlocal and interest feeds the owner named. One first
hyperlocal candidate was a dead archive (last real post years ago, no feed on
the current site) and was swapped for one at the owner's suggestion; several
other probed candidates were bot-blocked, paywalled, empty or had no feed and
were not added.

Reminder: topic is assigned by the source row, not by content classification,
so a regional source's feed can carry some off-region items. That is the feed's
own content, not a mis-tag; unfollow or tune if it gets noisy.

## Job-queue cooldown 2026-12-30

Observed live: ten cluster jobs failed on daily-budget exhaustion (the GPU's
loaded model had also changed under us, but the budget gate is what stopped
them), and because the enqueue paths only skipped queued/leased payloads, the
same pair keys were re-enqueued every tick to fail again. Fixed with a shared
`job_active_or_failed_today` check used by the head/saved-summary and
comparison enqueue paths, and by extending the cluster candidate set the same
way: a payload whose job failed within the current budget day (UTC, matching
`claim_budget`'s `now/86_400` boundary) is left alone until the budget
refreshes. Research is user-triggered, not scheduler-driven, so it was left
as-is. Combined with the jobs prune (fabad18) the table stays bounded and
quiet. 2 unit tests (helper matrix + enqueue path); gates green: fmt/clippy
-D warnings clean, 150 unit + 23 e2e, validate_build ok. check_packet.sh is
not applicable (this is an improvements.md item, not a work.md packet). Needs
a release rebuild + restart to take effect in the live service.

**Deployed 2026-12-30:** release rebuilt and `systemctl --user restart
rainbow`; service active, /feed 200 in ~4 ms. The ten failed cluster jobs
(created 18:41 UTC on budget exhaustion) are now held by the cooldown until
the UTC day rolls over, so they will not re-enqueue and re-fail every tick.

## Link-only posts: evaluated, decided not to wire 2026-12-30

The open "link-only posts carry no readable content" item asked for an
evaluation before wiring ingest-time fetch of the URL embedded in Lemmy link
submissions. Evaluated against the live store and a probe with Rainbow's own
fetch settings; conclusion: do NOT wire it.

- Fresh count (100 Lemmy.world stories): only 22 are pure links (boilerplate +
  URL, no prose), and all 22 are in the `community` topic; 31 are text+link,
  21 text-only, 27 are image/meme posts with no URL at all (nothing to fetch).
  The earlier "75 link submissions, 14 with no text" count was off.
- Probe with Rainbow's UA (`Rainbow/0.1`) + 1 MB cap + hop-limited redirects:
  ~40% of a representative sample returned article text. AP, NYT and Techspot
  403 the non-browser UA; Wikipedia is over the 1 MB cap (curl exit 63); a
  Lemmy-to-Lemmy link returns Lemmy boilerplate; the Guardian returned a 3 KB
  stub; the successes included The Onion (satire) and a personal blog.
- Overlap: 5 of the 22 point at hosts that are already sources (duplicate or
  blocked); BBC is effectively covered via feeds.bbci.co.uk. The reliable news
  domains are already in the feed through their own RSS.
- Decision: keep the current honest zero-fetch behaviour (readability fix
  43085ed renders a link-only post as clean prose + "Open original" to the
  Lemmy post). Wiring an extracted-link fetch would add a wide SSRF surface
  and more per-ingest fetches for a marginal, unreliable gain. Matches "prefer
  removing" and "never weaken the fetch guard".

Evaluation: docs/eval-link-fetch-2026-12-30.md. Decision entry in
docs/decisions.md. Item moved to improvements.md ## Done. No code change, so
no redeploy needed; workspace gates re-run green (docs-only commit).

Next: continue improvements.md ## Open (Hechinger JS-fragment extraction in
rainbow-extract, thin topics, T34 seam) or a fresh whole-system review.

## Hechinger JS-fragment extraction fixed 2026-12-30

The open item "extraction produced raw JavaScript" (live story 753) is fixed
at the root cause, not at display. `parse_feed` ran `strip_tags`, which strips
tag brackets but keeps the text between them, so a feed body embedding a full
page or a Datawrapper-style chart widget stored the inline JS as prose. The
Hechinger feed still carries such an inline script today (a 1.7 KB chart
widget in the "College Closure Tracker" item).

Fix: a new `strip_non_text_blocks` helper in rainbow-extract removes
`script`/`style`/`noscript`/`svg` blocks from each feed item before any field
extraction (so content:encoded, content, description and summary are all
clean), applied to the JSON Feed `content_html` path too, and shared with
`extract_article` (which already did this for fetched pages). No display-time
regex, so no false positives on legitimate prose; the fetch guards are
untouched.

Evidence:
- Unit test `parse_feed_strips_inline_script_and_style_from_body` (RSS CDATA
  content:encoded, description fallback, JSON content_html).
- Temp-home e2e (`/tmp/opencode/rb-hechinger-e2e`): imported the real Hechinger
  feed, ingested through the real path with the release binary; 22 stories
  stored, 0 JS/DOM signals, prose intact, and the College Closure Tracker body
  clean.
- Deployed (service restarted onto the 13:57 build, feed 200). Cleared the
  Hechinger etag and re-ingested so the live 753 re-parsed: body 6628 -> 4669
  chars, corrected=1, revision=2, 0 JS signals; whole-store rescan of 1378
  stories shows 0 JS-contaminated bodies; live /story/753 renders clean.
- Gates: fmt/clippy -D warnings clean, 151 unit + 23 e2e + 2 core pass,
  validate_build ok (45 packets). check_packet.sh not applicable (improvements
  item, not a work.md packet).

Next: continue improvements.md ## Open (thin topics, T34 seam) or a fresh
whole-system review.

## FetchError display fixed 2026-12-30

Health flagged Lemmy.world as `error: curl exit 503`, which is impossible:
503 is an HTTP status, not a curl exit code. Root cause: `FetchError::Http`
displayed as "curl exit {code}", conflating server statuses with curl process
exits (Lemmy.world rate-limits with intermittent 503s; a direct probe showed
200/503/200 on consecutive tries, so it self-heals via backoff).

Fix: split the variant into `CurlExit(code)` (process failure: DNS, TLS, size
cap) and `Http(status)` (server status, now reads "HTTP {code}"). Display-only;
health checks compare last_status against ok/not-modified and never parse the
message text, and nothing pattern-matched the old string. Unit test asserts
both renderings.

Deployed (release rebuilt, service restarted, feed 200 in ~4ms). The next
scheduler tick retries Lemmy past its backoff, so the live last_status will
read "ok" or "error: HTTP 503" from then on. Gates: fmt/clippy -D warnings
clean, 151 unit + 23 e2e + 2 core pass, validate_build ok.

Next: continue improvements.md ## Open (local-agent stages, thin topics, T34
seam) or a fresh whole-system review.

## "Comments" feed placeholder fixed 2026-12-30

Whole-system review found the one clear content-quality signal left: Hacker
News and Lobsters describe a link submission with a placeholder description
(`<a href="…discussion">Comments</a>`); strip_tags reduced it to the lone word
"Comments", which the story page rendered as junk body text right above the
"Open original" button (and the card used as its lede). 80 live stories were
affected (59 HN + 21 Lobsters).

Fix: `readable_body` treats a body that is exactly "Comments" (case-insensitive,
trimmed) as empty, so those stories render the clean link-only state
(description note + "Open original"). It is display-time (fixes every existing
story, no re-ingest) and exact-match (no false positives on prose that merely
contains the word). Regression test covers the guard.

Evidence: unit test `readable_body_drops_bare_comments_placeholder`; full live
scan of all 80 affected story pages renders clean, 0 feed cards show a
"Comments" lede, and stories whose bodies legitimately contain "comments"
(376, 420) still render. Deployed (release rebuilt, service restarted, feed
200). Gates: fmt/clippy -D warnings clean, 152 unit + 23 e2e + 2 core pass,
validate_build ok. check_packet.sh not applicable (processing item).

Deliberately NOT wired (recorded in improvements.md ## Open): trailing
placeholder variants that sit on bodies with real content (a Lobsters text post
ending in "… Comments", a Lemmy image post's "Disqus comments", Politico video
"… lead image" captions). Those are narrower-but-riskier edits needing their
own false-positive review.

Next: continue improvements.md ## Open (placeholder variants, local-agent
stages, thin topics, T34 seam) or a fresh whole-system review.

## Trailing placeholder variants + source-credit fix 2026-12-30

The open "remaining feed-placeholder variants" item is built, plus one
pre-existing content-loss bug found while verifying it.

Trailing placeholders (36 live stories, all verified clean):
- Politico video items store "<title> lead image" (the h3 title plus the
  image caption) as the entire body and summary. `readable_body` now takes
  the story title and drops that exact shape, so the 11 stories render the
  clean link-only state. A new `placeholder_only` gate also keeps figures
  and the timeline off placeholder-only stories (they had mined "2028" and
  a G20 "figure" out of the headline). Exact title match only, so prose
  mentioning a lead image is kept.
- A trailing standalone "Disqus comments" (4 Lemmy image posts) or "Read
  full article Comments" (20 Ars Technica) link label is stripped, real
  content kept. Guards: a run preceded by an attached word ("...about the
  Disqus comments") is kept; a bare trailing "Comments" is only stripped
  after a complete sentence (".", "!", "?"), so "Join the Comments"-style
  ambiguity stays; glued text does not match at all. The Lobsters text post
  ending in "… Comments" (376) keeps its post.
- The www.-form boilerplate URL after the submitted-by lead-in now drops
  like the http form (the 4 Lemmy image posts led with a raw www. URL);
  captions survive.

Source-credit content loss (pre-existing, 1 live story): `split_sentences`
only breaks on . ! ?, so 953's body — "Source: <url> <commentary>" with no
terminator after the URL — was one unterminated "sentence" starting with
"Source:", and the provenance filter dropped it whole, emptying the story. The filter now drops
only the credit prefix when a URL-like token follows "Source:" and a
substantial clause follows it; prose citations ("Source: Paper Via Journal")
still drop whole. 953 renders its commentary; 741/748/906 still drop their
citations from the prose.

Evidence: 5 new unit tests (trailing runs + guards, lead-image exact match,
www lead, placeholder-only figures/timeline gate, source-credit prefix);
gates green (157 unit + 23 e2e + 2 core, fmt/clippy -D warnings clean,
validate_build ok). Deployed (release rebuilt, service restarted, feed 200).
Live: all 36 affected pages 0 junk signals; whole-store sweep of 1378
stories found 0 junk signals anywhere and the only newly empty prose is the
expected placeholder set; legitimate "comments" prose untouched.

Also confirmed live this session: the FetchError telemetry fix landed — the
~19:20 UTC scheduler tick retried Lemmy.world past its backoff and it reads
`ok` again (fail_count 0), health is 50/50 sources; the two budget warnings
(summary + cluster daily budgets exhausted, extractive fallback) are
expected and reset at the UTC day boundary.

Backlog note added (improvements.md ## Open): figures extract from the raw
body, so a figure's sr source sentence can quote a citation sentence and
the digit extractor picks numbers out of chemical formulas ("2 NH" from
CH2NH, EarthSky 741/748). Pre-existing, low-impact, grounding-pipeline
adjacent; needs its own review before wiring.

Next: continue improvements.md ## Open (figures quality, local-agent
stages, thin topics, T34 seam) or a fresh whole-system review.

## Figures: provenance out, trailing dots off 2026-12-30

First increment of the figures-quality item, built and verified:

- `is_boilerplate` (rainbow-enrich) now also skips sentences starting
  with "source:" or "from … via" — the same provenance rule the display
  filter uses — so a citation line no longer becomes a figure and no
  figure's screen-reader source sentence quotes a citation. The EarthSky
  "Source: Detection of CH 2 NH …" lines that yielded a bogus "2 NH"
  figure (741/748) are gone from the figures panels.
- A sentence period after a number is punctuation, not part of the value:
  "met in 2024." yields 2024, not "2024." (live "11.", "2027.", "30."
  existed). One-line trim in extract_figures.

Sentences stay verbatim substrings of the stored text (the filter only
removes whole sentences), so the e05 grounding guard is unaffected; the
model path in figures_for_story is untouched.

Evidence: 1 new unit test (citation, from-via, mid-sentence mention);
gates green (158 unit + 23 e2e + 2 core, fmt/clippy -D warnings clean,
validate_build ok). Deployed (release rebuilt, service restarted, feed
200). Live: 741/748 citation-source figures 0; whole-store sweep 0
trailing-dot figure values; total figure count 2442 -> 2440 (only the two
citation figures dropped, legitimate figures kept).

Remainder recorded in improvements.md ## Open with fresh measurements:
18 of 2440 figure values are odd shapes (DOI fragments ".1095"/"2002..4",
joined decimals "1.553.09", one URL-encoded DOI blob on story 486). A
conservative number-shape check would drop them, but it changes what
renders and touches the grounding pipeline, so it needs its own review
before wiring.

Next: the figures number-shape review, or continue improvements.md ## Open
(local-agent stages, thin topics, T34 seam), or a fresh whole-system
review.

## Figures: value-shape check 2026-12-30

The measured remainder of the figures item, built and verified: figure
values must now have a number shape (optional `$` prefix, `%` suffix,
digits with at most one interior dot, never leading/trailing). The scan
continues past a malformed token, so a real figure later in the sentence
still renders. This drops DOI fragments, joined decimals, URL blobs and
scraped currency noise ("$222$", "$1$", "1.40$$") — 32 of 2440 live values
were odd shapes; measured preview first, then wired.

Evidence: 1 new unit test (malformed tokens skipped, real figure survives
in the same sentence, legitimate shapes kept); gates green (159 unit + 23
e2e + 2 core, fmt/clippy -D warnings clean, validate_build ok). Deployed
(release rebuilt, service restarted, feed 200). Live: 0 odd-shape values
remain, figure count 2440 -> 2420 (only junk sentences with no valid
figure dropped; 486's URL blob replaced by its real "14 feet" figure;
974/131/144 render no figures panel instead of noise), legitimate shapes
untouched.

Remainder (improvements.md ## Open, measured): numbers from leaked markup
inside well-shaped values (754's "119670" from a srcset= run), clean DOI
prefixes ("10.1095" passes shape; none live today), garbage units from
leaked markup. Context-based, grounding-pipeline adjacent, own review
before wiring.

Next: continue improvements.md ## Open (figures remainder, local-agent
stages, thin topics, T34 seam) or a fresh whole-system review.

## Scheduler: no more doomed cluster jobs + review pass 2026-12-30

A whole-system review pass turned up a scheduler hygiene issue, now fixed
and verified live.

The problem: `enqueue_cluster_judgments` gated only on the cluster
strategy, not the remaining daily budget. A cluster verdict has no
extractive fallback, so a job run with a spent budget fails after
MAX_JOB_ATTEMPTS. The 18:16 UTC tick spent the 10/10 cluster budget, then
the 18:41 and 19:20 ticks each queued 10 more jobs that could only fail —
20 failed cluster jobs and a misleading "21 job(s) failed in the last 24h"
health warning. (Summary/comparison jobs don't have this problem: they
fall back to extractive and succeed when their budget is spent.)

The fix: the enqueue now peeks at the remaining budget via a new read-only
`task_budget_remaining` (charges nothing, unlike `claim_budget`) and skips
the batch when it is spent, or shrinks it to the remaining units. Skipped
pairs are not marked failed — they stay candidates and are picked up when
the budget refreshes at the UTC day boundary. The core moved to
`enqueue_cluster_judgments_with(conn, cap, entries, now_ts)` so the budget
gate is unit-testable; the wrapper keeps the scheduler call site and stamps
one `now_ts` for the candidate scan and the job rows. This is not a
ranking/threshold/prompt change: the budget limit is unchanged, the
scheduler now just respects it at enqueue time.

Evidence: 1 new unit test (fresh budget enqueues all candidates, spent
budget enqueues none and leaves the pairs as candidates, partial budget
caps the batch at the remaining units); gates green (160 unit + 23 e2e + 2
core = 185, fmt/clippy -D warnings clean, validate_build ok,
check_packet full-suite pass). Deployed (release rebuilt, service
restarted, feed 200). Live: the 14:52:22 tick with the cluster budget
spent logged `cluster_jobs=0` and created no new failed jobs; the 20
pre-fix failures age out of the 24h health window on their own (no manual
cleanup needed — they are honest history).

Review findings recorded while waiting on that tick (no further changes):
- Whole-system health is good: DB 6.9M and bounded (retention story_days=30
  working, 1382/1395 stories inside the window), derived tables proportional
  (article_texts 29, summaries 22, comparisons 5, cluster_judgments 10,
  embeddings 173), 50/50 sources healthy, no recurring errors in the journal
  (the one 11:16 SIGKILL was an earlier deploy restart, auto-recovered).
- First live S05 clustering judgments reviewed for quality (the backlog
  asked for this): 10 verdicts, 7 SAME / 3 diff. All 7 SAME are genuine
  duplicates, including a near-miss pair the token rule misses ("2028
  presidential candidates respond to Cuba strikes" vs "2028 Democrats seize
  on Cuba strikes"); the 3 diffs are defensible (two obvious: strikes vs
  prisoner swap). No hallucinated merges. Quality is good; noted in
  improvements.md ## Open.

Next: continue improvements.md ## Open. The freshest candidates are the
figures remainder (context-based, grounding-adjacent, own review) and new
verified sources for thin topics; local-agent boilerplate extraction at
ingest still needs an evaluation before wiring.

## Trailing feed boilerplate strip (2026-12-30, committed)

Fresh render-quality scan (newest 120 stories + whole-store sweep) found
literal residue in rendered prose: the WordPress/Feedburner publisher
credit "The post <title> appeared first on <site>." (104 stories, all at
the body end), Slashdot's "Read more of this story at <site>." trailer
(15), and the credit leaking into derived surfaces (a figure whose source
sentence was the credit — value "2027", label "appeared" — and a timeline
entry mined from the credit's repeated title year).

The fix: `strip_trailing_publisher_credit` + `strip_trailing_read_more_at`
drop the trailing boilerplate region whole (lead-in, "— Read the rest"
label, em-dash separator) only when it truly ends the body and the site
part is a plain name (no sentence terminator, <= 60 chars), so mid-body
mentions are kept; both also run before figure and timeline extraction, so
the credit can no longer become a figure source or a dated timeline entry.
`split_sentences` keeps a closing quote glued to a terminator with its
sentence instead of orphaning it (the display used to end "...battleship. '"
with a stray space). Logic was simulated against the whole live store
before wiring: 104/104 + 15/15 strip cleanly, zero control false-positives,
no story empties.

Evidence: 4 new unit tests (drop variants incl. HN label and internal
title boundary, case insensitivity, mid-body and non-trailing kept,
timeline credit regression); gates green (162 unit + 23 e2e + 2 core =
189, fmt/clippy -D warnings clean, validate_build ok, check_packet pass).
Deployed (release rebuilt, service restarted, active). Live-verified:
471/821/120/822/1082 no longer render the credit, 986/987/991 no longer
render the Slashdot trailer, prose intact on all, 471's bogus "2027"
timeline section gone.

Also seen in the same scan, not yet acted on: story 986's stored title is
literally "Slashdot" with url the homepage (a one-off broken feed item,
not a pattern — whole-store scan found no other source-name titles); 18
stories showed `srcset=`/`&quot;` in prose but `&quot;` is single-escaped
(renders as a quote, fine) and the `srcset=` leak is already covered by
the figures value-shape remainder in improvements.md ## Open; 29 empty-
prose stories were confirmed legitimate link-only items.

Next: continue improvements.md ## Open — figures remainder (context-based,
own review), new verified sources for thin topics, or local-agent
boilerplate extraction at ingest (needs an evaluation first).

## HTML attribute-dump cleaner (2026-12-30, committed)

Whole-system review after the boilerplate strip: the one failed
comparison job (13) had been retried successfully; source health is
34 ok + 16 not-modified + 1 synthetic fixture; the 21-job health warning
is the 20 pre-fix cluster failures aging out plus that retried
comparison. Nothing to act on.

The fresh render scan's `srcset=` leaks turned out to be whole `<img>`
tag dumps in 8 Hechinger Report bodies (the old cleaner only knew
`data-<name>="…"` runs), two of them truncated mid-value by the 8000-char
fetch cap. The dumps rendered as literal `srcset=&quot;https://…` junk
and produced two garbage figures ("119670" from a wp-image class, a
"srcset=…" unit — half of the figures-remainder Open entry, now closed).

`strip_attr_residue` is now fragment-based: optional opening quote + one
or more `name="value"` runs (19 known media attributes or any `data-*`)
+ optional `/>`, replaced by one separating space; an unterminated
`name="` (truncation) drops to end of string; quote-only `" />` drops
too. Prose quotes, bare "srcset" mentions and `<big>` stay. Whole-store
simulation: exactly the 10 dump-carrying stories change, all clean.

Evidence: 1 new unit test (dump, multi-attribute, truncated, quote-only,
prose controls); gates green (163 unit + 23 e2e + 2 core = 190,
fmt/clippy -D warnings clean, validate_build ok, check_packet pass).
Deployed and live-verified (754/757/760/751/752/756/758/759 clean, prose
intact, 754's "119670" figure gone, home 200).

Next: continue improvements.md ## Open — figures remainder (DOI prefixes,
context-based, own review), new verified sources for thin topics, or
local-agent boilerplate extraction at ingest (needs an evaluation first).

## Trailing link labels + continued review (2026-12-30, committed)

After the attribute-dump cleaner: performance check (home 3ms, story
26ms, search 8ms, 7.7M DB, indexes present — nothing to do); story
metadata scan (titles clean; Billboard's raw "&" is legitimate and
escaped at render); Slashdot feed healthy again (986's homepage-title
item was a one-off, left to retention).

Whole-store scan for uncovered trailer shapes found: Chalkbeat's "Click
here to continue reading." (437), Spin's "...click here." pointers (7),
and EarthSky "Read more: <headline>" chains (741's merged into its
"Source:" sentence and already gone; 742 carries 13 MID-BODY labels —
an EarthSky digest format where several roundup entries are concatenated
into one body; recorded in improvements.md ## Open as an ingest-level
candidate, not display-fixable safely).

Fix: after the provenance loop, readable_body pops trailing sentences
that start with "Read more:" or end with "click here" (mid-body labels
stay — real instruction). Simulation: exactly the 9 label-carrying
stories change. Evidence: 1 new unit test; gates green (164 unit + 23
e2e + 2 core = 191, fmt/clippy clean, validate_build ok, check_packet
pass). Deployed, live-verified (437/1312/1321 clean).

Next: improvements.md ## Open — EarthSky digest split (ingest-level, own
review), figures DOI remainder, new verified sources, or local-agent
boilerplate evaluation.

## Ingest: "Read more" link labels drop at parse time (2026-12-30, committed)

The EarthSky digest follow-up from the trailing-labels pass. Their feed
carries related-link labels two ways: anchor text ("Read more: <headline>"
inside <a>, the "Visible planets" item had 15) and a label paragraph
followed by a lone-anchor headline paragraph ("Venus before sunrise").
Both rendered literally in stored bodies; the display-level end-pop only
covered the last sentence.

Fix in rainbow-extract, before field extraction:
- `strip_read_more_anchors`: removes <a> elements whose anchor text
  starts with "read more" (whole elements; prose with the words, ordinary
  links, unclosed anchors stay).
- `strip_read_more_label_blocks`: removes "Read more:" label paragraphs
  and the lone-anchor paragraph after them (unlabelled lone-anchor
  paragraphs stay).
Both run in parse_feed (RSS + JSON, body and summary) and extract_article.

Evidence: 1 new unit test (inline anchor, summary, ordinary link,
unclosed anchor, label+headline shape, unlabelled control); gates green
(165 unit + 23 e2e + 2 core = 192, fmt/clippy -D warnings clean,
validate_build ok, check_packet pass). Real-feed check: EarthSky feed
re-fetched through the real ingest path in a temp home — both digest
stories store clean, prose intact. Existing live bodies refresh when the
scheduler next ingests the feed (revision bump); no manual re-ingest.

Next: improvements.md ## Open — EarthSky full digest split (if it still
reads badly after refresh), figures DOI remainder, new verified sources,
local-agent boilerplate evaluation.

## ask() full-pool + content-keyword fix (2026-12-30, committed)

Whole-system review found ask() answering "what happened with the Google
AI model theft" with an unrelated AI book review. Two causes, both
measured with a pinned 14-question set (scripts/eval_ask.py,
docs/eval-ask-2026-12-30.md):

1. ask() inherited the feed-display pool: feed_order_with drops every
   significance-0 story once >= 5 substantive ones exist. The Gemini
   breach stories score 0 (no I05 marker words), so they were never
   candidates.
2. keywords() keeps stopwords; "with" matches nearly every story, and
   significance tie-breaks let high-significance distractors (story 84,
   the book review) win.

Results: current 7/14 top-1; full pool 14/14; full pool + stopword
filter 14/14 (the three stricter-set "misses" were correct cluster
answers — 808 Meta slur, 248 Gucci cows, 459 Riemann essay). Shipped
full pool + stopword filter (no regression, removes the noise that
produced the distractor wins). Decision entry recorded before wiring;
revert path documented.

How: `content_keywords()` in rainbow-core (keywords minus a 77-word
stopword list, kept in sync with scripts/eval_ask.py); ask() uses it
with load_stories_sorted. Search/embeddings/feed order untouched.
Significance still breaks ties. 2 new unit tests; gates green
(166 unit + 23 e2e + 3 core + 2 = 194, fmt/clippy clean, validate_build
ok, check_packet pass). Deployed; live-verified: the question now
answers with story 640 (FBI investigating the Google breach) + related
citations 997/519.

Also this session: STAT News added as source 52 (health; curl probe +
temp-home re-fetch passed, committed 2c8f5e4). Its first live ingest and
the EarthSky body refresh (ingest-side "Read more" strip) land on the
next scheduler tick (~10 min after the 15:21 restart) — verify stories
from STAT and revision bumps on 742/744 after that.

Next: verify the tick results, then improvements.md ## Open — EarthSky
full digest split (if still needed), figures DOI remainder (preemptive,
no live DOI content found), more verified sources, local-agent
boilerplate evaluation.

## /search bm25 ranking fix (2026-12-30, committed)

Whole-system review after the ask() fix found /search equally broken:
"google ai code theft" returned the twenty oldest stories matching any
single word (scan order); the Gemini breach stories never appeared.
search_fts joined terms with OR and had no ORDER BY, so LIMIT 20 kept
the first twenty index hits, not the best twenty.

Measured with the same pinned 14-question set as eval_ask
(scripts/eval_search.py, docs/eval-search-2026-12-30.md): current
0/14 top-1/3/5; bm25-ranked OR 14/14; AND-first variant tied it.
Shipped the one-clause ORDER BY bm25(stories_fts) (decision entry in
docs/decisions.md). Terms unchanged — bm25 idf suppresses stopwords
(verified). Two initial top-1 "misses" were legitimate cluster answers
missing from the expected sets (1390 NBC duplicate of the Meta slur
event, 339 ScienceDaily Riemann story); sets updated, then 14/14.

1 new unit test (u02_fts_ranks_multi_term_matches_first); existing
single-term tests unaffected. Gates green (195 total, fmt/clippy clean,
validate_build ok, check_packet pass).

Also this session: BBC Sport, MedPage Today and EdSource added as
sources 53-55 (all curl-probed + temp-home re-fetched; committed
8fd85fa). Pending at commit time: the ~15:31 scheduler tick must
ingest STAT News + the three new sources and refresh EarthSky 742/744
(revision bump, "Read more" labels gone) — verify after the tick, then
deploy this search fix and live-verify /search.

Next: tick verification + search deploy, then improvements.md ## Open —
EarthSky full digest split (if still needed after refresh), figures DOI
remainder (preemptive, no live DOI content), more verified sources,
local-agent boilerplate evaluation, README polish (product-page task).

## Search pool fix + tick verification (2026-12-30, committed)

Live check after the bm25 deploy found /search still missing the truth:
the handler built its id-to-story map from `load_stories` (feed-display
pool, drops significance-0 filler), so bm25 ranked the Gemini breach
stories first and the map deleted them (5 of the top 6 bm25 hits scored
0). Same root cause as the ask() fix. Evaluated by extending
scripts/eval_search.py with handler-level variants: D (bm25 + pool
filter) 7/14 top-1, matching live output exactly; E (bm25 + full pool)
14/14. Shipped E: `stories_for_ranked_ids` maps through
`load_stories_sorted`; second decision entry recorded. 1 new unit test;
gates green (196 total, fmt/clippy clean, validate_build ok, check_packet
pass). Keyword fallback untouched (runs only when FTS+embeddings are
both empty; would need its own evaluation).

Tick verification (15:31:57 tick + forced EarthSky re-fetch):
- STAT News 20 stories, BBC Sport 49, MedPage Today 20, EdSource 15 —
  all ingested live (sources 52-55 working).
- EarthSky 742/744: the tick's conditional GET returned 304 (feed
  unchanged), so bodies stayed stale; cleared source 29's validators and
  re-ingested to force a full fetch. Both stories now revision 2, clean
  ("Read more" labels gone, prose intact), 2 revision snapshots kept,
  zero label-carrying EarthSky bodies left.

Next: improvements.md ## Open — EarthSky full digest split (742 now
reads clean; review whether a split is still needed), figures DOI
remainder (preemptive), more verified sources, local-agent boilerplate
evaluation.

## Sentence-aware body cap (2026-12-30, committed)

The 8000-char ingest cap was a bare char cut: 29 live stories ended
mid-clause (EarthSky 742 "...the 3rd of 4 supermoon", EdSource long-form
mid-word). Both extract cap paths now use the existing sentence-aware
truncate_lead (cut at the last sentence boundary at or below the cap;
word-boundary fallback + truncation mark when no boundary exists). Cap
unchanged, short bodies untouched.

EarthSky digest review (## Open updated): the feed item has 31 <h2>
headings marking roundup entries; flattening drops them, so the body is
one concatenated digest that reads as an intentional newsletter. A full
split needs heading-aware splitting with URL/dedupe implications — owner
product decision, left as-is.

i02 cap test updated + extended (no-boundary run keeps cap + mark;
sentence body ends whole). Gates green (196, fmt/clippy clean, validate
ok, check_packet pass). Temp-home proof: EdSource re-fetch through the
real ingest path, three capped bodies now end at complete sentences.
Existing live bodies refresh when their feeds next change.

## Credit boilerplate dropped at article extraction (2026-12-30, committed)

Whole-system review of synthesis output found gists leaking page chrome
from fetched article text: story 505's gist opened with a doubled AP
byline (PBS renders the author link's unhyphenated + hyphenated variants
in one <p>), EarthSky 741-745 each carried an identical "A daily update
by email..." signup line, and 523 had a "(file photo)" caption. Enumerated
all 38 fetched articles: short unpunctuated leads (174-180 etc.) are
real prose and must stay; 522's Bloomberg photo caption and 812's nav
line remain (patterns for them are riskier than the evidence justifies).

Fix: `is_boilerplate_paragraph` in rainbow-extract drops signup tokens
(+ "update by email"), "(file photo)" captions, and paragraphs that are
the same >= 3-word phrase back-to-back (6-40 words). Wired into
extract_paragraphs. 1 new unit test with controls; gates green (197).

Live remediation (done): article caches for 505/523/741-745 cleared and
re-fetched through the new cleaner — all seven now start at real prose,
zero artifacts left. 505's gist regenerated (extractive from clean text,
budget exhausted today) and its comparison regenerated with the model;
the stale byline citation (old article text, offsets 0-302) is gone,
replaced by a citation into the clean lead.

Next: improvements.md ## Open — figures DOI remainder (preemptive),
more verified sources, local-agent boilerplate evaluation (this packet
covers the deterministic half; a model pass remains a candidate),
EarthSky digest split (owner decision), T34 seam (paused).

## Publisher-furniture paragraphs dropped (2026-12-30, committed 0586ed2)

Model-vs-cleaner evaluation (docs/eval-boilerplate-2026-12-30.md,
scripts/eval_boilerplate_model.py): the already-loaded model flagged 48
paragraphs across 15 fetched articles that the deterministic cleaner
kept. Scan of all 38 fetched articles: six furniture shapes hit only
boilerplate (20 paragraphs, 8 articles, zero prose hits). Wired into
`is_boilerplate_paragraph`: social-follow prompts, video-player
timecode captions, ", external for more news" site-nav lines, content
warnings, "additional reporting:" credits, "latest ... news &
headlines" local blocks. Eval re-run: agree 325->341, new-flag 48->34,
false-pos 5->3 (two former false-positives were site-nav/social lines
the cleaner now catches). Decision entry recorded: the model pass for
caption/headline paragraphs stays a guarded candidate (3 false-positives
on prose-like lines; real leads like 174/176 are short and unpunctuated,
so punctuation/length heuristics are out).

Live remediation done: 11/13/177/178/256/522/523 re-fetched clean
(522's photo caption remains, class-2 limit). 812's CBS video page now
yields only the nav block (correctly dropped), fetch honestly fails,
story falls back to its clean feed body; the empty failure row in
article_texts is harmless (`article_body` filters body<>'').

Next: improvements.md ## Open — figures DOI remainder (preemptive),
more verified sources, guarded model pass for captions/headlines (needs
an eval + guard design first), EarthSky digest split (owner decision),
T34 seam (paused).

## Source: Gödel's Lost Letter added (2026-12-30)

Thin-topic pass. Gödel's Lost Letter (rjlipton.wordpress.com/feed/) curl
probe 200 after redirect, temp-home re-fetch through the real ingest path
stored 10 stories, 7/10 significance > 0 (blog commentary fits the
news-marker scorer; top story "Gordon Bell" sig 50). Live add as source
56, direct ingest stored the 10. arXiv math.GM evaluated the same way
(200, 22KB, 13 stories stored in temp home) but NOT added: paper
abstracts carry no news markers, 12/13 score sig 0 and the filler drop
hides them from feed/topic pages — same content-fit rule that rejected
the arXiv listings. Recorded in improvements.md ## Open (thin topics).
Also confirmed stale: Slashdot/Kottke/math.HO had all ticked (16/50/14
stories), so the "await first tick" line is gone.

Whole-system health this pass: all 54 real sources ok (only the synthetic
fixture is unchecked); jobs 48 done / 21 failed, all failures are the
pre-cooldown cluster/comparison backlog (budget_claims today: summary
10/10, cluster 10/10, comparison 8/10) that ages out tomorrow; morning
SIGKILL + two systemd restarts predate this session, no OOM traces,
service stable since the 15:45 deploy.

## Figures: labeled DOI citations skipped (2026-12-30, committed)

Last figures-quality remainder from improvements.md ## Open. A clean
"10.1095" DOI prefix passes the value-shape check, so labeled citations
would render as junk figures with citation fragments as units. Wired
`is_doi_citation` in rainbow-enrich: any sentence with an explicit DOI
marker (bare "doi"/"dois" with trailing punctuation tolerated, or a
"doi:"/"doi.org" run inside a word) yields no figure. Surnames ("Doig")
and bare DOI-looking measurements keep theirs (tested). Measured the
same day: zero DOI-ish text in the live store, so this is a preemptive
guard for science full-text sources. Regression test
doi_citation_sentences_never_yield_figures; decision entry in
docs/decisions.md. Gates green (199 tests). The Open item is fully
resolved and removed from the list.

## Astronomy source re-check (2026-12-30): no additions

Probed Space.com all-feed (1.16 MB, over the 1 MB guard — rejected),
NASA news-release/feed (216KB, real content) and Sky & Telescope
(17KB, real content) through curl + temp-home re-fetch (20 stories,
6/20 sig>0, 0 stubs). Then found both are already covered: Sky &
Telescope is source 19 with the identical URL, NASA is source 18 (the
probed feed is the same publisher's news-release subset — adding it
would duplicate). Recorded in the improvements.md rejection list.
Astronomy keeps EarthSky + NASA + S&T (36 stories).

## Explicit-ingest source attribution bug (2026-12-30, committed)

Found while checking the new Lipton source: `rainbow ingest <url>` with
an explicit URL hardcoded source=name-as-URL and topic="world",
bypassing the sources lookup the scheduler path (no-arg ingest) uses.
Gödel's Lost Letter stories landed under the feed URL in topic world
instead of the source name in math. Fix: `source_identity` resolves
name/topic from the sources table for explicit URLs, falling back to
(url, "world") for unregistered ones; unit test covers both paths.
Live data repaired: the 10 Lipton stories updated to source name +
math topic (source/topic are not in stories_fts, no reindex needed);
whole-store scan confirms zero URL-as-source stories remain. Gates
green (200 tests).

## Feed titles decoded at ingest (2026-12-30, committed)

Whole-store scan found three stored titles with raw HTML entities
(MIT-TR's &#8217; in two, one &amp;): esc() rendered them as literal
"&#8217;". Root cause: the RSS path decoded body (strip_tags+decode)
and summary (plain_text) but took the title raw from tag_inner. Fix:
the RSS title now goes through plain_text (decodes entities, strips
markup, collapses whitespace); the JSON-feed title stays raw (plain
text by spec). Unit test covers entity decode, markup strip, and the
JSON control. Live repair: three titles decoded via html.unescape +
full stories_fts rebuild (1597 rows = 1597 stories); verified MATCH
integrity, story 79 renders a real apostrophe, and the known eval
query ("google ai code theft") still ranks 640 top. URLs with &amp;:
zero live exposure, no code change (recorded). Gates green (201).

## Topic-page sort performance (2026-12-30, committed)

Performance sweep found every /feed?topic= page at ~1.9s while the
home was 2.6ms. Root cause: the learned-order sort comparators called
topic_delta_live per comparison (each a few DB queries), so a 1.6k-
story store paid ~34k queries per topic page. Fix: topic_deltas()
computes the delta per distinct topic once (14 queries) and the
comparators read the map; load_stories_learned, load_stories_learned_lite
(5+ callers incl. head refresh paths) and topic_feed_html all use it.
Ordering unchanged (same values, same comparator); unit test pins
delta-map equivalence with topic_delta_live and that learned order
still honours explicit preferences. Live after deploy: topic pages
13-16ms (was 1.86-1.94s), home 2ms. Gates green (202 tests).

## Dedupe pair-loop performance (2026-12-30, committed)

Follow-up to the topic-sort fix: first delivery of an unsealed /feed
page paid ~388ms. Profiling by elimination pointed at dedupe_versions:
the O(n^2) pair loop re-tokenized both titles per comparison (~1.6k
re-tokenizations per story on a 1.6k store) and built two HashSets per
pair. Fix: EventKeys precomputes tokens + normalized source once per
story; same_event_keys applies the identical rule; same_event delegates
so there is one rule; dedupe_versions keeps the same kept-set and
model-set semantics. All 202 tests pass (s05/dedupe/related pin the
behaviour). Live after deploy: first delivery 388 -> 129ms, sealed
pages 1.5ms, past-end 388 -> 125ms, home 2ms. The remaining ~129ms is
the per-pair set intersections, one-time per page on the threaded
server; further micro-optimisation not worth the complexity. The
scheduler head-refresh path benefits too. Gates green (202 tests).

## Starter pack 37 -> 43: thin-topic feeds synced (2026-12-30, committed)

Whole-system review found the six general thin-topic feeds verified and
added live earlier the same day (London Math Society, Gödel's Lost
Letter, STAT News, MedPage Today, EdSource, BBC Sport) were missing
from STARTER_OPML, so new installs still got the old 37-feed pack with
thin math/health/sports/education. Precedent is clear ("starter pack
34 -> 37, filling the two thin topics" went into the pack), so all six
were added with their live topics. Owner-requested feeds (ny, Seahawks,
ham-radio, music) stay OUT of the public starter pack per the recorded
decision ("added ... to the sources table (not the public starter
pack)"). opml_roundtrip updated: count 43, per-feed presence checks,
health/sports added to the required-topic list. E2E temp home:
sources install shows 43 with the new topics; targeted re-fetch of the
six through the real ingest path stored 125 stories matching the live
counts (BBC Sport 50, MedPage 20, STAT 20, EdSource 15, Gödel 10, LMS
10). No live deploy needed: STARTER_OPML only affects fresh installs;
the live DB is already seeded. Gates green (202 tests).

## Thin-topic source probes: Universe Today + Healthcare Dive (2026-12-30, committed)

Continued the open "more verified feeds" task. Probed four candidates:
Chalkbeat /rss/ 404s (dead path), The 74 feed connection-refused
(dead), Universe Today 200/29.7KB/20 items (fresh same-day items,
real titles + excerpts), Healthcare Dive 200/9.9KB/10 items (escaped
HTML descriptions that decode+strip to real 178-char teasers;
low-frequency, holiday week). Both passed the acceptance rule:
temp-home re-fetch through the real ingest path stored 20 and 10
stories with substantive summaries (sig>0: 5 and 2). Added live as
sources 57 (astronomy) and 58 (health) via add-source; scheduler
picks them up on the next tick. Both are general feeds, so they also
went into STARTER_OPML (43 -> 45) per today's thin-topic precedent;
owner-requested feeds remain excluded. Rejected and recorded in
improvements.md Open: chalkbeat /rss/ (404), the74 (dead host).
Gates green (202 tests).

## Extractive gist furniture guard (2026-12-30, committed)

Whole-system review of gist quality: 16 extractive + 9 model gists live.
Model gists clean; one extractive gist (story 1578, EdSource year-in-
review) opened with "Willis Student performance No year in education
...": a period inside "Daniel J. Willis" split the sentence and the
next segment started with the author surname plus a section heading.
Fix: opens_with_name_pile flags segments opening with 2+ consecutive
capitalised words; extractive_gist demotes them, keeping the scored
order when all candidates are flagged (the guard can never empty a
gist). Soft misfires documented: genuine two-capital openers lose to a
runner-up validated sentence. Test covers demotion, fallback, citation
validation. Deployed; story 1578's gist deleted and
regenerated through the normal job path. Verified live 16:35: the new
gist leads with "Our topics this year have included ..." — no furniture;
the "Every Monday ..." sentence was demoted by the guard (the documented
soft misfire) and a genuine sentence took its place; the panel shows the
extractive attribution. Guard confirmed working end to end. Note for the record: "Every Monday ..." style openers are
demoted too (found while testing); acceptable because the runner-up is
also real prose. Gates green (203 tests).

## Article backlog drain (2026-12-30, committed)

Whole-system review measured the article-fetch gap: 711 thin stories
(< 160-char feed bodies), 32 with full articles, 678 never attempted.
The per-ingest budget is first-come first-served per run, so 125 visible
(sig > 0) thin stories had no article and no retry path; the other 553
are sig-0 filler the feed hides. Fix: the scheduler tick enqueues up to
fetch.articles.backlog_per_tick (default 5, 0 disables, rides the
fetch.articles.enabled master switch) "article" jobs for thin visible
untried stories, most significant first; one guarded attempt per story
(a failure row records and excludes). Unit tests + temp-home e2e (5s
ticks: enqueue, guarded "private IP blocked" failure, commit, exclusion
on the next tick). Gates green (206 tests). Live: default budget 5/tick
will drain the 125-story backlog over ~a day, then idle.

Live verification 16:52: the first post-deploy tick ran
article_jobs=5, all 5 committed. Three fetched full articles (BBC World
News 123-char feed -> 5025 chars, Al Jazeera 86 -> 338, ABC7 NY 136 ->
1720); two hit "no clean article text found" and recorded failure rows
that exclude them from future drains. article_texts 44 -> 47 with text.
No re-enqueue. The drain works end to end in production.

Fixture exclusion for the drain (2026-12-30): the first live drain run
queued the synthetic Fixture Wire stories too (8 thin visible, URLs at
fixture.rainbow.local that cannot resolve), so every attempt would only
ever fail and add failure rows for fake URLs. The drain query now
excludes source 'Fixture Wire (synthetic)' — the same source-name filter
the learning-yardstick comparison uses. Test updated: a fixture story
that outranks the real candidate on published is skipped, so a regression
would flip the asserted payload. Gates green (206 tests).

Article-drain e2e (2026-12-30): the committed e2e suite covered every
other job kind but not the new article backlog drain. Added
http_article_job_fetch_is_guarded_and_records_failure: it seeds a thin
visible story with a loopback URL, enqueues an article job through the
real CLI, drains it with `rainbow worker run`, and asserts the SSRF guard
refused the fetch (empty body, failure reason recorded) and the job
committed. Deterministic (synchronous worker drain, no polling). e2e
count 23 -> 24; workspace tests 206 -> 207.

Integration verification (2026-12-30, after the drain + fixture fix):
- Gist coverage on the sealed head page is 20/20 (every page-1 story has
  a current-revision gist; mix of strata-qwen4 model gists and extractive
  fallbacks). Story 1578 (the furniture-guard case) carries its clean
  extractive gist.
- Drain extraction quality: zero junk markers (script/cookie/CTA) across
  all enriched bodies; head/tail spot-checks (Gödel's Lost Letter 12K,
  BBC 9.8K, ABC7 1.7K) show clean article prose. The only tails are the
  documented low-harm publisher furniture (BBC related-headline questions,
  ABC7 CTA footer), already assessed and deferred in improvements.md.
- Backup timer enabled (next 03:15); low-disk write floor is 10 MiB and
  75 GB is free, so the 92%-used system disk does not threaten Rainbow
  (system-level observation for the owner, not a code issue).

Review findings (2026-12-30, no code change needed):
- Source-anomaly "spikes" with baseline/day=0.0 are newly-ramped
  sources, not a bug. The 7 single-day sources (Lemmy.world 157, Al
  Jazeera 44, arXiv cs.AI 40, France24 33, ABC7 NY 31, Slashdot 16,
  Billboard 14) were all ingested for the first time today; the store's
  volume ramped today (749 published today vs 316 yesterday) as these
  feeds came online. The anomaly output already prints baseline/day=0.0
  so a reader can see they are new. Left the detector as-is (it is
  informational and working as designed; changing spike semantics without
  owner input risks masking real spikes).
- 1 stale gist (story 1041 "The Best Books of 2026"): the story was
  corrected (revision 1 -> 2) but its gist is still pinned to revision 1,
  so the render path ignores it (summary_for checks the revision). This
  is expected for a corrected story outside page-1/saved gist targeting;
  harmless orphan data, bounded, no cleanup needed.

## Session close (2026-12-30 ~17:05)

Shipped this turn (all committed, gates green, 207 tests):
- Article backlog drain excludes the synthetic Fixture Wire source (the
  first live run had queued its fake fixture.rainbow.local URLs).
- Committed e2e for the article drain (http_article_job_fetch_is_guarded_
  and_records_failure): loopback URL, real CLI enqueue, `worker run`,
  asserts the SSRF guard refused the fetch and the job committed.
- Integration verification: head-page gist coverage 20/20; drain
  extraction clean (zero junk markers, clean prose on spot-checks).

Current state:
- Live service active, 57/57 sources, ~1700 stories. The drain is still
  running (fetch.articles.backlog_per_tick=5 per 10-min tick) and will
  finish the ~110-story thin-visible backlog over a few hours, then idle.
  No intervention needed; check article_texts success/failure counts later
  if curious (early rate ~78% success; failures are honest bot blocks).
- Guardian "no clean article text" failures are bot-detection stubs (the
  link-fetch eval already recorded theguardian.com returning a 3 KB stub to
  our UA), same honest category as the 403s; the substantive feed bodies
  keep those stories readable. Do not bypass (would weaken the fetch guard).
- Anomaly "spikes" with baseline=0 are the 7 newly-ramped sources (all
  ingested for the first time today); benign, detector left as-is.

Remaining open items all need the owner or hardware (see improvements.md
## Open): EarthSky digest split (product decision), UI polish (needs owner
screenshots/taste), E03 TTS install (owner decision), R03 phone (no
hardware). T34 seam is a paused large refactor. Nothing safe and
non-owner-dependent is left queued; the drain completion is the only
pending automatic event.

Significance evaluation (2026-12-30, docs only, owner decision pending):
whole-system review measured that the major-event marker scorer hides 68%
of the store (1150/1700 sig-0), including 230 substantial real articles,
and leaves topic pages sparse (sports 23/115 visible, health 13/60).
Full data, samples and five options in
docs/eval-significance-2026-12-30.md; open item added to improvements.md.
Recommendation: per-topic filler drop as least invasive, or broadened
markers for a fuller main feed. NOT wired - ranking change, needs the
owner's direction first.

Drain live re-verification after the fixture fix (2026-12-30 17:07):
the first post-fix tick ran article_jobs=5, all committed, zero fixture
payloads enqueued (the exclusion works in production, not just in the
unit test). Articles with text 47 -> 53, thin-visible-untried backlog
112 -> 107. The drain is progressing normally (~5 per 10-min tick, ~3.5 h
to finish the backlog). No intervention needed.

Backup/restore e2e (2026-12-30): committed cli_backup_restore_roundtrip_
keeps_stories, a data-safety guard for the exact commands the scheduled
backup script and disaster recovery use (rainbow backup / rainbow
restore), which the unit tests did not cover (they cover the scratch-to-
scratch drill). It backs up the seeded corpus, wipes the live stories,
restores, and asserts every story comes back. Deterministic (CLI, no
timing). e2e 24 -> 25, workspace tests 207 -> 208.

Retention e2e (2026-12-30): committed cli_maintain_prune_removes_old_
keeps_saved, the end-to-end guard for `rainbow maintain prune` (the real
command the scheduler and operators use; the unit tests cover the cascade
function). Three cases in a temp home: a saved old story (survives), an
unsaved old story (pruned), and a fresh story (survives). Deterministic
(CLI, explicit backdating, no timing). e2e 25 -> 26, workspace tests
208 -> 209. Clippy caught a u64->i64 cast; fixed with i64::try_from.

README accuracy pass (2026-12-30): the product page had two stale numbers
(claimed 37 verified starter feeds; the pack is now 45) and the model
diagram still described the model as on-demand-only, omitting the shipped
background story gists and how-coverage-differs notes (S02/S03). Fixed
both; verified 45 is the real STARTER_OPML count. Docs-only; gates green
(209 tests).

OPML round-trip e2e (2026-12-30): committed cli_sources_opml_export_
import_roundtrip, the portability guard for the owner's source list
(the most valuable data in the store). Exports the starter pack from
one temp home, imports into a fresh home, asserts both source lists
are byte-identical and one list line per exported outline. Deterministic
and offline (starter install writes definitions only). e2e 26 -> 27,
workspace tests 209 -> 210.

fetch-article CLI e2e (2026-12-30): committed cli_fetch_article_refuses_
guarded_idempotent_and_unknown, the end-to-end guard for the S04
`rainbow fetch-article` command: a loopback URL is refused honestly
(exit 1, failure row recorded, no body), a story that already has a
full article short-circuits with "already has a full article" (exit 0),
and an unknown story errors. All offline and deterministic. e2e 27 ->
28, workspace tests 210 -> 211.

Significance eval CORRECTED (2026-12-30, fresh self-review): the earlier
recommendation (per-topic filler drop, option 3) is a measured NO-OP.
Verified against the live store: all 14 topics already hold >= 5
substantive (sig>0) stories (ham-radio exactly 5, health 13, sports 24),
so a per-topic drop would still fire inside every topic and change
nothing. The binding constraint is the marker list, not the drop
threshold. Corrected docs/eval-significance-2026-12-30.md (option 3 marked
no-op, recommendation rewritten: broadening markers is the only change
that increases visible stories; "no drop on topic pages" is the bigger
alternative) and the improvements.md open item. Still NOT wired - ranking
change, owner decision.

Live whole-system verification (2026-12-30): all 10 owner-facing pages
return 200; synthesis renders live with honest attribution (model gists
"Generated by the local model (strata-qwen4)...", extractive gists
"Selected from the stored text by code, not a model", comparisons
likewise); drain->render loop confirmed (story 1598 shows the full 5025-
char fetched article, not the 123-char feed teaser); article drain at 56
success / 9 bot-stub / 6 403 (~79%, honest failures); perf budgets hold
(feed 1.2ms vs 10ms); doctor healthy (57/58, fixture source by design).
Failed cluster jobs are historical (pre-deploy, attempts capped, pruned
after 7 days) - not a live issue. Anomalies are the known first-time-
backfill false positives (baseline=0 for today's newly-ramped sources).

Significance eval decision support (2026-12-30, read-only measurement):
sized what broadening the marker list would actually surface, so the
owner's pending decision is informed. Measured against the 234 hidden
substantive stories (sig 0, body >= 500): a narrow tasteful domain list
(~40 markers) surfaces 72 (31%); a broad list (~60 markers incl.
standalone AI/school/film/actor) surfaces 122 (52%). Caveats recorded:
the 52% list is generic (coverage-vs-purity trade-off) and even it leaves
~48% hidden (niche celebrity/sports/business no keyword captures). Added
as a "What broadening the markers would surface" section in
docs/eval-significance-2026-12-30.md and folded into the corrected
recommendation. No code wired.

Article quality review + one junk clear (2026-12-30): scanned all 56
fetched article texts for comment/metadata contamination. Exactly one
real case: story 494 (Lemmy.world link post) had fetched its comment tree
(a Wikipedia-typo debate) as the "article". Cleared it to an honest
failure row (body='', error set) so the story page shows its publisher
description and the drain skips it; verified the live page is clean. The
extract min-quality gate already fails most community-page fetches
honestly (3 of 6 Lemmy attempts). Three other keyword flags (stories 14/
255/732, BBC/CBS) are false positives (news quotes / "op-ed"). A general
comment-detection guard is fragile and source-specific, disproportionate
for one story with 1 Lemmy item left in the backlog - watch item, not
built. No code changed; the drain continues autonomously.

Production-size perf confirmation (2026-12-30): timed the live endpoints
against the real store (1738 stories), not just the 500-story perf fixture.
/feed median 1.5 ms (the 10 ms server-produced-feed budget is the only
hard 10 ms budget and perf_check enforces it on /feed only); /search?q=
president 6.6 ms; /story/906 27.7 ms, inside the 50 ms tap-to-visible
budget (the story page carries a model gist, a comparison and related
stories). No budget breaches at production size. System healthy; drain
continuing autonomously (~104 thin stories left, 5/tick).

Correction/revision e2e (2026-12-30): committed http_corrected_story_
shows_notice_and_preserved_prior_version, the end-to-end guard for the
trust-critical revision path: a revised story (revision 2, corrected) with
a preserved prior revision must render the "Correction:" notice, carry the
current revision in the byline, and list the prior version's original
headline under "Previous version(s) preserved" - never present old text as
current. The revision-creation logic is unit-tested (i04/e01); this drives
the real HTTP story page. Offline and deterministic (revised story seeded
directly). e2e 28 -> 29, workspace tests 211 -> 212.

Source expansion evaluated and set aside (2026-12-30): the Open section
invites more verified feeds, so I checked the roster against candidate
general-news feeds. The live store already carries 58 sources across 14
topics, including the obvious candidates (Guardian World, Ars Technica,
MIT Tech Review, The Verge, Wired, Aeon, Boing Boing, Colossal, Longreads,
New Scientist, Phys.org, Quanta, ScienceDaily, the major wire/TV outlets).
The only thin topics are ham-radio (1 source, niche), sports (3) and music
(3) - but sports/music content is significance-scorer-constrained (mostly
sig-0, hidden by the filler drop), so adding sources there would mostly
add hidden content until the owner's significance decision. Conclusion:
source expansion is not a high-value lever right now; do not re-evaluate
without a new reason (a topic the owner explicitly wants covered, or a
significance change that unblocks evergreen content).

Search fallback scan fix (2026-12-30): found and fixed a latent defect in
search_ranked (the embedding fallback for FTS-empty queries). It scored
only the first cap*4=200 partition rows in index order; with the live
partition now at 561 vectors (reindex refreshed 173 -> 561 visible-story
hash vectors, CPU-only, no model calls) it would have silently ignored
~64%. Now scores the whole partition; a 20k-row cap is a pathological
safety valve only (newest story_ids win if tripped). New unit test pins
it (match past the old 200-row slice found); eval_search still 14/14;
gates green (213 tests). Deployed and live-verified (/search, /feed 200).
Decision entry added. Also verified this session, no change needed:
retention healthy (last_auto_prune ran 12:09, the 34 >30-day stories all
arrived after it and the once-a-day gate is due tomorrow - not a bug);
backup timer enabled, first automatic run tonight 03:15; jobs table has
no stuck rows; FTS consistent (0 orphans, 1738/1738); process 12.9 MB RSS,
2.2% CPU; WAL + busy_timeout=5000 in force.

Embedding drift observation (2026-12-30, deferred): insert_story
(rainbow-store) drops the stale FTS entry and listen_cache segments when a
story body is revised, but not the story's embedding vector; the partition
only refreshes on a manual `reindex`. New stories likewise have no vector
until reindex. Low impact: search_ranked is the FTS-empty fallback only,
hashed vectors are not semantic (T43), and FTS is primary and in sync.
Recorded in improvements.md ## Open with a "revisit only if" condition;
not built (touching the hot ingest path for a negligible fallback-signal
inconsistency is not worth it).

Backup chunk-pause fix (2026-12-30): found while pre-verifying tonight's
first automatic backup (03:15). The online-copy code (cmd_backup,
cmd_restore, run_drill) slept 10 s between 100-page chunks, so the 12 MB
live DB (2942 pages) took ~5 minutes of pure sleeping per copy; a manual
drill was killed after 5+ minutes. Cut the pause to 1 ms (named constants
BACKUP_CHUNK_PAGES/BACKUP_CHUNK_PAUSE, all four sites). After: drill 0.22 s
keeping 1773 stories, backup 0.09 s, integrity_check ok. Decision entry
added. This also means the nightly backup and any check_packet/release
drill no longer crawl as the store grows. Verified the systemd units are
correctly wired (service -> script, timer 03:15 Persistent). Also verified
this session: no unresolved TODO/FIXME markers in the codebase; feed
determinism holds (byte-identical repeat /feed on the 1754+ story store);
health warnings all known/expected (historical failed jobs, daily model
budget -> extractive).

Deploy 2026-12-30 (f5a7d31): release rebuilt and rainbow restarted;
service active, /feed 200, reading-reset control live.

Reading-flow audit and overnight queue (2026-12-30, owner live review):
- Reload freshness: default `ingest.head_refresh_secs` is now 0 so a clean
  reload recomposes immediately when unseen/seen order changed; default
  window was why the head stayed stale within 10 minutes.
- Infinite scroll: JS IntersectionObserver loads frozen-visit next pages
  and removes the pager; no-JS pager fallback remains. `a.next` class added.
- Seen memory (SCHEMA v6): client marks cards >=50% visible via POST
  `/api/seen` (batch ids); seen-but-unread stories rank below unseen in
  fresh visits, read revisions still leave; reset clears seen; retention
  cascades it.
- Story page/sheet order now: assets/gist, coverage comparison, timeline,
  prose, figures, other sources. Figures show full source sentence (max 4)
  instead of bare number rows. Cards prefer current gist lede (320 chars).
- Coverage: scheduler enqueues visible gists (30/tick) and first-three-page
  visit comparisons (20/tick) with 500/day model budget; live audit found
  exact clusters merged and 12/20 cached SAME judgments; comparison/gist
  placement + generation was the visibility gap.
- Docs: `docs/ui-audit-2026-12-30.md` and a clear overnight task queue in
  `docs/build/overnight-tasks.md` (11 prioritized actionable tasks).
- Performance/quality follow-up: fresh-head dedupe uses a title-token
  inverted index (replacing O(n^2) pair scan; reload latency restored);
  figure extraction filters calendar/stopword units and letter-attached
  tokens like 17th/MQ-9; warm_head_jobs also enqueues visible summaries and
  visit comparisons so gists/comparisons start at visit time.

Deploy 2026-12-30 (d10ab21): release rebuilt and rainbow restarted;
service active, /feed 200; listen POST-only and cross-site refresh guard live.

Deploy 2026-12-30 (e9bf324): release rebuilt and rainbow restarted;
service active, /feed 200, listen sentence panel live.

Listen sentence UI (2026-12-30): Listen opens a compact panel listing the
spoken sentences; the current sentence is marked via aria-current and
accent style, tapping another jumps there, Stop saves the resume index, and
the active sentence scrolls into view. Browser speech only (TTS deferred).

Security follow-up 2 (2026-12-30): /api/listen/<id> moved from GET to
POST (client updated; Same-Origin enforced; GET 404) and GET /feed?refresh=1
now rejects Sec-Fetch-Site: cross-site browsers with 403; normal refresh
still 302. E2E case added (183 unit + 36 e2e).

Deploy 2026-12-30 (3fa3a0e): release rebuilt and rainbow restarted;
service active, /feed 200, health 1872 stories / 57 healthy sources,
3 queued worker jobs picked up by the new binary.

Atomic job results (2026-12-30): result writes and lease-checked completion
now share one transaction for research/summary/comparison/cluster/article;
stale workers are rejected before writing and failed writes roll back to
leased. Tests: w05_stale_owner_result_write_is_rejected_and_error_rolls_back.

Reading memory reset (2026-12-30): Settings gains Reset reading history and
the caught-up feed offers Show all stories again; POST /api/reading/reset
clears reads and the active visit (owner control over the S06 memory). E2E
covers rotation then reset bringing read stories back.

Deploy 2026-12-30 (53495ba): release rebuilt and rainbow restarted;
service active, /feed 200, health 1872 stories / 57 healthy sources / no
queued or leased jobs (only known historical 21-job warn).

Backup completeness (2026-12-30): ops audit found backups copied only
SQLite and the scheduled drill checked scratch copies. `rainbow backup` now
also snapshots every referenced asset into `<backup>.assets/`, failing
closed on a missing file; restore verifies the sidecar before touching live
data and restores the files; `rainbow drill <archive>` verifies the actual
scheduled archive and compares story counts; the script drills the new
archive and prunes old sidecars. E2E test covers backup/drill/restore with a
file asset and refusal of a missing sidecar (182 unit + 34 e2e).

Deploy 2026-12-30 (6f1adf7): release rebuilt and rainbow restarted. Live
service active, /feed 200 in ~2 ms, health 1872 stories, 57/57 sources,
no queued/leased jobs; only the known 21-job historical warn remains.

UX polish (2026-12-30): "Changed since you read it" now appears on card
meta and story page for a revised story whose prior revision is in reads
(feed, topics, search and saved all carry read state). Touch targets raised
to the 44 px rule across inputs/selects, nav, Index actions, sheet close,
summaries, other-source links and mobile controls.

Deploy 2026-12-30 (S06 + budget + follow-ups): release rebuilt and
rainbow restarted. Verified active, `/feed` 200, schema_version 5, `reads`
and `feed_visit` present, old `sealed_pages` dropped, feed_visit holds 578
visible ids, `rainbow validate` shows all five model daily_limit=500.
Persistent owner guidance appended to the `rainbow-keep-going` automation.
`docs/proposals-2026-12-30.md` records the next product/security/design/
engineering proposals; owner review requested before ranking-changing ones.

Security/ops follow-up (2026-12-30): pairing codes are one-time
(consume_pairing revokes on redeem; reuse 403 e2e), cookie SameSite=Strict,
urandom fallback uses SHA-256 mix, validate redacts endpoint userinfo, and
restore's pre-restore safety copy uses the online backup API (WAL-safe,
covered by cli_restore_pre_restore_copy_includes_wal_commits). Full gates:
182 unit + 33 e2e.

S06 fresh head and read-aware visits (2026-12-30, owner direction): schema v5
adds `reads(story_id, revision, last_at)` and `feed_visit(singleton, ids,
created)` and drops the old `sealed_pages` table on migration. POST
`/api/read` (called by ui.js on sheet open and story page load) records the
revision opened. Fresh visits filter out current-revision reads before
dedupe; a corrected revision re-enters. A clean page-1 visit after
`ingest.head_refresh_secs` starts a new visit only when the unseen ordering
changed; explicit `?refresh=1` forces one; the scheduler never recomposes
the head. Every page slices the frozen visit order, so pages never overlap
or shift underfoot. Anchors resolve in the active visit or redirect to the
story page when no longer in it. Read memory cascades with retention.
Tests: s06_read_memory_excludes_seen_stories_and_revision_reenters, updated
t03/i06/x01 tests, e2e http_read_memory_rotates_head_and_visit_pages_stay_frozen.
Live owner config: all five model tasks now daily_limit=500 (Qwen4 local,
owner direction), validate confirms providers available. Persistent owner
guidance saved to the rainbow-keep-going automation prompt.

Owner question recorded (2026-12-30): long-term user flow, read-state reset
and local LLM use. Findings for the next session:
- Live feed has no read state: no `reads`, `events` or `position` tables
  (live schema has saved/feedback/diary/preferences only). Page 1 re-ranks
  all stories after the 10 min `ingest.head_refresh_secs` window whenever a
  newer story exists, so opened stories can reappear; pages 2+ stay sealed
  and can go stale/duplicate (live: pages 2 and 6/7 share 3 ids).
  Retention (30 days, saved kept) is the only automatic way old stories
  leave. Long-term design docs already intend `reads` (revision last seen),
  unseen-story composition, "Changed since you read it" and "Since you were
  last here"; recorded as an Open product/ranking item in improvements.md
  with a bounded recommendation (mark opened on open, recompose only on a
  clean visit outside the refresh window, keep delivered pages immutable,
  expire read memory with retention). Needs owner confirmation, eval and
  decision entry before wiring.
- Local LLM use live now: all five tasks (`ask`, `research`, `summary`,
  `comparison`, `cluster`) point at already-loaded `strata-qwen4` on
  llama-swap loopback, 10/day budget, extractive fallback. Current stored
  output: 26 gists (9 model/17 extractive), 5 comparisons (4 model/1
  extractive), 10 cluster judgments (7 same). Figures seam exists but live
  config leaves it extractive. Deterministic/no-model paths: ingest/fetch,
  article extraction/cleanup, hash embeddings (T43), significance markers,
  learned preferences, Scout transitions; TTS deferred.

Deploy 2026-12-30 (commits 5413e6c, 905e9f4, 818ad4a, 044d511): built
release binary and restarted rainbow user service. Verified active,
`/feed` 200, and `Host: 127.attacker.example` now returns 403. Live
server now has sheet parity/focus, atomic job claim, fail-closed disk
guard, transactional retention with asset cascade, exact host/origin
validation, streamed media, and fixed backup script. Full gates: 181
unit + 31 e2e, fmt/clippy/validate_build/check_packet clean.

Backup script and example config fixed (2026-12-30): ops audit found
`set -e` skipped retention after a failed step and `ls -1t` sorted by
mtime. The script now prunes on an EXIT trap and sorts by timestamp
filename, keeping 14; e2e covers normal and failed runs. Rewrote
config/rainbow.example.toml to the actual loader keys with a validation
test. Remaining ops/security items are in improvements.md ## Open.

Security hardening (2026-12-30): security audit confirmed Host prefix
bypass (`127.attacker.example`) and hostname-only Origin compare. Fixed
with exact `IpAddr`/localhost parsing (with `[IPv6]` and port handling)
and full Host-authority Origin comparison including port; e2e covers
prefix host and cross-port POST. Also added media download `--max-filesize`
20 MiB and streamed `/media/` responses in 64 KiB chunks. Remaining
security findings recorded in improvements.md ## Open (LAN API auth T06,
GET state mutations, pairing hardening, endpoint redaction).

Operations hardening (2026-12-30): ops audit confirmed non-atomic job claim,
fail-open disk guard, low-disk ingest job still committed done, and
retention swallowing errors with assets omitted. Fixed: atomic
`UPDATE ... RETURNING` claim, fail-closed `disk_writes_ok` + health/maintain
messaging, `cmd_ingest` returns bool and a refused ingest requeues,
transactional `try_prune_old_at` propagates errors (no last_auto_prune on
failure) and cascades `assets` rows/files. Tests: concurrent claim race,
failed-prune rollback + asset cascade, unknown-disk fail closed. Remaining
ops/security audit findings recorded in improvements.md ## Open (stale
worker result writes, lease/retry contract, backup assets/WAL/drill, script
retention, config example; security host-prefix bypass, POST Origin
authority, LAN API auth T06, GET state mutations, media limits, pairing
hardening).

Story sheet parity and focus fix (2026-12-30): product/UX audit found the
sheet hid correction notices, assets, gist and coverage comparison behind
the Full page link. `/api/story` now includes `notice`, `assets`,
`gist_html`, `comparison_html` and ui.js renders them in the same order;
close/popstate restore the opener even after the sheet element is removed;
help dialog traps Tab and restores focus; background shortcuts are blocked
while a modal is open; nested sheet opens keep the opener; unsaving on
/saved updates the count and empty state. Remaining audit findings are
recorded in improvements.md ## Open (sentence-level grounding, alt text,
touch targets, listen nav/gestures, pagination direction; operations audit
items: atomic job claim/commit, lease contract, disk guard fail-closed,
backup assets/WAL safety, retention error handling, backup script order).

Head refresh e2e added (2026-12-30): committed
http_head_refreshes_on_clean_visit_and_explicit_refresh, covering T03's
real owner flow over the HTTP socket: pinned head inside the refresh
window, clean visit after the window picks up the newer story (re-sealing
byte-identically), and explicit `?refresh=1` forces an immediate
recomposition with 302 to `/feed`. Offline, temp home, deterministic; e2e
29 -> 30, workspace unit tests stay 178. No production code changed.

Reading-flow deploy and overnight queue ready (2026-12-30): commits
cec00b4, ef6a5d2 and ed93a39 built release and restarted the rainbow user
service. Verified active; /feed 200 in 0.02s; clean reload refresh 302 in
0.06s (dedupe + comparison enqueue pre-indexed); live schema v6 with reads,
seen and feed_visit; feed cards render with the sentinel/ui.js asset;
stories 598 and 405 show gist + "How coverage differs" above prose; story
906 figures no longer show 17th-anniversary/MQ-9-style noise. Live job
worker is draining queued summaries (94 current summaries, 119 summary jobs
done, 19 queued at check time; 8 comparisons, 12 done; 40 cluster
judgments). Expanded `docs/build/overnight-tasks.md` into a 30-task queue
across phases A-E with explicit keep-going loop, rotating audit checklist,
hard rules, blocked owner decisions, and a progress log. Full gates green
(184 unit + 37 e2e, fmt/clippy/validate_build/check_packet clean).

Timeline/figure dedupe (2026-12-30, 95ea6bd): story render and /api/story now use `figures_html_for_story`, which drops figure sentences already visible in the timeline while leaving `figures_for_story` extraction unchanged. Unit test `figures_do_not_repeat_timeline_sentences`; live story 906 shows 0 figures (all 4 date sentences were timeline entries), story 208 shows 5 timeline entries + 4 figures with 0 overlap. Deployed release and restarted rainbow; /feed 200. Full gates green (185 unit + 37 e2e).

Coverage enqueue breadth (2026-12-30, 527e6cf): read-only live diagnostic showed 20/20 top stories had gists (114 current summaries, 139 summary jobs done) but 13 token-eligible visit stories had no comparison because enqueue stopped at the first 60 visit ids. `enqueue_visit_comparisons` now scans the whole active visit with the same per-run cap; unit test covers an eligible pair past id 70. Deployed release/restarted rainbow; /feed 200; clean refresh queued 10 comparison jobs (8 comparisons stored, 12 comparison jobs done, 10 queued, 1 failed). Failed jobs: 20 cluster + 1 comparison with attempts=3 and no done_at; triage continues in A3/A7. Full gates green (186 unit + 37 e2e).

Job failure triage (2026-12-30, c9bf5cc): failed jobs now set done_at when attempts are exhausted; test asserts done_at=100 and prune test covers NULL done_at failed rows. Live triage: 20 cluster failures were created 13:41-14:20 before the enqueue budget guard (old 10/day cluster budget), so they are historical; comparison failures (12, 282, 995) are thin sources with fewer than two >=160-char texts after the bounded fetch and are honest abstentions with a same-day cooldown. Live after deploy: comparison jobs 17 done / 13 stored, 3 failed, 1 queued; gists 134, summaries 125. Full gates green (186 unit + 37 e2e).

Seen API e2e (2026-12-30): added `http_seen_api_validates_input_and_ignores_unknown_ids` covering malformed JSON (400), unknown ids (200 marked 0, nothing stored) and mixed known/unknown ids (only existing story stored). Existing `http_seen_downgrades_visible_story_until_reading_reset` covers fresh-visit downgrade and reset. Full gates green (186 unit + 38 e2e). No production code changed.

Backup drill e2e and security test audit (2026-12-30): added `cli_backup_script_real_archive_keeps_sidecar_pairs_and_drills` (real binary, temp home, 14 pre-existing archive+sidecar pairs, one asset, script creates new archive, runs vacuum+drill, retention keeps 14 pairs, new sidecar has 1-still.jpg, explicit drill reports 1 asset). A5 confirmed existing tests cover endpoint redaction, one-time pairing reuse, cross-site refresh rejection and POST-only listen. Full gates green (186 unit + 39 e2e).

Phase A queue complete (2026-12-30, 6157a7d): filtered additional function-word figure units from a live sweep; test added; deployed release/restarted rainbow, /feed 200, 10-story figure sample 34 -> 31 rows with zero junk units. A1-A8 done in overnight-tasks.md with evidence; next task is B1 (sheet gestures). Full gates green (187 unit + 39 e2e).

Sheet gestures (2026-12-30, ac8bebc): `attachSheetGestures` adds swipe-down close at scroll top (transform feedback, reduced-motion off), gutter tap close, and horizontal swipe previous/next using `history.replaceState`; fixed Escape being swallowed while the sheet was open. Unit test `u01_sheet_gestures_and_escape_are_wired`; headless Chrome CDP check in a temp home passed all five flows (`escape close ok`, `outside tap close ok`, `swipe down close ok`, `swipe next ok /story/3`, `swipe prev + close ok`). Deployed release/restarted rainbow; live ui.js asset includes gestures. Full gates green (188 unit + 39 e2e). Next queue task: B2 (alt text + accessibility).

Media alt text + accessibility check (2026-12-30, fe42499): `assets.alt` added to SCHEMA and via idempotent `add_asset_columns`; `media import` takes optional [alt] (300-char cap), renders on img alt and video aria-label, empty alt for decorative. Tests: `x02_asset_alt_column_is_added_to_an_old_db`, updated x02 unit/e2e. contrast_check.py all OK; headless Chrome (temp home) checked 200%-zoom desktop and 390px mobile on /feed, /story/1, /settings, /sources: no horizontal overflow, visible buttons/inputs/selects/nav links >=44px, Tab order Rainbow/Feed/Topics/Saved/Sources/Search. Deployed release; live assets table has alt column. Full gates green (189 unit + 39 e2e). Next: B3 committed reading-flow browser script.

Reading-flow browser check script (2026-12-30): `scripts/reading_flow_check.py` starts a temp-home server with 55 unique seeded stories, drives headless Chrome over CDP, verifies infinite scroll (20 -> 40 cards, no navigation, no duplicate ids, history length stays 2), visible cards create `seen` rows, reload rotates a seen head below unseen stories, and writes desktop/mobile light/dark screenshots to `/tmp/opencode/reading-flow/`. Skips cleanly without Chrome or python websockets; env RAINBOW_BIN/RAINBOW_CHECK_OUT override defaults. Output: `reading-flow check ok: cards 20 -> 40 after scroll, seen=20, dups=0, reload old_head_seen=yes, new_head_unseen=yes`. Full gates green (189 unit + 39 e2e). Next queue task: B4 (search/saved/caught-up UX pass).

Search/saved UX fixes (2026-12-30, bfc88ef): `/search?q=zzzxxynomatch` on the live store returned 20 unrelated cards because the hashed embedding fallback scored bucket collisions; embedding fallback hits are now filtered to stories containing a query term (also covered by new e2e after `rainbow reindex`). `/saved` now loads stories by saved ids, keeping significance-0 stories saved from search and preserving saved order; new e2e covers save, count, unsave, empty state. Deployed release/restarted rainbow; live nonsense search 0 result(s), quantum 11 result(s). Full gates green (189 unit + 41 e2e). Next queue task: B5 (source pages and health UX).

Sources UX (2026-12-30, bfac335): add-source form reads the JSON error from `/api/sources/add` and toasts the actual reason; OPML import reads `added` and reports counts or no-new-sources, clearing the file input. No `/source/<id>` route exists; /sources rows show topic, health, relative check time, toggle/delete. Tests: new JS assertions + expanded `http_sources_add_guard_rejects_private_and_empty`. Deployed release; live ui.js serves the updated handlers. Full gates green (190 unit + 41 e2e). Next: B6 mobile reading audit.

Mobile reading audit (2026-12-30, 4b6cf95): ran headless Chrome at 390px against a sqlite `.backup` copy of the live store; /feed, /story/598 (gist+comparison+correction+figures), story sheet and listen panel had no horizontal overflow, no clipped text, no controls under 43px. Visual check of the listen panel screenshot found wrapped sentence buttons overlapping (flex shrink); fixed with `.listen-seg{flex:0 0 auto;align-items:flex-start;white-space:normal;overflow-wrap:anywhere;height:auto}`. Post-fix screenshot looks clean (stacked wrapped rows, internal scroll). CSS test assertion added. Deployed release/restarted rainbow; /feed 200. Full gates green (190 unit + 41 e2e). Next queue task: B7 proposal, then B8 reader JS resilience.

Phase B complete (2026-12-30): B7 proposal `docs/proposals-sentence-citations-2026-12-30.md` (design only); B8 reader resilience in ui.js: infinite scroll dedupes by id and retries failed page fetches twice with backoff then shows a Retry button, failed /api/seen posts retry up to 2 times after 2s, speechSynthesis onerror stops the listen panel. Unit test `b8_reader_resilience_handles_scroll_seen_and_speech_failures`; browser check with page-2 blocked then unblocked recovered 20 -> 40 cards with 0 duplicates (`B8 RETRY CHECK PASSED`). Full gates green (191 unit + 41 e2e). Next queue task: C1 (extract visit/read/seen composition).

Visit seam extracted (2026-12-30): C1 done; reading-memory/visit functions now live in `crates/rainbow-cli/src/visit.rs` (143 lines), imported explicitly from main.rs (14889 -> 14760 lines, -129). Pure refactor; all existing visit/read/seen/anchor tests and full gates unchanged (191 unit + 41 e2e). Next queue task: C2 (5,000-story performance benchmark).

5,000-story scale benchmark (2026-12-30): added `rainbow bench [n]` and `scripts/perf_scale_check.sh` (temp-home 5,012-story fixture, 10% same-event pairs; in-process medians + real HTTP). Baseline: load_stories_learned_lite 16.3 ms, unseen_stories+dedupe 24.0 ms, visit page-2 load 0.32 ms, first clean /feed 100.0 ms, steady /feed 29.8 ms, /feed?page=2 1.3 ms, /story/1 43.5 ms, /api/story/1 43.3 ms. No cache/micro-optimization added; the existing token-index dedupe holds up at this scale. Full gates green (191 unit + 41 e2e). Next queue task: C3 (query-plan and index audit).

Query indexes (2026-12-30, 6b19e10): EXPLAIN QUERY PLAN + synthetic 5k-story/10k-asset/20k-job benchmark showed assets story lookup 0.253 -> 0.005 ms, job-active 2.651 -> 0.003 ms, saved list 0.064 -> 0.048 ms after adding idx_assets_story, idx_jobs_kind_payload, idx_saved_at in ensure_indexes. Migration test drops/recreates on an old DB twice and checks the query plan; live DB confirmed all three indexes after restart/feed 200. Full gates green (192 unit + 41 e2e).

Worker lease/retry contract (2026-12-30): atomic UPDATE...RETURNING claim, fixed 60s lease with role owner string, MAX_JOB_ATTEMPTS=3 (immediate requeue until exhausted, then failed with done_at=now), owner-checked commit_job/commit_with_result/fail_job; stale owner cannot commit/fail a reclaimed job. Test added `c4_stale_owner_cannot_fail_or_commit_a_reclaimed_job`; no production semantics changed. Full gates green (193 unit + 41 e2e). Next queue task: C5 (config/example truth pass).

Config truth pass (2026-12-30): config/rainbow.example.toml head_refresh_secs 600 -> 0 with semantics; added figures strategy/model to both example and DEFAULT_CONFIG_TEMPLATE; documented 500/day local Qwen4 budget vs code default 10 and that seen/gists/comparisons/clustering need no extra keys; fixed stale config crate comments. Test expanded (known keys, refresh 0 matches scheduler_config, retention 30, six strategies, 500 mention, template clean). Full gates green (194 unit + 41 e2e). Next queue task: C6 (error-path sweep).

Error-path sweep (2026-12-30): scanned all non-test production code for unwrap/expect/panic; none in request/ingest/job/storage/render. Fixed `parse_date` panic on month-leading short strings (tokens[1]/[2] indexing -> Option via get); test `parse_date_short_month_inputs_return_none_without_panicking`; llm retry unreachable now has a message. Full gates green (195 unit + 41 e2e). Phase C complete; next queue task D1 (clustering audit).

Owner story-page feedback implemented (2026-12-30): removed correction explanation card from page/sheet (badge + changed-since-read hint + previous-version details remain) and removed the publisher-description-only notice from page, sheet JS, API shape and CSS. Updated http_corrected_story_shows_notice_and_preserved_prior_version and e01 unit test (assert badge, no Correction card). Added Phase F tasks F1-F13 to overnight-tasks.md covering owner direction: model-written conditional timeline (F2, eval+decision), rethink 'Passages it rests on' with direct quotes (F3), story brief structure proposal (F4), earlier coverage/background from feed (F5), deterministic direct quotes (F6), extractive timeline quality (F7), footer declutter (F8), structured brief eval (F9), comparison evidence pinning (F10), abbreviation-safe sentence splitting (F11), regression screenshot pack (F12), story-page idea backlog (F13). D1 clustering audit and D2 synthesis quality analysis written. Full gates green (195 unit + 41 e2e).

Standing reviews queued (2026-12-30): added Phase R tasks R1-R11 to docs/build/overnight-tasks.md at the owner's request: whole-system review, security review, UI/UX review, code quality review, story-page product review, ops/perf/reliability review, test coverage review, privacy/trust review, product/content quality review, release/docs/tooling review, and an anything-else idea sweep. Each pass writes docs/reviews/<type>-YYYY-MM-DD.md, updates handoff, and adds 3-5 concrete follow-up tasks; findings fixed with tests; never weaken guards or change ranking/prompts without eval + decision.

Source expansion D3 (2026-12-30): probed 18 candidate feeds, temp-home ingested 9, added 6 verified to STARTER_OPML (45->51) and live roster (58->64): BBC Health, KFF Health News, Math with Bad Drawings, Guardian Science, The Marginalian, Literary Hub. Rejects recorded in improvements.md (Nature Medicine 0/8 sig, CDC 2/26, Science News 2/20; HTML/403/404/redirect probes). Live source count verified 64 (culture 6, health 6, math 5, science 5). Full gates green (195 unit + 41 e2e).

Full review with a larger model (2026-12-30, evening): report in `docs/reviews/full-review-2026-12-30.md`; 34 Phase G tasks added (G1 revision bounding decision, G2 URL-collapse guard, G3 corrected-story gist refresh, G6-G8 story-page/search/config performance, G9-G12 request hardening and input validation, G13 graceful shutdown, G14-G17 search paging/day markers/since-last-visit/position restore, G18 health additions, G19-G21 main.rs/ui.js decomposition, G22-G23 backup and orphan cleanup, G24-G26 source UX, first run, autodiscovery, G27-G29 fuzz/concurrency/prompt-version check, G30-G34 hide action, a11y, docs truth, offline and export proposals). Critical fix shipped: Atom story identity (`e413aa5`, decisions entry added); live bogus rows removed after backup `backups/rainbow-20261230-205157-manual-atomfix.sqlite3`; Chalkbeat now 55 stories; revision rows 2,000 -> 562. Live: 64 sources, service active, /feed 200. Full gates green (191 + 2 + 41 + 9 tests).

G2/G4 ingest guards (2026-12-30): `collapse_feed_items` in cmd_ingest drops duplicate-link items (first wins), skips empty/non-http links, warns per feed; tests `g2_collapse_feed_items_keeps_one_story_per_link_and_skips_unkeyed` and `g4_rss_item_without_link_never_takes_a_content_href`. Full gates green (193 unit + 41 e2e).

Follow-up review (2026-12-30, second pass): fixed url_decode panic on `%` + multibyte (`url_decode_handles_multibyte_percent_without_panicking`); wrote docs/reviews/followup-review-2026-12-30.md; added Phase H H1-H6 (surface ingest anomalies, transitive SAME closure eval+decision, guarded CLI add-source, privacy headers, trim feed URLs, URL canonicalization proposal). Queue now has phases A-H and R with explicit keep-going and review tasks; ready for smaller local models. Full gates green (195 unit + 41 e2e after url_decode test).

Owner decision briefs (2026-12-30): docs/owner-decisions-2026-12-30.md lists the five open choices with options/cost/recommendation (significance scorer direction linked to eval, LAN mutation auth T06 with 0.0.0.0 tradeoff, TTS E03, EarthSky digest splitting, Secure cookie behind TLS proxy). README counts updated 45 -> 51 starter feeds and feed reload/seen semantics described accurately. Full gates green (194 CLI unit + 2 extract + 41 HTTP e2e + other crates).

E2/E3 release and live health (2026-12-30): smoke_clean ok; release_receipt all six gates ok and docs/build/release-receipt.{md,json} refreshed. Live health: files 2084 stories, 63/63 healthy sources, jobs 0/0, 83GB free, one warn (25 failed jobs in last 24h = 20 historical cluster + 4 thin comparison + 1 summary); doctor schema v6, scheduler on, refresh 0, five model tasks. Added H7 (broken-pipe-safe CLI output, observed in smoke pipe) and H8 (failed-job health breakdown).

Owner attribution badge + content/UI audit + G1 (2026-12-30): gist/comparison attribution is now a small `LLM`/`code` badge beside the heading with the honest sentence in the title tooltip (commit `ef5942b`, verified live on three gist pages). Owner-requested audits written to `docs/reviews/content-ui-audit-2026-12-30.md` from eight live story pages; Phase J tasks J1-J3 added (figure year/caption/credit quality, community-thread guard eval+decision, kicker/byline dedupe + feedback-note wording). H3/H4/H5/F7 marked done with `cc220f2` evidence. G1 shipped: decision entry in `docs/decisions.md`; `bound_story_revisions` (newest 5 full, older stubbed, saved kept, orphans >30d dropped) in rainbow-store; daily scheduler gate + `rainbow maintain revisions`; health now reports `revisions=` and `rev_body_bytes=`. Four unit tests + temp-home e2e (exact stub/orphan rows verified, idempotent). Full gates green (198 unit + 41 e2e). Next: J1 figure quality sweep, then G3 (corrected-story gist refresh) or the R review passes.

J1 figure quality (2026-12-30): `is_year_modifier` (bare 1900-2099 year + noun = date modifier, trailing year in long sentences dropped; short year-as-point sentences kept), photo-credit boilerplate (Getty/Shutterstock/AP Photo/photo credit/courtesy/leading Reuters and photo:), weak units +diabetes +respectively. Regression test uses the exact audit shapes from stories 208/2013/680. Live sweep of the 8 audit pages: 14 -> 13 figure rows, every flagged shape gone, remaining rows are real number sentences. Number-comma cosmetics ("1,000" renders "1000") noted for F13. Full gates green (198 + 6 enrich + 41 e2e), deployed, live verified.

J2 community-thread guard (2026-12-30): evaluation `docs/eval-community-threads-2026-12-30.md` (11/307 community stories question-form, all hand-checked threads; link-only HN rejected as a rule; Lemmy commentary-at-sig-60 recorded in the owner significance brief) + decision entry. `is_forum_thread` in `cmd_ingest` skips question-form/"Ask HN:" titles from news.ycombinator.com, lemmy.world, lobste.rs with a per-feed warning; news sites and Slashdot/Kottke untouched. Unit test + temp-home e2e against the real feeds: 2 threads skipped, 48 forum stories stored, 0 question titles. Full gates green (199 unit + 41 e2e), deployed.

J3 kicker/byline dedupe + plain feedback note (2026-12-30): story page kicker is now `← Feed · topic` (duplicate source span removed; byline keeps source · date · revision), sheet kicker keeps only the topic, and the cryptic "Topic X: Weight up / Weight down" note now reads "Show more or less of X: More / Less" (same topic-weight actions). New e2e `http_story_kicker_has_no_source_and_feedback_note_is_plain`; live story 2013 verified. Full gates green (199 unit + 42 e2e), deployed. x01 TLS e2e flaked once under parallel load (proxy-start timing) but passes in isolation and on re-run; unrelated to these changes.

G3 corrected-story gist refresh (2026-12-30): verified no gap. `summary_for` is keyed by (story_id, revision), so a revision bump invalidates the pinned summary and the enqueue paths requeue the story (cooldown only for an active or same-day-failed job). New unit test `g3_revised_story_requeues_summary_and_never_shows_a_stale_gist` + e2e `http_corrected_story_requeues_and_rerenders_fresh_gist` (stale gist never renders; CLI enqueue + worker produce a fresh extractive gist grounded in the corrected text). One fixture lesson: the corrected body must clear the 160-char thin floor or generate_summary honestly returns None. Full gates green (200 unit + 43 e2e).

R2 security review, second pass (2026-12-30): `docs/reviews/security-review-2026-12-30-pass2.md`. Fresh-eyes review of the day's diffs (badge title escaping, G1 static SQL + local CLI, J1 text-only filters, J2 host-parse fail-open analysis, J3 escaped markup) found no new attack surface. Regression sweep green: redaction/pairing/cross-site/POST-only/private-IP/URL-guard tests, FTS query handling (keywords strip punctuation, parameterized MATCH), live CSP/Referrer-Policy/Permissions-Policy/nosniff headers, 403 on foreign Host, smoke_clean ok. Known open issue re-observed: H7 broken-pipe panic on `doctor | grep -q` (cosmetic; queue owns the fix). No code changes.

H8 actionable failed-job health (2026-12-30): the `>20 failed in 24h` warning now breaks down by kind, counts numeric payloads whose story no longer exists, and names the newest three failures (kind, payload truncated to 30 chars, attempts, relative time). Threshold unchanged. Test `h8_failed_job_warning_breaks_down_by_kind_and_names_newest`. Live output: "25 job(s) failed in the last 24h (cluster=20, comparison=4, summary=1); newest: comparison 726 (x3, 1h ago); ..." matching the E3 triage. Full gates green (201 unit + 43 e2e), deployed.

H7 broken-pipe-safe CLI output (2026-12-30): `out_line!` macro (same syntax as `println!`) exits quietly on `ErrorKind::BrokenPipe` and reports any other write error; `cmd_doctor`, `cmd_health` and `cmd_validate` write through it (19 sites). The workspace forbids unsafe code, so the SIGPIPE-reset variant was rejected for the helper. E2e `h7_broken_pipe_exits_quietly` runs `doctor | head -1` five times asserting no panic noise. Live: `doctor | grep -q` and `| head -1` give empty stderr; smoke_clean.sh is now panic-free. Full gates green (201 unit + 44 e2e), deployed.

G5 revision-churn health (2026-12-30): `health_revision_churn_issues` warns when any story exceeds 10 revisions in 24h (snapshot time = `story_revisions.saved_at`, kept even when G1 stubs bodies) and names the top 3 churners (`#id title xN`). Test `g5_revision_churn_warning_names_top_churners` (churning/steady/old-churn; exactly 10 does not warn). Live: "8 stories revised >10 times in 24h; top churn: #1741 … x24; #1742 … x14; #1760 … x13" — the G1 churning story leads, so the signal is immediately useful. Full gates green (202 unit + 44 e2e), deployed.

G6 related_versions perf (2026-12-30): related versions now matched from `load_stories_lite` (body-less); the SAME set and the related list are computed once per request and shared by `related_html`/`comparison_html`/`why_clustered` (they take the precomputed slice), removing the 3-4x full-body store reload per story page. `comparison_cluster` resolves each member's stored body by id so comparison grounding is unchanged. Timings (perf_scale_check, 5k stories): /story/1 41.8 -> 13.6 ms, /api/story/1 41.2 -> 13.7 ms (3x). s03/s05/related unit tests + 44 e2e green; live feed/story/api 200. Full gates green (202 unit + 44 e2e), deployed.

G7 search perf (2026-12-30): `stories_for_ranked_ids` now selects only the ranked rows by primary key (`WHERE id IN (...)`, parameterized) and restores rank order by walking the ranked id list, instead of mapping every story (with bodies) into a HashMap. Significance-0 hits still survive; `u02_search_maps_ranked_ids_through_the_full_pool` green. Live: /search?q=climate 7.7 -> 1.4 ms, ?election 7.6 -> 1.6 ms, ?the 8.6 -> 2.7 ms; 20 results for "climate", honest count line, 200. Full gates green (202 unit + 44 e2e), deployed.

G8 config cache (2026-12-30): `config_entries()` now caches the parsed entries in a `Mutex<Option<CachedConfig>>` keyed by (path, mtime, len); an unchanged file is served from the cache and any change is picked up on the next call. The pure `cached_config_load` helper is unit-tested with a counting loader (`g8_config_cache_reuses_unchanged_file_and_picks_up_changes`): first call reads once, unchanged file is not re-read, changed file is re-read and visible. Config is only written at init, so no in-process write-then-read path can go stale. No behavior change: 203 unit + 44 e2e green, live feed/story 200, health unchanged. Full gates green, deployed.

G9 request caps (2026-12-30): one real gap found and fixed — `Transfer-Encoding: chunked` was silently ignored (only Content-Length is read), so it is now refused explicitly with 400 (also removes the Content-Length/Transfer-Encoding smuggling ambiguity). The other caps were already correct and are now covered by e2e: 1 MB+ body refused on the header before it is read, 9 KB header line refused (MAX_LINE_BYTES 8192), 101 headers refused (MAX_HEADERS 100), and a slow partial request dropped by the 5 s read timeout without blocking a concurrent healthy request (B served < 2 s during A's stall, A dropped ~5 s). Tests `g9_request_caps_refuse_oversize_body_chunked_and_big_headers`, `g9_slow_partial_request_times_out_without_blocking_others`. Live: chunked -> 400, feed -> 200. Full gates green (203 unit + 46 e2e), deployed.

G10 fail-closed randomness (2026-12-30): the clock+pid fallback in `random_session_token` is gone. It now returns `Option<String>`, `None` when `/dev/urandom` is unavailable or unreadable; `issue_session` returns `Option`; the pairing route refuses with 503 `{"error":"random source unavailable"}` instead of minting a guessable session cookie. The 16-byte read is split into `session_token_from<R: Read>` so the failure path is injectable. Test `g10_session_token_fails_closed_without_randomness` (empty source, error source, 16-byte source yields a 32-char hex token, live path works); `t12_pair_issues_session_cookie_and_session_validates` updated. Full gates green (204 unit + 46 e2e), deployed; live feed + /pair 200.

G11 Cache-Control (2026-12-30): `respond_with_extra` now defaults to `Cache-Control: no-cache` unless the caller supplies its own, so every HTML/JSON/text response is uncacheable (a phone back/reload never shows a stale visit) while asset routes keep their `immutable` / short `max-age`. `respond_redirect` also sends `no-cache` (a stale redirect would misroute a reload). Assertion added to `http_sealed_page_byte_identical_on_repeat`; `http_feed_whole_card_opens_and_assets_cached` still confirms assets keep immutable/max-age=300. Live: /feed and /story -> `no-cache`, /assets/ui.css -> `public, max-age=31536000, immutable`. Full gates green (204 unit + 46 e2e), deployed.

G12 source input validation (2026-12-30): new `validate_source_fields` (name required, <= 120 chars; topic <= 60; URL <= 2048; plus the `check_url` public-IP guard) is shared by `add_source_row` and `install_opml`. `install_opml` returns `OpmlImport { inserted, rejected, capped }`: every outline is validated, rejects are counted with reasons, and one import is capped at 500 sources. The `/api/sources/import` response carries `added`/`rejected`/`capped`; the CLI prints a "skipped N source(s)" summary; the Sources-page toast shows the first 3 rejects and the cap. Test `g12_source_input_caps_and_opml_import_validation` covers all caps, a private URL, a mixed good/bad OPML and a 501-source flood capped at 500; `b5` import toast assertion updated. Live: a mixed OPML import returned `{"added":1,"rejected":["priv: private IP blocked"]}` (test row removed afterwards, store back to 64 sources). Full gates green (205 unit + 46 e2e), deployed.

G13 graceful shutdown (2026-12-30): SIGTERM/SIGINT are caught with `signal-hook` (flag registration; no unsafe, which the workspace forbids). The accept loop is non-blocking and ends on the stop flag; in-flight requests drain with a bounded 5 s wait; then `requeue_leases` returns every lease whose owner ends with this process's `:<pid>` to the queue (jobs that used their attempts are marked failed instead). Scheduler and job worker claim with pid-suffixed owners (`scheduler:<pid>`, `job-worker:<pid>`), so shutdown never touches another process's leases. New dep: `signal-hook = "0.3"` (light: signal-hook + registry + errno; libc already in the tree); `rusqlite` added as a dev-dependency for the e2e. Tests: unit `g13_requeue_leases_returns_own_and_fails_exhausted`; e2e `g13_sigterm_requeues_own_leases_and_exits_cleanly` (real SIGTERM, server exits < 8 s, unexpired own lease back to `queued`). README documents the behavior. Live: restart logs "shutdown: drained and exited", 0 leased jobs after, zero stuck-lease warnings, feed 200. Full gates green (206 unit + 47 e2e), deployed.

G14 search pagination (2026-12-30): `/search` ranks the whole match set (`SEARCH_RANK_CAP` = 200 safety valve) and serves 20 ids per page via a 1-based `page` param (saturating math; garbage/zero fall back to page 1). Only one page of rows loads per request. Count line is honest: total matches plus "page X of Y" when multi-page, "200+" at the cap. Next/Previous appear only when they go somewhere; beyond-the-last page is an honest empty page with Previous only. E2e `g14_search_paginates_with_honest_counts_and_pager` inserts 45 stories (with FTS rows maintained like `insert_story`) and checks page sizes 20/20/5, no overlap + full coverage, pager placement, garbage page values and the zero state. Live: "climate" -> "29 result(s), page 1 of 2" with Next; no-match -> "0 result(s)". Full gates green (206 unit + 48 e2e), deployed.

G15 day markers (2026-12-30): small `day-marker` dividers ("Today", "Yesterday", else "Monday, Dec 28", year added when it differs) sit above the first card of each day group in the feed; both layouts share the markup. `render_feed_cards` folds in the old `render_cards` (single caller, removed). Dividers derive from `published` only, anchored to the frozen visit day (`feed_visit.created`) so sealed pages stay byte-identical; a page starting mid-day compares against the previous page's last card day so infinite scroll never repeats a divider. Stories without a published date carry no day and break no chain. One real bug caught in live verification: UTC day boundaries labelled the owner's whole evening "Yesterday" (22:15 EST is already the next UTC day), so boundaries now follow the host's local day via `date +%z` read once per process (cached, UTC fallback); the current-offset DST edge is documented in docs/decisions.md. Tests: 3 unit (labels/weekday anchors, offset parsing, divider order + page boundaries) and 2 e2e (fixture feed markers + byte identity; 25 inserted stories over two local days proving page 1 opens "Today", page 2 opens "Yesterday" above its first card, both pages byte-identical). Screenshots light/dark x desktop/mobile in /tmp/opencode/g15-shots, backgrounds pixel-verified. Live: "Today / Yesterday / Monday, Dec 28 / Sunday, Dec 27 / Thursday, Dec 24". Full gates green (209 unit + 50 e2e), deployed.

G16 "since you were last here" (2026-12-30): page-1 catch-up digest for a returning reader. `feed_visit.since` stores the previous visit's `created`, carried over by `start_visit` on every recomposition (0 on a first visit, so the digest stays hidden until the reader has actually been away; old DBs gain the column via `add_visit_columns`, no version bump). The digest is the top 10 stories published in `(since, visit.created]` that are neither read nor seen, ranked `significance DESC, published DESC, id DESC`; bounding by the frozen `visit.created` keeps the page sealed (mid-visit arrivals join the next digest, not this one). Read+seen exclusion makes the "Mark all as seen" button (the existing origin-checked `/api/seen`) clear the digest consistently. No time-gap gate: it only appears when there is genuinely something new since the last visit, so a quick return with no new stories shows nothing. Rendered as a compact labelled list (not full cards) with its own `.catchup` CSS, so the feed's seen-on-scroll observer does not auto-clear it; the explicit button is the catch-up action. Tests: 3 unit (since anchoring, window/rank/exclusions + cap-at-10, render markup + escaping) and 1 e2e (first visit no digest; backdated visit + inserted stories show it; byte-identical repeat; mark-all-seen clears it). Four light/dark x desktop/mobile screenshots in /tmp/opencode/g16-shots, both modes verified by eye (the seen-on-scroll observer had to be reset between captures because the default immediate fresh-head recomposes on every load). decisions.md entry records the design. Live: migrated (`since` column present), feed 200, digest correctly empty (newest story predates `since`) until a story arrives after the last visit. Full gates green (212 unit + 51 e2e), deployed.

G17 reading position restore (2026-12-30): client-side position restore per the task's second option. `ui.js` saves the first-visible card id to `sessionStorage` (120ms-throttled scroll listener, feed pages without a topic filter so topic scrolling never overwrites the feed position) and on load `restoreFeedPosition` scrolls back to it; when the story sits beyond page 1 the exposed `window.__rbFeed` loader appends pages (six-append cap, waits for in-flight loads) until it is present, and a story that left the visit leaves the feed honestly at the top. No server change, no new endpoint, no DB state: position is a story id in the reader's own tab storage, never sent anywhere, cleared when the tab closes. Chose sessionStorage over `?anchor=<id>` because the feed already uses `anchor` for sealed-page pagination (I06) and a URL would leak scroll state into shareable links; decisions.md entry records the tradeoff. Fresh-head (S06) interaction: the head still decides which stories lead; restore only finds the saved story in the recomposed visit and scrolls to it, no redirect. Self-review findings: (1) the first browser-check run failed because the page's smooth `scroll-behavior` animated the setup jump and the position was sampled mid-animation — the check now forces instant scroll and polls for visibility instead of a fixed sleep; (2) the saved id is validated numeric before being used in a selector so a tampered/malformed value cannot throw and kill the restore loop (sessionStorage is same-origin, so this is robustness, not a security boundary). End-to-end: `scripts/reading_flow_check.py` (temp home, seeded stories, headless Chrome via CDP) now asserts cards 20 -> 40 after scroll, seen tracking, fresh-head rotation, and position restore (scroll to deep story, reload, same story visible); output "reading-flow check ok: ... position_restore=target_visible=yes", screenshots incl. desktop-position-restored in /tmp/opencode/reading-flow. Wired as the G17 case of `scripts/check_packet.sh` so the gate repeats it. Full gates green: fmt OK, clippy -D warnings clean, 212 unit + 51 e2e + doc tests 0 fail, validate_build ok (46 packets), check_packet.sh G17 pass. Deployed (release rebuilt, service restarted).

G18 health/drill additions (2026-12-30): `rainbow health` gains a second line with DB size, WAL size, newest-backup age and model-endpoint reachability. Sizes are file metadata of `rainbow.sqlite3` and its `-wal`; backup age is the newest mtime across `backup.sqlite3` and `backups/rainbow-*.sqlite3` (whole days, 0 when fresh); reachability is one 500ms TCP connect to the first configured local provider (no HTTP round trip, not in the per-tick `health_checks`, command-only) reading `reachable`/`unreachable`/`not-configured`/`unknown`. Revision churn was already shipped by G5 and stays. A missing or >2-day-old backup now warns in `health_checks` (area `backup`), so the scheduler journal and the health command agree; the fresh-home contract changed accordingly (a new home warns until its first backup) and `health_checks_clean_database_reports_no_issues` was updated to assert the backup warning is the only issue on a clean home. Drill path: `run_drill` fail-closes on `PRAGMA quick_check` of the live DB before backing it up, and the scheduler runs `weekly_quick_check` (maintenance-key gated at 7 days) so the live DB gets a periodic integrity pass between the daily timer's archive drills (which already verify with the full `integrity_check`). Tests: `g18_backup_age_warning_and_storage_helpers` (pure mtime math, warn thresholds, fs scan, sizes), `g18_quick_check_gates_healthy_and_rejects_garbage`, `g18_weekly_quick_check_runs_and_gates_on_maintenance_key`, `g18_endpoint_host_port_parses_hosts_and_ports` in rainbow-llm. `scripts/check_packet.sh` gains a G18 case (temp-home init + health lines + drill); first version failed under `pipefail` because a fresh fixture home's `health` exits 1 on the feed-error issue, fixed by capturing output first. Live evidence: health prints "db_mb=15 wal_mb=0 newest_backup=0d ago model_endpoint=reachable" plus the existing churn/budget warnings; `rainbow drill` on the live home prints "drill ok: backup verified, restore round-trip kept 2162 stories". Self-review findings: (1) the first `health_backup_issues` signature took a directory, forcing fs mtime tricks to test the >2d path, so it was refactored to take the mtime (pure) and the fs scan stays a thin wrapper; (2) the weekly quick_check is the "weekly drill path" the task names: the daily timer drills archives, this checks the live DB between drills and prints to the journal; (3) observed while live: 20 cluster + 4 comparison job failures in 24h with no error column to diagnose them — follow-up task recorded in improvements.md (jobs.last_error + health surfacing). Full gates green: fmt OK, clippy -D warnings clean, 215 unit + 51 e2e + llm/doc tests 0 fail, validate_build ok (46 packets), check_packet.sh G18 pass. Deployed (release rebuilt, service restarted, feed 200).

G19 step 1: test module out of main.rs (2026-12-30). The inline `mod tests` (7233 lines) moved verbatim into `crates/rainbow-cli/src/tests/`: auth.rs (3), ingest.rs (27), jobs.rs (43), media.rs (8), render.rs (25), router.rs (20), misc.rs (88, cross-cutting tests without a phase prefix) plus common.rs holding the shared `tmp_db` helper (now `pub` so the area globs see it). main.rs is 16833 -> 9624 lines; the module became eight `#[cfg(test)] #[path = "tests/<area>.rs"] mod tests_<area>;` declarations. Area assignment is cosmetic (keyword classifier); every item moved verbatim so behavior is unchanged. Compile fixes: two `include_str!("../../../config/...")` paths in misc.rs needed one more `../` (file moved a level deeper); router.rs's vacuous `e02_ask_and_research_cancel_in_flight_requests` was removed — it source-scanned main.rs for "AbortController"/"__askCtl" strings that existed only in its own assertions, and neither ui.js nor main.rs has any abort mechanism (follow-up task filed in improvements.md for real client cancellation). Unit count 215 -> 214 for that reason; no other test changed. Self-review: confirmed the main.rs diff is pure deletion + declarations (24 insertions, 7233 deletions), all declarations carry `#[cfg(test)]`, and the per-file test counts sum to 214. Gates: fmt OK, clippy -D warnings clean (removed unused `tests_common` globs from files that never call tmp_db), 214 unit + 51 e2e + llm/doc tests 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. Next: the seam extractions (router, render, jobs, media, auth, ingest), one per commit, each with the full gates.

G19 step 2: router seam (2026-12-30). `handle` (request dispatch plus every route handler, 1207 lines) moved verbatim into `crates/rainbow-cli/src/router.rs` as `pub(crate) fn handle`; the accept loop in `serve` now calls `router::handle(&mut s)`. main.rs 9624 -> 8417 lines. The child module gets an explicit `use crate::{...}` list (clippy's wildcard-import lint denies `use crate::*;`); the compiler help listed exactly the referenced names, and one of them (BufRead) turned out unused and was dropped. No other call sites exist. Self-review: the move is verbatim except the visibility keyword and the import header; `#[allow(clippy::too_many_lines)]` moved with the function; e2e http tests (which drive the real binary) still pass, so routing behavior is unchanged. Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e + llm/doc tests 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. Next seams: render, jobs, media, auth, ingest, one per commit.

G19 step 3: presentation seam (2026-12-30). 22 presentation items (render_feed_cards, card_inner, render_catchup, topic_feed_html, topic_tiles, page, layout_script, asset/css/js versions, the day-marker cluster civil_from_days/unix_day/unix_day_local/local_offset_secs/parse_z_offset/weekday_name/day_label/WEEKDAYS, relative_time, safe_snippet, paragraphs, pager_html) moved verbatim into `crates/rainbow-cli/src/render.rs` as `pub(crate)`. main.rs 8417 -> 7993 lines. Because the child module's items are not in the root namespace, main.rs keeps a trimmed `pub(crate) use render::{...}` re-export for the names root code still uses, and tests/media.rs, tests/render.rs and tests/misc.rs got explicit `use crate::render::{...}` lines for the names they use that root does not. WEEKDAYS stayed internal to render (day_label uses it). Two script bugs fixed along the way (an off-by-one that ate the next item's signature line when items were adjacent, and an end-scan that swallowed the next item's doc comment); both were caught by cargo check before any commit. Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. Remaining seams: jobs, media, auth, ingest.

G19 step 4: jobs seam (2026-12-30). 19 job-lifecycle items moved verbatim into `crates/rainbow-cli/src/jobs.rs` as `pub(crate)`: the enqueue_* family (head/visible/saved summaries, head/visit comparisons, cluster judgments, thin-article backlog, research), the lease mechanics (claim_job, requeue_leases, fail_job, enqueue_job, commit_with_result, MAX_JOB_ATTEMPTS), the worker (spawn_job_worker, run_one_job), prune_finished_jobs and job_active_or_failed_today. main.rs 7993 -> 7481 lines. The model-call internals (generate_summary/generate_comparison/generate_cluster_verdict and the write_* row helpers) stay in main.rs for now; jobs.rs imports them, so the seam is lifecycle-only and the enrich logic remains to be split later if wanted. Root re-export kept only for names root code still calls; tests/jobs.rs and tests/misc.rs import the rest explicitly (the first attempt left four names in the re-export that only tests used, caught by clippy's unused-import lint). Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. Remaining seams: media, auth, ingest.

G19 step 5: media seam (2026-12-30). Nine media items moved verbatim into `crates/rainbow-cli/src/media.rs`: media_kind_for, valid_dimensions, encode_args (the ffmpeg argument builder), media_content_type, register_local_asset, probe_dimensions, safe_asset_rel (path-traversal guard), assets_html, cmd_media. main.rs 7481 -> 7212 lines. The re-export keeps only what root code calls (assets_html, cmd_media, media_content_type, safe_asset_rel); tests/media.rs imports the four encode/probe-family names it uses directly. Full gates green (214 unit + 51 e2e), suite + check_packet pass. Remaining seams: auth, ingest.

G19 step 6: auth seam (2026-12-30). Eight pairing/session items moved verbatim into `crates/rainbow-cli/src/auth.rs`: sha256_hex (the compact std-only SHA-256), pair_rate_allowed, session_token_from, issue_session, pairing_valid, consume_pairing, cmd_pair, pair_page_html. main.rs 7212 -> 7032 lines. One repair: sha256_hex carried a multi-line `#[allow(clippy::many_single_char_names, clippy::unreadable_literal, ...)]` block that the mover's single-line attribute scan did not capture, so the moved table tripped pedantic lints; the doc+allow block was reattached in auth.rs and the dangling remnant (which had landed above `static PAIR_RATE`) removed from main.rs. Lesson recorded for the remaining ingest seam: check for multi-line attributes on moved items. Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. Remaining seam: ingest.

G19 step 7: ingest seam (2026-12-30). Six items moved verbatim into `crates/rainbow-cli/src/ingest.rs`: browser_policy (opt-in, no-credentials headless-browser fetch policy), browser_binary, browser_fetch, cmd_browse, source_identity, cmd_ingest. main.rs 7032 -> 6730 lines. Guards came along untouched; the fetch/browser policy code is byte-identical to what ran before. Root re-export trimmed to cmd_browse/cmd_ingest; tests/misc.rs imports browser_policy/browser_fetch and tests/jobs.rs imports source_identity explicitly. One import fix (collapse_feed_items needed pub(crate) in main.rs). Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh full suite pass. G19 complete: tests split (step 1) + router, render, jobs, media, auth, ingest seams (steps 2-7); main.rs went 16833 -> 6730 lines.

G20: ui.js module split (2026-12-30). The 180-line minified-ish ui.js (35 lines over 200 chars, longest 805) is now nine readable modules in `crates/rainbow-ui/src/js/` (00-util, 10-theme, 20-save, 30-listen, 35-sheet, 40-feed, 50-actions, 60-listeners, 70-init). A new `crates/rainbow-ui/build.rs` concatenates them in name order inside one IIFE wrapper into OUT_DIR/ui.js, and lib.rs includes that, so the served asset is still a single /assets/ui.js under the same CSP and the same URL. Function declarations hoist across the whole IIFE, so module order only constrains top-level statements (theme init in 10-theme runs early, boot calls in 70-init run last); the readerHtml restructure (others/why as locals) keeps every asserted substring on one line. Verified: every part and the concatenation pass node --check; no line over 200 chars; fmt/clippy/test green (214 unit + 51 e2e); validate_build ok; check_packet.sh pass; browser reading-flow check re-run green (20->40 cards on scroll, seen=20, position restore visible). Next: G21 (remove stale #[allow(unused_imports)]).

G21: stale import allows removed (2026-12-30). All eight `#[allow(unused_imports)]` in main.rs deleted. `cargo fix --bin rainbow` trimmed the root import lists (rainbow_core lost MONTHS/cdata/decode*/parse_date/split_blocks/tag_inner/truncate*; rainbow_fetch lost the nine redirect/conditional helpers; rainbow_extract lost four; rainbow_intel lost three; rainbow_store lost four; rainbow_llm lost call_with_retries). The seven test files that relied on `use super::*` to see those names now import them explicitly (SCHEMA everywhere, fetch helpers in misc/router, parse helpers in ingest, intel scorers in misc, call_with_retries in misc, days_from_civil in render, cleanup_stored_text/strip_tags in jobs). `grep -rn allow(unused_imports) crates/` returns zero. Gates: fmt OK, clippy -D warnings clean, 214 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G22 (backup hygiene).

G22: backup hygiene (2026-12-30). New `rainbow maintain backups-audit` subcommand. `stray_db_copies(dir, now)` finds database copies the retention scheme does not manage: `*.sqlite3*` siblings of the live DB except `rainbow.sqlite3`, `backup.sqlite3` and WAL/SHM/journal companions, plus non-timestamped files inside `backups/` (manual names; the retention format is `rainbow-YYYYMMDD-HHMMSS.sqlite3`, checked by `retention_backup_name`). Ages reuse G18's `backup_age_days` (pure over mtime). `consolidate_strays` moves root-level copies older than `--prune-older-than <days>` into `backups/` via rename; asset sidecars follow the `backup_assets_dir` convention (`with_extension("assets")`) and travel with their DB; a name collision leaves the copy in place and is reported; nothing is ever deleted, and copies already inside backups/ are never moved. Dry run is the default (audit prints, prune requires the flag). The audit branch was extracted into `backups_audit_cmd` to keep `cmd_maintain` under the line limit. New `src/tests/backup.rs` with 4 tests (name format, scan exclusions, age purity, move+sidecar+collision). Live dry run on the owner home lists 6 real strays (~40 MiB: four .bak-*, .pre-migration, one manual atomfix backup) left in place for the owner. Gates: fmt OK, clippy -D warnings clean, 218 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G23 (orphaned derived rows).

G23: orphaned derived rows (2026-12-30). `orphaned_derived_keys` finds `cluster_judgments` whose URL pair no longer exists in stories and `listen_cache` rows whose story id is gone (unparseable keys are kept, never deleted on a guess); `sweep_orphaned_derived` deletes those plus expired `pairings` and returns the three counts. The sweep runs inside `auto_prune_if_due` under its own daily maintenance gate (`last_derived_sweep`), so it also runs when retention is disabled; the auto-prune branch was restructured to a positive condition (clippy's unnecessary-not lint). `maintain audit` prints the counts the sweep would delete ("orphaned derived rows (swept daily): ..."). Live audit on the owner home: judgments=0 listen_cache=0 expired_pairings=0 (clean). New test `g23_sweep_removes_orphaned_derived_rows_and_keeps_live_ones` in tests/misc.rs covers counts before/after a prune, live rows kept, and second-sweep no-op. Gates: fmt OK, clippy -D warnings clean, 219 unit + 51 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. G queue progress: G19-G23 done; next is whatever follows G23 in the queue (check overnight-tasks.md).

G24: source health UX (2026-12-30). `/sources` rows now show the last error reason (record_source_health already stored `error: {reason}` in last_status; sources_html now strips the prefix and shows the reason with the full text in the title attribute), the consecutive failure count ("N in a row"), the next retry time ("retry in Xm/Xh") and a "quiet 7d" marker for enabled feeds whose newest story (MAX(stories.created) per source name) is over a week old. Sources in backoff get a "Retry now" button wired to POST `/api/sources/retry`, which clears next_retry and fail_count through `reset_source_backoff` (404 on unknown id); JS `retrySource` added to 50-actions.js and the click delegation in 60-listeners.js. Page helpers split into `quiet_source_names` and `source_health_detail` to keep sources_html under the line limit. Tests: g24 page markup + backoff reset in tests/misc.rs, http_sources_retry_api_clears_backoff in tests/http.rs, and headless screenshots of a temp home with broken/quiet/healthy feeds (broken row shows reason + fails + retry-in + Retry now; quiet row shows "quiet 7d" without Retry). Gates: fmt OK, clippy -D warnings clean, 221 unit + 52 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G25 (feed autodiscovery).

G25: feed autodiscovery (2026-12-30). POST `/api/sources/discover` takes a site URL, fetches it through the shared guarded fetch (`check_url` SSRF rules, 1 MB cap, 10 s timeout) and parses `<link rel="alternate">` feed declarations with three new pure helpers in main.rs: `tag_attr` (attribute value out of a tag), `resolve_against` (href against the page URL: absolute, protocol-relative, root-relative, bare path), `discover_feeds` (rel=alternate + feed type filter, type lowercased). `discover_source_feeds` wires fetch + parse and never subscribes. The Add form on `/sources` gains a "Find feeds" button; suggestions render into `#discover-out` and `use-discovered` fills the URL (and name if empty) without subscribing; the JS has a catch so a dead server toasts instead of throwing. Tests: g25 parser + resolution fixtures (tests/misc.rs), http_sources_discover_keeps_the_ssrf_guard (localhost/127.0.0.1/10.0.0.5 refused 400) and http_sources_discover_live_probe_skips_offline (200 + feeds against example.com when online) in tests/http.rs; headless screenshot of the Add form shows the button. Gates: fmt OK, clippy -D warnings clean, 223 unit + 54 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass, node --check on both changed JS parts and the concatenated bundle. Next: G26 (first-run welcome topic packs).

G26: first-run welcome (2026-12-30). `/feed` page 1 shows a welcome panel when the store has no real sources (serve seeds only the synthetic Fixture Wire source on a fresh home, so the gate is `COUNT(*) FROM sources WHERE name <> 'Fixture Wire (synthetic)' == 0`, not literally zero). Panel: `WELCOME_PACKS` (news=world,us; tech=ai-tech; science=science,astronomy,math; culture=culture,community; health=health) rendered by `welcome_panel_html()` with per-pack feed counts and checkboxes; one form submit POSTs `/api/sources/pack` to `add_source_packs` (unknown pack 400; duplicates ignored through INSERT OR IGNORE in `add_source_row`; starter OPML validated by the same guards as import). JS `addPacks` toasts the added count and reloads; panel disappears once a real source exists. `.welcome` CSS stacks the labels. CLI starter install untouched. Tests: g26 panel + idempotence (tests/misc.rs), http_first_run_welcome_pack_add_and_disappear on a no-init home (tests/http.rs); headless screenshots verified the stacked layout. Gates: fmt OK, clippy -D warnings clean (fixed map_unwrap_or and doc_markdown), 224 unit + 55 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass, node --check on changed JS. Next: G27 (parser/date fuzz loops).

G27: parser and date fuzz loops (2026-12-30). New crates/rainbow-cli/src/tests/fuzz.rs (module tests_fuzz): fixed-seed splitmix64 Rng, 400 random strings from a markup+invalid-UTF-8 byte pool through url_decode (bounded 3x input), strip_tags (never grows), parse_date, and every third through rainbow_extract::parse_feed (item cap 100 asserted); nine hostile fixtures (truncated XML, nested CDATA, 20 KB attribute, bad entities, invalid UTF-8 bytes) through all four. The loop drove a real fix in rainbow-core parse_date: 18-digit years parsed from external feeds overflowed days_from_civil (debug builds panic on overflow, release wraps); both the ISO and RFC 822 branches now return None when year/day/month are outside 1..=9999 / 1..=31 / 1..=12, and the fuzz asserts the six malformed dates are None while real dates ("2026-12-30T10:30:00Z", RFC 822, "Dec 2, 2026") still parse. Runtime 0.01s. Gates: fmt OK, clippy -D warnings clean (fixed hex grouping + cast_possible_truncation), 225 unit + 55 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G28 (scheduler vs manual ingest concurrency test).

G28: concurrent ingest (2026-12-30). insert_story's read-snapshot-upsert sequence was not serialized across processes: two ingests (scheduler vs manual) that both read the same stale revision would snapshot it twice and bump the revision twice. Fixed in rainbow-store: insert_story now wraps insert_story_body in BEGIN IMMEDIATE/COMMIT (ROLLBACK on error) when the connection is in autocommit; nested callers keep the plain path. New test g28_concurrent_ingest_same_feed_stored_once_no_duplicate_revisions (tests/ingest.rs): two threads, own WAL connections, shared temp home, 16 rounds of a 3-item feed with changing bodies; asserts exactly one story row per URL, zero duplicate (story_id, revision) snapshots, no locked errors, and revision == 1 + snapshot count per story. Temp-home end-to-end (init + ingest + serve + /feed 200) confirms the normal path. Gates: fmt OK, clippy -D warnings clean, 226 unit + 55 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G29 (prompt-version decision check).

G29: prompt-version decision check (2026-12-30). New test g29_every_prompt_version_has_a_decision_entry (tests/misc.rs) scans crates/rainbow-llm/src/lib.rs for every `task@N` token (so a new prompt or a bump fails the build without editing the test) and asserts each appears in docs/decisions.md or docs/synthesis.md; the six known tasks (ask, research, figures, summary, comparison, cluster) are also resolved through prompt_for and checked. docs/decisions.md gains the registry entry (the five first versions plus cluster@1 evaluated in docs/eval-clustering-2026-12-30.md); AGENTS.md gains the rule line. Gates: fmt OK, clippy -D warnings clean (dropped a redundant continue), 227 unit + 55 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G30 (mark as read without opening, per-card Read/Hide + keyboard x).

G30: hide without opening (2026-12-30). Per-card "Read" control (data-action="hide", title "Mark as read without opening") plus keyboard x on the selected card; JS hideStory POSTs /api/read for the current revision, removes the card and toasts. Reads rows exclude the story from fresh heads (unseen_stories filters is_read), same as opening. Shortcut help updated. Tests: http_hide_marks_read_without_opening_and_leaves_fresh_head (e2e; exact id="story-N" assertions after fixing an ambiguous /story/1 substring that also matched /story/10), render study test's stale !contains(">Read<") guard replaced with a hide-presence assert, reading_flow_check.py hide step (click -> card leaves -> reads row -> fresh head gone) green against the release binary (rebuilt; service not restarted). Gates: fmt OK, clippy -D warnings clean, 227 unit + 56 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass, node --check on changed JS and both bundles. Next: G31 (skip link, landmarks, safe areas).

G31: skip link, landmarks and safe areas (2026-12-30). page() now emits a "Skip to feed" link (class='skip', single-quoted attributes because the layout literal is r#""# and href="#main" would close it) as the first tab stop, targeting <main id="main" tabindex="-1">. CSS: .skip shows on focus; #sheet .bar pads by safe-area-inset-top; #sheet height 100dvh with bottom inset padding; #listen-panel bottom/padding lift over the inset and max-height 45dvh (vh fallback first). reading_flow_check.py gains a keyboard-only step (focus skip link, dispatch Enter, assert hash #main and focus on main) placed last because fragment navigation pushes history entries; green against the rebuilt release binary. New test g31_page_has_skip_link_and_labelled_landmarks. docs/ui.md section 13 rewritten with x key, skip link and safe-area notes. Gates: fmt OK, clippy -D warnings clean, 228 unit + 56 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: G32 (docs truth after the Atom fix).

G32: docs truth after the Atom fix (2026-12-30). Standing statement, now in
both the README and here: a story's identity is the feed-declared link (Atom
<link href>, RSS <link>, JSON Feed url); content links are never a story URL.
The Chalkbeat case (one banner link keyed every article under two Google
URLs; one story reached revision 1,376; 8 MB of duplicated bodies) is the
recorded reason in docs/decisions.md and the rainbow-extract atom_entry_link
tests. README gained the statement after the pipeline diagram. No code
change; docs only. Full gates unchanged from G31 (this packet is docs-only;
suite + check_packet still run green).

H1: feed-ingest anomalies surfaced (2026-12-30). sources gains a note column (SCHEMA CREATE + idempotent ALTER; text columns now ALTER with DEFAULT '' since DEFAULT 0 on TEXT stores '0'). ingest's Fresh branch records the collapse_feed_items anomaly per source ("N share a link, M without one") through record_feed_note and clears it on the next clean fetch. /sources appends the note to the row's health detail; rainbow health prints "source note <name>: ...". Test h1_feed_anomaly_is_recorded_per_source_shown_and_cleared (repeated-link + unkeyed feed through collapse_feed_items, record/show/clear). Temp-home verification: old-schema DB (release init) migrates to the note column, health prints the note line, /sources shows it. Gates: fmt OK, clippy -D warnings clean, 229 unit + 56 e2e 0 fail, validate_build ok (46 packets), check_packet.sh pass. Next: H2 (transitive closure for model SAME clusters, eval + decision first).

H2: guarded transitive closure for model SAME clusters (2026-12-30).
model_same_set now closes cached SAME verdicts transitively: union-find
over the SAME-pair graph, each component joined into all internal pairs,
but only when no internal pair carries an explicit DIFFERENT verdict and
the component has at most 8 members (CLOSURE_MAX_COMPONENT). Ineligible
components keep direct verdicts only, degrading to today's behaviour.
Evaluated on the live snapshot first (docs/eval-cluster-closure-
2026-12-30.md): 42 SAME + 58 DIFFERENT verdicts, 8 components; naive
closure would merge 19 explicitly-rejected pairs (comp0 has 18 internal
DIFFERENT, comp1 has 1), so the guard is required. With the guard: +1
merge on live data (comp2, 4-token title overlap), zero contradictions;
all 35 closure-new pairs share >=1 title token. Decision entry added to
docs/decisions.md. Consumers (dedupe_versions, related_versions/
comparison_cluster, story-page related list, comparison eligibility) get
the closure through the one set. Tests: h2_model_same_set_closes_
transitive_chains (set + related list + dedupe), h2_closure_respects_
explicit_different_verdicts (blocked merge, dedupe keeps far member),
h2_closure_skips_components_over_the_cap (9-chain falls back, 8-chain
closes). First implementation had a stale-root bug (members collected
during the union pass); fixed two-pass. Gates: fmt OK, clippy
-D warnings clean (fixed explicit_iter_loop), 232 unit + 56 e2e 0 fail,
validate_build ok (46 packets), check_packet.sh pass. Next open: H6 (URL canonicalization proposal; H3-H5, H7, H8 already done).

H6: URL canonicalization proposal (2026-12-30). Evaluated live first:
48 of 2,193 stories carry tracking params (utm_*, fbclid, ...), but
canonical regrouping finds zero near-duplicate groups today, so no
collision has happened yet. Proposal docs/proposals-url-canonicalization-
2026-12-30.md: pure canonical_compare_key (lowercase scheme/host, strip
fragment + trailing slash, drop fixed tracking-param list, keep content
params) applied to dedupe comparison only (collapse_feed_items keys,
dedupe_versions lookups, model_same_set judgment-key load); stored URLs
and insert_story identity never change; merging variant rows stays an
owner decision. Risks and tests recorded. Decision entry added
(accepted as proposal); implementation filed as H9 in
overnight-tasks.md. Docs-only packet; suite + check_packet green.
Next: H9 (implement the adopted canonicalization).

H9: URL canonicalization implemented, comparison-only (2026-12-30).
rainbow-core gains pure canonical_compare_key (lowercase scheme/host,
drop fragment + trailing slash, drop fixed tracking-param list, keep
content params verbatim; non-http(s) passes through; idempotent).
Consumers: collapse_feed_items keys; dedupe_versions canonical kept-URL
index plus a pre-pass keeping the clean twin when a variant out-ranks
it (id DESC tie-break) — temp-home e2e caught the wrong-twin case and
the fix makes the canonical URL lead; model_same_set canonicalizes
judgment keys at load (writes keep exact URLs, no migration);
related_versions_same and comparison_eligible_ids lookups canonical.
insert_story identity and stored URLs untouched (diff scan). Tests:
core table, collapse variants, judgment-under-variant (load/related/
dedupe/canonical-preference), e2e clean-leads-variant-hidden. Gates:
fmt OK, clippy -D warnings clean, 234 unit + 5 core + 56 e2e 0 fail,
validate_build ok (46 packets), check_packet.sh pass. Next: README
polish task (docs/build/improvements.md ## Open) or Phase R review
pass.

F2: model-written timeline, summary@2 (2026-12-30). Evaluated on 10 live
stories (docs/eval-timeline-2026-12-30.md): extractive timeline fires
10/10 including essays/roundups; the model timeline appears on true event
sequences (better output), suppresses on opinion/roundup/book-list/
single-announcement via NONE; 25/25 entries ground with typographic
folding (all strict flags were apostrophe variants). Decision entry
records the deviation: NONE suppresses with no extractive fallback;
extractive fallback only for model unreachable/INSUFFICIENT/unparseable.
Code: summary@2 prompt (evaluated wording, G29 token covered by the
decision entry); fold_typographic + timeline_entry_grounded (digit-run
equality for years/numbers, month-prefix word check, folded case-
insensitive proper nouns, nothing-checkable rejected); parse_summary_reply
(ungrounded entries dropped, cap 5); story_summaries.timeline column
(SCHEMA + idempotent ALTER, verified on temp home by drop-and-migrate);
write_summary/summary_for carry it pinned to revision; gist_html renders
<h3>Timeline above the prose; story_timeline(conn, s) suppresses the
extractive timeline whenever a model summary exists (entries in the gist
panel or NONE); router API/page updated; jobs.rs summary branch passes
the timeline. Never called on the read path. Tests: f2_timeline_entry_
grounding, f2_parse_summary_reply, f2_model_timeline_renders_and_
suppresses_extractive (incl. corrected-revision fallback), e2e
http_model_timeline_renders_in_gist_and_none_suppresses. Gates: fmt OK,
clippy -D warnings clean, 237 unit + 57 e2e + 5 + 6 0 fail, validate_build
ok (46 packets), check_packet.sh pass. Live service not restarted; it
picks this up on the next deploy. Next open: F3 (rethink "Passages it
rests on") or the improvements.md follow-ups (jobs.last_error diagnosis,
client-side ask/research cancellation).

F3: quiet grounding line replaces the aggregate "Passages it rests on"
list (2026-12-30). Owner said the aggregate citations list confused
readers and they often just open the original. Prototyped options A
(prominent direct quotes), B (quiet line + small disclosure), C (hybrid
quoted spans) on live stories 906/680/1925/405 and one comparison with
light+dark screenshots (/tmp/opencode/f3_proto.py). A rejected: redundant
on the story page (the quoted article is right below the panel) and mined
excerpts can carry URL fragments (906). C rejected: quoted-span detection
false-positived. B chosen: "Checked against the original text." /
"Checked against the sources' stored text." with an inline "show
passages" disclosure holding the same escaped excerpts; citations stay
stored for audit; no prompt change. Code: gist_html + comparison_html
quiet line + cites-quiet details; CSS .checked-line/.cites-quiet; no
citations render no line; corrupt rows degrade quietly. Tests:
f3_quiet_grounding_line_replaces_aggregate_passages_list + temp-home e2e
(fixture served on :8199, quiet line + disclosure present, aggregate gone).
Gates: fmt OK, clippy clean, 238 unit + 57 e2e + 5 + 6 0 fail,
validate_build ok (46 packets), check_packet pass. Live service not
restarted; picks this up on the next deploy. Next open: F4 (story brief
structure proposal) or the improvements.md follow-ups.

F4: story-brief structure proposal written (2026-12-30), proposal-only.
docs/proposals-story-brief-2026-12-30.md: the story page as our own brief
("The short version" 3 validated points + "What happened" cleaned summary
as the primary read, publisher prose in a "full original, cleaned"
disclosure, conditional grounded sections Key numbers/Quotes/Timeline/Why
it matters/How coverage differs/Other sources/Earlier coverage, meta
panels feedback/why/ask/go-deeper tucked into one Reader-tools details,
reading time + updated-since chip as free deterministic ideas, per-section
grounding table, F4a-F4f mechanical split). Not implemented until the
owner reviews it. Gates green (238 unit + 57 e2e, validate_build,
check_packet). Next: F5 (earlier coverage / background, deterministic).

F5: earlier coverage / background from the stored feed (2026-12-30).
background_for(): older, same topic, different source, significance > 0,
not same_event and not in the model SAME cluster, ranked by title
content-keyword overlap (content_keywords vs candidate title+summary) then
significance, cap 3; background_html() renders "Background from your feed"
at >= 2 entries (one link is a footnote). Placed after Other sources on
the page; the sheet payload and /api/story carry background_html so the
sheet mirrors. Deterministic: no model call, no ranking change, every
entry links to a stored story. Tests: f5_background_ranking_and_exclusions
(six exclusion classes + ranking), f5_background_section_renders_only_with_
two_or_more, e2e http_story_page_and_api_carry_background_from_feed, plus
a temp-home check on the release binary. Gates: fmt OK, clippy clean,
240 unit + 58 e2e + rest 0 fail, validate_build ok, check_packet pass.
Live service not restarted. Next: F6 (verbatim direct-quote extraction).

F6: verbatim direct-quote extraction (2026-12-30). extract_quotes() finds
up to 3 quoted spans already verbatim in the stored text: straight or
curly quotes, 40-220 chars inclusive, skipping URL/HTML residue and
mostly-non-letter spans, duplicates, and spans the gist already contains;
every quote keeps exact byte offsets (validate_evidence re-checks them).
quotes_for() extracts once per request; quotes_html_for() renders the
compact "Quotes" block with source attribution after the comparison
panel; the page template, /api/story (quotes_html + quotes with offsets)
and the sheet all carry it. Nothing invented. Tests: f6_extract_quotes_
boundaries_and_residue, f6_extract_quotes_curly_dedupe_exclude_and_cap,
f6_quotes_html_escapes_and_renders_only_with_quotes, e2e
http_story_quotes_render_verbatim_with_offsets, temp-home check on the
release binary (block on page, offsets in API). Gates: fmt OK, clippy
clean, 243 unit + 59 e2e + rest 0 fail, validate_build ok, check_packet
pass. Live service not restarted. Next: F8 (footer declutter) per the
queue, or F4-follow-ups once the proposal is reviewed.

F8: story-page footer decluttered (2026-12-30). Feedback row, "Why this
story?", Ask and Go deeper moved into one collapsed "Reader tools"
details at the end of the page and the sheet, so the top reads as our
brief (gist/quotes/timeline -> prose -> other sources/background ->
actions -> tools). The disclosure is native details/summary: keyboard
accessible, works without JS. E2E http_story_order_and_reader_tools_tuck
asserts the order (gist < prose < other sources < actions < tools) and
that feedback survives the tuck; the sheet tail was restructured so
others precedes reader-actions and the tools details close unconditionally
(node harness verified balanced tags for empty d.why). Screenshots:
docs/shots/story-tools/{light,dark}-{desktop,mobile-390}.png from temp
homes with the release binary. Gates: fmt OK, clippy clean, 244 unit +
60 e2e + rest 0 fail, validate_build ok, check_packet pass. Live service
not restarted. Next: F9 (structured brief eval, after F4 review) or the
improvements.md follow-ups (jobs.last_error, client-side cancellation).

F10: comparison evidence pinning (2026-12-30). A stored comparison renders
only while every cited member still verifies: cited story present, its
revision equal to the citation's, and the excerpt re-verifiable at exact
offsets against display_body. Stale comparisons are hidden on the read
path (comparison_for filters through comparison_stale) and a scheduler
sweep (sweep_stale_comparisons, once per tick before the comparison queue
pass, with cmp_dropped telemetry) drops the rows so they re-qualify for
regeneration. Decision entry records the hide/re-queue choice over
snapshotting. Two existing tests needed honest updates: the s03 pin test
now asserts the old row stays pinned as data but is hidden once the main
story revises (its own citation no longer verifies), and the f3 test seeds
a body + valid offsets for its comparison citation. Unit test
f10_comparison_hides_when_cited_member_revises covers fresh / revision
bump / same-revision overwrite / sweep. Temp-home e2e: panel renders, then
hides after a cited member's revision bump. Gates: fmt OK, clippy clean,
245 unit + 60 e2e + rest 0 fail, validate_build ok, check_packet pass.
Live service not restarted. Next: F11 (abbreviation-safe sentence
splitting) or F12 (regression + screenshot pack).

F11: abbreviation-safe sentence splitting (2026-12-30). split_sentences
consults a new abbreviation_period(): a period does not end a sentence
when the preceding word is an initial (single letter, "J.", "U.S."), a
month/title/abbreviation (jan..dec, mr/mrs/ms/dr/etc), or a digit
follows the space after it ("No. 5", "Jan. 24"). Decimals and URLs were
already safe. sentence_grounded untouched; the summary-guard tests pass
unchanged as the re-check. Unit cases cover Jan. 24 / Dec. 9, U.S.
officials, $1.2 million, Dr. Smith, e.g., No. 5 and the dangling "(Jan."
regression from comparison 812. Gates: fmt OK, clippy clean, 246 unit +
60 e2e + rest 0 fail, validate_build ok, check_packet pass. Live service
not restarted. Next: F12 (story-page regression + screenshot pack) or
F13 (idea backlog exploration).

F12: story-page regression + screenshot pack (2026-12-31). New e2e
http_story_page_regression_pack (fixture helper f12_seed_fixture) asserts
the full brief order on the real server: gist < comparison < quotes <
timeline < prose < other sources < background < actions < tools, with the
quote rendering verbatim and the timeline entries present, plus a
description-only story carrying no "publisher description only" notice.
Corrected-story contract already covered by
http_corrected_story_shows_notice_and_preserved_prior_version. New
scripts/story_shots.sh reproduces the shot pack from a seeded temp home
with the release binary: docs/shots/story-page/{light,dark}-{desktop,
full, mobile-390}.png; README docs/img/story-{light,dark}.png refreshed
(the old ones predated F5/F6/F8). docs/ui.md section 6 rewritten to the
shipped reading order and section 8 states the correction contract
(badge + preserved-versions disclosure, no explanation card, stale gist/
comparison hidden). README story-page bullet rewritten. Screenshots
visually checked light/dark desktop + full + mobile. Gates: fmt OK,
clippy clean, 245 unit + 61 e2e + rest 0 fail, validate_build ok,
check_packet pass. Live service not restarted. Next: F13 (story-page idea
backlog) or the improvements.md follow-ups.

F13: story-page idea backlog (2026-12-31). Explored nine ideas against the
shipped page and stored data; wrote
docs/story-page-backlog-2026-12-31.md with value/risk/grounding/eval for
each. Rejected: TL;DR above title (deck covers it), tone labels (no eval,
pretends certainty), entity chips (no NER), key-numbers strip (duplicates
figures panel), original link demoted (trust), "what we still don't know"
(deferred, no grounded signal). Promoted to packets F14 (what changed since
you last read: deterministic sentence diff over reads+story_revisions),
F15 (read next from the frozen feed_visit, never recomposes), F16 (reading
time byline estimate, word floor). Gates: fmt OK, clippy clean, 245 unit +
61 e2e, validate_build ok, check_packet pass. Live service not restarted.
Next: F14.

F14: "What changed since you last read" (2026-12-31). When reads holds an
older revision than the story and story_revisions has the prior body, the
story page shows a compact "What changed" section above the prose: a
deterministic sentence-level diff, every line verbatim stored text, at
most three added + three removed plus a "+N more" note; hidden when the
reader is absent, read the current revision, or the snapshot is gone. No
model. Fresh self-review caught unescaped external text in the section
(lines are escaped now, with a unit assertion). e2e
http_story_what_changed_section drives the real server; temp-home
screenshot verified light (hint line, preserved-versions disclosure,
accent added line). docs/ui.md section 6 gained the section. Gates: fmt
OK, clippy clean, 246 unit + 62 e2e + rest 0 fail, validate_build ok,
check_packet pass. Live service not restarted. Next: F15 (read next).

F15: "Read next" from the frozen visit (2026-12-31). read_next() walks the
active feed_visit past the current story to the next story not read at its
current revision; navigation only, the visit is never recomposed (the e2e
asserts the frozen ids are untouched after opening stories). One labelled
"Read next:" link after the actions, escaped title, hidden outside the
visit or when nothing unread follows. Unit + e2e green; docs/ui.md section 6
updated. Gates: fmt OK, clippy clean, 247 unit + 63 e2e + rest 0 fail,
validate_build ok, check_packet pass. Live service not restarted. Next:
F16 (reading time in the byline).

F16: reading time in the byline (2026-12-31). reading_time() gives ~200
wpm whole-minute estimates from the displayed body, hidden under ~40 words;
deterministic, no model. Byline carries one span after the timestamp.
Unit + e2e green; docs/ui.md section 6 updated. With F14-F16 the F queue's
story-page product work is closed; remaining open: F9 (structured brief
eval, waits on the F4 owner review), E03 (TTS, deferred on owner decision),
R03 (phone hardware, blocked) and the improvements.md follow-ups. Gates:
fmt OK, clippy clean, 248 unit + 64 e2e + rest 0 fail, validate_build ok,
check_packet pass. Live service not restarted. Next: improvements.md
follow-ups (jobs.last_error diagnosis, client-side cancellation) or a
whole-system review pass.

Client-side ask/research cancellation (2026-12-31, improvements.md
follow-up). rbAbortAsk/rbAbortRes helpers in 00-util.js; sheet and page
ask/research each own one AbortController, a new question or research run
aborts the previous, closeSheet aborts both, AbortError no longer shows a
false "Could not ask" error. Server unchanged (bounded work stays). Test
ui_ask_and_research_are_cancellable_client_side asserts the wiring against
the shipped rainbow_ui::JS bundle; item removed from improvements.md Open.
Gates: fmt OK, clippy clean, 249 unit + 64 e2e + rest 0 fail, validate_build
ok, check_packet pass. Live service not restarted. Next: jobs.last_error
diagnosis or a whole-system review pass.

jobs.last_error diagnosis (2026-12-31, improvements.md follow-up). jobs gains
a `last_error` column (SCHEMA + idempotent migration in both migrate
branches); every fail_job call site passes an honest reason, written on both
re-queue and final failure; `rainbow health` prints per-kind 24h failure
counts with the newest reason. Test covers requeue-with-reason, exhaustion
and the migration; three existing call sites updated. Read-only live check:
the 27 model-backed failures of 2026-12-30 all exhausted attempts and the
recent ones fail in ~4s per attempt, so the cause looks like model eviction
returning an immediate error, not the 120s curl max-time being too short;
the column will name the cause on the next failure. Item removed from
improvements.md Open. Gates: fmt OK, clippy clean, 250 unit + 64 e2e + rest
0 fail, validate_build ok, check_packet pass. Live service not restarted.
Next: whole-system review pass or the remaining improvements.md items
(sentence-level grounding, image alt text, sheet gestures, feed pagination).

R1 whole-system review (2026-12-31). docs/reviews/system-review-2026-12-31.md:
stage verdicts from a read-only live trace plus health/doctor/perf_check.
Two fails: (1) ingest churn — HN duplicate submissions of one URL flip
title/body (story 1741: 25 revisions, 459-char article text vs "Comments"),
131 stories carry body "Comments" (HN description stripped to the link
label), Lemmy stores raw "submitted by ... N points | M comments" whose vote
counts change every fetch (45 stories revision > 5, still churning);
readable_body cleans at render only. (2) G13's non-blocking accept sleeps
25 ms between idle polls, so idle-period requests wait up to 25 ms:
perf_check /feed median 21 ms vs the 10 ms budget (T37 measured 1.2 ms
before G13; the "latency unchanged" comment is wrong). Also noted: 27
model-backed job failures/24h with fast-fail eviction pattern (last_error
now records reasons, live rows predate it), summary budget exhausted 500/500
by design. Follow-ups F17 (ingest hygiene) and F18 (accept-loop latency)
created in improvements.md Open; R1 marked done. Gates for this session so
far: fmt OK, clippy clean, 250 unit + 64 e2e 0 fail, validate_build ok,
check_packet pass. Live service not restarted. Next: F18 (quick, measured),
then F17 (ingest hygiene with tests).

F18 feed latency (2026-12-31, R1 follow-ups). Two measured fixes: (1) the
G13 accept loop's 25 ms idle poll became 1 ms — requests arriving while the
listener slept used to wait up to 25 ms (story page 20.9 ms -> 3.3 ms); the
"latency unchanged" comment is gone. (2) ensure_visit now gates the full
unseen ranking scan behind a conservative fingerprint of every ordering
input (feed_visit.fingerprint column, migration included): with
head_refresh_secs=0 every clean visit used to rescan (feed 13.6 ms on the
512 fixture, ~40 ms at live scale); the steady state is now O(1) (feed
2.3 ms, within the 10 ms budget). S06 semantics unchanged — any candidate
change falls through to the scan, force always recomposes, fingerprint is
computed before the scan so a mid-scan change can only cost one extra scan;
known blind spot documented (title-only change with identical body). Unit:
fingerprint sensitivity across all eight input classes + gate behaviour;
S06/visit e2e green. Item removed from improvements.md Open. Gates: fmt OK,
clippy clean, 252 unit + 64 e2e + rest 0 fail, validate_build ok,
check_packet pass. Live service not restarted (release binary rebuilt).
Next: F17 ingest hygiene (the R1 weakest link).

F17 ingest hygiene (2026-12-31, R1 follow-up, the weakest link). Volatile
feed text no longer storms URL-keyed revisions. (a) Parse-time normalization
in rainbow-extract (`normalize_feed_text`, wired into both RSS and JSON feed
branches): the Reddit/Lemmy "submitted by ... N points | M comments" lead-in
drops with its changing counts plus the bare link, and a bare "Comments"
placeholder (HN/Lobsters link-only items) becomes empty, so volatile text
never reaches storage. `readable_body` now reuses the same shared functions
(`is_comments_placeholder`, `strip_submitted_by_lead_in`), so display is
unchanged and older rows keep rendering clean. (b) Revision regression guard
in `insert_story` (THIN_BODY_CHARS=160): a far-thinner incoming body (under
the line AND less than half the stored length) is feed degradation, not a
correction — stored substance + its summary win, no revision/snapshot,
corrected flag untouched (story 1741's 459-char-vs-"Comments" flip can't
storm). Real corrections (>= half the old length, or either side under the
line) still revise. (c) FTS indexes the kept text, not the rejected stub.
Evidence: 3 rainbow-extract unit tests (volatile feed -> byte-identical
bodies across counts; placeholder + look-alikes; feed items store clean
text), 2 misc tests (thin stub can't overwrite substance; real
corrections/thin-to-substance/mild-trim still revise), 1 on-disk e2e (three
fetches with different vote counts -> 1 revision, 0 snapshots). Binary e2e
temp home: seed 12 stories, /feed 200 in 15 ms, /story/1 200. Item removed
from improvements.md Open. Gates: fmt OK, clippy clean, 255 unit + 64 e2e +
rest 0 fail, validate_build ok, check_packet pass. Live churn stops after
the next deploy (release rebuilt, service NOT restarted). Registry queue is
empty (only E03 TTS deferred + R03 phone remain, both owner-gated); next
work is owner decisions (T06 LAN auth, significance broadening, Secure
cookie, EarthSky split) or new self-found improvements.

Job retry backoff (2026-12-31, ops follow-up to the R1 eviction pattern).
A failing job re-queued immediately, so a transient fault (model eviction
answering in ~4 s) burned all 3 attempts within seconds and then sat failed
for the day (dedupe blocks re-enqueue). Now fail_job writes jobs.retry_after
(60 s, doubling per attempt, cap 10 min) and claim_job only re-claims a
queued job once that window passes, so a later attempt can land after the
model reloads. requeue_leases (graceful shutdown) resets retry_after=0 so
work resumes immediately on restart. Migration add_jobs_retry_after_column
(SCHEMA + both migrate branches, idempotent). Tests: backoff schedule + claim
gating over all 3 attempts, migration on an old jobs table, unknown-kind retry
test now advances the clock past each window. Gates: fmt OK, clippy clean,
338 workspace tests 0 fail, validate_build ok, check_packet pass. Temp-home
smoke: fresh schema has retry_after, doctor ok. Release rebuilt, live service
NOT restarted (backoff deploys with the next restart). Remaining worker
contract gaps (no lease renewal, no dedupe key/priority/dead state) stay open
in improvements.md. Registry queue still empty (E03 TTS + R03 phone are
owner-gated); next is owner decisions or new self-found improvements.

Deploy-readiness check (2026-12-31): copied the live 2282-story DB to a temp
home and ran the new release binary against it. SCHEMA_VERSION is still 6 =
live version, so migrate takes the no-bump branch (no backup, add-column
only): `retry_after` and `last_error` columns both appeared, all 2282 stories
intact, `pragma_integrity_check` ok. The original live DB was not touched.
This confirms the pending batch (last_error 309c398 + retry backoff 653802f,
plus F17/F18 already in the binary) migrates the live home safely on the next
`systemctl --user restart rainbow`.

Health observability (2026-12-31, small ops addition with the backoff):
`rainbow health` now reports `backing_off=N` alongside `queued=N` — queued
jobs whose retry_after window has not passed — so a queue spacing out recent
transient faults is distinguishable from one stuck or ready to run. E2E temp
home: one future-retry + one ready job -> `queued=2 backing_off=1`. Gates:
fmt OK, clippy clean, 338 tests 0 fail, validate_build ok, check_packet pass.

Sentence-citations data layer (2026-12-31): rollout tasks 1-4 of
docs/proposals-sentence-citations-2026-12-30.md are implemented. Both gist
and comparison tables carry a `sentence_citations` column (additive
migration, default `[]`); generate_summary/generate_comparison return the
bindings and the job worker stores them. Extractive bindings are exact
(sentence i = passage i); model bindings are conservative (verbatim quote
span, shared number run, or >=2 content terms, else empty). Read path and
rendering untouched, so old rows and the live UI are unaffected; task 5
(pressable rendering) still needs owner input on interaction taste.
Evidence: 3 new tests + extended s03 test, 341 workspace tests 0 fail,
fmt/clippy/validate_build/check_packet all pass; temp-home worker e2e stored
exact bindings; live DB copy migrated cleanly (2291 stories intact,
integrity ok, original not touched). Not done: rendering, CSS/JS, browser
check (task 5).

Sheet-gesture audit correction (2026-12-31): the improvements.md open item
claiming sheet gestures were absent was stale. Verified against the code:
swipe-down close, outside-tap close, left/right story swipes (35-sheet.js),
Escape close (60-listeners.js) and back-button close (popstate) all exist
and ship in the bundle. New test
`ui_sheet_getting_back_gestures_are_in_the_bundle` pins the wiring.
Flake note: `http_first_run_welcome_pack_add_and_disappear` timed out on
server start once under full-suite parallel load; passed on rerun and in
isolation. Gates: fmt OK, clippy clean, 342 tests 0 fail, validate_build ok,
check_packet pass.

Docs audit corrections (2026-12-31): verified and rewrote two stale open
items in improvements.md. Image alt text is fully resolved (decorative
empty alt, imported alt verbatim, aria-label on video, manual import path
carries publisher alt/caption; automatic import out of scope by design).
architecture.md: nightly bullet now matches the daily drill script (drill
every run, 14 newest kept); the repo-safety paragraph no longer claims a
non-existent secret scanner and states the real staged-diff practice.
No code changes. Gates: fmt OK, clippy clean, 342 tests 0 fail,
validate_build ok, check_packet pass.

Model budget work (2026-12-31): `rainbow health` now prints
`model budgets today: task=used/limit` (tasks with a configured limit or
any usage) alongside the existing exhaustion warning; e2e verified on a
temp home. The `model.{task}.daily_limit` parse was duplicated in four
places and is now one helper (`task_daily_limit` + `task_budget_used`),
unit-tested. Risk-5 diagnosis (live DB, read-only): one day ran 715
summary jobs for 661 stories, wrote 464 model + 193 extractive gists, and
spent the 500/day summary budget; extractive gists are terminal for their
revision because enqueue skips any story that has one. The upgrade-path
question (and the cap itself) is owner-decision item 6 in
docs/owner-decisions-2026-12-30.md — do not build it without an answer.
Gates: fmt OK, clippy clean, 343 tests 0 fail, validate_build ok,
check_packet pass. Release binary rebuilt (undeployed).

Per-kind job leases (2026-12-31): `claim_job` now sets lease_until
from the kind's worst-case handler duration in the same atomic claim
statement (research/summary/comparison/cluster 150 s, article 90 s,
ingest 900 s, else 60 s), replacing the flat 60 s lease that was
shorter than a legitimate model call (120 s curl + 10 s model lookup)
and caused mid-flight reclaim, duplicate budget spend and stale-commit
failures. architecture.md's "Workers renew the lease" line was drift
(no renewal code exists) and now matches the implementation;
decisions.md has the entry. Tests: new
`w05_lease_covers_the_kind_worst_case`; w05 reclaim/crash tests moved
to the 60 s default kind; c4 and the stale-result-write test re-based
to the 150 s summary lease. E2E temp home verified a summary job
completes in one attempt. Gates: fmt OK, clippy clean, 344 tests 0
fail, validate_build ok, check_packet pass. Release binary rebuilt
(undeployed). No service restart performed.

Endless-feed verification (2026-12-31): the improvements.md item
"feed uses Previous/Next while ui.md says one endless feed" was stale.
Infinite scroll is implemented and wired (`initInfiniteFeed`,
40-feed.js -> 70-init.js): sentinel + IntersectionObserver appends the
next sealed page with dedupe, bounded retry, seen-marking and position
restore; the links are the no-JS fallback. Verified the server renders
the `a.next` hook on a 25-story temp home and pinned pager class + JS
selector in the t31 test. Item closed. Gates: fmt OK, clippy clean,
344 tests 0 fail, validate_build ok, check_packet pass.

Gist-budget eval (2026-12-31): `docs/eval-gist-budget-2026-12-31.md`
answers owner-decision item 6 with live read-only data. The summary
budget exhaustion was expansion-driven (12-30 roster expansion: 1010
stories ingested, 715 summary jobs), not steady-state (~60-150 eligible
intake/day vs the 500 cap). Significance-ordered enqueue protected the
big stories: 95% of today's extractive gists were low-significance; the
one high story that landed extractive ran after exhaustion (1 s, no
model call). Eligible coverage is 99.5%; the 2 gaps are model-eviction
fast-fails that re-queue the next day. Eval recommendation: option A
(keep 500, skip the upgrade path) unless intake sustainably passes
~400/day. Owner decision remains open; no config or code changed.

Story-page perf (2026-12-31, self-found, not a registry packet): the
story page walked the whole store per request. Two read paths fixed.
`background_for` now takes the precomputed same-set (the router already
computed it) and finds candidates with a SQL-filtered query
(topic=?, significance>0, published older, different source, newest
500) backed by a new `idx_stories_topic(topic, published DESC)` index.
`related_versions_same` no longer loads every story: a persistent
title-token index (`story_tokens`, PK token+story_id) answers
"which stories share >= 3 title tokens", which is a proven superset of
the same-event rule; model-judged partners come from the judgment set
and resolve through a URL-only scan only when a judgment involves this
story. The exact rule still decides; result order and the take(10)
bound are unchanged. `title_tokens` moved to rainbow-core so the store
maintains the index with the identical tokenizer. The index is kept
current in `insert_story` (refresh on every upsert), backfilled on
migrate for pre-index stories (one transaction, not one fsync per
token - the per-token autocommit version stalled startup for minutes
on a busy disk, measured), and rides the S01 retention prune cascade.
`rainbow bench` gained story-page component timings so the breakdown
stays measurable. Results (10 ms budget): 5k fixture /story/1 20.7 ->
3.3 ms, /api/story/1 21.3 -> 4.8 ms; live-scale copy (2302 stories)
/story 14.3 -> 4.3 ms. In-process: related_versions 9.75 -> 0.07 ms.
Tests: new `background_scan_uses_the_topic_index`,
`f5_background_scan_is_capped_to_the_newest_candidates`,
`token_index_maintained_on_insert_and_revision`,
`w03_migrate_backfills_story_tokens_for_old_stories`,
`token_index_pruned_with_their_stories`; six raw-SQL-seeded tests now
backfill like migrate does. Migration verified on a read-only copy of
the live DB (server served real content on a temp home). Gates: fmt
OK, clippy clean, 349 tests 0 fail, validate_build ok. Release binary
rebuilt (undeployed); live service untouched.

Perf-script cleanup race (2026-12-31, self-found, shell-only): the
story-page perf work kept hitting "rm: cannot remove /tmp/rainbow-perf-
scale-*: Directory not empty". Cause: perf_scale_check.sh and
perf_check.sh killed the server and immediately rm -rf'd the temp home,
but the G13 graceful drain takes ~1 s and SQLite rewrites its WAL on the
way out, so the rm raced a still-shutting-down server. Both cleanups now
wait for the process to exit (poll kill -0, ~4 s cap, SIGKILL backstop)
before removing. perf_check.sh also pins the 10 ms budget on /story/1
and /api/story/1 (they were measured unflagged; the budget is the same
server-produced-feed budget ui.md §9 names). Verified: fresh runs leave
no temp dir, 5k medians /feed 5.9 /story 4.0 /api/story 3.5 ms, 500
medians all < 2.5 ms, no breach. Gates: fmt OK, clippy clean, 349 tests
0 fail, validate_build ok. Live service untouched.

Token-index boundary test (2026-12-31, self-found, test-only): the
same-event floor is ">= 3 shared title tokens" and the new candidate
query mirrors it with HAVING COUNT(*) >= 3. Nothing pinned the exact
boundary: s03 uses near-identical titles (~5 shared) and the near-miss
test covers 2-shared-does-not-match, but an under-inclusive index (>= 4)
would silently drop real 3-token matches with no failing test. Added
`token_index_finds_exactly_three_shared_tokens_but_not_two`: three
stories seeded + backfilled like migrate, asserting the exactly-3-shared
pair (Jaccard 3/5 = 0.6, different sources) is related and the 2-shared
pair stays separate. Fails if the floor drifts either way. Gates: fmt
OK, clippy clean, 350 tests 0 fail, validate_build ok.

Cluster-failure recovery (2026-12-31, self-found, ops): a cluster pair whose
job failed used to be abandoned for good once its stories slid out of the
top-250 ranking window (the scan that feeds `cluster_candidates` is bounded
to the top `scan` stories of the last 30 days). Live data showed the cost:
20 cluster jobs failed in one 12-30 outage window, ~17 self-healed at the day
boundary (stories still in the window, re-enqueued), but 3 pairs (stories
ranked 317-479, outside the window) were never re-offered and sat failed
until the 7-day job prune deleted them. Root cause: the same-day-failure skip
(`job_active_or_failed_today`) correctly stops per-tick churn, but after the
day boundary the only re-enqueue path is the ranked scan, and a story that
dropped below rank 250 is invisible to it.

Fix: `cluster_retry_pairs` gives earlier-day failures one more bounded look.
It offers pairs whose cluster job failed before today (so the pending set no
longer owns them) while both stories are still fresh (published within the
30-day window, still in the store), re-applying the scan's exact eligibility
rules (different sources, each title >= 3 meaningful tokens, shared >= 2, not
`same_event`, not already judged, no active/failed-today job). Ranked scan
picks keep priority: retries are appended after them and only fill slots the
scan left under `cap`, and the ranked picks win any overlap via a seen-set.
Bounded by `CLUSTER_RETRY_PAIR_CAP` (30) so one tick cannot blow up even with
a large failed backlog; the jobs table is already bounded (failed jobs pruned
after 7 days), so the retry pool is naturally capped too.

This is a job-queue recovery fix, NOT a ranking/prompt/threshold change: the
`same_event` floor, the loose-floor threshold, the model prompt, the daily
budget and the feed ranking are all unchanged. It only re-offers pairs that
were always meant to be judged but were lost to a transient fault, and each
still goes through the same model and the same conservative "merge only on
same" rule. No guard weakened.

Tests: `cluster_retry_reoffers_earlier_day_failures_outside_the_scan_window`
(scan=1 so the scan cannot pair them; asserts the retry re-offers the pair,
then that a same-day failure waits, a judged pair never re-enters, and a
deleted story is not re-offered),
`cluster_retry_pairs_rank_after_the_scan_picks` (scan pick leads, retry pair
follows), `cluster_retry_pool_is_bounded` (31 eligible failed pairs, pool
stops at the cap). Gates: fmt OK, clippy clean (-D warnings), 353 tests 0
fail, validate_build ok, check_packet full suite passed. Live service
untouched; release binary not rebuilt this pass (deploy remains owner-gated).

## Test-hygiene pass (2026-12-31, self-found, ops): panic-safe temp cleanup

Two leaks found by inspecting /tmp after a long run: 5,264 leftover artifacts
(544 MB) and two orphaned socat listeners reparented to the user init.

1. x01 socat leak (`crates/rainbow-cli/tests/http.rs`): the HTTPS-proxy test
   killed socat only at the end of the test, so any panic between spawn and
   kill orphaned a listening process (a dropped `Child` keeps running). Fixed
   with a `ChildGuard` RAII wrapper (kill+wait on Drop, same pattern as the
   `Server` guard) around the spawn; the manual kill/wait is gone. All three
   async spawns in the test suite are now guarded (two via `Server`, one via
   `ChildGuard`); the rest are synchronous `.status()` calls.

2. Temp-DB accumulation (`src/tests/`): four tests leaked their database on
   every single run, not just on panic. `tmp_db` paths are unique per run
   (pid+timestamp), so the `remove_file` at each test's start never removed
   the previous run's file, and `w03-tokens`, `l01w` and `e04b` had no
   trailing cleanup at all; `migrate` also leaves a `.pre-migration` backup
   nobody removed. Roughly 700 gate runs had accumulated w04 (2,085 files),
   w03-v1 (1,392), l01w (881) and e04b (879). Fixed with a `TempDb` RAII
   guard in `tests/common.rs` that removes the DB and its sidecars
   (`.pre-migration`, `-wal`, `-shm`, `-journal`) on drop, panic-safe; all
   nine leaking call sites migrated to it (w04 good/bad/empty, w03 test/v1/
   sentcite/tokens, l01w, e04b). A scripted scan of every `temp_dir().join`
   test confirmed the remaining pid-named-dir tests all clean up on the happy
   path; their rare leftovers (27 files) were panic/kill remnants, and a
   clean full run now leaves zero new artifacts (verified by diffing /tmp
   before and after the suite).

Housekeeping: killed the two orphaned socats by PID (never pkill -f), removed
the 544 MB backlog and 18 stale temp homes. Gates: fmt OK, clippy clean
(-D warnings), 353 tests 0 fail, validate_build ok (46 packets), check_packet
full suite passed. No production code changed; live service untouched; release
binary not rebuilt (deploy remains owner-gated).

## Schema-cleanup pass (2026-12-31, self-found): dead `stories.full_text` column removed

The Open-list item "Dead `stories.full_text` column" said clean removal
awaits a schema-cleanup pass. This is that pass (SCHEMA_VERSION 6 -> 7).

The column was inert: `Story` has no such field, nothing in the codebase
reads or writes it (full-text presence is reported through the
`article_texts` lookup, fetched text displays via `display_body`), yet
`add_story_columns` re-added it to every database on every open. Live DB
confirmed dead: 2,341 stories, `SUM(full_text)=0`, `MAX=0`.

Change: the column is out of the `add_story_columns` list, and a new
`drop_dead_story_columns` (same every-migrate pattern as the add_*_columns
helpers) drops it when present, on both migrate branches. Running it on the
steady-state branch too means a database whose column was re-added by an
older binary after a rollback converges back to the clean schema on the
next open. The version bump puts the drop under the standard pre-migration
backup. SQLite `DROP COLUMN` needs >= 3.35; rusqlite 0.32.1 bundles a much
newer version. Verified no index, view, trigger or `SELECT *` touches the
column, and no script references it.

Evidence: new test `migrate_drops_the_dead_full_text_column` (old DB with
the column -> migrated -> column gone, story data intact, idempotent,
`insert_story` write path works after the drop; fresh DB never grows the
column). End-to-end on real data: a `sqlite3 .backup` snapshot of the live
2,341-story DB (taken read-only while the service runs) migrated to v7 with
the column dropped, all stories intact, `.pre-migration` backup created, and
`/feed` + `/story/1` serving 200 from the migrated copy via the debug
binary. The live service and its DB were not touched; the migration applies
on the next owner-gated deploy. Gates: fmt OK, clippy clean (-D warnings),
354 tests 0 fail, validate_build ok (46 packets), check_packet full suite
passed. Release binary not rebuilt (deploy remains owner-gated).

## Live health + live-scale perf audit (2026-12-31, self-found, ops)

Read-only audit of the live feed and a 5,000-story perf run; no service
restart, no deploy, live DB untouched.

Health: all 63 real sources ok/not-modified (the lone `last_status='0'` is
the synthetic fixture); model `strata-qwen4` loaded; 0 queued/0 leased jobs;
28 failed jobs all same-day (21 cluster + 4 comparison + 3 summary), which
the day-rollover retry and (post-deploy) `cluster_retry_pairs` handle. The
21 cluster failures share one instant (a transient model eviction, the known
GPU-shared pattern); `last_error` is empty only because the live binary
predates last_error recording (deploy fixes that). `browser_log` is empty
(0 rows; the opt-in browser has not fired), so its unbounded-growth note is
theoretical. Schema dead-table audit after the v7 pass: every SCHEMA table
has live readers/writers (`browser_log` is a write-only audit log, kept on
purpose; `full_text` was the only dead column).

Perf at 5,000 stories (release binary, perf-equivalent to HEAD): /feed 5.4
ms, /feed?page=2 3.4 ms, /story/1 3.3 ms, /api/story/1 3.3 ms — all inside
the ui.md §9 10 ms budget. The 92 ms "first clean /feed composition" is the
one-time read-aware head build for a brand-new visit; steady-state pages are
sealed and fast, and the scale check keeps that figure informational.

Script improvement: `perf_scale_check.sh` printed medians but, unlike
`perf_check.sh`, never flagged a breach, so a regression at scale would pass
quietly. It now pins the same 10 ms read-path budget (override
`PERF_BUDGET_MS`) and prints `<-- BREACH` on a median over it; the one-time
first-composition line stays informational. Verified: `sh -n` clean, a live
run flags nothing (all paths under budget), and the awk breach branch tested
both ways. Script-only change; Rust gates unaffected.

## E2E coverage: four state-changing endpoints (2026-12-31, self-found)

Cross-referencing the router's state-changing endpoints against the e2e
suite found four with zero behavioral coverage: `/api/sources/toggle`,
`/api/sources/delete`, `/api/sources/import` and
`/api/preference/remove`. (The route-table test only smoke-checks GET page
statuses; these are POST mutations.) Added three tests in
`crates/rainbow-cli/tests/http.rs` (suite 64 -> 67 e2e, workspace 354 ->
357):

- `http_sources_toggle_and_delete_round_trip`: add a source, toggle it off
  (explicit `enabled:false`) and back on (a bare toggle flips), unknown id
  404s, cross-site 403s, delete removes the row (verified absent from
  `/api/sources`), unknown delete 404s.
- `http_sources_import_validates_and_counts`: empty OPML 400 naming the
  field; a valid outline imports one (count + listed); re-importing the same
  URL is ignored (INSERT OR IGNORE, added:0); a private URL is rejected by
  the SSRF guard without DNS and counted in `rejected`, not imported;
  cross-site 403.
- `http_preference_remove_round_trip`: adjust a topic, confirm the learned
  weight, remove it and confirm it is gone; missing topic 400; removing an
  unknown topic is an idempotent 200; cross-site 403.

Hermetic by construction: the probe feed is a public IP literal (passes
`check_url` without DNS) and the evil outline is a loopback literal (blocked
without DNS); no test fetches anything. Responses are parsed with
`serde_json::Value` (the established pattern in this file), not string
matching. Gates: fmt OK, clippy clean (-D warnings), 357 tests 0 fail,
validate_build ok (46 packets), check_packet full suite passed. Test-only
change; no production code touched; live service untouched.

## Search-highlight panic on case-folded Unicode (2026-12-31, self-found, robustness)

Security/robustness pass found a reachable panic in the `/search` highlighter.
`safe_snippet` (render.rs) took a byte offset from the *lowercased* window
(`window.to_lowercase().find(term)`) and used it to `split_at` the **original**
string. Unicode case-folding changes byte length (ẞ U+1E9E -> ß U+00DF is 3->2
bytes; İ -> i̇ is 2->3; ß <-> ss), so that offset can land mid-character and
`split_at` panics. There is no `catch_unwind` and each connection is its own
thread, so the panic kills the request thread: the server survives but that
search returns nothing (connection drops).

Reachability: a story body carrying case-changing Unicode (German sharp-s,
Turkish dotted capital I, ... - the system ingests multilingual feeds by design)
plus a query whose keyword aligns badly with its case-folded expansion. Keywords
are lowercased and filtered only by `len>2` bytes, so a term like `ßx` (3 bytes)
survives. Reproduced: body `grüße ẞẞx straße`, term `ßx` -> "end byte index 10
is not a char boundary; it is inside 'ẞ'".

Fix: clamp the case-fold-derived offsets to char boundaries before splitting
(`floor_char_boundary` / `ceil_char_boundary`). Byte-identical for ASCII (the
common case), panic-free for any Unicode; in the exotic case the marked span may
sit slightly off but is always valid and escaped.

Evidence (red -> green for both, verified by temporarily reverting the fix):
- Unit `safe_snippet_survives_case_folding_length_changes` (tests/render.rs):
  panics pre-fix, passes post-fix; also exercises the length-INCREASE shape (İ).
- E2E `http_search_highlights_case_folding_unicode_without_panicking` (tests/http.rs):
  seeds body `grüße ẞẞx straße`, searches `q=%E1%BA%9EX` (browser form of `ẞX`).
  Pre-fix: non-200 (request thread dies). Post-fix: 200 + story + `<mark>`.
- Existing escaping test `u02_fts_search_snippet...` still passes, so the
  common-case behaviour is unchanged.

Gates: fmt OK, clippy clean (-D warnings), 359 tests 0 fail (was 357),
validate_build ok (46 packets), check_packet full suite passed. Render- and
test-only change; no ranking/prompt/threshold change; live service untouched.

Finding reviewed, NOT fixed: `find_evidence` (main.rs) also returns offsets from
the lowercased body. It is panic-safe (`excerpt` is `seg.to_string()`, and
`validate_evidence` uses `body.get(..)`, which returns None rather than panicking),
and for case-changing Unicode the validation simply fails and the citation is
dropped - fail-closed, which is correct for a grounding path. Changing it would be
a grounding change needing an evaluation, so it is left as-is.

## E2e coverage for the last uncovered state-changing endpoints (2026-12-31, self-found)

Route-table cross-check (every `/api/*` path in router.rs vs every path
referenced in tests/http.rs) found three state-changing POST endpoints with
zero behavioural e2e coverage: `/api/prefer`, `/api/diary/undo` and
`/api/learning/reset`. All three are wired (CSRF Origin check, JSON body
parsing) but nothing exercised them end to end; the L01 packet only tested
the underlying functions in-process.

Added three e2e tests (hermetic: public fixtures only, direct DB seeding
where a row must exist first - feedback and diary have no FKs):
- `http_prefer_and_diary_undo_round_trip`: prefer sets weight and journals
  it; a second prefer journals prev; undo restores the PREVIOUS weight, not
  the newest.
- `http_diary_undo_rejects_bad_ids_and_kinds`: double undo 404, unknown id
  404, missing id 404 (handler maps missing to 0, no row), a feedback-kind
  diary row is not undoable (404), prefer without topic+weight 400,
  cross-site prefer 403.
- `http_learning_reset_keeps_explicit_preferences`: reset clears feedback
  rows and non-preference diary rows but keeps explicit preferences and
  their diary (matches `reset_learned_state` exactly).

Test connections set a 5 s busy timeout because the serve process writes on
each POST; without it the test could flake on SQLITE_BUSY.

Red -> green evidence (mutations, run against the final split tests):
- `undo_diary` forced to return false: round_trip and rejects tests fail
  with "nothing to undo" (404 vs 200).
- `reset_learned_state` forced to a no-op: learning-reset test fails with
  "feedback is cleared by learning reset" (1 vs 0).
- Restored: all three pass.

Gates: fmt OK, clippy clean (-D warnings), 362 tests 0 fail (was 359),
validate_build ok (46 packets), check_packet full suite passed. Test-only
change; no production code touched; live service untouched. The route table
is now fully covered: every state-changing endpoint has an e2e test.

Housekeeping: removed 124 stale test-home dirs (40 MB) from yesterday's
manual e2e runs in /tmp/opencode (rb-*, e2e-*); their evidence is already
recorded in status.tsv/handoff. No temp leaks from this session's tests.

## Reasonless failed jobs: shutdown path now records why (2026-12-31, ops audit)

Read-only audit of the live DB found 29 failed jobs (summary/comparison/
cluster, all attempts=3) with EMPTY last_error - doctor shows "none" as
the reason. Root cause: two failure paths exist. `fail_job` (handler
error) always writes a reason; `requeue_leases` (graceful shutdown) marks
attempts-exhausted in-flight leases failed WITHOUT writing one. All 29
live failures came from the shutdown path: jobs claimed, then the service
was restarted before the handler finished, repeatedly across deploys
("a job killed on every deploy eventually stops coming back" - the
existing G13 design, but the reason was lost).

Fix (diagnostic-only, no behaviour change): the shutdown failure branch
now sets last_error="process shut down with attempts exhausted", so
doctor can tell a deploy kill from a handler fault. The requeue branch is
untouched (a requeued job keeps any earlier reason; the next fail_job
overwrites it).

Evidence: extended `g13_requeue_leases_returns_own_and_fails_exhausted`
to assert the recorded reason on the failed row (and that the requeued
row keeps an empty error). Red -> green: reverting the fix fails the test
with ("failed", None, "") vs the expected reason; restored it passes.
Gates: fmt OK, clippy clean (-D warnings), 362 tests 0 fail,
validate_build ok (46 packets), check_packet full suite passed.
The 29 live reasonless failures predate the fix and age out via
prune_finished_jobs; no live action taken.

Also updated docs/build/improvements.md: the "More e2e" entry now
records the second route-table cross-check (prefer/diary-undo/
learning-reset, suite 64 -> 70 + the casefold robustness test = 71),
and the lease-contract entry records the shutdown-reason fix.

## Source round 2026-12-31: no new source passes (negative result recorded)

Ran one careful source-expansion round per the sanctioned acceptance in
improvements.md (curl probe AND temp-home re-fetch through the real
ingest path; only then add). Targets were the thin topics: ham-radio
(1 source, ARRL) and math (now 5 sources - the old "math carries few
sources" note was stale).

Results:
- Aperiodical (math): alive (200, 88 KB RSS), temp-home re-fetch stored
  10 stories, 5 with significance>0 and 9 substantive bodies. NOT
  added: the items are recurring columns ("Double Maths First Thing:
  Issue 75-79" - the same column weekly, Carnival of Maths linkfests,
  MathsJam talks), i.e. evergreen math communication, not news events.
  Same content-fit rule that rejected Nautilus and arXiv.
- RSGB feed (ham): alive (200 RSS) but a dead archive - newest item
  2020, most 2014-2016, often empty titles. Not a live news source.
- Dead/blocked/not-a-feed: ScienceDaily maths sub-feed 404, Nature
  mathei 303 (bot gate), QST connect-refused, Practical Wireless 114 B
  HTML, eHam 404, cnabcnews dead. New Scientist/Scientific American
  already in the roster or 403/404.

No live DB changes (one `sources install` probe ran without
RAINBOW_HOME and reported "Installed 0 new source(s)" - idempotent,
live untouched; RAINBOW_HOME is set for every CLI call from here on).
The temp home /tmp/opencode/rb-aperiodical was used for the re-fetch
and is cleaned up. improvements.md "Thin topics" entry updated: stale
math claim fixed (roster 63 real + fixture as of 2026-12-31) and the
new probes recorded in the rejected list so they are not retried.

Conclusion: the roster is complete for the news model as it stands.
Further expansion needs either a new verified feed outside the probed
set or an owner decision on the significance-scorer broadening (the
open item that would make research/essay content visible).

## /api/ask overlong-question CPU bound (2026-12-31, security pass)

Security pass on the request surfaces. /search is bounded by the 8 KB
request-line cap (MAX_LINE_BYTES=8192 -> ~1100 words worst case, ~0.05 s),
and /media/ is ID-keyed with safe_asset_rel (bare filenames only, no
traversal) plus pairing for non-loopback peers. The one real exposure was
/api/ask: a POST body may be up to 1 MB (the existing cap), which is
~140k words; ask() scores every stored story against every keyword, and a
990 KB question measured 6.35 s of CPU per request (2012-story temp home,
release binary, HTTP path). A few concurrent such requests would degrade
feed latency on the LAN bind.

Fix: MAX_QUESTION_CHARS = 2000 (main.rs); the /api/ask handler refuses
questions over that with a 400 "question too long". Input validation, not
a ranking threshold (same category as the 1 MB body cap); no guard
weakened; legitimate questions (typically <200 chars) unaffected. The CLI
`rainbow ask` is untouched (local, owner's own terminal).

Evidence: new e2e http_ask_refuses_overlong_questions (2001 chars -> 400,
exactly 2000 -> 200). Red -> green: removing the guard makes the test fail
(2001 chars returns 200 via the slow scan); restored it passes. Gates: fmt
OK, clippy clean (-D warnings), 363 tests 0 fail (was 362), validate_build
ok (46 packets), check_packet full suite passed.

Also checked and clean (no change needed): open_db sets WAL +
busy_timeout=5000 on every connection (write contention handled); browser
profile dirs are always removed (no early return between create and
cleanup); release binary is 4.0 MB, fat LTO, stripped; respond_redirect
targets are numeric/literal only (no header injection); the scale-check
release binary was rebuilt from current code (26 s incremental).

## Scale bound at 20k stories (2026-12-31, perf exploration)

Ran perf_scale_check.sh at 20k stories (release binary rebuilt from
current code first). Findings, recorded in improvements.md under Open:
- The pinned 5k budget still holds with margin (/feed median 5.4 ms,
  page 2 3.4, story 3.7, api 3.5) - no regression from the ask-cap change.
- At 20k: /feed recompose median 15.8 ms (OVER the 10 ms budget), page 2+
  9.7, story 8.9, api 8.6 all hold. First-visit composition 256 ms
  (one-time). In-process the cost is unseen_stories+dedupe (64 ms).
- The default config recomposes the head on every clean visit
  (head_refresh_secs=0), which is why the budget loop hits the recompose
  path each time.
- Realistic operating point is fine (~1700 live; 30-day retention at
  ~100/day steadies near ~3000). No code change: the dedupe/recompose
  path is quality-critical and 20k is ~7x the realistic point. Revisit
  triggers and the two options (head_refresh_secs > 0, or bounding the
  scan with an eval) are in the improvements.md entry.

## Ask sheet rendered "undefined" on the new 400 (2026-12-31, follow-up)

The overlong-question cap (2830906) made /api/ask return a 400 for the
first time on a UI request. Both ask call sites (sheet: 35-sheet.js
askSheet, page: 50-actions.js askPage) did `.then(r=>r.json())` without
checking r.ok, then rendered `d.answer` - so a 400 {"error":"question too
long"} showed the literal text "undefined" in the answer pane.

Fix: one line per file - if the response carries no `answer`, show
`d.error` (or the generic "Could not ask right now."). Every 200 from
ask carries an answer (grounded, abstain, or model), so the check is
safe; only error responses lack it.

Coverage: the server side is pinned by http_ask_refuses_overlong_questions
(400 + boundary 200); the client side by a new assertion in
ui_ask_and_research_are_cancellable_client_side that both call sites carry
the error branch (bundle count >= 2). Red -> green: reverting one file
drops the count to 1 and fails the pin; restored it passes. Gates: fmt
OK, clippy clean (-D warnings), 363 tests 0 fail, validate_build ok (46
packets), check_packet full suite passed.

## Research poll treated a terminal "none" as still-running (2026-12-31)

Follow-up to the ask-error audit: every other UI mutation handler checks
r.ok (or uses postJson, which returns it) and toasts the server error, but
the research poll loop ignored the job's terminal state. GET /api/research/<id>
always answers 200 with status done/queued/none; "none" means no result and
no active job - the research job permanently failed (3 attempts) or was
never created (story deleted, POST 404). The loop polled "none" 25 times
and then said "Still researching; check back shortly." while nothing was
running.

Fix: both research loops (sheet 35-sheet.js, page 50-actions.js) now stop
on the first "none" and show "No research result for this story." Safe:
the POST enqueues the job synchronously before responding, so a healthy run
is always "queued" by the first poll (1 s later) and a retrying job stays
"queued" (fail_job keeps status queued with retry_after); only a permanent
failure or a gone story yields "none", both terminal.

Coverage: bundle pin in ui_ask_and_research_are_cancellable_client_side
(both research loops carry the terminal-none branch, count >= 2). Red ->
green: reverting one loop drops the count to 1 and fails the pin; restored
it passes. Gates: fmt OK, clippy clean (-D warnings), 363 tests 0 fail,
validate_build ok (46 packets), check_packet full suite passed.

With this, the whole UI fetch surface is audited: ask (error shown), save/
unsave/pair/sources-add/pack/discover/import (r.ok or postJson + toast),
research (terminal state honoured), story/feed fetches (throw on !r.ok).

## Input-validation audit + ask-cap character pin (2026-12-31, security pass)

Systematic audit of every POST endpoint for the shape that made /api/ask a
gap (request input driving expensive per-request work or unbounded storage).
Result: ask was the ONLY such gap and it is already capped (2830906). The rest
are bounded and tested:
- /api/sources/discover: check_url SSRF guard + fetch_conditional(url,"","",10)
  where the last arg is timeout_secs (rainbow-fetch), so one guarded, 10 s
  bounded fetch per request; e2e http_sources_discover_keeps_the_ssrf_guard.
- /api/sources/add: validate_source_fields caps name 120 / topic 60 / url 2048
  chars and runs check_url; tested in tests/ingest.rs (empty/long name/topic/
  url + private URL + valid).
- /api/sources/import: install_opml per-import cap (the "capped" response
  field); e2e covers empty/private/duplicate/cross-site.
No new gap found.

find_evidence (main.rs:3178) verified, NOT changed: it returns offsets into the
lowercased body, but all five callers (gist 1456, comparison 1942, ask 3125,
ask-runner-up 3145, research 8027) build the excerpt from the needle and gate
through validate_evidence, which uses body.get() (None, not a panic, on a bad
boundary) and requires an exact excerpt match. Wrong lowercased offsets therefore
fail closed into abstention, never a panic. The earlier "panic-safe,
fail-closed" claim is confirmed true.

README feed-count check: consistent. STARTER_OPML has exactly 51 outlines
(51 unique xmlUrl, no dupes); `sources install` reports "Installed 51"; a fresh
home holds 52 sources (51 + the fixture added at init). The earlier "53
outlines" was a measurement artifact (an awk range bleeding into a code line).
No doc change needed.

Concrete pin: http_ask_refuses_overlong_questions now also exercises the
multibyte boundary (2001 / 2000 three-byte CJK chars, 6003 / 6000 bytes). The
cap counts q.chars(), not bytes; Rainbow serves cross-language content, so a
byte-based regression (q.len()) would wrongly refuse a legitimate 2000-character
non-ASCII question. Red -> green proven: mutating the cap to q.len() fails the
new assertion (2000 CJK chars -> 400); restoring q.chars().count() passes.
Gates: fmt OK, clippy clean (-D warnings), 363 tests 0 fail, validate_build ok
(46 packets), check_packet full suite passed.

Recorded for the owner (improvements.md ## Open): /api/ask ignores the story_id
the UI sends (ask() is global by design, scoring all stored stories), while the
sheet input is labelled "Question about this story". Not broken, but a story-
scoped ask would be a behaviour/ranking change needing an eval + owner decision.

## CLI usage text completed (2026-12-31, polish)

The no-args usage string listed 11 of the 32 commands main() dispatches. The
other 21 (health, drill, maintain, reindex, drift, budget, enqueue, worker,
prefer, worth-it, diary, learning, ranking, scout, pair, browse, media,
export-data, bench, eval, experiment) were undiscoverable from the help. The
usage now lists every command, grouping the additions in the existing
pipe-separated style (ops/jobs, reading-memory, sources/devices, data/eval).
No test pins the usage string (grepped src/tests and tests/). Verified the
rendered output by running the freshly built release binary with no args.
Gates: fmt OK, clippy clean (-D warnings), 363 tests 0 fail, validate_build ok
(46 packets), check_packet full suite passed. Release binary rebuilt to match.

## Panic-class audit closed (2026-12-31): no further str-boundary bugs

After the safe_snippet fix (92771b4), audited every production site that can
panic on a non-char-boundary slice: String::truncate, &str range slicing,
split_at, unsafe/get_unchecked.

- String::truncate: only two sites. main.rs:2319 is a Vec<Story> (no boundary
  concern); rainbow-extract:600 truncates at a `<!--` marker found by find(),
  always an ASCII boundary. Safe.
- &str range slicing: rainbow-core decode_numeric/tag_inner/cdata advance by
  whole chars or ASCII-marker finds (safe). rainbow-extract's offset-sensitive
  functions (strip_read_more_label_blocks, strip_read_more_anchors,
  strip_html_block, extract_article) all search a to_ascii_lowercase() copy,
  which preserves byte length, so offsets stay aligned with the original.
  The plain to_lowercase() uses (score_significance, strip_submitted_by_lead_in,
  comparison text) are content comparisons, never offset mappings. Safe.
- main.rs split_sentences builds offsets from char_indices(): exact boundaries.
- render.rs safe_snippet split_at is the 92771b4 fix itself: floor/ceil_char_boundary
  clamps before splitting. Safe.
- No real `unsafe` or get_unchecked anywhere in the workspace (the two grep
  hits are error-message strings about unsafe backup paths).

No code change needed; the codebase consistently avoids the class. Gates from
the usage-text commit (f8b9f8c) stand: fmt OK, clippy clean, 363 tests 0 fail.

## Deploy dry-run: live-shape migration de-risked (2026-12-31)

The pending deploy (`cargo build --release && systemctl --user restart
rainbow`) runs the current binary's migrate against the live DB. Checked
the live DB's actual state first (read-only): `schema_version` already
holds 1-7 (the v7 pass migrated it at some point), BUT `stories.full_text`
is still present and `stories_fts` is populated (2,378 rows). The
re-appearance of the dead column is explained by the running service: it
is the OLD in-memory binary, whose pre-v7 `add_story_columns` re-adds
`full_text` on every per-request `open_db()`+migrate. So the deploy will
execute the ELSE branch (current=7, not < 7) with the column re-added and
FTS live — a path the existing tests did not cover (the plain drop test
uses a bare table; the v7 session's live proof exercised the IF branch,
when the version bump was still pending).

Dry-run on a `.backup` copy of the live DB (RAINBOW_HOME gotcha: the env
var IS the data dir, db = $RAINBOW_HOME/rainbow.sqlite3 — first attempt
put the copy one level too deep and the binary silently created a fresh
empty DB; sources list came back empty, which is how the mistake surfaced):

- `rainbow sources list` on the copy: 64 sources, exit 0, migration ran.
- `stories.full_text` dropped (PRAGMA table_info: gone).
- ALTER TABLE DROP COLUMN succeeded WITH the FTS5 external-content table
  present; `stories_fts MATCH 'the'` returned 1,827 both before and after.
- Counts intact: 2,378 stories, 2,378 FTS rows, schema_version still 7.
- story_tokens 17,680 -> 17,749 (+69 token rows, a small number of stories):
  migrate's backfill re-derived tokens for stories that had none. Root cause
  pinned: current code has exactly ONE insert path (`insert_story` ->
  `refresh_story_tokens`, rainbow-store:519/547) and no bypass, so the
  tokenless stories can only have come from the running older service binary,
  which neither writes tokens nor backfills them on its per-request migrate
  (it predates the token index). The deploy replaces that binary: the new one
  writes tokens on insert and backfills on every migrate, so this converges
  permanently and needs no separate fix. Token-based clustering
  (`HAVING COUNT(*) >= 3`) was silently under-counting those stories until now.
- Steady-state branch takes no pre-migration backup (by design: every
  statement is idempotent and the DDL is atomic; a failed drop leaves the
  file untouched). The `.pre-migration` file seen in the dry-run dir was a
  leftover from the first misconfigured run, not from the real migration.
- Serve simulation: current binary on the migrated copy answered / 200
  (0.09 s), /feed 200 (0.005 s), /story/1 200, /api/story/1 valid JSON
  with background. Killed by PID; copy and all dry-run files deleted
  afterwards (the copy held live personal state; it never neared the repo).

Regression test added: `migrate_drops_full_text_with_populated_fts_index`
(src/tests/misc.rs) recreates the exact live shape (version 7 preset +
re-added full_text + populated external-content FTS), migrates, and
asserts the column drops, FTS still matches, story data survives. Red ->
green proven by commenting out the steady-state `drop_dead_story_columns`
call (test fails), restoring it (passes).

Verdict: the deploy migration is safe on the live shape. After the restart
the new binary drops full_text once and the old re-adder is gone.

Gates: fmt OK, clippy clean (-D warnings), 364 tests 0 fail (was 363),
validate_build ok (46 packets), check_packet full suite passed.

## Process hygiene: two stray test servers cleaned (2026-12-31)

After the dry-run, `ps` showed three `rainbow serve` processes: the live
systemd service (PID 2908252, MainPID confirmed, :8181, RAINBOW_HOME=live
data — left alone, healthy 200), my dry-run server (:18181, RAINBOW_HOME=
the deleted /tmp/opencode/live-dryrun), and a leftover from an earlier
session (:8395, RAINBOW_HOME=/tmp/opencode/rb-askperf). The dry-run server
survived my kill because I waited only 1 s; graceful drain takes longer.
Both strays were loopback-only on temp homes, killed by PID (they exited on
SIGTERM, no force needed), temp homes removed. Lesson: ad-hoc servers need
the drain-wait-then-force pattern perf_scale_check.sh already uses, not a
fixed short sleep. Live service verified healthy after cleanup. No code
change; this is session hygiene.

## Live-service degradation audit + deploy verification (2026-12-31)

Read-only pass over the live DB surfaced three degradation symptoms, all the
same root cause: the running service is the OLD in-memory binary (predates
schema v7, the token index, and the job-hardening work), so it does not do
what the current code does.

1. Retention not pruning: 60 stories older than the configured 30-day window
   (0 of them saved, so all should go), including id 1059 "LMS Elections 2012
   Slates" at 5,224 days old — a genuinely old item from a recently-added math
   source. Old-story topics: math 28, health 17, sports 11. The old binary's
   scheduler does not run the S01 retention prune.
2. Model jobs failing: 31 failed jobs in the 7-day window (21 cluster,
   6 comparison, 4 summary), all attempts=3 exhausted, all with EMPTY
   last_error, all created within the last day — versus 791 done summaries.
   The old binary predates last_error recording, per-kind leases and retry
   backoff, so these fail quietly and cannot be diagnosed from the row.
   (~2.6% of model jobs; the rest succeed, so not an outage.) The model
   itself is healthy: `strata-qwen4`, the provider every model task pins, was
   confirmed `loaded` in llama-swap at audit time, so the failures are the old
   binary's job handling, not model availability or eviction.
3. Tokens: newly-ingested stories lack story_tokens rows (root-caused above;
   the old binary neither writes nor backfills them).

Deploy verification on .backup copies of the live DB (throwaway, removed after;
live never touched):
- Migration: column drop with live FTS, data intact (earlier entry).
- Retention: `maintain audit 30` reported the 60 old stories (0 saved);
  `maintain prune 30` removed exactly 60 (2,384 -> 2,324) and the cascade left
  0 orphaned article_texts and 0 orphaned story_tokens.
- Tokens: backfill re-derived the missing rows (earlier entry).

So the deploy fixes all three. I did NOT prune the live DB or restart the
service: pruning deletes live data and a restart is the deploy, both owner-
gated per the host rules (confirm before deleting data / restarting the live
service). Recommendation for the owner: deploy soon (cargo build --release &&
systemctl --user restart rainbow) — it is de-risked and stops the live
degradation; `rainbow maintain prune 30` can be run manually first if the old
stories should go before the deploy, on the owner's word.

## Retention-backlog health check (2026-12-31, proactive)

The live audit (previous entry) had to find the retention backlog by hand:
`rainbow health` checks sources/feeds/jobs/churn/budget/disk/backup but not
retention. Added `health_retention_issues` (main.rs), wired into
`health_checks` so both `rainbow health` and the scheduler tick run it.

Design (grounded, not arbitrary):
- Auto-prune runs at most once a day (`auto_prune_due`, gated by
  `last_auto_prune`), so on a healthy DB the oldest unsaved story is at most
  ~window+1d. The check warns (severity warn, area retention) when the oldest
  unsaved story is past window+2d — one day beyond the healthy worst case, so
  a transient same-day backlog stays silent.
- Predicate identical to `try_prune_old_at` (`published < cutoff AND id NOT IN
  saved`), so the backlog count is exactly what a prune now would remove.
  Saved stories are kept by design and excluded.
- Skipped when retention is disabled (`retention_days` is None).
- Saturating arithmetic throughout; one indexed query, early return on empty
  backlog (cheap enough for every tick, like the other health checks).
- Message is actionable (H8 style): backlog count, window, oldest age, and
  when auto-prune last ran (from `last_auto_prune`, or "never").

This is an operational diagnostic, not a feed/ranking/model threshold, so it
needs no evaluation + decision entry (same judgment-call band as the existing
`queued > 100` / `failed_day > 20` health thresholds). On the live shape it
would have caught the 60-story backlog (oldest 5,224d) automatically instead
of requiring manual SQL.

Test `health_flags_retention_backlog_only_when_prune_is_behind`
(src/tests/misc.rs): flags a 40d-old unsaved story (window 30d); stays silent
for a 31d transient backlog, for a saved 40d story, and when retention is
disabled; and confirms `health_checks` includes it. Proven red -> green by
tightening the grace to window+0 (the 31d case then wrongly flags). Test env
has no RAINBOW_HOME set (no test uses set_var), so config_entries()
deterministically defaults to the 30d window.

Gates: fmt OK, clippy clean (-D warnings), 365 tests 0 fail (was 364),
validate_build ok (46 packets), check_packet full suite passed. Release
binary rebuilt (4.15 MB) with the check.

Note: on a fresh unserved home the check correctly warns about the fixture
corpus (its stories are dated to Oct 2025, so all 12 are past the 30d window
and auto-prune has not run yet). That is accurate, not a false positive, and
matches the existing fresh-home warnings (`feed: no story in the last 24h`,
`backup: no backup yet`); it clears at the first scheduler prune. On a served
healthy home the oldest unsaved story stays within window+1d and the check is
silent. The fixture corpus being older than the retention window is pre-existing
(init dates them to a fixed snapshot); a served fresh home with no real sources
would prune them at the first tick, an edge case, not changed here.

## README screenshot refresh + feed_shots.sh (2026-12-31, proactive)

The four README screenshots had gone stale as the UI evolved: the feed shot
(Dec 30 12:20) predated day dividers (G15), per-card Read controls (G30) and
the catch-up digest (G16); the story shot (Dec 31 00:24) predated the
what-changed-since-last-read section (F14). Since the README is the public
face of a public repo and the owner wants product-page quality, refreshing
them is accuracy work, not taste.

Added `scripts/feed_shots.sh`, mirroring the existing `story_shots.sh`:
seed a fixture home with the release binary, serve it, capture headless
Chrome at desktop (1280x800) and mobile (390x844) widths in light and dark,
copy the desktop pair to `docs/img/`. One difference from a naive feed seed:
the /feed route shows the G26 first-run welcome panel whenever the only
source is the synthetic "Fixture Wire (synthetic)" (router.rs real_sources
check), so the shot would capture onboarding, not the feed. The script
inserts one real-looking source row ("Example Daily") so the panel stays
hidden and the cards render. The scheduler's first tick is a full interval
(600s) away, so that URL is never fetched during the 2s capture window.

Ran both scripts; verified all eight shots by reading them back: feed
light/dark desktop + mobile show the day dividers and per-card Save/Listen/
Read controls; story light/dark show the gist, "How coverage differs" with
the quiet grounding line, and the verbatim Quotes section. Theme seeding is
the same sed-into-config.toml mechanism story_shots.sh already uses (the
pre-paint script reads the theme into __rbConfig); the dark shots confirm it
works. No Rust code changed.

Gates: fmt OK, clippy clean (-D warnings), 365 tests 0 fail, validate_build
ok (46 packets), check_packet full suite passed.

## Live warnings traced to specific fixes (2026-12-31, read-only audit)

Re-read the live health output and traced each warning to a concrete fix, to
ground the pending deploy recommendation:

- **Story #1741 serves a broken body.** Live `stories.body` for #1741 is the
  8-char link-only stub "Comments" (title "USG Follow-Up Joint Statement..."),
  overwriting the real 459-char article. The story oscillated between the two
  across 25 revisions in 24h (top of the revision-churn warning). This exact
  bug was already diagnosed and fixed by F17 (commit 980fce3, thin-stub
  revision guard): the test `f17_thin_stub_cannot_overwrite_a_substantive_body`
  (tests/misc.rs:1509) cites story 1741 by id. The live service runs the older
  pre-F17 binary, so the stub kept winning. After deploy the guard holds, and
  #1741 self-heals on the next NSA feed fetch: its stored body is 8 chars
  (under the 160-char thin line), so the real 459-char body revises it back
  (the guard only blocks thick->thin, never thin->thick).
- **`latest_error=none` on 32 failed jobs.** The current code records a reason
  on every failure path: `run_one_job` calls `fail_job(..., reason)` for each
  kind, `fail_job` writes `last_error=reason` (jobs.rs:397), and the shutdown
  path writes "process shut down with attempts exhausted" (jobs.rs:347). The
  empty reasons are the old binary, which did not set the column; deploy fixes
  the observability too.
- The other two warnings (retention backlog, summary budget exhausted) are an
  operational signal and version skew respectively, both already documented.

No code changed; the live DB was read only (`mode=ro`). This is all deploy
evidence, not new work.

## E2E coverage for the source-export route (2026-12-31, proactive)

Mapped the route surface against the e2e suite (http.rs, 156 tests). Every
route had coverage except `/sources/export` (0 references), even though the
source list is the owner's most valuable data and that route is its
portability path. Export was only tested at CLI level
(`cli_sources_opml_export_import_roundtrip`) and import in isolation
(`http_sources_import_validates_and_counts`); the HTTP route itself was
untested.

Added `http_sources_export_round_trips_back_through_import` (tests/http.rs):
add two hermetic sources, GET `/sources/export` (200, `text/x-opml`, OPML
2.0, carries both URLs), delete both, then POST the served document back
into `/api/sources/import` and assert both restore (added=2, rejected=0,
listed again). That is a backup/restore cycle over the wire, which is what
the route is for.

Hermeticity: the route's export carries whatever is in `sources`, including
the synthetic "Fixture Wire (synthetic)" row init seeds
(`https://fixture.rainbow.local/feed.xml`). Importing that would make
`check_url` resolve a hostname (its DNS branch), so the test deletes the
fixture source first and works purely in public IP literals — the same
reason the other source tests use `PROBE_FEED` instead of a real domain.
Each test gets its own temp home (dropped on cleanup), so removing the
fixture here does not affect other tests.

Proven red -> green by making the route serve an empty OPML (the "export
carries" assertion then fails); restored via edit, `git diff` on router.rs
clean. Test-only change; gates green (fmt, clippy -D warnings, 366 tests
0 fail, validate_build, check_packet full suite).

## Fuzz coverage: parse_opml, split_sentences, coherent Unicode (2026-12-31, proactive)

The G27 fuzz fed four parsers (url_decode, strip_tags, parse_date,
parse_feed) hostile ASCII-ish bytes. Two gaps: `parse_opml` — the
untrusted owner-import parser — was never fuzzed, and there was no
coherent multi-byte Unicode input even though every historical
str-boundary panic was a Unicode case-fold (ẞ 3->2 bytes, İ 2->3 on
lowercase), where a byte offset from the lowercased copy lands
mid-character in the original.

Changes (tests/fuzz.rs only):
- The ASCII loop now also runs `parse_opml` (bounded by the `<outline`
  marker count) and `split_sentences` (disjoint-substring bound).
- New `g27_unicode_fuzz_stays_panic_free_and_bounded`: 300 strings built
  from case-folding / CJK / fullwidth / quote characters, run through
  strip_tags, parse_date, split_sentences, parse_opml, safe_snippet and
  parse_feed, asserting panic-freedom and bounds (safe_snippet output
  bounded by esc's 6x worst case — `"` -> `&quot;` — plus the 13-byte
  `<mark></mark>`).
- The empty term forces safe_snippet's mark path at offset 0; the random
  pools alone rarely produce a term that matches in the lowercased copy
  at a mid-character offset, so the test also pins the two known hostile
  shapes from the dedicated regression test.

Teeth proven by mutation: removing safe_snippet's floor_char_boundary
clamp makes the new fuzz panic ("end byte index 10 ... inside 'ẞ'"),
exactly as the dedicated `safe_snippet_survives_case_folding_length_changes`
test does; restoring the clamp (targeted edit, render.rs verified clean
vs HEAD) is green. Note the random Unicode loop by itself did NOT catch
the mutation — the pinned hostile shapes are what give it teeth against
that class, which is the point of pinning them.

Gates: fmt OK, clippy clean (-D warnings), 367 tests 0 fail (was 366),
validate_build ok (46 packets), check_packet full suite. Test-only.

## data-topic escaping fix: esc_js was the wrong escape (2026-12-31, security)

Found auditing esc_js usage. The story page (router.rs article template)
and the preferences page (preferences_html) embed owner-supplied topic
strings into double-quoted HTML attributes `data-topic="{...}"`. Topics
are length-validated only (validate_source_fields, /api/sources/add,
/api/topic/adjust all accept any characters), so `"` `<` `>` `&` reach
the renderer. esc_js escapes `\ ' \n` but NOT `"` — a topic containing a
quote broke out of the attribute. Reproduced: seeded a story with topic
`q"a<b>c&d`; the rendered attribute value ended at the raw quote. The
2026-12-30 pass-2 security review had called these "escaped"; the
verdict was too lenient (that review predates this audit). Secondary
bug: a `'` came back through getAttribute with a stray backslash, so
topic-weight/remove-preference sent a corrupted topic to the API.

Fix: both sites now use esc() (the HTML-attribute escape: & < > "), and
esc_js is deleted from rainbow-core — no caller needs it (sweep: all
other data-* attributes are numeric-only, id/ids). Format arg renamed
topic_js -> topic_attr. The browser decodes entities inside attribute
values, so getAttribute returns the exact original topic.

Test: http_data_topic_attributes_use_html_attribute_escaping seeds a
hostile-topic story plus a hostile-topic preference and asserts the
first data-topic value on /story/{id} and /preferences equals
q&quot;a&lt;b&gt;c&amp;d and no raw-quote breakout shape exists. Red
before the fix (left: Some("q")), green after.

Gates: fmt OK, clippy clean, 368 tests 0 fail (was 367), validate_build
ok (46 packets), check_packet full suite. Release binary needs a rebuild
to carry this fix (deploy still owner-gated).

## Search pager href used esc instead of url_encode (2026-12-31, correctness)

Found sweeping href escaping after the esc_js fix. The /search pager
built Next/Previous as href="/search?q={q}&page={n}" with q = esc(&q).
esc turns & into &amp;; the browser decodes that back to & before the
request reaches us, so query_params (which splits the query string on &)
saw the & as a param separator. A query containing & (or #) was split /
truncated, so page 2 searched a different query than page 1. Reproduced
with a seeded 25-match query "zzprobe & zzprobe": the Next href carried
the &amp; form.

Fix: url_encode(&q) in both pager links (router.rs), matching the topic
links which already percent-encode. query_params url-decodes each value,
so the round-trip is exact. Sweep: the other interpolated hrefs are
/story/{id} (numeric), /feed?topic={topic_href} (url_encode), topic
tiles (url_encode), and the external article href="{url}" (esc, correct:
it is navigated to directly, not re-parsed by our server). Feed pager is
?page={n} only. No other query-param hrefs carry user data.

Test: http_search_pager_percent_encodes_the_query seeds 25 stories
matching "zzprobe & zzprobe" (2 pages), asserts the Next link contains
q=zzprobe%20%26%20zzprobe&page=2 and not the &amp; href form. Red before,
green after.

Gates: fmt OK, clippy clean, 369 tests 0 fail (was 368), validate_build
ok (46 packets), check_packet full suite. Release binary needs a rebuild
to carry this fix (deploy still owner-gated).

## Story URLs rendered as links without a scheme check (2026-12-31, security)

Found sweeping href escaping after the esc_js and pager fixes. Feed item
URLs reach the renderer from three paths: RSS `<link>` (tag_inner, no
scheme check), JSON feed `url` (no scheme check), and Atom `<link href>`
(atom_entry_link, gates http(s)). The two ungated paths store whatever
scheme the publisher gave. The story page then rendered it as a clickable
href in two places: the "Open original" button and the gist citation list
(each citation excerpt linked to the story URL). A `javascript:` or
`data:` URL would become a live link. CSP `script-src 'self'` blocks
script execution from those schemes, so this is defense-in-depth, not an
open execution hole — but a non-http URL has no business being a link.

Fix is render-side, not ingest-side: stories.url is a UNIQUE identity
key, so blanking or skipping non-http URLs at ingest would collide
(overwrite) or drop real items. Instead:
- render.rs: `is_linkable_url` (http(s) allowlist, ASCII-lowercased so
  `JAVASCRIPT:` etc. cannot slip through) and `open_original_button`
  (the anchor for http(s), empty otherwise).
- router.rs: story page uses `{open_original}` instead of the inline
  anchor; the `url` binding is gone.
- main.rs gist_html: citation excerpt links only when `is_linkable_url`,
  else renders as an unlinked blockquote quote.
http(s) stories render byte-identically (same anchor, same esc).

Sweep confirmed these were the only two story-URL link sites: the other
interpolated hrefs are /story/{id}, /feed?topic (url_encode), the search
pager (now url_encode), and the source-list URL shown as text in a span
(source URLs pass check_url at add). Feed cards link to /story/{id}, not
external URLs.

Tests: http_story_page_omits_link_for_non_http_url and
http_gist_citation_unlinked_for_non_http_url seed a `javascript:` story
(with a citation) and assert no "Open original", no `javascript:` href,
and the citation excerpt still renders unlinked. Both proven red by
mutating is_linkable_url to always-true; green after restore (render.rs
verified clean vs HEAD, no MUTATION-TEST residue).

Gates: fmt OK, clippy clean, 371 tests 0 fail (was 369), validate_build
ok (46 packets), check_packet full suite. Release binary needs a rebuild
to carry this fix (deploy still owner-gated).

## Mobile sheet: Open original also needed the scheme gate (2026-12-31, security)

Follow-up to the server-side story-URL scheme fix (58b86eb). The mobile
sheet renders the story client-side from /api/story via readerHtml
(35-sheet.js). Its "Open original" was `href="'+esc(d.url)+'"`: esc stops
attribute breakout but not the scheme, so a javascript:/data: feed URL
was still a live link in the sheet even after the server page was gated.

Fix: JS `isLinkableUrl` in 00-util.js (http(s) allowlist, lowercased,
mirrors the Rust is_linkable_url) and readerHtml now emits the anchor
only when isLinkableUrl(d.url); non-http stories keep Save/Listen/Full
page. The helper is a hoisted function declaration in the concatenated
IIFE, so 35-sheet.js can call it. Bundle syntax verified with
`node --check` on the concatenated src/js/*.js.

Same pass checked the other dynamic-JS surfaces: ask and research answers
render via textContent (35-sheet.js:114-115/132, 50-actions.js:129-130)
— safe; feed-discovery results render via esc() into data-url attributes
(50-actions.js:81), and those URLs pass check_url when the owner adds the
source; linkify is only used as linkify(esc(p)) (00-util.js:29), escaped
before URL matching, so a quote in a URL cannot break its href.

Test: ui_sheet_open_original_checks_url_scheme (bundle test, matching the
sheet-gesture pattern) pins the helper and the gate in the shipped bundle.

Gates: fmt OK, clippy clean, 372 tests 0 fail (was 371), validate_build
ok (46 packets), check_packet full suite. Release binary needs a rebuild
to carry the new bundle (deploy still owner-gated).

## Topic-feed pagination dropped the topic (2026-12-31, UX/correctness)

Found auditing pager links after the search-pager fix. /feed?topic=X
renders through topic_feed_html (render.rs), which used the shared
pager_html for Previous/Next. pager_html built bare /feed?page={n} with
no topic, so page 2 of a topic-filtered feed jumped to the unfiltered
full feed — the topic filter was silently lost on pagination.

Fix: pager_html now takes `topic: &str` and carries it percent-encoded
through both links (/feed?topic={enc}&page={n}); empty topic (the
unfiltered visit feed) yields the old /feed?page={n} unchanged. The topic
feed passes its topic; the main feed passes "". url_encode is the private
crate-root fn, already imported by router.rs, added to render.rs's crate
imports.

Test: http_topic_feed_pagination_keeps_the_topic seeds 25 substantive
stories (significance 10) in topic 'paginatopic' and asserts page 1's
Next link and page 2's Previous link both carry the topic. Note: the
stories must be sig>0 — feed_order_with drops all sig-0 stories once >=5
substantive exist (the fixture corpus supplies those), so a sig-0 seed
yields an empty topic feed and no pager at all (that was a false red at
first). Proven red by mutating pager_html to ignore the topic (the links
render but drop the topic); green after restore. Unit test
t31_pager_has_previous_and_next_and_sheet_traps_focus extended with a
topic case (percent-encoded & in the topic).

Gates: fmt OK, clippy clean, 373 tests 0 fail (was 372), validate_build
ok (46 packets), check_packet full suite. Release binary needs a rebuild
(deploy still owner-gated).

## Panic-path robustness: connection-slot leak + topic-adjust overflow (2026-12-31)

Found auditing the request path for panic safety (a panic in a handler is
the one way a std-only server can lose availability). Two fixes, both
carried over from the interrupted session and re-verified here.

1. Connection-slot leak (main.rs serve loop). Each accepted request
   incremented an `active` counter and the handler thread decremented it
   only after `router::handle` returned. A panicking handler skipped the
   decrement and leaked the slot forever; after MAX_CONNECTIONS (64)
   panics the server answers 503 to everyone — a slow-burn DoS on the
   LAN bind. Fix: an `ActiveGuard(Arc<AtomicUsize>)` whose Drop
   decrements. The guard is created after the slot is claimed and moved
   into the handler thread, and the closure references it explicitly
   (`drop(guard)`) so the move-capture is forced — without that, a `move`
   closure that never touches the guard would not capture it and the
   guard would drop in the accept loop instead. Drop runs during
   unwinding, so the counter is balanced on both the normal path and the
   panic path. Test
   `active_guard_reclaims_the_connection_slot_on_drop_and_on_panic`
   covers scope-exit drop and a panicking spawned thread; proven red by
   no-oping the Drop, green after restore.

2. `/api/topic/adjust` i64 overflow (router.rs). `cur + delta` with a
   client-supplied delta: debug builds panicked on overflow (killing the
   request thread and dropping the connection mid-request), release
   builds wrapped to a nonsensical value before the clamp. Fix:
   `cur.saturating_add(delta)` before `.clamp(-5, 5)`. Note the sum only
   overflows when cur>0, so the e2e case seeds weight 5 first, then adds
   `i64::MAX`. Extended
   `http_topic_weight_adjust_round_trips`; proven red against
   `cur + delta`, green after restore.

Self-review: re-read both diffs; the only other `active.fetch_*` sites
are the balanced claim/reject pair in the accept loop, and there is a
single `router::handle` call site. No mutation residue
(`grep MUTATION crates/` clean).

Gates: fmt OK, clippy -D warnings clean, 374 tests 0 fail (was 373),
validate_build ok (46 packets), check_packet full suite. Release binary
needs a rebuild to carry these (deploy still owner-gated).

## Preference topics are bounded at the API (2026-12-31, security/robustness)

Found auditing client-input surfaces after the overflow fix. The three
preference endpoints took unbounded strings: `/api/prefer`,
`/api/topic/adjust` and `/api/preference/remove` stored whatever `topic`
the client sent. The request body cap is ~1 MB and repeatable, so a
client could park arbitrarily large topics in `preferences` (and a diary
row per change), which the preferences page then renders. Not XSS (the
page escapes), but unbounded store growth and junk labels in the diary.

Fix: `MAX_PREFERENCE_TOPIC = 200` (main.rs, next to the source caps).
200 rather than the 60-char `MAX_SOURCE_TOPIC` because preference topics
name story topics, which feeds set and are only practically short. All
three endpoints now trim then validate via `preference_topic_ok`;
overlong and empty topics get a 400 with
`topic must be 1-200 characters`. Trim-then-validate also makes
`/api/topic/adjust` consistent with `/api/preference/remove`, which
already trimmed. The preferences form input carries the same bound as
`maxlength="200"` so the browser enforces it before submit.

Test `http_preference_topics_are_bounded_and_trimmed`: overlong topic
refused on all three endpoints, empty refused, the 200-char bound
accepted and learned, `"  padded  "` learns as `padded`, the overlong
topic never appears in stored preferences, and the input carries the
maxlength pin. Proven red by disabling the bound (always-true mutation);
the maxlength pin proven red by removing the attribute. Clippy forced
two `if_not_else` reflows and one doc backtick; all fixed.

Gates: fmt OK, clippy -D warnings clean, 375 tests 0 fail (was 374),
validate_build ok (46 packets), check_packet full suite. Release binary
needs a rebuild (deploy still owner-gated).

## Pagination offsets no longer overflow (2026-12-31, robustness)

Found sweeping for raw `* PAGE_SIZE` after the preference-bound work.
A `page` value that parses as usize but whose offset math overflows
panicked the request thread in debug builds and wrapped in release.
`/feed?page=1000000000000000000` (1e18) is the trigger: it parses, but
`(pg-1)*PAGE_SIZE` exceeds `usize::MAX`. Five sites fixed with
saturating arithmetic:

- visit.rs `visit_page_ids`: the visit-feed slice offset.
- render.rs `topic_feed_html`: the topic-feed slice offset and its
  `has_next` (`total > pg*PAGE_SIZE`).
- router.rs: the main-feed `has_next` and the search slice end
  (`start + SEARCH_PAGE_SIZE`; the search `start` was already
  saturating from G14).

Huge pages now serve the honest empty page (skip past the end) instead
of panicking or wrapping. `pager_html`'s `pg+1` Next link is unreachable
at overflow values because both callers compute `has_next` with
saturating math, so no change was needed there.

Test `http_huge_page_values_serve_empty_pages_without_overflow` hits
/feed, /feed?topic=world and /search?q=the with a huge page, asserts 200
on each, then a normal /feed?page=1. Proven red by reverting the
visit.rs fix (the /feed assertion fails); green after restore. Clippy
forced two doc backticks in the test comment; fixed.

Gates: fmt OK, clippy -D warnings clean, 376 tests 0 fail (was 375),
validate_build ok (46 packets), check_packet full suite. Release binary
needs a rebuild (deploy still owner-gated).

## Browser harvesting now goes through a rules-enforcing proxy (2026-12-31, security, R01 child)

Closed the gap the R01 status row itself named: "live proxy-backed
navigation not run (no rules-enforcing proxy component yet)."
Architecture §6 requires the browser adapter to go through a proxy applying
the same fetch rules, because headless chromium does its own DNS lookups and
follows redirects. Before, the allow-list and SSRF guard were checked once
against the target URL before launch; the browser could then cascade to a
non-allow-listed host or a private address through a redirect or subresource
and nothing stopped it. The `fetch.browser.proxy` key pointed at an external
proxy rainbow could not verify.

New `crates/rainbow-cli/src/proxy.rs` is a loopback-only (127.0.0.1) proxy:
- `browser_request_ok(entries, target)` is the single strict policy: parse
  (scheme/credentials/userinfo/localhost, no DNS), allow-list (host or
  subdomain) checked *before* any lookup so denials are hermetic, then the
  shared SSRF guard `resolve_public_target` fail-closed on private/loopback/
  link-local and pins the resolved public IP (no rebinding between check and
  connect).
- `BrowserProxy` binds an ephemeral 127.0.0.1 port, serves until stopped.
  `CONNECT` tunnels HTTPS to the pinned IP; absolute-form `GET`/`HEAD` over
  `http://` is forwarded (request line rewritten to origin-form). Mutating
  methods and anything else are refused by closing (harvesting is read-only,
  "submits nothing"). Bounded request lines (8 KB), 15 s IO timeout, panic-
  safe bidirectional pump that shuts both halves down so a stuck tunnel
  cannot pin a thread. The proxy never touches the database.

`browser_policy` now delegates to `browser_request_ok` (returns `()`); the
external-proxy requirement is gone. `browser_fetch` starts the built-in
proxy, points chromium at `--proxy-server=http://127.0.0.1:{port}`, and stops
it after the navigation. Removed `fetch.browser.proxy` from KNOWN_KEYS (an
external proxy would bypass rainbow's enforcement — the exact gap); a stray
key now fails `rainbow config` closed with a clear message, and the live
config never set it. `browser_log` (navigation audit) joined the retention
prune (`DELETE ... WHERE created < cutoff`) so it cannot grow without bound.
architecture.md §6 Browser/SSRF rewritten to describe the built-in proxy.

Evidence:
- `r01_browser_is_opt_in_isolated_and_no_fallback` rewritten: opt-in default
  off, allow-list denial, credentials refused, SSRF rejects an allow-listed
  private IP, localhost refused, non-http refused, subdomain matcher, and a
  hermetic allow (IP literal 93.184.216.34 resolves without DNS). Added an
  isolation assertion: a *public* host outside the allow-list (8.8.8.8) is
  refused — it passes the SSRF guard yet is still denied by the allow-list.
- `r01_proxy_enforces_allowlist_and_ssrf_per_request` (new): starts the real
  listener, raw `CONNECT`/`GET` to non-allow-listed and private hosts get 403,
  a `POST` never leaves the proxy. Hermetic (denials precede any connect).
- Mutation-proven: disabling the allow-list check turns the 8.8.8.8 assertion
  red; stubbing the SSRF guard turns the 127.0.0.1 assertion red. Both
  restored, zero residue.
- Live e2e in a temp home (release binary): `browse https://example.com/`
  with `fetch.browser.allow = "example.com"` returned the rendered DOM
  through the proxy and logged `browser_log ok=1`; `browse
  https://www.rust-lang.org/` (not allow-listed) was refused cleanly with
  exit 1, no browser launched, no log row. Chromium headless runs without
  `--no-sandbox` here.

Self-review findings (recorded, not changed): `origin_form` drops a query on
a path-less URL, but chromium always sends a path, so it is unreachable and
an untested-code change adds risk; CONNECT ports are not restricted to
80/443 because the allow-list + public-IP pin is the real boundary and a port
check would break legitimate 8443 sites for negligible gain. The upstream
(`up`) stream has no explicit read timeout but is bounded by the browser-side
15 s timeout and chromium's `--virtual-time-budget=15000`. Proxy *denial*
audit logging is deferred (a follow-up task): keeping the proxy DB-free avoids
test pollution and connection-thread lifecycle complexity; top-level
navigations are still logged by `browser_fetch`.

Gates: fmt OK, clippy -D warnings clean, 377 tests 0 fail (was 376),
validate_build ok (46 packets), check_packet full suite. Release binary
rebuilt with the change (deploy still owner-gated).

## Proxy denials are audited (2026-12-31, security, R01 child follow-up)

Closed the follow-up the proxy packet itself named: the built-in proxy
enforced the allow-list/SSRF rules per request but recorded nothing, so a
blocked redirect or subresource was invisible. The proxy now keeps a shared,
bounded denial sink (`Denials = Arc<Mutex<Vec<String>>>`, `MAX_DENIALS = 32`):
every refusal — off-list or private target on `CONNECT`/absolute-form
`GET`/`HEAD`, and any mutating method or other refused form — appends its
target. `BrowserProxy::denials()` drains it; `browser_fetch` drains once the
browser exits and writes the targets into `browser_log` as ok=0 rows
(`log_browser_denials`), under the same retention prune as every other row.
The proxy itself stays database-free, so hermetic tests never touch a DB and
no connection thread outlives its navigation. Policy-level refusals (the
target fails `browser_policy` before the proxy even starts) remain unlogged,
per the standing R01 invariant that a denied navigation is never attempted or
logged; the sink is bounded so a page hammering off-list hosts cannot inflate
memory or the audit log.

Evidence:
- `r01_proxy_enforces_allowlist_and_ssrf_per_request` extended: after the
  four raw refusals it asserts the sink holds each attempted target (the
  off-list CONNECT authority, the private CONNECT, the off-list GET, the
  mutating POST) and that a second drain is empty.
- `r01_proxy_denial_audit_is_bounded` (new): MAX_DENIALS+8 off-list CONNECTs
  record exactly MAX_DENIALS.
- `r01_browser_denials_are_logged_as_failed_rows` (new): the drain persists
  as ok=0 browser_log rows in order; an empty drain writes nothing.
- Mutation-proven: disabling the tunnel's `record_denial` reddens the
  enforcement test (the CONNECT target is missing from the sink). Restored,
  zero residue.
- Live temp-home e2e (release binary): a clean `browse
  https://example.com/` (allow=example.com) returned the DOM and logged ok=1
  plus 8 real denials — the chromium binary's own background calls
  (clients2/update/accounts/www.google.com) refused by the proxy and audited,
  which is exactly the visibility this follow-up was for. An off-list
  `browse https://www.rust-lang.org/` still exits 1 with no browser launched
  and no new log row (policy-level refusal stays unlogged by design).

Self-review: the sink is drained exactly once, after the browser process has
exited, so no connection thread can append after the drain; a poisoned mutex
yields an empty drain (fail-open on the audit, never on enforcement — the
denial itself already happened). The cap is per-proxy (per-navigation), which
matches the lifecycle. No schema change: denial rows reuse `browser_log`,
already pruned by retention.

Gates: fmt OK, clippy -D warnings clean, 379 tests 0 fail (was 377),
validate_build ok (46 packets), check_packet full suite. Release binary
rebuilt with the change (deploy still owner-gated).

## Concurrent intake is covered, and the session's audits (2026-12-31)

Self-found gap: the server is thread-per-connection with a 64-connection cap
(503 when full, `MAX_CONNECTIONS`) and per-request SQLite connections, but no
test exercised concurrency. New e2e
`http_concurrent_requests_are_served_and_intake_is_capped` (tests/http.rs):
8 concurrent `/feed` reads plus 4 concurrent idempotent `/api/save` writes
all return 200 over real sockets; then connections holding a partial request
line (handler blocks on its bounded read) exhaust the slots and a probe
request is shed with 503. The hold-and-probe loop finds the cap whatever its
size, so the test pins the behaviour, not the constant. Mutation-proven:
raising the cap threshold (`MAX_CONNECTIONS * 1000`) reddens the 503
assertion; restored, zero residue. Gates: fmt, clippy -D warnings, 380 tests
0 fail (was 379), validate_build ok, check_packet.

Same session, audits with no code change needed:
- Rendering pipeline (committed cca3db5): every untrusted-data path escapes
  (bodies via plain_text+esc, model panels via esc/esc_md, client JS via
  textContent/esc); server `esc()` omits the apostrophe but no single-quoted
  attribute interpolates escaped values. No XSS found.
- Session tokens: 16 bytes from /dev/urandom, hex, fail-closed when the
  source is unavailable, stored hashed, one-time pairing codes, rate-limited.
  Sound.
- `/api/trends` is the L03 API surface the brief asks for (trends/anomalies),
  not dead code, even though the bundled UI does not call it.
- Listen uses the browser's own speechSynthesis with resume, so it is honest
  without server TTS (E03 stays deferred).
- Ops verification on the current release binary: `smoke_clean.sh` passed
  (init x2, sources, doctor, serve 200, backup/restore); `perf_scale_check.sh`
  at 5,000 stories matches earlier numbers (/feed 5.5 ms, /feed?page=2 3.3,
  /story 3.3, /api/story 3.4, all inside the 10 ms budget; the 88.7 ms figure
  is the one-time first-visit head build). Live service read-only check:
  healthz ok, unit active, 2464 stories, 0 queued/leased jobs, 0 browser_log
  rows (browser harvesting has not fired live). Deploy still owner-gated.

## HEAD semantics are covered (2026-12-31, testing)

Self-found gap: `respond_with_extra` answers HEAD with the same status and
Content-Length as GET but skips the body (the `head_only()` check), which is
correct HTTP, but no test exercised it. New e2e
`http_head_requests_answer_headers_without_a_body`: HEAD on /feed,
/story/{id} and an asset returns 200, an empty body and a Content-Length,
plus a GET sanity check that those routes really do carry bodies (so HEAD is
not silently empty because a route is broken). Mutation-proven: making HEAD
carry a body reddens the empty-body assertion; restored, zero residue.
Clippy forced `assert_ne!` over `assert!(!...is_empty())`. Gates: fmt, clippy
-D warnings, 381 tests 0 fail (was 380), validate_build ok, check_packet.

## Error paths are covered (2026-12-31, testing)

Self-found gap: the router's error contract was untested. New e2e
`http_error_paths_are_honest`: an unknown GET route returns the 404
not-found page, an unknown `/api/` route returns 404 JSON, a `PUT` (neither
read nor mutate) returns 405, and garbage TCP input (`\r\n\r\n`, no request
line) returns 400 — all over real sockets, none a crash or a hang.
Mutation-proven: flipping the 405 fallback to 200 reddens the PUT assertion;
restored, zero residue. Gates: fmt, clippy -D warnings, 382 tests 0 fail
(was 381), validate_build ok, check_packet.

## The LAN pairing gate is covered (2026-12-31, testing, security)

Self-found gap: every HTTP test connected over loopback, where the `/media/`
peer check is bypassed by design (`peer_local`), so the owner's actual phone
scenario — an off-loopback peer refused without a session cookie, served with
one — had no behavioral coverage. New e2e
`http_media_requires_pairing_from_a_non_local_peer`: finds a private
non-loopback IPv4 (`private_ipv4`, preferring a physical interface over a
docker/bridge address; skips cleanly when there is none or ffmpeg is absent),
binds the server to it, imports a licensed fixture still, then asserts 403
without a cookie and 200 after redeeming a one-time pairing code for the
session cookie. Two small helpers (`lan_req`, `redeem_pairing_cookie`) keep
the test under the line limit; `req()` stays loopback-only. Mutation-proven:
disabling the pairing gate reddens the 403 assertion — the unpaired peer gets
the image body instead. Gates: fmt, clippy -D warnings, 383 tests 0 fail
(was 382), validate_build ok, check_packet.

## The proxy's parsers are fuzz-covered (2026-12-31, testing, security)

Self-found gap: `parse_http_target` is the first gate every browser request
passes (scheme/credentials/userinfo/localhost/host:port, before any DNS), but
it was not in the deterministic fuzz suite that hammers the feed parsers. New
`g27_url_and_proxy_policy_survive_deterministic_fuzz` feeds 400 hostile
targets — brackets, userinfo, bad ports, control bytes, invalid UTF-8 — through
`parse_http_target`, `host_allowed` and `browser_request_ok`. Asserts: no
panic; a parsed host is never empty, a parsed port never zero, userinfo never
survives; and a target that does not match the allow-list is always refused
before any lookup. The allow entry ("fuzz.invalid.never.matches") uses letters
the fuzz pool cannot spell, so the loop is hermetic (no DNS). Gates: fmt,
clippy -D warnings, 384 tests 0 fail (was 383), validate_build ok,
check_packet.

## Attr-residue stripping is fuzz-covered (2026-12-31, testing)

Self-found gap: `strip_attr_residue` runs over untrusted story bodies and
slices at computed byte offsets (attribute name ends, quote runs, `/>`
closers), but the chain had no fuzz coverage against multibyte junk. New
`g27_attr_residue_stripping_is_panic_free_on_multibyte_junk` feeds 400 inputs
mixing attribute punctuation (`src="`, `alt=`, `data-x=`, `/>`) with 2-, 3-
and 4-byte UTF-8 sequences (whose continuation bytes could be mistaken for
ASCII if an offset were ever computed wrong) through `strip_attr_residue` and
the chained `readable_body`. Asserts no panic and output never grows. The
chain is char-boundary safe by construction (ASCII-only advances), and the
fuzz confirms it. Gates: fmt, clippy -D warnings, 385 tests 0 fail (was 384),
validate_build ok, check_packet.

## The scheduler tick is a testable unit (2026-12-31, simplify, testing)

Self-found gap: the whole scheduler tick body lived inline in the
`spawn_scheduler` thread loop, so its wiring — run due jobs, then upkeep,
retention and derived bounding, then queue top-ups, then honest telemetry —
had no direct coverage. A reordered or dropped call would have stayed green.
Extracted `scheduler_pass(conn, now_ts) -> String` with the identical order
and the identical telemetry format; the thread loop is now ingest, open_db,
print the pass. One deliberate improvement: the article-drain config is read
per pass instead of once at spawn, so an owner config edit takes effect on
the next tick.

New `g28_scheduler_pass_wires_jobs_retention_and_telemetry` (tests/jobs.rs):
in-memory DB, no config file (defaults: 30-day retention, articles off), no
model (extractive gists), last_report pinned so no private report touches
the disk. Seeds four stories sharing title terms with their bodies (the
extractive guard refuses to invent a gist otherwise), queues two gist jobs
up front, runs one pass, then asserts both gists were written, both jobs
committed, the 40-day-old story was pruned, the un-queued third story was
picked up by the pass's own top-up, and the telemetry line reports
jobs=2/auto_pruned=1/gist_jobs=1. Mutation-proven three ways: disabling the
job drain, the retention call and the gist top-up each redden a distinct
assertion; restored, zero residue. Gates: fmt, clippy -D warnings, 386 tests
0 fail (was 385), validate_build ok, check_packet.

## The operator commands are covered (2026-12-31, testing, ops)

Self-found gap: `rainbow doctor` and `rainbow validate` are the
operator's first-response commands when something looks wrong, but neither
had binary-level coverage. New e2e
`cli_doctor_and_validate_report_honestly` on a temp home: doctor reports the
honest shape (story/source counts, schema version, the default scheduler
line `on/600/0`, `model_tasks=none (extractive)` when no model is
configured, free disk, and the ok line), and validate accepts the config
`init` writes. Appending an unknown key makes validate exit 2 and name the
key (TOML-scoped, so `retention.bogus.key` when appended inside the last
table), while doctor keeps answering and just flags `config_unknown=`.
Mutation-proven: dropping validate's exit(2) reddens the test; restored,
zero residue. Gates: fmt, clippy -D warnings, 387 tests 0 fail (was 386),
validate_build ok, check_packet.

## Health joins the operator-command coverage (2026-12-31, testing, ops)

Follow-up the same day: `rainbow health` — the telemetry command the
scheduler tick also logs — was still uncovered, so the doctor/validate test
was renamed `cli_operator_commands_report_honestly` and extended. On a
fresh home health reports its lines honestly (stories, sources_healthy,
jobs queued/backing_off/leased, disk, `newest_backup=never`,
`model_endpoint=not-configured`, and its issue verdict), and the exit
convention is pinned by invariant rather than a hardcoded code: an
`[error]` line means a non-zero exit, warnings alone stay 0. (A fresh home
does carry a genuine feed error — the synthetic welcome stories are old —
which is exactly what the invariant catches.) Mutation-proven: swallowing
health's error exit reddens the test; restored, zero residue. Gates: fmt,
clippy -D warnings, 387 tests 0 fail, validate_build ok, check_packet.

## media import matches its own usage (2026-12-31, fix, security testing)

Self-found while pinning the media-import SSRF guard: the usage line
documents `[credit] [alt]` as optional and the code reads them with
`args.get(3)`/`args.get(4)`, but the arg-count gate required 4 args, so
`rainbow media import <id> <url>` died on the usage error instead of
importing. Gate relaxed from `< 4` to `< 3`; every doc in the repo already
described the optional contract, so this aligns code with documentation
rather than changing behaviour anyone relies on.

New e2e `cli_media_import_refuses_private_and_metadata_urls`: loopback,
private (192.168/10), link-local (169.254.169.254, the cloud-metadata
address) and CGNAT (100.64) URLs are all refused with "media URL refused"
before any download — literal IPs, so the loop is hermetic even offline —
and a three-arg local fixture import succeeds end to end (re-encodes to
800x450; skips cleanly without ffmpeg). The refusal calls carry a credit
arg so the usage gate can never interfere: the loop pins the SSRF guard
alone, the three-arg case pins the gate fix alone. Mutation-proven both
ways: restoring the `< 4` gate reddens the three-arg case, dropping the
guard reddens the refusal loop; restored, zero residue. Gates: fmt, clippy
-D warnings, 388 tests 0 fail (was 387), validate_build ok, check_packet.

## HEAD on media is pinned (2026-12-31, testing)

Self-found gap: the HEAD test covered /feed, /story/{id} and /assets but
not /media/, where the body-skip is a per-connection `head_only()` check
inside the streaming branch (a different code path from the shared
`respond_with_extra` HEAD handling). x02, which already imports both
fixtures, now asserts HEAD /media/2 keeps the status, the video/mp4
content type and Content-Length with an empty body, so a browser or link
checker probing the asset before downloading it gets the honest headers.
Mutation-proven: making the media handler ignore `head_only()` reddens the
empty-body assertion; restored, zero residue. Gates: fmt, clippy -D
warnings, 388 tests 0 fail, validate_build ok, check_packet.

## Media byte ranges (2026-12-31, feature, G39)

Self-found UX gap: `/media/` served the whole file for every GET, so
seeking in a `<video>` element re-downloaded from the start. Browsers ask
for byte ranges; the route ignored the header.

`parse_byte_range` (main.rs, pure) classifies the header per RFC 9110:
`Whole` for absent/malformed/multipart (ignored per the RFC), `Span(start,
end)` inclusive for plain/open-ended/suffix ranges with the end clamped to
the resource, `Unsatisfiable` for start at or past the end, reversed spans,
zero suffixes and empty resources. The media branch answers 206 with
`Content-Range`/`Content-Length` and streams just the span via the new
`stream_bounded` helper (seek + bounded chunks, broken-pipe safe); 416 gets
`bytes */len` and no body; 200 now advertises `Accept-Ranges: bytes`. The
pairing gate, the path guard and the head-only skip are untouched, and the
416/206 headers interpolate only parsed numbers.

Pinned twice: `g39_byte_range_parsing_is_honest` (unit, every shape) and
x02's `assert_media_ranges` (e2e, byte-exact over the fixture clip through
a new raw-socket helper, since `req()` is lossy for binary bodies).
Mutation-proven twice: ignoring the Range header reddens the 206 assertion;
an off-by-one in the span length reddens the byte-exact assertion; restored,
zero residue. Gates: fmt, clippy -D warnings, 389 tests 0 fail (was 388),
validate_build ok, check_packet.

## serve names unknown config keys at startup (2026-12-31, ops)

Self-found gap: `rainbow validate` and `rainbow doctor` both report unknown
config keys, but `serve` ignored them silently. A typo in the owner's
config (say `retention.story_dayz`) therefore disabled the intent with no
signal anywhere on the running feed. serve now parses config.toml at
startup and warns each unknown key in the journal - non-fatal, because a
typo must not take a running feed down, and the message points at
`rainbow validate`.

New e2e `serve_warns_about_unknown_config_keys_at_startup`: spawn serve
with a typo'd config (healthz still answers, so the feed kept serving, and
the stderr journal names the key), then with the same config cleaned (no
warning at all). Mutation-proven: dropping the warning loop reddens the
test; restored, zero residue. Gates: fmt, clippy -D warnings, 390 tests 0
fail (was 389), validate_build ok, check_packet.

## Architecture doc rewritten to describe the real system (2026-12-31, docs)

Self-found while reviewing the whole system: `docs/architecture.md` had drifted
far from the implementation. It claimed a Tokio/axum stack, UUIDv7 ids, sealed
feed pages with feed handles, job dedupe keys/priorities/dead-letter states, a
JSON error envelope with request ids, Ollama/remote providers, `cargo deny` in
CI, and a dozen other things the code never had. For a public repo this is
worse than stale: it misrepresents the system. Rewrote it (rewrite, not
append) to describe only what is pinned by code and tests, with a §11
"deliberately not built" list so the gaps are honest rather than hidden.

Every claim was re-verified against the source before it went in, and four
were caught wrong during self-review and fixed: the prune cascade (keeps
`story_revisions` on purpose, I had said it deletes them), the `maintain`
command (takes explicit subcommands, not a bare "run now"), the error bodies
(mixed plain-text/JSON, not uniform), and the fetch caps (curl `--max-filesize`
1 MB / `--max-time` / 3 hops; `Accept-Encoding: identity` means there is no
decompression surface to cap). Also documented two real facts the old doc
missed: fetching delegates to a `curl` subprocess (no Rust HTTP client among
the three deps), and `listen_cache` is a lazily-created table outside the main
SCHEMA.

Two genuine gaps the audit surfaced are now open tasks in
`docs/build/improvements.md`: honor robots.txt (the fetch path ignores it
entirely) and add `cargo audit` to CI. Docs-only change; no code touched.
Gates: fmt, clippy -D warnings, 390 tests 0 fail, validate_build ok,
check_packet.

## robots.txt honoured where we crawl (2026-12-31, etiquette, self-found)

Built the first of the two gaps the architecture-doc audit surfaced. New
`rainbow-fetch::robots` (RFC 9309): parses the `*`/rainbow user-agent groups,
matches Disallow/Allow with `*` and `$` wildcards (longest match wins, Allow
wins ties), and gates the two places Rainbow crawls a page it was not
explicitly offered - opt-in article fetch (`fetch_article_text`) and source
discovery (`discover_source_feeds`) - before any request. A disallowed path is
refused and the refusal is recorded (article error column / discovery error),
so the owner can see why a full text is missing. Subscribed feeds are an
explicit offer and skip the check.

Deliberate, documented choices: fail open (unreachable/missing robots.txt
allows, like every reputable crawler - robots is publisher preference, not a
security boundary; the SSRF guard is the boundary and still fails closed), one
cached fetch per host per day, malformed lines skipped.

Pinned by 12 unit tests in the module (parser groups, wildcard/anchor
matching, fail-open on unresolvable and private hosts, seeded disallow) plus
an e2e (`robots_txt_gates_article_fetch_and_discovery`) that seeds the cache
for a TEST-NET-3 host and proves both chokepoints refuse before fetching. The
Open task had proposed fail-closed parsing and a hostile-server e2e; both were
revised: fail-open is the RFC-aligned behaviour, and because the SSRF guard
refuses to fetch robots.txt from a private host, a local hostile server can
never serve it - the seeded-cache test is the honest offline proof.
Mutation-proven three ways: no-match-allows reddens 3 unit tests, fail-open
reddens 3, and removing the article gate reddens the e2e (after its 20 s
network timeout); restored, zero residue. architecture.md §6 updated and the
§11 "not built" entry removed. Gates: fmt, clippy -D warnings, 403 tests 0
fail (was 390), validate_build ok, check_packet.

## Supply chain: cargo audit in CI, and a live vulnerability it caught (2026-12-31)

Built the second gap the architecture-doc audit surfaced. Installed
cargo-audit 0.23.0 (crates.io, `--locked`) to verify the task before wiring
it, and the audit immediately caught a real issue: RUSTSEC-2026-0459 /
CVE-2026-119375 (medium) against libsqlite3-sys 0.30.1 - uninitialized WAL
page-cache memory could be disclosed to readers, and Rainbow bundles SQLite
and runs WAL, exactly the affected configuration. Upgraded rusqlite
0.32 -> 0.41 (libsqlite3-sys 0.39.1, bundled SQLite now 3.54.1). Zero API
breakage: the workspace compiles unchanged, the dependency tree shrank
62 -> 49, and `cargo audit` exits 0. Added a "Supply-chain audit" step to
.github/workflows/ci.yml (`cargo install cargo-audit --locked; cargo
audit`) so the check runs on every push/PR. ADR appended to
docs/decisions.md; architecture.md §11 "not built" entry removed.

Evidence: cargo audit clean; fmt; clippy -D warnings; 403 tests 0 fail;
validate_build ok; check_packet; temp-home live smoke - init seeded 12
stories, health ran, backup + drill round-tripped them, WAL confirmed (the
system sqlite3 CLI is 3.45.1; Rainbow's bundled engine is 3.54.1, verified
from the libsqlite3-sys source). Note: cargo-audit now lives in
~/.cargo/bin on the host as a dev tool; no service was touched.

## Rate limits on the expensive endpoints (2026-12-31, security, self-found)

Security review after the robots.txt and cargo-audit packets: the live bind
is 0.0.0.0 (phone access), and three expensive endpoints were unthrottled -
`/api/ask` (full corpus scan, may call the model and spend the shared daily
budget), `/api/research` (enqueues a model job per POST), and
`/api/sources/discover` (outbound fetch per request, 20 s timeout). A
hammering client could degrade feed latency or exhaust the budget meant for
legitimate nightly jobs. The panic-surface sweep that preceded this found
nothing: zero unwrap/expect/panic in non-test code (one provably-safe
`unreachable!` in a dead-code seam), and query-string handling is defensive.

The pairing limiter generalised to `window_rate_allowed(state, now_ts,
limit)` (fixed 60 s window, per process; limit 0 = off) and now gates ask
(20/min), research (20/min) and discover (6/min); `/api/pair` keeps its
10/min unchanged. Over the window is a 429 with a JSON error. Gates sit
before the expensive work (ask: after question-length validation, before
the scan; research: before the story lookup; discover: before the fetch).
researchSheet now shows a refused POST's error immediately instead of
polling 25 s and claiming "no research result" for a job that never queued;
ask and discover already surfaced `error` fields.

Why process-global and not per-IP/per-connection: per-connection resets on
reconnect (curl-per-request passes freely), a per-IP map needs eviction and
bounds for marginal gain at single-user LAN scale; the global window holds
across reconnects and matches the existing pairing pattern. Recorded as an
ADR (docs/decisions.md): abuse mitigation, not a ranking change - no story
order changes; limits are constants, tunable if a legitimate user ever hits
one. T06 (mutation auth) remains the open owner decision; rate limits are
complementary, not a substitute.

Evidence: unit tests (boundary, per-endpoint independence, limit-0), bundle
test for the researchSheet fix, smoke_clean.sh now pins all three 429 paths
over HTTP on a temp home (first request passes, limit+1 gets 429; ask/research
use fast paths, discover hits the SSRF guard with a loopback URL - no
network). Mutation-proven twice: `count >= limit` -> `count > limit` reddens
the unit test; removing the ask gate reddens the hammer (22x200 instead of
20x200+429); restored, zero residue. architecture.md access section updated.
Gates: fmt, clippy -D warnings, 404 tests 0 fail (was 403), validate_build
ok, check_packet, smoke_clean ok.

## Robots fuzz + live-service ops check (2026-12-31)

Tests: the robots.txt parser joined the G27 deterministic fuzz (it reads
publisher-controlled text; the matcher slices on find/split offsets). Pool
extended with `*`, `$`, `.`; one-rule-per-line bound asserted; hostile
fixtures (glob anchors, unicode patterns, 500-line floods, empty values,
typos, colon-less lines) decided against multibyte paths; the unicode fuzz
runs the same calls with CJK/case-fold characters. Mutation-proven: the glob
slice shifted two bytes short reddens with "start byte index 6 is not a char
boundary; it is inside 開". Restored, zero residue. Gates: fmt, clippy
-D warnings, 404 tests 0 fail, validate_build, check_packet. No behaviour
change (test-only); no ADR needed.

Ops check (read-only, no service touched): live service healthy after 7 h
(28 MB RSS, /healthz 200 in 5.5 ms), 2505 stories, 0 queued/0 leased, 64
sources, but 33 failed jobs - 27 from 2026-12-30 (already triaged) and 6
from today (02:29-05:08: 1 cluster, 3 comparison, 2 summary), all with
attempts exhausted and empty last_error (the live binary predates error
recording). Findings: (1) today's summary budget hit exactly the 500 cap
(budget_claims day 20818 = 2026-12-31), and the live binary predates S02 -
its summary jobs fail on exhaustion instead of keeping the extractive gist
HEAD falls back to; (2) the comparison/cluster failures are not budget-
related and are undiagnosable on the old binary because it records no
last_error - HEAD adds that plus per-kind leases and retry backoff, so a
deploy makes the next failure readable. The live DB is on the pre-v7 schema
(stories still carries full_text, no gist column) - full version skew, as
documented. Deploy (cargo build --release && systemctl --user restart
rainbow) closes the gap and is owner-gated; nothing was restarted.

## Dependency trim: rusqlite without the wasm backend (2026-12-31)

rusqlite 0.41's default features include `ffi-sqlite-wasm-rs` (a wasm FFI
backend) - dead weight on a Linux server. Both manifests now use
`default-features = false` with `bundled` (+ `backup` for rainbow-cli, the
backup API) and keep `cache` (rusqlite's statement cache; repeated queries
earn it). Lock tree 49 -> 45 crates: sqlite-wasm-rs, rsqlite-vfs and
thiserror left; cargo audit stays exit 0 with a smaller surface. Zero code
change, zero API surface change (the core API never needed the defaults).

Evidence: fmt, clippy -D warnings, 404 tests 0 fail, validate_build,
check_packet, temp-home smoke (init seeded 12 stories, backup verified,
drill restored, health ran), and a release-build smoke (the owner deploys
the release binary: init, sources install, backup and drill all pass with
the trimmed features; binary still 4.1M). The 2026-12-31 SQLite ADR's
"49 deps" stays as written (decisions.md is append-only history); this
entry records the trim.

## Request-parser fuzz seam (2026-12-31, tests, self-found)

The parser audit sweep continued after the robots fuzz: parse_request (the
first code touching network bytes) had no direct tests. It is now split
into a thin socket wrapper and `parse_request_from<R: BufRead>` - a
mechanical refactor, no behaviour change - and the G27 suite fuzzes it
through the seam with raw bytes: 400 random mixes (terminators, colons,
digits, header names, NUL/high bytes) with property asserts, plus
deterministic shapes for every boundary (empty input, minimal request,
missing target, colon-less header, header flood at/past the cap, over-long
request line, over-cap Content-Length with a real body behind it, garbage
Content-Length, Transfer-Encoding refusal, EOF mid-header/mid-body).
Mutation-proven twice (header cap, body cap); restored, zero residue.
Audited alongside and found already safe: parse_byte_range (fully pinned
by g39), cookie parsing (hashed comparison), /api/seen (.take(200) bound),
read_limited_line (bounded, EOF-safe). Gates: fmt, clippy -D warnings, 405
tests 0 fail (was 404), validate_build, check_packet.

## Privacy sweep: home LAN IP sanitized; pushed history needs an owner call (2026-12-31)

The Host-header audit turned up a privacy leak: the owner's real home LAN IP
appeared in three test lines (auth.rs, misc.rs x2) and four handoff lines -
and, worse, in commits already pushed to the public GitHub remote (the local
branch is 177 commits ahead, but origin/main contains it, e.g. a262ecb,
8ce6078, e722280). The standing rule is that this IP never appears.

Done this session: the tree is clean (tests now use the generic 192.168.1.50
literal, which is_local_host accepts identically; handoff lines redacted);
`scripts/check_public.sh` scans tracked files for home paths, private-key
material and token shapes (built in, safe to publish) plus site-specific
patterns from the gitignored `public-scan-deny` file (which holds the IP
regex); wired into check_packet.sh (so every packet gate runs it) and CI.
Proven by planting the IP in the handoff and watching the scan fail, then
restore. No home-path or username leaks exist in tracked files.

NOT done, owner-gated: the pushed history still contains the IP. Removing it
means git filter-repo/BFG + force-push - destructive, hard to undo, and any
existing clone/mirror keeps a copy. Recorded as item 7 in
`docs/owner-decisions-2026-12-30.md` with a recommendation to accept (an
RFC1918 address is not routable from the internet; what leaks is the home
subnet and one host) unless the owner wants the history clean. Agents will
not rewrite history or push without an explicit instruction. Everything else
in this session proceeded as normal. Gates: fmt, clippy -D warnings, 405
tests 0 fail, validate_build, check_packet (now including the scan).

## Lite loads where bodies are never read (2026-12-31, perf, self-found)

Audit of the read paths found two callers loading every article body
without needing one: `/api/trends` (detect_trends reads only topic and
source) and `rainbow ranking compare` (ids only, after the full feed_order
pass). Both now use the T20 lite loader; `load_stories_control` keeps its
feed_order pass over lite rows (feed_order reads only significance,
published, id, topic, so the ranking is identical), and the dead
full-body `load_stories_learned` wrapper was removed. The remaining
`load_stories` callers genuinely need bodies: the search term-scan
fallback and reindex. On the live DB that is ~2500 body reads per trends
request saved. Gates: fmt, clippy -D warnings, 405 tests 0 fail,
validate_build, check_packet, temp-home trends smoke.

## T34 continues: the CLI command surface is its own module (2026-12-31)

Continuing the paused T34 seam, the 30 operator-facing `cmd_*` functions
moved from main.rs into `crates/rainbow-cli/src/commands.rs`, in three
gated batches (backup family, ops/eval family, the rest). Pure moves:
a set-compare of top-level functions shows 287 before and 257 + 30 after,
none lost, none duplicated, all 30 `cmd_*` in the new module. Two small
support changes: `out_line` gained `#[macro_export]` (macro_rules were
not importable from child modules) and `redact_secret` is now imported
from rainbow_config where it lives (the one test user imports it
explicitly). main.rs is 7341 lines: dispatch, serve loop, scheduler and
worker threads, and the helpers the HTTP layer shares (ask, reindex,
seed, scout_*, set_preference, ...). The remaining T34 bulk (the handle
entry, the job queue, the render layer) still wants the store/context
seam described in the 2026-12-30 entry. Gates: fmt, clippy -D warnings,
405 tests 0 fail, validate_build, check_packet, temp-home smokes
(init/backup/drill/export/budget/sources/ranking compare).

## T34 continues: the render layer joins render.rs (2026-12-31)

The 16 `*_html` page builders moved from main.rs into the existing
render.rs presentation seam (feed cards, catch-up, page shell), so all
HTML building now lives in one module. Pure moves, proven by set-compare:
280 top-level functions before, 241 (main) + 39 (render) after, none lost,
duplicated or orphaned. The root `pub(crate) use render::{...}` re-export
grew with the moved names so router.rs and the tests keep resolving them;
`EvidencePassage` became pub(crate); the cfg(test)-only timeline_html is
imported directly by its two test users. Unused root imports
(ui_defaults_from, esc_md, figures_from) and the now-unneeded
is_linkable_url/worth_it_html re-exports were removed; the tests that
need those names import them from where they live. main.rs is ~6800
lines. Remaining T34 bulk (handle entry, job queue internals,
maintenance_tick, the data helpers render calls) still wants the
store/context seam. Gates: fmt, clippy -D warnings, 405 tests 0 fail,
validate_build, check_packet, temp-home page smoke (six pages 200).

## T34 continues: health diagnostics get their own module (2026-12-31)

The detection pass behind `rainbow health` and the scheduler's weekly
journal line moved from main.rs into `crates/rainbow-cli/src/health.rs`:
`health_checks`, the ten `health_*_issues`/`health_budget_line` detectors
and the `HealthIssue` type (pub(crate), fields pub(crate) so the tests
can read them). Pure moves, set-compare proof: 310 functions across the
four CLI modules before and after, none lost, duplicated or orphaned.
The scheduler and tests keep resolving `health_checks` via a root
re-export; tests/jobs.rs and tests/misc.rs import `health_budget_line`
and `health_backup_issues`/`health_retention_issues` from `crate::health`;
commands.rs imports `health_budget_line` the same way. Live perf spot
check while at it (read-only): /feed 16-21 ms, home 21 ms, healthz 10 ms
on the live service. Gates: fmt, clippy -D warnings, 405 tests 0 fail,
validate_build, check_packet, temp-home health smoke.

## Ask-scope eval + the T34 seam judgment (2026-12-31)

Ask scope (open owner decision): evaluated read-only on a throwaway copy
of the live corpus - 80 deterministically sampled substantial stories, two
synthetic question variants each, extractive ask path. Title questions hit
the source story 93% of the time (title+body-fragment questions 98%), and
3 of the 4 misses still cite the source story as related. Eval doc:
`docs/eval-ask-scope-2026-12-31.md`; recommendation is to keep the global
ask. The improvements.md item is rewritten with the result; the owner still
confirms.

T34 seam judgment: the remaining main.rs bulk (handle entry, job queue,
maintenance_tick, ask/research/comparison orchestration, the analysis
helpers) stays in rainbow-cli. `docs/architecture.md` §1 says the stub
crates are "deliberate thin seams, kept near-empty until a split earns
them. A crate stays empty rather than holding code in the wrong place,"
and no split earns them yet: the handlers already take `&Connection`
explicitly, per-request `open_db()` is a deliberate decision, and moving
the coupled core into rainbow-server/-engine would be splitting for the
sake of splitting. This session's T34 steps stayed inside rainbow-cli
(commands.rs, health.rs, render.rs seams; main.rs 10.8k -> 6.4k lines
across the two days). If a future need appears (a second binary reusing
the engine, independent testability of the job pipeline), the seam design
starts from `run_one_job(conn, owner, now)` and the handlers' existing
explicit-connection signatures.

## Two more lite loads (2026-12-31, perf, self-found)

Follow-up to the trends fix: `cluster_candidates` (pairs compare title
tokens only) and `frozen_day_check` (the experiment yardstick runs
feed_order over ranking fields only) loaded every full body without
reading one. Field-usage scans show zero body references; both now use
the lite loader. The remaining full-body loads (ask haystack, reindex
embeddings, search fallback) genuinely need bodies. Live bodies total
2.2 MB across 2546 stories, so this is tidy-up, not a latency fix. Gates:
fmt, clippy -D warnings, 405 tests 0 fail, validate_build, check_packet.

## Semantic dates on story bylines and feed cards (2026-12-31, UI/a11y)

Design pass on the rendered pages found the byline date and card meta
dates were plain text. Both now wrap the friendly visible date in
`<time datetime="YYYY-MM-DD">` (new `iso_day` in render.rs; UTC day,
matching `relative_time`; empty timestamp keeps the plain span).
Story pages and feed cards both pinned: one unit test on `iso_day`, one
HTTP integration test on both surfaces. Zero visual change; CSS targets
byline children generically. Gates: fmt, clippy -D warnings, 407 tests
0 fail, validate_build, check_packet, check_public, temp-home smoke.

## Catch-up strip and background panel get semantic dates too (2026-12-31)

Follow-up to the byline/card `<time>` work: the catch-up digest strip
and the "Background from your feed" panel also rendered story dates as
plain text; both now wrap them in `<time datetime>` with the same
fallback. The existing g16 catch-up render test pins the markup.
Gates: fmt, clippy -D warnings, 407 tests 0 fail, validate_build,
check_packet, check_public.

## Source round: NME added live, four candidates rejected (2026-12-31)

Thin-topics task (astronomy 4 / music 3 sources were thinnest). Curl
probes plus a temp-home re-fetch through the real ingest path, same
acceptance pattern as the recorded rounds. Added NME (music, live source
65): 10 stories stored in the temp home, 7 significance > 0 with real
bodies, matching the Gödel's Lost Letter visible-ratio precedent. The
live scheduler ingests it on its next 10-minute tick, no restart. CONFIRMED 2026-12-31 06:55: the next tick ingested it without a restart
(journal: "https://www.nme.com/feed: 10 stories"); live DB now holds 10
NME stories, 7 significance > 0, 0 wire copies, and the live music feed
serves them.
Rejected under the established content-fit rule: SpaceNews (1/9
visible), Astronomy Magazine (1/10 visible, sky-guide columns), space.com
(1.18 MB over the fetch guard), Pitchfork (serves HTML, not a feed),
Sky & Telescope .com (403). Stereogum turned out to be already in the
roster. The improvements.md item is rewritten with the round; roster is
now 64 real sources.

## Concurrency stress on the real corpus (2026-12-31)

Roadmap §8 says post-release work stresses the seams. New
`scripts/stress_check.py`: temp home on a SQLite-backup copy of the live
DB (old schema, HEAD binary migrates it = the deploy path), 12-16
workers, the routes the UI actually uses. 960 requests all 200, zero
errors, zero panics, p50 28-37 ms, p95 53-62 ms (debug build, 366
req/s). Finding recorded: there is no /api/feed endpoint by design (the
feed pages are the API; infinite scroll lifts cards from /feed?page=N),
so the script documents that instead of probing it. The tool is
on-demand, not wired into CI (CI has no real corpus).

## Release receipt re-run at HEAD (2026-12-31)

`scripts/release_receipt.py` run fresh after the stress tool landed: all
six gates ok (fmt 0.3s, clippy 0.1s, test 18.7s, build-registry,
clean-smoke 2.7s, release-package 0.4s), exit 0. `docs/build/release-
receipt.{md,json}` regenerated and committed. The on-disk release binary
(4.1M) is current with HEAD: last Rust change was 7194fc2 (06:44:41),
binary built 06:45:06; the two commits after it are docs/scripts only.
Gaps restated truthfully in the receipt (live llama-swap not exercised,
real phone R03 needs hardware, no embedding provider, no TLS crate,
TTS deferred E03).

## Dormant-source health check (2026-12-31, ops)

Auditing source health found a blind spot: a publisher whose feed keeps
answering 200 but stopped writing was invisible. `health_source_issues`
sees only fetch-level problems; `source_anomalies` needs `prior >= 5`
stories in the week before the silence, so a months-silent source (prior
= 0) slips through. `health_source_issues` now has a dormancy branch: an
enabled, non-fixture source whose newest story is >60 days old is a
dormant-source warning. 60d is 4x the stalest living source (~2 weeks),
so no false positives. Verified on a live-DB copy: flags Gödel's Lost
Letter (241d) and Math with Bad Drawings (294d), spares LMS (15d) and
Tao (9d). New test pins it. The two zombies stay on the roster pending an
owner remove/keep decision (recorded as an Open item); the warning keeps
surfacing them. Gates: fmt, clippy -D warnings, 408 tests 0 fail,
validate_build, check_packet, check_public, live-DB-copy health run.

## The live revision storm is version skew, and F17 fixes it (2026-12-31)

Read the churn health warning ("14 stories revised >10x in 24h") to its
source. The churned stories are Lemmy.world and Hacker News; their stored
bodies carry the volatile lead-in "submitted by <user> to <community> N
points | M comments" (diffed story 1781 rev 8->9: "71 points | 7 comments"
-> "82 points | 8 comments", text otherwise identical). The counts change
every fetch, so the pre-F17 binary snapshotted a revision each time and
set corrected=1. F17 (`980fce3`, in HEAD) strips that lead-in at parse
time and guards thin stubs. The live service started 2026-12-30 22:46,
before F17 landed (2026-12-31 01:06), and its binary file is deleted
(replaced by rebuilds) - classic version skew. HEAD's strip was verified
against the exact live shape (space-separated trailing URL drops to
empty; post text after the URL survives); two test cases pin it. No code
change was needed. The churn warning clears once the owner deploys HEAD.
