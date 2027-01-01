# Cloud runbook (C13; CD pipeline added in C15; completed in C17)

Operational commands for the anonymous cloud feed (Meadow News origin).
This page exists from C13 with the structure and the packaging/upgrade
commands filled in; C15 added the CD deploy/rollback section (§10); C17
completes it (live checks, edge/purge procedures, budget and incident
sections). The topology decisions come from
[`cloud-plan.md`](cloud-plan.md) §7 (owner: Azure B1s VM + Azure Front
Door Standard, 2027-01-01) and [`cloud-work.md`](cloud-work.md) cards
C13/C15.

## 1. The artifact

One tarball per release, built from this repo and verified from a clean
extraction:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
bash scripts/cloud_package.sh          # -> rainbow-cloud-<version>-linux-<arch>.tar.gz
bash scripts/cloud_smoke_container.sh # clean-environment smoke (container or temp home)
```

Package layout (extracted):

```
rainbow-cloud/
  bin/rainbow-cloud            the cloud binary (release, stripped, cloud feature)
  config/config.cloud.toml     secret-free config template (C07)
  systemd/rainbow-cloud.service        hardened unit (User=rainbow, sandboxed)
  systemd/rainbow-cloud-backup.service daily DB backup + drill
  systemd/rainbow-cloud-backup.timer   03:45 daily, Persistent
  scripts/cloud-install.sh     installer/upgrader (atomic releases, rollback)
  scripts/cloud_deploy.sh      host-side deploy driver (C15; the CD entry point)
  scripts/cloud-backup.sh      backup script run by the timer
  cloud-init/user-data.yaml    Ubuntu 24.04 provisioning template (C13)
  ssh/rainbow-deploy           forced-command wrapper (C15; refreshes
                               /usr/local/bin/rainbow-deploy on the host)
  SHA256SUMS                   checksums of everything above
```

Nothing secret is in the tarball: the OpenRouter key lives in
`/etc/rainbow/cloud.env` (mode 600) on the host, supplied at deploy time.

## 2. Host layout

```
/opt/rainbow/releases/<version>/   immutable release payload
/opt/rainbow/current               symlink -> releases/<version> (atomic flip)
/var/lib/rainbow/                  RAINBOW_HOME: DB, config.toml, backups/
/etc/rainbow/cloud.env             secrets (600, app-user owned; never in git)
/etc/systemd/system/rainbow-cloud*.service|.timer
```

The app never runs as root: dedicated `rainbow` system user, empty
capability bounding set, `ProtectSystem=strict` with the data dir as the
only writable path. Binding 443 without root comes from
`net.ipv4.ip_unprivileged_port_start=443` (set by cloud-init; ports below
443 stay root-only).

## 3. First install (fresh VM)

1. Fill the two placeholders in `deploy/cloud/user-data.yaml`
   (`__ADMIN_SSH_PUBLIC_KEY__`, `__ADMIN_SSH_CIDR__`) - never commit a
   filled copy; the deploy step (C16) substitutes at provision time.
2. Provision the Ubuntu 24.04 VM with that user-data (Azure path: C16's
   Bicep/`deploy-cloud-azure.sh`; NSG: inbound 443 only from the
   `AzureFrontDoor.Backend` service tag, SSH only from the admin IP).
3. Place the tarball at `/var/tmp/rainbow-cloud.tar.gz` before first boot
   (or push it afterwards and run the install block by hand).
4. cloud-init then: creates the users and dirs, applies journald caps
   (`SystemMaxUse=100M`, `MaxRetentionSec=14day`), unattended-upgrades,
   SSH hardening (key-only, no root), the default-deny firewall, and runs
   `scripts/cloud-install.sh` from the package.
5. Write the key: `OPENROUTER_API_KEY=...` into `/etc/rainbow/cloud.env`
   (600, app-user owned), then `systemctl restart rainbow-cloud`. Until
   then the service runs with extractive gists (no model calls).

## 4. Upgrade and rollback

```sh
# Upgrade (as root on the host; the service stays the rainbow user):
sudo bash /opt/rainbow/current/scripts/cloud-install.sh rainbow-cloud-<new-version>-linux-x86_64.tar.gz
# Optional integrity pin:
sudo EXPECTED_SHA256=<sha256> bash .../cloud-install.sh <tarball>

