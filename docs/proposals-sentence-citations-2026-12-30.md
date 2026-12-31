# Proposal: sentence-level citations for gists and coverage notes (2026-12-30)

Status: data layer implemented (rollout tasks 1-4, 2026-12-31); rendering and
interaction (task 5) await owner review of the open product questions below.
Old rows and the read path are untouched, so the columns stay dormant until
task 5 lands. Read `docs/ui.md` ("Each sentence of a
summary can be pressed to show the passage that supports it") and the S02/S03
decision entries in `docs/decisions.md` first.

## Current state

- `story_summaries` and `story_comparisons` store a plain-text `body`, the
  producing `model` (`extractive` or a model name), and an aggregate
  `citations` JSON array validated at exact offsets:
  `{story_id, revision, start, end, excerpt, checked}`.
- `gist_html` renders `body` as one paragraph and all citations in one
  "Passages it rests on" `<details>` list. `comparison_html` renders one `<li>`
  per body line with the same aggregate list.
- There is no binding between a displayed sentence and the passage(s) that
  support it. A reader can see the evidence, but cannot press a sentence to
  see which passage backs it.
- Citations are pinned to the stored story revision; a correction bumps the
  revision and the old gist/comparison stops rendering.

## Goal

Each sentence of a gist (and each comparison line) can be pressed to reveal
the exact stored passage(s) that support it, without losing the existing
aggregate fallback, without changing model prompts or ranking, and without
breaking old rows.

## Proposed data shape (additive, backward compatible)

Add one nullable/default-empty TEXT column to each of `story_summaries` and
`story_comparisons`:

```sql
ALTER TABLE story_summaries  ADD COLUMN sentence_citations TEXT NOT NULL DEFAULT '[]';
ALTER TABLE story_comparisons ADD COLUMN sentence_citations TEXT NOT NULL DEFAULT '[]';
```

`SCHEMA` gets the same columns for new databases. Existing databases get them
through an idempotent `add_asset_columns`-style helper in `rainbow-store`
(`PRAGMA table_info`, `ALTER TABLE` only when missing), called from both
migrate branches. This does not require a `SCHEMA_VERSION` bump because no
existing table is rewritten; the migration test creates an old table without
the column and asserts the default `'[]'` on existing rows (same pattern as
`x02_asset_alt_column_is_added_to_an_old_db`).

`sentence_citations` is a JSON array parallel to the rendered sentences:

```json
[
  {"sentence": "The council approved the measure 7-2.", "citation_ids": [0]},
  {"sentence": "It takes effect in January.", "citation_ids": [1]},
  {"sentence": "No timeline was given for the review.", "citation_ids": []}
]
```

- `citation_ids` are indices into the existing `citations` array for this row.
- `sentence` is the exact displayed sentence (so rendering never has to guess
  sentence boundaries or re-split model text differently).
- Empty `citation_ids` means the sentence is not pressable (no confident
  support); it still renders as normal text.
- Older rows have `[]`, so rendering falls back to today's single-paragraph
  body plus aggregate "Passages it rests on" panel. No data rewrite needed.

## Generation changes (write path only; no model prompt changes)

1. **Extractive gists** (`extractive_gist`): each selected sentence already
   comes from a validated `EvidencePassage`. Emit `sentence_citations` with
   one entry per selected sentence and the matching citation index. This is
   exact and needs no new validation.
2. **Model gists** (`generate_summary`): `guard_summary_sentences` returns the
   kept sentences. For each sentence, choose support only when unambiguous:
   - collect validated citations whose `excerpt` shares the sentence's quoted
     span or the largest number of content keywords; require a clear minimum
     (e.g. >=2 shared content terms or a verbatim quote/number match);
   - otherwise `citation_ids: []` (honest absence, never a guess).
   - Keep the existing number/quote guard unchanged.
3. **Extractive comparisons** (S03): each per-source line already maps to that
   source's validated passage; bind each line to its citation index.
4. **Model comparisons**: lines are guarded against the combined stored texts;
   map each line to the cluster member whose stored text contains its quote or
   dominant shared terms; leave empty when ambiguous.
5. **Corrected revisions**: existing revision pinning already hides stale rows;
   sentence citations live on the same row and follow the same lifecycle.

No model call is added on the read path. No prompt changes are needed for
this proposal; if a prompt is later asked to output citations inline, that is a
separate evaluation + decision entry.

## Rendering and interaction

- **Gist**: when `sentence_citations` is non-empty, render the body as a
  sequence of sentence buttons/text:
  `<p class="gist-body"><button class="gist-sent" data-cite="0" aria-expanded="false">Sentence.</button> ...</p>`
  Pressing a sentence toggles an inline evidence block below/next to it
  showing the linked passage(s) (blockquote linking to the publisher) and
  updates `aria-expanded`. Non-pressable sentences render as plain text.
  Keyboard: buttons are native, focusable, and Enter/Space work.
- **Comparison**: same treatment per line (or per sentence inside a line);
  the evidence block links to the cluster member's `/story/<id>` page.
- **Fallback**: if `sentence_citations` is empty or any `citation_id` is out of
  range, render the current paragraph + aggregate `<details>` exactly as today.
  Validate indices at render time; never emit a link to a missing passage.
- **Sheet parity**: `/api/story` already returns `gist_html` and
  `comparison_html`; because rendering happens server-side, the story sheet
  gets the same sentence controls without duplicating logic in `ui.js`.
- **CSS**: sentence buttons look like inline text until hover/focus, with a
  subtle underline/accent and a visible focus ring; revealed evidence uses the
  existing blockquote/credit styles. No inline styles or scripts (CSP stays
  unchanged).
- **CSP/privacy**: excerpts are escaped and link only to the publisher or the
  local story page; no new origins.

## Tests and verification plan

1. Store: idempotent migration adds both columns to an old DB, old rows keep
   `'[]'`; SCHEMA-on-new-DB has the columns; migrate twice is safe.
2. Extractive gist: sentence_citations length matches selected sentences and
   every citation id is in range with validated offsets.
3. Model gist guard: a kept sentence with no confident support gets `[]`; a
   quote/number match binds the right citation; unknown/out-of-range ids are
   dropped at render.
4. Extractive/model comparison mapping: each line binds to its source's
   citation or stays empty.
5. HTML: non-empty mapping renders pressable buttons with `aria-expanded` and
   follow-on evidence; empty mapping renders the old paragraph/details
   unchanged; escaped text and no missing/duplicate element ids.
6. E2E temp home: seed a summary with sentence citations, load `/story/<id>`
   and `/api/story`, verify the sheet and page both contain the sentence
   controls and supporting passage; bump the revision and verify neither the
   stale gist nor its controls render.
7. Browser check: press a sentence with keyboard and click; evidence toggles;
   contrast/reduced-motion respected; mobile 390px has no overflow.

## Rollout and rollback

Suggested small tasks, each with the usual gates:

1. Schema columns + migration test.
2. Extractive gist mapping + render fallback + tests.
3. Model gist mapping with conservative support rule + tests.
4. Comparison mapping (extractive first, then model) + tests.
5. CSS/JS toggle (small delegated handler in `ui.js` or native `<details>`
   per sentence if we prefer zero JS), browser check, docs update.

Rollback: rendering ignores `sentence_citations` and uses the old aggregate
panel; the column can stay dormant. No data loss, no prompt changes.

## Open product questions

- Interaction taste: inline reveal under the sentence vs a fixed panel vs
  opening the passage in the story sheet; needs a light/dark screenshot review
  before wiring.
- Whether pressing a sentence should also scroll/highlight the matching
  paragraph in the prose below.
- Whether to add a subtle marker for sentences that have support, or keep the
  text visually identical until pressed.
