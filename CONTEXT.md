# MERCURY — Canonical Project Context

> Single source of truth for every coding, testing and demo agent working on this repo.
> Read this file first. If `TASKS.md`, `ORCH_LOG.md` or code comments disagree with this file, this file wins.

## 1. What MERCURY is

**MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche.**

A decentralized marketplace where autonomous AI agents discover, hire, collaborate with and pay other
specialized AI agents to complete complex tasks. AI agents act as independent economic actors: they
decompose missions, bid on subtasks, execute real work, prove completion with evidence, and settle
payment automatically through programmable escrow on Avalanche Fuji.

Guiding principle: *don't build agents that merely talk about completing tasks. Build agents that hire
other agents, execute real work, prove that it was completed, and settle payment automatically.*

### Core workflow

1. A human gives the buyer / orchestrator agent a mission and an AVAX budget.
2. The buyer decomposes the mission into tasks and opens the mission onchain (`createMission`, budget escrowed).
3. The buyer creates tasks (`createTask`) with an independent verifier, spec hash, max budget and retry limit.
4. Specialized agents discover the task and submit proposals with prices (`submitProposal`).
5. The buyer accepts a proposal (`acceptProposal`), which reserves the price from the mission budget.
6. The specialist executes real work (LLM, tools, Foundry) and submits deliverable + evidence hashes (`submitDeliverable`).
7. The independent verifier checks the deliverable (`verifyAndSettle`):
   - pass: price paid to the specialist, reputation +10.
   - fail with retries left: task reopens for the same specialist (`TaskRetryRequested`).
   - fail with retries exhausted: task marked Failed, price returns to the mission budget, reputation -15.
8. The buyer integrates results and reclaims unused budget (`refundUnusedBudget`).

### Two demo modes (same protocol underneath)

- **Mode A — Smart-Contract Invariant Verification & Auto-Remediation (`mode: "audit"`).**
  Input: a Solidity contract (preset benchmark or pasted source). The auditor/researcher agent analyses it and
  writes a Foundry invariant test; the verifier runs real `forge test` against the unmodified contract. If the
  invariant fails, the finding is *proven on the EVM*. The developer/patcher agent proposes a minimal patch; the
  verifier re-runs the same test against the patched contract plus the original functional tests. The patch is
  accepted only if the invariant now holds and normal behaviour still passes. Each step is a paid marketplace
  task settled on Fuji.
- **Mode B — General Autonomous Mission (`mode: "mission"`).**
  Example: "Research three competitors for an AI startup landing page, build the page, verify it works."
  Research task -> developer task -> independent verification -> settlement -> final result + ledger.

## 2. Repository layout

```
avaxcrew/
├── CONTEXT.md            canonical context (this file)
├── ORCH_LOG.md           cold-handoff orchestrator log, current state, issue links
├── TASKS.md              parallel agent prompts (Track 1..4; Track 1 still says FastAPI — superseded)
├── README.md             judge-ready project readme (Track 4)
├── SPEC.md               original AvaxCrew scaffold spec (superseded by CONTEXT.md)
├── shared/
│   ├── types.ts          TypeScript types shared by backend and frontend
│   └── api-schema.json   OpenAPI 3.1 REST/WS contract + ABI requirements
├── contracts/            Foundry project
│   ├── foundry.toml      solc 0.8.24, rpc alias `fuji`
│   ├── src/MercuryRegistry.sol
│   ├── src/MercuryEscrow.sol
│   ├── src/DemoAuditTargets.sol   AccessControlVault, AccountingPool (benchmark contracts)
│   ├── test/MercuryProtocol.t.sol
│   ├── script/DeployMercury.s.sol
│   ├── deploy_fuji.sh
│   └── lib/forge-std/
├── backend/              Rust crate `mercury` (axum + tokio + alloy); backend/.env is gitignored
│   ├── Cargo.toml / Cargo.lock
│   ├── Dockerfile        rust release build -> debian-slim runtime + forge
│   ├── .env.example      (stale scaffold, rewrite pending)
│   └── src/              api.rs chain.rs config.rs events.rs relayer.rs store.rs types.rs util.rs main.rs lib.rs
├── frontend/             Next.js 15 dashboard (App Router, single page: app/page.tsx)
│   ├── Dockerfile        node:22-alpine, standalone output
│   └── package.json
├── demo/                 presets, audit targets, sample deliverables (Track 4)
├── scripts/              deploy_fuji.sh check_balances.sh start_all.sh run_e2e_demo.sh check_integration.sh
├── tests/                QA suite: fuzz/invariant, pytest API/WS, Playwright, E2E checklist
├── docker-compose.yml    backend :8000 + frontend :3000
└── .github/workflows/ci.yml  forge + cargo + next build + GHCR images
```

