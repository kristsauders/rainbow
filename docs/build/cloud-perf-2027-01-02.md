# Cloud performance and scale — 2027-01-02 (C20, live system)

Scope: the deployed Meadow News stack (Azure Front Door Standard edge +
B1s origin VM + `rainbow-cloud` 0.2.2). Modest, bounded tests only: a
few thousand requests, no DDoS-style load, no paid tooling. All numbers
are from this host (Hudson Valley) against `https://www.meadow.news` and
from the origin's loopback; the local workstation was under a load
average of ~2.5 (local model inference), so origin-side CPU numbers are
conservative.

## Live measurements (through the edge)

### Latency (single client, no sustained load)

New TLS connection per request (curl, gzip accepted):

| Path | status | TTFB p50 | TTFB p95 | bytes |
|---|---|---|---|---|
| `/healthz` (origin, never cached) | 200 | 72 ms | 251 ms | 29 |
| `/feed` (edge cache) | 200 | 55 ms | 69 ms | 4,215 |
| `/feed?page=2` | 200 | 56 ms | 72 ms | 3,878 |
| `/about` | 200 | 55 ms | 74 ms | 2,681 |
| `/search?q=climate` (origin) | 200 | 81 ms | 94 ms | 1,527 |

Keep-alive HTTP/2 over one connection (closer to a real browser; 20
requests each, gzip):

| Path | TTFB p50 | TTFB p95 |
|---|---|---|
| `/feed` (edge hit) | 12.1 ms | 18.9 ms |
| `/healthz` (origin) | 24.7 ms | 37.6 ms |
| `/about` | 28.1 ms | 39.9 ms |
| `/search` (origin) | 32.1 ms | 117.8 ms |

The new-connection numbers are dominated by the TLS handshake to the
edge; steady-state page latency is ~12-40 ms.

### Sustained mixed load and burst (keep-alive client, mixed path weights)

| Phase | Threads | Duration | Requests | rps | 200 | 429 | p50 | p95 | p99 | max |
|---|---|---|---|---|---|---|---|---|---|---|
| Sustained | 8 | 15 s | 8,170 | 544 | 6,749 | 1,421 | 11.4 ms | 28.1 ms | 37.7 ms | 540 ms |
| Burst | 24 | 6 s | 11,390 | 1,892 | 9,079 | 2,311 | 8.4 ms | 24.5 ms | 31.0 ms | 529 ms |

Edge cache behaviour in the same run: 6,505 `TCP_HIT` (79.6%) in the
sustained phase and 9,049 (79.4%) in the burst; `CONFIG_NOCACHE` only for
the never-cached paths (`/healthz`, `/search`); a handful of
`TCP_REMOTE_HIT` and `TCP_MISS`. So the edge served ~80% of the traffic
without the origin seeing it.

The 429s are the origin's own read-only guard working as designed: the
`/search` bucket is 30/min per client and the catch-all bucket 600/min
per client, both keyed on `X-Azure-SocketIP` after the 0.2.2 fix. In the
sustained phase the origin-bound requests (cache misses + `/search` +
`/healthz`, ~1,660 of 8,170) were shaped by those buckets; cached pages
never reach the origin limiter. A single client can therefore pull
cached pages at edge speed (~1.9k rps in the burst) while uncached work
is rate-limited per client at the origin.

## Origin measurements (loopback on the VM, live DB: 1,149 stories, 5.3 MB)

| Path | median |
|---|---|
| `/healthz` | 0.75 ms |
| `/feed` | 2.7 ms |
| `/story/{id}` | 1.7 ms |
| `/about` | 2.0 ms |
| `/topics` | 3.6 ms |
| `/search?q=climate` | 7.8 ms (query alone ~3.3 ms) |
| `/search?q=zzzznotfound` | 7.8 ms (same: full scan) |

Process: RSS ~18 MB, CPU ~1.8% idle; DB 5.3 MB / 1,149 stories
(~4.6 KB per story).

C21 harness (local quiet-machine reference, 2027-01-01, 12-story corpus):
cold start 4.5 ms, idle RSS 6.4 MB, feed origin render p50 6.4 / p95
7.8 ms (60 fingerprint-rotating inserts), sealed-cache hit ~1 ms, load
test 3,000 requests at 2,400 rps, 0 errors, p50 13.3 / p95 19.6 ms,
peak RSS 16.2 MB; HTML 8.8 KB (feed) / 2.5 KB (story); CSS 25.5 KB
(7.5 KB gzip), JS 46.2 KB (13.5 KB gzip). Re-run on 2027-01-02 under
load average 2.5: feed render p95 57.8 ms and first paint 312 ms - both
contention artifacts (the local model inference was using the machine);
the quiet reference numbers stand.

## Growth and capacity

- Ingest rate: ~400 stories published in the last 24 h (397), 681 in 72 h,
  821 in 7 days. With the 30-day retention the steady-state corpus is
  ~12,000 stories → DB ~55-60 MB (linear from 4.6 KB/story) and ~4-6
  ingests/hour of work for the 10-minute scheduler tick.
- Cost: 1,100 model gists/day at ~$0.0002 each is the daily cap ceiling
  ($0.10/day, ~$3/month); observed spend after the first hours ~$0.03.
  Storage/egress marginal: AFD egress $0.083/GB, requests $0.009/10k.
  The 11,390-request burst cost ~$0.01 in edge requests.
- Origin throughput: ~1-8 ms per request → a single vCPU handles
  hundreds of cache-miss renders per second; the edge cache (80% hit
  rate in the mixed test) carries the rest. Front Door Standard provides
  the edge-scale capacity and platform DDoS protection.
- Logs/metrics: journald capped at 100M/14 days; ops rollups are ~14 days
  in SQLite; asset logging sampled 1-in-N.

## Bottlenecks and opportunities

1. **`/search` is O(all stories) per request** — 3.3 ms query at 1.1k
   stories, linear growth (~35 ms at 12k), with a correlated gist
   subquery per row. It is the slowest origin path (7.8 ms total).
   Opportunity: an FTS5 index over title + gist + source for the cloud
   build (the local search already has FTS), or at least a joined query
   with early exit. Not blocking at current scale (one uncached request
   per client per second at most, 30/min bucket).
2. **One SQLite connection open per request** (`open_db()` runs the three
   pragmas every time; migration is guarded once per process). Cached
   pages bypass it; uncached paths pay it. Opportunity: a small
   thread-local connection cache — a cheap win for `/search`, story
   misses and `/topics`.
3. **`config_entries()` takes a mutex on every call** (several times per
   request). The cache prevents file I/O, but an `Arc`/atomic snapshot
   would remove the lock from the hot path.
4. **JS bundle 46.2 KB raw (13.5 KB gzip) is over the 40 KiB note** (CSS
   fits under 25 KiB). C23 owns the final page-weight budgets; trimming
   the shared bundle (local and cloud share one IIFE) is the lever.
5. **Feed fingerprint runs 5 subqueries per feed render-miss**; it only
   runs on a cache miss/window roll, so negligible, but could be one
   prepared query.
6. **Per-client buckets are in-memory per process** — a restart resets
   them (acceptable: origin only, behind the edge) and a distributed
   client with many IPs is only bounded by the edge cache and the origin's
   raw capacity. That is the plan's design (C09), not a defect.
7. **Model gist backlog**: ~1,050 stories await a gist at the daily cap
   of 500; the 500/day cap clears it in ~2 days without extra spend.
   Ingest backfill from 51 feeds is the initial spike; steady-state is
   far below the cap.
8. No compression at the origin (by design: the edge compresses; the
   origin serves raw). Verified gzip on the wire through the edge.
