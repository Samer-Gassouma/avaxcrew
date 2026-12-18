#!/usr/bin/env bash
# MERCURY live stack smoke test.
#
# Verifies the deployed MERCURY stack end to end and prints a judge-ready
# verification summary table with Snowtrace links:
#   1. GET  FRONTEND_URL                     frontend responds HTTP 200
#   2. GET  $API_URL/health                  backend health (ok=true, Fuji chain)
#   3. GET  $API_URL/api/agents              registered specialist roster
#   4. POST $API_URL/api/missions            Mode A - Smart-Contract Invariant
#                                            Audit & Auto-Patch (benchmark target)
#   5. POST $API_URL/api/missions            Mode B - Autonomous Startup Launch
#   6. Poll GET $API_URL/api/missions/{id}   until both missions reach a terminal
#                                            phase (completed, refunded or error)
#   7. GET  $API_URL/api/ledger              aggregate Snowtrace transaction ledger
#
# Usage:
#   scripts/smoke_live_stack.sh [API_URL] [FRONTEND_URL]
#
# Positional arguments override the environment values below.
#
# Environment:
#   API_URL               Backend base URL
#                         (default https://mercury-backend-hi2t.onrender.com).
#   FRONTEND_URL          Frontend URL
#                         (default https://mercury-avax-samers-projects-e0e34ea8.vercel.app).
#   POLL_INTERVAL         Seconds between mission polls (default 5).
#   POLL_TIMEOUT          Max seconds to wait for both missions (default 900).
#   COLD_START_RETRIES    /health retries for a sleeping backend (default 6).
#   COLD_START_WAIT       Seconds between /health retries (default 15).
#   MODE_A_BUDGET_AVAX    Mode A mission budget in AVAX (default 0.5).
#   MODE_A_TARGET_ID      Mode A benchmark target (default access-control-vault).
#   MODE_B_BUDGET_AVAX    Mode B mission budget in AVAX (default 1.0).
#   MERCURY_PAYMENT_TOKEN Optional bearer token for the live payment gate.
#
# Exit code 0: every check passed and both missions settled completed/refunded.
# Exit code 1: a check failed, a mission errored, or the poll timeout expired.

set -euo pipefail

API_URL="${API_URL:-https://mercury-backend-hi2t.onrender.com}"
FRONTEND_URL="${FRONTEND_URL:-https://mercury-avax-samers-projects-e0e34ea8.vercel.app}"

POLL_INTERVAL="${POLL_INTERVAL:-5}"
POLL_TIMEOUT="${POLL_TIMEOUT:-900}"
COLD_START_RETRIES="${COLD_START_RETRIES:-6}"
COLD_START_WAIT="${COLD_START_WAIT:-15}"
MODE_A_BUDGET_AVAX="${MODE_A_BUDGET_AVAX:-0.5}"
MODE_A_TARGET_ID="${MODE_A_TARGET_ID:-access-control-vault}"
MODE_B_BUDGET_AVAX="${MODE_B_BUDGET_AVAX:-1.0}"

