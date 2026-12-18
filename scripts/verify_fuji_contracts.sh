#!/usr/bin/env bash
# MERCURY Fuji RPC bytecode / transaction verifier.
#
# Verifies the four live MERCURY contracts on Avalanche Fuji (chain 43113) using
# read-only JSON-RPC calls to https://api.avax-test.network/ext/bc/C/rpc:
#   - eth_chainId               confirms the endpoint is Fuji (43113)
#   - eth_getCode               confirms non-empty bytecode and, when the Foundry
#                               build artifact exists, that the runtime bytecode
#                               matches the artifact (immutable slots masked)
#   - eth_getTransactionReceipt confirms the deployment transaction succeeded
#                               and created the expected contract address
#
# Contracts checked (from README.md / docs/ARCHITECTURE.md):
#   MercuryRegistry      registry
#   MercuryEscrow        escrow
#   AccessControlVault   Mode A audit target
#   AccountingPool       Mode A audit target
#
# Usage:
#   scripts/verify_fuji_contracts.sh
#
# Environment:
#   FUJI_RPC_URL                       Fuji C-Chain RPC (default
#                                      https://api.avax-test.network/ext/bc/C/rpc)
#   MERCURY_REGISTRY_ADDRESS           override registry address
#   MERCURY_ESCROW_ADDRESS             override escrow address
#   ACCESS_CONTROL_VAULT_ADDRESS       override AccessControlVault address
#   ACCOUNTING_POOL_ADDRESS            override AccountingPool address
#   MERCURY_REGISTRY_DEPLOY_TX         override registry deployment tx hash
#   MERCURY_ESCROW_DEPLOY_TX           override escrow deployment tx hash
#   ACCESS_CONTROL_VAULT_DEPLOY_TX     override vault deployment tx hash
#   ACCOUNTING_POOL_DEPLOY_TX          override pool deployment tx hash
#   ARTIFACTS_DIR                      Foundry artifacts dir (default contracts/out)
#
# This script makes no transactions and never reads or prints private keys.
# Exit code 0 when every contract passes, 1 otherwise.

set -euo pipefail

cd "$(dirname "$0")/.."

FUJI_RPC_URL="${FUJI_RPC_URL:-https://api.avax-test.network/ext/bc/C/rpc}"
FUJI_CHAIN_ID="43113"
EXPLORER_ADDR="https://testnet.snowtrace.io/address"
EXPLORER_TX="https://testnet.snowtrace.io/tx"
ARTIFACTS_DIR="${ARTIFACTS_DIR:-contracts/out}"

REGISTRY_ADDRESS="${MERCURY_REGISTRY_ADDRESS:-0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6}"
ESCROW_ADDRESS="${MERCURY_ESCROW_ADDRESS:-0xa40Eba23edafa19122d79A25C8b655D82d3AFA33}"
VAULT_ADDRESS="${ACCESS_CONTROL_VAULT_ADDRESS:-0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37}"
POOL_ADDRESS="${ACCOUNTING_POOL_ADDRESS:-0x6555962A703471eDc170a7b4537F4BCb2907c775}"

REGISTRY_DEPLOY_TX="${MERCURY_REGISTRY_DEPLOY_TX:-0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b}"
ESCROW_DEPLOY_TX="${MERCURY_ESCROW_DEPLOY_TX:-0xbbfcbcf6de51d8376b2fef5b774ff96161e75447abb2cf02dc1227c8d1671d9d}"
VAULT_DEPLOY_TX="${ACCESS_CONTROL_VAULT_DEPLOY_TX:-0xa5af958c728f5eb7a0d0d9ca779f905311ed6c5f48a2fce9eedfa4cce12fc53e}"
POOL_DEPLOY_TX="${ACCOUNTING_POOL_DEPLOY_TX:-0x783ba6129ec06b2ce863dc32442716fd9d31cbbe84c5456318eb387c192c49da}"

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_RED=$'\033[31m'; C_YELLOW=$'\033[33m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_RED=""; C_YELLOW=""; C_BOLD=""; C_RESET=""
fi

if ! command -v python3 >/dev/null 2>&1; then
  echo "python3 is required but not found on PATH" >&2
  exit 1
fi

rpc_raw() {
  curl -sS --max-time 20 \
    -H 'Content-Type: application/json' \
    -d "$1" \
    "$FUJI_RPC_URL" 2>/dev/null || true
}

