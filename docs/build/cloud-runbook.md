# Cloud runbook (complete as of C17)

Operational commands for the anonymous cloud feed (Meadow News origin).
This page started as the C13 packaging stub, grew the C15 CD pipeline
section, and C17 completed it: first boot, hardening, backups with the
offsite copy, incident procedures (disk full, DB corruption, provider
outage/budget exhaustion, CDN misconfig/origin bypass, secret rotation),
uptime monitoring, OS upgrade cadence and destroy/deprovision. The
topology decisions come from [`cloud-plan.md`](cloud-plan.md) §7 (owner:
Azure B1s VM + Azure Front Door Standard, 2027-01-01) and the C13/C15
cards in [`cloud-work.md`](cloud-work.md).

The two host tools this runbook leans on:

- `deploy/cloud/hardening.sh` - idempotent host hardening (SSH, firewall,
  unattended upgrades, journald caps, file perms, unit verify);
  `--check` is the report-only dry-run.
- `deploy/cloud/security_check.sh` - read-only checklist of perms,
  listening ports and services; exit 0 when clean.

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
  systemd/rainbow-cloud-backup.service daily DB backup + drill + offsite step
  systemd/rainbow-cloud-backup.timer   03:45 daily, Persistent
  scripts/cloud-install.sh     installer/upgrader (atomic releases, rollback)
  scripts/cloud_deploy.sh      host-side deploy driver (C15; the CD entry point)
  scripts/cloud-backup.sh      backup script run by the timer
  scripts/cloud-backup-offsite.sh  encrypted offsite copy step (C17)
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
/etc/rainbow/backup.env            optional offsite backup config (C17; 600)
/etc/systemd/system/rainbow-cloud*.service|.timer
```

The app never runs as root: dedicated `rainbow` system user, empty
capability bounding set, `ProtectSystem=strict` with the data dir as the
only writable path. Binding 443 without root comes from
`net.ipv4.ip_unprivileged_port_start=443` (set by cloud-init; ports below
443 stay root-only).

## 3. First boot and initial install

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
6. Converge and verify the host hardening (idempotent - it also covers
   hosts provisioned before a rule change, and re-running changes nothing
   when the state is already right):

   ```sh
   # From the repo, against the origin (admin SSH access required):
   scp deploy/cloud/hardening.sh deploy/cloud/security_check.sh <admin@origin>:/tmp/
   ssh <admin@origin> 'sudo bash /tmp/hardening.sh --check'          # report first
   ssh <admin@origin> 'sudo bash /tmp/hardening.sh --ssh-cidr <admin-ip>/32'
   ssh <admin@origin> 'bash /tmp/security_check.sh'                  # exit 0 when clean
   ```

   The firewall step needs `--ssh-cidr` and refuses to run without it (a
   default-deny firewall with no SSH rule is how VMs get locked out). The
   NSG keeps doing the Azure-side narrowing (443 only from
   `AzureFrontDoor.Backend`); see §7 and §9.4.
7. Point an external uptime probe at `https://meadow.news/healthz`
   (§11) and confirm one backup snapshot exists:
   `ls /var/lib/rainbow/backups/` (the timer runs at 03:45; trigger it
   once with `sudo systemctl start rainbow-cloud-backup.service`).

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

## 5. Backups and restore drills

**The daily timer (03:45)** runs `cloud-backup.sh` as the rainbow user:
`rainbow-cloud backup` snapshot into `/var/lib/rainbow/backups/`, proven
with a `drill` restore round-trip, 14 newest kept, then the C17 offsite
step (below) when one is configured. A configured-but-failing offsite
copy fails the unit loudly - the journal always shows it.

**Manual snapshot + drill** (the same commands the timer runs):

```sh
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud backup /var/lib/rainbow/backups/manual.sqlite3
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud drill /var/lib/rainbow/backups/manual.sqlite3
```

**Repo-side drill (no root, no live data)**: `scripts/cloud_backup_drill.sh`
proves the whole chain in a temp home - it copies the live DB (or seeds a
fixture corpus), runs `backup`, verifies with `drill`, restores into a
second temp home and compares story counts - then prints the live-host
instruction block above. Run it after any change to the backup scripts or
the backup CLI, and whenever restore confidence matters:

```sh
bash scripts/cloud_backup_drill.sh
```

