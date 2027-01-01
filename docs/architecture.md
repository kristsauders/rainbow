# Architecture

How Rainbow is built. The product rules are in `design.md`, the philosophy in
`philosophy.md`. This document describes the system as it is, not as it was
planned: every claim here is pinned by code and tests. What was designed but
not built is listed in §11, with where the decision lives.

## 1. Shape

One Rust binary and one data folder. `RAINBOW_HOME` is the data dir:
`rainbow.sqlite3`, `config.toml`, `assets/`, `backups/`. The server, the
scheduler and the job worker run in the same process. SQLite is the only
database.

No async runtime and no web framework: a plain `std::net::TcpListener` accept
loop spawns one thread per connection, and serving-side HTTP/1.1 is hand-rolled
(outbound fetching delegates to `curl`, §6). The whole workspace has exactly
three third-party dependencies: `rusqlite` (bundled SQLite), `serde_json` and
`signal-hook`. `unsafe` is forbidden by a workspace lint.

```
sources -> ingest -> stories -> (optional model layer) -> serve
              |                        |
              +------- SQLite --------+
```

Two properties matter most:

- Everything left of `serve` can stop, and the feed keeps serving from what is
  already stored.
- Understanding is optional. With no model at all, Rainbow is still a good
  reader: ranking, dedupe and summaries all have rule-based or extractive
  paths.

Fourteen crates exist, but the code lives mostly in `rainbow-cli` (~12k
lines). `rainbow-extract`, `-store`, `-core`, `-enrich`, `-intel`, `-fetch`,
`-llm` and `-config` hold the library parts: parsing, schema, guards,
prompts. `rainbow-server`, `-agent`, `-engine`, `-tts` and `-ui` are deliberate
thin seams, kept near-empty until a split earns them. A crate stays empty
rather than holding code in the wrong place.

## 2. Jobs

One table: `jobs(id, kind, payload, status, lease_owner, lease_until,
attempts, created, done_at, last_error, retry_after)`. Status is `queued`,
`leased`, `done` or `failed`. Kinds: `ingest`, `summary`, `comparison`,
`research`, `article`, `cluster`, `ping`.

A worker claims a job by setting a lease with a pid-suffixed owner and a
deadline, then runs it. At most 3 attempts; a failure is re-queued with
exponential backoff (60 s, doubling, capped at 600 s) so a transient fault
such as a model eviction has time to clear. On SIGTERM/SIGINT the process
drains in-flight requests (5 s budget) and re-queues any lease it still holds,
so the next process resumes the work immediately instead of waiting out the
lease.

There are no priorities, dedupe keys or dead-letter states. The scheduler tick
interval and the retry backoff are the whole scheduling story, and at one
reader's volume that is enough. The scheduler (`scheduler_pass`) runs every
`ingest.interval_secs` (default 600): it enqueues visible stories for
summaries and model figures, drains due jobs, runs retention and writes
telemetry. A separate worker thread claims and runs jobs about every 2 s.

## 3. Data

SQLite in WAL mode with `foreign_keys=ON` and `busy_timeout=5000`. Ids are
plain integers, timestamps UTC milliseconds. Every request opens the database
(idempotent migrations run on open), so there is no connection pool to keep in
sync; SQLite's own locking is the concurrency story.

| Table | Holds |
|---|---|
| `sources` | feed URLs, etag/last-modified, health (`fail_count`, `next_retry`) |
| `stories` | current story: url, title, summary, body, topic, significance, revision |
| `story_revisions` | immutable history of every content change |
| `reads`, `seen` | what the owner opened or saw, pinned to a revision |
| `feed_visit` | singleton: the fresh head's ids and fingerprint |
| `saved`, `feedback` | owner marks and reactions |
| `preferences`, `diary`, `experiments` | topic weights, the change diary, learned-policy trials |
| `embeddings` | vectors per (model, story), keyed for reindex |
| `story_summaries`, `story_comparisons`, `story_figures` | model gists, comparisons and figure enrichment, pinned to a story revision, with citations |
| `cluster_judgments` | cached clustering verdicts |
| `article_texts` | fetched full text (opt-in) |
| `assets` | imported media: path, credit, alt, licence flag |
| `candidates` | sources Scout found: provenance and stage |
| `research_runs` | per-story research answers and citations |
| `budget_claims` | per-task, per-day model spend |
| `pairings`, `browser_log` | pairing codes (hashed), browser denials |
| `story_tokens` | title-token index for clustering (search is `stories_fts` + `embeddings`) |
| `listen_cache` | cached speech segments (created lazily by the listen route) |
| `maintenance`, `jobs`, `schema_version` | operations |

