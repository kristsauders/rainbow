# How Rainbow improves itself

Rainbow should be better in a year than the day it was installed, without him managing it. It
improves on two sides: what it can find (**Scout**) and how well it chooses for him (**Tuner**).
Both follow one loop:

> notice a gap, propose a change, try it where it can do no harm, measure, keep or undo, write it down

## 1. What "better" means

The goal is **value for the time he gives it**. Less time for the same value is an improvement.
More time is never evidence of success.

Value cannot be measured directly, so we use several honest signs and trust none of them alone:

| Sign | Strength |
|---|---|
| He says so: more, less, "worth it" | strongest |
| He saves, asks, goes deeper, or returns to it days later | strong |
| He finishes something substantial | moderate |
| He reports hearing something important elsewhere first | strong, and negative |
| Opening, dwelling, scrolling | nearly nothing |

**Beware of value per second.** Taken literally it favors snacks, because a headline takes two seconds
and an essay takes twenty minutes. So time is a cost weighed against value, not a divisor, and
long, demanding pieces keep a guaranteed share. Depth is part of what is good for him.

About once a week, one older item asks *Was this worth your time?* The answer is optional, the item is
chosen at random, and ignoring it means nothing. A random sample corrects for only hearing about things
he already liked.

## 2. Scout: finding new sources

Scout looks for good places he has never heard of, and it should be broad and curious. A personal
blog by a volcanologist is worth more than a tenth technology site.

**Where it looks**

- **Citations.** Sites that trusted sources link to, particularly the original behind a report
- **Communities.** Domains that recur on Hacker News, Lobsters, Lemmy, Mastodon and Bluesky
- **People.** Blogrolls, link pages and the feeds of authors he saves
- **Directories.** Open lists of independent sites, public APIs, journals, podcasts, agencies and data
  publishers
- **Gaps.** Topics, regions, languages and viewpoints that are thin. It searches for these on purpose
- **His questions.** An Ask that could not be answered shows what is missing
- **Search,** when a provider is configured

**How a source earns its place**

| Stage | What happens | Moves on when |
|---|---|---|
| Found | Recorded with who led us there | It passes the access rules and offers something readable |
| Watched | Fetched slowly for 2 to 4 weeks. Nothing is shown | Original, healthy, and adds something we lack |
| Trial | A few items appear, marked "New source" | He engages, or it proves first or unique on stories that matter |
| Kept | Normal source | Reviewed each quarter |
| Resting | Quiet, broken or redundant. Polled rarely | It improves, or is retired. History is kept |

Scout may do all of this **without asking**, within limits: public sources only, 200 watched and 10 on
trial at once, and trial items limited to 5% of the feed. A source he added himself is never retired by
Scout. Everything is listed on the Sources page and can be undone.

**What it looks for:** original reporting, a named author, depth, a rare viewpoint or place, being early
and right, and few copies. Popularity is not on the list.

**Kinds of site it has not seen.** Scout tries a feed, then structured data in the page, then a sitemap,
then a public API. If a declarative mapping can read it, a model may draft one, and it goes through the
same trial with its output checked against the page. If it needs code, Scout writes a proposal for an
agent to build and test in the repo. It never runs code it wrote.

**Defending against manipulation.** Someone may try to get promoted. Trial sources never count as
independent confirmation, cannot make a story Essential, and are limited per owner and domain. Clusters
of sites that only cite each other count as one. Links are followed as found, and never composed by a
model.

**Privacy.** Search terms reveal interests. Scout queries use broad topics, never his history or exact
questions, and the setup screen says so.

## 3. Tuner: choosing better for him

**Learns continuously:** his interests, as described in `design.md` §5.

**After the first release**, bounded experiments may adjust the mix of pools, topic
and form shares, and polling frequency. Grouping thresholds and model routes are
separate release changes with their own evaluation. The first release learns interests
and runs bounded Scout trials; it does not need to infer policy from clicks.

Each night it tests small variations against stored history. A variation must win on frozen past days
*and* on his recent explicit signals, without failing any fixture. Only one change is live at a time. It
runs for two weeks, then is kept or undone.

One person produces little data, so most differences will be noise. When the result is unclear, nothing
changes. Doing nothing is the default.

**Prompts and models** qualify separately through [model evaluation](model-evaluation.md).
Tuner cannot publish new prompts or promote routes from engagement signals.

## 4. What it can never change on its own

- Major events come first
- Values, ethics and writing rules in `philosophy.md`
- Access rules, privacy, security and grounding checks
- The minimum share for discovery and depth, and the limits on any single topic or source
- The definition of value in §1
- Its own bounds, or this list
- Code. Agents change code through commits, tests and review

A system that can rewrite its own goal will eventually pick an easier one.

## 5. Staying visible

A **What changed** page keeps a plain diary:

> Added *Eos*, a geoscience magazine. Three sources you save from cite it. On trial until 14 February.
> Showing slightly fewer product launches. You marked four as not worth it.
> Tried a new summary prompt. It made more mistakes, so the old one stays.

Each line has Undo. A monthly note adds what was learned, where coverage is thin, and one thing Rainbow
is unsure about and would like to ask.

## 6. Guarding against drift

Small, sensible steps can still lead somewhere bad. So:

- **A fixed yardstick.** Frozen synthetic and annotated news days learning never trains on.
  Optional reader labels stay private and are never required for release.
- **A control.** Each day an untuned version ranks in the background. If the tuned one stops beating it,
  he is told
- **A narrowing alarm.** Track variety of topics, places, sources and evidence. If it falls,
  report the drift or restore the last safe state; don't raise discovery outside the fixed bounds.
- **A time alarm.** If sessions grow longer while signs of value do not, that is treated as a fault
- **Restore points.** All learned state can go back to any month

## 7. Agents and the code

Each week Rainbow writes a private report: broken extractors, weak groups, failed grounding checks,
slow paths and source proposals. An agent can pick from it, reproduce the problem with a public-safe
fixture, fix it and submit it with evidence. The report contains reading data, so it **stays in the data
folder and never enters the repo**.
