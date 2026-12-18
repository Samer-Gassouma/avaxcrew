#!/usr/bin/env bash
# check_balances.sh - Check Fuji AVAX balances for MERCURY demo wallets
# Usage: ./scripts/check_balances.sh
# Requires: cast (from Foundry), FUJI_RPC_URL in backend/.env or env

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"
BACKEND_ENV="$ROOT_DIR/backend/.env"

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

# Load RPC URL
if [[ -f "$BACKEND_ENV" ]]; then
    set -a
    source "$BACKEND_ENV"
    set +a
fi

RPC_URL="${FUJI_RPC_URL:-https://api.avax-test.network/ext/bc/C/rpc}"

# Check cast
if ! command -v cast &> /dev/null; then
    log_error "cast not found. Install Foundry: https://book.getfoundry.sh/getting-started/installation"
    exit 1
fi

# MERCURY demo wallet addresses (from CONTEXT.md)
declare -A WALLETS=(
    ["Buyer / Orchestrator"]="0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8"
    ["Researcher (Auditor)"]="0x593E9e246277a413CaD5A1fc4cD87391604461aB"
    ["Developer (Patcher)"]="0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7"
    ["Verifier"]="0x375D6b9161C1Cd82129d2AE989a162E4B7084809"
)

echo "═══════════════════════════════════════════════════════════════"
echo "  MERCURY Demo Wallet Balances - Avalanche Fuji (Chain 43113)"
echo "═══════════════════════════════════════════════════════════════"
echo "  RPC: $RPC_URL"
echo ""

# Check block number
BLOCK=$(cast block-number --rpc-url "$RPC_URL" 2>/dev/null || echo "?")
echo "  Current block: $BLOCK"
echo ""

printf "  %-30s %20s   %s\n" "ROLE" "BALANCE (AVAX)" "ADDRESS"
printf "  %s\n" "──────────────────────────────────────────────────────────────────────────────"

for role in "Buyer / Orchestrator" "Researcher (Auditor)" "Developer (Patcher)" "Verifier"; do
    addr="${WALLETS[$role]}"
    balance_wei=$(cast balance "$addr" --rpc-url "$RPC_URL" 2>/dev/null || echo "0")
    balance_avax=$(cast --to-unit "$balance_wei" ether 2>/dev/null || echo "0")
    printf "  %-30s %20s   %s\n" "$role" "$balance_avax" "$addr"
done

echo ""
echo "═══════════════════════════════════════════════════════════════"
echo "  Faucet: https://go.team1.network/faucet"
echo "  Explorer: https://testnet.snowtrace.io"
echo "═══════════════════════════════════════════════════════════════"