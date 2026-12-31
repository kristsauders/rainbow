# Whole-system review, 2026-12-31 (R1)

Method: traced one story end to end against the live home (read-only), ran
`rainbow health`/`doctor`/`scripts/perf_check.sh`, and queried the live DB
read-only. Findings are ranked; each has evidence and a follow-up task.

## Pipeline

```
sources (63) --conditional fetch--> parse_feed --strip/cleanup--> insert_story
     |                                                              |
     |                                              revision + snapshot (story_revisions)
     v                                                              |
scheduler (10 min) --> jobs (summary/comparison/cluster/article) <--+
     |                      | model (strata-qwen4, budgeted) or extractive fallback
     v                      v
feed_visit (frozen) --> feed page / story page / sheet / API
     |
     v
retention prune (30d, cascade) -- backup/drill (daily, verified)
```

## Stage verdicts

| Stage | Verdict | Evidence |
|---|---|---|
| Source fetch | pass | health 63/63 healthy sources, etags recorded, 0 errors |
| Parse/cleanup | **fail** | volatile boilerplate and junk stored raw (finding 1) |
| Store/revision | **fail** | revision storms, no regression guard (finding 1) |
| Clustering | pass | 170 cached judgments, S05 tests green |
| Job enqueue/worker | pass w/ note | 27 model-backed failures/24h, fast-fail eviction pattern (finding 3); 0 stuck leases |
| Gist/comparison/figures | pass | 665 summaries, 44 comparisons; thin-source abstention and budget fallback live-confirmed |
| Feed/visit/seen/read | pass | visit intact, 109 seen / 16 read, S06 freeze semantics green |
| Story page/sheet/API | pass w/ note | F12-F16 green, but 131 stories render body "Comments" (finding 1) |
| Saved/search/topics/settings | pass | U02 green; 0 saved, search FTS-first |
| Retention/prune/backup | pass | backup 0d ago, drill verified, S01/L04 green |
| Performance | **fail** | /feed median 21 ms vs 10 ms budget (finding 2) |
| Docs/registry | pass | validate_build ok, 46 packets |

## Findings

### 1. Ingest churn: volatile text stored raw, URL-keyed revisions storm (weakest link)

Live evidence (read-only):

- Story 1741 (nsa.gov URL, source Hacker News): 25 revisions. The HN feed
  carried two submissions of the same URL with different titles
  ("USG Follow-Up Joint Statement..." vs "The NSA just dropped more info
  ..."); each re-ingest flips title and body. Body alternates between the
  article text (459 chars) and "Comments" (8 chars), two writes one second
  apart at 19:54:17/19:54:18. The 459-char variant's exact origin is not
  confirmed (the feed description is always the "Comments" link); the
  flip-flop pattern itself is in the data.
- 131 stories currently carry body "Comments": the HN RSS description is
  `<a href=...>Comments</a>`, strip_tags leaves "Comments", and it is
  stored and rendered as the article.
- Lemmy.world stores the raw feed boilerplate "submitted by <user> to <c>
  N points | M comments ..." whose vote counts change on every fetch: 45
  Lemmy stories with revision > 5, latest revision 6 minutes before this
  review. `readable_body` strips the boilerplate at render time only; the
  stored body keeps the volatile text, so every fetch revises.
- 42 stories with thin bodies have revision > 3; 107 revisions sit on
  stories with > 10 revisions. Each revision bumps `corrected`, invalidates
  the current-revision gist (re-queueing model budget) and snapshots rows.

Follow-up: **F17 ingest hygiene** (improvements.md): strip the
"submitted by ... points | comments" lead-in at ingest (display already
strips it, so rendering is unchanged), treat a bare "Comments" description
as empty, and add a regression guard so a far-thinner body does not silently
overwrite a substantive one.

### 2. Performance regression: G13 accept loop added up to 25 ms per idle request

`scripts/perf_check.sh` (512-story temp home, release binary): /feed median
21 ms, story/api ~21 ms, all breaching the 10 ms budget in docs/ui.md §9.
T37 measured 1.2 ms on 2026-12-30 09:33; G13 (graceful shutdown, commit
5946790, same day 22:02) made the listener non-blocking and sleeps 25 ms
between polls while idle. A connection arriving during a sleep window waits
for it, so the "request latency is unchanged" comment is wrong: idle-period
requests now pay 0-25 ms (median ~12.5 ms). The live service (restarted
22:46 that day) runs the same loop.

Follow-up: **F18 accept-loop latency** (improvements.md): keep G13's
shutdown semantics but cut the idle poll to ~1 ms (idle cost is ~1000
EAGAIN syscalls/s, negligible), then re-run perf_check and record numbers.

### 3. Model-backed job failures: eviction pattern, diagnosis now recorded

27 failures in 24h at review time (cluster 20, comparison 4, summary 3),
all exhausting 3 attempts. The recent ones fail fast (~4 s per attempt),
which points at model eviction returning an immediate error rather than the
120 s curl max-time being too short. `jobs.last_error` now records a reason
per failure and `rainbow health` prints it (commit 309c398); the live
service has not been restarted, so live rows still show "none". Cause
confirmation waits on the next failure after deploy.

### 4. Summary budget exhausted daily

Health reports "summary daily budget exhausted (500/500); using extractive
fallback". That is the designed ceiling and the fallback works, but churn
(finding 1) invalidates current-revision gists and re-queues them, burning
budget on stories that should be stable. Fixing finding 1 should reduce
wasted claims; no budget change proposed (thresholds need an eval entry).

## Top five risks

1. Revision churn corrupts the audit trail, flags stable stories as
   corrected, and wastes model budget (finding 1).
2. The 10 ms server-feed promise is broken by G13's poll loop (finding 2).
3. Model-backed synthesis fails silently under eviction; the reason is now
   recorded but unconfirmed live (finding 3).
4. 131 stories render "Comments" as their article, misleading readers
   (finding 1).
5. Daily summary-budget exhaustion keeps most fresh gists extractive while
   churn re-queues invalidate them (findings 1, 4).

## What is clean

Fetch guards, conditional GET, source health notes, clustering cache,
grounding guards, visit freeze/read memory, retention cascade, backup
verification, CSP/host gate, and the build registry all checked out. No
guard was weakened by this review; no ranking/prompt/threshold changed.