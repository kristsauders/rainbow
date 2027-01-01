# Plan: anonymous LLM-gist cloud service (2027-01-01)

Status: plan only, no code written. This is the implementation-ready plan for
the public, anonymous, free Rainbow feed: LLM gists plus links to the
originals, no images, no accounts, no cookies, no paid tier, no server-side
per-user state, with client-side topic filtering. Local Rainbow keeps every
feature and stays the default build.

Related reading, in this order:
[`docs/cloud.md`](../cloud.md) (cost model and hosting shape),
[`docs/legal-notes.md`](../legal-notes.md) (legal posture and the two
disciplines), [`docs/performance.md`](../performance.md) (current measured
baselines), [`docs/decisions.md`](../decisions.md),
[`docs/build/quality-gates.md`](quality-gates.md).

Workers implement from [`cloud-work.md`](cloud-work.md). Progress lives in
[`cloud-status.tsv`](cloud-status.tsv), notes in
[`cloud-worker-notes.md`](cloud-worker-notes.md), and the nudge prompt in
[`cloud-nudge-prompt.md`](cloud-nudge-prompt.md).

## 1. Product definition and non-negotiables

**Cloud product.** One anonymous, shared, read-only world feed. Each card is
a story with title, source, relative time, topic, an LLM-written gist, and a
link to the original publisher. The story page shows the gist and the link
out. There is no full article text, no lead image, no ask/research, no saved
items, no accounts, no cookies, no analytics, no ads, no paid tier. Topic
filtering happens in the browser (localStorage) and never reaches the server
as state. Everything on the public internet is a GET or HEAD.

**Local product.** The existing `rainbow` binary with all features unchanged:
images, ask, research, sources editing, preferences, saved, pairing, diary,
weekly learning, topic weights, all feature flags.

**Two builds from one repo.**
- `rainbow` (default): local build, all features, unchanged behavior. This is
  the downloadable reader.
- `rainbow-cloud`: built with Cargo feature `cloud` (working name; C01 fixes
  the exact name) so local-only handlers, UI, features and dependencies are
  compiled out, not just hidden. It refuses to start unless config says
  `profile = "cloud"`. Compile-time stripping shrinks the binary and removes
  dangerous code paths; the runtime profile is a second lock.

**Non-negotiables (all tasks):**
- Never weaken the fetch guard, access rules, grounding checks or privacy
  limits to pass a test.
- Cloud never stores or serves full article text. Fetch only to make the
  gist, then discard; per [`docs/legal-notes.md`](../legal-notes.md).
- Cloud honours publisher TDM/AI opt-outs per source.
- Cloud serves no images, no accounts, no cookies, no third-party requests.
- Cloud stays free and non-commercial.
- Changes to ranking, prompts or thresholds need an evaluation result and a
  decision entry in `docs/decisions.md`; every prompt version is recorded
  there (G29 test enforces it).
- Speculative local features stay behind `feature.<name>` flags, default off.
- The repo is public: no personal details, secrets, hostnames, IPs, account
  names or real article text in code, tests, docs, logs or commits.
- No secret ever appears in argv, environment dumps, logs, error strings,
  test fixtures or CI output.

## 2. Route and feature matrix

| Area | Local `rainbow` | Cloud `rainbow-cloud` | Notes |
|---|---|---|---|
| `/`, `/feed` | full feed | shared sealed feed, gist cards + links | Cloud page byte-identical for all visitors per window; CDN-cacheable. |
| `/story/{id}` | full reader | gist + metadata + "Read at source" link | No full text, no media, no reader tools, no feedback/save/ask. |
| `/topics` | topic tiles | topic picker that writes localStorage | Cloud filters cards client-side; no server state. |
| `/search` | full-text | title + gist + source search only | Public content only; rate-limited; not cached. |
| `/saved` | server-saved | removed (404) | No per-user server state. |
| `/sources` | manage/import/export | removed from UI (404); admin CLI only | Attribution lives on `/about`. |
| `/settings` | full settings | removed (404) | Header layout/theme controls stay, client-side. |
| `/what-changed` | revisions page | removed (404) | |
| `/preferences` | topic weights + diary | removed (404) | Client-side topic filter replaces it. |
| `/pair` | phone pairing | removed (404) | No LAN/media surface. |
| ask / research | model-backed | not compiled, endpoints absent | |
| `/media/*` | lead images | not compiled, 404 | Image jobs disabled in cloud. |
| `/stats` | local telemetry | removed publicly; admin-only on loopback | `/healthz` stays minimal public. |
| `/about` | optional link | **new primary nav item** | What the site is, philosophy, how gists are made, privacy promise, source attribution, opt-out/takedown contact, download link for local Rainbow. |
| `/admin/*` | n/a | loopback-only admin port (separate listener) | Never exposed through CDN. |
| Header controls | layout + theme | layout + theme, client-side only | |
| Nav items | Feed, Topics, Saved, Sources, Search, Changes, Settings | Feed, Topics, Search, About | |

