# Cloudflare fallback edge (C16)

The documented fallback edge for the Meadow News origin: free plan, $0/mo.
This is the plan-B document - the primary path is Azure Front Door
(`deploy/cloud/azure/`). Switching edges is a DNS/firewall change only;
the app never changes (it serves plain HTTP on 443 either way - C13).

What the app needs from any edge (C08 sealed design, unchanged):

- TLS termination at the edge (the origin has no certificate today),
- plain HTTP forwarding to the origin on 443,
- caching that honors the origin's `Cache-Control` (`public, max-age=300,
  stale-while-revalidate=600` on sealed pages; `no-cache` on `/search`,
  `/healthz`),
- no cookies injected into cached pages (the app sets none; don't add
  features that do - e.g. Rocket Loader script injection changes page
  bytes and breaks the C08 window contract; leave it off).

## 1. What fits this origin today

The origin serves plain HTTP on 443 and nothing on 80. That shapes the
options (checked against Cloudflare docs 2027-01-01):

| Edge shape | Fits today? | Why |
| --- | --- | --- |
| **Cloudflare Tunnel** (recommended) | yes | `cloudflared` connects outbound; TLS terminates at Cloudflare; the tunnel serves `http://localhost:443` (plain HTTP) to the edge; no inbound ports at all |
| Proxied DNS, Flexible SSL | no | proxies to origin port 80; nothing listens there |
| Proxied DNS, Full / Full (strict) SSL | not yet | proxies HTTPS to origin 443; the origin speaks plain HTTP there. Becomes an option once the origin serves TLS on 443 (future work, recorded) |
| Authenticated Origin Pulls | not yet | requires the origin to present a certificate (Full SSL + origin cert); same prerequisite as the row above |

So: Tunnel now; proxied DNS + AOP when/if the origin grows a TLS listener.

## 2. Account + DNS shape

1. Add the site to Cloudflare (free plan).
2. Point the registrar's nameservers at the two Cloudflare NS hosts
   (that nameserver change IS the edge switch - section 7).
3. DNS records: with the Tunnel (section 3), `cloudflared tunnel route dns`
   creates the record for you (a CNAME to `<tunnel-id>.cfargotunnel.com`;
   Cloudflare flattens it at the apex, so `meadow.news` itself works - the
   one thing GoDaddy + Azure cannot do; see
   `deploy/cloud/azure/SETUP.md` section 5). Universal SSL issues the edge
   certificate automatically.

## 3. Tunnel setup (the working shape)

`cloudflared` is not preinstalled on the build host; install it from
Cloudflare's releases (single static binary) or via the OS package.

```sh
# one-time, on the origin host (or any host that can reach the origin):
cloudflared tunnel login                      # browser auth, writes ~/.cloudflare/cert.pem
cloudflared tunnel create rainbow-origin      # prints the tunnel id + credentials file path
```

`/etc/cloudflared/config.yml`:

```yaml
tunnel: <TUNNEL_ID>
credentials-file: /etc/cloudflared/<TUNNEL_ID>.json

ingress:
  - hostname: meadow.news        # or www.meadow.news - whatever the DNS serves
    service: http://localhost:443
  - service: http_status:404     # catch-all: never fall through to anything else
```

```sh
sudo install -d -m 755 /etc/cloudflared
sudo install -m 600 <credentials-file> /etc/cloudflared/<TUNNEL_ID>.json
cloudflared tunnel route dns rainbow-origin meadow.news   # creates the DNS record
sudo cloudflared service install                          # runs as a systemd service
```

After this, close the inbound 443 hole: on Hetzner, remove the 443 rule
from the hcloud firewall and set `ufw delete allow 443/tcp` (the host ufw
rule from cloud-init); the tunnel needs no inbound ports. On Azure, the
NSG stays as-is (AFD-only) until the switch back (section 7).

## 4. SSL/TLS settings

- Edge certificates: Universal SSL, automatic with the zone.
- With the Tunnel, the SSL/TLS mode setting is moot (the origin leg lives
  inside the tunnel); leave "Full" as the zone default so a future switch
  to proxied DNS doesn't silently downgrade.
