# For agents working on Rainbow

You may be a different model from the last one. Everything you need is in this repo.

## Start here

1. `ORIGINAL-BRIEF.md`: the north star. Never edit it.
2. `docs/philosophy.md`: values. They outrank features.
3. `docs/design.md`: product, scope, roadmap.
4. `docs/ui.md`, `docs/learning.md` or `docs/architecture.md`, whichever your task touches.
5. `docs/decisions.md`: check status. `proposed` means the owner has not agreed yet.

`docs/review-*.md` are history. Do not build from them.

## Where things stand

Design v0.4. The owner has answered the main product questions; the rest are still `proposed`. The crates
are empty placeholders. Next is a task breakdown, then foundations (milestone 0 in `docs/design.md` §8).
The design study is agreed but **not yet**: wait for the owner to ask. No interface code before it. Update this section when that changes.

## Rules

- **Do not mark a decision accepted.** Only the owner does. Write `proposed` and ask.
- **Do not approve your own visual work.** Provide screenshots and let him decide.
- **No rainbow imagery or color themes.** See `docs/ui.md` §2.
- **Never weaken** the fetch guard, access rules, grounding checks or privacy limits to pass a test.
- **Never optimize for time spent.** See `docs/learning.md` §1.
- **Keep news rules inside the news domain**, so music, books and films can join later.
- **Never change** ranking, prompts or thresholds in code without an evaluation result and a decision entry.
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
```

Then say what you did, what you checked and what you did not.
