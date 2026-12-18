# ORCH_LOG — MERCURY cold-handoff

Last updated: 18 Dec 2026, ~16:45 (Europe/Rome).
Canonical spec: [`CONTEXT.md`](CONTEXT.md). Parallel prompts: [`TASKS.md`](TASKS.md) — note: its Track 1
prompt still prescribes Python/FastAPI; that was superseded by the merged Rust backend. CONTEXT.md wins.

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

**Merge status:** all six track branches (backend, frontend, qa, demo, rust-wire, infra) are merged into `main`
(0b84f56). Contracts, Rust backend core, Next.js dashboard, demo/QA suites and CI/CD are in place.

**Test milestones achieved:**
- **46 Foundry contract tests passing** (core protocol + fuzz/invariant suite)
- **80 Rust backend tests passing** (70 unit + 5 HTTP integration + 5 CLI/binary unit tests)

**Fuji contracts deployed and live** on chain id 43113 (see §5b). Deploy script dry-run successful (estimated ~7.2M gas), then broadcast.

Still open: the rest of the full backend REST/WS contract is not wired (see §7), the GHCR image build is red (backend Dockerfile bug, §10).

## 2. Repository layout

```
avaxcrew/
├── CONTEXT.md                     canonical context for all agents
├── ORCH_LOG.md                    this file
├── TASKS.md                       4 parallel agent prompts (Track 1 still says FastAPI — superseded)
├── README.md                      judge-ready readme (Track 4)
├── SPEC.md                        old AvaxCrew scaffold spec (superseded)
├── shared/
│   ├── types.ts                   MERCURY TS types shared by backend and frontend
│   └── api-schema.json            OpenAPI 3.1 REST/WS contract + ABI requirements
├── contracts/
│   ├── foundry.toml               solc 0.8.24, rpc alias `fuji`
│   ├── src/MercuryRegistry.sol
│   ├── src/MercuryEscrow.sol
│   ├── src/DemoAuditTargets.sol   AccessControlVault, AccountingPool
│   ├── test/MercuryProtocol.t.sol
│   ├── script/DeployMercury.s.sol
│   ├── deploy_fuji.sh
│   └── lib/forge-std/
├── backend/                       Rust crate `mercury` (axum + tokio + alloy)
│   ├── Cargo.toml / Cargo.lock
│   ├── Dockerfile                 rust build -> debian-slim + forge
│   ├── .env.example               STALE scaffold (rewrite pending, see §7)
│   └── src/                       api.rs chain.rs config.rs events.rs relayer.rs store.rs types.rs util.rs main.rs lib.rs
├── frontend/                      Next.js 15 dashboard (App Router, single page)
│   ├── app/                       page.tsx layout.tsx style.css
│   ├── Dockerfile                 node:22-alpine, standalone output
│   ├── .env.example               STALE scaffold (AgentEscrow-era vars)
│   └── package.json
├── demo/                          Track 4 presets, audit targets, sample deliverables
├── scripts/                       deploy_fuji.sh check_balances.sh start_all.sh run_e2e_demo.sh check_integration.sh
├── tests/                         QA suite: fuzz/invariant, pytest API/WS, Playwright, E2E checklist
├── docker-compose.yml             backend :8000 + frontend :3000
└── .github/workflows/ci.yml       forge + cargo + next build + GHCR images
```

The earlier `AgentEscrow` scaffold and an uncommitted intermediate arena draft were replaced by the MERCURY suite.
The Express/viem backend skeleton is gone: `backend/package.json`, `backend/src/index.ts` and
`backend/scripts/generate-wallets.ts` were removed by the Rust backend commits.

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

### Contract tests (Foundry)
```
cd contracts && ~/.foundry/bin/forge test -vv
Ran 2 test suites: 46 tests passed, 0 failed, 0 skipped (46 total tests)
```

