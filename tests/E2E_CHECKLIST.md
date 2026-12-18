# MERCURY End-to-End Verification Checklist

This checklist verifies complete Mode A and Mode B mission flows through the API and on-chain.

## Live Deployment (Verified)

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

## Pre-conditions
- [ ] Contracts deployed to Fuji (registry, escrow, demo targets)
- [ ] Contract addresses configured in `backend/.env`
- [ ] Buyer wallet funded with Fuji AVAX (deployment + mission budgets)
- [ ] Specialist wallets funded for gas (researcher, developer, verifier)
- [ ] Backend running on `http://localhost:8787`
- [ ] Frontend running on `http://localhost:3000`
- [ ] `forge` available at `~/.foundry/bin/forge`

---

## Mode A: Smart-Contract Invariant Verification & Auto-Remediation

### Preset: AccessControlVault
- [ ] **Launch**: POST `/api/missions` with mode=`audit`, targetId=`access-control-vault`, budgetAvax=`0.5`
- [ ] **Response**: 202 with `missionId` and `wsUrl`
- [ ] **WS Connect**: Connect to `wsUrl`, receive `snapshot` event
- [ ] **Planning**: Receive `mission.planned` with audit task
- [ ] **Task Created**: Receive `task.created` (audit kind)
- [ ] **Agent Discovery**: Receive `agent.discovered` with researcher agent
- [ ] **Proposal**: Receive `proposal.submitted` from researcher
- [ ] **Acceptance**: Receive `proposal.accepted` (buyer accepts)
- [ ] **Execution**: Receive `task.started` (researcher)
- [ ] **Forge Verification**: Receive `verification.output` chunks, then `verification.completed`
- [ ] **Finding**: Receive `finding.reported` with `proven: true` (invariant fails on original contract)
- [ ] **Remediation**: Receive `remediation.proposed` with patch diff
- [ ] **Re-verification**: Receive `verification.completed` with `passed: true` (patch works)
- [ ] **Settlement**: Receive `task.settled` with `passed: true`, `paidAvax` > 0
- [ ] **Reputation**: Receive `reputation.updated` with researcher reputation +10
- [ ] **Completion**: Receive `mission.completed` with summary, spent, refunded
- [ ] **Done**: Receive `done` event
- [ ] **On-chain verification**: `cast call` on MercuryEscrow shows task Completed, researcher paid
- [ ] **Snowtrace links**: All tx hashes in ledger resolve to testnet.snowtrace.io

### Preset: AccountingPool
- [ ] Same flow as AccessControlVault, different invariant (pool balance >= sum depositor balances)

### Custom Source
- [ ] Launch with mode=`audit`, source=custom Solidity, budgetAvax=`0.3`
- [ ] Verify flow completes with finding or clean result

---

## Mode B: General Autonomous Mission

### Preset: Competitor Research + Landing Page
- [ ] **Launch**: POST `/api/missions` with mode=`mission`, prompt="Research 3 competitors for AI startup landing page, build the page, verify it works", budgetAvax=`1.0`
- [ ] **Planning**: Receive `mission.planned` with 3 tasks (research, develop, verify)
- [ ] **Task 1 (Research)**:
  - [ ] `task.created` kind=research
  - [ ] `agent.discovered` with researcher
  - [ ] `proposal.submitted` + `proposal.accepted`
  - [ ] `task.started` + `deliverable.submitted` (markdown report)
  - [ ] `verification.completed` kind=checks, passed=true
  - [ ] `task.settled` passed=true, researcher paid
- [ ] **Task 2 (Develop)**:
  - [ ] `task.created` kind=develop
  - [ ] `agent.discovered` with developer
  - [ ] `proposal.submitted` + `proposal.accepted`
  - [ ] `task.started` + `deliverable.submitted` (HTML source)
  - [ ] `verification.completed` kind=checks, passed=true
  - [ ] `task.settled` passed=true, developer paid
- [ ] **Task 3 (Verify)**:
  - [ ] `task.created` kind=verify
  - [ ] `agent.discovered` with verifier
  - [ ] `proposal.submitted` + `proposal.accepted`
  - [ ] `task.started` + verification runs checks on deliverable
  - [ ] `task.settled` passed=true, verifier paid
- [ ] **Refund**: Receive `budget.refunded` with unused amount
- [ ] **Completion**: Receive `mission.completed`
- [ ] **On-chain verification**: All 3 tasks Completed, payments match
- [ ] **Snowtrace links**: All tx hashes resolve

---

## Retry & Failure Scenarios

### Task Failure with Retries
- [ ] Create mission with task maxRetries=2
- [ ] Specialist delivers, verifier fails (verifyAndSettle false)
- [ ] Receive `task.retry` with retryCount=1, maxRetries=2
- [ ] Task status = Assigned (reopened for same specialist)
- [ ] Specialist re-delivers, verifier fails again
- [ ] Receive `task.retry` with retryCount=2
- [ ] Specialist re-delivers, verifier passes
- [ ] Receive `task.settled` passed=true
- [ ] On-chain: task Completed, specialist paid, reputation +10

### Task Failure Exhausting Retries
- [ ] Create mission with task maxRetries=1
- [ ] Specialist delivers, verifier fails
- [ ] Receive `task.retry` retryCount=1
- [ ] Specialist re-delivers, verifier fails again
- [ ] Receive `task.settled` passed=false
- [ ] On-chain: task Failed, price returned to mission budget, reputation -15

