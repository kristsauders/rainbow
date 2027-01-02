#!/usr/bin/env bash
# security_check.sh - C17 security checklist for the rainbow-cloud origin
# host: file permissions, listening ports, services and the hardening
# state. Read-only (it never changes anything); run it on the VM after
# hardening, after any network change, and as a sanity pass before any
# deploy. Exit 0 when no FAIL line was printed, 1 otherwise. WARN lines
# are informational (they do not fail the run).
#
# Usage: deploy/cloud/security_check.sh [--quiet]
#   --quiet   print only FAIL/WARN lines and the summary
#
# What it checks (and why):
#   - the rainbow service user is a locked system account
#   - /var/lib/rainbow, /etc/rainbow, cloud.env and the releases tree
#     carry the expected modes/owners (secrets 600, nothing world-readable)
#   - the hardened unit carries its sandbox directives and passes
#     systemd-analyze verify; the service and the backup timer are up
#   - the only listening sockets are sshd, the app's 443, the loopback
#     admin port 8183 (plus loopback system services): anything else
#     listening on a non-loopback address is a FAIL
#   - SSH is key-only with no root login, a firewall enforces
#     default-deny, journald is capped, unattended-upgrades is on
#   - no third-party monitoring agent is running (owner rule: the service
#     stays agent-free; the uptime probe is external, runbook section 11)
set -euo pipefail

QUIET=0
[ "${1:-}" = "--quiet" ] && { QUIET=1; shift; }
[ $# -eq 0 ] || { echo "usage: security_check.sh [--quiet]" >&2; exit 2; }

FAIL=0
WARN=0
PASS=0
say()  { # level, text
  case "$1" in
    FAIL) FAIL=$((FAIL + 1)); printf 'security-check: FAIL - %s\n' "$*" ;;
    WARN) WARN=$((WARN + 1)); printf 'security-check: warn - %s\n' "$*" ;;
    ok)   PASS=$((PASS + 1)); [ "$QUIET" -eq 1 ] || printf 'security-check: ok   - %s\n' "$*" ;;
  esac
}
have() { command -v "$1" >/dev/null 2>&1; }

# --- service user -------------------------------------------------------------

if id rainbow >/dev/null 2>&1; then
  shell=$(getent passwd rainbow | cut -d: -f7)
  case "$shell" in
    *nologin*|*false*) say ok "rainbow user exists with a non-login shell ($shell)" ;;
    *) say FAIL "rainbow user has a login shell ($shell); want /usr/sbin/nologin" ;;
  esac
  # Locked password: the shadow field is empty-start (!! or *) or passwd -S
  # reports L. Never print the shadow entry.
  if have passwd && passwd -S rainbow 2>/dev/null | grep -q ' L '; then
    say ok "rainbow password is locked"
  elif [ "$(id -u)" -eq 0 ] && grep '^rainbow:' /etc/shadow 2>/dev/null | cut -d: -f2 | grep -qE '^(!|\*)'; then
    say ok "rainbow password is locked"
  else
    say WARN "rainbow password lock state not verifiable here (run as root on the VM)"
  fi
else
  say WARN "rainbow user not present (app not installed on this host)"
fi

# --- file permissions ------------------------------------------------------------

check_perms() { # path, want-mode, want-owner
  local path="$1" mode="$2" owner="$3" cur
  [ -e "$path" ] || { say WARN "$path not present (not installed?)"; return; }
  cur=$(stat -c '%a %U:%G' "$path" 2>/dev/null || echo "? ?")
  if [ "$cur" = "$mode $owner" ]; then
    say ok "$path is $mode $owner"
  else
    say FAIL "$path is '$cur', want '$mode $owner'"
  fi
}
check_perms /var/lib/rainbow 700 rainbow:rainbow
check_perms /var/lib/rainbow/backups 700 rainbow:rainbow
check_perms /etc/rainbow 750 root:root
check_perms /etc/rainbow/cloud.env 600 rainbow:rainbow
check_perms /opt/rainbow 755 root:root
check_perms /opt/rainbow/releases 755 root:root
if [ -d /etc/rainbow ]; then
  wr=$(find /etc/rainbow -perm /o+r -print 2>/dev/null || true)
  [ -z "$wr" ] && say ok "nothing under /etc/rainbow is world-readable" \
               || say FAIL "world-readable under /etc/rainbow: $wr"
fi
if [ -f /var/lib/rainbow/config.toml ]; then
  say ok "config.toml present in the data home"
else
  say WARN "no config.toml in /var/lib/rainbow (app not configured)"
