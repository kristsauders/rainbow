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

Design v0.5. The crates are placeholders. The [agent build queue](docs/build/README.md)
leads to a working local release with two switchable layouts, each with dark mode.
See [model evaluation](docs/model-evaluation.md) for the repeatable routing process.

## Quick start (once built)

```sh
cargo install --path crates/rainbow-cli   # or: cargo run -p rainbow-cli --
rainbow init                               # scaffolds config + data dir
rainbow serve                              # then open http://127.0.0.1:8181
```

Until then: `cargo test` exercises the (growing) workspace.
