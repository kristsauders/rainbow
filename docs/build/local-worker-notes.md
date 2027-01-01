# Local reader worker notes

Progress log and claim table for the local download/easy-setup plan
([`local-plan.md`](local-plan.md), tracker
[`local-status.tsv`](local-status.tsv), nudge prompt
[`local-nudge-prompt.md`](local-nudge-prompt.md)).

## Rules for workers

- Claim the lowest-ID eligible `queued` task whose prerequisites are `done`
  (at most two at once). Write the claim in the table below before editing.
- Implement only the card's scope; add its tests. Never weaken the fetch
  guard, access rules, grounding checks or privacy limits. Never put secrets,
  personal details or live article text in the repo. Prompts/ranking need an
  eval + decision entry (G29 is enforced). Feature flags stay default off.
- Gate after the last edit: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `python3 scripts/validate_build.py`,
  `bash scripts/check_packet.sh`, `bash scripts/check_public.sh`, plus
  `scripts/local_check.sh` and the browser flow for UI tasks. Cross-platform
  changes must pass the OS CI matrix.
- Commit locally, never push, never restart shared local services, never
  touch private data. Mark `done` only with green gate + evidence in the
  block below; `blocked` with the exact question if stuck.

## Claim table

| Task | Claimed by / when | Note |
|---|---|---|
| (empty) | | |

## Progress log template

```markdown
### D<ID> — <title> (<state>)
- Files: ...
- What changed: 1-3 sentences.
- Decision / deviation: ... (or "none")
- Gate: fmt ok; clippy ok; cargo test --workspace (N pass); validate_build ok; check_packet ok; check_public ok; local_check ok.
- End-to-end / screenshots: <exact command + observed result>.
- New tests: <names>.
- Follow-ups noticed: ... (or "none")
```
