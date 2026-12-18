#!/usr/bin/env bash
# MERCURY integration check.
#
# Validates the three integration surfaces together:
#   1. shared/api-schema.json self-consistency (OpenAPI 3.1 + ABI requirements present).
#   2. Contracts: forge build succeeds and the compiled ABIs expose the function and
#      event surface required by shared/api-schema.json (x-abi-requirements).
#   3. Backend API health at API_URL (default http://localhost:8787): /api/health,
#      /api/status, /api/agents and a WebSocket handshake probe against the schema.
#   4. Frontend production build (next build).
#
# Usage:
#   scripts/check_integration.sh [--skip-contracts] [--skip-api] [--skip-frontend] [--strict]
#
# Environment:
#   API_URL    Backend base URL (default http://localhost:8787).
#   FORGE_BIN  Forge binary (default: ~/.foundry/bin/forge, then forge on PATH).
#
# Exit code is 0 when every run step passed; failures and strict-mode violations
# exit non-zero. Warnings do not affect the exit code.
#
# By default, missing canonical fields that the pre-MERCURY backend skeleton does
# not serve yet (blockNumber, forgeAvailable, /api/agents) are warnings; --strict
# turns them into failures so this script can gate the final integration.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCHEMA="$REPO_ROOT/shared/api-schema.json"
CONTRACTS_DIR="$REPO_ROOT/contracts"
FRONTEND_DIR="$REPO_ROOT/frontend"

API_URL="${API_URL:-http://localhost:8787}"
FUJI_CHAIN_ID=43113

SKIP_CONTRACTS=0
SKIP_API=0
SKIP_FRONTEND=0
STRICT=0

PASS_COUNT=0
WARN_COUNT=0
FAIL_COUNT=0

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

log()   { printf '%s\n' "$*"; }
pass()  { PASS_COUNT=$((PASS_COUNT + 1));  printf '%s[PASS]%s %s\n' "$C_GREEN" "$C_RESET" "$*"; }
warn()  { WARN_COUNT=$((WARN_COUNT + 1));  printf '%s[WARN]%s %s\n' "$C_YELLOW" "$C_RESET" "$*"; }
fail()  { FAIL_COUNT=$((FAIL_COUNT + 1));  printf '%s[FAIL]%s %s\n' "$C_RED" "$C_RESET" "$*"; }
step()  { printf '\n%s==> %s%s\n' "$C_BOLD" "$*" "$C_RESET"; }

require_jq() {
  if ! command -v jq >/dev/null 2>&1; then
    fail "jq is required but not found on PATH"
    exit 1
  fi
}

# ---------------------------------------------------------------- schema check

check_schema() {
  step "Schema self-check: $SCHEMA"
  require_jq

  if [[ ! -f "$SCHEMA" ]]; then
    fail "missing $SCHEMA"
    return 1
  fi
  pass "schema file present"

  if jq -e '.openapi == "3.1.0"' "$SCHEMA" >/dev/null 2>&1; then
    pass "valid JSON with openapi 3.1.0"
  else
    fail "schema is not a valid OpenAPI 3.1.0 document"
  fi

  for contract in MercuryRegistry MercuryEscrow; do
    local fcount ecount
    fcount=$(jq --arg c "$contract" '[.["x-abi-requirements"][$c].functions[]] | length' "$SCHEMA")
    ecount=$(jq --arg c "$contract" '[.["x-abi-requirements"][$c].events[]] | length' "$SCHEMA")
    if [[ "$fcount" -gt 0 && "$ecount" -gt 0 ]]; then
      pass "x-abi-requirements.$contract: $fcount functions, $ecount events"
    else
      fail "x-abi-requirements.$contract is empty or missing"
    fi
  done
}

# -------------------------------------------------------------- contracts step

