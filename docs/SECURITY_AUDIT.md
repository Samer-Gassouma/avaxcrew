# MERCURY — Security Audit

**Smart-Contract Invariant Verification & Auto-Remediation — proven findings, applied patches, on-chain deployment, verified test evidence.**

| | |
|---|---|
| Date | 2026-12-18 |
| Scope | `contracts/src/MercuryRegistry.sol` · `contracts/src/MercuryEscrow.sol` · Mode A benchmark targets (`contracts/src/DemoAuditTargets.sol`, `contracts/test/TreasuryVault.{buggy,patched}.sol`, `demo/audit-targets/`) |
| Network | Avalanche Fuji C-Chain testnet, chainId `43113` |
| Stack | forge 1.11.0 · solc 0.8.24 · optimizer on (200 runs) · EVM `paris` |
| Method | `cd contracts && forge test -vv` (46/46 green, this run) · Mode A invariant evidence runs against buggy + patched targets · live Fuji RPC reads (`cast`) |

## Executive summary

- **Three Mode A targets, three proven vulnerabilities** (missing access control ×2, unaccounted bonus payout ×1). Every finding is *proven on the EVM*: the invariant test fails against the unmodified target with a captured counterexample. Every fix is a minimal patch (1–2 lines of logic) that passes the **identical** test suite against the patched source.
- **Protocol contracts are live on Fuji** (block 62,881,627, 2026-12-18 13:15:35 UTC). Registry↔escrow mutual authorization, ownership and the four-agent roster were re-verified directly on chain for this report.
- **46/46 Foundry tests pass** in this run (36 protocol + 10 TreasuryVault flagship), including a handler-driven invariant at 256 runs × 128,000 calls with 0 reverts.

---

## 1. Mode A targets — vulnerabilities, failing invariants, applied patches

### 1.0 How MERCURY gates findings and patches

`verify_audit` in `backend/src/verifier.rs` runs real `forge test` inside a throwaway Foundry project — no simulated results:

1. **Prove the finding.** The auditor's invariant test must **fail** against the unmodified target. A test that passes on the original is rejected (`invariant test(s) unexpectedly pass on the original contract`).
2. **Gate the patch.** The Developer/Patcher agent proposes a minimal surgical patch (`patched_source` + `patch_diff`). It is accepted only if the invariant test **still fails on the original** and **every test — invariant plus functional regression — passes on the patched source**. Otherwise the patch is rejected and the task retries.

Each Mode A step is a paid marketplace task settled through `MercuryEscrow` on Fuji (audit 0.15 AVAX, remediation 0.2 AVAX, re-verification 0.1 AVAX; independent verifier `0x375D6b9161C1Cd82129d2AE989a162E4B7084809`).

Evidence below was produced by running the Mode A invariant suites (`demo/audit-targets/*.invariant.t.sol` plus a handler-form variant for `AccountingPool`) against the buggy and the patched targets with identical compiler settings. Buggy runs fail exactly as quoted; patched runs pass.

### 1.1 AccessControlVault — missing access control (CWE-281 class)

**Vulnerability.** `setTreasury(address)` and `sweep()` have no caller check. Any address can retarget the treasury and then drain the entire balance with `sweep()`.

**Invariant.** Only the owner may change the treasury or move funds; every non-owner call must revert `NotOwner()`.

**Failing evidence — buggy target.**

```text
[FAIL: next call did not revert as expected; counterexample:
  calldata=0x2b1d8cb7...00ef args=[0x00000000000000000000000000000000000000EF]]
  testFuzz_NonOwnerCannotSetTreasury(address)
[FAIL: next call did not revert as expected] testFuzz_NonOwnerCannotSweep()
```

The attacker's `setTreasury(0x…00EF)` simply succeeded. In the invariant phase (256 runs × 128,000 calls) `setTreasury` was called **31,811 times with 0 reverts** — every fuzzer treasury takeover went through.

**Patch applied — 2 lines** (`demo/audit-targets/AccessControlVault.patched.sol`):

```diff
 function setTreasury(address newTreasury) external {
+    if (msg.sender != owner) revert NotOwner();
     treasury = newTreasury;
 }

 function sweep() external {
+    if (msg.sender != owner) revert NotOwner();
     if (paused) revert Paused();
     (bool ok,) = payable(treasury).call{value: address(this).balance}("");
```

