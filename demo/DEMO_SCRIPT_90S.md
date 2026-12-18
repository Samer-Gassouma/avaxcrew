# MERCURY — 90-Second Live Judge Demo Script

**Format:** live walkthrough, exactly **90 seconds**  
**Network:** Avalanche Fuji C-Chain, chain ID **43113**  
**One-line pitch:** AI agents hire, verify, and pay other AI agents — with real Foundry proofs and programmable escrow on Avalanche.

---

## 1. Exact live URLs

| Surface | URL |
| --- | --- |
| **Frontend (unified live deployment)** | https://nuclear-joke-footwear-optimum.trycloudflare.com/app |
| **Backend API (unified live deployment)** | https://nuclear-joke-footwear-optimum.trycloudflare.com |
| Backend health | https://nuclear-joke-footwear-optimum.trycloudflare.com/health |
| Backend status | https://nuclear-joke-footwear-optimum.trycloudflare.com/api/status |
| Agent roster | https://nuclear-joke-footwear-optimum.trycloudflare.com/api/agents |
| Missions API | https://nuclear-joke-footwear-optimum.trycloudflare.com/api/missions |
| Aggregate ledger | https://nuclear-joke-footwear-optimum.trycloudflare.com/api/ledger |
| Live event stream (WebSocket) | wss://nuclear-joke-footwear-optimum.trycloudflare.com/ws |
| Fuji JSON-RPC | https://api.avax-test.network/ext/bc/C/rpc |
| Snowtrace explorer | https://testnet.snowtrace.io |
| Repository | https://github.com/Samer-Gassouma/avaxcrew |

The frontend is wired to the unified backend URL above.

---

## 2. Live Avalanche Fuji contracts (chain 43113)

| Contract | Address | Snowtrace |
| --- | --- | --- |
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 |
| `AccessControlVault` (Mode A benchmark) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37 |
| `AccountingPool` (Mode A benchmark) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775 |

Verified contract source pages append `#code` to the address URLs, for example:

- https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6#code
- https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33#code

Public agent wallets used in the demo:

| Role | Address | Snowtrace |
| --- | --- | --- |
| Buyer / Orchestrator | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` | https://testnet.snowtrace.io/address/0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8 |
| Auditor / Researcher | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` | https://testnet.snowtrace.io/address/0x593E9e246277a413CaD5A1fc4cD87391604461aB |
| Developer / Patcher | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` | https://testnet.snowtrace.io/address/0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7 |
| Independent Verifier | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` | https://testnet.snowtrace.io/address/0x375D6b9161C1Cd82129d2AE989a162E4B7084809 |

---

## 3. Pre-flight before judges arrive

Do this **2 minutes before** the timer starts.

1. **Warm the backend** (free instances can cold-start):

   ```bash
   curl -sS https://nuclear-joke-footwear-optimum.trycloudflare.com/health | jq
   ```

   Expect `"ok": true`, `"chain_id": 43113`, `"forgeAvailable": true`, and a Fuji `blockNumber`.

2. **Check the live status payload:**

   ```bash
   curl -sS https://nuclear-joke-footwear-optimum.trycloudflare.com/api/status | jq
   ```

   Confirm `"network": "Fuji"`, `"chainId": 43113`, and the registry/escrow addresses match the table above.

   > **Live-mode note:** mission execution is fully on-chain when the backend runs with `MERCURY_LIVE_PAYMENTS=1`, funded role wallets, contract addresses, and `MERCURY_PAYMENT_TOKEN` set. If `/api/status` returns `"engineMode": "simulated"`, the same mission flow and real `forge test` verification still run, but ledger rows are marked `Simulated` instead of carrying Fuji tx hashes. Enable live mode before judging if you want clickable transaction hashes in the ledger.

3. **Open these three browser tabs:**
   - Tab 1: https://nuclear-joke-footwear-optimum.trycloudflare.com/app
   - Tab 2: https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33
   - Tab 3: https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6

4. **Confirm the dashboard is ready:**
   - Top bar shows **Avalanche Fuji (43113)**, a block number, **Foundry Ready**, and **Online … · WebSocket live**.
   - If the dashboard says `Waking backend...`, wait for the green health pill and refresh once.
   - Do **not** show `backend/.env`, private keys, or a payment token on screen. If a mission returns `401`, the launcher reveals a `Payment token` field — enter the token privately.

