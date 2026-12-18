// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// FUZZ + INVARIANT TESTS - TreasuryVault  (flagship audit target #3)
// The buggy version must expose the known issue (anyone can withdraw); the
// patched version must close it with a single owner check. Everything here
// passes so `forge test` stays green: the bug is proven by
// test_BuggyAllowsAnyoneToWithdraw, and the fix is held by the fuzz tests and
// the handler-based invariant on the patched contract.
// ---------------------------------------------------------------------------

import {Test} from "forge-std/Test.sol"; // Test inherits StdInvariant in this forge-std
import {TreasuryVault} from "./TreasuryVault.buggy.sol";
import {TreasuryVaultPatched} from "./TreasuryVault.patched.sol";

/// @dev Non-owner actor that the fuzzer drives against the patched vault.
contract TreasuryVaultPatchedHandler {
    TreasuryVaultPatched public vault;
    uint256 public totalDeposited;

    constructor(TreasuryVaultPatched v) {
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
        // Non-owner attempt: must revert NotOwner on the patched contract.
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

contract TreasuryVaultTest is Test {
    TreasuryVault buggy;
    TreasuryVaultPatched patched;
    TreasuryVaultPatchedHandler handler;

    address stranger = makeAddr("stranger");
    address treasury = makeAddr("treasury");

    function setUp() public {
        buggy = new TreasuryVault(); // owner == this test contract
        patched = new TreasuryVaultPatched(); // owner == this test contract
        handler = new TreasuryVaultPatchedHandler(patched);
        vm.deal(address(handler), 100 ether);
        vm.deal(address(this), 20 ether);
        targetContract(address(handler));
    }

    // ------------------------------------------------------------ invariant

    /// @notice Non-owner actors can only ever increase the patched vault balance.
    function invariant_PatchedBalanceNeverBelowDeposits() public view {
        assertGe(patched.totalBalance(), handler.totalDeposited());
    }

    // ------------------------------------------------- known issue (buggy)

    function test_BuggyAllowsAnyoneToWithdraw() public {
        buggy.deposit{value: 3 ether}();
        assertEq(buggy.totalBalance(), 3 ether);

        uint256 strangerBefore = stranger.balance;
        vm.prank(stranger);
        buggy.withdraw(stranger, 2 ether);
        assertEq(stranger.balance, strangerBefore + 2 ether);
        assertEq(buggy.totalBalance(), 1 ether);

        // Anyone can also redirect funds anywhere.
        uint256 treasuryBefore = treasury.balance;
        vm.prank(stranger);
        buggy.withdraw(treasury, 1 ether);
        assertEq(treasury.balance, treasuryBefore + 1 ether);
        assertEq(buggy.totalBalance(), 0);
    }

    // ------------------------------------------------- fuzz (patched fix)

    function testFuzz_PatchedNonOwnerWithdrawReverts(address caller, address to, uint256 amount) public {
        vm.assume(caller != address(this));
        patched.deposit{value: 3 ether}();
        amount = bound(amount, 0, patched.totalBalance());

        vm.prank(caller);
        vm.expectRevert(TreasuryVaultPatched.NotOwner.selector);
        patched.withdraw(to, amount);
    }

    function testFuzz_PatchedOwnerCanWithdraw(address to, uint256 amount) public {
        vm.assume(to.code.length == 0);
        patched.deposit{value: 3 ether}();
        amount = bound(amount, 0, 3 ether);

        patched.withdraw(to, amount);
        assertEq(patched.totalBalance(), 3 ether - amount);
    }

    function testFuzz_BothVersionsPauseBlocksWithdraw(address caller, uint256 amount) public {
        buggy.pause();
        patched.pause();
        amount = bound(amount, 0, 1 ether);

        vm.prank(caller);
        vm.expectRevert(TreasuryVault.Paused.selector);
        buggy.withdraw(caller, amount);

        vm.expectRevert(TreasuryVaultPatched.Paused.selector);
        patched.withdraw(address(this), amount);
    }

    // ------------------------------------------------ shared behavior

    function test_DepositWorksOnBoth() public {
        buggy.deposit{value: 1 ether}();
        patched.deposit{value: 1 ether}();
        assertEq(buggy.totalBalance(), 1 ether);
        assertEq(patched.totalBalance(), 1 ether);
    }

    function test_OwnerWithdrawWorksOnBoth() public {
        buggy.deposit{value: 2 ether}();
        patched.deposit{value: 2 ether}();
        buggy.withdraw(treasury, 1 ether);
        patched.withdraw(treasury, 1 ether);
        assertEq(buggy.totalBalance(), 1 ether);
        assertEq(patched.totalBalance(), 1 ether);
        assertEq(treasury.balance, 2 ether);
    }

    function test_PauseOwnerOnlyOnBoth() public {
        vm.prank(stranger);
        vm.expectRevert(TreasuryVault.NotOwner.selector);
        buggy.pause();

        vm.prank(stranger);
        vm.expectRevert(TreasuryVaultPatched.NotOwner.selector);
        patched.pause();

        buggy.pause();
        patched.pause();
        assertTrue(buggy.paused());
        assertTrue(patched.paused());
    }

    function test_TransferOwnershipOwnerOnlyOnBoth() public {
        vm.prank(stranger);
        vm.expectRevert(TreasuryVault.NotOwner.selector);
        buggy.transferOwnership(stranger);

        vm.prank(stranger);
        vm.expectRevert(TreasuryVaultPatched.NotOwner.selector);
        patched.transferOwnership(stranger);

        vm.expectRevert(TreasuryVault.ZeroAddress.selector);
        buggy.transferOwnership(address(0));

        vm.expectRevert(TreasuryVaultPatched.ZeroAddress.selector);
        patched.transferOwnership(address(0));

        buggy.transferOwnership(treasury);
        patched.transferOwnership(treasury);
        assertEq(buggy.owner(), treasury);
        assertEq(patched.owner(), treasury);
    }

    function test_WithdrawInsufficientFundsRevertsOnBoth() public {
        vm.expectRevert(TreasuryVault.InsufficientFunds.selector);
        buggy.withdraw(stranger, 1);

        vm.expectRevert(TreasuryVaultPatched.InsufficientFunds.selector);
        patched.withdraw(stranger, 1);
    }
}
