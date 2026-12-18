#!/usr/bin/env bash
# start_all.sh - Start MERCURY backend and frontend for local demo
# Usage: ./scripts/start_all.sh
# Starts backend on port 8000 and frontend on port 3000

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"
BACKEND_DIR="$ROOT_DIR/backend"
FRONTEND_DIR="$ROOT_DIR/frontend"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m'

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_success() { echo -e "${GREEN}[SUCCESS]${NC} $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; }
log_error() { echo -e "${RED}[ERROR]${NC} $*"; }

# Cleanup on exit
cleanup() {
    log_info "Shutting down..."
    [[ -n "${BACKEND_PID:-}" ]] && kill "$BACKEND_PID" 2>/dev/null || true
    [[ -n "${FRONTEND_PID:-}" ]] && kill "$FRONTEND_PID" 2>/dev/null || true
    exit 0
}
trap cleanup INT TERM

# Check backend
if [[ ! -f "$BACKEND_DIR/Cargo.toml" ]]; then
    log_error "Backend not found at $BACKEND_DIR. Run setup first."
    exit 1
fi

if [[ ! -f "$BACKEND_DIR/.env" ]]; then
    log_warn "backend/.env not found. Backend will run in 'chain offline' mode."
fi

# Check frontend
if [[ ! -f "$FRONTEND_DIR/package.json" ]]; then
    log_error "Frontend not found at $FRONTEND_DIR. Run setup first."
    exit 1
fi

log_info "Starting MERCURY demo stack..."

# Start backend
log_info "Starting backend on port 8000..."
cd "$BACKEND_DIR"
if [[ ! -d "target" ]]; then
    log_info "Building backend (first run)..."
    cargo build
fi
cargo run -- serve &
BACKEND_PID=$!
log_success "Backend started (PID: $BACKEND_PID)"

# Wait for backend health
log_info "Waiting for backend health check..."
for i in {1..30}; do
    if curl -s http://localhost:8000/api/health >/dev/null 2>&1; then
        log_success "Backend is healthy"
        break
    fi
    sleep 1
    [[ $i -eq 30 ]] && log_warn "Backend health check timed out (continuing anyway)"
done

# Start frontend
log_info "Starting frontend on port 3000..."
cd "$FRONTEND_DIR"
if [[ ! -d "node_modules" ]]; then
    log_info "Installing frontend dependencies..."
    npm ci
fi
npm run dev &
FRONTEND_PID=$!
log_success "Frontend started (PID: $FRONTEND_PID)"

echo ""
echo "═══════════════════════════════════════════════════════════════"
echo "  MERCURY Demo Stack Running"
echo "═══════════════════════════════════════════════════════════════"
echo "  Backend API:  http://localhost:8000"
echo "  Frontend:     http://localhost:3000"
echo "  API Health:   http://localhost:8000/api/health"
echo "  API Status:   http://localhost:8000/api/status"
echo "  Presets:      http://localhost:8000/api/presets"
echo "═══════════════════════════════════════════════════════════════"
echo ""
log_info "Press Ctrl+C to stop all services"
echo ""

# Wait for processes
wait $BACKEND_PID $FRONTEND_PID