**Restore**: `rainbow-cloud restore <file>` verifies the archive first,
keeps the live DB as `.pre-restore` and restores from the snapshot. If the
live DB is corrupt the pre-restore copy can fail - move the corrupt file
aside first, then restore (full procedure in §9.2).

**Offsite copy (C17)**: `deploy/cloud/cloud-backup-offsite.sh` encrypts
the newest snapshot (gpg symmetric AES256; the passphrase rides stdin,
never argv), copies it to the owner's target, then decrypts the copy back
and drills it - an offsite backup is only claimed when it is proven
restorable, and a copy that fails verification is removed from the target.
The target is the owner's choice and never required:

- Local/mounted directory or an rclone remote
  (`RAINBOW_OFFSITE_TARGET=/mnt/offsite/rainbow` or
  `rclone:bucket/prefix`), passphrase in a 600 file
  (`RAINBOW_OFFSITE_PASSPHRASE_FILE`), config in
  `/etc/rainbow/backup.env` (600, rainbow-owned) or the unit env.
- Local-target copies rotate to `RAINBOW_OFFSITE_KEEP` (default 14,
  matching the on-box set); rclone targets rotate by hand.
- Unconfigured, the step prints setup instructions and exits 0. The run
  book never invents a target: the owner configures one (§9.5 covers
  passphrase rotation).

The DB is public data (no reader data by design); the offsite copy is
still made because a lost VM should never mean a lost feed history.

## 6. Admin access and logs

The admin plane is loopback-only (never through the edge):

```sh
ssh -L 8183:127.0.0.1:8183 <admin@origin>
curl -s http://127.0.0.1:8183/admin/stats | python3 -m json.tool
# over SSH without the tunnel:
ssh <admin@origin> '/opt/rainbow/current/rainbow-cloud admin stats'
```

`RAINBOW_ADMIN_TOKEN` (in `/etc/rainbow/cloud.env`) adds constant-time
auth on the loopback surface; it is never logged. The admin stats carry
the owner numbers: month-to-date model spend vs the $25/month cap,
percent used, state, the stories-awaiting-gist backlog, route rollups,
DB size and recent reason-coded errors.

Logs are JSON lines in the journal, capped (100M / 14 days) and redacted
by design (C11 - no IP, user agent, query text, header, prompt or
article body ever reaches them):

```sh
journalctl -u rainbow-cloud --since today        # today's stream
journalctl -u rainbow-cloud -f                   # follow
journalctl -u rainbow-cloud -p warning           # warnings and up
journalctl --disk-usage                          # journal size (capped 100M)
ssh <admin@origin> '/opt/rainbow/current/rainbow-cloud admin logs 50'
```

The persisted `ops_metrics` rollups (SQLite, ~14 days) feed the `admin
stats` rollup lines; the weekly spend/route review is §9.3.

## 7. Ports and firewall (two layers)

- NSG (Azure, C16): inbound 443 only from `AzureFrontDoor.Backend`; SSH
  only from the admin IP. This is where the service-tag narrowing lives.
- Host (ufw or nftables, via cloud-init and `hardening.sh`): default-deny
  inbound; SSH from the admin CIDR; 443 open (the NSG narrows the source).
  The admin port 8183 is bound loopback-only by the app itself and needs
  no rule. No other port is exposed; the app listens on 443
  (`RAINBOW_BIND` in the unit).

The two layers split the job because a host firewall cannot match Azure
service tags. **The NSG must stay AFD-only**: if it ever admits 443 from
the internet, a direct client can set its own `X-Forwarded-For` (the app
keys the rate-limit bucket on the last `X-Forwarded-For` entry when
`cloud.trust_forwarded_for` is on - the entry the edge appends - so a
direct client could make that entry anything), which bypasses the C09
`/search` limit - see the origin bypass check in §9.4.

## 8. Verification after any change

```sh
systemd-analyze verify /etc/systemd/system/rainbow-cloud.service
systemctl status rainbow-cloud rainbow-cloud-backup.timer
curl -fsS http://127.0.0.1/healthz        # on the host: {"ok":true,...}
bash scripts/cloud_smoke_container.sh    # from the repo, against the tarball
bash deploy/cloud/security_check.sh      # on the host: perms/ports/services
bash deploy/cloud/hardening.sh --check   # on the host: hardening drift report
```

