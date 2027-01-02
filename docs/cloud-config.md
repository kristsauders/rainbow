# Cloud config

The cloud build (`rainbow-cloud`, Cargo feature `cloud`) reads the same
`config.toml` as the local build, from the data dir (`RAINBOW_HOME`,
default `data/`). The tracked template [`data/config.cloud.toml`](../data/config.cloud.toml)
(C07) is the starting point: copy it to the service's data dir as
`config.toml`, replace the placeholders, keep it secret-free. The local
build's defaults and behavior are unchanged by any of this; the keys below
are either shared (and documented the same) or cloud-only.

The cloud binary enforces its posture at startup and in `rainbow-cloud
validate`: any setting that breaks it is refused with a plain error naming
the key, before anything serves. The check is pure config code in
`crates/rainbow-config` (`cloud_posture_errors`), so it runs in the tests
of both builds.

## Posture: what is refused

- `profile` other than `"cloud"` (the cloud binary requires it; the local
  build accepts either value for testing).
- `feature.images = "on"` or `fetch.images.enabled = "on"`: the cloud
  serves no images and runs no image jobs (C01).
- `agent.<task>.strategy = "model"` for any task but `summary`: the cloud
  runs exactly one model task, the gist (C07). `ask`, `research`,
  `comparison`, `figures` and `cluster` stay `"extractive"`.
- Any `model.<task>.endpoint` that is not the exact allowlisted remote
  endpoint (C07). The allowlist is one implementation shared by the
  posture check and the transport adapter: `https://openrouter.ai/api/v1`,
  optionally with the `/chat/completions` suffix; https only, no userinfo,
  port, query, fragment, whitespace or lookalike hosts. A loopback
  endpoint is refused too: the cloud has no model server of its own.
- `cloud.allowed_remote_host` set to anything but `openrouter.ai`: the
  key mirrors the compiled allowlist and is not a knob (C07).
- Any key naming an account, cookie, session, auth or login surface: the
  cloud has none of those, ever. Today only `feature.*` and the fixed key
  lists can reach the check; if such a key ever becomes real, it is
  refused (C07).
- Malformed `[cloud]` knobs (C07): non-positive `cache_window_secs`,
  `max_input_chars` or `admin_port`; a `cloud.max_input_chars` that
  disagrees with `model.summary.input_max_chars`; `ai_optout_domains`
  entries that are not bare domains; `base_url` that is not https;
  `contact_url` that is neither https nor `mailto:`; `download_url`
  (C12) that is not https.
- Malformed C09 rate-limit knobs: `cloud.search_rate_limit` or
  `cloud.rate_limit_per_min` that are not positive integers of requests
  per minute; `cloud.trust_forwarded_for` that is neither `"true"` nor
  `"false"`.
- Malformed C11 log knobs: `cloud.log_level` that is not one of `error`,
  `warn`, `info` or `debug` (any casing).

## Keys

### Shared keys (same meaning as local)

| Key | Meaning |
|---|---|
| `profile` | `"cloud"` for the cloud build (required); `"local"` default. |
| `scheduler.enabled` | `"false"` disables the ingest scheduler (tests do). |
| `retention.story_days` | Prune stories/gists older than N days once a day; `0` disables. The cloud number is an open owner question (cloud-plan.md §12); the template ships 30. |
| `fetch.articles.enabled`, `fetch.articles.max_per_ingest`, `fetch.articles.backlog_per_tick` | Guarded full-article fetch for gists (C06): fetch once per story to make the gist, then discard the text. Existing SSRF/size guards apply. |
| `fetch.images.*` | Must stay off in the cloud (posture). |

### Sources

Sources are not a config key. They come from the curated starter pack and
the admin CLI: `rainbow-cloud sources install [pack.opml]` and
`rainbow-cloud sources list`. Every fetch stays behind the existing
guarded fetcher (SSRF guard, size cap, robots/refusal handling).

### Model (`[agent]`, `[model]`)

The cloud configures one provider for the one model task:

