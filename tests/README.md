# MERCURY QA Test Suite

This directory contains all QA and testing infrastructure for the MERCURY project.

## Structure

```
tests/
├── README.md              # This file
├── run_all.sh             # Main test runner (executes all suites)
├── E2E_CHECKLIST.md       # End-to-end verification checklist
├── QA_REPORT.md           # QA report template
├── backend/               # Backend API & WebSocket tests (pytest)
│   ├── conftest.py        # Pytest fixtures
│   ├── requirements.txt   # Python dependencies
│   ├── test_api_schema.py # REST API schema verification
│   └── test_websocket.py  # WebSocket protocol verification
├── frontend/              # Frontend smoke tests (Playwright)
│   ├── package.json       # Node dependencies
│   ├── playwright.config.ts
│   └── tests/
│       └── build-and-routes.spec.ts
└── contracts/             # Contract fuzz & invariant tests (Foundry)
    ├── foundry.toml       # Foundry config (points to ../../contracts/src)
    └── test/
        └── MercuryFuzz.t.sol
```

## Quick Start

### Prerequisites

- **Foundry** (`forge`, `cast`) for contract tests
- **Python 3.11+** with `pytest`, `pytest-asyncio`, `httpx`, `websockets` for backend tests
- **Node.js 20+** with `playwright` for frontend tests
- **Backend** running on `http://localhost:8787` (for API/WS tests)
- **Frontend** running on `http://localhost:3000` (for frontend tests)

### Run All Tests

```bash
cd tests
./run_all.sh
```

This runs all suites sequentially and exits with non-zero code if any suite fails.

### Run Individual Suites

#### Contracts (Fuzz & Invariant)
```bash
cd tests/contracts
forge test --fuzz-runs 1000 --invariant-runs 1000 --invariant-depth 50 -vv
```

#### Backend API
```bash
cd tests/backend
pip install -r requirements.txt
pytest test_api_schema.py -v
```

#### Backend WebSocket
```bash
cd tests/backend
pytest test_websocket.py -v
```

#### Frontend
```bash
cd tests/frontend
npm ci
npx playwright install --with-deps chromium
npx playwright test --reporter=line
```

#### Contracts Baseline (from main contracts folder)
```bash
cd ../../contracts
~/.foundry/bin/forge test -vv
```

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `MERCURY_API_BASE` | `http://localhost:8787` | Backend REST API base URL |
| `MERCURY_WS_BASE` | `ws://localhost:8787` | Backend WebSocket base URL |
| `FRONTEND_URL` | `http://localhost:3000` | Frontend URL for Playwright |
| `API_URL` | `http://localhost:8787` | Backend API URL for frontend tests |

## Test Categories

### 1. Contract Fuzz & Invariant Tests
Located in `tests/contracts/test/MercuryFuzz.t.sol`. A separate Foundry project that imports contracts from `../../../contracts/src`.

**Fuzz Tests:**
- Random budgets, prices, maxRetries for mission/task flow
- Proposal submission with price bounds
- Acceptance and budget reservation invariants
- Settlement flow with pass/fail and retries
- Only assigned verifier can settle
- Refund after deadline semantics

**Invariant Tests:**
- Escrow balance == sum of (budget - spent - refunded) across missions
- Reputation always within [0, 1000]
- Reserved + spent + refunded never exceeds budget per mission
- Only assigned verifier can settle submitted tasks
- Retry semantics: failure reopens while retryCount < maxRetries

### 2. Backend API Schema Tests
Located in `tests/backend/test_api_schema.py`. Validates every REST endpoint against CONTEXT.md section 5 and shared/types.ts.

**Coverage:**
- Response shape validation for all endpoints
- Required fields, types, enums
- Sorting (agents by reputation desc)
- Error format: `{error: {code, message}}`
- CORS headers for localhost:3000

### 3. Backend WebSocket Tests
Located in `tests/backend/test_websocket.py`. Validates WebSocket protocol per CONTEXT.md.

**Coverage:**
- Snapshot first message with mission + events
- MercuryEvent sequence strictly increasing
- Onchain events include chain.txHash, snowtraceUrl
- Done event after terminal (mission.completed/mission.error)
- Event types match CONTEXT.md enum
- MercuryEvent structure validation

### 4. Frontend Build & Route Smoke Tests
Located in `tests/frontend/tests/build-and-routes.spec.ts`. Playwright tests.

**Coverage:**
- Home page loads
- Top bar shows Fuji 43113
- Route accessibility: /launch, /agents, /missions, /missions/{id}
- Mode selector present (Audit / Mission)
- TypeScript build passes
- API connectivity from frontend context
- Snowtrace link presence

### 5. End-to-End Verification Checklist
Located in `tests/E2E_CHECKLIST.md`. Manual verification checklist for complete Mode A and Mode B flows.

### 6. QA Report Template
Located in `tests/QA_REPORT.md`. Template for documenting test results, defects, and sign-off.

## CI Integration

Add to your CI pipeline:

```yaml
- name: Run MERCURY QA Suite
  run: |
    cd tests
    ./run_all.sh
```

## Writing New Tests

### Backend (pytest)
Add test classes to `test_api_schema.py` or `test_websocket.py`. Use fixtures from `conftest.py`.

### Frontend (Playwright)
Add `.spec.ts` files to `tests/frontend/tests/`.

### Contracts (Foundry)
Add `.t.sol` files to `tests/contracts/test/`. Import from `"../../../contracts/src/..."`.

## Troubleshooting

### Backend not running
```bash
# Start backend from repo root
cd ../backend
npm run dev  # or: tsx src/index.ts
```

### Frontend not running
```bash
# Start frontend from repo root
cd ../frontend
npm run dev
```

### Forge not found
```bash
# Install Foundry
curl -L https://foundry.paradigm.xyz | bash
foundryup
export PATH="$HOME/.foundry/bin:$PATH"
```

### Playwright browsers missing
```bash
cd tests/frontend
npx playwright install --with-deps chromium
```

## Related Documentation

- [CONTEXT.md](../CONTEXT.md) - Canonical project context (API/WS schema, contracts)
- [TASKS.md](../TASKS.md) - Parallel build tasks (Track 3: QA & Testing)
- [ORCH_LOG.md](../ORCH_LOG.md) - Orchestrator log with current state
