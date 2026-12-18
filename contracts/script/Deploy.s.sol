// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Script, console2} from "forge-std/Script.sol";
import {AgentEscrow} from "../src/AgentEscrow.sol";

/// @notice Deploys AgentEscrow to Avalanche Fuji.
/// Env:
///   DEPLOYER_PRIVATE_KEY  deployer / owner key
///   VERIFIER_ADDRESS     optional verifier wallet (defaults to deployer)
///   PASS_SCORE           optional pass threshold (defaults to 70)
/// Run:
///   forge script script/Deploy.s.sol:Deploy --rpc-url fuji --broadcast
contract Deploy is Script {
    function run() external returns (AgentEscrow escrow) {
        uint256 pk = vm.envUint("DEPLOYER_PRIVATE_KEY");
        address verifier = vm.envOr("VERIFIER_ADDRESS", address(0));
        uint8 passScore = uint8(vm.envOr("PASS_SCORE", uint256(70)));

        vm.startBroadcast(pk);
        escrow = new AgentEscrow(verifier, passScore);
        vm.stopBroadcast();

        console2.log("AgentEscrow deployed at:", address(escrow));
        console2.log("Chain id:", block.chainid);
        console2.log("Verifier:", escrow.verifier());
        console2.log("Pass score:", escrow.passScore());
    }
}
