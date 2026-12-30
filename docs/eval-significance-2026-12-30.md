# Evaluation: the significance marker list is too narrow (2026-12-30)

Question: does the current significance scorer surface the content the
owner actually wants to read, or is it hiding substantive stories because
they do not mention a major world event?

Method: read-only analysis of the live store (1700 stories, 57 sources).
No code changed, no ranking touched. This is the measurement the rules
require before any ranking/threshold change is wired.

## What the scorer does today

`score_significance` (rainbow-extract) starts at 0 and adds points only
for a fixed list of major-event markers in the title+body:

    ceasefire 40, earthquake 40, war 30, invade 35, election 30,
    president 15, prime minister 15, summit 15, breakthrough 20,
    nobel 25, deadline 10, explosion 30, flood 20, wildfire 20,
    pandemic 35

No marker -> significance 0. `feed_order` then drops every significance-0
story once the corpus holds >= 5 substantive ones, and `topic_feed_html`
applies that same global drop before filtering by topic. So anything that
does not mention a major world event is hidden from both the main feed and
its topic page.

## What that hides (measured)

Overall: 1150 of 1700 stories (68%) are significance 0.

By topic, visible vs hidden:

| topic     | total | visible | hidden |
| --------- | ----- | ------- | ------ |
| world     | 285   | 158     | 127    |
| ai-tech   | 235   | 97      | 138    |
| community | 223   | 38      | 185    |
| ny        | 181   | 18      | 163    |
| us        | 154   | 49      | 105    |
| sports    | 115   | 23      | 92     |
| science   | 107   | 40      | 67     |
| culture   | 89    | 25      | 64     |
| music     | 68    | 16      | 52     |
| education | 66    | 28      | 38     |
| health    | 60    | 13      | 47     |
| astronomy | 56    | 25      | 31     |
| math      | 45    | 15      | 30     |
| ham-radio | 16    | 5       | 11     |

Every topic loses most of its content. Even "world", the topic the marker
list is tuned for, hides 127 of 285.

The hidden 1150 break down by body length:

- 580 thin (< 160 chars): HN "Comments" stubs, link-only posts, image/meme
  posts. Genuinely low value; hiding these is correct.
- 340 short (160-500): mixed teaser text.
- 230 substantial (500+ chars): real articles with real bodies.

The substantial hidden stories are not junk. Samples:

- ai-tech: "A deep dive into an NSO zero-click iMessage exploit",
  "AI Agents Are Destroying Online Privacy", "A NASA Climate Change
  Program Is Thriving Under Trump", "A fast, formally verified Wasm
  compiler".
- science/health: "Do drummers face higher death risk? An analysis of the
  Spinal..." (a medical-analysis piece).