# Extract a top-level JSON field from an RPC response (prints nothing on error).
json_get() {
  python3 -c 'import json,sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
if not isinstance(d, dict) or "result" not in d or d["result"] is None:
    sys.exit(0)
r = d["result"]
if isinstance(r, dict):
    print(json.dumps(r))
else:
    print(r)' 2>/dev/null || true
}

echo "${C_BOLD}MERCURY Fuji contract verifier${C_RESET}"
echo "rpc:       $FUJI_RPC_URL"
echo "explorer:  $EXPLORER_ADDR/<address>"

# ---------------------------------------------------------------- chain check

chain_resp="$(rpc_raw '{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}')"
chain_hex="$(printf '%s' "$chain_resp" | python3 -c 'import json,sys
try:
    d = json.load(sys.stdin)
    print(d.get("result", ""))
except Exception:
    print("")' 2>/dev/null || true)"
chain_id=""
if [[ "$chain_hex" =~ ^0x[0-9a-fA-F]+$ ]]; then
  chain_id="$((16#${chain_hex#0x}))"
fi
if [[ "$chain_id" != "$FUJI_CHAIN_ID" ]]; then
  echo "${C_RED}FAIL: eth_chainId returned '${chain_hex:-<no response>}' (expected 0xa869 = 43113 Fuji)${C_RESET}" >&2
  exit 1
fi
echo "chain:     $chain_id (Avalanche Fuji C-Chain via eth_chainId)"
echo

# ------------------------------------------------------- bytecode comparison

# argv[1] is live bytecode hex, argv[2] is artifact JSON path (or missing).
# Prints "MATCH <live>/<expected>" or "MISMATCH <detail>" or "NOARTIFACT".
compare_artifact() {
  local live="$1" artifact="$2"
  if [[ ! -f "$artifact" ]]; then
    echo "NOARTIFACT"
    return
  fi
  python3 - "$live" "$artifact" <<'PY'
import json
import sys

live = sys.argv[1].strip().lower()
try:
    art = json.load(open(sys.argv[2]))
    db = art["deployedBytecode"]
    expected = (db["object"] if isinstance(db, dict) else db).lower()
    immutables = (db.get("immutableReferences") or {}) if isinstance(db, dict) else {}
except Exception as exc:
    print(f"NOARTIFACT unreadable: {exc}")
    sys.exit(0)

if expected.startswith("0x"):
    expected = expected[2:]
if live.startswith("0x"):
    live = live[2:]

try:
    live_b = bytes.fromhex(live)
    exp_b = bytes.fromhex(expected)
except ValueError:
    print(f"MISMATCH non-hex bytecode live={len(live)//2}B expected={len(expected)//2}B")
    sys.exit(0)

if len(live_b) != len(exp_b):
    print(f"MISMATCH length live={len(live_b)}B expected={len(exp_b)}B")
    sys.exit(0)

masked = bytearray(len(exp_b))
for ref in immutables.values():
    for r in ref:
        start = int(r["start"])
        length = int(r["length"])
        for i in range(start, min(start + length, len(masked))):
            masked[i] = 1

for i, (a, b) in enumerate(zip(live_b, exp_b)):
    if masked[i]:
        continue
    if a != b:
        print(f"MISMATCH byte offset {i} live=0x{a:02x} expected=0x{b:02x}")
        sys.exit(0)

if immutables:
    print(f"MATCH {len(live_b)}B (immutables masked)")
else:
    print(f"MATCH {len(live_b)}B")
PY
}

PASS_COUNT=0
FAIL_COUNT=0

# Prints "OK <receipt-status>" or "FAIL <reason>".
check_receipt() {
  local tx="$1" expected_addr="${2,,}"
  if [[ -z "$tx" ]]; then
    echo "NO_TX"
    return
  fi
  local resp
  resp="$(rpc_raw "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"eth_getTransactionReceipt\",\"params\":[\"$tx\"]}")"
  python3 - "$expected_addr" "$resp" <<'PY'
import json
import sys

expected = sys.argv[1]
try:
    d = json.loads(sys.argv[2])
except Exception:
    print("FAIL no-json")
    sys.exit(0)
if "error" in d:
    print(f"FAIL rpc-error")
    sys.exit(0)
r = d.get("result")
if not isinstance(r, dict):
    print("FAIL no-receipt")
    sys.exit(0)
if str(r.get("status", "")).lower() != "0x1":
    print(f"FAIL status={r.get('status')}")
    sys.exit(0)
created = (r.get("contractAddress") or "").lower()
if created != expected:
    print(f"FAIL contractAddress={created or 'none'}")
    sys.exit(0)
print(f"OK status=0x1 block={int(r.get('blockNumber', '0x0'), 16)}")
PY
}

