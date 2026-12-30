# Rainbow

A personal, self-hosted news experience. You choose the sources. Ranking is
guided by benefit to you, not clicks or revenue. Runs locally, moves
easily, and is built to be iterated on by agents and humans alike.

It gathers from places you choose and good ones it finds, works out what is new and what matters, and
presents it as one endless feed: as easy as social media, and actually good for
you. It keeps finding better sources and learning what you value.

**Start here**

1. [`ORIGINAL-BRIEF.md`](ORIGINAL-BRIEF.md): the north star, verbatim
2. [`docs/philosophy.md`](docs/philosophy.md): what it owes its reader and the people in the news
3. [`docs/design.md`](docs/design.md): the product, scope and roadmap
4. [`docs/ui.md`](docs/ui.md): how it looks and behaves
5. [`docs/learning.md`](docs/learning.md): how it finds sources and improves itself
6. [`docs/architecture.md`](docs/architecture.md): how it is built
7. [`docs/decisions.md`](docs/decisions.md): what is decided and what is proposed

Agents: read [`AGENTS.md`](AGENTS.md).

## How it works

You choose the sources. Rainbow fetches them, works out what is new and what
matters, and serves one fast, endless feed. The feed itself needs no AI — it is
built from transparent, inspectable steps. A local model is optional and only
ever answers on demand.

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
One endless feed: fast, minimal —
      no ads, no trackers, no time-spent optimization

Optional, on-demand, local model (loopback/LAN only, never remote by default):
   Ask about a story · Research ("go deeper") · pull out figures
   grounded + cited · abstains when evidence is thin ·
   extractive fallback when no model is configured
```

## What it stands for

The brief in [ORIGINAL-BRIEF.md](ORIGINAL-BRIEF.md) is the north star, stored
verbatim. The principles it prioritizes:

- **Your sources, your feed.** No platform decides what you see, or when.
- **Value for your time, never time spent.** No dwell, click or revenue
  optimization and no engagement tricks; learning serves benefit to you.
- **Major events first, then value to you.** Significance is transparent code.
- **Grounded or silent.** Answers cite stored evidence and abstain rather than
  invent; figures are verbatim quotes. Fetched content is data, never
  instructions.
- **Local and private.** Runs on your machine and LAN, no trackers, and the fetch
  guards (size caps, SSRF blocking) are never weakened to pass a test.
- **Fast and calm.** Blazing-fast and minimalist, no navigation burden; an
  endless feed that is never padded.
- **Self-improving within fixed bounds.** It finds sources and learns your
  taste, but goals, ethics, security and code stay out of its reach, and every
  change is logged with undo.
- **Portable by construction.** Providers and config, nothing hardcoded.

## Status

Working local release. One Rust binary plus a SQLite data folder: conditional RSS/Atom/JSON feed
ingest every 10 minutes by default, sealed feed pages that a plain reload refreshes, Reading and
Index layouts with light/dark/system themes, full-screen story reader, full-text extraction (opt-in),
search, saved, feedback-driven preferences, Ask, research jobs, OPML source packs, pairing, backup
and restore. The full review task list lives in `docs/review-2026-12-30-full.md`.

## Quick start

```sh
cargo build --release -p rainbow-cli
export RAINBOW_HOME="$HOME/.local/share/rainbow"   # or any folder
./target/release/rainbow init                       # scaffolds config, db and fixture corpus
./target/release/rainbow sources install            # 34 verified starter feeds
./target/release/rainbow ingest                     # fetch first stories
./target/release/rainbow serve 0.0.0.0:8181         # open http://127.0.0.1:8181
```

The server's in-process scheduler then ingests and refreshes the head page every 10 minutes.
`rainbow validate` reports which tasks use a local model provider and which stay extractive.
