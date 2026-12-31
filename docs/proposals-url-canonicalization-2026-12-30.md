# Proposal: URL canonicalization for dedupe comparison (2026-12-30)

Status: proposal + decision only; identity is not touched. Implement only
under a follow-up packet after the decision entry below.

## Current state

- Story identity is the exact stored URL: `stories.url` is unique,
  `insert_story` revises only the same exact URL, and the Chalkbeat
  decision (`docs/decisions.md`, 2026-12-30) fixed that identity comes
  from the feed-declared link and never from content links.
- `collapse_feed_items` dedupes within one feed by exact link.
  `dedupe_versions` merges across stories by the title-token rule plus
  cached model SAME verdicts keyed by exact URL pairs.
- Live store, 2026-12-30: 2,193 stories, 48 of them carry tracking
  parameters (`utm_*`, `fbclid`, ...). Normalizing every URL (strip
  tracking params, strip trailing slash, lowercase scheme/host) and
  regrouping today produces **zero** near-duplicate groups: the exposure
  is real (publishers do feed tracking URLs) but no collision has
  happened yet on this store.

## Problem

The same article can arrive with `?utm_source=...`, `?fbclid=...`, or a
trailing slash from different feeds or republications. Today each variant
is its own story row: extra rows, extra revisions, and the feed shows the
same article twice when two feeds disagree on the variant.

## Proposal

A pure function `canonical_compare_key(url) -> String` in
`rainbow-core`:

- lowercase scheme and host (case-insensitive per RFC 3986);
- strip the fragment;
- strip a trailing `/` from the path (never touch the path's case);
- drop query parameters whose name matches a fixed tracking list:
  `utm_*`, `fbclid`, `gclid`, `dclid`, `mc_eid`, `mc_cid`, `mkt_tok`,
  `igshid`, `twid`, `sgws`, `sgts`, `ncid`, `cmpid`, `itm_*`,
  `ref_src`, `_hsenc`, `_hsmi`, `__s`; keep every other parameter, in
  order, decoded-then-re-encoded (content parameters like `?page=`,
  `?print=`, `?amp` are never stripped);
- idempotent, total, and cheap (one parse + one rebuild).

Apply it to **comparison only**, never to stored URLs:

1. `collapse_feed_items` keys items by the canonical key (same feed, so
   publisher semantics are certain; this catches the common repeat).
2. `dedupe_versions` builds its kept-URL index and looks up by the
   canonical key, so a variant row is hidden behind its canonical twin
   on the read path.
3. `model_same_set` canonicalizes judgment pair keys at load time (it
   already reads the whole table), so verdicts made on a variant URL
   match the canonical pair. New judgment writes keep storing the exact
   URLs; no migration.

`insert_story` identity is unchanged: an exact-URL row is still the
revision target. A clean URL and a utm URL of the same article remain
two rows; the feed shows one.

## Risks

- **Two real URLs colliding.** Two genuinely different articles whose
  URLs differ only by a stripped tracking param or a trailing slash
  would merge in the feed. Mitigations: the list is tracking-only
  (content params survive), live evidence shows zero collisions today,
  and the pure-function tests pin the behaviour. If a collision ever
  shows up, the param can be removed from the list without a migration.
- **Trailing slash.** `/a` and `/a/` are the same resource on virtually
  all static news sites; feeds publish one form consistently per
  article. Accepted.
- **Verdict reuse.** A SAME verdict made on a variant pair now also
  matches the canonical pair. That is the intent (the verdict was about
  the two articles), but it widens what a cached verdict can hide; the
  H2 guards (no internal DIFFERENT, size cap) still apply.
- **Reads do not transfer.** Marking the hidden variant read does not
  mark the canonical row read (they are separate rows). Documented
  limitation; a merge/move follow-up would need an owner decision.

## Tests (for the implementation packet)

- Pure-function table: utm/fbclid/mkt_tok stripped, `page`/`print` kept,
  trailing slash stripped, host case folded, fragment dropped, param
  order preserved, idempotent, malformed URLs returned unchanged.
- `collapse_feed_items`: clean + utm variant of one link -> one kept,
  collapse count 1.
- `dedupe_versions`: two stories with canonical-equal URLs -> one in the
  feed.
- `model_same_set`: a judgment stored under a variant pair matches the
  canonical lookup.

## Decision

Recommended: adopt, comparison-only, with the scope and guards above.
Recorded in `docs/decisions.md` on 2026-12-30. Implementation is a
separate packet; identity migration (merging variant rows) is explicitly
out of scope and stays an owner decision.