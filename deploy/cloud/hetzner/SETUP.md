# Hetzner Cloud setup (C16)

The documented fallback host for the Meadow News origin. Same app, same
cloud-init hardening as the Azure path - the difference is the edge:
Hetzner has no Front Door equivalent, so the edge is Cloudflare
(`deploy/cloud/cloudflare/SETUP.md`, free) or direct exposure. Nothing
here is automated on purpose: the card's scope is cloud-init + this guide,
not a provisioner.

Cost reference: a Hetzner CX-class server is a few euros per month
(check current pricing at purchase time - they change); Cloudflare free
is $0. Compare with the Azure table in `deploy/cloud/azure/SETUP.md`
section 11.

## 1. Prerequisites

- A Hetzner Cloud account + API token (Console -> Security -> API tokens),
  or console access alone.
- `hcloud` CLI (`hcloud version`) for the command path below; everything
  has a console equivalent. (Not installed on the build host - install
  from the Hetzner CLI releases page if the command path is wanted.)
- An SSH keypair (public key only goes into the repo).

## 2. Fill the cloud-init template

`user-data.yaml` in this directory carries the same two placeholders as
the Azure template. Fill them (keep the filled copy out of git):

```sh
cp user-data.yaml user-data.local.yaml
sed -i "s|__ADMIN_SSH_PUBLIC_KEY__|$(cat ~/.ssh/id_ed25519.pub)|" user-data.local.yaml
sed -i "s|__ADMIN_SSH_CIDR__|203.0.113.0/32|" user-data.local.yaml   # your admin IP/CIDR
sed -i "s|- name: admin # PLACEHOLDER: pick the admin username before deploy|- name: admin|" user-data.local.yaml
```

The file must stay under Hetzner's 32 KiB user_data cap (it is ~5 KB).

## 3. Upload the app package (optional, for first-boot install)

Build the package per C13 (`scripts/cloud_package.sh` ->
`rainbow-cloud-<version>-linux-x86_64.tar.gz`), then upload it before or
after first boot:

```sh
scp rainbow-cloud-*.tar.gz admin@<server-ip>:/var/tmp/rainbow-cloud.tar.gz
```

If it is already at `/var/tmp/rainbow-cloud.tar.gz` at first boot, the
cloud-init runcmd block installs it; otherwise install later by hand:

```sh
scp rainbow-cloud-*.tar.gz admin@<server-ip>:/tmp/
ssh admin@<server-ip>
# then: extract and run scripts/cloud-install.sh on the tarball (C13)
```

## 4. Firewall (hcloud)

The host's own ufw (from cloud-init) is default-deny inbound with SSH from
the admin CIDR and 443 open. The hcloud firewall adds an outer layer and,
when a Cloudflare proxy is used, the "443 only from the edge" narrowing:

Console path (exact clicks, no CLI-flag guessing):

1. Security -> Firewalls -> Create firewall.
2. Rules -> inbound: TCP 22 from the admin CIDR (e.g. `203.0.113.0/32` -
   your IP, not the doc range).
3. Rules -> inbound: TCP 443 - either from anywhere (direct exposure, no
   edge) or from Cloudflare's published ranges only
   (https://www.cloudflare.com/ips/, IPv4 + IPv6 lists) when the Cloudflare
   proxy fronts the host.
4. Attach the firewall to the server at creation (or later: Servers ->
   the server -> Firewalls).

CLI path (verify flags against `hcloud firewall create --help` - the rule
flag syntax has moved between releases; the console path above is the
safe documented one):

```sh
hcloud firewall create --name rainbow-fw
hcloud firewall apply-to-resource --type server --resource <server-id> <firewall-id>
```

If a Cloudflare Tunnel is used instead (section 7 and
`deploy/cloud/cloudflare/SETUP.md`), close 443 in both the hcloud firewall
and the host ufw - the tunnel connects outbound only.

## 5. Create the server

CLI (flags verified against the hcloud CLI reference 2027-01-01):

```sh
hcloud server create \
  --name rainbow-origin \
  --type cx23 \
  --image ubuntu-24.04 \
  --location nbg1 \
  --ssh-key <your-key-name> \
  --firewall rainbow-fw \
  --user-data-from-file user-data.local.yaml
```

- `--type`: any CX/CPX class fits (the app's measured idle RSS is 6.3 MB,
  C13); pick the cheapest available and check pricing at purchase.
- `--location`: `nbg1` (Nuremberg), `fsn1`, `hil1` (Hillsboro), `hel1`
  (Helsinki) - pick by reader proximity; the edge (Cloudflare) hides the
  difference anyway.
- Console equivalent: Servers -> Add Server -> pick image/location/type,
  add the SSH key, paste `user-data.local.yaml` into the Cloud config /
  user data field, attach the firewall.

The server boots and cloud-init runs within a minute or two.

## 6. First-boot checks

```sh
ssh admin@<server-ip>            # key-only, per the template
cloud-init status --wait         # done, no errors
sudo ufw status verbose          # deny incoming; 22 from admin CIDR; 443 open
systemctl status rainbow-cloud   # active (once the package installed)
curl -s http://127.0.0.1:443/healthz   # {"ok":true,...} (C10)
```

If cloud-init skipped the install (no tarball at first boot), do section 3
by hand and re-check.

## 7. DNS + edge

The origin serves plain HTTP on 443 (C13 decision), which shapes what works
in front of it:

- **Direct exposure, no edge: not usable today.** Browsers speak TLS on
  443 and plain HTTP on 80; the app serves plain HTTP on 443 only, so
  neither reaches it. Direct exposure would need TLS on the origin (not
  done today - recorded as a C20/future option).
- **Cloudflare Tunnel (recommended on Hetzner):** `cloudflared` connects
  outbound and serves the origin's plain HTTP on 443 to the tunnel; TLS is
  terminated at the Cloudflare edge; no inbound ports needed at all.
  Works with the apex domain (CNAME flattening), so `meadow.news` itself
  can be the served hostname - something the GoDaddy + Azure combination
  cannot do (see `deploy/cloud/azure/SETUP.md` section 5).
- **Cloudflare proxied DNS (orange cloud) without a tunnel:** does not fit
  the origin today - Flexible proxies to origin port 80 (nothing listens),
  Full/Full(strict) proxy HTTPS to 443 (the origin speaks plain HTTP
  there). It becomes an option once the origin speaks TLS on 443; then
  Authenticated Origin Pulls also becomes available.

Follow `deploy/cloud/cloudflare/SETUP.md` for the full edge setup.

## 8. Tear down

```sh
hcloud server delete rainbow-origin
hcloud firewall delete rainbow-fw
```

DNS records at the registrar are not touched - remove them by hand.