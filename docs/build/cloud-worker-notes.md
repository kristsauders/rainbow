# Cloud worker notes

Progress log and claim table for the cloud plan
([`cloud-plan.md`](cloud-plan.md), cards in
[`cloud-work.md`](cloud-work.md), status in
[`cloud-status.tsv`](cloud-status.tsv), nudge prompt in
[`cloud-nudge-prompt.md`](cloud-nudge-prompt.md)).

## Rules for workers

- Claim the lowest-ID eligible `queued` task whose prerequisites are `done`.
  Write the claim in the table below **before** editing. At most two tasks
  claimed at once. Elsewhere follow repo `AGENTS.md` and
  [`quality-gates.md`](quality-gates.md).
- Implement only the card's scope. Add the tests it names. Record any
  reversible decision in the note block; ask the owner only for the open
  questions in `cloud-plan.md` §12.
- Never weaken the fetch guard, access rules, grounding checks or privacy
  limits. Never put secrets, personal details, live article text or
  screenshots with personal data in the repo. Never push from an
  implementation session; never deploy to production without owner approval;
  never restart local shared services (llama-swap, factory-agents) or touch
  private data.
- Gate after the last edit:
  `export PATH="$HOME/.cargo/bin:$PATH"`
  `cargo fmt --all --check`
  `cargo clippy --workspace --all-targets -- -D warnings`
  `cargo test --workspace`
  `python3 scripts/validate_build.py`
  `bash scripts/check_packet.sh`
  `python3 scripts/validate_cloud_build.py`
  `bash scripts/cloud_check.sh`
  `bash scripts/check_public.sh`
  plus a temp-home end-to-end check and the Chrome flow (`scripts/cloud_flow_check.py`)
  for UI tasks, and the bounded eval for model tasks.
- Mark `done` in `cloud-status.tsv` only when the gate is green and the
  evidence names tests, commands and observed results. If blocked, mark
  `blocked` with the exact question and move to the next eligible task.
- Commit locally with a clear message after checking `git diff --staged` for
  personal details. Never push.

## Claim table

| Task | Claimed by / when | Note |
|---|---|---|
| C00 | host session 2027-01-01 | done; evidence below |
| C24 | host session 2027-01-01 | done; owner picked Meadow News / meadow.news |

## Progress log

Append one block per completed or blocked task:

```markdown
### C<ID> — <title> (<state>)
- Files: ...
- What changed: 1-3 sentences.
- Decision / deviation from card: ... (or "none")
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace (N pass); validate_build ok; check_packet ok; validate_cloud_build ok; cloud_check ok; public ok.
- End-to-end: <exact command + observed result in a temp home>.
- New tests: <test names>.
- Follow-ups noticed: ... (or "none")
```

## Running pointers

- Cloud plan: `docs/build/cloud-plan.md`
- Cards: `docs/build/cloud-work.md`
- Tracker: `docs/build/cloud-status.tsv`
- Nudge prompt: `docs/build/cloud-nudge-prompt.md`
- Cost model: `docs/cloud.md`
- Legal posture: `docs/legal-notes.md`
- Quality gates: `docs/build/quality-gates.md`

### C00 — Cloud tracker validator and gate scaffold (done)
- Files: scripts/validate_cloud_build.py, scripts/cloud_check.sh,
  .github/workflows/ci.yml, docs/build/cloud-work.md, cloud-status.tsv.
- What changed: new validator for the C-track registry (ids, statuses,
  evidence, prerequisites, cycles) with a --self-test mode; cloud_check.sh
  skips cleanly until the rainbow-cloud target exists (C01) then will run
  the cloud build; both wired into the CI checks job.
- Decision / deviation: none.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace ok (exit 0);
  validate_build ok (46 packets); check_packet ok; validate_cloud_build ok
  (25 packets); self-test ok (6 mutations rejected); cloud_check skip ok;
  check_public ok.
- End-to-end: python3 scripts/validate_cloud_build.py --self-test and the
  plain run both pass; bash scripts/cloud_check.sh exits 0 with the skip
  message.
- New tests: validator self-test (duplicate id, missing card, unknown
  prerequisite, done without evidence, bad status, cycle).
- Follow-ups: none.

### C24 — Service name and domain research (doing)
- Files: docs/build/name-options.md.
- What changed: shortlist of 8 candidates with .com availability checked
  via RDAP on 2027-01-01; top picks Heronfeed and Kestrelfeed; registered
  names listed as considered-and-rejected.
- Decision: working name stays "Rainbow" in code/docs until the owner
  picks; C20 now depends on C24.
- Gate: docs-only; check_public ok.
- Blocked on: owner picks a name and approves the domain purchase before
  C20 deploy.

### C24 — Service name and domain research (done)
- Files: docs/build/name-options.md.
- What changed: shortlist researched with dated RDAP checks; owner chose
  **Meadow News, `meadow.news`** (2027-01-01), buying from GoDaddy.
  meadownews.com turned out to be registered (Namebright investor hold),
  so it is not a near-term option.
- Decision: UI brand strings, page titles and About copy will be renamed
  to Meadow News in a task before C20 deploy; code identifiers may stay
  `rainbow`.
- Gate: docs-only; check_public ok.
- Follow-ups: brand-rename task before C20; owner purchases the domain.
