// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {MercuryRegistry} from "./MercuryRegistry.sol";

/// @title MercuryEscrow
/// @notice Programmable multi-agent task escrow and conditional settlement for the MERCURY
///         protocol on Avalanche Fuji.
///
///         Flow:
///         1. A buyer agent opens a mission and deposits its AVAX budget.
///         2. The buyer splits the mission into tasks, each with an independent verifier,
///            a spec hash, a max budget and a retry limit.
///         3. Active registered specialists submit proposals (price + proposal hash).
///         4. The buyer accepts one proposal, which reserves its price from the mission budget.
///         5. The specialist submits a deliverable hash and an evidence hash.
///         6. The verifier settles: pass pays the specialist; fail reopens the task for a
///            retry, or (retries exhausted) marks it failed and returns the price to the budget.
///         7. The buyer reclaims unused budget once every task is settled or the deadline passed.
contract MercuryEscrow {
    enum TaskStatus {
        None,
        Open, // accepting proposals
        Assigned, // proposal accepted, price reserved, waiting for deliverable
        Submitted, // deliverable submitted, waiting for verification
        Completed, // verified, specialist paid
        Failed, // retries exhausted, price returned to mission budget
        Cancelled // deadline passed before assignment, closed by refund
    }

    struct Mission {
        uint256 id;
        address buyer;
        string title;
        bytes32 missionHash;
        uint256 deadline;
        uint256 budgetWei; // total deposited
        uint256 reservedWei; // locked for assigned / submitted tasks
        uint256 spentWei; // paid out to specialists
        uint256 refundedWei; // returned to the buyer
        uint256 taskCount;
        uint256 openTasks; // tasks not yet in a terminal state
        bool exists;
    }

    struct Task {
        uint256 id;
        uint256 missionId;
        address verifier;
        bytes32 specHash;
        uint256 maxBudgetWei;
        uint8 maxRetries;
        uint8 retryCount;
        TaskStatus status;
        address specialist;
        uint256 priceWei;
        uint256 acceptedProposalId;
        bytes32 deliverableHash;
        bytes32 evidenceHash;
        bytes32 verificationHash;
        string verificationNotes;
        uint256 proposalCount;
    }

    struct Proposal {
        uint256 id;
        uint256 taskId;
        address agent;
        uint256 priceWei;
        bytes32 proposalHash;
        uint256 submittedAt;
    }

    MercuryRegistry public immutable registry;

    uint256 public missionCount;
    uint256 public taskCount;
    uint256 public proposalCount;

    mapping(uint256 => Mission) private _missions;
    mapping(uint256 => Task) private _tasks;
    mapping(uint256 => Proposal) private _proposals;
    mapping(uint256 => uint256[]) private _missionTasks;
    mapping(uint256 => uint256[]) private _taskProposals;

    uint256 private _locked = 1;

    event MissionCreated(
        uint256 indexed missionId, address indexed buyer, string title, bytes32 missionHash, uint256 budgetWei, uint256 deadline
    );
    event TaskCreated(
        uint256 indexed taskId,
        uint256 indexed missionId,
        address indexed verifier,
        bytes32 specHash,
        uint256 maxBudgetWei,
        uint8 maxRetries
    );
    event ProposalSubmitted(
        uint256 indexed proposalId, uint256 indexed taskId, address indexed agent, uint256 priceWei, bytes32 proposalHash
    );
    event ProposalAccepted(
        uint256 indexed taskId, uint256 indexed proposalId, address indexed specialist, uint256 priceWei
    );
    event DeliverableSubmitted(
        uint256 indexed taskId, address indexed specialist, bytes32 deliverableHash, bytes32 evidenceHash, uint8 attempt
    );
    event TaskSettled(
        uint256 indexed taskId,
        uint256 indexed missionId,
        address indexed specialist,
        bool passed,
        uint256 paidWei,
        bytes32 verificationHash,
        string notes
    );
    event TaskRetryRequested(uint256 indexed taskId, address indexed specialist, uint8 retryCount, uint8 maxRetries);
    event TaskCancelled(uint256 indexed taskId, uint256 indexed missionId);
    event BudgetRefunded(uint256 indexed missionId, address indexed buyer, uint256 amountWei);

    error Reentrancy();
    error ZeroBudget();
    error ZeroAddress();
    error EmptyHash();
    error InvalidDeadline();
    error MissionNotFound();
    error TaskNotFound();
    error ProposalNotFound();
    error NotBuyer();
    error NotSpecialist();
    error NotVerifier();
    error DeadlinePassed();
    error DeadlineNotPassed();
    error MissionClosed();
    error InvalidVerifier();
    error InvalidTaskStatus(TaskStatus current);
    error NotRegisteredAgent();
    error PriceAboveMaxBudget();
    error InsufficientMissionBudget();
    error TasksStillOpen();
    error NothingToRefund();
    error TransferFailed();

    modifier nonReentrant() {
        if (_locked != 1) revert Reentrancy();
        _locked = 2;
        _;
        _locked = 1;
    }

    constructor(address registryAddress) {
        if (registryAddress == address(0)) revert ZeroAddress();
        registry = MercuryRegistry(registryAddress);
    }

    // ------------------------------------------------------------- missions

    /// @notice Opens a mission and escrows msg.value as its budget.
    function createMission(string calldata title, bytes32 missionHash, uint256 deadline)
        external
        payable
        returns (uint256 missionId)
    {
        if (msg.value == 0) revert ZeroBudget();
        if (deadline <= block.timestamp) revert InvalidDeadline();

        missionId = ++missionCount;
        Mission storage m = _missions[missionId];
        m.id = missionId;
        m.buyer = msg.sender;
        m.title = title;
        m.missionHash = missionHash;
        m.deadline = deadline;
        m.budgetWei = msg.value;
        m.exists = true;

        emit MissionCreated(missionId, msg.sender, title, missionHash, msg.value, deadline);
    }

    /// @notice Buyer adds a task to its mission.
    function createTask(uint256 missionId, address verifier, bytes32 specHash, uint256 maxBudgetWei, uint8 maxRetries)
        external
        returns (uint256 taskId)
    {
        Mission storage m = _requireMission(missionId);
        if (msg.sender != m.buyer) revert NotBuyer();
        if (block.timestamp >= m.deadline) revert DeadlinePassed();
        if (_available(m) == 0) revert MissionClosed();
        if (verifier == address(0)) revert ZeroAddress();
        if (maxBudgetWei == 0) revert ZeroBudget();

        taskId = ++taskCount;
        Task storage t = _tasks[taskId];
        t.id = taskId;
        t.missionId = missionId;
        t.verifier = verifier;
        t.specHash = specHash;
        t.maxBudgetWei = maxBudgetWei;
        t.maxRetries = maxRetries;
        t.status = TaskStatus.Open;

        _missionTasks[missionId].push(taskId);
        m.taskCount += 1;
        m.openTasks += 1;

        emit TaskCreated(taskId, missionId, verifier, specHash, maxBudgetWei, maxRetries);
    }

    // ------------------------------------------------------------ proposals

    /// @notice An active registered specialist bids on an open task.
    function submitProposal(uint256 taskId, uint256 priceWei, bytes32 proposalHash)
        external
        returns (uint256 proposalId)
    {
        Task storage t = _requireTask(taskId);
        if (t.status != TaskStatus.Open) revert InvalidTaskStatus(t.status);
        Mission storage m = _missions[t.missionId];
        if (block.timestamp >= m.deadline) revert DeadlinePassed();
        if (!registry.isActiveAgent(msg.sender)) revert NotRegisteredAgent();
        if (msg.sender == m.buyer) revert NotRegisteredAgent();
        if (priceWei == 0) revert ZeroBudget();
        if (priceWei > t.maxBudgetWei) revert PriceAboveMaxBudget();

        proposalId = ++proposalCount;
        _proposals[proposalId] = Proposal({
            id: proposalId,
            taskId: taskId,
            agent: msg.sender,
            priceWei: priceWei,
            proposalHash: proposalHash,
            submittedAt: block.timestamp
        });
        _taskProposals[taskId].push(proposalId);
        t.proposalCount += 1;

        emit ProposalSubmitted(proposalId, taskId, msg.sender, priceWei, proposalHash);
    }

    /// @notice Buyer selects a proposal and reserves its price from the mission budget.
    function acceptProposal(uint256 taskId, uint256 proposalId) external {
        Task storage t = _requireTask(taskId);
        Mission storage m = _missions[t.missionId];
        if (msg.sender != m.buyer) revert NotBuyer();
        if (t.status != TaskStatus.Open) revert InvalidTaskStatus(t.status);
        if (block.timestamp >= m.deadline) revert DeadlinePassed();

        Proposal storage p = _proposals[proposalId];
        if (p.id == 0 || p.taskId != taskId) revert ProposalNotFound();
        if (!registry.isActiveAgent(p.agent)) revert NotRegisteredAgent();
        if (p.agent == t.verifier) revert InvalidVerifier();
        if (p.priceWei > _available(m)) revert InsufficientMissionBudget();

        m.reservedWei += p.priceWei;
        t.specialist = p.agent;
        t.priceWei = p.priceWei;
        t.acceptedProposalId = proposalId;
        t.status = TaskStatus.Assigned;

        emit ProposalAccepted(taskId, proposalId, p.agent, p.priceWei);
    }

    // ---------------------------------------------------------- deliverable

    /// @notice Assigned specialist submits its work hash and completion evidence hash.
    function submitDeliverable(uint256 taskId, bytes32 deliverableHash, bytes32 evidenceHash) external {
        Task storage t = _requireTask(taskId);
        if (msg.sender != t.specialist) revert NotSpecialist();
        if (t.status != TaskStatus.Assigned) revert InvalidTaskStatus(t.status);
        if (deliverableHash == bytes32(0)) revert EmptyHash();

        t.deliverableHash = deliverableHash;
        t.evidenceHash = evidenceHash;
        t.status = TaskStatus.Submitted;

        emit DeliverableSubmitted(taskId, msg.sender, deliverableHash, evidenceHash, t.retryCount + 1);
    }

    // ----------------------------------------------------------- settlement

    /// @notice Independent verifier settles a submitted task.
    ///         pass  -> price paid to specialist, positive reputation outcome.
    ///         fail  -> retry (task reopens for the same specialist) while retryCount < maxRetries,
    ///                  otherwise task fails, price returns to the mission budget, negative outcome.
    function verifyAndSettle(uint256 taskId, bool passed, bytes32 verificationHash, string calldata notes)
        external
        nonReentrant
    {
        Task storage t = _requireTask(taskId);
        if (msg.sender != t.verifier) revert NotVerifier();
        if (t.status != TaskStatus.Submitted) revert InvalidTaskStatus(t.status);

        Mission storage m = _missions[t.missionId];
        address specialist = t.specialist;
        uint256 price = t.priceWei;
        t.verificationHash = verificationHash;
        t.verificationNotes = notes;

        if (passed) {
            t.status = TaskStatus.Completed;
            m.reservedWei -= price;
            m.spentWei += price;
            m.openTasks -= 1;

            registry.recordJobOutcome(specialist, true, price);
            emit TaskSettled(taskId, t.missionId, specialist, true, price, verificationHash, notes);

            _pay(specialist, price);
            return;
        }

        t.retryCount += 1;
        if (t.retryCount < t.maxRetries && block.timestamp < m.deadline) {
            t.status = TaskStatus.Assigned;
            emit TaskRetryRequested(taskId, specialist, t.retryCount, t.maxRetries);
            return;
        }

        t.status = TaskStatus.Failed;
        m.reservedWei -= price;
        m.openTasks -= 1;

        registry.recordJobOutcome(specialist, false, 0);
        emit TaskSettled(taskId, t.missionId, specialist, false, 0, verificationHash, notes);
    }

    /// @notice Buyer reclaims unallocated / unused mission funds once all tasks are settled
    ///         or the mission deadline has passed. After the deadline, tasks that were never
    ///         assigned are cancelled; assigned or submitted tasks keep their reserved funds
    ///         until the verifier settles them.
    function refundUnusedBudget(uint256 missionId) external nonReentrant {
        Mission storage m = _requireMission(missionId);
        if (msg.sender != m.buyer) revert NotBuyer();

        bool expired = block.timestamp >= m.deadline;
        if (!expired && m.openTasks != 0) revert TasksStillOpen();

        if (expired) {
            uint256[] storage ids = _missionTasks[missionId];
            for (uint256 i = 0; i < ids.length; i++) {
                Task storage t = _tasks[ids[i]];
                if (t.status == TaskStatus.Open) {
                    t.status = TaskStatus.Cancelled;
                    m.openTasks -= 1;
                    emit TaskCancelled(t.id, missionId);
                }
            }
        }

        uint256 amount = _available(m);
        if (amount == 0) revert NothingToRefund();
        m.refundedWei += amount;

        emit BudgetRefunded(missionId, m.buyer, amount);
        _pay(m.buyer, amount);
    }

    // ---------------------------------------------------------------- views

    function getMission(uint256 missionId) external view returns (Mission memory) {
        return _missions[missionId];
    }

    function getTask(uint256 taskId) external view returns (Task memory) {
        return _tasks[taskId];
    }

    function getProposal(uint256 proposalId) external view returns (Proposal memory) {
        return _proposals[proposalId];
    }

    function getMissionTasks(uint256 missionId) external view returns (uint256[] memory) {
        return _missionTasks[missionId];
    }

    function getTaskProposals(uint256 taskId) external view returns (Proposal[] memory proposals) {
        uint256[] storage ids = _taskProposals[taskId];
        proposals = new Proposal[](ids.length);
        for (uint256 i = 0; i < ids.length; i++) {
            proposals[i] = _proposals[ids[i]];
        }
    }

    /// @notice Budget not reserved, not spent and not yet refunded.
    function availableBudget(uint256 missionId) external view returns (uint256) {
        return _available(_missions[missionId]);
    }

    function escrowBalance() external view returns (uint256) {
        return address(this).balance;
    }

    // ------------------------------------------------------------- internal

    function _available(Mission storage m) private view returns (uint256) {
        return m.budgetWei - m.reservedWei - m.spentWei - m.refundedWei;
    }

    function _requireMission(uint256 missionId) private view returns (Mission storage m) {
        m = _missions[missionId];
        if (!m.exists) revert MissionNotFound();
    }

    function _requireTask(uint256 taskId) private view returns (Task storage t) {
        t = _tasks[taskId];
        if (t.status == TaskStatus.None) revert TaskNotFound();
    }

    function _pay(address to, uint256 amount) private {
        (bool ok,) = payable(to).call{value: amount}("");
        if (!ok) revert TransferFailed();
    }
}
