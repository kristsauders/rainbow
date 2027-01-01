# Cloud work packets

Implementation cards for [`cloud-plan.md`](cloud-plan.md). Tracker:
[`cloud-status.tsv`](cloud-status.tsv). Notes:
[`cloud-worker-notes.md`](cloud-worker-notes.md). Nudge prompt:
[`cloud-nudge-prompt.md`](cloud-nudge-prompt.md).

Each card is one contract. Do only its scope; add the tests it names; run the
full gate plus the cloud checks; record evidence. Never weaken the fetch
guard, access rules, grounding checks or privacy limits. Never put secrets,
personal details or real article text in code, tests, docs or commits.

### C00 — Cloud tracker validator and gate scaffold

**Prerequisites:** -
**Goal:** make the cloud queue mechanically checkable before code changes.
**Do:** add `scripts/validate_cloud_build.py` that parses this file's
`### C\d\d —` headings and `cloud-status.tsv`; checks IDs match, statuses are
in `queued|doing|done|blocked`, `done` has evidence, prerequisites exist and
are acyclic; prints `cloud build registry ok: N packets`. Add
`scripts/cloud_check.sh` that builds/runs the cloud E2E checks when the cloud
target exists (a clear skip with exit 0 until C01 lands, then it grows per
task; never silently passes once C01+ exist). Wire the validator into
`.github/workflows/ci.yml` in a small step (does not fail on local-only
changes). Add `scripts/check_public.sh`-style no-secret check if missing.
**Do not:** change app behavior or existing `status.tsv`/`work.md`.
**Files likely:** `scripts/validate_cloud_build.py`, `scripts/cloud_check.sh`,
`.github/workflows/ci.yml`.
**Acceptance evidence:** `python3 scripts/validate_cloud_build.py` passes on
the current tracker; mutation tests in the script or a test command show it
fails on duplicate ID, unknown prerequisite, cycle, done without evidence.
**Gate:** full gate + `check_public.sh`.

### C01 — Cloud build profile and `rainbow-cloud` binary

**Prerequisites:** C00
**Goal:** one repo builds both products; cloud build compiles out local-only
surfaces.
**Do:** add Cargo feature `cloud` and binary target `rainbow-cloud` in
`crates/rainbow-cli/Cargo.toml`; add `profile` config key (`local` default,
`cloud`), `rainbow-cloud` requires `profile = "cloud"` and rejects invalid
cloud settings (e.g. `feature.images` on) with a clear error. Gate local-only
handlers/modules behind `not(feature = "cloud")` where practical; at minimum
the cloud build must not register removed routes (C02). Keep `rainbow`
default behavior and CLI identical. Update `--help`. Measure and record both
binary sizes.
**Do not:** change local feature flags/defaults; remove local functionality
from the local build; put cloud behavior behind a feature flag that users can
turn on locally.
**Files likely:** `crates/rainbow-cli/Cargo.toml`, `src/main.rs`,
`src/router.rs`, `crates/rainbow-config/src/lib.rs` (profile key).
**Acceptance evidence:** `cargo build --release -p rainbow-cli` and
`cargo build --release -p rainbow-cli --features cloud --bin rainbow-cloud`
both succeed; cloud binary refuses a local profile config; config validate
accepts/rejects profiles; tests `c01_cloud_binary_requires_cloud_profile`,
`c01_cloud_profile_rejects_images_on`; sizes recorded in worker notes; local
tests unchanged.
**Gate:** full gate + cloud checks.

### C02 — Cloud route surface and navigation

**Prerequisites:** C01
**Goal:** cloud serves only the public read surface and a minimal menu.
**Do:** in cloud profile register only `/`, `/feed`, `/story/{id}`,
`/topics`, `/search`, `/about`, `/healthz`, static assets/PWA, and the admin
port (C10). Removed routes (`/saved`, `/sources`, `/sources/export`,
`/settings`, `/preferences`, `/pair`, `/what-changed`, `/media/*`, `/stats`,
ask/research/feedback/seen/save mutation routes) return 404 (not 403/redirect
leaks). Header nav in cloud is exactly `Feed`, `Topics`, `Search`, `About`
(keep brand link and the client-side layout/theme selects). `/about` can be a
stub here; content lands in C12. Story page cloud variant: title, source,
relative time, topic, gist, "Read at source" link; no body, images, reader
tools, feedback, save, ask, research, why; cards show title/source/time/
topic/gist/link. `/topics` links use cacheable `?topic=` URLs.
**Do not:** expose `/stats` publicly; break local nav; add server-side user
state; hide local features only in CSS (routes must be absent).
**Files likely:** `src/router.rs`, `src/render.rs`, `src/main.rs`, tests.
**Acceptance evidence:** HTTP tests (`c02_cloud_route_matrix`) assert 200 for
cloud routes, 404 for every removed route, cloud nav HTML contains only the 4
items, local build still serves all local routes; screenshots later in C18.
**Gate:** full gate + cloud checks.

