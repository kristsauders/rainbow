# Budget accounting evaluation: per-attempt vs per-payload-day (T68)

Date: 2026-12-31. Method: read-only queries against the live store
(`data/rainbow.sqlite3`, read-only URI), plus a read of the claim code
(`claim_budget` in `crates/rainbow-cli/src/main.rs`, charged once per model
request from `resolve_strategy`, so every attempt of a job charges again).

## What the card assumed

T68 says "today's 500 summary/cluster claims were retries after llama-swap
429s". The live store does not support that premise.

## Measured (2026-12-31, UTC day)

`budget_claims` for today: cluster 590, summary 533, comparison 106 (1229
claims total).

`jobs` created today:

| kind | jobs | attempts | extra attempts (retries) |
|---|---|---|---|
| summary | 1048 | 1069 | 21 |
| cluster | 591 | 593 | 2 |
| comparison | 117 | 145 | 28 |
| article | 150 | 150 | 0 |
| ingest | 1 | 1 | 0 |

So the retry share of summary+cluster claims is 23 of ~1123 (2%); even
including comparison it is 51 of 1229 (4%). Not ~45%.

Error causes: `last_error LIKE '%429%'` matches **zero** rows in the whole
table history, and likewise `%too many%`, `%swap%`, `%refused%`,
`%timed out%`, `%timeout%`. Today's retry causes, from `last_error`: 16
retried jobs ended with an empty `last_error` (lease loss or a process
restart between attempts; a 429 retry that later succeeded would also hide
here, but it is bounded by the attempt cap), 7 comparison and 3 summary
failures are content errors ("story gone or no comparable cluster / no
grounded passages"), 1 "commit lost the lease", 1 "process shut down with
attempts exhausted".

Note the summary claim count (533) is below the summary job count (1048):
`resolve_strategy` only charges when the effective strategy is `model`;
jobs that ran extractive (budget exhausted or non-model strategy) charge
nothing. That is correct for spend bounding.

## The two accountings

- **Per-attempt (current).** Every model request charges one unit. Runaway
  retry loops are bounded by the daily limit itself: a job that keeps
  failing burns the day's budget and everything after it falls back to
  extractive with an honest reason. Simple, no migration, no new key.
- **Per-(task, payload, day) (T73).** Charge once per distinct job payload
  per day; same-day retries are free. Retries then cost the reader nothing
  but also cost the budget nothing, so the budget stops bounding retry
  spend; the only retry bound left is the job runner's attempt cap. It also
  needs a payload hash key, a migration of `budget_claims`, and a decision
  on what counts as the same payload across days.

## Comparison and recommendation

The measured double-charge from retries is 2-4% of today's claims, and the
429 premise that motivated dedupe does not appear in the store at all. The
per-payload-day scheme would save a few claims a day and would weaken the
one property that makes the daily limit trustworthy (it bounds real model
spend, including loops).

Recommendation: **keep per-attempt accounting; do not adopt T73's dedupe**
unless the owner sees 429-driven retry storms in llama-swap's own logs that
the store does not record. If that evidence appears, the per-payload-day
key can be added later without touching the claim call sites.

No semantics were changed for this evaluation; the decision is the owner's
and belongs in `docs/decisions.md` when recorded.