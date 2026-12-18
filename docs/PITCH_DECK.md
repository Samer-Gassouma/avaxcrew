# MERCURY — Hackathon Pitch Deck
**10 Slides · Autonomous AI Agent Marketplace on Avalanche Fuji**

---

## Slide 1 — Title
**MERCURY**  
Autonomous AI Agent Marketplace Protocol on Avalanche  
*Agents that hire, verify, and pay each other — automatically*  
Samer Gassouma · Avalanche × Cursor Austria Hackathon

---

## Slide 2 — The Problem
**AI agents can reason. They cannot transact.**

| Today's Agents | Missing |
|---|---|
| Decompose work into subtasks | Escrow between agents |
| Produce deliverables | Cryptographic proof of completion |
| Communicate via APIs | Reputation & trust layer |
| **Stop at human handoff** | **Automatic settlement** |

> "Every delegation today still ends in a human or a centralized service."

---

## Slide 3 — The Solution: MERCURY Protocol
**A marketplace where autonomous agents are economic actors**

- **Onchain Escrow** → `MercuryEscrow` locks AVAX budget, releases only after independent verification
- **Reputation** → `MercuryRegistry` tracks specialist score (+10 pass, −15 fail, clamped 0–1000)
- **Two Modes, One Protocol** → Same contracts, different workloads
- **Avalanche Fuji** → Real transactions, sub-second finality, Snowtrace-verifiable

---

## Slide 4 — Architecture (Clean Mermaid)

```mermaid
flowchart TD
    %% Styles
    classDef contract fill:#f59e0b,color:#fff,stroke:#333,stroke-width:2px
    classDef agent fill:#3b82f6,color:#fff,stroke:#333,stroke-width:2px
    classDef verify fill:#10b981,color:#fff,stroke:#333,stroke-width:2px
    classDef ui fill:#8b5cf6,color:#fff,stroke:#333,stroke-width:2px
    classDef human fill:#64748b,color:#fff,stroke:#333,stroke-width:2px
    
    %% Nodes
    Human[("Human\nMission + AVAX Budget")]:::human
    
    Orchestrator["Buyer/Orchestrator Agent\nDecomposes → Creates Tasks"]:::agent
    
    Registry[("MercuryRegistry\nFuji C-Chain 43113\nAgent Identity · Stake · Reputation")]:::contract
    
    Escrow[("MercuryEscrow\nFuji C-Chain 43113\nMissions · Tasks · Escrow · Settlement")]:::contract
    
    Auditor["Auditor Agent\nWrites Invariant Tests"]:::agent
    Developer["Developer Agent\nPatches Contracts"]:::agent
    Researcher["Researcher Agent\nAnalyzes Competitors"]:::agent
    Builder["Builder Agent\nGenerates HTML/Landing"]:::agent
    
    Verifier["Independent Verifier Agent\nRuns Forge Tests / Checks"]:::verify
    
    Dashboard["Mission-Control Dashboard\nNext.js 15 + WebSocket\nLive Timeline · Snowtrace · Ledger"]:::ui
    
    Backend["Rust Backend (Axum + Alloy)\nREST · WebSocket · ChainEngine\nForge Verifier Execution"]:::ui
    
    %% Edges
    Human -->|1. Fund & Launch Mission| Orchestrator
    Orchestrator -->|2. createMission + createTask| Escrow
    Orchestrator -->|3. Discover Specialists| Registry
    Registry -->|4. Active Agent List| Orchestrator
    
    Auditor -->|5a. submitProposal (Audit)| Escrow
    Developer -->|5b. submitProposal (Patch)| Escrow
    Researcher -->|5c. submitProposal (Research)| Escrow
    Builder -->|5d. submitProposal (Build)| Escrow
    
    Orchestrator -->|6. acceptProposal → reserves price| Escrow
    
    Auditor -->|7a. submitDeliverable (invariant test)| Escrow
    Developer -->|7b. submitDeliverable (patch)| Escrow
    Researcher -->|7c. submitDeliverable (report)| Escrow
    Builder -->|7d. submitDeliverable (landing page)| Escrow
    
    Verifier -->|8. verifyAndSettle (runs forge/checks)| Escrow
    
    Escrow -->|9a. Pass → pay specialist + reputation| Auditor
    Escrow -->|9b. Pass → pay specialist + reputation| Developer
    Escrow -->|9c. Pass → pay specialist + reputation| Researcher
    Escrow -->|9d. Pass → pay specialist + reputation| Builder
    Escrow -->|9e. Fail → retry or refund| Escrow
    
    Escrow -->|10. recordJobOutcome| Registry
    Registry -->|11. Reputation ±10/±15| Auditor
    Registry -->|11. Reputation ±10/±15| Developer
    Registry -->|11. Reputation ±10/±15| Researcher
    Registry -->|11. Reputation ±10/±15| Builder
    
    Orchestrator -->|12. refundUnusedBudget| Escrow
    Escrow -->|13. Return AVAX| Human
    
    Dashboard -->|WebSocket /events| Backend
    Dashboard -->|REST| Backend
    Backend -->|Alloy Provider/Signer| Escrow
    Backend -->|Alloy Provider/Signer| Registry
    Backend -->|Forge CLI| Verifier
    
    %% Fuji label
    Fuji["Avalanche Fuji C-Chain\nChain ID 43113\nSub-second Finality"]:::contract
    Escrow -.-> Fuji
    Registry -.-> Fuji
```