`/about` is the one new menu item. It should read like the philosophy in
`docs/philosophy.md` in plain words, not a technical README: what Rainbow is,
why it exists, how a gist is made (model reads public article text, writes a
short grounded summary, links out; full text is discarded), what it never
does (no accounts, no cookies, no tracking, no images, no full text, no ads,
no paid tier), how to run the full reader yourself (download link), and how
publishers opt out or ask for a takedown.

## 3. Architecture

### 3.1 Build profiles and code layout

- Add Cargo feature `cloud` to `rainbow-cli` and a second binary target
  `rainbow-cloud` built only with that feature. Keep the default `rainbow`
  target identical for local users.
- Gate local-only modules/routes/UI strings with `#[cfg(feature = "cloud")]`
  (or `not(feature = "cloud")`) in `router.rs`, `render.rs`, `main.rs` and
  `rainbow-llm`. Do not build local-only handlers into the cloud binary.
- `profile = "cloud"` in config is mandatory for the cloud binary and is
  rejected by the local binary's validator only if someone tries to run the
  cloud profile from the local build? Local build may accept the profile for
  testing, but local default is `profile = "local"`; the cloud binary exits
  with a clear error if the config is missing `profile = "cloud"`.
- The cloud binary refuses settings that violate the posture (for example
  `feature.images = "on"`, remote provider hosts not on the allowlist,
  accounts/cookies if any ever exist) at `validate` and at startup.
- Measure binary size for both builds; the cloud build must not be larger than
  the local build, and the local build must not grow without a recorded
  reason.

### 3.2 Serving path

```
visitor -> Cloudflare edge (TLS, cache, WAF, rate limit)
        -> cloudflared tunnel or Authenticated Origin Pulls (origin private)
        -> rainbow-cloud origin (tiny Rust server, SQLite read-only on read path)
```

