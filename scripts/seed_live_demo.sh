#!/usr/bin/env bash
# MERCURY live demo seed.
#
# Bootstraps a judge-ready live demo against a running MERCURY backend:
#   1. GET  /api/health              backend + Avalanche Fuji liveness
#   2. GET  /api/agents              registered specialists (reputation order)
#   3. POST /api/missions            Mode A - Smart-Contract Invariant Audit & Auto-Patch
#                                    (benchmark target, default access-control-vault)
#   4. POST /api/missions            Mode B - Autonomous Startup Launch
#                                    (research three competitors, build the page, verify it)
#   5. Poll GET /api/missions/{id}   until both missions reach a terminal phase
#                                    (completed, refunded or error), printing phase and
#                                    task transitions as they happen.
#   6. Print the Snowtrace transaction ledger for each mission from
#      GET /api/missions/{id}/ledger, then the aggregate GET /api/ledger
#      when this backend build serves it.
#
# Usage:
#   scripts/seed_live_demo.sh [-h|--help]
#
# Environment:
#   API_URL             Backend base URL (default http://localhost:8787).
#   POLL_INTERVAL       Seconds between polls (default 5).
#   POLL_TIMEOUT        Max seconds to wait for both missions (default 900).
#   MODE_A_BUDGET_AVAX  Mode A mission budget in AVAX (default 0.5).
#   MODE_A_TARGET_ID    Mode A benchmark target (default access-control-vault).
#   MODE_B_BUDGET_AVAX  Mode B mission budget in AVAX (default 1.0).
#
# Exit code 0: both missions settled in phase completed or refunded.
# Exit code 1: backend unreachable, launch rejected, a mission errored,
#              or the poll timeout expired.

set -euo pipefail

API_URL="${API_URL:-http://localhost:8787}"
POLL_INTERVAL="${POLL_INTERVAL:-5}"
POLL_TIMEOUT="${POLL_TIMEOUT:-900}"
MODE_A_BUDGET_AVAX="${MODE_A_BUDGET_AVAX:-0.5}"
MODE_A_TARGET_ID="${MODE_A_TARGET_ID:-access-control-vault}"
MODE_B_BUDGET_AVAX="${MODE_B_BUDGET_AVAX:-1.0}"

MODE_A_LABEL="Mode A - Smart-Contract Invariant Audit & Auto-Patch"
MODE_B_LABEL="Mode B - Autonomous Startup Launch"

FUJI_CHAIN_ID=43113

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

usage() {
  sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'
}

log()   { printf '%s\n' "$*"; }
pass()  { printf '%s[PASS]%s %s\n' "$C_GREEN" "$C_RESET" "$*"; }
warn()  { printf '%s[WARN]%s %s\n' "$C_YELLOW" "$C_RESET" "$*"; }
fail()  { printf '%s[FAIL]%s %s\n' "$C_RED" "$C_RESET" "$*"; }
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

# fetch <method> <path> [payload] -> sets RES_BODY and RES_CODE.
# Returns 0 when the HTTP exchange completed (any status), 1 on transport error.
fetch() {
  local method="$1" path="$2" payload="${3:-}"
  local args=(-sS --max-time 30 -w $'\n%{http_code}' -X "$method")
  if [[ -n "$payload" ]]; then
    args+=(-H 'Content-Type: application/json' -d "$payload")
  fi
  if ! RES_BODY=$(curl "${args[@]}" "$API_URL$path" 2>/dev/null); then
    RES_BODY=""
    RES_CODE="000"
    return 1
  fi
  RES_CODE="${RES_BODY##*$'\n'}"
  RES_BODY="${RES_BODY%$'\n'*}"
  return 0
}

# ---------------------------------------------------------------- step 1: health

