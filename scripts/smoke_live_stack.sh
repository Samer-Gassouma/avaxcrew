#!/usr/bin/env bash
# MERCURY live stack smoke test.
#
# Verifies the deployed MERCURY stack and prints a judge-ready
# PASS/FAIL summary:
#   1. GET  FRONTEND_URL            frontend responds HTTP 200
#   2. GET  $BACKEND_URL/health     chain_id=43113 (Fuji), contracts_configured=true
#   3. GET  $BACKEND_URL/api/agents registered specialist roster (agents array)
#   4. GET  $BACKEND_URL/api/missions mission list (missions array)
#
# Usage:
#   scripts/smoke_live_stack.sh [BACKEND_URL] [FRONTEND_URL]
#
# Arguments:
#   $1  Backend base URL (default: https://nuclear-joke-footwear-optimum.trycloudflare.com)
#   $2  Frontend URL (default: https://nuclear-joke-footwear-optimum.trycloudflare.com)
# Options:
#   --backend-url <url>   override the backend base URL
#   --frontend-url <url>  override the frontend URL
#   -h, --help           show this help
#
# Environment:
#   BACKEND_URL (or legacy API_URL)  Backend base URL
#   FRONTEND_URL                    Frontend URL
#   COLD_START_RETRIES              /health connection retries (default 5)
#   COLD_START_WAIT                 Seconds between /health retries (default 5)
#
# Exit code 0: every check passed.
# Exit code 1: at least one check failed.

set -uo pipefail

BACKEND_URL="${BACKEND_URL:-${API_URL:-https://nuclear-joke-footwear-optimum.trycloudflare.com}}"
FRONTEND_URL="${FRONTEND_URL:-https://nuclear-joke-footwear-optimum.trycloudflare.com}"
COLD_START_RETRIES="${COLD_START_RETRIES:-5}"
COLD_START_WAIT="${COLD_START_WAIT:-5}"
FUJI_CHAIN_ID="43113"

POSITIONAL=()

