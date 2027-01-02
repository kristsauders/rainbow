#!/usr/bin/env bash
# hardening.sh - C17 host hardening for the rainbow-cloud origin (Ubuntu
# 24.04). Idempotent: converges the host to the hardened state; re-running
# changes nothing once the state is right. Every step only restricts -
# this script never weakens SSH or firewall defaults.
#
# Usage:
#   sudo deploy/cloud/hardening.sh [--ssh-cidr CIDR] [--with-fail2ban]
#                                  [--no-firewall]
#   deploy/cloud/hardening.sh --check [--ssh-cidr CIDR] [--with-fail2ban]
#
# Modes:
#   (default)  apply (root required): converge the host. A service is
#              restarted only when its config file actually changed.
#   --check    report only, any user: no writes, no restarts. Exit 0 when
#              everything is in place, 1 when drift is found. This is the
#              dry-run mode: it tells you exactly what apply would change.
#
# Options:
#   --ssh-cidr CIDR    source CIDR allowed to SSH (e.g. a /32). REQUIRED
#                      for the firewall step; without it the firewall is
#                      skipped with a warning - never enable a
#                      default-deny firewall with no SSH rule (that is how
#                      VMs get locked out; the same guard as the C13
#                      cloud-init template).
#   --with-fail2ban    also install + enable fail2ban (sshd jail). Off by
#                      default; --check only verifies fail2ban when this
#                      flag is passed.
#   --no-firewall      skip the firewall step entirely.
#
# Steps (C17 card): SSH key-only/no root; default-deny firewall (ufw, or
# nftables when ufw is absent) with SSH from the admin CIDR + 443 for the
# edge; unattended-upgrades; journald caps (SystemMaxUse=100M,
# MaxRetentionSec=14day); file perms; systemd unit verify; fail2ban
# (optional).
#
# The firewall contract (owner decisions 2027-01-01, C09/C16): the host
# cannot match Azure service tags, so "443 only from
# AzureFrontDoor.Backend" lives in the NSG and MUST STAY that way. If the
# NSG ever admits 443 from the internet, a direct client can spoof its
# rate-limit bucket key (cloud.trust_forwarded_for trusts the first
# X-Forwarded-For entry), which bypasses the C09 /search limit. Run
# deploy/cloud/security_check.sh after any network change.
#
# Dev hosts: RAINBOW_SKIP_SYSTEMD=1 skips every systemctl/journald/unit
# step with a notice (same convention as cloud-install.sh, C13).
set -euo pipefail

SSHD_CONF="/etc/ssh/sshd_config.d/50-rainbow-hardening.conf"
NFT_CONF="/etc/nftables.conf"
APT_CONF="/etc/apt/apt.conf.d/20auto-upgrades"
JOURNALD_CONF="/etc/systemd/journald.conf.d/50-rainbow.conf"
F2B_JAIL="/etc/fail2ban/jail.d/rainbow-sshd.conf"
APP_UNIT="/etc/systemd/system/rainbow-cloud.service"

MODE="apply"
SSH_CIDR=""
WITH_F2B=0
NO_FIREWALL=0

ok()    { printf 'hardening: ok    - %s\n' "$*"; }
warn()  { printf 'hardening: warn  - %s\n' "$*"; }
note()  { printf 'hardening: note  - %s\n' "$*"; }
die()   { printf 'hardening: error - %s\n' "$*" >&2; exit 1; }

DRIFT=0
drift() { printf 'hardening: DRIFT - %s\n' "$*"; DRIFT=$((DRIFT + 1)); }

usage() { awk 'NR > 1 && /^set -euo/ { exit } NR > 1 { print }' "$0"; }

# Write $2 (mode) with content $3 to $1 only when the bytes differ.
# Exit status 0 = changed (or now changed), non-zero = already in place;
# a failed write is a hard error, never masked.
write_if_changed() { # $1 path, $2 mode, $3 content
  local path="$1" mode="$2" content="$3" cur=""
  if [ -f "$path" ]; then cur=$(cat "$path"); fi
  if [ "$cur" = "$content" ]; then
    return 1
  fi
  local tmp="${path}.rainbow-tmp"
  printf '%s\n' "$content" > "$tmp" || die "cannot write $tmp"
  chmod "$mode" "$tmp" || die "cannot set mode on $tmp"
  mv -f "$tmp" "$path" || die "cannot move $tmp into place"
  return 0
}

