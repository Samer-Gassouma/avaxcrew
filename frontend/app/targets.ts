export const sources = [
  `// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

contract VulnVault {
    mapping(address => uint256) public balances;

    function deposit() external payable {
        balances[msg.sender] += msg.value;
    }

    function withdraw() external {
        uint256 amount = balances[msg.sender];
        (bool ok, ) = msg.sender.call{value: amount}("");
        require(ok);
        balances[msg.sender] = 0;
    }
}`,
  `// SPDX-License-Identifier: MIT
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
}`,
  `// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// BUGGY VERSION - TreasuryVault  (flagship audit target #3)
// Bug family: missing owner check (same class as the AccessControlVault
// flagship). Known issue: withdraw() has no caller check, so any address can
// drain the vault to any recipient.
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
`,
];