### C03 — Client-side topic picker and filter

**Prerequisites:** C02
**Goal:** anonymous personalization with zero server state.
**Do:** on cloud `/topics`, list topics with explanations; selecting stores
`localStorage["rainbow-topics"]`; small JS hides cards not in selection,
shows a "Showing: … Edit / Show all" chip; works without JS (all stories);
no server request changes, no cookies; keyboard accessible; no layout shift.
Use the existing `data-topic`/topic metadata on cards. Keep code tiny.
**Do not:** send the selection to the server; set cookies; store preferences
server-side; break `?topic=` links.
**Files likely:** `crates/rainbow-ui/src/js/*.js`, `src/render.rs` (cloud
topics page), tests.
**Acceptance evidence:** Rust/JS unit tests for the filter logic if
extractable; Chrome flow check (C18 grows it) or a DOM test; HTTP test that
HTML is identical for two visitors with different localStorage (server can't
see it); no `Set-Cookie`.
**Gate:** full gate + cloud checks.

### C04 — OpenRouter / remote provider adapter

**Prerequisites:** C01
**Goal:** a safe, allowlisted HTTPS model provider for cloud gists.
**Do:** add remote provider support separate from `is_local_endpoint` (leave
that untouched): allowed only for exact `https://openrouter.ai/api/v1` (and
optional `/chat/completions` suffix), https only, no userinfo/whitespace/
lookalike hosts; selected only when config sets the provider for a task
(`--features cloud` / cloud profile; local profile keeps loopback-only).
API key from `OPENROUTER_API_KEY` env or a 600 secret file reference
(`env:...`); pass `Authorization: Bearer` via curl stdin config (`-K -`) or
600 temp file, never argv; `--proto =https`, TLS verification on, timeouts,
response size cap; parse JSON bounded; parse `usage` tokens/cost; error
strings and logs never include key or response body. Missing key → clear
reason code, extractive fallback. Add a mock-provider test seam (injected
transport or cfg(test) loopback mock) so unit tests never call the internet.
**Do not:** loosen `is_local_endpoint`; support arbitrary remote URLs; log
prompts, responses or secrets; put key in config tracked in git.
**Files likely:** `crates/rainbow-llm/src/lib.rs`, config parsing in
`crates/rainbow-config`/`main.rs`, tests.
**Acceptance evidence:** tests `c04_remote_endpoint_allowlist`,
`c04_http_and_lookalike_hosts_rejected`, `c04_key_not_in_argv_or_error`,
`c04_usage_parsed_from_mock_reply`, `c04_missing_key_falls_back`; mock server
receives correct request shape.
**Gate:** full gate + cloud checks.

### C05 — OpenRouter efficiency, budgets, retries, usage

**Prerequisites:** C04
**Goal:** cheapest reliable gist generation with hard spend limits.
**Do:** config for `model.summary`: pinned model slug, endpoint, provider
preferences (`sort: "price"`, `data_collection: "deny"`, allow fallbacks),
`max_tokens` cap, temperature, input char cap, retry/backoff policy. Atomic
daily budget claim before each call (existing budget mechanism), hard daily
job cap, spend estimate/actual from usage stored; when budget exhausted or
provider errors (timeout/429/5xx) after bounded retries, fall back to
extractive with reason code. Sanitize/trim input (title + cleaned text ≤
cap; drop boilerplate). One call per story/cluster; skip unchanged revisions
and duplicates. Optional batch/`:batch` route only if it can be implemented
reliably and verified against current OpenRouter docs; otherwise document
the decision in worker notes. Add bounded eval script
`scripts/eval_cloud_gist.py` (fixture corpus by default; `--live` requires
`OPENROUTER_API_KEY`, caps calls/spend, prints tokens/cost/latency/quality
table; never commits output or articles).
**Do not:** change the gist prompt text without an eval + decision entry
(G29); send unbounded text; retry unbounded; exceed budget; use real API in
tests.
**Files likely:** `crates/rainbow-llm`, `src/main.rs` job path,
`scripts/eval_cloud_gist.py`, tests.
**Acceptance evidence:** mock tests for budget stop, retry/backoff, 429
respect, invalid JSON fallback, max tokens cap, dedupe/skip; eval script
runs on fixtures and reports table; reason codes logged without secrets;
**budget-exhaustion telemetry per cloud-plan §9**: reason-coded log events
(`budget_near_limit` at 80% of the $25/month cap, `budget_exhausted`),
month-to-date spend vs cap, and a backlog count of stories awaiting a
model gist, all visible in admin stats.
**Gate:** full gate + cloud checks.

