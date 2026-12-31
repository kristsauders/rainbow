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
| — | — | — | — | — |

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