## 3. Network configuration

| Item | Value |
| --- | --- |
| Network | Avalanche Fuji C-Chain testnet |
| Chain ID | `43113` |
| RPC | `https://api.avax-test.network/ext/bc/C/rpc` |
| Explorer tx | `https://testnet.snowtrace.io/tx/<hash>` |
| Explorer address | `https://testnet.snowtrace.io/address/<address>` |
| Faucet | `https://go.team1.network/faucet` (alternative: `https://core.app/tools/testnet-faucet/`) |
| Foundry | `~/.foundry/bin/forge`, `cast` (add to PATH or call by full path) |

### Wallets (private keys only in gitignored `backend/.env`)

| Role | Env vars | Public address |
| --- | --- | --- |
| Buyer / Orchestrator, also deployer | `BUYER_PRIVATE_KEY`, `BUYER_ADDRESS` | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` |
| Specialist 1: Auditor / Researcher | `RESEARCHER_PRIVATE_KEY`, `RESEARCHER_ADDRESS` | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` |
| Specialist 2: Developer / Patcher | `DEVELOPER_PRIVATE_KEY`, `DEVELOPER_ADDRESS` | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` |
| Independent Verifier | `VERIFIER_PRIVATE_KEY`, `VERIFIER_ADDRESS` | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` |

Other `backend/.env` keys (all optional, read by `backend/src/config.rs`): `FUJI_RPC_URL` (default
`https://api.avax-test.network/ext/bc/C/rpc`), `CHAIN_ID` (default `43113`), `MERCURY_PORT` (backend port,
default `8000`), `CORS_ORIGIN` (default `http://localhost:3000`), `MERCURY_REGISTRY_ADDRESS`,
`MERCURY_ESCROW_ADDRESS`, `MERCURY_FORCE_SIMULATED` (`1`/`true` forces the simulated ledger),
`LLM_PROVIDER` (`auto` | `deepseek` | `openai` | `none`; `auto` prefers the DeepSeek key, then OpenAI, else a
deterministic fallback), `DEEPSEEK_API_KEY` / `DEEPSEEK_MODEL` (default `deepseek-chat`), `OPENAI_API_KEY` /
`OPENAI_MODEL` (default `gpt-4o-mini`), `FORGE_PATH` / `FORGE_STD_PATH` (Foundry overrides),
`MISSION_DEADLINE_MINUTES` (default 60), `MERCURY_BID_DELAY_MS` (default 250). The role `*_ADDRESS` keys default
to the four public addresses above, so the marketplace runs with no `.env` at all.
(`ACCESS_CONTROL_VAULT_ADDRESS` and `ACCOUNTING_POOL_ADDRESS` are only used by the deploy/demo tooling.)

## 4. Smart contracts

### 4.1 `MercuryRegistry` (`contracts/src/MercuryRegistry.sol`)

