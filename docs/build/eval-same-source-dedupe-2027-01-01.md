# Eval: same-source duplicate articles (2027-01-01)

Owner report: the same story appeared twice at the top of the local feed,
once as the lead card and once at normal size (screenshot: two EdSource
rows, identical headline, both "corrected · 18h ago"). Root cause: the
outlet republished the corrected article under a new slug
(`.../newsom-joins-federal-scholarship-program/773008` vs
`.../newsom-opts-california-into-federal-scholarship-tax-credit-program/773008`,
stories 3649 and 4378, same published timestamp). The dedupe rules did
not merge them:

- canonical-URL merge: the slugs differ, so the canonical keys differ.
- token rule (T08): explicitly refuses same-source pairs.
- model clustering (S05): only judges cross-source pairs.

## Question

Would merging same-source pairs that pass the existing token rule be
safe, or does the same-source exclusion protect real cases?

## Method

Read-only scan of the live store (`data/rainbow.sqlite3`, mode=ro) on
2027-01-01, ~4.6k stories. Title tokens and the canonical key were
replicated exactly from `rainbow-core` (`title_tokens`,
`canonical_compare_key`). Pairs were grouped by source and scored with
the T08 rule (>= 3 shared tokens, Jaccard >= 0.6).

## Results

1. **Removing the same-source exclusion entirely is wrong.** 188
   same-source pairs pass the T08 rule, but the set includes series
   parts ("Counting Down to 2027: Two" vs "...: Three", J = 0.6) and
   recurring columns ("Morning news brief" x2 on different days). Those
   are genuinely different articles; merging them would hide real stories.
2. **The strict signal is identical title tokens AND an identical
   published timestamp** (one article, published twice: re-slug,
   correction twin, or double post). That rule catches **26 pairs** in the
   live store, and every sampled pair is a true duplicate:
   - the owner's EdSource reslug pair (3649/4378, article id 773008 in
     both URLs),
   - a second EdSource reslug pair still visible in the owner's feed
     (1576/1726, article id 772946 in both URLs),
   - Lemmy double-posts (adjacent post ids, same title, same timestamp),
   - a republished obituary on two URL paths.
   The timestamp is what keeps the daily columns and series parts out:
   they repeat titles on different days or differ in tokens.
3. **Deferred, not ignored:** 74 same-source pairs share an identical
   token set but were published up to hours apart (wire updates and
   retitles of developing stories, e.g. the Iran coverage). Merging on
   identical tokens alone would swallow those unverified; they stay
   separate. If they become a visible problem, the model-clustering
   seam is the designed next step (it currently skips same-source
   pairs entirely).

## Decision (owner direction 2027-01-01: "fix that overall")

`same_event_keys` merges same-source pairs only when both titles have
>= 3 tokens, the token sets are identical, and the published timestamps
are identical. Cross-source behaviour (the T08 Jaccard rule) is
unchanged. Implemented in `crates/rainbow-cli/src/lib.rs` with tests in
`crates/rainbow-cli/src/tests/jobs.rs`
(`t08_same_source_reslug_merges_but_columns_and_series_stay`). Formal
ADR entry to be appended to `docs/decisions.md` (see worker notes).

No ranking weights, prompts or model thresholds were changed; this is a
dedupe identity rule, evaluated above on live data.