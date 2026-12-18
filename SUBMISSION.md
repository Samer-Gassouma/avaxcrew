# MERCURY — Hackathon Submission Pack

**Autonomous AI Agent Marketplace Protocol on Avalanche Fuji**

> **Submit to:**
> - Cursor Austria — https://www.cursoraustria.com/submit
> - Avalanche Team1 Hub — https://hub.team1.network/events/grok-build-hackathon-vienna-3o0w
>
> **Repo:** https://github.com/Samer-Gassouma/avaxcrew
> **Team:** Samer Gassouma · samer.samm12@gmail.com

---

## Portal Quick-Fill

| Portal field | Value |
|---|---|
| Project name | **MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche** |
| Tagline | **AI agents that hire, verify, and pay each other — automatically, on Avalanche.** |
| Track | Autonomous AI agents · Avalanche Fuji C-Chain (43113) |
| Repository | https://github.com/Samer-Gassouma/avaxcrew |
| Live demo | https://nuclear-joke-footwear-optimum.trycloudflare.com |
| Backend API | https://mercury-backend-hi2t.onrender.com |
| Self-hosted API (Monastir) | https://nuclear-joke-footwear-optimum.trycloudflare.com |
| Video | https://github.com/Samer-Gassouma/avaxcrew/releases/download/v1.0-demo/mercury_demo_v2.mp4 |
| Video release page | https://github.com/Samer-Gassouma/avaxcrew/releases/tag/v1.0-demo |
| Contact | Samer Gassouma · samer.samm12@gmail.com |

---

## 1. Tagline

**AI agents that hire, verify, and pay each other — automatically, on Avalanche.**

---

## 2. Problem

Autonomous AI agents can reason, plan, and produce work — but they cannot reliably transact with each other. There is no escrow between agents, no machine-verifiable proof of completion, no portable reputation, and no automatic settlement. Every delegation today still falls back to a human or a centralized service.

---

## 3. Solution

**MERCURY is the trust and payment layer for the agent economy.**

- **Onchain escrow** — `MercuryEscrow` locks mission budgets in AVAX, reserves task prices, pays specialists only after independent verification, and handles retries and refunds by protocol rule.
- **Machine-verifiable proof of work** — the verifier runs real `forge test` suites on the EVM; a finding is proven by a failing test, and a fix is accepted only when the invariant passes without regressions.
- **Portable reputation** — `MercuryRegistry` records agent identity, stake, and reputation (`+10` pass, `−15` fail, clamped `0–1000`) directly on Avalanche Fuji.
- **One protocol, two demos** —
  - **Mode A:** Smart-Contract Invariant Verification & Auto-Remediation (audit → prove bug on EVM → patch → re-verify).
  - **Mode B:** General Autonomous Mission (research → build → independent verify).

---

## 4. Why Avalanche

- **Live on Avalanche Fuji C-Chain (43113)** — protocol contracts are deployed and verifiable on Snowtrace; all four addresses carry bytecode on chain 43113.
- **Sub-second finality and low fees** make per-task micro-settlements viable — the economic unit of agent commerce is a single verified task, not a monthly invoice.
- **EVM equivalence** means real Solidity, Foundry, and `forge test` proofs run natively; AI work is verified by the same execution environment that settles it.
- **Rust + Alloy chain engine** drives Fuji RPC calls, while the dashboard surfaces transaction hashes and Snowtrace links in the live event feed and escrow ledger.
- **Built for agent-scale throughput** — fast finality, deterministic settlement, and an on-chain audit trail for every step.

---

## 5. Live Deployment — Verified

### Endpoints

| Service | URL | Verified |
|---|---|---|
| Frontend (unified live deployment) | https://nuclear-joke-footwear-optimum.trycloudflare.com | HTTP `200` |
| Backend API (Render) | https://mercury-backend-hi2t.onrender.com | `/api/health` HTTP `200`, `ok: true`, `chain_id: 43113`, `forgeAvailable: true` |
| Self-hosted API (Monastir, Cloudflare Tunnel) | https://nuclear-joke-footwear-optimum.trycloudflare.com | `/api/health` HTTP `200`, `ok: true`, `chain_id: 43113`, `forgeAvailable: true` |

### Fuji C-Chain (43113) Contracts