check_health() {
  step "Backend health: GET /api/health"

  local body code
  if ! body=$(curl -sS --max-time 10 -w $'\n%{http_code}' "$API_URL/api/health" 2>/dev/null); then
    fail "GET /api/health: connection failed - is the backend running on $API_URL?"
    exit 1
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"

  if [[ ! "$code" =~ ^2 ]]; then
    fail "GET /api/health: HTTP $code"
    exit 1
  fi
  if ! jq -e '.ok == true' <<<"$body" >/dev/null 2>&1; then
    fail "GET /api/health: ok != true"
    exit 1
  fi
  pass "GET /api/health: HTTP $code, ok=true"

  local chain_id block forge
  chain_id=$(jq -r '.chainId // empty' <<<"$body")
  if [[ -z "$chain_id" ]]; then
    warn "GET /api/health: chainId missing"
  elif [[ "$chain_id" != "$FUJI_CHAIN_ID" ]]; then
    fail "GET /api/health: chainId $chain_id != $FUJI_CHAIN_ID (Avalanche Fuji)"
  else
    pass "GET /api/health: chainId $FUJI_CHAIN_ID (Avalanche Fuji)"
  fi

  block=$(jq -r '.blockNumber // "n/a"' <<<"$body")
  forge=$(jq -r '.forgeAvailable // "n/a"' <<<"$body")
  log "  blockNumber=$block  forgeAvailable=$forge"
}

# ------------------------------------------------------- step 2: agent roster

list_agents() {
  step "Registered agents: GET /api/agents"

  local body code
  if ! body=$(curl -sS --max-time 10 -w $'\n%{http_code}' "$API_URL/api/agents" 2>/dev/null); then
    fail "GET /api/agents: connection failed"
    exit 1
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"

  if [[ ! "$code" =~ ^2 ]]; then
    fail "GET /api/agents: HTTP $code"
    exit 1
  fi
  if ! jq -e '.agents | type == "array"' <<<"$body" >/dev/null 2>&1; then
    fail "GET /api/agents: agents array missing"
    exit 1
  fi

  local n
  n=$(jq '.agents | length' <<<"$body")
  if [[ "$n" -eq 0 ]]; then
    warn "no agents registered yet - run contracts/deploy_fuji.sh first"
    return 0
  fi

  {
    printf 'NAME\tROLE\tREPUTATION\tCOMPLETED\tFAILED\tBASE_PRICE_AVAX\tBALANCE_AVAX\tACTIVE\n'
    jq -r '.agents[] | [.name, .role, .reputationScore, .completedJobs, .failedJobs, .basePriceAvax, .balanceAvax, .active] | @tsv' <<<"$body"
  } | render_table | sed 's/^/  /'
  pass "GET /api/agents: $n agent(s) listed"
}

# ------------------------------------------ steps 3+4: launch both missions

# launch_mission <label> <payload> -> sets LAUNCHED_ID
launch_mission() {
  local label="$1" payload="$2" body code
  step "Launch $label: POST /api/missions"

  if ! body=$(curl -sS --max-time 30 -w $'\n%{http_code}' \
      -H 'Content-Type: application/json' -d "$payload" \
      "$API_URL/api/missions" 2>/dev/null); then
    fail "POST /api/missions ($label): connection failed"
    exit 1
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"

  if [[ "$code" != "202" ]]; then
    fail "POST /api/missions ($label): HTTP $code"
    jq -r '.error.message // empty' <<<"$body" 2>/dev/null | sed 's/^/  /'
    exit 1
  fi

  LAUNCHED_ID=$(jq -r '.missionId // empty' <<<"$body")
  if [[ -z "$LAUNCHED_ID" ]]; then
    fail "POST /api/missions ($label): 202 without missionId"
    exit 1
  fi

  local ws_url
  ws_url=$(jq -r '.wsUrl // "(none)"' <<<"$body")
  pass "$label accepted: missionId=$LAUNCHED_ID  wsUrl=$ws_url"
}

# --------------------------------------------------------- step 5: poll both

is_terminal() {
  case "$1" in
    completed|refunded|error) return 0 ;;
    *) return 1 ;;
  esac
}

# poll_mission <id> -> sets MISSION_BODY and MISSION_PHASE.
# Returns 0 on a readable response, 1 on a transient failure (caller retries).
poll_mission() {
  local id="$1" body code
  if ! body=$(curl -sS --max-time 30 -w $'\n%{http_code}' "$API_URL/api/missions/$id" 2>/dev/null); then
    warn "GET /api/missions/$id: connection lost, will retry"
    return 1
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"
  if [[ ! "$code" =~ ^2 ]]; then
    warn "GET /api/missions/$id: HTTP $code, will retry"
    return 1
  fi
  MISSION_PHASE=$(jq -r '.phase // empty' <<<"$body")
  if [[ -z "$MISSION_PHASE" ]]; then
    warn "GET /api/missions/$id: no phase field, will retry"
    return 1
  fi
  MISSION_BODY="$body"
  return 0
}

