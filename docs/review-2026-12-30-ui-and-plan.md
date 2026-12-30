# Second review and strict next-work plan — 2026-12-30

Status: planning only. Nothing built in this pass. The `rainbow-keep-going`
nudge stays paused. `ORIGINAL-BRIEF.md` is verbatim and is the North Star;
this document does not override it. Where this plan changes a packet, it
says so explicitly. No packet is marked `done` on the strength of this
document: every packet below needs fresh, recorded evidence against its
full acceptance criteria before `status.tsv` changes.

Read this file first in a new session, then `docs/build/status.tsv`,
`docs/build/work.md`, and only the spec sections named for the packet
being built. Do not build from older `docs/review-*.md` files; they are
history.

## North Star restated (check every change against this)

From `ORIGINAL-BRIEF.md`, in the owner's words: a personal news system on
a local network, for the owner only, so he can keep up with world, US, AI
and tech news and other topics he cares about. Platforms are rejected
because they control what he sees and are incentivized by engagement, not
by what is best for people. So Rainbow must:

- reward reader time, never engagement or time spent;
- show major events first, independent of taste;
- have no ads, no tracking, no dark patterns;
- let the reader see what Rainbow thinks, why, and change it;
- be his, locally, with sources and prompts he can configure himself.

A change that cannot be traced to one of these, or to a packet's
acceptance criteria, does not ship. A change that weakens the fetch
guard, access rules, grounding checks or privacy limits to pass a test
is forbidden (see `AGENTS.md`).

## Quality bar (strict, applies to every phase below)

1. **Acceptance is the whole packet, not one test.** A packet is `done`
   only when every bullet of its acceptance criteria in
   `docs/build/work.md` has recorded evidence: a named test, a live
   observation (command + output), or a screenshot, in the packet's
   `status.tsv` row. A helper test, a `contains` assertion on source
   text, or a unit test for a seam that is not wired live is not
   evidence. If evidence is partial, the packet stays `doing` and the
   row says what is missing.
2. **Freshness of evidence.** Evidence older than the last change to the
   packet's code does not count. Re-run it after the change.
3. **Live, not just fixture.** Fixture tests prove shape; live runs
   against the real starter pack (or a documented substitute) prove
   behaviour. Both are required where the packet touches ingest, UI or
   models.
4. **No regressions to a gate.** `cargo fmt --all --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, and `python3 scripts/validate_build.py`
   must pass before any commit. One commit per phase (or per packet
   within a phase), with `git diff --staged` checked first: the repo is
   public, no personal data, hostnames, secrets or copyrighted articles.
5. **Backup before mutation of the live DB.** Any migration or data
   repair against `data/rainbow.sqlite3` starts with a verified backup
   (`rainbow backup` + restore check on a copy). Never `pkill` blindly;
   restarting the live server evicts the agent's own model session is
   not a concern here, but a dead server while the owner reads is.
6. **Owner decisions are not invented.** Where this plan needs a
   decision (TTS install, TLS), the packet waits and says so. Do not
   install system packages or download large files without saying what,
   from where, and how big.
7. **UI work is checked in all four combinations** (Reading/Index ×
   light/dark) at desktop and mobile widths, on a frozen fixture day,
   before any UI packet closes. Screenshots go in the repo or a
   documented location with the commit that claims them; "looks fine"
   is not evidence.

## Second review: what the UI actually does today (verified 2026-12-30)

Code references are to `crates/rainbow-cli/src/main.rs` at commit
`61aaf4c`. The audit in `docs/review-2026-12-30-audit.md` found the
data/HTTP defects; this pass is the reading experience.

### 1. Dark-mode buttons are unreadable — confirmed by calculation

`CSS` sets `--accent: #e0a85e` in dark mode and `button, a.btn` uses
`background: var(--accent); color: #fff` in both themes. Measured
contrast of white on `#e0a85e` is **2.11:1** — far below WCAG 2.2 AA
(4.5:1 for normal text, and the target in `docs/ui.md` §13 is 7:1 for
body text). The accent against the dark background is 8.62:1, which is
fine for a link or border, but as a filled button with white text it
fails. The light theme (`#7a4a1f` on white, 7.43:1) passes. Fix
direction: in dark mode use a dark foreground on the accent
(`#171512` on `#e0a85e` is 8.62:1) or a darker accent with white text;
either way the rule is: **every text/background pair in both themes
must be measured and recorded, not eyeballed.** The same check applies
to `--mut` (`#a89e8f` on `#171512` is 6.9:1 — passes AA but not the
7:1 target; on card `#221f1c` it is 6.21:1, so muted text on cards
currently fails the stated target). Focus outline uses `var(--accent)`,
so the dark focus ring is a pale yellow on a near-black page — visible,
but re-measure after any palette change and keep a distinct focus
treatment that does not depend on accent alone.

