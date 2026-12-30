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

## Status

Working local release. One Rust binary plus a SQLite data folder: conditional RSS/Atom/JSON feed
ingest every 10 minutes by default, sealed feed pages with a "Newer stories" refresh, Reading and
Index layouts with light/dark/system themes, full-screen story reader, full-text extraction (opt-in),
search, saved, feedback-driven preferences, Ask, research jobs, OPML source packs, pairing, backup
and restore. The full review task list lives in `docs/review-2026-12-30-full.md`.

## Quick start

```sh
cargo build --release -p rainbow-cli
export RAINBOW_HOME="$HOME/.local/share/rainbow"   # or any folder
./target/release/rainbow init                       # scaffolds config, db and fixture corpus
./target/release/rainbow sources install            # 19 verified starter feeds
./target/release/rainbow ingest                     # fetch first stories
./target/release/rainbow serve 0.0.0.0:8181         # open http://127.0.0.1:8181
```

The server's in-process scheduler then ingests and refreshes the head page every 10 minutes.
`rainbow validate` reports which tasks use a local model provider and which stay extractive.
