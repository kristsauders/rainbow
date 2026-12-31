# Clustering audit with the 500/day model budget (2026-12-30)

Read-only audit of a live snapshot (`~/rainbow/data/rainbow.sqlite3`),
no threshold, prompt or ranking changes made. Reproduce by reading
`stories`, `cluster_judgments`, `jobs` (kind=cluster), `story_summaries`,
`story_comparisons` and `feed_visit` read-only.

## Cache and merge state

- `cluster_judgments`: 40 cached verdicts, 20 SAME / 20 DIFFERENT.
- All 20 SAME keys reference two URLs still present in `stories`.
- Cluster jobs: 40 done, 20 failed; the failed 20 were created 13:41-14:20
  before the enqueue budget guard (old 10/day budget), per the A3 triage.
- Merge path: `model_same_set` reads cached SAME keys only; `dedupe_versions`
  and `related_versions` merge on token rule OR cached SAME. The model is
  called only from `run_one_job` (cluster job), never from render/read paths.
- Live check on representative multi-source stories at 20:40:
  - 598 (France24), 405 (Politico), 505 (PBS), 259 (Guardian), 1842 (PBS),
    1598 (BBC): gist + "How coverage differs" both render above the prose
    (timeline sits between comparison and prose where present).
  - 714 (CBS) has a current comparison but no gist yet; 608 (France24) has
    neither yet. Both have significance 15 and bodies >=160 chars; the
    scheduler is still working through the visible backlog (273 current
    gists / 298 summary jobs done at the snapshot) - not a bug.

## Loose-floor candidate recall

Among the top 250 ranked stories in the last 30 days (the scan window
`cluster_candidates` uses), there are 245 loose-floor pairs (different
sources, each title >=3 meaningful tokens, shared >=2, not token-rule same):
37 judged, **208 unjudged**. A sample of the 20 highest-overlap unjudged
pairs was labelled manually; all 20 are the same event cluster:

| # | Sources | Headlines (short) | Label |
| - | --- | --- | --- |
| 1 | Politico / NYT | 2028 Democrats seize on Cuba strikes / After U.S. strikes Cuba, Trump warns | SAME (Cuba strikes reaction) |
| 2 | Politico / France24 | 2028 Democrats seize on Cuba strikes / Trump defends Cuba strikes | SAME |
| 3 | France24 / BBC | Russia-Ukraine swap 350 POWs / Ukrainians hope for respite ahead of ceasefire | SAME |
| 4 | PBS / BBC | Russia-Ukraine swap more prisoners / deadly strikes ahead of ceasefire | SAME |
| 5 | PBS / France24 | swap more prisoners / largest POW swap enters final stage | SAME |
| 6 | PBS / Al Jazeera | News Wrap: swap prisoners / Russia strikes Kyiv ahead of ceasefire | SAME |
| 7 | PBS / France24 | swap prisoners ahead of ceasefire / largest POW swap enters final stage | SAME |
| 8 | CBS / Lemmy | Where the war stands / Ukraine hit by huge missile and drone attack | SAME |
| 9 | CBS / NBC | Where the war stands / massive prisoner swap begins | SAME |
| 10 | CBS / France24 | Where the war stands / largest POW swap enters final stage | SAME |
| 11 | NYT / France24 | After U.S. strikes Cuba / Trump defends Cuba strikes | SAME |
| 12 | BBC / Al Jazeera | Ukrainians hope for respite / Russia strikes Kyiv | SAME |
| 13 | BBC / CBS | Ukrainians hope for respite / massive prisoner swap | SAME |
| 14 | Al Jazeera / PBS | Russia strikes Kyiv / News Wrap intensifies attacks | SAME |
| 15 | Al Jazeera / France24 | Russia strikes Kyiv / widespread power cuts ahead of truce | SAME |
| 16 | BBC / NBC | deadly strikes ahead of ceasefire / massive prisoner swap begins | SAME |
| 17 | BBC / France24 | deadly strikes ahead of ceasefire / widespread power cuts | SAME |
| 18 | CBS / France24 | massive prisoner swap / largest POW swap enters final stage | SAME |
| 19 | NBC / France24 | massive prisoner swap / largest POW swap enters final stage | SAME |
| 20 | NBC / France24 | massive prisoner swap / widespread power cuts ahead of truce | SAME |

## Findings

1. **Precision of the model pass is good; recall is the bottleneck.**
   The 20 sampled loose-floor pairs are all same-event pairs the token rule
   misses because headlines use different wording (POW swap vs prisoner
   swap, strikes vs attacks, etc.). With 40 judgments produced so far, a
   large same-event backlog remains (208 pairs in the top 250 alone).
2. **The scheduler cluster cap (10/tick) is low relative to the 500/day
   budget.** At one tick per 600s, 10/tick can spend at most ~10 calls per
   tick (1440/day ceiling, but practically the backlog needs ~21 ticks to
   clear the current 208 pairs, and new stories add more). The budget-aware
   enqueue core already stops at remaining budget, so raising the per-tick
   cap would let the 500/day budget actually be used.
3. **Changing the cluster cap or merge policy affects feed grouping**, so it
   needs an evaluation result and a `docs/decisions.md` entry before wiring
   (per AGENTS.md). Recommendation for the next evaluation: measure
   precision/recall of model verdicts at a 50/tick cap (or cap = remaining
   budget) on a held-out snapshot, check whether large same-event cliques
   collapse too aggressively (one feed story + 5-10 related sources is
   desirable, but check that "same event" is not over-merged across
   related-but-distinct stories), and keep the token floor unchanged.
4. **No safe plumbing bug found.** The cached verdicts are read-only on the
   read path, failures are bounded by the budget guard, and the display
   order matches the intended gist/comparison near the top. Keep the
   remaining unjudged pairs for the budget; do not hand-merge.

## Suggested follow-up (not implemented here)

- Write an evaluation comparing 500/day budget with scheduler cluster cap
  10 vs 50 per tick (using recorded verdicts or a live sample), then add a
  decision entry and change the cap only if precision holds.
- Re-run this audit after one full UTC day at 500/day to see the judged
  count and backlog shrink.
