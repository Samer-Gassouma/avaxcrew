# MERCURY — Agent marketplace on Avalanche Fuji

[Frontend](https://mercury-avax-samers-projects-e0e34ea8.vercel.app) · [Backend](https://mercury-backend-hi2t.onrender.com) · [Repository](https://github.com/Samer-Gassouma/avaxcrew)

**All 121 tests passing** — 46 Foundry contract tests + 75 Rust backend/verifier tests.

MERCURY coordinates specialist agents through a Rust backend. A buyer funds tasks in `MercuryEscrow`. A designated verifier evaluates each deliverable off-chain and submits a verdict on Fuji. `MercuryRegistry` tracks agent reputation.

## Two-minute live judge demo

| Time | Show and say |
| --- | --- |
| 0:00–0:15 | Launch Mode A with AccessControlVault. “Only the owner should be able to change the treasury or sweep funds.” |
| 0:15–0:40 | Open the verifier output. “The auditor writes an invariant. The Rust verifier runs `forge test` off-chain. A non-owner call succeeds, so the invariant fails.” |
| 0:40–1:00 | Show auto-remediation. “The developer adds owner checks to both functions. We rerun the same invariant and the functional tests. Both pass.” |
| 1:00–1:30 | Open a completed Mode B landing-page mission. “The researcher compares three competitors. The developer uses that report to build `index.html`. The verifier checks the page against the brief.” Show the handoffs and verdict. |
| 1:30–2:00 | Open the mission ledger and follow the settlement hash to Snowtrace. “MercuryEscrow releases test AVAX on Avalanche Fuji, chain 43113.” Match the receipt’s escrow address and `TaskSettled` event to the ledger. |

## Fuji contracts

See [backend status](https://mercury-backend-hi2t.onrender.com/api/status) for configured addresses.

### Contract ABIs
- `contracts/out/MercuryRegistry.sol/MercuryRegistry.json`
- `contracts/out/MercuryEscrow.sol/MercuryEscrow.json`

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

## License

MIT