# Roll back one release (flips current, restarts, waits for /healthz):
sudo bash /opt/rainbow/current/scripts/cloud-install.sh --rollback
# ... two versions back, and restore a DB snapshot only if a migration
# requires it (backups live in /var/lib/rainbow/backups):
sudo bash /opt/rainbow/current/scripts/cloud-install.sh --rollback 2
sudo bash /opt/rainbow/current/scripts/cloud-install.sh --rollback --restore-db /var/lib/rainbow/backups/<file>.sqlite3
```

The upgrade sequence: verify checksums -> stage `releases/<version>` ->
DB backup with the old binary -> atomic symlink flip -> unit refresh +
restart -> `/healthz` wait -> automatic rollback on failure. The five
newest releases are kept; `current` is never pruned.

This is the host-side primitive. The CD pipeline (§10) drives it over a
restricted SSH forced command with a checksum pin, health gating and a
post-deploy smoke; the same driver also runs standalone as root via
`/opt/rainbow/current/scripts/cloud_deploy.sh --rollback [N]`.

## 5. Backups

Daily at 03:45 (timer): `rainbow-cloud backup` snapshot into
`/var/lib/rainbow/backups/`, proven with a `drill` restore round-trip,
14 newest kept. Manual:

```sh
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud backup /var/lib/rainbow/backups/manual.sqlite3
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud drill /var/lib/rainbow/backups/manual.sqlite3
```

The DB is public data (no reader data by design); an offsite copy is a
deploy-pipeline concern (C15). Restore drill evidence lives in the
worker notes.

## 6. Admin access and logs

The admin plane is loopback-only (never through the edge):

```sh
ssh -L 8183:127.0.0.1:8183 <admin@origin>
curl -s http://127.0.0.1:8183/admin/stats | python3 -m json.tool
# over SSH without the tunnel:
ssh <admin@origin> '/opt/rainbow/current/rainbow-cloud admin stats'
```

Logs are JSON lines in the journal, capped (100M / 14 days) and
redacted by design (C11):

```sh
journalctl -u rainbow-cloud --since today
ssh <admin@origin> '/opt/rainbow/current/rainbow-cloud admin logs 50'
```

## 7. Ports and firewall (two layers)

- NSG (Azure, C16): inbound 443 only from `AzureFrontDoor.Backend`; SSH
  only from the admin IP. This is where the service-tag narrowing lives.
- Host (ufw, cloud-init): default-deny inbound; SSH from the admin CIDR;
  443 open (the NSG narrows the source). The admin port 8183 is bound
  loopback-only by the app itself and needs no rule. No other port is
  exposed; the app listens on 443 (`RAINBOW_BIND` in the unit).

## 8. Verification after any change

```sh
systemd-analyze verify /etc/systemd/system/rainbow-cloud.service
systemctl status rainbow-cloud rainbow-cloud-backup.timer
curl -fsS http://127.0.0.1/healthz        # on the host: {"ok":true,...}
bash scripts/cloud_smoke_container.sh    # from the repo, against the tarball
```

## 9. To be completed in C17

Live checks (TLS/HSTS through the edge, cache HIT/MISS), the Front Door
setup walkthrough (C16), budget/spend review steps, incident and restore
drills, and the offsite backup copy (the C13 backup script names the
deploy pipeline as its home; the C15 card did not include it, so it stays
open here). The edge purge itself is documented and automated in §10.

## 10. CD deploy pipeline (C15)

Deploying is one tag push, gated by owner approval, with health gating
and automatic rollback built in. Workflow:
`.github/workflows/deploy-cloud.yml`; host-side driver:
`/opt/rainbow/current/scripts/cloud_deploy.sh`; forced command:
`/usr/local/bin/rainbow-deploy` (templates and setup in
`deploy/cloud/ssh/`).

### 10.1 Triggers and approval

- **Tag deploy:** push a `cloud-v<version>` tag that points at a commit
  on main (the owner creates it after CI is green). The tag must name the
  crate version exactly (`cloud-v0.2.0` ships crate 0.2.0); a version
  deploys once - the pipeline fails fast if the GitHub Release already
  exists, and the host installer refuses re-installs too.
- **Manual deploy:** workflow_dispatch with action=deploy, on main.
- **Rollback:** workflow_dispatch with action=rollback (and how many
  versions back). No build; it flips `current` and health-checks.
- Both jobs run under the **`production` environment**: required
  reviewers are configured by the owner in the repository settings
  (environment protection). The workflow never claims or bypasses that
  approval, and a rollback through CI goes through the same gate - the
  ungated emergency path is the host-side command in §10.6.
- Concurrency: one deploy at a time; a running deploy is never cancelled.
- No PR or fork path exists: the workflow has no pull_request trigger,
  and a guard step refuses fork repositories and off-main refs.

### 10.2 One-time host setup (deploy user + forced command)

Full steps with commands: `deploy/cloud/ssh/README.md`. In short:

1. Create the `rainbow-deploy` system user (real shell, home
   `/var/lib/rainbow-deploy`, `incoming/` dir 700).
2. Install the wrapper: `install -m 755 .../rainbow-deploy
   /usr/local/bin/rainbow-deploy` (from the repo, or from any release's
   `ssh/` copy once one is installed).
3. Install `/etc/sudoers.d/rainbow-deploy` from the template (escalates
   to exactly `/opt/rainbow/current/scripts/cloud_deploy.sh`), mode 440,
   verified with `sudo visudo -cf`.
4. Fill `authorized_keys.template` with the deploy key's PUBLIC half and
   install it as the deploy user's `~/.ssh/authorized_keys` (600). The
   entry forces the wrapper with `restrict` (no pty, no forwarding).
5. Pin the host key for CI: read the fingerprints from the VM console
   (`sudo ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`), build the
   `known_hosts` line, and store it as the `CLOUD_SSH_KNOWN_HOSTS`
   environment secret. CI uses `StrictHostKeyChecking=yes` - no
   accept-new, ever.

The first install itself still goes through cloud-init or the §3 manual
flow (the forced command needs a release already installed to have a
driver to call).

### 10.3 Secrets and variables (names only; values never in the repo)

GitHub **environment** secrets for `production` (owner enters them in
the environment settings; the workflow fails with the NAME only if one
is missing):

| Secret | Purpose |
|---|---|
| `CLOUD_SSH_KEY` | private half of the deploy key (ed25519, generated for this purpose; rotate per §10.7 note) |
| `CLOUD_SSH_KNOWN_HOSTS` | the pinned `known_hosts` line for the origin |
| `CLOUD_HOST` | the origin hostname (kept out of the public repo) |
| `AZURE_CREDENTIALS` | optional service-principal JSON for the cache purge; without it the purge step skips loudly (§10.4) |

Repository **vars** (non-secret): `CLOUD_SSH_USER` (default
`rainbow-deploy`), `CLOUD_SITE_URL` (default `https://meadow.news`),
`CLOUD_RESOURCE_GROUP`, `CLOUD_AFD_PROFILE`, `CLOUD_AFD_ENDPOINT`
(the purge targets).

