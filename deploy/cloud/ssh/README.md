# Cloud deploy SSH surface (C15)

The host side of the CD pipeline (cloud-plan.md §8). The deploy key gets
exactly one door: a forced command that speaks four verbs and nothing
else.

| File | Installs as | Purpose |
|---|---|---|
| `rainbow-deploy` | `/usr/local/bin/rainbow-deploy` (755, root) | the forced command: validates input, stages the stdin tarball, verifies the checksum, delegates to the release driver via sudo |
| `authorized_keys.template` | the deploy user's `~/.ssh/authorized_keys` (600) | the restricted key line (`command=` + `restrict`); fill the placeholder with the deploy public key at setup, never commit a filled copy |
| `sudoers.template` | `/etc/sudoers.d/rainbow-deploy` (440, root) | escalates to exactly one script: `/opt/rainbow/current/scripts/cloud_deploy.sh` |

The actual deploy mechanics live in the release package
(`scripts/cloud_deploy.sh` -> C13's `cloud-install.sh`), so the wrapper
itself stays small and stable. `rainbow-deploy` and the driver ship in
the tarball (`ssh/` and `scripts/` of each release) so a host can be
refreshed from its own releases without a repo checkout.

Verbs (see the wrapper header for the full contract):

```sh
rainbow-deploy install <version> <sha256>   # tarball on stdin (the CI path)
rainbow-deploy install <path> <sha256>      # tarball already on the host
rainbow-deploy rollback [N]                 # flip back N releases
rainbow-deploy stats                        # rainbow-cloud admin stats
```

One-time host setup (owner; the C16 cloud-init can fold this in):

```sh
# 1. The deploy user (real shell: sshd runs the forced command through it).
sudo useradd --system --create-home \
  --home-dir /var/lib/rainbow-deploy --shell /bin/bash \
  --comment 'rainbow-cloud deploy (forced command)' rainbow-deploy
sudo install -d -m 700 -o rainbow-deploy -g rainbow-deploy \
  /var/lib/rainbow-deploy/.ssh
sudo install -d -m 700 -o rainbow-deploy -g rainbow-deploy \
  /var/lib/rainbow-deploy/incoming

# 2. The wrapper, sudoers and the key line (templates above; verify the
#    sudoers file with `sudo visudo -cf` before leaving the shell).
sudo install -m 755 -o root -g root rainbow-deploy /usr/local/bin/rainbow-deploy
sudo install -m 440 -o root -g root sudoers.template /etc/sudoers.d/rainbow-deploy
sudo visudo -cf /etc/sudoers.d/rainbow-deploy
# fill authorized_keys.template with the deploy public key, then:
sudo install -m 600 -o rainbow-deploy -g rainbow-deploy \
  authorized_keys /var/lib/rainbow-deploy/.ssh/authorized_keys

# 3. Pin the host key for CI: from the VM console (or any network you
#    trust), read the fingerprints and build the known_hosts line:
sudo ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
# known_hosts line form:  <host> ssh-ed25519 <fingerprint-body>
# -> GitHub environment secret CLOUD_SSH_KNOWN_HOSTS (runbook §10).
```

The full setup, secret list, purge and rollback procedures are in
[`docs/build/cloud-runbook.md`](../../../docs/build/cloud-runbook.md)
§10. The local dry-run proof (temp home, no systemd, no network) is
`scripts/cloud_deploy_dryrun.sh`.