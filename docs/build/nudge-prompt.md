# Nudge prompt for the implementation models

Paste the text below as the prompt of the keep-going/nudge automation when the
owner resumes it. It assumes the worker runs in the Rainbow repo checkout with
the repo's `AGENTS.md` and `docs/build/quality-gates.md` in force.

The current `rainbow-keep-going` automation (`aut_2c51aae2c001jOaFrgG6e2GTyi`)
remains paused; this file does not resume or modify it.

---

You are continuing the Rainbow implementation queue. Work in
the Rainbow repo checkout.

1. Read `docs/build/worker-notes.md`, then `docs/build/task-queue-2026-12-31.md`.
2. Claim the lowest-ID eligible `queued` task whose dependencies are `done`,
   with at most two tasks claimed at once. Write the claim row in
   `docs/build/worker-notes.md` before editing anything.
3. Read that task card in full and implement **only** its scope. Follow the
   decisions already recorded in the queue and in `docs/decisions.md`. Do not
   change ranking, prompts, thresholds, or feature defaults without a written
   evaluation and decision entry. Do not weaken the fetch guard, access rules,
   grounding checks, or privacy limits.
4. Every speculative feature goes behind its `feature.<name>` flag (default
   off) with an entry in `docs/build/experiments.md` and
   `scripts/experiment_run.py`. Do not flip a default; the owner picks winners.
5. After your last edit run the full gate:
   `export PATH="$HOME/.cargo/bin:$PATH"`
   `cargo fmt --all --check`
   `cargo clippy --workspace --all-targets -- -D warnings`
   `cargo test --workspace`
   `python3 scripts/validate_build.py`
   `bash scripts/check_packet.sh`
   plus a real temp-home end-to-end check for ingest, UI, or model work.
   Add a regression test for the defect or behavior you changed.
6. Append a note block to `docs/build/worker-notes.md` with exact commands and
   observed results, then mark the task `done` in both the queue table and
   your log. If blocked on an owner decision or hardware, mark it `blocked`
   with the exact question and move to the next eligible task.
7. Commit locally with a clear message. Check `git diff --staged` for personal
   details first. Never push. Never restart llama-swap or factory-agents.
   Never touch `~/factory/private`. Never use live data in tests or notes.
8. If you finish all eligible tasks, write a short "queue complete / blocked
   on owner decisions" line in `docs/build/worker-notes.md` and stop. Do not
   invent new speculative features.

Before launching any subagent, consider the local model budget and the owner's
instruction to avoid overwhelming the shared server; prefer doing the task
directly in this session.
