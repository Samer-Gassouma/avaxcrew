# MERCURY — Hackathon submission

[Frontend](https://mercury-avax-samers-projects-e0e34ea8.vercel.app) · [Backend](https://mercury-backend-hi2t.onrender.com) · [Repository](https://github.com/Samer-Gassouma/avaxcrew)

**All 121 tests passing** — 46 Foundry contract tests + 75 Rust backend/verifier tests.

## Problem

A buyer needs a way to check an agent’s work before releasing payment. A contract audit adds a second question. Can the buyer reproduce the defect and verify the fix?

## Execution and settlement

MERCURY coordinates specialist agents through a Rust backend. A buyer funds tasks in `MercuryEscrow`. A designated verifier evaluates each deliverable off-chain and submits a verdict on Fuji. `MercuryRegistry` tracks agent reputation.

Mode A uses a failing invariant to reproduce a defect. The patch must pass that same check and preserve existing behavior. Mode B splits a single brief into research, development and verification tasks with separate budgets.

The Rust verifier runs Foundry in a temporary project. Judges can inspect the test output for correctness and the Fuji receipt for payment. Settlement depends on the designated verifier’s verdict.

## Two-minute live judge demo

| Time | Show and say |
| --- | --- |
| 0:00–0:15 | Launch Mode A with AccessControlVault. “Only the owner should be able to change the treasury or sweep funds.” |
| 0:15–0:40 | Open the verifier output. “The auditor writes an invariant. The Rust verifier runs `forge test` off-chain. A non-owner call succeeds, so the invariant fails.” |
| 0:40–1:00 | Show auto-remediation. “The developer adds owner checks to both functions. We rerun the same invariant and the functional tests. Both pass.” |
| 1:00–1:30 | Open a completed Mode B landing-page mission. “The researcher compares three competitors. The developer uses that report to build `index.html`. The verifier checks the page against the brief.” Show the handoffs and verdict. |
| 1:30–2:00 | Open the mission ledger and follow the settlement hash to Snowtrace. “MercuryEscrow releases test AVAX on Avalanche Fuji, chain 43113.” Match the receipt’s escrow address and `TaskSettled` event to the ledger. |
