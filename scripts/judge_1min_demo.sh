#!/usr/bin/env bash
# MERCURY — one-command live judge demo (about 1 minute).
#
# What it does:
#   1. Verifies GET /health on the hosted MERCURY backend (Avalanche Fuji, chain 43113).
#   2. Launches Mode A — Smart-Contract Invariant Verification & Auto-Remediation
#      on the AccessControlVault benchmark target.
#   3. Polls Mode A to settlement and checks the Foundry proof:
#      invariant fails on the original, holds on the patch, functional tests pass.
#   4. Launches Mode B — General Autonomous Mission (research -> build -> verify).
#   5. Polls Mode B to settlement and checks every structural verification passed.
#   6. Prints mission IDs, Snowtrace links and a colorized PASS/FAIL summary.
#
# Usage:
#   scripts/judge_1min_demo.sh [-h|--help] [--api-url <url>] [--no-color]
#
# Environment:
#   API_URL                Backend base URL
#                          (default https://distributors-variation-indirect-melissa.trycloudflare.com)
#   POLL_INTERVAL          Seconds between mission polls (default 1)
#   POLL_TIMEOUT           Max seconds per mission (default 180)
#   HEALTH_RETRIES         /health connection retries (default 3)
#   HEALTH_RETRY_WAIT      Seconds between /health retries (default 2)
#   MODE_A_BUDGET_AVAX     Mode A bounty in AVAX (default 0.5)
#   MODE_B_BUDGET_AVAX     Mode B bounty in AVAX (default 0.4)
#   MERCURY_PAYMENT_TOKEN  Bearer token when the backend requires payment auth
#   NO_COLOR               Disable ANSI colour (also honours a non-TTY stdout)
#
# Exit code 0: health OK, both missions settled and verified.
# Exit code 1: at least one check failed (health, launch, settlement or verification).

set -uo pipefail

DEFAULT_API_URL="https://distributors-variation-indirect-melissa.trycloudflare.com"
FRONTEND_URL="https://mercury-avax.vercel.app"
FUJI_CHAIN_ID=43113
SNOWTRACE_ADDRESS="https://testnet.snowtrace.io/address"

REGISTRY_ADDRESS="0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6"
ESCROW_ADDRESS="0xa40Eba23edafa19122d79A25C8b655D82d3AFA33"
ACCESS_CONTROL_VAULT_ADDRESS="0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37"
ACCOUNTING_POOL_ADDRESS="0x6555962A703471eDc170a7b4537F4BCb2907c775"

API_URL="${API_URL:-$DEFAULT_API_URL}"
POLL_INTERVAL="${POLL_INTERVAL:-1}"
POLL_TIMEOUT="${POLL_TIMEOUT:-180}"
HEALTH_RETRIES="${HEALTH_RETRIES:-3}"
HEALTH_RETRY_WAIT="${HEALTH_RETRY_WAIT:-2}"
MODE_A_BUDGET_AVAX="${MODE_A_BUDGET_AVAX:-0.5}"
MODE_B_BUDGET_AVAX="${MODE_B_BUDGET_AVAX:-0.4}"
PAYMENT_TOKEN="${MERCURY_PAYMENT_TOKEN:-}"

usage() {
  cat <<'EOF'
MERCURY — one-command live judge demo.

Verifies /health, launches Mode A (AccessControlVault) and Mode B on the hosted
API, waits for both to settle, then prints mission IDs, Snowtrace links and a
PASS/FAIL summary.

Usage:
  scripts/judge_1min_demo.sh [-h|--help] [--api-url <url>] [--no-color]

Options:
  --api-url <url>   Backend base URL (default: the hosted Cloudflare tunnel)
  --no-color        Disable ANSI colour
  -h, --help        Show this help

Environment:
  API_URL                Backend base URL
                          (default https://distributors-variation-indirect-melissa.trycloudflare.com)
  POLL_INTERVAL          Seconds between mission polls (default 1)
  POLL_TIMEOUT           Max seconds per mission (default 180)
  HEALTH_RETRIES         /health connection retries (default 3)
  HEALTH_RETRY_WAIT      Seconds between /health retries (default 2)
  MODE_A_BUDGET_AVAX     Mode A bounty in AVAX (default 0.5)
  MODE_B_BUDGET_AVAX     Mode B bounty in AVAX (default 0.4)
  MERCURY_PAYMENT_TOKEN  Bearer token when the backend requires payment auth
  NO_COLOR               Disable ANSI colour

Exit code 0: health OK, both missions settled and verified.
Exit code 1: at least one check failed.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --api-url)
      if [[ $# -lt 2 ]]; then
        echo "error: --api-url requires a value" >&2
        exit 2
      fi
      API_URL="$2"
      shift 2
      ;;
    --api-url=*)
      API_URL="${1#*=}"
      shift
      ;;
    --no-color)
      NO_COLOR=1
      export NO_COLOR
      shift
      ;;
    -*)
      echo "unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      echo "unexpected argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done