- **Core protocol suite** (`MercuryProtocol.t.sol`): 36 tests — registration & discovery, owner registration on behalf, stake, update/deactivate, outcome access control, reputation floor, mission with budget, task creation, multi-agent proposals, unregistered/inactive bidders, price caps, acceptance and budget reservation, deliverables, pass -> payout + reputation up, fail -> retry -> pass, fail exhausting retries -> refund to budget + reputation down, zero retries, unauthorized callers, payout failure rollback, unused budget refund after settlement and after deadline, full research -> develop mission, benchmark contracts.
- **Fuzz + invariant suite** (`tests/contracts/MercuryFuzz.t.sol`): 10 tests — random budgets/prices/retries, escrow balance conservation, reputation 0..1000 clamp, only verifier settles, retry semantics, pause/withdraw invariants for patched vaults.

### Backend tests (Rust)
```
cd backend && cargo test
Ran 80 tests: 80 passed, 0 failed (70 unit + 5 HTTP integration + 5 CLI/binary unit tests)
```

- Unit tests: agents (auditor, patcher, developer, researcher, budget splitting, hash stability), orchestrator (ABI encoding, event serialization, deterministic mission flows, signer, simulated chain lifecycle), verifier (Forge JSON parsing, project provisioning, mode A/B validation), util (AVAX/Wei, keccak, simulated hashes), api (health, CORS, forced simulation), events (broadcast), config.
- HTTP integration tests: `/api/health` (deploy fields), `/api/agents` (list + reputation), `/api/missions` (settlement + ledger), deferred audit execution.
- CLI/binary unit tests: mission summary, status summary, truncate.

### QA suite (`tests/`)
Separate Foundry project with fuzz + invariant tests, pytest API-schema and WebSocket suites (`tests/backend`, target the full CONTEXT.md §5 contract), Playwright smoke suite (`tests/frontend`), `E2E_CHECKLIST.md` and a `QA_REPORT.md` template (not filled in yet). `tests/run_all.sh` runs everything. The pytest/Playwright suites are written against the full API contract on port 8787, so they cannot pass until the Rust backend implements it; the fuzz/invariant suite is backend-independent.

CI on main: Foundry tests (46), Backend tests (`cargo test` - 80), and Frontend build jobs are green; the GHCR images job is red — backend Dockerfile binary-name bug, see §10.

Deploy script dry run: `contracts/deploy_fuji.sh --simulate` completed successfully against the Fuji RPC (chain 43113, estimated ~7.2M gas). **Broadcast done — contracts are live (see §5b).**

## 5. Fuji wallets (public addresses only)

| Role | Address | Balance |
| --- | --- | --- |
| **Buyer / Orchestrator + deployer — fund this one first** | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` | ≈500 AVAX (funded) |
| Specialist 1: Auditor / Researcher | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` | 0 |
| Specialist 2: Developer / Patcher | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` | 0 |
| Independent Verifier | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` | 0 |

Private keys are only in gitignored `backend/.env` (`BUYER_PRIVATE_KEY`, `RESEARCHER_PRIVATE_KEY`,
`DEVELOPER_PRIVATE_KEY`, `VERIFIER_PRIVATE_KEY`). The same file keeps the older scaffold keys
(`DEPLOYER_*`, `REF_*`, `RED_AGENT_*`, `BLUE_AGENT_*`), which MERCURY does not use.

Faucet: https://go.team1.network/faucet (alternative: https://core.app/tools/testnet-faucet/).
The buyer pays deployment gas and every mission budget. The researcher, developer and verifier each send their own
transactions (proposals, deliverables, settlement), so they need a little Fuji AVAX for gas too.

## 5b. Live deployment (verified 18 Dec 2026)

All endpoints below were verified live on 18 Dec 2026. Both backend deployments answer
`GET /api/health` with `ok: true`, `chain_id: 43113` and `forgeAvailable: true`.

**Avalanche Fuji (chain id 43113) — live contracts** (verified via `eth_getCode` on the Fuji RPC):

| Contract | Address | Snowtrace |
| --- | --- | --- |
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` (demo) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` (demo) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

The backend at the Render URL reports the same registry/escrow addresses via `GET /api/status`.

**Deployed services:**

