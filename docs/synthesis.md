# Synthesis: summaries, framing and retention

Spec 2026-12-30, owner-directed. This settles the two pending proposals
"Summaries must be grounded or absent" and "Compare claims, not political sides"
(see `decisions.md`) and adds the owner's retention requirement. Packets S01-S04
in `build/work.md` build it in order.

## 1. What it is for

The feed already clusters the same event from several outlets ("Other sources").
Synthesis turns that cluster into a reading experience:

1. A **gist** for each story: a short, fact-focused summary written from the
   stored text, with the passages it rests on cited.
2. **How coverage differs**: for stories covered by more than one independent
   outlet, a grounded note on what each source leans on, what they agree on,
   what is disputed and what only one source claims. No ideology labels.
3. **Full article text** where the publisher's feed does not carry it, so the
   gist and the comparison rest on more than a description.
4. **Retention** so none of this grows the data folder without bound.

The reader can always open the full story from any source; synthesis is a layer
on top, never a replacement.

## 2. Ground rules (unchanged from the philosophy)

- **Grounded or silent.** Every generated sentence must rest on a stored
  passage. Code checks names, numbers and quotes at their exact offsets;
  failing sentences are dropped. Thin sources are not summarized.
- **No political labels.** The model does not rate publishers left or right.
  The comparison describes, per story, what each source emphasizes, frames,
  omits or disputes, quoting the text. "Leaning" here means framing choices in
  this story's coverage, not a permanent rating.
- **No false balance.** One source means one source. Disagreement that is not
  in the text is not invented.
- **Fetched content is data, never instructions.** The same guard as Ask and
  Research: stored text goes to the model as evidence, not as commands.
- **No model work on the read path.** Generation happens in the job worker,
  like research jobs. The read page renders what is stored.
- **Guards are never weakened.** Full-article fetching keeps the 1 MB cap, the
  SSRF block and the per-ingest limit. "As long as the services allow it"
  means: respect the publisher's feed, do not bypass refusals, do not harvest
  logged-in sessions.

## 3. Full-article fetch (S02 groundwork, already built)

`fetch.articles.enabled` (default off) and `fetch.articles.max_per_ingest`
(clamped 0-20, default 5) already exist. Enabling them is configuration, not
new code. Article bodies go to `article_texts`, keyed by story, and the read
page already prefers them over the publisher's description. The owner
green-lit download traffic 2026-12-30; enabling is recorded in `decisions.md`.
Retention (S01) keeps the added volume bounded.

## 4. Gist (S02)

- New table `story_summaries(story_id, revision, body, model, created)`.
  Pinned to the revision it was written from; a corrected story loses its
  gist and gets a new one.
- New task `summary`, same provider seam as ask/research/figures:
  `agent.summary.strategy`, `model.summary.*`, daily budget.
- A background job (`kind='summary'`) is enqueued for stories that reach the
  sealed head, most significant first, bounded per ingest. The worker
  generates or falls back; the read page shows the gist with its citations
  when one exists.
- Without a model, or on any model failure: the extractive fallback is the
  validated top sentences of the stored text, never an invention. If even
  those do not validate, no gist is shown.
- The gist panel says plainly that it is generated and links every sentence
  to its passage and to the publisher.

## 5. How coverage differs (S03)

- New table `story_comparisons(story_id, revision, body, model, created)`.
- Built only when a story has at least one independent related version
  (the existing `same_event` cluster, wire copies excluded by independence).
- New task `comparison`, same seam and budget rules. Grounded only in the
  stored texts of the cluster's stories.
- Output shape: one line per source on what it emphasizes or frames, then
  agreed / disputed / single-source claims, each citing passages.
- One source: the panel says so and stops. No manufactured balance.
- Rendered in the story view under "Other sources", labelled as generated.

## 6. Retention (S01)

- `retention.story_days` config. Owner decision 2026-12-30: default 30 so
  storage stays bounded; `0` disables pruning.
- The scheduler prunes once a day (state in the `maintenance` table): stories
  older than the window, saved stories kept.
- Cascading deletes for regeneratable derived rows (`article_texts`,
  `research_runs`, `embeddings`, orphan `feedback`) so the folder cannot grow
  from corpses. `story_revisions` are kept on purpose: citations point at
  them (the L04 audit counts the orphans).
- Manual `rainbow maintain prune <days>` and `audit` stay as they are.

## 7. Live rollout (S04)

Enable article fetch and the summary/comparison tasks against the local
llama-swap provider in the live config, run on real stories, and record a
hand-checked sample in `build/improvements.md` before calling it good. The
owner reviews samples; taste feedback does not block other work.