check_contract() {
  local label="$1" addr="$2" artifact="$3" tx="$4"
  local code_resp code code_bytes match rc_receipt status

  code_resp="$(rpc_raw "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"eth_getCode\",\"params\":[\"$addr\",\"latest\"]}")"
  code="$(printf '%s' "$code_resp" | json_get)"

  local code_ok=1
  if [[ -z "$code" || "$code" == "0x" ]]; then
    code_ok=0
    code_bytes=0
    match="MISMATCH no-code"
  else
    code_bytes=$(( (${#code} - 2) / 2 ))
    match="$(compare_artifact "$code" "$artifact")"
  fi

  local match_ok=1
  if [[ "$match" == MISMATCH* ]]; then
    match_ok=0
  fi

  rc_receipt="$(check_receipt "$tx" "$addr")"
  local receipt_ok=1
  if [[ "$rc_receipt" == FAIL* || "$rc_receipt" == NO_TX ]]; then
    receipt_ok=0
  fi

  local verdict="PASS"
  if [[ "$code_ok" -ne 1 || "$match_ok" -ne 1 || "$receipt_ok" -ne 1 ]]; then
    verdict="FAIL"
    FAIL_COUNT=$((FAIL_COUNT + 1))
  else
    PASS_COUNT=$((PASS_COUNT + 1))
  fi

  local match_cell="$match"
  if [[ "$match_cell" == NOARTIFACT ]]; then
    match_cell="N/A (no artifact)"
  fi
  local receipt_cell="$rc_receipt"
  if [[ "$receipt_cell" == OK* ]]; then
    receipt_cell="OK"
  fi

  local color="$C_GREEN"
  if [[ "$verdict" == "FAIL" ]]; then
    color="$C_RED"
  fi

  printf '%-20s %-42s %-8s %-34s %-14s %s%s%s\n' \
    "$label" "$addr" "$code_bytes" "$match_cell" "$receipt_cell" \
    "$color" "$verdict" "$C_RESET"
}

echo "${C_BOLD}Live Fuji contracts (from README.md / docs/ARCHITECTURE.md)${C_RESET}"
printf '%-20s %-42s %-8s %-34s %-14s %s\n' \
  "Contract" "Address" "Bytes" "Bytecode vs artifact" "Deploy receipt" "Result"
printf '%-20s %-42s %-8s %-34s %-14s %s\n' \
  "--------" "-------" "-----" "--------------------" "--------------" "------"

check_contract "MercuryRegistry" "$REGISTRY_ADDRESS" \
  "$ARTIFACTS_DIR/MercuryRegistry.sol/MercuryRegistry.json" "$REGISTRY_DEPLOY_TX"
check_contract "MercuryEscrow" "$ESCROW_ADDRESS" \
  "$ARTIFACTS_DIR/MercuryEscrow.sol/MercuryEscrow.json" "$ESCROW_DEPLOY_TX"
check_contract "AccessControlVault" "$VAULT_ADDRESS" \
  "$ARTIFACTS_DIR/DemoAuditTargets.sol/AccessControlVault.json" "$VAULT_DEPLOY_TX"
check_contract "AccountingPool" "$POOL_ADDRESS" \
  "$ARTIFACTS_DIR/DemoAuditTargets.sol/AccountingPool.json" "$POOL_DEPLOY_TX"

echo
echo "${C_BOLD}Explorer links${C_RESET}"
for row in \
  "MercuryRegistry|$REGISTRY_ADDRESS|$REGISTRY_DEPLOY_TX" \
  "MercuryEscrow|$ESCROW_ADDRESS|$ESCROW_DEPLOY_TX" \
  "AccessControlVault|$VAULT_ADDRESS|$VAULT_DEPLOY_TX" \
  "AccountingPool|$POOL_ADDRESS|$POOL_DEPLOY_TX"; do
  IFS='|' read -r label addr tx <<<"$row"
  echo "  $label: $EXPLORER_ADDR/$addr"
  if [[ -n "$tx" ]]; then
    echo "    deploy tx: $EXPLORER_TX/$tx"
  fi
done

echo
if [[ "$FAIL_COUNT" -eq 0 ]]; then
  echo "${C_GREEN}PASS: $PASS_COUNT/4 contracts verified on Fuji (chain $chain_id).${C_RESET}"
  exit 0
fi
echo "${C_RED}FAIL: $FAIL_COUNT/4 contracts failed verification on Fuji (chain $chain_id).${C_RESET}" >&2
exit 1