API_URL="${API_URL%/}"

if [[ -n "${NO_COLOR:-}" ]] || [[ "${FORCE_COLOR:-}" == "0" ]]; then
  C_RED=""; C_GREEN=""; C_YELLOW=""; C_CYAN=""; C_MAGENTA=""; C_BOLD=""; C_DIM=""; C_RESET=""
elif [[ -n "${FORCE_COLOR:-}" ]] || { [[ -t 1 ]] && [[ "${TERM:-dumb}" != "dumb" ]]; }; then
  C_RED=$'\033[31m'; C_GREEN=$'\033[32m'; C_YELLOW=$'\033[33m'
  C_CYAN=$'\033[36m'; C_MAGENTA=$'\033[35m'; C_BOLD=$'\033[1m'; C_DIM=$'\033[2m'; C_RESET=$'\033[0m'
else
  C_RED=""; C_GREEN=""; C_YELLOW=""; C_CYAN=""; C_MAGENTA=""; C_BOLD=""; C_DIM=""; C_RESET=""
fi

# ------------------------------------------------------------------ state

CHECKS_PASSED=0
CHECKS_FAILED=0
declare -a SUMMARY_ROWS=()
RES_BODY=""
RES_CODE="000"
LAUNCHED_ID=""
MISSION_BODY=""
MISSION_PHASE=""
MISSION_A_ID=""
MISSION_B_ID=""
ENGINE_MODE="unknown"
ELAPSED=0

# ------------------------------------------------------------------ output helpers

step()  { printf '\n%s%s==> %s%s\n' "$C_BOLD" "$C_CYAN" "$*" "$C_RESET"; }
info()  { printf '  %s\n' "$*"; }
dim()   { printf '  %s%s%s\n' "$C_DIM" "$*" "$C_RESET"; }

record_pass() { # <check-label> <detail>
  CHECKS_PASSED=$((CHECKS_PASSED + 1))
  SUMMARY_ROWS+=("$1"$'\t'"PASS"$'\t'"$2")
  printf '  %s[PASS]%s %-24s %s\n' "$C_GREEN$C_BOLD" "$C_RESET" "$1" "$2"
}

record_fail() { # <check-label> <detail>
  CHECKS_FAILED=$((CHECKS_FAILED + 1))
  SUMMARY_ROWS+=("$1"$'\t'"FAIL"$'\t'"$2")
  printf '  %s[FAIL]%s %-24s %s\n' "$C_RED$C_BOLD" "$C_RESET" "$1" "$2"
}

require_tools() {
  local missing=0 tool
  for tool in curl jq; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      record_fail "tools" "$tool is required but not found on PATH"
      missing=1
    fi
  done
  if [[ "$missing" -eq 1 ]]; then
    printf '\n%s%s  JUDGE DEMO: FAIL  %s\n\n' "$C_RED" "$C_BOLD" "$C_RESET"
    exit 1
  fi
}