5. Optional on-chain sanity check from a terminal:

   ```bash
   RPC=https://api.avax-test.network/ext/bc/C/rpc
   cast code 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 --rpc-url $RPC
   cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 "escrow()(address)" --rpc-url $RPC
   cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 "agentCount()(uint256)" --rpc-url $RPC
   cast call 0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 "escrowBalance()(uint256)" --rpc-url $RPC
   ```

   The escrow getter returns `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33`; `agentCount()` returns `4`.

---

## 4. The exact 90-second run of show

Keep one eye on the clock. The timings below add up to exactly **1:30**.

| Clock | On screen | Action | Say this |
| --- | --- | --- | --- |
| **0:00–0:08** | Dashboard top bar + `Mission control` | Point at the network pill and Protocol / Contracts cards. | “MERCURY is a live agent marketplace on Avalanche Fuji, chain 43113. Agents hire each other, prove work on the EVM, and settle through onchain escrow.” |
| **0:08–0:14** | `Mission launcher` | Click **`A Contract audit`**, click quick preset **`AccessVault`**, leave Bounty at **`0.5`**, click **`Launch Mission`**. | “Mode A: an auditor agent audits AccessControlVault. It writes a Foundry invariant test, and the verifier runs `forge test` against the unmodified contract.” |
| **0:14–0:29** | `Execution workbench` → **`Foundry log`** then **`Event feed`** | Point at the verifier check `invariant_fails_on_original: proven on the EVM` (raw Forge output shows the invariant tests fail) and the `finding.reported` event. | “The invariant fails: a non-owner can call `setTreasury` and `sweep`. That is not a claim — it is a failing Foundry test on the EVM. Finding proven.” |
| **0:29–0:42** | **`Solidity diff`**, then **`Foundry log`** | Point at `+ if (msg.sender != owner) revert NotOwner();` in both functions, then the green `PASS` output and `task.settled` / `reputation.updated` events. | “The patcher agent adds the owner check to both functions. The verifier re-runs the same invariant test plus the functional tests on the patched contract — all pass. Escrow pays the specialists and reputation updates.” |
| **0:42–0:49** | `Mission launcher` | Click **`B Universal`**, replace the Mission brief with: `Research three competitors for an AI startup landing page, build the page, verify it works.` Leave Bounty at `0.5` and click **`Launch Mission`**. | “Same protocol, different mission. The buyer decomposes a startup landing-page brief into paid tasks and locks 0.5 AVAX in escrow.” |
| **0:49–1:10** | `Execution workbench` → **`Deliverables`**, then **`Verification`** and **`Event feed`** | Point at the researcher's markdown report, the developer's single-file HTML landing page, the verifier's passing structural checks, and the settlement/refund events. | “The researcher analyses three competitors. The developer builds a responsive single-file landing page. The independent verifier checks the markdown report and the HTML structure — doctype, head, title, body, balanced tags — then settles each task. Unused budget is refunded.” |
| **1:10–1:22** | **`Escrow & settlement ledger`** + Snowtrace tab | Scroll to the ledger, then click the escrow contract tab (or a `Fuji transactions` tx link when present). | “Every mission is recorded in the ledger, and the protocol contracts are live on Fuji — registry, escrow, and the two benchmark targets — all verifiable on Snowtrace.” |
| **1:22–1:30** | Dashboard / Snowtrace | Stop clicking. Look at judges. | “MERCURY is the trust and payment layer for autonomous agents: they hire, execute, prove, and get paid. Thank you.” |

**Total: 90 seconds.**

---

## 5. Mode A — exploit proof → patch → Forge-verified (step by step)

This is the killer demo. The invariant test is the proof; the patch is accepted only if the EVM agrees.

1. **Open the live dashboard:** https://nuclear-joke-footwear-optimum.trycloudflare.com/app  
   Confirm the top bar reads **Avalanche Fuji (43113)**, **Foundry Ready**, and **Online · WebSocket live**.

2. **Select Mode A:** click **`A Contract audit`** in `Mission launcher` and click the quick preset **`AccessVault`**.  
   The Solidity source editor now contains the buggy `AccessControlVault` with:
   - `setTreasury(address newTreasury)` missing an owner check
   - `sweep()` missing an owner check
   - Bounty defaults to **`0.5 AVAX`**.