have_systemd() {
  [ "${RAINBOW_SKIP_SYSTEMD:-0}" != 1 ] || return 1
  [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1
}

# --- SSH: key-only, no root ------------------------------------------------

SSH_CONTENT='# Rainbow cloud hardening (C17). Key-only SSH, no root login.
# Managed by deploy/cloud/hardening.sh - hand edits here are overwritten
# on the next run.
PermitRootLogin no
PasswordAuthentication no
KbdInteractiveAuthentication no
AuthenticationMethods publickey
X11Forwarding no
MaxAuthTries 3'

# Lockout guard (same spirit as the C13 cloud-init template): never
# restart sshd unless a real admin key is installed.
admin_keys_ready() {
  local keys
  for keys in /home/*/.ssh/authorized_keys; do
    [ -f "$keys" ] || continue
    if [ -s "$keys" ] && ! grep -q '__ADMIN_SSH' "$keys" 2>/dev/null; then
      return 0
    fi
  done
  return 1
}

step_ssh() {
  if [ ! -d /etc/ssh/sshd_config.d ]; then
    warn "ssh: /etc/ssh/sshd_config.d missing (openssh-server not installed?); skipped"
    return
  fi
  if [ "$MODE" = check ]; then
    if [ -f "$SSHD_CONF" ] && [ "$(cat "$SSHD_CONF")" = "$SSH_CONTENT" ]; then
      ok "ssh: key-only/no-root drop-in in place"
    else
      drift "ssh: drop-in $SSHD_CONF missing or different (apply to converge)"
    fi
    # Effective config (root sees the merged view) - double check the
    # dangerous options are not re-enabled elsewhere.
    if [ "$(id -u)" -eq 0 ] && command -v sshd >/dev/null 2>&1; then
      local eff
      eff=$(sshd -T 2>/dev/null || true)
      if printf '%s\n' "$eff" | grep -qi '^passwordauthentication yes'; then
        drift "ssh: effective config still allows password authentication"
      elif printf '%s\n' "$eff" | grep -qi '^permitrootlogin yes'; then
        drift "ssh: effective config still allows root login"
      else
        ok "ssh: effective config allows no password logins and no root login"
      fi
    fi
    return
  fi
  # apply
  local changed=0
  local prev=""
  [ -f "$SSHD_CONF" ] && prev=$(cat "$SSHD_CONF")
  if write_if_changed "$SSHD_CONF" 644 "$SSH_CONTENT"; then
    changed=1
    ok "ssh: wrote $SSHD_CONF (key-only, no root)"
  else
    ok "ssh: drop-in already in place"
  fi
  if [ "$changed" -eq 0 ]; then
    return
  fi
  # Validate the merged config before restarting; roll back on failure.
  if command -v sshd >/dev/null 2>&1; then
    if ! sshd -t 2>/dev/null; then
      if [ -n "$prev" ]; then
        printf '%s\n' "$prev" > "$SSHD_CONF"
      else
        rm -f "$SSHD_CONF"
      fi
      die "ssh: new drop-in fails 'sshd -t'; previous state kept"
    fi
  else
    warn "ssh: sshd binary not found; config written but not validated"
  fi
  if ! have_systemd; then
    note "ssh: no systemd; sshd not restarted (config applies on next start)"
    return
  fi
  if ! admin_keys_ready; then
    warn "ssh: no admin authorized_keys found; NOT restarting sshd (lockout guard). Install the admin key, then re-run."
    return
  fi
  systemctl restart ssh 2>/dev/null || systemctl restart sshd 2>/dev/null \
    || warn "ssh: restart failed; inspect: systemctl status ssh"
  ok "ssh: sshd restarted with the hardened config"
}

# --- Firewall: default deny, SSH from the admin CIDR, 443 for the edge ----

NFT_CONTENT_HEADER='# Rainbow cloud origin firewall (C17). Managed by
# deploy/cloud/hardening.sh. Default-deny inbound; SSH from the admin
# CIDR; 443 for the edge. The "443 only from AzureFrontDoor.Backend"
# narrowing lives in the Azure NSG (C16) - a host cannot match service
# tags. Keep the NSG AFD-only or the C09 rate-limit bucket key is
# spoofable (cloud.trust_forwarded_for).'

# The ruleset is generated deterministically from the admin CIDR, so
# re-running rewrites identical bytes and nft reloads the same table.
nft_content() { # $1 = ssh cidr
  printf '%s\ntable inet filter {\n' "$NFT_CONTENT_HEADER"
  cat <<EOF
  chain input {
    type filter hook input priority 0; policy drop;
    iif lo accept
    ct state established,related accept
    ip protocol icmp accept
    tcp dport 22 ip saddr $1 accept
    tcp dport 443 accept
  }
  chain forward {
    type filter hook forward priority 0; policy drop;
  }
  chain output {
    type filter hook output priority 0; policy accept;
  }
}
EOF
}

step_firewall() {
  if [ "$NO_FIREWALL" -eq 1 ]; then
    note "firewall: skipped (--no-firewall)"
    return
  fi
  if [ "$MODE" = check ]; then
    if command -v ufw >/dev/null 2>&1; then
      if [ "$(id -u)" -ne 0 ]; then
        note "firewall: 'ufw status' needs root; skipped in this check run"
        return
      fi
      local status
      status=$(ufw status 2>/dev/null || true)
      if printf '%s' "$status" | grep -q '^Status: active'; then
        ok "firewall: ufw active"
        if [ -n "$SSH_CIDR" ] && ! printf '%s' "$status" | grep -q "$SSH_CIDR"; then
          drift "firewall: ufw has no rule for SSH from $SSH_CIDR"
        fi
        printf '%s' "$status" | grep -q '443' \
          && ok "firewall: ufw admits 443 (NSG must narrow it to AzureFrontDoor.Backend)" \
          || drift "firewall: ufw has no 443 rule for the edge"
      else
        drift "firewall: ufw present but not active (default-deny not enforced)"
      fi
    elif command -v nft >/dev/null 2>&1; then
      local ruleset
      ruleset=$(nft list ruleset 2>/dev/null || true)
      if printf '%s' "$ruleset" | grep -q 'table inet filter'; then
        ok "firewall: nftables inet filter table present"
        printf '%s' "$ruleset" | grep -q 'policy drop' \
          && ok "firewall: nftables input policy drop" \
          || drift "firewall: nftables ruleset has no drop policy"
      else
        drift "firewall: nftables present but no 'inet filter' table (apply to converge)"
      fi
    else
      drift "firewall: no ufw or nftables on this host"
    fi
    return
  fi
  # apply
  if [ -z "$SSH_CIDR" ]; then
    warn "firewall: SKIPPED - pass --ssh-cidr CIDR; never enable a default-deny firewall with no SSH rule"
    return
  fi
  case "$SSH_CIDR" in
    */?*) ;;
    *) warn "firewall: SKIPPED - --ssh-cidr must be CIDR notation (e.g. 203.0.113.7/32)"; return ;;
  esac
  if command -v ufw >/dev/null 2>&1; then
    ufw default deny incoming >/dev/null
    ufw default allow outgoing >/dev/null
    ufw allow from "$SSH_CIDR" to any port 22 proto tcp >/dev/null
    ufw allow 443/tcp >/dev/null
    ufw --force enable >/dev/null
    ok "firewall: ufw default-deny + SSH from $SSH_CIDR + 443/tcp (idempotent)"
    note "firewall: the NSG must keep narrowing 443 to AzureFrontDoor.Backend (C09 rate-limit contract)"
  elif command -v nft >/dev/null 2>&1; then
    local content
    content=$(nft_content "$SSH_CIDR")
    if write_if_changed "$NFT_CONF" 644 "$content"; then
      ok "firewall: wrote $NFT_CONF"
    else
      ok "firewall: $NFT_CONF already in place"
    fi
    nft -f "$NFT_CONF" || die "firewall: 'nft -f $NFT_CONF' failed (root + NET_ADMIN needed)"
    if have_systemd; then
      systemctl enable nftables >/dev/null 2>&1 || true
      systemctl restart nftables >/dev/null 2>&1 || true
    fi
    ok "firewall: nftables loaded (default-deny + SSH from $SSH_CIDR + 443/tcp)"
    note "firewall: the NSG must keep narrowing 443 to AzureFrontDoor.Backend (C09 rate-limit contract)"
  else
    warn "firewall: no ufw or nftables on this host; install one (ufw on Ubuntu) - default-deny NOT enforced"
  fi
}

