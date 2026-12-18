# MERCURY — Parallel build tasks

Read `CONTEXT.md` first. It is the canonical source of truth (contracts, API/WS schema, Fuji config, rules).

Ownership (no overlap):

| Track | Agent | Owns | GitHub issue |
| --- | --- | --- | --- |
| 1 | DeepSeek | `backend/` | #2 |
| 2 | Codex | `frontend/` | #3 |
| 3 | QA & Testing | `tests/` (and test files it adds under `backend/tests/`, `frontend/tests/`) | #4 |
| 4 | OpenCode | `demo/`, `scripts/`, `README.md` | #5 |

Nobody except the contracts owner edits `contracts/`, `CONTEXT.md` or `shared/types.ts`.
Commit as `Samer Gassouma <samer.samm12@gmail.com>`, never commit `.env` or keys, `git pull --rebase` before push.

Clone:

```bash
git clone https://github.com/Samer-Gassouma/avaxcrew.git && cd avaxcrew
```

---

## Track 1 — DeepSeek — `backend/` (Issue #2)

```
You own backend/ in this repo. Read CONTEXT.md and shared/types.ts first. Edit only backend/. Do not edit contracts/, frontend/, demo/, scripts/, tests/, README.md, CONTEXT.md or shared/types.ts. If the API contract must change, write the proposal in backend/README.md and keep the CONTEXT.md schema working.

Build the MERCURY backend: Rust + Axum + WebSockets + alloy + Foundry CLI, Avalanche Fuji (chain id 43113, RPC https://api.avax-test.network/ext/bc/C/rpc). Port 8000.

1. Chain engine (alloy):
   - Load backend/.env (FUJI_RPC_URL, BUYER_PRIVATE_KEY, RESEARCHER_PRIVATE_KEY, DEVELOPER_PRIVATE_KEY, VERIFIER_PRIVATE_KEY, MERCURY_REGISTRY_ADDRESS, MERCURY_ESCROW_ADDRESS). Never log private keys.
   - Load ABIs from contracts/out/MercuryRegistry.sol/MercuryRegistry.json and contracts/out/MercuryEscrow.sol/MercuryEscrow.json (run `~/.foundry/bin/forge build` in contracts/), copy them to backend/abi/.
   - One account per role: buyer (orchestrator, pays mission budget), researcher, developer, verifier. Each signs its own transactions (proposals, deliverables, settlement).
   - Wrap every contract call: createMission, createTask, submitProposal, acceptProposal, submitDeliverable, verifyAndSettle, refundUnusedBudget, getAllAgents, getMission, getTask, getTaskProposals. Wait for receipts, decode events, return tx hash + https://testnet.snowtrace.io/tx/<hash>.
   - Hashes are keccak256 of UTF-8 content.
   - If contracts are not deployed yet (addresses empty), run in a clearly flagged "chain offline" mode that still executes agents and verification, so the UI can be developed.

2. Deterministic Foundry verifier (backend/verifier/):
   - Create a temp Foundry project per run (copy contracts/lib/forge-std or set libs), write the target source to src/Target.sol and the invariant test to test/Invariant.t.sol, run `forge test -vv --json` (forge at ~/.foundry/bin/forge), capture exit code, stdout/stderr, per-test pass/fail.
   - Mode A flow: run the invariant test on the original contract (failure = finding proven), apply the patcher's patched source, re-run the same invariant test plus a functional test; the patch passes only if both succeed.
   - Enforce timeouts, no network access needed, clean temp dirs.
   - Expose POST /api/verify/forge.

3. Multi-agent orchestrator (backend/agents/):
   - LLM via DeepSeek (DEEPSEEK_API_KEY, OpenAI-compatible endpoint) or OpenAI (OPENAI_API_KEY); deterministic fallback templates when no key is set, so the demo never dies.
   - Buyer/Orchestrator: plans the mission, splits budget, creates mission + tasks onchain, collects proposals, picks the best (price vs onchain reputation), accepts.
   - Auditor/Researcher: Mode A writes the invariant analysis + Foundry test; Mode B produces a structured research report.
   - Developer/Patcher: Mode A produces a minimal patched contract; Mode B produces the build artifact (e.g. landing page HTML).
   - Independent Verifier: runs the deterministic checks, decides passed/failed, calls verifyAndSettle with keccak256 of the report.
   - Handle retries: on failure the specialist gets the verifier notes and resubmits while retries remain.
   - Mode A (audit): target preset (access-control-vault, accounting-pool) or custom source -> audit task -> remediation task -> final report with findings.
   - Mode B (mission): Research -> Build -> Verify.
   - Finish with refundUnusedBudget from the buyer.

4. API exactly as CONTEXT.md section 5: GET /api/health, /api/status, /api/agents, /api/presets, /api/missions, /api/missions/{id}, /api/missions/{id}/events, /api/missions/{id}/deliverables, /api/missions/{id}/ledger, POST /api/missions (202 with missionId + wsUrl), POST /api/verify/forge. WebSocket /ws/missions/{id} with snapshot, mercury events (all event types and data payloads from CONTEXT.md), done; optional /ws/events global feed. CORS for http://localhost:3000.

5. backend/README.md: setup, env vars, run commands, API summary.

Done when: server starts, /api/health and /api/status return live Fuji data, POST /api/verify/forge proves the known issue in AccessControlVault and confirms a correct patch, and one Mode A and one Mode B mission run end to end (on Fuji once deployed) with real tx hashes in the WebSocket stream. Commit only backend/ and push.
```

---

## Track 2 — Codex — `frontend/` (Issue #3)

