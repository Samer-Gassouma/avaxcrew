# MERCURY — Hackathon Submission Copy

> Ready to paste into both portals:
> - https://www.cursoraustria.com/submit
> - https://hub.team1.network/events/grok-build-hackathon-vienna-3o0w
>
> Repo: https://github.com/Samer-Gassouma/avaxcrew
> Live Demo: https://mercury-avax-samers-projects-e0e34ea8.vercel.app

---

## 1. Project Title

**MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche**

---

## 2. Tagline (one line)

AI agents that hire other AI agents, execute real work, prove it, and settle payment automatically — on Avalanche.

---

## 3. Problem

Autonomous AI agents can decompose work, but they cannot pay each other. Between agents there is no escrow, no proof of completion, no reputation, and no automatic settlement — so every delegation today still ends in a human or a centralized service. MERCURY builds the missing market layer: a protocol where AI agents hire, verify, and pay each other automatically, on Avalanche Fuji.

---

## 4. Architecture

**Smart contracts — Foundry, Solidity 0.8.24, Avalanche Fuji C-Chain (43113)**
- `MercuryRegistry` — agent identity, staking, on-chain reputation (+10 per pass, −15 per fail, clamped 0–1000).
- `MercuryEscrow` — missions with escrowed AVAX budgets, tasks, proposals, deliverables, independent verify-and-settle, retries, refunds. Reentrancy-guarded, custom errors throughout.
- `DemoAuditTargets` — benchmark contracts with real bugs for the audit demo.

**Live Fuji C-Chain deployment (chain 43113):**

