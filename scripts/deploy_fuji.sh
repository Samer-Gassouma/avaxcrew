#!/usr/bin/env bash
# deploy_fuji.sh - Deploy MERCURY contracts to Avalanche Fuji testnet
# Usage: ./scripts/deploy_fuji.sh [--simulate]
# Requires: backend/.env with BUYER_PRIVATE_KEY, FUJI_RPC_URL

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"
CONTRACTS_DIR="$ROOT_DIR/contracts"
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

SIMULATE=false
if [[ "${1:-}" == "--simulate" ]]; then
    SIMULATE=true
    log_info "Running in SIMULATION mode (dry run)"
fi

# Check prerequisites
if [[ ! -f "$BACKEND_ENV" ]]; then
    log_error "backend/.env not found. Create it with required variables."
    exit 1
fi

# Load environment
set -a
source "$BACKEND_ENV"
set +a

# Validate required vars
required_vars=("BUYER_PRIVATE_KEY" "FUJI_RPC_URL" "CHAIN_ID")
for var in "${required_vars[@]}"; do
    if [[ -z "${!var:-}" ]]; then
        log_error "Required environment variable $var not set in backend/.env"
        exit 1
    fi
done

if [[ "$CHAIN_ID" != "43113" ]]; then
    log_warn "CHAIN_ID is $CHAIN_ID, expected 43113 (Fuji)"
fi

# Check Foundry
FORGE_BIN="${FORGE_BIN:-~/.foundry/bin/forge}"
if ! command -v "$FORGE_BIN" &> /dev/null; then
    log_error "forge not found at $FORGE_BIN. Install Foundry: https://book.getfoundry.sh/getting-started/installation"
    exit 1
fi

log_info "Using forge: $($FORGE_BIN --version)"

cd "$CONTRACTS_DIR"

# Build
log_info "Building contracts..."
$FORGE_BIN build

# Deploy
if [[ "$SIMULATE" == "true" ]]; then
    log_info "Simulating deployment to Fuji..."
    $FORGE_BIN script script/DeployMercury.s.sol \
        --rpc-url "$FUJI_RPC_URL" \
        --private-key "$BUYER_PRIVATE_KEY" \
        --slow \
        --via-ir
else
    log_info "Deploying to Fuji (broadcast)..."
    $FORGE_BIN script script/DeployMercury.s.sol \
        --rpc-url "$FUJI_RPC_URL" \
        --private-key "$BUYER_PRIVATE_KEY" \
        --broadcast \
        --verify \
        --verifier-url "https://api.routescan.io/v2/network/testnet/evm/43113/etherscan" \
        --slow \
        --via-ir
fi

log_success "Deployment script completed"

# If not simulate, show addresses
if [[ "$SIMULATE" == "false" ]]; then
    log_info "Check broadcast/ directory for deployed addresses"
    log_info "Update backend/.env with MERCURY_REGISTRY_ADDRESS and MERCURY_ESCROW_ADDRESS"
fi