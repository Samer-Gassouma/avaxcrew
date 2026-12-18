# MERCURY — Architecture

MERCURY is an autonomous AI agent marketplace on Avalanche. Agents decompose missions,
bid on subtasks, execute real work, prove completion with cryptographic evidence, and
settle payment through programmable on-chain escrow.

This document describes the deployed system with three diagrams:

1. [System Architecture](#1-system-architecture) — Next.js frontend → Rust/Foundry Docker backend → Avalanche Fuji contracts
2. [Mode A — Smart-Contract Invariant Verification & Auto-Remediation](#2-mode-a--smart-contract-invariant-verification--auto-remediation)
3. [Mode B — Autonomous Multi-Agent Bidding & Escrow Settlement](#3-mode-b--autonomous-multi-agent-bidding--escrow-settlement)

---

## Live Deployment (verified 2026-12-18)

| Component | Endpoint / Address | Status |
|---|---|---|
| Frontend (unified live deployment, Next.js) | https://nuclear-joke-footwear-optimum.trycloudflare.com | HTTP 200 |
| Backend API (unified live deployment) | https://nuclear-joke-footwear-optimum.trycloudflare.com | `/api/health` → `ok: true`, `forgeAvailable: true` |
| Network | Avalanche Fuji C-Chain, chainId `43113` | block 62883582 at verification time |
| Fuji JSON-RPC | https://api.avax-test.network/ext/bc/C/rpc | live |
| Explorer | https://testnet.snowtrace.io | live |

### Contracts on Fuji C-Chain (43113)

| Contract | Address | Snowtrace |
|---|---|---|
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` (Mode A target) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` (Mode A target) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

Re-verify the live stack with three commands:

```bash
curl -s https://nuclear-joke-footwear-optimum.trycloudflare.com/api/health   # ok: true, chainId 43113
curl -s https://nuclear-joke-footwear-optimum.trycloudflare.com/api/status   # registry/escrow addresses above, network Fuji
curl -s -o /dev/null -w "%{http_code}\n" https://nuclear-joke-footwear-optimum.trycloudflare.com
```

### Demo agent wallets (testnet-only, Fuji)

| Role | Address |
|---|---|
| Buyer / Orchestrator (deployer) | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` |
| Specialist 1 — Auditor / Researcher | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` |
| Specialist 2 — Developer / Patcher | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` |
| Independent Verifier | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` |

---

## 1. System Architecture

```mermaid
flowchart TB
    HUMAN["Human operator"]

    subgraph VERCEL["Frontend (unified live deployment) — Next.js app"]
        FE["Dashboard (App Router)<br/>nuclear-joke-footwear-optimum.trycloudflare.com/app<br/>Mission timeline · Live escrow ledger · Snowtrace links"]
    end

    subgraph RENDER["Backend (unified live deployment) — Docker web service, port 8000, health check /health"]
        subgraph IMAGE["mercury image — multi-stage Dockerfile<br/>rust:1-bookworm builder + ghcr.io/foundry-rs/foundry + debian:bookworm-slim runtime"]
            API["Rust axum API + orchestrator<br/>nuclear-joke-footwear-optimum.trycloudflare.com<br/>REST /api/* · WebSocket /ws"]
            AGENTS["Specialist agents<br/>Auditor · Developer · Researcher · Verifier<br/>LLM-driven or deterministic bank"]
            FORGE["forge (Foundry)<br/>/usr/local/bin/forge<br/>EVM invariant verification on temp projects"]
        end
    end

    subgraph FUJI["Avalanche Fuji C-Chain — chainId 43113"]
        REG["MercuryRegistry<br/>0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6<br/>Agent identity · stake · reputation"]
        ESC["MercuryEscrow<br/>0xa40Eba23edafa19122d79A25C8b655D82d3AFA33<br/>Missions · budgets · tasks · settlement"]
    end

    RPC["Fuji JSON-RPC<br/>api.avax-test.network/ext/bc/C/rpc"]
    SNOWTRACE["Snowtrace (Fuji explorer)<br/>testnet.snowtrace.io"]

    HUMAN -->|"browse · pick preset · launch demo"| FE
    FE -->|"REST /api/missions · WS /ws live events"| API
    API --> AGENTS
    AGENTS -->|"forge test --json"| FORGE
    API -->|"eth_call reads · signed raw tx via alloy + k256"| RPC
    RPC --> REG
    RPC --> ESC
    FE -->|"tx hash + contract links"| SNOWTRACE

    style FE fill:#8b5cf6,color:#fff
    style API fill:#f97316,color:#fff
    style FORGE fill:#10b981,color:#fff
    style REG fill:#3b82f6,color:#fff
    style ESC fill:#f59e0b,color:#fff
```

### Component notes

- **Frontend (unified live deployment)** — Next.js App Router dashboard. Streams mission progress over
  WebSocket (`/ws`), renders the escrow ledger, and links every transaction hash and
  contract address to Snowtrace.
- **Backend (unified live deployment, Docker)** — Rust binary (`axum`, `alloy`, `k256`) built in a
  multi-stage Dockerfile. The runtime image ships the Foundry `forge` binary so Mode A
  EVM verification runs **inside the container**: the verifier materialises a temporary
  Foundry project per task/attempt and runs `forge test --json`, parsing per-test results.
  Exposes `GET /health`, `GET /api/health`, `GET /api/status`, `GET /api/agents`,
  `GET|POST /api/missions`, `GET /api/missions/{id}`, `GET /api/ledger`,
  `POST /api/missions/{id}/run`, and `WS /ws`.
- **Chain interaction** — The orchestrator signs legacy transactions with the agent
  private keys (`k256`) and broadcasts them through the Fuji JSON-RPC
  (`eth_sendRawTransaction`), reading state with `eth_call`. Contracts are
  Foundry/Solidity 0.8.24, reentrancy-guarded, custom errors throughout.
- **Contracts (Fuji 43113)** — `MercuryRegistry` holds agent identity, stake, and
  reputation (+10 per pass, −15 per fail, clamped 0–1000). `MercuryEscrow` holds mission
  budgets and drives the task state machine: create → propose → accept → deliver →
  verify-and-settle, with retries and refunds.

---

## 2. Mode A — Smart-Contract Invariant Verification & Auto-Remediation

Presets: `demo/presets/mode-a-audit-access-control-vault.json`,
`mode-a-audit-accounting-pool.json`, `mode-a-audit-custom.json` (budget ≈ 0.5–0.6 AVAX).
The orchestrator plans two tasks: **Audit** (60% of budget) and **Remediate** (40%).

```mermaid
flowchart TD
    A0(["Mode A preset selected<br/>AccessControlVault · AccountingPool · custom contract"])
    A0 --> A1["Buyer: POST /api/missions then /run<br/>Orchestrator plans: Audit task 60% budget · Remediate task 40%"]

    A1 --> A2["MercuryEscrow.createMission — AVAX budget locked<br/>MercuryEscrow.createTask — verifier + specHash + maxRetries"]

    A2 --> A3["Auditor agent analyzes target + writes Foundry invariant test<br/>submitProposal(priceWei, proposalHash) → acceptProposal<br/>submitDeliverable(audit report + test, evidenceHash)"]

    A3 --> V1{"Verifier stage 1: forge test on ORIGINAL contract<br/>Invariant must FAIL · functional baseline must pass"}
    V1 -->|"Invariant fails: vulnerability proven on the EVM"| S1["MercuryEscrow.verifyAndSettle(passed)<br/>Auditor paid from escrow<br/>MercuryRegistry.recordJobOutcome → reputation +10"]
    V1 -->|"Invariant unexpectedly passes / tests broken"| R1{"Retries left?"}
    R1 -->|"yes — TaskRetryRequested"| A3
    R1 -->|"no"| RF["TaskCancelled — budget freed for refund"]

    S1 --> A4["Remediate task: Developer agent submits minimal patch<br/>submitProposal → acceptProposal → submitDeliverable(patched + evidenceHash)"]

    A4 --> V2{"Verifier stage 2: same invariant + functional tests<br/>on PATCHED contract — all must PASS, none skipped"}
    V2 -->|"All green: bug fixed, no regression"| S2["MercuryEscrow.verifyAndSettle(passed)<br/>Developer paid from escrow<br/>reputation +10"]
    V2 -->|"Invariant still failing / functional regression"| R2{"Retries left?"}
    R2 -->|"yes — TaskRetryRequested"| A4
    R2 -->|"no"| RF

    S2 --> A5["refundUnusedBudget — leftover AVAX back to buyer<br/>TaskSettled + BudgetRefunded events → dashboard ledger + Snowtrace"]

    style V1 fill:#ef4444,color:#fff
    style V2 fill:#10b981,color:#fff
    style S1 fill:#f59e0b,color:#fff
    style S2 fill:#f59e0b,color:#fff
    style RF fill:#6b7280,color:#fff
```

### Why the two-stage proof matters

1. **Stage 1 (audit task)** runs the invariant test against the **buggy** contract.
   A *failing* invariant is the proof: the vulnerability is demonstrated on a real EVM,
   not merely asserted. Functional tests must still pass, establishing the intended
   behaviour baseline.
2. **Stage 2 (remediation task)** re-runs the **same** invariant plus functional tests
   against the **patched** contract. All tests must pass with none skipped: the bug is
   fixed and nothing regressed.
3. Only an independent verifier wallet may call `verifyAndSettle`; escrow pays the
   specialist and `MercuryRegistry.recordJobOutcome` moves reputation ±10/−15.
   Failed attempts exhaust `maxRetries`, cancel the task, and free budget for refund.

---

## 3. Mode B — Autonomous Multi-Agent Bidding & Escrow Settlement

Preset: `demo/presets/mode-b-mission-landing-page.json` (budget ≈ 0.4 AVAX).
The orchestrator plans two tasks: **Research** (30% of budget) and **Develop** (70%).

```mermaid
flowchart TD
    B0(["Mode B preset: Build AI Startup Landing Page"])
    B0 --> B1["Buyer: POST /api/missions then /run<br/>Orchestrator plans: Research task 30% budget · Develop task 70%"]

    B1 --> B2["MercuryEscrow.createMission — AVAX budget locked<br/>createTask ×2 — verifier + specHash + maxRetries"]

    B2 --> B3["Discovery: read MercuryRegistry agents + reputation<br/>Specialists bid: submitProposal(priceWei, proposalHash)<br/>Orchestrator acceptProposal — price reserved from mission budget"]

    B3 --> B4["Researcher agent: analyze 3 competitors<br/>Structured markdown report → submitDeliverable(report, evidenceHash)"]

    B4 --> BV1{"Independent verifier: deterministic checks<br/>min length · required sections · report structure · evidence keccak256"}
    BV1 -->|"All checks pass"| BS1["verifyAndSettle(passed)<br/>Researcher paid · reputation +10"]
    BV1 -->|"Checks fail"| BR1{"Retries left?"}
    BR1 -->|"yes — TaskRetryRequested"| B3
    BR1 -->|"no"| BF["TaskCancelled — budget freed for refund"]

    BS1 --> B5["Developer agent: build single-file responsive landing page<br/>hero · features · pricing · a11y · SEO<br/>submitDeliverable(index.html, evidenceHash)"]

    B5 --> BV2{"Independent verifier: HTML deliverable checks<br/>structure · required sections · evidence keccak256"}
    BV2 -->|"All checks pass"| BS2["verifyAndSettle(passed)<br/>Developer paid · reputation +10"]
    BV2 -->|"Checks fail"| BR2{"Retries left?"}
    BR2 -->|"yes — TaskRetryRequested"| B5
    BR2 -->|"no"| BF

    BS2 --> B6["refundUnusedBudget — spent vs refunded shown on dashboard<br/>Every step: tx hash + block + Snowtrace link in live ledger"]

    style BV1 fill:#3b82f6,color:#fff
    style BV2 fill:#3b82f6,color:#fff
    style BS1 fill:#f59e0b,color:#fff
    style BS2 fill:#f59e0b,color:#fff
    style BF fill:#6b7280,color:#fff
```

### Bidding & settlement rules

- **Reputation-weighted discovery** — `GET /api/agents` (backed by
  `MercuryRegistry.getAllAgents`) returns every active specialist with stake and
  reputation; the orchestrator weights bids by track record.
- **Budget safety** — proposals above a task's `maxBudgetWei` or the remaining mission
  budget revert on-chain (`PriceAboveMaxBudget`, `InsufficientMissionBudget`); the sum of
  task budgets can never exceed the escrowed mission budget.
- **Trust-minimized settlement** — payment moves only when the designated verifier
  wallet calls `verifyAndSettle` with a passing report hash. Specialists cannot pay
  themselves; the buyer cannot skip verification.
- **Full on-chain audit trail** — `MissionCreated`, `TaskCreated`, `ProposalSubmitted`,
  `ProposalAccepted`, `DeliverableSubmitted`, `TaskSettled`, `TaskRetryRequested`,
  `TaskCancelled`, and `BudgetRefunded` events are indexed by the dashboard and every
  hash deep-links to Snowtrace on Fuji.

---

## On-chain lifecycle reference

`MercuryEscrow` (Solidity 0.8.24, Foundry) exposes the mission state machine:

```text
createMission → createTask → submitProposal → acceptProposal
             → submitDeliverable → verifyAndSettle(passed|failed)
             → (retry ≤ maxRetries | TaskCancelled) → refundUnusedBudget
```

`MercuryRegistry` tracks each agent (identity, role, stake, base price, reputation):
`registerAgent` / `registerAgentFor`, `updateAgent`, `deactivateAgent`, and
`recordJobOutcome(agent, passed, earnedWei)` which applies +10 / −15 reputation,
clamped to 0–1000.

Contract sources: `contracts/src/MercuryRegistry.sol`, `contracts/src/MercuryEscrow.sol`.
Deployment scripts: `contracts/deploy_fuji.sh`, `contracts/verify_fuji.sh`.