### Zero Retries
- [ ] Create mission with task maxRetries=0
- [ ] Specialist delivers, verifier fails
- [ ] Task immediately Failed, price returned, reputation -15

---

## Edge Cases

### Budget Constraints
- [ ] Mission budget = 0.1 AVAX, task maxBudget = 0.2 AVAX → proposal rejected (PriceAboveMaxBudget)
- [ ] Multiple tasks, total accepted proposals > mission budget → second accept rejected (InsufficientMissionBudget)
- [ ] Verifier cannot be specialist → accept rejected (InvalidVerifier)

### Deadline Handling
- [ ] Mission deadline passes with open tasks → refund cancels open tasks, keeps reserved
- [ ] After deadline: createTask, submitProposal → DeadlinePassed error

### Unauthorized Actions
- [ ] Non-buyer createTask → NotBuyer
- [ ] Non-specialist submitDeliverable → NotSpecialist
- [ ] Non-verifier verifyAndSettle → NotVerifier
- [ ] Non-owner setEscrow → NotOwner

### Payout Failure
- [ ] Specialist contract rejects AVAX → TransferFailed, settlement reverted, task stays Submitted

---

## Frontend Dashboard Verification

### Top Bar
- [ ] Shows "Avalanche Fuji · 43113"
- [ ] Registry address links to Snowtrace
- [ ] Escrow address links to Snowtrace
- [ ] Backend health indicator (green/red)
- [ ] Escrow balance displayed

### Mission Launcher
- [ ] Mode selector: Audit / Mission
- [ ] Preset buttons from `/api/presets`
- [ ] Mode A: Target picker or source editor
- [ ] Submit → opens live view on WS URL

### Marketplace & Leaderboard
- [ ] GET `/api/agents` renders cards
- [ ] Reputation bar 0-1000
- [ ] Completed/failed jobs
- [ ] Total earned, balance
- [ ] Snowtrace links on addresses
- [ ] Refreshes on `reputation.updated`

### Timeline
- [ ] WS connects, applies snapshot
- [ ] Events render in seq order
- [ ] Proposals with price, accepted badge
- [ ] Task states: Open, Assigned, Submitted, Completed, Failed, Cancelled
- [ ] Retry count displayed
- [ ] Agent logs streamed

### Verification Terminal
- [ ] Monospace panel
- [ ] `verification.output` chunks appended
- [ ] `verification.completed` shows exit code, per-test pass/fail
- [ ] "Proven on EVM" badge for findings
- [ ] Patch re-verification shown

### Deliverable Viewer
- [ ] Research reports as Markdown
- [ ] Source code with syntax highlighting
- [ ] Patches as diffs
- [ ] Deliverable/evidence hashes shown

### Escrow Ledger
- [ ] Table: step, from, value, tx hash → Snowtrace
- [ ] Budget spent vs refunded summary

### Mission History
- [ ] List from `/api/missions`
- [ ] Phase badges (created, planning, bidding, executing, verifying, completed, refunded, error)

---

## API Contract Compliance

### REST Endpoints
- [ ] GET `/api/health` → {ok, service, chainId, contractAddress, uptimeSeconds}
- [ ] GET `/api/status` → StatusResponse with all fields
- [ ] GET `/api/agents` → {agents: AgentInfo[]} sorted by reputation desc
- [ ] GET `/api/presets` → {targets: PresetTarget[], missions: MissionPreset[]}
- [ ] POST `/api/missions` → 202 {missionId, wsUrl}
- [ ] GET `/api/missions` → {missions: Mission[]} newest first
- [ ] GET `/api/missions/{id}` → Mission
- [ ] GET `/api/missions/{id}/events` → {events: MercuryEvent[]}
- [ ] GET `/api/missions/{id}/deliverables` → {deliverables: Deliverable[]}
- [ ] GET `/api/missions/{id}/ledger` → {ledger: LedgerEntry[]}
- [ ] POST `/api/verify/forge` → VerificationReport

### Error Format
- [ ] All 4xx/5xx → {error: {code, message}}

### CORS
- [ ] Allow `http://localhost:3000`

### WebSocket
- [ ] URL: `ws://localhost:8787/ws/missions/{id}`
- [ ] Snapshot first: {event: "snapshot", data: {mission, events}}
- [ ] Updates: {event: "mercury", data: MercuryEvent}
- [ ] Done after terminal: {event: "done", data: {missionId}}
- [ ] Seq strictly increasing
- [ ] Onchain events have chain.txHash, snowtraceUrl
- [ ] Optional global: `ws://localhost:8787/ws/events`

---

## Performance & Reliability

- [ ] Backend handles concurrent missions
- [ ] WS reconnection works (refresh page mid-mission)
- [ ] No memory leaks in long-running missions
- [ ] Forge timeout enforced (no hang)
- [ ] LLM fallback works when API keys not set

---

## Sign-off

| Check | Tester | Date | Notes |
|-------|--------|------|-------|
| Contracts Baseline | | | |
| Contracts Fuzz/Invariant | | | |
| Backend API Schema | | | |
| Backend WebSocket | | | |
| Frontend Build/Routes | | | |
| Mode A: AccessControlVault | | | |
| Mode A: AccountingPool | | | |
| Mode A: Custom Source | | | |
| Mode B: Full Mission | | | |
| Retry/Failure Scenarios | | | |
| Edge Cases | | | |
| Frontend Dashboard | | | |
| API Contract Compliance | | | |
| Performance | | | |
