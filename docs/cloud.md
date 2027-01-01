# Running Rainbow in the cloud: what it takes, what it costs, how it scales

Rainbow is built for one person on one machine: one binary, one SQLite file,
preferences learned from that reader's own behaviour. There are two cloud
postures this doc covers. The default one is **one instance per person**, a
VPS per reader, which keeps the whole product private and costs ~$6-24 a
month. The explored alternative is a **shared service with tiered access**:
an anonymous shared feed for everyone, optional personalization that never
leaves the browser, optional accounts for deeper customization, and paid LLM
ask features. This doc covers what deployment takes, honest prices (checked
2027-01-01), how cost moves with features, content and users under both
postures, and the gotchas that are not about money.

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

## Cost tiers (one instance)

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

## The shared service: tiered access

One instance, several people, without mixing taste graphs. The model the
owner is exploring (2027-01-01) has four tiers, each strictly cheaper to
serve per user than the one above it, and each a privacy upgrade rather than
a tradeoff:

1. **Anonymous shared feed.** Everyone gets the same significance-first world
   feed. Within a seal window the page is identical for every anonymous
   visitor, so it is CDN-cacheable: near-zero origin load, near-zero egress
   cost, no per-user state at all. This is today's Rainbow minus pairing,
   plus a CDN. No seen-state is tracked server-side for anonymous readers.
2. **Account-free personalization (local storage).** Topic choices, seen and
   saved state live in the browser's localStorage; the server never stores or
   sees them. The feed page carries enough topic metadata for a small
   client-side module to hide or downrank cards outside the chosen topics.
   Personalization without collection and without per-user server pages, so
   serving cost is identical to tier 1. This is the free tier, and the
   privacy claim is the feature: nothing is collected because there is
   nowhere to put it.
3. **Account.** Topics, seen, saved and feedback move server-side: a
   per-user taste graph, per-user learned ranking over the shared world
   feed, per-user sealed pages (no longer cacheable). This is the multi-user
   shape in `docs/proposals-multi-user-2027-01-01.md` (accounts, schema
   split, per-user pages, phases 1-3). Per-user cost reappears, but only for
   users who opt in.
4. **Paid (subscription).** Unlocks LLM ask and research with per-user daily
   budgets. Model tokens are the only linear cost in the whole system, and
   they are revenue-backed: a subscriber asking ten questions a day costs
   roughly $0.23-$0.45 a month at flash-class list rates, so any plausible
   subscription price ($3-5/month) covers it many times over.

What each tier requires in code: tier 1 needs shared sealed pages per window
(byte-identical for all anonymous visitors) and a CDN in front. Tier 2 needs
topic metadata on cards plus the client-side filter module, and localStorage
seen/saved. Tier 3 is the multi-user proposal. Tier 4 needs per-user ask
budgets and a subscription gate, plus the model-endpoint decision if it is
API-backed.

### Marginal cost per user, per month

| Tier | Personalization lives in | Serving | Marginal cost |
|---|---|---|---|
| 1. Anonymous | nowhere | CDN-cached HTML | ~$0.00005-$0.0002 |
| 2. Local storage | the browser | the same cached HTML | ~$0.00005-$0.0002 (same as tier 1) |
| 3. Account | the server | per-user pages, not cacheable | ~$0.0002-$0.001 egress + KB-scale storage |
| 4. Paid | account + ask | per-user pages + ask tokens | tier 3 + ~$0.00075-$0.0015 per ask |

Accounts themselves add almost nothing: auth is one flat service and reader
state is KB-scale per user (a million accounts is a few GB). The per-user
cost that matters is per-user *page serving*, which tiers 1-2 avoid
entirely.

### Cost at scale (tier mix assumed 80% anonymous/local, 18% account, 2% paid)

Assumptions: ~10 feed pages + 3 story views + a few first-time images per
user per day, ~17 MB per user per month; feed pages ~20 KB and story pages
~18 KB measured on the live instance; world model work flat (news production
is bounded by the world, not the audience).

