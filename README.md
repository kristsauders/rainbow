# Rainbow

A self-hosted news feed that rewards your time instead of charging you for
your attention. You choose the sources. Rainbow fetches them, works out what
is new and what matters, and serves one fast, endless feed: as easy as social
media, and actually good for you. No ads, no trackers, no engagement tricks,
and every source reformatted into one clean reading surface: no pop-ups, no
ad slots, one consistent typography and real paragraphs.

It runs as a single Rust binary on your own machine and serves over your LAN.
A local language model is optional: when one is configured it writes the gist
and the coverage comparison; when one is not, plain code does the same job.
Either way the read path never waits on a model.

![Rainbow feed](docs/img/feed-light.png)

![A Rainbow story page](docs/img/story-light.png)

<details>
<summary>Dark mode</summary>

![Rainbow feed, dark](docs/img/feed-dark.png)

![A Rainbow story page, dark](docs/img/story-dark.png)

</details>

## What you get

- **One feed, your sources.** Install 51 verified feeds or add your own RSS,
  Atom or JSON Feed. Nothing decides what you see or when.
- **Pictures without the tracking.** Stories can carry a lead image that
  Rainbow fetches and stores itself, re-encoded to a bounded size: the
  publisher never learns who is reading, and a dead publisher link never
  empties your feed.
- **It tells you why a story is here.** Every story can carry a short
  honest explanation of its place in the feed: what it scored on, what
  related coverage moved it.
- **Install it as an app.** One tap adds Rainbow to your phone or desktop
  home screen and it runs like a native app. No account, no store, no
  phone-home.
- **Major events first, then what matters to you.** Significance is
  transparent code (documented-impact keywords, 0-100), then your learned
  taste, then freshness. A visit freezes its page order so the feed never
  reshuffles under you mid-read; a clean reload gives a fresh head that
  skips stories you read and ranks ones you merely saw below unseen ones.
- **Story pages that respect your time.** A story reads as a brief: a gist of
  the facts, verbatim quotes and a dated timeline when the text carries them,
  a note on how coverage differs when more than one outlet covered the event,
  the other sources counted honestly (wire copies don't count as independent),
  background from your feed when it adds context, figures quoted verbatim, and
  the reader tools (feedback, ask, go deeper) tucked into one disclosure at the
  end. Retention prunes old stories automatically, so storage stays bounded.
- **Answers that stay grounded.** Ask and "go deeper" cite stored passages
  and abstain rather than invent; fetched content is treated as data, never
  as instructions.
- **It learns your taste, transparently.** Feedback adjusts topic weights;
  every learned change is logged and undoable. Goals, ethics, security and
  code stay out of its reach.
- **Yours to keep.** One SQLite file plus a config folder. OPML source packs,
  pairing, backup and restore. Portable by construction.

## How it works

```text
Your sources (RSS / Atom / JSON)
   |  fetched every 10 min by default
   v
Store: title + the publisher's own summary + link
   |  (full article text is opt-in and size-capped)
   v
Dedupe & cluster:
   |  same URL -> one story with tracked revisions
   |  same event from other outlets -> "Other sources"
   |  (independence counted, not wire copies)
   v
Score significance: major-event keywords -> 0-100
   |  (plain code, not a model's opinion)
   v
Rank & seal pages: major first, then your learned taste,
   |  then fresh; pages are pinned so the feed never
   |  reshuffles under you mid-read
   v
Lead images (optional): fetched and stored server-side,
   |  re-encoded and size-capped; the publisher never
   |  sees the reader, dead links never empty the feed
   v
One endless feed: fast, minimal —
      no ads, no trackers, no time-spent optimization

Optional local model (loopback/LAN only, never remote by default):
   background: story gists · how-coverage-differs notes
   on demand: ask about a story · research ("go deeper") · figures
   grounded + cited · abstains when evidence is thin ·
   extractive fallback when no model is configured
```

A story's identity is the link its publisher's feed declares: the Atom
`<link href>`, the RSS `<link>`, the JSON Feed `url`. Links inside article
content (banners, related-story links) are never used as a story URL. That
rule is hard-won: one feed's banner link once keyed every article under two
Google URLs and grew a single story to 1,376 fake revisions (the Chalkbeat
case, `docs/decisions.md`).

## Grounded by design

- **Grounded or silent.** Generated text (gist, coverage comparison) is
  checked against the stored source text: numbers and quotes must appear
  verbatim or they are dropped, citations link to the passages, and thin or
  missing evidence means the panel says so and stops. No manufactured
  balance, no invented claims.
- **The fetch guards are never weakened.** Size caps, SSRF blocking, no
  logged-in sessions, no bypassing refusals. They stay that way even to pass
  a test.
- **Local and private.** It runs on your machine and LAN. Model calls stay on
  loopback; a daily budget bounds model use, and exhaustion falls back to
  extractive code.
- **Fast and calm.** Minimalist, instant-feel pages; an endless feed that is
  never padded.

## Quick start

```sh
cargo build --release -p rainbow-cli
export RAINBOW_HOME="$HOME/.local/share/rainbow"   # or any folder
./target/release/rainbow init                       # scaffolds config, db and fixture corpus
./target/release/rainbow sources install            # 51 verified starter feeds
./target/release/rainbow ingest                     # fetch first stories
./target/release/rainbow serve 0.0.0.0:8181         # open http://127.0.0.1:8181
```

The server's in-process scheduler then ingests and refreshes the head page
every 10 minutes. `rainbow validate` reports which tasks use a local model
provider and which stay extractive.

The server shuts down gracefully: on SIGTERM or SIGINT (what `systemctl
restart` sends) it stops accepting, lets in-flight requests finish (bounded
at 5 s), returns any background job it still holds to the queue so the next
process picks it up immediately, and exits. No stale leases, no lost model
calls on a deploy.

## Status

Working local release. One Rust binary plus a SQLite data folder: conditional
feed ingest, sealed feed pages, Reading and Index layouts with light/dark
themes, server-stored lead images, home-screen web app, full-screen story
reader with gist and coverage comparison, opt-in
full-text extraction, search, topic browsing, saved, feedback-driven
preferences, Ask and research jobs, community threads where they add
context, OPML source packs, pairing, backup and
restore, automatic retention, and a small `/stats` page showing request
latency and model budgets. Screenshots above come from the built-in fixture corpus, which is
synthetic; no real article content is shipped.

## Going deeper

- [`docs/philosophy.md`](docs/philosophy.md): what it owes its reader and the
  people in the news
- [`docs/design.md`](docs/design.md): the product, scope and roadmap
- [`docs/ui.md`](docs/ui.md): how it looks and behaves
- [`docs/learning.md`](docs/learning.md): how it finds sources and improves
  itself
- [`docs/architecture.md`](docs/architecture.md): how it is built
- [`docs/performance.md`](docs/performance.md): the speed and footprint
  goals, and what the live instance measures
- [`docs/cloud.md`](docs/cloud.md): what it would take to run Rainbow in
  the cloud, what it costs and how it scales
- [`docs/legal-notes.md`](docs/legal-notes.md): the legality of aggregating
  and serving news, by feature and by posture
- [`docs/decisions.md`](docs/decisions.md): what is decided and what is
  proposed
- [`ORIGINAL-BRIEF.md`](ORIGINAL-BRIEF.md): the north star, stored verbatim

Agents: read [`AGENTS.md`](AGENTS.md).