check_contracts() {
  step "Contracts: build and ABI surface check"
  require_jq

  local forge
  if [[ -n "${FORGE_BIN:-}" ]]; then
    forge="$FORGE_BIN"
  elif [[ -x "$HOME/.foundry/bin/forge" ]]; then
    forge="$HOME/.foundry/bin/forge"
  elif command -v forge >/dev/null 2>&1; then
    forge="forge"
  else
    fail "forge not found (set FORGE_BIN or install Foundry); run: curl -L https://foundry.paradigm.xyz | bash"
    return 1
  fi
  pass "using forge: $forge"

  local build_log
  build_log="$(mktemp)"
  if (cd "$CONTRACTS_DIR" && "$forge" build >"$build_log" 2>&1); then
    pass "forge build succeeded"
  else
    fail "forge build failed"
    tail -n 30 "$build_log"
    rm -f "$build_log"
    return 1
  fi
  rm -f "$build_log"

  local registry_abi="$CONTRACTS_DIR/out/MercuryRegistry.sol/MercuryRegistry.json"
  local escrow_abi="$CONTRACTS_DIR/out/MercuryEscrow.sol/MercuryEscrow.json"

  for abi in "$registry_abi" "$escrow_abi"; do
    if [[ ! -f "$abi" ]]; then
      fail "ABI artifact missing: $abi"
      return 1
    fi
    if jq -e '.abi | type == "array" and length > 0' "$abi" >/dev/null 2>&1; then
      pass "ABI parses: $abi"
    else
      fail "ABI is empty or malformed: $abi"
    fi
  done

  check_abi_surface "MercuryRegistry" "$registry_abi"
  check_abi_surface "MercuryEscrow" "$escrow_abi"
}

check_abi_surface() {
  local contract="$1" abi_file="$2" kind missing
  local -a problems=()

  for kind in functions events; do
    local expected_file actual_file
    expected_file="$(mktemp)"; actual_file="$(mktemp)"
    jq -r --arg c "$contract" ".[\"x-abi-requirements\"][\$c].${kind}[]" "$SCHEMA" | sort >"$expected_file"
    jq -r ".abi[] | select(.type == \"${kind%?}\") | .name" "$abi_file" | sort -u >"$actual_file"
    missing="$(comm -23 "$expected_file" "$actual_file")"
    if [[ -n "$missing" ]]; then
      problems+=("missing ${kind} in $contract:")
      while IFS= read -r name; do
        problems+=("    - $name")
      done <<<"$missing"
    fi
    rm -f "$expected_file" "$actual_file"
  done

  if [[ ${#problems[@]} -eq 0 ]]; then
    pass "ABI surface matches x-abi-requirements for $contract"
  else
    fail "ABI surface mismatch for $contract"
    printf '%s\n' "${problems[@]}"
  fi
}

# ------------------------------------------------------------------- API step

check_api() {
  step "Backend API health: $API_URL"
  require_jq

  local body code
  if ! body=$(curl -sS --max-time 5 -w $'\n%{http_code}' "$API_URL/api/health" 2>/dev/null); then
    fail "GET /api/health: connection failed — is the backend running on $API_URL?"
    return 1
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"

  if [[ "$code" =~ ^2 ]]; then
    pass "GET /api/health: HTTP $code"
  else
    fail "GET /api/health: HTTP $code (expected 2xx)"
    return 1
  fi

  if ! jq -e '.ok == true' <<<"$body" >/dev/null 2>&1; then
    fail "GET /api/health: ok != true"
    return 1
  fi
  pass "GET /api/health: ok == true"

  local chain_id
  chain_id=$(jq -r '.chainId // empty' <<<"$body")
  if [[ -n "$chain_id" && "$chain_id" != "$FUJI_CHAIN_ID" ]]; then
    fail "GET /api/health: chainId $chain_id != $FUJI_CHAIN_ID (Fuji)"
  elif [[ -z "$chain_id" ]]; then
    if [[ "$STRICT" -eq 1 ]]; then fail "GET /api/health: chainId missing (strict)"; else warn "GET /api/health: chainId missing (skeleton backend)"; fi
  else
    pass "GET /api/health: chainId $FUJI_CHAIN_ID"
  fi

  local field
  for field in blockNumber forgeAvailable; do
    if jq -e "has(\"$field\")" <<<"$body" >/dev/null 2>&1; then
      pass "GET /api/health: $field present"
    else
      if [[ "$STRICT" -eq 1 ]]; then fail "GET /api/health: $field missing (strict)"; else warn "GET /api/health: $field missing (chain-offline or skeleton backend)"; fi
    fi
  done

  check_api_endpoint "/api/status" "chainId"
  check_api_endpoint "/api/agents" "agents"
  check_ws_probe
}

check_api_endpoint() {
  local path="$1" key="$2" body code
  if ! body=$(curl -sS --max-time 5 -w $'\n%{http_code}' "$API_URL$path" 2>/dev/null); then
    warn "GET $path: connection failed"
    return 0
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"

  if [[ "$code" == "404" ]]; then
    if [[ "$STRICT" -eq 1 ]]; then fail "GET $path: 404 (strict)"; else warn "GET $path: 404 — endpoint not implemented yet (Track 1 pending)"; fi
    return 0
  fi
  if [[ ! "$code" =~ ^2 ]]; then
    warn "GET $path: HTTP $code"
    return 0
  fi
  if ! jq -e . <<<"$body" >/dev/null 2>&1; then
    warn "GET $path: response is not valid JSON"
    return 0
  fi
  pass "GET $path: HTTP $code"

  case "$key" in
    chainId)
      local chain_id
      chain_id=$(jq -r '.chainId // empty' <<<"$body")
      if [[ -n "$chain_id" && "$chain_id" != "$FUJI_CHAIN_ID" ]]; then
        fail "GET $path: chainId $chain_id != $FUJI_CHAIN_ID"
      fi
      ;;
    agents)
      if jq -e '.agents | type == "array"' <<<"$body" >/dev/null 2>&1; then
        pass "GET $path: agents is an array"
      else
        warn "GET $path: agents field missing or not an array (pre-MERCURY skeleton shape)"
      fi
      ;;
  esac
}

check_ws_probe() {
  local ws_url code
  ws_url="${API_URL/http:/ws:}"
  ws_url="${ws_url/https:/wss:}"
  code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 5 \
    -H 'Connection: Upgrade' -H 'Upgrade: websocket' \
    -H 'Sec-WebSocket-Version: 13' \
    -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' \
    "$ws_url/ws/missions/probe" 2>/dev/null || true)
  code="${code:-000}"

  case "$code" in
    101) pass "WS probe $ws_url/ws/missions/probe: 101 Switching Protocols" ;;
    404) if [[ "$STRICT" -eq 1 ]]; then fail "WS probe: 404 (strict)"; else warn "WS probe: 404 — WebSocket endpoint not implemented yet (Track 1 pending)"; fi ;;
    *)   warn "WS probe: HTTP $code (backend down or WS not supported)" ;;
  esac
}

