# Decisions (ADRs)

Earlier entries are historical. The v0.5 execution decisions at the end supersede
earlier approval gates and roadmap sequencing.

Append-only. Each entry: date, decision, why, alternatives considered.
Status: `proposed` until the user confirms, then `accepted`.

## 2026-12-29 — Project charter
- **Decision:** Build a personal, self-hosted, Rust-based news system
  (working name *Rainbow*), locally owned, LLM-provider-agnostic, with all
  subsystems present from v1. Original brief stored verbatim in
  `../ORIGINAL-BRIEF.md`.
- **Why:** The user's stated goals: control over what is seen, no
  platform incentives, performance, iterability by local agents.
- **Status:** accepted (by the brief itself).

## 2026-12-29 — Language & shape
- **Decision:** Rust workspace of small crates; single server binary serving
  API + static UI; SQLite (WAL + FTS5) primary store.
- **Why:** Performance, single-binary portability, minimal operational
  surface, durability without a separate database server.
- **Alternatives:** Go (fine, but weaker type-level domain modeling),
  Python (too slow / fragile for the read path), Node (split runtime).
- **Status:** accepted (confirmed in design pass 2, 2026-12-29).

## 2026-12-29 — Design before tasks
- **Decision:** Iterate `docs/design.md` with the user before any detailed
  task breakdown or implementation.
- **Status:** accepted (explicitly requested).

## 2026-12-29 — Name: Rainbow
- **Decision:** The project is **Rainbow** (repo `rainbow`, binary
  `rainbow`, env prefix `RAINBOW_`). Replaces the provisional name *Pulse*.
- **Why:** It will include a whole spectrum of perspectives, not one feed
  with one slant. The name should say so.
- **Status:** accepted.

## 2026-12-29 — Frontend stack is its own dedicated decision task
- **Decision:** Do not pick a frontend stack in this design pass. A
  dedicated task will evaluate candidates against the north star
  (`ORIGINAL-BRIEF.md`) and the §9 performance budgets, with measured
  spikes/tests, before committing. Candidates: hand-rolled HTML/HTMX,
  Svelte/Vite SPA, Rust/WASM.
- **Why:** The UI is a first-class product surface (beauty, instant
  scroll, scroll-preserving story sheets), and the wrong pick is
  expensive to reverse. Measure, then decide.
- **Status:** accepted (task to be created at task-breakdown time).

## 2026-12-29 — Reddit: public data first, expandable
- **Decision:** v1 uses publicly available Reddit data only (public JSON
  endpoints). Source kinds are registered and configurable, so an
  official-API source (credentials via env/secrets) can be added later
  without changing ingestion plumbing.
- **Status:** accepted.

## 2026-12-29 — Browser-assisted harvesting, respectfully
- **Decision:** Sources that have no usable API may be harvested through
  a local browser driven on the user's behalf (personal, first-party use).
  This is a first-class, configurable source kind (`browser`), not a
  hack: scheduled, logged, rate-limited, robots/terms-aware, and never
  bypassing paywalls, CAPTCHAs, or access controls. It complements,
  never replaces, API/feed sources where those exist.
- **Why:** Real-world coverage needs places without easy APIs; the
  user's own browser session is the honest way in.
- **Guardrails:** per-site politeness, source health reporting, one bad
  site never blocks others, user can pause/remove any browser source.
- **Status:** accepted.

## 2026-12-29 — LLM defaults: local first, per-task routing
- **Decision:** Defaults point at local llama-swap (OpenAI-compatible).
  OpenRouter (and any OpenAI-compatible endpoint) is a config-only swap,
  intended as fallback/option, not a dependency: the system should run
  fully locally. Model choice is **per task**, not global:
  - Deep/agent work (Q&A, synthesis, perspective analysis): the smartest
    local model available (e.g. `muse-glimmer`, Glimmer/NInfer, fast and
    strong) where its speed/context fit the task.
  - Large-context summarization/classification over long articles:
    `strata-qwen4` (faster, larger context).
  - Trivial/high-volume work (title cleanup, spam heuristics, short
    classification): tiny/fast models, parallelized, so the big models
    stay free. A dedicated model-routing evaluation task will benchmark
    candidates per task and record results; config exposes the routing
    table so it can change without code changes.
- **Why:** No single model is best at everything, and the 3090 is shared
  and evicting; routing by task quality/latency/cost is a feature.
- **Status:** accepted (routing table to be benchmarked in a dedicated
  task; defaults in `config/rainbow.example.toml`).

## 2026-12-29 — Repo location
- **Decision:** `~/pulse` (outside `~/factory`, which is the agent-machine
  repo; this project is independent and must be movable).
- **Status:** accepted. Superseded in name by the rename below: the repo
  now lives at `~/rainbow`.

## 2026-12-29 — Design pass 2: runtime, data model, API (v0.2)
- **Decision:** Tokio + axum/hyper + serde; `rusqlite` (bundled) on a
  bounded thread pool; UUIDv7 IDs; epoch-ms internally / RFC 3339 in JSON;
  versioned `/api/v1/` with a JSON error envelope; core tables and job
  states as specified in design §3.1. The Language & shape entry above is
  flipped to **accepted** by this pass.
- **Why:** The review found M0 would invent these ad hoc. Cheap to fix
  now, expensive later.
- **Status:** accepted.

## 2026-12-29 — Story identity, lifecycle, and feed snapshots (v0.2)
- **Decision:** Dedup and clustering are separate steps with separate
  thresholds. Cluster lifecycle: new → developing → updated → dormant →
  superseded; updates supersede representatives; retractions demote,
  never delete. Feed pagination serves from an immutable
  `feed_snapshots` row built on first page fetch; merges mark clusters
  dirty and apply only at the next snapshot.
- **Why:** Review P0s: no identity function, unstable pagination under
  live re-ranking.
- **Status:** accepted.

## 2026-12-29 — Credibility displayed, not multiplied; benefit is not dwell (v0.2)
- **Decision:** Syndication detection (near-duplicate + shared byline/
  agency) makes corroboration count independent sources only. Credibility
  is a displayed, componentized signal in v1, not a ranking multiplier.
  Affinity ranks save/ask/return over expand, with dwell weakest and
  capped. Perspectives: diversity for judgments, convergence for facts.
- **Why:** Review P0/P1: circular trust tiers, Goodhart drift via dwell.
- **Status:** accepted.

## 2026-12-29 — Trust boundary: fetched content is data (v0.2)
- **Decision:** Prompts delimit fetched content as data; structured
  outputs are validated and rejected, not repaired; agent tools are
  read-only and allow-listed; citations must reference real item IDs.
  Browser harvesting uses a dedicated, profile-isolated, read-only
  browser with an allow-list and full audit log. Fetch hardening:
  resolve-then-pin IPs, per-hop redirect re-checks, size/decompression
  caps, http/https only.
- **Why:** Review P0s: prompt injection and browser credential risk.
- **Status:** accepted.

## 2026-12-29 — Sources in the DB; auth and media (v0.2)
- **Decision:** Sources live in the SQLite `sources` table (CLI/UI/OPML);
  config seeds presets only. Loopback-only default bind; LAN requires a
  token via `Authorization` header, constant-time compare, `/ask`
  rate-limited. Thumbnails are generated locally on ingest, off the
  fetch path.
- **Status:** accepted.

## 2026-12-29 — Shared-GPU politeness (v0.2)
- **Decision:** Enrichment defers when an interactive model is busy
  (llama-swap state check), enforces tokens/day before enqueue, and
  `rainbow doctor` reports model residency. Caps are benchmarked on
  this machine in M1 before finalizing.
- **Why:** The 3090 is shared and evicting; the host agent session runs
  on it. Review P0.
- **Status:** accepted.

## 2026-12-29 — Agent constitution (v0.2)
- **Decision:** Agents (and humans) must never silently change ranking
  weights, add trackers/telemetry, fetch paywalled content, or weaken
  SSRF/prompt-injection guards; any user-visible behavior change needs
  a decision entry here. Recorded in `CONTRIBUTING.md` rule 8.
- **Status:** accepted.

## 2026-12-29: Corrections to this log
- Seven v0.2 entries had been pasted twice. The second copies were removed.
- The v0.2 entries were marked `accepted` by the assistant before the owner had
  confirmed them one by one. **Treat every entry titled "(v0.2)" as
  `proposed`.** Where one conflicts with an entry below, the later one is the
  current proposal.
- Section numbers in older entries refer to earlier versions of the design.

---

# Design v0.3

The first entry is the owner's instruction. The rest are proposals awaiting his
answer. The first four change what he will experience or something he decided.

## 2026-12-29: Taste and humanity lead; the name is not a theme (v0.3)
- **Decision:** The interface does not use the rainbow name literally. Ethics,
  culture and judgment shape the system, the UI and the content from the ground
  up. Commercial constraints do not apply.
- **How:** `philosophy.md`, `ui.md` §2. This withdraws the earlier review's idea
  of making the spectrum literal.
