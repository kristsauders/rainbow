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
  Default off; A and B are identical until T78 (adjacency ordering) wires
  the classifier behind the flag.
- Gravity is never used to remove stories or change significance (card
  constraint). It feeds ordering only, per philosophy.
- No default changes here. Before any default flip, the rules in
  docs/build/experiments.md require this evaluation plus a decisions.md
  entry (T94 territory).

## What would change this decision

- The owner rejects a pinned fixture (the corpus table is the taste record;
  edits go through the exception list, and the table is re-frozen).
- A real-feed headline shows a new false-grave or false-light pattern worth
  an exception; the exception list grows by exactly one documented rule.
- T78's adjacency pass measurement shows grave-adjacency protection failing
  often enough that the `serious` split or a topic-aware rule is needed.