Not used by CI and must NOT be added: `OPENROUTER_API_KEY` - the owner
sets it on the host in `/etc/rainbow/cloud.env` (600); the model key
never rides CI. `CLOUDFLARE_API_TOKEN` exists only if the Cloudflare
fallback edge is ever used (§10.4).

**Azure credential scoping (if `AZURE_CREDENTIALS` is used):** a service
principal scoped to the Front Door resource group, with the least role
that allows the purge action (a custom role with
`Microsoft.Cdn/profiles/afdEndpoints/read` + the purge action is
tighter than Contributor; verify the exact action string against the
current docs at C16/C20 setup, as with every Azure surface). The SP
secret is created with `az ad sp create-for-rbac` and rotated like any
other secret.

**Optional Azure OIDC path (documented, not required):** GitHub can
federate to Azure with no stored secret at all - create a federated
identity credential on an Entra app/user-assigned identity scoped to the
resource group (subject `repo:<owner>/<repo>:environment:production`,
issuer `https://token.actions.githubusercontent.com`), grant it the same
least-privilege role, then replace the `az login --service-principal`
step with `azure/login` using `client-id` only (no password). The SSH
forced-command deploy is provider-neutral and stays the primary path;
OIDC only removes the SP secret for the purge step. Not required for
anything in this runbook to work.

