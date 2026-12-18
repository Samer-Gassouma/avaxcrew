#!/usr/bin/env bash
# MERCURY Fuji wallet funding check.
#
# Queries Avalanche Fuji (chain id 43113) via JSON-RPC for the AVAX balance of the
# four MERCURY protocol wallets and reports whether the deployment can be broadcast.
#
# Usage:
#   scripts/fuji_check.sh
#
# Environment:
#   FUJI_RPC_URL        Fuji C-Chain RPC (default https://api.avax-test.network/ext/bc/C/rpc)
#   BUYER_ADDRESS       deployer / buyer wallet      (default 0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8)
#   RESEARCHER_ADDRESS  specialist 1                 (default 0x593E9e246277a413CaD5A1fc4cD87391604461aB)
#   DEVELOPER_ADDRESS   specialist 2                 (default 0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7)
#   VERIFIER_ADDRESS    independent verifier         (default 0x375D6b9161C1Cd82129d2AE989a162E4B7084809)
#
# Exit code 0 when every wallet is funded (the deploy command is printed),
# 1 otherwise (unfunded wallets or RPC failure).
#
# The balances are advisory minimums for a full MERCURY demo run; only a
# non-zero balance is required to consider a wallet funded.

set -euo pipefail

FUJI_RPC_URL="${FUJI_RPC_URL:-https://api.avax-test.network/ext/bc/C/rpc}"
FAUCET_URL="https://go.team1.network/faucet"
EXPLORER_ADDR="https://testnet.snowtrace.io/address"

BUYER_ADDRESS="${BUYER_ADDRESS:-0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8}"
RESEARCHER_ADDRESS="${RESEARCHER_ADDRESS:-0x593E9e246277a413CaD5A1fc4cD87391604461aB}"
DEVELOPER_ADDRESS="${DEVELOPER_ADDRESS:-0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7}"
VERIFIER_ADDRESS="${VERIFIER_ADDRESS:-0x375D6b9161C1Cd82129d2AE989a162E4B7084809}"

# Advisory minimum balances in wei (deployment gas is ~7.2M gas total, see
# contracts/deploy_fuji.sh --simulate; the buyer also funds mission budgets).
BUYER_MIN_WEI=200000000000000000        # 0.2 AVAX
AGENT_MIN_WEI=10000000000000000         # 0.01 AVAX

FUNDED_COUNT=0
UNFUNDED=()
LOW=()

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

rpc_call() {
  curl -sS --max-time 20 \
    -H 'Content-Type: application/json' \
    -d "$1" \
    "$FUJI_RPC_URL" 2>/dev/null || true
}

# Prints the "result" hex value of a JSON-RPC response, or nothing on failure.
rpc_result_hex() {
  local resp
  resp="$(rpc_call "$1")"
  if [[ -z "$resp" ]]; then
    return 1
  fi
  if grep -q '"error"' <<<"$resp"; then
    echo "rpc error: $resp" >&2
    return 1
  fi
  sed -nE 's/.*"result"[[:space:]]*:[[:space:]]*"(0x[0-9a-fA-F]+)".*/\1/p' <<<"$resp"
}

# classify <wei-hex> <min-wei-decimal> -> "balance<TAB>status"
# status is EMPTY (0), LOW (below the advisory minimum) or OK.
classify() {
  python3 - "$1" "$2" <<'PY'
import sys
wei = int(sys.argv[1], 16)
min_wei = int(sys.argv[2], 10)
whole, frac = divmod(wei, 10**18)
avax = f"{whole}.{frac:018d}".rstrip("0").rstrip(".")
if not avax:
    avax = "0"
if wei == 0:
    status = "EMPTY"
elif wei < min_wei:
    status = "LOW"
else:
    status = "OK"
print(f"{avax}\t{status}")
PY
}

