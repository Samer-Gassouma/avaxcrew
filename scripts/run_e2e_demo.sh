#!/usr/bin/env bash
# run_e2e_demo.sh - Run end-to-end demo missions against the MERCURY backend
# Usage: ./scripts/run_e2e_demo.sh [mode-a|mode-b|all] [backend-url]
# Default: runs both modes against http://localhost:8000

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"
DEMO_DIR="$ROOT_DIR/demo"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
CYAN='\033[0;36m'
NC='\033[0m'

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_success() { echo -e "${GREEN}[SUCCESS]${NC} $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; }
log_error() { echo -e "${RED}[ERROR]${NC} $*"; }
log_step() { echo -e "${CYAN}[STEP]${NC} $*"; }

MODE="${1:-all}"
BACKEND_URL="${2:-http://localhost:8000}"

# Demo preset files
MODE_A_VAULT="$DEMO_DIR/presets/mode-a-audit-access-control-vault.json"
MODE_A_POOL="$DEMO_DIR/presets/mode-a-audit-accounting-pool.json"
MODE_B_LANDING="$DEMO_DIR/presets/mode-b-mission-landing-page.json"

# Check backend health
check_backend() {
    log_info "Checking backend at $BACKEND_URL..."
    if ! curl -s "$BACKEND_URL/api/health" | grep -q '"ok":true'; then
        log_error "Backend not healthy at $BACKEND_URL"
        log_info "Start it with: ./scripts/start_all.sh"
        exit 1
    fi
    log_success "Backend is healthy"
}

# Submit a mission and return missionId
submit_mission() {
    local preset_file="$1"
    local mode_name="$2"
    
    log_step "Submitting $mode_name mission..."
    log_info "Preset: $preset_file"
    
    if [[ ! -f "$preset_file" ]]; then
        log_error "Preset file not found: $preset_file"
        return 1
    fi
    
    local response
    response=$(curl -s -X POST "$BACKEND_URL/api/missions" \
        -H "Content-Type: application/json" \
        -d @"$preset_file" \
        -w "\n%{http_code}")
    
    local http_code
    http_code=$(echo "$response" | tail -n1)
    local body
    body=$(echo "$response" | head -n-1)
    
    if [[ "$http_code" != "202" ]]; then
        log_error "Failed to submit mission (HTTP $http_code)"
        echo "$body" | jq . 2>/dev/null || echo "$body"
        return 1
    fi
    
    local mission_id
    mission_id=$(echo "$body" | jq -r '.missionId // empty')
    local ws_url
    ws_url=$(echo "$body" | jq -r '.wsUrl // empty')
    
    if [[ -z "$mission_id" ]]; then
        log_error "No missionId in response"
        echo "$body" | jq . 2>/dev/null || echo "$body"
        return 1
    fi
    
    log_success "Mission created: $mission_id"
    log_info "WebSocket: $BACKEND_URL$ws_url"
    echo "$mission_id"
}

# Monitor mission via WebSocket (simplified - just polls REST for demo)
monitor_mission() {
    local mission_id="$1"
    local timeout="${2:-120}"
    
    log_step "Monitoring mission $mission_id (timeout: ${timeout}s)..."
    
    local start_time
    start_time=$(date +%s)
    local last_seq=0
    
    while true; do
        local elapsed
        elapsed=$(($(date +%s) - start_time))
        if [[ $elapsed -gt $timeout ]]; then
            log_warn "Monitoring timeout after ${timeout}s"
            return 1
        fi
        
        # Fetch mission status
        local mission
        mission=$(curl -s "$BACKEND_URL/api/missions/$mission_id" 2>/dev/null || echo '{}')
        
        local phase
        phase=$(echo "$mission" | jq -r '.phase // "unknown"')
        
        # Fetch new events
        local events
        events=$(curl -s "$BACKEND_URL/api/missions/$mission_id/events?after=$last_seq" 2>/dev/null || echo '{"events":[]}')
        local new_events
        new_events=$(echo "$events" | jq -c '.events[]?' 2>/dev/null || true)
        
        if [[ -n "$new_events" ]]; then
            while IFS= read -r event; do
                [[ -z "$event" ]] && continue
                local seq type message
                seq=$(echo "$event" | jq -r '.seq')
                type=$(echo "$event" | jq -r '.type')
                message=$(echo "$event" | jq -r '.message // .data // ""')
                last_seq=$seq
                log_info "  [$type] $message"
            done <<< "$new_events"
        fi
        
        case "$phase" in
            "completed")
                log_success "Mission completed!"
                local summary spent refunded
                summary=$(echo "$mission" | jq -r '.summary // "Done"')
                spent=$(echo "$mission" | jq -r '.spentAvax // "?"')
                refunded=$(echo "$mission" | jq -r '.refundedAvax // "?"')
                log_info "Summary: $summary"
                log_info "Spent: $spent AVAX | Refunded: $refunded AVAX"
                return 0
                ;;
            "error")
                log_error "Mission failed"
                echo "$mission" | jq . 2>/dev/null || echo "$mission"
                return 1
                ;;
            "running"|"planning"|"executing")
                # Still running
                ;;
            *)
                log_info "Phase: $phase"
                ;;
        esac
        
        sleep 3
    done
}

# Run Mode A demo
run_mode_a() {
    local preset="$1"
    local name="$2"
    
    echo ""
    echo "═══════════════════════════════════════════════════════════════"
    echo "  MODE A: $name"
    echo "═══════════════════════════════════════════════════════════════"
    
    local mission_id
    mission_id=$(submit_mission "$preset" "Mode A ($name)")
    [[ -z "$mission_id" ]] && return 1
    
    monitor_mission "$mission_id" 180
}

# Run Mode B demo
run_mode_b() {
    echo ""
    echo "═══════════════════════════════════════════════════════════════"
    echo "  MODE B: Build AI Startup Landing Page"
    echo "═══════════════════════════════════════════════════════════════"
    
    local mission_id
    mission_id=$(submit_mission "$MODE_B_LANDING" "Mode B")
    [[ -z "$mission_id" ]] && return 1
    
    monitor_mission "$mission_id" 180
}

# Main
main() {
    echo "═══════════════════════════════════════════════════════════════"
    echo "  MERCURY End-to-End Demo Runner"
    echo "═══════════════════════════════════════════════════════════════"
    echo "  Mode: $MODE"
    echo "  Backend: $BACKEND_URL"
    echo "═══════════════════════════════════════════════════════════════"
    echo ""
    
    # Check dependencies
    for cmd in curl jq; do
        if ! command -v "$cmd" &> /dev/null; then
            log_error "$cmd not found. Please install it."
            exit 1
        fi
    done
    
    check_backend
    
    case "$MODE" in
        mode-a)
            run_mode_a "$MODE_A_VAULT" "AccessControlVault" || exit 1
            run_mode_a "$MODE_A_POOL" "AccountingPool" || exit 1
            ;;
        mode-b)
            run_mode_b || exit 1
            ;;
        all)
            run_mode_a "$MODE_A_VAULT" "AccessControlVault" || exit 1
            run_mode_a "$MODE_A_POOL" "AccountingPool" || exit 1
            run_mode_b || exit 1
            ;;
        *)
            log_error "Unknown mode: $MODE. Use: mode-a, mode-b, or all"
            exit 1
            ;;
    esac
    
    echo ""
    echo "═══════════════════════════════════════════════════════════════"
    log_success "All demo missions completed successfully!"
    echo "═══════════════════════════════════════════════════════════════"
}

main "$@"