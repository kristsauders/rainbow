# Rainbow — Design Spec (v0.1 draft, for iteration)

> **Rainbow** — named for the spectrum of perspectives it presents.
> Status: draft, not yet frozen. Iterate here first; detailed
> tasks come only after this settles. North star: `../ORIGINAL-BRIEF.md`.
> Companion: `docs/decisions.md`, `docs/architecture.md` (to be split out when
> this doc grows), `docs/ui.md`, `docs/config.md`.

## 1. What this is

A personal, self-hosted news experience for one user on a local network.
It replaces "feed rented from platforms" with a feed *owned* by the user:

- **Sources are declared by the user** (feeds, sites, APIs, subreddits,
  blogs, RSS/Atom, Mastodon/ActivityPub later, newsletters via ingestion
  inbox later) — not chosen by an engagement business.
- **Ranking is guided by benefit to the user**: freshness, novelty,
  credibility, diversity of perspective, and the user's own engagement
  history. Explicitly *not*: clicks, revenue, virality, outrage, or
  platform-internal advertising incentives. There is no ads code path,
  no third-party trackers, no telemetry leaving the machine.
- **The user is in control of the pipeline**: every stage is inspectable
  (why did this appear? what was deduplicated? what did the model say?),
  configurable, and reversible. The system must explain itself.
- **It runs locally, moves easily**: one binary (or a small set), config in
  one place, data in one data dir, no dependency on this machine's
  llama-swap / Strata / OpenCode setup beyond being *one possible* LLM
  provider among many.

Non-goals (v1, explicitly): multi-user accounts, public deployment, mobile
native apps, push notifications to phones, monetization, content
generation disguised as news, scraping paywalled content in violation of
terms, automated posting anywhere.

## 2. Design principles (the bar from the brief, operationalized)

1. **End-to-end from day one, no shortcuts in plumbing.** v1 includes every
   subsystem and abstraction: ingestion, normalization, dedup/clustering,
   enrichment (summaries, entities, embeddings), intelligence
   (novelty/trend/anomaly/perspectives), storage, API, UI, agent harness,
   config providers, tests. Individual features can be shallow in v1
   (e.g. one embedder, one TTS provider) but the *seams* must be real.
2. **Performance is a feature, measured, budgeted.** See §9 budgets.
   Hot paths (feed read, scroll, search) must be independent of LLM
   availability and of the ingestion backlog.
3. **Clean, minimal, production-ready code.** Rust workspace, small crates,
   no framework lock-in, no cleverness without a test. `cargo clippy -D
   warnings`, `rustfmt`, unit + integration + e2e tests from the start.
4. **Nothing hardcoded.** Sources, prompts, models, endpoints, schedules,
   thresholds, topics, UI themes: all config or provider trait. Built-in
   defaults are just defaults.
5. **Providers everywhere.** LLM, embeddings, TTS, search/index, storage,
   fetcher: trait + at least one real implementation + a mock/fake for tests.
6. **Self-setup and self-maintenance.** `rainbow init` scaffolds config;
   `rainbow doctor` diagnoses; migrations are versioned; backups/restore;
   health endpoint; watchdog that restarts ingestion without losing state.
7. **Explainability over magic.** Every story carries provenance: source,
   fetched-at, extraction confidence, cluster members, summary model +
   prompt version, novelty score components. A "Why this?" view exists.
8. **Privacy by construction.** Data stays in `data_dir`. Engagement events
   are local only. No analytics SDKs. Optional LLM calls go only to
   user-configured endpoints.
9. **Iterability by agents.** ADRs in `docs/decisions.md`, a task breakdown
   after design freeze, conventional commits, CI-ready test commands,
   fixtures recorded from real feeds so tests run offline.

## 3. Subsystems and boundaries