- **Pre-rendered sealed pages.** At a fixed window (config, default 300 s)
  render each feed page once to HTML bytes, store in an in-memory bounded
  cache (and optionally `data/pages/`), and serve the same bytes to every
  visitor in that window. ETag is the strong hash of the bytes; `304` when
  `If-None-Match` matches. `Cache-Control: public, max-age=<window>,
  stale-while-revalidate=<2*window>`. Story pages are cached per story
  revision until the next window. No request-specific content (no nonce that
  changes per request, no per-request timestamps in the cached page; relative
  times are rendered from the window's render clock).
- **Static assets** (`ui.css`, `ui.js`, `boot.js`, PWA icons) stay embedded in
  the binary, content-hash versioned, immutable cache headers.
- **Origin never compresses** if Cloudflare compresses at the edge; keep
  responses small regardless. Prefer Brotli/gzip at the edge; test page
  weights.
- **No cookies ever.** No `Set-Cookie`; no session; no user state. A test
  asserts zero `Set-Cookie` across the whole route matrix.
- **Search** is the only dynamic read (`/search?q=`): query over titles,
  gists and source names only (no bodies); cap query length, rate-limit per
  IP at the edge and origin (in-memory token bucket, no IP logging).
- **Purge** the CDN cache on deploy and when a new seal window changes the
  feed if the edge TTL is longer than the window; a deploy script calls the
  Cloudflare purge API with a scoped token.
- **CDN cache rules:** cache `/feed`, `/story/*`, `/topics`, `/about` and
  static assets; bypass `/search`, `/healthz`, `/admin/*`, everything else.
  Strip/ignore cookies in cache key (there are none); do not enable features
  that inject third-party scripts (e.g. Rocket Loader) or track visitors.

### 3.3 Content pipeline

- Ingest the curated starter pack (and any admin-installed sources) on the
  existing scheduler. Keep the existing fetch guard, conditional GET,
  robots/refusal handling, and SSRF protection.
- Deduplicate/cluster stories before spending model calls; one gist per
  cluster/story, never per duplicate. Clustering uses the existing
  deterministic/extractive path unless an eval shows model clustering earns
  its cost.
- For each story eligible for a gist: fetch full article text through the
  guarded fetcher (only when extraction is enabled and the source has no
  TDM/AI opt-out), send a bounded, cleaned input to the configured model,
  validate the reply with the existing grounding guards, store only the gist
  (plus short validated quotes if the gist format uses them), and then
  discard the full text: `stories.body` and `article_texts` rows for the
  story are cleared (or never persisted), per the legal discipline.
- Cloud model tasks: `summary` only (gists). `comparison`, `figures`, `ask`,
  `research` and model `cluster` are off/extractive in the cloud profile.
  Timeline data inside the summary reply may be kept only as part of the gist
  payload if it is validated and displayed as part of the gist; otherwise
  drop it in cloud to keep the card simple (decide in C06 and record it).
- No images: image fetch/re-encode jobs are off; `/media/*` absent.
- Extractive fallback: when the model is unavailable, budget-exhausted, or
  returns invalid output, the existing extractive gist is stored and used.
  The reader never waits on a model.
- Retention: prune stories/gists per existing retention config; keep the DB
  small. Backups via existing `backup`/`restore`; snapshot timer on host.
- Single process with the existing worker + scheduler threads; SQLite WAL;
  bounded queues; graceful shutdown; disk-space guard (stop writes before
  reads degrade).

### 3.4 Client-side topic filtering

- Cards carry their existing topic metadata and `data-topic` attributes.
- On `/topics` (cloud), the reader picks topics; the selection goes to
  `localStorage["rainbow-topics"]` only. JS hides cards whose topic is not
  selected, shows a small "Showing: X, Y — Edit" chip, and "Show all".
- No server query changes, no cookies, no request personalization. Server
  output remains byte-identical for everyone in the window.
- Works with JS disabled (default all stories); filter is progressive
  enhancement. Keyboard accessible, accessible labels, reduced-motion safe.
- Server-rendered `?topic=slug` links (cacheable per topic) keep working for
  noscript/sharing.

### 3.5 Admin and operations plane

- Admin listener bound to `127.0.0.1:8183` (configurable, never public
  through the CDN), or the same process with a separate port. Serves
  `/admin/stats` JSON, `/admin/metrics` Prometheus text (optional),
  `/admin/readyz`. Protected additionally by `RAINBOW_ADMIN_TOKEN` when
  accessed over SSH tunnel if desired; constant-time compare; token never
  logged.
- CLI admin commands in the cloud binary: `validate`, `doctor`, `ingest`,
  `sources list|install`, `backup`, `restore`, `admin stats`. Destructive or
  config-changing commands run by SSH/ops only.
- Public `/healthz` returns `200 {"ok":true,"version":"..."}` (no internals,
  no DB paths, no budgets). Full readiness lives on admin.

## 4. Privacy and security (locked down and provable)

**Assets:** public content database (stories, gists, sources), server config,
OpenRouter API key, admin token, deploy key, host OS, CDN config. There is no
user data to steal because none is collected.

**Threat model:** internet scanners and bots; DDoS/flood; origin IP discovery
and direct-to-origin bypass; XSS via malicious feed/article content; SSRF via
feed URLs; resource exhaustion (queries, jobs, disk); secret theft from host
or CI; supply-chain compromise; wrong CDN cache config; malicious model
provider/response; legal takedown/opt-out.

**Controls:**

- **Read-only HTTP.** Cloud accepts only GET/HEAD; all other methods return
  405 with `Allow: GET, HEAD`; request line/header limits; no request bodies.
  Test every route and method.
- **Headers/CSP.** Strict `Content-Security-Policy` (self only; no inline
  scripts; remove inline event handlers/styles or hash/nonce them),
  `Strict-Transport-Security`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `Permissions-Policy` denying camera,
  microphone, geolocation, etc., `frame-ancestors 'none'`,
  `Cross-Origin-Opener-Policy: same-origin`,
  `Cross-Origin-Resource-Policy: same-origin`. No `Server` or version
  headers. Custom 404/405/500 without stack traces or paths.
- **No IP or PII retention.** In-memory rate limiting only; no access log of
  IPs; no cookies; no analytics scripts; logs never include IP, user agent,
  query text, headers, prompt/article text, or secrets. CDN analytics/logs
  configured for aggregate-only or off, with short retention and no raw IP
  logs.
- **Origin hardening.** Origin accepts traffic only from the CDN/tunnel:
  prefer Cloudflare Tunnel (no inbound ports, no public origin IP) or
  Authenticated Origin Pulls with firewall allowlisting Cloudflare ranges and
  SSH from the admin IP only. Origin TLS to the edge; HSTS at edge; TLS 1.2+
  at edge (1.3 preferred).
- **Service sandbox.** Dedicated unprivileged user; hardened systemd unit
  (`NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`,
  `PrivateDevices`, `ProtectKernel*`, `RestrictAddressFamilies`,
  `CapabilityBoundingSet=`, `MemoryMax`, `TasksMax`, `ReadWritePaths` only
  for the data directory); file perms 600/700 for secrets/config; OS minimal
  Ubuntu LTS, unattended-upgrades, SSH key-only, no root login, nftables
  default-deny.
- **Secrets.** OpenRouter key in `/etc/rainbow/cloud.env` (root/rainbow
  read-only, 600) or equivalent secret file, never in repo or config
  committed; referenced as `env:OPENROUTER_API_KEY`; API key with a provider
  spend/credit limit; separate dev/prod keys; rotation runbook. Pass the auth
  header to curl via `--config` stdin or a 600 temp file, never argv (argv is
  visible in `ps`). Redact secrets from all errors/logs; `.env`/secret files
  excluded from git and backups or encrypted.
- **Supply chain.** Commit and review `Cargo.lock`; `cargo build --locked`;
  `cargo audit` and `cargo deny` in CI; GitHub Actions pinned to commit SHAs
  with minimal `permissions`; no repository secrets available to PRs from
  forks; protected main branch; signed release artifacts and checksums;
  SBOM generated; secret scanning/push protection; repeatable build.
- **Egress.** Outbound firewall/allowlist: DNS, 80/443 to feed sources, and
  `openrouter.ai`; the model adapter rejects any other host; no other
  outbound calls.
- **Content safety.** Keep existing HTML escaping/sanitization and grounding
  checks; CSP is defense in depth. Treat model output as untrusted text
  (escaped, length-capped, no HTML). Model response parsing is bounded
  (max bytes, max tokens, timeout).
- **Legal.** TDM/AI opt-out respect (see C06), discard full text, no images,
  attribution/link to original, opt-out/takedown contact on `/about`,
  privacy page stating the "no data" model in plain language.

**Provable invariants (automated tests, see security test matrix):**
1. Zero `Set-Cookie` and zero cookie-driven responses on every cloud route.
2. Every non-GET/HEAD request returns 405 on every cloud route.
3. Removed local routes return 404 in the cloud build; local build still
   serves them (local non-regression test).
4. Cloud story page and database contain no full article body after a gist
   job (sqlite assertion in the temp-home E2E).
5. No network call to a model host outside the allowlist; http and lookalike
   hosts rejected; secret never in argv, logs or error text (unit tests).
6. Security headers and CSP present on every HTML response, and enforced in a
   real Chrome run with console errors = 0.
7. Log output fixtures contain no IP, query text, secret or article text.
8. Public `/stats` 404; admin endpoints 401/403 without token on the admin
   port and unreachable on the public port.
9. `cargo audit`/`cargo deny` clean or documented; public scan clean.
10. Live check: TLS/HSTS, header scan, cache headers, cookies empty, uptime.

## 5. Reliability, performance, footprint

Baselines from `docs/performance.md` (live local instance): binary ~4.2 MB,
CSS 23 KB, JS 40 KB, RSS ~33 MB typical (68 MB peak), feed avg 27 ms, first
paint 92 ms desktop / 36 ms mobile, CLS 0, console errors 0.

**Cloud budgets (task C21 enforces):**

| Metric | Target |
|---|---|
| Cloud binary size | ≤ local binary size, target ≤ 4.5 MB stripped |
| Idle RSS | ≤ 40 MB typical, ≤ 96 MB peak during jobs |
| Cold start to `/healthz` | < 300 ms |
| Origin feed render p95 | ≤ 50 ms on 1 vCPU (cached miss) |
| CDN cache hit ratio (HTML) | > 99% in steady state |
| Feed HTML (uncompressed) | ≤ 25 KB; story ≤ 20 KB |
| CSS / cloud JS | CSS ≤ 25 KB; JS ≤ 40 KB |
| First paint (Chrome, same test as reading flow) | desktop ≤ 150 ms, mobile ≤ 100 ms |
| Model calls on read path | zero (instrumented test) |
| Console errors / CLS | 0 / 0 |
| Error responses | no stack trace, no path, no secret |

**Reliability:** systemd `Restart=always`, `RestartSec=3`, optional watchdog;
graceful shutdown on SIGTERM; health check + external uptime monitor;
atomic release directories with previous release kept for rollback; DB
backup timer + offsite copy (public data, still backed up) + restore drill;
disk-space guard; bounded job queue, retries with backoff, provider circuit
breaker; if model is down the feed still renders extractive gists; CDN
serves stale on origin outage; no single background job can block reads.
Failure drills are part of C21: kill -9, corrupt DB/restore, disk fill in
temp home, provider timeout/429/500, budget exhausted, deploy rollback.

## 6. OpenRouter plan (efficient, private, budgeted)

**Adapter (C04).** New remote-provider path separate from the loopback
guard: `is_local_endpoint` stays as-is for local; a new allowlisted remote
check accepts only `https://openrouter.ai/api/v1` (exact host, https only,
no userinfo, no lookalike suffixes) and only when config explicitly selects
the remote provider for that task. Auth via `Authorization: Bearer` passed
through curl's stdin config (never argv); `--proto =https`, TLS verify on,
connect/max time bound, response size cap, JSON parse bounded. Parse
`usage` (prompt/completion tokens, cost where provided) and store per-task
spend. No prompt/response bodies in logs. Missing key/network/budget error
falls back to extractive with a logged reason code only.

**Model choice.** Pin one open-weight flash-class instruct model by exact
slug in config (no auto-selection in production). Prefer non-reasoning
models or disable thinking tokens; reasoning tokens cost real money. Record
the slug, prices checked date and eval result in `docs/decisions.md` (C19).

**Routing/privacy.** Send provider preferences that minimize price and deny
data collection where the API supports it (`data_collection: "deny"`,
price-sorted routing, allow fallbacks); do not route to providers that
require logging. Use `:batch` variants (about half price) for background gist
jobs if the batch submit/poll flow is reliable; otherwise standard route with
the cheapest allowed provider. Verify the current API shape and pricing at
implementation time and record the date.

**Token economy.**
- Clean and trim input: title + cleaned article text capped (tune on eval,
  start ~6k chars); strip boilerplate before sending.
- One call per story/cluster; never for duplicates, opt-out sources, very
  short bodies, or unchanged revisions (content hash).
- Small versioned prompt; tight `max_tokens` (gist only, no long essays);
  temperature 0.2; single attempt + at most one repair retry on invalid
  output.
- Store the gist only; discard input and output bodies after parsing.
- Daily budget claims are atomic; a hard daily job cap and OpenRouter key
  spend cap are the two brakes. Budget exhausted → extractive fallback.
- Metrics: calls, tokens, cost estimate, latency, failure reasons, cost per
  gist; admin-only; weekly review. No per-user or per-IP data.

**Off-peak/batch:** where provider pricing varies by time, schedule the
bulk gist job off-peak (config); batch where supported. Never depend on
pricing assumptions without re-checking.

**Live eval (C19, owner token):** `scripts/eval_cloud_gist.py` runs a
bounded set of fixture stories (cap spend, e.g. a few cents), reports
quality against summary@3/extractive, tokens/cost/latency, and writes the
decision entry. Tests never call the real API; unit tests use a mock
provider. Pricing snapshot for candidate models checked 2027-01-01:
[`openrouter-pricing-2027-01-01.md`](openrouter-pricing-2027-01-01.md)
(DeepSeek V4.1 Flash price-sorted route ~$5-19/month at 500-2,000
stories/day; batch route cheaper still; small-class candidates Qwen3.7
Flash and Qwen3.5-9B are cheaper again at comparable summarisation
grounding quality, so the C19 eval tests all three side by side).

## 7. Hosting: comparison, recommendation, and exact setup

Prices checked 2027-01-01; verify at purchase. Note that the cloud profile
needs no images and no local GPU, so a tiny VM is enough.

| Option | Compute + disk + IP | Egress | Notes |
|---|---|---|---|
| **Azure B1s** (1 vCPU/1 GB) | ~$7.59 compute + ~$4.80 disk + ~$3.65 IPv4 ≈ **$16/mo** | first 100 GB free, then ~$0.087/GB | **Chosen by owner 2027-01-01** (existing `az` login + credits). Enough for cloud profile (no images, 33 MB RSS, remote model). |
| **Azure B1ms** (1/2 GB) | ~$15 + disk/IP ≈ **$21-24/mo** | same | Comfortable small tier; parameter option. |
| **Azure B2s** (2 vCPU/4 GB) | ~$30 + disk/IP ≈ **$36-39/mo** | same | Comfortable fallback tier if B1s RSS is tight. |
| **Azure Front Door Standard** (edge/CDN/WAF) | $35/mo base | $0.083/GB to visitors, $0.009/10k requests | **Chosen by owner 2027-01-01** (single-vendor simplicity; credits). Custom WAF rules included; managed rules/bot protection are Premium ($330) and not needed per owner's jacksonlights experience. Switchable to Cloudflare free later. |
| Hetzner CX23/CAX21 (EU) | ~$6-12/month, 20 TB included | included | Cheapest fallback; documented but not chosen. |
| Cloudflare free | $0 | $0 | Documented fallback edge (Tunnel, privacy-first analytics); switch later if desired. |
| Domain | meadow.news (owner bought 2027-01-01, GoDaddy) | n/a | |
| OpenRouter gists | ~$5-19/mo on DeepSeek V4.1 Flash at 500-2,000 stories/day | n/a | **Cap $25/month (owner-confirmed 2027-01-01)**; telemetry must show spend and budget exhaustion. |

**Host decision (owner, 2027-01-01): Azure VM + Azure Front Door Standard.**
The owner already has the `az` CLI logged in and subscription credits, and
prefers one vendor and manual WAF rules (their jacksonlights site runs on
Front Door custom rules without managed rule sets). Use Azure B1s with
Standard SSD (B1ms/B2s parameters available) behind a Front Door Standard
profile. Hetzner and Cloudflare free remain documented fallbacks (the
artifacts are provider-neutral); if costs or credits change, the owner
decides, not the workers.

**Topology (chosen):** Front Door Standard in front; `meadow.news` CNAMEs
to the Front Door hostname from GoDaddy (no nameserver move needed);
managed TLS certificate on the profile. The origin VM keeps a public IP but
its NSG allows inbound 443 **only** from the `AzureFrontDoor.Backend`
service tag (plus SSH from the admin IP), so the app is reachable only
through the edge. Front Door caches the public pages (cache rules below),
rate-limits `/search` via a custom WAF rule, and purges on deploy. Origin
binds 127.0.0.1 + the edge-facing port; admin port never exposed.

**Azure path (`deploy/cloud/azure/`):** Bicep + `deploy-cloud-azure.sh`
using `az`:
- Resource group, location parameter (default EU region), VNet + subnet,
  NSG (inbound 443 only from `AzureFrontDoor.Backend` service tag; SSH only
  from admin CIDR), Ubuntu 24.04 LTS VM (default Standard_B1s, parameter
  for B1ms/B2s), 30 GB Standard SSD, public IP (needed behind Front Door
  Standard; private link is Premium-only), Front Door Standard profile +
  endpoint with managed certificate for meadow.news, cloud-init installing
  the package from C13, creating the `rainbow` user, writing config,
  starting hardened systemd unit, enabling unattended-upgrades and
  journald limits.
- Secrets: OpenRouter key supplied at deploy from an owner-provided secret
  (prompt/env; never echoed) written to `/etc/rainbow/cloud.env` mode 600; no
  secrets in Bicep parameters files or git.
- Optional Azure Key Vault if the owner prefers; not required.
- Azure Budget alert at a small monthly amount (VM + Front Door); destroy
  script with confirmation (`destroy-cloud-azure.sh`).
- CI deploy can use GitHub OIDC federated credential scoped to the resource
  group (no stored Azure password) or the provider-neutral SSH forced-command
  deploy; choose SSH deploy as primary (works for both hosts) and document
  the OIDC alternative in C15.

**Hetzner path (`deploy/cloud/hetzner/`):** cloud-init user-data that does
the same as Azure cloud-init + firewall rules; optional `hcloud` CLI
commands in `SETUP.md`; all provider-neutral artifacts shared with Azure.

**Front Door setup (`deploy/cloud/azure/SETUP.md`):** custom domain with
managed certificate (CNAME + TXT validation from GoDaddy); origin group +
health probe on `/healthz`; caching enabled for public HTML/static with
query-string handling per the sealed-page design, bypass for `/search` and
admin paths; compression on; custom WAF rules only (owner-proven pattern):
rate limit on `/search`, block common scanner paths, geo/ASN rules if
wanted; diagnostic logging configured privacy-first (disable or sample; do
not retain raw visitor IPs long); purge endpoint used by the deploy script;
HTTPS redirect + HSTS enforced at the origin headers too.

**Cloudflare fallback (`deploy/cloud/cloudflare/SETUP.md`):** kept
documented for a later switch: proxied DNS record, Tunnel or Authenticated
Origin Pulls, free managed WAF + rate limiting, privacy-first analytics,
purge token scoped to Zone.Cache Purge only. Switching is a DNS/nameserver
change plus origin firewall update; no app change.

**Staging:** optional second VM or local tunnel-backed staging; production
deploy only after owner sign-off on the local demo (C18) and live checks.

## 8. CI/CD from the repo

**CI (C14, extend `.github/workflows/`):**
- Existing rust + checks jobs stay green and unchanged for local builds.
- New cloud job(s): `cargo build --release -p rainbow-cli --features cloud`
  (exact target name fixed in C01); run cloud unit tests and
  `scripts/cloud_check.sh` (temp-home cloud fixture E2E); run
  `python3 scripts/validate_cloud_build.py`; size budget check; `cargo
  audit`; `cargo deny`; `cargo metadata`/SBOM generation; `check_public.sh`;
  upload artifact `rainbow-cloud-<version>-linux-x86_64.tar.gz`; minimal
  `permissions: contents: read`; actions pinned to SHAs; no repository
  secrets in PR jobs; network tests mocked.
- Hermetic Chrome cloud flow test (`scripts/cloud_flow_check.py`) runs when
  Chrome is available (same pattern as `reading_flow_check.py`).

**CD (C15, `deploy-cloud.yml`):**
- Trigger: tag matching `cloud-v*` from main (owner creates tag after CI) or
  `workflow_dispatch` with environment `production`.
- Environment protection requires owner approval; concurrency = one deploy.
- Steps: checkout tagged commit → build cloud binary with `--locked` →
  tests/size gate → create tarball + SHA-256 + signature/provenance →
  upload GitHub Release → deploy over SSH to the origin using a dedicated
  deploy user whose authorized_keys entry is restricted to a forced command
  (`rainbow-deploy`) that accepts a tarball path, verifies checksum, backs up
  DB, installs to `/opt/rainbow/releases/<version>`, atomically flips
  `/opt/rainbow/current`, restarts, waits for health, rolls back on failure →
  purge Cloudflare cache via scoped token → post-deploy smoke checks
  (HTTPS headers, `/healthz`, `/about`, feed page, admin stats over SSH) →
  emit summary. Host key pinned; secrets from GitHub environment secrets
  only; never printed. No deploy from forks or PRs.
- Rollback: manual workflow_dispatch with previous version, or the deploy
  script's `--rollback`; DB backup restored only if migration requires it.
- `OPENROUTER_API_KEY` is set on the host by the owner, not carried through
  CI if avoidable; if CI must set it, use an environment secret and write it
  via stdin, never argv.

**Secrets checklist (names only, values never in repo):** `CLOUD_SSH_KEY`,
`CLOUD_HOST`, `CLOUD_SSH_KNOWN_HOSTS`, optional `AZURE_CREDENTIALS` (OIDC
or service principal for AFD purge/Bicep), optional `OPENROUTER_API_KEY`,
`CLOUDFLARE_API_TOKEN` only if the Cloudflare fallback edge is ever used.
Owner enters them in GitHub environment settings.

## 9. Logs, telemetry and admin (valuable, minimal, private)

**Collected (aggregate only):**
- Per route label (ids collapsed): request count, status buckets, p50/p95/
  max latency, bytes, cache hit/miss (origin-side).
- Pipeline: ingest runs, new stories, gists written/extractive fallback,
  job queue depth, failures by reason code, last successful ingest time.
- Model: calls, prompt/completion tokens, estimated cost, latency, error
  codes; daily budget used/limit; **monthly spend vs the $25 cap** (owner-
  confirmed 2027-01-01).
- Host: DB size, asset count (should be 0 in cloud), process RSS/CPU
  (self-reported or systemd), disk free, uptime, build version.
- Errors: bounded ring of recent error summaries with reason codes, no
  article text, no prompt/response, no paths beyond generic labels.

**Budget-exhaustion visibility (owner requirement, 2027-01-01):** when the
cap is hit or approached and the service can no longer run model gists for
new stories, telemetry must say so plainly, not just silently degrade:
- a reason-coded log event (`budget_exhausted` / `budget_near_limit` at
  80% of cap) with the day's spend, no secrets;
- admin stats fields: month-to-date spend, cap, percent used, stories
  awaiting a model gist (backlog), extractive-fallback count and rate;
- the daily ops digest leads with the spend/cap line when either event is
  active;
- the feed keeps working on extractive gists, but the backlog number shows
  the owner exactly how much processing the cap is blocking, so they can
  raise it or optimize with real patterns in hand (owner: "we can optimize
  more when it's running and we see the patterns").

**Never collected:** IP addresses, user agents, cookies, referrers, search
query text (count only), user identifiers, device IDs, third-party
analytics, prompt/article bodies, secrets. No outbound telemetry: metrics
stay on the box in SQLite `ops_metrics` (rotating ~14 days) and memory.

**Access for the owner:**
- `ssh -L 8183:127.0.0.1:8183 <host>` then
  `curl -s http://127.0.0.1:8183/admin/stats | python3 -m json.tool` (plus
  optional admin token header).
- `rainbow-cloud admin stats` CLI over SSH (human summary: uptime, routes,
  budgets, recent errors).
- `journalctl -u rainbow-cloud --since today` / `-f`; logs are JSON lines
  with redacted fields, journald capped (`SystemMaxUse=100M`,
  `MaxRetentionSec=14day`); `rainbow-cloud admin logs` optional wrapper.
- Optional local daily ops digest written to a root-only file or emailed by
  the host (owner opt-in); no third-party monitoring agent. External uptime
  probe hits only `/healthz`, no cookies, no query.
- CDN analytics: aggregate only with IP anonymization/raw logs off.

**Why valuable:** route latency, cache hit ratio, job/gist throughput, model
spend and fallback rate, disk and uptime are exactly the numbers that catch
regressions and cost surprises, without collecting a single fact about a
reader.

## 10. Testing: local, owner, and production

**Automated (per task and gate):**
- Existing full gate (`cargo fmt`, `clippy -D warnings`, `cargo test
  --workspace`, `validate_build`, `check_packet`, `check_public`) stays
  green for local.
- New `scripts/cloud_check.sh`: temp home with fixture corpus, build/run
  cloud binary on a free port; assert route matrix, 404s for removed routes,
  headers/CSP, no Set-Cookie, GET/HEAD only, gist page has no body/images,
  DB has no full text after a gist job, `/about` content and local download
  link, client topic filter data present, cache headers/ETag, two requests
  in a window are byte-identical, budget cap stops model calls and falls
  back to extractive, mock OpenRouter request/response and secret handling,
  admin port auth, logs contain no secret/IP/article. Fail loudly on any
  missing assertion.
- `scripts/cloud_flow_check.py` (real Chrome via CDP like
  `reading_flow_check.py`): desktop/mobile, light/dark, nav = Feed/Topics/
  Search/About, `/about` renders, topic picker writes localStorage and
  filters cards, reload persists, cookies empty (CDP cookie list), no
  third-party requests, no console errors, CLS 0, screenshots under
  `/tmp/opencode/cloud-flow/`, page-weight asserts.
- `scripts/cloud_perf_check.sh` (C21): binary size, RSS, CPU, cold start,
  render p50/p95, HTML/CSS/JS bytes, load test bounded against origin and
  simulated cache, failure drills, soak.
- Mock provider server for unit/integration tests (loopback only, records
  request headers without printing the key); real OpenRouter only in the
  bounded eval (C19) with the owner's token.

**Owner test (C18):** run `scripts/cloud_demo.sh` locally (fixture corpus,
cloud profile, no real token required; optional `OPENROUTER_API_KEY` for a
bounded live gist), open the URLs printed, follow
`docs/build/cloud-owner-checklist.md` (created in C18): feed looks like
gists + links, no images, nav has only Feed/Topics/Search/About, About
explains the site and links to local download, topic filter persists, no
cookies in devtools, view mobile + dark, story page links out and has no
full text, speed feels instant. Owner approves before C20.

**Production verification (C20):** `scripts/cloud_live_check.sh` checks
HTTPS/HSTS/headers/cookies, cache HIT/MISS headers, `/healthz`, `/about`,
feed content, story page, admin stats over SSH tunnel, journal logs,
backup exists, provider budget state, uptime probe; record output in
`cloud-worker-notes.md`. Rollback if any check fails.

## 11. Decisions made for this plan (small models do not need to ask)

| Area | Decision |
|---|---|
| Build split | Cargo feature + `rainbow-cloud` binary + runtime `profile = "cloud"` check. Local default unchanged. |
| Cloud surface | Feed, Topics, Search, About + header theme/layout only. Removed routes 404. `/about` is the only new nav item. |
| Cloud content | LLM gists + links; no images/comparisons/figures/ask/research/accounts/cookies/saved/preferences. Story page gist + link out. |
| Full text | Fetch → summarize → discard. `stories.body`/`article_texts` cleared or never stored; assert in tests. |
| Opt-outs | Honour robots/site TDM/AI opt-outs and a config denylist; never fetch gist text from opted-out sources. |
| Model provider | OpenRouter-compatible HTTPS adapter, exact host allowlist, env secret via stdin config, provider price sorting + data_collection deny, batch/cheap route if reliable; extractive fallback. **Owner chose DeepSeek V4.1 Flash, price-sorted providers (2027-01-01)**; C19 live eval verifies real cost/quality and records the slug; Qwen3.7 Flash / Qwen3.5-9B stay documented cheap fallbacks. Working budget cap ~$25/month pending owner confirmation. |
| Budgets | Atomic daily claims; hard daily job cap; **$25/month OpenRouter cap (owner-confirmed 2027-01-01)** enforced key-side and tracked; budget-exhaustion telemetry per §9; owner raises cap or optimizes with real patterns. |
| Hosting | **Azure VM (B1s) + Azure Front Door Standard** (owner decision 2027-01-01: existing `az` login + credits, single-vendor simplicity, custom WAF rules like jacksonlights). Origin NSG allows 443 only from `AzureFrontDoor.Backend`. Cloudflare free and Hetzner documented as fallbacks; switching edges is a DNS/firewall change, no app change. |
| Name | **Decided (owner 2027-01-01): Meadow News, `meadow.news`** (bought from GoDaddy). "Rainbow" stays the working name in code/docs; UI brand strings, titles and About copy get renamed in a task before C20 deploy. Details in `docs/build/name-options.md`. |
| Privacy | No IP/PII/cookies/analytics; aggregate-only in-memory/SQLite metrics; admin loopback; public `/healthz` minimal; logs redacted + capped. |
| CI/CD | CI cloud build/test/size/audit/SBOM/public scan; CD on `cloud-v*` tag/manual with owner approval, atomic deploy + health/rollback, CDN purge, pinned actions/SHAs. |
| Owner approval | No production deploy, no real paid provider calls beyond the bounded eval, no DNS changes without owner. |
| Feature flags | Cloud fixed; local speculative features stay flag-gated; no default flips. |
| Prompt/ranking | Any prompt change needs eval + decision entry; G29 prompt version recorded. |
| Gate | Existing full gate + `scripts/cloud_check.sh` + `validate_cloud_build.py` + `check_public.sh` (if present) every task; UI tasks Chrome flow + screenshots; live/model tasks bounded eval. |

## 12. Definition of done and open owner questions

**Done when:** all tasks C00-C24 done; local profile non-regression green;
cloud live behind CDN+TLS; headers/cookies/privacy checked from the live
internet; `/about` with philosophy and local download link; feed of gists
and links with no full text/images; TDM opt-outs respected; OpenRouter
budget/spend capped and measured; logs and admin stats usable by owner;
backup/restore and rollback drilled; CI/CD green and deploy repeatable;
runbook and evidence in `cloud-worker-notes.md`; license/README docs updated.

**Open for the owner (needed at deploy time, not blocking code tasks):**
1. ~~Name~~ decided: **Meadow News, `meadow.news`** (2027-01-01).
   UI brand rename task still needed before C20 deploy.
2. ~~Host choice~~ decided: Azure (2027-01-01).
3. ~~Model slug~~ decided: DeepSeek V4.1 Flash (2027-01-01), C19 verifies.
   ~~Cap~~ decided: $25/month (owner, 2027-01-01), with exhaustion
   telemetry per §9.
4. Public opt-out/takedown contact method shown on `/about` (URL or form
   mailto; no personal email in repo).
5. Retention days for cloud gists/stories.
6. Whether to keep timeline data inside cloud gists or keep cards to plain
   gists (C06 proposes the simpler plain gist).
