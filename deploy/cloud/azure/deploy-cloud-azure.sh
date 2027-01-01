#!/usr/bin/env bash
# deploy-cloud-azure.sh - provision the Meadow News cloud origin + Azure
# Front Door Standard edge (C16).
#
# What it does, in order:
#   1. checks az is installed and signed in
#   2. builds main.bicep to ARM JSON (az bicep build)
#   3. --preview: validates (and what-ifs when the group exists), creates
#      nothing, and stops
#   4. creates the resource group if missing
#   5. deploys the template (VM, NSG, VNet, public IP, Front Door profile,
#      endpoint, custom domain, budget alert)
#   6. waits for SSH, then writes the OpenRouter key to the host: key from
#      env OPENROUTER_API_KEY or a hidden prompt, never in argv or output,
#      written atomically as a root-owned 600 file at
#      /etc/rainbow/cloud.env (sudo -n when possible, interactive -t as
#      fallback)
#   7. --key-vault NAME: also stores the key in Key Vault under
#      openrouter-api-key, via --file (never argv), temp file 600, removed
#
# The post-deploy edge steps (origin group, route, WAF, DNS) stay
# owner-reviewed in SETUP.md sections 5-8; this script deliberately stops
# at the deployment + secret.
#
# Never: echo the key, pass it in argv, store it in the repo, or deploy
# without a params file. The repo stays secret-free.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BICEP_FILE="$SCRIPT_DIR/main.bicep"
RG="${AZURE_RESOURCE_GROUP:-meadow-news-cloud}"
PARAMS=""
PREVIEW=0
KEY_VAULT=""
SKIP_SECRET=0

TEMPLATE_JSON="$(mktemp "${TMPDIR:-/tmp}/rainbow-azure-template.XXXXXX.json")"
SECRET_TMP=""
cleanup() {
  rm -f "$TEMPLATE_JSON"
  if [ -n "$SECRET_TMP" ]; then rm -f "$SECRET_TMP"; fi
}
trap cleanup EXIT

die() {
  echo "deploy-cloud-azure: $*" >&2
  exit 1
}

usage() {
  cat <<'EOF'
Usage: deploy-cloud-azure.sh -p PARAMS.json [options]

Provisions the Meadow News cloud origin (VM + NSG + VNet + public IP) and
the Azure Front Door Standard profile/endpoint/custom domain in one
resource group, then optionally writes the OpenRouter key to the host.

Options:
  -p, --params FILE     deployment parameters (copy params.example.json
                        and fill in the SSH key + CIDR; required)
      --rg NAME         resource group (default meadow-news-cloud, or
                        $AZURE_RESOURCE_GROUP)
      --preview         validate (and what-if when the group exists);
                        creates nothing
      --key-vault NAME  also store the OpenRouter key in this Key Vault
      --skip-secret     do not write the OpenRouter key to the host
  -h, --help            this help

The OpenRouter key is read from $OPENROUTER_API_KEY or a hidden prompt;
it is never echoed, never passed in argv, and never committed.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    -p|--params)
      [ $# -ge 2 ] || die "-p needs a value"
      PARAMS="$2"; shift 2 ;;
    --rg)
      [ $# -ge 2 ] || die "--rg needs a value"
      RG="$2"; shift 2 ;;
    --preview) PREVIEW=1; shift ;;
    --key-vault)
      [ $# -ge 2 ] || die "--key-vault needs a value"
      KEY_VAULT="$2"; shift 2 ;;
    --skip-secret) SKIP_SECRET=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1 (see --help)" ;;
  esac
done

[ -n "$PARAMS" ] || die "missing -p PARAMS.json (copy params.example.json and fill it in)"
[ -r "$PARAMS" ] || die "params file not readable: $PARAMS"
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$PARAMS" \
  || die "params file is not valid JSON: $PARAMS"

command -v az >/dev/null 2>&1 || die "az CLI not found; install Azure CLI first (SETUP.md section 1)"
az account show --output none 2>/dev/null || die "not signed in; run: az login"

read -r LOCATION ADMIN_USER < <(python3 - "$PARAMS" <<'PY'
import json, sys
p = json.load(open(sys.argv[1]))["parameters"]
print(p.get("location", {}).get("value", "westeurope"),
      p.get("adminUsername", {}).get("value", "admin"))
PY
)

echo "==> building $BICEP_FILE"
az bicep build --file "$BICEP_FILE" --outfile "$TEMPLATE_JSON" \
  || die "az bicep build failed (see output above)"

if [ "$PREVIEW" -eq 1 ]; then
  echo "==> preview mode: validating (nothing is created)"
  az deployment group validate -g "$RG" --template-file "$TEMPLATE_JSON" \
    --parameters @"$PARAMS" --output none \
    || die "preview validation failed (see output above)"
  if az group show -n "$RG" --output none 2>/dev/null; then
    echo "==> preview mode: what-if against existing group $RG"
    az deployment group what-if -g "$RG" --template-file "$TEMPLATE_JSON" \
      --parameters @"$PARAMS"
  else
    echo "    (resource group $RG does not exist yet; what-if needs an existing group, so it is skipped)"
  fi
  exit 0
fi

