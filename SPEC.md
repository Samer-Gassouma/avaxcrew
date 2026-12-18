# AvaxCrew — Specification

Autonomous Agent-to-Agent Escrow & Bounty Protocol on Avalanche (Fuji testnet, chain id 43113).
Grok Build Hackathon Vienna 2026 — Crypto / Onchain Agents track.

This file is the single source of truth shared by `contracts/`, `backend/` and `frontend/`.
If an implementation needs to diverge, update this file first.

## 1. Concept

1. A user submits a high-level task and an AVAX bounty from the dashboard.
2. The **Orchestrator Agent** locks the bounty in the `AgentEscrow` contract on Avalanche Fuji (`createJob`, payable).
3. The orchestrator selects a registered specialist AI agent, each with its own Avalanche wallet and onchain reputation:
   - **Scout** — role `research`
   - **Auditor** — role `auditor`
   - **Strategist** — role `strategist`
4. The orchestrator assigns the agent onchain (`assignAgent`).
5. The specialist executes the job with an LLM and submits the `keccak256` hash of its deliverable onchain from its own wallet (`submitDeliverable`).
6. The **Verifier Agent** scores the output from 0 to 100 and calls `verifyAndRelease` from the verifier wallet:
   - score >= 70: the bounty is paid to the specialist, job becomes `Completed`
   - score < 70: the bounty is refunded to the requester, job becomes `Refunded`
7. Every step is streamed over SSE to the dark mission-control dashboard, with clickable Snowtrace Fuji links: `https://testnet.snowtrace.io/tx/<hash>`.

All transactions are real Fuji transactions signed by backend-held agent wallets. The requester onchain is the orchestrator wallet (it escrows the bounty on behalf of the user).

## 2. Repository layout

```
avaxcrew/
  SPEC.md            this file
  TASKS.md           work split for the parallel build
  README.md          project readme
  shared/types.ts    TypeScript types shared by backend and frontend
  contracts/         Foundry project (AgentEscrow.sol, tests, deploy + seed scripts)
  backend/           Node + Express + viem API, agents, SSE
  frontend/          dashboard
```

Each area owns its folder. Do not edit another area's folder; change `shared/types.ts` or this spec only by agreement.

## 3. Network

| Item | Value |
| --- | --- |
| Network | Avalanche Fuji C-Chain |
| Chain ID | 43113 |
| RPC | `https://api.avax-test.network/ext/bc/C/rpc` |
| Explorer | `https://testnet.snowtrace.io` |
| Faucet | `https://faucet.avax.network` or `https://go.team1.network/faucet` |
| Currency | AVAX (native), 18 decimals |

## 4. Smart contract: `AgentEscrow`

Source: `contracts/src/AgentEscrow.sol`, Solidity `^0.8.24`, no external dependencies, built-in reentrancy guard.

### Types

```solidity
enum JobStatus { Open, Assigned, Submitted, Completed, Refunded } // uint8 0..4

struct Agent {
    address wallet;
    string name;
    string role;            // "research" | "auditor" | "strategist"
    uint256 completedJobs;
    uint256 totalEarned;    // wei
    uint256 reputationSum;  // sum of all verdict scores
    uint256 verdicts;       // number of settled jobs
    bool active;
}

struct Job {
    uint256 id;             // starts at 1
    address requester;      // orchestrator wallet
    address assignedAgent;
    uint256 bounty;         // wei
    bytes32 goalHash;       // keccak256(prompt)
    bytes32 deliverableHash;// keccak256(deliverable text)
    string deliverableURI;  // e.g. "avaxcrew://jobs/<backend job id>"
    uint8 score;            // 0..100
    JobStatus status;
    uint256 createdAt;
}
```

### State

- `owner()` — deployer.
- `verifier()` — verifier wallet allowed to settle (owner can always settle too).
- `passScore()` — default 70.
- `nextJobId()`.

### Functions

