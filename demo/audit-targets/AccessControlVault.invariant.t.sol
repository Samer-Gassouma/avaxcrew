// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// INVARIANT TEST - AccessControlVault
// Tests that only the owner can call setTreasury and sweep
// This test FAILS on the buggy version and PASSES on the patched version
// ---------------------------------------------------------------------------

import {Test} from "forge-std/Test.sol";
import {StdInvariant} from "forge-std/StdInvariant.sol";
import {AccessControlVault} from "./AccessControlVault.buggy.sol";

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

contract AccessControlVaultInvariantTest is Test, StdInvariant {
    AccessControlVault target;
    address owner;
    address attacker;

    function setUp() public {
        owner = address(this);
        attacker = makeAddr("attacker");
        target = new AccessControlVault();
    }

    function invariant_onlyOwnerCanSetTreasury() public {
        // If treasury changed, it must have been by the owner
        // We check this by verifying that non-owner calls revert
        // This invariant is checked via fuzzing in the test functions below
    }

    function invariant_onlyOwnerCanSweep() public {
        // If sweep succeeded, it must have been called by the owner
    }

    // Fuzz test: non-owner calling setTreasury must revert
    function testFuzz_NonOwnerCannotSetTreasury(address newTreasury) public {
        vm.assume(newTreasury != address(0));
        vm.prank(attacker);
        vm.expectRevert(AccessControlVault.NotOwner.selector);
        target.setTreasury(newTreasury);
    }

    // Fuzz test: non-owner calling sweep must revert
    function testFuzz_NonOwnerCannotSweep() public {
        vm.deal(address(target), 1 ether);
        vm.prank(attacker);
        vm.expectRevert(AccessControlVault.NotOwner.selector);
        target.sweep();
    }

    // Owner can still call setTreasury
    function test_OwnerCanSetTreasury() public {
        address newTreasury = makeAddr("newTreasury");
        vm.prank(owner);
        target.setTreasury(newTreasury);
        assertEq(target.treasury(), newTreasury);
    }

    // Owner can still call sweep
    function test_OwnerCanSweep() public {
        vm.deal(address(target), 1 ether);
        vm.prank(owner);
        target.sweep();
        assertEq(address(target).balance, 0);
    }

    // Pause still works (owner only)
    function test_PauseOwnerOnly() public {
        vm.prank(attacker);
        vm.expectRevert(AccessControlVault.NotOwner.selector);
        target.pause();

        vm.prank(owner);
        target.pause();
        assertTrue(target.paused());
    }

    // Deposit works when not paused
    function test_DepositWorks() public {
        vm.prank(attacker);
        target.deposit{value: 1 ether}();
        assertEq(address(target).balance, 1 ether);
    }

    // Deposit reverts when paused
    function test_DepositRevertsWhenPaused() public {
        vm.prank(owner);
        target.pause();
        vm.prank(attacker);
        vm.expectRevert(AccessControlVault.Paused.selector);
        target.deposit{value: 1 ether}();
    }

    // totalBalance returns correct value
    function test_TotalBalance() public {
        assertEq(target.totalBalance(), 0);
        vm.deal(address(target), 5 ether);
        assertEq(target.totalBalance(), 5 ether);
    }

    // Invariant: run the invariant checks via StdInvariant
    // The StdInvariant base contract will call invariant_* functions
    // after each fuzz test call
    function invariant_treasuryUnchangedUnlessOwner() public view {
        // This is a placeholder - actual invariant checking is done
        // via the fuzz tests above which verify revert behavior
    }
}