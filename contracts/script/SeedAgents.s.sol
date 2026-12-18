// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Script, console2} from "forge-std/Script.sol";
import {AgentEscrow} from "../src/AgentEscrow.sol";

/// @notice Registers the three specialist agents on a deployed AgentEscrow.
/// Env: DEPLOYER_PRIVATE_KEY, ESCROW_ADDRESS, SCOUT_ADDRESS, AUDITOR_ADDRESS, STRATEGIST_ADDRESS
/// Run: forge script script/SeedAgents.s.sol:SeedAgents --rpc-url fuji --broadcast
contract SeedAgents is Script {
    function run() external {
        uint256 pk = vm.envUint("DEPLOYER_PRIVATE_KEY");
        AgentEscrow escrow = AgentEscrow(vm.envAddress("ESCROW_ADDRESS"));

        vm.startBroadcast(pk);
        escrow.registerAgent(vm.envAddress("SCOUT_ADDRESS"), "Scout", "research");
        escrow.registerAgent(vm.envAddress("AUDITOR_ADDRESS"), "Auditor", "auditor");
        escrow.registerAgent(vm.envAddress("STRATEGIST_ADDRESS"), "Strategist", "strategist");
        vm.stopBroadcast();

        console2.log("Registered agents:", escrow.getAgentList().length);
    }
}
