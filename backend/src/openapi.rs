//! OpenAPI 3.1 specification for the MERCURY HTTP/WebSocket API.

use serde_json::{Value, json};

pub const LIVE_BASE_URL: &str =
    "https://distributors-variation-indirect-melissa.trycloudflare.com";

/// Full OpenAPI 3.1 document served at `GET /api/openapi.json`.
pub fn spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "MERCURY API",
            "version": "0.1.0",
            "description": "Backend API for MERCURY, an autonomous multi-agent mission, audit and settlement platform on Avalanche Fuji. Amounts are decimal AVAX strings; field names are camelCase."
        },
        "servers": [
            { "url": LIVE_BASE_URL, "description": "Live demo deployment" },
            { "url": "http://localhost:8000", "description": "Local backend" }
        ],
        "tags": [
            { "name": "System", "description": "Health and configuration status" },
            { "name": "Agents", "description": "Specialist agent registry" },
            { "name": "Missions", "description": "Mission creation, execution and inspection" },
            { "name": "Ledger", "description": "Onchain and simulated settlement ledger" },
            { "name": "Streaming", "description": "Real-time mission events" }
        ],
        "paths": {
            "/health": {
                "get": {
                    "tags": ["System"],
                    "summary": "Health check",
                    "operationId": "health",
                    "responses": {
                        "200": {
                            "description": "Service health and chain connectivity",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/HealthResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/health": {
                "get": {
                    "tags": ["System"],
                    "summary": "Health check (alias)",
                    "operationId": "apiHealth",
                    "responses": {
                        "200": {
                            "description": "Service health and chain connectivity",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/HealthResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/status": {
                "get": {
                    "tags": ["System"],
                    "summary": "Backend, chain and engine status",
                    "operationId": "status",
                    "responses": {
                        "200": {
                            "description": "Current backend configuration and chain state",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/StatusResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/agents": {
                "get": {
                    "tags": ["Agents"],
                    "summary": "List specialist agents",
                    "operationId": "listAgents",
                    "responses": {
                        "200": {
                            "description": "Registered specialist agents",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/AgentListResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/missions": {
                "get": {
                    "tags": ["Missions"],
                    "summary": "List missions",
                    "operationId": "listMissions",
                    "responses": {
                        "200": {
                            "description": "All missions known to this backend instance",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/MissionListResponse" }
                                }
                            }
                        }
                    }
                },
                "post": {
                    "tags": ["Missions"],
                    "summary": "Create a mission",
                    "operationId": "createMission",
                    "description": "Create a mission and start it asynchronously. Set `autoRun` to `false` to only create it; run it later via `POST /api/missions/{id}/run`. In live payment mode a `Bearer` token in the `Authorization` header is required.",
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/CreateMissionRequest" }
                            }
                        }
                    },
                    "responses": {
                        "202": {
                            "description": "Mission accepted",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/CreateMissionResponse" }
                                }
                            }
                        },
                        "400": {
                            "description": "Invalid request",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ErrorResponse" }
                                }
                            }
                        },
                        "401": {
                            "description": "Missing or invalid payment authorization",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ErrorResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/missions/{id}": {
                "get": {
                    "tags": ["Missions"],
                    "summary": "Get mission details",
                    "operationId": "getMission",
                    "parameters": [
                        {
                            "name": "id",
                            "in": "path",
                            "required": true,
                            "description": "Mission identifier, e.g. `m_01`",
                            "schema": { "type": "string" }
                        }
                    ],
                    "responses": {
                        "200": {
                            "description": "Mission snapshot including events",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/Mission" }
                                }
                            }
                        },
                        "404": {
                            "description": "Unknown mission",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ErrorResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/missions/{id}/run": {
                "post": {
                    "tags": ["Missions"],
                    "summary": "Run a deferred mission",
                    "operationId": "runMission",
                    "description": "Starts a mission created with `autoRun: false`. Repeated calls are idempotent once the mission has started.",
                    "parameters": [
                        {
                            "name": "id",
                            "in": "path",
                            "required": true,
                            "schema": { "type": "string" }
                        }
                    ],
                    "responses": {
                        "202": {
                            "description": "Mission run requested",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/CreateMissionResponse" }
                                }
                            }
                        },
                        "401": {
                            "description": "Missing or invalid payment authorization",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ErrorResponse" }
                                }
                            }
                        },
                        "404": {
                            "description": "Unknown mission",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ErrorResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/api/ledger": {
                "get": {
                    "tags": ["Ledger"],
                    "summary": "List settlement ledger entries",
                    "operationId": "listLedger",
                    "responses": {
                        "200": {
                            "description": "All ledger entries across missions",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/LedgerResponse" }
                                }
                            }
                        }
                    }
                }
            },
            "/ws": {
                "get": {
                    "tags": ["Streaming"],
                    "summary": "WebSocket event stream",
                    "operationId": "websocket",
                    "description": "Upgrade to a WebSocket that streams mission events as `{\"event\":\"mercury\",\"data\":{...}}` frames.",
                    "responses": {
                        "101": {
                            "description": "Switching Protocols to WebSocket"
                        }
                    }
                }
            }
        },
        "components": {
            "schemas": {
                "HealthResponse": {
                    "type": "object",
                    "required": ["ok", "chain_id", "rpc_mode", "contracts_configured", "uptime_secs"],
                    "properties": {
                        "ok": { "type": "boolean" },
                        "chain_id": { "type": "integer" },
                        "rpc_mode": { "type": "string", "enum": ["live", "sim"] },
                        "contracts_configured": { "type": "boolean" },
                        "uptime_secs": { "type": "integer" },
                        "blockNumber": { "type": ["integer", "null"] },
                        "forgeAvailable": { "type": "boolean" }
                    }
                },
                "StatusResponse": {
                    "type": "object",
                    "properties": {
                        "ok": { "type": "boolean" },
                        "network": { "type": "string" },
                        "chainId": { "type": "integer" },
                        "blockNumber": { "type": ["integer", "null"] },
                        "registryAddress": { "type": ["string", "null"] },
                        "escrowAddress": { "type": ["string", "null"] },
                        "buyerAddress": { "type": "string" },
                        "forceSimulated": { "type": "boolean" },
                        "engineMode": { "type": "string", "enum": ["live", "simulated"] },
                        "port": { "type": "integer" }
                    }
                },
                "Agent": {
                    "type": "object",
                    "properties": {
                        "address": { "type": "string" },
                        "name": { "type": "string" },
                        "role": { "type": "string", "enum": ["buyer", "researcher", "developer", "verifier"] },
                        "active": { "type": "boolean" },
                        "reputationScore": { "type": "integer", "minimum": 0, "maximum": 1000 },
                        "capabilities": { "type": "string" },
                        "endpoint": { "type": "string" },
                        "stakeAvax": { "type": "string" },
                        "basePriceAvax": { "type": "string" },
                        "completedJobs": { "type": "integer" },
                        "failedJobs": { "type": "integer" },
                        "totalEarnedAvax": { "type": "string" },
                        "balanceAvax": { "type": "string" },
                        "snowtraceUrl": { "type": "string" }
                    }
                },
                "AgentListResponse": {
                    "type": "object",
                    "required": ["agents"],
                    "properties": {
                        "agents": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Agent" }
                        }
                    }
                },
                "CreateMissionRequest": {
                    "type": "object",
                    "required": ["mode", "prompt", "budgetAvax"],
                    "properties": {
                        "mode": { "type": "string", "enum": ["audit", "mission"] },
                        "title": { "type": "string" },
                        "prompt": { "type": "string" },
                        "budgetAvax": { "type": "string", "description": "Decimal AVAX amount, e.g. \"0.1\"" },
                        "targetId": {
                            "type": "string",
                            "description": "Audit preset: access-control-vault | accounting-pool | treasury-vault"
                        },
                        "source": { "type": "string", "description": "Custom Solidity source for audit mode" },
                        "maxRetries": { "type": "integer", "minimum": 0 },
                        "deadlineMinutes": { "type": "integer", "minimum": 0 },
                        "autoRun": {
                            "type": "boolean",
                            "default": true,
                            "description": "If false, create the mission without starting it"
                        }
                    }
                },
                "CreateMissionResponse": {
                    "type": "object",
                    "required": ["missionId", "wsUrl"],
                    "properties": {
                        "missionId": { "type": "string" },
                        "wsUrl": { "type": "string" }
                    }
                },
                "MissionListResponse": {
                    "type": "object",
                    "required": ["missions"],
                    "properties": {
                        "missions": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Mission" }
                        }
                    }
                },
                "Mission": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "onchainMissionId": { "type": ["integer", "null"] },
                        "mode": { "type": "string", "enum": ["audit", "mission"] },
                        "title": { "type": "string" },
                        "prompt": { "type": "string" },
                        "budgetAvax": { "type": "string" },
                        "targetId": { "type": ["string", "null"] },
                        "phase": {
                            "type": "string",
                            "enum": ["created", "planning", "bidding", "executing", "verifying", "remediating", "settling", "completed", "refunded", "error"]
                        },
                        "status": { "type": "string" },
                        "simulated": { "type": "boolean" },
                        "tasks": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Task" }
                        },
                        "findings": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Finding" }
                        },
                        "ledger": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/LedgerEntry" }
                        },
                        "deliverables": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Deliverable" }
                        },
                        "events": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/MissionEvent" }
                        },
                        "result": {
                            "anyOf": [
                                { "$ref": "#/components/schemas/MissionResult" },
                                { "type": "null" }
                            ]
                        },
                        "error": { "type": ["string", "null"] },
                        "createdAt": { "type": "string", "format": "date-time" },
                        "updatedAt": { "type": "string", "format": "date-time" }
                    }
                },
                "Task": {
                    "type": "object",
                    "properties": {
                        "taskId": { "type": "integer" },
                        "missionId": { "type": "integer" },
                        "title": { "type": "string" },
                        "kind": { "type": "string", "enum": ["research", "audit", "develop", "remediate", "verify"] },
                        "status": { "type": "string" },
                        "verifier": { "type": "string" },
                        "specialist": { "type": ["string", "null"] },
                        "priceAvax": { "type": ["string", "null"] },
                        "maxBudgetAvax": { "type": "string" },
                        "maxRetries": { "type": "integer" },
                        "retryCount": { "type": "integer" },
                        "proposals": { "type": "array", "items": { "type": "object" } },
                        "deliverables": {
                            "type": "array",
                            "items": { "$ref": "#/components/schemas/Deliverable" }
                        },
                        "verifications": { "type": "array", "items": { "type": "object" } }
                    }
                },
                "Deliverable": {
                    "type": "object",
                    "properties": {
                        "taskId": { "type": "integer" },
                        "kind": { "type": "string" },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "language": { "type": ["string", "null"] },
                        "deliverableHash": { "type": "string" },
                        "evidenceHash": { "type": "string" },
                        "attempt": { "type": "integer" }
                    }
                },
                "Finding": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "severity": { "type": "string", "enum": ["critical", "high", "medium", "low", "info"] },
                        "description": { "type": "string" },
                        "invariant": { "type": "string" },
                        "proven": { "type": "boolean" },
                        "remediated": { "type": "boolean" }
                    }
                },
                "LedgerEntry": {
                    "type": "object",
                    "properties": {
                        "step": { "type": "string" },
                        "txHash": { "type": "string" },
                        "snowtraceUrl": { "type": "string" },
                        "blockNumber": { "type": ["integer", "null"] },
                        "from": { "type": "string" },
                        "to": { "type": ["string", "null"] },
                        "valueAvax": { "type": "string" },
                        "timestamp": { "type": "string", "format": "date-time" }
                    }
                },
                "LedgerResponse": {
                    "type": "object",
                    "required": ["ledger"],
                    "properties": {
                        "ledger": {
                            "type": "array",
                            "items": {
                                "allOf": [
                                    { "$ref": "#/components/schemas/LedgerEntry" },
                                    {
                                        "type": "object",
                                        "properties": {
                                            "missionId": { "type": "string" },
                                            "simulated": { "type": "boolean" }
                                        }
                                    }
                                ]
                            }
                        }
                    }
                },
                "MissionEvent": {
                    "type": "object",
                    "properties": {
                        "seq": { "type": "integer" },
                        "missionId": { "type": "string" },
                        "type": { "type": "string" },
                        "timestamp": { "type": "string", "format": "date-time" },
                        "actor": { "type": "string" },
                        "message": { "type": "string" },
                        "taskId": { "type": ["integer", "null"] },
                        "chain": { "type": ["object", "null"] },
                        "data": {}
                    }
                },
                "MissionResult": {
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string" },
                        "spentAvax": { "type": "string" },
                        "refundedAvax": { "type": "string" }
                    }
                },
                "ErrorResponse": {
                    "type": "object",
                    "required": ["error"],
                    "properties": {
                        "error": {
                            "type": "object",
                            "required": ["code", "message"],
                            "properties": {
                                "code": { "type": "string" },
                                "message": { "type": "string" }
                            }
                        }
                    }
                }
            }
        }
    })
}
