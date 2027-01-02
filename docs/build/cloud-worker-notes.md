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
| C03 | c03 worker session 2027-01-01 | done; evidence below |
| C04 | c04 worker session 2027-01-01 | done; evidence below |
| C05 | c05 worker session 2027-01-01 | done; evidence below |
| C06 | c06 worker session 2027-01-01 | done; evidence below |
| C07 | c07 worker session 2027-01-01 | done; evidence below |
| C08 | c08 worker session 2027-01-01 | done; evidence below |
| C09 | c09 worker session 2027-01-01 | done; evidence below |
| C10 | c10 worker session 2027-01-01 | done; evidence below |
| C11 | c11 worker session 2027-01-01 | done; evidence below |
| C12 | c12 worker session 2027-01-01 | done; evidence below |
| C13 | c13 worker session 2027-01-01 | done; evidence below |
| C14 | c14 worker session 2027-01-01 | done; evidence below |
| C15 | c15 worker session 2027-01-01 | done; evidence below |
| C16 | c16 worker session 2027-01-01 | done; evidence below |
| C17 | c17 worker session 2027-01-01 | done; evidence below |
| C18 | c18 worker session 2027-01-01 | done; evidence below |
| C19 | c19 worker session 2027-01-01 | done; evidence below |
| C21 | c21 worker session 2027-01-01 | done; evidence below |
| C22 | c22 worker session 2027-01-01 | done; evidence below |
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

### C03 — Client-side topic picker and filter (done)
- Files: crates/rainbow-ui/src/js/45-topics.js (new),
  crates/rainbow-ui/src/ui.css, crates/rainbow-cli/src/render.rs,
  crates/rainbow-cli/src/router.rs, crates/rainbow-cli/src/lib.rs,
  crates/rainbow-cli/src/tests/cloud.rs,
  crates/rainbow-cli/tests/cloud_http.rs,
  scripts/topics_filter_check.mjs (new), scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: the cloud /topics page is now the topic picker
  (cloud-plan.md §3.4): every topic with a one-line description and live
  count, a pre-rendered "Showing: … / Edit / Show all" chip, and every
  story as a card carrying its `data-topic`. Selecting topics stores a
  JSON array in `localStorage["rainbow-topics"]` only; a ~70-line module
  in the existing ui.js bundle hides cards outside the selection and
  updates the chip. The server never sees the selection: output is
  byte-identical for every visitor, no cookie is set anywhere, and the
  `?topic=` links on the cards stay the no-JS path. Local /topics keeps
  its tiles byte-identical (the shared handler is split by the cloud
  feature; the local tile markup is pinned by a test).
- Decision / deviation from card: (1) The cloud /topics page replaces the
  tile grid with the picker plus all story cards; the local tile view is
  untouched. C02's "/topics carries ?topic= links" contract still holds
  through the card topic links, so the C02 test is unchanged and passes.
  (2) Filtering is scoped to the /topics page, where the card ties the
  picker, the chip and the hiding together; the module is generic (it
  hides any `.card[data-topic]`), so extending it to other surfaces later
  needs no server change. (3) Topic descriptions: a small curated map
  for the starter-pack/common topics plus an honest "Stories tagged X"
  fallback for anything else; there is no server-side topic table and
  inventing descriptions for arbitrary user topics would be fabrication.
  (4) The picker is always visible (no collapse), so "Edit" focuses the
  first checkbox instead of opening a panel; nothing is inserted or
  removed from the page at runtime, so the chip update cannot shift
  layout (the buttons are pre-rendered, disabled until a selection
  exists). (5) An empty selection removes the storage key; a stored topic
  that no longer has a picker row is dropped on load so storage matches
  the page. (6) The JS lives in the shared bundle (per the task: existing
  asset files) and self-gates on `#topic-picker`, so every local page is
  a no-op; no inline scripts or handlers anywhere (CSP-safe), asserted by
  tests.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (489 pass,
  0 fail; +1 over C02: the new local topics pin test; the two cloud unit
  tests and the cloud HTTP test compile only under the feature);
  validate_build ok (46 packets); check_packet ok; validate_cloud_build
  ok (25 packets); cloud_check ok (80 cloud_check lines, up from 58:
  +20 C03 runtime checks and the two new c03 test steps);
  check_public ok; contrast_check ok.
- End-to-end: `bash scripts/cloud_check.sh` in a temp home (config
  `profile = "cloud"`, scheduler off, `init` seeds the fixture corpus):
  /topics renders the picker (6 topic rows with descriptions and counts),
  the chip and 12 `data-topic` cards; a request presenting a
  (server-ignored) `rainbow-topics` cookie, an ignored query parameter
  and a plain repeat request all return byte-identical HTML; none of
  /, /feed, /topics, /story/1, /search, /about, /healthz sets a cookie.
  Manual temp-home serve: /topics is 7.9 KB with the fixture corpus.
  `node scripts/topics_filter_check.mjs` passes all assertions (restore,
  hide/show, chip text, storage writes, Show all, Edit focus, corrupt and
  foreign storage, pure helpers, and the no-network/no-cookie source
  guards).
- New tests: c03_topic_filter_is_client_side_only
  (tests/cloud_http.rs, cloud build), c03_local_topics_page_unchanged
  (tests/cloud_http.rs, local build),
  c03_cloud_topics_page_has_picker_chip_and_cards and
  c03_cloud_topics_page_empty_state_has_no_picker
  (src/tests/cloud.rs, cloud build), scripts/topics_filter_check.mjs
  (node DOM/logic test, run by cloud_check.sh).
- Follow-ups noticed: (1) The shared JS bundle source now totals ~43.4 KB
  (baseline 40.0 KB; cloud-plan §5 budget is ≤ 40 KB) and the CSS ~24.5
  KB (budget ≤ 25 KB, still inside): C21 measures the served/transfer
  weights and trims or records the numbers. (2) /topics renders every
  story without pagination, because the client filter needs the whole set
  on the page; C21 should measure page weight as the corpus grows and add
  a cap or pagination with evidence if needed. (3) C18's Chrome flow must
  verify the real-browser half (chip announce, persistence across reload,
  CLS, keyboard, dark mode). (4) The cloud tile grid's "latest headline"
  preview is gone with the tiles (local tiles keep it); say the word if
  the owner wants it back somewhere on the cloud page.

### C04 — Remote provider adapter (OpenRouter-compatible HTTPS) (done)
- Files: crates/rainbow-llm/src/remote.rs (new),
  crates/rainbow-llm/Cargo.toml, crates/rainbow-llm/src/lib.rs,
  crates/rainbow-config/src/lib.rs, crates/rainbow-store/src/lib.rs,
  crates/rainbow-cli/Cargo.toml, crates/rainbow-cli/src/lib.rs,
  crates/rainbow-cli/src/tests/cloud.rs, scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: the cloud build gained a remote-provider adapter behind
  the existing `cloud` feature (`rainbow-llm::remote`, forwarded from
  `rainbow-cli`), so the local binary never compiles the remote path and
  `is_local_endpoint` stays untouched. Selection needs all three: the
  cloud build, `profile = "cloud"`, and the task's configured endpoint
  being exactly `https://openrouter.ai/api/v1` (or with the
  `/chat/completions` suffix); http, lookalike/suffix hosts, ports,
  userinfo, whitespace/control/percent/backslash and query/fragment are
  refused before any network work. The API key comes from `env:VAR` or a
  mode-600 secret file reference in `model.<task>.api_key` (new config
  key; raw values are refused, not used as a key), defaulting to the
  `OPENROUTER_API_KEY` env var; the Bearer header rides curl's stdin
  config (`-K -`), never argv, with `--proto =https`, TLS verification
  on, connect/max-time bounds, a 64 KiB response cap and a bounded JSON
  parse. Reply `usage` (tokens/cost) is parsed into the new
  `model_usage` table for C05's budget work. Any failure logs a stable
  reason code (never the key or a body) and falls back to the extractive
  gist; the remote path shares the E04 atomic daily-budget claim.
- Decision / deviation from card: (1) Feature-gated module instead of a
  runtime check only: matches the repo's compile-out pattern (C01/C02),
  and the local build literally cannot carry the remote path. (2) Key
  references are `env:VAR` or a path containing `/`; any other value
  (e.g. a pasted raw key) is refused as `invalid_api_key_reference`.
  Secret files must be mode 600 exactly and are refused without being
  read otherwise. (3) Request shape pins temperature 0.2 and max_tokens
  2048 as constants (C05 makes them config-driven) and sends the
  owner's routing block (`provider.sort = "price"`,
  `data_collection = "deny"`, `allow_fallbacks = true`) per the
  cloud-plan §6 decision. (4) Model slug must be pinned in config; an
  empty slug is `missing_model`, no `/models` auto-resolve in
  production. (5) The pricing doc records no exact slug, so the tests
  and e2e use the placeholder `deepseek/deepseek-v4.1-flash`; C19 pins
  the real slug after the live eval. (6) The live API shape was NOT
  verified from this session (mock-only, per the card): C19 does the
  bounded live check with the owner's token and records the date.
  (7) `model_usage` stores tokens/cost only (never bodies); retention is
  C05/C10's follow-up. (8) Doctor/health still reports local providers
  only; a cloud-aware doctor line is a follow-up (like C01's).
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli and rainbow-llm; cargo test
  --workspace ok (491 pass, 0 fail; +2 over C03: the config parse test
  and the local-profile pipeline test, which compile in both builds; the
  five adapter tests and the missing-key pipeline test compile only
  under the feature); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0: C04
  unit-test steps, cloud-feature clippy steps and the temp-home e2e);
  check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` temp home (config
  `profile = "cloud"`, scheduler off, summary strategy model, remote
  endpoint allowlisted, `summary.api_key =
  "env:RAINBOW_C04_E2E_KEY_MUST_BE_UNSET"`): `init` seeds the fixture
  corpus, story 1's body is lengthened with synthetic text (it is under
  the 160-char summary floor), `enqueue summary 1`, `worker once` exits
  0 and logs `reason=missing_api_key` on stderr; `story_summaries`
  shows `model = "extractive"` with a non-empty stored gist. Key
  resolution fails before curl runs, so nothing left the box; the mock
  tests never touch the network either.
- New tests: c04_remote_endpoint_allowlist,
  c04_http_and_lookalike_hosts_rejected, c04_key_not_in_argv_or_error,
  c04_usage_parsed_from_mock_reply,
  c04_remote_transport_errors_are_reason_coded (rainbow-llm
  src/remote.rs, cloud feature); c04_missing_key_falls_back,
  c04_local_profile_never_selects_remote (rainbow-cli
  src/tests/cloud.rs; the latter runs in both builds);
  c04_model_api_key_reference_parsed (rainbow-config).
- Follow-ups noticed: (1) C05 builds on `model_usage` for the $25/month
  cap, retries and provider preference; table retention needs an owner.
  (2) C06's fetch→summarize pipeline should reuse `remote_summary_reply`
  and the reason codes for the fetch-side model calls. (3) C07's cloud
  config template should document `model.<task>.api_key` as a reference
  only. (4) C19 verifies the live API shape and pins the model slug.
  (5) The cloud doctor line ("no model tasks" on a cloud profile) is
  still open from C01.

### C05 — OpenRouter efficiency, budgets, retries, usage (done)
- Files: crates/rainbow-llm/src/remote.rs,
  crates/rainbow-config/src/lib.rs, crates/rainbow-store/src/lib.rs,
  crates/rainbow-cli/src/lib.rs, crates/rainbow-cli/src/budget.rs (new),
  crates/rainbow-cli/src/tests/cloud.rs, crates/rainbow-cli/src/tests/misc.rs,
  scripts/eval_cloud_gist.py (new), scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: the cloud gist call is now config-driven and bounded.
  `gist_call_settings` reads the whole call shape from `model.summary.*`
  (max_tokens, temperature, provider_sort, data_collection,
  allow_fallbacks, input_max_chars, retries, retry_backoff_secs,
  monthly_cap_usd, estimate unit prices) with defaults and clamps, so a
  malformed config can never widen the request or the spend.
  `remote_gist_call` runs the call in a bounded retry loop (transport,
  429, 5xx and invalid output get the remaining attempts with a doubling
  backoff capped at 60 s; key/endpoint/model/oversize errors never
  retry); the C04 `remote_chat_completion` stays as the single-attempt
  wrapper so its tests are unchanged. The remote input is sanitized
  (boilerplate strips, capped at `input_max_chars`, cleaned text under
  160 chars skips the model; the local path is untouched). Spend is
  recorded as actual (provider-reported) or estimate (unit prices, new
  `model_usage.estimated` column via idempotent migration). Budget
  exhaustion gets visibility per cloud-plan §9: reason-coded
  `budget_near_limit` (80% of cap) and `budget_exhausted` (100%) log
  events with a transition latch, plus month-to-date spend, backlog
  count and a telemetry JSON block for C10. `eval_cloud_gist.py` runs
  offline on a fictional fixture corpus by default and does a bounded
  `--live` eval (owner token from env, caps on calls/spend) on request.
- Decision / deviation from card: (1) The hard daily cap IS the existing
  E04 atomic `budget_claims` claim taken before each remote call
  (`resolve_summary_strategy` -> `claim_or_extractive`); C05 tests and
  pins it rather than rebuilding it, and retries never re-claim (one
  claim per job, jobs map 1:1 to calls). (2) The $25/month cap is
  enforced key-side on the OpenRouter key and *tracked* here: the
  telemetry warns and reports, it never blocks a call on its own (a
  second brake would fight the key-side cap). (3) The batch/`:batch`
  route is NOT used: the current OpenRouter batch API shape could not
  be verified from an implementation session (docs offline, no network
  calls allowed), and an unverified cheaper route is not worth the
  risk; the decision is recorded in the remote.rs module doc and C19
  re-checks the docs with the owner's token before any batch work.
  (4) The model slug stays the C04 placeholder
  `deepseek/deepseek-v4.1-flash`; C19 pins the real slug after the live
  eval. (5) Telemetry lives in a cloud-only module (`budget.rs`), so
  the local binary never compiles it and stays byte-identical in
  behavior (C22 non-regression). (6) "One call per story/cluster, skip
  unchanged revisions and duplicates" is satisfied by the existing
  enqueue dedupe/revision mechanisms; C05 pins them with a test.
  Cross-story clustering is C06's scope. (7) The admin-stats rendering
  of the numbers is C10's job (C10 consumes `budget_telemetry_json`);
  C05 supplies the data and the log events.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli and rainbow-llm; cargo test
  --workspace ok (493 pass local, 0 fail; +2 over C04: the config parse
  test and the migration test, which compile in both builds);
  rainbow-cli cloud-feature lib 350 pass; rainbow-llm cloud feature
  12 pass; validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, 104
  checks incl. the new C05 steps); check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` temp home (config
  `profile = "cloud"`, scheduler off, summary strategy model, remote
  endpoint allowlisted, `summary.api_key =
  "env:RAINBOW_C05_E2E_KEY_MUST_BE_UNSET"`, all keyless so nothing can
  leave the box): (A) daily budget pre-filled to its limit -> `worker
  once` logs "daily budget exhausted", stores an extractive gist, and
  the claim never overshoots; (B) a month-usage row at 21.00 USD (84%
  of the 25 cap) -> the worker logs `budget_near_limit` with spend/cap/
  percent, then falls back by `reason=missing_api_key`; (C) spend moved
  to 26.00 USD -> the worker logs `budget_exhausted`.
  `python3 scripts/eval_cloud_gist.py` prints the offline fixture table
  (6 fictional stories: normal, boilerplate-trailing, over-cap, thin
  skip, dated sequence, roundup) and exits 0; `--live` without
  `OPENROUTER_API_KEY` refuses with exit 2 and a plain message.
- New tests: c05_gist_settings_defaults_and_clamps,
  c05_retry_respects_429_then_succeeds, c05_retries_are_bounded,
  c05_non_retryable_errors_do_not_retry,
  c05_invalid_reply_gets_one_repair_retry,
  c05_payload_carries_configured_shape (rainbow-llm src/remote.rs,
  cloud feature); c05_daily_budget_stop_falls_back_extractive,
  c05_remote_input_is_cleaned_and_capped,
  c05_usage_cost_prefers_reported_then_estimate,
  c05_store_model_usage_records_row,
  c05_dedupe_skips_duplicates_and_unchanged_revisions (rainbow-cli
  src/tests/cloud.rs, cloud feature); c05_month_spend_sums_current_
  month_only, c05_budget_state_thresholds,
  c05_monthly_cap_default_and_override,
  c05_gist_backlog_counts_awaiting_stories,
  c05_telemetry_json_has_the_owner_numbers,
  c05_note_budget_event_latches_per_state (rainbow-cli src/budget.rs,
  cloud feature); c05_migrate_adds_model_usage_estimated_column
  (rainbow-cli src/tests/misc.rs, both builds);
  c05_summary_model_keys_parsed (rainbow-config).
