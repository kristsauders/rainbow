# Proposal: the story page as our own brief (F4, 2026-12-30)

Status: proposal only. Do not implement until reviewed. This doc is meant to
be concrete enough that small agents can split it into follow-up tasks
(F4a–F4f below); every section names the existing machinery it reuses so the
split is mechanical.

## Why

Today's `/story/<id>` is the original, repackaged: kicker, headline, deck,
byline, then a wall of publisher prose with our panels (gist, comparison,
timeline) floating above it and four meta panels (feedback, why, ask, go
deeper) stacked below. The owner's read: the aggregate passages list confused
(readers open the original anyway — fixed by F3), and the page still leads
with someone else's article instead of our synthesis. The philosophy is a
grounded brief: what happened, why it matters, how coverage differs, what we
checked. The publisher text is evidence, not the product.

## Current page order (router.rs, story branch)

1. kicker (← Feed · topic)
2. `h1` title, deck, byline (source · when · revision N · badge)
3. correction notice, assets
4. `gist` panel (model timeline + summary prose + quiet line)
5. `comparison` panel ("How coverage differs")
6. standalone `timeline` (extractive; suppressed when a model summary exists)
7. `prose` (full publisher paragraphs)
8. figures, related ("Other sources")
9. reader actions (Open original / Save / Listen)
10. "Was this useful?" feedback panel + topic-weight buttons
11. `<details>` "Why this story?"
12. "Ask about this story" panel
13. "Go deeper" panel (research)

Problems: the synthesis (4–5) is a preface to the real content (7); the
publisher wall never gets cleaned; four stacked meta panels make the tail
heavy; nothing tells the reader how long this is or that it changed since
they last read it.

## Proposed skeleton

```
kicker · h1 · deck
byline + "2 min read" + [updated since you last read] chip   (deterministic)
┌ The short version ────────────────────────────────┐
│ one-line TL;DR (optional)                          │
│ 3 concise points, each a validated sentence        │
│ quiet grounding line (F3 style)                    │
└───────────────────────────────────────────────────┘
┌ What happened ────────────────────────────────────┐
│ the cleaned summary (existing gist body) as the   │
│ primary read; [Read the full original, cleaned]   │
│ disclosure holds the publisher paragraphs          │
└───────────────────────────────────────────────────┘
conditional sections, each rendered only with grounded content:
  Key numbers        (figures already extracted with offsets)
  Quotes             (deterministic verbatim quotes, F6)
  Timeline           (F2 model timeline; extractive fallback)
  Why it matters     (earlier feed background, F5; only when it exists)
  How coverage differs (S03 comparison)
  Other sources      (related versions)
  Earlier coverage   (F5 background links)
  What's still unknown (v2, eval-gated; parked in v1)
reader actions row: Open original · Save · Listen
footer tools (one <details>, tucked): feedback · why this story · ask · go deeper
```

Rules:

- A section with no grounded content renders nothing. The page never
  invents a heading to fill space.
- The publisher prose is never deleted: it moves into the "full original,
  cleaned" disclosure and stays one tap away; "Open original" stays primary.
- The sheet (mobile) must mirror the page order; `gist_html` and friends are
  shared already, so the reorder is mostly a router.rs template change.

## Grounding per section

| section | source of truth | guard |
| --- | --- | --- |
| short version | `extractive_gist` sentences (validated offsets) or `summary@2` model output | every point must pass `sentence_grounded`; ungrounded points dropped, section hidden if none |
| what happened | existing `story_summaries` body (model guarded, extractive fallback) | unchanged (S02/G3) |
| key numbers | `figures_html_for_story` (exact offsets) | each number links to the original |
| quotes | deterministic verbatim extraction (F6) | escaped, offset-validated against stored text |
| timeline | F2 model entries, grounded per entry | ungrounded entries dropped |
| why it matters / earlier coverage | older stored stories in the feed (F5) | deterministic: topic + significance + keyword overlap; no model |
| how coverage differs | S03 comparison | citations validated per source |
| what's still unknown | parked: needs an eval + decision (G29) before any prompt | — |

## Small ideas, ranked

1. **Reading time** (free, deterministic): readable word count / 200 wpm,
   "2 min read" in the byline. No grounding risk.
2. **Updated-since-you-last-read chip**: a revision bump with a stored prior
   version already leaves a preserved-version detail on the page (G3/e01);
   surface a chip in the byline instead of leaving it buried. Deterministic.
3. **One-line TL;DR**: the top validated extractive sentence as a single
   line above the three points; hidden when no sentence validates.
4. **Links to earlier stories in the feed**: that is F5; fold its output in
   as "Earlier coverage" rather than a separate idea.
5. **Questions the story leaves open**: only honest if derived from the text
   (e.g. comparison disagreements, or sentences the guard dropped for being
   unverifiable). Model-generated "open questions" would be invention;
   parked behind an eval.

## Footer tuck

Feedback, "Why this story?", Ask and Go deeper become one `<details
class="panel tools">` labelled "Reader tools" with the four as inner
headings, placed after the reader-actions row. Rationale: they are tools,
not content; stacking three panels under the article made the tail heavier
than the story. Save/Listen/Open original stay visible (they are actions).

## Follow-up split

- **F4a** skeleton reorder + footer tuck (no prompt change; router.rs
  template + CSS + page-structure tests; sheet parity).
- **F4b** reading time + updated-since chip (deterministic; unit + e2e).
- **F4c** "The short version" three points (needs a `brief@1` prompt or a
  reuse of `summary@2`; per G29 an eval + decision entry come first).
- **F4d** Key numbers + Quotes sections (deterministic; Quotes waits on F6).
- **F4e** Earlier coverage = F5 itself (already specced; no duplication).
- **F4f** What's still unknown (eval-gated; default parked).

## Risks

- The publisher wall becoming a disclosure is the one owner-visible bet in
  here; if review says no, F4a keeps the prose visible and only tucks the
  meta panels.
- Prompt budget: F4c is the only new model work; everything else is
  deterministic and free.
- Sheet parity: any reorder must land in both the page template and the
  sheet payload in the same packet, or the two modes diverge.