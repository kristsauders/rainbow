# Model synthesis quality spot-check (2026-12-30)

Read-only sample of the live store (`~/rainbow/data/rainbow.sqlite3` at
20:45): 273 gists (252 model, 21 extractive) and 26 comparisons (22 model,
4 extractive). Checked the 20 newest model gists and 20 newest model
comparisons against stored text (`stories.body`, `article_texts.body`,
`story_revisions` snapshots) and citation offsets.

## Gists (20/20 pass)

- 20/20 model gists: every digit token and every quoted span appears in the
  stored display text for that story revision (the same text the guard uses).
- 20/20 have at least one citation with `checked=true` and a non-empty excerpt
  that appears at the stored revision.
- Labels are honest (`strata-qwen4` for model, `extractive` for code-selected).

Examples: story 1587 (Compton Unified literacy intervention) and story 1658
(No Surprises Act payouts) are traceable to their cited passages.

## Comparisons (20/20 citations valid; 2 quality issues)

- 20/20 model comparisons have >=2 citations; every excerpt matches the cited
  story's display text at the cited revision (allowing for source labels in
  the combined prompt and line-wrapped quotes in the guard).
- **Issue 1 - stale member evidence:** comparison for story 598 (pinned to its
  revision 1) cites story 505 revision 1 (`Yana Bzot ... KYIV...`), but story
  505 was later revised to revision 2 and its `article_texts` row was replaced
  by the new article fetch. `story_revisions` keeps the old `stories.body`
  snapshot but not the old fetched article text, so the comparison still
  renders a valid-at-the-time excerpt that can no longer be re-verified from
  the store. Recommendation: either snapshot cited excerpts with their
  revision body, or invalidate/re-run comparisons when a cluster member's
  revision changes. Needs decision entry before changing semantics.
- **Issue 2 - abbreviation sentence split:** comparison 812 contains the
  dangling line `...the ceasefire schedule (Jan.` because `split_sentences`
  splits on the period in `Jan. 24`, and the short remainder is dropped by
  `guard_summary_sentences`. Same risk for other month abbreviations/initials.
  Fix in a focused task with unit cases (do not weaken the grounding guard;
  keep splitting at real sentence ends only, or keep month abbreviations
  intact).

## Suggested follow-up

- Keep model gists as-is; quality/grounding held on this sample.
- Add the two comparison issues to the queue (evidence pinning decision,
  abbreviation-safe sentence splitting with tests).
