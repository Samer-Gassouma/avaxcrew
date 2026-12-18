# MERCURY — Foundry Gas Report (`contracts/`)

Snapshot captured with:

```bash
cd contracts && forge test -vv --gas-report
```

Environment: forge 1.11.0 · solc 0.8.24 · optimizer on (200 runs) · EVM `paris`.
Result: **46/46 tests pass** (36 protocol + 10 TreasuryVault flagship tests; fuzz 256 runs each, invariant 256 runs × 128,000 calls, 0 reverts).

## Deployments

| Contract | Deployment gas | Size (bytes) |
| --- | --- | --- |
| `MercuryEscrow` | 2,018,421 | 9,247 |
| `MercuryRegistry` | 1,457,405 | 6,483 |
| `AccountingPool` (buggy) | 325,078 | 1,206 |
| `TreasuryVaultPatched` | 285,489 | 1,022 |
| `TreasuryVault` (buggy) | 276,207 | 979 |
| `AccessControlVault` (buggy) | 267,109 | 847 |

## Key functions (median gas)

| Contract | Function | Median |
| --- | --- | --- |
| `MercuryEscrow` | `createTask` | 284,824 |
| | `submitProposal` | 263,133 |
| | `createMission` | 203,838 |
| | `acceptProposal` | 126,036 |
| | `verifyAndSettle` | 122,637 |
| | `submitDeliverable` | 74,944 |
| | `refundUnusedBudget` | 58,684 |
| `MercuryRegistry` | `registerAgent` | 258,882 |
| | `updateAgent` | 42,619 |
| | `deactivateAgent` | 33,041 |
| `AccountingPool` | `deposit` | 59,339 |
| | `withdraw` | 41,301 |
| `AccessControlVault` | `sweep` | 30,390 |
| | `setTreasury` | 26,822 |
| `TreasuryVault` | `withdraw` (buggy, non-owner drain) | 24,205 |
| | `withdraw` (patched, non-owner → `NotOwner`) | 24,154 |
| | `deposit` | 23,349 |
| | `transferOwnership` | 23,959 |

## Notes

- **Surgical fix cost (TreasuryVault)**: adding the single `if (msg.sender != owner) revert NotOwner();` line costs +9,282 deployment gas (+43 bytes) and no meaningful runtime overhead — a non-owner `withdraw` now reverts at the check (~24.2k) instead of executing the transfer (~58.6k).
- Escrow gas is dominated by the registered-agent lookup (`isActiveAgent` SLOAD per call) and proposal/verification bookkeeping; no unbounded loops in hot paths. Registry averages are skewed by agent-registration writes (`registerAgent` ~259k).
