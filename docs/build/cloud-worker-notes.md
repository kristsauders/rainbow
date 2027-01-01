# Cloud worker notes

Progress log and claim table for the cloud plan
([`cloud-plan.md`](cloud-plan.md), cards in
[`cloud-work.md`](cloud-work.md), status in
[`cloud-status.tsv`](cloud-status.tsv), nudge prompt in
[`cloud-nudge-prompt.md`](cloud-nudge-prompt.md)).

## Rules for workers

- Claim the lowest-ID eligible `queued` task whose prerequisites are `done`.
  Write the claim in the table below **before** editing. At most two tasks
  claimed at once. Elsewhere follow repo `AGENTS.md` and
  [`quality-gates.md`](quality-gates.md).
- Implement only the card's scope. Add the tests it names. Record any
  reversible decision in the note block; ask the owner only for the open
  questions in `cloud-plan.md` §12.
- Never weaken the fetch guard, access rules, grounding checks or privacy
  limits. Never put secrets, personal details, live article text or
  screenshots with personal data in the repo. Never push from an
  implementation session; never deploy to production without owner approval;
  never restart local shared services (llama-swap, factory-agents) or touch
  private data.
- Gate after the last edit:
  `export PATH="$HOME/.cargo/bin:$PATH"`
  `cargo fmt --all --check`
  `cargo clippy --workspace --all-targets -- -D warnings`
  `cargo test --workspace`
  `python3 scripts/validate_build.py`
  `bash scripts/check_packet.sh`
  `python3 scripts/validate_cloud_build.py`
  `bash scripts/cloud_check.sh`
  `bash scripts/check_public.sh`
  plus a temp-home end-to-end check and the Chrome flow (`scripts/cloud_flow_check.py`)
  for UI tasks, and the bounded eval for model tasks.
- Mark `done` in `cloud-status.tsv` only when the gate is green and the
  evidence names tests, commands and observed results. If blocked, mark
  `blocked` with the exact question and move to the next eligible task.
- Commit locally with a clear message after checking `git diff --staged` for
  personal details. Never push.

## Claim table

| Task | Claimed by / when | Note |
|---|---|---|
| C00 | host session 2027-01-01 | done; evidence below |
| C01 | c01 worker session 2027-01-01 | done; evidence below |
| C02 | c02 worker session 2027-01-01 | done; evidence below |
| C24 | host session 2027-01-01 | done; owner picked Meadow News / meadow.news |

## Progress log

Append one block per completed or blocked task:

```markdown
### C<ID> — <title> (<state>)
- Files: ...
- What changed: 1-3 sentences.
- Decision / deviation from card: ... (or "none")
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace (N pass); validate_build ok; check_packet ok; validate_cloud_build ok; cloud_check ok; public ok.
- End-to-end: <exact command + observed result in a temp home>.
- New tests: <test names>.
- Follow-ups noticed: ... (or "none")
```

## Running pointers

- Cloud plan: `docs/build/cloud-plan.md`
- Cards: `docs/build/cloud-work.md`
- Tracker: `docs/build/cloud-status.tsv`
- Nudge prompt: `docs/build/cloud-nudge-prompt.md`
- Cost model: `docs/cloud.md`
- Legal posture: `docs/legal-notes.md`
- Quality gates: `docs/build/quality-gates.md`

### C00 — Cloud tracker validator and gate scaffold (done)
- Files: scripts/validate_cloud_build.py, scripts/cloud_check.sh,
  .github/workflows/ci.yml, docs/build/cloud-work.md, cloud-status.tsv.
- What changed: new validator for the C-track registry (ids, statuses,
  evidence, prerequisites, cycles) with a --self-test mode; cloud_check.sh
  skips cleanly until the rainbow-cloud target exists (C01) then will run
  the cloud build; both wired into the CI checks job.
- Decision / deviation: none.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace ok (exit 0);
  validate_build ok (46 packets); check_packet ok; validate_cloud_build ok
  (25 packets); self-test ok (6 mutations rejected); cloud_check skip ok;
  check_public ok.
- End-to-end: python3 scripts/validate_cloud_build.py --self-test and the
  plain run both pass; bash scripts/cloud_check.sh exits 0 with the skip
  message.
- New tests: validator self-test (duplicate id, missing card, unknown
  prerequisite, done without evidence, bad status, cycle).
- Follow-ups: none.