```
┌─────────────┐   fetch jobs    ┌──────────────┐   normalized   ┌──────────────┐
│  SOURCES    │ ───────────────▶│  INGESTION   │ ─────────────▶│  NORMALIZE   │
│  registry   │  schedule/      │  fetch,      │  canonicalize  │  extract,    │
│  (config)   │  backoff        │  politeness,  │  dedup keys,   │  media,      │
└─────────────┘  health         │  proxy/cache │  language      │  metadata    │
                                └──────────────┘                └──────┬───────┘
                                                                       │ items
                              ┌────────────────────────────────────────┴───────┐
                              │                 STORAGE (SQLite + FTS5,        │
                              │                 blob store for media,           │
                              │                 vector index (provider))       │
                              └──────┬──────────────┬──────────────┬───────────┘
                                     │              │              │
                              ┌──────▼──────┐ ┌─────▼──────┐ ┌────▼───────────┐
                              │ ENRICHMENT  │ │ INTELLIGENCE│ │   AGENT        │
                              │ summarize,  │ │ novelty,    │ │  harness:      │
                              │ entities,   │ │ trends,     │ │  Q&A over      │
                              │ embed,      │ │ anomalies,  │ │  collected     │
                              │ classify    │ │ perspectives│ │  evidence      │
                              └──────┬──────┘ └─────┬──────┘ └──────┬─────────┘
                                     └──────────────┴──────────────┴───────────┘
                                                    │  feed / story / search
                                              ┌─────▼──────┐
                                              │   API + UI  │  (single binary serves both)
                                              └─────────────┘
```

Crates (workspace under `crates/`):

| Crate | Responsibility | Depends on |
|---|---|---|
| `rainbow-core` | Domain types: `Source`, `RawItem`, `Item`, `Story`, `Cluster`, `Event`, ids, time, errors. No I/O. | — |
| `rainbow-config` | Config schema, loading, validation, provider registry wiring, secrets via env/file only. | core |
| `rainbow-fetch` | HTTP client, robots.txt respect, rate limiting, conditional GET (ETag/If-Modified-Since), retries, media download. | core, config |
| `rainbow-extract` | Feed parsing (RSS/Atom/JSON Feed), readability-style article extraction, metadata, language detect. | core |
| `rainbow-store` | SQLite (WAL) schema + migrations, FTS5, blob store, query layer for feed/story/search. Vector index trait impl. | core |
| `rainbow-llm` | LLM provider trait (chat, structured output, embeddings), OpenAI-compatible + Ollama + llama.cpp server + local-CLI adapters, prompt templates with versioning. | core, config |
| `rainbow-enrich` | Summarization, entity extraction, classification/topic tagging, embedding, quality scoring. Uses `rainbow-llm`. | core, store, llm |
| `rainbow-intel` | Dedup/clustering (exact + fuzzy + embedding), novelty, trend/anomaly detection, perspective grouping, ranking. | core, store |
| `rainbow-agent` | Orchestrator: tools over store (search, get story, cluster members), multi-step Q&A, citations, streaming. | core, store, llm |
| `rainbow-tts` | TTS provider trait (local Piper/whisper-style later; OpenAI-compatible; Piper binary adapter). | core, config |
| `rainbow-server` | HTTP API + static UI serving, SSE/streaming, auth (local token), health/metrics. | all above |
| `rainbow-cli` | `rainbow init|serve|ingest|doctor|backup|restore|source|prompt|config …` | all above |
| `rainbow-ui` | Frontend (see §8). Built into `rainbow-server` assets. | — |

Rules: dependencies flow downward only; no crate reaches around another;
background jobs go through a durable job table in SQLite (survives restart,
at-least-once, idempotent handlers) — no in-memory-only queues for v1.

## 4. Ingestion & harvesting