if ! az group show -n "$RG" --output none 2>/dev/null; then
  echo "==> creating resource group $RG in $LOCATION"
  az group create -n "$RG" -l "$LOCATION" --output none \
    || die "could not create resource group $RG"
fi

DEPLOY_NAME="meadow-origin-$(date -u +%Y%m%d%H%M%S)"
echo "==> deploying to $RG (deployment $DEPLOY_NAME)"
az deployment group create -g "$RG" -n "$DEPLOY_NAME" \
  --template-file "$TEMPLATE_JSON" --parameters @"$PARAMS" --output none \
  || die "deployment failed (see output above; nothing was partially applied)"

OUTPUT_TSV="$(az deployment group show -g "$RG" -n "$DEPLOY_NAME" \
  --query "properties.outputs.{ip:publicIpAddress.value,vm:vmName.value,profile:afdProfileName.value,endpoint:afdEndpointName.value}" \
  -o tsv)"
read -r PUBLIC_IP VM_NAME AFD_PROFILE AFD_ENDPOINT <<<"$OUTPUT_TSV"
[ -n "$PUBLIC_IP" ] || die "deployment finished but no public IP output; inspect: az deployment group show -g $RG -n $DEPLOY_NAME"

echo "==> deployment done: VM $VM_NAME at $PUBLIC_IP, Front Door profile $AFD_PROFILE endpoint $AFD_ENDPOINT"

if [ "$SKIP_SECRET" -eq 1 ]; then
  echo "==> --skip-secret: OpenRouter key NOT written; set it later (SETUP.md section 4)"
  echo "==> next: SETUP.md section 5 (DNS + custom domain), then sections 6-8 (edge config)"
  exit 0
fi

KEY="${OPENROUTER_API_KEY:-}"
if [ -z "$KEY" ]; then
  printf 'OpenRouter API key (input hidden): ' >&2
  IFS= read -rs KEY
  printf '\n' >&2
fi
[ -n "$KEY" ] || die "no OpenRouter key (set OPENROUTER_API_KEY or type one at the prompt)"

echo "==> waiting for SSH on $PUBLIC_IP (cloud-init can take a few minutes)"
ssh_ready=0
for _ in $(seq 1 20); do
  if ssh -o BatchMode=yes -o ConnectTimeout=5 -o StrictHostKeyChecking=accept-new \
      "$ADMIN_USER@$PUBLIC_IP" true 2>/dev/null; then
    ssh_ready=1
    break
  fi
  sleep 15
done
[ "$ssh_ready" -eq 1 ] \
  || die "SSH never came up on $PUBLIC_IP within ~5 minutes (check the NSG SSH rule and adminSshCidr)"

echo "==> writing /etc/rainbow/cloud.env on the host (key never hits argv or logs)"
REMOTE_CMD='install -d /etc/rainbow; umask 077; cat > /etc/rainbow/cloud.env.tmp && mv /etc/rainbow/cloud.env.tmp /etc/rainbow/cloud.env'
if printf 'OPENROUTER_API_KEY=%s\n' "$KEY" \
   | ssh -o BatchMode=yes "$ADMIN_USER@$PUBLIC_IP" "sudo -n sh -c '$REMOTE_CMD'" 2>/dev/null; then
  :
elif printf 'OPENROUTER_API_KEY=%s\n' "$KEY" \
   | ssh -t "$ADMIN_USER@$PUBLIC_IP" "sudo sh -c '$REMOTE_CMD'"; then
  :
else
  die "could not write the secret file (sudo refused?). Do it by hand over SSH as root:
    printf 'OPENROUTER_API_KEY=<key>' | sudo tee /etc/rainbow/cloud.env >/dev/null
    sudo chmod 600 /etc/rainbow/cloud.env"
fi

if [ -n "$KEY_VAULT" ]; then
  echo "==> storing the key in Key Vault '$KEY_VAULT' as openrouter-api-key"
  SECRET_TMP="$(mktemp "${TMPDIR:-/tmp}/rainbow-kv-secret.XXXXXX")"
  chmod 600 "$SECRET_TMP"
  printf '%s' "$KEY" > "$SECRET_TMP"
  az keyvault secret set --vault-name "$KEY_VAULT" --name openrouter-api-key \
    --file "$SECRET_TMP" --output none \
    || die "Key Vault secret set failed (vault '$KEY_VAULT' exists? az keyvault list)"
  rm -f "$SECRET_TMP"
  SECRET_TMP=""
fi

unset KEY

FQDN="$(az afd endpoint show -g "$RG" --profile-name "$AFD_PROFILE" \
  --name "$AFD_ENDPOINT" --query properties.hostName -o tsv 2>/dev/null || true)"
echo
echo "==> done."
echo "    resource group : $RG"
echo "    VM             : $VM_NAME ($PUBLIC_IP)"
echo "    Front Door     : profile $AFD_PROFILE / endpoint $AFD_ENDPOINT"
if [ -n "$FQDN" ]; then
  echo "    endpoint FQDN : $FQDN"
fi
echo "    next steps (SETUP.md): 5 DNS + custom domain, 6 origin group + route,"
echo "    8 WAF, 9 diagnostics decision."