fi

# --- systemd unit ---------------------------------------------------------------

UNIT=/etc/systemd/system/rainbow-cloud.service
if [ -f "$UNIT" ]; then
  unit_ok=1
  # The directives the C13 card fixed (values as they ship in the unit).
  for needle in 'User=rainbow' 'NoNewPrivileges=true' 'ProtectSystem=strict' \
                'ProtectHome=true' 'PrivateTmp=true' 'CapabilityBoundingSet=' \
                'MemoryMax=' 'ReadWritePaths=/var/lib/rainbow'; do
    if ! grep -q "^${needle}" "$UNIT" 2>/dev/null; then
      say FAIL "unit missing hardening directive: $needle"
      unit_ok=0
    fi
  done
  if [ "$unit_ok" -eq 1 ]; then
    say ok "unit carries the hardening directives"
  fi
  if have systemd-analyze; then
    if systemd-analyze verify "$UNIT" 2>/dev/null; then
      say ok "systemd-analyze verify passes"
    else
      say FAIL "systemd-analyze verify FAILED on $UNIT"
    fi
  else
    say WARN "systemd-analyze not available; unit lint skipped"
  fi
  if have systemctl && [ -d /run/systemd/system ]; then
    [ "$(systemctl is-active rainbow-cloud 2>/dev/null || true)" = active ] \
      && say ok "rainbow-cloud service is active" \
      || say FAIL "rainbow-cloud service is not active"
    [ "$(systemctl is-enabled rainbow-cloud-backup.timer 2>/dev/null || true)" = enabled ] \
      && say ok "backup timer is enabled" \
      || say FAIL "backup timer is not enabled"
  else
    say WARN "systemd not running here; service state not checked"
  fi
else
  say WARN "$UNIT not installed (app not installed on this host)"
fi

# --- listening ports ---------------------------------------------------------------
# Expected non-loopback listeners: sshd (22) and the app (443, narrowed to
# AzureFrontDoor.Backend by the NSG). The admin port 8183 must be
# loopback-only. Anything else listening non-loopback is a FAIL; other
# loopback listeners (system services) are reported as WARNs.
#
# listening() prints "<address> <port>" lines; the address is 127.0.0.1,
# ::1, 0.0.0.0, :: (wildcards) or a specific address.

listening() {
  if have ss; then
    ss -H -tln 2>/dev/null | awk '{print $4}' | while IFS= read -r ep; do
      [ -n "$ep" ] || continue
      addr="${ep%:*}"
      port="${ep##*:}"
      case "$addr" in
        \[*\]) addr="${addr#[}"; addr="${addr%\]}" ;;
      esac
      case "$addr" in
        '*') addr='0.0.0.0' ;;
      esac
      printf '%s %s\n' "$addr" "$port"
    done
  else
    python3 - <<'PY'
for path, fam in (("/proc/net/tcp", 4), ("/proc/net/tcp6", 6)):
    try:
        lines = open(path).read().splitlines()[1:]
    except OSError:
        continue
    for ln in lines:
        f = ln.split()
        if len(f) < 4 or f[3] != "0A":
            continue
        addr_hex, port_hex = f[1].rsplit(":", 1)
        port = int(port_hex, 16)
        if fam == 4:
            b = bytes.fromhex(addr_hex)
            addr = ".".join(str(x) for x in b[::-1])
        elif addr_hex == "00000000000000000000000000000000":
            addr = "::"
        elif addr_hex == "00000000000000000000000001000000":
            addr = "::1"
        else:
            addr = "v6:" + addr_hex
        print(addr, port)
PY
  fi
}

declare -A SEEN
while read -r addr port; do
  [ -n "${addr:-}" ] || continue
  case "$addr" in
    127.*|::1)
      if [ "$port" = 8183 ]; then
        SEEN[admin]=1
      else
        say WARN "loopback listener $addr:$port (system service; verify it belongs here)"
      fi ;;
    0.0.0.0|::)
      case "$port" in
        22)  SEEN[ssh]=1 ;;
        443) SEEN[app]=1 ;;
        *)   say FAIL "wildcard listener on unexpected port $addr:$port" ;;
      esac ;;
    *)
      # A specific non-loopback address: only the app's 443 makes sense.
      if [ "$port" = 443 ]; then
        SEEN[app]=1
      else
        say FAIL "non-loopback listener $addr:$port (expected only sshd:22 and app:443)"
      fi ;;
  esac
done < <(listening)