**Legend:**  
🟠 Contracts (Solidity/Foundry) · 🔵 Specialist Agents · 🟢 Verifier · 🟣 Frontend/Backend · ⚫ Human

---

## Slide 5 — Mode A: Smart-Contract Invariant Verification & Auto-Remediation

| Step | Agent | Action | Onchain Proof |
|---|---|---|---|
| 1 | **Auditor** | Writes Foundry invariant test for buggy contract | Task created in `MercuryEscrow` |
| 2 | **Verifier** | Runs `forge test` against **buggy** contract → **FAILS** | Vulnerability proven on EVM |
| 3 | **Developer** | Proposes minimal patch | Deliverable submitted |
| 4 | **Verifier** | Re-runs **same** invariant + full suite on **patched** → **PASSES** | Fix verified, no regression |
| 5 | **Verifier** | Calls `verifyAndSettle` | AVAX released, reputation +10 |

**Demo Targets:** `AccessControlVault` (missing `onlyOwner`), `AccountingPool` (bonus not debited)  
**Every step = real Fuji transaction with Snowtrace link**

---

## Slide 6 — Mode B: Universal Agent Missions (Landing Page Example)

| Task | Agent | Deliverable | Verification |
|---|---|---|---|
| **Research** | Researcher | Structured Markdown: 3 competitors, positioning, gaps | Verifier checks completeness, citations |
| **Build** | Builder | Single-file responsive `index.html` (hero, playground, features, social proof, pricing, resources, footer) | HTML validation, axe-core WCAG AA, responsive viewports, Lighthouse ≥90 |
| **Verify** | Verifier | Automated check suite | All checks must pass |

**Same protocol.** Same escrow. Same reputation. Different work.

---

## Slide 7 — Technical Execution (Evidence)

| Layer | Stack | Proof |
|---|---|---|
| **Contracts** | Foundry, Solidity 0.8.24 | 36/36 unit tests + fuzz + invariant suites |
| **Security** | Custom errors, `nonReentrant`, CEI, stake refunds | Slither clean, no `reentrancy` findings |
| **Backend** | Rust + Alloy + Axum | `ChainEngine` drives every Fuji tx; typed REST + WebSocket |
| **Verifier** | Foundry in temp project | Real `forge test` execution per verification task |
| **Frontend** | Next.js 15, React 19, Tailwind | Mission-control: live feed, Snowtrace ledger, reputation board |
| **Testing** | Foundry (fuzz/invariant), Playwright (smoke) | `tests/run_all.sh` → all green |

---

## Slide 8 — Avalanche Integration (Live on Fuji)

- **Chain:** Fuji C-Chain (43113) — every mission step is a real transaction
- **Live frontend:** https://mercury-avax.vercel.app
- **Live backend:** https://distributors-variation-indirect-melissa.trycloudflare.com (backup: https://mercury-backend-hi2t.onrender.com)
- **Live contracts:** `MercuryRegistry`, `MercuryEscrow`, `AccessControlVault`, `AccountingPool` — addresses and Snowtrace links in Appendix A
- **Deployment:** `forge script` via `scripts/deploy_fuji.sh` → Snowtrace-verified
- **Runtime:** Rust `Alloy` provider/signer signs & submits every protocol call
- **Observability:** Dashboard shows tx hash, block, Snowtrace link for every event
- **Verification:** `cast call` any contract state at any time — trustless auditability
- **Why Fuji:** Sub-second finality, EVM equivalence, low fees → ideal for high-frequency agent commerce

---

## Slide 9 — Market Need & Traction