After any network, edge or unit change, run the edge checks in §9.4 and
the security checklist; both must be clean before the change is done.

## 9. Incident procedures

### 9.1 Disk full

The app has a disk-space guard (it stops writes before reads degrade),
the journal is capped at 100M, backups rotate at 14 and releases at 5 -
but a full disk still degrades everything. Detect: `df -h`, the admin
stats (DB size), or the journal showing write errors.

```sh
df -h                                      # what is full
journalctl --disk-usage                   # journal size (should be <= 100M)
du -sh /var/lib/rainbow/backups /opt/rainbow/releases /var/log /tmp
```

Free space in this order, least destructive first:

1. `sudo journalctl --vacuum-size=50M` (headroom below the cap).
2. Old manual snapshots in `/var/lib/rainbow/backups` (keep the timer's
   14; delete `manual-*` and stale `pre-upgrade-*` you no longer need).
3. Old releases beyond the kept 5 (`ls /opt/rainbow/releases`; the
   installer prunes automatically, so these are usually extras).
4. `/var/log` (rotated `*.gz`) and `/tmp`.

If the DB itself grew unexpectedly, check the retention config
(`retention` days; cloud template ships 30) and that the scheduler runs
(`admin stats` last ingest + job queue). After freeing space: restart the
service if the guard latched (`sudo systemctl restart rainbow-cloud`),
then verify `/healthz` and the admin stats. Preventive: the caps above
are set by cloud-init/`hardening.sh`; keep them.

### 9.2 DB corruption and restore

Symptoms: SQLite errors in `journalctl -u rainbow-cloud`, `/admin/readyz`
503, or a crash loop (`Restart=always` keeps restarting a broken DB -
watch the journal, not just `systemctl status`).

```sh
# 1. Assess.
journalctl -u rainbow-cloud -n 50 --no-pager
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud doctor   # fails loudly on a corrupt DB

# 2. Stop the service.
sudo systemctl stop rainbow-cloud

# 3. Pick a backup and verify it FIRST (the daily timer already drilled
#    it, but re-verify before trusting it under pressure):
ls -t /var/lib/rainbow/backups/rainbow-cloud-*.sqlite3 | head -3
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud drill /var/lib/rainbow/backups/<file>.sqlite3

# 4. Move the corrupt DB aside (restore's pre-restore copy cannot read a
#    corrupt live DB, so it must not be in place):
sudo mv /var/lib/rainbow/rainbow.sqlite3 /var/lib/rainbow/rainbow.sqlite3.corrupt

# 5. Restore:
sudo -u rainbow env RAINBOW_HOME=/var/lib/rainbow \
  /opt/rainbow/current/rainbow-cloud restore /var/lib/rainbow/backups/<file>.sqlite3

# 6. Start and verify:
sudo systemctl start rainbow-cloud
curl -fsS http://127.0.0.1/healthz
curl -s http://127.0.0.1:8183/admin/readyz   # over the SSH tunnel, or via admin stats
```

If the newest backup also fails the drill, walk back through the kept
snapshots (14 are kept, each drilled daily). If a *deploy migration* is
the suspect, use the installer path instead: `cloud-install.sh --rollback
--restore-db <file>` (§4). Last resort: the DB is public data - rebuild
from scratch (`rainbow-cloud init` on a fresh home, re-ingest the starter
pack sources); gists regenerate within budget and the feed repopulates.
Record what happened and why in the ops notes.

### 9.3 Provider outage and budget exhaustion

