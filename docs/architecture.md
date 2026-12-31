# Architecture

How Rainbow is built. The product rules are in `design.md`. Numbers marked *assumed*
are planning estimates and must be replaced by measurements.

## 1. Shape

One Rust binary and one data folder. The server, scheduler and workers run in the
same process. SQLite is the only database.

```
sources -> fetch -> extract -> group -> understand -> compose -> serve
             |         |         |          |            |
             +---------+---- SQLite and blobs -----------+
```

Two properties matter most:

- **Everything left of `serve` can stop**, and prepared feed pages still open fast.
- **`understand` is optional.** With no LLM at all, Rainbow is still a good reader.

| Crate | Owns | May depend on |
|---|---|---|
| `core` | Types, ids, clock, errors. No I/O | none |
| `config` | Schema, loading, validation, secrets | core |
| `fetch` | HTTP, politeness, SSRF guard, browser adapter | core, config |
| `extract` | Untrusted bytes to safe data: feeds, articles, images | core |
| `store` | SQLite, migrations, search, blobs, backup | core |
| `llm` | Chat, structured output and embedding providers; prompts | core, config |
| `enrich` | Summaries, claims, entities, gravity, grounding checks | core, llm |
| `intel` | Grouping, trends, scoring, composing. Pure functions | core |
| `agent` | Ask and Research loops, tool permissions | core, store, llm |
| `tts` | Speech providers and speech scripts | core, config |
| `engine` | Scheduler, jobs, model policy, maintenance. Wires the pipeline | all above |
| `ui` | Templates, assets, figure rendering | core |
| `server` | HTTP, sessions, streaming | engine, store, agent, ui |
| `cli` | Commands | engine, server |

Crate names carry the `rainbow-` prefix. `intel` and `enrich` do not touch the
database: `engine` loads their inputs and saves their outputs. That keeps the parts
needing the most judgment easy to test.

Stack: Tokio, axum, serde, rusqlite with bundled SQLite. Any other dependency needs
a reason in its commit message.

## 2. Jobs

A job has a `kind`, a unique `dedupe_key`, a priority, `run_after`, `attempts` and a
**lease**. The lease is set at claim time from the kind's worst-case handler
duration (model kinds 150 s for one call, article fetch 90 s, ingest 15 min,
everything else 60 s), so a legitimate long run is never reclaimed mid-flight;
an expired one is reclaimed after a crash.
Handlers may run twice, so each writes its result and marks the job done in a single
transaction conditional on its current lease generation. Renewals and completions
with stale generations fail. External side effects are either idempotent or represented
as a durable follow-up action with its own key.

- Retries back off with jitter. After five failures a job is `dead` and visible in
  `doctor`. Permanent errors (404, 410, robots denial) do not retry.
- A panic is caught at the job boundary, which is why release builds must unwind.
- Order of priority: things he is waiting for, then upcoming feed pages, then the rest.
- When work piles up, optional enrichment is dropped first and fetching last.

## 3. Data

UUIDv7 ids. Times are stored as UTC milliseconds and displayed in local time. A
publisher's date is a claim: if it is in the future or missing, use the first-seen
time and flag it.

| Table | Key contents |
|---|---|
| `sources` | kind, url, options, enabled, owner's note, health |
| `fetches` | source, status, validators, blob hash, time |
| `items` | source, canonical url, author, title, description, body, language, published, first seen, extraction confidence |
| `item_revisions` | earlier versions of a changed item |
| `item_groups` | copies of the same text; the origin, when known |
| `subjects` | kind (`story`; later `work`), state, gravity, first seen, current revision |
| `subject_members` | subject, item, when and why it joined |
| `subject_revisions` | headline, voice, summary, claims, form, media. **Immutable** |
| `claims` | text, status, supporting and opposing passages |
| `passages` | item revision, start, end, exact quote |
| `figures` | type, data, a passage for each value |
| `entities`, `subject_entities` | name, kind, `public` flag |
| `embeddings` | owner, model id, dimensions, vector |
| `outputs` | every model result: task, model, prompt version, input hash, tokens, time |
| `feeds` | one visit's sequence: started, composer version |
| `feed_pages` | feed, number, composed at, sealed |
| `feed_entries` | page, position, subject, **revision**, form, reasons |
| `candidates` | possible sources: found through, stage, evidence |
| `changes` | the diary: what changed, why, how to undo it |
| `events` | save, open, listen, ask, more, less, mute, finish, dwell |
| `reads` | subject and the revision he last saw |
| `position` | feed, entry and offset, shared across devices |
| `preferences` | topic or source, weight, origin (`told` or `learned`) |
| `jobs`, `browser_log`, `settings` | operations |

Feed entries point to a *revision*, so nothing he is reading can change underneath
him. Comparing `reads` with the current revision gives "Changed since you read it".