Stories dedupe by URL: re-ingesting the same URL updates in place and bumps
`revision` only when the content changed. `reads` and `seen` pin the revision
the owner last saw, which is what powers "changed since you read it" and the
read-aware fresh head.

Retention: `retention.story_days` (default 30) prunes stories older than that
once a day. Saved stories are kept. The prune cascades to the regeneratable
derived rows (article texts, research runs, embeddings, summaries,
comparisons, figures, assets, reads, seen, tokens) and bounds `browser_log` by the same
window. `story_revisions` are kept on purpose: citations point at them. `0`
disables pruning.

## 4. Understanding

Tier 0 needs no model: ingest, URL dedupe, keyword significance, topic tags
and extractive summaries. Significance (`score_significance`) is a
personalisation-free baseline: major-event markers raise the score, capped at
100; no marker, no significance. Feed ordering never reads taste or
preferences.

The model layer is opt-in per task. `model.{task}.endpoint` in `config.toml`
points at a local OpenAI-compatible server; the local build's endpoint must
be loopback. The cloud build (`rainbow-cloud`) adds exactly one remote
provider - the exact-host-allowlisted OpenRouter endpoint for the `summary`
task only - and refuses any posture-breaking setting at startup; see
[`docs/cloud-config.md`](cloud-config.md) (C04/C07).
Tasks: `summary` (story gist), `comparison` (how coverage differs),
`research`, `ask`, `figures`, `cluster`. Each task has a daily budget
(`model.{task}.daily_limit`, counted in `budget_claims`, code default 10);
when the budget is spent or the model is unreachable, the extractive path
answers. Figure enrichment runs off the read path: the `figures` job worker
produces a revision-pinned `story_figures` row, and `/story/{id}` only looks
that row up (or falls back to extractive), never calling a model itself.
Model output goes through citation checks and falls back on failure;
nothing a model says directly changes sources, settings or ranking.

Prompts are versioned and registered (`prompt_for(task)`); the registry is
pinned by a test. `docs/model-evaluation.md` defines the eval harness
(`rainbow eval run/compare/recommend/promote/rollback`), and ranking, prompt
or threshold changes require an eval result plus a `docs/decisions.md` entry
before they land.

## 5. Serving

A hand-rolled router over `TcpStream`: pages plus a JSON API under `/api/`.

Pages: `/` (the feed, `PAGE_SIZE` 20), `/story/{id}`, `/search`, `/topics`,
`/sources`, `/preferences`, `/saved`, `/settings`, `/what-changed`, `/pair`,
`/design`, `/healthz`, `/media/{id}` (byte ranges, so browsers can seek),
`/assets/*`.

API: `POST /api/{save,unsave,read,seen,feedback,prefer,research,ask}`,
`GET /api/{saved,trends,listen/{id},sources,story/{id},...}`. The full list
lives in `router.rs`; every `/api/` route appears in the test suite.

The fresh head is a live read, not a sealed page. `feed_visit` stores the
head's ids and a content fingerprint; a clean visit recomputes when the
fingerprint changes (`ingest.head_refresh_secs`, default 0 = every visit),
and read-aware visits never repeat stories the owner has already opened.
There is no page-sealing or feed-handle machinery: at this corpus size a live
read is simpler and always current. If that ever stops being true, the
evidence to revisit is feed latency under a much larger store, not a
principle.

Errors carry a stable status line and a short body: gate failures (bad
request, forbidden host/origin, pairing required, method not allowed) are
plain text, while `/api/` route handlers answer JSON `{"error": ...}`. There
is no request-id envelope. Every response carries the security headers (§7).

## 6. Fetching

The SSRF guard is shared by ingest, article fetch, Scout and the browser
proxy: http/https only; resolve the name; reject loopback, private, link-local
and carrier-grade NAT addresses (and IPv6 equivalents); connect to the exact
resolved address; repeat per redirect.

Fetching delegates to a `curl` subprocess (there is no Rust HTTP client among
the three dependencies), invoked per hop with the resolved IP pinned via
`--resolve`, `--proto`/`--proto-redir` locked to http/https, and an honest
user agent. The caps are real and enforced by those flags: at most 3 redirect
hops (each `Location` re-checked by the guard), `--max-filesize` 1 MB, and
`--max-time` (default 20 s, `ingest.timeout_secs`). Requests ask for
`Accept-Encoding: identity`, so there is no decompression-bomb surface.