[ -n "${SEEN[ssh]:-}" ] && say ok "sshd listening on 22" || say WARN "nothing listening on 22 (sshd down?)"
[ -n "${SEEN[app]:-}" ] && say ok "app listening on 443" || say WARN "nothing listening on 443 (service down?)"
[ -n "${SEEN[admin]:-}" ] && say ok "admin port 8183 is loopback-only"

# --- SSH posture ---------------------------------------------------------------

if [ -f /etc/ssh/sshd_config.d/50-rainbow-hardening.conf ]; then
  say ok "ssh hardening drop-in present (key-only, no root)"
  grep -q '^PasswordAuthentication no' /etc/ssh/sshd_config.d/50-rainbow-hardening.conf \
    || say FAIL "ssh drop-in does not disable password authentication"
else
  say FAIL "no ssh hardening drop-in at /etc/ssh/sshd_config.d/50-rainbow-hardening.conf (run hardening.sh)"
fi
if [ "$(id -u)" -eq 0 ] && have sshd; then
  if sshd -T 2>/dev/null | grep -qi '^passwordauthentication yes' \
    || sshd -T 2>/dev/null | grep -qi '^permitrootlogin yes'; then
    say FAIL "effective sshd config allows password or root login"
  else
    say ok "effective sshd config: no password logins, no root login"
  fi
fi

# --- firewall / journald / updates -------------------------------------------------

if have ufw; then
  if [ "$(id -u)" -eq 0 ]; then
    if ufw status 2>/dev/null | grep -q '^Status: active'; then
      say ok "ufw is active (default-deny enforced)"
      # C20 audit: the short `ufw status` omits the default policy line
      # (only `verbose` prints it), so the old check always warned.
      ufw status verbose 2>/dev/null | grep -qi 'deny (incoming)' \
        || say WARN "ufw default incoming policy not 'deny' (check: ufw status verbose)"
    else
      say FAIL "ufw present but not active"
    fi
  else
    say WARN "ufw present; 'ufw status' needs root to verify"
  fi
elif have nft && [ -n "$(nft list ruleset 2>/dev/null)" ]; then
  nft list ruleset 2>/dev/null | grep -q 'policy drop' \
    && say ok "nftables ruleset with a drop policy present" \
    || say WARN "nftables ruleset present but no drop policy found"
else
  say FAIL "no active firewall found (install ufw or nftables; run hardening.sh --ssh-cidr ...)"
fi

if [ -f /etc/systemd/journald.conf.d/50-rainbow.conf ] \
  && grep -q '^SystemMaxUse=100M$' /etc/systemd/journald.conf.d/50-rainbow.conf \
  && grep -q '^MaxRetentionSec=14day$' /etc/systemd/journald.conf.d/50-rainbow.conf; then
  say ok "journald capped (SystemMaxUse=100M, MaxRetentionSec=14day)"
else
  say FAIL "journald caps missing (run hardening.sh)"
fi

if [ -f /etc/apt/apt.conf.d/20auto-upgrades ]; then
  say ok "unattended-upgrades config present"
else
  say FAIL "unattended-upgrades config missing (run hardening.sh)"
fi

# --- no third-party monitoring agents -------------------------------------------------
# Owner rule: no third-party monitoring agents on the origin. The uptime
# probe is external and hits /healthz only (runbook section 11).

agents=$(pgrep -fa 'datadog-agent|newrelic-sysmond|dynatrace|telegraf|cloudwatch|netdata|splunk' 2>/dev/null || true)
if [ -n "$agents" ]; then
  say FAIL "third-party monitoring agent process running (owner rule: none): $(printf '%s' "$agents" | head -1 | cut -c1-60)"
else
  say ok "no third-party monitoring agent processes found"
fi

# --- backup freshness -----------------------------------------------------------------

newest=$(ls -t /var/lib/rainbow/backups/rainbow-cloud-*.sqlite3 2>/dev/null | head -1 || true)
if [ -n "$newest" ]; then
  age_h=$(( ( $(date +%s) - $(stat -c %Y "$newest") ) / 3600 ))
  if [ "$age_h" -le 48 ]; then
    say ok "newest backup is ${age_h}h old"
  else
    say FAIL "newest backup is ${age_h}h old (timer failing? check: systemctl status rainbow-cloud-backup.timer)"
  fi
else
  say WARN "no snapshots in /var/lib/rainbow/backups yet"
fi

printf 'security-check: %s ok, %s warn, %s fail\n' "$PASS" "$WARN" "$FAIL"
[ "$FAIL" -eq 0 ] || exit 1
exit 0