### C06 — Cloud gist pipeline: fetch, summarize, discard, opt-outs

**Prerequisites:** C05, C07
**Goal:** produce gists from public articles without retaining full text,
respecting publisher opt-outs.
**Do:** in cloud profile the pipeline runs summary/gist job only (no images,
no comparison, no figures, no ask/research, no model cluster unless eval
says otherwise). Fetch full text via the existing guarded fetcher only when
the source does not signal an AI/TDM opt-out (parse robots.txt directives
and `Content-Signal`/site config where present; support a
`[cloud] ai_optout_domains` config list for known opt-outs; default deny on
unclear TDM reservation? Use a conservative documented rule and test it).
Send trimmed text to the model, validate with existing grounding guards,
store gist (title/source/url/topic metadata stay), then clear full body:
`stories.body` and `article_texts` rows for that story are emptied; never
serve body on cloud. Extractive fallback when model unavailable. Timeline
data: keep inside gist only if validated and cheap; otherwise plain gist
(propose plain gist, add decision note if changed). Retention prunes as
configured. Add tests with fixture HTTP server.
**Do not:** store full text in cloud, bypass fetch guards, process opt-out
sources, add per-user data.
**Files likely:** `src/jobs.rs`/`src/ingest.rs`/`src/main.rs`,
`crates/rainbow-fetch` robots/TDM helper, config, tests.
**Acceptance evidence:** temp-home E2E: fixture story gets gist, `sqlite3`
shows empty body/article_texts; opt-out fixture source not fetched for gist
or gist is extractive-only; no `/media`; fallback works with no key; tests
`c06_cloud_discards_full_text`, `c06_optout_source_not_processed`.
**Gate:** full gate + cloud checks.

### C07 — Cloud config profile and validation

**Prerequisites:** C01
**Goal:** a safe, secret-free cloud config template with enforced posture.
**Do:** add `data/config.cloud.toml` template (tracked, no secrets): profile
cloud; source list via starter pack/admin; summary model strategy model with
openrouter endpoint and model placeholder; other model tasks off/extractive;
images off; retention; budgets/caps; `[cloud]` section (base URL, contact
URL, cache window seconds, max input chars, ai_optout_domains, admin port,
allowed remote host constant). `rainbow-cloud validate` / startup refuses
settings that break posture (images on, remote host off allowlist, accounts/
cookies, ask/research on, etc.) with plain errors. Document config keys in
`docs/architecture.md` or a new `docs/cloud-config.md` if appropriate.
**Do not:** include secrets, personal emails or hostnames; change local
config defaults.
**Files likely:** config crate + `data/config.cloud.toml` + tests.
**Acceptance evidence:** tests `c07_cloud_config_valid`, `c07_cloud_rejects_unsafe_settings`;
template validates; local config unchanged.
**Gate:** full gate + cloud checks.

### C08 — Sealed render cache and CDN cache headers

**Prerequisites:** C02
**Goal:** byte-identical cached pages with correct ETag/Cache-Control.
**Do:** render feed pages/story pages once per window into a bounded
in-memory (and optional disk) cache keyed by window/story revision; relative
times rendered at window clock; serve exact cached bytes; strong ETag from
hash; `If-None-Match` → 304; `Cache-Control: public, max-age=window,
stale-while-revalidate=2*window`; immutable headers for hashed assets;
bounded cache size (LRU/clear on window); no per-request nonces/timestamps;
purge/refresh on window rollover and new ingest; compression left to CDN
(no double compress). Keep local path unchanged (can share cache but
local sealed semantics unchanged).
**Do not:** cache admin/search/health; put Set-Cookie; weaken existing seal
guarantees.
**Files likely:** `src/router.rs`, `src/visit.rs`/render cache module, tests.
**Acceptance evidence:** HTTP tests `c08_two_requests_same_window_identical`,
`c08_etag_304`, `c08_cache_control_present`, `c08_cache_bounded`; benchmark
render p95 recorded.
**Gate:** full gate + cloud checks.

