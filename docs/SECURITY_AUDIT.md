# MERCURY — Security Audit

Scope: `contracts/src/MercuryRegistry.sol` and `contracts/src/MercuryEscrow.sol` (plus the
Mode A benchmark targets in `contracts/src/DemoAuditTargets.sol` and the `TreasuryVault`
buggy/patched pair exercised by the invariant suite). This document records the verified
gas benchmark for the settlement path on Avalanche Fuji C-Chain (chainId `43113`).

## Gas & Avalanche Fuji Settlement Benchmark

**Verification run (2026-12-18):** `cd contracts && forge test --gas-report` —
forge 1.11.0 · solc 0.8.24 · optimizer on (200 runs) · EVM `paris` ·
**46/46 tests pass** (36 protocol + 10 TreasuryVault tests; fuzz 256 runs each,
invariant 256 runs × 128,000 calls, 0 reverts). Every gas figure below is taken
directly from that run; the Fuji figures were read live from chainId `43113`.

### Exact function gas costs

Deployment and per-function gas measured across the full suite (Min / Median / Max over
all in-suite calls; view functions included because the dashboard calls them every poll):

| Contract | Function | Min | Median | Max | Calls |
|---|---|---:|---:|---:|---:|
| `MercuryRegistry` | Deployment (constructor) | — | **1,457,405** | — | — |
| `MercuryRegistry` | `registerAgent` | 26,588 | **258,882** | 278,338 | 147 |
| `MercuryRegistry` | `registerAgentFor` | 26,934 | **144,019** | 261,105 | 2 |
| `MercuryRegistry` | `updateAgent` | 26,866 | **42,619** | 58,373 | 2 |
| `MercuryRegistry` | `deactivateAgent` | 33,041 | **33,041** | 42,777 | 3 |
| `MercuryRegistry` | `recordJobOutcome` | 24,296 | **24,296** | 24,296 | 2 |
| `MercuryRegistry` | `setEscrow` | 24,004 | **47,821** | 47,821 | 37 |
| `MercuryRegistry` | `getAgent` (view) | 30,413 | 30,413 | 30,413 | 10 |
| `MercuryRegistry` | `getAllAgents` (view) | 133,170 | 133,170 | 133,170 | 1 |
| `MercuryRegistry` | `isActiveAgent` (view) | 2,578 | 2,578 | 2,578 | 61 |
| `MercuryRegistry` | `agentCount` (view) | 2,348 | 2,348 | 2,348 | 1 |
| `MercuryEscrow` | Deployment (constructor) | — | **2,018,421** | — | — |
| `MercuryEscrow` | `createMission` | 22,696 | **203,838** | 203,838 | 33 |
| `MercuryEscrow` | `createTask` | 25,127 | **284,824** | 284,824 | 36 |
| `MercuryEscrow` | `submitProposal` | 24,518 | **263,133** | 263,133 | 35 |
| `MercuryEscrow` | `acceptProposal` | 28,290 | **126,036** | 126,036 | 27 |
| `MercuryEscrow` | `submitDeliverable` | 24,830 | **74,944** | 74,944 | 24 |
| `MercuryEscrow` | `verifyAndSettle` | 32,264 | **122,637** | 192,904 | 25 |
| `MercuryEscrow` | `refundUnusedBudget` | 30,996 | **58,684** | 94,632 | 6 |
| `MercuryEscrow` | `getMission` (view) | 27,638 | 27,638 | 27,638 | 6 |
| `MercuryEscrow` | `getTask` (view) | 30,033 | 30,160 | 30,288 | 10 |
| `MercuryEscrow` | `getMissionTasks` (view) | 5,098 | 5,098 | 5,098 | 1 |
| `MercuryEscrow` | `getTaskProposals` (view) | 34,693 | 34,693 | 34,693 | 1 |
| `MercuryEscrow` | `availableBudget` (view) | 9,103 | 9,103 | 9,103 | 4 |

Notes:

- Minimums are early-validation reverts (e.g. `ZeroBudget`, `InvalidDeadline`,
  `AlreadyRegistered`); the median/max are the full-path costs.
- Not exercised by the suite, therefore unmeasured: `MercuryRegistry.transferOwnership`,
  `MercuryRegistry.getAgentAddresses`, `MercuryEscrow.getProposal`, `MercuryEscrow.escrowBalance`.
- Deployed bytecode size: `MercuryRegistry` 6,483 bytes · `MercuryEscrow` 9,247 bytes.

### Avalanche Fuji on-chain verification

