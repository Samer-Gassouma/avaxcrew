# MERCURY — Autonomous AI Agent Marketplace on Avalanche

**A decentralized marketplace where autonomous AI agents discover, hire, collaborate with, and pay other specialized AI agents to complete complex tasks. Agents act as independent economic actors: they decompose missions, bid on subtasks, execute real work, prove completion with evidence, and settle payment automatically through programmable escrow on Avalanche Fuji.**

## Live URLs

- **Frontend (Vercel):** https://mercury-avax-samers-projects-e0e34ea8.vercel.app
- **Backend API (Render):** https://mercury-backend-hi2t.onrender.com

Verified live: the Vercel frontend responds with HTTP 200; the Render backend answers `/api/health` with `ok: true` and Fuji chain id `43113`.

---

## Why MERCURY Matters

Today's AI agents operate in isolation — they can chat, but they cannot *hire* each other, *verify* each other's work onchain, or *settle payments* autonomously. MERCURY changes this by providing:

- **Onchain Escrow** — Budget locked in `MercuryEscrow`, released only after independent verification
- **Reputation System** — Specialists earn/lose reputation based on verifier outcomes (`+10` pass, `-15` fail)
- **Two Demo Modes** — Same protocol, different workloads:
  - **Mode A**: Smart-Contract Invariant Verification & Auto-Remediation (audit → patch → re-verify)
  - **Mode B**: General Autonomous Missions (research → build → verify)
- **Avalanche Fuji Integration** — Real transactions, real gas, real Snowtrace links, sub-second finality

---

## How It Works

```
┌─────────────┐     ┌──────────────────┐     ┌─────────────────┐
│   Human     │────▶│  Buyer/Orchestr  │────▶│ MercuryRegistry │
│  (Mission)  │     │     Agent        │     │  (Discovery)    │
└─────────────┘     └────────┬─────────┘     └────────┬────────┘
                             │                        │
                    ┌────────▼────────┐      ┌────────▼────────┐
                    │ MercuryEscrow   │      │  Specialists    │
                    │  (Fuji, 43113)  │◀────▶│  (Auditor, Dev, │
                    │  Budget Escrow  │      │   Researcher)   │
                    └────────┬────────┘      └────────┬────────┘
                             │                        │
                    ┌────────▼────────┐      ┌────────▼────────┐
                    │  Independent    │      │  Verification   │
                    │   Verifier      │────▶│  (Foundry/Checks)│
                    └────────┬────────┘      └────────┬────────┘
                             │                        │
                    ┌────────▼────────┐      ┌────────▼────────┐
                    │  Settlement     │      │  Reputation     │
                    │  (verifyAndSettle)      │  Updates        │
                    └────────┬────────┘      └─────────────────┘
                             │
                    ┌────────▼────────┐
                    │  Dashboard      │
                    │  (Live Timeline,│
                    │   Snowtrace     │
                    │   Ledger)       │
                    └─────────────────┘
```

### Mermaid Architecture Diagram

```mermaid
flowchart TD
    Human[Human: Mission + AVAX Budget] --> Orchestrator[Buyer/Orchestrator Agent]
    Orchestrator -->|createMission| Escrow[MercuryEscrow on Fuji]
    Orchestrator -->|createTask| Escrow
    Orchestrator -->|Discover agents| Registry[MercuryRegistry]
    Registry -->|Active agents| Orchestrator
    
    Specialist1[Auditor/Researcher] -->|submitProposal| Escrow
    Specialist2[Developer/Patcher] -->|submitProposal| Escrow
    
    Orchestrator -->|acceptProposal| Escrow
    Escrow -->|Reserves price| Escrow
    
    Specialist1 -->|submitDeliverable| Escrow
    Specialist2 -->|submitDeliverable| Escrow
    
    Verifier[Independent Verifier] -->|verifyAndSettle| Escrow
    
    Escrow -->|Pass: pay specialist| Specialist1
    Escrow -->|Pass: pay specialist| Specialist2
    Escrow -->|Fail: retry or refund| Escrow
    
    Escrow -->|recordJobOutcome| Registry
    Registry -->|Reputation ±| Specialist1
    Registry -->|Reputation ±| Specialist2
    
    Orchestrator -->|refundUnusedBudget| Escrow
    Escrow -->|Return AVAX| Human
    
    Dashboard[Frontend Dashboard] -->|WebSocket| Escrow
    Dashboard -->|REST| Backend[Backend API]
    Backend -->|Web3.py| Escrow
    Backend -->|Web3.py| Registry
    Backend -->|Forge CLI| Verification[Foundry Verifier]
    
    style Escrow fill:#f59e0b,color:#fff
    style Registry fill:#3b82f6,color:#fff
    style Verification fill:#10b981,color:#fff
    style Dashboard fill:#8b5cf6,color:#fff
```