| Service | URL | Notes |
| --- | --- | --- |
| Frontend (Vercel) | https://mercury-avax-samers-projects-e0e34ea8.vercel.app | responds with HTTP 200 |
| Backend (Render) | https://mercury-backend-hi2t.onrender.com | `GET /api/health` -> `ok: true`, `chain_id: 43113`, `forgeAvailable: true` |
| Self-hosted `monastir-server` (Docker) behind a Cloudflare tunnel | https://distributors-variation-indirect-melissa.trycloudflare.com | same backend API; `/api/health` -> `ok: true`, `chain_id: 43113`, `forgeAvailable: true` |

**Live stack smoke:** `scripts/smoke_live_stack.sh` (defaults to the URLs above) -> 8/8 checks passed (frontend HTTP 200, `/health` ok=true with `forgeAvailable=true`, `/api/agents` roster, Mode A + Mode B missions created and settled, `/api/ledger`).

**Test status:** 46 Foundry contract tests green (46/46), 80 Rust backend tests green (80/80).

## 6. Deploy

```bash
cd contracts
./deploy_fuji.sh --simulate   # dry run (successful — ~7.2M gas)
./deploy_fuji.sh              # broadcast to Fuji (done — contracts are live, see §5b)
```

`deploy_fuji.sh` loads `../backend/.env` and runs `forge script script/DeployMercury.s.sol:DeployMercury --rpc-url https://api.avax-test.network/ext/bc/C/rpc --broadcast`.
It deploys `MercuryRegistry`, `MercuryEscrow`, `AccessControlVault`, `AccountingPool`, calls `setEscrow`, and registers
the four default agents (Mercury Orchestrator, Auditor / Researcher, Developer / Patcher, Independent Verifier).
Then copy the printed `MERCURY_REGISTRY_ADDRESS`, `MERCURY_ESCROW_ADDRESS`, `ACCESS_CONTROL_VAULT_ADDRESS`,
`ACCOUNTING_POOL_ADDRESS` into `backend/.env`. (`scripts/deploy_fuji.sh` is a thin wrapper around the contracts script.)

Deployed addresses (live on Fuji, chain id 43113; also recorded in `backend/.env` and §5b):
- `MercuryRegistry`: `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6`
- `MercuryEscrow`: `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33`
- `AccessControlVault`: `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37`
- `AccountingPool`: `0x6555962A703471eDc170a7b4537F4BCb2907c775`
Also view each on Snowtrace (links in README §"Contracts (Live on Avalanche Fuji, chain 43113)").

## 7. Backend — merged Rust core (was Track 1, issue #2)

Crate `mercury` v0.1.0 (Rust edition 2024), binary `mercury`. Stack: **axum 0.8 + tokio 1 (full) + alloy 1
(provider-http)**, dotenvy, chrono, serde, serde_json, sha3/hex, thiserror; dev-dep tower. This replaced the
original Python/FastAPI plan (TASKS.md Track 1 is out of date on that point).

- **Entrypoint** (`src/main.rs`): axum server bound to `127.0.0.1`, port from env `MERCURY_PORT` (default
  **8000**). Note: the backend `Dockerfile`/compose set `PORT=8000`, but config reads `MERCURY_PORT`, not `PORT`.
- **Config** (`src/config.rs`): loads `backend/.env` (searched as `.env`, `backend/.env`, `../.env`) + process env.
  Role wallets from `BUYER_/RESEARCHER_/DEVELOPER_/VERIFIER_` `_PRIVATE_KEY`/`_ADDRESS` (addresses default to the
  four public wallets in §5, so the marketplace works with no .env). `LLM_PROVIDER` = `auto` (prefers DeepSeek
  key, then OpenAI key, else deterministic `none`), `deepseek`, `openai` or `none`; `MERCURY_FORCE_SIMULATED`
  forces the simulated ledger; `FORGE_PATH`/`FORGE_STD_PATH` override Foundry detection; `MISSION_DEADLINE_MINUTES`
  (60) and `MERCURY_BID_DELAY_MS` (250) pace demos. Private keys are read only, never logged.
