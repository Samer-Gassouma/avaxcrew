// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {AgentEscrow} from "../src/AgentEscrow.sol";

contract RejectingReceiver {
    AgentEscrow public escrow;

    constructor(AgentEscrow escrow_) {
        escrow = escrow_;
    }

    function open(bytes32 goal) external payable returns (uint256) {
        return escrow.createJob{value: msg.value}(goal);
    }

    receive() external payable {
        revert("no payouts");
    }
}

contract AgentEscrowTest is Test {
    AgentEscrow escrow;

    address owner = address(this);
    address verifier = makeAddr("verifier");
    address requester = makeAddr("requester");
    address scout = makeAddr("scout");
    address auditor = makeAddr("auditor");
    address strategist = makeAddr("strategist");
    address stranger = makeAddr("stranger");

    bytes32 constant GOAL = keccak256("Research Avalanche subnets");
    bytes32 constant DELIVERABLE = keccak256("deliverable markdown");
    uint256 constant BOUNTY = 0.05 ether;

    event AgentRegistered(address indexed wallet, string name, string role);
    event JobCreated(uint256 indexed jobId, address indexed requester, uint256 bounty, bytes32 goalHash);
    event JobAssigned(uint256 indexed jobId, address indexed agent);
    event DeliverableSubmitted(uint256 indexed jobId, address indexed agent, bytes32 deliverableHash, string deliverableURI);
    event JobSettled(
        uint256 indexed jobId,
        address indexed agent,
        address indexed recipient,
        uint8 score,
        uint256 amount,
        AgentEscrow.JobStatus status
    );

    function setUp() public {
        escrow = new AgentEscrow(verifier, 70);
        escrow.registerAgent(scout, "Scout", "research");
        escrow.registerAgent(auditor, "Auditor", "auditor");
        escrow.registerAgent(strategist, "Strategist", "strategist");
        vm.deal(requester, 10 ether);
        vm.deal(owner, 10 ether);
    }

    function _openJob() internal returns (uint256 jobId) {
        vm.prank(requester);
        jobId = escrow.createJob{value: BOUNTY}(GOAL);
    }

    function _submittedJob() internal returns (uint256 jobId) {
        jobId = _openJob();
        escrow.assignAgent(jobId, scout);
        vm.prank(scout);
        escrow.submitDeliverable(jobId, DELIVERABLE, "ipfs://deliverable");
    }

    // ------------------------------------------------------------ deployment

    function test_InitialState() public view {
        assertEq(escrow.owner(), owner);
        assertEq(escrow.verifier(), verifier);
        assertEq(escrow.passScore(), 70);
        assertEq(escrow.nextJobId(), 1);
        assertEq(escrow.getAgentList().length, 3);
    }

    function test_DefaultVerifierAndPassScore() public {
        AgentEscrow e = new AgentEscrow(address(0), 0);
        assertEq(e.verifier(), address(this));
        assertEq(e.passScore(), 70);
    }

    // ------------------------------------------------------------ happy path

    function test_HappyPathPaysAgent() public {
        vm.expectEmit(true, true, false, true);
        emit JobCreated(1, requester, BOUNTY, GOAL);
        uint256 jobId = _openJob();
        assertEq(jobId, 1);

        AgentEscrow.Job memory job = escrow.getJob(jobId);
        assertEq(job.requester, requester);
        assertEq(job.bounty, BOUNTY);
        assertEq(uint8(job.status), uint8(AgentEscrow.JobStatus.Open));
        assertEq(address(escrow).balance, BOUNTY);

        vm.expectEmit(true, true, false, true);
        emit JobAssigned(jobId, scout);
        escrow.assignAgent(jobId, scout);
        assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Assigned));

        vm.expectEmit(true, true, false, true);
        emit DeliverableSubmitted(jobId, scout, DELIVERABLE, "ipfs://deliverable");
        vm.prank(scout);
        escrow.submitDeliverable(jobId, DELIVERABLE, "ipfs://deliverable");

        job = escrow.getJob(jobId);
        assertEq(job.deliverableHash, DELIVERABLE);
        assertEq(job.deliverableURI, "ipfs://deliverable");
        assertEq(uint8(job.status), uint8(AgentEscrow.JobStatus.Submitted));

        uint256 scoutBefore = scout.balance;
        vm.expectEmit(true, true, true, true);
        emit JobSettled(jobId, scout, scout, 88, BOUNTY, AgentEscrow.JobStatus.Completed);
        vm.prank(verifier);
        escrow.verifyAndRelease(jobId, 88);

        job = escrow.getJob(jobId);
        assertEq(uint8(job.status), uint8(AgentEscrow.JobStatus.Completed));
        assertEq(job.score, 88);
        assertEq(scout.balance, scoutBefore + BOUNTY);
        assertEq(address(escrow).balance, 0);

        AgentEscrow.Agent memory agent = escrow.getAgent(scout);
        assertEq(agent.completedJobs, 1);
        assertEq(agent.totalEarned, BOUNTY);
        assertEq(agent.reputationSum, 88);
        assertEq(escrow.getReputation(scout), 88);
    }

    function test_ScoreExactlyPassThresholdPaysAgent() public {
        uint256 jobId = _submittedJob();
        uint256 before = scout.balance;
        vm.prank(verifier);
        escrow.verifyAndRelease(jobId, 70);
        assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Completed));
        assertEq(scout.balance, before + BOUNTY);
    }

    function test_OwnerCanAlsoVerify() public {
        uint256 jobId = _submittedJob();
        escrow.verifyAndRelease(jobId, 90);
        assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Completed));
    }

    // ----------------------------------------------------------- refund path

    function test_LowScoreRefundsRequester() public {
        uint256 jobId = _submittedJob();
        uint256 requesterBefore = requester.balance;
        uint256 scoutBefore = scout.balance;

        vm.expectEmit(true, true, true, true);
        emit JobSettled(jobId, scout, requester, 69, BOUNTY, AgentEscrow.JobStatus.Refunded);
        vm.prank(verifier);
        escrow.verifyAndRelease(jobId, 69);

        AgentEscrow.Job memory job = escrow.getJob(jobId);
        assertEq(uint8(job.status), uint8(AgentEscrow.JobStatus.Refunded));
        assertEq(job.score, 69);
        assertEq(requester.balance, requesterBefore + BOUNTY);
        assertEq(scout.balance, scoutBefore);
        assertEq(address(escrow).balance, 0);

        AgentEscrow.Agent memory agent = escrow.getAgent(scout);
        assertEq(agent.completedJobs, 0);
        assertEq(agent.totalEarned, 0);
        assertEq(agent.verdicts, 1);
        assertEq(escrow.getReputation(scout), 69);
    }

    function test_ReputationAveragesAcrossVerdicts() public {
        uint256 a = _submittedJob();
        vm.prank(verifier);
        escrow.verifyAndRelease(a, 90);

        uint256 b = _openJob();
        escrow.assignAgent(b, scout);
        vm.prank(scout);
        escrow.submitDeliverable(b, DELIVERABLE, "");
        vm.prank(verifier);
        escrow.verifyAndRelease(b, 50);

        assertEq(escrow.getReputation(scout), 70);
        assertEq(escrow.getAgent(scout).completedJobs, 1);
    }

    function test_FailedRefundRevertsAndKeepsFunds() public {
        RejectingReceiver r = new RejectingReceiver(escrow);
        vm.deal(address(r), 1 ether);
        uint256 jobId = r.open{value: BOUNTY}(GOAL);
        escrow.assignAgent(jobId, scout);
        vm.prank(scout);
        escrow.submitDeliverable(jobId, DELIVERABLE, "");

        vm.prank(verifier);
        vm.expectRevert(AgentEscrow.TransferFailed.selector);
        escrow.verifyAndRelease(jobId, 10);

        assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Submitted));
        assertEq(address(escrow).balance, BOUNTY);
    }

    // -------------------------------------------------------- access control

    function test_OnlyOwnerRegistersAgents() public {
        vm.prank(stranger);
        vm.expectRevert(AgentEscrow.NotOwner.selector);
        escrow.registerAgent(stranger, "Rogue", "research");
    }

    function test_RegisterAgentValidation() public {
        vm.expectRevert(AgentEscrow.ZeroAddress.selector);
        escrow.registerAgent(address(0), "Zero", "research");

        vm.expectRevert(AgentEscrow.AlreadyRegistered.selector);
        escrow.registerAgent(scout, "Scout again", "research");
    }

    function test_RegisterEmitsEvent() public {
        vm.expectEmit(true, false, false, true);
        emit AgentRegistered(stranger, "New", "strategist");
        escrow.registerAgent(stranger, "New", "strategist");
    }

    function test_OnlyOrchestratorAssigns() public {
        uint256 jobId = _openJob();
        vm.prank(stranger);
        vm.expectRevert(AgentEscrow.NotOrchestrator.selector);
        escrow.assignAgent(jobId, scout);

        vm.prank(scout);
        vm.expectRevert(AgentEscrow.NotOrchestrator.selector);
        escrow.assignAgent(jobId, scout);
    }

    function test_CannotAssignUnregisteredAgent() public {
        uint256 jobId = _openJob();
        vm.expectRevert(AgentEscrow.AgentNotRegistered.selector);
        escrow.assignAgent(jobId, stranger);
    }

    function test_OnlyAssignedAgentSubmits() public {
        uint256 jobId = _openJob();
        escrow.assignAgent(jobId, scout);

        vm.prank(auditor);
        vm.expectRevert(AgentEscrow.NotAssignedAgent.selector);
        escrow.submitDeliverable(jobId, DELIVERABLE, "");

        vm.prank(stranger);
        vm.expectRevert(AgentEscrow.NotAssignedAgent.selector);
        escrow.submitDeliverable(jobId, DELIVERABLE, "");
    }

    function test_OnlyVerifierSettles() public {
        uint256 jobId = _submittedJob();

        vm.prank(stranger);
        vm.expectRevert(AgentEscrow.NotVerifier.selector);
        escrow.verifyAndRelease(jobId, 95);

        vm.prank(scout);
        vm.expectRevert(AgentEscrow.NotVerifier.selector);
        escrow.verifyAndRelease(jobId, 95);
    }

    function test_SetVerifier() public {
        escrow.setVerifier(stranger);
        assertEq(escrow.verifier(), stranger);

        vm.prank(verifier);
        vm.expectRevert(AgentEscrow.NotOwner.selector);
        escrow.setVerifier(verifier);
    }

    // ------------------------------------------------------- state machine

    function test_ZeroBountyReverts() public {
        vm.prank(requester);
        vm.expectRevert(AgentEscrow.ZeroBounty.selector);
        escrow.createJob(GOAL);
    }

    function test_UnknownJobReverts() public {
        vm.expectRevert(AgentEscrow.JobNotFound.selector);
        escrow.getJob(42);
        vm.expectRevert(AgentEscrow.JobNotFound.selector);
        escrow.assignAgent(42, scout);
    }

    function test_CannotSubmitBeforeAssignment() public {
        uint256 jobId = _openJob();
        vm.prank(scout);
        vm.expectRevert(AgentEscrow.InvalidStatus.selector);
        escrow.submitDeliverable(jobId, DELIVERABLE, "");
    }

    function test_CannotVerifyBeforeSubmission() public {
        uint256 jobId = _openJob();
        escrow.assignAgent(jobId, scout);
        vm.prank(verifier);
        vm.expectRevert(AgentEscrow.InvalidStatus.selector);
        escrow.verifyAndRelease(jobId, 90);
    }

    function test_CannotSettleTwice() public {
        uint256 jobId = _submittedJob();
        vm.prank(verifier);
        escrow.verifyAndRelease(jobId, 90);
        vm.prank(verifier);
        vm.expectRevert(AgentEscrow.InvalidStatus.selector);
        escrow.verifyAndRelease(jobId, 90);
    }

    function test_CannotReassign() public {
        uint256 jobId = _openJob();
        escrow.assignAgent(jobId, scout);
        vm.expectRevert(AgentEscrow.InvalidStatus.selector);
        escrow.assignAgent(jobId, auditor);
    }

    function test_EmptyDeliverableReverts() public {
        uint256 jobId = _openJob();
        escrow.assignAgent(jobId, scout);
        vm.prank(scout);
        vm.expectRevert(AgentEscrow.EmptyDeliverable.selector);
        escrow.submitDeliverable(jobId, bytes32(0), "");
    }

    function test_ScoreAbove100Reverts() public {
        uint256 jobId = _submittedJob();
        vm.prank(verifier);
        vm.expectRevert(AgentEscrow.InvalidScore.selector);
        escrow.verifyAndRelease(jobId, 101);
    }

    function test_GetAllAgents() public view {
        AgentEscrow.Agent[] memory list = escrow.getAllAgents();
        assertEq(list.length, 3);
        assertEq(list[0].wallet, scout);
        assertEq(list[1].role, "auditor");
        assertEq(list[2].name, "Strategist");
    }

    function testFuzz_Settlement(uint8 score, uint96 bounty) public {
        score = uint8(bound(score, 0, 100));
        bounty = uint96(bound(bounty, 1, 5 ether));

        vm.prank(requester);
        uint256 jobId = escrow.createJob{value: bounty}(GOAL);
        escrow.assignAgent(jobId, auditor);
        vm.prank(auditor);
        escrow.submitDeliverable(jobId, DELIVERABLE, "");

        uint256 agentBefore = auditor.balance;
        uint256 requesterBefore = requester.balance;
        vm.prank(verifier);
        escrow.verifyAndRelease(jobId, score);

        if (score >= 70) {
            assertEq(auditor.balance, agentBefore + bounty);
            assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Completed));
        } else {
            assertEq(requester.balance, requesterBefore + bounty);
            assertEq(uint8(escrow.getJob(jobId).status), uint8(AgentEscrow.JobStatus.Refunded));
        }
        assertEq(address(escrow).balance, 0);
    }
}
