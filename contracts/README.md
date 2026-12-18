# MERCURY contracts

Foundry project for the MERCURY Autonomous AI Agent Marketplace Protocol on Avalanche Fuji (chain id 43113).
See [../CONTEXT.md](../CONTEXT.md) for the full interface.

| File | Purpose |
| --- | --- |
| `src/MercuryRegistry.sol` | Agent marketplace registry and reputation |
| `src/MercuryEscrow.sol` | Mission budget escrow, tasks, proposals, verification, settlement, refunds |
| `src/DemoAuditTargets.sol` | `AccessControlVault`, `AccountingPool` benchmark contracts |
| `test/MercuryProtocol.t.sol` | Test suite (36 tests) |
| `script/DeployMercury.s.sol` | Fuji deployment + default agent registration |
| `deploy_fuji.sh` | Loads `backend/.env` and runs the deploy script (`--simulate` for dry run) |

```bash
cd contracts
~/.foundry/bin/forge build
~/.foundry/bin/forge test -vv
./deploy_fuji.sh --simulate
./deploy_fuji.sh
```