| Users | Infra | World model* | Egress (tiers 1-2 + 3) | Total/month | Per user/month |
|---|---|---|---|---|---|
| 100 | $6-12 | $0-50 | <$1 | $7-62 | $0.07-0.62 |
| 1,000 | $6-24 | $0-100 | $1-6 | $8-130 | $0.008-0.13 |
| 10,000 | $12-36 | $0-150 | $3-24 | $20-210 | $0.002-0.021 |
| 100,000 | $24-72 | $0-150 | $12-84 | $40-310 | $0.0004-0.0031 |
| 1,000,000 | $50-200 | $100-200 | $76-340 | $230-740 | $0.00023-0.00074 |
| 10,000,000 | $200-1,000 | $100-500 | $760-3,400 | $1,100-4,900 | $0.00011-0.00049 |

\* Cluster/summary/figures/comparison over the story corpus. Flat at every
user count: even at 10M users the corpus is a few thousand stories a day.
Extractive-only drops this line to $0; the ranges assume model-written gists
and figures are kept because they are the showcase.

Two regimes. **Below ~1M users**, cost per user drops fast because the fixed
costs (VPS, world model work) amortize. **Above ~1M**, per-user cost stops
dropping and plateaus around **$0.0001-$0.0005/month**, because account-tier
egress becomes the marginal cost per user and infra is fully amortized. Total
cost is sublinear overall, with a near-linear tail where each additional
million users adds a predictable few hundred to a couple thousand dollars a
month. Ask spend stays separate and revenue-covered: at the assumed 2% paid
tier, 1M users means ~20k subscribers costing ~$4.5k-$9k/month in tokens
against ~$60k-$100k/month in revenue.

If the tier mix shifts (accounts become the majority, say because saved
items pull people in), cost reverts toward the all-account numbers: roughly
$250-$1,200/month at 1M and $2,200-$8,000/month at 10M. The mix is the
assumption that carries the savings, and it is worth watching in `/stats`
once real.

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

**With users.** Under the one-instance-per-person posture it does not scale
with users at all: there are no accounts, preferences and seen state are
per-instance, and two people on one instance would mix taste graphs. Run N
instances and the total is simply the sum. Under the tiered posture, users
scale sublinearly until ~1M and then plateaus at the per-user egress floor;
see the tiered section above. The SQLite single-writer limit on write paths
(seen-marks, saves) is the engineering ceiling in both postures: healthy to
roughly a hundred thousand users with batched writes, past that Postgres or
shards, with the trigger measured in `/stats` rather than guessed.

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
- **The tier-2 privacy claim is load-bearing.** If anonymous personalization
  ever moves server-side (a profiling cookie, a stored anonymous profile),
  the privacy claim dies and the cost model reverts to per-user pages. Keep
  it in the browser, and keep it tested.
- **CDN caching depends on byte-identical pages per window.** Per-user
  sealing for anonymous visitors would silently multiply origin load and
  egress; the shared sealed window is what makes tiers 1-2 nearly free.
- **Ask pricing must clear peak rates.** Some providers double prices at
  peak hours; a subscriber's token cost can be 2-3x the off-peak figure, so
  price with headroom.

## Recommendation

For one person: a ~$6-12/month EU VPS running tier A or B gives the whole
product with no model line item. If model-written gists and timelines matter,
add a flash-class API (~$10-25/month at light use, capped by budgets) and
accept the privacy change, or a ~$120-200/month GPU box to keep everything
local. For a family or small group: one instance per person, same tiers, and
the total is simply the sum.

For a shared service: the tiered model is the cost-optimal shape, because
the majority of readers (anonymous plus browser-local personalization) cost
almost nothing and the expensive per-user serving is reserved for opt-in
accounts. The free tier is genuinely good and genuinely private, which fits
the north star: it rewards time without collecting on it. The business
question then stops being "does it scale" (the content pipeline says yes)
and becomes "what does an engaged subscriber's ask usage cost, and does the
price clear it" (the table above says any plausible price clears it many
times over). The multi-user proposal is the engineering path to tier 3.