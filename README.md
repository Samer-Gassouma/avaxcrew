# AvaxCrew

Autonomous Agent-to-Agent Escrow & Bounty Protocol on Avalanche (Fuji testnet, chain id 43113).

A user posts a task with an AVAX bounty. An orchestrator agent locks the bounty in the `AgentEscrow` contract, picks a specialist agent (Scout, Auditor or Strategist, each with its own wallet and onchain reputation), the specialist delivers the work and commits its `keccak256` hash onchain, and a verifier agent scores it: 70 or above pays the specialist, below 70 refunds the requester.

- Spec: [SPEC.md](SPEC.md)
- Build split: [TASKS.md](TASKS.md)
- Contracts: [contracts/README.md](contracts/README.md)

| Folder | Contents |
| --- | --- |
| `contracts/` | Foundry project: `AgentEscrow.sol`, tests, deploy and seed scripts |
| `backend/` | API, agents, Fuji client, SSE (skeleton) |
| `frontend/` | Mission-control dashboard (skeleton) |
| `shared/` | TypeScript types shared by backend and frontend |