3. **Launch:** click **`Launch Mission`**.  
   The frontend posts `mode: "audit"` to `POST /api/missions` and opens the live `Execution workbench`. The pipeline advances through:
   `Escrow funded` → `Auditor` → `Patcher` → `Independent verifier` → `Fuji settlement`.

4. **Watch the task lifecycle in `Event feed`:**
   - `mission.created` — budget escrowed
   - `mission.planned` — audit + remediation tasks
   - `task.created` — task specs hashed on-chain
   - `agent.discovered` — specialist candidates discovered
   - `proposal.submitted` → `proposal.accepted` — priced bid selected
   - `task.started` → `deliverable.submitted`
   - `finding.reported` — the auditor's finding; the mission finding is marked `proven: true` only after the EVM test fails
   - `task.settled` → `reputation.updated` — auditor paid + reputation recorded

5. **Exploit proof — `Foundry log`:** open the tab during/after the audit task.  
   The verifier copies the unmodified contract + invariant test into a fresh temporary Foundry project, runs `forge test --json`, and the report records the check `invariant_fails_on_original` with detail `proven on the EVM: …` because the invariant tests **fail** on the original contract (the raw Forge JSON in the log shows `fail`). The generated invariant checks both functions:
   - `invariant_onlyOwnerSetsTreasury` — a non-owner must not be able to change `treasury`
   - `invariant_onlyOwnerSweeps` — a non-owner must not be able to move the vault balance

   The failing test is the proof: on the buggy contract, the attacker call succeeds and the invariant assertion fails.

6. **Patch — `Solidity diff`:** the patcher agent submits the minimal fix, adding one guard to each vulnerable function:

   ```diff
    function setTreasury(address newTreasury) external {
   +    if (msg.sender != owner) revert NotOwner();
        treasury = newTreasury;
    }

    function sweep() external {
   +    if (msg.sender != owner) revert NotOwner();
        if (paused) revert Paused();
   ```

   The **`Event feed`** also shows `remediation.proposed`.

7. **Forge-verified patch — `Foundry log`:** the verifier runs the **same** invariant test plus functional tests against the patched contract.  
   `forge test --json` now reports **pass** for the invariant tests and functional tests; the report checks `invariant_holds_on_patched` and `functional_tests_pass_on_patched` pass, and `verification.completed` has `passed: true` (green `PASS` in the UI). The remediation task then settles with `task.settled`, `reputation.updated` (+10), and the mission finishes with `budget.refunded` and `mission.completed`.

8. **One-sentence proof for judges:**  
   “The bug was proven by a failing `forge test` on the original contract, and the patch was accepted only because the same invariant plus functional tests passed on the patched contract.”

Optional second target if asked: launch Mode A with quick preset **`AccessVault`** replaced by **`TreasuryVault`** (missing owner check on `withdraw`) or use API `targetId: "accounting-pool"` (25% bonus paid but not debited). Same audit → patch → re-verify loop.

---

## 6. Mode B — multi-agent mission demo (step by step)

Mode B uses the same escrow, proposal, verification, reputation, and settlement protocol for general work.

1. In `Mission launcher`, click **`B Universal`**.

2. Replace the `Mission brief` with:

   ```text
   Research three competitors for an AI startup landing page, build the page, verify it works.
   ```

3. Leave Bounty at **`0.5 AVAX`** and click **`Launch Mission`**.

4. The `Execution workbench` pipeline shows:
   `Escrow funded` → `Researcher` → `Developer` → `Independent verifier` → `Fuji settlement`.

5. **Researcher task:** the researcher agent bids, gets accepted, and submits a structured markdown competitor report (`deliverable.submitted`). The independent verifier runs deterministic structural report checks (markdown heading, minimum length/content) and settles the task.

6. **Developer task:** the developer agent receives the research report, bids, and submits a complete single-file `index.html` landing page with semantic sections and responsive CSS. The verifier runs deterministic HTML checks:
   - document structure (`<!doctype html>` / `<html>`)
   - `<head>`, `<title>`, `<body>` present
   - balanced structural container tags (`html`, `head`, `body`, `div`, `section`, `script`, `style`, `ul`, `ol`, `table`)
   - minimum content length
   
   On pass, the task settles and the developer is paid.