**SQLite.** WAL mode, one dedicated writer connection and a small pool of readers.
Model and network calls never happen inside a transaction. Migrations are numbered,
only go forward, and take a backup first.

**Retention.**

| What | Default |
|---|---|
| Raw fetches | 30 days |
| Full text of unsaved items | 180 days, then compacted to title, link, author, date, description and cited passages |
| Stories, claims, passages | kept |
| Anything saved, with its media | kept |
| Feeds | 90 days |
| Raw events | 12 months, then summarized into preferences |

Compaction never removes a passage that a summary or claim cites.

**Search.** Combine FTS5 and embedding results by reciprocal rank fusion, then prefer
recent. Exact phrases always win. With no embedder, it is FTS5 only.

## 4. Pipeline

**Extract.** Feed text first, then the page if permitted. Text is stored without
HTML; structure is kept as a small set of block types. Each parser has size, depth
and time limits. Images are decoded, resized and re-encoded, which removes
metadata and anything hidden inside.

**Group copies.** Same canonical URL or hash, then near-duplicate text. Thirty copies
of one wire report are one voice. The origin comes from byline and agency credit.

**Group stories.** This uses no LLM in the normal case:

1. Find up to 50 candidates by time, shared rare terms and nearest vectors.
2. Score by vector similarity, shared names and places, and time distance.
3. Clear match: join. Clear miss: new story. Uncertain: start a new story and queue
   a question for the model, *same event, follow-up, or different?*
4. A follow-up links to the earlier story. It does not merge.

A wrong merge is worse than a missed one, because it can attach one person's facts to
another. Thresholds favor precision, and the owner can split or join by hand.

Story states are `emerging`, `developing`, `settled` and `revived`. Retraction is a
flag on an item or claim, not a story state.

**Embeddings run in our process, on the CPU.** This resolves the missing embedder,
the dependence on other software, and competition for the GPU. A small static model
(model2vec) and a small transformer (through ONNX or candle) will be compared on the
story fixtures. `init` downloads the winner after stating its size, and checks its
hash. Vectors from different models are never compared.

**Understand.** The model works on *stories* likely to appear, not on every item.

| Tier | Applies to | Work |
|---|---|---|
| 0 | every item | extraction, embedding, grouping, rules. No LLM |
| 1 | about 150 stories a day | gravity, topic, summary, entities |
| 2 | about 30 | claim comparison, timeline, figure |
| 3 | on request | research, Ask, speech |

*Assumed:* 80 sources at 15 items a day is 1,200 items and about 500 stories. Tier 1
at 4,500 tokens each is about 700K tokens a day, and tier 2 at 12K is about 360K. That
fits a 2M daily budget with room to spare. Summarizing every item would not fit.

**Check before showing.** A summary is a list of sentences, each with passage ids. Code
then verifies:

- every cited passage exists and quotes match exactly
- every number, date and proper name in the sentence appears in its passages
- hedges are kept, using a word list plus an optional second model pass

A failing sentence is retried once and then dropped. If the first sentence fails, the
publisher's description is used instead. These checks catch invented facts. They do not
catch every misleading emphasis, so a human-scored sample stays in the evaluation.

**Skip thin text.** Below about 120 words there is nothing to summarize.

### Subjects and domains

The feed holds **subjects**. In v1 every subject is a news story. Later it can also be a *work*: an
album, book, film or series. Shared machinery (sources, fetching, items, passages, feeds, interest,
search, Ask, Scout) knows only about subjects. Each domain supplies five things:

| A domain defines | News | Works, later |
|---|---|---|
| Identity: when two items are the same subject | same event | shared open identifiers |
| Value: what makes it worth showing | significance, novelty | taste fit, craft, surprise |
| Time | fades in days | barely fades |
| Forms | Lead, Standard and the rest | Work |
| Actions | save, ask, listen | also: want to, finished, loved, not for me |

News is the only domain built in v1. Its rules sit behind this interface so they do not leak into the
shared parts, and a tiny fake domain in the tests proves it. Nothing more is built for works until they
are wanted.

## 5. Composing and serving

The feed is a sequence of pages of about 20 entries. A background worker keeps a ready
head and aims to keep three pages ahead of consumption. Opening or scrolling does no
ranking, network fetch or model work. The first delivery may persist a feed handle or
seal a prepared page in a short transaction.

- Before a visit, the first pages are recomposed when enough has changed, at most every ten minutes.
- A page is *sealed* on first delivery, including prefetch. Seal and select its
  prepared generation atomically, then return it. Retries return the identical entries.
  Current correction/retraction notices are separate metadata tied to the pinned revision.