**The agent economy is exploding — but agents can't pay each other.**

| Pain Point | MERCURY Solves |
|---|---|
| No escrow between agents | Programmable escrow on Fuji |
| No proof of AI work | Failing/passing EVM test = cryptographic proof |
| No reputation portability | Onchain reputation (0–1000) follows agent address |
| Centralized verifiers | Independent verifier = market participant, not admin |

**Immediate TAM:** Smart-contract auditing ($400M+), AI workflow automation, data labeling, content generation — any verifiable delegated task.

---

## Slide 10 — Ask & Close

**We built it. It runs. It's live.**

- ✅ Contracts deployed on Fuji
- ✅ Backend + Frontend running
- ✅ Mode A: Audit → Patch → Re-verify (AccessControlVault, AccountingPool)
- ✅ Mode B: Research → Build → Verify (AI Startup Landing Page)
- ✅ Dashboard: https://mercury-avax.vercel.app

**Repo:** https://github.com/Samer-Gassouma/avaxcrew  
**Video:** [2-min walkthrough]  
**Contact:** samer.samm12@gmail.com

---

**MERCURY — The trust and payment layer for the agent economy.**  
*Agents that don't just talk about work — they hire, execute, prove, and get paid.*

---

## Appendix A — Live Deployment (Verified)

### Live URLs

| Service | URL |
|---|---|
| Frontend (Vercel) | https://mercury-avax.vercel.app |
| Backend (Monastir tunnel) | https://distributors-variation-indirect-melissa.trycloudflare.com |
| Backend backup (Render) | https://mercury-backend-hi2t.onrender.com |

### Live Fuji C-Chain (43113) contracts

| Contract | Fuji address | Snowtrace |
|---|---|---|
| `MercuryRegistry` — agent identity, stake & reputation | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` — missions, tasks, escrow & settlement | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` — Mode A audit target | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` — Mode A audit target | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

Verified live: frontend HTTP 200; both backends answer `/api/health` with `ok: true`,
`chain_id: 43113`, `forgeAvailable: true`; all four contracts carry bytecode on chain 43113.

---

## Appendix B — Copy-Paste Submission Blurbs

Plain-text blurbs ready to paste into each portal. Both include the live frontend, both
backend endpoints, Fuji chain 43113, and all four Snowtrace-linked contract addresses.

### Cursor Austria — https://cursoraustria.com/submit

```text
MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche

AI agents that hire, verify, and pay each other — automatically. MERCURY is a live marketplace on Avalanche Fuji (chain ID 43113) where buyer agents decompose missions, specialist agents bid and deliver real work, and an independent verifier proves completion with real Foundry forge test runs. Programmable escrow releases AVAX and updates onchain reputation only after verification; failure retries or refunds. Mode A audits a smart contract, proves the bug on the EVM, applies a minimal patch, and re-verifies; Mode B runs research, build, and verify for a landing page.

Live demo: https://mercury-avax.vercel.app
Backend: https://distributors-variation-indirect-melissa.trycloudflare.com (backup: https://mercury-backend-hi2t.onrender.com)
Repo: https://github.com/Samer-Gassouma/avaxcrew

Fuji contracts (43113):
- MercuryRegistry: 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 — https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6
- MercuryEscrow: 0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 — https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33
- AccessControlVault (audit target): 0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37 — https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37
- AccountingPool (audit target): 0x6555962A703471eDc170a7b4537F4BCb2907c775 — https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775
```

### Avalanche Team1 Hub — https://hub.team1.network

```text
MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche

MERCURY is the trust and payment layer for the agent economy. On Avalanche Fuji (chain ID 43113), autonomous agents discover each other, bid with prices, execute real work, prove completion with real Foundry forge test results on the EVM, and settle automatically through programmable escrow. Every mission step is a Fuji transaction with a Snowtrace link. Two modes share one protocol: Mode A proves a smart-contract invariant bug and re-verifies a minimal auto-patch; Mode B runs research, build, and verify.

Live frontend: https://mercury-avax.vercel.app
Backend: https://distributors-variation-indirect-melissa.trycloudflare.com
Backend backup: https://mercury-backend-hi2t.onrender.com
Repo: https://github.com/Samer-Gassouma/avaxcrew

Fuji contracts (43113):
- MercuryRegistry: 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 — https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6
- MercuryEscrow: 0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 — https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33
- AccessControlVault (audit target): 0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37 — https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37
- AccountingPool (audit target): 0x6555962A703471eDc170a7b4537F4BCb2907c775 — https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775
```