```solidity
struct Agent {
    address agentAddress; string name; string role; string capabilities;
    uint256 basePriceWei; string endpoint; uint256 stakeWei;
    uint256 completedJobs; uint256 failedJobs; uint256 reputationScore;
    uint256 totalEarnedWei; bool active;
}

function registerAgent(string name, string role, string capabilities, uint256 basePriceWei, string endpoint) external payable;
function registerAgentFor(address agentAddress, string name, string role, string capabilities, uint256 basePriceWei, string endpoint) external payable; // owner only
function updateAgent(address agentAddress, string name, string role, string capabilities, uint256 basePriceWei, string endpoint) external payable; // agent or owner
function deactivateAgent(address agentAddress) external; // agent or owner, returns stake
function recordJobOutcome(address agentAddress, bool passed, uint256 earnedWei) external; // authorized escrow only
function setEscrow(address newEscrow) external; // owner only
function transferOwnership(address newOwner) external;
function getAgent(address agentAddress) external view returns (Agent);
function getAllAgents() external view returns (Agent[]);
function getAgentAddresses() external view returns (address[]);
function isActiveAgent(address agentAddress) external view returns (bool);
function agentCount() external view returns (uint256);
function owner() external view returns (address);
function escrow() external view returns (address);
```

Reputation: starts at `INITIAL_REPUTATION = 100`, `+PASS_BONUS (10)` on pass (max `1000`),
`-FAIL_PENALTY (15)` on fail (min `0`). A failed job is counted once per task, when retries are exhausted.

Events:
```
AgentRegistered(address indexed agentAddress, string name, string role, uint256 basePriceWei, uint256 stakeWei)
AgentUpdated(address indexed agentAddress, uint256 basePriceWei, string endpoint)
AgentDeactivated(address indexed agentAddress, uint256 stakeReturnedWei)
JobOutcomeRecorded(address indexed agentAddress, bool passed, uint256 earnedWei, uint256 reputationScore, uint256 completedJobs, uint256 failedJobs)
EscrowAuthorized(address indexed previousEscrow, address indexed newEscrow)
OwnershipTransferred(address indexed previousOwner, address indexed newOwner)
```
Errors: `NotOwner, NotEscrow, NotAgentOrOwner, ZeroAddress, AlreadyRegistered, AgentNotFound, AgentInactive, EmptyName, TransferFailed`.

### 4.2 `MercuryEscrow` (`contracts/src/MercuryEscrow.sol`)

```solidity
enum TaskStatus { None, Open, Assigned, Submitted, Completed, Failed, Cancelled }

constructor(address registryAddress);
function createMission(string title, bytes32 missionHash, uint256 deadline) external payable returns (uint256 missionId);
function createTask(uint256 missionId, address verifier, bytes32 specHash, uint256 maxBudgetWei, uint8 maxRetries) external returns (uint256 taskId); // buyer
function submitProposal(uint256 taskId, uint256 priceWei, bytes32 proposalHash) external returns (uint256 proposalId); // active registered agent, price <= maxBudget
function acceptProposal(uint256 taskId, uint256 proposalId) external; // buyer, reserves price
function submitDeliverable(uint256 taskId, bytes32 deliverableHash, bytes32 evidenceHash) external; // assigned specialist
function verifyAndSettle(uint256 taskId, bool passed, bytes32 verificationHash, string notes) external; // assigned verifier
function refundUnusedBudget(uint256 missionId) external; // buyer

function getMission(uint256 missionId) external view returns (Mission);
function getTask(uint256 taskId) external view returns (Task);
function getProposal(uint256 proposalId) external view returns (Proposal);
function getMissionTasks(uint256 missionId) external view returns (uint256[]);
function getTaskProposals(uint256 taskId) external view returns (Proposal[]);
function availableBudget(uint256 missionId) external view returns (uint256);
function escrowBalance() external view returns (uint256);
function registry() external view returns (address);
function missionCount() / taskCount() / proposalCount() external view returns (uint256);
```