### C09 — Read-only HTTP and security headers

**Prerequisites:** C02
**Goal:** a hard public HTTP boundary.
**Do:** cloud profile accepts only GET/HEAD on public routes (405 + Allow
otherwise); reject bodies; request line/header limits; set headers on all
responses: strict CSP (self-only; eliminate inline scripts/handlers/styles
in cloud HTML or use hashes/nonces—prefer no inline), HSTS (when behind
TLS/edge), nosniff, Referrer-Policy no-referrer, Permissions-Policy deny,
frame-ancestors none, COOP/CORP same-origin; remove Server/version headers;
custom 404/405/500 without traces; in-memory token-bucket rate limiter for
origin `/search` and abusable paths (no IP logging; trust forwarded IP only
from configured edge/proxy); optional `X-Robots-Tag`? not needed. Verify CSP
works in real Chrome (no console errors).
**Do not:** log IPs; break local inline behavior unless fixed everywhere;
allow OPTIONS/POST silently.
**Files likely:** `src/router.rs`, `crates/rainbow-ui` (remove inline bits),
tests.
**Acceptance evidence:** tests `c09_only_get_head_cloud`, `c09_security_headers_present`,
`c09_csp_no_inline_script`, `c09_rate_limiter_returns_429`,
`c09_error_no_stacktrace`; Chrome flow shows 0 console errors with CSP.
**Gate:** full gate + cloud checks.

### C10 — Admin-only stats/metrics and minimal health

**Prerequisites:** C01
**Goal:** valuable ops numbers without a public data surface.
**Do:** cloud public `/healthz` returns only `{"ok":true,"version":"..."}`
(200) with no DB/budget/path details. Remove public `/stats` in cloud (404).
Add admin listener bound to 127.0.0.1 (default port 8183, configurable),
not registered on the public port: `/admin/stats` JSON (uptime, version,
routes aggregate counts/latency, budgets used/limit, asset count (0), DB
size, last ingest, job queue, gist/fallback counts, cache hit ratio,
provider call/cost summary); `/admin/readyz` checks DB/job staleness;
optional `/admin/metrics` Prometheus text. Optional `RAINBOW_ADMIN_TOKEN`
constant-time auth; never logged. `rainbow-cloud admin stats` CLI prints a
human summary from the local DB/metrics (works over SSH).
**Do not:** expose admin on 0.0.0.0 or through CDN; include IPs or article
text in stats.
**Files likely:** `src/stats.rs`, `src/router.rs`, `src/main.rs`, tests.
**Acceptance evidence:** tests `c10_public_healthz_minimal`,
`c10_public_stats_404`, `c10_admin_requires_token`,
`c10_admin_bound_loopback`; admin stats include month-to-date model spend
vs the $25/month cap, percent used, and the stories-awaiting-gist backlog;
CLI output tested.
**Gate:** full gate + cloud checks.

### C11 — Privacy-safe structured logging and metrics rollups

**Prerequisites:** C01
**Goal:** logs that are useful to operate and contain zero reader data.
**Do:** JSON-line stderr logs with fields (ts, level, event, route label,
status, duration_ms, bytes, cache, reason code), no IP/UA/query/headers/
prompt/article/secret; error redaction; sampling for static assets; request
counters + latency histogram in memory and daily rollups in SQLite
`ops_metrics` (retained ~14 days, bounded); log level config; helper
`rainbow-cloud admin logs` optional. Deploy unit sets journald caps
(`SystemMaxUse=100M`, `MaxRetentionSec=14day`). Tests with captured log
output assert no forbidden fields.
**Do not:** write an access log with IPs; send logs off-box by default.
**Files likely:** logging module, `src/main.rs`, `deploy/cloud` unit (C13),
tests.
**Acceptance evidence:** tests `c11_log_lines_redacted`,
`c11_no_ip_in_logs`, `c11_metrics_rollup_bounded`; sample logs shown in
worker notes contain only allowed fields.
**Gate:** full gate + cloud checks.

### C12 — About, philosophy, privacy, download, opt-out page

