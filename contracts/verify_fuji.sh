#!/usr/bin/env bash
# MERCURY Snowtrace verification for the Fuji deployment.
#
# Submits source verification for the deployed MercuryRegistry and MercuryEscrow
# to the Fuji explorer API (Snowtrace / Routescan) and prints the explorer code
# links. Run it after ./deploy_fuji.sh has broadcast and the addresses have been
# recorded in backend/.env.
#
# Usage:
#   cd contracts && ./verify_fuji.sh
#   cd contracts && ./verify_fuji.sh <REGISTRY_ADDRESS> <ESCROW_ADDRESS>
#
# Addresses are resolved in order: CLI arguments, backend/.env
# (MERCURY_REGISTRY_ADDRESS, MERCURY_ESCROW_ADDRESS), then deploy_fuji.log.
#
# Environment:
#   FORGE_BIN / CAST_BIN  binary overrides (default: ~/.foundry/bin, then PATH)
#   FUJI_RPC_URL          RPC used for the onchain code sanity check
#   SNOWTRACE_API_KEY     explorer API key; defaults to "verifyContract", which the
#                         Routescan Fuji endpoint accepts for testnet submissions
#                         (see foundry.toml [etherscan])
#
# Compiler settings (solc 0.8.24, optimizer on, 200 runs) are taken from
# foundry.toml. Exit code 0 when both contracts are verified, 1 otherwise.

set -euo pipefail

cd "$(dirname "$0")"

FUJI_RPC_URL="${FUJI_RPC_URL:-https://api.avax-test.network/ext/bc/C/rpc}"
VERIFIER_URL="${SNOWTRACE_VERIFIER_URL:-https://api.routescan.io/v2/network/testnet/evm/43113/etherscan}"
SNOWTRACE_API_KEY="${SNOWTRACE_API_KEY:-verifyContract}"
EXPLORER_ADDR="https://testnet.snowtrace.io/address"
ENV_FILE="../backend/.env"

usage() {
  sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'
}

for bin in forge cast; do
  var="${bin^^}_BIN"   # FORGE_BIN / CAST_BIN
  if [[ -n "${!var:-}" ]]; then
    declare "$bin=${!var}"
  elif [[ -x "$HOME/.foundry/bin/$bin" ]]; then
    declare "$bin=$HOME/.foundry/bin/$bin"
  elif command -v "$bin" >/dev/null 2>&1; then
    declare "$bin=$bin"
  else
    echo "$bin not found (set ${var} or install Foundry)" >&2
    exit 1
  fi
done

# ------------------------------------------------ resolve deployed addresses

REGISTRY=""
ESCROW=""
if [[ $# -eq 2 ]]; then
  REGISTRY="$1"
  ESCROW="$2"
elif [[ $# -eq 0 ]]; then
  if [[ -f "$ENV_FILE" ]]; then
    set -a
    # shellcheck disable=SC1090
    source "$ENV_FILE"
    set +a
    REGISTRY="${MERCURY_REGISTRY_ADDRESS:-}"
    ESCROW="${MERCURY_ESCROW_ADDRESS:-}"
  fi
  if [[ -z "$REGISTRY" && -f deploy_fuji.log ]]; then
    REGISTRY="$(sed -nE 's/.*MERCURY_REGISTRY_ADDRESS=[[:space:]]*(0x[0-9a-fA-F]+).*/\1/p' deploy_fuji.log | head -n1)"
    ESCROW="$(sed -nE 's/.*MERCURY_ESCROW_ADDRESS=[[:space:]]*(0x[0-9a-fA-F]+).*/\1/p' deploy_fuji.log | head -n1)"
  fi
else
  usage
  exit 2
fi

if [[ -z "$REGISTRY" || -z "$ESCROW" ]]; then
  echo "Cannot resolve the deployed addresses." >&2
  echo "Run ./deploy_fuji.sh first (it records addresses in backend/.env and deploy_fuji.log)," >&2
  echo "or pass them explicitly: ./verify_fuji.sh <REGISTRY_ADDRESS> <ESCROW_ADDRESS>" >&2
  exit 1
fi

# ------------------------------------------- sanity check: code exists on Fuji

code_at() {
  local code
  code="$("$cast" code "$1" --rpc-url "$FUJI_RPC_URL" 2>/dev/null || true)"
  [[ -n "$code" && "$code" != "0x" ]]
}

echo "Verifying MERCURY contracts on Fuji (chain 43113)"
echo "registry: $REGISTRY"
echo "escrow:   $ESCROW"
echo "explorer API: $VERIFIER_URL"
echo

if ! code_at "$REGISTRY"; then
  echo "FAILED: no contract code at $REGISTRY on $FUJI_RPC_URL — wrong network or address?" >&2
  exit 1
fi
if ! code_at "$ESCROW"; then
  echo "FAILED: no contract code at $ESCROW on $FUJI_RPC_URL — wrong network or address?" >&2
  exit 1
fi
echo "Both addresses hold deployed code on Fuji."
echo

# -------------------------------------------------------- submit verification

FAILED=0

verify_contract() {
  local addr="$1" contract="$2" label="$3" args="${4:-}" log rc=0
  local -a cmd=("$forge" verify-contract "$addr" "$contract" \
    --chain 43113 \
    --verifier etherscan \
    --verifier-url "$VERIFIER_URL" \
    --etherscan-api-key "$SNOWTRACE_API_KEY")
  if [[ -n "$args" ]]; then
    cmd+=(--constructor-args "$args")
  fi

  log="$(mktemp)"
  echo "Verifying $label at $addr ..."
  if ! "${cmd[@]}" >"$log" 2>&1; then
    rc=$?
  fi
  cat "$log"

  if [[ "$rc" -eq 0 ]] || grep -qiE 'already (been )?verified' "$log"; then
    echo "OK: $EXPLORER_ADDR/$addr#code"
  else
    echo "FAILED: $label verification returned exit code $rc (see output above)" >&2
    FAILED=1
  fi
  rm -f "$log"
  echo
}

# MercuryRegistry has no constructor arguments.
verify_contract "$REGISTRY" "src/MercuryRegistry.sol:MercuryRegistry" "MercuryRegistry"

# MercuryEscrow: constructor(address registryAddress)
ESCROW_ARGS="$("$cast" abi-encode "constructor(address)" "$REGISTRY")"
verify_contract "$ESCROW" "src/MercuryEscrow.sol:MercuryEscrow" "MercuryEscrow" "$ESCROW_ARGS"

if [[ "$FAILED" -ne 0 ]]; then
  echo "Verification finished with failures." >&2
  exit 1
fi
echo "Verification complete."
echo "  Registry: $EXPLORER_ADDR/$REGISTRY#code"
echo "  Escrow:   $EXPLORER_ADDR/$ESCROW#code"
exit 0
