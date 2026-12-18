# AvaxCrew contracts

Foundry project for `AgentEscrow` on Avalanche Fuji (chain id 43113).

```bash
cd contracts
forge install foundry-rs/forge-std   # only if lib/forge-std is missing
forge build
forge test -vv
```

Deploy to Fuji:

```bash
export DEPLOYER_PRIVATE_KEY=0x...
export VERIFIER_ADDRESS=0x...        # optional, defaults to deployer
forge script script/Deploy.s.sol:Deploy --rpc-url fuji --broadcast
```

Verify on Snowtrace (Routescan API):

```bash
forge verify-contract <ESCROW_ADDRESS> src/AgentEscrow.sol:AgentEscrow \
  --chain fuji --constructor-args $(cast abi-encode "constructor(address,uint8)" <VERIFIER_ADDRESS> 70)
```

Register the three specialists:

```bash
export ESCROW_ADDRESS=0x... SCOUT_ADDRESS=0x... AUDITOR_ADDRESS=0x... STRATEGIST_ADDRESS=0x...
forge script script/SeedAgents.s.sol:SeedAgents --rpc-url fuji --broadcast
```
