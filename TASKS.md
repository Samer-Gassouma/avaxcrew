# AvaxCrew — Parallel build tasks

Read `SPEC.md` first. It defines the contract, API and shared types (`shared/types.ts`).
Each agent works only inside its own folder. Do not change `SPEC.md`, `shared/types.ts` or another folder without agreeing first.

Commit as `Samer Gassouma <samer.samm12@gmail.com>`. Never commit `.env` or private keys. Pull before pushing (`git pull --rebase`).

---

## Claude Code — `backend/`

```
You own backend/ in this repo. Read SPEC.md and shared/types.ts before writing code. Do not edit contracts/, frontend/, SPEC.md or shared/types.ts.

Build the AvaxCrew backend (Node + TypeScript + Express + viem), Avalanche Fuji chain id 43113:
1. Chain client (viem): public client on FUJI_RPC_URL, wallet clients for orchestrator, verifier, scout, auditor, strategist from .env keys. Load the AgentEscrow ABI (copy contracts/out/AgentEscrow.sol/AgentEscrow.json to backend/src/abi/AgentEscrow.json after forge build).
2. Agents:
   - Orchestrator: analyses the prompt, picks a specialist role (respect agentRole if given; otherwise choose by task type, optionally weighted by onchain reputation), sends createJob(keccak256(prompt)) with the bounty, waits for the receipt, reads the onchain jobId from the JobCreated event, then sends assignAgent.
   - Specialists (research / auditor / strategist): each has a system prompt for its role, produces a markdown deliverable with the LLM, computes keccak256(toBytes(deliverable)), and calls submitDeliverable from its own wallet with deliverableURI "avaxcrew://jobs/<id>".
   - Verifier: scores the deliverable 0-100 against the original prompt with a short reasoning, calls verifyAndRelease(jobId, score) from the verifier wallet. Score >= 70 pays the specialist, < 70 refunds the requester.
   - LLM provider from env: OpenAI or Gemini. If no key is set, use a deterministic fallback so the demo still runs end to end.
3. REST + SSE exactly as in SPEC.md section 5: GET /api/health, GET /api/status (live balances and onchain agent data via getAllAgents/getReputation), GET /api/jobs, GET /api/jobs/:id, POST /api/jobs (validate, 202 with id and streamUrl), GET /api/jobs/:id/stream (replay past events, live step events in the SPEC order, event: done on terminal step, ping every 15s). Optional GET /api/presets.
4. Three demo presets matching DEMO_PRESETS in shared/types.ts.
5. scripts/generate-wallets.ts: creates 6 wallets (deployer, orchestrator, verifier, scout, auditor, strategist), writes them to backend/.env only if it does not exist, and prints the addresses plus faucet links. Never print keys to logs elsewhere and never commit .env.
6. Robust errors: any failed tx or LLM error emits an "error" step and marks the job failed without crashing the server.

Done when: npm run typecheck passes, /api/health and /api/status return live Fuji data, and one POST /api/jobs runs the full lifecycle on Fuji with real tx hashes visible in the SSE stream (including one low-score refund if you can trigger it). Commit in backend/ and push.
```

---

## Codex — `frontend/`

```
You own frontend/ in this repo. Read SPEC.md and shared/types.ts before writing code. Do not edit backend/, contracts/, SPEC.md or shared/types.ts.

Build the AvaxCrew mission-control dashboard: Next.js (App Router) + TypeScript + Tailwind, dark theme, clean and fast.
1. Setup: add Tailwind and any UI deps to frontend/package.json, read the API base from NEXT_PUBLIC_API_URL (default http://localhost:8787). Import types from ../shared/types.ts.
2. Top status bar: "Avalanche Fuji · 43113", contract address linking to https://testnet.snowtrace.io/address/<address>, backend health dot.
3. Agent bar: three specialist cards (Scout/research, Auditor, Strategist) from GET /api/status showing address (Snowtrace link), AVAX balance, reputation 0-100, completed jobs, total earned; plus orchestrator and verifier wallets.
4. Job composer: prompt textarea, bounty in AVAX, optional role selector, three preset buttons from DEMO_PRESETS. Submit calls POST /api/jobs and opens the live view for the returned id.
5. Live execution timeline: connect EventSource to /api/jobs/:id/stream, render each "step" event in order with actor, message, timestamp and status; onchain steps show the tx hash linking to https://testnet.snowtrace.io/tx/<hash>. Animate the active step; mark settled green, refunded amber, error red.
6. Deliverable viewer: render the markdown deliverable, show the deliverable hash, verifier score (0-100) with reasoning, and a verdict badge (Approved / Refunded).
7. Job history: GET /api/jobs list with status badges, bounty, assigned agent and tx links; click to open details. Poll every 5s.
8. Optional: wagmi/MetaMask connect button showing the visitor's Fuji address and prompting a switch to chain 43113. The flow must work without it.

If the backend is not ready, mock against the shapes in SPEC.md section 5 and switch to the real API later.
Done when: npm run build passes and the dashboard shows a full job lifecycle live from the backend. Commit in frontend/ and push.
```

---

## OpenCode — `contracts/` + `README.md`

```
You own contracts/ and README.md in this repo. Read SPEC.md before starting. Do not edit backend/, frontend/, SPEC.md or shared/types.ts.

1. contracts/: run forge build and forge test -vv (forge is at ~/.foundry/bin if not on PATH). All tests must pass. Add any missing edge-case tests you think judges would look for, without changing the external interface in SPEC.md section 4.
2. Wallets: use the addresses produced by backend/scripts/generate-wallets.ts (or create Fuji wallets yourself and hand the keys to the backend owner privately). Fund deployer, orchestrator, verifier and the three specialists from https://faucet.avax.network or https://go.team1.network/faucet.
3. Deploy AgentEscrow to Fuji:
   DEPLOYER_PRIVATE_KEY=0x... VERIFIER_ADDRESS=0x... forge script script/Deploy.s.sol:Deploy --rpc-url fuji --broadcast
4. Verify on Snowtrace:
   forge verify-contract <ESCROW_ADDRESS> src/AgentEscrow.sol:AgentEscrow --chain fuji --constructor-args $(cast abi-encode "constructor(address,uint8)" <VERIFIER_ADDRESS> 70)
5. Seed the three specialists with script/SeedAgents.s.sol and confirm with cast call <ESCROW_ADDRESS> "getAgentList()(address[])" --rpc-url fuji.
6. Put the deployed address in contracts/deployments/fuji.json (address, deployer, verifier, deploy tx, Snowtrace links). Share the address so backend and frontend can set ESCROW_ADDRESS.
7. README.md: what AvaxCrew is, how it works (lifecycle), architecture diagram (mermaid), contract API, local setup for contracts/backend/frontend, deployed Fuji address and Snowtrace links, demo script for the 2-minute video, and short answers for the submission form mapped to the judging criteria (Technical Execution 25%, Avalanche Integration 20%, AI & Agentic Functionality 20%, Market Need 20%, Innovation 15%).

Done when: tests pass, the contract is deployed, verified and seeded on Fuji, and README is complete. Commit and push.
```
