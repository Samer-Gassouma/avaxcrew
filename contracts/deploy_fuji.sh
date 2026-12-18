#!/usr/bin/env bash
# Deploys the MERCURY protocol suite (MercuryRegistry, MercuryEscrow, demo audit targets)
# to Avalanche Fuji (chain id 43113) and registers the four default agents.
#
# Usage:  cd contracts && ./deploy_fuji.sh            (broadcasts)
#         cd contracts && ./deploy_fuji.sh --simulate (dry run, no broadcast)
#
# Reads backend/.env: BUYER_PRIVATE_KEY, RESEARCHER_ADDRESS, DEVELOPER_ADDRESS, VERIFIER_ADDRESS.
# The buyer wallet needs Fuji AVAX first (https://go.team1.network/faucet).
set -euo pipefail

case "$#:${1:-}" in
  0:|1:--simulate) ;;
  *) echo "Usage: $0 [--simulate]" >&2; exit 2 ;;
esac
umask 077

cd "$(dirname "$0")"
ENV_FILE="../backend/.env"
if [[ ! -f "$ENV_FILE" ]]; then
  echo "Missing $ENV_FILE" >&2
  exit 1
fi
set -a
# shellcheck disable=SC1090
source "$ENV_FILE"
set +a

FUJI_RPC_URL="${FUJI_RPC_URL:-https://api.avax-test.network/ext/bc/C/rpc}"
FORGE="$(command -v forge || echo "$HOME/.foundry/bin/forge")"

BROADCAST="--broadcast"
if [[ "${1:-}" == "--simulate" ]]; then
  BROADCAST=""
fi

echo "Deploying MERCURY to Fuji"
"$FORGE" script script/DeployMercury.s.sol:DeployMercury \
  --chain 43113 \
  --rpc-url "$FUJI_RPC_URL" \
  $BROADCAST \
  -vvv | tee deploy_fuji.log

if [[ -n "$BROADCAST" ]]; then
  echo
  echo "Copy MERCURY_REGISTRY_ADDRESS and MERCURY_ESCROW_ADDRESS from the log above into backend/.env"
fi
