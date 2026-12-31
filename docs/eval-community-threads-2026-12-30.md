# Evaluation: community-thread quality guard (J2)

Date: 2026-12-30. Snapshot: live store, 2,096 stories. Community sources:
Hacker News (100 stories, `news.ycombinator.com/rss`) and Lemmy.world (207,
`lemmy.world/feeds/all.xml`). Lobsters is in the starter pack but not yet in
the live roster.

## What the data shows

- **Question-form items**: 11 of 307 (3.6%). All 11 hand-checked: every one
  is a discussion thread or prompt, not a news item — "Ask HN: Which Linux
  distros are your favs?", "What was your reddit-related breaking point?",
  "What Are Humans Worth in a Post-AI World?", "Who gets the moon's radio
  spectrum?". 7 from HN, 4 from Lemmy.
- **Link-only HN posts**: all 100 HN stories have an 8-char body (title +
  link, no text). They score significance 0 and the feed never surfaces
  sig-0 stories (`feed_order` drops them), so they are invisible to the
  reader; storage is bounded by retention (30 days).
- **Lemmy micro-posts and commentary**: bodies 57-220 chars ("I'm seeing
  double", "Scary future if it becomes reality"). Some score sig 45-70 and
  do surface in the feed head ("Ex-CIA officer drops a bomb...", "Rubio
  'much crazier than most people realize'..."). That is a significance-scorer
  quality problem, not an ingest-shape problem; it belongs to the blocked
  owner decision on scorer direction and is noted there, not fixed here.

## Rules considered

1. **R1 — skip question-form items from forum feeds at ingest** (recommended).
   Scope: hosts `news.ycombinator.com`, `lemmy.world`, `lobste.rs` (true
   forums). Slashdot and Kottke stay out of the set: their question-form
   headlines can be genuine article titles. News sites are never touched, so
   France24-style question headlines ("Why Trump can't expect...?") survive.
   Effect on snapshot: 11 items never stored; all verified threads. Existing
   rows age out via retention; no destructive deletion.
2. **R2 — skip link-only community posts (rejected).** Would drop ~100 HN
   stories, effectively retiring the source, and would remove the
   thin-article-fetch promotion path that could one day resolve a link into
   a real article. The items are already invisible (sig 0) and retention
   bounds storage; there is no reader benefit, only loss.
3. **R3 — demote community commentary in ranking (out of scope).** This is a
   ranking change and needs the owner's significance-scorer decision. The
   Lemmy commentary-at-sig-60 finding is recorded for that decision.

## Decision

Implement R1 only: a deterministic ingest filter `is_forum_thread(source_url,
title)` with a per-feed warning count, mirroring the G2 collapse guard. No
ranking, prompt or threshold change. See `docs/decisions.md`.