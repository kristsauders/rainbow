# Full review (2026-12-30, evening)

One pass over the whole system with a larger model, asked for by the owner.
Everything below was checked against the code and the live store at
`~/rainbow/data` (read-only) unless marked otherwise. Findings that were fixed
in this pass name the commit; everything else is a task in
`docs/build/overnight-tasks.md` Phase G.

## Headline finding: story identity was corrupt for Atom feeds with links in content

`parse_feed` took a story URL from the first `href="..."` in an entry when the
`<link>` element had no inner text (Atom uses `<link href="..."/>`). Chalkbeat's
feed puts a "search engines are changing" banner with a Google preferences link
at the top of every article body, so every Chalkbeat article was filed under
one of two `google.com/preferences` URLs:

- story 434 carried revision 1376 and story 439 revision 64: each ingest pass
  wrote up to 100 "revisions" of unrelated articles onto one row (all with the
  same `saved_at` second), each flagged `Corrected`;
- 1,438 revision rows held 8 MB of duplicated article text, half the database;
- the feed showed two permanent, wrongly titled Chalkbeat stories and lost
  every real Chalkbeat article.

Fixed in `e413aa5`: the URL now comes only from a real `<link>` element
(`rel="alternate"` first, then no-rel, http(s) only); content hrefs are never
used. Tests: `atom_entry_link_comes_from_the_link_element_not_content_hrefs`
and `atom_entry_link_prefers_alternate_then_plain_and_ignores_others`.
Verified in a temp home against the live Chalkbeat feed: 100 stories stored,
0 Google rows. Live store: the two bogus rows and their 1,438 revisions were
removed after a verified backup
(`backups/rainbow-20261230-205157-manual-atomfix.sqlite3`); the next ingest
stored 55 real Chalkbeat stories. Revision rows went 2,000 -> 562.

Lesson for the queue: identity keys deserve their own tests, and "revision
count per story" is a health signal worth surfacing (G1, G5).

## System

| Stage | State | Notes |
| --- | --- | --- |
| Fetch and parse | OK after `e413aa5` | 64 sources, all healthy at last check; conditional fetch works |
| Store and revision | Works, unbounded | every body change snapshots the full body forever (G1) |
| Clustering | Works, recall-limited | 208 unjudged same-event pairs in the top 250 (`docs/analysis-clustering-2026-12-30.md`) |
| Jobs | Works | worker drains 5 jobs every 2 s; failed jobs now record `done_at` |
| Gist / comparison / figures | Works | 20/20 sampled gists grounded; two comparison follow-ups (F10, F11) |
| Feed, visit, seen, read memory | Works | reload rotates, seen ranks down, infinite scroll verified in Chrome |
| Story page and sheet | Owner cleanup done | correction card and description notice removed (F1) |
| Retention, backup, drill | Works | daily timer active; revision table is the growth risk |

## Security

Checked: request parsing caps (8 KB lines, 100 headers, 1 MB body, 64
connections, 5 s read timeout), Host and Origin checks, cookie flags, pairing
(one-time, hashed, rate-limited), asset path checks, CSP, escaping, FTS query
quoting (terms are quoted and `"` stripped), redirect targets (all internal
and numeric), secret redaction, SSRF guards on ingest, media, article fetch
and source add.

Findings:

1. **Session token falls back to a guessable value.** `random_session_token`
   mixes clock, pid and a counter through SHA-256 when `/dev/urandom` is
   unavailable. Pairing should fail closed instead (G10).
2. **OPML import stores URLs without validation.** `install_opml` inserts
   whatever `xmlUrl` it finds; the SSRF check only happens later at fetch
   time. Harmless for SSRF, but a typo or junk URL becomes a permanently
   failing source. Validate at import (G12).
3. **No length caps on source fields.** Name, topic and URL are stored as
   sent (G12).
4. **Chunked request bodies are not rejected explicitly.** Only
   `Content-Length` is read; a chunked POST gets an empty body and a 400 from
   JSON parsing. Reject `Transfer-Encoding` up front and test the body cap
   (G9).