# mission_view <label> - renders the mission whose body is in MISSION_BODY.
mission_view() {
  local label="$1"
  log ""
  log "${C_BOLD}[$label] phase: $MISSION_PHASE${C_RESET}"

  if [[ "$MISSION_PHASE" == "error" ]]; then
    log "  error: $(jq -r '.error // "unknown error"' <<<"$MISSION_BODY")"
    return 0
  fi

  if jq -e '.tasks | type == "array" and length > 0' <<<"$MISSION_BODY" >/dev/null 2>&1; then
    {
      printf 'TASK\tKIND\tSTATUS\tSPECIALIST\tPRICE_AVAX\tRETRIES\n'
      jq -r '.tasks[] | [.taskId, .kind, .status, (.specialist // "-"), (.priceAvax // "-"), "\(.retryCount)/\(.maxRetries)"] | @tsv' <<<"$MISSION_BODY"
    } | render_table | sed 's/^/  /'
  fi
}

# finish_mission <label> - settles a mission that reached a terminal phase.
finish_mission() {
  local label="$1"
  if [[ "$MISSION_PHASE" == "error" ]]; then
    fail "[$label] settled in phase 'error'"
    return 0
  fi
  pass "[$label] settled: phase '$MISSION_PHASE'"

  local summary spent refunded
  summary=$(jq -r '.result.summary // "(no summary)"' <<<"$MISSION_BODY")
  spent=$(jq -r '.result.spentAvax // "0"' <<<"$MISSION_BODY")
  refunded=$(jq -r '.result.refundedAvax // "0"' <<<"$MISSION_BODY")
  log "  summary:  $summary"
  log "  spent:    $spent AVAX | refunded: $refunded AVAX"
}

poll_both() {
  local start=$SECONDS
  local last_a="" last_b="" done_a=0 done_b=0

  step "Missions launched - polling until settled (interval ${POLL_INTERVAL}s, timeout ${POLL_TIMEOUT}s)"

  while true; do
    if [[ "$done_a" -eq 0 ]] && poll_mission "$MISSION_A_ID"; then
      if [[ "$MISSION_PHASE" != "$last_a" ]]; then
        last_a="$MISSION_PHASE"
        mission_view "$MODE_A_LABEL"
      fi
      if is_terminal "$MISSION_PHASE"; then
        done_a=1
        FINAL_A="$MISSION_PHASE"
        finish_mission "$MODE_A_LABEL"
      fi
    fi

    if [[ "$done_b" -eq 0 ]] && poll_mission "$MISSION_B_ID"; then
      if [[ "$MISSION_PHASE" != "$last_b" ]]; then
        last_b="$MISSION_PHASE"
        mission_view "$MODE_B_LABEL"
      fi
      if is_terminal "$MISSION_PHASE"; then
        done_b=1
        FINAL_B="$MISSION_PHASE"
        finish_mission "$MODE_B_LABEL"
      fi
    fi

    if [[ "$done_a" -eq 1 && "$done_b" -eq 1 ]]; then
      return 0
    fi

    if [[ $((SECONDS - start)) -ge "$POLL_TIMEOUT" ]]; then
      fail "poll timeout after ${POLL_TIMEOUT}s - missions still running:"
      warn "  $MODE_A_LABEL ($MISSION_A_ID): phase=$last_a"
      warn "  $MODE_B_LABEL ($MISSION_B_ID): phase=$last_b"
      fail "aborting seed script (missions keep running server-side)"
      exit 1
    fi
    sleep "$POLL_INTERVAL"
  done
}

# --------------------------------------------------- step 6: Snowtrace ledgers

# print_mission_ledger <id> <label>
print_mission_ledger() {
  local id="$1" label="$2" body code n
  step "Snowtrace transaction ledger - $label: GET /api/missions/$id/ledger"

  if ! body=$(curl -sS --max-time 30 -w $'\n%{http_code}' "$API_URL/api/missions/$id/ledger" 2>/dev/null); then
    warn "GET /api/missions/$id/ledger: connection failed"
    return 0
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"
  if [[ ! "$code" =~ ^2 ]] || ! jq -e '.ledger | type == "array"' <<<"$body" >/dev/null 2>&1; then
    warn "GET /api/missions/$id/ledger: HTTP $code or malformed response"
    return 0
  fi

  n=$(jq '.ledger | length' <<<"$body")
  log "onchain steps: $n"
  if [[ "$n" -eq 0 ]]; then
    log "  (no onchain transactions recorded - chain-offline run)"
    return 0
  fi

  {
    printf 'STEP\tVALUE_AVAX\tBLOCK\tFROM\tTO\tSNOWTRACE\n'
    jq -r '.ledger[] | [.step, .valueAvax, (.blockNumber // "-"), .from, (.to // "-"), .snowtraceUrl] | @tsv' <<<"$body"
  } | render_table | sed 's/^/  /'
}

