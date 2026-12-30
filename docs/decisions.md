# Decisions (ADRs)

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
- **Status:** proposed.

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