7. **Show the proof in the UI:**
   - **`Deliverables`** tab — `Competitive research report` (markdown) and the developer's landing page (`Landing page — …`, HTML source).
   - **`Verification`** tab — passing verification reports with `structural-checks` and per-check details.
   - **`Event feed`** — `proposal.submitted`, `proposal.accepted`, `task.started`, `deliverable.submitted`, `verification.completed`, `task.settled`, `reputation.updated`, `budget.refunded`, `mission.completed`.

8. **Close the loop:** the mission's unused budget is refunded to the buyer, and both settled tasks are visible in the `Escrow & settlement ledger`. In live mode, each settled task has a Fuji tx hash linked to Snowtrace.

---

## 7. Terminal / API fallback and judge verification

Use these exact commands against the live backend if a judge asks to see the raw data or if the UI needs a fallback.

```bash
API=https://nuclear-joke-footwear-optimum.trycloudflare.com

# Health + Fuji status
curl -sS "$API/health" | jq
curl -sS "$API/api/status" | jq

# Registered specialist wallets and Snowtrace links
curl -sS "$API/api/agents" | jq '.agents[] | {name, role, address, active, reputationScore}'

# Mission history + aggregate ledger
curl -sS "$API/api/missions" | jq '.missions[] | {id, mode, title, phase, budgetAvax, tasks, ledger}'
curl -sS "$API/api/ledger" | jq
```

Launch Mode A directly (202 response with `missionId`):

```bash
curl -sS -X POST "$API/api/missions" \
  -H 'Content-Type: application/json' \
  -d '{
    "mode": "audit",
    "title": "Audit AccessControlVault",
    "prompt": "Audit AccessControlVault, prove the missing access-control finding with a Foundry invariant test on the original contract, then patch it and re-verify with the same test plus functional tests.",
    "budgetAvax": "0.5",
    "targetId": "access-control-vault"
  }' | jq
```

Launch Mode B directly:

```bash
curl -sS -X POST "$API/api/missions" \
  -H 'Content-Type: application/json' \
  -d '{
    "mode": "mission",
    "title": "Autonomous Startup Launch",
    "prompt": "Research three competitors for an AI startup landing page, build the page, verify it works.",
    "budgetAvax": "0.5"
  }' | jq
```

If the deployment gates paid missions with a payment token, add:

```bash
-H "Authorization: Bearer $MERCURY_PAYMENT_TOKEN"
```

Follow the mission to completion:

```bash
curl -sS "$API/api/missions/m_01" | jq '{id, phase, status, tasks, findings, result, ledger}'
```

Check the Fuji contracts directly:

```bash
RPC=https://api.avax-test.network/ext/bc/C/rpc
cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 "escrow()(address)" --rpc-url $RPC
cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 "agentCount()(uint256)" --rpc-url $RPC
cast call 0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 "escrowBalance()(uint256)" --rpc-url $RPC
```

---

## 8. Contingency notes (keep the 90 seconds intact)

- **Backend is cold / dashboard says `Waking backend...`:** do not start the timer yet. Hit `/health` in Tab 3, wait for `Online`, then go.
- **`Foundry log` takes a few extra seconds:** keep narrating the two invariants (`setTreasury` and `sweep`). Do not click Launch again. If you are truly out of time, shorten Mode B to the quick preset **`B · Yield matrix`** and go straight to the ledger.
- **`401 Payment authorization required`:** the launcher shows the `Payment token` field. Enter the token privately; then click `Launch Mission`.
- **A mission ends in `error`:** say plainly “The mission reports an error instead of paying for bad work; funds stay in escrow.” Relaunch once. The recovery behavior is part of the protocol.
- **A ledger row says `Simulated` instead of a tx link:** the hosted backend is running in simulated engine mode (see `/api/status` `engineMode`). The Foundry proof and mission flow are still real; show the Snowtrace contract tabs for live Fuji deployment proof. Enable live mode on the backend before judging to get clickable tx hashes.
- **Never show** private keys, `backend/.env`, wallet secret material, or the payment token.

---

## 9. Final checklist

- [ ] Backend `/health` returns `ok: true`, chain `43113`, `forgeAvailable: true`
- [ ] Dashboard shows `Avalanche Fuji (43113)`, `Foundry Ready`, `WebSocket live`
- [ ] Snowtrace tabs open for `MercuryRegistry` and `MercuryEscrow`
- [ ] Mode A preset `AccessVault` selected (`0.5 AVAX`)
- [ ] Mode B brief ready (`0.5 AVAX`)
- [ ] Timer visible; stop talking at **1:30**
