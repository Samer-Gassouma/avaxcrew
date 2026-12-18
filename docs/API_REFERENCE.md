# MERCURY API Reference

The MERCURY backend exposes a JSON HTTP API and a WebSocket event stream. A machine-readable **OpenAPI 3.1** specification is served at `GET /api/openapi.json`.

- **Live base URL:** `https://distributors-variation-indirect-melissa.trycloudflare.com`
- **Local base URL:** `http://localhost:8000`

All amounts are decimal AVAX strings (e.g. `"0.1"`), timestamps are ISO-8601 UTC, and response fields are camelCase.

## Quick start

```bash
BASE=https://distributors-variation-indirect-melissa.trycloudflare.com
curl -sS "$BASE/health"
```

---

## OpenAPI specification

### `GET /api/openapi.json`

Returns the full OpenAPI 3.1.0 document describing every endpoint below.

```bash
curl -sS "$BASE/api/openapi.json" | jq '{openapi, title: .info.title, paths: (.paths | keys)}'
```

Example response (trimmed):

```json
{
  "openapi": "3.1.0",
  "title": "MERCURY API",
  "paths": [
    "/api/agents",
    "/api/health",
    "/api/ledger",
    "/api/missions",
    "/api/missions/{id}",
    "/api/missions/{id}/run",
    "/api/status",
    "/health",
    "/ws"
  ]
}
```

---

## System

### `GET /health`

Health check for liveness probes. Also available at `GET /api/health`.

```bash
curl -sS "$BASE/health"
```

Example response:

```json
{
  "blockNumber": 62884637,
  "chain_id": 43113,
  "contracts_configured": true,
  "forgeAvailable": true,
  "ok": true,
  "rpc_mode": "sim",
  "uptime_secs": 1165
}
```

### `GET /api/status`

Reports chain configuration, deployment addresses, engine mode and current block.

```bash
curl -sS "$BASE/api/status"
```

Example response:

```json
{
  "blockNumber": 62884640,
  "buyerAddress": "0x7c831537881c6c6c2a3996b21bad591ff6c07bd8",
  "chainId": 43113,
  "engineMode": "simulated",
  "escrowAddress": "0xa40eba23edafa19122d79a25c8b655d82d3afa33",
  "forceSimulated": false,
  "network": "Fuji",
  "ok": true,
  "port": 8000,
  "registryAddress": "0xa1db47907a7266a35ddae48f6d9d3095e75a18b6"
}
```

---

## Agents

### `GET /api/agents`

Lists the specialist agents (researcher, developer, verifier) with addresses, reputation and Snowtrace links.

```bash
curl -sS "$BASE/api/agents" | jq '.agents[] | {name, role, address, reputationScore}'
```

Example response:

```json
{
  "agents": [
    {
      "active": true,
      "address": "0x593E9e246277a413CaD5A1fc4cD87391604461aB",
      "balanceAvax": "0",
      "basePriceAvax": "0",
      "capabilities": "researcher",
      "completedJobs": 0,
      "endpoint": "",
      "failedJobs": 0,
      "name": "researcher",
      "reputationScore": 0,
      "role": "researcher",
      "snowtraceUrl": "https://testnet.snowtrace.io/address/0x593E9e246277a413CaD5A1fc4cD87391604461aB",
      "stakeAvax": "0",
      "totalEarnedAvax": "0"
    }
  ]
}
```

---

## Missions

### `GET /api/missions`

Returns every mission known to the backend instance, including events, tasks, findings, ledger and deliverables.

```bash
curl -sS "$BASE/api/missions" | jq '.missions[] | {id, mode, status, phase, budgetAvax}'
```

Example response:

```json
{
  "missions": [
    {
      "budgetAvax": "0.5",
      "id": "m_01",
      "mode": "audit",
      "phase": "refunded",
      "status": "settled",
      "targetId": "access-control-vault",
      "title": "Smart-Contract Invariant Audit & Auto-Patch"
    }
  ]
}
```

### `POST /api/missions`

Creates a mission and starts it asynchronously. Returns `202 Accepted` with the mission id. Set `"autoRun": false` to create it without running; start it later with `POST /api/missions/{id}/run`.

