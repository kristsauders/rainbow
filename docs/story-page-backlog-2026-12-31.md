# Story-page idea backlog (F13, 2026-12-31)

Explored against the shipped page (gist → comparison → quotes → timeline →
prose → figures → other sources → background → actions → tucked tools) and
the stored data we already have: `reads(story_id, revision)`, `feed_visit`
(frozen visit order), `story_revisions` (immutable prior bodies), the
extractive figures panel, topic pages. For each idea: value, risk, grounding
rule, eval/test plan, verdict. Promoted ideas become packets F14–F16.

## Rejected or already covered

- **One-line TL;DR above the title.** The deck (cleaned summary) already sits
  above the byline and the gist panel carries the grounded brief. A second
  summary line above the headline repeats what is two taps away and makes the
  page louder, not clearer. **Reject.**
- **Source tone labels (report/analysis/opinion).** Any label is a model
  judgement; without an evaluation it pretends certainty, and mislabelled
  tone is worse than no label. The comparison panel already shows framing
  differences from stored text without naming them. **Reject** (revisit only
  with an eval, like every prompt change).
- **Entity/topic chips linking to topic pages.** The kicker already links the
  topic; entity chips need NER we do not have and would add a model task with
  no grounded payoff. **Reject.**
- **Compact "key numbers" strip.** The figures panel already renders verified
  figure sentences with their source; a second strip would duplicate it.
  **Reject** as duplicate; if figures ever feel buried, restyle the panel,
  do not add a section.
- **Original link as a secondary action.** Outbound attribution is the trust
  contract: the reader should always see where the text came from and be able
  to go there. Demoting it weakens the one link we never fabricate. **Reject.**
- **"What we still don't know."** Honest uncertainty is core, but the honest
  signals we have (single source, thin text) already render as the
  single-source comparison panel and abstentions. A dedicated section would
  either repeat them or invent questions. **Defer** until a grounded signal
  exists (e.g. stored research runs that abstained).

## Promoted

### F14. "What changed since you last read"

- **Value.** High for trust: corrections and re-fetched articles are the one
  place a reader returns to a story they have already read. We know they read
  it (`reads` carries the revision) and we hold the prior body
  (`story_revisions`). Showing the delta turns a re-visit into a trust moment
  instead of a mystery.
- **Design.** Only when `reads.revision < story.revision` and a stored prior
  body exists: a compact "What changed" section above the prose listing added
  and removed sentences. Deterministic sentence diff over the two stored
  bodies; every line verbatim from stored text. No model, no summary.
- **Risk.** Diff noise on wire-copy churn; bounded by only rendering when the
  reader has actually read the older revision, and by listing sentences, not
  characters. Long bodies: cap at a few lines with a link to the preserved
  versions (already disclosed).
- **Grounding.** Stored text only; the diff is presentation, not generation.
- **Eval/test.** Unit: diff boundaries (additions, removals, no-change hides),
  unread hides, no-prior-body hides. E2E: revised story after a read shows the
  section; same story unrevised hides it.

### F15. "Read next" from the frozen visit

- **Value.** Medium. The feed freezes a visit (S06); a reader who opens a
  story from it loses the thread of the visit. A single "Read next" link to
  the next unseen story in the same frozen order continues the visit on the
  story page without recomposing anything.
- **Design.** On the story page, look up the current `feed_visit` ids; if this
  story is in it, link the next id after it (skipping ids already read at
  their current revision). One link, no section, no ranking.
- **Risk.** Low. Must never recompose the visit (S06 rule); if the visit is
  gone or the story is not in it, render nothing.
- **Grounding.** None needed: navigation over stored, frozen ids.
- **Eval/test.** Unit: next-in-order selection, skip-read, absent-visit hides.
  E2E: seeded visit, open a member, the link points at the next unseen story;
  page order of the visit is unchanged by the read.

### F16. Reading time in the byline

- **Value.** Medium-low but free: one honest estimate ("4 min") next to the
  source and timestamp respects the reader's time, which is the page's whole
  promise. It is an estimate, labelled as such by shape alone (no "we think
  you will...").
- **Design.** Byline addition computed from the displayed body's word count at
  ~200 wpm, rounded to whole minutes; hidden under ~40 words (thin stories get
  no estimate).
- **Risk.** None grounded; the only failure mode is clutter on thin pages,
  handled by the word floor.
- **Grounding.** Deterministic; no text generated.
- **Eval/test.** Unit: word-count rounding, floor, hidden cases. Screenshot
  check in both themes (byline already carries source/time/revision).