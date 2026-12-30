# Evaluation: /search FTS ranking (2026-12-30)

Method: `scripts/eval_search.py` against the live store. Same pinned
question set and expected-story clusters as `scripts/eval_ask.py`
(14 natural queries). Variants, all mirroring the `/search` handler
(terms via the production `keywords()` rule, LIMIT 20):

- A current: OR match, no ORDER BY (production today).
- B bm25: OR match, `ORDER BY bm25(stories_fts)`.
- C and-then-bm25: AND match + bm25 when non-empty, else OR + bm25.

## Why this was measured

A live search for "google ai code theft" returned the twenty oldest
stories matching any single word (scan order), e.g. "Four predictions
for cybersecurity in 2027". The Gemini breach stories — the actual
answers — never appeared at all. Two causes:

1. `search_fts` joins terms with OR and issues no ORDER BY, so SQLite
   returns index scan order. A story matching one common word ("ai")
   ranks the same as one matching every word, and LIMIT 20 keeps the
   first twenty found, not the best twenty.
2. With stopwords included ("with" matches nearly every story), the OR
   set is huge, so scan order decides everything. bm25's idf weighting
   suppresses stopwords automatically (verified: filtered vs unfiltered
   terms give the same top-3 under bm25).

## Results

- A current: top-1 0/14, top-3 0/14, top-5 0/14. Search never returns
  a legitimate answer in the top five for any pinned question.
- B bm25: top-1 14/14, top-3 14/14, top-5 14/14.
- C and-then-bm25: identical to B (14/14 everywhere).

The two initial top-1 "misses" under B were both legitimate answers
missing from the expected sets: story 1390 (same NBC event as 808, the
Meta slur apology) and story 339 (ScienceDaily on AI solving the
Riemann hypothesis; matches all three terms repeatedly). Expected sets
updated to include them; B then scores 14/14.

## Conclusion and wiring

Ship B: add `ORDER BY bm25(stories_fts)` to `search_fts`. It is the
minimal change (one clause, terms untouched), ties C on the question
set, and bm25 already handles stopword weighting. C's AND-first pass
adds a second query and complexity without measurable gain. The
embedding fallback (`search_ranked`) and the keyword fallback keep
their behaviour. Recorded as a decision entry before wiring, per the
standing rule.