Ingest sends conditional requests (etag/last-modified) and records per-source
health; failing sources back off via `fail_count`/`next_retry`. A low-disk
check refuses new work before the disk fills. An empty store is seeded with a
fixture corpus so first launch is readable.

Full-article fetch is opt-in (`fetch.articles.enabled`), size-capped (1 MB),
rate-limited per ingest (`articles.max_per_ingest`, default 5), one attempt
per story (`article_texts`), behind the same guard. No browser by default.

The browser adapter (`rainbow browse`) is opt-in, anonymous, with no
logged-in sessions. It routes every request through a loopback proxy that
re-applies the allow-list and SSRF rules per request, because the browser does
its own DNS and follows redirects; the resolved public IP is pinned and
everything else refused. The proxy binds 127.0.0.1 only. Denials are recorded
in a bounded in-memory sink and drained into `browser_log` when the navigation
ends, so the owner can see what the browser tried to reach and was refused.

robots.txt is honoured where we crawl a page we were not explicitly offered:
opt-in article fetch and source discovery check the target's robots.txt
(RFC 9309) before any request and refuse a disallowed path. The check is
fail-open (an unreachable or missing robots.txt allows, matching every
reputable crawler), cached one fetch per host per day, and skips malformed
lines. Feeds the owner subscribed to are an explicit offer and skip it; the
SSRF guard remains the security boundary and fails closed regardless.

## 7. Security

What we protect: the reading history, the machine, and the truth of what is
shown. Threats considered: hostile feed content, other devices on the LAN, and
a malicious website reaching a local service. Someone with the owner's own
account is out of scope.

- Loopback by default (`127.0.0.1:8181`, or `RAINBOW_BIND`). The `Host` header
  must be loopback or a private LAN address, because a malicious website can
  otherwise reach a local service through DNS rebinding.
- A `POST` with an `Origin` header must match the full `Host` authority,
  including port (blocks cross-site and cross-port mutation).
- Non-loopback use goes through pairing: `rainbow pair` shows a one-time code
  (hashed in the database, expires in 15 minutes, rate-limited to 10/min). The
  device presents a `rainbow_pair` session cookie (`HttpOnly`) or a bearer
  token for `/media/` from non-loopback peers.
- The expensive endpoints are rate-limited by a fixed 60 s window per
  process: `/api/pair` 10/min, `/api/ask` and `/api/research` 20/min,
  `/api/sources/discover` 6/min; over the limit is a 429. This is abuse
  mitigation for a LAN-exposed bind (ask scans the corpus and may call the
  model, research enqueues model jobs, discover fetches a page), not
  authentication — that remains the open T06 gap.
- There is no TLS in the binary. LAN-over-HTTPS is the decided route: run
  behind a configured trusted local proxy (X01). Do not change host networking
  to fake it. The cookie's `Secure` attribute waits on that decision.
- LAN mutations are unauthenticated today: pairing gates media, not writes.
  This is a known gap with an owner decision pending (T06 in
  `docs/owner-decisions-2026-12-30.md`).
- Content is stored as text and never rendered as source HTML; client JS uses
  `textContent`. Strict CSP on every response (`default-src 'self'`, no inline
  scripts), `nosniff`, `no-referrer`, `frame-ancestors 'none'`. Remote media
  is served from our copy, so publishers never see when he reads.
- Model boundaries: the summariser has no tools; Ask is read-only and grounded
  in validated excerpts with extractive citations; Research follows only links
  found in evidence. A fooled model cannot change sources, settings or
  ranking.

**The repo is public.** Personal data never enters it: reading data, source
choices, learned preferences, the diary and feedback live only in the data
folder, and each commit's staged diff is checked for personal details before
it lands. Tests and fixtures use invented readers and openly licensed or
purpose-written text.

## 8. Models

One provider kind: OpenAI-compatible endpoints on loopback, one per task,
typically llama-swap in front of several GGUF models. The policy is
`loaded-only`: background work uses what is already loaded, and otherwise the
extractive path answers. Rainbow does no model-loading orchestration;
llama-swap owns eviction, and sharing a GPU is treated as an estimate, never
claimed as more.

Prompts are versioned files built into the binary, with a registry and a
fixture set. Model evaluation (`docs/model-evaluation.md`) defines repeatable
comparison and promotion per role: compare runs are version-pinned end to end
(suite, prompt, schema, scorer), and a route is only promoted with evidence.
With no suitable model, Rainbow uses extractive evidence and says so.

