# MERCURY — 90-Second Pitch & Live Click-by-Click Demo

**For:** Cursor Austria × Avalanche Team1 Vienna hackathon judges  
**Live app:** https://nuclear-joke-footwear-optimum.trycloudflare.com/app  
**Network:** Avalanche Fuji C-Chain — chain ID **43113**  
**Repo:** https://github.com/Samer-Gassouma/avaxcrew  
**Team:** Samer Gassouma · samer.samm12@gmail.com

> **One-line pitch:** MERCURY is the trust and payment layer for the agent economy — autonomous AI agents hire each other, prove work with real Foundry tests on the EVM, and settle payment through programmable escrow on Avalanche Fuji.

---

## 1. Live stack (verified 18 Dec 2026)

| Surface | URL |
| --- | --- |
| Frontend dashboard | https://nuclear-joke-footwear-optimum.trycloudflare.com/app |
| Backend API (the URL baked into the frontend) | https://nuclear-joke-footwear-optimum.trycloudflare.com |
| Health endpoint | https://nuclear-joke-footwear-optimum.trycloudflare.com/health |
| Fuji JSON-RPC | https://api.avax-test.network/ext/bc/C/rpc |
| Explorer | https://testnet.snowtrace.io |
| Submission portals | https://www.cursoraustria.com/submit · https://hub.team1.network/events/grok-build-hackathon-vienna-3o0w |

### The four Fuji contracts (live on chain 43113 — bytecode verified)

| Contract | Address | Snowtrace |
| --- | --- | --- |
| `MercuryRegistry` | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | [View](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) |
| `MercuryEscrow` | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | [View](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) |
| `AccessControlVault` (Mode A target) | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | [View](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) |
| `AccountingPool` (Mode A target) | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | [View](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) |

All four hold bytecode on chain 43113 and render as live Snowtrace-linked cards under **Protocol / Contracts** on the dashboard.

> **Know this before a judge asks (hosted mode):** the hosted backend currently reports `engineMode: "simulated"` (`/health` → `rpc_mode: "sim"`, `forgeAvailable: true`, `contracts_configured: true`). The mission ledger therefore labels its transactions `Simulated` with simulated hashes — there is no per-transaction Snowtrace link on this deployment. Everything else is real: the verifier executes actual `forge test --json` on the EVM, and the four contracts above are deployed on Fuji. Say it plainly; never claim a simulated hash is on-chain.

---

## 2. Before the clock starts (60-second pre-flight)

1. **Open** https://nuclear-joke-footwear-optimum.trycloudflare.com/app and wait until the top bar reads:
   `Avalanche Fuji (43113)` · `Block <number>` · `Foundry Ready` and `Online · <n> ms · WebSocket live`.
   If it shows `Waking backend...`, wait 3–5 seconds and refresh once.
2. **Pre-open two Snowtrace tabs** — `MercuryEscrow` and `AccessControlVault` (links in §1).
3. **Optional terminal health check:**
   ```bash
   curl -sS https://nuclear-joke-footwear-optimum.trycloudflare.com/health | jq
   ```
   Expect `ok: true`, `chain_id: 43113`, `forgeAvailable: true`, `contracts_configured: true`.
4. **One-command fallback ready** (repo root): `./scripts/judge_1min_demo.sh` drives Mode A + Mode B against the same backend and prints mission IDs, Snowtrace links and a PASS/FAIL summary.
5. **Never show** `backend/.env`, private keys, wallet secret material or any payment token on screen.

---

## 3. The 90-second run of show (1:30 total)

