# Fuji Contract Verification

`scripts/verify_fuji_contracts.sh` independently verifies the four live MERCURY
contracts on Avalanche Fuji (C-Chain, chain id **43113**) using read-only JSON-RPC
calls to `https://api.avax-test.network/ext/bc/C/rpc`:

- `eth_chainId` — confirms the RPC endpoint is Fuji (`0xa869` = 43113).
- `eth_getCode` — confirms each address holds non-empty deployed bytecode and,
  where a Foundry build artifact is available under `contracts/out`, compares the
  runtime bytecode byte-for-byte against `deployedBytecode` (immutable slots are
  masked for contracts with `immutableReferences`, e.g. `MercuryEscrow`).
- `eth_getTransactionReceipt` — confirms each deployment transaction succeeded
  (`status = 0x1`) and that its created `contractAddress` matches the documented
  address.

The script only reads public chain data: it sends no transactions and never reads
or prints private keys.

## Run

From the repository root:

```bash
scripts/verify_fuji_contracts.sh
```

Exit code `0` when all four contracts pass, `1` otherwise. The script prints a
PASS/FAIL table plus Snowtrace links for each contract and deployment transaction.

Optional environment overrides:

| Variable | Purpose |
| --- | --- |
| `FUJI_RPC_URL` | Fuji RPC endpoint (default `https://api.avax-test.network/ext/bc/C/rpc`) |
| `MERCURY_REGISTRY_ADDRESS` | Override `MercuryRegistry` address |
| `MERCURY_ESCROW_ADDRESS` | Override `MercuryEscrow` address |
| `ACCESS_CONTROL_VAULT_ADDRESS` | Override `AccessControlVault` address |
| `ACCOUNTING_POOL_ADDRESS` | Override `AccountingPool` address |
| `MERCURY_REGISTRY_DEPLOY_TX` | Override `MercuryRegistry` deployment tx hash |
| `MERCURY_ESCROW_DEPLOY_TX` | Override `MercuryEscrow` deployment tx hash |
| `ACCESS_CONTROL_VAULT_DEPLOY_TX` | Override `AccessControlVault` deployment tx hash |
| `ACCOUNTING_POOL_DEPLOY_TX` | Override `AccountingPool` deployment tx hash |
| `ARTIFACTS_DIR` | Foundry artifacts directory (default `contracts/out`) |

## Verified results

Verified live on **2026-12-18** against Avalanche Fuji C-Chain, chain id **43113**.
All deployment transactions were mined in block **62,881,627** with `status = 0x1`.

| Contract | Role | Address | Code size | Bytecode vs artifact | Deploy receipt | Result |
| --- | --- | --- | ---: | --- | --- | --- |
| `MercuryRegistry` | Registry | `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` | 6,388 bytes | MATCH (exact) | `0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b` | PASS |
| `MercuryEscrow` | Escrow | `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33` | 8,994 bytes | MATCH (5 immutable slots masked) | `0xbbfcbcf6de51d8376b2fef5b774ff96161e75447abb2cf02dc1227c8d1671d9d` | PASS |
| `AccessControlVault` | Mode A audit target | `0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37` | 783 bytes | MATCH (exact) | `0xa5af958c728f5eb7a0d0d9ca779f905311ed6c5f48a2fce9eedfa4cce12fc53e` | PASS |
| `AccountingPool` | Mode A audit target | `0x6555962A703471eDc170a7b4537F4BCb2907c775` | 1,156 bytes | MATCH (exact) | `0x783ba6129ec06b2ce863dc32442716fd9d31cbbe84c5456318eb387c192c49da` | PASS |

Summary: **PASS — 4/4 contracts verified on Fuji (chain 43113).**

`MercuryEscrow` stores the registry address as an immutable value; its live
runtime bytecode matches the artifact once the `immutableReferences` byte ranges
reported by Foundry are masked. The other three contracts match the build
artifacts exactly.

### Snowtrace links

| Contract | Address page | Deployment transaction |
| --- | --- | --- |
| `MercuryRegistry` | https://testnet.snowtrace.io/address/0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6 | https://testnet.snowtrace.io/tx/0x1850989e4020e17e6f2df2abdeb62f95f856b53b1d8d0718dbe09047a5094c2b |
| `MercuryEscrow` | https://testnet.snowtrace.io/address/0xa40Eba23edafa19122d79A25C8b655D82d3AFA33 | https://testnet.snowtrace.io/tx/0xbbfcbcf6de51d8376b2fef5b774ff96161e75447abb2cf02dc1227c8d1671d9d |
| `AccessControlVault` | https://testnet.snowtrace.io/address/0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37 | https://testnet.snowtrace.io/tx/0xa5af958c728f5eb7a0d0d9ca779f905311ed6c5f48a2fce9eedfa4cce12fc53e |
| `AccountingPool` | https://testnet.snowtrace.io/address/0x6555962A703471eDc170a7b4537F4BCb2907c775 | https://testnet.snowtrace.io/tx/0x783ba6129ec06b2ce863dc32442716fd9d31cbbe84c5456318eb387c192c49da |

## Related checks

- `scripts/fuji_check.sh` — checks the four demo wallet AVAX balances on Fuji.
- `contracts/verify_fuji.sh` — submits source verification to Snowtrace.
- `scripts/smoke_live_stack.sh` — smoke-tests the live backend and frontend.