# fetch <method> <path> [payload] [max-time] -> sets RES_BODY and RES_CODE.
# Returns 0 when the HTTP exchange completed (any status), 1 on transport error.
fetch() {
  local method="$1" path="$2" payload="${3:-}" max_time="${4:-30}"
  local -a args=(-sS --max-time "$max_time" -w $'\n%{http_code}' -X "$method")
  if [[ -n "$PAYMENT_TOKEN" ]]; then
    args+=(-H "Authorization: Bearer $PAYMENT_TOKEN")
  fi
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

# ------------------------------------------------------------------ banner / contracts

banner() {
  printf '\n%s%s======================================================================%s\n' "$C_BOLD" "$C_CYAN" "$C_RESET"
  printf '%s%s  MERCURY — 1-Minute Live Judge Demo%s\n' "$C_BOLD" "$C_CYAN" "$C_RESET"
  printf '%s%s======================================================================%s\n' "$C_BOLD" "$C_CYAN" "$C_RESET"
  printf '  %sFrontend:%s %s\n' "$C_BOLD" "$C_RESET" "$FRONTEND_URL"
  printf '  %sBackend: %s %s\n' "$C_BOLD" "$C_RESET" "$API_URL"
  printf '  %sNetwork:%s Avalanche Fuji C-Chain (chain ID %s)\n' "$C_BOLD" "$C_RESET" "$FUJI_CHAIN_ID"
}

print_fuji_contracts() {
  step "Fuji contracts — live on chain $FUJI_CHAIN_ID (Snowtrace)"
  printf '  %-22s %s%s%s\n' "MercuryRegistry" "$C_CYAN" "$SNOWTRACE_ADDRESS/$REGISTRY_ADDRESS" "$C_RESET"
  printf '  %-22s %s%s%s\n' "MercuryEscrow" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ESCROW_ADDRESS" "$C_RESET"
  printf '  %-22s %s%s%s\n' "AccessControlVault" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ACCESS_CONTROL_VAULT_ADDRESS" "$C_RESET"
  printf '  %-22s %s%s%s\n' "AccountingPool" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ACCOUNTING_POOL_ADDRESS" "$C_RESET"
}

# ------------------------------------------------------------------ step 1: health

check_health() {
  step "Health check — GET $API_URL/health"

  local attempt got=0
  for ((attempt = 1; attempt <= HEALTH_RETRIES; attempt++)); do
    if fetch GET /health "" 20; then
      got=1
      break
    fi
    if [[ "$attempt" -lt "$HEALTH_RETRIES" ]]; then
      printf '  %s[WAIT]%s backend not reachable (attempt %s/%s) — retrying in %ss\n' \
        "$C_YELLOW$C_BOLD" "$C_RESET" "$attempt" "$HEALTH_RETRIES" "$HEALTH_RETRY_WAIT"
      sleep "$HEALTH_RETRY_WAIT"
    fi
  done

  if [[ "$got" -ne 1 ]]; then
    record_fail "health /health" "connection failed after $HEALTH_RETRIES attempt(s)"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    record_fail "health /health" "HTTP $RES_CODE (expected 2xx)"
    return 1
  fi
  if ! jq -e . >/dev/null 2>&1 <<<"$RES_BODY"; then
    record_fail "health /health" "malformed JSON (HTTP $RES_CODE)"
    return 1
  fi

  local ok chain forge contracts block rpc
  ok=$(jq -r 'if .ok == true then "true" else "false" end' <<<"$RES_BODY")
  chain=$(jq -r '(.chain_id // .chainId // "missing") | tostring' <<<"$RES_BODY")
  forge=$(jq -r 'if has("forgeAvailable") then (.forgeAvailable | tostring) elif has("forge_available") then (.forge_available | tostring) else "missing" end' <<<"$RES_BODY")
  contracts=$(jq -r 'if has("contracts_configured") then (.contracts_configured | tostring) else "missing" end' <<<"$RES_BODY")
  block=$(jq -r '(.blockNumber // "n/a") | tostring' <<<"$RES_BODY")
  rpc=$(jq -r '.rpc_mode // "n/a"' <<<"$RES_BODY")

  local -a problems=()
  [[ "$ok" == "true" ]] || problems+=("ok=$ok")
  [[ "$chain" == "$FUJI_CHAIN_ID" ]] || problems+=("chain_id=$chain (expected $FUJI_CHAIN_ID)")
  [[ "$forge" == "true" ]] || problems+=("forgeAvailable=$forge")
  [[ "$contracts" == "true" ]] || problems+=("contracts_configured=$contracts")

  if [[ ${#problems[@]} -gt 0 ]]; then
    record_fail "health /health" "HTTP $RES_CODE — ${problems[*]}"
    return 1
  fi

  record_pass "health /health" "HTTP $RES_CODE, ok=true, chain_id=$chain (Fuji), forgeAvailable=true, contracts_configured=true, block=$block, rpc_mode=$rpc"
  return 0
}

describe_engine_mode() {
  if fetch GET /api/status "" 20 && [[ "$RES_CODE" =~ ^2 ]] && jq -e . >/dev/null 2>&1 <<<"$RES_BODY"; then
    ENGINE_MODE=$(jq -r '.engineMode // "unknown"' <<<"$RES_BODY")
  else
    ENGINE_MODE="unknown"
  fi
  case "$ENGINE_MODE" in
    live)
      info "${C_GREEN}engineMode: live${C_RESET} — mission ledger transactions will carry Snowtrace tx links"
      ;;
    simulated)
      info "${C_YELLOW}engineMode: simulated${C_RESET} — ledger rows are marked Simulated (no per-tx Snowtrace link);"
      info "the Foundry verification still runs real forge test on the EVM"
      ;;
    *)
      dim "engineMode: $ENGINE_MODE"
      ;;
  esac
}

# ------------------------------------------------------------------ launching & polling

launch_mission() { # <check-label> <payload> -> sets LAUNCHED_ID
  local label="$1" payload="$2"
  if ! fetch POST /api/missions "$payload" 30; then
    record_fail "$label" "POST /api/missions: connection failed"
    return 1
  fi
  if [[ "$RES_CODE" == "401" ]]; then
    record_fail "$label" "HTTP 401 — payment token required (set MERCURY_PAYMENT_TOKEN)"
    return 1
  fi
  if [[ ! "$RES_CODE" =~ ^2 ]]; then
    local msg
    msg=$(jq -r 'if (.error | type) == "object" then (.error.message // .error.code // empty) else (.error // empty) end' <<<"$RES_BODY" 2>/dev/null || true)
    record_fail "$label" "HTTP $RES_CODE${msg:+ — $msg}"
    return 1
  fi
  LAUNCHED_ID=$(jq -r '.missionId // empty' <<<"$RES_BODY" 2>/dev/null || true)
  if [[ -z "$LAUNCHED_ID" ]]; then
    record_fail "$label" "HTTP $RES_CODE without missionId"
    return 1
  fi
  record_pass "$label" "missionId=$LAUNCHED_ID (HTTP $RES_CODE)"
  return 0
}

# poll_mission <label> <id> -> sets MISSION_BODY and MISSION_PHASE.
# Returns 0 when the mission reaches phase completed/refunded, 1 on error/timeout.
poll_mission() {
  local label="$1" id="$2"
  local started=$SECONDS last_phase="" phase=""
  while true; do
    if fetch GET "/api/missions/$id" "" 30 && [[ "$RES_CODE" =~ ^2 ]]; then
      phase=$(jq -r '(.phase // .status // "") | tostring' <<<"$RES_BODY" 2>/dev/null || true)
      if [[ -n "$phase" && "$phase" != "$last_phase" ]]; then
        last_phase="$phase"
        printf '  %s· %s %-6s phase=%s%s%s (%ss)%s\n' \
          "$C_DIM" "$label" "$id" "$C_BOLD" "$phase" "$C_DIM" "$((SECONDS - started))" "$C_RESET"
      fi
      case "$phase" in
        completed|refunded)
          MISSION_BODY="$RES_BODY"
          MISSION_PHASE="$phase"
          return 0
          ;;
        error)
          MISSION_BODY="$RES_BODY"
          MISSION_PHASE="$phase"
          return 1
          ;;
      esac
    fi
    if [[ $((SECONDS - started)) -ge "$POLL_TIMEOUT" ]]; then
      MISSION_BODY="$RES_BODY"
      MISSION_PHASE="timeout"
      return 1
    fi
    sleep "$POLL_INTERVAL"
  done
}