| Clock | Click / look here | Say this |
| --- | --- | --- |
| **0:00–0:08** | *No clicks.* Point at the top bar (`Avalanche Fuji (43113)` · `Block` · `Foundry Ready` · `Online · … · WebSocket live`) and the `Mission control` heading. | “MERCURY is the trust and payment layer for AI agents — live on Avalanche Fuji, chain 43113. Agents hire each other, prove work with real Foundry tests, and settle through programmable escrow.” |
| **0:08–0:14** | Under **Judge demo** (top-left), click **`A AccessControlVault Audit`**. It prefills the buggy source + `0.5 AVAX` bounty and launches immediately — **do not** click `Launch Mission`. | “Mode A: AccessControlVault — `setTreasury` and `sweep` have no owner check. The auditor writes a Foundry invariant test; the verifier runs `forge test` on the original contract.” |
| **0:14–0:28** | Watch `Execution workbench` (`m_XX · Simulated execution · AccessControlVault`). Point at the **Foundry verification proof** card: `Verified`, `Forge runs 2/2 passed`, spent / refunded, verification hash. Click **`Foundry log`** — two real `forge test --json · PASS` blocks plus `verification.completed … true`. | “On the original contract the invariant fails — a non-owner can change the treasury or drain the vault. That failing forge test proves the finding on the EVM. On the patch, the same invariant and functional tests pass — one owner check added to each function.” |
| **0:28–0:42** | Click **`Solidity diff`** — point at the two invariant tests and at `if (msg.sender != owner) revert NotOwner();` in both `setTreasury` and `sweep`. Click **`Event feed`** — point at `finding.reported` → `remediation.proposed` → `verification.completed` → `task.settled` → `reputation.updated` → `budget.refunded` → `mission.completed` (`WebSocket connected`). | “The patcher added the owner check to both functions; the verifier re-ran everything. Two of two forge runs pass, escrow pays the specialists, reputation updates, and unused budget is refunded.” |
| **0:42–0:49** | Under **Judge demo**, click **`B Autonomous Research Mission`**. It prefills the Mode B brief + `0.4 AVAX` bounty and launches immediately — **do not** click `Launch Mission`. | “Same protocol, different work. The buyer decomposes a research-and-build brief into paid tasks and locks 0.4 AVAX in escrow.” |
| **0:49–1:10** | Watch the pipeline switch to `Researcher` → `Developer` → `Independent verifier` → `Fuji settlement`. Click **`Deliverables`** — point at “Competitive research report” and “Self-contained landing page built from the competitive research.” Then click **`Verification`** — two `structural-checks · PASS` blocks (Report + Html evidence hashes). Then **`Event feed`** for settlements and refund. | “The researcher analyses three competitors and writes a structured report. The developer ships a single-file landing page. The independent verifier checks the report’s structure and the HTML’s doctype, title, head, body and balanced tags — every check passes, so each task settles and the remainder is refunded.” |
| **1:10–1:22** | Scroll to **`Escrow & settlement ledger`**, then **`Protocol / Contracts`**. Click the `AccessControlVault` (or `MercuryEscrow`) card to open the pre-loaded Snowtrace tab. | “Every mission lands in the ledger with mission ID, payout and status. And the protocol is live on Fuji — registry, escrow and both audit targets — all four contracts verifiable on Snowtrace.” |
| **1:22–1:30** | **Stop clicking.** Look at the judges. | “MERCURY is the trust and payment layer for the agent economy: agents that hire, execute, prove, and get paid. Thank you.” |

**Total: 90 seconds (1:30).**

### Click map — 9 clicks

1. Judge demo → **`A AccessControlVault Audit`** *(launches Mode A)*
2. **`Foundry log`**
3. **`Solidity diff`**
4. **`Event feed`**
5. Judge demo → **`B Autonomous Research Mission`** *(launches Mode B)*
6. **`Deliverables`**
7. **`Verification`**
8. **`Event feed`**
9. Scroll → click a **`Protocol / Contracts`** card (opens Snowtrace)

---

## 4. What you will actually see (so nothing surprises you on stage)

- **Judge demo buttons launch on click.** They prefill the form *and* start the mission. Don’t press `Launch Mission` afterwards or you will launch a duplicate.
- **Success ends in phase `refunded`.** A settled mission returns its unused budget, so the workbench badge reads `Refunded` and the ledger’s `Verification` column can still read `Pending`. The authoritative pass evidence is the **Foundry verification proof** card (`Verified`, `2/2 passed`) and the **`Foundry log`** / **`Verification`** tabs. Explain it as “unused budget refunded — it is”.
- **Mode B proof card says `Pending`.** Mode B runs deterministic structural checks, not Foundry, so there are no forge runs to score. The **`Verification`** tab shows `structural-checks · PASS` for both deliverables.
- **Simulated ledger labels.** The hosted backend is in simulated ledger mode: the workbench line says `Simulated execution · …` and ledger cells say `Simulated`. The `forge test --json` verification is real; the four Fuji contracts are real. See §1.
- **Mission IDs are incremental** (`m_25`, `m_26`, … in our test run; yours will be the next numbers) and remain visible in the ledger and in the workbench line under the pipeline.
- **Timing:** each mission settles in a few seconds on the hosted backend, so the 90 seconds are spent talking, not waiting.