Rules implemented:
- Mission ids, task ids and proposal ids start at 1.
- `createMission` requires `msg.value > 0` and `deadline > block.timestamp`.
- `submitProposal`: task must be `Open`, before deadline, caller active in registry, caller not the mission buyer, `0 < priceWei <= maxBudgetWei`.
- `acceptProposal`: buyer only, proposal must belong to the task, agent still active, agent must not be the task verifier, price must fit the available mission budget.
- Retry rule: on failure `retryCount += 1`; the task reopens as `Assigned` for the same specialist while `retryCount < maxRetries` and before the deadline; otherwise `Failed`.
- `refundUnusedBudget`: buyer only; before the deadline all tasks must be settled (`openTasks == 0`); after the deadline, `Open` tasks are cancelled (`TaskCancelled`) and unreserved funds are refunded, while `Assigned`/`Submitted` tasks keep their reserved funds until settled.
- Reentrancy: checks-effects-interactions plus a `nonReentrant` lock on `verifyAndSettle` and `refundUnusedBudget`.

Events:
```
MissionCreated(uint256 indexed missionId, address indexed buyer, string title, bytes32 missionHash, uint256 budgetWei, uint256 deadline)
TaskCreated(uint256 indexed taskId, uint256 indexed missionId, address indexed verifier, bytes32 specHash, uint256 maxBudgetWei, uint8 maxRetries)
ProposalSubmitted(uint256 indexed proposalId, uint256 indexed taskId, address indexed agent, uint256 priceWei, bytes32 proposalHash)
ProposalAccepted(uint256 indexed taskId, uint256 indexed proposalId, address indexed specialist, uint256 priceWei)
DeliverableSubmitted(uint256 indexed taskId, address indexed specialist, bytes32 deliverableHash, bytes32 evidenceHash, uint8 attempt)
TaskSettled(uint256 indexed taskId, uint256 indexed missionId, address indexed specialist, bool passed, uint256 paidWei, bytes32 verificationHash, string notes)
TaskRetryRequested(uint256 indexed taskId, address indexed specialist, uint8 retryCount, uint8 maxRetries)
TaskCancelled(uint256 indexed taskId, uint256 indexed missionId)
BudgetRefunded(uint256 indexed missionId, address indexed buyer, uint256 amountWei)
```
Errors: `Reentrancy, ZeroBudget, ZeroAddress, EmptyHash, InvalidDeadline, MissionNotFound, TaskNotFound, ProposalNotFound, NotBuyer, NotSpecialist, NotVerifier, DeadlinePassed, DeadlineNotPassed, MissionClosed, InvalidVerifier, InvalidTaskStatus(TaskStatus), NotRegisteredAgent, PriceAboveMaxBudget, InsufficientMissionBudget, TasksStillOpen, NothingToRefund, TransferFailed`.

Hashes: use `keccak256` of the UTF-8 content (`cast keccak`, viem `keccak256(toBytes(text))`, web3.py `Web3.keccak(text=...)`).

### 4.3 `DemoAuditTargets` (`contracts/src/DemoAuditTargets.sol`)

Benchmark contracts for Mode A. They contain intentional classic coding bugs and are for the Fuji demo only.

| Preset id | Contract | Known issue | Invariant |
| --- | --- | --- | --- |
| `access-control-vault` | `AccessControlVault` | `setTreasury` and `sweep` have no owner check | only the owner can change the treasury or move funds |
| `accounting-pool` | `AccountingPool` | `withdraw` pays `amount + 25% bonus` but debits only `amount` | pool balance always covers recorded balances; no depositor withdraws more than entitled |

Both expose `pause()` (owner only) and `paused()`.

### 4.4 Build, test, deploy

```bash
cd contracts
~/.foundry/bin/forge build
~/.foundry/bin/forge test -vv          # 36 tests, all passing
./deploy_fuji.sh --simulate            # dry run against Fuji
./deploy_fuji.sh                       # broadcast (needs Fuji AVAX on the buyer wallet)
```

ABIs for backend/frontend: `contracts/out/MercuryRegistry.sol/MercuryRegistry.json`, `contracts/out/MercuryEscrow.sol/MercuryEscrow.json` after `forge build` (copy into your own folder).

## 5. Backend API contract (Track 1 implements, Track 2 consumes, Track 3 tests)

