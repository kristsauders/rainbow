# Evaluation: ingest-time fetch of link-only posts (2026-12-30)

Question: should the system extract the boilerplate link from link-only
community posts (Lemmy link submissions) and fetch that article at ingest, so
the post carries real text? This is the open item recorded in
`docs/build/improvements.md` on 2026-12-30.

Method: read-only analysis of the live store (1371 stories, 100 of them
`Lemmy.world`), plus a one-shot probe of representative linked URLs using
Rainbow's own fetch settings (UA `Rainbow/0.1 (+local news reader)`, 1 MB
`--max-filesize`, `Accept-Encoding: identity`, hop-limited redirects, SSRF
guard semantics). No guards were changed or bypassed for this evaluation.

## What a "link-only" post actually is

The earlier open item counted "75 link submissions, 14 with no text". A fresh
count against the live store gives a different, more favourable picture. Every
Lemmy body carries the inline boilerplate `submitted by USER to COMMUNITY
N points | M comments`; after stripping that prefix:

- 22 of 100 are **pure link** (boilerplate + a URL, under 40 chars of prose).
- 31 are **text + link** (the RSS already carries the article description).
- 21 are **text only** (prose, no URL).
- 27 are **empty**: image/meme/comic posts with no URL at all, so there is
  nothing to fetch even in principle.

So only 22% of Lemmy posts are genuine fetch candidates, and **all 22 sit in
the `community` topic** (memes, humour, personal, user-shared links) — the
lowest-value topic for a news feed. The candidate set also contains exact
duplicates (one Slashdot URL posted twice, one Techspot URL twice).

## Domain mix

The 22 pure links point at a very heterogeneous set of hosts: major news
(BBC, Guardian, AP, NYT, Sacramento Bee, SF Gate), tech (TechRadar, Techspot,
Slashdot, MassivelyOP), satire (The Onion), a personal blog
(murilopereira.com), a reference site (Wikipedia), a video (a PeerTube
instance on subscribeto.me), other Lemmy instances (nord.pub, lemmy.world),
activism sites (Emerald Book, Truthout) and niche blogs (Cruise Hive,
United24 Media). This is not a coherent set of news articles.

## Fetchability probe (Rainbow's UA and guards)

Ten representative URLs, one GET each, with Rainbow's exact settings:

| Linked URL | Result |
| --- | --- |
| bbc.co.uk (Philomena Lee) | 200, 439 KB, article text present |
| sacbee.com (DHS/ICE) | 200, 117 KB, text present |
| theonion.com (satire) | 200, 380 KB, text present (satire) |
| murilopereira.com (personal blog) | 200, 943 KB, text present |
| apnews.com (Tulsa) | **403** — blocks the non-browser UA |
| nytimes.com (Musk/Anthropic) | **403** — paywall/bot block |
| techspot.com (Intel telemetry) | **403** — bot block |
| en.wikipedia.org (Nord Stream) | **over the 1 MB cap** (curl exit 63), refused |
| lemmy.world/post/56000443 | 200, but returns Lemmy HTML, not article text |
| theguardian.com (Ukraine) | 200, but a 3 KB stub |

So of 10 sampled: 4 return article text, 3 are 403-blocked (every major news
site tested, against the non-browser UA), 1 exceeds the 1 MB guard, 1 is a
Lemmy-to-Lemmy link that would return Lemmy boilerplate, and 1 is a stub.
That is a ~40% success rate, and the successes include satire and a personal
blog rather than hard news.

## Overlap with existing sources

Five of the 22 pure links point at hosts that are **already configured
sources** (lemmy.world, news.slashdot.org twice, theguardian.com,
nytimes.com): fetching them would duplicate what that source's RSS already
brings in, or 403 (NYT). BBC is effectively covered too (feeds.bbci.co.uk is
a source; the bbc.co.uk link is the same organisation). In other words, the
reliable news domains are largely already in the feed through their own RSS.

## Conclusion: do not wire it

Ingest-time fetch of extracted links is not worth wiring:

1. **Small benefit.** Only 22% of Lemmy posts are pure links, all in the
   lowest-value `community` topic.
2. **Low success rate.** ~40% of sampled links return article text; the major
   news sites (AP, NYT, Techspot) 403 the non-browser UA; Wikipedia is over
   the 1 MB guard.
3. **Wrong-content risk.** Lemmy-to-Lemmy links return Lemmy boilerplate;
   video, reference, satire and personal-blog hosts are not news articles.
4. **Wider attack surface.** The extracted host can be anything, so the SSRF
   surface grows and every ingest does more fetches (latency, cost) for a
   marginal gain.
5. **Duplication.** The reliable news domains are already sources; their RSS
   already delivers the articles.

This matches "prefer removing" and "never weaken the fetch guard". What
already handles these posts well: the readability fix (43085ed) renders a
link-only post as clean empty prose plus an "Open original" button to the
Lemmy post, so the owner can click through to the article. That is honest,
safe, zero-fetch behaviour.

What would change this decision: an owner-directed, explicitly allow-listed
set of fetch domains that have been confirmed to return text through the
guards, or a browser-grade UA plus licensing arrangements for the blocked
news sites. Neither is justified by current evidence; an allow-list would be
a taste call and a maintenance burden, and the domains that work reliably are
already sources.

Recorded as a decision in `docs/decisions.md`; the open item is moved to
`docs/build/improvements.md` ## Done with this evaluation as evidence.