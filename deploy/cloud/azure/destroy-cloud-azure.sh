#!/usr/bin/env bash
# destroy-cloud-azure.sh - delete the Meadow News Azure resource group (C16).
#
# Removes EVERYTHING in the group: the VM, NSG, VNet, public IP, NIC, the
# Front Door profile + endpoint + custom domain, and the budget alert. The
# budget alert lives in the group and goes with it.
#
# NOT touched by Azure: DNS records at the registrar (GoDaddy) and the
# domain itself - remove those by hand (SETUP.md section 12).
#
# Confirmation: the resource group name must be typed exactly. --list shows
# the contents without deleting anything.
set -euo pipefail

RG="${AZURE_RESOURCE_GROUP:-meadow-news-cloud}"
LIST_ONLY=0

die() {
  echo "destroy-cloud-azure: $*" >&2
  exit 1
}

usage() {
  cat <<'EOF'
Usage: destroy-cloud-azure.sh [--rg NAME] [--list]

Deletes the whole resource group (default meadow-news-cloud, or
$AZURE_RESOURCE_GROUP) after an exact typed confirmation.

  --rg NAME   resource group to delete
  --list      list the group's resources and exit (deletes nothing)
  -h, --help  this help
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --rg)
      [ $# -ge 2 ] || die "--rg needs a value"
      RG="$2"; shift 2 ;;
    --list) LIST_ONLY=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1 (see --help)" ;;
  esac
done

command -v az >/dev/null 2>&1 || die "az CLI not found; install Azure CLI first"
az account show --output none 2>/dev/null || die "not signed in; run: az login"

if ! az group show -n "$RG" --output none 2>/dev/null; then
  die "resource group '$RG' does not exist"
fi

echo "Resource group '$RG' contains:"
az resource list -g "$RG" --query "[].{name:name,type:type}" -o table

if [ "$LIST_ONLY" -eq 1 ]; then
  exit 0
fi

printf 'Type the resource group name to confirm deletion (exactly: %s): ' "$RG" >&2
IFS= read -r CONFIRM
if [ "$CONFIRM" != "$RG" ]; then
  die "confirmation did not match; nothing was deleted"
fi

echo "==> deleting '$RG' (Front Door profile removal can take several minutes)"
az group delete -n "$RG" --yes || die "group delete failed (see output above)"

echo "==> '$RG' deleted."
echo "    DNS records at the registrar are NOT removed by Azure - delete"
echo "    them by hand (SETUP.md section 12)."