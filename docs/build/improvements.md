# Continuous-improvement backlog

Living backlog of improvements beyond the formal release registry
(`work.md` / `status.tsv`). Newest intent at the top of each section. Each
item is only "done" with the same closure evidence a packet needs: a fresh
self-review, the workspace gates, and an end-to-end check. Ranking, prompts
and thresholds are never changed here without an evaluation result and a
decision entry.

## Done

- 2026-12-30 Sources: added 9 verified RSS feeds to the starter pack (world,
  ai-tech, science, us, astronomy) and synced them into the live DB. Each was
  confirmed through the real ingest path, not just curl. Dropped arXiv math
  (1.6 MB body trips the 1 MB fetch guard). Starter pack is 28 sources.
  Commits 24a1071, 8f8be49, f54587b.
- 2026-12-30 E2E: 4 new real-socket HTTP tests (story view + 404, search
  matches/zero, Host enforcement, feedback API), then 3 more (topic-weight
  round-trip, sources/add SSRF guard, saved+trends). 11 e2e tests total.
  Commits cbe7793, 5e18bd0.
- 2026-12-30 Reliability: the live feed was down; restored it and made it
  persistent as a systemd user service (deploy/rainbow.service, Restart=always,
  enabled at boot) so it stays up except during deploys. Commit aa4fa33.
- 2026-12-30 UI fixes (owner-reported): story clicks did not open the read view
  at all — ui.js's click/save/listen/feedback handlers sat outside the IIFE that
  defines them, so every action threw ReferenceError. Wrapped the whole file in
  one scope. Also made the entire card tappable (the article carries
  open-sheet; inner buttons still win), so tapping a card body on a phone opens
  the story. Verified with headless Chrome CDP: title and body taps open the
  sheet, zero JS errors.
- 2026-12-30 UI: removed the "Newer stories" button (owner: out of place, ate
  first-screen space). A clean visit to /feed now recomposes the head once the
  refresh window passed and newer stories exist, so a plain reload picks up new
  content. Owner decision in decisions.md; architecture.md updated.
- 2026-12-30 Perf: static assets are content-versioned (?v=hash) and cached
  immutable, so repeat loads hit the browser cache and deploys land immediately.
  Favicon inlined as a data URI (no extra request, no 404). layout_script() read
  config twice per request; now once. /feed is ~1.9ms server-side.
- 2026-12-30 Tests: +3 (visit-refresh gating, asset versioning/favicon, e2e
  whole-card + cache headers). 132 total (120 unit + 12 e2e).
- 2026-12-30 E2E: +3 real-socket tests for the on-demand paths that had no
  HTTP coverage: ask (grounded extractive answer with validated citations,
  plus E02 abstain on weak multi-word matches), research (404 for unknown
  story, job queued, worker completes it, result served, "none" when never
  queued), and anchor resume (302 to the sealed page, page still holds the
  story, unknown anchor falls through). 135 total (120 unit + 15 e2e).
- 2026-12-30 Sources: added 4 verified culture feeds (Boing Boing, Longreads,
  Aeon, Colossal) after probing with the same guards the fetch layer uses
  (UA, 1 MB cap). Culture went from 1 story to 85; all four verified through
  the real ingest path (85 items in one run), each source reports ok. Reddit
  .rss is 404/blocked and Atlas Obscura 403s, so neither is included. Starter
  pack is now 34 sources; opml_roundtrip asserts the count and the culture
  topic.

## Open

- Thin topics: community (1 source) and math (1) still need more verified
  feeds that stay under the 1 MB fetch guard and fit the news model.
  Education was filled 2026-12-30 (added The Hechinger Report and BBC
  Education, both verified through the real ingest path; starter pack now 30).
  Acceptance: each candidate probed with curl AND re-fetched through the real
  ingest path in a temp home; only then added to the starter pack.
- T34 seam: the remaining main.rs bulk (HTTP handler, job queue, maintenance,
  rendering) needs a store/context seam before it can move into
  rainbow-server/rainbow-engine cleanly. Paused at a safe committed state
  (8 domain crates extracted, main.rs ~9.0k lines). See handoff.
- More e2e: topic-weight adjust, the sources/add SSRF guard, saved+trends
  and feedback were added 2026-12-30 (11 e2e tests). Still uncovered:
  settings POST, anchor resume after restart, and the ask/research API
  paths (they fall back to extractive without a provider).
- UI polish: header grouping and spacing are taste-sensitive; the card already
  dedupes metadata and the design study ships. Any change needs light/dark
  screenshots and owner taste feedback before it is called an improvement.
