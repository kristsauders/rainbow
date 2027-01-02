# Azure hosting setup (C16)

Meadow News on an Azure VM behind Azure Front Door Standard. This document
covers provisioning (`main.bicep` + `deploy-cloud-azure.sh`) and the
owner-reviewed edge steps that follow (DNS, origin group, route, WAF,
diagnostics). Everything here is documentation only until the owner runs
it - no resources are created by the repo itself.

```
clients ──HTTPS──> Azure Front Door Standard (edge: TLS, WAF, cache, purge)
                        │  plain HTTP on 443, Azure backbone only
                        ▼
                   origin VM (Standard_B1s, Ubuntu 24.04, rainbow-cloud)
                   NSG: inbound 443 ONLY from AzureFrontDoor.Backend,
                        SSH only from the admin CIDR, everything else denied
```

Decisions baked into this setup (owner, 2027-01-01, cloud-plan.md §7):

- Azure B1s VM + AFD Standard; the origin NSG stays AFD-only. The C09 rate
  limiter trusts `X-Forwarded-For` only because nothing but the edge can
  reach the origin - if the NSG ever admits 443 from anywhere else, the
  rate-limit bucket keys become spoofable. Do not widen the NSG.
- meadow.news custom domain with an Azure-managed (first-party)
  certificate. DNS validation from GoDaddy is a post-deploy step (section
  5) with one constraint recorded there.
