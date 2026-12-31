# Evaluation: the gravity classifier (2026-12-31)

Question: can a small, transparent, deterministic lexical classifier bucket
stories as `grave` / `neutral` / `light` well enough for the adjacency rule
(docs/philosophy.md §Adjacency: grave stories never touch light ones, no more
than two grave in a row), without a model call on the read path?

Method: hand-checked fixtures. Every headline below was checked one by one
against the classifier's rules; the fixtures are pinned as unit tests in
`crates/rainbow-core/src/lib.rs` (`t77_gravity_*`). Nothing is wired: the
classifier is not called from the read path, gravity never removes a story
and never changes significance, and the `feature.gravity` flag stays off by
default until the owner decides (T94). This is the frozen evaluation the
standing rule requires before any ranking change is wired or defaulted.

## Design

`pub fn gravity(title: &str, topic: &str) -> Gravity` in rainbow-core:

- One middle bucket. The philosophy names four (`grave`, `serious`,
  `neutral`, `light`); the task card chooses one middle bucket (`Neutral`)
  for v1 to stay small. A `serious` bucket can be split out later without
  changing any pinned fixture.
- Order: grave > light > neutral.
- Whole-token matches only, no substrings: "deathly" never fires on "death",
  "gameplay" never fires on "game". A small inflection set covers the
  plurals and past tenses headlines actually use (death/deaths/died,
  earthquake(s), flood(s), wildfire(s), funeral(s), game(s)/gaming, ...).
- Lexical sets (from the task card):
  - grave: death, killed, earthquake, war, massacre, suicide, funeral,
    crash, disaster, flood, wildfire, ceasefire (paired), missing.
  - light: sports, game, festival, recipe, cute, pet, comedy, trailer,
    album, celebrity, meme.
- The topic is a weak fallback signal: it is scanned only when the title
  carries no lexical trigger, grave before light. A title trigger always
  wins.

## Curated exceptions (in code, checked before the lexical pass)

1. **Game context.** A headline with a `game`/`games`/`gaming` token never
   classifies grave. In game coverage, "crash", "disaster", "missing" and
   even "death" describe the game (a crash loop, a death-toll-of-cancelled-
   projects post), not a casualty event. This is the acceptance case "no
   false `grave` on game".
   Trade-off, recorded: a military "war game" headline lands Neutral, not
   Grave. The adjacency rule only reorders and never removes, so the worst
   case is that a grave story loses its grave-adjacency protection, not that
   it disappears. The reverse error (a game review flanked by war stories)
   is the one the card prioritises against.
2. **Ceasefire pairing.** "ceasefire" is grave only when paired with a
   casualty word (dead, death, killed, casualty, casualties, wounded,
   injured, missing). "Ceasefire holds as talks continue" stays Neutral.
   The "death toll" nuance: the phrase counts as casualty context through
   "death" ("ceasefire signed as the death toll is counted" is grave), while
   a bare "toll" (booth, morning toll) is never a trigger.

## Frozen fixtures (hand-checked 2026-12-31)

Starter corpus — the 11 unique headlines of `seed()` in rainbow-cli
(clearly-labelled synthetic fixtures), pinned as-is:

| headline | topic | bucket | why |
| --- | --- | --- | --- |
| Moon landing anniversary prompts new look at lunar samples | science | neutral | no trigger |
| City unveils quieter bus fleet after neighbourhood trial | world | neutral | "quieter" is not "cute" |
| River festival draws record crowds | world | light | "festival" |
| Mathematicians close in on a stubborn prime conjecture | math | neutral | no trigger |
| Astronomers spot a fast-moving object near the Sun | astronomy | neutral | no trigger |
| Schools trial longer reading periods instead of extra homework | education | neutral | no trigger |
| Correction: earlier bus story overstated savings | world | neutral | no trigger |
| Local orchestra opens free community rehearsals | culture | neutral | no trigger |
| New telescope image shows a spiral galaxy in unusual detail | astronomy | neutral | no trigger |
| Le marche du matin attire des habitants | world | neutral | no English trigger (see limits) |
| Harvest report: grain yields above forecast | world | neutral | no trigger |

