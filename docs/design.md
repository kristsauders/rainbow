# Rainbow design, v0.4

Status: main product choices agreed on 2026-12-29. Details marked `proposed` in `decisions.md` are open.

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
| World, US, AI and tech, education, math and science, astronomy | Topic packs, all editable | Each topic has at least 3 healthy sources |
| What people are doing, sharing and thinking about | Open communities and Wikipedia attention (§4) | Conversation stories in the fixture day |
| Truly new things, trends and anomalies | §6 | Labeled fixtures |
| Compare perspectives on the same thing | Claims agreed, disputed, or from one source | Claim fixtures; human-scored sample |
| Unbelievably, instantly fast | Pages composed ahead; reading only reads | Budgets in `ui.md` §9 |
| Not think about navigating | One feed, no tabs | He finds everything in the first session, unaided |
| Just scroll or swipe | One endless feed; swipe between open stories | Gesture tests on a real phone |
| Photos and videos | Pictures lead when they are the story; video plays only when tapped | Fixture day |
| Custom diagrams | Typed figures, drawn by our code from sourced data | Every value has a passage |
| Fuller story and research | Story sheet and Go deeper | Research evaluation |
| Read out loud | A story, or the feed from here on | Speech starts within 1 s when the voice is loaded |
| Ask deeper questions | Ask, grounded in evidence | Citation and refusal tests |
| Back without losing my place | Exact position, across reloads and devices | Pixel and focus test |
| Track what I engage with, for my benefit | §5, dwell capped, no time-spent goal | Simulated reader tests |
| Improves over time (and, he added, by itself) | Scout and Tuner, within bounds, with a diary and undo | Simulated readers and a fake web |
| Runs here, moves easily | One binary, one folder | Restore on a clean machine |
| Different agents and endpoints | Ordered candidates per task | Provider conformance tests |
| Nothing hardcoded, good defaults | Works with no model at all | `init` on an empty container |
| Sets itself up and maintains itself | `init`, `doctor`, nightly care, restore drill | Simulated month |
| Beautiful, not a random blog | `ui.md`, including the taste gate | The owner says so |
| Each subsystem a work of art | Small crates, pure cores, few dependencies | Review against `CONTRIBUTING.md` |
| End to end early, no shortcuts | Milestone 1 crosses every seam | Roadmap §8 |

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

Packs ship as editable data files with a note on why each source is included. The owner approves them.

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
| Essential | whatever qualifies, at the top; at most 10 items a day | significance |
| Yours | most of the feed | expected value to him |
| Discovery | at least 10%, spread throughout | novelty and distance from his usual reading |

**Expected value** combines interest, usefulness, how much it would teach him, quality and freshness,
weighed against the time it takes. At least 10% is long or demanding work, so short items cannot crowd
out depth (`learning.md` §1).

**Going deeper.** Fresh stories come first. Then come things that keep, each still above the quality
floor. A major event that breaks mid-visit enters the next page he has not reached.

**Significance** is a weighted sum of visible parts: independent sources, number of countries covering
it, scale of effect stated in the reporting, and whether it changes something lasting. A model may
estimate the last two, with a quoted reason. Interest is **not** an input. If nothing qualifies, nothing
leads. A quiet day is allowed to be quiet.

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

**Then arrange.** Fill each page under limits: no topic over 35%, no source over 15%, no repeats in the
same feed, at least five topics when available. Next apply the rhythm and adjacency rules. Same inputs give
the same page. Every entry stores its pool, its parts and any move, and Why this? is written from
those by template, not by a model.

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

**In:** source packs, OPML and add-by-URL; the kinds in `architecture.md` §6; extraction, grouping,
summaries with checks, claims, figures (timeline, line, bars, map); an endless feed with reasons; the
story sheet; search, save, Ask, Go deeper and Listen; preferences; Scout and the
diary; pairing a phone; setup, doctor,
backup, restore and export.

