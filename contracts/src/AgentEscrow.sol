// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/// @title AgentEscrow
/// @notice Escrow and bounty settlement for autonomous AI agents on Avalanche.
///         A requester locks AVAX, the orchestrator assigns a registered agent,
///         the agent commits a keccak256 deliverable hash, and the verifier
///         scores the work onchain: >= passScore pays the agent, otherwise the
///         requester is refunded.
contract AgentEscrow {
    enum JobStatus {
        Open,
        Assigned,
        Submitted,
        Completed,
        Refunded
    }

    struct Agent {
        address wallet;
        string name;
        string role;
        uint256 completedJobs;
        uint256 totalEarned;
        uint256 reputationSum;
        uint256 verdicts;
        bool active;
    }

    struct Job {
        uint256 id;
        address requester;
        address assignedAgent;
        uint256 bounty;
        bytes32 goalHash;
        bytes32 deliverableHash;
        string deliverableURI;
        uint8 score;
        JobStatus status;
        uint256 createdAt;
    }

    address public owner;
    address public verifier;
    uint8 public passScore;
    uint256 public nextJobId = 1;

    mapping(address => Agent) private _agents;
    address[] private _agentList;
    mapping(uint256 => Job) private _jobs;

    uint256 private _lock = 1;

    event AgentRegistered(address indexed wallet, string name, string role);
    event VerifierUpdated(address indexed previousVerifier, address indexed newVerifier);
    event JobCreated(uint256 indexed jobId, address indexed requester, uint256 bounty, bytes32 goalHash);
    event JobAssigned(uint256 indexed jobId, address indexed agent);
    event DeliverableSubmitted(uint256 indexed jobId, address indexed agent, bytes32 deliverableHash, string deliverableURI);
    event JobSettled(
        uint256 indexed jobId,
        address indexed agent,
        address indexed recipient,
        uint8 score,
        uint256 amount,
        JobStatus status
    );

    error NotOwner();
    error NotVerifier();
    error NotOrchestrator();
    error ZeroAddress();
    error ZeroBounty();
    error AlreadyRegistered();
    error AgentNotRegistered();
    error JobNotFound();
    error InvalidStatus();
    error NotAssignedAgent();
    error EmptyDeliverable();
    error InvalidScore();
    error TransferFailed();
    error Reentrancy();

    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    modifier onlyVerifier() {
        if (msg.sender != verifier && msg.sender != owner) revert NotVerifier();
        _;
    }

    modifier onlyOrchestrator() {
        if (msg.sender != owner && msg.sender != verifier) revert NotOrchestrator();
        _;
    }

    modifier nonReentrant() {
        if (_lock != 1) revert Reentrancy();
        _lock = 2;
        _;
        _lock = 1;
    }

    constructor(address verifier_, uint8 passScore_) {
        owner = msg.sender;
        verifier = verifier_ == address(0) ? msg.sender : verifier_;
        passScore = passScore_ == 0 ? 70 : passScore_;
    }

    // ---------------------------------------------------------------- agents

    /// @notice Register a specialist agent wallet. Owner only.
    function registerAgent(address wallet, string calldata name, string calldata role) external onlyOwner {
        if (wallet == address(0)) revert ZeroAddress();
        if (_agents[wallet].active) revert AlreadyRegistered();
        _agents[wallet] = Agent({
            wallet: wallet,
            name: name,
            role: role,
            completedJobs: 0,
            totalEarned: 0,
            reputationSum: 0,
            verdicts: 0,
            active: true
        });
        _agentList.push(wallet);
        emit AgentRegistered(wallet, name, role);
    }

    function setVerifier(address newVerifier) external onlyOwner {
        if (newVerifier == address(0)) revert ZeroAddress();
        emit VerifierUpdated(verifier, newVerifier);
        verifier = newVerifier;
    }

    // ------------------------------------------------------------------ jobs

    /// @notice Lock a bounty in escrow and open a job. Job ids start at 1.
    function createJob(bytes32 goalHash) external payable returns (uint256 jobId) {
        if (msg.value == 0) revert ZeroBounty();
        jobId = nextJobId++;
        Job storage job = _jobs[jobId];
        job.id = jobId;
        job.requester = msg.sender;
        job.bounty = msg.value;
        job.goalHash = goalHash;
        job.status = JobStatus.Open;
        job.createdAt = block.timestamp;
        emit JobCreated(jobId, msg.sender, msg.value, goalHash);
    }

    /// @notice Assign a registered agent to an open job. Orchestrator (owner or verifier).
    function assignAgent(uint256 jobId, address agent) external onlyOrchestrator {
        Job storage job = _requireJob(jobId);
        if (job.status != JobStatus.Open) revert InvalidStatus();
        if (!_agents[agent].active) revert AgentNotRegistered();
        job.assignedAgent = agent;
        job.status = JobStatus.Assigned;
        emit JobAssigned(jobId, agent);
    }

    /// @notice The assigned agent commits the keccak256 hash of its deliverable.
    function submitDeliverable(uint256 jobId, bytes32 deliverableHash, string calldata deliverableURI) external {
        Job storage job = _requireJob(jobId);
        if (job.status != JobStatus.Assigned) revert InvalidStatus();
        if (msg.sender != job.assignedAgent) revert NotAssignedAgent();
        if (deliverableHash == bytes32(0)) revert EmptyDeliverable();
        job.deliverableHash = deliverableHash;
        job.deliverableURI = deliverableURI;
        job.status = JobStatus.Submitted;
        emit DeliverableSubmitted(jobId, msg.sender, deliverableHash, deliverableURI);
    }

    /// @notice Verifier scores the deliverable and settles: score >= passScore pays the
    ///         agent, otherwise the requester is refunded. Verifier or owner.
    function verifyAndRelease(uint256 jobId, uint8 score) external nonReentrant onlyVerifier {
        Job storage job = _requireJob(jobId);
        if (job.status != JobStatus.Submitted) revert InvalidStatus();
        if (score > 100) revert InvalidScore();

        job.score = score;
        address agentWallet = job.assignedAgent;
        Agent storage agent = _agents[agentWallet];
        agent.reputationSum += score;
        agent.verdicts += 1;

        uint256 amount = job.bounty;
        address recipient;
        if (score >= passScore) {
            job.status = JobStatus.Completed;
            agent.completedJobs += 1;
            agent.totalEarned += amount;
            recipient = agentWallet;
        } else {
            job.status = JobStatus.Refunded;
            recipient = job.requester;
        }

        emit JobSettled(jobId, agentWallet, recipient, score, amount, job.status);

        (bool ok,) = payable(recipient).call{value: amount}("");
        if (!ok) revert TransferFailed();
    }

    // ----------------------------------------------------------------- views

    function getJob(uint256 jobId) external view returns (Job memory) {
        return _requireJob(jobId);
    }

    function getAgent(address wallet) external view returns (Agent memory) {
        return _agents[wallet];
    }

    function getAgentList() external view returns (address[] memory) {
        return _agentList;
    }

    function getAllAgents() external view returns (Agent[] memory list) {
        uint256 len = _agentList.length;
        list = new Agent[](len);
        for (uint256 i = 0; i < len; i++) {
            list[i] = _agents[_agentList[i]];
        }
    }

    /// @notice Average verdict score (0-100) of an agent, 0 if it has no verdicts yet.
    function getReputation(address wallet) external view returns (uint256) {
        Agent storage agent = _agents[wallet];
        return agent.verdicts == 0 ? 0 : agent.reputationSum / agent.verdicts;
    }

    function jobCount() external view returns (uint256) {
        return nextJobId - 1;
    }

    function escrowBalance() external view returns (uint256) {
        return address(this).balance;
    }

    function _requireJob(uint256 jobId) private view returns (Job storage job) {
        job = _jobs[jobId];
        if (job.id == 0) revert JobNotFound();
    }
}
