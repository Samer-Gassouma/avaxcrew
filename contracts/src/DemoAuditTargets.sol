// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// DEMO BENCHMARK CONTRACTS FOR INVARIANT VERIFICATION & AUTO-REMEDIATION
//
// These two small contracts contain intentional, classic Solidity coding bugs.
// They exist only as benchmark targets for the MERCURY audit demo mode on the
// Avalanche Fuji testnet, where the auditor agent writes a Foundry test that
// checks an invariant and the remediation agent proposes a patch that is then
// re-checked with the same test. Do not reuse this code and do not send real
// funds to these contracts.
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault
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

/// @title AccountingPool
/// @notice Demo pooled deposit contract that pays a fixed bonus on withdrawal.
/// Invariant under test: the sum of recorded balances never exceeds the pool balance,
/// and no depositor can withdraw more than it deposited plus its own share of funds.
/// Known issue: the withdrawal bonus is paid out but never debited from the caller's
/// recorded balance, so repeated withdrawals pay out more than was deposited.
contract AccountingPool is IAuditTarget {
    uint256 public constant BONUS_BPS = 2500; // 25% bonus added to each withdrawal

    address public owner;
    bool public paused;
    uint256 public totalAccounted;
    mapping(address => uint256) public balances;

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

    // BUG: payout = amount + bonus, but only `amount` is debited from the balance.
    function withdraw(uint256 amount) external {
        if (paused) revert Paused();
        if (balances[msg.sender] < amount) revert InsufficientBalance();
        uint256 bonus = (amount * BONUS_BPS) / 10_000;
        balances[msg.sender] -= amount;
        totalAccounted -= amount;
        (bool ok,) = msg.sender.call{value: amount + bonus}("");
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
