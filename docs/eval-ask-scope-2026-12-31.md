# Ask scope evaluation (2026-12-31)

Question: does `/api/ask` answering globally (it ignores the `story_id` the
story sheet sends) actually pick the wrong story often enough to justify a
story-scoped or story-biased ask? Recorded for the open owner decision
("ask story-scoping" in `docs/owner-decisions-2026-12-30.md`). Read-only:
run on a throwaway copy of the live corpus; nothing live was written.

## Method

- Corpus: a copy of the live stories table (2546 stories; 584 with body
  >= 800 chars). Deterministic stride sample of 80 stories across topics
  (world, ai-tech, community, education, culture, sports, math, music,
  health), so the eval is reproducible.
- Two question variants per story, both synthetic (no real user questions
  exist to sample):
  - A: the story's title as the question.
  - B: the title plus the first eight words of a mid-body paragraph (a
    question phrased partly from what a reader of the story would have
    read).
- Ran the extractive `rainbow ask` path (no model configured, the same
  path `/api/ask` takes without a provider) and compared the top
  citation's story id against the source story. Also recorded whether the
  source story appears anywhere in the citation list.
- No article text, URLs or excerpts are reproduced here; results are
  aggregate counts only.

## Results

| Variant | n | Top citation = source | Other story on top | Abstain | Source cited as related despite another story on top |
|---|---|---|---|---|---|
| A (title) | 80 | 75 (93%) | 4 | 1 | 3 of 4 |
| B (title + body fragment) | 80 | 79 (98%) | 1 | 0 | 1 of 1 |

The misses cluster in the community topic (3 of 4 in variant A), the topic
whose stories are commentary and link posts rather than wire copy.

## Reading

- For questions phrased from what the reader is looking at, the global ask
  is right 93-98% of the time. When it is not, the source story usually
  still appears in the citation list (3 of 4 misses), so the answer is
  rarely about a wholly unrelated story.
- A story-scoped ask would fix the remaining few percent but changes which
  story answers, which is a ranking change: it needs its own decision
  entry, and the evidence here does not show a problem big enough to pay
  for it.
- Caveat: synthetic title-derived questions are more distinctive than real
  reader questions ("what happened with the jets?" is vaguer and would
  drift more). The eval bounds the problem from the easy side; if the
  owner later sees real sheet questions answered from the wrong story,
  revisit with those questions.

## Recommendation

Keep the global ask as-is. Do not wire `story_id` into ask ranking without
new evidence from real usage. The unused `story_id` in the sheet payload
stays recorded as a cleanup candidate only if the owner decides sheet
questions should be scoped.