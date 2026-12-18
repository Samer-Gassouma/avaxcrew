#!/usr/bin/env bash
# MERCURY live missions test.
#
# Launches real missions against a passed backend URL (default:
# https://distributors-variation-indirect-melissa.trycloudflare.com):
#   Mode A (AccessControlVault)  - audit -> invariant proof on the original
#                                  contract -> minimal patch -> re-verification
#   Mode A (TreasuryVault)      - same loop for the TreasuryVault target
#   Mode B (Autonomous Mission) - research -> build -> verify mission
#
# Then verifies each mission:
#   - terminal settlement: status "settled", phase completed/refunded
#   - every task Completed with at least one deliverable
#   - Foundry verification: a verification.completed event per task, all
#     checks passed; for Mode A the invariant fails on the original
#     contract and holds on the patched contract
#   - escrow settlement: task.settled per task with passed=true and a
#     positive paid amount, one ledger entry per task with a tx hash, and
#     budget accounting (spentAvax + refundedAvax == budgetAvax)
#   - Mode A: finding.reported + remediation.proposed (patched source)
#   - Mode B: structural verification checks for every task
#
# Prints a clean PASS/FAIL summary.
#
# Usage:
#   scripts/test_live_missions.sh [BACKEND_URL]
#
# Arguments:
#   $1  Backend base URL (default: https://distributors-variation-indirect-melissa.trycloudflare.com)
#
# Options:
#   --backend-url <url>   override the backend base URL
#   -h, --help           show this help
#
# Environment:
#   BACKEND_URL          Backend base URL (overridden by $1 / --backend-url)
#   POLL_INTERVAL        Seconds between mission polls (default 2)
#   POLL_TIMEOUT        Max seconds to wait for each mission (default 300)
#
# Exit code 0: every check passed.
# Exit code 1: at least one check failed.

set -uo pipefail

DEFAULT_BACKEND_URL="https://distributors-variation-indirect-melissa.trycloudflare.com"
POLL_INTERVAL="${POLL_INTERVAL:-2}"
POLL_TIMEOUT="${POLL_TIMEOUT:-300}"
MISSION_BUDGET_AVAX="0.5"
MODE_B_PROMPT="Research three competitors for an AI startup landing page, build the page, verify it works."

# Mode A benchmark targets: "<targetId>|<ContractName>"
MODE_A_TARGETS=(
  "access-control-vault|AccessControlVault"
  "treasury-vault|TreasuryVault"
)

POSITIONAL=()

usage() {
  sed -n '2,/^# Exit code/p' "$0" | sed 's/^# \{0,1\}//'
}

# ---------------------------------------------------------------- output helpers