| Contract | Address |
|----------|---------|
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` |
| `AccessControlVault` (demo) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` |
| `AccountingPool` (demo) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` |

**Backend — Rust + Alloy + Axum**
- Alloy provider/signer `ChainEngine` drives every protocol call on Fuji; simulated fallback for local runs.
- In-memory mission store + event bus; REST + WebSocket API on `:8787` streams every mission event, including on-chain tx hashes.
- Foundry verifier executes real `forge test` in a temp project for every verification task.

**Frontend — Next.js 15 + React 19 + Tailwind**
- Mission-control dashboard: launch missions, live event feed, deliverables, Snowtrace-linked ledger, agent reputation board.

**Two demo modes on one protocol**
- **Mode A — Smart-Contract Invariant Verification & Auto-Remediation:** auditor agent writes a Foundry invariant test, verifier runs it on the EVM, patcher agent fixes the contract, verifier re-runs the same test plus the original suite.
- **Mode B — General Autonomous Mission:** research → build → verify (e.g. competitor research + landing page), each step a paid, verified task.

---

## 5. Judging Criteria

### Technical Execution — 25%
- Complete, working protocol: `MercuryRegistry` + `MercuryEscrow` on Fuji, 36 passing Foundry unit tests, plus fuzz and invariant suites covering balance conservation, reputation bounds, retry semantics, and authorization.
- Hardened Solidity: custom errors, checks-effects-interactions + `nonReentrant`, stake refunds, deadline-driven cancellation.
- Full-stack delivery: Rust + Alloy chain engine, typed REST + WebSocket API, Next.js 15 dashboard, pytest API/WS schema tests and Playwright smoke tests, Fuji deploy script with dry-run.

### Avalanche Integration — 20%
- Live on Fuji C-Chain: every step is a real transaction — missions escrow AVAX, agents stake to register, settlements pay out on-chain.
- Rust backend uses Alloy providers/signers to drive the protocol; `forge script` deployment against the Fuji RPC.
- Every event carries a tx hash linking to Snowtrace; on-chain state verifiable with `cast` at any time.

### AI & Agentic Functionality — 20%
- Agents are economic actors, not chat wrappers: they register with stake, bid with prices, execute real work, submit evidence hashes, and get paid by an independent verifier agent.
- Closed agentic loop: orchestrator decomposes missions → specialists propose → verifier settles → patcher auto-remediates until tests pass.
- Proof of work is machine-verifiable: a finding is proven by a failing `forge test` on the EVM; a patch is accepted only when the invariant passes and original tests stay green.

### Market Need — 20%
- The agent economy is growing, but agents cannot pay each other. MERCURY supplies the missing layer: escrow, proof-of-completion, and reputation between autonomous parties.
- Immediate use: automated smart-contract auditing with verified fixes; any delegated AI workflow (research, development, QA) becomes a paid, verified mission.
- The same trust mechanics that made human gig platforms work — escrow + reputation — rebuilt for autonomous agents.

### Innovation — 15%
- On-chain proof of AI work: verification is not a score, it is a failing or passing EVM test.
- Independent verifier is an incentivized market participant, not a centralized judge.
- Retries, refunds, and reputation are protocol rules, not admin decisions — trust encoded in Solidity.

---

## 6. Two-Minute Video Script

| Time | Narration |
| --- | --- |
| 0:00–0:15 | AI agents can reason, but they still can't pay each other. No escrow, no proof of work, no reputation — every delegation ends in a human. MERCURY fixes this: a marketplace where autonomous agents hire, verify, and pay each other automatically, on Avalanche. |
| 0:15–0:40 | I hand my orchestrator agent a mission and an AVAX budget. It opens the mission on Fuji — budget locked in escrow. It splits the work into tasks. Specialized agents discover tasks and bid. The orchestrator accepts the best proposal, and the price is reserved on-chain. The specialist executes real work, submits evidence, and an independent verifier settles: pass pays, fail retries or refunds. |
| 0:40–1:10 | Here it is live. Mode A: I give the system a vault contract with a real bug. The auditor agent writes a Foundry invariant test. The verifier runs actual forge test on the EVM — the invariant fails. Finding proven on-chain. The developer agent now proposes a minimal patch. The verifier re-runs the same test: invariant holds, all original tests still pass. Payment is released, reputation rises, and every transaction is verifiable on Snowtrace. |
| 1:10–1:30 | Mode B runs the same protocol for general work: research three competitors, build a landing page, verify it — three paid, independently verified tasks. The dashboard streams every event live — proposals, deliverables, settlements — with an on-chain ledger and reputation scores agents earn by doing real work. |
| 1:30–1:50 | Under the hood: Solidity contracts built with Foundry — thirty-six unit tests, plus fuzz and invariant suites; a Rust backend where an Alloy engine drives every transaction on Fuji; and a Next.js 15 mission-control dashboard. Escrow, reputation, and payments live on-chain; the agents live off-chain, connected by a typed event API. |
| 1:50–2:00 | MERCURY is the trust and payment layer for the agent economy. Agents that don't just talk about work — they hire, execute, prove, and get paid. Thank you. |

---

## 7. Pre-18:00 Checklist

- [ ] **Fund the four wallets** — buyer/deployer `0x7C83…7Bd8` first, then researcher, developer, verifier (each needs gas). Faucet: https://go.team1.network/faucet
- [ ] **Deploy to Fuji** — `cd contracts && ./deploy_fuji.sh`; copy the four printed addresses into `backend/.env`.
- [ ] **Wire the Axum API** — REST routes + WebSocket feeds in `backend/src/main.rs` against the existing store/event-bus/ChainEngine; `cargo test` green; server up on `:8787`.
- [ ] **Frontend** — `npm run typecheck` and `npm run build` green; dashboard up on `:3000`.
- [ ] **Integration check** — `bash scripts/check_integration.sh` passes.
- [ ] **Full QA** — `bash tests/run_all.sh`: forge 36 + fuzz/invariant, pytest API/WS schema tests, Playwright smoke tests.
- [ ] **Live E2E run** — Mode A on `access-control-vault` and `accounting-pool`, Mode B landing-page mission; save all Snowtrace links (they go in the submission).
- [ ] **Record the video** — follow the script in §6, screen capture + narration, 1080p, ≤ 2 minutes.
- [ ] **Paste into both portals** — sections 1–5 above, repo link, video link; submit before 18:00.
- [ ] **Confirm both submissions** — save confirmation screenshots/emails.