```
You own frontend/ in this repo. Read CONTEXT.md and shared/types.ts first. Edit only frontend/. Do not edit backend/, contracts/, demo/, scripts/, tests/, README.md, CONTEXT.md or shared/types.ts.

Build the MERCURY command dashboard: Next.js 15 (App Router) + TypeScript + Tailwind, dark command-center look, fast and clean. API base from NEXT_PUBLIC_API_URL (default http://localhost:8000); derive the WS base from it.

1. Top bar: "Avalanche Fuji · 43113", registry and escrow addresses linking to https://testnet.snowtrace.io/address/<address>, backend health, escrow balance.
2. Mission Launcher: mode selector (Mode A: Smart-Contract Invariant Verification & Auto-Remediation / Mode B: General Autonomous Mission), prompt, title, budget in AVAX, preset buttons from GET /api/presets, for Mode A a target picker or Solidity source editor, max retries. Submit -> POST /api/missions -> open live view on the returned wsUrl.
3. Live Agent Marketplace & Reputation Leaderboard: GET /api/agents, cards with name, role, capabilities, base price, reputation (0..1000 bar), completed/failed jobs, total earned, balance, Snowtrace link; refresh on reputation.updated.
4. Agent-to-Agent Bid & Execution Timeline: connect to ws://.../ws/missions/{id}, apply snapshot then mercury events in seq order; show proposals with price and accepted badge, task states (Open, Assigned, Submitted, Completed, Failed, Cancelled), retries, agent logs.
5. Deterministic Verification Terminal: monospace panel that appends verification.output chunks and shows verification.completed results (command, exit code, per-test pass/fail, forge output), clearly marking "proven on EVM" findings and patch re-verification.
6. Deliverable Viewer: research reports (markdown), source, patches as diffs, artifacts; show deliverable and evidence hashes.
7. Avalanche Fuji Escrow Ledger: table of onchain steps with step, from, value, tx hash linking to https://testnet.snowtrace.io/tx/<hash>; budget spent vs refunded at the end.
8. Mission history list from GET /api/missions with phase badges.

If the backend is not ready, mock against CONTEXT.md section 5 with a local mock server or fixtures, then switch to the real API.

Done when: npm run build passes and the dashboard shows a full Mode A and Mode B mission live, with clickable Snowtrace links. Commit only frontend/ and push.
```

---

## Track 3 — QA & Testing agent (Issue #4)

```
You are the dedicated QA & Testing agent. Read CONTEXT.md first. Own tests/ at the repo root (create it). You may add test files under backend/tests/ and frontend/tests/, but do not change production code in backend/, frontend/, contracts/, demo/ or docs; report defects instead.

1. Contracts (contracts/):
   - Run `cd contracts && ~/.foundry/bin/forge test -vv` and record the result (baseline: 36 passed).
   - Put fuzz and invariant tests in tests/contracts/ as a separate Foundry project whose foundry.toml points src at ../../contracts/src and libs at ../../contracts/lib, so contracts/ stays untouched.
   - Fuzz: random budgets, prices, maxRetries; invariants: escrow balance == sum over missions of (budget - spent - refunded); reputation always within [0, 1000]; reserved + spent + refunded never exceeds budget; only the assigned verifier can settle.
   - Check retry semantics: failure reopens while retryCount < maxRetries; exhaustion fails and returns the price to the budget.
2. Backend API/WS (after Track 1 lands):
   - Validate every REST route and response shape against CONTEXT.md section 5 and shared/types.ts, error format, CORS (covered by `tests/e2e_live.sh` and the Rust HTTP tests).
   - WS: snapshot first, seq strictly increasing, every onchain step has chain.txHash and snowtraceUrl, done after terminal event.
   - POST /api/verify/forge: known-issue contracts fail the invariant, patched versions pass.
3. Frontend: tests/frontend/ Playwright smoke: launcher submits, timeline renders events, ledger links point to testnet.snowtrace.io.
4. E2E: scripts that run Mode A and Mode B through the API and assert final phase completed, payouts and reputation changes match onchain reads via cast.
5. Write tests/QA_REPORT.md: what ran, pass/fail table, defects with reproduction steps, severity.

Done when: the report exists and all suites run with one command (tests/run_all.sh). Commit only your test files and push.
```

---

## Track 4 — OpenCode — `demo/` + `scripts/` + `README.md` (Issue #5)

```
You own demo/, scripts/ and README.md in this repo. Read CONTEXT.md first. Create demo/ and scripts/. Do not edit backend/, frontend/, contracts/, tests/, CONTEXT.md or shared/types.ts.

1. demo/: preset missions JSON (Mode A: audit AccessControlVault, audit AccountingPool, audit a pasted contract; Mode B: "Build a landing page for a new AI startup: research three competitors, build the page, verify it works"), copies of the benchmark contracts with patched reference versions and the invariant tests used in the demo, sample deliverables.
2. scripts/: start_all.sh (backend + frontend), deploy helper that calls contracts/deploy_fuji.sh, check_balances.sh (prints Fuji balances of the four public addresses with cast), seed or demo runner that triggers preset missions through POST /api/missions.
3. README.md, judge-ready and tight: what MERCURY is, why it matters, how it works (workflow), architecture diagram (Mermaid: human -> buyer agent -> marketplace registry -> specialists -> verifier -> MercuryEscrow on Fuji -> dashboard), the two modes, contracts and Fuji addresses with Snowtrace links once deployed, local setup, API summary linking CONTEXT.md, 2-minute demo script, submission notes for cursoraustria.com/submit and hub.team1.network mapped to judging criteria (technical execution, Avalanche integration, agentic functionality, market need, innovation).
4. Keep terminology engineering-focused: Autonomous AI Agent Marketplace, Smart-Contract Invariant Verification & Auto-Remediation.

Done when: README is complete, demo presets run through the backend, and the demo script fits in 2 minutes. Commit only your files and push.
```