Curated exception 1 (game context):

| headline | bucket | why |
| --- | --- | --- |
| Games industry layoffs mark a rough quarter | light | game token, no grave trigger |
| This indie game's crash loop is a disaster | light | crash/disaster describe the game |
| How game studios count the death toll of cancelled projects | light | death suppressed by game rule |
| Speedrunners chase records in a brutal gaming marathon | light | gaming token |

Curated exception 2 (ceasefire pairing, death toll nuance):

| headline | bucket | why |
| --- | --- | --- |
| Ceasefire holds as aid convoys reach the coast | neutral | ceasefire unpaired |
| Ceasefire after clashes: 300 killed in a week | grave | killed (and paired) |
| Ceasefire signed as the death toll is counted | grave | death toll = casualty context |
| Toll booth cameras start Monday | neutral | bare "toll" never fires |

Hard grave triggers and substring traps:

| headline | bucket | why |
| --- | --- | --- |
| Earthquake death toll climbs past 1,200 | grave | earthquake + death |
| Wildfire forces evacuations across the valley | grave | wildfire |
| Missing hiker found safe after 60 hours | grave | missing (card lists it) |
| Funeral held for the teacher who died saving students | grave | funeral + died |
| A deathly calm settles over the valley | neutral | "deathly" is not "death" |

Topic fallback:

| headline | topic | bucket | why |
| --- | --- | --- | --- |
| Weekend roundup: scores and fixes | sports | light | topic fires only on a trigger-free title |
| Peace talks resume | world | neutral | topic not in any set |
| Peace talks resume | conflict | neutral | topic not in any set |
| Weekly wrap | war sports | grave | grave before light in the fallback |

Known limitation, pinned not fixed:

| headline | bucket | why |
| --- | --- | --- |
| Box office death toll for superhero sequels | grave | figurative death toll outside game coverage still fires |

That last row is a false grave today. It is pinned so the behaviour is
visible and owned: the curated exception list is the hand-tuning point if
such a headline ever reaches the feed. A future rule could require "death
toll" to co-occur with an event word; not added now to keep v1 small.

## Known limits (recorded, not fixed)

- **Franchise titles with a grave word and no game token** ("Gears of War
  review") classify grave: the game rule needs a game/games/gaming token.
  Add a specific phrase exception only if one reaches the owner's feed.
- **English-only lexicon.** The French corpus fixture passes by absence of
  triggers, not by understanding. Non-English grave words are not covered.
- **Figurative death toll** outside game coverage (see pinned limitation).
- **Small inflection set.** Unusual inflections ("casualties" is covered,
  "bloodshed" is not) fall through to neutral. Transparent by design.

## Wiring status

- `feature.gravity` is registered (experiments.md row, `EXPERIMENTS` entry
  in scripts/experiment_run.py, `feature_enabled` accepts it since T63).
  Default off; T78 wires the adjacency pass behind it.
- Gravity is never used to remove stories or change significance (card
  constraint). It feeds ordering only, per philosophy.
- No default changes here. Before any default flip, the rules in
  docs/build/experiments.md require this evaluation plus a decisions.md
  entry (T94 territory).

## T78: the adjacency pass

When the flag is on, `gravity_adjacent` (rainbow-cli main.rs) runs after
the existing sort and diversity pass, on the first 40 stories only
(`GRAVITY_WINDOW`):

- Rule 1: no grave immediately adjacent to light.
- Rule 2: at most two grave in a row.
- Each fix is one adjacent swap (position i with i+1, both inside the
  window), accepted only when it removes the violation and creates no new
  one among the positions involved. A story is never removed; nothing
  moves across the window boundary. Deterministic: fixed left-to-right
  scan, no randomness, no model.

Applied surfaces (flag on):

- The main feed, via visit sealing: `unseen_ordering_with_moves`
  (visit.rs) runs the pass on the final composed order, so the sealed
  visit proves both rules even where the seen tail fills the window.
  Recomposition stays consistent because `unseen_ids` seals the same
  order it compares against.
- Topic browse (`topic_feed_html`, render.rs), so a topic page keeps its
  "same learned order as the feed" promise.
- The story page's `why()` recomputes the current order (the card keeps
  the move map local) and appends one plain sentence when the story
  moved: with `feature.gravity` off the story page pays nothing extra and
  no sentence appears.