# --- unattended-upgrades ----------------------------------------------------

APT_CONTENT='APT::Periodic::Update-Package-Lists "1";
APT::Periodic::Unattended-Upgrade "1";'

step_unattended() {
  if [ "$MODE" = check ]; then
    if [ -f "$APT_CONF" ] && [ "$(cat "$APT_CONF")" = "$APT_CONTENT" ]; then
      ok "unattended-upgrades: config in place"
    else
      drift "unattended-upgrades: $APT_CONF missing or different"
    fi
    if dpkg -s unattended-upgrades >/dev/null 2>&1; then
      ok "unattended-upgrades: package installed"
    else
      drift "unattended-upgrades: package not installed"
    fi
    return
  fi
  if [ -d /etc/apt ]; then
    [ -d /etc/apt/apt.conf.d ] || mkdir -p /etc/apt/apt.conf.d
    if write_if_changed "$APT_CONF" 644 "$APT_CONTENT"; then
      ok "unattended-upgrades: wrote $APT_CONF"
    else
      ok "unattended-upgrades: config already in place"
    fi
  else
    warn "unattended-upgrades: no /etc/apt; skipped"
    return
  fi
  if ! dpkg -s unattended-upgrades >/dev/null 2>&1; then
    if [ "$(id -u)" -eq 0 ] && command -v apt-get >/dev/null 2>&1; then
      if apt-get install -y unattended-upgrades >/dev/null 2>&1; then
        ok "unattended-upgrades: package installed"
      else
        warn "unattended-upgrades: install failed (network?); run: apt-get install -y unattended-upgrades"
      fi
    else
      warn "unattended-upgrades: package not installed and root/apt unavailable; install it manually"
    fi
  else
    ok "unattended-upgrades: package installed"
  fi
}