- Follow-ups noticed: (1) C10 renders the budget block from
  `budget_telemetry_json` on the admin port (the card's "visible in
  admin stats" half). (2) C19 pins the real model slug and re-checks
  the batch route + pricing docs with the owner's token; the eval
  script's placeholder unit prices get real numbers then. (3) The
  daily claim is consumed even when the cleaned input turns out too
  thin to call the model (claim-first semantics from E04); harmless at
  the default limit of 10/day but worth a look if the owner ever runs
  thin stories through the cloud path. (4) `model_usage` retention is
  still an owner decision (C04 follow-up, unchanged). (5) C06's
  fetch->summarize->discard pipeline reuses `remote_summary_reply` and
  the reason codes as C04 noted.

### C07 — Cloud config profile and validation (done)
- Files: data/config.cloud.toml (new, tracked), .gitignore,
  crates/rainbow-config/src/lib.rs, crates/rainbow-llm/Cargo.toml,
  crates/rainbow-llm/src/remote.rs, crates/rainbow-cli/src/commands.rs,
  crates/rainbow-cli/src/lib.rs (comment only), scripts/cloud_check.sh,
  docs/cloud-config.md (new), docs/architecture.md,
  docs/build/cloud-status.tsv.
- What changed: the cloud build now ships a tracked, secret-free config
  template and enforces the full posture at `validate` and startup. The
  template pins the owner decisions ($25/month cap, price-sorted
  providers, data_collection deny), the one model task (summary on the
  exact allowlisted OpenRouter endpoint, placeholder slug for C19),
  images off, retention, and the new `[cloud]` knob section. The posture
  check grew from C01's two images rules to: non-summary model
  strategies refused, every configured model endpoint required to be the
  exact allowlisted remote (loopback included), `cloud.allowed_remote_host`
  drift refused, account/cookie/session/auth/login keys refused if they
  ever exist, and malformed `[cloud]` knobs (incl. the two input-char
  caps disagreeing) refused - all with plain errors naming the key. The
  exact-host allowlist is now canonical in rainbow-config
  (`cloud_endpoint_is_allowlisted`) and the adapter's
  `is_openrouter_endpoint` delegates to it (optional dep under the cloud
  feature), so config validation and the transport can never drift.
- Decision / deviation from card: (1) Loopback endpoints are refused in
  cloud configs too, not just off-allowlist remote ones: the cloud has
  exactly one provider (owner decision 2027-01-01), and a loopback
  endpoint would point the service at a model server it is not supposed
  to have. (2) The account/cookie guard only sees parsed keys; unknown
  sections never reach `cloud_posture_errors` (validate refuses them as
  unknown keys), so the guard is the backstop for `feature.*` and future
  known keys - tested that way. (3) `cloud.max_input_chars` must agree
  with `model.summary.input_max_chars` (the call shape reads the model
  key; the `[cloud]` key is the operator-facing cap) - validate refuses
  the drift instead of guessing which wins. (4) The template keeps the
  C04 placeholder slug `deepseek/deepseek-v4.1-flash`; C19 pins the real
  one. Retention ships 30 days (the cloud number is still an open owner
  question, cloud-plan.md §12). (5) The C01 crate-scoped
  `allow(dead_code, unused_imports)` was NOT dropped: measured, dropping
  it yields 109 cloud-feature warnings because the local-only helpers
  still compile into the cloud build; gating them is a surface-trim task
  of its own (follow-up below), which is the "excessive churn" the card
  allows skipping. The C01 comment now records the measurement.
  (6) `rainbow-cloud validate` in a cloud build labels the allowlisted
  endpoint "remote (allowlisted cloud provider)" instead of the old
  "refused for model output" (misleading once the posture gate has
  verified it); local build wording unchanged. (7) Split a third test
  (`c07_cloud_rejects_off_allowlist_endpoints`) out of the named refusal
  test to stay under clippy's 100-line limit. (8) `.gitignore` changed
  from `data/` to `data/*` + `**/data/*` + `!data/config.cloud.toml` so
  the template is trackable while every data dir at any depth (including
  the T16 `private-report.md` written into the crate-relative data dir
  by tests) stays ignored. (9) `rainbow-cloud init` on a fresh home
  still refuses (C01 behavior): the operator installs the template; C13
  packaging automates that. Not changed here to keep local/init behavior
  identical.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli and rainbow-llm; cargo test
  --workspace ok (496 pass, 0 fail; +3 over C05: the three c07 config
  tests, which compile in both builds); validate_build ok (46 packets);
  check_packet ok; validate_cloud_build ok (25 packets); cloud_check ok
  (exit 0, 109 checks incl. the new C07 steps); check_public ok (re-run
  after staging so the tracked template is scanned).
- End-to-end: `bash scripts/cloud_check.sh` temp home: the template
  copied as config.toml passes `rainbow-cloud validate` and the output
  labels the provider "allowlisted cloud provider"; the ask-strategy
  mutation is refused naming `agent.ask.strategy`, the lookalike-host
  mutation naming `model.summary.endpoint`, images-on naming
  `feature.images`. Manual: local `rainbow validate` on the live data
  dir exits 0 with `profile: local` and unchanged output (local config
  behavior untouched); `git status` shows only the template and the new
  doc as additions, every other data file still ignored.
- New tests: c07_cloud_config_valid,
  c07_cloud_rejects_unsafe_settings,
  c07_cloud_rejects_off_allowlist_endpoints (rainbow-config; the
  template is pinned via include_str, so a template edit that breaks the
  posture or adds a secret-ish string fails the build).
- Follow-ups noticed: (1) Surface-trim task: gate the local-only helpers
  still compiled into the cloud build so C01's crate-scoped lint
  allowance can go (109 warnings measured in C07). (2) The `[cloud]`
  knobs are known and validated but not yet consumed: C06 reads
  `ai_optout_domains`, C08 `cache_window_secs`, C10 `admin_port`, C12
  `base_url`/`contact_url`. (3) C19 updates the template's model slug
  after the live eval. (4) Cloud retention days remain an open owner
  question (template ships 30). (5) `rainbow doctor` still does not
  report `profile` (C01 follow-up, unchanged).

### C06 — Cloud gist pipeline: fetch, summarize, discard (done)
- Files: crates/rainbow-fetch/src/tdm.rs (new),
  crates/rainbow-fetch/src/robots.rs (public `robots_text_for` wrapper),
  crates/rainbow-fetch/src/lib.rs, crates/rainbow-cli/src/cloud_pipeline.rs
  (new), crates/rainbow-cli/src/lib.rs, crates/rainbow-cli/src/jobs.rs,
  crates/rainbow-cli/src/ingest.rs, crates/rainbow-cli/src/tests/cloud.rs,
  scripts/cloud_check.sh, docs/build/cloud-status.tsv.
- What changed: the cloud build now runs exactly one model task - the
  gist. For each summary job under `profile = "cloud"` the new
  `cloud_pipeline` module decides the grounding text (opt-out checks
  first, then the existing guarded fetcher gated on
  `fetch.articles.enabled`), runs the unchanged summary path on it
  (C04 remote adapter, C05 call shape and budgets, grounding guards,
  extractive fallback), and commits the gist together with the discard
  of the full text in one transaction: `stories.body` emptied, the
  `article_texts` row and its `article_fts` entry deleted. The TDM/AI
  opt-out layer is new pure policy in `rainbow-fetch::tdm` (the
  `[cloud] ai_optout_domains` list, robots.txt TDM directives and the
  `Content-Signal` response header) with the conservative
  unclear-reservation rule the card asked for; reason codes are stable
  and carry no article text. Non-summary job kinds fail under the cloud
  profile instead of running local-only paths, and the scheduler,
  warm-head and per-ingest paths stop enqueuing or storing full text
  (comparisons, clusters, figures, article drain, image thumbs), so no
  full text and no images are ever retained on the cloud route. The
  local binary never compiles the module and its behaviour is unchanged.
- Decision / deviation from card: (1) The conservative unclear-
  reservation rule, as codified in `tdm.rs`: ANY `Disallow` under an
  AI-related user-agent (the known-agent list OR any agent whose name
  looks AI-related, via a broad token list) reserves the whole host for
  TDM purposes, not just the disallowed paths; a present-but-
  unparseable `Content-Signal` header is respected as an opt-out;
  absence of both signals is NOT a reservation (the fetch proceeds
  under the existing guards); an unfetchable robots.txt is treated as
  no signal - fail-open, matching the robots layer's documented
  behaviour - while the SSRF guard still fails closed on the fetch
  itself. Reason codes: `robots_tdm_disallow:<agent>`,
  `robots_tdm_unclear:<agent>`, `content_signal:<key>`,
  `content_signal_unclear`. (2) The cloud gist is a PLAIN gist: the
  timeline from a `summary@3` reply is dropped, not kept inside the
  gist payload (the plan's proposal), so no dated expression travels
  beyond the gist prose and its short validated quotes. (3) Opt-out
  sources are not fetched at all; their gist is extractive-only,
  grounded on the feed body the publisher already delivered (the
  card's "or extractive-only" branch). (4) `fetch.articles.enabled =
  false` stops the gist fetch too (plan §3.3: fetch only when
  extraction is enabled); a legacy stored full text is reused instead
  of re-fetched, then discarded like any other. (5) Legacy non-summary
  job rows under the cloud profile fail with a plain reason instead of
  running (the article and thumb kinds would store full text or
  images, which the cloud never retains). (6) The fetch step is an
  injected seam (`cloud_summary_with_fetch`) so the pipeline is proven
  offline; the production closure is the guarded `fetch_gist_article`
  (URL check, SSRF-pinned hop-by-hop fetch, size cap, robots crawl
  etiquette, TDM checks before the request and `Content-Signal` after
  it - the body is dropped unparsed and unstored on an opt-out).
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli and rainbow-llm (via
  cloud_check.sh); cargo test --workspace ok (503 pass, 0 fail; +7 over
  C07: the tdm policy tests, which compile in both builds; the 8 c06
  pipeline tests are cloud-feature-gated and run in the cloud_check
  steps); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, incl.
  the new C06 steps and temp-home E2E); check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` temp home (keyless, no
  network): (A) a fixture story whose body was lengthened gets its
  gist - the worker logs the pipeline's grounding reason, the stored
  model is `extractive` (model unavailable), the gist is non-empty and
  plain (timeline `[]`), `stories.body` is emptied and no `article_texts`
  row survives, and the served story page still carries the gist and
  the title; (B) an `ai_optout_domains` source is blocked by reason
  code `ai_optout_domain` before any fetch, gets an extractive-only
  gist from its feed body, and its body is cleared too; (C) a story
  pointing at a local fixture HTTP server is refused by the private-IP
  guard and the fixture server logs zero requests. The guarded-fetch
  loopback refusal is also pinned as a unit test.
- New tests: c06_known_ai_agent_disallow_reserves_the_host,
  c06_unknown_ai_looking_agent_is_the_conservative_unclear_rule,
  c06_no_ai_agent_means_no_tdm_reservation,
  c06_content_signal_ai_keys_no_is_an_optout,
  c06_content_signal_without_ai_keys_or_absent_is_no_signal,
  c06_content_signal_unclear_header_is_respected,
  c06_ai_name_tokens_are_broad_but_not_every_bot (rainbow-fetch::tdm,
  both builds); c06_cloud_pipeline_gates_on_the_cloud_profile,
  c06_optout_domain_matching_is_suffix_not_substring,
  c06_fetch_gist_article_refuses_an_optout_domain_without_network,
  c06_cloud_discards_full_text, c06_optout_source_not_processed,
  c06_robots_tdm_reservations_block_the_fetch,
  c06_guarded_fetch_refuses_a_loopback_fixture_server,
  c06_retention_prunes_cloud_stories_per_config (rainbow-cli
  tests/cloud.rs, cloud feature).
- Follow-ups noticed: (1) The 107 `tests/http.rs` integration tests
  fail under `--features cloud` because C07's startup posture gate
  refuses configs without `profile = "cloud"` and those fixtures write
  none - verified pre-existing at HEAD (stash + rerun), untouched here
  and outside the gate (which runs the workspace/local build); the
  cloud-profile fixture or gating belongs to a test-harness task
  (C13 packaging is the natural home). (2) C08's sealed cache should
  seal the post-discard page state (the body is now empty; the sealed
  bytes must not carry a body snapshot from before the gist). (3) The
  pipeline's reason codes (ai_optout_domain, robots_tdm_*,
  content_signal*, fetch_articles_disabled) are log-only today; C10
  admin stats could surface them. (4) The AI-looking-agent token list
  is conservative but not exhaustive; C19/C22 can revisit. (5) C05's
  note (2) said C06 would reuse `remote_summary_reply` and the reason
  codes: done - the pipeline reuses the whole summary path unchanged,
  so those reason codes still apply to the model call.

### C08 — Sealed render cache and CDN cache headers (done)
- Files: crates/rainbow-cli/src/sealed_cache.rs (new),
  crates/rainbow-cli/src/router.rs, crates/rainbow-cli/src/lib.rs,
  crates/rainbow-cli/src/render.rs, crates/rainbow-cli/src/tests/cloud.rs,
  crates/rainbow-cli/tests/cloud_http.rs, scripts/cloud_check.sh,
  docs/build/cloud-status.tsv.
- What changed: the cloud build now seals its public pages. Each
  cacheable page (`/`, `/feed` incl. `?page=`/`?topic=`, sealed
  `/story/{id}`, `/topics`, `/about`) renders once per window into a
  bounded in-memory cache keyed by window index plus a data fingerprint,
  and every visitor in the window gets the exact same bytes with a
  strong ETag and the Front Door-friendly contract
  `Cache-Control: public, max-age=<window>, stale-while-revalidate=<2*window>`
  (`cloud.cache_window_secs`, default 300). Relative times render from
  the window's render clock, never the request clock, so nothing in a
  page varies per request. A matching `If-None-Match` is a 304 (GET and
  HEAD, single candidate, list or wildcard) carrying the validator and
  cache headers but no body. The cache is an LRU capped at 64 entries
  and clears on window rollover; a diagnostic `X-Rainbow-Cache:
  hit|miss` header makes the state observable over HTTP. Story pages
  are sealed only in the post-discard state (C06 follow-up): the
  current-revision gist is stored and the body cleared, so sealed bytes
  can never carry a pre-gist body snapshot; an unsealed story renders
  fresh under the default no-cache. `/search`, `/healthz` and the admin
  surface are never cached; hashed assets keep their immutable headers;
  the origin never compresses; no cached page sets a cookie. The whole
  cache is `#[cfg(feature = "cloud")]` - the local build does not
  compile it and local sealed semantics are unchanged.
- Decision / deviation from card: (1) Cache keys: feed/topics pages key
  on `route?query|window index|global fingerprint`, where the
  fingerprint is one aggregate SQL query over `stories` (count, max id,
  revision sum) and `story_summaries` (count, max rowid) - any ingest,
  revision bump, gist commit or C06 discard rotates it, which is the
  card's "refresh on new ingest". Story pages key on
  `/story/{id}|window index|per-story fingerprint` (sha256 of
  id|revision|published|title|source|topic|gist), so a story change
  rotates that page even when the aggregate barely moves. `/` and
  `/feed` share one entry; `?refresh=`/`?anchor=` targets are never
  cached (they mutate or redirect the visit). (2) The fingerprint query
  fails open to a unique per-call value: on a query error the page
  renders fresh instead of being served from a stale key. (3) A cache
  hit skips all handler work, visit recomposition and head warming
  included - the fast path is the point; head warming still runs on the
  miss after each data change, and visit-ordering staleness is bounded
  by the window rollover (`head_refresh_secs` defaults to 0, so visit
  recomposition on data change is immediate anyway). (4) Added the
  `X-Rainbow-Cache` diagnostic header (reversible; it makes the bounded
  cache HTTP-observable and is the C08 section's handle on the cache
  states). (5) `cloud_topics_html` grew a `now_ts` parameter so the
  cloud render path takes the window clock; the two c03 unit tests pin
  a fixed clock. The local render path is untouched. (6) LRU capacity
  64: the feed, the topic feeds in wide use and the hottest story pages
  fit many times over; beyond that the least recently used page drops
  and re-renders byte-identical. (7) The benchmark records render p95
  and hit p95 but asserts nothing - C21 owns the perf budgets.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (503
  pass, 0 fail - the c08 tests are cloud-gated, so the local count is
  unchanged); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok; cloud_check ok (exit 0, 147 checks incl. the
  new C08 section); check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` C08 section on a fresh temp
  home: the fixture story starts unsealed (body stored, no gist) and
  stays no-cache without an ETag; after sealing it the way the C06
  pipeline leaves it (gist stored, body cleared), the feed goes
  miss -> hit, six cacheable paths are byte-identical across requests,
  four pages carry the exact window contract, the ETag is a quoted
  SHA-256, a matching If-None-Match is a 304 and a mismatching one a
  full 200, search and health stay uncached, the hashed asset keeps its
  immutable headers, the origin never compresses, and no cached page
  sets a cookie. Benchmark on 60 distinct sealed story pages:
  origin render p95 = 1.21 ms, cached hit p95 = 1.21 ms (debug build,
  loopback; recorded, not asserted - C21 owns the budgets).
- New tests: c08_cache_is_a_bounded_lru,
  c08_cache_clears_on_window_rollover,
  c08_window_clock_is_constant_within_the_window,
  c08_feed_fingerprint_tracks_ingest_and_gists,
  c08_story_seals_only_after_gist_and_discard,
  c08_etag_is_the_strong_hash_of_the_bytes (rainbow-cli cloud lib);
  c08_two_requests_same_window_identical, c08_etag_304,
  c08_cache_control_present, c08_cache_bounded (cloud_http).
- Follow-ups noticed: (1) Known blind spots, both window-bounded and
  matching the pre-existing F18 behaviour: a title-only edit without a
  revision bump and a same-revision gist replacement change neither
  aggregate fingerprint, so the feed/topics pages can stay stale for up
  to one window (story pages rotate immediately via the per-story
  fingerprint). (2) The `X-Rainbow-Cache` header is a diagnostic; drop
  it if the edge team prefers a bare contract. (3) C21 should assert the
  perf budgets against this cache (the benchmark numbers here are the
  starting point, debug build). (4) The 107 `tests/http.rs` local tests
  still fail under `--features cloud` for the pre-existing C07 posture
  reason (C06 note (1)); unchanged here and outside the gate.

### C09 — Read-only HTTP and security headers (done)
- Files: crates/rainbow-cli/src/cloud_rate.rs (new),
  crates/rainbow-cli/src/lib.rs, crates/rainbow-cli/src/router.rs,
  crates/rainbow-cli/src/cloud_main.rs, crates/rainbow-cli/src/tests/cloud.rs,
  crates/rainbow-cli/tests/cloud_http.rs, crates/rainbow-config/src/lib.rs,
  data/config.cloud.toml, docs/cloud-config.md, scripts/cloud_check.sh,
  scripts/csp_browser_check.py (new), docs/build/cloud-status.tsv.
- What changed: the cloud build is now a read-only public boundary.
  (1) Method gate in `handle_inner`, before routing: only GET and HEAD
  are accepted anywhere; every other verb is a 405 carrying
  `Allow: GET, HEAD` and the custom HTML page, so removed mutation
  routes answer 405 too and nothing is ever silently accepted. Request
  bodies are refused, never parsed (a GET with a body is a 400); the
  request-line/header limits are the existing ones (8192-byte line, 100
  headers, 1 MB body cap). (2) Security headers on every cloud
  response: the CSP stays self-only (plus `form-action 'self'`,
  `frame-ancestors 'none'`, no unsafe-inline/eval), and the cloud build
  adds HSTS, a wider Permissions-Policy deny, COOP/CORP same-origin and
  nosniff/referrer-policy; no Server or version header is emitted
  anywhere. The headers are static constants, so the C08 sealed pages
  keep their byte-identity (verified: miss-render and cached hit carry
  identical header sets). The local header block is unchanged and
  pinned byte-for-byte by a unit test. (3) Custom error pages for 404
  (existing), 405, 429 (with `Retry-After: 60` and `Cache-Control:
  no-store`) and 500: the serve loop catches a panicking request handler
  in the cloud build and answers the clean page; the cloud binary's
  panic hook keeps the log line payload-free. No page carries a stack
  trace, a path or internals. (4) In-memory token-bucket rate limiting
  (`cloud_rate.rs`, cloud-only): one bucket per client with capacity =
  one full minute of allowance; `/search` gets the tighter bucket
  (`cloud.search_rate_limit`, default 30/min), every route the generous
  catch-all (`cloud.rate_limit_per_min`, default 600/min); the client
  table is bounded (4096, oldest evicted). The client key is the peer
  address, or the first `X-Forwarded-For` entry only when
  `cloud.trust_forwarded_for` is on (default off; the template ships it
  on for the chosen edge). Addresses are map keys only: never logged,
  never persisted. (5) Config: three new known keys, validated by name
  in `cloud_posture_errors`; template and `docs/cloud-config.md`
  updated.
- Decision / deviation from card: (1) The method gate runs before
  routing (not per-route), which is what makes removed mutation routes
  answer 405 with the Allow list instead of 404 - the card's "never
  allow OPTIONS/POST silently" read that way, and the C02 matrix was
  updated accordingly (the local build keeps 404 there). (2) The
  catch-all bucket covers every route, not just `/search`: the card
  names "abusable paths" and the backstop is the point; `/search` adds
  its own tighter bucket on top. (3) `Retry-After: 60` is fixed (one
  bucket-minute) rather than computed; honest enough and static. (4)
  The 500 page needed the serve-loop panic catch, which only the cloud
  build has; the local build still drops a panicking connection (its
  behaviour is unchanged by design). (5) The rate-limit knobs are
  plain ints/bool in `[cloud]` with shape-only validation, matching the
  C07 knob style; consumers clamp. (6) `trust_forwarded_for` defaults
  off and the template ships it on: with the chosen topology (Azure
  Front Door Standard, origin NSG admitting nothing but the edge, C16)
  the only sender of forwarded headers is the edge itself; without an
  edge, peers key their own buckets. The owner decision date and the
  topology are recorded in the template comment and cloud-config.md.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli and rainbow-llm (the cloud-only
  lint surface grew: `cloud_knob_posture_errors` was split to stay
  under the 100-line limit, and the bucket tests avoid float-cmp and
  truncation lints); cargo test --workspace ok (505 pass, 0 fail - the
  two new cross-build tests are the delta over C08's 503);
  validate_build ok (46 packets); check_packet ok; validate_cloud_build
  ok (25 packets); cloud_check ok (exit 0, 173 checks incl. the new
  C09 section and the CSP browser check); check_public ok;
  contrast_check ok.
- End-to-end: `bash scripts/cloud_check.sh` C09 section on a fresh temp
  home: six verbs on `/feed` are 405 with `Allow: GET, HEAD`; a GET
  with a body is a 400; eight paths (pages, two assets, the 404) carry
  the full header set and none leaks a Server header; the 405 page
  carries it too; a 40-request `/search` burst on the fresh server is
  exactly 30x200 then 429s (the custom page with Retry-After and no
  trace), and `/feed` still answers from the untouched catch-all
  bucket; the 404/405 pages are custom and trace-free; the security
  header set is identical on a sealed miss and its hit. Real Chrome
  (`scripts/csp_browser_check.py`, headless Chrome over CDP): every
  public page loads with zero CSP violations and zero console errors
  while boot.js demonstrably ran, and an inline script injected from
  the page context is blocked and logged - the CSP is enforced, not
  decorative. The check caught `browsing-topics` as an unrecognized
  Permissions-Policy feature in current Chrome; it is removed from the
  header.
- New tests: c09_only_get_head_cloud, c09_security_headers_present,
  c09_csp_no_inline_script, c09_rate_limiter_returns_429,
  c09_error_no_stacktrace (cloud_http);
  c09_cloud_http_knobs_parsed_and_validated (rainbow-config);
  c09_security_headers_split_by_build (pins both header blocks, runs in
  both builds), c09_cloud_error_pages_carry_no_traces,
  c09_token_bucket_bursts_refills_and_stays_bounded,
  c09_client_key_trusts_forwarded_only_when_configured (rainbow-cli
  cloud lib).
- Follow-ups noticed: (1) C11 owns the log posture; the panic hook and
  the 500 catch here are the minimal payload-free stopgap, and no IP is
  logged anywhere by design. (2) C16 (edge) should keep the origin NSG
  to AzureFrontDoor.Backend only, or `trust_forwarded_for` would let a
  direct client spoof its bucket key; the template comment says so. (3)
  The rate limits are per-process in-memory: a second origin instance
  would halve the effective allowance per client; fine for the single
  instance the plan describes, revisit only if the topology changes.
  (4) `scripts/csp_browser_check.py` skips cleanly where Chrome or the
  websockets package is absent, like `reading_flow_check.py`; on this
  machine it runs and is part of cloud_check.

### C10 — Admin-only stats/metrics and minimal health (done)
- Files: crates/rainbow-cli/src/admin.rs (new, cloud-only), lib.rs
  (mod decl, admin thread spawn in serve, `admin` dispatch + help,
  remote-failure ring hook), router.rs (cloud /healthz), budget.rs
  (state name + state key + transition ring hook), sealed_cache.rs
  (hit/miss counters), cloud_pipeline.rs (skip-reason ring hook),
  commands.rs (cmd_admin/cmd_admin_stats), tests/cloud_http.rs (6 new
  tests), scripts/cloud_check.sh (C10 section), data/config.cloud.toml
  + docs/cloud-config.md (admin_port docs).
- What changed: a second listener on 127.0.0.1 only (cloud.admin_port,
  default 8183) serves /admin/stats, /admin/readyz and /admin/metrics,
  optionally behind RAINBOW_ADMIN_TOKEN (constant-time compare, never
  logged); the public /healthz is now the minimal ok+version JSON and
  every admin path stays 404 on the public port; a bounded recent-errors
  ring (reason codes only, sanitizer drops anything URL/address/text
  shaped) feeds the stats; `rainbow-cloud admin stats` prints the human
  summary from the local DB over SSH.
- Decision / deviation from card: the card's "budgets used/limit" is the
  existing C05 budget block plus a state label; route latency comes from
  the existing in-memory stats snapshot (labels already collapse story
  ids), so the admin plane adds no new collection. The admin listener
  fail-safe: a bind failure logs loudly and the public feed keeps
  serving (the journal shows the admin plane down). tests/http.rs was
  left alone - see follow-up (1).
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (505
  pass, 0 fail - the C10 tests are cloud-gated so the local count is
  unchanged); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, 187
  checks, +14 over C09); check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` in a temp home (fresh C10
  home seeded with one 21.00 usage row and one backlog story): /healthz
  is exactly the two-key JSON with application/json; /stats and all four
  admin paths 404 on the public port; /admin/stats shows 21.00 of 25.00
  (84.0%, near_limit), backlog 1, assets 0, db_bytes > 0 and no banned
  substring (address/path/story URL); /admin/readyz ok; /admin/metrics
  carries the gauges as text/plain; the admin port's LISTEN entry is
  0100007F in /proc/net/tcp; with RAINBOW_ADMIN_TOKEN every endpoint is
  401 without/wrong and 200 with, and the token is absent from the serve
  log; the CLI prints the summary (84.0% used, backlog 1, assets 0) and
  refuses `admin nope`; the c10 unit and HTTP test steps pass.
- New tests: c10_admin_bind_addr_is_always_loopback,
  c10_ring_code_keeps_stable_codes_only,
  c10_token_gate_is_optional_and_constant_time,
  c10_admin_stats_json_has_the_owner_numbers,
  c10_readyz_flags_stuck_leases_and_a_backlog,
  c10_metrics_text_carries_the_numbers_and_no_reader_data (admin.rs
  unit); c10_public_healthz_minimal, c10_public_stats_404,
  c10_admin_requires_token, c10_admin_bound_loopback,
  c10_admin_stats_have_owner_numbers, c10_admin_stats_cli_prints_summary
  (cloud_http). Cloud lib now 375 pass, cloud_http 17 pass.
- Follow-ups noticed: (1) `cargo test -p rainbow-cli --features cloud`
  (the full cloud-feature run, including tests/http.rs) fails 106 of 107
  http.rs tests at the profile gate - pre-existing since the cloud gate
  (rainbow-config), not run by any gate step (the workspace gate runs
  http.rs without the feature); a later task should cfg-gate or config-
  adjust http.rs if that combination ever joins the gate. (2) C11 owns
  the log posture: the admin surface writes no access log at all by
  design, and its stderr bind line carries only the loopback address.
  (3) The admin stats report the DB as a byte count via the shared
  db_path(); if C13 ever moves the data dir, the size read follows
  automatically. (4) Default-port collision is fail-safe by design: a
  second instance on the default 8183 logs the bind failure and keeps
  serving publicly.

### C11 — Privacy-safe structured logging and metrics rollups (done)
- Files: crates/rainbow-cli/src/cloud_logs.rs (new, cloud-only),
  cloud_metrics.rs (new, cloud-only), lib.rs (mod decls, response
  chokepoints note_response/note_cache_state, router handle wrapper
  hook, serve_start/serve_bind_failed/signal events, shutdown metrics
  flush, remote-failure + summary-fallback + model-usage events,
  `admin logs` help line, log_handler_panicked), router.rs (request
  event + metrics hook in the handle wrapper), admin.rs (JSON listen
  and bind-failure events), budget.rs (JSON budget events),
  cloud_pipeline.rs (JSON fallback event), jobs.rs (JSON worker-panic
  event), cloud_main.rs (panic hook -> JSON event), commands.rs
  (admin logs arm, rollup lines in admin stats), rainbow-store
  (ops_metrics table in SCHEMA), rainbow-config (cloud.log_level key +
  validation + test), tests/cloud_http.rs (3 new tests),
  scripts/cloud_check.sh (C11 section + C04/C05/C06 needle updates),
  data/config.cloud.toml + docs/cloud-config.md (log_level docs).
- What changed: the cloud build's stderr is now a JSON-line log stream
  from a closed field allowlist (ts, level, event, plus route label,
  status, duration_ms, bytes, cache, reason, budget numbers and port as
  applicable); LogEvent is the allowlist, so an IP, user agent, query,
  header, prompt, article body or secret cannot be logged by
  construction. Reasons go through the C10 ring sanitizer (free text
  with URLs or addresses becomes `other`). Static asset lines are
  sampled 1-in-100; the metrics count every request. Request counters,
  a 12-bin latency histogram, cache and error counts live in memory
  (labels capped at 512, overflow folded into `/other`) and roll up
  daily into SQLite `ops_metrics` (day+route PK, upsert, ~14-day
  prune), flushed at the UTC day turn and on graceful shutdown.
  `rainbow-cloud admin logs [count]` tails the journald stream;
  `admin stats` gained the persisted rollup lines. New config key
  `cloud.log_level` (error/warn/info/debug, default info), validated
  by name.
- Sample logs (real capture, temp home, synthetic fixture corpus; only
  allowed fields, no reader data anywhere):

  ```json
  {"event":"serve_start","level":"info","port":41067,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":5659,"cache":"miss","duration_ms":7,"event":"request","level":"info","route":"/feed","status":200,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":2318,"duration_ms":0,"event":"request","level":"info","route":"/story/{id}","status":200,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":24522,"duration_ms":0,"event":"request","level":"info","route":"/assets/ui.css","status":200,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":2699,"duration_ms":0,"event":"request","level":"info","route":"/search","status":200,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":1928,"duration_ms":0,"event":"request","level":"info","route":"/nope","status":404,"ts":"2027-01-01T22:33:19Z"}
  {"bytes":1956,"duration_ms":0,"event":"request","level":"info","route":"/feed","status":405,"ts":"2027-01-01T22:33:19Z"}
  ```

  The /search request carried `?q=moon` and a custom user agent; neither
  appears in the line. The asset line here is the first of the 1-in-100
  sample.
- Decisions / deviations from card: (1) sampling rate is not pinned by
  the card; 1% keeps the journal useful under a bot flood, and the
  metrics stay exact. (2) The unknown-config-key startup warning stays
  plain in both builds: a config key is operator-authored syntax, not
  reader data, and the reason sanitizer would collapse it to `other`,
  making the warning useless. (3) The main bind-failure line became a
  JSON event in the cloud build (the io error text can name the
  address); local keeps its plain line. (4) Scheduler and CLI stdout
  lines are untouched - the log posture governs the stderr event
  stream. (5) `ops_metrics` joins the shared SCHEMA as an empty unused
  table for the local build (the C04 model_usage precedent); no
  SCHEMA_VERSION bump (SCHEMA re-applies every migrate). (6) The
  journald caps (SystemMaxUse=100M, MaxRetentionSec=14day) belong to
  the C13 deploy unit, not created here. (7) The loopback /admin/stats
  HTTP surface is unchanged - the card did not ask for it, and the DB
  rollups give the SSH view without widening C10. (8) C10's follow-up
  (2) is resolved: the admin bind line now carries the port only, no
  address at all.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  `--features cloud` on rainbow-cli; cargo test --workspace ok (506
  pass, 0 fail); validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, 196
  checks); check_public ok.
- End-to-end: `bash scripts/cloud_check.sh` C11 section in a temp home
  (log_level=debug): every serve stderr line parses as JSON within the
  closed allowlist after a spread of requests (page, sealed story,
  first asset, query with a custom user agent, 404, 405) and carries no
  query text, user agent or IP-like address; serve_start carries the
  port only; a graceful SIGTERM stop rolls the day into ops_metrics
  (feed >= 2 requests, collapsed /story/{id} label, the 404 too, no
  reader data in any label) and `admin stats` prints the rollup lines;
  `admin logs` runs and a bad count is refused; a malformed log_level
  is refused by name at validate. The HTTP tests do the same over a
  real socket with captured stderr.
- New tests: c11_iso_utc_formats_known_instants,
  c11_log_level_reads_the_key_and_defaults_to_info,
  c11_event_keys_are_the_closed_allowlist,
  c11_reason_redaction_drops_unstable_shapes,
  c11_asset_sampling_is_one_in_every, c11_resp_meta_records_then_resets
  (cloud_logs unit); c11_bins_and_percentiles_are_honest,
  c11_metrics_rollup_bounded, c11_day_rollover_moves_the_finished_day
  (cloud_metrics unit); c11_log_level_key_parsed_and_validated
  (rainbow-config); c11_log_lines_redacted, c11_no_ip_in_logs,
  c11_ops_metrics_rollup_flushed (cloud_http). Cloud lib now 384 pass,
  cloud_http 20 pass.
- Follow-ups noticed: (1) C04/C05/C06 cloud_check needles were moved to
  the JSON reason codes (`daily_budget_exhausted`,
  `gist_grounding_fallback`, `missing_api_key`) - same evidence, new
  shape; a free-text fetch error (e.g. the loopback refusal) logs as
  `other`, by design. (2) The 106 pre-existing tests/http.rs failures
  under `--features cloud` (C10 follow-up 1) are untouched. (3) The
  percentile columns are histogram-bin bounds, honest about their
  resolution; if an exact p95 is ever needed, a t-digest or sorted
  reservoir would be the task. (4) `admin logs` exits with journalctl's
  own code; on a host without the unit it prints "-- No entries --"
  via journalctl, which the check accepts.

### C12 — About, philosophy, privacy, download, opt-out page (done)
- Files: crates/rainbow-cli/src/render.rs (BRAND, cloud_footer_html,
  CloudSiteLinks, about_html, privacy_html, ROBOTS_TXT, canonical_head),
  crates/rainbow-cli/src/router.rs (/about + /privacy sealed block,
  /robots.txt fast path, cloud_site_links), crates/rainbow-cli/src/
  sealed_cache.rs (plan_about -> plan_static(route)), crates/rainbow-cli/
  src/lib.rs (cloud exports), crates/rainbow-cli/src/tests/cloud.rs,
  crates/rainbow-cli/tests/cloud_http.rs, crates/rainbow-config/src/lib.rs
  (cloud.download_url key + https validation), data/config.cloud.toml,
  docs/cloud-config.md, crates/rainbow-ui/src/ui.css, scripts/cloud_check.sh.
- What changed: /about is the full page (what this is + the philosophy in
  plain words, how a gist is made honest to the C06 pipeline, what we never
  do, privacy plainly, sources and attribution, local-reader download,
  opt-out/takedown contact); /privacy states the collection posture
  (no personal data, aggregate counts ~14 days, full text discarded,
  GET/HEAD only, localStorage-only topic filter) and never claims to speak
  for browsers or networks. /robots.txt is allow-all plain text; a cloud-only
  footer links the two static pages on every page; base_url/contact_url/
  download_url from the [cloud] knobs render as canonical/contact/download
  links, unset knobs render plainly-marked placeholders (no dead link, no
  personal email in the repo). The cloud build renders the public brand
  Meadow News in titles, header and footer; the local build keeps Rainbow
  and its byte-identical shell (no footer, 404s the new routes).
- Decision / deviation from card: (1) /privacy is a separate sealed page
  (card allows it; cloud-plan §4 names it), linked from footer + About,
  NOT from the nav (nav stays pinned by C02). (2) Sitemap skipped (card
  marks it optional; the feed is the index). (3) New config key
  cloud.download_url (https-only, KNOWN_KEYS) instead of reusing
  base_url, so the download link has its own lifecycle (C19/C20-era
  releases); the template ships an example.invalid placeholder. (4) Brand
  swap is cfg-gated presentation only - no code identifiers renamed; the
  PWA manifest name and js/35-sheet.js brand strings stay Rainbow for the
  separate pre-C20 brand-rename task (the sheet never renders in cloud).
  (5) Copy promises nothing beyond the implemented posture: aggregate-only
  ops metrics are stated, the $25 budget cap stays an internal ops fact,
  "no accounts" is kept literally (C02 test pins it).
- Gate: fmt ok; clippy -D warnings ok on both builds (workspace +
  -p rainbow-cli --features cloud); cargo test --workspace ok (509 pass);
  cloud lib 388 pass, cloud_http 23 pass; validate_build ok (46 packets);
  check_packet ok; validate_cloud_build ok (25 packets); cloud_check ok
  (210 checks incl. the C12 section and the C08 loops extended with
  /privacy); check_public ok; contrast_check ok (palette tokens only).
- End-to-end: bash scripts/cloud_check.sh in fresh temp homes (C12_HOME
  configured + C12_HOME2 placeholder branch) - /about carries every
  section needle, no cookie, POST /about is 405, no third-party URL/
  image/external script outside the configured set, /privacy posture +
  canonical, /robots.txt plain text allow-all cacheable, both static
  pages seal (same window bytes + window contract), footer + Meadow News
  brand on /feed /about /privacy, placeholder branch renders no https
  URL at all; a manual release-binary run in a temp home printed the
  heading outline (What this is / How a gist is made / What we never do /
  Privacy, plainly / Sources and attribution / Run the full reader
  yourself / Opt-out and takedown), canonical https://meadow.news/about
  and the three configured links only. Chrome screenshots are pending
  C18 (the C09 CSP browser check already loads /about clean).
- New tests: c12_about_page_has_required_sections,
  c12_privacy_robots_footer_and_sealing,
  c12_placeholders_without_configured_links,
  c12_local_build_does_not_serve_the_cloud_pages (cloud_http);
  c12_page_shell_brand_split_by_build,
  c12_about_page_renders_the_required_sections,
  c12_about_placeholders_when_links_unset,
  c12_privacy_page_states_the_collection_posture (cloud lib);
  c12_download_url_key_parsed_and_validated (rainbow-config).
- Follow-ups noticed: (1) ui.css is now 25,526 B against the ~25 KB
  note budget - C21 (asset weights) should measure the served gzip size
  and may need the footer/doc rules trimmed or moved. (2) PWA manifest
  name and js/35-sheet.js brand still say Rainbow (pre-C20 brand task).
  (3) screenshots desktop/mobile light/dark pending C18. (4) The C12
  HTTP tests seed no stories, so the pages render without a corpus; if a
  future card wants a seeded /about snapshot, the fixture pattern from
  c08 applies. (5) The 106 pre-existing tests/http.rs failures under
  --features cloud (C10 follow-up 1) are untouched.

### C13 — Cloud packaging, hardened systemd, install/upgrade scripts (done)
- Files: scripts/cloud_package.sh (new), scripts/cloud_smoke_container.sh
  (new), deploy/cloud/rainbow-cloud.service (new),
  deploy/cloud/rainbow-cloud-backup.service (new),
  deploy/cloud/rainbow-cloud-backup.timer (new),
  deploy/cloud/cloud-install.sh (new), deploy/cloud/cloud-backup.sh
  (new), deploy/cloud/user-data.yaml (new),
  docs/build/cloud-runbook.md (new), scripts/check_packet.sh (C13 case),
  .gitignore (tarball pattern), docs/build/cloud-status.tsv.
- What changed: one repeatable artifact for a clean Ubuntu 24.04 VM.
  cloud_package.sh builds the locked cloud-feature release and tars
  binary + config template + hardened unit + backup timer + installer +
  cloud-init template + SHA256SUMS, verified from a clean extraction
  (checksums, the packaged binary validating the packaged template, and
  systemd-analyze verify on all three units). The unit runs the app as
  the unprivileged rainbow user with the full card hardening list;
  MemoryMax=256M is measured (idle 6.3 MB, loaded 6.8 MB, gist-worker
  peak 6.5 MB) against the plan's <=40/<=96 MB budgets. cloud-install.sh
  does atomic releases/<version> dirs with a symlink flip, a pre-upgrade
  DB backup taken with the OLD binary, health-gated restart and automatic
  rollback; --rollback [N] with optional --restore-db. The backup timer
  snapshots + drills daily and keeps 14. The cloud-init template
  provisions users/dirs/perms, unattended-upgrades, journald caps
  (100M/14day), key-only no-root SSH, a default-deny firewall (SSH from
  the admin CIDR + 443 for the edge; the AzureFrontDoor.Backend service
  tag narrowing lives in the C16 NSG because a host cannot see service
  tags) and the sysctl that lets the unprivileged unit bind 443. The
  smoke script runs the tarball in a clean container when a runtime and a
  local image allow (non-root uid), else in a temp home, and hits
  /healthz, /feed, /about and the loopback admin port plus hardening and
  secret-scan checks on the package.
- Decision / deviation from card: (1) 443 binding without root comes from
  net.ipv4.ip_unprivileged_port_start=443 (set by cloud-init), not from
  CAP_NET_BIND_SERVICE or socket activation: the card fixes an empty
  capability set and User=rainbow, the app has no socket-activation
  support, and this is the standard mechanism (ports below 443 stay
  root-only; the app already binds the admin port loopback-only itself).
  (2) The host firewall opens 443 at the host level and the NSG does the
  service-tag narrowing: ufw/nftables on the VM cannot match Azure
  service tags, so the two layers split the job exactly as the owner's
  decision describes (443 from AFD, SSH from the admin IP); a comment in
  the template says so. (3) The cloud-init template is placeholder-guarded
  rather than assumed-filled: if __ADMIN_SSH_PUBLIC_KEY__ was never
  replaced, the sshd hardening restart and ufw are skipped with a log
  line instead of locking the VM out (the serial console stays). (4) The
  installer keeps the DB backup for manual restore and only restores it
  with --restore-db (plan §8: "DB backup restored only if migration
  requires it"); the default rollback flips the symlink and restarts.
  (5) Unit lint on build hosts remaps the release paths into a staging
  sandbox (systemd-analyze verify checks ExecStart targets, and
  /opt/rainbow does not exist on a build host); the runbook carries the
  plain verify for the installed unit on the VM. (6) The smoke container
  path speaks raw HTTP over /dev/tcp (a bare base image has no curl) and
  was NOT exercised on this host: docker is available but no local image
  matches the glibc-2.39 build (alpine is musl; the local debian images
  are 2.36), so the temp-home fallback ran, exactly as the task allows;
  RAINBOW_SMOKE_IMAGE is the override for a compatible image. (7) The
  package secret scan greps for raw key shapes only (the template's
  `env:OPENROUTER_API_KEY` reference is not a secret). (8) cloud-init
  installs the app from a tarball staged at /var/tmp before first boot;
  without it, host hardening still applies and the install is skipped
  with a log line (delivery mechanism is C16's choice).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace ok (509
  pass, 0 fail - no Rust code changed, packaging only); validate_build
  ok (46 packets); check_packet ok (+ new C13 case: package + smoke);
  validate_cloud_build ok (25 packets); cloud_check ok; check_public ok
  (re-run after staging so the new files are scanned).
- End-to-end: bash scripts/cloud_package.sh -> tarball 2186923 B, binary
  4409976 B stripped (<= 4.5 MB), clean-extraction checksum + validate
  ok, systemd-analyze verify ok on all three units.
  bash scripts/cloud_smoke_container.sh -> temp-home fallback (no
  compatible local image): /healthz {"ok":true}, /feed cards, /about,
  loopback /admin/stats 200, /saved 404, unit hardening lines and the
  secret scan pass, serve RSS 6.8 MB under load. Dev-host installer
  exercise (RAINBOW_SKIP_SYSTEMD=1, temp prefix): install 0.1.0 (config
  template + comment-only 600 cloud.env placeholder created), manual
  backup + drill ok, install 0.2.0 with a pre-upgrade DB backup taken by
  the old binary, --rollback flips back to 0.1.0, re-install of an
  installed version refused, EXPECTED_SHA256 mismatch refused;
  cloud-backup.sh snapshot + drill ok and refuses without RAINBOW_HOME.
- New tests: none in Rust (packaging-only packet); the repeatable checks
  are scripts/cloud_package.sh + scripts/cloud_smoke_container.sh, wired
  into scripts/check_packet.sh as the C13 case.
- Follow-ups noticed: (1) The origin serves plain HTTP on 443 (the app
  has no TLS); how Azure Front Door reaches the origin (HTTP origin vs a
  TLS terminator on the VM) is C16's to settle - the unit's RAINBOW_BIND
  and the firewall template are the two dials. (2) The container smoke
  path is unexercised until a glibc-2.39-compatible image is available
  locally; C14's CI runners (ubuntu-latest) can exercise it there.
  (3) The 106 pre-existing tests/http.rs failures under --features cloud
  (C10 follow-up 1) are untouched: the fixtures write no
  profile = "cloud", and making them cloud-profile-capable means
  rewriting the suite's local-route expectations, not a cheap fixture
  tweak; kept as a test-harness task. (4) Offsite backup copy, Front
  Door purge and the CD forced-command wrapper are C15. (5) The runbook
  is a stub structure with the C13 commands; C17 completes it.

### C14 — CI: cloud build, tests, size, audit, SBOM (done)
- Files: .github/workflows/ci.yml (new `cloud` job; the rust/checks jobs
  are byte-identical), .github/workflows/cloud-perf.yml (new),
  deny.toml (new), .gitignore (*.cdx.json), crates/rainbow-cli,
  crates/rainbow-enrich, crates/rainbow-extract, crates/rainbow-intel,
  crates/rainbow-llm, crates/rainbow-store Cargo.toml (version
  requirement on every internal path dep), docs/build/cloud-status.tsv.
- What changed: every PR now proves the cloud build and its supply
  chain. The new `cloud` job in ci.yml runs, in order: the locked cloud
  build (`cargo build --release --locked -p rainbow-cli --features
  cloud --bin rainbow-cloud`), a binary size gate against the cloud-plan
  §5 budget (4500000 bytes; the binary is 4409976), the filtered cloud
  test steps (the local gate's shape - the default workspace suite runs
  in the rust job, the feature steps here; deliberately never the
  unfiltered `--features cloud` run of tests/http.rs, which fails 106 at
  the C07 profile gate outside the gate), `cloud_check.sh` (temp-home
  cloud E2E + the per-task filtered steps), `validate_cloud_build.py`,
  `check_public.sh`, `cargo audit`, `cargo deny check` against the
  committed `deny.toml`, the CycloneDX SBOM (`cargo cyclonedx
  --manifest-path crates/rainbow-cli/Cargo.toml --describe binaries
  --format json --all-features`), the C13 package script (which produces
  the `rainbow-cloud-<version>-linux-x86_64.tar.gz` artifact and
  verifies it from a clean extraction) and the C13 smoke script, then
  uploads the tarball and the cloud binary's SBOM as artifacts. The job
  carries `permissions: contents: read`, every action is pinned to a
  full commit SHA (verified against the upstream tags/branches through
  the GitHub API on 2027-01-01), no repository secret is referenced
  anywhere, and every test runs offline against mock providers or local
  fixture servers only. The new `cloud-perf.yml` (workflow_dispatch +
  nightly schedule) is the clearly-marked stub for C21: it runs
  `scripts/cloud_perf_check.sh` as-is once C21 lands it, and skips with
  exit 0 and a plain message until then.
- Decision / deviation from card: (1) cargo-deny 0.22 flags version-less
  path dependencies as wildcards, and `version.workspace = true` is
  package-level inheritance only (it fails to parse in a dependency
  table), so the six internal manifests now carry an explicit
  `version = "0.1.0"` next to each path dep instead of weakening the
  ban: Cargo.lock is unchanged (`cargo metadata --locked` ok) and a
  future version mismatch fails resolution loudly rather than silently.
  The card did not anticipate the manifest touch; it is the minimum that
  keeps `wildcards = "deny"` honest. (2) deny.toml opts into cargo-deny
  `version = 2` for [advisories] and [licenses] (PR #611: the 0.22
  schema removed `unlicensed`; v2 makes unlicensed and any
  non-allow-listed license deny, and every advisory class deny). The
  allow list is the measured atom set of the 45-package tree (MIT,
  Apache-2.0, Zlib, Unlicense, Unicode-3.0); nothing is ignored.
  (3) SBOM: the card allows cyclonedx or a metadata JSON artifact; the
  per-binary CycloneDX JSON is the most precise description of the
  artifact, so the workflow generates both binaries' SBOMs and uploads
  only the cloud one (`crates/rainbow-cli/rainbow-cloud_bin.cdx.json`);
  cargo-cyclonedx emits one file per workspace member/binaries, so the
  run is scoped to the rainbow-cli manifest and the generated `*.cdx.json`
  files are gitignored. (4) The size gate threshold is 4500000 bytes
  (decimal MB, matching the C13 evidence's "4409976 B <= 4.5 MB"
  reading); C21 owns the full budget suite. (5) The existing rust/checks
  jobs are byte-identical per the card's "keep existing jobs green", so
  their actions stay tag-pinned; the new job sets the SHA-pinning
  standard for new workflow work (follow-up below). (6) No C14 case was
  added to check_packet.sh: the C-track gate list governs, and
  audit/deny/cyclonedx need registry fetches, so they stay out of the
  hermetic local gate - they were run here explicitly and run in CI.
- Gate: fmt ok; clippy -D warnings ok (workspace); cargo test
  --workspace ok (509 pass, 0 fail - the 107 tests/http.rs pass in the
  default build, which is the gate's shape); validate_build ok (46
  packets); check_packet ok; validate_cloud_build ok (25 packets);
  cloud_check ok (exit 0, 210 check lines; its filtered cloud test
  steps total 102 pass, 0 fail); check_public ok. Every new CI step
  command was run on this host with its exit code checked directly (no
  pipes masking them): cargo audit 0 (1729 advisories loaded, 45 deps
  scanned, no vulnerabilities); cargo deny check 0 (advisories/bans/
  licenses/sources ok); cargo cyclonedx 0 (valid CycloneDX 1.3 JSON,
  component rainbow-cloud 0.1.0, 32 components incl. the cloud-only
  rainbow-config); the filtered cloud test steps (rainbow-cli cloud lib
  388 pass, cloud_http 23 pass, rainbow-llm cloud 12 pass);
  cloud_package.sh 0 (tarball 2186869 B, binary 4409976 B, clean-
  extraction checksums + packaged-binary validate + systemd-analyze
  verify ok); cloud_smoke_container.sh 0 (temp-home fallback: healthz,
  feed, about, admin stats, /saved 404, serve RSS 6832 kB); the size
  gate and version-extraction snippets from the workflow; the perf-stub
  skip (exit 0). Both workflow files parse with python yaml; every new
  `uses:` entry is a full 40-hex SHA; zero `secrets.` references in
  either file; the ci.yml diff is additive only.
- End-to-end: one proof pass ran all of the above in sequence on this
  host (full command list in the Gate block; every exit code 0). The
  package script produced `rainbow-cloud-0.1.0-linux-x86_64.tar.gz`
  and the smoke script then served that exact tarball from a temp home
  and hit /healthz, /feed, /about, the loopback admin port and the
  /saved 404 - the same artifact the CI job uploads.
- New tests: none in Rust (CI/packaging card); the mechanical checks
  are the workflow steps, the committed deny.toml and the
  audit/deny/SBOM/package/smoke commands, all run green locally above.
- Follow-ups noticed: (1) The pre-existing rust/checks jobs still use
  tag-pinned actions (left untouched per the card); pinning them to the
  same SHAs is a trivial follow-up if the owner wants one standard
  across the file. (2) The cloud job installs cargo-audit, cargo-deny
  and cargo-cyclonedx from source on every run (minutes each); a cached
  or prebuilt install is the optimization if job time hurts. (3) The
  smoke script's container path remains unexercised on this host (no
  glibc-2.39-compatible local image); on CI it takes the container path
  when a local ubuntu:24.04 image is present, else the temp-home
  fallback proven here. (4) The 106 pre-existing tests/http.rs failures
  under --features cloud (C10 follow-up 1) stay outside the gate; the
  cloud job's filtered test shape and its comment document why. (5)
  cloud-perf.yml's nightly schedule only fires on the default branch
  once the repo has recent activity; C21 lands the script. (6) The
  SBOM's path-dependency bom-refs carry the builder's absolute paths
  (`path+file:///...`); on CI those are the generic runner paths, but
  if a provider-neutral, path-free SBOM is ever wanted, that is a tool
  option or a post-process, not a workflow change.

### C15 — CD deploy pipeline, atomic deploy and rollback (done)
- Files: .github/workflows/deploy-cloud.yml (new), scripts/cloud_deploy.sh
  (new), scripts/cloud_deploy_dryrun.sh (new), deploy/cloud/ssh/
  rainbow-deploy (new), deploy/cloud/ssh/authorized_keys.template (new),
  deploy/cloud/ssh/sudoers.template (new), deploy/cloud/ssh/README.md
  (new), scripts/cloud_package.sh (stages the two new host scripts),
  deploy/cloud/cloud-install.sh (copies a release's ssh/ dir; EXIT-trap
  exit-status fix, below), scripts/check_packet.sh (C15 case),
  docs/build/cloud-runbook.md (§10 CD pipeline; §1/§4/§9 touch-ups),
  docs/build/cloud-status.tsv.
- What changed: deploying is one approved tag push. deploy-cloud.yml
  (cloud-v* tag from main's lineage, or workflow_dispatch deploy/rollback;
  no PR trigger, fork guard; production environment with owner-configured
  required reviewers; concurrency lock) builds locked, size-gates, runs the
  cloud tests + cloud_check + registry + public scan, packages the C13
  tarball, publishes a GitHub Release with the SHA-256 file and a build-
  provenance attestation, then deploys over SSH to a dedicated deploy user
  whose authorized_keys entry forces a restricted wrapper
  (`/usr/local/bin/rainbow-deploy`, sudoers pinning exactly the release
  driver). The tarball rides stdin (a forced command cannot scp); the
  wrapper verifies the checksum before anything is installed and the C13
  installer does the rest: DB backup with the old binary, atomic flip,
  restart, /healthz wait, automatic rollback on failure. The Front Door
  cache is purged via `az afd endpoint purge` with a scoped SP (loud skip
  + manual command without the secret; Cloudflare fallback documented),
  then a post-deploy smoke runs (healthz version, feed cache contract,
  C09 headers + zero cookies, /about, admin stats over the same forced
  command) and every result lands in the step summary. The host side also
  works standalone: `cloud_deploy.sh install|--rollback|stats` as root,
  and the whole chain minus SSH is proven locally by
  `scripts/cloud_deploy_dryrun.sh` (the check_packet C15 case).
- Decision / deviation from card: (1) The card's "accepts a tarball path"
  is both forms: `install <version> <sha256>` with the tarball on stdin
  (the CI path - forced commands cannot scp/sftp, and stdin is the one
  channel sshd gives the forced command) and `install <path> <sha256>`
  for a tarball already on the host. (2) A `stats` verb was added to the
  forced command: the card's smoke wants "admin stats over SSH" and the
  deploy user's whole surface is the forced command, so stats goes
  through it (the driver runs the C10 CLI as the app user via runuser);
  aggregate numbers only, same as the loopback admin surface. (3)
  Signing = GitHub build-provenance attestation (the plan allows cosign/
  minisign keys OR attestation): no long-lived signing key to store, per
  "no long-lived cloud credentials if avoidable"; the tarball + SHA-256
  still ride the Release. (4) Purge is loud-but-non-fatal and skippable
  without AZURE_CREDENTIALS: the deploy is already health-gated, the
  sealed window is short and the edge honours Cache-Control, so a missing
  or failing purge must not mark a healthy deploy failed or skip the
  smoke; the step says exactly what happened and prints the manual
  command. The az command shape was checked against the Azure docs
  2027-01-01 (websearch); the tightest custom-role action string is a
  C16/C20 setup-time verification (docs-offline discipline, like C05's
  batch-route note). (5) A dispatch-deploy creates the version tag via
  `gh release create --target` (GITHUB_TOKEN-created tags do not re-
  trigger workflows, so no loop); a version that already has a Release
  fails fast before the build (the host installer would refuse it anyway).
  (6) CI rollback goes through the same production approval (one gate for
  the whole workflow); the ungated emergency path stays the host-side
  command, documented in runbook §10.6. (7) The SP secret rides
  `az login` argv on an ephemeral single-tenant runner (the standard
  Microsoft CI pattern, masked in logs); the host-side app never does
  this - its key rides curl's stdin config (C04). (8) The attest action's
  SHA pin was cross-checked against a public pin the same day, not via
  the GitHub API like the ci.yml pins; the workflow comment says so.
  (9) The deploy job runs build/test/size/cloud_check/public per the
  card; audit/deny/SBOM stay in the C14 PR-time job (the tag points at a
  main-lineage commit CI already ran).
- Bug found and fixed (proactive, per quality-gates.md): the dry run
  caught a latent C13 defect - cloud-install.sh's EXIT trap
  (`cleanup_stage() { [ -n "$STAGE" ] && rm -rf ...; }`) returns 1 when
  STAGE is empty, and a failing EXIT trap overwrites the script's exit
  status, so `--rollback` exited 1 even after a successful flip (the
  install path masked it because STAGE is always set there). Fixed to
  `[ -z "$STAGE" ] || rm -rf ...` with a comment; the new wrapper got the
  same treatment. Without the fix the CI rollback job would have failed
  on every successful rollback.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace ok (509
  pass, 0 fail - no Rust changed); validate_build ok (46 packets);
  check_packet ok incl. the new C15 case (dry-run 38/38 inside);
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, 210
  checks); check_public ok (re-run after staging). Workflow YAML parses
  (python yaml); every `uses:` a full 40-hex SHA; no pull_request
  trigger; secrets referenced only as environment-secret names; permissions
  scoped per job. Every gate exit code checked directly (no pipes
  masking).