- **Wired so far:** `GET /api/status`, `GET /api/health` (also `/health`; deploy fields incl.
  `forgeAvailable`), `GET /api/agents`, `GET /api/missions`, `POST /api/missions`,
  `GET /api/missions/{id}`, `GET /api/ledger`, `POST /api/missions/{id}/run`, `GET /ws`
  (WebSocket upgrade). Domain layer is in place: `ChainEngine` trait with Live/Simulated
  modes (`chain.rs`, alloy block_number with chain-id check), structs mirroring registry/escrow state, `EventBus`
  (tokio broadcast, capacity 4096, Lagged -> re-read from store), in-memory `Store` (`m_01`-style mission ids,
  per-mission sequence-numbered event logs for replay), `types.rs` mirroring `shared/types.ts`, `util.rs`
  (AVAX<->wei, keccak256, Snowtrace URLs). `cargo test` green in CI.
- **Not fully wired:** the rest of the full REST/WS contract (CONTEXT.md §5): presets, mission events/deliverables
  subroutes, `POST /api/verify/forge`, `/ws/missions/{id}`, `/ws/events`. No LLM agent logic in the merged tree yet.
- **clap note:** the first backend commit (58f1426, "core CLI") carried clap 4 and ws/tracing deps, but the
  rust-wire merge (a9e75a9) slimmed the crate to the plain server binary — merged `main` has **no clap** and no
  subcommand CLI. Trees that still contain the clap `mercury` CLI are unmerged branches forked before rust-wire
  (`feat/live-demo`, `feat/submission`, `feat/fuji-tools`, `feat/backend-agents`). Treat the server binary as the
  backend entrypoint; reintroduce a clap CLI only if one of those branches lands.
- **Stale files in tree:** `backend/README.md` (Express/npm skeleton instructions) and `backend/.env.example`
  (AgentEscrow-era keys, `PORT=8787`) do not match the Rust code — rewrite before handing to another agent.

## 8. Frontend — merged dashboard (was Track 2, issue #3)

Next.js 15 (App Router) + React 19 + Tailwind CSS 4 + lucide-react, TypeScript. Single-page command dashboard
(`frontend/app/page.tsx`, `'use client'` SPA with tabs: mission launcher, marketplace/reputation, mission
timeline, verification terminal, escrow ledger) consuming `shared/types.ts`. API base from
`NEXT_PUBLIC_API_URL` (code fallback `http://localhost:8787`; docker-compose bakes `http://localhost:8000`);
Snowtrace links throughout. `npm run build` green in CI. No `package-lock.json` committed (CI/Dockerfile fall
back to `npm install`). `frontend/.env.example` is stale (AgentEscrow-era vars) — update alongside the backend.

## 9. Demo & scripts (was Track 4, issue #5)

- `demo/presets/`: `index.json` (aggregated for `GET /api/presets`) + mode-a audit presets (AccessControlVault,
  AccountingPool, custom) + mode-b landing-page mission.
- `demo/audit-targets/`: buggy / patched / invariant-test Solidity for both benchmark contracts.
- `demo/deliverables/`: sample audit findings, remediations, research report, landing page HTML, verification report.
- `scripts/`: `deploy_fuji.sh` (wraps the contracts deploy), `check_balances.sh` (cast balances of the four
  wallets), `run_e2e_demo.sh` (POSTs presets to the API), `start_all.sh` (starts backend + frontend),
  `check_integration.sh` (validates `shared/api-schema.json` against ABIs + API + frontend build; `--strict` gate).
- **Stale:** `start_all.sh` still expects `backend/package.json` + `npm run dev` on port 8787 (backend is now
  `cargo run` on 8000), and `run_e2e_demo.sh` targets `:8787` endpoints that are not implemented yet. Align both
  when the API lands. `README.md` is judge-ready but still says FastAPI/Python and port 8787 in a few spots.

## 10. Infra, CI/CD & GHCR (was feat/infra, merged)

- `docker-compose.yml`: backend on :8000 (env from `backend/.env`) + frontend on :3000
  (`NEXT_PUBLIC_API_URL=http://localhost:8000` baked at image build).
- `backend/Dockerfile`: rust:1-bookworm release build -> debian:bookworm-slim runtime + `forge` copied from
  ghcr.io/foundry-rs/foundry (so in-container EVM verification works). **BUG:** default
  `ARG BINARY_NAME=mercury-backend` does not match the crate binary `mercury`, so the runtime `COPY` fails.
  Fix: set `BINARY_NAME=mercury` (or add a `[[bin]] name = "mercury-backend"` to Cargo.toml).
