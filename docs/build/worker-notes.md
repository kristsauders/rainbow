# Worker notes and progress log — 2026-12-31 queue

This is the shared notebook for small models working through
`docs/build/task-queue-2026-12-31.md`. Keep it short, factual, and current.

**Rules:**
- One worker claims at most **two tasks** at a time. Pick the lowest-ID
  eligible `queued` task whose dependencies are `done`.
- Write the claim row before editing; write the evidence row only after the
  full gate is green and the temp-home end-to-end check is recorded.
- Never put personal details, reading data, titles from the live corpus,
  learned preferences, private hostnames, or secrets here. Task IDs, test
  names, counts, and commands only. This repo is public.
- If a task needs an owner decision, mark it `blocked` with the exact question
  and move to the next eligible task. Do not guess.
- Update the task status column in `docs/build/task-queue-2026-12-31.md` when
  a task changes state, so the queue stays the single source of truth.

## Claim / completion log

| Task | Worker | Claimed (UTC) | Gate + e2e evidence | State |
|---|---|---|---|---|
| T63 | host-opencode | 2026-12-31 14:55 | see note below | done |

### T63 — Feature flag foundation (done)
- Files: `crates/rainbow-config/src/lib.rs`, `config/rainbow.example.toml`.
- What changed: added `feature_enabled` (on only for "true"/"1"/"on",
  case-insensitive) and well-formed `feature.<token>` key acceptance in
  `parse_config` (ASCII alnum/`_`/`-`, ≤40 chars; other `feature.*` shapes
  stay unknown so `rainbow validate` rejects them). Example config documents
  all flag names, commented and off.
- Decision / deviation from card: none. CLI calls `rainbow_config` directly;
  no re-export shim needed.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 411 pass
  (3 new: t63_feature_enabled_only_on_true_1_on,
  t63_parse_config_accepts_feature_keys_and_rejects_typos,
  t63_feature_key_shape); validate_build ok (46 packets); check_public ok.
- End-to-end: temp-home `rainbow validate` accepts `feature.gravity = "on"`
  (exit 0, key listed); `feature. = "on"` exits 2 with unknown-key error.
  `experiment_run.py gravity` on a DB copy produces report.html with A/B
  probes 200 and identical page sizes.
- Follow-ups noticed: none.

## Task note template

Append one block per completed or blocked task:

```markdown
### T<ID> — <title> (<state>)
- Files: ...
- What changed: 1-3 sentences.
- Decision / deviation from card: ... (or "none")
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace (N pass); validate_build ok; check_packet ok.
- End-to-end: <exact command + observed result in a temp home>.
- New tests: <test names>.
- Follow-ups noticed: ... (or "none")
```

## Running pointers

- Review evidence: `docs/reviews/whole-system-review-2026-12-31.md`
- Queue: `docs/build/task-queue-2026-12-31.md`
- Experiment workbench: `docs/build/experiments.md`, `scripts/experiment_run.py`
- Quality gates: `docs/build/quality-gates.md`
- Historical ledger: `docs/build/improvements.md`, `docs/build/handoff.md`
- Do not touch `~/factory/private`, do not restart llama-swap or
  factory-agents, do not push, and do not rewrite Git history.