**Prerequisites:** C02
**Goal:** the `/about` menu item and legal/attribution pages.
**Do:** build `/about` (also `/privacy` if separate): plain-language what
the site is, philosophy (adapted from `docs/philosophy.md`), how gists are
made (model reads public article text, writes grounded gist, links out, full
text discarded), what is never done (accounts, cookies, tracking, images,
full text, ads, paid tier), how to run local Rainbow (download link to
releases; configurable URL), sources/attribution, opt-out/takedown contact
from config (no personal email in repo; placeholder text if unset). Add
`robots.txt`, sitemap optional; footer links; accessible headings and
light/dark; no external requests. Keep copy honest: no claim that exceeds
what the code does.
**Do not:** promise "no data" while collecting any; include personal
details; add third-party embeds.
**Files likely:** `src/render.rs` (cloud about), `src/router.rs`, assets,
tests.
**Acceptance evidence:** HTTP test `c12_about_page_has_required_sections`
(philosophy, gist method, privacy promises, download link, contact);
screenshots desktop/mobile light/dark; no third-party URLs in page.
**Gate:** full gate + cloud checks + Chrome flow.

### C13 — Cloud packaging, hardened systemd, install/upgrade scripts

**Prerequisites:** C01, C07
**Goal:** repeatable artifact that runs on a clean Ubuntu LTS VM.
**Do:** `scripts/cloud_package.sh` builds `rainbow-cloud` release and a
tarball with binary, config template, hardened unit
(`User=rainbow`, `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`,
`PrivateTmp`, `PrivateDevices`, `ProtectKernel*`, `RestrictAddressFamilies`,
`CapabilityBoundingSet=`, `MemoryMax` measured, `TasksMax`, `ReadWritePaths`
data dir, `EnvironmentFile=/etc/rainbow/cloud.env`), install/upgrade scripts
(atomic releases dir, symlink flip, DB backup, rollback), backup systemd
timer, cloud-init user-data template (Ubuntu 24.04: user, dirs, perms,
binary, unit, config, unattended-upgrades, journald caps, SSH hardening,
nftables/ufw rules, no app port exposed when Tunnel). `scripts/cloud_smoke_container.sh`
runs the tarball in a clean container/VM temp home and hits `/healthz`,
`/feed`, `/about`, admin. Document commands in `docs/build/cloud-runbook.md`
(stub, completed in C17).
**Do not:** require root for app process; embed secrets in tarball/cloud-init;
open ports broadly; use a Docker base if unnecessary.
**Files likely:** `scripts/cloud_package.sh`, `scripts/cloud_smoke_container.sh`,
`deploy/cloud/` unit/cloud-init, runbook.
**Acceptance evidence:** package + clean container smoke passes; service
unit linted (`systemd-analyze verify` if available); perms checked; binary
size recorded.
**Gate:** full gate + cloud checks.

### C14 — CI: cloud build, tests, size, audit, SBOM

**Prerequisites:** C00, C01, C04, C08, C09, C10
**Goal:** every PR proves cloud build and local build.
**Do:** extend `.github/workflows/ci.yml` (or add `cloud.yml`): cloud build
(`--locked`, `--features cloud`, binary target), cloud tests, `scripts/cloud_check.sh`,
`validate_cloud_build.py`, `check_public.sh`, `cargo audit`, `cargo deny`
(with a `deny.toml` committed), SBOM (e.g. `cargo cyclonedx` or `cargo
metadata` JSON artifact), binary size gate vs budget, upload artifact;
minimal permissions, actions pinned to SHAs, no secrets in PR jobs, offline
tests (mock providers). Keep existing jobs green. Add a manual/nightly
workflow for `scripts/cloud_perf_check.sh` (C21) since perf needs warm
runners.
**Do not:** call real APIs or deploy from PRs; store secrets in workflow
files; skip local gate.
**Files likely:** `.github/workflows/ci.yml` or `cloud.yml`, `deny.toml`,
scripts.
**Acceptance evidence:** workflow YAML valid; all jobs pass locally via
`act`? at minimum commands run clean locally and on push; artifact size
within budget; SBOM artifact produced.
**Gate:** full gate + cloud checks + `check_public.sh`.

### C15 — CD deploy pipeline, atomic deploy and rollback