check_wallet() {
  local label="$1" addr="$2" min_wei="$3" hex out avax status
  if ! hex="$(rpc_result_hex "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"eth_getBalance\",\"params\":[\"$addr\",\"latest\"]}")"; then
    printf '%-30s %-42s %-14s %s\n' "$label" "$addr" "-" "${C_RED}RPC FAIL${C_RESET}"
    UNFUNDED+=("$label|$addr")
    return
  fi
  out="$(classify "$hex" "$min_wei")"
  avax="${out%%$'\t'*}"
  status="${out#*$'\t'}"
  case "$status" in
    OK)
      printf '%-30s %-42s %-14s %sOK%s\n' "$label" "$addr" "$avax" "$C_GREEN" "$C_RESET"
      FUNDED_COUNT=$((FUNDED_COUNT + 1))
      ;;
    LOW)
      printf '%-30s %-42s %-14s %sLOW — funded but below the suggested minimum%s\n' "$label" "$addr" "$avax" "$C_YELLOW" "$C_RESET"
      FUNDED_COUNT=$((FUNDED_COUNT + 1))
      LOW+=("$label|$addr")
      ;;
    EMPTY)
      printf '%-30s %-42s %-14s %sEMPTY%s\n' "$label" "$addr" "$avax" "$C_RED" "$C_RESET"
      UNFUNDED+=("$label|$addr")
      ;;
  esac
}

if ! command -v python3 >/dev/null 2>&1; then
  echo "python3 is required but not found on PATH" >&2
  exit 1
fi

echo "${C_BOLD}MERCURY Fuji wallet check${C_RESET}"
echo "rpc:   $FUJI_RPC_URL"
echo "explorer: $EXPLORER_ADDR/<address>"

# Confirm we are talking to Fuji before reporting balances.
chain_hex="$(rpc_result_hex '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}')" || {
  echo "${C_RED}Cannot reach the Fuji RPC at $FUJI_RPC_URL${C_RESET}" >&2
  exit 1
}
if [[ "${chain_hex,,}" != "0xa869" ]]; then
  echo "${C_RED}Unexpected chain id $chain_hex (expected 0xa869 = 43113 Fuji)${C_RESET}" >&2
  exit 1
fi
echo "chain: 43113 (Fuji C-Chain)"

echo
printf '%-30s %-42s %-14s %s\n' "Role" "Address" "Balance (AVAX)" "Status"
printf '%-30s %-42s %-14s %s\n' "----" "-------" "-------------" "------"
check_wallet "Buyer / Orchestrator (deployer)" "$BUYER_ADDRESS" "$BUYER_MIN_WEI"
check_wallet "Auditor / Researcher" "$RESEARCHER_ADDRESS" "$AGENT_MIN_WEI"
check_wallet "Developer / Patcher" "$DEVELOPER_ADDRESS" "$AGENT_MIN_WEI"
check_wallet "Independent Verifier" "$VERIFIER_ADDRESS" "$AGENT_MIN_WEI"

echo
echo "${C_BOLD}Summary: $FUNDED_COUNT/4 wallets funded${C_RESET}"

if [[ ${#LOW[@]} -gt 0 ]]; then
  echo "${C_YELLOW}Warnings:${C_RESET}"
  for entry in "${LOW[@]}"; do
    label="${entry%%|*}"; addr="${entry#*|}"
    echo "  - $label has a small balance; the suggested minimum is for a full demo run."
    echo "    $EXPLORER_ADDR/$addr"
  done
fi

if [[ ${#UNFUNDED[@]} -gt 0 ]]; then
  echo "${C_RED}Not ready — these wallets need Fuji AVAX:${C_RESET}"
  for entry in "${UNFUNDED[@]}"; do
    label="${entry%%|*}"; addr="${entry#*|}"
    echo "  - $label: $addr"
    echo "    $EXPLORER_ADDR/$addr"
  done
  echo
  echo "Faucet: $FAUCET_URL   (alternative: https://core.app/tools/testnet-faucet/)"
  echo "The buyer pays deployment gas and mission budgets; the other three pay their own"
  echo "transaction gas, so fund the buyer first, then researcher, developer and verifier."
  echo "Re-run this script after funding."
  exit 1
fi

echo "${C_GREEN}All four wallets funded — ready to deploy.${C_RESET}"
echo
echo "Deploy (broadcasts to Fuji):"
echo "${C_BOLD}  cd contracts && ./deploy_fuji.sh${C_RESET}"
echo
echo "Optional dry run first:"
echo "  cd contracts && ./deploy_fuji.sh --simulate"
echo
echo "After deployment, copy the printed MERCURY_REGISTRY_ADDRESS and"
echo "MERCURY_ESCROW_ADDRESS into backend/.env, then verify on Snowtrace:"
echo "  cd contracts && ./verify_fuji.sh"
exit 0