- **Source registry** (config): each source = `{ id, kind, url, topic hints,
  poll interval, enabled, trust tier, robots policy, extractor hint }`.
  Kinds v1: `rss`, `atom`, `jsonfeed`, `webpage` (poll + diff), `reddit`
  (public data only, read-only), `mastodon` (public timelines), `api`
  (generic JSON with a JSONata-free mapping spec — keep mapping
  declarative, no code), `browser` (local-browser harvesting on the user's
  behalf for places with no usable API; scheduled, logged, rate-limited,
  never bypassing paywalls/CAPTCHAs/access controls — see decisions
  2026-12-29).
  New kinds = new `Fetcher` impl behind one trait; UI/config gain a kind by
  registration, not by special-casing.
- **Politeness by default**: per-host concurrency ≤ 2, delay jitter, honor
  `Retry-After`, conditional requests, UA identifies as Rainbow + contact URL.
  A global kill switch and per-source pause. Never bypass paywalls/DRM;
  extraction stops at the paywall and marks `paywalled`.
- **Discovery**: "add a site" = enter URL; Rainbow probes feed autodiscovery
  (`<link rel=alternate>`), sitemap, and falls back to webpage polling.
- **Raw capture**: every fetch stores status, bytes, headers, fetched-at in
  `raw_payloads` (bounded retention, configurable). Reprocessing from raw
  must never require refetching.
- **Failure handling**: exponential backoff with cap, dead-letter after N
  attempts, source health surfaced in UI (`rainbow doctor` + `/health`).
  One bad source never blocks others (job isolation).

## 5. Processing: normalize → dedup → cluster → enrich

1. **Normalize**: canonical URL (strip tracking params, unwrap redirects,
   resolve relative), title/body cleanup, language, published vs fetched
   time, author, media extraction (hero image, video, captions if present),
   content hash. Extraction confidence recorded; low-confidence items are
   kept but flagged, never silently dropped.
2. **Dedup**: exact (content hash, canonical URL), near (MinHash/SimHash on
   shingles, threshold tuned in config), semantic (embedding cosine within
   time window). Dedup is *merge into cluster*, not delete: all variants
   survive as evidence.
3. **Cluster = Story**: items about the same event group together. Cluster
   key = seed item + similarity; clusters re-evaluated incrementally on
   insert, with a periodic merge pass. Each cluster gets a representative
   (highest-quality item) and a timeline.
4. **Enrichment** (async jobs, LLM + local models, budgeted):
   - Summary: 1-line + paragraph, with prompt version + model recorded.
   - Entities: people/orgs/places/topics; topic classification against
     user-configured taxonomy (world, US, AI/tech, education, math/science,
     astronomy, culture/trends, … — taxonomy is config, not code).
   - Quality/credibility signals: source trust tier, extraction confidence,
     corroboration count (independent sources), paywall/SEO-spam heuristics.
   - Embeddings for semantic search, clustering, and "more like this".
   - All enrichment is *idempotent and resumable*: stored with
     `prompt_version` + `model_id`; changing a prompt re-enriches only
     affected items via `rainbow re-enrich --prompt X`.
5. **Media**: hero images fetched once, resized/thumbnail via a local image
   pipeline, stored in blob store with content hash; hotlinking only as
   fallback when download fails. Video: link + poster; local proxy only if
   a provider supports it (v1: embed link, no transcoding).

## 6. Intelligence: what's new, what's trending, what's different

- **Novelty**: story score from (a) time since first seen, (b) cluster
  growth velocity, (c) embedding distance from recent history, (d) whether
  the *angle* is new vs. a repeat of a prior story. Computed incrementally;
  components stored so "Why is this new?" can answer honestly.
- **Trends**: sliding-window counts over topics/entities/clusters; a trend
  is a statistically notable acceleration vs. the trailing baseline
  (configurable window/threshold), not raw volume. Surface in a Trends lane.
- **Anomalies**: single-source claims with no corroboration, sudden
  disappearance of coverage, contradictory reports, unusual velocity.
  Flagged, not hidden — the user sees *why* it's odd.
- **Perspectives**: within a cluster, group items by stance/framing
  (LLM classifier, config-driven label set) and by source type; the story
  view shows "3 perspectives" with representative quotes, and disagreement
  is visualized, not averaged away. No stance is suppressed.
