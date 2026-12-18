# Audit Finding: AccessControlVault - Missing Access Control

## Summary
**Severity**: Critical  
**Contract**: AccessControlVault  
**Functions Affected**: `setTreasury(address)`, `sweep()`  
**Invariant Violated**: "Only the owner may change the treasury or sweep funds."

## Description
The `AccessControlVault` contract implements an owner-managed treasury pattern where only the contract owner should be able to:
1. Change the treasury address via `setTreasury(address)`
2. Sweep all funds to the treasury via `sweep()`

However, both functions lack the `onlyOwner` access control check. Any external caller can:
- Redirect the treasury to an arbitrary address (`setTreasury`)
- Drain all contract funds to the current treasury (`sweep`)

## Proof of Concept (Foundry Invariant Test)
The following invariant test **fails** on the buggy contract, proving the vulnerability on the EVM:

```solidity
function testFuzz_NonOwnerCannotSetTreasury(address newTreasury) public {
    vm.assume(newTreasury != address(0));
    vm.prank(attacker);
    vm.expectRevert(AccessControlVault.NotOwner.selector);
    target.setTreasury(newTreasury);  // SUCCEEDS on buggy version - BUG PROVEN
}

function testFuzz_NonOwnerCannotSweep() public {
    vm.deal(address(target), 1 ether);
    vm.prank(attacker);
    vm.expectRevert(AccessControlVault.NotOwner.selector);
    target.sweep();  // SUCCEEDS on buggy version - BUG PROVEN
}
```

**Test Result on Buggy Contract**: ❌ FAILS (revert not triggered)  
**Test Result on Patched Contract**: ✅ PASSES

## Impact
- **Fund Theft**: Any attacker can call `sweep()` to drain the entire contract balance to the treasury (which they can first set to their own address via `setTreasury`).
- **Treasury Hijacking**: Attacker can call `setTreasury(attacker)` then `sweep()` to steal all funds in a single transaction.
- **No Recovery**: Once funds are swept, there is no mechanism to recover them.

## Remediation
Add `onlyOwner` modifier (or equivalent `if (msg.sender != owner) revert NotOwner();` check) to both functions:

```solidity
// FIXED: setTreasury
function setTreasury(address newTreasury) external {
    if (msg.sender != owner) revert NotOwner();
    treasury = newTreasury;
}

// FIXED: sweep
function sweep() external {
    if (msg.sender != owner) revert NotOwner();
    if (paused) revert Paused();
    (bool ok,) = payable(treasury).call{value: address(this).balance}("");
    if (!ok) revert TransferFailed();
}
```

## Verification
After applying the patch, the same invariant tests **pass**, and all functional tests pass:
- ✅ `test_OwnerCanSetTreasury`
- ✅ `test_OwnerCanSweep`
- ✅ `test_PauseOwnerOnly`
- ✅ `test_DepositWorks`
- ✅ `test_DepositRevertsWhenPaused`
- ✅ `test_TotalBalance`

## Evidence Hashes
- **Deliverable Hash**: `keccak256("Audit Finding: AccessControlVault - Missing Access Control...")`
- **Evidence Hash**: `keccak256("Foundry test output showing invariant failure on buggy contract...")`
- **Verification Hash**: `keccak256("Verification report: patched contract passes all invariant and functional tests")`

## Onchain Settlement
- **Task**: Audit AccessControlVault
- **Specialist**: Auditor / Researcher (0x593E9e246277a413CaD5A1fc4cD87391604461aB)
- **Verifier**: Independent Verifier (0x375D6b9161C1Cd82129d2AE989a162E4B7084809)
- **Result**: PASSED - Finding proven on EVM
- **Payment**: 0.15 AVAX released from escrow
- **Reputation**: +10 (100 → 110)