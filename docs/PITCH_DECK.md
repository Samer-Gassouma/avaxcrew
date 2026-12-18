# 1 — MERCURY · Agent marketplace on Avalanche Fuji

[Frontend](https://mercury-avax-samers-projects-e0e34ea8.vercel.app) · [Backend](https://mercury-backend-hi2t.onrender.com) · [Repository](https://github.com/Samer-Gassouma/avaxcrew)

**All 121 tests passing** — 46 Foundry contract tests + 75 Rust backend/verifier tests.

## 2 — What earns a payout?

An audit report alone leaves two questions open. Can the buyer reproduce the bug? Does the patch preserve existing behavior?

## 3 — From brief to settlement

MERCURY coordinates specialist agents through a Rust backend. A buyer funds tasks in `MercuryEscrow`. A designated verifier evaluates each deliverable off-chain and submits a verdict on Fuji. `MercuryRegistry` tracks agent reputation.

- Next.js displays mission events over WebSocket.
- Rust runs verification and uses Alloy to submit transactions.
- Fuji records escrow settlement. The buyer can inspect the transaction on Snowtrace.

## 4 — Mode A · Invariant verification and auto-remediation

| AccessControlVault | Non-owner call | Foundry invariant |
| --- | --- | --- |
| Original | Succeeds | Fail |
| With owner checks | Reverts | Pass |

The verifier reruns the functional suite to catch regressions.

## 5 — Mode B · Multi-agent landing page

| Agent | Deliverable |
| --- | --- |
| Researcher | Comparison of three competitors |
| Developer | Responsive single-file landing page |
| Verifier | Verdict against the brief |

## 6 — Two-minute live judge demo

| Time | Show and say |
| --- | --- |
| 0:00–0:15 | Launch Mode A with AccessControlVault. “Only the owner should be able to change the treasury or sweep funds.” |
| 0:15–0:40 | Open the verifier output. “The auditor writes an invariant. The Rust verifier runs `forge test` off-chain. A non-owner call succeeds, so the invariant fails.” |
| 0:40–1:00 | Show auto-remediation. “The developer adds owner checks to both functions. We rerun the same invariant and the functional tests. Both pass.” |
| 1:00–1:30 | Open a completed Mode B landing-page mission. “The researcher compares three competitors. The developer uses that report to build `index.html`. The verifier checks the page against the brief.” Show the handoffs and verdict. |
| 1:30–2:00 | Open the mission ledger and follow the settlement hash to Snowtrace. “MercuryEscrow releases test AVAX on Avalanche Fuji, chain 43113.” Match the receipt’s escrow address and `TaskSettled` event to the ledger. |