There is no Ollama client and no remote provider. Loopback-only is a security
property, not a limitation to fix. The check is canonical, not a string
prefix: the endpoint must parse as `http://` with a host of 127.0.0.0/8,
`::1`, or exactly `localhost` (no userinfo, whitespace, or control
characters), so lookalike hosts such as `localhost.attacker.example` are
refused. LAN model servers would be a separate owner decision.

## 9. Looking after itself

- **`rainbow init`** creates the folder, writes a config and seeds the fixture
  corpus. It works with no model present.
- **`rainbow doctor`, `health`, `validate`** explain each problem and its fix.
  `serve` also warns about unknown config keys at startup (non-fatal: a typo
  must not take a feed down).
- **`rainbow backup`** uses SQLite's backup API, not a file copy, so committed
  WAL frames are included. `deploy/rainbow-backup.timer` runs it daily; the
  script proves the fresh backup restores with `rainbow drill` and keeps the
  14 newest.
- **`rainbow drill`** proves a backup restores: it copies the live database
  through SQLite's backup API into a temp folder, verifies it, restores it
  again, verifies that too, and matches the story count. `rainbow drill
  <file>` does the same for an existing backup plus its assets.
- **`rainbow maintain`** exposes the maintenance operations on demand:
  `prune <days>`, `revisions`, `health`, `disk`, `audit <days>`,
  `backups-audit`, `vacuum`, `permissions`. Inside `serve` the scheduler tick runs the daily
  retention and revision bounding automatically.
- **Private files** (T53/F21): the reading history, saved stories,
  preferences, diary, and pairing hashes live in a home folder that is
  created `0700` with `0600` database and backup files; fresh homes and
  backups are private from the first byte. `rainbow maintain permissions`
  repairs an existing home: it walks the folder and tightens those modes,
  never deleting or loosening anything.
- **`rainbow export-data`** writes JSON (stories, sources, saved,
  preferences); `rainbow sources export` writes OPML.
- **Scout** (`rainbow scout`) suggests candidate sources with provenance;
  nothing becomes a source without owner approval, and adds run the SSRF
  guard.
- **Experiments** (`rainbow experiment`) try a learned-policy delta and undo
  it unless it clearly wins; missing data changes no policy.
- **`rainbow reindex`** recomputes every embedding before swapping the model,
  so a failed reindex never leaves the feed without vectors.
- The system never rewrites its own code. Agents improve the code through
  commits and tests; the running system tunes itself only within the bounds in
  `learning.md`.

## 10. Testing

The full suite runs offline: crate-root unit tests (one module per area under
`src/tests/`), a hermetic e2e suite (`tests/http.rs`) that spawns the real
binary on a free port with temp homes, and fuzz tests over the parsers, the
proxy policy and attribute residue. Security-relevant pins are
mutation-proven: break the code, watch the test redden, restore, zero residue.

CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`,
`clippy -D warnings`, `validate_build.py` and the whole test suite. Perf
budgets live in `scripts/perf_check.sh`, `perf_scale_check.sh` and
`release_receipt.py`.

The original test plan also imagined property tests, axe runs, a simulated
month on a fake clock and full-rate load tests. Several of those now exist:
`tests/fuzz.rs` fuzzes the parsers, the proxy policy and attribute residue;
`scripts/contrast_check.py` measures WCAG contrast for every text/background
pair in `ui.css`; `scripts/stress_check.py` hammers the read path with
concurrent workers against a corpus copy; `scripts/reading_flow_check.py`
drives a real browser through the reading flow; and
`l04_simulated_month_ages_out_unsaved_keeps_saved` simulates a month on a
fake clock. Property tests and axe runs remain direction, not claims, and are
tracked in `docs/build/improvements.md`.

## 11. Deliberately not built

- **TLS in the binary.** Decided route: a configured trusted local proxy (X01).
- **Sealed feed pages / feed handles.** Replaced by the live fresh head;
  revisit only with latency evidence at larger scale.
- **Job priorities, dedupe keys, dead-letter states.** Lease plus backoff
  covers the current load.
- **Ollama / arbitrary remote providers.** The local build stays
  loopback-only, a security property. The cloud build's single
  allowlisted remote provider (C04/C07, `docs/cloud-config.md`) is the one
  documented exception; anything off the allowlist is refused.
- **TTS binaries.** E03 deferred by owner decision; the browser's
  `speechSynthesis` is used meanwhile.
- **Authenticated LAN mutations.** Known gap, owner decision pending (T06).