5. **HTML pages carry no Cache-Control.** The browser may show a stale visit
   on back navigation on a phone. Send `no-cache` on HTML (G11).
6. State-changing APIs stay open on the LAN (T06, owner decision). No change.

## Privacy

- `export-data` is sanitized (sources, saved ids, explicit preferences). No
  reading history leaves the machine.
- Backups contain reads, seen and preferences and live in the data folder
  with the database; file modes are user-only for the folder. Fine for a
  single-user machine; note it in README (G24 docs part).
- Model prompts contain stored article text and go to the loopback model
  only; remote endpoints are refused.
- Scheduler logs print counts, not URLs or queries. Health output has no
  personal data.
- Manual database copies from earlier sessions sit in the data root
  (`.bak-*`, `.pre-migration`, ~40 MB) and never expire; the scheduled script
  only prunes its own `rainbow-*.sqlite3` files (G25).

## Performance (5,000-story fixture, `scripts/perf_scale_check.sh`)

| Path | Median |
| --- | --- |
| first clean `/feed` | 100 ms |
| `/feed` steady | 30 ms |
| `/feed?page=2` | 1.3 ms |
| `/story/1` | 43 ms |
| in-process `unseen_stories` + dedupe | 24 ms |

The story page is slow for a avoidable reason: `related_versions` loads the
full bodies of every story (`load_stories_sorted`) and is called up to four
times per story page (`why_clustered`, `related_html`, `comparison_html`,
`/api/story` "others"). Search maps ids through the full store the same way.
`config_entries()` re-reads `config.toml` from disk on each of its 19 call
sites, some inside loops. All three are pure refactors with existing tests
(G6, G7, G8).

## Product and UX

Working well: reading flow (fresh head, seen ranking, infinite scroll with
retry), story sheet gestures, listening panel, sources page errors.

Gaps against `docs/ui.md` and the owner's "make stories our own" direction:

- "Since you were last here" and reading-position restore are specified but
  not built (G16, G17).
- First-run source packs exist only in the CLI; the web app has no welcome
  step (G30). Adding a source needs the feed URL; there is no feed
  autodiscovery helper (G29).
- Search returns one page of 20 with no "more" (G14).
- The feed has no day markers or "new since last visit" line (G15).
- There is no "mark as read without opening" action, though seen ranking
  already exists (G36).
- Story page direction: Phase F tasks (F2-F13).

## Code quality

- `main.rs` is 14,934 lines; about half is the inline test module. Splitting
  tests out, then routing, rendering, jobs, media and pairing into modules
  like `visit.rs` is the biggest readability win available (G19).
- `ui.js` is one 25 KB file with two lines over 1,500 characters
  (`readerHtml`, the keydown handler). Split into small files concatenated at
  build time, keeping one asset URL and the CSP (G20).
- Top-of-file `#[allow(unused_imports)]` blocks are stale (G21).
- No `unwrap`/`expect`/`panic` in production paths (checked this session).

## Operations

- Scheduler, worker, backup timer all active. WAL mode, busy timeout 5 s.
- No graceful shutdown: on restart, in-flight model calls are lost and their
  job leases sit "leased" for 60 s (G23).
- Health does not watch revision churn, database size, backup age or model
  reachability (G24).
- `story_revisions`, `cluster_judgments` and `listen_cache` have no cleanup
  path for rows whose story is gone except the retention cascade; judgments
  keyed by URL outlive their stories (G1, G26).

## Tests

243 tests pass (191 CLI unit, 2 extract, 41 HTTP e2e, 9 in other crates),
plus Chrome checks (`scripts/reading_flow_check.py`).

Missing: request cap tests (oversize body, chunked, header flood), parser
fuzz loops, corrected-story gist refresh, concurrency between scheduler and
manual ingest, a mechanical check that every prompt version has a decision
entry (G27, G38, G3, G9).
