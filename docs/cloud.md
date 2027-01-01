# Running Rainbow in the cloud: the anonymous feed, the local reader, and what it costs

Rainbow is built for one person on one machine: one binary, one SQLite file,
preferences learned from that reader's own behaviour. The cloud shape the
owner is converging on (2027-01-01) splits the product in two:

- **An anonymous cloud feed.** A public, free, shared world feed: LLM gists
  plus links, no images, no accounts, no paid tier, and topic filtering that
  happens in the browser. Legally the simplest public posture and cost-optimal
  to serve, because there is no per-user state on the server at all.
- **A local downloadable reader.** The full product on a user's own machine:
  images, ask, research, topic and source customization, a learned taste graph
  that never leaves the laptop. Legally simple because it is a personal local
  tool, and where the deep feature set lives.

The tiered access model with accounts and paid ask
(`docs/proposals-multi-user-2027-01-01.md`) remains a considered alternative,
set aside for now in favour of this simpler, legally cleaner split. This doc
covers what deployment takes, where and how to host the anonymous feed, honest
prices (checked 2027-01-01), and the cost at scale. The legal reasoning behind
the shape lives in `docs/legal-notes.md`; read it first if the hosted direction
is being decided.

## What deployment actually takes

- The release binary (4.2 MB, no runtime dependencies) and a data folder.
  `rainbow init`, `rainbow sources install`, `rainbow serve`.
- A service manager so it comes back after reboots. `healthz` returns 200
  when healthy; `/stats` shows latency and model budgets.
- For anything public: a reverse proxy or CDN with TLS. Plain HTTP on a public
  interface is not an option.
- A model, optionally. Without one, model-backed features degrade to extractive
  code and the product still works. The cloud feed's gists need a model; the
  local reader can run without one or point at a local provider. See the
  endpoint guard below: a remote model API is a deliberate code change, not a
  config line, because article text would leave the machine.

The footprint is tiny (`docs/performance.md`): 33 MB resident memory, ~20 MB
database at 30-day retention. A 1 vCPU / 1 GB VPS runs the read path fine;
2-4 vCPU / 4-8 GB is comfortable because image re-encoding and background jobs
share the process. (The anonymous cloud feed drops images, so its load is
lighter still.)

## The anonymous cloud feed

One shared world feed, served to everyone, with no per-user machinery:

- **Shared sealed pages.** Within a seal window the feed page is byte-identical
  for every visitor, so a CDN caches it fully. Users never hit the origin for
  the feed.
- **Gists and links, no full text.** Each story card carries a short LLM gist
  and a link to the original. Full text is fetched to produce the gist and then
  discarded, never stored or served (this is both the legal discipline and a
  storage/cost bound; see `docs/legal-notes.md`).
- **No images.** Lead images are copyrightable and serving them publicly at
  scale is a real footprint for modest benefit. The cloud feed omits them; the
  local reader keeps them.
- **No accounts, no server-side state.** Topic choices, seen and saved state
  live in the browser's localStorage. A small client-side module hides or
  downrankes cards outside the chosen topics. Nothing is collected because
  there is nowhere to put it.
- **No paid tier.** No ask, no research, no subscription. This keeps the whole
  service non-commercial, which is the posture the legal analysis favours.

The architectural consequence that matters most: **the server has no per-user
writes at all.** Seen, saved and topics are client-side; the only writes are
the content pipeline (ingest, cluster, summarize, gist generation), which is
O(stories), not O(users). The SQLite single-writer ceiling that bounded the
account model simply does not apply. The anonymous feed scales like a cached
static site, and the real cost is the flat world-model work plus cheap cached
egress.

### Where and how to host it

**Shape: pipeline plus static edge.** The Rainbow server runs the content
pipeline and generates sealed feed pages per window. Those pages go to a CDN
and are served from there; the origin only regenerates per window and on
content updates.

- **Origin VPS.** One to start, a few at scale. EU region recommended
  (Hetzner-class) for Article 15 clarity and included egress; 2-4 vCPU /
  4-8 GB. Runs the pipeline, the read server, and sealed-page generation.
- **CDN / edge.** Cloudflare (free tier to start, paid for volume) or another
  CDN. Caches the sealed HTML fully (byte-identical per window), absorbs DDoS,
  terminates TLS, and rate-limits at the edge, which fixes the IP-keyed
  weakness in the app's own limiter. No image caching needed (images are gone).
- **Model.** The flat world-model workload (cluster, summary, gist generation
  over the corpus) is the dominant fixed cost, and the cheapest capable route
  is an open-weight flash-class model (Qwen/DeepSeek class) served by a
  competitive host, not a frontier first-party API. OpenRouter passes provider
  list prices through and charges ~5.5% on credit purchases, but routes to many
  hosts whose competition can price popular open models below first-party list
  (a Dec 2026 test measured DeepSeek V4.1 Flash ~39% cheaper through it);
  direct hosts like DeepInfra or Novita are sometimes even cheaper. Most models
  also offer `:batch` variants at roughly half price, and these jobs are
  background work where latency does not matter, so batch routing is the single
  biggest lever. With those routes the workload lands well under $100/month;
  the $100-200 figure in the table below is the conservative first-party-API
  number. A rented 3090-class GPU box (~$120-200/month) is the keep-it-local
  alternative; an owned GPU costs only electricity but is for the personal
  instance, not public serving. Any remote API requires the endpoint-guard
  change and TDM/opt-out respect; daily budgets cap the spend.
