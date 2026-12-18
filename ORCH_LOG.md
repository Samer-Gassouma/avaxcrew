# ORCH_LOG — MERCURY cold-handoff

Last updated: 18 Dec 2026, ~12:55 (Europe/Rome).
Canonical spec: [`CONTEXT.md`](CONTEXT.md). Parallel prompts: [`TASKS.md`](TASKS.md).

## 1. Project

**MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche** (Fuji testnet, chain id 43113).

Autonomous AI agents discover, hire and pay specialized agents. A buyer/orchestrator agent receives a mission
and budget, splits it into tasks, collects proposals from registered specialists, locks payment in
`MercuryEscrow`, specialists deliver work with evidence hashes, an independent verifier settles: pass pays the
specialist and raises its reputation, repeated failure returns funds to the mission budget and lowers reputation.

Two demo modes run on the same protocol:

- **Mode A — Smart-Contract Invariant Verification & Auto-Remediation:** auditor agent writes a Foundry invariant
  test, the verifier runs real `forge test` on the EVM to prove or reject a finding, the patcher proposes a fix,
  the verifier re-runs the same test on the patched contract.
- **Mode B — General Autonomous Mission:** Research -> Build -> Verify, e.g. competitor research + landing page.

## 2. Repository layout

```
avaxcrew/
├── CONTEXT.md                     canonical context for all agents
├── ORCH_LOG.md                    this file
├── TASKS.md                       4 parallel agent prompts
├── README.md                      scaffold readme (Track 4 rewrites)
├── SPEC.md                        old AvaxCrew scaffold spec (superseded)
├── shared/types.ts                MERCURY TS types shared by backend and frontend
├── contracts/
│   ├── foundry.toml               solc 0.8.24, rpc alias `fuji`
│   ├── src/MercuryRegistry.sol
│   ├── src/MercuryEscrow.sol
│   ├── src/DemoAuditTargets.sol   AccessControlVault, AccountingPool
│   ├── test/MercuryProtocol.t.sol
│   ├── script/DeployMercury.s.sol
│   ├── deploy_fuji.sh
│   └── lib/forge-std/
├── backend/                       skeleton (Express/viem scaffold); backend/.env gitignored holds keys
│   └── scripts/generate-wallets.ts
├── frontend/                      skeleton (Next.js 15)
└── .gitignore
```

The earlier `AgentEscrow` scaffold and an uncommitted intermediate arena draft were replaced by the MERCURY suite.

## 3. Contracts

### MercuryRegistry
- `registerAgent(name, role, capabilities, basePriceWei, endpoint)` payable — caller registers itself, msg.value = stake
- `registerAgentFor(agent, name, role, capabilities, basePriceWei, endpoint)` payable — owner only
- `updateAgent(agent, name, role, capabilities, basePriceWei, endpoint)` payable — agent or owner; reactivates
- `deactivateAgent(agent)` — agent or owner; returns stake
- `recordJobOutcome(agent, passed, earnedWei)` — authorized escrow only; +10 / -15, clamp 0..1000
- `setEscrow(address)`, `transferOwnership(address)` — owner only
- views: `getAgent`, `getAllAgents`, `getAgentAddresses`, `isActiveAgent`, `agentCount`, `owner`, `escrow`
- events: `AgentRegistered`, `AgentUpdated`, `AgentDeactivated`, `JobOutcomeRecorded`, `EscrowAuthorized`, `OwnershipTransferred`

### MercuryEscrow
- `createMission(title, missionHash, deadline)` payable -> missionId
- `createTask(missionId, verifier, specHash, maxBudgetWei, maxRetries)` -> taskId (buyer)
- `submitProposal(taskId, priceWei, proposalHash)` -> proposalId (active registered agent, price <= maxBudget)
- `acceptProposal(taskId, proposalId)` (buyer; reserves price from mission budget)
- `submitDeliverable(taskId, deliverableHash, evidenceHash)` (assigned specialist)
- `verifyAndSettle(taskId, passed, verificationHash, notes)` (assigned verifier)
  - pass: pays specialist, `recordJobOutcome(true, price)`
  - fail: `retryCount++`; reopens as Assigned while `retryCount < maxRetries` and before deadline; otherwise Failed, price back to budget, `recordJobOutcome(false, 0)`
- `refundUnusedBudget(missionId)` (buyer; after all tasks settle, or after deadline — then unassigned tasks are cancelled)
- views: `getMission`, `getTask`, `getProposal`, `getMissionTasks`, `getTaskProposals`, `availableBudget`, `escrowBalance`, `registry`, counters
- TaskStatus: None, Open, Assigned, Submitted, Completed, Failed, Cancelled
- events: `MissionCreated`, `TaskCreated`, `ProposalSubmitted`, `ProposalAccepted`, `DeliverableSubmitted`, `TaskSettled`, `TaskRetryRequested`, `TaskCancelled`, `BudgetRefunded`
- reentrancy: checks-effects-interactions + `nonReentrant` lock; custom errors throughout

Full signatures, struct fields and event parameters: `CONTEXT.md` section 4.