**Prerequisites:** C13, C14
**Goal:** seamless, approved deployment from the repo.
**Do:** add `.github/workflows/deploy-cloud.yml`: triggers tag `cloud-v*`
(from main) or `workflow_dispatch`; environment `production` with required
reviewer; concurrency lock; build/test/size gate; create tarball + SHA-256 +
signature (cosign/minisign key in secrets or GitHub attestation) + release;
deploy over SSH with dedicated deploy user forced command
(`rainbow-deploy`) that verifies checksum, installs to
`/opt/rainbow/releases/<version>`, backs up DB, flips `current`, restarts,
waits for health, rolls back on failure; purge the Front Door cache via
`az` (scoped; document the Cloudflare fallback purge); post-deploy live
smoke script; step summary; pinned host key;
secrets from environment secrets only; never echo. Add
`scripts/cloud_deploy.sh` (host-side) with `--rollback`, tested against a
local container/VM (dry-run mode). Document in runbook. Primary deploy
transport = SSH forced command for both Hetzner/Azure; document optional
Azure OIDC path, do not require it.
**Do not:** deploy from forks/PRs; store cloud credentials long-lived if
avoidable; skip health/rollback; print secrets.
**Files likely:** workflow, `scripts/cloud_deploy.sh`,
`deploy/cloud/ssh/`, runbook.
**Acceptance evidence:** host-side deploy/rollback tested locally/container;
workflow syntax validated; dry-run log shows atomic swap and rollback;
secrets list documented.
**Gate:** full gate + cloud checks + public scan.

### C16 — Hosting IaC: Azure Bicep + Front Door, Hetzner cloud-init, Cloudflare fallback

**Prerequisites:** C13
**Goal:** a path forward on the chosen host (Azure VM + Front Door Standard,
owner decision 2027-01-01), provisioned from the repo.
**Do:** create `deploy/cloud/azure/` (Bicep `main.bicep` + params example;
resource group, VNet/subnet, NSG allowing SSH only from admin CIDR and
inbound 443 only from the `AzureFrontDoor.Backend` service tag, Ubuntu
24.04 LTS VM default Standard_B1s with B1ms/B2s param, 30 GB Standard SSD,
public IP, **Front Door Standard profile + endpoint with managed
certificate for the service domain**, cloud-init from C13, Azure Budget
alert) + `deploy-cloud-azure.sh` using `az` (creates RG/deployment/Front
Door; reads OpenRouter key from prompt/env without echoing; writes secret
to host via cloud-init protected or sets on host; optional Key Vault) +
`destroy-cloud-azure.sh` with confirmation + `deploy/cloud/azure/SETUP.md`
(Front Door custom domain CNAME/TXT from GoDaddy, origin group + health
probe on `/healthz`, cache rules per the sealed-page design, bypass for
`/search`/admin, compression, custom WAF rules only per the owner's
jacksonlights pattern: rate limit `/search`, block scanner paths; diagnostic
logging privacy-first: disable or sample, no long raw-IP retention; purge
via az; HTTPS redirect + HSTS). Create `deploy/cloud/hetzner/` cloud-init +
`SETUP.md` (hcloud CLI or console). Create `deploy/cloud/cloudflare/
SETUP.md` as the documented fallback edge (proxied DNS, Tunnel or
Authenticated Origin Pulls, free managed WAF + rate limiting, privacy-first
analytics, purge token scope, health check); switching edges is a DNS/
firewall change, no app change. Cost table in doc ($35/mo AFD Standard +
$0.083/GB + requests vs Cloudflare free). No secrets in repo. Scripts pass
shellcheck where available.
**Do not:** actually provision/deploy in this task; create resources without
owner approval; store credentials.
**Files likely:** `deploy/cloud/azure/*`, `deploy/cloud/hetzner/*`,
`deploy/cloud/cloudflare/SETUP.md`, scripts.
**Acceptance evidence:** `az bicep build` compiles (Front Door resources
included); cloud-init YAML parses; scripts shellcheck clean; dry-run/
preview commands shown; no secrets; docs complete with exact commands.
**Gate:** full gate + cloud checks + public scan.

### C17 — Production hardening, backup/restore, secret rotation runbook

**Prerequisites:** C13
**Goal:** day-2 operations are written, scripted and drilled.
**Do:** complete `docs/build/cloud-runbook.md`: first boot, deploy,
rollback, logs (`journalctl`), admin stats via SSH tunnel, backup/restore
drill (`rainbow-cloud backup` + timer + offsite copy with encryption if
enabled), secret rotation (OpenRouter key, admin token, deploy key, SSH
keys), disk-full procedure, DB corruption/restore, provider outage/budget
exhaustion, CDN misconfig/origin bypass check, uptime monitor setup,
OS upgrade cadence, destroy/deprovision. Add `deploy/cloud/hardening.sh`
(idempotent: SSH key-only/no root, nftables/ufw default deny, unattended
upgrades, journald caps, file perms, systemd unit verify, fail2ban optional)
and `scripts/cloud_backup_drill.sh` (temp-home restore verification plus
live instruction). Add a security checklist script that checks host perms/
ports/services.
**Do not:** weaken SSH or firewall defaults; store secrets in repo; enable
third-party monitoring agents.
**Files likely:** `docs/build/cloud-runbook.md`, `deploy/cloud/hardening.sh`,
`scripts/cloud_backup_drill.sh`.
**Acceptance evidence:** shellcheck clean; hardening dry-run on container;
backup/restore drill output recorded; runbook reviewed for every item.
**Gate:** full gate + cloud checks + public scan.

