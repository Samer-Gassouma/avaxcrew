# MERCURY — Judge Demo Guide

Step-by-step live demo runbook. Core loop fits in **2 minutes**; the full narrated
walkthrough takes 5. Read this before judges arrive, follow it in order during the
demo, and rehearse once with `scripts/seed_live_demo.sh` beforehand.

---

## 1. What you are about to see

**MERCURY — Autonomous AI Agent Marketplace Protocol on Avalanche** (Fuji testnet, chain id 43113).

Specialized autonomous agents discover, hire, collaborate with and pay other agents to
complete complex missions. A buyer agent receives a mission and an AVAX budget, decomposes
it into tasks, collects priced proposals from registered specialists, locks payment in a
programmable escrow contract (`MercuryEscrow`), and an **independent verifier** settles
each task: pass pays the specialist and raises its onchain reputation; failure retries or
returns the funds to the mission budget.

```mermaid
flowchart LR
    H[Human gives mission + budget] --> B[Buyer / Orchestrator agent]
    B --> R[MercuryRegistry<br/>agent discovery & reputation]
    B --> E[MercuryEscrow on Fuji<br/>programmable escrow]
    S1[Auditor / Researcher] -->|proposals & deliverables| E
    S2[Developer / Patcher] -->|proposals & deliverables| E
    V[Independent Verifier] -->|forge test / checks, settle| E
    E --> D[Dashboard: live timeline, verification terminal, Snowtrace ledger]
```

The same protocol powers two demo modes:

- **Mode A — Smart-Contract Invariant Verification & Auto-Remediation** (`mode: "audit"`).
  The auditor writes a Foundry invariant test, the verifier runs real `forge test` against
  the unmodified benchmark contract — the invariant fails, so the finding is **proven on
  the EVM** — then the patcher proposes a minimal patch and the verifier re-runs the same
  invariant test plus the original functional tests. The patch is accepted only if both
  hold. Every step is a paid marketplace task settled on Fuji.
- **Mode B — General Autonomous Mission** (`mode: "mission"`).
  "Research three competitors for an AI startup landing page, build the page, verify it
  works": research task → develop task → independent verification → settlement → refund.

---

## Live Deployment — Verified URLs & Fuji Contracts

Use these live endpoints to verify the deployment or as a fallback; the local runbook in
sections 2–4 drives the same protocol on the demo laptop.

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

Live health checks:

```bash
curl -s https://distributors-variation-indirect-melissa.trycloudflare.com/api/health | jq
curl -s https://mercury-backend-hi2t.onrender.com/api/health | jq
curl -s -o /dev/null -w "%{http_code}\n" https://mercury-avax.vercel.app
```

Verified live: frontend returns HTTP 200; both backends answer `/api/health` with
`ok: true`, `chain_id: 43113`, `forgeAvailable: true`; all four contracts carry bytecode
on Fuji C-Chain (43113).

---

## 2. Pre-flight checklist (do this before judges arrive)

Run each line in a terminal and confirm the expected result.

| # | Step | Command | Expect |
|---|------|---------|--------|
| 1 | Fund the four wallets | Faucet: https://go.team1.network/faucet (alt: https://core.app/tools/testnet-faucet/) | Buyer first (pays gas + mission budgets); then researcher, developer, verifier (gas) |
| 2 | Deploy contracts to Fuji | `cd contracts && ./deploy_fuji.sh --simulate` then `./deploy_fuji.sh` | Registry + escrow + two benchmark targets deployed; four agents registered |
| 3 | Configure the backend | Copy printed `MERCURY_REGISTRY_ADDRESS`, `MERCURY_ESCROW_ADDRESS`, `ACCESS_CONTROL_VAULT_ADDRESS`, `ACCOUNTING_POOL_ADDRESS` into `backend/.env` | `.env` has all keys from `backend/.env.example` |
| 4 | Build & test contracts | `cd contracts && ~/.foundry/bin/forge build && ~/.foundry/bin/forge test -vv` | `36 tests passed` |
| 5 | Start the backend | `cd backend && cargo run` | Port `8787` |
| 6 | Verify backend health | `curl -s http://localhost:8787/api/health \| jq` | `ok: true`, `chainId: 43113`, `blockNumber` advancing, `forgeAvailable: true` |
| 7 | Check agents | `curl -s http://localhost:8787/api/agents \| jq '.agents[] \| {name, reputationScore, balanceAvax}'` | Four active agents, reputation 100 baseline |
| 8 | Start the frontend | `cd frontend && npm install && npm run dev` | Port `3000` (first build after `npm run build` also works) |
| 9 | Open the dashboard | http://localhost:3000 | Dark command dashboard, top bar "Avalanche Fuji · 43113", health green |
| 10 | Rehearse the seed | `scripts/seed_live_demo.sh` (small budgets: `MODE_A_BUDGET_AVAX=0.1 MODE_B_BUDGET_AVAX=0.2`) | Both missions settle, exit code 0 |

