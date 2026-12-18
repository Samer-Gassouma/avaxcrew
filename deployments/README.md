# Fuji deployment

Runbook for deploying and verifying the MERCURY protocol suite on Avalanche Fuji
(C-Chain testnet, chain id `43113`).

**Status: pending — awaiting faucet AVAX on the buyer wallet.**

## Network

| Item | Value |
| --- | --- |
| RPC | `https://api.avax-test.network/ext/bc/C/rpc` |
| Chain id | `43113` |
| Explorer, transactions | `https://testnet.snowtrace.io/tx/<hash>` |
| Explorer, addresses | `https://testnet.snowtrace.io/address/<address>` |
| Explorer, verified code | `https://testnet.snowtrace.io/address/<address>#code` |
| Faucet | `https://go.team1.network/faucet` (alternative: `https://core.app/tools/testnet-faucet/`) |

## Flow

1. Fund the four wallets from the faucet (buyer first — it pays deployment gas and
   every mission budget; the other three pay their own transaction gas).
2. Check balances with `scripts/fuji_check.sh` (exit 0 when all four are funded).
3. Make sure `backend/.env` has the deploy keys (see below).
4. Deploy: `cd contracts && ./deploy_fuji.sh` (optionally `--simulate` first).
5. Record the printed contract addresses in `backend/.env`.
6. Verify the contracts on Snowtrace: `cd contracts && ./verify_fuji.sh`.

## Wallets

Private keys live only in gitignored `backend/.env`. Addresses are public:

| Role | Address | Snowtrace |
| --- | --- | --- |
| Buyer / Orchestrator — also deployer, fund first | `0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8` | [Snowtrace](https://testnet.snowtrace.io/address/0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8) |
| Specialist 1: Auditor / Researcher | `0x593E9e246277a413CaD5A1fc4cD87391604461aB` | [Snowtrace](https://testnet.snowtrace.io/address/0x593E9e246277a413CaD5A1fc4cD87391604461aB) |
| Specialist 2: Developer / Patcher | `0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7` | [Snowtrace](https://testnet.snowtrace.io/address/0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7) |
| Independent Verifier | `0x375D6b9161C1Cd82129d2AE989a162E4B7084809` | [Snowtrace](https://testnet.snowtrace.io/address/0x375D6b9161C1Cd82129d2AE989a162E4B7084809) |

## Balance check

```bash
scripts/fuji_check.sh
```

Queries the Fuji RPC with JSON-RPC for each wallet's AVAX balance and prints a
funding status table (OK / LOW / EMPTY). Exit code 0 and the exact deploy command
are printed only when all four wallets are funded; otherwise it lists the unfunded
wallets with their Snowtrace links and the faucet URL.

## Deploy

`contracts/deploy_fuji.sh` loads `backend/.env` and runs the Foundry deploy script
(`contracts/script/DeployMercury.s.sol`) with `--broadcast`. Required `.env` keys
(never commit this file):

```bash
BUYER_PRIVATE_KEY=0x...      # deployer / buyer key, needs Fuji AVAX
RESEARCHER_ADDRESS=0x...
DEVELOPER_ADDRESS=0x...
VERIFIER_ADDRESS=0x...
```

```bash
cd contracts
./deploy_fuji.sh --simulate   # dry run (~7.2M gas estimated)
./deploy_fuji.sh              # broadcast to Fuji
```

The deploy script broadcasts, in one transaction sequence:

1. `MercuryRegistry` (no constructor arguments)
2. `MercuryEscrow` (`constructor(address registryAddress)`)
3. `registry.setEscrow(escrow)`
4. `AccessControlVault` and `AccountingPool` (demo audit benchmark targets)
5. Registration of the four default agents

It prints the four contract addresses to `contracts/deploy_fuji.log`; copy them
into `backend/.env`:

```bash
MERCURY_REGISTRY_ADDRESS=0x...
MERCURY_ESCROW_ADDRESS=0x...
ACCESS_CONTROL_VAULT_ADDRESS=0x...
ACCOUNTING_POOL_ADDRESS=0x...
```

## Verify on Snowtrace

```bash
cd contracts && ./verify_fuji.sh
# or with explicit addresses:
cd contracts && ./verify_fuji.sh <REGISTRY_ADDRESS> <ESCROW_ADDRESS>
```

`contracts/verify_fuji.sh` checks that both addresses hold deployed code on Fuji,
then submits source verification for `MercuryRegistry` and `MercuryEscrow` to the
Fuji explorer API (Routescan endpoint configured in `contracts/foundry.toml`,
serving [testnet.snowtrace.io](https://testnet.snowtrace.io)). Compiler settings
are taken from `foundry.toml` (solc `0.8.24`, optimizer on, 200 runs). The escrow
constructor argument (the registry address) is ABI-encoded automatically.
The `AccessControlVault` and `AccountingPool` benchmark targets can be verified the
same way, e.g.:

```bash
forge verify-contract 0xVAULT src/DemoAuditTargets.sol:AccessControlVault \
  --chain 43113 --verifier etherscan \
  --verifier-url https://api.routescan.io/v2/network/testnet/evm/43113/etherscan \
  --etherscan-api-key verifyContract
```

## Deployed contracts

| Contract | Address | Snowtrace |
| --- | --- | --- |
| `MercuryRegistry` | pending | pending — `https://testnet.snowtrace.io/address/<address>#code` |
| `MercuryEscrow` | pending | pending — `https://testnet.snowtrace.io/address/<address>#code` |
| `AccessControlVault` (demo target) | pending | pending |
| `AccountingPool` (demo target) | pending | pending |

Deployment transactions will appear under the buyer address on Snowtrace:
`https://testnet.snowtrace.io/address/0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8`.