| Key | Meaning |
|---|---|
| `agent.summary.strategy` | `"model"` (the only task allowed to be). |
| `agent.{ask,research,comparison,figures,cluster}.strategy` | `"extractive"` (posture). |
| `model.summary.endpoint` | The allowlisted remote base, exactly. |
| `model.summary.model` | Pinned slug, live-verified by the C19 bounded eval (2027-01-01): `deepseek/deepseek-v4.1-flash`, the undated alias. |
| `model.summary.api_key` | A *reference*, never a raw key: `env:VAR` or a mode-600 secret file path. Raw values are refused by the resolver (C04). Default env var: `OPENROUTER_API_KEY`. |
| `model.summary.monthly_cap_usd` | The owner-confirmed `$25`/month cap (2027-01-01). Enforced key-side on the OpenRouter key; tracked here for the exhaustion telemetry (C05, cloud-plan.md §9). |
| `model.summary.provider_sort` | `"price"` (owner decision). |
| `model.summary.data_collection` | `"deny"` (owner decision): providers that log data are not routed to. |
| `model.summary.allow_fallbacks` | `"true"`. |
| `model.summary.reasoning_effort` | C19 follow-up (owner decision 2027-01-01): the pinned model reasons by default, and with reasoning on the production token cap returns empty gists; `"none"` disables thinking (eval-validated: fits the cap, cheaper, quality equal or better). Closed set `none`/`low`/`medium`/`high`/`max`, case-insensitive; anything else, including an absent key, sends no reasoning control. |
| `model.summary.max_tokens`, `temperature`, `input_max_chars`, `retries`, `retry_backoff_secs` | The C05 call shape; every value has a default and a clamp, so a malformed config can never widen the request or the spend. |
| `model.summary.daily_limit` | Hard daily brake on top of the monthly cap. |
| `model.summary.estimate_prompt_usd_per_1k`, `estimate_completion_usd_per_1k` | Unit prices for spend estimates when the provider reports no cost (C05). |

### Cloud-only (`[cloud]`)

| Key | Meaning | Consumer |
|---|---|---|
| `base_url` | The public site's https URL (canonical links on `/about` and `/privacy`). Placeholder until deploy. | C12 |
| `contact_url` | Opt-out/takedown contact shown on `/about` and `/privacy` (https or `mailto:`; never a personal email in the repo). Unset renders placeholder text, not a link. | C12 |
| `download_url` | The local reader's download/release page link on `/about` (https only). No release exists yet, so the template ships a placeholder for the C19/C20-era releases to fill; delete the line and `/about` carries a clearly-marked "not released yet" placeholder instead of a dead link. | C12 |
| `cache_window_secs` | Sealed-render window: each feed page renders once per window and is served byte-identical. Plan default 300. | C08 |
| `max_input_chars` | Operator-facing cap on article characters sent to the model; must agree with `model.summary.input_max_chars` (validate refuses drift). | template/C05 |
| `ai_optout_domains` | Publisher domains with a TDM/AI opt-out: no gist text is fetched from them. Comma-separated bare domains; empty for now. | C06 |
| `admin_port` | Loopback-only admin listener port (default 8183): `/admin/stats`, `/admin/readyz`, `/admin/metrics` on 127.0.0.1 only, never exposed through the edge; reach it over an ssh -L tunnel, optionally behind `RAINBOW_ADMIN_TOKEN` (constant-time compare, never logged). | C10 |
| `allowed_remote_host` | Constant mirror of the compiled allowlist (`openrouter.ai`); validate refuses drift. | C07 |
| `search_rate_limit` | `/search` token-bucket allowance: requests per minute per client (bucket capacity = one full minute). Default 30. | C09 |
| `rate_limit_per_min` | Catch-all token-bucket allowance on every other route (requests per minute per client). Default 600. | C09 |
| `trust_forwarded_for` | `"true"`/`"false"`: whether the edge's forwarded client address is read as the rate-limit client key. Default `"false"` (peer address keys the bucket). Trusted, the key is `X-Azure-SocketIP` when present (the real client IP Azure Front Door sets; a live capture showed it ignores client-sent X-Forwarded-For and that AFD's XFF ends with a varying internal IPv6), else the last `X-Forwarded-For` entry, else the peer. Forwarded addresses are used in memory only, never logged (cloud-plan.md §4). | C09 |
| `log_level` | The cloud build's JSON-line log filter on stderr: `error`, `warn`, `info` or `debug` (any casing; default `info`). Log lines carry only the closed field set (ts, level, event, collapsed route label, status, duration, bytes, cache state, stable reason codes) - never an IP, user agent, query, header, prompt, article text or secret - and nothing is sent off-box; `rainbow-cloud admin logs` tails the journald stream. | C11 |

The C09 rate limits are in-memory token buckets, one per client: past
the cap the oldest entry is evicted, nothing is persisted and no IP is
ever logged. `trust_forwarded_for` exists because the chosen edge is
Azure Front Door Standard (owner decision 2027-01-01) and the origin's
NSG admits nothing but the edge, so the only sender of forwarded
headers is the edge itself; with the key absent, buckets key on the
peer address and forwarded headers are ignored.

## Secrets

No secret ever lives in `config.toml`: the model key is an `env:` reference
or a mode-600 secret file path, resolved at call time and passed to curl
via its stdin config, never argv, never logged, never in an error string
(C04). The deploy writes the real key to the host's environment
(`EnvironmentFile`, C13). The tracked template carries placeholders only:
no keys, no personal emails, no real hostnames.
