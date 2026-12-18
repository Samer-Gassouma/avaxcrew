// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {MercuryRegistry} from "../src/MercuryRegistry.sol";
import {MercuryEscrow} from "../src/MercuryEscrow.sol";
import {AccessControlVault, AccountingPool} from "../src/DemoAuditTargets.sol";

/// @dev Specialist that rejects incoming AVAX, used to test payout failure handling.
contract RejectingAgent {
    MercuryRegistry public registry;

    constructor(MercuryRegistry r) {
        registry = r;
    }

    function register() external {
        registry.registerAgent("Rejector", "developer", "solidity", 0.01 ether, "mercury://rejector");
    }

    receive() external payable {
        revert("nope");
    }
}

contract MercuryProtocolTest is Test {
    MercuryRegistry registry;
    MercuryEscrow escrow;

    address owner = address(this);
    address buyer = makeAddr("buyer");
    address researcher = makeAddr("researcher");
    address developer = makeAddr("developer");
    address verifier = makeAddr("verifier");
    address stranger = makeAddr("stranger");

    uint256 constant BUDGET = 1 ether;
    uint256 constant RESEARCH_PRICE = 0.1 ether;
    uint256 constant DEV_PRICE = 0.2 ether;

    bytes32 constant MISSION_HASH = keccak256("mission");
    bytes32 constant SPEC_HASH = keccak256("spec");
    bytes32 constant PROPOSAL_HASH = keccak256("proposal");
    bytes32 constant DELIVERABLE_HASH = keccak256("deliverable");
    bytes32 constant EVIDENCE_HASH = keccak256("evidence");
    bytes32 constant VERIFY_HASH = keccak256("verification");

    event TaskRetryRequested(uint256 indexed taskId, address indexed specialist, uint8 retryCount, uint8 maxRetries);
    event TaskSettled(
        uint256 indexed taskId,
        uint256 indexed missionId,
        address indexed specialist,
        bool passed,
        uint256 paidWei,
        bytes32 verificationHash,
        string notes
    );
    event BudgetRefunded(uint256 indexed missionId, address indexed buyer, uint256 amountWei);

    function setUp() public {
        registry = new MercuryRegistry();
        escrow = new MercuryEscrow(address(registry));
        registry.setEscrow(address(escrow));

        _register(buyer, "Mercury Orchestrator", "buyer");
        _register(researcher, "Auditor / Researcher", "researcher");
        _register(developer, "Developer / Patcher", "developer");
        _register(verifier, "Independent Verifier", "verifier");

        vm.deal(buyer, 10 ether);
    }

    function _register(address who, string memory name, string memory role) internal {
        vm.prank(who);
        registry.registerAgent(name, role, "general", 0.05 ether, "mercury://agent");
    }

    function _mission() internal returns (uint256 missionId) {
        vm.prank(buyer);
        missionId = escrow.createMission{value: BUDGET}("Audit and patch vault", MISSION_HASH, block.timestamp + 1 days);
    }

    function _task(uint256 missionId, uint256 maxBudget, uint8 retries) internal returns (uint256 taskId) {
        vm.prank(buyer);
        taskId = escrow.createTask(missionId, verifier, SPEC_HASH, maxBudget, retries);
    }

    function _propose(uint256 taskId, address agent, uint256 price) internal returns (uint256 proposalId) {
        vm.prank(agent);
        proposalId = escrow.submitProposal(taskId, price, PROPOSAL_HASH);
    }

    function _accept(uint256 taskId, uint256 proposalId) internal {
        vm.prank(buyer);
        escrow.acceptProposal(taskId, proposalId);
    }

    function _deliver(uint256 taskId, address agent) internal {
        vm.prank(agent);
        escrow.submitDeliverable(taskId, DELIVERABLE_HASH, EVIDENCE_HASH);
    }

    function _verify(uint256 taskId, bool passed) internal {
        vm.prank(verifier);
        escrow.verifyAndSettle(taskId, passed, VERIFY_HASH, passed ? "all checks passed" : "checks failed");
    }

    function _assign(uint256 taskId, address agent, uint256 price) internal {
        uint256 p = _propose(taskId, agent, price);
        _accept(taskId, p);
    }

    // ------------------------------------------------------------ registry

    function test_AgentRegistrationAndDiscovery() public view {
        MercuryRegistry.Agent memory a = registry.getAgent(researcher);
        assertEq(a.agentAddress, researcher);
        assertEq(a.name, "Auditor / Researcher");
        assertEq(a.role, "researcher");
        assertEq(a.reputationScore, 100);
        assertTrue(a.active);
        assertEq(registry.agentCount(), 4);

        MercuryRegistry.Agent[] memory all = registry.getAllAgents();
        assertEq(all.length, 4);
        assertEq(all[0].agentAddress, buyer);
        assertEq(all[3].agentAddress, verifier);
        assertTrue(registry.isActiveAgent(developer));
    }

    function test_RegisterWithStakeAndDuplicateReverts() public {
        vm.deal(stranger, 1 ether);
        vm.prank(stranger);
        registry.registerAgent{value: 0.3 ether}("New", "research", "data", 1, "x");
        assertEq(registry.getAgent(stranger).stakeWei, 0.3 ether);

        vm.prank(stranger);
        vm.expectRevert(MercuryRegistry.AlreadyRegistered.selector);
        registry.registerAgent("Again", "research", "data", 1, "x");
    }

    function test_OwnerRegistersOnBehalf() public {
        address extra = makeAddr("extra");
        registry.registerAgentFor(extra, "Extra", "developer", "ts", 1, "x");
        assertTrue(registry.isActiveAgent(extra));

        vm.prank(stranger);
        vm.expectRevert(MercuryRegistry.NotOwner.selector);
        registry.registerAgentFor(makeAddr("e2"), "E2", "developer", "ts", 1, "x");
    }

    function test_UpdateAndDeactivateAgent() public {
        vm.prank(researcher);
        registry.updateAgent(researcher, "Researcher v2", "researcher", "audit,research", 0.2 ether, "mercury://r2");
        MercuryRegistry.Agent memory a = registry.getAgent(researcher);
        assertEq(a.name, "Researcher v2");
        assertEq(a.basePriceWei, 0.2 ether);

        vm.prank(stranger);
        vm.expectRevert(MercuryRegistry.NotAgentOrOwner.selector);
        registry.updateAgent(researcher, "Hijack", "x", "x", 1, "x");

        vm.prank(researcher);
        registry.deactivateAgent(researcher);
        assertFalse(registry.isActiveAgent(researcher));
    }

    function test_DeactivateReturnsStake() public {
        vm.deal(stranger, 1 ether);
        vm.startPrank(stranger);
        registry.registerAgent{value: 0.4 ether}("Staked", "research", "data", 1, "x");
        registry.deactivateAgent(stranger);
        vm.stopPrank();
        assertEq(stranger.balance, 1 ether);
        assertEq(registry.getAgent(stranger).stakeWei, 0);
    }

    function test_RecordJobOutcomeOnlyEscrow() public {
        vm.prank(stranger);
        vm.expectRevert(MercuryRegistry.NotEscrow.selector);
        registry.recordJobOutcome(researcher, true, 1);

        vm.expectRevert(MercuryRegistry.NotEscrow.selector);
        registry.recordJobOutcome(researcher, true, 1);
    }

    function test_ReputationClamps() public {
        // Drive the researcher down through repeated failures on separate tasks.
        for (uint256 i = 0; i < 7; i++) {
            uint256 m = _mission();
            uint256 t = _task(m, 0.5 ether, 0);
            _assign(t, researcher, RESEARCH_PRICE);
            _deliver(t, researcher);
            _verify(t, false);
        }
        assertEq(registry.getAgent(researcher).reputationScore, 0);
        assertEq(registry.getAgent(researcher).failedJobs, 7);
    }

    function test_SetEscrowOnlyOwner() public {
        vm.prank(stranger);
        vm.expectRevert(MercuryRegistry.NotOwner.selector);
        registry.setEscrow(stranger);
    }

    // ------------------------------------------------------------ missions

    function test_CreateMissionWithBudget() public {
        uint256 m = _mission();
        MercuryEscrow.Mission memory ms = escrow.getMission(m);
        assertEq(ms.buyer, buyer);
        assertEq(ms.budgetWei, BUDGET);
        assertEq(escrow.availableBudget(m), BUDGET);
        assertEq(address(escrow).balance, BUDGET);
        assertEq(buyer.balance, 9 ether);
    }

    function test_CreateMissionValidation() public {
        vm.startPrank(buyer);
        vm.expectRevert(MercuryEscrow.ZeroBudget.selector);
        escrow.createMission("x", MISSION_HASH, block.timestamp + 1 days);

        vm.expectRevert(MercuryEscrow.InvalidDeadline.selector);
        escrow.createMission{value: 1 ether}("x", MISSION_HASH, block.timestamp);
        vm.stopPrank();
    }

    function test_CreateTask() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 2);
        MercuryEscrow.Task memory ts = escrow.getTask(t);
        assertEq(ts.missionId, m);
        assertEq(ts.verifier, verifier);
        assertEq(ts.maxBudgetWei, 0.3 ether);
        assertEq(uint8(ts.status), uint8(MercuryEscrow.TaskStatus.Open));
        assertEq(escrow.getMission(m).openTasks, 1);
        assertEq(escrow.getMissionTasks(m).length, 1);
    }

    function test_CreateTaskOnlyBuyer() public {
        uint256 m = _mission();
        vm.prank(stranger);
        vm.expectRevert(MercuryEscrow.NotBuyer.selector);
        escrow.createTask(m, verifier, SPEC_HASH, 0.3 ether, 1);
    }

    function test_UnknownMissionAndTaskRevert() public {
        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.MissionNotFound.selector);
        escrow.createTask(99, verifier, SPEC_HASH, 0.3 ether, 1);

        vm.prank(researcher);
        vm.expectRevert(MercuryEscrow.TaskNotFound.selector);
        escrow.submitProposal(99, 1, PROPOSAL_HASH);
    }

    // ----------------------------------------------------------- proposals

    function test_MultiAgentBidding() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        uint256 p1 = _propose(t, researcher, 0.15 ether);
        uint256 p2 = _propose(t, developer, DEV_PRICE);
        assertEq(p2, p1 + 1);

        MercuryEscrow.Proposal[] memory ps = escrow.getTaskProposals(t);
        assertEq(ps.length, 2);
        assertEq(ps[0].agent, researcher);
        assertEq(ps[1].agent, developer);
        assertEq(ps[1].priceWei, DEV_PRICE);
    }

    function test_ProposalRequiresActiveRegisteredAgent() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);

        vm.prank(stranger);
        vm.expectRevert(MercuryEscrow.NotRegisteredAgent.selector);
        escrow.submitProposal(t, 0.1 ether, PROPOSAL_HASH);

        vm.prank(developer);
        registry.deactivateAgent(developer);
        vm.prank(developer);
        vm.expectRevert(MercuryEscrow.NotRegisteredAgent.selector);
        escrow.submitProposal(t, 0.1 ether, PROPOSAL_HASH);
    }

    function test_ProposalAboveMaxBudgetReverts() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        vm.prank(researcher);
        vm.expectRevert(MercuryEscrow.PriceAboveMaxBudget.selector);
        escrow.submitProposal(t, 0.31 ether, PROPOSAL_HASH);
    }

    function test_AcceptProposalLocksPrice() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        uint256 p = _propose(t, developer, DEV_PRICE);
        _accept(t, p);

        MercuryEscrow.Task memory ts = escrow.getTask(t);
        assertEq(ts.specialist, developer);
        assertEq(ts.priceWei, DEV_PRICE);
        assertEq(uint8(ts.status), uint8(MercuryEscrow.TaskStatus.Assigned));
        assertEq(escrow.getMission(m).reservedWei, DEV_PRICE);
        assertEq(escrow.availableBudget(m), BUDGET - DEV_PRICE);
    }

    function test_AcceptProposalOnlyBuyerAndValidProposal() public {
        uint256 m = _mission();
        uint256 t1 = _task(m, 0.3 ether, 1);
        uint256 t2 = _task(m, 0.3 ether, 1);
        uint256 p1 = _propose(t1, developer, DEV_PRICE);

        vm.prank(stranger);
        vm.expectRevert(MercuryEscrow.NotBuyer.selector);
        escrow.acceptProposal(t1, p1);

        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.ProposalNotFound.selector);
        escrow.acceptProposal(t2, p1);
    }

    function test_AcceptProposalBeyondBudgetReverts() public {
        vm.prank(buyer);
        uint256 m = escrow.createMission{value: 0.25 ether}("small", MISSION_HASH, block.timestamp + 1 days);
        uint256 t1 = _task(m, 0.2 ether, 1);
        uint256 t2 = _task(m, 0.2 ether, 1);
        _assign(t1, developer, 0.2 ether);
        uint256 p2 = _propose(t2, researcher, 0.1 ether);
        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.InsufficientMissionBudget.selector);
        escrow.acceptProposal(t2, p2);
    }

    function test_VerifierCannotBeSpecialist() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        uint256 p = _propose(t, verifier, 0.1 ether);
        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.InvalidVerifier.selector);
        escrow.acceptProposal(t, p);
    }

    // --------------------------------------------------------- deliverable

    function test_SubmitDeliverable() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, developer, DEV_PRICE);
        _deliver(t, developer);

        MercuryEscrow.Task memory ts = escrow.getTask(t);
        assertEq(ts.deliverableHash, DELIVERABLE_HASH);
        assertEq(ts.evidenceHash, EVIDENCE_HASH);
        assertEq(uint8(ts.status), uint8(MercuryEscrow.TaskStatus.Submitted));
    }

    function test_SubmitDeliverableOnlyAssignedSpecialist() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, developer, DEV_PRICE);

        vm.prank(researcher);
        vm.expectRevert(MercuryEscrow.NotSpecialist.selector);
        escrow.submitDeliverable(t, DELIVERABLE_HASH, EVIDENCE_HASH);

        vm.prank(developer);
        vm.expectRevert(MercuryEscrow.EmptyHash.selector);
        escrow.submitDeliverable(t, bytes32(0), EVIDENCE_HASH);
    }

    // ---------------------------------------------------------- settlement

    function test_VerifierPassPaysSpecialistAndRaisesReputation() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, researcher, RESEARCH_PRICE);
        _deliver(t, researcher);

        uint256 before = researcher.balance;
        vm.expectEmit(true, true, true, true);
        emit TaskSettled(t, m, researcher, true, RESEARCH_PRICE, VERIFY_HASH, "all checks passed");
        _verify(t, true);

        assertEq(researcher.balance, before + RESEARCH_PRICE);
        MercuryRegistry.Agent memory a = registry.getAgent(researcher);
        assertEq(a.reputationScore, 110);
        assertEq(a.completedJobs, 1);
        assertEq(a.totalEarnedWei, RESEARCH_PRICE);

        MercuryEscrow.Mission memory ms = escrow.getMission(m);
        assertEq(ms.spentWei, RESEARCH_PRICE);
        assertEq(ms.reservedWei, 0);
        assertEq(ms.openTasks, 0);
        assertEq(uint8(escrow.getTask(t).status), uint8(MercuryEscrow.TaskStatus.Completed));
        assertEq(address(escrow).balance, BUDGET - RESEARCH_PRICE);
    }

    function test_VerifierFailThenRetryThenPass() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 2);
        _assign(t, developer, DEV_PRICE);
        _deliver(t, developer);

        vm.expectEmit(true, true, false, true);
        emit TaskRetryRequested(t, developer, 1, 2);
        _verify(t, false);

        MercuryEscrow.Task memory ts = escrow.getTask(t);
        assertEq(ts.retryCount, 1);
        assertEq(uint8(ts.status), uint8(MercuryEscrow.TaskStatus.Assigned));
        assertEq(escrow.getMission(m).reservedWei, DEV_PRICE);
        assertEq(registry.getAgent(developer).reputationScore, 100);

        _deliver(t, developer);
        uint256 before = developer.balance;
        _verify(t, true);

        assertEq(developer.balance, before + DEV_PRICE);
        assertEq(uint8(escrow.getTask(t).status), uint8(MercuryEscrow.TaskStatus.Completed));
        assertEq(registry.getAgent(developer).reputationScore, 110);
    }

    function test_VerifierFailExhaustsRetriesRefundsAndLowersReputation() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 2);
        _assign(t, developer, DEV_PRICE);

        _deliver(t, developer);
        _verify(t, false); // retry 1
        _deliver(t, developer);
        _verify(t, false); // retryCount 2 == maxRetries -> failed

        MercuryEscrow.Task memory ts = escrow.getTask(t);
        assertEq(ts.retryCount, 2);
        assertEq(uint8(ts.status), uint8(MercuryEscrow.TaskStatus.Failed));

        MercuryEscrow.Mission memory ms = escrow.getMission(m);
        assertEq(ms.reservedWei, 0);
        assertEq(ms.spentWei, 0);
        assertEq(ms.openTasks, 0);
        assertEq(escrow.availableBudget(m), BUDGET);
        assertEq(developer.balance, 0);

        MercuryRegistry.Agent memory a = registry.getAgent(developer);
        assertEq(a.reputationScore, 85);
        assertEq(a.failedJobs, 1);
    }

    function test_ZeroRetriesFailsOnFirstFailure() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 0);
        _assign(t, developer, DEV_PRICE);
        _deliver(t, developer);
        _verify(t, false);
        assertEq(uint8(escrow.getTask(t).status), uint8(MercuryEscrow.TaskStatus.Failed));
    }

    function test_VerifyOnlyAssignedVerifierAndOnlySubmitted() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, developer, DEV_PRICE);

        vm.prank(verifier);
        vm.expectRevert(
            abi.encodeWithSelector(MercuryEscrow.InvalidTaskStatus.selector, MercuryEscrow.TaskStatus.Assigned)
        );
        escrow.verifyAndSettle(t, true, VERIFY_HASH, "");

        _deliver(t, developer);

        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.NotVerifier.selector);
        escrow.verifyAndSettle(t, true, VERIFY_HASH, "");

        vm.prank(developer);
        vm.expectRevert(MercuryEscrow.NotVerifier.selector);
        escrow.verifyAndSettle(t, true, VERIFY_HASH, "");

        _verify(t, true);
        vm.prank(verifier);
        vm.expectRevert(
            abi.encodeWithSelector(MercuryEscrow.InvalidTaskStatus.selector, MercuryEscrow.TaskStatus.Completed)
        );
        escrow.verifyAndSettle(t, true, VERIFY_HASH, "");
    }

    function test_PayoutFailureRevertsSettlement() public {
        RejectingAgent bad = new RejectingAgent(registry);
        bad.register();

        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, address(bad), DEV_PRICE);
        vm.prank(address(bad));
        escrow.submitDeliverable(t, DELIVERABLE_HASH, EVIDENCE_HASH);

        vm.prank(verifier);
        vm.expectRevert(MercuryEscrow.TransferFailed.selector);
        escrow.verifyAndSettle(t, true, VERIFY_HASH, "");

        assertEq(uint8(escrow.getTask(t).status), uint8(MercuryEscrow.TaskStatus.Submitted));
    }

    // -------------------------------------------------------------- refund

    function test_RefundUnusedBudgetAfterSettlement() public {
        uint256 m = _mission();
        uint256 t1 = _task(m, 0.3 ether, 1);
        uint256 t2 = _task(m, 0.3 ether, 0);
        _assign(t1, researcher, RESEARCH_PRICE);
        _assign(t2, developer, DEV_PRICE);
        _deliver(t1, researcher);
        _verify(t1, true);
        _deliver(t2, developer);
        _verify(t2, false);

        uint256 expected = BUDGET - RESEARCH_PRICE;
        uint256 before = buyer.balance;
        vm.expectEmit(true, true, false, true);
        emit BudgetRefunded(m, buyer, expected);
        vm.prank(buyer);
        escrow.refundUnusedBudget(m);

        assertEq(buyer.balance, before + expected);
        assertEq(escrow.availableBudget(m), 0);
        assertEq(address(escrow).balance, 0);

        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.NothingToRefund.selector);
        escrow.refundUnusedBudget(m);
    }

    function test_RefundBeforeSettlementReverts() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        _assign(t, researcher, RESEARCH_PRICE);

        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.TasksStillOpen.selector);
        escrow.refundUnusedBudget(m);
    }

    function test_RefundOnlyBuyer() public {
        uint256 m = _mission();
        vm.prank(stranger);
        vm.expectRevert(MercuryEscrow.NotBuyer.selector);
        escrow.refundUnusedBudget(m);
    }

    function test_RefundAfterDeadlineCancelsOpenTasksAndKeepsReserved() public {
        uint256 m = _mission();
        uint256 tOpen = _task(m, 0.3 ether, 1);
        uint256 tAssigned = _task(m, 0.3 ether, 1);
        _assign(tAssigned, developer, DEV_PRICE);
        _propose(tOpen, researcher, RESEARCH_PRICE);

        vm.warp(block.timestamp + 2 days);

        uint256 before = buyer.balance;
        vm.prank(buyer);
        escrow.refundUnusedBudget(m);
        assertEq(buyer.balance, before + BUDGET - DEV_PRICE);
        assertEq(uint8(escrow.getTask(tOpen).status), uint8(MercuryEscrow.TaskStatus.Cancelled));

        // Reserved task can still be settled and paid.
        _deliver(tAssigned, developer);
        _verify(tAssigned, true);
        assertEq(developer.balance, DEV_PRICE);
        assertEq(address(escrow).balance, 0);
    }

    function test_ActionsAfterDeadlineRevert() public {
        uint256 m = _mission();
        uint256 t = _task(m, 0.3 ether, 1);
        vm.warp(block.timestamp + 2 days);

        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.DeadlinePassed.selector);
        escrow.createTask(m, verifier, SPEC_HASH, 0.1 ether, 1);

        vm.prank(researcher);
        vm.expectRevert(MercuryEscrow.DeadlinePassed.selector);
        escrow.submitProposal(t, RESEARCH_PRICE, PROPOSAL_HASH);
    }

    // ------------------------------------------------------- full mission

    function test_FullMissionResearchThenDevelop() public {
        uint256 m = _mission();

        uint256 research = _task(m, 0.2 ether, 1);
        _propose(research, developer, 0.18 ether);
        uint256 rp = _propose(research, researcher, RESEARCH_PRICE);
        _accept(research, rp);
        _deliver(research, researcher);
        _verify(research, true);

        uint256 dev = _task(m, 0.3 ether, 2);
        uint256 dp = _propose(dev, developer, DEV_PRICE);
        _accept(dev, dp);
        _deliver(dev, developer);
        _verify(dev, false);
        _deliver(dev, developer);
        _verify(dev, true);

        assertEq(researcher.balance, RESEARCH_PRICE);
        assertEq(developer.balance, DEV_PRICE);

        vm.prank(buyer);
        escrow.refundUnusedBudget(m);
        assertEq(buyer.balance, 10 ether - RESEARCH_PRICE - DEV_PRICE);
        assertEq(address(escrow).balance, 0);
    }

    // ------------------------------------------------------ demo targets

    function test_DemoTargetsDeployAndPause() public {
        AccessControlVault v = new AccessControlVault();
        AccountingPool p = new AccountingPool();
        assertEq(v.owner(), address(this));
        assertEq(p.owner(), address(this));

        vm.prank(stranger);
        vm.expectRevert(AccessControlVault.NotOwner.selector);
        v.pause();

        v.pause();
        p.pause();
        assertTrue(v.paused());
        assertTrue(p.paused());
    }

    function test_DemoTargetsExposeKnownIssues() public {
        AccessControlVault v = new AccessControlVault();
        vm.deal(address(this), 2 ether);
        v.deposit{value: 1 ether}();
        vm.prank(stranger);
        v.setTreasury(stranger);
        vm.prank(stranger);
        v.sweep();
        assertEq(stranger.balance, 1 ether);

        AccountingPool p = new AccountingPool();
        vm.prank(buyer);
        p.deposit{value: 1 ether}();
        vm.prank(stranger);
        p.deposit{value: 1 ether}();
        vm.prank(buyer);
        p.withdraw(1 ether);
        assertEq(buyer.balance, 10 ether + 0.25 ether);
    }

    receive() external payable {}
}