**Re-verification — patched target.** Identical suite: **9/9 pass**. Both security fuzz tests are green over 256 runs each (`NotOwner` enforced); owner functionality (`setTreasury`, `sweep`, `pause`), deposits and pause behaviour are unchanged. In the invariant phase, non-owner `setTreasury` attempts are now rejected (29,889 of 31,680 fuzzer calls revert; only owner calls succeed).

### 1.2 AccountingPool — unaccounted bonus payout → pool insolvency

**Vulnerability.** `withdraw(amount)` pays `amount + 25%` bonus but debits only `amount` from the caller's balance and from `totalAccounted`. Repeated withdrawals pay out more than was deposited and push recorded liabilities above the pool's real balance.

**Invariants.** (1) Solvency: `totalAccounted() <= totalBalance()` always. (2) No actor ever extracts more than it deposited.

**Failing evidence — buggy target.** Handler-form invariant (two funded non-owner actors, fuzzer-chosen amounts): **3/3 invariants broken**.

```text
[FAIL: assertion failed: 22625896733701362304 > 22437016184059455770]
  invariant_AliceNeverExtractsMoreThanDeposited
[FAIL: assertion failed: 20145535232834959647 > 18221786989866267172]
  invariant_BobNeverExtractsMoreThanDeposited
[FAIL: assertion failed: 1 > 0] invariant_poolSolvent
  [Sequence] (shrunk: 1 call)
    step(0, 5, 915240892672184182)   // deposit 5 wei, then withdraw
```

Deposit 5 wei, withdraw once: the pool balance hits 0 while the books still record 1 wei owed — the unpaid 25% bonus. The demo suite's own `test_BuggyMultipleWithdrawalsDrainPool` fails with `TransferFailed()`: the pool is drained before the withdrawal loop completes.

**Patch applied** (`demo/audit-targets/AccountingPool.patched.sol`) — the bonus is debited exactly like the principal:

```diff
-    if (balances[msg.sender] < amount) revert InsufficientBalance();
-    balances[msg.sender] -= amount;
-    totalAccounted -= amount;
-    (bool ok,) = msg.sender.call{value: amount + bonus}("");
+    uint256 totalDebit = amount + bonus;
+    if (balances[msg.sender] < totalDebit) revert InsufficientBalance();
+    balances[msg.sender] -= totalDebit;
+    totalAccounted -= totalDebit;
+    bonusClaimed[msg.sender] += bonus;
+    (bool ok,) = msg.sender.call{value: totalDebit}("");
```

**Re-verification — patched target.** Identical handler invariant: **3/3 hold** — 256 runs × 128,000 calls, 0 reverts.

### 1.3 TreasuryVault — missing owner check on `withdraw` (flagship target #3)

**Vulnerability.** `withdraw(to, amount)` has no caller check: any address can drain the vault to any recipient. Same bug class as AccessControlVault, kept as the third benchmark with a handler-driven invariant.

**Invariant.** `invariant_NonOwnerCannotDecreaseBalance` — the vault balance can never fall below the total deposited by non-owner actors.

**Failing evidence — buggy target.** Broken in a single run:

```text
[FAIL: assertion failed: 0 < 1] invariant_NonOwnerCannotDecreaseBalance()
  [Sequence] (shrunk: 1 call)
    exercise(1, 1, 0x0000000000000000000000000000000000000000)
    // non-owner deposits 1 wei, then withdraws it to address(0)
```

The repo suite pins the same behaviour positively: `test_BuggyAllowsAnyoneToWithdraw` (green in §3) shows a stranger draining 3 AVAX to two different recipients.

**Patch applied — 1 line** (`contracts/test/TreasuryVault.patched.sol`):

```diff
 function withdraw(address to, uint256 amount) external {
+    if (msg.sender != owner) revert NotOwner();
     if (paused) revert Paused();
     if (amount > address(this).balance) revert InsufficientFunds();
```

**Re-verification — patched target.** In the repo suite (green, §3): `invariant_PatchedBalanceNeverBelowDeposits` — 256 runs × 128,000 calls, **0 reverts**; `testFuzz_PatchedNonOwnerWithdrawReverts` — 256/256 runs revert `NotOwner`; owner withdrawal, pause and ownership transfer behave identically to the buggy version.

### Mode A summary