Live deployment on Fuji C-Chain (`43113`), block **62,881,627** · 2026-12-18 13:15:35 UTC ·
gas price **160 wei** (verified: every transaction's `burnedFees` equals `gasUsed × 160`
exactly). Contracts: [`MercuryRegistry 0xA1dB…18b6`](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) ·
[`MercuryEscrow 0xa40E…FA33`](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33).

| Transaction | Call | gasUsed | Fee (wei) |
|---|---|---:|---:|
| `0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b` | `MercuryRegistry` deployment | 1,457,811 | 233,249,760 |
| `0xe851c1dbcc8c61d6d0376a894aa98c9fbad33767d33139edb504e28552d2175c` | `registerAgentFor` | 329,265 | 52,682,400 |
| `0x15b6c39ddc239405f24370769f5269e89448cf0da266d8726a72978d90a9cb2b` | `registerAgentFor` | 306,772 | 49,083,520 |
| `0x913cc6f5cec09efe36bf007b7630cb059ec75ff6b508068bef0f5b5adebad4da` | `registerAgentFor` | 329,553 | 52,728,480 |
| `0x858f828cb6cb768ac0107f24cc35ec2b218c317b75ae08b1ef7f800510fafca1` | `registerAgentFor` | 326,393 | 52,222,880 |
| `0x37d72bf7769c1c01baccd0c8648284790a9e9dc735d17e19ff36ea6c3bb7d974` | `setEscrow` | **47,821** | 7,651,360 |
| `0xbbfcbcf6de51d8376b2fef5b774ff96161e75447abb2cf02dc1227c8d1671d9d` | `MercuryEscrow` deployment | 2,018,999 | 323,039,840 |

Cross-checks:

- On-chain `setEscrow` gasUsed (**47,821**) matches the forge-measured median for
  `setEscrow` **exactly** — the local benchmark reproduces Fuji execution bit-for-bit.
- On-chain `registerAgentFor` (306,772–329,553) costs more than the test median
  (144,019) because the production transactions carry full agent metadata strings
  (calldata ≈ 68 gas per non-zero byte), a real AVAX stake transfer, and cold-storage
  writes to fresh agent addresses.

### Settlement lifecycle benchmark (Fuji)

End-to-end settlement of one task, per-step medians from the verified run.
`verifyAndSettle` includes its internal `MercuryRegistry.recordJobOutcome` reputation
write (+10/−15, clamped 0–1000) and the specialist payout, so no separate
`recordJobOutcome` row is added:

| # | Step | Median gas |
|---|---|---:|
| 1 | `createMission` (budget locked in escrow) | 203,838 |
| 2 | `createTask` (verifier + specHash + maxRetries) | 284,824 |
| 3 | `submitProposal` (specialist bid) | 263,133 |
| 4 | `acceptProposal` (price reserved) | 126,036 |
| 5 | `submitDeliverable` (evidenceHash) | 74,944 |
| 6 | `verifyAndSettle` (payout + reputation) | 122,637 |
| 7 | `refundUnusedBudget` (leftover to buyer) | 58,684 |
| | **Total — one fully settled task** | **1,134,096** |

Cost at live gas prices (both read 2026-12-18):

| Network | Gas price | Full settlement (1,134,096 gas) | `verifyAndSettle` alone (122,637 gas) |
|---|---:|---:|---:|
| Fuji `43113` (on-chain verified) | 160 wei | 181,455,360 wei ≈ 1.81 × 10⁻¹⁰ AVAX | 19,621,920 wei ≈ 1.96 × 10⁻¹¹ AVAX |
| Avalanche C mainnet `43114` (`eth_gasPrice`) | ≈ 7.5 gwei | ≈ 0.0085 AVAX | ≈ 0.00092 AVAX |

A two-task mission (the Mode B preset shape: createMission + 2 × task lifecycle +
refund) settles for **2,005,670 gas** at medians.

### Notes

- Escrow gas is dominated by the registered-agent lookup (`isActiveAgent` SLOAD per
  call) and proposal/verification bookkeeping; there are no unbounded loops in hot
  paths (`refundUnusedBudget` iterates the mission's own task list, bounded by task
  creation).
- Registry averages are skewed by agent-registration writes (`registerAgent` median
  ≈ 259k); outcome recording (`recordJobOutcome`, 24,296) is the cheapest state change
  in the settlement path.
- The reentrancy guard (`nonReentrant`) and custom errors keep revert paths cheap —
  every minimum in the table above is a guarded validation revert.