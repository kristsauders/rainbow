# Contributing to Rainbow

Rainbow is a personal project built to be iterated on by the owner and by
local agents. The rules are short and strict, because they are the whole
point:

1. **Read the north star first.** `ORIGINAL-BRIEF.md` is the permanent
   brief, and `docs/philosophy.md` holds the values. Design lives in
   `docs/design.md`; decisions in `docs/decisions.md`. Agents start with
   `AGENTS.md`. If a change contradicts the brief, stop and
   discuss it there instead.
2. **No shortcuts in plumbing.** Every subsystem and abstraction exists
   from v1, even when its first implementation is minimal. Never stub a
   seam with a fake that later needs rewiring.
3. **Nothing hardcoded.** Sources, models, endpoints, prompts, schedules,
   thresholds, and topics are config or provider traits. Defaults are
   just defaults.
4. **Performance is budgeted.** Check `docs/ui.md` §9. A change that
   regresses a budget needs a measurement and a decision, not a hope.
5. **Tests at every layer.** Unit, fixture-based integration (offline by
   default), and end-to-end. `cargo fmt --all`, `cargo clippy --workspace
   --all-targets -- -D warnings`, and `cargo test --workspace` must pass
   before committing.
6. **Respectful by default.** Fetchers honor robots.txt, rate limits, and
   `Retry-After`; browser harvesting never bypasses paywalls, CAPTCHAs,
   or access controls. No third-party trackers, no telemetry, no ads.
7. **Small, focused commits.** One concern per commit, clear message.
8. **Agent constitution.** Never silently change ranking weights, add a
   tracker or telemetry, fetch paywalled content, or weaken an SSRF or
   prompt-injection guard. Record changes to ranking or other standing product
   decisions in `docs/decisions.md` with their evidence.
9. **Taste is a requirement.** Check both layouts in light and dark and record
   screenshots (`docs/ui.md` §14). Ask what can be removed before asking what to add.

## Local development

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