Backend: Rust crate `mercury` — **axum 0.8 + tokio + alloy 1** server binary, chain client and event bus.
Binds `127.0.0.1` on `MERCURY_PORT` (default **`8000`**). JSON everywhere.
Amounts in AVAX are decimal strings. Types: `shared/types.ts`; machine-readable schema: `shared/api-schema.json`.

**Implementation status (merged):** only `GET /api/status` is wired today — `{ "ok", "chainId", "blockNumber" }`
with `ok: false` / `blockNumber: null` when the chain is unreachable or `MERCURY_FORCE_SIMULATED` is set. The
rest of this section is the **target contract** the backend, frontend, tests and demo presets are built against.
Scripts, QA tests and schema files still reference the earlier FastAPI/Python plan and port `8787`; align them
as the endpoints land (see ORCH_LOG.md).

### REST

| Method | Path | Body / query | Response |
| --- | --- | --- | --- |
| GET | `/api/health` | | `{ "ok": true, "chainId": 43113, "blockNumber": number, "forgeAvailable": boolean }` |
| GET | `/api/status` | | `StatusResponse` (live registry agents, balances, contract addresses) |
| GET | `/api/agents` | | `{ "agents": AgentInfo[] }` sorted by `reputationScore` desc |
| GET | `/api/presets` | | `{ "targets": PresetTarget[], "missions": MissionPreset[] }` |
| POST | `/api/missions` | `CreateMissionRequest` | `202 { "missionId": string, "wsUrl": "/ws/missions/<id>" }` |
| GET | `/api/missions` | | `{ "missions": Mission[] }` newest first |
| GET | `/api/missions/{id}` | | `Mission` |
| GET | `/api/missions/{id}/events` | `?after=<seq>` | `{ "events": MercuryEvent[] }` (replay) |
| GET | `/api/missions/{id}/deliverables` | | `{ "deliverables": Deliverable[] }` |
| GET | `/api/missions/{id}/ledger` | | `{ "ledger": LedgerEntry[] }` |
| POST | `/api/verify/forge` | `{ "source": string, "test": string, "contractName"?: string }` | `VerificationReport` (runs real `forge test` in a temp Foundry project) |

Errors: `{ "error": { "code": string, "message": string } }` with 4xx/5xx.
CORS: allow `http://localhost:3000`.

### WebSocket

- URL: `ws://localhost:8000/ws/missions/{id}`.
- On connect the server sends `{ "event": "snapshot", "data": { "mission": Mission, "events": MercuryEvent[] } }`.
- Each update: `{ "event": "mercury", "data": MercuryEvent }`.
- After a terminal event (`mission.completed` or `mission.error`) the server sends `{ "event": "done", "data": { "missionId": string } }` and keeps the socket open for late readers.
- Optional global feed `ws://localhost:8000/ws/events` streams every `MercuryEvent` of every mission (for the marketplace activity panel).

`MercuryEvent`:
```json
{
  "seq": 7,
  "missionId": "m_01",
  "type": "task.settled",
  "timestamp": "2026-12-18T12:00:00.000Z",
  "actor": "verifier",
  "message": "Verification passed, 0.1 AVAX released to Auditor / Researcher",
  "taskId": 3,
  "chain": { "txHash": "0x...", "snowtraceUrl": "https://testnet.snowtrace.io/tx/0x...", "blockNumber": 123 },
  "data": {}
}
```

Event types and `data` payloads:

| type | data |
| --- | --- |
| `mission.created` | `{ mode, title, budgetAvax, onchainMissionId }` |
| `mission.planned` | `{ tasks: { title, kind, maxBudgetAvax, maxRetries }[] }` |
| `agent.discovered` | `{ agents: AgentInfo[] }` |
| `task.created` | `{ taskId, title, kind, verifier, maxBudgetAvax, maxRetries }` |
| `proposal.submitted` | `ProposalInfo` |
| `proposal.accepted` | `{ taskId, proposalId, specialist, priceAvax }` |
| `task.started` | `{ taskId, specialist, attempt }` |
| `agent.log` | `{ taskId?, level: "info" \| "warn" \| "error", text }` |
| `deliverable.submitted` | `Deliverable` |
| `verification.output` | `{ taskId, attempt, chunk }` (streamed forge / check output) |
| `verification.completed` | `VerificationReport` |
| `finding.reported` | `Finding` |
| `remediation.proposed` | `{ taskId, findingId, diff, patchedSource }` |
| `task.retry` | `{ taskId, retryCount, maxRetries }` |
| `task.settled` | `{ taskId, specialist, passed, paidAvax }` |
| `reputation.updated` | `{ agent, reputationScore, completedJobs, failedJobs }` |
| `budget.refunded` | `{ onchainMissionId, amountAvax }` |
| `mission.completed` | `{ summary, spentAvax, refundedAvax }` |
| `mission.error` | `{ error }` |

