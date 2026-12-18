// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// PATCHED VERSION - AccessControlVault
// Fix: Added owner-only checks to setTreasury and sweep functions
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault (Patched)
/// @notice Demo vault with an owner-managed treasury.
/// Invariant: only the owner may change the treasury or sweep funds.
contract AccessControlVault is IAuditTarget {
    address public owner;
    address public treasury;
    bool public paused;

    error NotOwner();
    error Paused();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
        treasury = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
    }

    // FIXED: added owner check
    function setTreasury(address newTreasury) external {
        if (msg.sender != owner) revert NotOwner();
        treasury = newTreasury;
    }

    // FIXED: added owner check
    function sweep() external {
        if (msg.sender != owner) revert NotOwner();
        if (paused) revert Paused();
        (bool ok,) = payable(treasury).call{value: address(this).balance}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}