- **TLS.** Let's Encrypt via the CDN or Caddy on the origin.
- **DNS.** A domain, about $10/year.
- **Monitoring.** `/stats`, `healthz`, and a free uptime checker.
- **Backups.** Snapshot the data directory (stories, summaries, gists); it is
  the only stateful thing. `rainbow backup`.

**Concrete starter.** Hetzner CAX21 (4 ARM vCPU / 8 GB, ~$6-12/month, EU) +
Cloudflare free + a flash-class API for gists (~$50-150/month at light
world-model load) = roughly **$60-170/month**. This handles the first ~100k+
users with no serving-tier change, because serving is cached static HTML and
there are no per-user writes.

**Scaling path.**

- *Serving tier*: does not scale with users. Cached static HTML at the CDN;
  adding users adds CDN egress (cheap) and nothing on the origin.
- *Pipeline tier*: scales with content volume (more feeds and stories mean more
  ingest, clustering and summary jobs). Add pipeline nodes or raise budgets as
  content grows; the model budget caps cost.
- *Write path*: no per-user writes, so no single-writer ceiling. The only
  writes are the content pipeline, O(stories).
- The real ceiling is **content volume and model budget, not users.**

**Abuse and security.** The public surface is read-only: no mutations, no
accounts, so the attack surface is small. The CDN absorbs DDoS and rate-limits.
The fetch guards (robots, SSRF block, refusal handling) stay, and TDM/AI
opt-out respect is added. The model-endpoint guard change (if an API is used)
is the one deliberate privacy decision to record in `docs/decisions.md`.

**Region note.** EU hosting aligns with the Article 15 and TDM analysis and
Hetzner's included egress; US hosting is fine for US fair use, but the EU rules
are the stricter ones and `docs/legal-notes.md` centres on them. Pick EU for
the cleanest legal and cost posture, or US if users and sources are US-heavy.

## Scale and cost (fully anonymous)

Assumptions: all users on the cached shared feed (no per-user pages, no
images); serving is static HTML at a CDN; no server-side per-user writes; the
world-model work is flat (news production is bounded by the world, not the
audience); ~17 MB of HTML per user per month, almost all of it cache-hit egress.

| Users | Serving + pipeline | World model* | Egress (cached) | Total/month | Per user/month |
|---|---|---|---|---|---|
| 100 | $6-12 | $50-200 | <$1 | $57-213 | $0.57-2.13 |
| 1,000 | $6-12 | $50-200 | $1-5 | $57-217 | $0.06-0.22 |
| 10,000 | $12-24 | $50-200 | $2-20 | $64-224 | $0.006-0.022 |
| 100,000 | $24-60 | $50-200 | $20-100 | $94-360 | $0.0009-0.0036 |
| 1,000,000 | $50-150 | $50-200 | $100-400 | $200-750 | $0.0002-0.00075 |
| 10,000,000 | $150-600 | $50-200 | $500-3,000 | $700-3,800 | $0.00007-0.00038 |

\* Cluster/summary/figures/comparison and gist generation over the story
corpus. This is O(stories), not O(users): the same content is processed once
and served to everyone, so the line is **flat across user counts** and moves
only with corpus size (how many sources and stories you process), which is a
product choice, not a function of audience. The range assumes a gist-serving
corpus of roughly 500-2,000 stories a day on a first-party flash API; batch or
competitive open-weight routing (see the model note) lands well under it, and
extractive-only is $0 but loses the gists that are the point of the feed.
Significance-gating gists to notable stories cuts it further. This is the
dominant fixed cost once gists are served, and the main line item at low-to-mid
traffic.

Two regimes. **Below ~100k users**, cost per user drops fast as the flat
world-model cost and the small infra bill amortize over more users: from
roughly $0.6-2 per user at 100 users to well under a cent at 10,000. The flat
model cost is exactly why low-traffic operation is expensive per user and
high-traffic operation is cheap. **Above ~100k**, the model cost is fully
amortized and cached egress becomes the growing line; per-user cost approaches
a floor of roughly **$0.0001-$0.0004/month** set by egress plus a shrinking
share of infra. Total cost is sublinear, and each additional million users adds
a predictable few hundred dollars, almost all of it CDN egress.

This is cheaper and simpler than the tiered model would be, because 100% of
users are on the cached tier, there are no images, no accounts, no ask, and no
per-user server writes. The whole service is bounded by content volume and the
model budget, not by audience size.

## The local reader: the full-featured companion

The cloud feed is the taste of the world; the local reader is the whole product
on your own machine. Download the Rainbow binary, run `rainbow init`, install
sources, and you get a personal instance with everything the cloud deliberately
omits: lead images, ask, research, topic and source customization, saved items,
and a learned taste graph that stays on your machine.