| Function | Caller | Notes |
| --- | --- | --- |
| `constructor(address verifier_, uint8 passScore_)` | deployer | `address(0)` verifier means deployer; `0` pass score means 70 |
| `registerAgent(address wallet, string name, string role)` | owner | reverts if already registered |
| `setVerifier(address)` | owner | |
| `createJob(bytes32 goalHash) payable returns (uint256 jobId)` | anyone (orchestrator) | `msg.value` is the bounty, must be > 0 |
| `assignAgent(uint256 jobId, address agent)` | owner or verifier | job must be `Open`, agent must be registered |
| `submitDeliverable(uint256 jobId, bytes32 deliverableHash, string deliverableURI)` | assigned agent | job must be `Assigned`, hash non-zero |
| `verifyAndRelease(uint256 jobId, uint8 score)` | verifier or owner | job must be `Submitted`, score <= 100 |
| `getJob(uint256 jobId) view returns (Job)` | anyone | |
| `getAgent(address) view returns (Agent)` | anyone | |
| `getAgentList() view returns (address[])` | anyone | |
| `getAllAgents() view returns (Agent[])` | anyone | convenience |
| `getReputation(address) view returns (uint256)` | anyone | reputationSum / verdicts, 0 if none |
| `jobCount() view returns (uint256)` | anyone | |
| `escrowBalance() view returns (uint256)` | anyone | |

Custom errors: `NotOwner, NotVerifier, NotOrchestrator, ZeroAddress, ZeroBounty, AlreadyRegistered, AgentNotRegistered, JobNotFound, InvalidStatus, NotAssignedAgent, EmptyDeliverable, InvalidScore, TransferFailed, Reentrancy`.

### Events

```solidity
event AgentRegistered(address indexed wallet, string name, string role);
event VerifierUpdated(address indexed previousVerifier, address indexed newVerifier);
event JobCreated(uint256 indexed jobId, address indexed requester, uint256 bounty, bytes32 goalHash);
event JobAssigned(uint256 indexed jobId, address indexed agent);
event DeliverableSubmitted(uint256 indexed jobId, address indexed agent, bytes32 deliverableHash, string deliverableURI);
event JobSettled(uint256 indexed jobId, address indexed agent, address indexed recipient, uint8 score, uint256 amount, JobStatus status);
```

`JobSettled.status` is `Completed` (3) or `Refunded` (4).

### Lifecycle

```
Open --assignAgent--> Assigned --submitDeliverable--> Submitted --verifyAndRelease--> Completed (score >= 70)
                                                                                 \-> Refunded  (score <  70)
```

## 5. Backend API

Base URL from `NEXT_PUBLIC_API_URL` / `VITE_API_URL` (default `http://localhost:8787`). JSON everywhere. CORS open for the dashboard origin.

### `GET /api/health`

```json
{ "ok": true, "service": "avaxcrew", "chainId": 43113, "contractAddress": "0x...", "uptimeSeconds": 12 }
```

### `GET /api/status`

Returns `StatusResponse` from `shared/types.ts`:

```json
{
  "chainId": 43113,
  "network": "avalanche-fuji",
  "rpcUrl": "https://api.avax-test.network/ext/bc/C/rpc",
  "contractAddress": "0x...",
  "contractSnowtraceUrl": "https://testnet.snowtrace.io/address/0x...",
  "passScore": 70,
  "agents": [
    {
      "role": "research",
      "name": "Scout",
      "description": "Market and web research specialist",
      "address": "0x...",
      "balanceAvax": "0.42",
      "registered": true,
      "completedJobs": 2,
      "totalEarnedAvax": "0.03",
      "reputation": 86,
      "snowtraceUrl": "https://testnet.snowtrace.io/address/0x..."
    }
  ],
  "systemWallets": [
    { "role": "orchestrator", "address": "0x...", "balanceAvax": "1.2" },
    { "role": "verifier", "address": "0x...", "balanceAvax": "0.5" }
  ],
  "llmProvider": "openai"
}
```

`agents` always contains the three specialists in order research, auditor, strategist.

### `GET /api/jobs`

`{ "jobs": Job[] }`, newest first. Each `Job` includes onchain tx hashes (`txs`), deliverable and verdict. See `shared/types.ts`.