if [[ $# -gt 0 ]]; then API_URL="$1"; fi
if [[ $# -gt 1 ]]; then FRONTEND_URL="$2"; fi

MODE_A_LABEL="Mode A - Smart-Contract Invariant Audit & Auto-Patch"
MODE_B_LABEL="Mode B - Autonomous Startup Launch"
SNOWTRACE_TX_BASE="https://testnet.snowtrace.io/tx"

# Summary state, so the verdict table prints even on early failure.
FRONTEND_CODE="000" FRONTEND_STATUS="FAIL"
HEALTH_STATUS="FAIL"  HEALTH_DETAIL="-"
AGENTS_STATUS="FAIL"  AGENTS_DETAIL="-"
FINAL_A="-" FINAL_B="-"
FINAL_BODY_A="" FINAL_BODY_B=""
MISSION_A_ID="" MISSION_B_ID=""

PASS_COUNT=0
FAIL_COUNT=0

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

usage() {
  sed -n '2,36p' "$0" | sed 's/^# \{0,1\}//'
}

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

# fetch <method> <path> [payload] -> sets RES_BODY and RES_CODE.
# Returns 0 when the HTTP exchange completed (any status), 1 on transport error.
# POSTs carry the optional payment token so live-payment deployments accept them.
fetch() {
  local method="$1" path="$2" payload="${3:-}"
  local args=(-sS --max-time 45 -w $'\n%{http_code}' -X "$method")
  if [[ -n "$payload" ]]; then
    args+=(-H 'Content-Type: application/json' -d "$payload")
  fi
  if [[ "$method" == "POST" && -n "${MERCURY_PAYMENT_TOKEN:-}" ]]; then
    args+=(-H "Authorization: Bearer $MERCURY_PAYMENT_TOKEN")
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

# ------------------------------------------------------------- frontend check

check_frontend() {
  step "Frontend: GET $FRONTEND_URL"

  local attempt
  for attempt in 1 2 3; do
    FRONTEND_CODE=$(curl -s -o /dev/null -w '%{http_code}' --max-time 30 "$FRONTEND_URL" 2>/dev/null || true)
    FRONTEND_CODE="${FRONTEND_CODE:-000}"
    [[ "$FRONTEND_CODE" == "200" ]] && break
    [[ "$attempt" -lt 3 ]] && sleep 3
  done

  if [[ "$FRONTEND_CODE" == "200" ]]; then
    FRONTEND_STATUS="PASS"
    pass "frontend responds: HTTP 200"
  else
    fail "frontend responds: HTTP $FRONTEND_CODE (expected 200)"
  fi
}

# ---------------------------------------------------------------- health check

check_health() {
  step "Backend health: GET $API_URL/health"

  local attempt
  for attempt in $(seq 1 "$COLD_START_RETRIES"); do
    if fetch GET /health && [[ "$RES_CODE" =~ ^2 ]]; then
      break
    fi
    if [[ "$attempt" -lt "$COLD_START_RETRIES" ]]; then
      warn "backend not ready yet (attempt $attempt/$COLD_START_RETRIES) - sleeping ${COLD_START_WAIT}s"
      sleep "$COLD_START_WAIT"
    fi
  done

  if [[ ! "${RES_CODE:-000}" =~ ^2 ]]; then
    fail "GET /health: HTTP ${RES_CODE:-000} after $COLD_START_RETRIES attempt(s)"
    return 1
  fi
  if ! jq -e '.ok == true' <<<"$RES_BODY" >/dev/null 2>&1; then
    fail "GET /health: ok != true"
    return 1
  fi

  local chain_id block forge
  chain_id=$(jq -r '.chainId // "n/a"' <<<"$RES_BODY")
  block=$(jq -r '.blockNumber // "n/a"' <<<"$RES_BODY")
  forge=$(jq -r '.forgeAvailable // "n/a"' <<<"$RES_BODY")
  HEALTH_STATUS="PASS"
  HEALTH_DETAIL="HTTP $RES_CODE, ok=true, chainId=$chain_id, block=$block, forge=$forge"
  pass "GET /health: $HEALTH_DETAIL"
}

# ---------------------------------------------------------------- agent roster

check_agents() {
  step "Registered agents: GET $API_URL/api/agents"

  if ! fetch GET /api/agents; then
    fail "GET /api/agents: connection failed"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    fail "GET /api/agents: HTTP $RES_CODE"
    return 1
  fi
  if ! jq -e '.agents | type == "array"' <<<"$RES_BODY" >/dev/null 2>&1; then
    fail "GET /api/agents: agents array missing"
    return 1
  fi

  local n
  n=$(jq '.agents | length' <<<"$RES_BODY")
  if [[ "$n" -eq 0 ]]; then
    warn "GET /api/agents: roster is empty"
  else
    {
      printf 'NAME\tROLE\tACTIVE\tREPUTATION\tADDRESS\n'
      jq -r '.agents[] | [.name, .role, .active, .reputationScore, (.address // "-")] | @tsv' <<<"$RES_BODY"
    } | render_table | sed 's/^/  /'
  fi

  AGENTS_STATUS="PASS"
  AGENTS_DETAIL="HTTP $RES_CODE, $n agent(s)"
  pass "GET /api/agents: $AGENTS_DETAIL"
}

# ------------------------------------------------ mission launch and polling

# launch_mission <label> <payload> -> sets LAUNCHED_ID
launch_mission() {
  local label="$1" payload="$2"
  step "Launch $label: POST $API_URL/api/missions"

  if ! fetch POST /api/missions "$payload"; then
    fail "POST /api/missions ($label): connection failed"
    return 1
  fi
  if [[ "$RES_CODE" != "202" ]]; then
    fail "POST /api/missions ($label): HTTP $RES_CODE (expected 202)"
    jq -r '.error.message // empty' <<<"$RES_BODY" 2>/dev/null | sed 's/^/  /'
    return 1
  fi

  LAUNCHED_ID=$(jq -r '.missionId // empty' <<<"$RES_BODY")
  if [[ -z "$LAUNCHED_ID" ]]; then
    fail "POST /api/missions ($label): 202 without missionId"
    return 1
  fi
  pass "$label accepted: missionId=$LAUNCHED_ID"
}

is_terminal() {
  case "$1" in
    completed|refunded|error) return 0 ;;
    *) return 1 ;;
  esac
}

# poll_mission <id> -> sets MISSION_BODY and MISSION_PHASE.
# Returns 0 on a readable response, 1 on a transient failure (caller retries).
poll_mission() {
  local id="$1"
  if ! fetch GET "/api/missions/$id"; then
    warn "GET /api/missions/$id: connection lost, will retry"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    warn "GET /api/missions/$id: HTTP $RES_CODE, will retry"
    return 1
  fi
  MISSION_PHASE=$(jq -r '.phase // empty' <<<"$RES_BODY")
  if [[ -z "$MISSION_PHASE" ]]; then
    warn "GET /api/missions/$id: no phase field, will retry"
    return 1
  fi
  MISSION_BODY="$RES_BODY"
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

  local summary spent refunded steps
  summary=$(jq -r '.result.summary // "(no summary)"' <<<"$MISSION_BODY")
  spent=$(jq -r '.result.spentAvax // "0"' <<<"$MISSION_BODY")
  refunded=$(jq -r '.result.refundedAvax // "0"' <<<"$MISSION_BODY")
  steps=$(jq '[.ledger[]?] | length' <<<"$MISSION_BODY")
  log "  summary:  $summary"
  log "  spent:    $spent AVAX | refunded: $refunded AVAX | onchain steps: $steps"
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
        FINAL_BODY_A="$MISSION_BODY"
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
        FINAL_BODY_B="$MISSION_BODY"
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
      warn "missions keep running server-side; re-run later or check the dashboard"
      return 0
    fi
    sleep "$POLL_INTERVAL"
  done
}

# ------------------------------------------------------------ Snowtrace ledgers

# print_mission_links <body> <label> - Snowtrace links from a mission body.
print_mission_links() {
  local body="$1" label="$2" n
  n=$(jq '[.ledger[]?] | length' <<<"$body")
  log "${C_BOLD}[$label] onchain steps: $n${C_RESET}"
  if [[ "$n" -eq 0 ]]; then
    log "  (no onchain transactions recorded - simulated run)"
    return 0
  fi

  {
    printf 'STEP\tVALUE_AVAX\tBLOCK\tSNOWTRACE\n'
    jq -r --arg base "$SNOWTRACE_TX_BASE" '.ledger[] |
      [.step, .valueAvax, (.blockNumber // "-"),
       (.snowtraceUrl // (if (.txHash // "") | length > 0 then $base + "/" + .txHash else "" end))] | @tsv' <<<"$body"
  } | render_table | sed 's/^/  /'
}

check_global_ledger() {
  step "Aggregate Snowtrace ledger: GET $API_URL/api/ledger"

  if ! fetch GET /api/ledger; then
    warn "GET /api/ledger: connection failed"
    return 0
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]] || ! jq -e '.ledger | type == "array"' <<<"$RES_BODY" >/dev/null 2>&1; then
    warn "GET /api/ledger: HTTP $RES_CODE or malformed response"
    return 0
  fi

  local total a b
  total=$(jq '.ledger | length' <<<"$RES_BODY")
  a=$(jq --arg id "$MISSION_A_ID" '[.ledger[] | select(.missionId == $id)] | length' <<<"$RES_BODY")
  b=$(jq --arg id "$MISSION_B_ID" '[.ledger[] | select(.missionId == $id)] | length' <<<"$RES_BODY")
  pass "GET /api/ledger: HTTP $RES_CODE, $total step(s) total (Mode A: $a, Mode B: $b)"
}

# ------------------------------------------------------- verdict summary table

mission_summary_row() {
  local label="$1" id="$2" phase="$3" body="$4"
  local spent refunded steps
  if [[ -n "$body" ]]; then
    spent=$(jq -r '.result.spentAvax // "0"' <<<"$body")
    refunded=$(jq -r '.result.refundedAvax // "0"' <<<"$body")
    steps=$(jq '[.ledger[]?] | length' <<<"$body")
  else
    spent="-" refunded="-" steps="-"
  fi
  printf '%s\t%s\tmissionId=%s, spent=%s AVAX, refunded=%s AVAX, onchain steps=%s\n' \
    "$label" "$phase" "$id" "$spent" "$refunded" "$steps"
}

print_summary() {
  step "Verification summary"
  {
    printf 'CHECK\tSTATUS\tDETAIL\n'
    printf 'frontend\t%s\tHTTP %s\n' "$FRONTEND_STATUS" "$FRONTEND_CODE"
    printf 'backend /health\t%s\t%s\n' "$HEALTH_STATUS" "$HEALTH_DETAIL"
    printf 'backend /api/agents\t%s\t%s\n' "$AGENTS_STATUS" "$AGENTS_DETAIL"
    mission_summary_row "$MODE_A_LABEL" "$MISSION_A_ID" "$FINAL_A" "$FINAL_BODY_A"
    mission_summary_row "$MODE_B_LABEL" "$MISSION_B_ID" "$FINAL_B" "$FINAL_BODY_B"
  } | render_table

  log ""
  log "${C_BOLD}Snowtrace links${C_RESET}"
  if [[ -n "$FINAL_BODY_A" ]]; then
    print_mission_links "$FINAL_BODY_A" "$MODE_A_LABEL"
  else
    log "  $MODE_A_LABEL: no final mission body - see GET $API_URL/api/missions/$MISSION_A_ID"
  fi
  if [[ -n "$FINAL_BODY_B" ]]; then
    print_mission_links "$FINAL_BODY_B" "$MODE_B_LABEL"
  else
    log "  $MODE_B_LABEL: no final mission body - see GET $API_URL/api/missions/$MISSION_B_ID"
  fi
}

# ----------------------------------------------------------------------- main

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    *) log "unknown option: $1"; usage; exit 2 ;;
  esac
  shift
done

log "${C_BOLD}MERCURY live stack smoke test${C_RESET}"
log "frontend: $FRONTEND_URL"
log "api:      $API_URL"

require_tools
check_frontend

if ! check_health; then
  print_summary
  exit 1
fi
if ! check_agents; then
  print_summary
  exit 1
fi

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

if ! launch_mission "$MODE_A_LABEL" "$MODE_A_PAYLOAD"; then
  print_summary
  exit 1
fi
MISSION_A_ID="$LAUNCHED_ID"
if ! launch_mission "$MODE_B_LABEL" "$MODE_B_PAYLOAD"; then
  print_summary
  exit 1
fi
MISSION_B_ID="$LAUNCHED_ID"

poll_both
check_global_ledger
print_summary

step "Verdict"
log "  elapsed: ${SECONDS}s"
log "  checks:  $((PASS_COUNT + FAIL_COUNT)) (passed: $PASS_COUNT, failed: $FAIL_COUNT)"

if [[ "$FAIL_COUNT" -eq 0 ]] &&
   [[ "$FINAL_A" == "completed" || "$FINAL_A" == "refunded" ]] &&
   [[ "$FINAL_B" == "completed" || "$FINAL_B" == "refunded" ]]; then
  log "${C_GREEN}LIVE STACK SMOKE: PASS${C_RESET}"
  exit 0
fi
log "${C_RED}LIVE STACK SMOKE: FAIL${C_RESET}"
exit 1