**Why it is legally simpler.** It is a personal local tool. Content flows from
the user's own machine fetching feeds they chose; nothing is redistributed to
others. That is the posture Germany's law explicitly exempts (private,
non-commercial use by individual users) and that US fair use treats favourably
(non-commercial, personal, transformative reader). Distributing the software is
like distributing a feed reader: the tool is legal, and the user's own fetching
is their personal use. No bulk reproduction by the operator, no public serving,
no images served to others.

**Distribution.** A single Rust binary, so distribution is easy: GitHub Releases
or a download page on the cloud site, signed, cross-platform (Linux, macOS,
Windows). The reader runs on localhost; no server is needed for it. A simple
version check can drive auto-update.

**The split, stated plainly.** Cloud: anonymous, free, no images, gists plus
links, the legally-simple public presence that costs almost nothing to serve.
Local: full-featured, personal, your own sources and taste, legally simple
because it is your machine. The cloud feeds interest; the local reader is where
the deep product lives. This keeps the cloud's cost and legal profile minimal
while giving serious users a way to get everything.

## Cost tiers (one instance, self-hosted or local)

Prices checked 2027-01-01; they move, so verify before budgeting. These apply
to the local reader's optional model and to anyone self-hosting a personal
instance.

| Tier | What runs | Monthly cost | Notes |
|---|---|---|---|
| A. Extractive only | Rainbow, no model | ~$6 (Hetzner-class EU VPS) to ~$24 (comparable droplet) | Full product minus model-written gists, comparisons, timelines and model figures. Extractive fallback, silently and honestly. |
| B. Extractive + images | Tier A with `images.enabled` | Same tier; egress/storage negligible | Lead images fetched once, re-encoded, capped (`max_stored`), ~60 KB each. |
| C. Model via rented GPU | Tier A/B plus a 3090-class GPU box | +$119-$200 | Same class of local model as the home instance. One GPU serves one instance well. |
| D. Model via remote API | Tier A/B plus an OpenAI-compatible API | ~$10-$40 realistic, up to ~$130-$250 at full budgets | Requires the endpoint-guard change (a privacy decision). Budgets cap the spend. |

Model arithmetic for tier D, stated as assumptions because token counts per job
are not logged: roughly 3,000 input + 500 output tokens per model job. Daily
budgets on a full instance are cluster 2000, summary 1500, figures 1500,
comparison 500 (plus on-demand ask/research at 500 each). Light use (~500 jobs
/day) is about $11-$25/month on a flash-class API; every budget exhausted
(5,500 jobs/day) is about $125-$250/month. The budgets are the spend cap.

## Gotchas that are not about money

- **The model endpoint guard.** `rainbow-llm` accepts only loopback/LAN
  `http://` endpoints on purpose: article text never leaves the machine.
  Pointing it at a remote API is a real privacy decision and must be recorded
  as one.
- **TDM and AI opt-out respect.** The cloud feed must honour publisher AI/TDM
  opt-outs (robots.txt TDM rules, terms clauses) and not pull full text from
  sources that forbid it. This is a legal requirement and an increasingly
  common terms obligation. See `docs/legal-notes.md`.
- **Discard full text after summarizing.** Fetch, generate the gist, drop the
  full text, keep only the gist and short validated quotes. Bounds storage and
  cost, and is the biggest legal mitigation against "the copy is the
  infringement."
- **Client-side filtering must stay client-side.** If topic personalization
  ever moves server-side, the privacy claim dies and per-user server state (and
  cost) returns. Keep it in the browser, and keep it tested.
- **CDN caching depends on byte-identical pages per window.** Per-user sealing
  for anonymous visitors would silently multiply origin load and egress; the
  shared sealed window is what makes the feed nearly free to serve.
- **Publisher blocks from datacenter IPs.** Home instances already see ~32% of
  lead-image fetches fail on publisher 403/robots rules; datacenter ranges fare
  worse. The fetch guards stay as they are.
- **TLS is mandatory** for anything public.
- **Backups are one file.** `rainbow backup`/`restore` plus the data folder;
  snapshot the data directory and you can rebuild anywhere.
- **Budget exhaustion is silent.** A feed whose model budgets run out looks
  identical to one with no model. Watch `/stats` budgets if gist coverage
  matters.

## Recommendation

The shape that fits the product and the law: an **anonymous, free cloud feed**
of gists and links, no images, no accounts, no paid tier, served from a CDN in
front of a small EU VPS, with a flash-class API (or a local GPU) for gists,
costing roughly $60-170/month to start and scaling to a few hundred dollars a
month at millions of users because serving is cached static HTML with no
per-user writes. Paired with a **local downloadable reader** that carries the
full feature set on the user's own machine, where it is legally simple and the
deep product lives.

The cloud feeds interest and costs almost nothing; the local reader is where
the full Rainbow lives. Keep the cloud to short gists and links, drop images,
respect opt-outs, discard full text, stay free, and bring `docs/legal-notes.md`
to a lawyer before any public launch, because the AI-summary case law is being
decided now. The tiered account-and-paid-ask path in
`docs/proposals-multi-user-2027-01-01.md` stays available if the product ever
wants to grow past this, but it is the more expensive and more legally exposed
road.