- Always Use HTTPS: on (301 http -> https at the edge, matching the AFD
  route's `httpsRedirect`).
- HSTS: enable in the zone (Scotch) box - max-age one year, matching the
  origin's own HSTS header (C09) and the AFD setup.

## 5. WAF + rate limiting (free plan limits, checked 2027-01-01)

Free plan gives: the Cloudflare Free Managed Ruleset, 5 custom rules (no
regex, no Log action), 1 rate-limiting rule (path-only matching, counted
per IP, 10-second windows), Bot Fight Mode, Browser Integrity Check.

1. **Managed rules**: deploy the Cloudflare Free Managed Ruleset
   (Security -> WAF). The broader Cloudflare Managed Ruleset and OWASP
   Core Ruleset are paid plans.
2. **Custom rule - block scanner paths** (1 of the 5 slots): field
   `URI Path` contains any of `/.env`, `/.git/`, `/wp-login.php`,
   `/wp-admin/`, `/xmlrpc.php`, `/phpmyadmin/` -> Block. Group them with
   `or` in one rule (the 5-rule budget goes fast).
3. **Rate-limiting rule** (the 1 slot): URL path contains `/search`,
   rate 10 requests per 10 seconds per IP, action Block, mitigation
   timeout 10 seconds (= 60/min per source IP, matching the Azure
   `RateLimitSearch` threshold; the app's own per-client /search limiter
   stays 30/min underneath, C09). Free plan matches on path only - which
   is exactly what this rule needs.
4. Bot Fight Mode: on (free). Note it is "simple bots" protection only.

The admin surface needs no rules: loopback-only listener (C10), 404 on the
public port.

## 6. Cache, purge, analytics (privacy-first)

**Cache**: Cloudflare honors the origin's `Cache-Control` (order:
`s-maxage`, then `max-age`, then `Expires`), so the C08 contract maps 1:1
to the edge - sealed pages cache ~300s, `/search` and `/healthz`
(`no-cache`) never cache. ETag revalidation IS supported by Cloudflare
(unlike AFD), so the origin's strong ETags keep working end to end. Check
`cf-cache-status` (HIT/MISS/BYPASS) on a few surfaces at C20.

**Purge** - token scope matters. Create a dedicated API token:
My Profile -> API Tokens -> Create Token -> Custom token:

- Permissions: `Zone` / `Cache Purge` / `Purge` (nothing else).
- Zone Resources: include the Meadow News zone only.

Then purge from the deploy pipeline or by hand (token in an env var, never
committed, never printed):

```sh
curl -s -X POST "https://api.cloudflare.com/client/v4/zones/$CF_ZONE_ID/purge_cache" \
  -H "Authorization: Bearer $CF_API_TOKEN" \
  -H "Content-Type: application/json" \
  --data '{"purge_everything":true}'
```

A narrower variant (`{"files":[...urls...]}`) exists for single-URL
purges; `purge_everything` matches the AFD deploy purge (`--content-paths /`).
Rotate the token if it ever leaks; it can only purge cache.

**Analytics (privacy-first, owner decision)**:

- The app's own logging (C11) stays the source of truth: JSON lines,
  closed field allowlist, no IPs, no queries, nothing leaves the box.
- At the edge: zone analytics + sampled Security Events (free plan samples
  only) are aggregate; do not enable products that retain raw visitor IPs
  long-term (e.g. raw log pushes to a long-retention store). Cloudflare
  Web Analytics (free) is aggregate by design (no cookies, no fingerprint-
  ing) if per-page numbers are wanted.
- Honest note: any CDN edge - Cloudflare or Azure - sees all traffic per
  its provider policy; that is inherent to putting an edge in front. The
  app's privacy posture (no cookies, no reader data stored, C06/C11) is
  unchanged by the choice.

## 7. Switching edges (DNS/firewall only, no app change)

**Azure -> Cloudflare**: change nameservers at the registrar to Cloudflare
-> create the tunnel + route DNS (section 3) -> close inbound 443 on the
host firewall -> remove the AFD DNS records. The VM, NSG and app are
untouched; the AFD resources can stay (unvalidated custom domain costs
nothing) or be deleted later.

**Cloudflare -> Azure**: change nameservers back -> re-add the AFD TXT +
CNAME records (`deploy/cloud/azure/SETUP.md` section 5) -> reopen the
origin path per the Azure NSG/origin config. Again: no app change.

## 8. Health check

```sh
curl -s https://meadow.news/healthz    # {"ok":true,"version":"..."} (C10)
```

The free plan has no automated origin monitoring (that is a load-balancing
feature); after any edge change, run the check above plus the C15 deploy
smoke (`scripts/cloud_deploy_dryrun.sh` proves the mechanics offline; the
CI smoke proves the live shape).

## 9. Cost comparison

| Edge | Base | Usage |
| --- | --- | --- |
| Azure Front Door Standard | $35/mo | $0.083/GB egress + $0.009 per 10k requests |
| Cloudflare free | $0 | unmetered DDoS/CDN/DNS included |

Cloudflare free limits to keep in mind: 5 custom WAF rules, 1 rate-limit
rule (path-only), no regex in rules, sampled security events, Free Managed
Ruleset only (no Cloudflare Managed/OWASP rulesets), simple-bot protection.
For a site of this shape (few surfaces, one search path) the free tier
covers the owner's jacksonlights pattern; the Azure path buys the broader
WAF story and the budget alert, at ~$35/mo more.