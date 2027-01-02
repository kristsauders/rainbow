# Cloud security audit — 2027-01-02 (C20, live system)

Scope: the deployed Meadow News cloud system — Azure resource group
`meadow-news-cloud` (VM, NSG, VNet, public IP, Front Door Standard, custom
domain, budget), the Ubuntu host, the `rainbow-cloud` 0.2.x service, the
edge (Front Door + WAF), the GoDaddy DNS, and the GitHub CI/CD surface.
The local reader (the `rainbow` binary on the owner's machine) is out of
scope here; the local build's own tests and guards are unchanged.

Method: configuration inspection (Azure CLI, host files), live HTTP/TLS
probing against the public hostnames from outside, a short packet capture
on the origin to see the headers Front Door actually sends, `scripts/
cloud_live_check.sh`, the repo's own hardening/security check scripts,
supply-chain scan (`cargo audit`), and targeted code reading. Everything
bounded and against this system only; no load beyond a few hundred
requests.

## Summary

The posture is strong: anonymous GET/HEAD-only public surface with strict
CSP and full security headers, no cookies or accounts, no reader data
anywhere, loopback-only admin plane, origin reachable only from Azure
Front Door, key-only SSH restricted by NSG and ufw, sandboxed systemd
unit, privacy-safe JSON logs, a least-privilege CD service principal with
a just-in-time SSH window, and no `unwrap`/`panic!` in production code.

Real issues were found and fixed during the audit (all shipped in 0.2.1 /
0.2.2, deployed through the CD pipeline), plus items that are the owner's
decision or blocked on Azure.

## Findings

| # | Severity | Finding | Status |
|---|---|---|---|
| F1 | High | Rate-limit client key took the FIRST `X-Forwarded-For` entry. Azure Front Door preserves client-supplied XFF entries and appends, so a client could rotate a fake first entry and bypass the C09 `/search` limit (30/min) through the edge — reproduced live (40/40 200 with rotating XFF vs 429 without). | Fixed (0.2.2): key is `X-Azure-SocketIP`, verified from a live packet capture (it ignores a client-sent XFF); falls back to the last XFF entry, then the peer. Verified on the origin: 30 then 429 with rotating first entries; verified live through the edge after the 0.2.2 deploy: plain burst 30x200 + 10x429, then a rotating-XFF burst 40x429 (the bucket for our real IP stays empty), plain again 429. |
| F2 | Medium | The first fix attempt used the LAST XFF entry; a capture showed Front Door sends `<client entries>, <real client IP>, <varying 2a01:111:... POP IPv6>`, so the last entry varied per request and the bucket never filled through the edge. | Fixed in F1's final shape (`X-Azure-SocketIP` first). |
| F3 | Medium | CD could not SSH to the origin: NSG and ufw admit SSH from the admin IP only, GitHub runner ranges are ~5,800 CIDRs. The first cloud-v0.2.0 deploy failed at that step. | Fixed (0.2.1): just-in-time SSH window — a per-run NSG rule (`AllowGitHubDeploySsh`, the runner's `/32`) plus a ufw rule via VM run-command, closed in an `always()` step. Verified: the 0.2.1 and 0.2.2 releases deployed end to end and the cleanup removed both rules. |
| F4 | Low | A fresh cloud home seeded the fictional fixture corpus on first serve (public feed showed fixture stories until the first ingest). | Fixed: cloud `serve` no longer seeds (local keeps its first-launch seed); test `c20_fresh_cloud_serve_does_not_seed_fixture_stories`. |
| F5 | Low | `cloud-install.sh` reset `/etc/rainbow` to 755 on every reinstall (world-readable dir), drifting from the hardening spec. | Fixed (750); host converged with `hardening.sh`. |
| F6 | Low | `security_check.sh` warned on the ufw default policy because the short `ufw status` omits that line. | Fixed: reads `ufw status verbose`. |
| F7 | Low | `ci.yml` used mutable action tags while the cloud workflows pin SHAs. | Fixed: all workflows pinned to full commit SHAs. |
| F8 | Low | The GitHub `production` environment had no deployment branch policy. | Fixed: custom policy `main` branch + `cloud-v*` tag only, with the owner as required reviewer. |
| F9 | Info | Dependabot security updates were disabled. | Enabled; secret scanning + push protection were already on. |
| F10 | Info | Remote adapter live bugs found on first deploy: curl argv lacked `-K -` (the stdin auth header was never read → 401) and the stdin pipe was not closed after writing (curl waited on EOF → hang). | Fixed (0.2.0/0.2.1) with tests; first model gist stored live ($0.0001). |
| F11 | Info | The local I07 Host guard also ran in the cloud build and returned 403 "forbidden host" for the public hostname. | Fixed: guard is local-build only (cloud surface is GET/HEAD, cookieless, edge-only). |
| F12 | Info | `cloud_story_html` is now the story page; the local reader sheet's swipe gesture was gone on cloud. | Feature restored: swipe left/right on the cloud story page moves to next/previous story in the feed order (0.2.2). |
| O1 | Blocked | Custom WAF policy (rate-limit /search at the edge + scanner paths) cannot be created while the subscription feature `Microsoft.Network/AllowFrontdoor` is `Pending` (ApprovalRequired, requested 2027-01-02 02:13 UTC; the deploy API returns "Policy ArmResourceId has incorrect formatting"). | Registered; waiting on Azure approval. The C09 app-level limiters are active as the backstop; SETUP.md records the prerequisite. |
| O2 | Owner | The OpenRouter key's hard limit is **$30 total** (`limit: 30`, remaining ≈ $29.98), while the decision records a **$25/month** cap enforced key-side. The app tracks monthly spend against $25 and warns at 80%/100%, but the key-side brake is a total, not monthly, limit. | Owner decision: set the OpenRouter key limit to $25 (or accept $30 total), and rotate/reset as needed. |
| O3 | Owner | Offsite backup target and passphrase not configured (daily on-box snapshot + drill works; offsite step prints instructions). | Owner picks a target/passphrase (runbook §5). |
| O4 | Owner | `main` branch has no protection rules (no force-push/delete guard). | Recommendation: add a minimal ruleset (block force pushes/deletes) if the owner wants it; normal pushes keep working. |
| O5 | Info | Admin user has `NOPASSWD:ALL` sudo (needed because the cloud-init admin account is key-only with no password). The deploy user escalates only to `cloud_deploy.sh *` via the forced command. | Accepted; note that the admin account is the sensitive one — keep its key safe, and the NSG SSH source is a single admin `/32`. |
| O6 | Info | `cargo audit`: 0 vulnerabilities across 45 dependency crates. | Clean. |
| O7 | Info | No fail2ban / no SSH brute-force daemon installed. | Key-only auth (`PasswordAuthentication no`, `PermitRootLogin no`, `MaxAuthTries 3`, `AuthenticationMethods publickey`), NSG + ufw restrict SSH to the admin `/32`; fail2ban not needed. The JIT window briefly admits the runner `/32` key-only. |

## What was verified (evidence)

### Edge, TLS, DNS
- Origin is reachable only through Front Door: direct probes to the public
  IP on 443 and on the admin port time out (NSG).
- TLS terminates at Front Door with a managed certificate for
  `www.meadow.news` (DigiCert chain, valid to 2027-07-02); TLS 1.0/1.1
  rejected, TLS 1.2 accepted (minimum TLS 1.2 on the custom domain);
  `Strict-Transport-Security: max-age=31536000; includeSubDomains` on
  every page; `httpsRedirect` on the route; the apex 301-forwards to
  `https://www.meadow.news` over http and https.
- Headers on every page: strict CSP (`default-src 'self'`, no inline),
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `Permissions-Policy` (camera/mic/geo/payment/usb/... denied),
  `Cross-Origin-Opener-Policy: same-origin`,
  `Cross-Origin-Resource-Policy: same-origin`; no `Server` header; no
  `Set-Cookie` anywhere.
- Cache contract through the edge: `/feed` `public, max-age=300,
  stale-while-revalidate=600` + strong ETag + `x-cache: TCP_HIT` on the
  warm request; `/search` and `/healthz` never cached at the edge.
- DNS: `www` CNAME → Front Door endpoint, TXT `_dnsauth.www` matches the
  domain-validation token; GoDaddy nameservers; DMARC present
  (`p=quarantine`, registrar default); no SPF (no mail is sent from the
  domain — note only if mail is later set up).

### Network
- NSG inbound: 443 only from `AzureFrontDoor.Backend`, 22 only from the
  admin `/32`; every other inbound denied (Azure default deny-all).
  Outbound: default internet allow (needed for sources + OpenRouter).
- Host ufw: default deny incoming; 22 allowed from the admin `/32`;
  443 allowed (the NSG narrows the source). Only sshd (22),
  rainbow-cloud (443 + loopback 8183) and systemd-resolved (loopback 53
  only) listen.
- The temporary CD SSH window rule was verified removed after each deploy
  (NSG rule list back to the two rules; ufw 22 only the admin `/32`).

### Host
- Ubuntu 24.04 LTS gen2, Secure Boot standard (`securityType:
  Standard`); OS disk StandardSSD with Azure platform-managed encryption
  (public data; no CMK; no managed identity attached).
- SSH: `PermitRootLogin no`, `PasswordAuthentication no`,
  `KbdInteractiveAuthentication no`, `AuthenticationMethods publickey`,
  `X11Forwarding no`, `MaxAuthTries 3`, `PermitTunnel no`; auth log shows
  no failed logins in the window checked.
- Users: root, `meadowadmin` (key-only admin, sudo), `rainbow-deploy`
  (forced command + `restrict,no-pty`, home 700, sudoers only
  `cloud_deploy.sh *`), `rainbow` (system user, nologin, locked).
- Service unit: `User=rainbow`, `ProtectSystem=strict`, `ProtectHome=true`,
  `NoNewPrivileges=true`, `PrivateTmp=true`, `PrivateDevices=true`,
  `ProtectKernel*`/`ProtectControlGroups`/`ProtectHostname=true`,
  `RestrictAddressFamilies=AF_INET AF_INET6`, empty
  `CapabilityBoundingSet`, `MemoryMax=256M`, `TasksMax=128`;
  `systemd-analyze security` overall exposure 4.3 (OK).
- File modes: `/etc/rainbow` 750, `/etc/rainbow/cloud.env` 600
  `rainbow:rainbow`, `/var/lib/rainbow` 750, backups 750, releases 755
  root; `cloud.env` holds the OpenRouter key only (key never in the repo,
  never in argv, never in logs).
- Journald capped (100M / 14 days); `security_check.sh` clean, hardening
  `--check` clean after convergence.
- Pending Ubuntu security updates at the time of the audit
  (libtirpc, locales, rsyslog, sudo); unattended-upgrades is configured
  and enabled.

### Application
- Public verbs: only GET/HEAD; POST/PUT/DELETE/PATCH/OPTIONS/TRACE → 405
  with `Allow: GET, HEAD`; request bodies refused (400); removed routes
  (`/saved`, `/sources`, `/settings`, `/preferences`, `/pair`,
  `/what-changed`, `/stats`, `/media/*`, `/api/*`, `/admin/*`) → 404;
  story/unknown ids → 404; traversal and double-slash paths → 404;
  CRLF in query → no injected headers; `/search` reflects the query
  escaped (no script injection); junk params ignored.
- CSP strict (no inline scripts; the C09 Chrome check verifies
  enforcement); error pages carry no stack traces; `/healthz` is exactly
  `{"ok":true,"version":...}` and not cached; `/search` no-store.
- Rate limiting: `/search` 30/min per client, global catch-all 600/min,
  in-memory, bounded client table (4096), never logged; key =
  `X-Azure-SocketIP` (see F1/F2). Verified on the origin: 30 requests
  then 429, unchanged by rotating client-supplied XFF entries.
  Through the edge after the 0.2.2 deploy: plain burst 30x200 then
  429; a rotating-XFF burst stays 429 (spoofed first entries no longer
  reset the bucket).
- Admin plane: second listener bound to `127.0.0.1` only (`admin_bind_addr`
  is the single constructor), never registered on the public port; the
  SSH tunnel is the only path; `RAINBOW_ADMIN_TOKEN` optional
  (constant-time compare, never logged; not set on the host). Stats are
  aggregate only.
- Logging: closed-field JSON lines (ts, level, event, route, status,
  duration_ms, bytes, cache, reason, budget fields, port); `LogEvent` is
  the allowlist; free-text reasons are sanitized to stable codes; no IP,
  user-agent, query, header, prompt or article body; verified clean in
  the live journal (live check checks for IPv4 patterns and header terms).
- Content: story pages carry the stored gist + outbound `Read at source`
  (`target=_blank rel=noopener`), no article body (stored body discarded
  after the gist); no images except the inline SVG favicon; TDM/AI
  opt-outs are honoured before fetching (journal shows the opt-out
  fallbacks, e.g. `robots_tdm_disallow:anthropic-ai`).
- Privacy: no cookies, no accounts, no analytics, no third-party
  requests; `/about` and `/privacy` carry the accurate promises; the
  only external hosts in pages are the story outbound links.

### Model key and spend
- Key lives only in `/etc/rainbow/cloud.env` (600, `rainbow:rainbow`),
  read via the unit's `EnvironmentFile`; the curl transport passes it via
  stdin config only; never in argv, logs or the repo.
- Provider posture: exact host allowlist (`openrouter.ai`), price-sorted
  providers, `data_collection: deny`, `reasoning_effort: none`, bounded
  `max_tokens` 1024, retries 1, daily cap 500, $25/month cap tracked and
  warned at 80%/100%; extractive fallback on any failure. Live spend
  after the first hours: ~$0.02–0.03 of the cap. See O2 for the key-side
  limit discrepancy.

### Supply chain and CI/CD
- Workflows: all `uses:` pinned to full commit SHAs (cloud workflows and
  `ci.yml`); `cargo audit` 0 vulnerabilities; `check_public.sh` clean;
  secret scanning + push protection enabled; Dependabot updates enabled.
- Secrets: none at repository level; environment `production` carries
  CLOUD_SSH_KEY, CLOUD_SSH_KNOWN_HOSTS, CLOUD_HOST, AZURE_CREDENTIALS
  only; required reviewer (the owner) and deployment branch policy
  (`main`, `cloud-v*` tags); the SSH deploy key's host key is pinned
  (`StrictHostKeyChecking=yes`); the deploy key is forced-command only.
- Azure service principal `meadow-news-cd`: custom role **Meadow News CD
  deployer** (NSG rule write/delete, VM run-command, AFD endpoint purge,
  reads) scoped to the resource group only; no other RG-scoped role
  assignments. Rotate its secret on a schedule (runbook §9.5).
- Deploy path: tag or manual dispatch under `production` approval →
  build/test/scan → GitHub Release + SHA-256 + provenance attestation →
  JIT SSH window → forced-command install (checksum pinned, atomic flip,
  health-gated, auto-rollback) → edge purge → post-deploy smoke
  (healthz, feed, headers, about, admin stats over SSH) → JIT window
  closed. 0.2.0 failed at SSH (finding F3); 0.2.1 and 0.2.2 succeeded
  end to end.

## Owner decisions / follow-ups

1. **OpenRouter key limit** (O2): set the key's hard limit to match the
   $25/month policy (or explicitly accept $30 total); rotate the key
   periodically.
2. **WAF** (O1): blocked on Azure's `Microsoft.Network/AllowFrontdoor`
   approval. Once it flips, create the policy with the SETUP.md section 8
   commands (RateLimitSearch 60/min per IP at the edge + BlockScannerPaths)
   and attach it to the endpoint. Consider an Azure support request if it
   stays Pending.
3. **Offsite backups** (O3): pick a target + passphrase.
4. **Optional hardening**: minimal `main` branch ruleset (O4); apply the
   pending OS updates and keep unattended-upgrades cycling; rotate the CD
   service principal secret on a schedule; consider `UMask=0077` on the
   unit (cosmetic — `systemd-analyze` 4.3 OK).
5. Re-run `scripts/cloud_live_check.sh --url https://www.meadow.news --ssh
   <admin>@<origin>` after any edge or config change (runbook §8).

## Second pass (same day): hostile-input probes

Run after the 0.2.1/0.2.2 fixes landed, against the live edge:

- path traversal / dot segments / double slash / `..%2f` / `%2e%2e` ->
  404 (routes are matched literally; no filesystem path is derived from
  a URL). `/story/0`, `/story/-1`, a huge id -> 404.
- reflected XSS probe in `/search?q="><script>...` -> the query is
  echoed HTML-escaped, no script element in the response; `/feed`
  ignores unknown query parameters (nothing reflected).
- CRLF in the query -> no header injection; response headers clean.
- all non-GET/HEAD verbs (POST/PUT/DELETE/PATCH/OPTIONS/TRACE) -> 405
  with the Allow list; request bodies refused.
- unknown paths -> 404; removed routes -> 404; `/admin/*` -> 404 on the
  public port.
- Host header: requests with an unlisted Host do not route at the edge;
  the origin is reachable only through the edge (NSG), and the cloud
  build accepts the public Host by design (the local-only I07 guard was
  the thing relaxed).
- a packet capture on the origin confirmed the edge-supplied headers:
  Host is the public hostname, X-Azure-SocketIP is the real client IP,
  and client-supplied X-Forwarded-For entries are preserved only as
  leading, untrusted entries (never used as the rate-limit key).
- keep-alive HTTP/2 requests through the edge: `/feed` TTFB p50 12 ms
  (p95 19 ms), `/healthz` 25 ms, `/about` 28 ms, `/search` 32 ms
  (p95 118 ms) - see the performance report.

Residual risk notes (nothing found that grants access or changes state):

- The WAF policy remains the one missing edge control (O1); the origin's
  own read-only guard (GET/HEAD only, no bodies, token buckets, sealed
  cache) is the protection in the meantime.
- The origin's rate limiting is per-client in memory; a distributed
  attacker with many IPs can still send many requests - bounded by the
  edge cache on public pages, the 1 vCPU origin and the AFD edge, not a
  dedicated DDoS service (Front Door Standard includes the platform's
  DDoS protection).
- `X-Azure-SocketIP` is trusted because only Front Door can reach the
  origin (the NSG is the security boundary; the runbook's origin-bypass
  check is the guard to keep).