- Custom WAF rules only (the owner's jacksonlights pattern); managed rule
  sets are Premium and are not used.
- Privacy-first diagnostics: off by default, no long raw-IP retention if
  ever enabled (section 9).
- The origin app serves plain HTTP on 443 (C13: `RAINBOW_BIND=0.0.0.0:443`
  + the `ip_unprivileged_port_start=443` sysctl); the AFD route forwards
  `HttpOnly` to `httpPort 443`, so edge-to-origin traffic stays on the
  Azure backbone and the unprivileged service user can bind the port.
  Section 13 lists what C20 must confirm live.

## 1. Prerequisites

- Azure CLI (`az`) signed in to the target subscription: `az login`,
  `az account show`.
- The `cdn` extension, which provides the `az afd` command group
  (`az extension add --name cdn` if missing). Verified 2027-01-01:
  `az afd` comes from `cdn` (1.0.0b3), not from `front-door`; there is no
  `az front-door` group. This resolves the C15 follow-up.
- An SSH keypair for the admin user (public key only goes into the repo).
- A budget contact email (the example file ships a placeholder).
- A params file (section 3).

## 2. What the deployment creates

`main.bicep` (API versions verified 2027-01-01 against `az bicep build`,
azure-cli 2.94.1; re-check at deploy time per the repo's
check-the-outside-world rule):

| Resource | Notes |
| --- | --- |
| Resource group | created by the deploy script, default `meadow-news-cloud` |
| VNet + subnet | 10.0.0.0/16, subnet 10.0.1.0/24 |
| NSG | 443 from `AzureFrontDoor.Backend` only; SSH from `adminSshCidr` only |
| Public IP | Standard, static (AFD Standard needs a public origin) |
| NIC + VM | Ubuntu 24.04 LTS gen2, default `Standard_B1s` (`B1ms`/`B2s` allowed), 30 GB Standard SSD, cloud-init from `deploy/cloud/user-data.yaml` with the SSH placeholders substituted |
| AFD profile + endpoint | `Standard_AzureFrontDoor`, global |
| AFD custom domain | the `domainName` param, Azure first-party managed certificate, TLS 1.2 minimum |
| Budget alert | RG-scoped monthly budget (default $60), notifications at 80% and 100% |

Not in the template (owner-reviewed post-deploy steps, sections 5-9):
origin group, origin, route, WAF policy, DNS records, diagnostics decision.

## 3. Params file

Copy `params.example.json`, fill it in, keep it out of git (it is an
example; the filled-in copy is personal):

| Param | Default | Notes |
| --- | --- | --- |
| `location` | `westeurope` | regional resources; Front Door itself is global |
| `vmSize` | `Standard_B1s` | `Standard_B1ms` / `Standard_B2s` allowed |
| `adminUsername` | `meadowadmin` | substituted into the shared cloud-init template. The deploy API refuses `admin` (disallowed-username list), so the default moved 2027-01-02. |
| `adminSshPublicKey` | (required) | PUBLIC key only, never private |
| `adminSshCidr` | (required) | e.g. a `/32`; example uses RFC 5737 doc space |
| `domainName` | `meadow.news` | see section 5 for the apex constraint |
| `budgetAmountUsd` | `60` | covers VM + AFD base with headroom |
| `budgetContactEmails` | placeholder | replace with a real address |
| `budgetStartDate` | first of current month | Azure rejects past/far-future starts |

## 4. Preview and deploy

```sh
# preview: validates the template, creates nothing
./deploy-cloud-azure.sh -p my-params.json --preview

# real deploy (asks for the OpenRouter key hidden if $OPENROUTER_API_KEY
# is unset)
./deploy-cloud-azure.sh -p my-params.json

# also store the key in Key Vault (temp file 600, removed after)
./deploy-cloud-azure.sh -p my-params.json --key-vault my-vault-name

# provision without touching the secret
./deploy-cloud-azure.sh -p my-params.json --skip-secret
```

The deploy script:

1. checks `az` + login, builds `main.bicep` (`az bicep build`),
2. creates the resource group if missing, deploys the template,
3. waits for SSH (the host key is accepted on first connect -
   `StrictHostKeyChecking=accept-new`; the C15 CI deploy pins the host key
   afterwards, so keep that pin step in the runbook),
4. writes `OPENROUTER_API_KEY=<key>` to `/etc/rainbow/cloud.env` on the
   host as a root-owned 600 file, atomically (tmp + mv, umask 077). The
   key comes from `$OPENROUTER_API_KEY` or a hidden prompt; it is never
   echoed, never in argv, never committed. `sudo -n` is tried first, then
   an interactive `sudo` over SSH.

Without the key the app still runs on extractive gists (C04/C05 fallback);
with `--skip-secret` set it later by hand (section 13).

## 5. DNS + custom domain (GoDaddy)

The deployment already created the custom domain resource; it validates
once DNS is in place. Get the validation token and the endpoint FQDN:

```sh
RG=meadow-news-cloud
PROFILE=meadow-afd
ENDPOINT=<afdEndpointName from the deploy output>   # meadow-endpoint-<hash>

# endpoint FQDN (the CNAME target):
az afd endpoint show -g "$RG" --profile-name "$PROFILE" \
  --name "$ENDPOINT" --query properties.hostName -o tsv

# custom-domain validation token (TXT value):
az afd custom-domain show -g "$RG" --profile-name "$PROFILE" \
  --custom-domain-name meadow-news --output json
#   -> properties.validationProperties.validationToken
```

At GoDaddy (Domains -> manage DNS), add:

| Type | Name | Value | Purpose |
| --- | --- | --- | --- |
| TXT | `_dnsauth.<custom domain>` | the validation token above | domain ownership validation |
| CNAME | `<custom domain>` | the endpoint FQDN above | routes traffic to Front Door |

**Apex constraint (found 2027-01-01, GoDaddy help):** GoDaddy's DNS manager
does not allow a CNAME record at the zone apex (`@`). A TXT record at the
apex is fine, so validation of `meadow.news` works, but the CNAME cannot -
the apex cannot be pointed at Front Door from GoDaddy. Options, in the
order recommended:

1. **Serve at `www.meadow.news`** (no account changes): deploy with
   `domainName: "www.meadow.news"`, add the records for `www` above
   (TXT `_dnsauth.www`, CNAME `www` -> endpoint FQDN), then set a GoDaddy
   domain forward (301) for the bare `meadow.news` to
   `https://www.meadow.news`. The site then lives at the www hostname.
2. **Move the zone to a DNS provider with apex flattening** (e.g. Cloudflare
   free - see `deploy/cloud/cloudflare/SETUP.md`, which also solves the
   apex problem). Then the bare `meadow.news` CNAMEs fine.
3. **Azure DNS** for the zone: the portal's Azure-managed-DNS flow for AFD
   custom domains is not verified for apex zones (C20 item).

The Bicep default stays `meadow.news` (the owner's recorded decision);
pass the chosen hostname in the params file. A custom domain that never
validates costs nothing and serves nothing - it just sits unvalidated.

## 6. Origin group, origin, route

Run after the deployment (and after section 5 if the custom domain must be
live first - the route works with the endpoint's own `azurefd.net` hostname
anyway, since `linkToDefaultDomain` is enabled):

```sh
SUB=$(az account show --query id -o tsv)
RG=meadow-news-cloud
PROFILE=meadow-afd
ENDPOINT=<afdEndpointName>
OG=meadow-origin-group
ORIGIN=meadow-origin
ROUTE=meadow-route
PUBLIC_IP=<publicIpAddress from the deploy output>

# 1. origin group - load balancing only, NO health probe on purpose:
az afd origin-group create -g "$RG" --profile-name "$PROFILE" \
  --origin-group-name "$OG" \
  --sample-size 4 --successful-samples-required 3 \
  --additional-latency-in-milliseconds 50

# 2. the origin: the VM public IP, plain HTTP on 443 (C13 decision)
az afd origin create -g "$RG" --profile-name "$PROFILE" \
  --origin-group-name "$OG" --name "$ORIGIN" \
  --host-name "$PUBLIC_IP" --http-port 443 --https-port 443 \
  --priority 1 --weight 1000

# 3. the route: match everything, accept Http+Https from clients,
#    forward HttpOnly to the origin, redirect http->https,
#    cache per query string (the /feed?page= and /?topic= surfaces),
#    compress at the edge (the origin never compresses - C08)
az afd route create -g "$RG" --profile-name "$PROFILE" \
  --endpoint-name "$ENDPOINT" --name "$ROUTE" \
  --origin-group "/subscriptions/$SUB/resourceGroups/$RG/providers/Microsoft.Cdn/profiles/$PROFILE/originGroups/$OG" \
  --patterns-to-match '/*' \
  --supported-protocols Http Https \
  --forwarding-protocol HttpOnly \
  --https-redirect Enabled \
  --link-to-default-domain Enabled \
  --cache-configuration '{"queryStringCachingBehavior":"UseQueryString","compressionSettings":{"isCompressionEnabled":true,"contentTypesToCompress":["text/html","text/css","application/javascript","application/json","image/svg+xml","application/xml"]}}'

# 4. associate the custom domain with the route (C20 2027-01-02: the route
#    create above left customDomains empty on the live deploy, so the
#    www host cannot serve until it is attached; isActive turns true once
#    the GoDaddy TXT validation + CNAME are in place)
az afd route update -g "$RG" --profile-name "$PROFILE" \
  --endpoint-name "$ENDPOINT" --route-name "$ROUTE" \
  --formatted-custom-domains \
  "[{id:/subscriptions/$SUB/resourceGroups/$RG/providers/Microsoft.Cdn/profiles/$PROFILE/customDomains/www-meadow-news}]"
```

**Edge propagation (C20 live, 2027-01-02):** after a fresh profile, endpoint
and route are created, the endpoint's `*.azurefd.net` hostname can keep
answering MS's "Page not found: we weren't able to find your Azure Front
Door Service configuration" page (404, `x-cache: CONFIG_NOCACHE`) with
`deploymentStatus: NotStarted` for 10-30+ minutes while the configuration
rolls out to the POPs. That is expected, not a config error: confirm the
route/`patternsToMatch`/`originGroup`/`linkToDefaultDomain` are right, then
wait and retry.

**Health probe: deliberately omitted, and why.** AFD health probes use the
same TCP ports as client traffic (80 for `Http`, 443 for `Https`) and
cannot be overridden (MS Learn health-probes doc, checked 2027-01-01). The
origin here serves plain HTTP on 443 only, so any probe would fail
(connection refused on 80, TLS handshake failure on 443). With a single
origin a probe changes nothing - Front Door always routes to it - and MS
best practice is to disable probes for single-origin groups. `/healthz`
stays the health surface for the C15 deploy smoke and C20. If a second
origin is ever added, either give it a TLS listener or stand up a probe
listener on 80/443 first; the probe command to add later is:

```sh
# NOT applied by default - see the note above
az afd origin-group update -g "$RG" --profile-name "$PROFILE" \
  --origin-group-name "$OG" \
  --probe-path /healthz --probe-protocol Http --probe-request-type HEAD \
  --probe-interval-in-seconds 60
```

## 7. Cache contract (C08 sealed design) and purge

AFD Standard/Premium caching honors the origin's `Cache-Control` (order:
`s-maxage`, `max-age`, `Expires`; `private`/`no-cache`/`no-store` are
honored even against rules-engine overrides - MS Learn caching doc, checked
2027-01-01). The C08 origin already speaks exactly this language, so the
route's `cacheConfiguration` (above) plus the origin headers give the
sealed design at the edge for free:

| Origin surface | Origin headers (C08) | Edge behavior |
| --- | --- | --- |
| `/`, `/feed` (+`?page=`/`?topic=`), `/story/*` (sealed), `/topics`, `/about`, `/privacy` | `public, max-age=300, stale-while-revalidate=600` + strong ETag, byte-identical per window | cached ~300s per path+query string (`UseQueryString`) |
| `/search`, `/healthz`, admin surface | `no-cache`, no ETag | never cached at the edge |
| `?refresh=`/`?anchor=` variants | `no-cache` | never cached |
| hashed assets | immutable headers | cached; edge compression applies |

Known interactions to confirm at C20 (section 13): AFD does not support
`ETag` as a cache validator (only `Last-Modified`), so edge revalidation
is a full origin fetch rather than a 304 - cheap here (origin render p95
~1.2 ms, C08 benchmark) and byte-identity is unaffected. `stale-while-
revalidate` is not documented for AFD; the client still receives the
header, and worst case is an edge miss after 300s.

Purge (the C15 deploy pipeline calls this after a deploy; propagation up
to ~10 min):

```sh
az afd endpoint purge --profile-name "$PROFILE" --endpoint-name "$ENDPOINT" \
  --content-paths /
```

RBAC note (C15 follow-up, still open for C20): Contributor is overkill for
purge. The tightest service-principal action string for the Standard/Premium
purge operation is not verified offline; candidates are
`Microsoft.Cdn/profiles/afdEndpoints/purge/action` (Standard/Premium) -
verify against the provider's operation list at C20 setup before creating
a custom role.

## 8. WAF: custom rules only (owner's jacksonlights pattern)

Standard tier has no managed rule sets (Premium $330/mo - not chosen).
Custom rules are supported on Standard, including rate-limit rules counted
per IP (MS Learn rate-limit doc, checked 2027-01-01).

```sh
WAF=meadow-waf
SEC=meadow-sec
SUB=$(az account show --query id -o tsv)
RG=meadow-news-cloud
PROFILE=meadow-afd
ENDPOINT=<afdEndpointName>

# 1. the policy (Prevention mode; switch to Detection with
#    `az network front-door waf-policy update -g $RG --name $WAF --mode Detection`
#    if a rule ever false-positives)
#    C20 2027-01-02: on a fresh subscription the create fails with
#    "Policy ArmResourceId has incorrect formatting" while the
#    Microsoft.Network/AllowFrontdoor feature is NotRegistered/Pending.
#    Register it first, wait for Registered, then create:
#      az feature register --namespace Microsoft.Network --name AllowFrontdoor
#      az provider register -n Microsoft.Network
#      az feature show --namespace Microsoft.Network --name AllowFrontdoor \
#        --query properties.state -o tsv      # wait for "Registered"
az network front-door waf-policy create -g "$RG" --name "$WAF" \
  --sku Standard_AzureFrontDoor --disabled false --mode Prevention

# 2. rate-limit /search: 60 requests/min per source IP, block.
#    (The app's own per-client /search limiter is 30/min - C09; this edge
#    rule is the flood backstop above it. Tune via
#    `az network front-door waf-policy rule update`.)
az network front-door waf-policy rule create -g "$RG" --policy-name "$WAF" \
  --name RateLimitSearch --priority 100 --rule-type RateLimitRule \
  --action Block --rate-limit-duration 1 --rate-limit-threshold 60
az network front-door waf-policy rule match-condition add \
  -g "$RG" --policy-name "$WAF" --name RateLimitSearch \
  --match-variable RequestUri --operator Contains --values "/search"

# 3. block common scanner paths
az network front-door waf-policy rule create -g "$RG" --policy-name "$WAF" \
  --name BlockScannerPaths --priority 110 --rule-type MatchRule \
  --action Block
az network front-door waf-policy rule match-condition add \
  -g "$RG" --policy-name "$WAF" --name BlockScannerPaths \
  --match-variable RequestUri --operator Contains \
  --values "/.env" "/.git/" "/wp-login.php" "/wp-admin/" "/xmlrpc.php" "/phpmyadmin/"

# 4. attach to the endpoint via a profile security policy
WAF_ID="/subscriptions/$SUB/resourceGroups/$RG/providers/Microsoft.Network/frontDoorWebApplicationFirewallPolicies/$WAF"
EP_ID="/subscriptions/$SUB/resourceGroups/$RG/providers/Microsoft.Cdn/profiles/$PROFILE/afdEndpoints/$ENDPOINT"
az afd security-policy create -g "$RG" --profile-name "$PROFILE" \
  --security-policy-name "$SEC" \
  --web-application-firewall "{isProfileLevel:false,wafPolicy:{id:'$WAF_ID'},associations:[{domains:[{id:'$EP_ID'}],patternsToMatch:['/*']}]}"
```

The admin surface needs no WAF rule: `/admin` and `/stats` are 404 on the
public port and the admin listener is loopback-only (C10), reachable only
through an SSH tunnel.

## 9. Diagnostics (privacy-first, owner decision)

Default: **diagnostics off.** AFD access/WAF logs carry raw client IPs;
the owner's rule is no long raw-IP retention, and the app's own logging
(C11) is already privacy-safe by construction (closed field allowlist, no
IPs, no queries) and never leaves the box. There is no privacy-safe way
to keep AFD raw-IP logs long, so the default is off.

If a debugging window ever needs edge logs:

- enable only `FrontDoorHealthProbeLog` (and the WAF log briefly), not the
  access log;
- send them to a Log Analytics workspace with a 7-day retention, or use
  resource diagnostics with the shortest retention the portal offers;
- delete the diagnostic setting when done.

Exact CLI shape for the diagnostic setting (category names, retention
fields) is a C20 verification item - do not script it blind.

## 10. HTTPS redirect + HSTS

- Route `httpsRedirect Enabled`: plain-HTTP clients get a 301 to HTTPS at
  the edge.
- Custom domain TLS: Azure-managed first-party certificate, TLS 1.2
  minimum (in `main.bicep`).
- HSTS: the origin already sends `Strict-Transport-Security` on every
  cloud response (C09), and the edge passes it through; max-age one year,
  includeSubDomains.

## 11. Cost

| Item | Cost |
| --- | --- |
| AFD Standard base | $35/mo |
| AFD egress | $0.083/GB |
| AFD requests | $0.009 per 10k |
| VM (B1s + 30 GB Standard SSD + static IP, westeurope) | ~$16/mo |
| **Total baseline** | **~$51/mo + usage** |

The budget alert (default $60/mo, 80%/100% notifications) is the safety
net; the app's own monthly model-spend cap ($25, C05) is separate and
inner. For comparison, the Cloudflare fallback edge is $0/mo
(`deploy/cloud/cloudflare/SETUP.md`).

## 12. Teardown

```sh
./destroy-cloud-azure.sh --list         # show what would be deleted
./destroy-cloud-azure.sh                # typed confirmation, then delete
```

`destroy-cloud-azure.sh` deletes the whole resource group (VM, NSG, VNet,
IP, Front Door profile/endpoint/custom domain, budget alert). DNS records
at the registrar are NOT touched by Azure - remove the TXT/CNAME records
( and any domain forward) by hand. Removing the custom domain resource
releases nothing billable (it has no base fee of its own).

## 13. Open items for C20 (live verification)

1. Origin path end-to-end: AFD `HttpOnly` -> origin plain HTTP on 443
   works with `httpPort 443` (REST schema allows 1-65535; verified
   offline 2027-01-01, live confirmation pending).
2. Health-probe port behavior confirmed as documented in section 6
   (probes fixed to 80/443); revisit if a second origin appears.
3. ETag/`stale-while-revalidate` interaction with AFD caching (section 7).
4. Tightest purge SP role action string (section 7).
5. `az afd custom-domain` validation-token query shape on the installed
   extension version (section 5).
6. Azure DNS apex option for the custom domain (section 5, option 3).
7. API versions re-checked against current `az bicep build` output at
   deploy time (the template was verified 2027-01-01).
8. Setting the OpenRouter key by hand if `--skip-secret` was used:
   `ssh admin@<ip>` then
   `printf 'OPENROUTER_API_KEY=<key>' | sudo tee /etc/rainbow/cloud.env >/dev/null && sudo chmod 600 /etc/rainbow/cloud.env`
   (never put the key in shell history; prefix the line with a space or
   use `read -rs`).