**Budget.** The feed never blocks on the model: when the daily cap or the
OpenRouter key cap is hit, new stories get extractive gists and the
backlog count grows. Visibility (cloud-plan §9): reason-coded journal
events `budget_near_limit` (80% of the $25/month cap) and
`budget_exhausted`, plus the admin stats block (month-to-date spend, cap,
percent used, state, backlog, today's calls/spend).

- `budget_near_limit` / `budget_exhausted` in the journal or an
  `exhausted` state in admin stats: the owner decides - raise the cap on
  the OpenRouter key (the key-side cap is the brake; the service tracks
  and warns, it never lifts the cap itself), or accept extractive-only
  and optimize with the backlog patterns in hand. Never raise a cap
  silently.
- `missing_api_key` reason code: the key is absent or unreadable - check
  `/etc/rainbow/cloud.env` (600), then `sudo systemctl restart
  rainbow-cloud`.
- Weekly spend review: `admin stats` (spend vs cap, cost per gist,
  provider month totals) - the numbers that catch regressions and cost
  surprises, per cloud-plan §9.

**Outage.** Provider errors (timeout/429/5xx) get bounded retries with
backoff, then fall back to extractive with a `remote_model_failed` reason
code; the read path never waits on the model and the feed keeps serving.
A prolonged outage needs no emergency action - watch the backlog - and
switching the gist model is a repo-rule change (eval result + decision
entry first, never during an incident).

### 9.4 CDN misconfiguration and origin bypass check

Two failure directions: the edge misconfigures, or the origin becomes
reachable directly (bypass). Both matter because the whole design assumes
only the edge reaches the origin.

**Origin bypass (the critical one).** The NSG must admit inbound 443 only
from `AzureFrontDoor.Backend` (plus SSH from the admin IP). If it ever
admits 443 from the internet, a direct client can (a) bypass the edge
cache/WAF and (b) set its own `X-Forwarded-For` bucket key: the app keys
the bucket on the last `X-Forwarded-For` entry (`cloud.trust_forwarded_for`)
- the socket IP Azure Front Door appends - so a direct client could make
that entry anything and the C09 `/search` limit is bypassable.

```sh
# NSG side: the 443 allow rule's source must be the service tag.
az network nsg rule list -g "$CLOUD_RESOURCE_GROUP" \
  --nsg-name <nsg> -o table        # (or inspect in the portal)

# From a host that is NOT the edge: a direct probe must time out/refuse.
curl -m 5 -sI "http://<origin-ip>:443/" ; echo "rc=$?"
```

If the direct probe answers: the NSG drifted. Fix the NSG immediately,
then treat the window as exposed (review journal, rotate secrets per
§9.5 if anything looks off). `deploy/cloud/security_check.sh` on the
host catches unexpected listeners; the NSG rule is the layer it cannot
see, so check both after any network change.

**Edge misconfiguration.** Through the edge, verify the contract:

```sh
curl -sI https://meadow.news/feed          # Cache-Control: public, max-age=...,
                                           # security header set, no Set-Cookie
curl -s  https://meadow.news/healthz       # {"ok":true,...}
curl -sI 'https://meadow.news/search?q=test'  # no-store (never cached)
curl -sI https://meadow.news/about         # 200 + headers + valid cert/HSTS
```

Wrong cache behaviour, missing headers or a stale edge: fix per
`deploy/cloud/azure/SETUP.md` (cache rules, custom WAF rules, HTTPS
redirect), then purge (§10.4). Admin paths are loopback-only by design
and never exposed through the edge. If the edge itself is down, the site
is down (the origin admits nothing else); the documented fallback is the
Cloudflare Tunnel path (`deploy/cloud/cloudflare/SETUP.md`) - a
DNS/firewall change, no app change.

### 9.5 Secret rotation

General rules: secrets never in the repo, never in argv (visible in
`ps`), never in logs; 600 perms; rotate on any suspicion of exposure and
on a schedule the owner sets. Where a secret lives determines the steps:

**OpenRouter API key** (`/etc/rainbow/cloud.env`, 600, rainbow-owned):

1. Create a replacement key on OpenRouter with the same spend cap
   (the cap is the brake - keep it); keep the old key active until
   cutover.
2. Edit `/etc/rainbow/cloud.env` (editor or a 600 temp file via stdin;
   never argv, never shell history with the value inline).
3. `sudo systemctl restart rainbow-cloud`; verify: admin stats shows
   provider calls again (or a bounded gist job runs), no
   `missing_api_key` in the journal.
4. Revoke the old key on OpenRouter.

**Admin token** (`RAINBOW_ADMIN_TOKEN`, same env file): edit, restart,
update anything that holds it (owner's tunnel scripts). It is never
logged (C10), so rotation leaves no trace to clean.

**Deploy key (CI)**: generate a fresh ed25519 keypair; put the public
half into the deploy user's `~/.ssh/authorized_keys` keeping the
forced-command entry shape (`deploy/cloud/ssh/README.md`); put the
private half into the GitHub `CLOUD_SSH_KEY` environment secret; test
with a `workflow_dispatch` rollback-or-stats run; remove the old key.
The host-key pin (`CLOUD_SSH_KNOWN_HOSTS`) only changes when the VM is
rebuilt - then re-pin from the console fingerprints (§10.2 step 5).

**Azure service principal** (only if `AZURE_CREDENTIALS` is used for the
purge): `az ad sp credential create` / delete the old, or move to the
documented OIDC path (§10.3) which removes the secret entirely.

**Admin SSH keys**: add the new key to the admin's `authorized_keys`,
verify login with the new key from a second session, then remove the old.
The hardening script's lockout guard (no sshd restart without a real
admin key) keeps this safe.

**Offsite backup passphrase**: generate a new one
(`openssl rand -base64 32` into a fresh 600 file), update
`/etc/rainbow/backup.env`, and keep the old passphrase until the old
encrypted copies rotate out (`RAINBOW_OFFSITE_KEEP`), then destroy it.

Record rotation dates in the ops notes (the public repo carries no
secret-adjacent detail beyond these shapes).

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
| `CLOUD_SSH_KEY` | private half of the deploy key (ed25519, generated for this purpose; rotate per §9.5) |
| `CLOUD_SSH_KNOWN_HOSTS` | the pinned `known_hosts` line for the origin |
| `CLOUD_HOST` | the origin hostname (kept out of the public repo) |
| `AZURE_CREDENTIALS` | **required (C20 2027-01-02)**: service-principal JSON (appId, password, tenantId, subscriptionId) for the custom role `Meadow News CD deployer` scoped to the resource group. It opens the just-in-time SSH window (an NSG rule plus a ufw rule over VM run-command for the runner's egress IP only, closed in an `always()` step) and runs the cache purge (§10.4). Without it the deploy and rollback jobs fail at the first step, because the NSG and ufw admit SSH from the admin IP only, not from GitHub's runner ranges. |

Repository **vars** (non-secret): `CLOUD_SSH_USER` (default
`rainbow-deploy`), `CLOUD_SITE_URL` (default `https://meadow.news`),
`CLOUD_RESOURCE_GROUP`, `CLOUD_AFD_PROFILE`, `CLOUD_AFD_ENDPOINT`
(the purge targets), `CLOUD_VM_NAME`, `CLOUD_NSG_NAME` (the JIT SSH
window targets).

Not used by CI and must NOT be added: `OPENROUTER_API_KEY` - the owner
sets it on the host in `/etc/rainbow/cloud.env` (600); the model key
never rides CI. `CLOUDFLARE_API_TOKEN` exists only if the Cloudflare
fallback edge is ever used (§10.4).

**Azure credential scoping (`AZURE_CREDENTIALS`, C20 2027-01-02):** a
service principal scoped to the resource group with the custom role
**Meadow News CD deployer** (actions: `Microsoft.Network/networkSecurityGroups/read`,
`Microsoft.Network/networkSecurityGroups/securityRules/read|write|delete`,
`Microsoft.Compute/virtualMachines/read`,
`Microsoft.Compute/virtualMachines/runCommand/action`,
`Microsoft.Cdn/profiles/read`,
`Microsoft.Cdn/profiles/afdEndpoints/read`,
`Microsoft.Cdn/profiles/afdEndpoints/purge/action`,
`Microsoft.Resources/subscriptions/resourceGroups/read`). The role
definition is created at subscription scope with an assignable scope of
the resource group (`az role definition create`), then
`az ad sp create-for-rbac --name meadow-news-cd --role "Meadow News CD deployer"
--scopes <RG id>`; the JSON secret carries appId, password, tenantId and
subscriptionId. Rotate it like any other secret (§9.5).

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
`deploy/cloud/cloudflare/SETUP.md`): a scoped token with Zone.Cache
Purge only, then:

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
- Rotate the deploy key like any other secret (§9.5): new keypair, new
  authorized_keys line, new `CLOUD_SSH_KEY`/`CLOUD_SSH_KNOWN_HOSTS`
  environment secrets, then remove the old ones.

## 11. Uptime monitoring

Owner rule and repo hard rule: **no third-party monitoring agents on the
origin** - nothing is installed on the box, no agent phones home, and no
reader data leaves the service. Monitoring is external and aggregate:

- **Set up (C20, 2027-01-02):** `.github/workflows/uptime-probe.yml`, a
  scheduled GitHub Actions workflow running on GitHub-hosted runners
  (external, no account with a third party, nothing on the origin). It
  probes `https://www.meadow.news/healthz` (HTTPS GET, must answer
  `"ok":true`) and `https://www.meadow.news/feed` (HEAD: 200, HSTS, no
  `Set-Cookie`) every ~5 minutes (GitHub cron granularity; scheduled runs
  can lag under load). Two consecutive failed probes turn the run red,
  which is the alert (GitHub's failed-workflow notification reaches the
  repository owner); a healthy probe resets the counter. The counter
  rides the Actions cache, so one transient blip does not alert. Run it
  by hand with `gh workflow run uptime-probe.yml` (or Actions UI).
  A hosted uptime service can replace it at the owner's choice.
- Runbook contract for any probe: HTTPS GET of `/healthz`, every 1-5
  minutes, alert after 2-3 consecutive failures. The probe carries no
  query, no cookies; `/healthz` returns the minimal `{"ok":true,...}` JSON
  and nothing else (C10), so the probe reveals no internals.
- Optionally add a second probe at `https://www.meadow.news/feed` to catch
  edge-level failures the health probe (which can be edge-cached or
  origin-served) would mask (the workflow above already HEADs /feed).
- Do NOT probe the admin surface (loopback-only, never exposed) and do
  not add query parameters (search text would reach the edge).
- Alerts go to the owner (GitHub failed-workflow email here); nothing is
  stored on the host.
- After a deploy the CD smoke already checks `/healthz` through the edge
  (§10.5); the uptime probe is the continuous layer on top.

## 12. OS upgrade cadence

- **Security patches:** unattended-upgrades applies them automatically
  (`hardening.sh` keeps it enabled; cloud-init installs it). No automatic
  reboot: the service is stateless and `Restart=always` covers service
  restarts; a kernel update needs a reboot, which is a maintenance-window
  item.
- **Full upgrades:** monthly (or quarterly at minimum) in a maintenance
  window:

  ```sh
  sudo apt update && sudo apt full-upgrade
  # Reboot only when the kernel changed:
  [ -f /var/run/reboot-required ] && sudo systemctl reboot
  ```

  Before: confirm a recent backup exists (`ls
  /var/lib/rainbow/backups/`; the drill proves it). During: the edge
  serves stale cached content while the origin restarts (a few minutes
  at most). After: `/healthz`, admin stats, `security_check.sh`, and the
  backup timer status (`systemctl status rainbow-cloud-backup.timer`).
- **Platform maintenance:** Azure can service the VM (updates/reboots);
  a maintenance configuration is the owner's call. The service's
  `Restart=always` and the edge's stale-serving cover short windows.
- **Major OS release (24.04 -> next LTS):** only deliberately, with a
  fresh backup + a proven restore first (run the live drill, §5) and a
  rollback plan (re-provision from the Bicep template, §3).

## 13. Destroy / deprovision

Order matters; Azure never touches the registrar, and the registrar
never touches Azure:

1. **Final backup:** run the live drill (§5) and the offsite step;
   confirm the newest offsite copy drills clean.
2. **DNS first** (so the edge stops serving before anything is deleted):
   remove the `meadow.news` CNAME and the `_dnsauth` TXT validation
   record at GoDaddy (SETUP.md section 12 of the Azure doc). Keep or
   lapse the domain itself - owner's call.
3. **Azure:** `deploy/cloud/azure/destroy-cloud-azure.sh` (typed
   resource-group confirmation; `--list` shows the contents first). It
   removes the whole group: VM, NSG, VNet, public IP, NIC, the Front
   Door profile + endpoint + custom domain and the budget alert.
4. **Revoke the secrets** (§9.5): OpenRouter key, Azure SP (if used),
   deploy key (remove the GitHub environment secret too), admin SSH keys
   if the owner wants.
5. **GitHub:** remove the `production` environment secrets; delete the
   `cloud-v*` releases if desired.
6. **Fallback hosts:** a Hetzner VM is destroyed via the hcloud CLI or
   console (`deploy/cloud/hetzner/SETUP.md`); the Cloudflare path needs
   no teardown beyond removing DNS records.

The destroy script refuses to run without the exact typed confirmation
and lists everything it will delete first - deprovisioning is deliberate
or not at all.