### 10.4 Edge cache purge

The chosen edge is Azure Front Door Standard (owner decision
2027-01-01). The purge step runs, scoped to the profile/endpoint:

```sh
az afd endpoint purge \
  --resource-group "$CLOUD_RESOURCE_GROUP" \
  --profile-name "$CLOUD_AFD_PROFILE" \
  --endpoint-name "$CLOUD_AFD_ENDPOINT" \
  --content-paths "/"
```

(command shape checked against the Azure docs 2027-01-01; purge
propagation can take up to ~10 minutes across POPs). Without
`AZURE_CREDENTIALS` the step skips with a warning and the manual command
above: the deploy is already health-gated, the sealed window is short
(default 300 s) and the edge honours the origin `Cache-Control`, so
stale content expires on its own. A purge failure is reported loudly but
does not fail a healthy deploy.

**Cloudflare fallback purge** (only if the edge is ever switched, per
`deploy/cloud/cloudflare/SETUP.md` when C16 lands it): a scoped token
with Zone.Cache Purge only, then:

```sh
curl -sS -X POST "https://api.cloudflare.com/client/v4/zones/$ZONE/purge/cache" \
  -H "Authorization: Bearer $CLOUDFLARE_API_TOKEN" \
  -H "Content-Type: application/json" \
  --data '{"purge_everything":true}'
```

### 10.5 What a deploy does (the whole chain)

1. Guard: no forks/PRs, tag on main's lineage, tag matches the crate
   version, no existing Release for the version.
2. Locked cloud build, size gate (<= 4.5 MB), filtered cloud tests,
   `cloud_check.sh`, registry validation, public scan.
3. Package (C13 script), SHA-256 file, GitHub Release, build-provenance
   attestation (GitHub artifact attestation; no long-lived signing key).
4. SSH to the deploy user: `rainbow-deploy install <version> <sha256>`
   with the tarball on stdin (a forced command cannot scp). The wrapper
   stages it, verifies the checksum, and the driver hands the C13
   installer: re-verify -> staged `releases/<version>` -> DB backup with
   the OLD binary -> atomic `current` flip -> unit refresh + restart ->
   `/healthz` wait -> automatic rollback on failure.
5. Edge purge (§10.4), then post-deploy smoke: `/healthz` (cache-
   bypassed at the edge, so it reports the origin's version), the feed
   page with its cache contract, the C09 security header set with zero
   cookies, `/about`, and `rainbow-deploy stats` (admin stats over the
   same forced command; aggregate numbers only).
6. Step summary: version, commit, size, tarball, release URL, deploy,
   purge and every smoke line.

### 10.6 Rollback

- **Via CI:** workflow_dispatch, action=rollback, versions back N. Goes
  through the same production approval; after the flip it smoke-checks
  `/healthz`.
- **Via the host (the ungated emergency path):**

```sh
sudo /opt/rainbow/current/scripts/cloud_deploy.sh --rollback    # one back
sudo /opt/rainbow/current/scripts/cloud_deploy.sh --rollback 2  # two back
# DB snapshot restore only when a migration requires it (the installer
# keeps the pre-upgrade backup; §4):
sudo bash /opt/rainbow/current/scripts/cloud-install.sh \
  --rollback --restore-db /var/lib/rainbow/backups/<file>.sqlite3
```

- The deploy wrapper's own path: `rainbow-deploy rollback [N]` (the CI
  rollback job uses exactly this).

### 10.7 Local proof and key rotation

- The whole host-side chain minus SSH runs as a dry run in a temp home
  (no systemd, no network, no root): `bash scripts/cloud_deploy_dryrun.sh`
  (also the `check_packet.sh C15` case). It covers wrapper strictness,
  the stdin install CI sends, atomic flips, single/multi rollback and
  the stats verb.
- Rotate the deploy key like any other secret: new keypair, new
  authorized_keys line, new `CLOUD_SSH_KEY`/`CLOUD_SSH_KNOWN_HOSTS`
  environment secrets, then remove the old ones (C17's rotation section
  folds this in).