### C18 — Local demo harness, Chrome flow check, owner checklist

**Prerequisites:** C02, C03, C06, C08, C12
**Goal:** the owner can test the cloud product on this machine without a cloud
account, and CI can verify it.
**Do:** add `scripts/cloud_demo.sh` (temp RAINBOW_HOME with fixture corpus,
cloud binary on 127.0.0.1:8182, mock provider by default, optional
`OPENROUTER_API_KEY` bounded live gists, prints URLs, pauses/stops on
Ctrl-C). Add `scripts/mock_openrouter.py` (loopback mock OpenAI-compatible
chat endpoint; checks Authorization presence but never prints value; returns
valid gist JSON). Add `scripts/cloud_flow_check.py` (real Chrome CDP like
`reading_flow_check.py`): loads feed, asserts nav exactly Feed/Topics/Search/
About, `/about` sections and download link, gist cards with outbound source
links and no images, story page no body, topic picker writes localStorage
and filters cards, reload persists, cookies empty, no third-party requests,
0 console errors, CLS 0, screenshots desktop/mobile light/dark under
`/tmp/opencode/cloud-flow/`, page weight budgets. Add
`docs/build/cloud-owner-checklist.md` simple checklist the owner follows.
**Do not:** use real tokens by default; leave servers running; write to the
live data dir; commit screenshots/tokens.
**Files likely:** scripts + checklist doc + tests.
**Acceptance evidence:** `scripts/cloud_demo.sh` runs from clean checkout;
`cloud_flow_check.py` passes with Chrome and exits 0; screenshots produced;
checklist tested by owner sign-off note.
**Gate:** full gate + cloud checks + Chrome flow.

### C19 — Bounded real OpenRouter eval and model decision

**Prerequisites:** C05, C06
**Goal:** pick the gist model/settings on evidence and record the decision.
**Do:** with owner-provided `OPENROUTER_API_KEY` (never committed/echoed),
run `scripts/eval_cloud_gist.py --live` on a bounded fixture set with a hard
small spend cap; record model slug, price check date, tokens, cost per gist,
latency, quality (grounding/guard pass, usefulness) vs summary@3/extractive;
evaluate cheaper open-weight models / batch variant if available. Add
decision entry in `docs/decisions.md` (model, prompt version, settings,
budgets, price caveat) and any needed prompt-version record for G29;
update `config.cloud.toml` template model slug. If owner token unavailable,
leave `blocked` with exact command; do not fake results.
**Do not:** run unbounded spend; commit outputs/articles/secrets; change
prompt without eval.
**Files likely:** `docs/decisions.md`, config template, eval script
refinements, `docs/build/cloud-worker-notes.md` evidence.
**Acceptance evidence:** eval table in worker notes (no secrets/articles);
decision entry; G29 test passes; budget defaults set.
**Gate:** full gate + cloud checks.

### C20 — Deploy to chosen host and live verification

**Prerequisites:** C15, C16, C17, C18, C19, C21
**Goal:** live service behind CDN/TLS, verified from the public internet.
**Do (owner approval required):** run chosen IaC (Azure VM + Front Door
Standard per the owner decision), host hardening, install secret and config,
trigger CD deploy from a `cloud-v*` tag, configure DNS (GoDaddy CNAME to the
Front Door hostname + managed certificate)/cache rules/custom WAF rules,
enable uptime probe. Run
`scripts/cloud_live_check.sh` from outside: TLS/HSTS, headers/CSP, zero
cookies, cache HIT after warm, `/healthz`, `/about`, feed gist page, story
link out, removed routes 404, admin stats over SSH tunnel, journal logs
redacted, backup present, model budget state, provider spend cap. Record
output in worker notes; fix issues and redeploy. Keep rollback ready.
**Do not:** change DNS/cloud resources or deploy without owner approval;
print secrets; leave debug endpoints.
**Files likely:** `scripts/cloud_live_check.sh`, runbook, worker notes.
**Acceptance evidence:** live check output stored (redacted), owner sign-off
note, cost on first day recorded, rollback rehearsed.
**Gate:** full gate + cloud checks + live check.