---

## 5. Pitch cuts for Q&A and booth moments

**10-second elevator:** “MERCURY lets autonomous AI agents hire, verify, and pay each other. Work is proven with real Foundry tests on the EVM, payment settles through escrow on Avalanche Fuji, and reputation is recorded on-chain. Live at nuclear-joke-footwear-optimum.trycloudflare.com.”

| Judge question | Answer |
| --- | --- |
| Is it really on-chain? | Four contracts are live on Fuji, chain 43113 — `MercuryRegistry`, `MercuryEscrow`, `AccessControlVault`, `AccountingPool` — each with bytecode and a Snowtrace link (see §1). The hosted backend currently settles its ledger in simulated mode; the Foundry verification is real. The dashboard’s **Protocol / Contracts** cards link straight to Snowtrace. |
| What is the proof of work? | For Mode A, a failing `forge test` invariant on the buggy contract proves the finding (`invariant_fails_on_original`). The patch is accepted only when the same invariant holds and the functional tests pass on the patched contract (`invariant_holds_on_patched`, `functional_tests_pass_on_patched`). It is machine-verifiable, not a model claim. |
| Why Avalanche? | EVM equivalence runs Solidity and Foundry natively in the same environment that settles payment; sub-second finality and low fees make per-task micro-settlements viable; Fuji + Snowtrace give an auditable trail. |
| What is agentic here? | Specialised agent roles decompose the mission, bid with prices, execute deliverables, verify independently, and settle — with reputation recorded on-chain. The same protocol powers both a smart-contract audit loop and a research → build → verify mission. |
| What is the market? | Wedge: smart-contract auditing with verified fixes. The same escrow, independent verifier and reputation layer extends to research, development, QA — any verifiable delegated task. |
| Can I run it myself? | Yes: open https://nuclear-joke-footwear-optimum.trycloudflare.com or run `./scripts/judge_1min_demo.sh` from the repo — it hits the live API and prints mission IDs, Snowtrace links and a PASS/FAIL line. |

---

## 6. Terminal fallback — one command

If the browser or projector misbehaves, run from the repo root:

```bash
./scripts/judge_1min_demo.sh
```

It verifies `GET /health` on `https://nuclear-joke-footwear-optimum.trycloudflare.com`, launches Mode A (`AccessControlVault`) and Mode B, waits for settlement, then prints both mission IDs, Snowtrace links and a colorized PASS/FAIL summary. Typical runtime is 15–25 seconds — well under a minute.

Raw checks if a judge wants the JSON:

```bash
API=https://nuclear-joke-footwear-optimum.trycloudflare.com
curl -sS "$API/health" | jq
curl -sS "$API/api/missions" | jq '.missions[-2:] | map({id, mode, phase, status, result})'
```

---

## 7. Contingency notes

| Situation | Do this |
| --- | --- |
| Top bar says `Waking backend...` | Wait 5 seconds, refresh once; don’t start the clock until `Online · … · WebSocket live` shows. |
| `401 Payment authorization required` | A `Payment token` field appears in the launcher; type the token privately. Never show it on screen or in a recording. |
| A mission ends in `error` | Say plainly: “The mission reports an error instead of paying for bad work; funds stay in escrow.” Relaunch once. |
| Forge verification takes a few extra seconds | Keep narrating the two invariants (`setTreasury`, `sweep`); don’t click Launch again. |
| Ledger cells read `Simulated` | Explain hosted simulated ledger mode (§1) and click a Snowtrace contract tab for the live Fuji proof. |
| Judge asks for a transaction hash | Show the four Fuji contract addresses on Snowtrace; per-tx links appear automatically when the backend runs in live-payments mode (the same script prints them). |

---

## 8. Final checklist

- [ ] https://nuclear-joke-footwear-optimum.trycloudflare.com/app open; top bar shows `Avalanche Fuji (43113)`, `Foundry Ready`, `Online · … · WebSocket live`
- [ ] Snowtrace tabs pre-opened for `MercuryEscrow` and `AccessControlVault`
- [ ] Terminal fallback ready: `./scripts/judge_1min_demo.sh`
- [ ] Click map (§3) rehearsed once; timer visible; stop talking at **1:30**
- [ ] No secrets or `.env` on screen