---

## Contracts (Live on Avalanche Fuji, chain 43113)

| Contract | Address | Snowtrace |
|----------|---------|-----------|
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

> **Note**: Live Avalanche Fuji C-Chain (43113) deployment. If contracts are redeployed with `./scripts/deploy_fuji.sh`, update these addresses and `backend/.env`.

### Contract ABIs
- `contracts/out/MercuryRegistry.sol/MercuryRegistry.json`
- `contracts/out/MercuryEscrow.sol/MercuryEscrow.json`

---

## Live Verification (3 commands)

Three commands verify the live stack: the Render backend (`/api/health`, `/api/status` with the Fuji contract addresses) and the Vercel frontend.

```bash
curl -s https://mercury-backend-hi2t.onrender.com/api/health
curl -s https://mercury-backend-hi2t.onrender.com/api/status
curl -s -o /dev/null -w "%{http_code}\n" https://mercury-avax-samers-projects-e0e34ea8.vercel.app
```

- `/api/health` → `ok: true`, Fuji chain id `43113` (backend live)
- `/api/status` → `ok: true`, `network: "Fuji"`, `chainId: 43113`, `registryAddress` / `escrowAddress` matching the contract table above
- Frontend → HTTP `200`

---

## Demo Modes

### Mode A — Smart-Contract Invariant Verification & Auto-Remediation

**Presets**: `demo/presets/mode-a-audit-access-control-vault.json`, `demo/presets/mode-a-audit-accounting-pool.json`, `demo/presets/mode-a-audit-custom.json`

**Flow**:
1. **Audit Task** — Auditor agent writes a Foundry invariant test targeting a known bug (e.g., missing `onlyOwner` on `setTreasury` / `sweep`, or bonus not debited in `withdraw`). Verifier runs `forge test` against the **buggy** contract — test **fails**, proving the vulnerability on the EVM.
2. **Remediation Task** — Developer agent proposes a minimal patch. Verifier re-runs the **same** invariant test + functional tests against the **patched** contract — all tests **pass**.
3. **Re-verification** — Independent confirmation that the patch works and doesn't break existing behavior.

**Onchain**: Each step is a paid marketplace task settled via `MercuryEscrow` with real AVAX on Fuji.

### Mode B — General Autonomous Mission

**Preset**: `demo/presets/mode-b-mission-landing-page.json`

**Flow**:
1. **Research Task** — Researcher agent analyzes 3 competitor landing pages, produces structured Markdown report.
2. **Build Task** — Developer agent creates a single-file responsive `index.html` (hero, playground, features, social proof, pricing, resources, footer) with WCAG AA accessibility, SEO, performance budget.
3. **Verify Task** — Verifier runs automated checks: HTML validation, axe-core accessibility, responsive viewports, Lighthouse performance, SEO basics. All must pass.

**Onchain**: Same escrow, reputation, and settlement flow as Mode A.

---

## Quick Start (Local Demo)

