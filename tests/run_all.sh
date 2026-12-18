#!/usr/bin/env bash
# MERCURY QA Test Suite Runner
# Runs all test suites: contracts (fuzz/invariant), backend API/WS, frontend smoke, E2E

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_pass() { echo -e "${GREEN}[PASS]${NC} $*"; }
log_fail() { echo -e "${RED}[FAIL]${NC} $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; }

# Test results tracking
TESTS_RUN=0
TESTS_PASSED=0
TESTS_FAILED=0
FAILED_SUITES=()

run_test_suite() {
    local name="$1"
    local cmd="$2"
    local workdir="${3:-$SCRIPT_DIR}"

    TESTS_RUN=$((TESTS_RUN + 1))
    log_info "Running: $name"

    if (cd "$workdir" && eval "$cmd"); then
        log_pass "$name"
        TESTS_PASSED=$((TESTS_PASSED + 1))
        return 0
    else
        log_fail "$name"
        TESTS_FAILED=$((TESTS_FAILED + 1))
        FAILED_SUITES+=("$name")
        return 1
    fi
}

main() {
    echo "=========================================="
    echo "  MERCURY QA Test Suite"
    echo "=========================================="
    echo ""

    # 1. Contracts: baseline tests (from contracts/)
    log_info "=== Contracts: Baseline Tests ==="
    run_test_suite "Contracts: Forge Tests (baseline)" \
        "cd '$REPO_ROOT/contracts' && ~/.foundry/bin/forge test -vv"

    # 2. Contracts: Fuzz & Invariant tests (from tests/contracts/)
    log_info "=== Contracts: Fuzz & Invariant Tests ==="
    run_test_suite "Contracts: Fuzz/Invariant Tests" \
        "cd '$SCRIPT_DIR/contracts' && forge test --fuzz-runs 1000 --invariant-runs 1000 --invariant-depth 50 -vv"

    # 3. Backend: API Schema Tests
    log_info "=== Backend: API Schema Tests ==="
    if command -v pytest &> /dev/null; then
        run_test_suite "Backend: API Schema Tests" \
            "cd '$SCRIPT_DIR/backend' && pip install -q -r requirements.txt && pytest test_api_schema.py -v"
    else
        log_warn "pytest not found, skipping backend API tests"
    fi

    # 4. Backend: WebSocket Tests
    log_info "=== Backend: WebSocket Tests ==="
    if command -v pytest &> /dev/null; then
        run_test_suite "Backend: WebSocket Tests" \
            "cd '$SCRIPT_DIR/backend' && pytest test_websocket.py -v"
    else
        log_warn "pytest not found, skipping backend WebSocket tests"
    fi

    # 5. Frontend: Build & Route Smoke Tests
    log_info "=== Frontend: Build & Route Smoke Tests ==="
    if [ -d "$REPO_ROOT/frontend/node_modules" ] || [ -f "$REPO_ROOT/frontend/package-lock.json" ]; then
        run_test_suite "Frontend: Playwright Smoke Tests" \
            "cd '$SCRIPT_DIR/frontend' && npm ci --silent && npx playwright install --with-deps chromium >/dev/null 2>&1 && npx playwright test --reporter=line"
    else
        log_warn "Frontend dependencies not installed, skipping frontend tests"
    fi

    # 6. E2E Verification Checklist (informational)
    log_info "=== E2E Verification Checklist ==="
    run_test_suite "E2E: Checklist Generation" \
        "cd '$SCRIPT_DIR' && cat E2E_CHECKLIST.md >/dev/null"

    # Summary
    echo ""
    echo "=========================================="
    echo "  Test Summary"
    echo "=========================================="
    echo "Total suites: $TESTS_RUN"
    echo -e "Passed: ${GREEN}$TESTS_PASSED${NC}"
    echo -e "Failed: ${RED}$TESTS_FAILED${NC}"

    if [ $TESTS_FAILED -gt 0 ]; then
        echo ""
        echo "Failed suites:"
        for suite in "${FAILED_SUITES[@]}"; do
            echo "  - $suite"
        done
        exit 1
    else
        echo ""
        log_pass "All test suites passed!"
        exit 0
    fi
}

main "$@"
