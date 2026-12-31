# Work packets

Prerequisites and status are in [status.tsv](status.tsv). Each line defines scope and
acceptance. Add tests for the failure modes named here; do not implement later packets
as part of the current one. All references are relative to `docs/` unless noted.

## Foundations

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| W00 | Delivery tooling and fixture conventions (build/README, architecture §10) | CI rejects missing IDs, cycles, invalid status transitions at integration and done tasks without evidence; check public fixtures for provenance and scan for secrets without publishing findings. |
| W01 | `core` IDs, clocks, typed errors, subject/revision references (architecture §§1,3,4) | Clock-driven tests and distinct typed IDs; news plus test domain use the same subject references. |
| W02 | `config` and CLI init/validate, data layout and secret references (architecture §§7,9) | Clean init twice is safe; unknown keys explain the fix; config with no models parses; secrets redacted; paths independent of checkout. |
| W03 | `store` opening, migrations and bounded read/write access (architecture §3) | New DB and migration from previous fixture; failed migration leaves recoverable DB; reader stays usable under writes. |
| W04 | Store blob references, backup/restore (architecture §§3,9) | A concurrent snapshot restores DB and all referenced blobs; partial backup is never advertised and a corrupt archive fails closed. |
| W05 | Durable job leases, retries and engine worker (architecture §2) | Kill between claim and commit, reclaim, reject stale worker commit, and verify atomic idempotent completion. |
| W06 | Fictional news corpus and reference scenarios (architecture §10, UI §14) | Manifest licenses/labels; include same/different event, wire copies, thin text, correction, and cross-language and uncertainty cases; stable fixture clock. |

## Reading path

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| I01 | HTTP transport and shared fetch policy (architecture §§6,7) | Defensive fixture verifies redirects, blocked address classes, byte limits, delays and redaction; same policy interface for all callers. |
| I02 | RSS/Atom/JSON Feed and safe article extraction (architecture §§3,4,6) | Golden text, byline/source and language; bounded parser rejects malformed or oversized input; no executable markup. |
| I03 | Source registry, OPML, starter packs, poll-to-store (design §4, architecture §6) | Deterministic import/export, 304 handling, correct restart and one blocked source leaves others healthy; packs describe coverage and variety. |
| I04 | Conservative copies/events and immutable revisions (architecture §§3,4) | W06 pairs stay separate when ambiguous; same URL can gain a new revision; syndication doesn't add independent sources; merge keeps redirects. |
| I05 | News significance, personalization-free baseline and reasons (design §§5,6) | Major events lead independent of taste; uncertain independence is not corroboration; insufficient diversity doesn't admit low-quality filler. |
| I06 | Prepared pages, sealing and resume API (architecture §5) | Concurrent readers and composer cannot change delivered pages; no repeats after updates/merges; exhaustion states differ; opening does no ranking. A test-only non-news subject traverses the shared feed projection without news rules. |
| I07 | HTTP boundary and loopback browser security (architecture §7) | Origin/Host checks, safe text rendering and local-only default; unauthorized requests cannot read protected assets or mutate state. |
| U01 | Baseline endless feed, anchor handling and story sheet (UI §§2–6,9,13) | Desktop/mobile emulation, exact same-layout anchor/focus after close, native back, slow-network and 500-story test; light and dark screenshots. |
| U02 | Search, saved stories, Why and feedback actions (UI §§6,8,13) | FTS indexes current revisions, safe snippets, stable saved IDs and idempotent events; all controls keyboard accessible. |
| U03 | Ship two selectable interface directions and dark mode (UI §§4,14) | Reading and Index use identical stories, order and actions. Check all four layout/theme combinations at both widths; test System changes and dark reload before first paint. Switching preserves anchor and saved layout; both pass accessibility and performance checks. |

## Evidence, listening and models

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| E01 | Evidence passages, correction overlay and validator (architecture §§3,4) | Exact offsets and revision IDs; retraction warning on old views; unsupported output never presented as checked. |
| E02 | Real extractive Ask and Go deeper (architecture §§7,8) | Answer or abstain from evidence; gather related sources/passages via bounded read-only tools; cancellation and revision-safe citations. |
| E03 | TTS provider, cache, range playback and continuous listening (UI §7) | Real offline audio smoke, ordered script segments, stop/resume and cache partitioned by voice/version/settings. |
| E04 | Provider adapters, policy and versioned prompts (architecture §8) | Recorded and local conformance; budget claims atomic; unavailable route falls back; no default remote endpoint or benchmark-driven eviction. |
| E05 | Model enrichment and evidence-backed claim/figure UI (architecture §4, UI §11) | Model and extractive fallback paths; no false balance on fixture; typed timeline and numeric figure with text equivalent and sourced values. |
| E06 | Configurable agent strategy and model-backed Ask/Research (architecture §§7,8) | Switch strategy and model endpoint independently without API changes. Same read-only contract as E02; validated output units, bounded retries and cancellation; offline replay of both strategies. |
| M01 | Eval manifest, recorded runner and report schema (model-evaluation §§1,2) | Repeatable recorded replay; split, provenance and version checks; first report diff is deterministic apart from declared timing fields. |
| M02 | Role scorers and annotated cases (model-evaluation §2) | Per-role and per-slice results; bad citations, altered meaning and abstention scored independently; incumbent and challenger share case IDs. |
| M03 | Live runner and comparison (model-evaluation §§1,3) | Warm/cold separated, failures counted, resource skip and paired uncertainty tested; real run if an eligible endpoint exists. |
| M04 | Route recommendation, canary and rollback (model-evaluation §3) | Inconclusive or failed route remains unchanged; qualified local route traceable; rollback atomic with version pinning. |