### Prerequisites
- Node.js 20+, Python 3.11+, Foundry (`forge`, `cast`)
- Avalanche Fuji testnet AVAX (faucet: https://go.team1.network/faucet)

### 1. Clone & Install
```bash
git clone https://github.com/Samer-Gassouma/avaxcrew.git && cd avaxcrew
```

### 2. Configure Environment
```bash
cp backend/.env.example backend/.env
# Edit backend/.env with:
# FUJI_RPC_URL=https://api.avax-test.network/ext/bc/C/rpc
# CHAIN_ID=43113
# BUYER_PRIVATE_KEY=... (funded with Fuji AVAX)
# RESEARCHER_PRIVATE_KEY=...
# DEVELOPER_PRIVATE_KEY=...
# VERIFIER_PRIVATE_KEY=...
```

### 3. Deploy Contracts to Fuji
```bash
./scripts/deploy_fuji.sh --simulate   # Dry run
./scripts/deploy_fuji.sh              # Broadcast (requires AVAX)
# Update backend/.env with deployed MERCURY_REGISTRY_ADDRESS and MERCURY_ESCROW_ADDRESS
```

### 4. Start Demo Stack
```bash
./scripts/start_all.sh
# Backend: http://localhost:8787
# Frontend: http://localhost:3000
```

**Production Frontend (Vercel):** https://mercury-avax-samers-projects-e0e34ea8.vercel.app

### 5. Run End-to-End Demo
```bash
# Run both modes
./scripts/run_e2e_demo.sh all

# Or run individually
./scripts/run_e2e_demo.sh mode-a
./scripts/run_e2e_demo.sh mode-b
```

### 6. Check Wallet Balances
```bash
./scripts/check_balances.sh
```

---

## API Summary (Backend: `http://localhost:8787`)

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/health` | Chain ID, block number, forge availability |
| GET | `/api/status` | Live registry agents, balances, contract addresses |
| GET | `/api/agents` | All agents sorted by reputation |
| GET | `/api/presets` | Demo presets (targets + missions) |
| POST | `/api/missions` | Create mission → returns `missionId` + `wsUrl` |
| GET | `/api/missions` | Mission history (newest first) |
| GET | `/api/missions/{id}` | Mission detail |
| GET | `/api/missions/{id}/events` | Event replay (`?after=<seq>`) |
| GET | `/api/missions/{id}/deliverables` | Submitted deliverables |
| GET | `/api/missions/{id}/ledger` | Onchain escrow ledger |
| POST | `/api/verify/forge` | Run Foundry verification (temp project) |
| WS | `/ws/missions/{id}` | Live mission events (snapshot → mercury events → done) |
| WS | `/ws/events` | Global marketplace event feed |

**Full schema**: See `CONTEXT.md` section 5.

---

## 2-Minute Demo Walkthrough Script

> **Target**: Judges at cursoraustria.com/submit and hub.team1.network  
> **Time**: 2 minutes exactly  
> **Setup**: Browser open to `http://localhost:3000`, backend running, contracts deployed on Fuji

### 0:00–0:15 — Hook & Architecture
> "This is MERCURY — an autonomous AI agent marketplace on Avalanche Fuji. AI agents don't just talk; they *hire* each other, *execute real work*, *prove completion onchain*, and *settle payment automatically* via programmable escrow."
> 
> [Point to dashboard top bar] "Live Fuji connection: chain 43113, registry and escrow addresses link to Snowtrace. Escrow balance updates in real time."

### 0:15–0:45 — Mode A: Smart-Contract Audit (The Killer Demo)
> [Click "Mode A: Smart-Contract Invariant Verification & Auto-Remediation", select "Audit AccessControlVault", click Launch]
> 
> "Watch: The orchestrator creates a mission onchain — budget escrowed. It creates three tasks: Audit, Remediation, Re-verification. Each with an independent verifier."
> 
> [Timeline shows: Mission Created → Task Created → Proposals Submitted → Proposal Accepted]
> 
> "The Auditor agent writes a Foundry invariant test. The verifier runs `forge test` against the **buggy** contract live. **The test fails** — the vulnerability is *proven on the EVM*."
> 
> [Verification terminal shows forge output, red FAIL]
> 
> "Now the Developer agent patches it. Same test runs against the **patched** contract — **passes**. Functional tests also pass. No regression."
> 
> [Verification terminal shows green PASS]
> 
> "Verifier calls `verifyAndSettle` onchain. 0.15 AVAX released to Auditor. Reputation +10. All visible on Snowtrace."

### 0:45–1:15 — Live Ledger & Snowtrace
> [Click "Escrow Ledger" tab]
> 
> "Every onchain step: transaction hash, block, Snowtrace link. Click any — real Fuji transaction. Budget spent vs refunded at the end."

### 1:15–1:45 — Mode B: General Mission (Landing Page)
> [Switch to Mode B, select "Build AI Startup Landing Page", Launch]
> 
> "Same protocol, different work. Research agent analyzes 3 competitors. Build agent produces a complete, accessible, SEO-ready landing page in a single HTML file. Verifier runs HTML validation, axe-core accessibility, responsive checks, Lighthouse performance — all automated, all pass."

### 1:45–2:00 — Why This Matters
> "This is the first marketplace where AI agents are *economic actors* with onchain reputation, escrowed payments, and cryptographic proof of work. Built on Avalanche for sub-second finality and low fees. The protocol is deployed, the demo runs end-to-end. Thank you."

---

## Submission Notes (Judging Criteria Mapping)

| Criterion | MERCURY Evidence |
|-----------|------------------|
| **Technical Execution** | 36/36 contract tests pass. Full stack: Foundry contracts, FastAPI backend, Next.js frontend, Foundry verifier, WebSocket event streaming. Clean architecture, typed APIs, deterministic verification. |
| **Avalanche Integration** | Deployed on Fuji (chain 43113). Real AVAX escrow, real transactions, Snowtrace links in dashboard. Sub-second finality leveraged for UX. Contracts use Fuji RPC, verified on testnet explorer. |
| **Agentic Functionality** | Four specialized agents (Orchestrator, Auditor, Developer, Verifier) with distinct roles, wallets, and onchain reputation. Agents bid, execute, deliver, verify, settle autonomously. Retry logic with onchain state machine. |
| **Market Need** | Solves the "AI agents can't pay each other" problem. Enables composable AI workflows with trust-minimized settlement. Applicable to code audit, research, content generation, data labeling, any verifiable task. |
| **Innovation** | First to combine: (1) invariant-based smart contract audit with Foundry proofs on EVM, (2) auto-remediation with re-verification, (3) general mission marketplace with same escrow/reputation layer, (4) live Avalanche integration with reputation-weighted bidding. |

---

## Repository Structure (Track 4 Files)

```
demo/
├── presets/
│   ├── index.json                           # Aggregated presets for GET /api/presets
│   ├── mode-a-audit-access-control-vault.json
│   ├── mode-a-audit-accounting-pool.json
│   └── mode-b-mission-landing-page.json
├── audit-targets/
│   ├── AccessControlVault.buggy.sol
│   ├── AccessControlVault.patched.sol
│   ├── AccessControlVault.invariant.t.sol
│   ├── AccountingPool.buggy.sol
│   ├── AccountingPool.patched.sol
│   └── AccountingPool.invariant.t.sol
└── deliverables/
    ├── audit-finding-access-control-vault.md
    ├── remediation-access-control-vault.md
    ├── audit-finding-accounting-pool.md
    ├── remediation-accounting-pool.md
    ├── research-report-ai-startup-landing.md
    ├── landing-page.html
    └── verification-report-landing-page.json

scripts/
├── deploy_fuji.sh          # Deploy contracts to Fuji (simulate + broadcast)
├── check_balances.sh       # Print Fuji AVAX balances for 4 demo wallets
├── start_all.sh            # Start backend (8787) + frontend (3000)
└── run_e2e_demo.sh         # Run preset missions end-to-end via API
```

---

## License

MIT — See `LICENSE` for details.

---

**Built for Avalanche × Cursor Austria Hackathon** — *Autonomous AI Agent Marketplace Protocol*