# Rainbow design, v0.5

Status: implementation plan ready. Use the defaults in [build/README.md](build/README.md)
for the first working version. Proposed details can be refined from measurements.

This is the product spec: what we are making, how it chooses, what v1 contains and the order
we build it. It replaces all earlier versions. Section numbers in older reviews and decisions
refer to earlier versions, which are in git history.

| Read | For |
|---|---|
| `../ORIGINAL-BRIEF.md` | The north star, in the owner's words. Never edited |
| `philosophy.md` | Values, ethics and how we write |
| `ui.md` | Look, behavior and speed |
| `learning.md` | How it finds new sources and improves itself |
| `architecture.md` | Data, pipeline, security and tests |
| `decisions.md` | What was decided, and what still needs a yes |
| [Build queue](build/README.md) | How agents deliver and continue the work |
| [Model evaluation](model-evaluation.md) | How models qualify for each role |

If two docs disagree, the higher one in this table wins, and the lower one gets fixed.
Decisions the owner has accepted override this draft.

## 1. What it is

A private news experience for one person. It gathers from places he chose and good ones it finds, works out what is
new and what matters, and presents it as one endless, beautiful feed that is as easy as social media and
actually good for him. Anything can be opened, listened to, questioned or researched, and getting back
is instant. It keeps finding better sources and learning what he values.

**The aim is value for the time he gives it**, never more of his time.

**Not in scope:** accounts for several people, public hosting, native apps, notifications,
posting anywhere, and getting around paywalls or access controls.

## 2. The brief, line by line

Every phrase must have an answer and a test. Check this table at each milestone.

| He asked for | Our answer | Proof |
|---|---|---|
| Platforms should not control what I see | Sources he chooses; visible reasons; editable preferences | Every entry has stored reasons |
| World, US, AI and tech, education, math and science, astronomy | Topic packs, all editable | Pack coverage fixture spans every topic; live smoke reports current health and gaps |
| What people are doing, sharing and thinking about | Open communities and Wikipedia attention (§4) | Conversation stories in the fixture day |
| Truly new things, trends and anomalies | §6 | Labeled fixtures |
| Compare perspectives on the same thing | Claims agreed, disputed, or from one source | Claim fixtures; human-scored sample |
| Unbelievably, instantly fast | Pages composed ahead; no ranking, model or network work on read path | Budgets in `ui.md` §9 |
| Not think about navigating | One feed, no tabs | Browser scenario from first run to story and back |
| Just scroll or swipe | One endless feed; swipe between open stories | Touch gesture emulation; real phone follow-up |
| Photos and videos | Pictures lead when they are the story; video plays only when tapped | Fixture day |
| Custom diagrams | Typed figures, drawn by our code from sourced data | Every value has a passage |
| Fuller story and research | Story sheet and Go deeper | Research evaluation |
| Read out loud | A story, or the feed from here on | Real local voice, playback controls and first playable audio within 1 s on the warm reference profile |
| Ask deeper questions | Ask, grounded in evidence | Citation and refusal tests |
| Back without losing my place | Exact return in the same layout; story anchor across layouts and devices | Pixel, anchor and focus tests |
| Track what I engage with, for my benefit | §5, dwell capped, no time-spent goal | Simulated reader tests |
| Improves over time (and, he added, by itself) | Scout and Tuner, within bounds, with a diary and undo | Simulated readers and a fake web |
| Runs here, moves easily | One binary, one folder | Restore on a clean machine |
| Different agents and endpoints | Configurable agent strategies and ordered model candidates per role | Switch between built-in extractive and model-backed strategies without changing UI or endpoint code |
| Nothing hardcoded, good defaults | Configurable sources, prompts, providers, schedules and thresholds; bundled versioned prompts and safe defaults | Clean install with no host-specific services; override one provider and prompt in a fixture |
| Sets itself up and maintains itself | `init`, `doctor`, nightly care and restore drill | Clean-machine first launch with progressive feed and a simulated month |
| Beautiful, not a random blog | Two distinct editorial layouts in `ui.md`, both with dark mode | Identical fixture comparison; personal feedback after release |
| Each subsystem a work of art | Small crates, pure cores, few dependencies | Review against `CONTRIBUTING.md` |
| End to end early, no shortcuts | The reading path works early; first release crosses all core seams | Build queue and R00 receipt |

This table maps the brief to evidence the release must produce. It does not claim
that taste, long-term benefit or a feeling of instant response are proven by a
test harness. The two layouts, real-device follow-up and optional reading review
are where the owner can judge those directly. Private feedback stays local.