- Unsealed pages can be recomposed after an explicit more, less or mute, or a major event.
- Each composition knows everything already in this feed, so nothing repeats.
- If a page is missing, respond `preparing` with retry guidance and keep the current
  content readable. Only exhausted eligible inventory returns `exhausted`. Workers,
  not request handlers, can build fallback pages using the same quality floor.

Resume the last accessible anchor until explicit refresh. If its saved feed expired, retain
the story anchor when possible and say what changed. Cross-device resume restores the story and
nearby reading position, not a pixel offset tied to another screen. A clean visit with no
anchor starts at the current head, which recomposes when enough has changed (at most every
ten minutes), so an ordinary reload picks up new stories; there is no dedicated refresh button.

API, under `/api/v1`:

| Route | Purpose |
|---|---|
| `GET /feed`, `GET /feeds/{id}/pages/{n}` | open or resume; next page |
| `GET /stories/{id}?revision=` | a story |
| `GET /stories/{id}/why` | reasons |
| `POST /events` | batched, idempotent actions |
| `PUT /position` | reading place |
| `GET /search?q=` | search |
| `POST /ask`, `POST /research` | start a run |
| `GET /runs/{id}/stream`, `DELETE /runs/{id}` | follow or cancel (SSE, resumable) |
| `GET /audio/{id}` | speech, with range requests |
| `/sources`, `/preferences`, `/saved`, `/changes` | management |
| `GET /health` | status |

Errors are JSON with a stable `code`, a human `message` and a `request_id`. Every piece of
display text carries `voice` (`ui.md` §3).

## 6. Fetching

**Manners.** One request at a time per host with a pause between, conditional requests,
`Retry-After` respected, and an honest user agent linking to the project. Polling adapts
to how often a source really publishes, from 10 minutes to a day.

**Permission.** A feed the publisher offers may be read. Article pages follow robots.txt.
A 401, 403 or login page means no: we stop and tell the owner. We never disguise the
client, rotate addresses or use someone's archive to get around a refusal.

**Kinds.** First working release: `feed` (RSS, Atom, JSON Feed), guarded article
fetching and one public community adapter (Hacker News is the default candidate).
The source registry also leaves room for `page`, declarative `api`, Bluesky,
Mastodon, Lemmy, Wikimedia and `browser` as follow-ups. Reddit is out for now.

**Finding sources.** Scout (`learning.md` §2) uses this same fetcher, permission rules and
guard, with its own small request budget.

**Browser.** For pages that need JavaScript and permit automated reading. It uses its own
empty profile, submits nothing, and logs each navigation. It is off by default and has **no
logged-in sessions in v1**. Terms often forbid automating an account, and a live session is
the most dangerous thing we could hold. Because the browser does its own lookups and follows
redirects, it is pointed at a built-in loopback proxy that re-applies the allow-list and the
SSRF rules below to *every* request the browser makes, not just the first URL, pins the
resolved public IP, and refuses everything else. The proxy binds to 127.0.0.1 only, so nothing
off this machine can reach it. What the proxy refuses is recorded (bounded, in memory) and
written to `browser_log` when the navigation ends, so the owner can see what the browser tried
to reach and was denied.

**SSRF.** HTTP and HTTPS only. Resolve the name, reject private, loopback, link-local,
carrier-grade NAT and IPv6 equivalents, then connect to that exact address. Repeat for each
redirect. Cap redirects, bytes, decompressed bytes and time. The browser adapter goes through
the built-in loopback proxy above, which applies these same rules to every request, since the
browser does its own lookups.

## 7. Security

**What we protect:** the reading history, the machine, credentials, and the truth of what
is shown. **From:** hostile content, hostile web pages open in the same browser, other
devices on the network, and bad dependencies. Someone with the user's own account is out of
scope.

**Access.** Loopback by default. Even there, the server checks the `Host` header, because a
malicious website can otherwise reach a local service through DNS rebinding. To use a phone:

1. Set the LAN address and run `rainbow pair`.
2. It shows a QR code with a code that works once and expires in five minutes.
3. The device receives a session cookie: `Secure`, `HttpOnly`, `SameSite=Strict`, revocable by device.

Changes also require a matching `Origin`. Scripts use a bearer token. Cookies are needed
because browsers cannot attach a header to images, audio or page loads.

LAN pairing and authenticated LAN use require HTTPS through a configured trusted local
proxy or direct TLS. Loopback remains the default and the release check uses disposable
local test infrastructure. Do not change host networking to run it.

**Content.** Stored as text, never as HTML. Strict CSP with no inline or third-party script.
Remote media is served from our copy, so publishers never see when he reads.

**Models can be fooled.** Delimiters and instructions help but are not a boundary. The
boundary is what a fooled model can do:

