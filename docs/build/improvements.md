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