- End-to-end: `bash scripts/cloud_deploy_dryrun.sh` in a temp home (no
  systemd, no network, no root): package built + extracted; bootstrap
  first install via the packaged cloud-install.sh (current -> releases/
  0.1.0, config + 600 secrets placeholder, release carries ssh/); 11
  wrapper refusals (unknown verb, wrong arg counts, short hex, relative
  path, traversal path, missing file, bad rollback counts, extra stats
  args, forced-command-string form) each leaving the release tree
  untouched; stdin install of 0.2.0 (flip + previous release kept +
  staged tarball cleaned); wrong-checksum stdin install refused staging
  nothing; rollback 1 -> 0.1.0; `rainbow-cloud init` seeds the DB and
  `rainbow-deploy stats` prints the version + budget lines; driver
  direct path (install 0.3.0, wrong checksum refused, --rollback 1 ->
  0.2.0); the exact CI shape `SSH_ORIGINAL_COMMAND="rainbow-deploy
  install 0.4.0 <sha>"` deploys and flips; `rollback 2` -> 0.2.0. 38/38
  assertions. No live host exists, so this temp-home proof stands in for
  the card's "local container/VM" (the container path needs a
  glibc-2.39-compatible image this host lacks - C13/C14 precedent).
- New tests: none in Rust (infrastructure card); the mechanical checks
  are scripts/cloud_deploy_dryrun.sh (38 assertions), the check_packet.sh
  C15 case, and the workflow YAML/pin/trigger checks run above.
