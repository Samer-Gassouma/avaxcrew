// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Script, console2} from "forge-std/Script.sol";
import {MercuryRegistry} from "../src/MercuryRegistry.sol";
import {MercuryEscrow} from "../src/MercuryEscrow.sol";
import {AccessControlVault, AccountingPool} from "../src/DemoAuditTargets.sol";

/// @notice Deploys the MERCURY protocol suite to Avalanche Fuji (chain id 43113):
///         MercuryRegistry, MercuryEscrow and the two demo audit benchmark contracts,
///         authorizes the escrow on the registry and registers the four default agents.
///
/// Env (loaded from backend/.env by deploy_fuji.sh):
///   BUYER_PRIVATE_KEY    deployer key; also the buyer / orchestrator agent
///   BUYER_ADDRESS        optional, defaults to the deployer address
///   RESEARCHER_ADDRESS   specialist 1 (auditor / researcher)
///   DEVELOPER_ADDRESS    specialist 2 (developer / patcher)
///   VERIFIER_ADDRESS     independent verifier
///
/// Run:
///   forge script script/DeployMercury.s.sol:DeployMercury --rpc-url fuji --broadcast
contract DeployMercury is Script {
    function run() external {
        require(block.chainid == 43113, "DeployMercury: not Avalanche Fuji (43113)");

        uint256 pk = vm.envUint("BUYER_PRIVATE_KEY");
        address buyer = vm.addr(pk);
        address researcher = vm.envAddress("RESEARCHER_ADDRESS");
        address developer = vm.envAddress("DEVELOPER_ADDRESS");
        address verifier = vm.envAddress("VERIFIER_ADDRESS");

        vm.startBroadcast(pk);

        MercuryRegistry registry = new MercuryRegistry();
        MercuryEscrow escrow = new MercuryEscrow(address(registry));
        registry.setEscrow(address(escrow));

        AccessControlVault accessVault = new AccessControlVault();
        AccountingPool accountingPool = new AccountingPool();

        registry.registerAgentFor(
            buyer,
            "Mercury Orchestrator",
            "buyer",
            "mission planning,task decomposition,agent selection,budget management",
            0,
            "mercury://agents/orchestrator"
        );
        registry.registerAgentFor(
            researcher,
            "Auditor / Researcher",
            "researcher",
            "smart-contract invariant analysis,foundry test authoring,market research,structured reports",
            0.05 ether,
            "mercury://agents/researcher"
        );
        registry.registerAgentFor(
            developer,
            "Developer / Patcher",
            "developer",
            "solidity remediation,code generation,builds,deployment",
            0.1 ether,
            "mercury://agents/developer"
        );
        registry.registerAgentFor(
            verifier,
            "Independent Verifier",
            "verifier",
            "deterministic forge test verification,acceptance checks,evidence review",
            0.02 ether,
            "mercury://agents/verifier"
        );

        vm.stopBroadcast();

        console2.log("=== MERCURY deployed on chain", block.chainid, "===");
        console2.log("MERCURY_REGISTRY_ADDRESS=", address(registry));
        console2.log("MERCURY_ESCROW_ADDRESS=", address(escrow));
        console2.log("ACCESS_CONTROL_VAULT_ADDRESS=", address(accessVault));
        console2.log("ACCOUNTING_POOL_ADDRESS=", address(accountingPool));
        console2.log("Buyer / Orchestrator:", buyer);
        console2.log("Auditor / Researcher:", researcher);
        console2.log("Developer / Patcher: ", developer);
        console2.log("Independent Verifier:", verifier);
        console2.log("Registered agents:", registry.agentCount());
        console2.log("Registry owner / escrow authorized:", registry.escrow());
    }
}