## 3. A day with it

*Morning, on the phone.* It opens at once. The lead is an election result: six
independent sources, and one line saying accounts differ on turnout. He opens it, sees who claims
what, presses a sentence to read the passage behind it, and swipes down. The feed has not moved.
Farther on is a new paper on dark matter with a figure that makes the result clear. He saves it.
The new stories give way to a long read about river deltas that he would never have searched for. He
reads half, puts the phone away, and it will be there later.

*Evening, cooking.* He taps Listen, and the feed reads itself from there. A story about schools
catches him, so he asks whether the study was randomized. It answers no, quotes the methods section,
and says what that means for the claim.

*A bad week.* The news is grave. It is all there, in proportion and without alarm. Other parts of
the world are there too, because they still exist.

*After two weeks away.* No backlog and no count. "Since you were last here" lists the seven things
that turned out to last.

## 4. Sources

Packs are the starting point. Scout widens them on its own (`learning.md` §2), and exploring broadly for
new sites, feeds and APIs begins in earnest once v1 works.

Packs ship as editable data files with a note on why each source is included. Agents select
initial public sources using the stated criteria; the reader can replace or disable any of them.

- **World and US:** several countries' public broadcasters and independent outlets, so no single
  national view dominates
- **AI and tech, education, math and science, astronomy:** specialist publications, research feeds,
  agencies and good individual blogs
- **What people are thinking about:** Hacker News, Lobsters, Lemmy communities, Mastodon and Bluesky
  accounts and trends
- **What people are curious about:** Wikipedia's most-read pages. A sudden rise is a gentle, honest
  signal of what the world is wondering about, and pairs well with an explanation
- **Plates:** open museum collections and space imagery

Platform trends are shaped by those platforms, so they are labeled with where they came from and
never treated as what "people" think. A post by a private person is shown only if it is public and
part of a wider discussion, and it links back.

**Reddit is out for now**, agreed by the owner. It refuses anonymous reading and disallows automated access. The brief named
it as one of the things people combine, and the communities above cover part of that. What is lost is
real: local and hobby communities especially.

## 5. Choosing what comes next

v0.2 multiplied scores together, so one low factor could erase a major event. Rainbow fills the
feed the way an editor would, a page at a time.

**Major events come first. After that, what is most valuable to him.**

| Pool | Share | Ordered by |
|---|---|---|
| Essential | qualifying events lead on entry; deduplicate related coverage | significance |
| Yours | most of the feed | expected value to him |
| Discovery | at least 10%, spread throughout | novelty and distance from his usual reading |

**Expected value** combines interest, usefulness, how much it would teach him, quality and freshness,
weighed against the time it takes. At least 10% is long or demanding work, so short items cannot crowd
out depth (`learning.md` §1).

**Going deeper.** Fresh stories come first. Then come things that keep, each still above the quality
floor. A major event that breaks mid-visit can lead the next unsealed page, or appear
in the fresh feed on explicit refresh if the next pages have already been delivered.

**Significance** starts with documented impact, consequence and urgency. Independent reporting helps
establish evidence; outlet and country counts are coverage context, not importance points. Unknown
independence is shown as unknown. A primary report can support a major event with clear attribution.
Interest is **not** an input. A quiet day can have no lead.

**Interest** comes from what he tells it and what he does:

| Signal | Effect |
|---|---|
| More, less, mute | strongest, lasts until changed |
| Save, ask, go deeper | strong |
| Listen or read to the end | moderate |
| Open | weak |
| Dwell | very weak, capped |
| Scrolling past | **none**. It is not dislike |

Learned interest fades with a 45-day half-life. Grave stories teach nothing about preference: reading
about a disaster does not mean wanting more of them. Learning cannot remove the
essential or the unexpected.

**Balance.** For contested subjects, the feed watches the mix of sources and countries over a week as well
as within a story, and favors good sources that are under-represented. It describes balance as variety of
evidence and place, and never assigns him or a source a political position.

**Then arrange.** Eligibility, explicit mutes, quality and no duplicates come first. Put
qualifying major events first, then use the discovery/depth targets, topic and source shares,
and rhythm to arrange the remaining eligible candidates. Evaluate shares over multiple pages;
record shortfalls without padding. Where gravity conflicts with placement, use a quiet section
break rather than hide an essential story. With identical inputs and clock, ranking is deterministic.
Every entry stores the components and exceptions for a templated Why this?.