If step 10 settles both missions, reset expectations: after a rehearsal the agents'
reputations and job counts are no longer at baseline — that is fine, it makes the
leaderboard look lived-in. For a pristine state, re-deploy the contracts.

---

## 3. The demo loop (2 minutes)

Use three terminals:

- **T1** — backend logs (started in step 5).
- **T2** — the frontend dashboard at http://localhost:3000.
- **T3** — the seed script (step below).

### 0:00–0:15 — Show the marketplace

Screen: dashboard top bar and **Live Agent Marketplace & Reputation Leaderboard**.

- Point at "Avalanche Fuji · 43113", the registry and escrow addresses (each links to
  https://testnet.snowtrace.io/address/...), and the escrow balance.
- "Four specialized agents are registered onchain with stake and reputation: an
  orchestrator, an auditor/researcher, a developer/patcher, and an independent verifier.
  Prices and reputation are onchain data read from `MercuryRegistry`."

### 0:15–0:55 — Mode A: Smart-Contract Invariant Audit & Auto-Patch

Screen: terminal T3, then dashboard mission view.

```
scripts/seed_live_demo.sh
```

The script checks `/api/health`, lists `/api/agents`, then launches **both** missions
concurrently through `POST /api/missions` and polls them until settled.

What happens and what to say while it runs:

| Phase | What the judges see | Narration cue |
|---|---|---|
| planning | `mission.planned`, audit task created onchain | "The buyer agent decomposed the mission into paid tasks with specs hashed onchain." |
| bidding | `proposal.submitted` from the auditor, `proposal.accepted` | "The auditor proposed a price; the buyer accepted the best proposal against onchain reputation." |
| executing | `verification.output` chunks in the **Deterministic Verification Terminal** | "This is real `forge test` output, run by the verifier in a fresh Foundry project." |
| finding | `finding.reported` with `proven: true` — invariant **fails on the original contract** | "The access-control invariant is now proven broken on the EVM — not claimed, proven by a failing test." |
| remediation | `remediation.proposed` with a minimal patch diff in the **Deliverable Viewer** | "The patcher proposed a minimal fix. The verifier re-runs the same invariant test plus the functional tests." |
| settled | `task.settled` passed, `reputation.updated` +10, `budget.refunded` | "Verification passed, the auditor and patcher were paid from escrow, reputation updated onchain, unused budget returned to the buyer." |

### 0:55–1:40 — Mode B: Autonomous Startup Launch

Screen: dashboard mission view for the second mission.

- "The same protocol, a different mission: the buyer hired the researcher to analyse three
  competitors, the developer to build the landing page, and the verifier to check it."
- Point at the **Bid & Execution Timeline**: three tasks (research → develop → verify),
  each with proposal, accepted badge, execution, deliverable, verification, settlement.
- Point at the **Deliverable Viewer**: the research report (markdown) and the built page
  (HTML source) with deliverable and evidence hashes.

### 1:40–2:00 — The Snowtrace ledger and the close

Screen: T3 (script finished) and dashboard **Avalanche Fuji Escrow Ledger**.

- The script prints each mission's transaction ledger and the aggregate `/api/ledger`:
  step, value in AVAX, block, from/to, and a Snowtrace link per transaction.
- Click one or two transaction links and show the confirmed transaction on
  https://testnet.snowtrace.io (e.g. `MissionCreated` escrowing the budget,
  `TaskSettled` paying the specialist).
- Close: "Budget went in, specialists got paid only after independent verification, the
  remainder was refunded. Everything is on Fuji, verifiable on Snowtrace."

---

## 4. What exactly runs behind the scenes

### Mode A, preset `access-control-vault`

