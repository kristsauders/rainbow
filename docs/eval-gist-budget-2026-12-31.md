# Eval: story-gist budget vs. real demand (2026-12-31)

Read-only analysis of the live store (no changes, no restarts). Feeds
owner-decision item 6 (`docs/owner-decisions-2026-12-30.md`): is the
500/day summary budget the right cap, and is an extractive-to-model
upgrade path needed?

## What was measured

- `budget_claims` history, 7-day story intake, gist coverage by
  significance band (current revision, body >= 160 chars = the
  gist-eligible corpus the enqueue paths actually consider), today's
  extractive casualties by band, and the job history of every story
  without a gist.

## Findings

### 1. The cap only binds on expansion days; steady state is far below it

| day | stories ingested |
| --- | --- |
| 12-24 .. 12-27 | 36-49/day |
| 12-28 | 144 |
| 12-29 | 330 |
| 12-30 | 1010 (roster expansion + backlog) |
| 12-31 (partial) | 158 so far |

`budget_claims` has only two days of history: 20817 (summary used 10,
the soft-start cap) and 20818 (summary used 500/500, the first full
day). Today's exhaustion was driven by the 12-30 expansion backlog
(715 summary jobs for 661 distinct stories), not by steady demand.
Gist-eligible intake in steady state is roughly 60-150/day, well under
500.

### 2. Significance-ordered enqueue already protects the big stories

Today's 195 extractive gists broke down as: 1 high (71+), 9 mid
(41-70), 185 low (1-40). The enqueue paths run major-first
(`enqueue_head_summaries` follows the sealed page order;
`enqueue_visible_summaries` scans significance DESC), so the budget
spent before exhaustion went to the significant stories. The one high
story that landed extractive (id 2236, sig 85) ran in 1 second with no
model call: the budget was already exhausted by 05:11 UTC when its job
ran.

### 3. Coverage of the eligible corpus is near-complete

7-day, current revision, body >= 160 chars:

| band | eligible | model gist | extractive | missing |
| --- | --- | --- | --- | --- |
| high (71+) | 5 | 2 | 3 | 0 |
| mid (41-70) | 58 | 44 | 14 | 0 |
| low (1-40) | 366 | 235 | 129 | 2 |
| zero | 623 | 0 | 0 | 0 (by design: not enqueued) |

The 2 "missing" low stories (ids 32, 1553) each exhausted 3 summary
attempts on the model-eviction fast-fail pattern (risk 3; the live
binary predates the retry backoff) and re-queue the next day via
`job_active_or_failed_today`. Not an enqueue gap.

Zero-significance stories never get gists by design (the visible scan
filters `significance > 0`; filler-drop hides them from the feed).

### 4. The extractive fallback costs little at current volumes

An extractive gist is the validated top sentences of the stored text,
not an invention. With ~60-150 eligible stories/day against a 500 cap,
extraction only appears on backlog days, and there it lands mostly on
low-significance stories. An upgrade path (owner option B) would spend
the same capped budget regenerating gists that are already grounded;
the marginal quality gain at current volumes is small.

## Implications for the decision (owner decides; this is input only)

- **Option A (status quo, keep 500):** empirically sufficient. Steady
  demand is ~1/4 of the cap; the cap only binds after a large roster
  expansion or backlog day, and significance ordering means the bound
  falls on low-significance stories.
- **Option B (upgrade path):** only earns its complexity if backlog
  days become routine. If built, order upgrades significance-first so
  the pattern above holds, and evaluate whether it starves fresh
  stories.
- **Option C (raise cap + upgrade):** unnecessary until intake
  sustainably exceeds ~500/day; `rainbow health` now shows
  `model budgets today: task=used/limit` so a rising trend is visible
  before gists start falling back.

Recommendation on this evidence: A. Revisit if a future expansion
pushes eligible intake past ~400/day sustained.

## Method

All numbers from `~/rainbow/data/rainbow.sqlite3` opened read-only
(`mode=ro`), 2026-12-31. Story ids/titles are public feed content; no
personal data. No config, service or database change was made.