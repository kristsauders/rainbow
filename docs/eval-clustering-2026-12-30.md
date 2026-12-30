# Evaluation: model-assisted event clustering (2026-12-30)

Method: `scripts/eval_clustering.py` against the live store (30-day window,
928 stories). Candidate pairs come from a token-overlap pre-filter that
mirrors `same_event()` (title tokens, different sources). Two buckets:

- baseline-true: pairs the current rule already merges (8 pairs). Tests
  whether the model would keep the merges we ship today.
- near-miss: pairs just below the rule (shared == 2, or ratio in
  [0.4, 0.6)), ranked by overlap; the 40 closest were judged. Tests
  duplicates the rule misses.

Model: strata-qwen4 via the configured local provider, temperature 0,
JSON-only answers.

## Results

- baseline-true: 8/8 judged same. The model does not break the merges we
  ship today (no precision loss on the current rule's output).
- near-miss: 26/40 judged same (duplicates the token rule misses, e.g.
  "Meta's AI chief apologizes…" vs "Meta AI boss apologises…" where
  spelling and possessives break the token floor); 14/40 judged different.
  Spot-check of the rejections: mostly correct (same topic cluster,
  different events — "AI changed security" vs "Mathematics changed
  forever"; two Cuba op-ed angles; a year-in-review listicle pair). A
  minority are arguable (a kindergarten-strike pair the model split but a
  human might merge); that argues for a conservative wiring, not none.

## Conclusion and proposed wiring (not implemented)

The model recovers recall the token rule misses while preserving its
precision. If wired, keep `same_event()` as the fast floor and add a model
pass only for pairs with loose overlap (shared >= 2, different sources),
bounded by the daily budget and a per-tick candidate cap; merge only when
the model says same AND the loose floor holds, so a hallucinated "same"
cannot dedupe unrelated news. Any such change is a dedup-behaviour change:
it needs this evaluation plus a decision entry before it ships, per the
standing rule. Recorded as an open candidate in improvements.md.