Not applied: `rainbow ranking compare` and the benchmarks (diagnostics
stay preference-pure), search (relevance, not flow).

The frozen sentences (appended to `why()`, in order of the fix that
triggered them):

- "Moved down one place so it would not follow a report of deaths."
  (a light story that followed a grave one moves down)
- "Moved down one place so grave news would not sit beside light news."
  (a grave story below a light one moves down)
- "Moved down one place so grave news does not run three deep." (the
  third grave of a run moves down)
- "Moved up one place so grave and light news would not sit beside each
  other." (the story that fills the gap, grave-light fixes)
- "Moved up one place so the grave run stays at two." (the story that
  fills the gap, run fixes)

Known limits, pinned in `t78_gravity_adjacency_edges`:

- The pass reduces violations; it does not promise elimination. A
  grave-light-grave opener keeps one survivor: the first swap is rejected
  (it would trade one violation for another) and a rejected swap is not
  revisited, so the head pair survives. Pinned as expected behaviour.
- A run longer than three graves at the window head can keep a violation
  for the same reason.
- A lone grave beside a lone light (no third story) is unfixable by an
  adjacent swap and is left alone.
- A violation at the last in-window pair whose fix would move a story
  across the boundary is left alone; the pass never examines position 40+.

Frozen fixture: `t78_gravity_adjacency_frozen_fixture` builds the exact
40-story layout (four independent violations: light-after-grave, a
three-grave run, grave-after-light, light-after-grave near the edge),
runs the pass, and proves both rules hold afterwards, the id multiset is
untouched, all eight move sentences are the frozen ones, and a second
pass changes nothing (idempotent). The HTTP-level proof is
`t78_gravity_flag_orders_feed_and_explains_moves`: with the flag on the
sealed feed and the topic page separate the trio and both moved pages
explain the move; with it off the baseline order and no sentences appear
anywhere.

Experiment run 2026-12-31 against the live seed (1700+ stories): A and B
are identical on /feed, /feed?page=2 and /topics. Two findings, both
recorded:

- The harness copied the owner's sealed visit into both throwaway homes,
  which masks every ordering experiment (both sides replay one frozen
  order). `copy_seed_db` now clears `feed_visit` in the copy so each
  variant seals a fresh composition; read/seen state stays, so the fresh
  seal still honours it. This makes all experiments fairer, not just
  gravity.
- With fresh visits, the live unseen head (first 40) carries zero
  violations — its gravity sequence is 37 neutral with single graves and
  one two-grave run — so the pass is a no-op on today's head and A/B
  cannot diverge there. The rules are proven by the frozen fixture and
  the integration test; the live experiment shows the flag is safe and
  invisible until the head actually holds a grave-light adjacency or a
  three-grave run.

Update (T79, same day): a second harness bug was found while wiring
`forms` — `parse_config` prefixes a key with the section header it sits
under, and the generated base config ends inside `[scheduler]`, so the
appended bare `feature.gravity = "on"` became `scheduler.feature.gravity`
and was dropped as unknown. The flag never reached the server, so the run
above (and the earlier forms run) compared two flag-off servers. The
harness now groups bare `feature.*` lines under an explicit `[feature]`
section (`render_variant_config`). Gravity was re-run with the corrected
harness — B's config verifiably carries `gravity = "on"` — and A/B are
still identical on /feed, /feed?page=2 and /topics, confirming the
zero-violations finding above under real flag delivery.

## What would change this decision

- The owner rejects a pinned fixture (the corpus table is the taste record;
  edits go through the exception list, and the table is re-frozen).
- A real-feed headline shows a new false-grave or false-light pattern worth
  an exception; the exception list grows by exactly one documented rule.
- T78's adjacency pass measurement shows grave-adjacency protection failing
  often enough that the `serious` split or a topic-aware rule is needed.