print_global_ledger() {
  step "Aggregate Snowtrace transaction ledger: GET /api/ledger"

  local body code n
  if ! body=$(curl -sS --max-time 30 -w $'\n%{http_code}' "$API_URL/api/ledger" 2>/dev/null); then
    warn "GET /api/ledger: connection failed"
    return 0
  fi
  code="${body##*$'\n'}"
  body="${body%$'\n'*}"
  if [[ "$code" == "404" ]]; then
    warn "GET /api/ledger: 404 - this backend build serves per-mission ledgers only (printed above)"
    return 0
  fi
  if [[ ! "$code" =~ ^2 ]] || ! jq -e '.ledger | type == "array"' <<<"$body" >/dev/null 2>&1; then
    warn "GET /api/ledger: HTTP $code or malformed response"
    return 0
  fi

  n=$(jq '.ledger | length' <<<"$body")
  log "onchain steps: $n"
  if [[ "$n" -eq 0 ]]; then
    return 0
  fi

  {
    printf 'MISSION\tSTEP\tVALUE_AVAX\tBLOCK\tFROM\tTO\tSNOWTRACE\n'
    jq -r '.ledger[] | [(.missionId // "-"), .step, .valueAvax, (.blockNumber // "-"), .from, (.to // "-"), .snowtraceUrl] | @tsv' <<<"$body"
  } | render_table | sed 's/^/  /'
}

# ----------------------------------------------------------------------- main

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    *) log "unknown option: $1"; usage; exit 2 ;;
  esac
  shift
done

log "${C_BOLD}MERCURY live demo seed${C_RESET}"
log "api: $API_URL"

require_tools
check_health
list_agents

MODE_A_PAYLOAD=$(jq -n \
  --arg target "$MODE_A_TARGET_ID" \
  --arg budget "$MODE_A_BUDGET_AVAX" \
  '{ mode: "audit",
     title: "Smart-Contract Invariant Audit & Auto-Patch",
     prompt: ("Audit the benchmark contract " + $target + ": review the code, write a Foundry invariant test for its core safety property, run it against the unmodified contract to prove the finding on the EVM, then propose a minimal patch and re-run the same invariant test plus the original functional tests. Accept the patch only if the invariant now holds and normal behaviour still passes."),
     budgetAvax: $budget,
     targetId: $target }')

MODE_B_PAYLOAD=$(jq -n \
  --arg budget "$MODE_B_BUDGET_AVAX" \
  '{ mode: "mission",
     title: "Autonomous Startup Launch",
     prompt: "Research three competitors for an AI startup landing page, build the page, verify it works.",
     budgetAvax: $budget }')

launch_mission "$MODE_A_LABEL" "$MODE_A_PAYLOAD"
MISSION_A_ID="$LAUNCHED_ID"
launch_mission "$MODE_B_LABEL" "$MODE_B_PAYLOAD"
MISSION_B_ID="$LAUNCHED_ID"

poll_both

print_mission_ledger "$MISSION_A_ID" "$MODE_A_LABEL"
print_mission_ledger "$MISSION_B_ID" "$MODE_B_LABEL"
print_global_ledger

step "Summary"
log "  elapsed:  ${SECONDS}s"
log "  $MODE_A_LABEL ($MISSION_A_ID): $FINAL_A"
log "  $MODE_B_LABEL ($MISSION_B_ID): $FINAL_B"

if [[ "$FINAL_A" == "completed" || "$FINAL_A" == "refunded" ]] &&
   [[ "$FINAL_B" == "completed" || "$FINAL_B" == "refunded" ]]; then
  log "${C_GREEN}Live demo seeded and settled cleanly${C_RESET}"
  exit 0
fi
log "${C_RED}Live demo did not settle cleanly - see mission phase(s) above${C_RESET}"
exit 1