- A summarizer has no tools. The worst case is a bad sentence, and checks catch many of those.
- Ask has read-only tools and cannot see reading history, preferences or config.
- Research can fetch, but only links found in evidence or returned by the search provider.
  The model picks a result by number and **cannot compose a URL**, so it cannot smuggle data
  out through one.
- No model output directly changes sources, settings or ranking. Scout and Tuner act through
  fixed rules in code, inside the bounds in `learning.md`. A model's opinion is only one input.

**Supply chain.** Locked dependencies, `cargo deny` in CI, hashes for downloaded models.
Secrets come from the environment or a `0600` file, and are redacted from logs.

## 8. Models

Providers: OpenAI-compatible, Ollama and mock. Each declares its context size and whether it
supports schemas. Each **task** has an ordered list of candidates, because the best model is
often the one already loaded.

**Sharing a GPU.** Three policies, set per provider:

- `loaded-only` (default for background work): use a candidate that is already loaded.
  Otherwise wait.
- `window`: allowed to load a model during set hours, in one batch.
- `on-demand`: may load a model now. For things he is actively waiting for.

A model server such as llama-swap reports what is loaded, not whether it is in use. So
background work also runs one request at a time and backs off when latency rises above its
own baseline. Polite sharing is an estimate, and the docs should not claim more.

**Prompts** are versioned files built into the binary, and can be overridden in the data
folder. Each has a schema and a fixture set. [Model evaluation](model-evaluation.md) defines
repeatable comparison and promotion for each role. Replay validated units before enabling
live output; a citation's existence does not prove its claim. Stream progress separately
from checked text. With no suitable model, use extractive evidence and explicit abstention.

**Research** plans questions, gathers up to a set number of pages, extracts passages, writes,
checks and stops. It has limits on steps, tokens and time, and saves partial work. A search
provider is optional and off until configured. Without one, it follows links from the evidence.

**Agent strategies.** Choose the Ask and Research strategy independently in config.
The engine supports extractive and model-backed implementations behind one request,
evidence and result contract. The harness owns tool dispatch, cancellation and output
checks; choosing a strategy or model endpoint never grants it additional capabilities.

## 9. Looking after itself

- **`init`** creates the folder, writes a config, finds local model servers, and offers source
  packs. It works with no model present.
- **Nightly:** backup through SQLite's backup API, integrity check, compaction, blob cleanup.
  Every run proves the fresh backup restores: `rainbow drill` restores it to a temporary
  folder and opens a feed from it. The 14 newest backups are kept.
- **Source care:** detects feeds that went silent, moved or began returning thin text, then
  suggests a fix. Permanent redirects are followed; anything else waits for approval.
- **Low disk:** stops media first, then fetching. It never stops reading.
- **`doctor`** explains each problem and its fix in one sentence.
- **Moving:** stop, copy the folder, start. `export` also writes open formats: OPML, JSON and
  saved stories as HTML.
- Agents improve the *code* through commits and tests. The running system tunes
  itself only within `learning.md`, and never rewrites its own code.

## 10. Testing

| Layer | How we know |
|---|---|
| Extract | Golden files from real pages; fuzzing on every parser |
| Fetch | A local hostile server: redirects, rebinding, bombs, slow responses |
| Grouping | Labeled story fixtures. Wrong merges near zero, reported apart from misses |
| Composer | Property tests: same input gives same page; no repeats across 50 pages; quality floor holds at any depth; limits hold; essentials never dropped; adjacency holds |
| Summaries | Grounding checks on recorded outputs, plus a human-scored sample |
| Injection | Hostile articles against each task, checking capabilities as well as text |
| Store | Kill the process at random points; migrate old databases; restore drill |
| Load | Full-rate ingest while measuring feed latency |
| UI | Return-to-place, voice rule, keyboard, axe, reduced motion, screenshots |
| Learning | Simulated readers with known tastes, including one who only opens outrage. Interests are found, variety holds, bad changes are undone |
| Scout | A fake web with good sites, spam rings, clones and dead ends |
| Whole | A simulated month on a fake clock, in minutes |

Tests run offline. A separate scheduled check visits live sources and reports drift; it never
blocks a commit. Performance budgets run on named hardware. CI runners are too noisy for
milliseconds, so there we track instruction counts and allocations.

**Fixtures needed first:** a breaking story over 48 hours, two similar events that must stay
separate, one wire story in 20 outlets, a correction, a retraction, an old story recirculated,
a story in several languages, thin feeds, hostile articles, and the full fixture day from
`ui.md` §14. The repo is public, so fixtures use openly licensed or purpose-written text.
Copyrighted recordings stay in a private folder outside git.

**Keeping the public repo safe.** The repo is public, so personal data never enters it: reading
data, source choices, learned preferences, the preference diary and feedback live only in the
data folder, and each commit's staged diff is checked for personal details before it lands.
Tests and screenshots use invented readers.
