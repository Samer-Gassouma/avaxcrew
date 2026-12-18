// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// INVARIANT TEST - TreasuryVault  (flagship audit target #3)
// Handler-based invariant: the vault balance can never drop below the total
// amount deposited by non-owner actors.
//   * On the BUGGY contract the invariant FAILS: a non-owner can drain funds
//     with withdraw(), which proves the missing owner check on the EVM.
//   * On the PATCHED contract the invariant PASSES: every non-owner
//     withdraw() reverts with NotOwner.
// The functional tests below pass on both versions.
// ---------------------------------------------------------------------------

import {Test} from "forge-std/Test.sol"; // Test inherits StdInvariant in this forge-std
import {TreasuryVault} from "./TreasuryVault.buggy.sol";

/// @dev Non-owner actor that the fuzzer drives against the vault.
contract TreasuryVaultHandler {
    TreasuryVault public vault;
    uint256 public totalDeposited;

    constructor(TreasuryVault v) {
        vault = v;
    }

    function exercise(uint256 depositAmount, uint256 withdrawAmount, address to) external {
        depositAmount = _bounded(depositAmount, address(this).balance);
        if (depositAmount > 0) {
            try vault.deposit{value: depositAmount}() {
                totalDeposited += depositAmount;
            } catch {}
        }
        withdrawAmount = _bounded(withdrawAmount, vault.totalBalance());
        // Non-owner attempt: reverts with NotOwner on the patched contract,
        // silently succeeds on the buggy contract (the finding).
        try vault.withdraw(to, withdrawAmount) {} catch {}
    }

    function attemptPause() external {
        try vault.pause() {} catch {}
    }

    function _bounded(uint256 x, uint256 max) internal pure returns (uint256) {
        if (max == 0) return 0;
        return x % (max + 1);
    }

    receive() external payable {}
}

contract TreasuryVaultInvariantTest is Test {
    TreasuryVault vault;
    TreasuryVaultHandler handler;

    function setUp() public {
        vault = new TreasuryVault(); // owner == this test contract
        handler = new TreasuryVaultHandler(vault);
        vm.deal(address(handler), 100 ether);
        targetContract(address(handler));
    }

    /// @notice Non-owner actors can only ever increase the vault balance.
    function invariant_NonOwnerCannotDecreaseBalance() public view {
        assertGe(vault.totalBalance(), handler.totalDeposited());
    }

    // ------------------ functional tests (pass on buggy AND patched) ------

    function test_DepositWorks() public {
        vault.deposit{value: 1 ether}();
        assertEq(vault.totalBalance(), 1 ether);
    }

    function test_OwnerCanWithdraw() public {
        vault.deposit{value: 2 ether}();
        address recipient = makeAddr("recipient");
        vault.withdraw(recipient, 1 ether);
        assertEq(vault.totalBalance(), 1 ether);
        assertEq(recipient.balance, 1 ether);
    }

    function test_WithdrawRevertsWhenInsufficient() public {
        vault.deposit{value: 1 ether}();
        vm.expectRevert(TreasuryVault.InsufficientFunds.selector);
        vault.withdraw(makeAddr("recipient"), 2 ether);
    }

    function test_WithdrawRevertsWhenPaused() public {
        vault.pause();
        vm.expectRevert(TreasuryVault.Paused.selector);
        vault.withdraw(makeAddr("recipient"), 1);
    }

    function test_PauseOwnerOnly() public {
        address stranger = makeAddr("stranger");
        vm.prank(stranger);
        vm.expectRevert(TreasuryVault.NotOwner.selector);
        vault.pause();

        vault.pause();
        assertTrue(vault.paused());
    }

    function test_TransferOwnershipOwnerOnly() public {
        address stranger = makeAddr("stranger");
        vm.prank(stranger);
        vm.expectRevert(TreasuryVault.NotOwner.selector);
        vault.transferOwnership(stranger);

        address nextOwner = makeAddr("nextOwner");
        vault.transferOwnership(nextOwner);
        assertEq(vault.owner(), nextOwner);
    }
}