- **Ranking (feed)**: utility = freshness × novelty × credibility ×
  user-affinity, with diversity constraints (no topic > configurable share
  of the viewport, no source monopoly) and serendipity (a small, labeled
  "outside your usual" slot). Affinity learned only from local engagement
  events (§7). Every rank decision keeps its score components.
- **No virality**: social counts are *displayed as data* when present
  (e.g. Reddit score on that item), never used as a ranking multiplier.

## 7. Storage & engagement tracking

- **SQLite (WAL mode)** as the primary store: relational core (sources,
  items, clusters, summaries, entities, jobs, events, config-overrides),
  **FTS5** for full-text search, single-file backup. Vector index behind a
  trait; v1 default = SQLite-side brute-force over stored embeddings for
  ≤ ~100k items (fast enough, zero deps), with `usearch`/`sqlite-vec`
  provider slots for scale. Blob store = filesystem under `data_dir/blobs/`,
  content-addressed, GC'd by retention policy.
- **Migrations**: numbered SQL files, applied transactionally, `rainbow
  migrate` / auto on serve; never hand-edit the DB in supported flows.
- **Engagement events** (local only): `view`, `dwell`, `expand`, `save`,
  `skip`, `read_tts`, `ask`, `hide`, `source_block` — timestamped, with
  story/item ids, dwell measured by visibility, not timers. Feed into
  affinity model (simple, inspectable: exponential decay, per-topic and
  per-source weights; no black box). A "Your model" page shows and lets the
  user edit/reset it. **Export**: events + config exportable as JSON.
- **Retention**: raw payloads, old items, and media expire per config
  (defaults: raw 30d, items 180d, clusters forever-as-summaries); retention
  runs as a maintenance job, announced in logs and `/health`.

## 8. User experience (see also `docs/ui.md` when written)

Goals: open, scroll, *understand what's happening across humanity*,
engage deeply without losing place, get out instantly.

- **One feed, infinite scroll, virtualized.** Cards: hero media, kicker
  (topic + novelty/trend badges), headline, 1-line summary, source +
  corroboration count ("reported by 4 sources"), age, perspective count.
  Tap-through opens a **story sheet** over the feed: full summary,
  perspectives side-by-side, all sources, timeline, "ask about this",
  read-aloud, save/hide. Closing returns to *exact* scroll position,
  focused card restored, no reload. This is a hard requirement, tested.
- **Lanes, not silos**: "Now", "Trending", "New & notable", "Deep dives"
  (long-form / explainers), "Your topics". Filters are chips, not menus.
  Keyboard: `j/k` next/prev, `enter` open, `esc` back, `s` save, `?` help.
  Works with touch swipe for card actions (save / skip / open).
- **Typography & visual identity**: distinctive editorial system — one
  display serif + one text sans + one mono for meta; generous whitespace;
  dark and light themes; media-first cards with lazy decode; diagrams and
  charts generated server-side (SVG) for trends/timelines when the data
  supports it, with a text equivalent. Motion is purposeful and fast;
  `prefers-reduced-motion` respected.
- **Deep engagement**: story view → "Research" mode: multi-source synthesis
  with citations, related stories, entity pages, timeline. "Ask" opens the
  agent (§10) scoped to the story's evidence, streaming answer, sources
  cited inline, follow-up questions suggested.
- **Read aloud**: TTS streams audio; playback controls in the story sheet;
  provider-pluggable (§10). Works offline if the local provider is used.
- **Performance UX**: first paint from cache in <100 ms locally; skeleton
  only for the first viewport if truly empty; optimistic actions; no
  layout shift (reserved media aspect boxes). Feed renders from a
  precomputed, paginated query — never from LLM calls on the read path.
- **Onboarding**: `rainbow init` → add sources (presets for common feeds,
  all editable) → first ingest → feed. UI walks through it; nothing
  requires reading docs to start.

## 9. Nonfunctional requirements (budgets, enforced by tests)