### C21 — Performance, load, failure and soak verification

**Prerequisites:** C08, C13
**Goal:** prove the cloud build meets the budgets in `cloud-plan.md` §5.
**Do:** add `scripts/cloud_perf_check.sh` measuring cloud binary size, cold
start, idle RSS, CPU idle, origin render p50/p95 on fixture corpus, HTML/CSS/
JS bytes, first paint via Chrome, cache hit simulation; bounded load test
(local, e.g. wrk/k6/async Python, not internet DDoS) on origin; failure
drills: kill -9 service restart, DB corrupt/restore via backup, disk-fill in
temp home, provider timeout/429/500 fallback, budget exhaustion, deploy
rollback; optional short soak (1h/24h) script. Add thresholds as asserts
matching budgets. Fix regressions found (or file follow-up task). Record
numbers in worker notes and compare to `docs/performance.md`.
**Do not:** DDoS live/third-party hosts; run heavy load on shared services;
store large artifacts in repo.
**Files likely:** `scripts/cloud_perf_check.sh`, possible perf fixes/tests.
**Acceptance evidence:** script passes all budgets; output table in worker
notes; failure drills recorded.
**Gate:** full gate + cloud checks.

### C22 — Local-profile non-regression verification

**Prerequisites:** C02, C03, C04, C05, C06, C08, C09, C10, C11, C12
**Goal:** prove every local feature still works and local build is unchanged
where intended.
**Do:** run full local gate and real-Chrome `reading_flow_check.py`; run a
temp-home local E2E checking all local routes/menu (Feed, Topics, Saved,
Sources, Search, Changes, Settings), images media route, ask/research
controls, pairing page, preferences/diary, feature flags list (still 12,
order/defaults unchanged) and local config behavior; compare local binary
size to baseline; ensure cloud-only code isn't affecting local output
(sealed pages, headers—CSP only in cloud; local headers unchanged unless
fix justified). Add regression tests if gaps appear. Record evidence.
**Do not:** change local defaults or remove local UI to simplify cloud.
**Files likely:** tests/scripts, possibly `scripts/cloud_local_regression.sh`.
**Acceptance evidence:** all local tests + reading flow pass; route/menu
inventory matches; local binary size within budget; evidence recorded.
**Gate:** full gate + cloud checks.

### C23 — Final security, privacy and legal review; release sign-off

**Prerequisites:** C20, C21, C22
**Goal:** independent-quality final gate before calling the cloud service
done.
**Do:** re-read `cloud-plan.md` §4/§6/§9 and `docs/legal-notes.md`; run full
gate, cloud check, Chrome flow, perf, `cargo audit`/`cargo deny`, secret
scan, public scan; live header/cookie/TLS scan; verify no full text in DB,
TDM opt-out list, images absent, no third-party requests, logs redacted;
check README/docs links; review deploy/rollback/runbook with a fresh eye;
record residual risks and unknowns in worker notes; confirm all tracker rows
done or blocked with clear reasons.
**Do not:** mark done with partial evidence; ignore findings.
**Acceptance evidence:** signed-off checklist in worker notes with commands/
results, residual risks; tracker consistent; owner notified.
**Gate:** full gate + cloud checks + live check evidence.

### C24 — Service name and domain research (owner decision before deploy)

**Prerequisites:** -
**Goal:** a shortlist of easy-to-remember, easy-to-spell names with an
available domain, so the service can deploy under a name the owner picks.
"Rainbow" stays the working name in code and docs until the owner decides;
rainbow.com is already owned by someone else.
**Do:** brainstorm candidate names (short, spellable on first hearing,
calm/appropriate for a quiet news feed, no obvious trademark conflict —
quick web check per candidate); check domain availability via RDAP/whois
and record the check date; write `docs/build/name-options.md` with at
least five candidates, each with meaning/feel, domain checked + date,
and a one-line rationale; present the shortlist to the owner in chat.
Record the owner's decision in `cloud-worker-notes.md` when it arrives.
**Do not:** rename anything in code, config or docs before the owner
decides; register a domain without owner approval; claim a domain is
available without a dated check.
**Acceptance evidence:** `docs/build/name-options.md` exists with dated
availability checks; shortlist delivered to the owner; C20 stays blocked
on the name decision until the owner picks.
**Gate:** docs-only; `check_public.sh` (no personal details in the
options doc).