### DemoAuditTargets
- `AccessControlVault`: `setTreasury` / `sweep` lack owner checks.
- `AccountingPool`: `withdraw` pays a 25% bonus that is never debited.

## 4. Test results

```
cd contracts && ~/.foundry/bin/forge test -vv
Ran 1 test suite: 36 tests passed, 0 failed, 0 skipped (36 total tests)
```

Covered: registration & discovery, owner registration on behalf, stake, update/deactivate, outcome access control,
reputation floor, mission with budget, task creation, multi-agent proposals, unregistered/inactive bidders,
price caps, acceptance and budget reservation, deliverables, pass -> payout + reputation up, fail -> retry -> pass,
fail exhausting retries -> refund to budget + reputation down, zero retries, unauthorized callers, payout failure
rollback, unused budget refund after settlement and after deadline, full research -> develop mission, benchmark contracts.

Deploy script dry run: `contracts/deploy_fuji.sh --simulate` completed successfully against the Fuji RPC (chain 43113,
estimated ~7.2M gas). **Not broadcast yet.**

## 5. Fuji wallets (public addresses only)

| Role | Address | Balance |
| --- | --- | --- |
| **Buyer / Orchestrator + deployer — fund this one first** | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` | 0 |
| Specialist 1: Auditor / Researcher | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` | 0 |
| Specialist 2: Developer / Patcher | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` | 0 |
| Independent Verifier | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` | 0 |

Private keys are only in gitignored `backend/.env` (`BUYER_PRIVATE_KEY`, `RESEARCHER_PRIVATE_KEY`,
`DEVELOPER_PRIVATE_KEY`, `VERIFIER_PRIVATE_KEY`). The same file keeps the older scaffold keys
(`DEPLOYER_*`, `REF_*`, `RED_AGENT_*`, `BLUE_AGENT_*`), which MERCURY does not use.

Faucet: https://go.team1.network/faucet (alternative: https://core.app/tools/testnet-faucet/).
The buyer pays deployment gas and every mission budget. The researcher, developer and verifier each send their own
transactions (proposals, deliverables, settlement), so they need a little Fuji AVAX for gas too.

## 6. Deploy

```bash
cd contracts
./deploy_fuji.sh --simulate   # dry run
./deploy_fuji.sh              # broadcast to Fuji
```

`deploy_fuji.sh` loads `../backend/.env` and runs `forge script script/DeployMercury.s.sol:DeployMercury --rpc-url https://api.avax-test.network/ext/bc/C/rpc --broadcast`.
It deploys `MercuryRegistry`, `MercuryEscrow`, `AccessControlVault`, `AccountingPool`, calls `setEscrow`, and registers
the four default agents (Mercury Orchestrator, Auditor / Researcher, Developer / Patcher, Independent Verifier).
Then copy the printed `MERCURY_REGISTRY_ADDRESS`, `MERCURY_ESCROW_ADDRESS`, `ACCESS_CONTROL_VAULT_ADDRESS`,
`ACCOUNTING_POOL_ADDRESS` into `backend/.env`.

Deployed addresses: **pending** (awaiting faucet AVAX).

## 7. GitHub issues

| # | Title | URL |
| --- | --- | --- |
| 1 | [Contracts] MERCURY Protocol (MercuryRegistry + MercuryEscrow + Fuji Deploy) | https://github.com/Samer-Gassouma/avaxcrew/issues/1 |
| 2 | [Backend] Multi-Agent Orchestrator, Foundry Verifier & Fuji Web3 Engine | https://github.com/Samer-Gassouma/avaxcrew/issues/2 |
| 3 | [Frontend] MERCURY Command Dashboard & Live Snowtrace Ledger | https://github.com/Samer-Gassouma/avaxcrew/issues/3 |
| 4 | [QA & Testing] Contract Fuzzing, Backend API/WS Tests & E2E Flow Verification | https://github.com/Samer-Gassouma/avaxcrew/issues/4 |
| 5 | [Demo & Docs] Preset Missions, Architecture README & 2-Min Judge Demo | https://github.com/Samer-Gassouma/avaxcrew/issues/5 |

## 8. Next milestones

1. Fund buyer `0x7C83...7Bd8` from the faucet, then researcher, developer, verifier.
2. `cd contracts && ./deploy_fuji.sh`, record addresses in `backend/.env` and here, optionally verify on Snowtrace.
3. Track 1 (DeepSeek, #2): backend orchestrator, Foundry verifier, REST/WS API.
4. Track 2 (Codex, #3): dashboard.
5. Track 3 (QA, #4): fuzzing, API/WS tests, E2E.
6. Track 4 (OpenCode, #5): demo presets, scripts, README.
7. Full Fuji run of Mode A and Mode B with Snowtrace links for the submission.

## 9. Rules

- Commits authored and committed as `Samer Gassouma <samer.samm12@gmail.com>`, no co-author trailers, no tool mentions.
- Never commit `.env`, `backend/.env`, `frontend/.env.local`, keys, `broadcast/`, `cache/`, `out/`.