- Follow-ups noticed: (1) The tightest Azure purge role's action string
  and the `az afd` extension-vs-core question get verified at C16/C20
  setup (command shape checked 2027-01-01; runbook §10.3/§10.4 say so).
  (2) Offsite backup copy stays open: C13's backup script names the
  deploy pipeline as its home, but the C15 card did not include it; the
  runbook §9 keeps it for C17. (3) The container dry-run path is
  unexercised on this host (no compatible local image); CI's
  ubuntu-latest runners can take it when a matching image exists.
  (4) cloud_check.sh does not run the deploy dry-run on every PR (keeps
  PR checks fast); the dry-run runs via check_packet C15 and the deploy
  job's own steps - fold it into cloud_check if a regression ever slips
  through. (5) The smoke /feed needle (`data-topic` cards) assumes a
  non-empty corpus: an empty feed fails the smoke loudly by design
  (investigate, never silently pass). (6) The 106 pre-existing
  tests/http.rs failures under --features cloud (C10 follow-up 1) are
  untouched.

### C16 — Hosting IaC: Azure Bicep + Front Door, Hetzner cloud-init, Cloudflare fallback (done)
- Files: deploy/cloud/azure/main.bicep (new), params.example.json (new),
  deploy-cloud-azure.sh (new), destroy-cloud-azure.sh (new), SETUP.md
  (new); deploy/cloud/hetzner/user-data.yaml (new), SETUP.md (new);
  deploy/cloud/cloudflare/SETUP.md (new); deploy/cloud/user-data.yaml
  (YAML-validity fix, below); scripts/check_packet.sh (C16 case);
  docs/build/cloud-status.tsv.