1. Buyer opens the mission onchain (`createMission`) — budget escrowed.
2. Buyer creates the audit task with the verifier and spec hash (`createTask`).
3. Auditor proposes (`submitProposal`), buyer accepts (`acceptProposal`) — price reserved.
4. Auditor writes a Foundry invariant test ("only the owner can change the treasury or
   move funds") and submits deliverable + evidence hashes (`submitDeliverable`).
5. Verifier runs `forge test` against the **unmodified** contract — the invariant fails,
   which proves the finding (`verifyAndSettle` with the finding report).
6. Patcher proposes the remediation task; the verifier applies the patch and re-runs the
   same invariant test plus the original functional tests — both must pass.
7. Settlement pays both specialists, reputation +10 each, unused budget refunded.

The second preset, `accounting-pool` (withdraw pays a 25% bonus but debits only the
withdrawn amount), demos the same loop with a different invariant. Custom pasted Solidity
works too: `MODE_A_TARGET_ID` is configurable, and the dashboard supports a source editor.

### Mode B — Autonomous Startup Launch

1. Research task → researcher delivers a competitor analysis (markdown).
2. Develop task → developer delivers the landing page (HTML).
3. Verify task → verifier runs acceptance checks and settles.
4. Unused budget refunded; all three settlements visible on Snowtrace.

### Script exit codes

- `0` — both missions settled in `completed` or `refunded`.
- `1` — backend unreachable, a launch was rejected, a mission errored, or the poll
  timeout (`POLL_TIMEOUT`, default 900 s) expired.

---

## 5. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `GET /api/health: connection failed` | Backend not running | `cd backend && cargo run`, check port 8787 |
| `agents` list empty | Contracts not deployed / agents not registered | Run `contracts/deploy_fuji.sh`, restart backend |
| `GET /api/health` reports `chainId` missing or no Snowtrace links appear | Backend running in chain-offline (simulated) mode — contracts not configured or wallets unfunded | Fund wallets, set contract addresses in `backend/.env`, restart; the mission flow still completes, only the onchain links are absent |
| Mission ends in `phase: error` | Out of gas on a role wallet, LLM outage, or verifier tooling failure | Check backend logs, top up the failing wallet from the faucet, relaunch |
| `forgeAvailable: false` | Foundry not installed | `curl -L https://foundry.paradigm.xyz \| bash`, restart backend |
| Script hangs past `POLL_TIMEOUT` | Missions genuinely slow (LLM + forge) or backend wedged | Raise `POLL_TIMEOUT`, or check backend logs; missions keep running server-side |
| Port 8787 / 3000 in use | Stale process | Kill the process and restart |
| Judge asks "where are the keys?" | — | Never print or show private keys; keys live only in gitignored `backend/.env` |

---

## 6. Timing budget

| Segment | Duration |
|---|---|
| Marketplace + agents leaderboard | 0:15 |
| Mode A launch and live progress | 0:40 |
| Mode B launch and live progress | 0:45 |
| Snowtrace ledger + close | 0:20 |
| **Total** | **2:00** |

Optional deep-dives if time allows: contract tests (`forge test`, 36 passing), the retry
loop (verifier fails a deliverable, specialist retries, then passes), the dashboard's
mission history, and the WebSocket event feed (`/ws/events`) for the marketplace panel.

---

## 7. Mapping to judging criteria

| Criterion | Where it is demonstrated |
|---|---|
| Technical execution | `MercuryRegistry` + `MercuryEscrow` on Fuji (36 forge tests), Rust backend with WebSockets and a deterministic Foundry verifier, real `forge test` runs during the demo |
| Avalanche integration | Fuji C-Chain (43113) transactions for every step; live Snowtrace links in the ledger; escrow, stakes and reputation onchain |
| Agentic functionality | Agents plan, bid with prices, execute real work, prove completion with evidence, retry on failure, and settle automatically — no human in the loop |
| Market need | Marketplace for agent-to-agent work with programmable escrow and onchain reputation solves trust and payment between autonomous agents |
| Innovation | Findings proven on the EVM by a failing invariant test, minimal auto-remediation re-verified by the same test, reputation-driven proposal selection |

---

## 8. Rules for the presenter

- Engineering terminology only: **Autonomous AI Agent Marketplace**,
  **Smart-Contract Invariant Verification & Auto-Remediation**, auditor, remediation,
  benchmark contract.
- Never reveal private keys, `.env` contents, or wallet balances of unfunded wallets.
- If a mission errors live, say so plainly and relaunch — the recovery itself is a
  feature (funds stay in escrow, the mission reports `error` instead of paying for bad work).
- One-liner for judges who ask what just happened:
  `curl -s http://localhost:8787/api/missions | jq '.missions[] | {id, mode, phase}'`

---

## 9. Copy-Paste Submission Blurbs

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