In live payment mode (`MERCURY_LIVE_PAYMENTS=1`) this endpoint requires `Authorization: Bearer $MERCURY_PAYMENT_TOKEN`.

```bash
curl -sS -X POST "$BASE/api/missions" \
  -H 'content-type: application/json' \
  -d '{
    "mode": "mission",
    "prompt": "Build a vault",
    "budgetAvax": "0.1"
  }'
```

Example response:

```json
{
  "missionId": "m_02",
  "wsUrl": "/ws"
}
```

Audit mode preset example (optionally with `"targetId"` or a custom `"source"`):

```bash
curl -sS -X POST "$BASE/api/missions" \
  -H 'content-type: application/json' \
  -d '{
    "mode": "audit",
    "prompt": "Audit and repair",
    "targetId": "access-control-vault",
    "budgetAvax": "1",
    "autoRun": false
  }'
```

Error response (`400`):

```json
{
  "error": {
    "code": "invalid_request",
    "message": "Invalid prompt, deadline or budget"
  }
}
```

### `GET /api/missions/{id}`

Fetches a single mission snapshot including its event stream. Returns `404` with `{"error":{"code":"not_found","message":"Unknown mission"}}` for an unknown id.

```bash
curl -sS "$BASE/api/missions/m_01" | jq '{id, status, phase, taskCount: (.tasks | length), eventCount: (.events | length)}'
```

Example response:

```json
{
  "id": "m_01",
  "status": "settled",
  "phase": "refunded",
  "taskCount": 2,
  "eventCount": 35
}
```

### `POST /api/missions/{id}/run`

Starts a mission previously created with `"autoRun": false`. Repeated calls are idempotent.

```bash
curl -sS -X POST "$BASE/api/missions/m_02/run" \
  -H 'content-type: application/json' -d '{}'
```

Example response:

```json
{
  "missionId": "m_02",
  "wsUrl": "/ws"
}
```

---

## Ledger

### `GET /api/ledger`

Returns settlement ledger entries across all missions. Entries include `missionId` and a `simulated` flag; simulated entries carry a synthetic `txHash` and `blockNumber: null`.

```bash
curl -sS "$BASE/api/ledger" | jq '.ledger[:2]'
```

Example response:

```json
{
  "ledger": [
    {
      "blockNumber": null,
      "from": "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8",
      "missionId": "m_01",
      "simulated": true,
      "snowtraceUrl": "",
      "step": "mission.created",
      "timestamp": "2026-12-18T14:20:39.000Z",
      "to": "simulated:0x6b9b2fde6a534003a3ba00de9474d9b8efb0fd32629f1fc892dedb573e8efee4",
      "txHash": "0x6b9b2fde6a534003a3ba00de9474d9b8efb0fd32629f1fc892dedb573e8efee4",
      "valueAvax": "0.5"
    }
  ]
}
```

---

## Streaming

### `GET /ws`

Upgrades to a WebSocket connection that pushes mission events as JSON text frames:

```json
{
  "event": "mercury",
  "data": {
    "seq": 3,
    "missionId": "m_01",
    "type": "task.settled",
    "timestamp": "2026-12-18T14:20:45.000Z",
    "actor": "verifier",
    "message": "Task settled",
    "taskId": 1,
    "chain": null,
    "data": {}
  }
}
```

Connect with `websocat` (HTTPS tunnel → `wss://`):

```bash
websocat -H='Origin: http://localhost:3000' wss://distributors-variation-indirect-melissa.trycloudflare.com/ws
```

Or with Node's `wscat`:

```bash
npx wscat -c wss://distributors-variation-indirect-melissa.trycloudflare.com/ws
```

Use the `missionId` returned from `POST /api/missions` to correlate events.

---

## Errors

Errors use a consistent envelope:

```json
{
  "error": {
    "code": "not_found",
    "message": "Unknown mission"
  }
}
```

| Status | Code | Meaning |
| --- | --- | --- |
| `400` | `invalid_request` | Validation failed (prompt, budget, deadline) |
| `401` | `unauthorized` | Live payment authorization required |
| `404` | `not_found` | Unknown mission id |

## CORS

Cross-origin requests are allowed from `http://localhost:3000`, `http://127.0.0.1:3000`, and HTTPS subdomains of `vercel.app` and `trycloudflare.com`.