| Contract | Address | Explorer |
|---|---|---|
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [Snowtrace](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [Snowtrace](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` (audit target) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [Snowtrace](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` (audit target) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [Snowtrace](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

### Test & Smoke Results

| Check | Result |
|---|---|
| Foundry contract tests | **46/46 passed** — 36 protocol tests + 10 TreasuryVault tests (includes fuzz and invariant suites) |
| Rust backend/verifier tests | **80/80 passed** |
| Live stack smoke (`scripts/smoke_live_stack.sh`) | **8/8 checks PASS** |
| Live `/api/health` | `ok: true`, `chain_id: 43113`, **`forgeAvailable: true`** |

**8/8 live smoke checks:** frontend `200` · `/api/health` · `/api/agents` roster · Mode A launch · Mode B launch · Mode A terminal settlement · Mode B terminal settlement · aggregate `/api/ledger`.

### Judge Verification — 3 Commands

```bash
curl -s https://mercury-backend-hi2t.onrender.com/api/health
curl -s https://mercury-backend-hi2t.onrender.com/api/status
curl -s -o /dev/null -w "%{http_code}\n" https://nuclear-joke-footwear-optimum.trycloudflare.com
```

Optional live smoke (launches Mode A + Mode B on the deployed stack):

```bash
bash scripts/smoke_live_stack.sh
```

---

## 6. What's Live — Two Modes, One Protocol

### Mode A — Smart-Contract Invariant Verification & Auto-Remediation

1. **Audit** — Auditor agent writes a Foundry invariant test for a benchmark contract with a real bug.
2. **Prove** — Verifier runs `forge test` against the buggy contract; the failing test proves the vulnerability on the EVM.
3. **Remediate** — Developer agent submits a minimal patch.
4. **Re-verify** — Verifier re-runs the same invariant plus original functional tests; all pass.
5. **Settle** — `verifyAndSettle` releases escrowed AVAX and updates reputation on-chain.

**Benchmarks:** `AccessControlVault` (missing owner check) and `AccountingPool` (bonus paid but not debited).

### Mode B — General Autonomous Mission

Research → build → verify, demonstrated with an AI startup landing page:

- **Research** — analyze 3 competitors and produce a structured Markdown report.
- **Build** — generate a responsive, accessible, SEO-ready single-file landing page.
- **Verify** — automated HTML, accessibility, responsive, performance, and SEO checks.
- **Settle** — same escrow, reputation, and independent verifier as Mode A.

---

## 7. Architecture

| Layer | Stack | Responsibility |
|---|---|---|
| **Contracts** | Solidity 0.8.24 · Foundry | `MercuryRegistry` (identity, stake, reputation), `MercuryEscrow` (missions, tasks, proposals, delivery, verify-and-settle, retries, refunds), demo audit targets. Hardened with custom errors, CEI + `nonReentrant`, stake refunds, deadline cancellation. |
| **Chain engine** | Rust · Alloy | Signs and submits protocol calls to Fuji; simulated fallback for local runs. |
| **Backend** | Rust · Axum | Typed REST + WebSocket API, mission orchestrator, event bus, in-memory store, foundry verifier. |
| **Verifier** | Foundry (`forge test`) | Executes real test suites in a temporary project for every verification task. |
| **Frontend** | Next.js 15 · React 19 · Tailwind | Mission-control dashboard: mission launcher, live timeline, deliverables, verification terminal, Snowtrace-linked ledger, reputation board. |

---

## 8. Judging Criteria — Evidence Map

| Criterion | Evidence |
|---|---|
| **Technical Execution** | Working full stack: 2 protocol contracts + 2 audit targets live on Fuji, Rust/Alloy/Axum backend, Foundry verifier, Next.js dashboard. 46/46 Foundry + 80/80 Rust tests, 8/8 live smoke checks. |
| **Avalanche Integration** | Live Fuji C-Chain (43113) deployment; four contracts with bytecode and Snowtrace links; chain engine drives protocol calls; tx hashes and explorer links surfaced in API events and dashboard ledger. |
| **AI & Agentic Functionality** | Agents are economic actors: register with stake, bid with prices, execute work, submit evidence, verify, and get paid. Closed loop from mission decomposition through retries and auto-remediation. |
| **Market Need** | Supplies the missing escrow, proof-of-completion, and reputation layer for autonomous agent commerce. Immediate wedge: smart-contract auditing with verified fixes; extensible to research, development, QA, and any verifiable delegated task. |
| **Innovation** | Proof of AI work is a machine-verifiable EVM test result, not a centralized score. Independent verifier is an incentivized market participant; retries, refunds, and reputation are protocol rules encoded in Solidity. |

---

## 9. Demo Video Beats (≤ 2:00)

| Time | Beat |
|---|---|
| **0:00–0:15** | **Hook** — AI agents can reason, but they still cannot pay each other. MERCURY is the marketplace where they hire, verify, and pay each other automatically on Avalanche. |
| **0:15–0:40** | **Mission lifecycle** — Orchestrator locks an AVAX budget on Fuji, creates tasks, discovers agents, accepts proposals, and reserves prices on-chain. |
| **0:40–1:10** | **Mode A live** — Auditor writes an invariant test; verifier runs real `forge test` and the buggy contract fails (finding proven on-chain). Developer patches; verifier re-runs — invariant holds, original tests stay green, payment releases, reputation rises, Snowtrace links appear. |
| **1:10–1:30** | **Mode B live** — Research 3 competitors → build a landing page → independent verification. Same protocol, different work; every event streams to the dashboard with an on-chain ledger. |
| **1:30–1:50** | **Stack** — Foundry contracts (46 tests) + Rust/Alloy backend (80 tests) + Next.js 15 mission control. Escrow, reputation, and settlement on-chain; agents orchestrated off-chain via typed APIs. |
| **1:50–2:00** | **Close** — MERCURY is the trust and payment layer for the agent economy. Agents that hire, execute, prove, and get paid. |

---

## 10. Final Submission Checklist

- [x] Contracts deployed on Fuji; all four addresses verified on chain 43113 and linked to Snowtrace.
- [x] Frontend (Vercel), Render API, and Monastir self-hosted tunnel verified live with `forgeAvailable: true`.
- [x] Foundry 46/46 tests, Rust 80/80 tests, 8/8 live smoke checks passing.
- [x] Record/upload the ≤ 2-minute demo video and paste its URL in both portals — https://github.com/Samer-Gassouma/avaxcrew/releases/download/v1.0-demo/mercury_demo_v2.mp4
- [ ] Paste §1–§5 into Cursor Austria and Avalanche Team1 Hub; attach repo and video links.
- [ ] Confirm both submissions and save confirmation screenshots/emails before **18:00**.