- sports: NFL injury and practice reports ("Xavier Worthy remains out of
  Chiefs practice", "49ers put Romello Height on IR").

These score 0 only because none of them says "ceasefire", "war",
"election", "president" or "pandemic". A tech, science or health reader
would consider the NSO exploit and the drummers study substantive; the
scorer does not.

## The tension

The owner added topic feeds (BBC Sport, MedPage Today, Universe Today,
Healthcare Dive, ...) to get coverage on those topics. But 90-100% of
several of those sources' stories score 0, so the topic pages they were
added for are nearly empty: sports shows 23 of 115, music 16 of 68,
health 13 of 60. The sources are working; the scorer is discarding most of
what they publish.

This is the same content-fit dynamic that rejected arXiv math.GM and
Nautilus earlier (evergreen/abstract content scores 0 under a news-marker
scorer), but here it is not a bad source, it is a marker list that only
recognises one kind of news.

## Related /topics inconsistency (same root cause)

The /topics tiles count total ingested stories per topic (sports 115) and
pick the latest headline by published date regardless of significance. But
the topic page they link to shows only visible stories (sports 23), and
the tile's latest headline can be a sig-0 story the topic page hides. So
the owner can click "sports 115 stories", land on a page saying "23
stories", and see a headline linked from the tile that the page does not
list. This is not separately wired either: making the tiles consistent
means either showing curated counts/latest (matching the topic pages) or
showing everything on the topic pages, which is exactly the significance
decision above. Resolved one way or the other by that decision.

## What broadening the markers would surface (measured)

Decision support for option 2, measured read-only against the current
store (234 hidden substantive stories: sig 0, body >= 500 chars). This is
a word-boundary approximation on title+body, not a wiring; it sizes the
prize before the owner commits.

- A **narrow, tasteful** domain list (security/exploit, space/NASA,
  climate, health/disease, AI/tech, gov/court, economy - ~40 specific
  markers) would surface **72 of 234 (31%)**.
- A **broad** list (adding standalone "AI", "school/university/teacher",
  "film/movie/album/actor", "cosmic/universe/black hole", "settlement/
  indictment", "economic", ~60 markers) would surface **122 of 234
  (52%)**. Per category (overlap possible): ai/tech 43, education 37,
  space/astronomy 22, culture/entertainment 21, gov/court/legal 13,
  health/disease 13, security/exploit 9, climate 9, economy 5.

Two honest caveats the numbers hide:

1. **The list that reaches 52% is generic.** "school", "ai", "film",
   "actor", "economic" fire on a great deal of non-news. That is exactly
   the taste-exercise risk in option 2: to cover more, the main feed starts
   carrying niche items that compete with major events. Coverage and feed
   purity trade off against each other; you cannot have both from a
   keyword list alone.
2. **Even the broad list leaves ~48% hidden.** The residual is genuinely
   diverse niche content: Gucci's boss on customers, Travis Kelce/Taylor
   Swift gifts, NFL injury reports ("Saints place Tyler Shough on IR"),
   a specific Harlem walking tour, health-insurance policy. No keyword
   model captures "substantive but not a major event" across that range.
   Surfacing it would need a different mechanism (body-length or
   source-quality heuristics, or a model-scored significance), which is a
   bigger change than a marker list.

So marker expansion is a real but partial fix with a purity trade-off, not
a complete solution. That shapes the choice below.

## Options (none wired; this needs an owner decision)

1. **Keep as-is.** The feed is a major-events tracker; everything else is
   filler by design. Cheapest, but the topic pages stay sparse and
   substantive tech/science/health news stays hidden.
2. **Broaden the marker list** with domain markers (security/exploit,
   NASA/space, disease/outbreak, election-adjacent science, major league
   results, chart-topping, FDA/approval, ...). Surfaces more real
   content. Risk: the list grows into a taste exercise, and niche items
   (an NFL injury report) start competing with major events. Any marker
   change is a ranking change and needs this evaluation plus a decision
   entry before wiring.
3. **Make the filler drop per-topic** instead of global: a topic page
   shows that topic's stories unless that topic alone has >= 5
   substantive ones. **Measured 2026-12-30: this is a no-op on the
   current store.** Every one of the 14 topics already holds >= 5
   substantive (sig>0) stories (the smallest, ham-radio, has exactly 5;
   the next, health, has 13), so the per-topic drop would still fire
   inside every topic and the topic pages would not change at all. It
   only helps a topic with fewer than 5 substantive stories, and there
   are none. The claim that "sports would show its injury reports" is
   wrong: sports has 24 substantive stories, well over the threshold, so
   its sig-0 injury reports stay hidden. Kept in the list only to record
   that the obvious fix does not work; do not pick it expecting an effect.
4. **Two-tier display:** keep the major-events feed as the head, but add
   an "everything else" / per-topic browse that does not drop filler. More
   surface area, more to maintain.
5. **Prune mostly-filler sources** (Sky & Telescope 10/10 hidden,
   Stereogum 43/44, Lobsters 24/25, Kottke 48/50). Reduces ingest noise,
   but removes the owner's coverage of those topics and is a product
   call; several were added deliberately.

## Recommendation (corrected 2026-12-30)

Earlier drafts of this document recommended option 3 (per-topic filler
drop). That was wrong: measured against the live store, every topic
already clears the 5-substantive threshold, so a per-topic drop changes
nothing. The correction matters, so it is recorded here rather than
quietly patched.

The data says the binding constraint is the **marker list**, not the drop
threshold. The drop (hide sig-0 once >= 5 substantive stories exist) is a
reasonable anti-filler rule and is not what is starving the topic pages;
the topic pages are starved because most of what those sources publish
scores 0 under a major-events-only marker list.

So the options that actually do something:

- **Option 2 (broaden the marker list)** is the only change that increases
  the number of visible stories, on both the main feed and the topic
  pages. Measured above: a narrow tasteful list surfaces ~31% of the hidden
  substantive stories, a broad list ~52%. It would surface real content
  (the NSO exploit analysis, the drummers study, the NASA climate program)
  by giving security, space, health and science markers real weight. But
  the measurement also shows the ceiling: the list wide enough to reach 52%
  is generic (school/AI/film/actor) and starts crowding the main feed with
  niche items, and even then ~48% of hidden substantive stories stay hidden
  because they are niche celebrity/sports/business content no keyword
  captures. So it is a partial fix with a coverage-vs-purity trade-off, not
  a complete solution.
- **A "no drop on topic pages" variant** (not option 3 as written) makes a
  topic page show everything that topic published, filler included. That
  fills the pages out completely but also shows the thin stubs (HN
  "Comments", link-only posts). It is a bigger product change than it
  looks, because it redefines a topic page from "curated" to "complete
  archive".
- **Option 1 (keep as-is)** remains coherent: the feed is a major-events
  tracker and the topic pages are sparse by design.

Either real direction is a ranking change: per the standing rule it needs
this evaluation plus a decision entry in docs/decisions.md before any code
is wired, and the owner should pick it. Nothing here is wired.

## What would change this decision

- The owner states the feed should stay major-events-only (option 1), or
  picks a direction (2, the no-drop-on-topic-pages variant, 4 or 5).
  Option 3 as written is a measured no-op and is not a real choice.
- A marker/threshold change is evaluated against a pinned query set
  (the existing scripts/eval_search.py and eval_ask.py patterns) before
  wiring, with a decision entry.