# ------------------------------------------------------------------ display helpers

print_mission_table() { # <mission-body>
  local body="$1"
  if ! jq -e '.tasks | type == "array" and length > 0' >/dev/null 2>&1 <<<"$body"; then
    return 0
  fi
  printf '  %sTasks%s\n' "$C_BOLD" "$C_RESET"
  printf '    %-7s %-11s %-11s %s\n' "TASK" "KIND" "STATUS" "PRICE"
  local tid kind status price
  while IFS=$'\t' read -r tid kind status price; do
    [[ -z "$tid" ]] && continue
    printf '    %-7s %-11s %-11s %s\n' "#$tid" "$kind" "$status" "$price AVAX"
  done < <(jq -r '.tasks[]? | [("\(.taskId)"), (.kind // "-"), (.status // "-"), (.priceAvax // "0")] | @tsv' <<<"$body" 2>/dev/null || true)
}

print_snowtrace_links() { # <mode-label> <mission-id> <mission-body>
  local mode_label="$1" id="$2" body="$3"
  local n_ledger n_tx
  n_ledger=$(jq -r '.ledger | length' <<<"$body" 2>/dev/null || echo 0)
  n_tx=$(jq -r '[.ledger[]? | select((.blockNumber != null) or ((.snowtraceUrl // "") != ""))] | length' <<<"$body" 2>/dev/null || echo 0)

  printf '  %sSnowtrace links — %s (%s)%s\n' "$C_BOLD$C_MAGENTA" "$mode_label" "$id" "$C_RESET"
  if [[ "$n_tx" -gt 0 ]]; then
    local step value url
    while IFS=$'\t' read -r step value url; do
      [[ -z "$step" ]] && continue
      printf '    %-18s %-16s %s%s%s\n' "$step" "$value" "$C_CYAN" "$url" "$C_RESET"
    done < <(jq -r '
      .ledger[]?
      | select((.blockNumber != null) or ((.snowtraceUrl // "") != ""))
      | [.step,
         ((.valueAvax // "0") + " AVAX"),
         (if ((.snowtraceUrl // "") != "") then .snowtraceUrl
          else "https://testnet.snowtrace.io/tx/" + (.txHash // "") end)]
      | @tsv' <<<"$body" 2>/dev/null)
  else
    printf '    %s(hosted ledger is simulated: %s ledger step(s), no per-tx Snowtrace links)%s\n' \
      "$C_DIM" "$n_ledger" "$C_RESET"
    if [[ "$mode_label" == "Mode A" ]]; then
      printf '    %-24s %s%s%s\n' "Audit target (Fuji):" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ACCESS_CONTROL_VAULT_ADDRESS" "$C_RESET"
    fi
    printf '    %-24s %s%s%s\n' "MercuryEscrow (Fuji):" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ESCROW_ADDRESS" "$C_RESET"
    printf '    %-24s %s%s%s\n' "MercuryRegistry (Fuji):" "$C_CYAN" "$SNOWTRACE_ADDRESS/$REGISTRY_ADDRESS" "$C_RESET"
  fi
}

# ------------------------------------------------------------------ mode A

run_mode_a() {
  step "Mode A — Smart-Contract Invariant Verification & Auto-Remediation (AccessControlVault)"

  local payload
  payload=$(jq -n --arg budget "$MODE_A_BUDGET_AVAX" '{
    mode: "audit",
    title: "Audit AccessControlVault",
    prompt: "Audit AccessControlVault: prove the missing access-control finding with a failing Foundry invariant test on the original contract, then patch it and re-verify with the same invariant plus functional tests.",
    budgetAvax: $budget,
    targetId: "access-control-vault"
  }')

  if ! launch_mission "Mode A launch" "$payload"; then
    record_fail "Mode A settled" "not run — launch failed"
    record_fail "Mode A Foundry proof" "not run — launch failed"
    return 1
  fi
  MISSION_A_ID="$LAUNCHED_ID"
  printf '  %sMode A mission ID:%s %s%s%s\n' "$C_BOLD" "$C_RESET" "$C_CYAN$C_BOLD" "$MISSION_A_ID" "$C_RESET"

  if ! poll_mission "Mode A" "$MISSION_A_ID"; then
    local why="timed out after ${POLL_TIMEOUT}s"
    if [[ "$MISSION_PHASE" == "error" ]]; then
      why="phase=error: $(jq -r '.error // "unknown error"' <<<"$MISSION_BODY" 2>/dev/null || echo "unknown error")"
    fi
    record_fail "Mode A settled" "$why"
    record_fail "Mode A Foundry proof" "not evaluated — mission did not settle"
    return 1
  fi

  local body="$MISSION_BODY" phase="$MISSION_PHASE"
  local tasks_total tasks_done spent refunded summary
  tasks_total=$(jq -r '.tasks | length' <<<"$body" 2>/dev/null || echo 0)
  tasks_done=$(jq -r '[.tasks[]? | select((.status | ascii_downcase) == "completed")] | length' <<<"$body" 2>/dev/null || echo 0)
  spent=$(jq -r '.result.spentAvax // "0"' <<<"$body" 2>/dev/null || echo "0")
  refunded=$(jq -r '.result.refundedAvax // "0"' <<<"$body" 2>/dev/null || echo "0")
  summary=$(jq -r '.result.summary // ""' <<<"$body" 2>/dev/null || true)

  print_mission_table "$body"
  if [[ -n "$summary" ]]; then
    info "${C_DIM}$summary${C_RESET}"
  fi

  if [[ "$phase" != "error" && "$tasks_total" -gt 0 && "$tasks_done" -eq "$tasks_total" ]]; then
    record_pass "Mode A settled" "phase=$phase, tasks=$tasks_done/$tasks_total completed, spent=$spent AVAX, refunded=$refunded AVAX"
  else
    record_fail "Mode A settled" "phase=$phase, tasks=$tasks_done/$tasks_total completed"
  fi

  # Foundry proof: real forge runs, invariant fails on original, holds on patched,
  # functional tests pass, no failed checks, finding proven and remediated.
  local proof_json
  proof_json=$(jq -r '
    def forge_reports: [.tasks[]?.verifications[]? | select(.kind == "forge")];
    def passed_check($n): [.tasks[]?.verifications[]?.checks[]? | select(.name == $n and .passed == true)] | length > 0;
    {
      forge_reports: (forge_reports | length),
      forge_failed: ([forge_reports[] | select(.passed != true)] | length),
      checks_failed: ([.tasks[]?.verifications[]?.checks[]? | select(.passed != true)] | length),
      checks_passed: ([.tasks[]?.verifications[]?.checks[]? | select(.passed == true)] | length),
      fail_on_original: passed_check("invariant_fails_on_original"),
      holds_on_patched: passed_check("invariant_holds_on_patched"),
      functional_pass: passed_check("functional_tests_pass_on_patched"),
      findings_proven: ([.findings[]? | select(.proven == true)] | length),
      findings_remediated: ([.findings[]? | select(.remediated == true)] | length)
    }' <<<"$body" 2>/dev/null || true)

  if [[ -z "$proof_json" ]] || ! jq -e . >/dev/null 2>&1 <<<"$proof_json"; then
    record_fail "Mode A Foundry proof" "could not parse verification reports from mission JSON"
    print_snowtrace_links "Mode A" "$MISSION_A_ID" "$body"
    return 1
  fi

  local forge_reports forge_failed checks_failed checks_passed fail_on_original holds_on_patched functional_pass proven remediated
  forge_reports=$(jq -r '.forge_reports' <<<"$proof_json")
  forge_failed=$(jq -r '.forge_failed' <<<"$proof_json")
  checks_failed=$(jq -r '.checks_failed' <<<"$proof_json")
  checks_passed=$(jq -r '.checks_passed' <<<"$proof_json")
  fail_on_original=$(jq -r '.fail_on_original' <<<"$proof_json")
  holds_on_patched=$(jq -r '.holds_on_patched' <<<"$proof_json")
  functional_pass=$(jq -r '.functional_pass' <<<"$proof_json")
  proven=$(jq -r '.findings_proven' <<<"$proof_json")
  remediated=$(jq -r '.findings_remediated' <<<"$proof_json")

  if [[ "$forge_reports" -ge 1 && "$forge_failed" -eq 0 && "$checks_failed" -eq 0 &&
        "$fail_on_original" == "true" && "$holds_on_patched" == "true" && "$functional_pass" == "true" &&
        "$proven" -ge 1 && "$remediated" -ge 1 ]]; then
    record_pass "Mode A Foundry proof" "forge runs=$forge_reports (failed=$forge_failed), checks=$checks_passed passed; invariant_fails_on_original=true, invariant_holds_on_patched=true, functional_tests_pass_on_patched=true; findings proven=$proven, remediated=$remediated"
  else
    record_fail "Mode A Foundry proof" "forge runs=$forge_reports (failed=$forge_failed), checks failed=$checks_failed, fail_on_original=$fail_on_original, holds_on_patched=$holds_on_patched, functional_pass=$functional_pass, proven=$proven, remediated=$remediated"
  fi

  print_snowtrace_links "Mode A" "$MISSION_A_ID" "$body"
  return 0
}

# ------------------------------------------------------------------ mode B

run_mode_b() {
  step "Mode B — General Autonomous Mission (research → build → verify)"

  local payload
  payload=$(jq -n --arg budget "$MODE_B_BUDGET_AVAX" '{
    mode: "mission",
    title: "Build AI Startup Landing Page",
    prompt: "Research three competitors for an AI startup landing page, build the page, verify it works.",
    budgetAvax: $budget
  }')

  if ! launch_mission "Mode B launch" "$payload"; then
    record_fail "Mode B settled" "not run — launch failed"
    record_fail "Mode B verification" "not run — launch failed"
    return 1
  fi
  MISSION_B_ID="$LAUNCHED_ID"
  printf '  %sMode B mission ID:%s %s%s%s\n' "$C_BOLD" "$C_RESET" "$C_CYAN$C_BOLD" "$MISSION_B_ID" "$C_RESET"

  if ! poll_mission "Mode B" "$MISSION_B_ID"; then
    local why="timed out after ${POLL_TIMEOUT}s"
    if [[ "$MISSION_PHASE" == "error" ]]; then
      why="phase=error: $(jq -r '.error // "unknown error"' <<<"$MISSION_BODY" 2>/dev/null || echo "unknown error")"
    fi
    record_fail "Mode B settled" "$why"
    record_fail "Mode B verification" "not evaluated — mission did not settle"
    return 1
  fi

  local body="$MISSION_BODY" phase="$MISSION_PHASE"
  local tasks_total tasks_done spent refunded summary
  tasks_total=$(jq -r '.tasks | length' <<<"$body" 2>/dev/null || echo 0)
  tasks_done=$(jq -r '[.tasks[]? | select((.status | ascii_downcase) == "completed")] | length' <<<"$body" 2>/dev/null || echo 0)
  spent=$(jq -r '.result.spentAvax // "0"' <<<"$body" 2>/dev/null || echo "0")
  refunded=$(jq -r '.result.refundedAvax // "0"' <<<"$body" 2>/dev/null || echo "0")
  summary=$(jq -r '.result.summary // ""' <<<"$body" 2>/dev/null || true)

  print_mission_table "$body"
  if [[ -n "$summary" ]]; then
    info "${C_DIM}$summary${C_RESET}"
  fi

  if [[ "$phase" != "error" && "$tasks_total" -gt 0 && "$tasks_done" -eq "$tasks_total" ]]; then
    record_pass "Mode B settled" "phase=$phase, tasks=$tasks_done/$tasks_total completed, spent=$spent AVAX, refunded=$refunded AVAX"
  else
    record_fail "Mode B settled" "phase=$phase, tasks=$tasks_done/$tasks_total completed"
  fi

  # Structural verification: research + develop tasks, deliverables present,
  # every verification report and check passed.
  local verify_json
  verify_json=$(jq -r '
    {
      kinds: ([.tasks[]?.kind // empty] | join(",")),
      deliverables: ([.deliverables[]?] | length),
      reports: ([.tasks[]?.verifications[]?] | length),
      reports_passed: ([.tasks[]?.verifications[]? | select(.passed == true)] | length),
      checks_passed: ([.tasks[]?.verifications[]?.checks[]? | select(.passed == true)] | length),
      checks_failed: ([.tasks[]?.verifications[]?.checks[]? | select(.passed != true)] | length)
    }' <<<"$body" 2>/dev/null || true)

  if [[ -z "$verify_json" ]] || ! jq -e . >/dev/null 2>&1 <<<"$verify_json"; then
    record_fail "Mode B verification" "could not parse verification reports from mission JSON"
    print_snowtrace_links "Mode B" "$MISSION_B_ID" "$body"
    return 1
  fi

  local kinds deliverables reports reports_passed checks_passed checks_failed
  kinds=$(jq -r '.kinds' <<<"$verify_json")
  deliverables=$(jq -r '.deliverables' <<<"$verify_json")
  reports=$(jq -r '.reports' <<<"$verify_json")
  reports_passed=$(jq -r '.reports_passed' <<<"$verify_json")
  checks_passed=$(jq -r '.checks_passed' <<<"$verify_json")
  checks_failed=$(jq -r '.checks_failed' <<<"$verify_json")

  if [[ "$kinds" == *research* && "$kinds" == *develop* && "$deliverables" -ge 1 &&
        "$reports" -ge 1 && "$reports_passed" -eq "$reports" &&
        "$checks_passed" -ge 1 && "$checks_failed" -eq 0 ]]; then
    record_pass "Mode B verification" "tasks=$kinds, deliverables=$deliverables, reports=$reports_passed/$reports passed, checks=$checks_passed passed / $checks_failed failed"
  else
    record_fail "Mode B verification" "tasks=$kinds, deliverables=$deliverables, reports=$reports_passed/$reports passed, checks=$checks_passed passed / $checks_failed failed"
  fi

  print_snowtrace_links "Mode B" "$MISSION_B_ID" "$body"
  return 0
}

# ------------------------------------------------------------------ summary

print_summary() {
  step "Pass / fail summary"

  printf '  %s%-26s %-6s %s%s\n' "$C_BOLD" "CHECK" "RESULT" "DETAIL" "$C_RESET"
  printf '  %s%-26s %-6s %s%s\n' "$C_DIM" "-----" "------" "------" "$C_RESET"

  local row label status detail
  for row in "${SUMMARY_ROWS[@]}"; do
    IFS=$'\t' read -r label status detail <<<"$row"
    if [[ "$status" == "PASS" ]]; then
      printf '  %-26s %s%-6s%s %s\n' "$label" "$C_GREEN$C_BOLD" "PASS" "$C_RESET" "$detail"
    else
      printf '  %-26s %s%-6s%s %s\n' "$label" "$C_RED$C_BOLD" "FAIL" "$C_RESET" "$detail"
    fi
  done

  printf '\n'
  printf '  %sMission IDs:%s Mode A=%s  Mode B=%s\n' \
    "$C_BOLD" "$C_RESET" "${MISSION_A_ID:-none}" "${MISSION_B_ID:-none}"
  if [[ -n "$MISSION_A_ID" ]]; then
    printf '  %sMode A API:%s %s/api/missions/%s\n' "$C_BOLD" "$C_RESET" "$API_URL" "$MISSION_A_ID"
  fi
  if [[ -n "$MISSION_B_ID" ]]; then
    printf '  %sMode B API:%s %s/api/missions/%s\n' "$C_BOLD" "$C_RESET" "$API_URL" "$MISSION_B_ID"
  fi
  printf '  %sSnowtrace links (Fuji chain %s):%s\n' "$C_BOLD" "$FUJI_CHAIN_ID" "$C_RESET"
  printf '    %-24s %s%s%s\n' "AccessControlVault:" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ACCESS_CONTROL_VAULT_ADDRESS" "$C_RESET"
  printf '    %-24s %s%s%s\n' "MercuryEscrow:" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ESCROW_ADDRESS" "$C_RESET"
  printf '    %-24s %s%s%s\n' "MercuryRegistry:" "$C_CYAN" "$SNOWTRACE_ADDRESS/$REGISTRY_ADDRESS" "$C_RESET"
  printf '    %-24s %s%s%s\n' "AccountingPool:" "$C_CYAN" "$SNOWTRACE_ADDRESS/$ACCOUNTING_POOL_ADDRESS" "$C_RESET"

  local total=$((CHECKS_PASSED + CHECKS_FAILED))
  printf '  %sChecks:%s %s (%s%d passed%s, %s%d failed%s)  ·  elapsed %ss\n' \
    "$C_BOLD" "$C_RESET" "$total" \
    "$C_GREEN" "$CHECKS_PASSED" "$C_RESET" \
    "$C_RED$C_BOLD" "$CHECKS_FAILED" "$C_RESET" "$ELAPSED"

  if [[ "$CHECKS_FAILED" -eq 0 ]]; then
    printf '\n  %s%s  JUDGE DEMO: PASS  %s\n\n' "$C_GREEN" "$C_BOLD" "$C_RESET"
    return 0
  fi
  printf '\n  %s%s  JUDGE DEMO: FAIL  %s\n\n' "$C_RED" "$C_BOLD" "$C_RESET"
  return 1
}

# ------------------------------------------------------------------ main

main() {
  local started=$SECONDS
  banner
  require_tools

  local health_ok=1
  if check_health; then
    health_ok=1
    describe_engine_mode
  else
    health_ok=0
  fi

  print_fuji_contracts

  if [[ "$health_ok" -eq 1 ]]; then
    run_mode_a || true
    run_mode_b || true
  else
    record_fail "Mode A launch" "not run — health check failed"
    record_fail "Mode A settled" "not run — health check failed"
    record_fail "Mode A Foundry proof" "not run — health check failed"
    record_fail "Mode B launch" "not run — health check failed"
    record_fail "Mode B settled" "not run — health check failed"
    record_fail "Mode B verification" "not run — health check failed"
  fi

  ELAPSED=$((SECONDS - started))

  if print_summary; then
    exit 0
  fi
  exit 1
}

main "$@"