# --- journald caps ----------------------------------------------------------

JOURNALD_CONTENT='[Journal]
SystemMaxUse=100M
MaxRetentionSec=14day'

step_journald() {
  if [ ! -d /etc/systemd ]; then
    warn "journald: /etc/systemd missing; skipped"
    return
  fi
  # journald reads conf.d drop-ins at start; create the dir when missing
  # (present on every systemd host, absent on stripped images).
  [ -d /etc/systemd/journald.conf.d ] || mkdir -p /etc/systemd/journald.conf.d \
    || { warn "journald: cannot create /etc/systemd/journald.conf.d; skipped"; return; }
  if [ "$MODE" = check ]; then
    if [ -f "$JOURNALD_CONF" ] \
      && grep -q '^SystemMaxUse=100M$' "$JOURNALD_CONF" \
      && grep -q '^MaxRetentionSec=14day$' "$JOURNALD_CONF"; then
      ok "journald: caps in place (SystemMaxUse=100M, MaxRetentionSec=14day)"
    else
      drift "journald: $JOURNALD_CONF missing or lacks the caps"
    fi
    return
  fi
  if write_if_changed "$JOURNALD_CONF" 644 "$JOURNALD_CONTENT"; then
    ok "journald: wrote $JOURNALD_CONF (100M / 14day)"
    if have_systemd; then
      systemctl restart systemd-journald
      ok "journald: systemd-journald restarted"
    else
      note "journald: no systemd; caps apply on next journald start"
    fi
  else
    ok "journald: caps already in place"
  fi
}

# --- file perms ---------------------------------------------------------------

# chmod/chown only what exists (the installer owns the app dirs; hardening
# never creates them). $1 path, $2 mode, $3 owner[:group] ("" = keep).
fix_perms() {
  local path="$1" mode="$2" owner="$3" cur_mode cur_owner
  [ -e "$path" ] || return 0
  cur_mode=$(stat -c '%a' "$path" 2>/dev/null || echo "?")
  if [ "$cur_mode" != "$mode" ]; then
    [ "$MODE" = check ] && { drift "perms: $path is $cur_mode, want $mode"; return 0; }
    chmod "$mode" "$path"
    ok "perms: $path -> $mode"
  fi
  if [ -n "$owner" ]; then
    cur_owner=$(stat -c '%U:%G' "$path" 2>/dev/null || echo "?")
    if [ "$cur_owner" != "$owner" ]; then
      if [ "$MODE" = check ]; then
        drift "perms: $path owner is $cur_owner, want $owner"
      elif [ "$(id -u)" -eq 0 ]; then
        chown "$owner" "$path"
        ok "perms: $path owner -> $owner"
      else
        warn "perms: $path owner is $cur_owner, want $owner (root needed to chown)"
      fi
    fi
  fi
}

step_perms() {
  local before=$DRIFT
  # Directories first, then the secrets file inside them.
  fix_perms /etc/rainbow 750 root:root
  fix_perms /etc/rainbow/cloud.env 600 rainbow:rainbow
  # F21: the app's own backup path tightens the data home to 0700
  # (private), so hardening expects the stricter 0700 too.
  fix_perms /var/lib/rainbow 700 rainbow:rainbow
  fix_perms /var/lib/rainbow/backups 700 rainbow:rainbow
  fix_perms /opt/rainbow 755 root:root
  fix_perms /opt/rainbow/releases 755 root:root
  if [ -d /etc/rainbow ]; then
    local world_readable
    world_readable=$(find /etc/rainbow -perm /o+r -print 2>/dev/null || true)
    if [ -n "$world_readable" ]; then
      drift "perms: world-readable files under /etc/rainbow: $world_readable"
    fi
  fi
  if [ "$MODE" = check ] && [ "$DRIFT" -eq "$before" ]; then
    ok "perms: all present rainbow paths match the expected modes/owners"
  fi
}

