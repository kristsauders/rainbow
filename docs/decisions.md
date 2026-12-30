# Decisions (ADRs)

Append-only. Each entry: date, decision, why, alternatives considered.
Status: `proposed` until the user confirms, then `accepted`.

## 2026-12-29 — Project charter
- **Decision:** Build a personal, self-hosted, Rust-based news system
  (working name *Pulse*), locally owned, LLM-provider-agnostic, with all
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
- **Status:** proposed.

## 2026-12-29 — Design before tasks
- **Decision:** Iterate `docs/design.md` with the user before any detailed
  task breakdown or implementation.
- **Status:** accepted (explicitly requested).

## 2026-12-29 — Repo location
- **Decision:** `~/pulse` (outside `~/factory`, which is the agent-machine
  repo; this project is independent and must be movable).
- **Status:** proposed.