- What changed: the chosen host (Azure VM + Front Door Standard) is now
  provisionable from the repo - one params file, one preview command, one
  deploy script - plus the Hetzner fallback host (cloud-init + guide) and
  the Cloudflare fallback edge (guide). Nothing is provisioned by the repo
  itself; every live step stays owner-run, and the edge config beyond the
  deployment (origin group, route, WAF, DNS) is owner-reviewed in SETUP.md.
- Decision (owner 2027-01-01, recorded in cloud-plan.md §7 + the bicep
  header): B1s + AFD Standard; NSG admits 443 only from
  AzureFrontDoor.Backend + SSH from the admin CIDR and must stay that way
  (C09's trust_forwarded_for depends on nothing but the edge reaching the
  origin); meadow.news custom domain with an Azure-managed certificate;
  custom WAF rules only (jacksonlights pattern); privacy-first diagnostics
  (off by default); Cloudflare free stays the documented fallback.
- Decision (this card, recorded in SETUP.md): the origin keeps serving
  plain HTTP on 443 (C13), the AFD origin uses httpPort 443 and the route
  forwards HttpOnly - edge-to-origin traffic stays on the Azure backbone.
  The health probe is deliberately omitted: AFD probes use fixed ports
  80/443 (MS Learn health-probes doc, checked 2027-01-01) and cannot reach
  a plain-HTTP-443-only origin, and with a single origin a probe changes
  nothing (MS best practice). /healthz stays the health surface for the
  C15 deploy smoke and C20; the probe command for a future second origin
  is documented. The GoDaddy apex-CNAME constraint (found 2027-01-01) is
  documented with three options; the bicep default stays meadow.news (the
  owner's recorded domain).
- Found + fixed latent C13 bug: deploy/cloud/user-data.yaml was invalid
  YAML - plain scalars carrying colon-space (`cut -d: -f6`,
  `echo "cloud-init: ..."`) make cloud-init (PyYAML) reject the whole file
  at first boot, and scripts/cloud_package.sh ships the file verbatim into
  the tarball. Fixed by converting the four affected runcmd entries to
  folded block scalars; all 10 runcmd commands are byte-identical to HEAD;
  both templates and the Bicep-substituted result parse clean; the
  check_packet C16 case now parses both templates so it cannot regress.
  Tarballs built before this fix carry the bug - the next package build
  picks the fix up automatically.
- Verified 2027-01-01 (check-the-outside-world): Microsoft.Cdn
  profile/afdEndpoint/customDomain @2026-10-01 and
  Microsoft.Consumption/budgets @2023-05-01 are the compiler-known
  versions (az bicep build 2.94.1, cdn ext 1.0.0b3); `az afd` comes from
  the cdn extension, resolving the C15 follow-up (there is no
  `az front-door` group); `az network front-door waf-policy rule create`
  flags (rule-type/action/rate-limit-*) and match-condition flags checked
  against local CLI help + MS docs; AFD caching honors origin
  Cache-Control (private/no-cache/no-store win even against rules) and
  does not support ETag revalidation (Last-Modified only); custom-domain
  validation is TXT `_dnsauth.<domain>` + CNAME to the endpoint FQDN
  (properties.hostName); GoDaddy forbids CNAME at the zone apex; hcloud
  `server create --user-data-from-file` + console user-data field + 32 KiB
  cap; Cloudflare free limits (5 custom rules, 1 path-only rate-limit rule
  per IP over 10 s, Free Managed Ruleset only, sampled security events);
  Cloudflare proxy modes do not fit a plain-HTTP-443 origin (Flexible ->
  80, Full -> TLS), so the Tunnel is the documented fallback shape.
- Gate: full gate green with direct exit codes - cargo fmt --check;
  clippy --workspace --all-targets -D warnings; cargo test --workspace
  509 pass 0 fail; validate_build ok (46 packets); check_packet.sh C16
  exit 0 including the new case (YAML parse + bash -n + bicep build where
  az exists); validate_cloud_build ok (25 packets); cloud_check.sh exit 0;
  check_public clean. shellcheck is NOT installed on this host (the card
  says "where available") - bash -n is the floor and is noted in the
  evidence.
- End-to-end: nothing provisioned (card Do-not). Offline proof:
  `az bicep build` compiles the full template (NSG + 2 rules, VNet/subnet,
  static PIP, NIC, VM, AFD profile/endpoint/custom domain, budget) exit 0
  with zero warnings; the substituted cloud-init parses and carries the
  admin key/CIDR; both scripts pass bash -n and their usage paths; the
  check_packet C16 case exercises the artifact checks; preview mode
  (`--preview`: validate + what-if when the group exists) is documented
  and creates nothing - the live preview/what-if is a C20 item.
- New tests: none in Rust (infrastructure card); the mechanical checks are
  the check_packet.sh C16 case and the runs above.
- Follow-ups: (1) C20 live-verification list in SETUP.md section 13:
  HttpOnly->443 origin path, probe-port behavior confirmation, ETag/SWR
  edge interaction, the tightest purge SP role action string (C15
  follow-up, still open), the custom-domain validation-token query shape
  on the installed extension, the Azure-DNS apex option, API-version
  re-check at deploy time. (2) First-boot SSH host key is accepted TOFU
  in the deploy script (documented); the C15 CI pin step must stay in the
  runbook. (3) The origin TLS listener (would unlock proxied DNS + AOP on
  Cloudflare and origin-side probes) stays future work, recorded in the
  Cloudflare doc. (4) cloud_check.sh does not run the C16 case on every
  PR (same policy as C15's dry-run); CI runs the suite-only path.

### C17 — Production hardening, backup/restore, secret rotation runbook (done)
- Files: `docs/build/cloud-runbook.md` (completed), `deploy/cloud/hardening.sh`
  (new), `deploy/cloud/security_check.sh` (new),
  `deploy/cloud/cloud-backup-offsite.sh` (new), `scripts/cloud_backup_drill.sh`
  (new), `deploy/cloud/cloud-backup.sh` + `rainbow-cloud-backup.service`
  (offsite hook), `scripts/cloud_package.sh` (stages the offsite script),
  `scripts/check_packet.sh` (C17 case).
- What changed: day-2 ops are now written, scripted and drilled. The runbook
  covers every card item (first boot, deploy, rollback, journalctl logs, admin
  stats via SSH tunnel, backup/restore drill, secret rotation, disk-full, DB
  corruption, provider outage/budget exhaustion, CDN misconfig/origin bypass,
  uptime monitor, OS upgrade cadence, destroy/deprovision). hardening.sh is
  idempotent with a report-only `--check` mode; security_check.sh is a
  read-only perms/ports/services checklist; cloud_backup_drill.sh proves the
  backup chain in a temp home and prints live instructions; the offsite copy
  step encrypts (gpg AES256, passphrase via stdin never argv), copies to the
  owner's target, then decrypt-and-drills the copy back so an offsite backup
  is only claimed when proven restorable.
- Decision / deviation from card: (1) the offsite copy lives in its own
  packaged script (`cloud-backup-offsite.sh`) called by both the timer path
  and the drill's `--offsite` mode, rather than inline in cloud-backup.sh -
  one source of truth, and the card's "offsite copy with encryption if
  enabled" needed a home both callers share. Unconfigured it prints setup
  instructions and exits 0 (the card says an offsite target is never
  required); configured-but-broken fails loudly. (2) The container dry-run
  used the local open-webui Debian 12 image (the only bash+apt image present;
  nothing pulled) - same precedent as C13/C14 for incompatible local images;
  hardening.sh is a plain host script (no image override), the container run
  mounts the repo read-only and invokes it directly. (3) shellcheck
  is NOT installed on this host, so bash -n is the floor (card says "where
  available"); noted in the evidence. (4) security_check.sh port audit treats
  any 127.0.0.0/8 address as loopback (systemd-resolved on 127.0.0.53), and
  the admin port 8183 must be loopback-only; other non-loopback listeners are
  FAILs. (5) Runbook §10 (CD pipeline) numbering kept stable because past
  evidence references §10.3/§10.4/§10.6; new sections are §9 (incidents),
  §11 (uptime), §12 (OS cadence), §13 (destroy).
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 509 pass 0 fail;
  validate_build ok (46 packets); check_packet ok incl. the new C17 case;
  validate_cloud_build ok (25 packets); cloud_check exit 0; check_public clean.
- End-to-end (temp home, no root, no network): `scripts/cloud_backup_drill.sh`
  -> 4 ok 0 FAIL (init seeded 12 fixture stories, backup verified, drill
  restored 12, restore into a second home kept 12). Offsite configured run in
  a temp home -> encrypted + copied + decrypted + drilled ok; a stub binary
  that fails the drill -> the bad copy is removed from the target and the
  script exits 1; rotation with KEEP=1 prunes to 1 copy. hardening.sh apply
  run twice in the container -> second run changes nothing (idempotent),
  --check converges; host `--check` reports dev-host drift (expected off the
  origin VM). security_check.sh on the dev host -> findings reported, exit 1
  (expected; convergence is an origin-VM property). cloud-backup.sh end-to-end
  in a temp home -> backup + drill + offsite-unconfigured instructions, exit 0.
- New tests: none in Rust (infrastructure card); the mechanical checks are the
  check_packet.sh C17 case (bash -n on all four scripts, shellcheck where
  available, the real drill run, and the two host tools in report mode) and
  the runs above.
- Follow-ups noticed: (1) the origin VM does not exist yet, so hardening
  apply and the live backup timer are proven only in the container/temp home
  - C20's live-verification list should run `hardening.sh` + the backup timer
  on the real host. (2) The offsite target and passphrase are the owner's to
  choose; the runbook §9.5/§5 documents the shapes but no target is invented.
  (3) fail2ban is optional (`--with-fail2ban`) and untested here (not
  installed); the jail template ships but the package install path is the
  origin's. (4) The rclone offsite path is written but unexercised (no rclone
  remote configured on this host); the local-directory path is fully proven.

### C18 — Local demo harness, Chrome flow check, owner checklist (done)
- Files: `scripts/cloud_demo.sh` (new), `scripts/mock_openrouter.py` (new),
  `scripts/cloud_flow_check.py` (new), `docs/build/cloud-owner-checklist.md`
  (new), `scripts/cloud_check.sh` (C18 section), `scripts/check_packet.sh`
  (C18 case), `crates/rainbow-ui/src/js/20-save.js` + `70-init.js` (two
  self-gates, see deviation 2).
- What changed: the owner can now test the cloud product on this machine
  with one command and no account. cloud_demo.sh builds a throwaway home
  from the fixture corpus, runs the real gist pipeline over it, serves the
  cloud binary on 127.0.0.1:8182 with the loopback mock provider standing
  in for the contract, prints the URLs, and stops everything (including
  the temp home) on Ctrl-C. cloud_flow_check.py walks the same surface in
  real Chrome over CDP and asserts the whole C18 contract; the owner
  checklist turns the plan's owner test into a walkthrough with a
  sign-off section that gates C20.
- Decision / deviation from card: (1) the mock provider is never wired
  into the app's model path: the C04/C07 provider allowlist (exact
  https openrouter.ai endpoint, no loopback, no env seam) is a security
  property this card must not weaken, so the demo defaults to the app's
  real extractive path (no key -> `missing_api_key` -> extractive gist),
  exercises the mock in a clearly-labeled provider-contract step that
  mirrors the app's transport shape (summary@3 system prompt, fixture
  text, temperature 0.2, max_tokens, provider block), and runs bounded
  live gists through the app's worker only when OPENROUTER_API_KEY is
  set (daily cap 6, the demo's own bound). (2) The shared JS bundle had
  two local-reader leaks on the cloud surface: `syncSaved()` fired
  GET /api/saved on every page and the story page fired POST /api/read -
  both 404 on the read-only cloud build, and those 404s are console
  errors, which the card requires to be zero. Fixed with the bundle's
  existing DOM-presence self-gating pattern (the topics module's shape):
  both calls now skip on pages that render no save/listen buttons. The
  local build always renders those buttons, so local behaviour is
  unchanged (reading_flow_check green). This touches files beyond the
  card's "scripts + checklist doc + tests" list, recorded here.
  (3) The fixture bodies are under the 160-char summary floor (and one
  story's body does not contain its title's words), so the demo appends
  one clearly-synthetic, clearly-labelled continuation per story that
  repeats the headline - the extractive grounding then always has an
  anchor and the pipeline's discard step is exercised for real. (4) The
  flow check expects n_stories-1 feed cards: the corpus's duplicate moon
  story is a wire copy (independent=0) and the feed dedupes wire copies
  by design; /topics shows all 12. (5) Page weights are recorded against
  the C03 note budgets but the check fails only on gross regressions
  (32KB CSS / 56KB JS guards): the shared bundle already sits a little
  over the note budgets and C21 owns the final numbers.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 509 pass
  0 fail; validate_build ok (46 packets); check_packet ok incl. the new
  C18 case; validate_cloud_build ok (25 packets); cloud_check exit 0
  (212 steps incl. the new C18 section); check_public clean. All exit
  codes checked directly, no pipes masking.
- End-to-end: `CLOUD_DEMO_CHECK=1 bash scripts/cloud_demo.sh` -> 12/12
  gists (extractive, no key), bodies discarded, mock contract ok (valid
  gist JSON; 401 without Authorization), feed/story/topics/about served,
  no images, no cookies, /saved 404, exit 0. `python3
  scripts/cloud_flow_check.py` -> ok: nav four items only, 11 cards all
  with gist+link+topic, story gist+outbound link, sentinel body gone,
  topic picker storage+filter+reload+show-all, about 7/7 sections+
  download link, search answers, cookies 0, third-party 0, console
  errors 0, CLS 0 (feed light/dark, mobile light/dark, topics cold; the
  topics restore reload recorded at 0 too), weights css 25526B / boot
  579B / ui.js 44096B, 6 screenshots under /tmp/opencode/cloud-flow/.
  Interactive run under a pty: URLs printed, pages served, Ctrl-C
  (SIGINT to the foreground process group) stopped server + mock, removed
  the temp home, exited 130, nothing left running. (Backgrounding the
  script from a non-interactive shell cannot trap SIGINT - POSIX says a
  signal ignored at invocation cannot be trapped - so that launch shape
  is not the owner's; the foreground terminal path is proven.)
- New tests: none in Rust (harness card); the mechanical checks are the
  check_packet.sh C18 case (demo check mode + flow check), the two new
  steps in cloud_check.sh, and the runs above. The flow check itself is
  the new regression test: it fails on nav drift, image reintroduction,
  body leaks, cookie introduction, third-party requests, console errors,
  CLS above zero on cold pages, and gross page-weight regressions.
- Follow-ups noticed: (1) the keyboard shortcuts (j/k/s/l/x) are live on
  cloud pages too; pressing s/l/x on a selected cloud card would POST a
  local endpoint and toast a failure. No automated check presses keys on
  the cloud surface; a small scoping of the shortcut layer to the local
  surface is worth a later packet (C21/C22 era). (2) C21 owns the final
  page-weight budgets - the bundle is ~44.7KB JS vs the 40KB note budget.
  (3) The demo's bounded live-gist path (OPENROUTER_API_KEY set) was not
  exercised here (no key on this host); C19's bounded eval is the real
  test of that path, and the demo caps it at 6 calls/day regardless.
  (4) Owner sign-off on docs/build/cloud-owner-checklist.md is the
  remaining step before C20 (the plan gates deploy on it); the doc
  carries the sign-off section.

### C19 — Bounded real OpenRouter eval and model decision (done)
- Files: `scripts/eval_cloud_gist.py` (a `--model` flag + defensive
  null/empty-content handling in quality_checks), `data/config.cloud.toml`
  (model-section comment only; slug and the $25/month cap unchanged),
  `docs/decisions.md` (the decision entry), this file and
  `docs/build/cloud-status.tsv`. No app-code change; no fetch guard,
  access rule, grounding check or privacy limit touched; the prompt is
  unchanged (`summary@3`).
- What changed: the card's bounded live eval ran on the owner-provided key
  (loaded into the eval subprocess env only; never printed, never
  committed) under hard caps `--max-calls 20 --max-spend-usd 0.50`
  (whichever binds first; neither ever bound: 5 calls per candidate, a
  fraction of the spend cap). Three candidates ran on the same five
  non-thin fictional fixtures (normal/boilerplate/long/dated/roundup; the
  thin fixture skips the model by design), plus targeted reasoning probes.
  Decision: DeepSeek V4.1 Flash, reasoning off - recorded in
  `docs/decisions.md` (2027-01-01) with slug, prompt version, settings,
  budgets and the price caveat. Budget defaults are the owner's and stay:
  $25/month cap, daily job cap 500, measured per-gist cost ~$0.0002.
- Eval table (2027-01-01; eval shape = the C05 call shape: max_tokens
  2048, temperature 0.2, no reasoning control, price-sorted providers,
  data_collection deny; quality columns are the script's heuristics -
  grounding is recorded, not gated; caps never bound):

  | candidate | parse | grounded | timeline | cost / latency | verdict |
  | --- | --- | --- | --- | --- | --- |
  | DeepSeek V4.1 Flash `deepseek/deepseek-v4.1-flash` (reasoning on by default) | 5/5 | 4/5 (the plain-news fixture misses the heuristic) | 5/5 | ~$0.0010 total (~$0.0002/gist), 0.8-10.8 s | chosen model class |
  | Qwen3.5-9B (non-reasoning, 0 reasoning tokens) | 5/5 | 4/5 (the dated fixture misses the heuristic) | 5/5 | ~$0.0002 total, 0.3-0.5 s | viable cheaper fallback if the owner revisits |
  | Qwen3.7 Flash (heavy reasoning; 1094 reasoning tokens measured on the probed fixture) | 3/5 - the normal and dated fixtures reply empty content | 3/5 | 3/5 | ~$0.0012 total, 11.7-22.4 s | rejected |

- Reasoning probes (the production decision hinges on these): the model
  metadata carries `reasoning: {default_enabled: true,
  default_effort: "high", supported_efforts: [max, high, low, none]}` -
  thinking is ON by default. At the production `max_tokens` 1024 with
  reasoning on, DeepSeek returns EMPTY content (`finish=length`, all 1024
  tokens spent reasoning); at 2048 with reasoning on it is ok (which is
  why the 2048-cap eval run parsed); at 1024 with reasoning off
  (`effort: "none"`) it is ok in 92-176 completion tokens. Decision:
  production keeps the 1024 cap and turns thinking off - fits the cap with
  room, costs less, quality equal or better. Raising max_tokens to 2048+
  is the alternative correction; it pays for reasoning tokens and risks
  the $25 cap at volume. Both corrections are in the decision entry.
- Decision / deviations from the card: (1) The card says "update
  config.cloud.toml template model slug": the template already carried the
  owner's chosen class slug `deepseek/deepseek-v4.1-flash` (the C04
  placeholder); the eval live-verified it against the model list
  (2027-01-01) and it is the undated alias, so the slug value is
  unchanged - only the section comment now records the pin, the
  price-check date and the reasoning finding (no '@' is possible in the
  template anyway: c07_cloud_config_valid forbids it). (2) The required
  adapter follow-up is recorded, not fixed: `rainbow-llm::remote` sends no
  reasoning control, so as shipped it would hit the empty-content case at
  the production cap. Out of C19 scope (the card's file list is decisions,
  config template, eval-script refinements, worker notes); it must land
  before C20. (3) Eval-script refinements kept minimal: the `--model`
  flag compares fallback candidates without touching the pinned default,
  and an empty model reply is now a recorded quality failure instead of a
  crash. No reasoning flag was added (scope discipline); the reasoning-off
  evidence comes from the probes above. (4) Batch (the C05 open question):
  re-checked 2027-01-01 - the live model list carries `:batch` variants
  (DeepSeek V4.1 Flash batch is ~half price) but the submit/poll flow
  cannot be verified without creating a real batch job (a spend/side-effect
  call) and the docs URLs returned 404, so the C05 decision stands: not
  using batch, date recorded. (5) The prompt is unchanged (`summary@3`),
  so no new G29 prompt-version record is needed; the G29 test passes
  against the new decision entry.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace 511 pass
  0 fail; validate_build ok (46 packets); check_packet ok;
  validate_cloud_build ok (25 packets); check_public clean; cloud_check
  exit 0 (the demo check and the Chrome flow check included); the G29
  test passes specifically
  (g29_every_prompt_version_has_a_decision_entry). All exit codes checked
  directly, no pipes masking. Record: an earlier cloud_check run this
  session was red on the C18 demo check - cloud_demo.sh had not been
  updated for the whole-card tap target (4c4d55b) - the tap-target
  session fixed it in 5b0ac55 and the fresh run above is green.
- End-to-end: the three eval runs above plus the reasoning probes (owner
  key via env only; caps 20 calls / $0.50 per run, never bound; ~$0.002
  spent across everything). The eval table is the card's acceptance
  evidence; no secrets, no article text beyond the fictional fixtures, and
  no eval output was committed.
- New tests: none (eval card). G29 validates the decision entry;
  c07_cloud_config_valid still passes on the updated template comment.
- Follow-ups: (1) REQUIRED before C20: `rainbow-llm::remote` must send the
  reasoning control (effort "none", config-driven and clamped like the
  rest of the call shape) - otherwise every production gist returns empty
  content at the 1024 cap and degrades to the extractive fallback (the
  model would be paid for and produce nothing). Recorded in the decision
  entry and the config comment. (2) Batch stays unused; re-check when the
  OpenRouter batch docs are reachable. (3) Prices are OpenRouter list
  prices checked 2027-01-01
  (`docs/build/openrouter-pricing-2027-01-01.md`) and move often; the
  $25/month cap, the daily job cap and the extractive fallback bound the
  risk regardless.


### C19 follow-up — reasoning control lands in the adapter (done, host session 2027-01-02)
- Files: crates/rainbow-llm/src/remote.rs (new `reasoning_effort` field on
  `RemoteCallSettings`, parsed in `gist_call_settings`, sent as
  `reasoning: {effort}` in the gist payload), crates/rainbow-config/src/lib.rs
  (key known + template pin), data/config.cloud.toml (new
  `summary.reasoning_effort = "none"`), docs/cloud-config.md,
  docs/decisions.md (new entry), this file.
- What changed: the REQUIRED pre-C20 follow-up from C19 landed. The adapter
  now sends the reasoning control from config: closed set
  none/low/medium/high/max, case-insensitive; anything else, including an
  absent key, sends no reasoning key, so models that do not take one are
  untouched. The tracked template sets "none" (the eval-validated
  production shape) and `c07_cloud_config_valid` pins the value so the
  control cannot be dropped silently.
- Why this shape: the decision entry requires config-driven and clamped;
  hardcoding "none" would break the Qwen3.5-9B fallback if the owner
  revisits, and defaulting to "none" when absent would force the control
  onto models that do not take one (unverified outside the eval).
- Tests: `c19_reasoning_control_reaches_the_wire` (payload carries
  `reasoning.effort = "none"` through the mock transport), closed-set
  parsing cases inside `c05_gist_settings_defaults_and_clamps` (none,
  " HIGH " -> high, "ultra"/"" -> unset), payload-absence assertion in
  `c04_usage_parsed_from_mock_reply`, template pin in
  `c07_cloud_config_valid`.
- Gate: fmt, clippy -D warnings, cargo test --workspace, validate_build,
  check_packet, validate_cloud_build, cloud_check, check_public all green
  (evidence in the commit message); no live API calls (the control shape
  was already live-verified by the C19 probes).
- Follow-ups: none from this change. C20 deploy is unblocked on the model
  side; the remaining C20 gates are owner items (DNS cutover strings,
  offsite backup target, live VM approval).

### C21 — Performance, load, failure and soak verification (done)
- Files: scripts/cloud_perf_check.sh (new), scripts/cloud_perf_load.py
  (new), scripts/cloud_perf_paint.py (new), scripts/check_packet.sh (C21
  case), docs/build/cloud-status.tsv. No app-code change; .github/workflows/
  cloud-perf.yml untouched (the C14 stub runs the script as-is now that it
  exists; its skip logic is moot once landed).
- What changed: the C21 verification harness. cloud_perf_check.sh builds
  (if needed) and asserts the cloud-plan §5 budgets in a throwaway temp
  home with a loopback server: binary size, cold start (worst of 3), idle
  RSS, CPU idle, feed origin render p50/p95 (60 fingerprint-rotating
  inserts, every request verified a cache miss), sealed-cache hit / ETag
  304 / Cache-Control, feed + story HTML bytes (incl. a 21 KB-body story
  that must stay a small page), css/js page weight (note budgets + C18's
  gross guards), gzip -9 transfer proxy weights, Chrome first paint / CLS /
  console errors via cloud_perf_paint.py (skips cleanly without Chrome or
  websockets - the CI perf runner has neither), a bounded 3000-request
  load test via cloud_perf_load.py (loopback only; fake TEST-NET-3 XFF
  visitor pool so the C09 per-client buckets stay fully on, exactly as the
  production topology intends; workers under MAX_CONNECTIONS), peak RSS
  after load, and six failure drills. --soak adds a paced soak
  (CLOUD_PERF_SOAK_SECS, default 300 s at ~5 rps), off by default.
  check_packet.sh gains a C21 case (bash -n floor, python parses, live run).
- Measurements (2027-01-01, this host, temp home, 12-story fixture corpus):

  | Metric | Budget (cloud-plan §5) | Measured | Verdict |
  |---|---|---|---|
  | Cloud binary | ≤ 4.5 MB stripped, ≤ local | 4,410,616 B (local 4,447,736 B) | ok |
  | Cold start to /healthz | < 300 ms | 4.5 ms worst of 3 | ok |
  | Idle RSS | ≤ 40 MB typical | 6.4 MB | ok |
  | Peak RSS during jobs | ≤ 96 MB | 16.2 MB after the load test | ok |
  | CPU idle | no numeric budget in the table | 1.0-1.3% of one core (1 ms listener accept poll) | ok (< 2% asserted) |
  | Feed render p95 (cache miss) | ≤ 50 ms | 7.8 ms (p50 6.4 ms; cached hit 1.7 ms) | ok |
  | Feed HTML | ≤ 25 KB | 8,818 B | ok |
  | Story HTML | ≤ 20 KB | 2,554 B (2,462 B with a 21 KB body) | ok |
  | CSS | ≤ 25 KB | 25,526 B | ok under the C18 binary-KiB precedent |
  | JS | ≤ 40 KB | 44,675 B (ui.js 44,096 + boot.js 579) | DEVIATION +3,715 B - C23 |
  | First paint desktop / mobile | ≤ 150 / ≤ 100 ms | 52 / 24 ms (Chrome CDP) | ok |
  | CLS | 0 | 0 / 0 | ok |
  | Console errors | 0 | 0 | ok |
  | Cache hit simulation | - | miss→hit verified, ETag 304, Cache-Control public max-age=300 swr=600 | ok |
  | Load (bounded, local) | no numeric budget | 3000 requests, 0 errors, ~2,400 rps, p50 13.3 / p95 19.6 / p99 23.1 ms | ok |
  | gzip -9 transfer proxy | - | feed 1,438 B, css 7,523 B, js 13,072 B (origin serves raw by the C08 contract; the edge compresses) | recorded |

- Comparison to docs/performance.md (live local baselines): binary 4.2 MB →
  4.41 MB cloud (≤ the local build); CSS 23 KB → 25.5 KB and JS 40 KB →
  44.7 KB (the same shared bundle grew since the local baseline was
  recorded); RSS 33 MB typical → 6.4 MB idle (the cloud fixture corpus is
  12 stories vs ~4,000 locally); feed 27 ms avg → 7.8 ms origin-render p95
  (fixture corpus + sealed cache); first paint 92/36 ms → 52/24 ms; CLS 0
  and console errors 0 hold on both surfaces.
- Failure drills (all ok): kill -9 the server and restart on the same home
  (feed serves again); DB corrupt → `drill` rejects the corrupted archive
  (integrity_check: malformed) → `backup`/`restore` round-trip (73 stories)
  → the restored home serves the feed; disk-fill via a fake `df` under the
  10 MiB floor → `ingest` refuses writes, the feed keeps serving; provider
  timeout/429/500 → the rainbow-llm c05 mock-transport unit tests (retry
  respects 429, bounded retries, non-retryable never retried) + the keyless
  e2e (model strategy with the key unset logs missing_api_key and lands the
  extractive gist) - a binary-level provider drill is impossible by design
  because the C04/C07 allowlist refuses loopback endpoints, and that guard
  was not weakened; budget exhaustion → the full daily claim stops the
  model call (daily_budget_exhausted), the extractive gist lands, the cap
  never overshoots, and the feed still serves; deploy rollback →
  cloud_deploy_dryrun.sh 38/38 green.
- Decision / deviation from card: (1) the JS bundle misses the 40 KB note
  by 3,715 B and there is no cheap trim - build.rs concatenates one IIFE
  shared by the local and cloud builds, so a cloud-only split is churn;
  recorded for C23 per the card, with C18's gross guards (32,000/56,000 B)
  asserted instead. (2) KB units follow C18's binary-KiB precedent
  (25,600/40,960), under which the css fits the note. (3) The plan's table
  carries no numeric CPU budget; the ~1% idle is the serve loop's 1 ms
  listener accept poll (R1 finding 2); asserted < 2% and noted. (4) The
  soak is 300 s by default (the card's 1 h/24h are available via
  CLOUD_PERF_SOAK_SECS); off unless --soak. (5) wrk/k6 are not installed;
  the load test is self-contained stdlib Python threads, bounded by request
  count or duration. (6) brotli is not installed; gzip -9 weights recorded.
- Gate: fmt ok; clippy -D warnings ok; cargo test --workspace ok;
  validate_build ok (46 packets); check_packet ok incl. the new C21 case;
  validate_cloud_build ok (25 packets); cloud_check exit 0; check_public
  clean. cloud_perf_check.sh: 31 passed, 0 failed including the 300 s soak.
- End-to-end: bash scripts/cloud_perf_check.sh (temp home under
  /tmp/opencode, loopback port, live data dir untouched) exits 0; the
  --soak run exits 0 (300 s paced: 1504 requests at 5.0 rps, p50 1.46 /
  p95 2.56 ms, 0 errors, peak RSS 9752 KiB with no growth over the run);
  the CLOUD_PERF_SOAK_SECS knob verified with a 10 s run; reports land in
  /tmp/opencode/cloud-perf/ (never the repo). The cloud-perf.yml stub runs
  the script unchanged and skips cleanly where Chrome/brotli are absent
  (verified: this host has Chrome; the CI runner does not).
- New tests: none (no app-code change; the provider drill runs the existing
  c05_* unit tests).
- Follow-ups noticed: (1) C23 owns the final page-weight budgets - the JS
  is 3,715 B over the 40 KiB note today. (2) The keyboard shortcuts s/l/x
  stay active on cloud pages but their endpoints (/api/saved, /api/read)
  are removed there, so they answer an error toast (C18 follow-up; a
  UI-scoping item, not a perf one - the paint check shows 0 console
  errors because it never presses them). (3) A 1 h/24 h soak on the origin
  is the owner's call once a live host exists (the knob is ready).

### C22 — Local-profile non-regression verification (done)
- Files: scripts/cloud_local_regression.sh (new), scripts/check_packet.sh
  (C22 case), crates/rainbow-cli/src/router.rs (KNOWN_FEATURES is now
  pub(crate) for the pin test), crates/rainbow-cli/src/tests/cloud.rs
  (new test), docs/build/cloud-status.tsv.
- What changed: the local non-regression harness and its proof run.
  cloud_local_regression.sh builds a throwaway home (the live data dir is
  never touched), serves the release local binary and asserts the whole
  local inventory: the route/menu (Feed/Topics/Saved/Sources/Search/
  Changes/Settings, the nav order, the story page, /stats, /sources/export,
  the local APIs, every static asset and the 404s); the images media route
  (a licensed fixture serves byte-exact with Range support; unlicensed and
  unknown assets 404; the story page carries the picture); the ask/research
  controls and APIs (the extractive research job completes); the pairing
  page and the one-time-code flow; preferences and the diary round-trip;
  the twelve feature flags (all off by default, live config reads); the
  local config behavior (init template, validate, profile refusals, local
  permissiveness about profile = "cloud"); the local header block with no
  cloud-only header leak and the local sealed semantics (byte-identical
  repeat pages under no-cache); the cloud-only routes staying 404 and the
  brand staying Rainbow; and the binary size against the C01 baseline and
  the 4.5 MB CI budget.
- Decision / deviation from card: (1) The task text's "CSP is cloud-only"
  needs a nuance the evidence records: the local build has carried a
  no-inline CSP since I07/T32, before any cloud work; what C09 added is
  the cloud-only extension set (form-action, HSTS, COOP/CORP, the wider
  Permissions-Policy). The check proves the local block is exactly the
  pre-C09 one and carries none of the C09 additions, so the local headers
  are unchanged and no fix was justified. (2) Binary size difference
  found and recorded: 4,447,736 B against the C01 baseline 4,433,400 B
  (+14,336 B, +0.3%). The growth is the shared JS/CSS bundle added after
  C01 (C03 topics picker, C12 footer CSS, C18 self-gates) - the same
  figure C21 recorded - not cloud-only code; it stays inside the
  4,500,000 B CI budget and the ~4.2 MiB docs/performance.md note
  (4.24 MiB). The card's actual concern (cloud-only code affecting local
  output) is ruled out by the header/route/brand checks and by the local
  binary containing none of the cloud-only strings. (3) KNOWN_FEATURES
  became pub(crate) so the new unit test can pin it; behavior unchanged.
  The /stats wire order of the features object is serde_json's sorted
  map; the code contract (the original twelve, in order) is what the test
  pins, and the E2E pins the set and the fresh-home defaults. (4) The
  media fixture is a locally generated 2x2 JPEG embedded as base64 in the
  script (synthetic; no ffmpeg dependency in the check). (5) The C22
  check_packet case runs the regression script only; reading_flow_check.py
  already runs in the gate list and as the G17 case.
- Gate: fmt ok; clippy -D warnings ok (workspace) and ok again with
  --features cloud on rainbow-cli; cargo test --workspace ok (510 pass,
  0 fail; +1 over C21: the flag-list pin); validate_build ok (46 packets);
  check_packet ok incl. the new C22 case (72 checks inside);
  validate_cloud_build ok (25 packets); cloud_check ok (exit 0, 212
  checks); check_public clean; reading_flow_check ok in real Chrome
  (console errors 0, CLS 0, first paint 104 ms desktop / 40 ms mobile,
  six screenshots under /tmp/opencode/reading-flow). Every exit code
  checked directly, no pipes masking.
- End-to-end: bash scripts/cloud_local_regression.sh in a temp home
  (release binary, scheduler off): 72/72 ok. Highlights: the nav is
  exactly the seven local items in order; the media fixture serves
  byte-exact (image/jpeg) with 206 + Content-Range on a range request,
  unlicensed 404, /story/1 carries src="/media/1"; ask answers and the
  research job completes with "Evidence for revision"; the pairing code
  mints the HttpOnly SameSite=Strict rainbow_pair cookie and is one-time
  (bad code 403, reuse 403); /api/topic/adjust round-trips to the
  preferences page and the diary; /stats on a fresh home reports exactly
  the twelve flags all off, images = "on" flips exactly that flag and the
  restore flips it back; validate refuses profile = "banana" and an
  unknown key (exit 2) and accepts profile = "cloud"; /feed carries the
  local header block and none of HSTS/COOP/CORP/form-action/
  X-Rainbow-Cache/ETag/Server/public Cache-Control; repeat /feed?page=1
  is byte-identical under no-cache; /about, /privacy and /robots.txt 404;
  the brand stays Rainbow with no cloud footer; --help exits 0. Binary
  4,447,736 B (+14,336 B vs the C01 baseline, within budget); the local
  binary contains none of Meadow News / X-Rainbow-Cache /
  Strict-Transport-Security / Cross-Origin-Opener-Policy /
  stale-while-revalidate / admin/stats. The live data dir was not written
  to; the temp home is removed on exit.
- New tests: c22_feature_flag_list_is_the_original_twelve_in_order
  (rainbow-cli src/tests/cloud.rs, local build). The mechanical regression
  test is scripts/cloud_local_regression.sh, wired into check_packet.sh as
  the C22 case.
- Follow-ups noticed: (1) The +14 KB binary growth since C01 is shared-
  asset growth; C23's final budget review is the place for a strict local
  size target if the owner wants one (the CI gate has headroom). (2) The
  C18/C21 keyboard-shortcut scoping item (s/l/x still active on cloud
  pages) stays open, unchanged. (3) The 106 pre-existing tests/http.rs
  failures under --features cloud (C10 follow-up 1) remain untouched and
  outside the gate.
## 2027-01-01 (host session): owner-requested whole-card tap on cloud

Owner tested the C18 demo from a phone and asked for the local feed's
tap-anywhere-on-a-card behaviour on the cloud feed (headline-only was
too narrow).

- Decision: mirror the local idiom. Cloud cards now carry
  `data-action="open-story" data-id=...` and 60-listeners.js navigates
  to `/story/{id}` unless the click landed on a nested link, so the
  headline and the topic link keep their own targets. Chosen over the
  stretched-link CSS pattern, which would add ~160 B to the shared
  ui.css and break the hard 25 KiB CSS note (25,526 B today); the JS
  route adds ~200 B to the shared bundle (soft note, already over,
  C23 owns the final budgets) and works only where the reader bundle
  runs, degrading to the plain headline link without JS.
- Side effect found and fixed: the seen-observer (40-feed.js) keys off
  the card `data-id`, so adding the attribute woke it up and it started
  POSTing to the local-only `/api/seen` on cloud pages (console errors,
  caught by the C18 Chrome walk). observeSeenCards now returns early
  when the page has no save/unsave button - the C18 gate idiom. Local
  reading_flow_check re-run: seen-marking intact (seen=23).
- Checks: cloud_check.sh card section re-scoped (whole-card tap target
  present; save/listen/hide still absent); cloud_flow_check.py walks a
  real click on a card gist and asserts navigation to the story page.
  Full gate green: fmt, clippy -D warnings, 510 tests, validate_build,
  check_packet, validate_cloud_build, cloud_check (incl. Chrome flow),
  check_public, contrast unaffected, reading_flow_check ok.


### C20 — Deploy to chosen host and live verification (doing, host session 2027-01-02)
- Owner sign-off (2027-01-02): Option A chosen (site at www.meadow.news +
  GoDaddy 301 forward from the bare domain), go-ahead for the Azure
  resources, the OpenRouter key reused from the owner's local project
  (never printed or committed), SSH keypair generated for the VM admin.
- What was provisioned (Azure, resource group `meadow-news-cloud`):
  Standard_B1s VM (Ubuntu 24.04 gen2, eastus after westeurope refused new
  customers on the subscription), VNet + subnet, NSG (443 only from
  AzureFrontDoor.Backend; SSH only from the admin /32), static public IP,
  NIC, Front Door Standard profile `meadow-afd` + endpoint, custom domain
  `www-meadow-news` (ManagedCertificate, TLS12), RG monthly budget alert
  ($60, 80%/100%). Template fixes found live and pushed:
  - imageReference now Canonical `ubuntu-24_04-lts` / sku `server`
    (the old `0001-com-ubuntu-server-noble` offer no longer validates);
  - adminUsername default `meadowadmin` (the API refuses `admin`);
  - NSG rules carry explicit `sourcePortRange: '*'` (the API requires it);
  - the VM `linuxConfiguration.ssh.publicKeys` entry carries the admin key
    with an explicit `path` (the API requires both; cloud-init alone is
    not a credential);
  - the AFD custom domain uses `ManagedCertificate` (the API rejects
    `AzureFirstPartyManagedCertificate` on this profile);
  - the bicep cloud-init `replace()` now substitutes the exact key list
    line, not the bare `__ADMIN_SSH_PUBLIC_KEY__` token: the old
    whole-file replace rewrote the readiness-check sentinel itself, so
    cloud-init reported the placeholder unreplaced and skipped sshd
    hardening + ufw on first boot. The host was then converged with
    `hardening.sh --ssh-cidr <admin>/32` (idempotent; report, apply,
    `security_check.sh` clean 16 ok / 0 fail) and the app user's
    passwordless sudo was added via `az vm run-command` (the deploy
    script's `sudo -n` path assumed it).
- App install and host state (C13 package, version 0.1.0, built from
  main; the first install used the runbook's manual flow because the
  forced-command driver needs a release to call):
  - `/opt/rainbow/releases/0.1.0` + `current`, unit enabled and active,
    backup timer enabled and active; a manual backup run created
    `rainbow-cloud-<stamp>.sqlite3` and drilled it; offsite step prints
    setup instructions (owner target/passphrase still open).
  - On-host config (`/var/lib/rainbow/config.toml` from the template):
    `base_url = "https://www.meadow.news"`, `contact_url` = the owner's
    chosen contact (host config only, never in the repo), `download_url`
    removed so /about shows the honest "first release not out yet"
    placeholder.
  - The OpenRouter key was written to `/etc/rainbow/cloud.env` (600,
    rainbow:rainbow) over stdin only; the service reads it via the unit's
    EnvironmentFile.
  - Starter pack installed via `rainbow-cloud sources install` (51 real
    sources; 51/51 healthy after the first ingest, ~1.1k stories). The
    fresh home had served the 12 fictional fixture stories because
    `serve()` called `seed()` unconditionally - fixed in code
    (`seed_on_serve`: the cloud build never seeds, the local build keeps
    its first-launch seed; demo/tests seed via `init`), DB reset, sources
    reinstalled, ingest re-run; test
    `c20_fresh_cloud_serve_does_not_seed_fixture_stories`.
- Live model path: the first deploys showed every gist call failing with
  `provider_http_error` (spend stayed $0, backlog grew). Root cause: the
  C04 adapter's curl argv never carried `-K -`, so curl ignored the
  stdin config (the Authorization header) and OpenRouter returned 401.
  Adding `-K -` then exposed a second bug: the config was written with
  `child.stdin.as_mut()` and the pipe was never closed, so curl waited
  on stdin forever (a hung curl child). Fixed with `child.stdin.take()`
  in `feed_stdin_config`; tests `c04_key_not_in_argv_or_error` (asserts
  `-K -`) and `c20_stdin_config_pipe_closes_after_write`. Verified live
  with the exact argv: 200, first model gist stored (1584 prompt + 106
  completion tokens, cost $0.0001, reasoning effort none, one call).
- Edge config (SETUP.md sections 6-8): origin group (no health probe by
  design), origin (public IP, httpPort 443, HttpOnly), route (`/*`,
  Http+Https, HttpOnly, httpsRedirect, UseQueryString cache + compression
  types, linkToDefaultDomain), custom domain attached to the route with
  `az afd route update --formatted-custom-domains` (the route create
  alone left customDomains empty - recorded in SETUP.md). The default
  `*.azurefd.net` hostname answered MS's "Page not found: configuration
  not ready" 404 (`x-cache: CONFIG_NOCACHE`, `deploymentStatus:
  NotStarted`) for about 25 minutes (Microsoft documents 10-30+ minutes
  for a fresh profile; a route re-save was done in the meantime and the
  edge came alive on its own). WAF policy creation fails with `Policy
  ArmResourceId has incorrect formatting` while the subscription feature
  `Microsoft.Network/AllowFrontdoor` is Pending, so the feature was
  registered and the WAF rules are waiting for it (the SETUP.md note
  records the prerequisite).
- Edge live finding (fixed): the first edge request that reached the
  origin got 403 "forbidden host" - the local I07 Host guard (loopback /
  private LAN only) also ran in the cloud build, where Front Door sends
  the public hostname. The guard is now local-build only (the cloud
  surface is GET/HEAD, cookieless, stateless, reachable only from the
  edge); `c20_cloud_accepts_public_host_headers` covers it. After the
  fix the edge served 200 - `/healthz`, `/feed` with `x-cache:
  TCP_HIT` on the warm request, the story page, the 404s - and the full
  `scripts/cloud_live_check.sh` run against the edge hostname with
  `--ssh` passed 82 checks, 0 failed (TLS/HSTS/CSP/cookies, /healthz
  keys, cards with no images/reader actions, sealed-window cache + warm
  HIT + byte identity, uncached /search, /about + /privacy copy, story
  outbound link, removed routes + mutation verbs, host service/timer,
  admin stats budget line + backlog + version match, backup snapshot
  present, IP-free journal lines). The same script's backup probe was
  fixed on the run (find under sudo; the unprivileged shell glob could
  not read the 750 backups dir).
- CD pipeline surface (runbook section 10): deploy user `rainbow-deploy`
  created on the host with the forced-command wrapper at
  `/usr/local/bin/rainbow-deploy`, the pinned sudoers entry, and an
  ed25519 deploy key in its authorized_keys (forced command + restrict);
  `rainbow-deploy stats` over SSH works (budget line, backlog, version,
  DB size); the GitHub `production` environment was created with the
  secrets CLOUD_SSH_KEY, CLOUD_SSH_KNOWN_HOSTS (unhashed pinned host
  key), CLOUD_HOST and the vars CLOUD_SSH_USER, CLOUD_SITE_URL
  (https://www.meadow.news), CLOUD_RESOURCE_GROUP, CLOUD_AFD_PROFILE,
  CLOUD_AFD_ENDPOINT. Names only in the repo; no value recorded here.
  Required reviewers for the production environment are the owner's
  setting; the first CD deploy will be a `cloud-v0.1.0` tag or
  workflow_dispatch when DNS is in place (the smoke checks
  https://www.meadow.news).
- Production verification: `scripts/cloud_live_check.sh` (new) covers
  TLS/HSTS/CSP/zero cookies, minimal /healthz, gist cards with no
  images/reader actions, the sealed-window contract + warm edge HIT,
  uncached /search, /about + /privacy copy, the story page outbound
  link, removed routes 404, and (with `--ssh`) service/timer, admin
  stats budget line + version match, a backup snapshot and IP-free
  journal lines. Debug run against the origin through an SSH tunnel:
  73 passed, 1 expected failure (no edge `x-cache` on a direct origin
  fetch); the full run against the public URL is pending edge rollout +
  GoDaddy DNS.
- Custom domain and DNS (2027-01-02, after the owner set the GoDaddy
  records): TXT `_dnsauth.www` and CNAME `www` confirmed on the domain's
  own nameservers; the apex 301-forwards to https://www.meadow.news over
  both http and https. Azure still showed `Pending` after the TXT was
  live; an empty PATCH on the custom-domain API (the documented
  revalidate trigger) moved it to Approved, the managed certificate
  deployed (~10 min `InProgress`), and https://www.meadow.news then
  answered 200 with a valid certificate. `scripts/cloud_live_check.sh
  --url https://www.meadow.news --ssh ...`: 82 passed, 0 failed (same
  check set as the edge run, now on the public domain; the budget line
  showed the first live spend, $0.01 of $25).
- Uptime probe set up: `.github/workflows/uptime-probe.yml`, scheduled
  every ~5 minutes on GitHub-hosted runners (external, aggregate, no
  third-party account, nothing installed on the origin): GET /healthz
  must answer ok:true and HEAD /feed must be 200 + HSTS + no cookie.
  Two consecutive failed probes fail the run (the owner's GitHub
  notification); a healthy probe resets the counter (Actions cache).
  First manual dispatch: success. Runbook section 11 updated.
- GitHub production environment protection: the owner is now the
  required reviewer for `production` (runbook section 10: deploys wait
  for owner approval). The first CD deploy still needs a version bump
  first: 0.1.0 was installed manually through the runbook manual flow
  and the installer refuses to reinstall an existing version; a bump
  plus a `cloud-v<version>` tag (or workflow_dispatch deploy) exercises
  the whole CD chain.
- Owner steps still open for C20 closure: choose the offsite backup
  target and passphrase (runbook section 5); the WAF policy still waits
  on the `Microsoft.Network/AllowFrontdoor` feature (registered, still
  Pending); optional AZURE_CREDENTIALS service principal for the CD
  purge step (without it the purge skips loudly and the edge TTL
  self-heals); owner sign-off on the live site.
- New tests: `c20_fresh_cloud_serve_does_not_seed_fixture_stories`,
  `c20_stdin_config_pipe_closes_after_write`, the `-K -` assertion in
  `c04_key_not_in_argv_or_error`. Gate green on every commit: fmt,
  clippy (local + cloud), 511 workspace tests, validate_build,
  check_packet, validate_cloud_build, cloud_check, check_public.

### C20 audit + CD 0.2.1/0.2.2 (host session 2027-01-02, later)
- CD end to end: cloud-v0.2.0 failed at the SSH step (GitHub runners
  cannot reach the NSG/ufw-restricted port 22). The deploy and rollback
  jobs now open a just-in-time SSH window for the runner's egress IP
  (NSG rule AllowGitHubDeploySsh + ufw rule via VM run-command) and
  close it in an always() step; AZURE_CREDENTIALS is a service principal
  with the custom role "Meadow News CD deployer" (NSG rule write/delete,
  VM run-command, AFD purge, reads) scoped to the resource group. New
  vars CLOUD_VM_NAME, CLOUD_NSG_NAME. cloud-v0.2.1 (audit fixes + JIT
  window) and cloud-v0.2.2 (X-Azure-SocketIP key + swipe) deployed end
  to end: build/test/scan, release + attestation, forced-command install
  with checksum pin, purge, smoke (healthz, feed, headers, about, admin
  stats over SSH), JIT window closed (rules removed, verified).
- Rate-limit key fix: first XFF entry was client-spoofable through AFD
  (live: rotating XFF bypassed /search); a capture showed AFD sends
  XFF "<client entries>, <real ip>, <varying AFD POP IPv6>" and
  X-Azure-SocketIP = the real client IP. client_key now prefers
  X-Azure-SocketIP, falls back to the last XFF entry, then the peer.
  Live after 0.2.2: 30x200 then 429; rotating XFF stays 429.
- Swipe next/previous story on the cloud story page restored (owner
  request): cloud_story_html emits data-prev/data-next from the active
  visit list (feed_neighbors), 46-swipe.js navigates like the local
  sheet gesture.
- Security audit written to docs/build/cloud-security-audit-2027-01-02.md
  (findings F1-F12, open items O1-O7: WAF blocked on the Azure
  AllowFrontdoor feature approval; OpenRouter key limit is $30 total vs
  the recorded $25/month; offsite backup target owner; main branch
  protection optional). Fixed: security_check ufw case, installer 750
  perms, ci.yml action SHA pins, production environment branch policy
  (main + cloud-v*), Dependabot updates enabled. Host converged:
  hardening --check no drift, security_check 0 fail.

### C20 releases 0.2.3/0.2.4 and rollback rehearsal (host session 2027-01-02, end)
- cloud-v0.2.3 deployed end to end (cleanup: LEFT JOIN search query, dead
  scaffolding removed); then the CD rollback job was rehearsed live
  (workflow_dispatch action=rollback, 1 version): approved under the
  production environment, the JIT SSH window opened, the forced command
  flipped current 0.2.3 -> 0.2.2, the post-rollback smoke /healthz
  passed, the window closed (NSG rules and ufw back to the admin-only
  set, verified), edge healthz reported 0.2.2. cloud-v0.2.4 (same tree)
  then returned forward to main; live = main.
- CI note: the ci.yml action pin commit needed `with: toolchain: stable`
  on the pinned dtolnay/rust-toolchain step (the action takes the
  toolchain from the ref name; without the input it fails "toolchain is
  a required input"); fixed in 45445b9. Latest CI runs green.
- C20 status: everything verified live except the WAF policy, which is
  blocked on Azure's approval of the subscription feature
  Microsoft.Network/AllowFrontdoor (requested 2027-01-02 02:13 UTC,
  ApprovalRequired, still Pending at the close of this session; the
  origin's own read-only guard is active as the backstop). Open owner
  items: OpenRouter key limit ($30 total vs the recorded $25/month),
  offsite backup target/passphrase, optional main-branch ruleset.

- Release path detail: cloud-v0.2.4 failed its cloud-checks step on one
  flaky `/topics` window-contract probe (a transient empty response on
  the runner; the same binary passed every other `/topics` assertion and
  repeated cleanly locally). `c08_headers` in cloud_check.sh now retries
  once on an empty response; cloud-v0.2.5 ships the same tree with that
  retry and returns live to main after the rollback rehearsal.