- `frontend/Dockerfile`: node:22-alpine, Next.js standalone output, PORT 3000.
- `.github/workflows/ci.yml`: runs on push to `main` + PRs. Jobs: Foundry tests, Backend tests (`cargo test`),
  Frontend build (all green on the latest main run, 50295795921), then — on push to `main` only — an `images`
  job pushing `ghcr.io/samer-gassouma/avaxcrew-backend` and `ghcr.io/samer-gassouma/avaxcrew-frontend`
  (`:latest` + `:sha`, GHA cache). **The images job is red** on the latest main run: "Build and push backend
  image" fails with `/app/target/release/mercury-backend: not found` (the BINARY_NAME bug above); the frontend
  image step never ran, so the GHCR repos are empty until this is fixed.

## 11. GitHub issues

| # | Title | URL |
| --- | --- | --- |
| 1 | [Contracts] MERCURY Protocol (MercuryRegistry + MercuryEscrow + Fuji Deploy) | https://github.com/Samer-Gassouma/avaxcrew/issues/1 |
| 2 | [Backend] Multi-Agent Orchestrator, Foundry Verifier & Fuji Web3 Engine | https://github.com/Samer-Gassouma/avaxcrew/issues/2 |
| 3 | [Frontend] MERCURY Command Dashboard & Live Snowtrace Ledger | https://github.com/Samer-Gassouma/avaxcrew/issues/3 |
| 4 | [QA & Testing] Contract Fuzzing, Backend API/WS Tests & E2E Flow Verification | https://github.com/Samer-Gassouma/avaxcrew/issues/4 |
| 5 | [Demo & Docs] Preset Missions, Architecture README & 2-Min Judge Demo | https://github.com/Samer-Gassouma/avaxcrew/issues/5 |

## 12. Next milestones

1. **Fund buyer wallet** `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` from the faucet (https://go.team1.network/faucet), then researcher, developer, verifier. ✅ Done — buyer wallet funded (≈500 AVAX).
2. **Deploy to Fuji**: `cd contracts && ./deploy_fuji.sh`, record addresses in `backend/.env` and here, optionally verify on Snowtrace. ✅ Done — contracts live on Fuji (chain id 43113), addresses in §5b.
3. **Fix `backend/Dockerfile` `BINARY_NAME`** (mercury-backend -> mercury) so the GHCR images job goes green and the two container images get published.
4. **Wire the full REST/WS contract** (CONTEXT.md §5) into the Rust backend: `/api/health`, agents, presets, missions CRUD + events/ledger/deliverables, `POST /api/verify/forge`, `/ws/missions/{id}`, `/ws/events`, Live/Simulated mission engine, LLM orchestrator, Foundry verifier.
5. **Align everything to Rust backend on :8000**: rewrite `backend/README.md` + `backend/.env.example`, update `scripts/start_all.sh` and `scripts/run_e2e_demo.sh`, `shared/api-schema.json` servers block, README port references, `TASKS.md` Track 1 prompt, and the pytest/Playwright suites in `tests/`.
6. **Rebase/merge remaining feature branches** onto `main`: `feat/live-demo` (seed script + judge demo guide), `feat/submission` (hackathon submission copy), `feat/fuji-tools` (funding check, Snowtrace verification, deployment docs); also review `feat/ci-fix`, `feat/frontend-polish`, `feat/integration`, `feat/backend-agents`, `feat/backend-orchestrator`, `feat/backend-relayer`, `feat/rust-server`.
7. **Full Fuji run** of Mode A and Mode B with Snowtrace links, fill in `tests/QA_REPORT.md`, submission.
8. **Documentation**: `docs/ARCHITECTURE.md` created — unified architecture reference for the Rust backend + Next.js Vercel frontend + Render backend deployment.

## 13. Rules

- Commits authored and committed as `Samer Gassouma <samer.samm12@gmail.com>`, no co-author trailers, no tool mentions.
- Never commit `.env`, `backend/.env`, `frontend/.env.local`, keys, `broadcast/`, `cache/`, `out/`.