### 2. There is no full story — only a feed description, once

- `parse_feed` builds `body` only from what the feed already contains:
  `content:encoded` / `content` / `description` / `summary` (RSS/Atom)
  or `content_html` / `content_text` / `summary` (JSON Feed), then
  `strip_tags` and a hard 8000-character cap. There is **no article
  fetch**: the linked article is never retrieved, so most feeds that
  only carry a 2–3 sentence description give the reader exactly that.
- `insert_story` falls back to the first 280 characters of `body` when
  no `summary` exists, and `card()` shows only that summary.
- `/story/{id}` renders the whole `body` as a **single `<p>`** of
  escaped text: no paragraphs, no headings, no byline, no published
  date, no image, no link back to the source article, no "same event,
  other sources" section. It is one undifferentiated block.
- Feed cards are one template (`card()`) for Reading and Index; the
  difference is CSS hiding `.lede` and `.why` in Index. No images,
  no video, no feedback controls, no "more/less like this". The
  `assets_html` / figures / timeline code exists but is not wired from
  the feed and has no media pipeline behind it (X02).

So the owner's complaint is accurate: he gets a brief summary, never a
full story, and never sees multiple sources compared.

### 3. Multiple sources are never compared

There is no event clustering anywhere: no `event_id`, no grouping by
event, no "also reported by". Dedup is by URL only. `why()` is a
per-story string ("significance n/100 ... N independent source(s)
recorded" — and `independent` is hardcoded to 1 at parse time, so the
count is always 1). `feed_order` sorts by significance then published
time, so the same event appears as several near-duplicate cards in a
row, and a reader cannot tell corroboration from repetition. I04/I05
acceptance ("same/different event", "uncertain independence is not
corroboration") is not met by any live behaviour.

### 4. New content does not show up — the seal is permanent

`serve()` is a bare accept loop: no poller, no scheduler, no ingest
trigger. Ingest is manual CLI only. Worse, the feed handler seals
page 1 on first delivery with `INSERT OR IGNORE INTO sealed_pages`
and never re-seals. So once page 1 is delivered, **new stories never
appear on page 1** — they only surface if the reader manually ingests
and then uses `?anchor=` or guesses a page number. This is the direct
cause of "I'm not seeing new content showing up". The seal concept
(I06) is right — delivered pages must not change under a reader — but
its implementation has no freshness path: new content must appear on
a *new* delivery (new page sequence / "since you were last here",
per `docs/ui.md` §12), never by mutating a sealed page.

### 5. Spacing and layout are minimal

`main` is 760px with 1rem padding; cards are flat boxes with 1rem
padding and `margin-bottom: 1rem`; the header is a single flex row of
links and two bare `<select>`s; there is no running margin, no
hierarchy between lead and briefs, no typographic distinction between
Reading and Index beyond hidden elements, and no keyboard operation
beyond tabbing (no `j`/`k`/`Enter`/`Esc`/`s`/`l`/`a`/`/`/`?` from
`docs/ui.md` §13, no story sheet — `/story/{id}` is a full page load,
not a sheet, and closing returns via a plain "Feed" link, losing
position and focus). Performance budgets in `docs/ui.md` §9 (10 ms
server feed page, 100 ms story sheet, 500-story checks) have no
measurements behind them.

### 6. Ask, listening, sources/settings (from the first audit, confirmed)

Ask returns the first sentence of the top keyword match plus up to two
unrelated runners-up as citations. Listening is browser
`speechSynthesis` only. `/sources` and `/settings` return 404. `/saved`
returns HTTP status `10` (invalid). These stay as recorded in the
first audit; this plan orders their fixes.

## The plan (in order; do not skip ahead)

Each phase has a gate. A phase is not "done" until its gate passes and
its packets' `status.tsv` rows carry fresh evidence. If a phase's
gate fails, stop and fix it; do not paper over it with a later phase.

### Phase 0 — Freeze and document (this pass)

- [x] Second review written (this file).
- [ ] Commit the first audit, reopened `status.tsv`, and this plan
      together, after the owner has seen them.
- [ ] No code changes. No packet status changes beyond what the first
      audit already made.

Gate: the three documents are committed; `scripts/validate_build.py`
passes.

### Phase 1 — Fetch safety (I01) — gate before everything else

Nothing else ships until this lands, because every later phase fetches.

1. Disable curl redirects (`-L` off). Fetch hop-by-hop: on a 3xx,
   take the `Location`, run `check_url` on it (same policy, including
   DNS resolution check), and follow manually. Cap hops at 3.
2. Same hop-by-hop handling in `fetch_conditional`, including for the
   validators: conditional headers go on every hop.
3. Tests: public URL redirecting to `127.0.0.1` / a private IP is
   blocked and logged; a legitimate 2-hop public redirect succeeds;
   too many hops fails closed; byte/time limits still enforced per hop.
4. Redaction: error messages and logs never echo credentials or full
   sensitive URLs (existing policy — extend the redirect test to check
   it).

Gate: I01 acceptance (redirects, blocked address classes, byte
limits, delays, redaction; one policy interface for all callers) with
tests + a live run against a local redirect fixture. Then I01 may
close.

### Phase 2 — Data flow: migrations, 304, FTS, revisions (W03, I03, I04, I05)

Backup the live DB first (verified restore on a copy), then:

1. **Migrations (W03).** Audit `open_db`/`migrate` against the schema
   in code: `pairings`, `jobs`, `preferences`, `diary`, `candidates`
   must land in a fresh DB *and* in the existing live DB, with the
   pre-migration backup preserved on failure and a reader still usable
   under writes. Test: migrate a fixture DB from the previous version
   and a fresh DB; both end with identical table sets. Gate: live DB
   has all tables (verify with `sqlite3` query, recorded).
2. **Conditional fetch (I03).** `fetch_conditional` must capture
   `ETag` / `Last-Modified` from response headers (use `curl -D` to a
   header file, parsed per hop), store them via
   `record_source_health`, and honor 304. `last_status` must record
   real outcomes (`ok`, `not-modified`, `error: …`), never `0`.
   Gate: re-ingest the starter pack twice against the live server;
   second run is all 304s or genuine changes, with per-source health
   visible. Record the run.
3. **FTS (I03/U02).** Fix `stories_fts` maintenance: insert on create,
   delete-then-insert (or proper external-content update) on revision.
   Gate: `MATCH 'president'` returns the rows a LIKE scan finds
   (reproduce the first audit's check); a revised story's old text
   no longer matches.
4. **Revisions (I04).** Revise only when the body actually changes
   (today `insert_story` bumps `revision` and archives a snapshot on
   every re-ingest of the same URL, even unchanged). Gate: unchanged
   re-ingest leaves `revision` and `story_revisions` untouched;
   changed body creates exactly one immutable prior snapshot, marks
   `corrected`, and `why`/correction notice reflect it. Syndication
   (same title, different URL) stays separate; same URL revises.
5. **Freshness (I05, UI §12).** Add a poller: `serve` spawns a
   background ingest loop on a configurable interval (default
   documented, e.g. 15 minutes; `ingest.interval_secs` config key,
   validated like other keys). Sealed pages stay immutable, but a new
   delivery sequence starts when new stories land; the feed shows a
   "Since you were last here" entry point (UI §12) rather than silently
   reordering page 1. Gate: ingest a new story while the server runs,
   reload page 1 in a fresh session, and see it via the documented
   freshness path, with a previously delivered page unchanged (test
   both). This fixes the owner's "no new content" complaint.
6. **Significance/diversity (I05).** Only after 1–5: keep major events
   leading independent of taste, do not admit low-quality filler when
   diversity is insufficient, and make `why()` honest (no hardcoded
   `independent = 1` — compute corroboration from clustering in
   Phase 3; until then, `why()` must not claim a source count it does
   not know).

Gate: the two-run starter-pack re-ingest, FTS check, revision check,
freshness check, and migration check all recorded. W03, I03, I04, I05
close only on that evidence.

### Phase 3 — Access and state (I07, X01, U02, U01-status bug)

1. Fix the `10`/`20` status bug: `respond` must only ever be called
   with real statuses (200, 303, 404, 405, 500); add a route-table
   test that hits every documented route and asserts a valid status
   line. `/saved` must work.
2. Add a CSP header to HTML responses; Origin/Host checks stay.
   Document the LAN bind (`0.0.0.0:8181`) as a deliberate exception for
   phone access, with the loopback default preserved in the CLI
   default. Do not restrict the live server to loopback.
3. Pairing (X01): decide with the owner — local self-signed TLS
   option, or defer X01 explicitly with a recorded reason. Pairing
   tables land via Phase 2 migrations first.
4. Search/saved/Why/feedback (U02): FTS per Phase 2; saved IDs stable
   and idempotent; feedback events write to the diary and are
   keyboard accessible; snippets are safe (escaped, no markup).

Gate: route-table test, CSP present on every HTML response, `/saved`
loads, search returns FTS results, feedback lands in `diary`.

### Phase 4 — The reading experience (U01, U03, E02) — the UI work

This is the largest phase and the one the owner asked for. Two
genuinely different layouts, a full story, multi-source comparison,
and spacing that serves reading. Design against the frozen fixture
day from `docs/ui.md` §14 (grave news, long name, missing image,
dull day of briefs, a correction).

1. **Contrast and tokens first.** Define light and dark token sets
   (background, foreground, muted, card, line, accent, accent-text,
   focus). Measure and record every text/background pair in both
   themes (target 7:1 for body text, 4.5:1 minimum for large/UI text).
   Dark buttons: dark text on `#e0a85e` or a re-chosen accent — never
   white on `#e0a85e`. Fix `--mut` on cards to reach 7:1 or label it
   large-only. Focus ring distinct from accent.
2. **Two layouts, one component set.** Reading: prose-first, one
   story at a time, generous space, lede and Why visible, full-width
   images when present. Index: dense, scannable, running margin on
   wide screens, source/significance at a glance, smaller insets.
   Same stories, same order, same actions, same semantic markup;
   difference is presentation classes and tokens only. No second app,
   no fork, no rainbow motifs or colour-coded viewpoints (UI §2).
   The switch lives in Appearance (not in the reading path), is stored
   independently of theme, preserves story/position/focus, and
   applies before first paint (the head script already does this —
   keep it and test it).
3. **Full story.** `/story/{id}` (and the story sheet, below) must
   render the story as paragraphs (split stored text into paragraphs,
   preserve headings where the source gave them), with byline/source,
   published date, revision/correction state, a link to the source
   article, and — once article fetching exists (see 4) — the article
   body, not just the feed description. When only a description
   exists, say so plainly ("Publisher description only — open the
   source for the full text") instead of pretending it is the story.
4. **Article fetch (bounded, guarded).** Opt-in per source or global
   config; uses the Phase 1 fetch policy; bounded size/time; extracts
   main text conservatively (reuse the I02 sanitizer); never stores
   executable markup; failures fall back to the feed description and
   record the failure. Gate: a fixture article fetch produces clean
   multi-paragraph text; a blocked/oversized article falls back
   cleanly.
5. **Multi-source comparison.** Cluster stories about the same event
   (conservative: same normalized title/URL-similarity threshold
   tuned on W06 fixtures; ambiguous pairs stay separate, per I04).
   Feed shows one card per event with corroboration ("reported by 3
   independent sources"); the story view shows the other sources'
   versions side by side or in a linked list, each with its own
   revision state. `why()` reports the real corroboration count and
   the reason for position. Gate: W06 same/different-event fixtures
   cluster correctly; a live re-ingest of the starter pack shows at
   least one real multi-source event, or the absence is recorded with
   the threshold evidence.
6. **Story sheet and keyboard.** Opening a story from the feed uses
   an in-page sheet (dialog semantics, focus moves in, `Esc` returns
   focus to the originating card, native back works); direct
   `/story/{id}` still works for deep links. Implement `j`/`k`
   navigate, `Enter` open, `Esc` back, `s` save, `l` listen, `a`
   ask, `/` search, `?` help (UI §13). Touch targets ≥ 44 px. Text
   scales to 200% without breakage.
7. **Spacing and hierarchy.** Lead story gets more room; briefs are
   tighter; consistent vertical rhythm (one spacing scale, not
   ad-hoc paddings). Both layouts checked for a 500-story fixture
   (no dropped-frame regression beyond UI §9 budgets, recorded).
8. **Ask (E02).** Bounded read-only gathering over passages from the
   clustered sources; answer or abstain; citations pinned to
   revision and validated by the existing evidence validator. No
   first-sentence fallback presented as an answer.

Gate: screenshots of Reading and Index × light and dark at desktop
and mobile widths on the frozen fixture day; anchor/focus-after-close
and native-back tests; 500-story test; contrast table recorded;
cluster test on W06 fixtures; Ask abstains on an unanswerable fixture
question and answers with validated citations on an answerable one.
U01, U03, E02 close only on that evidence.

### Phase 5 — Listening and media (E03, X02) — needs an owner decision

- E03: owner decides whether to install a TTS program (state what,
  from where, how big first — `espeak-ng` or `piper`). Until then
  E03 stays open on evidence, not code. With a TTS binary: real
  offline audio smoke, ordered segments, stop/resume, cache
  partitioned by voice/version/settings, range playback.
- X02: one licensed fixture clip, re-encoded locally, tap-to-play
  (no autoplay, no hotlinking), fixed dimensions, attribution,
  accessible controls; link-to-publisher fallback if no clip can be
  served.

Gate: a recorded offline smoke (audio file produced, played back
through `/media/` with range requests) for E03; a served fixture
clip for X02.

### Phase 6 — Learning, evaluation, release (L01–L04, M03, M04, X03, X04, R00)

Only after Phases 2–4, because learning and evaluation depend on the
migrated DB, real ingest, and a real reading path.

1. L01: preferences/diary wired against the migrated DB; explicit
   preferences dominate sparse behaviour; skipping is not a signal;
   reset clears learned state; versioned decisions undo without
   erasing explicit changes.
2. L02: scout candidates against the migrated DB; provenance, budgets,
   state transitions; no login, no arbitrary code, no automatic
   browser enablement; user-added sources preserved.
3. L03: at least one production public community adapter; bounded
   breadth; no false trend from one noisy platform.
4. L04: simulated month, scheduled backup/drill, low-disk stops
   writes before reads, sanitized OPML/JSON export.
5. M03/M04: one live eval run against llama-swap (local only,
   `max_tokens` 2048) with warm/cold separation, failures counted,
   resource skip tested; promotion/rollback demonstrated or the route
   stays unchanged.
6. X03: complete reindex-before-swap demonstrated.
7. X04/R00: release receipt re-issued from a clean temp home using a
   release artifact (not the debug monolith), with install/run/
   restore, real provider results or separately marked gaps, scenario
   checks and measured budgets.

Gate: each packet's acceptance evidence, fresh, in `status.tsv`.
R00 closes last, from a clean temp home.

## Explicitly deferred

- R03: physical phone hardware (blocked; owner feedback welcome).
- R01 child packets (real proxy-backed navigation), R04 real
  integrations: after R00, when wanted.
- Any ranking, prompt or threshold change without an evaluation
  result and a `docs/decisions.md` entry.
- Installing TTS or any other system package: only on owner decision.

## How a future session resumes

1. Read this file, then `docs/build/status.tsv` and
   `docs/build/handoff.md`.
2. Find the first phase whose gate is not recorded as passed.
3. Build only that phase's packets, in the listed order.
4. Run the full check suite, record evidence in `status.tsv`, commit
   per packet, update `docs/build/handoff.md` with what changed, what
   was checked, and what was not.
5. If a gate fails, stop and fix it. Do not mark anything `done` to
   keep moving.