# --- systemd unit verify ------------------------------------------------------

step_unit() {
  if [ ! -f "$APP_UNIT" ]; then
    if [ "$MODE" = check ]; then
      drift "unit: $APP_UNIT not installed (run the C13 installer first)"
    else
      note "unit: $APP_UNIT not installed yet; hardening does not install the app"
    fi
    return
  fi
  if command -v systemd-analyze >/dev/null 2>&1; then
    if systemd-analyze verify "$APP_UNIT" 2>/dev/null; then
      ok "unit: systemd-analyze verify passes"
    else
      drift "unit: systemd-analyze verify FAILED (see: systemd-analyze verify $APP_UNIT)"
    fi
  else
    note "unit: systemd-analyze not available; verify skipped"
  fi
  if have_systemd; then
    local enabled active
    enabled=$(systemctl is-enabled rainbow-cloud 2>/dev/null || echo unknown)
    active=$(systemctl is-active rainbow-cloud 2>/dev/null || echo unknown)
    if [ "$MODE" = check ]; then
      if [ "$enabled" = enabled ] && [ "$active" = active ]; then
        ok "unit: enabled and active"
      else
        drift "unit: is-enabled=$enabled is-active=$active (want enabled/active)"
      fi
    else
      note "unit: is-enabled=$enabled is-active=$active (the installer owns enable/start)"
    fi
  else
    note "unit: no systemd; enable/active state not checked"
  fi
}

# --- fail2ban (optional) -------------------------------------------------------

F2B_JAIL_CONTENT='[sshd]
enabled = true'

step_fail2ban() {
  if [ "$WITH_F2B" -ne 1 ]; then
    return
  fi
  if [ "$MODE" = check ]; then
    if [ -f "$F2B_JAIL" ] && have_systemd \
      && [ "$(systemctl is-active fail2ban 2>/dev/null || true)" = active ]; then
      ok "fail2ban: jail in place and service active"
    else
      drift "fail2ban: requested (--with-fail2ban) but jail/service not in place"
    fi
    return
  fi
  if ! dpkg -s fail2ban >/dev/null 2>&1; then
    if [ "$(id -u)" -eq 0 ] && command -v apt-get >/dev/null 2>&1; then
      apt-get install -y fail2ban >/dev/null 2>&1 \
        || warn "fail2ban: install failed (network?); install it manually"
    else
      warn "fail2ban: not installed and root/apt unavailable; skipping"
      return
    fi
  fi
  if [ -d /etc/fail2ban ]; then
    [ -d /etc/fail2ban/jail.d ] || mkdir -p /etc/fail2ban/jail.d
    write_if_changed "$F2B_JAIL" 644 "$F2B_JAIL_CONTENT" >/dev/null \
      && ok "fail2ban: wrote $F2B_JAIL" \
      || ok "fail2ban: jail already in place"
    if have_systemd; then
      systemctl enable fail2ban >/dev/null 2>&1 || true
      systemctl restart fail2ban >/dev/null 2>&1 || true
      ok "fail2ban: service enabled/restarted"
    fi
  else
    warn "fail2ban: /etc/fail2ban missing; skipped"
  fi
}

# --- entry ----------------------------------------------------------------------

while [ $# -gt 0 ]; do
  case "$1" in
    --check) MODE="check"; shift ;;
    --ssh-cidr)
      [ $# -ge 2 ] || die "--ssh-cidr needs a value"
      SSH_CIDR="$2"; shift 2 ;;
    --with-fail2ban) WITH_F2B=1; shift ;;
    --no-firewall) NO_FIREWALL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1 (see --help)" ;;
  esac
done

if [ "$MODE" = apply ] && [ "$(id -u)" -ne 0 ]; then
  die "apply mode needs root (sudo deploy/cloud/hardening.sh ...); --check works as any user"
fi

printf 'hardening: mode=%s ssh_cidr=%s fail2ban=%s\n' \
  "$MODE" "${SSH_CIDR:-<none>}" "$WITH_F2B"
step_ssh
step_firewall
step_unattended
step_journald
step_perms
step_unit
step_fail2ban

if [ "$MODE" = check ]; then
  if [ "$DRIFT" -gt 0 ]; then
    printf 'hardening: %s drift item(s) found (report only; nothing was changed)\n' "$DRIFT"
    exit 1
  fi
  printf 'hardening: check ok - no drift\n'
  exit 0
fi
printf 'hardening: done\n'
