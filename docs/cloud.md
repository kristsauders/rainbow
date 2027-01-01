# Running Rainbow in the cloud: what it takes, what it costs, how it scales

Rainbow is built for one person on one machine: one binary, one SQLite file,
preferences learned from that reader's own behaviour. "Deploy it in the cloud"
therefore means **one instance per person**, not a multi-tenant service. This
doc covers what a cloud instance needs, honest prices (checked 2027-01-01),
how cost moves with features, content and users, and the gotchas that are not
about money.

## What deployment actually takes

- The release binary (4.2 MB, no runtime dependencies) and a data folder.
  `rainbow init`, `rainbow sources install`, `rainbow serve 127.0.0.1:8181`.
- A systemd user unit or service manager, so it comes back after reboots.
  `healthz` returns 200 when healthy; `/stats` shows latency and model budgets.
- If it is reachable beyond localhost: a reverse proxy with TLS. The pairing
  flow is HTTPS-only by design, and pairing codes gate media assets for
  non-loopback peers. Plain HTTP on a public interface is not an option.
- A model, optionally. Without one, every model-backed feature degrades to
  extractive code and the product still works end to end. See the endpoint
  guard below: a remote model API is a deliberate code change, not a config
  line, because article text would leave the machine.

The footprint is tiny (`docs/performance.md`): 33 MB resident memory, ~20 MB
database at 30-day retention, bounded media folder. A 1 vCPU / 1 GB VPS runs
the read path fine; 2 vCPU / 4 GB is the comfortable tier because image
re-encoding and background jobs share the process.

## Cost tiers

Prices checked 2027-01-01 against provider pages and comparison sites; they
move, so verify before budgeting.

| Tier | What runs | Monthly cost | Notes |
|---|---|---|---|
| A. Extractive only | Rainbow, no model | ~$6 (Hetzner-class EU VPS, 2 vCPU/4 GB) to ~$24 (comparable US/EU droplet) | Full product minus model-written gists, comparisons, timelines and model figures. Everything falls back to extractive code, silently and honestly. |
| B. Extractive + images | Tier A with `images.enabled` | Same tier; egress/storage negligible | Lead images are fetched once, re-encoded, capped (`max_stored`), ~60 KB each. |
| C. Model via rented GPU | Tier A/B plus a 3090-class GPU box | +$119-$200 (marketplace to fixed-price) | Runs the same class of local model as the home instance. One GPU serves one Rainbow instance well. |
| D. Model via remote API | Tier A/B plus an OpenAI-compatible API | ~$10-$40 realistic, up to ~$130-$250 at full budgets | Requires changing the loopback-only endpoint guard (a privacy decision, not just config). Budgets cap the spend; see the arithmetic below. |

Model cost arithmetic for tier D, stated as assumptions because token counts
per job are not logged: roughly 3,000 input + 500 output tokens per model
job. Daily budgets on a full instance are cluster 2000, summary 1500, figures
1500, comparison 500 (plus on-demand ask/research at 500 each).

- Light use, ~500 jobs/day: ~$0.40/day off-peak, ~$0.80 at peak rates.
  About **$11-$25/month** on a cheap flash-class API (e.g. DeepSeek list
  rates, Jan 2027: $0.15/$0.60 per M tokens off-peak, double at peak).
- Every budget exhausted, 5,500 jobs/day: ~$4/day off-peak, ~$8 peak.
  About **$125-$250/month**. The budgets are the spend cap; they are the
  reason a cloud instance cannot bill you without limit.

## How cost scales

**With features.** Model tasks are the only material cost, and each has a
daily budget, so feature count does not translate linearly into spend.
Turning a feature's strategy to extractive (or off) removes its token cost
entirely. The cheapest large saving is dropping model summaries/comparisons
and keeping everything else: tier A at ~$6-24/month with no model line item
at all. Images cost almost nothing: one fetch per story, size-capped,
retention-pruned. Ask/research are on-demand and budgeted like the rest.

**With content.** More feeds means more ingest, but model work is capped by
budgets regardless of feed count, so a 200-feed instance does not pay 4x
model bills; it pays in queue time (jobs wait for budget) and slightly more
fetch egress, which is small (feeds are text). Storage is bounded twice over:
`retention.story_days` prunes stories, `max_stored` caps the media folder.
Serving pages is cheap: sealed feed pages are tens of KB, media is immutable
and cached.

**With users.** This is the honest answer: **it does not scale with users on
one instance, by design.** There are no accounts. Preferences, seen state,
saved items and the learned ranking are per-instance, so two people on one
instance would mix their taste graphs and share a database. Pairing codes
identify devices on a network, not accounts, and mutation auth beyond LAN
trust is an open question (`docs/decisions.md`, T06). For N people, run N
instances: cost is linear, ~$6-24/month each for tier A, plus model cost if
they want it. A single shared instance with many readers would also hit the
SQLite single-writer limit on the write paths (seen-marks, saves), though
reads are cheap (feed p50 well under 100 ms on the home instance). (A
multi-user shape is sketched in `docs/proposals-multi-user-2027-01-01.md`;
if it is ever adopted, this section changes.)

## Gotchas that are not about money

- **The model endpoint guard.** `rainbow-llm` accepts only loopback/LAN
  `http://` endpoints on purpose: article text never leaves the machine.
  Pointing it at a remote API is a one-line-ish change but a real privacy
  decision, and it should be recorded as one.
- **Publisher blocks from datacenter IPs.** Home instances already see ~32%
  of lead-image fetches fail on publisher 403/robots rules; datacenter ranges
  tend to fare worse. Expect the image pipeline and full-text extraction to
  degrade somewhat in the cloud. The fetch guards (robots, SSRF block,
  refusal handling) stay as they are.
- **TLS is mandatory, not optional**, for anything public: pairing codes are
  HTTPS-only, and codes gate media for non-loopback peers.
- **Rate limiting keys by peer IP**, which is weak behind shared NATs and
  meaningless against a determined client. Fine for personal use, not a
  public-service design.
- **Backups are one file.** `rainbow backup`/`restore` plus the media folder;
  snapshot the data directory and you can rebuild anywhere.
- **One writer.** Everything funnels through one SQLite connection; keep new
  write paths batched (the `/api/seen` transaction is the precedent).
- **Budget exhaustion is silent.** A cloud instance whose model budgets run
  out looks identical to one with no model. Watch `/stats` budgets if model
  coverage matters to you.

## Recommendation

For one person: a ~$6-12/month EU VPS running tier A or B gives the whole
product with no model line item. If model-written gists and timelines matter,
add a flash-class API (~$10-25/month at light use, capped by budgets) and
accept the privacy change, or a ~$120-200/month GPU box to keep everything
local. For a family or small group: one instance per person, same tiers, and
the total is simply the sum.