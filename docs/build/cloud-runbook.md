# Cloud runbook (stub structure, C13; completed in C17)

Operational commands for the anonymous cloud feed (Meadow News origin).
This page exists from C13 with the structure and the packaging/upgrade
commands filled in; C17 completes it (live checks, edge/purge procedures,
budget and incident sections). The topology decisions come from
[`cloud-plan.md`](cloud-plan.md) §7 (owner: Azure B1s VM + Azure Front
Door Standard, 2027-01-01) and [`cloud-work.md`](cloud-work.md) card C13.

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
  scripts/cloud-backup.sh      backup script run by the timer
  cloud-init/user-data.yaml    Ubuntu 24.04 provisioning template (C13)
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

C15 wraps this in the CD pipeline (SSH forced command, checksum pin,
health-gated); the script above is the host-side primitive it drives.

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

Live checks (TLS/HSTS through the edge, cache HIT/MISS, purge), the
Front Door setup walkthrough, budget/spend review steps, incident and
restore drills, and the offsite backup copy.