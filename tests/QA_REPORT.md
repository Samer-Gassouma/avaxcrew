# MERCURY QA Report

**Date**: 2026-12-18
**Tester**: Samer Gassouma
**Git Commit**: {{COMMIT}}
**Branch**: feat/w4-live-e2e-tests
**Environment**: live (Avalanche Fuji testnet, unified live deployment)

---

## Executive Summary

| Metric | Value |
|--------|-------|
| Test Suites Run | 2 |
| Test Suites Passed | 2 |
| Test Suites Failed | 0 |
| Total Test Cases | 121 |
| Passed Cases | 121 |
| Failed Cases | 0 |
| Skipped Cases | 0 |
| **Overall Result** | **PASS** |

---

## Live Deployment

- Frontend: https://nuclear-joke-footwear-optimum.trycloudflare.com
- Backend API (unified live deployment): https://nuclear-joke-footwear-optimum.trycloudflare.com
- Network: Avalanche Fuji (chain 43113)

### Verified Test Counts

- 46 Foundry contract tests: 46/46 passed (36 protocol + 10 TreasuryVault)
- 75 Rust backend/verifier tests: 75/75 passed
- Total: 121 tests (46 Foundry + 75 Rust)

### Live Fuji Contract Addresses

| Contract | Address | Snowtrace |
|----------|---------|-----------|
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` (demo) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` (demo) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

The backend at the unified live deployment reports the same registry and escrow addresses via `GET /api/status`.

---

## Test Suite Results

### 1. Contracts: Baseline Tests (`contracts/`)
| Test | Result | Duration | Notes |
|------|--------|----------|-------|
| Forge test suite (46 tests) | PASS | 46/46 passed | 36 protocol + 10 TreasuryVault (see contracts/GAS_REPORT.md) |

### 2. Contracts: Fuzz & Invariant Tests (`tests/contracts/`)
| Test | Result | Duration | Notes |
|------|--------|----------|-------|
| Fuzz: MissionTaskFlow | {{FUZZ_MISSION_TASK}} | | Random budgets, prices, retries |
| Fuzz: ProposalSubmission | {{FUZZ_PROPOSAL}} | | Price <= maxBudget |
| Fuzz: AcceptProposal | {{FUZZ_ACCEPT}} | | Budget reservation invariants |
| Fuzz: SettlementFlow | {{FUZZ_SETTLEMENT}} | | Pass/fail, retries, reputation |
| Fuzz: OnlyVerifierCanSettle | {{FUZZ_VERIFIER}} | | Authorization invariant |
| Fuzz: RefundAfterDeadline | {{FUZZ_REFUND}} | | Deadline cancellation semantics |
| Invariant: EscrowBalanceMatchesMissions | {{INV_BALANCE}} | | Balance conservation |
| Invariant: ReputationBounds | {{INV_REPUTATION}} | | 0..1000 clamp |
| Invariant: MissionBudgetConservation | {{INV_BUDGET}} | | Reserved+spent+refunded <= budget |
| Invariant: OnlyVerifierSettles | {{INV_VERIFIER}} | | Authorization |
| Invariant: RetrySemantics | {{INV_RETRY}} | | Retry count vs status |

### 3. Frontend: Build & Route Smoke Tests (`tests/frontend/`)
| Test | Result | Notes |
|------|--------|-------|
| Home Page Loads | {{FE_HOME}} | Title, no console errors |
| Top Bar Network Info | {{FE_TOPBAR}} | Fuji 43113 visible |
| Mission Launcher Route | {{FE_LAUNCHER}} | /launch accessible |
| Mode Selector Present | {{FE_MODES}} | Audit + Mission options |
| Agents Page | {{FE_AGENTS}} | /agents accessible |
| Mission History Page | {{FE_MISSIONS}} | /missions accessible |
| Live View Route | {{FE_LIVE}} | /missions/{id} no 404 |
| Build TypeScript Clean | {{FE_BUILD}} | No type errors |
| API Health from Frontend | {{FE_API_HEALTH}} | Backend reachable |
| API Agents from Frontend | {{FE_API_AGENTS}} | Backend reachable |
| API Presets from Frontend | {{FE_API_PRESETS}} | Backend reachable |
| API Missions from Frontend | {{FE_API_MISSIONS}} | Backend reachable |
| Snowtrace Links (Agents) | {{FE_SNOWTRACE_AGENTS}} | Address links valid |
| Snowtrace Links (Ledger) | {{FE_SNOWTRACE_LEDGER}} | Tx links valid |

### 4. Rust Backend/Verifier Tests (`backend/`)
| Test | Result | Duration | Notes |
|------|--------|----------|-------|
| Rust test suite (75 tests) | PASS | 75/75 passed | Backend/verifier unit + integration tests |

---

## End-to-End Verification (Manual Checklist)