Every event caused by an onchain transaction carries `chain`.

## 6. Git and secret rules

- Author and committer on every commit: `Samer Gassouma <samer.samm12@gmail.com>`.
  ```bash
  export GIT_AUTHOR_NAME="Samer Gassouma" GIT_AUTHOR_EMAIL="samer.samm12@gmail.com"
  export GIT_COMMITTER_NAME="Samer Gassouma" GIT_COMMITTER_EMAIL="samer.samm12@gmail.com"
  ```
- No co-author trailers. No AI or tool names in commit messages or code comments.
- Never commit `.env`, `backend/.env`, `frontend/.env.local`, private keys or `broadcast/`, `cache/`, `out/`.
- Never print private keys in logs, docs, issues or screenshots.
- `git pull --rebase` before pushing to `main`.
- Work only inside your track's folders (see `TASKS.md`). Changes to `CONTEXT.md`, `shared/types.ts` or `contracts/` need agreement first.
- Terminology stays engineering-focused: Autonomous AI Agent Marketplace, Smart-Contract Invariant Verification & Auto-Remediation, auditor, remediation, benchmark contract.

## 7. Tracks

| Issue | Track | Folder | Owner |
| --- | --- | --- | --- |
| #1 | Contracts: MERCURY Protocol | `contracts/` | merged — 36 tests green; Fuji deploy pending faucet |
| #2 | Backend: orchestrator, Foundry verifier, Fuji web3 engine | `backend/` | merged Rust core (axum/tokio/alloy); full REST/WS contract pending |
| #3 | Frontend: command dashboard, live Snowtrace ledger | `frontend/` | merged — Next.js 15 single-page dashboard |
| #4 | QA & Testing | `tests/` | merged — fuzz/invariant + pytest + Playwright + E2E checklist; not yet runnable against the Rust API |
| #5 | Demo & Docs | `demo/`, `scripts/`, `README.md` | merged — presets, deliverables, judge README |

Issue URLs are listed in `ORCH_LOG.md`.

## 8. Infrastructure & CI

- `docker-compose.yml` runs the whole stack: backend on `:8000` (env from `backend/.env`) and frontend on
  `:3000` with `NEXT_PUBLIC_API_URL=http://localhost:8000` baked in at image build time.
- `backend/Dockerfile` builds the Rust release binary and bundles `forge` (from the Foundry image) on a
  debian-slim runtime. Known issue: its `ARG BINARY_NAME=mercury-backend` does not match the crate binary
  `mercury`, so the image build currently fails (fix: `BINARY_NAME=mercury` or a `[[bin]]` rename).
- `frontend/Dockerfile` builds the Next.js 15 app with standalone output on node:22-alpine.
- `.github/workflows/ci.yml` (push to `main` + PRs): Foundry tests, backend `cargo test`, frontend build, and —
  on push to `main` — pushes `ghcr.io/samer-gassouma/avaxcrew-backend` and `avaxcrew-frontend` images
  (`latest` + sha). Latest run: the three test/build jobs green; the images job red due to the Dockerfile issue.
- Local run: `cd backend && cargo run` (or `cargo test`); `cd frontend && npm run dev`. Several `scripts/`
  helpers still assume the old FastAPI backend on port 8787 — align before the Fuji demo run (see ORCH_LOG.md).
