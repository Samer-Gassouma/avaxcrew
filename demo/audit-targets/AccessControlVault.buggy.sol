// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// BUGGY VERSION - AccessControlVault
// Known issue: setTreasury and sweep have no owner check (missing access control)
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault (Buggy)
/// @notice Demo vault with an owner-managed treasury.
/// Invariant under test: only the owner may change the treasury or sweep funds.
/// Known issue: setTreasury and sweep have no caller check (missing access control).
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

    // BUG: missing owner check.
    function setTreasury(address newTreasury) external {
        treasury = newTreasury;
    }

    // BUG: missing owner check; sends the full balance to the treasury.
    function sweep() external {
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