## Useful without supervision

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| L01 | Bounded local interest learning and diary/reset (learning §§1,3–6) | Explicit preferences dominate sparse behavior; skipping has no signal; reset clears learned state, versioned decisions undo without erasing explicit changes. |
| L02 | Scout candidate store and watch/trial policy (learning §2) | Fixture graph tests candidate provenance, budgets and state transitions; no login, arbitrary code or automatic browser enablement; user-added sources preserved. |
| L03 | Community source, discovery and trend/anomaly input (design §§4,6) | At least one production public community adapter, bounded breadth and source-specific baseline; synthetic cross-source trend, correction and no false trend on one noisy platform. |
| L04 | Source health, retention, maintenance and export (architecture §§3,9) | Simulated month, scheduled backup/drill, low-disk stops writes before reads, OPML/JSON export sanitized, cited passages retained. |
| X01 | LAN pairing and mobile state (architecture §§5,7) | Authenticated HTTPS local test, expiring/revocable pairing, asset auth and cross-device semantic anchor; no machine networking changes. |
| X02 | Media pipeline and playback (UI §§5,11, architecture §§4,6,7) | Re-encoded local stills and tap-to-play authorized local video from a licensed fixture. If a clip cannot be served, link to publisher. No hotlinking/autoplay; fixed dimensions, attribution and accessible controls. |
| X03 | Embedding provider and search reindex (architecture §§3,4, model-evaluation §2) | Optional in-process CPU route and lexical fallback; vectors partitioned by model, bounded candidate search, complete reindex before route swap. |
| X04 | Self-setup and portable install (architecture §9, original brief) | Build one release artifact with local assets and built-in prompts. From a clean temp home follow the README through init, start, source onboarding, visible first stories and doctor. Repeat init without overwriting settings; move and restore elsewhere. No assumption about llama-swap, browser installs or pre-existing voices. |
| R00 | End-to-end local release profile (build/README, design §§2,7) | One release receipt with install/run/restore, real provider results or separately marked gaps, scenario/browser checks and measured budgets. Repair failed gates with linked packets. |

## Continue after the first working release

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| R01 | More provider adapters and anonymous browser harvesting (architecture §6) | OpenAPI/declarative mapping and remaining named community kinds as separate child packets; browser uses isolated proxy, no credentials, opt-in and no fallback when denied. |
| R02 | Broader source discovery and longer-running preference experiments (learning §§2–6) | Candidate quality and coverage improve against a control; rollback and private-only feedback; missing data leaves policy unchanged. |
| R03 | Real-phone benchmark and follow-up to the in-app design study (UI §§9,14) | Record physical hardware and results if available. Document comparisons; owner feedback is welcome but does not block other work. |
| R04 | Audit extensibility for culture (architecture §4) | A test-only non-news subject crosses ingest-to-feed without news assumptions; only plan real integrations when wanted. |

## Synthesis (owner-directed 2026-12-30, synthesis.md)

| ID | Scope and reading | Acceptance evidence |
|---|---|---|
| S01 | Automatic retention (synthesis §6): retention.story_days, daily scheduler prune, cascade to regeneratable derived rows | Old unsaved stories and their article_texts/research_runs/embeddings/orphan feedback disappear; saved stories and story_revisions kept; prune runs at most once a day; 0 disables; manual prune/audit unchanged. |
| S02 | Story gist (synthesis §4): story_summaries table, summary task, background job, read-page panel | Gist pinned to its revision; every sentence validated at exact offsets or dropped; thin sources get no gist; extractive fallback without a provider; no model work on the read path; daily budget respected. |
| S03 | How coverage differs (synthesis §5): story_comparisons table, comparison task, story-view section | Only with >=1 independent related version; one source means one source, no manufactured balance; per-source framing cites passages; no ideology labels; grounded or absent. |
| S04 | Live rollout (synthesis §7): enable article fetch and the model tasks in live config; real-story sample | Articles fetched within the unchanged guards; gists/comparisons generated on real stories; hand-checked sample recorded in build/improvements.md; storage stays bounded. |
| S05 | Model-assisted clustering seam (eval: docs/eval-clustering-2026-12-30.md): loose-floor candidate pairs, cached model verdicts, conservative merge | Token rule stays the fast floor; only pairs with >=2 shared title tokens from different sources that the rule did not merge are judged; verdicts cached in cluster_judgments; only a cached "same" merges (feed dedupe + related versions); no model on the read path; daily budget; spent budget or unreachable model degrades to today's behaviour. |
| S06 | Fresh head and read-aware visits (owner-directed 2026-12-30): reads stores the opened revision; feed_visit freezes one visit's ordering; clean visit after the refresh window recomposes excluding read current revisions (a corrected revision re-enters); delivered pages stay put; scheduler never recomposes the head; opening a story marks it read via POST /api/read | Read story leaves the next fresh head, corrected revision re-enters, pages of one visit never overlap or shift underfoot, revision memory expires with retention, anchor resumes in-visit or opens the story page, e2e over the real HTTP server. |