### C24 — Service name and domain research (doing)
- Files: docs/build/name-options.md.
- What changed: shortlist of 8 candidates with .com availability checked
  via RDAP on 2027-01-01; top picks Heronfeed and Kestrelfeed; registered
  names listed as considered-and-rejected.
- Decision: working name stays "Rainbow" in code/docs until the owner
  picks; C20 now depends on C24.
- Gate: docs-only; check_public ok.
- Blocked on: owner picks a name and approves the domain purchase before
  C20 deploy.

### C24 — Service name and domain research (done)
- Files: docs/build/name-options.md.
- What changed: shortlist researched with dated RDAP checks; owner chose
  **Meadow News, `meadow.news`** (2027-01-01), buying from GoDaddy.
  meadownews.com turned out to be registered (Namebright investor hold),
  so it is not a near-term option.
- Decision: UI brand strings, page titles and About copy will be renamed
  to Meadow News in a task before C20 deploy; code identifiers may stay
  `rainbow`.
- Gate: docs-only; check_public ok.
- Follow-ups: brand-rename task before C20; owner purchases the domain.

### C01 — Cloud build profile and `rainbow-cloud` binary (done)
- Files: crates/rainbow-cli/Cargo.toml, crates/rainbow-cli/src/lib.rs
  (renamed from src/main.rs), src/main.rs, src/cloud_main.rs,
  src/router.rs, src/commands.rs, src/tests/cloud.rs,
  crates/rainbow-config/src/lib.rs, scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: one repo now builds both products. Cargo feature `cloud`
  and a second bin target `rainbow-cloud` (built with `--features cloud`);
  the crate root moved to `src/lib.rs` so both bins share one dispatch
  (`run`) and the unit tests compile once. New `profile` config key
  (`local` default, `cloud`): the cloud binary refuses every command
  (except showing usage) unless config says `profile = "cloud"`, and
  refuses posture violations (C01: `feature.images` on, `fetch.images.enabled`
  on) with plain errors; `rainbow validate` reports the profile and rejects
  invalid values. Local-only routes (saved, sources, settings, preferences,
  pair, what-changed, stats, media, ask/research and the per-user mutation
  APIs) are compiled out behind `not(feature = "cloud")`, so the cloud build
  404s them; the local `rainbow` binary is byte-identical in behavior and
  help. `cloud_check.sh` now builds with the feature and runs 15 runtime
  checks (refusals + serve + removed-route 404s).