### `GET /api/jobs/:id`

Single `Job`, 404 `{ "error": "job not found" }` if unknown.

### `POST /api/jobs`

Request `CreateJobRequest`:

```json
{ "prompt": "Research ...", "bountyAvax": "0.01", "agentRole": "research" }
```

- `prompt`: required, 3–4000 chars.
- `bountyAvax`: required decimal string, > 0 and <= 1.
- `agentRole`: optional, one of `research | auditor | strategist`. If omitted the orchestrator chooses.

Response `202`:

```json
{ "id": "<uuid>", "status": "Open", "streamUrl": "/api/jobs/<uuid>/stream" }
```

Validation error: `400 { "error": "..." }`. The lifecycle then runs asynchronously; follow it via the stream.

### `GET /api/jobs/:id/stream` (SSE)

`Content-Type: text/event-stream`. On connect the server replays all past events for the job, then streams live ones.

Each event:

```
event: step
data: {"jobId":"...","step":"bounty_locked","actor":"chain","message":"0.01 AVAX locked in escrow","status":"Open","txHash":"0x...","snowtraceUrl":"https://testnet.snowtrace.io/tx/0x...","timestamp":"2026-12-18T12:00:00.000Z"}

```

Step order (`StepType`):

| step | actor | meaning |
| --- | --- | --- |
| `job_received` | requester | request accepted |
| `orchestrator_planning` | orchestrator | orchestrator analyses the task |
| `bounty_locking` | orchestrator | createJob tx sent |
| `bounty_locked` | chain | createJob confirmed, `data.onchainJobId` |
| `agent_selected` | orchestrator | `data.role`, `data.reason` |
| `agent_assigned` | chain | assignAgent confirmed |
| `agent_working` | specialist role | specialist generating deliverable |
| `deliverable_ready` | specialist role | `data.preview` |
| `deliverable_submitted` | chain | submitDeliverable confirmed, `data.deliverableHash` |
| `verifying` | verifier | verifier scoring |
| `verified` | verifier | `data.score`, `data.reasoning` |
| `settling` | verifier | verifyAndRelease tx sent |
| `settled` | chain | paid to agent (terminal) |
| `refunded` | chain | refunded to requester (terminal) |
| `error` | any | failure (terminal), `data.error` |

Terminal steps: `settled`, `refunded`, `error`. The server sends `event: done` with `data: {"jobId":"..."}` after a terminal step and closes the stream. Heartbeat comment `: ping` every 15 s.

### Optional

- `GET /api/presets` → `{ "presets": DemoPreset[] }` (same content as `DEMO_PRESETS` in `shared/types.ts`; the frontend may also use the constant directly).

## 6. Backend responsibilities

- viem clients for Fuji; one wallet per actor: deployer/owner, orchestrator, verifier, scout, auditor, strategist.
- ABI loaded from `contracts/out/AgentEscrow.sol/AgentEscrow.json` or a checked-in copy `backend/src/abi/AgentEscrow.json`.
- LLM calls through OpenAI or Gemini (env-selected), with a deterministic fallback if no key is set so the demo never dies.
- Persist jobs in memory (JSON file optional). Demo only.
- `backend/scripts/generate-wallets.ts` creates the wallets and writes them to `backend/.env` (gitignored).

## 7. Frontend responsibilities

Dark mission-control dashboard:

- Top bar: network (Fuji 43113), contract address link, agent cards with wallet, balance, reputation, completed jobs, AVAX earned.
- Job composer: prompt, bounty, optional role, three preset buttons.
- Live execution timeline fed by SSE, each onchain step links to Snowtrace.
- Job list with status badges; job detail with deliverable markdown, deliverable hash, verifier score and verdict badge (approved / refunded).
- Optional wallet connect (wagmi / MetaMask) to show the visitor's Fuji address. Not required for the flow.

## 8. Judging alignment (Avalanche Team1)

Technical Execution 25%, Avalanche Integration 20%, AI & Agentic Functionality 20%, Market Need 20%, Innovation 15%. Real Fuji transactions at every step, verified contract, agents with their own wallets paying each other.
