// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// BUGGY VERSION - TreasuryVault  (flagship audit target #3)
// Bug family: missing owner check (same class as the AccessControlVault
// flagship). Known issue: withdraw() has no caller check, so any address can
// drain the vault to any recipient.
// Kept in test/ (not src/) as a benchmark-only contract; do not reuse.
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title TreasuryVault (Buggy)
/// @notice Demo treasury vault. Anyone may deposit; only the owner may withdraw.
/// Invariant under test: only the owner can move funds out of the vault.
/// Known issue: withdraw() has no caller check (missing access control).
contract TreasuryVault is IAuditTarget {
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

    // BUG: missing owner check - any caller can withdraw any amount to any address.
    function withdraw(address to, uint256 amount) external {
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
