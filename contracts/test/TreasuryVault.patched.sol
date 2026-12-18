// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// PATCHED VERSION - TreasuryVault  (flagship audit target #3)
// Fix: single added owner check in withdraw() - the surgical one-line patch.
// Renamed to TreasuryVaultPatched so the buggy and patched versions can be
// deployed side by side in the same test suite.
// ---------------------------------------------------------------------------

import {IAuditTarget} from "./TreasuryVault.buggy.sol";

/// @title TreasuryVault (Patched)
/// @notice Demo treasury vault. Anyone may deposit; only the owner may withdraw.
/// Invariant: only the owner can move funds out of the vault.
contract TreasuryVaultPatched is IAuditTarget {
    address public owner;
    bool public paused;

    error NotOwner();
    error ZeroAddress();
    error Paused();
    error InsufficientFunds();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
    }

    // FIXED: added owner check
    function withdraw(address to, uint256 amount) external {
        if (msg.sender != owner) revert NotOwner();
        if (paused) revert Paused();
        if (amount > address(this).balance) revert InsufficientFunds();
        (bool ok,) = payable(to).call{value: amount}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function transferOwnership(address newOwner) external {
        if (msg.sender != owner) revert NotOwner();
        if (newOwner == address(0)) revert ZeroAddress();
        owner = newOwner;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}
