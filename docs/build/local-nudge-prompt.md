# Nudge prompt: local download and onboarding implementation

Paste the text below as the prompt of the keep-going/nudge automation for the
local reader plan, after the cloud queue is done or when the owner starts it.

---

You are continuing the Rainbow local-reader implementation queue. Work in
the Rainbow repo checkout.

1. Read `docs/build/local-worker-notes.md`, then `docs/build/local-plan.md`
   and `docs/build/local-status.tsv`. Claim the lowest-ID `queued` task whose
   prerequisites are `done`, at most two tasks at once. Write the claim in
   the claim table in `local-worker-notes.md` before editing anything.
2. Read that task card in full and implement only its scope. Follow the
   decisions in `local-plan.md` and `docs/decisions.md`. Never weaken the
   fetch guard, access rules, grounding checks or privacy limits. Never put
   secrets, personal data, live article text or tokens in the repo. Local
   Rainbow keeps every feature; never remove or default-off existing
   functionality. Prompt/ranking/threshold changes need an eval + decision
   entry and the G29 prompt version record. Speculative features stay behind
   `feature.<name>` flags default off.
3. After your last edit run the full gate:
   `export PATH="$HOME/.cargo/bin:$PATH"`
   `cargo fmt --all --check`
   `cargo clippy --workspace --all-targets -- -D warnings`
   `cargo test --workspace`
   `python3 scripts/validate_build.py`
   `bash scripts/check_packet.sh`
   `bash scripts/check_public.sh`
   plus `bash scripts/local_check.sh`, the browser flow for UI tasks, a
   temp-home end-to-end check, and OS-matrix checks for cross-platform work.
4. Append an evidence block to `docs/build/local-worker-notes.md` with exact
   commands and observed results, then mark the task `done` in
   `local-status.tsv` only if the gate is green. If blocked on an owner
   decision, signing certificate, or hardware, mark it `blocked` with the
   exact question and continue with the next eligible task.
5. Commit locally with a clear message after checking `git diff --staged`
   for personal details. Never push. Never publish releases or install
   system packages without owner approval. Never restart shared local
   services (llama-swap, factory-agents). Never touch private data.
6. If no eligible task remains, write "local queue complete / blocked on
   owner decisions" in `local-worker-notes.md` and stop. Do not invent
   scope.

Before launching any subagent, consider the local model budget and the shared
machine; prefer doing the task directly in this session.