| Area | Budget / rule |
|---|---|
| Feed first paint (cached) | < 100 ms p50 locally; < 300 ms p95 |
| Feed page (50 cards) API | < 50 ms p95 after warmup |
| Scroll / card render | 60 fps target; virtualized; no jank from images (decode async) |
| Ingest throughput | ≥ 200 items/min sustained (single machine) for v1 sources |
| LLM latency | Never blocks feed read path; enrichment jobs are async and budgeted (items/min, tokens/day caps in config) |
| Binary | Single static-ish binary; `cargo build --release` + bundled UI assets; no runtime deps beyond config + data dir |
| Startup | `rainbow serve` ready < 2 s on warm data |
| Reliability | Ingestion survives restart mid-job (durable jobs); corruption detected by integrity check in `doctor` |
| Security | Bind 127.0.0.1 / LAN by default; optional token auth; SSRF guards on fetcher (no private-IP fetching unless allowlisted); no secrets in git; strict CSP, no external fonts/scripts |
| Accessibility | Keyboard-first, ARIA landmarks, focus management on sheet open/close, contrast ≥ WCAG AA, reduced motion |
| Portability | All paths from config/env; Docker image + `install.sh` later; works with llama-swap, Ollama, or OpenAI-compatible endpoints interchangeably |

## 10. LLM, agents, TTS: providers, prompts, harness

- **Provider trait** (`rainbow-llm`): `chat(messages, options) -> stream`,
  `structured(prompt, schema)`, `embed(texts)`. Adapters v1:
  OpenAI-compatible (covers llama-swap, vLLM, LM Studio), Ollama,
  llama.cpp server. Config selects per-task: `summarize`, `classify`,
  `embed`, `agent`, each with model + endpoint + budget. A mock provider
  for tests (deterministic, no network). **Routing is per task, not
  global** (decided 2026-12-29): deep/agent work goes to the smartest
  fast local model (Glimmer/NInfer), large-context work to the
  larger-context model (Qwen4), trivial high-volume work to tiny models
  run in parallel — the routing table lives in config and is benchmarked
  in a dedicated task. Local-first: llama-swap defaults, OpenRouter a
  config-only fallback, never a dependency.
- **Prompts as versioned assets** in `prompts/` (e.g.
  `summarize.v3.md`, front matter: version, model hints, output schema).
  Every LLM output records prompt version + model + input hash, enabling
  reproducible re-enrichment and prompt iteration without code changes.
- **Harness/orchestrator** (`rainbow-agent`): tool loop with a fixed tool
  set over the store (`search_items`, `get_story`, `cluster_members`,
  `entity_history`, `trend_window`), evidence-gathering before answering,
  citation enforcement (answer must reference item ids; uncited claims
  flagged), streaming tokens + tool events to the UI, iteration/token caps,
  cancellation. Runs in-process; no external agent framework dependency.
  The harness is usable from CLI (`rainbow ask`) as well as UI.
- **TTS** (`rainbow-tts`): provider trait; v1 adapters: Piper (local binary),
  OpenAI-compatible audio endpoint. Voice/rate in config. Cached audio per
  (text hash, voice).
- **Fallbacks**: if the configured LLM is down, ingestion + feed keep
  working; enrichment jobs retry; UI shows "enrichment paused" honestly.

## 11. Config & portability

- One config file (TOML, `rainbow.toml`) + env overrides (`RAINBOW_*`).
  Sections: `server`, `storage`, `ingest`, `enrichment`, `intel`,
  `ranking`, `llm` (per-task), `tts`, `ui`, `privacy`. Schema validated on
  load with helpful errors; `rainbow config validate`. Defaults are sane for
  this machine (llama-swap endpoint) but *nothing* in code assumes it.
- Secrets only via env vars or a gitignored `secrets.toml` / 0600 file.
  `git status` must never show data or secrets; `.gitignore` from day one.