**Quality** affects order inside a pool only through observable things: original reporting over copies,
full text over fragments, named authors, corrections made. A source's credibility is shown as facts,
never as a hidden score.

**How we judge it.** Compare against simple baselines (newest first, most covered first) on frozen days
he has ranked by hand. Once a month he can answer one question: *what did you hear about elsewhere that
should have been here?* Misses are the most useful data we will get.

## 6. New, rising, odd

- **New:** not just recent. A story counts as new if its facts differ from what we already hold. An
  old story passed around again is labeled with its original date.
- **Rising:** activity well above that topic's own baseline for the same weekday, seen in at least two
  *unlike* places, such as a news outlet and Wikipedia. One noisy platform is not a trend. A topic needs
  14 days of history before we say anything.
- **Odd:** a serious claim with one source, accounts that conflict, a quiet edit to a published story,
  or coverage that stopped without an ending. Described in words, without implying wrongdoing.

Each appears as a story in the feed where it earns a place. None gets its own tab.

## 7. v1

**First working release:** source packs, OPML and add-by-URL; RSS/Atom/JSON Feed, article extraction
and one public community adapter; extraction, grouping,
summaries with checks, claims, figures (timeline, line, bars, map); an endless feed with reasons; the
story sheet; search, save, Ask, Go deeper and Listen; preferences; Scout and the
diary; two switchable visual directions; phone pairing; setup, doctor,
backup, restore and export.

**Extensions after the first working release:** remaining public source adapters, logged-out browser
harvesting, HTTP speech and external research search. Keep the provider seams real from the first
release. Support a few figure types and preserve source language; translation comes later.

**Shallow at first:** Scout begins with citations, communities and feed discovery. Tuner begins with
interests only, and adds bounded experiments once there are a few months of history.

**Later, designed for now:** music, books, films and TV as a second domain (`architecture.md` §4). Checked
2026-12-29: ListenBrainz, Open Library, TVmaze and Wikidata answered without an account. MusicBrainz was busy
when tried, and TMDB needs a key.

**Later:** newsletters, podcasts through transcripts, translation, support-your-sources notes, native vector index if measurements call for one.

### Release checklist

- [ ] The local profile and R00 receipt in [the build plan](build/README.md) pass
- [ ] Both interface directions pass the same budget and accessibility checks; publish physical-phone results separately when available
- [ ] A month of simulated time with crashes, dead sources and no model; reading never fails
- [ ] Zero critical failures on the applicable annotated corpus; record sample sizes and model-route status separately
- [ ] No wrong merge in the story fixtures
- [ ] Hostile content and network suites pass
- [ ] Installed on a clean machine from the README alone, and restored from backup

After release, share the comparison and offer an optional 14-day reading review.

## 8. Roadmap

The [build queue](build/README.md) is the authoritative order and definition of done.
Foundations lead to the reading path; then complete evidence, listening, model evaluation,
bounded learning and discovery. The visual study ships inside the app as two modes on one
implementation. Neither stage nor release waits for a personal choice. Post-release work
widens coverage and stress-tests the seams before adding a new domain.

## 9. Open questions

**To settle by measurement:**

1. Frontend: start with server-rendered HTML and small native scripts. Compare the two modes
   over 500 stories in the same browser profile. Only compare stacks if the baseline misses a budget.
2. Embedding model, on story-grouping accuracy, CPU time and size.
3. Model per task, on groundedness first and speed second.
4. Pool shares and significance weights, on hand-ranked days.
5. How deep the feed stays good, and how much evergreen material that needs.
6. When SQLite vectors stop being enough. Switch if search p95 passes 100 ms.

## 10. Risks

| Risk | Answer |
|---|---|
| Built for months, never used | Get the local reading path in front of the owner early; keep the full release checklist |
| Looks generic | Two distinct editorial modes, the same realistic fixture day and a side-by-side comparison |
| Confident errors | Quote first, write little, check, admit gaps |
| Sources close, as Reddit did | Many small open sources; adapters are cheap to replace |
| Agents add complexity | `AGENTS.md`, few dependencies, removal counts as progress |
| It becomes another compulsion | Quality floor at any depth, no urgency, no reaction to glances, and longer sessions without more value treated as a fault |
| Self-improvement drifts | Fixed limits, a control, an untouched yardstick, undo (`learning.md`) |
| Something private reaches the public repo | Personal data stays in the data folder; scanner; invented readers in tests |
