#!/usr/bin/env bash
# e2e_live.sh - Live end-to-end test for the MERCURY Rust backend.
#
# Boots the mercury server on a test port (default 8799, override with
# MERCURY_E2E_PORT), then exercises:
#   GET  /health        - liveness
#   GET  /api/agents    - registered agents + reputation scores
#   POST /api/missions  - Mode A: Solidity audit -> patch -> verify -> settle
#   POST /api/missions  - Mode B: universal research -> build -> verify mission
#   GET  /api/missions  - mission history
#   GET  /api/ledger    - escrow ledger across missions
#
# Exits 0 only if every assertion passes. The server always runs in simulated
# mode (no chain RPC or real payments needed).
#
# Usage: ./tests/e2e_live.sh

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
BACKEND_DIR="$REPO_ROOT/backend"
PORT="${MERCURY_E2E_PORT:-8799}"
BASE_URL="http://127.0.0.1:${PORT}"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m'

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_pass() { echo -e "${GREEN}[PASS]${NC} $*"; }
log_fail() { echo -e "${RED}[FAIL]${NC} $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; }

# Assertion bookkeeping: a failing assertion records a FAIL but does not
# abort the run, so the whole suite always reports every failure.
TOTAL=0
FAILS=0

ok() {
    TOTAL=$((TOTAL + 1))
    log_pass "$1"
}

fail() {
    TOTAL=$((TOTAL + 1))
    FAILS=$((FAILS + 1))
    log_fail "$1"
}

assert_eq() { # <description> <actual> <expected>
    if [[ "$2" == "$3" ]]; then
        ok "$1"
    else
        fail "$1 (expected [$3], got [$2])"
    fi
}

assert_jq() { # <description> <json> <jq filter> [extra jq args...]
    local desc="$1" json="$2" filter="$3"
    shift 3
    if echo "$json" | jq -e "$filter" "$@" >/dev/null 2>&1; then
        ok "$desc"
    else
        fail "$desc (filter: $filter)"
    fi
}

for cmd in curl jq cargo; do
    if ! command -v "$cmd" &> /dev/null; then
        log_fail "$cmd not found on PATH"
        exit 1
    fi
done

# ---- Boot the server --------------------------------------------------------

BINARY="$BACKEND_DIR/target/debug/mercury"
if [[ ! -x "$BINARY" ]]; then
    log_info "Building backend (cargo build)..."
    (cd "$BACKEND_DIR" && cargo build) || {
        log_fail "cargo build failed"
        exit 1
    }
fi

if curl -s -o /dev/null --max-time 1 "$BASE_URL/health"; then
    log_fail "port $PORT already serves a server; set MERCURY_E2E_PORT to a free port"
    exit 1
fi

SERVER_LOG="$(mktemp)"
SERVER_PID=""
cleanup() {
    if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
    fi
    rm -f "$SERVER_LOG"
}
trap cleanup EXIT

log_info "Starting mercury server on $BASE_URL (simulated mode)..."
MERCURY_FORCE_SIMULATED=1 \
    MERCURY_BID_DELAY_MS=0 \
    MERCURY_PORT="$PORT" \
    LLM_PROVIDER=none \
    "$BINARY" serve --port "$PORT" >"$SERVER_LOG" 2>&1 &
SERVER_PID=$!

READY=0
for _ in $(seq 1 100); do
    if curl -s --max-time 1 "$BASE_URL/health" 2>/dev/null | grep -q '"ok":true'; then
        READY=1
        break
    fi
    if ! kill -0 "$SERVER_PID" 2>/dev/null; then
        log_fail "server exited during startup"
        tail -n 20 "$SERVER_LOG" || true
        exit 1
    fi
    sleep 0.1
done
if [[ "$READY" -ne 1 ]]; then
    log_fail "server did not become healthy within 10s"
    tail -n 20 "$SERVER_LOG" || true
    exit 1
fi
ok "server booted and healthy on port $PORT"

# ---- GET /health ------------------------------------------------------------

HEALTH_RAW=$(curl -s -w '\n%{http_code}' --max-time 5 "$BASE_URL/health")
HEALTH_BODY=$(echo "$HEALTH_RAW" | sed '$d')
HEALTH_CODE=$(echo "$HEALTH_RAW" | tail -n 1)
assert_eq "GET /health responds 200" "$HEALTH_CODE" "200"
assert_jq "GET /health reports ok:true" "$HEALTH_BODY" '.ok == true'
assert_jq "GET /health reports Fuji chainId" "$HEALTH_BODY" '.chainId == 43113'

# ---- GET /api/agents (reputation surface) -----------------------------------

AGENTS=$(curl -s --max-time 5 "$BASE_URL/api/agents")
assert_jq "GET /api/agents returns 3 agents" "$AGENTS" '.agents | length == 3'
assert_jq "GET /api/agents covers researcher/developer/verifier" "$AGENTS" \
    '([.agents[].role] | sort) == ["developer", "researcher", "verifier"]'
assert_jq "GET /api/agents agents are active" "$AGENTS" \
    '[.agents[].active] | all'
assert_jq "GET /api/agents exposes reputationScore 0..1000 for every agent" "$AGENTS" \
    '[.agents[].reputationScore | type == "number" and . >= 0 and . <= 1000] | all'
assert_jq "GET /api/agents sorted by reputation desc" "$AGENTS" \
    '([.agents[].reputationScore]) == ([.agents[].reputationScore] | sort | reverse)'

# ---- Helpers -----------------------------------------------------------------

# POST a mission body, echoing "<json-body>\n<http-code>".
post_mission() {
    curl -s -w '\n%{http_code}' --max-time 10 \
        -X POST "$BASE_URL/api/missions" \
        -H 'Content-Type: application/json' \
        -d "$1"
}

# Poll a mission until it settles (or errors). Echoes the final JSON detail.
# Returns 0 on settled, 2 on error, 1 on timeout.
wait_mission() {
    local id="$1" i m status
    for i in $(seq 1 300); do
        m=$(curl -s --max-time 3 "$BASE_URL/api/missions/$id" 2>/dev/null || true)
        [[ -z "$m" ]] && { sleep 0.1; continue; }
        status=$(echo "$m" | jq -r '.status // "unknown"')
        if [[ "$status" == "settled" ]]; then
            echo "$m"
            return 0
        fi
        if [[ "$status" == "error" ]]; then
            echo "$m"
            return 2
        fi
        sleep 0.1
    done
    return 1
}

# ---- Mode A: Solidity audit -> patch -> verify -> settle ---------------------

log_info "Running Mode A (audit) mission..."
MODE_A_RAW=$(post_mission '{"mode":"audit","prompt":"Audit AccessControlVault for missing access-control checks and patch them","budgetAvax":"0.2","targetId":"access-control-vault"}')
MODE_A_BODY=$(echo "$MODE_A_RAW" | sed '$d')
MODE_A_CODE=$(echo "$MODE_A_RAW" | tail -n 1)
assert_eq "POST Mode A mission responds 202" "$MODE_A_CODE" "202"
A_ID=$(echo "$MODE_A_BODY" | jq -r '.missionId // empty')
assert_jq "POST Mode A returns a missionId" "$MODE_A_BODY" '.missionId | type == "string"'
assert_jq "POST Mode A returns wsUrl" "$MODE_A_BODY" '.wsUrl == "/ws"'

MODE_A=$(wait_mission "$A_ID")
A_RC=$?
if [[ "$A_RC" -eq 0 ]]; then
    ok "Mode A mission settled"
elif [[ "$A_RC" -eq 2 ]]; then
    fail "Mode A mission ended in error state"
    echo "$MODE_A" | jq . || true
else
    fail "Mode A mission did not settle within 30s"
fi

if [[ "$A_RC" -eq 0 ]]; then
    assert_jq "Mode A phase is completed" "$MODE_A" '.phase == "completed"'
    assert_jq "Mode A mode is audit" "$MODE_A" '.mode == "audit"'
    assert_jq "Mode A plans 2 tasks (audit + remediate)" "$MODE_A" '.tasks | length == 2'
    assert_jq "Mode A task kinds are audit/remediate" "$MODE_A" \
        '([.tasks[].kind] | sort) == ["audit", "remediate"]'
    assert_jq "Mode A audit task assigned to researcher" "$MODE_A" \
        '.tasks[0].specialist != null and .tasks[0].priceAvax == "0.1"'
    assert_jq "Mode A all tasks completed" "$MODE_A" \
        '[.tasks[].status] | all(. == "Completed")'
    assert_jq "Mode A produces 2 deliverables" "$MODE_A" '.deliverables | length == 2'
    assert_jq "Mode A audit deliverable reviews privileged calls" "$MODE_A" \
        '.deliverables[0].content | contains("Review privileged calls")'
    assert_jq "Mode A patch deliverable guards privileged calls" "$MODE_A" \
        '.deliverables[1].content | contains("Guard privileged calls")'
    assert_jq "Mode A verification passed" "$MODE_A" \
        '.deliverables[0].deliverableHash | startswith("0x")'
    assert_jq "Mode A result spends full budget" "$MODE_A" '.result.spentAvax == "0.2"'
    assert_jq "Mode A result refunds nothing" "$MODE_A" '.result.refundedAvax == "0"'
    assert_jq "Mode A mission ledger holds 2 settlements" "$MODE_A" '.ledger | length == 2'
    assert_jq "Mode A ledger is fully simulated" "$MODE_A" '.simulated == true'
    assert_jq "Mode A ledger entries are task.settled with tx hash" "$MODE_A" \
        '[.ledger[] | .step == "task.settled" and (.txHash | startswith("0x")) and (.snowtraceUrl | contains("snowtrace.io"))] | all'
fi

# ---- Mode B: universal research -> build -> verify mission -------------------

log_info "Running Mode B (mission) mission..."
MODE_B_RAW=$(post_mission '{"mode":"mission","prompt":"Build a landing page for an AI startup","budgetAvax":"0.3"}')
MODE_B_BODY=$(echo "$MODE_B_RAW" | sed '$d')
MODE_B_CODE=$(echo "$MODE_B_RAW" | tail -n 1)
assert_eq "POST Mode B mission responds 202" "$MODE_B_CODE" "202"
B_ID=$(echo "$MODE_B_BODY" | jq -r '.missionId // empty')
assert_jq "POST Mode B returns a missionId" "$MODE_B_BODY" '.missionId | type == "string"'
assert_jq "POST Mode B returns wsUrl" "$MODE_B_BODY" '.wsUrl == "/ws"'

MODE_B=$(wait_mission "$B_ID")
B_RC=$?
if [[ "$B_RC" -eq 0 ]]; then
    ok "Mode B mission settled"
elif [[ "$B_RC" -eq 2 ]]; then
    fail "Mode B mission ended in error state"
    echo "$MODE_B" | jq . || true
else
    fail "Mode B mission did not settle within 30s"
fi

if [[ "$B_RC" -eq 0 ]]; then
    assert_jq "Mode B phase is completed" "$MODE_B" '.phase == "completed"'
    assert_jq "Mode B mode is mission" "$MODE_B" '.mode == "mission"'
    assert_jq "Mode B plans 3 tasks (research/develop/verify)" "$MODE_B" '.tasks | length == 3'
    assert_jq "Mode B task kinds are research/develop/verify" "$MODE_B" \
        '([.tasks[].kind] | sort) == ["develop", "research", "verify"]'
    assert_jq "Mode B verify task assigned to verifier" "$MODE_B" \
        '.tasks[2].specialist != null'
    assert_jq "Mode B all tasks completed" "$MODE_B" \
        '[.tasks[].status] | all(. == "Completed")'
    assert_jq "Mode B produces 3 deliverables" "$MODE_B" '.deliverables | length == 3'
    assert_jq "Mode B research deliverable analyses inputs" "$MODE_B" \
        '.deliverables[0].content | contains("Identify inputs")'
    assert_jq "Mode B verify deliverable exercises invalid inputs" "$MODE_B" \
        '.deliverables[2].content | contains("exercise invalid inputs")'
    assert_jq "Mode B result spends full budget" "$MODE_B" '.result.spentAvax == "0.3"'
    assert_jq "Mode B result refunds nothing" "$MODE_B" '.result.refundedAvax == "0"'
    assert_jq "Mode B mission ledger holds 3 settlements" "$MODE_B" '.ledger | length == 3'
    assert_jq "Mode B ledger is fully simulated" "$MODE_B" '.simulated == true'
    assert_jq "Mode B ledger entries carry tx hashes" "$MODE_B" \
        '[.ledger[] | .step == "task.settled" and (.txHash | startswith("0x"))] | all'
fi

# ---- GET /api/missions history ----------------------------------------------

if [[ "$A_RC" -eq 0 && "$B_RC" -eq 0 ]]; then
    MISSIONS=$(curl -s --max-time 5 "$BASE_URL/api/missions")
    assert_jq "GET /api/missions lists both missions" "$MISSIONS" \
        '[.missions[].id] | index($a) != null and index($b) != null' \
        --arg a "$A_ID" --arg b "$B_ID"
else
    fail "GET /api/missions history check skipped (missions did not settle)"
fi

# ---- GET /api/ledger across missions -----------------------------------------

if [[ "$A_RC" -eq 0 && "$B_RC" -eq 0 ]]; then
    LEDGER=$(curl -s --max-time 5 "$BASE_URL/api/ledger")
    assert_jq "GET /api/ledger aggregates 5 settlements (2 + 3)" "$LEDGER" \
        '.ledger | length == 5'
    assert_jq "GET /api/ledger attributes 2 entries to Mode A" "$LEDGER" \
        '[.ledger[] | select(.missionId == $id)] | length == 2' --arg id "$A_ID"
    assert_jq "GET /api/ledger attributes 3 entries to Mode B" "$LEDGER" \
        '[.ledger[] | select(.missionId == $id)] | length == 3' --arg id "$B_ID"
    assert_jq "GET /api/ledger entries are simulated settlements" "$LEDGER" \
        '[.ledger[] | .step == "task.settled" and .simulated == true] | all'
else
    fail "GET /api/ledger aggregate check skipped (missions did not settle)"
fi

# ---- Summary -----------------------------------------------------------------

echo ""
echo "=========================================="
echo "  e2e_live.sh summary"
echo "=========================================="
echo "  Assertions: $TOTAL"
echo -e "  Passed:     ${GREEN}$((TOTAL - FAILS))${NC}"
echo -e "  Failed:     ${RED}$FAILS${NC}"
echo "=========================================="

if [[ "$FAILS" -eq 0 ]]; then
    log_info "All assertions passed"
    exit 0
fi
log_fail "$FAILS assertion(s) failed"
exit 1
