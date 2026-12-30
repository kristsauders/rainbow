# Rainbow

A personal, self-hosted news experience. You choose the sources. Ranking is
guided by benefit to you, not clicks or revenue. Runs locally, moves
easily, and is built to be iterated on by agents and humans alike.

**Start here:** the north star is [`ORIGINAL-BRIEF.md`](ORIGINAL-BRIEF.md)
(the founding brief, verbatim). The design is
[`docs/design.md`](docs/design.md) (v0.1 draft, under iteration).
Decisions live in [`docs/decisions.md`](docs/decisions.md).

## Status

Design phase. No code yet. Next: iterate the design, then break it into
tasks, then build milestone by milestone (feed end-to-end early).

## Quick start (once built)

```sh
cargo install --path crates/rainbow-cli   # or: cargo run -p rainbow-cli --
rainbow init                               # scaffolds config + data dir
rainbow serve                              # then open http://127.0.0.1:8787
```

Until then: `cargo test` exercises the (growing) workspace.