| Scenario | Result | Tx Hashes | Notes |
|----------|--------|-----------|-------|
| Mode A: AccessControlVault | {{E2E_AUDIT_VAULT}} | | |
| Mode A: AccountingPool | {{E2E_AUDIT_POOL}} | | |
| Mode A: Custom Source | {{E2E_AUDIT_CUSTOM}} | | |
| Mode B: Research → Develop → Verify | {{E2E_MISSION_FULL}} | | |
| Retry: Fail → Retry → Pass | {{E2E_RETRY_PASS}} | | |
| Retry: Exhaust Retries → Fail | {{E2E_RETRY_EXHAUST}} | | |
| Zero Retries Immediate Fail | {{E2E_ZERO_RETRIES}} | | |
| Budget Constraints | {{E2E_BUDGET}} | | |
| Deadline Handling | {{E2E_DEADLINE}} | | |
| Unauthorized Actions | {{E2E_UNAUTH}} | | |
| Payout Failure Handling | {{E2E_PAYOUT_FAIL}} | | |
| Frontend Dashboard Full Flow | {{E2E_FRONTEND}} | | |

---

## Defects Found

| ID | Severity | Component | Description | Reproduction Steps | Status |
|----|----------|-----------|-------------|-------------------|--------|
| {{DEFECT_1_ID}} | {{DEFECT_1_SEV}} | {{DEFECT_1_COMP}} | {{DEFECT_1_DESC}} | {{DEFECT_1_STEPS}} | {{DEFECT_1_STATUS}} |
| {{DEFECT_2_ID}} | {{DEFECT_2_SEV}} | {{DEFECT_2_COMP}} | {{DEFECT_2_DESC}} | {{DEFECT_2_STEPS}} | {{DEFECT_2_STATUS}} |
| {{DEFECT_3_ID}} | {{DEFECT_3_SEV}} | {{DEFECT_3_COMP}} | {{DEFECT_3_DESC}} | {{DEFECT_3_STEPS}} | {{DEFECT_3_STATUS}} |

**Severity Legend**: Critical (blocks release), High (major functionality broken), Medium (partial degradation), Low (cosmetic/minor)

---

## On-Chain Verification (Fuji)

| Check | Result | Details |
|-------|--------|---------|
| MercuryRegistry deployed | PASS | Address: `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` |
| MercuryEscrow deployed | PASS | Address: `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` |
| Demo targets deployed | PASS | Vault: `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37`, Pool: `0x6555962A703471eDc170a7b4537F4BCb2907c775` |
| Agents registered | {{ONCHAIN_AGENTS}} | 4 agents active |
| Mission created on-chain | {{ONCHAIN_MISSION}} | Mission ID: {{MISSION_ID}} |
| Tasks created on-chain | {{ONCHAIN_TASKS}} | Task IDs: {{TASK_IDS}} |
| Proposals submitted | {{ONCHAIN_PROPOSALS}} | Proposal IDs: {{PROPOSAL_IDS}} |
| Payments settled | {{ONCHAIN_PAYMENTS}} | Specialist balances updated |
| Reputation updated | {{ONCHAIN_REPUTATION}} | Scores match events |
| Budget refunded | {{ONCHAIN_REFUND}} | Buyer received unused |
| Snowtrace links resolve | {{ONCHAIN_SNOWTRACE}} | All tx hashes valid |

---

## Performance Metrics

| Metric | Value | Target |
|--------|-------|--------|
| Backend /api/health latency | {{PERF_HEALTH_MS}}ms | < 100ms |
| Backend /api/status latency | {{PERF_STATUS_MS}}ms | < 500ms |
| Mission creation latency | {{PERF_CREATE_MS}}ms | < 2s |
| WS connection time | {{PERF_WS_CONNECT_MS}}ms | < 500ms |
| Forge verification time | {{PERF_FORGE_S}}s | < 30s |
| Frontend build time | {{PERF_FE_BUILD_S}}s | < 60s |
| Frontend TTI (Time to Interactive) | {{PERF_FE_TTI_MS}}ms | < 3s |

---

## Test Environment Details

```
OS: {{OS}}
Node: {{NODE_VERSION}}
Python: {{PYTHON_VERSION}}
Foundry: {{FOUNDRY_VERSION}}
Playwright: {{PLAYWRIGHT_VERSION}}
Backend: {{BACKEND_VERSION}}
Frontend: {{FRONTEND_VERSION}}
Contracts: {{CONTRACTS_COMMIT}}
```

---

## Recommendations

1. {{REC_1}}
2. {{REC_2}}
3. {{REC_3}}

---

## Sign-off

| Role | Name | Signature | Date |
|------|------|-----------|------|
| QA Lead | {{QA_LEAD}} | | |
| Backend Owner | {{BACKEND_OWNER}} | | |
| Frontend Owner | {{FRONTEND_OWNER}} | | |
| Contracts Owner | {{CONTRACTS_OWNER}} | | |

---

*Report generated by MERCURY QA Test Suite*
*Template version: 1.0*
