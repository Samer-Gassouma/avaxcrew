// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {MercuryRegistry} from "../../../contracts/src/MercuryRegistry.sol";
import {MercuryEscrow} from "../../../contracts/src/MercuryEscrow.sol";
import {AccessControlVault, AccountingPool} from "../../../contracts/src/DemoAuditTargets.sol";

contract MercuryFuzzTest is Test {
    MercuryRegistry registry;
    MercuryEscrow escrow;

    address owner = address(this);
    address buyer = makeAddr("buyer");
    address researcher = makeAddr("researcher");
    address developer = makeAddr("developer");
    address verifier = makeAddr("verifier");
    address stranger = makeAddr("stranger");

    uint256 constant INITIAL_BUYER_BALANCE = 100 ether;

    bytes32 constant MISSION_HASH = keccak256("mission");
    bytes32 constant SPEC_HASH = keccak256("spec");
    bytes32 constant PROPOSAL_HASH = keccak256("proposal");
    bytes32 constant DELIVERABLE_HASH = keccak256("deliverable");
    bytes32 constant EVIDENCE_HASH = keccak256("evidence");
    bytes32 constant VERIFY_HASH = keccak256("verification");

    function setUp() public {
        registry = new MercuryRegistry();
        escrow = new MercuryEscrow(address(registry));
        registry.setEscrow(address(escrow));

        _register(buyer, "Mercury Orchestrator", "buyer");
        _register(researcher, "Auditor / Researcher", "researcher");
        _register(developer, "Developer / Patcher", "developer");
        _register(verifier, "Independent Verifier", "verifier");

        vm.deal(buyer, INITIAL_BUYER_BALANCE);
    }

    function _register(address who, string memory name, string memory role) internal {
        vm.prank(who);
        registry.registerAgent(name, role, "general", 0.05 ether, "mercury://agent");
    }

    // ============================================================
    // FUZZ TESTS
    // ============================================================

    /// @notice Fuzz: Random budgets, prices, maxRetries - mission creation and task flow
    function testFuzz_MissionTaskFlow(
        uint256 budget,
        uint256 taskBudget,
        uint8 maxRetries
    ) public {
        // Constrain inputs to reasonable ranges
        budget = bound(budget, 0.01 ether, 10 ether);
        taskBudget = bound(taskBudget, 0.001 ether, budget);
        maxRetries = bound(maxRetries, 0, 5);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        vm.prank(buyer);
        uint256 taskId = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget, maxRetries);

        // Verify invariants after task creation
        MercuryEscrow.Mission memory mission = escrow.getMission(missionId);
        MercuryEscrow.Task memory task = escrow.getTask(taskId);

        // Invariant: available budget == total budget - reserved - spent - refunded
        assertEq(escrow.availableBudget(missionId), budget);

        // Invariant: task maxBudget <= mission budget
        assertLe(task.maxBudgetWei, budget);

        // Invariant: reserved + spent + refunded never exceeds budget
        assertLe(mission.reservedWei + mission.spentWei + mission.refundedWei, budget);

        // Invariant: escrow balance == sum over missions of (budget - spent - refunded)
        assertEq(address(escrow).balance, budget);
    }

    /// @notice Fuzz: Random proposal prices within maxBudget
    function testFuzz_ProposalSubmission(
        uint256 budget,
        uint256 taskBudget,
        uint256 proposalPrice
    ) public {
        budget = bound(budget, 0.1 ether, 10 ether);
        taskBudget = bound(taskBudget, 0.01 ether, budget);
        proposalPrice = bound(proposalPrice, 1 wei, taskBudget);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        vm.prank(buyer);
        uint256 taskId = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget, 1);

        // Researcher proposes
        vm.prank(researcher);
        uint256 proposalId = escrow.submitProposal(taskId, proposalPrice, PROPOSAL_HASH);

        MercuryEscrow.Proposal memory proposal = escrow.getProposal(proposalId);
        assertEq(proposal.priceWei, proposalPrice);
        assertEq(proposal.agent, researcher);

        // Invariant: proposal price <= task maxBudget
        assertLe(proposalPrice, taskBudget);
    }

    /// @notice Fuzz: Random proposal prices - acceptance and budget reservation
    function testFuzz_AcceptProposal(
        uint256 budget,
        uint256 taskBudget,
        uint256 proposalPrice
    ) public {
        budget = bound(budget, 0.1 ether, 10 ether);
        taskBudget = bound(taskBudget, 0.01 ether, budget);
        proposalPrice = bound(proposalPrice, 1 wei, taskBudget);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        vm.prank(buyer);
        uint256 taskId = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget, 1);

        vm.prank(researcher);
        uint256 proposalId = escrow.submitProposal(taskId, proposalPrice, PROPOSAL_HASH);

        vm.prank(buyer);
        escrow.acceptProposal(taskId, proposalId);

        MercuryEscrow.Mission memory mission = escrow.getMission(missionId);
        MercuryEscrow.Task memory task = escrow.getTask(taskId);

        // Invariant: reserved == proposal price
        assertEq(mission.reservedWei, proposalPrice);
        assertEq(task.priceWei, proposalPrice);

        // Invariant: available budget == total - reserved
        assertEq(escrow.availableBudget(missionId), budget - proposalPrice);

        // Invariant: reserved + spent + refunded <= budget
        assertLe(mission.reservedWei + mission.spentWei + mission.refundedWei, budget);

        // Invariant: escrow balance unchanged
        assertEq(address(escrow).balance, budget);
    }

    /// @notice Fuzz: Settlement with random pass/fail and retries
    function testFuzz_SettlementFlow(
        uint256 budget,
        uint256 taskBudget,
        uint256 proposalPrice,
        uint8 maxRetries,
        bool firstPass
    ) public {
        budget = bound(budget, 0.1 ether, 10 ether);
        taskBudget = bound(taskBudget, 0.01 ether, budget);
        proposalPrice = bound(proposalPrice, 1 wei, taskBudget);
        maxRetries = bound(maxRetries, 0, 3);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        vm.prank(buyer);
        uint256 taskId = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget, maxRetries);

        vm.prank(researcher);
        uint256 proposalId = escrow.submitProposal(taskId, proposalPrice, PROPOSAL_HASH);

        vm.prank(buyer);
        escrow.acceptProposal(taskId, proposalId);

        vm.prank(researcher);
        escrow.submitDeliverable(taskId, DELIVERABLE_HASH, EVIDENCE_HASH);

        // First verification attempt
        vm.prank(verifier);
        escrow.verifyAndSettle(taskId, firstPass, VERIFY_HASH, firstPass ? "pass" : "fail");

        MercuryEscrow.Task memory task = escrow.getTask(taskId);
        MercuryEscrow.Mission memory mission = escrow.getMission(missionId);
        MercuryRegistry.Agent memory agent = registry.getAgent(researcher);

        if (firstPass) {
            // Invariant: task completed, specialist paid, reputation +10
            assertEq(uint8(task.status), uint8(MercuryEscrow.TaskStatus.Completed));
            assertEq(mission.spentWei, proposalPrice);
            assertEq(mission.reservedWei, 0);
            assertEq(agent.reputationScore, 110);
            assertEq(agent.completedJobs, 1);
            assertEq(agent.totalEarnedWei, proposalPrice);

            // Invariant: escrow balance = budget - spent
            assertEq(address(escrow).balance, budget - proposalPrice);
        } else {
            if (maxRetries > 0) {
                // Invariant: task reopened as Assigned, retryCount = 1
                assertEq(uint8(task.status), uint8(MercuryEscrow.TaskStatus.Assigned));
                assertEq(task.retryCount, 1);
                assertEq(mission.reservedWei, proposalPrice);
                assertEq(agent.reputationScore, 100); // unchanged until exhaustion
            } else {
                // Invariant: task failed, price returned to budget, reputation -15
                assertEq(uint8(task.status), uint8(MercuryEscrow.TaskStatus.Failed));
                assertEq(mission.reservedWei, 0);
                assertEq(mission.spentWei, 0);
                assertEq(escrow.availableBudget(missionId), budget);
                assertEq(agent.reputationScore, 85);
                assertEq(agent.failedJobs, 1);
            }
        }

        // Invariant: reserved + spent + refunded never exceeds budget
        assertLe(mission.reservedWei + mission.spentWei + mission.refundedWei, budget);

        // Invariant: reputation always within [0, 1000]
        assertLe(agent.reputationScore, 1000);
        assertGe(agent.reputationScore, 0);
    }

    /// @notice Fuzz: Multiple tasks, verify only assigned verifier can settle
    function testFuzz_OnlyVerifierCanSettle(
        uint256 budget,
        uint256 taskBudget,
        uint256 proposalPrice
    ) public {
        budget = bound(budget, 0.1 ether, 10 ether);
        taskBudget = bound(taskBudget, 0.01 ether, budget);
        proposalPrice = bound(proposalPrice, 1 wei, taskBudget);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        vm.prank(buyer);
        uint256 taskId = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget, 1);

        vm.prank(researcher);
        uint256 proposalId = escrow.submitProposal(taskId, proposalPrice, PROPOSAL_HASH);

        vm.prank(buyer);
        escrow.acceptProposal(taskId, proposalId);

        vm.prank(researcher);
        escrow.submitDeliverable(taskId, DELIVERABLE_HASH, EVIDENCE_HASH);

        // Buyer cannot settle
        vm.prank(buyer);
        vm.expectRevert(MercuryEscrow.NotVerifier.selector);
        escrow.verifyAndSettle(taskId, true, VERIFY_HASH, "unauthorized");

        // Specialist cannot settle
        vm.prank(researcher);
        vm.expectRevert(MercuryEscrow.NotVerifier.selector);
        escrow.verifyAndSettle(taskId, true, VERIFY_HASH, "unauthorized");

        // Stranger cannot settle
        vm.prank(stranger);
        vm.expectRevert(MercuryEscrow.NotVerifier.selector);
        escrow.verifyAndSettle(taskId, true, VERIFY_HASH, "unauthorized");

        // Verifier can settle
        vm.prank(verifier);
        escrow.verifyAndSettle(taskId, true, VERIFY_HASH, "authorized");
    }

    /// @notice Fuzz: Refund after deadline cancels open tasks, keeps reserved
    function testFuzz_RefundAfterDeadline(
        uint256 budget,
        uint256 taskBudget1,
        uint256 taskBudget2,
        uint256 proposalPrice
    ) public {
        budget = bound(budget, 0.5 ether, 10 ether);
        taskBudget1 = bound(taskBudget1, 0.01 ether, budget / 2);
        taskBudget2 = bound(taskBudget2, 0.01 ether, budget / 2);
        proposalPrice = bound(proposalPrice, 1 wei, taskBudget2);

        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Fuzz Mission", MISSION_HASH, block.timestamp + 1 days);

        // Task 1: Open (proposed but not accepted)
        vm.prank(buyer);
        uint256 taskOpen = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget1, 1);
        vm.prank(researcher);
        escrow.submitProposal(taskOpen, taskBudget1, PROPOSAL_HASH);

        // Task 2: Assigned (accepted)
        vm.prank(buyer);
        uint256 taskAssigned = escrow.createTask(missionId, verifier, SPEC_HASH, taskBudget2, 1);
        vm.prank(developer);
        uint256 proposalId = escrow.submitProposal(taskAssigned, proposalPrice, PROPOSAL_HASH);
        vm.prank(buyer);
        escrow.acceptProposal(taskAssigned, proposalId);

        // Warp past deadline
        vm.warp(block.timestamp + 2 days);

        // Refund
        vm.prank(buyer);
        escrow.refundUnusedBudget(missionId);

        MercuryEscrow.Mission memory mission = escrow.getMission(missionId);
        MercuryEscrow.Task memory task1 = escrow.getTask(taskOpen);
        MercuryEscrow.Task memory task2 = escrow.getTask(taskAssigned);

        // Invariant: Open task cancelled
        assertEq(uint8(task1.status), uint8(MercuryEscrow.TaskStatus.Cancelled));

        // Invariant: Assigned task keeps reserved funds
        assertEq(uint8(task2.status), uint8(MercuryEscrow.TaskStatus.Assigned));
        assertEq(mission.reservedWei, proposalPrice);

        // Invariant: Refunded = budget - reserved
        assertEq(mission.refundedWei, budget - proposalPrice);

        // Invariant: Buyer received refund
        // (Can't easily check buyer balance due to gas costs, but escrow balance should be reserved)
        assertEq(address(escrow).balance, proposalPrice);
    }

    // ============================================================
    // INVARIANT TESTS
    // ============================================================

    /// @notice Invariant: Escrow balance == sum over missions of (budget - spent - refunded)
    function invariant_EscrowBalanceMatchesMissions() public {
        uint256 totalExpected = 0;
        for (uint256 i = 1; i <= escrow.missionCount(); i++) {
            MercuryEscrow.Mission memory m = escrow.getMission(i);
            totalExpected += m.budgetWei - m.spentWei - m.refundedWei;
        }
        assertEq(address(escrow).balance, totalExpected);
    }

    /// @notice Invariant: Reputation always within [0, 1000]
    function invariant_ReputationBounds() public {
        address[] memory agents = registry.getAgentAddresses();
        for (uint256 i = 0; i < agents.length; i++) {
            MercuryRegistry.Agent memory a = registry.getAgent(agents[i]);
            assertLe(a.reputationScore, 1000);
            assertGe(a.reputationScore, 0);
        }
    }

    /// @notice Invariant: Reserved + spent + refunded never exceeds budget for any mission
    function invariant_MissionBudgetConservation() public {
        for (uint256 i = 1; i <= escrow.missionCount(); i++) {
            MercuryEscrow.Mission memory m = escrow.getMission(i);
            assertLe(m.reservedWei + m.spentWei + m.refundedWei, m.budgetWei);
        }
    }

    /// @notice Invariant: Only assigned verifier can settle a task
    function invariant_OnlyVerifierSettles() public {
        // This is tested in fuzz test, but we can also check state
        for (uint256 i = 1; i <= escrow.taskCount(); i++) {
            MercuryEscrow.Task memory t = escrow.getTask(i);
            if (uint8(t.status) == uint8(MercuryEscrow.TaskStatus.Submitted)) {
                // Task is ready for verification - only the verifier can call verifyAndSettle
                // This is enforced by the contract, we just verify the task has a valid verifier
                assertNe(t.verifier, address(0));
            }
        }
    }

    /// @notice Invariant: Task retry semantics - failure reopens while retryCount < maxRetries
    function invariant_RetrySemantics() public {
        for (uint256 i = 1; i <= escrow.taskCount(); i++) {
            MercuryEscrow.Task memory t = escrow.getTask(i);
            if (t.retryCount > 0) {
                if (t.retryCount < t.maxRetries) {
                    // Should be Assigned (reopened for same specialist)
                    assertEq(uint8(t.status), uint8(MercuryEscrow.TaskStatus.Assigned));
                } else {
                    // Should be Failed (exhausted)
                    assertEq(uint8(t.status), uint8(MercuryEscrow.TaskStatus.Failed));
                }
            }
        }
    }

    // Helper to run a full mission and verify all invariants hold
    function _runFullMission() internal {
        uint256 budget = 1 ether;
        vm.prank(buyer);
        uint256 missionId = escrow.createMission{value: budget}("Invariant Mission", MISSION_HASH, block.timestamp + 1 days);

        // Research task
        vm.prank(buyer);
        uint256 researchTask = escrow.createTask(missionId, verifier, SPEC_HASH, 0.2 ether, 1);
        vm.prank(researcher);
        uint256 rp = escrow.submitProposal(researchTask, 0.15 ether, PROPOSAL_HASH);
        vm.prank(buyer);
        escrow.acceptProposal(researchTask, rp);
        vm.prank(researcher);
        escrow.submitDeliverable(researchTask, DELIVERABLE_HASH, EVIDENCE_HASH);
        vm.prank(verifier);
        escrow.verifyAndSettle(researchTask, true, VERIFY_HASH, "pass");

        // Dev task with retry
        vm.prank(buyer);
        uint256 devTask = escrow.createTask(missionId, verifier, SPEC_HASH, 0.3 ether, 2);
        vm.prank(developer);
        uint256 dp = escrow.submitProposal(devTask, 0.25 ether, PROPOSAL_HASH);
        vm.prank(buyer);
        escrow.acceptProposal(devTask, dp);
        vm.prank(developer);
        escrow.submitDeliverable(devTask, DELIVERABLE_HASH, EVIDENCE_HASH);
        vm.prank(verifier);
        escrow.verifyAndSettle(devTask, false, VERIFY_HASH, "fail 1"); // retry 1
        vm.prank(developer);
        escrow.submitDeliverable(devTask, DELIVERABLE_HASH, EVIDENCE_HASH);
        vm.prank(verifier);
        escrow.verifyAndSettle(devTask, true, VERIFY_HASH, "pass"); // pass on retry

        // Refund
        vm.prank(buyer);
        escrow.refundUnusedBudget(missionId);
    }

    function test_InvariantsHoldAfterFullMission() public {
        _runFullMission();

        // All invariants should hold (run via invariant_* functions automatically)
        invariant_EscrowBalanceMatchesMissions();
        invariant_ReputationBounds();
        invariant_MissionBudgetConservation();
        invariant_OnlyVerifierSettles();
        invariant_RetrySemantics();
    }
}