if [[ -t 1 ]]; then
  C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'; C_RED=$'\033[31m'; C_BOLD=$'\033[1m'; C_RESET=$'\033[0m'
else
  C_GREEN=""; C_YELLOW=""; C_RED=""; C_BOLD=""; C_RESET=""
fi

PASS_COUNT=0
FAIL_COUNT=0

log()   { printf '%s\n' "$*"; }
pass()  { PASS_COUNT=$((PASS_COUNT + 1)); printf '%s[PASS]%s %s\n' "$C_GREEN" "$C_RESET" "$*"; }
warn()  { printf '%s[WARN]%s %s\n' "$C_YELLOW" "$C_RESET" "$*"; }
fail()  { FAIL_COUNT=$((FAIL_COUNT + 1)); printf '%s[FAIL]%s %s\n' "$C_RED" "$C_RESET" "$*"; }
step()  { printf '\n%s==> %s%s\n' "$C_BOLD" "$*" "$C_RESET"; }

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

# ---------------------------------------------------------------- argument parsing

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

if [[ ${#POSITIONAL[@]} -ge 1 ]]; then
  BACKEND_URL="${POSITIONAL[0]}"
fi

BACKEND_URL="${BACKEND_URL:-${DEFAULT_BACKEND_URL}}"
BACKEND_URL="${BACKEND_URL%/}"

# ---------------------------------------------------------------- state

MISSION_IDS=()
MISSION_LABELS=()
MISSION_MODES=()
MISSION_TARGETS=()
MISSION_RESULTS=()

# ---------------------------------------------------------------- API helpers

# fetch <method> <path> [payload] -> sets RES_BODY and RES_CODE.
# Returns 0 when the HTTP exchange completed (any status), 1 on transport error.
fetch() {
  local method="$1" path="$2" payload="${3:-}"
  local args=(-sS --max-time 45 -w $'\n%{http_code}' -X "$method")
  if [[ -n "$payload" ]]; then
    args+=(-H 'Content-Type: application/json' -d "$payload")
  fi
  if ! RES_BODY=$(curl "${args[@]}" "$BACKEND_URL$path" 2>/dev/null); then
    RES_BODY=""
    RES_CODE="000"
    return 1
  fi
  RES_CODE="${RES_BODY##*$'\n'}"
  RES_BODY="${RES_BODY%$'\n'*}"
  return 0
}

# check <description> <json> <jq-filter> [jq args...]
# Records PASS/FAIL for a single jq assertion.
check() {
  local desc="$1" json="$2" filter="$3"
  shift 3
  if printf '%s' "$json" | jq -e "$filter" "$@" >/dev/null 2>&1; then
    pass "$desc"
  else
    fail "$desc"
  fi
}

# ---------------------------------------------------------------- preflight: health

check_health() {
  step "Backend health: GET /api/health"

  if ! fetch GET /api/health; then
    fail "GET /api/health: connection failed (is the backend running on $BACKEND_URL?)"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    fail "GET /api/health: HTTP $RES_CODE (expected 2xx)"
    return 1
  fi
  if ! jq -e '.ok == true' <<<"$RES_BODY" >/dev/null 2>&1; then
    fail "GET /api/health: ok != true (body: $RES_BODY)"
    return 1
  fi
  pass "GET /api/health: ok=true (HTTP $RES_CODE)"
}

# ---------------------------------------------------------------- mission launch

mode_a_prompt() {
  local contract_name="$1"
  printf 'Audit %s: prove the missing access-control finding with a Foundry invariant test on the original contract, then patch it and re-verify with the same test plus functional tests.' "$contract_name"
}

launch_mode_a() {
  local target_id="$1" contract_name="$2"
  local prompt payload id
  step "Launch Mode A mission ($contract_name, targetId=$target_id)"
  prompt=$(mode_a_prompt "$contract_name")
  payload=$(jq -n \
    --arg target "$target_id" \
    --arg title "$contract_name" \
    --arg prompt "$prompt" \
    --arg budget "$MISSION_BUDGET_AVAX" \
    '{mode:"audit", title:$title, prompt:$prompt, budgetAvax:$budget, targetId:$target}')
  if ! fetch POST /api/missions "$payload"; then
    fail "POST /api/missions ($contract_name): connection failed"
    return 1
  fi
  if [[ "$RES_CODE" != "202" ]]; then
    fail "POST /api/missions ($contract_name): HTTP $RES_CODE (expected 202)"
    log "  body: $(jq -c . <<<"$RES_BODY" 2>/dev/null || echo "$RES_BODY")"
    return 1
  fi
  id=$(jq -r '.missionId // empty' <<<"$RES_BODY")
  if [[ -z "$id" ]]; then
    fail "POST /api/missions ($contract_name): 202 without missionId"
    return 1
  fi
  MISSION_IDS+=("$id")
  MISSION_LABELS+=("$contract_name")
  MISSION_MODES+=("audit")
  MISSION_TARGETS+=("$target_id")
  pass "Mode A ($contract_name) accepted: missionId=$id"
}

launch_mode_b() {
  local payload id
  step "Launch Mode B mission (Autonomous Startup Launch)"
  payload=$(jq -n \
    --arg prompt "$MODE_B_PROMPT" \
    --arg budget "$MISSION_BUDGET_AVAX" \
    '{mode:"mission", title:"Autonomous Startup Launch", prompt:$prompt, budgetAvax:$budget}')
  if ! fetch POST /api/missions "$payload"; then
    fail "POST /api/missions (Mode B): connection failed"
    return 1
  fi
  if [[ "$RES_CODE" != "202" ]]; then
    fail "POST /api/missions (Mode B): HTTP $RES_CODE (expected 202)"
    log "  body: $(jq -c . <<<"$RES_BODY" 2>/dev/null || echo "$RES_BODY")"
    return 1
  fi
  id=$(jq -r '.missionId // empty' <<<"$RES_BODY")
  if [[ -z "$id" ]]; then
    fail "POST /api/missions (Mode B): 202 without missionId"
    return 1
  fi
  MISSION_IDS+=("$id")
  MISSION_LABELS+=("Mode B - Autonomous Startup Launch")
  MISSION_MODES+=("mission")
  MISSION_TARGETS+=("")
  pass "Mode B accepted: missionId=$id"
}

# ---------------------------------------------------------------- mission wait

# wait_mission <id> -> sets MISSION_JSON and MISSION_RC.
# MISSION_RC: 0 = settled, 2 = mission errored, 1 = timeout.
wait_mission() {
  local id="$1" deadline=$((SECONDS + POLL_TIMEOUT)) status
  while (( SECONDS < deadline )); do
    if fetch GET "/api/missions/$id"; then
      status=$(jq -r '.status // empty' <<<"$RES_BODY" 2>/dev/null)
      if [[ "$status" == "settled" ]]; then
        MISSION_RC=0
        MISSION_JSON="$RES_BODY"
        return 0
      fi
      if [[ "$status" == "error" ]]; then
        MISSION_RC=2
        MISSION_JSON="$RES_BODY"
        return 0
      fi
    else
      warn "GET /api/missions/$id: connection lost, will retry"
    fi
    sleep "$POLL_INTERVAL"
  done
  MISSION_RC=1
  return 1
}

# ---------------------------------------------------------------- verification helpers

verify_common() {
  local json="$1"
  check "mission status is settled" "$json" '.status == "settled"'
  check "mission phase is terminal (completed or refunded)" "$json" '(.phase == "completed" or .phase == "refunded")'
  check "mission has at least one task" "$json" '.tasks | type == "array" and length > 0'
  check "every task is Completed" "$json" '[.tasks[] | select(.status != "Completed")] | length == 0'
  check "every task has at least one deliverable" "$json" '[.tasks[] | select((.deliverables | length) < 1)] | length == 0'
  check "every task has a verification.completed event" "$json" '[.tasks[].taskId] - [.events[] | select(.type == "verification.completed") | .taskId] | length == 0'
  check "every task has a task.settled event" "$json" '[.tasks[].taskId] - [.events[] | select(.type == "task.settled") | .taskId] | length == 0'
  check "every task.settled has passed=true" "$json" '[.events[] | select(.type == "task.settled") | select(.data.passed != true)] | length == 0'
  check "every task.settled pays a positive amount" "$json" '[.events[] | select(.type == "task.settled") | select((.data.paidAvax | tonumber) <= 0)] | length == 0'
  check "every verification.completed check passed" "$json" '[.events[] | select(.type == "verification.completed") | .data.checks[]? | select(.passed != true)] | length == 0'
  check "escrow ledger holds one task.settled entry with a tx hash per task" "$json" '(([.ledger[] | select(.step == "task.settled" and (.txHash | startswith("0x")))] | length) == ([.tasks[].taskId] | length))'
  check "escrow budget reconciles (spentAvax + refundedAvax == budgetAvax)" "$json" '(((.result.spentAvax | tonumber) + (.result.refundedAvax | tonumber)) == (.budgetAvax | tonumber))'
  check "mission.completed event present" "$json" '[.events[] | select(.type == "mission.completed")] | length > 0'
}

# verify_mode_a <json> <targetId> - Mode A (AccessControlVault / TreasuryVault) extras.
verify_mode_a() {
  local json="$1" target_id="$2"
  check "mission mode is audit" "$json" '.mode == "audit"'
  check "mission target is $target_id" "$json" '.targetId == $t' --arg t "$target_id"
  check "finding.reported event present (invariant proven for the target)" "$json" '[.events[] | select(.type == "finding.reported")] | length > 0'
  check "remediation.proposed with patched source" "$json" '[.events[] | select(.type == "remediation.proposed") | select(.data.patchedSource != null)] | length > 0'
  check "invariant fails on the original contract" "$json" '[.events[] | select(.type == "verification.completed") | .data.checks[]? | select(.name == "invariant_fails_on_original")] | length > 0'
  check "invariant holds on the patched contract" "$json" '[.events[] | select(.type == "verification.completed") | .data.checks[]? | select(.name == "invariant_holds_on_patched")] | length > 0'
  check "Forge verification commands present" "$json" '[.events[] | select(.type == "verification.completed") | select(((.data.command // "") | contains("forge")))] | length > 0'
}

# verify_mode_b <json> - Mode B extras.
verify_mode_b() {
  local json="$1"
  check "mission mode is mission" "$json" '.mode == "mission"'
  check "every verification.completed has structural check results" "$json" '[.events[] | select(.type == "verification.completed") | (.data.checks | length)] | all(. > 0)'
  check "verification reports use structural checks" "$json" '[.events[] | select(.type == "verification.completed") | select(.data.kind != "checks")] | length == 0'
}

verify_mission() {
  local label="$1" mode="$2" target_id="$3" json="$4"
  step "Verifying $label (mode=$mode, targetId=$target_id)"
  verify_common "$json"
  if [[ "$mode" == "audit" ]]; then
    verify_mode_a "$json" "$target_id"
  else
    verify_mode_b "$json"
  fi
}

# ---------------------------------------------------------------- per-mission driver

verify_one_mission() {
  local idx="$1"
  local id label mode target_id
  id="${MISSION_IDS[$idx]}"
  label="${MISSION_LABELS[$idx]}"
  mode="${MISSION_MODES[$idx]}"
  target_id="${MISSION_TARGETS[$idx]}"

  step "Mission $label: waiting for settlement (missionId=$id, timeout ${POLL_TIMEOUT}s)"

  if ! wait_mission "$id"; then
    fail "Mission $label ($id) did not settle within ${POLL_TIMEOUT}s"
    MISSION_RESULTS[$idx]="FAIL"
    return
  fi

  if [[ "$MISSION_RC" -eq 2 ]]; then
    fail "Mission $label ($id) ended in phase 'error'"
    log "  error: $(jq -r '.error // "unknown error"' <<<"$MISSION_JSON" 2>/dev/null)"
    MISSION_RESULTS[$idx]="FAIL"
    return
  fi

  local fail_before="$FAIL_COUNT"
  verify_mission "$label" "$mode" "$target_id" "$MISSION_JSON"
  if [[ "$FAIL_COUNT" -gt "$fail_before" ]]; then
    MISSION_RESULTS[$idx]="FAIL"
  else
    MISSION_RESULTS[$idx]="PASS"
  fi
}

# ---------------------------------------------------------------- summary

print_summary() {
  step "Verification summary"
  log ""
  local i
  for i in "${!MISSION_LABELS[@]}"; do
    if [[ "${MISSION_RESULTS[$i]:-}" == "PASS" ]]; then
      pass "mission ${MISSION_LABELS[$i]}: PASS"
    else
      fail "mission ${MISSION_LABELS[$i]}: FAIL"
    fi
  done
  log ""
  log "checks: $((PASS_COUNT + FAIL_COUNT)) (passed: $PASS_COUNT, failed: $FAIL_COUNT)"
}

# ---------------------------------------------------------------- main

finish_fail() {
  print_summary
  log ""
  log "${C_RED}LIVE MISSIONS TEST: FAIL${C_RESET}"
  exit 1
}

main() {
  require_tools

  log "${C_BOLD}MERCURY live missions test${C_RESET}"
  log "backend: $BACKEND_URL"

  if ! check_health; then
    fail "backend health check failed - aborting"
    finish_fail
  fi

  step "Launching Mode A missions (AccessControlVault, TreasuryVault) and Mode B"
  local spec target_id contract_name
  for spec in "${MODE_A_TARGETS[@]}"; do
    target_id="${spec%%|*}"
    contract_name="${spec#*|}"
    if ! launch_mode_a "$target_id" "$contract_name"; then
      finish_fail
    fi
  done
  if ! launch_mode_b; then
    finish_fail
  fi

  local i
  for i in "${!MISSION_IDS[@]}"; do
    verify_one_mission "$i"
  done

  print_summary

  log ""
  if [[ "$FAIL_COUNT" -eq 0 ]]; then
    log "${C_GREEN}LIVE MISSIONS TEST: PASS${C_RESET}"
    exit 0
  else
    log "${C_RED}LIVE MISSIONS TEST: FAIL${C_RESET}"
    exit 1
  fi
}

main "$@"
