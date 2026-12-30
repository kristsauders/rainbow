# Audit 2026-12-30: packet claims vs acceptance criteria

Status: planning only. Nothing built in this pass. The `rainbow-keep-going`
nudge stays paused. `ORIGINAL-BRIEF.md` is unchanged.

## Verdict

The prior claim of 39 of 40 packets done is withdrawn. `cargo test --workspace`
passes (75 tests, all in `crates/rainbow-cli/src/main.rs`; the other 13 crates
are 1-2 line skeletons) and the live server answers 200 on
`http://<lan-ip>:8181/` (173 stories, 11 sources). But most "done"
claims cite a single unit test that checks a helper or searches code text,
not the packet's acceptance evidence against live behavior. Twenty packets
are reopened in `status.tsv` (set to `doing`); R03 stays `blocked` (no phone).

## Confirmed defects (reproduced 2026-12-30, live DB / live server)

- **`/saved` is broken.** The handler calls `respond(stream, 10, ...)`; `respond`
  maps unknown statuses to reason "Error", so curl reports "Unsupported HTTP/1
  subversion" and the page never loads. POST errors use status `20` too.
- **FTS is dead.** `stories_fts MATCH 'president'` returns 0 rows while a LIKE
  scan finds 12. The FTS insert (line ~397) is not maintaining the external-
  content index on updates/re-ingest. Search silently falls back to LIKE.
- **Fetch SSRF guard does not cover redirects.** `check_url` runs once, then
  `curl -L --max-redirs 3` follows redirects unchecked. A public URL can
  redirect to 127.0.0.1 / private IPs. This violates I01's "redirects" evidence.
- **Conditional fetch never sends stored validators back.** `fetch_conditional`
  returns `Fresh(body, "", "")` (empty etag/last_modified), so 304s can only
  occur if curl reuses something it does not. `sources` rows all show
  `last_status = '0'`, `revision > 1` count is 0 in the live DB, and the
  summary's earlier audit found 7 of 11 sources failing on re-ingest with
  page one unchanged. I03/I04 evidence is not met.
- **Migrations never reached the live DB.** `pairings`, `jobs`, `preferences`,
  `diary`, `candidates` exist in code but not in `data/rainbow.sqlite3`.
  Pairing, worker leases, learning and scout state therefore cannot work
  against the running server. (W03/W05, X01, L01, L02.)
- **No `/sources` or `/settings` routes** (404). Source onboarding, health and
  preferences are CLI-only; X04's "source onboarding" via the UI is unmet.
- **Ask is extractive first-sentence only.** `ask()` scores keyword overlap,
  returns the best story's first sentence, plus up to two unrelated runners-up
  as citations. No bounded read-only tool gathering, no revision-safe
  multi-passage answer. E02/E06 evidence unmet (tests assert shape, not quality).
- **Listening is browser `speechSynthesis` only.** No TTS binary, no cache
  files, no range playback. E03's "real offline audio smoke" was never run
  and cannot be without a TTS install (needs owner approval).
- **Feed cards are one template.** `card()` is identical for Reading and
  Index; only CSS hides `.lede`/`.why`. No images, no video, no
  feedback/more-less controls in the feed. U01/U03 "two selectable interface
  directions", media and feedback evidence unmet. Screenshots exist but the
  required emulation/accessibility checks were not done.
- **No CSP header** in `respond()`; X01 has no TLS, so authenticated HTTPS
  pairing cannot be tested. I07's "local-only default" is also contradicted
  by the running bind (`0.0.0.0:8181`, required for phone access; keep it,
  but record it as a deliberate LAN exception, not a loopback default).
- **M03/M04 admit it in their own evidence:** warm/cold separation and
  resource skip "are implementation details not tested"; promotion was never
  run against a live endpoint.
- **X02:** `cmd_media` needs ffmpeg; no licensed fixture clip was ever
  served through `/media/`. **X03:** embeddings exist in the live DB, but no
  complete reindex-before-swap was demonstrated. **X04/R00:** `smoke_clean.sh`
  is the only evidence and it runs against the monolith, not a release
  artifact with local assets and built-in prompts.

## What is genuinely solid

Foundations seams (typed IDs, clock, config validation/redaction, backup
verify-fails-closed, W06 fixture corpus), fetch policy for the first URL,
evidence offset validation, provider local-only policy with atomic budget
claims, eval manifest determinism and role scorers, R01 browser policy
(opt-in, allow-list, proxy required, no fallback) and R02 experiment guards
(missing data leaves policy unchanged). These packets stay `done` in
`status.tsv`, with their limits noted above where relevant.

## Next work, in order (do not build until approved)

1. **Fetch safety (I01).** Disable curl redirects; fetch hop-by-hop, re-run
   `check_url` on every `Location`, cap hops. Add a redirect-to-private test.
   Gate: no other packet ships until this lands.
2. **Data flow (W03, I03, I04, I05).** Ship the missing migrations into the
   live DB (with backup first); make `fetch_conditional` capture and store
   etag/last-modified from response headers and honor 304; fix FTS
   maintenance on insert/update; make re-ingest actually change revisions
   only when the body changes; record real per-source health. Gate: re-ingest
   the starter pack twice; second run is all 304s or real changes, page one
   reflects genuine updates only.
3. **Access and state (I07, X01, U02).** Fix the `10`/`20` status bug and
   add a route-table test (every documented route returns a valid status).
   Add CSP. Keep the LAN bind for phone access; document it. Pairing needs
   HTTPS: add a local self-signed TLS option or defer X01 explicitly.
4. **Reading path (U01, U03, E02).** Design study: two genuinely different
   layouts sharing stories/order/actions (Reading = prose-first with lede and
   Why; Index = dense scannable rows with source/significance at a glance),
   both light/dark, anchor preserved on switch, keyboard-operable story
   sheet, feedback (more/less) controls wired to the existing diary. Ask:
   bounded read-only gathering over passages, answer-or-abstain, citations
   pinned to revision. Gate: desktop/mobile screenshots, light/dark, both
   layouts, plus a 500-story fixture run.
5. **Listening and media (E03, X02).** Owner decision needed first: install
   `espeak-ng` or `piper` (size/source to be stated) for a real offline
   smoke; until then E03 stays open on evidence, not code. X02: one licensed
   fixture clip, re-encoded, tap-to-play, link fallback.
6. **Learning and evaluation (L01-L04, M03, M04, X03, X04, R00).** Only after
   2-4: wire diary/preferences/candidates against the migrated DB, a real
   community adapter, one live eval run against llama-swap with warm/cold
   separation, then a release receipt re-issued from a clean temp home.

## Out of scope until the above

R03 (phone hardware), further R01 child packets (real proxy-backed
navigation), R04 real integrations, any ranking/prompt/threshold change
without an evaluation result and a `docs/decisions.md` entry.
