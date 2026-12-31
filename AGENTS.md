# For agents working on Rainbow

You may be a different model from the last one. Everything you need is in this repo.

## Start here

1. `docs/build/README.md`, `docs/build/status.tsv` and `docs/build/handoff.md`.
2. Read one work packet in `docs/build/work.md`, then just the spec sections it names.
3. For product tradeoffs, read `ORIGINAL-BRIEF.md` and `docs/philosophy.md`.
   Never edit the brief. Use `docs/decisions.md` to distinguish owner choices from defaults.

`docs/review-*.md` are history. Do not build from them.

## Where things stand

Design v0.5. Implementation progress lives in `docs/build/status.tsv`.
The design study ships as two switchable modes, both with dark mode. The first working
local release has no owner approval gate. Agents use the documented defaults.

## Rules

- **Do not claim owner approval.** Record reversible implementation decisions and
  evidence and proceed within the build profile.
- **Check both visual modes.** Provide screenshots and test evidence; personal taste
  feedback can come after the first release.
- **The name is not literal imagery.** No on-the-nose rainbow gimmicks; tasteful,
  designed color is welcome when it adds value and keeps the instant feel.
  See `docs/ui.md` §2.
- **Never weaken** the fetch guard, access rules, grounding checks or privacy limits to pass a test.
- **Never optimize for time spent.** See `docs/learning.md` §1.
- **Keep news rules inside the news domain**, so music, books and films can join later.
- **Never change** ranking, prompts or thresholds in code without an evaluation result and a decision entry.
- **Record prompt versions.** Every `prompt_for(task)` version string (e.g. `summary@2`) must appear in `docs/decisions.md` or `docs/synthesis.md`; the G29 test fails the build otherwise.
- **Check the outside world.** APIs close and models change. Test an assumption before designing on it,
  and write down the date.
- **Rewrite, do not append.** When a design changes, edit the text so it reads as one document. Patching
  is how v0.2 came to contradict itself.
- **Prefer removing.** The best change often makes the project smaller.
- The repo is public. No personal details, reading data, learned preferences, private hostnames, secrets
  or copyrighted articles. Check `git diff --staged` before each commit.

## Before you finish

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/validate_build.py
scripts/check_packet.sh <PACKET_ID>
```

Then say what you did, what you checked and what you did not.

## Packet closure (owner instruction, 2026-12-30)

Read `docs/build/quality-gates.md` before closing any packet. At the
end of every packet: do a fresh self-review of your own diff against
the packet's full acceptance criteria and the North Star, run the
suite above, and do an end-to-end check on a real fixture or live
starter pack in a temp home. Only then mark the packet `done` with
fresh evidence. Never mark a packet done on partial evidence, and
find major system issues proactively instead of waiting to be asked.
TTS (E03) is deferred until the owner decides on an install.
