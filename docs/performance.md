# Performance goals, footprint and measured state

Rainbow is a reading tool, not a platform: one binary, one SQLite file, one
reader's worth of feeds. The goals below are product promises, and this file
records what the live instance actually measures against them (single-user
home instance, 2027-01-01). Numbers move; the method to re-measure does not.

## Goals

1. **Instant feel.** The feed paints before the reader thinks about it.
   First paint under ~100 ms on a phone-class device; no spinner, no
   skeleton, no loading state for the head page. Pages ahead are prepared
   before they are reached.
2. **The read path never waits on a model.** Everything on screen is served
   from the store or from plain code. Model work happens in background jobs
   with daily budgets; when a budget exhausts, extractive code takes over
   silently and honestly.
3. **Bounded footprint.** One small binary, no runtime dependencies beyond
   libc, one SQLite file and an optional media folder. Retention prunes
   stories; asset storage is capped; memory stays in the tens of megabytes.
4. **Calm under load.** A 10-minute fetch tick, a job worker and a scheduler
   share one process and must not spike the read path or the GPU without
   bound. Model calls are budgeted per task per day.
5. **No time-spent optimization.** Fast because it is small, not because it
   is tuned to keep him scrolling. (North star, `ORIGINAL-BRIEF.md`.)

## Footprint

| Item | Measured | Notes |
|---|---|---|
| Binary | 4.2 MB | one Rust binary, no runtime deps |
| CSS bundle | 23 KB | single file, content-hash versioned |
| JS bundle | 40 KB | single IIFE bundle, no framework |
| Process memory | 33 MB typical, 68 MB peak | peak during image re-encode bursts |
| CPU | ~8% of one core | over an hour including thumb drain and fetch ticks |
| Database | ~20 MB at ~4,000 stories | 30-day retention (`[retention] story_days`) |
| Media store | ~60 KB per lead image, capped | `max_stored` bounds the folder (observed cap 2000) |
| Model | optional | local provider; never on the read path |

## Measured (2027-01-01, live single-user instance)

Server-side latency from `/stats` (route, requests, average, worst):

- `/feed` 8 requests, 27 ms avg, 108 ms worst (cold cache first hit)
- `/story/{id}` 5, 22 ms, 28 ms
- `/api/seen` 4, 3 ms, 5 ms (was 805 ms avg before the write path was
  batched into one transaction; see `docs/decisions.md`)
- `/media/{id}` 2 ms avg (local file, immutable cache)

Client-side from `scripts/reading_flow_check.py` (real headless Chrome):

- first paint 92 ms desktop, 36 ms mobile; CLS 0
- JS heap ~1-2 MB; console errors 0 across the full interaction sweep

Pipeline behaviour:

- tick (600 s) enqueues up to 20 thumb jobs, 5 figure jobs, Lemmy drain;
  the job worker polls ~2 s and runs up to 5 jobs per round
- thumb success 68% (231 done of 339 attempts); failures are publisher
  blocks (403/400), robots disallow or missing lead images, not code faults
- model decode on the reference GPU: 190-220 tok/s; the daily model
  budgets, not the GPU, are the binding constraint on model features
  (`docs/decisions.md`, 2027-01-01 budget raise)

## Known pressure points

- **ffmpeg re-encode** spikes CPU during a thumb drain; `-hide_banner
  -loglevel error` keeps the journal quiet but the work is real. Bounded by
  the per-tick cap (20).
- **SQLite single writer.** Writes serialize; the `/api/seen` batch fixed
  the worst case (200 autocommit fsyncs -> one transaction). Keep write
  paths batched.
- **Model exhaustion is silent by design.** When a daily budget runs out the
  feature degrades to extractive code without a cue; watch `/stats`
  budgets if coverage matters.
- **Dev-machine disk pressure** (93% used) is an environment fact, not a
  product constraint; `max_stored` and retention bound the product's own
  growth.

## How to re-measure

- `curl -s http://127.0.0.1:8181/stats` for routes, budgets, asset count
- `python3 scripts/reading_flow_check.py` for the client sweep (needs
  `websockets`; skips loudly without Chrome)
- `rainbow bench` for the stored-corpus benchmarks
- `systemctl --user status rainbow` for memory/CPU of the service