usage() {
  cat <<'EOF'
MERCURY live stack smoke test.

Usage:
  scripts/smoke_live_stack.sh [BACKEND_URL] [FRONTEND_URL]

Arguments:
  $1  Backend base URL (default: https://nuclear-joke-footwear-optimum.trycloudflare.com)
  $2  Frontend URL (default: https://nuclear-joke-footwear-optimum.trycloudflare.com)

Options:
  --backend-url <url>   override the backend base URL
  --frontend-url <url>  override the frontend URL
  -h, --help           show this help

Environment:
  BACKEND_URL (or API_URL)  Backend base URL
  FRONTEND_URL              Frontend URL
  COLD_START_RETRIES       /health connection retries (default 5)
  COLD_START_WAIT          Seconds between /health retries (default 5)

Exit code 0: every check passed.
Exit code 1: at least one check failed.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --backend-url)
      if [[ $# -lt 2 ]]; then
        echo "error: --backend-url requires a value" >&2
        exit 2
      fi
      BACKEND_URL="$2"
      shift 2
      ;;
    --backend-url=*)
      BACKEND_URL="${1#*=}"
      shift
      ;;
    --frontend-url)
      if [[ $# -lt 2 ]]; then
        echo "error: --frontend-url requires a value" >&2
        exit 2
      fi
      FRONTEND_URL="$2"
      shift 2
      ;;
    --frontend-url=*)
      FRONTEND_URL="${1#*=}"
      shift
      ;;
    -*)
      echo "unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      POSITIONAL+=("$1")
      shift
      ;;
  esac
done

if [[ ${#POSITIONAL[@]} -gt 2 ]]; then
  echo "error: too many arguments (expected at most [BACKEND_URL] [FRONTEND_URL])" >&2
  usage >&2
  exit 2
fi
if [[ ${#POSITIONAL[@]} -ge 1 ]]; then
  BACKEND_URL="${POSITIONAL[0]}"
fi
if [[ ${#POSITIONAL[@]} -ge 2 ]]; then
  FRONTEND_URL="${POSITIONAL[1]}"
fi

# ---------------------------------------------------------------- output helpers

FRONTEND_CODE="000" FRONTEND_STATUS="FAIL"
HEALTH_STATUS="FAIL"  HEALTH_DETAIL="-"
AGENTS_STATUS="FAIL"  AGENTS_DETAIL="-"
MISSIONS_STATUS="FAIL" MISSIONS_DETAIL="-"

PASS_COUNT=0
FAIL_COUNT=0

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

log()   { printf '%s\n' "$*"; }
pass()  { PASS_COUNT=$((PASS_COUNT + 1)); printf '%s[PASS]%s %s\n' "$C_GREEN" "$C_RESET" "$*"; }
warn()  { printf '%s[WARN]%s %s\n' "$C_YELLOW" "$C_RESET" "$*"; }
fail()  { FAIL_COUNT=$((FAIL_COUNT + 1)); printf '%s[FAIL]%s %s\n' "$C_RED" "$C_RESET" "$*"; }
step()  { printf '\n%s==> %s%s\n' "$C_BOLD" "$*" "$C_RESET"; }

# Tab-separated input -> aligned columns when `column` is available.
render_table() {
  if command -v column >/dev/null 2>&1; then
    column -t -s $'\t'
  else
    cat
  fi
}

require_tools() {
  local missing=0
  for tool in curl jq; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      fail "$tool is required but not found on PATH"
      missing=1
    fi
  done
  if [[ "$missing" -eq 1 ]]; then
    exit 1
  fi
}

# ---------------------------------------------------------------- API helpers

# fetch <path> -> sets RES_BODY and RES_CODE.
# Returns 0 when the HTTP exchange completed (any status), 1 on transport error.
fetch() {
  local path="$1"
  local args=(-sS --max-time 45 -w $'\n%{http_code}')
  if ! RES_BODY=$(curl "${args[@]}" "$BACKEND_URL$path" 2>/dev/null); then
    RES_BODY=""
    RES_CODE="000"
    return 1
  fi
  RES_CODE="${RES_BODY##*$'\n'}"
  RES_BODY="${RES_BODY%$'\n'*}"
  return 0
}

# ------------------------------------------------------------- frontend check

check_frontend() {
  step "Frontend: GET $FRONTEND_URL"

  local attempt code="000"
  for attempt in 1 2 3; do
    code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 30 "$FRONTEND_URL" 2>/dev/null || true)
    code="${code:-000}"
    if [[ "$code" == "200" ]]; then
      break
    fi
    if [[ "$attempt" -lt 3 ]]; then
      sleep 3
    fi
  done

  if [[ "$code" == "200" ]]; then
    FRONTEND_CODE="200"
    FRONTEND_STATUS="PASS"
    pass "frontend responds: HTTP 200"
  else
    FRONTEND_CODE="$code"
    fail "frontend responds: HTTP $code (expected 200)"
  fi
}

# ---------------------------------------------------------------- health check

check_health() {
  step "Backend health: GET $BACKEND_URL/health"

  RES_BODY="" RES_CODE="000"
  local attempt got=0
  for attempt in $(seq 1 "$COLD_START_RETRIES"); do
    if fetch /health; then
      got=1
      break
    fi
    if [[ "$attempt" -lt "$COLD_START_RETRIES" ]]; then
      warn "backend not ready yet (attempt $attempt/$COLD_START_RETRIES) - sleeping ${COLD_START_WAIT}s"
      sleep "$COLD_START_WAIT"
    fi
  done

  if [[ "$got" -ne 1 ]]; then
    fail "GET /health: connection failed after $COLD_START_RETRIES attempt(s)"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    fail "GET /health: HTTP $RES_CODE (expected 2xx)"
    return 1
  fi
  if ! jq -e --argjson expected_chain "$FUJI_CHAIN_ID" \
      '(.chain_id == $expected_chain or (.chain_id | tostring) == ($expected_chain | tostring)) and
       (.contracts_configured == true) and
       ((has("ok") | not) or .ok == true)' \
      <<<"$RES_BODY" >/dev/null 2>&1; then
    local detail
    detail=$(jq -c '{ok, chain_id, contracts_configured}' <<<"$RES_BODY" 2>/dev/null || echo "malformed JSON")
    fail "GET /health: expected chain_id=$FUJI_CHAIN_ID, contracts_configured=true (ok must be true if present) (got: $detail)"
    return 1
  fi

  local chain block
  chain=$(jq -r '.chain_id // "n/a"' <<<"$RES_BODY")
  block=$(jq -r '.blockNumber // "n/a"' <<<"$RES_BODY")
  HEALTH_STATUS="PASS"
  HEALTH_DETAIL="HTTP $RES_CODE, chain_id=$chain, block=$block, contracts_configured=true"
  pass "GET /health: $HEALTH_DETAIL"
}

# ---------------------------------------------------------------- agent roster

check_agents() {
  step "Registered agents: GET $BACKEND_URL/api/agents"

  if ! fetch /api/agents; then
    fail "GET /api/agents: connection failed"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    fail "GET /api/agents: HTTP $RES_CODE"
    return 1
  fi
  if ! jq -e '.agents | type == "array"' <<<"$RES_BODY" >/dev/null 2>&1; then
    fail "GET /api/agents: agents array missing or malformed"
    return 1
  fi

  local n
  n=$(jq '.agents | length' <<<"$RES_BODY")
  AGENTS_STATUS="PASS"
  AGENTS_DETAIL="HTTP $RES_CODE, $n agent(s)"
  pass "GET /api/agents: $AGENTS_DETAIL"
  if [[ "$n" -eq 0 ]]; then
    warn "GET /api/agents: roster is empty"
  fi
}

# ------------------------------------------------------------- missions list

check_missions() {
  step "Missions: GET $BACKEND_URL/api/missions"

  if ! fetch /api/missions; then
    fail "GET /api/missions: connection failed"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    fail "GET /api/missions: HTTP $RES_CODE"
    return 1
  fi
  if ! jq -e '.missions | type == "array"' <<<"$RES_BODY" >/dev/null 2>&1; then
    fail "GET /api/missions: missions array missing or malformed"
    return 1
  fi

  local n
  n=$(jq '.missions | length' <<<"$RES_BODY")
  MISSIONS_STATUS="PASS"
  MISSIONS_DETAIL="HTTP $RES_CODE, $n mission(s)"
  pass "GET /api/missions: $MISSIONS_DETAIL"
  if [[ "$n" -eq 0 ]]; then
    warn "GET /api/missions: no missions recorded"
  fi
}

# ------------------------------------------------------- verdict summary table

print_summary() {
  step "Verification summary"
  {
    printf 'CHECK\tSTATUS\tDETAIL\n'
    printf 'frontend\t%s\tHTTP %s\n' "$FRONTEND_STATUS" "$FRONTEND_CODE"
    printf 'backend /health\t%s\t%s\n' "$HEALTH_STATUS" "$HEALTH_DETAIL"
    printf 'backend /api/agents\t%s\t%s\n' "$AGENTS_STATUS" "$AGENTS_DETAIL"
    printf 'backend /api/missions\t%s\t%s\n' "$MISSIONS_STATUS" "$MISSIONS_DETAIL"
  } | render_table

  log ""
  log "checks: $((PASS_COUNT + FAIL_COUNT)) (passed: $PASS_COUNT, failed: $FAIL_COUNT)"
}

# ----------------------------------------------------------------------- main

main() {
  require_tools

  log "${C_BOLD}MERCURY live stack smoke test${C_RESET}"
  log "backend: $BACKEND_URL"
  log "frontend: $FRONTEND_URL"

  check_frontend
  check_health
  check_agents
  check_missions
  print_summary

  if [[ "$FAIL_COUNT" -eq 0 ]]; then
    log ""
    log "${C_GREEN}LIVE STACK SMOKE: PASS${C_RESET}"
    exit 0
  else
    log ""
    log "${C_RED}LIVE STACK SMOKE: FAIL${C_RESET}"
    exit 1
  fi
}

main "$@"