- Layout: repo → `rainbow` binary + `config/` (example) + `data/` (runtime,
  gitignored). `rainbow init --data-dir …` creates everything; moving =
  copy binary + config + data dir. Docker: single image, volume for data.

## 12. Testing & validation (every layer, from the start)

- Unit: extraction, canonicalization, dedup thresholds, ranking math,
  novelty/trend math, config validation.
- Fixtures: recorded real feeds/articles under `tests/fixtures/`; tests run
  **offline** by default (no network, mock LLM).
- Integration: ingest → store → cluster → enrich (mock) → feed API, against
  a temp SQLite.
- E2E: headless browser test (Playwright or similar, decided at task
  breakdown) for: first paint, open/close story preserving scroll, ask,
  save/hide, keyboard nav. Perf smoke: feed p95 budget assertion in CI.
- `cargo test`, `cargo clippy --all-targets -D warnings`, `cargo fmt
  --check`, plus `rainbow doctor` as a self-test. CI workflow from first
  commit. Mutation of fixtures must fail loudly, not silently pass.
- **Acceptance for v1**: the checklist in §13, exercised by hand + tests.

## 13. First end-to-end version (v1) — scope

v1 is *not* a POC: all subsystems exist behind real seams; features may be
single-implementation but never stubbed with fake plumbing.

In: source registry + RSS/Atom/JSONFeed + webpage polling + Reddit public
JSON; normalize/dedup/cluster; SQLite+FTS5+blobs; enrichment (summarize,
classify, embed) via configurable LLM; intel (novelty, trends, anomalies,
perspectives); ranking with engagement affinity; feed + story sheet UI with
scroll preservation; ask agent with citations; TTS (Piper or configured
endpoint); `init/serve/ingest/doctor/backup`; tests at every layer.

Out of v1 (designed-for, not built): ActivityPub/Mastodon full ingestion,
newsletter inbox, video transcoding, mobile apps, multi-user, push,
recommendation beyond affinity, generated diagrams beyond trend/timeline
SVGs.

## 14. Open questions (decide during design iteration)

1. ~~Frontend stack~~ — DECIDED 2026-12-29: open decision, its own
   dedicated task with measured spikes against §9 budgets (see
   `docs/decisions.md`). Candidates: HTML/HTMX, Svelte/Vite SPA, Rust/WASM.
2. Vector index: start with in-SQLite brute force; when to switch?
3. Clustering: incremental-only vs. periodic global recluster cadence.
4. ~~Reddit~~ — DECIDED 2026-12-29: public data only for v1; official API
   is an expandable, credentialed source kind later.
5. ~~Default LLM presets~~ — DECIDED 2026-12-29: local llama-swap defaults,
   OpenRouter as config-only option, per-task model routing (Glimmer for
   deep/agent work, Qwen4 for large-context work, tiny models for
   high-volume trivial work) to be benchmarked in a dedicated task.
6. Auth: token only, or also LAN allowlist? Default bind loopback.
7. ~~Name~~ — DECIDED 2026-12-29: Rainbow.
8. How much media processing locally (thumbnails) vs. serving source images?
9. Browser-assisted harvesting: which browser/driver and how is it
   supervised, scheduled, and audited? (Kind decided 2026-12-29; mechanics
   open.)

## 15. Roadmap (after design freeze; detail in task breakdown)

- **M0** Skeleton: workspace, config, store+migrations, CLI init/doctor,
  tests/CI. *No UI yet, but everything it will need exists.*
- **M1** Ingest→normalize→store→feed API with fixtures; read-only UI
  (feed only). Prove the pipeline end to end.
- **M2** Enrichment + LLM providers + prompts; summaries in feed.
- **M3** Intelligence: clustering, novelty, trends, perspectives, ranking.
- **M4** Story sheet, ask agent, TTS, save/hide, engagement affinity.
- **M5** Polish: design system, performance pass against budgets, e2e,
  Docker + install, docs. Then iterate on sources/models as the user likes.

Each milestone is shippable and tested; the user can run the feed from M1.