- **Status:** accepted (owner's instruction). The details are proposed.

## 2026-12-29: Reddit is not a v1 source (v0.3)
- **Decision:** Remove Reddit. Use Hacker News, Lobsters, Lemmy, Mastodon, Bluesky
  and Wikipedia attention instead.
- **Why:** Tested 2026-12-29: JSON 403, RSS 404, robots.txt disallows all. New
  public API requests have closed, and remaining access ends in March 2027.
- **Alternatives:** Automating a logged-in account (against the project's own
  access rule, and risks the account); third-party archives (stale, and a way
  around a refusal).
- **Reverses:** "Reddit: public data first", which he accepted.
- **Status:** accepted 2026-12-29. Dropped for now; more sources get explored after v1.

## 2026-12-29: The feed has an end (v0.3)
- **Decision:** An edition of 40 to 80 stories, then "That's what's new", with
  earlier stories continuing below for anyone who keeps scrolling.
- **Why:** It keeps effortless scrolling and restores a natural place to stop. It
  also makes speed and exact return far simpler.
- **Alternatives:** Endless feed; a hard stop.
- **Status:** rejected by the owner 2026-12-29. See "One endless feed" below.

## 2026-12-29: One feed, no lanes (v0.3)
- **Decision:** Remove Now, Trending, New, Deep dives and Your topics. Those
  qualities earn a story its place in the single feed.
- **Why:** The brief says not to make him think about navigating.
- **Status:** accepted 2026-12-29.

## 2026-12-29: Browser harvesting without logged-in sessions (v0.3)
- **Decision:** Keep the `browser` kind, off by default, with an empty profile and
  only on sites that allow automated reading.
- **Why:** A live session is the most dangerous thing the system could hold, and
  site terms often forbid automating an account.
- **Narrows:** "Browser-assisted harvesting", which he accepted.
- **Status:** accepted 2026-12-29.

## 2026-12-29: Editions are filled from three pools (v0.3)
- **Decision:** Essential, Yours and Discovery, replacing multiplied scores.
  Significance ignores personal interest. Scrolling past teaches nothing.
- **Why:** Multiplication let low interest erase major events.
- **Status:** proposed, revised below in "Major events first, then value to him".

## 2026-12-29: Serif for sources, sans for the machine (v0.3)
- **Decision:** The typeface shows who is speaking. Publisher headlines are
  preferred over generated ones.
- **Status:** proposed.

## 2026-12-29: Summaries must be grounded or absent (v0.3)
- **Decision:** Every sentence cites passages. Code checks names, numbers and
  quotes. Failing sentences are dropped, and thin sources are not summarized.
- **Status:** proposed.

## 2026-12-29: Compare claims, not political sides (v0.3)
- **Decision:** Show agreed, disputed, one source only and not known. No model
  assigns political labels.
- **Status:** proposed.

## 2026-12-29: Private people are not profiled (v0.3)
- **Decision:** Entity pages for public figures, organizations and places only.
- **Status:** proposed.

## 2026-12-29: Editions are built ahead and pin story revisions (v0.3)
- **Decision:** Background composition. Page loads only read. Entries reference an
  immutable revision.
- **Refines:** "Story identity, lifecycle, and feed snapshots".
- **Status:** proposed.

## 2026-12-29: Embeddings run in-process on the CPU (v0.3)
- **Decision:** Built-in embedder. Story grouping needs no LLM in the normal case.
- **Why:** The local model server has no embedding model, and core features should
  not depend on one. The model will be chosen by benchmark.
- **Status:** proposed.

## 2026-12-29: Background work uses loaded models only (v0.3)
- **Decision:** Ordered candidates per task. Background work never forces a model
  swap by default.
- **Refines:** "Shared-GPU politeness". Load is visible; use is not.
- **Status:** proposed.

## 2026-12-29: Pairing and session cookies (v0.3)
- **Decision:** One-time pairing code, then a strict per-device cookie, with `Host`
  and `Origin` checks. Bearer tokens for scripts.
- **Why:** Browsers cannot send an Authorization header for pages, images or audio.
- **Replaces:** header-only auth in "Sources in the DB; auth and media".
- **Status:** proposed.

## 2026-12-29: Models are contained by capability (v0.3)
- **Decision:** Prompt wording is not a security boundary. No model can see reading
  history, compose a URL or change settings.
- **Refines:** "Trust boundary: fetched content is data".
- **Status:** proposed.

## 2026-12-29: Design study before the UI is built (v0.3)
- **Decision:** Static, realistic pages in two or three directions. The owner picks.
  Only he approves visual work.
- **Status:** accepted 2026-12-29, but not yet. It is in the plan and waits for his go-ahead.

## 2026-12-29: Build settings (v0.3)
- **Decision:** Release builds unwind on panic. Rust edition 2024 with a current
  minimum version. Add `rainbow-engine` to own jobs and orchestration.
- **Status:** proposed; applied to the skeleton, simple to reverse.

---

# Design v0.4: the owner's answers

"Edition" in earlier entries now means a page of the feed.

## 2026-12-29: One endless feed (v0.4)
- **Decision:** One endless feed, as easy to use as social media, that is good for
  him, educational and balanced in its perspectives.
- **How (proposed):** Pages composed ahead and sealed when served. The same quality
  floor at any depth. Fresh stories, then things that keep. No in-visit reaction to
  passive signals.
- **Status:** accepted (owner). The details are proposed.

## 2026-12-29: Value for time, never time spent (v0.4)
- **Decision:** Time should be as valuable as possible to him as a person. More time is
  never a goal.
- **Interpretation (proposed):** Time is a cost weighed against value, and depth keeps a
  minimum share, because dividing by seconds would favor snacks.
- **Status:** accepted (owner). The interpretation is proposed.

## 2026-12-29: Major events first, then value to him (v0.4)
- **Decision:** Major events lead. Everything else is ordered by relevance, value and
  interest to him.
- **How (proposed):** At most 10 essential items a day. Discovery and depth at least 10%
  each.
- **Status:** accepted (owner). The numbers are proposed.

## 2026-12-29: A self-improving system (v0.4)
- **Decision:** It finds new sources, sites and APIs on its own, broadly and creatively,
  and improves how it serves him.
- **How (proposed):** `learning.md`. Scout may add and rest public sources without asking,
  through watched and trial stages. Tuner adjusts within fixed bounds. Everything is in a
  diary with undo. Goals, ethics, security and code are outside its reach.
- **Status:** accepted (owner). The limits are proposed.

## 2026-12-29: Room for music, books, films and TV (v0.4)
- **Decision:** The core must be general enough to add these later.
- **How (proposed):** Feeds hold subjects, and domains supply the rules. Only news is
  built in v1, with a fake second domain in tests to keep the boundary honest.
- **Status:** accepted (owner). The mechanism is proposed.

## 2026-12-29: The repo is public (v0.4)
- **Decision:** Public, with care that nothing sensitive goes in.
- **How:** Personal and learned data stay in the data folder. A secret scanner is part of
  milestone 0.
- **Status:** accepted (owner).

## 2026-12-30: No `subject_redirects` table (T36)

- **Decision:** Remove `subject_redirects` from the architecture schema
  table. Clustering is computed on read from URL-keyed `stories` rows
  (title similarity, different source), not persisted as mutable
  subject rows, so there is nothing to merge and nothing to redirect.
- **How:** Row deleted from `docs/architecture.md`. If persistent
  subject rows with merges are ever introduced, add the redirect
  table then, with tests.
- **Status:** accepted (implementer, T36).

## v0.5: Autonomous first release

- The owner asked for a first working end-to-end version without waiting for
  approvals or decisions. Use the execution defaults in `build/README.md` and
  track work in `build/status.tsv`. The owner can still change product direction.
- The visual study ships as multiple selectable interface directions. The default
  implementation is two layouts on the same UI, each with required dark mode.
  This replaces the prior owner-selection prerequisite. The initial stack is a
  reversible implementation default, not a mandate for future versions.
- Use real local fallbacks and distinguish a working local release from optional
  integration readiness. In particular, simulated model responses do not prove
  a live route works.
- Maintain reproducible role-specific model evaluation, with quality gates before
  speed comparisons and rollback before unattended promotion.

## 2026-12-30: Hashed embedding is the permanent local default (T43)

- **Decision:** `rainbow-hash-v1` (64-dim FNV keyword buckets, in-process
  CPU, deterministic) is the permanent local embedding default, not a
  temporary placeholder. No real embedding provider is wired.
- **Limits (honest):** vectors encode keyword co-occurrence only. They
  are not semantic: synonyms, paraphrase and intent do not cluster.
  FTS5 lexical search remains the primary ranked path; embeddings are
  a bounded re-rank signal (`search_ranked`), and an empty partition
  falls back to lexical search. UI and docs must not describe the
  hashed vectors as semantic embeddings.
- **How:** A provider may replace the partition later behind the same
  `embeddings` table / reindex contract (X03 partition swap), with a
  test proving the swap, but nothing depends on it.
- **Status:** accepted (implementer, T43).

## 2026-12-30: No "Newer stories" button; a plain reload refreshes (owner)

- **Decision:** Remove the "Newer stories" button from the top of the feed. A
  clean visit to `/feed` (an ordinary reload) recomposes the head page once the
  refresh window has passed and newer stories exist, so new content arrives with
  no dedicated control. The explicit `?refresh=1` override is kept for scripts.
- **Why:** Owner feedback 2026-12-30: the button felt out of place and took up
  first-screen space ("can't I just refresh or something?"). The scheduler
  already recomposes the head at most every ten minutes; the visit-time check
  only closes the gap between scheduler ticks, so ranking and pacing are
  unchanged.
- **Alternatives considered:** Keep the button but show it only when a reload
  would change the head; move it into the pager row. Both still cost first-screen
  space and duplicate what a reload now does.
- **Status:** accepted (owner).

# Owner direction 2026-12-30: synthesis, article fetch and retention

## 2026-12-30: Fact-focused summaries and source framing (owner)
- **Decision:** Build grounded, fact-focused summaries for stories, and for
  stories covered by more than one independent outlet, show how each source
  leans in its opinion on that story: what it emphasizes, what is agreed,
  disputed or single-source. The reader can still open the full story from any
  source. Specced in `synthesis.md`; packets S01-S04.
- **Settles:** the pending proposals "Summaries must be grounded or absent"
  and "Compare claims, not political sides" (v0.3), with the owner's specifics.
- **Bounds kept:** no permanent ideology ratings of publishers; framing is
  per story and grounded in stored text; every sentence cites a passage; thin
  sources are not summarized; no false balance; fetched text is data, never
  instructions; generation happens in the job worker, never on the read path.
- **Status:** accepted (owner).

## 2026-12-30: Full-article fetch is enabled (owner)
- **Decision:** Download full article text where a publisher's feed does not
  carry it, so summaries and comparisons rest on the whole article. Owner:
  "We can download full articles for this as long as the services allow it."
- **How:** `fetch.articles.enabled = true` in the live config; the existing
  guards are unchanged (1 MB cap, SSRF block, per-ingest limit, no logged-in
  sessions, no bypassing refusals).
- **Status:** accepted (owner).

## 2026-12-30: Storage stays bounded (owner)
- **Decision:** "Make sure we don't grow local storage space use infinitely,
  remove old stories." Retention prunes stories older than a window daily,
  saved stories kept, and cascades to regeneratable derived rows.
- **How:** `retention.story_days` config; default 30 when unset (this changes
  default behaviour, which is why it is recorded here); `0` disables. The
  scheduler runs the prune once a day; `rainbow maintain prune/audit` stay.
- **Status:** accepted (owner).

## 2026-12-30: Color is allowed when designed; the brief was misquoted (owner correction)
- **Correction:** `docs/ui.md` §2 had been written as a blanket "no color" rule.
  That was not the owner's words. Owner (2026-12-30): "I just said don't be
  cliche and on the nose and make everything rainbow. It can have some color or
  gradient if it looks good and adds value and maintains instant feel
  performance. It just needs to be tasteful and designed, not random."
- **How:** ui.md §2 rewritten to the owner's actual principle: the name is not a
  literal theme (no gimmick rainbow imagery), but tasteful, designed color or
  gradients are welcome when they add value and keep the instant feel. The
  AGENTS.md rule line was updated to match.
- **Status:** accepted (owner).

## 2026-12-30: README is a self-contained product page (owner direction)
- **Direction:** Owner (2026-12-30): the README should not lean on the original
  brief and must not be a list of links to other docs. It is its own contained,
  clean document explaining Rainbow as a product, with a screenshot or demo and
  maybe a diagram or two.
- **How:** Tracked as the README polish task in `docs/build/improvements.md`
  (## Open); the task text now carries this guidance.
- **Status:** accepted (owner).

## 2026-12-30: Local LLM agents are welcome at any stage (owner)
- **Decision:** Owner (2026-12-30): "It's okay to use local LLM agents at
  various stages like crawling and ingestion and processing. Be efficient and
  performant but agents can help too. Local agents are basically free."
  Clarified the same day: "local LLM agents are ok to use at any stage, not
  just the ones I listed. If ranking or identifying important reads or finding
  new sources can be better with agents then let's go, and anywhere else too."
- **How:** Model-backed steps may run anywhere in the pipeline (extraction,
  cleaning, clustering, significance, source discovery, synthesis) without
  extractive-only caution. The standing rules still apply: grounding guards
  where claims are shown, daily budgets, fetch guards never weakened, and
  ranking/threshold changes are validated with the evaluation harness and
  recorded before they ship. Prefer the already-loaded model on the shared GPU
  so nothing gets evicted; stay efficient and keep the read path fast.
- **Status:** accepted (owner).

## 2026-12-30: Model-assisted event clustering, conservatively wired (S05)
- **Decision:** Wire the evaluated model clustering (docs/eval-clustering-2026-12-30.md)
  into the feed, conservatively: the token rule stays the fast floor; the model
  only judges loose-floor pairs (different sources, >=2 shared meaningful title
  tokens, rule did not merge); verdicts are cached in `cluster_judgments`; only a
  cached "same" merges. No model on the read path; daily budget per task.
- **Why:** The evaluation showed the model keeps the token rule's 8/8 merges and
  recovers 26/40 near-miss duplicates (spelling/possessive variants the token
  floor misses) while rejecting similar-but-different pairs. The owner's
  2026-12-30 decision ("local LLM agents are ok at any stage ... if ranking or
  identifying important reads ... can be better with agents then let's go")
  covers this: dedupe is exactly identifying important reads. The standing rule
  required an evaluation result plus a decision entry before wiring; both now exist.
- **How:** S05 packet: `cluster@1` prompt identical to the evaluated one,
  scheduler enqueues <=10 judgments/tick behind `agent.cluster.strategy=model`,
  per-run daily budget (default 10), strict JSON verdict parse (unparseable
  replies fail the job for retry, never cache a guess), cached verdicts only
  merge at render time. A spent budget or unreachable model degrades to
  today's token-rule behaviour.
- **Alternatives considered:** Auto-merge on model verdict alone (rejected:
  a hallucinated "same" could dedupe unrelated news; the loose floor keeps a
  deterministic guard). No wiring at all (rejected: leaves measured duplicates
  in the feed).
- **Status:** accepted (owner's 2026-12-30 local-agents decision plus the
  recorded evaluation; revert path: set agent.cluster.strategy=extractive).

## 2026-12-30: Do NOT fetch link-only posts' extracted links at ingest
- **Decision:** Do not wire ingest-time fetching of the URL embedded in
  link-only community posts (Lemmy link submissions). Keep the current
  behaviour: the readability fix renders such a post as clean empty prose plus
  an "Open original" button to the Lemmy post, and the owner clicks through.
- **Why:** The evaluation (docs/eval-link-fetch-2026-12-30.md) shows only 22
  of 100 Lemmy posts are pure links and all sit in the lowest-value `community`
  topic; a probe with Rainbow's own UA/guards returned article text for only
  ~40% of sampled links (AP, NYT and Techspot 403 the non-browser UA, Wikipedia
  is over the 1 MB cap, a Lemmy-to-Lemmy link returns Lemmy boilerplate, and
  the successes include satire and a personal blog). The reliable news domains
  are already sources whose RSS already delivers the articles, so the fetch
  would mostly duplicate or fail while widening the SSRF surface. Matches
  "prefer removing" and "never weaken the fetch guard".
- **Alternatives considered:** Wire it for all extracted links (rejected: the
  evidence above). Wire a narrow owner-approved allow-list (deferred: a taste
  call and maintenance burden; no domain is justified by current evidence since
  the working ones are already sources). Browser-grade UA + licensing for the
  blocked sites (out of scope; would change fetch identity and needs licensing).
- **Status:** accepted (reversible implementation decision within the build
  profile; reopen only with new evidence or an owner-directed allow-list).

## 2026-12-30: ask() searches the full story pool with content keywords
- **Decision:** `ask()` (CLI and /api/ask) selects its answer story from
  every stored story (`load_stories_sorted`), not the feed-display pool,
  and ranks with content keywords (a small English stopword list removed
  from `keywords()` output). Significance still breaks equal-score ties.
- **Why:** Measured: on a pinned 14-question set (scripts/eval_ask.py,
  docs/eval-ask-2026-12-30.md) the current pipeline answered 7/14
  questions with the wrong story. Two causes: `feed_order_with` drops
  significance-0 stories once >= 5 substantive ones exist (a display
  rule ask() should not inherit — the Gemini breach stories score 0 and
  were never candidates), and stopwords ("with" matches nearly every
  story) let high-significance distractors outrank the true answer.
  Full pool + stopword filtering scored 14/14 top-1 with no regression.
- **How:** `content_keywords()` added next to `keywords()` in
  rainbow-core (same len>2 rule minus a stopword list); `ask()` uses it
  and the full pool. Search (`search_fts`), embeddings (`embed_text`)
  and feed ordering keep current behaviour — they would need their own
  evaluation before a similar change.
- **Alternatives considered:** Full pool only (ties on the set but keeps
  stopword noise that produced the current distractor wins); stopword
  filtering inside `keywords()` (rejected: would change embeddings,
  search and clustering too, without evaluation).
- **Status:** accepted (reversible implementation decision within the
  build profile on the recorded evaluation; revert path: ask() back to
  `load_stories` + raw `keywords`).

## 2026-12-30: /search ranks FTS results with bm25
- **Decision:** `search_fts` orders matches by `bm25(stories_fts)`
  (best first). Terms stay as they are (production `keywords()` rule,
  stopwords included; bm25's idf weighting suppresses them). The
  embedding and keyword fallbacks keep their behaviour.
- **Why:** Measured with a pinned 14-question set (scripts/eval_search.py,
  docs/eval-search-2026-12-30.md): today's OR-no-order scan returns no
  legitimate answer in the top five for any question (0/14 top-1/3/5),
  because LIMIT 20 keeps the first twenty index hits, not the best
  twenty, and "google ai code theft" never surfaced the breach stories
  at all. bm25-ranked OR scores 14/14 top-1/3/5; the AND-first variant
  ties it, so the minimal one-clause change ships.
- **How:** One clause added to the existing query in `search_fts`
  (used only by the /search handler). The two existing search_fts unit
  tests keep passing (single-term queries are unaffected by ordering);
  a new test pins multi-term ranking: a story matching every term
  outranks one matching only a common term.
- **Alternatives considered:** AND-then-bm25 (ties on the set, adds a
  second query and a brittle AND requirement); content-keyword terms
  for search (unnecessary — bm25 idf already weights stopwords down,
  verified on the pinned set).
- **Status:** accepted (reversible implementation decision within the
  build profile on the recorded evaluation; revert path: drop the
  ORDER BY clause).

## 2026-12-30: /search maps FTS hits through the full story pool
- **Decision:** The /search handler builds its id-to-story map from
  `load_stories_sorted` (every stored story), not `load_stories` (the
  feed-display pool). FTS-ranked hits are never dropped for being
  feed-display filler. The keyword fallback keeps its current behaviour.
- **Why:** After the bm25 ordering shipped, live search still missed
  the truth: the handler's map came from `load_stories`, whose
  `feed_order_with` filler drop deletes every significance-0 story once
  >= 5 substantive ones exist. The Gemini breach stories score 0, so
  bm25 ranked them first and the map deleted them (live output matched
  the modelled variant exactly). Measured on the pinned 14-question set
  (docs/eval-search-2026-12-30.md addendum, scripts/eval_search.py):
  bm25 + pool filter 7/14 top-1; bm25 + full pool 14/14 top-1/3/5.
  Same root cause as the ask() decision earlier the same day.
- **How:** The handler's `by_id` map is built from `load_stories_sorted`
  via a small `stories_for_ranked_ids` helper (unit-tested: a
  significance-0 true answer among substantive filler survives the
  mapping). Result order stays the FTS bm25 order.
- **Alternatives considered:** Keeping the pool filter and re-scoring
  after the drop (the drop still removes the truth before re-scoring
  can help); changing the keyword fallback too (runs only when FTS and
  embeddings are both empty; would need its own evaluation).
- **Status:** accepted (reversible implementation decision within the
  build profile on the recorded evaluation; revert path: map through
  `load_stories` again).

## 2026-12-30 — Boilerplate: deterministic furniture patterns wired; model pass deferred on false-positive evidence
- **Decision:** Extend `is_boilerplate_paragraph` (rainbow-extract) with
  six evidence-based publisher-furniture patterns: social-follow prompts
  ("follow us on" + platform), video-player captions ("video, " + digit
  + colon timecode), site-nav lines (", external for more news"),
  content warnings ("warning: this story contains"), production credits
  ("additional reporting:"), and localised link blocks ("latest ...
  news & headlines"). Do NOT wire a model pass for caption/headline
  paragraphs yet.
- **Why:** Measured 2026-12-30 (docs/eval-boilerplate-2026-12-30.md):
  the already-loaded local model flagged 378 paragraphs across 15
  fetched articles; 48 of its flags were paragraphs the deterministic
  cleaner kept. A scan of all 38 fetched articles showed the safe
  furniture shapes hit only boilerplate (20 paragraphs, 8 articles,
  zero prose hits), so they are wired deterministically (run 2: agree
  325 -> 341, new-flag 48 -> 34). The remaining 34 flags are caption/
  headline shapes with no safe deterministic rule, and the model also
  over-flagged 3 prose-like paragraphs (false-pos), so a model-only
  pass would drop real content without guards.
- **How:** Patterns live in `is_boilerplate_paragraph`, wired into
  `extract_paragraphs` (shared by `extract_article` and feed parsing).
  Unit test `t07_article_extraction_drops_publisher_furniture_paragraphs`
  covers all six shapes with prose controls. `scripts/eval_boilerplate_model.py`
  mirrors the cleaner and re-measures model-vs-cleaner agreement.
- **Alternatives considered:** Wiring a model pass now (rejected: 3
  false-positives on prose-like lines, no guard designed); a
  punctuation/length heuristic for captions (rejected: real leads like
  174/176 para 0 are short and unpunctuated, so it would delete prose).
- **Status:** accepted (reversible implementation decision within the
  build profile on the recorded evaluation; revert path: remove the six
  patterns from `is_boilerplate_paragraph`).

## 2026-12-30 — Figures: labeled DOI citations skipped by sentence context
- **Decision:** `extract_figures` (rainbow-enrich) skips any sentence
  containing an explicit DOI marker (the bare words "doi"/"dois", a
  "doi:" prefix, or "doi.org" inside a word). No other behavior change.
- **Why:** A clean "10.1095" DOI prefix passes the value-shape check, so
  labeled citations ("doi:10.1095/bmj", "https://doi.org/10.1038/...")
  would render as junk figures with citation fragments as units. The
  improvements.md Open entry scoped this as a standalone review +
  regression-test task. Measured 2026-12-30: zero DOI-ish text in the
  live store (bodies and article texts), so this is a preemptive quality
  guard for science sources whose fetched pages carry citations. Only
  explicit markers suppress a sentence, so surnames ("Doig") and bare
  DOI-looking measurements keep their figures.
- **How:** `is_doi_citation` in rainbow-enrich, checked alongside
  `is_boilerplate` in `extract_figures`. Regression test
  `doi_citation_sentences_never_yield_figures` covers labeled citations,
  surname control, and the bare-measurement control. The model figures
  path is unaffected (its own verbatim grounding guard).
- **Alternatives considered:** Value-shape rules for "10.NNNN" (rejected:
  "10.5 percent" is a real figure); waiting for live evidence (the Open
  entry authorized wiring once reviewed and tested; exposure is zero
  today but science full-text fetches will carry citations).
- **Status:** accepted (reversible implementation decision; revert path:
  drop the `is_doi_citation` check).

## 2026-12-30 — Extractive gists: demote furniture-shaped segment openings
- **Decision:** `extractive_gist` demotes candidate segments that open
  with two or more consecutive capitalised words (a name-plus-heading
  pile) in favour of clean sentences; when every candidate is flagged
  the scored order stands unchanged.
- **Why:** Live story 1578's extractive gist opened with "Willis Student
  performance No year in education ...": a period inside "Daniel J.
  Willis" split the sentence and the next segment started with the
  author surname plus a section heading glued to prose. 1 of 16 live
  extractive gists had this shape; the model path (9 gists) was clean.
  The guard is a processing filter, not a ranking/threshold/prompt
  change.
- **How:** `opens_with_name_pile` + a partition in `extractive_gist`.
  Failure modes are soft by design: a genuine two-capital opener ("Every
  Monday ...", "United States officials ...") is demoted too and a
  runner-up validated sentence takes its place; acronym openers ("NASA
  announces ...") and single-capital openers ("There, that's better ...")
  are untouched; the all-flagged fallback means the guard alone can
  never empty a gist. Regression test
  `s02_extractive_gist_demotes_furniture_piles` covers demotion, the
  fallback, and citation validation. Live repair: story 1578's gist
  deleted and regenerated through the normal job path.
- **Alternatives considered:** abbreviation-aware sentence splitting
  (rejected: "J. Willis" vs. real sentence ends stay ambiguous without
  parsing, and heading furniture sits mid-segment anyway); body-level
  furniture stripping (rejected: changes stored bodies and FTS, too
  broad for one bad gist); deferring on evidence (rejected: the fix is
  bounded, soft-failing, and testable, unlike the deferred caption
  guard which would remove content).
- **Status:** accepted (reversible; revert path: drop the partition,
  iterate `scored` directly).

## 2026-12-30 — Article backlog drain for visible thin stories
- **Decision:** the scheduler tick enqueues up to
  `fetch.articles.backlog_per_tick` (default 5, clamp 0..20, 0 disables)
  article jobs per tick for stories with a < 160-char feed body,
  significance > 0, and no `article_texts` row yet, most significant
  first. The drain rides the `fetch.articles.enabled` master switch.
  The synthetic `Fixture Wire (synthetic)` source is excluded (added
  2026-12-30 after the first drain queued its fake fixture.rainbow.local
  URLs, which could only ever fail and would pollute article_texts with
  failure rows for synthetic data).
- **Why:** measured 2026-12-30: 711 thin stories (< 160 chars), only 32
  with a full article, 678 never attempted. The per-ingest budget
  (max_per_ingest = 5) is first-come first-served over stories inserted
  each run, so it only ever touches the first few stories per source
  order; 125 visible (sig > 0) thin stories — the ones readers see on
  feed and topic pages — had no article and no retry path. The owner
  approved full-article download "where a feed only carries the
  description"; these are exactly that case. The other 553 thin stories
  are significance-0 filler the feed hides, so the drain skips them.
- **How:** `enqueue_thin_article_fetches` + an "article" job kind in
  `run_one_job` (payload = story id; one guarded `maybe_fetch_article`
  attempt, success or a failure row, then commit; the failure row also
  excludes the story from future drains, so one attempt per story).
  Guards unchanged: SSRF check, size cap, no sessions. Unit tests cover
  selection (thin + visible + untried), budget cap, zero-disable, config
  default/clamp, and the guarded-failure commit path. E2E temp home
  (5s ticks): tick 1 enqueued 1 job, attempt recorded "private IP
  blocked" failure, job done, tick 2 excluded the story.
- **Alternatives considered:** raising max_per_ingest (rejected: the
  budget is per-run first-come, raising it does not revisit the backlog);
  draining all thin stories including filler (rejected: 553 hidden
  sig-0 stories, mostly HN/Lemmy stubs, no reading value); oldest-first
  ordering (rejected: significance-first works on what readers see and
  the budget outpaces thin-story arrival, so no starvation in practice).
- **Status:** accepted (reversible; revert path: set
  fetch.articles.backlog_per_tick = 0 or remove the enqueue call).

## 2026-12-30 — Semantic-fallback scan covers the whole partition (bug fix)
- **Decision:** `search_ranked` (the embedding re-rank fallback that fires
  when FTS returns nothing) scores the whole `rainbow-hash-v1` partition.
  It previously took only the first `SEARCH_CANDIDATE_CAP * 4` = 200 rows
  in index order, so once the partition grew past 200 vectors (the live
  store passed that at 561 after the reindex refresh) the fallback
  silently ignored the rest. A generous `EMBEDDING_SCAN_CAP` (20,000)
  remains purely as a pathological safety valve; if it ever trips (only
  reachable with retention disabled over a long period) the newest
  story_ids win, a sensible bias for a news feed.
- **Why:** The T43 decision calls embeddings a "bounded re-rank signal"
  and FTS the primary path; the bound was meant to limit work, not to
  drop most of a grown partition in arbitrary index order. Retention
  already bounds the partition to visible stories (hundreds to a few
  thousand), and a 64-dim dot product over that is sub-millisecond, so
  scanning all of it is the bounded work the design intends.
- **Evidence:** New unit test `search_ranked_scores_whole_partition_not_first_slice`
  builds 260 vectors with the only match at the highest story_id (past the
  old 200-row slice) and asserts it is found; zero vectors score 0 and are
  filtered, so the hit can only come from a full scan. The primary ranked
  path is untouched: `scripts/eval_search.py` still 14/14 top-1/3/5
  (bm25 + full pool) after the change. Gates green (fmt/clippy -D warnings,
  213 tests, validate_build, check_packet). Live: reindex refreshed the
  partition 173 -> 561 visible-story vectors; after deploy /search and
  /feed return 200.
- **Alternatives considered:** keeping cap*4 but ordering by relevance
  (rejected: there is no relevance signal before scoring); raising the cap
  without removing the slice (rejected: still arbitrary truncation, just
  later); hashing-bucket prefilter (rejected: needless complexity while
  retention keeps the partition small).
- **Status:** accepted (implementer, reversible: revert the query and
  restore the slice; no data or config change).

## 2026-12-30 — Backup/restore chunk pause cut from 10 s to 1 ms (performance)
- **Decision:** `cmd_backup`, `cmd_restore` and `run_drill` copy via
  rusqlite's online backup API in 100-page chunks, yielding 1 ms between
  chunks (`BACKUP_CHUNK_PAGES` / `BACKUP_CHUNK_PAUSE`) instead of the
  previous 10 s.
- **Why:** The 10 s pause between 100-page chunks meant a 12 MB database
  (2942 pages) took ~5 minutes of pure sleeping per copy, and the drill
  does two copies. The DB has grown to 12 MB in one day and keeps growing
  until retention bounds it, so this would only get worse. SQLite WAL lets
  the source keep serving while a backup reads, so a 1 ms yield between
  chunks is plenty of politeness; a backup now finishes in well under a
  second.
- **Evidence:** After the change, `rainbow drill` completes in 0.22 s and
  keeps 1773 stories (backup verified, restore round-trip intact);
  `rainbow backup` completes in 0.09 s with `PRAGMA integrity_check` ok.
  Before, a live drill run was killed after 5+ minutes still copying.
  Gates green (fmt/clippy -D warnings, 213 tests, validate_build,
  check_packet). The first automatic backup (tonight 03:15) uses this
  binary and is now assured to run quickly.
- **Alternatives considered:** keeping 10 s (rejected: pointlessly slow and
  worsening with store growth); a 0 pause (rejected: no yield to the source,
  1 ms is a safe polite default); larger chunks (not needed, 100-page chunks
  are fine once the pause is gone).
- **Status:** accepted (implementer, reversible: restore the 10 s pause).

## 2026-12-30 — Fresh head and read-aware visits (S06, owner direction)
- **Decision:** Implement read-aware feed rotation with a frozen visit
  generation. `reads` stores the story revision the reader opened (marked by
  the client on sheet open and story page load through `POST /api/read`;
  opening is the only signal, no dwell/time tracking). `feed_visit` stores one
  active visit's full ranked ordering. A clean visit to page 1 starts a new
  visit only after the refresh window and only when the unseen ordering changed
  (new stories, read state, preferences); explicit `?refresh=1` forces one.
  Read current revisions are excluded from fresh visits before dedupe; a
  corrected revision re-enters. Every page slices the frozen visit ordering,
  so pages of one visit never overlap or shift underfoot. The scheduler no
  longer recomposes the head; the head is recomposed by a reader's visit.
  Read memory cascades with retention. Anchor resume resolves in the active
  visit or opens the story page when no longer in the visit.
- **Why:** Owner asked for the fully built fresh-head behavior. Before this,
  page 1 re-ranked all stories (including already-read ones) after the window,
  and later pages stayed sealed and could duplicate; there was no read memory
  or visit generation. This matches the architecture's `reads` and immutable
  delivered pages and ui.md's "most valuable thing he has not seen".
- **Alternatives:** putting read stories at the tail (rejected: they would
  still reappear forever); per-device visit cookies (deferred: single-owner
  local app, one active visit is the simpler honest unit); scheduler
  auto-recomposition (rejected: breaks the frozen visit when a reader is
  mid-visit).
- **Evidence:** S06 tests and e2e in status.tsv; full gates green.
- **Status:** accepted (owner direction 2026-12-30).

## 2026-12-30 — Reload gives a fresh head; seen-but-unread ranks down
- **Decision:** Default `ingest.head_refresh_secs` changed from 600 to 0, so
  an ordinary clean reload recomposes the head immediately whenever the
  unseen/seen ordering changed; a positive config value restores a minimum
  window. Add `seen` memory (SCHEMA v6) updated by the client only when a
  card is at least half visible on screen (IntersectionObserver threshold
  0.5, POST `/api/seen`). Fresh-visit ordering excludes read current
  revisions and ranks seen-but-unread current revisions below all unseen
  stories, preserving significance order inside each group. Reading history
  reset clears reads, seen and the visit; retention cascades seen.
- **Why:** Owner live feedback: reload still showed previously seen cards,
  endless scrolling is wanted instead of paging, and stories merely seen in
  the feed (not opened) should not keep dominating the next reload. Only
  actually visible cards are marked, never rendered-but-unseen cards.
- **UI order:** story page and sheet put gist and how-coverage-differs above
  the full text and timeline before the prose, matching `docs/ui.md` §6;
  figures render their verbatim source sentence (max 4); scheduler enqueues
  visible-story gists and visit comparisons broadly within the daily budget.
- **Status:** accepted (owner direction 2026-12-30).

## 2026-12-30 — Local LLM budgets raised for the live owner config (owner)
- **Decision:** Raise `model.<task>.daily_limit` to 500 for each model-backed
  live task (ask, research, summary, comparison, cluster) in
  `~/rainbow/data/config.toml`. The code fallback for omitted keys stays 10;
  fresh installs keep the conservative default until configured.
- **Why:** Owner direction 2026-12-30: Qwen4 is fast with large context and
  essentially free to run locally; the old 10/day cap exhausted summary and
  cluster budgets early each day and forced extractive fallbacks.
- **Evidence:** live `rainbow validate` reports all five daily_limit=500 and
  all providers available. Guardrails unchanged: loopback/local-only, extracts
  fallback when unreachable, no model on the feed read path.
- **Status:** accepted (owner direction 2026-12-30).

## 2026-12-30 — Story identity is the feed's link element (bug fix)
- **Decision:** A story's URL comes only from the feed item's link element:
  RSS `<link>` text, Atom `<link href="..."/>` (rel="alternate" first, then a
  link with no rel), or JSON Feed `url`. A link found inside the article
  content is never used as a story URL. An Atom entry without a usable link
  element yields no story URL rather than a wrong one.
- **Why:** `parse_feed` fell back to the first `href` in an entry when the
  Atom `<link>` element had no inner text. Chalkbeat's feed opens every
  article body with a banner that links to a Google preferences page, so
  every Chalkbeat article was stored under one of two Google URLs. One row
  accumulated revision 1,376 with unrelated article bodies, each flagged
  `Corrected`; 1,438 revision rows (8 MB, half the database) held duplicated
  text; every real Chalkbeat article was lost from the feed.
- **How:** `atom_entry_link` in `rainbow-extract` reads real `<link` tags only
  (http(s) only); the href fallback is removed. Tests cover the Chalkbeat
  shape and the rel precedence. Live repair: the two bogus rows and their
  revisions were deleted after a verified backup
  (`backups/rainbow-20261230-205157-manual-atomfix.sqlite3`).
- **Status:** accepted (bug fix, `e413aa5`). Follow-ups G1-G5 in
  `docs/build/overnight-tasks.md`.

## 2026-12-30 — Story page: minimal correction badge, no redundant notices
- **Decision:** The story page and sheet keep the small `Corrected` badge,
  the changed-since-read hint and the collapsed previous-versions list. The
  explanatory "Correction: this story has been updated..." card and the
  "Publisher description only" notice are removed.
- **Why:** Owner feedback 2026-12-30: the badge already says it; the
  description notice appeared on nearly every story and said nothing useful.
  The reading page should be Rainbow's own clean brief, not an aggregator
  wall (direction recorded in Phase F tasks).
- **Status:** accepted (owner direction 2026-12-30).

## 2026-12-30 — Bound `story_revisions` growth (G1)
- **Decision:** Once a day (scheduler gate `last_revision_bound`, plus the
  manual `rainbow maintain revisions`), bounding runs over
  `story_revisions`:
  1. **Stub old revisions.** For every story that is not saved, keep the
     newest 5 revisions in full (body + summary) and clear `body`/`summary`
     on older ones, keeping `id`, `story_id`, `revision`, `url`, `title`,
     `source` and `saved_at`. The audit trail ("what changed, when, under
     which title") stays honest; the stored text of superseded versions is
     dropped.
  2. **Saved stories keep everything.** Any revision of a story with a row in
     `saved` is never stubbed.
  3. **Orphan sweep.** Revisions whose story no longer exists (pruned or
     deleted) are dropped once their own `saved_at` is older than 30 days.
     Per-story prune time is not recorded, so the revision's snapshot time is
     a documented approximation: an orphan snapshotted recently survives 30
     more days, which only delays cleanup and never loses data early.
- **Why:** Every body change snapshots the full old body forever (the
  Chalkbeat bug left 1,438 rows / 8 MB of duplicated text; `e413aa5`). Live
  store 2026-12-30: 583 revisions (~593 KB of bodies), growing with every
  correction. Citations embed their excerpts inline in
  `story_summaries.citations` (JSON) and cascade-delete with the story, and
  the only production reader of `story_revisions` is the story page's
  collapsed prior-versions list (`revision,title`, LIMIT 5), so stubbing old
  bodies breaks no verification path and no rendering.
- **How:** `bound_story_revisions(conn, now, keep_full=5, orphan_days=30)` in
  `rainbow-store` (idempotent: stubbing clears bodies, the `body<>''` guard
  makes re-runs cheap); wired into the scheduler tick next to
  `auto_prune_if_due` so it runs even when retention is disabled, into
  `cmd_maintain revisions`, and `rainbow health` gains revision row count and
  body bytes. Tests cover: newest-5 kept, older stubbed, saved story
  untouched, orphan older/newer than 30 days, idempotence.
- **Status:** accepted (agent-decidable within build profile, per the G1 task
  text). No schema change; no ranking/prompt change.

## 2026-12-30 — Skip question-form forum threads at ingest (J2)
- **Decision:** Items from true forum feeds (`news.ycombinator.com`,
  `lemmy.world`, `lobste.rs`) whose title is question-form (ends with `?` or
  starts with `Ask HN:`) are skipped at ingest with a per-feed warning count.
  News sites are never filtered this way; Slashdot/Kottke are not in the
  forum set because their question headlines can be genuine titles.
- **Why:** Evaluation `docs/eval-community-threads-2026-12-30.md`: 11 of 307
  community stories are question-form; all 11 hand-checked as discussion
  threads ("Ask HN: ...", "What was your reddit-related breaking point?"),
  none is a news item. Link-only HN posts are rejected as a rule (they are
  sig-0, invisible to the feed, and the filter would retire the source and
  its article-fetch promotion path). The separate finding that Lemmy
  commentary titles score sig 45-70 and surface in the feed head belongs to
  the blocked significance-scorer owner decision, not to ingest.
- **How:** `is_forum_thread(source_url, title)` applied in `cmd_ingest`
  after `parse_feed`, before the G2 collapse guard; unit tests cover forum
  question titles, news question headlines, non-question forum items and the
  `Ask HN:` colon form. Existing thread rows age out via retention; nothing
  is deleted.
- **Status:** accepted (agent-decidable: deterministic ingest filter, no
  ranking/prompt/threshold change; evaluation recorded).
## 2026-12-30 — Feed day dividers follow the host's local day (G15)

- **What (G15, 2026-12-30):** feed day dividers ("Today" / "Yesterday" /
  "Monday, Dec 28") follow the host's local calendar day, not UTC. The
  owner lives on US Eastern time; a UTC boundary labelled the owner's
  whole evening as "Yesterday" (verified live: 22:15 EST is already the
  next UTC day).
- **How:** `local_offset_secs()` reads `date +%z` once per process
  (cached in a `OnceLock`, UTC fallback when unreadable) and
  `unix_day_local()` applies it to every timestamp. The current offset is
  applied to all timestamps, so a story within an hour of local midnight
  across a DST change can land on the neighbouring day; retention (30-day
  default) bounds that window and the cost is one mislabelled divider for
  a few hours, twice a year. Sealed pages stay byte-identical because the
  anchor day comes from the frozen visit and the offset is host-stable.
- **Status:** accepted (agent-decidable: presentation only, no
  ranking/prompt/threshold change; e2e + unit tests and four screenshots
  in /tmp/opencode/g15-shots record the evidence).

## 2026-12-30 — "Since you were last here" catch-up digest (G16)

- **What (G16, 2026-12-30):** the feed promises a returning reader a
  "since you were last here" recap (docs/ui.md "Away two weeks"). A page-1
  digest now lists the top stories that arrived since the previous visit,
  with one "Mark all as seen" action. Deterministic, no model.
- **How:** `feed_visit.since` stores the previous visit's `created`, carried
  over by `start_visit` on every recomposition (0 on a first visit, so the
  digest is hidden until the reader has actually been away). The digest is
  the top 10 stories published in `(since, visit.created]` that are neither
  read nor seen, ranked `significance DESC, published DESC, id DESC`.
  Bounding by the frozen `visit.created` keeps the page sealed: stories
  arriving mid-visit join the next digest, not this one. Read+seen exclusion
  makes the "Mark all as seen" button (POST `/api/seen`, the existing
  endpoint) clear the digest consistently. No time-gap gate: the digest only
  appears when there is genuinely something new since the last visit, so a
  quick return with no new stories shows nothing. The digest is a compact
  labelled list, not full cards, so it reads as a recap and the feed's own
  seen-on-scroll behaviour does not auto-clear it (its items are not
  `.card`s); the explicit button is the catch-up action.
- **Status:** accepted (agent-decidable: additive presentation feature; the
  digest ranking is a new, inspectable query, not a change to the feed head
  ranking, prompts or thresholds; 3 unit + 1 e2e tests and four
  light/dark x desktop/mobile screenshots in /tmp/opencode/g16-shots record
  the evidence).

## 2026-12-30 — Reading position restore via sessionStorage (G17)

- **What (G17, 2026-12-30):** `docs/ui.md` promises a reload restores the
  reader's position in the feed. Implemented client-side: the first-visible
  story id is saved to `sessionStorage` (throttled on scroll, feed pages
  only) and on load the feed scrolls back to it, appending pages through the
  existing infinite-scroll loader when the story sits beyond page 1 (capped
  at six appends; if the story has left the visit the feed stays at the top,
  honestly).
- **Why sessionStorage and not `?anchor=<id>`:** the feed already uses
  `anchor` for sealed-page pagination (I06), so reusing it for position would
  conflate two meanings and leak scroll state into shareable URLs. A URL
  anchor would also fight the fresh head: a read-aware recomposition can
  reorder the visit, and the position story is then found by id wherever it
  now sits. sessionStorage keeps position per tab, per session, never shared,
  never sent to the server, and clears when the tab closes.
- **Interaction with the fresh head (S06):** the head still decides which
  stories lead; restore only finds the saved story in the (possibly
  recomposed) visit and scrolls to it. No redirect, no URL change, sealed
  pages unaffected.
- **Status:** accepted (agent-decidable: presentation only; acceptance is the
  browser check `scripts/reading_flow_check.py`, now wired as the G17 case of
  `scripts/check_packet.sh`; position-restore screenshot in
  /tmp/opencode/reading-flow).

## 2026-12-30 — Prompt version registry (G29)

- **What (G29, 2026-12-30):** every prompt returned by `prompt_for(task)`
  carries a version string (`ask@1`, `research@1`, `figures@1`,
  `summary@1`, `comparison@1`, `cluster@1`). Each version must appear in
  this file or `docs/synthesis.md` before it ships. The test
  `g29_every_prompt_version_has_a_decision_entry` scans the prompt source
  for `task@N` strings and fails the build on an undocumented one, so a
  prompt bump without a recorded decision cannot land silently.
- **Current registry, today:** `ask@1`, `research@1`, `figures@1`,
  `summary@1`, `comparison@1` are first versions (no history to record);
  `cluster@1` is the wording evaluated in
  `docs/eval-clustering-2026-12-30.md` (S05).
- **Why:** prompts are product behavior. The version string lives in code
  next to the prompt text; this log is where the why lives. A bump is a
  product change and needs an entry like any other decision.
- **Status:** accepted (process rule; enforced by test).

## 2026-12-30 — Guarded transitive closure for model SAME clusters (H2)

- **What (H2, 2026-12-30):** `model_same_set` now closes cached SAME
  verdicts transitively: connected components of the SAME-pair graph are
  joined into all internal pairs, but only when the component contains no
  explicit DIFFERENT verdict and has at most 8 members. Ineligible
  components keep today's direct-verdict behaviour. The closure is built
  once per call and consumed by `dedupe_versions`,
  `related_versions`/`comparison_cluster` and the story-page related
  list, which already read this one set.
- **Why:** pairwise verdicts are not transitive on their own: A-B and
  B-C judged same left C unmerged with A whenever A-C was never judged.
  Evaluated on the live snapshot in
  `docs/eval-cluster-closure-2026-12-30.md`: naive closure would merge
  19 pairs the model explicitly rejected (two components contain
  DIFFERENT verdicts inside), so the guard is required, not optional.
  With the guard: +1 merge on live data (4-token title overlap), zero
  contradictions. The size cap guards pathological chains and the
  O(n^2) pair explosion inside one component; it never bites on current
  data (largest eligible component is 3).
- **How:** union-find over SAME edges in `model_same_set`; a component
  is eligible only when no internal pair has verdict=0 and its size is
  <= 8; output = direct SAME pairs union eligible-component pairs.
  Tests: 3-node chain closes; explicit DIFFERENT inside the chain blocks
  the closure merge (and dedupe keeps the far member); 9-member chain
  falls back to direct pairs while an 8-member chain closes.
- **Status:** accepted (behaviour change, evaluated first per the
  ranking/prompt/threshold rule).

## 2026-12-30 — URL canonicalization for dedupe comparison (H6)

- **What (H6, 2026-12-30):** adopted the proposal in
  `docs/proposals-url-canonicalization-2026-12-30.md`: a pure
  `canonical_compare_key` (lowercase scheme/host, strip fragment and
  trailing slash, drop a fixed tracking-param list, keep content params)
  used for dedupe **comparison only** — `collapse_feed_items` keys,
  `dedupe_versions` kept-URL lookups, and `model_same_set` judgment-key
  loading. Stored URLs and `insert_story` identity are never rewritten;
  merging variant rows stays an owner decision.
- **Why:** the same article arrives with `utm_*`/`fbclid`/trailing-slash
  variants from different feeds, creating extra rows and duplicate feed
  cards. Live check 2026-12-30: 48 of 2,193 stories carry tracking
  params, but canonical regrouping finds zero collisions today, so
  comparison-only canonicalization is safe now and the param list can
  shrink later without a migration.
- **Risks recorded:** two real URLs could collide if they differ only by
  a stripped param or slash (tracking-only list + tests mitigate);
  cached verdicts on variant pairs widen to canonical pairs (H2 guards
  still apply); reads on a hidden variant do not transfer (documented).
- **Status:** accepted as a proposal; implementation is a follow-up
  packet, not part of H6.

## 2026-12-30 — Model-written story timeline (F2)

- **What (F2, 2026-12-30):** the summary prompt bumps to `summary@2`: the
  model returns JSON `{summary, timeline}` where the timeline is 2-5 short
  dated factual lines or `NONE`. Entries are grounded against the stored
  text (dates, numbers, proper nouns verbatim, with typographic
  normalisation); ungrounded entries are dropped and a story with no
  grounded entry gets no timeline. `NONE` suppresses the timeline with no
  extractive fallback. The timeline is stored in a new
  `story_summaries.timeline` column (idempotent migration), pinned to the
  story revision, rendered in the gist panel above the prose, and produced
  only by the summary job — never on the read path.
- **Why:** the extractive timeline fires on 10/10 live stories in the eval
  (docs/eval-timeline-2026-12-30.md), including the essays, roundups and
  book lists the owner says read oddly, and its entries are raw unordered
  sentences. On the three true event sequences the model timeline is
  clearly better (concise, ordered, dated); it suppresses exactly the
  non-event pieces. Grounding: 25/25 model entries ground once apostrophe/
  quote/dash normalisation is applied (every strict-checker flag was a
  curly-vs-straight apostrophe; no hallucinated dates, numbers or names).
- **Deviation recorded:** the task text said "NONE or model unavailable ->
  extractive fallback". The eval shows a NONE-fallback would re-show the
  timeline on exactly the essays that motivated F2, so NONE suppresses;
  the extractive fallback (>=2 distinct dated sentences) is kept only for
  honest degradation: model unreachable, INSUFFICIENT, or an unparseable
  reply.
- **How:** `generate_summary` parses the JSON reply, runs the existing
  sentence guard on the summary, and grounds each timeline entry with a
  new `timeline_entry_grounded` (typographic folding, verbatim substring
  checks for years/months, 2+ digit numbers, 4+ char proper nouns);
  `write_summary` stores the grounded entries as JSON; `summary_for` and
  the gist panel render them above the prose; a corrected revision (row
  revision != story revision) shows no timeline.
- **Status:** accepted (prompt change evaluated first per the
  ranking/prompt/threshold rule; `summary@2` registered below in the
  prompt-version registry entry's spirit — see the G29 registry test).

## 2026-12-30 — Rethink "Passages it rests on" (F3)

- **What (F3, 2026-12-30):** the aggregate `<details>` "Passages it
  rests on" in the gist and comparison panels is replaced by a quiet line
  ("Checked against the original text." / "Checked against the sources'
  stored text.") with a small inline "show passages" disclosure holding
  the same escaped, validated excerpts. Citations stay stored in
  `story_summaries.citations` / `story_comparisons.citations` for audit.
  No prompt change.
- **Why:** owner feedback: the aggregate list confused readers and the
  owner often just opens the original anyway. On the story page the
  article the gist quotes sits right below the panel, so the list restated
  visible text. Prototyped on live stories 906/680/1925/405 plus one
  comparison, light and dark screenshots (`/tmp/opencode/f3_proto.py`):
  option A ("Direct quotes from the original", prominent) rejected —
  same redundant excerpts shown louder, and mined excerpts can carry URL
  fragments or boilerplate (906's first quote opened with a URL slug).
  Option C (hybrid with quoted spans) rejected — quoted-span detection on
  model prose false-positived in the prototype (a shown "quote" was not a
  quote). Option B keeps the grounding signal, keeps the audit trail
  behind a less prominent disclosure, and removes the noise.
- **How:** `gist_html` and `comparison_html` emit a `.checked-line`
  paragraph with `<details class="cites cites-quiet">`; CSS adds the quiet
  styles; no citations render no line; old or corrupt citations rows
  degrade quietly (`summary_for` parse default). Tests:
  `f3_quiet_grounding_line_replaces_aggregate_passages_list` (quiet line,
  disclosure, escaping, corrupt rows, comparison parity) plus a temp-home
  e2e (fixture served; page shows the quiet line and disclosure, no
  aggregate list).
- **Status:** accepted.

## 2026-12-30 — Comparison evidence pinning when a cited member revises (F10)

- **What (F10, 2026-12-30):** a stored comparison renders only while every
  cited member's citation still verifies against the current store: cited
  story present, its revision equal to the citation's, and the excerpt
  re-verifiable at exact offsets against `display_body`. Any failure makes
  the comparison stale: `comparison_for` returns None (hidden), and a
  scheduler sweep (`sweep_stale_comparisons`, once per tick, before the
  comparison queue pass) drops the stale row so the story re-qualifies for
  a fresh comparison. The read path never mutates.
- **Why:** D2 found comparison 598 (story revision 1) citing story 505
  revision 1 whose fetched article text was later overwritten by 505 rev2's
  fetch; the excerpt could no longer be re-verified from the store. Two
  options: snapshot cited evidence text with the citation row, or hide and
  re-queue. Hide/re-queue chosen: a snapshot would keep the audit trail but
  still render comparison lines that may contradict the updated source;
  hiding matches how the gist handles revision bumps (G3: a stale gist is
  hidden, never rendered), and the queue pass regenerates from current
  text.
- **How:** `comparison_stale` checks each citation; `comparison_for`
  filters through it; `sweep_stale_comparisons` drops stale rows in the
  tick with `cmp_dropped` telemetry.
- **Status:** accepted. Tests:
  `f10_comparison_hides_when_cited_member_revises` (fresh grounded;
  revision bump stale+hidden+swept; body overwritten at same revision
  stale).

## 2026-12-31 — Per-kind job leases
- **Decision:** the job lease is set at claim time from the kind's
  worst-case handler duration: 150 s for the model kinds (research,
  summary, comparison, cluster), 90 s for article fetch, 15 min for
  ingest, 60 s for everything else. Replaces the flat 60 s lease.
- **Why:** one model call allows 120 s of curl time plus a 10 s
  model-name lookup, so a legitimate slow run outlived its own 60 s
  lease: the job was reclaimed and re-run (spending the model budget
  twice) and the original worker's commit was then rejected as stale,
  failing a job that had actually succeeded. Article fetches are
  clamped to 5..60 s by config, equally at the edge. The lease now
  covers the worst case; crash recovery is unchanged (claim reclaims
  an expired lease; `rainbow health` flags one past expiry + 120 s;
  shutdown requeues owned leases immediately).
- **Alternatives considered:** heartbeat renewal during handler runs
  (the original architecture.md wording). Rejected for now: handlers
  are single blocking calls, and renewal would need a side thread per
  running job with its own DB connection — new machinery for the same
  coverage. architecture.md now describes the implemented policy. If a
  future handler becomes long multi-phase work, revisit renewal.
- **Status:** accepted. Test:
  `w05_lease_covers_the_kind_worst_case` pins the per-kind lengths;
  `w05_job_lease_reclaim_and_stale_reject` (reclaim mechanics, now on
  the 60 s default kind) unchanged in behaviour.

## 2026-12-31 — SQLite upgrade: rusqlite 0.32 -> 0.41 (RUSTSEC-2026-0459)
- **Decision:** upgrade rusqlite 0.32 -> 0.41 (libsqlite3-sys 0.30.1 ->
  0.39.1, bundled SQLite now 3.54.1), fixing RUSTSEC-2026-0459 /
  CVE-2026-119375 (medium): uninitialized WAL page-cache memory could be
  disclosed to readers. Add a "Supply-chain audit" CI step (`cargo install
  cargo-audit --locked; cargo audit`) so dependency vulnerabilities are
  caught on every push/PR.
- **Why:** found while building the cargo-audit CI step (an open task from
  the architecture-doc audit). The audit immediately flagged the bundled
  SQLite: Rainbow bundles SQLite and runs WAL, exactly the configuration
  the CVE describes. The fix is not available on the 0.32 line.
- **Alternatives considered:** suppressing the advisory (rejected: the
  vulnerable path is Rainbow's own data layer); switching to system SQLite
  (rejected: bundled is the portability property, and system versions vary
  per machine); cargo deny (deferred: audit covers the vulnerability
  surface and the tree is small).
- **Status:** accepted. Evidence: `cargo audit` exits 0 (49 deps, down
  from 62); zero API breakage (workspace compiles unchanged); 403 tests 0
  fail; temp-home smoke (init/health/backup/drill round-trip 12 stories,
  WAL confirmed). ADR recorded here because the upgrade changes the data
  layer's engine version.
## 2026-12-31 — Rate limits on the expensive endpoints
- **Decision:** fixed 60 s window rate limiting, per process, on the four
  endpoints with external cost: `/api/pair` 10/min (existing, unchanged),
  `/api/ask` 20/min, `/api/research` 20/min, `/api/sources/discover` 6/min.
  Over the window is a 429 with a JSON error. The existing pairing limiter
  generalised to `window_rate_allowed(state, now_ts, limit)`; limit 0 means
  "off".
- **Why:** found in the security review after robots.txt and cargo audit:
  the live bind is 0.0.0.0 (phone access) and these endpoints were
  unthrottled. Ask scans the corpus and may call the model (spending the
  shared daily budget); research enqueues a model job per POST; discover
  performs an outbound fetch per request. A hammering client could degrade
  feed latency or exhaust the budget meant for legitimate jobs. The limits
  are generous for human use on a home LAN and bound sustained abuse.
- **Evaluation:** this is abuse mitigation, not a ranking/prompt/content
  threshold change - no story's order changes. The numbers come from
  reasoning about human use rates versus per-request cost, not a ranking
  eval; if a legitimate user ever hits a 429, the limits are constants in
  main.rs, tunable without a rebuild of policy.
- **Why not per-IP or per-connection:** per-connection state resets on
  reconnect, so a curl-per-request abuser passes freely; a per-IP map needs
  eviction and a bound for marginal gain at single-user LAN scale. The
  process-wide fixed window is what the pairing limiter already does and it
  holds across reconnects.
- **Alternatives considered:** no rate limit (rejected: the 0.0.0.0 bind
  makes CPU and budget exhaustion reachable from the LAN); auth-gating the
  endpoints (that is T06, owner decision pending - rate limits are
  complementary, not a substitute); a Retry-After header (deferred: clients
  show the error text, and 429 suffices at this scale).
- **Status:** accepted. Evidence: unit tests (window boundary, per-endpoint
  independence, limit-0), a bundle test pinning researchSheet's immediate
  error display, and smoke_clean.sh pinning the 429 path for all three new
  endpoints over HTTP on a temp home (first request passes, limit+1 gets
  429). Mutation-proven twice: the boundary flip reddens the unit test;
  removing the ask gate reddens the hammer (22x200 instead of 20x200+429).
  Gates: fmt, clippy -D warnings, 404 tests 0 fail, validate_build,
  check_packet, smoke_clean ok.

## 2026-12-31 — Metadata-only revisions stay revision-neutral (T47)

- **Decision:** a re-ingest of an existing URL whose body is unchanged but
  whose title or summary changed updates the stored text, the FTS index,
  and the recomputed significance baseline, without bumping the revision,
  without writing a story_revisions snapshot, and without setting the
  correction flag. This keeps the I04 semantics pinned by
  `i04_same_url_revises_and_distinct_urls_stay_separate` while fixing the
  F3 defect that title-only re-ingests left stale FTS terms and a stale
  significance score.
- **Why:** revisions and snapshots exist to track article-text corrections;
  a headline refresh is metadata. But the search index and the significance
  score describe the stored text, so they must follow it or search ranks
  stale terms. Significance is recomputed from the stored text on
  re-ingest only; first inserts keep the pipeline-provided score (the
  parser already scores parsed text, and fixture seeds carry curated
  values). The duplicate-body independence scan result is now also
  persisted on the conflict update, matching what the insert path already
  computed.
- **Status:** accepted. Evidence: extended `i04_fts_matches_after_insert_and_revision`
  (title-only reindex, no revision bump) and
  `i04_same_url_revises_and_distinct_urls_stay_separate` (baseline
  significance on insert, significance follows a marker title, no snapshot).

## 2026-12-31 — Structured figure spec with verbatim grounding (T84)

- **What:** `feature.charts` adds a second model call in the figures job
  (`figures-chart@1`) that asks for chart rows as a JSON array
  `{type: "bars"|"timeline", label, value, unit, sentence}`. A row is
  stored only if its `sentence` appears verbatim in the story's shown body
  and its `label`, `value` (and `unit`, when non-empty) each appear in that
  sentence. Validated rows land in a new `story_figures.spec` column
  (idempotent migration, default `'[]'`); malformed JSON or no accepted row
  leaves the spec empty and the existing extractive `figures` JSON stays the
  fallback. No model-authored SVG is stored or drawn; the code draws from
  grounded rows (T85).
- **Why:** charts need numbers a reader can verify. Requiring the sentence
  verbatim and the label/value/unit inside it means every plotted value is
  one the article already states, so a wrong or invented number cannot reach
  the chart. The spec column is additive: the extractive figures path is
  unchanged, and the column rides the existing row-level retention cascade.
- **Status:** accepted. Evidence: `figure_spec_rejects_ungrounded_rows`
  (grounded rows kept; ungrounded sentence/label/value/type and malformed
  JSON rejected) and the existing figures retention test still passing with
  the new column.

## 2027-01-01 — Remove the "Since you were last here" digest
- **Decision:** Remove the G16 catch-up digest from feed page 1 (code,
  CSS, JS action and its tests). The `feed_visit.since` column stays for
  history but nothing renders from it.
- **Why:** owner feedback: a clean visit recomposes immediately, so new
  stories show up at the top of the feed anyway and the digest adds no
  value.
- **Alternatives:** keep as-is; gate behind a feature flag.
- **Status:** accepted (owner said to get rid of it).

## 2027-01-01 — Remove the in-product design study
- **Decision:** Remove the `/design` page, its `design.js`/`design.css`
  assets, the nav link, the settings row and the tests that pinned them.
  `docs/design-study.html` and `docs/design-study.md` stay as historical
  record.
- **Why:** owner feedback: the study is pointless now; the reading/index
  layouts and light/dark themes already carry the design directions, and no
  competing design ideas surfaced that would justify keeping it.
- **Alternatives:** keep the page as a reference tab.
- **Status:** accepted (owner proposed removal; implementer had no ideas to
  compare).

## 2027-01-01 — Reader tools fully expanded by default
- **Decision:** The "Reader tools" disclosure on the story page and in the
  reader sheet ships with the `open` attribute (still collapsible, but open
  by default).
- **Why:** owner feedback: collapsed-by-default was not intuitive and the
  tuck itself did not seem necessary.
- **Alternatives:** remove the disclosure entirely (kept collapsible to stay
  reversible).
- **Status:** accepted (owner instruction 2027-01-01).

## 2027-01-01 — On-demand gist enqueue on story view
- **Decision:** Viewing a story whose stored text is at least 160 chars and
  which has no current-revision summary enqueues one summary job (deduped per
  story per day, daily model budget still gates calls, thin stories never
  enqueue). The page renders without the gist until the worker processes it.
- **Why:** the head backlog (`enqueue_visible_summaries`) only reaches
  visible (sig > 0) stories, so search hits and deep links to invisible
  stories stayed gist-less forever. Owner asked for gists to be available
  more consistently. Verified 2026-12-31 store: all 873 visible stories with
  text already had gists; the 1096 thick stories without one were all
  invisible.
- **Alternatives:** raise the head-backlog cap to cover invisible stories
  (wastes budget on stories nobody reads); leave as is.
- **Status:** accepted (owner direction 2027-01-01).

## 2027-01-01 — Reader sheet and full page stay separate (deferred)
- **Decision:** No change now. The sheet keeps its swipe gestures and the
  full page stays the canonical URL.
- **Why:** owner likes the swipe left/right but sees value in canonical
  pages; will revisit.
- **Status:** deferred by owner 2027-01-01.

## 2027-01-01 — Home-screen web app (PWA)
- **Decision:** Every page carries a web app manifest, theme-color, and
  apple-touch-icon hooks, and the manifest plus three install-size icons
  (svg, 192, 512) serve from `/assets/`. "Add to Home Screen" on iOS and the
  Chrome install prompt on Android now work; the app opens standalone on
  `/feed`.
- **Why:** owner asked for a home-screen web app. Icons replicate the
  favicon design (rounded slate tile, two bars) so the install tile matches
  the browser tab.
- **Alternatives:** a generated favicon-only set (lower quality install
  tiles); a service worker for offline (deferred: the feed is live news,
  offline value is low and caching complicates invalidation).
- **Status:** accepted (owner instruction 2027-01-01). Android home-screen
  install still needs HTTPS; LAN HTTP offers iOS Add-to-Home-Screen now.

## 2027-01-01 — Lemmy content adapter
- **Decision:** Article fetch for a `lemmy.world` `/post/<id>` URL calls the
  instance's public APIs (`/api/v3/post?id=` for the post and
  `/api/v3/comment/list?post_id=` for the thread; the post response carries no
  comments) and stores the post body plus the top comments as the story text,
  behind `feature.lemmy_threads` (default off). The host allowlist is explicit
  (`["lemmy.world"]`) because other sites (abc7ny.com and others) also use
  `/post/` paths.
- **Why:** owner asked for a Lemmy content adapter. Lemmy is open (robots
  only blocks account paths; the post API is public), unlike Reddit which is
  fully blocked. 660 Lemmy stories exist in the store, 396 thin.
- **Alternatives:** hotlinking Lemmy comments (no stored text); a general
  ActivityPub adapter (out of scope now).
- **Status:** accepted (owner instruction 2027-01-01); pending live testing.

## 2027-01-01 — Aggregate request telemetry
- **Decision:** A `/stats` JSON route reports uptime, per-feature on/off for
  the known experiment flags, per-route request count / avg / max latency,
  today's model budget claims vs limits, queued job counts by kind, and the
  stored asset count. Route labels collapse numeric path segments to `{id}`;
  no reader data, query strings, story ids or headers are recorded or
  exposed. Counters are in-memory only (reset on restart).
- **Why:** owner wants to judge live experiments with numbers from the real
  service. Aggregate-only keeps it privacy-safe on a public repo and a LAN
  service.
- **Alternatives:** per-request logging (privacy risk, disk cost); a full
  metrics backend (overkill for a local reader).
- **Status:** accepted (owner instruction 2027-01-01).

## 2027-01-01 — Visual feed: server-stored lead images
- **Decision:** Each visible story may carry one lead image. A `thumb` job
  (opt-in via `fetch.images.enabled`, per-tick drain `backlog_per_tick`,
  total bound `max_stored`) fetches the page, extracts the lead image
  (og:image / twitter:image / first img), downloads it through the same
  SSRF-pinned hop-by-hop guard with an 8 MB ceiling, sniffs the magic bytes
  (jpeg/png/webp/avif only), re-encodes through ffmpeg to a bounded 800px
  jpeg (stripping metadata and any embedded content), probes dimensions, and
  registers a local asset with credit and origin. Feed cards render it lazy,
  async-decoded, with width/height reserved, behind `feature.images`
  (default off). `/media/<id>` stays pairing-gated for non-loopback peers.
- **Why:** owner asked to make the feed more visual and to think through
  perf/storage/security. Server-side fetch beats hotlinking on privacy
  (no leak of reader IP to publishers) and link-rot; re-encode bounds size
  and strips anything scriptable; one size per story keeps storage and
  bandwidth predictable.
- **Alternatives:** hotlinking publisher images (privacy + link-rot);
  storing original bytes (unbounded size, embedded content risk).
- **Status:** accepted (owner direction 2027-01-01); pending live testing.
  Phone needs one-time `/pair` pairing for LAN `/media/` images.

## 2027-01-01 — Model budget raise: cluster 2000/day, figures 1500/day
- **Decision:** owner direction after the first full day of `/stats`
  telemetry: `model.cluster.daily_limit` 1000 -> 2000 and
  `model.figures.daily_limit` 500 -> 1500. summary (1500), comparison, ask
  and research stay at their current limits.
- **Why:** cluster ran ~57 model calls/h (449 used by 07:50), on pace to
  exhaust 1000 by late afternoon; figures had an 830-story charting backlog
  at ~31 calls/h, exhausting 500 by mid-afternoon. Exhaustion is silent:
  clustering stops merging duplicates and charts fall back to extractive
  numbers without any visible cue. GPU was never the bottleneck (measured
  190-220 tok/s decode on 2026-12-31 while budgets were binding).
- **Alternatives:** leave limits and accept partial coverage; raise the
  per-tick job caps instead (rejected: the tick caps smooth GPU load, the
  daily limits were the binding constraint).
- **Status:** accepted (owner instruction 2027-01-01); live config updated,
  backups kept.

## 2027-01-01 — Remove the code-drawn SVG charts (feature.charts)
- **Decision:** owner direction after inspecting a live chart (story 208,
  climate highs/lows): remove the `charts` feature entirely. The
  `figures-chart@1` prompt, the grounded-spec pipeline (`SpecFigure`,
  spec JSON, grounding checks), the SVG drawing code, the chart CSS and
  the `feature.charts` flag are all deleted. The extractive/model figure
  list (grounded number sentences, `figures@1`) is untouched and remains
  the only figures rendering.
- **Why:** the rendered chart was not usable: labels collided with bars
  and values, the unit was doubled ("0.4% %"), and rows with different
  units (percent vs gigawatts) were plotted on one shared scale with a
  footer claiming a single unit. Bars of incomparable quantities invite
  false comparisons. The grounded typed-sentence list carries the same
  facts without the false comparison.
- **Alternatives:** keep charts restricted to single-unit stories
  (rejected for now: the pipeline cannot reliably tell unit equivalence,
  and the owner judged the value low); improve label layout only
  (rejected: does not fix the mixed-units problem).
- **Status:** accepted (owner direction 2027-01-01). The legacy
  `story_figures.spec` column stays in the schema (harmless, nothing
  reads it); old spec rows are simply ignored. `feature.charts` removed
  from the live config. Timelines audit (owner request, same day): 75
  stories carry timelines, 13 have near-duplicate entries; owner is
  considering restricting timelines to unfolding events — decision
  pending, no change made yet.

## 2027-01-01 — Timelines: two-or-more rule, restatement guard, summary@3
- **Decision:** owner direction after the chart removal pass: one-line
  timelines are not useful and should go; timelines should appear only
  where they add real value. Three changes:
  1. **Two-or-more rule.** A timeline needs at least two distinct
     entries; a lone entry is a sentence, not a timeline. Applied on the
     model path (parse drops it), on display (the gist panel hides a
     lone stored entry) and the extractive path already had the rule
     (`timeline_list_html`, owner feedback 2026-12-30; the store-side
     `story_timeline_entries` now matches).
  2. **Restatement guard.** An entry whose content matches an earlier
     entry once its leading date is stripped (case/punctuation
     normalized) is dropped, first occurrence kept. This targets the
     template-copy pattern in the live store ("1971: Trials in
     Queensland ..." next to "1989: Trials in Queensland ...", story
     2677). Applied at parse time and at gist-panel display, so rows
     stored before the guard are cleaned without reprocessing.
     Deliberately conservative: entries sharing many words but stating
     different facts (Voyager 1 stop/resume, yearly patch counts) are
     kept; a fuzzy overlap guard was evaluated and rejected because it
     would drop those.
  3. **Prompt bump summary@2 -> summary@3.** The timeline contract now
     says: add one ONLY for a real sequence of two or more distinct
     dated developments (unfolding event including its schedule of
     upcoming dates, multi-stage process, dated chronology); a piece
     reporting today's news inside an ongoing event plus that event's
     dated schedule or history qualifies; never for a single
     announcement, one-off event, opinion, essay, review, list, or
     anything with fewer than two distinct dated developments; every
     entry must add new information; no two entries may state the same
     fact with different wording or dates.
     Grounding rules unchanged (verbatim dates/numbers/names, JSON
     only, INSUFFICIENT for thin text).
- **Why:** owner audit of the live store: 75 of 1051 summarized stories
  carry timelines; 16 have a single entry; the digit-run duplicate scan
  flagged 13 stories but most were shared dates on different events -
  the true restatements are few (story 2677's daylight-saving pair is
  the verified one). The @2 prompt allowed timelines on "announcements,
  statements, ... and decisions", which admitted single-event timelines
  the owner does not want.
- **Evaluation:** scripts/eval_timeline_v3.py run 2027-01-01 against
  strata-qwen4 (temperature 0) on 12 live stories spanning single-entry,
  restated, genuine multi-entry and roundup timelines; two prompt rounds
  same day. Round 1 ("clearer than the prose" gate, roundups excluded):
  single-entry junk suppressed (3256 -> NONE), the restated pair gone
  (2677 -> NONE), two genuine sequences @2 had missed surfaced (743 CME
  1 -> 5 entries, 1643 STASH 1 -> 3), genuine ones kept (2419 5 -> 5,
  906 0 -> 5), but the ceasefire (1598) and tariff (3140) timelines went
  NONE - over-suppression of exactly the unfolding-event case. Round 2
  (adds the unfolding-event inclusion clause): same results except
  roundups still correctly NONE (1673, 1485); 1598/3140 stayed NONE, so
  the model conservatively refuses those two regardless of wording.
  Shipped: round 2. Known cost: those two stories lose their timelines
  and keep the prose; if the owner wants them back, the inclusion clause
  is the dial to turn.
- **Alternatives:** restrict timelines to revision >= 2 stories
  (rejected: 25 of 75 timeline stories are revisions, but genuine event
  timelines like the ceasefire truce sequence arrive as single stories,
  so a revision-only rule would lose them); fuzzy word-overlap dedup
  (rejected: drops legitimate stop/resume pairs); leave the prompt at @2
  and rely on code guards only (rejected: the model keeps proposing
  single-event timelines that the parse then discards, wasting a chunk
  of the generated answer).
- **Status:** accepted (owner direction 2027-01-01). summary@3 recorded
  per the G29 registry rule.

## 2027-01-01 — Remove the feed day dividers (quiet_marker retired)
- **Decision:** owner direction: remove the "Today"/"Yesterday"/weekday
  day dividers from the feed entirely, including the "Earlier than this
  morning" quiet marker. The code (divider rendering, `day_label`,
  `weekday_name`, the `quiet_marker` feature flag, the infinite-scroll
  marker handling in JS, the marker CSS) is deleted, not flagged off.
- **Why:** the learned feed order is significance-first, not
  day-monotonic, so the dividers stepped back and forth ("Today",
  "Yesterday", "Today" ...); every card already carries its own relative
  age, so the dividers added noise without information. The owner liked
  the quiet marker on 2027-01-01 morning and reversed the same day after
  seeing the feed on the phone.
- **Alternatives:** flip `feature.quiet_marker` off (rejected: the flag
  only reworded the first divider, the dividers themselves stayed);
  keep day-ordered dividers with a chronological feed (rejected: the
  owner keeps the significance-first order).
- **Status:** accepted (owner direction 2027-01-01). The flag is gone
  from KNOWN_FEATURES and the live config; experiments.md records the
  experiment as removed.

## 2027-01-01 — Cloud gist model: DeepSeek V4.1 Flash, reasoning off (C19)

- **What (C19):** the cloud gist model is pinned to **DeepSeek V4.1 Flash**
  via OpenRouter (slug `deepseek/deepseek-v4.1-flash`, the undated alias,
  live-verified against the model list on 2027-01-01), price-sorted
  providers with `data_collection: deny` and fallbacks allowed (owner
  decisions, 2027-01-01). Prompt version stays `summary@3`; no prompt
  change. Call settings: temperature 0.2, cleaned input capped at 6000
  chars, `max_tokens` 1024, retries 1 (2 s backoff), daily job cap 500,
  and a **$25/month spend cap** (owner-confirmed) enforced key-side and
  tracked by the C05 budget telemetry.
- **Eval (bounded, owner token, 2027-01-01):** `scripts/eval_cloud_gist.py
  --live` ran the 5 non-thin fictional fixtures under hard caps
  (`--max-calls 20 --max-spend-usd 0.50`; neither bound bit: 5 calls, a
  fraction of the spend cap). DeepSeek V4.1 Flash: 5/5 parse, 4/5 grounding
  heuristic, 5/5 timeline contract, ~$0.0010 total, 0.8-10.8 s latency.
  Cheaper fallback candidates on the same fixtures and caps: **Qwen3.5-9B**
  5/5 parse, 4/5 grounded, 5/5 timeline, ~$0.0002, 0.3-0.5 s
  (non-reasoning) - a viable cheaper alternative if the owner revisits;
  **Qwen3.7 Flash** only 3/5 parse (two empty-content replies), 3/5
  grounded, 11.7-22.4 s - rejected (heavy reasoning, hits the token cap).
  Full table in `docs/build/cloud-worker-notes.md`.
- **Critical settings finding:** DeepSeek V4.1 Flash is a reasoning model
  with thinking **on by default** (effort "high"). With reasoning left on
  and the production `max_tokens` 1024, it spends the whole cap on reasoning
  and returns **empty content** (`finish=length`, measured), which would
  degrade every gist to the extractive fallback. Two corrections, both
  eval-validated: disable thinking (`reasoning: {effort: "none"}`), which
  fits the 1024 cap with room to spare (92-176 tokens measured), is cheaper,
  and kept quality equal or better; or raise `max_tokens` to 2048+, which
  works but pays for reasoning tokens and risks the $25 cap at high volume.
  The plan already prefers disabling thinking, so the decision is
  **reasoning off**.
- **Required follow-up (found, not fixed here; C19 stayed in card scope):**
  the C04/C05 remote adapter (`rainbow-llm::remote`) sends no reasoning
  control, so as shipped it would hit the empty-content case above with the
  template config. Before C20 deploys, the adapter must send
  `reasoning: {effort: "none"}` (config-driven and clamped like the rest of
  the call shape). Recorded in the config template comment and the worker
  notes. No guard, grounding check or privacy limit was touched.
- **Batch route:** re-checked 2027-01-01. The live model list carries
  `:batch` variants (DeepSeek V4.1 Flash batch is ~half price), but the
  submit/poll flow cannot be verified without creating a batch job (a
  spend/side-effect call) and the docs URLs returned 404, so the C05
  decision stands: **not using batch**. The standard route is already well
  inside the cap with reasoning off.
- **Price caveat:** prices are OpenRouter list prices checked 2027-01-01
  (`docs/build/openrouter-pricing-2027-01-01.md`) and move often; the whole
  eval spent ~$0.002 across all candidates. The $25/month cap, the daily job
  cap and the extractive fallback bound the risk regardless.
- **Status:** accepted (owner model choice 2027-01-01, confirmed by the
  bounded eval). `summary@3` is unchanged, so no new prompt-version record
  is needed for G29.

## 2027-01-01 — Cloud gist adapter: reasoning control lands (C19 follow-up)

- **What:** the required pre-C20 follow-up from the C19 entry above:
  `rainbow-llm::remote` now sends `reasoning: {effort}` on the gist call.
  New config key `model.summary.reasoning_effort`, closed set
  `none`/`low`/`medium`/`high`/`max` (case-insensitive); anything else,
  including an absent key, sends no reasoning control, so models that do
  not take one are untouched. The tracked cloud template sets
  `summary.reasoning_effort = "none"` (the eval-validated production
  shape), and `c07_cloud_config_valid` pins it so the control cannot be
  dropped from the template silently.
- **Why:** the pinned model reasons by default; with reasoning on, the
  production 1024-token cap returns empty content (measured in C19),
  which would degrade every gist to the extractive fallback.
- **Alternatives:** hardcoding effort "none" in the adapter (rejected:
  the decision entry requires config-driven, clamped shape, and the
  Qwen3.5-9B fallback would need it changed); defaulting to "none" when
  absent (rejected: would force the control onto models that do not take
  one, unverified outside the eval).
- **Status:** accepted (implements the accepted C19 decision; no new
  prompt version, no ranking/threshold change, no guard touched).
