# Quality gates and packet closure (owner instruction, 2026-12-30)

The owner should not have to ask for major system issues to be found.
Agents find them proactively, prove the fix, and only then close a packet.

## Standing rules

- Work packets in the order of `docs/review-2026-12-30-ui-and-plan.md`.
  Do not skip a phase gate.
- TTS is deferred (owner decision, 2026-12-30): E03 stays open on
  evidence. Do not install `espeak-ng` or `piper` without asking.
- At the end of every packet, before marking it done:
  1. **Fresh self-review.** Re-read the packet's acceptance criteria in
     `docs/build/work.md` and the diff (`git diff` / `git diff --staged`).
     Check the change against `ORIGINAL-BRIEF.md` (North Star): reader
     time rewarded, major events first, no ads/tracking/time-spent
     optimisation. Look for issues the packet did not name: other
     callers of the touched code, error paths, empty/oversized input,
     and whether a test actually exercises the live path or only a
     helper. Record findings in `docs/build/handoff.md` under the
     packet heading, including anything found but not fixed.
  2. **Full check suite** (see below). All must pass after the last
     change. Evidence older than the last change does not count.
  3. **End-to-end check.** Run the affected path against a real
     fixture or the live starter pack in a temp home, and record the
     command and output in `docs/build/handoff.md`. A unit test alone
     is never enough for ingest, UI or model packets.
  4. Only then set the packet to `done` in `status.tsv`, with evidence
     text naming the tests, live runs and screenshots. Partial evidence
     keeps the packet `doing` and the row says what is missing.
- Create testing automation when a packet needs it (shell/Python
  scripts under `scripts/`, or Rust tests). Do not leave verification
  as a one-off manual step if the next session will need to repeat it.
- Never weaken the fetch guard, access rules, grounding checks or
  privacy limits to pass a test. Never push unless asked. Never touch
  `~/factory/private`. Never restart llama-swap or factory-agents.

## Check suite

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/validate_build.py
scripts/check_packet.sh [PACKET_ID]
```

`scripts/check_packet.sh` runs the suite above plus packet-specific
live checks. Add a case for each packet as it is built; a packet with
no case yet still runs the full suite, so its gate cannot silently
pass on nothing. UI packets additionally require screenshots of
Reading and Index in light and dark at desktop and mobile widths on
the frozen fixture day (see `docs/ui.md` §14) and a recorded contrast
table for every text/background pair.