**Shallow in v1, with a real seam:** `browser` (off by default), speech (Piper and one HTTP provider),
research search (one provider, off by default), figures (few types), languages (stories in other
languages are kept and labeled; translation comes later).

**Shallow at first:** Scout begins with citations, communities and feed discovery. Tuner begins with
interests only, and adds bounded experiments once there are a few months of history.

**Later, designed for now:** music, books, films and TV as a second domain (`architecture.md` §4). Checked
2026-12-29: ListenBrainz, Open Library, TVmaze and Wikidata answered without an account. MusicBrainz was busy
when tried, and TMDB needs a key.

**Later:** newsletters, podcasts through transcripts, translation, support-your-sources notes, native vector index if measurements call for one.

### Release checklist

- [ ] Every row of §2 passes
- [ ] All `ui.md` §9 budgets met on the named desktop and phone
- [ ] A month of simulated time with crashes, dead sources and no model; reading never fails
- [ ] No ungrounded number, name or quote in 200 reviewed summaries
- [ ] No wrong merge in the story fixtures
- [ ] Hostile content and network suites pass
- [ ] Installed on a clean machine from the README alone, and restored from backup
- [ ] The owner has used it daily for 14 days and would miss it

## 8. Roadmap

Numbered milestones run end to end and are usable. D and F come before milestone 1, because no interface
code is written until the look is chosen.

- **D. Design study** (agreed, but not yet; do it when the owner says). The fixture day as static pages with real type, on phone and desktop, in
  light and dark. Two or three genuinely different directions. *Done when the owner picks one.*
- **F. Frontend decision.** Build the chosen feed and sheet in each candidate stack and measure.
  *Done when one meets the budgets.*
- **0. Foundations.** Config, store, jobs, backup, secret scanner, hostile test server, fixtures. *Done when killing it
  at random loses nothing.* **This is next**, after a task breakdown.
- **1. A thin whole.** Ten real sources, simple grouping, publisher descriptions, an endless feed, story
  sheet, basic Ask, Listen and Why. Every seam is crossed. *Done when he reads it each morning.*
- **2. Trustworthy.** Checked summaries, robust story grouping, revisions and corrections, model policy.
- **3. Understanding.** Significance, claims, rising and odd, figures, preferences.
- **4. Depth.** Research, continuous listening, Scout running on its own, more source kinds, phone pairing polish.
- **5. Endurance.** Simulated month, clean-machine install, first Tuner experiments from real use.
- **After v1.** Broad, creative exploration of sources and APIs. Then music, books, films and TV.

## 9. Open questions

**For the owner:** see the proposed entries in `decisions.md`.

**To settle by measurement:**

1. Frontend: plain TypeScript on web platform features, Svelte, HTMX with small scripts, or Rust/WASM.
   Test 500 stories deep on a real phone, with exact return.
2. Embedding model, on story-grouping accuracy, CPU time and size.
3. Model per task, on groundedness first and speed second.
4. Pool shares and significance weights, on hand-ranked days.
5. How deep the feed stays good, and how much evergreen material that needs.
6. When SQLite vectors stop being enough. Switch if search p95 passes 100 ms.

## 10. Risks

| Risk | Answer |
|---|---|
| Built for months, never used | Milestone 1 is a daily habit or we stop and rethink |
| Looks generic | Design study first; the taste gate |
| Confident errors | Quote first, write little, check, admit gaps |
| Sources close, as Reddit did | Many small open sources; adapters are cheap to replace |
| Agents add complexity | `AGENTS.md`, few dependencies, removal counts as progress |
| It becomes another compulsion | Quality floor at any depth, no urgency, no reaction to glances, and longer sessions without more value treated as a fault |
| Self-improvement drifts | Fixed limits, a control, an untouched yardstick, undo (`learning.md`) |
| Something private reaches the public repo | Personal data stays in the data folder; scanner; invented readers in tests |