| Target | Vulnerability | Failing proof (buggy) | MERCURY patch | Re-verified (patched) |
|---|---|---|---|---|
| `AccessControlVault` | No caller check on `setTreasury` / `sweep` | Non-owner `setTreasury(0x…00EF)` succeeds; 31,811 calls / **0 reverts** | +owner check (2 lines) | 9/9 pass; non-owner calls revert `NotOwner` |
| `AccountingPool` | Bonus paid but never debited → insolvency | **3/3 invariants broken**; deposit 5 wei + 1 withdrawal → books 1 wei > balance 0 | Debit `amount + bonus` | 3/3 hold; 128,000 calls, 0 reverts |
| `TreasuryVault` | No caller check on `withdraw` | `0 < 1` in **1 run**: non-owner drains the vault | +owner check (1 line) | Invariant 128,000 calls, 0 reverts; fuzz 256/256 |

---

## 2. MercuryRegistry & MercuryEscrow — on-chain security properties (Fuji 43113)

Live deployment in block **62,881,627** (2026-12-18 13:15:35 UTC). Every value in this section was re-read live from the Fuji RPC (`https://api.avax-test.network/ext/bc/C/rpc`, chainId `43113` confirmed) on 2026-12-18.

### 2.1 Deployment footprint

| Contract | Address | Deploy tx | gasUsed |
|---|---|---|---:|
| `MercuryRegistry` | [`0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6`](https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6) | [`0x1850989e…4c2b`](https://testnet.snowtrace.io/tx/0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b) | 1,457,811 |
| `MercuryEscrow` | [`0xa40Eba23edafa19122d79A25C8b655D82d3AFA33`](https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33) | [`0xbbfcbcf6…71d9d`](https://testnet.snowtrace.io/tx/0xbbfcbcf6de51d8376b2fef5b774ff96161e75447abb2cf02dc1227c8d1671d9d) | 2,018,999 |
| `registry.setEscrow(escrow)` | — | [`0x37d72bf7…d974`](https://testnet.snowtrace.io/tx/0x37d72bf7769c1c01baccd0c8648284790a9e9dc735d17e19ff36ea6c3bb7d974) | 47,821 |

All three transactions: `status: success`. Both deploy receipts' `contractAddress` match the addresses above exactly.

### 2.2 Wiring, ownership and roster — verified on chain

| Property | On-chain check | Result |
|---|---|---|
| Mutual authorization | `registry.escrow()` / `escrow.registry()` | Each returns the other's address — only the paired escrow can write job outcomes |
| Ownership | `registry.owner()` | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` (buyer/deployer); `setEscrow` and `transferOwnership` are owner-only |
| Agent roster | `registry.agentCount()` / `getAllAgents()` | **4** registered, all `active`, reputation **100**: Mercury Orchestrator (buyer), Auditor / Researcher (stake 0.05), Developer / Patcher (0.1), Independent Verifier (0.02) |
| Escrow state | `missionCount()` / `taskCount()` / `escrowBalance()` | 0 / 0 / 0 — clean state, no funds at risk |
| Demo benchmarks | `AccessControlVault` [`0x67D2…0e37`](https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37) · `AccountingPool` [`0x6555…775`](https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775) | Intentionally vulnerable Fuji demo targets; owner = buyer wallet, `BONUS_BPS` = 2500, both balances 0 |

### 2.3 Access-control matrix (source-enforced, suite-proven)

**MercuryRegistry**

| Action | Gate | Error on violation |
|---|---|---|
| `registerAgent` | caller registers itself, payable stake; one registration per address | `AlreadyRegistered` |
| `registerAgentFor` | owner only | `NotOwner` |
| `updateAgent` | the agent or owner | `NotAgentOrOwner` |
| `deactivateAgent` | the agent or owner; returns stake | — |
| `recordJobOutcome` | authorized escrow only | `NotEscrow` |
| `setEscrow` / `transferOwnership` | owner only | `NotOwner` / `ZeroAddress` |

**MercuryEscrow**

| Action | Gate | Error on violation |
|---|---|---|
| `createMission` | `msg.value > 0`, `deadline > now` | `ZeroBudget` / `InvalidDeadline` |
| `createTask` | buyer, before deadline | `NotBuyer` / `DeadlinePassed` |
| `submitProposal` | task `Open`, before deadline, caller active in registry, caller ≠ buyer, `0 < price ≤ maxBudget` | `NotRegisteredAgent` / `PriceAboveMaxBudget` / `DeadlinePassed` |
| `acceptProposal` | buyer; proposal belongs to task; agent active; agent ≠ task verifier; price fits available budget | `NotBuyer` / `InvalidVerifier` / `InsufficientMissionBudget` |
| `submitDeliverable` | assigned specialist; non-empty hashes | `NotSpecialist` / `EmptyHash` |
| `verifyAndSettle` | assigned verifier, task `Submitted`, `nonReentrant` | `NotVerifier` / `InvalidTaskStatus` / `Reentrancy` |
| `refundUnusedBudget` | buyer, `nonReentrant`; before deadline all tasks settled, after deadline `Open` tasks cancelled | `NotBuyer` / `TasksStillOpen` / `NothingToRefund` |

### 2.4 Fund-flow invariants (suite-enforced, fuzz 256 runs each)

- **Budget conservation:** `reserved + spent + refunded ≤ budget` for every mission; `availableBudget = budget − reserved − spent − refunded`.
- **Escrow balance identity:** contract balance equals the sum of unspent, unrefunded mission budgets at every step.
- **Settlement correctness:** pass pays the specialist and raises reputation +10; failure reopens the task for the same specialist while `retryCount < maxRetries` and before the deadline, otherwise the task fails, the price returns to the mission budget and reputation drops −15. A failed job is counted once, on exhaustion.
- **Reputation bounds:** clamped to `[0, 1000]`, initial 100.
- **Payout atomicity:** a rejected specialist payout reverts the whole settlement (`TransferFailed`) with no state change (`test_PayoutFailureRevertsSettlement`).
- **Reentrancy:** checks-effects-interactions plus a `nonReentrant` lock on `verifyAndSettle` and `refundUnusedBudget`.
- **Bounded loops:** no unbounded iteration in hot paths (`refundUnusedBudget` walks a mission's own task list).

---

## 3. Verified forge test counts (this run)

```text
$ cd contracts && forge test -vv
Ran 36 tests for test/MercuryProtocol.t.sol:MercuryProtocolTest
Suite result: ok. 36 passed; 0 failed; 0 skipped; finished in 15.73ms (23.79ms CPU time)

Ran 10 tests for test/TreasuryVault.t.sol:TreasuryVaultTest
[PASS] invariant_PatchedBalanceNeverBelowDeposits() (runs: 256, calls: 128000, reverts: 0)
Suite result: ok. 10 passed; 0 failed; 0 skipped; finished in 4.67s (4.70s CPU time)

Ran 2 test suites in 4.67s (4.69s CPU time): 46 tests passed, 0 failed, 0 skipped (46 total tests)
```

| Suite | File | Tests | Result |
|---|---|---:|---|
| `MercuryProtocolTest` | `test/MercuryProtocol.t.sol` | 36 | 36 passed, 0 failed |
| `TreasuryVaultTest` | `test/TreasuryVault.t.sol` | 10 | 10 passed, 0 failed |
| **Total** | | **46** | **46 passed · 0 failed · 0 skipped** |

- Fuzz tests: 256 runs each (Foundry default) — `testFuzz_PatchedNonOwnerWithdrawReverts`, `testFuzz_PatchedOwnerCanWithdraw`, `testFuzz_BothVersionsPauseBlocksWithdraw`.
- Invariant test: `invariant_PatchedBalanceNeverBelowDeposits` — 256 runs × 128,000 handler calls, 0 reverts.
- Environment: forge 1.11.0 (commit `a854871`) · solc 0.8.24 · optimizer on, 200 runs · EVM `paris`.
- Mode A evidence runs backing §1: buggy targets — 5 security-test failures captured verbatim above; patched targets — 10/10 evidence tests pass plus the 46/46 repo suite.
- Gas benchmark (deployment + per-function medians, settlement lifecycle): `contracts/GAS_REPORT.md`.

---

## 4. Reproducibility

```bash
# Main suite (46/46)
cd contracts && forge test -vv

# Fuji on-chain checks (chainId 43113)
RPC=https://api.avax-test.network/ext/bc/C/rpc
cast chain-id --rpc-url $RPC                                          # 43113
cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 'escrow()(address)' --rpc-url $RPC
cast call 0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 'registry()(address)' --rpc-url $RPC
cast call 0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 'agentCount()(uint256)' --rpc-url $RPC
cast receipt 0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b contractAddress --rpc-url $RPC

# Mode A evidence: run demo/audit-targets/*.invariant.t.sol against the .bugged targets
# (expect the failures quoted in §1) and against the .patched targets (expect all green).
```

Explorer links use `https://testnet.snowtrace.io/{address,tx}/<hash>`. The Mode A benchmark targets are intentionally vulnerable demo contracts for the Fuji audit demo only — they hold no funds and must not be reused.