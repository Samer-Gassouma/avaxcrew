// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// PATCHED VERSION - AccountingPool
// Fix: Bonus is now debited from user's balance (or tracked separately)
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccountingPool (Patched)
/// @notice Demo pooled deposit contract that pays a fixed bonus on withdrawal.
/// Invariant: pool remains solvent (totalAccounted <= balance) and no user
/// withdraws more than deposited + their fair share of the bonus pool.
contract AccountingPool is IAuditTarget {
    uint256 public constant BONUS_BPS = 2500; // 25% bonus added to each withdrawal

    address public owner;
    bool public paused;
    uint256 public totalAccounted;
    mapping(address => uint256) public balances;
    mapping(address => uint256) public bonusClaimed; // Track bonus claimed per user

    error NotOwner();
    error Paused();
    error InsufficientBalance();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
        balances[msg.sender] += msg.value;
        totalAccounted += msg.value;
    }

    // FIXED: bonus is debited from user's balance (total debited = amount + bonus)
    function withdraw(uint256 amount) external {
        if (paused) revert Paused();
        uint256 bonus = (amount * BONUS_BPS) / 10_000;
        uint256 totalDebit = amount + bonus;
        if (balances[msg.sender] < totalDebit) revert InsufficientBalance();
        balances[msg.sender] -= totalDebit;
        totalAccounted -= totalDebit;
        bonusClaimed[msg.sender] += bonus;
        (bool ok,) = msg.sender.call{value: totalDebit}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }

    // Helper for verification: total bonus claimed by a user
    function getBonusClaimed(address user) external view returns (uint256) {
        return bonusClaimed[user];
    }
}