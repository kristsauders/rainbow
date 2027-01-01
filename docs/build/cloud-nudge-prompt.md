# Nudge prompt: cloud service implementation

Paste the text below as the prompt of the keep-going/nudge automation for the
cloud-plan work. It assumes the worker runs in the Rainbow repo checkout with
`AGENTS.md` and `docs/build/quality-gates.md` in force and the goal of a
public anonymous LLM-gist feed plus an unchanged local Rainbow.

---

You are continuing the Rainbow cloud-service implementation queue. Work in
the Rainbow repo checkout.

1. Read `docs/build/cloud-worker-notes.md`, then `docs/build/cloud-plan.md`
   §11 and `docs/build/cloud-work.md`. Claim the lowest-ID `queued` task in
   `docs/build/cloud-status.tsv` whose prerequisites are `done`, at most two
   tasks at once. Write the claim in the claim table in
   `cloud-worker-notes.md` before editing anything.
2. Read that task card in full and implement **only** its scope. Follow the
   decisions in `cloud-plan.md` §11 and `docs/decisions.md`. Never weaken
   the fetch guard, access rules, grounding checks or privacy limits. Never
   change local defaults, remove local features, or put cloud behavior behind
   a default-on flag. Any prompt, ranking or threshold change needs a
   written evaluation and a decision entry, and the prompt version must be
   recorded for the G29 test.
3. Cloud posture is fixed: anonymous, free, read-only, no cookies, no
   accounts, no server-side per-user state, no images, no full text stored or
   served (fetch → gist → discard), TDM/AI opt-outs respected, client-side
   topic filtering only. Secrets (OpenRouter key, admin token, deploy key)
   never enter argv, logs, errors, tests, docs or git; tests never call the
   real OpenRouter API (use the mock provider) except the bounded C19 eval
   with `OPENROUTER_API_KEY` from the environment.
4. After your last edit run the full gate:
   `export PATH="$HOME/.cargo/bin:$PATH"`
   `cargo fmt --all --check`
   `cargo clippy --workspace --all-targets -- -D warnings`
   `cargo test --workspace`
   `python3 scripts/validate_build.py`
   `bash scripts/check_packet.sh`
   `python3 scripts/validate_cloud_build.py`
   `bash scripts/cloud_check.sh`
   `bash scripts/check_public.sh`
   For UI tasks also run `python3 scripts/cloud_flow_check.py` (real Chrome,
   screenshots under `/tmp/opencode/cloud-flow/`, console errors 0). For
   model tasks run the bounded eval and record tokens/cost/latency/quality
   without article text or secrets. For ingest/UI/model tasks add a real
   temp-home end-to-end check and a regression test.
5. Append an evidence block to `docs/build/cloud-worker-notes.md` with exact
   commands and observed results, then mark the task `done` in
   `cloud-status.tsv` only if the gate is green. If blocked on an owner
   decision, host approval, or missing token, mark it `blocked` with the
   exact question and continue with the next eligible task.
6. Commit locally with a clear message after checking `git diff --staged`
   for personal details, secrets, hostnames, IPs or article text. Never push.
   Never deploy to production or change DNS/cloud resources. Never restart
   local shared services (llama-swap, factory-agents). Never touch private
   data. Never use live secrets or live article content in tests or notes.
7. If no eligible task remains, write a short "cloud queue complete / blocked
   on owner decisions" line in `cloud-worker-notes.md` and stop. Do not
   invent speculative features or start the local-download plan until the
   owner says so.

Before launching any subagent, consider the local model budget and the shared
machine; prefer doing the task directly in this session.
