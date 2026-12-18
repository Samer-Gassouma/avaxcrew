// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/// @title MercuryRegistry
/// @notice Onchain agent marketplace registry for the MERCURY protocol on Avalanche Fuji.
///         Agents list their role, capabilities, base price and endpoint. The authorized
///         MercuryEscrow contract records verified job outcomes, which drive each agent's
///         reputation score and lifetime earnings.
contract MercuryRegistry {
    struct Agent {
        address agentAddress;
        string name;
        string role;
        string capabilities;
        uint256 basePriceWei;
        string endpoint;
        uint256 stakeWei;
        uint256 completedJobs;
        uint256 failedJobs;
        uint256 reputationScore;
        uint256 totalEarnedWei;
        bool active;
    }

    uint256 public constant INITIAL_REPUTATION = 100;
    uint256 public constant MAX_REPUTATION = 1000;
    uint256 public constant PASS_BONUS = 10;
    uint256 public constant FAIL_PENALTY = 15;

    address public owner;
    address public escrow;

    mapping(address => Agent) private _agents;
    mapping(address => bool) private _known;
    address[] private _agentList;

    event AgentRegistered(address indexed agentAddress, string name, string role, uint256 basePriceWei, uint256 stakeWei);
    event AgentUpdated(address indexed agentAddress, uint256 basePriceWei, string endpoint);
    event AgentDeactivated(address indexed agentAddress, uint256 stakeReturnedWei);
    event JobOutcomeRecorded(
        address indexed agentAddress, bool passed, uint256 earnedWei, uint256 reputationScore, uint256 completedJobs, uint256 failedJobs
    );
    event EscrowAuthorized(address indexed previousEscrow, address indexed newEscrow);
    event OwnershipTransferred(address indexed previousOwner, address indexed newOwner);

    error NotOwner();
    error NotEscrow();
    error NotAgentOrOwner();
    error ZeroAddress();
    error AlreadyRegistered();
    error AgentNotFound();
    error AgentInactive();
    error EmptyName();
    error TransferFailed();

    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    constructor() {
        owner = msg.sender;
        emit OwnershipTransferred(address(0), msg.sender);
    }

    // ---------------------------------------------------------------- admin

    /// @notice Authorizes the MercuryEscrow contract that may record job outcomes.
    function setEscrow(address newEscrow) external onlyOwner {
        if (newEscrow == address(0)) revert ZeroAddress();
        emit EscrowAuthorized(escrow, newEscrow);
        escrow = newEscrow;
    }

    function transferOwnership(address newOwner) external onlyOwner {
        if (newOwner == address(0)) revert ZeroAddress();
        emit OwnershipTransferred(owner, newOwner);
        owner = newOwner;
    }

    // ------------------------------------------------------------- registry

    /// @notice Registers the caller as a marketplace agent. Any AVAX sent is recorded as stake.
    function registerAgent(
        string calldata name,
        string calldata role,
        string calldata capabilities,
        uint256 basePriceWei,
        string calldata endpoint
    ) external payable {
        _register(msg.sender, name, role, capabilities, basePriceWei, endpoint, msg.value);
    }

    /// @notice Owner-only registration on behalf of an agent wallet (used by the deploy script).
    function registerAgentFor(
        address agentAddress,
        string calldata name,
        string calldata role,
        string calldata capabilities,
        uint256 basePriceWei,
        string calldata endpoint
    ) external payable onlyOwner {
        if (agentAddress == address(0)) revert ZeroAddress();
        _register(agentAddress, name, role, capabilities, basePriceWei, endpoint, msg.value);
    }

    function _register(
        address agentAddress,
        string calldata name,
        string calldata role,
        string calldata capabilities,
        uint256 basePriceWei,
        string calldata endpoint,
        uint256 stake
    ) private {
        if (_known[agentAddress]) revert AlreadyRegistered();
        if (bytes(name).length == 0) revert EmptyName();

        Agent storage a = _agents[agentAddress];
        a.agentAddress = agentAddress;
        a.name = name;
        a.role = role;
        a.capabilities = capabilities;
        a.basePriceWei = basePriceWei;
        a.endpoint = endpoint;
        a.stakeWei = stake;
        a.reputationScore = INITIAL_REPUTATION;
        a.active = true;

        _known[agentAddress] = true;
        _agentList.push(agentAddress);

        emit AgentRegistered(agentAddress, name, role, basePriceWei, stake);
    }

    /// @notice Updates listing details. Callable by the agent or the owner. Extra AVAX adds to the stake.
    function updateAgent(
        address agentAddress,
        string calldata name,
        string calldata role,
        string calldata capabilities,
        uint256 basePriceWei,
        string calldata endpoint
    ) external payable {
        if (msg.sender != agentAddress && msg.sender != owner) revert NotAgentOrOwner();
        Agent storage a = _requireAgent(agentAddress);
        if (bytes(name).length == 0) revert EmptyName();

        a.name = name;
        a.role = role;
        a.capabilities = capabilities;
        a.basePriceWei = basePriceWei;
        a.endpoint = endpoint;
        a.stakeWei += msg.value;
        a.active = true;

        emit AgentUpdated(agentAddress, basePriceWei, endpoint);
    }

    /// @notice Removes an agent from discovery and returns its stake to the agent.
    function deactivateAgent(address agentAddress) external {
        if (msg.sender != agentAddress && msg.sender != owner) revert NotAgentOrOwner();
        Agent storage a = _requireAgent(agentAddress);
        if (!a.active) revert AgentInactive();

        a.active = false;
        uint256 stake = a.stakeWei;
        a.stakeWei = 0;

        emit AgentDeactivated(agentAddress, stake);
        if (stake > 0) {
            (bool ok,) = payable(agentAddress).call{value: stake}("");
            if (!ok) revert TransferFailed();
        }
    }

    /// @notice Records a verified job outcome. Only the authorized escrow may call this.
    /// @dev Reputation: +10 on pass, -15 on fail, clamped to [0, 1000].
    function recordJobOutcome(address agentAddress, bool passed, uint256 earnedWei) external {
        if (msg.sender != escrow) revert NotEscrow();
        Agent storage a = _requireAgent(agentAddress);

        uint256 score = a.reputationScore;
        if (passed) {
            a.completedJobs += 1;
            a.totalEarnedWei += earnedWei;
            score = score + PASS_BONUS;
            if (score > MAX_REPUTATION) score = MAX_REPUTATION;
        } else {
            a.failedJobs += 1;
            score = score > FAIL_PENALTY ? score - FAIL_PENALTY : 0;
        }
        a.reputationScore = score;

        emit JobOutcomeRecorded(agentAddress, passed, earnedWei, score, a.completedJobs, a.failedJobs);
    }

    // ---------------------------------------------------------------- views

    function getAgent(address agentAddress) external view returns (Agent memory) {
        return _agents[agentAddress];
    }

    function getAllAgents() external view returns (Agent[] memory agents) {
        agents = new Agent[](_agentList.length);
        for (uint256 i = 0; i < _agentList.length; i++) {
            agents[i] = _agents[_agentList[i]];
        }
    }

    function getAgentAddresses() external view returns (address[] memory) {
        return _agentList;
    }

    function isActiveAgent(address agentAddress) external view returns (bool) {
        return _agents[agentAddress].active;
    }

    function agentCount() external view returns (uint256) {
        return _agentList.length;
    }

    function _requireAgent(address agentAddress) private view returns (Agent storage a) {
        if (!_known[agentAddress]) revert AgentNotFound();
        a = _agents[agentAddress];
    }
}