# -------------------------------------------------------------- frontend step

check_frontend() {
  step "Frontend build: $FRONTEND_DIR"

  if [[ ! -f "$FRONTEND_DIR/package.json" ]]; then
    fail "frontend/package.json missing"
    return 1
  fi
  pass "frontend/package.json present"

  for tool in node npm; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      fail "$tool not found on PATH"
      return 1
    fi
  done
  pass "node $(node --version), npm $(npm --version)"

  if [[ ! -d "$FRONTEND_DIR/node_modules" ]]; then
    fail "frontend/node_modules missing — run 'npm install' in frontend/ first"
    return 1
  fi
  pass "frontend/node_modules present"

  local build_log
  build_log="$(mktemp)"
  if (cd "$FRONTEND_DIR" && npm run build >"$build_log" 2>&1); then
    pass "npm run build succeeded"
  else
    fail "npm run build failed"
    tail -n 40 "$build_log"
    rm -f "$build_log"
    return 1
  fi
  rm -f "$build_log"
}

# ----------------------------------------------------------------------- main

while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-contracts) SKIP_CONTRACTS=1 ;;
    --skip-api)       SKIP_API=1 ;;
    --skip-frontend)  SKIP_FRONTEND=1 ;;
    --strict)         STRICT=1 ;;
    -h|--help)        usage; exit 0 ;;
    *) log "unknown option: $1"; usage; exit 2 ;;
  esac
  shift
done

log "${C_BOLD}MERCURY integration check${C_RESET}"
log "repo: $REPO_ROOT"
log "api:  $API_URL"
log "strict: $([ "$STRICT" -eq 1 ] && echo yes || echo no)"

check_schema

if [[ "$SKIP_CONTRACTS" -eq 1 ]]; then warn "contracts check skipped (--skip-contracts)"; else check_contracts; fi
if [[ "$SKIP_API" -eq 1 ]]; then warn "API check skipped (--skip-api)"; else check_api; fi
if [[ "$SKIP_FRONTEND" -eq 1 ]]; then warn "frontend build skipped (--skip-frontend)"; else check_frontend; fi

step "Summary"
log "passed: $PASS_COUNT, warnings: $WARN_COUNT, failures: $FAIL_COUNT"
if [[ "$FAIL_COUNT" -gt 0 ]]; then
  log "${C_RED}Integration check FAILED${C_RESET}"
  exit 1
fi
log "${C_GREEN}Integration check passed${C_RESET}"
exit 0