- Decision / deviation from card: (1) lib + two thin bin targets instead of
  two bins from one file, so tests run once and each binary is a distinct
  target; `rainbow-cloud` refuses to run if built without the feature.
  (2) Gating covers C02's removed list plus the other local-only surfaces
  (/api/pair, /api/listen, source-management and preference/diary/learning/
  reading mutations, /api/read) because the cloud has no per-user server
  state and never sets cookies; /api/trends and the story/feed/topics/search
  pages stay for C02 to reshape. (3) C01 posture list is images only (the
  card's example + the image fetch job); C07 extends it. (4) The cloud
  binary also refuses `init` on a fresh home (error names the key); C07 adds
  the cloud config template. (5) A crate-scoped
  `#![cfg_attr(feature = "cloud", allow(dead_code, unused_imports))]` keeps
  the cloud build warning-free while shared helpers stay compiled (local
  build and unit tests need them); C02+ can drop it as the surface is trimmed.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (485 pass,
  0 fail); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (15 checks);
  check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` in a temp home: missing and
  `local` profiles refused naming `profile = "cloud"`, `feature.images = on`
  refused naming `feature.images`, `profile = "cloud"` validates, then the
  cloud binary serves: /healthz and /feed 200; /saved, /sources, /settings,
  /preferences, /pair, /what-changed, /stats, /media/1 and POST /api/save
  all 404. Manual: local `rainbow validate` accepts `profile = "cloud"`
  (local stays permissive) and exits 2 on `profile = "banana"`; local help
  unchanged. Binary sizes (release, stripped): `rainbow` 4,433,400 B;
  `rainbow-cloud` 4,279,416 B (cloud ≤ local; both within the 4.5 MB C21
  budget).
- New tests: c01_cloud_binary_requires_cloud_profile,
  c01_cloud_profile_rejects_images_on (rainbow-cli);
  c01_profile_key_parsed_and_defaulted,
  c01_require_cloud_profile_locks_the_cloud_binary,
  c01_cloud_posture_rejects_images_on (rainbow-config).
- Follow-ups noticed: C02 decides /api/trends and the cloud nav/story
  variants (cloud pages still render the local nav until then); C07 adds the
  cloud config template, extends the posture list (remote host allowlist,
  ask/research strategies) and cloud `init`; `rainbow doctor` does not
  report `profile` yet (not in C01 scope).

### C02 — Cloud route surface and navigation (done)
- Files: crates/rainbow-cli/src/render.rs, src/router.rs, src/lib.rs,
  src/tests/cloud.rs, tests/cloud_http.rs (new), scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: the cloud build now registers only `/`, `/feed`,
  `/story/{id}`, `/topics`, `/search`, `/about`, `/healthz` and the static
  assets; everything else 404s (handlers compiled out, not hidden). New
  `/about` stub for C12 to fill. Cloud nav is exactly Feed/Topics/Search/
  About (brand link and layout/theme selects kept); local nav markup is
  unchanged and pinned by a test. Cloud story page is the minimal gist
  variant (title, source, relative time, topic, gist, "Read at source");
  cloud feed/topic/search cards carry title/source/time/topic/gist/link
  with no reader actions, no images and no per-user state. `/topics` and
  card topic links use cacheable `?topic=` URLs. cloud_check.sh grew from
  15 to 58 checks and now also runs the c02 HTTP tests under the feature.
- Decision / deviation from card: (1) C01 left `/api/trends` for C02 to
  decide: it is not in the registered cloud route list, so the cloud build
  compiles it out (404); local keeps it. (2) `/api/story/{id}` is also
  gated out of the cloud build (C01 had left it): it serves the full body,
  paragraphs, why/research and assets — an article-text leak; the cloud
  story page is server-rendered, so the JSON API has no cloud consumer.
  (3) Discovered while testing: `insert_story_body` fills an empty
  summary with the article's first 280 chars, so the stored summary
  column can be article text. Cloud cards therefore carry the stored gist
  only (no summary fallback), and cloud search matches title + source +
  gist only; a body-only phrase and a summary-only phrase both fail to
  match, pinned by tests. (4) The cloud feed drops the first-run welcome
  panel (a local-install surface whose form posts to a local-only route).
  (5) The crate-scoped cloud dead-code allowance from C01 stays: shared
  local-only helpers still compile in the cloud build. (6) Tests spawn the
  real binaries over TCP (same pattern as tests/http.rs) instead of an
  in-process server: the cloud half needs the feature-built binary, and
  one file covers both halves via cfg.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (488 pass,
  0 fail; +3 over C01: the cloud-matrix test only compiles under the
  feature); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (58 checks);
  check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` in a temp home (config
  `profile = "cloud"`, scheduler off, `init` seeds the fixture corpus):
  `/`, `/feed`, `/feed?page=1`, `/feed?topic=science`, `/story/1`,
  `/topics`, `/search`, `/search?q=moon`, `/about`, healthz and the five
  checked assets all 200; `/saved`, `/sources`, `/sources/export`,
  `/settings`, `/preferences`, `/pair`, `/what-changed`, `/stats`,
  `/media/1`, `/api/story/1`, `/api/trends`, `/api/saved`,
  `/api/preferences`, `/api/sources`, `/api/listen/1`, POST `/api/save`,
  POST `/api/ask`, POST `/api/feedback`, POST `/api/seen`, `/admin`,
  `/diary`, `/story/999999` all 404; nav HTML exactly the four items;
  story/feed/search pages carry the gist and "Read at source" and no
  article or summary text. Byte-identity check: built the C01 baseline
  binary in a temp worktree and diffed 18 rendered pages (feed, topic
  view, story, topics, search, saved, sources, settings, preferences,
  pair, what-changed, stats, the story/trends APIs, the assets) between
  baseline and this branch: identical except `/stats`, which reports live
  request counters (each server had served a different probe history).
- New tests: c02_cloud_route_matrix (tests/cloud_http.rs, cloud build),
  c02_local_routes_unchanged (tests/cloud_http.rs, local build),
  c02_cloud_nav_items_are_the_four_public_pages and
  c02_local_nav_markup_is_pinned (src/tests/cloud.rs, both builds).
- Follow-ups noticed: C03's client-side topic filter can use the cards'
  `data-topic` attribute (already rendered); C08's sealed cache should
  treat `/feed?topic=` as a cacheable variant per the card; C12 writes
  the real /about page (the stub promises nothing beyond "no accounts, no
  cookies, no tracking"); `rainbow doctor` still does not report
  `profile` (C01 follow-up, still out of scope).
